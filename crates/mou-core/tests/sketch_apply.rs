//! The garment of an accepted sketch on the scene shown (M6-T06, `Engine::sketch_document`,
//! `EditLabel::DrawGarment`).
//!
//! - applying an accepted sketch gives what a fresh engine with the same body and the edits of
//!   its plan gives: the document and the views (lines, pieces, table), whatever the
//!   document before (proptest);
//! - after "Tieni" (`endGesture`) the garment is the user's: a node moves and the pieces follow;
//! - one undo brings back the document before, exactly, and the redo puts the garment back;
//! - "Scarta" (`cancelGesture`) leaves the history as it was, with nothing to redo;
//! - a second sketch accepted while the garment of the first is shown takes its place: one
//!   step in the history, the one of the second;
//! - while the pen draws the garment waits for its end, and is checked again if the measures
//!   moved meanwhile;
//! - `cancelGesture` withdraws a sketch not yet shown, and discards one shown after edits of
//!   the user on it (review M6-a-1 M2, M4);
//! - the same sketch on a document already its garment makes no step and leaves nothing to
//!   discard (review M6-a-2 M7); "Scarta" waits for the pen (m10); the view says what can
//!   be discarded whatever the state of the last sketch, and `shown` follows undo (m11).

#[allow(dead_code)]
#[path = "../examples/make_sketches.rs"]
mod make_sketches;

use make_sketches::make_golden::{apply_size, engine_at_golden_size};
use make_sketches::{SKETCHES, sketches_dir};
use mou_core::update::SketchState;
use mou_core::{
    Command, Document, Edit, EditLabel, Engine, GestureId, LandmarkKey, Measurement, Mode,
    PointerDevice, PointerPhase, PointerRole, SETTLE_MAX_UPDATES,
};
use proptest::prelude::*;

const DEFAULT_CASES: u32 = 6;

fn cases() -> u32 {
    std::env::var("PROPTEST_CASES")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(DEFAULT_CASES)
}

