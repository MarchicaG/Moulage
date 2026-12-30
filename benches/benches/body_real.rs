//! Benchmarks on the real body asset, at sizes 38, 44 and 54 (`real/<name>_<size>`): the
//! queries of the lines tool on the body the user sees, not on the sphere of `mou-mesh` and
//! `mou-geodesic`. Every id has its own budget in `benches/budgets.json`.
//!
//! The princess scenario of M1 (`geodesic_princess`): the geodesic from the neck-shoulder
//! junction to the waist, the span of a princess line. `geodesic_short` is a dart (50 mm),
//! `geodesic_long` a line across the whole torso.
//!
//! `cut_bodice`: the overlay and the cut of the body with the nine lines of the reference
//! bodice of `tests/golden/` (D30, steps 1 to 3), the whole cut the engine runs when a line
//! changes (budget 16 ms, target 6 ms).
//!
//! `curve_taut_retrace`: the taut spans of the golden bodice that pass through a vertex, where
//! each straight stretch is retraced (budget 2 ms, the PLAN budget of a geodesic span).

// The recipes of the reference garments, to replay the bodice (`lines` is a module of them).
#[path = "../../crates/mou-core/tests/common/lines.rs"]
mod lines;

#[allow(dead_code, unexpected_cfgs, clippy::duplicate_mod)]
#[path = "../../crates/mou-core/examples/make_golden.rs"]
mod make_golden;

use std::hint::black_box;

use criterion::{Criterion, criterion_group, criterion_main};
use glam::Vec3A;
use mou_core::{BodyScene, Document, Engine, LandmarkKey, Measurements};
use mou_geodesic::{CurveEvaluator, CurveKind, CurvePath, GeodesicSolver};
use mou_math::Ray;
use mou_mesh::body::{BODY_FEMALE_V1, BodyAsset, SizeRow};
use mou_mesh::cut::{CutCurve, CutMesh, CutWorkspace, Overlay, cut, overlay};
use mou_mesh::{Bvh, SurfacePath, SurfacePoint};

const SIZES: [u32; 3] = [38, 44, 54];
/// Distance of the camera from the body, mm.
const EYE_DISTANCE_MM: f32 = 2000.0;
/// Number of distinct queries cycled through by a benchmark.
const QUERIES: usize = 256;
/// Number of distinct paths cycled through by a geodesic benchmark.
const PATHS: usize = 16;
/// Two consecutive nodes of a spline whose normals are less than this apart, degrees, say
/// which way round the body the line goes between them. Past 151° a spline leaves the span
/// to the geodesic (`mou_geodesic`, module `curve`); the lines measured here stay well clear
/// of that: the widest is 117°, from the armpit to the waist on the form of size 54.
const CLEAR_NODES_DEG: f32 = 135.0;

fn body_of_size(size: u32) -> BodyScene {
    let bytes = mou_core::assets::base_body(BODY_FEMALE_V1).expect("built in");
    let mut body = BodyScene::new(BodyAsset::decode(bytes).expect("valid asset"));
    let row = SizeRow::of(size).expect("a size of the table");
    body.update(
        &Measurements::from_array(row.measurements()).expect("in range"),
        mou_core::DEFAULT_FORM,
        0.0,
        None,
    );
    body
}

fn landmark(body: &BodyScene, key: LandmarkKey) -> SurfacePoint {
    body.asset()
        .refs
        .landmark(key.to_mesh())
        .expect("the body has every landmark")
}

/// Unit normal of the working surface at `point`, interpolated from the vertices: the one a
/// spline reads at its nodes.
fn normal_at(body: &BodyScene, point: SurfacePoint) -> Vec3A {
    let [a, b, c] = body
        .topology()
        .face_vertices(point.face)
        .map(|v| body.normals()[v.index()]);
    let [wa, wb, wc] = point.barycentric();
    (a * wa + b * wb + c * wc).normalize_or_zero()
}

