//! Where a zip can go (M8-T10): the way its slider runs along, on the body and on the table,
//! the first zip of a seam that has none, and the zips that let the wearer in.
//!
//! A [`Track`] is the chain of the line the zip starts on, then that of the line that goes on
//! from its end, and so on: a side drawn as one line down to the waist and as another below
//! it is one way. A line goes on into another when the chain of the second starts at the
//! point the first ends at and leaves it within 60° of the direction it arrived with: the
//! side of the skirt does, the waist does not. Nor does a line that climbs go on from one that
//! falls: past the crotch the centre back is no way for the zip of the centre front. A position on the track is a distance from its
//! start, mm along the seams as printed. No zip goes into a gathered seam: the track ends
//! before it, and [`Track::held`] says why.
//!
//! On the body the track is a polyline whose vertices carry their position. A hem dropped
//! below its line lengthens the seams past the body, where the polyline has nothing: it stops
//! at the line of the hem.

use glam::Vec3A;
use mou_pattern::hem::prolonged_mm;
use mou_pattern::seams::{SeamKind, SeamTable};

use super::{
    CLOSURE_CLEAR_MM, ClosurePiece, ClosureSet, ClosureWork, Link, SAME_MM, SeamClosure, resolve,
};
use crate::closures::{CLOSURE_STEP_MM, Closure, ClosureFrom, ClosureKind, Closures};
use crate::lines::CurveId;
use crate::scene::entry::{MAX_PARTS, RemedyPart};
use crate::update::{ClosurePlace, ClosureProblem};

/// Most lines of a track. A side has two or three.
const TRACK_LINES: usize = 8;
/// The cosine of the largest turn from a line into the one that goes on from it: 60°.
const STRAIGHT_COS: f32 = 0.5;
/// The direction of a line at an end is that of its last stretch of this length, mm.
const TANGENT_MM: f32 = 20.0;

/// A line of a [`Track`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TrackLine {
    pub curve: CurveId,
    /// The end of the line that is towards the start of the track.
    pub from: ClosureFrom,
    /// Where its chain starts on the track, mm, and how long it is.
    pub start_mm: f64,
    pub len_mm: f64,
    /// How far along its chain a zip that stops in this line can reach: short of another seam
    /// at its end by [`CLOSURE_CLEAR_MM`].
    pub most_mm: f64,
}

/// An edge of a piece along a [`Track`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TrackEdge {
    /// Index into [`Track::lines`].
    pub line: u32,
    /// Index of the piece in the seam table, and of its edge.
    pub piece: u32,
    pub edge: u32,
    /// Where the first and the last point of the edge, in the order of the outline, are on
    /// the track, mm.
    pub chain_mm: [f64; 2],
}

/// The way a zip can go. See the [module docs](self).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Track {
    pub lines: Vec<TrackLine>,
    pub edges: Vec<TrackEdge>,
    /// The track on the body, and the position of each point on it, mm, never decreasing.
    pub points: Vec<Vec3A>,
    pub mm: Vec<f64>,
    /// How far a zip can go, mm.
    pub limit_mm: f64,
    /// Why it cannot go on from there, when the seam does.
    pub held: Option<ClosureProblem>,
}

impl Track {
    pub fn clear(&mut self) {
        self.lines.clear();
        self.edges.clear();
        self.points.clear();
        self.mm.clear();
        self.limit_mm = 0.0;
        self.held = None;
    }

    /// Length of the lines of the track, mm.
    fn len_mm(&self) -> f64 {
        self.lines.last().map_or(0.0, |l| l.start_mm + l.len_mm)
    }
}

/// The zip a tap puts on a seam that has none, or why it cannot.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FirstZip {
    pub closure: Closure,
    pub problem: Option<ClosureProblem>,
    pub place: ClosurePlace,
    /// Its length as it is written, cm; 0 with a problem.
    pub label_cm: u32,
    /// It goes down the body from where it starts.
    pub down: bool,
}

/// The zips that let the wearer in, all of them on their lines ([`remedy_zip`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RemedyZip {
    /// One zip, or two.
    pub parts: [[Option<RemedyPart>; MAX_PARTS]; 2],
    /// Of the zip on the line asked for, as what follows.
    pub place: ClosurePlace,
    /// The length of the whole zip as it is written, cm.
    pub label_cm: u32,
    /// It opens its last line to the end.
    pub whole: bool,
}

