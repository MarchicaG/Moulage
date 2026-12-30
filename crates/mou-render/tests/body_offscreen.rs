//! Renders body meshes offscreen through the `main` pass (MSAA, reversed depth) and checks
//! pixels after sRGB encoding.
//!
//! Without a GPU adapter the tests print a warning and pass, unless `MOU_REQUIRE_GPU=1`
//! is set.
#![cfg(not(target_arch = "wasm32"))]

use glam::Vec3;
use mou_render::wgpu;
use mou_render::{
    BodyBuffers, FrameCx, FrameInput, Gpu, GpuError, GpuRequest, GpuTimers, OffscreenTarget,
    PhysicalSize, Renderer, WgpuRenderer,
};

const SIZE: u32 = 64;
const BACKGROUND: [f32; 4] = [0.02, 0.025, 0.03, 1.0];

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

fn linear_to_srgb8(c: f32) -> u8 {
    let s = if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    };
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let v = (s.clamp(0.0, 1.0) * 255.0).round() as u8;
    v
}

fn srgb8(linear: [f32; 4]) -> [u8; 3] {
    [
        linear_to_srgb8(linear[0]),
        linear_to_srgb8(linear[1]),
        linear_to_srgb8(linear[2]),
    ]
}

struct Image {
    pixels: Vec<u8>,
    width: u32,
}

impl Image {
    fn rgb(&self, x: u32, y: u32) -> [u8; 3] {
        let i = ((y * self.width + x) * 4) as usize;
        [self.pixels[i], self.pixels[i + 1], self.pixels[i + 2]]
    }

    fn luma(&self, x: u32, y: u32) -> u32 {
        self.rgb(x, y).iter().map(|&c| u32::from(c)).sum()
    }
}

fn close(a: [u8; 3], b: [u8; 3], tolerance: u8) -> bool {
    a.iter().zip(b).all(|(x, y)| x.abs_diff(y) <= tolerance)
}

/// Camera on +Z looking at the origin (the front view of D15), 40° vertical field.
fn camera(distance: f32, size: u32) -> FrameInput {
    let eye = Vec3::new(0.0, 0.0, distance);
    #[allow(clippy::cast_precision_loss)]
    let px = size as f32;
    FrameInput {
        view: glam::camera::rh::view::look_at_mat4(eye, Vec3::ZERO, Vec3::Y),
        proj: mou_math::perspective_reverse_z(40f32.to_radians(), 1.0, 10.0),
        eye,
        viewport_px: [px, px],
        px_scale: 1.0,
        clear_color: BACKGROUND,
        light_dir: Vec3::Z,
        ..FrameInput::default()
    }
}

/// Flat-shaded triangle soup: three vertices per triangle, each with the face normal
/// (or `normals[i]` if given), indices `0..n`.
fn upload(gpu: &Gpu, triangles: &[[Vec3; 3]], normals: Option<&[Vec3]>) -> BodyBuffers {
    let mut positions = Vec::new();
    let mut normal_data = Vec::new();
    for (i, t) in triangles.iter().enumerate() {
        let n = normals.map_or_else(|| (t[1] - t[0]).cross(t[2] - t[0]).normalize(), |n| n[i]);
        for p in t {
            positions.push(p.extend(0.0).to_array());
            normal_data.push(n.extend(0.0).to_array());
        }
    }
    let count = u32::try_from(positions.len()).expect("small mesh");
    let body = BodyBuffers::create(&gpu.device, count, count);
    let indices: Vec<u32> = (0..count).collect();
    gpu.queue
        .write_buffer(&body.positions, 0, bytemuck::cast_slice(&positions));
    gpu.queue
        .write_buffer(&body.normals, 0, bytemuck::cast_slice(&normal_data));
    gpu.queue
        .write_buffer(&body.indices, 0, bytemuck::cast_slice(&indices));
    body
}

fn render_and_read(
    gpu: &Gpu,
    renderer: &mut WgpuRenderer,
    target: &OffscreenTarget,
    input: &FrameInput,
) -> Image {
    let scope = gpu.device.push_error_scope(wgpu::ErrorFilter::Validation);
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
        input,
    );
    target.copy_to_readback(&mut encoder);
    gpu.queue.submit([encoder.finish()]);
    let error = pollster::block_on(scope.pop());
    assert!(error.is_none(), "validation error: {error:?}");
    Image {
        pixels: pollster::block_on(target.read_pixels(gpu)).expect("readback"),
        width: target.size().width,
    }
}

fn setup(gpu: &Gpu) -> (OffscreenTarget, WgpuRenderer) {
    let size = PhysicalSize::new(SIZE, SIZE);
    let target = OffscreenTarget::new(gpu, size);
    let renderer = WgpuRenderer::new(gpu, target.format(), size);
    (target, renderer)
}

