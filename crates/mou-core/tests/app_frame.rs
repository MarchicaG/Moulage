//! The frame loop on a real GPU, drawing offscreen.
//!
//! Without a GPU adapter the tests print a warning and pass, unless `MOU_REQUIRE_GPU=1` is set.
#![cfg(all(feature = "gpu", not(target_arch = "wasm32")))]

#[path = "common/lines.rs"]
mod lines;

use std::cell::RefCell;
use std::sync::Once;

use mou_core::telemetry::FRAME_SPANS;
use mou_core::{
    App, Command, Edit, GpuStatus, Measurement, PERF_FALLBACK_FRAMES, PERF_INTERVAL_MS, UiUpdate,
    ViewPreset,
};
use mou_render::wgpu;
use mou_render::{
    BACKGROUND_COLOR_LINEAR, FrameTarget, Gpu, GpuError, GpuRequest, OffscreenTarget, PhysicalSize,
};
use tracing_subscriber::layer::{Context, SubscriberExt};

const SIZE: u32 = 64;
const TOLERANCE: u8 = 2;
/// 60 Hz display.
const FRAME_MS: f64 = 1000.0 / 60.0;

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

fn app_or_skip() -> Option<App> {
    install_span_recorder();
    let gpu = gpu_or_skip()?;
    let size = PhysicalSize::new(SIZE, SIZE);
    let target = FrameTarget::Offscreen(OffscreenTarget::new(&gpu, size));
    Some(App::new(gpu, target, size))
}

/// Runs a frame and parses its update.
fn frame(app: &mut App, now_ms: f64) -> (bool, Option<UiUpdate>) {
    let out = app.frame(now_ms);
    let update = out
        .update_json
        .map(|json| serde_json::from_str(json).expect("valid update JSON"));
    (out.rendered, update)
}

fn set_waist(value_mm: f64) -> Command {
    Command::Edit {
        edit: Edit::SetMeasurement {
            key: Measurement::Waist,
            value_mm,
        },
        gesture: None,
    }
}

#[test]
fn draws_only_when_something_changed() {
    let Some(mut app) = app_or_skip() else {
        return;
    };
    let (rendered, update) = frame(&mut app, 0.0);
    assert!(rendered, "the first frame draws");
    let update = update.expect("the first frame sends every section");
    assert!(update.history.is_some() && update.avatar.is_some() && update.perf.is_some());
    let system = update.system.expect("system section");
    assert_eq!(system.adapter_name, app.gpu().caps.adapter_name);
    assert_eq!(system.backend, app.gpu().caps.backend.to_str());
    assert_eq!(
        system.max_texture_dimension_2d,
        app.gpu().device.limits().max_texture_dimension_2d
    );
    assert!(system.max_texture_dimension_2d >= 2048);
    assert!(update.lines.is_some() && update.interaction.is_some() && update.anchors.is_some());

    for i in 1..5 {
        let (rendered, update) = frame(&mut app, f64::from(i) * FRAME_MS);
        assert!(!rendered, "frame {i} has nothing to draw");
        assert!(update.is_none(), "frame {i} has nothing to send");
    }

    // A rejected command changes nothing: an event, no drawing.
    app.engine_mut().submit(Command::Undo {});
    let (rendered, update) = frame(&mut app, 100.0);
    assert!(!rendered);
    let update = update.unwrap();
    assert_eq!(update.events.len(), 1);
    assert!(update.avatar.is_none() && update.history.is_none());
}

#[test]
fn a_command_draws_and_sends_its_sections() {
    let Some(mut app) = app_or_skip() else {
        return;
    };
    frame(&mut app, 0.0);
    app.engine_mut().submit(set_waist(750.0));
    let (rendered, update) = frame(&mut app, FRAME_MS);
    assert!(rendered);
    let update = update.unwrap();
    assert_eq!(update.revision, 2);
    let avatar = update.avatar.expect("avatar section");
    assert_eq!(
        avatar.measurements[Measurement::Waist.index()].value_mm,
        750.0
    );
    assert!(update.history.unwrap().can_undo);
    assert!(update.perf.is_none() && update.system.is_none());
    assert!(!frame(&mut app, 2.0 * FRAME_MS).0);
}

