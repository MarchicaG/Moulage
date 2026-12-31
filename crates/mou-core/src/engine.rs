//! The engine: document, undo history, command queue and UI updates, without the GPU.
//!
//! Protocol (D7): the UI submits commands, which are only queued. At the start of each frame
//! [`Engine::process`] applies the queue in order; at the end [`Engine::write_update_json`]
//! produces at most one [`UiUpdate`](crate::UiUpdate) with the events and the sections that
//! changed. Rejections are events, never return values.
//!
//! The engine also keeps the view state of D24 (camera, viewport, mode, selection, hover, open
//! pointer gesture, anchor overlay): it is never saved and never undone, and the camera never
//! reaches the UI.
//!
//! In the lines mode the pointer drives the line tool ([`crate::tool`]): the engine hit-tests
//! and snaps, and turns each gesture into line edits of one undo step. A drag draws, and moves
//! only the line or the node a tap selected.
//!
//! In the pattern mode the body is beside the table, and the same tool moves nodes and bends
//! lines there (no new lines: a drag from the body orbits), so that the pieces on the table
//! change under the finger (D41: an immediate preview of every action). A tap there selects
//! the piece touched, also on one of its lines, so that it lights up on the table too.
//!
//! On the table of the pattern mode [`Command::PatternPointer`] drives the tool of the table
//! ([`crate::tool::table`]): dragging a margin sets the seam allowance of its edge, dragging a
//! free edge down drops the hem of its line, dragging a handle of an edge opens it (a hem
//! without "Arriccia" to the fan of its line, D59; any other edge by a ratio), each drag one
//! undo step; a touch selects the edge or the piece.
//!
//! In the pieces mode the pointer drives the piece tool (D41): the hovering pointer lights
//! the region under it, a tap on a free region makes it a piece (`AddPiece`, one undo step)
//! and a tap on a piece selects it; dragging orbits. `DeleteSelection` removes the selected
//! piece (`RemovePiece`). While the garment is drawn ("Addosso", [`Engine::garment_drawn`])
//! the regions and their lines are hidden under it, and the piece selected or under the
//! pointer is tinted in the garment (M4-b M4); a tap on a free region beside the garment
//! still makes a piece (D118).
//!
//! The engine owns the [`Scene`], the data derived from the document (D27). It brings the
//! scene up to date in [`Engine::update_graph`] (the `graph` phase of the frame) and, before a
//! command that picks the body, in the middle of the queue: a zoom after a measurement change
//! anchors on the new body, and the line tool hits and snaps on the curves the document has
//! now (an undo and a pointer `down` may come in the same frame).
//!
//! With the mirror on (D48) the user draws on either half and the document gets the left one:
//! see [`mirror`] for what the pointer looks at, the stop at the centre, the switch and the
//! copies of the pieces.
//!
//! At steady state none of this allocates: the queue, the event list, the views, the scene and
//! the JSON buffer are reused (checked by the `no_alloc` test). Rejections allocate their
//! `detail`.

mod buttons;
mod collar;
mod cuff;
mod elastic;
mod flounce;
mod fly;
mod garment;
mod halves;
pub mod hand;
mod losses;
mod mirror;
mod pocket;
mod service;
mod sketch;
mod slit;
mod zip;

pub use sketch::{SketchPlan, SketchPlanJob};

use glam::{DVec2, Vec2, Vec3};
use mou_io::lang::{default_title, size_label, sizes_label};
use mou_math::Aabb;
use mou_mesh::SurfacePoint;
use mou_mesh::body::{BodyAsset, SIZES_IT, Side, SizeRow};

use crate::assets;
use crate::camera::Camera;
use crate::closures::{Closure, Slit};
use crate::command::{
    Command, EdgeEnd, Lang, Mode, Paper, PatternTarget, PointerDevice, PointerPhase, PointerRole,
};
use crate::doc::{self, Document, Measurement};
use crate::edit::{Dirty, Edit, EditLabel, GestureId};
use crate::event::{DocumentRefusal, Event, RejectReason};
use crate::file::{self, BodyStamp, FileError};
use crate::history::History;
use crate::lines::{CurveId, CurveKind, Lines, NodeId};
use crate::pieces::{EdgeKey, Edges, MAX_FAN_DEG, Mirrored, PieceId, Pieces, check_piece_name};
use crate::refs::{LandmarkKey, RefLineKey};
use crate::scene::hang::Hang;
use crate::scene::{
    BodyScene, CURVES_BUDGET_MS, ClockMs, CurveScene, DrapeInput, DrapeScene, DrapeStatus,
    DrawList, DrawState, GuideInput, GuideScene, HoverTarget, MirrorScene, PATTERN_BUDGET_MS,
    Paths, PatternInput, PatternScene, PieceInput, PieceLook, PieceScene, PieceTarget,
    PiecesChanges, Scene, SizesScene, SketchScene, SnapMark, anchor,
};
use crate::tool::consts::OCCLUSION_SLACK_MM;
use crate::tool::table::{self, FanDrag, FanMove, TableDrag};
use crate::tool::{Exclude, Hit, Snap, ToolDrag, edit_ops, radii};
use crate::update::{
    AnchorView, AnchorsView, AvatarView, DrapeState, DrapeUnavailable, DrapeView, HemView,
    HistoryView, HoverKind, InteractionView, LinesView, NotPrintable, PatternView, PdfPagesView,
    PerfView, PieceStatus, PiecesView, PrintWarning, SelectionView, SizesRefusal, SnapKey,
    SystemView, UiUpdateRef,
};
use crate::view::{DragKind, ViewState, Viewport};

/// Commands queued between two frames before the queue grows.
const QUEUE_CAPACITY: usize = 64;
/// Initial size of the JSON buffer; a full update is well below 2 KiB today.
const JSON_CAPACITY: usize = 4096;
/// An `exportPdf` of several sizes waiting for the check of the sizes (M5-T09).
struct NestedRequest {
    paper: Paper,
    title: Option<String>,
    /// From the largest, each once, all of the table.
    sizes: Vec<u32>,
}

/// The order of the sizes of a nested print: from the largest, which the others are laid on (D111),
/// each once.
fn nested_order(sizes: &mut Vec<u32>) {
    sizes.sort_unstable_by(|a, b| b.cmp(a));
    sizes.dedup();
}

/// The same note of the same piece (`snug`, `loose`) or closure, whatever its numbers.
fn same_note(a: PrintWarning, b: PrintWarning) -> bool {
    match (a, b) {
        (PrintWarning::Snug { piece: p, .. }, PrintWarning::Snug { piece: q, .. })
        | (PrintWarning::Loose { piece: p, .. }, PrintWarning::Loose { piece: q, .. }) => p == q,
        (
            PrintWarning::ClosureShort { curve: c, .. },
            PrintWarning::ClosureShort { curve: d, .. },
        ) => c == d,
        _ => a == b,
    }
}

/// Most updates [`Engine::settle`] runs: far beyond any document (a garment settles in some
/// tens of updates with a clock).
pub const SETTLE_MAX_UPDATES: u32 = 100_000;

/// GPU-independent core state. The frame loop (`App`) owns one.
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent facts of the state, each with its own life"
)]
pub struct Engine {
    doc: Document,
    history: History,
    queue: Vec<Command>,
    /// The language of the names and of the print ([`Command::SetLanguage`]); English until
    /// told otherwise.
    lang: Lang,
    /// The language the labels of the view of the pieces are in.
    labels_in: Lang,
    events: Vec<Event>,
    /// Document changes since the last [`Engine::process_commands`], plus
    /// [`Engine::mark_all_dirty`].
    pending_dirty: Dirty,
    /// Document changes the next [`Engine::update_graph`] has not seen yet.
    graph_dirty: Dirty,
    /// Data derived from the document.
    scene: Scene,
    /// View and body revisions the anchor points were projected for; `None` to project anew.
    anchors_for: Option<(u32, u32)>,
    /// Ids of new nodes and curves (D21).
    ids: IdAllocator,
    /// Clock of the cap on curve evaluation (D27); `None`: no cap.
    clock: Option<ClockMs>,
    /// Body revision the curves were last brought to.
    curves_for: u32,
    /// Curves still stale after the last update of the curves.
    curves_pending: u32,
    /// The lines changed since the curves were last updated.
    curves_behind: bool,
    /// An update of the curves in the middle of the queue changed them: the next
    /// [`Engine::update_graph`] refreshes their views.
    curves_changed: bool,
    /// What the draw list shows, as of its last rebuild; `None` to rebuild.
    draw_for: Option<(DrawState, u32)>,

    revision: u32,
    /// Sections the next update must carry whatever their content.
    to_send: Sections,
    /// Last history section sent; otherwise a new one is sent only when it differs.
    history_sent: HistoryView,
    avatar: AvatarView,
    lines: LinesView,
    /// The `pieces` section, with the statuses and areas of the piece scene.
    pieces: PiecesView,
    /// Current view state; sent when it differs from `interaction_sent`.
    interaction: InteractionView,
    interaction_sent: InteractionView,
    anchors: AnchorsView,
    /// The switch "Addosso" and what the garment does (view state, never in the file).
    drape: DrapeView,
    /// The switch "Addosso" is on (view state): the garment is wanted, outside the lines
    /// mode, where it hides.
    worn: bool,
    /// The GPU cannot run the simulation (`deviceLimits`, `deviceLost`): the garment is not
    /// built and "Addosso" says why ([`Engine::set_drape_blocked`]).
    drape_blocked: Option<DrapeUnavailable>,
    /// The pointer gesture between its `down` and its `up` or `cancel`.
    pointer_gesture: Option<GestureId>,
    /// The gesture of the line tool, if the pointer gesture is one.
    tool: ToolDrag,
    /// With the mirror on, the half of the body the gesture of the line tool works on; `None`
    /// until it is known (a gesture that starts on the centre). See [`mirror`].
    tool_side: Option<Side>,
    /// With the mirror on, the copies of the pieces as the cut says (D49); see [`mirror`].
    copies: Mirrored,
    /// Revision of the piece scene `copies` were derived for.
    copies_for: Option<u64>,
    /// The pointer gesture of the piece tool, while it may still be a tap.
    piece_tap: Option<PieceTap>,
    /// The pointer over the garment, in the body mode.
    hand: hand::Hand,
    /// The pointer gesture of the table.
    table: TableDrag,
    /// What was selected at the `down` on the table, put back by its cancel.
    table_selection: Option<SelectionView>,
    /// The slider of a zip the tool or the table drags (M8-T10).
    zip: zip::ZipDrag,
    /// What the chip "Cerniera" of the interaction was last made for.
    zip_chip_for: Option<zip::ChipKey>,
    /// The buttons put last (`engine::buttons`).
    buttons_step: Option<buttons::ButtonsStep>,
    /// What the taps offered would take away, and what it was last looked for (`engine::losses`).
    losses: losses::LossState,
    /// The step of the last line edit, until what it cut off a piece is a piece (`engine::halves`).
    line_step: Option<u32>,
    /// The same of the last edit of the body, if no line was moved since.
    body_step: Option<u32>,
    /// The pieces made of what a line cut off, each with the document it is of.
    halves: halves::Halves,
    /// The end of a slit the table drags, and what the chip "Spacco" was last made for (M8).
    slit: slit::SlitDrag,
    slit_chip_for: Option<zip::ChipKey>,
    /// The same of the chip "Tasca" (M8).
    pocket_chip_for: Option<zip::ChipKey>,
    /// The same of the chip "Volant" (M8).
    flounce_chip_for: Option<zip::ChipKey>,
    /// The same of [`InteractionView::collar`](crate::update::InteractionView).
    collar_chip_for: Option<zip::ChipKey>,
    /// The ends of the sleeves with a cuff, and what the chip of the cuff was last made for (M10).
    cuffs: cuff::CuffLines,
    cuff_chip_for: Option<zip::ChipKey>,
    /// The elastic just put, and what its chip was last made for (M11).
    elastic: elastic::ElasticTap,
    elastic_chip_for: Option<zip::ChipKey>,
    /// The line whose collar the last tap could not button, and the state of the document it is so in
    /// ([`History::step`]).
    collar_refused: Option<collar::Refused>,
    /// A document was opened and [`Event::HemsWidened`] is still to be looked at.
    hems_to_tell: bool,
    /// The cuff a tap put, whose garment is still to be computed, and the last one taken back.
    cuff_step: Option<cuff::CuffStep>,
    cuff_refused: Option<cuff::CuffRefused>,
    /// The buttons the last tap put and that were taken back.
    buttons_refused: Option<buttons::ButtonsRefused>,
    /// Grows whenever the copies of a piece or the settings of the edges change: the table
    /// shows them anew.
    settings_revision: u32,
    /// The point of the body under the hovering pointer in the pieces mode.
    piece_hover: Option<SurfacePoint>,
    /// The node or curve under the hovering pointer, drawn highlighted.
    hover_target: Option<HoverTarget>,
    /// The line or the node the user selected (a tap on the body, or a line named by the UI):
    /// while it is the selection a drag moves it ([`Engine::holds`]). A line just drawn or
    /// traced is the selection too, but nobody took it.
    held: Option<SelectionView>,
    /// Where the tool's point snaps, drawn as a mark.
    snap_mark: Option<SnapMark>,
    /// Measurement whose ring is lit on the body.
    highlight: Option<Measurement>,
    /// Grows whenever the `pattern` section changed: what the guide follows of the table.
    pattern_changes: u32,
    /// The reference the guide asks to trace, lit on the body (view state).
    guide_line: Option<RefLineKey>,
    /// Camera, viewport and camera drag.
    view: ViewState,
    perf: PerfView,
    system: SystemView,
    json: Vec<u8>,
    /// The paper of the print preview of the table, while it is on (view state).
    print_preview: Option<Paper>,
    /// The sizes the PDF of the preview is counted with, from the largest; none for the body as it is.
    print_sizes: Vec<u32>,
    /// What the pages of that PDF follow changed since they were counted.
    print_stale: bool,
    /// An `exportPdf` of this frame: done at the end of the graph, everything settled.
    export_request: Option<(Paper, Option<String>)>,
    /// An `exportPdf` of several sizes nested (M5-T09): written at the end of the graph of
    /// the update in which the check of the sizes is done for the document.
    nested_request: Option<NestedRequest>,
    /// The PDF of the last export, until [`Engine::take_export`].
    export: Vec<u8>,
    /// The project file of the last [`Command::SaveDocument`], until
    /// [`Engine::take_document`].
    saved: String,
    /// The check of the nine sizes (M5-T08), with its service engine.
    /// Whether the garment hangs from the waist: an input of the body.
    hang: Hang,
    sizes: SizesScene,
    /// The verification of the sketches of the model (M6-T05), with its service engine.
    sketch: SketchScene,
    /// The garment of an accepted sketch on the scene (M6-T06).
    garment: garment::GarmentState,
    /// On a service engine, during one of its slices: when the slice started (by `clock`)
    /// and how long it may take, ms. The curves and the pattern take what is left of it
    /// instead of their own budgets. `None` on the engine of the UI, but while the garment of
    /// a sketch arrives (M6-T06).
    slice: Option<(f64, f64)>,
    /// A service engine ([`Engine::service`]): in a slice it does one unit of work at a time
    /// and starts none that does not fit in what is left of it.
    service: bool,
    /// On a service engine: the curves took work in this slice, and the cut waits for the
    /// next one.
    cut_waits: bool,
}

/// Set of [`UiUpdate`](crate::UiUpdate) sections.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
struct Sections(u16);

impl Sections {
    const HISTORY: Self = Self(1);
    const AVATAR: Self = Self(1 << 1);
    const PERF: Self = Self(1 << 2);
    const SYSTEM: Self = Self(1 << 3);
    const LINES: Self = Self(1 << 4);
    const INTERACTION: Self = Self(1 << 5);
    const ANCHORS: Self = Self(1 << 6);
    const PIECES: Self = Self(1 << 7);
    const PATTERN: Self = Self(1 << 8);
    const DRAPE: Self = Self(1 << 9);
    const GUIDE: Self = Self(1 << 10);
    const SIZES: Self = Self(1 << 11);
    const SKETCH: Self = Self(1 << 12);
    const ALL: Self = Self(
        Self::HISTORY.0
            | Self::AVATAR.0
            | Self::PERF.0
            | Self::SYSTEM.0
            | Self::LINES.0
            | Self::INTERACTION.0
            | Self::ANCHORS.0
            | Self::PIECES.0
            | Self::PATTERN.0
            | Self::DRAPE.0
            | Self::GUIDE.0
            | Self::SIZES.0
            | Self::SKETCH.0,
    );

    fn insert(&mut self, other: Self) {
        self.0 |= other.0;
    }

    const fn has(self, other: Self) -> bool {
        self.0 & other.0 != 0
    }

    const fn is_empty(self) -> bool {
        self.0 == 0
    }
}

impl Default for Engine {
    fn default() -> Self {
        Self::new()
    }
}

impl Engine {
    /// Engine with a new default document and the built-in body at its size. The first update
    /// carries every section.
    ///
    /// # Panics
    /// If the built-in body does not decode, which the tests of [`assets`] rule out.
    pub fn new() -> Self {
        // The mirror is on in a new project (D48).
        let doc = Document::new_project();
        let bytes = assets::base_body(doc.avatar.base).expect("the base body is built in");
        let asset = BodyAsset::decode(bytes).expect("the built-in body decodes");
        Self::with_body(doc, BodyScene::new(asset))
    }

    /// [`Engine::new`] with document `doc` and the body scene `body` of its base body, as
    /// made by [`BodyScene::new`] and never updated.
    #[expect(clippy::too_many_lines, reason = "one line for each field")]
    fn with_body(doc: Document, mut body: BodyScene) -> Self {
        let mut hang = Hang::new(body.asset());
        hang.update(body.asset(), &doc, false);
        let (hold, under) = (hang.hold_at(), hang.under());
        let (avatar, ease) = (&doc.avatar, doc.fit.ease_mm);
        body.update_apart(&avatar.measurements, avatar.form, ease, hold, under, false);
        let mut view = ViewState::default();
        view.set_body_bounds(body.bounds());
        let mut avatar = AvatarView::of(&doc.avatar.measurements);
        avatar.sizes.extend(SIZES_IT.iter().map(|row| row.size));
        refresh_avatar(&mut avatar, &doc, &body);
        let mut mirror = MirrorScene::new(body.asset());
        mirror.refresh(&body);
        let mut curves = CurveScene::new(body.topology());
        // A new document has no lines: nothing ends on the centre yet.
        curves.update(&doc.lines, &body, None, CURVES_BUDGET_MS, None);
        let mut engine = Self {
            history: History::new(&doc),
            avatar,
            lines: LinesView {
                symmetry: doc.symmetry,
                ..LinesView::of(&doc.lines, &curves)
            },
            pieces: pieces_view(&doc.pieces, &doc.mirrored, Lang::En),
            curves_for: body.revision(),
            curves_pending: 0,
            curves_behind: false,
            curves_changed: false,
            draw_for: None,
            clock: None,
            interaction: InteractionView::default(),
            interaction_sent: InteractionView::default(),
            anchors: AnchorsView {
                enabled: false,
                points: Vec::with_capacity(LandmarkKey::COUNT),
            },
            drape: DrapeView::default(),
            worn: false,
            drape_blocked: None,
            pointer_gesture: None,
            tool: ToolDrag::Idle,
            tool_side: None,
            copies: Mirrored::default(),
            copies_for: None,
            piece_tap: None,
            hand: hand::Hand::default(),
            table: TableDrag::Idle,
            table_selection: None,
            zip: zip::ZipDrag::default(),
            zip_chip_for: None,
            buttons_step: None,
            losses: losses::LossState::default(),
            line_step: None,
            body_step: None,
            halves: halves::Halves::default(),
            slit: slit::SlitDrag::default(),
            slit_chip_for: None,
            pocket_chip_for: None,
            flounce_chip_for: None,
            collar_chip_for: None,
            cuffs: cuff::CuffLines::default(),
            cuff_chip_for: None,
            elastic: elastic::ElasticTap::default(),
            elastic_chip_for: None,
            collar_refused: None,
            hems_to_tell: false,
            cuff_step: None,
            cuff_refused: None,
            buttons_refused: None,
            settings_revision: 0,
            piece_hover: None,
            hover_target: None,
            held: None,
            snap_mark: None,
            highlight: None,
            guide_line: None,
            pattern_changes: 0,
            view,
            ids: IdAllocator::default(),
            doc,
            scene: Scene {
                body,
                mirror,
                curves,
                pieces: PieceScene::new(),
                draw: DrawList::default(),
                pattern: PatternScene::new(),
                drape: DrapeScene::new(),
                guide: GuideScene::new(),
            },
            anchors_for: None,
            queue: Vec::with_capacity(QUEUE_CAPACITY),
            events: Vec::new(),
            pending_dirty: Dirty::NONE,
            graph_dirty: Dirty::NONE,
            revision: 0,
            to_send: Sections::ALL,
            history_sent: HistoryView::default(),
            perf: PerfView::default(),
            system: SystemView::default(),
            json: Vec::with_capacity(JSON_CAPACITY),
            print_preview: None,
            print_sizes: Vec::new(),
            print_stale: true,
            export_request: None,
            nested_request: None,
            lang: Lang::En,
            labels_in: Lang::En,
            export: Vec::new(),
            saved: String::new(),
            hang,
            sizes: SizesScene::new(),
            sketch: SketchScene::new(),
            garment: garment::GarmentState::default(),
            slice: None,
            service: false,
            cut_waits: false,
        };
        // The scene starts whole: the first frame rebuilds nothing.
        engine.update_pieces();
        engine.scene.pieces.take_changes();
        engine.refresh_draw_list();
        engine.update_guide(true);
        engine.scene.guide.take_changed();
        engine
    }

    /// Queues `cmd`; it takes effect at the next [`Engine::process`].
    pub fn submit(&mut self, cmd: Command) {
        self.queue.push(cmd);
    }

    /// Parses and queues a command. On malformed JSON queues a
    /// [`RejectReason::Malformed`] event instead and returns `false`.
    pub fn submit_json(&mut self, json: &str) -> bool {
        match serde_json::from_str::<Command>(json) {
            Ok(cmd) => {
                self.submit(cmd);
                true
            }
            Err(err) => {
                tracing::warn!(%err, "malformed command");
                self.reject(RejectReason::Malformed, err.to_string());
                false
            }
        }
    }

    /// [`Engine::process_commands`] then [`Engine::update_graph`]: one frame without the GPU.
    pub fn process(&mut self) -> Dirty {
        let dirty = self.process_commands();
        self.update_graph();
        dirty
    }

    /// Applies the queued commands in order. Returns what changed in the document since the
    /// previous call (everything after [`Engine::mark_all_dirty`]).
    pub fn process_commands(&mut self) -> Dirty {
        // Taking the queue out keeps its capacity: no allocation when it is put back.
        let mut queue = std::mem::take(&mut self.queue);
        for cmd in queue.drain(..) {
            if (self.line_step.is_some() || self.body_step.is_some())
                && halves::after_the_line(&cmd)
            {
                self.settle_lines();
            }
            if self.waits_for_elastic(&cmd) {
                self.settle_elastic();
            }
            self.execute(cmd);
        }
        self.queue = queue;
        let dirty = std::mem::take(&mut self.pending_dirty);
        self.graph_dirty |= dirty;
        dirty
    }

