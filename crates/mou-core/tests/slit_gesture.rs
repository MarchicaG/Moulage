//! The slit as the commands of the UI put, drag and take it away (M8, "Tappa spacco"): one
//! undo step each, a cancel that leaves nothing, the zip of the same line left alone.

use glam::DVec2;
use mou_core::{
    ClosureChip, ClosureFrom, ClosureProblem, Command, CurveId, Edit, EditLabel, Engine, GestureId,
    Mode, PatternTarget, PointerPhase, Slit,
};
use proptest::prelude::*;

const PIEGA: &str = include_str!("../../../tests/golden/gonna-piega/project.json");
const BACK: CurveId = CurveId::CENTRE_BACK;
const SIDE: CurveId = CurveId(4);

fn settle(engine: &mut Engine) {
    assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES);
    engine.write_update_json();
}

fn load() -> Engine {
    let mut engine = Engine::new();
    let json = PIEGA.to_owned();
    engine.submit(Command::LoadDocument { json });
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    settle(&mut engine);
    engine
}

fn slit(engine: &Engine, curve: CurveId) -> Option<Slit> {
    engine.document().edges.closures().slit(curve)
}

fn put(engine: &mut Engine, curve: CurveId, on: bool, g: u32) {
    let gesture = GestureId(g);
    engine.submit(Command::SetSlit { curve, on, gesture });
    settle(engine);
}

fn table(engine: &mut Engine, phase: PointerPhase, at: DVec2, target: PatternTarget, g: u32) {
    #[expect(clippy::cast_possible_truncation, reason = "the wire is f32")]
    let at_mm = [at.x as f32, at.y as f32];
    engine.submit(Command::PatternPointer {
        phase,
        gesture: GestureId(g),
        at_mm,
        target,
    });
    engine.process();
    engine.write_update_json();
}

/// Where the end of the slit of `curve` is on the table, which way it goes up, and what the UI
/// names it.
fn end(engine: &Engine, curve: CurveId) -> (DVec2, DVec2, PatternTarget) {
    let view = engine.scene().pattern.view();
    let mark = view
        .slit_marks
        .iter()
        .find(|m| m.slider && view.slits[m.closure as usize].curve == curve)
        .expect("an end");
    let edge = view
        .slit_edges
        .iter()
        .find(|e| (e.piece, e.edge) == (mark.piece, mark.edge))
        .expect("its edge");
    let pair = |a: [f32; 2]| DVec2::new(f64::from(a[0]), f64::from(a[1]));
    let up = edge.chain_mm[1] > edge.chain_mm[0];
    let along = pair(mark.along).normalize();
    let piece = mark.piece;
    (
        pair(mark.at_mm),
        if up { along } else { -along },
        PatternTarget::Slit { piece, curve },
    )
}

fn pull(engine: &mut Engine, curve: CurveId, by: f64, up: PointerPhase, g: u32) {
    let (at, dir, to) = end(engine, curve);
    table(engine, PointerPhase::Down, at, to, g);
    for i in 1..=6 {
        let at = at + dir * by * f64::from(i) / 6.0;
        table(engine, PointerPhase::Move, at, to, g);
    }
    table(engine, up, at + dir * by, to, g);
    settle(engine);
}

fn tap(engine: &mut Engine, curve: CurveId, g: u32) {
    let (at, _, to) = end(engine, curve);
    table(engine, PointerPhase::Down, at, to, g);
    table(engine, PointerPhase::Up, at, to, g);
}

fn select(engine: &mut Engine, curve: CurveId) {
    let view = engine.scene().pattern.view();
    let mut pieces = view.pieces.iter();
    let piece = pieces.find(|p| p.edges.iter().any(|e| e.curve == curve));
    let piece = piece.expect("an edge along the line").id;
    let to = PatternTarget::Edge { piece, curve };
    table(engine, PointerPhase::Down, DVec2::ZERO, to, 900);
    table(engine, PointerPhase::Up, DVec2::ZERO, to, 900);
    settle(engine);
}

