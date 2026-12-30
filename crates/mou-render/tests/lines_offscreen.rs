//! Renders lines over a body offscreen through the `main` pass and checks pixels: depth
//! test, bias, width and node discs.
//!
//! Without a GPU adapter the tests print a warning and pass, unless `MOU_REQUIRE_GPU=1`
//! is set.
#![cfg(not(target_arch = "wasm32"))]

use glam::{Mat4, Vec2, Vec3};
use mou_render::wgpu;
use mou_render::{
    BodyBuffers, FrameCx, FrameInput, Gpu, GpuError, GpuRequest, GpuTimers, LINE_BUFFER_USAGES,
    LINE_INSTANCE_SIZE, LineBuffers, LineInstance, OffscreenTarget, PhysicalSize, Renderer,
    WgpuRenderer,
};

const SIZE: u32 = 128;
const BACKGROUND: [f32; 4] = [0.02, 0.025, 0.03, 1.0];
const RED: [u8; 4] = [255, 0, 0, 255];
/// sRGB red of a pixel half covered by [`RED`] over a dark background: linear 0.5.
const HALF_RED_SRGB: u8 = 188;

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

struct Image {
    pixels: Vec<u8>,
    width: u32,
}

impl Image {
    fn rgb(&self, x: u32, y: u32) -> [u8; 3] {
        let i = ((y * self.width + x) * 4) as usize;
        [self.pixels[i], self.pixels[i + 1], self.pixels[i + 2]]
    }

    /// The pixel is mostly line: red, little green (the body is grey).
    fn is_line(&self, x: u32, y: u32) -> bool {
        let [r, g, _] = self.rgb(x, y);
        r >= HALF_RED_SRGB && g < r / 2
    }
}

/// Camera on +Z looking at the origin, 40° vertical field.
fn camera(distance: f32) -> FrameInput {
    let eye = Vec3::new(0.0, 0.0, distance);
    #[allow(clippy::cast_precision_loss)]
    let px = SIZE as f32;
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

/// A square of side 600 mm through the origin, facing `rotation * +Z`.
fn plane(gpu: &Gpu, rotation: Mat4) -> BodyBuffers {
    let corners = [
        (-300.0, -300.0),
        (300.0, -300.0),
        (300.0, 300.0),
        (-300.0, 300.0),
    ];
    let positions: Vec<[f32; 4]> = corners
        .iter()
        .map(|&(x, y)| {
            rotation
                .transform_point3(Vec3::new(x, y, 0.0))
                .extend(0.0)
                .to_array()
        })
        .collect();
    let normal = rotation.transform_vector3(Vec3::Z).extend(0.0).to_array();
    let normals = [normal; 4];
    let indices: [u32; 6] = [0, 1, 2, 0, 2, 3];
    let body = BodyBuffers::create(&gpu.device, 4, 6);
    gpu.queue
        .write_buffer(&body.positions, 0, bytemuck::cast_slice(&positions));
    gpu.queue
        .write_buffer(&body.normals, 0, bytemuck::cast_slice(&normals));
    gpu.queue
        .write_buffer(&body.indices, 0, bytemuck::cast_slice(&indices));
    body
}

fn lines(gpu: &Gpu, instances: &[LineInstance]) -> LineBuffers {
    let count = u32::try_from(instances.len()).expect("few lines");
    let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("test.lines"),
        size: u64::from(count.max(1)) * LINE_INSTANCE_SIZE,
        usage: LINE_BUFFER_USAGES,
        mapped_at_creation: false,
    });
    gpu.queue
        .write_buffer(&buffer, 0, bytemuck::cast_slice(instances));
    LineBuffers {
        instances: buffer,
        count,
    }
}

fn segment(a: Vec3, b: Vec3, width_px: f32) -> LineInstance {
    LineInstance {
        a: a.to_array(),
        width_px,
        b: b.to_array(),
        color: RED,
    }
}

fn setup(gpu: &Gpu) -> (OffscreenTarget, WgpuRenderer) {
    let size = PhysicalSize::new(SIZE, SIZE);
    let target = OffscreenTarget::new(gpu, size);
    let renderer = WgpuRenderer::new(gpu, target.format(), size);
    (target, renderer)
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
        width: SIZE,
    }
}

/// Pixel coordinates of `p` (top-left origin).
fn to_px(input: &FrameInput, p: Vec3) -> Vec2 {
    let viewport = Vec2::from(input.viewport_px);
    mou_math::project_to_px(input.view_proj(), p, viewport)
        .expect("in front of the camera")
        .0
}

/// Rows covered by the line in column `x`.
fn covered_rows(image: &Image, x: u32) -> u32 {
    (0..SIZE).map(|y| u32::from(image.is_line(x, y))).sum()
}

