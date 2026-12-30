//! The flies to cut (M8, `docs/plans/M8-patta.md`): for every closure of the kind
//! [`Fly`](crate::ClosureKind::Fly) that holds as a zip, the facing and the shield, as pieces of the
//! table, of the fabric and of the print after the bags of the pockets and before the bands, and the
//! line of the topstitching. Derived: never in the file.
//!
//! The zip under a fly is found by [`closures`](super::closures) as any other: here alone, and in
//! what is made from here, does a fly differ from it. Where the fly does not hold the plain zip
//! stays, with a [`FlyProblem`].
//!
//! The stage that fills a [`FlySet`] is `pattern/fly.rs`: here is what it finds, how its pieces are
//! cut, and which front the fly is on.
//!
//! # What the user may still change
//!
//! - The facing is a piece apart, sewn to the centre, and the outline of the front stays as it is:
//!   [`FlyPart::Facing`] is where it is cut.
//! - A zip on the centre front of trousers makes a fly by itself: the switch is `ZIP_MAKES_FLY` in
//!   `engine/fly.rs`.
//! - The side that lies over: [`OVER_IS_WEARERS_RIGHT`].

use glam::DVec2;
use mou_io::lang::{DerivedPiece, Lang};
use mou_io::pdf::{Flies, FlyNote, FlyRefusal};
use mou_pattern::allowance::{
    AllowanceWorkspace, Allowances, CutLine, NotchMark, Sewing, cut_line_with, notch_marks,
};
use mou_pattern::fly::{
    FLY_BENT_MM, FLY_FREE_EDGE, FLY_SHIELD_MM, FLY_UNDER_MM, FlyError, FlyInput, FlyWorkspace,
    fly_facing, fly_shield, fly_stitch, sewn_from_top, straight_run_mm, waist_edge,
};
use mou_pattern::outline::PatternPiece;
use mou_pattern::seams::{NO_NOTCH, Notch, NotchKind};
use mou_pattern::sheet::PrintPiece;
use mou_pattern::turn::Turns;

use super::closures::{ClosurePiece, ClosureSet, along_edge, ends_of};
use super::names::CutName;
use super::pockets::stretch;
use crate::closures::{CLOSURE_STEP_MM, ClosureKind, FLY_OPEN_MIN_MM};
use crate::lines::CurveId;
use crate::pieces::DEFAULT_ALLOWANCE_MM;
use crate::update::FlyProblem;

/// The least margin of the centre along the opening, on the front and on the facing, mm; and how
/// far below it the front keeps it.
pub const FLY_MARGIN_MM: f64 = 15.0;
pub const FLY_PAST_MM: f64 = 20.0;
/// What a waistband that starts at a fly has beyond the centre, on the side that lies under, mm: the
/// zip and the shield are behind it.
pub const FLY_BAND_MM: f64 = FLY_UNDER_MM + FLY_SHIELD_MM;
/// A centre that starts farther than this above the waist of the body, mm, does not start there: it
/// is that of a dress or of a jumpsuit.
const HIGH_MM: f64 = 60.0;
/// Two places on a chain closer than this are the same, mm.
const SAME_MM: f64 = 1e-6;

/// Which front lies over: the right one of the wearer, as with buttons (D199). The men's way is
/// the other one.
pub const OVER_IS_WEARERS_RIGHT: bool = true;

/// Whether the front that lies over is the mirrored copy of the one along an edge on the centre
/// front, as [`FlyInput::over_is_copy`](mou_pattern::fly::FlyInput::over_is_copy). `top_first`: the
/// edge starts at its upper end.
///
/// The edge alone tells the side: a piece may have both edges of the centre, one of each side. An
/// outline goes counter-clockwise with the right side up ([`mou_pattern::outline`]), so an edge that
/// goes down has its piece on the right of who looks at the wearer from the front: the left of the
/// wearer.
pub fn over_is_copy(top_first: bool) -> bool {
    top_first == OVER_IS_WEARERS_RIGHT
}

/// The fly over the zip of a centre front.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GarmentFly {
    /// Index in [`ClosureSet::closures`]: its zip.
    pub closure: u32,
    /// The front the facing is read from, as in the seam table, and its edge along the centre.
    pub piece: u32,
    pub edge: u32,
    /// See [`over_is_copy`].
    pub over_is_copy: bool,
    /// The line of the topstitching, in the frame of `piece`.
    pub stitch: Vec<DVec2>,
    /// Why there is no fly: the zip is plain, and the rest says nothing.
    pub problem: Option<FlyProblem>,
    /// The letter of its facing, as those of the seams.
    pub label: u32,
    /// The margin of the centre along it, mm.
    pub margin_mm: f64,
}

