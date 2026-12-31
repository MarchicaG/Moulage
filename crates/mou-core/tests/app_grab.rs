//! The cloth pulled with the pointer in the product (D160): the skirt of the golden `gonna-piega`
//! worn through `App` and taken with the same commands the canvas sends.
//!
//! - A press on the cloth and a drag pull it, the view stays; released, it falls back and
//!   comes to rest. The document, its history and the pattern know nothing of it, and
//!   "Rimetti addosso" gives the bytes of the first rest.
//! - A press beside the garment turns the view by exactly what the same drag does without a
//!   garment, however late the answer; released before the answer too.
//! - A click does not wake a garment at rest, and at rest nothing is stepped or drawn.
//! - A cancelled gesture (a second finger) lets go.
//! - The pointer over the cloth is said once the answer is back, and over the body not.
//!
//! Without a GPU adapter the tests print a warning and pass, unless `MOU_REQUIRE_GPU=1` is set.
#![cfg(all(feature = "gpu", not(target_arch = "wasm32")))]

#[allow(dead_code)]
#[path = "common/drape_app.rs"]
mod drape_app;

use drape_app::{Clock, app_sized, gpu_or_skip, positions};
use glam::{Vec2, Vec3};
use mou_core::engine::hand::{ANSWER_FRAMES, DRAPE_GRAB};
use mou_core::update::HoverKind;
use mou_core::{
    App, Command, DrapeState, Edit, FabricPreset, GestureId, Mode, PointerDevice, PointerPhase,
    PointerRole,
};
use mou_render::PhysicalSize;
use mou_sim::cross::{CrossWork, crossings, weld_classes};
use mou_sim::grab::PickHit;

const GONNA: &str = include_str!("../../../tests/golden/gonna-piega/project.json");
const VOLANT: &str = include_str!("../../../tests/golden/gonna-volant/project.json");
const SIZE: PhysicalSize = PhysicalSize::new(600, 800);

/// The skirt at rest, and where it is.
fn skirt() -> Option<(App, Clock, Vec<Vec3>)> {
    worn(GONNA)
}

/// The garment of `json` at rest, and where it is.
fn worn(json: &str) -> Option<(App, Clock, Vec<Vec3>)> {
    let mut app = app_sized(gpu_or_skip()?, json, SIZE, 44);
    app.set_drape_speed(4.0);
    let mut clock = Clock(0.0);
    app.engine_mut().submit(Command::SetWorn { on: true });
    clock.until_still(&mut app);
    app.set_drape_speed(mou_core::DRAPE_SPEED);
    // What the fall still had on its way.
    for _ in 0..5 {
        clock.frame(&mut app);
    }
    let at = positions(&app);
    Some((app, clock, at))
}

fn pointer(app: &mut App, phase: PointerPhase, role: PointerRole, gesture: u32, at: Vec2) {
    press(app, PointerDevice::Mouse, phase, role, gesture, at);
}

fn press(
    app: &mut App,
    device: PointerDevice,
    phase: PointerPhase,
    role: PointerRole,
    gesture: u32,
    at: Vec2,
) {
    app.engine_mut().submit(Command::Pointer {
        phase,
        x_px: at.x,
        y_px: at.y,
        role,
        device,
        gesture: GestureId(gesture),
    });
}

/// The pixel where `p` is seen.
fn pixel(app: &App, p: Vec3) -> Vec2 {
    let size = app.engine().viewport().size_css();
    let camera = app.engine().camera();
    let clip = camera.proj(size.x / size.y) * camera.view() * p.extend(1.0);
    let ndc = clip.truncate() / clip.w;
    Vec2::new(
        f32::midpoint(ndc.x, 1.0) * size.x,
        (1.0 - ndc.y) * 0.5 * size.y,
    )
}

/// A pixel on the front of the skirt, near the hem.
fn on_the_skirt(app: &App, at: &[Vec3]) -> Vec2 {
    pixel(app, front(at, 0.12))
}

