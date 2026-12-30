//! From a sketch to the edits of the engine (M6-T04, M6-D2): [`Engine::plan_sketch`].
//!
//! A [`Sketch`] names points on the body, lines through them, darts, pieces, hems and centres
//! (M6-D1). The plan turns it, on the body as it is, into the edits a user's gestures make
//! (`SetSymmetry`, `AddNode`, `AddCurve`, `AddPiece`, `SetPieceCopies`, `SetCurveDrop`,
//! `SetHemFan`, `SetEdgeCentre`, `SetEase`), with the ids of a new document: applied in
//! order on a document without lines, they give a garment that does not differ from one
//! traced by hand. Nothing is applied here; the checks of §5 of `docs/plans/M6.md` that need
//! the body and are cheap before the cut are made on the way, and the first problem found is
//! the answer.
//!
//! **Points** (class 3), in order, each from the points before it:
//! - `landmark`: the landmark of the body;
//! - `onLine`: [`Placer::on_ref_line`](mou_mesh::body::Placer::on_ref_line); both landmarks
//!   must be within [`ON_LINE_MM`] of the line (`offBody`);
//! - `cross`: [`Placer::crossing`](mou_mesh::body::Placer::crossing) on the whole body
//!   ([`Half::Any`]), a point of `a` within [`CROSS_MM`] of `b` (`offBody`). Two of the 13
//!   reference lines that meet do so once, within 1.2 mm at the nine sizes (review M6-a-1
//!   M3), so the crossing has no side to name and `a` and `b` go in either order: a
//!   half of the body, split on the depth of `a`, would put the crossing of an open line
//!   (a centre, a shoulder) on the wrong half by size and order;
//! - `toward`: [`TautPlacer::point_along`] on the taut line between two points before it
//!   (`unreachable` past its end).
//!
//! With `symmetric` the plan is for the mirror on: a point within [`CENTRE_SNAP_MM`] of the
//! middle line is put on it to the bit ([`MirrorScene::centre_point`], so the zones close
//! there), any other point on the right half is `rightSide`. Two points within [`MERGE_MM`]
//! of each other are one node (M6-D3: lines that touch share the node).
//!
//! **Lines** (class 4): a `soft` line is a smooth curve through its points, a `taut` one a
//! taut line; both are evaluated once here, so a line that cannot be drawn or that crosses
//! itself is `lineInvalid`. A `trace` follows its reference line from `from` to `to` (on a
//! ring the shorter way, the way the ring runs on a tie (ways within [`mou_mesh::body::RING_TIE_SHARE`] of
//! the ring), as `onLine` (review M6-a-2 m12);
//! with `symmetric`, the arc on the left half) or the whole of it
//! (with `symmetric`, its stretch on the left half, as "Ricalca"), through a node about every
//! [`TRACE_STEP_MM`] at points of the reference, and through **every point of the sketch that
//! a line or a dart uses and that lies within [`ON_LINE_MM`] of the reference between its
//! ends** (M6-T01, M6-T02): so a dart can start on a traced waist, a side seam end on it. A
//! line that runs along another one, or along the middle line with `symmetric`, is
//! `overlaps` (the rule of "Ricalca": [`OVERLAP_RUN_MM`](crate::tool::edit_ops::OVERLAP_RUN_MM)
//! within [`OVERLAP_MM`](crate::tool::edit_ops::OVERLAP_MM)), and so are two lines with a
//! segment between the same two nodes. A dart is a taut line from a point of a line towards
//! its target, stopping `stopMm` before it; one that starts where no line passes is
//! `lineInvalid` (`dartFree`).
//!
//! **Pieces** (class 5, what is cheap before the cut): a piece whose `inside` point is on a
//! line is `pieceOpen`, two pieces at the same point are `twin`. Whether every zone is closed,
//! a disc and wearable needs the cut: that is the verification (M6-T05).
//!
//! **Hems and centres.** A hem `to` a level goes down to it from the mean height of its line
//! ([`level_height`]); above the line, or more than [`MAX_HEM_MM`] below it, is `hemRefused`.
//! A wheel is the turn of the whole garment along the hem (D59-bis); `SetHemFan` takes the fan
//! of each piece, so the plan divides it by the pieces of fabric along the hem, counted from
//! the lines that end on it ([`fabric_of`]). A centre without `symmetric` is `edgeOff`.
//!
//! **Slices.** The plan is made in slices ([`SketchPlanJob`], review M6-a-1 M5, M6-a-2 m13):
//! the points in the first; the lines, the darts, the overlaps and the checks of the pieces
//! in the next, the lines and the overlaps a bounded amount of work each; then the pieces of
//! fabric along the hems with a wheel, a bounded number of taut lines each (one per stretch
//! of a hem and per piece, each looked against the lines whose box meets its own: the bulk
//! of the plan of a large sketch); the edits in the last. `scene/sketch_plan_worst` measures
//! the longest slice on the sketches with the most work for one (`banded_skirt` of
//! `examples/make_sketches.rs`: 40 points, 18 lines, 16 columns, 7 pieces, a wheel on the
//! waist and the ring; 24 soft lines on 38 points).
//!
//! Runs once per sketch, not per frame: it allocates.

use std::collections::HashMap;

use glam::Vec3A;
use mou_geodesic::{Along as TautAlong, CurveEvaluator, CurvePath, TautPlacer};
use mou_mesh::SurfacePoint;
use mou_mesh::body::{Half, Side, ring_goes_forward};

use super::Engine;
use crate::edit::Edit;
use crate::lines::{Anchor, CurveId, CurveKind, NodeId, check_curve_shape};
use crate::pieces::{Copies, EdgeKey, PieceId};
use crate::refs::{LandmarkKey, RefLineKey};
use crate::scene::{BodyScene, MirrorScene, anchor};
use crate::sketch::{
    Along, DartTarget, HemLevel, HemTo, LineFault, MAX_HEM_MM, PointAt, Sketch, SketchLine,
    SketchList, SketchPlace, SketchProblem, SketchSide, Wheel, check_sketch, place,
};
use crate::tool::edit_ops::{self, LineBox};

/// Spacing of the nodes of a traced line, mm: those of the reference garments
/// (`examples/make_golden.rs`), half those of "Ricalca", so that a seam traced on a reference
/// follows it at every size.
pub const TRACE_STEP_MM: f64 = 30.0;
/// A point is on a reference line within this distance of it, mm: a landmark of `onLine`, an
/// end of a trace, a point a trace passes through. `WaistSideL` is 2.5 mm from the nearest
/// point of the waist at size 38 (M6-T03).
pub const ON_LINE_MM: f32 = 5.0;
/// The crossing of two reference lines is a point of the first within this distance of the
/// second, mm; farther, the two lines do not meet. Every pair that meets does so within
/// 1.2 mm at the nine sizes (`tests/sketch_plan.rs`).
pub const CROSS_MM: f32 = 3.0;
/// With `symmetric`, a point within this distance of the middle line is put on it, mm.
pub const CENTRE_SNAP_MM: f32 = 5.0;
/// Two points within this distance of each other are one node, mm.
pub const MERGE_MM: f32 = 1.0;
/// A line crosses itself where two stretches of it farther apart along it than
/// [`SELF_GAP_MM`] come within this distance, mm.
const SELF_CROSS_MM: f32 = 0.5;
/// See [`SELF_CROSS_MM`], mm.
const SELF_GAP_MM: f64 = 30.0;
/// The `inside` point of a piece within this distance of a line is on it, mm.
const INSIDE_CLEAR_MM: f32 = 1.0;
/// A floor-length hem stops this far above the sole, mm.
const FLOOR_CLEAR_MM: f32 = 10.0;
/// Heights of the levels of a hem above the sole, as fractions of the stature (Drillis and
/// Contini, "Body segment parameters", 1966: knee 0.285, ankle 0.039; mid-calf halfway).
const KNEE_OF_STATURE: f32 = 0.285;
const ANKLE_OF_STATURE: f32 = 0.039;
const MID_CALF_OF_STATURE: f32 = f32::midpoint(KNEE_OF_STATURE, ANKLE_OF_STATURE);
/// Segments of a polyline per box in the test of [`crosses_itself`].
const CHUNK: usize = 16;