fn read(path: &std::path::Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn sketch(name: &str) -> String {
    read(&sketches_dir().join(format!("{name}.json")))
}

fn golden_project(name: &str) -> String {
    read(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(format!("../../tests/golden/{name}/project.json")),
    )
}

fn settle(engine: &mut Engine) {
    assert!(engine.settle() < SETTLE_MAX_UPDATES, "the engine settles");
}

/// `json` drawn in `gesture` on `engine` and checked all at once (no clock): accepted, and
/// its garment shown.
fn draw(engine: &mut Engine, json: &str, gesture: u32) {
    engine.submit(Command::DrawSketch {
        json: json.into(),
        gesture: GestureId(gesture),
    });
    settle(engine);
    let view = engine.sketch_view();
    assert_eq!(
        view.state,
        SketchState::Accepted,
        "the sketch is accepted: {:?}",
        view.problems
    );
}

/// The document the sketch accepted last draws on the body of `before`.
fn drawn(engine: &Engine, before: &Document) -> Document {
    let (_, plan, _) = engine.sketch_accepted().expect("an accepted sketch");
    Engine::sketch_document(before, plan).expect("the plan applies")
}

/// What the history says of itself, to compare before and after.
#[derive(Debug, PartialEq)]
struct HistoryState {
    step: u32,
    loaded: u32,
    undo_steps: usize,
    redo_steps: usize,
    undo_label: Option<EditLabel>,
    redo_label: Option<EditLabel>,
}

fn history(engine: &Engine) -> HistoryState {
    let h = engine.history();
    HistoryState {
        step: h.step(),
        loaded: h.loaded(),
        undo_steps: h.undo_steps(),
        redo_steps: h.redo_steps(),
        undo_label: h.undo_label(),
        redo_label: h.redo_label(),
    }
}

/// A user's engine at `size`, with the reference garment `prior` opened on it (or a new
/// document), in the table.
fn user_engine(size: u32, prior: Option<&str>) -> Engine {
    let mut engine = Engine::new();
    apply_size(&mut engine, size, 1);
    if let Some(name) = prior {
        engine.submit(Command::OpenExample {
            json: golden_project(name),
        });
    }
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    settle(&mut engine);
    engine
}

/// A fresh engine at `size` with the fabric of `doc`, the edits of the plan of the sketch
/// accepted on `engine` applied one by one, settled.
fn fresh_with_plan(engine: &Engine, size: u32) -> Engine {
    let (_, plan, _) = engine.sketch_accepted().expect("an accepted sketch");
    let mut fresh = Engine::new();
    apply_size(&mut fresh, size, 1);
    fresh.submit(Command::Edit {
        edit: Edit::SetFabric {
            fabric: engine.document().fabric,
        },
        gesture: None,
    });
    fresh.process();
    for edit in &plan.edits {
        let label = edit.label();
        fresh
            .apply_line_edit(edit.clone(), None, label)
            .expect("an edit of the plan");
    }
    fresh.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    settle(&mut fresh);
    fresh
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(cases()))]

    /// The garment shown is the one of a fresh engine with the same edits: same document, same
    /// lines, pieces and table, whatever the document and the size before.
    #[test]
    fn the_garment_is_that_of_a_fresh_engine(
        which in 0..SKETCHES.len(),
        size in prop::sample::select(vec![38u32, 44, 54]),
        prior in prop::sample::select(vec![None, Some("gonna"), Some("abito")]),
        keep in any::<bool>(),
    ) {
        let mut engine = user_engine(size, prior);
        let before = engine.document().clone();
        draw(&mut engine, &sketch(SKETCHES[which]), 7);
        if keep {
            engine.submit(Command::EndGesture { gesture: GestureId(7) });
            settle(&mut engine);
        }
        let expected = drawn(&engine, &before);
        prop_assert_eq!(engine.document(), &expected, "{}: the document", SKETCHES[which]);
        prop_assert_eq!(engine.document().avatar, before.avatar, "the body is kept");
        prop_assert_eq!(engine.history().undo_label(), Some(EditLabel::DrawGarment));
        let fresh = fresh_with_plan(&engine, size);
        prop_assert_eq!(fresh.document(), engine.document());
        prop_assert_eq!(fresh.lines_view(), engine.lines_view(), "the lines");
        prop_assert_eq!(fresh.pieces_view(), engine.pieces_view(), "the pieces");
        // The revision of the geometry of the table counts the changes each engine saw.
        let table = |e: &Engine| mou_core::update::PatternView {
            revision: 0,
            ..e.scene().pattern.view().clone()
        };
        prop_assert_eq!(table(&fresh), table(&engine), "the table");
        prop_assert_eq!(
            fresh.scene().pattern.geometry(),
            engine.scene().pattern.geometry(),
            "the geometry of the table"
        );
    }
}

