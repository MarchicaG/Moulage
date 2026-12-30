//! The pockets of the document in the side seams (M8, `docs/plans/M8-tasche.md`): which seam
//! takes one, on which sides, and the stretch the bag is sewn to.
//!
//! A pocket is read along the chain of its line, as a zip is, from the upper end. A side can be
//! drawn as more than one line, as that of the trousers: down to the hips, and from there to the
//! hem. The lines that go on into each other between the same two pieces are one chain
//! ([`ClosureWork::whole_side`]), and the pocket is the same whichever it is on;
//! [`SeamPocket::line`] is the one a tap puts it on. The rules:
//!
//! - Only a **side seam** takes one: a chain between two different pieces that runs down the
//!   body ([`SIDE_FALL`]) past the height of the hips, and there is within [`SIDE_MOST_DEG`] of
//!   the side of the body. A princess line, an inner leg, a centre, the side of a bodice are
//!   none, and are left out without a word.
//! - The stretch sewn to the bag starts [`POCKET_TOP_MM`] below the waist of the body, or below
//!   the top of the seam if that is lower, and always [`FACING_CLEAR_MM`] past the facing. It
//!   is the opening for the hand and [`POCKET_PAST_MM`] at each end.
//! - From its start to the finished hem there is room for the bag and [`HEM_CLEAR_MM`]
//!   ([`PocketProblem::Short`]).
//! - It is in one seam, or in two that go on into each other on the paper of both pieces, their
//!   edges side by side in the outline and with no corner ([`goes_on`]): the side of the trousers
//!   changes line at the hips, 220 mm down, and the stretch runs from 70 to 260 mm. Where a dart
//!   or a corner is in the middle of it, it moves up to end there, if that leaves
//!   [`LEAST_TOP_MM`] below the waist and the room of the facing. If not,
//!   [`PocketProblem::Facing`] where only the facing is in the way, [`PocketProblem::Shape`]
//!   otherwise.
//! - Never on a side with a zip or a slit anywhere along the chain: the pocket is then on the
//!   other side alone ([`PocketSides::Right`]), and nowhere if the garment has the seam once.
//!
//! Nothing is allocated once the buffers have grown.

use std::ops::Range;

use glam::{DVec2, DVec3, Vec3A};
use mou_io::pdf::Opening;
use mou_pattern::outline::PatternPiece;
use mou_pattern::pocket::{POCKET_DEPTH_MM, POCKET_PAST_MM, POCKET_TOP_MM};
use mou_pattern::seams::{SeamKind, SeamTable};
use mou_pattern::turn::Turns;

use super::{
    ClosureEdge, ClosureMark, ClosurePiece, ClosureSet, ClosureWork, Link, SAME_MM, along_edge,
    drawn_on, place_of,
};
use crate::closures::{ClosureFrom, Closures, Pocket};
use crate::lines::CurveId;
use crate::update::{ClosureEnd, ClosurePlace, PocketProblem, PocketSides};

/// The least there is between the waist of the body and the sewn stretch, mm, where it has to
/// move up to be in one seam.
const LEAST_TOP_MM: f64 = 20.0;

/// What is left between the bag and the finished hem, mm.
const HEM_CLEAR_MM: f64 = 30.0;

/// What is left between a facing at the waist and the bag, mm.
const FACING_CLEAR_MM: f64 = 10.0;

/// The least fall of a side seam, from its top to the hem: 1 plumb, 0 level.
const SIDE_FALL: f64 = 0.8;

/// The cosine of the largest turn from a line of a side into the one that goes on from it: 60°.
const STRAIGHT_COS: f64 = 0.5;

/// The cosine of the turn on the paper, 25°, up to which an edge goes on from the one before.
/// The side of the trousers turns by 11° at the hips at most, at the nine sizes.
const STRAIGHT_ON: f64 = 0.906;

/// A side of this many seams is not looked at further.
const SIDE_LINKS: usize = 16;

/// How far from the side of the body a side seam can be at the hips, degrees about the upright
/// axis in the middle of it: 0 is the side, 90 the centre front or back.
const SIDE_MOST_DEG: f64 = 35.0;