/// The edits of a sketch ([`Engine::plan_sketch`]), with the ids of a new document: nodes,
/// lines and pieces from 0.
#[derive(Clone, Debug, PartialEq)]
pub struct SketchPlan {
    /// In order: the mirror, the nodes of the points, each line with its own nodes, each
    /// dart with its tip, the pieces and their copies, the hems, the centres, the ease.
    pub edits: Vec<Edit>,
    /// The node of each point of the sketch, in its order; `None` for a point no line or dart
    /// passes through (a target, a point inside a piece, a point other points are placed
    /// from).
    pub points: Vec<Option<NodeId>>,
    /// The line of each line of the sketch, in its order.
    pub lines: Vec<CurveId>,
    /// The line of each dart, in its order.
    pub darts: Vec<CurveId>,
    /// The piece of each piece, in its order.
    pub pieces: Vec<PieceId>,
}

/// A plan of a sketch made in slices ([`Engine::plan_sketch_start`],
/// [`Engine::plan_sketch_step`]): the points in the first; then the lines, up to
/// [`LINE_SLICE_SEGMENTS`] segments a slice; the darts; the overlaps, up to
/// [`OVERLAP_SLICE_TESTS`] tests a slice; the checks of the pieces; the pieces of fabric
/// along the hems with a wheel, up to [`HEM_SLICE_TAUT`] taut lines a slice (one per stretch
/// of a hem and per piece); then the edits. Each slice at most some 2 ms at size 44 for the
/// largest sketches the limits allow (`scene/sketch_plan_worst`, review M6-a-2 m13). Of one
/// sketch on one body: the engine of the plan must not change body between the slices.
pub struct SketchPlanJob {
    work: Work,
    drawn: Vec<Drawn>,
    darts: Vec<Dart>,
    /// The box of each line of `drawn`, then of each dart of `darts`, once drawn.
    boxes: Vec<LineBox>,
    /// The pieces of fabric along each hem, 1 until counted.
    fabric: Vec<u32>,
    stage: Stage,
}

/// Where a [`SketchPlanJob`] is.
enum Stage {
    /// Drawing the lines: the next one.
    Lines(usize),
    /// The lines are drawn: the darts next.
    Darts,
    /// No line or dart runs along another: line or dart `j` (in the order of `boxes`)
    /// against the other `k` (the halves of the middle line first, then the lines and darts
    /// before `j`).
    Overlaps { j: usize, k: usize },
    /// The checks of the pieces before the cut.
    Pieces,
    /// The pieces of fabric along the hem `hem`: its stretches (empty until found), the next
    /// one and the pieces along those before it.
    Hems {
        hem: usize,
        runs: Vec<Vec<usize>>,
        run: usize,
        along: Vec<bool>,
    },
}

/// The segments (between two points of a soft or taut line) drawn in a slice of the plan at
/// most, after the one that passes it; a trace counts as [`TRACE_SEGMENTS`]. A segment of a
/// soft line is some 25 µs at size 44.
pub const LINE_SLICE_SEGMENTS: usize = 80;
/// What a trace counts for [`LINE_SLICE_SEGMENTS`].
const TRACE_SEGMENTS: usize = 8;
/// The tests of a point against a segment for the overlaps in a slice of the plan at most,
/// after the pair of lines that passes it (estimated by the lengths of the two polylines,
/// when their boxes meet).
pub const OVERLAP_SLICE_TESTS: usize = 400_000;
/// The taut lines from the inside of a piece to the middle of a stretch of a hem in a slice
/// of the plan at most, after the stretch that passes it: some 45 µs each at size 44.
pub const HEM_SLICE_TAUT: usize = 48;

impl Engine {
    /// The edits that draw `sketch` on the body as it is now (see the [module docs](self)):
    /// for a new document, applied in order. The document is not touched. `sketch` is checked
    /// by the static rules first ([`check_sketch`]). All the slices of
    /// [`Engine::plan_sketch_start`] and [`Engine::plan_sketch_step`] at once.
    ///
    /// # Errors
    /// The first problem found: a static rule, then the points, the lines, the pieces, the
    /// hems and the centres.
    pub fn plan_sketch(&mut self, sketch: &Sketch) -> Result<SketchPlan, SketchProblem> {
        let mut job = self.plan_sketch_start(sketch)?;
        loop {
            if let Some(done) = self.plan_sketch_step(sketch, &mut job) {
                return done;
            }
        }
    }

    /// The first slice of the plan of `sketch` on the body as it is now: the static rules
    /// and the points.
    ///
    /// # Errors
    /// As [`Engine::plan_sketch`], the problems up to the points.
    pub fn plan_sketch_start(&mut self, sketch: &Sketch) -> Result<SketchPlanJob, SketchProblem> {
        let _span = tracing::debug_span!("sketch_plan").entered();
        self.sync_body();
        plan_start(&self.scene.body, &self.scene.mirror, sketch)
    }

    /// The next slice of the plan `job` of `sketch` (the one given to
    /// [`Engine::plan_sketch_start`], on the same body): some lines, the darts, some pairs of
    /// lines for the overlaps, the checks of the pieces or some stretches of the hems with a
    /// wheel ([`SketchPlanJob`]); at the end the plan (`Some`), or the first problem found
    /// (`Some` too, as soon as found).
    pub fn plan_sketch_step(
        &mut self,
        sketch: &Sketch,
        job: &mut SketchPlanJob,
    ) -> Option<Result<SketchPlan, SketchProblem>> {
        let _span = tracing::debug_span!("sketch_plan_step").entered();
        let mirror = sketch.symmetric.then_some(&self.scene.mirror);
        plan_step(&self.scene.body, mirror, sketch, job)
    }
}

/// [`Engine::plan_sketch_start`] on `body`, with `mirror` the middle line of that body (used
/// only with `symmetric`).
fn plan_start(
    body: &BodyScene,
    mirror: &MirrorScene,
    sketch: &Sketch,
) -> Result<SketchPlanJob, SketchProblem> {
    let mut problems = Vec::new();
    check_sketch(sketch, &mut problems);
    if let Some(first) = problems.into_iter().next() {
        return Err(first);
    }
    let mirror = if sketch.symmetric {
        if !mirror.available() {
            return Err(SketchProblem::OffBody {
                at: place(SketchList::Sketch, 0),
            });
        }
        Some(mirror)
    } else {
        None
    };
    let mut work = Work::new(body.topology(), sketch.points.len());
    let mut planner = Planner::new(body, mirror, sketch, &mut work);
    planner.place_points()?;
    planner.mark_used();
    Ok(SketchPlanJob {
        work,
        drawn: Vec::with_capacity(sketch.lines.len()),
        darts: Vec::new(),
        boxes: Vec::new(),
        fabric: vec![1; sketch.hems.len()],
        stage: Stage::Lines(0),
    })
}