    /// Brings the derived data up to date with the document (D27) and queues the sections
    /// that follow from it: the body and its measured values, the curves on it and their
    /// lengths, the cut and the pieces (statuses, areas, problems of the curves), the draw
    /// list, the anchor points.
    ///
    /// The curves are brought up to date when the lines or the body changed, or while some
    /// are still stale; the exact evaluation of stale curves is capped at
    /// [`CURVES_BUDGET_MS`] per call when the engine has a clock ([`Engine::set_clock`]).
    /// The body is cut again only once no curve is stale (D31).
    pub fn update_graph(&mut self) {
        // An export settles everything in this update, with no cap (Command::ExportPdf).
        let settle = self.export_request.is_some();
        let clock = if settle { None } else { self.clock };
        let garment = self.begin_garment_slice();
        // M3-d R2: in a gesture the ease field of an older shape stays while the body moves; at
        // the first frame where it does not (no edit of the avatar), or once the gesture is
        // over, the field is rebuilt. An export rebuilds it too: the print is that of the
        // document, never of a field left behind by the gesture (review M3-d-1, M2).
        let still = !self.graph_dirty.contains(Dirty::AVATAR);
        self.sync_body_with(self.history.open_gesture().is_some() && !still && !settle);
        if garment && self.garment_body_only() {
            return;
        }
        let dirty = std::mem::take(&mut self.graph_dirty);
        // The check of the sizes is of the document: a change of it empties the check.
        self.sizes.note_document(dirty, &self.doc);
        // A field rebuilt changes the gains of the ease without an edit.
        let gains = self.scene.body.ease_gain_mm().map(f32::to_bits);
        if dirty.contains(Dirty::AVATAR) || self.avatar.ease_gain_mm.map(f32::to_bits) != gains {
            refresh_avatar(&mut self.avatar, &self.doc, &self.scene.body);
            self.to_send.insert(Sections::AVATAR);
        }
        if dirty.contains(Dirty::FABRIC) {
            self.refresh_fabric();
        }
        if dirty.contains(Dirty::LINES) || dirty.contains(Dirty::PIECES) {
            self.refresh_selection();
        }
        if dirty.contains(Dirty::EDGES) || dirty.contains(Dirty::PIECES) {
            self.settings_revision = self.settings_revision.wrapping_add(1);
        }
        let lines_dirty = dirty.contains(Dirty::LINES);
        self.cut_along_lines(lines_dirty, clock);
        if self.keep_halves() {
            // Once, with the pieces the last line made: the lines are cut already.
            self.graph_dirty = dirty | std::mem::take(&mut self.pending_dirty);
            self.end_garment_slice(garment);
            self.update_graph();
            return;
        }
        let (pieces, edges) = (&self.scene.pieces, &self.doc.edges);
        let reaches = pieces.reaches(self.scene.body.ease_heights(), |c| edges.drop(c));
        if self.avatar.ease_reaches != reaches {
            self.avatar.ease_reaches = reaches;
            self.to_send.insert(Sections::AVATAR);
        }
        let pieces = self.scene.pieces.take_changes();
        let copies = self.refresh_copies(dirty);
        if copies {
            self.settings_revision = self.settings_revision.wrapping_add(1);
        }
        let curves_changed = std::mem::take(&mut self.curves_changed);
        if curves_changed
            || lines_dirty
            || dirty.contains(Dirty::EDGES)
            || pieces.contains(PiecesChanges::MARKS)
        {
            // Nodes without curves are drawn too: any change of the lines redraws; a hem drop
            // draws its fringe, along a line that is a hem of a piece on the table (D98); a
            // cut into a piece marks its free end (D31, review M2-a m5).
            self.draw_for = None;
        }
        if dirty.contains(Dirty::SYMMETRY) {
            // The copies of the pieces switch between those of the document and the derived.
            self.settings_revision = self.settings_revision.wrapping_add(1);
            if self.lines.symmetry != self.doc.symmetry {
                self.lines.symmetry = self.doc.symmetry;
                self.to_send.insert(Sections::LINES);
            }
        }
        self.refresh_piece_views(dirty, pieces, curves_changed, copies);
        let sides = [Dirty::LINES, Dirty::PIECES, Dirty::SYMMETRY];
        if curves_changed || sides.into_iter().any(|d| dirty.contains(d)) {
            self.refresh_right_half();
        }
        if self.interaction.mode == Mode::Pieces && self.piece_hover.is_some() {
            // An undo, a redo or a new cut may have changed what is under the pointer.
            self.interaction.hover = self.piece_hover_kind();
        }
        self.update_pattern(settle);
        if self.scene.pattern.take_changed() {
            self.to_send.insert(Sections::PATTERN);
            self.pattern_changes = self.pattern_changes.wrapping_add(1);
            self.print_stale = true;
        }
        self.print_stale |= !dirty.is_empty();
        self.tell_hems();
        let closed =
            self.close_beside_buttons() || self.take_back_cuff() || self.take_back_elastic();
        self.refresh_zip_chip();
        self.refresh_slit_chip();
        self.refresh_pocket_chip();
        self.refresh_flounce_chip();
        self.refresh_collar_chip();
        self.refresh_cuff_chip();
        self.refresh_elastic_chip();
        self.refresh_losses(settle);
        self.update_drape(settle);
        // A change of the lines reaches the paths: `curves_changed` says it when they move.
        self.update_guide(curves_changed);
        self.show_strain();
        self.refresh_draw_list();
        self.refresh_anchors();
        self.update_sketch();
        self.update_sizes();
        self.count_pages();
        if !closed {
            self.exports();
        }
        self.end_garment_slice(garment);
        if closed {
            // The garment as the buttons leave it, in the same frame; once, for they are looked
            // at once.
            self.graph_dirty |= std::mem::take(&mut self.pending_dirty);
            self.update_graph();
        }
    }

    /// Says once that the hems were widened, when the table is computed (part of
    /// [`Engine::update_graph`]).
    fn tell_hems(&mut self) {
        if self.hems_to_tell && self.scene.pattern.settled() {
            self.hems_to_tell = false;
            if self.scene.pattern.widens_hems() {
                self.events.push(Event::HemsWidened {});
            }
        }
    }

    /// The curves on the body and the cut along them (part of [`Engine::update_graph`]).
    fn cut_along_lines(&mut self, lines_dirty: bool, clock: Option<ClockMs>) {
        let curves = lines_dirty
            || self.curves_behind
            || self.scene.body.revision() != self.curves_for
            || self.curves_pending > 0;
        if curves {
            self.update_curves(self.budget(CURVES_BUDGET_MS), clock);
        }
        self.cut_waits = curves && self.service && self.slice.is_some();
        self.update_pieces();
    }

    /// The views of the lines and of the pieces after the cut (part of
    /// [`Engine::update_graph`]): the problems, hems and inner cuts of the lines; the statuses,
    /// areas and copies of the pieces.
    fn refresh_piece_views(
        &mut self,
        dirty: Dirty,
        pieces: PiecesChanges,
        curves_changed: bool,
        copies: bool,
    ) {
        let lines_dirty = dirty.contains(Dirty::LINES);
        if curves_changed
            || lines_dirty
            || pieces.contains(PiecesChanges::PROBLEMS)
            || pieces.contains(PiecesChanges::MARKS)
            || dirty.contains(Dirty::EDGES)
        {
            let (scene, edges) = (&self.scene, &self.doc.edges);
            if self.lines.refresh(
                &self.doc.lines,
                &scene.curves,
                |id| scene.pieces.problem(id),
                |id| HemView::of(id, edges, scene.pieces.hems_of(id)),
                |id| scene.pieces.inner_cut_mm(id),
            ) || lines_dirty
            {
                self.to_send.insert(Sections::LINES);
            }
        }
        let copies = copies || dirty.contains(Dirty::SYMMETRY);
        let mirror = self.mirror_on();
        let mirrored = if mirror {
            &self.copies
        } else {
            &self.doc.mirrored
        };
        let relabel = self.labels_in != self.lang;
        self.labels_in = self.lang;
        let lang = self.lang.to_print();
        if (dirty.contains(Dirty::PIECES)
            || pieces.contains(PiecesChanges::STATUSES)
            || copies
            || relabel)
            && self
                .pieces
                .refresh(&self.doc.pieces, mirrored, mirror, lang, |id| {
                    self.scene.pieces.status(id)
                })
        {
            self.to_send.insert(Sections::PIECES);
        }
    }

    /// The exports asked in this update, at its end: everything is settled for one of the
    /// body as it is; one of several sizes when their check is done (M5-T09).
    fn exports(&mut self) {
        if let Some((paper, title)) = self.export_request.take() {
            self.export_pdf(paper, title.as_deref());
        }
        if self.nested_request.is_some() {
            self.nested_export();
        }
    }

    /// Counts the pages of the PDF of the preview ([`PagesView::pdf`](crate::update::PagesView)),
    /// once for every change of what is printed and with no gesture open: the instructions are laid
    /// out for it. Until then the preview does not say them.
    fn count_pages(&mut self) {
        let Some(paper) = self.print_preview.filter(|_| self.print_stale) else {
            return;
        };
        let held = self.history.open_gesture().is_some() || self.tool_gesture_open();
        let pattern = &self.scene.pattern;
        let quiet = !held
            && self.curves_pending == 0
            && pattern.pending() == 0
            && pattern.settled()
            && (self.print_sizes.is_empty() || self.sizes.done());
        let count = if quiet {
            let _span = tracing::info_span!("count_pages").entered();
            self.print_stale = false;
            if self.print_sizes.is_empty() {
                self.print_body(paper, None, None).ok()
            } else {
                let sizes = std::mem::take(&mut self.print_sizes);
                let count = self.print_nested(paper, None, &sizes, None).ok();
                self.print_sizes = sizes;
                count
            }
        } else {
            if !held && !self.print_sizes.is_empty() {
                self.sizes.request();
            }
            None
        };
        if self.scene.pattern.set_print_count(count) {
            self.to_send.insert(Sections::PATTERN);
        }
    }

    /// What a step of the graph may take, ms, of its own budget `own_ms`: all of it on the
    /// engine of the UI; on a service engine in a slice (or on the engine of the UI while the
    /// garment of a sketch arrives), what is left of the slice.
    fn budget(&self, own_ms: f64) -> f64 {
        match (self.slice, self.clock) {
            (Some((start, ms)), Some(now)) => (ms - (now() - start)).clamp(0.0, own_ms),
            _ => own_ms,
        }
    }

    /// One slice of the check of the sizes, if one is asked or running (M5-T08): see
    /// [`SizesScene`]. Without a clock the whole check, at once.
    fn update_sizes(&mut self) {
        self.sizes.start_asked();
        // One service engine per frame: a sketch being checked goes first (M6-T05).
        if self.sizes.running() && !self.sketch.running() {
            let _span = tracing::info_span!("sizes").entered();
            self.sizes.step(&self.scene.body, &self.doc, self.clock);
        }
        if self.sizes.take_changed() {
            self.to_send.insert(Sections::SIZES);
        }
    }

    /// One slice of the verification of a sketch, if one is being checked (M6-T05): see
    /// [`SketchScene`]. Without a clock the whole verification, at once. The document and
    /// the scene of this engine are only read.
    fn update_sketch(&mut self) {
        if self.sketch.running() {
            let _span = tracing::info_span!("sketch").entered();
            self.sketch.step(&self.scene.body, &self.doc, self.clock);
        }
        self.discard_after_pen();
        self.show_sketch();
        self.refresh_garment_view();
    }

    /// The verification of the last sketch as last sent (`sketch` section): see
    /// [`SketchView`](crate::update::SketchView).
    pub fn sketch_view(&self) -> &crate::update::SketchView {
        self.sketch.view()
    }

    /// The sketch accepted last, with its plan and the gesture of its `drawSketch`
    /// ([`SketchScene::accepted`]).
    pub fn sketch_accepted(
        &self,
    ) -> Option<(&crate::sketch::Sketch, &SketchPlan, crate::GestureId)> {
        self.sketch.accepted()
    }

    /// The check of the nine sizes as last sent (`sizes` section): see [`SizesView`].
    pub fn sizes_view(&self) -> &crate::update::SizesView {
        self.sizes.view()
    }

    /// Writes the PDF of [`Command::ExportPdf`] into the export buffer, the graph settled by
    /// the update that calls it; the event of its outcome.
    #[cold]
    #[inline(never)]
    fn export_pdf(&mut self, paper: Paper, title: Option<&str>) {
        let _span = tracing::info_span!("export_pdf").entered();
        let mut out = std::mem::take(&mut self.export);
        match self.print_body(paper, title, Some(&mut out)) {
            Ok(pages) => {
                let bytes = u32::try_from(out.len()).unwrap_or(u32::MAX);
                self.export = out;
                self.events.push(Event::ExportReady {
                    bytes,
                    pages: pages.total(),
                    paper,
                    size: self.avatar.size,
                    warnings: self.scene.pattern.print_warnings(),
                    sizes: Vec::new(),
                });
            }
            Err(why) => {
                // Nothing to take: the buffer is released.
                self.export = Vec::new();
                self.reject_print(why);
            }
        }
    }

    /// Writes into `out` the PDF of the body as it is, or only counts its pages without one.
    fn print_body(
        &self,
        paper: Paper,
        title: Option<&str>,
        out: Option<&mut Vec<u8>>,
    ) -> Result<PdfPagesView, NotPrintable> {
        let title = title
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .unwrap_or(default_title(self.lang.to_print()));
        let size = self.avatar.size;
        let size_label = size_label(size, self.lang.to_print());
        // Measured on the body the garment was drawn on, whatever was asked for.
        let of = |key| self.scene.body.actual_mm(key);
        let body = mou_io::pdf::BodyMeasures {
            size,
            bust_mm: of(Measurement::Bust),
            waist_mm: of(Measurement::Waist),
            hips_mm: of(Measurement::Hips),
        };
        let zips = crate::scene::print_zips(self.scene.pattern.closures());
        let slits = crate::scene::print_zips(self.scene.pattern.slits());
        let entry = crate::scene::print_entry(self.scene.pattern.entry());
        let bands = self.scene.pattern.bands();
        let facings = self.scene.pattern.facings();
        let laps = self.scene.pattern.laps();
        let (entry_of, flounces) = (self.scene.pattern.entry(), self.scene.pattern.flounces());
        let others = (flounces, self.scene.pattern.collars());
        let edging = crate::scene::print_edging(entry_of, bands, facings, laps, others);
        let edging: Vec<_> = edging.collect();
        let laps = crate::scene::laps::print_laps(laps, facings);
        let facings = crate::scene::facings::print_facings(facings, self.scene.pattern.entry());
        let collars = crate::scene::collars::print_collars(self.scene.pattern.collars());
        let bands = crate::scene::bands::print_bands(bands);
        let (pockets, bags) = self.scene.pattern.pockets();
        let pockets = crate::scene::pockets::print_pockets(pockets, bags);
        let (flies, zipped) = (self.scene.pattern.flies(), self.scene.pattern.closures());
        let flies = crate::scene::fly::print_flies(flies, zipped);
        let first = self.scene.pattern.seam_pieces().count();
        let flounces = crate::scene::flounces::print_flounces(flounces, first);
        let centres = if self.mirror_on() {
            Vec::new()
        } else {
            let of = &self.scene;
            of.pattern.middles(&of.mirror, &of.body)
        };
        let meta = mou_io::pdf::PrintMeta {
            lang: self.lang.to_print(),
            title,
            size_label: &size_label,
            centres: &centres,
            hem: self.scene.pattern.has_hem(),
            openings: self.scene.pattern.openings(),
            body: &[body],
            entry: entry.as_ref(),
            edging: &edging,
            zips: &zips,
            slits: &slits,
            bands: &bands,
            facings: &facings,
            collars: &collars,
            pockets: &pockets,
            laps: &laps,
            flies: &flies,
            flounces: &flounces,
        };
        let copies = self.copies();
        let Scene {
            pieces, pattern, ..
        } = &self.scene;
        pattern.write_pdf(paper.to_sheet(), pieces, &self.doc, copies, &meta, out)
    }

    /// The print of several sizes nested of [`Command::ExportPdf`] (M5-T09), once the check
    /// of the sizes is done for the document: written from what it kept of each size, the
    /// table of the UI untouched. Until then the check is asked (it starts again after a
    /// change of the document).
    #[cold]
    #[inline(never)]
    fn nested_export(&mut self) {
        if !self.sizes.done() {
            if !self.sizes.running() {
                self.sizes.request();
            }
            return;
        }
        let Some(request) = self.nested_request.take() else {
            return;
        };
        let _span = tracing::info_span!("export_pdf_sizes").entered();
        let mut out = std::mem::take(&mut self.export);
        let title = request.title.as_deref();
        match self.print_nested(request.paper, title, &request.sizes, Some(&mut out)) {
            Ok(pages) => {
                let mut warnings: Vec<PrintWarning> = Vec::new();
                let prints = request.sizes.iter().rev();
                for print in prints.filter_map(|&size| self.sizes.print_of(size)) {
                    for &note in &print.notes {
                        if !warnings.iter().any(|w| same_note(*w, note)) {
                            warnings.push(note);
                        }
                    }
                }
                self.export = out;
                let mut sizes = request.sizes;
                sizes.reverse();
                self.events.push(Event::ExportReady {
                    bytes: u32::try_from(self.export.len()).unwrap_or(u32::MAX),
                    pages: pages.total(),
                    paper: request.paper,
                    size: None,
                    warnings,
                    sizes,
                });
            }
            Err(why) => {
                self.export = Vec::new();
                self.reject_sizes(why);
            }
        }
    }

    /// Writes into `out` the PDF of `sizes`, from the largest, nested in each other, or only counts
    /// its pages without one. Their check is done.
    fn print_nested(
        &mut self,
        paper: Paper,
        title: Option<&str>,
        sizes: &[u32],
        out: Option<&mut Vec<u8>>,
    ) -> Result<PdfPagesView, SizesRefusal> {
        let title = title
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .unwrap_or(default_title(self.lang.to_print()));
        self.sizes
            .name_prints(&self.doc.pieces, self.lang.to_print());
        let layers: Vec<(u32, &crate::scene::SizePrint)> = sizes
            .iter()
            .filter_map(|&size| Some((size, self.sizes.print_of(size)?)))
            .collect();
        let mut ascending = sizes.to_vec();
        ascending.reverse();
        let size_label = sizes_label(&ascending, self.lang.to_print());
        // The bodies of the check are those of the table.
        let rows = SIZES_IT.iter().filter(|r| ascending.contains(&r.size));
        let bodies: Vec<_> = rows
            .map(|r| mou_io::pdf::BodyMeasures {
                size: Some(r.size),
                bust_mm: r.bust_mm,
                waist_mm: r.waist_mm,
                hips_mm: r.hips_mm,
            })
            .collect();
        let meta = mou_io::pdf::PrintMeta {
            lang: self.lang.to_print(),
            title,
            size_label: &size_label,
            hem: false,
            centres: &[],
            openings: &[],
            body: &bodies,
            entry: None,
            edging: &[],
            zips: &mou_io::pdf::Zips::NONE,
            slits: &mou_io::pdf::Zips::NONE,
            bands: &mou_io::pdf::Bands::NONE,
            facings: &mou_io::pdf::Facings::NONE,
            collars: &mou_io::pdf::Collars::NONE,
            pockets: &mou_io::pdf::Pockets::NONE,
            laps: &mou_io::pdf::Laps::NONE,
            flies: &mou_io::pdf::Flies::NONE,
            flounces: &mou_io::pdf::Flounces::NONE,
        };
        if layers.len() != sizes.len() {
            // The check is done: every size of the table is in it.
            return Err(SizesRefusal::Paper {
                why: NotPrintable::NoPieces {},
            });
        }
        let nest = crate::scene::nest::write_nested;
        nest(&layers, paper.to_sheet(), &self.doc, &meta, out).map_err(|mut why| {
            if let SizesRefusal::Structure { size, goes, .. } = &mut why {
                *goes = self.sizes_with(*size);
            }
            why
        })
    }

    /// The sizes of the table that print with `size`, from the smallest. Their check is done.
    fn sizes_with(&self, size: u32) -> Vec<u32> {
        let of = |size| Some((size, self.sizes.print_of(size)?));
        let Some(print) = of(size) else {
            return Vec::new();
        };
        let others = SIZES_IT.iter().filter(|r| r.size != size);
        others
            .filter_map(|r| of(r.size))
            .filter(|&other| crate::scene::nest::nests(print, other))
            .map(|(size, _)| size)
            .collect()
    }

