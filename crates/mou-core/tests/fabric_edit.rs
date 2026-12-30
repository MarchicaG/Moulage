//! The fabric of the document (M4-T22, D72): `setFabric` is a tap with an exact inverse, one
//! undo step per tap that changes something and none for the fabric there is; the avatar
//! section says the fabric of the document after every edit, undo and redo.

use mou_core::{Command, Document, Edit, EditLabel, Engine, FabricPreset, UiUpdate};
use proptest::prelude::*;

const CORPETTO: &str = include_str!("../../../tests/golden/corpetto/project.json");

fn bits(doc: &Document) -> String {
    serde_json::to_string(doc).expect("a document serializes")
}

fn update(engine: &mut Engine) -> UiUpdate {
    engine.process();
    let json = engine.write_update_json().map(str::to_owned);
    json.map_or_else(UiUpdate::default, |j| {
        serde_json::from_str(&j).expect("an update")
    })
}

fn preset() -> impl Strategy<Value = FabricPreset> {
    proptest::sample::select(FabricPreset::ALL.to_vec())
}

/// A tap on a preset as the UI sends it: an edit with a gesture of its own.
fn tap(engine: &mut Engine, fabric: FabricPreset, gesture: u32) {
    let json = format!(
        r#"{{"type":"edit","edit":{{"type":"setFabric","fabric":{}}},"gesture":{gesture}}}"#,
        serde_json::to_string(&fabric).expect("a key")
    );
    assert!(engine.submit_json(&json), "{json}");
}

#[test]
fn a_tap_is_one_undo_step_and_the_avatar_section_says_the_fabric() {
    let mut engine = Engine::new();
    engine.submit(Command::LoadDocument {
        json: CORPETTO.to_owned(),
    });
    let u = update(&mut engine);
    assert_eq!(u.avatar.expect("the avatar").fabric, FabricPreset::Tela);
    let steps = engine.history().undo_steps();
    let loaded = engine.document().clone();

    tap(&mut engine, FabricPreset::Lana, 1);
    let u = update(&mut engine);
    assert_eq!(engine.document().fabric, FabricPreset::Lana);
    assert_eq!(u.avatar.expect("the avatar").fabric, FabricPreset::Lana);
    let history = u.history.expect("the history");
    assert_eq!(history.undo_label, Some(EditLabel::SetFabric));
    assert_eq!(engine.history().undo_steps(), steps + 1);
    // The gesture of a tap is closed by the tap: the next one is another step, even with
    // the same gesture id.
    tap(&mut engine, FabricPreset::Jeans, 1);
    update(&mut engine);
    assert_eq!(engine.history().undo_steps(), steps + 2);
    // The fabric there is: no step, nothing sent.
    tap(&mut engine, FabricPreset::Jeans, 2);
    let u = update(&mut engine);
    assert_eq!(engine.history().undo_steps(), steps + 2);
    assert!(u.avatar.is_none() && u.history.is_none(), "{u:?}");

    engine.submit(Command::Undo {});
    let u = update(&mut engine);
    assert_eq!(u.avatar.expect("the avatar").fabric, FabricPreset::Lana);
    engine.submit(Command::Undo {});
    let u = update(&mut engine);
    assert_eq!(u.avatar.expect("the avatar").fabric, FabricPreset::Tela);
    assert_eq!(bits(engine.document()), bits(&loaded));
    engine.submit(Command::Redo {});
    let u = update(&mut engine);
    assert_eq!(u.avatar.expect("the avatar").fabric, FabricPreset::Lana);
}

/// The fabric alone changes nothing derived but the garment: the body, the curves and the
/// pattern keep their revisions.
#[test]
fn a_fabric_leaves_the_body_and_the_pattern_alone() {
    let mut engine = Engine::new();
    engine.submit(Command::LoadDocument {
        json: CORPETTO.to_owned(),
    });
    engine.settle();
    let body = engine.scene().body.revision();
    let pattern = engine.scene().pattern.view().revision;
    tap(&mut engine, FabricPreset::Seta, 5);
    engine.settle();
    assert_eq!(engine.scene().body.revision(), body);
    assert_eq!(engine.scene().pattern.view().revision, pattern);
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 256,
        ..ProptestConfig::default()
    })]

    /// Any sequence of presets on the document: every effective edit has an inverse that
    /// gives back the document of before to the bit, and the fabric there is has no effect.
    #[test]
    fn set_fabric_inverts_exactly(fabrics in proptest::collection::vec(preset(), 1..30)) {
        let mut doc: Document = serde_json::from_str(CORPETTO).expect("the bodice");
        for fabric in fabrics {
            let before = doc.clone();
            let applied = doc.apply(&Edit::SetFabric { fabric }).expect("a preset");
            prop_assert_eq!(applied.is_some(), before.fabric != fabric);
            prop_assert_eq!(doc.fabric, fabric);
            if let Some(applied) = applied {
                let mut back = doc.clone();
                back.apply(&applied.inverse).expect("the inverse applies");
                prop_assert_eq!(bits(&back), bits(&before));
            }
            let read: Document = serde_json::from_str(&bits(&doc)).expect("reads back");
            prop_assert_eq!(&read, &doc);
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 16,
        ..ProptestConfig::default()
    })]

    /// The same taps through the engine: one undo step per tap that changes the fabric; all
    /// undone, the document of before to the bit; all redone, the last fabric.
    #[test]
    fn taps_through_the_history(fabrics in proptest::collection::vec(preset(), 1..20)) {
        let mut engine = Engine::new();
        engine.submit(Command::LoadDocument { json: CORPETTO.to_owned() });
        engine.process_commands();
        let start = bits(engine.document());
        let steps = engine.history().undo_steps();
        let mut current = engine.document().fabric;
        let mut changes = 0;
        for (k, &fabric) in fabrics.iter().enumerate() {
            tap(&mut engine, fabric, u32::try_from(k).expect("small"));
            engine.process_commands();
            if fabric != current {
                changes += 1;
                current = fabric;
            }
            prop_assert_eq!(engine.history().undo_steps(), steps + changes);
        }
        for _ in 0..changes {
            engine.submit(Command::Undo {});
        }
        engine.process_commands();
        prop_assert_eq!(bits(engine.document()), start);
        for _ in 0..changes {
            engine.submit(Command::Redo {});
        }
        engine.process_commands();
        prop_assert_eq!(engine.document().fabric, current);
    }
}
