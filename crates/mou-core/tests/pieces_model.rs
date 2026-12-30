//! Model-based tests of the pieces in the document (M2-T06).
//!
//! The model keeps the pieces in an ordered map and checks every rule in its own naive way.
//! After every edit the real document must agree with it, keep its invariants, and be
//! restored exactly by the inverse the edit returned. A second test drives the same edits
//! through [`History`] with gestures, undo and redo.

use std::collections::BTreeMap;

use mou_core::{
    Anchor, Dirty, Document, Edit, EditError, EditLabel, GestureId, History, NodeId,
    PIECE_NAME_MAX_CHARS, PieceId, Pieces, PiecesError,
};
use proptest::prelude::*;

// ---------------------------------------------------------------------------------------------
// Model

#[derive(Clone, Debug, Default, PartialEq)]
struct Model {
    /// id -> ((face, u bits, v bits), name)
    pieces: BTreeMap<u32, ((u32, u32, u32), String)>,
}

fn model_anchor(at: Anchor) -> Result<(u32, u32, u32), EditError> {
    if !at.u.is_finite() || !at.v.is_finite() {
        return Err(EditError::NotFinite);
    }
    if !(at.u >= 0.0 && at.v >= 0.0 && at.u + at.v <= 1.0) {
        return Err(EditError::InvalidAnchor);
    }
    let canonical = |x: f32| if x == 0.0 { 0.0_f32 } else { x };
    Ok((
        at.face,
        canonical(at.u).to_bits(),
        canonical(at.v).to_bits(),
    ))
}

fn model_name(name: &str) -> Result<(), EditError> {
    let chars: Vec<char> = name.chars().collect();
    if chars.len() > 40 || chars.iter().any(|c| c.is_control()) {
        return Err(EditError::InvalidName);
    }
    Ok(())
}

impl Model {
    fn of(pieces: &Pieces) -> Self {
        let pieces = pieces
            .iter()
            .map(|p| {
                let seed = (p.seed.face, p.seed.u.to_bits(), p.seed.v.to_bits());
                (p.id.0, (seed, p.name.to_owned()))
            })
            .collect();
        Self { pieces }
    }

