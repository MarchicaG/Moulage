//! The frame loop: engine, GPU, renderer and telemetry in one place (feature `gpu`).
//!
//! JavaScript (or the native runner) calls [`App::frame`] once per display frame (D7). Each
//! frame runs the phases of the plan in order, each inside its own span
//! ([`telemetry`](crate::telemetry)): commands, graph, simulation, render, present, UI update.
//! The GPU work of a frame is recorded in one encoder and sent in one submit (D4).
//!
//! The body lives in the engine's scene ([`BodyScene`](crate::BodyScene)), which fits it to
//! the measurements in the `graph` phase. [`App::new`] uploads it with its indices; afterwards
//! positions and normals are rewritten in place (`queue.write_buffer`) only in a frame where
//! the body's revision changed (see `docs/DECISIONS.md`, M1-S1 and M1-T20).
//!
//! The lines (references, curves, nodes) come from the engine's draw list
//! ([`DrawList`](crate::DrawList)), rebuilt in the `graph` phase only when something it shows
//! changed. The frame where its revision moves writes it into one instance buffer, which grows
//! by doubling and is otherwise rewritten in place.
//!
//! With the mirror on (D48) the renderer draws the lines and the pieces a second time,
//! reflected through `x = 0` (`Renderer::set_mirror`), all but the first
//! [`DrawList::unmirrored`](crate::DrawList::unmirrored) lines (the body's own, symmetric):
//! the frame where the switch changes draws again.
//!
//! The pieces (D32) come from the engine's piece scene ([`PieceDraw`](crate::scene::PieceDraw)):
//! the frame where its revision moves writes them into [`PieceBuffers`], which grow by doubling
//! and are otherwise rewritten in place; the renderer is given them again only when the buffers
//! or the index count change.
//!
//! A frame draws only when something changed: the first frame, after a resize, when the
//! document, the body, the lines or the view (camera, viewport) changed, while curves are
//! still being recomputed after a change of the body (D27), and on every frame while the
//! performance overlay is on. When the target
//! skips a frame that had to draw (occluded or timed-out surface), the next frames try again.
//!
//! The garment on the body (D66, M4-T09) comes from the engine's drape scene
//! ([`DrapeScene`](crate::scene::DrapeScene)): the frame where its revision moves writes the
//! packed garment into the buffers of a [`ClothState`] on the same device, made anew only
//! when it outgrows them. Their handles go to the renderer (`Renderer::set_cloth`) whenever
//! they or the index count change; the positions never come back to the CPU. In the lines
//! mode, with "Addosso" off, while the garment is not ready or after it blew up, the renderer
//! has no garment.
//!
//! The `sim` phase records the compute passes of the simulation before the target is
//! acquired, and they are submitted even when the target skips the frame (M4-T17, D64, D70):
//!
//! - **Upload.** A new revision of the garment goes on with the field of the skin it was
//!   placed on (the field first, written only when it is a new one: megabytes, so never in a
//!   frame that steps), at rest where it was posed. That frame computes its normals and does
//!   not step. A garment larger than the buffers of the device is not drawn, and the engine
//!   says `unavailable` with the reason `tooBig` ([`Engine::set_drape_too_big`]) until the
//!   revision moves: the next garment is tried again (M4-T28). A device that lacks a limit
//!   the simulation needs at all is `deviceLimits` for good.
//! - **Falling.** Every following frame records the steps of the solver that the time
//!   since the last frame asks for (`sim.solve`, [`DRAPE_SUBSTEPS`] substeps, the links
//!   [`DRAPE_LINK_PASSES`] times), the metric growing and the seams closing in
//!   [`DRAPE_GROW_S`] as in the oracle, then the normals (`sim.normals`), and draws. Every
//!   [`rest::EVERY_FRAMES`] steps the pass `sim.rest` reduces the velocities to the fastest
//!   vertex, 16 bytes read back without waiting; [`rest::QUIET_READINGS`] quiet readings in a
//!   row after the growth (D81) are rest, and the engine is told
//!   ([`Engine::set_drape_at_rest`]).
//! - **Still.** No pass and no reading at all until the revision moves: "Rimetti addosso",
//!   a garment built again, a new body. A garment still falling [`DRAPE_MAX_FALL_S`] of
//!   simulated time after the growth is left as it is and said still too (D94c).
//! - **Woken.** The cloth pulled or a zip moved leaves the revision as it is and asks for a
//!   wake ([`DrapeScene::wakes`](crate::scene::DrapeScene::wakes)): the garment falls again
//!   from where it is, the growth not run again, until the rule of the rest holds again; the
//!   limit of the fall counts from the wake. The frame of the wake does not step: it shows
//!   the garment as it was. Another fabric is a new pose, not a wake (D201).
//! - **Unstable.** A reading with a velocity that is not a number: the garment blew up. It is
//!   no longer drawn, nothing is computed, and the engine says `unavailable` with the reason
//!   `unstable` ([`Engine::set_drape_unstable`], D94b) until the revision moves.
//! - **Fallen off.** A reading whose highest vertex is below the field of the skin: the
//!   garment slid off the body. As unstable, with the reason `fellOff`
//!   ([`Engine::set_drape_fell_off`], M4-b M3). The same at the limit of the fall, if a part of
//!   it still goes faster than `DRAPE_LOST_MM_S`.
//! - **Cloth on cloth.** The steps keep cloth off cloth ([`DRAPE_TOUCH`], AC-T07) with lists
//!   that start empty at every new revision and stay through a wake. A garment posed across
//!   itself waits [`DRAPE_TOUCH_DELAY`] steps for it; one whose contact the device does not
//!   hold falls without it.
//!
//! - **Held.** In the body mode the pointer takes the cloth ([`DRAPE_GRAB`], D160): the ray
//!   under it is asked to the GPU in a pass of its own ([`cloth_state::PICK_LABEL`]), only
//!   when the pointer moves or presses, and the answer read some frames later without a
//!   wait; the garment wakes when the cloth is pulled, falls as long as it is held and until
//!   the rule of the rest holds after the release. The target moves once a frame.
//!
//! The fall follows the time, not the display (D94a): each step is [`STEP_SECONDS`] of
//! simulated time, and a frame runs the steps that the time since the last `now_ms`,
//! times the speed ([`App::drape_speed`], [`DRAPE_SPEED`] unless set), has accumulated, at
//! most [`STEPS_CAP`] (or the speed rounded up, when tests ask for more). An interval within
//! [`SNAP_MS`] of a whole number of steps counts as that number (the jitter of a 60 Hz display
//! gives exactly one step a frame, 120 Hz one every two frames, 30 Hz two). The time owed
//! never exceeds the cap, and an interval longer than [`PAUSE_MS`] (a tab back from the
//! background) counts as one frame: nothing is caught up. The fall slows, not the frames
//! (M4-1 M1): when [`SLOW_FRAMES`] intervals in a row after frames of more than one step are
//! over [`SLOW_FACTOR`] times the display's interval (the shortest between two frames that
//! cannot step, never one of the fall; at least [`FRAME_BUDGET_MS`]), the fall goes at one
//! step a frame until it stops, whatever the frames after do (M4-2 M1). A `now_ms` that is
//! not finite or goes back (tests, runners) gives the speed rounded, at least one step:
//! deterministic.
//! So does a clock that stands still, or moves by less than [`STALL_MS`] a frame (a clock in
//! seconds), for [`STALL_FRAMES`] frames in a row: the fall never waits for it (M4-b m4).
//! A frame that steps nothing records nothing; a frame that cannot step (the one that wrote
//! the garment, a garment at rest or hidden) forgets the time owed.
//!
//! In the lines mode and with "Addosso" off the garment is neither drawn nor simulated; a
//! garment hidden while it falls goes on falling when it is shown again. The positions never
//! come back to the CPU.
//!
//! The frame encoder is created on first use: a frame with no pass and no drawing records
//! nothing.
//!
//! GPU timers measure only while someone reads them: the performance overlay, or a runner that
//! asks with [`App::set_gpu_timing`]. Otherwise a drawn frame records no resolve, copy or map.
//!
//! A lost device or surface is reported once in the `system` section ([`GpuStatus`]); from
//! then on nothing is drawn, while commands and updates keep working.
//!
//! At steady state the loop allocates nothing of its own: views, timings and the JSON buffer are
//! reused. wgpu allocates internally for each frame that draws (encoder, command buffer, map
//! callback); the `app_no_alloc` test fixes that count.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use mou_render::wgpu;
use mou_render::{
    BandColumn, BandHead, BodyBuffers, ClothBandBuffer, ClothBuffers, ClothButton,
    ClothButtonBuffer, ClothCollarBuffer, ClothMark, ClothMarks, ClothSkin, ClothStyle,
    ClothTrimBuffer, ClothZipBuffer, CollarColumn, CollarData, CollarGuide, CollarHead,
    CollarPoint, FrameCx, FrameInput, FrameTarget, Gpu, GpuTimers, LINE_BUFFER_USAGES,
    LINE_INSTANCE_SIZE, LineBuffers, PassTiming, PhysicalSize, PieceBuffers, Renderer,
    RibbonVertex, WgpuRenderer, ZipPart,
};
use mou_sim::cpu::{COMPRESSION_SOFT, Fabric, STEP_SECONDS, Settings, Uniforms};
use mou_sim::gpu::look::Look;
use mou_sim::gpu::normals;
use mou_sim::gpu::rest::{self, Watch};
use mou_sim::gpu::solver::{self, Passes};
use mou_sim::gpu::state::{self as cloth_state, ClothState, MAX_STEPS_PER_FRAME, Slot};

use crate::FabricPreset;
use crate::command::Mode;
use crate::engine::Engine;
use crate::engine::hand::DRAPE_GRAB;
use crate::fabric_look::cloth_style;
use crate::pieces::PieceId;
use crate::scene::drape::{
    DRAPE_GROW_S, DRAPE_LINK_PASSES, DRAPE_SUBSTEPS, DRAPE_TOUCH, DRAPE_TOUCH_DELAY,
};
use crate::scene::worn_collar;
use crate::scene::{ClockMs, DrapeScene, LINE_SEG_BYTES, LineSeg};
use crate::telemetry::{
    SPAN_COMMANDS, SPAN_FRAME, SPAN_GRAPH, SPAN_PRESENT, SPAN_RENDER, SPAN_SIM, SPAN_SIM_ENCODE,
    SPAN_UI_UPDATE,
};
use crate::theme;
use crate::update::{DrapeUnavailable, GpuStatus, PassTimingView, PerfView, SystemView};

/// Substeps and link passes of a step of the fall in the product (D86).
const DRAPE_PASSES: Passes = Passes {
    substeps: DRAPE_SUBSTEPS,
    link_passes: DRAPE_LINK_PASSES,
};

/// Simulated time per real time while the garment falls, unless set ([`App::set_drape_speed`],
/// D94a): twice the real time (D100), so that the dress at 44 is at rest within the 5 s of the
/// plan (6.4 s simulated, 3.2 s seen) while the frames stay within budget in Chrome.
pub const DRAPE_SPEED: f32 = 2.0;

/// Simulated seconds of fall after the growth ([`DRAPE_GROW_S`]) after which a garment that
/// has not come to rest is left as it is and said still (D94c).
pub const DRAPE_MAX_FALL_S: f32 = 20.0;

/// A garment given up with a vertex faster than this has not failed to come to rest: a part of it
/// is off the body and only falls, mm/s. That goes at 1.3 to 6.5 metres a second (half of the
/// skirt `gonna` at 38, by how it turns as it falls), a garment that trembles on the body at
/// centimetres.
const DRAPE_LOST_MM_S: f32 = 1000.0;

/// An interval between two frames within this of a whole number of steps (at the speed of
/// the fall) counts as that number: the jitter of the display's clock (D94a), ms.
pub const SNAP_MS: f64 = 1.0;

/// An interval between two frames longer than this is a pause (a tab back from the
/// background, a debugger): it counts as one frame, nothing is caught up (D94a), ms.
pub const PAUSE_MS: f64 = 250.0;

/// An interval between two frames shorter than this is no time at all: no display runs at
/// 2 kHz. [`STALL_FRAMES`] of them in a row and the clock counts as not finite (M4-b m4), ms.
pub const STALL_MS: f64 = 0.5;

/// Frames in a row with an interval under [`STALL_MS`] after which the clock is taken as
/// stopped: each frame then steps the speed rounded, as without a clock.
pub const STALL_FRAMES: u32 = 4;

/// The most steps of a frame at the speed of the product (M4-1 M1): a frame that falls behind
/// loses the time past them. A speed that asks for more (tests, measurements) gets it.
pub const STEPS_CAP: u32 = 2;

/// The budget of a frame (60 Hz), ms: a slower display is measured by its own interval.
pub const FRAME_BUDGET_MS: f64 = 1000.0 / 60.0;

/// An interval after a frame of more than one step is slow beyond this many times the
/// display's interval (learnt from frames that cannot step), or the frame budget if that is
/// shorter (M4-1 M1).
pub const SLOW_FACTOR: f64 = 1.5;

/// Slow frames in a row after which the fall goes at one step a frame until it stops: the
/// fall slows, not the frames (M4-1 M1).
pub const SLOW_FRAMES: u32 = 3;