#[test]
fn resize_draws_again() {
    let Some(mut app) = app_or_skip() else {
        return;
    };
    frame(&mut app, 0.0);
    app.resize(PhysicalSize::new(SIZE, SIZE), 1.0);
    assert!(!frame(&mut app, FRAME_MS).0, "same size: nothing to draw");
    // A new scale changes the size in CSS px, which the camera uses.
    app.resize(PhysicalSize::new(SIZE, SIZE), 2.0);
    assert_eq!(app.scale(), 2.0);
    let (rendered, update) = frame(&mut app, 1.5 * FRAME_MS);
    assert!(rendered, "new scale: drawn again");
    assert!(update.is_none(), "a resize alone sends nothing to the UI");
    app.resize(PhysicalSize::new(SIZE * 2, SIZE), 2.0);
    let (rendered, update) = frame(&mut app, 2.0 * FRAME_MS);
    assert!(rendered);
    assert!(update.is_none(), "a resize alone sends nothing to the UI");
    let FrameTarget::Offscreen(target) = app.target() else {
        unreachable!()
    };
    assert_eq!(target.size(), PhysicalSize::new(SIZE * 2, SIZE));
}

#[test]
fn resize_to_zero_and_back() {
    let Some(mut app) = app_or_skip() else {
        return;
    };
    assert!(frame(&mut app, 0.0).0);
    assert_eq!(app.rendered_frames(), 1);

    // Hidden canvas: the offscreen texture is raised to 1 px, but nothing is drawn or counted.
    app.resize(PhysicalSize::new(0, 0), 1.0);
    assert!(!frame(&mut app, FRAME_MS).0, "empty size: nothing drawn");
    app.engine_mut().submit(set_waist(750.0));
    let (rendered, update) = frame(&mut app, 2.0 * FRAME_MS);
    assert!(!rendered, "a change at an empty size is not drawn");
    assert!(
        update.unwrap().avatar.is_some(),
        "the UI still gets the change"
    );
    app.resize(PhysicalSize::new(SIZE, 0), 1.0);
    assert!(!frame(&mut app, 3.0 * FRAME_MS).0, "one zero side is empty");
    assert_eq!(app.rendered_frames(), 1, "no empty frame counted");

    // Back to a real size: the next frame draws and counts, then idle again.
    app.resize(PhysicalSize::new(SIZE, SIZE), 1.0);
    assert!(frame(&mut app, 4.0 * FRAME_MS).0, "drawn after the return");
    assert_eq!(app.rendered_frames(), 2);
    assert!(!frame(&mut app, 5.0 * FRAME_MS).0, "then idle again");
    let pixels = read_pixels(&app);
    assert_body(
        rgb_at(&pixels, SIZE / 2, SIZE / 2),
        "centre after the return",
    );
}