/// The foremost point near the middle of the garment, `share` of the way up it.
fn front(at: &[Vec3], share: f32) -> Vec3 {
    let (low, high) = at
        .iter()
        .fold((f32::MAX, f32::MIN), |(l, h), p| (l.min(p.y), h.max(p.y)));
    let middle = low + share * (high - low);
    *at.iter()
        .filter(|p| (p.y - middle).abs() < 40.0 && p.x.abs() < 160.0)
        .max_by(|a, b| a.z.total_cmp(&b.z))
        .expect("a front")
}

fn furthest(a: &[Vec3], b: &[Vec3]) -> f32 {
    a.iter()
        .zip(b)
        .map(|(a, b)| a.distance(*b))
        .fold(0.0, f32::max)
}

fn state(app: &App) -> DrapeState {
    app.engine().drape_view().state
}

#[test]
fn the_skirt_is_pulled_and_falls_back() {
    const { assert!(DRAPE_GRAB, "the product takes the cloth") };
    let Some((mut app, mut clock, rest)) = skirt() else {
        return;
    };
    let camera = *app.engine().camera();
    let document = app.engine().document().clone();
    let from = on_the_skirt(&app, &rest);
    pointer(&mut app, PointerPhase::Down, PointerRole::Tool, 1, from);
    let mut furthest_px = from;
    for i in 1..=40_u8 {
        furthest_px = from + Vec2::new(0.5, -2.5) * f32::from(i);
        pointer(
            &mut app,
            PointerPhase::Move,
            PointerRole::Tool,
            1,
            furthest_px,
        );
        clock.frame(&mut app);
        assert_eq!(*app.engine().camera(), camera, "the view stays, move {i}");
    }
    assert_eq!(state(&app), DrapeState::Falling {});
    // Held where it is, it does not come to rest under the hand.
    for _ in 0..120 {
        clock.frame(&mut app);
    }
    assert_eq!(state(&app), DrapeState::Falling {}, "held");
    let held = positions(&app);
    let pulled = furthest(&rest, &held);
    println!("gonna-piega 44: pulled {pulled:.1} mm");
    assert!(held.iter().all(|p| p.is_finite()));
    assert!(pulled > 200.0, "the cloth follows");

    pointer(
        &mut app,
        PointerPhase::Up,
        PointerRole::Tool,
        1,
        furthest_px,
    );
    let (_, frames) = clock.until_still(&mut app);
    let after = positions(&app);
    println!(
        "gonna-piega 44: at rest {frames} frames after the release, {:.1} mm from the first rest",
        furthest(&rest, &after)
    );
    assert!(!app.cloth_given_up(), "at rest by itself");
    assert!(furthest(&rest, &after) < pulled, "it fell back");
    assert_eq!(*app.engine().camera(), camera, "the view never turned");
    assert!(
        *app.engine().document() == document,
        "nothing in the document"
    );

    // At rest again: no step, no drawing.
    for _ in 0..5 {
        clock.frame(&mut app);
    }
    let (steps, drawn) = (app.cloth_steps().0, app.rendered_frames());
    for _ in 0..30 {
        clock.frame(&mut app);
    }
    assert_eq!((app.cloth_steps().0, app.rendered_frames()), (steps, drawn));

    app.set_drape_speed(4.0);
    app.engine_mut().submit(Command::Redrape {});
    clock.frame(&mut app);
    clock.until_still(&mut app);
    assert!(positions(&app) == rest, "put on again: as if never touched");
}

