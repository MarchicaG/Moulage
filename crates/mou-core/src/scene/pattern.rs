//! The pattern: the pieces of the body flattened, outlined and laid out on the table (D35,
//! D37, D39, D40).
//!
//! Chain, for every piece whose status is `Ok` ([`PieceScene::status`]):
//! `mou_pattern::piece::extract` from its region of the cut, its positions on the current
//! body, a [`FlattenJob`], `mou_pattern::outline::outline`; then the finish (M2-T25): the
//! outline lengthened by the hem drops of the document (`mou_pattern::hem`), then opened
//! where the document asks for it (`mou_pattern::spread`, M3-T24), the seams and notches of
//! all the opened pieces (`mou_pattern::seams`), the cut line with the margins of the
//! document and the notches drawn on it (`mou_pattern::allowance`); then
//! `mou_pattern::sheet::table_boxes` on the boxes of the cut lines, and the `pattern`
//! section of the protocol with its geometry buffer ([`PatternScene::view`],
//! [`PatternScene::geometry`]).
//!
//! # When
//!
//! Only while someone looks at the table (D39): [`PatternInput::active`], the pattern mode. Drawing lines or making pieces costs nothing more than before; the table keeps
//! what it showed last, and is brought up to date when it is looked at again.
//!
//! # What is compared (D39)
//!
//! The inputs of a piece, exactly: its mesh ([`PieceMesh::same_shape`], and the stretches of
//! its rim, [`same_rim`]) and the positions of its vertices on the body, bit for bit. The
//! mesh is extracted again only when the cut or the region of the piece changed
//! ([`PieceScene::revision`] and [`PieceScene::cuts`] say when); the positions only at a new
//! body. A piece whose inputs are those of its last flattening is not flattened again: a line
//! dragged on the front leaves the back alone.
//!
//! # The finish (D37, D39)
//!
//! Each step remembers its inputs and runs again only when they differ, exactly:
//!
//! - **Hem.** Inputs: the outline, which of its edges are free, and the drops of the
//!   document along a hem of the piece, in key order. A drop is a value of the line, and
//!   holds for all its pieces or for none (M2 review G1): taking the lines in key order,
//!   each piece with a hem along the line tries it on its outline lengthened by the lines
//!   before; if one of them would cross itself, no piece takes it ([`decide`]). Those pieces,
//!   and the pieces sewn to them along the seams the drop would prolong, are drawn without
//!   it and say which piece refuses it (`refused`), and the print stops. So the sides of a
//!   seam are lengthened alike, by construction. When any input of any piece changes the
//!   decision is made again for all, but only the pieces whose own inputs changed (outline,
//!   free edges, lines taken) are lengthened anew; nothing is flattened. A hem whose sides
//!   come together, and meet before the drop, is judged on what is cut: the piece opened to
//!   the fan the document asks of the hem, part of which is then done before the drop
//!   (`mou_pattern::fanned`, M7). Only such a piece (`DropsMade::narrow`) has the fan, the legs
//!   and the centres among the inputs of its hem. The legs of the V
//!   darts are not free edges, so never hems: they are found before the hems, from the
//!   seams of the outlines as they are, whenever an outline is written or the pieces are
//!   synced (M2 review 2, N1 and N2; M3-T04b).
//! - **Open** (D51, M3-T24). A node of its own, after the hem, whose key is compared by
//!   value ([`SpreadIn`]): the lengthened outline (its generation), the legs of the V darts
//!   and the kinds of the centres, both read before any hem (rule 5 of the plan M3), and the
//!   openings the document asks of the piece, by line in key order ([`SpreadAsk`]): along a
//!   hem without "Arriccia" the fan of the line (D59, `Edges::fan`), whose ratio is derived
//!   for the piece (`mou_pattern::spread::spread_to_fan`); along any other stretch, and a
//!   hem with "Arriccia", the ratio of `EdgeKey { piece, curve }`. One of the two, never
//!   both: on a hem without "Arriccia" with a fan, a ratio of the edge is ignored; on a hem
//!   with "Arriccia", the fan. An opening is a value of the line, as a drop: taking the
//!   lines in key order, every piece with an opening along the line tries it on its outline
//!   opened by the lines before; if one of them cannot be opened (for a fan: a slit too
//!   short for it, or not without crossing itself; the ratio derived is not held to ×6, M3
//!   review C), no piece is ([`decide_spreads`]), and those pieces say which one refuses it
//!   and why (`spreadRefused`), but never while that one is a preview (`stale`). So is a
//!   line that the piece has as an edge to open and, elsewhere, as a seam with itself, which
//!   never opens: all the stretches of the line on the piece, or none (M4 review G1). A piece
//!   that already has the fan of its line stays closed and shows the fan it has. Which edges are hems, legs, lips or centres is never read on the opened
//!   outline. When any key changes the decision is made again for all, and a piece takes the
//!   outline it opened only if its own key (with the lines taken) changed; a piece whose key
//!   did not change opens a fan again with the ratio it derived last (the same bytes), unless
//!   the lines taken before it on the piece differ. Nothing is flattened: dragging an opening
//!   only opens again.
//! - **Seams.** The table of the whole garment, a few microseconds, at most twice per
//!   update (that of the outlines for the legs, then that of the opened pieces, unless no
//!   drop and no opening is taken and the first is the second): again whenever an opened
//!   piece changes or the pieces are synced with a new cut (the letters follow the arcs of
//!   the cut). Each edge tells its ratio (`SeamInput::fullness`) only if its opening was
//!   taken; the seams compare the lengths as sewn.
//! - **Cut line.** Inputs: the opened piece, the margins of its edges, the centre of the
//!   body on the table, the legs of the V darts and which edges are sewn, to another piece or
//!   to the mirrored copy (a waist with a skirt below is a seam, not a hem, D154; the margin
//!   of a seam is whole up to its ends, D155). Changing a
//!   margin draws again the cut line of that piece only; a piece made or deleted, also that
//!   of the pieces it is sewn to.
//! - **Notches.** Drawn again on a piece whenever its cut line or the seams are.
//! - **Closures** (M8-T09, `scene::closures`). The zips the user chose, read again at every
//!   finish from the closures of the document, the seam table and the opened pieces, between
//!   the seams and the cut lines: a seam with one has a margin of its own
//!   ([`CLOSURE_ALLOWANCE_MM`]) unless the user chose it. One that holds takes the place of
//!   the opening found by itself (D116). Without any in the document nothing runs.
//! - **Bands** (M8-T14, `scene::bands`). The waistbands the user asked for, read again at
//!   every finish after the closures and the opening found by itself (a band starts there),
//!   before the cut lines: a border with one is sewn, not free. Their pieces are cut again only
//!   if a band changed. They come after all the pieces of the body: on the table, on the
//!   sheets, in the fabric, in the geometry. Without any in the document nothing runs.
//! - **Facings** (M8, `scene::facings`). Right after the bands and as them, on the borders they
//!   leave; their pieces come before those of the bands. The garment as worn is the same with
//!   and without them, and so is what the check of the way in says.
//! - **Flounce** (M8, `scene::flounces`). After the facings, on a border neither has: that border is
//!   sewn, with the margin of the flounce. Its rings come right after the pieces of the body.
//!
//! # The centre (D48–D50)
//!
//! With the mirror on ([`PatternInput::mirror`]) an edge of a piece along a centre of the
//! body (the middle line, or a line of the user that runs along it: the cut says so through
//! the sharers of the arc) is what the document says of it, `EdgeKey { piece, curve:
//! CENTRE_FRONT | CENTRE_BACK }`, or its default: on the fold, or the back sewn when the piece
//! touches both centres. The kinds of the edges, the same slice for every step
//! (`mou_pattern`), are inputs:
//!
//! - **of the flattening**, only through the fold: the edges on the fold are kept on one
//!   straight line, which is the grain (`FlatShape::straight`). A centre sewn or open is not
//!   kept straight (a seam with the mirrored copy matches whatever its shape, and the body
//!   has it curved): the outline is turned so that the chord of the centre is the grain
//!   (but on a leg, whose axis is the grain, and by a centre that hooks under the body: D156,
//!   `grain_dir`).
//!   So fold ↔ seam or open flattens the piece again; seam ↔ open does not.
//! - **of the seams**: a centre sewn is a seam of the piece with its copy (`twin`), with its
//!   letter and notches; open, a free edge with its margin. Seam ↔ open finds the seams
//!   again (and draws the notches).
//! - **of the cut line**: the fold has no margin, and the cut line is that of the whole piece
//!   seen on its half; a centre sewn is a seam, one open a free edge (D155). Its errors on the fold are refusals of their own (`notOnFold`).
//! - **of the table**: the other half of a piece on the fold (`unfolded`), from its outline,
//!   and the box of the piece with it. Which edges are free, so which are hems, does not
//!   depend on the kind (rule 5 of the plan M3): a centre is free whatever it is.
//!
//! # The table
//!
//! The pieces are laid out on the boxes of their cut lines, [`TABLE_GAP_MM`] apart, and
//! each one's frame has its origin at the top left of that box ([`PatternPieceView`]). While
//! a margin, a hem or an opening is dragged ([`PatternInput::hold`]) the pieces stay where they were:
//! the outline of a piece does not move under the finger, which would feed back into the
//! value the finger sets. The table is laid out again when the gesture ends.
//!
//! # Warm starts and determinism
//!
//! While some curves are stale (D31) the pieces keep the regions of the previous cut on the
//! new body: same triangles, other positions. Those pieces start from the flattening they had
//! ([`FlattenJob::restart`]), a few steps, at once: the table follows a size slider. That
//! result depends on the history, so it is only a preview, shown `stale`. Once the cut is that
//! of the current lines every piece is flattened from the conformal map: what the table shows,
//! and what will be printed, is a function of the document and the body alone, the same bytes
//! as a new engine computes (rule 3 of the plan; the proptest of `tests/tool_edit.rs`).
//!
//! # Work in each update
//!
//! With a clock the flattening takes at most [`PATTERN_BUDGET_MS`] per update, measured from
//! the start of the update (extraction and outlines count); at least one unit of work is done
//! whatever the clock says. The pieces take turns: the selected one first, then those whose
//! inputs changed last (the ones the user is modifying), then the others one after the other,
//! each resumed where the previous update left it. A piece being flattened shows the outline
//! of the point it reached in this update, or the one it had, and is `stale` until the job is
//! done: first the rigid steps, then the preview (a pattern with a true rim, a couple of
//! milliseconds in), which stays on show while the piece settles to where its darts open as
//! far as they should (M3-T13b: some more milliseconds, a unit at a time), then the pattern.
//! The settling goes on whenever the inputs stay, so also in a pause of a drag. A preview
//! says nothing of its cut line (no refusal while the piece is `stale`): on the way to its
//! pattern it may cross itself for some frames, its darts not open yet; the other half of a
//! piece on the fold comes from its outline, so the piece keeps its place on the table.
//! Without a clock (tests, recipes) everything is done in the same update.
//!
//! On a service engine ([`PatternInput::paced`]) a unit of work starts only if it fits in what
//! is left of the slice, as long as units of its kind took so far per triangle, and a piece is
//! outlined once, when it is done. The clock says in which update a unit is done, never what
//! it gives: the settled table is the same bytes.
//!
//! # Memory
//!
//! Every buffer is kept from one update to the next: the slots of the pieces (a removed piece
//! leaves its slot to the next new one), the jobs, the outlines, the view and the geometry,
//! built in a second copy and swapped. Updates without changes, and with changes once the
//! buffers have grown, allocate nothing of ours; a piece with new triangles makes `faer`
//! analyse its matrices (scostamento 8 del piano M2, `docs/DECISIONS.md`).

mod collars;
mod cuffs;
mod elastics;
mod flounces;
mod fly;
mod laps;
mod losses;
mod pockets;
mod slits;
mod way_in;
mod zip_lines;

use std::fmt::Write as _;

use glam::{DVec2, DVec3};
use mou_io::lang::{Lang, shown_name, unnamed_piece};
use mou_mesh::SurfacePoint;
use mou_mesh::body::zones::FaceZone;
use mou_mesh::body::{PassageWorkspace, TrunkGirths};
use mou_pattern::allowance::{
    AllowanceError, AllowanceWorkspace, Allowances, CutLine, NotchMark, Sewing, Wide, centre_x,
    cut_line_wide, notch_marks_wide,
};
use mou_pattern::band::BandMark;
use mou_pattern::fanned::{HEM_COVER_TOL_MM, drop_hem_covering};
use mou_pattern::flatten::{FlatPiece, FlatShape, FlattenIssue, FlattenJob, FlattenStage};
use mou_pattern::hem::{Cover, HemError, HemWorkspace, copy_piece, hem_edges};
use mou_pattern::lap::lap_mm;
use mou_pattern::outline::{
    CentreKind as OutlineCentre, FoldError, FoldLine, OutlineWorkspace, PatternEdge, PatternPiece,
    outline, unfolded,
};
use mou_pattern::piece::{PieceMesh, PieceWorkspace, RimKind, extract};
use mou_pattern::rings::{RingPiece, Rings, rings};
use mou_pattern::seams::{
    GATHER_MIN_RATIO, Notch, SeamFit, SeamInput, SeamStep, SeamTable, StepKind, seams,
    sewing_order, zip_after,
};
use mou_pattern::sheet::{
    CentreSide, FABRIC_WIDTH_MM, FabricError, FabricLayout, Paper as SheetPaper, PrintCentre,
    PrintGather, PrintPiece, Sheet, SheetError, SheetWorkspace, Turn, fabric_need_either_way,
    layout, table_boxes, table_columns,
};
use mou_pattern::spread::{
    Rigid, SPREAD_MAX, Spread, SpreadError, SpreadWorkspace, base_fan, fan_ratio, spread,
    spread_at, spread_edges, spread_to_fan,
};

use mou_io::pdf::{CentreMark, Edging, EdgingKind, Opening, OpeningMark, strips_to_cut};
use mou_pattern::strips::Strip;

use crate::command::Paper;
use crate::lines::CurveId;
use crate::pieces::{
    CentreKind, Copies, DEFAULT_ALLOWANCE_MM, EdgeKey, Edges, Mirrored, PieceId, Pieces,
};
use crate::refs::{LandmarkKey, RefLineKey};
use crate::scene::bands::{BandBody, BandCut, BandSet, BandWork, BandsInput, GarmentBand, HeldLap};
use crate::scene::body::BodyScene;
use crate::scene::closures::{CLOSURE_ALLOWANCE_MM, ClosureSet, ClosureWork, along_edge, resolve};
use crate::scene::collars::{CollarCut, CollarSet, GarmentCollar, NO_COLLARS};
use crate::scene::cover::{EdgeOnBody, edges_on_body, hem_rate};
use crate::scene::curves::ClockMs;
use crate::scene::elastics::ElasticAt;
use crate::scene::entry::{
    Entry, EntryBody, EntryInput, EntryOpenings, EntryPiece, EntryWork, Place, Silence, Verdict,
    Way, check,
};
use crate::scene::facings::{FacingCut, FacingSet, GarmentFacing, faced_margin};
use crate::scene::flounces::{FlounceCut, FlounceSet, GarmentFlounce, flounced_margin};
use crate::scene::fly::{FlyCut, FlySet};
use crate::scene::laps::{LapFacingCut, LapSet};
use crate::scene::limb_tape::LimbTape;
use crate::scene::pieces::{CENTRE_BACK_BIT, CENTRE_FRONT_BIT, PieceScene};
use crate::scene::pockets::{PocketCut, PocketCuts};
use crate::update::{
    BandEdgeView, BandMarkView, BandNotchView, BandOriginView, BandView, BiasView, ClosureEdgeView,
    ClosureEnd, ClosureMarkView, ClosureNote, ClosurePlace, ClosureView, CollarView, CuffView,
    EntryEdgeView, EntryRemedyPart, EntryRemedyView, EntryView, EntryWay, ExtraKind,
    ExtraPieceView, FabricView, FacingView, FlattenIssueKind, FoldProblem, GatherView, LapView,
    NotPrintable, OpeningView, PagesView, PatternEdgeKind, PatternEdgeView, PatternPieceView,
    PatternRefusal, PatternView, PdfPagesView, PieceStatus, PrintMissing, PrintMissingWhy,
    PrintWarning, SeamKind, SeamSideView, SeamView, SewingStepKind, SewingStepView, SheetExtraView,
    SheetPieceView, SheetView, SizeState, SnugNote, Span, SpreadAsk, SpreadProblem,
};

pub(crate) use elastics::ElasticWay;
pub(crate) use losses::{Put, Tried};
pub(crate) use way_in::TapZip;
pub(crate) use zip_lines::Cutting;
pub use zip_lines::{ZipLine, ZipLines};

/// Most time the flattening takes in one update with a clock, ms (D39).
pub const PATTERN_BUDGET_MS: f64 = 8.0;

// The document and the opening agree on how far an edge can be opened (M3-T23, T24).
const _: () = assert!(crate::pieces::MAX_SPREAD == SPREAD_MAX);

/// Space between the pieces on the table, mm: the gap of the print (D38).
pub const TABLE_GAP_MM: f64 = 15.0;

/// Space between the last row of the garment and the rows of its facings and bags alone, mm: a
/// hem has its handle below it, 34 px of the screen, with a dress as wide as half a laptop.
const EXTRAS_GAP_MM: f64 = 140.0;

/// Units of work of a job between two readings of the clock: a unit is one solve of the
/// system of the piece, some tens of microseconds on the pieces of the reference garments.
/// A unit of the settling (M3-T13b) is a factorisation, some tenths of a millisecond: the job
/// takes one of those per call whatever it is asked for, so the clock is read after each.
const STEPS_PER_READING: u32 = 2;

/// Rigid steps of a job between two readings of the clock in a paced update
/// ([`PatternInput::paced`]): each call publishes the piece, which nobody looks at there.
const PACED_STEPS: u32 = 4;

/// The kinds of units of work of a flattening, by what they cost (native, the largest piece of
/// the one-shoulder dress).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Unit {
    /// The conformal map and the matrices: 2 ms.
    Start,
    /// [`PACED_STEPS`] rigid steps, or the rim made true and the checks: under 0.4 ms.
    Steps,
    /// The first unit of the settling, which analyses its matrix: 1.5 ms.
    FirstSettle,
    /// One more: 0.6 ms.
    Settle,
}

const UNIT_KINDS: usize = 4;

/// The kind of the next unit of work of a job started and not done.
fn next_unit(job: &FlattenJob) -> Unit {
    match (job.stage(), job.stats().settle_units) {
        (FlattenStage::Settling, 0) => Unit::FirstSettle,
        (FlattenStage::Settling, _) => Unit::Settle,
        _ => Unit::Steps,
    }
}

/// Takes the [`next_unit`] of the job; `true` if the job is done.
fn paced_unit(job: &mut FlattenJob, unit: Unit) -> bool {
    if unit == Unit::Steps {
        // Never on into the settling: the first unit of it is a long one.
        job.preview(PACED_STEPS);
        job.is_done()
    } else {
        job.advance(1)
    }
}

/// How long the units of work of a paced update take: it says which of them go in a slice,
/// never what they compute.
struct UnitClock<'a> {
    /// `None`: not a paced update, everything fits and nothing is measured.
    clock: Option<ClockMs>,
    /// When the slice ends.
    end: f64,
    /// The triangles of the piece.
    faces: f64,
    /// Per [`Unit`], ms per triangle so far; not a number before the first.
    per_face: &'a mut [f64; UNIT_KINDS],
}

impl UnitClock<'_> {
    fn now(&self) -> f64 {
        self.clock.map_or(0.0, |now| now())
    }

    /// Whether a unit fits in what is left of the slice; one never measured does not.
    fn fits(&self, unit: Unit) -> bool {
        self.clock
            .is_none_or(|now| now() + self.per_face[unit as usize] * self.faces <= self.end)
    }

    /// A unit that began at `began` is over: the longest counts at once, a shorter one by
    /// halves, so that one interrupted by the system is soon forgotten.
    fn took(&mut self, unit: Unit, began: f64) {
        if self.clock.is_none() {
            return;
        }
        let new = (self.now() - began) / self.faces.max(1.0);
        let pace = &mut self.per_face[unit as usize];
        *pace = if *pace > new {
            f64::midpoint(*pace, new)
        } else {
            new
        };
    }
}

/// A fan of a hem that a piece would refuse ([`PatternScene::fan_refusal`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FanRefusal {
    /// The first piece that refuses it.
    pub piece: PieceId,
    pub why: SpreadProblem,
    /// The widest fan the piece takes along the line, degrees, when it can say
    /// (`mou_pattern::spread::SpreadWorkspace::fan_most`: a slit too short, or a hem too
    /// long for the fan asked); `None` for an outline that would cross itself.
    pub most: Option<f64>,
}

/// The inputs of [`PatternScene::update`].
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent facts of one update, read in one place each"
)]
pub struct PatternInput<'a> {
    pub body: &'a BodyScene,
    pub pieces: &'a PieceScene,
    pub doc_pieces: &'a Pieces,
    /// The settings of the edges: allowances and drops on the table.
    pub doc_edges: &'a Edges,
    /// The pieces cut as a mirrored pair.
    pub doc_mirrored: &'a Mirrored,
    /// Grows whenever the copies of a piece or the settings of the edges change: the table
    /// shows them anew.
    pub settings_revision: u32,
    /// Someone looks at the table: nothing runs otherwise.
    pub active: bool,
    /// The piece the user is looking at: flattened first.
    pub focus: Option<PieceId>,
    /// Caps the work at `budget_ms`; `None`: no cap.
    pub clock: Option<ClockMs>,
    pub budget_ms: f64,
    /// With a clock: a unit of work starts only if, as long as units of its kind took so far,
    /// it fits in what is left of `budget_ms` (the first of the update always), and only the
    /// finished pieces are outlined. For a service engine, whose table nobody sees; the
    /// pattern that comes out is the same.
    pub paced: bool,
    /// A margin, a hem or an opening is being dragged on the table: the pieces stay where
    /// they are.
    pub hold: bool,
    /// The hem drag stopped short: piece and line that refused the drop the finger asked
    /// for (see [`PatternScene::hem_refusal`]).
    pub held: Option<(PieceId, CurveId)>,
    /// The preview of a print on this paper is on: the view carries its sheets
    /// ([`PatternView::pages`]).
    pub print: Option<SheetPaper>,
    /// The mirror reflects (`Engine::mirror_on`, D48): the edges along the centres of the
    /// body are on the fold, sewn to the mirrored copy or open, as `doc_edges` says (D49).
    pub mirror: bool,
    /// The fabric is a knit: what it lets through depends on how much it stretches.
    pub knit: bool,
    /// The language of the names of the pieces the table adds.
    pub lang: Lang,
}

/// "No value" in the `u32` tables.
const NONE: u32 = u32::MAX;

/// What a slot still has to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Todo {
    Idle,
    /// Start the job: from the conformal map, or from the flattening the job has.
    Start {
        warm: bool,
    },
    /// Steps of a job that has started.
    Steps,
}

/// What went wrong with a piece.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Trouble {
    None,
    /// The extraction failed: the piece has no mesh.
    NoMesh,
    /// The start of the job failed: the piece has no flattening.
    NoFlat,
}

/// What [`Slot::sync`] compares against.
struct SyncAt<'a> {
    cut: &'a mou_mesh::cut::CutMesh,
    /// [`PieceScene::cuts`].
    cuts: u64,
    body: &'a BodyScene,
    /// The cut is that of the current lines.
    current: bool,
    syncs: u64,
    /// What the centres of the pieces are ([`Centre::refresh`]).
    pieces: &'a PieceScene,
    edges: &'a Edges,
    mirror: bool,
}

/// The edges of a piece along the centres of the body (D49, D50), per rim arc of its mesh
/// (edge `k` of its outline is rim arc `k`). All empty with the mirror off, and for a piece
/// that touches no centre: everything downstream is then as before.
#[derive(Default)]
struct Centre {
    /// Per rim arc, the centre it runs along (`CurveId::CENTRE_FRONT` or `CENTRE_BACK`, the
    /// line of the arc or one that shares it), or [`NONE`]. Never a lip of a dart, nor an
    /// arc sewn to another piece on the table (one opened with the mirror on may have pieces
    /// on the right half).
    line: Vec<u32>,
    next_line: Vec<u32>,
    /// Per rim arc, its kind (the setting of `EdgeKey { piece, curve: line }` or its default).
    kinds: Vec<Option<OutlineCentre>>,
    next_kinds: Vec<Option<OutlineCentre>>,
    /// Per rim arc, the buttons of its centre, mm across (M8); 0 where there are none.
    buttons: Vec<u8>,
    next_buttons: Vec<u8>,
    /// The same of the arcs that go under the crotch, which take none ([`hooks`]): they are a seam.
    unbuttoned: Vec<u8>,
    next_unbuttoned: Vec<u8>,
    /// The same for the print, with the side.
    print: Vec<Option<PrintCentre>>,
    /// The arcs on the fold, one run in the order of the rim: what the flattening keeps on
    /// one straight line, the grain (D50). The run of the centre front if both centres are
    /// on the fold (the piece is then refused, [`FoldProblem::TwoFolds`]). Without a fold, the
    /// arcs of a buttoned centre, kept as straight (M8).
    straight: Vec<u32>,
    next_straight: Vec<u32>,
    /// Without a fold: the first and the last arc of a centre (the front if the piece has
    /// both), whose chord is the grain (D50).
    chord: Option<[u32; 2]>,
    /// Both centres are on the fold.
    two_folds: bool,
}

impl Centre {
    fn clear(&mut self) {
        self.line.clear();
        self.kinds.clear();
        self.buttons.clear();
        self.unbuttoned.clear();
        self.print.clear();
        self.straight.clear();
        self.chord = None;
        self.two_folds = false;
    }

    /// The centres of piece `id`, whose mesh is `mesh`, as the cut and the document say.
    /// `true` if the kinds (or the arcs they are on) changed. Allocates nothing once the
    /// buffers have grown.
    fn refresh(
        &mut self,
        id: PieceId,
        mesh: &PieceMesh,
        pieces: &PieceScene,
        edges: &Edges,
        mirror: bool,
        body: &BodyScene,
    ) -> bool {
        self.next_line.clear();
        if mirror {
            self.next_line.extend(
                mesh.rim_arcs
                    .iter()
                    .map(|arc| centre_line(mesh, arc, id, pieces)),
            );
        }
        if self.next_line.iter().all(|&c| c == NONE) {
            self.next_line.clear();
        }
        let bits = pieces.centres(id);
        let both = bits == CENTRE_FRONT_BIT | CENTRE_BACK_BIT;
        self.next_kinds.clear();
        self.next_buttons.clear();
        self.next_unbuttoned.clear();
        for (arc, &c) in self.next_line.iter().enumerate() {
            let edge = EdgeKey {
                piece: id,
                curve: CurveId(c),
            };
            let kind = (c != NONE).then(|| edges.centre_kind(edge, both));
            let mm = kind.and_then(CentreKind::button_mm).unwrap_or(0);
            let refused = mm > 0 && hooks(mesh, arc, body);
            let shown = kind.map(outline_kind);
            self.next_kinds
                .push(shown.map(|k| if refused { OutlineCentre::Seam } else { k }));
            self.next_buttons.push(if refused { 0 } else { mm });
            self.next_unbuttoned.push(if refused { mm } else { 0 });
        }
        let changed = self.next_kinds != self.kinds
            || self.next_line != self.line
            || self.next_buttons != self.buttons
            || self.next_unbuttoned != self.unbuttoned;
        if changed {
            std::mem::swap(&mut self.unbuttoned, &mut self.next_unbuttoned);
            std::mem::swap(&mut self.buttons, &mut self.next_buttons);
            std::mem::swap(&mut self.kinds, &mut self.next_kinds);
            std::mem::swap(&mut self.line, &mut self.next_line);
            self.print.clear();
            self.print
                .extend(self.line.iter().zip(&self.kinds).map(|(&c, kind)| {
                    kind.map(|kind| PrintCentre {
                        kind,
                        side: if c == CurveId::CENTRE_FRONT.0 {
                            CentreSide::Front
                        } else {
                            CentreSide::Back
                        },
                    })
                }));
        }
        // The shape of the flattening: the fold kept straight, or the chord of the centre.
        let n = self.kinds.len();
        let fold = |i: usize| self.kinds[i] == Some(OutlineCentre::Fold);
        let front = |i: usize| self.line[i] == CurveId::CENTRE_FRONT.0;
        self.two_folds =
            (0..n).any(|i| fold(i) && front(i)) && (0..n).any(|i| fold(i) && !front(i));
        self.next_straight.clear();
        self.chord = None;
        if let Some((start, len)) = straight_run(&self.line, &self.kinds, &self.buttons) {
            self.next_straight
                .extend((0..len).map(|k| to_u32((start + k) % n)));
        } else if let Some((start, len)) = pick_run(n, |i| self.kinds[i].is_some(), front) {
            self.chord = Some([to_u32(start), to_u32((start + len - 1) % n)]);
        }
        if self.next_straight != self.straight {
            std::mem::swap(&mut self.straight, &mut self.next_straight);
        }
        changed
    }
}

/// The run of arcs laid straight on the table: one alone, the fold before the buttons.
fn straight_run(
    line: &[u32],
    kinds: &[Option<OutlineCentre>],
    buttons: &[u8],
) -> Option<(usize, usize)> {
    let n = kinds.len();
    let front = |i: usize| line[i] == CurveId::CENTRE_FRONT.0;
    let fold = |i: usize| kinds[i] == Some(OutlineCentre::Fold);
    pick_run(n, fold, front).or_else(|| pick_run(n, |i| buttons[i] > 0, front))
}

/// A run of consecutive rim arcs (cyclically) where `is` holds, `(start, len)`: the first
/// that has an arc where `front` holds, or the first; `None` if there is none or every arc is
/// in it (a straight line never goes all the way round).
fn pick_run(
    n: usize,
    is: impl Fn(usize) -> bool,
    front: impl Fn(usize) -> bool,
) -> Option<(usize, usize)> {
    if n == 0 || (0..n).all(&is) {
        return None;
    }
    let run = |start: usize| (0..n).take_while(|&k| is((start + k) % n)).count();
    let starts = (0..n).filter(|&i| is(i) && !is((i + n - 1) % n));
    let mut first = None;
    for start in starts {
        let len = run(start);
        if (0..len).any(|k| front((start + k) % n)) {
            return Some((start, len));
        }
        first = first.or(Some((start, len)));
    }
    first
}

/// Whether rim arc `arc` of `mesh`, along a centre, goes under the crotch ([`HOOK_MM`]). Such a
/// centre turns by a right angle or more, from the belly to between the legs: kept straight on the
/// table, as buttons want it, it folds the piece over itself; and it closes the garment there.
///
/// Read on the neutral body, so that a garment has the same buttons at every size.
fn hooks(mesh: &PieceMesh, arc: usize, body: &BodyScene) -> bool {
    let asset = body.asset();
    let height = |p: &mou_mesh::PathPoint| p.position_f64(&asset.topology, &asset.neutral).y;
    let Some(crotch) = asset.refs.landmark(LandmarkKey::Crotch.to_mesh()) else {
        return false;
    };
    let crotch = f64::from(crotch.position(&asset.topology, &asset.neutral).y);
    mesh.arc_vertices(arc)
        .filter_map(|v| mesh.points.get(v as usize))
        .any(|p| height(p) < crotch + HOOK_MM)
}

/// The centre rim arc `arc` of the piece `id` runs along, or [`NONE`]: see [`Centre::line`].
fn centre_line(
    mesh: &PieceMesh,
    arc: &mou_pattern::piece::RimArc,
    id: PieceId,
    pieces: &PieceScene,
) -> u32 {
    match arc.kind {
        RimKind::Dart => return NONE,
        RimKind::Seam { region } => {
            if pieces
                .region_owner(region)
                .is_some_and(|owner| owner != id && pieces.status(owner).0 == PieceStatus::Ok)
            {
                return NONE;
            }
        }
        RimKind::Free => {}
    }
    let sharers = mesh
        .sharers
        .get(arc.sharers.start as usize..arc.sharers.end as usize)
        .unwrap_or(&[]);
    std::iter::once(arc.curve)
        .chain(sharers.iter().map(|s| s.curve))
        .find(|&c| CurveId(c).is_centre())
        .unwrap_or(NONE)
}

/// The kind of a centre for `mou_pattern`.
const fn outline_kind(kind: CentreKind) -> OutlineCentre {
    match kind {
        CentreKind::Fold => OutlineCentre::Fold,
        CentreKind::Seam => OutlineCentre::Seam,
        // The lap of the buttons is beyond the edge ([`laps`](super::laps)).
        CentreKind::Open | CentreKind::Buttons { .. } => OutlineCentre::Open,
    }
}

/// `kinds` if there is one for each of `edges`, else none (an empty slice: no centre).
fn centre_view<T>(kinds: &[T], edges: usize) -> &[T] {
    if kinds.len() == edges { kinds } else { &[] }
}

/// The centres of the outline shown ([`Centre`] as of when it was written, or later for the
/// same mesh): a piece shown with the outline of a mesh it no longer has keeps the centres
/// that went with it, its fold and its other half among them.
#[derive(Clone, Default)]
struct ShownCentre {
    kinds: Vec<Option<OutlineCentre>>,
    buttons: Vec<u8>,
    unbuttoned: Vec<u8>,
    line: Vec<u32>,
    print: Vec<Option<PrintCentre>>,
}

impl ShownCentre {
    /// Takes `centre`; `true` if that changed anything. No allocation once grown.
    fn take(&mut self, centre: &Centre) -> bool {
        let changed = self.kinds != centre.kinds
            || self.line != centre.line
            || self.buttons != centre.buttons
            || self.unbuttoned != centre.unbuttoned;
        if changed {
            self.buttons.clone_from(&centre.buttons);
            self.unbuttoned.clone_from(&centre.unbuttoned);
            self.kinds.clone_from(&centre.kinds);
            self.line.clone_from(&centre.line);
            self.print.clone_from(&centre.print);
        }
        changed
    }

    fn clear(&mut self) {
        self.kinds.clear();
        self.buttons.clear();
        self.unbuttoned.clear();
        self.line.clear();
        self.print.clear();
    }
}

/// The mark of the opening (D116) on slot `i`, if it is there.
fn mark_of(openings: &[Opening], seam_slot: &[u32], i: usize) -> Option<OpeningMark> {
    openings.iter().filter_map(|o| o.mark).find(|m| {
        seam_slot
            .get(m.piece as usize)
            .is_some_and(|&s| s as usize == i)
    })
}

/// Where the sewing starts below an opening on slot `i`, in the frame of the piece: the stops
/// of the closures of the user or, without any, the mark of the opening found by itself.
fn stops_on<'a>(
    (closures, slits, bands): (&'a ClosureSet, &'a ClosureSet, &'a BandSet),
    openings: &[Opening],
    seam_slot: &'a [u32],
    i: usize,
) -> impl Iterator<Item = DVec2> + 'a {
    let found = mark_of(openings, seam_slot, i).filter(|_| !closures.chosen());
    let marks = closures.marks.iter().chain(&slits.marks);
    let chosen = marks.filter_map(move |m| {
        let here = seam_slot
            .get(m.piece as usize)
            .is_some_and(|&s| s as usize == i);
        (m.stop && here).then_some(m.at)
    });
    let cuffs = bands.held_cuffs().filter_map(|c| c.opening.as_ref());
    let cuffs = cuffs.flat_map(|o| o.marks.iter().flatten());
    let cuffs = cuffs.filter_map(move |m| {
        let slot = seam_slot.get(m.piece as usize)?;
        (*slot as usize == i).then_some(m.at)
    });
    found.map(|m| m.at).into_iter().chain(chosen).chain(cuffs)
}

/// The strokes the table draws as notches, two points each: the notches, then the marks of the
/// opening (`stops`, where the sewing starts) as eight short strokes round their place, a
/// circle and not a notch (N1 of M5-2).
fn notch_strokes<'a>(
    marks: &'a [NotchMark],
    stops: impl Iterator<Item = DVec2> + 'a,
) -> impl Iterator<Item = DVec2> + 'a {
    marks.iter().flat_map(|m| [m.from, m.to]).chain(
        stops.flat_map(|at| {
            (0..8).flat_map(move |k| [circle_point(at, k), circle_point(at, k + 1)])
        }),
    )
}

/// The margin of an edge, mm: the one the user chose, or the default, wider along a zip.
fn margin(edges: &Edges, edge: EdgeKey, zip: bool) -> f64 {
    edges.allowance_setting(edge).unwrap_or(if zip {
        CLOSURE_ALLOWANCE_MM
    } else {
        DEFAULT_ALLOWANCE_MM
    })
}

