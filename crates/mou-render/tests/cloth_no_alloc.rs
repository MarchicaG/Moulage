//! The cloth pass (M4-T08) allocates nothing of its own per frame.
//!
//! wgpu allocates inside every drawing frame, about one heap block per render command on
//! Metal (see `mirror_no_alloc.rs`). Drawing the cloth records eight commands (pipeline,
//! bind group, four vertex buffers, index buffer, draw) and creates no buffer nor bind
//! group; measured on Metal (Apple M6), wgpu takes [`CLOTH_BLOCKS`] blocks for them, two
//! more than the commands (8 for 7 before the fourth vertex buffer of M7, then 10 for 8). A frame with the cloth may allocate
//! up to that many blocks more than without it, and the difference must not depend on the
//! garment's size: nothing grows with the data, nothing comes from our code.
//!
//! A test binary of its own with a single test: dhat counts every block of the process.
//! Without a GPU adapter it prints a warning and passes, unless `MOU_REQUIRE_GPU=1` is set.
#![cfg(not(target_arch = "wasm32"))]

#[path = "../../../tests/alloc/alone.rs"]
mod alone;

use glam::{Vec3, Vec3A};
use mou_render::wgpu;
use mou_render::{
    BodyBuffers, ClothBuffers, ClothRest, FrameCx, FrameInput, Gpu, GpuError, GpuRequest,
    GpuTimers, OffscreenTarget, PhysicalSize, Renderer, WgpuRenderer,
};

fn blocks() -> u64 {
    dhat::HeapStats::get().total_blocks
}

const SIZE: u32 = 128;
const WARM_UP: u32 = 60;
const FRAMES: u32 = 300;
/// Heap blocks wgpu takes per frame for the cloth's commands (measured, see above).
const CLOTH_BLOCKS: u64 = 10;

fn gpu_or_skip() -> Option<Gpu> {
    let instance =
        wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    match pollster::block_on(Gpu::request(&instance, None, &GpuRequest::default())) {
        Ok(gpu) => Some(gpu),
        Err(GpuError::NoAdapter) if std::env::var("MOU_REQUIRE_GPU").as_deref() != Ok("1") => {
            eprintln!("warning: no GPU adapter, skipping (set MOU_REQUIRE_GPU=1 to fail)");
            None
        }
        Err(e) => panic!("GPU required but unavailable: {e}"),
    }
}

/// A camera on a circle around the origin, a new one for every `i`.
fn orbiting(i: u32) -> FrameInput {
    #[allow(clippy::cast_precision_loss)]
    let angle = i as f32 * 0.01;
    let eye = Vec3::new(800.0 * angle.sin(), 100.0, 800.0 * angle.cos());
    #[allow(clippy::cast_precision_loss)]
    let px = SIZE as f32;
    FrameInput {
        view: glam::camera::rh::view::look_at_mat4(eye, Vec3::ZERO, Vec3::Y),
        proj: mou_math::perspective_reverse_z(0.7, 1.0, 10.0),
        eye,
        viewport_px: [px, px],
        ..FrameInput::default()
    }
}

/// A flat grid of `n × n` quads, 400 mm wide, at `z`: `2 n²` triangles.
fn grid(n: u32, z: f32) -> (Vec<[f32; 4]>, Vec<u32>) {
    let mut points = Vec::new();
    #[allow(clippy::cast_precision_loss)]
    let step = 400.0 / n as f32;
    for j in 0..=n {
        for i in 0..=n {
            #[allow(clippy::cast_precision_loss)]
            points.push([-200.0 + i as f32 * step, -200.0 + j as f32 * step, z, 1.0]);
        }
    }
    let row = n + 1;
    let indices = (0..n)
        .flat_map(|j| (0..n).map(move |i| j * row + i))
        .flat_map(|a| [a, a + 1, a + row + 1, a, a + row + 1, a + row])
        .collect();
    (points, indices)
}

fn cloth(gpu: &Gpu, n: u32) -> ClothBuffers {
    let (points, indices) = grid(n, 10.0);
    let normals = vec![[0.0, 0.0, 1.0, 0.0]; points.len()];
    let rest = vec![ClothRest::default(); points.len()];
    ClothBuffers::upload(&gpu.device, &gpu.queue, &points, &normals, &rest, &indices)
}

fn frame(gpu: &Gpu, renderer: &mut WgpuRenderer, target: &OffscreenTarget, i: u32) -> u64 {
    let start = blocks();
    let mut timers = GpuTimers::inert();
    let mut encoder = gpu
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("test"),
        });
    renderer.render(
        &mut FrameCx {
            encoder: &mut encoder,
            target: target.view(),
            timers: &mut timers,
        },
        &orbiting(i),
    );
    gpu.queue.submit([encoder.finish()]);
    let allocated = blocks() - start;
    gpu.device
        .poll(wgpu::PollType::wait_indefinitely())
        .expect("poll");
    allocated
}

fn frames(gpu: &Gpu, renderer: &mut WgpuRenderer, target: &OffscreenTarget) -> u64 {
    for i in 0..WARM_UP {
        frame(gpu, renderer, target, i);
    }
    (WARM_UP..WARM_UP + FRAMES)
        .map(|i| frame(gpu, renderer, target, i))
        .sum()
}

fn main() {
    alone::run(the_cloth_allocates_only_what_wgpu_takes_for_its_commands);
}

fn the_cloth_allocates_only_what_wgpu_takes_for_its_commands() {
    let _profiler = dhat::Profiler::builder().testing().build();
    let Some(gpu) = gpu_or_skip() else {
        return;
    };
    let size = PhysicalSize::new(SIZE, SIZE);
    let target = OffscreenTarget::new(&gpu, size);
    let mut renderer = WgpuRenderer::new(&gpu, target.format(), size);
    let (points, indices) = grid(40, 0.0);
    let points: Vec<Vec3A> = points
        .iter()
        .map(|p| Vec3A::new(p[0], p[1], p[2]))
        .collect();
    renderer.set_body(Some(BodyBuffers::upload(
        &gpu.device,
        &gpu.queue,
        &points,
        &vec![Vec3A::Z; points.len()],
        &indices,
    )));

    renderer.set_cloth(None);
    let off = frames(&gpu, &mut renderer, &target);
    let mut extra = Vec::new();
    // 8 triangles, then about 100 000 (2 · 224²).
    for n in [2, 224] {
        renderer.set_cloth(Some(cloth(&gpu, n)));
        let on = frames(&gpu, &mut renderer, &target);
        eprintln!(
            "{} cloth triangles: blocks per {FRAMES} frames, off {off}, on {on}",
            2 * n * n
        );
        assert!(
            on <= off + u64::from(FRAMES) * CLOTH_BLOCKS,
            "the cloth allocates more than its commands: {on} blocks with it, {off} without"
        );
        extra.push(on.saturating_sub(off));
    }
    assert!(
        extra.iter().all(|&e| e == extra[0]),
        "the cloth's allocations depend on its size: {extra:?}"
    );
}