/// Pairs of points 50 mm apart in the tangent plane, from landmarks, in every heading.
fn short_pairs(body: &BodyScene) -> Vec<(SurfacePoint, SurfacePoint)> {
    let starts = [
        LandmarkKey::BustApexL,
        LandmarkKey::BustApexR,
        LandmarkKey::WaistFront,
        LandmarkKey::WaistSideL,
        LandmarkKey::NeckFront,
        LandmarkKey::ShoulderL,
        LandmarkKey::UnderarmR,
        LandmarkKey::WaistBack,
    ];
    let on_surface = |p| {
        body.bvh()
            .closest_point(body.topology(), body.positions(), p, 200.0, |_| true)
            .expect("the body is within reach")
            .point
    };
    let mut pairs = Vec::new();
    for (i, key) in starts.into_iter().enumerate() {
        let from = body.landmark(key);
        let hit = body
            .bvh()
            .closest_point(body.topology(), body.positions(), from, 5.0, |_| true)
            .expect("a landmark is on the body");
        // Normal of the closest vertex.
        let nearest = (0..body.positions().len())
            .min_by(|&a, &b| {
                let da = body.positions()[a].distance_squared(hit.position);
                let db = body.positions()[b].distance_squared(hit.position);
                da.total_cmp(&db)
            })
            .expect("a body has vertices");
        let n = body.normals()[nearest];
        for k in 0..2 {
            #[allow(clippy::cast_precision_loss)]
            let angle = (i * 2 + k) as f32 * 0.8;
            let d = n
                .with_x(angle.cos())
                .with_y(0.3 * angle.sin())
                .with_z(angle.sin());
            let t = (d - n * d.dot(n)).normalize();
            pairs.push((hit.point, on_surface(hit.position + t * 50.0)));
        }
    }
    pairs
}

fn landmark_pairs(
    body: &BodyScene,
    keys: &[(LandmarkKey, LandmarkKey)],
) -> Vec<(SurfacePoint, SurfacePoint)> {
    keys.iter()
        .map(|&(a, b)| (landmark(body, a), landmark(body, b)))
        .collect()
}

