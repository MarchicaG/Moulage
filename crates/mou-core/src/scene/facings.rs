//! The facings of the document on the pattern (M8, `docs/plans/M8-paramontura.md`): for every
//! line with one, the ring of free border it is on, and the pieces to cut.
//!
//! As the waistbands of [`super::bands`], and on what they find: the rings of the garment and
//! the openings that reach them ([`BandWork`]). [`FacingSet::resolve`] asks
//! [`mou_pattern::facing::facing`] for the facing of each; [`FacingSet::cut`] gives its parts
//! their margins and cuts them. It is derived data: never in the file.
//!
//! # Which ring
//!
//! The first that runs along the line and can have one. A ring with a waistband has none
//! ([`FacingProblem::Band`]), nor one a slit starts from, nor a hem, which is turned up. The border on the other side of the
//! body, of the same edges mirrored (the other armhole), is faced by the same pieces, cut twice:
//! [`FacingSet::faced`] says so of both.
//!
//! # Where it opens
//!
//! At every opening that reaches the ring: it goes over none, so whether the garment can be put
//! on does not depend on it. `scene::entry` does not read it, and names its place: see
//! [`FacingSet::set_names`].
//!
//! # The margins
//!
//! Those of the edges of the garment they lie on, so that the cut edges coincide: the border
//! where it is sewn, the seam of the garment at an end sewn to the next part. None on the fold
//! and inside, [`FACING_TURNED_MARGIN_MM`] at an end turned back. A border with a facing is sewn,
//! so it has [`FACED_MARGIN_MM`] at least, on the garment and on the facing ([`faced_margin`]),
//! as long as the facing is there: the document keeps the margin the user chose.
//!
//! # Which way round
//!
//! The facing is sewn right sides together, so it is the mirror image of the garment. A part cut
//! twice, one mirrored, or on the fold is its own mirror image; one cut once is drawn mirrored
//! ([`FacingFit::mirrored`]).

use glam::DVec2;
use mou_io::lang::{DerivedPiece, FacingAt, Lang};
use mou_io::pdf::{EdgingKind, Facing, FacingEndNote, FacingPartNote, FacingRefusal, Facings};
use mou_pattern::allowance::{
    AllowanceError, AllowanceWorkspace, Allowances, CutLine, NotchMark, Sewing, cut_line_with,
    notch_marks,
};
use mou_pattern::facing::{
    FacingEnd, FacingError, FacingInput, FacingPart, FacingPiece, FacingSpec, facing,
};
use mou_pattern::lap::FacingJoin;
use mou_pattern::outline::{CentreKind, PatternPiece};
use mou_pattern::rings::{RingEdge, Rings};
use mou_pattern::seams::{NO_NOTCH, Notch, NotchKind};
use mou_pattern::sheet::{PrintCentre, PrintPiece};
use mou_pattern::turn::Turns;

use super::bands::{BandSet, BandWork, BandsInput};
use super::closures::{along_edge, runs_along};
use super::entry::{Entry, Place};
use super::names::CutName;
use crate::bands::Bands;
use crate::lines::CurveId;
use crate::pieces::DEFAULT_ALLOWANCE_MM;
use crate::update::FacingProblem;

/// The margin of an end turned back beside an opening, mm.
pub const FACING_TURNED_MARGIN_MM: f64 = 10.0;

/// The least margin of a border with a facing, mm.
pub const FACED_MARGIN_MM: f64 = 10.0;

/// A garment that goes no farther than this past the middle of the body is half of one, mm.
const HALF_MM: f64 = 20.0;

/// The seam of a notch that is of no seam of the table.
const NO_SEAM: u32 = u32::MAX;

/// The edges of a part: see [`FacingPiece::outline`].
const EDGES: usize = 4;

/// The edge of a part an end of it is: end A, then end B.
const END_EDGES: [usize; 2] = [3, 1];

/// What the garment says of a part of a facing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FacingFit {
    /// The margin of each edge, mm.
    pub margins_mm: [f64; EDGES],
    /// The fold, at the edge that is on it.
    pub centre: [Option<PrintCentre>; EDGES],
    /// An end turned back only where the garment opens, on the left: it has the same seam on
    /// the right, sewn.
    pub left_only: [bool; 2],
    /// The piece to cut is the mirror image of the part in [`FacingPiece`], its ends the other way
    /// round: this and `margins_mm`, `centre`, `left_only` are of the part.
    pub mirrored: bool,
    /// The edges of the piece of the garment the two ends run along.
    along: [u32; 2],
}

