//! The engine does not allocate at steady state (CONTRIBUTING.md: no allocation in the frame loop).
//! A frame that cuts the body again allocates what the cut allocates inside `spade` (and, with
//! debug assertions, in the invariant check of the cut topology), nothing more: the piece
//! frames compare it with the same cuts made on the library.
//!
//! Every measurement drag below goes through the whole body chain of D27 (fit, morph, normals,
//! BVH refit, tailoring form with its normals and BVH refit, reference polylines, measured
//! values), since each frame changes a measurement.
//!
//! The engine is a new one, with the mirror on (M3-T15): the hover and the line tool look at
//! both halves near the centre, and the cut has the middle line in it.
//!
//! A test binary of its own, without the libtest harness (`harness = false`): dhat's global
//! allocator counts every block allocated by the process, so nothing else may run
//! concurrently. The harness's thread allocates when it prints that a test has been running
//! for over 60 seconds: on a loaded machine that landed in a measured window.

#[path = "../../../tests/alloc/alone.rs"]
mod alone;
#[path = "common/lines.rs"]
mod lines;

use std::sync::atomic::{AtomicU64, Ordering};

use glam::{Vec2, Vec3A};
use mou_core::{
    Anchor, Closure, ClosureFrom, ClosureKind, Command, CurveId, EdgeEnd, EdgeKey, Edit, EditLabel,
    Engine, GestureId, LandmarkKey, Measurement, Mode, PassTimingView, PatternEdgeKind,
    PatternTarget, PerfView, PieceId, PieceStatus, PointerDevice, PointerPhase, PointerRole,
    ViewPreset,
};
use mou_mesh::cut::{CutCurve, CutMesh, CutWorkspace, Overlay};

/// Blocks allocated per `submit_json` + `process` + `write_update_json` of a merged edit.
///
/// serde buffers the fields of internally tagged enums (`Command`, then `Edit`) before it
/// knows the variant, so parsing allocates. Measured: 3 blocks per command (`serde_json`
/// 1.0.154, `serde` 1.0.229). The typed path allocates nothing.
const SUBMIT_JSON_BLOCKS_PER_COMMAND: u64 = 3;

const FRAMES: u32 = 1000;

fn blocks() -> u64 {
    dhat::HeapStats::get().total_blocks
}

/// Waist value for step `i`: in range and never the initial 720 mm, so the gesture entry
/// never vanishes.
fn waist(i: u32) -> f64 {
    730.0 + f64::from(i % 50)
}

fn drag(i: u32) -> Command {
    Command::Edit {
        edit: Edit::SetMeasurement {
            key: Measurement::Waist,
            value_mm: waist(i),
        },
        gesture: Some(GestureId(1)),
    }
}

/// Pointer events of one frame of a drag: at most one move and one hover (D23).
fn pointer(engine: &mut Engine, phase: PointerPhase, i: u32) {
    let x_px = u16::try_from(i % 1000).map_or(0.0, f32::from);
    engine.submit(Command::Pointer {
        phase,
        x_px,
        y_px: x_px / 2.0,
        role: PointerRole::Tool,
        device: PointerDevice::Pen,
        gesture: GestureId(2 + i),
    });
    engine.submit(Command::Hover {
        x_px,
        y_px: 0.0,
        device: PointerDevice::Pen,
    });
}

/// Camera input of one frame: a drag (orbit, pan or the body-mode tool) or a camera command,
/// and now and then a new canvas size.
fn camera(engine: &mut Engine, i: u32) {
    let step = u16::try_from(i % 100).map_or(0.0, f32::from);
    let role = match (i / 8) % 3 {
        0 => PointerRole::Orbit,
        1 => PointerRole::Pan,
        _ => PointerRole::Tool,
    };
    let (phase, cmd) = match i % 8 {
        0 => (Some(PointerPhase::Down), None),
        1..=4 => (Some(PointerPhase::Move), None),
        5 => (Some(PointerPhase::Up), None),
        6 => (
            None,
            Some(Command::CameraZoom {
                factor: if i % 16 == 6 { 1.25 } else { 0.8 },
                x_px: 300.0 + step,
                y_px: 200.0,
            }),
        ),
        _ => (
            None,
            Some(match i % 32 {
                7 => Command::CameraView {
                    view: ViewPreset::Left,
                },
                15 => Command::CameraView {
                    view: ViewPreset::Front,
                },
                23 => Command::CameraOrbit {
                    dx_px: 12.0,
                    dy_px: -3.0,
                },
                _ => Command::CameraPan {
                    dx_px: -4.0,
                    dy_px: 6.0,
                },
            }),
        ),
    };
    if let Some(phase) = phase {
        engine.submit(Command::Pointer {
            phase,
            x_px: 100.0 + 7.0 * step,
            y_px: 50.0 + 3.0 * step,
            role,
            device: PointerDevice::Mouse,
            gesture: GestureId(100_000 + i / 8),
        });
    }
    if let Some(cmd) = cmd {
        engine.submit(cmd);
    }
    if i.is_multiple_of(100) {
        let width = if i.is_multiple_of(200) { 800.0 } else { 1000.0 };
        engine.set_viewport(width, 600.0, 2.0);
    }
}

/// A slider drag on the stature: every frame a new body, measured and reframed (the user has
/// not moved the camera yet), with the anchor overlay on.
fn body_frames(engine: &mut Engine) {
    engine.submit(Command::SetAnchors { enabled: true });
    frame(engine);
    let mut revision = engine.scene().body.revision();
    let before = blocks();
    for i in 0..FRAMES {
        engine.submit(Command::Edit {
            edit: Edit::SetMeasurement {
                key: Measurement::Height,
                value_mm: 1500.0 + f64::from(i % 250),
            },
            gesture: Some(GestureId(500_000)),
        });
        assert!(frame(engine));
        let now = engine.scene().body.revision();
        assert_ne!(now, revision, "frame {i}: a new body");
        revision = now;
        assert!(engine.take_view_changed(), "frame {i}: reframed");
    }
    let body_blocks = blocks() - before;
    assert_eq!(body_blocks, 0, "body frames allocated {body_blocks} blocks");
    engine.submit(Command::EndGesture {
        gesture: GestureId(500_000),
    });
    engine.submit(Command::SetAnchors { enabled: false });
    frame(engine);
    while frame(engine) {}
    form_frames(engine);
    ease_frames(engine);
}

