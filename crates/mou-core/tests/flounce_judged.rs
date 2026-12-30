//! The flounce judged at the first rest of the garment (M8, `docs/plans/M8-volant.md`, T7), when
//! something else happens at the same time. How the reference garments are judged is in
//! `flounce_borders.rs`.
//!
//! Without a GPU adapter the tests print a warning and pass, unless `MOU_REQUIRE_GPU=1` is set.
#![cfg(all(feature = "gpu", not(target_arch = "wasm32")))]

#[path = "common/drape_app.rs"]
#[allow(dead_code)]
mod drape_app;

use drape_app::{Clock, app_sized, gpu_or_skip, positions};
use glam::{Vec2, Vec3};
use mou_core::update::{DrapeUnavailable, FlounceLeftOut};
use mou_core::{
    App, Command, CurveId, DrapeState, Edit, FabricPreset, FlounceSpec, GestureId, PointerDevice,
    PointerPhase, PointerRole,
};
use mou_render::PhysicalSize;
use mou_sim::gpu::state::Slot;

const GONNA_RUOTA: &str = include_str!("../../../tests/golden/gonna-ruota/project.json");
const TUTA: &str = include_str!("../../../tests/golden/tuta/project.json");

/// Frames for a fall given up and the one after it, at four steps a frame.
const MOST_FRAMES: u32 = 1000;

/// The flounces on the legs of the overalls at 38 go through each other, and rest so.
const TANGLED: (u32, f64, f64) = (11, 80.0, 2.0);

fn worn(json: &str, size: u32, flounce: (u32, f64, f64)) -> Option<(App, Clock)> {
    let mut app = app_sized(gpu_or_skip()?, json, PhysicalSize::new(600, 800), size);
    app.set_drape_speed(4.0);
    put(&mut app, flounce);
    app.engine_mut().submit(Command::SetWorn { on: true });
    Some((app, Clock(0.0)))
}

fn put(app: &mut App, (curve, depth_mm, fullness): (u32, f64, f64)) {
    let gesture = GestureId(701);
    let engine = app.engine_mut();
    engine.submit(Command::SetFlounce {
        curve: CurveId(curve),
        flounce: Some(FlounceSpec { depth_mm, fullness }),
        gesture,
    });
    engine.submit(Command::EndGesture { gesture });
}

fn edit(app: &mut App, edit: Edit) {
    let gesture = None;
    app.engine_mut().submit(Command::Edit { edit, gesture });
}

/// A waistband on the upper edge: drawn on the garment, and nothing the simulation knows of.
fn band(app: &mut App, mm: f64) {
    let curve = CurveId(0);
    edit(
        app,
        Edit::SetBand {
            curve,
            mm: Some(mm),
        },
    );
}

fn left_out(app: &App) -> Option<FlounceLeftOut> {
    app.engine().drape_view().flounce_left_out
}

/// Frames until the steps stop, and before anything is said of it.
fn until_stopped(app: &mut App, clock: &mut Clock) {
    for _ in 0..MOST_FRAMES {
        clock.frame(app);
        if app.cloth_steps().1.is_some() {
            assert_ne!(app.engine().drape_view().state, DrapeState::Still {});
            return;
        }
    }
    panic!("the garment falls on");
}

fn until_still(app: &mut App, clock: &mut Clock) {
    for _ in 0..MOST_FRAMES {
        clock.frame(app);
        if app.engine().drape_view().state == (DrapeState::Still {}) {
            return;
        }
    }
    panic!("not still: {:?}", app.engine().drape_view().state);
}

/// The answer comes back while the garment is built again, and what is built is the same garment: it
/// is not posed again, and nothing would look at it any more.
#[test]
fn a_tangled_flounce_is_taken_off_even_while_the_garment_is_built_again() {
    for after in 0..3 {
        let Some((mut app, mut clock)) = worn(TUTA, 38, TANGLED) else {
            return;
        };
        until_stopped(&mut app, &mut clock);
        for _ in 0..after {
            clock.frame(&mut app);
        }
        band(&mut app, 40.0);
        until_still(&mut app, &mut clock);
        let drape = &app.engine().scene().drape;
        assert!(drape.flounce().is_none(), "{after} frames after: shown");
        assert_eq!(left_out(&app), Some(FlounceLeftOut::Tangled), "{after}");
    }
}