/// The point at `mm` of the polyline `points`, whose vertices are at `at` (never
/// decreasing); its nearest end if `mm` is outside. `None` without points.
pub fn point_at(points: &[Vec3A], at: &[f64], mm: f64) -> Option<Vec3A> {
    let after = at.partition_point(|&x| x < mm);
    let last = points.len().checked_sub(1)?;
    if after == 0 || after > last {
        return points.get(after.min(last)).copied();
    }
    let (a, b) = (at[after - 1], at[after]);
    let t = if b - a > SAME_MM {
        (mm - a) / (b - a)
    } else {
        0.0
    };
    #[expect(
        clippy::cast_possible_truncation,
        reason = "between 0 and 1, for a drawing"
    )]
    let t = t as f32;
    Some(points[after - 1].lerp(points[after], t))
}

/// Unit direction of `points` leaving their start, or arriving at their end if `end`.
fn direction(points: &[Vec3A], end: bool) -> Vec3A {
    let at = |i: usize| points[if end { points.len() - 1 - i } else { i }];
    let mut away = Vec3A::ZERO;
    for i in 1..points.len() {
        away = at(i) - at(0);
        if away.length() >= TANGENT_MM {
            break;
        }
    }
    if end { -away } else { away }.normalize_or_zero()
}

impl ClosureWork {
    /// Appends the chain `links` on the body to `points` and `mm`, positions from `start` on.
    pub(super) fn body_path<'a>(
        links: &[Link],
        start: f64,
        table: &SeamTable,
        piece: &impl Fn(u32) -> Option<ClosurePiece<'a>>,
        points: &mut Vec<Vec3A>,
        mm: &mut Vec<f64>,
    ) {
        for link in links {
            let seam = &table.seams[link.seam as usize];
            let side = &seam.sides[0];
            let Some(of) = piece(side.piece) else {
                continue;
            };
            let Some(arc) = of.mesh.rim_arcs.get(side.edge as usize) else {
                continue;
            };
            let count = of.mesh.rim.len().max(1);
            let vertices = || {
                (arc.rim.start..=arc.rim.end).filter_map(|k| {
                    let v = *of.mesh.rim.get(k as usize % count)?;
                    of.pos.get(v as usize).copied()
                })
            };
            let body: f64 = vertices()
                .zip(vertices().skip(1))
                .map(|(a, b)| a.distance(b))
                .sum();
            // What a dropped hem added to the edge is not on the body.
            let printed = seam.len_mm[0].max(SAME_MM);
            let [before, after] = prolonged_mm(of.outline, side.edge as usize);
            let on_body = (printed - before - after).max(0.0);
            let from = points.len();
            let (mut walked, mut last) = (0.0, None);
            for p in vertices() {
                walked += last.map_or(0.0, |q| p.distance(q));
                last = Some(p);
                let share = (before + on_body * walked / body.max(SAME_MM)) / printed;
                let share = if link.with[0] { share } else { 1.0 - share };
                points.push(p.as_vec3a());
                mm.push(start + link.at[0] + share * (link.at[1] - link.at[0]));
            }
            if !link.with[0] {
                points[from..].reverse();
                mm[from..].reverse();
            }
        }
    }

    /// The part of closure `i` of the last [`resolve`] on the body that is open, `span` mm of
    /// its chain, appended to `points`; `path` is a buffer.
    pub(in crate::scene) fn open_path<'a>(
        &self,
        i: usize,
        span: [f64; 2],
        table: &SeamTable,
        piece: &impl Fn(u32) -> Option<ClosurePiece<'a>>,
        path: &mut (Vec<Vec3A>, Vec<f64>),
        points: &mut Vec<Vec3A>,
    ) {
        let (all, mm) = path;
        all.clear();
        mm.clear();
        let Some(range) = self.ranges.get(i) else {
            return;
        };
        Self::body_path(&self.chains[range.clone()], 0.0, table, piece, all, mm);
        points.extend(point_at(all, mm, span[0]));
        let inside = |&(_, &x): &(&Vec3A, &f64)| span[0] < x && x < span[1];
        points.extend(all.iter().zip(&*mm).filter(inside).map(|(p, _)| *p));
        points.extend(point_at(all, mm, span[1]));
    }

    /// The way of a zip that starts at end `from` of line `curve`, into `out`; `false`, and
    /// nothing in it, if the line is not sewn or a piece is still to be flattened.
    pub fn track<'a>(
        &mut self,
        curve: CurveId,
        from: ClosureFrom,
        table: &SeamTable,
        piece: &impl Fn(u32) -> Option<ClosurePiece<'a>>,
        out: &mut Track,
    ) -> bool {
        out.clear();
        self.read_ends(table, piece);
        self.chains.clear();
        self.ranges.clear();
        let mut next = Some((curve, from));
        while let Some((curve, from)) = next {
            let Some(range) = self.chain(curve, from, table, piece) else {
                break;
            };
            let chain = &self.chains[range.clone()];
            let len_mm = chain[chain.len() - 1].at[1];
            if !len_mm.is_finite() {
                out.clear();
                return false;
            }
            let start_mm = out.len_mm();
            let gathered = |l: &&Link| table.seams[l.seam as usize].gather().is_some();
            let gather = chain.iter().find(gathered).map(|l| l.at[0]);
            if let Some(at) = gather {
                out.held = Some(ClosureProblem::Gathered);
                if at <= 0.0 && !out.lines.is_empty() {
                    break;
                }
            }
            let ends = [chain[0].ends[0], chain[chain.len() - 1].ends[1]];
            let crossed = self.crossed(chain, ends[1]);
            let most_mm = if crossed {
                (len_mm - CLOSURE_CLEAR_MM).max(0.0)
            } else {
                len_mm
            };
            let line = u32::try_from(out.lines.len()).unwrap_or(u32::MAX);
            out.lines.push(TrackLine {
                curve,
                from,
                start_mm,
                len_mm,
                most_mm,
            });
            out.limit_mm = start_mm + gather.unwrap_or(len_mm);
            for link in chain {
                let sides = table.seams[link.seam as usize].sides.iter();
                for (k, side) in sides.enumerate().filter(|(_, s)| !s.twin) {
                    let [a, b] = link.at.map(|x| start_mm + x);
                    out.edges.push(TrackEdge {
                        line,
                        piece: side.piece,
                        edge: side.edge,
                        chain_mm: if link.with[k] { [a, b] } else { [b, a] },
                    });
                }
            }
            let (points, mm) = (&mut out.points, &mut out.mm);
            Self::body_path(chain, start_mm, table, piece, points, mm);
            let on = gather.is_none() && ends[0] != ends[1] && out.lines.len() < TRACK_LINES;
            next = if on {
                self.line_after(ends[1], table, piece, out)
            } else {
                None
            };
        }
        !out.lines.is_empty()
    }

    /// The line that goes on straight from `point`, the end of the track so far, and the end
    /// of it that is there.
    fn line_after<'a>(
        &mut self,
        point: u32,
        table: &SeamTable,
        piece: &impl Fn(u32) -> Option<ClosurePiece<'a>>,
        out: &mut Track,
    ) -> Option<(CurveId, ClosureFrom)> {
        let arriving = direction(&out.points, true);
        let from = out.lines.last()?.start_mm;
        let from = point_at(&out.points, &out.mm, from)?;
        let falls = out.points.last()?.y - from.y;
        let mut best = None;
        let mut straightest = STRAIGHT_COS;
        for i in 0..self.ends.len() {
            let [p, seam] = self.ends[i];
            let seam = &table.seams[seam as usize];
            let curve = CurveId(seam.curve);
            if p != point
                || seam.kind != SeamKind::Join
                || out.lines.iter().any(|l| l.curve == curve)
            {
                continue;
            }
            for from in [ClosureFrom::Start, ClosureFrom::End] {
                let Some(range) = self.chain(curve, from, table, piece) else {
                    continue;
                };
                let chain = &self.chains[range.clone()];
                if chain[0].ends[0] == point && chain[chain.len() - 1].ends[1] != point {
                    let kept = out.points.len();
                    let (points, mm) = (&mut out.points, &mut out.mm);
                    Self::body_path(chain, 0.0, table, piece, points, mm);
                    let cos = direction(&out.points[kept..], false).dot(arriving);
                    let fall = out.points.last().map_or(0.0, |p| p.y) - out.points[kept].y;
                    out.points.truncate(kept);
                    out.mm.truncate(kept);
                    let turns_back = falls * fall < 0.0 && falls.abs().min(fall.abs()) > TANGENT_MM;
                    if cos > straightest && !turns_back {
                        straightest = cos;
                        best = Some((curve, from));
                    }
                }
                self.chains.truncate(range.start);
            }
        }
        best
    }
}