/// Point `k` of eight on the circle of the mark of the opening about `at`, as the table
/// draws it (N1 of the review M5-2): radius 3 mm, the same as on the PDF.
/// No trigonometry: the same bits on every target.
fn circle_point(at: DVec2, k: u32) -> DVec2 {
    const R: f64 = 3.0;
    const S: f64 = std::f64::consts::FRAC_1_SQRT_2;
    const ROUND: [(f64, f64); 8] = [
        (1.0, 0.0),
        (S, S),
        (0.0, 1.0),
        (-S, S),
        (-1.0, 0.0),
        (-S, -S),
        (0.0, -1.0),
        (S, -S),
    ];
    let (x, y) = ROUND[(k % 8) as usize];
    at + DVec2::new(R * x, R * y)
}

/// The side of a seam on the piece, not on its mirrored copy.
fn side_of(seam: &mou_pattern::seams::Seam) -> mou_pattern::seams::SeamSide {
    *seam
        .sides
        .iter()
        .find(|s| !s.twin)
        .unwrap_or(&seam.sides[0])
}

/// How an edge of a centre goes down past the line of the hips ([`CentreEdge::down_to`]).
enum Down {
    /// It starts below.
    Below,
    /// All of it is above: its length, mm.
    Above(f64),
    /// The line crosses it: the length above it, mm; where, in the frame of the piece; the
    /// direction of the edge there in the order of the outline.
    Cross { above: f64, at: DVec2, along: DVec2 },
}

/// An edge of a piece as printed, read for the opening (D116): its points, and the rim vertex
/// each is on the body.
struct CentreEdge<'a> {
    piece: &'a PatternPiece,
    rim: &'a [u32],
    pos: &'a [DVec3],
    line: std::ops::Range<usize>,
}

impl CentreEdge<'_> {
    fn point(&self, q: usize) -> DVec2 {
        self.piece.points.get(q).copied().unwrap_or(DVec2::NAN)
    }

    /// Walks the edge from its upper end down to the line at height `hip_y`. Below the body
    /// (a hem lengthened past it: two points of one vertex) the fabric is taken to hang
    /// straight down. `walk` is a buffer.
    fn down_to(&self, hip_y: f64, walk: &mut Vec<(usize, f64, u32)>) -> Down {
        walk.clear();
        walk.extend(self.heights());
        let downward = walk.first().map(|w| w.1) >= walk.last().map(|w| w.1);
        let count = walk.len();
        let (mut walked, mut height) = (0.0, f64::NAN);
        for k in 0..count.saturating_sub(1) {
            // From the upper end down: `from` above `to`.
            let (upper, lower) = if downward {
                (k, k + 1)
            } else {
                (count - 1 - k, count - 2 - k)
            };
            let ((q_from, y_from, v_from), (q_to, y_to, v_to)) = (walk[upper], walk[lower]);
            let (from, to) = (self.point(q_from), self.point(q_to));
            let len = from.distance(to);
            let y_from = if height.is_nan() { y_from } else { height };
            let y_to = if v_from == v_to { y_from - len } else { y_to };
            height = y_to;
            if y_from < hip_y {
                return Down::Below;
            }
            if y_to < hip_y {
                let share = (y_from - hip_y) / (y_from - y_to);
                return Down::Cross {
                    above: walked + len * share,
                    at: from + (to - from) * share,
                    along: if downward { to - from } else { from - to },
                };
            }
            walked += len;
        }
        if walked > 0.0 {
            Down::Above(walked)
        } else {
            Down::Below
        }
    }

    /// Per point of the edge, in the order of the outline: its index, its height on the body
    /// and its rim vertex; points of no vertex left out.
    fn heights(&self) -> impl Iterator<Item = (usize, f64, u32)> + '_ {
        self.line.clone().filter_map(|q| {
            let at = *self.piece.rim_at.get(q)? as usize % self.rim.len();
            let vertex = *self.rim.get(at)?;
            Some((q, self.pos.get(vertex as usize)?.y, vertex))
        })
    }
}

/// A centre with a point this far above the crotch point or less, mm, hooks under the body, and
/// its chord says nothing of the grain; from [`HOOK_NONE_MM`] up it says all. The hip line, where
/// the skirts end, is 79 mm above the crotch or more, at the nine sizes.
const HOOK_MM: f64 = 20.0;
const HOOK_NONE_MM: f64 = 70.0;

/// A piece that goes `[1]` below the crotch point, mm, is that of a leg and nothing else says its
/// grain; one that goes down to `[0]` is not (briefs, whose two levels would be too near to say an
/// axis). Between the two the grain turns evenly from one to the other, so that dragging a line
/// never makes it jump.
const LEG_MM: [f64; 2] = [40.0, 120.0];

/// Where the axis of a leg is read: the middle of the piece at these fractions of the way from
/// its lowest point to the crotch, just above the hem and at the knee.
const AXIS_AT: [f64; 2] = [0.05, 0.65];

/// How wide the piece is above the hem, as a share of its width at the knee: a leg from
/// `[1]` up, none up to `[0]`, where only a point of the piece hangs over the thigh, as on
/// briefs cut low in front, and its middles say nothing. The trousers and
/// the shorts of `tests/long_garments.rs` have 0.54 or more, such briefs 0.40 or less.
const LEG_WIDE: [f64; 2] = [0.3, 0.5];

/// 0 up to `from`, 1 from `to` on (`from < to`), smooth between them.
fn ramp(x: f64, from: f64, to: f64) -> f64 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// What points up the table on the flattening `flat` of `mesh`, a unit vector (D50, D156);
/// `None` for the up of the flattening itself, which is that of the body.
///
/// - The piece of a leg, one that goes below the crotch point (`crotch_y`) all across: the axis of the leg,
///   from the middle of the piece above its hem to its middle at the knee ([`AXIS_AT`]).
/// - A piece with a centre sewn or open, its rim arcs `chord`: the chord of the centre; but the
///   up of the body if the centre hooks under it.
/// - Any other: the up of the body.
///
/// Each gives way to the next by a weight ([`ramp`]) of the heights on the body, all continuous
/// in where the lines are. A piece with an edge on the fold is not to be asked: the fold is its
/// grain. No trigonometry and nothing allocated.
fn grain_dir(
    mesh: &PieceMesh,
    pos: &[DVec3],
    flat: &FlatPiece,
    chord: Option<[u32; 2]>,
    crotch_y: f64,
) -> Option<DVec2> {
    let low = pos.iter().fold(f64::MAX, |low, p| low.min(p.y));
    let leg = ramp(crotch_y - low, LEG_MM[0], LEG_MM[1]);
    let axis = if leg > 0.0 {
        leg_axis(mesh, pos, flat, low, crotch_y)
    } else {
        None
    };
    let leg = leg * axis.map_or(0.0, |(_, wide)| wide);
    let trunk = if leg >= 1.0 {
        None
    } else {
        chord.and_then(|chord| {
            let hook = 1.0 - ramp(run_low(mesh, pos, chord)? - crotch_y, HOOK_MM, HOOK_NONE_MM);
            let u = chord_dir(mesh, pos, flat, chord)?;
            // To the bit the chord, where nothing hooks.
            toward(Some(u), DVec2::Y, hook)
        })
    };
    match axis {
        Some((axis, _)) => toward(trunk, axis, leg),
        None => trunk,
    }
}

/// The unit vector `share` of the way from `from` (`None`: up) to `to`; `from` as it is for 0.
fn toward(from: Option<DVec2>, to: DVec2, share: f64) -> Option<DVec2> {
    if share <= 0.0 {
        return from;
    }
    let d = from.unwrap_or(DVec2::Y) * (1.0 - share) + to * share;
    let u = d / d.length();
    if u.is_finite() { Some(u) } else { from }
}

/// The lowest height on the body of the rim along the arcs `chord` (first and last of a run).
fn run_low(mesh: &PieceMesh, pos: &[DVec3], chord: [u32; 2]) -> Option<f64> {
    let (rim, arcs) = (&mesh.rim, mesh.rim_arcs.len());
    let first = mesh.rim_arcs.get(chord[0] as usize)?;
    let last = mesh.rim_arcs.get(chord[1] as usize)?;
    if rim.is_empty() || arcs == 0 {
        return None;
    }
    let mut at = first.rim.start as usize % rim.len();
    let end = last.rim.end as usize % rim.len();
    let mut low = pos.get(rim[at] as usize)?.y;
    for _ in 0..rim.len() {
        if at == end {
            break;
        }
        at = (at + 1) % rim.len();
        low = low.min(pos.get(rim[at] as usize)?.y);
    }
    Some(low)
}

/// The axis of the leg a piece covers, up, on its flattening, and how much of a leg its width
/// says it is, 0 to 1 ([`LEG_WIDE`]): see [`grain_dir`].
fn leg_axis(
    mesh: &PieceMesh,
    pos: &[DVec3],
    flat: &FlatPiece,
    low: f64,
    crotch_y: f64,
) -> Option<(DVec2, f64)> {
    let [hem, knee] = AXIS_AT.map(|at| level_middle(mesh, pos, flat, low + at * (crotch_y - low)));
    let ((hem, hem_mm), (knee, knee_mm)) = (hem?, knee?);
    let d = knee - hem;
    let u = d / d.length();
    let wide = ramp(hem_mm / knee_mm, LEG_WIDE[0], LEG_WIDE[1]);
    u.is_finite().then_some((u, wide))
}

/// The middle, on the flattening, of the line the level `y` of the body draws on the piece:
/// the mean of its points, by length; and that length, mm. `None` if the level does not cross the piece.
fn level_middle(mesh: &PieceMesh, pos: &[DVec3], flat: &FlatPiece, y: f64) -> Option<(DVec2, f64)> {
    let (mut sum, mut length) = (DVec2::ZERO, 0.0);
    for tri in mesh.topo.indices().as_chunks::<3>().0 {
        let mut ends = [DVec2::ZERO; 2];
        let mut n = 0;
        for k in 0..3 {
            let (a, b) = (tri[k] as usize, tri[(k + 1) % 3] as usize);
            let (ya, yb) = (pos.get(a)?.y - y, pos.get(b)?.y - y);
            // A vertex on the level is above it: each triangle is crossed on two edges or none.
            if (ya < 0.0) != (yb < 0.0) && n < 2 {
                let (pa, pb) = (*flat.uv.get(a)?, *flat.uv.get(b)?);
                ends[n] = pa + (pb - pa) * (ya / (ya - yb));
                n += 1;
            }
        }
        if n == 2 {
            let len = ends[0].distance(ends[1]);
            sum += (ends[0] + ends[1]) * (0.5 * len);
            length += len;
        }
    }
    let middle = sum / length;
    middle.is_finite().then_some((middle, length))
}

/// The unit vector from the lower end to the upper end (on the body) of the chord of rim arcs
/// `chord` of `mesh` in the flattening `flat`, if it has a length: what the grain follows on
/// a piece with a centre sewn or open (D50).
fn chord_dir(mesh: &PieceMesh, pos: &[DVec3], flat: &FlatPiece, chord: [u32; 2]) -> Option<DVec2> {
    let rim = &mesh.rim;
    let (first, last) = (
        mesh.rim_arcs.get(chord[0] as usize)?,
        mesh.rim_arcs.get(chord[1] as usize)?,
    );
    let a = *rim.get(first.rim.start as usize)? as usize;
    let b = *rim.get(last.rim.end as usize % rim.len().max(1))? as usize;
    let (low, high) = if pos.get(a)?.y <= pos.get(b)?.y {
        (a, b)
    } else {
        (b, a)
    };
    let d = *flat.uv.get(high)? - *flat.uv.get(low)?;
    let u = d / d.length();
    u.is_finite().then_some(u)
}

/// The barycentric coordinates of `p` in the triangle `a b c`, of its projection on the plane
/// of the triangle; `None` for a triangle with no area.
fn barycentric(point: DVec3, corners: [DVec3; 3]) -> Option<[f64; 3]> {
    let [a, b, c] = corners;
    let (v0, v1, v2) = (b - a, c - a, point - a);
    let (d00, d01, d11) = (v0.dot(v0), v0.dot(v1), v1.dot(v1));
    let (d20, d21) = (v2.dot(v0), v2.dot(v1));
    let den = d00 * d11 - d01 * d01;
    if den.is_nan() || den <= 0.0 {
        return None;
    }
    let second = (d11 * d20 - d01 * d21) / den;
    let third = (d00 * d21 - d01 * d20) / den;
    Some([1.0 - second - third, second, third])
}

/// Turns `uv` about the origin so that the unit vector `u` points up the table. The
/// flattening has y up (the outline flips it, `max v − v`), so up is `(0, 1)` here:
/// `(x, y) ↦ (u.y x − u.x y, u.x x + u.y y)`. No trigonometry, so the same bits on every
/// target that rounds the same products.
fn turn_up(uv: &mut [DVec2], u: DVec2) {
    for p in uv {
        *p = DVec2::new(u.y * p.x - u.x * p.y, u.x * p.x + u.y * p.y);
    }
}

/// Writes the outline of `slot` from its flattening, turned to its grain ([`grain_dir`]), and
/// notes the mesh it goes with.
fn write_outline(slot: &mut Slot, ws: &mut OutlineWorkspace) {
    let flat = slot.job.flat();
    slot.grain = if slot.job_straight.is_empty() {
        grain_dir(&slot.mesh, &slot.pos, flat, slot.job_chord, slot.crotch_y)
    } else {
        None
    };
    let flat = match slot.grain {
        Some(u) => {
            slot.turned.clone_from(flat);
            turn_up(&mut slot.turned.uv, u);
            &slot.turned
        }
        None => flat,
    };
    outline(&slot.mesh, flat, ws, &mut slot.outline);
    slot.outline_mesh = slot.mesh_gen;
    slot.shown.take(&slot.centre);
}

/// One piece on the table: its inputs, its job, and what is shown of it.
struct Slot {
    id: PieceId,
    /// Cut number and region the mesh was extracted from.
    from: Option<(u64, u32)>,
    mesh: PieceMesh,
    next: PieceMesh,
    trouble: Trouble,
    /// Positions of the vertices of `mesh` on the body of revision `pos_body`.
    pos: Vec<DVec3>,
    next_pos: Vec<DVec3>,
    pos_body: Option<u32>,
    /// The garment of the piece, whose surface its positions are on
    /// ([`BodyScene::garment_at`] of its seed): 0 but for garments apart.
    garment: u32,
    /// The height of the crotch point of that body, mm ([`grain_dir`]).
    crotch_y: f64,
    job: FlattenJob,
    /// The job was started on a mesh with the triangles of `mesh`: a warm start may use it.
    job_fits: bool,
    todo: Todo,
    /// The job is, or will be once done, a flattening from the conformal map of the inputs
    /// in the slot: not a warm preview.
    canonical: bool,
    /// The sync when the inputs last changed.
    touched: u64,

    outline: PatternPiece,
    /// Grows whenever `mesh` takes another shape; the value it had when `outline` was made.
    mesh_gen: u64,
    outline_mesh: u64,
    /// The centres of the piece (D49), per rim arc of `mesh`, and those of the outline shown.
    centre: Centre,
    shown: ShownCentre,
    /// [`Centre::straight`] and [`Centre::chord`] as of the last start of the job: what its
    /// flattening keeps straight, and what the outline turns the grain to.
    job_straight: Vec<u32>,
    job_chord: Option<[u32; 2]>,
    /// The flattening turned to its grain, when that is not its up, and by what `outline` was
    /// turned ([`grain_dir`]).
    turned: FlatPiece,
    grain: Option<DVec2>,
    /// Grows whenever `outline` is written: what the finish compares.
    outline_gen: u64,
    /// Cut number of the mesh `outline` was made from.
    outline_cut: u64,
    kinds: Vec<PatternEdgeKind>,
    issue: Option<FlattenIssueKind>,
    tight_pct: f32,
    loose_pct: f32,

    /// Starts of the job, and how many of them warm.
    flattens: u64,
    warm: u64,

    /// What comes after the outline.
    fin: Finish,
}

/// What the drops of a piece took besides the drops (M7, `mou_pattern::fanned`).
#[derive(Default)]
struct DropsMade {
    /// The lines before whose drop the piece was opened, to have its fan, with the turn,
    /// degrees, in key order.
    opened: Vec<(u32, f64)>,
    /// Whether some drop, taken or refused, depends on the fan of its hem.
    narrow: bool,
    /// Whether the sides were continued further apart for some drop, to cover the body
    /// ([`super::cover`]).
    covered: bool,
}

impl DropsMade {
    fn clear(&mut self) {
        self.opened.clear();
        self.narrow = false;
        self.covered = false;
    }
}

/// The finish of a piece (D37, M2-T25): its outline lengthened, its cut line, its notches.
/// See the [module docs](self).
struct Finish {
    /// Per edge of the outline: nothing is sewn to it. Never a lip of a dart.
    free: Vec<bool>,
    next_free: Vec<bool>,
    /// Per edge of the outline: on the fold of the fabric. A hem that ends on a fold goes on
    /// beyond it, turned over (`drop_hem_folded`, M3 review M1).
    on_fold: Vec<bool>,
    next_on_fold: Vec<bool>,
    /// Per edge of the outline: a hem, which a drop lengthens (`mou_pattern::hem::hem_edges`,
    /// on the outline before any drop).
    hems: Vec<bool>,
    /// The drops of the document along a hem of the piece, in key order, as last compared:
    /// the inputs of the decision.
    drops: Vec<(u32, f64)>,
    next_drops: Vec<(u32, f64)>,
    /// The drops `hemmed` was made with, in key order: `drops` but those refused.
    applied: Vec<(u32, f64)>,
    next_applied: Vec<(u32, f64)>,
    /// The fans asked of the hems the drops are along, in key order, as last compared. They
    /// are inputs of the decision only on a `narrow` piece (M7).
    fans: Vec<(u32, f64)>,
    next_fans: Vec<(u32, f64)>,
    /// What the last decision found of the piece ([`DropsMade`]), and what [`decide`] finds,
    /// also for the check of a drag.
    made: DropsMade,
    next_made: DropsMade,
    /// The legs and centres `made` was found with, read only if it is `narrow`.
    made_legs: Vec<[u32; 2]>,
    made_centre: Vec<Option<OutlineCentre>>,
    /// The outline lengthened by the drops taken so far, and the next try: the buffers of
    /// [`decide`].
    work: PatternPiece,
    spare: PatternPiece,
    /// The `outline_gen` of the outline `hemmed` and `hems` were made from.
    hemmed_from: Option<u64>,
    /// Grows whenever `free` (and with it `hems`) is made again: a new outline, or other
    /// edges free on the same one (a piece made or removed on the other side of a seam, the
    /// legs of a V found).
    free_gen: u64,
    /// The `free_gen` `hemmed` was made with.
    hemmed_free: u64,
    /// The outline lengthened: what the table shows and the print prints.
    hemmed: PatternPiece,
    /// Grows whenever `hemmed` is written.
    hemmed_gen: u64,
    /// The first line, in key order, whose drop is refused and that concerns the piece (a
    /// hem of it along the line, or a seam the drop would prolong), with the piece that
    /// refuses it.
    hem_refused: Option<(CurveId, PieceId)>,
    /// The openings the document asks of the piece (D51, D59), by line in key order, as last
    /// compared: the fan of a line along a hem of the piece without "Arriccia", the ratio of
    /// `EdgeKey { piece, curve }` (not 1) elsewhere. See the [module docs](self).
    spreads: Vec<(u32, SpreadAsk)>,
    next_spreads: Vec<(u32, SpreadAsk)>,
    /// What the last decision of the openings read of the piece: the key of its node.
    decided: SpreadIn<SpreadAsk>,
    /// The last comparison of `decided` found it unchanged: the ratios of the lines taken by
    /// the last decision (`last_taken`) still hold for the outline they were taken on.
    kept: bool,
    /// The outline opened so far and the next try: the buffers of [`decide_spreads`].
    open_work: PatternPiece,
    open_spare: PatternPiece,
    /// What the last decision opened: the lines taken, `(curve, ratio)` in key order (for a
    /// fan, the ratio derived), and the turn and the fan of each
    /// ([`Spread::turn_deg`], [`Spread::fan_deg`]); the opening of the line being tried.
    taken: Vec<(u32, f64)>,
    taken_turns: Vec<[f64; 2]>,
    pending: Option<(f64, Spread)>,
    /// The lines of a fan the last decision took that leave the piece closed, as it already
    /// has that fan or more (M3 review C, M2), with the fan it has, degrees, in key order;
    /// the fan of the line being tried.
    base_fans: Vec<(u32, f64)>,
    pending_base: Option<f64>,
    /// The lines taken by the decision before: the cache of the ratios derived for the fans.
    last_taken: Vec<(u32, f64)>,
    /// Fans derived (`spread_to_fan`) since the slot was given to its piece: what the tests
    /// of the cache count.
    fans_derived: u64,
    /// What `opened` was made from: `hemmed`, legs and centres, and the lines taken.
    opened_in: SpreadIn<f64>,
    /// `hemmed` opened by the lines taken: what the table shows and the print prints.
    opened: PatternPiece,
    /// Grows whenever `opened` is written.
    opened_gen: u64,
    /// Per edge of `opened`: the ratio it is opened by and, degrees, the fan of the piece for
    /// a hem, the turn of its line otherwise (as [`PatternEdgeView::turn_deg`]); both empty
    /// when nothing is opened (the seams are then told nothing, as before).
    fullness: Vec<f64>,
    turns: Vec<f64>,
    /// Per edge, scratch: whether a line opens it (`spread_edges`).
    opens: Vec<bool>,
    /// The first line, in key order, whose opening is refused and that the piece has an
    /// opening along, with the piece that refuses it, unless that one is a preview, and why.
    spread_refused: Option<(CurveId, PieceId, SpreadProblem)>,
    /// `mou_pattern::allowance::centre_x` of the outline.
    centre_x: f64,
    /// Per edge of the outline: where it is on the body; empty for a sleeve ([`super::cover`]).
    on_body: Vec<EdgeOnBody>,
    /// The darts drawn as a V of the piece, sewn leg to leg: per dart the edge of `hemmed`
    /// the outline enters the wedge along and the one it leaves it along
    /// (`SeamTable::legs_of`, M2 review). From the seams of the last finish.
    legs: Vec<[u32; 2]>,
    next_legs: Vec<[u32; 2]>,
    /// Grows whenever `legs` changes.
    legs_gen: u64,
    /// Per edge of `opened`: on the line of a closure that holds (M8-T09); empty if none is.
    zip: Vec<bool>,
    /// The stretches of `opened` with the margin of a slit (M8).
    wide: Vec<Wide>,
    next_wide: Vec<Wide>,
    /// Per edge of `opened`: a band is sewn to it (M8-T14); empty if none is.
    banded: Vec<bool>,
    /// The same of the facings alone: those edges have a margin ([`faced_margin`]).
    faced: Vec<bool>,
    /// The same of the flounce alone: those have its margin ([`flounced_margin`]).
    flounced: Vec<bool>,
    /// Per edge of `opened`: the least margin, mm, of a hem with an elastic in it, 0 without; empty if
    /// there is none.
    turned: Vec<f64>,
    /// The lines whose edges an elastic holds, with how much it opens them ([`elastics`]).
    elastic: Vec<(u32, f64)>,
    /// Those of them that open the piece above the crotch alone.
    rise: elastics::Rise,
    /// Per edge of `opened`: its margin, 0 on the lips of darts and on the legs of a V.
    widths: Vec<f64>,
    next_widths: Vec<f64>,
    /// Per edge of `opened`: on the fold (D49).
    folds: Vec<bool>,
    next_folds: Vec<bool>,
    /// Per edge of `opened`: nothing is sewn to it, neither another piece nor the mirrored
    /// copy (`Sewing::free`). Unlike `free`, a centre sewn is not.
    raw: Vec<bool>,
    next_raw: Vec<bool>,
    /// Per edge of `opened`: a buttoned centre with a lap (M8), which has no margin of its own;
    /// empty if none is.
    lapped: Vec<bool>,
    /// The cut line without the laps, of a piece that has one: `cut` is then made from it by
    /// [`laps`]. And whether the last cut line was made there.
    plain: CutLine,
    made_plain: bool,
    /// `opened_gen`, the bits of `centre_x` and `legs_gen` the cut line was made for.
    cut_from: Option<(u64, u64, u64)>,
    cut: CutLine,
    cut_error: Option<AllowanceError>,
    /// The fold of the piece, made with the cut line, and the seam line of its other half
    /// (`mou_pattern::outline::unfolded`): empty without a fold, or when the piece cannot lie
    /// on it.
    fold: Option<FoldLine>,
    unfolded: Vec<DVec2>,
    /// The notches on the cut line, in the frame of the piece.
    marks: Vec<NotchMark>,
    /// Lengthenings and cut lines made since the slot was given to its piece.
    hems_made: u64,
    cuts_made: u64,
}

impl Finish {
    /// What the document asks of the opening along `curve`, as last compared.
    fn ask(&self, curve: u32) -> Option<SpreadAsk> {
        self.spreads
            .binary_search_by_key(&curve, |s| s.0)
            .ok()
            .map(|i| self.spreads[i].1)
    }

    fn new() -> Self {
        Self {
            free: Vec::new(),
            next_free: Vec::new(),
            on_fold: Vec::new(),
            next_on_fold: Vec::new(),
            hems: Vec::new(),
            drops: Vec::new(),
            next_drops: Vec::new(),
            applied: Vec::new(),
            next_applied: Vec::new(),
            fans: Vec::new(),
            next_fans: Vec::new(),
            made: DropsMade::default(),
            next_made: DropsMade::default(),
            made_legs: Vec::new(),
            made_centre: Vec::new(),
            work: PatternPiece::new(),
            spare: PatternPiece::new(),
            hemmed_from: None,
            free_gen: 0,
            hemmed_free: u64::MAX,
            hemmed: PatternPiece::new(),
            hemmed_gen: 0,
            hem_refused: None,
            spreads: Vec::new(),
            next_spreads: Vec::new(),
            decided: SpreadIn::default(),
            kept: false,
            open_work: PatternPiece::new(),
            open_spare: PatternPiece::new(),
            taken: Vec::new(),
            taken_turns: Vec::new(),
            pending: None,
            base_fans: Vec::new(),
            pending_base: None,
            last_taken: Vec::new(),
            fans_derived: 0,
            opened_in: SpreadIn::default(),
            opened: PatternPiece::new(),
            opened_gen: 0,
            fullness: Vec::new(),
            turns: Vec::new(),
            opens: Vec::new(),
            spread_refused: None,
            centre_x: f64::NAN,
            on_body: Vec::new(),
            legs: Vec::new(),
            next_legs: Vec::new(),
            legs_gen: 0,
            zip: Vec::new(),
            wide: Vec::new(),
            next_wide: Vec::new(),
            banded: Vec::new(),
            faced: Vec::new(),
            turned: Vec::new(),
            flounced: Vec::new(),
            elastic: Vec::new(),
            rise: elastics::Rise::default(),
            widths: Vec::new(),
            next_widths: Vec::new(),
            folds: Vec::new(),
            next_folds: Vec::new(),
            raw: Vec::new(),
            next_raw: Vec::new(),
            lapped: Vec::new(),
            plain: CutLine::new(),
            made_plain: false,
            cut_from: None,
            cut: CutLine::new(),
            cut_error: None,
            fold: None,
            unfolded: Vec::new(),
            marks: Vec::new(),
            hems_made: 0,
            cuts_made: 0,
        }
    }

    /// For another piece, the buffers kept.
    fn reset(&mut self) {
        self.free.clear();
        self.on_fold.clear();
        self.hems.clear();
        self.drops.clear();
        self.applied.clear();
        self.fans.clear();
        self.made.clear();
        self.made_legs.clear();
        self.made_centre.clear();
        self.work.clear();
        self.spare.clear();
        self.hemmed_from = None;
        self.free_gen += 1;
        self.hemmed_free = u64::MAX;
        self.hemmed.clear();
        self.hemmed_gen = 0;
        self.hem_refused = None;
        self.spreads.clear();
        self.decided.clear();
        self.kept = false;
        self.open_work.clear();
        self.open_spare.clear();
        self.taken.clear();
        self.taken_turns.clear();
        self.pending = None;
        self.base_fans.clear();
        self.pending_base = None;
        self.last_taken.clear();
        self.fans_derived = 0;
        self.opened_in.clear();
        self.opened.clear();
        self.opened_gen += 1;
        self.fullness.clear();
        self.turns.clear();
        self.spread_refused = None;
        self.centre_x = f64::NAN;
        self.legs.clear();
        self.legs_gen += 1;
        self.zip.clear();
        self.banded.clear();
        self.faced.clear();
        self.flounced.clear();
        self.turned.clear();
        self.elastic.clear();
        self.rise.clear();
        self.widths.clear();
        self.folds.clear();
        self.raw.clear();
        self.lapped.clear();
        self.plain.clear();
        self.made_plain = false;
        self.cut_from = None;
        self.cut.clear();
        self.cut_error = None;
        self.fold = None;
        self.unfolded.clear();
        self.marks.clear();
        self.hems_made = 0;
        self.cuts_made = 0;
    }

    /// The box the piece takes on the table, in its frame: that of the cut line, or of the
    /// outline without one; on the fold, with its mirror image (the other half is drawn
    /// there, D48); `None` for a piece not flattened.
    fn room(&self) -> Option<[DVec2; 2]> {
        let [lo, hi] = if !self.cut.is_empty() {
            self.cut.bbox
        } else if !self.opened.is_empty() {
            self.opened.bbox
        } else {
            return None;
        };
        let Some(fold) = self.fold else {
            return Some([lo, hi]);
        };
        let corners = [lo, DVec2::new(hi.x, lo.y), hi, DVec2::new(lo.x, hi.y)];
        Some(corners.iter().fold([lo, hi], |[a, b], &c| {
            let m = fold.mirror(c);
            [a.min(m), b.max(m)]
        }))
    }
}

/// The key of the node that opens a piece (D51, M3-T24), compared by value: the
/// lengthened outline (by its generation, which grows at every write and starts again only
/// with the key cleared), the legs of its V darts and the kinds of its centres (read before
/// any hem, rule 5 of the plan M3), and the openings along its lines: what is asked of them
/// ([`SpreadAsk`]) for the decision, the ratios taken for the opened outline.
struct SpreadIn<T> {
    hemmed: Option<u64>,
    rise: elastics::Rise,
    legs: Vec<[u32; 2]>,
    centre: Vec<Option<OutlineCentre>>,
    lines: Vec<(u32, T)>,
}

impl<T> Default for SpreadIn<T> {
    fn default() -> Self {
        Self {
            hemmed: None,
            rise: elastics::Rise::default(),
            legs: Vec::new(),
            centre: Vec::new(),
            lines: Vec::new(),
        }
    }
}

/// A value of a key compared to the bit.
trait SameBits: Copy {
    fn same_bits(self, other: Self) -> bool;
}

impl SameBits for f64 {
    fn same_bits(self, other: Self) -> bool {
        self.to_bits() == other.to_bits()
    }
}

impl SameBits for SpreadAsk {
    fn same_bits(self, other: Self) -> bool {
        match (self, other) {
            (Self::Ratio { ratio: a }, Self::Ratio { ratio: b })
            | (Self::Fan { deg: a }, Self::Fan { deg: b }) => a.to_bits() == b.to_bits(),
            _ => false,
        }
    }
}

/// Whether two lists of values by line are the same, to the bit.
fn same_lines<T: SameBits>(a: &[(u32, T)], b: &[(u32, T)]) -> bool {
    a.len() == b.len()
        && a.iter()
            .zip(b)
            .all(|(x, y)| x.0 == y.0 && x.1.same_bits(y.1))
}

impl<T: SameBits> SpreadIn<T> {
    /// Takes these inputs; `true` if any differs from those it had. No allocation once grown.
    fn take(
        &mut self,
        hemmed: u64,
        legs: &[[u32; 2]],
        centre: &[Option<OutlineCentre>],
        rise: &elastics::Rise,
        lines: &[(u32, T)],
    ) -> bool {
        let same = self.hemmed == Some(hemmed)
            && self.rise == *rise
            && self.legs == legs
            && self.centre == centre
            && same_lines(&self.lines, lines);
        if !same {
            self.hemmed = Some(hemmed);
            self.legs.clear();
            self.legs.extend_from_slice(legs);
            self.rise.clone_from(rise);
            self.centre.clear();
            self.centre.extend_from_slice(centre);
            self.lines.clear();
            self.lines.extend_from_slice(lines);
        }
        !same
    }

    fn clear(&mut self) {
        self.hemmed = None;
        self.legs.clear();
        self.rise.clear();
        self.centre.clear();
        self.lines.clear();
    }
}

/// What the finish of the scene makes again at its next run, whatever it compares: one flag
/// per step, set apart.
#[allow(clippy::struct_excessive_bools)]
struct Redo {
    /// The seams: the pieces were synced with a cut, or a lengthened outline changed.
    seams: bool,
    /// The decision of the drops: the pieces on the table changed.
    hem: bool,
    /// The legs of the V darts, from the seams of the outlines before the hems: an outline
    /// was written, or the pieces were synced (M3-T04b).
    legs: bool,
    /// The decision of the openings: the pieces on the table changed.
    spread: bool,
}

/// The buffers the finishes share.
struct FinishWs {
    hem: HemWorkspace,
    allowance: AllowanceWorkspace,
    spread: SpreadWorkspace,
    /// The lines with an opening on some piece, in key order.
    spread_lines: Vec<u32>,
    /// A piece opened to try a ratio ([`PatternScene::spread_trial`]).
    trial: PatternPiece,
    /// The trunk of the body of revision `trunk_for`: what a hem let down has to cover.
    trunk: TrunkGirths,
    next_trunk: TrunkGirths,
    trunk_for: Option<u32>,
    passage: PassageWorkspace,
    /// Per edge of the piece being lengthened, whether it may go on in another direction.
    moves: Vec<bool>,
}

impl FinishWs {
    /// Measures the trunk of `body`, if it is another than the last time; `true` if what the hems
    /// have to cover is not what it was.
    fn read_trunk(&mut self, body: &BodyScene) -> bool {
        let revision = body.revision();
        if self.trunk_for == Some(revision) {
            return false;
        }
        self.trunk_for = Some(revision);
        let next = &mut self.next_trunk;
        next.measure(body.asset(), body.skin_positions(), &mut self.passage);
        let changed = self.trunk != *next;
        std::mem::swap(&mut self.trunk, &mut self.next_trunk);
        changed
    }
}

impl Slot {
    fn new(id: PieceId) -> Self {
        Self {
            id,
            from: None,
            mesh: PieceMesh::new(),
            next: PieceMesh::new(),
            trouble: Trouble::None,
            pos: Vec::new(),
            next_pos: Vec::new(),
            pos_body: None,
            garment: 0,
            crotch_y: 0.0,
            job: FlattenJob::new(),
            job_fits: false,
            todo: Todo::Idle,
            canonical: false,
            touched: 0,
            outline: PatternPiece::new(),
            mesh_gen: 0,
            outline_mesh: u64::MAX,
            centre: Centre::default(),
            shown: ShownCentre::default(),
            job_straight: Vec::new(),
            job_chord: None,
            grain: None,
            turned: FlatPiece::default(),
            outline_gen: 0,
            outline_cut: u64::MAX,
            kinds: Vec::new(),
            issue: None,
            tight_pct: 0.0,
            loose_pct: 0.0,
            flattens: 0,
            warm: 0,
            fin: Finish::new(),
        }
    }

    /// The slot of another piece, its buffers kept.
    fn reuse(&mut self, id: PieceId) {
        self.id = id;
        self.from = None;
        self.trouble = Trouble::None;
        self.pos_body = None;
        self.job_fits = false;
        self.todo = Todo::Idle;
        self.canonical = false;
        self.outline.clear();
        self.mesh_gen += 1;
        self.outline_mesh = u64::MAX;
        self.centre.clear();
        self.shown.clear();
        self.job_straight.clear();
        self.job_chord = None;
        self.outline_cut = u64::MAX;
        self.kinds.clear();
        self.issue = None;
        self.tight_pct = 0.0;
        self.loose_pct = 0.0;
        self.flattens = 0;
        self.warm = 0;
        self.outline_gen += 1;
        self.fin.reset();
    }