/// The garments the frame loop let fall, counted by their revisions, until `edit` is settled and the
/// garment still again.
fn falls(app: &mut App, clock: &mut Clock, edit: impl FnOnce(&mut App)) -> u64 {
    let before = app.engine().scene().drape.revision();
    edit(app);
    for _ in 0..5 {
        clock.frame(app);
    }
    until_still(app, clock);
    app.engine().scene().drape.revision() - before
}

/// The refusal holds for the garment that fell, whatever else is edited: the two falls
/// are not seen again for a waistband, nor for the garment taken off and put on. What changes the fall
/// has the flounce tried again.
#[test]
fn a_refused_flounce_is_tried_again_only_if_it_would_fall_another_way() {
    let Some((mut app, mut clock)) = worn(TUTA, 38, TANGLED) else {
        return;
    };
    let (app, clock) = (&mut app, &mut clock);
    let tangled = Some(FlounceLeftOut::Tangled);
    until_still(app, clock);
    assert_eq!(left_out(app), tangled);

    assert_eq!(falls(app, clock, |app| band(app, 40.0)), 0, "a waistband");
    assert_eq!(left_out(app), tangled);
    let again = |app: &mut App| {
        app.engine_mut().submit(Command::SetWorn { on: false });
        app.engine_mut().submit(Command::SetWorn { on: true });
    };
    assert_eq!(falls(app, clock, again), 1, "put on again, as it was");
    assert_eq!(left_out(app), tangled);

    // Shallower, less full, on another body, in another fabric: a fall with the flounce each time,
    // whatever comes of it.
    let tried = |app: &mut App, clock: &mut Clock, what: &str, edit: &dyn Fn(&mut App)| {
        edit(app);
        for _ in 0..200 {
            clock.frame(app);
            let falls = app.cloth_falling() && app.cloth_steps().0 > 0;
            if falls && app.engine().scene().drape.flounce().is_some() {
                assert_eq!(left_out(app), None, "{what}");
                until_still(app, clock);
                return;
            }
        }
        panic!("{what}: not tried again");
    };
    let refused = |app: &mut App, clock: &mut Clock| {
        put(app, TANGLED);
        edit(
            app,
            Edit::SetFabric {
                fabric: FabricPreset::Tela,
            },
        );
        for _ in 0..5 {
            clock.frame(app);
        }
        until_still(app, clock);
    };
    tried(app, clock, "depth", &|app| put(app, (11, 60.0, 2.0)));
    refused(app, clock);
    assert_eq!(left_out(app), tangled);
    tried(app, clock, "fullness", &|app| put(app, (11, 80.0, 1.5)));
    refused(app, clock);
    assert_eq!(left_out(app), tangled);
    tried(app, clock, "fabric", &|app| {
        edit(
            app,
            Edit::SetFabric {
                fabric: FabricPreset::Jersey,
            },
        );
    });
    refused(app, clock);
    assert_eq!(left_out(app), tangled);
    tried(app, clock, "size", &|app| {
        let gesture = GestureId(702);
        let engine = app.engine_mut();
        engine.submit(Command::ApplySize { size: 40, gesture });
        engine.submit(Command::EndGesture { gesture });
    });
}

/// Runs into the fall, and leaves the garment as a solver that blew up would, or `down` mm lower.
fn spoil(app: &mut App, clock: &mut Clock, down: Option<f32>) {
    for _ in 0..MOST_FRAMES {
        clock.frame(app);
        if app.cloth_falling() && app.cloth_steps().0 > 8 {
            break;
        }
    }
    let at: Vec<[f32; 4]> = match down {
        None => vec![[f32::NAN; 4]],
        Some(mm) => {
            let garment = app.engine().scene().drape.garment().expect("worn");
            let lower = |&[x, y, z, w]: &[f32; 4]| [x, y - mm, z, w];
            garment.positions.iter().map(lower).collect()
        }
    };
    let cloth = app.cloth().expect("the device simulates");
    let buffer = cloth.buffer(Slot::Positions).expect("a garment");
    let bytes: Vec<u8> = at
        .as_flattened()
        .iter()
        .flat_map(|x| x.to_le_bytes())
        .collect();
    app.gpu().queue.write_buffer(buffer, 0, &bytes);
}