/// The zip that a tap puts on line `curve` of a garment with the closures `doc`: `mm` long, or
/// as long as the seam takes, from the end that opens a free border, the upper one if both
/// or neither do; the whole line if it is no longer than that. Not from the lower end if that is on
/// a hem (`on_hem`), where the body does not go in: then from the upper one, sewn as it is. `None`
/// if the line is not sewn. `trial` and `set` are buffers.
#[expect(clippy::too_many_arguments, reason = "the inputs of `resolve`")]
pub fn first_zip<'a>(
    curve: CurveId,
    (mm, on_hem): (f64, bool),
    doc: &Closures,
    table: &SeamTable,
    mirror: bool,
    piece: &impl Fn(u32) -> Option<ClosurePiece<'a>>,
    work: &mut ClosureWork,
    (trial, set): (&mut Closures, &mut ClosureSet),
) -> Option<FirstZip> {
    let mut best: Option<([bool; 4], FirstZip)> = None;
    for from in [ClosureFrom::Start, ClosureFrom::End] {
        let mut closure = Closure {
            from,
            mm: Some(mm),
            kind: ClosureKind::Zip,
        };
        trial.copy_from(doc);
        trial.set(curve, Some(closure));
        resolve(trial, table, mirror, piece, work, set);
        let own = |c: &&SeamClosure| c.curve == curve && c.problem != Some(ClosureProblem::Unsewn);
        let Some(mut c) = set.closures.iter().find(own).copied() else {
            continue;
        };
        // Whole centimetres that fit; a seam opened to its end stays open to its end at
        // every size.
        let steps = ((c.open_mm() + 0.01) / CLOSURE_STEP_MM).floor().max(1.0);
        closure.mm = (!c.reaches[1]).then_some(steps * CLOSURE_STEP_MM);
        // So long it may end too near to the end of a short seam.
        if c.problem.is_none() && closure.mm.is_some_and(|short| short < mm) {
            trial.set(curve, Some(closure));
            resolve(trial, table, mirror, piece, work, set);
            let refused = set.closures.iter().find(own).and_then(|c| c.problem);
            c.problem = refused;
        }
        let holds = c.problem.is_none();
        let up_from_hem = on_hem && c.reaches[0] && c.fall < 0.0;
        let rank = [holds, !up_from_hem, c.reaches[0], c.fall >= 0.0];
        if best.is_some_and(|(b, _)| b >= rank) {
            continue;
        }
        best = Some((
            rank,
            FirstZip {
                closure,
                problem: c.problem,
                place: c.place,
                label_cm: if holds { c.label_cm() } else { 0 },
                down: c.fall >= 0.0,
            },
        ));
    }
    best.map(|(_, first)| first)
}

