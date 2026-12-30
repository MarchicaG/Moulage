//! The body, the cut and the fabric changed with the garment on (M4-T23; D68, D72), in the
//! frame loop on the GPU:
//!
//! - a measurement of the body dragged: while the gesture is open the garment is neither
//!   drawn nor simulated; at its end `preparing` → `falling` → `still` on the field of the
//!   new skin;
//! - Tela → Seta on the wheel skirt at rest: a new pose (D201), then `falling` → `still` where
//!   the same skirt put on in Seta ends, in as many steps; the undo and the redo too;
//! - a new size: never a frame with the garment of a body drawn on another.
//!
//! In every frame of these tests a garment drawn is the one the scene has, placed on the body
//! there is, and collides with the field of its skin (the one on the GPU).
//!
//! ```text
//! cargo test -p mou-core --release --test drape_worn_edit -- --nocapture
//! ```
//!
//! Without a GPU adapter the tests print a warning and pass, unless `MOU_REQUIRE_GPU=1` is set.
#![cfg(all(feature = "gpu", not(target_arch = "wasm32")))]
#![allow(clippy::cast_precision_loss)]

#[allow(dead_code)]
#[path = "common/drape_app.rs"]
mod drape_app;

use drape_app::{Clock, GIVE_UP, Skin, app_sized, gpu_or_skip, positions};
use glam::Vec3;
use mou_core::edit::Edit;
use mou_core::{App, Command, DrapeState, FabricPreset, GestureId, Measurement};
use mou_mesh::bvh::Bvh;
use mou_render::PhysicalSize;
use mou_sim::cpu::STEP_SECONDS;

const GONNA_PIEGA: &str = include_str!("../../../tests/golden/gonna-piega/project.json");
const GONNA_RUOTA: &str = include_str!("../../../tests/golden/gonna-ruota/project.json");

/// Four steps a frame at 60 Hz: the same rest to the step, a test four times as short.
const SPEED: f32 = 4.0;

/// How far a vertex of a garment changed to a fabric may rest from where it does on the same
/// garment put on in that fabric, mm (D201).
const SAME_MM: f32 = 0.1;
/// M4-T17, criterion 2: the widest seam pair at rest and the nearest vertex to the skin, mm.
const PAIR_MM: f32 = 1.0;
const SKIN_MM: f32 = 0.5;

/// What a frame may draw: a garment drawn is the scene's, placed on this body, with the
/// field of this skin on the GPU (D68: never an old field under a new garment, never an old
/// garment on a new body).
fn assert_coherent(app: &App, what: &str) {
    if !app.cloth_drawn() {
        return;
    }
    let scene = app.engine().scene();
    let (drape, body) = (&scene.drape, &scene.body);
    assert!(drape.garment().is_some(), "{what}: drawn, not ready");
    let cloth = app.cloth().expect("the device simulates");
    assert_eq!(
        cloth.revision(),
        Some(drape.revision()),
        "{what}: an old garment"
    );
    assert_eq!(
        drape.placed_on(),
        Some(body.revision()),
        "{what}: another body"
    );
    assert_eq!(
        drape.field_skin(),
        Some(body.skin_revision()),
        "{what}: the field of another skin"
    );
    assert_eq!(
        app.cloth_field(),
        Some(drape.field_revision()),
        "{what}: an old field on the GPU"
    );
}

/// [`Clock::until_still`] with [`assert_coherent`] in every frame.
fn until_still(app: &mut App, clock: &mut Clock, what: &str) -> Vec<DrapeState> {
    let mut seen = Vec::new();
    for _ in 0..GIVE_UP {
        clock.frame(app);
        assert_coherent(app, what);
        let state = app.engine().drape_view().state;
        if seen.last() != Some(&state) {
            seen.push(state);
        }
        if state == (DrapeState::Still {}) {
            return seen;
        }
    }
    panic!("{what}: not still after {GIVE_UP} frames: {seen:?}");
}

/// The largest and the mean distance between the same vertex in two sets, mm.
fn apart(a: &[Vec3], b: &[Vec3]) -> (f32, f32) {
    assert_eq!(a.len(), b.len());
    let (mut max, mut sum) = (0.0_f32, 0.0_f32);
    for (p, q) in a.iter().zip(b) {
        let d = p.distance(*q);
        max = max.max(d);
        sum += d;
    }
    (max, sum / a.len().max(1) as f32)
}

fn set_fabric(app: &mut App, fabric: FabricPreset, gesture: u32) {
    app.engine_mut().submit(Command::Edit {
        edit: Edit::SetFabric { fabric },
        gesture: Some(GestureId(gesture)),
    });
}

