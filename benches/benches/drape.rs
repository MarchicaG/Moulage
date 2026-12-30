//! `scene/drape_build_abito` (M4-T03, budget 150 ms in all, 6 ms per slice): the dress of
//! `tests/golden/abito` at size 44 put on the body from nothing by the garment scene
//! (`mou_core::scene::DrapeScene`): the counts of the seams, its four pieces meshed and the
//! two cut twice mirrored, sewn, placed where they were cut from, packed for the GPU. A new
//! scene every time, no clock: the whole build in one go. The slices of a build with a
//! clock are printed before the measure (the test `drape_scene.rs` holds them to 6 ms).
//! The field of the skin is built before the measure (M4-T17): it is the skin's, measured by
//! `sim/sdf_body`, and a garment built again on the same body does not build it again.
//!
//! `scene/drape_build_abito_volant` (M8, budget 150 ms): the same with a flounce in the two side seams,
//! 80 mm deep and twice as long at its outer edge: its rings meshed, sewn on and posed too.
//!
//! `scene/drape_idle` (M4-T17, budget 0.05 ms): a frame of the frame loop (`App::frame`) with
//! the same dress worn and at rest, nothing changed: no pass, no reading, nothing drawn. On
//! an offscreen target; without a GPU adapter it is not measured (a warning).

use std::hint::black_box;
use std::sync::OnceLock;
use std::time::Instant;

use criterion::{BatchSize, Criterion, criterion_group, criterion_main};
use mou_core::scene::{DrapeInput, DrapeScene, DrapeStatus};
use mou_core::{App, Command, CurveId, DrapeState, Engine, FlounceSpec, GestureId, Mode};
use mou_render::wgpu;
use mou_render::{FrameTarget, Gpu, GpuRequest, OffscreenTarget, PhysicalSize};

const ABITO: &str = include_str!("../../tests/golden/abito/project.json");

/// The curve of the side seams of [`ABITO`].
const SIDE_SEAM: CurveId = CurveId(14);

static START: OnceLock<Instant> = OnceLock::new();

fn now_ms() -> f64 {
    START.get_or_init(Instant::now).elapsed().as_secs_f64() * 1e3
}

fn drape_build_abito(c: &mut Criterion) {
    build(c, "drape_build_abito", None);
}

fn drape_build_abito_volant(c: &mut Criterion) {
    let flounce = FlounceSpec {
        depth_mm: 80.0,
        fullness: 2.0,
    };
    build(c, "drape_build_abito_volant", Some(flounce));
}

fn build(c: &mut Criterion, name: &str, flounce: Option<FlounceSpec>) {
    let mut engine = Engine::new();
    engine.submit(Command::LoadDocument {
        json: ABITO.to_owned(),
    });
    engine.submit(Command::ApplySize {
        size: 44,
        gesture: GestureId(9000),
    });
    if flounce.is_some() {
        engine.submit(Command::SetFlounce {
            curve: SIDE_SEAM,
            flounce,
            gesture: GestureId(9001),
        });
    }
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    engine.settle();
    assert!(engine.scene().pattern.settled(), "the table of the dress");
    let input = |clock| DrapeInput {
        body: &engine.scene().body,
        pattern: &engine.scene().pattern,
        on: true,
        curves_done: true,
        clock,
        hold: false,
    };

    // Guard: the dress of the name, and its slices with a clock.
    let mut scene = DrapeScene::new();
    let (mut slices, mut worst) = (0, 0.0_f64);
    loop {
        let t = Instant::now();
        scene.update(&input(Some(now_ms)));
        worst = worst.max(t.elapsed().as_secs_f64() * 1e3);
        slices += 1;
        if !scene.pending() {
            break;
        }
    }
    assert_eq!(scene.status(), DrapeStatus::Ready);
    assert_eq!(scene.flounce().is_some(), flounce.is_some(), "scene/{name}");
    let vertices = scene
        .garment()
        .map_or(0, mou_sim::pack::Garment::vertex_count);
    assert!(
        (5_000..6_000).contains(&vertices),
        "scene/{name}: {vertices} vertices"
    );
    eprintln!("scene/{name}: {vertices} vertices, {slices} slices, worst {worst:.2} ms");

    let mut group = c.benchmark_group("scene");
    let body = &engine.scene().body;
    group.bench_function(name, |b| {
        b.iter_batched(
            || {
                let mut scene = DrapeScene::new();
                scene.build_field(body);
                scene
            },
            |mut scene| {
                scene.update(black_box(&input(None)));
                scene
            },
            BatchSize::LargeInput,
        );
    });
    group.finish();
}

fn wait(gpu: &Gpu) {
    let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
}

fn drape_idle(c: &mut Criterion) {
    let instance =
        wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let Ok(gpu) = pollster::block_on(Gpu::request(&instance, None, &GpuRequest::default())) else {
        eprintln!("warning: no GPU adapter: scene/drape_idle not measured");
        return;
    };
    let size = PhysicalSize::new(256, 256);
    let target = FrameTarget::Offscreen(OffscreenTarget::new(&gpu, size));
    let mut app = App::new(gpu.clone(), target, size);
    let engine = app.engine_mut();
    engine.submit(Command::LoadDocument {
        json: ABITO.to_owned(),
    });
    engine.submit(Command::ApplySize {
        size: 44,
        gesture: GestureId(9000),
    });
    engine.submit(Command::SetMode { mode: Mode::Body });
    engine.submit(Command::SetWorn { on: true });
    // To rest four times as fast (four steps a frame at 60 Hz): the same rest, a quarter of
    // the frames.
    app.set_drape_speed(4.0);
    let frame_ms = 1000.0 / 60.0;
    let mut now = 0.0;
    for _ in 0..1200 {
        now += frame_ms;
        app.frame(now);
        wait(&gpu);
        if app.engine().drape_view().state == (DrapeState::Still {}) {
            break;
        }
    }
    assert_eq!(
        app.engine().drape_view().state,
        DrapeState::Still {},
        "scene/drape_idle: the dress at rest"
    );
    // Settled: the frames after the rest have nothing left to send or draw.
    for _ in 0..10 {
        now += frame_ms;
        app.frame(now);
        wait(&gpu);
    }
    let steps = app.cloth_steps();
    let mut group = c.benchmark_group("scene");
    group.bench_function("drape_idle", |b| {
        b.iter(|| {
            now += frame_ms;
            black_box(app.frame(black_box(now)).rendered)
        });
    });
    group.finish();
    assert_eq!(
        app.cloth_steps(),
        steps,
        "scene/drape_idle: no step at rest"
    );
    assert!(!app.cloth_falling());
}

criterion_group!(
    benches,
    drape_build_abito,
    drape_build_abito_volant,
    drape_idle
);
criterion_main!(benches);