#[test]
fn perf_overlay_draws_every_frame_and_sends_perf_four_times_a_second() {
    let Some(mut app) = app_or_skip() else {
        return;
    };
    frame(&mut app, 0.0);
    app.engine_mut()
        .submit(Command::SetPerfOverlay { enabled: true });

    // Two seconds at 60 Hz.
    let mut perf_at = Vec::new();
    for i in 1..=120 {
        let now = f64::from(i) * FRAME_MS;
        let (rendered, update) = frame(&mut app, now);
        assert!(rendered, "the overlay redraws every frame");
        if let Some(perf) = update.and_then(|u| u.perf) {
            assert!(perf.enabled);
            perf_at.push(now);
        }
        // Pace like vsync, so timer readings come back.
        app.gpu()
            .device
            .poll(wgpu::PollType::wait_indefinitely())
            .unwrap();
    }
    assert_eq!(
        perf_at[0], FRAME_MS,
        "perf is sent as soon as it is enabled"
    );
    for pair in perf_at.windows(2) {
        assert!(
            pair[1] - pair[0] >= PERF_INTERVAL_MS,
            "perf sent too often: {perf_at:?}"
        );
    }
    assert!(
        (8..=9).contains(&perf_at.len()),
        "about 4 per second over 2 s: {perf_at:?}"
    );

    app.engine_mut()
        .submit(Command::SetPerfOverlay { enabled: false });
    let (_, update) = frame(&mut app, 3000.0);
    assert!(!update.unwrap().perf.unwrap().enabled);
    let (rendered, update) = frame(&mut app, 3000.0 + PERF_INTERVAL_MS);
    assert!(!rendered && update.is_none(), "overlay off: idle again");

    if app.gpu().caps.timestamp_query {
        assert!(
            app.pass_timings().iter().any(|t| t.label == "main"),
            "main pass timed: {:?}",
            app.pass_timings()
        );
    }
    assert!(app.last_frame_cpu_ms() > 0.0);
}

fn wait_idle(app: &App) {
    // A destroyed device may report an error here: irrelevant to the tests.
    let _ = app.gpu().device.poll(wgpu::PollType::wait_indefinitely());
}

#[test]
fn a_frame_skipped_by_the_target_is_drawn_next_time() {
    install_span_recorder();
    let Some(gpu) = gpu_or_skip() else {
        return;
    };
    let size = PhysicalSize::new(SIZE, SIZE);
    let target = OffscreenTarget::new(&gpu, size);
    let skip = target.skip_handle();
    let mut app = App::new(gpu, FrameTarget::Offscreen(target), size);
    // The first frame is skipped twice: it keeps trying.
    skip.skip_frames(2);
    assert!(!frame(&mut app, 0.0).0);
    assert!(!frame(&mut app, FRAME_MS).0);
    assert!(frame(&mut app, 2.0 * FRAME_MS).0);
    assert_eq!(app.rendered_frames(), 1);

    // A change whose frame is skipped is drawn by the next one, with nothing new queued.
    skip.skip_frames(1);
    app.engine_mut().submit(set_waist(750.0));
    let (rendered, update) = frame(&mut app, 3.0 * FRAME_MS);
    assert!(!rendered, "skipped by the target");
    assert!(
        update.unwrap().avatar.is_some(),
        "the UI still gets the change"
    );
    assert!(frame(&mut app, 4.0 * FRAME_MS).0, "the redraw is not lost");
    assert!(!frame(&mut app, 5.0 * FRAME_MS).0, "then idle again");
    assert_eq!(app.rendered_frames(), 2);
}

#[test]
fn gpu_timers_run_only_for_a_consumer() {
    let Some(mut app) = app_or_skip() else {
        return;
    };
    if !app.gpu().caps.timestamp_query {
        eprintln!("no TIMESTAMP_QUERY: nothing to check");
        return;
    }
    // Overlay off, nobody asked: drawn frames are not timed.
    for i in 0..30 {
        app.engine_mut().submit(set_waist(700.0 + f64::from(i)));
        assert!(frame(&mut app, f64::from(i) * FRAME_MS).0);
        wait_idle(&app);
    }
    assert_eq!(app.pass_timings(), [], "timed with nobody reading");

    // Asked explicitly (headless runner): timed without the overlay.
    app.set_gpu_timing(true);
    for i in 30..60 {
        app.engine_mut().submit(set_waist(700.0 + f64::from(i)));
        frame(&mut app, f64::from(i) * FRAME_MS);
        wait_idle(&app);
    }
    assert!(
        app.pass_timings().iter().any(|t| t.label == "main"),
        "timed on request: {:?}",
        app.pass_timings()
    );

    // Off with readings in flight, then the overlay on: fresh readings only.
    for i in 60..64 {
        app.engine_mut().submit(set_waist(700.0 + f64::from(i)));
        frame(&mut app, f64::from(i) * FRAME_MS);
    }
    app.set_gpu_timing(false);
    for i in 64..70 {
        app.engine_mut().submit(set_waist(700.0 + f64::from(i)));
        frame(&mut app, f64::from(i) * FRAME_MS);
        wait_idle(&app);
    }
    app.engine_mut()
        .submit(Command::SetPerfOverlay { enabled: true });
    let (_, update) = frame(&mut app, 2000.0);
    assert_eq!(update.unwrap().perf.unwrap().passes, [], "no stale timings");
    for i in 1..30 {
        frame(&mut app, 2000.0 + f64::from(i) * FRAME_MS);
        wait_idle(&app);
    }
    assert!(app.pass_timings().iter().any(|t| t.label == "main"));
}

