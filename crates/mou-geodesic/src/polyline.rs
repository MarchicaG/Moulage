//! Queries on polylines, for snapping the pointer to a line.
//!
//! - [`nearest_to_ray`]: the point of a polyline closest to a pick ray, in
//!   3D. A pick that misses the surface still has to find the line the user
//!   is pointing at, so the measure is the distance between the ray and the
//!   line, not a hit on the mesh.
//! - [`point_on_path`]: a [`SurfacePoint`] at a given place of a segment of a
//!   [`SurfacePath`], the anchor that snapping stores.
//! - [`span_of_segment`]: between which nodes of a curve a segment falls.
//!
//! No query allocates.

use glam::{DVec3, Vec3A};
use mou_math::Ray;
use mou_mesh::{PathPoint, SurfacePath, SurfacePoint, Topology, VertexId};

/// Where a polyline is closest to a ray.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PolylineHit {
    /// Index of the segment: it runs from point `segment` to point
    /// `segment + 1`, and in a closed polyline the last one back to point 0.
    pub segment: u32,
    /// Parameter along the segment, in `[0, 1]`.
    pub s: f32,
    /// Distance along the ray of its closest point, mm, never negative.
    pub ray_t: f32,
    /// Distance between the two closest points, mm.
    pub dist_mm: f32,
}

/// Squared length below which a segment counts as a point.
const DEGENERATE_SEGMENT_MM2: f64 = 1e-12;

/// Closest pair (segment point, ray point) for one segment, with the ray
/// restricted to `t >= 0`. Returns `(s, t, dist2)`.
///
/// Minimize `f(s, t) = |p0 + s d - o - t u|^2` over `s in [0, 1]`, `t >= 0`,
/// `|u| = 1`. With `w = p0 - o`, `a = d.d`, `b = d.u`, `dw = d.w`, `e = u.w`:
///
/// - for fixed `s` the best `t` is `max(0, e + s b)`;
/// - the function `g(s) = min_t f` is convex, piecewise quadratic and `C^1`,
///   so its minimum on `[0, 1]` is a stationary point of one of the two
///   pieces or an end. The piece with `t` free is stationary at
///   `s = (b e - dw) / (a - b^2)` (Ericson, *Real-Time Collision Detection*,
///   5.1.9, closest points of line and segment); the piece with `t = 0` at
///   `s = -dw / a`, the foot of the ray origin on the segment.
///
/// The four candidates (two stationary points clamped to `[0, 1]`, and the
/// two ends) are scored with their true distance and the best is kept. This
/// also covers parallel lines (`a - b^2 = 0`: the first candidate is skipped)
/// and a segment that is a point.
#[allow(clippy::many_single_char_names)]
fn closest_on_segment(p0: DVec3, p1: DVec3, o: DVec3, u: DVec3) -> (f64, f64, f64) {
    let d = p1 - p0;
    let w = p0 - o;
    let a = d.length_squared();
    let b = d.dot(u);
    let dw = d.dot(w);
    let e = u.dot(w);

    let score = |s: f64| {
        let t = (e + s * b).max(0.0);
        let diff = w + d * s - u * t;
        (s, t, diff.length_squared())
    };
    let mut best = score(0.0);
    let mut consider = |c: (f64, f64, f64)| {
        // Strict: the first candidate wins ties, and NaN never wins.
        if c.2 < best.2 || best.2.is_nan() {
            best = c;
        }
    };
    consider(score(1.0));
    if a > DEGENERATE_SEGMENT_MM2 {
        consider(score((-dw / a).clamp(0.0, 1.0)));
        let denom = a - b * b;
        // Relative test: `denom` is the squared area of the parallelogram
        // of `d` and `u`, which vanishes when they are parallel.
        if denom > 1e-12 * a {
            consider(score(((b * e - dw) / denom).clamp(0.0, 1.0)));
        }
    }
    best
}