/// The label of a step of the solver in [`App::pass_timings`].
pub const SOLVE_PASS: &str = solver::LABEL;

/// Passes the GPU timers can measure in one frame.
pub const TIMED_PASSES: u32 = 8;
/// Minimum time between two `perf` sections: at most 4 per second (D13).
pub const PERF_INTERVAL_MS: f64 = 250.0;
/// Frames between two `perf` sections when `now_ms` is not finite: about
/// [`PERF_INTERVAL_MS`] at 60 Hz.
pub const PERF_FALLBACK_FRAMES: u32 = 15;

/// What a frame did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FrameOutcome<'a> {
    /// A frame was drawn and submitted.
    pub rendered: bool,
    /// The [`UiUpdate`](crate::UiUpdate) JSON of this frame, if anything changed.
    pub update_json: Option<&'a str>,
}

/// The application core: one [`Engine`], one [`Gpu`] and what draws with it.
pub struct App {
    engine: Engine,
    gpu: Gpu,
    target: FrameTarget,
    renderer: Box<dyn Renderer>,
    timers: GpuTimers,
    /// The body's GPU buffers, owned here (D4).
    body: BodyBuffers,
    /// What `body` holds: the revision of the body shape, and whether it is the skin (a
    /// garment is drawn) rather than the surface under the ease.
    body_drawn: (u32, bool),
    /// The shell of the ease (M4-T33).
    shell: ShellUpload,
    /// The line instances on the GPU.
    lines: LineUpload,
    /// The pieces on the GPU.
    pieces: PieceUpload,
    /// The garment on the GPU; `None` when the device lacks a limit the simulation needs.
    cloth: ClothUpload,
    /// Simulated time per real time while the garment falls (D94a).
    speed: f32,
    /// Simulated seconds of fall after the growth before giving up (D94c).
    max_fall_s: f32,
    /// Substeps and link passes of a step of the fall: those of the product (D86) unless a
    /// measurement sets others ([`App::set_drape_passes`]).
    drape_passes: Passes,
    /// What the solver runs with in place of the fabric of the document; `None` in the product
    /// ([`App::set_trial_fabric`]).
    trial: Option<Fabric>,
    /// Whether the renderer draws the reflected half (D48).
    mirror: bool,
    /// The fabric whose look the renderer was last given ([`cloth_style`]); Tela, the
    /// renderer's own default, at creation.
    styled: FabricPreset,
    input: FrameInput,
    size: PhysicalSize,
    scale: f32,
    /// Draw even if the document did not change: first frame, resize, or a frame the target
    /// skipped.
    needs_redraw: bool,
    /// GPU timing asked for by the runner (headless example, benchmarks), overlay or not.
    gpu_timing: bool,
    /// Set by the device lost callback, which may run on another thread or in a JS promise.
    device_lost: Arc<AtomicBool>,
    /// The `system` section; its `gpu_status` leaves `ok` at most once.
    system: SystemView,
    /// Frames drawn and submitted since startup (saturating).
    rendered_frames: u32,

    clock: Option<ClockMs>,
    /// CPU time of the last completed frame.
    last_cpu_ms: f32,
    /// Last finite `now_ms` at which a `perf` section was sent; `None` with the overlay off.
    last_perf_ms: Option<f64>,
    /// Frames since the last `perf` section, for pacing when `now_ms` is not finite.
    frames_since_perf: u32,
    /// Reused perf view.
    perf: PerfView,
}

impl App {
    /// Builds the renderer for `target` and reports the GPU to the UI (`system` section).
    /// Installs the device lost callback of `gpu` (replacing any previous one).
    pub fn new(gpu: Gpu, target: FrameTarget, size: PhysicalSize) -> Self {
        let device_lost = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&device_lost);
        gpu.device.set_device_lost_callback(move |reason, message| {
            tracing::error!(?reason, %message, "GPU device lost");
            flag.store(true, Ordering::Release);
        });