/// Where the fly of a closure is: what [`FlyInput`] reads.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct FlySeat {
    pub piece: u32,
    pub edge: u32,
    /// How long the opening is, mm from the upper end of the edge.
    pub open_mm: f64,
    top_first: bool,
    over_is_copy: bool,
}

impl FlySeat {
    fn input<'a>(&self, outline: &'a PatternPiece) -> FlyInput<'a> {
        FlyInput {
            outline,
            edge: self.edge,
            open_mm: [0.0, self.open_mm],
            top_first: self.top_first,
            over_is_copy: self.over_is_copy,
        }
    }
}

/// Where closure `k` of `set`, a fly that holds as a zip, is on the garment: on the front that lies
/// over, or on the one drawn if the other is its copy. `waist_y`: the waist of the body.
///
/// # Errors
/// [`FlyProblem::NotWaist`] for a closure that does not go down the centre front from the waist.
pub(super) fn seat<'a>(
    set: &ClosureSet,
    k: u32,
    piece: &impl Fn(u32) -> Option<ClosurePiece<'a>>,
    waist_y: f64,
) -> Result<FlySeat, FlyProblem> {
    let of = set.closures.get(k as usize).ok_or(FlyProblem::Shape)?;
    if of.curve != CurveId::CENTRE_FRONT || of.fall <= 0.0 || !of.reaches[0] {
        return Err(FlyProblem::NotWaist);
    }
    let mut found = None;
    // The first edge of the chain, on each of the pieces that have it.
    let first = |chain: [f64; 2]| chain[0].min(chain[1]).abs() < SAME_MM;
    for e in set.edges_of(k).filter(|e| first(e.chain_mm)) {
        let own = piece(e.piece).ok_or(FlyProblem::Shape)?;
        let ([_, open_mm], top_first) = stretch(e, own.outline).ok_or(FlyProblem::Shape)?;
        let ends = ends_of(own.mesh, e.edge).ok_or(FlyProblem::Shape)?;
        let top = own.pos.get(ends[usize::from(!top_first)] as usize);
        if top.is_none_or(|p| p.y > waist_y + HIGH_MM) {
            return Err(FlyProblem::NotWaist);
        }
        let over_is_copy = over_is_copy(top_first);
        // One edge stands for both sides, its twin is the copy: that of a pair, or the other half of
        // a piece on the fold at the back. Of two, each on its own side, the one that lies over.
        if found.is_none() || !over_is_copy {
            found = Some(FlySeat {
                piece: e.piece,
                edge: e.edge,
                open_mm,
                top_first,
                over_is_copy,
            });
        }
    }
    found.ok_or(FlyProblem::Shape)
}

/// How long the zip of a fly at `seat` can be where the centre bends before its end, mm: whole
/// steps. `None` if it does not, or if what is straight is too short for any fly.
pub(super) fn straight_mm(seat: &FlySeat, outline: &PatternPiece) -> Option<f64> {
    let run = straight_run_mm(outline, seat.edge, seat.top_first, FLY_BENT_MM);
    if run >= seat.open_mm {
        return None;
    }
    let mm = (run / CLOSURE_STEP_MM).floor() * CLOSURE_STEP_MM;
    (mm >= FLY_OPEN_MIN_MM).then_some(mm)
}

/// Which of the pieces of a fly.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FlyPart {
    /// Behind the front that lies over, cut once.
    #[default]
    Facing,
    /// Behind the zip, cut once and folded.
    Shield,
}

/// A piece of a fly to cut, always once.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FlyCut {
    /// Index in [`FlySet::flies`].
    pub fly: u32,
    pub part: FlyPart,
    /// "Fly guard, cut 1": [`FlySet::set_names`].
    pub name: CutName,
    /// The seam line; edge 0 of the facing is sewn to the front.
    pub piece: PatternPiece,
    pub cut: CutLine,
    pub marks: Vec<NotchMark>,
    /// The line the shield is folded along.
    pub fold: Option<[DVec2; 2]>,
    /// The front it is behind, by its index in the seam table.
    pub of: u32,
    /// Its upper end on the centre: what the sizes of a nested print are laid on.
    pub anchor: DVec2,
    /// Which of its edges is on the waist.
    waist: u32,
}

