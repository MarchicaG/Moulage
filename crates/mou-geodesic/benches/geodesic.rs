//! Geodesic benchmarks on the sphere that stands in for the body: 27,380
//! faces, 350 mm radius. Budgets in `benches/budgets.json` (docs/plans/M1.md,
//! section 7): 2 ms each.
//!
//! The three sizes are the lines of a pattern: a dart (50 mm), a seam across
//! a panel (300 mm), a line down the whole body (900 mm, 147° of the sphere:
//! the search visits most of the mesh). Each benchmark cycles through 64
//! pairs of points spread over the sphere and oriented in every direction
//! with respect to the edges, because the cost depends on how far the edge
//! path is from the geodesic, and that depends on the direction.
//!
//! `curve_spline_4` (budget 3 ms) is a line of the pattern as the user draws
//! it: a spline through four nodes 200 mm apart that weaves 30 mm to either
//! side of a great circle, 600 mm in all.
//!
//! With `MOU_BENCH_NOTES` set, the average number of passes of the iteration
//! at the vertices is printed for each size, and the average number of
//! points of a spline.

use std::hint::black_box;

use criterion::{Criterion, criterion_group, criterion_main};
use glam::Vec3A;
use mou_geodesic::{BodySurface, CurveEvaluator, CurveKind, CurvePath, GeodesicSolver};
use mou_mesh::shapes::{self, ICOSPHERE_RADIUS_MM, Shape};
use mou_mesh::{Bvh, SurfacePath, SurfacePoint, Topology, vertex_normals};

/// Number of distinct queries cycled through by a benchmark.
const QUERIES: usize = 64;

/// Points spread evenly over the unit sphere (Fibonacci lattice).
#[allow(clippy::cast_precision_loss)]
fn directions(n: usize) -> Vec<Vec3A> {
    let golden_angle = std::f32::consts::PI * (3.0 - 5.0_f32.sqrt());
    (0..n)
        .map(|i| {
            let y = 1.0 - 2.0 * (i as f32 + 0.5) / n as f32;
            let r = (1.0 - y * y).sqrt();
            let a = golden_angle * i as f32;
            Vec3A::new(r * a.cos(), y, r * a.sin())
        })
        .collect()
}

/// Pairs of surface points `arc_mm` apart along a great circle.
fn pairs(
    topo: &Topology,
    pos: &[Vec3A],
    bvh: &Bvh,
    arc_mm: f32,
) -> Vec<(SurfacePoint, SurfacePoint)> {
    let dirs = directions(QUERIES);
    let angle = arc_mm / ICOSPHERE_RADIUS_MM;
    let on_surface = |d: Vec3A| {
        bvh.closest_point(topo, pos, d * ICOSPHERE_RADIUS_MM, 50.0, |_| true)
            .expect("the sphere is within reach")
            .point
    };
    dirs.iter()
        .enumerate()
        .map(|(i, &from)| {
            // Towards another point of the lattice: a different heading for
            // every pair.
            let other = dirs[(i * 7 + 3) % QUERIES];
            let tangent = (other - from * other.dot(from)).normalize();
            let to = from * angle.cos() + tangent * angle.sin();
            (on_surface(from), on_surface(to))
        })
        .collect()
}

/// Nodes of a spline: 200 mm apart along a great circle.
const SPLINE_NODE_GAP_MM: f32 = 200.0;
/// How far the nodes are from that great circle, on alternate sides.
const SPLINE_WEAVE_MM: f32 = 30.0;

/// The nodes of [`QUERIES`] splines of four nodes, spread over the sphere
/// and oriented in every direction.
fn splines(topo: &Topology, pos: &[Vec3A], bvh: &Bvh) -> Vec<[SurfacePoint; 4]> {
    let dirs = directions(QUERIES);
    let on_surface = |d: Vec3A| {
        bvh.closest_point(topo, pos, d * ICOSPHERE_RADIUS_MM, 50.0, |_| true)
            .expect("the sphere is within reach")
            .point
    };
    dirs.iter()
        .enumerate()
        .map(|(i, &from)| {
            let other = dirs[(i * 7 + 3) % QUERIES];
            let tangent = (other - from * other.dot(from)).normalize();
            let side = from.cross(tangent);
            [0.0_f32, 1.0, 2.0, 3.0].map(|k| {
                let angle = k * SPLINE_NODE_GAP_MM / ICOSPHERE_RADIUS_MM;
                let weave = (1.0 - 2.0 * (k % 2.0)) * SPLINE_WEAVE_MM / ICOSPHERE_RADIUS_MM;
                on_surface((from * angle.cos() + tangent * angle.sin() + side * weave).normalize())
            })
        })
        .collect()
}