/// A facing of the document on its garment.
#[derive(Clone, Debug)]
pub struct GarmentFacing {
    pub curve: CurveId,
    /// Width asked, mm.
    pub asked_mm: f64,
    /// Why there is no facing: the pattern is then as without it.
    pub problem: Option<FacingProblem>,
    /// Its letter as a number, after those of the seams and of the bands.
    pub label: u32,
    /// The facing: width, parts, the edges of the garment it is sewn to.
    pub piece: FacingPiece,
    /// Per part.
    pub fits: Vec<FacingFit>,
    /// The ring it is on, as [`super::bands::GarmentBand::ring`], and its girth as sewn, mm.
    pub ring: u32,
    pub ring_mm: f64,
    /// The ring of the same edges on the other side of the body.
    twin: Option<u32>,
    /// The problem before the parts were cut.
    found: Option<FacingProblem>,
}

impl GarmentFacing {
    fn new() -> Self {
        Self {
            curve: CurveId(0),
            asked_mm: 0.0,
            problem: None,
            label: 0,
            piece: FacingPiece::new(),
            fits: Vec::new(),
            ring: 0,
            ring_mm: 0.0,
            twin: None,
            found: None,
        }
    }

    fn clear(&mut self) {
        self.problem = None;
        self.label = 0;
        self.piece.clear();
        self.fits.clear();
        self.ring = 0;
        self.ring_mm = 0.0;
        self.twin = None;
        self.found = None;
    }

    /// The edges of the pieces it is sewn to, `(piece, edge)`, once each; none with a problem.
    pub fn sewn_edges(&self) -> impl Iterator<Item = (u32, u32)> + '_ {
        let held = self.problem.is_none();
        let edges = self.piece.ring_edges.iter().filter(move |_| held);
        edges.map(|e| (e.piece, e.edge))
    }

    /// Whether an end of it is turned back beside an opening.
    pub fn turned(&self) -> bool {
        let mut parts = self.piece.parts.iter();
        self.problem.is_none() && parts.any(|p| p.ends.contains(&FacingEnd::Turned))
    }

    /// Whether it finishes ring `ring`.
    fn on(&self, ring: u32) -> bool {
        self.problem.is_none() && (self.ring == ring || self.twin == Some(ring))
    }

    /// Whether it was found the same: what the cut of its parts adds is not read.
    fn same(&self, other: &Self) -> bool {
        (self.curve, self.found, self.ring, self.twin)
            == (other.curve, other.found, other.ring, other.twin)
            && (self.asked_mm.to_bits(), self.ring_mm.to_bits())
                == (other.asked_mm.to_bits(), other.ring_mm.to_bits())
            && self.piece == other.piece
            && self.fits == other.fits
    }

    /// The border it finishes, if the check of the way in names it.
    pub fn place(&self, entry: Option<&Entry>) -> Option<Place> {
        let mut borders = entry.into_iter().flat_map(|e| e.finish.iter().flatten());
        borders.find(|b| self.on(b.ring)).map(|b| b.at)
    }
}

/// A piece to cut of a facing: the part of it along one piece of the garment, upright as that
/// one, its box at the origin.
#[derive(Clone, Debug, Default)]
pub struct FacingCut {
    /// Index into [`FacingSet::facings`], and which of its parts, of how many.
    pub facing: u32,
    pub part: u32,
    pub parts: u32,
    /// The piece of the garment it is cut along, by its index in the seam table.
    pub of: u32,
    /// "Neck facing – Front, cut 2 + 2 in fusible interfacing": [`FacingSet::set_names`].
    pub name: CutName,
    /// The seam line: edge 0 is the one sewn to the garment.
    pub piece: PatternPiece,
    pub cut: CutLine,
    /// Where the darts of the garment meet the sewn edge.
    pub marks: Vec<NotchMark>,
    /// Cut twice, the second mirrored.
    pub pair: bool,
    centre: [Option<PrintCentre>; EDGES],
    notches: Vec<Notch>,
}