impl FlyCut {
    /// The piece as the sheets, the fabric and the PDF take it.
    pub fn print(&self) -> PrintPiece<'_> {
        PrintPiece {
            piece: &self.piece,
            cut_line: &self.cut,
            notches: &self.marks,
            name: self.name.bare(),
            mirrored_pair: false,
            centre: &[],
            gather: &[],
        }
    }

    /// The box it takes, in its frame.
    pub fn room(&self) -> [DVec2; 2] {
        self.cut.bbox
    }

    /// Cuts it: `margin_mm` along the centre, and at the waist the margin of the front there, which
    /// is a free border or not (`free`).
    fn cut(
        &mut self,
        margin_mm: f64,
        (waist_mm, free): (f64, bool),
        ws: &mut AllowanceWorkspace,
    ) -> Result<(), FlyProblem> {
        let mut widths = match self.part {
            FlyPart::Facing => {
                let mut widths = [margin_mm; 4];
                widths[FLY_FREE_EDGE as usize] = 0.0;
                widths
            }
            // The long edges have what the side that lies under is folded by: laid with their cut
            // edge on that of the fold, the shield ends where the waistband does ([`FLY_BAND_MM`]).
            FlyPart::Shield => {
                let long = margin_mm - FLY_UNDER_MM;
                [long, DEFAULT_ALLOWANCE_MM, long, DEFAULT_ALLOWANCE_MM]
            }
        };
        widths[self.waist as usize] = waist_mm;
        let mut borders = [false; 4];
        borders[self.waist as usize] = free;
        let allowances = Allowances {
            widths: &widths,
            centre_x: f64::NAN,
            centre: &[],
        };
        let sewing = Sewing {
            legs: &[],
            free: &borders,
        };
        cut_line_with(&self.piece, allowances, sewing, ws, &mut self.cut)
            .map_err(|_| FlyProblem::Shape)?;
        self.marks.clear();
        if self.part == FlyPart::Facing {
            // Where the zip ends: on the front there is its circle.
            let len = self.piece.edges[0].len_mm;
            let end = if self.anchor == self.piece.points[0] {
                len
            } else {
                0.0
            };
            let (at, along) = along_edge(&self.piece, 0, end).ok_or(FlyProblem::Shape)?;
            let notch = Notch {
                seam: u32::MAX,
                piece: 0,
                edge: 0,
                s_mm: end,
                from_start_mm: end,
                at,
                // Out of the piece, which the outline has on its left (y down).
                dir: along.perp(),
                kind: NotchKind::Along,
                mate: NO_NOTCH,
            };
            notch_marks(&self.piece, &widths, &self.cut, &[notch], &mut self.marks);
        }
        Ok(())
    }
}

/// The flies of a garment, and their pieces.
#[derive(Clone, Debug, Default)]
pub struct FlySet {
    /// The first `used` are the flies; the others wait with their buffers. So `parts`.
    flies: Vec<GarmentFly>,
    used: usize,
    parts: Vec<FlyCut>,
    used_parts: usize,
}

impl PartialEq for FlySet {
    fn eq(&self, other: &Self) -> bool {
        self.flies() == other.flies() && self.parts() == other.parts()
    }
}

impl FlySet {
    /// The same on the pieces turned: see `scene::nest`.
    pub(super) fn turn(&mut self, turns: &Turns) {
        for fly in &mut self.flies[..self.used] {
            turns.set(fly.piece, &mut fly.edge);
        }
    }

    /// The flies of the document, refused ones too.
    pub fn flies(&self) -> &[GarmentFly] {
        &self.flies[..self.used]
    }

    /// Writes the names of the pieces.
    pub(super) fn set_names(&mut self, lang: Lang) {
        for cut in &mut self.parts[..self.used_parts] {
            let piece = match cut.part {
                FlyPart::Facing => DerivedPiece::FlyFacing,
                FlyPart::Shield => DerivedPiece::FlyShield,
            };
            cut.name.write(piece, |_| {}, lang);
        }
    }

    /// Those that hold: at most one, a garment has one centre front.
    pub fn held(&self) -> impl Iterator<Item = &GarmentFly> {
        self.flies().iter().filter(|f| f.problem.is_none())
    }

    /// The pieces to cut of those that hold: of each the facing, then the shield.
    pub fn parts(&self) -> &[FlyCut] {
        &self.parts[..self.used_parts]
    }

    pub(super) fn clear(&mut self) {
        (self.used, self.used_parts) = (0, 0);
    }