    /// Hands over the PDF of the last [`Command::ExportPdf`] (announced by
    /// [`Event::ExportReady`]) and releases it: a second call gives an empty buffer.
    pub fn take_export(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.export)
    }

    /// Brings the pattern up to date while the table is looked at: the pattern mode (D39),
    /// or an export (`settle`: everything, with no cap). Without pieces there is nothing to
    /// flatten, but the table must empty: the last piece may just have been undone. See
    /// [`PatternScene`].
    fn update_pattern(&mut self, settle: bool) {
        let focus = match self.interaction.selection {
            Some(SelectionView::Piece { id } | SelectionView::Edge { piece: id, .. }) => Some(id),
            Some(
                SelectionView::Curve { .. }
                | SelectionView::Node { .. }
                | SelectionView::Centre { .. },
            )
            | None => None,
        };
        let mirror = self.mirror_on();
        let wears = self.wears();
        let zips = self.zips_wanted();
        let pulls = self.interaction.mode == Mode::Lines && self.scene.pattern.pulls();
        let budget_ms = self.budget(PATTERN_BUDGET_MS);
        let copies = if mirror {
            &self.copies
        } else {
            &self.doc.mirrored
        };
        let Scene {
            body,
            pieces,
            pattern,
            ..
        } = &mut self.scene;
        pattern.update(&PatternInput {
            body,
            pieces,
            doc_pieces: &self.doc.pieces,
            doc_edges: &self.doc.edges,
            doc_mirrored: copies,
            settings_revision: self.settings_revision,
            // With the garment on, the pattern follows outside the table too (D69).
            // And in the lines mode, for the zips on the body (M8-T10) and for where the pieces pull.
            active: self.interaction.mode == Mode::Pattern || settle || wears || zips || pulls,
            focus,
            clock: if settle { None } else { self.clock },
            budget_ms,
            paced: self.service,
            hold: self.table.edits(),
            held: self.table.held(),
            print: self
                .print_preview
                .filter(|_| self.interaction.mode == Mode::Pattern)
                .map(Paper::to_sheet),
            mirror,
            knit: self.doc.fabric == crate::FabricPreset::Jersey,
            lang: self.lang.to_print(),
        });
    }

    /// The garment is wanted and shown: "Addosso" on, outside the lines mode (plan M4, §3:
    /// there the body is what is needed, and the garment waits until it is left).
    fn wears(&self) -> bool {
        self.worn && self.interaction.mode != Mode::Lines
    }

    /// Brings the facts of the guide up to date (M5-T01); `curves_changed` if a path of the
    /// curves may have changed in this update. See [`GuideScene`].
    fn update_guide(&mut self, curves_changed: bool) {
        let paths = if self.history.open_gesture().is_some() || self.tool_gesture_open() {
            Paths::Held {
                changed: curves_changed,
            }
        } else if curves_changed {
            Paths::Changed
        } else {
            Paths::Same
        };
        let mirror = self.mirror_on();
        let table_looked_at = self.interaction.mode == Mode::Pattern || self.wears();
        let regions_needed = !self.doc.pieces.is_empty() || self.interaction.mode == Mode::Pieces;
        let Scene {
            body,
            mirror: middle,
            curves,
            pieces,
            pattern,
            guide,
            ..
        } = &mut self.scene;
        guide.update(&GuideInput {
            body,
            mirror: mirror.then_some(&*middle),
            curves,
            paths,
            curves_pending: self.curves_pending,
            pieces,
            doc_pieces: &self.doc.pieces,
            doc_edges: &self.doc.edges,
            settings_revision: self.settings_revision,
            regions_needed,
            pattern,
            pattern_revision: self.pattern_changes,
            table_looked_at,
        });
        if guide.take_changed() {
            self.to_send.insert(Sections::GUIDE);
        }
    }

    /// Brings the garment on the body up to date with the settled table (D69) and says what
    /// it does in the `drape` section. Nothing in the lines mode: the garment keeps what it
    /// was and is built again when the mode is left. While a gesture is open (a slider held,
    /// a drag on the table or on the body) a change waits for its end (D68). See
    /// [`DrapeScene`].
    fn update_drape(&mut self, settle: bool) {
        if self.worn && !self.wears() {
            return;
        }
        let hold = self.history.open_gesture().is_some() || self.tool_gesture_open();
        let Scene {
            body,
            pattern,
            drape,
            ..
        } = &mut self.scene;
        drape.update(&DrapeInput {
            body,
            pattern,
            on: self.worn && self.drape_blocked.is_none(),
            curves_done: self.curves_pending == 0,
            clock: if settle { None } else { self.clock },
            hold,
        });
        self.refresh_drape_state();
    }

    /// The fabric of the document (D72) reaches the avatar section and the garment on the
    /// body. Another fabric than the one the section says poses the garment again (D201), as
    /// "Rimetti addosso" does: it falls with the uniforms of the new fabric
    /// (`app::solver_fabric`, the one place they are made) and ends where it would have, had
    /// it been put on in that fabric. What the hand holds of the garment before is let go; a
    /// press still waiting for its answer is the camera's.
    fn refresh_fabric(&mut self) {
        let fabric = self.doc.fabric;
        if self.avatar.fabric == fabric {
            return;
        }
        self.avatar.fabric = fabric;
        self.to_send.insert(Sections::AVATAR);
        self.scene.drape.forget_refusal();
        if self.worn {
            self.settle_press();
            self.scene.drape.request_pose();
        }
    }

    /// The `drape` section from the scene: a garment built falls until the frame loop finds
    /// it at rest ([`Engine::set_drape_at_rest`]).
    fn refresh_drape_state(&mut self) {
        let drape = &self.scene.drape;
        let state = match (self.drape_blocked, drape.status()) {
            (Some(reason), _) if self.worn => DrapeState::Unavailable { reason },
            (_, DrapeStatus::Off) => DrapeState::Off {},
            (_, DrapeStatus::Preparing) => DrapeState::Preparing {},
            (_, DrapeStatus::Ready) if drape.lost().is_some() => DrapeState::Unavailable {
                reason: drape.lost().unwrap_or(DrapeUnavailable::Unstable),
            },
            (_, DrapeStatus::Ready) if drape.at_rest() => DrapeState::Still {},
            (_, DrapeStatus::Ready) => DrapeState::Falling {},
            (_, DrapeStatus::Failed(reason)) => DrapeState::Unavailable { reason },
        };
        let flounce_left_out = match drape.status() {
            DrapeStatus::Ready if self.drape_blocked.is_none() => drape.flounce_left_out(),
            _ => None,
        };
        let view = DrapeView {
            state,
            flounce_left_out,
        };
        if self.drape != view {
            self.drape = view;
            self.to_send.insert(Sections::DRAPE);
        }
    }

    /// Brings the cut and the pieces up to date with the curves, the pieces of the document,
    /// the body and the view (D31, D32): see [`PieceScene`].
    fn update_pieces(&mut self) {
        let mode = self.interaction.mode;
        let selected = match self.interaction.selection {
            Some(SelectionView::Piece { id } | SelectionView::Edge { piece: id, .. }) => Some(id),
            Some(
                SelectionView::Curve { .. }
                | SelectionView::Node { .. }
                | SelectionView::Centre { .. },
            )
            | None => None,
        };
        let look = PieceLook {
            mode,
            selected,
            hover: self.piece_hover.filter(|_| mode == Mode::Pieces),
        };
        let Scene {
            body,
            mirror,
            curves,
            pieces,
            ..
        } = &mut self.scene;
        let centre = (self.doc.symmetry && mirror.available()).then(|| mirror.centre_paths());
        pieces.update(&PieceInput {
            body,
            curves,
            pieces: &self.doc.pieces,
            // A cut that waits for the next slice waits as for a stale curve.
            pending: self.curves_pending.max(u32::from(self.cut_waits)),
            look,
            centre,
        });
    }

    /// Where the pieces pull, on the body: in colours beside the table, and as marks where they pull
    /// too much.
    fn show_strain(&mut self) {
        let mode = self.interaction.mode;
        let Scene {
            body,
            pieces,
            pattern,
            ..
        } = &mut self.scene;
        if mode == Mode::Pattern {
            pattern.tint(pieces);
        }
        pattern.find_tight(body, pieces, mode == Mode::Lines);
    }

    /// Rebuilds the draw list when what it shows changed.
    fn refresh_draw_list(&mut self) {
        let state = DrawState {
            mode: self.interaction.mode,
            highlight: self.highlight,
            guide: self.guide_line,
            selection: self.interaction.selection,
            hover: self.hover_target,
            snap: self.snap_mark,
            warnings: self.scene.pieces.warnings_revision(),
            zips: self.scene.pattern.zip_revision(),
            tight: self.scene.pattern.tight_points().1,
        };
        let now = (state, self.scene.body.revision());
        if self.draw_for == Some(now) {
            return;
        }
        self.draw_for = Some(now);
        let Scene {
            body,
            curves,
            pieces,
            pattern,
            draw,
            ..
        } = &mut self.scene;
        draw.rebuild(
            &self.doc.lines,
            &self.doc.edges,
            body,
            curves,
            pieces,
            pattern.zip_lines(),
            pattern.tight_points().0,
            &state,
        );
    }

    /// Sets the clock of the cap on curve evaluation (D27); `None` removes the cap. The frame
    /// loop gives its own; a new engine has none.
    pub fn set_clock(&mut self, clock: Option<ClockMs>) {
        self.clock = clock;
    }

    /// Curves whose exact path after a change of the body is still to come (D27): the frame
    /// loop keeps drawing while there are some.
    pub fn curves_pending(&self) -> u32 {
        self.curves_pending
    }

    /// The data derived from the document, as of the last [`Engine::update_graph`] (or the
    /// last command that picked the body).
    pub fn scene(&self) -> &Scene {
        &self.scene
    }

    /// The turn of the opening of `edge` at `ratio`, degrees, the other openings of the piece
    /// as they are ([`PatternScene::spread_turn`](crate::scene::PatternScene::spread_turn)),
    /// as `PatternEdgeView::turn_deg` says it: for a hem the fan of the piece (D59), for the
    /// recipes and the tests that look for the ratio of a fan by hand (M3-T27). `None` as
    /// there. A hem is better opened to a fan with `SetHemFan` (`Engine::apply_line_edit`).
    pub fn spread_turn(&mut self, edge: EdgeKey, ratio: f64) -> Option<f64> {
        self.scene
            .pattern
            .spread_turn(edge.piece, edge.curve, ratio)
    }

    /// Tests only: the scene, to reach the hooks of its workspaces.
    #[cfg(test)]
    pub(crate) fn scene_mut(&mut self) -> &mut Scene {
        &mut self.scene
    }

    /// Brings the curves up to date with the document and the body, the stale ones within
    /// `budget_ms` measured with `clock` (D27).
    fn update_curves(&mut self, budget_ms: f64, clock: Option<ClockMs>) {
        // With the mirror on, the smooth lines that end on the centre arrive square to it.
        let centre = self.mirror_on().then_some(&self.scene.mirror);
        let status =
            self.scene
                .curves
                .update(&self.doc.lines, &self.scene.body, centre, budget_ms, clock);
        self.curves_for = self.scene.body.revision();
        self.curves_pending = status.pending;
        self.curves_behind = false;
        self.curves_changed |= status.changed;
        if status.changed {
            self.scene.pieces.mark_paths_changed();
        }
    }

    /// The body and the curves as the document has them now, before the line tool picks:
    /// what it hits and where it snaps, and the spans its edits use, come from the paths of
    /// the current node lists. Nothing to do at steady state, when the last
    /// [`Engine::update_graph`] left them up to date. The stale curves of a new body wait
    /// for the graph (budget 0: at most one is evaluated here).
    fn sync_scene(&mut self) {
        self.sync_body();
        if self.curves_behind || self.scene.body.revision() != self.curves_for {
            self.update_curves(0.0, self.clock);
        }
    }

    /// [`Engine::sync_scene`], then the cut and the pieces as the document has them now,
    /// before the piece tool picks a region: an undo and a tap may come in the same frame.
    fn sync_pieces(&mut self) {
        self.sync_scene();
        self.update_pieces();
    }

    /// Gives the body the measurements, the tailoring form and the ease of the document;
    /// reframes it while the user has not moved the camera. While a gesture is open the ease
    /// field of an older shape may stay ([`BodyScene::update_in_gesture`], M3-d R2).
    fn sync_body(&mut self) {
        self.sync_body_with(self.history.open_gesture().is_some());
    }

    /// [`Engine::sync_body`]; `in_gesture` keeps an older ease field, otherwise a field left
    /// behind is rebuilt.
    fn sync_body_with(&mut self, in_gesture: bool) {
        // Kept as it is in a gesture; a print is that of the document.
        let open = self.history.open_gesture().is_some() && self.export_request.is_none();
        let body = &mut self.scene.body;
        let another = self.hang.update(body.asset(), &self.doc, open);
        let (hold, under) = (self.hang.hold_at(), self.hang.under());
        let avatar = &self.doc.avatar;
        let (m, form, ease) = (&avatar.measurements, avatar.form, self.doc.fit.ease_mm);
        let changed = body.update_apart(m, form, ease, hold, under, in_gesture);
        if changed {
            self.view.set_body_bounds(body.bounds());
        }
        // The lines are on the body of their garment: with another garment they are elsewhere.
        self.curves_behind |= body.keep_garments(&self.doc.lines, open && !another);
        self.scene.mirror.refresh(&self.scene.body);
    }

    /// Projects the landmarks while the overlay is on and the view or the body changed.
    fn refresh_anchors(&mut self) {
        let body = &self.scene.body;
        let now = (self.view.revision(), body.revision());
        if !self.anchors.enabled || self.anchors_for == Some(now) {
            return;
        }
        self.anchors_for = Some(now);
        let camera = self.view.camera();
        let size = self.view.viewport().size_css();
        let view_proj = camera.proj(self.view.viewport().aspect()) * camera.view();
        let eye = camera.eye();
        self.anchors.points.clear();
        for key in LandmarkKey::ALL {
            let p = Vec3::from(body.landmark(key));
            let projected = mou_math::project_to_px(view_proj, p, size);
            let (px, visible) = projected.map_or((Vec2::ZERO, false), |(px, depth)| {
                let inside = (0.0..=size.x).contains(&px.x)
                    && (0.0..=size.y).contains(&px.y)
                    && (0.0..=1.0).contains(&depth);
                (px, inside && !occluded(body, eye, p))
            });
            self.anchors.points.push(AnchorView {
                key,
                x_px: finite_or_zero(px.x),
                y_px: finite_or_zero(px.y),
                visible,
            });
        }
        self.to_send.insert(Sections::ANCHORS);
    }

    /// The next update carries every section, and the next [`Engine::process`] reports
    /// [`Dirty::ALL`]. Used when the UI reloads its state.
    pub fn mark_all_dirty(&mut self) {
        self.to_send = Sections::ALL;
        self.pending_dirty |= Dirty::ALL;
    }

    /// Stores the latest timings. The `enabled` flag of `perf` is ignored: the overlay state
    /// belongs to the engine. Non-finite times are sent as 0 (JSON has no NaN).
    pub fn set_perf(&mut self, perf: &PerfView) {
        // Field by field: the derived `PerfView::clone_from` would reallocate `passes`.
        self.perf.frame_cpu_ms = finite_or_zero(perf.frame_cpu_ms);
        self.perf.passes.clone_from(&perf.passes);
        for pass in &mut self.perf.passes {
            pass.gpu_ms = finite_or_zero(pass.gpu_ms);
        }
        if self.perf.enabled {
            self.to_send.insert(Sections::PERF);
        }
    }

    pub fn set_system(&mut self, system: SystemView) {
        self.system = system;
        self.to_send.insert(Sections::SYSTEM);
    }

    /// `true` while the performance overlay is on.
    pub fn perf_overlay(&self) -> bool {
        self.perf.enabled
    }

    /// Serializes the update for this frame into an internal buffer and returns it, or `None`
    /// if there are no events and no changed sections. Each returned update has a new
    /// `revision`.
    pub fn write_update_json(&mut self) -> Option<&str> {
        let history = HistoryView::of(&self.history);
        if history != self.history_sent {
            self.to_send.insert(Sections::HISTORY);
        }
        self.interaction.pulling_cloth = self.hand.pulls();
        if self.interaction != self.interaction_sent {
            self.to_send.insert(Sections::INTERACTION);
        }
        let send = std::mem::take(&mut self.to_send);
        if self.events.is_empty() && send.is_empty() {
            return None;
        }

        self.revision = self.revision.wrapping_add(1);
        self.history_sent = history;
        self.interaction_sent = self.interaction;
        let update = UiUpdateRef {
            revision: self.revision,
            events: &self.events,
            history: send.has(Sections::HISTORY).then_some(&self.history_sent),
            avatar: send.has(Sections::AVATAR).then_some(&self.avatar),
            lines: send.has(Sections::LINES).then_some(&self.lines),
            pieces: send.has(Sections::PIECES).then_some(&self.pieces),
            pattern: send
                .has(Sections::PATTERN)
                .then_some(self.scene.pattern.view()),
            interaction: send
                .has(Sections::INTERACTION)
                .then_some(&self.interaction_sent),
            anchors: send.has(Sections::ANCHORS).then_some(&self.anchors),
            drape: send.has(Sections::DRAPE).then_some(&self.drape),
            guide: send.has(Sections::GUIDE).then_some(self.scene.guide.view()),
            sizes: send.has(Sections::SIZES).then_some(self.sizes.view()),
            sketch: send.has(Sections::SKETCH).then_some(self.sketch.view()),
            perf: send.has(Sections::PERF).then_some(&self.perf),
            system: send.has(Sections::SYSTEM).then_some(&self.system),
        };
        self.json.clear();
        let written = serde_json::to_writer(&mut self.json, &update);
        self.events.clear();
        if let Err(err) = written {
            tracing::error!(%err, "UI update serialization failed");
            return None;
        }
        // serde_json writes valid UTF-8.
        std::str::from_utf8(&self.json).ok()
    }

    pub fn document(&self) -> &Document {
        &self.doc
    }

    /// The geometry buffer of the table (D40): the polylines of the pieces of the `pattern`
    /// section, `f32` pairs `x, y` in mm. It changes only in [`Engine::update_graph`], together
    /// with `pattern.revision`, and the update of that frame carries the new section: read
    /// after a frame, it is the buffer of the revision the UI last received. See
    /// [`PatternView`](crate::update::PatternView).
    pub fn pattern_geometry(&self) -> &[f32] {
        self.scene.pattern.geometry()
    }

    /// Runs updates ([`Engine::process`]) until nothing is left to do, no curve stale (D31)
    /// and no piece on the table with work left (in the pattern mode, D39), then one more,
    /// which brings the views up to date: what a caller without a frame loop does (tests,
    /// recipes, examples, benchmarks; review M2-1, m6). With a clock every update keeps to
    /// its budgets, as a frame does. Returns how many updates ran before the last one; stops
    /// at [`SETTLE_MAX_UPDATES`], which no document reaches (a bug, logged).
    #[cold]
    #[inline(never)]
    pub fn settle(&mut self) -> u32 {
        let mut updates = 1;
        self.process();
        while self.curves_pending() > 0
            || self.pattern_pending() > 0
            || self.losses_pending()
            || self.drape_pending()
            || self.sizes.running()
            || self.sketch.running()
            || self.nested_request.is_some()
            // The garment of a sketch, put at the end of an update (M6-T06).
            || self.garment.arriving
        {
            if updates >= SETTLE_MAX_UPDATES {
                tracing::error!(updates, "the engine does not settle");
                break;
            }
            self.process();
            updates += 1;
        }
        self.process();
        updates
    }

    /// Pieces on the table whose flattening still has work to do (D39): the frame loop keeps
    /// running while there are some, and they arrive in the next frames. 0 outside the
    /// pattern mode, where the table is not brought up to date (M2 review m6): `curves_pending()
    /// == 0 && pattern_pending() == 0` after a frame means everything shown is done.
    pub fn pattern_pending(&self) -> u32 {
        self.scene.pattern.pending()
    }

    /// What the taps offered would take away is not all known yet: a piece is being laid as one of them
    /// would have it, a slice at each frame.
    pub fn losses_pending(&self) -> bool {
        self.losses.pending()
    }

    /// Tells the engine that the GPU cannot run the simulation (D74): the device lacks a limit
    /// it needs ([`DrapeUnavailable::DeviceLimits`]) or was lost
    /// ([`DrapeUnavailable::DeviceLost`]); `None` when it can. While blocked the garment is
    /// not built, and "Addosso" turned on says `unavailable` with the reason; everything else
    /// works. Set by the frame loop ([`App`](crate::App)); takes effect at the next
    /// [`Engine::update_graph`].
    pub fn set_drape_blocked(&mut self, reason: Option<DrapeUnavailable>) {
        self.drape_blocked = reason;
    }

    /// Tells the engine that the garment of `revision` ([`DrapeScene::revision`]) came to
    /// rest (D70, D81): `still` from now until the revision moves (a new garment, a new
    /// body, "Rimetti addosso"), then `falling` again. Set by the frame loop
    /// ([`App`](crate::App)), which simulates; without it a garment built stays `falling`.
    /// Another revision than the current one changes nothing. Outside the lines mode the
    /// `drape` section says it at once.
    pub fn set_drape_at_rest(&mut self, revision: u64) {
        self.scene.drape.set_at_rest(revision);
        if self.wears() {
            self.refresh_drape_state();
        }
    }

    /// The garment of `revision` fell and its flounce ended through the cloth, or never came to rest
    /// (M8): it is posed again without it, and the `drape` section says why. Set by the frame loop
    /// ([`App`](crate::App)); returns whether the garment changes.
    pub fn refuse_flounce(&mut self, revision: u64) -> bool {
        let refused = self.scene.drape.refuse_flounce(revision);
        if refused {
            // What the hand holds of the garment before goes with it.
            self.forget_hand();
        }
        refused
    }

    /// The garment of `revision` ended badly, and the hand had pulled it: it falls again with its flounce
    /// ([`DrapeScene::try_flounce_again`]). Returns whether the garment changes.
    pub fn try_flounce_again(&mut self, revision: u64) -> bool {
        let again = self.scene.drape.try_flounce_again(revision);
        if again {
            self.forget_hand();
        }
        again
    }

    /// Whether the flounce worn crosses the cloth with the vertices `at`
    /// ([`DrapeScene::flounce_crosses`]).
    pub fn flounce_crosses(&mut self, at: &[[f32; 4]]) -> bool {
        self.scene.drape.flounce_crosses(at)
    }

    /// Tells the engine that the garment of `revision` blew up while falling (D94b):
    /// `unavailable` with the reason [`DrapeUnavailable::Unstable`] from now until the
    /// revision moves ("Rimetti addosso", a new garment, a new body), then `falling` again.
    /// Set by the frame loop ([`App`](crate::App)), which no longer draws it. Another revision
    /// than the current one changes nothing.
    pub fn set_drape_unstable(&mut self, revision: u64) {
        self.set_drape_lost(revision, DrapeUnavailable::Unstable);
    }

    /// Whether the garment is drawn over the body: "Addosso" on outside the lines mode, the
    /// garment built and neither blocked nor stopped without a rest. The pieces and the
    /// lines are then hidden under it (M4-T25).
    pub fn garment_drawn(&self) -> bool {
        let drape = &self.scene.drape;
        self.wears()
            && self.drape_blocked.is_none()
            && drape.garment().is_some()
            && drape.lost().is_none()
    }

    /// Sets the step of the cloth, mm, in place of the product's (D77). **For measurements
    /// only** (M4-T28): see [`DrapeScene::set_step_mm`](crate::scene::DrapeScene::set_step_mm).
    pub fn set_drape_step_mm(&mut self, mm: f64) {
        self.scene.drape.set_step_mm(mm);
    }

    /// Tells the engine that the garment of `revision` does not fit in the buffers of the
    /// device (M4-T28): as [`Engine::set_drape_unstable`], with the reason
    /// [`DrapeUnavailable::TooBig`]. Unlike [`Engine::set_drape_blocked`] it holds for this
    /// garment only: the next one built (another revision) is tried again. Set by the frame
    /// loop ([`App`](crate::App)).
    pub fn set_drape_too_big(&mut self, revision: u64) {
        self.set_drape_lost(revision, DrapeUnavailable::TooBig);
    }

    /// Tells the engine that the garment of `revision` slid off the body: all of it below
    /// the field of the skin, where nothing can hold it any more (M4-b M3). As
    /// [`Engine::set_drape_unstable`], with the reason [`DrapeUnavailable::FellOff`].
    pub fn set_drape_fell_off(&mut self, revision: u64) {
        self.set_drape_lost(revision, DrapeUnavailable::FellOff);
    }

    fn set_drape_lost(&mut self, revision: u64, why: DrapeUnavailable) {
        self.scene.drape.set_lost(revision, why);
        if self.wears() {
            self.refresh_drape_state();
        }
    }

    /// Why the GPU cannot run the simulation, if it cannot ([`Engine::set_drape_blocked`]).
    pub fn drape_blocked(&self) -> Option<DrapeUnavailable> {
        self.drape_blocked
    }

    /// The switch "Addosso" and what the garment does, as the `drape` section says it.
    pub fn drape_view(&self) -> &DrapeView {
        &self.drape
    }

    /// The garment on the body is being built ([`DrapeScene::pending`]): the frame loop keeps
    /// running, and it arrives in the next frames.
    pub fn drape_pending(&self) -> bool {
        self.scene.drape.pending()
    }

    pub fn history(&self) -> &History {
        &self.history
    }

    /// Mode, selection, hover and snap as the UI sees them.
    pub fn interaction(&self) -> &InteractionView {
        &self.interaction
    }

    /// The facts of the first-garment guide (the `guide` section, M5-T01).
    pub fn guide_view(&self) -> &crate::update::GuideView {
        self.scene.guide.view()
    }

    /// The reference lit by [`Command::HighlightReference`], if any.
    pub fn highlighted_reference(&self) -> Option<RefLineKey> {
        self.guide_line
    }

    /// The lines and the mirror as the UI sees them (the `lines` section).
    pub fn lines_view(&self) -> &LinesView {
        &self.lines
    }

    /// The pieces as the UI sees them (the `pieces` section): with the mirror on, the copies
    /// are those the cut says (D49).
    pub fn pieces_view(&self) -> &PiecesView {
        &self.pieces
    }

    /// Measurement whose ring should be lit on the body.
    pub fn highlighted_measurement(&self) -> Option<Measurement> {
        self.highlight
    }

    /// `true` while the anchor overlay is on.
    pub fn anchors_enabled(&self) -> bool {
        self.anchors.enabled
    }

    /// New canvas size in CSS px and device pixel ratio. Invalid values (not finite, negative
    /// size, scale not positive) are ignored. Until the user moves the camera, a new size
    /// reframes the body for the new aspect ratio.
    pub fn set_viewport(&mut self, width_css: f32, height_css: f32, scale: f32) {
        self.view.set_viewport(width_css, height_css, scale);
    }

    /// Canvas size and device pixel ratio, as last given to [`Engine::set_viewport`].
    pub fn viewport(&self) -> Viewport {
        self.view.viewport()
    }

    /// The camera. Its projection takes `viewport().aspect()`.
    pub fn camera(&self) -> &Camera {
        self.view.camera()
    }

    /// Bounds of the body, mm: framed by the presets and, until the user moves the camera,
    /// at once and after every viewport change. Empty or non-finite bounds are ignored.
    pub fn set_body_bounds(&mut self, bounds: Aabb) {
        self.view.set_body_bounds(bounds);
    }

    /// Bounds of the body as last set, [`PROVISIONAL_BODY_BOUNDS`](crate::view::PROVISIONAL_BODY_BOUNDS)
    /// before.
    pub fn body_bounds(&self) -> Aabb {
        self.view.body_bounds()
    }

    /// `true` once after the camera or the viewport changed: the frame must be redrawn even
    /// if the document did not change. `true` for a new engine.
    pub fn take_view_changed(&mut self) -> bool {
        self.view.take_changed()
    }

    // Out of line: inlined into the loop of `process_commands`, the arms of every command
    // weigh on the frame of the hot ones (benchmarks `core/edit_merged`, `core/undo_redo`).
    #[inline(never)]
    fn execute(&mut self, cmd: Command) {
        if !cmd.is_finite() {
            self.reject(RejectReason::NotFinite, format!("{cmd:?}"));
            return;
        }
        if self.tool_gesture_open() && moves_history(&cmd) {
            // A finger on a button while the pen draws (review M1-1, M2): the history and
            // the mode stay as the pointer gesture has them, so the gesture remains one undo
            // step and its `cancel` reverts all of it.
            return;
        }
        if ends_cuff(&cmd) {
            self.settle_cuff();
        }
        if looks_elsewhere(&cmd)
            && !self.tool_gesture_open()
            && let Some(open) = self.history.open_gesture()
        {
            self.end_gesture(open);
        }
        let tap = tap_of(&cmd);
        self.dispatch(cmd);
        if let Some(gesture) = tap {
            self.end_gesture(gesture);
        }
    }

    #[inline(never)]
    fn dispatch(&mut self, cmd: Command) {
        match cmd {
            Command::Edit { edit, gesture } => self.edit(edit, gesture),
            Command::CancelGesture { gesture } => self.cancel_command(gesture),
            Command::EndGesture { gesture } => {
                self.keep_sketch(gesture);
                self.end_gesture(gesture);
            }
            Command::Undo {} => self.undo(),
            Command::Redo {} => self.redo(),
            Command::SetPerfOverlay { enabled } => {
                if self.perf.enabled != enabled {
                    self.perf.enabled = enabled;
                    self.to_send.insert(Sections::PERF);
                }
            }
            Command::SetLanguage { lang } => self.set_language(lang),
            Command::SetMode { mode } => self.set_mode(mode),
            Command::Pointer {
                phase,
                x_px,
                y_px,
                role,
                device,
                gesture,
            } => self.pointer(phase, gesture, role, device, Vec2::new(x_px, y_px)),
            Command::Hover { x_px, y_px, device } => self.hover(Vec2::new(x_px, y_px), device),
            Command::HoverEnd {} => self.clear_hover(),
            // The cloth held is pulled on a plane that faces the camera: it stays.
            Command::CameraZoom { .. }
            | Command::CameraOrbit { .. }
            | Command::CameraPan { .. }
                if self.hand.holds() => {}
            Command::CameraZoom { factor, .. } if factor <= 0.0 => {
                self.reject(RejectReason::OutOfRange, format!("zoom factor {factor}"));
            }
            Command::CameraZoom {
                factor, x_px, y_px, ..
            } => {
                // The zoom anchors on the body as the document has it now.
                self.sync_body();
                let body = &self.scene.body;
                self.view.zoom(factor, x_px, y_px, |ray| {
                    body.raycast(ray, f32::INFINITY)
                        .map(|hit| Vec3::from(ray.at(hit.t)))
                });
            }
            Command::CameraOrbit { dx_px, dy_px } => self.view.orbit(dx_px, dy_px),
            Command::CameraPan { dx_px, dy_px } => self.view.pan(dx_px, dy_px),
            Command::CameraView { view } => {
                // Presets frame the body as the document has it now.
                self.sync_body();
                self.view.preset(view);
            }
            Command::HighlightMeasurement { key } => self.highlight = key,
            Command::HighlightReference { line } => self.guide_line = line,
            Command::Deselect {} => self.interaction.selection = None,
            Command::ApplySize { size, gesture } => self.apply_size(size, gesture),
            Command::SewCentres { piece, gesture } => self.sew_centres(piece, gesture),
            cmd @ (Command::SetZip { .. }
            | Command::SetFly { .. }
            | Command::SetSlit { .. }
            | Command::SetFlounce { .. }
            | Command::SetCollar { .. }
            | Command::SetBias { .. }
            | Command::SetFrontZip { .. }
            | Command::SetCuff { .. }
            | Command::SetElastic { .. }) => self.set_opening(&cmd),
            Command::SetPocket { curve, on, gesture } => self.set_pocket(curve, on, gesture),
            Command::SetButtons { curve, mm, gesture } => self.set_buttons(curve, mm, gesture),
            Command::DeleteSelection { gesture } => self.delete_selection(gesture),
            Command::SelectPiece { id } => self.select_piece(id),
            Command::SelectCurve { id } => self.select_curve(id),
            Command::SetAnchors { enabled } => self.set_anchors(enabled),
            Command::LoadDocument { json } => self.load_document(&json, false),
            Command::OpenExample { json } => self.load_document(&json, true),
            Command::PatternPointer {
                phase,
                gesture,
                at_mm,
                target,
            } => self.pattern_pointer(phase, gesture, at_mm, target),
            Command::PreviewPrint { paper, sizes } => self.preview_print(paper, *sizes),
            Command::ExportPdf {
                paper,
                title,
                sizes,
            } => self.request_export(paper, title, *sizes),
            Command::SaveDocument {} => self.save_document(),
            Command::TraceReference { line } => self.trace_reference(line),
            Command::SetWorn { .. } | Command::Redrape {} => self.drape_command(&cmd),
            Command::CheckSizes {} => self.sizes.request(),
            Command::DrawSketch { json, gesture } => self.sketch.request(json, gesture),
        }
    }

    /// [`Command::SetLanguage`].
    fn set_language(&mut self, lang: Lang) {
        self.lang = lang;
        self.print_stale = true;
    }

    /// [`Command::SelectCurve`].
    fn select_curve(&mut self, id: CurveId) {
        match self.doc.lines.curve(id) {
            Some(curve) => {
                let kind = curve.kind;
                self.interaction.selection = Some(SelectionView::Curve { id, kind });
                self.held = self.interaction.selection;
            }
            None => self.reject(RejectReason::UnknownId, format!("curve {}", id.0)),
        }
    }

    /// Selects piece `id`, if the document has it.
    fn select_piece(&mut self, id: PieceId) {
        if self.doc.pieces.get(id).is_some() {
            self.interaction.selection = Some(SelectionView::Piece { id });
        } else {
            self.reject(RejectReason::UnknownId, format!("piece {}", id.0));
        }
    }

    /// Writes the project file of the document into the buffer of
    /// [`Engine::take_document`] ([`Command::SaveDocument`]). Not an undo step.
    #[cold]
    #[inline(never)]
    fn save_document(&mut self) {
        let _span = tracing::info_span!("save_document").entered();
        file::write_project(&self.doc, self.body_stamp(), &mut self.saved);
        let bytes = u32::try_from(self.saved.len()).unwrap_or(u32::MAX);
        self.events.push(Event::DocumentReady { bytes });
    }

    /// Hands over the project file of the last [`Command::SaveDocument`] (announced by
    /// [`Event::DocumentReady`]) and releases it: a second call gives an empty string.
    pub fn take_document(&mut self) -> String {
        std::mem::take(&mut self.saved)
    }

    /// Which body the documents of this engine are on: what a project file carries (D47).
    pub fn body_stamp(&self) -> BodyStamp {
        BodyStamp::of(self.scene.body.asset())
    }

    /// Queues the export of [`Command::ExportPdf`] for the end of the graph of this frame,
    /// after every command of the queue: the PDF is that of the document they leave.
    #[cold]
    #[inline(never)]
    fn request_export(&mut self, paper: Paper, title: Option<Box<str>>, mut sizes: Vec<u32>) {
        if let Some(t) = &title
            && check_piece_name(t).is_err()
        {
            self.reject(RejectReason::InvalidName, format!("title {t:?}"));
            return;
        }
        // A later export takes the place of one still waiting.
        self.nested_request = None;
        let title = title.map(String::from);
        if sizes.is_empty() {
            self.export_request = Some((paper, title));
            return;
        }
        self.export_request = None;
        if let Some(&size) = sizes.iter().find(|&&s| !SizesScene::is_size(s)) {
            self.reject_sizes(SizesRefusal::UnknownSize { size });
            return;
        }
        nested_order(&mut sizes);
        self.nested_request = Some(NestedRequest {
            paper,
            title,
            sizes,
        });
        self.sizes.request();
    }

    /// Opens the document of `json` in place of the current one, as one undo step (see
    /// [`Command::LoadDocument`]). Everything derived follows from `Dirty::ALL`: the body
    /// takes the document's measurements, the curves, the cut, the pieces and the table start
    /// again from it. An `example` keeps the body as it is ([`Command::OpenExample`]).
    // Cold and out of line: inlined into `Engine::execute`, its parsing and checks pushed
    // `Engine::edit`, `Engine::changed` and `History::undo` out of line on the hot path of
    // the bus (benchmarks `core/edit_merged`, `core/undo_redo`, D-M2 "benchmark del core").
    #[cold]
    #[inline(never)]
    fn load_document(&mut self, json: &str, example: bool) {
        let mut doc = match file::read_project(json, self.body_stamp()) {
            Ok(doc) => doc,
            Err(err) => {
                self.reject_document(&err);
                return;
            }
        };
        if example {
            // An example is the garment, not the body: it goes on the body the user has
            // (Command::OpenExample). Its base is the engine's: `read_project` checked it.
            doc.avatar = self.doc.avatar;
        }
        if let Err(detail) = self.check_on_body(&doc) {
            self.reject_document(&FileError::Invalid(detail));
            return;
        }
        self.history.close_gesture();
        let edit = Edit::ReplaceDocument { doc: Box::new(doc) };
        match self
            .history
            .apply_labeled(&mut self.doc, edit, None, Some(EditLabel::LoadDocument))
        {
            Ok(dirty) => self.changed(dirty),
            Err(err) => {
                self.reject(err.into(), format!("{err}: loadDocument"));
                return;
            }
        }
        self.forget_interaction();
        self.hems_to_tell = !example;
    }

    /// What was selected or under the pointer belongs to the document of before: after a
    /// whole document takes the place of the current one.
    fn forget_interaction(&mut self) {
        self.interaction.selection = None;
        self.clear_hover();
        self.tool = ToolDrag::Idle;
        self.piece_tap = None;
        self.table = TableDrag::Idle;
    }

    /// What the deserialization of a [`Document`] cannot check: that its body is the one the
    /// engine has, and that every anchor and seed is on a triangle of it.
    fn check_on_body(&self, doc: &Document) -> Result<(), String> {
        if doc.avatar.base != self.doc.avatar.base {
            return Err(format!("unknown base body {}", doc.avatar.base));
        }
        let body = &self.scene.body;
        let lines = &doc.lines;
        for (&id, &at) in lines.node_ids().iter().zip(lines.node_anchors()) {
            if body.surface_point(at).is_none() {
                return Err(format!("node {} is off the body", id.0));
            }
        }
        for piece in doc.pieces.iter() {
            if body.surface_point(piece.seed).is_none() {
                return Err(format!("the seed of piece {} is off the body", piece.id.0));
            }
        }
        Ok(())
    }

    /// `true` while a pointer gesture of the line tool may still edit the document: pressed,
    /// drawing or moving. Orbiting, or a gesture that only waits for its end, is not.
    fn tool_gesture_open(&self) -> bool {
        self.line_gesture_open() || self.table.edits()
    }

    /// `true` while a pointer gesture of the line tool on the body may still edit the
    /// document.
    fn line_gesture_open(&self) -> bool {
        self.pointer_gesture.is_some()
            && !matches!(self.tool, ToolDrag::Idle | ToolDrag::Passive { .. })
    }

    fn edit(&mut self, edit: Edit, gesture: Option<GestureId>) {
        let label = edit.label();
        // D23: the core produces line edits (and allocates their ids) from pointer gestures;
        // the UI cannot send them. The one exception is the kind of a curve, which has no
        // geometry to compute: the contextual bar sends it (T19, T23).
        // A piece name is typed in its field (T11): like a measurement, its edits merge. The
        // form is a switch of the body panel (M2-F03), a measurement of a kind; the ease a
        // slider of it (M3-T31a), one undo step per gesture. The copies of
        // a piece are a switch, allowances and drops values of the selected edge (T24). The
        // mirror is a switch of the lines, the kind of a centre edge a tap on the table
        // (M3-T11). The opening of an edge is closed with a double tap and "Arriccia" is a
        // switch (M3-T23); its handles are dragged through the table. A fabric is a tap on
        // its preset (M4-T22): one undo step per tap.
        let kind = matches!(
            edit,
            Edit::SetCurveKind { .. }
                | Edit::SetPieceCopies { .. }
                | Edit::SetSymmetry { .. }
                | Edit::SetFabric { .. }
                | Edit::SetEdgeCentre { .. }
                | Edit::SetEdgeGathered { .. }
        );
        if !kind
            && !matches!(
                edit,
                Edit::SetMeasurement { .. }
                    | Edit::SetForm { .. }
                    | Edit::SetEase { .. }
                    | Edit::SetPieceName { .. }
                    | Edit::SetEdgeAllowance { .. }
                    | Edit::SetCurveDrop { .. }
                    | Edit::SetEdgeSpread { .. }
                    | Edit::SetClosure { .. }
                    | Edit::SetSlit { .. }
                    | Edit::SetPocket { .. }
                    | Edit::SetBand { .. }
                    | Edit::SetFacing { .. }
            )
        {
            self.reject(
                RejectReason::Malformed,
                format!("line edits are produced by the core: {label:?}"),
            );
            return;
        }
        if matches!(edit, Edit::SetSymmetry { on: true }) && self.refuse_mirror() {
            return;
        }
        // The double tap that closes an opening (M3-T23): for a hem, on the whole line.
        if let Edit::SetEdgeSpread { edge, ratio } = edit {
            self.set_spread(edge, ratio, gesture);
            return;
        }
        // The length of a closure and the height of a band go by steps here and not in the
        // document, which must take back any value read from a file.
        let edit = match edit {
            Edit::SetClosure { curve, closure } => Edit::SetClosure {
                curve,
                closure: closure.map(Closure::stepped),
            },
            Edit::SetSlit { curve, slit } => Edit::SetSlit {
                curve,
                slit: slit.map(Slit::stepped),
            },
            Edit::SetBand { curve, mm } => Edit::SetBand {
                curve,
                mm: mm.map(crate::bands::stepped_band),
            },
            Edit::SetCuff { curve, mm } => Edit::SetCuff {
                curve,
                mm: mm.map(crate::bands::stepped_cuff),
            },
            edit => edit,
        };
        let line = halves::moves_lines(&edit);
        match self.history.apply(&mut self.doc, edit, gesture) {
            Ok(dirty) => {
                self.note_lines(line, dirty);
                self.changed(dirty);
            }
            Err(err) => self.reject(err.into(), format!("{err}: {label:?}")),
        }
        // A tap on a button: its step is complete.
        if kind && let Some(gesture) = gesture {
            self.end_gesture(gesture);
        }
    }

    /// `true` if the mirror cannot be turned on: the document has something on the right half
    /// (see [`mirror`]). The refusal is reported.
    #[cold]
    #[inline(never)]
    fn refuse_mirror(&mut self) -> bool {
        if self.doc.symmetry {
            return false;
        }
        self.sync_scene();
        let Some((what, id)) = self.right_side() else {
            return false;
        };
        self.reject(RejectReason::RightSide, format!("{what} {id} on the right"));
        true
    }

    /// The five measurements of a size, as one undo step labelled with the size (D22). Sizes
    /// outside the table are rejected as `outOfRange`.
    fn apply_size(&mut self, size: u32, gesture: GestureId) {
        let Some(row) = SizeRow::of(size) else {
            self.reject(RejectReason::OutOfRange, format!("size {size}"));
            return;
        };
        let entries = row
            .entries()
            .map(|(key, value_mm)| (Measurement::from_mesh(key), value_mm));
        // Checked first: a size is applied whole or not at all.
        if let Some(Err(err)) = entries
            .iter()
            .map(|&(key, value_mm)| doc::validate(key, value_mm))
            .find(Result::is_err)
        {
            self.reject(err.into(), format!("{err}: size {size}"));
            return;
        }
        let label = Some(EditLabel::ApplySize { size });
        for (key, value_mm) in entries {
            let edit = Edit::SetMeasurement { key, value_mm };
            match self
                .history
                .apply_labeled(&mut self.doc, edit, Some(gesture), label)
            {
                Ok(dirty) => {
                    self.note_lines(false, dirty);
                    self.changed(dirty);
                }
                Err(err) => self.reject(err.into(), format!("{err}: size {size}")),
            }
        }
        // A tap: the step is complete.
        self.end_gesture(gesture);
    }

    /// The centres of `piece` the table cannot lay on the fold become seams, as one undo step
    /// ([`Command::SewCentres`]).
    fn sew_centres(&mut self, piece: PieceId, gesture: GestureId) {
        if self.doc.pieces.get(piece).is_none() {
            self.reject(RejectReason::UnknownId, format!("piece {}", piece.0));
            return;
        }
        for curve in self
            .scene
            .pattern
            .centres_to_sew(piece)
            .into_iter()
            .flatten()
        {
            let edit = Edit::SetEdgeCentre {
                edge: EdgeKey { piece, curve },
                kind: Some(crate::CentreKind::Seam),
            };
            match self.history.apply(&mut self.doc, edit, Some(gesture)) {
                Ok(dirty) => self.changed(dirty),
                Err(err) => self.reject(err.into(), format!("{err}: piece {}", piece.0)),
            }
        }
        // A tap: the step is complete.
        self.end_gesture(gesture);
    }

    /// Applies a line or piece edit produced by the core (D23), checking its anchor or seed
    /// against the body: a point on a face the body does not have is `invalidAnchor`. It
    /// takes effect on the derived data at the next [`Engine::update_graph`].
    ///
    /// The line and piece tools produce these from pointer gestures; tests, benchmarks and
    /// examples build documents with it. The UI cannot reach it: `Command::Edit` accepts
    /// measurements, `setForm`, `setCurveKind` and `setPieceName` only.
    ///
    /// # Errors
    /// The reason the edit was rejected; the document is then unchanged.
    pub fn apply_line_edit(
        &mut self,
        edit: Edit,
        gesture: Option<GestureId>,
        label: EditLabel,
    ) -> Result<(), RejectReason> {
        if let Edit::AddNode { at, .. }
        | Edit::MoveNode { at, .. }
        | Edit::AddPiece { seed: at, .. } = edit
            && self.scene.body.surface_point(at).is_none()
        {
            return Err(RejectReason::InvalidAnchor);
        }
        let line = halves::moves_lines(&edit);
        let dirty = self
            .history
            .apply_labeled(&mut self.doc, edit, gesture, Some(label))?;
        self.note_lines(line, dirty);
        self.changed(dirty);
        Ok(())
    }

    /// A new piece id for an edit the core produces; `None` once the ids are exhausted.
    /// Above every piece of the document and every piece its settings of the cutting name
    /// (D39).
    pub fn new_piece_id(&mut self) -> Option<PieceId> {
        self.ids.piece(&self.doc)
    }

    /// A new node id for an edit the core produces; `None` once the ids are exhausted.
    pub fn new_node_id(&mut self) -> Option<NodeId> {
        self.ids.node(&self.doc.lines)
    }

    /// A new curve id for an edit the core produces; `None` once the ids are exhausted.
    /// Above every curve of the document and every line its edge settings name (D39).
    pub fn new_curve_id(&mut self) -> Option<CurveId> {
        self.ids.curve(&self.doc.lines, &self.doc.edges)
    }

    /// `cancelGesture`: the sketch of `gesture` withdrawn or its garment discarded, the open
    /// block of `gesture` reverted, a drag of the table of `gesture` dropped.
    fn cancel_command(&mut self, gesture: GestureId) {
        if self.cancel_sketch(gesture) {
            return;
        }
        self.cancel_gesture(gesture);
        if self.table.gesture() == Some(gesture) {
            self.table = TableDrag::Idle;
            self.drop_slider();
            self.drop_slit();
            self.refresh_gesture_active();
        }
    }

    fn cancel_gesture(&mut self, gesture: GestureId) {
        let dirty = self.history.cancel_gesture(&mut self.doc, gesture);
        self.changed(dirty);
    }

    /// Closes the open block of `gesture`, keeping its edits. Nothing if it is not open.
    fn end_gesture(&mut self, gesture: GestureId) {
        self.end_cuff(gesture);
        if self.history.open_gesture() == Some(gesture) {
            self.history.close_gesture();
        }
    }

    fn undo(&mut self) {
        match self.history.undo(&mut self.doc) {
            Some(dirty) => self.changed(dirty),
            None => self.reject(RejectReason::NothingToUndo, String::new()),
        }
    }

    fn redo(&mut self) {
        match self.history.redo(&mut self.doc) {
            Some(dirty) => self.changed(dirty),
            None => self.reject(RejectReason::NothingToRedo, String::new()),
        }
    }

    /// The gesture life cycle of D23. Orbit and pan drags (and the tool in body mode, D26)
    /// move the camera; in the lines mode the tool role drives the line tool, and a tool drag
    /// from the background orbits.
    fn pointer(
        &mut self,
        phase: PointerPhase,
        gesture: GestureId,
        role: PointerRole,
        device: PointerDevice,
        at: Vec2,
    ) {
        match phase {
            PointerPhase::Down => {
                // A gesture of the table without its `up`: keep what it did.
                if let Some(open) = self.table.gesture() {
                    self.end_gesture(open);
                    self.table = TableDrag::Idle;
                }
                // A `down` without the `up` of the previous gesture: keep what it did, unless
                // it is a line too short to be one (review M1-1, m7).
                if let Some(previous) = self.pointer_gesture.replace(gesture)
                    && previous != gesture
                {
                    if self.short_line(previous) {
                        self.cancel_gesture(previous);
                        self.interaction.selection = None;
                    } else {
                        self.end_gesture(previous);
                    }
                }
                self.tool = ToolDrag::Idle;
                // The lines are edited in the lines mode, and moved and bent beside the table.
                let edits = matches!(self.interaction.mode, Mode::Lines | Mode::Pattern);
                let mut kind = DragKind::of(role, !edits);
                if role == PointerRole::Tool && edits && self.tool_down(gesture, device, at) {
                    kind = Some(DragKind::Orbit);
                }
                // With a garment on, a press in the body mode is nobody's until it is known
                // whether the cloth is under it (`hand`).
                self.settle_press();
                if role != PointerRole::Tool {
                    self.forget_hand();
                } else if self.hand_down(gesture, device, at) {
                    kind = None;
                }
                // The piece tool: a tap acts at the `up`; a drag orbits. Beside the table a
                // tap selects the piece touched, and a drag moves or bends lines as above.
                self.piece_tap = (role == PointerRole::Tool
                    && matches!(self.interaction.mode, Mode::Pieces | Mode::Pattern))
                .then_some(PieceTap {
                    gesture,
                    device,
                    start: at,
                    moved: false,
                });
                self.view.drag_start(gesture, kind, at);
            }
            PointerPhase::Move => {
                self.view.drag_move(gesture, at);
                self.hand_move(gesture, at);
                self.tool_move(gesture, at);
                self.piece_move(gesture, at);
            }
            PointerPhase::Up => {
                // Before the end of the drag: the hand may give the gesture to the camera.
                self.hand_move(gesture, at);
                self.view.drag_move(gesture, at);
                self.view.drag_end(gesture);
                // The last position counts: a stroke may arrive as a `down` and an `up`.
                self.tool_move(gesture, at);
                self.piece_move(gesture, at);
                let tool =
                    self.tool_up(gesture, at) | self.piece_up(gesture) | self.hand_up(gesture);
                self.end_gesture(gesture);
                self.release_pointer(gesture);
                if tool {
                    self.hover_after(device, at);
                }
            }
            PointerPhase::Cancel => {
                // The camera is view state: a cancelled drag leaves it where it is.
                self.view.drag_end(gesture);
                self.hand_cancel(gesture);
                self.cancel_gesture(gesture);
                if self.tool.gesture() == Some(gesture) {
                    self.tool = ToolDrag::Idle;
                    self.drop_slider();
                    self.set_snap(None);
                }
                if self.piece_tap.is_some_and(|tap| tap.gesture == gesture) {
                    self.piece_tap = None;
                }
                self.release_pointer(gesture);
            }
        }
        self.refresh_gesture_active();
    }

    /// `true` between the `down` and the `up` of a gesture on the body or on the table.
    fn refresh_gesture_active(&mut self) {
        self.interaction.gesture_active =
            self.pointer_gesture.is_some() || self.table.gesture().is_some();
    }

    /// The gesture life cycle of the table (see [`Command::PatternPointer`] and
    /// [`crate::tool::table`]).
    // Out of line: inlined into `Engine::execute` it would weigh on the hot commands of the
    // bus (benchmarks `core/edit_merged`, `core/undo_redo`).
    #[inline(never)]
    fn pattern_pointer(
        &mut self,
        phase: PointerPhase,
        gesture: GestureId,
        at_mm: [f32; 2],
        target: PatternTarget,
    ) {
        if self.interaction.mode != Mode::Pattern {
            return;
        }
        let at = DVec2::new(f64::from(at_mm[0]), f64::from(at_mm[1]));
        match phase {
            PointerPhase::Down => {
                // One gesture edits at a time: a finger on the table while the pen draws.
                if self.line_gesture_open() {
                    return;
                }
                // A `down` without the `up` of the previous gesture: keep what it did.
                if let Some(open) = self.table.gesture()
                    && open != gesture
                {
                    self.end_gesture(open);
                }
                self.table_selection = self.interaction.selection;
                self.table = self.table_down(gesture, at, target);
            }
            PointerPhase::Move => {
                if self.table.gesture() == Some(gesture) {
                    self.table_move(at);
                }
            }
            PointerPhase::Up => {
                if self.table.gesture() == Some(gesture) {
                    self.table_move(at);
                    match self.table {
                        TableDrag::Tap { target, .. } => self.table_tap(target),
                        TableDrag::Slider { .. } => self.slider_up(gesture),
                        TableDrag::Slit { .. } => self.slit_up(gesture),
                        _ => {}
                    }
                    self.end_gesture(gesture);
                    self.table = TableDrag::Idle;
                }
            }
            PointerPhase::Cancel => {
                if self.table.gesture() == Some(gesture) {
                    self.cancel_gesture(gesture);
                    self.drop_slider();
                    self.drop_slit();
                    self.table = TableDrag::Idle;
                    // The first finger of a pinch, or a drag given up, chooses nothing.
                    self.interaction.selection = self.table_selection;
                }
            }
        }
        self.refresh_gesture_active();
    }

    /// The `down` of the table: a margin or a free edge starts a drag and is selected; the
    /// rest waits for the `up`.
    fn table_down(&mut self, gesture: GestureId, at: DVec2, target: PatternTarget) -> TableDrag {
        let tap = TableDrag::Tap { gesture, target };
        let slider = matches!(target, PatternTarget::Closure { .. });
        if !slider {
            self.forget_slider_tap();
        }
        let slit = matches!(target, PatternTarget::Slit { .. });
        if !slit {
            self.drop_slit();
        }
        let Some(edge) = target.edge() else {
            return tap;
        };
        if self.doc.pieces.get(edge.piece).is_none() || !self.edge_line(edge.curve) {
            self.reject(
                RejectReason::UnknownId,
                format!("edge {}/{}", edge.piece.0, edge.curve.0),
            );
            return tap;
        }
        if slider {
            let piece = edge.piece;
            return if self.slider_down_table(edge, at) {
                TableDrag::Slider { gesture, piece }
            } else {
                tap
            };
        }
        if slit {
            let piece = edge.piece;
            return if self.slit_down(edge, at) {
                TableDrag::Slit { gesture, piece }
            } else {
                tap
            };
        }
        let view = self.scene.pattern.view();
        let Some(hem) = table::edge_is_hem(view, edge) else {
            return tap;
        };
        self.interaction.selection = Some(SelectionView::Edge {
            piece: edge.piece,
            curve: edge.curve,
        });
        match target {
            PatternTarget::Margin { .. } => {
                match table::seam_distance(view, self.scene.pattern.geometry(), edge, at) {
                    Some(grab_mm) => TableDrag::Margin {
                        gesture,
                        edge,
                        from_mm: self.scene.pattern.allowance(edge, &self.doc.edges),
                        grab_mm,
                    },
                    None => tap,
                }
            }
            PatternTarget::Edge { .. } if hem => TableDrag::Hem {
                gesture,
                curve: edge.curve,
                from_mm: self.doc.edges.drop(edge.curve),
                start_y: at.y,
                refused: None,
            },
            PatternTarget::Spread { end, .. } => self.spread_down(gesture, edge, end, at, hem, tap),
            _ => tap,
        }
    }

    /// The `down` at `at` on a handle of the opening of `edge` (D51): the drag starts from
    /// the value of the document, along the edge at that end as the table shows it. A hem
    /// without "Arriccia" drags the fan of its line (D59), at the rate the piece under the
    /// finger opens, measured once here.
    fn spread_down(
        &mut self,
        gesture: GestureId,
        edge: EdgeKey,
        end: EdgeEnd,
        at: DVec2,
        hem: bool,
        tap: TableDrag,
    ) -> TableDrag {
        let view = self.scene.pattern.view();
        let Some((_, dir, base_mm)) =
            table::spread_grip(view, self.scene.pattern.geometry(), edge, end)
        else {
            return tap;
        };
        let edges = &self.doc.edges;
        // An elastic opens it already: the finger goes on from there, not from the line as traced.
        let elastic = self.scene.pattern.elastic_ratio(edge);
        if !hem || elastic.is_some() || edges.gathered(edge) {
            return TableDrag::Spread {
                gesture,
                edge,
                from: edges.spread(edge).max(elastic.unwrap_or(1.0)),
                base_mm,
                start: at,
                dir,
            };
        }
        let ratios = line_ratios(view, edges, edge.curve).next().is_some();
        // What the piece shows: opened by the fan, or by a ratio the fan would hide.
        let shown = view
            .pieces
            .iter()
            .find(|p| p.id == edge.piece)
            .and_then(|p| p.edges.iter().find(|e| e.hem && e.curve == edge.curve))
            .filter(|e| e.spread > 1.0)
            .map(|e| e.turn_deg);
        let from = edges.fan(edge.curve);
        let pattern = &mut self.scene.pattern;
        let base_deg = pattern
            .spread_fan(edge.piece, edge.curve, 1.0)
            .unwrap_or(0.0);
        let open = FAN_RATE_RATIOS.into_iter().find_map(|r| {
            pattern
                .spread_fan(edge.piece, edge.curve, r)
                .map(|deg| (r, deg))
        });
        // The pieces of the line with the fan each has closed: where the garment turns by a
        // quarter, a half… is where their true sum does (M3 review C, M2).
        let mut line = [(PieceId(0), 0.0); table::FAN_LINE_PIECES];
        let mut count = 0;
        let view = self.scene.pattern.view();
        let edges = &self.doc.edges;
        let pieces = table::line_pieces(view, edge.curve, |piece| {
            edges.gathered(EdgeKey {
                piece,
                curve: edge.curve,
            })
        });
        for (slot, piece) in line.iter_mut().zip(pieces) {
            *slot = piece;
            count += 1;
        }
        let mut bases = [(0.0, 0.0); table::FAN_LINE_PIECES];
        let pattern = &mut self.scene.pattern;
        for (base, &(piece, copies)) in bases.iter_mut().zip(&line[..count]) {
            let deg = pattern.spread_fan(piece, edge.curve, 1.0).unwrap_or(0.0);
            *base = (deg, copies);
        }
        let drag = FanDrag::new(base_deg, base_deg, open, base_mm, &bases[..count]);
        // Closed, the finger starts where the line is: at the smallest fan of its pieces.
        let from_deg = from.or(shown).unwrap_or(drag.base_deg);
        TableDrag::Fan {
            gesture,
            edge,
            from,
            drag: FanDrag { from_deg, ..drag },
            start: at,
            dir,
            ratios,
            wrote: false,
        }
    }

    /// Sets the opening of `edge` to `ratio` in the step of `gesture`: for a hem (as the
    /// table shows it), on every piece with a hem along the line, in the order of the table,
    /// so that the line is opened alike (a value of the line, as a drop). On a hem the fan
    /// of the line (D59) goes too when the ratio would not show under it, "Arriccia" off, and
    /// on the double tap (`None`), which closes the line whatever opened it. A ratio out of
    /// range is refused before anything is written. The history
    /// merges each setting into its own entry of the step (`MergeKey::Spread`,
    /// `MergeKey::Fan`). Allocates nothing once the history has grown.
    fn set_spread(&mut self, edge: EdgeKey, ratio: Option<f64>, gesture: Option<GestureId>) {
        // Checked before anything is written: a ratio refused leaves the fan of the line and
        // the history as they were (M3 review C, m1).
        if let Some(Err(err)) = ratio.map(crate::pieces::validate_spread) {
            self.reject(err.into(), format!("{err}: {:?}", EditLabel::SetSpread));
            return;
        }
        let view = self.scene.pattern.view();
        let hem = table::edge_is_hem(view, edge) == Some(true);
        let mut dirty = Dirty::NONE;
        let mut failed = None;
        let fan = hem
            && self.doc.edges.fan(edge.curve).is_some()
            && (ratio.is_none()
                || !(self.doc.edges.gathered(edge)
                    || self.scene.pattern.elastic_ratio(edge).is_some()));
        let close = fan.then_some(Edit::SetHemFan {
            curve: edge.curve,
            deg: None,
        });
        // Not a hem (or not on the table): that edge alone, checked by the document.
        let alone = (!hem).then_some(edge.piece);
        let line = view
            .pieces
            .iter()
            .filter(|p| hem && p.edges.iter().any(|e| e.hem && e.curve == edge.curve))
            .map(|p| p.id);
        let spreads = alone
            .into_iter()
            .chain(line)
            .map(|piece| Edit::SetEdgeSpread {
                edge: EdgeKey {
                    piece,
                    curve: edge.curve,
                },
                ratio,
            });
        for edit in close.into_iter().chain(spreads) {
            match self.history.apply(&mut self.doc, edit, gesture) {
                Ok(d) => dirty |= d,
                Err(err) => {
                    failed = Some(err);
                    break;
                }
            }
        }
        self.changed(dirty);
        if let Some(err) = failed {
            self.reject(err.into(), format!("{err}: {:?}", EditLabel::SetSpread));
        }
    }

    /// Sets the fan of the line of `edge` to `deg` in the step of `gesture` (D59): one edit
    /// for all its pieces. With `ratios`, the ratios of the pieces of the line without
    /// "Arriccia" go too, which the fan hides and which would come back once it is closed.
    /// Allocates nothing once the history has grown.
    fn set_fan(&mut self, edge: EdgeKey, deg: Option<f64>, ratios: bool, gesture: GestureId) {
        let curve = edge.curve;
        let same = self.doc.edges.fan(curve).map(f64::to_bits) == deg.map(f64::to_bits);
        let fan = (!same).then_some(Edit::SetHemFan { curve, deg });
        let view = self.scene.pattern.view();
        let edges = &self.doc.edges;
        let mut dirty = Dirty::NONE;
        let mut failed = None;
        // At most the pieces of a line: the ratios to close are read before any is written.
        let mut close = [None; FAN_RATIO_CLOSES];
        if ratios {
            for (slot, piece) in close.iter_mut().zip(line_ratios(view, edges, curve)) {
                *slot = Some(piece);
            }
        }
        let closes = close
            .into_iter()
            .flatten()
            .map(|piece| Edit::SetEdgeSpread {
                edge: EdgeKey { piece, curve },
                ratio: None,
            });
        for edit in fan.into_iter().chain(closes) {
            match self.history.apply(&mut self.doc, edit, Some(gesture)) {
                Ok(d) => dirty |= d,
                Err(err) => {
                    failed = Some(err);
                    break;
                }
            }
        }
        if let TableDrag::Fan { wrote, .. } = &mut self.table {
            *wrote |= dirty != Dirty::NONE;
        }
        self.changed(dirty);
        if let Some(err) = failed {
            self.reject(err.into(), format!("{err}: {:?}", EditLabel::SetSpread));
        }
    }

    /// A `move` of a drag of the table: the new value, merged into the gesture's undo step.
    fn table_move(&mut self, at: DVec2) {
        let (gesture, edit) = match self.table {
            TableDrag::Margin {
                gesture,
                edge,
                from_mm,
                grab_mm,
            } => {
                let view = self.scene.pattern.view();
                let geometry = self.scene.pattern.geometry();
                let Some(distance) = table::seam_distance(view, geometry, edge, at) else {
                    return;
                };
                let mm = table::dragged_allowance(from_mm, grab_mm, distance);
                (gesture, Edit::SetEdgeAllowance { edge, mm: Some(mm) })
            }
            TableDrag::Hem {
                gesture,
                curve,
                from_mm,
                start_y,
                refused: _,
            } => {
                let want = table::dragged_drop(from_mm, start_y, at.y);
                let now = self.doc.edges.drop(curve);
                let (pattern, edges) = (&mut self.scene.pattern, &self.doc.edges);
                let (mm, refused) =
                    table::fitted_drop(now, want, |mm| pattern.hem_refusal(curve, mm, edges));
                if let TableDrag::Hem { refused: held, .. } = &mut self.table {
                    *held = refused;
                }
                if mm.to_bits() == now.to_bits() {
                    return;
                }
                (gesture, Edit::SetCurveDrop { curve, mm })
            }
            TableDrag::Spread {
                gesture,
                edge,
                from,
                base_mm,
                start,
                dir,
            } => {
                let travel = (at - start).dot(dir);
                let ratio = table::dragged_spread(from, base_mm, travel);
                // `Some(1)` at ×1, not `None`: a drag back to the start leaves no step.
                self.set_spread(edge, Some(ratio), Some(gesture));
                return;
            }
            TableDrag::Fan {
                gesture,
                edge,
                from,
                drag,
                start,
                dir,
                ratios,
                wrote,
            } => {
                let deg = match table::dragged_fan(drag, (at - start).dot(dir)) {
                    FanMove::Hold if !wrote => return,
                    // Back at the start: the value it started from, as a fan if it was a
                    // ratio (closed by now). Not checked: a drag back leaves the document as
                    // it was, a fan that no longer fits too.
                    FanMove::Hold if ratios => {
                        (drag.from_deg > 0.0).then_some(drag.from_deg.min(MAX_FAN_DEG))
                    }
                    FanMove::Hold => from,
                    // Stops at the last fan every piece of the line takes (M3 review C, M1).
                    FanMove::Set(want) => {
                        let curve = edge.curve;
                        let now = self.doc.edges.fan(curve);
                        let (pattern, edges) = (&mut self.scene.pattern, &self.doc.edges);
                        if want.unwrap_or(0.0) <= now.unwrap_or(0.0) {
                            // Dragged in, at the last that keeps the hems (M7).
                            table::narrowed_fan(now, want, |deg| {
                                pattern.fan_hem_refusal(curve, deg, edges).is_some()
                            })
                        } else {
                            table::fitted_fan(now, want, |deg| {
                                pattern.fan_refusal(curve, deg, edges)
                            })
                        }
                    }
                };
                self.set_fan(edge, deg, ratios, gesture);
                return;
            }
            TableDrag::Slider { gesture, piece } => {
                self.slider_move_table(gesture, piece, at);
                return;
            }
            TableDrag::Slit { gesture, piece } => {
                self.slit_move(gesture, piece, at);
                return;
            }
            TableDrag::Idle | TableDrag::Tap { .. } => return,
        };
        let label = edit.label();
        match self.history.apply(&mut self.doc, edit, Some(gesture)) {
            Ok(dirty) => self.changed(dirty),
            Err(err) => self.reject(err.into(), format!("{err}: {label:?}")),
        }
    }

    /// A tap on the table: on a piece it selects the piece, between the pieces it deselects.
    /// A margin or an edge was selected at the `down`.
    fn table_tap(&mut self, target: PatternTarget) {
        match target {
            PatternTarget::None {} => self.interaction.selection = None,
            PatternTarget::Piece { piece } => {
                if self.doc.pieces.get(piece).is_some() {
                    self.interaction.selection = Some(SelectionView::Piece { id: piece });
                } else {
                    self.reject(RejectReason::UnknownId, format!("piece {}", piece.0));
                }
            }
            PatternTarget::Edge { .. }
            | PatternTarget::Margin { .. }
            | PatternTarget::Spread { .. }
            | PatternTarget::Closure { .. }
            | PatternTarget::Slit { .. } => {}
        }
    }

    /// A `move` (or the position of the `up`) of the piece tool: farther than the drag radius
    /// from the `down`, the gesture is an orbit and no longer a tap.
    fn piece_move(&mut self, gesture: GestureId, at: Vec2) {
        if let Some(tap) = &mut self.piece_tap
            && tap.gesture == gesture
            && at.distance(tap.start) > radii(tap.device).drag_px
        {
            tap.moved = true;
        }
    }

    /// The `up` of the piece tool. A tap on a free region makes it a piece, with the seed at
    /// the point touched, clear of the lines (`AddPiece`, in the step of `gesture`), and selects it; on a piece
    /// it selects the piece; on the head, a hand or a foot it is refused (`notWearable`); off
    /// the body it deselects. Beside the table it only selects the piece touched, or nothing.
    /// With the garment drawn ([`Engine::garment_drawn`]) it works as with it off: a free
    /// region touched is bare body beside the garment (a sleeve on the arm), and the new
    /// piece is put on with the rest (D118, in place of M4-b M4).
    /// Returns `true` if the gesture was the tool's.
    fn piece_up(&mut self, gesture: GestureId) -> bool {
        let Some(tap) = self.piece_tap.take_if(|tap| tap.gesture == gesture) else {
            return false;
        };
        if tap.moved {
            return true;
        }
        self.sync_pieces();
        let Some(point) = self.body_point(tap.start, tap.device) else {
            self.interaction.selection = None;
            return true;
        };
        let mut target = self.scene.pieces.target(point);
        if self.interaction.mode == Mode::Pattern {
            // Beside the table a tap only selects: the piece lights up on the body and on
            // the table together (D41). Pieces are made in the pieces mode.
            self.interaction.selection = match target {
                PieceTarget::Piece(id) => Some(SelectionView::Piece { id }),
                PieceTarget::Free | PieceTarget::Unknown | PieceTarget::NotWearable => None,
            };
            return true;
        }
        if target == PieceTarget::Unknown && !self.scene.body.zone(point.face).is_wearable() {
            // No regions yet (no cut): the face touched is all that is known (D33).
            target = PieceTarget::NotWearable;
        }
        match target {
            PieceTarget::Piece(id) => {
                self.interaction.selection = Some(SelectionView::Piece { id });
            }
            PieceTarget::NotWearable => {
                self.interaction.selection = None;
                self.reject(
                    RejectReason::NotWearable,
                    "the region holds the head, a hand or a foot".to_owned(),
                );
            }
            // Without regions yet (no cut) the piece waits for them, like a loaded one; on
            // the head, a hand or a foot it is refused above.
            PieceTarget::Free | PieceTarget::Unknown => {
                let Some(id) = self.new_piece_id() else {
                    self.reject(RejectReason::OutOfRange, "no piece ids left".to_owned());
                    return true;
                };
                // Beside a line it goes to the middle of the region: see `halves`.
                let region = self.scene.pieces.last_cut();
                let region = region
                    .filter(|_| target == PieceTarget::Free)
                    .and_then(|cut| cut.region_at(point));
                let body = &self.scene.body;
                let surface = (body.topology(), body.positions());
                let clear = region.and_then(|r| self.scene.pieces.clear_seed(surface, r, point));
                let edit = Edit::AddPiece {
                    id,
                    seed: anchor(clear.unwrap_or(point)),
                    name: Box::default(),
                };
                match self.apply_line_edit(edit, Some(gesture), EditLabel::AddPiece) {
                    Ok(()) => self.interaction.selection = Some(SelectionView::Piece { id }),
                    Err(reason) => {
                        self.cancel_gesture(gesture);
                        self.reject(reason, "piece tool gesture reverted".to_owned());
                    }
                }
            }
        }
        true
    }

    /// The `down` of the line tool: what is under the pointer and, on the free body, where a
    /// line drawn from here starts. Returns `true` on the background, where the drag orbits.
    fn tool_down(&mut self, gesture: GestureId, device: PointerDevice, at: Vec2) -> bool {
        // The slider of a zip, over the line it is on.
        if let Some(curve) = self.slider_at(at, device)
            && self.slider_down_body(curve, at)
        {
            self.tool = ToolDrag::Slider {
                gesture,
                device,
                start: at,
                moved: false,
            };
            self.set_snap(None);
            self.interaction.hover = HoverKind::Slider;
            self.interaction.hover_moves = false;
            self.hover_target = Some(HoverTarget::Slider(curve));
            return false;
        }
        self.forget_slider_tap();
        // A finger does not hover: the chip "Ricalca" is offered at its press, until it moves
        // (review M3-d-1, m4).
        let touch = device == PointerDevice::Touch;
        let (hit, start_snap, side, reference) = self.probe_sided(at, device, touch);
        self.tool_side = side;
        if self.interaction.mode != Mode::Lines && matches!(hit, Hit::Body(_) | Hit::Background) {
            // Beside the table a line is moved or bent, never drawn: the body orbits.
            self.tool = ToolDrag::Passive { gesture };
            self.set_hover(hit);
            self.set_snap(None);
            return true;
        }
        self.tool = ToolDrag::Pressed {
            gesture,
            device,
            start: at,
            hit,
        };
        self.set_hover(hit);
        let start_snap = start_snap.or_else(|| self.line_start(hit, at, device));
        self.set_snap(start_snap);
        // Beside the table there is nothing to trace.
        let lines = self.interaction.mode == Mode::Lines;
        self.interaction.reference_under_pointer = reference.filter(|_| lines);
        hit == Hit::Background
    }

    /// A `move` (or the position of the `up`) of the line tool.
    fn tool_move(&mut self, gesture: GestureId, at: Vec2) {
        if self.tool.gesture() != Some(gesture) {
            return;
        }
        match self.tool {
            ToolDrag::Pressed {
                device, start, hit, ..
            } => {
                if at.distance(start) <= radii(device).drag_px {
                    return;
                }
                match hit {
                    // The background orbits.
                    Hit::Background => self.tool = ToolDrag::Passive { gesture },
                    // From the free body, or from a line or a node nobody selected.
                    _ if !self.moves(hit) => self.start_line(gesture, device, start, at),
                    Hit::Body(_) => {}
                    Hit::Node(node) => {
                        let offset = self.node_px_sided(node).map_or(Vec2::ZERO, |px| px - start);
                        self.tool = ToolDrag::Moving {
                            gesture,
                            device,
                            node,
                            offset,
                        };
                        // With its line selected the line stays so, for its other nodes.
                        if self.interaction.mode != Mode::Lines {
                            self.interaction.selection = Some(SelectionView::Node { id: node });
                        }
                        self.drag_node(gesture, device, node, at + offset, EditLabel::MoveNode);
                    }
                    Hit::Curve { .. } => self.bend_line(gesture, device, start, at),
                }
            }
            ToolDrag::Drawing { device, end, .. } => {
                self.drag_node(gesture, device, end, at, EditLabel::DrawLine);
            }
            ToolDrag::Moving {
                device,
                node,
                offset,
                ..
            } => self.drag_node(gesture, device, node, at + offset, EditLabel::MoveNode),
            ToolDrag::Slider {
                device,
                start,
                moved,
                ..
            } => {
                if !moved && at.distance(start) <= radii(device).drag_px {
                    return;
                }
                if let ToolDrag::Slider { moved, .. } = &mut self.tool {
                    *moved = true;
                }
                self.slider_move_body(gesture, at);
            }
            ToolDrag::Idle | ToolDrag::Passive { .. } => {}
        }
    }

    /// Whether a drag that starts on `hit` moves it. In the lines mode only the line or the node
    /// the user selected ([`Engine::holds`]): the start of a new line near another, such as a
    /// dart beside a side, would otherwise pull that one away. Beside the table no line is
    /// drawn, so any of them.
    fn moves(&self, hit: Hit) -> bool {
        match hit {
            Hit::Node(_) | Hit::Curve { .. } => {
                self.interaction.mode != Mode::Lines || self.holds(hit)
            }
            Hit::Body(_) | Hit::Background => false,
        }
    }

    /// Whether `hit` is the selection the user made: the node or the line, or a node of the
    /// line.
    fn holds(&self, hit: Hit) -> bool {
        let same = match (self.held, self.interaction.selection) {
            (
                Some(SelectionView::Curve { id: a, .. }),
                Some(SelectionView::Curve { id: b, .. }),
            ) => a == b,
            (Some(SelectionView::Node { id: a }), Some(SelectionView::Node { id: b })) => a == b,
            _ => false,
        };
        same && match (self.interaction.selection, hit) {
            (Some(SelectionView::Node { id }), Hit::Node(node)) => id == node,
            (Some(SelectionView::Curve { id, .. }), Hit::Node(node)) => {
                let curve = self.doc.lines.curve(id);
                curve.is_some_and(|c| c.nodes.contains(&node))
            }
            (Some(SelectionView::Curve { id, .. }), Hit::Curve { id: curve, .. }) => id == curve,
            _ => false,
        }
    }

    /// Where a line drawn from `at`, on `hit`, starts: on the line or the node there, if a drag
    /// does not move it. `None` elsewhere, and beside the table.
    fn line_start(&mut self, hit: Hit, at: Vec2, device: PointerDevice) -> Option<Snap> {
        let on_line = matches!(hit, Hit::Node(_) | Hit::Curve { .. });
        (on_line && !self.moves(hit))
            .then(|| self.snap_at(at, device, tool_exclude(None)))
            .flatten()
    }

    /// The drag from the free body, or from a line or a node that is not selected, passed the
    /// drag radius: two nodes and a soft curve
    /// between them, then the end node follows the pointer. One undo step, `DrawLine`.
    ///
    /// The start snaps again on the scene as the document has it now: on a node the line
    /// starts from it, on a curve its first node is attached to the curve.
    fn start_line(&mut self, gesture: GestureId, device: PointerDevice, start: Vec2, at: Vec2) {
        let Some(first_snap) = self.snap_at(start, device, tool_exclude(None)) else {
            self.tool = ToolDrag::Passive { gesture };
            return;
        };
        let start_anchor = anchor(first_snap.at);
        let start_span = self.span_of(&first_snap);
        let end_snap = self.snap_at(at, device, tool_exclude(None));
        let end_anchor = end_snap.map_or(start_anchor, |s| anchor(s.at));
        let first = match first_snap.node {
            Some(node) => Some(node),
            None => self.new_node_id(),
        };
        let (Some(first), Some(end), Some(curve)) =
            (first, self.new_node_id(), self.new_curve_id())
        else {
            self.abort_tool(gesture, RejectReason::OutOfRange);
            return;
        };
        let add_first = first_snap.node.is_none().then_some(Edit::AddNode {
            id: first,
            at: start_anchor,
        });
        let edits = [
            add_first,
            Some(Edit::AddNode {
                id: end,
                at: end_anchor,
            }),
            Some(Edit::AddCurve {
                id: curve,
                kind: CurveKind::Spline,
                nodes: vec![first, end],
            }),
        ];
        for edit in edits.into_iter().flatten() {
            if let Err(reason) = self.apply_line_edit(edit, Some(gesture), EditLabel::DrawLine) {
                self.abort_tool(gesture, reason);
                return;
            }
        }
        if let (None, Some((target, span))) = (first_snap.node, start_span) {
            let planned = edit_ops::attach(&self.doc.lines, first, start_anchor, target, span);
            if !self.apply_planned(gesture, planned, EditLabel::DrawLine) {
                return;
            }
        }
        self.tool = ToolDrag::Drawing {
            gesture,
            device,
            start,
            start_anchor,
            first,
            end,
        };
        // The line being drawn is the selection: drawn in the accent colour, and the
        // contextual bar shows its length.
        self.interaction.selection = Some(SelectionView::Curve {
            id: curve,
            kind: CurveKind::Spline,
        });
        self.set_snap(end_snap);
    }

    /// The drag from a curve passed the drag radius: a new node where it started, in the
    /// span of the curve that point is on, then the node follows the pointer. One undo step,
    /// `BendLine`. The curve is hit again on the scene as the document has it now, so the
    /// span and the point come from the path of its current node list.
    fn bend_line(&mut self, gesture: GestureId, device: PointerDevice, start: Vec2, at: Vec2) {
        self.sync_scene();
        let hit = self.hit_sided(start, device);
        let target = match hit {
            Hit::Curve { id, segment, s } => self.scene.curves.get(id).map(|curve| {
                let path = curve.path();
                let topo = self.scene.body.topology();
                let point = mou_geodesic::point_on_path(&path.path, topo, segment, s);
                let span = mou_geodesic::span_of_segment(&path.node_index, segment);
                (id, span, anchor(point))
            }),
            Hit::Background | Hit::Body(_) | Hit::Node(_) => None,
        };
        let Some((curve, span, point)) = target else {
            self.tool = ToolDrag::Passive { gesture };
            return;
        };
        let Some(node) = self.new_node_id() else {
            self.abort_tool(gesture, RejectReason::OutOfRange);
            return;
        };
        let planned = edit_ops::bend(&self.doc.lines, curve, span, node, point);
        if !self.apply_planned(gesture, planned, EditLabel::BendLine) {
            return;
        }
        let offset = self.node_px_sided(node).map_or(Vec2::ZERO, |px| px - start);
        self.tool = ToolDrag::Moving {
            gesture,
            device,
            node,
            offset,
        };
        // The line being bent is the selection: the contextual bar shows its length.
        self.interaction.selection = self.doc.lines.curve(curve).map(|c| SelectionView::Curve {
            id: curve,
            kind: c.kind,
        });
        self.drag_node(gesture, device, node, at + offset, EditLabel::BendLine);
    }

    /// The span of the curve `snap` landed on, from the curve's current path; `None` if it
    /// did not land on a curve.
    fn span_of(&self, snap: &Snap) -> Option<(CurveId, u32)> {
        let id = snap.curve?;
        let curve = self.scene.curves.get(id)?;
        let span = mou_geodesic::span_of_segment(&curve.path().node_index, snap.segment);
        Some((id, span))
    }

    /// Applies the edits of one planned operation in the step of `gesture`. If the
    /// operation is refused or an edit fails, the whole gesture is reverted and the reason
    /// reported; returns `false` then.
    fn apply_planned<E>(
        &mut self,
        gesture: GestureId,
        planned: Result<E, crate::edit::EditError>,
        label: EditLabel,
    ) -> bool
    where
        E: IntoIterator<Item = Edit>,
    {
        let edits = match planned {
            Ok(edits) => edits,
            Err(err) => {
                self.abort_tool(gesture, err.into());
                return false;
            }
        };
        for edit in edits {
            if let Err(reason) = self.apply_line_edit(edit, Some(gesture), label) {
                self.abort_tool(gesture, reason);
                return false;
            }
        }
        true
    }

    /// Moves `node` to where `target` snaps, in the step of `gesture`. Off the body the node
    /// waits where it is.
    fn drag_node(
        &mut self,
        gesture: GestureId,
        device: PointerDevice,
        node: NodeId,
        target: Vec2,
        label: EditLabel,
    ) {
        let snap = self.snap_at(target, device, tool_exclude(Some(node)));
        self.set_snap_of(snap, Some(node));
        let Some(snap) = snap else {
            return;
        };
        let edit = Edit::MoveNode {
            id: node,
            at: anchor(snap.at),
        };
        if let Err(reason) = self.apply_line_edit(edit, Some(gesture), label) {
            self.abort_tool(gesture, reason);
        }
    }

    /// `true` if the tool is drawing a line in `gesture` whose end is still where it started:
    /// within the drag radius on screen, or at the same anchor. The rule of an `up`, for a
    /// gesture that ends without one.
    fn short_line(&self, gesture: GestureId) -> bool {
        let ToolDrag::Drawing {
            gesture: drawing,
            device,
            start,
            start_anchor,
            end,
            ..
        } = self.tool
        else {
            return false;
        };
        let still = self.doc.lines.node(end).is_none_or(|a| a == start_anchor)
            || self
                .node_px_sided(end)
                .is_some_and(|px| px.distance(start) <= radii(device).drag_px);
        drawing == gesture && still
    }

    /// The `up` of the line tool. A tap selects what it hit (or deselects); a line released
    /// within the drag radius of its start, or with both ends at one point, is reverted.
    /// Returns `true` if the gesture was the tool's.
    fn tool_up(&mut self, gesture: GestureId, at: Vec2) -> bool {
        if self.tool.gesture() != Some(gesture) {
            return false;
        }
        match std::mem::take(&mut self.tool) {
            // Beside the table a tap on a line or a node selects the piece under it
            // (`piece_up`), not the line.
            ToolDrag::Pressed { .. } if self.interaction.mode == Mode::Pattern => {}
            ToolDrag::Pressed {
                hit, device, start, ..
            } => {
                let centre = self.sewn_centre_at(start, device);
                let lines = &self.doc.lines;
                // A finger beside a node, on a reference nearer than it: the tap is for the
                // reference the chip offers, a drag would have moved the node.
                let traces = self.interaction.reference_under_pointer.is_some();
                let crowded = match hit {
                    Hit::Node(node) => self.crowded_line(node, device),
                    _ => None,
                };
                self.interaction.selection = match hit {
                    Hit::Node(_) if traces => None,
                    Hit::Node(_) if crowded.is_some() => crowded,
                    Hit::Node(id) => Some(SelectionView::Node { id }),
                    Hit::Curve { id, .. } => lines
                        .curve(id)
                        .map(|c| SelectionView::Curve { id, kind: c.kind }),
                    Hit::Body(_) => centre.map(|curve| SelectionView::Centre { curve }),
                    Hit::Background => None,
                };
                self.held = self.interaction.selection;
            }
            ToolDrag::Drawing {
                device,
                start,
                start_anchor,
                first,
                end,
                ..
            } => {
                let short = at.distance(start) <= radii(device).drag_px
                    || self.doc.lines.node(end).is_none_or(|a| a == start_anchor);
                if short {
                    self.cancel_gesture(gesture);
                    self.interaction.selection = None;
                } else {
                    self.land_node(gesture, device, end, at, Some(first));
                }
            }
            ToolDrag::Moving {
                device,
                node,
                offset,
                ..
            } => self.land_node(gesture, device, node, at + offset, None),
            ToolDrag::Slider { .. } => self.slider_up(gesture),
            ToolDrag::Idle | ToolDrag::Passive { .. } => {}
        }
        self.set_snap(None);
        true
    }

    /// The line a tap on `node` is for, when its nodes stand so close on screen that `device`
    /// finds no place between them: a wrist, or any line far away. Without this only its nodes
    /// could ever be selected. `None` once the line or a node of it is selected (the next tap is
    /// for the node), when there is room beside the node, and where two such lines meet.
    fn crowded_line(&self, node: NodeId, device: PointerDevice) -> Option<SelectionView> {
        let at = self.node_px_sided(node)?;
        let room = 2.0 * radii(device).node_core_px;
        let near = |other: NodeId| {
            other != node
                && self
                    .node_px_sided(other)
                    .is_some_and(|px| px.distance(at) < room)
        };
        let mut lines = self.doc.lines.curves().filter(|c| {
            c.nodes
                .windows(2)
                .any(|w| (w[0] == node && near(w[1])) || (w[1] == node && near(w[0])))
        });
        let line = lines.next()?;
        if lines.next().is_some() {
            return None;
        }
        match self.interaction.selection {
            Some(SelectionView::Curve { id, .. }) if id == line.id => None,
            Some(SelectionView::Node { id }) if line.nodes.contains(&id) => None,
            _ => Some(SelectionView::Curve {
                id: line.id,
                kind: line.kind,
            }),
        }
    }

    /// The release of a dragged `node` at `target` (CSS px): on another node it joins into
    /// it, on a curve it is attached to it; anywhere else it stays where the drag left it.
    /// The target snaps again on the scene as the document has it now, so the span comes
    /// from the path of the curve's current node list. `first`, for the end of a new line:
    /// released on the line's own first node, the line is not drawn.
    fn land_node(
        &mut self,
        gesture: GestureId,
        device: PointerDevice,
        node: NodeId,
        target: Vec2,
        first: Option<NodeId>,
    ) {
        let Some(snap) = self.snap_at(target, device, tool_exclude(Some(node))) else {
            return;
        };
        if let Some(into) = snap.node {
            if Some(into) == first {
                self.cancel_gesture(gesture);
                self.interaction.selection = None;
                return;
            }
            let planned = edit_ops::join(&self.doc.lines, node, into);
            if self.apply_planned(gesture, planned, EditLabel::JoinNodes)
                && self.interaction.selection == Some(SelectionView::Node { id: node })
            {
                self.interaction.selection = Some(SelectionView::Node { id: into });
                self.held = self.interaction.selection;
            }
        } else if let Some((curve, span)) = self.span_of(&snap) {
            let planned = edit_ops::attach(&self.doc.lines, node, anchor(snap.at), curve, span);
            self.apply_planned(gesture, planned, EditLabel::MoveNode);
        }
    }

    /// Deletes the selected curve or node (D26), one undo step of `gesture`, closed at once.
    /// Nothing without a selection, or during a pointer gesture (the UI does not send it
    /// then: the history would move under the pointer).
    fn delete_selection(&mut self, gesture: GestureId) {
        if self.pointer_gesture.is_some() || self.table.gesture().is_some() {
            return;
        }
        // An undo earlier in the same frame may have taken the selection away (review M1-1,
        // m5): `update_graph` has not refreshed it yet.
        self.refresh_selection();
        let lines = &self.doc.lines;
        let (planned, label) = match self.interaction.selection {
            Some(SelectionView::Curve { id, .. }) => {
                (edit_ops::delete_curve(lines, id), EditLabel::DeleteLine)
            }
            Some(SelectionView::Node { id }) => {
                (edit_ops::delete_node(lines, id), EditLabel::DeleteNode)
            }
            Some(SelectionView::Piece { id }) => {
                (Ok(vec![Edit::RemovePiece { id }]), EditLabel::RemovePiece)
            }
            // An edge is part of its piece, a centre of the body: nothing to delete.
            Some(SelectionView::Edge { .. } | SelectionView::Centre { .. }) | None => return,
        };
        let edits = match planned {
            Ok(edits) => edits,
            Err(err) => {
                self.reject(err.into(), format!("{err}: {label:?}"));
                return;
            }
        };
        for edit in edits {
            if let Err(reason) = self.apply_line_edit(edit, Some(gesture), label) {
                self.cancel_gesture(gesture);
                self.reject(reason, format!("{label:?} reverted"));
                return;
            }
        }
        self.end_gesture(gesture);
        self.interaction.selection = None;
    }

    /// After a tool gesture: what is under a mouse or a pen that stays there. A finger leaves.
    fn hover_after(&mut self, device: PointerDevice, at: Vec2) {
        if device == PointerDevice::Touch {
            self.clear_hover();
        } else {
            self.hover(at, device);
        }
    }

    /// Reverts the tool gesture after an edit failed: nothing is left half done (D23).
    fn abort_tool(&mut self, gesture: GestureId, reason: RejectReason) {
        self.cancel_gesture(gesture);
        self.tool = ToolDrag::Passive { gesture };
        self.set_snap(None);
        self.reject(reason, "line tool gesture reverted".to_owned());
    }

    /// A pointer hovering in the lines mode: what is under it and where a line would start;
    /// in the pattern mode only what is under it.
    /// In the pieces mode: the region under it, lit on the body. In the body mode: whether it
    /// is over the garment worn, some frames later. Ignored during a pointer gesture.
    fn hover(&mut self, at: Vec2, device: PointerDevice) {
        if self.pointer_gesture.is_some() {
            return;
        }
        match self.interaction.mode {
            Mode::Lines | Mode::Pattern => {
                if let Some(curve) = self.slider_at(at, device) {
                    self.set_snap(None);
                    self.interaction.hover = HoverKind::Slider;
                    self.interaction.hover_moves = false;
                    self.hover_target = Some(HoverTarget::Slider(curve));
                    return;
                }
                let (hit, snap, reference) = self.probe_hover(at, device);
                let snap = snap.or_else(|| self.line_start(hit, at, device));
                self.set_hover(hit);
                // Beside the table no line starts from the body: no snap to show.
                let lines = self.interaction.mode == Mode::Lines;
                self.set_snap(snap.filter(|_| lines));
                // The chip "Ricalca": the nearest reference that traces, when the point snaps
                // to a reference, the centre or a landmark (review M3-d-1, m4).
                self.interaction.reference_under_pointer = reference.filter(|_| lines);
            }
            Mode::Pieces => {
                self.sync_pieces();
                self.piece_hover = self.body_point(at, device);
                self.interaction.hover = self.piece_hover_kind();
            }
            Mode::Body => self.hand_hover(at),
        }
    }

    /// What is under the hovering pointer of the pieces mode.
    fn piece_hover_kind(&self) -> HoverKind {
        match self.piece_hover.map(|p| self.scene.pieces.target(p)) {
            None => HoverKind::Background,
            Some(PieceTarget::Free) => HoverKind::Region,
            Some(PieceTarget::Piece(_)) => HoverKind::Piece,
            Some(PieceTarget::NotWearable | PieceTarget::Unknown) => HoverKind::Body,
        }
    }

    fn clear_hover(&mut self) {
        self.interaction.hover = HoverKind::None;
        self.interaction.hover_moves = false;
        self.hover_target = None;
        self.piece_hover = None;
        self.hand.stop_hover();
        self.set_snap(None);
    }

    /// Where `at` snaps for the gesture of the line tool (on its half, with the mirror on).
    fn snap_at(&mut self, at: Vec2, device: PointerDevice, exclude: Exclude) -> Option<Snap> {
        self.snap_sided(at, device, exclude)
    }

    fn set_hover(&mut self, hit: Hit) {
        self.interaction.hover_moves = self.moves(hit);
        (self.interaction.hover, self.hover_target) = match hit {
            Hit::Background => (HoverKind::Background, None),
            Hit::Body(_) => (HoverKind::Body, None),
            Hit::Curve { id, .. } => (HoverKind::Curve, Some(HoverTarget::Curve(id))),
            Hit::Node(id) => (HoverKind::Node, Some(HoverTarget::Node(id))),
        };
    }

    /// Shows where the tool's point snaps: the chip names it, the mark shows it on the body.
    /// The reference under the pointer is that of a hover only ([`Engine::hover`]).
    fn set_snap(&mut self, snap: Option<Snap>) {
        self.set_snap_of(snap, None);
    }

    /// [`Engine::set_snap`] for the node dragged, if one is: the mark is on the surface of its
    /// garment, as the node is.
    fn set_snap_of(&mut self, snap: Option<Snap>, node: Option<NodeId>) {
        self.interaction.snap = snap.and_then(|s| s.key);
        self.interaction.reference_under_pointer = None;
        let body = &self.scene.body;
        let node = node.and_then(|id| Some((id, self.doc.lines.node(id)?)));
        self.snap_mark = snap.and_then(|s| {
            let line = match s.key? {
                SnapKey::RefLine { key } => Some(key),
                SnapKey::Node {}
                | SnapKey::Curve {}
                | SnapKey::Landmark { .. }
                | SnapKey::Tight {} => None,
            };
            let garment = node.map_or_else(
                || body.garment_of_point(s.at),
                |(id, at)| body.garment_of_node(id, at),
            );
            let on = body.positions_of(garment);
            Some(SnapMark {
                at: s.at.position(body.topology(), on).to_array(),
                line,
            })
        });
    }

    /// Keeps the selection and the hover on what the document still has, and the kind of
    /// the selected curve up to date (undo, redo, `setCurveKind`).
    fn refresh_selection(&mut self) {
        let lines = &self.doc.lines;
        self.interaction.selection = match self.interaction.selection {
            Some(SelectionView::Curve { id, .. }) => lines
                .curve(id)
                .map(|c| SelectionView::Curve { id, kind: c.kind }),
            Some(SelectionView::Node { id }) => lines.node(id).map(|_| SelectionView::Node { id }),
            Some(SelectionView::Piece { id }) => {
                self.doc.pieces.get(id).map(|_| SelectionView::Piece { id })
            }
            Some(SelectionView::Edge { piece, curve }) => (self.doc.pieces.get(piece).is_some()
                && self.edge_line(curve))
            .then_some(SelectionView::Edge { piece, curve }),
            Some(SelectionView::Centre { curve }) => self
                .edge_line(curve)
                .then_some(SelectionView::Centre { curve }),
            None => None,
        };
        let lines = &self.doc.lines;
        self.hover_target = self.hover_target.filter(|target| match *target {
            HoverTarget::Curve(id) => lines.curve(id).is_some(),
            HoverTarget::Node(id) => lines.node(id).is_some(),
            HoverTarget::Slider(id) => self.doc.edges.closures().get(id).is_some(),
        });
    }

    /// Whether `curve` can be the line of an edge of the table: a line of the document, or a
    /// centre of the body while the mirror is on (the edges along the centre, D49).
    fn edge_line(&self, curve: CurveId) -> bool {
        self.doc.lines.curve(curve).is_some() || (curve.is_centre() && self.mirror_on())
    }

    /// [`Command::PreviewPrint`]: the preview of the print, in the pattern mode only.
    fn preview_print(&mut self, paper: Option<Paper>, mut sizes: Vec<u32>) {
        if self.interaction.mode == Mode::Pattern {
            nested_order(&mut sizes);
            self.print_preview = paper;
            self.print_sizes = sizes;
            self.print_stale = true;
        }
    }

    /// [`Command::TraceReference`] (the chip "Ricalca", M3-T33): a smooth line of the
    /// document along the reference `line`, planned whole ([`edit_ops::plan_trace`]), tied to
    /// the lines it meets ([`edit_ops::tie_trace`]) and
    /// applied as one undo step labelled `DrawLine`; the new line is selected. Refused, with
    /// nothing changed, if it runs along a line. Nothing during a pointer gesture (the UI does
    /// not send it then: the history would move under the pointer).
    fn trace_reference(&mut self, line: RefLineKey) {
        if self.pointer_gesture.is_some() || self.table.gesture().is_some() {
            return;
        }
        self.sync_scene();
        let mirror = self.mirror_on().then_some(&self.scene.mirror);
        let plan = match edit_ops::plan_trace(&self.scene.body, mirror, &self.scene.curves, line) {
            Ok(plan) => plan,
            Err(reason) => {
                self.reject(reason, format!("traceReference {line:?}"));
                return;
            }
        };
        let mut tied = plan.clone();
        let (lines, curves) = (&self.doc.lines, &self.scene.curves);
        let meets = edit_ops::tie_trace(&mut tied, &self.scene.body, mirror, lines, curves);
        let count = plan.nodes.len().max(tied.nodes.len());
        let nodes: Option<Vec<NodeId>> = (0..count).map(|_| self.new_node_id()).collect();
        let (Some(nodes), Some(curve)) = (nodes, self.new_curve_id()) else {
            self.reject(RejectReason::OutOfRange, "no line ids left".to_owned());
            return;
        };
        // A gesture of its own: the open block of another closes, and the trace is one step.
        let gesture = TRACE_GESTURE;
        if self.history.open_gesture() == Some(gesture) {
            self.history.close_gesture();
        }
        // Ties that would break the shape of a line are left out: it is traced beside them.
        let done = meets && self.apply_trace(&tied, &nodes, curve, gesture).is_ok();
        if !done && let Err(reason) = self.apply_trace(&plan, &nodes, curve, gesture) {
            self.reject(reason, format!("traceReference {line:?} reverted"));
            return;
        }
        self.end_gesture(gesture);
        self.interaction.selection = Some(SelectionView::Curve {
            id: curve,
            kind: CurveKind::Spline,
        });
        // The pointer is now over the new line, not over the reference.
        self.interaction.reference_under_pointer = None;
    }

    /// Applies the edits of `plan` in the step of `gesture`, all or none.
    fn apply_trace(
        &mut self,
        plan: &edit_ops::TracePlan,
        nodes: &[NodeId],
        curve: CurveId,
        gesture: GestureId,
    ) -> Result<(), RejectReason> {
        for edit in edit_ops::trace_edits(&self.doc.lines, plan, nodes, curve)? {
            if let Err(reason) = self.apply_line_edit(edit, Some(gesture), EditLabel::DrawLine) {
                self.cancel_gesture(gesture);
                return Err(reason);
            }
        }
        Ok(())
    }

    fn release_pointer(&mut self, gesture: GestureId) {
        if self.pointer_gesture == Some(gesture) {
            self.pointer_gesture = None;
        }
    }

    fn set_mode(&mut self, mode: Mode) {
        if self.interaction.mode != mode {
            self.interaction = InteractionView {
                mode,
                gesture_active: self.interaction.gesture_active,
                ..InteractionView::default()
            };
            self.hover_target = None;
            self.snap_mark = None;
            self.piece_hover = None;
            self.piece_tap = None;
            self.forget_hand();
            self.table = TableDrag::Idle;
            self.print_preview = None;
        }
    }

    /// The switch "Addosso" (view state, never an undo step). On: the garment is built from
    /// the settled table, "preparing" until it is there; off: the pieces are shown as before.
    /// Turning it on asks for the pose again ([`DrapeScene::request_pose`]).
    fn set_worn(&mut self, on: bool) {
        if self.worn == on {
            return;
        }
        self.worn = on;
        let state = if on {
            self.scene.drape.request_pose();
            DrapeState::Preparing {}
        } else {
            DrapeState::Off {}
        };
        if self.drape.state != state {
            self.drape.state = state;
            self.to_send.insert(Sections::DRAPE);
        }
    }

    /// [`Command::SetWorn`] and [`Command::Redrape`]. "Rimetti addosso" starts again from
    /// the pose, only with a garment on (falling, still, or blown up: D94b); otherwise it
    /// does nothing.
    fn drape_command(&mut self, cmd: &Command) {
        match *cmd {
            Command::SetWorn { on } => self.set_worn(on),
            Command::Redrape {}
                if matches!(
                    self.drape.state,
                    DrapeState::Still {}
                        | DrapeState::Falling {}
                        | DrapeState::Unavailable {
                            reason: DrapeUnavailable::Unstable | DrapeUnavailable::FellOff
                        }
                ) =>
            {
                // What the hand holds of the garment before goes with it.
                self.forget_hand();
                self.scene.drape.request_pose();
                self.drape.state = DrapeState::Preparing {};
                self.to_send.insert(Sections::DRAPE);
            }
            _ => {}
        }
    }

    /// On: the landmark points are projected by the next [`Engine::update_graph`], and again
    /// whenever the camera, the viewport or the body changes. Off: no points.
    fn set_anchors(&mut self, enabled: bool) {
        if self.anchors.enabled != enabled {
            self.anchors.enabled = enabled;
            self.anchors.points.clear();
            self.anchors_for = None;
            self.to_send.insert(Sections::ANCHORS);
        }
    }

    fn changed(&mut self, dirty: Dirty) {
        self.pending_dirty |= dirty;
        self.hang.note(dirty);
        // The mirror shapes the ends of the lines on the centre (`scene::curves`).
        if dirty.contains(Dirty::LINES) || dirty.contains(Dirty::SYMMETRY) {
            self.curves_behind = true;
        }
        if self.history.take_repaired() {
            self.events.push(Event::HistoryRepaired {});
        }
    }

    #[cold]
    #[inline(never)]
    fn reject_document(&mut self, err: &FileError) {
        self.events.push(Event::CommandRejected {
            reason: RejectReason::InvalidDocument,
            detail: err.to_string(),
            print: None,
            document: Some(DocumentRefusal::from(err)),
            sizes: None,
        });
    }

    #[cold]
    #[inline(never)]
    fn reject_print(&mut self, why: NotPrintable) {
        self.events.push(Event::CommandRejected {
            reason: RejectReason::NotPrintable,
            detail: format!("{why:?}"),
            print: Some(why),
            document: None,
            sizes: None,
        });
    }

    #[cold]
    #[inline(never)]
    fn reject_sizes(&mut self, why: SizesRefusal) {
        self.events.push(Event::CommandRejected {
            reason: RejectReason::SizesNotPrintable,
            detail: format!("{why:?}"),
            print: None,
            document: None,
            sizes: Some(why),
        });
    }

    fn reject(&mut self, reason: RejectReason, detail: String) {
        self.events.push(Event::CommandRejected {
            reason,
            detail,
            print: None,
            document: None,
            sizes: None,
        });
    }
}