/// [`Engine::plan_sketch_step`] on `body`, with `mirror` the middle line with `symmetric`.
#[allow(clippy::too_many_lines)]
fn plan_step(
    body: &BodyScene,
    mirror: Option<&MirrorScene>,
    sketch: &Sketch,
    job: &mut SketchPlanJob,
) -> Option<Result<SketchPlan, SketchProblem>> {
    let SketchPlanJob {
        work,
        drawn,
        darts,
        boxes,
        fabric,
        stage,
    } = job;
    let mut planner = Planner::new(body, mirror, sketch, work);
    match stage {
        Stage::Lines(next) => {
            let mut spent = 0;
            while let Some(line) = sketch.lines.get(*next) {
                match planner.draw_line(*next, line) {
                    Ok(d) => drawn.push(d),
                    Err(problem) => return Some(Err(problem)),
                }
                *next += 1;
                spent += match line {
                    SketchLine::Soft { through, .. } | SketchLine::Taut { through, .. } => {
                        through.len().saturating_sub(1)
                    }
                    SketchLine::Trace { .. } => TRACE_SEGMENTS,
                };
                if spent >= LINE_SLICE_SEGMENTS {
                    return None;
                }
            }
            *stage = Stage::Darts;
            None
        }
        Stage::Darts => {
            match planner.draw_darts(drawn) {
                Ok(d) => *darts = d,
                Err(problem) => return Some(Err(problem)),
            }
            boxes.clear();
            boxes.extend(
                drawn
                    .iter()
                    .map(|d| d.polyline.as_slice())
                    .chain(darts.iter().map(|d| d.polyline.as_slice()))
                    .map(edit_ops::grown_box),
            );
            *stage = Stage::Overlaps { j: 0, k: 0 };
            None
        }
        Stage::Overlaps { j, k } => match planner.check_overlaps(drawn, darts, boxes, (j, k)) {
            Err(problem) => Some(Err(problem)),
            Ok(true) => {
                *stage = Stage::Pieces;
                None
            }
            Ok(false) => None,
        },
        Stage::Pieces => {
            if let Err(problem) = planner.check_pieces(drawn, darts) {
                return Some(Err(problem));
            }
            // The lines alone, for `crosses_none`.
            boxes.truncate(drawn.len());
            *stage = Stage::Hems {
                hem: 0,
                runs: Vec::new(),
                run: 0,
                along: vec![false; sketch.pieces.len()],
            };
            None
        }
        Stage::Hems {
            hem,
            runs,
            run,
            along,
        } => {
            let mut spent = 0;
            while let Some(h) = sketch.hems.get(*hem) {
                let line = planner
                    .ids
                    .get(h.line.as_str())
                    .copied()
                    .filter(|&i| i < drawn.len());
                let Some(i) = line.filter(|_| h.wheel.is_some()) else {
                    *hem += 1;
                    continue;
                };
                if *run == 0 && runs.is_empty() {
                    *runs = stretches(&drawn[i], drawn, i);
                    along.fill(false);
                }
                while let Some(stretch) = runs.get(*run) {
                    if let Some(piece) = planner.stretch_piece(drawn, boxes, i, stretch) {
                        along[piece] = true;
                    }
                    *run += 1;
                    spent += sketch.pieces.len();
                    if spent >= HEM_SLICE_TAUT {
                        return None;
                    }
                }
                if let Some(count) = fabric.get_mut(*hem) {
                    *count = fabric_of(sketch, along);
                }
                *hem += 1;
                *run = 0;
                runs.clear();
            }
            Some(planner.edits(drawn, darts, fabric))
        }
    }
}

/// The stretches of the hem line `line` (the line `hem` of `drawn`), as runs of station
/// indices: the lines that meet it inside cut it (an open line into one more than them, a
/// ring into as many, at least one; a ring wraps round its first cut). Darts do not cut a
/// hem into pieces.
fn stretches(line: &Drawn, drawn: &[Drawn], hem: usize) -> Vec<Vec<usize>> {
    let count = line.stations.len();
    let inside = |k: usize| line.closed || (k > 0 && k + 1 < count);
    let cut = |k: usize| {
        let Station::Point(p) = line.stations[k] else {
            return false;
        };
        inside(k)
            && drawn.iter().enumerate().any(|(j, other)| {
                j != hem
                    && other
                        .stations
                        .iter()
                        .any(|t| matches!(*t, Station::Point(q) if q == p))
            })
    };
    let cuts: Vec<usize> = (0..count).filter(|&k| cut(k)).collect();
    let mut runs: Vec<Vec<usize>> = Vec::new();
    if line.closed && !cuts.is_empty() {
        for (n, &a) in cuts.iter().enumerate() {
            let b = cuts[(n + 1) % cuts.len()];
            let len = (b + count - a) % count;
            let len = if len == 0 { count } else { len };
            runs.push((0..=len).map(|i| (a + i) % count).collect());
        }
    } else {
        let last = count.saturating_sub(1);
        let mut from = 0;
        for &c in cuts.iter().chain(std::iter::once(&last)) {
            runs.push((from..=c).collect());
            from = c;
        }
    }
    runs
}

/// The pieces of fabric along a hem (D59-bis, as `wheelDeg` counts them), with `along` the
/// pieces along one of its stretches ([`Planner::stretch_piece`]). Each piece along the hem
/// counts once (`wheelDeg` takes one hem edge per piece) for the pieces of fabric it is cut
/// as: twice with the mirror (a half on the fold is two halves of fabric, one with a seam is
/// cut twice) or as a mirrored pair, once otherwise; so pieces with different `mirrored`
/// along one hem get the wheel asked. An estimate of what the cut will say: a stretch with
/// no piece, or a piece whose taut line to its hem leaves it, makes the wheel come out other
/// than asked, which the verification sees.
fn fabric_of(sketch: &Sketch, along: &[bool]) -> u32 {
    let fabric: u32 = sketch
        .pieces
        .iter()
        .zip(along)
        .filter(|(_, a)| **a)
        .map(|(p, _)| if sketch.symmetric || p.mirrored { 2 } else { 1 })
        .sum();
    fabric.max(1)
}

/// A node of a line: a point of the sketch (its merged index), or a new node of a trace.
#[derive(Clone, Copy, Debug)]
enum Station {
    Point(usize),
    New(Anchor, Vec3A),
}

/// A line of the sketch as it will be drawn.
struct Drawn {
    kind: CurveKind,
    /// Its nodes, in order; a closed line does not repeat the first.
    stations: Vec<Station>,
    closed: bool,
    /// Where it runs on the body, for the checks.
    polyline: Vec<Vec3A>,
}

/// A dart as it will be drawn.
struct Dart {
    /// The merged index of the point it starts at.
    from: usize,
    tip: SurfacePoint,
    polyline: Vec<Vec3A>,
}

/// What the plan of a sketch keeps from slice to slice ([`SketchPlanJob`]).
struct Work {
    taut: TautPlacer,
    evaluator: CurveEvaluator,
    path: CurvePath,
    /// Each point on the body, and its position.
    at: Vec<SurfacePoint>,
    pos: Vec<Vec3A>,
    /// The point each point is: itself, or an earlier one at the same place.
    merged: Vec<usize>,
    /// Whether a line or a dart passes through the (merged) point.
    used: Vec<bool>,
}

impl Work {
    fn new(topo: &mou_mesh::Topology, points: usize) -> Self {
        Self {
            taut: TautPlacer::new(topo),
            evaluator: CurveEvaluator::new(topo),
            path: CurvePath::new(),
            at: Vec::with_capacity(points),
            pos: Vec::with_capacity(points),
            merged: Vec::with_capacity(points),
            used: vec![false; points],
        }
    }
}

struct Planner<'a> {
    sketch: &'a Sketch,
    body: &'a BodyScene,
    mirror: Option<&'a MirrorScene>,
    /// The index of each point, line and piece by its id (one namespace).
    ids: HashMap<&'a str, usize>,
    w: &'a mut Work,
}

impl<'a> Planner<'a> {
    fn new(
        body: &'a BodyScene,
        mirror: Option<&'a MirrorScene>,
        sketch: &'a Sketch,
        w: &'a mut Work,
    ) -> Self {
        let ids = sketch
            .points
            .iter()
            .enumerate()
            .map(|(i, p)| (p.id.as_str(), i))
            .chain(sketch.lines.iter().enumerate().map(|(i, l)| (l.id(), i)))
            .chain(
                sketch
                    .pieces
                    .iter()
                    .enumerate()
                    .map(|(i, p)| (p.id.as_str(), i)),
            )
            .collect();
        Self {
            sketch,
            body,
            mirror,
            ids,
            w,
        }
    }

    /// The (merged) point named `id`; the static rules made sure there is one.
    fn point(&self, id: &str) -> Option<usize> {
        self.ids
            .get(id)
            .and_then(|&i| self.w.merged.get(i))
            .copied()
    }

    fn position(&self, p: SurfacePoint) -> Vec3A {
        let surface = self.body.surface();
        p.position(surface.topo, surface.pos)
    }

    /// Distance from `p` to the reference line `key` on the working surface, mm; infinite if
    /// the body does not have it.
    fn ref_distance(&self, key: RefLineKey, p: Vec3A) -> f32 {
        let line = self.body.ref_line(key);
        polyline_distance(line.points, line.closed, p)
    }