/// The switch "Manichino" and a drag of the tailoring form (`setForm`, M2-F04): every frame a
/// new working surface (the form again, its normals and BVH, the references), on and off.
fn form_frames(engine: &mut Engine) {
    let mut revision = engine.scene().body.revision();
    let before = blocks();
    for i in 0..FRAMES {
        // Off every tenth frame, otherwise between 0.5 and 1.
        let amount = if i % 10 == 9 {
            0.0
        } else {
            0.5 + f32::from(u16::try_from(i % 50).expect("small")) / 100.0
        };
        engine.submit(Command::Edit {
            edit: Edit::SetForm { amount },
            gesture: Some(GestureId(600_000)),
        });
        assert!(frame(engine));
        let now = engine.scene().body.revision();
        assert_ne!(now, revision, "frame {i}: a new working surface");
        assert_eq!(engine.scene().body.on_form(), amount > 0.0);
        revision = now;
    }
    let form_blocks = blocks() - before;
    assert_eq!(form_blocks, 0, "form frames allocated {form_blocks} blocks");
    engine.submit(Command::Edit {
        edit: Edit::SetForm { amount: 1.0 },
        gesture: Some(GestureId(600_000)),
    });
    engine.submit(Command::EndGesture {
        gesture: GestureId(600_000),
    });
    frame(engine);
}

/// A drag of the ease slider (`setEase`, M3-T31a): every frame the ease node again (the ease
/// of the form, its normals and BVH, the references), none every tenth frame; the form is
/// not redone, and nothing allocates. The first ease of the body builds its field and the
/// tree of its workspace, once (M3-T31): a warm-up frame. Then a drag of a measurement with
/// ease, its field held (M3-d R2), a still frame and the end of the gesture that rebuild it.
fn ease_frames(engine: &mut Engine) {
    engine.submit(Command::Edit {
        edit: Edit::SetEase { mm: 0.25 },
        gesture: Some(GestureId(640_000)),
    });
    engine.submit(Command::EndGesture {
        gesture: GestureId(640_000),
    });
    frame(engine);
    let mut revision = engine.scene().body.revision();
    let before = blocks();
    for i in 0..FRAMES {
        let mm = if i % 10 == 9 {
            0.0
        } else {
            // Within the 20 mm of the slider (M3-T30).
            f32::from(u16::try_from(i % 190).expect("small")) / 10.0 + 0.5
        };
        engine.submit(Command::Edit {
            edit: Edit::SetEase { mm },
            gesture: Some(GestureId(650_000)),
        });
        assert!(frame(engine));
        let now = engine.scene().body.revision();
        assert_ne!(now, revision, "frame {i}: a new working surface");
        assert_eq!(engine.scene().body.on_ease(), mm > 0.0);
        revision = now;
    }
    let ease_blocks = blocks() - before;
    assert_eq!(ease_blocks, 0, "ease frames allocated {ease_blocks} blocks");
    engine.submit(Command::Edit {
        edit: Edit::SetEase { mm: 10.0 },
        gesture: Some(GestureId(650_000)),
    });
    engine.submit(Command::EndGesture {
        gesture: GestureId(650_000),
    });
    frame(engine);

    // The hips dragged with ease; the first frame, which opens the step of the gesture in the
    // history (whose list may grow), is not counted.
    let hips = |i: u32| Command::Edit {
        edit: Edit::SetMeasurement {
            key: Measurement::Hips,
            value_mm: 960.0 + f64::from(i % 40),
        },
        gesture: Some(GestureId(660_000)),
    };
    let steps = engine.history().undo_len();
    engine.submit(hips(FRAMES + 1));
    assert!(frame(engine));
    assert_eq!(engine.history().undo_len(), steps + 1);
    let before = blocks();
    for i in 0..FRAMES {
        engine.submit(hips(i));
        assert!(frame(engine));
        assert!(engine.scene().body.ease_field_behind(), "frame {i}: held");
        if i % 100 == 49 {
            // A still frame: the field again.
            assert!(frame(engine));
            assert!(!engine.scene().body.ease_field_behind(), "frame {i}");
        }
    }
    engine.submit(Command::EndGesture {
        gesture: GestureId(660_000),
    });
    assert!(frame(engine));
    assert!(!engine.scene().body.ease_field_behind());
    let held_blocks = blocks() - before;
    assert_eq!(
        held_blocks, 0,
        "eased body frames allocated {held_blocks} blocks"
    );
    // Back to the document before the ease: the hips, the ease of 10 mm and the first.
    for _ in 0..3 {
        engine.submit(Command::Undo {});
        frame(engine);
    }
    assert_eq!(engine.document().fit.ease_mm, 0.0);
    while frame(engine) {}
}

/// The camera: commands, orbit and pan drags, viewport changes. View state only, never in an
/// update; the frame loop sees `take_view_changed`.
fn camera_frames(engine: &mut Engine) {
    let mut redraws = 0;
    let before = blocks();
    for i in 0..FRAMES {
        camera(engine, i);
        // Pointer `down` and `up` send the interaction section (`gestureActive`).
        frame(engine);
        redraws += u32::from(engine.take_view_changed());
    }
    let camera_blocks = blocks() - before;
    // Every frame moves the camera, but the pointer `down`s without a new canvas size.
    assert_eq!(redraws, FRAMES - FRAMES / 8 + FRAMES.div_ceil(200));
    assert_eq!(
        camera_blocks, 0,
        "camera frames allocated {camera_blocks} blocks"
    );
}

