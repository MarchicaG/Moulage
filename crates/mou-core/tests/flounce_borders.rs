//! Every border that takes one, of the reference garments (none of `gonna` and `corpetto` does), with a flounce as the tool gives it, 80 mm deep and twice as
//! long at the outer edge, worn and let fall until the product says it is still (M8,
//! `docs/plans/M8-volant.md`, T7), at the smallest size, the middle one and the largest. Each time
//!
//! - it is worn with its flounce, at rest, and no triangle of the flounce crosses another; or
//! - it is worn without it, at rest, the engine says why and the pattern has the flounce still.
//!
//! and as many are worn as were when this was written: a rule that refused every neckline would pass
//! otherwise. The hems of the dress, of the skirts and of the
//! trousers are worn at every size.
//!
//! ```text
//! cargo test -p mou-core --release --test flounce_borders -- --nocapture
//! ```
//!
//! Without a GPU adapter the tests print a warning and pass, unless `MOU_REQUIRE_GPU=1` is set.
#![cfg(all(feature = "gpu", not(target_arch = "wasm32")))]

#[path = "common/drape_app.rs"]
#[allow(dead_code)]
mod drape_app;

use drape_app::{Clock, app_sized, gpu_or_skip, positions};
use mou_core::{App, Command, CurveId, DrapeState, FlounceSpec, GestureId};
use mou_render::PhysicalSize;
use mou_sim::cross::{CrossWork, crossings_each, weld_classes};

const SIZES: [u32; 3] = [38, 44, 54];

/// As the tool gives it.
const PLAIN: FlounceSpec = FlounceSpec {
    depth_mm: 80.0,
    fullness: 2.0,
};

/// Past the last curve of any reference garment.
const CURVES: u32 = 60;

/// Four steps a frame: the same rest, in a quarter of the frames.
const SPEED: f32 = 4.0;

/// Frames for a fall given up and the one after it without the flounce, and some to build them.
const MOST_FRAMES: u32 = 1000;

fn golden(name: &str) -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/golden")
        .join(name)
        .join("project.json");
    std::fs::read_to_string(path).expect("a golden garment")
}

fn wear(app: &mut App, clock: &mut Clock, on: bool) {
    app.engine_mut().submit(Command::SetWorn { on });
    clock.frame(app);
}

fn set(app: &mut App, clock: &mut Clock, curve: u32, flounce: Option<FlounceSpec>) {
    let gesture = GestureId(701);
    let engine = app.engine_mut();
    engine.submit(Command::SetFlounce {
        curve: CurveId(curve),
        flounce,
        gesture,
    });
    engine.submit(Command::EndGesture { gesture });
    for _ in 0..3 {
        clock.frame(app);
    }
    // The table is brought up to date within a time a frame, so on a busy machine in more of them.
    while app.engine().pattern_pending() > 0 || app.engine().curves_pending() > 0 {
        clock.frame(app);
    }
}

/// Puts the flounce on `curve` of the garment worn (its pattern is made for that): whether it is a
/// border that takes it. Taken off again if not: a garment has one.
fn takes(app: &mut App, clock: &mut Clock, curve: u32) -> bool {
    set(app, clock, curve, Some(PLAIN));
    let held = app.engine().scene().pattern.flounces().held();
    let taken =
        held.is_some_and(|h| h.curve == CurveId(curve) && h.problem.is_none() && !h.in_seam);
    if !taken {
        set(app, clock, curve, None);
    }
    taken
}

/// Lets it fall until it is still; how many steps the last fall took.
fn fall(app: &mut App, clock: &mut Clock, what: &str) -> u32 {
    for _ in 0..MOST_FRAMES {
        clock.frame(app);
        if app.engine().drape_view().state == (DrapeState::Still {}) {
            return app.cloth_steps().0;
        }
    }
    panic!("{what}: not still");
}