    /// Class 3: every point on the body, in order.
    fn place_points(&mut self) -> Result<(), SketchProblem> {
        let refs = &self.body.asset().refs;
        for (i, point) in self.sketch.points.iter().enumerate() {
            let at = place(SketchList::Points, i);
            let off = SketchProblem::OffBody { at };
            let p = match &point.at {
                PointAt::Landmark { key } => refs.landmark(key.to_mesh()).ok_or(off)?,
                PointAt::OnLine { line, from, to, t } => {
                    for key in [*from, *to] {
                        let p = self.body.landmark(key);
                        if !p.is_finite() || self.ref_distance(*line, p) > ON_LINE_MM {
                            return Err(off);
                        }
                    }
                    // A fraction in [0, 1] (the static rules): f32 is enough.
                    #[allow(clippy::cast_possible_truncation)]
                    let t = *t as f32;
                    self.body
                        .placer()
                        .on_ref_line(
                            line.to_mesh().ok_or(off.clone())?,
                            from.to_mesh(),
                            to.to_mesh(),
                            t,
                        )
                        .ok_or(off)?
                }
                PointAt::Cross { a, b } => {
                    if a == b {
                        return Err(off);
                    }
                    let (Some(on), Some(to)) = (a.to_mesh(), b.to_mesh()) else {
                        return Err(off);
                    };
                    let p = self
                        .body
                        .placer()
                        .crossing(on, to, Half::Any)
                        .ok_or(off.clone())?;
                    if self.ref_distance(*b, self.position(p)) > CROSS_MM {
                        return Err(off);
                    }
                    p
                }
                PointAt::Toward { from, to, along } => {
                    let unreachable = SketchProblem::Unreachable { at };
                    let (Some(from), Some(to)) = (self.point(from), self.point(to)) else {
                        return Err(unreachable);
                    };
                    let along = match *along {
                        Along::Mm { mm } => TautAlong::FromStart(f64::from(mm)),
                        Along::Fraction { t } => TautAlong::Fraction(t),
                    };
                    let surface = self.body.surface();
                    self.w
                        .taut
                        .point_along(&surface, self.w.at[from], self.w.at[to], along)
                        .ok_or(unreachable)?
                }
            };
            let p = self.on_left(p).ok_or(SketchProblem::RightSide { at })?;
            let pos = self.position(p);
            let same = (0..i)
                .filter(|&j| self.w.merged[j] == j)
                .find(|&j| self.w.pos[j].distance(pos) <= MERGE_MM);
            self.w.merged.push(same.unwrap_or(i));
            self.w.at.push(p);
            self.w.pos.push(pos);
        }
        Ok(())
    }

    /// With the mirror, `p` on the middle line if it is near it, `None` if it is on the right
    /// half; `p` without the mirror.
    fn on_left(&self, p: SurfacePoint) -> Option<SurfacePoint> {
        let Some(mirror) = self.mirror else {
            return Some(p);
        };
        let topo = self.body.topology();
        let Some(side) = mirror.side_of(topo, p) else {
            return Some(p);
        };
        if let Some(centre) = centre_near(mirror, topo, self.position(p)) {
            return Some(centre);
        }
        (side == Side::Left).then_some(p)
    }

    /// Marks the points a line or a dart passes through.
    fn mark_used(&mut self) {
        let sketch = self.sketch;
        let mark = |planner: &mut Self, id: &str| {
            if let Some(i) = planner.point(id) {
                planner.w.used[i] = true;
            }
        };
        for line in &sketch.lines {
            match line {
                SketchLine::Soft { through, .. } | SketchLine::Taut { through, .. } => {
                    for id in through {
                        mark(self, id);
                    }
                }
                SketchLine::Trace { from, to, .. } => {
                    for id in from.iter().chain(to) {
                        mark(self, id);
                    }
                }
            }
        }
        for dart in &sketch.darts {
            mark(self, &dart.from);
        }
    }

    /// Class 4: the line `i` of the sketch, `line` (the lines are drawn in order).
    fn draw_line(&mut self, i: usize, line: &SketchLine) -> Result<Drawn, SketchProblem> {
        let at = place(SketchList::Lines, i);
        match line {
            SketchLine::Soft { through, .. } => self.through(at, CurveKind::Spline, through),
            SketchLine::Taut { through, .. } => self.through(at, CurveKind::Geodesic, through),
            SketchLine::Trace { line, from, to, .. } => {
                self.trace(at, *line, from.as_deref(), to.as_deref())
            }
        }
    }

    /// A soft or taut line through the points `through`.
    fn through(
        &mut self,
        at: SketchPlace,
        kind: CurveKind,
        through: &[String],
    ) -> Result<Drawn, SketchProblem> {
        let shape = SketchProblem::LineInvalid {
            at,
            what: LineFault::Shape,
        };
        let mut points: Vec<usize> = Vec::with_capacity(through.len());
        for id in through {
            points.push(self.point(id).ok_or(shape.clone())?);
        }
        if points.windows(2).any(|w| w[0] == w[1]) {
            return Err(shape);
        }
        let closed = points.len() >= 2 && points.first() == points.last();
        if closed {
            points.pop();
            if points.len() < 3 {
                return Err(shape);
            }
        }
        let nodes: Vec<SurfacePoint> = points.iter().map(|&p| self.w.at[p]).collect();
        let polyline = self.evaluate(at, &nodes, kind, closed)?;
        if crosses_itself(&polyline, closed) {
            return Err(SketchProblem::LineInvalid {
                at,
                what: LineFault::Crossing,
            });
        }
        Ok(Drawn {
            kind,
            stations: points.into_iter().map(Station::Point).collect(),
            closed,
            polyline,
        })
    }

    /// The line of `kind` through `nodes` as it runs on the body; `rightSide` if it runs on
    /// the right half with the mirror.
    fn evaluate(
        &mut self,
        at: SketchPlace,
        nodes: &[SurfacePoint],
        kind: CurveKind,
        closed: bool,
    ) -> Result<Vec<Vec3A>, SketchProblem> {
        let surface = self.body.surface();
        let no_path = SketchProblem::LineInvalid {
            at,
            what: LineFault::NoPath,
        };
        self.w
            .evaluator
            .evaluate(
                &surface,
                nodes,
                kind.to_geodesic(),
                closed,
                &mut self.w.path,
            )
            .map_err(|_| no_path)?;
        if let Some(mirror) = self.mirror {
            let topo = surface.topo;
            if self
                .w
                .path
                .path
                .points
                .iter()
                .any(|p| mirror.path_side(topo, p) == Some(Side::Right))
            {
                return Err(SketchProblem::RightSide { at });
            }
        }
        let mut polyline = Vec::new();
        self.w
            .path
            .path
            .positions(surface.topo, surface.pos, &mut polyline);
        if closed && let Some(&first) = polyline.first() {
            polyline.push(first);
        }
        Ok(polyline)
    }

