//! The slits of the document on the pattern (M8, "Tappa spacco"): the stretch of a seam that
//! stays open from the free border at its bottom up, also when the garment is worn.
//!
//! A slit is read as a zip is, along the chain of its line, into a [`ClosureSet`] of its own.
//! The rules that differ:
//!
//! - It starts at the end of the chain that is on the free border, and climbs from there;
//!   elsewhere it is refused ([`ClosureProblem::NotAtHem`]).
//! - It never opens its seam whole. Going up from the border it ends [`CLOSURE_CLEAR_MM`]
//!   before the first other seam that meets the chain, the end of the chain, the zip or the
//!   opening left for one (D116); and at the line of the hips, if it starts below them. Asked
//!   for more it goes as far as that ([`ClosureNote::Short`]): the longest it can be is
//!   [`SeamClosure::seam_mm`].
//! - Slits never go on into each other: each is a group of its own.
//! - A border has a waistband or slits, not both: the band would be sewn across the opening.
//!   The one put second is refused: a new slit by its chip ([`first_slit`]), a band by
//!   `scene::bands`, which is the rule for a document with both.
//!
//! A buttoned centre takes neither a zip nor a slit ([`ClosureProblem::Buttons`]).
//!
//! Along a slit and [`SLIT_ABOVE_MM`] past its end the margin is [`SLIT_ALLOWANCE_MM`].

use std::ops::Range;

use glam::Vec3A;
use mou_pattern::seams::SeamTable;

use super::track::FirstZip;
use super::{
    CLOSURE_CLEAR_MM, CLOSURE_SHORT_MM, ClosurePiece, ClosureSet, ClosureWork, Link, SAME_MM,
    SeamClosure, keeps_out, place_of, write_edges,
};
use crate::closures::{CLOSURE_STEP_MM, Closure, ClosureFrom, Slit};
use crate::lines::CurveId;
use crate::update::{ClosureNote, ClosurePlace, ClosureProblem};

/// The margin along a slit, both sides, mm: a facing of 30, as deep as a hem, which it
/// meets at the corner, and 5 to turn under. A wider one the user chose stays.
pub const SLIT_ALLOWANCE_MM: f64 = 35.0;

/// How far past the end of a slit that margin goes on, mm: what the seam above is fastened on.
/// Never into another seam, which is at least as far.
pub const SLIT_ABOVE_MM: f64 = CLOSURE_CLEAR_MM;

/// A seam that climbs less than this (its [`SeamClosure::fall`]; about 20° from level) has no
/// bottom for a slit to start from.
const UPRIGHT_FALL: f64 = 0.35;

/// What bounds a slit besides the seams.
#[derive(Clone, Copy)]
pub struct SlitBounds<'a> {
    /// The height of the line of the hips on the body, mm; NaN without one.
    pub hip_y: f64,
    /// The zips, resolved.
    pub zips: &'a ClosureSet,
    /// The centre the program leaves open down to the hips (D116), if it does.
    pub found: Option<ClosurePlace>,
}