/// A pointer gesture of the piece tool between its `down` and its `up`.
#[derive(Clone, Copy, Debug)]
struct PieceTap {
    gesture: GestureId,
    device: PointerDevice,
    /// The `down`, CSS px: where the tap acts.
    start: Vec2,
    /// The pointer went farther than the drag radius: an orbit, not a tap.
    moved: bool,
}

/// The gesture of the edits of a [`Command::TraceReference`], which has none from the UI:
/// one undo step. The UI counts its gestures up from 1.
const TRACE_GESTURE: GestureId = GestureId(u32::MAX);

/// The ratios a dragged fan tries at its `down` for the rate the piece opens at (D59): the
/// first the piece takes.
const FAN_RATE_RATIOS: [f64; 4] = [2.0, 1.5, 1.25, 1.1];

/// Most ratios of a line one frame of a dragged fan closes; the others at the next.
const FAN_RATIO_CLOSES: usize = 16;

/// The pieces of the table with a hem along `curve` without "Arriccia" that the document
/// opens by a ratio: hidden under a fan of the line (D59).
fn line_ratios<'a>(
    view: &'a PatternView,
    edges: &'a Edges,
    curve: CurveId,
) -> impl Iterator<Item = PieceId> + 'a {
    view.pieces
        .iter()
        .filter(move |p| p.edges.iter().any(|e| e.hem && e.curve == curve))
        .map(|p| p.id)
        .filter(move |&piece| {
            let edge = EdgeKey { piece, curve };
            !edges.gathered(edge) && edges.spread(edge) > 1.0
        })
}

