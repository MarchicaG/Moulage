//! What the core sends to the UI: at most one [`UiUpdate`] per frame (D7).
//!
//! An update carries the transient events and only the state sections that changed; the UI
//! merges the present sections into its state and leaves the others untouched.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::FabricPreset;
use crate::closures::{ClosureFrom, ClosureKind};
use crate::command::{Mode, Paper};
use crate::doc::{DEFAULT_FORM, EASE_MAX_MM, Measurement, Measurements};
use crate::edit::{EditLabel, GestureId};
use crate::event::Event;
use crate::history::History;
use crate::lines::{CurveId, CurveKind, Lines, NodeId};
use crate::pieces::{Copies, EdgeKey, Edges, Mirrored, PieceId, Pieces};
use crate::refs::{LandmarkKey, RefLineKey};
use crate::scene::elastics::ElasticAt;
pub use crate::scene::entry::RemedyPart as EntryRemedyPart;
pub use crate::scene::entry::Widen as EntryWiden;
use crate::scene::entry::{
    OpenSide, Place as EntryPlace, Silence as EntrySilence, Verdict as EntryVerdict,
};
use crate::scene::{CurveScene, DerivedCurve};
use crate::sketch::{DeclineReason, SketchProblem};

/// One message from the core to the UI. Absent sections are unchanged.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct UiUpdate {
    /// Grows by one with every update sent; the UI ignores updates that do not grow it.
    pub revision: u32,
    /// Events since the previous update, in order. Delivered once.
    pub events: Vec<Event>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub history: Option<HistoryView>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub avatar: Option<AvatarView>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub lines: Option<LinesView>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub pieces: Option<PiecesView>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub pattern: Option<PatternView>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub interaction: Option<InteractionView>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub anchors: Option<AnchorsView>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub drape: Option<DrapeView>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub guide: Option<GuideView>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub sizes: Option<SizesView>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub sketch: Option<SketchView>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub perf: Option<PerfView>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub system: Option<SystemView>,
}

/// Borrowed twin of [`UiUpdate`], serialized without cloning the sections.
///
/// Must produce exactly the JSON of [`UiUpdate`]; a test checks it.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct UiUpdateRef<'a> {
    pub revision: u32,
    pub events: &'a [Event],
    #[serde(skip_serializing_if = "Option::is_none")]
    pub history: Option<&'a HistoryView>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub avatar: Option<&'a AvatarView>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lines: Option<&'a LinesView>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pieces: Option<&'a PiecesView>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pattern: Option<&'a PatternView>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub interaction: Option<&'a InteractionView>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub anchors: Option<&'a AnchorsView>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub drape: Option<&'a DrapeView>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub guide: Option<&'a GuideView>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sizes: Option<&'a SizesView>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sketch: Option<&'a SketchView>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub perf: Option<&'a PerfView>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub system: Option<&'a SystemView>,
}

/// State of the undo and redo buttons, and which document is shown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct HistoryView {
    pub can_undo: bool,
    pub can_redo: bool,
    pub undo_label: Option<EditLabel>,
    pub redo_label: Option<EditLabel>,
    /// Identity of the step of the history the document is at (review M5-2, N2): a new one
    /// at every step that changes the document (a drag is one step), never given twice;
    /// undo and redo bring back the one of the step they land on. 0 before any step.
    #[serde(default)]
    pub step: u32,
    /// `step` of the `loadDocument` the document shown comes from (a file opened, an
    /// example, "Nuovo", the garment of a sketch: `drawGarment`), 0 if none: the edits after it keep it, undoing the load brings
    /// back the one before. The page binds a file to it: "Salva" writes the file only while
    /// `loaded` is the one it bound.
    #[serde(default)]
    pub loaded: u32,
}

impl HistoryView {
    pub fn of(history: &History) -> Self {
        Self {
            can_undo: history.can_undo(),
            can_redo: history.can_redo(),
            undo_label: history.undo_label(),
            redo_label: history.redo_label(),
            step: history.step(),
            loaded: history.loaded(),
        }
    }
}

/// The avatar: measurements with their accepted ranges, in [`Measurement`] index order, and
/// the size table.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct AvatarView {
    pub measurements: Vec<MeasurementView>,
    /// Sizes of the size table, ascending (`applySize` takes one of these).
    pub sizes: Vec<u32>,
    /// The size whose measurements the avatar has exactly, or `null` once any measurement
    /// differs from it.
    pub size: Option<u32>,
    /// The tailoring form of the document, in `[0, 1]` (D42): 1 the body as a dress form
    /// (the switch "Manichino" on), 0 the skin (off). `setForm` changes it.
    pub form: f32,
    /// The ease of the garment, mm (`Document.fit`, `setEase` changes it): how far the
    /// working surface stands off the form. 0 for none.
    pub ease_mm: f32,
    /// The largest ease `setEase` takes, mm: the end of the slider (review M3-d-1, m7).
    pub ease_max_mm: f32,
    /// What the ease adds to the girths of the working surface at the bust, the waist and the
    /// hips, mm, in that order: the girth with the ease minus the girth of the form. All 0 at
    /// no ease.
    pub ease_gain_mm: [f32; 3],
    /// Which of those three the pieces reach on the trunk, in the same order: of the others the
    /// gain says nothing. All `true` while there is no piece.
    pub ease_reaches: [bool; 3],
    /// The ease is held at the waist, because the garment hangs from it (D191): less there than
    /// `ease_mm`, or it would slide down.
    pub waist_held: bool,
    /// The same at the bust, for a garment without straps (D193) or over one shoulder: there is
    /// none there. With garments apart both can be: a skirt under a top without straps (D200).
    pub bust_held: bool,
    /// The fabric of the garment (`Document.fabric`, D72; `setFabric` changes it). Tela
    /// for a document without one.
    pub fabric: FabricPreset,
}

impl AvatarView {
    /// The requested measurements, as if the body had them all, with the default form; no
    /// size table.
    pub fn of(measurements: &Measurements) -> Self {
        let mut view = Self {
            measurements: Vec::with_capacity(Measurement::COUNT),
            sizes: Vec::new(),
            size: None,
            form: DEFAULT_FORM,
            ease_mm: 0.0,
            ease_max_mm: EASE_MAX_MM,
            ease_gain_mm: [0.0; 3],
            ease_reaches: [true; 3],
            waist_held: false,
            bust_held: false,
            fabric: FabricPreset::Tela,
        };
        view.refresh(measurements);
        view
    }

    /// Updates the requested values in place, taking each as measured and reached until
    /// [`AvatarView::set_measured`]; does not allocate once it holds every measurement.
    pub fn refresh(&mut self, measurements: &Measurements) {
        if self.measurements.len() != Measurement::COUNT {
            self.measurements.clear();
            self.measurements
                .extend(Measurement::ALL.iter().map(|&key| {
                    let spec = key.spec();
                    MeasurementView {
                        key,
                        value_mm: spec.initial_mm,
                        min_mm: spec.min_mm,
                        max_mm: spec.max_mm,
                        actual_mm: spec.initial_mm,
                        reached: true,
                    }
                }));
        }
        for (view, (_, value_mm)) in self.measurements.iter_mut().zip(measurements.iter()) {
            view.value_mm = value_mm;
            view.actual_mm = value_mm;
            view.reached = true;
        }
    }

    /// Sets what the fitted body measures: `measured(key)` gives the measured value and
    /// whether it is close enough to the requested one. A value that is not finite (JSON has
    /// no NaN) is sent as the requested one, not reached.
    pub fn set_measured(&mut self, mut measured: impl FnMut(Measurement) -> (f64, bool)) {
        for view in &mut self.measurements {
            let (actual_mm, reached) = measured(view.key);
            if actual_mm.is_finite() {
                view.actual_mm = actual_mm;
                view.reached = reached;
            } else {
                view.actual_mm = view.value_mm;
                view.reached = false;
            }
        }
    }
}

/// One measurement as the UI shows it, in millimetres.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct MeasurementView {
    pub key: Measurement,
    /// Requested value (source data).
    pub value_mm: f64,
    pub min_mm: f64,
    pub max_mm: f64,
    /// Value measured on the fitted body.
    pub actual_mm: f64,
    /// `true` if the fitted body is close enough to the requested value; otherwise the UI
    /// shows `actual_mm` next to it.
    pub reached: bool,
}

/// The lines of the document, in id order, and the mirror.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct LinesView {
    pub curves: Vec<CurveView>,
    /// The switch "Specchio" (D48): [`Document::symmetry`](crate::Document::symmetry).
    pub symmetry: bool,
    /// The mirror is off and cannot be turned on: something of the garment is on the right half of the
    /// body, and `setSymmetry` would be refused as `rightSide`. Absent otherwise; as it was before the
    /// gesture while one is open.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(optional, as = "Option<bool>")]
    pub right_half: bool,
}

impl LinesView {
    /// The curves of `lines`, with the lengths and states of `curves` (a curve `curves` does
    /// not have yet is stale, with length 0), without problems nor hems.
    pub fn of(lines: &Lines, curves: &CurveScene) -> Self {
        let mut view = Self::default();
        view.refresh(lines, curves, |_| None, |_| HemView::NONE, |_| None);
        view
    }

    /// Rewrites the view in place and returns `true` if it changed; allocates only when the
    /// number of curves exceeds every earlier one. `problem` says why a curve does not cut,
    /// if it does not (the piece scene knows); `hem` how the garment goes on below it
    /// ([`HemView::of`]); `inner_cut` how far it cuts into a piece
    /// ([`CurveView::inner_cut_mm`]).
    pub fn refresh(
        &mut self,
        lines: &Lines,
        curves: &CurveScene,
        problem: impl Fn(CurveId) -> Option<CurveProblem>,
        hem: impl Fn(CurveId) -> HemView,
        inner_cut: impl Fn(CurveId) -> Option<f64>,
    ) -> bool {
        let mut changed = self.curves.len() != lines.curve_count();
        self.curves.truncate(lines.curve_count());
        for (i, c) in lines.curves().enumerate() {
            let derived = curves.get(c.id);
            let hem = hem(c.id);
            let view = CurveView {
                id: c.id,
                kind: c.kind,
                node_count: u32::try_from(c.distinct_nodes()).unwrap_or(u32::MAX),
                closed: c.is_closed(),
                // JSON has no NaN.
                length_mm: derived
                    .map(DerivedCurve::length_mm)
                    .filter(|l| l.is_finite())
                    .unwrap_or(0.0),
                stale: derived.is_none_or(DerivedCurve::stale),
                problem: problem(c.id),
                drop_mm: hem.drop_mm,
                fan_deg: hem.fan_deg,
                inner_cut_mm: inner_cut(c.id).filter(|mm| mm.is_finite()),
            };
            match self.curves.get_mut(i) {
                Some(slot) if *slot == view => {}
                Some(slot) => {
                    *slot = view;
                    changed = true;
                }
                None => self.curves.push(view),
            }
        }
        changed
    }
}

/// How the garment goes on below a line, as the pattern makes it (D98, review M4-c M1): what
/// [`CurveView::drop_mm`] and [`CurveView::fan_deg`] say.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HemView {
    pub drop_mm: f64,
    pub fan_deg: Option<f64>,
}

impl HemView {
    /// The line is not a hem, or asks for nothing.
    pub const NONE: Self = Self {
        drop_mm: 0.0,
        fan_deg: None,
    };

    /// The drop and the fan of `curve` in `edges` where the pattern applies them: the drop
    /// if the line is a hem of some piece on the table (`hems`, [`PieceScene::hems_of`]),
    /// the fan if it is the hem of some piece without "Arriccia" along it. A setting left on
    /// a line that is no hem any more (a piece added below it, the piece above removed: D39
    /// keeps it) says nothing.
    ///
    /// [`PieceScene::hems_of`]: crate::scene::PieceScene::hems_of
    pub fn of(curve: CurveId, edges: &Edges, mut hems: impl Iterator<Item = PieceId>) -> Self {
        let Some(first) = hems.next() else {
            return Self::NONE;
        };
        let open = |piece| !edges.gathered(EdgeKey { piece, curve });
        let fan = open(first) || hems.any(open);
        Self {
            drop_mm: edges.drop(curve),
            fan_deg: edges.fan(curve).filter(|_| fan),
        }
    }
}

/// One curve as the UI lists it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct CurveView {
    pub id: CurveId,
    pub kind: CurveKind,
    /// Distinct nodes: the closing repetition of a closed curve counts once.
    pub node_count: u32,
    pub closed: bool,
    /// Length on the body.
    pub length_mm: f64,
    /// `true` while the exact path still has to be recomputed after a change of the body
    /// (D27): the curve is drawn on its previous path and `length_mm` may be off.
    pub stale: bool,
    /// Why the curve does not cut the body, if it does not (D31): it stays drawn, with a
    /// warning, and the rest of the garment keeps working.
    pub problem: Option<CurveProblem>,
    /// How much longer than the line the garment hangs below it, mm (the hem drop of the
    /// document, `setCurveDrop`); 0 without one, and while the line is no hem of a piece on
    /// the table, where the pattern does not lengthen it. The body shows a fringe under the
    /// line (D98); the UI says how much in words.
    pub drop_mm: f64,
    /// The fan of the hem along the line, degrees (`setHemFan`); `null` for a closed hem,
    /// and while the line is no hem of a piece on the table without "Arriccia". The UI says
    /// the hem opens "a ruota" (D98).
    pub fan_deg: Option<f64>,
    /// How far the line goes on into a piece on the table past the last line it meets, mm,
    /// when it ends there and cuts the piece (D31: 10 mm or more): on the pattern that cut is
    /// a dart of the piece (D34). The body marks the free end; the UI says it in words.
    /// `null` for a line that ends on another line or on the edge of a piece, or whose stretch
    /// past the last line is shorter and cuts nothing.
    pub inner_cut_mm: Option<f64>,
}

/// Why a curve does not cut (D31). A key: the UI turns it into text (D8).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum CurveProblem {
    /// The curve touches, crosses or folds back on itself.
    SelfContact,
    /// A stretch of the curve runs over a stretch of another curve.
    Overlap,
    /// The cut could not insert the curve into the body (a constraint the triangulation
    /// refused).
    Unsplittable,
}

/// The pieces of the document, in id order (D32).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PiecesView {
    pub pieces: Vec<PieceView>,
}

impl PiecesView {
    /// Rewrites the view in place from `pieces` (and the copies of `mirrored`, with the
    /// mirror on or off: [`PieceCut::of`]; the labels in `lang`) and returns `true` if it changed. `derived`
    /// gives the status and the area of each piece, in id order; without a piece scene every
    /// piece is [`PieceStatus::Waiting`] with area 0.
    ///
    /// Allocates only when the number of pieces exceeds every earlier one or a name grows
    /// beyond its earlier capacity.
    pub fn refresh(
        &mut self,
        pieces: &Pieces,
        mirrored: &Mirrored,
        mirror: bool,
        lang: mou_io::lang::Lang,
        mut derived: impl FnMut(PieceId) -> (PieceStatus, f64),
    ) -> bool {
        let mut changed = self.pieces.len() != pieces.len();
        self.pieces.truncate(pieces.len());
        for (i, p) in pieces.iter().enumerate() {
            let (status, area_mm2) = derived(p.id);
            // JSON has no NaN.
            let area_mm2 = if area_mm2.is_finite() { area_mm2 } else { 0.0 };
            let color = p.id.color();
            let copies = mirrored.copies(p.id);
            let cut = PieceCut::of(copies, mirror);
            let label = mou_io::lang::shown_name(p.name.trim(), lang)
                .filter(|&label| label != p.name)
                .unwrap_or_default();
            match self.pieces.get_mut(i) {
                Some(slot) => {
                    if slot.id != p.id
                        || slot.name != p.name
                        || slot.label != label
                        || slot.copies != copies
                        || slot.cut != cut
                        || slot.color != color
                        || slot.status != status
                        || slot.area_mm2.to_bits() != area_mm2.to_bits()
                    {
                        slot.id = p.id;
                        p.name.clone_into(&mut slot.name);
                        label.clone_into(&mut slot.label);
                        slot.copies = copies;
                        slot.cut = cut;
                        slot.color = color;
                        slot.status = status;
                        slot.area_mm2 = area_mm2;
                        changed = true;
                    }
                }
                None => self.pieces.push(PieceView {
                    id: p.id,
                    name: p.name.to_owned(),
                    label: label.to_owned(),
                    copies,
                    cut,
                    color,
                    status,
                    area_mm2,
                }),
            }
        }
        changed
    }
}

/// One piece as the UI lists it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PieceView {
    pub id: PieceId,
    /// May be empty: the UI then shows a default name.
    pub name: String,
    /// What to show instead of `name`, when the product wrote that name and it is in the other
    /// language ([`Command::SetLanguage`](crate::Command::SetLanguage)); absent otherwise. The
    /// document keeps `name`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    #[ts(optional, as = "Option<String>")]
    pub label: String,
    /// Cut once or as a mirrored pair (the switch "Taglia 2, uno in specchio").
    pub copies: Copies,
    /// How the piece is cut, as the print says it (D49): once, as a mirrored pair, or once
    /// on the fold of the fabric. `fold` only with the mirror on, for a piece with a centre
    /// edge on the fold (its `copies` is then `one`).
    pub cut: PieceCut,
    /// `0xRRGGBB` sRGB, from a fixed palette indexed by the id; the same on the body and on
    /// the table.
    pub color: u32,
    pub status: PieceStatus,
    /// Area of the region on the body; 0 while the piece is not [`PieceStatus::Ok`].
    pub area_mm2: f64,
}

/// How a piece is cut (D38, D49). A key: the UI turns it into words ("Tagliare 1",
/// "Tagliare 2: uno in specchio", "Tagliare 1 sulla piega").
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum PieceCut {
    /// Once.
    #[default]
    One,
    /// Twice, the second mirrored.
    Pair,
    /// Once, on the fold of the fabric: the piece on the table is half of it.
    Fold,
}

impl PieceCut {
    /// The cut of a piece with `copies`, the mirror on or off: with the mirror on a piece is
    /// cut once only when one of its centre edges is on the fold (D49).
    pub const fn of(copies: Copies, mirror: bool) -> Self {
        match (copies, mirror) {
            (Copies::MirroredPair, _) => Self::Pair,
            (Copies::One, true) => Self::Fold,
            (Copies::One, false) => Self::One,
        }
    }
}

