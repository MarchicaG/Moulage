//! Times the `main` pass with a body and a 100 000-triangle garment and writes the median as
//! JSON (M4-T08: `gpu/main` within budget with the cloth drawn).
//!
//! ```text
//! cargo run -p mou-render --release --example main_cloth -- --frames 120 --out target/mou-bench/gpu_cloth.json
//! ```
//!
//! The scene stands for the app's frame at 1280×720 until the simulation draws a real
//! garment (T09): a body of revolution with the reference body's size (about 26 800
//! triangles, 1.7 m tall) and a closed tube 2 mm outside it from the knee to the chest,
//! 100 000 triangles, framed whole like the app's front view. The GPU is waited for
//! between frames, as in `mou-core`'s `headless` example.
//!
//! Output: `{"adapter","backend","timestampQuery","frames","gpuSamples","bodyTriangles",
//! "clothTriangles","passes":{"main":ms}}`, the time a median in milliseconds; without
//! timestamp queries `passes` is empty.

use std::f32::consts::TAU;
use std::fmt::Write as _;
use std::path::PathBuf;
use std::process::ExitCode;

use glam::{Vec3, Vec3A};
use mou_render::wgpu;
use mou_render::{
    BodyBuffers, ClothBuffers, ClothRest, FrameCx, FrameInput, Gpu, GpuRequest, GpuTimers,
    OffscreenTarget, PhysicalSize, Renderer, WgpuRenderer,
};

const SIZE: PhysicalSize = PhysicalSize::new(1280, 720);
const WARMUP: u32 = 10;
/// Rings and segments of the body: 2 · 116 · 116 = 26 912 triangles, the reference body's
/// 26 756 within one percent.
const BODY_RINGS: u32 = 116;
const BODY_SEGMENTS: u32 = 116;
/// Rings and segments of the garment: 2 · 250 · 200 = 100 000 triangles.
const CLOTH_RINGS: u32 = 250;
const CLOTH_SEGMENTS: u32 = 200;
/// Height of the body, mm; the origin is at mid-height.
const HEIGHT: f32 = 1700.0;
/// The garment's span in height, from the knee to the chest, mm.
const CLOTH_FROM: f32 = -450.0;
const CLOTH_TO: f32 = 350.0;
/// Depth of the body over its width.
const DEPTH_RATIO: f32 = 0.65;

/// Half-width of the body at height `y` (−850…850 mm): a smooth profile, 0 at both ends.
fn radius(y: f32) -> f32 {
    let t = (y / (HEIGHT / 2.0)).clamp(-1.0, 1.0);
    180.0 * (1.0 - t * t).sqrt() * (1.0 + 0.15 * (t * 6.0).cos())
}

/// A point on the surface of revolution at height `y`, angle `a`, `offset` mm outside.
fn surface(y: f32, angle: f32, offset: f32) -> (Vec3, Vec3) {
    let r = radius(y) + offset;
    let (sin, cos) = angle.sin_cos();
    let point = Vec3::new(r * cos, y, r * sin * DEPTH_RATIO);
    // Normal of the elliptic cross-section (the slope along y is ignored: timing only).
    let normal = Vec3::new(cos * DEPTH_RATIO, 0.0, sin).normalize();
    (point, normal)
}

/// A grid of `rings × segments` quads around the axis from `y0` to `y1`, closed around,
/// counter-clockwise from outside.
#[allow(clippy::cast_precision_loss)]
fn tube(
    rings: u32,
    segments: u32,
    y0: f32,
    y1: f32,
    offset: f32,
) -> (Vec<[f32; 4]>, Vec<[f32; 4]>, Vec<u32>) {
    let mut positions = Vec::new();
    let mut normals = Vec::new();
    for j in 0..=rings {
        let y = y0 + (y1 - y0) * j as f32 / rings as f32;
        for i in 0..segments {
            let (p, n) = surface(y, TAU * i as f32 / segments as f32, offset);
            positions.push(p.extend(1.0).to_array());
            normals.push(n.extend(0.0).to_array());
        }
    }
    let mut indices = Vec::new();
    for j in 0..rings {
        for i in 0..segments {
            let a = j * segments + i;
            let b = j * segments + (i + 1) % segments;
            let (c, d) = (b + segments, a + segments);
            indices.extend([a, d, c, a, c, b]);
        }
    }
    (positions, normals, indices)
}

fn median(values: &mut [f32]) -> Option<f32> {
    if values.is_empty() {
        return None;
    }
    values.sort_by(f32::total_cmp);
    Some(values[values.len() / 2])
}