impl FacingCut {
    /// The part as the sheets, the fabric and the PDF take it.
    pub fn print(&self) -> PrintPiece<'_> {
        PrintPiece {
            piece: &self.piece,
            cut_line: &self.cut,
            notches: &self.marks,
            name: self.name.bare(),
            mirrored_pair: self.pair,
            centre: if self.folded() { &self.centre } else { &[] },
            gather: &[],
        }
    }

    /// The box it takes, in its frame.
    pub fn room(&self) -> [DVec2; 2] {
        self.cut.bbox
    }

    /// The point the sizes of a nested print are laid on: the first of the sewn edge.
    pub fn anchor(&self) -> DVec2 {
        self.piece.points.first().copied().unwrap_or(DVec2::ZERO)
    }

    /// The edge of it on the fold of the fabric, if there is one: its two ends.
    pub fn fold(&self) -> Option<[DVec2; 2]> {
        let edge = self.centre.iter().position(Option::is_some)?;
        let line = &self.piece.edges.get(edge)?.line;
        let points = self
            .piece
            .points
            .get(line.start as usize..line.end as usize)?;
        Some([*points.first()?, *points.last()?])
    }

    fn folded(&self) -> bool {
        self.centre.iter().any(Option::is_some)
    }

    /// The part `self.part` of `facing`.
    fn make(
        &mut self,
        facing: &FacingPiece,
        fit: &FacingFit,
        ws: &mut AllowanceWorkspace,
    ) -> Result<(), AllowanceError> {
        let part = self.part as usize;
        facing.outline(part, &mut self.piece);
        self.centre = fit.centre;
        let mut widths = fit.margins_mm;
        if fit.mirrored {
            // Never on the fold.
            mirror(&mut self.piece);
            widths.swap(1, 3);
        }
        let kinds = fit.centre.map(|c| c.map(|c| c.kind));
        let allowances = Allowances {
            widths: &widths,
            centre_x: f64::NAN,
            centre: if self.folded() { &kinds } else { &[] },
        };
        // The margins are whole up to their ends, as those of the garment they lie on.
        let sewing = Sewing {
            legs: &[],
            free: &[false; EDGES],
        };
        cut_line_with(&self.piece, allowances, sewing, ws, &mut self.cut)?;
        self.notches.clear();
        let darts = darts_of(facing, fit, part);
        self.notches
            .extend(darts.filter_map(|mm| dart_notch(&self.piece, 0, mm)));
        let notches = &self.notches;
        notch_marks(&self.piece, &widths, &self.cut, notches, &mut self.marks);
        Ok(())
    }
}

/// The notch of a facing where a dart of the garment meets it: `mm` along its edge `edge`.
pub(super) fn dart_notch(piece: &PatternPiece, edge: u32, mm: f64) -> Option<Notch> {
    let (at, along) = along_edge(piece, edge, mm)?;
    Some(Notch {
        seam: NO_SEAM,
        piece: 0,
        edge,
        s_mm: mm,
        from_start_mm: mm,
        at,
        // Out of the piece, which the outline has on its left (y down).
        dir: along.perp(),
        kind: NotchKind::Along,
        mate: NO_NOTCH,
    })
}

/// Where the darts meet the sewn edge of part `part` as it is cut, mm from its first point.
fn darts_of<'a>(
    facing: &'a FacingPiece,
    fit: &FacingFit,
    part: usize,
) -> impl Iterator<Item = f64> + 'a {
    let (darts, mirrored) = (facing.darts_of(part), fit.mirrored);
    let len_mm = facing.parts.get(part).map_or(0.0, |p| p.sewn_mm);
    (0..darts.len()).map(move |k| {
        if mirrored {
            len_mm - darts[darts.len() - 1 - k]
        } else {
            darts[k]
        }
    })
}

/// Turns the outline of a part into its mirror image across the grain, in the same box: again
/// with the piece on its left, edge 0 the sewn one, now from its other end, so that edges 1 and
/// 3 change places.
fn mirror(piece: &mut PatternPiece) {
    let [low, high] = piece.bbox;
    let across = |p: &mut DVec2| p.x = low.x + high.x - p.x;
    piece.points.iter_mut().for_each(across);
    piece.grain.iter_mut().for_each(across);
    across(&mut piece.label_at);
    if piece.edges.len() != EDGES || piece.points.len() < 2 {
        return;
    }
    piece.points.pop();
    let count = piece.points.len();
    let sewn = piece.edges[0].line.end as usize - 1;
    piece.points.reverse();
    piece.points.rotate_left(count - 1 - sewn);
    piece.points.push(piece.points[0]);
    piece.edges.swap(1, 3);
    let mut from = 0;
    for edge in &mut piece.edges {
        let to = from + (edge.line.end - edge.line.start);
        edge.line = from..to;
        // The last point of an edge is the first of the next.
        from = to - 1;
    }
}