/// Commands ignored during a gesture of the line tool ([`Engine::tool_gesture_open`]): they
/// move the history (or, `SetMode`, take the tool away) under the pointer. `DeleteSelection`
/// has its own, wider guard.
const fn moves_history(cmd: &Command) -> bool {
    matches!(
        cmd,
        Command::Edit { .. }
            | Command::Undo {}
            | Command::Redo {}
            | Command::ApplySize { .. }
            | Command::SewCentres { .. }
            | Command::SetZip { .. }
            | Command::SetFly { .. }
            | Command::SetSlit { .. }
            | Command::SetFlounce { .. }
            | Command::SetCollar { .. }
            | Command::SetBias { .. }
            | Command::SetFrontZip { .. }
            | Command::SetCuff { .. }
            | Command::SetElastic { .. }
            | Command::SetPocket { .. }
            | Command::SetButtons { .. }
            | Command::SetMode { .. }
            | Command::LoadDocument { .. }
            | Command::OpenExample { .. }
    )
}

/// Commands before which the drag of the height of a cuff ends ([`Engine::settle_cuff`]): they change
/// the document, move the history or take the garment out. `SetCuff` sees to it by itself.
const fn ends_cuff(cmd: &Command) -> bool {
    moves_history(cmd) && !matches!(cmd, Command::SetCuff { .. })
        || matches!(
            cmd,
            Command::SaveDocument {}
                | Command::ExportPdf { .. }
                | Command::CheckSizes {}
                | Command::DeleteSelection { .. }
                | Command::TraceReference { .. }
                | Command::Pointer {
                    phase: PointerPhase::Down,
                    ..
                }
                | Command::PatternPointer {
                    phase: PointerPhase::Down,
                    ..
                }
        )
}

