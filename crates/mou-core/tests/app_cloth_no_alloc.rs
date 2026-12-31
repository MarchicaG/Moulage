//! Heap blocks allocated by the frame loop with the garment on the body (M4-T09; CONTRIBUTING.md:
//! no allocation in the frame loop), measured as `app_no_alloc` does: wgpu allocates inside
//! every frame that records, so the frame loop is compared with the same wgpu calls made
//! directly: the normals pass of `mou-sim` and the renderer with the same body, lines, pieces
//! and garment as the app.
//!
//! - a frame with nothing to do allocates nothing, garment worn and at rest (M4-T17);
//! - a frame that orbits the camera allocates no more than the same direct calls, worn (at
//!   rest: no pass of the simulation) and not worn;
//! - a frame of a falling garment (a step, the normals, every eighth frame the pass of the
//!   rest and its reading) allocates no more than the same calls made directly on
//!   `ClothState` and wgpu: the frame loop makes no buffer, texture or bind group of its own;
//! - on Metal, where it was measured, what the garment adds (the normals pass and its draw)
//!   stays within [`CLOTH_FRAME_BLOCKS`];
//! - on Metal, a frame of the dress falling at the speed of the product (two steps a frame,
//!   D100) stays within [`FALL_FRAME_BLOCKS`] (M4-1 M2, D101): all inside wgpu, about one
//!   block per dispatch, so a dispatch more per substep fails the test. That bound is of the
//!   solver alone, the contact of cloth on cloth off; with it, as the product falls, the
//!   frame has a bound of its own, [`FALL_TOUCH_FRAME_BLOCKS`] (AC-T07).
//!
//! As in `app_no_alloc`, each frame is counted with the wait for the GPU after it
//! ([`wait_idle`]) and the app is compared with wgpu alone by its most expensive frame
//! ([`Frames::max`]): wgpu retires a mapped read (the rest of the garment) either in the
//! frame's own non-blocking poll or in that wait, depending on whether the GPU is already
//! done, and allocates differently for it, so totals over many frames move by a few blocks
//! from run to run. A block our code adds to a frame shows in the maximum.
//!
//! A test binary of its own, without the libtest harness (`harness = false`, with the `gpu`
//! feature): dhat counts every block of the process, and the harness's thread allocates when
//! it prints that a test has been running for over 60 seconds.
//! Without a GPU adapter it prints a warning and passes, unless `MOU_REQUIRE_GPU=1` is set.

#[path = "../../../tests/alloc/alone.rs"]
mod alone;
#[allow(dead_code)]
#[path = "common/collared.rs"]
mod collared;

use glam::Vec3;
use mou_core::scene::DrapeScene;
use mou_core::scene::drape::{DRAPE_LINK_PASSES, DRAPE_SUBSTEPS};
use mou_core::scene::worn_collar::WornCollars;
use mou_core::{
    App, Command, CurveId, DRAPE_SPEED, DrapeState, Edit, GestureId, Mode, PointerDevice,
    PointerPhase, PointerRole, TIMED_PASSES,
};
use mou_mesh::body::{BODY_FEMALE_V1, BodyAsset};
use mou_render::wgpu;
use mou_render::{
    BodyBuffers, ClothBandBuffer, ClothBands, ClothBuffers, ClothButtonBuffer, ClothButtons,
    ClothCollarBuffer, ClothCollars, ClothSkin, ClothTrimBuffer, ClothZipBuffer, CollarData,
    FrameCx, FrameInput, FrameTarget, Gpu, GpuError, GpuRequest, GpuTimers, LINE_BUFFER_USAGES,
    LineBuffers, OffscreenTarget, PhysicalSize, PieceBuffers, Renderer, WgpuRenderer,
};
use mou_sim::cpu::{COMPRESSION_SOFT, Fabric, Settings, Uniforms};
use mou_sim::gpu::normals;
use mou_sim::gpu::rest::{self, EVERY_FRAMES};
use mou_sim::gpu::solver::{self, Passes};
use mou_sim::gpu::state::ClothState;

const ABITO: &str = include_str!("../../../tests/golden/abito/project.json");
const CAMICETTA: &str = include_str!("../../../tests/golden/camicetta/project.json");
const PANTALONI: &str = include_str!("../../../tests/golden/pantaloni/project.json");

