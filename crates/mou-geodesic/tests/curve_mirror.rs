//! Splines that end on the plane of symmetry of the body
//! (`SplineEnd::Mirror`, review of M3 stage B, M3), on the form at the sizes
//! 38, 44 and 54:
//!
//! - with free ends, and for every curve that has no ends to shape (a
//!   geodesic curve, a spline of two nodes, a closed curve),
//!   `evaluate_with_ends` is `evaluate` bit for bit;
//! - a smooth line from the centre front to the centre back, with its ends
//!   inside edges of the middle line and given at each the direction of the
//!   surface square to the edge, leaves along it, also when the next node is
//!   much higher than the end and far away (three nodes round the neck).
//!
//! Which direction is square to the middle line where the surface is not
//! flat, and what that gives on the pattern, is `mou-core`'s
//! (`scene/mirror.rs`, `tests/centre_square.rs`).

#[path = "common/body.rs"]
mod body;

use body::{Body, asset};
use glam::DVec3;
use mou_geodesic::{CurveEvaluator, CurveKind, CurvePath, SplineEnd, SplineEnds};
use mou_mesh::body::{BodyAsset, FormStencil, LandmarkKey, MirrorMap};
use mou_mesh::{PathPoint, SurfacePoint, VertexId};

/// The sizes of the benchmarks.
const SIZES: [u32; 3] = [38, 44, 54];

/// How far from the direction given a line may leave its end, degrees, read
/// on its first segment, for the line round the waist and for the line
/// round the neck. The first segment is a chord of up to
/// `mou_geodesic::SPLINE_STEP_MM`, off the tangent by half of what the line
/// turns over it: next to nothing round the waist (measured: 0.45° at most;
/// 0.1° to 4.1° with free ends), and up to 5.1° for three nodes round the
/// neck, a line that turns on a radius of 30 mm there (11° to 26° with free
/// ends).
const WAIST_TOL_DEG: f64 = 1.0;
const NECK_TOL_DEG: f64 = 5.5;

/// Mirrored in the plane of symmetry at both ends.
const MIRROR: SplineEnds = SplineEnds {
    first: SplineEnd::Mirror { normal: DVec3::X },
    last: SplineEnd::Mirror { normal: DVec3::X },
};

fn form_of(asset: &BodyAsset, size: u32) -> Body {
    let stencil = FormStencil::new(asset).expect("a form");
    Body::of_size(asset, size).form(&stencil)
}

fn landmark(asset: &BodyAsset, key: LandmarkKey) -> SurfacePoint {
    asset.refs.landmark(key).expect("every landmark")
}

fn positions(body: &Body, path: &CurvePath) -> Vec<DVec3> {
    path.path
        .points
        .iter()
        .map(|p| p.position_f64(&body.topo, &body.pos))
        .collect()
}

/// A unit direction of the surface at the point `end` of the middle line,
/// into a face of the left half (+x) on the middle line: inside an edge of
/// the ring, the perpendicular to the edge in that face; at a vertex, the
/// middle of the corner of that face (a direction of the surface is one of
/// a face: the perpendicular to the edge would leave a narrow corner).
fn into_the_left_half(body: &Body, map: &MirrorMap, end: SurfacePoint) -> DVec3 {
    let topo = &body.topo;
    let at = |v: VertexId| body.pos[v.index()].as_dvec3();
    let on_plane = |v: VertexId| map.vertex(v) == v;
    // The half-edge of a face of the left half along the ring, from `a`.
    let left_face = |a: VertexId, b: VertexId| {
        topo.outgoing(a)
            .chain(topo.outgoing(b))
            .find(|&h| {
                let ends = [topo.origin(h), topo.dest(h)];
                (ends == [a, b] || ends == [b, a]) && at(topo.dest(topo.next(h))).x > 0.0
            })
            .expect("a face of the left half on the edge")
    };
    match PathPoint::from_surface_point(topo, end) {
        PathPoint::Vertex(v) => {
            let next = topo.neighbors(v).find(|&n| on_plane(n)).expect("a ring");
            let far = topo.dest(topo.next(left_face(v, next)));
            ((at(next) - at(v)).normalize() + (at(far) - at(v)).normalize()).normalize()
        }
        PathPoint::Edge { edge, .. } => {
            let [a, b] = topo.edge_vertices(edge);
            assert!(on_plane(a) && on_plane(b), "an edge of the ring");
            let along = (at(b) - at(a)).normalize();
            let across = at(topo.dest(topo.next(left_face(a, b)))) - at(a);
            (across - along * across.dot(along)).normalize()
        }
        PathPoint::Face(_) => panic!("not on the middle line"),
    }
}

