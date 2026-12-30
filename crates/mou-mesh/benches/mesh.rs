//! BVH benchmarks on the sphere that stands in for the body: 27,380 faces,
//! 350 mm radius. Budgets in `benches/budgets.json` (docs/plans/M1.md,
//! section 7).
//!
//! The queries run on the state the engine is in after a change of size: the
//! tree is built on the neutral shape and refitted to a stretched one (the
//! spread between the smallest and the largest size is well inside these
//! factors), so they measure a refitted tree and not a freshly built one.

// a, b, c are the vertices of a triangle, as everywhere in the geometry code.
#![allow(clippy::many_single_char_names)]

use std::hint::black_box;

use criterion::{Criterion, criterion_group, criterion_main};
use glam::Vec3A;
use mou_math::Ray;
use mou_mesh::Bvh;
use mou_mesh::shapes::{self, ICOSPHERE_RADIUS_MM, Shape};

/// Stretch per axis between the shape the tree is built on and the one that
/// is queried.
const STRETCH: Vec3A = Vec3A::new(1.35, 0.9, 1.5);

/// Distance of the camera from the centre, mm.
const EYE_DISTANCE_MM: f32 = 2000.0;

/// Number of distinct queries cycled through by a benchmark.
const QUERIES: usize = 1024;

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

fn mesh(c: &mut Criterion) {
    let Shape {
        topology: topo,
        positions: neutral,
    } = shapes::icosphere(shapes::ICOSPHERE_BODY_SUBDIV);
    assert_eq!(topo.face_count(), 27_380);
    let stretched: Vec<Vec3A> = neutral.iter().map(|&p| p * STRETCH).collect();
    let mut refitted = Bvh::build(&topo, &neutral);
    refitted.refit(&topo, &stretched);

    let mut group = c.benchmark_group("mesh");

    group.bench_function("bvh_build", |b| {
        b.iter(|| black_box(Bvh::build(&topo, black_box(&neutral))));
    });

    group.bench_function("bvh_refit", |b| {
        let mut bvh = Bvh::build(&topo, &neutral);
        let shapes = [&neutral, &stretched];
        let mut i = 0;
        b.iter(|| {
            i ^= 1;
            bvh.refit(&topo, black_box(shapes[i]));
            black_box(bvh.bounds());
        });
    });

    // Picking: rays from a camera orbiting the body towards points of it, as
    // a pointer over the avatar; a fifth of them miss.
    group.bench_function("pick_ray", |b| {
        let dirs = directions(QUERIES);
        let rays: Vec<Ray> = dirs
            .iter()
            .enumerate()
            .map(|(i, &d)| {
                let eye = dirs[(i * 7 + 3) % QUERIES] * EYE_DISTANCE_MM;
                let reach = if i % 5 == 0 { 1.6 } else { 0.8 };
                let target = d * STRETCH * (ICOSPHERE_RADIUS_MM * reach);
                Ray::new(eye, target - eye)
            })
            .collect();
        let hits = rays
            .iter()
            .filter(|r| {
                refitted
                    .raycast(&topo, &stretched, r, f32::INFINITY)
                    .is_some()
            })
            .count();
        // Guard: the benchmark must measure hits and misses, in this mix.
        assert!(
            hits > QUERIES * 6 / 10 && hits < QUERIES * 95 / 100,
            "{hits}"
        );
        let mut i = 0;
        b.iter(|| {
            i = (i + 1) % QUERIES;
            black_box(refitted.raycast(&topo, &stretched, black_box(&rays[i]), f32::INFINITY))
        });
    });

    // Closest point: points within a few mm of the surface, as the samples
    // of a spline that are projected back onto the body (D19), accepting
    // only faces whose normal agrees with the expected one.
    group.bench_function("closest_point", |b| {
        let points: Vec<(Vec3A, Vec3A)> = directions(QUERIES)
            .into_iter()
            .enumerate()
            .map(|(i, d)| {
                #[allow(clippy::cast_precision_loss)]
                let offset = 1.0 + ((i % 9) as f32 - 4.0) * 0.004;
                (d * STRETCH * (ICOSPHERE_RADIUS_MM * offset), d)
            })
            .collect();
        let found = points
            .iter()
            .filter(|(p, _)| {
                refitted
                    .closest_point(&topo, &stretched, *p, 50.0, |_| true)
                    .is_some_and(|h| h.dist < 10.0)
            })
            .count();
        assert_eq!(found, QUERIES);
        let tris = topo.triangles();
        let mut i = 0;
        b.iter(|| {
            i = (i + 1) % QUERIES;
            let (p, outward) = points[i];
            black_box(
                refitted.closest_point(&topo, &stretched, black_box(p), 50.0, |f| {
                    let [a, b, c] = tris[f.index()].map(|v| stretched[v as usize]);
                    (b - a).cross(c - a).dot(outward) > 0.0
                }),
            )
        });
    });

    group.finish();
}

criterion_group!(benches, mesh);
criterion_main!(benches);
