//! Renders pattern pieces on a sphere offscreen through the `main` pass and checks pixels:
//! depth test against the body, alpha blending, lines on top, still a single timed pass.
//!
//! Without a GPU adapter the tests print a warning and pass, unless `MOU_REQUIRE_GPU=1`
//! is set.
#![cfg(not(target_arch = "wasm32"))]

use std::f32::consts::{PI, TAU};

use glam::{Mat3, Vec3, Vec3A};
use mou_render::wgpu;
use mou_render::{
    BodyBuffers, ClothBuffers, ClothRest, FrameCx, FrameInput, Gpu, GpuError, GpuRequest,
    GpuTimers, LINE_BUFFER_USAGES, LINE_INSTANCE_SIZE, LineBuffers, LineInstance, OffscreenTarget,
    PhysicalSize, PieceBuffers, Renderer, WgpuRenderer,
};

const SIZE: u32 = 128;
const RADIUS: f32 = 100.0;
const BACKGROUND: [f32; 4] = [0.02, 0.025, 0.03, 1.0];
const BLUE: [u8; 4] = [0, 0, 255, 255];
const RED: [u8; 4] = [255, 0, 0, 255];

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
}

impl Image {
    fn rgb(&self, x: u32, y: u32) -> [u8; 3] {
        let i = ((y * SIZE + x) * 4) as usize;
        [self.pixels[i], self.pixels[i + 1], self.pixels[i + 2]]
    }

    /// Mostly piece: blue, little red or green (the body is grey).
    fn is_piece(&self, x: u32, y: u32) -> bool {
        let [red, green, blue] = self.rgb(x, y);
        blue >= 150 && red < 80 && green < 80
    }

    /// Mostly line: red, little green or blue.
    fn is_line(&self, x: u32, y: u32) -> bool {
        let [red, green, blue] = self.rgb(x, y);
        red >= 150 && green < 80 && blue < 80
    }

    fn count(&self, pred: impl Fn(&Self, u32, u32) -> bool) -> u32 {
        let mut n = 0;
        for y in 0..SIZE {
            for x in 0..SIZE {
                n += u32::from(pred(self, x, y));
            }
        }
        n
    }
}

/// Camera on the `dir` side at 500 mm, looking at the origin, 40° vertical field; the light
/// comes from the camera.
fn camera(dir: Vec3) -> FrameInput {
    let eye = dir * 500.0;
    #[allow(clippy::cast_precision_loss)]
    let px = SIZE as f32;
    FrameInput {
        view: glam::camera::rh::view::look_at_mat4(eye, Vec3::ZERO, Vec3::Y),
        proj: mou_math::perspective_reverse_z(40f32.to_radians(), 1.0, 10.0),
        eye,
        viewport_px: [px, px],
        px_scale: 1.0,
        clear_color: BACKGROUND,
        light_dir: dir,
        ..FrameInput::default()
    }
}

/// A point of the sphere at `polar` from `axis` and `azimuth` around it.
fn on_sphere(frame: Mat3, polar: f32, azimuth: f32) -> Vec3 {
    let local = Vec3::new(
        polar.sin() * azimuth.cos(),
        polar.sin() * azimuth.sin(),
        polar.cos(),
    );
    frame * local * RADIUS
}

/// An orthonormal frame whose third axis is `axis`.
fn frame_around(axis: Vec3) -> Mat3 {
    let (a, b) = axis.any_orthonormal_pair();
    Mat3::from_cols(a, b, axis)
}

/// A polar grid on the sphere around `axis` up to `max_polar`: positions, normals and
/// indices. `max_polar = PI` is the whole sphere.
fn cap(axis: Vec3, max_polar: f32, rings: u32, segments: u32) -> (Vec<Vec3A>, Vec<u32>) {
    let frame = frame_around(axis);
    let mut points = Vec::new();
    for ring in 0..=rings {
        #[allow(clippy::cast_precision_loss)]
        let polar = ring as f32 / rings as f32 * max_polar;
        for segment in 0..segments {
            #[allow(clippy::cast_precision_loss)]
            let azimuth = segment as f32 / segments as f32 * TAU;
            points.push(Vec3A::from(on_sphere(frame, polar, azimuth)));
        }
    }
    let at = |ring: u32, segment: u32| ring * segments + segment % segments;
    let mut indices = Vec::new();
    for ring in 0..rings {
        for segment in 0..segments {
            let (a, b) = (at(ring, segment), at(ring, segment + 1));
            let (c, d) = (at(ring + 1, segment + 1), at(ring + 1, segment));
            indices.extend_from_slice(&[a, d, c, a, c, b]);
        }
    }
    (points, indices)
}

fn sphere(gpu: &Gpu) -> BodyBuffers {
    let (points, indices) = cap(Vec3::Y, PI, 64, 96);
    let normals: Vec<Vec3A> = points.iter().map(|p| p.normalize()).collect();
    BodyBuffers::upload(&gpu.device, &gpu.queue, &points, &normals, &indices)
}