fn chip(engine: &Engine) -> ClosureChip {
    engine.interaction().slit.expect("the chip")
}

fn undo(engine: &mut Engine) {
    engine.submit(Command::Undo {});
    settle(engine);
}

#[test]
fn the_chip_puts_a_slit_and_takes_it_away() {
    let mut engine = load();
    assert_eq!(engine.interaction().slit, None, "nothing selected");
    for (k, curve) in (0..).zip([BACK, SIDE]) {
        select(&mut engine, curve);
        let offer = chip(&engine);
        assert_eq!((offer.curve, offer.on, offer.label_cm), (curve, false, 20));
        assert_eq!(offer.problem, None);
        let steps = engine.history().undo_steps();
        put(&mut engine, curve, true, 10 + 3 * k);
        let from = ClosureFrom::End;
        assert_eq!(slit(&engine, curve), Some(Slit { from, mm: 200.0 }));
        let now = chip(&engine);
        assert!(now.on && now.label_cm == 20 && !now.whole);
        put(&mut engine, curve, true, 11 + 3 * k);
        assert_eq!(engine.history().undo_steps(), steps + 1, "once is enough");
        assert_eq!(engine.history().undo_label(), Some(EditLabel::SetSlit));
        put(&mut engine, curve, false, 12 + 3 * k);
        assert_eq!(slit(&engine, curve), None);
        assert_eq!(chip(&engine), offer);
    }
    // Nor is a hem with a waistband: the chip says so before the tap, which writes nothing.
    let band = |engine: &mut Engine, mm| {
        let curve = CurveId(1);
        engine.submit(Command::Edit {
            edit: Edit::SetBand { curve, mm },
            gesture: None,
        });
        settle(engine);
    };
    select(&mut engine, BACK);
    let offer = chip(&engine);
    band(&mut engine, Some(40.0));
    assert_eq!(chip(&engine).problem, Some(ClosureProblem::Band));
    let steps = engine.history().undo_steps();
    put(&mut engine, BACK, true, 40);
    assert_eq!(slit(&engine, BACK), None);
    assert_eq!(engine.history().undo_steps(), steps);
    band(&mut engine, None);
    assert_eq!(chip(&engine), offer);
    // A dart is no place for one; a line that is not there is an error.
    let steps = engine.history().undo_steps();
    put(&mut engine, CurveId(77), true, 50);
    assert_eq!(engine.history().undo_steps(), steps);
}

#[test]
fn the_end_is_dragged_in_steps_up_to_the_zip() {
    let mut engine = load();
    engine.submit(Command::SetZip {
        curve: BACK,
        on: true,
        gesture: GestureId(5),
    });
    put(&mut engine, BACK, true, 10);
    let zip = engine.document().edges.closures().get(BACK);
    assert!(zip.is_some());
    let kept = engine.document().clone();
    let steps = engine.history().undo_steps();
    pull(&mut engine, BACK, 63.0, PointerPhase::Up, 11);
    assert_eq!(slit(&engine, BACK).map(|s| s.mm), Some(260.0));
    assert_eq!(engine.history().undo_steps(), steps + 1);
    undo(&mut engine);
    assert_eq!(engine.document(), &kept);
    pull(&mut engine, BACK, -500.0, PointerPhase::Up, 12);
    assert_eq!(slit(&engine, BACK).map(|s| s.mm), Some(10.0));
    undo(&mut engine);
    // Held 20 mm under the zip, whole steps; the chip says so while it is held.
    let (at, dir, to) = end(&engine, BACK);
    table(&mut engine, PointerPhase::Down, at, to, 13);
    table(&mut engine, PointerPhase::Move, at + dir * 900.0, to, 13);
    settle(&mut engine);
    assert_eq!(chip(&engine).held, Some(ClosureProblem::NoRoom));
    table(&mut engine, PointerPhase::Up, at + dir * 900.0, to, 13);
    settle(&mut engine);
    let c = engine.scene().pattern.slits().closures[0];
    assert!(c.note.is_none() && c.seam_mm - c.span[1] < 10.0, "{c:?}");
    assert_eq!(chip(&engine).held, None);
    undo(&mut engine);
    pull(&mut engine, BACK, 90.0, PointerPhase::Cancel, 14);
    assert_eq!(engine.document(), &kept);
    // Two taps take the slit away, and leave the zip.
    tap(&mut engine, BACK, 15);
    assert_eq!(engine.document(), &kept);
    tap(&mut engine, BACK, 16);
    settle(&mut engine);
    assert_eq!(slit(&engine, BACK), None);
    assert_eq!(engine.document().edges.closures().get(BACK), zip);
}

