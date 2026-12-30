//! The edits of the line tool's gestures, planned before any is applied (D20, D22).
//!
//! Each function reads the document and returns the whole list of edits of one operation, or
//! why the operation is not allowed; the engine then applies the list in one gesture, so the
//! operation is one undo step. Nothing is half done: an operation that would break the shape
//! of a curve ([`check_curve_shape`]), or leave two segments between the same two nodes
//! ([`check_shared_segments`]), is refused before its first edit.
//!
//! | Operation | Edits |
//! | --- | --- |
//! | Bend a curve | `AddNode` at the point, `SetCurveNodes` with it in its span |
//! | Attach a node to a curve | `MoveNode` onto the point, `SetCurveNodes` with it in its span |
//! | Join a node into another | `SetCurveNodes` of every curve through it, `RemoveNode` |
//! | Delete a curve | `RemoveCurve`, `RemoveNode` of its nodes no other curve uses |
//! | Delete a node | `SetCurveNodes` without it, or `RemoveCurve` of a curve left with one node; `RemoveNode` of it and of the nodes left alone |
//!
//! Joining the last node of an open curve into its first (or the first into the last) closes
//! the curve, if it then has at least three distinct nodes. Deleting a node of a closed curve
//! keeps it closed while it has three distinct nodes; with two left it becomes an open curve
//! between them.
//!
//! These run once per gesture, not per frame; they allocate the node lists their edits own.
//!
//! **Trace a reference** ([`plan_trace`], the chip "Ricalca", M3-T33): the nodes of a smooth
//! line along a reference line of the body, about [`TRACE_STEP_MM`] apart (at least
//! [`MIN_RING_NODES`] on a ring), at equal steps of its length on the current body; a ring
//! (waist, hips, bust, armhole...) gives a closed line. Every node is a point of the reference path (a point of one of its segments, which
//! lies in one face), so it stays on the reference at every size, form and ease. With the
//! mirror on only the stretch on the left half is traced, and its ends on the middle line
//! are on it to the bit ([`MirrorScene::centre_point`], the rule of the snap to the centre);
//! a reference of the right half traces its twin on the left, and the centre front or back,
//! which is then the middle line itself, is refused. A reference that runs along an existing
//! line (the middle line included, with the mirror on) for more than [`OVERLAP_RUN_MM`]
//! within [`OVERLAP_MM`] is refused: [`RejectReason::OverlapsLine`].
//!
//! A traced line is **tied** to the lines it meets, within [`TRACE_REACH_MM`]: its ends take
//! the node there is there, or are attached to the line there as an end drawn by hand is, and
//! it goes through the ends of other lines that are on its reference. Two references that meet on the body
//! (the side and the armhole, under the arm) are lines that only pass within some mm of each
//! other: the curve of the armhole leaves its reference between its nodes, more or less from a
//! size to the next. Not tied, the side reached the armhole at a size and stopped short of it
//! at another, where the front and the back were then one piece.
//!
//! A line that ends **near** the reference, or on it at a slant, is a dart that points at it: the
//! line passes [`TIP_CLEAR_MM`] clear of its tip, on the far side of the dart. Through the tip, or
//! across the dart just before it, it would cut off the wedge between the two, 14 cm² beside the
//! side dart of a bodice: nobody can sew that.

use glam::Vec3A;
use mou_mesh::body::Side;
use mou_mesh::{PathPoint, SurfacePath, SurfacePoint, Topology};

use crate::edit::{Edit, EditError};
use crate::event::RejectReason;
use crate::lines::{Anchor, CurveId, Lines, NodeId, check_curve_shape, segments_meet};
use crate::refs::RefLineKey;
use crate::scene::{BodyScene, CurveScene, MirrorScene, anchor};

/// Spacing of the nodes of a traced reference, mm: the length of the stretch is divided in
/// equal steps of about this.
pub const TRACE_STEP_MM: f64 = 60.0;

/// Fewest nodes of a traced ring. The armhole is about 300 mm at size 38, five steps of 60
/// mm, and its underarm grows by half again up to size 54 while the rest grows less: the
/// line traced at 38 with five nodes leaves the reference by 13 mm at 54, with eight by
/// 7.6 mm, with ten by 3.8 mm, about what a line traced at 54 does (`tests/tool_edit.rs`).
pub const MIN_RING_NODES: usize = 10;

/// A point of a reference within this distance of a line is on it, mm.
pub const OVERLAP_MM: f64 = 4.0;

/// A traced reference overlaps a line when a stretch of it longer than this is on the line,
/// mm. A line that crosses the reference at 30° or more is on it for at most
/// `2 · OVERLAP_MM / sin 30° = 16 mm`.
pub const OVERLAP_RUN_MM: f64 = 30.0;

/// A traced line is tied to a node or a line within this distance, mm: how far the points of a
/// sketch may be from the reference a line of it traces (`engine::sketch::ON_LINE_MM`). The
/// side misses the traced armhole by up to 2.8 mm between the sizes 38 and 54.
pub const TRACE_REACH_MM: f32 = 5.0;

/// The end of a line within this of a reference is on it, mm: where the references of the body meet
/// the ends of the ones traced are on the others to the bit, at every size, while the points of the
/// golden darts are 2 to 6 mm off the bust.
const ON_REFERENCE_MM: f32 = 0.5;

/// A line that leaves the reference at more than this ends on it; at less, it is a dart beside it.
/// The references that meet do at 70° or more, the side darts at 12° to 28°.
const SQUARE_DEG: f32 = 45.0;

/// How far a traced line passes from the tip of a dart, mm: more than what it moves on the body from
/// a size to another beside a node of its own.
pub const TIP_CLEAR_MM: f32 = 3.0;

/// A node of a traced line nearer than this along it to one it is tied to gives way to it, mm:
/// two nodes that close would bend the line.
const TIE_CLEAR_MM: f64 = TRACE_STEP_MM / 4.0;

/// A node of a traced line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum TraceNode {
    /// A new one, on the reference.
    New(Anchor),
    /// One the document has.
    Old(NodeId),
    /// A new one on the curve, in its span `span`: the two are attached there.
    On {
        at: Anchor,
        curve: CurveId,
        span: u32,
    },
}

