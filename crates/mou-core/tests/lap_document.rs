//! A buttoned centre in the document and in the flattening (M8, `docs/plans/M8-bottoni.md`, T1):
//! the setting beside the others and in the file, the command that sets it on every piece along a
//! centre, and the piece, flattened as on the fold and read by all else as an open edge.

use std::path::Path;

use glam::DVec2;
use mou_core::scene::entry::{OpenSide, Way};
use mou_core::{
    BUTTON_MAX_MM, BUTTON_MIN_MM, CentreKind, Command, CurveId, Document, EdgeKey, Edit, EditError,
    Engine, GestureId, Mode, PatternEdgeKind, PieceId, UiUpdate,
};
use serde::Deserialize;

const FRONT: CurveId = CurveId::CENTRE_FRONT;
const BACK: CurveId = CurveId::CENTRE_BACK;

fn json(name: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/golden")
        .join(name)
        .join("project.json");
    std::fs::read_to_string(path).expect("a garment")
}

fn load(name: &str) -> Engine {
    let mut engine = Engine::new();
    engine.submit(Command::LoadDocument { json: json(name) });
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    settle(&mut engine);
    engine
}

fn settle(engine: &mut Engine) {
    assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES);
}

fn buttons(engine: &mut Engine, curve: CurveId, mm: Option<u8>, gesture: u32) {
    engine.submit(Command::SetButtons {
        curve,
        mm,
        gesture: GestureId(gesture),
    });
    settle(engine);
}

fn saved(engine: &Engine) -> String {
    serde_json::to_string(engine.document()).expect("written")
}

fn set_front(engine: &mut Engine, kind: CentreKind) {
    for piece in along(engine, PatternEdgeKind::Fold, FRONT) {
        engine.submit(Command::Edit {
            edit: Edit::SetEdgeCentre {
                edge: EdgeKey {
                    piece,
                    curve: FRONT,
                },
                kind: Some(kind),
            },
            gesture: None,
        });
    }
    settle(engine);
}

/// The pieces with an edge of `kind` along `curve`.
fn along(engine: &Engine, kind: PatternEdgeKind, curve: CurveId) -> Vec<PieceId> {
    let pieces = &engine.scene().pattern.view().pieces;
    let has = pieces.iter().filter(|p| {
        let mut edges = p.edges.iter();
        edges.any(|e| e.kind == kind && e.centre == Some(curve))
    });
    has.map(|p| p.id).collect()
}

fn outline(engine: &Engine, piece: PieceId) -> Vec<[u64; 2]> {
    let outline = engine.scene().pattern.outline(piece).expect("flattened");
    let bits = |p: &DVec2| [p.x.to_bits(), p.y.to_bits()];
    outline.points.iter().map(bits).collect()
}