/// After "Tieni" the garment is the user's: the tip of the dart of the skirt moves up and the
/// back piece follows, on the body and on the table; that is a step of its own.
#[test]
fn after_keep_a_node_moves_and_the_pieces_follow() {
    let mut engine = engine_at_golden_size();
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    settle(&mut engine);
    draw(&mut engine, &sketch("gonna"), 3);
    engine.submit(Command::EndGesture {
        gesture: GestureId(3),
    });
    settle(&mut engine);
    let kept = history(&engine);
    let pieces = engine.pieces_view().clone();
    let table = engine.scene().pattern.view().clone();
    let (_, plan, _) = engine.sketch_accepted().expect("accepted");
    // The tip of the dart: the end of its line that no other line has.
    let lines_doc = &engine.document().lines;
    let dart = lines_doc.curve(plan.darts[0]).expect("the dart");
    let tip = [dart.nodes[0], dart.nodes[dart.nodes.len() - 1]]
        .into_iter()
        .find(|&n| {
            plan.lines
                .iter()
                .all(|&c| lines_doc.curve(c).is_some_and(|c| !c.nodes.contains(&n)))
        })
        .expect("the tip of the dart is a node of its own");
    let at = engine.document().lines.node(tip).expect("the node");
    let body = &engine.scene().body;
    let p = body
        .surface_point(at)
        .expect("on the body")
        .position(body.surface().topo, body.surface().pos);
    // 25 mm higher, seen from the axis of the torso.
    let origin = glam::Vec3A::new(0.0, p.y + 25.0, 0.0);
    let dir = glam::Vec3A::new(p.x, 0.0, p.z).normalize();
    let hit = body
        .raycast(&mou_math::Ray::new(origin, dir), f32::INFINITY)
        .expect("the ray hits the torso");
    let up = mou_core::scene::anchor(hit.point);
    engine
        .apply_line_edit(
            Edit::MoveNode { id: tip, at: up },
            Some(GestureId(4)),
            EditLabel::MoveNode,
        )
        .expect("a valid move");
    engine.submit(Command::EndGesture {
        gesture: GestureId(4),
    });
    settle(&mut engine);
    assert_eq!(
        engine.document().lines.node(tip),
        Some(up),
        "the node moved"
    );
    assert_eq!(engine.history().undo_label(), Some(EditLabel::MoveNode));
    assert_eq!(engine.history().undo_steps(), kept.undo_steps + 1);
    let after = engine.pieces_view();
    assert_eq!(after.pieces.len(), pieces.pieces.len(), "the same pieces");
    assert!(
        after
            .pieces
            .iter()
            .all(|p| p.status == mou_core::PieceStatus::Ok),
        "{:?}",
        after.pieces
    );
    assert_ne!(after, &pieces, "the pieces follow on the body");
    assert_ne!(
        engine.scene().pattern.view(),
        &table,
        "the pieces follow on the table"
    );
}

/// One undo after "Tieni" brings back the document before, exactly; redo puts the garment
/// back.
#[test]
fn one_undo_restores_the_document_before() {
    let mut engine = user_engine(44, Some("abito"));
    // A step of the user before the sketch.
    engine.submit(Command::Edit {
        edit: Edit::SetEase { mm: 10.0 },
        gesture: Some(GestureId(1)),
    });
    engine.submit(Command::EndGesture {
        gesture: GestureId(1),
    });
    settle(&mut engine);
    let before = engine.document().clone();
    let state = history(&engine);
    draw(&mut engine, &sketch("corpetto"), 2);
    engine.submit(Command::EndGesture {
        gesture: GestureId(2),
    });
    settle(&mut engine);
    let garment = engine.document().clone();
    assert_ne!(garment, before);
    let shown = history(&engine);
    assert_eq!(shown.undo_steps, state.undo_steps + 1, "one step");
    assert_eq!(shown.undo_label, Some(EditLabel::DrawGarment));
    assert_eq!(
        shown.loaded, shown.step,
        "a garment of its own, like an example"
    );
    engine.submit(Command::Undo {});
    settle(&mut engine);
    assert_eq!(*engine.document(), before, "the document before, exactly");
    let undone = history(&engine);
    assert_eq!(
        (
            undone.step,
            undone.loaded,
            undone.undo_steps,
            undone.undo_label
        ),
        (state.step, state.loaded, state.undo_steps, state.undo_label)
    );
    assert_eq!(undone.redo_label, Some(EditLabel::DrawGarment));
    engine.submit(Command::Redo {});
    settle(&mut engine);
    assert_eq!(*engine.document(), garment, "redo puts it back");
    assert_eq!(history(&engine), shown);
}

/// "Scarta" leaves the history as it was before the sketch, with nothing to redo, and the
/// same sketch is not put again.
#[test]
fn cancel_leaves_the_history_as_before() {
    let mut engine = user_engine(44, Some("gonna"));
    let before = engine.document().clone();
    let state = history(&engine);
    let pieces = engine.pieces_view().clone();
    draw(&mut engine, &sketch("abito"), 5);
    assert_ne!(*engine.document(), before, "the garment is shown");
    assert_eq!(engine.sketch_preview(), Some(GestureId(5)));
    engine.submit(Command::CancelGesture {
        gesture: GestureId(5),
    });
    settle(&mut engine);
    assert_eq!(*engine.document(), before);
    assert_eq!(history(&engine), state);
    assert!(!engine.history().can_redo(), "nothing to redo");
    assert_eq!(engine.sketch_preview(), None);
    assert_eq!(engine.pieces_view(), &pieces, "the pieces of before");
    // A later update does not put it again.
    engine.submit(Command::HoverEnd {});
    settle(&mut engine);
    assert_eq!(*engine.document(), before);
}