#[test]
fn perf_keeps_coming_with_a_broken_display_time() {
    let Some(mut app) = app_or_skip() else {
        return;
    };
    app.engine_mut()
        .submit(Command::SetPerfOverlay { enabled: true });
    let mut sent = 0;
    let frames = 4 * PERF_FALLBACK_FRAMES;
    for i in 0..frames {
        let now = if i % 2 == 0 { f64::NAN } else { f64::INFINITY };
        let (rendered, update) = frame(&mut app, now);
        assert!(rendered, "the overlay keeps drawing");
        if update.and_then(|u| u.perf).is_some() {
            sent += 1;
        }
    }
    assert!(
        (4..=5).contains(&sent),
        "{sent} perf sections in {frames} frames without a display time"
    );

    // Back to a real time, then a time that goes back: sent at once both times.
    assert!(frame(&mut app, 50_000.0).1.unwrap().perf.is_some());
    assert!(frame(&mut app, 50_000.0 + FRAME_MS).1.is_none());
    assert!(frame(&mut app, 10.0).1.unwrap().perf.is_some());
    assert!(frame(&mut app, 10.0 + FRAME_MS).1.is_none());
    assert!(app.last_frame_cpu_ms() >= 0.0);
}

#[test]
fn a_lost_device_is_reported_once_and_stops_drawing() {
    let Some(mut app) = app_or_skip() else {
        return;
    };
    frame(&mut app, 0.0);
    assert_eq!(app.gpu_status(), GpuStatus::Ok);
    app.gpu().device.destroy();
    // wgpu calls the lost callback once the destroyed device has no work left.
    wait_idle(&app);

    app.engine_mut().submit(set_waist(750.0));
    let (rendered, update) = frame(&mut app, FRAME_MS);
    assert!(!rendered, "nothing is drawn on a lost device");
    let update = update.unwrap();
    assert_eq!(update.system.unwrap().gpu_status, GpuStatus::DeviceLost);
    assert!(update.avatar.is_some(), "commands keep working");
    assert_eq!(app.gpu_status(), GpuStatus::DeviceLost);

    app.engine_mut()
        .submit(Command::SetPerfOverlay { enabled: true });
    let (rendered, update) = frame(&mut app, 2.0 * FRAME_MS);
    assert!(!rendered);
    assert!(update.unwrap().system.is_none(), "reported once");
    assert_eq!(app.rendered_frames(), 1);
}

thread_local! {
    /// Names of the `mou_*` spans created on this thread since the last [`take_span_names`].
    static SPAN_NAMES: RefCell<Vec<&'static str>> = const { RefCell::new(Vec::new()) };
}

/// Records span names per thread. Installed as the global subscriber before any span exists:
/// a scoped subscriber (`with_default`) races with the other tests over the per-callsite
/// interest cache and misses spans.
struct SpanNames;

impl<S: tracing::Subscriber> tracing_subscriber::Layer<S> for SpanNames {
    fn on_new_span(
        &self,
        attrs: &tracing::span::Attributes<'_>,
        _id: &tracing::span::Id,
        _ctx: Context<'_, S>,
    ) {
        let meta = attrs.metadata();
        if meta.target().starts_with("mou_") {
            SPAN_NAMES.with_borrow_mut(|names| names.push(meta.name()));
        }
    }
}