#[derive(Clone, Copy, Debug)]
enum Step {
    Put(bool),
    Zip,
    Pull(bool, f64, bool),
    Undo,
    Redo,
}

fn step() -> impl Strategy<Value = Step> {
    prop_oneof![
        3 => any::<bool>().prop_map(Step::Put),
        1 => Just(Step::Zip),
        4 => (any::<bool>(), -300.0..500.0_f64, any::<bool>())
            .prop_map(|(k, by, cancel)| Step::Pull(k, by, cancel)),
        1 => Just(Step::Undo),
        1 => Just(Step::Redo),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 24, ..ProptestConfig::default() })]

    /// Any sequence of gestures: each is at most one step, the undo of all of them gives the
    /// first document and the redo the last.
    #[test]
    fn undo_and_redo_of_any_gestures(steps in prop::collection::vec(step(), 1..8)) {
        let mut engine = load();
        let first = engine.document().clone();
        let start = engine.history().undo_steps();
        let curve = |side: bool| if side { SIDE } else { BACK };
        for (g, step) in (100..).zip(steps) {
            let before = engine.history().undo_steps();
            let old = engine.document().clone();
            match step {
                Step::Put(side) => {
                    let on = slit(&engine, curve(side)).is_none();
                    put(&mut engine, curve(side), on, g);
                }
                Step::Zip => {
                    let on = engine.document().edges.closures().get(BACK).is_none();
                    engine.submit(Command::SetZip { curve: BACK, on, gesture: GestureId(g) });
                    settle(&mut engine);
                }
                Step::Pull(side, by, cancel) => {
                    let set = engine.scene().pattern.slits();
                    let shown = |m: &mou_core::scene::ClosureMark| {
                        m.slider && set.closures[m.closure as usize].curve == curve(side)
                    };
                    if !set.marks.iter().any(shown) {
                        continue;
                    }
                    let end = if cancel { PointerPhase::Cancel } else { PointerPhase::Up };
                    pull(&mut engine, curve(side), by, end, g);
                    if cancel {
                        prop_assert_eq!(engine.document(), &old);
                    }
                    let mm = slit(&engine, curve(side)).expect("still there").mm;
                    prop_assert!(mm >= 10.0 && mm % 10.0 == 0.0);
                }
                Step::Undo => {
                    if before > start {
                        undo(&mut engine);
                    }
                    continue;
                }
                Step::Redo => {
                    engine.submit(Command::Redo {});
                    settle(&mut engine);
                    continue;
                }
            }
            prop_assert!(engine.history().undo_steps() <= before + 1);
            prop_assert!(engine.history().verify(engine.document()));
        }
        let last = engine.document().clone();
        let done = engine.history().undo_steps();
        while engine.history().undo_steps() > start {
            undo(&mut engine);
        }
        prop_assert_eq!(engine.document(), &first);
        while engine.history().undo_steps() < done {
            engine.submit(Command::Redo {});
            settle(&mut engine);
        }
        prop_assert_eq!(engine.document(), &last);
    }
}