        let mut engine = Engine::new();
        let cloth = match cloth_state::check_limits(&gpu.device.limits()) {
            Ok(()) => Some(ClothState::new(&gpu.device)),
            Err(e) => {
                tracing::warn!(%e, "the garment cannot be simulated on this device");
                engine.set_drape_blocked(Some(DrapeUnavailable::DeviceLimits));
                None
            }
        };
        let clock = default_clock();
        engine.set_clock(clock);
        let system = SystemView::from(&gpu);
        engine.set_system(system.clone());
        // The scale is not known yet: the runner's first `resize` gives it.
        engine.set_viewport(css(size.width, 1.0), css(size.height, 1.0), 1.0);
        let mut renderer: Box<dyn Renderer> =
            Box::new(WgpuRenderer::new(&gpu, target.format(), size));
        let scene_body = &engine.scene().body;
        let (positions, normals) = drawn_body(scene_body, false);
        let body = BodyBuffers::upload(
            &gpu.device,
            &gpu.queue,
            positions,
            normals,
            scene_body.topology().indices(),
        );
        let body_revision = scene_body.revision();
        renderer.set_body(Some(body.clone()));
        let shell = shell_buffers(&gpu.device, &body, scene_body.positions().len());
        let mirror = engine.mirror_on();
        renderer.set_mirror(mirror);
        let mut timers = GpuTimers::new(&gpu, TIMED_PASSES);
        timers.set_measuring(false);
        Self {
            engine,
            gpu,
            target,
            renderer,
            timers,
            body,
            body_drawn: (body_revision, false),
            shell: ShellUpload {
                buffers: shell,
                drawn: false,
            },
            lines: LineUpload::default(),
            pieces: PieceUpload::default(),
            cloth: ClothUpload {
                state: cloth,
                finish: FinishUpload::default(),
                stiff: 0,
                given: None,
                due: false,
                field: None,
                touch: DRAPE_TOUCH,
                touch_in: None,
                held: None,
                motion: Motion::default(),
                look: Look::default(),
                pace: Pace::default(),
            },
            speed: DRAPE_SPEED,
            max_fall_s: DRAPE_MAX_FALL_S,
            drape_passes: DRAPE_PASSES,
            trial: None,
            mirror,
            styled: FabricPreset::Tela,
            input: FrameInput {
                clear_color: theme::BACKGROUND,
                body_color: theme::BODY,
                line_bias_mm: theme::LINE_BIAS_MM,
                ..FrameInput::default()
            },
            size,
            scale: 1.0,
            needs_redraw: true,
            gpu_timing: false,
            device_lost,
            system,
            rendered_frames: 0,
            clock,
            last_cpu_ms: 0.0,
            last_perf_ms: None,
            frames_since_perf: PERF_FALLBACK_FRAMES,
            perf: PerfView {
                enabled: false,
                frame_cpu_ms: 0.0,
                passes: Vec::with_capacity(TIMED_PASSES as usize),
            },
        }
    }

    pub fn engine(&self) -> &Engine {
        &self.engine
    }

    pub fn engine_mut(&mut self) -> &mut Engine {
        &mut self.engine
    }

    pub fn gpu(&self) -> &Gpu {
        &self.gpu
    }

    /// Where frames are drawn; tests and the headless runner read offscreen pixels from it.
    pub fn target(&self) -> &FrameTarget {
        &self.target
    }

    /// The body's position buffer the renderer draws from.
    pub fn positions(&self) -> &wgpu::Buffer {
        &self.body.positions
    }

    /// Writes the body, and the shell of its ease, when the shape changed or a garment came or
    /// went since the last upload (M4-T25, M4-T33).
    fn upload_body(&mut self) {
        let body = &self.engine.scene().body;
        let drawn = (body.revision(), self.cloth.given.is_some());
        if drawn == self.body_drawn {
            return;
        }
        let _span = tracing::debug_span!("body_upload").entered();
        let (positions, normals) = drawn_body(body, drawn.1);
        self.body
            .write_vertices(&self.gpu.queue, positions, normals);
        // The ease, without a garment, is a shell around the body.
        let shell = !drawn.1 && body.on_ease();
        if shell {
            self.shell
                .buffers
                .write_vertices(&self.gpu.queue, body.positions(), body.normals());
        }
        if shell != self.shell.drawn {
            self.renderer
                .set_body_shell(shell.then(|| self.shell.buffers.clone()));
            self.shell.drawn = shell;
        }
        self.body_drawn = drawn;
        self.needs_redraw = true;
    }

    /// Writes the engine's draw list into the line instance buffer when it changed since the
    /// last upload. The buffer grows by doubling; a list that fits is rewritten in place.
    fn upload_lines(&mut self) {
        let draw = &self.engine.scene().draw;
        if self.lines.revision == Some(draw.revision()) {
            return;
        }
        self.lines.revision = Some(draw.revision());
        self.needs_redraw = true;
        self.renderer.set_unmirrored_lines(draw.unmirrored());
        self.renderer.set_unmirrored_tail(draw.unmirrored_tail());
        let count = u32::try_from(draw.segs.len()).unwrap_or(u32::MAX);
        if count == 0 {
            self.renderer.set_lines(None);
            return;
        }
        let _span = tracing::debug_span!("lines_upload").entered();
        draw.write_le(&mut self.lines.bytes);
        let bytes = u64::from(count) * LINE_INSTANCE_SIZE;
        let fits = self
            .lines
            .buffer
            .as_ref()
            .is_some_and(|b| b.size() >= bytes);
        if !fits {
            self.lines.buffer = Some(self.gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("mou.lines"),
                size: bytes.next_power_of_two(),
                usage: LINE_BUFFER_USAGES,
                mapped_at_creation: false,
            }));
        }
        if let Some(buffer) = &self.lines.buffer {
            self.gpu.queue.write_buffer(buffer, 0, &self.lines.bytes);
            self.renderer.set_lines(Some(LineBuffers {
                instances: buffer.clone(),
                count,
            }));
        }
    }

    /// The garment on the GPU, if the device can simulate it.
    pub fn cloth(&self) -> Option<&ClothState> {
        self.cloth.state.as_ref()
    }

    /// Whether the renderer was given the garment to draw.
    pub fn cloth_drawn(&self) -> bool {
        self.cloth.given.is_some()
    }

    /// Whether the renderer was given the shell of the ease to draw (M4-T33): the ease is
    /// above 0 and no garment is drawn.
    pub fn body_shell_drawn(&self) -> bool {
        self.shell.drawn
    }

    /// The revision of the field of the skin on the GPU
    /// ([`DrapeScene::field_revision`](crate::scene::DrapeScene::field_revision)), if one was
    /// written: the tests check that the garment drawn collides with the skin it was placed
    /// on (M4-T23).
    pub fn cloth_field(&self) -> Option<u64> {
        self.cloth.field
    }

    /// Test hook: draws the body in `rgba` (linear) instead of [`theme::BODY`], so that a
    /// test tells body pixels from fabric ones by colour alone (M4-T25).
    #[cfg(feature = "test-util")]
    pub fn set_body_color(&mut self, rgba: [f32; 4]) {
        self.input.body_color = rgba;
        self.needs_redraw = true;
    }

    /// Whether the garment on the GPU is falling: shown, not at rest.
    pub fn cloth_falling(&self) -> bool {
        self.cloth.given.is_some() && self.cloth.motion.falling()
    }

    /// Steps of the simulation run on the garment on the GPU since its pose, and when the
    /// frame loop found it at rest (in steps), if it did.
    pub fn cloth_steps(&self) -> (u32, Option<u32>) {
        let motion = &self.cloth.motion;
        (motion.frame, motion.rest_at)
    }

    /// Whether the garment on the GPU was given up at [`App::drape_max_fall_s`] rather than
    /// found at rest (D94c): it is said still all the same.
    pub fn cloth_given_up(&self) -> bool {
        self.cloth.motion.given_up_at.is_some()
    }

    /// Simulated time per real time while the garment falls: [`DRAPE_SPEED`] unless set.
    pub fn drape_speed(&self) -> f32 {
        self.speed
    }

    /// Sets how fast the garment falls: simulated time per real time, from 1/4 to
    /// [`MAX_STEPS_PER_FRAME`] (clamped; not a number: [`DRAPE_SPEED`]). 2 makes it fall
    /// twice as fast as real time, at twice the cost per second. With a `now_ms` that is not
    /// finite a frame runs the speed rounded, at least one step (see the module docs). From
    /// the next frame.
    pub fn set_drape_speed(&mut self, speed: f32) {
        self.speed = if speed.is_finite() {
            #[allow(clippy::cast_precision_loss)] // 4
            speed.clamp(0.25, MAX_STEPS_PER_FRAME as f32)
        } else {
            DRAPE_SPEED
        };
    }

    /// Simulated seconds of fall after the growth before a garment that does not come to rest
    /// is given up: [`DRAPE_MAX_FALL_S`] unless set.
    pub fn drape_max_fall_s(&self) -> f32 {
        self.max_fall_s
    }

    /// Sets the simulated seconds of fall after the growth before giving up (at least 0).
    /// **For tests only:** the product keeps [`DRAPE_MAX_FALL_S`] (D94c). From the next step.
    pub fn set_drape_max_fall_s(&mut self, seconds: f32) {
        self.max_fall_s = if seconds.is_finite() {
            seconds.max(0.0)
        } else {
            DRAPE_MAX_FALL_S
        };
    }

    /// Substeps and link passes of a step of the fall: [`DRAPE_SUBSTEPS`] and
    /// [`DRAPE_LINK_PASSES`] unless set.
    pub fn drape_passes(&self) -> Passes {
        self.drape_passes
    }

    /// Sets the substeps and the link passes of the steps of the fall (`substeps` at least 1),
    /// in place of those of the product (D86). **For measurements only** (M4-T16b: the
    /// headless runner and the e2e hook compare 30 × 1 with 20 × 2); nothing in the product
    /// calls it and no command of the UI reaches it. Takes effect from the next step.
    pub fn set_drape_passes(&mut self, substeps: u32, link_passes: u32) {
        self.drape_passes = Passes {
            substeps: substeps.max(1),
            link_passes,
        };
    }

    /// Runs the solver with `fabric` in place of the numbers of the fabric of the document, or
    /// with those again. **For measurements only:** what a number does to a garment is tried
    /// here before it goes in a preset. To be set before the garment is worn.
    pub fn set_trial_fabric(&mut self, fabric: Option<Fabric>) {
        self.trial = fabric;
    }

    /// Draws the garment in `style`, until the fabric of the document changes. **For tests and
    /// photographs only:** the product draws each fabric in its own look.
    pub fn set_trial_style(&mut self, style: ClothStyle) {
        self.renderer.set_cloth_style(style);
        self.needs_redraw = true;
    }

    /// The look the product draws the fabric of the document in.
    pub fn cloth_style(&self) -> ClothStyle {
        cloth_style(self.engine.document().fabric)
    }

    /// Turns the contact of cloth on cloth on or off ([`DRAPE_TOUCH`]) from the next frame.
    /// **For tests and measurements only:** nothing in the product calls it. Turned on again
    /// in the middle of a fall it remembers no side.
    pub fn set_drape_touch(&mut self, on: bool) {
        self.cloth.touch = on;
    }

    /// GPU time of each pass in the latest measured frame, with the serial of that frame:
    /// the serial moves only with a new reading, so a runner that samples every frame can
    /// tell a new reading from one it already saw ([`App::pass_timings`]).
    pub fn pass_timings_serial(&self) -> Option<u64> {
        self.timers.latest_serial()
    }

    /// Writes the engine's garment into its buffers when its revision moved, with the field
    /// of the skin it was placed on, and gives the renderer the garment, or none, when what it
    /// should draw changed (see the module docs).
    fn upload_cloth(&mut self) {
        let engine = &self.engine;
        let drape = &engine.scene().drape;
        let garment = drape.garment().filter(|_| {
            engine.interaction().mode != Mode::Lines
                && engine.drape_blocked().is_none()
                && drape.lost().is_none()
        });
        let (Some(garment), Some(cloth)) = (garment, self.cloth.state.as_mut()) else {
            self.hide_cloth();
            return;
        };
        let (device, queue) = (&self.gpu.device, &self.gpu.queue);
        // The field before the garment, of the same skin: `Ready` says both are.
        let field_revision = drape.field_revision();
        let mut failed = None;
        if self.cloth.field != Some(field_revision)
            && let Some(grid) = drape.field()
        {
            match cloth.set_field(device, queue, grid) {
                Ok(fresh) => {
                    self.cloth.field = Some(field_revision);
                    if fresh {
                        // The garment and its waistbands are drawn off the skin by the
                        // texture of the field.
                        self.cloth.given = None;
                    }
                }
                Err(e) => failed = Some(e),
            }
        }
        let revision = drape.revision();
        if failed.is_none() {
            match cloth.sync(device, queue, revision, garment) {
                Ok(false) => {}
                Ok(true) => {
                    // Written below.
                    self.cloth.finish.trimmed = None;
                    self.cloth.due = true;
                    self.needs_redraw = true;
                    let flounce = garment.has_flounce();
                    self.cloth.motion.start(revision, drape.wakes(), flounce);
                    self.cloth.stiff = drape.stiff_revision();
                    self.cloth.touch_in = None;
                    if drape.pose_crosses() {
                        cloth.delay_touch(DRAPE_TOUCH_DELAY);
                    }
                    if let Some(e) = cloth.touch_refused() {
                        tracing::warn!(%e, "the garment falls without the contact");
                    }
                }
                Err(e) => failed = Some(e),
            }
        }
        if let Some(e) = failed {
            // This garment is too large for the device, not the device too small for any:
            // the next garment built (another revision) is tried again (M4-T28).
            tracing::error!(%e, "the garment does not fit on this device");
            self.cloth.field = None;
            self.engine.set_drape_too_big(revision);
            self.hide_cloth();
            return;
        }
        let (again, redraw) = self.cloth.finish.write(device, queue, drape);
        if again {
            self.cloth.given = None;
        }
        self.needs_redraw |= redraw;
        // The same garment with other hinges (a zip moved): written over, nothing posed.
        // The wake that came with it is seen below.
        if self.cloth.stiff != drape.stiff_revision() {
            cloth.write_hinges(queue, garment);
            self.cloth.stiff = drape.stiff_revision();
        }
        // The contact, for this garment and this fabric; its lists stay through a wake.
        let fabric = self.cloth.touch.then_some(engine.document().fabric);
        if self.cloth.touch_in != fabric {
            match fabric {
                Some(preset) => {
                    let fabric = self.trial.unwrap_or(solver_fabric(preset));
                    cloth.set_touch(queue, garment, &fabric);
                }
                None => cloth.stop_touch(queue),
            }
            self.cloth.touch_in = fabric;
        }
        if self.cloth.motion.woken != drape.wakes() {
            // Pulled, or its hinges changed: the garment on the GPU falls again from where it is.
            self.cloth.motion.wake(drape.wakes());
            self.needs_redraw = true;
        }
        if self.cloth.motion.falling() || self.cloth.motion.looked_at() {
            // A garment that falls is drawn in every frame; one looked at is not still yet.
            self.needs_redraw = true;
        }
        if self.cloth.given == Some(cloth.generation()) {
            return;
        }
        let Some(buffers) = self.cloth.finish.with(cloth) else {
            self.hide_cloth();
            return;
        };
        self.renderer.set_cloth(Some(buffers));
        self.cloth.given = Some(cloth.generation());
        self.needs_redraw = true;
    }

    /// The reading of the rest that came back, if one did: four quiet ones in a row, and the
    /// engine is told the garment is at rest (D81). A reading of an earlier pose is dropped.
    fn collect_rest(&mut self) {
        let ClothUpload { state, motion, .. } = &mut self.cloth;
        let Some((tag, reading)) = state.as_mut().and_then(ClothState::take_rest) else {
            return;
        };
        let (Some(frame), Some(revision)) = (motion.reading.take(), motion.revision) else {
            return;
        };
        if u64::from(frame) != tag || motion.still {
            return;
        }
        let reading = match reading {
            Ok(reading) => reading,
            Err(e) => {
                // A map that failed: the device is going. The next reading will say.
                tracing::debug!(%e, "a reading of the rest did not come back");
                return;
            }
        };
        #[allow(clippy::cast_precision_loss)] // steps since the pose, far below 2^24
        let seconds = frame as f32 * STEP_SECONDS;
        if reading.not_finite > 0 || !reading.top_mm_s.is_finite() {
            // The solver blew up: not drawn, nothing more computed until it is posed again,
            // and the UI says so (D94b).
            tracing::error!(
                vertices = reading.not_finite,
                seconds,
                "the garment holds no number: the simulation stops"
            );
            motion.stop(frame);
            if motion.judged == Judged::Clear {
                self.engine.set_drape_unstable(revision);
            } else {
                // Perhaps for its flounce: once more, without it.
                motion.judged = Judged::Tangled;
            }
            return;
        }
        // All of it below the field of the skin (the body and its band): nothing can hold
        // it any more, it only falls. Stopped, not drawn, and the UI says so (M4-b M3).
        let floor = self
            .engine
            .scene()
            .drape
            .field()
            .map_or(f32::NEG_INFINITY, |f| f.origin().y);
        if reading.top_y < floor {
            tracing::warn!(
                seconds,
                top_y = reading.top_y,
                floor,
                "the garment slid off the body: the simulation stops"
            );
            motion.stop(frame);
            if motion.judged == Judged::Clear {
                self.engine.set_drape_fell_off(revision);
            } else {
                motion.judged = Judged::Tangled;
            }
            return;
        }
        motion.top_mm_s = reading.top_mm_s;
        if motion.watch.read(seconds, DRAPE_GROW_S, &reading) {
            tracing::info!(
                seconds,
                top_mm_s = reading.top_mm_s,
                "the garment is at rest"
            );
            motion.stop(frame);
            // A flounce is looked at once, before the garment is said to be still.
            if motion.judged == Judged::Clear {
                self.engine.set_drape_at_rest(revision);
            } else {
                motion.judged = Judged::Wanted;
            }
        }
    }

    /// The garment came to rest with a flounce, and where it is came back: at rest if the flounce
    /// crosses nothing, otherwise it is taken off ([`App::take_flounce_off`]).
    fn judge_flounce(&mut self) {
        let ClothUpload { look, motion, .. } = &mut self.cloth;
        let engine = &mut self.engine;
        // Of another garment, or of one that has moved since: the next rest looks again.
        let wanted = match motion.judged {
            Judged::Looking(revision) => Some(revision),
            _ => None,
        };
        let read = |at: &[[f32; 4]]| wanted.is_some() && engine.flounce_crosses(at);
        let Some((tag, crosses)) = look.take(read) else {
            return;
        };
        let Some(revision) = wanted.filter(|&of| of == tag) else {
            return;
        };
        // A map that failed: the device is going, and says so elsewhere.
        if crosses == Some(true) {
            motion.judged = Judged::Tangled;
            return;
        }
        motion.judged = Judged::Clear;
        engine.set_drape_at_rest(revision);
    }

    /// The garment is posed again without a flounce found tangled ([`Engine::refuse_flounce`]): now, or
    /// when the build under way is over. That may give the garment there is, which nobody would look
    /// at again, or another, and then the fall starts anew. If the hand pulled the garment on the way the
    /// tangle may be the hand's: it falls once more with the flounce, to be judged on its own.
    fn take_flounce_off(&mut self) {
        let motion = &self.cloth.motion;
        let Some(revision) = motion.revision.filter(|_| motion.judged == Judged::Tangled) else {
            return;
        };
        let pulled = motion.pulled_at.is_some();
        let posed = if pulled {
            self.engine.try_flounce_again(revision)
        } else {
            self.engine.refuse_flounce(revision)
        };
        if posed {
            tracing::info!(pulled, "the flounce is tangled: the garment is posed again");
            self.needs_redraw = true;
        }
    }

    /// Records the copy of where the garment is, if its flounce is to be judged
    /// ([`App::judge_flounce`]).
    fn encode_look(&mut self, encoder: &mut Option<wgpu::CommandEncoder>) {
        let ClothUpload {
            state,
            motion,
            look,
            ..
        } = &mut self.cloth;
        let wanted = motion.judged == Judged::Wanted;
        let (Some(state), Some(revision)) = (state.as_ref(), motion.revision) else {
            return;
        };
        if !wanted || self.system.gpu_status != GpuStatus::Ok {
            return;
        }
        let Some(pos) = state.buffer(Slot::Positions) else {
            return;
        };
        let encoder = frame_encoder(&self.gpu, &mut self.timers, encoder);
        if look.encode(
            &self.gpu.device,
            encoder,
            pos,
            state.vertex_count(),
            revision,
        ) {
            motion.judged = Judged::Looking(revision);
        }
    }

    /// The answer to the ray the engine asked of the garment, if one came back.
    fn collect_pick(&mut self) {
        let Some(state) = self.cloth.state.as_mut() else {
            return;
        };
        // A garment at rest submits nothing else that would poll.
        if state.pick_pending()
            && let Err(e) = self.gpu.device.poll(wgpu::PollType::Poll)
        {
            tracing::debug!("pick poll: {e}");
        }
        if let Some((tag, hit)) = state.take_pick() {
            self.engine.answer_cloth_ray(tag, hit);
        }
    }

    /// Tells the engine which garment can be taken with the pointer: the one drawn.
    fn reach_cloth(&mut self) {
        let garment = self
            .cloth
            .motion
            .revision
            .filter(|_| DRAPE_GRAB && self.cloth.given.is_some())
            .filter(|_| self.system.gpu_status == GpuStatus::Ok);
        self.engine.set_cloth_in_reach(garment);
    }

    /// Records the pass that answers the ray the engine asks of the garment, if any: before
    /// the steps, on the garment as it is drawn.
    fn encode_pick(&mut self, encoder: &mut Option<wgpu::CommandEncoder>) {
        let Some(state) = self.cloth.state.as_mut().filter(|s| s.pick_ready()) else {
            return;
        };
        if self.system.gpu_status != GpuStatus::Ok {
            return;
        }
        let Some(ray) = self.engine.take_cloth_ray() else {
            return;
        };
        let encoder = frame_encoder(&self.gpu, &mut self.timers, encoder);
        let timer = self.timers.compute_pass(cloth_state::PICK_LABEL);
        let queue = &self.gpu.queue;
        if !state.encode_pick(queue, encoder, ray.tag, ray.origin, ray.direction, timer) {
            self.engine.answer_cloth_ray(ray.tag, None);
        }
    }

    /// What the pointer holds, before `steps` steps: taken, moved once a frame, or let go.
    /// The rest and the limit of the fall count from the release.
    fn hold_cloth(&mut self, steps: u32) {
        let ClothUpload {
            state,
            motion,
            held,
            ..
        } = &mut self.cloth;
        let Some(state) = state.as_mut() else {
            return;
        };
        let hold = self.engine.cloth_hold();
        let Some(hold) = hold else {
            if held.take().is_some() {
                state.release();
            }
            return;
        };
        if *held != Some(hold.id) {
            let garment = self.engine.scene().drape.garment();
            let took =
                garment.is_some_and(|g| state.hold(&self.gpu.queue, g, &hold.hit, hold.point));
            if !took {
                tracing::warn!(
                    triangle = hold.hit.triangle,
                    "the cloth cannot be held there"
                );
                *held = None;
                self.engine.drop_cloth();
                return;
            }
            *held = Some(hold.id);
            motion.pulled_at = Some(motion.frame);
        }
        if steps > 0 {
            #[allow(clippy::cast_precision_loss)] // 4 at most
            let dt = steps as f32 * STEP_SECONDS;
            state.pull(&self.gpu.queue, hold.wanted, dt);
        }
        motion.watch.reset();
        motion.woke_at = motion.frame;
    }

    /// Records the passes of the simulation, before the target is acquired: they are
    /// submitted even if the target skips the frame. While the garment falls, the steps the
    /// time asks for ([`Pace`]) and every [`rest::EVERY_FRAMES`] steps the pass of the rest;
    /// then the normals, which also run in the frame that wrote the garment. Nothing at rest,
    /// nothing in a frame that steps nothing. A garment still falling [`App::drape_max_fall_s`]
    /// after the growth is given up (D94c).
    fn encode_sim(&mut self, encoder: &mut Option<wgpu::CommandEncoder>, now_ms: f64) {
        let ClothUpload {
            state,
            given,
            motion,
            pace,
            ..
        } = &mut self.cloth;
        // The frame that wrote the garment does not step: it wrote megabytes.
        let can_step = self.system.gpu_status == GpuStatus::Ok
            && state.is_some()
            && given.is_some()
            && motion.falling()
            && !motion.fresh;
        let steps = pace.steps(now_ms, self.speed, can_step);
        self.hold_cloth(steps);
        let ClothUpload {
            state,
            given,
            due,
            motion,
            ..
        } = &mut self.cloth;
        let fabric = self
            .trial
            .unwrap_or(solver_fabric(self.engine.document().fabric));
        motion.fresh = false;
        if self.system.gpu_status != GpuStatus::Ok {
            return;
        }
        let Some(state) = state.as_mut() else {
            return;
        };
        let step = steps > 0;
        if given.is_none() || !(step || *due) {
            return;
        }
        let _span = tracing::info_span!(SPAN_SIM_ENCODE).entered();
        let encoder = frame_encoder(&self.gpu, &mut self.timers, encoder);
        if step {
            let passes = self.drape_passes;
            let last = motion.limit(self.max_fall_s);
            for k in 0..steps {
                motion.frame = motion.frame.saturating_add(1);
                let settings = drape_settings(
                    motion.frame,
                    passes.substeps,
                    motion.pushed == Pushed::Folds,
                );
                let block = Uniforms::new(&fabric, &settings);
                let timer = self.timers.compute_pass(solver::LABEL);
                state.encode_step(&self.gpu.queue, encoder, k, &block, passes, timer);
                if motion.frame.is_multiple_of(rest::EVERY_FRAMES) && motion.reading.is_none() {
                    let timer = self.timers.compute_pass(rest::LABEL);
                    if state.encode_rest(encoder, u64::from(motion.frame), timer) {
                        motion.reading = Some(motion.frame);
                        motion.recorded = true;
                    }
                }
                if motion.frame >= last {
                    break;
                }
            }
            if motion.frame >= last
                && let Some(revision) = motion.revision
            {
                #[allow(clippy::cast_precision_loss)] // steps since the pose, far below 2^24
                let seconds = motion.frame as f32 * STEP_SECONDS;
                // Half a skirt of which one piece hangs on a foot: never all of it below the
                // field, and nothing to show.
                let fell = motion.top_mm_s > DRAPE_LOST_MM_S;
                tracing::warn!(
                    seconds,
                    top_mm_s = motion.top_mm_s,
                    fell,
                    "the garment does not come to rest: left as it is"
                );
                motion.stop(motion.frame);
                if !fell {
                    motion.given_up_at = Some(motion.frame);
                }
                if motion.judged == Judged::Clear && fell {
                    self.engine.set_drape_fell_off(revision);
                } else if motion.judged == Judged::Clear {
                    self.engine.set_drape_at_rest(revision);
                } else {
                    // Never at rest with its flounce: again, without it.
                    motion.judged = Judged::Tangled;
                }
            }
        }
        state.encode_normals(encoder, self.timers.compute_pass(normals::LABEL));
        *due = false;
    }

    /// Submits the encoder of the frame, if one was made; whether it was. Then the map of a
    /// reading of the rest recorded in it is asked for ([`App::after_submit`]).
    fn submit(&mut self, encoder: Option<wgpu::CommandEncoder>) -> bool {
        let Some(mut encoder) = encoder else {
            return false;
        };
        self.timers.resolve(&mut encoder);
        self.gpu.queue.submit([encoder.finish()]);
        self.after_submit();
        true
    }

    /// After the submit of the frame: the map of a reading recorded in it is asked for, and
    /// natively the device polled while one is on its way (the browser maps by itself).
    fn after_submit(&mut self) {
        let ClothUpload {
            state,
            motion,
            look,
            ..
        } = &mut self.cloth;
        let Some(state) = state.as_mut() else {
            return;
        };
        look.submitted();
        if std::mem::take(&mut motion.recorded) {
            state.rest_submitted();
        }
        state.pick_submitted();
        if (state.rest_pending() || look.pending())
            && let Err(e) = self.gpu.device.poll(wgpu::PollType::Poll)
        {
            tracing::debug!("rest poll: {e}");
        }
    }

    fn hide_cloth(&mut self) {
        if self.cloth.given.take().is_some() {
            self.renderer.set_cloth(None);
            self.needs_redraw = true;
        }
        self.cloth.due = false;
    }

    /// The pieces hidden under the garment: the selected one and the one under the pointer
    /// tinted in it (M4-b M4). A uniform written only when they change, and never without a
    /// garment drawn.
    fn mark_cloth(&mut self) {
        let marks = if self.cloth.given.is_some() {
            cloth_marks(&self.engine)
        } else {
            ClothMarks::default()
        };
        if self.renderer.set_cloth_marks(marks) {
            self.needs_redraw = true;
        }
    }

    /// The look of the document's fabric (D72): a uniform written only when the fabric
    /// changes.
    fn style_cloth(&mut self) {
        let fabric = self.engine.document().fabric;
        if fabric != self.styled {
            self.styled = fabric;
            self.renderer.set_cloth_style(cloth_style(fabric));
            self.needs_redraw = true;
        }
    }

    /// Writes the engine's pieces into their buffers when they changed since the last
    /// upload. The buffers grow by doubling; pieces that fit are rewritten in place, and the
    /// renderer gets the buffers again only when they or the index count change.
    fn upload_pieces(&mut self) {
        let draw = self.engine.scene().pieces.draw();
        if self.pieces.revision == Some(draw.revision()) {
            return;
        }
        self.pieces.revision = Some(draw.revision());
        self.needs_redraw = true;
        let index_count = u32::try_from(draw.indices.len()).unwrap_or(u32::MAX);
        if index_count == 0 {
            if self.pieces.index_count != 0 {
                self.renderer.set_pieces(None);
                self.pieces.index_count = 0;
            }
            return;
        }
        let _span = tracing::debug_span!("pieces_upload").entered();
        let vertices = u32::try_from(draw.positions.len()).unwrap_or(u32::MAX);
        let fits = self
            .pieces
            .buffers
            .as_ref()
            .is_some_and(|_| vertices <= self.pieces.vertex_capacity)
            && index_count <= self.pieces.index_capacity;
        let mut fresh = false;
        if !fits {
            self.pieces.vertex_capacity = vertices
                .max(self.pieces.vertex_capacity)
                .next_power_of_two();
            self.pieces.index_capacity = index_count
                .max(self.pieces.index_capacity)
                .next_power_of_two();
            self.pieces.buffers = Some(PieceBuffers::create(
                &self.gpu.device,
                self.pieces.vertex_capacity,
                self.pieces.index_capacity,
            ));
            fresh = true;
        }
        if let Some(buffers) = &mut self.pieces.buffers {
            buffers.write(
                &self.gpu.queue,
                &draw.positions,
                &draw.normals,
                &draw.colors,
                &draw.indices,
            );
            if fresh || self.pieces.index_count != index_count {
                self.pieces.index_count = index_count;
                self.renderer.set_pieces(Some(buffers.clone()));
            }
        }
    }

    pub fn size(&self) -> PhysicalSize {
        self.size
    }

    /// Device pixels per CSS pixel, as last given to [`App::resize`].
    pub fn scale(&self) -> f32 {
        self.scale
    }

    /// GPU time of each pass in the latest measured frame. While measuring, it lags the
    /// current frame by 2–4 drawn frames; it is cleared when measuring starts again.
    pub fn pass_timings(&self) -> &[PassTiming] {
        self.timers.latest()
    }

    /// GPU readings discarded since startup because a timestamp was missing or went back.
    pub fn discarded_gpu_readings(&self) -> u64 {
        self.timers.discarded()
    }

    /// Asks for GPU timings even with the performance overlay off (headless runner,
    /// benchmarks). Without this or the overlay, drawn frames are not timed.
    pub fn set_gpu_timing(&mut self, on: bool) {
        self.gpu_timing = on;
    }

    /// Frames drawn and submitted since startup, saturating at `u32::MAX`.
    pub fn rendered_frames(&self) -> u32 {
        self.rendered_frames
    }

    /// Whether the GPU can still draw; also sent to the UI in the `system` section.
    pub fn gpu_status(&self) -> GpuStatus {
        self.system.gpu_status
    }

    /// CPU time of the last completed [`App::frame`], 0 without a clock.
    pub fn last_frame_cpu_ms(&self) -> f32 {
        self.last_cpu_ms
    }

    /// Sets the clock that measures the CPU time of a frame. Natively the default is
    /// `std::time::Instant`; on wasm32 there is none until the bridge sets `performance.now`.
    /// The engine caps the recomputation of curves with the same clock (D27).
    pub fn set_clock(&mut self, clock: ClockMs) {
        self.clock = Some(clock);
        self.engine.set_clock(Some(clock));
    }

    /// New size in physical pixels and the device pixel ratio. A new size redraws; the engine
    /// gets the size in CSS px (a new scale alone changes it too).
    pub fn resize(&mut self, size: PhysicalSize, scale: f32) {
        self.scale = scale;
        self.engine
            .set_viewport(css(size.width, scale), css(size.height, scale), scale);
        if size == self.size {
            return;
        }
        self.size = size;
        self.target.resize(&self.gpu, size);
        self.renderer.resize(size);
        self.needs_redraw = true;
    }

    /// Runs one frame. `now_ms` is the display time (`requestAnimationFrame`); it paces the
    /// fall of the garment (see the module docs) and the `perf` section. A `now_ms` that is
    /// not finite or goes back does not stop either.
    pub fn frame(&mut self, now_ms: f64) -> FrameOutcome<'_> {
        let start = self.clock.map(|now| now());
        let frame_span = tracing::info_span!(SPAN_FRAME).entered();

        let dirty = {
            let _span = tracing::info_span!(SPAN_COMMANDS).entered();
            let dirty = self.engine.process_commands();
            self.engine.tick_cloth(now_ms);
            dirty
        };
        {
            let _span = tracing::info_span!(SPAN_GRAPH).entered();
            self.engine.update_graph();
            self.upload_lines();
            self.upload_pieces();
            self.collect_rest();
            self.judge_flounce();
            self.take_flounce_off();
            self.collect_pick();
            self.upload_cloth();
            self.reach_cloth();
            self.mark_cloth();
            self.style_cloth();
            // After the garment: whether it is drawn picks the shape of the body.
            self.upload_body();
            let mirror = self.engine.mirror_on();
            if mirror != self.mirror {
                self.mirror = mirror;
                self.renderer.set_mirror(mirror);
                self.needs_redraw = true;
            }
        }

        self.refresh_gpu_status();
        let view_changed = self.engine.take_view_changed();
        // Nothing to draw into at an empty size: no acquire, no submit, no frame counted.
        // The resize back to a real size asks for the redraw.
        let draw =
            (self.needs_redraw || view_changed || !dirty.is_empty() || self.engine.perf_overlay())
                && self.system.gpu_status == GpuStatus::Ok
                && !self.size.is_empty();
        self.timers
            .set_measuring(self.gpu_timing || self.engine.perf_overlay());
        // Created on first use by `frame_encoder`, so a skipped frame records nothing.
        let mut encoder: Option<wgpu::CommandEncoder> = None;

        {
            let _span = tracing::info_span!(SPAN_SIM).entered();
            self.encode_pick(&mut encoder);
            self.encode_sim(&mut encoder, now_ms);
            self.encode_look(&mut encoder);
        }

        let (acquired, submitted) = {
            let _span = tracing::info_span!(SPAN_RENDER).entered();
            let acquired = if draw {
                self.target.acquire(&self.gpu)
            } else {
                None
            };
            if let Some(frame) = &acquired {
                self.update_input();
                let encoder = frame_encoder(&self.gpu, &mut self.timers, &mut encoder);
                self.renderer.render(
                    &mut FrameCx {
                        encoder,
                        target: frame.view(),
                        timers: &mut self.timers,
                    },
                    &self.input,
                );
            } else if draw {
                // Skipped by the target: whatever asked for this frame asks again (M1).
                self.needs_redraw = true;
            }
            (acquired, self.submit(encoder.take()))
        };
        let rendered = acquired.is_some();

        {
            let _span = tracing::info_span!(SPAN_PRESENT).entered();
            if let Some(frame) = acquired {
                self.target.present(&self.gpu, frame);
                self.needs_redraw = false;
                self.rendered_frames = self.rendered_frames.saturating_add(1);
            }
            if submitted {
                self.timers.end_frame(&self.gpu);
            }
        }

        let ui_span = tracing::info_span!(SPAN_UI_UPDATE).entered();
        // A surface lost in this frame's acquire reaches the UI with this frame's update.
        self.refresh_gpu_status();
        self.pace_perf(now_ms);
        if let (Some(start), Some(now)) = (start, self.clock) {
            // Frame times are far below f32 precision limits.
            #[allow(clippy::cast_possible_truncation)]
            let cpu_ms = (now() - start) as f32;
            // A clock that goes back or breaks gives 0, not a negative or NaN time.
            self.last_cpu_ms = if cpu_ms.is_finite() {
                cpu_ms.max(0.0)
            } else {
                0.0
            };
        }
        let update_json = self.engine.write_update_json();
        drop(ui_span);
        drop(frame_span);
        FrameOutcome {
            rendered,
            update_json,
        }
    }

    /// Camera and viewport of the engine into the frame input; the renderer uploads its
    /// uniform only when this changed.
    fn update_input(&mut self) {
        let camera = self.engine.camera();
        let viewport = self.engine.viewport();
        self.input.view = camera.view();
        self.input.proj = camera.proj(viewport.aspect());
        self.input.eye = camera.eye();
        self.input.light_dir = theme::light_world(&self.input.view);
        // Sizes are far below f32 precision limits.
        #[allow(clippy::cast_precision_loss)]
        let viewport_px = [self.size.width as f32, self.size.height as f32];
        self.input.viewport_px = viewport_px;
        self.input.px_scale = self.scale;
    }

    /// Moves `gpu_status` away from `ok` when the device or the surface is lost, and queues
    /// the `system` section. Final: a lost GPU does not come back without a reload.
    fn refresh_gpu_status(&mut self) {
        if self.system.gpu_status != GpuStatus::Ok {
            return;
        }
        let status = if self.device_lost.load(Ordering::Acquire) {
            GpuStatus::DeviceLost
        } else if self.target.is_lost() {
            GpuStatus::SurfaceLost
        } else {
            return;
        };
        self.system.gpu_status = status;
        if status == GpuStatus::DeviceLost {
            self.engine
                .set_drape_blocked(Some(DrapeUnavailable::DeviceLost));
        }
        // Once per page: the clone is not in the steady-state loop.
        self.engine.set_system(self.system.clone());
    }

    /// Sends fresh timings at most every [`PERF_INTERVAL_MS`], only with the overlay on.
    fn pace_perf(&mut self, now_ms: f64) {
        if !self.engine.perf_overlay() {
            self.last_perf_ms = None;
            self.frames_since_perf = PERF_FALLBACK_FRAMES;
            return;
        }
        self.frames_since_perf = self.frames_since_perf.saturating_add(1);
        if !perf_due(self.last_perf_ms, self.frames_since_perf, now_ms) {
            return;
        }
        if now_ms.is_finite() {
            self.last_perf_ms = Some(now_ms);
        }
        self.frames_since_perf = 0;
        self.perf.frame_cpu_ms = self.last_cpu_ms;
        copy_timings(self.timers.latest(), &mut self.perf.passes);
        self.engine.set_perf(&self.perf);
    }
}