    /// Compares the inputs of the piece, region `region` of the cut, with those of its last
    /// flattening and decides the work. `true` if what is shown may change.
    fn sync(&mut self, at: &SyncAt<'_>, region: u32, ws: &mut PieceWorkspace) -> bool {
        let mut mesh_changed = false;
        if self.from != Some((at.cuts, region)) {
            let had = self.from.is_some() && self.trouble != Trouble::NoMesh;
            self.from = Some((at.cuts, region));
            match extract(at.cut, region, ws, &mut self.next) {
                Ok(()) => {
                    let same =
                        had && self.mesh.same_shape(&self.next) && same_rim(&self.mesh, &self.next);
                    std::mem::swap(&mut self.mesh, &mut self.next);
                    if self.trouble == Trouble::NoMesh {
                        self.trouble = Trouble::None;
                    }
                    if same {
                        // The same piece from another cut: only the indices into the cut
                        // change.
                        for (edge, arc) in self.outline.edges.iter_mut().zip(&self.mesh.rim_arcs) {
                            edge.arc = arc.arc;
                            edge.kind = arc.kind;
                        }
                        if self.outline_cut != u64::MAX {
                            self.outline_cut = at.cuts;
                        }
                    } else {
                        mesh_changed = true;
                        self.mesh_gen += 1;
                        self.job_fits = false;
                    }
                }
                Err(err) => {
                    tracing::warn!(%err, piece = self.id.0, "the region of the piece has no mesh");
                    self.trouble = Trouble::NoMesh;
                    self.mesh_gen += 1;
                    mesh_changed = true;
                }
            }
        }
        if self.trouble == Trouble::NoMesh {
            self.todo = Todo::Idle;
            self.canonical = true;
            let shown = !self.outline.is_empty() || self.issue != Some(FlattenIssueKind::Failed);
            if !self.outline.is_empty() {
                self.outline_gen += 1;
            }
            self.outline.clear();
            self.kinds.clear();
            self.issue = Some(FlattenIssueKind::Failed);
            self.tight_pct = 0.0;
            self.loose_pct = 0.0;
            return shown;
        }
        // The centres, from the mesh and the document: a fold kept straight is an input of
        // the flattening, a chord one of the outline (D50).
        let mut centre = self
            .centre
            .refresh(self.id, &self.mesh, at.pieces, at.edges, at.mirror, at.body);
        if self.outline_mesh == self.mesh_gen {
            centre |= self.shown.take(&self.centre);
        }
        let shape = !self.shape_fits();
        let mut pos_changed = false;
        let body = at.body;
        if mesh_changed || self.pos_body != Some(body.revision()) {
            let on = body.positions_of(self.garment);
            self.mesh.positions(body.topology(), on, &mut self.next_pos);
            pos_changed = !same_bits(&self.pos, &self.next_pos);
            std::mem::swap(&mut self.pos, &mut self.next_pos);
            self.pos_body = Some(body.revision());
            self.crotch_y = f64::from(body.landmark(LandmarkKey::Crotch).y);
        }
        let before = (self.todo, self.canonical);
        if mesh_changed || pos_changed || shape || (at.current && !self.canonical) {
            // A preview from the flattening the job has, while the curves are stale; the
            // flattening of record, from the conformal map, otherwise.
            let warm = !at.current && !mesh_changed && !shape && self.job_fits;
            self.todo = Todo::Start { warm };
            self.canonical = !warm;
            self.touched = at.syncs;
        }
        centre || before != (self.todo, self.canonical)
    }

    /// Starts the job on the inputs in the slot ([`Todo::Start`]).
    fn start(&mut self, warm: bool) {
        let started = if warm {
            self.job.restart(&self.mesh, &self.pos)
        } else {
            // The fold kept straight (D50), as the centres say now.
            self.job_straight.clone_from(&self.centre.straight);
            self.job_chord = self.centre.chord;
            let shape = FlatShape {
                straight: &self.job_straight,
            };
            self.job.start_shaped(&self.mesh, &self.pos, None, shape)
        };
        self.flattens += 1;
        self.warm += u64::from(warm);
        self.job_fits = true;
        match started {
            Ok(()) => {
                self.todo = Todo::Steps;
                self.trouble = Trouble::None;
            }
            Err(err) => {
                tracing::warn!(%err, piece = self.id.0, "the piece could not be flattened");
                self.todo = Todo::Idle;
                self.trouble = Trouble::NoFlat;
                self.job_fits = false;
            }
        }
    }

    /// Whether the job was started with the shape the centres ask for now.
    fn shape_fits(&self) -> bool {
        self.job_straight == self.centre.straight && self.job_chord == self.centre.chord
    }

    /// The centres of the piece again, after a change of the settings of the edges (D49):
    /// another shape starts the flattening again from the conformal map. `true` if what is
    /// shown may change.
    fn refresh_centre(
        &mut self,
        pieces: &PieceScene,
        edges: &Edges,
        mirror: bool,
        body: &BodyScene,
        syncs: u64,
    ) -> bool {
        if self.from.is_none() || self.trouble == Trouble::NoMesh {
            return false;
        }
        let mut centre = self
            .centre
            .refresh(self.id, &self.mesh, pieces, edges, mirror, body);
        if self.outline_mesh == self.mesh_gen {
            centre |= self.shown.take(&self.centre);
        }
        if !self.shape_fits() && self.todo != (Todo::Start { warm: false }) {
            self.todo = Todo::Start { warm: false };
            self.canonical = true;
            self.touched = syncs;
            return true;
        }
        centre
    }

    /// The kinds of the centres if they go with the outline shown: see [`centre_view`].
    fn centre_kinds(&self) -> &[Option<OutlineCentre>] {
        centre_view(&self.shown.kinds, self.outline.edges.len())
    }

    /// Per edge, the buttons of its centre, mm across, 0 without: as [`Slot::centre_kinds`].
    fn centre_buttons(&self) -> &[u8] {
        centre_view(&self.shown.buttons, self.outline.edges.len())
    }

    /// The same of the edges that take none, under the crotch.
    fn centre_unbuttoned(&self) -> &[u8] {
        centre_view(&self.shown.unbuttoned, self.outline.edges.len())
    }

    /// Not up to date with its inputs, or a preview.
    fn stale(&self) -> bool {
        self.todo != Todo::Idle || !self.canonical
    }

    /// Compares the inputs of the hem of the piece with those of its last decision: its
    /// outline, its free edges, the drops of the document along its hems, and on a piece whose
    /// drops depend on them (`narrow`, M7) the fans of those hems, its legs and its centres.
    /// `true` if they changed. Brings `hems` and `centre_x` up to date with the outline.
    fn hem_inputs(&mut self, edges: &Edges, zones: &[FaceZone]) -> bool {
        let Self {
            outline,
            outline_gen,
            kinds,
            mesh,
            pos,
            fin,
            id,
            shown,
            ..
        } = self;
        let fresh = fin.hemmed_from != Some(*outline_gen);
        // Free: what is shown as free, never a lip (a stale outline shows all its edges free).
        // A centre is free whatever its kind: nothing of another piece is across it, and a
        // drop prolongs it as any free edge next to a hem (D49; its kind does not decide
        // which edges are hems, rule 5 of the plan M3). A fold says one thing more: the hem
        // goes on beyond it, turned over, and is lengthened so that it meets it square (M3
        // review, M1). The flags go with the free ones: the hems are made again with either.
        fin.next_free.clear();
        fin.next_free
            .extend(outline.edges.iter().zip(kinds.iter()).map(|(e, &k)| {
                matches!(
                    k,
                    PatternEdgeKind::Free
                        | PatternEdgeKind::Fold
                        | PatternEdgeKind::CentreSeam
                        | PatternEdgeKind::CentreOpen
                ) && e.kind != RimKind::Dart
            }));
        fin.next_on_fold.clear();
        fin.next_on_fold
            .extend(kinds.iter().map(|&k| k == PatternEdgeKind::Fold));
        fin.next_on_fold.truncate(outline.edges.len());
        let flags = fin.next_free != fin.free || fin.next_on_fold != fin.on_fold;
        if flags {
            std::mem::swap(&mut fin.free, &mut fin.next_free);
            std::mem::swap(&mut fin.on_fold, &mut fin.next_on_fold);
        }
        if fresh || flags {
            hem_edges(outline, &fin.free, &mut fin.hems);
            fin.free_gen += 1;
        }
        if fresh {
            fin.centre_x = centre_x(mesh, pos, outline);
            edges_on_body(mesh, pos, zones, &mut fin.on_body);
        }
        fin.next_drops.clear();
        fin.next_drops.extend(
            edges
                .drops()
                .filter(|&(curve, mm)| mm > 0.0 && along_hem(outline, &fin.hems, curve.0))
                .map(|(curve, mm)| (curve.0, mm)),
        );
        let drops = !same_lines(&fin.drops, &fin.next_drops);
        if drops {
            std::mem::swap(&mut fin.drops, &mut fin.next_drops);
        }
        fin.next_fans.clear();
        fin.next_fans.extend(
            fin.drops
                .iter()
                .filter_map(|&(c, _)| Some((c, fan_asked(edges, &fin.elastic, *id, CurveId(c))?))),
        );
        let centre = centre_view(&shown.kinds, outline.edges.len());
        let fans = !same_lines(&fin.fans, &fin.next_fans);
        let opening = fans || fin.made_legs != fin.legs || fin.made_centre != centre;
        if opening {
            std::mem::swap(&mut fin.fans, &mut fin.next_fans);
            fin.made_legs.clear();
            fin.made_legs.extend_from_slice(&fin.legs);
            fin.made_centre.clear();
            fin.made_centre.extend_from_slice(centre);
        }
        fresh || flags || drops || (opening && fin.made.narrow)
    }

    /// After [`decide`]: takes the outline it lengthened (`work`) if any of its inputs
    /// differs from those of `hemmed`: the outline, its free edges (so its hems), or the
    /// lines taken along them (which the other pieces on those lines decide, M2 review G1).
    /// `refused` are the lines no piece takes, by key. `true` if `hemmed` was written.
    fn take_hemmed(&mut self, refused: &[(u32, PieceId)]) -> bool {
        let fin = &mut self.fin;
        fin.next_applied.clear();
        fin.next_applied.extend(
            fin.drops
                .iter()
                .copied()
                .filter(|&(c, _)| refused.binary_search_by_key(&c, |r| r.0).is_err()),
        );
        let fresh = fin.hemmed_from != Some(self.outline_gen);
        // Opened first by another turn, or no longer: another outline (M7). What a refused
        // line would have been opened by is not in it.
        fin.next_made
            .opened
            .retain(|&(c, _)| refused.binary_search_by_key(&c, |r| r.0).is_err());
        // Sides turned to cover the body: by how much is in the outline.
        let covered = (fin.made.covered || fin.next_made.covered)
            && (fin.made.covered != fin.next_made.covered || fin.work.points != fin.hemmed.points);
        let opened = same_lines(&fin.made.opened, &fin.next_made.opened) && !covered;
        std::mem::swap(&mut fin.made, &mut fin.next_made);
        if !fresh
            && opened
            && fin.hemmed_free == fin.free_gen
            && same_lines(&fin.applied, &fin.next_applied)
        {
            return false;
        }
        std::mem::swap(&mut fin.applied, &mut fin.next_applied);
        std::mem::swap(&mut fin.hemmed, &mut fin.work);
        fin.hemmed_from = Some(self.outline_gen);
        fin.hemmed_free = fin.free_gen;
        fin.hemmed_gen += 1;
        fin.hems_made += 1;
        true
    }

    /// Compares the key of the opening of the piece ([`SpreadIn`]) with that of the last
    /// decision: its lengthened outline, legs and centres, and the openings the document asks
    /// of it: the fan of a line along a hem of the piece without "Arriccia", which hides a
    /// ratio of that edge; the ratio of an edge elsewhere (D59). `true` if it changed.
    fn spread_inputs(&mut self, edges: &Edges) -> bool {
        let Self {
            id,
            outline,
            shown,
            fin,
            ..
        } = self;
        let id = *id;
        let centre = centre_view(&shown.kinds, outline.edges.len());
        let (hems, elastic, next) = (&fin.hems, &fin.elastic, &mut fin.next_spreads);
        let by_fan = |curve: CurveId| {
            along_hem(outline, hems, curve.0)
                && !edges.gathered(EdgeKey { piece: id, curve })
                && !elastic.iter().any(|e| e.0 == curve.0)
        };
        next.clear();
        next.extend(
            edges
                .fans()
                .filter(|&(curve, _)| by_fan(curve))
                .map(|(curve, deg)| (curve.0, SpreadAsk::Fan { deg })),
        );
        next.extend(
            edges
                .spreads()
                .filter(|&(edge, ratio)| {
                    let fan = edges.fan(edge.curve).is_some() && by_fan(edge.curve);
                    let held = elastic.iter().any(|e| e.0 == edge.curve.0);
                    edge.piece == id && !(is_closed(ratio) || held || fan)
                })
                .map(|(edge, ratio)| (edge.curve.0, SpreadAsk::Ratio { ratio })),
        );
        // An elastic opens its border by what lets the wearer in, or more if the user says so.
        let asked = elastic.iter().map(|&(curve, least)| {
            let edge = EdgeKey {
                piece: id,
                curve: CurveId(curve),
            };
            (curve, least.max(edges.spread(edge)))
        });
        let asked = asked.filter(|&(_, r)| !is_closed(r) && r <= SPREAD_MAX);
        next.extend(asked.map(|(curve, ratio)| (curve, SpreadAsk::Ratio { ratio })));
        next.sort_unstable_by_key(|s| s.0);
        if !same_lines(&fin.spreads, &fin.next_spreads) {
            std::mem::swap(&mut fin.spreads, &mut fin.next_spreads);
        }
        fin.kept = !fin
            .decided
            .take(fin.hemmed_gen, &fin.legs, centre, &fin.rise, &fin.spreads);
        !fin.kept
    }

    /// What the document asks of the opening of the piece along `curve` (as
    /// [`Slot::spread_inputs`] read it last), if it has one to try: an opening asked and an
    /// outline.
    fn spread_of(&self, curve: u32) -> Option<SpreadAsk> {
        if self.fin.hemmed.is_empty() {
            return None;
        }
        self.fin.ask(curve)
    }

    /// What the opening of the piece must not bend: its centres and the legs of its V darts,
    /// both from before any hem (rule 5 of the plan M3).
    /// The same for the opening along `curve`, which an elastic at a waist makes above the crotch.
    fn rigid(&self, curve: u32) -> Rigid<'_> {
        Rigid {
            centre: centre_view(&self.shown.kinds, self.fin.hemmed.edges.len()),
            legs: &self.fin.legs,
            rise: self.fin.rise.of(curve),
        }
    }

    /// After [`decide_spreads`]: takes the outline it opened if the key of `opened`, with the
    /// lines taken, changed. `true` if `opened` was written.
    fn take_opened(&mut self) -> bool {
        let centre = centre_view(&self.shown.kinds, self.fin.hemmed.edges.len());
        let fin = &mut self.fin;
        // A copy of this very `hemmed`: legs and centres, which only an opening reads, may
        // change under it without a new copy (a centre sewn ↔ open cuts nothing again).
        let copy = fin.opened_in.lines.is_empty() && fin.opened_in.hemmed == Some(fin.hemmed_gen);
        if !fin
            .opened_in
            .take(fin.hemmed_gen, &fin.legs, centre, &fin.rise, &fin.taken)
            || (copy && fin.taken.is_empty())
        {
            return false;
        }
        if fin.taken.is_empty() {
            copy_piece(&fin.hemmed, &mut fin.opened);
        } else {
            std::mem::swap(&mut fin.opened, &mut fin.open_work);
        }
        fin.opened_gen += 1;
        fin.fullness.clear();
        fin.turns.clear();
        if !fin.taken.is_empty() {
            let n = fin.opened.edges.len();
            fin.fullness.resize(n, 1.0);
            fin.turns.resize(n, 0.0);
            let rigid = Rigid {
                centre,
                legs: &fin.legs,
                rise: &[],
            };
            for (&(curve, ratio), &[turn, fan]) in fin.taken.iter().zip(&fin.taken_turns) {
                spread_edges(&fin.opened, curve, rigid, &mut fin.opens);
                for (k, _) in fin.opens.iter().enumerate().filter(|&(_, &o)| o) {
                    fin.fullness[k] = ratio;
                    // A hem says the fan of the piece (D59), any other edge its turn.
                    fin.turns[k] = if fin.hems.get(k) == Some(&true) {
                        fan
                    } else {
                        turn
                    };
                }
            }
        }
        true
    }

    /// Whether the outline shown is that of the current outline, its hems and its openings:
    /// what the seams of the opened pieces may read.
    fn opened_current(&self) -> bool {
        self.fin.hemmed_from == Some(self.outline_gen)
            && self.fin.opened_in.hemmed == Some(self.fin.hemmed_gen)
    }

    /// The margins, by the `curve` of each stretch (the oldest line, as the view shows); none on a dart,
    /// lips or legs of a V, nor on the fold, nor on a buttoned centre, whose lap is made after
    /// ([`laps`]). The two edges of a seam of the piece with itself have theirs, as every seam.
    fn margins(&self, edges: &Edges, out: &mut Vec<f64>) {
        let (fin, centre) = (&self.fin, self.centre_kinds());
        let piece = &fin.opened.edges;
        let none = |k: usize| {
            centre.get(k) == Some(&Some(OutlineCentre::Fold)) || fin.lapped.get(k) == Some(&true)
        };
        out.clear();
        out.extend(piece.iter().enumerate().map(|(k, e)| {
            if is_dart_lip(piece, k) || in_legs(&fin.legs, piece.len(), k) || none(k) {
                0.0
            } else {
                let edge = EdgeKey {
                    piece: self.id,
                    curve: CurveId(e.curve),
                };
                let mm = margin(edges, edge, fin.zip.get(k) == Some(&true));
                fin.sewn_margin(k, mm)
            }
        }));
    }

    /// Per edge: nothing is sewn to it. The kinds are per edge of the outline: the hems and the openings
    /// keep the edges.
    fn raw_edges(&self, out: &mut Vec<bool>) {
        let edges = self.fin.opened.edges.iter().zip(&self.kinds).enumerate();
        out.clear();
        out.extend(edges.map(|(k, (e, &kind))| {
            e.kind != RimKind::Dart
                && self.fin.banded.get(k) != Some(&true)
                && !matches!(kind, PatternEdgeKind::Seam | PatternEdgeKind::CentreSeam)
        }));
    }

    /// Brings the cut line up to date with the opened outline and the margins of the
    /// document. `true` if it was made again. See the [module docs](self).
    fn finish_cut(&mut self, edges: &Edges, ws: &mut FinishWs) -> bool {
        let id = self.id;
        let mut widths = std::mem::take(&mut self.fin.next_widths);
        self.margins(edges, &mut widths);
        let mut raw = std::mem::take(&mut self.fin.next_raw);
        self.raw_edges(&mut raw);
        let centre = centre_view(&self.shown.kinds, self.outline.edges.len());
        let on_fold = |k: usize| centre.get(k) == Some(&Some(OutlineCentre::Fold));
        let fin = &mut self.fin;
        (fin.next_widths, fin.next_raw) = (widths, raw);
        let widths = !same_values(&fin.widths, &fin.next_widths);
        if widths {
            std::mem::swap(&mut fin.widths, &mut fin.next_widths);
        }
        fin.next_folds.clear();
        fin.next_folds.extend((0..centre.len()).map(on_fold));
        let folds = fin.next_folds != fin.folds;
        if folds {
            std::mem::swap(&mut fin.folds, &mut fin.next_folds);
        }
        let raw = fin.next_raw != fin.raw;
        if raw {
            std::mem::swap(&mut fin.raw, &mut fin.next_raw);
        }
        let from = (fin.opened_gen, fin.centre_x.to_bits(), fin.legs_gen);
        let wide = fin.next_wide != fin.wide;
        if wide {
            fin.wide.clone_from(&fin.next_wide);
        }
        let plain = fin.lapped.contains(&true);
        let moved = plain != fin.made_plain;
        let cut = widths || folds || raw || wide || moved || fin.cut_from != Some(from);
        if cut {
            fin.cut_from = Some(from);
            fin.made_plain = plain;
            fin.fold = None;
            fin.unfolded.clear();
            fin.cut_error = if fin.opened.is_empty() {
                fin.cut.clear();
                fin.plain.clear();
                None
            } else {
                fin.cuts_made += 1;
                let allowances = Allowances {
                    widths: &fin.widths,
                    centre_x: fin.centre_x,
                    centre,
                };
                let sewing = Sewing {
                    legs: &fin.legs,
                    free: &fin.raw,
                };
                let cut = if plain { &mut fin.plain } else { &mut fin.cut };
                let wide = &fin.wide;
                let ws = &mut ws.allowance;
                match cut_line_wide(&fin.opened, allowances, sewing, wide, ws, cut) {
                    Ok(()) => None,
                    Err(err) => {
                        cut_refused(id, err);
                        Some(err)
                    }
                }
            };
            // The other half of a piece on the fold, drawn lighter on the table (D48), from
            // the outline: there also when the cut line is not (a preview whose darts are not
            // open yet may cross itself), so the piece keeps its place on the table.
            if !fin.opened.is_empty() && fin.folds.contains(&true) {
                match unfolded(&fin.opened, centre, &mut fin.unfolded) {
                    Ok(fold) => fin.fold = fold,
                    Err(_) => fin.unfolded.clear(),
                }
            }
        }
        cut
    }
}

/// Decides which drops hold (M2 review G1): the lines of `drops`, in key order, each taken by
/// every piece with a hem along it or by none. Each slot's `work` starts as its outline;
/// for each line every piece along it tries the drop on its `work` lengthened so far (in
/// `spare`); if all take it, their `work` becomes the try, otherwise the line goes into
/// `refused` with the first piece that refuses it (in the order of the slots) and no `work`
/// changes. With `current_only`, a slot whose hems are not those of its outline takes no
/// part (the check of a drag, between two updates). A drop whose hem would cross itself is
/// tried on the piece opened in part to the fan the document asks of that hem
/// ([`drop_hem_covering`], M7): what counts is the outline that is cut; and a hem that goes down
/// over a wider body is long enough for it ([`super::cover`]). What each piece was opened
/// by is left in `next_made`. `instead` is a line and the fan it is taken to have (the check of
/// the drag of a fan). Does not allocate once the buffers have grown.
fn decide(
    slots: &mut [Slot],
    drops: impl Iterator<Item = (u32, f64)>,
    edges: &Edges,
    current_only: bool,
    instead: Option<(u32, Option<f64>)>,
    ws: &mut FinishWs,
    refused: &mut Vec<(u32, PieceId)>,
) {
    refused.clear();
    for slot in slots.iter_mut() {
        slot.fin.next_made.clear();
        if current_only && slot.fin.hemmed_from != Some(slot.outline_gen) {
            slot.fin.work.clear();
        } else {
            copy_piece(&slot.outline, &mut slot.fin.work);
        }
    }
    let along = |slot: &Slot, curve: u32| {
        !slot.fin.work.is_empty() && along_hem(&slot.outline, &slot.fin.hems, curve)
    };
    for (curve, mm) in drops {
        if mm <= 0.0 {
            continue;
        }
        let mut any = false;
        let mut refusing = None;
        // As the sides go; again over the body, if all the pieces together come short of it.
        for covering in [false, true] {
            refusing = None;
            let mut round = HemLength::default();
            for slot in slots.iter_mut() {
                if !along(slot, curve) {
                    continue;
                }
                any = true;
                let fan = match instead {
                    Some((c, deg)) if c == curve => {
                        deg.filter(|_| !slot.gathered(edges, CurveId(c)))
                    }
                    _ => fan_asked(edges, &slot.fin.elastic, slot.id, CurveId(curve)),
                };
                let ask = HemAsk { curve, mm, fan };
                match slot.fin.lengthen(&slot.shown.kinds, ask, covering, ws) {
                    Ok(length) => round.add(length),
                    Err((err, length)) => {
                        if err != HemError::Crossing {
                            hem_failed(curve, err);
                        }
                        round.add(length);
                        refusing = refusing.or(Some(slot.id));
                    }
                }
            }
            // Without its fan the hem may come short though with it it does not.
            let fan_read = !covering && round.short(round.plain);
            for slot in slots.iter_mut().filter(|_| fan_read) {
                slot.fin.next_made.narrow |= along(slot, curve);
            }
            if covering || !round.short(round.cut) {
                break;
            }
        }
        match refusing {
            Some(piece) => refused.push((curve, piece)),
            None if any => {
                for slot in slots.iter_mut() {
                    if along(slot, curve) {
                        std::mem::swap(&mut slot.fin.work, &mut slot.fin.spare);
                    }
                }
            }
            None => {}
        }
    }
}

/// A hem to be let down: its line, by how much, and the fan it will be opened to, degrees.
#[derive(Clone, Copy)]
struct HemAsk {
    curve: u32,
    mm: f64,
    fan: Option<f64>,
}

/// How long the hem of the pieces along a line comes to, against what the body asks
/// ([`super::cover`]), mm.
#[derive(Clone, Copy, Default)]
struct HemLength {
    /// What is asked, of the pieces of which something is.
    want: f64,
    /// Lengthened, and as it is cut, opened to its fan.
    plain: f64,
    cut: f64,
}

impl HemLength {
    fn add(&mut self, other: Self) {
        self.want += other.want;
        self.plain += other.plain;
        self.cut += other.cut;
    }

    fn short(&self, now: f64) -> bool {
        self.want - now > HEM_COVER_TOL_MM
    }
}

impl Finish {
    /// Tries the drop asked on `work`, in `spare`; `kinds` are the centres of the outline.
    /// `covering`: with its sides far enough apart for the body under the line
    /// ([`drop_hem_covering`]), else as they go. What it took besides goes into `next_made`.
    /// How long the hem comes to, also where it is refused.
    fn lengthen(
        &mut self,
        kinds: &[Option<OutlineCentre>],
        ask: HemAsk,
        covering: bool,
        ws: &mut FinishWs,
    ) -> Result<HemLength, (HemError, HemLength)> {
        let HemAsk { curve, mm, fan } = ask;
        copy_piece(&self.work, &mut self.spare);
        let work = &self.work;
        let rigid = Rigid {
            centre: centre_view(kinds, work.edges.len()),
            legs: &self.legs,
            rise: &[],
        };
        let rate = hem_rate(&ws.trunk, work, &self.hems, &self.on_body, curve, mm);
        // A fold is a straight line of the fabric, an open or a buttoned centre closes on one, and
        // the legs of a dart are sewn to each other: they go on as they are. So does a seam down
        // the centre front. The seam of the centre back opens with the sides: the seat is there,
        // and a back with all its room at the side seams cannot bring it there (calico does not
        // shear that far), so it rides up the seat and folds at the waist. At size 44, let down by
        // 250 mm, the back hem hung 49 mm above the front one; with the seam opened 14.
        ws.moves.clear();
        ws.moves.extend((0..).zip(&work.edges).map(|(e, edge)| {
            let centre = rigid.centre.get(e as usize).copied().flatten();
            let seat = centre == Some(OutlineCentre::Seam) && edge.curve == CurveId::CENTRE_BACK.0;
            let leg = self.legs.iter().any(|pair| pair.contains(&e));
            edge.kind != RimKind::Dart && (centre.is_none() || seat) && !leg
        }));
        let moves = &ws.moves;
        let cover = rate.map(|rate| Cover { rate, moves });
        let made = drop_hem_covering(
            &mut self.spare,
            &self.free,
            &self.on_fold,
            curve,
            mm,
            fan,
            cover.filter(|_| covering),
            rigid,
            &mut ws.hem,
            &mut ws.spread,
        );
        // The second try takes the place of the first.
        self.next_made.opened.retain(|&(c, _)| c != curve);
        self.next_made.narrow |= made.narrow;
        self.next_made.covered |= made.covered;
        if made.opened_deg > 0.0 {
            self.next_made.opened.push((curve, made.opened_deg));
        }
        let hems = |piece: &PatternPiece| {
            let on = piece.edges.iter().zip(&self.hems);
            on.filter(|(edge, hem)| **hem && edge.curve == curve)
                .map(|(edge, _)| edge.len_mm)
                .sum::<f64>()
        };
        let mut length = HemLength::default();
        if let Some(rate) = rate {
            length.want = hems(work) * (1.0 + rate * mm);
        }
        match made.done {
            Err(err) => Err((err, length)),
            Ok(_) if covering || rate.is_none() => Ok(length),
            Ok(_) => {
                length.plain = hems(&self.spare);
                let ratio = fan
                    .filter(|_| length.short(length.plain))
                    .and_then(|fan| fan_ratio(&self.spare, curve, fan, rigid, &mut ws.spread).ok());
                length.cut = length.plain * ratio.unwrap_or(1.0);
                Ok(length)
            }
        }
    }
}

/// The fan the document asks of the hem along `curve` of `piece`, degrees (D59): none with
/// "Arriccia", which hides it, nor with one of the elastics `held` ([`Finish::elastic`]).
fn fan_asked(edges: &Edges, held: &[(u32, f64)], piece: PieceId, curve: CurveId) -> Option<f64> {
    edges
        .fan(curve)
        .filter(|_| !edges.gathered(EdgeKey { piece, curve }))
        .filter(|_| !held.iter().any(|e| e.0 == curve.0))
}

/// Decides which openings hold (D51, rule 3 of the plan M3), as [`decide`] the drops: the
/// lines with an opening on some piece, in key order, each taken by every piece with an
/// opening along it or by none. Each slot with openings starts from its lengthened outline
/// (`open_work`); for each line every piece with an opening along it tries it on its outline
/// opened so far (in `open_spare`): a ratio as it is, a fan (D59) by the ratio derived for
/// the piece ([`spread_to_fan`]), or by the one derived last ([`cached_ratio`]); if all take
/// it, their `open_work` becomes the try and the line goes into their `taken`, otherwise it
/// goes into `refused` with the first piece that refuses it (in the order of the slots) and
/// why ([`spread_problem`]), and nothing changes. The ratio derived for a fan is whatever
/// the piece needs (`mou_pattern::spread::FAN_RATIO_MAX` at most, not ×6): a fan is refused
/// by the piece, a slit too short for it or an outline that would cross itself. An opening
/// with no edge to open on its piece (`SpreadError::Edge`, a setting left behind by the cut)
/// is passed over; one along a line that is on the piece a seam of the piece with itself,
/// which never opens, for a stretch or all along, is refused (`SpreadError::SelfSeam`, M4
/// review G1, M5-T12): a piece opens every stretch it has of a line that the view shows free
/// or sewn, or none, and then says so; a fan the piece already has (ratio 1) leaves it
/// closed, its fan kept in `base_fans` for the view (M3 review C, M2), on such a line too.
/// Does not allocate once the buffers have grown.
fn decide_spreads(
    slots: &mut [Slot],
    ws: &mut FinishWs,
    refused: &mut Vec<(u32, PieceId, SpreadProblem)>,
) {
    refused.clear();
    let lines = &mut ws.spread_lines;
    lines.clear();
    for slot in slots.iter_mut() {
        let fin = &mut slot.fin;
        std::mem::swap(&mut fin.taken, &mut fin.last_taken);
        if !fin.kept {
            fin.last_taken.clear();
        }
        fin.taken.clear();
        fin.taken_turns.clear();
        fin.base_fans.clear();
        if !fin.spreads.is_empty() && !fin.hemmed.is_empty() {
            copy_piece(&fin.hemmed, &mut fin.open_work);
            lines.extend(fin.spreads.iter().map(|s| s.0));
        }
    }
    lines.sort_unstable();
    lines.dedup();
    for &curve in lines.iter() {
        let mut refusing = None;
        for slot in slots.iter_mut() {
            slot.fin.pending = None;
            slot.fin.pending_base = None;
        }
        for slot in slots.iter_mut() {
            let Some(ask) = slot.spread_of(curve) else {
                continue;
            };
            let Slot { id, shown, fin, .. } = slot;
            let rigid = Rigid {
                centre: centre_view(&shown.kinds, fin.hemmed.edges.len()),
                legs: &fin.legs,
                rise: fin.rise.of(curve),
            };
            copy_piece(&fin.open_work, &mut fin.open_spare);
            let piece = &mut fin.open_spare;
            let opened = match ask {
                SpreadAsk::Ratio { ratio } => {
                    spread(piece, curve, ratio, rigid, &mut ws.spread).map(|done| (ratio, done))
                }
                SpreadAsk::Fan { deg } => {
                    if let Some(ratio) = cached_ratio(&fin.last_taken, &fin.taken, curve) {
                        // Derived for a fan: may be above ×6.
                        spread_at(piece, curve, ratio, rigid, &mut ws.spread)
                            .map(|done| (ratio, done))
                    } else {
                        fin.fans_derived += 1;
                        spread_to_fan(piece, curve, deg, rigid, &mut ws.spread)
                            .map(|(done, ratio)| (ratio, done))
                    }
                }
            };
            match opened {
                Ok((ratio, done)) if !done.is_none() => fin.pending = Some((ratio, done)),
                // A fan the piece already has: closed, with the fan it has.
                Ok((_, done)) if matches!(ask, SpreadAsk::Fan { .. }) && done.fan_deg > 0.0 => {
                    fin.pending_base = Some(done.fan_deg);
                }
                Ok(_) | Err(SpreadError::Edge) => {}
                // A ratio of the document is between 1 and 6: a bug, and the edge stays.
                Err(err @ SpreadError::Ratio) if matches!(ask, SpreadAsk::Ratio { .. }) => {
                    spread_failed(curve, err);
                }
                Err(err) => {
                    if err == SpreadError::Malformed {
                        spread_failed(curve, err);
                    }
                    refusing = Some((*id, spread_problem(err)));
                    break;
                }
            }
        }
        if let Some((piece, why)) = refusing {
            refused.push((curve, piece, why));
            continue;
        }
        for slot in slots.iter_mut() {
            let fin = &mut slot.fin;
            if let Some((ratio, done)) = fin.pending.take() {
                std::mem::swap(&mut fin.open_work, &mut fin.open_spare);
                fin.taken.push((curve, ratio));
                fin.taken_turns.push([done.turn_deg, done.fan_deg]);
            }
            if let Some(fan) = fin.pending_base.take() {
                fin.base_fans.push((curve, fan));
            }
        }
    }
}

/// The ratio a piece derived for the fan of `curve` at the decision before (`last`, its
/// lines taken), if it still holds: the key of the piece is the same (or `last` is empty)
/// and the lines taken before `curve` so far (`taken`) are those taken before it then, to
/// the bit, so the outline it opens is the same. `spread_at` by that ratio gives the bytes
/// `spread_to_fan` would (`mou_pattern::spread`), above ×6 too.
fn cached_ratio(last: &[(u32, f64)], taken: &[(u32, f64)], curve: u32) -> Option<f64> {
    let (before, rest) = last.split_at_checked(taken.len())?;
    let &(c, ratio) = rest.first()?;
    (c == curve && same_lines(before, taken)).then_some(ratio)
}

/// What the user is told of an opening `mou_pattern::spread` refuses (M3 review C, M1).
const fn spread_problem(err: SpreadError) -> SpreadProblem {
    match err {
        SpreadError::Crossing => SpreadProblem::Crossing,
        // Beyond 64 times is too long a hem for the piece as much as a slit too short.
        SpreadError::Turn | SpreadError::Ratio => SpreadProblem::Turn,
        // A line that is in part a seam of the piece with itself has nothing across that
        // seam to hinge on but its own other side (D103).
        SpreadError::SelfSeam => SpreadProblem::SelfSeam,
        SpreadError::Edge | SpreadError::NoPivot | SpreadError::Malformed => SpreadProblem::Hinge,
    }
}

/// Whether a ratio of the document leaves the edge as it was: exactly 1.
fn is_closed(ratio: f64) -> bool {
    ratio.to_bits() == 1.0_f64.to_bits()
}

#[cold]
#[inline(never)]
fn spread_failed(curve: u32, err: SpreadError) {
    tracing::warn!(%err, curve, "the edge could not be opened");
}

/// Tells every slot the first refused opening (`refused`, by key) along a line it has an
/// opening on that opens one of its edges, or that it refuses itself, with the piece that
/// refuses it: never while that
/// piece is a preview (`stale`), whose outline may not be the one it will have.
fn mark_spread_refusals(slots: &mut [Slot], refused: &[(u32, PieceId, SpreadProblem)]) {
    for i in 0..slots.len() {
        let mut first = None;
        for &(curve, piece, why) in refused {
            let quiet = slots
                .binary_search_by_key(&piece, |s| s.id)
                .is_ok_and(|k| slots[k].stale());
            if quiet || slots[i].spread_of(curve).is_none() {
                continue;
            }
            let Slot { id, shown, fin, .. } = &mut slots[i];
            let rigid = Rigid {
                centre: centre_view(&shown.kinds, fin.hemmed.edges.len()),
                legs: &fin.legs,
                rise: &[],
            };
            spread_edges(&fin.hemmed, curve, rigid, &mut fin.opens);
            // The piece that refuses is told too when the line opens none of its edges: a
            // seam of the piece with itself all along (M5-T12).
            if fin.opens.contains(&true) || *id == piece {
                first = Some((CurveId(curve), piece, why));
                break;
            }
        }
        slots[i].fin.spread_refused = first;
    }
}