/// The clock of the cap (D27, D39), driven by the test: every reading returns the current
/// time and then moves it on by the tick. With a real clock the work done under the cap in a
/// frame depends on how fast the machine is at that moment: on a loaded machine the stale
/// curves of a new body spread over more frames, the body is not cut in the frame the test
/// expects (D31), and the counts move with it. With this clock the number of readings, hence
/// the frames the work lands in, is a property of the code alone.
static CLOCK_MS: AtomicU64 = AtomicU64::new(0);
/// Milliseconds each reading of [`test_clock`] adds, as `f64` bits.
static TICK_MS: AtomicU64 = AtomicU64::new(0);

fn test_clock() -> f64 {
    let now = f64::from_bits(CLOCK_MS.load(Ordering::Relaxed));
    let tick = f64::from_bits(TICK_MS.load(Ordering::Relaxed));
    CLOCK_MS.store((now + tick).to_bits(), Ordering::Relaxed);
    now
}

/// Every reading of [`test_clock`] from now on takes `ms`; 0 stops time, and the cap is
/// never reached.
fn set_tick(ms: f64) {
    TICK_MS.store(ms.to_bits(), Ordering::Relaxed);
}

/// Ten curves in the lines mode (references, curves and nodes drawn), with the cap of D27 on
/// the clock of the test, a millisecond per reading: a node dragged across the bust, then a
/// stature slider with every curve stale and recomputed within the cap, over several frames.
fn curve_frames(engine: &mut Engine) {
    set_tick(1.0);
    engine.set_clock(Some(test_clock));
    engine.submit(Command::SetMode { mode: Mode::Lines });
    let curves = lines::ten_curves(engine);
    let node = curves[0].1[1];
    let across = lines::across_bust(engine, true, 40);
    let drag_to = |engine: &mut Engine, i: usize| {
        // There and back, so every frame moves the node.
        let k = i % (2 * across.len() - 2);
        let k = if k < across.len() {
            k
        } else {
            2 * across.len() - 2 - k
        };
        lines::move_node(engine, node, across[k], 600_000);
    };
    // Warm-up: the buffers grow to the longest curve of the drag.
    for i in 0..400 {
        drag_to(engine, i);
        frame(engine);
    }
    let before = blocks();
    for i in 0..FRAMES as usize {
        drag_to(engine, i);
        assert!(frame(engine), "frame {i}: the length changed");
    }
    let drag_blocks = blocks() - before;
    assert_eq!(drag_blocks, 0, "node drag allocated {drag_blocks} blocks");
    engine.submit(Command::EndGesture {
        gesture: GestureId(600_000),
    });
    while frame(engine) {}

    let stature = |engine: &mut Engine, i: u32| {
        engine.submit(Command::Edit {
            edit: Edit::SetMeasurement {
                key: Measurement::Height,
                value_mm: 1500.0 + f64::from(i % 250),
            },
            gesture: Some(GestureId(600_001)),
        });
        frame(engine);
    };
    for i in 0..500 {
        stature(engine, i);
    }
    // The cap is reached: the frames measured below leave curves for the next ones.
    assert!(engine.curves_pending() > 0, "the cap held some curves back");
    let before = blocks();
    for i in 0..FRAMES {
        stature(engine, i);
    }
    while engine.curves_pending() > 0 {
        frame(engine);
    }
    let body_blocks = blocks() - before;
    assert_eq!(
        body_blocks, 0,
        "stature with curves allocated {body_blocks} blocks"
    );
    // From here on every frame of a new body cuts it (`cut_frames`): time stops, so the cap,
    // still read, lets every stale curve through in the same frame on any machine.
    set_tick(0.0);
}

/// `p` on the canvas, CSS px.
fn px_of(engine: &Engine, p: Vec3A) -> Vec2 {
    let camera = engine.camera();
    let viewport = engine.viewport();
    let view_proj = camera.proj(viewport.aspect()) * camera.view();
    mou_math::project_to_px(view_proj, p.into(), viewport.size_css())
        .expect("in front of the camera")
        .0
}

fn landmark_px(engine: &Engine, key: LandmarkKey) -> Vec2 {
    px_of(engine, engine.scene().body.landmark(key))
}

/// Position `i` of a walk that goes back and forth from `from` to `to` in `steps` steps.
fn back_and_forth(from: Vec2, to: Vec2, steps: u32, i: u32) -> Vec2 {
    let k = i % (2 * steps);
    let k = if k <= steps { k } else { 2 * steps - k };
    from.lerp(
        to,
        f32::from(u16::try_from(k).unwrap_or(0)) / f32::from(u16::try_from(steps).unwrap_or(1)),
    )
}

fn tool_pointer(engine: &mut Engine, phase: PointerPhase, at: Vec2, gesture: u32) {
    engine.submit(Command::Pointer {
        phase,
        x_px: at.x,
        y_px: at.y,
        role: PointerRole::Tool,
        device: PointerDevice::Pen,
        gesture: GestureId(gesture),
    });
}