/// Physical pixels to CSS px; a broken `scale` counts as 1.
/// The shape of the body that is drawn.
///
/// - Without a garment drawn: the surface under the ease (the tailoring form with "Manichino"
///   on, the skin with it off), which is the working surface that lines and pieces lie on
///   when the garment has no ease. Not the skin under a form: lines and pieces would hang
///   in the air over its hollows, up to 4 cm between the breasts (risk R7 of
///   `docs/plans/M2-forma.md`; `docs/DECISIONS.md`, "M2-F04"). With ease the working surface
///   stands out of it by up to `EASE_MAX_MM` all round: drawn opaque, the ease would look
///   like a fatter body. It is drawn as a translucent shell instead (M4-T33, D97), with the
///   lines and the pieces on it.
/// - With a garment drawn (`worn`): the skin, which the garment rests on (D67). The working
///   surface stands out of the skin by the ease and the form, up to 25 mm where the form
///   bridges the thighs: it would show through the fabric, which lies 1.5–2 mm off the skin
///   (M4-T25). The renderer then draws no pieces nor lines, which stay on the working surface.
fn drawn_body(body: &crate::scene::BodyScene, worn: bool) -> (&[glam::Vec3A], &[glam::Vec3A]) {
    if worn {
        (body.skin_positions(), body.skin_normals())
    } else {
        (body.base_positions(), body.base_normals())
    }
}