/// Whether line `curve` concerns slot `i`: a hem of it runs along the line, or one of its
/// seams is sewn to a stretch that a drop of the line prolongs (the neighbour of a hem
/// along the line on another piece, or on the same one). `seam_slot` and `slot_seam` map the
/// pieces of `table` to the slots and back.
fn concerns(
    slots: &[Slot],
    i: usize,
    curve: u32,
    table: &SeamTable,
    seam_slot: &[u32],
    slot_seam: &[u32],
) -> bool {
    let slot = &slots[i];
    if along_hem(&slot.outline, &slot.fin.hems, curve) {
        return true;
    }
    let Some(&k) = slot_seam.get(i).filter(|&&k| k != NONE) else {
        return false;
    };
    table.seams.iter().any(|seam| {
        (0..2).any(|s| {
            let (side, other) = (seam.sides[s], seam.sides[1 - s]);
            other.piece == k
                && seam_slot
                    .get(side.piece as usize)
                    .and_then(|&j| slots.get(j as usize))
                    .is_some_and(|mate| prolonged_by(mate, side.edge as usize, curve))
        })
    })
}

/// Whether a drop of line `curve` prolongs edge `edge` of the outline of `slot`: the edge
/// is not a hem along the line, and one next to it is.
fn prolonged_by(slot: &Slot, edge: usize, curve: u32) -> bool {
    let edges = &slot.outline.edges;
    let hems = &slot.fin.hems;
    let n = edges.len();
    let hem_along = |e: usize| hems.get(e).copied().unwrap_or(false) && edges[e].curve == curve;
    if n == 0 || edge >= n || hem_along(edge) {
        return false;
    }
    hem_along((edge + n - 1) % n) || hem_along((edge + 1) % n)
}

/// The drops `inner`, in key order, with `pending` in its place among them.
struct Merged<I: Iterator<Item = (u32, f64)>> {
    pending: Option<(u32, f64)>,
    inner: std::iter::Peekable<I>,
}

impl<I: Iterator<Item = (u32, f64)>> Iterator for Merged<I> {
    type Item = (u32, f64);

    fn next(&mut self) -> Option<Self::Item> {
        match (self.pending, self.inner.peek()) {
            (Some(p), Some(q)) if p.0 < q.0 => self.pending.take(),
            (Some(_), None) => self.pending.take(),
            _ => self.inner.next(),
        }
    }
}

/// Whether `piece` has a hem (`hems`) along line `curve`.
fn along_hem(piece: &PatternPiece, hems: &[bool], curve: u32) -> bool {
    piece
        .edges
        .iter()
        .zip(hems)
        .any(|(e, &hem)| hem && e.curve == curve)
}

#[cold]
#[inline(never)]
fn hem_failed(curve: u32, err: HemError) {
    tracing::warn!(%err, curve, "the hem could not be lengthened");
}

#[cold]
#[inline(never)]
fn cut_refused(piece: PieceId, err: AllowanceError) {
    tracing::debug!(%err, piece = piece.0, "the piece has no cut line");
}

fn same_values(a: &[f64], b: &[f64]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.to_bits() == y.to_bits())
}

/// The marks of [`PatternScene::find_tight`].
#[derive(Default)]
struct TightMarks {
    /// Where the pieces pull too much, on the body; the ones of before while they are looked for.
    points: Vec<SurfacePoint>,
    was: Vec<SurfacePoint>,
    /// How many times they changed.
    revision: u32,
    /// [`PatternScene::pulls`].
    pulls: bool,
}

/// The pattern of the pieces. See the [module docs](self).
pub struct PatternScene {
    /// The slots of the pieces on the table, by increasing id; and the unused ones.
    slots: Vec<Slot>,
    spare: Vec<Slot>,
    piece_ws: PieceWorkspace,
    outline_ws: OutlineWorkspace,
    /// What the slots were synced for: piece scene revision, body revision, whether the cut
    /// was that of the current lines.
    synced: Option<(u64, u32, bool)>,
    syncs: u64,
    /// Slot indices in the order of the work.
    order: Vec<u32>,
    /// Where the turns of the others resume.
    cursor: usize,
    /// The view or the geometry may have to change.
    dirty: bool,
    /// Someone looked at the table in the last update ([`PatternInput::active`]): the work
    /// left goes on in the next ones.
    active: bool,

    view: PatternView,
    geometry: Vec<f32>,
    next_view: PatternView,
    /// The turn of the garment along each hem line, for the view ([`wheels_of`]).
    wheels: Vec<(u32, f64)>,
    next_geometry: Vec<f32>,
    /// The buffers of the finishes.
    fin_ws: FinishWs,
    /// The seams of the lengthened pieces, and their inputs (borrowed for the call only;
    /// kept for their capacity).
    seam_table: SeamTable,
    seam_inputs: Vec<SeamInput<'static>>,
    /// Per input of the seams, its slot; per slot, its input or [`NONE`].
    seam_slot: Vec<u32>,
    slot_seam: Vec<u32>,
    /// What the finish must make again whatever it compares.
    redo: Redo,
    seams_made: u64,
    /// The lines whose drop no piece takes, by key, with the piece that refuses each
    /// ([`decide`]); and the same for the check of a drag ([`PatternScene::hem_refusal`]).
    hem_refused: Vec<(u32, PieceId)>,
    trial_refused: Vec<(u32, PieceId)>,
    /// The lines whose opening no piece takes, by key, with the piece that refuses each and
    /// why ([`decide_spreads`]).
    spread_refused: Vec<(u32, PieceId, SpreadProblem)>,
    /// What each piece takes on the table, in its frame.
    boxes: Vec<[DVec2; 2]>,
    /// Where the origin of the frame of the outline of each slot is on the table (the
    /// layout shown), for which pieces, and the size of the table: what a hold keeps.
    at: Vec<DVec2>,
    placed_ids: Vec<PieceId>,
    placed_table: DVec2,
    /// [`PatternInput::hold`] and [`PatternInput::held`] as last shown.
    held_for: (bool, Option<(PieceId, CurveId)>),
    /// The view changed since the last [`PatternScene::take_changed`].
    changed: bool,
    flattens: u64,
    /// [`UnitClock::per_face`].
    pace: [f64; UNIT_KINDS],
    /// Grows whenever the view changes; with the layout revision of the piece draw, what the
    /// tint on the body was last made for.
    tint_gen: u64,
    tinted: Option<(u32, u64)>,
    /// Where the pieces pull too much ([`PatternScene::find_tight`]).
    tight: TightMarks,
    /// [`PatternScene::garment_revision`].
    garment_revision: u32,
    /// The [`PatternInput::settings_revision`] the view shows.
    settings_for: Option<u32>,
    /// Per vertex of the cut mesh, the strain of the tint; NaN: none.
    strain: Vec<f32>,
    /// The print preview shown ([`PatternInput::print`]).
    print_for: Option<SheetPaper>,
    /// The layout of the preview, the pieces it was made for (in the order of the seams)
    /// and its outcome; kept for its buffers.
    sheet: Sheet,
    sheet_ws: SheetWorkspace,
    sheet_ids: Vec<PieceId>,
    /// How many pieces of the facings and of the bands it was made with, after those.
    sheet_extras: usize,
    /// The pages of the PDF, while the preview is on and they are known.
    print_count: Option<PdfPagesView>,
    sheet_error: Option<SheetError>,
    /// The pieces given to the layout (borrowed for the call only; kept for its capacity).
    print_list: Vec<PrintPiece<'static>>,
    /// The layout on the fabric of the view ([`PatternView::fabric`]), kept for its buffers.
    fabric: FabricLayout,
    /// The borders finished with a strip that is no piece, as the cover says them, and the strips.
    edging: Vec<Edging>,
    strips: Vec<Strip>,
    /// The order of sewing of the view ([`PatternView::sewing`]), kept for its capacity.
    steps: Vec<SeamStep>,
    /// The opening left to put the garment on (D116), as last found after the notches; and
    /// the buffers that find it.
    openings: Vec<Opening>,
    opening_edges: Vec<(f64, u32, u32)>,
    opening_walk: Vec<(usize, f64, u32)>,
    /// The closures the user chose (M8-T09), as last found after the seams; the next ones, and
    /// the buffers that find them.
    closures: ClosureSet,
    next_closures: ClosureSet,
    closure_ws: ClosureWork,
    /// The slits of the document (M8), as last found after the zips and the openings.
    slits: slits::SlitState,
    /// The pockets of the document (M8), found last, and their bags.
    pockets: pockets::PocketState,
    /// The laps of the buttoned centres (M8).
    laps: laps::LapState,
    /// The flies of the document (M8), found after the zips.
    flies: fly::FlyState,
    /// The flounce of the document (M8), found after the bands and the facings.
    flounces: flounces::FlounceState,
    /// Extras of the view that are not needed now, for their buffers.
    spare_extras: Vec<ExtraPieceView>,
    /// The waistbands of the document (M8-T14), as last found after the seams and the
    /// openings; the next ones, and the buffers that find them.
    bands: BandSet,
    next_bands: BandSet,
    band_ws: BandBuffers,
    /// The facings of the document (M8), as last found after the bands, and the next ones.
    facings: FacingSet,
    next_facings: FacingSet,
    /// The shirt collars of the document (M10).
    collars: collars::CollarState,
    /// The zips on the body, and the buffers of their gestures (M8-T10).
    zips: zip_lines::ZipState,
    /// Whether the garment can be put on (M8-T05), as last found, and what finds it.
    entry: Option<Entry>,
    entry_ws: EntryBuffers,
    /// What a tap would take away, tried.
    trial: Box<losses::TrialState>,
    /// The borders the elastics open (M11).
    elastics: elastics::ElasticState,
    /// The language the names of the extras are in; `None` before the first.
    named_in: Option<Lang>,
}

/// The buffers of [`PatternScene::find_bands`]; the lists are borrowed for the call only, kept
/// for their capacity.
#[derive(Default)]
struct BandBuffers {
    work: BandWork,
    /// The laps the bands were last cut for.
    laps: Vec<HeldLap>,
    gathers: Vec<f64>,
    /// Per edge of every piece of the seam table, piece after piece.
    sides: Vec<Option<CentreSide>>,
    lists: BandLists<'static>,
    /// The notches of a piece with those of the joints of the bands.
    notches: Vec<Notch>,
}

impl BandBuffers {
    /// Reads the edges of the pieces and the `laps` a band goes by; `collars`: with how far down they
    /// start.
    fn ready(
        &mut self,
        (slots, seam_slot): (&[Slot], &[u32]),
        doc_edges: &Edges,
        (laps, collars): (&LapSet, bool),
    ) {
        self.laps.clear();
        self.laps.extend(held_laps(laps, collars));
        gathers_of(slots, seam_slot, doc_edges, &mut self.gathers);
        sides_of(slots, seam_slot, &mut self.sides);
    }
}

/// The lists of [`BandsInput`], one entry for each piece of the seam table.
#[derive(Default)]
struct BandLists<'a> {
    ring_pieces: Vec<RingPiece<'a>>,
    piece_sides: Vec<&'a [Option<CentreSide>]>,
    unopened: Vec<&'a PatternPiece>,
    hems: Vec<&'a [bool]>,
    bodies: Vec<BandBody<'a>>,
}

impl<'a> BandLists<'a> {
    /// Those of `slots`, in the buffers of `kept`; `gathers` and `sides` as in [`BandBuffers`].
    fn of(
        kept: &mut BandLists<'static>,
        (slots, seam_slot): (&'a [Slot], &[u32]),
        (mut gathers, mut sides): (&'a [f64], &'a [Option<CentreSide>]),
        copies: &Mirrored,
    ) -> Self {
        let mut own = std::mem::take(kept).recycle();
        for &i in seam_slot {
            let slot = &slots[i as usize];
            let count = slot.fin.opened.edges.len();
            let (gather, side);
            (gather, gathers) = gathers.split_at(count);
            (side, sides) = sides.split_at(count);
            own.ring_pieces.push(ring_piece(slot, gather, copies));
            own.piece_sides.push(side);
            own.unopened.push(&slot.fin.hemmed);
            own.hems.push(slot.fin.hems.as_slice());
            own.bodies.push(BandBody {
                mesh: &slot.mesh,
                pos: &slot.pos,
            });
        }
        own
    }

    /// Emptied, for another borrow.
    fn recycle<'b>(self) -> BandLists<'b> {
        BandLists {
            ring_pieces: recycle_rings(self.ring_pieces),
            piece_sides: recycle(self.piece_sides),
            unopened: recycle(self.unopened),
            hems: recycle(self.hems),
            bodies: recycle_bodies(self.bodies),
        }
    }
}

/// What a finish changed so far.
#[derive(Default)]
struct Sewn {
    hem: bool,
    seams: bool,
    /// The openings, or what is sewn to the borders.
    on_seams: bool,
}

/// The buffers of [`PatternScene::find_entry`], and what it was last run for.
#[derive(Default)]
struct EntryBuffers {
    /// Something the check reads may have changed since it was run.
    old: bool,
    /// [`PatternInput::knit`] and [`PatternInput::mirror`] as last read.
    knit: bool,
    mirrored: bool,
    /// The body of revision `body_for`.
    body: Option<EntryBody>,
    body_for: Option<u32>,
    passage: PassageWorkspace,
    rings: Rings,
    openings: EntryOpenings,
    work: EntryWork,
    /// Per edge of every piece of the seam table, piece after piece.
    gathers: Vec<f64>,
    /// Borrowed for the call only; kept for their capacity.
    pieces: Vec<EntryPiece<'static>>,
    ring_pieces: Vec<RingPiece<'static>>,
    /// Per border, whether an elastic can go there.
    places: Vec<Option<ElasticAt>>,
    /// Per border, the arm or the leg it goes round, mm.
    limb_mm: Vec<f64>,
    tape: LimbTape,
    /// The buffers of the remedies no view shows: at most those of the two views.
    spare_parts: Vec<Vec<EntryRemedyPart>>,
}

impl EntryBuffers {
    /// Measures `body`, if it is another than the last time.
    fn read_body(&mut self, body: &BodyScene) {
        let revision = body.revision();
        if self.body_for == Some(revision) {
            return;
        }
        self.body = match &self.body {
            Some(of) => of.resized(body, &mut self.passage),
            None => EntryBody::of(body, &mut self.passage),
        };
        self.body_for = Some(revision);
    }
}

/// The pieces of the seam table as the entry check reads them, in the buffer of `kept`; `gathers` as
/// in [`EntryBuffers`].
fn entry_pieces<'a>(
    slots: &'a [Slot],
    seam_slot: &[u32],
    mut gathers: &'a [f64],
    kept: &mut Vec<EntryPiece<'static>>,
) -> Vec<EntryPiece<'a>> {
    let mut list = recycle_entry(std::mem::take(kept));
    for &i in seam_slot {
        let slot = &slots[i as usize];
        let gather;
        (gather, gathers) = gathers.split_at(slot.fin.opened.edges.len());
        list.push(EntryPiece {
            region: slot.from.map_or(NONE, |(_, region)| region),
            mesh: &slot.mesh,
            pos: &slot.pos,
            uv: &slot.job.flat().uv,
            outline: &slot.outline,
            hemmed: &slot.fin.hemmed,
            opened: &slot.fin.opened,
            centre: centre_view(&slot.shown.print, slot.outline.edges.len()),
            gather,
        });
    }
    list
}

/// Whether every piece of the seam table is of the last cut.
fn of_last_cut(slots: &[Slot], seam_slot: &[u32], input: &PatternInput<'_>) -> bool {
    let cuts = input.pieces.cuts();
    let mut all = seam_slot.iter().map(|&i| slots[i as usize].from);
    all.all(|from| from.is_some_and(|(c, _)| c == cuts))
}

impl Default for PatternScene {
    fn default() -> Self {
        Self::new()
    }
}

impl PatternScene {
    /// An empty table.
    pub fn new() -> Self {
        Self {
            slots: Vec::new(),
            spare: Vec::new(),
            piece_ws: PieceWorkspace::new(),
            outline_ws: OutlineWorkspace::new(),
            synced: None,
            syncs: 0,
            order: Vec::new(),
            cursor: 0,
            dirty: false,
            active: false,
            view: PatternView::default(),
            geometry: Vec::new(),
            next_view: PatternView::default(),
            wheels: Vec::new(),
            next_geometry: Vec::new(),
            fin_ws: FinishWs {
                hem: HemWorkspace::new(),
                allowance: AllowanceWorkspace::new(),
                spread: SpreadWorkspace::new(),
                spread_lines: Vec::new(),
                trial: PatternPiece::new(),
                trunk: TrunkGirths::default(),
                next_trunk: TrunkGirths::default(),
                trunk_for: None,
                passage: PassageWorkspace::default(),
                moves: Vec::new(),
            },
            seam_table: SeamTable::new(),
            seam_inputs: Vec::new(),
            seam_slot: Vec::new(),
            slot_seam: Vec::new(),
            redo: Redo {
                seams: true,
                hem: true,
                legs: true,
                spread: true,
            },
            seams_made: 0,
            hem_refused: Vec::new(),
            trial_refused: Vec::new(),
            spread_refused: Vec::new(),
            boxes: Vec::new(),
            at: Vec::new(),
            placed_ids: Vec::new(),
            placed_table: DVec2::ZERO,
            held_for: (false, None),
            changed: false,
            flattens: 0,
            pace: [f64::NAN; UNIT_KINDS],
            tint_gen: 0,
            tinted: None,
            tight: TightMarks::default(),
            garment_revision: 0,
            settings_for: None,
            strain: Vec::new(),
            print_for: None,
            sheet: Sheet::new(),
            sheet_ws: SheetWorkspace::new(),
            sheet_ids: Vec::new(),
            sheet_extras: 0,
            print_count: None,
            sheet_error: None,
            print_list: Vec::new(),
            fabric: FabricLayout::new(),
            edging: Vec::new(),
            strips: Vec::new(),
            steps: Vec::new(),
            openings: Vec::new(),
            opening_edges: Vec::new(),
            opening_walk: Vec::new(),
            closures: ClosureSet::default(),
            next_closures: ClosureSet::default(),
            closure_ws: ClosureWork::default(),
            slits: slits::SlitState::default(),
            pockets: pockets::PocketState::default(),
            laps: laps::LapState::default(),
            flies: fly::FlyState::default(),
            flounces: flounces::FlounceState::default(),
            spare_extras: Vec::new(),
            bands: BandSet::default(),
            next_bands: BandSet::default(),
            band_ws: BandBuffers::default(),
            elastics: elastics::ElasticState::default(),
            trial: Box::default(),
            facings: FacingSet::default(),
            next_facings: FacingSet::default(),
            collars: collars::CollarState::default(),
            zips: zip_lines::ZipState::default(),
            entry: None,
            entry_ws: EntryBuffers::default(),
            named_in: None,
        }
    }

    /// Brings the table up to date, within the budget. See the [module docs](self).
    pub fn update(&mut self, input: &PatternInput<'_>) {
        self.active = input.active;
        if !input.active {
            return;
        }
        let start = input.clock.map(|now| now());
        let current = input.pieces.mesh().is_some();
        let key = (input.pieces.revision(), input.body.revision(), current);
        let sync = self.synced != Some(key);
        let read = &mut self.entry_ws;
        if (read.knit, read.mirrored) != (input.knit, input.mirror) {
            (read.knit, read.mirrored) = (input.knit, input.mirror);
            self.dirty = true;
            self.entry_ws.old = true;
        }
        if self.settings_for != Some(input.settings_revision) {
            self.settings_for = Some(input.settings_revision);
            self.dirty = true;
            self.entry_ws.old = true;
            if !sync {
                self.refresh_centres(input);
            }
        }
        if self.held_for != (input.hold, input.held) {
            self.held_for = (input.hold, input.held);
            self.dirty = true;
        }
        if self.print_for != input.print {
            self.print_for = input.print;
            self.sheet_ids.clear();
            self.dirty = true;
        }
        let work = sync || self.slots.iter().any(|s| s.todo != Todo::Idle);
        if !work && !self.dirty {
            if self.named_in != Some(input.lang) {
                self.rename(input);
            }
            return;
        }
        let _span = tracing::debug_span!("pattern").entered();
        if sync {
            self.synced = Some(key);
            self.sync(input, current);
            self.entry_ws.old = true;
        }
        self.work(input, start);
        if self.dirty {
            self.dirty = false;
            self.finish(input);
            self.refresh_zip_lines(input);
            self.find_entry(input);
            let (edges, mirrored) = (input.doc_edges, input.doc_mirrored);
            wheels_of(&self.slots, edges, mirrored, &mut self.wheels);
            if self.rebuild_view(input) {
                self.changed = true;
                self.tint_gen += 1;
            }
        } else if self.named_in != Some(input.lang) {
            self.rename(input);
        }
    }

    /// Tints the pieces on the body by the strain of their flattening (D35, point 5; plan
    /// M2-T18): each vertex takes the largest change of length of the triangles around it,
    /// red where the pattern has more fabric than the body, blue where it has less. Only the
    /// pieces whose flattening is done and is of the current cut; the others keep their plain
    /// colour. Runs only when the table or the draw of the pieces changed. The engine calls it
    /// in the pattern mode, after [`PatternScene::update`].
    pub fn tint(&mut self, pieces: &mut PieceScene) {
        let key = (pieces.draw().layout_revision(), self.tint_gen);
        if self.tinted == Some(key) {
            return;
        }
        let cuts = pieces.cuts();
        let vertices = pieces
            .last_cut()
            .map_or(0, |c| c.topo.vertex_count() as usize);
        if self.strain.len() < vertices {
            self.strain.resize(vertices, f32::NAN);
        }
        for slot in &self.slots {
            let flat = slot.job.flat();
            let faces = slot.mesh.topo.triangles();
            let ready = !slot.stale()
                && slot.trouble == Trouble::None
                && slot.from.is_some_and(|(c, _)| c == cuts)
                && flat.sigma.len() == faces.len();
            if !ready {
                pieces.tint(slot.id, |_| None);
                continue;
            }
            for (tri, &[s1, s2]) in faces.iter().zip(&flat.sigma) {
                let (more, less) = (s1 - 1.0, 1.0 - s2);
                let strain = if more >= less { more } else { -less };
                for &v in tri {
                    let Some(&c) = slot.mesh.source.get(v as usize) else {
                        continue;
                    };
                    // NaN (nothing yet) or smaller: this triangle's.
                    if let Some(at) = self.strain.get_mut(c as usize)
                        && (at.is_nan() || at.abs() < strain.abs())
                    {
                        *at = strain;
                    }
                }
            }
            let strain = &self.strain;
            pieces.tint(slot.id, |c| {
                strain.get(c as usize).copied().filter(|s| !s.is_nan())
            });
            for &c in &slot.mesh.source {
                if let Some(s) = self.strain.get_mut(c as usize) {
                    *s = f32::NAN;
                }
            }
        }
        self.tinted = Some((pieces.draw().layout_revision(), self.tint_gen));
    }

    /// Finds where the pieces with [`FlattenIssue::Tight`] pull the most, on the body:
    /// what the sentence of the warning tells to draw a dart from, marked where darts are drawn.
    /// Only of the pieces flattened on the current cut, as [`PatternScene::tint`].
    /// `drawing`: in the lines mode, where the darts are drawn, and taken back.
    pub fn find_tight(&mut self, body: &BodyScene, pieces: &PieceScene, drawing: bool) {
        let marks = &mut self.tight;
        std::mem::swap(&mut marks.points, &mut marks.was);
        marks.points.clear();
        let cuts = pieces.cuts();
        let mut waiting = false;
        for slot in &self.slots {
            let current = !slot.stale() && slot.from.is_some_and(|(c, _)| c == cuts);
            waiting |= !current;
            let ready = current && slot.trouble == Trouble::None;
            let Some(FlattenIssue::Tight { face, .. }) = slot.job.flat().issue.filter(|_| ready)
            else {
                continue;
            };
            // The middle of the face, in the face of the body it is a part of.
            let mesh = &slot.mesh;
            let tri = mesh.topo.triangles().get(face as usize);
            let (Some(tri), Some(&parent)) = (tri, mesh.parent.get(face as usize)) else {
                continue;
            };
            let corner = |v: u32| {
                let point = mesh.points.get(v as usize)?;
                point.on_face(body.topology(), parent)
            };
            if let [Some(a), Some(b), Some(c)] = tri.map(corner) {
                let mean = |i: usize| (a.uv[i] + b.uv[i] + c.uv[i]) / 3.0;
                marks.points.push(SurfacePoint {
                    face: parent,
                    uv: [mean(0), mean(1)],
                });
            }
        }
        marks.pulls = !marks.points.is_empty() || (marks.pulls && (waiting || drawing));
        if marks.points != marks.was {
            marks.revision = marks.revision.wrapping_add(1);
        }
    }

    /// The points of [`PatternScene::find_tight`], and how many times they changed.
    pub fn tight_points(&self) -> (&[SurfacePoint], u32) {
        (&self.tight.points, self.tight.revision)
    }

    /// A piece pulls too much, or did since the lines mode was entered: the marks follow the darts
    /// drawn there, outside the table too.
    pub fn pulls(&self) -> bool {
        self.tight.pulls
    }

    /// Whether the view changed since the last call.
    pub fn take_changed(&mut self) -> bool {
        std::mem::take(&mut self.changed)
    }

    /// Puts the pages of the PDF in the preview of the print, `None` while they are not known;
    /// `true` if the view changed.
    pub(crate) fn set_print_count(&mut self, count: Option<PdfPagesView>) -> bool {
        self.print_count = count;
        let Some(pages) = &mut self.view.pages else {
            return false;
        };
        let changed = pages.pdf != count;
        pages.pdf = count;
        changed
    }

    /// The `pattern` section: see [`PatternView`].
    pub fn view(&self) -> &PatternView {
        &self.view
    }

    /// The geometry buffer of [`PatternScene::view`]: `f32` pairs `x, y`, mm, y down.
    pub fn geometry(&self) -> &[f32] {
        &self.geometry
    }

    /// Pieces on the table whose flattening still has work to do, that the next updates will
    /// do: 0 while nobody looks at the table (the last update was not
    /// [`PatternInput::active`]), whatever was left when the table was left. That work starts
    /// again when the table is looked at again.
    pub fn pending(&self) -> u32 {
        if !self.active {
            return 0;
        }
        let n = self.slots.iter().filter(|s| s.todo != Todo::Idle).count();
        u32::try_from(n).unwrap_or(u32::MAX)
    }

    /// Flattenings started since the scene was made: what the tests count.
    pub fn flattens(&self) -> u64 {
        self.flattens
    }

    /// Flattenings started for piece `id` while it is on the table, and how many of them
    /// warm ([`FlattenJob::restart`]); `(0, 0)` for a piece that is not on the table.
    pub fn piece_flattens(&self, id: PieceId) -> (u64, u64) {
        self.slot(id).map_or((0, 0), |s| (s.flattens, s.warm))
    }

    /// The outline of piece `id` as shown, if it is on the table.
    pub fn outline(&self, id: PieceId) -> Option<&PatternPiece> {
        self.slot(id).map(|s| &s.outline)
    }

    /// The flattening of piece `id` as its job has it, if it is on the table.
    pub fn flat(&self, id: PieceId) -> Option<&mou_pattern::flatten::FlatPiece> {
        self.slot(id).map(|s| s.job.flat())
    }

    /// The mesh of piece `id`, if it is on the table.
    pub fn mesh(&self, id: PieceId) -> Option<&PieceMesh> {
        self.slot(id).map(|s| &s.mesh)
    }

    /// The garment of piece `id`, whose surface it is flattened from and placed on
    /// ([`BodyScene::positions_of`]): 0 but for garments apart, and for a piece not on the table.
    pub fn garment(&self, id: PieceId) -> u32 {
        self.slot(id).map_or(0, |s| s.garment)
    }

    /// The outline of piece `id` lengthened by the drops of the document, before any
    /// opening: what the table shows and the print prints when nothing is opened.
    pub fn hemmed(&self, id: PieceId) -> Option<&PatternPiece> {
        self.slot(id).map(|s| &s.fin.hemmed)
    }

    /// The outline of piece `id` lengthened by the drops and opened along the lines of the
    /// document whose opening is taken (D51): what the table shows and the print prints.
    pub fn opened(&self, id: PieceId) -> Option<&PatternPiece> {
        self.slot(id).map(|s| &s.fin.opened)
    }

    /// What each stretch of the opened outline of piece `id` ([`PatternScene::opened`]) is on
    /// the centre of the body (D49): one per stretch, `None` off the centre; an empty slice
    /// when the piece touches no centre or the mirror is off. `None` if the piece is not on
    /// the table. What the simulation reads (`mou_sim::mesh::MeshInput::centre`, M4-T03).
    pub fn centre_kinds(&self, id: PieceId) -> Option<&[Option<OutlineCentre>]> {
        self.slot(id)
            .map(|s| centre_view(&s.shown.kinds, s.fin.opened.edges.len()))
    }

    /// The centres of piece `id` that must be seams for the table to take it, when it refuses
    /// it on the fold ([`PatternRefusal::NotOnFold`]); none otherwise. The centre on the fold;
    /// of two, the back, and the front too where it goes under the crotch and so can never lie
    /// on a fold ([`HOOK_MM`]).
    pub fn centres_to_sew(&self, id: PieceId) -> [Option<CurveId>; 2] {
        let refused = self
            .view
            .pieces
            .iter()
            .any(|p| p.id == id && matches!(p.refused, Some(PatternRefusal::NotOnFold { .. })));
        let Some(slot) = self.slot(id).filter(|_| refused) else {
            return [None; 2];
        };
        let centre = &slot.centre;
        let folded = |curve: CurveId| {
            (0..centre.kinds.len())
                .any(|k| centre.line[k] == curve.0 && centre.kinds[k] == Some(OutlineCentre::Fold))
        };
        let (front, back) = (CurveId::CENTRE_FRONT, CurveId::CENTRE_BACK);
        let under = || {
            (0..centre.line.len())
                .filter(|&k| centre.line[k] == front.0)
                .filter_map(|k| run_low(&slot.mesh, &slot.pos, [to_u32(k); 2]))
                .any(|low| low < slot.crotch_y + HOOK_MM)
        };
        let sew_front = folded(front) && (!folded(back) || under());
        [sew_front.then_some(front), folded(back).then_some(back)]
    }

    /// Whether piece `id` takes no buttons along the centre `curve`, because it goes under the
    /// crotch: asked for them, it is sewn there ([`LapProblem::Crotch`](crate::LapProblem)).
    pub fn unbuttoned(&self, id: PieceId, curve: CurveId) -> bool {
        self.slot(id).is_some_and(|slot| {
            let centre = &slot.centre;
            let mut arcs = centre.line.iter().zip(&centre.unbuttoned);
            arcs.any(|(&line, &mm)| line == curve.0 && mm > 0)
        })
    }

    /// Whether a piece on the table goes under the crotch along the centre `curve`, as the front of
    /// trousers does. Of the garment as it is on the body, sewn there or not.
    pub fn under_crotch(&self, curve: CurveId) -> bool {
        self.slots.iter().any(|slot| {
            let arcs = slot.centre.line.iter().enumerate();
            arcs.filter(|&(_, &line)| line == curve.0)
                .filter_map(|(k, _)| run_low(&slot.mesh, &slot.pos, [to_u32(k); 2]))
                .any(|low| low < slot.crotch_y + HOOK_MM)
        })
    }

    /// Everything on the table is up to date and none of it is a preview: the table was
    /// looked at in the last update ([`PatternInput::active`]), synced with the cut of the
    /// current lines (or empty), and no piece has work left or shows a warm preview. What
    /// the garment on the body is built from (D69: never the preview).
    pub fn settled(&self) -> bool {
        self.active
            && !self.dirty
            && self.synced.is_some()
            && (self.slots.is_empty() || self.synced.is_some_and(|(_, _, current)| current))
            && self.slots.iter().all(|s| !s.stale())
    }

    /// Whether a hem let down is cut wider than its sides go, to go round the body
    /// ([`super::cover`]).
    pub(crate) fn widens_hems(&self) -> bool {
        self.slots.iter().any(|s| s.fin.made.covered)
    }

    /// What the tests count: openings of piece `id` written while it is on the table (0 for
    /// a piece that is not).
    pub fn piece_openings(&self, id: PieceId) -> u64 {
        self.slot(id).map_or(0, |s| s.fin.opened_gen)
    }

    /// The turn of the opening of piece `piece` along `curve` at `ratio`, degrees, its other
    /// openings taken as they are, as [`PatternEdgeView::turn_deg`] would say it: for a hem
    /// the fan of the piece (D59), for another edge how far it turns. `None` if the piece is
    /// not on the table, has no outline, nothing along the line to open, or does not take
    /// that ratio, and at ratio 1. Does not allocate once the buffers have grown.
    pub fn spread_turn(&mut self, piece: PieceId, curve: CurveId, ratio: f64) -> Option<f64> {
        let done = self.spread_trial(piece, curve, ratio)?;
        if done.is_none() {
            return None;
        }
        let i = self.slots.binary_search_by_key(&piece, |s| s.id).ok()?;
        let slot = &self.slots[i];
        Some(if along_hem(&slot.outline, &slot.fin.hems, curve.0) {
            done.fan_deg
        } else {
            done.turn_deg
        })
    }

    /// The fan of piece `piece` along `curve` opened by `ratio` (D59: degrees between its two
    /// sides, [`Spread::fan_deg`]), its other openings taken as they are; at ratio 1 its fan
    /// as it is. `None` as [`PatternScene::spread_turn`] but at ratio 1. What the drag of the
    /// fan of a hem reads at its `down`. Does not allocate once the buffers have grown.
    pub fn spread_fan(&mut self, piece: PieceId, curve: CurveId, ratio: f64) -> Option<f64> {
        self.spread_trial(piece, curve, ratio).map(|d| d.fan_deg)
    }

    /// Piece `piece` opened along `curve` by `ratio` on a copy of its lengthened outline, its
    /// other lines opened as the last decision took them (in key order): what that opening
    /// did, with the fan of the piece as it is at ratio 1 (`base_fan`).
    fn spread_trial(&mut self, piece: PieceId, curve: CurveId, ratio: f64) -> Option<Spread> {
        let i = self.slots.binary_search_by_key(&piece, |s| s.id).ok()?;
        let slot = &self.slots[i];
        if slot.fin.hemmed.is_empty() {
            return None;
        }
        let ws = &mut self.fin_ws;
        copy_piece(&slot.fin.hemmed, &mut ws.trial);
        let others = slot
            .fin
            .taken
            .iter()
            .copied()
            .filter(|&(c, _)| c != curve.0);
        let lines = Merged {
            pending: Some((curve.0, ratio)),
            inner: others.peekable(),
        };
        for (c, r) in lines {
            // The ratios taken for a fan may be above ×6 (`spread_at`); `ratio` is not.
            let done = if c == curve.0 {
                spread(&mut ws.trial, c, r, slot.rigid(c), &mut ws.spread)
            } else {
                spread_at(&mut ws.trial, c, r, slot.rigid(c), &mut ws.spread)
            };
            if c != curve.0 {
                continue;
            }
            let done = done.ok()?;
            if !done.is_none() {
                return Some(done);
            }
            let fan_deg = base_fan(&ws.trial, c, slot.rigid(c), &mut ws.spread).ok()?;
            return Some(Spread {
                fan_deg,
                ..Spread::default()
            });
        }
        None
    }

    /// What the tests of the cache of the fans count: the fans piece `id` derived
    /// (`spread_to_fan`) since it is on the table; 0 for a piece that is not.
    pub fn fans_derived(&self, id: PieceId) -> u64 {
        self.slot(id).map_or(0, |s| s.fin.fans_derived)
    }

    /// The cut line of piece `id`, in the frame of its outline; empty if it has none.
    pub fn cut_line(&self, id: PieceId) -> Option<&CutLine> {
        self.slot(id).map(|s| &s.fin.cut)
    }

    /// The notches of piece `id` as they are drawn on its cut line (or across its seam line
    /// without a margin), in the frame of its outline: what the print draws.
    pub fn notches(&self, id: PieceId) -> Option<&[NotchMark]> {
        self.slot(id).map(|s| s.fin.marks.as_slice())
    }

    /// Why the pattern cannot be printed as it is now, or `None`. `pieces` and `doc_pieces`
    /// are those of the last [`PatternScene::update`]. With `settled`, a piece whose
    /// flattening is not done, or is a preview, stops the print too: the export settles
    /// everything first, so it never happens there. See [`NotPrintable`].
    pub fn not_printable(
        &self,
        pieces: &PieceScene,
        doc_pieces: &Pieces,
        settled: bool,
    ) -> Option<NotPrintable> {
        not_printable(&self.slots, &self.slot_seam, pieces, doc_pieces, settled)
    }

