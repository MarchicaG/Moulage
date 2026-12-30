//! The garment falls in the frame loop and goes to sleep (M4-T17; D64, D70, D81): the
//! mirrored `gonna-piega` at size 44, worn with "Addosso", goes `preparing` → `falling` →
//! `still`; at rest its seams are closed (≤ 1 mm) and no vertex is nearer than 0.5 mm to the
//! true skin (the BVH of the body, never the field); a garment at rest runs no pass at all;
//! "Rimetti addosso", a piece changed and another size each wake it, and it sleeps again.
//! The fall follows the time, not the display (D94a); a garment that blows up is unavailable
//! until put on again (D94b); one that does not come to rest is given up (D94c).
//!
//! The positions of the application are read back through the feature `test-util` of
//! `mou-sim`, which gives the buffers of the garment `COPY_SRC` in the tests only (D71): the
//! product's cannot be copied out.
//!
//! A measure that prints, ignored: the time each reference garment takes to come to rest,
//! and the GPU time of the step and of the frame while the dress falls (`docs/plans/M4-note.md`,
//! "Da T17"):
//!
//! ```text
//! cargo test -p mou-core --release --test drape_fall -- --ignored --nocapture
//! ```
//!
//! Without a GPU adapter the tests print a warning and pass, unless `MOU_REQUIRE_GPU=1` is set.
#![cfg(all(feature = "gpu", not(target_arch = "wasm32")))]
#![allow(clippy::cast_precision_loss)]

#[allow(dead_code)]
#[path = "common/drape_app.rs"]
mod drape_app;

use drape_app::{Clock, FRAME_MS, GIVE_UP, Skin, gpu_or_skip, positions, wait};
use mou_core::edit::Edit;
use mou_core::pieces::{EdgeKey, PieceId};
use mou_core::{
    App, Command, CurveId, DrapeState, DrapeUnavailable, GestureId, Mode, Paper, SLOW_FRAMES,
    STEPS_CAP,
};
use mou_mesh::bvh::Bvh;
use mou_render::{Gpu, PhysicalSize};
use mou_sim::cpu::STEP_SECONDS;
use mou_sim::gpu::state::Slot;

const GONNA: &str = include_str!("../../../tests/golden/gonna/project.json");
const GONNA_PIEGA: &str = include_str!("../../../tests/golden/gonna-piega/project.json");
const GONNA_RUOTA: &str = include_str!("../../../tests/golden/gonna-ruota/project.json");
const ABITO: &str = include_str!("../../../tests/golden/abito/project.json");
/// M4-T17: the widest seam pair at rest, mm.
const PAIR_MM: f32 = 1.0;
/// Criterion 2 of the milestone (N1 of D91): the nearest a vertex may be to the true skin.
const SKIN_MM: f32 = 0.5;

/// An app with `json` at size 44, seen from the front, in the body mode.
fn app_with(gpu: Gpu, json: &str, size: PhysicalSize) -> App {
    drape_app::app_sized(gpu, json, size, 44)
}

/// What the garment at rest is: the widest seam pair, the nearest vertex to the true skin,
/// the vertices nearer than [`SKIN_MM`] and under the skin.
#[derive(Debug)]
struct AtRest {
    pair: f32,
    skin: f32,
    near: usize,
    under: usize,
}

fn at_rest(app: &App) -> AtRest {
    let scene = app.engine().scene();
    let garment = scene.drape.garment().expect("the garment worn");
    let pairs = scene.drape.sewing().pairs;
    let body = &scene.body;
    let skin = Skin {
        topo: body.topology(),
        pos: body.skin_positions(),
        normals: body.skin_normals(),
        bvh: Bvh::build(body.topology(), body.skin_positions()),
    };
    let pos = positions(app);
    assert_eq!(pos.len(), garment.vertex_count());
    let mut pair = 0.0_f32;
    for (link, &source) in garment.links.iter().zip(&garment.link_source) {
        if source < pairs {
            pair = pair.max(pos[link.a as usize].distance(pos[link.b as usize]));
        }
    }
    let (mut nearest, mut near, mut under) = (f32::MAX, 0, 0);
    for p in &pos {
        assert!(p.is_finite(), "not a number");
        if let Some(d) = skin.signed(*p) {
            nearest = nearest.min(d);
            near += usize::from(d < SKIN_MM);
            under += usize::from(d < 0.0);
        }
    }
    AtRest {
        pair,
        skin: nearest,
        near,
        under,
    }
}