/// The openings `parts`, one or two, the check "can it be put on?" proposes
/// ([`Remedy`](crate::scene::entry::Remedy)), as zips of a garment with the closures `doc`.
/// `None` if a line of them takes no zip, or none is on `curve`. `trial` and `set` are buffers.
#[expect(clippy::too_many_arguments, reason = "the inputs of `resolve`")]
pub fn remedy_zip<'a>(
    curve: CurveId,
    parts: [[Option<RemedyPart>; MAX_PARTS]; 2],
    doc: &Closures,
    table: &SeamTable,
    mirror: bool,
    piece: &impl Fn(u32) -> Option<ClosurePiece<'a>>,
    work: &mut ClosureWork,
    (trial, set): (&mut Closures, &mut ClosureSet),
) -> Option<RemedyZip> {
    let mut zips = parts.iter();
    let own = zips.find(|zip| zip.iter().flatten().any(|p| p.curve == curve))?;
    trial.copy_from(doc);
    for part in parts.iter().flatten().flatten() {
        let closure = Closure {
            from: part.from,
            mm: part.mm,
            kind: ClosureKind::Zip,
        };
        trial.set(part.curve, Some(closure));
    }
    resolve(trial, table, mirror, piece, work, set);
    let holds = |part: &RemedyPart| {
        let mut all = set.closures.iter();
        all.any(|c| c.curve == part.curve && c.problem.is_none())
    };
    if !parts.iter().flatten().flatten().all(holds) {
        return None;
    }
    let first = own.iter().flatten().next()?;
    let zip = set.closures.iter().find(|c| c.curve == first.curve)?;
    Some(RemedyZip {
        parts,
        place: zip.place,
        label_cm: zip.label_cm(),
        whole: own.iter().flatten().last()?.mm.is_none(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_position_is_between_its_vertices_or_at_the_nearest_end() {
        let points = [Vec3A::ZERO, Vec3A::X, Vec3A::X, Vec3A::new(3.0, 0.0, 0.0)];
        let at = [0.0, 10.0, 10.0, 30.0];
        for (mm, x) in [
            (-5.0, 0.0),
            (5.0, 0.5),
            (10.0, 1.0),
            (20.0, 2.0),
            (99.0, 3.0),
        ] {
            let p = point_at(&points, &at, mm).expect("points");
            assert!((p.x - x).abs() < 1e-6, "{mm}: {p}");
        }
        assert_eq!(point_at(&[], &[], 1.0), None);
    }

    #[test]
    fn the_direction_is_that_of_the_last_stretch() {
        let points = [
            Vec3A::ZERO,
            Vec3A::new(0.0, -100.0, 0.0),
            Vec3A::new(0.5, -101.0, 0.0),
            Vec3A::new(0.5, -125.0, 0.0),
        ];
        assert!(direction(&points, false).dot(Vec3A::NEG_Y) > 0.999);
        assert!(direction(&points, true).dot(Vec3A::NEG_Y) > 0.999);
        assert_eq!(direction(&points[..1], true), Vec3A::ZERO);
    }
}