/// A pocket of the document on the seams.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SeamPocket {
    pub curve: CurveId,
    /// The line of the side the stretch is on, which a tap on any line of it puts the pocket on:
    /// `curve` where the side is one line, or with a problem.
    pub line: CurveId,
    /// What the document asks.
    pub asked: Pocket,
    /// Why there is none; then the fields below say nothing.
    pub problem: Option<PocketProblem>,
    /// The seam it is in: index in the seam table.
    pub seam: u32,
    /// The seam right below that the stretch goes on into, if it does not end in that one.
    pub below: Option<u32>,
    pub sides: PocketSides,
    /// The stretch sewn to the bag, mm from the upper end of the side.
    pub span: [f64; 2],
    /// The opening for the hand, inside `span`.
    pub open: [f64; 2],
    /// The length of the side, mm.
    pub seam_mm: f64,
}

impl SeamPocket {
    /// One in no side, `seam_mm` long 0, and why.
    fn refused(curve: CurveId, asked: Pocket, problem: PocketProblem) -> Self {
        Self {
            curve,
            line: curve,
            asked,
            problem: Some(problem),
            seam: 0,
            below: None,
            sides: PocketSides::One,
            span: [0.0; 2],
            open: [0.0; 2],
            seam_mm: 0.0,
        }
    }
}

/// The pockets of a document on its garment.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PocketSet {
    pub pockets: Vec<SeamPocket>,
    /// The edges of the pieces they are in, pocket after pocket: `closure` is an index in
    /// `pockets`, `open_mm` the stretch sewn to the bag. A stretch in two seams has two edges on
    /// each piece, the upper ones first.
    pub edges: Vec<ClosureEdge>,
    /// The ends of the openings for the hand.
    pub marks: Vec<ClosureMark>,
}

impl PocketSet {
    /// The same on the pieces turned: see `scene::nest`.
    pub(in crate::scene) fn turn(&mut self, turns: &Turns) {
        super::turn_edges(&mut self.edges, &mut self.marks, turns);
    }

    /// Empties it, keeping the buffers.
    pub fn clear(&mut self) {
        self.pockets.clear();
        self.edges.clear();
        self.marks.clear();
    }
}

/// The heights on the body a pocket goes by, mm; NaN without the line.
#[derive(Clone, Copy, Debug)]
pub struct PocketBody {
    pub waist_y: f64,
    pub hips_y: f64,
}

