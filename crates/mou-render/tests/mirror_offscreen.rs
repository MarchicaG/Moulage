//! The reflected half (M3-T12): a piece and a line on the body's left (+X, D15) of a sphere
//! symmetric about `x = 0`, seen from the front. With the mirror on the picture is symmetric
//! about the image's vertical axis, the reflected side lighter, its line over its piece;
//! with the mirror off nothing changes; the body and the unmirrored lines are never
//! reflected; still a single timed pass.
//!
//! Without a GPU adapter the tests print a warning and pass, unless `MOU_REQUIRE_GPU=1`
//! is set.
#![cfg(not(target_arch = "wasm32"))]

use std::f32::consts::{PI, TAU};

use glam::{Mat3, Vec3, Vec3A};
use mou_render::wgpu;
use mou_render::{
    BodyBuffers, FrameCx, FrameInput, Gpu, GpuError, GpuRequest, GpuTimers, LINE_BUFFER_USAGES,
    LINE_INSTANCE_SIZE, LineBuffers, LineInstance, OffscreenTarget, PhysicalSize, PieceBuffers,
    Renderer, WgpuRenderer,
};

const SIZE: u32 = 128;
const RADIUS: f32 = 100.0;
const BACKGROUND: [f32; 4] = [0.02, 0.025, 0.03, 1.0];
const BLUE: [u8; 4] = [0, 0, 255, 255];
const RED: [u8; 4] = [255, 0, 0, 255];
/// Angle of the piece's centre from +Z towards +X (the body's left), and its half angle:
/// it stays clear of the mid-plane.
const PIECE_AZIMUTH: f32 = 0.6;
const PIECE_HALF_ANGLE: f32 = 0.4;
/// The line runs along the equator between these angles from +Z towards +X, over the piece.
const LINE_FROM: f32 = 0.35;
const LINE_TO: f32 = 0.85;
/// A pixel differs from the bare body by more than this in some channel: something is drawn.
const DRAWN_DELTA: u8 = 24;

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

#[derive(PartialEq, Eq)]
struct Image {
    pixels: Vec<u8>,
}

impl Image {
    fn rgb(&self, x: u32, y: u32) -> [u8; 3] {
        let i = ((y * SIZE + x) * 4) as usize;
        [self.pixels[i], self.pixels[i + 1], self.pixels[i + 2]]
    }

    /// Something other than the body is drawn at `(x, y)`.
    fn drawn(&self, bare: &Self, x: u32, y: u32) -> bool {
        let (a, b) = (self.rgb(x, y), bare.rgb(x, y));
        (0..3).any(|c| a[c].abs_diff(b[c]) > DRAWN_DELTA)
    }

    /// Line, plain or lightened: red well above blue (the piece is blue, the body grey).
    fn is_line(&self, x: u32, y: u32) -> bool {
        let [red, _, blue] = self.rgb(x, y);
        red >= 150 && u16::from(red) > u16::from(blue) + 40
    }

    fn brightness(&self, x: u32, y: u32) -> u32 {
        self.rgb(x, y).iter().map(|&c| u32::from(c)).sum()
    }
}

/// The pixel mirrored about the image's vertical axis.
const fn mirror_x(x: u32) -> u32 {
    SIZE - 1 - x
}