/// Blown up, or off the body, with a flounce on: it is tried once without, and unavailable only if that
/// ends the same way.
#[test]
fn a_garment_lost_with_its_flounce_is_tried_without_it() {
    for (down, reason) in [
        (None, DrapeUnavailable::Unstable),
        (Some(5000.0), DrapeUnavailable::FellOff),
    ] {
        for again in [false, true] {
            let Some((mut app, mut clock)) = worn(GONNA_RUOTA, 44, (1, 80.0, 2.0)) else {
                return;
            };
            let (app, clock) = (&mut app, &mut clock);
            let lost = DrapeState::Unavailable { reason };
            let frame = |app: &mut App, clock: &mut Clock| {
                clock.frame(app);
                app.engine().drape_view().state
            };
            spoil(app, clock, down);
            for _ in 0..200 {
                assert_ne!(frame(app, clock), lost, "with the flounce");
                if left_out(app).is_some() {
                    break;
                }
            }
            assert_eq!(left_out(app), Some(FlounceLeftOut::Tangled), "{reason:?}");
            if again {
                spoil(app, clock, down);
            }
            let ends = if again { lost } else { DrapeState::Still {} };
            let ended = (0..MOST_FRAMES).any(|_| frame(app, clock) == ends);
            assert!(ended, "{reason:?}, again {again}");
        }
    }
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

/// Pulls the front of the garment up a little and lets go.
fn pull(app: &mut App, clock: &mut Clock) {
    let at = positions(app);
    let front = at.iter().filter(|p| p.x.abs() < 160.0);
    let front = front.max_by(|a, b| a.z.total_cmp(&b.z)).expect("a front");
    let from = pixel(app, *front);
    let send = |app: &mut App, phase, to: Vec2| {
        app.engine_mut().submit(Command::Pointer {
            phase,
            x_px: to.x,
            y_px: to.y,
            role: PointerRole::Tool,
            device: PointerDevice::Mouse,
            gesture: GestureId(5),
        });
    };
    send(app, PointerPhase::Down, from);
    let mut held = false;
    for i in 1..=20_u8 {
        let to = from + Vec2::new(0.5, -2.0) * f32::from(i);
        send(app, PointerPhase::Move, to);
        clock.frame(app);
        held |= app.engine().cloth_hold().is_some();
    }
    assert!(held, "the hand has the cloth");
    send(app, PointerPhase::Up, from + Vec2::new(10.0, -40.0));
    clock.frame(app);
}

/// Pulled before its first rest, a flounce that ends badly may be so by the hand: it falls again, with
/// the flounce, and what it does alone is judged. Here every fall is given up long before the rest.
#[test]
fn a_flounce_is_not_judged_on_what_the_hand_did() {
    let Some((mut app, mut clock)) = worn(GONNA_RUOTA, 44, (1, 80.0, 2.0)) else {
        return;
    };
    let (app, clock) = (&mut app, &mut clock);
    app.set_drape_max_fall_s(1.0);
    app.set_drape_speed(1.0);
    while app.cloth_steps().0 < 60 {
        clock.frame(app);
    }
    let first = app.engine().scene().drape.revision();
    pull(app, clock);
    let next = |app: &mut App, clock: &mut Clock, from: u64| {
        for _ in 0..MOST_FRAMES {
            clock.frame(app);
            assert_ne!(app.engine().drape_view().state, DrapeState::Still {});
            let drape = &app.engine().scene().drape;
            if drape.garment().is_some() && drape.revision() > from {
                return drape.revision();
            }
        }
        panic!("no other fall");
    };
    let second = next(app, clock, first);
    assert_eq!(left_out(app), None, "not for what the hand did");
    assert!(app.engine().scene().drape.flounce().is_some());
    next(app, clock, second);
    assert_eq!(left_out(app), Some(FlounceLeftOut::Tangled), "on its own");
}
