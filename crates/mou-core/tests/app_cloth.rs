//! The garment on the body through the frame loop, on a real GPU (M4-T09): the dress of the
//! golden `abito`, mirrored, is put on with "Addosso" and drawn from the buffers of the
//! simulation; off, or in the lines mode, it is not drawn.
//!
//! Without a GPU adapter the tests print a warning and pass, unless `MOU_REQUIRE_GPU=1` is set.
#![cfg(all(feature = "gpu", not(target_arch = "wasm32")))]

use mou_core::{App, Command, DrapeState, DrapeUnavailable, Mode, ViewPreset};
use mou_render::wgpu;
use mou_render::{FrameTarget, Gpu, GpuError, GpuRequest, OffscreenTarget, PhysicalSize};

const ABITO: &str = include_str!("../../../tests/golden/abito/project.json");
const GONNA: &str = include_str!("../../../tests/golden/gonna/project.json");
const SIZE: u32 = 256;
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

/// An app with the dress loaded, seen from the front, in the body mode.
fn dress_app() -> Option<App> {
    let gpu = gpu_or_skip()?;
    let size = PhysicalSize::new(SIZE, SIZE);
    let target = FrameTarget::Offscreen(OffscreenTarget::new(&gpu, size));
    let mut app = App::new(gpu, target, size);
    let engine = app.engine_mut();
    engine.submit(Command::LoadDocument {
        json: ABITO.to_owned(),
    });
    engine.submit(Command::SetMode { mode: Mode::Body });
    engine.submit(Command::CameraView {
        view: ViewPreset::Front,
    });
    engine.settle();
    Some(app)
}

struct Clock(f64);