/// Blocks the garment adds to an untimed frame that orbits, on Metal (Apple M-series, wgpu
/// 30): the compute pass of the normals and the draw of the garment, all inside wgpu.
const CLOTH_FRAME_BLOCKS: u64 = 40;
/// Blocks of a frame of the dress at 44 falling at the speed of the product, two steps of
/// [`DRAPE_SUBSTEPS`] substeps, untimed, on Metal (Apple M-series, wgpu 30; M4-1 M2, D101).
/// Measured 2026-12-06: 7 828 with `debug_assertions` (the profile of `cargo test`: `objc2`
/// checks the signature of every message to Metal, some five blocks per dispatch), 1 371
/// without (`--release`). The bound is the measure plus 2%: a dispatch more per substep is
/// some 60 dispatches a frame, about 5% in either profile.
///
/// Measured again 2026-12-24 with the two pieces of the skirt cut like a chessboard (D188):
/// 8 560 and 1 496. The triangles of the dress take twelve colours and not ten, two
/// dispatches more a substep, 120 a frame: 732 blocks more with `debug_assertions` (6.1 a
/// dispatch) and 125 without (1.04), the same in the two frames below. Nothing else changed.
const FALL_FRAME_BLOCKS: u64 = if cfg!(debug_assertions) { 8_731 } else { 1_526 };
/// The same frame with the contact of cloth on cloth, as the product runs it (AC-T07): four
/// dispatches a substep and three looks at the lists a step more, all inside wgpu (the frame
/// loop is held to the same calls made directly, "falling"). Measured 2026-12-23 in the
/// evening, with the balls sorted for the lists and the repair kept apart: 10 429 with
/// `debug_assertions`, 1 696 without (10 339 and 1 691 with the pass that settles the
/// contact alone, 9 917 and 1 631 before it); the bound is the measure plus 2%, as above.
/// With the two dispatches of D188: 11 158 and 1 820.
const FALL_TOUCH_FRAME_BLOCKS: u64 = if cfg!(debug_assertions) {
    11_381
} else {
    1_857
};
/// The same frame while the pointer pulls the cloth (D160): one dispatch a substep more, and
/// the target written once a frame. Measured 2026-12-23 in the evening, with the grab that
/// yields: 10 854 with `debug_assertions`, 1 759 without (10 763 and 1 753 before); the
/// bound is the measure plus 2%. With the two dispatches of D188: 11 585 and 1 885.
const HELD_FRAME_BLOCKS: u64 = if cfg!(debug_assertions) {
    11_817
} else {
    1_923
};
/// Frames counted falling at the speed of the product: 2 × (10 + 120) steps after the
/// pose, well before the rest of the dress at 44 (step 352).
const FALL_FRAMES: u32 = 120;
const FRAMES: u32 = 300;
const FRAME_MS: f64 = 1000.0 / 60.0;
const SIZE: PhysicalSize = PhysicalSize::new(256, 256);

fn blocks() -> u64 {
    dhat::HeapStats::get().total_blocks
}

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

/// Waits for the GPU between frames, as vsync would; counted with the frame.
fn wait_idle(gpu: &Gpu) {
    gpu.device
        .poll(wgpu::PollType::wait_indefinitely())
        .expect("poll");
}

/// A camera on a circle around the body, a new one for every `i`.
fn orbiting(i: u32) -> FrameInput {
    #[allow(clippy::cast_precision_loss)]
    let angle = i as f32 * 0.01;
    let eye = Vec3::new(3000.0 * angle.sin(), 800.0, 3000.0 * angle.cos());
    FrameInput {
        view: glam::camera::rh::view::look_at_mat4(eye, Vec3::new(0.0, 800.0, 0.0), Vec3::Y),
        proj: mou_math::perspective_reverse_z(0.6, 1.0, 10.0),
        eye,
        viewport_px: [256.0, 256.0],
        ..FrameInput::default()
    }
}

/// The waistbands of the garment of `app`, on the field of `cloth`.
fn bands_of(gpu: &Gpu, app: &App, cloth: &ClothState) -> Option<ClothBands> {
    let mut bands = ClothBandBuffer::default();
    let worn = app.engine().scene().drape.bands();
    let columns = worn.columns.iter().copied().map(Into::into);
    let heads = worn.heads.iter().copied().map(Into::into);
    bands.write(&gpu.device, &gpu.queue, columns, heads);
    bands.bands(skin_of(cloth)?)
}