/// A second sketch accepted while the garment of the first is shown takes its place: one
/// step, the second's, and its undo the document before the first. The same with the same
/// gesture.
#[test]
fn a_second_sketch_replaces_the_garment_shown() {
    for second_gesture in [8, 9] {
        let mut engine = user_engine(44, None);
        let before = engine.document().clone();
        let state = history(&engine);
        draw(&mut engine, &sketch("gonna"), 8);
        draw(&mut engine, &sketch("corpetto"), second_gesture);
        assert_eq!(*engine.document(), drawn(&engine, &before), "the second");
        assert_eq!(engine.sketch_preview(), Some(GestureId(second_gesture)));
        assert_eq!(engine.history().undo_steps(), state.undo_steps + 1);
        engine.submit(Command::EndGesture {
            gesture: GestureId(second_gesture),
        });
        engine.submit(Command::Undo {});
        settle(&mut engine);
        assert_eq!(*engine.document(), before);
        assert_eq!(engine.history().undo_steps(), state.undo_steps);
    }
}

/// A garment kept stays when another sketch is accepted: the second is a step above it.
#[test]
fn a_kept_garment_is_not_replaced() {
    let mut engine = user_engine(44, None);
    let state = history(&engine);
    draw(&mut engine, &sketch("gonna"), 8);
    engine.submit(Command::EndGesture {
        gesture: GestureId(8),
    });
    settle(&mut engine);
    let skirt = engine.document().clone();
    draw(&mut engine, &sketch("corpetto"), 9);
    assert_eq!(engine.history().undo_steps(), state.undo_steps + 2);
    engine.submit(Command::CancelGesture {
        gesture: GestureId(9),
    });
    settle(&mut engine);
    assert_eq!(*engine.document(), skirt, "the kept skirt");
}

/// The pen of gesture 20 drawing on the body of `engine` (lines mode), from the front of the
/// waist halfway to its left side: the `Command::Pointer` of its up, at the side.
fn pen_drawing(engine: &mut Engine) -> Command {
    let [down, mid, up] = pen_strokes(engine);
    engine.submit(down);
    engine.process();
    engine.submit(mid);
    engine.process();
    up
}

/// The `down`, a `move` and the `up` of the pen of gesture 20 on the body of `engine` (in
/// the lines mode, set here), from the front of the waist halfway to its left side.
fn pen_strokes(engine: &mut Engine) -> [Command; 3] {
    engine.submit(Command::SetMode { mode: Mode::Lines });
    settle(engine);
    let px = |engine: &Engine, key| {
        let camera = engine.camera();
        let viewport = engine.viewport();
        let view_proj = camera.proj(viewport.aspect()) * camera.view();
        mou_math::project_to_px(
            view_proj,
            engine.scene().body.landmark(key).into(),
            viewport.size_css(),
        )
        .expect("in front of the camera")
        .0
    };
    let from = px(engine, LandmarkKey::WaistFront);
    let to = px(engine, LandmarkKey::WaistSideL);
    let pointer = |phase, at: glam::Vec2| Command::Pointer {
        phase,
        x_px: at.x,
        y_px: at.y,
        role: PointerRole::Tool,
        device: PointerDevice::Pen,
        gesture: GestureId(20),
    };
    [
        pointer(PointerPhase::Down, from),
        pointer(PointerPhase::Move, from.lerp(to, 0.5)),
        pointer(PointerPhase::Up, to),
    ]
}