impl Clock {
    /// Runs frames until nothing is left to do (the garment built in slices), then one more.
    fn run(&mut self, app: &mut App) {
        for _ in 0..600 {
            self.0 += FRAME_MS;
            app.frame(self.0);
            let engine = app.engine();
            if !engine.drape_pending()
                && engine.curves_pending() == 0
                && engine.pattern_pending() == 0
                && engine.drape_view().state != (DrapeState::Preparing {})
            {
                break;
            }
        }
        self.0 += FRAME_MS;
        app.frame(self.0);
    }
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

/// Pixels of calico (the warm, light face of the fabric, D72) on the left and the right of
/// the middle column. The body is grey, the background near black, the lines thin.
fn calico(pixels: &[u8]) -> [usize; 2] {
    let mut halves = [0, 0];
    for y in 0..SIZE {
        for x in 0..SIZE {
            let i = ((y * SIZE + x) * 4) as usize;
            let [r, g, b] = [pixels[i], pixels[i + 1], pixels[i + 2]];
            let warm = r >= 90 && r.saturating_sub(b) >= 18 && r.saturating_sub(g) <= 25;
            if warm && x != SIZE / 2 {
                halves[usize::from(x > SIZE / 2)] += 1;
            }
        }
    }
    halves
}

fn draw(app: &mut App, clock: &mut Clock) -> [usize; 2] {
    // A camera command makes the frame draw whatever else happened.
    app.engine_mut().submit(Command::CameraView {
        view: ViewPreset::Front,
    });
    clock.run(app);
    calico(&read_pixels(app))
}

#[test]
fn the_worn_dress_covers_the_body_on_both_halves() {
    let Some(mut app) = dress_app() else {
        return;
    };
    let mut clock = Clock(0.0);
    let off = draw(&mut app, &mut clock);
    assert!(!app.cloth_drawn(), "off: no garment");

    app.engine_mut().submit(Command::SetWorn { on: true });
    let [left, right] = draw(&mut app, &mut clock);
    let on = left + right;
    // The garment has just started to fall (M4-T17).
    assert_eq!(app.engine().drape_view().state, DrapeState::Falling {});
    assert!(app.cloth_falling());
    assert!(app.cloth_drawn(), "on: the renderer has the garment");
    let cloth = app.cloth().expect("the device simulates");
    let garment = app.engine().scene().drape.garment().expect("ready");
    assert_eq!(cloth.vertex_count() as usize, garment.vertex_count());
    assert_eq!(cloth.index_count() as usize, garment.indices.len());
    println!("calico px: off {off:?}, on [{left}, {right}]");
    // Both halves of the mirrored dress, alike, as it starts to fall: the bodice on the body,
    // the half-circle skirt hung from the waist (M4-T17): about 900 px a half at 256 px.
    assert!(
        left > 300 && right > 300,
        "on: {left} and {right} px of calico"
    );
    let (lo, hi) = (left.min(right), left.max(right));
    assert!(hi - lo < hi / 5, "the two halves alike: {left} and {right}");
    let none = |px: [usize; 2]| px[0] + px[1] < on / 10;
    assert!(none(off), "off: {off:?} px of calico");

    // The lines mode hides it; leaving it shows it again, with the same buffers.
    let generation = cloth.generation();
    app.engine_mut()
        .submit(Command::SetMode { mode: Mode::Lines });
    let lines = draw(&mut app, &mut clock);
    assert!(!app.cloth_drawn(), "lines: no garment");
    assert!(none(lines), "lines: {lines:?} px of calico");
    app.engine_mut()
        .submit(Command::SetMode { mode: Mode::Body });
    let back = draw(&mut app, &mut clock);
    assert!(app.cloth_drawn());
    assert_eq!(
        app.cloth().unwrap().generation(),
        generation,
        "no buffer made"
    );
    // It went on falling meanwhile: the same garment, not the same pixels.
    assert!(back[0] > 300 && back[1] > 300, "back: {back:?}");

    // Off again: gone.
    app.engine_mut().submit(Command::SetWorn { on: false });
    let again = draw(&mut app, &mut clock);
    assert!(!app.cloth_drawn());
    assert!(none(again), "off again: {again:?} px of calico");
}

/// "Rimetti addosso" writes the same garment again into the same buffers; a device that the
/// frame loop declares lost or short of limits leaves "Addosso" unavailable and draws none.
#[test]
fn a_new_pose_reuses_the_buffers_and_a_blocked_device_draws_none() {
    let Some(mut app) = dress_app() else {
        return;
    };
    let mut clock = Clock(0.0);
    app.engine_mut().submit(Command::SetWorn { on: true });
    draw(&mut app, &mut clock);
    let cloth = app.cloth().expect("the device simulates");
    let (generation, capacity, revision) = (cloth.generation(), cloth.capacity(), cloth.revision());
    app.engine_mut().submit(Command::Redrape {});
    draw(&mut app, &mut clock);
    let cloth = app.cloth().unwrap();
    assert_ne!(cloth.revision(), revision, "written again");
    assert_eq!(cloth.generation(), generation, "into the same buffers");
    assert_eq!(cloth.capacity(), capacity);

    app.engine_mut()
        .set_drape_blocked(Some(DrapeUnavailable::DeviceLimits));
    draw(&mut app, &mut clock);
    assert!(!app.cloth_drawn());
    assert_eq!(
        app.engine().drape_view().state,
        DrapeState::Unavailable {
            reason: DrapeUnavailable::DeviceLimits
        }
    );
    app.engine_mut().set_drape_blocked(None);
    draw(&mut app, &mut clock);
    assert!(
        app.cloth_drawn(),
        "the switch stays wanted: back when the device can"
    );
}

/// The bytes of the largest buffer the garment worn by `app` needs on the GPU: the packed
/// arrays and the solver's per-vertex work buffers (16 bytes a vertex).
fn largest_buffer(app: &App) -> u64 {
    let garment = app.engine().scene().drape.garment().expect("built");
    let packed = garment.bytes().all().iter().map(|b| b.len() as u64).max();
    packed.unwrap_or(0).max(garment.vertex_count() as u64 * 16)
}

/// Runs frames until the garment is built and written, or found not to fit.
fn put_on(app: &mut App, clock: &mut Clock, json: &str) -> DrapeState {
    app.engine_mut().submit(Command::LoadDocument {
        json: json.to_owned(),
    });
    app.engine_mut()
        .submit(Command::SetMode { mode: Mode::Body });
    draw(app, clock);
    // The frame that finds it too big tells the engine; the next one says it.
    draw(app, clock);
    app.engine().drape_view().state
}

/// A garment larger than the buffers of the device (M4-T28, found by T30): `tooBig` for that
/// garment only, not `deviceLimits` for good. A smaller garment afterwards is worn, and the
/// dress again is too big again. The switch stays on all along.
#[test]
fn a_garment_too_big_for_the_device_blocks_only_itself() {
    let Some(gpu) = gpu_or_skip() else {
        return;
    };
    // What the two garments need, on the device as it is.
    let size = PhysicalSize::new(SIZE, SIZE);
    let target = FrameTarget::Offscreen(OffscreenTarget::new(&gpu, size));
    let mut app = App::new(gpu, target, size);
    let mut clock = Clock(0.0);
    app.engine_mut().submit(Command::SetWorn { on: true });
    put_on(&mut app, &mut clock, ABITO);
    let dress = largest_buffer(&app);
    put_on(&mut app, &mut clock, GONNA);
    let skirt = largest_buffer(&app);
    println!("largest buffer: dress {dress} B, skirt {skirt} B");
    assert!(skirt < dress, "the skirt is the smaller garment");
    drop(app);

    // A device that binds the skirt but not the dress.
    let instance =
        wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let request = GpuRequest {
        limits: wgpu::Limits {
            max_storage_buffer_binding_size: skirt.next_multiple_of(256),
            ..wgpu::Limits::default()
        },
        ..GpuRequest::default()
    };
    let gpu = pollster::block_on(Gpu::request(&instance, None, &request)).expect("same adapter");
    assert!(gpu.device.limits().max_storage_buffer_binding_size < dress);
    let target = FrameTarget::Offscreen(OffscreenTarget::new(&gpu, size));
    let mut app = App::new(gpu, target, size);
    let mut clock = Clock(0.0);
    app.engine_mut().submit(Command::SetWorn { on: true });
    let too_big = DrapeState::Unavailable {
        reason: DrapeUnavailable::TooBig,
    };
    assert_eq!(put_on(&mut app, &mut clock, ABITO), too_big);
    assert!(!app.cloth_drawn());
    assert_eq!(app.engine().drape_blocked(), None, "not the device");
    // "Rimetti addosso" would build the same garment: it is not offered.
    app.engine_mut().submit(Command::Redrape {});
    draw(&mut app, &mut clock);
    assert_eq!(app.engine().drape_view().state, too_big);

    let skirt_state = put_on(&mut app, &mut clock, GONNA);
    assert!(
        matches!(skirt_state, DrapeState::Falling {} | DrapeState::Still {}),
        "the smaller garment is worn: {skirt_state:?}"
    );
    assert!(app.cloth_drawn());
    // The rows of its contact are larger than the skirt itself: worn without it (AC-T07).
    let cloth = app.cloth().expect("the device simulates");
    assert!(cloth.touch_refused().is_some() && !cloth.touches());

    assert_eq!(
        put_on(&mut app, &mut clock, ABITO),
        too_big,
        "the dress again"
    );
    assert!(!app.cloth_drawn());
}

/// The passes of the simulation are submitted even when the target skips the frame (plan M4,
/// T09): the steps and the normals of the falling garment are timed while nothing is drawn.
#[test]
fn the_sim_passes_run_when_the_target_skips() {
    let Some(gpu) = gpu_or_skip() else {
        return;
    };
    if !gpu.caps.timestamp_query {
        eprintln!("no TIMESTAMP_QUERY: nothing to check");
        return;
    }
    let size = PhysicalSize::new(SIZE, SIZE);
    let target = OffscreenTarget::new(&gpu, size);
    let skip = target.skip_handle();
    let mut app = App::new(gpu.clone(), FrameTarget::Offscreen(target), size);
    app.engine_mut().submit(Command::LoadDocument {
        json: ABITO.to_owned(),
    });
    app.engine_mut().submit(Command::SetWorn { on: true });
    app.engine_mut().settle();
    app.set_gpu_timing(true);
    let drawn = app.rendered_frames();
    skip.skip_frames(30);
    for i in 0..30 {
        app.frame(f64::from(i) * FRAME_MS);
        let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
    }
    assert_eq!(app.rendered_frames(), drawn, "every frame skipped");
    assert!(app.cloth_drawn());
    let labels: Vec<_> = app.pass_timings().iter().map(|t| t.label).collect();
    assert!(
        labels.starts_with(&["sim.solve"]) && labels.ends_with(&["sim.normals"]),
        "{labels:?}"
    );
    assert!(
        labels
            .iter()
            .all(|l| ["sim.solve", "sim.rest", "sim.normals"].contains(l)),
        "only the simulation ran: {labels:?}"
    );
    assert!(app.cloth_steps().0 > 20, "it fell all along");
}

/// The fall runs with the passes of the product (D86) unless a measurement sets others
/// (M4-T16b): set from the pose, they run, and every new GPU reading has a new serial.
#[test]
fn a_measurement_sets_the_passes_of_the_fall() {
    let Some(gpu) = gpu_or_skip() else {
        return;
    };
    let size = PhysicalSize::new(SIZE, SIZE);
    let target = FrameTarget::Offscreen(OffscreenTarget::new(&gpu, size));
    let mut app = App::new(gpu.clone(), target, size);
    let product = app.drape_passes();
    assert_eq!((product.substeps, product.link_passes), (30, 1));
    app.set_drape_passes(0, 2);
    assert_eq!(app.drape_passes().substeps, 1, "at least one substep");
    app.set_drape_passes(20, 2);
    assert_eq!(
        (app.drape_passes().substeps, app.drape_passes().link_passes),
        (20, 2)
    );
    assert_eq!(app.pass_timings_serial(), None, "nothing measured yet");

    app.engine_mut().submit(Command::LoadDocument {
        json: ABITO.to_owned(),
    });
    app.engine_mut().submit(Command::SetWorn { on: true });
    app.engine_mut().settle();
    app.set_gpu_timing(true);
    let mut serials = Vec::new();
    for i in 0..30 {
        app.frame(f64::from(i) * FRAME_MS);
        let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
        serials.extend(app.pass_timings_serial());
    }
    assert!(app.cloth_falling(), "it falls");
    assert!(app.cloth_steps().0 > 20, "it fell all along");
    assert!(serials.windows(2).all(|w| w[0] <= w[1]), "{serials:?}");
    if gpu.caps.timestamp_query {
        serials.dedup();
        assert!(serials.len() > 10, "a new reading most frames: {serials:?}");
        assert!(
            app.pass_timings()
                .iter()
                .any(|t| t.label == mou_core::SOLVE_PASS),
            "the solver is timed"
        );
    }
}

/// M4-b M4: in the pieces mode, with the dress drawn, the selected piece is tinted in the
/// garment with its colour: fewer pixels of calico; none selected, the calico again.
#[test]
fn the_selected_piece_is_tinted_in_the_worn_dress() {
    let Some(mut app) = dress_app() else {
        return;
    };
    let mut clock = Clock(0.0);
    app.engine_mut().submit(Command::SetWorn { on: true });
    app.engine_mut()
        .submit(Command::SetMode { mode: Mode::Pieces });
    let [l, r] = draw(&mut app, &mut clock);
    assert!(app.cloth_drawn());
    let plain = l + r;
    let id = app.engine().document().pieces.ids()[0];
    app.engine_mut().submit(Command::SelectPiece { id });
    let [l, r] = draw(&mut app, &mut clock);
    let tinted = l + r;
    println!(
        "calico px: none selected {plain}, piece {} selected {tinted}",
        id.0
    );
    assert!(tinted + plain / 10 < plain, "{tinted} of {plain}");
    app.engine_mut().submit(Command::Deselect {});
    let [l, r] = draw(&mut app, &mut clock);
    assert!(l + r > tinted + plain / 10, "{} of {plain}", l + r);
}
