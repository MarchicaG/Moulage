//! A tap on the collar of a front that is closed (M10): the collar and the buttons, one step of undo.

#[path = "common/collared.rs"]
#[allow(dead_code, reason = "shared by the tests of the collars")]
mod collared;

use collared::{NECK, centre, chip, edit, load, load_plain, put, shown, tap, undo, view};
use mou_core::scene::entry::Verdict;
use mou_core::{
    CentreKind, CollarProblem, Command, CurveId, Edit, EditLabel, Engine, GestureId,
    SewingStepKind, SewingStepView,
};

/// The waist of the jumpsuit.
const WAIST: CurveId = CurveId(4);

/// The garments of the table with a closed front that takes buttons, as they are and with a seam down it.
fn closed() -> impl Iterator<Item = (String, Engine)> {
    let whole = ["abito", "abito-lungo", "abito-volant"].into_iter();
    let whole = whole.map(|name| (name.to_owned(), load(name, 44)));
    let sewn = [
        "camicetta",
        "abito-chemisier",
        "corpetto-piega",
        "corpetto-manica",
    ];
    let sewn = sewn.into_iter().map(|name| {
        let mut engine = load(name, 44);
        for curve in [CurveId::CENTRE_FRONT, CurveId::CENTRE_BACK] {
            centre(&mut engine, curve, CentreKind::Seam);
        }
        (format!("{name}, sewn"), engine)
    });
    whole.chain(sewn)
}

#[test]
fn one_tap_puts_the_collar_and_the_buttons_and_one_undo_takes_them_away() {
    for (name, mut engine) in closed() {
        let own = chip(&mut engine, NECK).expect("a neckline");
        assert_eq!((own.adds_buttons, own.problem), (true, None), "{name}");
        let before = (engine.document().clone(), view(&engine).clone());
        let steps = engine.history().undo_steps();
        put(&mut engine);
        assert_eq!(engine.history().undo_steps(), steps + 1, "{name}");
        assert_eq!(
            engine.history().undo_label(),
            Some(EditLabel::SetCollar),
            "{name}"
        );
        let of = view(&engine);
        assert_eq!(shown(&engine).problem, None, "{name}");
        let held: Vec<_> = of.laps.iter().filter(|l| l.problem.is_none()).collect();
        assert!(!held.is_empty(), "{name}");
        assert!(
            held.iter().all(|l| (l.button_mm - 12.0).abs() < 1e-9),
            "{name}"
        );
        assert!(of.sewing.iter().any(|s| s.kind == SewingStepKind::Buttons));
        // The opening found by itself is not needed any more.
        assert!(engine.scene().pattern.openings().is_empty(), "{name}");
        let after = engine.document().clone();

        undo(&mut engine);
        assert_eq!(engine.document(), &before.0, "{name}");
        assert_eq!(view(&engine).extras, before.1.extras, "{name}");
        assert_eq!(view(&engine).laps, before.1.laps, "{name}");
        engine.submit(Command::Redo {});
        collared::settle(&mut engine);
        assert_eq!(engine.document(), &after, "{name}");
        assert_eq!(shown(&engine).problem, None, "{name}");
    }
}

/// Beside a facing too: the facing goes in the same step, and comes back with it.
#[test]
fn the_facing_goes_in_the_same_step() {
    let mut engine = load("abito", 44);
    let (curve, mm) = (NECK, Some(60.0));
    edit(&mut engine, Edit::SetFacing { curve, mm });
    let own = chip(&mut engine, NECK).expect("a neckline");
    assert_eq!((own.adds_buttons, own.problem), (true, None));
    let before = engine.document().clone();
    let steps = engine.history().undo_steps();
    put(&mut engine);
    assert_eq!(view(&engine).facings, []);
    assert_eq!(shown(&engine).problem, None);
    assert_eq!(engine.history().undo_steps(), steps + 1);
    undo(&mut engine);
    assert_eq!(engine.document(), &before);
}

/// The buttons stay without the collar; without the buttons the collar has nowhere to open, and says
/// so until they come back.
#[test]
fn a_collar_whose_buttons_go_says_that_the_front_is_closed() {
    let mut engine = load("abito", 44);
    put(&mut engine);
    tap(&mut engine, NECK, false, None);
    assert_eq!(view(&engine).laps.len(), 2, "the buttons stay");
    undo(&mut engine);
    let buttons = |engine: &mut Engine, mm| {
        let (curve, gesture) = (CurveId::CENTRE_FRONT, GestureId(8));
        engine.submit(Command::SetButtons { curve, mm, gesture });
        collared::settle(engine);
    };
    buttons(&mut engine, None);
    assert_eq!(shown(&engine).problem, Some(CollarProblem::Closed));
    let extras = &view(&engine).extras;
    assert_eq!(extras.len(), 0, "as without it");
    buttons(&mut engine, Some(15));
    assert_eq!(shown(&engine).problem, None);
    assert_eq!(collared::held(&engine).button_mm, Some(15.0));
}

/// Whether the garment can be put on.
fn worn(engine: &Engine) -> bool {
    let entry = view(engine).entry.as_ref().expect("a garment");
    entry.verdict != Verdict::No
}

