//! The time of one step of the solver on the dress of `tests/golden/abito` at size 44 as
//! the garment scene packs it (M4-T13, whole since M4-T16): `sim.solve` at 15, 20 and 30
//! substeps, through
//! `mou_sim::gpu::state::ClothState` as the application will run it (M4-T17). A measure
//! that prints, written in `docs/plans/M4-note.md`; the budget (`gpu/sim`, 8 ms) is held by
//! `scripts/checks/bench.mjs` on fifty thousand vertices
//! (`crates/mou-sim/examples/sim_solve.rs`).
//!
//! ```text
//! cargo test -p mou-core --release --test gpu_sim_abito -- --ignored --nocapture
//! ```
//!
//! The skin is the distance field of the body the dress is worn on (M4-T15), and each
//! measure is taken without it too. The seams are solved once a substep, twice at 20 (the
//! fallback of D86). A step whose timestamps do not come back (a locked screen) is dropped,
//! not counted as 0 ms; without a GPU or without timestamp queries the test prints why and
//! passes.
#![cfg(all(feature = "gpu", not(target_arch = "wasm32")))]
#![allow(clippy::cast_precision_loss)]

#[allow(dead_code)]
#[path = "common/sim_garment.rs"]
mod sim_garment;

use mou_core::Command;
use mou_core::scene::drape::{DRAPE_LINK_PASSES, DRAPE_SUBSTEPS};
use mou_render::wgpu;
use mou_render::{Gpu, GpuRequest};
use mou_sim::cpu::{COMPRESSION_SOFT, Fabric, Settings, Uniforms};
use mou_sim::gpu::solver::{LABEL, Passes};
use mou_sim::gpu::state::ClothState;
use mou_sim::sdf::SdfGrid;

const ABITO: &str = include_str!("../../../tests/golden/abito/project.json");
const WARMUP: usize = 10;
const FRAMES: usize = 120;

fn wait(gpu: &Gpu) {
    gpu.device
        .poll(wgpu::PollType::wait_indefinitely())
        .expect("poll");
}

/// The two timestamps of the last step, resolved in a command buffer of their own (on
/// Metal one recorded with the pass reads a stale end): its time in ms, `None` when they
/// did not come back.
fn elapsed_ms(gpu: &Gpu, queries: &wgpu::QuerySet, resolve: &wgpu::Buffer) -> Option<f64> {
    let staging = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("test.readback"),
        size: resolve.size(),
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut encoder = gpu
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    encoder.resolve_query_set(queries, 0..2, resolve, 0);
    encoder.copy_buffer_to_buffer(resolve, 0, &staging, 0, resolve.size());
    gpu.queue.submit([encoder.finish()]);
    staging.map_async(wgpu::MapMode::Read, .., |result| result.expect("mapped"));
    wait(gpu);
    let bytes = staging.get_mapped_range(..).expect("mapped").to_vec();
    let tick = |k: usize| {
        let mut eight = [0_u8; 8];
        eight.copy_from_slice(&bytes[8 * k..8 * k + 8]);
        u64::from_le_bytes(eight)
    };
    let (begin, end) = (tick(0), tick(1));
    let period_ns = f64::from(gpu.queue.get_timestamp_period());
    (begin != 0 && end >= begin).then(|| (end - begin) as f64 * period_ns / 1e6)
}

#[test]
#[ignore = "a measure that prints: sim.solve on the dress at 15, 20 and 30 substeps"]
fn the_step_of_the_dress_is_timed() {
    let instance =
        wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let Ok(gpu) = pollster::block_on(Gpu::request(&instance, None, &GpuRequest::default())) else {
        eprintln!("warning: no GPU adapter, nothing measured");
        return;
    };
    if !gpu.caps.timestamp_query {
        eprintln!("warning: no timestamp queries on this adapter, nothing measured");
        return;
    }

    let mut engine = sim_garment::garment(ABITO, 44);
    engine.submit(Command::SetWorn { on: true });
    engine.settle();
    let drape = &engine.scene().drape;
    let garment = drape.garment().expect("the dress worn");

    let skin = sim_garment::skin_field(&engine);

    let mut state = ClothState::new(&gpu.device);
    let queries = gpu.device.create_query_set(&wgpu::QuerySetDescriptor {
        label: Some("test.timer"),
        ty: wgpu::QueryType::Timestamp,
        count: 2,
    });
    let resolve = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("test.timer.resolve"),
        size: 2 * u64::from(wgpu::QUERY_SIZE),
        usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    eprintln!(
        "{} ({:?}), load not controlled",
        gpu.caps.adapter_name, gpu.caps.backend
    );
    let runs = [(15, 1), (20, 2), (DRAPE_SUBSTEPS, DRAPE_LINK_PASSES)];
    let runs = runs.iter().flat_map(|run| [(*run, false), (*run, true)]);
    for (revision, ((substeps, link_passes), collides)) in (1..).zip(runs) {
        // A grid without nodes is no skin.
        let field = if collides { &skin } else { &SdfGrid::new() };
        state
            .set_field(&gpu.device, &gpu.queue, field)
            .expect("the field of the body on the GPU");
        assert_eq!(state.collides(), collides);
        // Every measure starts from the garment as packed, at rest.
        state
            .sync(&gpu.device, &gpu.queue, revision, garment)
            .expect("the dress on the GPU");
        let plan = *state.plan().expect("planned");
        let settings = Settings {
            substeps,
            compression: COMPRESSION_SOFT,
            ..Settings::default()
        };
        state.set_uniforms(&gpu.queue, &Uniforms::new(&Fabric::TELA, &settings));
        let passes = Passes {
            substeps,
            link_passes,
        };
        let mut samples = Vec::with_capacity(FRAMES);
        for frame in 0..WARMUP + FRAMES {
            let mut encoder = gpu
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
            let writes = wgpu::ComputePassTimestampWrites {
                query_set: &queries,
                beginning_of_pass_write_index: Some(0),
                end_of_pass_write_index: Some(1),
            };
            assert!(state.encode_solve(&mut encoder, passes, Some(writes)));
            gpu.queue.submit([encoder.finish()]);
            wait(&gpu);
            if let Some(ms) = elapsed_ms(&gpu, &queries, &resolve)
                && frame >= WARMUP
            {
                samples.push(ms);
            }
        }
        samples.sort_by(f64::total_cmp);
        let median = samples.get(samples.len() / 2).copied().unwrap_or(f64::NAN);
        eprintln!(
            "{LABEL}, abito 44: {} vertices, {} triangles, {} colours, {} tapes, {}; \
             {} colours of links solved {link_passes} times; {substeps} substeps of {} \
             dispatches: median {median:.3} ms over {} of {FRAMES} steps",
            garment.vertex_count(),
            garment.triangle_count(),
            plan.colours(),
            garment.bands.len(),
            if collides {
                format!("a skin of {:?} nodes", skin.dims())
            } else {
                "no skin".to_owned()
            },
            plan.link_colours(),
            plan.dispatches_per_substep(link_passes, collides),
            samples.len(),
        );
    }
}