/// The skirt sketched in gesture 21 on `engine`, checked one update at a time until it is
/// accepted (the pen of [`pen_drawing`] keeps it from being shown).
fn accept_while_drawing(engine: &mut Engine) {
    engine.submit(Command::DrawSketch {
        json: sketch("gonna").into(),
        gesture: GestureId(21),
    });
    for _ in 0..SETTLE_MAX_UPDATES {
        engine.process();
        if engine.sketch_view().state != SketchState::Checking {
            break;
        }
    }
    assert_eq!(engine.sketch_view().state, SketchState::Accepted);
}

/// While the pen draws on the body the garment waits for the end of its gesture.
#[test]
fn the_garment_waits_for_the_pen() {
    let mut engine = engine_at_golden_size();
    let up = pen_drawing(&mut engine);
    let drawing = engine.document().clone();
    accept_while_drawing(&mut engine);
    engine.process();
    assert_eq!(*engine.document(), drawing, "the pen still draws");
    let view = engine.sketch_view();
    assert!(!view.shown && !view.discardable, "waiting: {view:?}");
    engine.submit(up);
    settle(&mut engine);
    assert_eq!(engine.sketch_preview(), Some(GestureId(21)));
    assert_eq!(engine.history().undo_label(), Some(EditLabel::DrawGarment));
    let view = engine.sketch_view();
    assert!(view.shown && view.discardable, "shown: {view:?}");
}

/// Review M6-a-1 m5: the measures change while the accepted garment waits for the pen. The
/// sketch is checked again on the new body before its garment is shown: the garment is the
/// one of a plan made on the body it is drawn on.
#[test]
fn a_garment_waiting_is_checked_again_on_new_measures() {
    let mut engine = engine_at_golden_size();
    let up = pen_drawing(&mut engine);
    accept_while_drawing(&mut engine);
    let waist = engine
        .document()
        .avatar
        .measurements
        .get(Measurement::Waist)
        + 30.0;
    engine.submit(up);
    engine.submit(Command::Edit {
        edit: Edit::SetMeasurement {
            key: Measurement::Waist,
            value_mm: waist,
        },
        gesture: None,
    });
    engine.process();
    assert_eq!(
        engine.sketch_view().state,
        SketchState::Checking,
        "checked again"
    );
    assert_ne!(
        engine.history().undo_label(),
        Some(EditLabel::DrawGarment),
        "nothing shown before the check"
    );
    let before = engine.document().clone();
    settle(&mut engine);
    assert_eq!(engine.sketch_view().state, SketchState::Accepted);
    assert!(engine.sketch_view().shown);
    assert_eq!(engine.history().undo_label(), Some(EditLabel::DrawGarment));
    assert_eq!(*engine.document(), drawn(&engine, &before));
    // The garment of the same sketch on an engine at the new measures from the start.
    let mut reference = engine_at_golden_size();
    reference.submit(Command::Edit {
        edit: Edit::SetMeasurement {
            key: Measurement::Waist,
            value_mm: waist,
        },
        gesture: None,
    });
    settle(&mut reference);
    draw(&mut reference, &sketch("gonna"), 21);
    assert_eq!(
        engine.document(),
        reference.document(),
        "the garment of the new body"
    );
}

/// Review M6-a-1 M2: `cancelGesture` withdraws a sketch being checked. With the clock of the
/// frame loop, two frames into the check of the one-shoulder dress (gesture 90), the cancel,
/// then the skirt opened: the skirt stays, no block is left open, no garment comes later.
/// The same for a sketch accepted and waiting for the pen.
#[test]
fn cancel_withdraws_a_sketch_not_yet_shown() {
    let skirt = user_engine(44, Some("gonna")).document().clone();
    let mut engine = user_engine(44, None);
    engine.set_clock(Some(now_ms));
    engine.submit(Command::DrawSketch {
        json: sketch("abito-monospalla").into(),
        gesture: GestureId(90),
    });
    engine.process();
    engine.process();
    assert_eq!(engine.sketch_view().state, SketchState::Checking);
    engine.submit(Command::CancelGesture {
        gesture: GestureId(90),
    });
    engine.submit(Command::OpenExample {
        json: golden_project("gonna"),
    });
    settle(&mut engine);
    for _ in 0..20 {
        engine.process();
    }
    assert_eq!(*engine.document(), skirt, "the skirt");
    assert_eq!(engine.history().open_gesture(), None, "no block open");
    assert_eq!(engine.history().undo_label(), Some(EditLabel::LoadDocument));
    assert_eq!(engine.sketch_view().state, SketchState::Idle);
    assert_eq!(engine.sketch_preview(), None);

    // Accepted, waiting for the pen.
    let mut engine = engine_at_golden_size();
    let up = pen_drawing(&mut engine);
    accept_while_drawing(&mut engine);
    engine.submit(Command::CancelGesture {
        gesture: GestureId(21),
    });
    engine.submit(up);
    settle(&mut engine);
    assert_ne!(engine.history().undo_label(), Some(EditLabel::DrawGarment));
    assert_eq!(engine.sketch_view().state, SketchState::Idle);
    assert!(!engine.sketch_view().shown);
}