fn seconds(steps: u32) -> f32 {
    steps as f32 * STEP_SECONDS
}

/// The garment at rest, as M4-T17 asks.
fn assert_at_rest(app: &App, what: &str) {
    let rest = at_rest(app);
    println!("{what}: {rest:?}");
    assert!(
        rest.pair <= PAIR_MM,
        "{what}: a seam open by {} mm",
        rest.pair
    );
    assert!(
        rest.skin >= SKIN_MM && rest.near == 0 && rest.under == 0,
        "{what}: {rest:?}"
    );
}

/// The frames of a garment at rest run no pass and read nothing, even when they draw.
fn assert_asleep(app: &mut App, clock: &mut Clock) {
    let steps = app.cloth_steps();
    let rendered = app.rendered_frames();
    app.set_gpu_timing(true);
    for _ in 0..12 {
        app.engine_mut().submit(Command::CameraOrbit {
            dx_px: 4.0,
            dy_px: 0.0,
        });
        clock.frame(app);
    }
    assert_eq!(app.rendered_frames(), rendered + 12, "the orbit draws");
    let labels: Vec<_> = app.pass_timings().iter().map(|t| t.label).collect();
    assert!(
        !labels.is_empty() && labels.iter().all(|l| !l.starts_with("sim.")),
        "a garment at rest runs no pass: {labels:?}"
    );
    app.set_gpu_timing(false);
    for _ in 0..12 {
        clock.frame(app);
    }
    assert_eq!(app.cloth_steps(), steps, "no step at rest");
    assert!(!app.cloth_falling());
    let cloth = app.cloth().expect("the device simulates");
    assert!(cloth.rest_ready(), "no reading on its way");
}

#[test]
fn the_mirrored_skirt_falls_and_sleeps() {
    let Some(gpu) = gpu_or_skip() else {
        return;
    };
    let mut app = app_with(gpu, GONNA_PIEGA, PhysicalSize::new(256, 256));
    let mut clock = Clock(0.0);
    assert_eq!(app.drape_speed(), mou_core::DRAPE_SPEED);
    app.engine_mut().submit(Command::SetWorn { on: true });
    let (seen, frames) = clock.until_still(&mut app);
    assert_eq!(
        seen,
        [
            DrapeState::Preparing {},
            DrapeState::Falling {},
            DrapeState::Still {}
        ],
        "the states of the protocol"
    );
    let (steps, rest) = app.cloth_steps();
    let rest = rest.expect("found at rest");
    println!(
        "gonna-piega 44: still after {frames} frames, at rest at {:.2} s simulated ({rest} steps, {steps} run)",
        seconds(rest)
    );
    assert!(steps >= rest && steps < rest + 8, "no step past the rest");
    assert!(!app.cloth_given_up(), "at rest, not given up");
    assert!(app.cloth_drawn());
    assert_at_rest(&app, "gonna-piega 44");
    assert_asleep(&mut app, &mut clock);
}