/// The line tool with the ten curves of `curve_frames`, front view: a mouse hovering across
/// curves, nodes, landmarks and reference lines; a line being drawn; a node being moved.
fn tool_frames(engine: &mut Engine) {
    // Twice: the first keeps the zoom of the camera frames, the second shows the whole body.
    for _ in 0..2 {
        engine.submit(Command::CameraView {
            view: ViewPreset::Front,
        });
    }
    engine.submit(Command::SetMode { mode: Mode::Lines });
    while frame(engine) {}
    assert!(engine.document().lines.curve_count() >= 10);
    hover_frames(engine);

    // Drawing a line: from the upper chest, between the centre front and the right princess
    // line, the end follows the pen back and forth.
    let neck = landmark_px(engine, LandmarkKey::NeckFront);
    let start = neck.lerp(landmark_px(engine, LandmarkKey::BustApexR), 0.5);
    let curves = engine.document().lines.curve_count();
    let ends = (
        start + Vec2::new(-5.0, 20.0),
        start + Vec2::new(-25.0, 70.0),
    );
    let draw_blocks = tool_drag(engine, start, ends, 700_000);
    assert_eq!(engine.document().lines.curve_count(), curves + 1, "drawn");
    assert_eq!(draw_blocks, 0, "drawing allocated {draw_blocks} blocks");

    // Moving the middle node of the first princess line across the bust.
    let node = engine.document().lines.curve_at(0).nodes[1];
    let at = engine.document().lines.node(node).expect("the node");
    let body = &engine.scene().body;
    let surface = body.surface();
    let grab = px_of(
        engine,
        body.surface_point(at)
            .expect("on the body")
            .position(surface.topo, surface.pos),
    );
    let ends = (grab + Vec2::new(-20.0, 5.0), grab + Vec2::new(15.0, 10.0));
    // A drag moves the node a tap selected.
    tool_pointer(engine, PointerPhase::Down, grab, 700_002);
    tool_pointer(engine, PointerPhase::Up, grab, 700_002);
    frame(engine);
    let move_blocks = tool_drag(engine, grab, ends, 700_001);
    assert_ne!(engine.document().lines.node(node), Some(at), "moved");
    assert_eq!(move_blocks, 0, "moving allocated {move_blocks} blocks");
}

/// A mouse hovering in a zigzag from the neck to the crotch across the torso, over and over.
fn hover_frames(engine: &mut Engine) {
    let neck = landmark_px(engine, LandmarkKey::NeckFront);
    let crotch = landmark_px(engine, LandmarkKey::Crotch);
    let width = landmark_px(engine, LandmarkKey::ShoulderL).x
        - landmark_px(engine, LandmarkKey::ShoulderR).x;
    let hover = |engine: &mut Engine, i: u32| {
        let side = if i.is_multiple_of(2) { 0.4 } else { -0.4 };
        let across = side * width * f32::from(u16::try_from(i % 7).unwrap_or(0)) / 6.0;
        let at = back_and_forth(neck, crotch, 97, i) + Vec2::new(across, 0.0);
        engine.submit(Command::Hover {
            x_px: at.x,
            y_px: at.y,
            device: PointerDevice::Mouse,
        });
        frame(engine);
    };
    for i in 0..400 {
        hover(engine, i);
    }
    let before = blocks();
    for i in 0..FRAMES {
        hover(engine, i);
    }
    let hover_blocks = blocks() - before;
    assert_eq!(hover_blocks, 0, "hover allocated {hover_blocks} blocks");
    engine.submit(Command::HoverEnd {});
    frame(engine);
}

/// A pen gesture of the tool: down at `start`, then back and forth between `ends`. Returns
/// the blocks allocated by the moves after a warm-up.
fn tool_drag(engine: &mut Engine, start: Vec2, ends: (Vec2, Vec2), gesture: u32) -> u64 {
    tool_pointer(engine, PointerPhase::Down, start, gesture);
    frame(engine);
    let step = |engine: &mut Engine, i: u32| {
        let at = back_and_forth(ends.0, ends.1, 40, i);
        tool_pointer(engine, PointerPhase::Move, at, gesture);
        frame(engine);
    };
    for i in 0..400 {
        step(engine, i);
    }
    let before = blocks();
    for i in 0..FRAMES {
        step(engine, i);
    }
    let moves = blocks() - before;
    tool_pointer(engine, PointerPhase::Up, ends.1, gesture);
    frame(engine);
    moves
}

fn frame(engine: &mut Engine) -> bool {
    engine.process();
    engine.write_update_json().is_some()
}

fn main() {
    alone::run(steady_state_does_not_allocate);
}