/// The margin of an edge of the garment, `mm` without a facing.
pub(super) fn faced_margin(mm: f64, faced: bool) -> f64 {
    if faced { mm.max(FACED_MARGIN_MM) } else { mm }
}

/// A part of a facing that ends at a buttoned centre (M8): what
/// [`front_facing`](mou_pattern::lap::front_facing) glues to the facing of the lap.
#[derive(Clone, Debug, Default)]
pub struct LapJoin {
    /// The facing, and which of its parts: what [`FacingSet::merge`] takes.
    pub facing: u32,
    pub part: u32,
    /// At the first point of the centre edge; otherwise at its last.
    pub top: bool,
    /// The part in the frame of the piece it is along.
    pub piece: PatternPiece,
    /// Where the darts of the garment meet its sewn edge, mm from the first point.
    pub darts_mm: Vec<f64>,
}

impl LapJoin {
    pub fn join(&self) -> FacingJoin<'_> {
        FacingJoin {
            part: &self.piece,
            top: self.top,
        }
    }
}

/// The facings of a document on its garment.
#[derive(Clone, Debug, Default)]
pub struct FacingSet {
    /// The first `used` are the facings, by increasing line; the others wait with their buffers.
    facings: Vec<GarmentFacing>,
    used: usize,
    /// The same of the parts, facing after facing.
    parts: Vec<FacingCut>,
    used_parts: usize,
    /// How many were cut: after the first `used_parts` come those that are glued to the facing of a
    /// lap ([`FacingSet::merge`]).
    made_parts: usize,
    /// The letter of the first that holds.
    first_label: u32,
}

/// Two sets are the same if their facings were found the same: the parts are cut from them.
impl PartialEq for FacingSet {
    fn eq(&self, other: &Self) -> bool {
        let (a, b) = (self.facings(), other.facings());
        self.first_label == other.first_label
            && a.len() == b.len()
            && a.iter().zip(b).all(|(a, b)| a.same(b))
    }
}

impl FacingSet {
    /// The same on the pieces turned: see `scene::nest`.
    pub(super) fn turn(&mut self, turns: &Turns) {
        for facing in &mut self.facings[..self.used] {
            super::bands::turn_ring(&mut facing.piece.ring_edges, turns);
            for (part, fit) in facing.piece.parts.iter().zip(&mut facing.fits) {
                fit.along = fit.along.map(|e| turns.edge(part.piece, e));
            }
        }
    }

    /// The facings, by increasing line, orphans left out.
    pub fn facings(&self) -> &[GarmentFacing] {
        &self.facings[..self.used]
    }