#[test]
fn line_in_front_of_the_body_shows_and_behind_it_does_not() {
    let Some(gpu) = gpu_or_skip() else {
        return;
    };
    let (target, mut renderer) = setup(&gpu);
    renderer.set_body(Some(plane(&gpu, Mat4::IDENTITY)));
    let input = camera(500.0);
    let c = SIZE / 2;

    let across = |z: f32| segment(Vec3::new(-100.0, 0.0, z), Vec3::new(100.0, 0.0, z), 6.0);
    renderer.set_lines(Some(lines(&gpu, &[across(20.0)])));
    let image = render_and_read(&gpu, &mut renderer, &target, &input);
    assert!(
        image.is_line(c, c),
        "front line hidden: {:?}",
        image.rgb(c, c)
    );

    // 30 mm behind the surface: more than the bias (1 mm + ~11 mm for a 6 px line here).
    renderer.set_lines(Some(lines(&gpu, &[across(-30.0)])));
    let image = render_and_read(&gpu, &mut renderer, &target, &input);
    for x in 0..SIZE {
        assert!(
            !image.is_line(x, c) && !image.is_line(x, c - 1),
            "line behind the body visible at x = {x}: {:?}",
            image.rgb(x, c)
        );
    }
}

#[test]
fn line_lying_on_the_surface_is_visible_along_its_whole_length() {
    let Some(gpu) = gpu_or_skip() else {
        return;
    };
    let (target, mut renderer) = setup(&gpu);
    let input = camera(500.0);
    // Facing the camera, then turned 40° about Y: the line runs along the slope.
    for degrees in [0.0f32, 40.0] {
        let rotation = Mat4::from_rotation_y(degrees.to_radians());
        renderer.set_body(Some(plane(&gpu, rotation)));
        let start = rotation.transform_point3(Vec3::new(-120.0, 10.0, 0.0));
        let end = rotation.transform_point3(Vec3::new(120.0, -10.0, 0.0));
        for width in [2.0, 8.0] {
            renderer.set_lines(Some(lines(&gpu, &[segment(start, end, width)])));
            let image = render_and_read(&gpu, &mut renderer, &target, &input);
            let (start_px, end_px) = (to_px(&input, start), to_px(&input, end));
            for i in 0..=100u8 {
                let at = start_px.lerp(end_px, f32::from(i) / 100.0);
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                let (x, y) = (at.x as u32, at.y as u32);
                assert!(
                    image.is_line(x, y),
                    "{degrees}° plane, {width} px: line hidden at ({x}, {y}): {:?}",
                    image.rgb(x, y)
                );
            }
        }
    }
}

#[test]
fn line_width_matches_css_pixels_times_scale() {
    let Some(gpu) = gpu_or_skip() else {
        return;
    };
    let (target, mut renderer) = setup(&gpu);
    let c = SIZE / 2;
    for (width, scale) in [(10.0f32, 1.0f32), (3.0, 1.0), (10.0, 2.0), (4.5, 2.0)] {
        let input = FrameInput {
            px_scale: scale,
            ..camera(500.0)
        };
        let line = segment(
            Vec3::new(-150.0, 0.0, 0.0),
            Vec3::new(150.0, 0.0, 0.0),
            width,
        );
        renderer.set_lines(Some(lines(&gpu, &[line])));
        let image = render_and_read(&gpu, &mut renderer, &target, &input);
        let expected = width * scale;
        for x in [c / 2, c, c + c / 2] {
            let rows = covered_rows(&image, x);
            assert!(
                (f32::from(u16::try_from(rows).unwrap()) - expected).abs() <= 1.0,
                "{width} CSS px at scale {scale}: {rows} rows at x = {x}, expected {expected} ± 1"
            );
        }
    }
}

#[test]
fn zero_length_segment_is_a_disc() {
    let Some(gpu) = gpu_or_skip() else {
        return;
    };
    let (target, mut renderer) = setup(&gpu);
    let input = camera(500.0);
    let node = segment(Vec3::ZERO, Vec3::ZERO, 20.0);
    renderer.set_lines(Some(lines(&gpu, &[node])));
    let image = render_and_read(&gpu, &mut renderer, &target, &input);

    let mut area = 0u32;
    let (mut min, mut max) = ([SIZE; 2], [0u32; 2]);
    for y in 0..SIZE {
        for x in 0..SIZE {
            if image.is_line(x, y) {
                area += 1;
                min = [min[0].min(x), min[1].min(y)];
                max = [max[0].max(x), max[1].max(y)];
            }
        }
    }
    // Radius 10 px: area π·100 ≈ 314, a 20 × 20 bounding box, centred.
    assert!((290..=340).contains(&area), "disc area {area}");
    for axis in 0..2 {
        let extent = max[axis] - min[axis] + 1;
        assert!(
            (19..=21).contains(&extent),
            "extent {extent} on axis {axis}"
        );
        let centre = min[axis] + max[axis] + 1;
        assert!(centre.abs_diff(SIZE) <= 1, "disc off centre on axis {axis}");
    }
    // A square would cover its corners.
    assert!(!image.is_line(min[0], min[1]) && !image.is_line(max[0], max[1]));
}