/// Whether a piece is active, and if not why (D32). A piece never loses its data: a
/// suspended one comes back by itself when the cause goes away.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum PieceStatus {
    /// Active: a region of the body that is a disc.
    Ok,
    /// The cut is not computed yet (curves still stale, or just loaded).
    #[default]
    Waiting,
    /// Piece `of`, with a smaller id, has its seed in the same region.
    Twin { of: PieceId },
    /// The region contains the head, the hands or the feet.
    NotWearable,
    /// The region wraps all around the body or has a hole: a line must open it.
    NotDisk,
}

/// The table of the pattern mode: the flattened pieces laid out side by side (D40).
///
/// Only numbers and keys travel in the JSON. The polylines are in the geometry buffer
/// (`MouApp.patternGeometry()`, `Engine::pattern_geometry()` in Rust): `f32` pairs `x, y`,
/// point `i` at indices `2i` and `2i + 1`, in mm, x to the right and y downwards. Each
/// `Span` is a run of points of that buffer.
///
/// The buffer and this view change together, in the same frame: the buffer read after an
/// update carrying `revision` is the one of that revision, and stays the same until a view
/// with another `revision` arrives. The UI copies it once per new `revision`, never per
/// frame.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PatternView {
    /// Revision of the geometry buffer: grows by one (wrapping) whenever its content changes.
    pub revision: u32,
    /// Width and height of the table, mm: every piece, cut line included, is inside
    /// `[0, w] × [0, h]`, the cut lines 15 mm apart (D38). While a margin or a hem is dragged
    /// on the table the pieces stay where they were at the `down` (nothing moves under the
    /// finger) and the table only grows; a piece that grows to the left or upwards may then
    /// stick out until the `up`, when the table is laid out again (M2-T25).
    pub table_mm: [f32; 2],
    /// The pieces on the table, by increasing id: those whose status is `ok`. Name and
    /// colour are in the `pieces` section.
    pub pieces: Vec<PatternPieceView>,
    /// The seams and darts of the pieces on the table (D36), by letter.
    pub seams: Vec<SeamView>,
    /// The preview of the print (D41): the sheets of the paper chosen with `previewPrint`,
    /// and where each piece goes on them. `null` while there is no preview.
    pub pages: Option<PagesView>,
    /// The fabric to buy for the pieces of `seams` as the table shows them (D113, M5-T08):
    /// `null` without pieces, or when their cut lines cannot be laid (not finite). See
    /// [`FabricView`].
    pub fabric: Option<FabricView>,
    /// The order to sew the garment in (M5-T08): darts, then the seams of each half, the
    /// gathered ones after the plain ones, then those that join the two halves, the hem
    /// last. One step per line sewn, with the letters of `seams`. Empty without seams and
    /// hem.
    pub sewing: Vec<SewingStepView>,
    /// The garment is closed all round and has no centre to open, and cannot be put on so
    /// (N3 of the review M5-2, D116): the table says a seam at the centre back is needed.
    /// A note: the print and the check of the sizes go on.
    #[serde(default)]
    pub closed_around: bool,
    /// The closures the user chose (M8-T09), by line, those of lines that are not sewn left
    /// out: a zip on a stretch of a seam, in place of the opening the core finds by itself
    /// (`opening` of `sewing`). Absent without any.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<ClosureView>>")]
    pub closures: Vec<ClosureView>,
    /// The edges of the pieces along the lines of `closures`, those with a `problem` left out:
    /// closure after closure, from the end each starts from. Absent without any.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<ClosureEdgeView>>")]
    pub closure_edges: Vec<ClosureEdgeView>,
    /// The two ends of every zip, on every piece that has them. The circle of a `stop` is in
    /// the `notches` of its piece already. Absent without any.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<ClosureMarkView>>")]
    pub closure_marks: Vec<ClosureMarkView>,
    /// The slits of the document (M8), as `closures`: `kind` is `slit`, `curve` the key of
    /// `setSlit`, `seamMm` the longest it can be, `labelCm` how long it is. With the note
    /// `short` it was asked longer than that. Nothing closes a slit: the garment is open there
    /// also when worn. Absent without any.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<ClosureView>>")]
    pub slits: Vec<ClosureView>,
    /// The edges along the lines of `slits`, as `closureEdges`; `closure` is an index in
    /// `slits`. Absent without any.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<ClosureEdgeView>>")]
    pub slit_edges: Vec<ClosureEdgeView>,
    /// The ends of `slits`, as `closureMarks`: the `slider` is where the sewing starts, dragged
    /// with the target `slit`. Absent without any.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<ClosureMarkView>>")]
    pub slit_marks: Vec<ClosureMarkView>,
    /// Whether the garment can be put on (M8-T05). A note: it stops neither the print nor the
    /// check of the sizes. Absent without pieces on the table.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub entry: Option<EntryView>,
    /// The lines the border at the waist runs along, by id: where a waistband is worth
    /// offering (M8-T18). Absent if there is no such border, or if the borders cannot be told
    /// (`entry` says nothing).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<CurveId>>")]
    pub waist: Vec<CurveId>,
    /// The waistbands the user asked for (M8-T14), by line, those of lines that are not on the
    /// table left out. Absent without any, and while a piece has no outline yet.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<BandView>>")]
    pub bands: Vec<BandView>,
    /// The edges of the pieces the bands are sewn to: band after band, round the garment. The
    /// letter of the band goes there. Absent without any.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<BandEdgeView>>")]
    pub band_edges: Vec<BandEdgeView>,
    /// The pieces to cut that are no region of the body, laid on the table after `pieces`: the
    /// rings of the flounce, the facings, the bags, the pieces of the fly, those of the collars,
    /// then the bands and the cuffs. They have no id: nothing of them can be selected or set. Absent without any.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<ExtraPieceView>>")]
    pub extras: Vec<ExtraPieceView>,
    /// The points of `extras` that meet a point of the garment, extra after extra, from left
    /// to right as worn. Absent without any.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<BandNotchView>>")]
    pub band_notches: Vec<BandNotchView>,
    /// The lines of the borders a facing can finish, by id: where it is worth offering (M8).
    /// Absent without any, and while `entry` says nothing.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<CurveId>>")]
    pub faceable: Vec<CurveId>,
    /// The facings the user asked for (M8), as `bands`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<FacingView>>")]
    pub facings: Vec<FacingView>,
    /// The edges of the pieces the facings are sewn to, as `band_edges`: `band` is the index in
    /// `facings`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<BandEdgeView>>")]
    pub facing_edges: Vec<BandEdgeView>,
    /// The lines of the necklines a shirt collar is worth offering on, by id (M10). Absent
    /// without any, and while `entry` says nothing.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<CurveId>>")]
    pub collarable: Vec<CurveId>,
    /// The collars the user asked for (M10), as `bands`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<CollarView>>")]
    pub collars: Vec<CollarView>,
    /// The edges of the pieces the collars are sewn to, as `band_edges`: `band` is the index in
    /// `collars`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<BandEdgeView>>")]
    pub collar_edges: Vec<BandEdgeView>,
    /// The lines of the ends of the sleeves, where a cuff is worth offering, by id (M10). Absent as
    /// `collarable`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<CurveId>>")]
    pub cuffable: Vec<CurveId>,
    /// The cuffs the user asked for (M10), as `bands`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<CuffView>>")]
    pub cuffs: Vec<CuffView>,
    /// The edges of the pieces the cuffs are sewn to, as `band_edges`: `band` is the index in
    /// `cuffs`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<BandEdgeView>>")]
    pub cuff_edges: Vec<BandEdgeView>,
    /// The elastics the user asked for (M11), by line, those of lines without a free edge left out.
    /// Absent without any, like the edges.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<ElasticView>>")]
    pub elastics: Vec<ElasticView>,
    /// The edges of the pieces they hold, as `band_edges`: `band` is the index in `elastics`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<BandEdgeView>>")]
    pub elastic_edges: Vec<BandEdgeView>,
    /// The pockets the user asked for (M8), by line, those of lines that take none left out.
    /// Absent without any.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<PocketView>>")]
    pub pockets: Vec<PocketView>,
    /// The edges the pockets are in, as `closureEdges`: `closure` is an index in `pockets`,
    /// `openMm` the stretch sewn to the bag. Absent without any.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<ClosureEdgeView>>")]
    pub pocket_edges: Vec<ClosureEdgeView>,
    /// The ends of the openings for the hand, as `closureMarks`. Absent without any.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<ClosureMarkView>>")]
    pub pocket_marks: Vec<ClosureMarkView>,
    /// The laps of the buttoned centres (M8), piece after piece. Absent without any.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<LapView>>")]
    pub laps: Vec<LapView>,
    /// The openings beside a buttoned centre (M8): those it makes needless, and a centre left
    /// open that its buttons cannot do without. Notes: the print goes on. Absent without any.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<SpareOpening>>")]
    pub spare_openings: Vec<SpareOpening>,
    /// The flies the user asked for (M8), over the zips of `closures`. Absent without any.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<FlyView>>")]
    pub flies: Vec<FlyView>,
    /// The flounce the user asked for (M8): one at most. Absent without any, and while its line is
    /// not on the table.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<FlounceView>>")]
    pub flounces: Vec<FlounceView>,
    /// The edges of the pieces it is sewn to, as `band_edges`: `band` is the index in `flounces`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<BandEdgeView>>")]
    pub flounce_edges: Vec<BandEdgeView>,
}

/// The flounce of the garment ([`PatternView::flounces`]). Derived: never in the file.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct FlounceView {
    /// The line it is on: the key of `setFlounce`. The flounce is that of the whole border the line
    /// is part of.
    pub curve: CurveId,
    /// From the seam to the outer edge, mm, as asked.
    pub depth_mm: f64,
    /// Outer edge over inner edge as it is cut: less than asked where the ring would be too tight
    /// to sew. 0 with a problem, as what follows.
    pub fullness: f64,
    /// The same as the document asks for it, also with a problem.
    pub asked_fullness: f64,
    /// Why there is no flounce: the pattern is as without it. `null` when it holds.
    pub problem: Option<FlounceProblem>,
    /// Its letter, as the `label` of `seams`: the last.
    pub label: u32,
    /// Length of the line it is sewn to, as sewn, mm.
    pub len_mm: f64,
    /// How many rings it is cut in.
    pub rings: u32,
    /// The garment has the line on both sides of the body: every ring is cut twice.
    pub pair: bool,
    /// Between the two sides of a seam, not on a border.
    pub in_seam: bool,
}

/// Why a line has no flounce. A key (D8).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum FlounceProblem {
    /// The border does not close, or only half of the garment is drawn.
    NotClosed,
    /// The line is a dart.
    Sewn,
    /// The seam opens: a zip, a slit, a pocket, the opening to put the garment on.
    Opening,
    /// The seam reaches the centre of the body and goes on across it.
    Centre,
    /// The border has a waistband.
    Band,
    /// The border has a facing.
    Facing,
    /// The neckline has a collar.
    Collar,
    /// The end of the sleeve has a cuff.
    Cuff,
    /// The border ends at a buttoned centre.
    Buttons,
    /// The border opens at two places, or on one side of the body only; or the line is sewn in two
    /// places.
    Openings,
    /// The line is shorter than 15 cm.
    Short,
    /// The line is longer than 10 m.
    Long,
    /// No ring of it can be cut.
    Shape,
}

/// The fly over a zip ([`PatternView::flies`]). Derived: never in the file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct FlyView {
    /// Index in `closures`: its zip.
    pub closure: u32,
    /// The front the topstitching is drawn on.
    pub piece: PieceId,
    /// The line of the topstitching, mm in the frame of the piece as its outline in the buffer.
    pub stitch: Span,
    /// Why there is no fly: the zip is plain, and the rest says nothing. `null` when it holds.
    pub problem: Option<FlyProblem>,
    /// The letter of its facing, as the `label` of `seams`: after those of the pockets.
    pub label: u32,
}

/// Why a zip has not the fly it was asked for: it stays a plain zip. A key (D8).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum FlyProblem {
    /// The centre does not start at the waist.
    NotWaist,
    /// The centre is not straight along the opening.
    Curved,
    /// The centre is too short for the facing.
    Short,
    /// The front gives no facing in one part, or a dart is in its way.
    Shape,
}

/// An opening of a garment that a buttoned centre opens too ([`PatternView::spare_openings`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SpareOpening {
    /// The centre, or the line of the zip: what `setEdgeCentre` and `setZip` name.
    pub curve: CurveId,
    pub place: ClosurePlace,
    pub kind: SpareKind,
}

/// What a [`SpareOpening`] is. A key (D8).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum SpareKind {
    /// The centre is left open and nothing closes it; the buttons are enough to put it on.
    Open,
    /// The centre is left open and nothing closes it; the buttons are not enough.
    OpenNeeded,
    /// A zip that is not needed.
    Zip,
    /// A zip that the waistband, which opens at the buttons, keeps shut at the top.
    ZipShut,
}

/// What [`Command::SetButtons`](crate::Command::SetButtons) closed in its own step, because the
/// buttons are enough to put the garment on: see `engine::buttons`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ButtonsNote {
    /// The centre with the buttons.
    pub curve: CurveId,
    /// The other centre was left open and is sewn.
    pub sewn: bool,
    /// Where the zip was that is taken away and sewn: the waistband kept it shut.
    pub zip: Option<ClosurePlace>,
}

/// The garment can be put on now, and with buttons down this centre it no more could: they are refused
/// before the tap (`engine::buttons`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ButtonsShut {
    /// The centre selected.
    pub curve: CurveId,
    /// The centre where a zip lets the wearer in: this one, in place of the buttons, or the other, and
    /// with a zip there first these buttons go in too. `null` if none is known.
    pub zip: Option<CurveId>,
}

/// What a tap would take off the pattern: it stays in the document, with its problem, and comes back
/// when what took its place goes. `true` for each kind, whatever its line.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[expect(clippy::struct_excessive_bools, reason = "a set, by name")]
pub struct Lost {
    /// A zip without a fly.
    pub zip: bool,
    /// A zip with its fly.
    pub fly: bool,
    pub slit: bool,
    pub pocket: bool,
    pub band: bool,
    pub facing: bool,
    pub flounce: bool,
    pub collar: bool,
    pub cuff: bool,
    pub elastic: bool,
    /// The buttons of a centre that the tap is not about, or that an elastic sews.
    pub buttons: bool,
    /// A centre left open, which is sewn.
    pub open: bool,
}

impl Lost {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// What each tap offered for the line selected would take away ([`InteractionView::losses`]);
/// absent for a tap that takes nothing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
pub struct TapLosses {
    /// Of a zip that is there, what goes with it when it is taken off.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub zip: Option<Lost>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub slit: Option<Lost>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub pocket: Option<Lost>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub buttons: Option<Lost>,
    /// The centre selected laid on the fold, sewn, left open ([`CentreKind`]): the other chips beside
    /// that of the buttons. The buttons it has go by the tap itself and are not told.
    ///
    /// [`CentreKind`]: crate::CentreKind
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub fold: Option<Lost>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub seam: Option<Lost>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub open: Option<Lost>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub band: Option<Lost>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub facing: Option<Lost>,
    /// The collar, with the buttons it adds, and with it the finish of the neckline it takes the place
    /// of.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub collar: Option<Lost>,
    /// The strip cut on the bias, with the finish of the neckline it takes the place of.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub bias: Option<Lost>,
    /// The zip down the front that a collar refused offers ([`CollarChip::zip_mm`]).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub front_zip: Option<Lost>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub cuff: Option<Lost>,
    /// The elastic, with what the tap itself takes off the waist; of one that is there, what goes with
    /// it when it is taken off.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub elastic: Option<Lost>,
    /// The zip that lets the wearer in ([`EntryView::remedy`]), whatever is selected.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub remedy: Option<Lost>,
}

/// The lap of a buttoned centre on a piece ([`PatternView::laps`]): the strip beyond the centre,
/// the mirror image of the piece, over which or under which the other side goes. Derived: never in
/// the file.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct LapView {
    pub piece: PieceId,
    /// Index in the `edges` of the piece: the centre.
    pub edge: u32,
    /// From the centre to the edge of the lap, mm.
    pub lap_mm: f64,
    /// The diameter of the buttons, mm.
    pub button_mm: f64,
    /// The strip, closed, mm in the frame of the piece as its outline in the buffer.
    pub strip: Span,
    /// The buttonholes, two points each.
    pub holes: Span,
    /// The middles of the buttons, one point each.
    pub buttons: Span,
    /// Why there is no lap or no buttons: the pattern is as with the centre open, or sewn for
    /// [`LapProblem::Crotch`]. `null` when they hold.
    pub problem: Option<LapProblem>,
    /// The letter of its facing, as the `label` of `seams`.
    pub label: u32,
}

/// Why a buttoned centre has no lap. A key (D8).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum LapProblem {
    /// Too short for two buttons.
    Short,
    /// The centre is not straight on the table.
    Bent,
    /// The piece gives no strip in one part, or a dart is in its way.
    Shape,
    /// A zip or a slit is on the same centre.
    Closure,
    /// The centre goes on open beyond the seam where the buttons end, without buttons or with
    /// others: the seam cannot take the two sides one over the other, and the garment opens there.
    Beyond,
    /// The centre goes under the crotch, as on trousers: it is curved there and stays sewn. It
    /// would take a fly, which there is not.
    Crotch,
}

/// A pocket of the document on the table ([`PatternView::pockets`]): its bag is inside, it is not
/// seen on the body. Derived: never in the file.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PocketView {
    /// The line it is on: the key of `setPocket`.
    pub curve: CurveId,
    /// Why there is no pocket: the pattern is as without it, and the fields below say nothing.
    /// `null` when it holds.
    pub problem: Option<PocketProblem>,
    /// Its letter, as the `label` of `seams`: after those of the bands and of the facings.
    pub label: u32,
    pub sides: PocketSides,
    /// The opening for the hand, mm.
    pub open_mm: f64,
}

/// Why a side seam has no pocket. A key (D8).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum PocketProblem {
    /// The seam ends too soon: the bag would come out of the hem.
    Short,
    /// The seam, which the garment has once, has a zip.
    Zip,
    /// The seam, which the garment has once, has a slit.
    Slit,
    /// The seam is gathered there.
    Gathered,
    /// No room between the facing of the waist and the point where the side goes on into another
    /// line: without the facing there would be.
    Facing,
    /// The seam is too curved there, or another one meets it.
    Shape,
    /// As [`ClosureProblem::Unsewn`].
    Unsewn,
}

/// On which sides of the garment a pocket is. A key (D8).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum PocketSides {
    Both,
    /// On the right only: the left has a zip or a slit.
    Right,
    /// The garment has the seam once.
    One,
}