    /// Those that hold.
    pub fn held(&self) -> impl Iterator<Item = &GarmentFacing> + Clone + '_ {
        self.facings().iter().filter(|f| f.problem.is_none())
    }

    /// The pieces to cut, facing after facing.
    pub fn parts(&self) -> &[FacingCut] {
        &self.parts[..self.used_parts]
    }

    pub fn is_empty(&self) -> bool {
        self.used == 0
    }

    /// Whether a facing finishes the border `ring`.
    pub fn faced(&self, ring: u32) -> bool {
        self.facings().iter().any(|f| f.on(ring))
    }

    /// Empties it, keeping the buffers.
    pub fn clear(&mut self) {
        self.used = 0;
        self.used_parts = 0;
        self.made_parts = 0;
        self.first_label = 0;
    }

    /// The parts that end at edge `edge` of `piece`, a buttoned centre, in the first places of
    /// `out`, which keeps its buffers; how many: one at each end of the edge at most. After
    /// [`FacingSet::resolve`].
    pub fn joins(&self, piece: u32, edge: u32, out: &mut Vec<LapJoin>) -> usize {
        let mut used = 0;
        for (f, facing) in (0..).zip(self.facings()) {
            if facing.problem.is_some() {
                continue;
            }
            let parts = facing.piece.parts.iter().zip(&facing.fits).enumerate();
            for (k, (part, fit)) in parts.filter(|(_, (p, _))| p.piece == piece) {
                // The sewn edge runs as the outline: it comes to the centre at its end B.
                for (end, top) in [(0, false), (1, true)] {
                    if part.ends[end] != FacingEnd::Turned || fit.along[end] != edge {
                        continue;
                    }
                    if used == out.len() {
                        out.push(LapJoin::default());
                    }
                    let join = &mut out[used];
                    (join.facing, join.part, join.top) = (f, small(k), top);
                    facing.piece.outline(k, &mut join.piece);
                    shift(&mut join.piece, facing.piece.origin(k));
                    join.darts_mm.clear();
                    join.darts_mm.extend_from_slice(facing.piece.darts_of(k));
                    used += 1;
                }
            }
        }
        used
    }

    /// Takes the parts `glued`, `[facing, part]`, away from [`FacingSet::parts`]: they are cut in
    /// one with the facing of a lap. After every [`FacingSet::cut`], which puts them all back, and
    /// whenever `glued` changes. `true` if the parts did. Allocates nothing once grown.
    pub fn merge(&mut self, glued: &[[u32; 2]]) -> bool {
        let made = &mut self.parts[..self.made_parts];
        let kept = |c: &FacingCut| !glued.contains(&[c.facing, c.part]);
        let count = made.iter().filter(|c| kept(c)).count();
        if count == self.used_parts && made[..count].iter().all(kept) {
            return false;
        }
        made.sort_unstable_by_key(|c| (!kept(c), c.facing, c.part));
        self.used_parts = count;
        true
    }

    /// Whether the facing with letter `label` is turned back beside a zip and has no part glued to
    /// the facing of a lap: it can be sewn on after those of the laps, once the zip is there.
    pub fn waits(&self, label: u32) -> bool {
        let mut own = (0..).zip(&self.facings);
        let glued = &self.parts[self.used_parts..self.made_parts];
        own.any(|(k, f): (u32, _)| {
            f.label == label && f.turned() && glued.iter().all(|c| c.facing != k)
        })
    }

    /// Whether part `part` of facing `facing` is glued to the facing of a lap.
    pub fn glued(&self, facing: u32, part: u32) -> bool {
        let glued = &self.parts[self.used_parts..self.made_parts];
        glued.iter().any(|c| (c.facing, c.part) == (facing, part))
    }

    /// What is done with the other end of the parts that end at a buttoned centre, an edge of a
    /// piece, and are glued to its facing: where the centre edge starts, then where it ends. `Sewn`
    /// without one, and where the other end is `buttoned` too.
    pub(crate) fn beyond(
        &self,
        (piece, edge): (u32, u32),
        buttoned: impl Fn(u32, u32) -> bool,
    ) -> [FacingEndNote; 2] {
        let mut out = [FacingEndNote::Sewn; 2];
        for (f, facing) in (0..).zip(self.facings()) {
            let parts = facing.piece.parts.iter().zip(&facing.fits).enumerate();
            for (k, (part, fit)) in parts.filter(|(_, (p, _))| p.piece == piece) {
                // As in `joins`: the end B of the sewn edge comes to where the centre edge starts.
                for (own, at) in [(1, 0), (0, 1)] {
                    let here = part.ends[own] == FacingEnd::Turned && fit.along[own] == edge;
                    let far = 1 - own;
                    if here && self.glued(f, small(k)) && !buttoned(piece, fit.along[far]) {
                        out[at] = end_note(part, fit, far);
                    }
                }
            }
        }
        out
    }

    /// Reads the facings of `doc` on a garment. `bands` are its waistbands and `work` what
    /// [`BandSet::resolve`] has just found on the same `doc` and `input`. The parts are not cut
    /// yet: [`FacingSet::cut`].
    pub fn resolve(
        &mut self,
        doc: &Bands,
        input: &BandsInput<'_>,
        bands: &BandSet,
        work: &mut BandWork,
    ) {
        self.clear();
        if doc.facings().len() == 0 || input.pieces.is_empty() || work.rings.missing > 0 {
            return;
        }
        let _span = tracing::trace_span!("facings").entered();
        let banded = bands.held().count();
        self.first_label = small(input.table.seams.len() + banded);
        work.corners.clear();
        let corners = work.openings.iter().map(|o| o.corner);
        work.corners.extend(corners);
        let whole = input.mirror || both_sides(input);
        for (curve, asked_mm) in doc.facings() {
            if self.used == self.facings.len() {
                self.facings.push(GarmentFacing::new());
            }
            let (before, rest) = self.facings.split_at_mut(self.used);
            let own = &mut rest[0];
            own.clear();
            (own.curve, own.asked_mm) = (curve, asked_mm);
            let Some(found) = find(input, whole, bands, before, work, own) else {
                continue;
            };
            own.found = found.err();
            own.problem = own.found;
            self.used += 1;
        }
    }

    /// Gives every part the margins of the garment, `of` a piece and its edge. Before
    /// [`FacingSet::cut`].
    pub fn set_margins(&mut self, of: impl Fn(u32, u32) -> Option<f64>) {
        for facing in &mut self.facings[..self.used] {
            let GarmentFacing { piece, fits, .. } = facing;
            for (k, (part, fit)) in piece.parts.iter().zip(fits).enumerate() {
                // The widest: a margin too wide can be trimmed.
                let border = piece.edges_of(k).iter();
                let border = border.filter_map(|e| of(e.piece, e.edge));
                let border = border.reduce(f64::max).unwrap_or(DEFAULT_ALLOWANCE_MM);
                let border = faced_margin(border, true);
                fit.margins_mm = [border, 0.0, 0.0, 0.0];
                for ((end, edge), along) in part.ends.iter().zip(END_EDGES).zip(fit.along) {
                    fit.margins_mm[edge] = match end {
                        FacingEnd::Fold => 0.0,
                        FacingEnd::Sewn { .. } => {
                            of(part.piece, along).unwrap_or(DEFAULT_ALLOWANCE_MM)
                        }
                        FacingEnd::Turned => FACING_TURNED_MARGIN_MM,
                    };
                }
            }
        }
    }

    /// Cuts the parts of the facings, and gives these their letters. One with a part that has no
    /// cut line is refused: never a wrong piece.
    pub fn cut(&mut self, ws: &mut AllowanceWorkspace) {
        self.used_parts = 0;
        let mut label = self.first_label;
        for (f, facing) in (0..).zip(&mut self.facings[..self.used]) {
            facing.problem = facing.found;
            if facing.problem.is_some() {
                continue;
            }
            let first = self.used_parts;
            let count = small(facing.piece.parts.len());
            for (k, (part, fit)) in (0..).zip(facing.piece.parts.iter().zip(&facing.fits)) {
                if self.used_parts == self.parts.len() {
                    self.parts.push(FacingCut::default());
                }
                let cut = &mut self.parts[self.used_parts];
                (cut.facing, cut.part, cut.parts) = (f, k, count);
                (cut.of, cut.pair) = (part.piece, part.copy);
                if let Err(err) = cut.make(&facing.piece, fit, ws) {
                    tracing::debug!(%err, curve = facing.curve.0, "a facing has no cut line");
                    facing.problem = Some(FacingProblem::Shape);
                    break;
                }
                self.used_parts += 1;
            }
            if facing.problem.is_some() {
                self.used_parts = first;
                continue;
            }
            facing.label = label;
            label = label.saturating_add(1);
        }
        self.made_parts = self.used_parts;
    }

    /// Writes the names of the parts: the border as `entry` calls it, if it does, and the piece
    /// of the garment, which `of` writes at the end of the string it is given.
    pub fn set_names(&mut self, entry: Option<&Entry>, of: impl Fn(u32, &mut String), lang: Lang) {
        for cut in &mut self.parts[..self.used_parts] {
            let facing = &self.facings[cut.facing as usize];
            let piece = DerivedPiece::Facing {
                at: match facing.place(entry) {
                    Some(Place::Neckline) => FacingAt::Neckline,
                    Some(Place::Top | Place::Bust) => FacingAt::Top,
                    Some(Place::Armhole) => FacingAt::Armhole,
                    Some(Place::Waist) => FacingAt::Waist,
                    _ => FacingAt::Border,
                },
                pair: cut.pair,
                fold: cut.folded(),
            };
            cut.name.write(piece, |out| of(cut.of, out), lang);
        }
    }
}