/// Review M6-a-1 M4: "Scarta" works after edits of the user on the garment shown. The ease
/// set in gesture 7 and ended, then `cancelGesture` of the sketch: the document and the
/// history of before, nothing to redo. The view says when the garment can be discarded:
/// not once kept, not once undone, again after a redo.
#[test]
fn discard_after_edits_on_the_garment() {
    let mut engine = user_engine(44, Some("gonna"));
    let before = engine.document().clone();
    let state = history(&engine);
    draw(&mut engine, &sketch("abito"), 90);
    let view = engine.sketch_view();
    assert!(view.shown && view.discardable, "{view:?}");
    engine.submit(Command::Edit {
        edit: Edit::SetEase { mm: 10.0 },
        gesture: Some(GestureId(7)),
    });
    engine.submit(Command::EndGesture {
        gesture: GestureId(7),
    });
    settle(&mut engine);
    assert_eq!(engine.history().undo_label(), Some(EditLabel::SetEase));
    assert!(
        engine.sketch_view().discardable,
        "edits keep it discardable"
    );
    // Undone, it is not shown: nothing to discard; a redo brings it back.
    engine.submit(Command::Undo {});
    engine.submit(Command::Undo {});
    settle(&mut engine);
    assert!(!engine.sketch_view().discardable);
    assert_eq!(engine.sketch_preview(), None);
    engine.submit(Command::Redo {});
    engine.submit(Command::Redo {});
    settle(&mut engine);
    assert!(engine.sketch_view().discardable);
    engine.submit(Command::CancelGesture {
        gesture: GestureId(90),
    });
    settle(&mut engine);
    assert_eq!(*engine.document(), before, "the document before");
    assert_eq!(history(&engine), state, "the history before");
    assert!(!engine.history().can_redo(), "nothing to redo");
    assert_eq!(engine.sketch_preview(), None);
    let view = engine.sketch_view();
    assert!(!view.shown && !view.discardable, "{view:?}");

    // Kept, then an edit: "Scarta" no longer takes it.
    draw(&mut engine, &sketch("abito"), 91);
    engine.submit(Command::EndGesture {
        gesture: GestureId(91),
    });
    engine.submit(Command::Edit {
        edit: Edit::SetEase { mm: 10.0 },
        gesture: None,
    });
    settle(&mut engine);
    let view = engine.sketch_view();
    assert!(view.shown && !view.discardable, "kept: {view:?}");
    let kept = engine.document().clone();
    engine.submit(Command::CancelGesture {
        gesture: GestureId(91),
    });
    settle(&mut engine);
    assert_eq!(*engine.document(), kept);
}

fn now_ms() -> f64 {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    START
        .get_or_init(std::time::Instant::now)
        .elapsed()
        .as_secs_f64()
        * 1000.0
}