/// Camera on +Z at 500 mm, looking at the origin, 40° vertical field, light from the camera:
/// the view, the light and the body are all symmetric about `x = 0`.
fn camera() -> FrameInput {
    let eye = Vec3::Z * 500.0;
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

/// A polar grid on the sphere around `axis` up to `max_polar`: positions and indices.
fn cap(axis: Vec3, max_polar: f32, rings: u32, segments: u32) -> (Vec<Vec3A>, Vec<u32>) {
    let (a, b) = axis.any_orthonormal_pair();
    let frame = Mat3::from_cols(a, b, axis);
    let mut points = Vec::new();
    for ring in 0..=rings {
        #[allow(clippy::cast_precision_loss)]
        let polar = ring as f32 / rings as f32 * max_polar;
        for segment in 0..segments {
            #[allow(clippy::cast_precision_loss)]
            let azimuth = segment as f32 / segments as f32 * TAU;
            let local = Vec3::new(
                polar.sin() * azimuth.cos(),
                polar.sin() * azimuth.sin(),
                polar.cos(),
            );
            points.push(Vec3A::from(frame * local * RADIUS));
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

/// A sphere centred on the origin: symmetric about `x = 0`, like the body (D15).
fn sphere(gpu: &Gpu) -> BodyBuffers {
    let (points, indices) = cap(Vec3::Y, PI, 64, 96);
    let normals: Vec<Vec3A> = points.iter().map(|p| p.normalize()).collect();
    BodyBuffers::upload(&gpu.device, &gpu.queue, &points, &normals, &indices)
}

/// A blue piece on the body's left front, clear of the mid-plane.
fn piece(gpu: &Gpu) -> PieceBuffers {
    let axis = Vec3::new(PIECE_AZIMUTH.sin(), 0.0, PIECE_AZIMUTH.cos());
    let (points, indices) = cap(axis, PIECE_HALF_ANGLE, 24, 96);
    let normals: Vec<Vec3A> = points.iter().map(|p| p.normalize()).collect();
    let colors = vec![BLUE; points.len()];
    PieceBuffers::upload(
        &gpu.device,
        &gpu.queue,
        &points,
        &normals,
        &colors,
        &indices,
    )
}

/// `extra` instances first, then a red line along the equator over the piece and a node
/// disc at its end.
fn lines(gpu: &Gpu, extra: &[LineInstance]) -> LineBuffers {
    lines_colored(gpu, extra, RED)
}

fn lines_colored(gpu: &Gpu, extra: &[LineInstance], color: [u8; 4]) -> LineBuffers {
    let steps = 30u8;
    let at = |i: u8| {
        let t = LINE_FROM + f32::from(i) / f32::from(steps) * (LINE_TO - LINE_FROM);
        Vec3::new(t.sin(), 0.0, t.cos()) * RADIUS
    };
    let mut instances = extra.to_vec();
    instances.extend((0..steps).map(|i| LineInstance {
        a: at(i).to_array(),
        width_px: 4.0,
        b: at(i + 1).to_array(),
        color,
    }));
    let end = at(steps).to_array();
    instances.push(LineInstance {
        a: end,
        width_px: 9.0,
        b: end,
        color,
    });
    let count = u32::try_from(instances.len()).expect("few lines");
    let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("test.lines"),
        size: u64::from(count) * LINE_INSTANCE_SIZE,
        usage: LINE_BUFFER_USAGES,
        mapped_at_creation: false,
    });
    gpu.queue
        .write_buffer(&buffer, 0, bytemuck::cast_slice(&instances));
    LineBuffers {
        instances: buffer,
        count,
    }
}

fn setup(gpu: &Gpu) -> (OffscreenTarget, WgpuRenderer) {
    let size = PhysicalSize::new(SIZE, SIZE);
    let target = OffscreenTarget::new(gpu, size);
    let mut renderer = WgpuRenderer::new(gpu, target.format(), size);
    renderer.set_body(Some(sphere(gpu)));
    (target, renderer)
}

fn render_timed(
    gpu: &Gpu,
    renderer: &mut WgpuRenderer,
    target: &OffscreenTarget,
    timers: &mut GpuTimers,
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
        &camera(),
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

fn render(gpu: &Gpu, renderer: &mut WgpuRenderer, target: &OffscreenTarget) -> Image {
    render_timed(gpu, renderer, target, &mut GpuTimers::inert())
}

/// Columns of the line's middle on the drawn side (+X is on the image's right) where
/// `visible` fails. The line spans about columns 79..94 (35 to 75 mm off the axis at about
/// 400 mm); its middle, away from the caps, is checked.
fn line_columns(visible: impl Fn(u32) -> bool) -> usize {
    (82..=90).filter(|&x| !visible(x)).count()
}

#[test]
fn the_reflection_is_symmetric_lighter_and_keeps_lines_on_top() {
    let Some(gpu) = gpu_or_skip() else {
        return;
    };
    let (target, mut renderer) = setup(&gpu);
    let bare = render(&gpu, &mut renderer, &target);
    renderer.set_pieces(Some(piece(&gpu)));
    renderer.set_lines(Some(lines(&gpu, &[])));
    let half = render(&gpu, &mut renderer, &target);
    renderer.set_mirror(true);
    let whole = render(&gpu, &mut renderer, &target);

    let half_left = (0..SIZE / 2)
        .flat_map(|x| (0..SIZE).map(move |y| (x, y)))
        .filter(|&(x, y)| half.drawn(&bare, x, y))
        .count();
    assert_eq!(
        half_left, 0,
        "mirror off: something drawn on the right half"
    );

    // Symmetric within a pixel: what is drawn on one side is drawn on the other at the
    // mirrored pixel or next to it (MSAA sample positions are not symmetric, and the
    // reflection changes the colour against which `DRAWN_DELTA` is met at the edges).
    let near = |x: u32, y: u32| {
        (x.saturating_sub(1)..=(x + 1).min(SIZE - 1)).any(|nx| {
            (y.saturating_sub(1)..=(y + 1).min(SIZE - 1)).any(|ny| whole.drawn(&bare, nx, ny))
        })
    };
    let (mut drawn, mut asymmetric) = (0u32, 0u32);
    let (mut lit_drawn, mut lit_reflected) = (0u64, 0u64);
    for y in 0..SIZE {
        for x in SIZE / 2..SIZE {
            let here = whole.drawn(&bare, x, y);
            let there = whole.drawn(&bare, mirror_x(x), y);
            drawn += u32::from(here);
            asymmetric += u32::from(here && !near(mirror_x(x), y) || there && !near(x, y));
            if here && there {
                lit_drawn += u64::from(whole.brightness(x, y));
                lit_reflected += u64::from(whole.brightness(mirror_x(x), y));
            }
        }
    }
    eprintln!(
        "drawn {drawn} px, asymmetric {asymmetric}, brightness {lit_reflected} vs {lit_drawn}"
    );
    assert!(drawn > 400, "too little drawn on the left: {drawn} px");
    assert!(asymmetric == 0, "{asymmetric} asymmetric px out of {drawn}");
    // Lighter: on average over the pixels drawn on both sides.
    assert!(
        lit_reflected > lit_drawn + lit_drawn / 10,
        "reflection not lighter: {lit_reflected} vs {lit_drawn}"
    );
    // The drawn side is the same as with the mirror off.
    for y in 0..SIZE {
        for x in SIZE / 2 + 2..SIZE {
            assert_eq!(
                whole.rgb(x, y),
                half.rgb(x, y),
                "drawn half changed at {x},{y}"
            );
        }
    }

    // The line over the piece, on both sides: the equator is image row 63 or 64.
    let row = |image: &Image, x: u32| image.is_line(x, SIZE / 2) || image.is_line(x, SIZE / 2 - 1);
    assert_eq!(line_columns(|x| row(&whole, x)), 0, "drawn line hidden");
    assert_eq!(
        line_columns(|x| row(&whole, mirror_x(x))),
        0,
        "reflected line hidden by the reflected piece"
    );
    // Lighter line: more green than the drawn one.
    let x = 86;
    let (drawn_rgb, reflected_rgb) = (whole.rgb(x, SIZE / 2), whole.rgb(mirror_x(x), SIZE / 2));
    assert!(
        reflected_rgb[1] > drawn_rgb[1] + 40,
        "reflected line {reflected_rgb:?} not lighter than {drawn_rgb:?}"
    );
}

#[test]
fn mirror_off_changes_nothing_and_the_body_is_never_reflected() {
    let Some(gpu) = gpu_or_skip() else {
        return;
    };
    let (target, mut renderer) = setup(&gpu);
    // The body alone, mirror on: not drawn a second time (the tint would show).
    let bare = render(&gpu, &mut renderer, &target);
    renderer.set_mirror(true);
    assert!(
        render(&gpu, &mut renderer, &target) == bare,
        "body reflected"
    );

    // Pieces and lines: a new renderer and one whose mirror was switched on and off again
    // draw the same pixels.
    let (target, mut fresh) = setup(&gpu);
    fresh.set_pieces(Some(piece(&gpu)));
    fresh.set_lines(Some(lines(&gpu, &[])));
    let before = render(&gpu, &mut fresh, &target);
    fresh.set_mirror(true);
    let on = render(&gpu, &mut fresh, &target);
    assert!(on != before, "mirror on draws nothing more");
    fresh.set_mirror(false);
    assert!(
        render(&gpu, &mut fresh, &target) == before,
        "mirror off changed pixels"
    );
}

#[test]
fn unmirrored_lines_are_drawn_once() {
    let Some(gpu) = gpu_or_skip() else {
        return;
    };
    let (target, mut renderer) = setup(&gpu);
    // A green ring on the left side (a stand-in for a reference), ahead of the line.
    let green = [0, 255, 0, 255];
    let p = Vec3::new(0.3f32.sin(), 0.3, 0.3f32.cos()).normalize() * RADIUS;
    let reference = LineInstance {
        a: p.to_array(),
        width_px: 9.0,
        b: p.to_array(),
        color: green,
    };
    renderer.set_lines(Some(lines(&gpu, &[reference])));
    renderer.set_unmirrored_lines(1);
    let off = render(&gpu, &mut renderer, &target);
    renderer.set_mirror(true);
    let on = render(&gpu, &mut renderer, &target);
    let greenish = |image: &Image, x: u32, y: u32| {
        let [r, g, b] = image.rgb(x, y).map(u16::from);
        g > 150 && g > r + 60 && g > b + 60
    };
    let count = |image: &Image, left: bool| {
        (0..SIZE)
            .flat_map(|y| (0..SIZE).map(move |x| (x, y)))
            .filter(|&(x, _)| (x < SIZE / 2) == left)
            .filter(|&(x, y)| greenish(image, x, y))
            .count()
    };
    assert!(count(&on, false) > 20, "the unmirrored disc is missing");
    assert_eq!(count(&off, false), count(&on, false));
    assert_eq!(count(&on, true), 0, "the unmirrored disc was reflected");
    // The line after it is reflected.
    let row = |x: u32| on.is_line(x, SIZE / 2) || on.is_line(x, SIZE / 2 - 1);
    assert_eq!(line_columns(|x| row(mirror_x(x))), 0, "line not reflected");
}

#[test]
fn the_mirror_adds_no_pass() {
    let Some(gpu) = gpu_or_skip() else {
        return;
    };
    let (target, mut renderer) = setup(&gpu);
    renderer.set_pieces(Some(piece(&gpu)));
    renderer.set_lines(Some(lines(&gpu, &[])));
    renderer.set_mirror(true);
    // Room for a single timed pass: a second one would find no slot.
    let mut timers = GpuTimers::new(&gpu, 1);
    for _ in 0..8 {
        render_timed(&gpu, &mut renderer, &target, &mut timers);
    }
    if !gpu.caps.timestamp_query {
        eprintln!("no TIMESTAMP_QUERY: only the pass count budget is checked");
        return;
    }
    let latest = timers.latest();
    assert_eq!(latest.len(), 1, "one timed pass: {latest:?}");
    assert_eq!(latest[0].label, "main");
}

/// Luminance (Rec. 709 weights on the encoded values, 0..=255 scaled by 1000).
fn luma(rgb: [u8; 3]) -> i32 {
    213 * i32::from(rgb[0]) + 715 * i32::from(rgb[1]) + 72 * i32::from(rgb[2])
}

/// A dark line straight on the grey body (no piece): its reflection must stand out from
/// the body next to it, yet stay lighter than the drawn line. The tint towards white of
/// M3-T12 left a contrast of about 5 of 255 (invisible); the floor is 45.
#[test]
fn the_reflected_line_reads_on_the_body() {
    const MIN_CONTRAST: i32 = 45 * 1000;
    let Some(gpu) = gpu_or_skip() else {
        return;
    };
    let (target, mut renderer) = setup(&gpu);
    renderer.set_lines(Some(lines_colored(&gpu, &[], [20, 20, 25, 255])));
    renderer.set_mirror(true);
    let whole = render(&gpu, &mut renderer, &target);
    let x = 86;
    // The line is on row 63 or 64; the body next to it is four rows away.
    let (mut drawn_l, mut refl_l, mut body_l) = (i32::MAX, i32::MAX, i32::MAX);
    for y in [SIZE / 2 - 1, SIZE / 2] {
        drawn_l = drawn_l.min(luma(whole.rgb(x, y)));
        refl_l = refl_l.min(luma(whole.rgb(mirror_x(x), y)));
    }
    body_l = body_l.min(luma(whole.rgb(mirror_x(x), SIZE / 2 - 6)));
    eprintln!("luma drawn {drawn_l}, reflected {refl_l}, body {body_l}");
    assert!(
        body_l - refl_l >= MIN_CONTRAST,
        "reflected line too faint: {refl_l} against the body {body_l}"
    );
    assert!(
        refl_l > drawn_l,
        "reflected line not lighter than the drawn one"
    );
}