fn install_span_recorder() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        tracing::subscriber::set_global_default(tracing_subscriber::registry().with(SpanNames))
            .expect("no other global subscriber in this test binary");
    });
}

fn take_span_names() -> Vec<&'static str> {
    SPAN_NAMES.with_borrow_mut(std::mem::take)
}

#[test]
fn every_phase_has_its_span_in_order() {
    let Some(mut app) = app_or_skip() else {
        return;
    };
    take_span_names();
    // A drawing frame: the renderer adds its pass span inside `frame.render`.
    app.frame(0.0);
    let mut expected = FRAME_SPANS.to_vec();
    expected.insert(5, "render.main");
    assert_eq!(take_span_names(), expected);

    // An idle frame still runs every phase.
    app.frame(FRAME_MS);
    assert_eq!(take_span_names(), FRAME_SPANS);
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

fn expected_rgb(linear: [f32; 4]) -> [u8; 3] {
    [
        linear_to_srgb8(linear[0]),
        linear_to_srgb8(linear[1]),
        linear_to_srgb8(linear[2]),
    ]
}

fn read_pixels(app: &App) -> Vec<u8> {
    let FrameTarget::Offscreen(target) = app.target() else {
        unreachable!()
    };
    let gpu = app.gpu();
    let mut encoder = gpu
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    target.copy_to_readback(&mut encoder);
    gpu.queue.submit([encoder.finish()]);
    pollster::block_on(target.read_pixels(gpu)).expect("readback")
}

fn rgb_at(pixels: &[u8], x: u32, y: u32) -> [u8; 3] {
    let i = ((y * SIZE + x) * 4) as usize;
    [pixels[i], pixels[i + 1], pixels[i + 2]]
}

fn assert_close(actual: [u8; 3], expected: [u8; 3], what: &str) {
    assert!(
        actual
            .iter()
            .zip(expected)
            .all(|(a, e)| a.abs_diff(e) <= TOLERANCE),
        "{what}: got {actual:?}, expected {expected:?} ±{TOLERANCE}"
    );
}

/// A lit point of the body: a light grey, far from the dark background. The exact shade
/// depends on the light; the threshold is wide on purpose.
fn assert_body(rgb: [u8; 3], what: &str) {
    let [r, g, b] = rgb;
    let (min, max) = (r.min(g).min(b), r.max(g).max(b));
    assert!(min >= 100, "{what}: {rgb:?} is too dark for the lit body");
    assert!(max - min <= 30, "{what}: {rgb:?} is not grey");
}

fn assert_background_corners(pixels: &[u8]) {
    for (x, y) in [(0, 0), (SIZE - 1, 0), (0, SIZE - 1), (SIZE - 1, SIZE - 1)] {
        assert_close(
            rgb_at(pixels, x, y),
            expected_rgb(BACKGROUND_COLOR_LINEAR),
            "corner",
        );
    }
}

#[test]
fn first_frame_draws_the_body_framed() {
    let Some(mut app) = app_or_skip() else {
        return;
    };
    // The bounds of the body fitted to the default size (M1-T20), not the provisional ones:
    // on the ground, as tall as the default stature.
    let bounds = app.engine().body_bounds();
    assert_eq!(bounds, app.engine().scene().body.bounds());
    assert!(bounds.min.y.abs() < 0.1, "bounds {bounds:?}");
    assert!((bounds.max.y - 1590.0).abs() < 10.0, "bounds {bounds:?}");
    assert!(app.positions().size() > 0, "the body is on the GPU");

    assert!(app.frame(0.0).rendered);
    let pixels = read_pixels(&app);
    assert_body(rgb_at(&pixels, SIZE / 2, SIZE / 2), "centre");
    assert_background_corners(&pixels);
}

#[test]
fn the_body_is_lit_alike_from_all_four_views() {
    let Some(mut app) = app_or_skip() else {
        return;
    };
    let mut centres = Vec::new();
    for (view, i) in [
        ViewPreset::Front,
        ViewPreset::Back,
        ViewPreset::Left,
        ViewPreset::Right,
    ]
    .into_iter()
    .zip(0_u32..)
    {
        app.engine_mut().submit(Command::CameraView { view });
        assert!(frame(&mut app, 16.0 * f64::from(i)).0, "{view:?} draws");
        let pixels = read_pixels(&app);
        assert_background_corners(&pixels);
        let rgb = rgb_at(&pixels, SIZE / 2, SIZE / 2);
        assert_body(rgb, &format!("{view:?} centre"));
        centres.push(rgb[0]);
    }
    // The light is fixed to the camera: no view is much darker than another.
    let (lo, hi) = (centres.iter().min().unwrap(), centres.iter().max().unwrap());
    assert!(hi - lo <= 70, "centre values {centres:?}");
}

#[test]
fn a_measurement_reshapes_the_body_on_screen() {
    let Some(mut app) = app_or_skip() else {
        return;
    };
    assert!(frame(&mut app, 0.0).0);
    let before = read_pixels(&app);
    let revision = app.engine().scene().body.revision();
    app.engine_mut().submit(Command::Edit {
        edit: Edit::SetMeasurement {
            key: Measurement::Hips,
            value_mm: 1250.0,
        },
        gesture: None,
    });
    assert!(frame(&mut app, 16.0).0, "a new shape draws");
    assert_ne!(app.engine().scene().body.revision(), revision);
    assert_ne!(read_pixels(&app), before, "the wider hips show");
    // Nothing changed since: no frame.
    assert!(!frame(&mut app, 32.0).0);
}

#[test]
fn the_camera_redraws_without_touching_the_document() {
    let Some(mut app) = app_or_skip() else {
        return;
    };
    assert!(frame(&mut app, 0.0).0);
    let front = read_pixels(&app);
    assert!(!frame(&mut app, FRAME_MS).0, "idle");

    // An orbit draws again and sends nothing: the camera is not part of the document.
    app.engine_mut().submit(Command::CameraOrbit {
        dx_px: 250.0,
        dy_px: 0.0,
    });
    let (rendered, update) = frame(&mut app, 2.0 * FRAME_MS);
    assert!(rendered, "an orbit redraws");
    assert!(
        update.is_none_or(|u| u.history.is_none() && u.avatar.is_none()),
        "the document did not change"
    );
    assert!(!app.engine().history().can_undo());
    let turned = read_pixels(&app);
    assert_ne!(front, turned, "a quarter turn shows another side");
    assert_background_corners(&turned);
    assert!(!frame(&mut app, 3.0 * FRAME_MS).0, "then idle again");

    // Back to the front preset: the same picture as the first frame.
    app.engine_mut().submit(Command::CameraView {
        view: ViewPreset::Front,
    });
    assert!(frame(&mut app, 4.0 * FRAME_MS).0);
    assert_eq!(
        read_pixels(&app),
        front,
        "the front preset is the startup framing"
    );

    // Zooming in on the centre: the body fills most of the picture.
    app.engine_mut().submit(Command::CameraZoom {
        factor: 8.0,
        x_px: 32.0,
        y_px: 32.0,
    });
    assert!(frame(&mut app, 5.0 * FRAME_MS).0);
    let near = read_pixels(&app);
    assert_body(rgb_at(&near, SIZE / 2, SIZE / 2), "zoomed centre");
    let (far_share, near_share) = (body_share(&front), body_share(&near));
    assert!(
        far_share < 0.3 && near_share > 0.7,
        "body share of the picture: {far_share:.2} framed, {near_share:.2} zoomed"
    );
}

/// Share of the pixels that are not the background.
fn body_share(pixels: &[u8]) -> f64 {
    let background = expected_rgb(BACKGROUND_COLOR_LINEAR);
    let total = pixels.len() / 4;
    let body = pixels
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| {
            p[..3]
                .iter()
                .zip(background)
                .any(|(a, b)| a.abs_diff(b) > 8)
        })
        .count();
    #[allow(clippy::cast_precision_loss)]
    let share = body as f64 / total as f64;
    share
}