#[test]
fn free_ends_and_curves_without_ends_are_untouched() {
    let asset = asset();
    let body = form_of(&asset, 44);
    let surface = body.surface();
    let mut evaluator = CurveEvaluator::new(&body.topo);
    let nodes = [
        LandmarkKey::NeckFront,
        LandmarkKey::NeckSideL,
        LandmarkKey::NeckBack,
    ]
    .map(|key| landmark(&asset, key));
    let (mut plain, mut with_ends) = (CurvePath::new(), CurvePath::new());
    // (nodes, kind, closed, ends): each must be what `evaluate` gives.
    let cases: [(&[SurfacePoint], CurveKind, bool, SplineEnds); 4] = [
        (&nodes, CurveKind::Spline, false, SplineEnds::FREE),
        (&nodes, CurveKind::Geodesic, false, MIRROR),
        (&nodes[..2], CurveKind::Spline, false, MIRROR),
        (&nodes, CurveKind::Spline, true, MIRROR),
    ];
    for (nodes, kind, closed, ends) in cases {
        let a = evaluator
            .evaluate(&surface, nodes, kind, closed, &mut plain)
            .expect("a curve");
        let b = evaluator
            .evaluate_with_ends(&surface, nodes, kind, closed, ends, &mut with_ends)
            .expect("a curve");
        assert_eq!(plain, with_ends, "{kind:?} {closed} {ends:?}");
        assert_eq!(a.length_mm.to_bits(), b.length_mm.to_bits());
        assert_eq!(a.fallback_spans, b.fallback_spans);
    }
    // And a mirrored end does change an open spline of three nodes.
    evaluator
        .evaluate(&surface, &nodes, CurveKind::Spline, false, &mut plain)
        .expect("a curve");
    evaluator
        .evaluate_with_ends(
            &surface,
            &nodes,
            CurveKind::Spline,
            false,
            MIRROR,
            &mut with_ends,
        )
        .expect("a curve");
    assert_ne!(plain, with_ends);
    assert_eq!(plain.node_index.len(), with_ends.node_index.len());
}

/// The point in the middle of the edge of the ring next to the landmark
/// `key` of the middle line (the landmark is a vertex of the ring or inside
/// one of its edges).
fn inside_an_edge(
    asset: &BodyAsset,
    body: &Body,
    map: &MirrorMap,
    key: LandmarkKey,
) -> SurfacePoint {
    let topo = &body.topo;
    let on_plane = |v: VertexId| map.vertex(v) == v;
    let [a, b] = match PathPoint::from_surface_point(topo, landmark(asset, key)) {
        PathPoint::Vertex(v) => [v, topo.neighbors(v).find(|&n| on_plane(n)).expect("a ring")],
        PathPoint::Edge { edge, .. } => topo.edge_vertices(edge),
        PathPoint::Face(_) => panic!("{key:?} is not on the middle line"),
    };
    let h = topo
        .outgoing(a)
        .find(|&h| topo.dest(h) == b)
        .or_else(|| topo.outgoing(b).find(|&h| topo.dest(h) == a))
        .expect("an edge of the ring");
    SurfacePoint::on_halfedge(h, 0.5)
}

#[test]
fn a_mirrored_end_leaves_square_to_the_middle_line() {
    let asset = asset();
    let map = MirrorMap::new(&asset).expect("a symmetric body");
    for size in SIZES {
        let body = form_of(&asset, size);
        let surface = body.surface();
        let mut evaluator = CurveEvaluator::new(&body.topo);
        let (mut out, mut free) = (CurvePath::new(), CurvePath::new());
        // From the centre front to the centre back, the ends inside edges of
        // the middle line: round the neck, with the next node 50 mm above
        // the end, and round the waist.
        let lines: [(&[LandmarkKey], f64); 2] = [
            (
                &[
                    LandmarkKey::NeckFront,
                    LandmarkKey::NeckSideL,
                    LandmarkKey::NeckBack,
                ],
                NECK_TOL_DEG,
            ),
            (
                &[
                    LandmarkKey::WaistFront,
                    LandmarkKey::WaistSideL,
                    LandmarkKey::WaistBack,
                ],
                WAIST_TOL_DEG,
            ),
        ];
        for (keys, tol_deg) in lines {
            let what = format!("size {size}, {keys:?}");
            let last = keys.len() - 1;
            let mut nodes: Vec<SurfacePoint> = keys.iter().map(|&k| landmark(&asset, k)).collect();
            nodes[0] = inside_an_edge(&asset, &body, &map, keys[0]);
            nodes[last] = inside_an_edge(&asset, &body, &map, keys[last]);
            let normals = [nodes[0], nodes[last]].map(|end| into_the_left_half(&body, &map, end));
            let ends = SplineEnds {
                first: SplineEnd::Mirror { normal: normals[0] },
                last: SplineEnd::Mirror { normal: normals[1] },
            };
            let info = evaluator
                .evaluate_with_ends(&surface, &nodes, CurveKind::Spline, false, ends, &mut out)
                .expect("a curve");
            assert_eq!(info.fallback_spans, 0, "{what}");
            out.path.validate(&body.topo).expect("a valid path");
            evaluator
                .evaluate(&surface, &nodes, CurveKind::Spline, false, &mut free)
                .expect("a curve");
            // The first segment of each end against the direction given, and
            // what it is with free ends.
            let off = |path: &CurvePath| {
                let points = positions(&body, path);
                let end = points.len() - 1;
                [
                    (points[1] - points[0])
                        .angle_between(normals[0])
                        .to_degrees(),
                    (points[end - 1] - points[end])
                        .angle_between(normals[1])
                        .to_degrees(),
                ]
            };
            let (mirrored, as_free) = (off(&out), off(&free));
            println!("{what}: {mirrored:.2?}° off square, {as_free:.2?}° with free ends");
            for (k, deg) in mirrored.into_iter().enumerate() {
                assert!(deg < tol_deg, "{what}: end {k} is {deg}° off");
                // And closer than with free ends, or as close as makes no difference.
                assert!(
                    deg < as_free[k] + 0.5,
                    "{what}: end {k}, free {}°",
                    as_free[k]
                );
            }
        }
    }
}