/// The field of the skin `cloth` collides with.
fn skin_of(cloth: &ClothState) -> Option<ClothSkin> {
    let (field, texture) = cloth.skin()?;
    Some(ClothSkin {
        field: field.clone(),
        texture: texture.clone(),
    })
}

/// The buttons of the garment of `app`.
fn buttons_of(gpu: &Gpu, app: &App) -> Option<ClothButtons> {
    let worn = app.engine().scene().drape.buttons();
    let mut buffer = ClothButtonBuffer::default();
    buffer.write(
        &gpu.device,
        &gpu.queue,
        worn.buttons.iter().copied().map(Into::into),
        worn.vertices.iter().copied().map(Into::into),
        &worn.indices,
    );
    buffer.buttons()
}

/// The collars `worn`, on the field of `cloth`.
fn collars_of(gpu: &Gpu, worn: &WornCollars, cloth: &ClothState) -> Option<ClothCollars> {
    fn all<A: Copy, B: From<A>>(from: &[A]) -> Vec<B> {
        from.iter().copied().map(B::from).collect()
    }
    let mut buffer = ClothCollarBuffer::default();
    let data = CollarData {
        points: &all(&worn.points),
        guides: &all(&worn.guides),
        columns: &all(&worn.columns),
        falls: worn.falls,
        heads: &all(&worn.heads),
    };
    buffer.write(&gpu.device, &gpu.queue, &data);
    buffer.collars(skin_of(cloth)?)
}

/// The same wgpu calls as an orbiting `App::frame` with the garment worn.
struct RawLoop {
    target: FrameTarget,
    renderer: WgpuRenderer,
    timers: GpuTimers,
    cloth: ClothState,
    /// The garment falls: a step in every frame, and the rest read.
    falling: bool,
    steps: u32,
}