fn geodesic(c: &mut Criterion) {
    let Shape {
        topology: topo,
        positions: pos,
    } = shapes::icosphere(shapes::ICOSPHERE_BODY_SUBDIV);
    assert_eq!(topo.face_count(), 27_380);
    let bvh = Bvh::build(&topo, &pos);
    let mut solver = GeodesicSolver::new(&topo);
    let mut out = SurfacePath::new();

    let mut group = c.benchmark_group("geodesic");
    for (name, arc_mm) in [("short", 50.0), ("medium", 300.0), ("long", 900.0)] {
        let queries = pairs(&topo, &pos, &bvh, arc_mm);
        // Guard: the benchmark must measure paths of this length that reach
        // a geodesic. The faceted sphere is a little smaller than the round
        // one, and the points are projected on it: 1% covers both.
        let mut passes = 0;
        for &(a, b) in &queries {
            let info = solver
                .shortest_path(&topo, &pos, a, b, &mut out)
                .expect("the sphere is connected");
            assert!(info.straight, "{name}: not converged");
            let arc = f64::from(arc_mm);
            assert!(
                (info.length_mm - arc).abs() < 0.01 * arc + 0.5,
                "{name}: {} mm",
                info.length_mm
            );
            passes += info.iterations;
        }
        if std::env::var_os("MOU_BENCH_NOTES").is_some() {
            #[allow(clippy::cast_precision_loss)]
            let mean = f64::from(passes) / QUERIES as f64;
            eprintln!("geodesic/{name}: {mean:.1} passes per path on average");
        }
        let mut i = 0;
        group.bench_function(name, |bench| {
            bench.iter(|| {
                i = (i + 1) % QUERIES;
                let (a, b) = queries[i];
                black_box(solver.shortest_path(&topo, &pos, black_box(a), black_box(b), &mut out))
            });
        });
    }

    // A spline of four nodes on the same sphere.
    let mut normals = vec![Vec3A::ZERO; pos.len()];
    vertex_normals(&topo, &pos, &mut normals);
    let body = BodySurface {
        topo: &topo,
        pos: &pos,
        normals: &normals,
        bvh: &bvh,
    };
    let mut evaluator = CurveEvaluator::new(&topo);
    let mut curve = CurvePath::new();
    let queries = splines(&topo, &pos, &bvh);
    // Guard: the benchmark must measure splines of this length that follow
    // the surface everywhere. The weave adds 9 mm per span to the 200 mm
    // between the nodes; 3% covers that and the curve of the spline.
    let mut points = 0;
    for nodes in &queries {
        let info = evaluator
            .evaluate(&body, nodes, CurveKind::Spline, false, &mut curve)
            .expect("the sphere is connected");
        assert_eq!(info.fallback_spans, 0, "curve_spline_4: fallback");
        let span = f64::from(SPLINE_NODE_GAP_MM);
        assert!(
            info.length_mm > 3.0 * span && info.length_mm < 3.0 * span * 1.03 + 30.0,
            "curve_spline_4: {} mm",
            info.length_mm
        );
        points += curve.path.points.len();
    }
    if std::env::var_os("MOU_BENCH_NOTES").is_some() {
        eprintln!(
            "geodesic/curve_spline_4: {} path points per spline on average",
            points / QUERIES
        );
    }
    let mut i = 0;
    group.bench_function("curve_spline_4", |bench| {
        bench.iter(|| {
            i = (i + 1) % QUERIES;
            black_box(evaluator.evaluate(
                &body,
                black_box(&queries[i]),
                CurveKind::Spline,
                false,
                &mut curve,
            ))
        });
    });
    group.finish();
}

criterion_group!(benches, geodesic);
criterion_main!(benches);