#[test]
fn resize_reframes_and_passes_the_scale_to_the_engine() {
    let Some(mut app) = app_or_skip() else {
        return;
    };
    frame(&mut app, 0.0);
    // Same physical size, new scale: the CSS size changes, the view redraws.
    app.resize(PhysicalSize::new(SIZE, SIZE), 2.0);
    let viewport = app.engine().viewport();
    assert_eq!((viewport.width_css, viewport.height_css), (32.0, 32.0));
    assert!((viewport.scale - 2.0).abs() < f32::EPSILON);
    // A wide canvas keeps the body in the middle.
    app.resize(PhysicalSize::new(SIZE * 2, SIZE), 2.0);
    assert!(frame(&mut app, FRAME_MS).0);
    let FrameTarget::Offscreen(target) = app.target() else {
        unreachable!()
    };
    let width = target.size().width;
    let pixels = read_pixels(&app);
    let i = ((SIZE / 2 * width + width / 2) * 4) as usize;
    assert_body([pixels[i], pixels[i + 1], pixels[i + 2]], "wide centre");
}

/// Pixels of the selected line (the accent, orange; lighter on the reflected half) on the two
/// halves of a canvas of `size` px: left of the middle column and right of it. The body is
/// grey, the background dark.
fn accent_pixels(pixels: &[u8], size: u32) -> [usize; 2] {
    let mut halves = [0, 0];
    for y in 0..size {
        for x in 0..size {
            let i = ((y * size + x) * 4) as usize;
            let [r, g, b] = [pixels[i], pixels[i + 1], pixels[i + 2]];
            let orange = r > 150 && r.saturating_sub(b) > 50 && g < r.saturating_sub(25);
            if orange && x != size / 2 {
                halves[usize::from(x > size / 2)] += 1;
            }
        }
    }
    halves
}

