//! Benchmark of the overlay of the curves (M2-T04, D30 step 1), on the real
//! asset. Budget `cut/overlay_bodice` in `benches/budgets.json`.
//!
//! This file is a module of the `body` benchmark target (`benches/body.rs`),
//! which already loads the asset: a target of its own needs a line in the
//! manifest.
//!
//! The reference garments of M2-T09 do not exist yet: the lines are those of
//! `bodice.rs`, a princess bodice with darts and a yoke (19 lines, about
//! 1,000 points, 30 junctions) on the neutral body. The overlay does not
//! read the positions, so its cost does not depend on the size but for the
//! few lines that are sections of the body.
//!
//! What is measured is one whole overlay with buffers that have already
//! grown, as the engine runs it each time a line changes.

use std::hint::black_box;

use criterion::Criterion;
use mou_mesh::body::BodyAsset;
use mou_mesh::cut::{CutCurve, CutWorkspace, Overlay, overlay};

// Shared with the benchmark of the cut mesh (`mesh.rs`).
#[path = "bodice.rs"]
pub mod bodice;

/// The asset under version control.
const ASSET: &[u8] = include_bytes!("../../../../assets/body/female-v1.moubody");

pub fn cut_overlay(c: &mut Criterion) {
    let asset = BodyAsset::decode(ASSET).expect("the versioned asset decodes");
    let lines = bodice::bodice_lines(&asset, &asset.neutral);
    let curves: Vec<CutCurve<'_>> = lines
        .iter()
        .zip(0..)
        .map(|(line, key)| CutCurve {
            key,
            path: &line.path,
        })
        .collect();
    let mut ws = CutWorkspace::new();
    let mut out = Overlay::new();
    overlay(&asset.topology, &curves, &mut ws, &mut out);
    // Guard: the benchmark must measure a bodice that cuts, in one round.
    let defective: Vec<&str> = out
        .defects()
        .iter()
        .map(|&(key, _)| lines[key as usize].name)
        .collect();
    assert!(defective.is_empty(), "lines that do not cut: {defective:?}");
    assert!(out.node_count() > out.path_node_count(), "no crossing");

    let mut group = c.benchmark_group("cut");
    group.bench_function("overlay_bodice", |b| {
        b.iter(|| {
            overlay(&asset.topology, black_box(&curves), &mut ws, &mut out);
            black_box(out.node_count())
        });
    });
    group.finish();
}
