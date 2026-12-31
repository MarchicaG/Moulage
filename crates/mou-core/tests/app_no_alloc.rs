//! Heap blocks allocated by the frame loop with a real GPU (CONTRIBUTING.md: no allocation in the
//! frame loop).
//!
//! wgpu allocates internally for every frame that draws (command encoder, command buffer,
//! and with GPU timers the deferred query resolve and the `map_async` callback), so a drawing
//! frame cannot reach zero. Each frame is counted with the wait for the GPU that follows it
//! ([`wait_idle`]), and the drawing frames are compared by their most expensive frame
//! ([`Frames::max`]): how many blocks wgpu allocates to retire a frame with timers depends
//! on whether the GPU is done before the frame's own poll, a race, so a total over many
//! frames moves by a few blocks from run to run, for wgpu alone as for the app. A block our
//! code adds to a frame shows in the maximum. The test therefore checks:
//! - a frame that does not draw allocates nothing;
//! - a drawing frame allocates no more than the same calls made directly on `mou-render`,
//!   with timers (overlay on) and without (overlay off): our code adds nothing on top;
//! - a frame that orbits the camera (a new uniform every frame) allocates no more than the
//!   same direct calls with a moving camera;
//! - a frame that drags a measurement (a new body shape, rewritten into the vertex buffers,
//!   and possibly a reframed camera) allocates no more than the same direct calls with both
//!   writes and a moving camera;
//! - a frame that drags a node of a curve in the lines mode (the curve evaluated again, the
//!   draw list rebuilt and rewritten into the line buffer) allocates no more than the same
//!   direct calls with a line buffer rewritten every frame;
//! - on Metal, where they were measured, they stay within [`DRAW_FRAME_BLOCKS`],
//!   [`UNTIMED_FRAME_BLOCKS`], [`ORBIT_FRAME_BLOCKS`], [`RESHAPE_FRAME_BLOCKS`] and
//!   [`LINES_FRAME_BLOCKS`]. Other
//!   backends allocate differently inside wgpu and have no
//!   absolute threshold until measured there.
//!
//! A test binary of its own, without the libtest harness (`harness = false`, with the `gpu`
//! feature): dhat counts every block of the process, and the harness's thread allocates when
//! it prints that a test has been running for over 60 seconds, which on a loaded machine
//! landed inside a measured window.
//! Without a GPU adapter it prints a warning and passes, unless `MOU_REQUIRE_GPU=1` is set.

#[path = "../../../tests/alloc/alone.rs"]
mod alone;
#[path = "common/lines.rs"]
mod lines;

use glam::{Vec3, Vec3A};
use mou_core::{App, Command, Edit, GestureId, Measurement, Mode, TIMED_PASSES};
use mou_mesh::body::{BODY_FEMALE_V1, BodyAsset};
use mou_render::wgpu;
use mou_render::{
    BodyBuffers, FrameCx, FrameInput, FrameTarget, Gpu, GpuError, GpuRequest, GpuTimers,
    LINE_BUFFER_USAGES, LINE_INSTANCE_SIZE, LineBuffers, OffscreenTarget, PhysicalSize, Renderer,
    WgpuRenderer,
};

/// Most blocks allocated by one drawing frame with GPU timers at steady state, all inside
/// wgpu, with the wait that retires it ([`wait_idle`]). Measured on Metal (Apple M-series,
/// wgpu 30.0.2) with the body drawn through the MSAA pass; see `docs/DECISIONS.md` (T08, the
/// GPU timer fix, and M1-S1): the 74 there counted the frame alone, without the 2 blocks wgpu
/// allocates to retire the readback's `map_async` when that happens in the wait. With the
/// wait, wgpu alone makes 76, or 75 when the GPU is done before the frame's own poll.
const DRAW_FRAME_BLOCKS: u64 = 76;
/// The same without GPU timers (overlay off), on Metal: no resolve, copy or `map_async`.
const UNTIMED_FRAME_BLOCKS: u64 = 51;
/// An untimed frame whose camera moved: the same plus the uniform's `write_buffer`.
const ORBIT_FRAME_BLOCKS: u64 = 62;
/// An untimed frame with a new body shape and a moved camera: the same plus the two
/// `write_buffer` of positions and normals (M1-T20).
const RESHAPE_FRAME_BLOCKS: u64 = 70;
/// An untimed frame with the camera still and the line buffer rewritten: a node dragged in
/// the lines mode (M1-T22; the `write_buffer` of the lines, about 2,600 segments).
const LINES_FRAME_BLOCKS: u64 = 66;
/// Line instances of the reference loop: about what the lines mode draws with ten curves.
const RAW_LINES: u64 = 4096;
const FRAMES: u32 = 600;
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