#[allow(clippy::too_many_lines)]
fn real(c: &mut Criterion) {
    let mut group = c.benchmark_group("real");
    let verbose = std::env::var_os("MOU_BENCH_NOTES").is_some();

    for size in SIZES {
        let body = body_of_size(size);
        let topo = body.topology();
        let pos = body.positions();
        let bvh = body.bvh();
        let center = (body.bounds().min + body.bounds().max) * 0.5;
        let radius = (body.bounds().max - body.bounds().min).length() * 0.5;

        // Picking: rays from a camera orbiting the body towards its vertices; one in five
        // aims beside the body and misses.
        let rays: Vec<Ray> = (0..QUERIES)
            .map(|i| {
                #[allow(clippy::cast_precision_loss)]
                let a = i as f32 * 2.399_963;
                let eye = center
                    .with_x(center.x + a.cos() * EYE_DISTANCE_MM)
                    .with_y(center.y + 0.2 * (a * 0.37).sin() * EYE_DISTANCE_MM)
                    .with_z(center.z + a.sin() * EYE_DISTANCE_MM);
                let target = pos[(i * 7919) % pos.len()];
                let target = if i % 5 == 0 {
                    target + (target - center).normalize() * 0.6 * radius
                } else {
                    target
                };
                Ray::new(eye, target - eye)
            })
            .collect();
        let hits = rays
            .iter()
            .filter(|r| bvh.raycast(topo, pos, r, f32::INFINITY).is_some())
            .count();
        // Guard: hits and misses, in this mix.
        assert!(
            hits > QUERIES * 6 / 10 && hits < QUERIES * 95 / 100,
            "{size}: {hits}"
        );
        let mut i = 0;
        group.bench_function(format!("pick_ray_{size}"), |b| {
            b.iter(|| {
                i = (i + 1) % QUERIES;
                black_box(bvh.raycast(topo, pos, black_box(&rays[i]), f32::INFINITY))
            });
        });

        // Closest point: samples within 2 mm of the surface, as the points of a spline that
        // are projected back onto the body.
        let points: Vec<_> = (0..QUERIES)
            .map(|i| {
                #[allow(clippy::cast_precision_loss)]
                let offset = ((i % 9) as f32 - 4.0) * 0.5;
                let v = (i * 7919) % pos.len();
                pos[v] + body.normals()[v] * offset
            })
            .collect();
        for &p in &points {
            // Guard: the point is within reach.
            assert!(bvh.closest_point(topo, pos, p, 10.0, |_| true).is_some());
        }
        let mut i = 0;
        group.bench_function(format!("closest_point_{size}"), |b| {
            b.iter(|| {
                i = (i + 1) % QUERIES;
                black_box(bvh.closest_point(topo, pos, black_box(points[i]), 10.0, |_| true))
            });
        });

        // Refit: the tree of the smallest size refitted to this size and back.
        let other = body_of_size(if size == 38 { 44 } else { 38 });
        let mut tree = Bvh::build(topo, other.positions());
        let shapes = [pos, other.positions()];
        let mut i = 0;
        group.bench_function(format!("bvh_refit_{size}"), |b| {
            b.iter(|| {
                i ^= 1;
                tree.refit(topo, black_box(shapes[i]));
                black_box(tree.bounds());
            });
        });

        // Geodesics.
        let mut solver = GeodesicSolver::new(topo);
        let mut out = SurfacePath::new();
        let cases = [
            ("short", short_pairs(&body), 10.0, 150.0),
            (
                "princess",
                landmark_pairs(
                    &body,
                    &[
                        (LandmarkKey::NeckSideL, LandmarkKey::WaistFront),
                        (LandmarkKey::NeckSideR, LandmarkKey::WaistFront),
                        (LandmarkKey::ShoulderL, LandmarkKey::WaistSideL),
                        (LandmarkKey::ShoulderR, LandmarkKey::WaistSideR),
                        (LandmarkKey::NeckSideL, LandmarkKey::BustApexL),
                        (LandmarkKey::NeckSideR, LandmarkKey::BustApexR),
                    ],
                ),
                150.0,
                450.0,
            ),
            (
                "long",
                landmark_pairs(
                    &body,
                    &[
                        (LandmarkKey::NeckFront, LandmarkKey::Crotch),
                        (LandmarkKey::NeckBack, LandmarkKey::Crotch),
                        (LandmarkKey::ShoulderL, LandmarkKey::Crotch),
                        (LandmarkKey::ShoulderR, LandmarkKey::Crotch),
                        (LandmarkKey::WristL, LandmarkKey::Crotch),
                        (LandmarkKey::WristR, LandmarkKey::NeckBack),
                    ],
                ),
                450.0,
                1400.0,
            ),
        ];
        for (name, queries, min_mm, max_mm) in &cases {
            assert!(!queries.is_empty() && queries.len() <= PATHS);
            let mut lengths = Vec::new();
            for &(a, b) in queries {
                let info = solver
                    .shortest_path(topo, pos, a, b, &mut out)
                    .expect("the body is connected");
                // Guard: paths of the length of the case, converged to a geodesic.
                assert!(info.straight, "{name} {size}: not converged");
                assert!(
                    info.length_mm > *min_mm && info.length_mm < *max_mm,
                    "{name} {size}: {} mm",
                    info.length_mm
                );
                lengths.push(info.length_mm);
            }
            if verbose {
                eprintln!("real/geodesic_{name}_{size}: lengths {lengths:.0?} mm");
            }
            let mut i = 0;
            group.bench_function(format!("geodesic_{name}_{size}"), |b| {
                b.iter(|| {
                    i = (i + 1) % queries.len();
                    let (a, bb) = queries[i];
                    black_box(solver.shortest_path(
                        topo,
                        pos,
                        black_box(a),
                        black_box(bb),
                        &mut out,
                    ))
                });
            });
        }

        cut_bodice(&mut group, size);
        spline_fold(&mut group, &body, size);
        let long_pairs: Vec<_> = cases[1..].iter().flat_map(|case| case.1.clone()).collect();
        taut_retrace(&mut group, &body, size, &long_pairs, verbose);

        // A spline of four nodes down one side of the torso, on the working surface (the
        // tailoring form): the princess line and on to the crotch, and from the bust point
        // into the armpit and down the side.
        //
        // The second line started at the shoulder tip while the lines were on the skin. From
        // the top of the shoulder to the bottom of the armpit the two nodes face opposite
        // ways, more and more as the body grows (96° apart at size 38, 150° at 54), and past
        // 151° a spline has nothing that says which way round the arm to go: that span is the
        // geodesic. On the form of size 54 they are 152° apart (the armpit vertex stays, its
        // neighbours on the chest rise by 2 mm and its normal turns). Such a line measures a
        // geodesic, not a spline: `docs/DECISIONS.md`, "M2 — spline sulla forma", and
        // `crates/mou-geodesic/tests/curve_form.rs`, which keeps it.
        let sets = [
            [
                LandmarkKey::NeckSideL,
                LandmarkKey::BustApexL,
                LandmarkKey::WaistFront,
                LandmarkKey::Crotch,
            ],
            [
                LandmarkKey::NeckSideR,
                LandmarkKey::BustApexR,
                LandmarkKey::WaistFront,
                LandmarkKey::Crotch,
            ],
            [
                LandmarkKey::BustApexL,
                LandmarkKey::UnderarmL,
                LandmarkKey::WaistSideL,
                LandmarkKey::Crotch,
            ],
            [
                LandmarkKey::BustApexR,
                LandmarkKey::UnderarmR,
                LandmarkKey::WaistSideR,
                LandmarkKey::Crotch,
            ],
        ];
        let nodes: Vec<[SurfacePoint; 4]> = sets
            .iter()
            .map(|set| set.map(|key| landmark(&body, key)))
            .collect();
        let surface = body.surface();
        let mut evaluator = CurveEvaluator::new(topo);
        let mut curve = CurvePath::new();
        for set in &nodes {
            // Guard: nodes that say which way round the body the line goes. If this fails the
            // body or the form changed under a line, and it is the line that is to change.
            for pair in set.windows(2) {
                let apart = normal_at(&body, pair[0])
                    .angle_between(normal_at(&body, pair[1]))
                    .to_degrees();
                assert!(
                    apart < CLEAR_NODES_DEG,
                    "curve_spline_4 {size}: nodes that face {apart}° apart"
                );
            }
            let info = evaluator
                .evaluate(&surface, set, CurveKind::Spline, false, &mut curve)
                .expect("the body is connected");
            // Guard: splines that follow the surface everywhere. With clear nodes, a stretch
            // left to a geodesic is a spline that lost the surface.
            assert_eq!(info.fallback_spans, 0, "curve_spline_4 {size}: fallback");
            if verbose {
                eprintln!("real/curve_spline_4_{size}: {:.0} mm", info.length_mm);
            }
        }
        let mut i = 0;
        group.bench_function(format!("curve_spline_4_{size}"), |b| {
            b.iter(|| {
                i = (i + 1) % nodes.len();
                black_box(evaluator.evaluate(
                    &surface,
                    black_box(&nodes[i]),
                    CurveKind::Spline,
                    false,
                    &mut curve,
                ))
            });
        });
    }

    group.finish();
}

