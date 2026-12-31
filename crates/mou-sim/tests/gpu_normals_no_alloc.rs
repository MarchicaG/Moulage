//! Recording the normals pass (M4-T10) allocates nothing of its own.
//!
//! wgpu allocates inside every pass it records (the pass itself, its label, about one heap
//! block per command; see `mou-render/tests/cloth_no_alloc.rs`). `Normals::encode` records
//! a pass of three commands and creates no buffer nor bind group: measured on Metal
//! (Apple M6), wgpu takes [`PASS_BLOCKS`] blocks for it. The count must not depend on the
//! size of the garment: nothing grows with the data, nothing comes from our code.
//!
//! A test binary of its own with a single test: dhat counts every block of the process.
//! Without a GPU adapter it prints a warning and passes, unless `MOU_REQUIRE_GPU=1` is set.
#![cfg(all(feature = "gpu", not(target_arch = "wasm32")))]
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::float_cmp
)]

#[path = "../../../tests/alloc/alone.rs"]
mod alone;
mod cpu_common;
mod gpu_common;

use cpu_common::{Diagonals, Sheet};
use gpu_common::{Gpu, NormalsSet, gpu_or_skip};
use mou_sim::gpu::normals::Normals;
use mou_sim::pack::write_normals;

fn blocks() -> u64 {
    dhat::HeapStats::get().total_blocks
}

const WARM_UP: u32 = 30;
const FRAMES: u32 = 200;
/// Heap blocks wgpu takes to record the pass (measured, see above).
const PASS_BLOCKS: u64 = 4;

/// The buffers of a flat lattice of `n × n` squares, the table built here.
fn lattice(gpu: &Gpu, n: usize) -> NormalsSet {
    let sheet = Sheet::new(n, n, 10.0, Diagonals::Alternate);
    let positions: Vec<[f32; 4]> = sheet
        .xy
        .iter()
        .map(|p| [p.x as f32, p.y as f32, 0.0, 1.0])
        .collect();
    let mut rows = vec![Vec::new(); positions.len()];
    for (corner, &v) in sheet.tris.iter().enumerate() {
        rows[v as usize].push(corner as u32);
    }
    let mut offsets = vec![0_u32];
    for row in &rows {
        offsets.push(offsets[offsets.len() - 1] + row.len() as u32);
    }
    let entries = rows.concat();
    let mut cpu = Vec::new();
    write_normals(&positions, &sheet.tris, &offsets, &entries, &mut cpu);
    assert!(cpu.iter().all(|n| *n == [0.0, 0.0, 1.0, 0.0]));
    NormalsSet::upload(gpu, &positions, &sheet.tris, &offsets, &entries, 0)
}

/// Blocks allocated by recording the pass `FRAMES` times, after a warm-up.
fn recorded(gpu: &Gpu, normals: &Normals, set: &NormalsSet) -> u64 {
    let bindings = set.bind(gpu, normals);
    let mut total = 0;
    for i in 0..WARM_UP + FRAMES {
        let mut encoder = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("test"),
            });
        let start = blocks();
        normals.encode(&mut encoder, &bindings, None);
        let allocated = blocks() - start;
        gpu.queue.submit([encoder.finish()]);
        gpu.device
            .poll(wgpu::PollType::wait_indefinitely())
            .expect("poll");
        if i >= WARM_UP {
            total += allocated;
        }
    }
    total
}

fn main() {
    alone::run(recording_the_pass_allocates_only_what_wgpu_takes_for_its_commands);
}

fn recording_the_pass_allocates_only_what_wgpu_takes_for_its_commands() {
    let _profiler = dhat::Profiler::builder().testing().build();
    let Some(gpu) = gpu_or_skip() else {
        return;
    };
    let normals = Normals::new(&gpu.device);
    // 9 vertices, then about 50 000.
    let counts: Vec<u64> = [2, 223]
        .into_iter()
        .map(|n| {
            let set = lattice(&gpu, n);
            let total = recorded(&gpu, &normals, &set);
            eprintln!(
                "{} vertices: {total} blocks per {FRAMES} passes",
                set.vertex_count
            );
            total
        })
        .collect();
    assert!(
        counts[0] <= u64::from(FRAMES) * PASS_BLOCKS,
        "the pass allocates more than its commands: {counts:?}"
    );
    assert_eq!(
        counts[0], counts[1],
        "the allocations of the pass depend on the size of the garment"
    );
}