/// The shell of the ease (M4-T33): the working surface, drawn translucent around the body
/// while the ease is above 0 and no garment is drawn.
struct ShellUpload {
    /// Its own vertex buffers, the index buffer of the body.
    buffers: BodyBuffers,
    /// Whether the renderer was given `buffers` to draw.
    drawn: bool,
}

/// The vertex buffers of the shell of the ease, for `vertex_count` vertices, with the index
/// buffer of `body`: the same mesh, another shape.
fn shell_buffers(device: &wgpu::Device, body: &BodyBuffers, vertex_count: usize) -> BodyBuffers {
    let vertex_count = u32::try_from(vertex_count).expect("vertex count fits in u32");
    let own = BodyBuffers::create(device, vertex_count, 0);
    BodyBuffers {
        indices: body.indices.clone(),
        index_count: body.index_count,
        ..own
    }
}

fn css(physical: u32, scale: f32) -> f32 {
    let scale = if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    };
    // Sizes are far below f32 precision limits.
    #[allow(clippy::cast_precision_loss)]
    let physical = physical as f32;
    physical / scale
}

/// The encoder of this frame, created on first use; creating it starts the GPU timers' frame.
fn frame_encoder<'e>(
    gpu: &Gpu,
    timers: &mut GpuTimers,
    encoder: &'e mut Option<wgpu::CommandEncoder>,
) -> &'e mut wgpu::CommandEncoder {
    encoder.get_or_insert_with(|| {
        timers.begin_frame();
        gpu.device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("mou.frame"),
            })
    })
}

/// A `perf` section is due: [`PERF_INTERVAL_MS`] after the last one (`last_ms`, always
/// finite), at once if the clock went back (page restored, new time origin), and every
/// [`PERF_FALLBACK_FRAMES`] frames while `now_ms` is NaN or infinite.
fn perf_due(last_ms: Option<f64>, frames_since: u32, now_ms: f64) -> bool {
    if !now_ms.is_finite() {
        return frames_since >= PERF_FALLBACK_FRAMES;
    }
    last_ms.is_none_or(|last| now_ms - last >= PERF_INTERVAL_MS || now_ms < last)
}