/// The chip "Tasca" of the seam selected ([`Command::SetPocket`](crate::Command::SetPocket)).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PocketChip {
    /// The line: what `setPocket` names.
    pub curve: CurveId,
    /// The seam has a pocket.
    pub on: bool,
    /// Why it takes none; with `on`, why the one it has is not on the pattern.
    pub problem: Option<PocketProblem>,
}

/// The chip "Volant" of the border or the seam selected
/// ([`Command::SetFlounce`](crate::Command::SetFlounce)), while the garment has no flounce on the
/// pattern: what a tap would do.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct FlounceChip {
    /// The line, or the centre: what `setFlounce` names.
    pub curve: CurveId,
    /// Why it would take none.
    pub problem: Option<FlounceProblem>,
}

/// A facing of the document on the table ([`PatternView::facings`]): sewn to the border and
/// turned inside, it is not seen on the body. Derived: never in the file.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct FacingView {
    /// The line it is on: the key of `setFacing`. The facing is that of the whole border the
    /// line is part of.
    pub curve: CurveId,
    /// Its width, mm: what was asked, or less where the garment has no more room.
    pub width_mm: f64,
    /// Why there is no facing: the pattern is as without it, and `label`, `ring_mm` and
    /// `turned` say nothing. `null` when it holds.
    pub problem: Option<FacingProblem>,
    /// Its letter, as the `label` of `seams`: after those of the bands.
    pub label: u32,
    /// The border it finishes; `null` while `entry` says nothing.
    pub at: Option<EntryPlace>,
    /// Length of the border as sewn, mm.
    pub ring_mm: f64,
    /// It ends at an opening: the ends are turned back beside it.
    pub turned: bool,
}

/// Why a line has no facing. A key (D8).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum FacingProblem {
    /// The border does not close.
    NotClosed,
    /// The line is sewn on both sides: an armhole with a sleeve, a waist with a bodice.
    Sewn,
    /// The border has the facing of another line already.
    Taken,
    /// The border has a waistband.
    Band,
    /// A slit starts from the border.
    Slit,
    /// The border is gathered.
    Gathered,
    /// The garment has no room for one: a strip on the bias finishes it.
    Narrow,
    /// Its shape would not hold.
    Shape,
    /// The neckline has a collar.
    Collar,
}

/// A shirt collar of the document on the table ([`PatternView::collars`]): a stand sewn to the
/// neckline and the collar sewn to the stand. Derived: never in the file.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct CollarView {
    /// The line it is on: the key of `setCollar`. The collar is that of the whole neckline the
    /// line is part of.
    pub curve: CurveId,
    /// Why there is no collar: the pattern is as without it, and the fields below are 0. `null`
    /// when it holds.
    pub problem: Option<CollarProblem>,
    /// Its letters, as the `label` of `seams`: the neckline with the stand, the stand with the
    /// collar.
    pub labels: [u32; 2],
    /// Length of the neckline as sewn, mm, and what the stand has beyond the centre at each end, to
    /// be buttoned: 0 where it ends flush with the front.
    pub sewn_mm: f64,
    pub lap_mm: f64,
}

/// Why a neckline has no shirt collar. A key (D8).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum CollarProblem {
    /// The line is not, or no longer, the neckline of a whole garment: it is sewn, it does not
    /// close, or the mirror is off.
    NotNeckline,
    /// The neckline has the collar of another line already.
    Taken,
    /// The garment opens at the neckline, but not at the centre front.
    NotFront,
    /// The front is closed: the buttons put with the collar were taken away.
    Closed,
    /// The front is closed and cannot take buttons.
    Buttons,
    /// The front is closed, and with buttons in place of the opening it has now nobody could get into
    /// the garment: they stop above the crotch. See [`CollarChip::zip_mm`].
    ShutOut,
    /// The neckline is too far from the neck.
    Wide,
    /// The neckline is tighter than the neck.
    Tight,
    /// The neckline is shorter than 28 cm.
    Short,
    /// The neckline has the flounce.
    Flounce,
    /// Its shape would not hold.
    Shape,
}

/// What a tap on the collar of the neckline selected would do
/// ([`Command::SetCollar`](crate::Command::SetCollar)), while it has none on the pattern.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct CollarChip {
    /// The line: what `setCollar` names.
    pub curve: CurveId,
    /// The front is closed: the tap puts buttons down it too.
    pub adds_buttons: bool,
    /// Why it would take none: the tap does nothing.
    pub problem: Option<CollarProblem>,
    /// With the problem `shutOut`, the zip down the front that lets the wearer in and the collar
    /// open, mm: what [`Command::SetFrontZip`](crate::Command::SetFrontZip) puts. `null` if none does.
    pub zip_mm: Option<f64>,
}

/// The cuff of the end of the sleeve selected, there or not yet
/// ([`Command::SetCuff`](crate::Command::SetCuff)).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct CuffChip {
    /// The line: what `setCuff` names.
    pub curve: CurveId,
    /// The highest cuff there is room for up the sleeve, mm, by steps of 5: `setCuff` goes no higher.
    /// `null` if there is none for the lowest one, of 30 mm: the tap does nothing.
    pub most_mm: Option<f64>,
    /// While there is none: why the end of the sleeve would not hold one, and the tap does nothing.
    /// Absent where it puts one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub problem: Option<CuffProblem>,
}

/// The elastic of the waist, or of the end of the sleeves or the legs, selected, there or not yet
/// ([`Command::SetElastic`](crate::Command::SetElastic)). What the tap takes away is in
/// [`TapLosses::elastic`].
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ElasticChip {
    /// The line: what `setElastic` names. That of the elastic, if the border has one on another line.
    pub curve: CurveId,
    pub at: ElasticAt,
    /// The narrowest and the widest there, mm.
    pub min_mm: f64,
    pub most_mm: f64,
    /// Why there can be none, found out by the tap just taken back; `null` otherwise.
    pub problem: Option<ElasticProblem>,
}

/// A cuff of the document on the table ([`PatternView::cuffs`]): a straight band, folded, sewn
/// beyond the end of a sleeve. Derived: never in the file.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct CuffView {
    /// The line it is on: the key of `setCuff`. The cuff is that of the whole end of the sleeve the
    /// line is part of.
    pub curve: CurveId,
    /// Height of the finished cuff, folded, mm: how much longer it makes the sleeve.
    pub height_mm: f64,
    /// Length of the end of the sleeve as sewn, mm. 0 with a problem, as what follows.
    pub len_mm: f64,
    /// How much of the seam of the sleeve stays open above the cuff, mm, which is then buttoned;
    /// `null` where the hand passes.
    pub opens_mm: Option<f64>,
    /// The `label` of that seam in `seams`; `null` with `opens_mm`.
    pub opens_seam: Option<u32>,
    /// The garment has the sleeve on both sides: the cuff is cut twice.
    pub pair: bool,
    /// Why there is no cuff: the pattern is as without it. `null` when it holds.
    pub problem: Option<CuffProblem>,
    /// Its letter, as the `label` of `seams`.
    pub label: u32,
}

/// Why the end of a sleeve has no cuff. A key (D8).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum CuffProblem {
    /// The line is not, or no longer, the end of a sleeve: it is sewn, or it does not close.
    NotSleeve,
    /// The end of the sleeve has the cuff of another line already.
    Taken,
    /// A slit starts from it.
    Slit,
    /// It has the flounce.
    Flounce,
    /// The hand does not pass, and the seam of the sleeve is too short to be left open.
    NoSeam,
    /// It is shorter than 15 cm.
    Length,
}

/// A waistband of the document on the table ([`PatternView::bands`]). Derived: never in the
/// file.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct BandView {
    /// The line it is on: the key of `setBand`. The band is that of the whole border the line
    /// is part of.
    pub curve: CurveId,
    /// Height of the finished band, folded, mm.
    pub height_mm: f64,
    /// Why there is no band: the pattern is as without it, and the fields below are 0. `null`
    /// when it holds.
    pub problem: Option<BandProblem>,
    /// Its letter, as the `label` of `seams`: the first after theirs.
    pub label: u32,
    /// Length of the border as sewn, mm, and what the band has beyond it to be buttoned (0
    /// without an opening).
    pub ring_mm: f64,
    pub overlap_mm: f64,
    /// The border is too curved for a straight band: one drawn on the body as a piece fits
    /// better. An advice: the print goes on.
    pub better_shaped: bool,
}

/// Why a line has no waistband. A key (D8).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum BandProblem {
    /// The border does not close.
    NotClosed,
    /// It closes, but not round the body: an armhole, the hem of a leg, half a garment.
    NotAround,
    /// The line is sewn on both sides: a waist with a bodice.
    Sewn,
    /// The border has the band of another line already.
    Taken,
    /// The border is too short or too long.
    Length,
    /// A slit starts from the border: the band would be sewn across it.
    Slit,
}

/// An elastic of the document on the table (M11): the border opens to let the wearer in, and the
/// elastic holds it as long as it was traced. Everything but the line and the width is derived, size by
/// size. The fields after `problem` are 0 with one.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ElasticView {
    /// The line it is on; the elastic is that of the whole border the line is part of.
    pub curve: CurveId,
    /// Width of the elastic, mm: what was asked, within what that border takes.
    pub width_mm: f64,
    pub at: ElasticAt,
    /// Why there is none: the pattern is as without it. `null` when it holds.
    pub problem: Option<ElasticProblem>,
    /// Length of the border as opened, mm, and held by the elastic on the body: as it was traced, or as
    /// the arm or the leg there if these are slimmer.
    pub ring_mm: f64,
    pub worn_mm: f64,
    /// The elastic to cut, mm, its lap included, and how long it has to stretch for the wearer to get in.
    pub cut_mm: f64,
    pub stretch_mm: f64,
    /// How many times longer the border is than the elastic holds it.
    pub ratio: f64,
    /// The same on the other sleeve or the other leg: two to cut.
    pub pair: bool,
    /// Darts end at the border: they do the work of the elastic.
    pub darts: bool,
    /// The letter of the casing, at a waist; 0 in a hem.
    pub label: u32,
}

/// Why a line has no elastic. A key (D8).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum ElasticProblem {
    /// Neither the waist of a garment that hangs from it, nor the end of a sleeve or of a leg.
    NotHere,
    /// The border has the elastic of another line already.
    Taken,
    /// A zip, a slit or an open centre reaches the border.
    Opening,
    /// A piece does not open that much, or something else asked of it would not hold.
    NoRoom,
    /// The border is too short or too long.
    Length,
}

/// An edge of a piece a band is sewn to ([`PatternView::band_edges`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct BandEdgeView {
    /// Index in `bands` (in `facings` for `facing_edges`, and so on).
    pub band: u32,
    pub piece: PieceId,
    /// Index in the `edges` of the piece.
    pub edge: u32,
}

/// What a piece without a region of the body is. A key (D8).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum ExtraKind {
    /// A straight waistband, or a part of one too long for a sheet.
    Waistband,
    /// A facing: a part for every piece of the garment along the border.
    Facing,
    /// The bag of a pocket, cut in a pair.
    Pocket,
    /// The facing of a buttoned centre (M8), with that of the neckline if there is one, cut in a
    /// pair: `band` is the index in `laps`.
    FrontFacing,
    /// The facing of a fly (M8), cut once: `band` is the index in `flies`.
    FlyFacing,
    /// The shield of a fly (M8), cut once and folded: `band` as of `flyFacing`.
    FlyShield,
    /// A ring of a flounce (M8): `band` is the index in `flounces`, `lenMm` the length of its inner
    /// edge, `heightMm` its depth. These come before every other extra.
    Flounce,
    /// The stand of a shirt collar (M10), half of it on the fold, cut twice: `band` is the index in
    /// `collars`, `label` the letter of the neckline.
    CollarStand,
    /// The collar on that stand, cut as it: `label` is the letter between the two.
    Collar,
    /// The casing of an elastic at a waist (M11): `band` is the index in `elastics`.
    Casing,
    /// A cuff (M10): `band` is the index in `cuffs`.
    Cuff,
}

/// A piece to cut that is no region of the body ([`PatternView::extras`]). Its frame and its
/// spans are as those of [`PatternPieceView`]. A band stands, as its grain does: its left end
/// as worn is at the bottom, the edge sewn to the garment on the right.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ExtraPieceView {
    pub kind: ExtraKind,
    /// Index in `bands` (`facings` for a facing, `pockets` for a pocket: see [`ExtraKind`]), and which of its parts this is, from 0, of how many.
    pub band: u32,
    pub part: u32,
    pub parts: u32,
    /// What is written on it, as on the print, in the language of the app: "Waistband,
    /// cut 1 + interfacing".
    pub name: String,
    /// Its letter, on the edge sewn to the garment.
    pub label: u32,
    /// Where its frame is on the table, mm.
    pub at_mm: [f32; 2],
    /// Length between the seam lines of its ends, mm, the overlap included.
    pub len_mm: f64,
    /// Height of the finished band, mm: half of the piece.
    pub height_mm: f64,
    /// The seam line, closed.
    pub outline: Span,
    pub cut_line: Span,
    /// Two points: the line a band is folded along, the edge of a facing on the fold of the
    /// fabric; empty for a facing with none.
    pub fold: Span,
    pub grain: Span,
    /// The notches, two points each.
    pub notches: Span,
    /// The middle of the edge sewn to the garment, on the seam line, mm in its frame: the
    /// letter goes beside it, on the left.
    pub letter_mm: [f32; 2],
}

/// A point of a band that meets a point of the garment ([`PatternView::band_notches`]).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct BandNotchView {
    /// Index in `extras`.
    pub extra: u32,
    /// Distance from the left end of the seam line, mm.
    pub along_mm: f64,
    /// On the seam line, mm in the frame of the extra.
    pub at_mm: [f32; 2],
    /// It is an end of the seam line: no notch is drawn there.
    pub corner: bool,
    pub mark: BandMarkView,
    /// The points of the garment that go there, on the edge to the left and on that to the
    /// right.
    pub origins: [BandOriginView; 2],
}

/// What a point of a band meets on the garment. A key (D8).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum BandMarkView {
    /// Where the garment opens.
    Opening,
    CentreFront,
    CentreBack,
    /// A seam of `seams`.
    Seam {
        label: u32,
    },
    /// A joint of the band: the garment has a notch of its own for it.
    Joint,
}

/// A point of the border of the garment ([`BandNotchView::origins`]).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct BandOriginView {
    pub piece: PieceId,
    pub edge: u32,
    /// On the mirrored half of the body.
    pub mirrored: bool,
    /// Distance from the first point of the edge along it, mm.
    pub along_mm: f64,
}

/// Whether the garment can be put on, from which way, and which seam to open if it cannot
/// ([`PatternView::entry`], `scene::entry`). Keys and lengths: the UI turns them into words.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct EntryView {
    pub verdict: EntryVerdict,
    /// Why nothing is said, with the verdict `unknown`.
    pub silence: Option<EntrySilence>,
    /// `null` with the verdict `unknown`.
    pub way: Option<EntryWay>,
    /// Where it opens, with the way `undone`.
    pub side: Option<OpenSide>,
    /// The tightest place of that way; `null` if nothing has to pass anywhere.
    pub at: Option<EntryPlace>,
    /// What goes through there and the girth of the garment, mm; 0 without a place.
    pub need_mm: f64,
    pub have_mm: f64,
    /// What goes through there is the shoulders with the arms: `need_mm` is theirs.
    pub shoulders: bool,
    /// The garment has an opening, and that girth is with it undone.
    pub opened: bool,
    /// The edges of the border it is, in order round it, to light it up; empty for a section
    /// inside the garment.
    pub ring: Vec<EntryEdgeView>,
    /// The height of a section of the trunk or of a leg on the body, mm.
    pub section_y: Option<f64>,
    /// A border goes over the head and one shoulder: there is no measure of that.
    pub one_shoulder: bool,
    /// With the verdict `no`, the seam to open; `null` if no opening is enough. With `unknown` and the
    /// silence `unsure`, the one with which the wearer surely gets in.
    pub remedy: Option<EntryRemedyView>,
    /// A second seam to open together with it, where one is not enough: one `setZip` on a line
    /// of either puts both.
    pub also: Option<EntryRemedyView>,
    /// With the verdict `no` and no remedy: all there is to widen, the most first, for
    /// `widenZips` more zips to be enough.
    pub widen: Vec<EntryWiden>,
    /// 0 to 2.
    pub widen_zips: u8,
}

/// An edge of a piece on the border of [`EntryView::ring`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct EntryEdgeView {
    pub piece: PieceId,
    /// Index in `edges` of the piece.
    pub edge: u32,
    /// On the mirrored half of the body.
    pub mirrored: bool,
}

/// How the garment is put on. A key (D8).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum EntryWay {
    Feet,
    Head,
    /// Open from the border at the top to the one at the bottom, as a jacket.
    Undone,
}

/// The seam to open so that the body passes ([`EntryView::remedy`]).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct EntryRemedyView {
    pub side: OpenSide,
    /// How much of it at least, mm.
    pub mm: f64,
    /// The letter of the seam it starts along, as in `seams`.
    pub label: u32,
    /// The closures to ask for with `setClosure`, from the border on.
    pub parts: Vec<EntryRemedyPart>,
}

/// A closure of the document on the table ([`PatternView::closures`]). Lengths in mm along the
/// seam as printed. Derived: never in the file.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ClosureView {
    /// The line, or the centre, it is on: the key of `setClosure`.
    pub curve: CurveId,
    pub from: ClosureFrom,
    pub kind: ClosureKind,
    /// The length the document asks; `null` is the whole line.
    pub asked_mm: Option<f64>,
    /// Why there is no zip: the pattern is as without it. `null` when it holds.
    pub problem: Option<ClosureProblem>,
    /// The zip is there, but not as it was asked: a note, the print goes on.
    pub note: Option<ClosureNote>,
    pub place: ClosurePlace,
    /// With other zips at the same place, whether it is over them or under them on the body;
    /// `null` for one that `place` tells already, and for a slit.
    pub level: Option<ClosureLevel>,
    /// Length of the seam it can run along: the end of the travel of its slider.
    pub seam_mm: f64,
    /// Where the opening starts and ends, from the end of the line it starts from.
    pub span_mm: [f64; 2],
    /// Whether each end of the opening is open: on a free border, or where another closure
    /// goes on. The others are stops, where the sewing starts.
    pub reaches: [bool; 2],
    /// Index in `closures` of the first of those it goes on into, or its own: one zip.
    pub group: u32,
    /// The length to write, whole centimetres: "cerniera, 22 cm". The zip to buy, with those
    /// of its group; never longer than the opening. 0 with a `problem`.
    pub label_cm: u32,
}