#[test]
fn beside_the_garment_the_view_turns_as_without_one() {
    let Some((mut app, mut clock, rest)) = skirt() else {
        return;
    };
    let start = *app.engine().camera();
    let from = Vec2::new(12.0, 400.0);
    let to = from + Vec2::new(90.0, 25.0);
    let mut turned = Vec::new();
    // The orbit role never asks: the drag as it is without a garment. Then the tool, slow,
    // and released in the frame of the press.
    for (gesture, role, moves) in [
        (1, PointerRole::Orbit, 9_u8),
        (2, PointerRole::Tool, 9),
        (3, PointerRole::Tool, 0),
    ] {
        app.engine_mut().submit(Command::CameraView {
            view: mou_core::ViewPreset::Front,
        });
        clock.frame(&mut app);
        assert_eq!(*app.engine().camera(), start);
        pointer(&mut app, PointerPhase::Down, role, gesture, from);
        for i in 1..=moves {
            let at = from.lerp(to, f32::from(i) / f32::from(moves));
            pointer(&mut app, PointerPhase::Move, role, gesture, at);
            clock.frame(&mut app);
        }
        pointer(&mut app, PointerPhase::Up, role, gesture, to);
        for _ in 0..5 {
            clock.frame(&mut app);
        }
        turned.push(app.engine().camera().eye());
        assert_eq!(state(&app), DrapeState::Still {});
    }
    assert!(turned[0].distance(start.eye()) > 100.0, "it turned");
    for other in &turned[1..] {
        assert!(turned[0].distance(*other) < 0.5, "{turned:?}");
    }
    assert!(positions(&app) == rest, "the cloth never moved");
}

#[test]
fn a_click_does_not_wake_it_and_a_cancel_lets_go() {
    let Some((mut app, mut clock, rest)) = skirt() else {
        return;
    };
    let camera = *app.engine().camera();
    let from = on_the_skirt(&app, &rest);
    let steps = app.cloth_steps().0;
    pointer(&mut app, PointerPhase::Down, PointerRole::Tool, 1, from);
    for _ in 0..10 {
        clock.frame(&mut app);
    }
    pointer(&mut app, PointerPhase::Up, PointerRole::Tool, 1, from);
    // A flick released before the answer: over the cloth it does nothing.
    pointer(&mut app, PointerPhase::Down, PointerRole::Tool, 2, from);
    pointer(
        &mut app,
        PointerPhase::Up,
        PointerRole::Tool,
        2,
        from + 40.0,
    );
    for _ in 0..10 {
        clock.frame(&mut app);
    }
    assert_eq!(app.cloth_steps().0, steps, "still at rest");
    assert_eq!(*app.engine().camera(), camera);

    pointer(&mut app, PointerPhase::Down, PointerRole::Tool, 3, from);
    for i in 1..=10_u8 {
        let at = from + 4.0 * f32::from(i);
        pointer(&mut app, PointerPhase::Move, PointerRole::Tool, 3, at);
        clock.frame(&mut app);
    }
    assert!(app.engine().cloth_hold().is_some());
    assert!(app.cloth().expect("on the GPU").holds());
    pointer(&mut app, PointerPhase::Cancel, PointerRole::Tool, 3, from);
    clock.frame(&mut app);
    assert!(app.engine().cloth_hold().is_none());
    assert!(!app.cloth().expect("on the GPU").holds());
    clock.until_still(&mut app);
    assert_eq!(*app.engine().camera(), camera);
}

/// A garment with a flounce falls with its two halves the image of each other
/// (`mou_sim::mirror`) until the hand takes the cloth: what is pulled on one side is not undone
/// on the other, nor once it is let go. Put on again it falls as one again. A garment without
/// a flounce never does.
#[test]
fn a_flounce_in_the_hand_falls_free() {
    let Some((app, ..)) = skirt() else {
        return;
    };
    assert!(!app.cloth().expect("on the GPU").mirrors(), "no flounce");

    let Some((mut app, mut clock, rest)) = worn(VOLANT) else {
        return;
    };
    assert!(app.cloth().expect("on the GPU").mirrors());
    let from = on_the_skirt(&app, &rest);
    pointer(&mut app, PointerPhase::Down, PointerRole::Tool, 1, from);
    for i in 1..=10_u8 {
        let at = from + 4.0 * f32::from(i);
        pointer(&mut app, PointerPhase::Move, PointerRole::Tool, 1, at);
        clock.frame(&mut app);
    }
    assert!(app.cloth().expect("on the GPU").holds());
    assert!(!app.cloth().expect("on the GPU").mirrors(), "in the hand");
    pointer(
        &mut app,
        PointerPhase::Up,
        PointerRole::Tool,
        1,
        from + 40.0,
    );
    clock.frame(&mut app);
    assert!(!app.cloth().expect("on the GPU").holds());
    clock.until_still(&mut app);
    assert!(!app.cloth().expect("on the GPU").mirrors(), "let go");

    app.set_drape_speed(4.0);
    app.engine_mut().submit(Command::Redrape {});
    clock.frame(&mut app);
    clock.until_still(&mut app);
    assert!(app.cloth().expect("on the GPU").mirrors(), "put on again");
}