/// `real/cut_bodice_<size>`: overlay and cut of the body of `size` with the lines of the golden
/// bodice, evaluated on that body.
fn cut_bodice(
    group: &mut criterion::BenchmarkGroup<'_, criterion::measurement::WallTime>,
    size: u32,
) {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../tests/golden")
        .join(make_golden::Garment::Bodice.dir())
        .join("project.json");
    let text = std::fs::read_to_string(&path).expect("the golden bodice");
    let doc: Document = serde_json::from_str(&text).expect("a document");
    let mut engine = Engine::new();
    make_golden::replay(&mut engine, &doc);
    make_golden::apply_size(&mut engine, size, 2);
    let scene = engine.scene();
    let body = &scene.body;
    let topo = body.topology();
    let curves: Vec<CutCurve<'_>> = scene
        .curves
        .curves()
        .iter()
        .filter(|c| c.error().is_none() && !c.path().path.points.is_empty())
        .map(|c| CutCurve {
            key: c.id().0,
            path: &c.path().path,
        })
        .collect();
    let mut ws = CutWorkspace::new();
    let mut ov = Overlay::new();
    let mut mesh = CutMesh::new();
    overlay(topo, &curves, &mut ws, &mut ov);
    // Guard: the whole bodice cuts, without defects, into regions.
    assert_eq!(curves.len(), 11, "cut_bodice {size}: curves");
    assert!(
        ov.defects().is_empty(),
        "cut_bodice {size}: {:?}",
        ov.defects()
    );
    assert_eq!(cut(topo, body.positions(), &ov, &mut ws, &mut mesh), Ok(()));
    assert!(
        mesh.region_count >= 4,
        "cut_bodice {size}: {} regions",
        mesh.region_count
    );
    group.bench_function(format!("cut_bodice_{size}"), |b| {
        b.iter(|| {
            overlay(topo, black_box(&curves), &mut ws, &mut ov);
            let result = cut(topo, body.positions(), &ov, &mut ws, &mut mesh);
            black_box((result.is_ok(), mesh.region_count))
        });
    });
}

