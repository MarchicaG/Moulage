//! `sim/pack_25k` (M4-T06, budget 20 ms): a garment of twenty-five thousand vertices packed
//! for the GPU (`mou_sim::pack::pack`): five pieces of five thousand vertices (a waving
//! outline 790 mm across, three as they are and two mirrored copies) wrapped round a
//! cylinder, sewn to each other side by side with a cord on the last, the metric given per
//! triangle, the colours with the two rounds of iterated greedy, with a workspace and a
//! garment that have already grown. What the garment scene runs when the topology of the
//! garment changed (D66), a slice of `scene/drape_build_abito`.
//!
//! `sim/pack_stiffened_25k` (M8 "rigidezza", D175, budget 20 ms, the same slice): the same
//! garment with its seams starting closed, packed as the garment scene packs it since then
//! (`mou_sim::pack::pack_stiffened`): a factor per vertex in the weights of the hinges and
//! a hinge across every sewn pair of edges, found among the border edges.
//!
//! `sim/pack_touch_25k` (AC-T04, budget 6 ms, one slice of the build): the lists of the
//! contact of cloth on cloth made again for the same garment (`mou_sim::pack::pack_touch`):
//! the welded classes, the triangles each vertex never touches, the edges.

#[allow(dead_code)]
#[path = "../../crates/mou-sim/tests/mesh_common/mod.rs"]
mod mesh_common;

use std::hint::black_box;

use criterion::measurement::WallTime;
use criterion::{BenchmarkGroup, Criterion, criterion_group, criterion_main};
use glam::{DVec2, DVec3};
use mou_sim::color::{ColorOrder, ROUNDS_COMPACT};
use mou_sim::cpu::Link;
use mou_sim::mesh::{Diagonals, GRAIN_UP, MeshInput, MeshWorkspace, SimMesh, mesh_piece, segments};
use mou_sim::pack::{
    Garment, Metric, PackInput, PackPiece, PackWorkspace, Positions, pack, pack_stiffened,
    pack_touch, vertex_bases,
};
use mou_sim::sew::Loops;

/// The lattice of the pieces, mm: 10, so that each has five thousand vertices (the product
/// meshes at `mou_sim::mesh::STEP_MM`, 15 mm since D77; the budget is per vertex).
const STEP_MM: f64 = 10.0;

/// Points of the outline, and its radius, mm.
const POINTS: u32 = 4000;
const RADIUS: f64 = 395.0;
/// Pieces of the garment.
const PIECES: usize = 5;
/// The cylinder the pieces are wrapped round, mm.
const WRAP_RADIUS: f64 = 400.0;

/// One piece: four stretches round a radius that waves by a tenth, five times a turn.
fn piece_mesh() -> SimMesh {
    let centre = DVec2::splat(500.0);
    let point = |k: u32| {
        let a = std::f64::consts::TAU * f64::from(k) / f64::from(POINTS);
        let r = RADIUS * (1.0 + 0.1 * (5.0 * a).sin());
        centre + DVec2::new(r * a.cos(), -r * a.sin())
    };
    let quarter = POINTS / 4;
    let stretches: Vec<Vec<DVec2>> = (0..4)
        .map(|q| (q * quarter..(q + 1) * quarter).map(point).collect())
        .collect();
    let piece = mesh_common::outline(&stretches);
    let counts: Vec<u32> = piece
        .edges
        .iter()
        .map(|e| segments(e.len_mm, STEP_MM))
        .collect();
    let input = MeshInput {
        piece: &piece,
        counts: &counts,
        centre: &[],
        grain: GRAIN_UP,
        step_mm: STEP_MM,
        diagonals: Diagonals::Alternate,
    };
    let mut mesh = SimMesh::new();
    mesh_piece(&input, &mut MeshWorkspace::new(), &mut mesh).expect("a mesh");
    mesh_common::check(&mesh, &input, "sim/pack_25k");
    mesh
}

/// `sim/pack_stiffened_25k`: the garment of `input` as the scene packs it, its seams
/// starting closed (so that each has its hinges across), a vertex in four as stiff as a
/// seam, one in sixteen as a zip.
fn stiffened(
    group: &mut BenchmarkGroup<'_, WallTime>,
    input: &PackInput<'_>,
    ws: &mut PackWorkspace,
    garment: &mut Garment,
) {
    let vertices = garment.vertex_count();
    let closed: Vec<Link> = input
        .links
        .iter()
        .map(|l| Link {
            rest0: if l.rest1 == 0.0 { 0.0 } else { l.rest0 },
            ..*l
        })
        .collect();
    let stiff = PackInput {
        links: &closed,
        ..*input
    };
    let times: Vec<f32> = (0..vertices)
        .map(|v| match v % 16 {
            0 => 31.0,
            4 | 8 | 12 => 3.0,
            _ => 1.0,
        })
        .collect();
    let loops = Loops::new();
    let inside = garment.hinges.len();
    pack_stiffened(&stiff, &loops, &times, ws, garment).expect("a garment");
    // Guard: the hinges across the seams are there, and the cloth is one the solver takes.
    let across = garment.hinges.len() - inside;
    assert!(
        across > 200,
        "sim/pack_stiffened_25k: {across} hinges across"
    );
    garment
        .cloth()
        .check(vertices, &mut Vec::new())
        .expect("sim/pack_stiffened_25k: a cloth the solver takes");
    group.bench_function("pack_stiffened_25k", |b| {
        b.iter(|| {
            let done = pack_stiffened(black_box(&stiff), &loops, black_box(&times), ws, garment);
            black_box((done, garment.hinges.len()))
        });
    });
}