/// Where a closure is on the garment. A key (D8).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum ClosurePlace {
    CentreFront,
    CentreBack,
    /// A seam the garment has on both sides: only the one on the left of the wearer opens.
    /// The pieces are cut alike, so it must be said in words.
    Left,
    /// The same, of a pair drawn on the right with the mirror off: the one on the right opens.
    Right,
    /// A seam the garment has once.
    Line,
}

/// Which of the closures at one [`ClosurePlace`] it is, by where it is on the body. A key (D8).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum ClosureLevel {
    /// The upper one.
    Top,
    /// The one towards the hem.
    Hem,
}

/// Why a closure of the document is not on the pattern. A key (D8).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum ClosureProblem {
    /// A side of the seam is gathered or eased there: a zip would not lie flat.
    Gathered,
    /// The seam is too short for a zip that stops 20 mm before every other seam.
    NoRoom,
    /// Another closure is on the same seam, along a line that runs together with this one.
    Taken,
    /// Only of a slit: the line does not climb from a free border, where a slit starts.
    NotAtHem,
    /// Only of a slit still to be put: the border it would start from has a waistband.
    Band,
    /// The centre is buttoned (M8).
    Buttons,
    /// Only of a zip still to be put: with it alone the garment, which now opens where the program
    /// found ([`ClosureChip::opens`]), could not be put on.
    ShutOut,
    /// The line is on the garment and sewn nowhere any more: the piece beside it is gone, or the
    /// lines about it moved.
    Unsewn,
}

/// How a closure differs from what was asked. A key (D8).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum ClosureNote {
    /// The seam, at this size, is shorter than the zip: it opens as far as it can.
    Short,
    /// Its end was moved, to be 20 mm from another seam and from the end of its own, or to
    /// open its own to the end.
    Moved,
}

/// An end of an opening: the one its line is walked from, or the other. A key (D8).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum ClosureEnd {
    From,
    To,
}

/// An edge of a piece along the line of a closure ([`PatternView::closure_edges`]).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ClosureEdgeView {
    /// Index in `closures`.
    pub closure: u32,
    pub piece: PieceId,
    /// Index in the `edges` of the piece.
    pub edge: u32,
    /// The seam, as in `seams`.
    pub label: u32,
    /// Where the first and the last point of the edge are along the line, mm from the end the
    /// closure starts from: in proportion between them.
    pub chain_mm: [f64; 2],
    /// The part that stays open, mm along the edge from its first point; `null` if none.
    pub open_mm: Option<[f64; 2]>,
}

/// An end of an opening on a piece ([`PatternView::closure_marks`]).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ClosureMarkView {
    /// Index in `closures`.
    pub closure: u32,
    pub piece: PieceId,
    pub edge: u32,
    pub end: ClosureEnd,
    /// The sewing starts there (a circle on the seam line); otherwise the opening is open.
    pub stop: bool,
    /// The slider of the zip is there: dragged along the seam (`patternPointer` with the target
    /// `closure`) it changes the length.
    pub slider: bool,
    /// On the seam line, mm in the frame of the piece, as its outline in the buffer.
    pub at_mm: [f32; 2],
    /// Unit direction of the seam line there, in the order of the outline.
    pub along: [f32; 2],
}

/// How much fabric the pieces take ([`PatternView::fabric`]), laid as `docs/prova-tela.md`
/// says: the fabric folded in two along its length (two layers, the pieces on the fold with
/// their fold on it), the grain along the length, the pieces never turned, only flipped (but
/// a waistband, which is interfaced: across the fabric if less is to buy); a
/// piece too wide for half the fabric after it, on the fabric opened, 15 mm from the
/// selvedges. Seam allowances included, and a margin for the washing (D117: 5 % of the
/// length laid, at least 100 mm), which the UI does not add again.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum FabricView {
    /// `lengthMm` of fabric `widthMm` wide (the height of the fabric, 1400 mm), with its
    /// margin, not rounded:
    /// the UI rounds it up to the 10 cm ("1,3 m", as the cover of the PDF). Of it,
    /// `foldedMm` from the start is cut folded in two; the rest, if any, open in one layer.
    /// `interfacingMm` is the length of interfacing for the facings (M8), absent without any.
    Need {
        length_mm: f64,
        folded_mm: f64,
        width_mm: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        interfacing_mm: Option<f64>,
    },
    /// `piece` is wider than the fabric of `widthMm` even laid open: no length can be said.
    TooWide { piece: PieceId, width_mm: f64 },
}

/// One step of the order of sewing ([`PatternView::sewing`]).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SewingStepView {
    pub kind: SewingStepKind,
    /// The seams of the step are the labels `label .. label + count` of `seams` (the same
    /// letters as on the table); `label` and `count` are 0 for the hem.
    pub label: u32,
    pub count: u32,
    /// On the step (`close`) that joins the halves along the centre left open to put the
    /// garment on (D116): how much of it stays open. Absent on every other step.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub opening: Option<OpeningView>,
    /// On a step `zip`: its closure, index in `PatternView.closures` (the first of its group);
    /// `label` and `count` are 0. Absent on every other step, and on the `zip` that is for the opening the core finds by itself (`opening` of a step `close`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub closure: Option<u32>,
    /// On a step `openEdges` or `overlap`: which centre, `centreFront` or `centreBack`. Absent on
    /// every other, and on the `overlap` before a seam.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub place: Option<ClosurePlace>,
    /// On a step `bias`: the borders it finishes. Absent on every other step.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub bias: Option<BiasView>,
    /// On a step `elastic`: which, index in `PatternView.elastics`. Absent on every other step.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub elastic: Option<u32>,
}

/// The borders of the garment finished with strips cut on the bias, which are no pieces.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct BiasView {
    pub neckline: bool,
    /// The top of a garment with one shoulder or none.
    pub top: bool,
    /// How many armholes.
    pub armholes: u32,
}

/// The stretch of a centre seam left open to put the garment on (D116): the garment has no
/// centre left open and is closed by its centre seams, so one of them (the back, if it is
/// one) is sewn from below only up to the line of the hips, where the mark of the opening is
/// (a circle on the seam line, not a notch); above it stays open, for the zip. Computed by
/// the core from the body and the pieces; never in the file. The first step of the list with
/// an opening says it whole (`totalMm`); the others only their own seam.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct OpeningView {
    /// How much of this seam stays open, from its upper end down to the mark (all of it if
    /// `whole`), mm, measured along the edge as printed (not rounded: the UI says it in whole
    /// centimetres).
    pub open_mm: f64,
    /// How much of the centre stays open, its seams together, mm: the same on every step.
    pub total_mm: f64,
    /// The whole seam stays open (it is all above the hips): no mark on it.
    pub whole: bool,
    /// On the centre back (otherwise the front).
    pub back: bool,
}

/// What a step of the sewing is. A key (D8).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum SewingStepKind {
    /// Close darts.
    Dart,
    /// Sew two pieces of the same half (or a piece with itself), sides of the same length.
    Seam,
    /// The same with a side gathered or eased onto the other.
    Gathered,
    /// Sew a piece to its mirrored copy: it joins the two halves.
    Close,
    /// Put in a zip the user chose, after the last seam it is in.
    Zip,
    /// Put in a zip with its fly (M8), in the place of `zip`: `closure` is its index in `closures`,
    /// `label` that of `flies`.
    Fly,
    /// Sew a waistband (M8-T14): `label` is that of `bands`, not of `seams`.
    Band,
    /// Sew a facing (M8): `label` is that of `facings`, not of `seams`.
    Facing,
    /// Sew the bags of a pocket (M8), before its seam: `label` is that of `pockets`, not of
    /// `seams`.
    Pocket,
    /// Sew the flounce (M8) on its border, in the place of its hem: `label` is that of `flounces`, not
    /// of `seams`.
    Flounce,
    /// Make a shirt collar and sew it on (M10), after the shoulders and `lap`: `label` is the first of
    /// the two of `collars`, and `count` is 2.
    Collar,
    /// Make a cuff and sew it on (M10), after the seam of the sleeve: `label` is that of `cuffs`.
    Cuff,
    /// Put in an elastic (M11): at a waist, after the bands, sew on its casing, whose letter is `label`,
    /// and pass it; at the end of a sleeve or of a leg, after the other hems, sew the hem with it inside, and
    /// `label` and `count` are 0.
    Elastic,
    /// Finish and fold back the edges of a slit (M8), and fasten its top: right before the hem.
    /// `closure` is its index in `slits`.
    Slit,
    /// Face the lap of a buttoned centre and turn it (M8), before the hem: `label` is that of
    /// `laps`, not of `seams`.
    Lap,
    /// Tack the two sides of a buttoned centre one over the other, before they are sewn as one
    /// piece: to the waistband that goes over them at `place`, or in the seam that comes next.
    Overlap,
    /// The hem.
    Hem,
    /// Buttonholes and buttons (M8), last: `label` as of `lap`.
    Buttons,
    /// Fold back the two open edges of a centre no seam and no row of buttons closes, and sew on
    /// hooks and eyes: `place` says which.
    OpenEdges,
    /// Finish borders with strips cut on the bias: `bias` says which.
    Bias,
    /// Sew on the straight strip that is the waistband of a waist without a piece for it.
    WaistStrip,
}

/// The check of the garment at the nine sizes of the table (D111, D112, M5-T08), asked with
/// `checkSizes`. Derived: never in the file. The sizes are computed on a service scene, a
/// slice per frame, without touching what is shown; `checks` fills up as they come.
///
/// A change of the document (lines, pieces, edges, mirror, form, ease) empties `checks`; a
/// size applied or one of its five measurements moved does not (the check does not depend on
/// the size shown; stature, arm length and rise, which no size sets, do count). A reload of
/// the UI (`markAllDirty`) counts as a change. A check asked or running when the document
/// changes starts again from the first size at the first update that does not change the
/// document (after a drag, not at every frame of it).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SizesView {
    /// A check is asked or running: `checks` is not complete yet.
    pub running: bool,
    /// The sizes checked so far, in the order of the table (38 to 54).
    pub checks: Vec<SizeCheck>,
}

/// The garment at one size of the table ([`SizesView`]).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SizeCheck {
    pub size: u32,
    pub state: SizeState,
    /// The largest difference between the two sides of a seam or dart as sewn, mm (the
    /// `sewnMm` of the seams); 0 without seams.
    pub worst_seam_mm: f64,
    /// Among the warnings of a `warn`, a seam whose sides differ (`seamOff`, the rule of the
    /// core, m9 of the review M5-1): the UI says "una cucitura non torna" from this, not from
    /// `worstSeamMm`.
    #[serde(default)]
    pub seam_off: bool,
    /// A closure of the user is longer than its seam at this size ([`ClosureNote::Short`]): a
    /// note, `state` does not count it. Absent when none is.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(optional, as = "Option<bool>")]
    pub closure_short: bool,
    /// The sizes checked that print alone, as this one does, and not on the same sheets with it: a
    /// line meets another at one of the two and not at the other. Absent when none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<u32>>")]
    pub apart: Vec<u32>,
}

/// The verification of a sketch of the model (M6-T05, D138, D139), asked with `drawSketch`:
/// the answer read, planned and drawn on a service engine at the body of the user, a slice
/// per frame, the scene shown untouched. Derived: never in the file.
///
/// The UI reads `state`, `attempt`, the keys of `problems` (it turns them into words, D8),
/// `shown`, `discardable` and `previewGesture`; `feedback` it passes to the model as it is,
/// without reading it (D140).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SketchView {
    pub state: SketchState,
    /// The `drawSketch` the state is of: 1 for the first of a session, one more for each
    /// next. 0 before any.
    pub attempt: u32,
    /// Why the sketch is `refused`: the problems of the first class of checks that has some
    /// (`docs/plans/M6.md` §5), at most 16. Empty in every other state.
    pub problems: Vec<SketchProblem>,
    /// With `refused`, the text the core composed for the model from `problems` (English:
    /// keys, ids of the sketch, numbers; never a word written by the model). Empty otherwise.
    pub feedback: String,
    /// With `declined`, why the model said no. `null` otherwise.
    pub reason: Option<DeclineReason>,
    /// With `accepted`: the garment of this attempt is on the scene shown, the document
    /// shown comes from it (edits of the user on it allowed). `false` while it waits for
    /// the end of a gesture of the pen or of the table, once undone or another document
    /// opened (review M6-a-2 m11).
    pub shown: bool,
    /// The garment of a sketch, this attempt's or an earlier one's, can still be discarded:
    /// "Scarta" (`cancelGesture` with `previewGesture`) brings back the document of before
    /// it, with every edit made on it since and nothing to redo (review M6-a-1 M4); "Tieni"
    /// is `endGesture` with it. `false` once kept, and while the document shown does not
    /// come from the garment (undone, another opened). Independent of `state`: a second
    /// sketch refused or being checked leaves the first one's garment discardable.
    pub discardable: bool,
    /// With `discardable`, the gesture of the `drawSketch` whose garment "Tieni" and
    /// "Scarta" act on (review M6-a-2 m11); `null` otherwise.
    pub preview_gesture: Option<GestureId>,
}

/// Where the verification of a sketch is ([`SketchView`]). A key (D8).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum SketchState {
    /// No sketch sent yet, or the last one withdrawn (`cancelGesture` with its gesture).
    #[default]
    Idle,
    /// The sketch of `attempt` is being checked.
    Checking,
    /// The sketch draws a garment that can be sewn on the body of the user: every piece
    /// `ok`, the print `ok` (notes allowed), every seam within 1 mm (D138).
    Accepted,
    /// The sketch does not pass: `problems` and `feedback` say why.
    Refused,
    /// The model said no (`reason`).
    Declined,
}

/// How the garment comes out at a size: the condition of the print bar, without a paper
/// (`GuideView.printable`). A key (D8).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum SizeState {
    /// Prints, with no warning but the notes (`snug`, `loose`).
    Ok,
    /// Prints, with a warning (`tight`, `edgeOff`, `seamOff`).
    Warn,
    /// Something stops the print (`NotPrintable`).
    Blocked,
}

/// The preview of a print (`Command::PreviewPrint`, D38, D41): the grid of the sheets and
/// where the pieces go on it, as the PDF will have them.
///
/// Everything is in the **plane of the sheets**, mm, x to the right and y downwards, its
/// origin at the top left of the printable area of the first sheet: another layout than the
/// table's. A piece `id` of `pieces` is drawn there at `atMm + p` for a point `p` of its
/// frame, the same frame as on the table (`PatternPieceView`): the UI takes the points from
/// the geometry buffer as usual and only swaps `atMm`. A piece with `turned` is turned a
/// quarter first (M3-T06, A0 only): `atMm + (-y, x)` for a point `(x, y)`, which is the SVG
/// `rotate(90)` after `translate(atMm)`.
///
/// It follows the pieces: a margin, a hem, a line or a size that changes them lays the
/// sheets out again in the same frame as the table. While a margin or a hem is dragged the
/// pieces stay where they were, like on the table, and the sheets with them: the layout is
/// made again at the `up`.
///
/// `pdf` has the pages of the whole file, with those of the instructions.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PagesView {
    pub paper: Paper,
    /// What the grid covers, blank sheets included: `[0, w] × [0, h]`; `[0, 0]` without
    /// pieces.
    pub size_mm: [f32; 2],
    /// Rows and columns of the grid, blank sheets included.
    pub rows: u32,
    pub cols: u32,
    /// The sheets that are printed, in print order: one PDF page each, after the cover. The
    /// sheets of the grid that are not here are blank and are not printed.
    pub sheets: Vec<SheetView>,
    /// Where each piece of the print goes, in the order of the print (the order of the
    /// seams). Empty when the layout cannot be made (`blocked`).
    pub pieces: Vec<SheetPieceView>,
    /// Why the print cannot be made as things are now, or `null`. The preview still shows
    /// what it can.
    pub blocked: Option<NotPrintable>,
    /// What is open on the table that does not stop the print but should be seen before
    /// printing (M2 review M3): see [`PrintWarning`], in its order. The same list comes with
    /// `exportReady`.
    pub warnings: Vec<PrintWarning>,
    /// Where each piece of `extras` goes (M8-T14), in their order. Absent without any.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<SheetExtraView>>")]
    pub extras: Vec<SheetExtraView>,
    /// The pages of the PDF, the same `exportReady` says: of the sizes of the preview, if it has
    /// some. Absent while they are not known: a gesture is open, the pieces are being computed, the
    /// sizes checked, or the print cannot be made.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub pdf: Option<PdfPagesView>,
}

/// The pages of a PDF ([`PagesView::pdf`]); all of them are the sum of the two.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PdfPagesView {
    /// The sheets with the pieces.
    pub sheets: u32,
    /// The cover and the instructions before them, always on A4.
    pub instructions: u32,
}

impl PdfPagesView {
    /// Of a PDF of `pages` pages, with those of `sheet`.
    pub(crate) fn of(pages: usize, sheet: &mou_pattern::sheet::Sheet) -> Self {
        let small = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
        Self {
            sheets: small(sheet.pages.len()),
            instructions: small(pages.saturating_sub(sheet.pages.len())),
        }
    }

    pub(crate) fn total(self) -> u32 {
        self.sheets + self.instructions
    }
}

/// Where a piece of [`PatternView::extras`] goes on the sheets, as [`SheetPieceView`].
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SheetExtraView {
    /// Index in `extras` of the pattern.
    pub extra: u32,
    pub at_mm: [f32; 2],
    pub turned: bool,
}

/// Something open on the table that does not stop the print, but that the user should see
/// before printing (M2 review M3): a key with its numbers, which the UI turns into a
/// sentence (D8). The list is in a stable order: first the warnings of the pieces (`tight`,
/// `edgeOff`) in the order of the document, then the seams that differ by letter, then the hem
/// that does not go round the body (`hemNarrow`), then the notes of the pieces (`snug`, `loose`) in the order of the document, then those of the
/// closures (`closureShort`) by line. One entry per piece at most (its `issue`), one per seam.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum PrintWarning {
    /// The fabric of `piece` pulls by `pct` % where it pulls most (`tight`, the piece's
    /// `tightPct`): a dart is wanted there. A warning.
    Tight { piece: PieceId, pct: f32 },
    /// A stretch of the outline of `piece` is longer or shorter than its line on the body
    /// (`edgeOff`). A warning.
    EdgeOff { piece: PieceId },
    /// The printed lines of the two sides of seam `label` differ by `diffMm` (side 1 − side
    /// 0, as `SeamView.diffMm`), more than 0.5 mm: the pieces will not meet at its end.
    /// `pieces` are those of side 0 and side 1 (the same for a dart). A warning.
    SeamOff {
        label: u32,
        pieces: [PieceId; 2],
        diff_mm: f64,
    },
    /// The hem along `curve`, let down, is narrower than the body it hangs over: `haveMm` round
    /// where the body is `needMm`. The garment cannot be worn as it is ([`EntryView`] says no).
    /// `piece` is one of those of the hem. A warning.
    HemNarrow {
        curve: CurveId,
        piece: PieceId,
        need_mm: f64,
        have_mm: f64,
    },
    /// The fabric of `piece` pulls a little (`snug`, `pct` its `tightPct`). A note.
    Snug { piece: PieceId, pct: f32 },
    /// The fabric of `piece` has a soft fold (`loose`, `pct` its `loosePct`). A note.
    Loose { piece: PieceId, pct: f32 },
    /// The zip on line `curve` is longer (`askedMm`) than what its seam can open at this size
    /// (`openMm`); `piece` is one of the two it is on. A note.
    ClosureShort {
        curve: CurveId,
        piece: PieceId,
        asked_mm: f64,
        open_mm: f64,
    },
}