/// A piece covering the sphere within `half_angle` of `axis`, all of `color`.
fn piece(gpu: &Gpu, axis: Vec3, half_angle: f32, color: [u8; 4]) -> PieceBuffers {
    let (points, indices) = cap(axis, half_angle, 24, 96);
    let normals: Vec<Vec3A> = points.iter().map(|p| p.normalize()).collect();
    let colors = vec![color; points.len()];
    PieceBuffers::upload(
        &gpu.device,
        &gpu.queue,
        &points,
        &normals,
        &colors,
        &indices,
    )
}

/// A red line along the sphere's equator in the XZ plane, within `half_angle` of +Z.
fn equator_line(gpu: &Gpu, half_angle: f32, width_px: f32) -> LineBuffers {
    let steps = 60u8;
    let at = |i: u8| {
        let t = (f32::from(i) / f32::from(steps) * 2.0 - 1.0) * half_angle;
        Vec3::new(t.sin(), 0.0, t.cos()) * RADIUS
    };
    let instances: Vec<LineInstance> = (0..steps)
        .map(|i| LineInstance {
            a: at(i).to_array(),
            width_px,
            b: at(i + 1).to_array(),
            color: RED,
        })
        .collect();
    let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("test.lines"),
        size: u64::from(steps) * LINE_INSTANCE_SIZE,
        usage: LINE_BUFFER_USAGES,
        mapped_at_creation: false,
    });
    gpu.queue
        .write_buffer(&buffer, 0, bytemuck::cast_slice(&instances));
    LineBuffers {
        instances: buffer,
        count: u32::from(steps),
    }
}

fn setup(gpu: &Gpu) -> (OffscreenTarget, WgpuRenderer) {
    let size = PhysicalSize::new(SIZE, SIZE);
    let target = OffscreenTarget::new(gpu, size);
    let mut renderer = WgpuRenderer::new(gpu, target.format(), size);
    renderer.set_body(Some(sphere(gpu)));
    (target, renderer)
}

fn render_and_read(
    gpu: &Gpu,
    renderer: &mut WgpuRenderer,
    target: &OffscreenTarget,
    timers: &mut GpuTimers,
    input: &FrameInput,
) -> Image {
    let scope = gpu.device.push_error_scope(wgpu::ErrorFilter::Validation);
    timers.begin_frame();
    let mut encoder = gpu
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("test"),
        });
    renderer.render(
        &mut FrameCx {
            encoder: &mut encoder,
            target: target.view(),
            timers,
        },
        input,
    );
    timers.resolve(&mut encoder);
    target.copy_to_readback(&mut encoder);
    gpu.queue.submit([encoder.finish()]);
    timers.end_frame(gpu);
    let error = pollster::block_on(scope.pop());
    assert!(error.is_none(), "validation error: {error:?}");
    Image {
        pixels: pollster::block_on(target.read_pixels(gpu)).expect("readback"),
    }
}

fn render(gpu: &Gpu, renderer: &mut WgpuRenderer, target: &OffscreenTarget, eye: Vec3) -> Image {
    render_and_read(gpu, renderer, target, &mut GpuTimers::inert(), &camera(eye))
}

#[test]
fn piece_in_front_shows_and_piece_behind_is_hidden() {
    let Some(gpu) = gpu_or_skip() else {
        return;
    };
    let (target, mut renderer) = setup(&gpu);
    let c = SIZE / 2;

    renderer.set_pieces(Some(piece(&gpu, Vec3::Z, 0.5, BLUE)));
    let front = render(&gpu, &mut renderer, &target, Vec3::Z);
    assert!(
        front.is_piece(c, c),
        "front piece hidden: {:?}",
        front.rgb(c, c)
    );
    // Radius 100·sin(0.5) ≈ 48 mm at ~400 mm: a disc of ~23 px radius, ~1600 px.
    let area = front.count(Image::is_piece);
    assert!((1200..=2000).contains(&area), "front piece area {area} px");

    // The same piece on the far side of the sphere: entirely behind the body.
    renderer.set_pieces(Some(piece(&gpu, Vec3::NEG_Z, 0.5, BLUE)));
    let hidden = render(&gpu, &mut renderer, &target, Vec3::Z);
    assert_eq!(
        hidden.count(Image::is_piece),
        0,
        "piece behind the body shows"
    );
    let behind = render(&gpu, &mut renderer, &target, Vec3::NEG_Z);
    assert!(behind.is_piece(c, c), "piece missing seen from its side");

    // `None` removes the pieces: the body alone.
    renderer.set_pieces(None);
    let bare = render(&gpu, &mut renderer, &target, Vec3::NEG_Z);
    assert_eq!(bare.count(Image::is_piece), 0);
}