impl RawLoop {
    /// The body, the lines and pieces of `app`, mirrored, and its garment with the normals
    /// pass if `worn`, falling from its pose if `falling`.
    fn new(gpu: &Gpu, app: &App, worn: bool, falling: bool) -> Self {
        let target = FrameTarget::Offscreen(OffscreenTarget::new(gpu, SIZE));
        let mut renderer = WgpuRenderer::new(gpu, target.format(), SIZE);
        let scene = app.engine().scene();
        renderer.set_mirror(app.engine().mirror_on());
        renderer.set_unmirrored_lines(scene.draw.unmirrored());
        let mut bytes = Vec::new();
        scene.draw.write_le(&mut bytes);
        let lines = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("raw-lines"),
            size: bytes.len() as u64,
            usage: LINE_BUFFER_USAGES,
            mapped_at_creation: false,
        });
        gpu.queue.write_buffer(&lines, 0, &bytes);
        renderer.set_lines(Some(LineBuffers {
            instances: lines,
            count: u32::try_from(scene.draw.segs.len()).expect("fits"),
        }));
        let draw = scene.pieces.draw();
        let (vertices, indices) = (
            u32::try_from(draw.positions.len()).expect("fits"),
            u32::try_from(draw.indices.len()).expect("fits"),
        );
        let mut pieces = PieceBuffers::create(&gpu.device, vertices, indices);
        pieces.write(
            &gpu.queue,
            &draw.positions,
            &draw.normals,
            &draw.colors,
            &draw.indices,
        );
        renderer.set_pieces(Some(pieces));
        let garment = scene.drape.garment().filter(|_| worn);
        let bytes = mou_core::assets::base_body(BODY_FEMALE_V1).expect("built in");
        let asset = BodyAsset::decode(bytes).expect("valid asset");
        let body = BodyBuffers::upload(
            &gpu.device,
            &gpu.queue,
            &asset.neutral,
            &asset.neutral,
            asset.topology.indices(),
        );
        // Not worn, the ease of the document is drawn as a shell around the body (M4-T33):
        // one draw call more on the same mesh.
        if !worn && scene.body.on_ease() {
            renderer.set_body_shell(Some(body.clone()));
        }
        renderer.set_body(Some(body));
        let mut cloth = ClothState::new(&gpu.device);
        // A waistband is drawn from the field, and a collar.
        let banded =
            !scene.drape.bands().heads.is_empty() || !scene.drape.collars().heads.is_empty();
        if let Some(field) = scene.drape.field().filter(|_| falling || banded) {
            cloth
                .set_field(&gpu.device, &gpu.queue, field)
                .expect("the field");
        }
        if let Some(garment) = garment {
            cloth
                .sync(&gpu.device, &gpu.queue, 1, garment)
                .expect("on the GPU");
            // The contact of cloth on cloth, as the app has it (AC-T07).
            assert!(cloth.set_touch(&gpu.queue, garment, &Fabric::TELA));
            let draw = cloth.draw().expect("a garment");
            let mut trim = ClothTrimBuffer::default();
            trim.write(
                &gpu.device,
                &gpu.queue,
                scene.drape.trim(),
                scene.drape.around(),
                scene.drape.closing(),
            );
            let mut zips = ClothZipBuffer::default();
            let worn = scene.drape.zips();
            let parts = worn.parts.iter().copied().map(Into::into);
            zips.write(&gpu.device, &gpu.queue, &worn.vertices, parts);
            let (vertices, closing) = trim.buffers().expect("written");
            renderer.set_cloth(Some(ClothBuffers {
                positions: draw.positions.clone(),
                normals: draw.normals.clone(),
                rest: draw.rest.clone(),
                trim: vertices.clone(),
                closing: closing.clone(),
                closing_count: trim.closing_count(),
                around: trim.around().cloned(),
                skin: skin_of(&cloth),
                indices: draw.indices.clone(),
                index_count: draw.index_count,
                zips: zips.zips(),
                bands: bands_of(gpu, app, &cloth),
                buttons: buttons_of(gpu, app),
                collars: collars_of(gpu, scene.drape.collars(), &cloth),
            }));
        }
        let mut timers = GpuTimers::new(gpu, TIMED_PASSES);
        timers.set_measuring(false);
        Self {
            target,
            renderer,
            timers,
            cloth,
            falling,
            steps: 0,
        }
    }

    fn frame(&mut self, gpu: &Gpu, input: &FrameInput) {
        let _ = self.cloth.take_rest();
        self.timers.begin_frame();
        let mut encoder = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("mou.frame"),
            });
        let mut recorded = false;
        if self.falling {
            self.steps += 1;
            #[allow(clippy::cast_precision_loss)]
            let grown = (self.steps as f32 / 90.0).min(1.0);
            let block = Uniforms::new(
                &Fabric::TELA,
                &Settings {
                    substeps: DRAPE_SUBSTEPS,
                    growth: grown,
                    ramp: grown,
                    compression: COMPRESSION_SOFT,
                    ..Settings::default()
                },
            );
            let passes = Passes {
                substeps: DRAPE_SUBSTEPS,
                link_passes: DRAPE_LINK_PASSES,
            };
            let timer = self.timers.compute_pass(solver::LABEL);
            self.cloth
                .encode_step(&gpu.queue, &mut encoder, 0, &block, passes, timer);
            if self.steps.is_multiple_of(EVERY_FRAMES) {
                let timer = self.timers.compute_pass(rest::LABEL);
                recorded = self
                    .cloth
                    .encode_rest(&mut encoder, u64::from(self.steps), timer);
            }
        }
        // At rest the normals were computed when the garment was written: never again.
        if self.falling {
            self.cloth
                .encode_normals(&mut encoder, self.timers.compute_pass(normals::LABEL));
        }
        let frame = self.target.acquire(gpu).expect("offscreen never skips");
        self.renderer.render(
            &mut FrameCx {
                encoder: &mut encoder,
                target: frame.view(),
                timers: &mut self.timers,
            },
            input,
        );
        self.timers.resolve(&mut encoder);
        gpu.queue.submit([encoder.finish()]);
        if recorded {
            self.cloth.rest_submitted();
        }
        if self.cloth.rest_pending() {
            let _ = gpu.device.poll(wgpu::PollType::Poll);
        }
        self.target.present(gpu, frame);
        self.timers.end_frame(gpu);
    }

    fn count(mut self, gpu: &Gpu) -> Frames {
        for i in 0..60 {
            self.frame(gpu, &orbiting(i));
            wait_idle(gpu);
        }
        let mut frames = Frames::default();
        for i in 60..60 + FRAMES {
            let input = orbiting(i);
            let start = blocks();
            self.frame(gpu, &input);
            wait_idle(gpu);
            frames.add(blocks() - start);
        }
        frames
    }
}

/// Blocks allocated by a run of frames, each with its wait for the GPU.
#[derive(Clone, Copy, Debug, Default)]
struct Frames {
    total: u64,
    /// The frame that allocated most.
    max: u64,
}