/// Commands that begin something else: what a slider left open without its `endGesture` is over, or
/// nothing would be said of the next tap (`engine::losses`) nor a line cut its pieces (`engine::halves`)
/// until another step.
const fn looks_elsewhere(cmd: &Command) -> bool {
    matches!(
        cmd,
        Command::Pointer {
            phase: PointerPhase::Down,
            ..
        } | Command::PatternPointer {
            phase: PointerPhase::Down,
            ..
        } | Command::SelectCurve { .. }
            | Command::SelectPiece { .. }
            | Command::SetMode { .. }
    )
}

/// The gesture of a switch, which is over with it: who taps it sends no `endGesture`.
const fn tap_of(cmd: &Command) -> Option<GestureId> {
    match cmd {
        Command::Edit {
            edit:
                Edit::SetCurveKind { .. }
                | Edit::SetSymmetry { .. }
                | Edit::SetEdgeCentre { .. }
                | Edit::SetPieceCopies { .. }
                | Edit::SetFabric { .. }
                | Edit::SetEdgeGathered { .. },
            gesture,
        } => *gesture,
        Command::ApplySize { gesture, .. }
        | Command::SewCentres { gesture, .. }
        | Command::SetZip { gesture, .. }
        | Command::SetFly { gesture, .. }
        | Command::SetSlit { gesture, .. }
        | Command::SetPocket { gesture, .. }
        | Command::SetButtons { gesture, .. }
        | Command::DeleteSelection { gesture } => Some(*gesture),
        _ => None,
    }
}

/// What the tool's points must not snap to: the node being dragged, and the curves through
/// it (they move with it).
const fn tool_exclude(node: Option<NodeId>) -> Exclude {
    Exclude { node, lines: false }
}

fn finite_or_zero(v: f32) -> f32 {
    if v.is_finite() { v } else { 0.0 }
}

/// Requested values, values measured on `body`, and the size they match.
fn refresh_avatar(avatar: &mut AvatarView, doc: &Document, body: &BodyScene) {
    let measurements = &doc.avatar.measurements;
    avatar.refresh(measurements);
    avatar.form = doc.avatar.form;
    avatar.ease_mm = doc.fit.ease_mm;
    avatar.ease_gain_mm = body.ease_gain_mm();
    avatar.waist_held = body.waist_held();
    avatar.bust_held = body.bust_held();
    avatar.set_measured(|key| (body.actual_mm(key), body.reached(key)));
    avatar.size = SizeRow::matching(&measurements.values()).map(|row| row.size);
}

/// `true` if the body hides `p` from `eye`.
fn occluded(body: &BodyScene, eye: Vec3, p: Vec3) -> bool {
    let to = p - eye;
    let distance = to.length();
    let ray = mou_math::Ray::new(eye.into(), to.into());
    body.raycast(&ray, distance - OCCLUSION_SLACK_MM).is_some()
}

/// Ids of new nodes and curves (D21): monotonic, never reused in the session, in separate
/// spaces for nodes and curves. They restart after the largest id of the document, so an id
/// freed by an undo is not handed out again while its redo can bring it back.
/// The pieces of `pieces`, all waiting.
fn pieces_view(pieces: &Pieces, mirrored: &Mirrored, lang: Lang) -> PiecesView {
    let mut view = PiecesView::default();
    view.refresh(pieces, mirrored, false, lang.to_print(), |_| {
        (PieceStatus::Waiting, 0.0)
    });
    view
}

/// The next id of each kind; never below the largest id in the document plus one, the ids
/// that the settings of the edges name included (D39: an orphaned setting never attaches to
/// a new piece or line).
#[derive(Clone, Copy, Debug, Default)]
struct IdAllocator {
    node: u32,
    curve: u32,
    piece: u32,
}

impl IdAllocator {
    /// A new node id, or `None` once the ids are exhausted.
    fn node(&mut self, lines: &Lines) -> Option<NodeId> {
        let floor = lines.max_node_id().map_or(0, |id| id.0 + 1);
        let id = self.node.max(floor);
        (id <= NodeId::MAX.0).then(|| {
            self.node = id + 1;
            NodeId(id)
        })
    }

    /// A new curve id, or `None` once the ids are exhausted.
    fn curve(&mut self, lines: &Lines, edges: &Edges) -> Option<CurveId> {
        let floor = lines
            .max_curve_id()
            .max(edges.max_curve_id())
            .map_or(0, |id| id.0 + 1);
        let id = self.curve.max(floor);
        (id <= CurveId::MAX.0).then(|| {
            self.curve = id + 1;
            CurveId(id)
        })
    }

