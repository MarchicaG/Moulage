//! The flounce on the garment worn (M8, `docs/plans/M8-volant.md`, T7): it starts on its line with
//! nothing crossed, a change of it leaves the pieces of the garment as they are, taken off it leaves
//! no trace, and one that cannot be worn is said. How it rests is in `flounce_rest.rs`.
#![cfg(not(target_arch = "wasm32"))]

#[path = "common/fly.rs"]
#[allow(dead_code)]
mod common;

use common::{SIZES, edit, load, settle};
use mou_core::scene::worn_flounce::{self, FLOUNCE_STEP_MAX_MM, LOAD_MOST, LOAD_WANTED};
use mou_core::scene::{DrapeInput, DrapeScene, DrapeStatus};
use mou_core::update::FlounceLeftOut;
use mou_core::{
    Closure, ClosureFrom, ClosureKind, Command, CurveId, Edit, Engine, FlounceSpec, GestureId,
};

const HEM: CurveId = CurveId(1);
const SIDE: CurveId = CurveId(14);

fn flounce(engine: &mut Engine, curve: CurveId, spec: Option<(f64, f64)>) {
    let flounce = spec.map(|(depth_mm, fullness)| FlounceSpec { depth_mm, fullness });
    let gesture = GestureId(700);
    engine.submit(Command::SetFlounce {
        curve,
        flounce,
        gesture,
    });
    engine.submit(Command::EndGesture { gesture });
    settle(engine);
}

fn wear(scene: &mut DrapeScene, engine: &Engine) {
    scene.update(&DrapeInput {
        body: &engine.scene().body,
        pattern: &engine.scene().pattern,
        on: true,
        curves_done: true,
        clock: None,
        hold: false,
    });
    assert_eq!(scene.status(), DrapeStatus::Ready);
}

/// The bytes of the garment, of what it touches and of its trim.
fn bytes(scene: &DrapeScene) -> Vec<Vec<u8>> {
    let garment = scene.garment().expect("ready");
    vec![
        garment.bytes().all().concat(),
        garment.touch_bytes().all().concat(),
        format!("{:?}", scene.trim()).into_bytes(),
        format!("{:?}", scene.closing()).into_bytes(),
    ]
}

/// Worn with its flounce: small enough, posed with nothing crossed, on the line it is sewn to.
fn check(scene: &DrapeScene, what: &str) {
    assert_eq!(scene.flounce_left_out(), None, "{what}");
    let garment = scene.garment().expect("ready");
    let (flounce, first) = scene.flounce().expect("a flounce");
    let more = garment.vertex_count() - first as usize;
    // Coarser than it could be only for what the garment weighs.
    let load = worn_flounce::load(first as usize, more);
    let step_mm = flounce.step_mm();
    assert!((15.0..=FLOUNCE_STEP_MAX_MM).contains(&step_mm));
    let coarsest = step_mm > FLOUNCE_STEP_MAX_MM - 1e-9;
    let most = if coarsest { LOAD_MOST } else { LOAD_WANTED };
    assert!(load <= most, "{what}: {load} at {step_mm} mm");
    assert!(!scene.pose_crosses(), "{what}");
    let on = garment
        .links
        .iter()
        .filter(|l| (l.a < first) != (l.b < first));
    let mut sewn = 0;
    for link in on {
        assert!(
            link.rest0 < 1e-3 && link.rest1.abs() < 1e-9,
            "{what}: {link:?}"
        );
        sewn += 1;
    }
    assert!(sewn > 10, "{what}: {sewn} pairs");
}

#[test]
fn a_flounce_starts_on_the_garment_with_nothing_crossed() {
    for (name, curve, depth_mm, fullness) in [
        ("gonna-guidata", HEM, 50.0, 1.5),
        // As the tool gives it.
        ("gonna-guidata", HEM, 80.0, 2.0),
        ("gonna-ruota", HEM, 80.0, 2.0),
        ("abito", SIDE, 80.0, 2.0),
        // It comes out of the waist.
        ("abito", SIDE, 150.0, 1.5),
        // Round a neckline and an armhole, laid down on the garment; round a waist, standing.
        ("abito", CurveId(2), 80.0, 2.0),
        ("abito", CurveId(0), 80.0, 2.0),
        ("gonna-guidata", CurveId(0), 80.0, 2.0),
        // Caught in a waist, from the bodice.
        ("abito-monospalla", CurveId(4), 50.0, 1.5),
    ] {
        for size in SIZES {
            let mut engine = load(name, size);
            flounce(&mut engine, curve, Some((depth_mm, fullness)));
            let mut scene = DrapeScene::new();
            wear(&mut scene, &engine);
            check(&scene, &format!("{name} {} {size}", curve.0));
        }
    }
}