/// Whether a triangle of the flounce crosses another, with the garment where it is on the GPU.
fn flounce_crosses(app: &App) -> bool {
    let drape = &app.engine().scene().drape;
    let garment = drape.garment().expect("worn");
    let Some((_, first)) = drape.flounce() else {
        return false;
    };
    let at: Vec<[f32; 4]> = (positions(app).iter())
        .map(|p| p.extend(0.0).to_array())
        .collect();
    let mut weld = Vec::new();
    weld_classes(garment.vertex_count(), &garment.links, &mut weld);
    let (triangles, _) = garment.indices.as_chunks::<3>();
    let of_flounce = |t: u32| triangles[t as usize][0] >= first;
    let mut crosses = false;
    let work = &mut CrossWork::new();
    crossings_each(&at, &garment.indices, &weld, work, |t, u| {
        crosses |= of_flounce(t) || of_flounce(u);
    });
    crosses
}

/// The borders of `name` that take the plain flounce, at the three sizes: at least `least` are worn with
/// it, and `hems` at all of them.
fn borders(name: &str, hems: &[u32], least: u32) {
    let (mut taken, mut worn) = (0, 0);
    for size in SIZES {
        let Some(gpu) = gpu_or_skip() else {
            return;
        };
        let mut app = app_sized(gpu, &golden(name), PhysicalSize::new(640, 480), size);
        app.set_drape_speed(SPEED);
        let mut clock = Clock(0.0);
        wear(&mut app, &mut clock, true);
        for curve in 0..CURVES {
            if !takes(&mut app, &mut clock, curve) {
                continue;
            }
            taken += 1;
            let what = format!("{name} {size}, curve {curve}");
            // Again from the pose, with the flounce.
            wear(&mut app, &mut clock, false);
            wear(&mut app, &mut clock, true);
            let steps = fall(&mut app, &mut clock, &what);
            let left_out = app.engine().drape_view().flounce_left_out;
            if let Some((flounce, _)) = app.engine().scene().drape.flounce() {
                // The rings of a hem all round are meshed alike on both sides, those of a neckline
                // and of a waist, the first line of every garment here, are not.
                let even = flounce.facing(0).is_some();
                assert!(even || !hems.contains(&curve) || flounce.pair(), "{what}");
                assert!(!even || curve != 0, "{what}");
            }
            let (crosses, given_up) = (flounce_crosses(&app), app.cloth_given_up());
            println!("{what}: {steps} steps, left out {left_out:?}");
            let drape = &app.engine().scene().drape;
            if left_out.is_none() {
                worn += 1;
                assert!(drape.flounce().is_some(), "{what}: gone, and nothing said");
                assert!(!given_up, "{what}: shown without a rest");
                assert!(!crosses, "{what}: shown across the cloth");
            } else {
                assert!(
                    drape.flounce().is_none(),
                    "{what}: there and said not to be"
                );
                assert!(!hems.contains(&curve), "{what}: a hem without its flounce");
                let held = app.engine().scene().pattern.flounces().held();
                assert!(held.is_some_and(|h| h.piece.depth_mm > 0.0), "{what}");
            }
            set(&mut app, &mut clock, curve, None);
        }
    }
    println!("{name}: {worn} worn of {taken}");
    assert!(worn >= least, "{name}: {worn} worn, and {least} before");
}

#[test]
fn a_flounce_on_a_border_of_a_dress_is_worn_at_rest_or_left_out() {
    borders("abito", &[11], 9);
    borders("abito-chemisier", &[], 3);
    // It weighs too much already.
    borders("abito-lungo", &[], 0);
    borders("abito-monospalla", &[], 11);
}

#[test]
fn a_flounce_on_a_border_of_a_bodice_is_worn_at_rest_or_left_out() {
    borders("camicetta", &[], 3);
    borders("corpetto-manica", &[], 7);
    borders("corpetto-manica-lunga", &[], 7);
    borders("corpetto-piega", &[], 9);
}

#[test]
fn a_flounce_on_a_border_of_a_skirt_is_worn_at_rest_or_left_out() {
    borders("gonna-guidata", &[1], 6);
    borders("gonna-piega", &[1], 6);
    borders("gonna-ruota", &[1], 6);
}

#[test]
fn a_flounce_on_a_border_of_trousers_is_worn_at_rest_or_left_out() {
    borders("pantaloni", &[1], 6);
    borders("pantaloni-patta", &[1], 3);
    borders("tuta", &[], 7);
}