/// The pockets of `doc` on the pieces of `table`, into `out`; a line that is no side seam is
/// left out. `piece` as in [`resolve`](super::resolve); `taken`: the zips and the slits,
/// resolved; `found`: the opening left by itself (D116); `facing_mm`: how deep a facing is at the
/// waist, 0 without one. See the [module docs](self).
#[expect(clippy::too_many_arguments, reason = "each a fact of the garment")]
pub fn resolve_pockets<'a>(
    doc: &Closures,
    table: &SeamTable,
    mirror: bool,
    piece: &impl Fn(u32) -> Option<ClosurePiece<'a>>,
    body: &PocketBody,
    taken: [&ClosureSet; 2],
    found: &[Opening],
    facing_mm: f64,
    ws: &mut ClosureWork,
    out: &mut PocketSet,
) {
    out.clear();
    if doc.pockets().len() == 0 {
        return;
    }
    let _span = tracing::trace_span!("pockets").entered();
    ws.read_ends(table, piece);
    let mut path = std::mem::take(&mut ws.path);
    for (curve, asked) in doc.pockets() {
        ws.chains.clear();
        let Some(own) = ws.whole_side(curve, asked.from, table, piece) else {
            if drawn_on(curve, piece) {
                out.pockets
                    .push(SeamPocket::refused(curve, asked, PocketProblem::Unsewn));
            }
            continue;
        };
        let chain = &ws.chains[..];
        let Some(side) = side_of(chain, table, piece, body, &mut path) else {
            out.pockets
                .push(SeamPocket::refused(curve, asked, PocketProblem::Shape));
            continue;
        };
        let place = place_of(
            &table.seams[chain[0].seam as usize].sides,
            mirror,
            chain,
            piece,
        );
        let sides = free_sides(chain, place, taken, found);
        let long = asked.mm + 2.0 * POCKET_PAST_MM;
        let start =
            |least: f64, facing_mm: f64| side.waist_mm + least.max(facing_mm + FACING_CLEAR_MM);
        // The one seam the stretch is in, whole; or the two; or the one it starts in, if it can
        // move up.
        let holds = |x: f64, l: &Link| l.at[0] <= x + SAME_MM && x + long <= l.at[1] + SAME_MM;
        let fits = |facing_mm: f64| {
            let from = start(POCKET_TOP_MM, facing_mm);
            if let Some(i) = chain.iter().position(|l| holds(from, l)) {
                return Some((i..i + 1, from));
            }
            let i = chain.iter().position(|l| from + SAME_MM < l.at[1])?;
            if let Some(next) = chain.get(i + 1)
                && from + long <= next.at[1] + SAME_MM
                && one_line(&chain[i], next, table, piece)
            {
                return Some((i..i + 2, from));
            }
            let up = chain[i].at[1] - long;
            (up >= start(LEAST_TOP_MM, facing_mm) && holds(up, &chain[i])).then_some((i..i + 1, up))
        };
        let found = fits(facing_mm);
        let from = (found.as_ref()).map_or(start(POCKET_TOP_MM, facing_mm), |(_, x)| *x);
        let links = found.map(|(links, _)| links);
        let span = [from, from + long];
        let open = [span[0] + POCKET_PAST_MM, span[1] - POCKET_PAST_MM];
        let gathered = chain.iter().any(|l| {
            l.at[0] < span[1]
                && span[0] < l.at[1]
                && table.seams[l.seam as usize].gather().is_some()
        });
        let shared = |l: &Link| out.edges.iter().any(|e| e.seam == l.seam);
        let problem = match (sides, &links) {
            (Err(problem), _) => Some(problem),
            _ if gathered => Some(PocketProblem::Gathered),
            _ if side.seam_mm - from < POCKET_DEPTH_MM + HEM_CLEAR_MM => Some(PocketProblem::Short),
            (_, None) if facing_mm > 0.0 && fits(0.0).is_some() => Some(PocketProblem::Facing),
            (_, None) => Some(PocketProblem::Shape),
            // Two lines along one seam: the pocket is that of the first.
            (_, Some(on)) if chain[on.clone()].iter().any(shared) => Some(PocketProblem::Shape),
            _ => None,
        };
        let index = u32::try_from(out.pockets.len()).unwrap_or(u32::MAX);
        let on = links.filter(|_| problem.is_none());
        let holds = on.as_ref().map(|on| on.start);
        out.pockets.push(SeamPocket {
            curve,
            line: holds.filter(|i| !own.contains(i)).map_or(curve, |i| {
                CurveId(table.seams[chain[i].seam as usize].curve)
            }),
            asked,
            problem,
            seam: chain[holds.unwrap_or(0)].seam,
            below: (on.clone())
                .filter(|on| on.len() > 1)
                .map(|on| chain[on.start + 1].seam),
            sides: sides.unwrap_or(PocketSides::One),
            span: if holds.is_some() { span } else { [0.0; 2] },
            open: if holds.is_some() { open } else { [0.0; 2] },
            seam_mm: side.seam_mm,
        });
        for link in &chain[on.unwrap_or(0..0)] {
            write_link(index, link, [span, open], table, piece, out);
        }
    }
    ws.path = path;
}

/// Whether edge `l` of `outline` starts where `k` ends and goes on from it with no corner
/// ([`STRAIGHT_ON`]).
pub(in crate::scene) fn goes_on(outline: &PatternPiece, k: u32, l: u32) -> bool {
    let count = outline.edges.len();
    let (k, l) = (k as usize, l as usize);
    let way = |ends: Option<&[DVec2; 2]>| ends.map(|p| (p[1] - p[0]).normalize_or_zero());
    let into = way(outline.edge_points(k).last_chunk());
    let out = way(outline.edge_points(l).first_chunk());
    k < count
        && (k + 1) % count == l
        && into
            .zip(out)
            .is_some_and(|(into, out)| into.dot(out) >= STRAIGHT_ON)
}

/// Whether the seam `upper` and the one below it in the chain are one line on both of their
/// pieces ([`goes_on`]), so that one bag is sewn along the two.
fn one_line<'a>(
    upper: &Link,
    lower: &Link,
    table: &SeamTable,
    piece: &impl Fn(u32) -> Option<ClosurePiece<'a>>,
) -> bool {
    let [above, below] = [upper, lower].map(|l| &table.seams[l.seam as usize].sides);
    above.iter().zip(upper.with).all(|(a, with)| {
        let Some(b) = below.iter().find(|b| b.piece == a.piece) else {
            return false;
        };
        let [k, l] = if with {
            [a.edge, b.edge]
        } else {
            [b.edge, a.edge]
        };
        piece(a.piece).is_some_and(|p| goes_on(p.outline, k, l))
    })
}