    /// Writes the PDF of the pieces on the table on `paper` into `out` (D38, M2-T30), in the
    /// order of the seams, with the names and copies of the document; the number of pages.
    /// The names come from `doc.pieces`, the free edges gathered from `doc.edges`, the copies
    /// from `mirrored` (those of the mirror when it is on).
    /// The scene must be settled: no curve stale, every flattening done (the engine brings
    /// it there first). Allocates: it is not a frame.
    ///
    /// # Errors
    ///
    /// What stops the print ([`PatternScene::not_printable`], then the layout); `out` is
    /// then empty.
    #[cold]
    #[inline(never)]
    pub fn write_pdf(
        &self,
        paper: SheetPaper,
        pieces: &PieceScene,
        doc: &crate::Document,
        mirrored: &Mirrored,
        meta: &mou_io::pdf::PrintMeta<'_>,
        mut out: Option<&mut Vec<u8>>,
    ) -> Result<PdfPagesView, NotPrintable> {
        let (doc_pieces, doc_edges) = (&doc.pieces, &doc.edges);
        if let Some(out) = &mut out {
            out.clear();
        }
        if let Some(why) = self.not_printable(pieces, doc_pieces, true) {
            return Err(why);
        }
        // The names as the UI shows them: its own, or "Piece N" in list order.
        let names: Vec<String> = self
            .seam_slot
            .iter()
            .map(|&i| print_name(doc_pieces, self.slots[i as usize].id, meta.lang))
            .collect();
        // The free edges gathered (M3-T26b): no seam says so, the piece does.
        let gathers: Vec<Vec<Option<PrintGather>>> = self
            .seam_slot
            .iter()
            .map(|&i| free_gathers(&self.slots[i as usize], doc_edges))
            .collect();
        let mut list = Vec::with_capacity(self.seam_slot.len());
        print_list(
            &self.slots,
            &self.seam_slot,
            |k| names[k].as_str(),
            &gathers,
            mirrored,
            &mut list,
        );
        list.extend(self.extra_prints());
        let mut sheet = Sheet::new();
        if let Err(err) = layout(&list, paper, &mut SheetWorkspace::new(), &mut sheet) {
            return Err(sheet_refusal(err, &self.slots, &self.seam_slot));
        }
        let table = &self.seam_table;
        let done = match &mut out {
            Some(out) => mou_io::pdf::write_pdf(&list, table, &sheet, meta, out)
                .map(|pages| PdfPagesView::of(pages, &sheet)),
            None => mou_io::pdf::count_pages(&list, table, &sheet, meta)
                .map(|count| PdfPagesView::of(count.total(), &sheet)),
        };
        done.map_err(|err| {
            // The layout is of these pieces: never.
            tracing::error!(%err, "the PDF was not written");
            if let Some(out) = out {
                out.clear();
            }
            NotPrintable::NoPieces {}
        })
    }

    /// Keeps in `out` what the print of the table needs (M5-T09): why it does not print (as
    /// [`PatternScene::print_state`] says it: what stops it, or the first warning that is not
    /// a note), or the pieces in the order of the seams with what [`PatternScene::write_pdf`]
    /// prints of them, the image of the seed of each ([`PatternScene::seed_image`]), and the
    /// seam table. `mirror`: for a garment drawn without it ([`PatternScene::middles`]). The table must be settled. Names, copies and gathered edges as
    /// [`PatternScene::write_pdf`] takes them. Reuses the buffers of `out`.
    #[cold]
    #[inline(never)]
    pub(crate) fn copy_print(
        &self,
        pieces: &PieceScene,
        doc: &crate::Document,
        mirrored: &Mirrored,
        (body, mirror): (&BodyScene, Option<&super::MirrorScene>),
        out: &mut super::nest::SizePrint,
    ) {
        use super::nest::SizeBlock;
        out.notes.clear();
        out.notes.extend(self.warnings().filter(|w| w.is_note()));
        out.block = match self.not_printable(pieces, &doc.pieces, true) {
            Some(why) => Some(SizeBlock::Blocked(why)),
            None => self
                .warnings()
                .find(|w| !w.is_note())
                .map(SizeBlock::Warning),
        };
        if out.block.is_some() {
            out.pieces.clear();
            return;
        }
        out.seams.clone_from(&self.seam_table);
        out.hem = self.has_hem();
        out.middles = mirror.map_or_else(Vec::new, |mirror| self.middles(mirror, body));
        out.openings.clone_from(&self.openings);
        out.entry = self.entry;
        out.closures.clone_from(&self.closures);
        out.slits.clone_from(&self.slits.set);
        out.bands.clone_from(&self.bands);
        out.facings.clone_from(&self.facings);
        out.collars.clone_from(self.collars());
        out.laps.clone_from(self.laps());
        out.flies.clone_from(self.flies());
        out.flounces.clone_from(self.flounces());
        out.pockets.clone_from(&self.pockets.set);
        out.bags.clone_from(&self.pockets.cuts);
        out.pieces
            .resize_with(self.seam_slot.len(), super::nest::PrintCopy::default);
        for (copy, &i) in out.pieces.iter_mut().zip(&self.seam_slot) {
            let slot = &self.slots[i as usize];
            copy.id = slot.id;
            copy.piece.clone_from(&slot.fin.opened);
            copy.cut.clone_from(&slot.fin.cut);
            copy.marks.clone_from(&slot.fin.marks);
            copy.centre.clear();
            copy.centre
                .extend_from_slice(centre_view(&slot.shown.print, slot.outline.edges.len()));
            copy.gather = free_gathers(slot, &doc.edges);
            copy.mirrored_pair = mirrored.copies(slot.id) == Copies::MirroredPair;
            copy.seed = doc
                .pieces
                .get(slot.id)
                .and_then(|p| self.seed_image(slot.id, p.seed, body));
        }
    }

    /// Where the middle of the body is on the pieces of the print, in the order of the seams, for a
    /// garment drawn without the mirror (`scene::middle`).
    pub(crate) fn middles(&self, mirror: &super::MirrorScene, body: &BodyScene) -> Vec<CentreMark> {
        let mut out = Vec::new();
        for (k, &i) in (0..).zip(&self.seam_slot) {
            let slot = &self.slots[i as usize];
            if slot.outline_mesh == slot.mesh_gen {
                let on = (body.topology(), body.positions_of(slot.garment));
                let piece = (&slot.mesh, &slot.fin.opened);
                super::middle::marks_of(k, piece, mirror, on, &mut out);
            }
        }
        out
    }

    /// Where the seed of piece `id` (the point of the body it was made with, `seed`) is on
    /// its outline, in the frame of the outline, mm (M5-T09: the point the sizes of a nested
    /// print are laid on, D111): the point of the flattening of the triangle of the piece the
    /// seed is in, by its barycentric coordinates on the body `body` (that of the table),
    /// turned and moved as the outline is. The lengthening of a hem and the opening of a
    /// line keep the frame of the outline; an opening that turns the part of the seed leaves
    /// it where it was before. `None` for a piece not on the table, or a seed not on it.
    /// Allocates nothing.
    pub fn seed_image(&self, id: PieceId, seed: crate::Anchor, body: &BodyScene) -> Option<DVec2> {
        let slot = self.slot(id)?;
        let outline = &slot.outline;
        if outline.is_empty() || slot.outline_mesh != slot.mesh_gen {
            return None;
        }
        let mesh = &slot.mesh;
        let flat = slot.job.flat();
        // As `write_outline`: turned to its grain, then y down.
        let dir = slot.grain;
        let to_outline = |p: DVec2| {
            let p = dir.map_or(p, |u| {
                DVec2::new(u.y * p.x - u.x * p.y, u.x * p.x + u.y * p.y)
            });
            DVec2::new(p.x, -p.y)
        };
        // The corner the outline was moved by, from one of its points that is a rim vertex
        // as it is (a welded point is the middle of two).
        let welded = |at: u32| outline.welds.iter().any(|w| w.contains(&at));
        let on_rim = (0..outline.points.len()).find(|&at| {
            (outline.rim_at[at] as usize) < mesh.rim.len()
                && !welded(u32::try_from(at).unwrap_or(0))
        })?;
        let vertex = mesh.rim[outline.rim_at[on_rim] as usize] as usize;
        let low = to_outline(*flat.uv.get(vertex)?) - outline.points[on_rim];
        // The seed on the body, and the triangle of the piece it is in: among those that are
        // parts of its face, the one it is most inside.
        let point = body
            .surface_point(seed)?
            .position(body.topology(), body.positions_of(slot.garment))
            .as_dvec3();
        let face = mou_mesh::FaceId(seed.face);
        let indices = mesh.topo.indices();
        let mut best: Option<(f64, [usize; 3], [f64; 3])> = None;
        for (tri, _) in mesh.parent.iter().enumerate().filter(|&(_, &p)| p == face) {
            let corners = indices.get(3 * tri..3 * tri + 3)?;
            let corners = [
                corners[0] as usize,
                corners[1] as usize,
                corners[2] as usize,
            ];
            let at = [
                *slot.pos.get(corners[0])?,
                *slot.pos.get(corners[1])?,
                *slot.pos.get(corners[2])?,
            ];
            let Some(weights) = barycentric(point, at) else {
                continue;
            };
            let inside = weights[0].min(weights[1]).min(weights[2]);
            if best.is_none_or(|(most, ..)| inside > most) {
                best = Some((inside, corners, weights));
            }
        }
        let (inside, corners, weights) = best?;
        // A seed on the body is in its region: a little outside is the rounding of f32.
        if inside < -1e-3 {
            return None;
        }
        let image_of = |k: usize| flat.uv.get(corners[k]).map(|&p| to_outline(p) - low);
        let image =
            image_of(0)? * weights[0] + image_of(1)? * weights[1] + image_of(2)? * weights[2];
        image.is_finite().then_some(image)
    }

    /// What is open on the table that does not stop the print (M2 review M3), as the view
    /// last shown says it: what `exportReady` carries. See [`PrintWarning`]. Allocates: for
    /// the export only.
    #[cold]
    #[inline(never)]
    pub fn print_warnings(&self) -> Vec<PrintWarning> {
        let mut out = Vec::new();
        out.extend(self.warnings());
        out
    }