impl Frames {
    fn add(&mut self, blocks: u64) {
        self.total += blocks;
        self.max = self.max.max(blocks);
    }
}

fn count_frames(app: &mut App, t0: f64, before: impl FnMut(&mut App)) -> Frames {
    count_n(app, t0, FRAMES, before)
}

/// `frames` frames of `app`, calling `before` ahead of each: the blocks allocated inside
/// `before`, `App::frame` and the wait for the GPU after it ([`wait_idle`]).
fn count_n(app: &mut App, t0: f64, frames: u32, mut before: impl FnMut(&mut App)) -> Frames {
    let gpu = app.gpu().clone();
    let mut counted = Frames::default();
    for i in 0..frames {
        let start = blocks();
        before(app);
        app.frame(t0 + f64::from(i) * FRAME_MS);
        wait_idle(&gpu);
        counted.add(blocks() - start);
    }
    counted
}

/// Mean and most blocks per frame of `frames` frames, for the report.
fn per_n(counted: Frames, frames: u32) -> String {
    #[allow(clippy::cast_precision_loss)]
    let total = counted.total as f64;
    format!("{:.2} (most {})", total / f64::from(frames), counted.max)
}

fn per_frame(counted: Frames) -> String {
    per_n(counted, FRAMES)
}

/// Blocks of [`FALL_FRAMES`] frames of the garment of `app` falling again from its pose at
/// the speed of the product (D100): two steps a frame.
fn count_product_fall(app: &mut App) -> Frames {
    let gpu = app.gpu().clone();
    app.set_drape_speed(DRAPE_SPEED);
    app.engine_mut().submit(Command::Redrape {});
    let mut t = 3_000.0;
    for _ in 0..600 {
        app.frame(t);
        t += FRAME_MS;
        wait_idle(&gpu);
        if app.cloth_falling() && app.cloth_steps().0 > 0 {
            break;
        }
    }
    for _ in 0..10 {
        app.frame(t);
        t += FRAME_MS;
        wait_idle(&gpu);
    }
    let before = app.cloth_steps().0;
    let product = count_n(app, t, FALL_FRAMES, |_| {});
    assert!(app.cloth_falling(), "still falling when counted");
    assert_eq!(
        app.cloth_steps().0 - before,
        2 * FALL_FRAMES,
        "two steps a frame"
    );
    product
}

/// Blocks of [`FALL_FRAMES`] frames of the garment of `app`, falling, pulled by the pointer:
/// a move in every frame, as the page sends.
fn count_held(app: &mut App) -> Frames {
    let gpu = app.gpu().clone();
    let send = |app: &mut App, phase, x: f32| {
        app.engine_mut().submit(Command::Pointer {
            phase,
            x_px: x,
            y_px: 120.0,
            role: PointerRole::Tool,
            device: PointerDevice::Mouse,
            gesture: GestureId(77),
        });
    };
    let mut t = 200_000.0;
    send(app, PointerPhase::Down, 128.0);
    for _ in 0..10 {
        send(app, PointerPhase::Move, 134.0);
        app.frame(t);
        t += FRAME_MS;
        wait_idle(&gpu);
    }
    assert!(app.engine().cloth_hold().is_some(), "the cloth is held");
    let mut x = 134.0;
    let held = count_n(app, t, FALL_FRAMES, |app| {
        x += 0.2;
        send(app, PointerPhase::Move, x);
    });
    assert!(app.engine().cloth_hold().is_some(), "held to the end");
    send(app, PointerPhase::Up, x);
    held
}

fn main() {
    alone::run(every_worn_garment_adds_no_allocations_to_wgpu);
}

fn every_worn_garment_adds_no_allocations_to_wgpu() {
    the_worn_garment_adds_no_allocations_to_wgpu();
    // Trousers with a waistband (M8-T17), and a dress buttoned down the front (M8).
    let gesture = None;
    let edit = Edit::SetBand {
        curve: CurveId(0),
        mm: Some(40.0),
    };
    let band = Command::Edit { edit, gesture };
    let put = |app: &mut App, what: Command, has: fn(&DrapeScene) -> bool| {
        app.engine_mut().submit(what);
        app.engine_mut().settle();
        assert!(has(&app.engine().scene().drape));
    };
    what_is_drawn_on_it_adds_no_allocations_to_wgpu(PANTALONI, |app| {
        put(app, band, |drape| !drape.bands().heads.is_empty());
    });
    let buttons = Command::SetButtons {
        curve: CurveId::CENTRE_FRONT,
        mm: Some(18),
        gesture: GestureId(1),
    };
    what_is_drawn_on_it_adds_no_allocations_to_wgpu(ABITO, |app| {
        put(app, buttons, |drape| !drape.buttons().buttons.is_empty());
    });
    // A blouse with a shirt collar and cuffs (M10).
    what_is_drawn_on_it_adds_no_allocations_to_wgpu(CAMICETTA, |app| {
        collared::cuff(app.engine_mut(), CurveId(11), Some(40.0));
        assert_eq!(app.engine().scene().drape.bands().heads.len(), 2);
        collared::put(app.engine_mut());
        assert_eq!(app.engine().scene().drape.collars().heads.len(), 1);
    });
}