fn steady_state_does_not_allocate() {
    let _profiler = dhat::Profiler::builder().testing().build();

    let mut engine = Engine::new();
    // Warm-up: first full update, first entry of the gesture, overlay toggled once, a frame
    // in each mode.
    engine.submit(Command::SetPerfOverlay { enabled: true });
    engine.submit(Command::SetPerfOverlay { enabled: false });
    engine.submit(Command::SetAnchors { enabled: true });
    engine.submit(Command::SetAnchors { enabled: false });
    // A frame in the lines mode sizes the draw list for the reference lines.
    engine.submit(Command::SetMode { mode: Mode::Lines });
    frame(&mut engine);
    engine.submit(Command::SetMode { mode: Mode::Body });
    for i in 0..10 {
        engine.submit(drag(i));
        frame(&mut engine);
    }
    while frame(&mut engine) {}

    // Before anything moves the camera: a body change reframes it.
    body_frames(&mut engine);
    while frame(&mut engine) {}
    engine.take_view_changed();

    // Idle frames.
    let before = blocks();
    for _ in 0..FRAMES {
        assert!(!frame(&mut engine));
    }
    let idle = blocks() - before;
    assert_eq!(idle, 0, "idle frames allocated {idle} blocks");

    // A drag: one merged edit per frame, typed.
    let before = blocks();
    for i in 0..FRAMES {
        engine.submit(drag(i));
        assert!(frame(&mut engine));
    }
    let typed = blocks() - before;
    assert_eq!(typed, 0, "typed drag allocated {typed} blocks");
    // The warm-up waist, the stature drag, and this drag: the stature closed the warm-up step.
    assert_eq!(engine.history().undo_len(), 3);

    // Pointer gestures: down, moves and hovers, up; the interaction section changes at down
    // and up. Mode switches, between gestures, send the interaction section too.
    let before = blocks();
    for i in 0..FRAMES {
        let phase = match i % 4 {
            0 => PointerPhase::Down,
            3 => PointerPhase::Up,
            _ => PointerPhase::Move,
        };
        pointer(&mut engine, phase, i / 4);
        // After an `up`: during a gesture of the line tool the mode does not change.
        if i % 100 == 3 || i % 100 == 51 {
            let mode = if i % 100 == 3 {
                Mode::Lines
            } else {
                Mode::Body
            };
            engine.submit(Command::SetMode { mode });
        }
        frame(&mut engine);
    }
    let pointer_blocks = blocks() - before;
    assert_eq!(
        pointer_blocks, 0,
        "pointer frames allocated {pointer_blocks} blocks"
    );
    assert!(!engine.interaction().gesture_active);

    camera_frames(&mut engine);

    // The performance overlay: fresh timings every frame, as the frame loop sends them.
    let mut perf = PerfView {
        enabled: true,
        frame_cpu_ms: 0.0,
        passes: vec![PassTimingView {
            label: "main".into(),
            gpu_ms: 0.0,
        }],
    };
    engine.submit(Command::SetPerfOverlay { enabled: true });
    engine.set_perf(&perf);
    assert!(frame(&mut engine));
    let before = blocks();
    for i in 0..FRAMES {
        perf.frame_cpu_ms = f32::from(u16::try_from(i).expect("small"));
        perf.passes[0].gpu_ms = perf.frame_cpu_ms / 4.0;
        engine.set_perf(&perf);
        assert!(frame(&mut engine));
    }
    let perf_blocks = blocks() - before;
    assert_eq!(
        perf_blocks, 0,
        "perf updates allocated {perf_blocks} blocks"
    );
    engine.submit(Command::SetPerfOverlay { enabled: false });
    assert!(frame(&mut engine));

    // The same drag through JSON.
    let json: Vec<String> = (0..FRAMES)
        .map(|i| serde_json::to_string(&drag(i)).expect("serialisable"))
        .collect();
    let before = blocks();
    for cmd in &json {
        assert!(engine.submit_json(cmd));
        assert!(frame(&mut engine));
    }
    let parsed = blocks() - before;
    println!(
        "submit_json: {parsed} blocks for {FRAMES} commands ({} per command)",
        parsed / u64::from(FRAMES)
    );
    assert!(
        parsed <= SUBMIT_JSON_BLOCKS_PER_COMMAND * u64::from(FRAMES),
        "submit_json allocated {parsed} blocks for {FRAMES} commands"
    );
    assert_eq!(engine.history().undo_len(), 3);

    lines_frames(&mut engine);
}

/// The lines: curves derived under drags and size changes, then the line tool, then the
/// pieces on them.
fn lines_frames(engine: &mut Engine) {
    curve_frames(engine);
    tool_frames(engine);
    pieces_frames(engine);
}

/// A seed where a horizontal ray at `x`, `y` hits the front (or the back) of the body.
fn seed(engine: &Engine, x: f32, y: f32, front: bool) -> Anchor {
    let z = if front { 1.0 } else { -1.0 };
    let ray = mou_math::Ray::new(Vec3A::new(x, y, 1000.0 * z), Vec3A::new(0.0, 0.0, -z));
    let hit = engine
        .scene()
        .body
        .raycast(&ray, f32::INFINITY)
        .expect("the ray hits the body");
    mou_core::scene::anchor(hit.point)
}

/// Blocks allocated by `frames` frames of `step`.
fn count(engine: &mut Engine, frames: u32, mut step: impl FnMut(&mut Engine, u32)) -> u64 {
    let before = blocks();
    for i in 0..frames {
        step(engine, i);
    }
    blocks() - before
}

/// Blocks allocated by the overlay and the cut of the body along the current curves of
/// `engine`, called directly on `mou-mesh` with buffers already grown to these curves: what
/// `spade` allocates for them, and in builds with debug assertions the invariant check of
/// `Topology::rebuild`.
fn library_cut_blocks(engine: &Engine, lib: &mut LibraryCut) -> u64 {
    let scene = engine.scene();
    let mut curves: Vec<CutCurve<'_>> = scene
        .curves
        .curves()
        .iter()
        .filter(|c| c.error().is_none() && !c.path().path.points.is_empty())
        .map(|c| CutCurve {
            key: c.id().0,
            path: &c.path().path,
        })
        .collect();
    // With the mirror on the middle line cuts too, after the curves (M3-T15).
    if engine.mirror_on() {
        let ids = [
            mou_core::CurveId::CENTRE_FRONT,
            mou_core::CurveId::CENTRE_BACK,
        ];
        curves.extend(
            ids.iter()
                .zip(scene.mirror.centre_paths())
                .map(|(id, path)| CutCurve { key: id.0, path }),
        );
    }
    let topo = scene.body.topology();
    let pos = scene.body.positions();
    let run = |lib: &mut LibraryCut| {
        mou_mesh::cut::overlay(topo, &curves, &mut lib.ws, &mut lib.overlay);
        mou_mesh::cut::cut(topo, pos, &lib.overlay, &mut lib.ws, &mut lib.mesh).expect("a cut");
    };
    // Once to grow the buffers to these curves, then measured.
    run(lib);
    let before = blocks();
    run(lib);
    blocks() - before
}

/// The buffers of [`library_cut_blocks`].
#[derive(Default)]
struct LibraryCut {
    ws: CutWorkspace,
    overlay: Overlay,
    mesh: CutMesh,
}