    /// A line along the reference `key`, from the point `from` to the point `to` or the whole
    /// of it (see the [module docs](self)).
    #[allow(clippy::too_many_lines)]
    fn trace(
        &mut self,
        at: SketchPlace,
        key: RefLineKey,
        from: Option<&str>,
        to: Option<&str>,
    ) -> Result<Drawn, SketchProblem> {
        let fault = |what| SketchProblem::LineInvalid { at, what };
        if self.mirror.is_some() {
            match key {
                RefLineKey::CenterFront | RefLineKey::CenterBack => {
                    return Err(SketchProblem::Overlaps { at, with: None });
                }
                _ if key.on_the_left().is_some() => {
                    return Err(SketchProblem::RightSide { at });
                }
                _ => {}
            }
        }
        let body = self.body;
        let topo = body.topology();
        let path = body.ref_path(key).ok_or(fault(LineFault::NoPath))?;
        let points = body.ref_line(key).points;
        let n = points.len();
        if n < 2 || n != path.points.len() {
            return Err(fault(LineFault::NoPath));
        }
        let closed = path.closed;
        let arc = arc_lengths(points, closed);
        let total = arc[n];
        let right = |run: &[usize]| {
            self.mirror.is_some_and(|m| {
                run.iter()
                    .any(|&i| m.path_side(topo, &path.points[i]) == Some(Side::Right))
            })
        };

        // The ends, and the points of the reference strictly between them in order; or the
        // whole ring.
        let (ends, run, ring) = match (from, to) {
            (Some(from), Some(to)) => {
                let (Some(a), Some(b)) = (self.point(from), self.point(to)) else {
                    return Err(fault(LineFault::Shape));
                };
                if a == b {
                    return Err(fault(LineFault::Shape));
                }
                let (sa, da) = project(points, closed, &arc, self.w.pos[a]);
                let (sb, db) = project(points, closed, &arc, self.w.pos[b]);
                if da > ON_LINE_MM || db > ON_LINE_MM {
                    return Err(fault(LineFault::EndOffLine));
                }
                // On a ring the shorter way first, the way the ring runs on a tie (two ways
                // within RING_TIE_SHARE of the ring: the centres front and back).
                let ahead = (sb - sa).rem_euclid(total);
                let forward = !closed || ring_goes_forward(ahead, total);
                let mut run = between_indices(&arc[..n], total, closed, sa, sb, forward);
                if right(&run) {
                    if !closed {
                        return Err(SketchProblem::RightSide { at });
                    }
                    run = between_indices(&arc[..n], total, closed, sa, sb, !forward);
                    if right(&run) {
                        return Err(SketchProblem::RightSide { at });
                    }
                }
                (Some((Station::Point(a), Station::Point(b))), run, false)
            }
            (None, None) => {
                let stretch = match self.mirror {
                    Some(mirror) => edit_ops::trace_stretch(body, Some(mirror), key)
                        .map(|s| (s.run, s.closed))
                        .map_err(|reason| match reason {
                            crate::event::RejectReason::OverlapsLine => {
                                SketchProblem::Overlaps { at, with: None }
                            }
                            crate::event::RejectReason::RightSide => {
                                SketchProblem::RightSide { at }
                            }
                            _ => fault(LineFault::NoPath),
                        })?,
                    None => ((0..n).collect(), closed),
                };
                match stretch {
                    (run, true) => (None, run, true),
                    (run, false) if run.len() >= 2 => {
                        let end = |index: usize| {
                            let p = edit_ops::end_point(self.mirror, topo, path, index);
                            Station::New(anchor(p), self.position(p))
                        };
                        let ends = (end(run[0]), end(run[run.len() - 1]));
                        (Some(ends), run[1..run.len() - 1].to_vec(), false)
                    }
                    _ => return Err(fault(LineFault::NoPath)),
                }
            }
            _ => return Err(fault(LineFault::Shape)),
        };

        // The stretch as a polyline, with the distance along it of each point of `run`.
        let station_pos = |s: &Station| match *s {
            Station::Point(p) => self.w.pos[p],
            Station::New(_, pos) => pos,
        };
        let mut polyline: Vec<Vec3A> = Vec::with_capacity(run.len() + 3);
        if let Some((start, _)) = &ends {
            polyline.push(station_pos(start));
        }
        polyline.extend(run.iter().map(|&i| points[i]));
        if let Some((_, end)) = &ends {
            polyline.push(station_pos(end));
        }
        let along = arc_lengths(&polyline, ring);
        let length = along[polyline.len()];
        let offset = usize::from(ends.is_some());
        let mut run_at: Vec<(f64, usize)> = run
            .iter()
            .enumerate()
            .map(|(k, &i)| (along[k + offset], i))
            .collect();

        // The points of the sketch on the stretch, strictly between its ends.
        let ends_points = match &ends {
            Some((Station::Point(a), Station::Point(b))) => [Some(*a), Some(*b)],
            _ => [None, None],
        };
        let mut corners: Vec<(f64, usize)> = (0..self.w.at.len())
            .filter(|&p| self.w.merged[p] == p && self.w.used[p] && !ends_points.contains(&Some(p)))
            .filter_map(|p| {
                let (u, d) = project(&polyline, ring, &along, self.w.pos[p]);
                let inside = ring || (u > 0.0 && u < length);
                (d <= ON_LINE_MM && inside).then_some((u, p))
            })
            .collect();
        corners.sort_by(|x, y| x.0.total_cmp(&y.0));
        corners.dedup_by_key(|c| c.1);

        // A ring starts at its first corner.
        if ring && let Some(&(first, _)) = corners.first() {
            for c in &mut corners {
                c.0 = (c.0 - first).rem_euclid(length);
            }
            for r in &mut run_at {
                r.0 = (r.0 - first).rem_euclid(length);
            }
            run_at.sort_by(|x, y| x.0.total_cmp(&y.0));
        }
        let mut stops: Vec<(f64, Station)> = Vec::with_capacity(corners.len() + 2);
        if let Some((start, _)) = ends {
            stops.push((0.0, start));
        }
        stops.extend(corners.iter().map(|&(u, p)| (u, Station::Point(p))));
        if let Some((_, end)) = ends {
            stops.push((length, end));
        }

        let new_at = |i: usize| -> Option<Station> {
            let p = path.points[i].to_surface_point(topo)?;
            Some(Station::New(anchor(p), points[i]))
        };
        let mut stations: Vec<Station> = Vec::new();
        if stops.is_empty() {
            // A whole ring with no point of the sketch on it: nodes all round.
            for i in spaced(&run_at, 0.0, length, true) {
                stations.push(new_at(i).ok_or(fault(LineFault::NoPath))?);
            }
        } else {
            for k in 0..stops.len() {
                stations.push(stops[k].1);
                let span = match stops.get(k + 1) {
                    Some(next) => Some((stops[k].0, next.0)),
                    None if ring => Some((stops[k].0, length)),
                    None => None,
                };
                if let Some((u0, u1)) = span {
                    for i in spaced(&run_at, u0, u1, false) {
                        stations.push(new_at(i).ok_or(fault(LineFault::NoPath))?);
                    }
                }
            }
        }
        if ring {
            polyline.push(polyline[0]);
        }
        Ok(Drawn {
            kind: CurveKind::Spline,
            stations,
            closed: ring,
            polyline,
        })
    }

    /// Every dart, after the lines: its tip and where it runs.
    fn draw_darts(&mut self, drawn: &[Drawn]) -> Result<Vec<Dart>, SketchProblem> {
        let sketch = self.sketch;
        let on_line = self.on_lines(drawn);
        let mut darts = Vec::with_capacity(sketch.darts.len());
        for (k, dart) in sketch.darts.iter().enumerate() {
            let at = place(SketchList::Darts, k);
            let unreachable = SketchProblem::Unreachable { at };
            let from = self.point(&dart.from).ok_or(unreachable.clone())?;
            if !on_line[from] {
                return Err(SketchProblem::LineInvalid {
                    at,
                    what: LineFault::DartFree,
                });
            }
            let target = match &dart.toward {
                DartTarget::Landmark { key } => self
                    .body
                    .asset()
                    .refs
                    .landmark(key.to_mesh())
                    .ok_or(SketchProblem::OffBody { at })?,
                DartTarget::Point { point } => {
                    self.w.at[self.point(point).ok_or(unreachable.clone())?]
                }
            };
            let surface = self.body.surface();
            let stop = TautAlong::BeforeEnd(f64::from(dart.stop_mm));
            let tip = self
                .w
                .taut
                .point_along(&surface, self.w.at[from], target, stop)
                .ok_or(unreachable.clone())?;
            if self.position(tip).distance(self.w.pos[from]) <= MERGE_MM {
                return Err(unreachable);
            }
            if let Some(mirror) = self.mirror
                && mirror.side_of(surface.topo, tip) != Some(Side::Left)
            {
                return Err(SketchProblem::RightSide { at });
            }
            let polyline =
                self.evaluate(at, &[self.w.at[from], tip], CurveKind::Geodesic, false)?;
            darts.push(Dart {
                from,
                tip,
                polyline,
            });
        }
        Ok(darts)
    }

    /// Whether a line passes through each (merged) point.
    fn on_lines(&self, drawn: &[Drawn]) -> Vec<bool> {
        let mut on = vec![false; self.w.at.len()];
        for line in drawn {
            for s in &line.stations {
                if let Station::Point(p) = *s {
                    on[p] = true;
                }
            }
        }
        on
    }

