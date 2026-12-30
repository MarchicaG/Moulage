//! `sim/mesh_piece_5k` (M4-T01, budget 10 ms): the simulation mesh of one piece of five
//! thousand vertices, from its outline to the triangles (`mou_sim::mesh::mesh_piece`): a
//! waving outline 800 mm across in four stretches of 0.6 mm segments, with a dart closed at
//! its mouth, at the step of 10 mm, with a workspace and a mesh that have already grown.
//! What the garment scene runs for a piece whose final outline changed (D62), a slice of
//! `scene/drape_build_abito`.

#[allow(dead_code)]
#[path = "../../crates/mou-sim/tests/mesh_common/mod.rs"]
mod mesh_common;

use std::hint::black_box;

use criterion::{Criterion, criterion_group, criterion_main};
use glam::DVec2;
use mou_pattern::outline::PatternPiece;
use mou_sim::mesh::{Diagonals, GRAIN_UP, MeshInput, MeshWorkspace, SimMesh, mesh_piece, segments};

/// The lattice of the piece, mm: 10, so that the disc below has five thousand vertices (the
/// product meshes at `mou_sim::mesh::STEP_MM`, 15 mm since D77; the budget is per vertex).
const STEP_MM: f64 = 10.0;

/// Points of the outline, and its radius, mm.
const POINTS: u32 = 4000;
const RADIUS: f64 = 395.0;

/// The outline: four stretches round a radius that waves by a tenth, five times a turn; a
/// dart from the start of the second stretch, 150 mm deep, closed at the mouth and 9 mm wide
/// in the middle (stretches 1 and 2 are its lips).
fn piece() -> PatternPiece {
    let centre = DVec2::splat(500.0);
    let point = |k: u32| {
        let a = std::f64::consts::TAU * f64::from(k) / f64::from(POINTS);
        let r = RADIUS * (1.0 + 0.1 * (5.0 * a).sin());
        centre + DVec2::new(r * a.cos(), -r * a.sin())
    };
    let quarter = POINTS / 4;
    let mouth = point(quarter);
    let apex = mouth.lerp(centre, 150.0 / mouth.distance(centre));
    let across = (mouth - centre).normalize().perp() * -1.0;
    let lip = |side: f64| -> Vec<DVec2> {
        (1..30)
            .map(|j| {
                let s = f64::from(j) / 30.0;
                mouth.lerp(apex, s) + across * (side * 4.5 * (std::f64::consts::PI * s).sin())
            })
            .collect()
    };
    let mut first = vec![mouth];
    first.extend(lip(-1.0));
    let mut second = vec![apex];
    second.extend(lip(1.0).into_iter().rev());
    let mut piece = mesh_common::outline(&[
        (0..quarter).map(point).collect(),
        first,
        second,
        (quarter..2 * quarter).map(point).collect(),
        (2 * quarter..3 * quarter).map(point).collect(),
        (3 * quarter..POINTS).map(point).collect(),
    ]);
    mesh_common::lips(&mut piece, 1, 2);
    piece
}

fn mesh_piece_5k(c: &mut Criterion) {
    let piece = piece();
    let mut counts: Vec<u32> = piece
        .edges
        .iter()
        .map(|e| segments(e.len_mm, STEP_MM))
        .collect();
    counts[2] = counts[1];
    let input = MeshInput {
        piece: &piece,
        counts: &counts,
        centre: &[],
        grain: GRAIN_UP,
        step_mm: STEP_MM,
        diagonals: Diagonals::Alternate,
    };
    let mut ws = MeshWorkspace::new();
    let mut mesh = SimMesh::new();
    mesh_piece(&input, &mut ws, &mut mesh).expect("a mesh");
    // Guard: the piece of the name, checked once.
    mesh_common::check(&mesh, &input, "sim/mesh_piece_5k");
    let vertices = mesh.rest.len();
    assert!(
        (5000..5600).contains(&vertices),
        "sim/mesh_piece_5k: {vertices} vertices"
    );
    let quality = mesh_common::quality(&mesh);
    assert!(quality.under_20 < 0.01, "sim/mesh_piece_5k: {quality:?}");

    let mut group = c.benchmark_group("sim");
    group.bench_function("mesh_piece_5k", |b| {
        b.iter(|| {
            let done = mesh_piece(black_box(&input), &mut ws, &mut mesh);
            black_box((done, mesh.triangles.len()))
        });
    });
    group.finish();
}

criterion_group!(benches, mesh_piece_5k);
criterion_main!(benches);