/// In a waist that opens at a zip its two ends hang beside it.
#[test]
fn a_flounce_that_opens_at_a_zip_is_worn() {
    for size in SIZES {
        let mut engine = load("abito-monospalla", size);
        for (curve, mm) in [(CurveId(2), None), (SIDE, Some(200.0))] {
            let (from, kind) = (ClosureFrom::Start, ClosureKind::Zip);
            let closure = Some(Closure { from, mm, kind });
            edit(&mut engine, Edit::SetClosure { curve, closure });
        }
        flounce(&mut engine, CurveId(4), Some((50.0, 1.5)));
        let mut scene = DrapeScene::new();
        wear(&mut scene, &engine);
        check(&scene, &format!("the waist with a zip, {size}"));
        assert!(!scene.flounce().expect("one").0.rings().closed);
    }
}

#[test]
fn a_deeper_flounce_leaves_the_pieces_of_the_garment_as_they_are() {
    for (name, curve) in [("gonna-guidata", HEM), ("abito", SIDE)] {
        let mut engine = load(name, 44);
        flounce(&mut engine, curve, Some((50.0, 1.5)));
        let mut scene = DrapeScene::new();
        wear(&mut scene, &engine);
        let (made, posed) = (scene.builds().1, scene.poses_made());
        for depth_mm in [55.0, 60.0, 65.0] {
            let rings = scene.rings_made();
            flounce(&mut engine, curve, Some((depth_mm, 1.5)));
            wear(&mut scene, &engine);
            assert!(scene.rings_made() > rings, "{name} {depth_mm}");
            assert_eq!(
                scene.builds().1,
                made,
                "{name} {depth_mm}: a piece meshed again"
            );
            assert_eq!(
                scene.poses_made(),
                posed,
                "{name} {depth_mm}: a piece posed again"
            );
            // What it is from nothing.
            let mut fresh = DrapeScene::new();
            wear(&mut fresh, &engine);
            assert!(bytes(&scene) == bytes(&fresh), "{name} {depth_mm}");
        }
    }
}

#[test]
fn a_flounce_taken_off_leaves_no_trace() {
    for (name, curve) in [
        ("gonna-guidata", HEM),
        ("abito", SIDE),
        ("abito", CurveId(0)),
    ] {
        let mut engine = load(name, 44);
        let mut scene = DrapeScene::new();
        wear(&mut scene, &engine);
        let bare = bytes(&scene);
        flounce(&mut engine, curve, Some((50.0, 1.5)));
        wear(&mut scene, &engine);
        check(&scene, name);
        assert_ne!(bytes(&scene), bare);
        flounce(&mut engine, curve, None);
        wear(&mut scene, &engine);
        assert!(scene.flounce().is_none());
        assert!(bytes(&scene) == bare, "{name} {}", curve.0);
    }
}

#[test]
fn a_flounce_that_cannot_be_worn_is_said_and_stays_in_the_pattern() {
    for (name, size, curve, depth_mm, fullness, why) in [
        // The deepest and fullest on the widest hem.
        ("gonna-ruota", 54, HEM, 150.0, 3.0, FlounceLeftOut::TooLarge),
        // Round a wide armhole, laid over the shoulder and the side.
        (
            "abito-monospalla",
            54,
            CurveId(1),
            80.0,
            2.0,
            FlounceLeftOut::Crossing,
        ),
    ] {
        let mut engine = load(name, size);
        let mut scene = DrapeScene::new();
        wear(&mut scene, &engine);
        let bare = bytes(&scene);
        flounce(&mut engine, curve, Some((depth_mm, fullness)));
        wear(&mut scene, &engine);
        assert_eq!(scene.flounce_left_out(), Some(why), "{name}");
        assert!(scene.flounce().is_none());
        assert!(bytes(&scene) == bare, "{name}: worn as without it");
        let held = engine
            .scene()
            .pattern
            .flounces()
            .held()
            .expect("in the pattern");
        assert!((held.piece.depth_mm - depth_mm).abs() < 1e-9);
        // The engine says it, while the garment is worn.
        engine.submit(Command::SetWorn { on: true });
        settle(&mut engine);
        assert_eq!(engine.drape_view().flounce_left_out, Some(why));
        engine.submit(Command::SetWorn { on: false });
        settle(&mut engine);
        assert_eq!(engine.drape_view().flounce_left_out, None);
        // A smaller one is worn.
        if why == FlounceLeftOut::TooLarge {
            flounce(&mut engine, curve, Some((50.0, 1.5)));
            wear(&mut scene, &engine);
            check(&scene, name);
        }
    }
}
