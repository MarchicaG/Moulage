//! The protocol of "Addosso" (M4-T03, M4-T17): `setWorn` and `redrape` are view state. They
//! never enter the history or the file. On, the garment is `preparing` until the scene has
//! built it (and the field of the skin), then `falling` until the frame loop finds it at
//! rest (`Engine::set_drape_at_rest`: without a frame loop nobody does), then `still` until
//! something that counts changes; with nothing to wear, or a pattern that does not sew,
//! `unavailable` with the reason.

use mou_core::edit::Edit;
use mou_core::{
    Command, DrapeState, DrapeUnavailable, DrapeView, Engine, Event, FabricPreset, Measurement,
    Mode, UiUpdate,
};

const GONNA: &str = include_str!("../../../tests/golden/gonna/project.json");

fn view(state: DrapeState) -> DrapeView {
    DrapeView {
        state,
        flounce_left_out: None,
    }
}

/// The state as the engine holds it, whether or not the last update carried it.
fn engine_state(engine: &Engine) -> DrapeState {
    engine.drape_view().state
}

fn update(engine: &mut Engine) -> UiUpdate {
    engine.process();
    let json = engine.write_update_json().map(str::to_owned);
    json.map_or_else(UiUpdate::default, |j| {
        serde_json::from_str(&j).expect("an update")
    })
}

fn save(engine: &mut Engine) -> String {
    engine.submit(Command::SaveDocument {});
    let u = update(engine);
    assert!(
        u.events
            .iter()
            .any(|e| matches!(e, Event::DocumentReady { .. }))
    );
    engine.take_document()
}

#[test]
fn the_first_update_says_off() {
    let mut engine = Engine::new();
    let u = update(&mut engine);
    assert_eq!(u.drape, Some(view(DrapeState::Off {})));
}

#[test]
fn worn_is_view_state_not_undone_and_not_in_the_file() {
    let mut engine = Engine::new();
    engine.submit(Command::LoadDocument {
        json: GONNA.to_owned(),
    });
    update(&mut engine);
    engine.submit(Command::Edit {
        edit: Edit::SetMeasurement {
            key: Measurement::Waist,
            value_mm: 721.0,
        },
        gesture: None,
    });
    update(&mut engine);
    let file = save(&mut engine);
    let (undo, redo) = (engine.history().undo_len(), engine.history().redo_len());

    // Without a clock the garment is built in the same update; nobody simulates it.
    engine.submit(Command::SetWorn { on: true });
    let u = update(&mut engine);
    assert_eq!(u.drape, Some(view(DrapeState::Falling {})));
    assert_eq!(u.history, None, "no undo step");
    assert_eq!(engine.history().undo_len(), undo);
    assert_eq!(engine.history().redo_len(), redo);
    assert_eq!(save(&mut engine), file, "the file keeps its bytes");

    // "Rimetti addosso": the pose again, a new revision of the garment.
    let revision = engine.scene().drape.revision();
    engine.submit(Command::Redrape {});
    update(&mut engine);
    assert_eq!(engine.scene().drape.revision(), revision + 1);
    assert_eq!(engine_state(&engine), DrapeState::Falling {});

    // Undo takes the measurement back and leaves the switch on: the garment follows.
    engine.submit(Command::Undo {});
    engine.settle();
    assert_eq!(engine_state(&engine), DrapeState::Falling {});
    engine.submit(Command::Redo {});
    engine.settle();
    update(&mut engine);
    assert_eq!(save(&mut engine), file);
    assert_eq!(engine_state(&engine), DrapeState::Falling {});

    engine.submit(Command::SetWorn { on: false });
    let u = update(&mut engine);
    assert_eq!(u.drape, Some(view(DrapeState::Off {})));
    assert_eq!(save(&mut engine), file);
}