/// The garment `json` with what `put` gives it, at rest: idle, a frame allocates nothing; orbiting, no
/// more than the same calls made directly.
fn what_is_drawn_on_it_adds_no_allocations_to_wgpu(json: &str, put: impl FnOnce(&mut App)) {
    let Some(gpu) = gpu_or_skip() else {
        return;
    };
    let _profiler = dhat::Profiler::builder().testing().build();
    let target = FrameTarget::Offscreen(OffscreenTarget::new(&gpu, SIZE));
    let mut app = App::new(gpu.clone(), target, SIZE);
    app.set_drape_speed(4.0);
    let engine = app.engine_mut();
    engine.submit(Command::LoadDocument {
        json: json.to_owned(),
    });
    engine.submit(Command::SetMode { mode: Mode::Body });
    engine.submit(Command::SetWorn { on: true });
    engine.settle();
    let orbit = |app: &mut App| {
        app.engine_mut().submit(Command::CameraOrbit {
            dx_px: 3.0,
            dy_px: 0.0,
        });
    };
    let mut t = 0.0;
    let mut until_still = |app: &mut App| {
        for _ in 0..900 {
            orbit(app);
            app.frame(t);
            t += FRAME_MS;
            wait_idle(&gpu);
            if t > 1_000.0 && app.engine().drape_view().state == (DrapeState::Still {}) {
                return;
            }
        }
        panic!("the garment never rests");
    };
    until_still(&mut app);
    let bare = count_frames(&mut app, 100_000.0, orbit);
    put(&mut app);
    until_still(&mut app);
    // Frames to draw it, and for what the first of them made to go.
    count_frames(&mut app, 200_000.0, orbit);
    let banded = count_frames(&mut app, 300_000.0, orbit);
    let idle = count_frames(&mut app, 310_000.0, |_| {});
    let raw = RawLoop::new(&gpu, &app, true, false).count(&gpu);
    println!(
        "blocks per orbiting frame of the garment: {} without it, {} with it, wgpu \
         alone {}; idle {}",
        per_frame(bare),
        per_frame(banded),
        per_frame(raw),
        per_frame(idle)
    );
    assert_eq!(idle.total, 0, "idle frames allocated {} blocks", idle.total);
    assert!(
        banded.max <= raw.max,
        "a frame of {} blocks, the same calls alone {} at most",
        banded.max,
        raw.max
    );
}