#[test]
fn a_buttoned_centre_goes_round_the_file_and_the_others_are_as_before() {
    for name in ["abito", "corpetto-piega", "gonna-piega", "pantaloni"] {
        let doc: Document = serde_json::from_str(&json(name)).expect("a document");
        let written = serde_json::to_value(&doc).expect("written");
        let read: Document = serde_json::from_value(written.clone()).expect("read");
        assert_eq!(read, doc, "{name}");
        let centres = written["edges"]["centres"].as_array();
        for centre in centres.into_iter().flatten() {
            assert!(centre.get("mm").is_none(), "{name}: {centre}");
        }
    }
    let mut engine = load("corpetto-piega");
    buttons(&mut engine, FRONT, Some(12), 1);
    let text = saved(&engine);
    assert!(text.contains(r#""kind":"buttons","mm":12"#), "{text}");
    let read: Document = serde_json::from_str(&text).expect("read");
    assert_eq!(&read, engine.document());
    // The diameter goes with the buttons and with nothing else.
    for bad in [
        r#""kind":"buttons""#,
        r#""kind":"buttons","mm":7"#,
        r#""kind":"buttons","mm":31"#,
        r#""kind":"buttons","mm":300"#,
        r#""kind":"buttons","mm":12.5"#,
        r#""kind":"open","mm":12"#,
    ] {
        let text = text.replace(r#""kind":"buttons","mm":12"#, bad);
        assert!(serde_json::from_str::<Document>(&text).is_err(), "{bad}");
    }
}

/// The kinds a version without buttons knows, frozen: never to be brought up to date.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
#[allow(dead_code)]
enum KindBefore {
    Fold,
    Seam,
    Open,
}

/// An entry of `edges.centres` as that version reads it, frozen.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
#[allow(dead_code)]
struct CentreBefore {
    piece: PieceId,
    curve: CurveId,
    kind: KindBefore,
}

#[test]
fn a_version_before_the_buttons_refuses_them() {
    let read = |text: &str| serde_json::from_str::<CentreBefore>(text).map(|_| ());
    assert!(read(r#"{"piece":1,"curve":4294967293,"kind":"open"}"#).is_ok());
    let err = read(r#"{"piece":1,"curve":4294967293,"kind":"buttons","mm":12}"#);
    let err = err.expect_err("refused").to_string();
    assert!(err.contains("unknown variant `buttons`"), "{err}");
}

#[test]
fn buttons_of_no_size_are_refused() {
    let engine = load("corpetto-piega");
    let mut doc = engine.document().clone();
    let edge = EdgeKey {
        piece: along(&engine, PatternEdgeKind::Fold, FRONT)[0],
        curve: FRONT,
    };
    for (mm, holds) in [
        (0, false),
        (7, false),
        (BUTTON_MIN_MM, true),
        (BUTTON_MAX_MM, true),
        (31, false),
        (u8::MAX, false),
    ] {
        let before = doc.clone();
        let kind = Some(CentreKind::Buttons { mm });
        let done = doc.apply(&Edit::SetEdgeCentre { edge, kind });
        if holds {
            assert!(done.is_ok(), "{mm}");
            assert_eq!(doc.edges.centre(edge), kind);
        } else {
            assert_eq!(done.err(), Some(EditError::OutOfRange), "{mm}");
            assert_eq!(doc, before, "{mm}");
        }
    }
}

/// One tap buttons every piece along the centre, in one step; the pieces along the other are as
/// they were.
#[test]
fn one_tap_buttons_the_whole_centre_and_one_undo_takes_it_away() {
    let mut engine = load("abito");
    let before = saved(&engine);
    let front = along(&engine, PatternEdgeKind::Fold, FRONT);
    assert_eq!(front.len(), 2, "the bodice and the skirt");
    let steps = engine.history().undo_steps();
    buttons(&mut engine, FRONT, Some(12), 1);
    assert_eq!(engine.history().undo_steps(), steps + 1);
    assert_eq!(along(&engine, PatternEdgeKind::CentreOpen, FRONT), front);
    let with = saved(&engine);
    // Asked again: nothing. Another size: another step. None: as without a setting.
    buttons(&mut engine, FRONT, Some(12), 2);
    assert_eq!(engine.history().undo_steps(), steps + 1);
    buttons(&mut engine, FRONT, Some(22), 3);
    assert_eq!(engine.history().undo_steps(), steps + 2);
    buttons(&mut engine, FRONT, None, 4);
    assert_eq!(saved(&engine), before);
    for _ in 0..2 {
        engine.submit(Command::Undo {});
    }
    settle(&mut engine);
    assert_eq!(saved(&engine), with);
    engine.submit(Command::Undo {});
    settle(&mut engine);
    assert_eq!(saved(&engine), before);
    // Taken off, the centres of another kind keep it.
    buttons(&mut engine, BACK, None, 5);
    assert_eq!(saved(&engine), before);
    // Refused whole: a size there is not, a line that is no centre.
    for (curve, mm) in [(FRONT, Some(7)), (CurveId(0), Some(12))] {
        buttons(&mut engine, curve, mm, 6);
        assert_eq!(saved(&engine), before);
        let said = engine.write_update_json().unwrap_or_default();
        let update: UiUpdate = serde_json::from_str(said).expect("an update");
        assert_eq!(update.events.len(), 1, "{said}");
    }
}

/// The piece is that of the fold, bit for bit; seams, borders and "Ci si entra?" are those of an
/// open centre. Only the opening it names is another where both centres open, as in the bodice,
/// whose back is open in the file: the one with buttons, and not the back.
#[test]
fn a_buttoned_piece_is_flattened_as_on_the_fold_and_read_as_open() {
    for name in ["corpetto-piega", "gonna-piega", "abito"] {
        let mut fold = load(name);
        let front = along(&fold, PatternEdgeKind::Fold, FRONT);
        assert!(!front.is_empty(), "{name}");
        let mut open = load(name);
        set_front(&mut open, CentreKind::Open);
        let mut buttoned = load(name);
        set_front(&mut buttoned, CentreKind::Buttons { mm: 12 });
        for &piece in &front {
            assert_eq!(outline(&buttoned, piece), outline(&fold, piece), "{name}");
        }
        let kinds = |e: &Engine| -> Vec<Vec<PatternEdgeKind>> {
            let pieces = &e.scene().pattern.view().pieces;
            let kinds = pieces.iter().map(|p| p.edges.iter().map(|e| e.kind));
            kinds.map(Iterator::collect).collect()
        };
        assert_eq!(kinds(&buttoned), kinds(&open), "{name}");
        let seams = |e: &Engine| {
            let seams = e.scene().pattern.view().seams.iter();
            let seams = seams.map(|s| (s.label, s.kind, s.sides.map(|s| (s.piece, s.edge))));
            seams.collect::<Vec<_>>()
        };
        assert_eq!(seams(&buttoned), seams(&open), "{name}");
        let entry = |e: &Engine| {
            let said = e.scene().pattern.entry().expect("an answer");
            (said.verdict, said.shoulders, said.remedy.is_some())
        };
        assert_eq!(entry(&buttoned), entry(&open), "{name}");
        let way = |e: &Engine| e.scene().pattern.entry().expect("an answer").way;
        if name == "corpetto-piega" {
            assert_eq!(way(&open), Some(Way::Undone(OpenSide::Back)));
            assert_eq!(way(&buttoned), Some(Way::Undone(OpenSide::Front)));
        } else {
            assert_eq!(way(&buttoned), way(&open), "{name}");
        }
        assert!(buttoned.scene().pattern.openings().is_empty(), "{name}");
        // Back on the fold it is as it was.
        set_front_back(&mut buttoned, &front);
        settle(&mut fold);
        assert_eq!(buttoned.document(), fold.document(), "{name}");
        for &piece in &front {
            assert_eq!(outline(&buttoned, piece), outline(&fold, piece), "{name}");
        }
    }
}

fn set_front_back(engine: &mut Engine, front: &[PieceId]) {
    for &piece in front {
        engine.submit(Command::Edit {
            edit: Edit::SetEdgeCentre {
                edge: EdgeKey {
                    piece,
                    curve: FRONT,
                },
                kind: None,
            },
            gesture: None,
        });
    }
    settle(engine);
}