/// The widest turn, degrees, that the armhole of the golden bodice may make at a point once it
/// is laid flat with the surface around it: the stop rule of M3-T03. Before the fairing of
/// splines it was 12° to 37° from size 40 up (`crates/mou-geodesic/tests/curve_fair.rs`).
const FOLD_TURN_DEG: f64 = 12.0;

/// `real/curve_spline_fold_<size>`: the armhole of the golden bodice, a closed spline of
/// thirteen nodes around the fold of the armpit, on the working surface of `size`, with the
/// fairing of splines turned on. It is the line that the fairing works hardest on: the fold
/// is a crease of 50° to 60° with three saddles of the mesh next to the line (M3-T03).
fn spline_fold(
    group: &mut criterion::BenchmarkGroup<'_, criterion::measurement::WallTime>,
    body: &BodyScene,
    size: u32,
) {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../tests/golden")
        .join(make_golden::Garment::Bodice.dir())
        .join("project.json");
    let text = std::fs::read_to_string(&path).expect("the golden bodice");
    let doc: Document = serde_json::from_str(&text).expect("a document");
    // The one closed line of the bodice; the evaluator does not repeat the first node.
    let armhole = doc
        .lines
        .curves()
        .find(mou_core::CurveRef::is_closed)
        .expect("the armhole");
    let nodes: Vec<SurfacePoint> = armhole.nodes[..armhole.nodes.len() - 1]
        .iter()
        .map(|&id| {
            let anchor = doc.lines.node(id).expect("a node of the line");
            body.surface_point(anchor).expect("a point of the body")
        })
        .collect();
    let topo = body.topology();
    let surface = body.surface();
    let mut evaluator = CurveEvaluator::new(topo);
    evaluator.set_fairing(true);
    let mut curve = CurvePath::new();
    let info = evaluator
        .evaluate(&surface, &nodes, CurveKind::Spline, true, &mut curve)
        .expect("the body is connected");
    // Guard: a spline all the way round, without corners. The turn at a point inside a face
    // is the angle between its two segments; the points on edges and vertices are checked in
    // `mou-geodesic`.
    assert_eq!(info.fallback_spans, 0, "curve_spline_fold {size}: fallback");
    let line = &curve.path.points;
    let at = |i: usize| line[i % line.len()].position_f64(topo, body.positions());
    let sharpest = (0..line.len())
        .filter(|&i| matches!(line[i], mou_mesh::PathPoint::Face(_)))
        .map(|i| {
            let here = at(i);
            (here - at(i + line.len() - 1))
                .angle_between(at(i + 1) - here)
                .to_degrees()
        })
        .fold(0.0, f64::max);
    assert!(
        sharpest <= FOLD_TURN_DEG,
        "curve_spline_fold {size}: a corner of {sharpest:.1}°"
    );
    group.bench_function(format!("curve_spline_fold_{size}"), |b| {
        b.iter(|| {
            black_box(evaluator.evaluate(
                &surface,
                black_box(&nodes),
                CurveKind::Spline,
                true,
                &mut curve,
            ))
        });
    });
}