    /// The list of [`PatternScene::print_warnings`], in its order, without writing it anywhere.
    fn warnings(&self) -> impl Iterator<Item = PrintWarning> + '_ {
        warnings_of(
            &self.slots,
            &self.view.seams,
            &self.closures,
            &self.seam_slot,
            self.hem_narrow(),
        )
    }

    /// The warning of a hem let down that does not go round the body under it (`hemNarrow`).
    fn hem_narrow(&self) -> Option<PrintWarning> {
        hem_narrow(
            self.entry.as_ref(),
            &self.entry_ws.rings,
            &self.seam_slot,
            &self.slots,
        )
    }

    /// "Pronto per la stampa" as the print bar says it, without the paper: the table is
    /// [`settled`](PatternScene::settled), nothing stops the print
    /// ([`PatternScene::not_printable`] of a settled table, then the layout of the preview if
    /// one is open), and no warning is open but the notes (`snug`, `loose`:
    /// [`PrintWarning::is_note`]). `false` while nobody looks at the table. Allocates nothing.
    pub fn ready_to_print(&self, pieces: &PieceScene, doc_pieces: &Pieces) -> bool {
        self.print_missing(pieces, doc_pieces).is_none()
    }

    /// The note `snug` of the piece that pulls most, as the table shows it (its `issue` and
    /// `tightPct`); `None` when no piece has it. Allocates nothing.
    pub fn tightest_snug(&self) -> Option<SnugNote> {
        self.slots
            .iter()
            .filter(|s| s.issue == Some(FlattenIssueKind::Snug))
            .max_by(|a, b| a.tight_pct.total_cmp(&b.tight_pct))
            .map(|s| SnugNote {
                piece: s.id,
                pct: s.tight_pct,
            })
    }

    /// The first thing that keeps the pattern from being [ready to print](Self::ready_to_print),
    /// with the piece and the edge to select (M5-T10); `None` when it is ready. In this order:
    /// the table not [`settled`](PatternScene::settled) (`preparing`, or `noPieces` when the
    /// document has no piece to print); what stops the print ([`PatternScene::not_printable`]);
    /// the paper of the print preview (`PagesView::blocked`); the first warning that is not a
    /// note, in the order of the warnings of the preview. Allocates nothing.
    pub fn print_missing(&self, pieces: &PieceScene, doc_pieces: &Pieces) -> Option<PrintMissing> {
        let blocked = |why: NotPrintable| PrintMissing {
            why: PrintMissingWhy::Blocked { why },
            piece: why.piece(),
            curve: self.blocked_curve(why),
        };
        if !self.settled() {
            return Some(match self.not_printable(pieces, doc_pieces, false) {
                Some(why @ NotPrintable::NoPieces {}) => blocked(why),
                _ => PrintMissing {
                    why: PrintMissingWhy::Preparing {},
                    piece: None,
                    curve: None,
                },
            });
        }
        if let Some(why) = self.not_printable(pieces, doc_pieces, true) {
            return Some(blocked(why));
        }
        if let Some(why) = self.view.pages.as_ref().and_then(|pages| pages.blocked) {
            return Some(blocked(why));
        }
        let warning = self.warnings().find(|w| !w.is_note())?;
        let (piece, curve) = match warning {
            PrintWarning::SeamOff { label, .. } => self
                .view
                .seams
                .iter()
                .find(|s| s.label == label && s.diff_mm.is_some())
                .map_or((None, None), |seam| {
                    let side = seam.sides[0];
                    (Some(side.piece), self.edge_curve(side.piece, side.edge))
                }),
            PrintWarning::Tight { piece, .. }
            | PrintWarning::EdgeOff { piece }
            | PrintWarning::Snug { piece, .. }
            | PrintWarning::Loose { piece, .. } => (Some(piece), None),
            PrintWarning::HemNarrow { piece, curve, .. }
            | PrintWarning::ClosureShort { piece, curve, .. } => (Some(piece), Some(curve)),
        };
        Some(PrintMissing {
            why: PrintMissingWhy::Warning { warning },
            piece,
            curve,
        })
    }

    /// The line of the edge to select for a refusal of the print: that of the hem or the
    /// opening refused; for a centre not on the fold, the centre edge of the piece on the fold
    /// (the back first), or its first centre edge.
    fn blocked_curve(&self, why: NotPrintable) -> Option<CurveId> {
        match why {
            NotPrintable::HemRefused { curve, .. } | NotPrintable::SpreadRefused { curve, .. } => {
                Some(curve)
            }
            NotPrintable::NotOnFold { piece, .. } => {
                let view = self.view.pieces.iter().find(|p| p.id == piece)?;
                let centres = || view.edges.iter().filter(|e| e.centre.is_some());
                let fold = |e: &&PatternEdgeView| e.kind == PatternEdgeKind::Fold;
                centres()
                    .find(|e| fold(e) && e.centre == Some(CurveId::CENTRE_BACK))
                    .or_else(|| centres().find(fold))
                    .or_else(|| centres().next())
                    .map(|e| e.curve)
            }
            _ => None,
        }
    }

    /// The line of edge `edge` of piece `piece` in the view.
    fn edge_curve(&self, piece: PieceId, edge: u32) -> Option<CurveId> {
        let view = self.view.pieces.iter().find(|p| p.id == piece)?;
        view.edges.get(edge as usize).map(|e| e.curve)
    }

    /// How the print comes out without a paper, the conditions of the print bar: `blocked`
    /// if something stops it ([`PatternScene::not_printable`] of a settled table), `warn` if
    /// a warning is open that is not a note ([`PrintWarning::is_note`]), `ok` otherwise;
    /// `None` while the table is not [`settled`](PatternScene::settled). What the check of
    /// the sizes reads (M5-T08). Allocates nothing.
    pub fn print_state(&self, pieces: &PieceScene, doc_pieces: &Pieces) -> Option<SizeState> {
        if !self.settled() {
            return None;
        }
        Some(if self.not_printable(pieces, doc_pieces, true).is_some() {
            SizeState::Blocked
        } else if self.warnings().all(PrintWarning::is_note) {
            SizeState::Ok
        } else {
            SizeState::Warn
        })
    }

    /// Some warning of the print is a seam whose sides differ ([`PrintWarning::SeamOff`]).
    pub fn seam_off(&self) -> bool {
        self.warnings()
            .any(|w| matches!(w, PrintWarning::SeamOff { .. }))
    }

    /// The largest difference between the two sides of a seam or a dart as sewn, mm, of the
    /// seams of the view (`SeamView::sewn_mm`); 0 without seams. A side not measured (not a
    /// number) is left out.
    pub fn worst_seam_mm(&self) -> f64 {
        self.view
            .seams
            .iter()
            .map(|s| (s.sewn_mm[1] - s.sewn_mm[0]).abs())
            .filter(|d| d.is_finite())
            .fold(0.0, f64::max)
    }

    /// Some piece of the seam table has a hem (a free edge with the piece above it) that is not sewn
    /// with something else, a flounce or the elastic in it: the order of sewing ends with it ([`PatternView::sewing`], the cover of the PDF).
    pub fn has_hem(&self) -> bool {
        self.seam_slot.iter().any(|&i| {
            let fin = &self.slots[i as usize].fin;
            // A border with a band is not turned up, and one with an elastic has a step of its own.
            let elastic = |k: usize| fin.turned.get(k).is_some_and(|&mm| mm > 0.0);
            let bare = |k: usize| fin.banded.get(k) != Some(&true) && !elastic(k);
            fin.hems.iter().enumerate().any(|(k, &hem)| hem && bare(k))
        })
    }

    /// The seams of the pieces on the table, as last found. Piece `k` of its sides and
    /// notches is the `k`-th piece of [`PatternScene::seam_pieces`].
    pub fn seams(&self) -> &SeamTable {
        &self.seam_table
    }

    /// The pieces the seams were found for, in the order of [`PatternScene::seams`].
    pub fn seam_pieces(&self) -> impl Iterator<Item = PieceId> + '_ {
        self.seam_slot.iter().map(|&i| self.slots[i as usize].id)
    }

    /// What the tests count: lengthenings and cut lines made for piece `id` while it is on
    /// the table (`(0, 0)` for a piece that is not).
    pub fn piece_finishes(&self, id: PieceId) -> (u64, u64) {
        self.slot(id)
            .map_or((0, 0), |s| (s.fin.hems_made, s.fin.cuts_made))
    }

    /// How many times the seams were found since the scene was made.
    pub fn seam_tables(&self) -> u64 {
        self.seams_made
    }

    /// Cut lines made since the scene was made, for the pieces on the table.
    pub fn cut_lines(&self) -> u64 {
        self.slots.iter().map(|s| s.fin.cuts_made).sum()
    }

    /// The piece that refuses a drop of `mm` along `curve`, the other settings as in
    /// `edges`: one with a hem along the line whose outline would cross itself, or that
    /// would then refuse a drop it takes now (the drops hold for all their pieces or for
    /// none, [`decide`]). `None` if every piece takes it. What the hem drag asks before it
    /// sets a drop (M2-T25): the drag stops at the last drop that fits for every piece.
    /// Does not allocate once the buffers have grown.
    pub fn hem_refusal(&mut self, curve: CurveId, mm: f64, edges: &Edges) -> Option<PieceId> {
        let others = edges
            .drops()
            .map(|(c, m)| (c.0, m))
            .filter(|&(c, _)| c != curve.0);
        let drops = Merged {
            pending: Some((curve.0, mm)),
            inner: others.peekable(),
        };
        decide(
            &mut self.slots,
            drops,
            edges,
            true,
            None,
            &mut self.fin_ws,
            &mut self.trial_refused,
        );
        let now = &self.hem_refused;
        self.trial_refused
            .iter()
            .find(|&&(c, _)| c == curve.0 || now.binary_search_by_key(&c, |r| r.0).is_err())
            .map(|&(_, piece)| piece)
    }

    /// The piece that would refuse a drop it takes now if the fan of the hem along `curve` were
    /// `deg` degrees (`None`: closed); `None` if every drop taken stays (M7). The drops are
    /// decided again as [`decide`] does, for all their pieces or for none, so a drop refused now
    /// may come back; the outlines are left in the `work` of the slots. Nothing to decide, and
    /// `None`, where no drop depends on a fan. Does not allocate once the buffers have grown.
    pub fn fan_hem_refusal(
        &mut self,
        curve: CurveId,
        deg: Option<f64>,
        edges: &Edges,
    ) -> Option<PieceId> {
        if !self.slots.iter().any(|s| s.fin.made.narrow) {
            return None;
        }
        decide(
            &mut self.slots,
            edges.drops().map(|(c, mm)| (c.0, mm)),
            edges,
            true,
            Some((curve.0, deg)),
            &mut self.fin_ws,
            &mut self.trial_refused,
        );
        let now = &self.hem_refused;
        self.trial_refused
            .iter()
            .find(|&&(c, _)| now.binary_search_by_key(&c, |r| r.0).is_err())
            .map(|&(_, piece)| piece)
    }

    /// Whether the fan of the hem along `curve` could be `deg` degrees (D59), the other
    /// openings of each piece as the last decision took them: the first piece, in the order
    /// of the slots, with a hem along the line and "Arriccia" off that would refuse it,
    /// opening its lines in key order on a copy of its lengthened outline, with why and, if
    /// the piece says it, the widest fan it takes ([`FanRefusal`]). A line after `curve` that
    /// the opening would make the piece refuse refuses it too. What the drag of a fan checks
    /// before it writes, as [`PatternScene::hem_refusal`] for a drop (M3 review C, M1). Does
    /// not allocate once the buffers have grown. Where drops depend on the fan the pieces are
    /// lengthened again for it ([`PatternScene::fan_hem_refusal`], M7).
    pub fn fan_refusal(&mut self, curve: CurveId, deg: f64, edges: &Edges) -> Option<FanRefusal> {
        if let Some(piece) = self.fan_hem_refusal(curve, Some(deg), edges) {
            return Some(FanRefusal {
                piece,
                why: SpreadProblem::Crossing,
                most: None,
            });
        }
        let ws = &mut self.fin_ws;
        for slot in &self.slots {
            if slot.fin.hemmed.is_empty()
                || !along_hem(&slot.outline, &slot.fin.hems, curve.0)
                || slot.gathered(edges, curve)
            {
                continue;
            }
            // Where a drop of the piece depends on the fan, as it was just decided again.
            let again = slot.fin.made.narrow && !slot.fin.work.is_empty();
            let from = if again {
                &slot.fin.work
            } else {
                &slot.fin.hemmed
            };
            copy_piece(from, &mut ws.trial);
            let fin = &slot.fin;
            let others = fin.taken.iter().copied().filter(|&(c, _)| c != curve.0);
            let lines = Merged {
                pending: Some((curve.0, deg)),
                inner: others.peekable(),
            };
            for (c, r) in lines {
                let rigid = slot.rigid(c);
                let done = if c == curve.0 {
                    spread_to_fan(&mut ws.trial, c, deg, rigid, &mut ws.spread).map(|_| ())
                } else {
                    spread_at(&mut ws.trial, c, r, rigid, &mut ws.spread).map(|_| ())
                };
                match done {
                    Ok(()) | Err(SpreadError::Edge) => {}
                    // Lines before it were taken on this very outline.
                    Err(_) if c < curve.0 => {}
                    Err(err) => {
                        return Some(FanRefusal {
                            piece: slot.id,
                            why: spread_problem(err),
                            most: if c == curve.0 {
                                ws.spread.fan_most()
                            } else {
                                None
                            },
                        });
                    }
                }
            }
        }
        None
    }

    /// Tests only: gives piece `id` the issue `issue`, as if its flattening had found it.
    #[cfg(test)]
    pub(crate) fn force_issue(&mut self, id: PieceId, issue: FlattenIssueKind) {
        if let Ok(i) = self.slots.binary_search_by_key(&id, |s| s.id) {
            self.slots[i].issue = Some(issue);
        }
    }

    fn slot(&self, id: PieceId) -> Option<&Slot> {
        self.slots
            .binary_search_by_key(&id, |s| s.id)
            .ok()
            .map(|i| &self.slots[i])
    }

    /// The slots of the pieces that are `Ok`, their inputs compared and their work decided.
    fn sync(&mut self, input: &PatternInput<'_>, current: bool) {
        self.syncs += 1;
        // The letters follow the arcs of the cut, and the pieces may be others: so may the
        // legs of the V darts.
        self.redo.seams = true;
        self.redo.legs = true;
        self.dirty = true;
        self.assign(input);
        let pieces = input.pieces;
        let Some(cut) = pieces.last_cut() else {
            return;
        };
        let at = SyncAt {
            cut,
            cuts: pieces.cuts(),
            body: input.body,
            current,
            syncs: self.syncs,
            pieces,
            edges: input.doc_edges,
            mirror: input.mirror,
        };
        let seeds = input.doc_pieces.seeds();
        for slot in &mut self.slots {
            if let Some(region) = pieces.region(slot.id) {
                // A new garment is a new body: the positions are taken again with it.
                let seed = input.doc_pieces.index(slot.id).map(|i| seeds[i]);
                slot.garment = seed.map_or(0, |seed| input.body.garment_at(seed));
                self.dirty |= slot.sync(&at, region, &mut self.piece_ws);
                if slot.outline_cut == at.cuts && refresh_kinds(slot, pieces) {
                    self.dirty = true;
                }
            }
        }
    }

    /// The centres of every slot after a change of the settings of the edges or of the mirror
    /// (D49): a piece whose fold changes is flattened again, one whose centre is sewn
    /// instead of open (or the reverse) only has its seams found again. A new cut does this
    /// in [`PatternScene::sync`].
    fn refresh_centres(&mut self, input: &PatternInput<'_>) {
        let pieces = input.pieces;
        for slot in &mut self.slots {
            let (edges, body) = (input.doc_edges, input.body);
            if slot.refresh_centre(pieces, edges, input.mirror, body, self.syncs) {
                self.redo.seams = true;
                if slot.outline_cut == pieces.cuts() {
                    refresh_kinds(slot, pieces);
                }
            }
        }
    }

    /// One slot per `Ok` piece, by id (the document has them sorted); the slots of the pieces
    /// that left go to the spares, a piece that comes back gets its own again.
    fn assign(&mut self, input: &PatternInput<'_>) {
        let mut k = 0;
        for &id in input.doc_pieces.ids() {
            if input.pieces.status(id).0 != PieceStatus::Ok {
                continue;
            }
            while self.slots.get(k).is_some_and(|s| s.id < id) {
                let gone = self.slots.remove(k);
                self.spare.push(gone);
                self.dirty = true;
                self.redo.hem = true;
                self.redo.spread = true;
            }
            if self.slots.get(k).is_none_or(|s| s.id != id) {
                let slot = match self.spare.iter().position(|s| s.id == id) {
                    Some(i) => self.spare.swap_remove(i),
                    None => self.spare.pop().map_or_else(
                        || Slot::new(id),
                        |mut s| {
                            s.reuse(id);
                            s
                        },
                    ),
                };
                self.slots.insert(k, slot);
                self.dirty = true;
                self.redo.hem = true;
                self.redo.spread = true;
            }
            k += 1;
        }
        while self.slots.len() > k {
            if let Some(gone) = self.slots.pop() {
                self.spare.push(gone);
                self.dirty = true;
                self.redo.hem = true;
                self.redo.spread = true;
            }
        }
    }

    /// Takes the pieces in turn until the budget is spent. See the [module docs](self).
    fn work(&mut self, input: &PatternInput<'_>, start: Option<f64>) {
        let (pieces, focus, clock, paced) = (input.pieces, input.focus, input.clock, input.paced);
        let (start, budget_ms) = (start.unwrap_or(0.0), input.budget_ms);
        let over = || clock.is_some_and(|now| now() - start >= budget_ms);
        self.order.clear();
        let n = self.slots.len();
        self.order.extend(
            (0..n)
                .filter(|&i| self.slots[i].todo != Todo::Idle)
                .map(|i| u32::try_from(i).unwrap_or(u32::MAX)),
        );
        if self.order.is_empty() {
            return;
        }
        let cursor = self.cursor % n.max(1);
        let slots = &self.slots;
        // The focus, then the latest touched, then in turn from the cursor.
        self.order.sort_unstable_by_key(|&i| {
            let s = &slots[i as usize];
            let turn = (i as usize + n - cursor) % n;
            (Some(s.id) != focus, u64::MAX - s.touched, turn)
        });
        let cuts_of = |slot: &Slot| slot.from.map_or(u64::MAX, |(c, _)| c);
        // Only for a paced update: the others read the clock once per unit.
        let paced = clock.filter(|_| paced);
        let mut first = true;
        for k in 0..self.order.len() {
            let i = self.order[k] as usize;
            if !first && over() {
                break;
            }
            let slot = &mut self.slots[i];
            let mut pace = UnitClock {
                clock: paced,
                end: start + budget_ms,
                faces: f64::from(slot.mesh.topo.face_count()),
                per_face: &mut self.pace,
            };
            let mut moved = false;
            if let Todo::Start { warm } = slot.todo {
                if !first && !pace.fits(Unit::Start) {
                    break;
                }
                let began = pace.now();
                slot.start(warm);
                pace.took(Unit::Start, began);
                first = false;
                self.flattens += 1;
                moved = true;
            }
            let mut done = slot.todo == Todo::Idle;
            while slot.todo == Todo::Steps {
                // While a piece settles what it shows is its preview, which stays as it is
                // until the settling is over (M3-T13b): nothing to draw again in between.
                let settling = slot.job.stage() == FlattenStage::Settling;
                if paced.is_some() {
                    let unit = next_unit(&slot.job);
                    if !first && !pace.fits(unit) {
                        break;
                    }
                    let began = pace.now();
                    done = paced_unit(&mut slot.job, unit);
                    pace.took(unit, began);
                    first = false;
                } else {
                    done = slot.job.advance(STEPS_PER_READING);
                }
                moved |= done || !settling;
                if done {
                    slot.todo = Todo::Idle;
                    break;
                }
                if paced.is_none() && over() {
                    break;
                }
            }
            // Nobody sees the table of a service engine: an outline only of a finished piece.
            moved &= done || paced.is_none();
            first = false;
            if moved {
                write_outline(slot, &mut self.outline_ws);
                slot.outline_gen += 1;
                // Its legs are found again on it, before its hems (`finish`).
                self.redo.legs = true;
                slot.outline_cut = cuts_of(slot);
                if slot.outline_cut == pieces.cuts() {
                    refresh_kinds(slot, pieces);
                } else {
                    slot.kinds.clear();
                    slot.kinds
                        .extend(slot.outline.edges.iter().map(|_| PatternEdgeKind::Free));
                }
                if done {
                    let flat = slot.job.flat();
                    slot.issue = if slot.trouble == Trouble::NoFlat {
                        Some(FlattenIssueKind::Failed)
                    } else {
                        flat.issue.map(issue_kind)
                    };
                    slot.tight_pct = 100.0 * flat.tight;
                    slot.loose_pct = 100.0 * flat.loose;
                }
                self.dirty = true;
                self.cursor = i;
            }
        }
    }

    /// The finish of every slot, then the seams of the garment and the notches. See the
    /// [module docs](self).
    fn finish(&mut self, input: &PatternInput<'_>) {
        let edges = input.doc_edges;
        let mut done = Sewn::default();
        self.open_and_sew(input, &mut done);
        self.find_on_seams(input, &mut done);
        // The elastics open borders that only the seams tell: once more if they are others than those
        // of the finish before. Which borders they are does not depend on how much they are opened.
        if self.elastics_moved(input) {
            self.open_and_sew(input, &mut done);
            self.find_on_seams(input, &mut done);
        }
        let Sewn {
            hem,
            seams: seams_now,
            mut on_seams,
        } = done;
        let pockets = self.find_pockets(input);
        self.plan_laps(input.body);
        let mut cut = false;
        for slot in &mut self.slots {
            cut |= slot.finish_cut(edges, &mut self.fin_ws);
        }
        let laps = self.cut_laps(input);
        // The bands were cut for the laps of the finish before: a row now refused, or no longer,
        // has another band. Where it is sewn is the same, so nothing above changes with it; but for a
        // neckline long enough for a collar only with those laps, or no longer.
        let collars = self.collars.next.held().count();
        if self.laps_moved() {
            on_seams |= self.find_bands(input);
            if self.collars.next.held().count() != collars {
                self.plan_laps(input.body);
                for slot in &mut self.slots {
                    cut |= slot.finish_cut(edges, &mut self.fin_ws);
                }
                self.cut_laps(input);
            }
        }
        let flies = self.cut_flies();
        let collars = self.cut_collars();
        let flounces = self.cut_flounces();
        if hem || seams_now {
            self.mark_refusals();
        }
        // Whether the piece that refuses an opening is a preview may change without a
        // decision: marked at every finish.
        mark_spread_refusals(&mut self.slots, &self.spread_refused);
        self.entry_ws.old |= seams_now || on_seams;
        let extras = on_seams || pockets || laps || flies || collars || flounces;
        if !(seams_now || cut || extras) {
            return;
        }
        self.mark_notches();
    }

    /// The hems and the openings of the pieces, then the seams of the garment.
    fn open_and_sew(&mut self, input: &PatternInput<'_>, done: &mut Sewn) {
        let edges = input.doc_edges;
        // Where the elastics are now; how much they open is told again after the hems.
        self.elastics.tell(&mut self.slots);
        let (mut hem, mut seams_now) = (false, false);
        // Without a drop too: the first one is tried between two updates (`hem_refusal`).
        self.redo.hem |= self.fin_ws.read_trunk(input.body);
        // The legs of a V are a fact of the cut and of the outlines before the hems (the rule
        // reads `base`, M3-T04): they are found first, on a new outline or new pieces, from
        // the seams of the outlines as they are, and are not free edges, so never a hem.
        // Then the hems, then the openings (in key order, on the lengthened outlines, with
        // the legs and centres of the outlines), then the seams of the opened pieces, whose
        // legs are the same by construction: two seam tables at most. The bound only guards
        // the loop.
        for k in 0..LEG_ROUNDS {
            let of_outlines = std::mem::take(&mut self.redo.legs);
            if of_outlines {
                seams_now = true;
                self.find_seams(input.pieces, SeamsOf::Outlines);
                self.take_legs(input.pieces);
            }
            let mut round = std::mem::take(&mut self.redo.hem);
            for slot in &mut self.slots {
                round |= slot.hem_inputs(edges, &input.body.asset().zones);
            }
            if round {
                decide(
                    &mut self.slots,
                    edges.drops().map(|(c, mm)| (c.0, mm)),
                    edges,
                    false,
                    None,
                    &mut self.fin_ws,
                    &mut self.hem_refused,
                );
                for slot in &mut self.slots {
                    self.redo.seams |= slot.take_hemmed(&self.hem_refused);
                }
            }
            hem |= round;
            if self.open_pieces(edges) {
                for slot in &mut self.slots {
                    self.redo.seams |= slot.take_opened();
                }
            }
            if !std::mem::take(&mut self.redo.seams) {
                break;
            }
            seams_now = true;
            // No drop and no opening taken: every opened piece is a copy of its outline, and
            // the table just made is theirs.
            if of_outlines
                && self
                    .slots
                    .iter()
                    .all(|s| s.fin.applied.is_empty() && s.fin.taken.is_empty())
            {
                break;
            }
            self.find_seams(input.pieces, SeamsOf::Lengthened);
            if !self.take_legs(input.pieces) {
                break;
            }
            legs_moved(k);
            self.redo.hem = true;
        }
        done.hem |= hem;
        done.seams |= seams_now;
    }

    /// What is on the seams just found: the openings, and what is sewn to the borders.
    fn find_on_seams(&mut self, input: &PatternInput<'_>, done: &mut Sewn) {
        done.on_seams |= self.find_closures(input);
        self.find_flies(input);
        // A band starts where the garment opens, and what it is sewn to is no free edge of the
        // cut line.
        self.find_opening(input);
        done.on_seams |= self.find_slits(input);
        self.widen_flies();
        done.on_seams |= self.find_bands(input);
    }

    /// The strokes of the notches of every piece: those of its seams, and of the joints of the
    /// bands, the pockets and the flounce.
    fn mark_notches(&mut self) {
        for (i, slot) in self.slots.iter_mut().enumerate() {
            let fin = &mut slot.fin;
            let notches = match self.slot_seam.get(i) {
                Some(&k) if k != NONE => {
                    let of_seams = self.seam_table.notches_of(k as usize);
                    let joints = self.bands.joints().iter().chain(&self.pockets.notches);
                    let joints = joints.chain(self.flounces.set.joints());
                    let mut joints = joints.filter(|j| j.piece == k);
                    if let Some(first) = joints.next() {
                        let all = &mut self.band_ws.notches;
                        all.clear();
                        all.extend(of_seams.iter().chain([first]).chain(joints));
                        all.as_slice()
                    } else {
                        of_seams
                    }
                }
                _ => &[],
            };
            let (widths, wide, marks) = (&fin.widths, &fin.wide, &mut fin.marks);
            notch_marks_wide(&fin.opened, widths, wide, &fin.cut, notches, marks);
        }
    }

    /// Whether the garment has nothing sewn to its borders, neither in the document nor on the table.
    fn nothing_sewn_on(&mut self, input: &PatternInput<'_>) -> bool {
        let idle = self.flounces.idle(input);
        if idle {
            self.flounces.hidden = None;
        }
        let bare = self.collars.idle(input) && self.bands.is_empty() && self.facings.is_empty();
        input.doc_edges.bands().is_empty() && bare && idle
    }

    /// Reads the bands of the document on the seams and the openings just found (M8-T14), and
    /// tells every slot which of its edges have one; then the facings (M8), on what the bands
    /// leave. `true` if anything of the bands changed: a facing changes the cut lines at most.
    fn find_bands(&mut self, input: &PatternInput<'_>) -> bool {
        let doc = input.doc_edges.bands();
        if self.nothing_sewn_on(input) {
            return false;
        }
        if doc.cuffs().len() > 0 || doc.elastics().len() > 0 {
            self.entry_ws.read_body(input.body);
        }
        let laps = (&self.laps.set, doc.collars().len() > 0);
        (self.band_ws).ready((&self.slots, &self.seam_slot), input.doc_edges, laps);
        let Self {
            slots,
            seam_slot,
            seam_table,
            openings,
            closures,
            slits,
            bands,
            next_bands: next,
            band_ws: ws,
            facings,
            next_facings,
            fin_ws,
            flies,
            flounces,
            entry_ws,
            collars,
            elastics,
            ..
        } = self;
        let edges = (ws.gathers.as_slice(), ws.sides.as_slice());
        let own = (slots.as_slice(), seam_slot.as_slice());
        let lists = BandLists::of(&mut ws.lists, own, edges, input.doc_mirrored);
        let garment = BandsInput {
            table: seam_table,
            pieces: &lists.ring_pieces,
            sides: &lists.piece_sides,
            unopened: &lists.unopened,
            bodies: &lists.bodies,
            laps: &ws.laps,
            collars: &NO_COLLARS,
            closures,
            slits: &slits.set,
            flies: flies.found(),
            found: if closures.chosen() { &[] } else { openings },
            mirror: input.mirror,
            hems: &lists.hems,
        };
        let key = |piece: u32, edge: u32| edge_key(own, piece, edge);
        let of_band = |p, e| Some(margin(input.doc_edges, key(p, e)?.0, false));
        if !doc.is_empty() {
            ws.work.read(&garment);
        }
        // The neckline of a collar takes nothing else.
        collars.find(input, &garment, &ws.work, of_band);
        let garment = BandsInput {
            collars: &collars.next,
            ..garment
        };
        let of = (own.0, own.1, ws.gathers.as_slice());
        let sets = (&*bands, &mut *next);
        let no_room = elastics.no_room();
        let pulled_on = entry_ws.find_sewn_on(
            input,
            of,
            &fin_ws.trunk,
            &garment,
            sets,
            (&mut ws.work, no_room),
        );
        next.set_margins(of_band);
        let changed = next != bands;
        if changed {
            next.cut(&mut ws.work);
        }
        // The opening found by itself gives way to it for what comes after too.
        let garment = BandsInput {
            found: if pulled_on { &[] } else { garment.found },
            ..garment
        };
        next_facings.resolve(doc, &garment, next, &mut ws.work);
        next_facings.set_margins(|piece, edge| {
            let (edge, zip) = key(piece, edge)?;
            Some(margin(input.doc_edges, edge, zip))
        });
        if next_facings != facings {
            next_facings.cut(&mut fin_ws.allowance);
            std::mem::swap(facings, next_facings);
        }
        let found = (if changed { &*next } else { &*bands }, &*facings);
        flounces.resolve(input.doc_edges, &garment, found, &mut ws.work);
        ws.lists = lists.recycle();
        if pulled_on {
            openings.clear();
        }
        if changed {
            std::mem::swap(bands, next);
        }
        self.mark_banded();
        changed
    }

    /// Whether the laps that hold are others than those the bands were last cut for.
    fn laps_moved(&self) -> bool {
        let collars = !self.collars.next.is_empty();
        let none = self.bands.is_empty() && self.flounces.next.is_empty() && !collars;
        !none && !held_laps(self.laps(), collars).eq(self.band_ws.laps.iter().copied())
    }

    /// Tells every slot which of its edges a collar, a band, a facing or the flounce is sewn to.
    fn mark_banded(&mut self) {
        let Self {
            slots,
            seam_slot,
            bands,
            facings,
            flounces,
            collars,
            ..
        } = self;
        for slot in slots.iter_mut() {
            slot.fin.banded.clear();
            slot.fin.faced.clear();
            slot.fin.flounced.clear();
            slot.fin.turned.clear();
        }
        for elastic in bands.held_elastics() {
            let Some(mm) = elastic.hem_mm() else { continue };
            for (piece, edge) in elastic.band.sewn_edges() {
                let slot = seam_slot.get(piece as usize);
                let slot = slot.and_then(|&i| slots.get_mut(i as usize));
                if let Some(fin) = slot.map(|s| &mut s.fin) {
                    fin.turned.resize(fin.opened.edges.len(), 0.0);
                    if let Some(own) = fin.turned.get_mut(edge as usize) {
                        *own = own.max(mm);
                    }
                }
            }
        }
        let collared = collars.next.held().flat_map(GarmentCollar::sewn_edges);
        let banded = bands.held().flat_map(GarmentBand::sewn_edges);
        let banded = banded.chain(collared).map(|e| (e, false, false));
        let faced = facings.facings().iter().flat_map(GarmentFacing::sewn_edges);
        let faced = faced.map(|e| (e, true, false));
        // A seam keeps its margins and its corners.
        let flounced = flounces.next.held().filter(|r| !r.in_seam).into_iter();
        let flounced = flounced.flat_map(GarmentFlounce::sewn_edges);
        let flounced = flounced.map(|e| (e, false, true));
        for ((piece, edge), faced, flounced) in banded.chain(faced).chain(flounced) {
            let slot = seam_slot
                .get(piece as usize)
                .and_then(|&i| slots.get_mut(i as usize));
            if let Some(fin) = slot.map(|s| &mut s.fin) {
                fin.banded.resize(fin.opened.edges.len(), false);
                fin.faced.resize(fin.opened.edges.len(), false);
                fin.flounced.resize(fin.opened.edges.len(), false);
                if let Some(banded) = fin.banded.get_mut(edge as usize) {
                    *banded = true;
                    fin.faced[edge as usize] |= faced;
                    fin.flounced[edge as usize] |= flounced;
                }
            }
        }
    }

    /// Reads the closures of the document on the seams just found (M8-T09), and tells every
    /// slot which of its edges are along one. `true` if anything of them changed.
    fn find_closures(&mut self, input: &PatternInput<'_>) -> bool {
        let Self {
            slots,
            seam_slot,
            seam_table,
            closure_ws,
            next_closures: next,
            flies,
            ..
        } = self;
        let piece = zip_lines::closure_pieces(slots, seam_slot, input.doc_mirrored);
        let doc = input.doc_edges.closures();
        resolve(doc, seam_table, input.mirror, &piece, closure_ws, next);
        let on = (input.mirror, fly::waist_y(input.body));
        flies.hold_straight(doc, seam_table, on, &piece, closure_ws, next);
        drop(piece);
        for slot in slots.iter_mut() {
            slot.fin.zip.clear();
        }
        for e in &mut next.edges {
            let slot = seam_slot
                .get(e.piece as usize)
                .and_then(|&i| slots.get_mut(i as usize));
            if let Some(slot) = slot {
                let (id, fin) = (slot.id, &mut slot.fin);
                if let Some(own) = fin.opened.edges.get(e.edge as usize) {
                    let curve = CurveId(own.curve);
                    e.margin_mm = margin(input.doc_edges, EdgeKey { piece: id, curve }, true);
                }
                fin.zip.resize(fin.opened.edges.len(), false);
                if let Some(zip) = fin.zip.get_mut(e.edge as usize) {
                    *zip = true;
                }
            }
        }
        let changed = self.next_closures != self.closures;
        if changed {
            std::mem::swap(&mut self.closures, &mut self.next_closures);
        }
        changed
    }

    /// The opening of a zip the user chose, in the words of the one found by itself (D116):
    /// only down a centre from its top, which is all those words can say. The others are in
    /// [`PatternScene::closures`] alone.
    fn chosen_opening(&mut self) {
        let Self {
            closures,
            openings,
            seam_table,
            ..
        } = self;
        let Some((k, zip)) = closures.down_a_centre() else {
            return;
        };
        let back = zip.place == ClosurePlace::CentreBack;
        for e in closures.edges_of(k) {
            let Some(run) = seam_table
                .seams
                .get(e.seam as usize)
                .and_then(|s| seam_table.runs.get(s.run as usize))
                .map(|r| r.seams.start)
            else {
                continue;
            };
            let Some([from, to]) = e.open_mm else {
                // Sewn: below the opening, in its last run or after it.
                if let Some(last) = openings.last_mut().filter(|o| o.run == run) {
                    last.whole = false;
                }
                continue;
            };
            if openings.last().is_none_or(|o: &Opening| o.run != run) {
                openings.push(Opening {
                    run,
                    open_mm: 0.0,
                    total_mm: zip.open_mm(),
                    whole: true,
                    back,
                    mark: None,
                });
            }
            if let Some(last) = openings.last_mut() {
                last.open_mm += to - from;
            }
        }
        let stop = closures
            .marks
            .iter()
            .find(|m| m.closure == k && m.end == ClosureEnd::To && m.stop);
        if let (Some(last), Some(m)) = (openings.last_mut(), stop) {
            last.whole = false;
            last.mark = Some(OpeningMark {
                piece: m.piece,
                at: m.at,
                along: m.along,
            });
        }
    }

    /// Finds the opening left in a centre to put the garment on (D116, G2 of the review of
    /// M5), unless the user chose where it opens (M8-T09). None if a centre is left open
    /// already, or no seam joins the halves. The centre is the back if a seam joins the
    /// halves there, else the front; its seams (one run or more:
    /// a waist seam cuts it in two) are sewn from below up to the line of the hips of the body
    /// and left open above it. From the top down, measured along the edges as printed from
    /// the heights of their points on the body: every run all above stays open whole; in the
    /// run where the hips cross, [`Opening::mark`] is where the sewing stops (a circle on the
    /// seam line, drawn on the table with the notches and on the PDF, N1 of the review M5-2).
    /// Below the body (a hem lengthened past it) the fabric is taken to hang straight down.
    /// [`Opening::open_mm`] is what stays open of each run, [`Opening::total_mm`] of all.
    /// Nothing is open if the top of the centre is below the hips.
    /// Nor with an elastic at the waist (M11): the garment is pulled on.
    fn find_opening(&mut self, input: &PatternInput<'_>) {
        let body = input.body;
        self.openings.clear();
        if self.closures.chosen() {
            self.chosen_opening();
            return;
        }
        if self.elastics.at_waist(input.doc_edges) {
            return;
        }
        let open_centre = self.slots.iter().any(|slot| {
            slot.shown
                .print
                .iter()
                .flatten()
                .any(|c| c.kind == OutlineCentre::Open)
        });
        let hips = body.ref_line(RefLineKey::Hips).points;
        if open_centre || hips.is_empty() {
            return;
        }
        let hip_y = slits::hip_height(body);
        let back = self.centre_to_open();
        if self.opening_edges.is_empty() {
            return;
        }
        let edges = std::mem::take(&mut self.opening_edges);
        let mut walk = std::mem::take(&mut self.opening_walk);
        let mut openings = std::mem::take(&mut self.openings);
        let mut total_mm = 0.0;
        for &(_, label, run) in &edges {
            let Some(side) = self.seam_table.seams.get(label as usize).map(side_of) else {
                continue;
            };
            let Some(edge) = self.centre_edge(side) else {
                continue;
            };
            let down = edge.down_to(hip_y, &mut walk);
            if matches!(down, Down::Below) {
                break;
            }
            if openings.last().is_none_or(|o: &Opening| o.run != run) {
                openings.push(Opening {
                    run,
                    open_mm: 0.0,
                    total_mm: 0.0,
                    whole: true,
                    back,
                    mark: None,
                });
            }
            let Some(last) = openings.last_mut() else {
                break;
            };
            match down {
                Down::Below => {}
                Down::Above(len) => {
                    last.open_mm += len;
                    total_mm += len;
                }
                Down::Cross { above, at, along } => {
                    last.open_mm += above;
                    total_mm += above;
                    last.whole = false;
                    last.mark = Some(OpeningMark {
                        piece: side.piece,
                        at,
                        along: along.normalize_or_zero(),
                    });
                    break;
                }
            }
        }
        self.opening_edges = edges;
        self.opening_walk = walk;
        self.openings = openings;
        if !total_mm.is_finite() {
            self.openings.clear();
            return;
        }
        for o in &mut self.openings {
            o.total_mm = total_mm;
        }
    }

    /// Whether the garment on the table can be put on (M8-T05, [`super::entry`]), with the
    /// openings it has: the centres left open, and the closures the user chose or, without
    /// any, the opening found by itself. Again whenever the finish has run on another garment
    /// or another body; the girths of the body only on another body.
    fn find_entry(&mut self, input: &PatternInput<'_>) {
        if !std::mem::take(&mut self.entry_ws.old) {
            return;
        }
        self.entry_ws.read_body(input.body);
        self.entry = if self.slots.is_empty() {
            None
        } else {
            let found = self.check_entry(input, None);
            Some(found.unwrap_or(Entry::silent(Silence::NotReady)))
        };
    }

    /// [`PatternScene::find_entry`] for a garment with pieces; `None` if some piece of the
    /// document is not on the table, or not yet as the cut has it. `trial`: as it would be with
    /// those openings, which take the place of the one found by itself.
    fn check_entry(
        &mut self,
        input: &PatternInput<'_>,
        trial: Option<way_in::WayIn<'_>>,
    ) -> Option<Entry> {
        let Self {
            slots,
            seam_slot,
            seam_table,
            openings,
            closures,
            slits,
            bands,
            elastics,
            entry_ws,
            fin_ws,
            ..
        } = self;
        let EntryBuffers {
            body,
            rings: found,
            openings: opens,
            work,
            gathers,
            pieces: kept,
            ring_pieces,
            ..
        } = entry_ws;
        let (body, cut) = (body.as_ref()?, input.pieces.last_cut()?);
        if seam_slot.len() != input.doc_pieces.ids().len() {
            return None;
        }
        gathers_of(slots, seam_slot, input.doc_edges, gathers);
        // The pieces a zip that is tried takes the elastic from are as before it opened them.
        let mut gone = std::mem::take(&mut elastics.gone);
        gone.clear();
        if let Some(way_in::WayIn::Closures(set)) = trial {
            elastics.let_go(set, (slots, seam_slot), gathers, &mut gone);
        }
        let is_gone = |k: usize| gone.get(k) == Some(&true);
        let mut list = entry_pieces(slots, seam_slot, gathers, kept);
        for (k, piece) in list.iter_mut().enumerate() {
            if is_gone(k) {
                piece.opened = piece.hemmed;
            }
        }
        let mut ring_list = recycle_rings(std::mem::take(ring_pieces));
        for (&i, piece) in seam_slot.iter().zip(&list) {
            ring_list.push(RingPiece {
                outline: piece.opened,
                ..ring_piece(&slots[i as usize], piece.gather, input.doc_mirrored)
            });
        }
        let fits = of_last_cut(slots, seam_slot, input);
        let entry = fits.then(|| {
            rings(seam_table, &ring_list, found);
            opens.clear();
            let buttoned = |curve: CurveId| {
                let mut centres = input.doc_edges.centres();
                centres.any(|(at, kind)| at.curve == curve && kind.button_mm().is_some())
            };
            let first = buttoned(CurveId::CENTRE_FRONT) && !buttoned(CurveId::CENTRE_BACK);
            opens.push_open_centres(&list, first);
            if let Some(way_in::WayIn::Front(front)) = trial {
                let hooks = |piece: u32, edge: u32| {
                    let mesh = &slots[seam_slot[piece as usize] as usize].mesh;
                    hooks(mesh, edge as usize, input.body)
                };
                opens.push_front(&list, |p, e| front.opens_mm(hooks(p, e)), front.most_mm());
            }
            let closures = match trial {
                Some(way_in::WayIn::Closures(set)) => set,
                _ => closures,
            };
            if closures.chosen() {
                opens.push_closures(closures);
            } else if trial.is_none() {
                opens.push_found(openings, seam_table, &list);
            }
            opens.push_closures(&slits.set);
            opens.push_cuffs(bands);
            let input = EntryInput {
                body,
                trunk: &fin_ws.trunk,
                zones: &input.body.asset().zones,
                cut,
                mirror: input.mirror,
                pieces: &list,
                seams: seam_table,
                rings: found,
                bands,
                openings: opens,
                knit: input.knit,
            };
            check(&input, work)
        });
        *kept = recycle_entry(list);
        *ring_pieces = recycle_rings(ring_list);
        elastics.gone = gone;
        entry
    }

    /// The lines the border at the waist runs along, in the view being built: those of its
    /// edges, by id, once each.
    fn refresh_waist(&mut self) {
        let out = &mut self.next_view.waist;
        out.clear();
        let finish = self.entry.iter().flat_map(|e| e.finish.iter().flatten());
        for border in finish.filter(|b| b.at == Place::Waist) {
            for e in self.entry_ws.rings.edges_of(border.ring as usize) {
                let slot = self.seam_slot.get(e.piece as usize);
                let slot = slot.and_then(|&i| self.slots.get(i as usize));
                let edge = slot.and_then(|s| s.fin.opened.edges.get(e.edge as usize));
                if let Some(edge) = edge {
                    out.push(CurveId(edge.curve));
                }
            }
        }
        out.sort_unstable();
        out.dedup();
    }

    /// What the view being built says of putting the garment on.
    fn refresh_entry(&mut self) {
        self.refresh_waist();
        let Some(found) = &self.entry else {
            self.next_view.entry = None;
            return;
        };
        let (way, side) = match found.way {
            Some(Way::Feet) => (Some(EntryWay::Feet), None),
            Some(Way::Head) => (Some(EntryWay::Head), None),
            Some(Way::Undone(side)) => (Some(EntryWay::Undone), Some(side)),
            None => (None, None),
        };
        // The buffers of the view before; those of a remedy wait for the next one.
        let spare = &mut self.entry_ws.spare_parts;
        let (mut ring, mut widen) = (Vec::new(), Vec::new());
        if let Some(before) = self.next_view.entry.take() {
            (ring, widen) = (before.ring, before.widen);
            let zips = [before.remedy, before.also].into_iter().flatten();
            spare.extend(zips.map(|r| r.parts));
        }
        ring.clear();
        widen.clear();
        widen.extend(found.widen.into_iter().flatten());
        let edges = found
            .ring
            .map_or(&[][..], |r| self.entry_ws.rings.edges_of(r as usize));
        ring.extend(edges.iter().filter_map(|e| {
            let i = *self.seam_slot.get(e.piece as usize)?;
            Some(EntryEdgeView {
                piece: self.slots.get(i as usize)?.id,
                edge: e.edge,
                mirrored: e.place.across(),
            })
        }));
        let table = &self.seam_table;
        let [remedy, also] = [found.remedy, found.also].map(|r| {
            let r = r?;
            let label = table.seams.get(r.seam as usize)?.label;
            let mut parts = self.entry_ws.spare_parts.pop().unwrap_or_default();
            parts.clear();
            parts.extend(r.parts.into_iter().flatten());
            Some(EntryRemedyView {
                side: r.side,
                mm: r.mm,
                label,
                parts,
            })
        });
        self.next_view.entry = Some(EntryView {
            verdict: found.verdict,
            silence: found.silence,
            way,
            side,
            at: found.at,
            need_mm: found.need_mm,
            have_mm: found.have_mm,
            shoulders: found.shoulders,
            opened: found.silence.is_none() && !found.nowhere_open,
            ring,
            section_y: found.section_y,
            one_shoulder: found.one_shoulder,
            remedy,
            also,
            widen,
            widen_zips: found.widen_zips,
        });
    }

    /// The centre to leave open (`true`: the back) and its seams, in `opening_edges` from the
    /// highest on the body down: the back if a seam joins the halves there, else the front.
    fn centre_to_open(&mut self) -> bool {
        let table = &self.seam_table;
        let is_back = |seam: &mou_pattern::seams::Seam| {
            let side = side_of(seam);
            self.seam_slot
                .get(side.piece as usize)
                .and_then(|&i| self.slots.get(i as usize))
                .and_then(|slot| slot.shown.print.get(side.edge as usize).copied().flatten())
                .is_some_and(|c| c.side == CentreSide::Back)
        };
        // The seams that join the halves, with their run.
        let joining = || {
            table.runs.iter().flat_map(|run| {
                let seams = table
                    .seams
                    .get(run.seams.start as usize..run.seams.end as usize)
                    .unwrap_or(&[]);
                let joins = seams.iter().any(|s| s.sides.iter().any(|side| side.twin));
                seams
                    .iter()
                    .filter(move |_| joins)
                    .map(move |s| (run.seams.start, s))
            })
        };
        let back = joining().any(|(_, s)| is_back(s));
        let mut edges = std::mem::take(&mut self.opening_edges);
        edges.clear();
        for (run, seam) in joining().filter(|(_, s)| is_back(s) == back) {
            let top = self
                .centre_edge(side_of(seam))
                .and_then(|edge| edge.heights().map(|(_, y, _)| y).reduce(f64::max));
            if let Some(top) = top {
                edges.push((top, seam.label, run));
            }
        }
        edges.sort_by(|a, b| b.0.total_cmp(&a.0));
        self.opening_edges = edges;
        back
    }

    /// The edge of a side of a seam, as printed, with the heights of its points on the body.
    fn centre_edge(&self, side: mou_pattern::seams::SeamSide) -> Option<CentreEdge<'_>> {
        let i = *self.seam_slot.get(side.piece as usize)? as usize;
        let slot = self.slots.get(i)?;
        let edge = slot.fin.opened.edges.get(side.edge as usize)?;
        (!slot.mesh.rim.is_empty()).then_some(CentreEdge {
            piece: &slot.fin.opened,
            rim: &slot.mesh.rim,
            pos: &slot.pos,
            line: edge.line.start as usize..edge.line.end as usize,
        })
    }

    /// The opening left in a centre to put the garment on (D116), as last found: one per run
    /// of its seams that stays open, all or above the notch, from the top down. The order of
    /// sewing says it, a notch marks it.
    pub fn openings(&self) -> &[Opening] {
        &self.openings
    }

    /// The garment is closed all round and has no centre to open (N3 of the review M5-2): the
    /// cover and the table say a seam at the centre back is needed to put it on. A note: it
    /// does not stop the print nor the check of the sizes. It is the "no" of
    /// [`PatternScene::entry`] for a garment that opens nowhere, drawn with the mirror: without
    /// it there is no centre to speak of.
    pub fn closed_around(&self) -> bool {
        self.entry
            .is_some_and(|e| e.verdict == Verdict::No && e.nowhere_open)
            && self.entry_ws.mirrored
    }

    /// Whether the garment on the table can be put on (M8-T05); `None` without pieces.
    pub fn entry(&self) -> Option<&Entry> {
        self.entry.as_ref()
    }

    /// The closures the user chose (M8-T09), as last found: `piece` in it is the index in
    /// [`PatternScene::seam_pieces`], points and lengths are those of the outlines printed.
    pub fn closures(&self) -> &ClosureSet {
        &self.closures
    }

    /// The flies of the document (M8), as last found, and their pieces.
    pub fn flies(&self) -> &FlySet {
        &self.flies.set
    }

    /// Grows (wrapping) with the revision of the view, but not when the height of a waistband is
    /// all that changed of the garment, or where its pieces lie on the table: what
    /// [`DrapeScene`](super::DrapeScene) builds for.
    pub fn garment_revision(&self) -> u32 {
        self.garment_revision
    }

    /// The waistbands of the document (M8-T14), as last found, with the pieces to cut: pieces
    /// by their index in [`PatternScene::seam_pieces`], in the frames of the outlines printed.
    pub fn bands(&self) -> &BandSet {
        &self.bands
    }

    /// Grows (wrapping) whenever the flounce the garment is worn with changes: the line it is sewn
    /// to, its rings. Not with its letter, nor by what the lengths of the garment round.
    pub fn flounce_revision(&self) -> u32 {
        self.flounces.revision
    }

    /// The flounce of the document (M8), as last found, and its rings.
    pub fn flounces(&self) -> &FlounceSet {
        &self.flounces.set
    }

    /// The shirt collars of the document (M10), as [`PatternScene::bands`].
    pub fn collars(&self) -> &CollarSet {
        &self.collars.set
    }

    /// The facings of the document (M8), as [`PatternScene::bands`].
    pub fn facings(&self) -> &FacingSet {
        &self.facings
    }

    /// The pieces that are no region of the body, after the others everywhere: the rings of
    /// the flounce, the facings, the bags of the pockets, the pieces of the fly, those of the collars,
    /// then the bands, which `fabric_need_either_way` and the PDF want last.
    fn extra_prints(&self) -> impl Iterator<Item = PrintPiece<'_>> {
        prints_of(
            self.flounces(),
            &self.facings,
            &self.laps.set,
            &self.pockets.cuts,
            self.flies(),
            self.collars(),
            &self.bands,
        )
    }

    fn extra_count(&self) -> usize {
        self.first_band() + self.bands.parts().len()
    }

    /// How many of those pieces are before the parts of the bands.
    fn first_band(&self) -> usize {
        self.first_collar_part() + self.collars().parts().len()
    }

    /// How many are before the pieces of the collars.
    fn first_collar_part(&self) -> usize {
        self.facing_count() + self.pockets.cuts.parts().len() + self.flies().parts().len()
    }

    /// The rings of the flounce and the facings to cut, of the borders and of the laps: the first of
    /// those pieces.
    fn facing_count(&self) -> usize {
        self.first_facing() + self.facings.parts().len() + self.laps().parts().len()
    }

    /// How many of those pieces are before the facings: the rings of the flounce.
    fn first_facing(&self) -> usize {
        self.flounces().cuts().len()
    }

    /// Some closure is longer than its seam ([`ClosureNote::Short`]).
    pub fn closure_short(&self) -> bool {
        let short = |c: &super::closures::SeamClosure| c.note == Some(ClosureNote::Short);
        self.closures.closures.iter().any(short)
    }

    /// The margin of `edge` as the table shows it, mm: that of `edges`, or its default, which
    /// along a zip is [`CLOSURE_ALLOWANCE_MM`]; on a border with a facing, what it takes to sew it;
    /// none on a buttoned centre, whose lap has its own.
    pub fn allowance(&self, edge: EdgeKey, edges: &Edges) -> f64 {
        let fin = self.slot(edge.piece).map(|slot| &slot.fin);
        let any = |fin: &Finish, flags: &[bool]| {
            let along = |(e, &on): (&PatternEdge, &bool)| on && e.curve == edge.curve.0;
            fin.opened.edges.iter().zip(flags).any(along)
        };
        let zip = fin.is_some_and(|fin| any(fin, &fin.zip));
        let faced = fin.is_some_and(|fin| any(fin, &fin.faced));
        let flounced = fin.is_some_and(|fin| any(fin, &fin.flounced));
        let turned = fin.map_or(0.0, |fin| {
            let along = fin.opened.edges.iter().zip(&fin.turned);
            let along = along.filter(|(e, _)| e.curve == edge.curve.0);
            along.map(|(_, &mm)| mm).fold(0.0, f64::max)
        });
        if fin.is_some_and(|fin| any(fin, &fin.lapped)) {
            return 0.0;
        }
        let mm = margin(edges, edge, zip).max(turned);
        flounced_margin(faced_margin(mm, faced), flounced)
    }

    /// Gives every slot the legs of its darts drawn as a V from the seam table, and the kinds
    /// of its edges with them. `true` if the legs of a slot changed.
    fn take_legs(&mut self, pieces: &PieceScene) -> bool {
        let mut changed = false;
        for (i, slot) in self.slots.iter_mut().enumerate() {
            let fin = &mut slot.fin;
            fin.next_legs.clear();
            if let Some(&k) = self.slot_seam.get(i).filter(|&&k| k != NONE) {
                fin.next_legs.extend(self.seam_table.legs_of(k as usize));
            }
            if fin.next_legs == fin.legs {
                continue;
            }
            std::mem::swap(&mut fin.legs, &mut fin.next_legs);
            fin.legs_gen += 1;
            changed = true;
            if slot.outline_cut == pieces.cuts() {
                refresh_kinds(slot, pieces);
            }
        }
        changed
    }

    /// Tells every slot the first refused drop that concerns it ([`concerns`]), with the
    /// piece that refuses it.
    fn mark_refusals(&mut self) {
        for i in 0..self.slots.len() {
            let first = self
                .hem_refused
                .iter()
                .find(|&&(curve, _)| {
                    concerns(
                        &self.slots,
                        i,
                        curve,
                        &self.seam_table,
                        &self.seam_slot,
                        &self.slot_seam,
                    )
                })
                .map(|&(curve, piece)| (CurveId(curve), piece));
            self.slots[i].fin.hem_refused = first;
        }
    }

    /// The seam table of the pieces whose outline goes with their mesh: of the current cut,
    /// or not flattened yet. With [`SeamsOf::Lengthened`], of the lengthened and opened pieces:
    /// lengths and notches are those of the opened outline, compared as sewn with the ratio of
    /// each edge whose opening was taken; which edges are the legs of a V is read
    /// on the outline before the hems (`hemmed_from` says the two go together), so the legs
    /// do not depend on the drops. With [`SeamsOf::Outlines`], of the outlines themselves: what
    /// the legs are taken from before the hems are decided.
    fn find_seams(&mut self, pieces: &PieceScene, of: SeamsOf) {
        self.seams_made += 1;
        let cuts = pieces.cuts();
        let mut inputs = recycle_inputs(std::mem::take(&mut self.seam_inputs));
        self.seam_slot.clear();
        self.slot_seam.clear();
        for (i, slot) in self.slots.iter().enumerate() {
            let region = pieces.region(slot.id);
            let fits = slot.trouble != Trouble::NoMesh
                && (slot.outline.is_empty() || slot.outline_cut == cuts)
                && (of == SeamsOf::Outlines || slot.opened_current());
            match region {
                Some(region) if fits => {
                    self.slot_seam.push(to_u32(inputs.len()));
                    self.seam_slot.push(to_u32(i));
                    inputs.push(SeamInput {
                        id: slot.id.0,
                        region,
                        mesh: &slot.mesh,
                        outline: match of {
                            SeamsOf::Outlines => &slot.outline,
                            SeamsOf::Lengthened => &slot.fin.opened,
                        },
                        // The rule of the V darts reads the outline before the hems.
                        base: &slot.outline,
                        centre: slot.centre_kinds(),
                        // The ratios of the openings taken (D52); none on the outlines.
                        fullness: match of {
                            SeamsOf::Outlines => &[],
                            SeamsOf::Lengthened => &slot.fin.fullness,
                        },
                    });
                }
                _ => self.slot_seam.push(NONE),
            }
        }
        seams(&inputs, &mut self.seam_table);
        self.seam_inputs = recycle_inputs(inputs);
    }

    /// Where the pieces go on the table: `self.at`, the origin of the frame of each outline,
    /// and the size of the table. Held while a margin or a hem is dragged.
    fn lay_out(&mut self, hold: bool) -> DVec2 {
        self.boxes.clear();
        self.boxes.extend(self.slots.iter().map(|s| {
            s.fin
                .room()
                .unwrap_or([DVec2::splat(f64::INFINITY), DVec2::splat(f64::INFINITY)])
        }));
        self.boxes
            .extend(self.flounces.set.cuts().iter().map(FlounceCut::room));
        self.boxes
            .extend(self.facings.parts().iter().map(FacingCut::room));
        self.boxes
            .extend(self.laps.set.parts().iter().map(LapFacingCut::room));
        self.boxes
            .extend(self.pockets.cuts.parts().iter().map(PocketCut::room));
        self.boxes
            .extend(self.flies.set.parts().iter().map(FlyCut::room));
        self.boxes
            .extend(self.collars.set.parts().iter().map(CollarCut::room));
        self.boxes
            .extend(self.bands.parts().iter().map(BandCut::room));
        let same = self.placed_ids.len() == self.slots.len()
            && self
                .placed_ids
                .iter()
                .zip(&self.slots)
                .all(|(&id, s)| id == s.id);
        if hold && same && self.at.len() == self.boxes.len() {
            // The table only grows: nothing it holds moves.
            let mut size = self.placed_table;
            for (at, b) in self.at.iter().zip(&self.boxes) {
                if b[1].is_finite() {
                    size = size.max(*at + b[1]);
                }
            }
            self.placed_table = size;
            return size;
        }
        let mut size = table_boxes(&self.boxes, TABLE_GAP_MM, &mut self.at);
        if self.first_band() > 0 {
            // The handles of the hems hang below the last row of the garment.
            let next = self
                .slots
                .len()
                .next_multiple_of(table_columns(self.at.len()).max(1));
            let below = self.at.get_mut(next..).unwrap_or(&mut []);
            if !below.is_empty() {
                size.y += EXTRAS_GAP_MM - TABLE_GAP_MM;
            }
            for at in below {
                at.y += EXTRAS_GAP_MM - TABLE_GAP_MM;
            }
        }
        self.placed_ids.clear();
        self.placed_ids.extend(self.slots.iter().map(|s| s.id));
        self.placed_table = size;
        size
    }

    /// The print preview of the view being built: the layout of the pieces of the seam
    /// table on the sheets of [`PatternInput::print`], made again unless a margin or a hem
    /// is being dragged, and what stops the print.
    fn refresh_pages(&mut self, input: &PatternInput<'_>) {
        let Some(paper) = input.print else {
            self.next_view.pages = None;
            return;
        };
        // Like the table, the sheets stay as they are while a margin or a hem is dragged:
        // they are laid out again at the `up`.
        let same = self.sheet_ids.len() == self.seam_slot.len()
            && self.sheet_extras == self.extra_count()
            && self
                .sheet_ids
                .iter()
                .zip(&self.seam_slot)
                .all(|(&id, &i)| id == self.slots[i as usize].id);
        if !(input.hold && same) {
            let mut list = recycle_print(std::mem::take(&mut self.print_list));
            print_list(
                &self.slots,
                &self.seam_slot,
                |_| "",
                &[],
                input.doc_mirrored,
                &mut list,
            );
            list.extend(prints_of(
                &self.flounces.set,
                &self.facings,
                &self.laps.set,
                &self.pockets.cuts,
                &self.flies.set,
                &self.collars.set,
                &self.bands,
            ));
            self.sheet_error = layout(&list, paper, &mut self.sheet_ws, &mut self.sheet).err();
            self.print_list = recycle_print(list);
            self.sheet_extras = self.extra_count();
            self.sheet_ids.clear();
            self.sheet_ids
                .extend(self.seam_slot.iter().map(|&i| self.slots[i as usize].id));
        }
        let PatternView { pages, seams, .. } = &mut self.next_view;
        let pages = pages.get_or_insert_with(PagesView::default);
        pages.pdf = self.print_count;
        let narrow = hem_narrow(
            self.entry.as_ref(),
            &self.entry_ws.rings,
            &self.seam_slot,
            &self.slots,
        );
        pages.warnings.clear();
        pages.warnings.extend(warnings_of(
            &self.slots,
            seams,
            &self.closures,
            &self.seam_slot,
            narrow,
        ));
        fill_pages(
            pages,
            &self.sheet,
            self.sheet_error,
            &self.slots,
            &self.seam_slot,
            (
                &self.flounces.set,
                &self.facings,
                &self.laps.set,
                &self.pockets.cuts,
                &self.flies.set,
                &self.collars.set,
                &self.bands,
            ),
        );
        pages.blocked = not_printable(
            &self.slots,
            &self.slot_seam,
            input.pieces,
            input.doc_pieces,
            false,
        )
        .or_else(|| {
            self.sheet_error
                .map(|err| sheet_refusal(err, &self.slots, &self.seam_slot))
        });
    }

    /// What the view being built says of the print: the preview of the sheets, the fabric and
    /// the order of sewing.
    fn refresh_print(&mut self, input: &PatternInput<'_>) {
        self.refresh_pages(input);
        self.refresh_fabric(input);
    }

    /// The fabric to buy and the order of sewing of the view being built (M5-T08): the
    /// pieces of the seam table laid on the fabric as the print takes them
    /// (`mou_pattern::sheet::fabric_need_either_way`, the copies of `doc_mirrored`; the bands
    /// along the fabric or across it; the strips the cover says to cut for the other borders on what
    /// is left), and the order of sewing. Allocates nothing once the
    /// buffers have grown.
    fn refresh_fabric(&mut self, input: &PatternInput<'_>) {
        self.edging.clear();
        self.edging.extend(super::print_edging(
            self.entry.as_ref(),
            &self.bands,
            &self.facings,
            &self.laps.set,
            (&self.flounces.set, &self.collars.set),
        ));
        let fly = self.flies.set.held().next().is_some();
        self.strips.clear();
        self.strips.extend(strips_to_cut(&self.edging, fly));
        let mut list = recycle_print(std::mem::take(&mut self.print_list));
        print_list(
            &self.slots,
            &self.seam_slot,
            |_| "",
            &[],
            input.doc_mirrored,
            &mut list,
        );
        list.extend(prints_of(
            &self.flounces.set,
            &self.facings,
            &self.laps.set,
            &self.pockets.cuts,
            &self.flies.set,
            &self.collars.set,
            &self.bands,
        ));
        // The pieces of a collar are cut twice on the fold, as the PDF counts them.
        let bands_at = list.len() - self.bands.parts().len();
        let twice = self.collars.set.parts().iter().map(CollarCut::print);
        list.splice(bands_at..bands_at, twice);
        let need = if list.is_empty() {
            None
        } else {
            let bands = self.bands.parts().len();
            let fabric = &mut self.fabric;
            Some(fabric_need_either_way(
                &list,
                bands,
                &self.strips,
                FABRIC_WIDTH_MM,
                fabric,
            ))
        };
        let open_centres = open_centres(&list, &self.laps.set);
        self.print_list = recycle_print(list);
        self.next_view.fabric = match need {
            None => None,
            Some(Ok(need)) => Some(FabricView::Need {
                length_mm: need.length_mm,
                folded_mm: need.folded_mm,
                width_mm: FABRIC_WIDTH_MM,
                interfacing_mm: self.interfacing_mm(),
            }),
            Some(Err(FabricError::TooWide(k))) => self
                .seam_slot
                .get(k as usize)
                .and_then(|&i| self.slots.get(i as usize))
                .map(|slot| FabricView::TooWide {
                    piece: slot.id,
                    width_mm: FABRIC_WIDTH_MM,
                }),
            Some(Err(err @ (FabricError::NotFinite(_) | FabricError::BadWidth))) => {
                tracing::debug!(%err, "no fabric for the table");
                None
            }
        };
        self.refresh_sewing(open_centres);
    }

    /// The order of sewing of the view being built: the runs of the seam table in order
    /// (`mou_pattern::seams::sewing_order`), and the steps of what is no seam where the print has
    /// them. `open_centres`: [`open_centres`].
    fn refresh_sewing(&mut self, open_centres: [bool; 2]) {
        let hem = self.has_hem();
        sewing_order(&self.seam_table, hem, &mut self.steps);
        let crotch = self.seam_table.crotch_line(|p| {
            let slot = *self.seam_slot.get(p as usize)?;
            Some(&self.slots.get(slot as usize)?.fin.opened)
        });
        laps::caught_last(&self.laps.set, &self.seam_table, crotch, &mut self.steps);
        self.next_view.closed_around = self.closed_around();
        let sewing = &mut self.next_view.sewing;
        sewing.clear();
        sewing.extend(self.steps.iter().map(|step| {
            SewingStepView {
                kind: match step.kind {
                    StepKind::Dart => SewingStepKind::Dart,
                    StepKind::Seam => SewingStepKind::Seam,
                    StepKind::Gathered => SewingStepKind::Gathered,
                    StepKind::Close => SewingStepKind::Close,
                    StepKind::Hem => SewingStepKind::Hem,
                },
                label: if step.kind == StepKind::Hem {
                    0
                } else {
                    step.seams.start
                },
                count: step.seams.end.saturating_sub(step.seams.start),
                opening: self
                    .openings
                    .iter()
                    .find(|o| step.kind == StepKind::Close && o.run == step.seams.start)
                    .map(|o| OpeningView {
                        open_mm: o.open_mm,
                        total_mm: o.total_mm,
                        whole: o.whole,
                        back: o.back,
                    }),
                closure: None,
                place: None,
                bias: None,
                elastic: None,
            }
        }));
        zip_steps(&self.closures, &self.steps, sewing);
        // The zip of the opening found by itself: the band closes over its top.
        let found = !self.closures.chosen() && !self.openings.is_empty();
        let count = |piece: u32| {
            let slot = self.seam_slot.get(piece as usize);
            slot.map_or(0, |&i| self.slots[i as usize].fin.opened.edges.len())
        };
        let (laps, bands) = (&self.laps.set, &self.bands);
        let edges = EdgeSteps {
            found,
            open_centres,
            crossed: laps::crossed_centre(laps, bands, &self.edging, count),
            edging: &self.edging,
        };
        edge_steps(
            (&self.bands, &self.collars.set),
            &self.facings,
            edges,
            sewing,
        );
        slits::slit_steps(&self.slits.set, sewing);
        pockets::pocket_steps((&self.pockets.set, &self.pockets.cuts), sewing);
        laps::lap_steps(&self.laps.set, &self.facings, sewing);
        fly::fly_steps(&self.flies.set, sewing);
        flounces::flounce_step(&self.flounces.set, sewing);
        elastics::hem_steps(&self.bands, sewing);
        self.refresh_spare();
    }

    /// The closures of the view being built, in the frames the table uses for the pieces.
    fn refresh_closures(&mut self) {
        let view = &mut self.next_view;
        let zips = (
            &mut view.closures,
            &mut view.closure_edges,
            &mut view.closure_marks,
        );
        closure_views(&self.closures, &self.slots, &self.seam_slot, zips);
        let slits = (&mut view.slits, &mut view.slit_edges, &mut view.slit_marks);
        closure_views(&self.slits.set, &self.slots, &self.seam_slot, slits);
    }

    /// The pieces to cut that are no region of the body, and what they are of.
    fn refresh_extras(&mut self, input: &PatternInput<'_>) {
        self.write_names(input);
        // As many as there are pieces: the others wait with their buffers, for a flounce that follows
        // the finger is now in more rings and now in fewer.
        let count = self.extra_count();
        let extras = &mut self.next_view.extras;
        while extras.len() > count {
            self.spare_extras.extend(extras.pop());
        }
        while extras.len() < count {
            extras.push(self.spare_extras.pop().unwrap_or_else(blank_extra));
        }
        self.refresh_flounces();
        self.refresh_facings();
        self.refresh_laps();
        self.refresh_pockets();
        self.refresh_flies();
        self.refresh_collars();
        self.refresh_cuffs();
        self.refresh_elastics();
        self.refresh_bands();
    }

    /// Writes the names of the pieces to cut that are no region of the body, in the language of
    /// `input` and with the names its pieces have.
    fn write_names(&mut self, input: &PatternInput<'_>) {
        let (slots, seam_slot) = (&self.slots, &self.seam_slot);
        let of = |piece: u32, out: &mut String| {
            let slot = seam_slot.get(piece as usize);
            if let Some(slot) = slot.and_then(|&i| slots.get(i as usize)) {
                write_name(input.doc_pieces, slot.id, input.lang, out);
            }
        };
        let lang = input.lang;
        self.flounces.set.set_names(lang);
        self.facings.set_names(self.entry.as_ref(), of, lang);
        self.laps.set.set_names(of, lang);
        self.pockets.cuts.set_names(&self.pockets.set, lang);
        self.flies.set.set_names(lang);
        self.collars.set.set_names(lang);
        self.bands.set_names(lang);
        self.named_in = Some(lang);
    }

    /// The names of the view shown in another language: nothing else of the table changes, and
    /// nothing is computed again.
    fn rename(&mut self, input: &PatternInput<'_>) {
        self.write_names(input);
        // In the order of the extras.
        let rings = self.flounces.set.cuts().iter().map(|c| &c.name);
        let names = rings
            .chain(self.facings.parts().iter().map(|c| &c.name))
            .chain(self.laps.set.parts().iter().map(|c| &c.name))
            .chain(self.pockets.cuts.parts().iter().map(|c| &c.name))
            .chain(self.flies.set.parts().iter().map(|c| &c.name))
            .chain(self.collars.set.parts().iter().map(|c| &c.name))
            .chain(self.bands.parts().iter().map(|c| &c.name));
        for (extra, name) in self.view.extras.iter_mut().zip(names) {
            if extra.name != **name {
                (**name).clone_into(&mut extra.name);
                self.changed = true;
            }
        }
    }

    /// The facings of the view being built, and the pieces to cut of them, on the table after the
    /// others: before those of the bands.
    fn refresh_facings(&mut self) {
        let first = self.first_facing();
        let Self {
            slots,
            seam_slot,
            facings: set,
            entry,
            entry_ws,
            next_view: view,
            next_geometry: geometry,
            at: places,
            ..
        } = self;
        let entry = entry.as_ref();
        let slot = |piece: u32| slots.get(*seam_slot.get(piece as usize)? as usize);
        view.faceable.clear();
        for border in entry.iter().flat_map(|e| e.finish.iter().flatten()) {
            let edges = entry_ws.rings.edges_of(border.ring as usize).iter();
            view.faceable.extend(edges.filter_map(|e| {
                let edges = &slot(e.piece)?.fin.opened.edges;
                Some(CurveId(edges.get(e.edge as usize)?.curve))
            }));
        }
        view.faceable.sort_unstable();
        view.faceable.dedup();
        view.facings.clear();
        view.facings.extend(set.facings().iter().map(|f| {
            let held = f.problem.is_none();
            FacingView {
                curve: f.curve,
                width_mm: if held { f.piece.width_mm } else { f.asked_mm },
                problem: f.problem,
                label: f.label,
                at: f.place(entry),
                ring_mm: if held { f.ring_mm } else { 0.0 },
                turned: f.turned(),
            }
        }));
        view.facing_edges.clear();
        for (k, facing) in (0..).zip(set.facings()) {
            let edges = facing.sewn_edges().filter_map(|(piece, edge)| {
                Some(BandEdgeView {
                    band: k,
                    piece: slot(piece)?.id,
                    edge,
                })
            });
            view.facing_edges.extend(edges);
        }
        for (i, cut) in (first..).zip(set.parts()) {
            let facing = &set.facings()[cut.facing as usize];
            let origin = cut.room()[0];
            let at = places.get(slots.len() + i).copied();
            let at = at.unwrap_or(DVec2::ZERO) + origin;
            if i == view.extras.len() {
                view.extras.push(blank_extra());
            }
            let extra = &mut view.extras[i];
            extra.kind = ExtraKind::Facing;
            (extra.band, extra.part, extra.parts) = (cut.facing, cut.part, cut.parts);
            (*cut.name).clone_into(&mut extra.name);
            extra.label = facing.label;
            extra.at_mm = [narrow(at.x), narrow(at.y)];
            extra.len_mm = facing.piece.parts[cut.part as usize].sewn_mm;
            extra.height_mm = facing.piece.width_mm;
            extra.outline = push_points(geometry, cut.piece.points.iter().copied(), origin);
            extra.cut_line = push_points(geometry, cut.cut.points.iter().copied(), origin);
            extra.fold = cut.fold().map_or_else(Span::default, |line| {
                push_points(geometry, line.into_iter(), origin)
            });
            extra.grain = push_points(geometry, cut.piece.grain.into_iter(), origin);
            let strokes = cut.marks.iter().flat_map(|m| [m.from, m.to]);
            extra.notches = push_points(geometry, strokes, origin);
            let middle = along_edge(&cut.piece, 0, 0.5 * extra.len_mm);
            let middle = middle.map_or(DVec2::ZERO, |(at, _)| at - origin);
            extra.letter_mm = [narrow(middle.x), narrow(middle.y)];
        }
    }

    /// The bands of the view being built, and the pieces to cut of them, on the table after the
    /// others and at the end of the geometry.
    fn refresh_bands(&mut self) {
        let first = self.first_band();
        let set = &self.bands;
        let (view, geometry) = (&mut self.next_view, &mut self.next_geometry);
        view.bands.clear();
        view.bands.extend(set.bands().iter().map(|b| BandView {
            curve: b.curve,
            height_mm: b.height_mm,
            problem: b.problem,
            label: b.label,
            ring_mm: b.piece.ring_mm,
            overlap_mm: b.piece.overlap_mm,
            better_shaped: b.problem.is_none() && b.piece.better_shaped(),
        }));
        let id = |piece: u32| {
            let i = *self.seam_slot.get(piece as usize)?;
            Some(self.slots.get(i as usize)?.id)
        };
        view.band_edges.clear();
        for (k, band) in (0..).zip(set.bands()) {
            view.band_edges
                .extend(band.sewn_edges().filter_map(|(piece, edge)| {
                    Some(BandEdgeView {
                        band: k,
                        piece: id(piece)?,
                        edge,
                    })
                }));
        }
        view.extras.truncate(first + set.parts().len());
        view.band_notches.clear();
        for (i, cut) in (first..).zip(set.parts()) {
            let band = set.band_of(cut);
            let part = cut.part as usize;
            let len_mm = band.piece.parts[part].len_mm;
            let origin = cut.room()[0];
            let at = self.at.get(self.slots.len() + i).copied();
            let at = at.unwrap_or(DVec2::ZERO) + origin;
            let point = |p: DVec2| [narrow(p.x - origin.x), narrow(p.y - origin.y)];
            let on_seam = |s: f64| point(band.piece.at(len_mm, s, 0.0));
            if i == view.extras.len() {
                view.extras.push(blank_extra());
            }
            let extra = &mut view.extras[i];
            extra.kind = if cut.cuff {
                ExtraKind::Cuff
            } else if cut.casing {
                ExtraKind::Casing
            } else {
                ExtraKind::Waistband
            };
            (extra.band, extra.part, extra.parts) = (cut.band, cut.part, cut.parts);
            (*cut.name).clone_into(&mut extra.name);
            extra.label = band.label;
            extra.at_mm = [narrow(at.x), narrow(at.y)];
            (extra.len_mm, extra.height_mm) = (len_mm, band.piece.height_mm);
            extra.outline = push_points(geometry, cut.piece.points.iter().copied(), origin);
            extra.cut_line = push_points(geometry, cut.cut.points.iter().copied(), origin);
            extra.fold = push_points(geometry, cut.fold.into_iter(), origin);
            extra.grain = push_points(geometry, cut.piece.grain.into_iter(), origin);
            let strokes = cut.marks.iter().flat_map(|m| [m.from, m.to]);
            extra.notches = push_points(geometry, strokes, origin);
            extra.letter_mm = on_seam(0.5 * len_mm);
            let notches = band.piece.notches_of(part).iter();
            view.band_notches.extend(notches.filter_map(|n| {
                let origin = |k: usize| {
                    let o = n.origins[k];
                    Some(BandOriginView {
                        piece: id(o.piece)?,
                        edge: o.edge,
                        mirrored: o.place.across(),
                        along_mm: o.along_mm,
                    })
                };
                Some(BandNotchView {
                    extra: to_u32(i),
                    along_mm: n.at_mm,
                    at_mm: on_seam(n.at_mm),
                    corner: n.corner,
                    mark: match n.mark {
                        BandMark::Opening => BandMarkView::Opening,
                        BandMark::Centre(CentreSide::Front) => BandMarkView::CentreFront,
                        BandMark::Centre(CentreSide::Back) => BandMarkView::CentreBack,
                        BandMark::Seam(label) => BandMarkView::Seam { label },
                        BandMark::Joint => BandMarkView::Joint,
                    },
                    origins: [origin(0)?, origin(1)?],
                })
            }));
        }
    }

    /// The view and the geometry of the slots, with the copies and the edge settings of the
    /// document and the turns of the garment (`wheels`, made just before); `true` if they
    /// differ from those shown.
    fn rebuild_view(&mut self, input: &PatternInput<'_>) -> bool {
        let size = self.lay_out(input.hold);
        let (doc_edges, doc_mirrored) = (input.doc_edges, input.doc_mirrored);

        let next = &mut self.next_view;
        let geometry = &mut self.next_geometry;
        geometry.clear();
        next.revision = self.view.revision;
        next.table_mm = [narrow(size.x), narrow(size.y)];
        next.pieces.truncate(self.slots.len());
        let sets = (&self.closures, &self.slits.set, &self.bands);
        for (i, slot) in self.slots.iter().enumerate() {
            let fin = &slot.fin;
            let piece = &fin.opened;
            // The frame of the piece: its box from the origin.
            let origin = fin.room().map_or(DVec2::ZERO, |b| b[0]);
            let outline = push_points(geometry, piece.points.iter().copied(), origin);
            let grain = if piece.is_empty() {
                Span::default()
            } else {
                push_points(geometry, piece.grain.into_iter(), origin)
            };
            let cut_line = push_points(geometry, fin.cut.points.iter().copied(), origin);
            let stops = stops_on(sets, &self.openings, &self.seam_slot, i);
            let notches = push_points(geometry, notch_strokes(&fin.marks, stops), origin);
            let unfolded = push_points(geometry, fin.unfolded.iter().copied(), origin);
            let at = self.at.get(i).copied().unwrap_or(DVec2::ZERO) + origin;
            let copies = doc_mirrored.copies(slot.id);
            let held = input.held.filter(|&(_, curve)| {
                concerns(
                    &self.slots,
                    i,
                    curve.0,
                    &self.seam_table,
                    &self.seam_slot,
                    &self.slot_seam,
                )
            });
            let refused = refusal(slot, held);
            let edges = edge_views(
                slot,
                outline.offset,
                doc_edges,
                &self.seam_table,
                self.slot_seam.get(i),
                &self.wheels,
            );
            let fill = |view: &mut PatternPieceView| {
                view.id = slot.id;
                view.at_mm = [narrow(at.x), narrow(at.y)];
                view.stale = slot.stale();
                view.issue = slot.issue;
                view.tight_pct = slot.tight_pct;
                view.loose_pct = slot.loose_pct;
                view.outline = outline;
                view.cut_line = cut_line;
                view.notches = notches;
                view.grain = grain;
                view.unfolded = unfolded;
                view.copies = copies;
                view.refused = refused;
            };
            if let Some(view) = next.pieces.get_mut(i) {
                fill(view);
                view.edges.clear();
                view.edges.extend(edges);
            } else {
                let mut view = PatternPieceView {
                    id: slot.id,
                    at_mm: [0.0; 2],
                    stale: true,
                    issue: None,
                    tight_pct: 0.0,
                    loose_pct: 0.0,
                    outline,
                    edges: edges.collect(),
                    cut_line,
                    notches,
                    grain,
                    unfolded,
                    copies,
                    refused,
                };
                fill(&mut view);
                next.pieces.push(view);
            }
        }
        seam_views(
            &self.seam_table,
            &self.seam_slot,
            &self.slots,
            &mut next.seams,
        );
        self.refresh_closures();
        self.refresh_extras(input);
        self.refresh_entry();
        self.refresh_print(input);
        self.show_next()
    }

    /// The view and the geometry just built are those shown, if they differ from them; whether
    /// they do.
    fn show_next(&mut self) -> bool {
        let changed = self.next_view != self.view || self.next_geometry != self.geometry;
        if changed {
            let geometry = [&self.geometry[..], &self.next_geometry[..]];
            if !same_garment([&self.view, &self.next_view], geometry) {
                self.garment_revision = self.garment_revision.wrapping_add(1);
            }
            self.next_view.revision = self.view.revision.wrapping_add(1);
            std::mem::swap(&mut self.view, &mut self.next_view);
            std::mem::swap(&mut self.geometry, &mut self.next_geometry);
        }
        changed
    }
}