    /// No line runs along another, nor along the middle line with the mirror: from the pair
    /// `at` on ([`Stage::Overlaps`]), up to [`OVERLAP_SLICE_TESTS`] tests. `boxes` are those
    /// of the lines and then the darts. `true` once every pair is checked; `at` is where to
    /// go on otherwise.
    fn check_overlaps(
        &self,
        drawn: &[Drawn],
        darts: &[Dart],
        boxes: &[LineBox],
        at: (&mut usize, &mut usize),
    ) -> Result<bool, SketchProblem> {
        let (j, k) = at;
        let lines = drawn.len();
        let entry = |i: usize| {
            if i < lines {
                (place(SketchList::Lines, i), drawn[i].polyline.as_slice())
            } else {
                let d = i - lines;
                (place(SketchList::Darts, d), darts[d].polyline.as_slice())
            }
        };
        let middle: Vec<(&[Vec3A], LineBox)> = self
            .mirror
            .iter()
            .flat_map(|m| (0..2).map(|c| m.polyline(c).points))
            .map(|p| (p, edit_ops::grown_box(p)))
            .collect();
        let mut spent = 0;
        while *j < lines + darts.len() {
            let (place_j, line) = entry(*j);
            while *k < middle.len() + *j {
                let (with, other, b) = if let Some((other, b)) = middle.get(*k) {
                    (None, *other, b)
                } else {
                    let i = *k - middle.len();
                    let (with, other) = entry(i);
                    (Some(with), other, &boxes[i])
                };
                *k += 1;
                if edit_ops::boxes_meet(&boxes[*j], b) {
                    if edit_ops::overlaps(line, &std::iter::once((other, b))) {
                        return Err(SketchProblem::Overlaps { at: place_j, with });
                    }
                    spent += line.len() * other.len();
                }
                if spent >= OVERLAP_SLICE_TESTS {
                    return Ok(false);
                }
            }
            *j += 1;
            *k = 0;
        }
        Ok(true)
    }

    /// Class 5, what is cheap before the cut: `pieceOpen` and `twin`.
    fn check_pieces(&self, drawn: &[Drawn], darts: &[Dart]) -> Result<(), SketchProblem> {
        let on_line = self.on_lines(drawn);
        let topo = self.body.topology();
        for (k, piece) in self.sketch.pieces.iter().enumerate() {
            let at = place(SketchList::Pieces, k);
            let open = SketchProblem::PieceOpen { at };
            let p = self.point(&piece.inside).ok_or(open.clone())?;
            let on_middle = self
                .mirror
                .is_some_and(|m| m.side_of(topo, self.w.at[p]).is_none());
            let near = drawn
                .iter()
                .map(|d| d.polyline.as_slice())
                .chain(darts.iter().map(|d| d.polyline.as_slice()))
                .any(|line| polyline_distance(line, false, self.w.pos[p]) <= INSIDE_CLEAR_MM);
            if on_line[p] || darts.iter().any(|d| d.from == p) || on_middle || near {
                return Err(open);
            }
            if let Some(first) = self.sketch.pieces[..k]
                .iter()
                .position(|q| self.point(&q.inside) == Some(p))
            {
                return Err(SketchProblem::Twin {
                    at,
                    first: place(SketchList::Pieces, first),
                });
            }
        }
        Ok(())
    }

    /// The plan: the edits with the ids of a new document.
    #[allow(clippy::too_many_lines)]
    fn edits(
        &self,
        drawn: &[Drawn],
        darts: &[Dart],
        fabric: &[u32],
    ) -> Result<SketchPlan, SketchProblem> {
        let sketch = self.sketch;
        let mut edits = Vec::new();
        edits.push(Edit::SetSymmetry {
            on: sketch.symmetric,
        });
        let mut next_node = 0_u32;
        let mut new_node = |edits: &mut Vec<Edit>, at: Anchor| {
            let id = NodeId(next_node);
            next_node += 1;
            edits.push(Edit::AddNode { id, at });
            id
        };

        // The nodes of the points the lines and darts pass through, in the order of the
        // points.
        let on_line = self.on_lines(drawn);
        let mut node_of: Vec<Option<NodeId>> = vec![None; self.w.at.len()];
        for p in 0..self.w.at.len() {
            if self.w.merged[p] == p && (on_line[p] || darts.iter().any(|d| d.from == p)) {
                node_of[p] = Some(new_node(&mut edits, anchor(self.w.at[p])));
            }
        }
        let points = (0..self.w.at.len())
            .map(|p| node_of[self.w.merged[p]])
            .collect();

        // The lines, each with its own nodes; no two lines with a segment between the same
        // two nodes.
        let mut segments: HashMap<(NodeId, NodeId), SketchPlace> = HashMap::new();
        let mut check_segments = |nodes: &[NodeId], at: SketchPlace| {
            for w in nodes.windows(2) {
                let key = (w[0].min(w[1]), w[0].max(w[1]));
                if let Some(&with) = segments.get(&key) {
                    return Err(SketchProblem::Overlaps {
                        at,
                        with: Some(with),
                    });
                }
                segments.insert(key, at);
            }
            Ok(())
        };
        let mut lines = Vec::with_capacity(drawn.len());
        for (i, line) in drawn.iter().enumerate() {
            let at = place(SketchList::Lines, i);
            let mut nodes: Vec<NodeId> = Vec::with_capacity(line.stations.len() + 1);
            for s in &line.stations {
                nodes.push(match *s {
                    Station::Point(p) => node_of[p].ok_or(SketchProblem::LineInvalid {
                        at,
                        what: LineFault::Shape,
                    })?,
                    Station::New(a, _) => new_node(&mut edits, a),
                });
            }
            if line.closed
                && let Some(&first) = nodes.first()
            {
                nodes.push(first);
            }
            check_curve_shape(&nodes).map_err(|_| SketchProblem::LineInvalid {
                at,
                what: LineFault::Shape,
            })?;
            check_segments(&nodes, at)?;
            let id = curve_id(lines.len());
            edits.push(Edit::AddCurve {
                id,
                kind: line.kind,
                nodes,
            });
            lines.push(id);
        }
        let mut dart_ids = Vec::with_capacity(darts.len());
        for (k, dart) in darts.iter().enumerate() {
            let at = place(SketchList::Darts, k);
            let Some(from) = node_of[dart.from] else {
                return Err(SketchProblem::LineInvalid {
                    at,
                    what: LineFault::DartFree,
                });
            };
            let tip = new_node(&mut edits, anchor(dart.tip));
            let nodes = vec![from, tip];
            check_segments(&nodes, at)?;
            let id = curve_id(lines.len() + dart_ids.len());
            edits.push(Edit::AddCurve {
                id,
                kind: CurveKind::Geodesic,
                nodes,
            });
            dart_ids.push(id);
        }

        // The pieces.
        let mut pieces = Vec::with_capacity(sketch.pieces.len());
        for (k, piece) in sketch.pieces.iter().enumerate() {
            let at = place(SketchList::Pieces, k);
            let p = self
                .point(&piece.inside)
                .ok_or(SketchProblem::PieceOpen { at })?;
            let id = PieceId(u32::try_from(k).unwrap_or(u32::MAX));
            edits.push(Edit::AddPiece {
                id,
                seed: anchor(self.w.at[p]),
                name: Box::default(),
            });
            if piece.mirrored {
                edits.push(Edit::SetPieceCopies {
                    id,
                    copies: Copies::MirroredPair,
                });
            }
            pieces.push(id);
        }

        // The hems.
        for (k, hem) in sketch.hems.iter().enumerate() {
            let at = place(SketchList::Hems, k);
            let refused = SketchProblem::HemRefused { at };
            let i = *self.ids.get(hem.line.as_str()).ok_or(refused.clone())?;
            let (line, curve) = (&drawn[i], lines[i]);
            let mm = match hem.to {
                HemTo::Mm { mm } => f64::from(mm),
                HemTo::Level { level } => {
                    #[allow(clippy::cast_precision_loss)]
                    let mean = line
                        .stations
                        .iter()
                        .map(|s| self.station_pos(s).y)
                        .sum::<f32>()
                        / line.stations.len().max(1) as f32;
                    let drop = f64::from(mean - level_height(self.body, level)).round();
                    if drop <= 0.0 || drop > f64::from(MAX_HEM_MM) {
                        return Err(refused);
                    }
                    drop
                }
            };
            if mm > 0.0 {
                edits.push(Edit::SetCurveDrop { curve, mm });
            }
            if let Some(wheel) = hem.wheel {
                let fabric = fabric.get(k).copied().unwrap_or(1);
                let deg = wheel_deg(wheel) / f64::from(fabric);
                edits.push(Edit::SetHemFan {
                    curve,
                    deg: Some(deg),
                });
            }
        }

        // The centres, with the mirror only.
        for (k, centre) in sketch.centres.iter().enumerate() {
            let at = place(SketchList::Centres, k);
            if !sketch.symmetric {
                return Err(SketchProblem::EdgeOff { at });
            }
            let piece = self
                .ids
                .get(centre.piece.as_str())
                .and_then(|&p| pieces.get(p))
                .copied()
                .ok_or(SketchProblem::EdgeOff { at })?;
            let curve = match centre.side {
                SketchSide::Front => CurveId::CENTRE_FRONT,
                SketchSide::Back => CurveId::CENTRE_BACK,
            };
            edits.push(Edit::SetEdgeCentre {
                edge: EdgeKey { piece, curve },
                kind: Some(centre.kind),
            });
        }

        // The ease: whole mm of a short list (the static rules).
        #[allow(clippy::cast_precision_loss)]
        edits.push(Edit::SetEase {
            mm: sketch.ease_mm as f32,
        });
        Ok(SketchPlan {
            edits,
            points,
            lines,
            darts: dart_ids,
            pieces,
        })
    }