#[test]
fn the_pointer_over_the_cloth_is_said() {
    let Some((mut app, mut clock, rest)) = skirt() else {
        return;
    };
    let hover = |app: &mut App, clock: &mut Clock, at: Vec2| {
        app.engine_mut().submit(Command::Hover {
            x_px: at.x,
            y_px: at.y,
            device: PointerDevice::Mouse,
        });
        for _ in 0..5 {
            clock.frame(app);
        }
        app.engine().interaction().hover
    };
    let on = on_the_skirt(&app, &rest);
    let head = pixel(&app, Vec3::new(0.0, 1600.0, 0.0));
    assert_eq!(hover(&mut app, &mut clock, on), HoverKind::Cloth);
    assert_eq!(hover(&mut app, &mut clock, head), HoverKind::None);
    assert_eq!(hover(&mut app, &mut clock, on), HoverKind::Cloth);
    app.engine_mut().submit(Command::HoverEnd {});
    clock.frame(&mut app);
    assert_eq!(app.engine().interaction().hover, HoverKind::None);
    let steps = app.cloth_steps().0;
    for _ in 0..10 {
        clock.frame(&mut app);
    }
    assert_eq!(app.cloth_steps().0, steps, "a hover wakes nothing");
}

/// Another garment under the hand: a new size, "Rimetti addosso", another fabric (D201). What was held goes with
/// the garment before, and the rest of the drag does nothing.
#[test]
fn another_garment_is_not_held() {
    let Some((mut app, mut clock, rest)) = skirt() else {
        return;
    };
    let camera = *app.engine().camera();
    let from = on_the_skirt(&app, &rest);
    for (gesture, change) in [
        (1, Command::Redrape {}),
        (
            2,
            Command::ApplySize {
                size: 48,
                gesture: GestureId(9001),
            },
        ),
        (
            3,
            Command::Edit {
                edit: Edit::SetFabric {
                    fabric: FabricPreset::Seta,
                },
                gesture: Some(GestureId(9002)),
            },
        ),
    ] {
        pointer(
            &mut app,
            PointerPhase::Down,
            PointerRole::Tool,
            gesture,
            from,
        );
        for i in 1..=10_u8 {
            let at = from - 4.0 * f32::from(i);
            pointer(&mut app, PointerPhase::Move, PointerRole::Tool, gesture, at);
            clock.frame(&mut app);
        }
        assert!(app.cloth().expect("on the GPU").holds());
        let revision = app.engine().scene().drape.revision();
        app.engine_mut().submit(change);
        app.engine_mut().submit(Command::EndGesture {
            gesture: GestureId(9001),
        });
        for _ in 0..600 {
            clock.frame(&mut app);
            if app.engine().scene().drape.revision() != revision {
                break;
            }
        }
        clock.frame(&mut app);
        assert_ne!(app.engine().scene().drape.revision(), revision);
        assert!(app.engine().cloth_hold().is_none(), "{gesture}: let go");
        assert!(!app.cloth().expect("on the GPU").holds());
        pointer(
            &mut app,
            PointerPhase::Move,
            PointerRole::Tool,
            gesture,
            from,
        );
        clock.frame(&mut app);
        assert!(app.engine().cloth_hold().is_none());
        pointer(&mut app, PointerPhase::Up, PointerRole::Tool, gesture, from);
        clock.until_still(&mut app);
        // Another size frames another body; the view does not turn.
        let turned = app.engine().camera().forward().distance(camera.forward());
        assert!(turned < 1e-5, "{gesture}: {turned}");
    }
}