impl ClosureWork {
    /// The chain of `curve` from `from` with those of the lines that go on from it, up and down,
    /// between the same two pieces: all of `chains`. Returns which of the links are of `curve`;
    /// `None` if the line is not sewn.
    fn whole_side<'a>(
        &mut self,
        curve: CurveId,
        from: ClosureFrom,
        table: &SeamTable,
        piece: &impl Fn(u32) -> Option<ClosurePiece<'a>>,
    ) -> Option<Range<usize>> {
        self.chains.clear();
        let mut own = self.chain(curve, from, table, piece)?;
        while self.chains.len() < SIDE_LINKS && self.go_on(true, table, piece) {}
        while self.chains.len() < SIDE_LINKS {
            let before = self.chains.len();
            if !self.go_on(false, table, piece) {
                break;
            }
            let more = self.chains.len() - before;
            own = own.start + more..own.end + more;
        }
        let mut walked = 0.0;
        for link in &mut self.chains {
            let len = link.at[1] - link.at[0];
            link.at = [walked, walked + len];
            walked += len;
        }
        Some(own)
    }

    /// Adds to `chains` the chain of the line that goes on from its lower end (`down`), or that
    /// comes to its upper one. `false` if there is none.
    fn go_on<'a>(
        &mut self,
        down: bool,
        table: &SeamTable,
        piece: &impl Fn(u32) -> Option<ClosurePiece<'a>>,
    ) -> bool {
        let pieces = |l: &Link| {
            let sides = &table.seams[l.seam as usize].sides;
            let [a, b] = [sides[0].piece, sides[1].piece];
            [a.min(b), a.max(b)]
        };
        let way = |l: &Link| (l.spots[1] - l.spots[0]).normalize_or_zero();
        let count = self.chains.len();
        let end = self.chains[if down { count - 1 } else { 0 }];
        let point = end.ends[usize::from(down)];
        for i in 0..self.ends.len() {
            let [p, seam] = self.ends[i];
            let of = &table.seams[seam as usize];
            if p != point || of.kind != SeamKind::Join || self.chains.iter().any(|l| l.seam == seam)
            {
                continue;
            }
            for from in [ClosureFrom::Start, ClosureFrom::End] {
                let Some(more) = self.chain(CurveId(of.curve), from, table, piece) else {
                    continue;
                };
                let near = if down { more.start } else { more.end - 1 };
                let next = self.chains[near];
                if next.ends[usize::from(!down)] == point
                    && pieces(&next) == pieces(&end)
                    && way(&next).dot(way(&end)) > STRAIGHT_COS
                {
                    if !down {
                        self.chains.rotate_right(more.len());
                    }
                    return true;
                }
                self.chains.truncate(count);
            }
        }
        false
    }
}

/// What a side seam says of itself.
struct Side {
    /// Where it leaves the waist of the body, mm along the chain; 0 if it starts below it.
    waist_mm: f64,
    /// The length of the chain, mm.
    seam_mm: f64,
}

/// `chain`, walked from its upper end, as a side seam: between two pieces all along, down the
/// body, and at the side of it where it passes the hips. `None` for any other line, and while a
/// piece is still to be flattened.
fn side_of<'a>(
    chain: &[Link],
    table: &SeamTable,
    piece: &impl Fn(u32) -> Option<ClosurePiece<'a>>,
    body: &PocketBody,
    path: &mut (Vec<Vec3A>, Vec<f64>),
) -> Option<Side> {
    let seam_mm = chain.last()?.at[1];
    let two = |l: &Link| {
        let sides = &table.seams[l.seam as usize].sides;
        sides[0].piece != sides[1].piece
    };
    if !seam_mm.is_finite() || !chain.iter().all(two) {
        return None;
    }
    let (points, mm) = path;
    points.clear();
    mm.clear();
    ClosureWork::body_path(chain, 0.0, table, piece, points, mm);
    // A hem dropped past its line hangs straight down from it: the side of a skirt can be a hand
    // long on the body and all the rest below.
    let (top, end) = (points.first()?.as_dvec3(), points.last()?.as_dvec3());
    let hung = seam_mm - *mm.last()?;
    let fall = (top - end + DVec3::Y * hung).normalize_or_zero().y;
    if fall < SIDE_FALL {
        return None;
    }
    // An inner leg starts below the hips: it does not pass them.
    if f64::from(points.first()?.y) <= body.hips_y {
        return None;
    }
    let (hips, _) = passes(points, mm, seam_mm, body.hips_y)?;
    let off = f64::from(hips.z).abs().atan2(f64::from(hips.x).abs());
    if off > SIDE_MOST_DEG.to_radians() {
        return None;
    }
    let (_, waist_mm) = passes(points, mm, seam_mm, body.waist_y)?;
    Some(Side { waist_mm, seam_mm })
}