/// `frames` frames of `step` that each cut the body: the blocks the engine allocates, and
/// those of the same cuts made directly on the library ([`library_cut_blocks`]).
fn cut_frames(
    engine: &mut Engine,
    frames: u32,
    mut step: impl FnMut(&mut Engine, u32),
) -> (u64, u64) {
    let mut lib = LibraryCut::default();
    let (mut ours, mut theirs) = (0, 0);
    for i in 0..frames {
        let cuts = engine.scene().pieces.cuts();
        let before = blocks();
        step(engine, i);
        ours += blocks() - before;
        assert_eq!(engine.scene().pieces.cuts(), cuts + 1, "frame {i}: one cut");
        theirs += library_cut_blocks(engine, &mut lib);
    }
    (ours, theirs)
}

/// Two pieces on the curves of `curve_frames` (between the bust and the underbust, on the
/// front beside the centre and on the back), then: idle frames and the hovering piece tool
/// allocate nothing; the stature slider and a princess line dragged across the bust cut the
/// body at every frame (the curves are exact at once), and those frames allocate only what
/// the same cuts allocate in the library: `spade`, plus the invariant check of the topology
/// in builds with debug assertions (scostamento 8 del piano M2).
fn pieces_frames(engine: &mut Engine) {
    let bust = engine.scene().body.landmark(LandmarkKey::BustApexL).y;
    let underbust = bust - 60.0;
    for (x, front) in [(30.0, true), (0.0, false)] {
        let id = engine.new_piece_id().expect("ids left");
        let seed = seed(engine, x, f32::midpoint(bust, underbust), front);
        engine
            .apply_line_edit(
                Edit::AddPiece {
                    id,
                    seed,
                    name: Box::default(),
                },
                None,
                EditLabel::AddPiece,
            )
            .expect("a piece");
    }
    engine.submit(Command::SetMode { mode: Mode::Pieces });
    while frame(engine) {}
    let scene = &engine.scene().pieces;
    for &id in engine.document().pieces.ids() {
        assert_eq!(scene.status(id).0, PieceStatus::Ok);
    }
    assert_ne!(scene.draw().indices.len(), 0, "pieces drawn");

    let idle = count(engine, FRAMES, |engine, _| assert!(!frame(engine)));
    assert_eq!(idle, 0, "idle frames with pieces allocated {idle} blocks");

    // The hovering piece tool: the region under the pointer lit, the pieces brighter.
    hover_frames(engine);

    // The stature with the pieces.
    let stature = |engine: &mut Engine, i: u32| {
        engine.submit(Command::Edit {
            edit: Edit::SetMeasurement {
                key: Measurement::Height,
                value_mm: 1500.0 + f64::from(i % 250),
            },
            gesture: Some(GestureId(800_000)),
        });
        frame(engine);
    };
    for i in 0..100 {
        stature(engine, i);
    }
    let (ours, theirs) = cut_frames(engine, 100, |engine, i| stature(engine, 100 + i));
    println!("stature with pieces, 100 frames: {ours} blocks, {theirs} in the library cuts");
    assert_eq!(ours, theirs, "stature with pieces: blocks beyond the cuts");
    engine.submit(Command::EndGesture {
        gesture: GestureId(800_000),
    });

    // A princess line dragged across the bust, in the lines mode: the pieces follow.
    engine.submit(Command::SetMode { mode: Mode::Lines });
    while frame(engine) {}
    let node = engine.document().lines.curve_at(0).nodes[1];
    let across = lines::across_bust(engine, true, 40);
    let drag_to = |engine: &mut Engine, i: u32| {
        let k = (i as usize) % (2 * across.len() - 2);
        let k = if k < across.len() {
            k
        } else {
            2 * across.len() - 2 - k
        };
        lines::move_node(engine, node, across[k], 800_001);
        frame(engine);
    };
    for i in 0..100 {
        drag_to(engine, i);
    }
    let (ours, theirs) = cut_frames(engine, 100, |engine, i| drag_to(engine, 100 + i));
    println!("line drag with pieces, 100 frames: {ours} blocks, {theirs} in the library cuts");
    assert_eq!(
        ours, theirs,
        "line drag with pieces: blocks beyond the cuts"
    );
    for &id in engine.document().pieces.ids() {
        assert_eq!(engine.scene().pieces.status(id).0, PieceStatus::Ok);
    }
    pattern_frames(engine, &drag_to);
}

/// A margin dragged on the table (M2-T24): every frame sets the allowance of an edge, merged
/// into the gesture, and sends the table again, without flattening anything.
fn margin_frames(engine: &mut Engine) {
    let view = engine.scene().pattern.view();
    let geometry = engine.pattern_geometry();
    let (piece, edge, at) = view
        .pieces
        .iter()
        .find_map(|p| {
            let e = p.edges.iter().find(|e| e.kind != PatternEdgeKind::Dart)?;
            let i = 2 * e.span.offset as usize;
            let at = [p.at_mm[0] + geometry[i], p.at_mm[1] + geometry[i + 1]];
            Some((p.id, e.curve, at))
        })
        .expect("a stretch on the table");
    let target = PatternTarget::Margin { piece, curve: edge };
    let send = |engine: &mut Engine, phase, i: u32| {
        // Back and forth by up to 20 mm: the allowance changes at most frames.
        #[allow(clippy::cast_precision_loss)]
        let d = (i % 40) as f32 - 20.0;
        engine.submit(Command::PatternPointer {
            phase,
            gesture: GestureId(900),
            at_mm: [at[0] + d, at[1] + d],
            target,
        });
    };
    send(engine, PointerPhase::Down, 0);
    for i in 0..80 {
        send(engine, PointerPhase::Move, i);
        frame(engine);
    }
    let flattens = engine.scene().pattern.flattens();
    let (cuts, seams) = (
        engine.scene().pattern.cut_lines(),
        engine.scene().pattern.seam_tables(),
    );
    let dragged = count(engine, FRAMES, |engine, i| {
        send(engine, PointerPhase::Move, i);
        frame(engine);
    });
    let pattern = &engine.scene().pattern;
    assert_eq!(pattern.flattens(), flattens, "a margin flattens nothing");
    assert_eq!(pattern.seam_tables(), seams, "nor finds the seams again");
    let cut = pattern.cut_lines() - cuts;
    // One cut line, of the piece, at every frame where the margin changes (M2-T25).
    assert!(cut > 0 && cut <= u64::from(FRAMES), "{cut} cut lines");
    send(engine, PointerPhase::Up, 0);
    frame(engine);
    assert!(
        engine.document().edges.allowances().count() <= 1,
        "one edge"
    );
    println!("margin drag on the table, {FRAMES} frames: {dragged} blocks, {cut} cut lines");
    assert!(
        dragged <= cut * UNION_BLOCKS,
        "margin drag on the table allocated {dragged} blocks for {cut} cut lines"
    );

    closure_frames(engine, edge);
    hem_frames(engine, flattens);
}