/// With the clock of the frame loop the garment arrives over several updates, in slices, and
/// comes to the same scene as all at once.
#[test]
fn the_garment_arrives_in_slices_to_the_same_scene() {
    let json = sketch("abito-monospalla");
    let mut whole = user_engine(44, None);
    draw(&mut whole, &json, 1);
    let mut framed = user_engine(44, None);
    framed.set_clock(Some(now_ms));
    framed.submit(Command::DrawSketch {
        json: json.as_str().into(),
        gesture: GestureId(1),
    });
    let mut updates = 0;
    loop {
        framed.process();
        updates += 1;
        assert!(updates < 20_000, "the garment never arrives");
        if framed.sketch_view().state != SketchState::Checking && !framed.garment_arriving() {
            break;
        }
    }
    assert_eq!(framed.sketch_preview(), Some(GestureId(1)));
    assert_eq!(framed.document(), whole.document());
    assert_eq!(framed.lines_view(), whole.lines_view());
    assert_eq!(framed.pieces_view(), whole.pieces_view());
    let table = |e: &Engine| mou_core::update::PatternView {
        revision: 0,
        ..e.scene().pattern.view().clone()
    };
    assert_eq!(table(&framed), table(&whole));
    assert_eq!(
        framed.scene().pattern.geometry(),
        whole.scene().pattern.geometry()
    );
}

/// The engine of the user after `json` drawn in gesture 1, kept, and the same sketch drawn
/// again in gesture 2: nothing changes the second time (the document is already its garment).
fn same_sketch_twice(json: &str) -> Engine {
    let mut engine = user_engine(44, None);
    draw(&mut engine, json, 1);
    engine.submit(Command::EndGesture {
        gesture: GestureId(1),
    });
    settle(&mut engine);
    let kept = engine.document().clone();
    let state = history(&engine);
    draw(&mut engine, json, 2);
    assert_eq!(*engine.document(), kept, "the same garment");
    assert_eq!(history(&engine), state, "no step");
    no_preview(&engine);
    engine
}

/// The garment of the attempt is shown and nothing can be discarded: what a sketch whose
/// garment is the document already leaves (review M6-a-2 M7).
fn no_preview(engine: &Engine) {
    assert_eq!(engine.sketch_preview(), None);
    assert!(!engine.garment_arriving(), "nothing arrives");
    let view = engine.sketch_view();
    assert!(view.shown && !view.discardable, "{view:?}");
    assert_eq!(view.preview_gesture, None);
}

/// The ease of the user set in its own gesture.
fn retouch(engine: &mut Engine) {
    engine.submit(Command::Edit {
        edit: Edit::SetEase { mm: 12.0 },
        gesture: Some(GestureId(7)),
    });
    engine.submit(Command::EndGesture {
        gesture: GestureId(7),
    });
    settle(engine);
}

/// Review M6-a-2 M7: the same sketch after "Tieni" makes no step; its `cancelGesture` after
/// an edit of the user leaves the kept garment and the edit.
#[test]
fn the_same_sketch_after_keep_is_not_discarded() {
    let mut engine = same_sketch_twice(&sketch("abito-monospalla"));
    retouch(&mut engine);
    let edited = engine.document().clone();
    let state = history(&engine);
    engine.submit(Command::CancelGesture {
        gesture: GestureId(2),
    });
    settle(&mut engine);
    assert_eq!(*engine.document(), edited, "the kept garment, edited");
    assert_eq!(history(&engine), state);
}

/// Review M6-a-2 M7: a third sketch after the same one twice and an edit takes no garment
/// away: it is a step above the edited one.
#[test]
fn a_third_sketch_keeps_the_garment_of_the_same_twice() {
    let mut engine = same_sketch_twice(&sketch("gonna"));
    retouch(&mut engine);
    let edited = engine.document().clone();
    draw(&mut engine, &sketch("corpetto"), 3);
    assert_eq!(engine.sketch_preview(), Some(GestureId(3)));
    engine.submit(Command::CancelGesture {
        gesture: GestureId(3),
    });
    settle(&mut engine);
    assert_eq!(*engine.document(), edited, "the kept skirt, edited");
    assert_eq!(engine.history().undo_label(), Some(EditLabel::SetEase));
}