/// The cloth taken at the front of the skirt and pulled a little by `gesture`.
fn pull(app: &mut App, clock: &mut Clock, gesture: u32, from: Vec2) {
    pointer(app, PointerPhase::Down, PointerRole::Tool, gesture, from);
    for i in 1..=10_u8 {
        let at = from - Vec2::new(0.0, 4.0) * f32::from(i);
        pointer(app, PointerPhase::Move, PointerRole::Tool, gesture, at);
        clock.frame(app);
    }
    assert!(
        app.engine().interaction().pulling_cloth,
        "pulled, gesture {gesture} from {from}"
    );
}

fn hover(app: &mut App, clock: &mut Clock, at: Vec2) {
    app.engine_mut().submit(Command::Hover {
        x_px: at.x,
        y_px: at.y,
        device: PointerDevice::Mouse,
    });
    for _ in 0..5 {
        clock.frame(app);
    }
}

/// Only a pull is said as one: not a click on the cloth, nor the right button or Alt, which
/// turn the view from there too.
#[test]
fn only_a_pull_is_said_to_pull() {
    let Some((mut app, mut clock, rest)) = skirt() else {
        return;
    };
    let camera = *app.engine().camera();
    let from = on_the_skirt(&app, &rest);
    hover(&mut app, &mut clock, from);
    assert_eq!(app.engine().interaction().hover, HoverKind::Cloth);
    pointer(&mut app, PointerPhase::Down, PointerRole::Tool, 1, from);
    for _ in 0..5 {
        clock.frame(&mut app);
        assert!(!app.engine().interaction().pulling_cloth, "a click");
    }
    pointer(&mut app, PointerPhase::Up, PointerRole::Tool, 1, from);

    for (gesture, role) in [(2, PointerRole::Orbit), (3, PointerRole::Pan)] {
        hover(&mut app, &mut clock, from);
        let before = *app.engine().camera();
        pointer(&mut app, PointerPhase::Down, role, gesture, from);
        clock.frame(&mut app);
        assert_eq!(app.engine().interaction().hover, HoverKind::None);
        for i in 1..=8_u8 {
            let at = from + 5.0 * f32::from(i);
            pointer(&mut app, PointerPhase::Move, role, gesture, at);
            clock.frame(&mut app);
            assert!(!app.engine().interaction().pulling_cloth);
        }
        pointer(&mut app, PointerPhase::Up, role, gesture, from + 40.0);
        clock.frame(&mut app);
        assert_ne!(*app.engine().camera(), before, "the view moves");
        app.engine_mut().submit(Command::CameraView {
            view: mou_core::ViewPreset::Front,
        });
        clock.frame(&mut app);
        assert_eq!(*app.engine().camera(), camera);
    }
    assert_eq!(state(&app), DrapeState::Still {});

    pull(&mut app, &mut clock, 4, from);
    pointer(&mut app, PointerPhase::Up, PointerRole::Tool, 4, from);
    clock.frame(&mut app);
    assert!(!app.engine().interaction().pulling_cloth, "released");
}