/// Regular tetrahedron centred on the origin, counter-clockwise from outside.
fn tetrahedron(radius: f32) -> Vec<[Vec3; 3]> {
    let v = [
        Vec3::new(1.0, 1.0, 1.0),
        Vec3::new(1.0, -1.0, -1.0),
        Vec3::new(-1.0, 1.0, -1.0),
        Vec3::new(-1.0, -1.0, 1.0),
    ]
    .map(|p| p.normalize() * radius);
    let faces = [[0, 1, 2], [0, 3, 1], [0, 2, 3], [1, 3, 2]];
    faces
        .iter()
        .map(|f| {
            let t = [v[f[0]], v[f[1]], v[f[2]]];
            // Orient outwards: the normal points away from the centre.
            let n = (t[1] - t[0]).cross(t[2] - t[0]);
            if n.dot(t[0] + t[1] + t[2]) < 0.0 {
                [t[0], t[2], t[1]]
            } else {
                t
            }
        })
        .collect()
}

#[test]
fn tetrahedron_is_lit_over_the_background() {
    let Some(gpu) = gpu_or_skip() else {
        return;
    };
    eprintln!(
        "adapter: {} ({:?})",
        gpu.caps.adapter_name, gpu.caps.backend
    );
    let (target, mut renderer) = setup(&gpu);
    assert_eq!(renderer.sample_count(), mou_render::MSAA_SAMPLES);
    renderer.set_body(Some(upload(&gpu, &tetrahedron(100.0), None)));

    let image = render_and_read(&gpu, &mut renderer, &target, &camera(500.0, SIZE));
    let background = srgb8(BACKGROUND);
    let centre = image.rgb(SIZE / 2, SIZE / 2);
    assert!(
        !close(centre, background, 20) && centre.iter().all(|&c| c > 80),
        "centre is not a lit body: {centre:?}"
    );
    for (x, y) in [(0, 0), (SIZE - 1, 0), (0, SIZE - 1), (SIZE - 1, SIZE - 1)] {
        assert!(
            close(image.rgb(x, y), background, 1),
            "corner ({x}, {y}) is not background: {:?}",
            image.rgb(x, y)
        );
    }
}

#[test]
fn nearer_of_two_overlapping_triangles_wins_in_either_order() {
    let Some(gpu) = gpu_or_skip() else {
        return;
    };
    let (target, mut renderer) = setup(&gpu);
    let triangle = |z: f32| {
        [
            Vec3::new(-150.0, -150.0, z),
            Vec3::new(150.0, -150.0, z),
            Vec3::new(0.0, 150.0, z),
        ]
    };
    // Same colour for both (one body colour): the near one faces the light (bright), the
    // far one faces away from it (ambient only).
    let near = (triangle(50.0), Vec3::Z);
    let far = (triangle(-50.0), -Vec3::Z);
    let input = camera(600.0, SIZE);

    let mut lumas = Vec::new();
    for order in [[near, far], [far, near]] {
        let triangles = order.map(|(t, _)| t);
        let normals = order.map(|(_, n)| n);
        renderer.set_body(Some(upload(&gpu, &triangles, Some(&normals))));
        let image = render_and_read(&gpu, &mut renderer, &target, &input);
        lumas.push(image.luma(SIZE / 2, SIZE / 2));
    }

    // Reference: the far triangle alone.
    renderer.set_body(Some(upload(&gpu, &[far.0], Some(&[far.1]))));
    let far_alone = render_and_read(&gpu, &mut renderer, &target, &input).luma(SIZE / 2, SIZE / 2);

    assert_eq!(lumas[0], lumas[1], "draw order changed the result");
    assert!(
        lumas[0] > far_alone + 60,
        "the near (lit) triangle should win: {} vs far alone {far_alone}",
        lumas[0]
    );
}

#[test]
fn resizing_to_zero_and_back_draws_again() {
    let Some(gpu) = gpu_or_skip() else {
        return;
    };
    let (mut target, mut renderer) = setup(&gpu);
    renderer.set_body(Some(upload(&gpu, &tetrahedron(100.0), None)));
    let input = camera(500.0, SIZE);

    renderer.resize(PhysicalSize::new(0, 0));
    // Nothing is drawn on a zero-area target; the offscreen texture keeps 1 px.
    let _ = render_and_read(&gpu, &mut renderer, &target, &input);
    renderer.resize(PhysicalSize::new(0, 40));
    let _ = render_and_read(&gpu, &mut renderer, &target, &input);

    let size = PhysicalSize::new(SIZE * 2, SIZE * 2);
    target.resize(&gpu, size);
    renderer.resize(size);
    let image = render_and_read(&gpu, &mut renderer, &target, &camera(500.0, SIZE * 2));
    let centre = image.rgb(SIZE, SIZE);
    assert!(
        !close(centre, srgb8(BACKGROUND), 20),
        "body missing after resize: {centre:?}"
    );
    assert!(close(image.rgb(0, 0), srgb8(BACKGROUND), 1));
}

#[test]
fn removing_the_body_falls_back_to_the_m0_path() {
    let Some(gpu) = gpu_or_skip() else {
        return;
    };
    let (target, mut renderer) = setup(&gpu);
    renderer.set_body(Some(upload(&gpu, &tetrahedron(100.0), None)));
    let _ = render_and_read(&gpu, &mut renderer, &target, &camera(500.0, SIZE));
    renderer.set_body(None);
    let image = render_and_read(&gpu, &mut renderer, &target, &camera(500.0, SIZE));
    // No position source either: only the clear colour.
    assert!(close(image.rgb(SIZE / 2, SIZE / 2), srgb8(BACKGROUND), 1));
}