#[test]
fn the_commands_read_as_the_ui_writes_them() {
    let on: Command = serde_json::from_str(r#"{"type":"setWorn","on":true}"#).expect("setWorn");
    assert_eq!(on, Command::SetWorn { on: true });
    let again: Command = serde_json::from_str(r#"{"type":"redrape"}"#).expect("redrape");
    assert_eq!(again, Command::Redrape {});
    let unavailable = view(DrapeState::Unavailable {
        reason: DrapeUnavailable::NotSewn,
    });
    assert_eq!(
        serde_json::to_string(&unavailable).expect("json"),
        r#"{"state":{"type":"unavailable","reason":"notSewn"}}"#
    );
    // M4-b m1: a border the cloth cannot follow, and a garment that cannot be prepared,
    // are not a seam left open.
    for (reason, key) in [
        (DrapeUnavailable::NotMeshed, "notMeshed"),
        (DrapeUnavailable::NotBuilt, "notBuilt"),
    ] {
        assert_eq!(
            serde_json::to_string(&view(DrapeState::Unavailable { reason })).expect("json"),
            format!(r#"{{"state":{{"type":"unavailable","reason":"{key}"}}}}"#)
        );
    }
}

#[test]
fn with_nothing_to_wear_the_switch_says_so_and_follows_the_pieces() {
    let mut engine = Engine::new();
    engine.submit(Command::SetMode { mode: Mode::Body });
    engine.submit(Command::SetWorn { on: true });
    engine.settle();
    assert_eq!(
        engine_state(&engine),
        DrapeState::Unavailable {
            reason: DrapeUnavailable::NoPieces
        }
    );
    // The same switch, a garment opened: it goes on by itself.
    engine.submit(Command::LoadDocument {
        json: GONNA.to_owned(),
    });
    engine.submit(Command::SetMode { mode: Mode::Body });
    engine.settle();
    assert_eq!(engine_state(&engine), DrapeState::Falling {});
    assert!(engine.scene().drape.garment().is_some());
}

#[test]
fn in_the_lines_mode_the_garment_waits() {
    let mut engine = Engine::new();
    engine.submit(Command::LoadDocument {
        json: GONNA.to_owned(),
    });
    engine.submit(Command::SetMode { mode: Mode::Lines });
    engine.submit(Command::SetWorn { on: true });
    engine.settle();
    assert_eq!(engine_state(&engine), DrapeState::Preparing {});
    assert_eq!(engine.scene().drape.builds(), (0, 0), "nothing built");
    engine.submit(Command::SetMode { mode: Mode::Pieces });
    engine.settle();
    assert_eq!(engine_state(&engine), DrapeState::Falling {});
    engine.submit(Command::SetWorn { on: false });
    engine.settle();
    assert_eq!(engine_state(&engine), DrapeState::Off {});
    assert!(engine.scene().drape.garment().is_none());
}

#[test]
fn a_garment_that_blew_up_is_unavailable_until_put_on_again() {
    let mut engine = Engine::new();
    engine.submit(Command::LoadDocument {
        json: GONNA.to_owned(),
    });
    engine.submit(Command::SetMode { mode: Mode::Body });
    engine.submit(Command::SetWorn { on: true });
    engine.settle();
    let revision = engine.scene().drape.revision();
    let unstable = DrapeState::Unavailable {
        reason: DrapeUnavailable::Unstable,
    };
    // Another revision says nothing; this one is unavailable, at once, and not still.
    engine.set_drape_unstable(revision + 1);
    assert_eq!(engine_state(&engine), DrapeState::Falling {});
    engine.set_drape_unstable(revision);
    assert_eq!(engine_state(&engine), unstable);
    assert!(engine.scene().drape.lost().is_some());
    assert_eq!(update(&mut engine).drape, Some(view(unstable)));
    engine.set_drape_at_rest(revision);
    assert_eq!(engine_state(&engine), unstable, "not still");
    // "Rimetti addosso" is offered: the pose again, falling.
    engine.submit(Command::Redrape {});
    let u = update(&mut engine);
    assert_eq!(engine.scene().drape.revision(), revision + 1);
    assert_eq!(u.drape, Some(view(DrapeState::Falling {})));
    assert!(engine.scene().drape.lost().is_none());

    // A change that builds another garment tries again too.
    engine.set_drape_unstable(revision + 1);
    assert_eq!(engine_state(&engine), unstable);
    engine.submit(Command::ApplySize {
        size: 50,
        gesture: mou_core::GestureId(79),
    });
    engine.settle();
    assert!(engine.scene().drape.revision() > revision + 1);
    assert_eq!(engine_state(&engine), DrapeState::Falling {});
}

/// M4-b M3: a garment that slid off the body is unavailable, with its own reason, until
/// "Rimetti addosso" or a change that builds it again, as one that blew up.
#[test]
fn a_garment_that_fell_off_is_unavailable_until_put_on_again() {
    let mut engine = Engine::new();
    engine.submit(Command::LoadDocument {
        json: GONNA.to_owned(),
    });
    engine.submit(Command::SetMode { mode: Mode::Body });
    engine.submit(Command::SetWorn { on: true });
    engine.settle();
    let revision = engine.scene().drape.revision();
    let fell = DrapeState::Unavailable {
        reason: DrapeUnavailable::FellOff,
    };
    engine.set_drape_fell_off(revision + 1);
    assert_eq!(engine_state(&engine), DrapeState::Falling {});
    engine.set_drape_fell_off(revision);
    assert_eq!(engine_state(&engine), fell);
    assert_eq!(
        serde_json::to_string(&view(fell)).expect("json"),
        r#"{"state":{"type":"unavailable","reason":"fellOff"}}"#
    );
    engine.set_drape_at_rest(revision);
    assert_eq!(engine_state(&engine), fell, "not still");
    engine.submit(Command::Redrape {});
    update(&mut engine);
    assert_eq!(engine.scene().drape.revision(), revision + 1);
    assert_eq!(engine_state(&engine), DrapeState::Falling {});
}

#[test]
fn the_garment_is_still_once_at_rest_and_falls_again_at_every_change_that_counts() {
    let mut engine = Engine::new();
    engine.submit(Command::LoadDocument {
        json: GONNA.to_owned(),
    });
    engine.submit(Command::SetMode { mode: Mode::Body });
    engine.submit(Command::SetWorn { on: true });
    engine.settle();
    assert_eq!(engine_state(&engine), DrapeState::Falling {});
    let revision = engine.scene().drape.revision();
    let field = engine.scene().drape.field_revision();

    // Another revision says nothing; this one is at rest, at once.
    engine.set_drape_at_rest(revision + 1);
    assert_eq!(engine_state(&engine), DrapeState::Falling {});
    engine.set_drape_at_rest(revision);
    assert_eq!(engine_state(&engine), DrapeState::Still {});
    let u = update(&mut engine);
    assert_eq!(u.drape, Some(view(DrapeState::Still {})));
    // Nothing changed: still, and nothing sent.
    let u = update(&mut engine);
    assert_eq!(u.drape, None);
    assert_eq!(engine_state(&engine), DrapeState::Still {});

    // "Rimetti addosso": the pose again, falling.
    engine.submit(Command::Redrape {});
    let u = update(&mut engine);
    assert_eq!(engine.scene().drape.revision(), revision + 1);
    assert_eq!(u.drape, Some(view(DrapeState::Falling {})));
    engine.set_drape_at_rest(revision);
    assert_eq!(engine_state(&engine), DrapeState::Falling {}, "an old pose");
    engine.set_drape_at_rest(revision + 1);
    assert_eq!(engine_state(&engine), DrapeState::Still {});
    assert_eq!(
        engine.scene().drape.field_revision(),
        field,
        "the same skin"
    );

    // The form alone: a new body, the same skin and field, a new garment that falls.
    let revision = engine.scene().drape.revision();
    let gesture = mou_core::GestureId(77);
    engine.submit(Command::Edit {
        edit: Edit::SetForm { amount: 0.5 },
        gesture: Some(gesture),
    });
    engine.submit(Command::EndGesture { gesture });
    engine.settle();
    assert!(engine.scene().drape.revision() > revision);
    assert_eq!(engine.scene().drape.field_revision(), field);
    assert_eq!(engine_state(&engine), DrapeState::Falling {});

    // Another size: another skin, a new field, a new garment that falls.
    engine.set_drape_at_rest(engine.scene().drape.revision());
    let revision = engine.scene().drape.revision();
    engine.submit(Command::ApplySize {
        size: 50,
        gesture: mou_core::GestureId(78),
    });
    engine.settle();
    assert!(engine.scene().drape.revision() > revision);
    assert_eq!(engine.scene().drape.field_revision(), field + 1);
    assert_eq!(engine_state(&engine), DrapeState::Falling {});

    // Off and on: the pose again.
    engine.set_drape_at_rest(engine.scene().drape.revision());
    let revision = engine.scene().drape.revision();
    engine.submit(Command::SetWorn { on: false });
    engine.settle();
    engine.submit(Command::SetWorn { on: true });
    engine.settle();
    assert!(engine.scene().drape.revision() > revision);
    assert_eq!(engine_state(&engine), DrapeState::Falling {});
}

/// D201 (it was a wake in M4-T23): another fabric poses the garment again, at rest, falling
/// or stopped without a rest; so do its undo and its redo. The skin is the same, so is its
/// field. The fabric there is, a reload of the UI state, and a change taken back before the
/// next update do nothing. With "Addosso" off a fabric builds nothing.
#[test]
fn another_fabric_poses_the_garment_again() {
    let mut engine = Engine::new();
    engine.submit(Command::LoadDocument {
        json: GONNA.to_owned(),
    });
    engine.submit(Command::SetMode { mode: Mode::Body });
    engine.submit(Command::SetWorn { on: true });
    engine.settle();
    let revision = engine.scene().drape.revision();
    let field = engine.scene().drape.field_revision();
    let wakes = engine.scene().drape.wakes();
    engine.set_drape_at_rest(revision);
    assert_eq!(engine_state(&engine), DrapeState::Still {});

    let set = |fabric: FabricPreset, gesture: u32| Command::Edit {
        edit: Edit::SetFabric { fabric },
        gesture: Some(mou_core::GestureId(gesture)),
    };
    let tap = |engine: &mut Engine, fabric: FabricPreset, gesture: u32| {
        engine.submit(set(fabric, gesture));
        engine.settle();
    };
    let posed = |engine: &Engine, times: u64, what: &str| {
        let drape = &engine.scene().drape;
        assert_eq!(drape.revision(), revision + times, "{what}");
        assert_eq!(drape.wakes(), wakes, "{what}: no wake");
        assert_eq!(drape.field_revision(), field, "{what}: the same skin");
    };
    tap(&mut engine, FabricPreset::Seta, 90);
    posed(&engine, 1, "at rest");
    assert_eq!(engine_state(&engine), DrapeState::Falling {});
    tap(&mut engine, FabricPreset::Lana, 94);
    posed(&engine, 2, "falling");
    engine.set_drape_at_rest(revision + 2);
    assert_eq!(engine_state(&engine), DrapeState::Still {});

    // The same fabric, a reload of the UI state, there and back in one update: at rest.
    let builds = engine.scene().drape.builds();
    tap(&mut engine, FabricPreset::Lana, 91);
    engine.mark_all_dirty();
    engine.settle();
    engine.submit(set(FabricPreset::Jeans, 95));
    engine.submit(Command::Undo {});
    engine.settle();
    posed(&engine, 2, "nothing changed");
    assert_eq!(engine.scene().drape.builds(), builds, "nothing built");
    assert_eq!(engine_state(&engine), DrapeState::Still {});

    // The undo and the redo.
    engine.submit(Command::Undo {});
    engine.settle();
    assert_eq!(engine.document().fabric, FabricPreset::Seta);
    posed(&engine, 3, "the undo");
    assert_eq!(engine_state(&engine), DrapeState::Falling {});
    engine.set_drape_at_rest(revision + 3);
    engine.submit(Command::Redo {});
    engine.settle();
    assert_eq!(engine.document().fabric, FabricPreset::Lana);
    posed(&engine, 4, "the redo");
    assert_eq!(engine_state(&engine), DrapeState::Falling {});

    // A garment stopped without a rest.
    engine.set_drape_unstable(revision + 4);
    engine.settle();
    tap(&mut engine, FabricPreset::Jeans, 93);
    posed(&engine, 5, "blown up");
    assert_eq!(engine_state(&engine), DrapeState::Falling {});

    // In the lines mode the garment waits: posed again once the mode is left.
    engine.set_drape_at_rest(revision + 5);
    engine.submit(Command::SetMode { mode: Mode::Lines });
    tap(&mut engine, FabricPreset::Jersey, 96);
    posed(&engine, 5, "in the lines mode");
    engine.submit(Command::SetMode { mode: Mode::Body });
    engine.settle();
    posed(&engine, 6, "the lines mode left");
    assert_eq!(engine_state(&engine), DrapeState::Falling {});

    // Off: nothing is built; on again, the pose as always.
    engine.submit(Command::SetWorn { on: false });
    engine.settle();
    let builds = engine.scene().drape.builds();
    tap(&mut engine, FabricPreset::Lana, 92);
    assert_eq!(engine.scene().drape.builds(), builds);
    assert_eq!(engine_state(&engine), DrapeState::Off {});
}

/// M4-T23 (D68): while a slider of the body is held the garment is not built on what the
/// gesture has half way (not even the field of the skin): `preparing`, no garment, the field
/// of the skin before. At the end of the gesture: the field of the new skin, the garment on
/// it, falling. A gesture that has changed nothing leaves the garment as it is.
#[test]
fn a_gesture_builds_the_garment_only_when_it_ends() {
    let mut engine = Engine::new();
    engine.submit(Command::LoadDocument {
        json: GONNA.to_owned(),
    });
    engine.submit(Command::SetMode { mode: Mode::Body });
    engine.submit(Command::SetWorn { on: true });
    engine.settle();
    let drape = &engine.scene().drape;
    let (revision, field, builds) = (drape.revision(), drape.field_revision(), drape.builds());
    engine.set_drape_at_rest(revision);
    assert_eq!(engine_state(&engine), DrapeState::Still {});

    // Pressed, not moved: the same value, nothing changes.
    let gesture = mou_core::GestureId(400);
    let waist = engine
        .document()
        .avatar
        .measurements
        .get(Measurement::Waist);
    let set = |engine: &mut Engine, value_mm: f64| {
        engine.submit(Command::Edit {
            edit: Edit::SetMeasurement {
                key: Measurement::Waist,
                value_mm,
            },
            gesture: Some(gesture),
        });
        engine.settle();
    };
    set(&mut engine, waist);
    assert_eq!(engine_state(&engine), DrapeState::Still {});

    // Dragged: a new body under every move, nothing built on it.
    for k in 1..=5_u8 {
        set(&mut engine, waist + 6.0 * f64::from(k));
        let drape = &engine.scene().drape;
        assert_eq!(engine_state(&engine), DrapeState::Preparing {});
        assert!(drape.garment().is_none() && drape.field().is_none());
        assert_eq!(drape.builds(), builds, "nothing built in the gesture");
        assert_eq!(drape.field_revision(), field, "no field in the gesture");
        assert!(!drape.pending());
    }

    // Released: the field of the new skin, then the garment on it.
    engine.submit(Command::EndGesture { gesture });
    engine.settle();
    let (drape, body) = (&engine.scene().drape, &engine.scene().body);
    assert_eq!(engine_state(&engine), DrapeState::Falling {});
    assert_eq!(
        drape.field_revision(),
        field + 1,
        "one field, the last skin's"
    );
    assert_eq!(drape.field_skin(), Some(body.skin_revision()));
    assert_eq!(drape.placed_on(), Some(body.revision()));
    assert_eq!(drape.revision(), revision + 1);
    assert_eq!(drape.builds().0, builds.0 + 1, "one build");
}