/// The canvas of [`the_mirror_draws_the_lines_on_the_other_half_too`], px: big enough to see a
/// line on the body.
const BIG: u32 = 256;

/// With the mirror on (M3-T15) the frame loop draws the lines of the left half reflected on
/// the right too; off, only where they are.
#[test]
fn the_mirror_draws_the_lines_on_the_other_half_too() {
    let Some(gpu) = gpu_or_skip() else {
        return;
    };
    let size = PhysicalSize::new(BIG, BIG);
    let target = FrameTarget::Offscreen(OffscreenTarget::new(&gpu, size));
    let mut app = App::new(gpu, target, size);
    assert!(app.engine().mirror_on(), "a new project has the mirror on");
    let (curve, _) = lines::princess(app.engine_mut(), true);
    app.engine_mut().submit(Command::SelectCurve { id: curve });
    app.engine_mut().submit(Command::CameraView {
        view: ViewPreset::Front,
    });
    let mut now = 0.0;
    let mut halves = |app: &mut App| {
        now += FRAME_MS;
        app.frame(now);
        let FrameTarget::Offscreen(target) = app.target() else {
            unreachable!()
        };
        let gpu = app.gpu();
        let mut encoder = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        target.copy_to_readback(&mut encoder);
        gpu.queue.submit([encoder.finish()]);
        let pixels = pollster::block_on(target.read_pixels(gpu)).expect("readback");
        accent_pixels(&pixels, BIG)
    };
    let [a, b] = halves(&mut app);
    assert!(a > 20 && b > 20, "both halves: {a} and {b} px");
    app.engine_mut().submit(Command::Edit {
        edit: Edit::SetSymmetry { on: false },
        gesture: None,
    });
    let [c, d] = halves(&mut app);
    assert!(c.min(d) == 0 && c.max(d) > 20, "one half: {c} and {d} px");
    assert_eq!(c.max(d), a.max(b), "the line itself is the same");
}