/// The slits `doc` on the pieces of `table`, into `out`; `path` is a buffer. The rest as
/// [`resolve`](super::resolve).
#[expect(
    clippy::too_many_arguments,
    reason = "what `resolve` takes and the bounds"
)]
pub fn resolve_slits<'a>(
    doc: impl ExactSizeIterator<Item = (CurveId, Slit)>,
    table: &SeamTable,
    mirror: bool,
    piece: &impl Fn(u32) -> Option<ClosurePiece<'a>>,
    bounds: SlitBounds<'_>,
    work: &mut ClosureWork,
    path: &mut (Vec<Vec3A>, Vec<f64>),
    out: &mut ClosureSet,
) {
    out.clear();
    if doc.len() == 0 {
        return;
    }
    let _span = tracing::trace_span!("slits").entered();
    work.read_ends(table, piece);
    work.chains.clear();
    work.ranges.clear();
    for (curve, slit) in doc {
        let found = work.chain(curve, slit.from, table, piece);
        if let Some(why) = keeps_out(curve, found.is_some(), piece) {
            let group = u32::try_from(out.closures.len()).unwrap_or(u32::MAX);
            let refused = SeamClosure::refused(curve, slit.closure(), why, group);
            out.closures.push(refused);
            let end = work.chains.len();
            work.ranges.push(found.unwrap_or(end..end));
            continue;
        }
        let Some(range) = found else {
            continue;
        };
        let chain = &work.chains[range.clone()];
        let (first, last) = (chain[0], chain[chain.len() - 1]);
        if !last.at[1].is_finite() {
            // A piece still to be flattened: nothing to say yet.
            work.chains.truncate(range.start);
            continue;
        }
        let place = place_of(
            &table.seams[first.seam as usize].sides,
            mirror,
            chain,
            piece,
        );
        let fall = (first.spots[0] - last.spots[1]).normalize_or_zero().y;
        let on_border = work.border.binary_search(&first.ends[0]).is_ok();
        let most = work.most(range.clone(), place, table, piece, bounds, path);
        let open = slit.mm.min(most);
        let gathered = chain
            .iter()
            .any(|l| l.at[0] < open && table.seams[l.seam as usize].gather().is_some());
        // As with a zip, less than a step is no opening unless a file asks for less.
        let problem = if !on_border || fall > -UPRIGHT_FALL {
            Some(ClosureProblem::NotAtHem)
        } else if gathered {
            Some(ClosureProblem::Gathered)
        } else if open < slit.mm.min(CLOSURE_STEP_MM) - SAME_MM || open <= SAME_MM {
            Some(ClosureProblem::NoRoom)
        } else {
            None
        };
        let holds = problem.is_none();
        let open = if holds { open } else { 0.0 };
        out.closures.push(SeamClosure {
            curve,
            asked: slit.closure(),
            problem,
            note: (holds && slit.mm - open >= CLOSURE_SHORT_MM).then_some(ClosureNote::Short),
            place,
            seam_mm: most,
            span: [0.0, open],
            reaches: [holds, false],
            group: u32::try_from(out.closures.len()).unwrap_or(u32::MAX),
            total_mm: open,
            leads_on: false,
            fall,
        });
        work.ranges.push(range);
    }
    work.share_seams(&mut out.closures);
    out.chosen = out.closures.iter().any(|c| c.problem.is_none());
    for i in 0..out.closures.len() {
        if out.closures[i].problem == Some(ClosureProblem::Taken) {
            let c = &mut out.closures[i];
            (c.span, c.reaches, c.note, c.total_mm) = ([0.0; 2], [false; 2], None, 0.0);
        }
        write_edges(i, &work.chains[work.ranges[i].clone()], table, piece, out);
        work.find_touching(i, out);
    }
}

impl ClosureWork {
    /// The farthest a slit can go along the chain `range` of its line, mm; 0 if nowhere.
    fn most<'a>(
        &self,
        range: Range<usize>,
        place: ClosurePlace,
        table: &SeamTable,
        piece: &impl Fn(u32) -> Option<ClosurePiece<'a>>,
        bounds: SlitBounds<'_>,
        path: &mut (Vec<Vec3A>, Vec<f64>),
    ) -> f64 {
        let chain = &self.chains[range];
        // The end of the chain is as another seam: the two pieces hold together there.
        let mut before = chain[chain.len() - 1].at[1];
        for link in &chain[..chain.len() - 1] {
            if self.crossed(chain, link.ends[1]) {
                before = before.min(link.at[1]);
            }
        }
        for link in chain {
            before = before.min(lowest_zip(link, table, bounds.zips));
        }
        let hips = hips_on(chain, table, piece, bounds.hip_y, path);
        if bounds.found == Some(place) {
            before = before.min(hips);
        }
        (before - CLOSURE_CLEAR_MM).min(hips).max(0.0)
    }
}