    /// Reads the flies of `closures`: where they are, the shape of their pieces and the
    /// topstitching. The pieces are not cut yet: [`FlySet::cut`].
    pub(super) fn resolve<'a>(
        &mut self,
        closures: &ClosureSet,
        piece: &impl Fn(u32) -> Option<ClosurePiece<'a>>,
        waist_y: f64,
        ws: &mut FlyWorkspace,
    ) {
        self.clear();
        for (k, c) in (0..).zip(&closures.closures) {
            if c.asked.kind != ClosureKind::Fly || c.problem.is_some() {
                continue;
            }
            if self.used == self.flies.len() {
                self.flies.push(GarmentFly::default());
            }
            let fly = &mut self.flies[self.used];
            fly.stitch.clear();
            (fly.closure, fly.piece, fly.edge, fly.label) = (k, 0, 0, 0);
            (fly.over_is_copy, fly.margin_mm) = (false, 0.0);
            while self.parts.len() < self.used_parts + 2 {
                self.parts.push(FlyCut::default());
            }
            let parts = &mut self.parts[self.used_parts..self.used_parts + 2];
            let made = seat(closures, k, piece, waist_y).and_then(|seat| {
                let outline = piece(seat.piece).ok_or(FlyProblem::Shape)?.outline;
                shape(fly, &seat, outline, parts, ws)
            });
            fly.problem = made.err();
            if fly.problem.is_none() {
                let margins = closures.edges_of(k).map(|e| e.margin_mm);
                fly.margin_mm = margins.fold(FLY_MARGIN_MM, f64::max);
                for part in parts {
                    part.fly = u32::try_from(self.used).unwrap_or(u32::MAX);
                }
                self.used_parts += 2;
            }
            self.used += 1;
        }
    }

    /// Cuts the pieces of the flies and gives these their letters, from `label` on. `waist`: the
    /// margin of a front, by its index in the seam table, at the waist beside its edge on the
    /// centre, and whether that is a free border.
    pub(super) fn cut(
        &mut self,
        mut label: u32,
        waist: impl Fn(&GarmentFly) -> Option<(f64, bool)>,
        ws: &mut AllowanceWorkspace,
    ) {
        let held = self.flies[..self.used].iter_mut();
        for fly in held.filter(|f| f.problem.is_none()) {
            fly.label = label;
            label = label.saturating_add(1);
        }
        for part in &mut self.parts[..self.used_parts] {
            let fly = &self.flies[part.fly as usize];
            let at_waist = waist(fly).unwrap_or((DEFAULT_ALLOWANCE_MM, true));
            if part.cut(fly.margin_mm, at_waist, ws).is_err() {
                // A plain outline always takes its margins: there is nothing to print of it.
                tracing::error!(part = ?part.part, "a piece of a fly has no cut line");
            }
        }
    }
}

/// The stitching and the two pieces of `fly` at `seat` of the front `outline`.
fn shape(
    fly: &mut GarmentFly,
    seat: &FlySeat,
    outline: &PatternPiece,
    parts: &mut [FlyCut],
    ws: &mut FlyWorkspace,
) -> Result<(), FlyProblem> {
    let [facing, shield] = parts else {
        return Err(FlyProblem::Shape);
    };
    (fly.piece, fly.edge) = (seat.piece, seat.edge);
    fly.over_is_copy = seat.over_is_copy;
    let input = seat.input(outline);
    fly_facing(&input, ws, &mut facing.piece).map_err(|err| match err {
        FlyError::Curved => FlyProblem::Curved,
        FlyError::Short => FlyProblem::Short,
        FlyError::Shape => FlyProblem::Shape,
    })?;
    fly_stitch(&input, &mut fly.stitch);
    if fly.stitch.is_empty() {
        return Err(FlyProblem::Shape);
    }
    let sewn = facing.piece.edge_points(0);
    let top = if sewn_from_top(seat.top_first, seat.over_is_copy) {
        sewn.first()
    } else {
        sewn.last()
    };
    facing.anchor = top.copied().unwrap_or(DVec2::ZERO);
    facing.waist = waist_edge(seat.top_first, seat.over_is_copy);
    (facing.part, facing.fold) = (FlyPart::Facing, None);
    shield.fold = Some(fly_shield(seat.open_mm, &mut shield.piece));
    shield.anchor = DVec2::ZERO;
    // See `fly_shield`: 0 and 2 are the long edges.
    shield.waist = 3;
    shield.part = FlyPart::Shield;
    for part in [facing, shield] {
        part.of = seat.piece;
    }
    Ok(())
}

/// The flies as the PDF says them.
pub(crate) fn print_flies(set: &FlySet, closures: &ClosureSet) -> Flies {
    let note = |f: &GarmentFly| {
        let zip = closures.closures.get(f.closure as usize)?;
        Some(FlyNote {
            id: zip.curve.0,
            label: f.label,
            piece: f.piece,
            edge: f.edge,
            margin_mm: f.margin_mm,
            stitch: f.stitch.clone(),
            refused: f.problem.map(|why| match why {
                FlyProblem::NotWaist => FlyRefusal::NotWaist,
                FlyProblem::Curved => FlyRefusal::Curved,
                FlyProblem::Short => FlyRefusal::Short,
                FlyProblem::Shape => FlyRefusal::Shape,
            }),
        })
    };
    Flies {
        flies: set.flies().iter().filter_map(note).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_garment_without_flies_prints_none() {
        let set = print_flies(&FlySet::default(), &ClosureSet::default());
        assert_eq!(set, Flies::NONE);
    }
}