/// The nodes of a traced reference ([`plan_trace`]).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct TracePlan {
    /// The reference actually traced: the twin on the left of a reference of the right half,
    /// with the mirror on.
    pub key: RefLineKey,
    /// The nodes, in order along the reference.
    pub nodes: Vec<TraceNode>,
    /// A closed line: the last node runs back to the first.
    pub closed: bool,
    /// How far along the reference each of `nodes` is, mm.
    along: Vec<f64>,
    /// The stretch as a polyline (the first point again at the end of a ring) and its length.
    points: Vec<Vec3A>,
    total: f64,
}

/// The reference that [`plan_trace`] traces for `key`: with the mirror on, the twin on the
/// left of a reference of the right half, and `None` for the centre front and back (the
/// middle line). Also what the chip "Ricalca" names.
pub(crate) const fn traced_key(key: RefLineKey, mirror_on: bool) -> Option<RefLineKey> {
    if !mirror_on {
        return Some(key);
    }
    match key {
        RefLineKey::CenterFront | RefLineKey::CenterBack => None,
        _ => match key.on_the_left() {
            Some(left) => Some(left),
            None => Some(key),
        },
    }
}

/// The stretch of a reference that [`plan_trace`] traces, as points of its path: it depends
/// on the body asset and on the mirror only, not on the size.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TraceStretch {
    /// The reference actually traced ([`traced_key`]).
    pub key: RefLineKey,
    /// Indices of the points of its path, in order along it.
    pub run: Vec<usize>,
    /// The whole of a ring: the last point runs back to the first.
    pub closed: bool,
}

/// The stretch of the reference `key` that [`plan_trace`] traces; `mirror` while the mirror
/// is on. Allocates.
///
/// # Errors
/// As [`plan_trace`], except that a run along a line is not looked for here
/// ([`along_a_line`]): only the middle line with the mirror on is
/// [`RejectReason::OverlapsLine`].
pub(crate) fn trace_stretch(
    body: &BodyScene,
    mirror: Option<&MirrorScene>,
    key: RefLineKey,
) -> Result<TraceStretch, RejectReason> {
    let key = traced_key(key, mirror.is_some()).ok_or(RejectReason::OverlapsLine)?;
    let topo = body.topology();
    let path = body.ref_path(key).ok_or(RejectReason::InvalidCurve)?;
    let positions = body.ref_line(key).points;
    if path.points.len() < 2 || positions.len() != path.points.len() {
        return Err(RejectReason::InvalidCurve);
    }
    let (run, closed) = match mirror {
        Some(mirror) => left_run(mirror, topo, path).ok_or(RejectReason::RightSide)?,
        None => ((0..path.points.len()).collect(), path.closed),
    };
    Ok(TraceStretch { key, run, closed })
}

/// The points `run` of the reference `positions` (its [`BodyScene::ref_line`] now) into `out`,
/// the first again at the end of a `closed` stretch. Allocates only if `out` must grow.
pub(crate) fn stretch_points(
    positions: &[Vec3A],
    run: &[usize],
    closed: bool,
    out: &mut Vec<Vec3A>,
) {
    out.clear();
    out.extend(run.iter().filter_map(|&i| positions.get(i).copied()));
    if closed && let Some(&first) = run.first().and_then(|&i| positions.get(i)) {
        out.push(first);
    }
}

/// A box around a polyline grown by more than [`OVERLAP_MM`]: a point outside it is farther
/// than that from the polyline. Empty (`min > max`) for no points.
pub(crate) type LineBox = [Vec3A; 2];

/// The lines a reference may run along, in order: the curves of the document, then the two
/// halves of the middle line with the mirror on.
fn other_lines<'a>(
    curves: &'a CurveScene,
    mirror: Option<&'a MirrorScene>,
) -> impl Iterator<Item = &'a [Vec3A]> + Clone {
    let middle = mirror
        .into_iter()
        .flat_map(|m| (0..2).map(|i| m.polyline(i).points));
    curves
        .curves()
        .iter()
        .map(|c| c.polyline().points)
        .chain(middle)
}

/// The [`LineBox`] of every line [`along_a_line`] looks at, in its order, into `out`.
/// Allocates only if `out` must grow.
pub(crate) fn line_boxes(
    curves: &CurveScene,
    mirror: Option<&MirrorScene>,
    out: &mut Vec<LineBox>,
) {
    out.clear();
    out.extend(other_lines(curves, mirror).map(grown_box));
}

/// The box of `points` grown by a margin above [`OVERLAP_MM`] (the distances are `f32`).
pub(crate) fn grown_box(points: &[Vec3A]) -> LineBox {
    #[allow(clippy::cast_possible_truncation)]
    let margin = Vec3A::splat(OVERLAP_MM as f32 + 1.0);
    let (min, max) = points.iter().fold(
        (Vec3A::splat(f32::INFINITY), Vec3A::splat(f32::NEG_INFINITY)),
        |(min, max), &p| (min.min(p), max.max(p)),
    );
    [min - margin, max + margin]
}

fn in_box(p: Vec3A, b: &LineBox) -> bool {
    p.cmpge(b[0]).all() && p.cmple(b[1]).all()
}

pub(crate) fn boxes_meet(a: &LineBox, b: &LineBox) -> bool {
    a[0].cmple(b[1]).all() && b[0].cmple(a[1]).all()
}

/// Whether the stretch `points` of a reference runs along a line of the document (`curves`)
/// or, with the `mirror` on, along the middle line: more than [`OVERLAP_RUN_MM`] within
/// [`OVERLAP_MM`]. What makes [`plan_trace`] refuse a reference. `boxes` are the
/// [`line_boxes`] of the same curves and mirror: they only skip lines too far to count.
/// Allocates nothing.
pub(crate) fn along_a_line(
    points: &[Vec3A],
    curves: &CurveScene,
    mirror: Option<&MirrorScene>,
    boxes: &[LineBox],
) -> bool {
    let stretch = grown_box(points);
    let others = other_lines(curves, mirror)
        .zip(boxes)
        .filter(|&(_, b)| boxes_meet(b, &stretch));
    overlaps(points, &others)
}