/// Review M6-a-2 M7: a file equal to the garment of a sketch, opened, then that sketch and
/// "Scarta": the file stays open.
#[test]
fn the_same_sketch_on_its_file_is_not_discarded() {
    let json = sketch("gonna");
    let mut source = user_engine(44, None);
    draw(&mut source, &json, 1);
    source.submit(Command::SaveDocument {});
    source.process();
    let file = source.take_document();
    let mut engine = user_engine(44, None);
    engine.submit(Command::LoadDocument { json: file });
    settle(&mut engine);
    assert_eq!(
        engine.document(),
        source.document(),
        "the file is the garment"
    );
    let state = history(&engine);
    draw(&mut engine, &json, 2);
    no_preview(&engine);
    engine.submit(Command::CancelGesture {
        gesture: GestureId(2),
    });
    settle(&mut engine);
    assert_eq!(engine.document(), source.document(), "the file stays");
    assert_eq!(history(&engine), state);
    assert_eq!(engine.history().undo_label(), Some(EditLabel::LoadDocument));
}

/// Review M6-a-2 m10: "Scarta" while the pen is down waits for the end of its gesture, the
/// history untouched until then; then the garment goes, with the line of the pen. Before
/// the first edit of the pen and after it.
#[test]
fn discard_waits_for_the_pen() {
    for moved in [false, true] {
        let mut engine = engine_at_golden_size();
        let before = engine.document().clone();
        let state = history(&engine);
        draw(&mut engine, &sketch("gonna"), 90);
        let [down, mid, up] = pen_strokes(&mut engine);
        engine.submit(down);
        engine.process();
        if moved {
            engine.submit(mid);
            engine.process();
        }
        let drawing = engine.document().clone();
        let during = history(&engine);
        engine.submit(Command::CancelGesture {
            gesture: GestureId(90),
        });
        engine.process();
        assert_eq!(
            *engine.document(),
            drawing,
            "moved {moved}: the pen draws on"
        );
        assert_eq!(history(&engine), during, "moved {moved}: the history waits");
        assert_eq!(engine.sketch_preview(), Some(GestureId(90)));
        engine.submit(up);
        settle(&mut engine);
        assert_eq!(*engine.document(), before, "moved {moved}: discarded");
        assert_eq!(history(&engine), state, "moved {moved}");
        assert_eq!(engine.sketch_preview(), None);
        assert_eq!(engine.sketch_view().state, SketchState::Idle);
    }
}

/// Review M6-a-2 m11: a second sketch refused while the garment of the first can be
/// discarded: the view still says so, with the gesture to cancel.
#[test]
fn a_refused_sketch_keeps_the_preview_in_the_view() {
    let mut engine = user_engine(44, None);
    let before = engine.document().clone();
    draw(&mut engine, &sketch("gonna"), 1);
    engine.submit(Command::DrawSketch {
        json: sketch("broken/duplicate").into(),
        gesture: GestureId(2),
    });
    settle(&mut engine);
    let view = engine.sketch_view();
    assert_eq!(view.state, SketchState::Refused);
    assert!(!view.shown && view.discardable, "{view:?}");
    assert_eq!(view.preview_gesture, Some(GestureId(1)));
    engine.submit(Command::CancelGesture {
        gesture: GestureId(1),
    });
    settle(&mut engine);
    assert_eq!(*engine.document(), before);
    let view = engine.sketch_view();
    assert!(
        !view.discardable && view.preview_gesture.is_none(),
        "{view:?}"
    );
}

/// Review M6-a-2 m11: `shown` follows the document: false once the garment kept is undone,
/// true again after the redo.
#[test]
fn shown_follows_undo_of_the_garment() {
    let mut engine = user_engine(44, None);
    draw(&mut engine, &sketch("gonna"), 1);
    engine.submit(Command::EndGesture {
        gesture: GestureId(1),
    });
    settle(&mut engine);
    assert!(engine.sketch_view().shown);
    engine.submit(Command::Undo {});
    settle(&mut engine);
    let view = engine.sketch_view();
    assert!(!view.shown && !view.discardable, "undone: {view:?}");
    engine.submit(Command::Redo {});
    settle(&mut engine);
    let view = engine.sketch_view();
    assert!(view.shown && !view.discardable, "redone: {view:?}");
}