/// Moves `piece` by `by` in its frame.
fn shift(piece: &mut PatternPiece, by: DVec2) {
    let points = piece.points.iter_mut().chain(&mut piece.grain);
    points.chain(&mut piece.bbox).for_each(|p| *p += by);
    piece.label_at += by;
}

/// Makes `own`, of which the line and the width are set; `before` are those made already.
/// `None`: the line is not on the table. `whole`: the garment is on both sides of the body.
fn find(
    input: &BandsInput<'_>,
    whole: bool,
    bands: &BandSet,
    before: &[GarmentFacing],
    work: &mut BandWork,
    own: &mut GarmentFacing,
) -> Option<Result<(), FacingProblem>> {
    let curve = own.curve.0;
    let along = |piece: u32, edge: u32| {
        let body = input.bodies.get(piece as usize);
        body.is_some_and(|b| runs_along(b.mesh, edge, curve).is_some())
    };
    let mut why = None;
    for ring in 0..work.rings.rings.len() {
        let edges = work.rings.edges_of(ring);
        if !edges.iter().any(|e| along(e.piece, e.edge)) {
            continue;
        }
        match face(input, whole, bands, before, work, ring, own) {
            Ok(()) => return Some(Ok(())),
            Err(problem) => {
                why.get_or_insert(problem);
            }
        }
    }
    let sewn = || {
        let mut sides = input.table.seams.iter().flat_map(|s| s.sides);
        sides.any(|s| along(s.piece, s.edge))
    };
    why.or_else(|| sewn().then_some(FacingProblem::Sewn))
        .map(Err)
}