#[test]
fn every_change_that_counts_wakes_the_garment() {
    let Some(gpu) = gpu_or_skip() else {
        return;
    };
    let mut app = app_with(gpu, GONNA_PIEGA, PhysicalSize::new(128, 128));
    // Four times as fast (four steps a frame at 60 Hz): a test four times as short.
    app.set_drape_speed(4.0);
    assert_eq!(app.drape_speed(), 4.0);
    let mut clock = Clock(0.0);
    app.engine_mut().submit(Command::SetWorn { on: true });
    clock.until_still(&mut app);
    let first = app.cloth_steps().1.expect("at rest");
    let field = app.engine().scene().drape.field_revision();
    assert_asleep(&mut app, &mut clock);

    // Woken: `falling` again, then `still`; `preparing` before only if the build of the new
    // garment did not fit in the frame where the change came (a new pose fits).
    let woken = |seen: &[DrapeState], what: &str| {
        let tail = [DrapeState::Falling {}, DrapeState::Still {}];
        assert!(
            seen == tail || seen == [DrapeState::Preparing {}, tail[0], tail[1]],
            "{what}: {seen:?}"
        );
    };
    // "Rimetti addosso": the same garment from its pose, the same rest to the step (the GPU
    // is deterministic), the same field.
    let revision = app.engine().scene().drape.revision();
    app.engine_mut().submit(Command::Redrape {});
    let (seen, _) = clock.until_still(&mut app);
    woken(&seen, "redrape");
    assert!(app.engine().scene().drape.revision() > revision);
    assert_eq!(app.cloth_steps().1, Some(first), "the same fall");
    assert_eq!(app.engine().scene().drape.field_revision(), field);
    assert_asleep(&mut app, &mut clock);

    // A piece changed: the hem 20 mm shorter.
    let revision = app.engine().scene().drape.revision();
    let gesture = GestureId(9100);
    app.engine_mut().submit(Command::Edit {
        edit: Edit::SetCurveDrop {
            curve: CurveId(1),
            mm: 380.0,
        },
        gesture: Some(gesture),
    });
    app.engine_mut().submit(Command::EndGesture { gesture });
    let (seen, _) = clock.until_still(&mut app);
    woken(&seen, "a piece changed");
    assert!(app.engine().scene().drape.revision() > revision);
    assert_eq!(
        app.engine().scene().drape.field_revision(),
        field,
        "the same skin"
    );
    assert_at_rest(&app, "gonna-piega 44, hem 380 mm");
    assert_asleep(&mut app, &mut clock);

    // Another size: a new skin, its field, the garment on it.
    app.engine_mut().submit(Command::ApplySize {
        size: 50,
        gesture: GestureId(9200),
    });
    let (seen, _) = clock.until_still(&mut app);
    assert_eq!(
        seen.first(),
        Some(&DrapeState::Preparing {}),
        "a new field takes frames"
    );
    woken(&seen, "another size");
    assert!(
        app.engine().scene().drape.field_revision() > field,
        "a new field"
    );
    assert_at_rest(&app, "gonna-piega 50");
    assert_asleep(&mut app, &mut clock);

    // Off, then the lines mode: not drawn, not simulated.
    app.engine_mut().submit(Command::SetWorn { on: false });
    clock.frame(&mut app);
    assert!(!app.cloth_drawn());
    app.engine_mut().submit(Command::SetWorn { on: true });
    app.engine_mut()
        .submit(Command::SetMode { mode: Mode::Lines });
    for _ in 0..30 {
        clock.frame(&mut app);
    }
    assert!(!app.cloth_drawn() && !app.cloth_falling());
    app.engine_mut()
        .submit(Command::SetMode { mode: Mode::Body });
    let (seen, _) = clock.until_still(&mut app);
    assert_eq!(seen.last(), Some(&DrapeState::Still {}));
}

/// Twenty frames after `what`: the garment keeps its revision, runs no step and is still
/// again (`preparing` before, while the build does not fit in a frame), never `falling`.
fn assert_not_woken(app: &mut App, clock: &mut Clock, what: &str) {
    let revision = app.engine().scene().drape.revision();
    let steps = app.cloth_steps();
    let mut seen = Vec::new();
    for _ in 0..20 {
        clock.frame(app);
        let state = app.engine().drape_view().state;
        if seen.last() != Some(&state) {
            seen.push(state);
        }
    }
    assert!(
        seen == [DrapeState::Still {}]
            || seen == [DrapeState::Preparing {}, DrapeState::Still {}]
            || seen
                == [
                    DrapeState::Still {},
                    DrapeState::Preparing {},
                    DrapeState::Still {}
                ],
        "{what}: {seen:?}"
    );
    assert_eq!(
        app.engine().scene().drape.revision(),
        revision,
        "{what}: the same garment"
    );
    assert_eq!(app.cloth_steps(), steps, "{what}: no step");
}