    fn station_pos(&self, s: &Station) -> Vec3A {
        match *s {
            Station::Point(p) => self.w.pos[p],
            Station::New(_, pos) => pos,
        }
    }
}

/// The id of the `k`-th line of a new document.
fn curve_id(k: usize) -> CurveId {
    CurveId(u32::try_from(k).unwrap_or(u32::MAX))
}

/// The turn of the whole garment along its hem, degrees (D59-bis).
const fn wheel_deg(wheel: Wheel) -> f64 {
    match wheel {
        Wheel::Quarter => 90.0,
        Wheel::Half => 180.0,
        Wheel::ThreeQuarters => 270.0,
        Wheel::Full => 360.0,
    }
}

/// The height of `level` on `body`, mm: a fraction of the stature above the sole, or just
/// above the sole for the floor.
fn level_height(body: &BodyScene, level: HemLevel) -> f32 {
    let sole = body.landmark(LandmarkKey::Sole).y;
    let stature = body.landmark(LandmarkKey::TopOfHead).y - sole;
    sole + match level {
        HemLevel::Knee => KNEE_OF_STATURE * stature,
        HemLevel::MidCalf => MID_CALF_OF_STATURE * stature,
        HemLevel::Ankle => ANKLE_OF_STATURE * stature,
        HemLevel::Floor => FLOOR_CLEAR_MM,
    }
}

impl Planner<'_> {
    /// The piece along the stretch `run` of the hem line `hem` ([`stretches`]): the piece
    /// whose `inside` point reaches its middle by a taut line that crosses no line of the
    /// sketch (the nearest such piece; the nearest piece if none does). `None` if the
    /// stretch has no middle or the sketch no piece.
    fn stretch_piece(
        &mut self,
        drawn: &[Drawn],
        boxes: &[LineBox],
        hem: usize,
        run: &[usize],
    ) -> Option<usize> {
        let sketch = self.sketch;
        let target = self.middle_station(&drawn[hem], run)?;
        let mid = self.position(target);
        let mut path = Vec::new();
        // (clear, length, piece): clear first, then the shortest.
        let mut best: Option<(bool, f32, usize)> = None;
        for (i, piece) in sketch.pieces.iter().enumerate() {
            let Some(p) = self.point(&piece.inside) else {
                continue;
            };
            let (clear, length) = if self.taut_path(self.w.at[p], target, &mut path) {
                let length = path.windows(2).map(|w| w[0].distance(w[1])).sum();
                (crosses_none(&path, mid, drawn, boxes), length)
            } else {
                (false, self.w.pos[p].distance(mid))
            };
            if best.is_none_or(|(c, l, _)| (clear, -length) > (c, -l)) {
                best = Some((clear, length, i));
            }
        }
        best.map(|(.., i)| i)
    }

    /// The point of the body halfway along the stretch `run` of `line`: its middle node, or
    /// the middle of the taut line between its ends if it has no node inside.
    fn middle_station(&mut self, line: &Drawn, run: &[usize]) -> Option<SurfacePoint> {
        let at = |planner: &Self, s: &Station| match *s {
            Station::Point(p) => Some(planner.w.at[p]),
            Station::New(anchor, _) => planner.body.surface_point(anchor),
        };
        if run.len() >= 3 {
            return at(self, &line.stations[run[run.len() / 2]]);
        }
        let from = at(self, &line.stations[*run.first()?])?;
        let to = at(self, &line.stations[*run.last()?])?;
        let surface = self.body.surface();
        self.w
            .taut
            .point_along(&surface, from, to, TautAlong::Fraction(0.5))
    }

    /// The taut line from `from` to `to` on the body into `out`; `false` if there is none.
    fn taut_path(&mut self, from: SurfacePoint, to: SurfacePoint, out: &mut Vec<Vec3A>) -> bool {
        let surface = self.body.surface();
        out.clear();
        if self
            .w
            .evaluator
            .evaluate(
                &surface,
                &[from, to],
                CurveKind::Geodesic.to_geodesic(),
                false,
                &mut self.w.path,
            )
            .is_err()
        {
            return false;
        }
        self.w.path.path.positions(surface.topo, surface.pos, out);
        true
    }
}

/// A taut line counts as crossing a line of the sketch within this distance of it, mm (both
/// run on the same triangles of the body, so a crossing is at about 0).
const CROSS_CLEAR_MM: f32 = 0.5;

/// Whether the taut line `path`, which ends at `end` on a line of the sketch, crosses none
/// of `drawn` before its last [`MERGE_MM`] (darts do not bound a piece). `boxes` are those of
/// `drawn` ([`edit_ops::grown_box`]): a line whose box does not meet that of the path is not
/// looked at, as in `check_overlaps`.
fn crosses_none(path: &[Vec3A], end: Vec3A, drawn: &[Drawn], boxes: &[LineBox]) -> bool {
    let reach = edit_ops::grown_box(path);
    drawn
        .iter()
        .zip(boxes)
        .filter(|(_, b)| edit_ops::boxes_meet(&reach, b))
        .all(|(d, _)| {
            path.windows(2)
                .filter(|w| w[0].distance(end) > MERGE_MM && w[1].distance(end) > MERGE_MM)
                .all(|w| {
                    d.polyline
                        .windows(2)
                        .all(|v| segments_distance(w[0], w[1], v[0], v[1]) > CROSS_CLEAR_MM)
                })
        })
}