impl PrintWarning {
    /// A note (`snug`, `loose`, `closureShort`): shown, but the print is "pronto" with it.
    pub const fn is_note(self) -> bool {
        matches!(
            self,
            Self::Snug { .. } | Self::Loose { .. } | Self::ClosureShort { .. }
        )
    }
}

/// Why the pattern is not ready to print ([`PrintMissing::why`]): the first thing the print
/// bar would not call ready, found by the core so that the UI only says it (M5-T10).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum PrintMissingWhy {
    /// The table is not looked at (neither the pattern mode nor the garment worn outside the
    /// lines mode): nothing of the print is known.
    NotShown {},
    /// The table is still being made (a line, a flattening or a cut still to come).
    Preparing {},
    /// Something stops the print ([`NotPrintable`]: no piece, a piece not valid, a hem or an
    /// opening refused, a centre not on the fold, a piece too large for the paper of the
    /// preview…).
    Blocked { why: NotPrintable },
    /// A warning that is not a note is open ([`PrintWarning`]: a seam that does not meet, a
    /// fabric that pulls, a stretch off its line). It prints, but it is not "pronto".
    Warning { warning: PrintWarning },
}

/// What keeps the pattern from being ready to print, with the piece and the edge to select
/// (M5-T10). Found in a fixed order: the table not looked at; the table not done; what stops
/// the print, in the order of [`NotPrintable`] as the export finds it (the pieces of the
/// document in list order); the paper of the print preview; the first warning that is not a
/// note, in the order of the warnings of the preview (fabric of each piece, then seams).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PrintMissing {
    pub why: PrintMissingWhy,
    /// The piece to select, if one is concerned (for a seam, the piece of its side 0).
    pub piece: Option<PieceId>,
    /// The line of the edge of `piece` to select, if an edge is concerned: the line of a hem or
    /// an opening refused, the centre to put on the fold, side 0 of a seam that does not meet.
    pub curve: Option<CurveId>,
}

/// The facts of the first-garment guide (D105): what the user has done so far, as the core
/// sees it. The UI only compares them with the steps of its recipe; it decides nothing.
/// Derived: never in the file, the same for a new engine on the same document in the same
/// mode.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct GuideView {
    /// The references "Ricalca" would refuse as `overlapsLine` now, in the order of
    /// `RefLineKey`: a line of the document runs along them (more than 30 mm within 4 mm),
    /// however it was drawn. With the mirror on the right side, shoulder and armhole are
    /// traced when their twin on the left is, and the centre front and back always are (they
    /// are the middle line).
    pub traced: Vec<RefLineKey>,
    /// The zones closed by the lines that a tap makes a piece of, or that are one already:
    /// regions of the cut that are discs and can be worn. Known only where the cut is made,
    /// that is with a piece in the document or in the pieces mode; 0 elsewhere. While some
    /// line is being computed again it keeps its last value.
    pub closed_zones: u32,
    /// The pieces of the document whose status is `ok`.
    pub pieces: u32,
    /// The pattern prints with nothing that stops it and no warning but the notes (`snug`,
    /// `loose`): what the print bar calls ready. Known only while the table is looked at
    /// (the pattern mode, or "Addosso" on outside the lines mode) and done; `false`
    /// elsewhere. With a print preview open its paper counts too (a piece too large for A0).
    pub printable: bool,
    /// Why `printable` is `false`: the first thing in the way, as a fact ([`PrintMissing`]);
    /// `null` exactly when `printable` is `true`.
    pub missing: Option<PrintMissing>,
    /// Some line that ends a piece at the bottom (a hem of an `ok` piece: nothing of another
    /// piece below it) has a hem drop above 0 (`setCurveDrop`, the hem dragged down on the
    /// table). Whether the table takes it is `printable` (a drop that does not fit stops the
    /// print).
    pub hem_dropped: bool,
    /// With the mirror on, the centre edges of the `ok` pieces that are not on the fold: a
    /// seam or open (`setEdgeCentre`, or the centre back of a piece that touches both
    /// centres, a seam by default). 0 means the garment is a tube cut on the fold all
    /// around. 0 with the mirror off (no centre edges).
    pub centre_seams: u32,
    /// The garment prints but some piece pulls a little: the note `snug` of the piece that
    /// pulls most (its `tightPct`, the number the table and the print bar say). The guide's
    /// verdict at the end is this note, never one of its own, so the guide and the table say
    /// the same thing about the same garment at every size. `null` unless `printable`.
    pub snug: Option<SnugNote>,
}

/// The note `snug` of one piece, for the guide ([`GuideView::snug`]): the piece and its
/// `tightPct`, %.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SnugNote {
    pub piece: PieceId,
    pub pct: f32,
}

/// A sheet of the print: its printable area in the plane of the sheets. On A4 the crop marks
/// are at its corners, and neighbouring sheets share 10 mm.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SheetView {
    /// Row and column in the grid, from 0; on paper the label is the row as a letter and
    /// the column from 1 ("B3" is row 1, column 2).
    pub row: u32,
    pub col: u32,
    pub min_mm: [f32; 2],
    pub max_mm: [f32; 2],
}

/// Where a piece goes in the plane of the sheets.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SheetPieceView {
    pub id: PieceId,
    /// The origin of the frame of the piece in the plane of the sheets (see [`PagesView`]).
    pub at_mm: [f32; 2],
    /// The piece lies on the sheet turned a quarter, clockwise (A0, where that saves a
    /// sheet): the grain line and everything of the piece turn with it.
    pub turned: bool,
}

/// Why the pattern cannot be printed (D38): a key with the piece concerned, which the UI
/// turns into a sentence (D8). Only what would make a pattern that cannot be sewn stops the
/// print: a seam whose sides differ, a fabric that pulls (`tight`, `snug`) or has a soft fold
/// (`loose`) is printed, the difference written in the legend, and listed in the warnings of
/// the preview and of `exportReady` ([`PrintWarning`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum NotPrintable {
    /// There is no piece to print.
    NoPieces {},
    /// A piece of the document is suspended (`notWearable`, `notDisk`): printing without it
    /// would leave a hole in the garment. A `twin` does not stop the print: its region is
    /// printed as the other piece.
    Suspended { piece: PieceId },
    /// The piece folds on itself (`flipped`).
    Flipped { piece: PieceId },
    /// The piece covers part of the table twice (`overlap`).
    Overlap { piece: PieceId },
    /// The piece could not be flattened (`failed`): it has no outline.
    NotFlattened { piece: PieceId },
    /// The piece has no cut line: its outline crosses itself (`cutCrossing`).
    CutCrossing { piece: PieceId },
    /// The piece has no cut line: two margins meet in a point (`cutPinched`).
    CutPinched { piece: PieceId },
    /// The piece does not fit on one sheet of A0 (821 × 1169 mm printable): A4 tiles it.
    TooLarge { piece: PieceId },
    /// The layout would need more than 2048 sheets.
    TooManyPages {},
    /// The hem drop of line `curve` does not fit `piece` (`hemCrossing`), so none of the
    /// pieces of that line takes it: printed, the garment would not be the one asked for.
    /// Stops the print until the drop is shortened (M2 review G1).
    HemRefused { curve: CurveId, piece: PieceId },
    /// The piece cannot be cut on the fold as its centre says (`notOnFold` on the table).
    NotOnFold { piece: PieceId, why: FoldProblem },
    /// The opening of line `curve` does not fit `piece` (`spreadRefused` on the table), so
    /// none of the pieces of that line takes it (D51): printed, the garment would not be the
    /// one asked for. Stops the print until the opening is made smaller; `why` says what
    /// stops it.
    SpreadRefused {
        curve: CurveId,
        piece: PieceId,
        why: SpreadProblem,
    },
}

impl NotPrintable {
    /// The piece concerned, if any.
    pub const fn piece(self) -> Option<PieceId> {
        match self {
            Self::NoPieces {} | Self::TooManyPages {} => None,
            Self::Suspended { piece }
            | Self::Flipped { piece }
            | Self::Overlap { piece }
            | Self::NotFlattened { piece }
            | Self::CutCrossing { piece }
            | Self::CutPinched { piece }
            | Self::TooLarge { piece }
            | Self::HemRefused { piece, .. }
            | Self::NotOnFold { piece, .. }
            | Self::SpreadRefused { piece, .. } => Some(piece),
        }
    }
}

/// Why a print of several sizes nested in each other (`exportPdf` with `sizes`, M5-T09) was
/// not written: a key with the size concerned, which the UI turns into a sentence (D8).
/// Every size is checked as the print of that size alone would be, and more strictly: a
/// pattern of several sizes is printed only if each of them can be sewn.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum SizesRefusal {
    /// `size` is not a size of the table (38 to 54, even).
    UnknownSize { size: u32 },
    /// At `size` something stops the print, as `notPrintable` says it of the print of that
    /// size alone.
    Blocked { size: u32, why: NotPrintable },
    /// At `size` a warning is open that is not a note (`tight`, `edgeOff`, `seamOff`): the
    /// print of that size alone would ask, this one cannot, so it does not print.
    Warning { size: u32, warning: PrintWarning },
    /// The pieces at `size` are not those at `with`, the largest size asked: another number of
    /// pieces or other seams (`piece` null), or piece `piece` with another number of edges
    /// or its grain the other way. They cannot be laid one on the other. `goes`: the sizes of
    /// the table that do print with `size`, from the smallest.
    Structure {
        size: u32,
        with: u32,
        piece: Option<PieceId>,
        goes: Vec<u32>,
    },
    /// The sizes together do not fit the paper: `why` is `tooLarge` (with the piece: its
    /// sizes together are larger than a sheet of A0, A4 tiles it) or `tooManyPages`.
    Paper { why: NotPrintable },
}

/// A seam or a dart (D36): two stretches of outline sewn together. Both carry the same
/// letter on the table and in print.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SeamView {
    /// The letter, as a number: 0 is A, 25 is Z, 26 is AA (the UI writes it). A new piece
    /// never changes the letters there are (`mou_pattern::seams`, M2-T21).
    pub label: u32,
    pub kind: SeamKind,
    /// The two stretches sewn together; side 0 runs along its line, side 1 against it. For a
    /// dart, the two lips of one piece.
    pub sides: [SeamSideView; 2],
    /// How much longer side 1 is than side 0 as sewn, mm (negative if shorter), when they
    /// differ by more than 0.5 mm (D36, D52): the UI writes it next to the letter. `null`
    /// when they match, or while a side is not flattened yet. A side opened on purpose is
    /// compared at its sewn length (`sewn_mm`), so a gather asked for is not a difference.
    pub diff_mm: Option<f64>,
    /// The length of each side as it is sewn, mm: the printed length divided by the ratio
    /// its edge is opened by (D52); the printed length itself without an opening. 0 for a
    /// side not flattened yet.
    pub sewn_mm: [f64; 2],
}

/// What a [`SeamView`] joins. A key (D8).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum SeamKind {
    /// Two pieces, or a piece and itself along the line that opens it.
    Join,
    /// The two lips of a dart of one piece, or the two legs of a dart drawn as a V.
    Dart,
}

/// One side of a [`SeamView`]: a stretch of the outline of a piece on the table.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SeamSideView {
    pub piece: PieceId,
    /// Index into the `edges` of that piece's `PatternPieceView`.
    pub edge: u32,
}

/// One flattened piece on the table.
///
/// Its points are in the frame of the piece: mm, x to the right, y downwards, the grain
/// line vertical, the origin at the top left corner of the bounding box of its cut line
/// (of its outline while it has none): every point of the piece (outline, cut line,
/// notches, grain line) has `x, y ≥ 0`. `at_mm` (`atMm`) places that origin on the table: a
/// point `p` of the piece is at `at_mm + p` there. The origin moves with the cut line, and
/// `atMm` with it: what does not move on the table, `atMm + p` for a point of the outline,
/// stays put while a margin or a hem is dragged (M2-T25).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PatternPieceView {
    pub id: PieceId,
    pub at_mm: [f32; 2],
    /// The piece changed on the body and is not flattened again yet: the table shows the
    /// previous outline, faded.
    pub stale: bool,
    /// What went wrong in the flattening, if anything (`loose` is only a note): the piece is
    /// still drawn.
    pub issue: Option<FlattenIssueKind>,
    /// How much the fabric of the piece is short of the body where it pulls most, % (D45):
    /// over the 25 cm² that pull most, how much shorter the pattern is than the body in its
    /// shortest direction (mean by area). ≥ 0; 0 until the piece is flattened. Beyond the
    /// limit of the flattening the issue is `tight`: a dart is wanted there.
    pub tight_pct: f32,
    /// How much fabric the piece has to spare where it has most, % (D45): over the 25 cm²
    /// that have most, how much longer the pattern is than the body in its longest
    /// direction (mean by area). ≥ 0; 0 until the piece is flattened. Beyond its limit the
    /// issue is `loose` (if nothing worse): a soft fold, a note and not a warning.
    pub loose_pct: f32,
    /// The seam line all around: a closed polyline whose last point repeats the first,
    /// counterclockwise as seen on the table, the right side of the fabric up (with y
    /// downwards its signed area, `Σ x_i y_(i+1) − x_(i+1) y_i`, is negative). Empty
    /// (`count` 0) for a piece not flattened yet.
    pub outline: Span,
    /// The stretches of the outline, between two junctions, in the order of the outline:
    /// the first starts at the first point of `outline`, each next one starts at the last
    /// point of the previous one (they share it), the last ends at the last point of
    /// `outline`. Each has at least two points.
    pub edges: Vec<PatternEdgeView>,
    /// The cut line: the seam line plus the allowances (D37), a closed polyline like
    /// `outline` and around it, counterclockwise from its leftmost point. Empty (`count` 0)
    /// for a piece not flattened yet, and when it cannot be drawn (`refused`): the UI draws
    /// the bands from `allowanceMm` meanwhile.
    pub cut_line: Span,
    /// The notches (D36), two points each, a short line square to the edge: its outer end
    /// first, then its inner end. On an edge with a margin it is a snip from the cut line
    /// into the margin; on the lip of a dart, or with no margin to cut into, a mark across
    /// or inside the seam line. Most come in pairs, one on each side of a seam at the same
    /// point of the body; a single one marks where the other side is divided and this not.
    pub notches: Span,
    /// The grain line: two points, its lower end then its upper end (towards the top of the
    /// body); the arrow points to the second. Empty (`count` 0) for a piece not flattened yet.
    /// On a piece with an edge on the centre (the mirror on) it is parallel to the centre:
    /// the fold itself, or the chord of a centre sewn or open (D50).
    pub grain: Span,
    /// The other half of a piece on the fold (D48, D49): the seam line of the mirrored half,
    /// an open polyline from where the outline comes onto the fold to where it leaves it
    /// (its two ends are those of the fold on the seam line), drawn lighter on the table; the
    /// piece is printed as the half only. Its points are in the frame of the piece like the
    /// others (the box of the frame holds both halves, cut lines included). Empty (`count`
    /// 0) for a piece not on the fold, and when the piece cannot lie on it (`refused`).
    pub unfolded: Span,
    /// Cut once or as a mirrored pair (D38): printed as "taglia 2, uno in specchio".
    pub copies: Copies,
    /// Something the document asks of the piece that the core cannot do: the piece is drawn
    /// without it, and the UI says why. `null` when everything is drawn as asked.
    pub refused: Option<PatternRefusal>,
}

/// Why a piece is drawn without something the document asks of it (M2-T25). A key: the UI
/// turns it into text (D8).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum PatternRefusal {
    /// The hem along `curve` cannot come down that far on `piece` (this one or another): the
    /// edges that arrive at it lean towards each other and would meet first. A drop holds
    /// for every piece of its line or for none (M2 review G1), so every piece with a hem
    /// along `curve`, and every piece sewn to them along a seam the drop would prolong, is
    /// drawn without it and says so, naming the same `piece`. While the hem is dragged the
    /// gesture stops at the last drop that fits for all of them and this says why; a drop
    /// stored in the document that no longer fits (another size, a line moved) stays there,
    /// unused, and the print stops (`hemRefused`), until it is shortened.
    HemCrossing { curve: CurveId, piece: PieceId },
    /// No cut line: the outline crosses itself (the flattening overlaps).
    CutCrossing {},
    /// No cut line: two margins meet in a single point, to the last digit. A millimetre more
    /// or less on any margin gives one.
    CutPinched {},
    /// No cut line: the piece cannot be cut on the fold as its centre says (D49, `why`). The
    /// table shows its outline without margins; the print stops (`notOnFold`).
    NotOnFold { why: FoldProblem },
    /// The opening of the edges along `curve` cannot be made on `piece` (this one or
    /// another): the outline would cross itself, or there is nothing on the other side of the
    /// edge to hinge on. An opening holds for every piece of its line or for none (D51, like
    /// the hem): every piece with an edge along `curve` is drawn without it and names the same
    /// `piece`. While the handles are dragged the gesture stops at the last ratio that fits;
    /// a ratio stored in the document that no longer fits stays there, unused, and the print
    /// stops (`spreadRefused`). The drag of a fan stops at the last fan that fits, too.
    /// `why` says what `piece` cannot do.
    SpreadRefused {
        curve: CurveId,
        piece: PieceId,
        why: SpreadProblem,
    },
}

/// Why an opening cannot be made on a piece (M3 review C, M1). A key: the UI turns it into
/// words (D8). Not the errors of `mou_pattern::spread`: what the user can do about it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum SpreadProblem {
    /// The opened outline would cross itself or reach across its fold (often near a dart):
    /// a smaller opening may fit.
    Crossing,
    /// The opening is too wide for how long the piece is: a slit would open by more than a
    /// quarter turn, or the edge would grow past any length that means something (64
    /// times). A smaller fan fits; a longer piece takes more.
    Turn,
    /// There is nothing across the edge to hinge on: the sides of the piece meet, or a dart
    /// is in the way. No opening of that line fits the piece.
    Hinge,
    /// The line is a seam of the piece with itself, all along or in part (and in part a free
    /// edge): it opens nowhere (D103). Moving the line, or going back to 1, lets the piece be
    /// printed.
    SelfSeam,
}

