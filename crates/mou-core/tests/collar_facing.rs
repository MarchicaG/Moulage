//! The collar and the facings (M10): one takes the place of the other in a step, the chip answers for
//! the neckline as if its facing were gone, and the facings of the fronts stay strips by themselves.

#[path = "common/collared.rs"]
#[allow(dead_code, reason = "shared by the tests of the collars")]
mod collared;

use collared::{NECK, chip, load, put, tap, undo, view};
use mou_core::{Edit, Engine, ExtraKind};

/// The outline of the facing of the front, mm.
fn front(engine: &Engine) -> Vec<[f32; 2]> {
    let mut all = view(engine).extras.iter();
    let own = all.find(|x| x.kind == ExtraKind::FrontFacing);
    let of = own.expect("a front").outline;
    let from = 2 * of.offset as usize;
    let xy = &engine.pattern_geometry()[from..from + 2 * of.count as usize];
    xy.as_chunks::<2>().0.to_vec()
}

#[test]
fn from_the_facing_to_the_collar_and_back_in_one_step_each() {
    let mut engine = load("camicetta", 44);
    let kinds = |engine: &Engine| (view(engine).facings.len(), view(engine).collars.len());
    let alone = front(&engine);
    let steps = engine.history().undo_steps();
    collared::edit(
        &mut engine,
        Edit::SetFacing {
            curve: NECK,
            mm: Some(60.0),
        },
    );
    // The facing of the neckline is in one piece with those of the fronts.
    assert_eq!(kinds(&engine), (1, 0));
    assert_ne!(front(&engine), alone);
    let own = chip(&mut engine, NECK).expect("beside a facing too");
    assert_eq!((own.adds_buttons, own.problem), (false, None));

    put(&mut engine);
    assert_eq!(kinds(&engine), (0, 1));
    assert_eq!(engine.history().undo_steps(), steps + 2);
    assert_eq!(front(&engine), alone, "the strip alone");
    assert_eq!(chip(&mut engine, NECK), None, "it is on the pattern");
    tap(&mut engine, NECK, false, Some(60.0));
    assert_eq!(kinds(&engine), (1, 0));
    for want in [(0, 1), (1, 0), (0, 0)] {
        undo(&mut engine);
        assert_eq!(kinds(&engine), want);
    }
    assert_eq!(front(&engine), alone);
}

/// A file with both: the collar has the neckline, and what is cut is as without the facing.
#[test]
fn a_file_with_both_has_the_collar() {
    let mut engine = load("camicetta", 44);
    put(&mut engine);
    let of = |engine: &Engine| (view(engine).extras.clone(), view(engine).sewing.clone());
    let alone = of(&engine);
    collared::edit(
        &mut engine,
        Edit::SetFacing {
            curve: NECK,
            mm: Some(60.0),
        },
    );
    assert_eq!(of(&engine), alone);
    let json = serde_json::to_string(engine.document()).expect("a document");
    let mut engine = collared::open(json);
    collared::resize(&mut engine, 44);
    assert_eq!(of(&engine), alone);
}