/// Puts `own` on ring `ring`.
fn face(
    input: &BandsInput<'_>,
    whole: bool,
    bands: &BandSet,
    before: &[GarmentFacing],
    work: &mut BandWork,
    ring: usize,
    own: &mut GarmentFacing,
) -> Result<(), FacingProblem> {
    let number = small(ring);
    if input.collars.collared(number) {
        return Err(FacingProblem::Collar);
    }
    let edges = work.rings.edges_of(ring);
    let mut banded = bands.held().flat_map(|b| &b.edges);
    if banded.any(|b| edges.iter().any(|e| same_edge(b, e))) {
        return Err(FacingProblem::Band);
    }
    if before.iter().any(|f| f.on(number)) {
        return Err(FacingProblem::Taken);
    }
    if work.slit_on(input.slits, ring) {
        return Err(FacingProblem::Slit);
    }
    if !whole {
        return Err(FacingProblem::NotClosed);
    }
    let of = FacingInput {
        table: input.table,
        pieces: input.pieces,
        rings: &work.rings,
        ring,
    };
    let spec = FacingSpec {
        width_mm: own.asked_mm,
        open: &work.corners,
    };
    facing(&of, &spec, &mut work.facing, &mut own.piece).map_err(|err| match err {
        FacingError::NotClosed => FacingProblem::NotClosed,
        FacingError::Gathered => FacingProblem::Gathered,
        FacingError::Narrow => FacingProblem::Narrow,
        FacingError::Shape => FacingProblem::Shape,
    })?;
    // A hem is turned up: a facing is for the borders the check of the way in says to finish.
    let mut length = [0.0; 2];
    for e in edges {
        let hems = input.hems.get(e.piece as usize);
        let hem = hems.and_then(|h| h.get(e.edge as usize)) == Some(&true);
        length[usize::from(hem)] += e.printed_mm;
    }
    if length[1] > length[0] {
        own.piece.clear();
        return Err(FacingProblem::Shape);
    }
    own.ring = number;
    own.ring_mm = work.rings.rings[ring].sewn_mm;
    own.twin = twin_of(&work.rings, ring);
    let GarmentFacing { piece, fits, .. } = own;
    fits.clear();
    fits.extend((0..piece.parts.len()).map(|k| fit(input, piece, k)));
    Ok(())
}

/// Whether the garment is on both sides of the middle of the body: half a garment, drawn without
/// the symmetry, has borders that close along its centres and finish nothing.
pub(super) fn both_sides(input: &BandsInput<'_>) -> bool {
    let mut points = input.bodies.iter().flat_map(|b| b.pos);
    let [mut left, mut right] = [false; 2];
    points.any(|p| {
        left |= p.x < -HALF_MM;
        right |= p.x > HALF_MM;
        left && right
    })
}

pub(super) fn same_edge(a: &RingEdge, b: &RingEdge) -> bool {
    (a.piece, a.edge) == (b.piece, b.edge)
}

/// The other ring of the same edges as `ring`, if there is one.
pub(super) fn twin_of(rings: &Rings, ring: usize) -> Option<u32> {
    let own = rings.edges_of(ring);
    let twin = |r: &usize| {
        let edges = rings.edges_of(*r);
        *r != ring
            && edges.len() == own.len()
            && edges.iter().all(|e| own.iter().any(|o| same_edge(e, o)))
    };
    (0..rings.rings.len()).find(twin).map(small)
}