#[allow(clippy::too_many_lines)] // one app through its states, and one report
fn the_worn_garment_adds_no_allocations_to_wgpu() {
    let Some(gpu) = gpu_or_skip() else {
        return;
    };
    let _profiler = dhat::Profiler::builder().testing().build();

    let target = FrameTarget::Offscreen(OffscreenTarget::new(&gpu, SIZE));
    let mut app = App::new(gpu.clone(), target, SIZE);
    // One step a frame, as the raw loop below, and still falling after 330 frames (at rest
    // at step 352): the product falls twice as fast (D100).
    app.set_drape_speed(1.0);
    app.engine_mut().submit(Command::LoadDocument {
        json: ABITO.to_owned(),
    });
    app.engine_mut()
        .submit(Command::SetMode { mode: Mode::Body });
    app.engine_mut().submit(Command::SetWorn { on: true });
    app.engine_mut().settle();
    // Warm-up: the garment on the GPU, falling.
    for i in 0..30 {
        app.frame(f64::from(i) * FRAME_MS);
        wait_idle(&gpu);
    }
    assert_eq!(app.engine().drape_view().state, DrapeState::Falling {});
    assert!(app.cloth_drawn(), "the garment is drawn");
    // Falling: a step and the normals in every frame, the rest read every eighth.
    let falling = count_frames(&mut app, 2_000.0, |_| {});
    assert!(app.cloth_falling(), "still falling when counted");
    let raw_falling = RawLoop::new(&gpu, &app, true, true).count(&gpu);
    // D101 is the solver alone; the contact has a bound of its own (AC-T07).
    app.set_drape_touch(false);
    let product = count_product_fall(&mut app);
    app.set_drape_touch(true);
    let touching = count_product_fall(&mut app);
    let held = count_held(&mut app);
    // To rest, four times as fast (four steps a frame at 60 Hz), then orbits.
    app.set_drape_speed(4.0);
    for i in 0..600 {
        app.engine_mut().submit(Command::CameraOrbit {
            dx_px: 3.0,
            dy_px: 0.0,
        });
        app.frame(300_000.0 + f64::from(i) * FRAME_MS);
        wait_idle(&gpu);
        if i > 60 && app.engine().drape_view().state == (DrapeState::Still {}) {
            break;
        }
    }
    assert_eq!(app.engine().drape_view().state, DrapeState::Still {});

    let orbit = |app: &mut App| {
        app.engine_mut().submit(Command::CameraOrbit {
            dx_px: 3.0,
            dy_px: 0.0,
        });
    };
    let worn = count_frames(&mut app, 400_000.0, orbit);
    let idle = count_frames(&mut app, 410_000.0, |_| {});
    let raw_worn = RawLoop::new(&gpu, &app, true, false).count(&gpu);

    // The same document, not worn.
    app.engine_mut().submit(Command::SetWorn { on: false });
    for i in 0..10 {
        orbit(&mut app);
        app.frame(420_000.0 + f64::from(i) * FRAME_MS);
        wait_idle(&gpu);
    }
    assert!(!app.cloth_drawn());
    let bare = count_frames(&mut app, 430_000.0, orbit);

    let raw_bare = RawLoop::new(&gpu, &app, false, false).count(&gpu);

    let metal = gpu.caps.backend == wgpu::Backend::Metal;
    println!(
        "blocks per orbiting frame ({:?}): wgpu alone {} with the garment, {} without; \
         app {} worn, {} not worn; idle worn {}; falling: app {}, wgpu alone {}; at the speed \
         of the product {}, with the contact {}, held {}",
        gpu.caps.backend,
        per_frame(raw_worn),
        per_frame(raw_bare),
        per_frame(worn),
        per_frame(bare),
        per_frame(idle),
        per_frame(falling),
        per_frame(raw_falling),
        per_n(product, FALL_FRAMES),
        per_n(touching, FALL_FRAMES),
        per_n(held, FALL_FRAMES)
    );
    assert_eq!(idle.total, 0, "idle frames allocated {} blocks", idle.total);
    for (what, app, raw) in [
        ("falling", falling, raw_falling),
        ("worn", worn, raw_worn),
        ("not worn", bare, raw_bare),
    ] {
        assert!(
            app.max <= raw.max,
            "{what}: a frame of {} blocks, the same calls alone {} at most",
            app.max,
            raw.max
        );
    }
    let added = worn.max.saturating_sub(bare.max);
    if metal {
        assert!(
            added <= CLOTH_FRAME_BLOCKS,
            "the garment adds {added} blocks to a frame, threshold {CLOTH_FRAME_BLOCKS}"
        );
        assert!(
            product.total <= FALL_FRAME_BLOCKS * u64::from(FALL_FRAMES),
            "falling at the speed of the product: {} blocks in {FALL_FRAMES} frames, \
             threshold {FALL_FRAME_BLOCKS} per frame (D101)",
            product.total
        );
        assert!(
            touching.total <= FALL_TOUCH_FRAME_BLOCKS * u64::from(FALL_FRAMES),
            "falling at the speed of the product with the contact: {} blocks in {FALL_FRAMES} \
             frames, threshold {FALL_TOUCH_FRAME_BLOCKS} per frame",
            touching.total
        );
        assert!(
            held.total <= HELD_FRAME_BLOCKS * u64::from(FALL_FRAMES),
            "pulled by the pointer: {} blocks in {FALL_FRAMES} frames, threshold \
             {HELD_FRAME_BLOCKS} per frame",
            held.total
        );
    } else {
        eprintln!("note: the absolute thresholds are measured on Metal only; not checked here");
    }
}