/// (a) The hips dragged with the garment on: in the gesture no step and no garment drawn;
/// released, the garment of the new body falls on the field of its skin.
#[test]
fn a_measurement_dragged_waits_for_its_end() {
    let Some(gpu) = gpu_or_skip() else {
        return;
    };
    let mut app = app_sized(gpu, GONNA_PIEGA, PhysicalSize::new(128, 128), 44);
    app.set_drape_speed(SPEED);
    let mut clock = Clock(0.0);
    app.engine_mut().submit(Command::SetWorn { on: true });
    until_still(&mut app, &mut clock, "worn");
    let field = app.engine().scene().drape.field_revision();

    let gesture = GestureId(500);
    let hips = app
        .engine()
        .document()
        .avatar
        .measurements
        .get(Measurement::Hips);
    let steps = app.cloth_steps();
    for k in 1..=20_u8 {
        app.engine_mut().submit(Command::Edit {
            edit: Edit::SetMeasurement {
                key: Measurement::Hips,
                value_mm: hips + 2.0 * f64::from(k),
            },
            gesture: Some(gesture),
        });
        clock.frame(&mut app);
        assert_coherent(&app, "in the gesture");
        assert!(!app.cloth_drawn(), "frame {k} of the gesture: drawn");
        assert_eq!(app.cloth_steps(), steps, "frame {k} of the gesture: a step");
        assert_eq!(
            app.engine().drape_view().state,
            DrapeState::Preparing {},
            "frame {k}"
        );
        assert!(
            !app.engine().garment_drawn(),
            "the pieces are shown in the gesture"
        );
        assert_eq!(
            app.engine().scene().drape.field_revision(),
            field,
            "no field in the gesture"
        );
    }
    // Held still for a while: still nothing.
    for _ in 0..10 {
        clock.frame(&mut app);
        assert!(!app.cloth_drawn() && app.cloth_steps() == steps);
    }

    app.engine_mut().submit(Command::EndGesture { gesture });
    let seen = until_still(&mut app, &mut clock, "released");
    assert_eq!(
        seen,
        [
            DrapeState::Preparing {},
            DrapeState::Falling {},
            DrapeState::Still {}
        ]
    );
    let scene = app.engine().scene();
    assert_eq!(scene.drape.field_revision(), field + 1, "one new field");
    assert_eq!(scene.drape.field_skin(), Some(scene.body.skin_revision()));
    assert_eq!(app.cloth_field(), Some(field + 1));
    assert!(!app.cloth_given_up());
}

/// The rest of the wheel skirt at 44 put on in `fabric`, and its step; `None` without a GPU.
fn put_on_in(fabric: FabricPreset) -> Option<(Vec<Vec3>, u32)> {
    let gpu = gpu_or_skip()?;
    let mut app = app_sized(gpu, GONNA_RUOTA, PhysicalSize::new(128, 128), 44);
    app.set_drape_speed(SPEED);
    set_fabric(&mut app, fabric, 1);
    app.engine_mut().submit(Command::SetWorn { on: true });
    let mut clock = Clock(0.0);
    until_still(&mut app, &mut clock, "put on");
    assert!(!app.cloth_given_up());
    Some((positions(&app), app.cloth_steps().1.expect("at rest")))
}