/// The point of the middle line nearest to `p`, on it to the bit, if it is within
/// [`CENTRE_SNAP_MM`].
fn centre_near(mirror: &MirrorScene, topo: &mou_mesh::Topology, p: Vec3A) -> Option<SurfacePoint> {
    let mut best: Option<(f32, usize, usize, f32)> = None;
    for centre in 0..2 {
        for (k, w) in mirror.polyline(centre).points.windows(2).enumerate() {
            let ab = w[1] - w[0];
            let len2 = ab.length_squared();
            let t = if len2 > 0.0 {
                ((p - w[0]).dot(ab) / len2).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let d = (w[0] + ab * t).distance(p);
            if best.is_none_or(|(b, ..)| d < b) {
                best = Some((d, centre, k, t));
            }
        }
    }
    let (d, centre, segment, along) = best?;
    if d > CENTRE_SNAP_MM {
        return None;
    }
    mirror.centre_point(topo, centre, u32::try_from(segment).ok()?, along)
}

/// Distance along a polyline at each of its points, and its whole length (with the closing
/// segment if `closed`) as the last entry, mm.
fn arc_lengths(points: &[Vec3A], closed: bool) -> Vec<f64> {
    let mut arc = Vec::with_capacity(points.len() + 1);
    let mut s = 0.0;
    arc.push(s);
    for w in points.windows(2) {
        s += f64::from(w[0].distance(w[1]));
        arc.push(s);
    }
    if closed && points.len() > 1 {
        s += f64::from(points[points.len() - 1].distance(points[0]));
    }
    arc.push(s);
    arc
}

/// The distance along the polyline (`arc` from [`arc_lengths`]) of its point nearest to `p`,
/// and how far `p` is from it, mm.
#[allow(clippy::many_single_char_names)]
fn project(points: &[Vec3A], closed: bool, arc: &[f64], p: Vec3A) -> (f64, f32) {
    let n = points.len();
    let segments = if closed { n } else { n.saturating_sub(1) };
    let mut best = (0.0, f32::INFINITY);
    if n == 1 {
        return (0.0, points[0].distance(p));
    }
    for i in 0..segments {
        let (a, b) = (points[i], points[(i + 1) % n]);
        let ab = b - a;
        let len2 = ab.length_squared();
        let t = if len2 > 0.0 {
            ((p - a).dot(ab) / len2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let d = (a + ab * t).distance(p);
        if d < best.1 {
            let end = if i + 1 < n { arc[i + 1] } else { arc[n] };
            best = (arc[i] + f64::from(t) * (end - arc[i]), d);
        }
    }
    best
}

/// Distance from `p` to a polyline, mm; infinite for no points.
fn polyline_distance(points: &[Vec3A], closed: bool, p: Vec3A) -> f32 {
    match points.len() {
        0 => f32::INFINITY,
        1 => points[0].distance(p),
        n => {
            let segments = if closed { n } else { n - 1 };
            (0..segments)
                .map(|i| segment_distance(p, points[i], points[(i + 1) % n]))
                .fold(f32::INFINITY, f32::min)
        }
    }
}

fn segment_distance(p: Vec3A, a: Vec3A, b: Vec3A) -> f32 {
    let ab = b - a;
    let len2 = ab.length_squared();
    let t = if len2 > 0.0 {
        ((p - a).dot(ab) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (a + ab * t).distance(p)
}

/// The points of a reference strictly between the distances `from` and `to` along it, in
/// order: forwards, or (`forward` false, a ring only) backwards round the ring. `arc` has the
/// distance of each point; `total` is the length of the ring.
fn between_indices(
    arc: &[f64],
    total: f64,
    closed: bool,
    from: f64,
    to: f64,
    forward: bool,
) -> Vec<usize> {
    if !closed {
        let (lo, hi) = if from < to { (from, to) } else { (to, from) };
        let mut run: Vec<usize> = (0..arc.len())
            .filter(|&i| arc[i] > lo && arc[i] < hi)
            .collect();
        if from > to {
            run.reverse();
        }
        return run;
    }
    let along = |s: f64| {
        if forward {
            (s - from).rem_euclid(total)
        } else {
            (from - s).rem_euclid(total)
        }
    };
    let span = along(to);
    let mut run: Vec<(f64, usize)> = (0..arc.len())
        .map(|i| (along(arc[i]), i))
        .filter(|&(u, _)| u > 0.0 && u < span)
        .collect();
    run.sort_by(|a, b| a.0.total_cmp(&b.0));
    run.into_iter().map(|(_, i)| i).collect()
}

/// Points of `run` (distance along the stretch, index of the reference point; in order)
/// strictly between `u0` and `u1`, about every [`TRACE_STEP_MM`] and none within half a step
/// of either end. `ring`: the whole of a ring from `u0`, its first point included, at least
/// [`MIN_RING_NODES`](crate::tool::edit_ops::MIN_RING_NODES) of them.
fn spaced(run: &[(f64, usize)], u0: f64, u1: f64, ring: bool) -> Vec<usize> {
    let mut out = Vec::new();
    if run.is_empty() || u1 <= u0 {
        return out;
    }
    // A few metres at most in steps of tens of mm.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let mut spans = ((u1 - u0) / TRACE_STEP_MM).round().max(1.0) as usize;
    if ring {
        spans = spans.max(edit_ops::MIN_RING_NODES);
    }
    #[allow(clippy::cast_precision_loss)]
    let step = (u1 - u0) / spans as f64;
    let (first, last) = if ring { (0, spans - 1) } else { (1, spans - 1) };
    for k in first..=last {
        if !ring && k == 0 {
            continue;
        }
        #[allow(clippy::cast_precision_loss)]
        let target = u0 + step * k as f64;
        let j = run.partition_point(|r| r.0 < target);
        let nearest = [j.checked_sub(1), (j < run.len()).then_some(j)]
            .into_iter()
            .flatten()
            .min_by(|&a, &b| {
                (run[a].0 - target)
                    .abs()
                    .total_cmp(&(run[b].0 - target).abs())
            });
        let Some(nearest) = nearest else { continue };
        let (u, index) = run[nearest];
        let clear = if ring { 0.0 } else { step * 0.5 };
        let inside = if ring {
            u >= u0 && u < u1
        } else {
            u > u0 + clear && u < u1 - clear
        };
        if inside && out.last() != Some(&index) {
            out.push(index);
        }
    }
    out
}

/// Whether the polyline crosses itself: two stretches of it more than [`SELF_GAP_MM`] apart
/// along it within [`SELF_CROSS_MM`] of each other. Runs of [`CHUNK`] segments are skipped
/// when their boxes are apart.
fn crosses_itself(points: &[Vec3A], closed: bool) -> bool {
    // `points` of a closed line end with the first again.
    let n = points.len();
    if n < 4 {
        return false;
    }
    let segments = n - 1;
    let arc = arc_lengths(points, false);
    let total = arc[n - 1];
    let chunks = segments.div_ceil(CHUNK);
    let margin = Vec3A::splat(SELF_CROSS_MM);
    let boxes: Vec<(Vec3A, Vec3A)> = (0..chunks)
        .map(|c| {
            let run = &points[c * CHUNK..=((c + 1) * CHUNK).min(segments)];
            let lo = run.iter().fold(Vec3A::INFINITY, |m, &p| m.min(p));
            let hi = run.iter().fold(Vec3A::NEG_INFINITY, |m, &p| m.max(p));
            (lo - margin, hi + margin)
        })
        .collect();
    for ca in 0..chunks {
        for cb in ca..chunks {
            let (a, b) = (boxes[ca], boxes[cb]);
            if !(a.0.cmple(b.1).all() && b.0.cmple(a.1).all()) {
                continue;
            }
            for i in ca * CHUNK..((ca + 1) * CHUNK).min(segments) {
                for j in (cb * CHUNK).max(i + 2)..((cb + 1) * CHUNK).min(segments) {
                    let mut gap = arc[j] - arc[i + 1];
                    if closed {
                        gap = gap.min(total - (arc[j + 1] - arc[i]));
                    }
                    if gap < SELF_GAP_MM {
                        continue;
                    }
                    let d = segments_distance(points[i], points[i + 1], points[j], points[j + 1]);
                    if d < SELF_CROSS_MM {
                        return true;
                    }
                }
            }
        }
    }
    false
}

/// Distance between the segments `p1`–`q1` and `p2`–`q2` (Ericson, "Real-Time Collision
/// Detection", 5.1.9), mm.
#[allow(clippy::many_single_char_names)]
fn segments_distance(p1: Vec3A, q1: Vec3A, p2: Vec3A, q2: Vec3A) -> f32 {
    let (d1, d2, r) = (q1 - p1, q2 - p2, p1 - p2);
    let (a, e, f) = (d1.length_squared(), d2.length_squared(), d2.dot(r));
    let eps = 1e-12;
    let (s, t) = if a <= eps && e <= eps {
        (0.0, 0.0)
    } else if a <= eps {
        (0.0, (f / e).clamp(0.0, 1.0))
    } else {
        let c = d1.dot(r);
        if e <= eps {
            ((-c / a).clamp(0.0, 1.0), 0.0)
        } else {
            let b = d1.dot(d2);
            let denom = a * e - b * b;
            let mut s = if denom > eps {
                ((b * f - c * e) / denom).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let mut t = (b * s + f) / e;
            if t < 0.0 {
                t = 0.0;
                s = (-c / a).clamp(0.0, 1.0);
            } else if t > 1.0 {
                t = 1.0;
                s = ((b - c) / a).clamp(0.0, 1.0);
            }
            (s, t)
        }
    };
    (p1 + d1 * s).distance(p2 + d2 * t)
}