/// M4-b M1: what changes the table but not the garment does not wake it, and does not build it
/// again: a seam allowance, which moves the cut line and is not worn (D195), and the print
/// preview, which lays the pieces on sheets. A change that counts wakes it (above).
#[test]
fn a_change_that_leaves_the_garment_as_it_was_does_not_wake_it() {
    let Some(gpu) = gpu_or_skip() else {
        return;
    };
    let mut app = app_with(gpu, GONNA_PIEGA, PhysicalSize::new(64, 64));
    app.set_drape_speed(4.0);
    let mut clock = Clock(0.0);
    app.engine_mut().submit(Command::SetWorn { on: true });
    clock.until_still(&mut app);
    let builds = app.engine().scene().drape.builds().0;

    // The hem allowance from 30 to 20 mm.
    let gesture = GestureId(9300);
    app.engine_mut().submit(Command::Edit {
        edit: Edit::SetEdgeAllowance {
            edge: EdgeKey {
                piece: PieceId(0),
                curve: CurveId(1),
            },
            mm: Some(20.0),
        },
        gesture: Some(gesture),
    });
    app.engine_mut().submit(Command::EndGesture { gesture });
    assert_not_woken(&mut app, &mut clock, "a seam allowance");
    let after = app.engine().scene().drape.builds().0;
    assert_eq!(after, builds, "the margins are not worn");

    // The print preview, in the pattern mode.
    app.engine_mut().submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    assert_not_woken(&mut app, &mut clock, "the pattern mode");
    app.engine_mut().submit(Command::PreviewPrint {
        paper: Some(Paper::A4),
        sizes: Box::default(),
    });
    assert_not_woken(&mut app, &mut clock, "the print preview");
    assert_eq!(
        app.engine().scene().drape.builds().0,
        after,
        "where the pieces lie is not of the garment"
    );
}

/// Frames at `dt_ms` until the garment of a new pose is on the GPU and falling, and the
/// frame that wrote it is past (no step yet).
fn until_written(app: &mut App, clock: &mut Clock, dt_ms: f64) {
    for _ in 0..GIVE_UP {
        clock.tick(app, dt_ms);
        if app.cloth_falling() && app.cloth_steps().0 == 0 {
            return;
        }
    }
    panic!("never written: {:?}", app.engine().drape_view().state);
}

/// The steps run in `frames` frames at `dt_ms`, one by one.
fn steps_of(app: &mut App, clock: &mut Clock, frames: usize, dt_ms: f64) -> Vec<u32> {
    (0..frames)
        .map(|_| {
            let before = app.cloth_steps().0;
            clock.tick(app, dt_ms);
            app.cloth_steps().0 - before
        })
        .collect()
}

#[test]
fn the_fall_follows_the_time_not_the_display() {
    let Some(gpu) = gpu_or_skip() else {
        return;
    };
    let mut app = app_with(gpu, GONNA_PIEGA, PhysicalSize::new(64, 64));
    // Real time: the product falls faster (D100), the steps below are counted at speed 1.
    app.set_drape_speed(1.0);
    let mut clock = Clock(0.0);
    app.engine_mut().submit(Command::SetWorn { on: true });
    until_written(&mut app, &mut clock, FRAME_MS);
    // 60 Hz with the jitter of a real display: one step a frame, never 0 or 2.
    let jitter = [16.6, 16.7, 16.8, 16.7];
    let steps: Vec<u32> = (0..40)
        .flat_map(|i| steps_of(&mut app, &mut clock, 1, jitter[i % 4]))
        .collect();
    assert!(steps.iter().all(|&n| n == 1), "60 Hz: {steps:?}");
    // 120 Hz: one every two frames.
    let steps = steps_of(&mut app, &mut clock, 40, 1000.0 / 120.0);
    assert_eq!(steps.iter().sum::<u32>(), 20, "120 Hz: {steps:?}");
    assert!(steps.iter().all(|&n| n <= 1), "120 Hz: {steps:?}");
    // Twice as fast: two steps a frame at 60 Hz, one a frame at 120 Hz.
    app.set_drape_speed(2.0);
    assert!(
        steps_of(&mut app, &mut clock, 20, FRAME_MS)
            .iter()
            .all(|&n| n == 2)
    );
    assert!(
        steps_of(&mut app, &mut clock, 20, 1000.0 / 120.0)
            .iter()
            .all(|&n| n == 1)
    );
    // Back from the background: one frame's worth, nothing caught up, nothing owed.
    let steps = steps_of(&mut app, &mut clock, 1, 30_000.0);
    assert_eq!(steps, [2]);
    assert!(
        steps_of(&mut app, &mut clock, 10, FRAME_MS)
            .iter()
            .all(|&n| n == 2)
    );
    // Half a step owed at 120 Hz, then "Rimetti addosso": the new pose inherits nothing,
    // its first step comes after a whole step of time.
    app.set_drape_speed(1.0);
    let steps = steps_of(&mut app, &mut clock, 3, 1000.0 / 120.0);
    assert_eq!(steps.iter().sum::<u32>(), 1, "{steps:?}");
    app.engine_mut().submit(Command::Redrape {});
    until_written(&mut app, &mut clock, 1000.0 / 120.0);
    let steps = steps_of(&mut app, &mut clock, 4, 1000.0 / 120.0);
    assert_eq!(steps, [0, 1, 0, 1], "a new pose starts from no time owed");
    // A display at 30 Hz from the pose: two steps a frame. The display is learnt from the
    // frames before the fall (D102); one that turns slower while it falls brakes it.
    app.engine_mut().submit(Command::Redrape {});
    until_written(&mut app, &mut clock, 1000.0 / 30.0);
    let steps = steps_of(&mut app, &mut clock, 20, 1000.0 / 30.0);
    assert!(steps.iter().all(|&n| n == 2), "30 Hz: {steps:?}");
    // Without a display time: the speed, rounded, every frame (tests and runners).
    app.set_drape_speed(2.0);
    for _ in 0..5 {
        let before = app.cloth_steps().0;
        app.frame(f64::NAN);
        wait(app.gpu());
        assert_eq!(app.cloth_steps().0 - before, 2);
    }
}