/// How far apart two points of a view are the same, mm: `f32` rounds more than this only beyond
/// four metres.
const SAME_POINT_MM: f32 = 5e-4;

/// The laps of `set` that hold, as the bands read them; `collars`: with their upper ends, which a
/// collar alone reads and which move with every line that crosses them.
fn held_laps(set: &LapSet, collars: bool) -> impl Iterator<Item = HeldLap> + '_ {
    set.held().map(move |l| HeldLap {
        piece: l.piece,
        edge: l.edge,
        lap_mm: lap_mm(l.button_mm),
        top_mm: if collars { l.top_mm() } else { 0.0 },
        button_mm: l.button_mm,
    })
}

/// See [`PatternScene::extra_prints`].
fn prints_of<'a>(
    flounces: &'a FlounceSet,
    facings: &'a FacingSet,
    laps: &'a LapSet,
    pockets: &'a PocketCuts,
    flies: &'a FlySet,
    collars: &'a CollarSet,
    bands: &'a BandSet,
) -> impl Iterator<Item = PrintPiece<'a>> {
    let flounces = flounces.cuts().iter().map(FlounceCut::print);
    flounces
        .chain(facings.parts().iter().map(FacingCut::print))
        .chain(laps.parts().iter().map(LapFacingCut::print))
        .chain(pockets.parts().iter().map(PocketCut::print))
        .chain(flies.parts().iter().map(FlyCut::print))
        .chain(collars.parts().iter().map(CollarCut::print))
        .chain(bands.parts().iter().map(BandCut::print))
}

/// Whether two tables are of one garment, but for how high its bands are, where the pieces lie
/// and the margins they are cut with, which are inside and are not worn. What the table shows besides (pages, marks, "Ci si entra?") is
/// worked out from this, or is of the print alone.
fn same_garment(views: [&PatternView; 2], geometry: [&[f32]; 2]) -> bool {
    let [a, b] = views;
    if a.pieces.len() != b.pieces.len() || a.bands.len() != b.bands.len() {
        return false;
    }
    let points = |k: usize, s: Span| {
        let from = 2 * s.offset as usize;
        let xy = geometry[k].get(from..from + 2 * s.count as usize);
        xy.unwrap_or(&[]).as_chunks::<2>().0.iter()
    };
    // The frame of a piece starts at the corner of its cut line, which moves with the margins: from
    // the first point of the outline, to what `f32` rounds.
    let same_points = |a: (Span, Span), b: (Span, Span)| {
        let first = |k: usize, s: Span| points(k, s).next().unwrap_or(&[0.0; 2]);
        let (p, q) = (first(0, a.0), first(1, b.0));
        a.1.count == b.1.count
            && points(0, a.1).zip(points(1, b.1)).all(|(a, b)| {
                (0..2).all(|i| ((a[i] - p[i]) - (b[i] - q[i])).abs() <= SAME_POINT_MM)
            })
    };
    let piece = |a: &PatternPieceView, b: &PatternPieceView| {
        // Every field named: a new one has to say whether it is of the garment.
        let PatternPieceView {
            id,
            at_mm: _,
            stale,
            issue,
            tight_pct,
            loose_pct,
            outline,
            edges,
            cut_line: _,
            notches: _,
            grain,
            unfolded,
            copies,
            refused,
        } = a;
        let spans = [
            (*outline, b.outline),
            (*grain, b.grain),
            (*unfolded, b.unfolded),
        ];
        (id, stale, issue, copies, refused) == (&b.id, &b.stale, &b.issue, &b.copies, &b.refused)
            && (tight_pct.to_bits(), loose_pct.to_bits())
                == (b.tight_pct.to_bits(), b.loose_pct.to_bits())
            && spans
                .into_iter()
                .all(|(c, d)| same_points((*outline, c), (b.outline, d)))
            && edges.len() == b.edges.len()
            && edges.iter().zip(&b.edges).all(|(e, f)| {
                // On the outline, wherever that is in the geometry.
                let from = |s: Span, of: Span| s.offset.wrapping_sub(of.offset);
                from(e.span, *outline) == from(f.span, b.outline)
                    && e.span.count == f.span.count
                    && *e
                        == PatternEdgeView {
                            span: e.span,
                            allowance_mm: e.allowance_mm,
                            ..*f
                        }
            })
    };
    let band = |a: &BandView, b: &BandView| {
        let same = |b: &BandView| BandView {
            height_mm: a.height_mm,
            better_shaped: a.better_shaped,
            ..*b
        };
        *a == same(b)
    };
    // The laps go over the garment as worn: what is under them and on the paper is not seen.
    let lap = |a: &LapView, b: &LapView| {
        let outline = |view: &PatternView, l: &LapView| {
            let own = view.pieces.iter().find(|p| p.id == l.piece);
            own.map(|p| p.outline)
        };
        let ids = |l: &LapView| (l.piece, l.edge, l.problem);
        ids(a) == ids(b)
            && [a.lap_mm, a.button_mm].map(f64::to_bits)
                == [b.lap_mm, b.button_mm].map(f64::to_bits)
            && match (outline(views[0], a), outline(views[1], b)) {
                (Some(p), Some(q)) => {
                    same_points((p, a.buttons), (q, b.buttons))
                        && same_points((p, a.holes), (q, b.holes))
                }
                _ => false,
            }
    };
    a.laps.len() == b.laps.len()
        && same_collars(a, b)
        && a.laps.iter().zip(&b.laps).all(|(a, b)| lap(a, b))
        && a.pieces.iter().zip(&b.pieces).all(|(a, b)| piece(a, b))
        && a.bands.iter().zip(&b.bands).all(|(a, b)| band(a, b))
        && a.band_edges == b.band_edges
        && a.seams == b.seams
        && worn_steps(a).eq(worn_steps(b))
        && a.closed_around == b.closed_around
        && a.closures == b.closures
        && a.closure_edges == b.closure_edges
        && a.slits == b.slits
        && a.slit_edges == b.slit_edges
}

/// Whether two tables have the same collars and cuffs on the garment worn, but for their letters, how
/// deep the fall of a collar is and how high a cuff: these are of the renderer alone, as for a waistband.
fn same_collars(a: &PatternView, b: &PatternView) -> bool {
    let collar = |c: &CollarView| {
        let lengths = [c.sewn_mm, c.lap_mm].map(f64::to_bits);
        (c.curve, c.problem, lengths)
    };
    let cuff = |c: &CuffView| (c.curve, c.problem, c.pair, c.opens_mm.is_some());
    a.collars
        .iter()
        .map(collar)
        .eq(b.collars.iter().map(collar))
        && a.cuffs.iter().map(cuff).eq(b.cuffs.iter().map(cuff))
        && a.collar_edges == b.collar_edges
        && a.cuff_edges == b.cuff_edges
}

/// The steps of the sewing that make the garment as worn: not those of the facings, which are
/// inside, nor those of the laps, nor those of the collar and the cuffs ([`same_collars`]), nor those of the
/// elastics, which hold the edges of the pieces, nor those of
/// the borders finished without a piece, nor that of the zip of no closure, which is there with them
/// or with a band. The letters of a fly and of a flounce come after those of the facings, and move with them: they are of the paper.
fn worn_steps(view: &PatternView) -> impl Iterator<Item = SewingStepView> + '_ {
    let steps = view.sewing.iter().filter(|s| {
        !matches!(
            s.kind,
            SewingStepKind::Facing
                | SewingStepKind::Pocket
                | SewingStepKind::Lap
                | SewingStepKind::Overlap
                | SewingStepKind::Buttons
                | SewingStepKind::OpenEdges
                | SewingStepKind::Bias
                | SewingStepKind::WaistStrip
                | SewingStepKind::Collar
                | SewingStepKind::Cuff
                | SewingStepKind::Elastic
        ) && (s.kind != SewingStepKind::Zip || s.closure.is_some())
    });
    steps.map(|s| SewingStepView {
        label: if matches!(s.kind, SewingStepKind::Fly | SewingStepKind::Flounce) {
            0
        } else {
            s.label
        },
        ..*s
    })
}

/// The closures `set`, their edges and their marks as the table shows them.
fn closure_views(
    set: &ClosureSet,
    slots: &[Slot],
    seam_slot: &[u32],
    (closures, edges, marks): (
        &mut Vec<ClosureView>,
        &mut Vec<ClosureEdgeView>,
        &mut Vec<ClosureMarkView>,
    ),
) {
    closures.clear();
    closures.extend(set.closures.iter().enumerate().map(|(i, c)| ClosureView {
        curve: c.curve,
        from: c.asked.from,
        kind: c.asked.kind,
        asked_mm: c.asked.mm,
        problem: c.problem,
        note: c.note,
        place: c.place,
        level: set.levels.get(i).copied().flatten(),
        seam_mm: c.seam_mm,
        span_mm: c.span,
        reaches: c.reaches,
        group: c.group,
        label_cm: if c.problem.is_none() { c.label_cm() } else { 0 },
    }));
    let slot = |piece: u32| {
        let i = *seam_slot.get(piece as usize)?;
        slots.get(i as usize)
    };
    edges.clear();
    edges.extend(set.edges.iter().filter_map(|e| {
        Some(ClosureEdgeView {
            closure: e.closure,
            piece: slot(e.piece)?.id,
            edge: e.edge,
            label: e.seam,
            chain_mm: e.chain_mm,
            open_mm: e.open_mm,
        })
    }));
    marks.clear();
    marks.extend(set.marks.iter().filter_map(|m| {
        let slot = slot(m.piece)?;
        let at = m.at - slot.fin.room().map_or(DVec2::ZERO, |b| b[0]);
        Some(ClosureMarkView {
            closure: m.closure,
            piece: slot.id,
            edge: m.edge,
            end: m.end,
            stop: m.stop,
            slider: m.slider,
            at_mm: [narrow(at.x), narrow(at.y)],
            along: [narrow(m.along.x), narrow(m.along.y)],
        })
    }));
}

/// Puts in `sewing`, which has a step for each of `steps`, one for every zip the user chose:
/// where [`zip_after`] says, two after the same step in the order of the closures.
fn zip_steps(set: &ClosureSet, steps: &[SeamStep], sewing: &mut Vec<SewingStepView>) {
    for (k, c) in (0..).zip(&set.closures) {
        if c.problem.is_some() || c.group != k {
            continue;
        }
        let after = zip_after(steps, |seam| set.touched(k).any(|s| s == seam));
        // The step in `sewing`, past the zips put in before it.
        let is_zip = |s: &SewingStepView| s.kind == SewingStepKind::Zip;
        let mut seams = 0;
        let own = sewing.iter().position(|s| {
            seams += usize::from(!is_zip(s));
            after.is_some_and(|after| seams > after)
        });
        let mut at = own.map_or(sewing.len(), |i| i + 1);
        while sewing.get(at).is_some_and(is_zip) {
            at += 1;
        }
        sewing.insert(
            at,
            SewingStepView {
                kind: SewingStepKind::Zip,
                label: 0,
                count: 0,
                opening: None,
                closure: Some(k),
                place: None,
                bias: None,
                elastic: None,
            },
        );
    }
}

/// The centres, front and back, with an edge left open that no row of buttons closes, as the print
/// says how to finish them.
fn open_centres(pieces: &[PrintPiece<'_>], laps: &LapSet) -> [bool; 2] {
    [CentreSide::Front, CentreSide::Back].map(|side| {
        (0..).zip(pieces).any(|(i, piece)| {
            (0..).zip(piece.centre).any(|(e, c)| {
                c.is_some_and(|c| {
                    c.kind == mou_pattern::outline::CentreKind::Open && c.side == side
                }) && !laps.held().any(|l| (l.piece, l.edge) == (i, e))
            })
        })
    })
}

/// What [`edge_steps`] says besides the bands and the facings.
#[derive(Clone, Copy)]
struct EdgeSteps<'a> {
    /// There is a zip of no closure: that of the opening found by itself.
    found: bool,
    /// [`open_centres`].
    open_centres: [bool; 2],
    /// The buttoned centre the waistband goes over.
    crossed: Option<ClosurePlace>,
    /// The borders finished with a strip.
    edging: &'a [Edging],
}

/// Puts in `sewing`, after the seams and the zips and before the hem, the steps that finish the
/// edges, in the order of the print (`mou_io::pdf`): the zip of no closure, the facings, the
/// two sides a band goes over, the open centres, the collars, the strips on the bias, that of a
/// waist, the bands, the elastics in a casing, the cuffs.
fn edge_steps(
    (bands, collars): (&BandSet, &CollarSet),
    facings: &FacingSet,
    edges: EdgeSteps<'_>,
    sewing: &mut Vec<SewingStepView>,
) {
    let step = |kind| SewingStepView {
        kind,
        label: 0,
        count: 0,
        opening: None,
        closure: None,
        place: None,
        bias: None,
        elastic: None,
    };
    let lettered = |kind, label| SewingStepView {
        label,
        count: 1,
        ..step(kind)
    };
    let zip = edges.found.then(|| step(SewingStepKind::Zip));
    let facings = facings.held();
    let facings = facings.map(|f| lettered(SewingStepKind::Facing, f.label));
    let crossed = edges.crossed.map(|place| SewingStepView {
        place: Some(place),
        ..step(SewingStepKind::Overlap)
    });
    let places = [ClosurePlace::CentreFront, ClosurePlace::CentreBack];
    let open = places.into_iter().zip(edges.open_centres);
    let open = open.filter(|(_, open)| *open).map(|(place, _)| {
        let place = Some(place);
        SewingStepView {
            place,
            ..step(SewingStepKind::OpenEdges)
        }
    });
    let count = |kinds: &[EdgingKind]| {
        let of = edges.edging.iter().filter(|e| kinds.contains(&e.kind));
        to_u32(of.count())
    };
    let on = BiasView {
        neckline: count(&[EdgingKind::Neckline]) > 0,
        top: count(&[EdgingKind::Top, EdgingKind::OneShoulder]) > 0,
        armholes: count(&[EdgingKind::Armhole]),
    };
    let bias = (on.neckline || on.top || on.armholes > 0).then(|| SewingStepView {
        bias: Some(on),
        ..step(SewingStepKind::Bias)
    });
    let waist = count(&[EdgingKind::Waist]) > 0;
    let waist = waist.then(|| step(SewingStepKind::WaistStrip));
    let cuffs = bands.held_cuffs();
    let cuffs = cuffs.map(|c| lettered(SewingStepKind::Cuff, c.band.label));
    let elastics = (0..).zip(bands.elastics());
    let elastics = elastics.filter_map(|(k, e)| {
        Some(SewingStepView {
            elastic: Some(k),
            ..lettered(SewingStepKind::Elastic, e.casing()?.label)
        })
    });
    let bands = bands.bands().iter().filter(|b| b.problem.is_none());
    let bands = bands.map(|b| lettered(SewingStepKind::Band, b.label));
    let hem = sewing.iter().rposition(|s| s.kind == SewingStepKind::Hem);
    let first = hem.unwrap_or(sewing.len());
    let collars = collars.held().map(|c| SewingStepView {
        label: c.labels[0],
        count: 2,
        ..step(SewingStepKind::Collar)
    });
    let all = zip.into_iter().chain(facings).chain(crossed);
    let all = all.chain(open).chain(collars);
    let all = all.chain(bias).chain(waist).chain(bands);
    let all = all.chain(elastics).chain(cuffs);
    for (at, step) in (first..).zip(all) {
        sewing.insert(at, step);
    }
}

/// The turn of the garment along each hem line (D59-bis, [`PatternEdgeView::wheel_deg`]),
/// `(curve, degrees)` by line: for every piece with a hem along the line and "Arriccia" off,
/// its fan as the table shows it (a piece left closed by the fan of the line with the fan it
/// has), counted for the pieces of fabric it stands for
/// ([`fabric_copies`]). Lines with nothing open are left out. Made again with the view, from
/// every piece: a piece added, removed, with other copies or another centre changes the turn
/// shown by the others. Does not allocate once `out` has grown.
fn wheels_of(slots: &[Slot], edges: &Edges, mirrored: &Mirrored, out: &mut Vec<(u32, f64)>) {
    out.clear();
    for slot in slots {
        let fin = &slot.fin;
        let copies = fabric_copies(slot, mirrored);
        for (k, e) in fin.opened.edges.iter().enumerate() {
            // Closed along the line, it turns by the fan it has (M3 review C, M2).
            let turn = fin.turns.get(k).copied().unwrap_or(0.0);
            let fan = if turn > 0.0 {
                turn
            } else {
                line_value(&fin.base_fans, e.curve)
            };
            let first = fin.opened.edges[..k]
                .iter()
                .zip(&fin.hems)
                .all(|(f, &hem)| !hem || f.curve != e.curve);
            let flares = fin.hems.get(k) == Some(&true) && first && fan > 0.0;
            if !flares || slot.gathered(edges, CurveId(e.curve)) {
                continue;
            }
            match out.iter_mut().find(|w| w.0 == e.curve) {
                Some(w) => w.1 += copies * fan,
                None => out.push((e.curve, copies * fan)),
            }
        }
    }
}

