//! The bags of the pockets to cut (M8, `docs/plans/M8-tasche.md`): what
//! [`closures::pockets`](super::closures::pockets) finds, as pieces of the table, of the fabric
//! and of the print, after the facings and before the bands. Derived: never in the file.
//!
//! # Which way round
//!
//! A bag is the garment gone on beyond the seam ([`mou_pattern::pocket`]), so it has the right
//! side of the piece it is read from. The other piece of the seam lies on the other side of it, and
//! takes the mirror image. So a bag is always cut in a pair, one mirrored, also where the garment
//! is cut once: one for each piece of the seam. A pocket on both sides of the garment has two
//! pairs, each its own piece.

use glam::DVec2;
use mou_io::lang::{DerivedPiece, Lang};
use mou_io::pdf::{PocketNote, PocketRefusal, Pockets};
use mou_pattern::allowance::{
    AllowanceError, AllowanceWorkspace, Allowances, CutLine, NotchMark, Sewing, cut_line_with,
    notch_marks,
};
use mou_pattern::outline::PatternPiece;
use mou_pattern::pocket::{PocketError, PocketInput, PocketWorkspace, pocket_bag, sewn_from_top};
use mou_pattern::seams::{NO_NOTCH, Notch, NotchKind, SeamTable};
use mou_pattern::sheet::PrintPiece;

use super::closures::pockets::PocketSet;
use super::closures::{ClosureEdge, along_edge};
use super::names::CutName;
use crate::pieces::DEFAULT_ALLOWANCE_MM;
use crate::update::{PocketProblem, PocketSides};

/// The notches of a bag are of no seam.
const NO_SEAM: u32 = u32::MAX;

/// A bag to cut: always in a pair, one mirrored.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PocketCut {
    /// Index in [`PocketSet::pockets`].
    pub pocket: u32,
    /// Which of the bags of the pocket it is, from 0, of how many: the left one first.
    pub part: u32,
    pub parts: u32,
    /// The piece of the garment it is read from, by its index in the seam table.
    pub of: u32,
    /// "Left pocket bag, cut 2": [`PocketCuts::set_names`].
    pub name: CutName,
    /// The sewn edge starts at the upper end of the stretch, not at the lower one.
    pub from_top: bool,
    /// The seam line, in the frame of the piece `of`: edge 0 is sewn to the garment, edge 1 is the
    /// bag.
    pub piece: PatternPiece,
    pub cut: CutLine,
    /// The ends of the opening for the hand, on the sewn edge: on the garment they have a circle.
    pub marks: Vec<NotchMark>,
}

impl PocketCut {
    /// The bag as the sheets, the fabric and the PDF take it.
    pub fn print(&self) -> PrintPiece<'_> {
        PrintPiece {
            piece: &self.piece,
            cut_line: &self.cut,
            notches: &self.marks,
            name: self.name.bare(),
            mirrored_pair: true,
            centre: &[],
            gather: &[],
        }
    }

    /// The box it takes, in its frame.
    pub fn room(&self) -> [DVec2; 2] {
        self.cut.bbox
    }

    /// The point the sizes of a nested print are laid on: the upper end of the sewn edge.
    pub fn anchor(&self) -> DVec2 {
        let sewn = self.piece.edges.first().map(|e| e.line.clone());
        let at = sewn.map_or(0, |line| {
            if self.from_top {
                line.start
            } else {
                line.end.saturating_sub(1)
            }
        });
        let points = &self.piece.points;
        points.get(at as usize).copied().unwrap_or(DVec2::ZERO)
    }
}

/// The bags of the pockets of a garment.
#[derive(Clone, Debug, Default)]
pub struct PocketCuts {
    /// The first `used` are the bags, pocket after pocket; the others wait with their buffers.
    parts: Vec<PocketCut>,
    used: usize,
    /// The letter of the first pocket that holds.
    first_label: u32,
    /// Two edges of a piece as one, for a stretch in two seams.
    joined: PatternPiece,
    /// The bag as the other piece of the seam would have it: only whether there is one.
    trial: PatternPiece,
}

impl PartialEq for PocketCuts {
    fn eq(&self, other: &Self) -> bool {
        self.first_label == other.first_label && self.parts() == other.parts()
    }
}

impl PocketCuts {
    pub fn parts(&self) -> &[PocketCut] {
        &self.parts[..self.used]
    }

    /// Writes the names of the bags, those of the pockets of `set`.
    pub(super) fn set_names(&mut self, set: &PocketSet, lang: Lang) {
        for cut in &mut self.parts[..self.used] {
            let Some(pocket) = set.pockets.get(cut.pocket as usize) else {
                continue;
            };
            let piece = match (pocket.sides, cut.part) {
                (PocketSides::One, _) => DerivedPiece::PocketBag,
                (PocketSides::Both, 0) => DerivedPiece::LeftPocketBag,
                (PocketSides::Both | PocketSides::Right, _) => DerivedPiece::RightPocketBag,
            };
            cut.name.write(piece, |_| {}, lang);
        }
    }