/// Waits for the GPU between frames, as vsync would, so timer readings come back.
///
/// Counted with the frame: when the GPU finishes a frame, wgpu allocates to retire it (with
/// timers, the `map_async` of the readback). The frame's own non-blocking poll
/// ([`GpuTimers::end_frame`]) does that work if the GPU is already done, otherwise this wait
/// does: a race with the GPU. Counting the frame alone, on a loaded machine the 2 blocks of
/// that work fell in or out of the window and the test failed on a block or two.
fn wait_idle(gpu: &Gpu) {
    gpu.device
        .poll(wgpu::PollType::wait_indefinitely())
        .expect("poll");
}

/// The tailoring form dragged, and switched off every tenth frame (M2-F04): a new working
/// surface, drawn, every frame, like a measurement. Returns the blocks of the frames.
fn form_drag_frames(app: &mut App) -> Frames {
    let blocks = count_frames(app, 21_000.0, |app, i| {
        let amount = if i % 10 == 9 {
            0.0
        } else {
            0.5 + f32::from(u16::try_from(i % 50).expect("small")) / 100.0
        };
        app.engine_mut().submit(Command::Edit {
            edit: Edit::SetForm { amount },
            gesture: Some(GestureId(2)),
        });
    });
    app.engine_mut().submit(Command::EndGesture {
        gesture: GestureId(2),
    });
    blocks
}

fn drag(i: u32) -> Command {
    Command::Edit {
        edit: Edit::SetMeasurement {
            key: Measurement::Waist,
            value_mm: 730.0 + f64::from(i % 50),
        },
        gesture: Some(GestureId(1)),
    }
}

/// Blocks allocated by a run of `FRAMES` frames, each with its wait for the GPU.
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

/// Runs `FRAMES` frames of `app`, calling `before` ahead of each, and counts the blocks
/// allocated inside `before`, `App::frame` and the wait for the GPU after it ([`wait_idle`]).
fn count_frames(app: &mut App, t0: f64, mut before: impl FnMut(&mut App, u32)) -> Frames {
    let gpu = app.gpu().clone();
    let mut frames = Frames::default();
    for i in 0..FRAMES {
        let start = blocks();
        before(app, i);
        let out = app.frame(t0 + f64::from(i) * FRAME_MS);
        assert!(out.rendered || !app.engine().perf_overlay());
        wait_idle(&gpu);
        frames.add(blocks() - start);
    }
    frames
}