/// Where a zip of `zips` starts on the seam of `link`, mm along its chain; infinite without.
fn lowest_zip(link: &Link, table: &SeamTable, zips: &ClosureSet) -> f64 {
    let seam = &table.seams[link.seam as usize];
    let side = &seam.sides[0];
    let of_side =
        |e: &&super::ClosureEdge| (e.seam, e.piece, e.edge) == (link.seam, side.piece, side.edge);
    let mut lowest = f64::INFINITY;
    for open in zips.edges.iter().filter(of_side).filter_map(|e| e.open_mm) {
        for mm in open {
            let share = mm / seam.len_mm[0].max(SAME_MM);
            let share = if link.with[0] { share } else { 1.0 - share };
            lowest = lowest.min(link.at[0] + share * (link.at[1] - link.at[0]));
        }
    }
    lowest
}

/// Where `chain` first reaches the height of the hips, mm along it; infinite if it does not, or
/// starts above them. A hem lengthened past its line is off the body: it hangs straight down, as
/// for the opening found by itself.
fn hips_on<'a>(
    chain: &[Link],
    table: &SeamTable,
    piece: &impl Fn(u32) -> Option<ClosurePiece<'a>>,
    hip_y: f64,
    (points, mm): &mut (Vec<Vec3A>, Vec<f64>),
) -> f64 {
    points.clear();
    mm.clear();
    ClosureWork::body_path(chain, 0.0, table, piece, points, mm);
    let Some(hem) = points.first().zip(mm.first()) else {
        return f64::INFINITY;
    };
    let mut before = (f64::from(hem.0.y) - hem.1, 0.0);
    if before.0 >= hip_y {
        return f64::INFINITY;
    }
    for (p, &at) in points.iter().zip(&*mm) {
        let height = f64::from(p.y);
        if height >= hip_y {
            let share = (hip_y - before.0) / (height - before.0).max(SAME_MM);
            return before.1 + share * (at - before.1);
        }
        before = (height, at);
    }
    f64::INFINITY
}

/// The slit `mm` long, or as long as there is room for, that a tap puts on line `curve`: from
/// the end of it that is on the free border below. `None` if the line is not sewn. The problem
/// is that of the end nearer to taking one; `banded` tells whether a slit resolved starts from a
/// border with a band.
#[expect(clippy::too_many_arguments, reason = "the inputs of `resolve_slits`")]
pub fn first_slit<'a>(
    curve: CurveId,
    mm: f64,
    table: &SeamTable,
    mirror: bool,
    piece: &impl Fn(u32) -> Option<ClosurePiece<'a>>,
    bounds: SlitBounds<'_>,
    banded: &impl Fn(&ClosureSet) -> bool,
    work: &mut ClosureWork,
    path: &mut (Vec<Vec3A>, Vec<f64>),
    set: &mut ClosureSet,
) -> Option<FirstZip> {
    let mut best: Option<(u8, FirstZip)> = None;
    for from in [ClosureFrom::Start, ClosureFrom::End] {
        let one = std::iter::once((curve, Slit { from, mm }));
        resolve_slits(one, table, mirror, piece, bounds, work, path, set);
        let mut own = set.closures.iter();
        let Some(c) = own.find(|c| c.problem != Some(ClosureProblem::Unsewn)) else {
            continue;
        };
        let band = c.problem.is_none() && banded(set);
        let problem = c.problem.or(band.then_some(ClosureProblem::Band));
        let rank = match problem {
            None => 2,
            Some(ClosureProblem::NotAtHem) => 0,
            Some(_) => 1,
        };
        if best.is_some_and(|(b, _)| b >= rank) {
            continue;
        }
        let steps = ((c.open_mm() + 0.01) / CLOSURE_STEP_MM).floor().max(1.0);
        let closure = Closure {
            mm: Some(steps * CLOSURE_STEP_MM),
            ..c.asked
        };
        let place = c.place;
        best = Some((
            rank,
            FirstZip {
                closure,
                problem,
                place,
                label_cm: if problem.is_none() { c.label_cm() } else { 0 },
                down: c.fall >= 0.0,
            },
        ));
    }
    best.map(|(_, first)| first)
}