/// M4-1 M1: a GPU on which two steps miss the refresh (3 ms of frame and 10 ms a step, on a
/// 60 Hz display whose clock shows the work of each frame). The fall slows, not the frames:
/// never more than [`STEPS_CAP`] steps a frame, one a frame after [`SLOW_FRAMES`] slow frames,
/// and the garment comes to rest all the same.
#[test]
fn slow_frames_slow_the_fall_not_the_frames() {
    let Some(gpu) = gpu_or_skip() else {
        return;
    };
    let mut app = app_with(gpu, GONNA_PIEGA, PhysicalSize::new(64, 64));
    assert_eq!(app.drape_speed(), mou_core::DRAPE_SPEED);
    let mut clock = Clock(0.0);
    app.engine_mut().submit(Command::SetWorn { on: true });
    let mut dt = FRAME_MS;
    let mut steps = Vec::new();
    for _ in 0..4 * GIVE_UP {
        let before = app.cloth_steps().0;
        clock.tick(&mut app, dt);
        let n = app.cloth_steps().0 - before;
        if app.cloth_falling() || n > 0 {
            steps.push(n);
        }
        dt = ((3.0 + 10.0 * f64::from(n)) / FRAME_MS).ceil().max(1.0) * FRAME_MS;
        if app.engine().drape_view().state == (DrapeState::Still {}) {
            break;
        }
    }
    assert_eq!(app.engine().drape_view().state, DrapeState::Still {});
    assert!(!app.cloth_given_up(), "at rest, not given up");
    assert!(steps.iter().all(|&n| n <= STEPS_CAP), "{steps:?}");
    // The frame that wrote the garment, then the slow frames of two steps.
    let k = SLOW_FRAMES as usize + 2;
    assert!(steps[k..].iter().all(|&n| n <= 1), "{steps:?}");
    let (run, rest) = app.cloth_steps();
    println!(
        "gonna-piega 44 on a slow GPU: at rest at step {rest:?} after {} frames falling",
        steps.len()
    );
    assert_eq!(run, steps.iter().sum::<u32>());
}