#[test]
fn translucent_piece_blends_with_the_body() {
    let Some(gpu) = gpu_or_skip() else {
        return;
    };
    let (target, mut renderer) = setup(&gpu);
    let c = SIZE / 2;
    let body = render(&gpu, &mut renderer, &target, Vec3::Z).rgb(c, c);
    renderer.set_pieces(Some(piece(&gpu, Vec3::Z, 0.5, BLUE)));
    let opaque = render(&gpu, &mut renderer, &target, Vec3::Z).rgb(c, c);
    renderer.set_pieces(Some(piece(&gpu, Vec3::Z, 0.5, [0, 0, 255, 128])));
    let half = render(&gpu, &mut renderer, &target, Vec3::Z).rgb(c, c);
    for channel in 0..3 {
        let (lo, hi) = (
            body[channel].min(opaque[channel]),
            body[channel].max(opaque[channel]),
        );
        assert!(
            lo + 10 < half[channel] && half[channel] + 10 < hi,
            "channel {channel}: half {half:?} not between body {body:?} and opaque {opaque:?}"
        );
    }
}

#[test]
fn lines_stay_over_the_pieces() {
    let Some(gpu) = gpu_or_skip() else {
        return;
    };
    let (target, mut renderer) = setup(&gpu);
    let c = SIZE / 2;
    renderer.set_pieces(Some(piece(&gpu, Vec3::Z, 0.5, BLUE)));
    renderer.set_lines(Some(equator_line(&gpu, 0.4, 4.0)));
    let image = render(&gpu, &mut renderer, &target, Vec3::Z);
    // Along the line, inside the piece: line. Two rows above: piece.
    for x in c - 15..=c + 15 {
        assert!(
            image.is_line(x, c) || image.is_line(x, c - 1),
            "line hidden by the piece at x = {x}: {:?}",
            image.rgb(x, c)
        );
        assert!(
            image.is_piece(x, c - 6),
            "piece missing above the line at x = {x}"
        );
    }
}

#[test]
fn pieces_add_no_pass() {
    let Some(gpu) = gpu_or_skip() else {
        return;
    };
    let (target, mut renderer) = setup(&gpu);
    renderer.set_pieces(Some(piece(&gpu, Vec3::Z, 0.5, BLUE)));
    renderer.set_lines(Some(equator_line(&gpu, 0.4, 4.0)));
    // Room for a single timed pass: a second one would find no slot.
    let mut timers = GpuTimers::new(&gpu, 1);
    let input = camera(Vec3::Z);
    for _ in 0..8 {
        render_and_read(&gpu, &mut renderer, &target, &mut timers, &input);
    }
    if !gpu.caps.timestamp_query {
        eprintln!("no TIMESTAMP_QUERY: only the pass count budget is checked");
        return;
    }
    let latest = timers.latest();
    assert_eq!(latest.len(), 1, "one timed pass: {latest:?}");
    assert_eq!(latest[0].label, "main");
}

/// One small triangle of garment far to the side of the sphere, off the pieces and the line.
fn a_garment(gpu: &Gpu) -> ClothBuffers {
    let positions = [
        [150.0, 150.0, 0.0, 1.0],
        [160.0, 150.0, 0.0, 1.0],
        [150.0, 160.0, 0.0, 1.0],
    ];
    ClothBuffers::upload(
        &gpu.device,
        &gpu.queue,
        &positions,
        &[[0.0, 0.0, 1.0, 0.0]; 3],
        &[ClothRest::default(); 3],
        &[0, 1, 2],
    )
}

/// While a garment is drawn the pieces and the lines are not (M4-T25): they lie on the
/// working surface, which the garment, on the skin, does not cover.
#[test]
fn a_garment_hides_the_pieces_and_the_lines() {
    let Some(gpu) = gpu_or_skip() else {
        return;
    };
    let (target, mut renderer) = setup(&gpu);
    renderer.set_pieces(Some(piece(&gpu, Vec3::Z, 0.5, BLUE)));
    renderer.set_lines(Some(equator_line(&gpu, 1.0, 4.0)));
    let bare = render(&gpu, &mut renderer, &target, Vec3::Z);
    assert!(bare.count(Image::is_piece) > 500, "the piece shows");
    assert!(bare.count(Image::is_line) > 50, "the line shows");

    renderer.set_cloth(Some(a_garment(&gpu)));
    let worn = render(&gpu, &mut renderer, &target, Vec3::Z);
    assert_eq!(worn.count(Image::is_piece), 0, "a piece under a garment");
    assert_eq!(worn.count(Image::is_line), 0, "a line under a garment");

    renderer.set_cloth(None);
    let off = render(&gpu, &mut renderer, &target, Vec3::Z);
    assert_eq!(off.count(Image::is_piece), bare.count(Image::is_piece));
    assert_eq!(off.count(Image::is_line), bare.count(Image::is_line));
}