/// What the garment says of part `k` of `facing`, but for the margins.
fn fit(input: &BandsInput<'_>, facing: &FacingPiece, k: usize) -> FacingFit {
    let part = &facing.parts[k];
    let piece = &input.pieces[part.piece as usize];
    let edges = facing.edges_of(k);
    let count = small(piece.outline.edges.len()).max(1);
    let along = [
        edges.first().map_or(0, |e| (e.edge + count - 1) % count),
        edges.last().map_or(0, |e| (e.edge + 1) % count),
    ];
    // The garment has the seams of a piece cut twice, or on the fold, on both sides.
    let twice = piece.copy || piece.centre.contains(&Some(CentreKind::Fold));
    let both_sides = |edge: u32| {
        let mut seams = input.table.seams.iter();
        let on = seams.find(|s| {
            let mut sides = s.sides.iter();
            sides.any(|s| (s.piece, s.edge) == (part.piece, edge))
        });
        twice && on.is_some_and(|s| !s.sides[1].twin)
    };
    let sides = input.sides.get(part.piece as usize).copied();
    let mut fit = FacingFit {
        margins_mm: [0.0; EDGES],
        centre: [None; EDGES],
        left_only: [false; 2],
        mirrored: !part.copy && !part.ends.contains(&FacingEnd::Fold),
        along,
    };
    for (e, &end) in part.ends.iter().enumerate() {
        match end {
            FacingEnd::Fold => {
                let side = sides.and_then(|s| *s.get(along[e] as usize)?);
                fit.centre[END_EDGES[e]] = side.map(|side| PrintCentre {
                    kind: CentreKind::Fold,
                    side,
                });
            }
            FacingEnd::Turned => fit.left_only[e] = both_sides(along[e]),
            FacingEnd::Sewn { .. } => {}
        }
    }
    fit
}

/// What the PDF says of end `e` of a part.
fn end_note(part: &FacingPart, fit: &FacingFit, e: usize) -> FacingEndNote {
    match part.ends[e] {
        FacingEnd::Fold => FacingEndNote::Fold,
        FacingEnd::Sewn { .. } => FacingEndNote::Sewn,
        FacingEnd::Turned => FacingEndNote::Turned {
            left_only: fit.left_only[e],
        },
    }
}

/// The facings of `set` for the PDF, pieces by their index in the seam table; the parts come
/// after those pieces, in the order of [`FacingSet::parts`]. `entry` names the borders.
pub(crate) fn print_facings(set: &FacingSet, entry: Option<&Entry>) -> Facings {
    let one = |(f, facing): (u32, &GarmentFacing)| {
        let held = facing.problem.is_none();
        let parts = facing.piece.parts.iter().zip(&facing.fits).enumerate();
        let parts =
            parts
                .filter(|&(k, _)| held && !set.glued(f, small(k)))
                .map(|(k, (part, fit))| {
                    let mut ends = [end_note(part, fit, 0), end_note(part, fit, 1)];
                    if fit.mirrored {
                        ends.swap(0, 1);
                    }
                    FacingPartNote {
                        ends,
                        darts_mm: darts_of(&facing.piece, fit, k).collect(),
                    }
                });
        Facing {
            id: facing.curve.0,
            label: facing.label,
            at: facing.place(entry).and_then(edging_kind),
            width_mm: facing.piece.width_mm,
            ring_mm: facing.ring_mm,
            parts: parts.collect(),
            sewn_edges: facing.sewn_edges().collect(),
            refused: facing.problem.map(|why| match why {
                FacingProblem::NotClosed => FacingRefusal::NotClosed,
                FacingProblem::Sewn => FacingRefusal::Sewn,
                FacingProblem::Taken => FacingRefusal::Taken,
                FacingProblem::Band => FacingRefusal::Band,
                FacingProblem::Collar => FacingRefusal::Collar,
                FacingProblem::Slit => FacingRefusal::Slit,
                FacingProblem::Gathered => FacingRefusal::Gathered,
                FacingProblem::Narrow => FacingRefusal::Narrow,
                FacingProblem::Shape => FacingRefusal::Shape,
            }),
        }
    };
    Facings {
        facings: (0..).zip(set.facings()).map(one).collect(),
    }
}

/// The border `at` as the cover names it; `None` for one that is not finished there.
pub(super) fn edging_kind(at: Place) -> Option<EdgingKind> {
    Some(match at {
        Place::Neckline => EdgingKind::Neckline,
        Place::Top => EdgingKind::OneShoulder,
        Place::Bust => EdgingKind::Top,
        Place::Armhole => EdgingKind::Armhole,
        Place::Waist => EdgingKind::Waist,
        _ => return None,
    })
}

fn small(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}