/// Why a piece cannot be cut on the fold (D49). A key: the UI turns it into words.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum FoldProblem {
    /// The piece touches the centre front and the centre back and both are on the fold: one
    /// piece of fabric folds once. One of the two must be sewn or open.
    TwoFolds,
    /// The centre of the piece is not one straight line (a dart opens on it, splitting it):
    /// it cannot lie on the fold.
    Bent,
    /// The piece reaches beyond its centre: folded there it would lie on its own other half.
    Across,
}

/// One stretch of the outline of a piece: the part that runs along one line on the body,
/// between two junctions.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PatternEdgeView {
    /// The line on the body the stretch runs along (the oldest one, where several run
    /// together).
    pub curve: CurveId,
    pub kind: PatternEdgeKind,
    pub span: Span,
    /// Length of the polyline of `span` as drawn and printed, mm.
    pub len_mm: f64,
    /// Seam allowance of the stretch, mm (D37): the setting of the edge (piece and `curve`)
    /// or the default of 10 mm, which is also the least with a facing; 0 for a lip or a leg of a
    /// dart, whose allowance is inside the piece, and on the fold.
    pub allowance_mm: f64,
    /// Hem drop of `curve`, mm (D37), for a free stretch: how far the hem moves down along
    /// the grain line. 0 for seams, darts and centres, and without a drop.
    pub drop_mm: f64,
    /// The stretch is a hem: free, with the piece above it. Dragging it down lengthens the
    /// garment along `curve` (a waist, a neckline, an armhole are free and are not hems).
    /// Read on the outline before any drop, so it does not change while the hem is dragged.
    pub hem: bool,
    /// The centre of the body the stretch runs along (D49), `CENTRE_FRONT` or `CENTRE_BACK`,
    /// with the mirror on; `null` elsewhere. It is `curve` unless a line of the user runs
    /// along the centre there (then `curve` is that line, which keys the margin). What
    /// `setEdgeCentre` takes: `{piece, curve: centre}`.
    pub centre: Option<CurveId>,
    /// The ratio the stretch is opened by (D51): `len_mm` is this many times its length
    /// before the opening. On a hem opened to a fan (D59) the ratio derived for this piece at
    /// this size. 1 if the edge is not opened, or its opening is refused (`spreadRefused`):
    /// `asked` then says what the document asks. What the table reads for "aperto ×1,6 ·
    /// +140 mm".
    pub spread: f64,
    /// On a hem: the fan of the piece between its two sides after the opening, degrees (D59:
    /// with the fold, from the centre to the side; 90 is "a quarter of a circle"). A piece
    /// that already has the fan of its line, or more, stays closed (`spread` 1) and says the
    /// fan it has (M3 review C, M2). On any other stretch: how far the piece is turned open
    /// along its line, degrees, summed over the runs of the line on the piece. 0 if not
    /// opened, or no fan is asked of the line, or its opening is refused. The ratio derived
    /// for a fan (`spread`) is not bound by the 6 of a ratio of the document: what stops a
    /// fan is the piece (M3 review C, M1).
    pub turn_deg: f64,
    /// The stretch is opened to be gathered (or eased) back under the needle: from its
    /// length as printed to the length it is sewn at (D52). Along a seam, the side opened
    /// more ("arricciare da 420 a 280 mm"); on a free edge with "Arriccia" on, to its length
    /// before the opening. `null` for a flare, and for an edge not opened.
    pub gather: Option<GatherView>,
    /// The opening the document asks of the stretch, as the piece reads it: the fan of the
    /// line for a hem without "Arriccia", the ratio of the edge otherwise (a setting of the
    /// other kind is ignored, see `Edges`). There also while it is refused (`spread` 1), so
    /// the table can say "×4,2 · non entra" or "135° · non entra". `null` when nothing is
    /// asked, and on darts and centres, which never open.
    pub asked: Option<SpreadAsk>,
    /// "Arriccia" is on for the edge (`setEdgeGathered`), opened or not: the switch as the
    /// document has it. It gathers a free edge only.
    pub gathered: bool,
    /// On a hem: how far the whole garment turns along the hem of `curve`, degrees (D59-bis:
    /// 360 is "una ruota intera", 180 "mezza ruota"). The sum of the fans of the pieces with
    /// a hem along the line as the table shows them (`turn_deg`, a piece left closed by a fan
    /// below its own with the fan it has), each counted for the pieces of fabric it stands
    /// for: twice for a mirrored pair, twice for a piece on the fold (its
    /// two halves), once otherwise. The same on every hem stretch of the line. Pieces with
    /// "Arriccia" on along the line are not counted, and their stretches say 0 (they are
    /// gathered, not a wheel). 0 when the hem is closed or its opening is refused (`asked`
    /// says what is asked), and on any stretch that is not a hem.
    pub wheel_deg: f64,
    /// An opening can be asked of the line of the stretch on this piece (`setEdgeSpread`):
    /// the stretch is free or a seam with another piece, and no stretch of the piece along
    /// the same line is a seam of the piece with itself (a sleeve closed under the arm),
    /// which `mou_pattern::spread` refuses (`selfSeam`, D119). The table offers the handles
    /// of the opening only here, or where an opening is already asked (`asked`), so that
    /// it can be taken back to ×1.
    pub opens: bool,
}

/// An opened stretch gathered back (D52): see [`PatternEdgeView::gather`].
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct GatherView {
    /// Its length as printed, mm.
    pub from_mm: f64,
    /// The length it is gathered to, mm.
    pub to_mm: f64,
    /// Eased ("molleggiare") rather than gathered ("arricciare"): opened by less than
    /// `GATHER_MIN_RATIO` (`mou_pattern::seams`, 1.1), as the print says it.
    pub ease: bool,
}

/// The opening the document asks of a stretch (D51, D59): see [`PatternEdgeView::asked`].
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum SpreadAsk {
    /// The edge opened by `ratio` (`setEdgeSpread`), in `(1, 6]`.
    Ratio { ratio: f64 },
    /// The hem of the line opened until the fan of each piece is `deg` degrees (`setHemFan`,
    /// D59), in `(0, 360]`: the ratio of each piece is derived.
    Fan { deg: f64 },
}

/// What is on the other side of a stretch of the outline (D36). A key: the UI turns it
/// into text (D8).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum PatternEdgeKind {
    /// Another piece: the two are sewn together along it. Or the same piece, on the other
    /// side of the line that opens a piece going all the way round (a skirt in one piece):
    /// a seam of the piece with itself, with its margin like every seam.
    Seam,
    /// The same piece: one lip of a dart, or a leg of a dart drawn as a V (two lines that
    /// meet at a point, the wedge between them not a piece). No margin: it is inside.
    Dart,
    /// Nothing: a hem, a neckline, an armhole.
    Free,
    /// The centre of the body, on the fold of the fabric (D49): no seam, no margin; the
    /// other half of the piece is `unfolded`.
    Fold,
    /// The centre of the body, sewn to the mirrored copy of the piece: a seam with its
    /// letter, its notches and its margin.
    CentreSeam,
    /// The centre of the body, left open (a fastening): a free edge with its margin.
    CentreOpen,
}

/// Why a flattened piece may not come out right (D35, D45). A key: the UI turns it into text
/// (D8). One per piece, the gravest: `flipped`, `overlap`, `edgeOff`, `tight`, `snug`, `loose`.
/// Every key is a warning except `snug` and `loose`, which are notes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum FlattenIssueKind {
    /// Some triangles are turned over: the piece folds on itself. It cannot be printed.
    Flipped,
    /// The piece covers a part of the table twice (often the two lips of a dart). It cannot
    /// be printed.
    Overlap,
    /// A stretch of the outline is longer or shorter than the line on the body beyond the
    /// tolerance (D35). The flattening makes the rim true, so this is a safety net.
    EdgeOff,
    /// The outline is true, but somewhere inside the fabric is shorter than the body beyond
    /// the tolerance (`tightPct` says how much): the fabric pulls, a dart is wanted there. A
    /// warning.
    Tight,
    /// The fabric pulls a little (`tightPct` between the note and the limit): right for a
    /// close-fitting garment, a dart or some ease makes it more comfortable. A note, not a
    /// warning.
    Snug,
    /// The outline is true and nothing pulls, but somewhere inside the fabric is longer than
    /// the body beyond its limit (`loosePct` says how much): it makes a soft fold, which a
    /// dart or a seam takes away. A note, not a warning: the piece sews as it is.
    Loose,
    /// The piece could not be flattened at all: it has no outline.
    Failed,
}

/// A run of points of the geometry buffer of the table (`PatternView`): points
/// `offset .. offset + count`, each two `f32`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Span {
    pub offset: u32,
    pub count: u32,
}

/// View state of the interaction (D24): never saved, never undone.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct InteractionView {
    pub mode: Mode,
    pub selection: Option<SelectionView>,
    /// What is under the hovering pointer.
    pub hover: HoverKind,
    /// A drag from the node or the line under the pointer moves it: in the lines mode only the
    /// line, or the node, the user selected with a tap; beside the table any. Otherwise a drag
    /// from there draws a new line.
    pub hover_moves: bool,
    /// What the point under the pointer would snap to.
    pub snap: Option<SnapKey>,
    /// `true` between the `down` and the `up` (or `cancel`) of a pointer gesture.
    pub gesture_active: bool,
    /// The reference line of the body under the hovering pointer in the lines mode, which
    /// `traceReference` would trace (the chip "Ricalca"): when the point snaps to a reference
    /// line, to the centre or to a landmark, the nearest reference line within the snap
    /// radius (a landmark or the centre on it wins the snap a few px around them). With the
    /// mirror on, the twin on the left of a reference of the right half, and never the centre
    /// front or back (the middle line). A finger does not hover: at its press, until it
    /// moves. `null` when there is none, and otherwise during a gesture.
    pub reference_under_pointer: Option<RefLineKey>,
    /// The pointer pulls the garment worn (the body mode): from the first move that the cloth
    /// follows to the release.
    pub pulling_cloth: bool,
    /// What the chip "Cerniera" says of the seam selected, in the lines mode and beside the
    /// table (M8-T13). Absent when no sewn line is selected, and until the table is ready.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub closure: Option<ClosureChip>,
    /// The same for the chip "Spacco" ([`Command::SetSlit`](crate::Command::SetSlit)): `whole`
    /// is never set, and the problem `notAtHem` says that no slit starts there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub slit: Option<ClosureChip>,
    /// The same for the chip "Tasca" ([`Command::SetPocket`](crate::Command::SetPocket)): only on
    /// a side seam.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub pocket: Option<PocketChip>,
    /// What the switch "Volant" says of the border or the seam selected before it is tapped. Absent
    /// also while the garment has a flounce on the pattern: `PatternView.flounces` says where.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub flounce: Option<FlounceChip>,
    /// What a tap on the shirt collar would do, for the neckline selected (M10). Absent also while
    /// it has one on the pattern: `PatternView.collars` says how it is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub collar: Option<CollarChip>,
    /// The cuff of the end of the sleeve selected, also while it has one (M10).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub cuff: Option<CuffChip>,
    /// The elastic of the waist selected, also while it has one (M11).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub elastic: Option<ElasticChip>,
    /// What the buttons just put have closed, while they are the last step: an undo gives it
    /// back with them. Absent otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub buttons: Option<ButtonsNote>,
    /// Why a tap on the buttons of the centre selected would do nothing. Absent where it puts them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub buttons_shut: Option<ButtonsShut>,
    /// What the taps offered would take off the pattern, said before they are made. Absent when none
    /// would.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub losses: Option<TapLosses>,
}

/// The zip of the seam selected, or the one a tap on the chip "Cerniera" would put there
/// ([`Command::SetZip`](crate::Command::SetZip)).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ClosureChip {
    /// The line, or the centre: what `setZip` names.
    pub curve: CurveId,
    /// The seam has a zip.
    pub on: bool,
    /// The length of the zip, or of the one a tap would put, whole centimetres; 0 with a
    /// `problem`. Changes while the slider is dragged.
    pub label_cm: u32,
    /// The zip goes to the end of its seam, however long that is at each size.
    pub whole: bool,
    /// The length asked, with the note `short`.
    pub asked_cm: Option<u32>,
    pub place: ClosurePlace,
    /// Why the seam takes no zip; with `on`, why the one it has is not on the pattern.
    pub problem: Option<ClosureProblem>,
    pub note: Option<ClosureNote>,
    /// During a drag: why the slider does not follow the pointer any further.
    pub held: Option<ClosureProblem>,
    /// Whether the zip is covered by a fly, or the one a tap would put would be: what `setFly`
    /// changes. Absent where none is offered.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub fly: Option<bool>,
    /// With [`ClosureProblem::ShutOut`], the centre the garment opens at now: with a zip there first,
    /// this one goes in too.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub opens: Option<CurveId>,
}

/// The selected element; the contextual bar offers "Morbida/Tesa" and "Elimina" for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum SelectionView {
    Curve {
        id: CurveId,
        kind: CurveKind,
    },
    Node {
        id: NodeId,
    },
    Piece {
        id: PieceId,
    },
    /// An edge of a piece: what runs along `curve` (the pattern mode, D41).
    Edge {
        piece: PieceId,
        curve: CurveId,
    },
    /// A centre of the body that joins the two halves of a piece, tapped on the body (the lines
    /// mode, M8-T10): no line of the user, it takes a zip and nothing else.
    Centre {
        curve: CurveId,
    },
}

/// What is under the hovering pointer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum HoverKind {
    /// No hover: the pointer is not over the canvas, or the device does not hover.
    #[default]
    None,
    Background,
    Body,
    Curve,
    Node,
    /// A region of the cut body that is not a piece yet (the pieces mode).
    Region,
    /// A piece (the pieces mode).
    Piece,
    /// The garment worn, which a drag pulls (the body mode).
    Cloth,
    /// The slider of a zip, which a drag moves along its seam (M8-T10).
    Slider,
}

/// What a point snaps to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum SnapKey {
    /// An existing node.
    Node {},
    /// A point on an existing curve.
    Curve {},
    Landmark {
        key: LandmarkKey,
    },
    /// A point on a reference line.
    RefLine {
        key: RefLineKey,
    },
    /// The mark where a piece pulls too much: a dart is drawn from there.
    Tight {},
}

/// The landmark points on screen, for the anchor overlay.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct AnchorsView {
    /// The overlay is on (`setAnchors`). When off, `points` is empty.
    pub enabled: bool,
    pub points: Vec<AnchorView>,
}

/// One landmark projected on the canvas, in CSS px (D15).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct AnchorView {
    pub key: LandmarkKey,
    pub x_px: f32,
    pub y_px: f32,
    /// `false` if the point is hidden by the body or outside the canvas.
    pub visible: bool,
}

/// Performance overlay data. Only sent while the overlay is enabled (and when it is toggled).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PerfView {
    pub enabled: bool,
    /// CPU time of the last measured frame.
    pub frame_cpu_ms: f32,
    /// GPU time of each timed pass; empty without timestamp queries.
    pub passes: Vec<PassTimingView>,
}

/// GPU time of one pass.
#[derive(Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PassTimingView {
    pub label: String,
    pub gpu_ms: f32,
}

// Written by hand for `clone_from`: the derived one reallocates `label`, and
// `Engine::set_perf` clones the timings into its reused view several times a second.
impl Clone for PassTimingView {
    fn clone(&self) -> Self {
        Self {
            label: self.label.clone(),
            gpu_ms: self.gpu_ms,
        }
    }

    fn clone_from(&mut self, source: &Self) {
        self.label.clone_from(&source.label);
        self.gpu_ms = source.gpu_ms;
    }
}

/// The garment on the body: the switch "Addosso" (`setWorn`) and what it is doing. View
/// state, never in the document or the file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DrapeView {
    pub state: DrapeState,
    /// The garment on the body is without the flounce the pattern has, and why. Left out when it is
    /// not.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub flounce_left_out: Option<FlounceLeftOut>,
}

/// Why the flounce of the pattern is not on the garment worn (M8): the pattern is whole and prints
/// with it. A key (D8).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum FlounceLeftOut {
    /// Too long and too deep for the cloth to follow it as fast as the garment.
    TooLarge,
    /// A ring of it cannot be cut into cloth, or not laid on the garment.
    NotMeshed,
    /// It would start through the garment or through itself.
    Crossing,
    /// Let fall with the garment, it went through the garment or through itself, or the garment never
    /// came to rest with it, or was lost: it falls again without it.
    Tangled,
}

/// What the garment on the body is doing; the UI says it in words (D8).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum DrapeState {
    /// The switch is off: the pieces are shown as without the garment.
    Off {},
    /// The switch was turned on but the garment cannot be worn: it stays off, with a
    /// sentence for `reason`, and everything else works (D74).
    Unavailable { reason: DrapeUnavailable },
    /// The garment is being built (sewing, pose) and is not shown yet.
    Preparing {},
    /// The garment is falling onto the body.
    Falling {},
    /// The garment has settled (D70): nothing is computed until something changes.
    Still {},
}

impl Default for DrapeState {
    fn default() -> Self {
        Self::Off {}
    }
}

/// Why the garment cannot be worn. A key (D8).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum DrapeUnavailable {
    /// There is no piece on the table to put on.
    NoPieces,
    /// The pattern does not sew: a seam has a side with nothing to be sewn to, or a piece is
    /// left out of the seams. Nothing half sewn is shown (M4-T03).
    NotSewn,
    /// A piece has a border the cloth cannot follow: a stretch much shorter than the ones
    /// beside it (a line that ends next to a corner), or a border that touches itself. The
    /// pattern may sew and print well; the garment cannot be cut into cloth (M4-b m1).
    NotMeshed,
    /// The garment cannot be prepared for a reason that is not in the pattern the user drew
    /// (a piece too large for the step of the cloth, a garment the packing cannot colour).
    NotBuilt,
    /// A piece cannot be laid on the body where it was cut from (M4-T04).
    NotPlaced,
    /// The device does not have the limits the simulation needs (D74).
    DeviceLimits,
    /// The garment is larger than the buffers of this device: too many vertices for the
    /// normals, or a buffer beyond the largest the device binds. Unlike [`Self::DeviceLimits`]
    /// it belongs to this garment: any change that builds it again (a shorter or narrower
    /// garment, another body) tries anew (M4-T28).
    TooBig,
    /// The device was lost (D74).
    DeviceLost,
    /// The garment blew up while falling (velocities that are not numbers, D94b): it is not
    /// shown; "Rimetti addosso" or any change that builds it again tries anew.
    Unstable,
    /// The garment slid off the body (a half garment with the mirror off, a waist wider than
    /// the hips): all of it fell below the feet. It is not shown; "Rimetti addosso" or any
    /// change that builds it again tries anew (M4-b M3).
    FellOff,
}