/// Plans the trace of the reference `key` on `body` (see the [module docs](self)); `mirror`
/// while the mirror is on; `curves`, the lines of the document on the body now.
///
/// # Errors
/// [`RejectReason::OverlapsLine`] if the reference runs along a line, or is the middle line
/// with the mirror on; [`RejectReason::RightSide`] if, with the mirror on, nothing of it is
/// on the left half; [`RejectReason::InvalidCurve`] if the body has no such reference.
pub(crate) fn plan_trace(
    body: &BodyScene,
    mirror: Option<&MirrorScene>,
    curves: &CurveScene,
    key: RefLineKey,
) -> Result<TracePlan, RejectReason> {
    let TraceStretch { key, run, closed } = trace_stretch(body, mirror, key)?;
    let topo = body.topology();
    let path = body.ref_path(key).ok_or(RejectReason::InvalidCurve)?;
    let mut points = Vec::with_capacity(run.len() + 1);
    stretch_points(body.ref_line(key).points, &run, closed, &mut points);
    let mut boxes = Vec::new();
    line_boxes(curves, mirror, &mut boxes);
    if along_a_line(&points, curves, mirror, &boxes) {
        return Err(RejectReason::OverlapsLine);
    }

    let mut along = Vec::with_capacity(points.len());
    let mut total = 0.0_f64;
    along.push(0.0);
    for w in points.windows(2) {
        total += f64::from(w[0].distance(w[1]));
        along.push(total);
    }
    let min_spans = if closed { MIN_RING_NODES } else { 1 };
    // A reference is a few metres at most: far fewer than 2^32 steps.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let spans = ((total / TRACE_STEP_MM).round() as usize).max(min_spans);
    let last = if closed { spans - 1 } else { spans };
    let mut nodes = Vec::with_capacity(last + 1);
    let mut at = Vec::with_capacity(last + 1);
    for k in 0..=last {
        #[allow(clippy::cast_precision_loss)]
        let t = total * k as f64 / spans as f64;
        let point = if !closed && (k == 0 || k == last) {
            let end = if k == 0 { run[0] } else { run[run.len() - 1] };
            end_point(mirror, topo, path, end)
        } else {
            // The segment of the stretch that holds `t`, and where in it.
            let j = along
                .partition_point(|&a| a <= t)
                .saturating_sub(1)
                .min(along.len() - 2);
            let length = along[j + 1] - along[j];
            let s = if length > 0.0 {
                ((t - along[j]) / length).clamp(0.0, 1.0)
            } else {
                0.0
            };
            #[allow(clippy::cast_possible_truncation)]
            let s = s as f32;
            // Segment `run[j]` of the path runs from point `run[j]` to the next one, the
            // first for the closing segment of a ring.
            let segment = u32::try_from(run[j]).map_err(|_| RejectReason::InvalidCurve)?;
            mou_geodesic::point_on_path(path, topo, segment, s)
        };
        nodes.push(TraceNode::New(anchor(point)));
        at.push(t);
    }
    Ok(TracePlan {
        key,
        nodes,
        closed,
        along: at,
        points,
        total,
    })
}

/// Ties the line of `plan` to the lines of the document it meets (see the
/// [module docs](self)); `false` if it meets none. The ends on the middle line stay there, where
/// the lines of the two halves meet.
pub(crate) fn tie_trace(
    plan: &mut TracePlan,
    body: &BodyScene,
    mirror: Option<&MirrorScene>,
    lines: &Lines,
    curves: &CurveScene,
) -> bool {
    let topo = body.topology();
    let on_centre = |p: SurfacePoint| mirror.is_some_and(|m| m.side_of(topo, p).is_none());
    let place = |id: NodeId| {
        let point = body.surface_point(lines.node(id)?)?;
        (!on_centre(point)).then(|| point.position(topo, body.positions()))
    };
    let mut tied = false;

    // The ends: the nearest node, or else the nearest line.
    let last = plan.nodes.len().saturating_sub(1);
    for k in [0, last] {
        let TraceNode::New(at) = plan.nodes[k] else {
            continue;
        };
        let Some(point) = body.surface_point(at) else {
            continue;
        };
        if plan.closed || on_centre(point) {
            continue;
        }
        let end = point.position(topo, body.positions());
        if let Some(tie) = tie_of(end, place, topo, lines, curves)
            && !plan.nodes.contains(&tie)
        {
            plan.nodes[k] = tie;
            tied = true;
        }
    }

    // The ends of other lines on the way: through those on the reference, clear of the others.
    let reach = f64::from(TRACE_REACH_MM);
    let mut through: Vec<(f64, f32, NodeId, TraceNode)> = Vec::new();
    for curve in lines.curves().filter(|c| !c.is_closed()) {
        let ends = [curve.nodes.first(), curve.nodes.last()];
        for &id in ends.into_iter().flatten() {
            let Some(end) = place(id) else {
                continue;
            };
            let (t, dist) = nearest_along(end, &plan.points);
            let inside = plan.closed || (t > reach && t < plan.total - reach);
            if dist > TRACE_REACH_MM || !inside || plan.nodes.contains(&TraceNode::Old(id)) {
                continue;
            }
            let from_end = curves.get(curve.id).map(|c| c.polyline().points);
            let Some(line) = from_end.and_then(|points| leaves(points, end)) else {
                continue;
            };
            let along = direction_at(&plan.points, t);
            let square = line.dot(along).abs() < SQUARE_DEG.to_radians().cos();
            if square && dist <= ON_REFERENCE_MM {
                through.push((t, dist, id, TraceNode::Old(id)));
            } else if lines.curves().filter(|c| c.nodes.contains(&id)).count() == 1
                && let Some(past) = past_tip(end, line, along, &plan.points, t, body)
            {
                through.push((t, dist, id, TraceNode::New(past)));
            }
        }
    }
    // The nearest to the reference first: another as near as that along it is left out.
    through.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.2.cmp(&b.2)));
    let ring = plan.closed.then_some(plan.total);
    let apart = |a: f64, b: f64| {
        let d = (a - b).abs();
        ring.map_or(d, |total| d.min(total - d))
    };
    let tied_ends = plan.nodes.iter().zip(&plan.along);
    let mut kept: Vec<f64> = tied_ends
        .filter_map(|(node, &at)| (!matches!(node, TraceNode::New(_))).then_some(at))
        .collect();
    for (t, _, _, node) in through {
        if kept.iter().any(|&at| apart(at, t) < TIE_CLEAR_MM) {
            continue;
        }
        kept.push(t);
        let mut k = 0;
        while k < plan.nodes.len() {
            let end = !plan.closed && (k == 0 || k + 1 == plan.nodes.len());
            if !end && apart(plan.along[k], t) < TIE_CLEAR_MM {
                plan.nodes.remove(k);
                plan.along.remove(k);
            } else {
                k += 1;
            }
        }
        let k = plan.along.partition_point(|&a| a < t);
        plan.nodes.insert(k, node);
        plan.along.insert(k, t);
        tied = true;
    }
    tied
}