/// The pieces of fabric piece `slot` stands for: two for a mirrored pair and for a piece on
/// the fold (its two halves, D49), one otherwise.
fn fabric_copies(slot: &Slot, mirrored: &Mirrored) -> f64 {
    let kinds = centre_view(&slot.shown.kinds, slot.outline.edges.len());
    let fold = kinds.contains(&Some(OutlineCentre::Fold));
    if fold || mirrored.copies(slot.id) == Copies::MirroredPair {
        2.0
    } else {
        1.0
    }
}

/// The value of `curve` in `values`, by line; 0 without.
fn line_value(values: &[(u32, f64)], curve: u32) -> f64 {
    values.iter().find(|v| v.0 == curve).map_or(0.0, |v| v.1)
}

/// The name of piece `id` in print, as the UI shows it: its own, in `lang` if the product wrote
/// it, or "Piece N" in list order.
pub(super) fn print_name(doc_pieces: &Pieces, id: PieceId, lang: Lang) -> String {
    let mut out = String::new();
    write_name(doc_pieces, id, lang, &mut out);
    out
}

/// [`print_name`] at the end of `out`.
pub(super) fn write_name(doc_pieces: &Pieces, id: PieceId, lang: Lang, out: &mut String) {
    let index = doc_pieces.ids().iter().position(|&p| p == id).unwrap_or(0);
    let name = doc_pieces.get(id).map_or("", |p| p.name.trim());
    if name.is_empty() {
        // Writing to a string does not fail.
        let _ = write!(out, "{} {}", unnamed_piece(lang), index + 1);
    } else {
        out.push_str(shown_name(name, lang).unwrap_or(name));
    }
}

/// A piece of the table that is no region of the body, to be filled.
fn blank_extra() -> ExtraPieceView {
    ExtraPieceView {
        kind: ExtraKind::Waistband,
        band: 0,
        part: 0,
        parts: 0,
        name: String::new(),
        label: 0,
        at_mm: [0.0; 2],
        len_mm: 0.0,
        height_mm: 0.0,
        outline: Span::default(),
        cut_line: Span::default(),
        fold: Span::default(),
        grain: Span::default(),
        notches: Span::default(),
        letter_mm: [0.0; 2],
    }
}

/// The pieces of the seam table (`seam_slot` maps them to `slots`) as the layout and the PDF
/// take them, in that order; `name(k)` names the `k`-th, `gathers[k]` says which of its free
/// edges are gathered (none past its end: the layout does not read them).
fn print_list<'a>(
    slots: &'a [Slot],
    seam_slot: &[u32],
    name: impl Fn(usize) -> &'a str,
    gathers: &'a [Vec<Option<PrintGather>>],
    mirrored: &Mirrored,
    out: &mut Vec<PrintPiece<'a>>,
) {
    out.clear();
    out.extend(seam_slot.iter().enumerate().map(|(k, &i)| {
        let slot = &slots[i as usize];
        PrintPiece {
            piece: &slot.fin.opened,
            cut_line: &slot.fin.cut,
            notches: &slot.fin.marks,
            name: name(k),
            mirrored_pair: mirrored.copies(slot.id) == Copies::MirroredPair,
            centre: centre_view(&slot.shown.print, slot.outline.edges.len()),
            gather: gathers.get(k).map_or(&[], Vec::as_slice),
        }
    }));
}

/// Per edge of every piece of the seam table, what a free edge is gathered by ("Arriccia").
fn gathers_of(slots: &[Slot], seam_slot: &[u32], doc_edges: &Edges, out: &mut Vec<f64>) {
    out.clear();
    for &i in seam_slot {
        let slot = &slots[i as usize];
        out.extend(slot.fin.opened.edges.iter().enumerate().map(|(k, e)| {
            let key = EdgeKey {
                piece: slot.id,
                curve: CurveId(e.curve),
            };
            let free = slot.kinds.get(k) == Some(&PatternEdgeKind::Free);
            let ratio = slot.fin.fullness.get(k).copied().unwrap_or(1.0);
            // An elastic stretches as far as its border, and the casing is sewn to it flat.
            let held = slot.fin.elastic_ratio(e.curve).is_some();
            if free && doc_edges.gathered(key) && !held {
                ratio
            } else {
                1.0
            }
        }));
    }
}

/// Per edge of every piece of the seam table, which centre of the body it is on.
fn sides_of(slots: &[Slot], seam_slot: &[u32], out: &mut Vec<Option<CentreSide>>) {
    out.clear();
    for &i in seam_slot {
        let slot = &slots[i as usize];
        let print = centre_view(&slot.shown.print, slot.outline.edges.len());
        let edges = 0..slot.fin.opened.edges.len();
        let side = |k: usize| print.get(k).copied().flatten().map(|c| c.side);
        out.extend(edges.map(side));
    }
}

/// Edge `edge` of piece `piece` of the seam table in the document, and whether there is a zip on it.
fn edge_key(
    (slots, seam_slot): (&[Slot], &[u32]),
    piece: u32,
    edge: u32,
) -> Option<(EdgeKey, bool)> {
    let slot = slots.get(*seam_slot.get(piece as usize)? as usize)?;
    let curve = CurveId(slot.fin.opened.edges.get(edge as usize)?.curve);
    let zip = slot.fin.zip.get(edge as usize) == Some(&true);
    let piece = slot.id;
    Some((EdgeKey { piece, curve }, zip))
}

/// `slot` as the rings of the garment read it, with its part of [`gathers_of`].
fn ring_piece<'a>(slot: &'a Slot, gather: &'a [f64], mirrored: &Mirrored) -> RingPiece<'a> {
    RingPiece {
        outline: &slot.fin.opened,
        centre: slot.centre_kinds(),
        gather,
        copy: mirrored.copies(slot.id) == Copies::MirroredPair,
    }
}

/// The free edges of the outline printed of `slot` that are opened with "Arriccia" on, one
/// entry per edge, as the view says them ([`opened_view`]): from the length opened to the
/// length before the opening. Empty if there is none, so that the piece prints as before.
fn free_gathers(slot: &Slot, doc_edges: &Edges) -> Vec<Option<PrintGather>> {
    let fin = &slot.fin;
    let mut out: Vec<Option<PrintGather>> = fin
        .opened
        .edges
        .iter()
        .zip(&slot.kinds)
        .enumerate()
        .map(|(k, (e, &kind))| {
            let ratio = fin.fullness.get(k).copied().unwrap_or(1.0);
            let key = EdgeKey {
                piece: slot.id,
                curve: CurveId(e.curve),
            };
            if kind != PatternEdgeKind::Free || ratio <= 1.0 || !doc_edges.gathered(key) {
                return None;
            }
            // Its casing is as long as it is.
            if fin.elastic_ratio(e.curve).is_some() {
                return None;
            }
            let before = fin.hemmed.edges.get(k)?;
            Some(PrintGather {
                from_mm: e.len_mm,
                to_mm: before.len_mm,
                ease: ratio < GATHER_MIN_RATIO,
            })
        })
        .collect();
    if out.iter().all(Option::is_none) {
        out.clear();
    }
    out
}

/// The preview of the sheets, from the layout `sheet` of the pieces of the seam table (or
/// its error): the sheets and where each piece goes, in the frame the table uses for it.
fn fill_pages(
    pages: &mut PagesView,
    sheet: &Sheet,
    error: Option<SheetError>,
    slots: &[Slot],
    seam_slot: &[u32],
    (flounces, facings, laps, pockets, flies, collars, bands): (
        &FlounceSet,
        &FacingSet,
        &LapSet,
        &PocketCuts,
        &FlySet,
        &CollarSet,
        &BandSet,
    ),
) {
    pages.paper = Paper::from_sheet(sheet.paper);
    pages.sheets.clear();
    pages.pieces.clear();
    pages.extras.clear();
    if error.is_some() {
        pages.size_mm = [0.0; 2];
        pages.rows = 0;
        pages.cols = 0;
        return;
    }
    pages.size_mm = [narrow(sheet.size_mm.x), narrow(sheet.size_mm.y)];
    pages.rows = sheet.rows;
    pages.cols = sheet.cols;
    pages.sheets.extend(sheet.pages.iter().map(|p| SheetView {
        row: p.row,
        col: p.col,
        min_mm: [narrow(p.min.x), narrow(p.min.y)],
        max_mm: [narrow(p.max.x), narrow(p.max.y)],
    }));
    pages
        .pieces
        .extend(
            sheet
                .at
                .iter()
                .zip(&sheet.turn)
                .zip(seam_slot)
                .map(|((&at, &turn), &i)| {
                    let slot = &slots[i as usize];
                    // The origin of the frame of the piece in the view: the corner of its box,
                    // turned with the piece.
                    let at = at + turn.apply(slot.fin.room().map_or(DVec2::ZERO, |b| b[0]));
                    SheetPieceView {
                        id: slot.id,
                        at_mm: [narrow(at.x), narrow(at.y)],
                        turned: turn != Turn::None,
                    }
                }),
        );
    let first = seam_slot.len();
    let extras = sheet.at.iter().zip(&sheet.turn).skip(first);
    let rooms = flounces.cuts().iter().map(FlounceCut::room);
    let rooms = rooms.chain(facings.parts().iter().map(FacingCut::room));
    let rooms = rooms.chain(laps.parts().iter().map(LapFacingCut::room));
    let rooms = rooms.chain(pockets.parts().iter().map(PocketCut::room));
    let rooms = rooms.chain(flies.parts().iter().map(FlyCut::room));
    let rooms = rooms.chain(collars.parts().iter().map(CollarCut::room));
    let rooms = rooms.chain(bands.parts().iter().map(BandCut::room));
    pages.extras.extend(
        (0..)
            .zip(extras)
            .zip(rooms)
            .map(|((extra, (&at, &turn)), room)| {
                let at = at + turn.apply(room[0]);
                SheetExtraView {
                    extra,
                    at_mm: [narrow(at.x), narrow(at.y)],
                    turned: turn != Turn::None,
                }
            }),
    );
}

/// What stops the print, piece by piece in the order of the document. See
/// [`PatternScene::not_printable`].
fn not_printable(
    slots: &[Slot],
    slot_seam: &[u32],
    pieces: &PieceScene,
    doc_pieces: &Pieces,
    settled: bool,
) -> Option<NotPrintable> {
    let mut any = false;
    for &piece in doc_pieces.ids() {
        match pieces.status(piece).0 {
            PieceStatus::Ok => {}
            PieceStatus::NotWearable | PieceStatus::NotDisk => {
                return Some(NotPrintable::Suspended { piece });
            }
            PieceStatus::Waiting if settled => return Some(NotPrintable::NotFlattened { piece }),
            // A twin is printed as the other piece; the cut of a waiting one is still to come.
            PieceStatus::Twin { .. } | PieceStatus::Waiting => continue,
        }
        let Ok(i) = slots.binary_search_by_key(&piece, |s| s.id) else {
            if settled {
                return Some(NotPrintable::NotFlattened { piece });
            }
            continue;
        };
        let slot = &slots[i];
        any = true;
        if on_two_folds(slot) {
            let why = FoldProblem::TwoFolds;
            return Some(NotPrintable::NotOnFold { piece, why });
        }
        match slot.issue {
            Some(FlattenIssueKind::Flipped) => return Some(NotPrintable::Flipped { piece }),
            Some(FlattenIssueKind::Overlap) => return Some(NotPrintable::Overlap { piece }),
            Some(FlattenIssueKind::Failed) => return Some(NotPrintable::NotFlattened { piece }),
            Some(
                FlattenIssueKind::EdgeOff
                | FlattenIssueKind::Tight
                | FlattenIssueKind::Snug
                | FlattenIssueKind::Loose,
            )
            | None => {}
        }
        if let Some((curve, refuser)) = slot.fin.hem_refused {
            return Some(NotPrintable::HemRefused {
                curve,
                piece: refuser,
            });
        }
        if let Some((curve, refuser, why)) = slot.fin.spread_refused {
            return Some(NotPrintable::SpreadRefused {
                curve,
                piece: refuser,
                why,
            });
        }
        // A preview says nothing of its cut line (see `refusal`); the export settles first.
        let cut_error = slot.fin.cut_error.filter(|_| !slot.stale());
        match cut_error {
            Some(AllowanceError::Crossing) => return Some(NotPrintable::CutCrossing { piece }),
            Some(AllowanceError::Pinched) => return Some(NotPrintable::CutPinched { piece }),
            Some(AllowanceError::Fold(err)) => {
                return Some(
                    fold_problem(slot, err).map_or(NotPrintable::NotFlattened { piece }, |why| {
                        NotPrintable::NotOnFold { piece, why }
                    }),
                );
            }
            Some(
                AllowanceError::Empty | AllowanceError::Widths { .. } | AllowanceError::Malformed,
            ) => {
                return Some(NotPrintable::NotFlattened { piece });
            }
            None => {}
        }
        let in_seams = slot_seam.get(i).is_some_and(|&k| k != NONE);
        if settled && (slot.stale() || !in_seams || slot.fin.cut.is_empty()) {
            return Some(NotPrintable::NotFlattened { piece });
        }
    }
    (!any).then_some(NotPrintable::NoPieces {})
}

/// What is open on the table that does not stop the print, in the order of [`PrintWarning`]:
/// the warnings of the pieces (`slots`, in the order of the document), the seams that differ
/// (`seams`, by letter), the hem that does not go round the body (`narrow`), the notes of the
/// pieces, those of the closures.
fn warnings_of<'a>(
    slots: &'a [Slot],
    seams: &'a [SeamView],
    closures: &'a ClosureSet,
    seam_slot: &'a [u32],
    narrow: Option<PrintWarning>,
) -> impl Iterator<Item = PrintWarning> + 'a {
    let warnings = slots.iter().filter_map(|s| match s.issue {
        Some(FlattenIssueKind::Tight) => Some(PrintWarning::Tight {
            piece: s.id,
            pct: s.tight_pct,
        }),
        Some(FlattenIssueKind::EdgeOff) => Some(PrintWarning::EdgeOff { piece: s.id }),
        _ => None,
    });
    let seams = seams.iter().filter_map(|seam| {
        seam.diff_mm.map(|diff_mm| PrintWarning::SeamOff {
            label: seam.label,
            pieces: [seam.sides[0].piece, seam.sides[1].piece],
            diff_mm,
        })
    });
    let notes = slots.iter().filter_map(|s| match s.issue {
        Some(FlattenIssueKind::Snug) => Some(PrintWarning::Snug {
            piece: s.id,
            pct: s.tight_pct,
        }),
        Some(FlattenIssueKind::Loose) => Some(PrintWarning::Loose {
            piece: s.id,
            pct: s.loose_pct,
        }),
        _ => None,
    });
    let short = (0..).zip(&closures.closures).filter_map(move |(k, c)| {
        let asked_mm = c.asked.mm.filter(|_| c.note == Some(ClosureNote::Short))?;
        let i = *seam_slot.get(closures.edges_of(k).next()?.piece as usize)?;
        Some(PrintWarning::ClosureShort {
            curve: c.curve,
            piece: slots.get(i as usize)?.id,
            asked_mm,
            open_mm: c.open_mm(),
        })
    });
    warnings
        .chain(seams)
        .chain(narrow)
        .chain(notes)
        .chain(short)
}

/// The warning of the hem `entry` finds narrower than the body it hangs over ([`Entry::hem_short`]),
/// on the first edge of its ring.
fn hem_narrow(
    entry: Option<&Entry>,
    rings: &Rings,
    seam_slot: &[u32],
    slots: &[Slot],
) -> Option<PrintWarning> {
    let short = entry?.hem_short?;
    let edge = rings.edges_of(short.ring as usize).first()?;
    let slot = slots.get(*seam_slot.get(edge.piece as usize)? as usize)?;
    Some(PrintWarning::HemNarrow {
        curve: CurveId(slot.fin.opened.edges.get(edge.edge as usize)?.curve),
        piece: slot.id,
        need_mm: short.need_mm,
        have_mm: short.have_mm,
    })
}

/// A layout that failed, for the user: the piece by its id.
fn sheet_refusal(err: SheetError, slots: &[Slot], seam_slot: &[u32]) -> NotPrintable {
    let id = |k: u32| {
        seam_slot
            .get(k as usize)
            .and_then(|&i| slots.get(i as usize))
            .map(|s| s.id)
    };
    match err {
        SheetError::TooLarge(k) => id(k).map_or(NotPrintable::TooManyPages {}, |piece| {
            NotPrintable::TooLarge { piece }
        }),
        SheetError::NotFinite(k) => id(k).map_or(NotPrintable::TooManyPages {}, |piece| {
            NotPrintable::NotFlattened { piece }
        }),
        SheetError::TooManyPages => NotPrintable::TooManyPages {},
    }
}

/// The seams of `table` for the protocol; `seam_slot` maps its pieces to `slots`.
fn seam_views(table: &SeamTable, seam_slot: &[u32], slots: &[Slot], out: &mut Vec<SeamView>) {
    out.clear();
    let slot_id = |k: u32| {
        seam_slot
            .get(k as usize)
            .and_then(|&i| slots.get(i as usize))
            .map(|s| s.id)
    };
    for seam in &table.seams {
        let side_view = |k: usize| {
            let side = seam.sides[k];
            slot_id(side.piece).map(|piece| SeamSideView {
                piece,
                edge: side.edge,
            })
        };
        let (Some(a), Some(b)) = (side_view(0), side_view(1)) else {
            continue;
        };
        out.push(SeamView {
            label: seam.label,
            kind: match seam.kind {
                mou_pattern::seams::SeamKind::Join => SeamKind::Join,
                mou_pattern::seams::SeamKind::Dart => SeamKind::Dart,
            },
            sides: [a, b],
            diff_mm: match seam.fit() {
                SeamFit::Off { mm } => Some(mm),
                SeamFit::Matched | SeamFit::Unmeasured => None,
            },
            sewn_mm: seam
                .sewn_mm()
                .map(|mm| if mm.is_finite() { mm } else { 0.0 }),
        });
    }
}

/// Appends `points`, moved by `-origin`, to the geometry buffer; their span.
fn push_points(
    geometry: &mut Vec<f32>,
    points: impl Iterator<Item = DVec2>,
    origin: DVec2,
) -> Span {
    let offset = to_u32(geometry.len() / 2);
    for p in points {
        let p = p - origin;
        geometry.push(narrow(p.x));
        geometry.push(narrow(p.y));
    }
    Span {
        offset,
        count: to_u32(geometry.len() / 2) - offset,
    }
}

/// What piece `slot` is drawn without: the hem the finger asks for (`held`, if the line
/// concerns the piece), a drop of the document, an opening of the document, its cut line.
fn refusal(slot: &Slot, held: Option<(PieceId, CurveId)>) -> Option<PatternRefusal> {
    if let Some((piece, curve)) = held.or(slot.fin.hem_refused.map(|(c, p)| (p, c))) {
        return Some(PatternRefusal::HemCrossing { curve, piece });
    }
    if let Some((curve, piece, why)) = slot.fin.spread_refused {
        return Some(PatternRefusal::SpreadRefused { curve, piece, why });
    }
    // A preview says nothing of its cut line: on the way to its pattern a piece may cross
    // itself for some frames (darts not open yet, M3-T13b).
    if slot.stale() {
        return None;
    }
    if on_two_folds(slot) {
        let why = FoldProblem::TwoFolds;
        return Some(PatternRefusal::NotOnFold { why });
    }
    match slot.fin.cut_error? {
        AllowanceError::Crossing => Some(PatternRefusal::CutCrossing {}),
        AllowanceError::Pinched => Some(PatternRefusal::CutPinched {}),
        AllowanceError::Fold(err) => {
            fold_problem(slot, err).map(|why| PatternRefusal::NotOnFold { why })
        }
        AllowanceError::Empty | AllowanceError::Widths { .. } | AllowanceError::Malformed => None,
    }
}

/// Whether piece `slot` has no cut line because both its centres are on the fold: whatever the
/// two straight lines made of the outline (it may cross itself, or have faces turned over),
/// they are why.
fn on_two_folds(slot: &Slot) -> bool {
    slot.centre.two_folds && slot.fin.cut_error.is_some() && !slot.stale()
}

/// Why piece `slot` cannot lie on the fold, for the user, from the error of its cut line;
/// `None` for an outline the cut line cannot read (never: the outlines are those of
/// `mou_pattern::outline`).
fn fold_problem(slot: &Slot, err: FoldError) -> Option<FoldProblem> {
    match err {
        FoldError::Bent if slot.centre.two_folds => Some(FoldProblem::TwoFolds),
        FoldError::Bent => Some(FoldProblem::Bent),
        FoldError::Across => Some(FoldProblem::Across),
        FoldError::Kinds { .. } | FoldError::Malformed => None,
    }
}

/// How stretch `k` of a piece is opened, for its view: ratio, turn, gather.
#[derive(Clone, Copy)]
struct Opened {
    spread: f64,
    turn_deg: f64,
    gather: Option<GatherView>,
}

/// The view of stretch `e` of the outline of piece `id`, whose points start at `offset` in
/// the geometry buffer, with the settings of its edge (`zip`: along a closure); not opened.
#[expect(
    clippy::too_many_arguments,
    reason = "one caller, each a fact of the edge"
)]
fn edge_view(
    id: PieceId,
    e: &PatternEdge,
    kind: PatternEdgeKind,
    hem: bool,
    centre: Option<CurveId>,
    offset: u32,
    edges: &Edges,
    zip: bool,
) -> PatternEdgeView {
    let curve = CurveId(e.curve);
    PatternEdgeView {
        curve,
        kind,
        span: Span {
            offset: offset + e.line.start,
            count: e.line.end - e.line.start,
        },
        len_mm: e.len_mm,
        allowance_mm: match kind {
            PatternEdgeKind::Dart | PatternEdgeKind::Fold => 0.0,
            PatternEdgeKind::Seam
            | PatternEdgeKind::Free
            | PatternEdgeKind::CentreSeam
            | PatternEdgeKind::CentreOpen => margin(edges, EdgeKey { piece: id, curve }, zip),
        },
        drop_mm: match kind {
            PatternEdgeKind::Free => edges.drop(curve),
            PatternEdgeKind::Seam
            | PatternEdgeKind::Dart
            | PatternEdgeKind::Fold
            | PatternEdgeKind::CentreSeam
            | PatternEdgeKind::CentreOpen => 0.0,
        },
        hem,
        centre,
        spread: 1.0,
        turn_deg: 0.0,
        gather: None,
        asked: None,
        gathered: edges.gathered(EdgeKey { piece: id, curve }),
        wheel_deg: 0.0,
        opens: false,
    }
}

/// The views of the stretches of the outline of `slot` shown, whose points start at `offset`
/// in the geometry buffer.
///
/// `seam` is the piece of `slot` in `table`, if it is in it: a side of a seam opened more
/// than the other is gathered onto it.
///
/// `wheels` is the turn of the garment along each hem line ([`wheels_of`]).
fn edge_views<'a>(
    slot: &'a Slot,
    offset: u32,
    doc_edges: &'a Edges,
    table: &'a SeamTable,
    seam: Option<&u32>,
    wheels: &'a [(u32, f64)],
) -> impl Iterator<Item = PatternEdgeView> + 'a {
    let fin = &slot.fin;
    let centres = centre_view(&slot.shown.line, slot.outline.edges.len());
    let seam = seam.copied().filter(|&k| k != NONE);
    fin.opened
        .edges
        .iter()
        .zip(&slot.kinds)
        .enumerate()
        .map(move |(k, (e, &kind))| {
            let hem = fin.hems.get(k).copied().unwrap_or(false);
            let centre = centres
                .get(k)
                .copied()
                .filter(|_| is_centre_kind(kind))
                .map(CurveId);
            let opened = opened_view(slot, k, e, kind, doc_edges, table, seam);
            // What is asked of the stretches the line opens (never a dart nor a centre).
            let asked = matches!(kind, PatternEdgeKind::Free | PatternEdgeKind::Seam)
                .then(|| fin.ask(e.curve))
                .flatten();
            let flare = hem && !slot.gathered(doc_edges, CurveId(e.curve));
            let wheel_deg = if flare {
                line_value(wheels, e.curve)
            } else {
                0.0
            };
            // A hem left closed by a fan it already has says the fan it has (M3 review C, M2).
            let turn_deg = if flare && opened.spread <= 1.0 {
                line_value(&fin.base_fans, e.curve)
            } else {
                opened.turn_deg
            };
            let zip = fin.zip.get(k) == Some(&true);
            let opens = matches!(kind, PatternEdgeKind::Free | PatternEdgeKind::Seam)
                && !sewn_to_itself(&fin.opened.edges, &fin.legs, e.curve);
            let bare = edge_view(slot.id, e, kind, hem, centre, offset, doc_edges, zip);
            PatternEdgeView {
                // The margin of a buttoned centre is that of its lap, which is not asked.
                allowance_mm: if fin.lapped.get(k) == Some(&true) {
                    0.0
                } else {
                    fin.sewn_margin(k, bare.allowance_mm)
                },
                spread: opened.spread,
                turn_deg,
                gather: opened.gather,
                asked,
                wheel_deg,
                opens,
                ..bare
            }
        })
}

/// How stretch `k` (`e`, of kind `kind`) of `slot` is opened: its ratio and turn, and the
/// gather of a seam side opened more than the other (piece `seam` of `table`) or of a free
/// edge with "Arriccia" on, to its length before the opening.
fn opened_view(
    slot: &Slot,
    k: usize,
    e: &PatternEdge,
    kind: PatternEdgeKind,
    doc_edges: &Edges,
    table: &SeamTable,
    seam: Option<u32>,
) -> Opened {
    let fin = &slot.fin;
    let spread = fin.fullness.get(k).copied().unwrap_or(1.0);
    if spread <= 1.0 {
        return Opened {
            spread: 1.0,
            turn_deg: 0.0,
            gather: None,
        };
    }
    let turn_deg = fin.turns.get(k).copied().unwrap_or(0.0);
    let gather = match kind {
        PatternEdgeKind::Free => slot
            .gathered(doc_edges, CurveId(e.curve))
            .then(|| {
                fin.hemmed.edges.get(k).map(|before| GatherView {
                    from_mm: e.len_mm,
                    to_mm: before.len_mm,
                    ease: spread < GATHER_MIN_RATIO,
                })
            })
            .flatten(),
        _ => seam.and_then(|piece| {
            let edge = to_u32(k);
            table.seams.iter().find_map(|s| {
                let g = s.gather()?;
                let side = s.sides[g.side];
                (side.piece == piece && side.edge == edge && !side.twin).then_some(GatherView {
                    from_mm: g.from_mm,
                    to_mm: g.to_mm,
                    ease: g.is_ease(),
                })
            })
        }),
    };
    Opened {
        spread,
        turn_deg,
        gather,
    }
}

/// Whether an edge of `kind` runs along a centre of the body (D49).
const fn is_centre_kind(kind: PatternEdgeKind) -> bool {
    matches!(
        kind,
        PatternEdgeKind::Fold | PatternEdgeKind::CentreSeam | PatternEdgeKind::CentreOpen
    )
}

/// The kinds of the edges of the outline of `slot` with the pieces as they are now (D36): a
/// stretch along a region that is a piece on the table is a seam, along any other region a
/// free edge; a lip of a dart, and a leg of a dart drawn as a V (the legs of the slot, M2
/// review), is a dart. The two edges of the line that opens a piece going all the way round
/// something are a seam of the piece with itself ([`is_dart_lip`]). `true` if they changed.
fn refresh_kinds(slot: &mut Slot, pieces: &PieceScene) -> bool {
    let id = slot.id;
    let centre = centre_view(&slot.shown.kinds, slot.outline.edges.len());
    let edges = &slot.outline.edges;
    let legs = &slot.fin.legs;
    let kind = |k: usize| {
        if in_legs(legs, edges.len(), k) {
            return PatternEdgeKind::Dart;
        }
        let base = match edges[k].kind {
            RimKind::Seam { region } => match pieces.region_owner(region) {
                Some(owner) if owner != id && pieces.status(owner).0 == PieceStatus::Ok => {
                    PatternEdgeKind::Seam
                }
                _ => PatternEdgeKind::Free,
            },
            RimKind::Dart if is_dart_lip(edges, k) => PatternEdgeKind::Dart,
            RimKind::Dart => PatternEdgeKind::Seam,
            RimKind::Free => PatternEdgeKind::Free,
        };
        // A free edge along a centre of the body is what the centre is (D49).
        match (base, centre.get(k).copied().flatten()) {
            (PatternEdgeKind::Free, Some(OutlineCentre::Fold)) => PatternEdgeKind::Fold,
            (PatternEdgeKind::Free, Some(OutlineCentre::Seam)) => PatternEdgeKind::CentreSeam,
            (PatternEdgeKind::Free, Some(OutlineCentre::Open)) => PatternEdgeKind::CentreOpen,
            (base, _) => base,
        }
    };
    let same = slot.kinds.len() == edges.len()
        && slot.kinds.iter().enumerate().all(|(k, &kk)| kk == kind(k));
    if !same {
        slot.kinds.clear();
        slot.kinds.extend((0..edges.len()).map(kind));
    }
    !same
}

/// Bound of the rounds of the finish ([`PatternScene::finish`]): it ends in the first, the
/// legs of the V darts found before the hems; a second would follow only if the seams of
/// the lengthened pieces found other legs, which their rule, on the outlines before the
/// hems, rules out.
const LEG_ROUNDS: usize = 3;

/// Which seam table [`PatternScene::find_seams`] makes.
#[derive(Clone, Copy, PartialEq, Eq)]
enum SeamsOf {
    /// Of the outlines, before the hems are decided: what the legs of the V darts are taken
    /// from.
    Outlines,
    /// Of the lengthened and opened pieces: what the table shows and the print prints.
    Lengthened,
}

/// The seams of the lengthened pieces found other legs than those of the outlines: never,
/// the rule of the V reads the outlines before the hems (M3-T04). The hems are decided again.
#[cold]
#[inline(never)]
fn legs_moved(round: usize) {
    if round + 1 == LEG_ROUNDS {
        tracing::warn!("the legs of the V darts still change after the last round");
    } else {
        tracing::warn!(round, "the legs of the V darts changed with the hems");
    }
}

/// Whether edge `k` of an outline with `count` edges is in one of `legs`: from the leg the
/// outline enters the wedge along to the one it leaves it along, the stem between them
/// included.
fn in_legs(legs: &[[u32; 2]], count: usize, k: usize) -> bool {
    legs.iter().any(|&[a, b]| {
        let (a, b) = (a as usize, b as usize);
        if a >= count || b >= count {
            false
        } else if a <= b {
            (a..=b).contains(&k)
        } else {
            k >= a || k <= b
        }
    })
}

/// Whether some stretch of the outline `edges` along `curve` is a side of a seam of the piece
/// with itself (a sleeve closed under the arm): a [`RimKind::Dart`] that is neither a lip of a
/// dart ([`is_dart_lip`]) nor a leg of a V (`legs`). `mou_pattern::spread` refuses to open
/// such a line on the piece (`SpreadError::SelfSeam`): the view says so with
/// [`PatternEdgeView::opens`] (D119). Quadratic in the edges, which are a few dozen; does not
/// allocate.
fn sewn_to_itself(edges: &[PatternEdge], legs: &[[u32; 2]], curve: u32) -> bool {
    let count = edges.len();
    (0..count).any(|k| {
        edges[k].curve == curve
            && edges[k].kind == RimKind::Dart
            && !is_dart_lip(edges, k)
            && !in_legs(legs, count, k)
    })
}

/// Whether edge `k` of the outline `edges` is a lip of a dart: of kind [`RimKind::Dart`] and
/// joined along the outline to the other edge on its arc of the cut, one way round or the
/// other, by nothing but such edges; one without such an edge is taken for one. The rule of
/// `PieceMesh::is_dart_lip` and of `mou_pattern::allowance`, on an outline (edge `i` is rim
/// arc `i`). A lip that is not one is an edge of a seam of the piece with itself.
fn is_dart_lip(edges: &[PatternEdge], k: usize) -> bool {
    let count = edges.len();
    let dart = |e: usize| edges[e].kind == RimKind::Dart;
    if k >= count || !dart(k) {
        return false;
    }
    let Some(mate) = (0..count).find(|&e| e != k && dart(e) && edges[e].arc == edges[k].arc) else {
        return true;
    };
    let lips_only = |from: usize, to: usize| {
        let mut at = (from + 1) % count;
        while at != to && dart(at) {
            at = (at + 1) % count;
        }
        at == to
    };
    lips_only(k, mate) || lips_only(mate, k)
}

/// Whether the rims of `a` and `b`, two meshes of the same shape ([`PieceMesh::same_shape`]),
/// are divided into the same stretches along the same curves, with the same darts: what the
/// flattening and the outline read besides the triangles. The indices into the cut, which
/// change from one cut to the next, are not compared.
pub fn same_rim(a: &PieceMesh, b: &PieceMesh) -> bool {
    a.rim == b.rim
        && a.sharers == b.sharers
        && a.rim_arcs.len() == b.rim_arcs.len()
        && a.rim_arcs
            .iter()
            .zip(&b.rim_arcs)
            .enumerate()
            .all(|(i, (x, y))| {
                x.curve == y.curve
                    && x.reversed == y.reversed
                    && x.rim == y.rim
                    && x.sharers == y.sharers
                    && std::mem::discriminant(&x.kind) == std::mem::discriminant(&y.kind)
                    && a.dart_mate(i) == b.dart_mate(i)
            })
}

/// The key of the protocol for an issue of the flattening: one each (D45, M2-F06).
fn issue_kind(issue: FlattenIssue) -> FlattenIssueKind {
    match issue {
        FlattenIssue::Flipped { .. } => FlattenIssueKind::Flipped,
        FlattenIssue::Overlap => FlattenIssueKind::Overlap,
        FlattenIssue::EdgeOff { .. } => FlattenIssueKind::EdgeOff,
        FlattenIssue::Tight { .. } => FlattenIssueKind::Tight,
        FlattenIssue::Snug { .. } => FlattenIssueKind::Snug,
        FlattenIssue::Loose { .. } => FlattenIssueKind::Loose,
    }
}

fn same_bits(a: &[DVec3], b: &[DVec3]) -> bool {
    a.len() == b.len()
        && a.iter().zip(b).all(|(p, q)| {
            p.x.to_bits() == q.x.to_bits()
                && p.y.to_bits() == q.y.to_bits()
                && p.z.to_bits() == q.z.to_bits()
        })
}

/// A length of the table, mm, for the protocol: the table is a few metres, far within `f32`.
#[allow(clippy::cast_possible_truncation)]
fn narrow(x: f64) -> f32 {
    x as f32
}

fn to_u32(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

/// [`recycle_inputs`] for the pieces of the layout.
pub(super) fn recycle_print<'a, 'b>(mut v: Vec<PrintPiece<'a>>) -> Vec<PrintPiece<'b>> {
    v.clear();
    v.into_iter()
        .map(|_| -> PrintPiece<'b> { unreachable!("the vector is empty") })
        .collect()
}

/// [`recycle_inputs`] for the pieces of the check of the way in.
fn recycle_entry<'a, 'b>(mut v: Vec<EntryPiece<'a>>) -> Vec<EntryPiece<'b>> {
    v.clear();
    v.into_iter()
        .map(|_| -> EntryPiece<'b> { unreachable!("the vector is empty") })
        .collect()
}

/// [`recycle_inputs`] for the pieces of the rings.
fn recycle_rings<'a, 'b>(mut v: Vec<RingPiece<'a>>) -> Vec<RingPiece<'b>> {
    v.clear();
    v.into_iter()
        .map(|_| -> RingPiece<'b> { unreachable!("the vector is empty") })
        .collect()
}

/// [`recycle_inputs`] for a list of references.
fn recycle<'b, T: ?Sized>(mut v: Vec<&T>) -> Vec<&'b T> {
    v.clear();
    v.into_iter()
        .map(|_| -> &'b T { unreachable!("the vector is empty") })
        .collect()
}

/// [`recycle_inputs`] for the pieces of the bands.
fn recycle_bodies<'a, 'b>(mut v: Vec<BandBody<'a>>) -> Vec<BandBody<'b>> {
    v.clear();
    v.into_iter()
        .map(|_| -> BandBody<'b> { unreachable!("the vector is empty") })
        .collect()
}

/// The empty vector `v` with another lifetime, keeping its allocation (as in the piece scene):
/// the inputs of the seams borrow the slots for the call only.
fn recycle_inputs<'a, 'b>(mut v: Vec<SeamInput<'a>>) -> Vec<SeamInput<'b>> {
    v.clear();
    // In-place collect of an empty vector into one of a type with the same layout: the
    // allocation is reused and the closure never runs.
    v.into_iter()
        .map(|_| -> SeamInput<'b> { unreachable!("the vector is empty") })
        .collect()
}