    /// The letter of pocket `k` of `set`: the pockets that hold have theirs in order.
    pub fn label(&self, set: &PocketSet, k: usize) -> u32 {
        let before = set.pockets.iter().take(k);
        let held = before.filter(|p| p.problem.is_none()).count();
        self.first_label
            .saturating_add(u32::try_from(held).unwrap_or(u32::MAX))
    }

    /// The first free letter is now `label`.
    pub(super) fn set_first_label(&mut self, label: u32) {
        self.first_label = label;
    }

    /// Cuts the bags of `set`, whose edges have their margins, from the pieces of the garment by
    /// their index in `table`. A pocket whose bag would not hold gets its problem and loses its
    /// edges and marks. `first_label` is the first free letter. Without `cut_ws` the bags have no
    /// cut line, which allocates: for a pocket only thought of.
    pub fn cut<'a>(
        &mut self,
        set: &mut PocketSet,
        table: &SeamTable,
        outline: impl Fn(u32) -> Option<&'a PatternPiece>,
        first_label: u32,
        ws: &mut PocketWorkspace,
        mut cut_ws: Option<&mut AllowanceWorkspace>,
    ) {
        self.used = 0;
        self.first_label = first_label;
        for (k, pocket) in (0..).zip(&mut set.pockets) {
            if pocket.problem.is_some() {
                continue;
            }
            let sides = table.seams.get(pocket.seam as usize).map(|s| &s.sides);
            let [own, other] = [0, 1].map(|n| sides.map(|sides| sides[n].piece));
            let parts = if pocket.sides == PocketSides::Both {
                2
            } else {
                1
            };
            let first = self.used;
            if self.parts.len() < first + parts {
                self.parts.resize_with(first + parts, PocketCut::default);
            }
            let (one, two) = self.parts[first..first + parts].split_at_mut(1);
            let [from, to] = pocket.span;
            let share = pocket.open.map(|mm| (mm - from) / (to - from));
            let edges = &set.edges;
            let joined = &mut self.joined;
            let made = sewn_to(edges, (k, own), &outline, joined)
                .and_then(|(e, input)| {
                    make(&mut one[0], e, &input, share, ws, cut_ws.as_deref_mut())
                })
                // The other piece takes the mirror image of the same bag: its own seam line has to
                // take one too, and may be the more curved.
                .and_then(|()| {
                    let (_, input) = sewn_to(edges, (k, other), &outline, joined)?;
                    pocket_bag(&input, ws, &mut self.trial).map_err(problem_of)
                });
            if let Err(problem) = made {
                pocket.problem = Some(problem);
                set.edges.retain(|e| e.closure != k);
                set.marks.retain(|m| m.closure != k);
                continue;
            }
            for two in two {
                two.piece.clone_from(&one[0].piece);
                two.cut.clone_from(&one[0].cut);
                two.marks.clone_from(&one[0].marks);
                (two.of, two.from_top) = (one[0].of, one[0].from_top);
            }
            self.used += parts;
            for (part, cut) in (0..).zip(&mut self.parts[first..first + parts]) {
                (cut.pocket, cut.part) = (k, part);
                cut.parts = if parts == 2 { 2 } else { 1 };
            }
        }
    }
}

/// The stretch of `e` sewn to the bag, as [`PocketInput`] takes it: from the upper end of the
/// edge, and whether that is its first point.
pub(super) fn stretch(e: &ClosureEdge, outline: &PatternPiece) -> Option<([f64; 2], bool)> {
    let [a, b] = e.open_mm?;
    let top_first = e.chain_mm[0] <= e.chain_mm[1];
    if top_first {
        return Some(([a, b], true));
    }
    let len = outline.edges.get(e.edge as usize)?.len_mm;
    Some(([len - b, len - a], false))
}

/// Where pocket `k` is sewn to `piece`, by its index in the seam table: its edge there, the upper
/// one of two that go on into each other, and what [`pocket_bag`] reads, of `joined` for two.
fn sewn_to<'a, 'b>(
    edges: &'b [ClosureEdge],
    (k, piece): (u32, Option<u32>),
    outline: &impl Fn(u32) -> Option<&'a PatternPiece>,
    joined: &'b mut PatternPiece,
) -> Result<(&'b ClosureEdge, PocketInput<'b>), PocketProblem>
where
    'a: 'b,
{
    let mut own = (edges.iter()).filter(|e| e.closure == k && Some(e.piece) == piece);
    let (upper, lower) = (own.next(), own.next());
    let found = upper.and_then(|e| {
        let outline = outline(e.piece)?;
        let sewn = stretch(e, outline)?;
        let (outline, edge, (span_mm, top_first)) = match lower {
            None => (outline, e.edge, sewn),
            Some(lower) => {
                let below = stretch(lower, outline)?;
                let sewn = join([(e, sewn), (lower, below)], outline, joined);
                (&*joined, 0, sewn)
            }
        };
        let input = PocketInput {
            outline,
            edge,
            span_mm,
            top_first,
        };
        Some((e, input))
    });
    found.ok_or(PocketProblem::Shape)
}