/// Buffers the size of the base body's, as `App` draws, and vertices to rewrite them with:
/// allocations do not depend on content.
fn body_buffers(gpu: &Gpu) -> (BodyBuffers, Vec<Vec3A>) {
    let bytes = mou_core::assets::base_body(BODY_FEMALE_V1).expect("built in");
    let asset = BodyAsset::decode(bytes).expect("valid asset");
    let indices = u32::try_from(asset.topology.indices().len()).expect("fits");
    let buffers = BodyBuffers::create(&gpu.device, asset.topology.vertex_count(), indices);
    (buffers, asset.neutral)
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

/// The same wgpu calls as a drawing `App::frame`, made directly on `mou-render`.
struct RawLoop {
    target: FrameTarget,
    renderer: WgpuRenderer,
    timers: GpuTimers,
    body: BodyBuffers,
    vertices: Vec<Vec3A>,
    /// Rewrite positions and normals every frame, as a measurement drag does.
    reshape: bool,
    /// A line buffer rewritten every frame, as a node drag does, and its bytes.
    lines: Option<(wgpu::Buffer, Vec<u8>)>,
}

impl RawLoop {
    fn new(gpu: &Gpu, measuring: bool) -> Self {
        let target = FrameTarget::Offscreen(OffscreenTarget::new(gpu, SIZE));
        let mut renderer = WgpuRenderer::new(gpu, target.format(), SIZE);
        let (body, vertices) = body_buffers(gpu);
        renderer.set_body(Some(body.clone()));
        let mut timers = GpuTimers::new(gpu, TIMED_PASSES);
        timers.set_measuring(measuring);
        Self {
            target,
            renderer,
            timers,
            body,
            vertices,
            reshape: false,
            lines: None,
        }
    }

    fn with_lines(mut self, gpu: &Gpu) -> Self {
        let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("raw-lines"),
            size: RAW_LINES * LINE_INSTANCE_SIZE,
            usage: LINE_BUFFER_USAGES,
            mapped_at_creation: false,
        });
        self.renderer.set_lines(Some(LineBuffers {
            instances: buffer.clone(),
            count: u32::try_from(RAW_LINES).expect("fits"),
        }));
        let bytes = vec![0; usize::try_from(RAW_LINES * LINE_INSTANCE_SIZE).expect("fits")];
        self.lines = Some((buffer, bytes));
        self
    }

    fn reshaping(mut self) -> Self {
        self.reshape = true;
        self
    }

    fn frame(&mut self, gpu: &Gpu, input: &FrameInput) {
        if self.reshape {
            self.body
                .write_vertices(&gpu.queue, &self.vertices, &self.vertices);
        }
        if let Some((buffer, bytes)) = &self.lines {
            gpu.queue.write_buffer(buffer, 0, bytes);
        }
        let frame = self.target.acquire(gpu).expect("offscreen never skips");
        self.timers.begin_frame();
        let mut encoder = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("mou.frame"),
            });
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
        self.target.present(gpu, frame);
        self.timers.end_frame(gpu);
    }

    /// Blocks allocated by `FRAMES` frames after a warm-up, each with its wait for the GPU
    /// ([`wait_idle`]); frame `i` draws `input(i)`.
    fn count(mut self, gpu: &Gpu, input: impl Fn(u32) -> FrameInput) -> Frames {
        for i in 0..60 {
            self.frame(gpu, &input(i));
            wait_idle(gpu);
        }
        let mut frames = Frames::default();
        for i in 60..60 + FRAMES {
            let input = input(i);
            let start = blocks();
            self.frame(gpu, &input);
            wait_idle(gpu);
            frames.add(blocks() - start);
        }
        frames
    }
}

/// Mean and most blocks per frame, for the report.
fn per_frame(frames: Frames) -> String {
    // Block counts are small: exact in f64.
    #[allow(clippy::cast_precision_loss)]
    let total = frames.total as f64;
    format!("{:.2} (most {})", total / f64::from(FRAMES), frames.max)
}

/// The lines mode with ten curves: a node of a princess line dragged across the bust after a
/// warm-up. Returns the blocks of the measured frames and the segments drawn.
fn node_drag_frames(app: &mut App) -> (Frames, usize) {
    let gpu = app.gpu().clone();
    app.engine_mut()
        .submit(Command::SetMode { mode: Mode::Lines });
    let curves = lines::ten_curves(app.engine_mut());
    let node = curves[0].1[1];
    let across = lines::across_bust(app.engine(), true, 40);
    let span = 2 * across.len() - 2;
    let drag_node = move |app: &mut App, i: u32| {
        let k = i as usize % span;
        let k = if k < across.len() { k } else { span - k };
        lines::move_node(app.engine_mut(), node, across[k], 700_000);
    };
    for i in 0..200 {
        drag_node(app, i);
        app.frame(50_000.0 + f64::from(i) * FRAME_MS);
        wait_idle(&gpu);
    }
    let segs = app.engine().scene().draw.segs.len();
    let node_drag = count_frames(app, 60_000.0, |app, i| drag_node(app, i));
    (node_drag, segs)
}

fn main() {
    alone::run(frame_loop_adds_no_allocations_to_wgpu);
}