/// What the end of a traced line at `end` is tied to, within [`TRACE_REACH_MM`]: the nearest
/// node (`place` says where one is), or else the nearest line, at its nearest point.
fn tie_of(
    end: Vec3A,
    place: impl Fn(NodeId) -> Option<Vec3A>,
    topo: &Topology,
    lines: &Lines,
    curves: &CurveScene,
) -> Option<TraceNode> {
    let node = lines
        .node_ids()
        .iter()
        .filter(|&&id| lines.node_in_use(id))
        .filter_map(|&id| Some((place(id)?.distance(end), id)))
        .filter(|&(dist, _)| dist <= TRACE_REACH_MM)
        .min_by(|a, b| a.0.total_cmp(&b.0));
    if let Some((_, id)) = node {
        return Some(TraceNode::Old(id));
    }
    let mut best: Option<(f32, &crate::scene::curves::DerivedCurve, usize, f32)> = None;
    for curve in curves.curves().iter().filter(|c| c.error().is_none()) {
        for (k, w) in curve.polyline().points.windows(2).enumerate() {
            let (s, dist) = nearest_on_segment(end, w[0], w[1]);
            if dist <= best.map_or(TRACE_REACH_MM, |b| b.0) {
                best = Some((dist, curve, k, s));
            }
        }
    }
    let (_, curve, segment, s) = best?;
    let segment = u32::try_from(segment).ok()?;
    let path = curve.path();
    Some(TraceNode::On {
        at: anchor(mou_geodesic::point_on_path(&path.path, topo, segment, s)),
        curve: curve.id(),
        span: mou_geodesic::span_of_segment(&path.node_index, segment),
    })
}

/// The way the line `points` leaves its end at `end`, over its first [`TIE_CLEAR_MM`].
fn leaves(points: &[Vec3A], end: Vec3A) -> Option<Vec3A> {
    let (&first, &last) = (points.first()?, points.last()?);
    let far = |p: &&Vec3A| f64::from(p.distance(end)) >= TIE_CLEAR_MM;
    let to = if first.distance(end) <= last.distance(end) {
        points.iter().find(far).unwrap_or(&last)
    } else {
        points.iter().rev().find(far).unwrap_or(&first)
    };
    (*to - end).try_normalize()
}

/// The way the polyline `points` goes `t` mm along it.
fn direction_at(points: &[Vec3A], t: f64) -> Vec3A {
    let mut before = 0.0_f64;
    let mut way = Vec3A::ZERO;
    for w in points.windows(2) {
        let step = w[1] - w[0];
        way = step.try_normalize().unwrap_or(way);
        before += f64::from(step.length());
        if before >= t {
            break;
        }
    }
    way
}

/// Where a line that goes `along` passes the tip `end` of a dart that leaves it towards `dart`:
/// [`TIP_CLEAR_MM`] beyond it. `None` if the polyline `points`, `t` mm along it, is that clear of it
/// already.
fn past_tip(
    end: Vec3A,
    dart: Vec3A,
    along: Vec3A,
    points: &[Vec3A],
    t: f64,
    body: &BodyScene,
) -> Option<Anchor> {
    let away = -(dart - along * dart.dot(along)).try_normalize()?;
    let clear = (point_at(points, t) - end).dot(away);
    if clear >= TIP_CLEAR_MM {
        return None;
    }
    let hit = body.bvh().closest_point(
        body.topology(),
        body.positions(),
        end + away * TIP_CLEAR_MM,
        f32::INFINITY,
        |_| true,
    )?;
    Some(anchor(hit.point))
}

/// The point `t` mm along the polyline `points`.
fn point_at(points: &[Vec3A], t: f64) -> Vec3A {
    let mut before = 0.0_f64;
    for w in points.windows(2) {
        let length = f64::from(w[0].distance(w[1]));
        if before + length >= t && length > 0.0 {
            #[expect(clippy::cast_possible_truncation, reason = "a part of a segment")]
            return w[0].lerp(w[1], ((t - before) / length) as f32);
        }
        before += length;
    }
    points.last().copied().unwrap_or(Vec3A::ZERO)
}

/// How far along the polyline `points` its nearest point to `p` is, and how far `p` is from it.
fn nearest_along(p: Vec3A, points: &[Vec3A]) -> (f64, f32) {
    let mut best = (0.0, f32::INFINITY);
    let mut before = 0.0_f64;
    for w in points.windows(2) {
        let length = f64::from(w[0].distance(w[1]));
        let (s, dist) = nearest_on_segment(p, w[0], w[1]);
        if dist < best.1 {
            best = (before + f64::from(s) * length, dist);
        }
        before += length;
    }
    best
}

/// The point `index` of `path` as a node: on the middle line to the bit if it is on it and
/// the mirror is on.
pub(crate) fn end_point(
    mirror: Option<&MirrorScene>,
    topo: &Topology,
    path: &SurfacePath,
    index: usize,
) -> SurfacePoint {
    let p = path.points[index];
    mirror
        .and_then(|m| centre_point(m, topo, &p))
        .unwrap_or_else(|| {
            // The start of the segment from the point, or the end of the last one for the
            // last point of an open path.
            let n = path.points.len();
            let (segment, s) = if !path.closed && index + 1 >= n {
                (n.saturating_sub(2), 1.0)
            } else {
                (index, 0.0)
            };
            mou_geodesic::point_on_path(path, topo, u32::try_from(segment).unwrap_or(0), s)
        })
}