/// `real/curve_taut_retrace_<size>`: the taut lines between two consecutive nodes of the golden
/// bodice and the princess and long lines of `geodesic_*`, on the working surface of `size`,
/// that pass through a vertex of the body: the lines
/// whose every straight stretch is retraced from its anchor with the lesser key so that two lines
/// sharing it have the same points (`mou-geodesic`, module `retrace`). A taut line through no
/// vertex costs nothing more than the solver and is not measured here. Budget: PLAN "Tratto
/// geodetico tra due punti" (2 ms), the span this is part of, whenever a line or the body moves.
///
/// With `MOU_BENCH_NOTES`, the mean time of the solver alone on the same spans is printed: the
/// rest is the retrace and the bookkeeping of the evaluator.
fn taut_retrace(
    group: &mut criterion::BenchmarkGroup<'_, criterion::measurement::WallTime>,
    body: &BodyScene,
    size: u32,
    long_pairs: &[(SurfacePoint, SurfacePoint)],
    verbose: bool,
) {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../tests/golden")
        .join(make_golden::Garment::Bodice.dir())
        .join("project.json");
    let text = std::fs::read_to_string(&path).expect("the golden bodice");
    let doc: Document = serde_json::from_str(&text).expect("a document");
    let topo = body.topology();
    let surface = body.surface();
    let mut evaluator = CurveEvaluator::new(topo);
    let mut curve = CurvePath::new();
    let mut spans: Vec<[SurfacePoint; 2]> = Vec::new();
    let mut seen = 0;
    let golden = doc.lines.curves().flat_map(|line| {
        line.nodes
            .windows(2)
            .map(|pair| {
                [pair[0], pair[1]].map(|id| {
                    let anchor = doc.lines.node(id).expect("a node of the line");
                    body.surface_point(anchor).expect("a point of the body")
                })
            })
            .collect::<Vec<_>>()
    });
    for [a, b] in golden.chain(long_pairs.iter().map(|&(a, b)| [a, b])) {
        seen += 1;
        evaluator
            .evaluate(&surface, &[a, b], CurveKind::Geodesic, false, &mut curve)
            .expect("the body is connected");
        let points = &curve.path.points;
        let through_vertex = points.len() > 2
            && points[1..points.len() - 1]
                .iter()
                .any(|p| matches!(p, mou_mesh::PathPoint::Vertex(_)));
        if through_vertex {
            spans.push([a, b]);
        }
    }
    // Guard: enough spans through a vertex to stand for the lines of a garment.
    assert!(
        spans.len() >= 8,
        "curve_taut_retrace {size}: {} of {seen} spans through a vertex",
        spans.len()
    );
    if verbose {
        let mut solver = GeodesicSolver::new(topo);
        let mut out = SurfacePath::new();
        let rounds = 200;
        let time = |f: &mut dyn FnMut(&[SurfacePoint; 2])| {
            let start = std::time::Instant::now();
            for _ in 0..rounds {
                for span in &spans {
                    f(span);
                }
            }
            #[allow(clippy::cast_precision_loss)]
            let each = start.elapsed().as_secs_f64() * 1e6 / (rounds * spans.len()) as f64;
            each
        };
        let solver_us = time(&mut |&[a, b]| {
            black_box(solver.shortest_path(topo, surface.pos, a, b, &mut out)).ok();
        });
        let taut_us = time(&mut |span| {
            black_box(evaluator.evaluate(&surface, span, CurveKind::Geodesic, false, &mut curve))
                .ok();
        });
        eprintln!(
            "real/curve_taut_retrace_{size}: {} of {seen} spans through a vertex; \
             solver {solver_us:.1} us, taut line {taut_us:.1} us per span",
            spans.len()
        );
    }
    let mut i = 0;
    group.bench_function(format!("curve_taut_retrace_{size}"), |b| {
        b.iter(|| {
            i = (i + 1) % spans.len();
            black_box(evaluator.evaluate(
                &surface,
                black_box(&spans[i]),
                CurveKind::Geodesic,
                false,
                &mut curve,
            ))
        });
    });
}

criterion_group!(benches, real);
criterion_main!(benches);