/// The closure of a line dragged (M8-T08): every frame another length, merged into the
/// gesture. Out and back to none, it leaves neither a setting nor an undo step.
fn closure_frames(engine: &mut Engine, curve: CurveId) {
    let send = |engine: &mut Engine, mm: Option<f64>| {
        engine.submit(Command::Edit {
            edit: Edit::SetClosure {
                curve,
                closure: mm.map(|mm| Closure {
                    from: ClosureFrom::Start,
                    mm: Some(mm),
                    kind: ClosureKind::Zip,
                }),
            },
            gesture: Some(GestureId(902)),
        });
        frame(engine);
    };
    let length = |i: u32| Some(100.0 + 10.0 * f64::from(i % 40));
    let undo = engine.history().undo_len();
    for i in 0..80 {
        send(engine, length(i));
    }
    let dragged = count(engine, FRAMES, |engine, i| send(engine, length(i)));
    assert_eq!(
        engine.document().edges.closures().get(curve).map(|c| c.mm),
        Some(length(FRAMES - 1))
    );
    assert_eq!(dragged, 0, "a closure dragged allocated {dragged} blocks");
    send(engine, None);
    assert!(engine.document().edges.closures().is_empty());
    assert_eq!(engine.history().undo_len(), undo);
}

/// A hem dragged down and up again on the table (M2-T25): the pieces along the line
/// lengthened and cut again, the seams found again, nothing flattened; only the union of the
/// cut lines allocates.
fn hem_frames(engine: &mut Engine, flattens: u64) {
    let hem = engine.scene().pattern.view().pieces.iter().find_map(|p| {
        let e = p.edges.iter().find(|e| e.hem)?;
        let i = 2 * e.span.offset as usize;
        Some((
            p.id,
            e.curve,
            [
                p.at_mm[0] + geometry_at(engine, i),
                p.at_mm[1] + geometry_at(engine, i + 1),
            ],
        ))
    });
    let Some((piece, curve, at)) = hem else {
        return;
    };
    let target = PatternTarget::Edge { piece, curve };
    let send = |engine: &mut Engine, phase, i: u32| {
        #[allow(clippy::cast_precision_loss)]
        let d = (i % 40) as f32 * 5.0;
        engine.submit(Command::PatternPointer {
            phase,
            gesture: GestureId(901),
            at_mm: [at[0], at[1] + d],
            target,
        });
    };
    send(engine, PointerPhase::Down, 0);
    for i in 0..80 {
        send(engine, PointerPhase::Move, i);
        frame(engine);
    }
    let cuts = engine.scene().pattern.cut_lines();
    let dragged = count(engine, FRAMES, |engine, i| {
        send(engine, PointerPhase::Move, i);
        frame(engine);
    });
    let cut = engine.scene().pattern.cut_lines() - cuts;
    assert_eq!(
        engine.scene().pattern.flattens(),
        flattens,
        "a hem flattens nothing"
    );
    send(engine, PointerPhase::Cancel, 0);
    frame(engine);
    println!("hem drag on the table, {FRAMES} frames: {dragged} blocks, {cut} cut lines");
    assert!(cut > 0, "the hem changes");
    assert!(
        dragged <= cut * UNION_BLOCKS,
        "hem drag on the table allocated {dragged} blocks for {cut} cut lines"
    );
    spread_frames(engine, flattens, piece, curve);
}