/// The point of the middle line at the path point `p`, to the bit; `None` if `p` is not on
/// the middle line.
fn centre_point(mirror: &MirrorScene, topo: &Topology, p: &PathPoint) -> Option<SurfacePoint> {
    for (centre, path) in mirror.centre_paths().iter().enumerate() {
        for (segment, pair) in path.points.windows(2).enumerate() {
            let (PathPoint::Vertex(from), PathPoint::Vertex(to)) = (pair[0], pair[1]) else {
                continue;
            };
            let along = match *p {
                PathPoint::Vertex(v) if v == from => 0.0,
                PathPoint::Vertex(v) if v == to => 1.0,
                PathPoint::Edge { edge, t } => {
                    let ends = topo.edge_vertices(edge);
                    if ends == [from, to] {
                        t
                    } else if ends == [to, from] {
                        1.0 - t
                    } else {
                        continue;
                    }
                }
                _ => continue,
            };
            let segment = u32::try_from(segment).ok()?;
            #[allow(clippy::cast_possible_truncation)]
            return mirror.centre_point(topo, centre, segment, along as f32);
        }
    }
    None
}

/// The stretch of `path` on the left half of the body, as indices of its points in order,
/// and whether it is the whole of a ring: the whole path if it is all on the left;
/// otherwise the longest run of points on the left, with the points of the middle line
/// that bound it. `None` if no point is on the left.
fn left_run(
    mirror: &MirrorScene,
    topo: &Topology,
    path: &SurfacePath,
) -> Option<(Vec<usize>, bool)> {
    let n = path.points.len();
    let sides: Vec<Option<Side>> = path
        .points
        .iter()
        .map(|p| mirror.path_side(topo, p))
        .collect();
    let left = |i: usize| sides[i] == Some(Side::Left);
    if (0..n).all(left) {
        return Some(((0..n).collect(), path.closed));
    }
    // Walk from a point that is not on the left, around the ring or along the line.
    let start = if path.closed {
        (0..n).find(|&i| !left(i))?
    } else {
        0
    };
    let order: Vec<usize> = (0..n).map(|k| (start + k) % n).collect();
    let mut best: Option<(usize, usize)> = None;
    let mut k = 0;
    while k < n {
        if !left(order[k]) {
            k += 1;
            continue;
        }
        let from = k;
        while k < n && left(order[k]) {
            k += 1;
        }
        if best.is_none_or(|(a, b)| k - from > b - a) {
            best = Some((from, k));
        }
    }
    let (from, to) = best?;
    let mut run = Vec::with_capacity(to - from + 2);
    let before = if from > 0 {
        Some(order[from - 1])
    } else if path.closed {
        Some(order[n - 1])
    } else {
        None
    };
    let after = if to < n {
        Some(order[to])
    } else if path.closed {
        Some(order[0])
    } else {
        None
    };
    if let Some(i) = before.filter(|&i| sides[i].is_none()) {
        run.push(i);
    }
    run.extend_from_slice(&order[from..to]);
    if let Some(i) = after.filter(|&i| sides[i].is_none()) {
        run.push(i);
    }
    Some((run, false))
}

/// `true` if a stretch of the polyline `points` longer than [`OVERLAP_RUN_MM`] is within
/// [`OVERLAP_MM`] of one of the polylines `others`, each with its [`LineBox`].
pub(crate) fn overlaps<'a>(
    points: &[Vec3A],
    others: &(impl Iterator<Item = (&'a [Vec3A], &'a LineBox)> + Clone),
) -> bool {
    let near = |p: Vec3A| {
        others.clone().any(|(line, b)| {
            in_box(p, b)
                && match line.len() {
                    0 => false,
                    1 => f64::from(p.distance(line[0])) <= OVERLAP_MM,
                    _ => line
                        .windows(2)
                        .any(|w| f64::from(segment_distance(p, w[0], w[1])) <= OVERLAP_MM),
                }
        })
    };
    let mut run = 0.0_f64;
    let mut was_near = points.first().is_some_and(|&p| near(p));
    for w in points.windows(2) {
        let now = near(w[1]);
        if was_near && now {
            run += f64::from(w[0].distance(w[1]));
            if run > OVERLAP_RUN_MM {
                return true;
            }
        } else {
            run = 0.0;
        }
        was_near = now;
    }
    false
}

/// Distance from `p` to the segment `a`–`b`, mm.
fn segment_distance(p: Vec3A, a: Vec3A, b: Vec3A) -> f32 {
    nearest_on_segment(p, a, b).1
}