/// The wheel and the strip while the cloth is held do nothing; "Rimetti addosso", another
/// mode and "Addosso" off let go, and the hand under the pointer goes with it.
#[test]
fn what_happens_while_the_cloth_is_held() {
    let Some((mut app, mut clock, rest)) = skirt() else {
        return;
    };
    let camera = *app.engine().camera();
    let from = on_the_skirt(&app, &rest);
    pull(&mut app, &mut clock, 1, from);
    app.engine_mut().submit(Command::CameraZoom {
        factor: 1.5,
        x_px: from.x,
        y_px: from.y,
    });
    app.engine_mut().submit(Command::CameraOrbit {
        dx_px: 40.0,
        dy_px: 0.0,
    });
    clock.frame(&mut app);
    assert_eq!(*app.engine().camera(), camera, "the view stays");
    assert!(app.engine().interaction().pulling_cloth);
    pointer(&mut app, PointerPhase::Up, PointerRole::Tool, 1, from);
    app.engine_mut().submit(Command::CameraZoom {
        factor: 1.5,
        x_px: from.x,
        y_px: from.y,
    });
    clock.frame(&mut app);
    assert_ne!(*app.engine().camera(), camera, "released, it zooms");

    for (gesture, change, back) in [
        (2, Command::Redrape {}, None),
        (
            3,
            Command::SetMode { mode: Mode::Pieces },
            Some(Command::SetMode { mode: Mode::Body }),
        ),
        (
            4,
            Command::SetWorn { on: false },
            Some(Command::SetWorn { on: true }),
        ),
    ] {
        clock.until_still(&mut app);
        app.engine_mut().submit(Command::CameraView {
            view: mou_core::ViewPreset::Front,
        });
        clock.frame(&mut app);
        let from = on_the_skirt(&app, &positions(&app));
        pull(&mut app, &mut clock, gesture, from);
        app.engine_mut().submit(change);
        clock.frame(&mut app);
        clock.frame(&mut app);
        assert!(!app.engine().interaction().pulling_cloth, "{gesture}");
        assert_ne!(app.engine().interaction().hover, HoverKind::Cloth);
        assert!(app.engine().cloth_hold().is_none(), "{gesture}");
        assert!(!app.cloth().expect("on the GPU").holds(), "{gesture}");
        let still = *app.engine().camera();
        pointer(
            &mut app,
            PointerPhase::Move,
            PointerRole::Tool,
            gesture,
            from,
        );
        clock.frame(&mut app);
        assert_eq!(*app.engine().camera(), still, "the rest does nothing");
        pointer(&mut app, PointerPhase::Up, PointerRole::Tool, gesture, from);
        if let Some(back) = back {
            app.engine_mut().submit(back);
        }
        clock.frame(&mut app);
    }
}

/// A finger that moves at once turns the view as beside the garment, one that rests first
/// pulls the cloth; its tremble does neither, and a tap nothing.
#[test]
fn a_finger_turns_the_view_unless_it_rests_first() {
    let Some((mut app, mut clock, rest)) = skirt() else {
        return;
    };
    let camera = *app.engine().camera();
    let from = on_the_skirt(&app, &rest);
    let finger = |app: &mut App, phase, gesture, at| {
        press(
            app,
            PointerDevice::Touch,
            phase,
            PointerRole::Tool,
            gesture,
            at,
        );
    };
    let tremble = Vec2::new(4.0, 3.0);
    finger(&mut app, PointerPhase::Down, 1, from);
    for _ in 0..5 {
        clock.frame(&mut app);
    }
    finger(&mut app, PointerPhase::Move, 1, from + tremble);
    clock.frame(&mut app);
    finger(&mut app, PointerPhase::Up, 1, from + tremble);
    for _ in 0..30 {
        clock.frame(&mut app);
    }
    assert_eq!(*app.engine().camera(), camera, "a tap");
    assert_eq!(state(&app), DrapeState::Still {});

    // Rested: 300 ms are 18 frames, and the answer some more.
    finger(&mut app, PointerPhase::Down, 2, from);
    for _ in 0..25 {
        clock.frame(&mut app);
    }
    finger(&mut app, PointerPhase::Move, 2, from + tremble);
    clock.frame(&mut app);
    assert!(!app.engine().interaction().pulling_cloth, "it trembles");
    for i in 1..=10_u8 {
        let at = from + Vec2::new(0.0, -5.0) * f32::from(i);
        finger(&mut app, PointerPhase::Move, 2, at);
        clock.frame(&mut app);
    }
    assert!(app.engine().interaction().pulling_cloth, "it pulls");
    assert_eq!(*app.engine().camera(), camera);
    finger(&mut app, PointerPhase::Up, 2, from);
    clock.until_still(&mut app);

    // At once: as the orbit role, also in one frame.
    let to = from + Vec2::new(70.0, 10.0);
    let mut turned = Vec::new();
    for (gesture, role, moves) in [
        (3, PointerRole::Orbit, 7_u8),
        (4, PointerRole::Tool, 7),
        (5, PointerRole::Tool, 0),
    ] {
        app.engine_mut().submit(Command::CameraView {
            view: mou_core::ViewPreset::Front,
        });
        let send = |app: &mut App, phase, at| {
            press(app, PointerDevice::Touch, phase, role, gesture, at);
        };
        send(&mut app, PointerPhase::Down, from);
        for i in 1..=moves {
            let at = from.lerp(to, f32::from(i) / f32::from(moves));
            send(&mut app, PointerPhase::Move, at);
            clock.frame(&mut app);
        }
        send(&mut app, PointerPhase::Up, to);
        clock.frame(&mut app);
        turned.push(app.engine().camera().eye());
        // Its drag is over.
        send(&mut app, PointerPhase::Move, from);
        clock.frame(&mut app);
        assert_eq!(app.engine().camera().eye(), turned[turned.len() - 1]);
    }
    assert!(turned[0].distance(camera.eye()) > 100.0, "it turned");
    for other in &turned[1..] {
        assert!(turned[0].distance(*other) < 0.5, "{turned:?}");
    }
    assert_eq!(state(&app), DrapeState::Still {});
}