fn pack_25k(c: &mut Criterion) {
    let mesh = piece_mesh();
    let mut copy = SimMesh::new();
    mesh.write_mirrored(&mut copy);
    let pieces: Vec<PackPiece<'_>> = (0..PIECES)
        .map(|k| PackPiece {
            mesh: if k % 2 == 0 { &mesh } else { &copy },
            piece: u32::try_from(k / 2).expect("few pieces"),
        })
        .collect();
    let mut base = Vec::new();
    vertex_bases(&pieces, &mut base).expect("few vertices");

    // Each piece round the cylinder, 100 mm further out than the one before.
    let positions: Vec<DVec3> = pieces
        .iter()
        .enumerate()
        .flat_map(|(k, p)| {
            let radius = WRAP_RADIUS + 100.0 * f64::from(u32::try_from(k).expect("few pieces"));
            p.mesh.fabric.iter().map(move |uv| {
                let a = uv.x / radius;
                DVec3::new(radius * a.sin(), uv.y, radius * a.cos())
            })
        })
        .collect();
    // Stretch 0 of each piece sewn to stretch 2 of the next, vertex for vertex; the last
    // stretch of the last piece is a cord at half its length.
    let mut links = Vec::new();
    for k in 0..PIECES - 1 {
        let (near, far) = (pieces[k].mesh.edge(0), pieces[k + 1].mesh.edge(2));
        for (&a, &b) in near.iter().zip(far.iter().rev()) {
            links.push(Link {
                a: base[k] + a,
                b: base[k + 1] + b,
                rest0: 100.0,
                rest1: 0.0,
            });
        }
    }
    for pair in pieces[PIECES - 1].mesh.edge(3).windows(2) {
        links.push(Link {
            a: base[PIECES - 1] + pair[0],
            b: base[PIECES - 1] + pair[1],
            rest0: 10.0,
            rest1: 5.0,
        });
    }
    let triangles: usize = pieces.iter().map(|p| p.mesh.triangles.len()).sum();
    let metric0 = vec![[0.8_f64, 0.05, 0.9]; triangles];
    let input = PackInput {
        pieces: &pieces,
        positions: Positions::F64(&positions),
        metric0: Metric::F64(&metric0),
        links: &links,
        tri_order: ColorOrder::Ascending,
        tri_rounds: ROUNDS_COMPACT,
    };

    let mut ws = PackWorkspace::new();
    let mut garment = Garment::new();
    pack(&input, &mut ws, &mut garment).expect("a garment");
    // Guard: the garment of the name, one the solver takes, checked once.
    let vertices = garment.vertex_count();
    assert!(
        (25_000..28_000).contains(&vertices),
        "sim/pack_25k: {vertices} vertices"
    );
    assert!(links.len() > 300, "sim/pack_25k: {} links", links.len());
    garment
        .cloth()
        .check(vertices, &mut Vec::new())
        .expect("sim/pack_25k: a cloth the solver takes");
    let colors = garment.tri_colors.len() - 1;
    assert!(colors <= 12, "sim/pack_25k: {colors} colours");

    let mut group = c.benchmark_group("sim");
    group.bench_function("pack_25k", |b| {
        b.iter(|| {
            let done = pack(black_box(&input), &mut ws, &mut garment);
            black_box((done, garment.indices.len()))
        });
    });
    stiffened(&mut group, &input, &mut ws, &mut garment);
    pack(&input, &mut ws, &mut garment).expect("a garment");
    // Guard: the lists are there, with seams in them.
    pack_touch(&mut ws, &mut garment).expect("sim/pack_touch_25k: the lists");
    assert!(garment.touches(), "sim/pack_touch_25k: no list");
    assert!(
        garment.edge_ends.iter().any(|e| e[2] != e[0]),
        "sim/pack_touch_25k: no welded vertex"
    );
    group.bench_function("pack_touch_25k", |b| {
        b.iter(|| {
            let done = pack_touch(&mut ws, black_box(&mut garment));
            black_box((done, garment.edge_ends.len()))
        });
    });
    group.finish();
}

criterion_group!(benches, pack_25k);
criterion_main!(benches);