    /// A new piece id, or `None` once the ids are exhausted.
    fn piece(&mut self, doc: &Document) -> Option<PieceId> {
        let floor = doc
            .pieces
            .max_id()
            .max(doc.edges.max_piece_id())
            .max(doc.mirrored.ids().last().copied())
            .map_or(0, |id| id.0 + 1);
        let id = self.piece.max(floor);
        (id <= PieceId::MAX.0).then(|| {
            self.piece = id + 1;
            PieceId(id)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::ViewPreset;
    use crate::command::{PointerDevice, PointerRole};
    use crate::edit::EditLabel;
    use crate::lines::{Anchor, CurveKind};
    use crate::pieces::EdgeKey;
    use crate::update::{CurveView, PassTimingView, PatternView, UiUpdate};

    fn set(key: Measurement, value_mm: f64) -> Edit {
        Edit::SetMeasurement { key, value_mm }
    }

    fn edit(key: Measurement, value_mm: f64, gesture: Option<u32>) -> Command {
        Command::Edit {
            edit: set(key, value_mm),
            gesture: gesture.map(GestureId),
        }
    }

    fn update(engine: &mut Engine) -> Option<UiUpdate> {
        engine
            .write_update_json()
            .map(|json| serde_json::from_str(json).unwrap())
    }

    /// Engine whose first, full update has already been taken.
    fn settled() -> Engine {
        let mut engine = Engine::new();
        engine.process();
        update(&mut engine).unwrap();
        engine
    }

    fn rejected(reason: RejectReason) -> impl Fn(&Event) -> bool {
        move |e| matches!(e, Event::CommandRejected { reason: r, .. } if *r == reason)
    }

    #[test]
    fn first_update_has_every_section_then_nothing() {
        let mut engine = Engine::new();
        assert_eq!(engine.process(), Dirty::NONE);
        let u = update(&mut engine).unwrap();
        assert_eq!(u.revision, 1);
        assert_eq!(u.events, []);
        assert_eq!(
            u.history,
            Some(HistoryView {
                can_undo: false,
                can_redo: false,
                undo_label: None,
                redo_label: None,
                step: 0,
                loaded: 0,
            })
        );
        let avatar = u.avatar.unwrap();
        assert_eq!(avatar.measurements.len(), Measurement::COUNT);
        assert_eq!(avatar.measurements[0].key, Measurement::Height);
        assert_eq!(u.perf, Some(PerfView::default()));
        assert_eq!(u.system, Some(SystemView::default()));
        // A new project has the mirror on (D48).
        assert_eq!(
            u.lines,
            Some(LinesView {
                symmetry: true,
                ..LinesView::default()
            })
        );
        assert_eq!(u.pattern, Some(PatternView::default()));
        assert_eq!(engine.pattern_geometry(), &[] as &[f32]);
        assert_eq!(u.interaction, Some(InteractionView::default()));
        assert_eq!(u.anchors, Some(AnchorsView::default()));
        engine.process();
        assert!(engine.write_update_json().is_none());
    }

    fn pointer(phase: PointerPhase, gesture: u32) -> Command {
        Command::Pointer {
            phase,
            x_px: 10.0,
            y_px: 20.0,
            role: PointerRole::Tool,
            device: PointerDevice::Pen,
            gesture: GestureId(gesture),
        }
    }

    #[test]
    fn the_pattern_mode_without_pieces_shows_an_empty_table() {
        let mut engine = settled();
        assert!(engine.submit_json(r#"{"type":"setMode","mode":"pattern"}"#));
        engine.process();
        let u = update(&mut engine).unwrap();
        assert_eq!(u.interaction.unwrap().mode, Mode::Pattern);
        // No pieces, nothing to lay out: the section is sent with full updates only.
        assert!(u.pattern.is_none());
        engine.mark_all_dirty();
        engine.process();
        let u = update(&mut engine).unwrap();
        assert_eq!(u.pattern, Some(PatternView::default()));
        assert_eq!(engine.pattern_geometry(), &[] as &[f32]);
    }

    #[test]
    fn line_edits_from_the_ui_are_rejected() {
        let mut engine = settled();
        engine.submit(Command::Edit {
            edit: Edit::AddNode {
                id: NodeId(0),
                at: Anchor {
                    face: 0,
                    u: 0.0,
                    v: 0.0,
                },
            },
            gesture: None,
        });
        engine.submit(Command::Edit {
            edit: Edit::RemoveCurve { id: CurveId(0) },
            gesture: Some(GestureId(1)),
        });
        // The fan of a hem is written by the drag on the table (D59), never by the UI.
        engine.submit(Command::Edit {
            edit: Edit::SetHemFan {
                curve: CurveId(0),
                deg: Some(90.0),
            },
            gesture: Some(GestureId(2)),
        });
        assert_eq!(engine.process(), Dirty::NONE);
        assert_eq!(*engine.document(), Document::new_project());
        let u = update(&mut engine).unwrap();
        assert_eq!(u.events.len(), 3);
        assert!(u.events.iter().all(rejected(RejectReason::Malformed)));
        assert!(u.lines.is_none() && u.history.is_none());
    }

    #[test]
    fn end_gesture_keeps_the_value() {
        let mut engine = settled();
        engine.submit(edit(Measurement::Waist, 730.0, Some(4)));
        engine.submit(edit(Measurement::Waist, 740.0, Some(4)));
        // Another gesture's end does not close this one.
        engine.submit(Command::EndGesture {
            gesture: GestureId(5),
        });
        engine.process();
        assert_eq!(engine.history().open_gesture(), Some(GestureId(4)));
        engine.submit(Command::EndGesture {
            gesture: GestureId(4),
        });
        engine.process();
        assert_eq!(engine.history().open_gesture(), None);
        update(&mut engine).unwrap();

        // Too late to cancel: nothing changes and nothing is said.
        engine.submit(Command::CancelGesture {
            gesture: GestureId(4),
        });
        assert_eq!(engine.process(), Dirty::NONE);
        assert!(engine.write_update_json().is_none());
        assert_eq!(
            engine
                .document()
                .avatar
                .measurements
                .get(Measurement::Waist),
            740.0
        );

        // The same id after the end opens a new step.
        engine.submit(edit(Measurement::Waist, 750.0, Some(4)));
        engine.process();
        assert_eq!(engine.history().undo_steps(), 2);
        engine.submit(Command::Undo {});
        engine.process();
        assert_eq!(
            engine
                .document()
                .avatar
                .measurements
                .get(Measurement::Waist),
            740.0
        );
    }

    #[test]
    fn pointer_gesture_life_cycle() {
        let mut engine = settled();
        engine.submit(pointer(PointerPhase::Down, 1));
        engine.process();
        assert!(engine.interaction().gesture_active);
        let u = update(&mut engine).unwrap();
        assert!(u.interaction.unwrap().gesture_active);
        // A slider edit inside a pointer gesture joins its step.
        engine.submit(edit(Measurement::Hips, 1000.0, Some(1)));
        engine.submit(pointer(PointerPhase::Move, 1));
        engine.submit(pointer(PointerPhase::Up, 1));
        engine.process();
        assert!(!engine.interaction().gesture_active);
        assert_eq!(engine.history().open_gesture(), None);
        assert!(
            !update(&mut engine)
                .unwrap()
                .interaction
                .unwrap()
                .gesture_active
        );

        // Cancel reverts the gesture.
        engine.submit(pointer(PointerPhase::Down, 2));
        engine.submit(edit(Measurement::Hips, 1100.0, Some(2)));
        engine.submit(pointer(PointerPhase::Cancel, 2));
        assert_eq!(engine.process(), Dirty::AVATAR);
        assert_eq!(
            engine.document().avatar.measurements.get(Measurement::Hips),
            1000.0
        );
        assert!(!engine.interaction().gesture_active);

        // A `down` without the previous `up` closes the previous gesture, keeping it.
        engine.submit(pointer(PointerPhase::Down, 3));
        engine.submit(edit(Measurement::Hips, 1050.0, Some(3)));
        engine.submit(pointer(PointerPhase::Down, 4));
        engine.process();
        assert_eq!(engine.history().open_gesture(), None);
        assert!(engine.interaction().gesture_active);
        engine.submit(pointer(PointerPhase::Cancel, 3));
        engine.process();
        assert_eq!(
            engine.document().avatar.measurements.get(Measurement::Hips),
            1050.0
        );
        assert!(engine.interaction().gesture_active, "gesture 4 still down");
    }

    #[test]
    fn non_finite_and_out_of_range_view_commands() {
        let mut engine = settled();
        engine.submit(Command::CameraOrbit {
            dx_px: f32::NAN,
            dy_px: 0.0,
        });
        engine.submit(Command::Pointer {
            phase: PointerPhase::Down,
            x_px: f32::INFINITY,
            y_px: 0.0,
            role: PointerRole::Tool,
            device: PointerDevice::Mouse,
            gesture: GestureId(1),
        });
        engine.submit(Command::CameraZoom {
            factor: 0.0,
            x_px: 0.0,
            y_px: 0.0,
        });
        engine.submit(Command::CameraZoom {
            factor: -2.0,
            x_px: 0.0,
            y_px: 0.0,
        });
        engine.process();
        assert!(!engine.interaction().gesture_active, "rejected down");
        let u = update(&mut engine).unwrap();
        assert_eq!(u.events.len(), 4);
        assert!(rejected(RejectReason::NotFinite)(&u.events[0]));
        assert!(rejected(RejectReason::NotFinite)(&u.events[1]));
        assert!(rejected(RejectReason::OutOfRange)(&u.events[2]));
        assert!(rejected(RejectReason::OutOfRange)(&u.events[3]));
        assert!(u.interaction.is_none());
    }

    #[test]
    fn view_state_commands() {
        let mut engine = settled();
        engine.submit(Command::SetMode { mode: Mode::Lines });
        engine.process();
        let u = update(&mut engine).unwrap();
        assert_eq!(u.interaction.unwrap().mode, Mode::Lines);
        assert!(u.history.is_none() && u.anchors.is_none());

        // Same mode again, deselect without a selection, hover end without hover: no update.
        engine.submit(Command::SetMode { mode: Mode::Lines });
        engine.submit(Command::Deselect {});
        engine.submit(Command::HoverEnd {});
        assert_eq!(engine.process(), Dirty::NONE);
        assert!(engine.write_update_json().is_none());

        engine.submit(Command::SetAnchors { enabled: true });
        engine.process();
        let anchors = update(&mut engine).unwrap().anchors.unwrap();
        assert!(anchors.enabled);
        assert!(engine.anchors_enabled());
        engine.submit(Command::SetAnchors { enabled: true });
        engine.process();
        assert!(engine.write_update_json().is_none());
        engine.submit(Command::SetAnchors { enabled: false });
        engine.process();
        assert!(!update(&mut engine).unwrap().anchors.unwrap().enabled);

        engine.submit(Command::HighlightMeasurement {
            key: Some(Measurement::Bust),
        });
        engine.process();
        assert_eq!(engine.highlighted_measurement(), Some(Measurement::Bust));
        engine.submit(Command::HighlightMeasurement { key: None });
        engine.process();
        assert_eq!(engine.highlighted_measurement(), None);
        assert!(engine.write_update_json().is_none(), "no section for it");
    }

    #[test]
    fn hover_in_body_mode_and_delete_without_selection_have_no_effect() {
        // Hover counts in the lines mode only; without a selection there is nothing to delete.
        let mut engine = settled();
        for cmd in [
            Command::Hover {
                x_px: 1.0,
                y_px: 2.0,
                device: PointerDevice::Pen,
            },
            Command::DeleteSelection {
                gesture: GestureId(2),
            },
        ] {
            engine.submit(cmd);
        }
        assert_eq!(engine.process(), Dirty::NONE);
        assert_eq!(*engine.document(), Document::new_project());
        assert!(engine.write_update_json().is_none());
    }

    #[test]
    fn lines_section_follows_line_changes() {
        let mut engine = settled();
        let at = Anchor {
            face: 3,
            u: 0.5,
            v: 0.25,
        };
        // Line edits as the core will produce them (T23).
        for e in [
            Edit::AddNode { id: NodeId(0), at },
            Edit::AddNode { id: NodeId(1), at },
            Edit::AddCurve {
                id: CurveId(0),
                kind: CurveKind::Spline,
                nodes: vec![NodeId(0), NodeId(1)],
            },
        ] {
            let dirty = engine
                .history
                .apply(&mut engine.doc, e, Some(GestureId(1)))
                .unwrap();
            engine.changed(dirty);
        }
        assert_eq!(engine.process(), Dirty::LINES);
        let u = update(&mut engine).unwrap();
        assert_eq!(
            u.lines.unwrap().curves,
            [CurveView {
                id: CurveId(0),
                kind: CurveKind::Spline,
                node_count: 2,
                closed: false,
                // Both nodes at one point: evaluated, of length 0.
                length_mm: 0.0,
                stale: false,
                problem: None,
                drop_mm: 0.0,
                fan_deg: None,
                inner_cut_mm: None,
            }]
        );
        assert!(u.avatar.is_none());

        engine.submit(Command::Undo {});
        assert_eq!(engine.process(), Dirty::LINES);
        let u = update(&mut engine).unwrap();
        assert_eq!(u.lines.unwrap().curves, []);
        assert!(engine.document().lines.is_empty());
    }

    #[test]
    fn edit_sends_history_and_avatar() {
        let mut engine = settled();
        engine.submit(edit(Measurement::Waist, 750.0, None));
        assert_eq!(engine.process(), Dirty::AVATAR);
        assert_eq!(
            engine
                .document()
                .avatar
                .measurements
                .get(Measurement::Waist),
            750.0
        );
        let u = update(&mut engine).unwrap();
        assert_eq!(u.revision, 2);
        let history = u.history.unwrap();
        assert!(history.can_undo && !history.can_redo);
        assert_eq!(
            history.undo_label,
            Some(EditLabel::SetMeasurement {
                key: Measurement::Waist
            })
        );
        let waist = u.avatar.unwrap().measurements[Measurement::Waist.index()];
        assert_eq!(waist.value_mm, 750.0);
        assert!(u.perf.is_none() && u.system.is_none());
    }

    /// The switch "Manichino" (M2-F03): `setForm` from the UI reaches the document and comes
    /// back in the avatar section; a gesture is one undo step, which gives the form back;
    /// a value outside `[0, 1]` is an event. The body does not use it yet (M2-F04).
    #[test]
    fn set_form_is_an_undoable_edit_of_the_avatar() {
        let mut engine = settled();
        assert_eq!(engine.avatar.form, crate::DEFAULT_FORM);
        for (amount, gesture) in [(0.5, 3), (0.0, 3)] {
            assert!(engine.submit_json(&format!(
                r#"{{"type":"edit","edit":{{"type":"setForm","amount":{amount}}},"gesture":{gesture}}}"#
            )));
        }
        engine.submit(Command::EndGesture {
            gesture: GestureId(3),
        });
        assert_eq!(engine.process(), Dirty::AVATAR);
        assert_eq!(engine.document().avatar.form, 0.0);
        assert_eq!(engine.history().undo_steps(), 1);
        let u = update(&mut engine).unwrap();
        assert_eq!(u.avatar.unwrap().form, 0.0);
        assert_eq!(u.history.unwrap().undo_label, Some(EditLabel::SetForm));

        engine.submit(Command::Edit {
            edit: Edit::SetForm { amount: 1.5 },
            gesture: None,
        });
        assert_eq!(engine.process(), Dirty::NONE);
        let u = update(&mut engine).unwrap();
        assert!(rejected(RejectReason::OutOfRange)(&u.events[0]));

        engine.submit(Command::Undo {});
        assert_eq!(engine.process(), Dirty::AVATAR);
        assert_eq!(*engine.document(), Document::new_project());
        assert_eq!(update(&mut engine).unwrap().avatar.unwrap().form, 1.0);
    }

    /// The slider "Vestibilità" (M3-T31a): `setEase` from the UI reaches the document and the
    /// body, a drag is one undo step, and the avatar section says the ease and its gains.
    #[test]
    fn set_ease_is_an_undoable_edit_of_the_avatar() {
        let mut engine = settled();
        assert_eq!(engine.avatar.ease_mm, 0.0);
        for (mm, gesture) in [("5", 3), ("12.5", 3), ("20", 3)] {
            assert!(engine.submit_json(&format!(
                r#"{{"type":"edit","edit":{{"type":"setEase","mm":{mm}}},"gesture":{gesture}}}"#
            )));
        }
        engine.submit(Command::EndGesture {
            gesture: GestureId(3),
        });
        assert_eq!(engine.process(), Dirty::AVATAR);
        assert_eq!(engine.document().fit.ease_mm, 20.0);
        assert_eq!(engine.scene().body.ease_mm(), 20.0);
        assert_eq!(engine.history().undo_steps(), 1);
        let u = update(&mut engine).unwrap();
        let avatar = u.avatar.unwrap();
        assert_eq!(avatar.ease_mm, 20.0);
        assert_eq!(avatar.ease_gain_mm, engine.scene().body.ease_gain_mm());
        assert!(
            avatar.ease_gain_mm.iter().all(|&gain| gain > 100.0),
            "{avatar:?}"
        );
        assert_eq!(u.history.unwrap().undo_label, Some(EditLabel::SetEase));

        for mm in [20.5, 35.0, -1.0] {
            engine.submit(Command::Edit {
                edit: Edit::SetEase { mm },
                gesture: None,
            });
            assert_eq!(engine.process(), Dirty::NONE);
            let u = update(&mut engine).unwrap();
            assert!(rejected(RejectReason::OutOfRange)(&u.events[0]));
        }
        engine.submit(Command::Undo {});
        assert_eq!(engine.process(), Dirty::AVATAR);
        assert_eq!(*engine.document(), Document::new_project());
        assert!(!engine.scene().body.on_ease());
        assert_eq!(update(&mut engine).unwrap().avatar.unwrap().ease_mm, 0.0);
    }

    /// A point inside the first face of the left half of the body.
    fn left_anchor(engine: &Engine) -> Anchor {
        let scene = engine.scene();
        let topo = scene.body.topology();
        let face = (0..topo.face_count())
            .find(|&f| {
                let p = SurfacePoint::new(mou_mesh::FaceId(f), [0.25, 0.25]).unwrap();
                scene.mirror.side_of(topo, p) == Some(Side::Left)
            })
            .unwrap();
        Anchor {
            face,
            u: 0.25,
            v: 0.25,
        }
    }

    /// The mirror cannot be turned on over a piece, a node or a line on the right half (M3-T15):
    /// refused with `rightSide`, nothing changes; once they are gone it turns on.
    #[test]
    fn the_mirror_is_refused_over_the_right_half() {
        let mut engine = settled();
        engine.submit(Command::Edit {
            edit: Edit::SetSymmetry { on: false },
            gesture: None,
        });
        engine.process();
        let left = left_anchor(&engine);
        let right = {
            let scene = engine.scene();
            let p = SurfacePoint::new(mou_mesh::FaceId(left.face), [left.u, left.v]).unwrap();
            crate::scene::anchor(scene.mirror.map().unwrap().point(p))
        };
        for (k, at) in [left, right].into_iter().enumerate() {
            let id = engine.new_node_id().unwrap();
            engine
                .apply_line_edit(Edit::AddNode { id, at }, None, EditLabel::DrawLine)
                .unwrap();
            engine.process();
            update(&mut engine);
            let (doc, steps) = (engine.document().clone(), engine.history().undo_steps());
            engine.submit(Command::Edit {
                edit: Edit::SetSymmetry { on: true },
                gesture: Some(GestureId(40 + u32::try_from(k).unwrap())),
            });
            engine.process();
            let u = update(&mut engine).unwrap();
            if k == 0 {
                // A node on the left: on.
                assert!(engine.document().symmetry);
                assert!(!engine.lines_view().right_half);
                assert_eq!(u.events, []);
                engine.submit(Command::Undo {});
                engine.process();
                update(&mut engine);
            } else {
                assert!(u.events.iter().any(rejected(RejectReason::RightSide)));
                assert_eq!(engine.document(), &doc);
                assert!(engine.lines_view().right_half);
                assert_eq!(engine.history().undo_steps(), steps);
            }
        }
        // The node on the right undone: on.
        engine.submit(Command::Undo {});
        engine.submit(Command::Edit {
            edit: Edit::SetSymmetry { on: true },
            gesture: None,
        });
        engine.process();
        assert!(engine.document().symmetry);
    }

    /// The switch "Specchio" and the kind of a centre edge (M3-T11): `setSymmetry` and
    /// `setEdgeCentre` from the UI reach the document, are one undo step each (a tap closes
    /// its gesture), and the mirror comes back in the lines section.
    #[test]
    fn the_mirror_and_the_centres_are_undoable_taps() {
        let mut engine = settled();
        // From a document with the mirror off.
        engine.submit(Command::Edit {
            edit: Edit::SetSymmetry { on: false },
            gesture: None,
        });
        engine.process();
        update(&mut engine);
        let seed = left_anchor(&engine);
        let id = engine.new_piece_id().unwrap();
        engine
            .apply_line_edit(
                Edit::AddPiece {
                    id,
                    seed,
                    name: Box::default(),
                },
                None,
                EditLabel::AddPiece,
            )
            .unwrap();
        engine.process();
        update(&mut engine);
        let start = engine.document().clone();
        let steps = engine.history().undo_steps();
        assert!(
            engine.submit_json(
                r#"{"type":"edit","edit":{"type":"setSymmetry","on":true},"gesture":7}"#
            )
        );
        assert_eq!(engine.process(), Dirty::SYMMETRY);
        assert!(engine.document().symmetry);
        let u = update(&mut engine).unwrap();
        assert!(u.lines.unwrap().symmetry);
        assert_eq!(u.history.unwrap().undo_label, Some(EditLabel::SetSymmetry));
        let edge = EdgeKey {
            piece: id,
            curve: CurveId::CENTRE_BACK,
        };
        // The same gesture again: a new step, the tap closed the first one.
        for kind in ["seam", "open"] {
            assert!(engine.submit_json(&format!(
                r#"{{"type":"edit","edit":{{"type":"setEdgeCentre","edge":{{"piece":{},"curve":{}}},"kind":"{kind}"}},"gesture":7}}"#,
                id.0,
                CurveId::CENTRE_BACK.0
            )));
        }
        assert_eq!(engine.process(), Dirty::EDGES);
        assert_eq!(
            engine.document().edges.centre(edge),
            Some(crate::CentreKind::Open)
        );
        assert_eq!(engine.history().undo_steps(), steps + 3);
        let u = update(&mut engine).unwrap();
        assert_eq!(u.history.unwrap().undo_label, Some(EditLabel::SetCentre));
        // Not a centre: refused, nothing changes.
        engine.submit(Command::Edit {
            edit: Edit::SetEdgeCentre {
                edge: EdgeKey {
                    piece: id,
                    curve: CurveId(0),
                },
                kind: None,
            },
            gesture: None,
        });
        assert_eq!(engine.process(), Dirty::NONE);
        assert!(rejected(RejectReason::OutOfRange)(
            &update(&mut engine).unwrap().events[0]
        ));
        for _ in 0..3 {
            engine.submit(Command::Undo {});
        }
        engine.process();
        assert_eq!(*engine.document(), start);
        assert!(!update(&mut engine).unwrap().lines.unwrap().symmetry);
    }

    /// The centres are never handed out (M3-T11): settings that name them do not move the
    /// ids of the new lines, and the last id of a line of the user is `CurveId::MAX`.
    #[test]
    fn new_line_ids_skip_the_centres() {
        let mut doc = Document::new_project();
        doc.apply(&Edit::AddPiece {
            id: PieceId(4),
            seed: Anchor {
                face: 0,
                u: 0.0,
                v: 0.0,
            },
            name: Box::default(),
        })
        .unwrap();
        for curve in [CurveId::CENTRE_FRONT, CurveId::CENTRE_BACK] {
            let edge = EdgeKey {
                piece: PieceId(4),
                curve,
            };
            doc.apply(&Edit::SetEdgeCentre {
                edge,
                kind: Some(crate::CentreKind::Open),
            })
            .unwrap();
            doc.apply(&Edit::SetEdgeAllowance {
                edge,
                mm: Some(20.0),
            })
            .unwrap();
        }
        let mut ids = IdAllocator::default();
        assert_eq!(ids.curve(&doc.lines, &doc.edges), Some(CurveId(0)));
        assert_eq!(ids.piece(&doc), Some(PieceId(5)));
        let mut ids = IdAllocator {
            curve: CurveId::MAX.0,
            ..IdAllocator::default()
        };
        assert_eq!(ids.curve(&doc.lines, &doc.edges), Some(CurveId::MAX));
        assert_eq!(
            ids.curve(&doc.lines, &doc.edges),
            None,
            "exhausted, not a centre"
        );
    }

    #[test]
    fn undo_and_redo_round_trip() {
        let mut engine = settled();
        engine.submit(edit(Measurement::Hips, 1050.0, None));
        engine.submit(Command::Undo {});
        assert_eq!(engine.process(), Dirty::AVATAR);
        assert_eq!(*engine.document(), Document::new_project());
        let u = update(&mut engine).unwrap();
        let history = u.history.unwrap();
        assert!(!history.can_undo && history.can_redo);
        assert!(history.redo_label.is_some());
        engine.submit(Command::Redo {});
        engine.process();
        let u = update(&mut engine).unwrap();
        assert!(u.history.unwrap().can_undo);
        assert_eq!(
            u.avatar.unwrap().measurements[Measurement::Hips.index()].value_mm,
            1050.0
        );
    }

    #[test]
    fn one_undo_reverts_a_gesture_on_two_keys() {
        let mut engine = settled();
        engine.submit(edit(Measurement::Hips, 1050.0, None));
        for (key, value) in [
            (Measurement::Waist, 730.0),
            (Measurement::Bust, 950.0),
            (Measurement::Waist, 740.0),
        ] {
            engine.submit(edit(key, value, Some(7)));
        }
        engine.process();
        let after = engine.document().clone();
        update(&mut engine).unwrap();
        assert_eq!(engine.history().undo_steps(), 2);

        engine.submit(Command::Undo {});
        assert_eq!(engine.process(), Dirty::AVATAR);
        let m = &engine.document().avatar.measurements;
        assert_eq!(m.get(Measurement::Hips), 1050.0);
        assert_eq!(
            m.get(Measurement::Waist),
            Measurement::Waist.spec().initial_mm
        );
        assert_eq!(
            m.get(Measurement::Bust),
            Measurement::Bust.spec().initial_mm
        );
        let history = update(&mut engine).unwrap().history.unwrap();
        assert!(history.can_undo && history.can_redo);
        assert_eq!(
            history.redo_label,
            Some(EditLabel::SetMeasurement {
                key: Measurement::Waist
            })
        );

        engine.submit(Command::Redo {});
        engine.process();
        assert_eq!(*engine.document(), after);
    }

    #[test]
    fn undo_or_redo_without_history_is_an_event() {
        let mut engine = settled();
        engine.submit(Command::Undo {});
        engine.submit(Command::Redo {});
        assert_eq!(engine.process(), Dirty::NONE);
        let u = update(&mut engine).unwrap();
        assert_eq!(u.events.len(), 2);
        assert!(rejected(RejectReason::NothingToUndo)(&u.events[0]));
        assert!(rejected(RejectReason::NothingToRedo)(&u.events[1]));
        assert!(u.history.is_none() && u.avatar.is_none());
        // Events are delivered once.
        assert!(engine.write_update_json().is_none());
    }

    #[test]
    fn invalid_edits_are_events() {
        let mut engine = settled();
        engine.submit(edit(Measurement::Waist, 5.0, None));
        engine.submit(edit(Measurement::Waist, f64::NAN, Some(1)));
        assert_eq!(engine.process(), Dirty::NONE);
        assert_eq!(*engine.document(), Document::new_project());
        let u = update(&mut engine).unwrap();
        assert!(rejected(RejectReason::OutOfRange)(&u.events[0]));
        assert!(rejected(RejectReason::NotFinite)(&u.events[1]));
        assert!(u.history.is_none() && u.avatar.is_none());
    }

    #[test]
    fn malformed_json_is_an_event() {
        let mut engine = settled();
        assert!(!engine.submit_json("{\"type\":\"undo\",\"extra\":1}"));
        assert!(!engine.submit_json("not json"));
        assert!(!engine.submit_json(
            r#"{"type":"edit","edit":{"type":"setMeasurement","key":"waist","valueMm":null},"gesture":null}"#
        ));
        assert!(engine.submit_json(
            r#"{"type":"edit","edit":{"type":"setMeasurement","key":"waist","valueMm":760},"gesture":null}"#
        ));
        assert_eq!(engine.process(), Dirty::AVATAR);
        let u = update(&mut engine).unwrap();
        assert_eq!(u.events.len(), 3);
        assert!(u.events.iter().all(rejected(RejectReason::Malformed)));
        assert!(u.avatar.is_some());
    }

    #[test]
    fn gesture_sends_history_only_when_it_changes() {
        let mut engine = settled();
        engine.submit(edit(Measurement::Waist, 730.0, Some(4)));
        engine.process();
        assert!(update(&mut engine).unwrap().history.is_some());
        engine.submit(edit(Measurement::Waist, 740.0, Some(4)));
        engine.process();
        let u = update(&mut engine).unwrap();
        assert!(u.history.is_none());
        assert!(u.avatar.is_some());
        assert_eq!(engine.history().undo_len(), 1);

        engine.submit(Command::CancelGesture {
            gesture: GestureId(4),
        });
        assert_eq!(engine.process(), Dirty::AVATAR);
        assert_eq!(*engine.document(), Document::new_project());
        let u = update(&mut engine).unwrap();
        assert_eq!(u.history.unwrap(), HistoryView::default());
        // Cancelling a closed gesture does nothing and says nothing.
        engine.submit(Command::CancelGesture {
            gesture: GestureId(4),
        });
        assert_eq!(engine.process(), Dirty::NONE);
        assert!(engine.write_update_json().is_none());
    }

    #[test]
    fn perf_section_follows_the_overlay() {
        let mut engine = settled();
        let perf = PerfView {
            enabled: true,
            frame_cpu_ms: 2.0,
            passes: vec![PassTimingView {
                label: "triangle".into(),
                gpu_ms: f32::NAN,
            }],
        };
        engine.set_perf(&perf);
        assert!(!engine.perf_overlay());
        assert!(engine.write_update_json().is_none());

        engine.submit(Command::SetPerfOverlay { enabled: true });
        engine.process();
        assert!(engine.perf_overlay());
        let u = update(&mut engine).unwrap();
        let sent = u.perf.unwrap();
        assert!(sent.enabled);
        assert_eq!(sent.passes[0].gpu_ms, 0.0, "NaN is sent as 0");
        engine.set_perf(&PerfView {
            enabled: false,
            ..perf
        });
        let sent = update(&mut engine).unwrap().perf.unwrap();
        assert!(sent.enabled, "the engine owns the overlay flag");

        engine.submit(Command::SetPerfOverlay { enabled: false });
        engine.process();
        assert!(!update(&mut engine).unwrap().perf.unwrap().enabled);
        engine.submit(Command::SetPerfOverlay { enabled: false });
        engine.process();
        assert!(engine.write_update_json().is_none());
    }

    #[test]
    fn system_section_is_sent_when_set() {
        let mut engine = settled();
        let system = SystemView {
            adapter_name: "test".into(),
            backend: "metal".into(),
            timestamp_query: true,
            ..SystemView::default()
        };
        engine.set_system(system.clone());
        let u = update(&mut engine).unwrap();
        assert_eq!(u.system, Some(system));
        assert!(u.history.is_none());
    }

    #[test]
    fn mark_all_dirty_resends_everything() {
        let mut engine = settled();
        engine.mark_all_dirty();
        assert_eq!(engine.process(), Dirty::ALL);
        let u = update(&mut engine).unwrap();
        assert_eq!(u.revision, 2);
        assert!(u.history.is_some() && u.avatar.is_some());
        assert!(u.perf.is_some() && u.system.is_some());
        assert!(u.lines.is_some() && u.interaction.is_some() && u.anchors.is_some());
    }

    #[test]
    fn revision_grows_with_every_update() {
        let mut engine = Engine::new();
        let mut last = 0;
        for i in 0..5 {
            engine.submit(edit(Measurement::Rise, 300.0 + f64::from(i), None));
            engine.process();
            let u = update(&mut engine).unwrap();
            assert!(u.revision > last);
            last = u.revision;
        }
    }

    #[test]
    fn diverged_history_is_repaired_and_reported() {
        let mut engine = settled();
        engine.submit(edit(Measurement::Waist, 750.0, None));
        engine.process();
        update(&mut engine).unwrap();
        // Change the document behind the history's back: the inverse no longer has effect.
        let waist = Measurement::Waist.spec().initial_mm;
        engine.doc.apply(&set(Measurement::Waist, waist)).unwrap();
        engine.doc.apply(&set(Measurement::Hips, 1100.0)).unwrap();
        engine.submit(Command::Undo {});
        assert_eq!(engine.process(), Dirty::ALL);
        assert_eq!(*engine.document(), Document::new_project());
        let u = update(&mut engine).unwrap();
        assert_eq!(u.events, [Event::HistoryRepaired {}]);
        assert_eq!(
            u.avatar.unwrap().measurements[Measurement::Hips.index()].value_mm,
            Measurement::Hips.spec().initial_mm
        );
    }

    #[test]
    fn repaired_history_keeps_the_curves_on_the_document() {
        let mut engine = settled();
        let face = |engine: &Engine| engine.scene.body.topology().face_count() / 2;
        let at = |face: u32| Anchor {
            face,
            u: 0.3,
            v: 0.3,
        };
        let (first, second, curve_id) = (NodeId(0), NodeId(1), CurveId(0));
        let base = face(&engine);
        for (id, face) in [(first, base), (second, base + 40)] {
            engine
                .apply_line_edit(
                    Edit::AddNode { id, at: at(face) },
                    None,
                    EditLabel::DrawLine,
                )
                .unwrap();
        }
        let curve = Edit::AddCurve {
            id: curve_id,
            kind: CurveKind::Geodesic,
            nodes: vec![first, second],
        };
        engine
            .apply_line_edit(curve, None, EditLabel::DrawLine)
            .unwrap();
        engine
            .apply_line_edit(
                Edit::MoveNode {
                    id: second,
                    at: at(base + 80),
                },
                None,
                EditLabel::MoveNode,
            )
            .unwrap();
        engine.process();
        update(&mut engine).unwrap();
        // Behind the history's back: the curve goes, so the undo of the move fails.
        engine
            .doc
            .apply(&Edit::RemoveCurve { id: curve_id })
            .unwrap();
        engine.doc.apply(&Edit::RemoveNode { id: second }).unwrap();
        engine.submit(Command::Undo {});
        engine.process();
        let sent = update(&mut engine).unwrap();
        assert_eq!(sent.events, [Event::HistoryRepaired {}]);
        let lines = &engine.document().lines;
        let curves = engine.scene().curves.curves();
        assert_eq!(curves.len(), lines.curve_count());
        for (derived, curve) in curves.iter().zip(lines.curves()) {
            assert_eq!(derived.id(), curve.id);
            assert!(!derived.stale());
            assert!(derived.length_mm() > 0.0);
        }
        let view = sent.lines.expect("the lines changed");
        assert_eq!(view.curves.len(), lines.curve_count());
    }

    #[test]
    fn apply_size_is_one_undo_step() {
        let mut engine = settled();
        engine.submit(Command::ApplySize {
            size: 50,
            gesture: GestureId(3),
        });
        assert_eq!(engine.process(), Dirty::AVATAR);
        assert_eq!(
            engine.history().open_gesture(),
            None,
            "a tap closes its step"
        );
        let row = SizeRow::of(50).unwrap();
        let m = &engine.document().avatar.measurements;
        for (key, value) in row.entries() {
            assert_eq!(m.get(Measurement::from_mesh(key)), value);
        }
        let u = update(&mut engine).unwrap();
        assert_eq!(u.avatar.unwrap().size, Some(50));
        let history = u.history.unwrap();
        assert_eq!(history.undo_label, Some(EditLabel::ApplySize { size: 50 }));
        assert_eq!(engine.history().undo_steps(), 1);

        engine.submit(Command::Undo {});
        engine.process();
        assert_eq!(*engine.document(), Document::new_project());
        assert_eq!(update(&mut engine).unwrap().avatar.unwrap().size, Some(42));
        engine.submit(Command::Redo {});
        engine.process();
        assert_eq!(engine.avatar.size, Some(50));
    }

    #[test]
    fn apply_size_outside_the_table_is_rejected() {
        let mut engine = settled();
        for size in [36, 43, 56] {
            engine.submit(Command::ApplySize {
                size,
                gesture: GestureId(size),
            });
        }
        // The size the document already has: nothing to do, nothing to undo.
        engine.submit(Command::ApplySize {
            size: 42,
            gesture: GestureId(1),
        });
        assert_eq!(engine.process(), Dirty::NONE);
        let u = update(&mut engine).unwrap();
        assert_eq!(u.events.len(), 3);
        assert!(u.events.iter().all(rejected(RejectReason::OutOfRange)));
        assert!(!engine.history().can_undo());
    }

    #[test]
    fn the_avatar_section_reports_the_fitted_body() {
        let mut engine = Engine::new();
        engine.process();
        let avatar = update(&mut engine).unwrap().avatar.unwrap();
        assert_eq!(avatar.sizes, [38, 40, 42, 44, 46, 48, 50, 52, 54]);
        assert_eq!(avatar.size, Some(42));
        for view in &avatar.measurements {
            assert!(view.reached, "{view:?}");
            assert!((view.actual_mm - view.value_mm).abs() <= 5.0, "{view:?}");
        }
        // Moving one measurement leaves the size; a waist the body cannot have together with
        // the others is measured, not reached.
        engine.submit(edit(Measurement::Waist, 1050.0, None));
        engine.process();
        let avatar = update(&mut engine).unwrap().avatar.unwrap();
        assert_eq!(avatar.size, None);
        let waist = avatar.measurements[Measurement::Waist.index()];
        assert!(!waist.reached, "{waist:?}");
        assert!(waist.actual_mm < 1045.0, "{waist:?}");
    }

    #[test]
    fn a_measurement_reshapes_and_reframes_the_body() {
        let mut engine = settled();
        let body = &engine.scene().body;
        let (revision, bounds) = (body.revision(), body.bounds());
        engine.take_view_changed();
        engine.submit(edit(Measurement::Height, 1750.0, None));
        engine.process();
        let body = &engine.scene().body;
        assert_ne!(body.revision(), revision);
        assert!(body.bounds().max.y > bounds.max.y + 100.0);
        assert_eq!(engine.body_bounds(), body.bounds());
        assert!(
            engine.take_view_changed(),
            "reframed: the user did not move"
        );
        // Once the user moved the camera, a new body does not move it.
        engine.submit(Command::CameraOrbit {
            dx_px: 20.0,
            dy_px: 0.0,
        });
        engine.process();
        engine.take_view_changed();
        let camera = *engine.camera();
        engine.submit(edit(Measurement::Height, 1500.0, None));
        engine.process();
        assert_eq!(*engine.camera(), camera);
        assert!(!engine.take_view_changed());
    }

    #[test]
    fn anchors_follow_the_view_and_the_body() {
        let mut engine = settled();
        engine.submit(Command::SetAnchors { enabled: true });
        engine.process();
        let anchors = update(&mut engine).unwrap().anchors.unwrap();
        assert_eq!(anchors.points.len(), LandmarkKey::COUNT);
        let at = |a: &AnchorsView, key: LandmarkKey| a.points[key.index()];
        // From the front: the bust points show, the nape does not.
        assert!(at(&anchors, LandmarkKey::BustApexL).visible);
        assert!(at(&anchors, LandmarkKey::NeckFront).visible);
        assert!(!at(&anchors, LandmarkKey::NeckBack).visible);
        let head = at(&anchors, LandmarkKey::TopOfHead);
        let sole = at(&anchors, LandmarkKey::Sole);
        assert!(head.y_px < sole.y_px, "y grows downwards");

        // Nothing moved: nothing sent.
        engine.process();
        assert!(engine.write_update_json().is_none());
        // The camera moves: sent again.
        engine.submit(Command::CameraView {
            view: ViewPreset::Back,
        });
        engine.process();
        let back = update(&mut engine).unwrap().anchors.unwrap();
        assert!(at(&back, LandmarkKey::NeckBack).visible);
        assert!(!at(&back, LandmarkKey::BustApexL).visible);
        // The body changes: sent again.
        engine.submit(edit(Measurement::Height, 1700.0, None));
        engine.process();
        assert!(update(&mut engine).unwrap().anchors.is_some());

        engine.submit(Command::SetAnchors { enabled: false });
        engine.process();
        let off = update(&mut engine).unwrap().anchors.unwrap();
        assert!(!off.enabled && off.points.is_empty());
        engine.submit(Command::CameraOrbit {
            dx_px: 5.0,
            dy_px: 0.0,
        });
        engine.process();
        assert!(engine.write_update_json().is_none());
    }

    #[test]
    fn line_edits_check_their_anchor_against_the_body() {
        let mut engine = settled();
        let faces = engine.scene().body.topology().face_count();
        let id = engine.new_node_id().unwrap();
        let add = |face| Edit::AddNode {
            id,
            at: Anchor {
                face,
                u: 0.25,
                v: 0.25,
            },
        };
        assert_eq!(
            engine.apply_line_edit(add(faces), None, EditLabel::DrawLine),
            Err(RejectReason::InvalidAnchor)
        );
        assert!(engine.document().lines.is_empty());
        assert_eq!(
            engine.apply_line_edit(add(faces - 1), None, EditLabel::DrawLine),
            Ok(())
        );
        assert_eq!(engine.process(), Dirty::LINES);
    }

    /// D21: ids grow, are never handed out twice, and restart after the document's largest.
    #[test]
    fn ids_are_never_reused() {
        let mut engine = settled();
        let at = Anchor {
            face: 0,
            u: 0.0,
            v: 0.0,
        };
        let a = engine.new_node_id().unwrap();
        let b = engine.new_node_id().unwrap();
        assert!(b > a);
        engine
            .apply_line_edit(Edit::AddNode { id: b, at }, None, EditLabel::DrawLine)
            .unwrap();
        engine.submit(Command::Undo {});
        engine.process();
        // `b` may come back with a redo: never handed out again.
        let c = engine.new_node_id().unwrap();
        assert!(c > b);
        assert_eq!(engine.new_curve_id(), Some(CurveId(0)));
        assert_eq!(engine.new_curve_id(), Some(CurveId(1)));

        let mut lines = Lines::default();
        Document::default().lines.clone_into(&mut lines);
        let mut doc = Document::default();
        doc.apply(&Edit::AddNode { id: NodeId(9), at }).unwrap();
        let mut ids = IdAllocator::default();
        assert_eq!(ids.node(&doc.lines), Some(NodeId(10)));
        assert_eq!(ids.curve(&doc.lines, &doc.edges), Some(CurveId(0)));
        doc.apply(&Edit::AddNode {
            id: NodeId::MAX,
            at,
        })
        .unwrap();
        assert_eq!(ids.node(&doc.lines), None, "exhausted");
    }

    const SKIRT: &str = include_str!("../../../tests/golden/gonna/project.json");

    fn load(engine: &mut Engine, json: &str) -> UiUpdate {
        engine.submit(Command::LoadDocument {
            json: json.to_owned(),
        });
        engine.process();
        update(engine).unwrap()
    }

    /// A reference garment opens whole, with the body of its size, as one undo step whose
    /// undo gives back the document of before; the selection does not survive it.
    #[test]
    fn load_document_is_one_undo_step() {
        let mut engine = settled();
        engine.submit(Command::Edit {
            edit: set(Measurement::Waist, 700.0),
            gesture: None,
        });
        engine.process();
        let before = engine.document().clone();
        let golden: Document = serde_json::from_str(SKIRT).unwrap();
        assert_ne!(golden.avatar, before.avatar, "the garments are at size 44");

        let up = load(&mut engine, SKIRT);
        assert!(up.events.is_empty(), "{:?}", up.events);
        // The page reads which document it shows (review M5-2, N2): the load is step 2.
        let history = up.history.unwrap();
        assert_eq!((history.step, history.loaded), (2, 2));
        assert_eq!(engine.document(), &golden);
        assert_eq!(up.avatar.unwrap().size, Some(44));
        assert_eq!(
            up.lines.unwrap().curves.len(),
            golden.lines.curves().count()
        );
        assert_eq!(up.pieces.unwrap().pieces.len(), 2);
        assert_eq!(engine.history().undo_label(), Some(EditLabel::LoadDocument));
        assert!(engine.history().verify(engine.document()));

        // The same document again is no step.
        let steps = engine.history().undo_steps();
        engine.submit(Command::LoadDocument {
            json: SKIRT.to_owned(),
        });
        engine.process();
        assert_eq!(engine.history().undo_steps(), steps);

        engine.submit(Command::SelectPiece { id: PieceId(0) });
        engine.process();
        assert!(engine.interaction().selection.is_some());
        engine.submit(Command::Undo {});
        engine.process();
        assert_eq!(engine.document(), &before);
        assert_eq!(engine.interaction().selection, None);
        let history = update(&mut engine).unwrap().history.unwrap();
        assert_eq!((history.step, history.loaded), (1, 0));
        engine.submit(Command::Redo {});
        engine.process();
        assert_eq!(engine.document(), &golden);
        let history = update(&mut engine).unwrap().history.unwrap();
        assert_eq!((history.step, history.loaded), (2, 2));
        // New ids start after the garment's.
        let node = engine.new_node_id().unwrap();
        assert!(golden.lines.node_ids().iter().all(|&id| id < node));
    }

    /// An example goes on the body the user has (M2 review M1): its lines, pieces and
    /// settings of the cutting, the measurements and the form of before. One undo step,
    /// like an opened document; an example of another base body is rejected.
    #[test]
    fn an_example_keeps_the_body() {
        let mut engine = settled();
        engine.submit(Command::Edit {
            edit: set(Measurement::Waist, 700.0),
            gesture: None,
        });
        engine.submit(Command::Edit {
            edit: Edit::SetForm { amount: 0.5 },
            gesture: None,
        });
        engine.process();
        let before = engine.document().clone();
        let golden: Document = serde_json::from_str(SKIRT).unwrap();
        assert_ne!(golden.avatar, before.avatar);

        engine.submit(Command::OpenExample {
            json: SKIRT.to_owned(),
        });
        engine.process();
        let up = update(&mut engine).unwrap();
        assert!(up.events.is_empty(), "{:?}", up.events);
        let doc = engine.document();
        assert_eq!(doc.avatar, before.avatar, "the body stays");
        assert_eq!(doc.lines, golden.lines);
        assert_eq!(doc.pieces, golden.pieces);
        assert_eq!(doc.edges, golden.edges);
        assert_eq!(doc.mirrored, golden.mirrored);
        assert_eq!(up.pieces.unwrap().pieces.len(), 2);
        assert_eq!(engine.history().undo_label(), Some(EditLabel::LoadDocument));
        assert!(engine.history().verify(engine.document()));

        // The same example again is no step.
        let steps = engine.history().undo_steps();
        engine.submit(Command::OpenExample {
            json: SKIRT.to_owned(),
        });
        engine.process();
        assert_eq!(engine.history().undo_steps(), steps);

        engine.submit(Command::Undo {});
        engine.process();
        assert_eq!(engine.document(), &before);

        // Another base body is not this body's example.
        let other_body = SKIRT.replacen("\"base\": 1", "\"base\": 77", 1);
        engine.submit(Command::OpenExample { json: other_body });
        engine.process();
        let up = update(&mut engine).unwrap();
        assert!(
            up.events
                .iter()
                .any(rejected(RejectReason::InvalidDocument)),
            "{:?}",
            up.events
        );
        assert_eq!(engine.document(), &before);
    }

    /// A document that does not fit is a typed rejection and changes nothing.
    #[test]
    fn invalid_documents_are_rejected() {
        let mut engine = settled();
        let off_body = SKIRT.replacen("\"face\": 7599", "\"face\": 99999999", 1);
        let other_body = SKIRT.replacen("\"base\": 1", "\"base\": 77", 1);
        let bad_measure = SKIRT.replacen("\"waist\": 720.0", "\"waist\": 5.0", 1);
        for json in [
            "",
            "{",
            "[]",
            "{\"avatar\":1}",
            off_body.as_str(),
            other_body.as_str(),
            bad_measure.as_str(),
        ] {
            assert_ne!(json, SKIRT);
            let up = load(&mut engine, json);
            assert!(
                up.events
                    .iter()
                    .any(rejected(RejectReason::InvalidDocument)),
                "{json:.60}: {:?}",
                up.events
            );
            assert_eq!(engine.document(), &Document::new_project());
            assert!(!engine.history().can_undo());
        }
    }

    /// A piece that folds or overlaps stops the print, and the preview says so (the
    /// reference garments have none: the issue is forced on a piece of the skirt).
    #[test]
    fn a_piece_that_folds_or_overlaps_stops_the_print() {
        use crate::update::FlattenIssueKind;
        let mut engine = Engine::new();
        load(&mut engine, SKIRT);
        engine.submit(Command::SetMode {
            mode: Mode::Pattern,
        });
        engine.process();
        let piece = engine.document().pieces.ids()[1];
        for (issue, why) in [
            (FlattenIssueKind::Overlap, NotPrintable::Overlap { piece }),
            (FlattenIssueKind::Flipped, NotPrintable::Flipped { piece }),
            (
                FlattenIssueKind::Failed,
                NotPrintable::NotFlattened { piece },
            ),
        ] {
            engine.scene_mut().pattern.force_issue(piece, issue);
            engine.submit(Command::PreviewPrint {
                paper: Some(Paper::A4),
                sizes: Box::default(),
            });
            engine.submit(Command::ExportPdf {
                paper: Paper::A4,
                title: None,
                sizes: Box::default(),
            });
            engine.process();
            let u = update(&mut engine).unwrap();
            assert!(
                u.events.iter().any(|e| *e
                    == Event::CommandRejected {
                        reason: RejectReason::NotPrintable,
                        detail: format!("{why:?}"),
                        print: Some(why),
                        document: None,
                        sizes: None,
                    }),
                "{:?}",
                u.events
            );
            assert_eq!(engine.take_export(), Vec::<u8>::new());
            let pages = u.pattern.and_then(|p| p.pages).unwrap();
            assert_eq!(pages.blocked, Some(why));
            // The preview still shows the sheets.
            assert_ne!(pages.sheets.len(), 0);
            engine.submit(Command::PreviewPrint {
                paper: None,
                sizes: Box::default(),
            });
            engine.process();
        }
        // `tight`, `snug`, `loose` and `edgeOff` print, and the PDF lists them (M2 review M3).
        for issue in [
            FlattenIssueKind::Tight,
            FlattenIssueKind::Snug,
            FlattenIssueKind::Loose,
            FlattenIssueKind::EdgeOff,
        ] {
            engine.scene_mut().pattern.force_issue(piece, issue);
            engine.submit(Command::ExportPdf {
                paper: Paper::A0,
                title: None,
                sizes: Box::default(),
            });
            engine.process();
            let u = update(&mut engine).unwrap();
            let [Event::ExportReady { warnings, .. }] = &u.events[..] else {
                panic!("{issue:?}: {:?}", u.events);
            };
            let listed = warnings.iter().any(|w| match (*w, issue) {
                (crate::PrintWarning::Tight { piece: p, .. }, FlattenIssueKind::Tight)
                | (crate::PrintWarning::Snug { piece: p, .. }, FlattenIssueKind::Snug)
                | (crate::PrintWarning::Loose { piece: p, .. }, FlattenIssueKind::Loose)
                | (crate::PrintWarning::EdgeOff { piece: p }, FlattenIssueKind::EdgeOff) => {
                    p == piece
                }
                _ => false,
            });
            assert!(listed, "{issue:?}: {warnings:?}");
        }
    }
}