/// Where the path `points`, walked down, first is at the height `y` or below it, and how far
/// along it that is, mm: its start if that is below already. A hem dropped past its line hangs
/// straight down from the end. `None` if it stays above.
fn passes(points: &[Vec3A], mm: &[f64], seam_mm: f64, y: f64) -> Option<(Vec3A, f64)> {
    let mut before: Option<(Vec3A, f64)> = None;
    for (&p, &at) in points.iter().zip(mm) {
        if f64::from(p.y) <= y {
            let Some((q, from)) = before else {
                return Some((p, at));
            };
            let high = f64::from(q.y);
            let share = (high - y) / (high - f64::from(p.y)).max(SAME_MM);
            #[expect(clippy::cast_possible_truncation, reason = "a share of a step")]
            let point = q.lerp(p, share as f32);
            return Some((point, from + share * (at - from)));
        }
        before = Some((p, at));
    }
    let (p, at) = before?;
    let on = at + f64::from(p.y) - y;
    (on <= seam_mm).then_some((p, on))
}

/// The sides of the garment without a zip or a slit on `chain`, or why there is none. Of a seam
/// there twice, a zip is on one side only: the left, but for a garment drawn on the right half
/// without the mirror, which gets no pocket, for there is no way to say "on the left only".
fn free_sides(
    chain: &[Link],
    place: ClosurePlace,
    [zips, slits]: [&ClosureSet; 2],
    found: &[Opening],
) -> Result<PocketSides, PocketProblem> {
    let here = |seam: u32| chain.iter().any(|l| l.seam == seam);
    let on = |set: &ClosureSet| set.edges.iter().any(|e| here(e.seam));
    let problem = if on(zips) || found.iter().any(|o| here(o.run)) {
        PocketProblem::Zip
    } else if on(slits) {
        PocketProblem::Slit
    } else {
        return Ok(match place {
            ClosurePlace::Left | ClosurePlace::Right => PocketSides::Both,
            _ => PocketSides::One,
        });
    };
    if place == ClosurePlace::Left {
        Ok(PocketSides::Right)
    } else {
        Err(problem)
    }
}

/// The two edges of `link` with the part of the stretch of pocket `closure` on it, and the ends
/// of its opening that are there; `span` and `open` are mm along the chain.
fn write_link<'a>(
    closure: u32,
    link: &Link,
    [span, open]: [[f64; 2]; 2],
    table: &SeamTable,
    piece: &impl Fn(u32) -> Option<ClosurePiece<'a>>,
    out: &mut PocketSet,
) {
    let seam = &table.seams[link.seam as usize];
    let [start, end] = link.at;
    for (k, side) in seam.sides.iter().enumerate() {
        let on_edge = |x: f64| {
            let share = ((x - start) / (end - start).max(SAME_MM)).clamp(0.0, 1.0);
            let share = if link.with[k] { share } else { 1.0 - share };
            share * seam.len_mm[k]
        };
        let [a, b] = span.map(on_edge);
        out.edges.push(ClosureEdge {
            closure,
            seam: link.seam,
            piece: side.piece,
            edge: side.edge,
            margin_mm: 0.0,
            chain_mm: if link.with[k] {
                [start, end]
            } else {
                [end, start]
            },
            open_mm: Some([a.min(b), a.max(b)]),
        });
        // An end where two seams meet is on one of them: the lower for the upper end.
        let here = [
            start <= open[0] + SAME_MM && open[0] + SAME_MM < end,
            start + SAME_MM < open[1] && open[1] <= end + SAME_MM,
        ];
        let ends = [(ClosureEnd::From, open[0]), (ClosureEnd::To, open[1])];
        for ((end, x), _) in ends.into_iter().zip(here).filter(|(_, here)| *here) {
            let at = piece(side.piece).and_then(|p| along_edge(p.outline, side.edge, on_edge(x)));
            let Some((at, along)) = at else { continue };
            out.marks.push(ClosureMark {
                closure,
                piece: side.piece,
                edge: side.edge,
                end,
                stop: true,
                slider: false,
                at,
                along,
            });
        }
    }
}