/// What the GPU turned out to be. Set at startup; sent again only if [`GpuStatus`] changes.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SystemView {
    pub adapter_name: String,
    /// wgpu backend name, e.g. `"metal"`, `"webgpu"`; empty before the GPU is known.
    pub backend: String,
    pub timestamp_query: bool,
    pub gpu_status: GpuStatus,
    /// Largest 2D texture side the device accepts, in physical px: the canvas must not grow
    /// beyond it. 0 before the GPU is known.
    pub max_texture_dimension_2d: u32,
}

/// Whether the GPU can still draw. A key: the UI turns it into text (D8).
///
/// Anything but `ok` is final for this page: nothing is drawn any more, while commands, undo
/// and updates keep working. The UI shows a GPU error with a "reload" action.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum GpuStatus {
    #[default]
    Ok,
    /// The device was lost: driver reset or crash, GPU removed, or on phones the browser
    /// reclaiming it while the tab was in the background.
    DeviceLost,
    /// The canvas or window surface was lost and must be created again.
    SurfaceLost,
}

#[cfg(feature = "gpu")]
impl From<&mou_render::Gpu> for SystemView {
    fn from(gpu: &mou_render::Gpu) -> Self {
        let caps = &gpu.caps;
        Self {
            adapter_name: caps.adapter_name.clone(),
            backend: caps.backend.to_str().to_owned(),
            timestamp_query: caps.timestamp_query,
            gpu_status: GpuStatus::Ok,
            max_texture_dimension_2d: gpu.device.limits().max_texture_dimension_2d,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::RejectReason;

    // A fixture with every field of the table spelled out.
    #[allow(clippy::too_many_lines)]
    fn pattern_view() -> PatternView {
        PatternView {
            revision: 3,
            table_mm: [600.0, 640.0],
            pieces: vec![PatternPieceView {
                id: PieceId(2),
                at_mm: [20.0, 20.0],
                stale: true,
                issue: Some(FlattenIssueKind::EdgeOff),
                tight_pct: 1.5,
                loose_pct: 0.25,
                outline: Span {
                    offset: 0,
                    count: 3,
                },
                edges: vec![PatternEdgeView {
                    curve: CurveId(4),
                    kind: PatternEdgeKind::Seam,
                    span: Span {
                        offset: 0,
                        count: 3,
                    },
                    len_mm: 250.25,
                    allowance_mm: 15.0,
                    drop_mm: 0.0,
                    hem: false,
                    centre: None,
                    spread: 1.5,
                    turn_deg: 22.5,
                    gather: Some(GatherView {
                        from_mm: 250.25,
                        to_mm: 166.75,
                        ease: false,
                    }),
                    asked: Some(SpreadAsk::Ratio { ratio: 1.5 }),
                    gathered: false,
                    wheel_deg: 0.0,
                    opens: true,
                }],
                cut_line: Span {
                    offset: 3,
                    count: 4,
                },
                notches: Span::default(),
                grain: Span {
                    offset: 7,
                    count: 2,
                },
                unfolded: Span::default(),
                copies: Copies::MirroredPair,
                refused: Some(PatternRefusal::HemCrossing {
                    curve: CurveId(4),
                    piece: PieceId(3),
                }),
            }],
            seams: vec![SeamView {
                label: 0,
                kind: SeamKind::Join,
                sides: [
                    SeamSideView {
                        piece: PieceId(2),
                        edge: 0,
                    },
                    SeamSideView {
                        piece: PieceId(3),
                        edge: 1,
                    },
                ],
                diff_mm: Some(0.75),
                sewn_mm: [166.75, 167.5],
            }],
            pages: Some(PagesView {
                paper: Paper::A4,
                size_mm: [562.0, 552.0],
                rows: 2,
                cols: 3,
                sheets: vec![SheetView {
                    row: 0,
                    col: 1,
                    min_mm: [184.0, 0.0],
                    max_mm: [378.0, 281.0],
                }],
                pieces: vec![SheetPieceView {
                    id: PieceId(2),
                    at_mm: [5.0, 5.0],
                    turned: false,
                }],
                extras: Vec::new(),
                pdf: Some(PdfPagesView {
                    sheets: 1,
                    instructions: 2,
                }),
                blocked: Some(NotPrintable::Overlap { piece: PieceId(2) }),
                warnings: vec![
                    PrintWarning::EdgeOff { piece: PieceId(2) },
                    PrintWarning::SeamOff {
                        label: 0,
                        pieces: [PieceId(2), PieceId(3)],
                        diff_mm: 0.75,
                    },
                ],
            }),
            fabric: Some(FabricView::Need {
                length_mm: 1359.5,
                folded_mm: 1359.5,
                width_mm: 1400.0,
                interfacing_mm: None,
            }),
            sewing: vec![
                SewingStepView {
                    kind: SewingStepKind::Seam,
                    label: 0,
                    count: 1,
                    opening: None,
                    closure: None,
                    place: None,
                    bias: None,
                    elastic: None,
                },
                SewingStepView {
                    kind: SewingStepKind::Hem,
                    label: 0,
                    count: 0,
                    opening: None,
                    closure: None,
                    place: None,
                    bias: None,
                    elastic: None,
                },
            ],
            closed_around: false,
            entry: None,
            closures: Vec::new(),
            closure_edges: Vec::new(),
            closure_marks: Vec::new(),
            slits: Vec::new(),
            slit_edges: Vec::new(),
            slit_marks: Vec::new(),
            waist: Vec::new(),
            bands: Vec::new(),
            band_edges: Vec::new(),
            extras: Vec::new(),
            band_notches: Vec::new(),
            faceable: Vec::new(),
            facings: Vec::new(),
            facing_edges: Vec::new(),
            collarable: Vec::new(),
            collars: Vec::new(),
            collar_edges: Vec::new(),
            cuffable: Vec::new(),
            cuffs: Vec::new(),
            cuff_edges: Vec::new(),
            elastics: Vec::new(),
            elastic_edges: Vec::new(),
            pockets: Vec::new(),
            pocket_edges: Vec::new(),
            pocket_marks: Vec::new(),
            laps: Vec::new(),
            spare_openings: Vec::new(),
            flies: Vec::new(),
            flounces: Vec::new(),
            flounce_edges: Vec::new(),
        }
    }

    /// The same table with a waistband.
    fn banded_view() -> PatternView {
        let mut view = PatternView {
            bands: vec![BandView {
                curve: CurveId(4),
                height_mm: 40.0,
                problem: None,
                label: 1,
                ring_mm: 720.5,
                overlap_mm: 30.0,
                better_shaped: false,
            }],
            band_edges: vec![BandEdgeView {
                band: 0,
                piece: PieceId(2),
                edge: 0,
            }],
            extras: vec![ExtraPieceView {
                kind: ExtraKind::Waistband,
                band: 0,
                part: 0,
                parts: 1,
                name: "Cinturino, tagliare 1 + rinforzo".into(),
                label: 1,
                at_mm: [300.0, 0.0],
                len_mm: 750.5,
                height_mm: 40.0,
                outline: Span {
                    offset: 9,
                    count: 5,
                },
                cut_line: Span {
                    offset: 14,
                    count: 5,
                },
                fold: Span {
                    offset: 19,
                    count: 2,
                },
                grain: Span {
                    offset: 21,
                    count: 2,
                },
                notches: Span::default(),
                letter_mm: [90.0, 385.25],
            }],
            band_notches: vec![BandNotchView {
                extra: 0,
                along_mm: 180.0,
                at_mm: [90.0, 580.5],
                corner: false,
                mark: BandMarkView::Seam { label: 0 },
                origins: [
                    BandOriginView {
                        piece: PieceId(2),
                        edge: 0,
                        mirrored: true,
                        along_mm: 180.0,
                    },
                    BandOriginView {
                        piece: PieceId(3),
                        edge: 1,
                        mirrored: false,
                        along_mm: 0.0,
                    },
                ],
            }],
            ..pattern_view()
        };
        let pages = view.pages.as_mut().expect("the sheets");
        pages.extras.push(SheetExtraView {
            extra: 0,
            at_mm: [5.0, 300.0],
            turned: true,
        });
        view
    }

    const DRAPE_LOST: DrapeView = DrapeView {
        state: DrapeState::Unavailable {
            reason: DrapeUnavailable::DeviceLost,
        },
        flounce_left_out: None,
    };

    // A fixture with every section of the protocol spelled out.
    #[allow(clippy::too_many_lines)]
    fn full_update() -> UiUpdate {
        UiUpdate {
            revision: 7,
            events: vec![
                Event::HistoryRepaired {},
                Event::CommandRejected {
                    reason: RejectReason::Malformed,
                    detail: "x".into(),
                    print: None,
                    document: None,
                    sizes: None,
                },
            ],
            history: Some(HistoryView {
                can_undo: true,
                can_redo: false,
                undo_label: Some(EditLabel::SetMeasurement {
                    key: Measurement::Hips,
                }),
                redo_label: None,
                step: 3,
                loaded: 1,
            }),
            avatar: Some(AvatarView {
                sizes: vec![38, 40, 42],
                size: Some(40),
                ease_mm: 10.0,
                ease_gain_mm: [62.5, 63.0, 63.25],
                ease_reaches: [true; 3],
                waist_held: false,
                bust_held: false,
                ..AvatarView::of(&Measurements::default())
            }),
            lines: Some(LinesView {
                curves: vec![CurveView {
                    id: CurveId(4),
                    kind: CurveKind::Geodesic,
                    node_count: 3,
                    closed: true,
                    length_mm: 612.5,
                    stale: false,
                    problem: Some(CurveProblem::SelfContact),
                    drop_mm: 500.0,
                    fan_deg: Some(45.0),
                    inner_cut_mm: Some(32.5),
                }],
                symmetry: true,
                right_half: false,
            }),
            pieces: Some(PiecesView {
                pieces: vec![
                    PieceView {
                        id: PieceId(2),
                        name: "Davanti".into(),
                        label: String::new(),
                        copies: Copies::MirroredPair,
                        cut: PieceCut::Pair,
                        color: 0x0012_34ab,
                        status: PieceStatus::Ok,
                        area_mm2: 61_250.5,
                    },
                    PieceView {
                        id: PieceId(3),
                        name: String::new(),
                        label: String::new(),
                        copies: Copies::One,
                        cut: PieceCut::One,
                        color: 0x00ff_0000,
                        status: PieceStatus::Twin { of: PieceId(2) },
                        area_mm2: 0.0,
                    },
                ],
            }),
            pattern: Some(pattern_view()),
            interaction: Some(InteractionView {
                mode: Mode::Lines,
                selection: Some(SelectionView::Curve {
                    id: CurveId(4),
                    kind: CurveKind::Geodesic,
                }),
                hover: HoverKind::Node,
                hover_moves: true,
                snap: Some(SnapKey::Landmark {
                    key: LandmarkKey::BustApexL,
                }),
                gesture_active: true,
                reference_under_pointer: Some(RefLineKey::Hips),
                pulling_cloth: true,
                buttons: None,
                buttons_shut: None,
                losses: None,
                closure: Some(ClosureChip {
                    curve: CurveId::CENTRE_BACK,
                    on: true,
                    label_cm: 22,
                    whole: false,
                    asked_cm: Some(24),
                    place: ClosurePlace::CentreBack,
                    problem: None,
                    note: Some(ClosureNote::Short),
                    held: None,
                    fly: None,
                    opens: None,
                }),
                slit: None,
                pocket: None,
                flounce: None,
                collar: None,
                cuff: None,
                elastic: None,
            }),
            anchors: Some(AnchorsView {
                enabled: true,
                points: vec![AnchorView {
                    key: LandmarkKey::NeckBack,
                    x_px: 12.5,
                    y_px: 40.0,
                    visible: false,
                }],
            }),
            drape: Some(DRAPE_LOST),
            guide: Some(GuideView {
                traced: vec![RefLineKey::Waist, RefLineKey::SideL],
                closed_zones: 2,
                pieces: 1,
                printable: false,
                missing: Some(PrintMissing {
                    why: PrintMissingWhy::Blocked {
                        why: NotPrintable::HemRefused {
                            curve: CurveId(4),
                            piece: PieceId(2),
                        },
                    },
                    piece: Some(PieceId(2)),
                    curve: Some(CurveId(4)),
                }),
                hem_dropped: true,
                centre_seams: 1,
                snug: None,
            }),
            sizes: Some(SizesView {
                running: true,
                checks: vec![SizeCheck {
                    size: 38,
                    state: SizeState::Warn,
                    worst_seam_mm: 0.25,
                    seam_off: true,
                    closure_short: false,
                    apart: Vec::new(),
                }],
            }),
            sketch: Some(SketchView {
                state: SketchState::Refused,
                attempt: 2,
                problems: vec![SketchProblem::Tight {
                    at: crate::sketch::SketchPlace {
                        list: crate::sketch::SketchList::Pieces,
                        index: 1,
                    },
                    pct: 14.5,
                }],
                feedback: "tight".into(),
                reason: None,
                shown: false,
                discardable: true,
                preview_gesture: Some(GestureId(1)),
            }),
            perf: Some(PerfView {
                enabled: true,
                frame_cpu_ms: 1.5,
                passes: vec![PassTimingView {
                    label: "triangle".into(),
                    gpu_ms: 0.25,
                }],
            }),
            system: Some(SystemView {
                adapter_name: "Apple M3".into(),
                backend: "metal".into(),
                timestamp_query: true,
                gpu_status: GpuStatus::DeviceLost,
                max_texture_dimension_2d: 8192,
            }),
        }
    }

    fn as_ref(u: &UiUpdate) -> UiUpdateRef<'_> {
        UiUpdateRef {
            revision: u.revision,
            events: &u.events,
            history: u.history.as_ref(),
            avatar: u.avatar.as_ref(),
            lines: u.lines.as_ref(),
            pieces: u.pieces.as_ref(),
            pattern: u.pattern.as_ref(),
            interaction: u.interaction.as_ref(),
            anchors: u.anchors.as_ref(),
            drape: u.drape.as_ref(),
            guide: u.guide.as_ref(),
            sizes: u.sizes.as_ref(),
            sketch: u.sketch.as_ref(),
            perf: u.perf.as_ref(),
            system: u.system.as_ref(),
        }
    }

    #[test]
    fn borrowed_twin_writes_the_same_json() {
        let full = full_update();
        let partial = UiUpdate {
            revision: 8,
            events: Vec::new(),
            avatar: full.avatar.clone(),
            interaction: full.interaction,
            ..UiUpdate::default()
        };
        for u in [full, partial, UiUpdate::default()] {
            let owned = serde_json::to_string(&u).unwrap();
            let borrowed = serde_json::to_string(&as_ref(&u)).unwrap();
            assert_eq!(owned, borrowed);
            assert_eq!(serde_json::from_str::<UiUpdate>(&borrowed).unwrap(), u);
        }
    }

    #[test]
    fn absent_sections_are_omitted() {
        let json = serde_json::to_string(&UiUpdate::default()).unwrap();
        assert_eq!(json, r#"{"revision":0,"events":[]}"#);
    }

    #[test]
    fn json_shape() {
        let json = serde_json::to_string(&full_update()).unwrap();
        for part in [
            r#""history":{"canUndo":true,"canRedo":false,"undoLabel":{"type":"setMeasurement","key":"hips"},"redoLabel":null,"step":3,"loaded":1}"#,
            r#"{"key":"armLength","valueMm":460.0,"minMm":400.0,"maxMm":560.0,"actualMm":460.0,"reached":true}"#,
            r#""sizes":[38,40,42],"size":40,"form":1.0,"easeMm":10.0,"easeMaxMm":20.0,"easeGainMm":[62.5,63.0,63.25],"easeReaches":[true,true,true],"waistHeld":false,"bustHeld":false,"fabric":"tela"}"#,
            r#""lines":{"curves":[{"id":4,"kind":"geodesic","nodeCount":3,"closed":true,"lengthMm":612.5,"stale":false,"problem":"selfContact","dropMm":500.0,"fanDeg":45.0,"innerCutMm":32.5}],"symmetry":true}"#,
            r#""pieces":{"pieces":[{"id":2,"name":"Davanti","copies":"mirroredPair","cut":"pair","color":1193131,"status":{"type":"ok"},"areaMm2":61250.5},{"id":3,"name":"","copies":"one","cut":"one","color":16711680,"status":{"type":"twin","of":2},"areaMm2":0.0}]}"#,
            r#""pattern":{"revision":3,"tableMm":[600.0,640.0],"pieces":[{"id":2,"atMm":[20.0,20.0],"stale":true,"issue":"edgeOff","tightPct":1.5,"loosePct":0.25,"outline":{"offset":0,"count":3},"edges":[{"curve":4,"kind":"seam","span":{"offset":0,"count":3},"lenMm":250.25,"allowanceMm":15.0,"dropMm":0.0,"hem":false,"centre":null,"spread":1.5,"turnDeg":22.5,"gather":{"fromMm":250.25,"toMm":166.75,"ease":false},"asked":{"type":"ratio","ratio":1.5},"gathered":false,"wheelDeg":0.0,"opens":true}],"cutLine":{"offset":3,"count":4},"notches":{"offset":0,"count":0},"grain":{"offset":7,"count":2},"unfolded":{"offset":0,"count":0},"copies":"mirroredPair","refused":{"type":"hemCrossing","curve":4,"piece":3}}],"seams":[{"label":0,"kind":"join","sides":[{"piece":2,"edge":0},{"piece":3,"edge":1}],"diffMm":0.75,"sewnMm":[166.75,167.5]}],"pages":{"paper":"a4","sizeMm":[562.0,552.0],"rows":2,"cols":3,"sheets":[{"row":0,"col":1,"minMm":[184.0,0.0],"maxMm":[378.0,281.0]}],"pieces":[{"id":2,"atMm":[5.0,5.0],"turned":false}],"blocked":{"type":"overlap","piece":2},"warnings":[{"type":"edgeOff","piece":2},{"type":"seamOff","label":0,"pieces":[2,3],"diffMm":0.75}],"pdf":{"sheets":1,"instructions":2}},"fabric":{"type":"need","lengthMm":1359.5,"foldedMm":1359.5,"widthMm":1400.0},"sewing":[{"kind":"seam","label":0,"count":1},{"kind":"hem","label":0,"count":0}],"closedAround":false}"#,
            r#""interaction":{"mode":"lines","selection":{"type":"curve","id":4,"kind":"geodesic"},"hover":"node","hoverMoves":true,"snap":{"type":"landmark","key":"bustApexL"},"gestureActive":true,"referenceUnderPointer":"hips","pullingCloth":true,"closure":{"curve":4294967294,"on":true,"labelCm":22,"whole":false,"askedCm":24,"place":"centreBack","problem":null,"note":"short","held":null}}"#,
            r#""anchors":{"enabled":true,"points":[{"key":"neckBack","xPx":12.5,"yPx":40.0,"visible":false}]}"#,
            r#""guide":{"traced":["waist","sideL"],"closedZones":2,"pieces":1,"printable":false,"missing":{"why":{"type":"blocked","why":{"type":"hemRefused","curve":4,"piece":2}},"piece":2,"curve":4},"hemDropped":true,"centreSeams":1,"snug":null}"#,
            r#""sizes":{"running":true,"checks":[{"size":38,"state":"warn","worstSeamMm":0.25,"seamOff":true}]}"#,
            r#""sketch":{"state":"refused","attempt":2,"problems":[{"type":"tight","at":{"list":"pieces","index":1},"pct":14.5}],"feedback":"tight","reason":null,"shown":false,"discardable":true,"previewGesture":1}"#,
            r#""perf":{"enabled":true,"frameCpuMs":1.5,"passes":[{"label":"triangle","gpuMs":0.25}]}"#,
            r#""system":{"adapterName":"Apple M3","backend":"metal","timestampQuery":true,"gpuStatus":"deviceLost","maxTextureDimension2d":8192}"#,
        ] {
            assert!(json.contains(part), "{part} not in {json}");
        }
    }

    /// The facings add keys and change none; without any there is no key of theirs.
    #[test]
    fn facings_json_shape() {
        let bare = serde_json::to_string(&pattern_view()).unwrap();
        for key in ["faceable", "facings", "facingEdges", "interfacingMm"] {
            assert!(!bare.contains(&format!("\"{key}\"")), "{key} in {bare}");
        }
        let mut view = pattern_view();
        view.faceable = vec![CurveId(4)];
        view.facings = vec![FacingView {
            curve: CurveId(4),
            width_mm: 60.0,
            problem: None,
            label: 2,
            at: Some(EntryPlace::Neckline),
            ring_mm: 610.5,
            turned: true,
        }];
        view.facing_edges = vec![BandEdgeView {
            band: 0,
            piece: PieceId(2),
            edge: 1,
        }];
        let json = serde_json::to_string(&view).unwrap();
        let part = r#""closedAround":false,"faceable":[4],"facings":[{"curve":4,"widthMm":60.0,"problem":null,"label":2,"at":"neckline","ringMm":610.5,"turned":true}],"facingEdges":[{"band":0,"piece":2,"edge":1}]}"#;
        assert!(json.contains(part), "{part} not in {json}");
        assert_eq!(serde_json::from_str::<PatternView>(&json).unwrap(), view);
    }

    /// So do the collars and the cuffs.
    #[test]
    fn collars_json_shape() {
        let bare = serde_json::to_string(&full_update()).unwrap();
        assert!(!bare.contains("collar") && !bare.contains("cuff"), "{bare}");
        let mut view = pattern_view();
        view.collarable = vec![CurveId(4)];
        view.collars = vec![CollarView {
            curve: CurveId(4),
            problem: None,
            labels: [2, 3],
            sewn_mm: 426.5,
            lap_mm: 15.0,
        }];
        let edge = BandEdgeView {
            band: 0,
            piece: PieceId(2),
            edge: 1,
        };
        view.collar_edges = vec![edge];
        view.cuffable = vec![CurveId(9)];
        view.cuffs = vec![CuffView {
            curve: CurveId(9),
            height_mm: 60.0,
            len_mm: 185.5,
            opens_mm: Some(80.0),
            opens_seam: Some(1),
            pair: true,
            problem: None,
            label: 4,
        }];
        view.cuff_edges = vec![edge];
        let json = serde_json::to_string(&view).unwrap();
        let part = r#""closedAround":false,"collarable":[4],"collars":[{"curve":4,"problem":null,"labels":[2,3],"sewnMm":426.5,"lapMm":15.0}],"collarEdges":[{"band":0,"piece":2,"edge":1}],"cuffable":[9],"cuffs":[{"curve":9,"heightMm":60.0,"lenMm":185.5,"opensMm":80.0,"opensSeam":1,"pair":true,"problem":null,"label":4}],"cuffEdges":[{"band":0,"piece":2,"edge":1}]}"#;
        assert!(json.contains(part), "{part} not in {json}");
        assert_eq!(serde_json::from_str::<PatternView>(&json).unwrap(), view);
        let chip = CollarChip {
            curve: CurveId(4),
            adds_buttons: true,
            problem: Some(CollarProblem::NotFront),
            zip_mm: None,
        };
        assert_eq!(
            serde_json::to_string(&chip).unwrap(),
            r#"{"curve":4,"addsButtons":true,"problem":"notFront","zipMm":null}"#
        );
    }

    /// The waistbands add keys and change none; without any there is no key of theirs.
    #[test]
    fn bands_json_shape() {
        let bare = serde_json::to_string(&pattern_view()).unwrap();
        for key in ["bands", "bandEdges", "extras", "bandNotches"] {
            assert!(!bare.contains(&format!("\"{key}\"")), "{key} in {bare}");
        }
        let view = banded_view();
        let json = serde_json::to_string(&view).unwrap();
        for part in [
            r#""extras":[{"extra":0,"atMm":[5.0,300.0],"turned":true}],"pdf":{"sheets":1,"instructions":2}}"#,
            r#""closedAround":false,"bands":[{"curve":4,"heightMm":40.0,"problem":null,"label":1,"ringMm":720.5,"overlapMm":30.0,"betterShaped":false}],"bandEdges":[{"band":0,"piece":2,"edge":0}],"extras":[{"kind":"waistband","band":0,"part":0,"parts":1,"name":"Cinturino, tagliare 1 + rinforzo","label":1,"atMm":[300.0,0.0],"lenMm":750.5,"heightMm":40.0,"outline":{"offset":9,"count":5},"cutLine":{"offset":14,"count":5},"fold":{"offset":19,"count":2},"grain":{"offset":21,"count":2},"notches":{"offset":0,"count":0},"letterMm":[90.0,385.25]}]"#,
            r#""bandNotches":[{"extra":0,"alongMm":180.0,"atMm":[90.0,580.5],"corner":false,"mark":{"type":"seam","label":0},"origins":[{"piece":2,"edge":0,"mirrored":true,"alongMm":180.0},{"piece":3,"edge":1,"mirrored":false,"alongMm":0.0}]}]}"#,
        ] {
            assert!(json.contains(part), "{part} not in {json}");
        }
        assert_eq!(serde_json::from_str::<PatternView>(&json).unwrap(), view);
        assert_eq!(
            serde_json::from_str::<PatternView>(&bare).unwrap(),
            pattern_view()
        );
    }

    #[test]
    fn avatar_refresh_in_place() {
        let mut m = Measurements::default();
        let mut view = AvatarView::of(&m);
        assert_eq!(view.measurements.len(), Measurement::COUNT);
        let mut values = [0.0; Measurement::COUNT];
        for (key, v) in m.iter() {
            values[key.index()] = v;
        }
        values[Measurement::Waist.index()] = 750.0;
        m = Measurements::from_array(values).unwrap();
        let ptr = view.measurements.as_ptr();
        view.refresh(&m);
        assert_eq!(view.measurements.as_ptr(), ptr);
        assert_eq!(
            view.measurements[Measurement::Waist.index()].value_mm,
            750.0
        );
        assert_eq!(
            view.measurements[Measurement::Waist.index()].key,
            Measurement::Waist
        );
    }

    #[test]
    fn measured_values_replace_the_requested_ones() {
        let mut view = AvatarView::of(&Measurements::default());
        view.set_measured(|key| match key {
            Measurement::Waist => (701.5, false),
            Measurement::Hips => (f64::NAN, true),
            _ => (key.spec().initial_mm + 1.0, true),
        });
        let waist = view.measurements[Measurement::Waist.index()];
        assert_eq!((waist.actual_mm, waist.reached), (701.5, false));
        let hips = view.measurements[Measurement::Hips.index()];
        assert_eq!((hips.actual_mm, hips.reached), (hips.value_mm, false));
        assert!(
            serde_json::to_string(&view)
                .unwrap()
                .contains("\"reached\":false")
        );
    }

    #[test]
    fn small_view_shapes() {
        let empty = InteractionView::default();
        assert_eq!(
            serde_json::to_string(&empty).unwrap(),
            r#"{"mode":"body","selection":null,"hover":"none","hoverMoves":false,"snap":null,"gestureActive":false,"referenceUnderPointer":null,"pullingCloth":false}"#
        );
        for (snap, json) in [
            (SnapKey::Node {}, r#"{"type":"node"}"#),
            (SnapKey::Curve {}, r#"{"type":"curve"}"#),
            (SnapKey::Tight {}, r#"{"type":"tight"}"#),
            (
                SnapKey::RefLine {
                    key: RefLineKey::CenterFront,
                },
                r#"{"type":"refLine","key":"centerFront"}"#,
            ),
        ] {
            assert_eq!(serde_json::to_string(&snap).unwrap(), json);
            assert_eq!(serde_json::from_str::<SnapKey>(json).unwrap(), snap);
        }
        assert_eq!(
            serde_json::to_string(&SelectionView::Node { id: NodeId(2) }).unwrap(),
            r#"{"type":"node","id":2}"#
        );
        assert_eq!(
            serde_json::to_string(&SelectionView::Piece { id: PieceId(5) }).unwrap(),
            r#"{"type":"piece","id":5}"#
        );
        for (hover, json) in [(HoverKind::Region, "region"), (HoverKind::Piece, "piece")] {
            assert_eq!(
                serde_json::to_string(&hover).unwrap(),
                format!("\"{json}\"")
            );
        }
        for (status, json) in [
            (PieceStatus::Ok, r#"{"type":"ok"}"#),
            (PieceStatus::Waiting, r#"{"type":"waiting"}"#),
            (
                PieceStatus::Twin { of: PieceId(1) },
                r#"{"type":"twin","of":1}"#,
            ),
            (PieceStatus::NotWearable, r#"{"type":"notWearable"}"#),
            (PieceStatus::NotDisk, r#"{"type":"notDisk"}"#),
        ] {
            assert_eq!(serde_json::to_string(&status).unwrap(), json);
            assert_eq!(serde_json::from_str::<PieceStatus>(json).unwrap(), status);
        }
        for (problem, json) in [
            (CurveProblem::SelfContact, r#""selfContact""#),
            (CurveProblem::Overlap, r#""overlap""#),
            (CurveProblem::Unsplittable, r#""unsplittable""#),
        ] {
            assert_eq!(serde_json::to_string(&problem).unwrap(), json);
        }
    }

    #[test]
    fn pieces_view_follows_the_document() {
        use crate::edit::Edit;
        use crate::lines::Anchor;

        let mut doc = crate::doc::Document::default();
        let seed = Anchor {
            face: 3,
            u: 0.25,
            v: 0.25,
        };
        for id in [4, 7] {
            doc.apply(&Edit::AddPiece {
                id: PieceId(id),
                seed,
                name: String::new().into(),
            })
            .unwrap();
        }
        let mut view = PiecesView::default();
        assert!(view.refresh(
            &doc.pieces,
            &doc.mirrored,
            false,
            mou_io::lang::Lang::It,
            |_| (PieceStatus::Waiting, 0.0)
        ));
        assert_eq!(
            view.pieces[1],
            PieceView {
                id: PieceId(7),
                name: String::new(),
                label: String::new(),
                copies: Copies::One,
                cut: PieceCut::One,
                color: PieceId(7).color(),
                status: PieceStatus::Waiting,
                area_mm2: 0.0,
            }
        );
        let ptr = view.pieces.as_ptr();
        assert!(!view.refresh(
            &doc.pieces,
            &doc.mirrored,
            false,
            mou_io::lang::Lang::It,
            |_| (PieceStatus::Waiting, 0.0)
        ));
        let status = |id: PieceId| {
            if id == PieceId(7) {
                (PieceStatus::Twin { of: PieceId(4) }, f64::NAN)
            } else {
                (PieceStatus::Ok, 1234.5)
            }
        };
        assert!(view.refresh(
            &doc.pieces,
            &doc.mirrored,
            false,
            mou_io::lang::Lang::It,
            status
        ));
        assert_eq!(view.pieces[0].area_mm2, 1234.5);
        assert_eq!(view.pieces[1].area_mm2, 0.0, "NaN is sent as 0");
        assert!(!view.refresh(
            &doc.pieces,
            &doc.mirrored,
            false,
            mou_io::lang::Lang::It,
            status
        ));
        doc.apply(&Edit::SetPieceName {
            id: PieceId(4),
            name: "Dietro".into(),
        })
        .unwrap();
        assert!(view.refresh(
            &doc.pieces,
            &doc.mirrored,
            false,
            mou_io::lang::Lang::It,
            status
        ));
        assert_eq!(view.pieces[0].name, "Dietro");
        doc.apply(&Edit::RemovePiece { id: PieceId(4) }).unwrap();
        assert!(view.refresh(
            &doc.pieces,
            &doc.mirrored,
            false,
            mou_io::lang::Lang::It,
            status
        ));
        assert_eq!(view.pieces.len(), 1);
        assert_eq!(view.pieces[0].id, PieceId(7));
        assert_eq!(view.pieces.as_ptr(), ptr, "refreshed in place");
    }

    #[test]
    fn lines_view_follows_the_document() {
        use crate::edit::Edit;
        use crate::lines::Anchor;

        let mut doc = crate::doc::Document::default();
        let at = Anchor {
            face: 0,
            u: 0.25,
            v: 0.25,
        };
        for id in 0..3 {
            doc.apply(&Edit::AddNode { id: NodeId(id), at }).unwrap();
        }
        doc.apply(&Edit::AddCurve {
            id: CurveId(5),
            kind: CurveKind::Spline,
            nodes: vec![NodeId(0), NodeId(1), NodeId(2), NodeId(0)],
        })
        .unwrap();
        let asset = mou_mesh::body::BodyAsset::decode(
            crate::assets::base_body(mou_mesh::body::BODY_FEMALE_V1).unwrap(),
        )
        .unwrap();
        let body = crate::scene::BodyScene::new(asset);
        let mut curves = CurveScene::new(body.topology());
        // Not evaluated yet: stale, no length.
        let mut view = LinesView::of(&doc.lines, &curves);
        assert_eq!(
            view.curves,
            [CurveView {
                id: CurveId(5),
                kind: CurveKind::Spline,
                node_count: 3,
                closed: true,
                length_mm: 0.0,
                stale: true,
                problem: None,
                drop_mm: 0.0,
                fan_deg: None,
                inner_cut_mm: None,
            }]
        );
        let ptr = view.curves.as_ptr();
        assert!(
            !view.refresh(&doc.lines, &curves, |_| None, |_| HemView::NONE, |_| None),
            "nothing changed"
        );
        curves.update(&doc.lines, &body, None, 4.0, None);
        assert!(view.refresh(&doc.lines, &curves, |_| None, |_| HemView::NONE, |_| None));
        // Three nodes at one point: a loop collapsed to a point, of length 0.
        assert!(!view.curves[0].stale);
        assert_eq!(view.curves[0].length_mm, 0.0);
        doc.apply(&Edit::SetCurveKind {
            id: CurveId(5),
            kind: CurveKind::Geodesic,
        })
        .unwrap();
        assert!(view.refresh(&doc.lines, &curves, |_| None, |_| HemView::NONE, |_| None));
        assert_eq!(view.curves.as_ptr(), ptr, "refreshed in place");
        assert_eq!(view.curves[0].kind, CurveKind::Geodesic);
        // A problem from the piece scene is a change.
        assert!(view.refresh(
            &doc.lines,
            &curves,
            |_| Some(CurveProblem::SelfContact),
            |_| HemView::NONE,
            |_| None
        ));
        assert_eq!(view.curves[0].problem, Some(CurveProblem::SelfContact));
        assert!(!view.refresh(
            &doc.lines,
            &curves,
            |_| Some(CurveProblem::SelfContact),
            |_| HemView::NONE,
            |_| None
        ));
        // So is a cut into a piece; a length that is not finite says nothing.
        assert!(view.refresh(
            &doc.lines,
            &curves,
            |_| Some(CurveProblem::SelfContact),
            |_| HemView::NONE,
            |_| Some(25.0)
        ));
        assert_eq!(view.curves[0].inner_cut_mm, Some(25.0));
        assert!(view.refresh(
            &doc.lines,
            &curves,
            |_| Some(CurveProblem::SelfContact),
            |_| HemView::NONE,
            |_| Some(f64::NAN)
        ));
        assert_eq!(view.curves[0].inner_cut_mm, None);
    }

    #[test]
    fn ts_declarations() {
        let cfg = ts_rs::Config::new();
        let decl = UiUpdate::decl(&cfg);
        assert!(decl.contains("history?: HistoryView"), "{decl}");
        assert!(decl.contains("lines?: LinesView"), "{decl}");
        assert!(decl.contains("pieces?: PiecesView"), "{decl}");
        assert!(decl.contains("pattern?: PatternView"), "{decl}");
        let pattern = PatternView::decl(&cfg);
        assert!(pattern.contains("tableMm: [number, number]"), "{pattern}");
        assert!(pattern.contains("seams: Array<SeamView>"), "{pattern}");
        let refusal = PatternRefusal::decl(&cfg);
        assert!(
            refusal.contains("\"type\": \"hemCrossing\", curve: CurveId"),
            "{refusal}"
        );
        let seam = SeamView::decl(&cfg);
        assert!(seam.contains("diffMm: number | null"), "{seam}");
        assert!(
            refusal.contains("\"type\": \"spreadRefused\", curve: CurveId, piece: PieceId"),
            "{refusal}"
        );
        assert!(
            seam.contains("sides: [SeamSideView, SeamSideView]"),
            "{seam}"
        );
        let status = PieceStatus::decl(&cfg);
        assert!(status.contains("\"type\": \"twin\""), "{status}");
        assert_eq!(PieceId::inline(&cfg), "number");
        assert!(!status.contains("bigint"), "{status}");
        assert!(decl.contains("interaction?: InteractionView"), "{decl}");
        assert!(decl.contains("anchors?: AnchorsView"), "{decl}");
        assert!(decl.contains("guide?: GuideView"), "{decl}");
        assert!(!decl.contains("bigint"), "{decl}");
    }
}