/// The point of the polyline closest to `ray` (the half-line `t >= 0`).
///
/// `closed` adds the segment from the last point back to the first. `None`
/// for fewer than two points, a degenerate ray (zero direction) or when no
/// segment has finite coordinates. On a tie the lower segment wins. `O(n)`,
/// no allocation: the polylines of a document are a few hundred points.
#[allow(clippy::cast_possible_truncation, clippy::many_single_char_names)]
pub fn nearest_to_ray(points: &[Vec3A], closed: bool, ray: &Ray) -> Option<PolylineHit> {
    let n = points.len();
    if n < 2 || ray.dir == Vec3A::ZERO || !ray.dir.is_finite() || !ray.origin.is_finite() {
        return None;
    }
    let o = ray.origin.as_dvec3();
    let u = ray.dir.as_dvec3();
    let segments = if closed { n } else { n - 1 };
    let mut best: Option<(usize, f64, f64, f64)> = None;
    for i in 0..segments {
        let p0 = points[i].as_dvec3();
        let p1 = points[if i + 1 == n { 0 } else { i + 1 }].as_dvec3();
        let (s, t, d2) = closest_on_segment(p0, p1, o, u);
        // `!(d2 >= ..)` would let NaN through; this keeps it out.
        if d2 < best.map_or(f64::INFINITY, |b| b.3) {
            best = Some((i, s, t, d2));
        }
    }
    best.map(|(i, s, t, d2)| PolylineHit {
        segment: i as u32,
        s: s as f32,
        ray_t: t as f32,
        dist_mm: d2.sqrt() as f32,
    })
}

/// A point of `path` as a surface point, for anchoring.
///
/// `segment` runs from point `segment` to point `segment + 1` (the first for
/// the last segment of a closed path) and `s` goes from 0 to 1. Both ends of
/// a segment of a valid path share a face ([`PathPoint::common_face`]); the
/// segment is straight in that face, so the point is the linear
/// interpolation of the barycentric coordinates there. The result is
/// canonical: within `BARY_SNAP` of an edge or a vertex it snaps onto it,
/// which moves it by at most `4 * BARY_SNAP` of an edge length.
///
/// Total, never panics: `segment` is clamped to the last one, `s` to
/// `[0, 1]` (NaN counts as 0); a path with one point gives that point; an
/// empty path gives vertex 0; if the ends share no face (an invalid path)
/// the nearer end is returned.
#[allow(clippy::many_single_char_names, clippy::float_cmp)]
pub fn point_on_path(path: &SurfacePath, topo: &Topology, segment: u32, s: f32) -> SurfacePoint {
    let n = path.points.len();
    match n {
        0 => return SurfacePoint::at_vertex(topo, VertexId(0)),
        1 => return any_face_point(topo, &path.points[0]),
        _ => {}
    }
    let last = if path.closed { n - 1 } else { n - 2 };
    let i = (segment as usize).min(last);
    let a = &path.points[i];
    let b = &path.points[if i + 1 == n { 0 } else { i + 1 }];
    // Not `clamp`, which returns NaN for NaN.
    #[allow(clippy::manual_clamp)]
    let s = s.max(0.0).min(1.0);

    let Some(face) = PathPoint::common_face(topo, a, b) else {
        return any_face_point(topo, if s < 0.5 { a } else { b });
    };
    match (a.on_face(topo, face), b.on_face(topo, face)) {
        (Some(pa), Some(pb)) => {
            if s == 0.0 {
                return pa;
            }
            if s == 1.0 {
                return pb;
            }
            // In f64, so that only the final rounding to f32 is left.
            let s = f64::from(s);
            let lerp = |x: f32, y: f32| {
                #[allow(clippy::cast_possible_truncation)]
                let v = (f64::from(x) * (1.0 - s) + f64::from(y) * s) as f32;
                v
            };
            SurfacePoint {
                face,
                uv: [lerp(pa.uv[0], pb.uv[0]), lerp(pa.uv[1], pb.uv[1])],
            }
            .canonical()
        }
        _ => any_face_point(topo, a),
    }
}

/// Some surface point for `p`, in any of its faces.
fn any_face_point(topo: &Topology, p: &PathPoint) -> SurfacePoint {
    match *p {
        PathPoint::Vertex(v) => SurfacePoint::at_vertex(topo, v),
        PathPoint::Edge { edge, t } => {
            #[allow(clippy::cast_possible_truncation)]
            let t = t as f32;
            SurfacePoint::on_halfedge(edge.halfedge(), t)
        }
        PathPoint::Face(p) => p.canonical(),
    }
}