    /// Applies a piece edit; `Ok(true)` if it changed something.
    fn apply(&mut self, edit: &Edit) -> Result<bool, EditError> {
        match edit {
            Edit::AddPiece { id, seed, name } => {
                if id.0 > u32::MAX - 1 {
                    return Err(EditError::OutOfRange);
                }
                let seed = model_anchor(*seed)?;
                model_name(name)?;
                if self.pieces.contains_key(&id.0) {
                    return Err(EditError::IdInUse);
                }
                self.pieces.insert(id.0, (seed, name.to_string()));
                Ok(true)
            }
            Edit::RemovePiece { id } => self
                .pieces
                .remove(&id.0)
                .map(|_| true)
                .ok_or(EditError::UnknownId),
            Edit::SetPieceName { id, name } => {
                model_name(name)?;
                let slot = &mut self.pieces.get_mut(&id.0).ok_or(EditError::UnknownId)?.1;
                let changed = slot != name;
                slot.clone_from(name);
                Ok(changed)
            }
            other => unreachable!("not a piece edit: {other:?}"),
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Strategies

const POOL: u32 = 6;

fn piece_id() -> impl Strategy<Value = PieceId> {
    prop_oneof![
        20 => (0..POOL).prop_map(PieceId),
        1 => Just(PieceId::MAX),
        1 => Just(PieceId(u32::MAX)),
    ]
}

fn coord() -> impl Strategy<Value = f32> {
    prop_oneof![
        8 => prop::sample::select(vec![0.0, -0.0, 0.125, 0.25, 0.5, 0.75, 1.0, 0.3]),
        1 => prop::sample::select(vec![-0.25, f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 1.5]),
    ]
}

fn seed() -> impl Strategy<Value = Anchor> {
    (0..4u32, coord(), coord()).prop_map(|(face, u, v)| Anchor { face, u, v })
}

/// Mostly valid names, sometimes too long or with control characters.
fn name() -> impl Strategy<Value = String> {
    prop_oneof![
        6 => prop::sample::select(vec!["", "Davanti", "Dietro", "Manica", "Fianco è"])
            .prop_map(str::to_owned),
        2 => "[a-zàé ]{0,45}",
        1 => prop::sample::select(vec!["a\nb", "\t", "x\u{7f}", "\u{85}"]).prop_map(str::to_owned),
        1 => (39..43usize).prop_map(|n| "é".repeat(n)),
    ]
}

fn piece_edit() -> impl Strategy<Value = Edit> {
    prop_oneof![
        4 => (piece_id(), seed(), name()).prop_map(|(id, seed, name)| Edit::AddPiece {
            id,
            seed,
            name: name.into(),
        }),
        2 => piece_id().prop_map(|id| Edit::RemovePiece { id }),
        3 => (piece_id(), name()).prop_map(|(id, name)| Edit::SetPieceName { id, name }),
    ]
}

fn json(doc: &Document) -> String {
    serde_json::to_string(doc).expect("documents serialize")
}

// ---------------------------------------------------------------------------------------------
// Edits on the document

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn edits_match_model_and_inverses_restore(edits in prop::collection::vec(piece_edit(), 1..60)) {
        let mut doc = Document::default();
        let mut model = Model::default();
        for edit in &edits {
            let before = doc.clone();
            let before_json = json(&doc);
            let expected = model.apply(edit);
            let result = doc.apply(edit);
            match (&result, expected) {
                (Err(err), Err(want)) => {
                    prop_assert_eq!(*err, want, "{:?}", edit);
                    prop_assert_eq!(&doc, &before);
                }
                (Ok(None), Ok(false)) => {
                    prop_assert_eq!(&doc, &before);
                    prop_assert_eq!(json(&doc), before_json.clone());
                }
                (Ok(Some(applied)), Ok(true)) => {
                    prop_assert_eq!(applied.dirty, Dirty::PIECES);
                    doc.pieces.check_invariants().unwrap();
                    let after = doc.clone();
                    let mut back = after.clone();
                    let undo = back.apply(&applied.inverse).unwrap().unwrap();
                    prop_assert_eq!(&back, &before);
                    prop_assert_eq!(json(&back), before_json.clone());
                    back.apply(&undo.inverse).unwrap().unwrap();
                    prop_assert_eq!(&back, &after);
                }
                (got, want) => prop_assert!(false, "{edit:?}: got {got:?}, model {want:?}"),
            }
            prop_assert_eq!(Model::of(&doc.pieces), model.clone());
            prop_assert!(doc.lines.is_empty());
        }
        let back: Document = serde_json::from_str(&json(&doc)).unwrap();
        prop_assert_eq!(&back, &doc);
    }
}

// ---------------------------------------------------------------------------------------------
// Edits through the history

#[derive(Clone, Debug)]
enum Op {
    Edit(Edit, Option<u32>),
    Close,
    Cancel(u32),
    Undo,
    Redo,
}

fn op() -> impl Strategy<Value = Op> {
    let node = (0..3u32).prop_map(|i| Edit::AddNode {
        id: NodeId(i),
        at: Anchor {
            face: i,
            u: 0.25,
            v: 0.25,
        },
    });
    let edit = prop_oneof![10 => piece_edit(), 1 => node];
    prop_oneof![
        12 => (edit, prop::option::of(0..3u32)).prop_map(|(e, g)| Op::Edit(e, g)),
        2 => Just(Op::Close),
        1 => (0..3u32).prop_map(Op::Cancel),
        3 => Just(Op::Undo),
        2 => Just(Op::Redo),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn history_with_piece_edits_stays_consistent(ops in prop::collection::vec(op(), 1..100)) {
        let initial = Document::default();
        let mut doc = initial.clone();
        let mut history = History::new(&doc);
        for op in ops {
            let before = doc.clone();
            match op {
                Op::Edit(edit, gesture) => {
                    if history.apply(&mut doc, edit, gesture.map(GestureId)).is_err() {
                        prop_assert_eq!(&doc, &before);
                    }
                }
                Op::Close => history.close_gesture(),
                Op::Cancel(g) => {
                    history.cancel_gesture(&mut doc, GestureId(g));
                }
                Op::Undo => {
                    history.undo(&mut doc);
                }
                Op::Redo => {
                    history.redo(&mut doc);
                }
            }
            doc.pieces.check_invariants().unwrap();
            prop_assert!(history.verify(&doc));
            prop_assert!(!history.take_repaired(), "an inverse failed");
        }
        while history.redo(&mut doc).is_some() {}
        let last = doc.clone();
        while history.undo(&mut doc).is_some() {}
        prop_assert_eq!(&doc, &initial);
        while history.redo(&mut doc).is_some() {}
        prop_assert_eq!(&doc, &last);
        prop_assert!(!history.take_repaired());
    }
}

// ---------------------------------------------------------------------------------------------
// Targeted tests

fn at(face: u32, u: f32, v: f32) -> Anchor {
    Anchor { face, u, v }
}

fn add(id: u32, face: u32) -> Edit {
    Edit::AddPiece {
        id: PieceId(id),
        seed: at(face, 0.25, 0.25),
        name: String::new().into(),
    }
}

fn rename(id: u32, name: &str) -> Edit {
    Edit::SetPieceName {
        id: PieceId(id),
        name: name.to_owned(),
    }
}

#[test]
fn rejections_leave_the_document_untouched() {
    let mut doc = Document::default();
    doc.apply(&add(1, 0)).unwrap();
    let before = doc.clone();
    let cases = [
        (add(1, 5), EditError::IdInUse),
        (Edit::RemovePiece { id: PieceId(2) }, EditError::UnknownId),
        (rename(2, "x"), EditError::UnknownId),
        (
            Edit::AddPiece {
                id: PieceId(2),
                seed: at(0, 0.75, 0.5),
                name: String::new().into(),
            },
            EditError::InvalidAnchor,
        ),
        (
            Edit::AddPiece {
                id: PieceId(2),
                seed: at(0, f32::NAN, 0.0),
                name: String::new().into(),
            },
            EditError::NotFinite,
        ),
        (add(u32::MAX, 0), EditError::OutOfRange),
        (
            rename(1, &"x".repeat(PIECE_NAME_MAX_CHARS + 1)),
            EditError::InvalidName,
        ),
        (rename(1, "a\nb"), EditError::InvalidName),
        // The payload is checked before the id.
        (rename(9, "\u{0}"), EditError::InvalidName),
        (
            Edit::AddPiece {
                id: PieceId(1),
                seed: at(0, -0.5, 0.0),
                name: String::new().into(),
            },
            EditError::InvalidAnchor,
        ),
    ];
    for (edit, err) in cases {
        assert_eq!(doc.apply(&edit), Err(err), "{edit:?}");
        assert_eq!(doc, before);
    }
    // Two seeds at the same point are accepted: the piece scene reports the twin (D32).
    assert!(doc.apply(&add(2, 0)).unwrap().is_some());
}

#[test]
fn typing_a_name_is_one_undo_step() {
    let mut doc = Document::default();
    let mut history = History::new(&doc);
    history
        .apply_labeled(&mut doc, add(3, 1), Some(GestureId(1)), None)
        .unwrap();
    history.close_gesture();
    assert_eq!(history.undo_label(), Some(EditLabel::AddPiece));
    let added = doc.clone();
    for typed in ["D", "Da", "Dav", "Davanti"] {
        history
            .apply(&mut doc, rename(3, typed), Some(GestureId(2)))
            .unwrap();
    }
    history.close_gesture();
    assert_eq!(history.undo_steps(), 2);
    assert_eq!(history.undo_label(), Some(EditLabel::RenamePiece));
    assert_eq!(doc.pieces.get(PieceId(3)).unwrap().name, "Davanti");
    history.undo(&mut doc);
    assert_eq!(doc, added);
    history.redo(&mut doc);
    assert_eq!(doc.pieces.get(PieceId(3)).unwrap().name, "Davanti");

    // Typing back to the old name leaves nothing to undo.
    let named = doc.clone();
    let steps = history.undo_steps();
    for typed in ["Davant", "Davanti"] {
        history
            .apply(&mut doc, rename(3, typed), Some(GestureId(3)))
            .unwrap();
    }
    history.close_gesture();
    assert_eq!(history.undo_steps(), steps);
    assert_eq!(doc, named);
}

#[test]
fn removing_a_named_piece_is_undone_exactly() {
    let mut doc = Document::default();
    let mut history = History::new(&doc);
    for (id, face) in [(1, 4), (2, 5), (3, 6)] {
        history.apply(&mut doc, add(id, face), None).unwrap();
    }
    history.apply(&mut doc, rename(2, "Dietro"), None).unwrap();
    let full = doc.clone();
    history
        .apply(&mut doc, Edit::RemovePiece { id: PieceId(2) }, None)
        .unwrap();
    assert_eq!(doc.pieces.ids(), &[PieceId(1), PieceId(3)]);
    assert_eq!(history.undo_label(), Some(EditLabel::RemovePiece));
    history.undo(&mut doc);
    assert_eq!(doc, full);
    assert_eq!(json(&doc), json(&full));
    let piece = doc.pieces.get(PieceId(2)).unwrap();
    assert_eq!(piece.name, "Dietro");
    assert_eq!(piece.seed, at(5, 0.25, 0.25));
    assert_eq!(history.rebuild(history.undo_len()), doc);
}

// ---------------------------------------------------------------------------------------------
// JSON

const PIECES_JSON: &str = r#"[{"id":1,"seed":{"face":7,"u":0.2,"v":0.3},"name":"Davanti"},{"id":4,"seed":{"face":8,"u":0.0,"v":1.0},"name":""}]"#;

#[test]
fn pieces_json_shape_round_trips() {
    let pieces: Pieces = serde_json::from_str(PIECES_JSON).unwrap();
    assert_eq!(pieces.ids(), &[PieceId(1), PieceId(4)]);
    let first = pieces.get(PieceId(1)).unwrap();
    assert_eq!((first.seed, first.name), (at(7, 0.2, 0.3), "Davanti"));
    assert_eq!(serde_json::to_string(&pieces).unwrap(), PIECES_JSON);
    // Negative zero is read as zero.
    let pieces: Pieces =
        serde_json::from_str(r#"[{"id":1,"seed":{"face":0,"u":-0.0,"v":0.5},"name":""}]"#).unwrap();
    assert_eq!(pieces.seeds()[0].u.to_bits(), 0.0_f32.to_bits());
}

#[test]
fn document_without_pieces_is_read_as_before() {
    let mut doc = Document::default();
    doc.apply(&Edit::AddNode {
        id: NodeId(0),
        at: at(1, 0.5, 0.25),
    })
    .unwrap();
    let text = json(&doc);
    let m1 = text.replace(r#","pieces":[]"#, "");
    assert!(!m1.contains("pieces"), "{m1}");
    let back: Document = serde_json::from_str(&m1).unwrap();
    assert_eq!(back, doc);
    assert_eq!(json(&back), text);
}

#[test]
fn malformed_pieces_are_rejected() {
    let piece = |id: u32, rest: &str| {
        format!(r#"{{"id":{id},"seed":{{"face":0,"u":0.25,"v":0.25}},"name":""{rest}}}"#)
    };
    let cases = [
        format!("[{},{}]", piece(2, ""), piece(1, "")),
        format!("[{},{}]", piece(1, ""), piece(1, "")),
        format!("[{}]", piece(u32::MAX, "")),
        format!("[{}]", piece(1, r#","extra":0"#)),
        r#"[{"id":1,"seed":{"face":0,"u":0.75,"v":0.5},"name":""}]"#.to_owned(),
        r#"[{"id":1,"seed":{"face":0,"u":1e39,"v":0.0},"name":""}]"#.to_owned(),
        r#"[{"id":1,"seed":{"face":0,"u":0.0,"v":0.0}}]"#.to_owned(),
        r#"[{"id":1,"seed":{"face":0,"u":0.0,"v":0.0},"name":"a\nb"}]"#.to_owned(),
        format!(
            r#"[{{"id":1,"seed":{{"face":0,"u":0.0,"v":0.0}},"name":"{}"}}]"#,
            "x".repeat(41)
        ),
        r#"[{"id":1,"face":0,"u":0.0,"v":0.0,"name":""}]"#.to_owned(),
        "{}".to_owned(),
        "null".to_owned(),
    ];
    for text in cases {
        assert!(serde_json::from_str::<Pieces>(&text).is_err(), "{text}");
        let full =
            json(&Document::default()).replace(r#""pieces":[]"#, &format!(r#""pieces":{text}"#));
        assert!(serde_json::from_str::<Document>(&full).is_err(), "{full}");
    }
    let good = format!("[{},{}]", piece(1, ""), piece(3, ""));
    serde_json::from_str::<Pieces>(&good).unwrap();
}

#[test]
fn deserialization_errors_say_what_is_wrong() {
    let err = |text: &str| {
        serde_json::from_str::<Pieces>(text)
            .unwrap_err()
            .to_string()
    };
    assert!(
        err(r#"[{"id":2,"seed":{"face":0,"u":0,"v":0},"name":""},{"id":1,"seed":{"face":0,"u":0,"v":0},"name":""}]"#)
            .contains(&PiecesError::Order { id: 1 }.to_string())
    );
    assert!(
        err(r#"[{"id":5,"seed":{"face":0,"u":0,"v":0},"name":"\t"}]"#).contains(
            &PiecesError::Piece {
                id: 5,
                error: EditError::InvalidName
            }
            .to_string()
        )
    );
}

// ---------------------------------------------------------------------------------------------
// Engine

fn rejections(engine: &mut mou_core::Engine) -> Vec<mou_core::RejectReason> {
    let Some(json) = engine.write_update_json() else {
        return Vec::new();
    };
    let update: mou_core::UiUpdate = serde_json::from_str(json).expect("updates parse");
    update
        .events
        .into_iter()
        .filter_map(|e| match e {
            mou_core::Event::CommandRejected { reason, .. } => Some(reason),
            mou_core::Event::HistoryRepaired {}
            | mou_core::Event::HemsWidened {}
            | mou_core::Event::ExportReady { .. }
            | mou_core::Event::DocumentReady { .. } => None,
        })
        .collect()
}

#[test]
fn engine_allocates_piece_ids_and_takes_names_from_the_ui() {
    use mou_core::{Command, Engine, RejectReason};

    let mut engine = Engine::new();
    rejections(&mut engine);
    let first = engine.new_piece_id().unwrap();
    let second = engine.new_piece_id().unwrap();
    assert!(first < second, "monotonic");
    let label = EditLabel::AddPiece;
    // A seed on a face the body does not have.
    assert_eq!(
        engine.apply_line_edit(
            Edit::AddPiece {
                id: first,
                seed: at(u32::MAX, 0.25, 0.25),
                name: String::new().into(),
            },
            None,
            label,
        ),
        Err(RejectReason::InvalidAnchor)
    );
    engine
        .apply_line_edit(
            Edit::AddPiece {
                id: first,
                seed: at(10, 0.25, 0.25),
                name: String::new().into(),
            },
            None,
            label,
        )
        .unwrap();
    // Not reused after an undo.
    engine.submit(Command::Undo {});
    engine.process();
    assert!(engine.document().pieces.is_empty());
    assert!(engine.new_piece_id().unwrap() > second);
    engine.submit(Command::Redo {});
    engine.process();

    // The name field: one undo step per gesture.
    for typed in ["D", "Da", "Davanti"] {
        engine.submit(Command::Edit {
            edit: Edit::SetPieceName {
                id: first,
                name: typed.to_owned(),
            },
            gesture: Some(GestureId(7)),
        });
    }
    engine.submit(Command::EndGesture {
        gesture: GestureId(7),
    });
    engine.process();
    assert_eq!(rejections(&mut engine), []);
    assert_eq!(engine.document().pieces.get(first).unwrap().name, "Davanti");
    assert_eq!(engine.history().undo_label(), Some(EditLabel::RenamePiece));
    assert_eq!(engine.history().undo_steps(), 2);

    // The UI cannot add or remove pieces, nor send a bad name.
    engine.submit(Command::Edit {
        edit: Edit::RemovePiece { id: first },
        gesture: None,
    });
    engine.submit(Command::Edit {
        edit: rename(first.0, "a\nb"),
        gesture: None,
    });
    engine.submit(Command::Edit {
        edit: rename(second.0, "x"),
        gesture: None,
    });
    engine.process();
    assert_eq!(
        rejections(&mut engine),
        [
            RejectReason::Malformed,
            RejectReason::InvalidName,
            RejectReason::UnknownId
        ]
    );
    assert_eq!(engine.document().pieces.len(), 1);
}