/// (b), (c) Tela → Seta on the wheel skirt at rest: posed again (D201), it rests where the
/// skirt put on in Seta does, no later; the undo and the redo do the same.
#[test]
fn another_fabric_ends_where_a_fall_in_it_does() {
    let (Some(tela), Some(seta)) = (put_on_in(FabricPreset::Tela), put_on_in(FabricPreset::Seta))
    else {
        return;
    };
    // The test of the test: the two fabrics rest apart.
    let (_, between) = apart(&tela.0, &seta.0);
    assert!(between > 1.0, "Tela and Seta rest {between} mm apart");

    let Some(gpu) = gpu_or_skip() else {
        return;
    };
    let mut app = app_sized(gpu, GONNA_RUOTA, PhysicalSize::new(128, 128), 44);
    app.set_drape_speed(SPEED);
    let mut clock = Clock(0.0);
    app.engine_mut().submit(Command::SetWorn { on: true });
    until_still(&mut app, &mut clock, "Tela");

    for (what, change, fabric, (fallen, steps)) in [
        (
            "Tela → Seta",
            Command::Edit {
                edit: Edit::SetFabric {
                    fabric: FabricPreset::Seta,
                },
                gesture: Some(GestureId(2)),
            },
            FabricPreset::Seta,
            &seta,
        ),
        ("the undo", Command::Undo {}, FabricPreset::Tela, &tela),
        ("the redo", Command::Redo {}, FabricPreset::Seta, &seta),
    ] {
        let revision = app.engine().scene().drape.revision();
        app.engine_mut().submit(change);
        clock.frame(&mut app);
        // While the garment is built again it is not drawn.
        let mut hidden = 0;
        while !app.cloth_drawn() {
            assert_coherent(&app, what);
            hidden += 1;
            assert!(hidden < GIVE_UP, "{what}: never drawn again");
            clock.frame(&mut app);
        }
        println!("{what}: {hidden} frames without the garment");
        let seen = until_still(&mut app, &mut clock, what);
        assert_eq!(app.engine().document().fabric, fabric, "{what}");
        assert_eq!(
            app.engine().scene().drape.revision(),
            revision + 1,
            "{what}: one new pose"
        );
        assert!(seen.contains(&DrapeState::Falling {}), "{what}: {seen:?}");
        assert!(!app.cloth_given_up(), "{what}: given up");
        let at = positions(&app);
        assert!(at.iter().all(|p| p.is_finite()), "{what}");
        let (max, mean) = apart(&at, fallen);
        let rest = app.cloth_steps().1.expect("at rest");
        println!(
            "gonna-ruota 44, {what}: at rest after {:.2} s simulated (put on in it: {:.2}); from \
             the skirt put on in it max {max:.3} mm, mean {mean:.3}",
            rest as f32 * STEP_SECONDS,
            *steps as f32 * STEP_SECONDS,
        );
        assert!(max <= SAME_MM, "{what}: {max} mm from a fall in it");
        assert!(rest <= *steps, "{what}: {rest} steps, {steps} put on in it");
        assert_at_rest(&app, &at, what);
    }

    // The fabric there is: nothing moves, nothing steps.
    let revision = app.engine().scene().drape.revision();
    let steps = app.cloth_steps();
    set_fabric(&mut app, FabricPreset::Seta, 3);
    for _ in 0..10 {
        clock.frame(&mut app);
    }
    assert_eq!(app.engine().scene().drape.revision(), revision);
    assert_eq!(app.cloth_steps(), steps);
    assert_eq!(app.engine().drape_view().state, DrapeState::Still {});
}

/// (d) Another size with the garment on: the new garment on the new skin, never a frame with
/// the old garment drawn on the new body.
#[test]
fn another_size_never_draws_the_old_garment_on_the_new_body() {
    let Some(gpu) = gpu_or_skip() else {
        return;
    };
    let mut app = app_sized(gpu, GONNA_RUOTA, PhysicalSize::new(128, 128), 44);
    app.set_drape_speed(SPEED);
    let mut clock = Clock(0.0);
    app.engine_mut().submit(Command::SetWorn { on: true });
    until_still(&mut app, &mut clock, "44");
    let scene = app.engine().scene();
    let (body, revision, field) = (
        scene.body.revision(),
        scene.drape.revision(),
        scene.drape.field_revision(),
    );

    app.engine_mut().submit(Command::ApplySize {
        size: 50,
        gesture: GestureId(600),
    });
    clock.frame(&mut app);
    assert_coherent(&app, "the frame of the size");
    assert_ne!(app.engine().scene().body.revision(), body, "a new body");
    assert!(!app.cloth_drawn(), "the old garment on the new body");
    let seen = until_still(&mut app, &mut clock, "50");
    assert_eq!(seen.last(), Some(&DrapeState::Still {}));
    assert!(
        seen.iter().all(|s| matches!(
            s,
            DrapeState::Preparing {} | DrapeState::Falling {} | DrapeState::Still {}
        )),
        "{seen:?}"
    );
    let scene = app.engine().scene();
    assert!(scene.drape.revision() > revision);
    assert!(scene.drape.field_revision() > field);
    assert_eq!(scene.drape.field_skin(), Some(scene.body.skin_revision()));
    assert!(!app.cloth_given_up());
}

/// The garment of `app` at rest at `pos` as criterion 2 asks: the seams closed, no vertex
/// nearer than [`SKIN_MM`] to the true skin (the BVH of the body, never the field).
fn assert_at_rest(app: &App, pos: &[Vec3], what: &str) {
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
    assert_eq!(pos.len(), garment.vertex_count());
    let pair = garment
        .links
        .iter()
        .zip(&garment.link_source)
        .filter(|&(_, &source)| source < pairs)
        .map(|(link, _)| pos[link.a as usize].distance(pos[link.b as usize]))
        .fold(0.0_f32, f32::max);
    let nearest = pos
        .iter()
        .filter_map(|&p| skin.signed(p))
        .fold(f32::MAX, f32::min);
    println!("{what}: widest seam pair {pair:.3} mm, nearest to the skin {nearest:.2} mm");
    assert!(pair <= PAIR_MM, "{what}: a seam open by {pair} mm");
    assert!(
        nearest >= SKIN_MM,
        "{what}: a vertex {nearest} mm from the skin"
    );
}