/// Between which nodes of a curve a segment falls: the span `k` that runs
/// from node `k` to node `k + 1`.
///
/// `node_index[k]` is the index in the path of node `k` (the field of
/// `CurvePath`: starts at 0, never decreases, equal for coincident nodes).
/// The answer is the last `k` with `node_index[k] <= segment`, so a segment
/// that starts at a node belongs to the span that starts there, and of
/// coincident nodes the last wins (the zero-length spans have no segments).
/// A segment at or after the last node, which happens on the closing
/// segment of a closed curve, gets the last index. Empty `node_index`, or a
/// segment before the first node: 0. `O(log n)`.
#[allow(clippy::cast_possible_truncation)]
pub fn span_of_segment(node_index: &[u32], segment: u32) -> u32 {
    node_index
        .partition_point(|&i| i <= segment)
        .saturating_sub(1) as u32
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::many_single_char_names,
        clippy::float_cmp,
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::chunks_exact_to_as_chunks
    )]
    use super::*;
    use mou_math::tol::{BARY_SNAP, LEN_EPS_MM};
    use mou_mesh::shapes::{self, GRID_CELL_MM};
    use proptest::prelude::*;

    fn v(x: f32, y: f32, z: f32) -> Vec3A {
        Vec3A::new(x, y, z)
    }

    /// Reference: sample every segment finely and the ray exactly (the ray
    /// point closest to a given point), keep the best.
    fn brute(points: &[Vec3A], closed: bool, ray: &Ray) -> f32 {
        let n = points.len();
        let segments = if closed { n } else { n - 1 };
        let mut best = f32::INFINITY;
        for i in 0..segments {
            let (a, b) = (points[i], points[(i + 1) % n]);
            for k in 0..=2000 {
                let p = a + (b - a) * (k as f32 / 2000.0);
                let t = ray.dir.dot(p - ray.origin).max(0.0);
                best = best.min(p.distance(ray.at(t)));
            }
        }
        best
    }

    #[test]
    fn ray_hits_the_middle_of_a_segment() {
        let pts = [v(-10.0, 0.0, 0.0), v(10.0, 0.0, 0.0)];
        let ray = Ray::new(v(2.0, 5.0, 7.0), v(0.0, 0.0, -1.0));
        let hit = nearest_to_ray(&pts, false, &ray).unwrap();
        assert_eq!(hit.segment, 0);
        assert!((hit.s - 0.6).abs() < 1e-6);
        assert!((hit.ray_t - 7.0).abs() < 1e-5);
        assert!((hit.dist_mm - 5.0).abs() < 1e-5);
    }

    #[test]
    fn ends_clamp_to_the_segment() {
        let pts = [v(0.0, 0.0, 0.0), v(10.0, 0.0, 0.0)];
        let past = Ray::new(v(20.0, 0.0, 5.0), v(0.0, 0.0, -1.0));
        let h = nearest_to_ray(&pts, false, &past).unwrap();
        assert_eq!((h.s, h.dist_mm), (1.0, 10.0));
        let before = Ray::new(v(-3.0, 4.0, 5.0), v(0.0, 0.0, -1.0));
        let h = nearest_to_ray(&pts, false, &before).unwrap();
        assert_eq!(h.s, 0.0);
        assert!((h.dist_mm - 5.0).abs() < 1e-5);
    }

    #[test]
    fn the_ray_is_a_half_line() {
        // The line is behind the origin: only t = 0 is allowed.
        let pts = [v(0.0, 0.0, 10.0), v(10.0, 0.0, 10.0)];
        let ray = Ray::new(v(5.0, 0.0, 0.0), v(0.0, 0.0, -1.0));
        let h = nearest_to_ray(&pts, false, &ray).unwrap();
        assert_eq!(h.ray_t, 0.0);
        assert!((h.dist_mm - 10.0).abs() < 1e-5);
        assert!((h.s - 0.5).abs() < 1e-6);
    }

    #[test]
    fn parallel_segment_and_point_segment() {
        let ray = Ray::new(v(0.0, 0.0, 0.0), v(1.0, 0.0, 0.0));
        let par = [v(2.0, 3.0, 0.0), v(8.0, 3.0, 0.0)];
        let h = nearest_to_ray(&par, false, &ray).unwrap();
        assert!((h.dist_mm - 3.0).abs() < 1e-6);
        let dot = [v(4.0, 0.0, 6.0), v(4.0, 0.0, 6.0)];
        let h = nearest_to_ray(&dot, false, &ray).unwrap();
        assert!((h.dist_mm - 6.0).abs() < 1e-6 && (h.ray_t - 4.0).abs() < 1e-6);
    }

    #[test]
    fn closed_polyline_has_the_closing_segment() {
        let pts = [v(0.0, 0.0, 0.0), v(10.0, 0.0, 0.0), v(10.0, 10.0, 0.0)];
        // Closest to the hypotenuse back to the first point.
        let ray = Ray::new(v(4.0, 4.0, 5.0), v(0.0, 0.0, -1.0));
        let closed = nearest_to_ray(&pts, true, &ray).unwrap();
        assert_eq!(closed.segment, 2);
        assert!(closed.dist_mm < 1e-5);
        let open = nearest_to_ray(&pts, false, &ray).unwrap();
        assert!(open.dist_mm > 2.0);
    }

    #[test]
    fn degenerate_inputs_give_none() {
        let ray = Ray::new(Vec3A::ZERO, Vec3A::X);
        assert!(nearest_to_ray(&[], false, &ray).is_none());
        assert!(nearest_to_ray(&[Vec3A::X], true, &ray).is_none());
        let zero = Ray::new(Vec3A::ZERO, Vec3A::ZERO);
        assert!(nearest_to_ray(&[Vec3A::X, Vec3A::Y], false, &zero).is_none());
        let nan = [v(f32::NAN, 0.0, 0.0), v(1.0, 1.0, 1.0)];
        assert!(nearest_to_ray(&nan, false, &ray).is_none());
        // A good segment next to a bad one is still found.
        let mixed = [v(f32::NAN, 0.0, 0.0), v(1.0, 1.0, 1.0), v(2.0, 1.0, 1.0)];
        assert_eq!(nearest_to_ray(&mixed, false, &ray).unwrap().segment, 1);
    }

    #[test]
    fn ties_go_to_the_lower_segment() {
        // The ray hits the shared point of two segments.
        let pts = [v(0.0, 0.0, 0.0), v(5.0, 0.0, 0.0), v(10.0, 0.0, 0.0)];
        let ray = Ray::new(v(5.0, 0.0, 3.0), v(0.0, 0.0, -1.0));
        let h = nearest_to_ray(&pts, false, &ray).unwrap();
        assert_eq!(h.segment, 0);
        assert_eq!(h.s, 1.0);
    }

    proptest! {
        #[test]
        fn matches_exhaustive_search(
            coords in prop::collection::vec(-50.0f32..50.0, 6..30),
            o in prop::array::uniform3(-80.0f32..80.0),
            d in prop::array::uniform3(-1.0f32..1.0),
            closed in any::<bool>(),
        ) {
            let pts: Vec<Vec3A> = coords.chunks_exact(3).map(|c| v(c[0], c[1], c[2])).collect();
            prop_assume!(pts.len() >= 2);
            let ray = Ray::new(Vec3A::from(o), Vec3A::from(d));
            prop_assume!(ray.dir != Vec3A::ZERO);
            let h = nearest_to_ray(&pts, closed, &ray).unwrap();
            let reference = brute(&pts, closed, &ray);
            // The sampled search can only be worse, by at most the sampling.
            prop_assert!(h.dist_mm <= reference + 1e-3, "{} vs {}", h.dist_mm, reference);
            prop_assert!(h.dist_mm >= reference - 0.2, "{} vs {}", h.dist_mm, reference);
            // The report is consistent with the points it names.
            let n = pts.len();
            let (a, b) = (pts[h.segment as usize], pts[(h.segment as usize + 1) % n]);
            let on_line = a + (b - a) * h.s;
            prop_assert!(h.ray_t >= 0.0 && (0.0..=1.0).contains(&h.s));
            prop_assert!((on_line.distance(ray.at(h.ray_t)) - h.dist_mm).abs() < 1e-2);
        }
    }

    // ---- point_on_path ----

    /// Grid, a path that crosses faces: vertex, edge point, face point.
    fn grid_path() -> (shapes::Shape, SurfacePath) {
        let shape = shapes::grid(4, 4);
        let topo = &shape.topology;
        let f = topo.outgoing(VertexId(0)).next().unwrap().face();
        let h = topo.halfedge(f, 0);
        let points = vec![
            PathPoint::Vertex(topo.origin(h)),
            PathPoint::from_surface_point(topo, SurfacePoint::on_halfedge(h, 0.5)),
            PathPoint::Vertex(topo.dest(h)),
        ];
        (
            shape,
            SurfacePath {
                points,
                closed: false,
            },
        )
    }

    /// Position error allowed by the snapping of the canonical form.
    const SNAP_MM: f64 = 4.0 * BARY_SNAP as f64 * GRID_CELL_MM as f64 * 1.5 + LEN_EPS_MM;

    #[test]
    fn point_on_path_hits_the_ends_exactly_and_lies_on_the_segment() {
        let (shape, path) = grid_path();
        let (topo, pos) = (&shape.topology, &shape.positions);
        path.validate(topo).unwrap();
        for seg in 0..2u32 {
            let a = path.points[seg as usize].position_f64(topo, pos);
            let b = path.points[seg as usize + 1].position_f64(topo, pos);
            for k in 0..=10 {
                let s = f64::from(k) / 10.0;
                let p = point_on_path(&path, topo, seg, s as f32);
                assert!(p.is_on(topo) && p.is_canonical());
                let q = p.position(topo, pos).as_dvec3();
                let want = a + (b - a) * s;
                assert!(
                    q.distance(want) <= SNAP_MM,
                    "seg {seg} s {s}: {q} vs {want}"
                );
            }
            let p0 = point_on_path(&path, topo, seg, 0.0);
            assert_eq!(
                PathPoint::from_surface_point(topo, p0).position_f64(topo, pos),
                a
            );
        }
    }

    #[test]
    fn point_on_path_on_closed_path_and_out_of_range_arguments() {
        let shape = shapes::grid(2, 2);
        let topo = &shape.topology;
        let f = topo.outgoing(VertexId(0)).next().unwrap().face();
        let [a, b, c] = topo.face_vertices(f);
        let path = SurfacePath {
            points: vec![
                PathPoint::Vertex(a),
                PathPoint::Vertex(b),
                PathPoint::Vertex(c),
            ],
            closed: true,
        };
        path.validate(topo).unwrap();
        // The closing segment runs from c back to a.
        let p = point_on_path(&path, topo, 2, 0.5);
        let q = p.position(topo, &shape.positions);
        let mid = (shape.positions[c.0 as usize] + shape.positions[a.0 as usize]) * 0.5;
        assert!(q.distance(mid) < 1e-3);
        // Clamping: segment beyond the last, s outside [0, 1], NaN.
        assert_eq!(point_on_path(&path, topo, 99, 0.5), p);
        assert_eq!(
            point_on_path(&path, topo, 2, 7.0),
            point_on_path(&path, topo, 2, 1.0)
        );
        assert_eq!(
            point_on_path(&path, topo, 2, f32::NAN),
            point_on_path(&path, topo, 2, 0.0)
        );
    }

    #[test]
    fn point_on_path_with_few_points() {
        let shape = shapes::grid(2, 2);
        let topo = &shape.topology;
        let empty = SurfacePath::default();
        assert!(point_on_path(&empty, topo, 0, 0.5).is_on(topo));
        let one = SurfacePath {
            points: vec![PathPoint::Vertex(VertexId(4))],
            closed: false,
        };
        let p = point_on_path(&one, topo, 3, 0.5);
        assert_eq!(p.position(topo, &shape.positions), shape.positions[4]);
        // Two points that share no face (invalid): still a point of the mesh.
        let bad = SurfacePath {
            points: vec![
                PathPoint::Vertex(VertexId(0)),
                PathPoint::Vertex(VertexId(8)),
            ],
            closed: false,
        };
        assert!(point_on_path(&bad, topo, 0, 0.7).is_on(topo));
    }

    #[test]
    fn point_on_path_between_two_points_on_one_edge() {
        // Both points on the same edge: the segment lies along the edge.
        let shape = shapes::grid(2, 2);
        let topo = &shape.topology;
        let h = topo.halfedge(topo.outgoing(VertexId(0)).next().unwrap().face(), 0);
        let mk = |s| PathPoint::from_surface_point(topo, SurfacePoint::on_halfedge(h, s));
        let path = SurfacePath {
            points: vec![mk(0.25), mk(0.75)],
            closed: false,
        };
        path.validate(topo).unwrap();
        let p = point_on_path(&path, topo, 0, 0.5);
        let want = mk(0.5).position_f64(topo, &shape.positions);
        assert!(p.position(topo, &shape.positions).as_dvec3().distance(want) <= SNAP_MM);
    }

    // ---- span_of_segment ----

    #[test]
    fn span_of_segment_cases() {
        let nodes = [0, 3, 3, 7, 10];
        assert_eq!(span_of_segment(&nodes, 0), 0);
        assert_eq!(span_of_segment(&nodes, 2), 0);
        // Coincident nodes: the last of them.
        assert_eq!(span_of_segment(&nodes, 3), 2);
        assert_eq!(span_of_segment(&nodes, 6), 2);
        assert_eq!(span_of_segment(&nodes, 7), 3);
        assert_eq!(span_of_segment(&nodes, 9), 3);
        // Closing segment of a closed curve: last node index = point count.
        assert_eq!(span_of_segment(&nodes, 10), 4);
        assert_eq!(span_of_segment(&[], 5), 0);
        assert_eq!(span_of_segment(&[4, 6], 1), 0);
        assert_eq!(span_of_segment(&[0], u32::MAX), 0);
    }

    proptest! {
        #[test]
        fn span_is_the_last_node_not_after_the_segment(
            gaps in prop::collection::vec(0u32..5, 1..12),
            seg in 0u32..60,
        ) {
            let mut idx = vec![0u32];
            for g in gaps { idx.push(idx.last().unwrap() + g); }
            let k = span_of_segment(&idx, seg) as usize;
            prop_assert!(idx[k] <= seg);
            prop_assert!(idx[k + 1..].iter().all(|&i| i > seg));
        }
    }
}