/// The handle of an opening dragged out and in again on the table (M3-T24): the piece opened
/// again from its lengthened outline at every frame (for a hem, every piece of the line),
/// the edits merged into the gesture by key, the seams found again and the piece cut again,
/// nothing flattened; only the union of the cut lines allocates. On the first free stretch
/// of the table that opens by 1.3 (the hem, if it does).
fn spread_frames(engine: &mut Engine, flattens: u64, piece: PieceId, curve: CurveId) {
    let view = engine.scene().pattern.view();
    let mut candidates = vec![(piece, curve)];
    for p in &view.pieces {
        for e in p.edges.iter().filter(|e| e.kind == PatternEdgeKind::Free) {
            if !candidates.contains(&(p.id, e.curve)) {
                candidates.push((p.id, e.curve));
            }
        }
    }
    let opens = |engine: &mut Engine, (piece, curve): (PieceId, CurveId)| {
        let gesture = GestureId(903);
        engine.submit(Command::Edit {
            edit: Edit::SetEdgeSpread {
                edge: EdgeKey { piece, curve },
                ratio: Some(1.3),
            },
            gesture: Some(gesture),
        });
        frame(engine);
        let open =
            engine.scene().pattern.view().pieces.iter().any(|p| {
                p.id == piece && p.edges.iter().any(|e| e.curve == curve && e.spread > 1.0)
            });
        engine.submit(Command::CancelGesture { gesture });
        frame(engine);
        open
    };
    let Some((piece, curve)) = candidates.into_iter().find(|&c| opens(engine, c)) else {
        panic!("no stretch of the table opens by 1.3");
    };
    let view = engine.scene().pattern.view();
    let shown = view
        .pieces
        .iter()
        .find(|p| p.id == piece)
        .expect("on the table");
    let stretch = shown
        .edges
        .iter()
        .rfind(|e| e.curve == curve && e.kind == PatternEdgeKind::Free)
        .expect("the stretch");
    let hem = stretch.hem;
    let last = (stretch.span.offset + stretch.span.count - 1) as usize;
    let end = [
        shown.at_mm[0] + geometry_at(engine, 2 * last),
        shown.at_mm[1] + geometry_at(engine, 2 * last + 1),
    ];
    let inner = [
        shown.at_mm[0] + geometry_at(engine, 2 * last - 2),
        shown.at_mm[1] + geometry_at(engine, 2 * last - 1),
    ];
    let len = (end[0] - inner[0]).hypot(end[1] - inner[1]);
    let dir = [(end[0] - inner[0]) / len, (end[1] - inner[1]) / len];
    let target = PatternTarget::Spread {
        edge: EdgeKey { piece, curve },
        end: EdgeEnd::Last,
    };
    let send = |engine: &mut Engine, phase, i: u32| {
        // Out by up to 100 mm and back, 5 mm a frame: the ratio changes at every frame.
        #[allow(clippy::cast_precision_loss)]
        let d = 15.0 + 5.0 * (20 - (i % 40).abs_diff(20)) as f32;
        engine.submit(Command::PatternPointer {
            phase,
            gesture: GestureId(902),
            at_mm: [end[0] + d * dir[0], end[1] + d * dir[1]],
            target,
        });
    };
    send(engine, PointerPhase::Down, 0);
    for i in 0..80 {
        send(engine, PointerPhase::Move, i);
        frame(engine);
    }
    let cuts = engine.scene().pattern.cut_lines();
    let openings = engine.scene().pattern.piece_openings(piece);
    let dragged = count(engine, FRAMES, |engine, i| {
        send(engine, PointerPhase::Move, i);
        frame(engine);
    });
    let pattern = &engine.scene().pattern;
    let cut = pattern.cut_lines() - cuts;
    let opened = pattern.piece_openings(piece) - openings;
    assert_eq!(pattern.flattens(), flattens, "an opening flattens nothing");
    // A hem is dragged by the fan of its line (D59), derived again for each piece at every
    // frame.
    assert_eq!(
        engine.document().edges.fan(curve).is_some(),
        hem,
        "the fan written for a hem only"
    );
    send(engine, PointerPhase::Cancel, 0);
    frame(engine);
    println!(
        "opening dragged on the table, {FRAMES} frames: {dragged} blocks, {opened} openings, \
         {cut} cut lines"
    );
    assert!(opened > 0, "the opening changes");
    assert!(
        dragged <= cut * UNION_BLOCKS,
        "opening drag on the table allocated {dragged} blocks for {cut} cut lines"
    );
}

/// The point `i / 2` of the geometry buffer of the table, coordinate `i % 2`.
fn geometry_at(engine: &Engine, i: usize) -> f32 {
    engine.pattern_geometry()[i]
}

/// Most blocks `i_overlay` allocates in the union of one cut line (M2-T22: 3 to 6 measured,
/// `tests/allowance_no_alloc.rs`).
const UNION_BLOCKS: u64 = 8;

/// Most blocks `faer` allocates to analyse the matrices of a piece with new triangles (see
/// `tests/flatten_job_no_alloc.rs`: 14 measured, 7 per matrix).
const ANALYSIS_BLOCKS: u64 = 24;

/// The same pieces in the pattern mode (M2-T18): idle frames allocate nothing; frames of the
/// princess line dragged beside the table, which cut the body and flatten the front again
/// at every frame, allocate only what the cuts allocate in the library and what `faer`
/// allocates to analyse the new pieces (scostamento 8 del piano M2).
fn pattern_frames(engine: &mut Engine, drag_to: &dyn Fn(&mut Engine, u32)) {
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    while frame(engine) || engine.pattern_pending() > 0 {}
    assert_eq!(
        engine.scene().pattern.view().pieces.len(),
        2,
        "two pieces on the table"
    );
    let idle = count(engine, FRAMES, |engine, _| assert!(!frame(engine)));
    assert_eq!(
        idle, 0,
        "idle frames with the table allocated {idle} blocks"
    );
    margin_frames(engine);

    for i in 0..100 {
        drag_to(engine, 200 + i);
    }
    let flattens = engine.scene().pattern.flattens();
    let cuts = engine.scene().pattern.cut_lines();
    let (ours, theirs) = cut_frames(engine, 100, |engine, i| drag_to(engine, 300 + i));
    let flattened = engine.scene().pattern.flattens() - flattens;
    let cut = engine.scene().pattern.cut_lines() - cuts;
    println!(
        "line drag beside the table, 100 frames: {ours} blocks, {theirs} in the library cuts, \
         {flattened} pieces flattened, {cut} cut lines"
    );
    assert!(flattened >= 100, "the front is flattened at every frame");
    assert!(
        ours <= theirs + flattened * ANALYSIS_BLOCKS + cut * UNION_BLOCKS,
        "line drag beside the table: {ours} blocks, more than the cuts ({theirs}), the \
         analyses of {flattened} pieces and the unions of {cut} cut lines"
    );
    // Every frame showed the preview of the pieces it had cut; where they settle (M3-T13b)
    // comes in the frames after, within the cap of the clock.
    for _ in 0..50 {
        frame(engine);
    }
    assert_eq!(engine.pattern_pending(), 0, "settled within fifty frames");
}