/// Copies `timings` into `views`, reusing their strings: no allocation once warmed up.
fn copy_timings(timings: &[PassTiming], views: &mut Vec<PassTimingView>) {
    views.truncate(timings.len());
    for (i, timing) in timings.iter().enumerate() {
        if let Some(view) = views.get_mut(i) {
            view.label.clear();
            view.label.push_str(timing.label);
            view.gpu_ms = timing.gpu_ms;
        } else {
            views.push(PassTimingView {
                label: timing.label.to_owned(),
                gpu_ms: timing.gpu_ms,
            });
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[allow(clippy::unnecessary_wraps)]
fn default_clock() -> Option<ClockMs> {
    fn now_ms() -> f64 {
        static ORIGIN: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
        ORIGIN
            .get_or_init(std::time::Instant::now)
            .elapsed()
            .as_secs_f64()
            * 1000.0
    }
    Some(now_ms)
}

/// `std::time::Instant` panics on wasm32-unknown-unknown: the bridge sets the clock.
#[cfg(target_arch = "wasm32")]
fn default_clock() -> Option<ClockMs> {
    None
}

#[cfg(test)]
mod tests {
    use mou_render::ClothStyle;

    use super::*;

    /// Tela runs and looks as before the presets, to the bit; every other preset looks other.
    #[test]
    fn tela_is_the_calico_of_the_solver_and_of_the_renderer() {
        let bits =
            |f: Fabric| [f.density, f.warp, f.weft, f.bias, f.bend, f.friction].map(f32::to_bits);
        assert_eq!(bits(solver_fabric(FabricPreset::Tela)), bits(Fabric::TELA));
        assert_eq!(cloth_style(FabricPreset::Tela), ClothStyle::TELA);
        assert_eq!(cloth_style(FabricPreset::default()), ClothStyle::default());
        for preset in FabricPreset::ALL {
            if preset != FabricPreset::Tela {
                assert_ne!(cloth_style(preset), ClothStyle::TELA, "{preset:?}");
                assert_ne!(solver_fabric(preset), Fabric::TELA, "{preset:?}");
            }
        }
    }

    #[test]
    fn timings_are_copied_in_place() {
        let mut views = Vec::new();
        let a = [
            PassTiming {
                label: "main",
                gpu_ms: 1.0,
            },
            PassTiming {
                label: "ui",
                gpu_ms: 2.0,
            },
        ];
        copy_timings(&a, &mut views);
        assert_eq!(views.len(), 2);
        let ptr = views[0].label.as_ptr();
        copy_timings(&a[..1], &mut views);
        assert_eq!(views.len(), 1);
        assert_eq!(views[0].label, "main");
        assert_eq!(views[0].label.as_ptr(), ptr);
        copy_timings(&[], &mut views);
        assert_eq!(views.len(), 0);
    }

    /// The steps of the frames at `times`, falling all along at `speed` (the first frame
    /// only sets the clock, as the frame that wrote the garment does).
    fn paced(speed: f32, times: &[f64]) -> Vec<u32> {
        let mut pace = Pace::default();
        pace.steps(times[0], speed, false);
        times[1..]
            .iter()
            .map(|&t| pace.steps(t, speed, true))
            .collect()
    }

    /// Display times from 1000 ms at the given intervals.
    fn clock(intervals: impl IntoIterator<Item = f64>) -> Vec<f64> {
        let mut t = 1000.0;
        let mut out = vec![t];
        for dt in intervals {
            t += dt;
            out.push(t);
        }
        out
    }

    #[test]
    fn at_60_hz_with_jitter_every_frame_steps_once() {
        let jitter = [16.6, 16.7, 16.8, 16.7, 16.6, 16.6, 16.8];
        let times = clock((0..600).map(|i| jitter[i % jitter.len()]));
        assert!(paced(1.0, &times).iter().all(|&n| n == 1));
        // Always early or always late by the jitter: still one, never 0 or 2.
        for dt in [16.6, 16.8, 1000.0 / 60.0, 16.0, 17.5] {
            let steps = paced(1.0, &clock(std::iter::repeat_n(dt, 600)));
            assert!(steps.iter().all(|&n| n == 1), "{dt} ms");
        }
    }

    #[test]
    fn at_120_hz_one_step_every_two_frames_and_at_30_hz_two() {
        let steps = paced(1.0, &clock(std::iter::repeat_n(1000.0 / 120.0, 600)));
        assert_eq!(steps.iter().sum::<u32>(), 300);
        assert!(
            steps.chunks(2).all(|p| p.iter().sum::<u32>() == 1),
            "{steps:?}"
        );
        assert!(steps.iter().all(|&n| n <= 1));
        let steps = paced(1.0, &clock(std::iter::repeat_n(1000.0 / 30.0, 300)));
        assert!(steps.iter().all(|&n| n == 2));
    }

    #[test]
    fn at_speed_2_the_fall_takes_half_the_time() {
        let jitter = [16.6, 16.7, 16.8];
        let steps = paced(2.0, &clock((0..300).map(|i| jitter[i % 3])));
        assert!(steps.iter().all(|&n| n == 2));
        let steps = paced(2.0, &clock(std::iter::repeat_n(1000.0 / 120.0, 300)));
        assert!(steps.iter().all(|&n| n == 1));
        let steps = paced(0.5, &clock(std::iter::repeat_n(1000.0 / 60.0, 300)));
        assert_eq!(steps.iter().sum::<u32>(), 150);
    }

    #[test]
    fn a_pause_is_not_caught_up_and_leaves_no_debt() {
        let mut intervals = vec![1000.0 / 60.0; 10];
        intervals.push(30_000.0); // the tab back from the background
        intervals.extend([1000.0 / 60.0; 10]);
        let steps = paced(1.0, &clock(intervals));
        assert!(steps.iter().all(|&n| n == 1), "{steps:?}");
        // A hitch shorter than a pause: at most the cap, then nothing owed.
        let mut intervals = vec![1000.0 / 60.0; 5];
        intervals.push(200.0);
        intervals.extend([1000.0 / 60.0; 5]);
        let steps = paced(1.0, &clock(intervals));
        assert_eq!(steps[5], STEPS_CAP);
        assert!(steps[6..].iter().all(|&n| n == 1), "{steps:?}");
        // A speed that asks for more (tests) gets it.
        let steps = paced(4.0, &clock([1000.0 / 60.0, 200.0]));
        assert_eq!(steps, [4, MAX_STEPS_PER_FRAME]);
    }

    /// The frames of a display at `period` ms whose work is `cpu` ms plus `step` ms a step:
    /// each frame is shown at the first refresh after its work, and the interval a frame sees
    /// is the time of the frame before. `light` frames that cannot step first (preparing,
    /// then the one that wrote the garment), then `frames` falling at `speed`.
    fn under_load(
        speed: f32,
        period: f64,
        cpu: f64,
        step: f64,
        light: usize,
        frames: usize,
    ) -> Vec<u32> {
        let mut pace = Pace::default();
        let mut now = 1000.0;
        let mut work = cpu;
        for _ in 0..light {
            pace.steps(now, speed, false);
            now += (work / period).ceil().max(1.0) * period;
        }
        // The frame that wrote the garment: megabytes, three refreshes.
        pace.steps(now, speed, false);
        now += 3.0 * period;
        (0..frames)
            .map(|_| {
                let n = pace.steps(now, speed, true);
                work = cpu + step * f64::from(n);
                now += (work / period).ceil().max(1.0) * period;
                n
            })
            .collect()
    }

    /// The refresh after `work` ms on a display at `period` ms.
    fn vsync(work: f64, period: f64) -> f64 {
        (work / period).ceil().max(1.0) * period
    }

    /// Frames that cannot step at the intervals `light` (the last one is the frame that wrote
    /// the garment), then `frames` falling at `speed`, frame `i` of `n` steps followed by
    /// `interval(i, n)` ms.
    fn scripted(
        speed: f32,
        light: &[f64],
        frames: usize,
        mut interval: impl FnMut(usize, u32) -> f64,
    ) -> Vec<u32> {
        let mut pace = Pace::default();
        let mut now = 1000.0;
        for dt in light {
            pace.steps(now, speed, false);
            now += dt;
        }
        (0..frames)
            .map(|i| {
                let n = pace.steps(now, speed, true);
                now += interval(i, n);
                n
            })
            .collect()
    }

    /// M4-2 M1: once braked the fall stays at one step a frame until it stops, whatever a
    /// single frame does, and the display's interval is learnt from frames that cannot step
    /// only, at their shortest: a slow preparation teaches nothing.
    #[test]
    fn the_brake_holds_against_irregular_frames() {
        let p60 = 1000.0 / 60.0;
        let k = SLOW_FRAMES as usize;
        let mut light = vec![p60; 30];
        light.push(3.0 * p60);
        // A step of 10 ms; braked, one frame misses a refresh more (a GC, the UI).
        let steps = scripted(DRAPE_SPEED, &light, 600, |i, n| {
            vsync(3.0 + 10.0 * f64::from(n), p60) + if i == 20 { p60 } else { 0.0 }
        });
        assert!(steps[..k].iter().all(|&n| n == 2), "{steps:?}");
        assert!(steps[k..].iter().all(|&n| n == 1), "{steps:?}");
        // A slow preparation, its first frame cold: the frames before it set the display.
        let mut light = vec![p60; 20];
        light.push(200.0);
        light.extend([50.0; 30]);
        light.push(3.0 * p60);
        let steps = scripted(DRAPE_SPEED, &light, 600, |_, n| {
            vsync(3.0 + 10.0 * f64::from(n), p60)
        });
        assert!(steps[..k].iter().all(|&n| n == 2), "{steps:?}");
        assert!(steps[k..].iter().all(|&n| n == 1), "{steps:?}");
        // 120 Hz, a fast GPU: one step a frame at the speed of the product, never braked.
        let p120 = 1000.0 / 120.0;
        let steps = scripted(DRAPE_SPEED, &[p120; 30], 240, |_, n| {
            vsync(3.0 + 2.0 * f64::from(n), p120)
        });
        assert!(steps.iter().all(|&n| n == 1), "{steps:?}");
        // A load from elsewhere, one frame slow and one fast: no brake, and never two after
        // one.
        let steps = scripted(DRAPE_SPEED, &[p60; 30], 300, |i, _| {
            if i % 2 == 0 { 2.0 * p60 } else { p60 }
        });
        let first_one = steps.iter().position(|&n| n == 1).unwrap_or(steps.len());
        assert!(steps[first_one..].iter().all(|&n| n == 1), "{steps:?}");
        assert!(steps.iter().all(|&n| n <= STEPS_CAP), "{steps:?}");
        // A display at 30 Hz with a fast GPU: two steps a frame, never braked.
        let p30 = 1000.0 / 30.0;
        let steps = scripted(DRAPE_SPEED, &[p30; 30], 300, |_, n| {
            vsync(3.0 + 4.0 * f64::from(n), p30)
        });
        assert!(steps.iter().all(|&n| n == 2), "{steps:?}");
    }

    /// M4-1 M1: a GPU on which two steps do not fit in a frame. Without the brake the steps
    /// owed grew with the frame, up to four a frame at 20 fps; with it never more than
    /// [`STEPS_CAP`], and after [`SLOW_FRAMES`] slow frames one a frame at the display's rate:
    /// the fall takes longer, it still comes to rest.
    #[test]
    fn slow_frames_slow_the_fall_not_the_frames() {
        let period = 1000.0 / 60.0;
        // A step of 10 ms (Chrome on a laptop): two of them miss the refresh.
        let steps = under_load(DRAPE_SPEED, period, 3.0, 10.0, 30, 1200);
        assert!(steps.iter().all(|&n| n <= STEPS_CAP), "{steps:?}");
        let k = SLOW_FRAMES as usize;
        assert!(steps[..k].iter().all(|&n| n == 2), "{steps:?}");
        assert!(steps[k..].iter().all(|&n| n == 1), "{steps:?}");
        // The fall of the dress at 44 (384 steps at rest, D100) is reached all the same.
        let rest = steps
            .iter()
            .scan(0, |sum, &n| {
                *sum += n;
                Some(*sum)
            })
            .position(|sum| sum >= 384);
        assert!(rest.is_some_and(|f| f < 400), "{rest:?}");
        // The same frames, deterministic.
        assert_eq!(steps, under_load(DRAPE_SPEED, period, 3.0, 10.0, 30, 1200));
        // A step of 20 ms: even one misses the refresh, but one is faster than two.
        let steps = under_load(DRAPE_SPEED, period, 3.0, 20.0, 30, 600);
        assert!(steps[..k].iter().all(|&n| n == 2), "{steps:?}");
        assert!(steps[k..].iter().all(|&n| n == 1), "{steps:?}");
        // The display goes from 60 to 30 Hz while it falls: braked for the rest of the fall
        // (the safe side; the next fall learns 30 Hz from the frames that cannot step).
        let mut pace = Pace::default();
        let mut now = 1000.0;
        for _ in 0..5 {
            pace.steps(now, 2.0, false);
            now += period;
        }
        let steps: Vec<u32> = (0..40)
            .map(|_| {
                let n = pace.steps(now, 2.0, true);
                now += 2.0 * period;
                n
            })
            .collect();
        assert!(steps[..k].iter().all(|&n| n == 2), "{steps:?}");
        assert!(steps[k..].iter().all(|&n| n == 1), "{steps:?}");
        // Fast frames: two steps a frame all along, as before (the goldens' clock).
        let steps = under_load(DRAPE_SPEED, period, 3.0, 4.0, 30, 600);
        assert!(steps.iter().all(|&n| n == 2), "{steps:?}");
        // A display at 30 Hz is not a slow GPU: two steps a frame at speed 1.
        let steps = under_load(1.0, 1000.0 / 30.0, 3.0, 4.0, 30, 300);
        assert!(steps.iter().all(|&n| n == 2), "{steps:?}");
        // A garment written again: the brake is forgotten, the next fall tries the cap.
        let mut pace = Pace::default();
        let mut now = 1000.0;
        for _ in 0..5 {
            pace.steps(now, 2.0, false);
            now += period;
        }
        for _ in 0..k {
            assert_eq!(pace.steps(now, 2.0, true), 2);
            now += 2.0 * period;
        }
        assert_eq!(pace.steps(now, 2.0, true), 1, "slow: one step");
        now += period;
        assert_eq!(pace.steps(now, 2.0, false), 0);
        now += period;
        assert_eq!(pace.steps(now, 2.0, true), 2, "a new fall tries the cap");
    }

    #[test]
    fn without_a_clock_the_speed_rounded_steps_every_frame() {
        for (speed, n) in [(1.0, 1), (2.0, 2), (4.0, 4), (0.25, 1), (1.4, 1)] {
            let mut pace = Pace::default();
            for now in [f64::NAN, f64::INFINITY, f64::NAN] {
                assert_eq!(pace.steps(now, speed, true), n, "{speed} at {now}");
            }
        }
        // A clock that goes back: one frame's worth, then the time from there.
        let steps = paced(1.0, &[1000.0, 1016.7, 500.0, 516.7, 533.4]);
        assert_eq!(steps, [1, 1, 1, 1]);
        // The time stands still: nothing to step.
        assert_eq!(paced(1.0, &[1000.0, 1000.0, 1000.0]), [0, 0]);
    }

    /// M4-b m4: a clock that stands still, or creeps (seconds given as ms), is no clock after
    /// [`STALL_FRAMES`] frames: the fall goes on at the speed rounded, and a clock that moves
    /// again is followed again.
    #[test]
    fn a_clock_that_stands_still_does_not_stop_the_fall() {
        let n = STALL_FRAMES as usize;
        let stuck = paced(2.0, &vec![1000.0; 2 * n + 1]);
        assert!(stuck[..n - 1].iter().all(|&s| s == 0), "{stuck:?}");
        assert!(stuck[n - 1..].iter().all(|&s| s == 2), "{stuck:?}");
        let creeping = paced(1.0, &clock(std::iter::repeat_n(1.0 / 60.0, 600)));
        assert!(creeping[n - 1..].iter().all(|&s| s == 1), "{creeping:?}");
        // The clock moves again: the time from there.
        let mut intervals = vec![0.0; 2 * n];
        intervals.extend([1000.0 / 120.0; 4]);
        let steps = paced(1.0, &clock(intervals));
        assert_eq!(steps[2 * n..], [0, 1, 0, 1], "{steps:?}");
    }

    #[test]
    fn a_frame_that_cannot_step_forgets_the_time_owed() {
        let mut pace = Pace::default();
        pace.steps(0.0, 1.0, false);
        assert_eq!(pace.steps(1000.0 / 120.0, 1.0, true), 0, "half a step owed");
        // The garment written again: that frame does not step and forgets the half.
        assert_eq!(pace.steps(2000.0 / 120.0, 1.0, false), 0);
        assert_eq!(pace.steps(3000.0 / 120.0, 1.0, true), 0, "not inherited");
        assert_eq!(pace.steps(4000.0 / 120.0, 1.0, true), 1);
    }

    #[test]
    fn the_fall_is_given_up_after_the_limit() {
        assert_eq!(fall_limit(DRAPE_MAX_FALL_S), 1290);
        assert_eq!(fall_limit(0.5), 120);
        assert_eq!(fall_limit(0.0), 90);
    }

    #[test]
    fn after_a_wake_the_limit_does_not_count_the_growth_again() {
        let fall = fall_steps(DRAPE_MAX_FALL_S);
        assert_eq!(fall, 1200);
        let mut motion = Motion::default();
        motion.start(1, 0, false);
        assert_eq!(motion.limit(DRAPE_MAX_FALL_S), 1290, "from the pose");
        // Woken long after the growth: 20 s from the wake, not 21.5.
        motion.frame = 2000;
        motion.wake(1);
        assert_eq!(motion.limit(DRAPE_MAX_FALL_S), 2000 + fall);
        // Woken during the growth: the growth still runs, the limit is the one from the pose.
        motion.start(2, 1, false);
        motion.frame = 30;
        motion.wake(2);
        assert_eq!(motion.limit(DRAPE_MAX_FALL_S), 1290);
        motion.frame = 89;
        motion.wake(3);
        assert_eq!(motion.limit(DRAPE_MAX_FALL_S), 1290);
        motion.frame = 91;
        motion.wake(4);
        assert_eq!(motion.limit(DRAPE_MAX_FALL_S), 91 + fall);
    }

    #[test]
    fn perf_pacing_follows_the_display_time() {
        assert!(perf_due(None, 0, 0.0), "first section at once");
        assert!(!perf_due(Some(1000.0), 1, 1000.0 + PERF_INTERVAL_MS - 1.0));
        assert!(perf_due(Some(1000.0), 1, 1000.0 + PERF_INTERVAL_MS));
        assert!(
            perf_due(Some(1000.0), 1, 10.0),
            "a clock that goes back restarts"
        );
    }

    #[test]
    fn perf_pacing_survives_a_broken_display_time() {
        for now in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert!(!perf_due(Some(1000.0), 1, now), "{now}: not every frame");
            assert!(!perf_due(None, PERF_FALLBACK_FRAMES - 1, now), "{now}");
            assert!(perf_due(Some(1000.0), PERF_FALLBACK_FRAMES, now), "{now}");
            assert!(
                perf_due(None, PERF_FALLBACK_FRAMES, now),
                "{now}: never stuck"
            );
        }
    }
}

// The buffers of the garment have at least the usages the renderer draws them with.
const _: () = {
    use mou_render::{
        CLOTH_INDEX_USAGES, CLOTH_NORMAL_USAGES, CLOTH_POSITION_USAGES, CLOTH_REST_USAGES,
    };
    assert!(cloth_state::VERTEX_USAGES.contains(CLOTH_POSITION_USAGES));
    assert!(cloth_state::VERTEX_USAGES.contains(CLOTH_NORMAL_USAGES));
    assert!(cloth_state::VERTEX_USAGES.contains(CLOTH_REST_USAGES));
    assert!(cloth_state::INDEX_USAGES.contains(CLOTH_INDEX_USAGES));
};

// The draw list of the core is the instance buffer of the line pass: same size, same fields
// at the same offsets.
const _: () = {
    use mou_render::LineInstance;
    use std::mem::offset_of;
    assert!(LINE_SEG_BYTES as u64 == LINE_INSTANCE_SIZE);
    assert!(size_of::<LineSeg>() == size_of::<LineInstance>());
    assert!(offset_of!(LineSeg, a) == offset_of!(LineInstance, a));
    assert!(offset_of!(LineSeg, width_px) == offset_of!(LineInstance, width_px));
    assert!(offset_of!(LineSeg, b) == offset_of!(LineInstance, b));
    assert!(offset_of!(LineSeg, color) == offset_of!(LineInstance, color));
};

/// The line instances on the GPU and the bytes they are written from.
#[derive(Default)]
struct LineUpload {
    /// Revision of the draw list in `buffer`; `None` before the first upload.
    revision: Option<u32>,
    bytes: Vec<u8>,
    buffer: Option<wgpu::Buffer>,
}

// `scene::trim`, which is there without a renderer, writes what the renderer reads.
#[allow(clippy::float_cmp)] // the same constant twice
const _: () = assert!(crate::scene::trim::REACH_MM == mou_render::CLOTH_TRIM_REACH_MM);
const _: () = assert!(crate::scene::smooth::AROUND_NONE == mou_render::CLOTH_AROUND_NONE);
#[allow(clippy::float_cmp)] // the same constants twice
const _: () = assert!(
    crate::scene::worn_zip::ZIP_REACH_MM == mou_render::CLOTH_ZIP_REACH_MM
        && crate::scene::worn_zip::ZIP_OPEN_MM == mou_render::CLOTH_ZIP_OPEN_MM
);

/// The garment on the GPU and what the renderer was given of it.
struct ClothUpload {
    /// `None` when the device lacks a limit the simulation needs.
    state: Option<ClothState>,
    finish: FinishUpload,
    /// [`DrapeScene::stiff_revision`] of the hinges in `state`.
    stiff: u64,
    /// Generation of `state` the renderer was given; `None` when it has no garment.
    given: Option<u64>,
    /// A garment was written and its passes have not run yet.
    due: bool,
    /// The revision of the field of the skin in `state`.
    field: Option<u64>,
    /// Whether the steps run the contact of cloth on cloth: [`DRAPE_TOUCH`] unless a test
    /// sets it ([`App::set_drape_touch`]).
    touch: bool,
    /// The fabric the contact of the garment in `state` was last written for; `None` while
    /// it is off, or not written yet.
    touch_in: Option<FabricPreset>,
    /// The grab of the engine the solver was told of ([`Engine::cloth_hold`]).
    held: Option<u64>,
    /// How far the garment in `state` has fallen.
    motion: Motion,
    /// Where a garment with a flounce came to rest, read back once ([`App::judge_flounce`]).
    look: Look,
    /// The time the fall is owed.
    pace: Pace,
}

/// What the renderer draws on the garment and the simulation does not know.
#[derive(Default)]
struct FinishUpload {
    /// Where the seams and the edges of the garment are.
    trim: ClothTrimBuffer,
    /// [`DrapeScene::trim_revision`] of `trim`; `None` when it is of another garment.
    trimmed: Option<u64>,
    /// The zips (M8-T12) and the waistbands (M8-T17).
    zips: ZipUpload,
    bands: BandUpload,
    /// The buttoned centres (M8).
    buttons: ButtonUpload,
    /// The shirt collars (M10).
    collars: CollarUpload,
}

impl FinishUpload {
    /// Writes what changed, also on a garment that stays as it is. Whether the renderer must
    /// be given the garment again, and whether it must draw.
    fn write(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        drape: &DrapeScene,
    ) -> (bool, bool) {
        let (mut again, mut redraw) = (false, false);
        if self.trimmed != Some(drape.trim_revision()) {
            again |= self
                .trim
                .write(device, queue, drape.trim(), drape.around(), drape.closing());
            self.trimmed = Some(drape.trim_revision());
            redraw = true;
        }
        again |= self.zips.write(device, queue, drape);
        if self.bands.revision != drape.band_revision() {
            again |= self.bands.write(device, queue, drape);
            redraw = true;
        }
        if self.collars.revision != drape.collar_revision() {
            again |= self.collars.write(device, queue, drape);
            redraw = true;
        }
        if self.buttons.revision != drape.button_revision() {
            again |= self.buttons.write(device, queue, drape);
            redraw = true;
        }
        (again, redraw)
    }

    /// The garment of `cloth` with these, for the renderer; `None` without one.
    fn with(&self, cloth: &ClothState) -> Option<ClothBuffers> {
        let draw = cloth.draw()?;
        let (trim, closing) = self.trim.buffers()?;
        let skin = cloth.skin().map(|(field, texture)| ClothSkin {
            field: field.clone(),
            texture: texture.clone(),
        });
        Some(ClothBuffers {
            positions: draw.positions.clone(),
            normals: draw.normals.clone(),
            rest: draw.rest.clone(),
            trim: trim.clone(),
            closing: closing.clone(),
            closing_count: self.trim.closing_count(),
            around: self.trim.around().cloned(),
            skin: skin.clone(),
            indices: draw.indices.clone(),
            index_count: draw.index_count,
            zips: self.zips.buffer.zips(),
            bands: skin.clone().and_then(|skin| self.bands.buffer.bands(skin)),
            buttons: self.buttons.buffer.buttons(),
            collars: skin.and_then(|skin| self.collars.buffer.collars(skin)),
        })
    }
}

/// The zips on the GPU, for the renderer.
#[derive(Default)]
struct ZipUpload {
    buffer: ClothZipBuffer,
    /// [`DrapeScene::zip_revision`] of what is in it.
    revision: u64,
}

/// The waistbands on the GPU, for the renderer.
#[derive(Default)]
struct BandUpload {
    buffer: ClothBandBuffer,
    /// [`DrapeScene::band_revision`] of what is in it.
    revision: u64,
}

/// The shirt collars on the GPU, for the renderer.
#[derive(Default)]
struct CollarUpload {
    buffer: ClothCollarBuffer,
    /// What `buffer` was written from.
    points: Vec<CollarPoint>,
    guides: Vec<CollarGuide>,
    columns: Vec<CollarColumn>,
    heads: Vec<CollarHead>,
    /// [`DrapeScene::collar_revision`] of what is in it.
    revision: u64,
}

impl CollarUpload {
    /// Writes the collars of a garment; whether the renderer must be given it again.
    fn write(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, drape: &DrapeScene) -> bool {
        fn put<A: Copy, B: From<A>>(to: &mut Vec<B>, from: &[A]) {
            to.clear();
            to.extend(from.iter().copied().map(B::from));
        }
        let worn = drape.collars();
        self.revision = drape.collar_revision();
        put(&mut self.points, &worn.points);
        put(&mut self.guides, &worn.guides);
        put(&mut self.columns, &worn.columns);
        put(&mut self.heads, &worn.heads);
        let data = CollarData {
            points: &self.points,
            guides: &self.guides,
            columns: &self.columns,
            falls: worn.falls,
            heads: &self.heads,
        };
        self.buffer.write(device, queue, &data)
    }
}

impl From<worn_collar::CollarPoint> for CollarPoint {
    fn from(p: worn_collar::CollarPoint) -> Self {
        Self {
            at: p.at,
            pad: 0,
            share: p.share,
            pad2: 0,
        }
    }
}

impl From<worn_collar::CollarGuide> for CollarGuide {
    fn from(g: worn_collar::CollarGuide) -> Self {
        Self {
            ring: g.ring,
            base: g.base,
            wide: g.wide,
            deep_mm: g.deep_mm,
            rest: g.rest,
            from_front_mm: g.from_front_mm,
            way: g.way,
            pad: 0,
        }
    }
}

impl From<worn_collar::CollarColumn> for CollarColumn {
    fn from(c: worn_collar::CollarColumn) -> Self {
        Self {
            at: c.at,
            along_mm: c.along_mm,
            tall_mm: c.tall_mm,
            lift: c.lift,
            cap: c.cap,
            head: c.head,
            last: c.last,
            pad: 0,
        }
    }
}

impl From<worn_collar::CollarHead> for CollarHead {
    fn from(h: worn_collar::CollarHead) -> Self {
        Self {
            ring: h.ring,
            guides: h.guides,
            stand_mm: h.stand_mm,
            button_mm: h.button_mm,
            hole_mm: h.hole_mm,
            len_mm: h.len_mm,
            lap_mm: h.lap_mm,
            pad: [0.0; 2],
        }
    }
}

/// The buttoned centres on the GPU, for the renderer.
#[derive(Default)]
struct ButtonUpload {
    buffer: ClothButtonBuffer,
    /// [`DrapeScene::button_revision`] of what is in it.
    revision: u64,
}

impl ButtonUpload {
    /// Writes the buttons of the garment; whether the renderer must be given it again.
    fn write(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, drape: &DrapeScene) -> bool {
        let worn = drape.buttons();
        let buttons = worn.buttons.iter().copied().map(ClothButton::from);
        let vertices = worn.vertices.iter().copied().map(RibbonVertex::from);
        self.revision = drape.button_revision();
        self.buffer
            .write(device, queue, buttons, vertices, &worn.indices)
    }
}

impl From<crate::scene::worn_buttons::WornButton> for ClothButton {
    fn from(b: crate::scene::worn_buttons::WornButton) -> Self {
        Self {
            at: b.at,
            share: b.share,
            size_mm: b.size_mm,
            pad: [0.0; 3],
        }
    }
}

impl From<crate::scene::worn_buttons::RibbonVertex> for RibbonVertex {
    fn from(v: crate::scene::worn_buttons::RibbonVertex) -> Self {
        Self {
            at: v.at,
            piece: v.piece,
            share: v.share,
            lift_mm: v.lift_mm,
            rest: v.rest,
            on: v.on,
            half_mm: v.half_mm,
            pad: [0.0; 3],
        }
    }
}

impl BandUpload {
    /// Writes the bands of the garment; whether the renderer must be given it again.
    fn write(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, drape: &DrapeScene) -> bool {
        let bands = drape.bands();
        let columns = bands.columns.iter().copied().map(BandColumn::from);
        let heads = bands.heads.iter().copied().map(BandHead::from);
        self.revision = drape.band_revision();
        self.buffer.write(device, queue, columns, heads)
    }
}

impl From<crate::scene::worn_band::BandColumn> for BandColumn {
    fn from(c: crate::scene::worn_band::BandColumn) -> Self {
        Self {
            at: c.at,
            share: c.share,
            along: c.along,
            lift: c.lift,
            cap: c.cap,
            joint: c.joint,
            ring: c.ring,
        }
    }
}

impl From<crate::scene::worn_band::BandHead> for BandHead {
    fn from(h: crate::scene::worn_band::BandHead) -> Self {
        Self {
            columns: h.columns,
            first: h.first,
            ring: h.ring,
            height_mm: h.height_mm,
            up: h.up,
            button: h.button,
            open: h.open,
        }
    }
}

impl From<crate::scene::worn_zip::ZipPart> for ZipPart {
    fn from(part: crate::scene::worn_zip::ZipPart) -> Self {
        Self {
            at: part.at,
            to: part.to,
            share: part.share,
            kind: part.kind,
            pad: [0; 3],
        }
    }
}

impl ZipUpload {
    /// Writes the zips of the garment if they are others; whether they were. Also on a
    /// garment that stays as it is: a zip moves without a new fall.
    fn write(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, drape: &DrapeScene) -> bool {
        if self.revision == drape.zip_revision() {
            return false;
        }
        let zips = drape.zips();
        let parts = zips.parts.iter().copied().map(ZipPart::from);
        self.buffer.write(device, queue, &zips.vertices, parts);
        self.revision = drape.zip_revision();
        true
    }
}

/// The steps the time asks for while the garment falls (D94a, M4-1 M1; see the module docs).
#[derive(Debug, Default)]
struct Pace {
    /// The last finite `now_ms`; `None` before one.
    last_ms: Option<f64>,
    /// Simulated time owed, ms: less than a step after a frame that stepped.
    owed_ms: f64,
    /// Frames in a row, stepping, whose interval was under [`STALL_MS`].
    stalled: u32,
    /// The steps of the frame before, and whether it could step.
    last_steps: u32,
    last_could: bool,
    /// The display's interval: the shortest between two frames that could not step (no
    /// garment, preparing, at rest) since the last fall ended, never one measured while the
    /// garment falls. `None` before one.
    period_ms: Option<f64>,
    /// Frames in a row whose interval, after a frame of more than one step, was slow.
    slow: u32,
    /// The fall goes at one step a frame until it stops (M4-1 M1, M4-2 M1).
    throttled: bool,
}

impl Pace {
    /// The most steps of a frame at `speed`: [`STEPS_CAP`], or the speed rounded up when it
    /// asks for more (tests and measurements only), at most [`MAX_STEPS_PER_FRAME`]; one when
    /// the frames were too slow (M4-1 M1).
    fn cap(&self, speed: f64) -> u32 {
        if self.throttled {
            return 1;
        }
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // 1 to 4
        let asked = speed.ceil().max(1.0) as u32;
        asked.clamp(STEPS_CAP, MAX_STEPS_PER_FRAME)
    }

    /// Whether an interval is slow for the display it is measured on: over [`SLOW_FACTOR`]
    /// times its interval, or the frame budget if that is longer. Never before the display's
    /// interval is known (in the product the preparation always tells it).
    fn is_slow(&self, elapsed: f64) -> bool {
        self.period_ms
            .is_some_and(|p| elapsed > SLOW_FACTOR * p.max(FRAME_BUDGET_MS))
    }

    /// Learns from the interval of this frame, which shows the work of the frame before.
    /// Between two frames that cannot step it is the display's, kept at its shortest: a slow
    /// or cold frame of the preparation teaches nothing. After a frame of more than one step
    /// it may be slow: [`SLOW_FRAMES`] in a row and the fall goes at one step a frame until it
    /// stops, whatever the frames after do (M4-2 M1). `None`: a pause, a stall or no clock,
    /// nothing learnt.
    fn learn(&mut self, elapsed: Option<f64>, can_step: bool) {
        let Some(elapsed) = elapsed.filter(|&e| (STALL_MS..=PAUSE_MS).contains(&e)) else {
            self.slow = 0;
            return;
        };
        if !can_step && !self.last_could {
            self.period_ms = Some(self.period_ms.map_or(elapsed, |p| p.min(elapsed)));
        }
        if self.last_steps > 1 {
            self.slow = if self.is_slow(elapsed) {
                self.slow + 1
            } else {
                0
            };
            if self.slow >= SLOW_FRAMES {
                self.throttled = true;
                self.slow = 0;
            }
        }
    }

    /// Called once per frame with its `now_ms`: the steps of this frame at `speed`, 0 unless
    /// `can_step` (and then the time owed is forgotten, and so is a throttle).
    fn steps(&mut self, now_ms: f64, speed: f32, can_step: bool) -> u32 {
        let elapsed = match self.last_ms {
            Some(last) if now_ms.is_finite() && now_ms >= last => Some(now_ms - last),
            _ => None,
        };
        if now_ms.is_finite() {
            self.last_ms = Some(now_ms);
        }
        if self.last_could && !can_step {
            // A fall ended (at rest, written again, hidden): the display is learnt afresh
            // from the frames that cannot step before the next (a window on another screen).
            self.period_ms = None;
        }
        self.learn(elapsed, can_step);
        let steps = self.owed(elapsed, f64::from(speed), can_step);
        self.last_steps = steps;
        self.last_could = can_step;
        steps
    }

    /// The steps of this frame from the time owed.
    fn owed(&mut self, elapsed: Option<f64>, speed: f64, can_step: bool) -> u32 {
        if !can_step {
            self.owed_ms = 0.0;
            self.stalled = 0;
            self.slow = 0;
            self.throttled = false;
            return 0;
        }
        if elapsed.is_some_and(|e| e < STALL_MS) {
            self.stalled = self.stalled.saturating_add(1);
        } else {
            self.stalled = 0;
        }
        let cap = self.cap(speed);
        let stopped = self.stalled >= STALL_FRAMES;
        let Some(elapsed) = elapsed.filter(|&e| e <= PAUSE_MS && !stopped) else {
            // No time to go by, or a pause: one frame's worth, deterministic.
            self.owed_ms = 0.0;
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // 1 to 4
            return (speed.round().max(1.0) as u32).min(cap);
        };
        let step_ms = f64::from(STEP_SECONDS) * 1000.0;
        // The display's jitter: an interval near whole steps is exactly them.
        let whole = (elapsed * speed / step_ms).round();
        let gained = if whole >= 1.0 && (elapsed - whole * step_ms / speed).abs() <= SNAP_MS {
            whole * step_ms
        } else {
            elapsed * speed
        };
        // The time past the cap is lost, never caught up.
        self.owed_ms = (self.owed_ms + gained).min(f64::from(cap) * step_ms);
        // A hair under a whole step from rounding counts as the step.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // 0 to 4
        let steps = ((self.owed_ms / step_ms + 1e-6).floor() as u32).min(cap);
        self.owed_ms = (self.owed_ms - f64::from(steps) * step_ms).max(0.0);
        steps
    }
}

/// What is known of the flounce of the garment on the GPU. Kept here and not asked of the scene, which
/// has the rings of the garment it is building.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
enum Judged {
    /// It has not come to rest yet.
    #[default]
    No,
    /// At rest and not said to be still: where it is must be read back.
    Wanted,
    /// The garment of this revision is on its way back.
    Looking(u64),
    /// It crossed something, or the garment never came to rest with it, blew up or slid off the body:
    /// to be taken off.
    Tangled,
    /// It crossed nothing, or there is none. What the hand does to it later is the hand's.
    Clear,
}

/// What a thread of the garment on the GPU does pushed shorter (`mou_sim::cpu::Settings::buckle`).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
enum Pushed {
    /// It pushes back with the load that buckles the cloth: the cloth folds.
    #[default]
    Folds,
    /// The soft thread of D79 alone: a garment with a flounce, which the deeper folds of the
    /// garment beside it would otherwise leave through the cloth.
    GivesWay,
}

/// The fall of the garment of one revision (see the module docs).
#[derive(Debug, Default)]
struct Motion {
    /// The revision on the GPU; `None` before the first.
    revision: Option<u64>,
    /// Steps since the pose.
    frame: u32,
    /// Written in this frame: no step until the next.
    fresh: bool,
    /// At rest: nothing is computed until the revision moves.
    still: bool,
    /// The step at which it was found at rest.
    rest_at: Option<u32>,
    /// The readings towards D81.
    watch: Watch,
    /// The step whose reading is on its way.
    reading: Option<u32>,
    /// A reading was recorded in this frame's encoder.
    recorded: bool,
    /// The fastest vertex in the last reading, mm/s.
    top_mm_s: f32,
    /// The step at which it was stopped at the limit of the fall, not at rest (D94c).
    given_up_at: Option<u32>,
    /// What is known of the flounce at rest ([`App::judge_flounce`]).
    judged: Judged,
    /// What a thread of this garment does pushed shorter.
    pushed: Pushed,
    /// The step at which the hand last took the garment, since its pose.
    pulled_at: Option<u32>,
    /// The wakes of the drape scene this garment has seen (M4-T23).
    woken: u64,
    /// The step of the last wake; 0: none since the pose.
    woke_at: u32,
}

impl Motion {
    /// The garment of `revision` starts from its pose, the wakes asked for so far seen. A
    /// reading on its way is of the garment before: it is dropped when it comes back. With a `flounce`
    /// there is something to judge.
    fn start(&mut self, revision: u64, wakes: u64, flounce: bool) {
        *self = Self {
            revision: Some(revision),
            fresh: true,
            recorded: self.recorded,
            woken: wakes,
            judged: if flounce { Judged::No } else { Judged::Clear },
            pushed: if flounce {
                Pushed::GivesWay
            } else {
                Pushed::Folds
            },
            ..Self::default()
        };
    }

    /// The garment falls again from where it is (pulled, a zip moved): the steps since
    /// the pose go on (the growth is not run again), the rule of the rest and the limit of
    /// the fall start again from here, and this frame does not step. A reading on its way is
    /// of the garment before the wake: it is dropped when it comes back. Nothing before the
    /// first garment.
    fn wake(&mut self, wakes: u64) {
        self.woken = wakes;
        if self.revision.is_none() {
            return;
        }
        self.still = false;
        if self.looked_at() {
            self.judged = Judged::No;
        }
        self.rest_at = None;
        self.given_up_at = None;
        self.watch.reset();
        self.reading = None;
        self.top_mm_s = 0.0;
        self.woke_at = self.frame;
        self.fresh = true;
    }

    /// The step after which the fall is given up (D94c): [`fall_limit`] from the pose, or
    /// `max_fall_s` from the last wake. A wake does not run the growth again, so it is not
    /// counted again after one; a wake before the growth is over still waits for its end.
    fn limit(&self, max_fall_s: f32) -> u32 {
        fall_limit(max_fall_s).max(self.woke_at.saturating_add(fall_steps(max_fall_s)))
    }

    fn falling(&self) -> bool {
        self.revision.is_some() && !self.still
    }

    /// At rest or given up, and its flounce being looked at or taken off.
    fn looked_at(&self) -> bool {
        matches!(
            self.judged,
            Judged::Wanted | Judged::Looking(_) | Judged::Tangled
        )
    }

    /// At rest at step `frame`.
    fn stop(&mut self, frame: u32) {
        self.still = true;
        self.rest_at = Some(frame);
    }
}

/// The pieces the garment shows apart: those the pieces draw shows apart (pieces mode only),
/// in their colours, the selected one as on the body and the one under the pointer lighter
/// (M4-b M4).
fn cloth_marks(engine: &Engine) -> ClothMarks {
    let (selected, hovered) = engine.scene().pieces.marked();
    let mark = |id: Option<PieceId>, weight| {
        id.map(|id| ClothMark {
            piece: id.0,
            color: id.color_linear(),
            weight,
        })
    };
    ClothMarks {
        selected: mark(selected, theme::CLOTH_TINT_SELECTED),
        hovered: mark(
            hovered.filter(|&h| Some(h) != selected),
            theme::CLOTH_TINT_HOVER,
        ),
    }
}

/// The step after which a fall is given up: `max_fall_s` after the growth (D94c).
fn fall_limit(max_fall_s: f32) -> u32 {
    fall_steps(DRAPE_GROW_S + max_fall_s)
}

/// The steps of `seconds` of fall, at least one.
fn fall_steps(seconds: f32) -> u32 {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // seconds × 60, small
    let steps = (seconds / STEP_SECONDS).ceil() as u32;
    steps.max(1)
}

/// What the solver runs the garment with, for the fabric of the document (D72): the one
/// place where the preset of `Document.fabric` reaches the uniforms of the solver. The
/// numbers are those of the preset (`mou_sim::fabric`, M4-T21: not measured); Tela is
/// [`Fabric::TELA`] to the bit.
///
/// Another fabric changes these uniforms alone, nothing packed depends on it; the garment is
/// posed again all the same (`Engine::refresh_fabric`, D201).
const fn solver_fabric(preset: FabricPreset) -> Fabric {
    preset.fabric()
}

/// The settings of step `frame` of a fall (from 1) in `substeps` substeps: those of the
/// product (D79, D86), the metric growing and the seams closing together over
/// [`DRAPE_GROW_S`], as in the oracle. `buckle`: whether a thread pushed shorter is asked for
/// the load that buckles the cloth; not for a garment with a flounce.
fn drape_settings(frame: u32, substeps: u32, buckle: bool) -> Settings {
    #[allow(clippy::cast_precision_loss)] // steps since the pose, far below 2^24
    let grown = (frame as f32 * STEP_SECONDS / DRAPE_GROW_S).min(1.0);
    Settings {
        substeps,
        growth: grown,
        ramp: grown,
        compression: COMPRESSION_SOFT,
        buckle,
        ..Settings::default()
    }
}

/// The piece buffers on the GPU.
#[derive(Default)]
struct PieceUpload {
    /// Revision of the piece draw in `buffers`; `None` before the first upload.
    revision: Option<u32>,
    buffers: Option<PieceBuffers>,
    vertex_capacity: u32,
    index_capacity: u32,
    /// The index count the renderer was last given; 0 when it has no pieces.
    index_count: u32,
}