/// An answer that does not come is a miss, and too late it changes nothing. A press that
/// still waits when another begins turns the view by what it did.
#[test]
fn a_press_without_an_answer_turns_the_view() {
    let Some((mut app, mut clock, rest)) = skirt() else {
        return;
    };
    let camera = *app.engine().camera();
    let from = on_the_skirt(&app, &rest);
    let to = from + Vec2::new(60.0, 0.0);
    pointer(&mut app, PointerPhase::Down, PointerRole::Tool, 1, from);
    pointer(&mut app, PointerPhase::Move, PointerRole::Tool, 1, to);
    app.engine_mut().process();
    // Taken here, the frame loop does not see the ray: nobody answers.
    let ray = app.engine_mut().take_cloth_ray().expect("a ray");
    for _ in 0..ANSWER_FRAMES - 1 {
        clock.frame(&mut app);
        assert_eq!(*app.engine().camera(), camera, "it waits");
    }
    clock.frame(&mut app);
    let turned = *app.engine().camera();
    assert_ne!(turned, camera, "a miss");
    let hit = |triangle| {
        Some(PickHit {
            triangle,
            t: 1.0,
            u: 0.2,
            v: 0.2,
        })
    };
    app.engine_mut().answer_cloth_ray(ray.tag, hit(0));
    clock.frame(&mut app);
    assert!(app.engine().cloth_hold().is_none(), "too late");
    pointer(&mut app, PointerPhase::Up, PointerRole::Tool, 1, to);
    clock.frame(&mut app);
    assert_eq!(*app.engine().camera(), turned);

    // Two flicks beside the garment in one frame: both turn.
    let (a, b) = (Vec2::new(12.0, 400.0), Vec2::new(52.0, 400.0));
    let mut ends = Vec::new();
    for (role, gesture) in [(PointerRole::Orbit, 2), (PointerRole::Tool, 4)] {
        app.engine_mut().submit(Command::CameraView {
            view: mou_core::ViewPreset::Front,
        });
        for gesture in [gesture, gesture + 1] {
            pointer(&mut app, PointerPhase::Down, role, gesture, a);
            pointer(&mut app, PointerPhase::Up, role, gesture, b);
        }
        for _ in 0..6 {
            clock.frame(&mut app);
        }
        ends.push(app.engine().camera().eye());
    }
    assert!(ends[0].distance(ends[1]) < 0.5, "{ends:?}");

    // A triangle that is not there cannot be held: let go, not tried again.
    pointer(&mut app, PointerPhase::Down, PointerRole::Tool, 6, from);
    app.engine_mut().process();
    let ray = app.engine_mut().take_cloth_ray().expect("a ray");
    app.engine_mut().answer_cloth_ray(ray.tag, hit(u32::MAX));
    pointer(&mut app, PointerPhase::Move, PointerRole::Tool, 6, to);
    clock.frame(&mut app);
    assert!(app.engine().cloth_hold().is_none(), "let go");
    assert!(!app.cloth().expect("on the GPU").holds());
}