fn problem_of(err: PocketError) -> PocketProblem {
    match err {
        PocketError::Short => PocketProblem::Short,
        PocketError::Shape => PocketProblem::Shape,
    }
}

/// Two edges of `outline`, `upper` and `lower`, that go on into each other
/// ([`goes_on`](super::closures::pockets::goes_on)), as edge 0 of `joined`: their points as they
/// are, the one they share once. With each the part of the stretch on it, as [`stretch`] says it;
/// returns the whole stretch, the same way. Nothing else of `joined` says anything.
fn join(
    [(upper, (above, top_first)), (lower, (below, _))]: [(&ClosureEdge, ([f64; 2], bool)); 2],
    outline: &PatternPiece,
    joined: &mut PatternPiece,
) -> ([f64; 2], bool) {
    let [first, second] = if top_first {
        [upper, lower]
    } else {
        [lower, upper]
    };
    let [first, second] = [first, second].map(|e| outline.edge_points(e.edge as usize));
    joined.clear();
    joined.points.extend_from_slice(first);
    joined.points.extend(second.iter().skip(1));
    let len = |e: &ClosureEdge| outline.edges.get(e.edge as usize).map_or(0.0, |e| e.len_mm);
    if let Some(edge) = outline.edges.get(upper.edge as usize) {
        let mut edge = edge.clone();
        edge.line = 0..u32::try_from(joined.points.len()).unwrap_or(u32::MAX);
        edge.len_mm = len(upper) + len(lower);
        joined.edges.push(edge);
    }
    ([above[0], len(upper) + below[1]], top_first)
}

/// The bag of `input`, on edge `e` or on it and the one it goes on into, into `cut`; `open`: where the opening for the hand starts and
/// ends, as shares of the stretch from its upper end.
fn make(
    cut: &mut PocketCut,
    e: &ClosureEdge,
    input: &PocketInput<'_>,
    open: [f64; 2],
    ws: &mut PocketWorkspace,
    cut_ws: Option<&mut AllowanceWorkspace>,
) -> Result<(), PocketProblem> {
    pocket_bag(input, ws, &mut cut.piece).map_err(problem_of)?;
    (cut.of, cut.from_top) = (e.piece, sewn_from_top(input.top_first));
    let Some(cut_ws) = cut_ws else {
        cut.cut.clear();
        cut.marks.clear();
        return Ok(());
    };
    let widths = [e.margin_mm, DEFAULT_ALLOWANCE_MM];
    let allowances = Allowances {
        widths: &widths,
        centre_x: f64::NAN,
        centre: &[],
    };
    // The margins are whole up to their ends, as those of the garment they lie on.
    let sewing = Sewing {
        legs: &[],
        free: &[false; 2],
    };
    cut_line_with(&cut.piece, allowances, sewing, cut_ws, &mut cut.cut)
        .map_err(|_: AllowanceError| PocketProblem::Shape)?;
    let len = cut.piece.edges[0].len_mm;
    let notches = open.map(|share| {
        let share = if cut.from_top { share } else { 1.0 - share };
        let mm = share * len;
        let (at, along) = along_edge(&cut.piece, 0, mm).unwrap_or_default();
        Notch {
            seam: NO_SEAM,
            piece: 0,
            edge: 0,
            s_mm: mm,
            from_start_mm: mm,
            at,
            // Out of the piece, which the outline has on its left (y down).
            dir: along.perp(),
            kind: NotchKind::Along,
            mate: NO_NOTCH,
        }
    });
    notch_marks(&cut.piece, &widths, &cut.cut, &notches, &mut cut.marks);
    Ok(())
}

/// The pockets as the PDF says them.
pub(crate) fn print_pockets(set: &PocketSet, cuts: &PocketCuts) -> Pockets {
    let note = |(k, p): (usize, &super::closures::pockets::SeamPocket)| {
        let held = p.problem.is_none();
        let edges = || {
            set.edges
                .iter()
                .filter(move |e| held && e.closure as usize == k)
        };
        PocketNote {
            id: p.curve.0,
            label: if held { cuts.label(set, k) } else { 0 },
            seam: p.seam,
            below: p.below,
            both: p.sides == PocketSides::Both,
            right_only: p.sides == PocketSides::Right,
            open_mm: p.open.map(|mm| mm - p.span[0]),
            sewn: edges()
                .filter_map(|e| Some((e.piece, e.edge, e.open_mm?)))
                .collect(),
            margin_mm: edges().map(|e| e.margin_mm).fold(0.0, f64::max),
            refused: p.problem.map(|why| match why {
                PocketProblem::Short => PocketRefusal::Short,
                PocketProblem::Zip => PocketRefusal::Zip,
                PocketProblem::Slit => PocketRefusal::Slit,
                PocketProblem::Gathered => PocketRefusal::Gathered,
                PocketProblem::Facing => PocketRefusal::Facing,
                PocketProblem::Shape => PocketRefusal::Shape,
                PocketProblem::Unsewn => PocketRefusal::Unsewn,
            }),
        }
    };
    Pockets {
        pockets: set.pockets.iter().enumerate().map(note).collect(),
    }
}