#[test]
fn a_garment_that_blows_up_is_unavailable_until_put_on_again() {
    let Some(gpu) = gpu_or_skip() else {
        return;
    };
    let mut app = app_with(gpu, GONNA_PIEGA, PhysicalSize::new(64, 64));
    app.set_drape_speed(4.0);
    let mut clock = Clock(0.0);
    app.engine_mut().submit(Command::SetWorn { on: true });
    until_written(&mut app, &mut clock, FRAME_MS);
    clock.frame(&mut app);
    // Not a number in the first vertex, as a solver that blew up would leave it.
    let cloth = app.cloth().expect("the device simulates");
    let buffer = cloth.buffer(Slot::Positions).expect("a garment");
    let nan = [f32::NAN.to_le_bytes(); 3].concat();
    app.gpu().queue.write_buffer(buffer, 0, &nan);
    let mut seen = Vec::new();
    for _ in 0..60 {
        clock.frame(&mut app);
        let state = app.engine().drape_view().state;
        if seen.last() != Some(&state) {
            seen.push(state);
        }
    }
    let unstable = DrapeState::Unavailable {
        reason: DrapeUnavailable::Unstable,
    };
    assert_eq!(seen, [DrapeState::Falling {}, unstable], "never still");
    assert!(!app.cloth_drawn(), "not drawn");
    assert!(!app.cloth_falling(), "not simulated");
    let steps = app.cloth_steps();
    assert!(steps.1.is_some(), "stopped");
    for _ in 0..12 {
        clock.frame(&mut app);
    }
    assert_eq!(app.cloth_steps(), steps, "asleep");
    // "Rimetti addosso" tries again from the pose: this time it comes to rest.
    app.engine_mut().submit(Command::Redrape {});
    let (seen, _) = clock.until_still(&mut app);
    assert_eq!(seen.last(), Some(&DrapeState::Still {}), "{seen:?}");
    assert!(!seen.contains(&unstable), "{seen:?}");
    assert!(app.cloth_drawn());
    assert_at_rest(&app, "gonna-piega 44, put on again");
}

/// Frames until the garment is unavailable with `reason`, the states seen on the way (each
/// once) and the frames it took; panics past [`GIVE_UP`].
fn until_unavailable(
    app: &mut App,
    clock: &mut Clock,
    reason: DrapeUnavailable,
) -> (Vec<DrapeState>, u32) {
    let mut seen = Vec::new();
    for frame in 1..=GIVE_UP {
        clock.frame(app);
        let state = app.engine().drape_view().state;
        if seen.last() != Some(&state) {
            seen.push(state);
        }
        if state == (DrapeState::Unavailable { reason }) {
            return (seen, frame);
        }
    }
    panic!("not {reason:?} after {GIVE_UP} frames: {seen:?}");
}

/// M4-b M3: half a skirt (`gonna`, the mirror off) slides off the body. Once all of it is
/// below the field of the skin it is stopped, not drawn, and said `fellOff`, far before the
/// limit of the fall; "Rimetti addosso" tries again.
#[test]
fn a_garment_that_slides_off_the_body_is_said_so() {
    let Some(gpu) = gpu_or_skip() else {
        return;
    };
    let mut app = app_with(gpu, GONNA, PhysicalSize::new(64, 64));
    app.set_drape_speed(4.0);
    let mut clock = Clock(0.0);
    app.engine_mut().submit(Command::SetWorn { on: true });
    let fell = DrapeUnavailable::FellOff;
    let (seen, frames) = until_unavailable(&mut app, &mut clock, fell);
    let unavailable = DrapeState::Unavailable { reason: fell };
    assert_eq!(
        seen,
        [
            DrapeState::Preparing {},
            DrapeState::Falling {},
            unavailable
        ]
    );
    let (steps, at) = app.cloth_steps();
    let at = at.expect("stopped");
    println!(
        "gonna 44: fell off after {frames} frames, at {:.2} s simulated ({at} steps)",
        seconds(at)
    );
    assert!(
        seconds(at) < 10.0,
        "far before the limit of {} s: {:.2} s",
        GIVE_UP_S,
        seconds(at)
    );
    assert!(!app.cloth_drawn(), "not drawn");
    assert!(!app.cloth_falling(), "not simulated");
    assert!(!app.cloth_given_up(), "not given up");
    for _ in 0..12 {
        clock.frame(&mut app);
    }
    assert_eq!(app.cloth_steps(), (steps, Some(at)), "asleep");
    // "Rimetti addosso" tries again: the same half skirt slides off again.
    app.engine_mut().submit(Command::Redrape {});
    let (seen, _) = until_unavailable(&mut app, &mut clock, fell);
    assert!(seen.contains(&DrapeState::Falling {}), "{seen:?}");
}

/// At 38 one of the two halves of that skirt stays on the feet while the other falls for ever, so
/// never all of it is below the field: at the limit of the fall it is said to have slid off, and not
/// still.
#[test]
fn a_garment_of_which_a_part_slides_off_is_not_said_still() {
    let Some(gpu) = gpu_or_skip() else {
        return;
    };
    let mut app = drape_app::app_sized(gpu, GONNA, PhysicalSize::new(64, 64), 38);
    app.set_drape_speed(4.0);
    app.engine_mut().submit(Command::SetWorn { on: true });
    let mut clock = Clock(0.0);
    let (seen, _) = until_unavailable(&mut app, &mut clock, DrapeUnavailable::FellOff);
    assert!(!seen.contains(&DrapeState::Still {}), "{seen:?}");
    clock.frame(&mut app);
    assert!(!app.cloth_drawn(), "not drawn");
    assert!(!app.cloth_falling(), "not simulated");
}