// One measurement after the other, in the order the app state needs.
#[allow(clippy::too_many_lines)]
fn frame_loop_adds_no_allocations_to_wgpu() {
    let Some(gpu) = gpu_or_skip() else {
        return;
    };
    let _profiler = dhat::Profiler::builder().testing().build();

    // References: wgpu alone, with and without timers.
    let still = orbiting(0);
    let raw_timed = RawLoop::new(&gpu, true).count(&gpu, |_| still);
    let raw_untimed = RawLoop::new(&gpu, false).count(&gpu, |_| still);
    let raw_orbit = RawLoop::new(&gpu, false).count(&gpu, orbiting);
    let raw_reshape = RawLoop::new(&gpu, false).reshaping().count(&gpu, orbiting);
    let raw_lines = RawLoop::new(&gpu, false)
        .with_lines(&gpu)
        .count(&gpu, |_| still);

    let target = FrameTarget::Offscreen(OffscreenTarget::new(&gpu, SIZE));
    let mut app = App::new(gpu.clone(), target, SIZE);
    // Warm-up: first full update, a gesture entry, the overlay on for a few perf sections.
    app.engine_mut()
        .submit(Command::SetPerfOverlay { enabled: true });
    for i in 0..60 {
        app.engine_mut().submit(drag(i));
        app.frame(f64::from(i) * FRAME_MS);
        wait_idle(&gpu);
    }

    // Overlay on: draws every frame with timers, perf section 4 times a second.
    let overlay = count_frames(&mut app, 1000.0, |_, _| {});

    // A drag with the overlay off: one merged edit, a new body shape (rewritten into the
    // vertex buffers; the camera reframes it when its bounds change) and one untimed draw per
    // frame. The first frames after the switch still collect readings in flight; warm up past
    // them.
    app.engine_mut()
        .submit(Command::SetPerfOverlay { enabled: false });
    for i in 0..10 {
        app.engine_mut().submit(drag(i));
        app.frame(20_000.0 + f64::from(i) * FRAME_MS);
        wait_idle(&gpu);
    }
    let dragged = count_frames(&mut app, 21_000.0, |app, i| {
        app.engine_mut().submit(drag(i));
    });
    let form_dragged = form_drag_frames(&mut app);

    // Orbiting with the overlay off: a new camera, one untimed draw per frame.
    let orbit = count_frames(&mut app, 30_000.0, |app, _| {
        app.engine_mut().submit(Command::CameraOrbit {
            dx_px: 3.0,
            dy_px: 0.0,
        });
    });

    // Nothing changes: no drawing, no update.
    let idle = count_frames(&mut app, 40_000.0, |_, _| {});

    let (node_drag, segs) = node_drag_frames(&mut app);
    let lines_idle = count_frames(&mut app, 70_000.0, |_, _| {});

    let metal = gpu.caps.backend == wgpu::Backend::Metal;
    println!(
        "blocks per frame ({:?}): wgpu alone timed {}, untimed {}, orbit {}, reshape {}, \
         lines {}; overlay on {}, overlay off (drag) {}, form drag {}, orbit {}, idle {}, \
         node drag ({segs} segments) {}",
        gpu.caps.backend,
        per_frame(raw_timed),
        per_frame(raw_untimed),
        per_frame(raw_orbit),
        per_frame(raw_reshape),
        per_frame(raw_lines),
        per_frame(overlay),
        per_frame(dragged),
        per_frame(form_dragged),
        per_frame(orbit),
        per_frame(idle),
        per_frame(node_drag)
    );
    assert_eq!(idle.total, 0, "idle frames allocated {} blocks", idle.total);
    assert_eq!(
        lines_idle.total, 0,
        "idle frames with lines allocated {} blocks",
        lines_idle.total
    );
    for (what, app, raw, threshold) in [
        ("overlay on", overlay, raw_timed, DRAW_FRAME_BLOCKS),
        ("drag", dragged, raw_reshape, RESHAPE_FRAME_BLOCKS),
        ("form drag", form_dragged, raw_reshape, RESHAPE_FRAME_BLOCKS),
        // The still untimed draw has no app counterpart: the threshold alone.
        (
            "wgpu untimed",
            raw_untimed,
            raw_untimed,
            UNTIMED_FRAME_BLOCKS,
        ),
        ("orbit", orbit, raw_orbit, ORBIT_FRAME_BLOCKS),
        ("node drag", node_drag, raw_lines, LINES_FRAME_BLOCKS),
    ] {
        assert!(
            app.max <= raw.max,
            "{what}: a frame of {} blocks, wgpu alone {} at most",
            app.max,
            raw.max
        );
        if metal {
            assert!(
                app.max <= threshold,
                "{what}: a frame of {} blocks, threshold {threshold}",
                app.max
            );
            assert!(
                raw.max <= threshold,
                "{what}: a frame of wgpu alone of {} blocks",
                raw.max
            );
        }
    }
    if !metal {
        eprintln!("note: absolute thresholds are measured on Metal only; not checked here");
    }
}