/// Where on the segment `a`–`b` its nearest point to `p` is, 0 to 1, and how far, mm.
fn nearest_on_segment(p: Vec3A, a: Vec3A, b: Vec3A) -> (f32, f32) {
    let ab = b - a;
    let len2 = ab.length_squared();
    let t = if len2 > 0.0 {
        ((p - a).dot(ab) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (t, (a + ab * t).distance(p))
}

/// The edits of a [`TracePlan`]: the nodes it adds, with the ids `new` in order (one per node of
/// the plan is enough), the lines it is attached to, then the smooth line `curve` through its
/// nodes, closed for a ring.
///
/// # Errors
/// [`EditError::UnknownId`] if a line it is attached to does not exist;
/// [`EditError::InvalidCurve`] if a line would break its shape, or two segments would join the
/// same two nodes.
pub(crate) fn trace_edits(
    lines: &Lines,
    plan: &TracePlan,
    new: &[NodeId],
    curve: CurveId,
) -> Result<Vec<Edit>, EditError> {
    let mut edits = Vec::with_capacity(plan.nodes.len() + 3);
    let mut list = Vec::with_capacity(plan.nodes.len() + 1);
    let mut on: Vec<(CurveId, u32, NodeId)> = Vec::new();
    for (&node, &id) in plan.nodes.iter().zip(new) {
        match node {
            TraceNode::Old(id) => {
                list.push(id);
                continue;
            }
            TraceNode::New(at) => edits.push(Edit::AddNode { id, at }),
            TraceNode::On { at, curve, span } => {
                edits.push(Edit::AddNode { id, at });
                on.push((curve, span, id));
            }
        }
        list.push(id);
    }
    if plan.closed
        && let Some(&first) = list.first()
    {
        list.push(first);
    }
    check_curve_shape(&list)?;
    // Both ends on one line: the later span first, which leaves the other where it is.
    on.sort_by_key(|&(curve, span, _)| (curve, std::cmp::Reverse(span)));
    let mut attached: Vec<Edit> = Vec::new();
    let mut k = 0;
    while let Some(&(id, ..)) = on.get(k) {
        let mut nodes = lines.curve(id).ok_or(EditError::UnknownId)?.nodes.to_vec();
        let mut before = None;
        while let Some(&(_, span, node)) = on.get(k).filter(|o| o.0 == id) {
            // Two nodes in one span: which comes first is not known here.
            if before == Some(span) {
                return Err(EditError::InvalidCurve);
            }
            before = Some(span);
            nodes = insert_in_span(&nodes, span, node);
            k += 1;
        }
        check_curve_shape(&nodes)?;
        attached.push(Edit::SetCurveNodes { id, nodes });
    }
    check_shared_segments(lines, &attached)?;
    edits.append(&mut attached);
    edits.push(Edit::AddCurve {
        id: curve,
        kind: crate::lines::CurveKind::Spline,
        nodes: list,
    });
    Ok(edits)
}

/// `nodes` with `node` inserted in span `span` (between nodes `span` and `span + 1`; in a
/// closed curve the last span runs back to the first node). A span past the end is the last.
pub(crate) fn insert_in_span(nodes: &[NodeId], span: u32, node: NodeId) -> Vec<NodeId> {
    let last_span = nodes.len().saturating_sub(2);
    let at = usize::try_from(span).map_or(last_span, |k| k.min(last_span)) + 1;
    let mut out = Vec::with_capacity(nodes.len() + 1);
    out.extend_from_slice(&nodes[..at.min(nodes.len())]);
    out.push(node);
    out.extend_from_slice(&nodes[at.min(nodes.len())..]);
    out
}

/// `nodes` with every `from` replaced by `into`.
///
/// # Errors
/// [`EditError::InvalidCurve`] if the result breaks the shape of a curve: `into` next to
/// `from`, `into` elsewhere in the curve (other than closing it), or a closed curve of fewer
/// than three distinct nodes.
pub(crate) fn replace_node(
    nodes: &[NodeId],
    from: NodeId,
    into: NodeId,
) -> Result<Vec<NodeId>, EditError> {
    let out: Vec<NodeId> = nodes
        .iter()
        .map(|&n| if n == from { into } else { n })
        .collect();
    check_curve_shape(&out)?;
    Ok(out)
}

/// `nodes` without `node`; `None` if fewer than two nodes would be left (the curve goes). A
/// closed curve stays closed with three distinct nodes or more, and opens with two.
pub(crate) fn without_node(nodes: &[NodeId], node: NodeId) -> Option<Vec<NodeId>> {
    let closed = nodes.len() >= 2 && nodes.first() == nodes.last();
    let distinct = if closed {
        &nodes[..nodes.len() - 1]
    } else {
        nodes
    };
    let mut out: Vec<NodeId> = distinct.iter().copied().filter(|&n| n != node).collect();
    if out.len() < 2 {
        return None;
    }
    if closed && out.len() >= 3 {
        out.push(out[0]);
    }
    Some(out)
}

/// Bends `curve` with a new node `id` at `at`, in span `span` of the curve.
///
/// # Errors
/// [`EditError::UnknownId`] if the curve does not exist; [`EditError::IdInUse`] if `id` does.
pub(crate) fn bend(
    lines: &Lines,
    curve: CurveId,
    span: u32,
    id: NodeId,
    at: Anchor,
) -> Result<[Edit; 2], EditError> {
    let c = lines.curve(curve).ok_or(EditError::UnknownId)?;
    if lines.node(id).is_some() {
        return Err(EditError::IdInUse);
    }
    Ok([
        Edit::AddNode { id, at },
        Edit::SetCurveNodes {
            id: curve,
            nodes: insert_in_span(c.nodes, span, id),
        },
    ])
}

/// Attaches `node` to `curve` at `at`, in span `span` of the curve: a junction.
///
/// # Errors
/// [`EditError::UnknownId`] if either does not exist; [`EditError::InvalidCurve`] if the curve
/// already goes through the node, or another curve already joins the node to a neighbour it
/// gets in the span.
pub(crate) fn attach(
    lines: &Lines,
    node: NodeId,
    at: Anchor,
    curve: CurveId,
    span: u32,
) -> Result<[Edit; 2], EditError> {
    let c = lines.curve(curve).ok_or(EditError::UnknownId)?;
    lines.node(node).ok_or(EditError::UnknownId)?;
    if c.nodes.contains(&node) {
        return Err(EditError::InvalidCurve);
    }
    let edits = [
        Edit::MoveNode { id: node, at },
        Edit::SetCurveNodes {
            id: curve,
            nodes: insert_in_span(c.nodes, span, node),
        },
    ];
    check_shared_segments(lines, &edits)?;
    Ok(edits)
}

/// Joins `from` into `into`: every curve through `from` goes through `into` instead, and
/// `from` is removed. See the [module docs](self) for closing a curve.
///
/// # Errors
/// [`EditError::UnknownId`] if either node does not exist, [`EditError::InvalidCurve`] if
/// they are the same, a curve would break its shape (see [`replace_node`]), or two segments
/// would join the same two nodes (a line ending where another line already runs between the
/// same nodes).
pub(crate) fn join(lines: &Lines, from: NodeId, into: NodeId) -> Result<Vec<Edit>, EditError> {
    lines.node(from).ok_or(EditError::UnknownId)?;
    lines.node(into).ok_or(EditError::UnknownId)?;
    if from == into {
        return Err(EditError::InvalidCurve);
    }
    let mut edits = Vec::new();
    for c in lines.curves_using(from) {
        edits.push(Edit::SetCurveNodes {
            id: c.id,
            nodes: replace_node(c.nodes, from, into)?,
        });
    }
    check_shared_segments(lines, &edits)?;
    edits.push(Edit::RemoveNode { id: from });
    Ok(edits)
}

/// Checks that the node lists a plan sets leave no two segments between the same two nodes,
/// in either direction: against the curves the plan leaves alone and against each other. The
/// curves the plan sets or removes are compared with their new lists only.
///
/// # Errors
/// [`EditError::InvalidCurve`] if two segments would join the same two nodes.
pub(crate) fn check_shared_segments(lines: &Lines, edits: &[Edit]) -> Result<(), EditError> {
    let touched = |id: CurveId| {
        edits.iter().any(|e| {
            matches!(*e, Edit::SetCurveNodes { id: c, .. } | Edit::RemoveCurve { id: c } if c == id)
        })
    };
    let ids = lines.curve_ids();
    for (k, edit) in edits.iter().enumerate() {
        let Edit::SetCurveNodes { nodes, .. } = edit else {
            continue;
        };
        let later = edits[k + 1..].iter().any(|e| match e {
            Edit::SetCurveNodes { nodes: other, .. } => segments_meet(nodes, other),
            _ => false,
        });
        if later || lines.shares_a_segment(nodes, |j| !touched(ids[j])) {
            return Err(EditError::InvalidCurve);
        }
    }
    Ok(())
}

/// Deletes `curve` and the nodes no other curve uses.
///
/// # Errors
/// [`EditError::UnknownId`] if the curve does not exist.
pub(crate) fn delete_curve(lines: &Lines, curve: CurveId) -> Result<Vec<Edit>, EditError> {
    let c = lines.curve(curve).ok_or(EditError::UnknownId)?;
    let mut edits = vec![Edit::RemoveCurve { id: curve }];
    let removed = [curve];
    for &n in &c.nodes[..c.distinct_nodes()] {
        push_if_alone(&mut edits, lines, n, &removed);
    }
    Ok(edits)
}

/// Deletes `node`: every curve through it goes without it, and a curve left with fewer than
/// two nodes is deleted, with the nodes no other curve uses.
///
/// # Errors
/// [`EditError::UnknownId`] if the node does not exist; [`EditError::InvalidCurve`] if a curve
/// without it would run between two nodes another curve already joins.
pub(crate) fn delete_node(lines: &Lines, node: NodeId) -> Result<Vec<Edit>, EditError> {
    lines.node(node).ok_or(EditError::UnknownId)?;
    let mut edits = Vec::new();
    let mut removed: Vec<CurveId> = Vec::new();
    for c in lines.curves_using(node) {
        if let Some(nodes) = without_node(c.nodes, node) {
            edits.push(Edit::SetCurveNodes { id: c.id, nodes });
        } else {
            edits.push(Edit::RemoveCurve { id: c.id });
            removed.push(c.id);
        }
    }
    check_shared_segments(lines, &edits)?;
    for &id in &removed {
        if let Some(c) = lines.curve(id) {
            for &n in &c.nodes[..c.distinct_nodes()] {
                if n != node {
                    push_if_alone(&mut edits, lines, n, &removed);
                }
            }
        }
    }
    edits.push(Edit::RemoveNode { id: node });
    Ok(edits)
}

/// Pushes `RemoveNode` of `node` if every curve through it is in `removed`, once.
fn push_if_alone(edits: &mut Vec<Edit>, lines: &Lines, node: NodeId, removed: &[CurveId]) {
    let alone = lines.curves_using(node).all(|c| removed.contains(&c.id));
    let listed = edits
        .iter()
        .any(|e| matches!(*e, Edit::RemoveNode { id } if id == node));
    if alone && !listed {
        edits.push(Edit::RemoveNode { id: node });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc::Document;
    use crate::lines::CurveKind;

    fn ids(list: &[u32]) -> Vec<NodeId> {
        list.iter().map(|&n| NodeId(n)).collect()
    }

    const AT: Anchor = Anchor {
        face: 0,
        u: 0.25,
        v: 0.25,
    };

    /// A document with nodes 0..`nodes` and the given curves.
    fn doc(nodes: u32, curves: &[&[u32]]) -> Document {
        let mut doc = Document::default();
        for id in 0..nodes {
            doc.apply(&Edit::AddNode {
                id: NodeId(id),
                at: AT,
            })
            .expect("a node");
        }
        for (k, list) in curves.iter().enumerate() {
            let id = CurveId(u32::try_from(k).expect("few curves"));
            doc.apply(&Edit::AddCurve {
                id,
                kind: CurveKind::Spline,
                nodes: ids(list),
            })
            .expect("a curve");
        }
        doc
    }

    /// Applies `edits` in order; the result keeps every invariant.
    fn apply(doc: &mut Document, edits: &[Edit]) {
        for edit in edits {
            doc.apply(edit).expect("a valid edit");
        }
        doc.lines.check_invariants().expect("invariants");
    }

    fn nodes_of(doc: &Document, curve: u32) -> Vec<NodeId> {
        doc.lines
            .curve(CurveId(curve))
            .expect("the curve")
            .nodes
            .to_vec()
    }

    #[test]
    fn insertion_in_a_span() {
        assert_eq!(insert_in_span(&ids(&[0, 1]), 0, NodeId(9)), ids(&[0, 9, 1]));
        assert_eq!(
            insert_in_span(&ids(&[0, 1, 2]), 1, NodeId(9)),
            ids(&[0, 1, 9, 2])
        );
        // Past the end: the last span.
        assert_eq!(
            insert_in_span(&ids(&[0, 1, 2]), 7, NodeId(9)),
            ids(&[0, 1, 9, 2])
        );
        // The closing span of a closed curve.
        assert_eq!(
            insert_in_span(&ids(&[0, 1, 2, 0]), 2, NodeId(9)),
            ids(&[0, 1, 2, 9, 0])
        );
    }

    #[test]
    fn replacing_a_node() {
        assert_eq!(
            replace_node(&ids(&[0, 1]), NodeId(1), NodeId(5)),
            Ok(ids(&[0, 5]))
        );
        // The ends of an open curve: it closes, from either side.
        assert_eq!(
            replace_node(&ids(&[0, 1, 2, 3]), NodeId(3), NodeId(0)),
            Ok(ids(&[0, 1, 2, 0]))
        );
        assert_eq!(
            replace_node(&ids(&[0, 1, 2, 3]), NodeId(0), NodeId(3)),
            Ok(ids(&[3, 1, 2, 3]))
        );
        // Too few to close, neighbours, a node in the middle twice.
        let invalid = Err(EditError::InvalidCurve);
        assert_eq!(
            replace_node(&ids(&[0, 1, 2]), NodeId(2), NodeId(0)),
            invalid
        );
        assert_eq!(
            replace_node(&ids(&[0, 1, 2]), NodeId(0), NodeId(1)),
            invalid
        );
        assert_eq!(
            replace_node(&ids(&[0, 1, 2, 3]), NodeId(0), NodeId(2)),
            invalid
        );
    }

    #[test]
    fn removing_a_node_from_a_list() {
        assert_eq!(
            without_node(&ids(&[0, 1, 2]), NodeId(1)),
            Some(ids(&[0, 2]))
        );
        assert_eq!(without_node(&ids(&[0, 1]), NodeId(1)), None);
        assert_eq!(
            without_node(&ids(&[0, 1, 2, 3, 0]), NodeId(0)),
            Some(ids(&[1, 2, 3, 1]))
        );
        assert_eq!(
            without_node(&ids(&[0, 1, 2, 3, 0]), NodeId(2)),
            Some(ids(&[0, 1, 3, 0]))
        );
        // Two left: the loop opens.
        assert_eq!(
            without_node(&ids(&[0, 1, 2, 0]), NodeId(1)),
            Some(ids(&[0, 2]))
        );
    }

    #[test]
    fn bending_and_attaching() {
        let mut d = doc(3, &[&[0, 1]]);
        let edits = bend(&d.lines, CurveId(0), 0, NodeId(7), AT).expect("a bend");
        apply(&mut d, &edits);
        assert_eq!(nodes_of(&d, 0), ids(&[0, 7, 1]));
        assert_eq!(
            bend(&d.lines, CurveId(0), 0, NodeId(7), AT),
            Err(EditError::IdInUse)
        );
        assert_eq!(
            bend(&d.lines, CurveId(4), 0, NodeId(8), AT),
            Err(EditError::UnknownId)
        );

        let edits = attach(&d.lines, NodeId(2), AT, CurveId(0), 1).expect("an attach");
        apply(&mut d, &edits);
        assert_eq!(nodes_of(&d, 0), ids(&[0, 7, 2, 1]));
        assert_eq!(
            attach(&d.lines, NodeId(2), AT, CurveId(0), 0),
            Err(EditError::InvalidCurve),
            "already on it"
        );
    }

    #[test]
    fn joining_nodes() {
        // Two curves meeting: 1 joins into 2.
        let mut d = doc(4, &[&[0, 1], &[2, 3]]);
        let edits = join(&d.lines, NodeId(1), NodeId(2)).expect("a join");
        apply(&mut d, &edits);
        assert_eq!(nodes_of(&d, 0), ids(&[0, 2]));
        assert!(d.lines.node(NodeId(1)).is_none());

        // The last node onto the first closes the curve.
        let mut d = doc(4, &[&[0, 1, 2, 3]]);
        let edits = join(&d.lines, NodeId(3), NodeId(0)).expect("closing");
        apply(&mut d, &edits);
        assert_eq!(nodes_of(&d, 0), ids(&[0, 1, 2, 0]));
        assert!(d.lines.node(NodeId(3)).is_none());

        let d = doc(3, &[&[0, 1, 2]]);
        assert_eq!(
            join(&d.lines, NodeId(0), NodeId(1)),
            Err(EditError::InvalidCurve),
            "neighbours"
        );
        assert_eq!(
            join(&d.lines, NodeId(0), NodeId(0)),
            Err(EditError::InvalidCurve)
        );
        assert_eq!(
            join(&d.lines, NodeId(0), NodeId(9)),
            Err(EditError::UnknownId)
        );
    }

    #[test]
    fn plans_that_double_a_segment_are_refused() {
        let invalid = Some(EditError::InvalidCurve);
        // Review M1-1, M1: C0 = [0, 1], C1 = [2, 1]; 2 onto 0 makes C1 = [0, 1].
        let d = doc(3, &[&[0, 1], &[2, 1]]);
        assert_eq!(join(&d.lines, NodeId(2), NodeId(0)).err(), invalid);
        // Either direction: C1 = [1, 2] would become [1, 0].
        let d = doc(3, &[&[0, 1], &[1, 2]]);
        assert_eq!(join(&d.lines, NodeId(2), NodeId(0)).err(), invalid);
        // Two curves through the joined node, each fine alone, doubling each other.
        let d = doc(5, &[&[3, 0, 4], &[3, 2, 4]]);
        assert_eq!(join(&d.lines, NodeId(2), NodeId(0)).err(), invalid);
        // A segment the plan rewrites does not count: the closing join of [0, 1, 2, 3].
        let d = doc(4, &[&[0, 1, 2, 3]]);
        assert!(join(&d.lines, NodeId(3), NodeId(0)).is_ok());

        // Attach: node 2 between 0 and 1, where a curve already joins 2 and 1.
        let d = doc(3, &[&[0, 1], &[2, 1]]);
        assert_eq!(
            attach(&d.lines, NodeId(2), AT, CurveId(0), 0).err(),
            invalid
        );
        let d = doc(4, &[&[0, 1], &[2, 3]]);
        assert!(attach(&d.lines, NodeId(2), AT, CurveId(0), 0).is_ok());

        // Delete: [0, 1, 2] without 1 would run over [0, 2].
        let d = doc(3, &[&[0, 1, 2], &[2, 0]]);
        assert_eq!(delete_node(&d.lines, NodeId(1)).err(), invalid);
        assert!(delete_node(&d.lines, NodeId(0)).is_ok());
    }

    #[test]
    fn deleting_a_curve_keeps_shared_nodes() {
        let mut d = doc(4, &[&[0, 1, 2], &[2, 3]]);
        let edits = delete_curve(&d.lines, CurveId(0)).expect("a delete");
        apply(&mut d, &edits);
        assert_eq!(d.lines.node_ids(), &ids(&[2, 3])[..]);
        assert_eq!(d.lines.curve_count(), 1);

        let mut d = doc(3, &[&[0, 1, 2, 0]]);
        let edits = delete_curve(&d.lines, CurveId(0)).expect("a closed one");
        apply(&mut d, &edits);
        assert!(d.lines.is_empty());
    }

    #[test]
    fn deleting_a_node() {
        // Out of a curve of three, and out of a curve of two, which goes with its other node;
        // the node shared with a third curve stays.
        let mut d = doc(6, &[&[0, 1, 2], &[1, 3], &[3, 4, 5]]);
        let edits = delete_node(&d.lines, NodeId(1)).expect("a delete");
        apply(&mut d, &edits);
        assert_eq!(nodes_of(&d, 0), ids(&[0, 2]));
        assert!(d.lines.curve(CurveId(1)).is_none());
        assert_eq!(d.lines.node_ids(), &ids(&[0, 2, 3, 4, 5])[..]);

        let mut d = doc(2, &[&[0, 1]]);
        let edits = delete_node(&d.lines, NodeId(0)).expect("the last curve");
        apply(&mut d, &edits);
        assert!(d.lines.is_empty());
    }
}