fn main() -> ExitCode {
    let mut frames = 120u32;
    let mut out: Option<PathBuf> = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match (arg.as_str(), args.next()) {
            ("--frames", Some(v)) => match v.parse() {
                Ok(n) if n > 0 => frames = n,
                _ => {
                    eprintln!("--frames {v}: expected a positive number");
                    return ExitCode::FAILURE;
                }
            },
            ("--out", Some(v)) => out = Some(v.into()),
            _ => {
                eprintln!("usage: main_cloth [--frames N] [--out file.json]");
                return ExitCode::FAILURE;
            }
        }
    }

    let instance =
        wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let gpu = match pollster::block_on(Gpu::request(&instance, None, &GpuRequest::default())) {
        Ok(gpu) => gpu,
        Err(e) => {
            eprintln!("error: {e}");
            return ExitCode::FAILURE;
        }
    };
    let target = OffscreenTarget::new(&gpu, SIZE);
    let mut renderer = WgpuRenderer::new(&gpu, target.format(), SIZE);

    let (body_triangles, cloth_triangles) = set_scene(&gpu, &mut renderer);
    // The app's front view: the whole body in the frame.
    let eye = Vec3::new(0.0, 0.0, 2800.0);
    #[allow(clippy::cast_precision_loss)]
    let aspect = SIZE.width as f32 / SIZE.height as f32;
    #[allow(clippy::cast_precision_loss)]
    let input = FrameInput {
        view: glam::camera::rh::view::look_at_mat4(eye, Vec3::ZERO, Vec3::Y),
        proj: mou_math::perspective_reverse_z(40f32.to_radians(), aspect, 10.0),
        eye,
        viewport_px: [SIZE.width as f32, SIZE.height as f32],
        ..FrameInput::default()
    };

    let mut main_ms = measure(&gpu, &mut renderer, &target, &input, frames);
    let samples = main_ms.len();
    let mut json = String::new();
    let _ = write!(
        json,
        "{{\n  \"adapter\": {:?},\n  \"backend\": \"{}\",\n  \"timestampQuery\": {},\n  \
         \"frames\": {frames},\n  \"gpuSamples\": {samples},\n  \"bodyTriangles\": \
         {body_triangles},\n  \"clothTriangles\": {cloth_triangles},\n  \"passes\": {{",
        gpu.caps.adapter_name,
        gpu.caps.backend.to_str(),
        gpu.caps.timestamp_query,
    );
    if let Some(main) = median(&mut main_ms) {
        let _ = write!(json, " \"main\": {main:.4} ");
    }
    json.push_str("}\n}\n");
    print!("{json}");
    if let Some(out) = out {
        if let Some(dir) = out.parent().filter(|d| !d.as_os_str().is_empty())
            && let Err(e) = std::fs::create_dir_all(dir)
        {
            eprintln!("error: {}: {e}", dir.display());
            return ExitCode::FAILURE;
        }
        if let Err(e) = std::fs::write(&out, json) {
            eprintln!("error: {}: {e}", out.display());
            return ExitCode::FAILURE;
        }
    }
    ExitCode::SUCCESS
}

/// The body and the garment of the measure; returns their triangle counts.
fn set_scene(gpu: &Gpu, renderer: &mut WgpuRenderer) -> (usize, usize) {
    let half = HEIGHT / 2.0 - 1.0;
    let (positions, normals, indices) = tube(BODY_RINGS, BODY_SEGMENTS, -half, half, 0.0);
    let vec3a =
        |v: &[[f32; 4]]| -> Vec<Vec3A> { v.iter().map(|p| Vec3A::new(p[0], p[1], p[2])).collect() };
    let body_triangles = indices.len() / 3;
    renderer.set_body(Some(BodyBuffers::upload(
        &gpu.device,
        &gpu.queue,
        &vec3a(&positions),
        &vec3a(&normals),
        &indices,
    )));
    let (positions, normals, indices) =
        tube(CLOTH_RINGS, CLOTH_SEGMENTS, CLOTH_FROM, CLOTH_TO, 2.0);
    let rest: Vec<ClothRest> = positions
        .iter()
        .map(|p| ClothRest {
            uv: [p[0], p[1]],
            piece: 0,
            pad: 0,
        })
        .collect();
    let cloth_triangles = indices.len() / 3;
    renderer.set_cloth(Some(ClothBuffers::upload(
        &gpu.device,
        &gpu.queue,
        &positions,
        &normals,
        &rest,
        &indices,
    )));
    (body_triangles, cloth_triangles)
}

/// GPU times of the `main` pass over `frames` frames after a warm-up, in ms.
fn measure(
    gpu: &Gpu,
    renderer: &mut WgpuRenderer,
    target: &OffscreenTarget,
    input: &FrameInput,
    frames: u32,
) -> Vec<f32> {
    let mut timers = GpuTimers::new(gpu, 1);
    let mut main_ms = Vec::with_capacity(frames as usize);
    for i in 0..WARMUP + frames {
        timers.begin_frame();
        let mut encoder = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("main_cloth"),
            });
        renderer.render(
            &mut FrameCx {
                encoder: &mut encoder,
                target: target.view(),
                timers: &mut timers,
            },
            input,
        );
        timers.resolve(&mut encoder);
        gpu.queue.submit([encoder.finish()]);
        timers.end_frame(gpu);
        if let Err(e) = gpu.device.poll(wgpu::PollType::wait_indefinitely()) {
            eprintln!("warning: poll failed: {e}");
        }
        if i >= WARMUP
            && let Some(main) = timers.latest().iter().find(|t| t.label == "main")
        {
            main_ms.push(main.gpu_ms);
        }
    }
    main_ms
}