/// The limit of the fall (D94c), seconds after the growth.
const GIVE_UP_S: f32 = mou_core::DRAPE_MAX_FALL_S;

#[test]
fn a_garment_that_does_not_come_to_rest_is_given_up() {
    let Some(gpu) = gpu_or_skip() else {
        return;
    };
    let mut app = app_with(gpu, GONNA_PIEGA, PhysicalSize::new(64, 64));
    // Half a second after the growth: far before the rest (some 5.7 s).
    app.set_drape_max_fall_s(0.5);
    app.set_drape_speed(4.0);
    let mut clock = Clock(0.0);
    app.engine_mut().submit(Command::SetWorn { on: true });
    let (seen, _) = clock.until_still(&mut app);
    assert_eq!(
        seen,
        [
            DrapeState::Preparing {},
            DrapeState::Falling {},
            DrapeState::Still {}
        ]
    );
    // The growth (1.5 s) and half a second, at 60 steps a second.
    let limit = 120;
    assert_eq!(
        app.cloth_steps(),
        (limit, Some(limit)),
        "given up at the limit"
    );
    assert!(app.cloth_drawn(), "left as it is");
    assert!(app.cloth_given_up());
    assert_asleep(&mut app, &mut clock);
}

/// The GPU time of the passes named `label` in the frames timed so far.
fn timed(app: &App, label: &str, into: &mut Vec<f32>) {
    let mut total = None;
    for t in app.pass_timings().iter().filter(|t| t.label == label) {
        *total.get_or_insert(0.0) += t.gpu_ms;
    }
    into.extend(total);
}

fn median(v: &mut [f32]) -> f32 {
    if v.is_empty() {
        return f32::NAN;
    }
    v.sort_by(f32::total_cmp);
    v[v.len() / 2]
}

#[test]
#[ignore = "a measure that prints: the reference garments fall to rest in the frame loop"]
fn the_reference_garments_fall_to_rest_in_the_frame_loop() {
    let Some(gpu) = gpu_or_skip() else {
        return;
    };
    println!("{} ({:?})", gpu.caps.adapter_name, gpu.caps.backend);
    for (name, json) in [
        ("gonna-piega", GONNA_PIEGA),
        ("gonna-ruota", GONNA_RUOTA),
        ("abito", ABITO),
    ] {
        let mut app = app_with(gpu.clone(), json, PhysicalSize::new(1280, 720));
        app.set_gpu_timing(true);
        let mut clock = Clock(0.0);
        app.engine_mut().submit(Command::SetWorn { on: true });
        let (mut solve, mut main, mut normals) = (Vec::new(), Vec::new(), Vec::new());
        let mut frames = 0;
        let mut preparing = 0;
        while app.engine().drape_view().state != (DrapeState::Still {}) && frames < GIVE_UP {
            clock.frame(&mut app);
            frames += 1;
            if app.engine().drape_view().state == (DrapeState::Preparing {}) {
                preparing += 1;
            }
            if app.cloth_falling() {
                timed(&app, "sim.solve", &mut solve);
                timed(&app, "main", &mut main);
                timed(&app, "sim.normals", &mut normals);
            }
        }
        let (steps, rest) = app.cloth_steps();
        let vertices = app
            .cloth()
            .map_or(0, mou_sim::gpu::state::ClothState::vertex_count);
        println!(
            "{name} 44: {vertices} vertices; preparing {preparing} frames; at rest at {} s \
             simulated ({steps} steps); falling: sim.solve {:.3} ms, main {:.3} ms, \
             sim.normals {:.3} ms (medians of {} frames)",
            rest.map_or(f32::NAN, seconds),
            median(&mut solve),
            median(&mut main),
            median(&mut normals),
            solve.len(),
        );
        if rest.is_some() {
            let r = at_rest(&app);
            println!("  at rest: {r:?}");
        }
    }
}