/// The order of the jumpsuit with a zip down its front, tapped or offered for the collar: the waist, the two
/// stretches of the front that the zip opens, the zip, then the collar, and last the hem.
#[test]
fn the_front_zip_goes_in_after_the_waist_and_before_the_collar() {
    for offered in [false, true] {
        let mut engine = load("tuta", 44);
        let gesture = GestureId(9);
        if offered {
            let curve = NECK;
            chip(&mut engine, curve).expect("a neckline");
            engine.submit(Command::SetFrontZip { curve, gesture });
        } else {
            let (curve, on) = (CurveId::CENTRE_FRONT, true);
            centre(&mut engine, curve, CentreKind::Seam);
            engine.submit(Command::SetZip { curve, on, gesture });
        }
        collared::settle(&mut engine);
        put(&mut engine);
        assert_eq!(shown(&engine).problem, None);
        let of = view(&engine);
        let at = |what: &dyn Fn(&SewingStepView) -> bool| {
            let steps = of.sewing.iter().enumerate();
            let own: Vec<_> = steps.filter(|(_, s)| what(s)).map(|(k, _)| k).collect();
            assert!(!own.is_empty(), "{offered}");
            own
        };
        let along = |s: &SewingStepView, curve: CurveId| {
            let labels = s.label..s.label + s.count;
            let mut seams = of.seams.iter().filter(|e| labels.contains(&e.label));
            seams.any(|e| {
                let side = e.sides[0];
                let piece = of.pieces.iter().find(|p| p.id == side.piece);
                piece.is_some_and(|p| p.edges[side.edge as usize].curve == curve)
            })
        };
        let waist = at(&|s| along(s, WAIST));
        let open = at(&|s| s.opening.is_some());
        let of_kind = |kind| at(&|s: &SewingStepView| s.kind == kind);
        let (zip, collar) = (
            of_kind(SewingStepKind::Zip),
            of_kind(SewingStepKind::Collar),
        );
        assert_eq!((open.len(), zip.len(), collar.len()), (2, 1, 1));
        assert!(waist.last() < open.first(), "{offered}");
        assert!(open.last() < zip.first(), "{offered}");
        assert!(zip.last() < collar.first(), "{offered}");
        assert_eq!(of.sewing.last().map(|s| s.kind), Some(SewingStepKind::Hem));
    }
}

/// Every garment with a neckline, without the collar it may have, as it is and sewn all round, at every
/// size: a tap on the collar never
/// makes one that can be put on into one that cannot, and what the chip says before is what happens.
#[test]
fn a_tap_never_shuts_the_wearer_out() {
    for name in collared::NECKED {
        for size in collared::SIZES {
            for sewn in [false, true] {
                let mut engine = load_plain(name, size);
                if sewn {
                    for curve in [CurveId::CENTRE_FRONT, CurveId::CENTRE_BACK] {
                        centre(&mut engine, curve, CentreKind::Seam);
                    }
                }
                let of = format!("{name} {size}, sewn {sewn}");
                assert!(worn(&engine), "{of}");
                let own = chip(&mut engine, NECK).expect("a neckline");
                let before = engine.document().clone();
                put(&mut engine);
                assert!(worn(&engine), "{of}");
                let held = view(&engine).collars.iter().any(|c| c.problem.is_none());
                assert_eq!(held, own.problem.is_none(), "{of}: {own:?}");
                if !held {
                    assert_eq!(engine.document(), &before, "{of}");
                }
                let shut = own.problem == Some(CollarProblem::ShutOut);
                assert_eq!(shut, name == "tuta", "{of}: {own:?}");
            }
        }
    }
}

/// The jumpsuit: buttons stop above the crotch and nobody gets in. The zip the chip offers does let the
/// wearer in at every size, in one step of undo, and the collar goes there after it.
#[test]
fn the_jumpsuit_takes_a_zip_and_then_the_collar() {
    for size in collared::SIZES {
        let mut engine = load("tuta", size);
        let own = chip(&mut engine, NECK).expect("a neckline");
        assert_eq!(own.problem, Some(CollarProblem::ShutOut), "{size}");
        let mm = own.zip_mm.expect("a zip that lets the wearer in");
        let before = engine.document().clone();
        let steps = engine.history().undo_steps();
        let (curve, gesture) = (NECK, GestureId(9));
        engine.submit(Command::SetFrontZip { curve, gesture });
        collared::settle(&mut engine);
        assert_eq!(engine.history().undo_steps(), steps + 1, "{size}");
        let zip = engine
            .document()
            .edges
            .closures()
            .get(CurveId::CENTRE_FRONT);
        assert_eq!(zip.and_then(|z| z.mm), Some(mm), "{size}");
        assert!(worn(&engine), "{size}: {mm} mm");
        // The pattern is of every size, and so is the zip.
        engine.submit(Command::SaveDocument {});
        engine.process();
        let mut other = collared::open(engine.take_document());
        for at in collared::SIZES {
            collared::resize(&mut other, at);
            assert!(worn(&other), "{mm} mm of {size} at {at}");
        }
        let own = chip(&mut engine, NECK).expect("a neckline");
        assert_eq!((own.adds_buttons, own.problem), (false, None), "{size}");
        put(&mut engine);
        assert_eq!(shown(&engine).problem, None, "{size}");
        assert!(shown(&engine).lap_mm < 1e-9, "flush, {size}");
        assert!(worn(&engine), "{size}");
        undo(&mut engine);
        undo(&mut engine);
        assert_eq!(engine.document(), &before, "{size}");
    }
}