/// How the garments of the examples give, to look at: a table, nothing asserted.
///
/// ```text
/// cargo test -p mou-core --release --test app_grab -- --ignored --nocapture
/// ```
#[test]
#[ignore = "a table to look at"]
fn how_the_garments_give() {
    println!(
        "garment, taken at, drag px | wanted, reached, mm | crossing: held, after | rest s, given up, moved mm"
    );
    for (name, json) in [
        (
            "gonna-piega",
            include_str!("../../../tests/golden/gonna-piega/project.json"),
        ),
        (
            "gonna-ruota",
            include_str!("../../../tests/golden/gonna-ruota/project.json"),
        ),
        (
            "corpetto-manica",
            include_str!("../../../tests/golden/corpetto-manica/project.json"),
        ),
        (
            "pantaloni",
            include_str!("../../../tests/golden/pantaloni/project.json"),
        ),
        (
            "abito",
            include_str!("../../../tests/golden/abito/project.json"),
        ),
    ] {
        for share in [0.12, 0.5] {
            for drag in [Vec2::new(100.0, 0.0), Vec2::new(0.0, -100.0)] {
                give(name, json, share, drag);
            }
        }
    }
}

fn give(name: &str, json: &str, share: f32, drag: Vec2) {
    let Some(gpu) = gpu_or_skip() else { return };
    let mut app = app_sized(gpu, json, SIZE, 44);
    app.set_drape_speed(4.0);
    let mut clock = Clock(0.0);
    app.engine_mut().submit(Command::SetWorn { on: true });
    clock.until_still(&mut app);
    app.set_drape_speed(mou_core::DRAPE_SPEED);
    let rest = positions(&app);
    let taken = front(&rest, share);
    let vertex = rest.iter().position(|p| *p == taken).expect("a vertex");
    // Not on the vertex itself, where the ray may slip between its triangles.
    let from = pixel(&app, taken) - Vec2::new(0.0, 1.5);
    pointer(&mut app, PointerPhase::Down, PointerRole::Tool, 1, from);
    for i in 1..=30_u8 {
        let at = from + drag * f32::from(i) / 30.0;
        pointer(&mut app, PointerPhase::Move, PointerRole::Tool, 1, at);
        clock.frame(&mut app);
    }
    for _ in 0..90 {
        clock.frame(&mut app);
    }
    let Some(taking) = app.engine().cloth_hold() else {
        println!("{name} {share} {drag}: the body is before it");
        return;
    };
    let held = positions(&app);
    let crossed = |app: &App, at: &[Vec3]| {
        let garment = app.engine().scene().drape.garment().expect("worn");
        let at: Vec<[f32; 4]> = at.iter().map(|p| [p.x, p.y, p.z, 0.0]).collect();
        let mut weld = Vec::new();
        weld_classes(garment.vertex_count(), &garment.links, &mut weld);
        crossings(&at, &garment.indices, &weld, &mut CrossWork::new()).pairs
    };
    let while_held = crossed(&app, &held);
    pointer(
        &mut app,
        PointerPhase::Up,
        PointerRole::Tool,
        1,
        from + drag,
    );
    let (_, frames) = clock.until_still(&mut app);
    let after = positions(&app);
    println!(
        "{name} {share} {drag} | {:.0}, {:.0} | {while_held}, {} | {:.1}, {}, {:.0}",
        taking.wanted.distance(taking.point),
        held[vertex].distance(taken),
        crossed(&app, &after),
        f64::from(frames) * drape_app::FRAME_MS / 1000.0,
        app.cloth_given_up(),
        furthest(&rest, &after)
    );
}
