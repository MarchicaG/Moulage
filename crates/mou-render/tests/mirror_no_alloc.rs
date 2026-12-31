//! The reflected half (M3-T12) allocates nothing of its own per frame.
//!
//! wgpu allocates inside every drawing frame, and on Metal about one heap block per render
//! command it records (measured: a frame of body, pieces and lines is 73 blocks, 66 without
//! the pieces' draw, 51 with nothing to draw). The mirror records five commands more (two
//! `set_bind_group`, one `set_pipeline`, two draws: no buffer is bound twice), so a frame
//! with it may allocate up to [`MIRROR_COMMANDS`] blocks more, and the test checks that the
//! difference is the same whatever the scene size and whether the camera moves (the
//! globals of both halves are rewritten in one `write_buffer`): nothing grows with the
//! data, nothing comes from our code.
//!
//! A test binary of its own with a single test: dhat counts every block of the process.
//! Without a GPU adapter it prints a warning and passes, unless `MOU_REQUIRE_GPU=1` is set.
#![cfg(not(target_arch = "wasm32"))]

#[path = "../../../tests/alloc/alone.rs"]
mod alone;

use glam::{Vec3, Vec3A};
use mou_render::wgpu;
use mou_render::{
    BodyBuffers, FrameCx, FrameInput, Gpu, GpuError, GpuRequest, GpuTimers, LINE_BUFFER_USAGES,
    LINE_INSTANCE_SIZE, LineBuffers, LineInstance, OffscreenTarget, PhysicalSize, PieceBuffers,
    Renderer, WgpuRenderer,
};

fn blocks() -> u64 {
    dhat::HeapStats::get().total_blocks
}

const SIZE: u32 = 128;
const WARM_UP: u32 = 60;
/// Render commands the mirror adds to the `main` pass.
const MIRROR_COMMANDS: u64 = 5;
const FRAMES: u32 = 300;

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
    let eye = Vec3::new(500.0 * angle.sin(), 100.0, 500.0 * angle.cos());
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

/// A strip of `n` quads along +X at `z`: enough for the body, a piece, the lines.
fn strip(n: u32, z: f32) -> (Vec<Vec3A>, Vec<u32>) {
    let mut points = Vec::new();
    for i in 0..=n {
        #[allow(clippy::cast_precision_loss)]
        let x = i as f32 * 10.0;
        points.extend([Vec3A::new(x, 0.0, z), Vec3A::new(x, 50.0, z)]);
    }
    let indices = (0..n)
        .flat_map(|i| {
            let a = 2 * i;
            [a, a + 2, a + 3, a, a + 3, a + 1]
        })
        .collect();
    (points, indices)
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

/// Blocks allocated by `FRAMES` frames after a warm-up; the camera moves every frame if
/// `moving`, stays at frame 0 otherwise.
fn frames(gpu: &Gpu, renderer: &mut WgpuRenderer, target: &OffscreenTarget, moving: bool) -> u64 {
    let at = |i: u32| if moving { i } else { 0 };
    for i in 0..WARM_UP {
        frame(gpu, renderer, target, at(i));
    }
    (WARM_UP..WARM_UP + FRAMES)
        .map(|i| frame(gpu, renderer, target, at(i)))
        .sum()
}

/// A scene of `quads` piece quads and `lines` line instances over a body strip.
fn set_scene(gpu: &Gpu, renderer: &mut WgpuRenderer, quads: u32, lines: u32) {
    let (points, indices) = strip(quads.max(40), 0.0);
    let normals = vec![Vec3A::Z; points.len()];
    renderer.set_body(Some(BodyBuffers::upload(
        &gpu.device,
        &gpu.queue,
        &points,
        &normals,
        &indices,
    )));
    let (points, indices) = strip(quads, 1.0);
    let normals = vec![Vec3A::Z; points.len()];
    let colors = vec![[0, 0, 255, 200]; points.len()];
    renderer.set_pieces(Some(PieceBuffers::upload(
        &gpu.device,
        &gpu.queue,
        &points,
        &normals,
        &colors,
        &indices,
    )));
    let instances: Vec<LineInstance> = (0..lines)
        .map(|i| {
            #[allow(clippy::cast_precision_loss)]
            let x = (i % 80) as f32 * 5.0;
            LineInstance {
                a: [x, 25.0, 1.0],
                width_px: 3.0,
                b: [x + 5.0, 25.0, 1.0],
                color: [255, 0, 0, 255],
            }
        })
        .collect();
    let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("test.lines"),
        size: u64::from(lines) * LINE_INSTANCE_SIZE,
        usage: LINE_BUFFER_USAGES,
        mapped_at_creation: false,
    });
    gpu.queue
        .write_buffer(&buffer, 0, bytemuck::cast_slice(&instances));
    renderer.set_lines(Some(LineBuffers {
        instances: buffer,
        count: lines,
    }));
    renderer.set_unmirrored_lines(lines / 8);
}

fn main() {
    alone::run(the_mirror_allocates_only_what_wgpu_takes_for_its_commands);
}

fn the_mirror_allocates_only_what_wgpu_takes_for_its_commands() {
    let _profiler = dhat::Profiler::builder().testing().build();
    let Some(gpu) = gpu_or_skip() else {
        return;
    };
    let size = PhysicalSize::new(SIZE, SIZE);
    let target = OffscreenTarget::new(&gpu, size);
    let mut renderer = WgpuRenderer::new(&gpu, target.format(), size);

    let mut extra = Vec::new();
    for (quads, lines) in [(10, 64), (2000, 4096)] {
        set_scene(&gpu, &mut renderer, quads, lines);
        for moving in [false, true] {
            renderer.set_mirror(false);
            let off = frames(&gpu, &mut renderer, &target, moving);
            renderer.set_mirror(true);
            let on = frames(&gpu, &mut renderer, &target, moving);
            eprintln!(
                "{quads} quads, {lines} lines, camera moving {moving}: blocks per {FRAMES} \
                 frames, mirror off {off}, on {on}"
            );
            assert!(
                on <= off + u64::from(FRAMES) * MIRROR_COMMANDS,
                "the mirror allocates more than its commands: {on} blocks with it, {off} without"
            );
            extra.push(on.saturating_sub(off));
        }
    }
    assert!(
        extra.iter().all(|&e| e == extra[0]),
        "the mirror's allocations depend on the scene or the camera: {extra:?}"
    );
}
