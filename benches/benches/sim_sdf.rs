//! `sim/sdf_body` (M4-T14, budget 400 ms in all, 6 ms per slice): the signed distance field
//! of the skin at size 44 (`mou_sim::sdf`), built from nothing in buffers that have already
//! held it: the layout, the signed crossings of every row, the distance from every triangle
//! within the band, the half floats. What the scene runs when the body changes (D67), in
//! slices. The slices of a build by the clock are printed before the measure, with the size
//! of the grid at sizes 38, 44 and 54 (the tests of `mou-core/tests/sdf_body.rs` hold the
//! field itself).

// The sizes of the grid printed as megabytes.
#![allow(clippy::cast_precision_loss)]

use std::hint::black_box;
use std::sync::OnceLock;
use std::time::Instant;

use criterion::{Criterion, criterion_group, criterion_main};
use mou_core::{Command, Engine, GestureId};
use mou_sim::sdf::{SdfBuilder, UNIT_WORK};

/// Most time a slice of the build takes, ms (the plan, `sim/sdf_body`).
const SLICE_MS: f64 = 6.0;

static START: OnceLock<Instant> = OnceLock::new();

fn now_ms() -> f64 {
    START.get_or_init(Instant::now).elapsed().as_secs_f64() * 1e3
}

fn body(size: u32) -> Engine {
    let mut engine = Engine::new();
    engine.submit(Command::ApplySize {
        size,
        gesture: GestureId(9000),
    });
    engine.process();
    engine
}

fn sdf_body(c: &mut Criterion) {
    let mut builder = SdfBuilder::new();

    // Guard and figures: the grid of three sizes, the slices and the units by the clock.
    for size in [38, 44, 54] {
        let engine = body(size);
        let scene = &engine.scene().body;
        let (pos, tris) = (scene.skin_positions(), scene.topology().triangles());
        let (mut slices, mut worst_slice, mut worst_unit) = (0, f64::INFINITY, f64::INFINITY);
        let (mut total, mut start) = (f64::INFINITY, f64::INFINITY);
        // The best of five: what the build takes, not what else the machine was doing.
        for _ in 0..5 {
            let begin = now_ms();
            builder.start(pos, tris);
            start = start.min(now_ms() - begin);
            let (mut count, mut worst) = (0, 0.0_f64);
            loop {
                let before = now_ms();
                let done = builder.advance_within(pos, tris, SLICE_MS, now_ms);
                worst = worst.max(now_ms() - before);
                count += 1;
                if done {
                    break;
                }
            }
            total = total.min(now_ms() - begin);
            (slices, worst_slice) = (count, worst_slice.min(worst));
            builder.start(pos, tris);
            let mut worst = 0.0_f64;
            loop {
                let before = now_ms();
                let done = builder.advance(pos, tris, 1);
                worst = worst.max(now_ms() - before);
                if done {
                    break;
                }
            }
            worst_unit = worst_unit.min(worst);
        }
        let stats = *builder.stats();
        let grid = builder.grid().expect("ready");
        println!(
            "sim/sdf_body, size {size}: {:?} = {} nodes, {:.2} MB of texels and {:.2} MB more \
             while building; {} nodes in the band; start {start:.2} ms, {slices} slices of \
             {worst_slice:.2} ms at most, {total:.1} ms in all; {} units of {worst_unit:.3} ms \
             at most",
            grid.dims(),
            grid.len(),
            grid.bytes().len() as f64 / 1e6,
            grid.len() as f64 / 1e6,
            stats.band_nodes,
            stats.units,
        );
        assert_eq!(
            (stats.open_rows, stats.skipped_triangles, stats.clipped),
            (0, 0, false),
            "sim/sdf_body: the skin of size {size}"
        );
        assert!(
            (3_000_000..4_500_000).contains(&grid.len()),
            "sim/sdf_body: {} nodes at size {size}",
            grid.len()
        );
        assert!(
            stats.longest_unit <= UNIT_WORK + UNIT_WORK / 10,
            "sim/sdf_body: a unit of {} steps",
            stats.longest_unit
        );
        assert!(
            worst_slice <= SLICE_MS,
            "sim/sdf_body: a slice of {worst_slice:.2} ms at size {size} (cap {SLICE_MS})"
        );
    }

    let engine = body(44);
    let scene = &engine.scene().body;
    let (pos, tris) = (scene.skin_positions(), scene.topology().triangles());
    let mut group = c.benchmark_group("sim");
    group.sample_size(20);
    group.bench_function("sdf_body", |b| {
        b.iter(|| {
            builder.start(black_box(pos), black_box(tris));
            builder.advance(pos, tris, u32::MAX);
            black_box(builder.grid().map(|grid| grid.texels().len()))
        });
    });
    group.finish();
}

criterion_group!(benches, sdf_body);
criterion_main!(benches);
