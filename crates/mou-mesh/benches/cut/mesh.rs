//! Benchmark of the cut mesh (M2-T05, D30 steps 2 and 3), on the real
//! asset. Budget `cut/mesh_bodice` in `benches/budgets.json`.
//!
//! A module of the `body` benchmark target, like `overlay.rs` and for the
//! same reason; the lines are the same bodice (`bodice.rs`: 19 lines, about
//! 1,000 points) on the neutral body.
//!
//! What is measured is one whole cut from an overlay that is already there,
//! with buffers that have already grown: triangulation of the faces the
//! lines touch, topology, cut edges, regions, tails and arcs. It is what
//! the engine runs, after the overlay, each time a line changes.

use std::hint::black_box;

use criterion::Criterion;
use mou_mesh::body::BodyAsset;
use mou_mesh::cut::{CutCurve, CutMesh, CutWorkspace, Overlay, cut, overlay};

use super::cut_overlay::bodice;

/// The asset under version control.
const ASSET: &[u8] = include_bytes!("../../../../assets/body/female-v1.moubody");

pub fn cut_mesh(c: &mut Criterion) {
    let asset = BodyAsset::decode(ASSET).expect("the versioned asset decodes");
    let topo = &asset.topology;
    let pos = asset.neutral.as_slice();
    let lines = bodice::bodice_lines(&asset, pos);
    let curves: Vec<CutCurve<'_>> = lines
        .iter()
        .zip(0..)
        .map(|(line, key)| CutCurve {
            key,
            path: &line.path,
        })
        .collect();
    let mut ws = CutWorkspace::new();
    let mut ov = Overlay::new();
    let mut mesh = CutMesh::new();
    overlay(topo, &curves, &mut ws, &mut ov);
    // Guard: the benchmark must measure a bodice that cuts into pieces, with
    // both ways of splitting a face at work.
    assert!(ov.defects().is_empty(), "lines that do not cut");
    assert_eq!(cut(topo, pos, &ov, &mut ws, &mut mesh), Ok(()));
    assert!(mesh.region_count >= 12, "{} regions", mesh.region_count);
    let stats = ws.cut_stats();
    assert!(
        stats.fixed_faces > 500 && stats.delaunay_faces > 20,
        "{stats:?}"
    );

    let mut group = c.benchmark_group("cut");
    group.bench_function("mesh_bodice", |b| {
        b.iter(|| {
            let result = cut(topo, pos, black_box(&ov), &mut ws, &mut mesh);
            black_box((result.is_ok(), mesh.region_count))
        });
    });
    // The whole cut as the engine pays for it when a line moves.
    group.bench_function("overlay_and_mesh_bodice", |b| {
        b.iter(|| {
            overlay(topo, black_box(&curves), &mut ws, &mut ov);
            let result = cut(topo, pos, &ov, &mut ws, &mut mesh);
            black_box((result.is_ok(), mesh.region_count))
        });
    });
    group.finish();
}
