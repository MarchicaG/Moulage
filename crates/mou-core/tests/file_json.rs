//! The project file (D47, M3-T01): the envelope around the document, read back byte for
//! byte; files of a newer schema, of another body, broken or hostile refused with their
//! reason and nothing changed; a save that is no undo step.

use mou_core::event::DocumentRefusal;
use mou_core::file::{BodyStamp, FILE_SCHEMA, FileError, read_project, write_project};
use mou_core::{
    Anchor, CentreKind, Closure, ClosureFrom, ClosureKind, CollarProblem, Command, Copies, CurveId,
    CurveKind, Document, EdgeKey, Edit, Engine, Event, FabricPreset, GestureId, Measurement,
    NodeId, PieceId, RejectReason, UiUpdate,
};
use proptest::prelude::*;

/// The documents of the reference garments, as written by `examples/make_golden.rs`: bare
/// documents, which must keep opening.
const GOLDEN: [(&str, &str); 7] = [
    (
        "gonna",
        include_str!("../../../tests/golden/gonna/project.json"),
    ),
    (
        "corpetto",
        include_str!("../../../tests/golden/corpetto/project.json"),
    ),
    (
        "gonna-piega",
        include_str!("../../../tests/golden/gonna-piega/project.json"),
    ),
    (
        "corpetto-piega",
        include_str!("../../../tests/golden/corpetto-piega/project.json"),
    ),
    (
        "gonna-ruota",
        include_str!("../../../tests/golden/gonna-ruota/project.json"),
    ),
    (
        "corpetto-manica",
        include_str!("../../../tests/golden/corpetto-manica/project.json"),
    ),
    (
        "abito",
        include_str!("../../../tests/golden/abito/project.json"),
    ),
];

/// A project file of each schema up to [`FILE_SCHEMA`], as that schema wrote it: the
/// reference skirt of M3-T01 (schema 1), the same with an elastic at its waist (schema 2, M11).
fn fixture(schema: u32) -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(format!("tests/data/file/schema-{schema}.mou.json"));
    std::fs::read_to_string(&path).unwrap_or_else(|e| {
        panic!(
            "{}: {e}. Raising FILE_SCHEMA needs a migration in `file::upgrade` and a file of \
             the previous schema here",
            path.display()
        )
    })
}

fn stamp() -> BodyStamp {
    Engine::new().body_stamp()
}

fn write(doc: &Document, body: BodyStamp) -> String {
    let mut out = String::new();
    write_project(doc, body, &mut out);
    out
}

/// Writes, reads and writes again: the same document and the same bytes.
fn round_trip(doc: &Document, body: BodyStamp) -> Result<(), String> {
    let first = write(doc, body);
    let read = read_project(&first, body).map_err(|e| format!("{e}: {first}"))?;
    if &read != doc {
        return Err(format!("another document: {first}"));
    }
    let second = write(&read, body);
    if second != first {
        return Err(format!("other bytes:\n{first}\n{second}"));
    }
    // The document inside is the JSON of `Document` as it is (the future `project.json`).
    let value: serde_json::Value = serde_json::from_str(&first).map_err(|e| e.to_string())?;
    let inner: Document =
        serde_json::from_value(value["document"].clone()).map_err(|e| e.to_string())?;
    if &inner != doc {
        return Err("the document inside differs".to_owned());
    }
    Ok(())
}

fn update(engine: &mut Engine) -> UiUpdate {
    engine.process();
    let json = engine.write_update_json().map(str::to_owned);
    json.map_or_else(UiUpdate::default, |j| {
        serde_json::from_str(&j).expect("an update")
    })
}

fn refusal(update: &UiUpdate) -> Option<DocumentRefusal> {
    update.events.iter().find_map(|e| match e {
        Event::CommandRejected {
            reason: RejectReason::InvalidDocument,
            document,
            ..
        } => Some(document.expect("the reason of the refusal")),
        _ => None,
    })
}

#[test]
fn the_golden_garments_go_round_byte_for_byte() {
    let body = stamp();
    for (name, text) in GOLDEN {
        let doc = read_project(text, body).unwrap_or_else(|e| panic!("{name}: {e}"));
        let bare: Document = serde_json::from_str(text).expect("a golden document");
        assert_eq!(doc, bare, "{name}");
        round_trip(&doc, body).unwrap_or_else(|e| panic!("{name}: {e}"));
    }
}

#[test]
fn every_schema_up_to_the_current_one_opens() {
    // When it rises, the ones before keep opening through a migration.
    assert_eq!(
        FILE_SCHEMA, 2,
        "a new schema needs its migration and its file"
    );
    let mut engine = Engine::new();
    for schema in 1..=FILE_SCHEMA {
        let json = fixture(schema);
        let doc = read_project(&json, engine.body_stamp())
            .unwrap_or_else(|e| panic!("schema {schema}: {e}"));
        assert!(
            !doc.pieces.is_empty() && doc.lines.curve_ids().len() > 2,
            "schema {schema}: the skirt"
        );
        engine.submit(Command::LoadDocument { json });
        let u = update(&mut engine);
        assert_eq!(refusal(&u), None, "schema {schema}");
        assert_eq!(engine.document(), &doc, "schema {schema}");
        let again = write(&doc, engine.body_stamp());
        assert_eq!(again, fixture(schema), "schema {schema}: the same bytes");
    }
}

/// The files of before M3-T11 (the file of schema 1, the reference garments) have no mirror
/// and no centre: they open with the mirror off and are written again byte for byte.
#[test]
fn the_files_of_today_keep_their_bytes() {
    let body = stamp();
    let file = fixture(1);
    let doc = read_project(&file, body).expect("the file of schema 1");
    assert!(!doc.symmetry && doc.edges.centres().len() == 0);
    // No hem fan (D59) either: the field is left out. No ease (M3-T31a): neither.
    assert!(doc.edges.fans().len() == 0 && !file.contains("\"fans\""));
    assert!(doc.fit.is_none() && !file.contains("\"fit\""));
    // No fabric (M4-T22): Tela, and the field is left out.
    assert!(doc.fabric == FabricPreset::Tela && !file.contains("\"fabric\""));
    assert_eq!(write(&doc, body), file);
    for (name, text) in GOLDEN.iter().take(2).copied() {
        let doc: Document = serde_json::from_str(text).expect("a golden document");
        assert!(!doc.symmetry && doc.edges.centres().len() == 0, "{name}");
        assert!(doc.fit.is_none() && !text.contains("\"fit\""), "{name}");
        assert!(
            doc.fabric == FabricPreset::Tela && !text.contains("\"fabric\""),
            "{name}"
        );
        assert!(
            doc.edges.fans().len() == 0 && !text.contains("\"fans\""),
            "{name}"
        );
        let mut again = serde_json::to_string_pretty(&doc).expect("serializes");
        again.push('\n');
        assert_eq!(again, text, "{name}");
    }
}

/// A project with the mirror on and its centre edges set (M3-T11): saved, opened in another
/// engine, saved again, the same document and the same bytes; the mirror reaches the lines
/// section. The undo of the opening gives the document of before back.
#[test]
fn the_mirror_and_the_centres_go_round_through_the_engine() {
    let mut engine = Engine::new();
    let body = engine.body_stamp();
    let mut doc: Document = serde_json::from_str(GOLDEN[0].1).expect("the skirt");
    doc.apply(&Edit::SetSymmetry { on: true }).expect("on");
    let ids: Vec<PieceId> = doc.pieces.ids().to_vec();
    for (k, kind) in [CentreKind::Fold, CentreKind::Seam, CentreKind::Open]
        .into_iter()
        .enumerate()
    {
        for curve in [CurveId::CENTRE_FRONT, CurveId::CENTRE_BACK] {
            let edge = EdgeKey {
                piece: ids[k % ids.len()],
                curve,
            };
            doc.apply(&Edit::SetEdgeCentre {
                edge,
                kind: Some(kind),
            })
            .expect("a centre");
        }
    }
    doc.apply(&Edit::SetEdgeAllowance {
        edge: EdgeKey {
            piece: ids[0],
            curve: CurveId::CENTRE_BACK,
        },
        mm: Some(15.0),
    })
    .expect("a margin on a centre");
    assert!(doc.edges.centres().len() >= 3);
    round_trip(&doc, body).expect("round trip");
    let file = write(&doc, body);
    assert!(
        file.contains("\"centres\"") && file.contains("\"symmetry\": true"),
        "{file}"
    );
    engine.submit(Command::LoadDocument { json: file.clone() });
    let u = update(&mut engine);
    assert_eq!(refusal(&u), None);
    assert_eq!(engine.document(), &doc);
    assert!(u.lines.expect("the lines section").symmetry);
    engine.submit(Command::SaveDocument {});
    engine.process();
    assert_eq!(engine.take_document(), file);
    engine.submit(Command::Undo {});
    let u = update(&mut engine);
    // Back to the new project, which has the mirror on (M3-T15).
    assert_eq!(engine.document(), &Document::new_project());
    assert!(u.lines.expect("the lines section").symmetry);
}

/// A hem opened by its fan (D59): saved, opened in another engine and saved again, the same
/// document and the same bytes, with no new schema; a hostile fan is refused as `invalid`
/// and changes nothing.
#[test]
fn a_hem_fan_goes_round_and_hostile_fans_are_refused() {
    let mut engine = Engine::new();
    let body = engine.body_stamp();
    let mut doc: Document = serde_json::from_str(GOLDEN[0].1).expect("the skirt");
    let curves = doc.lines.curve_ids().to_vec();
    for (curve, deg) in curves.iter().zip([90.0, 45.0]) {
        doc.apply(&Edit::SetHemFan {
            curve: *curve,
            deg: Some(deg),
        })
        .expect("a fan")
        .expect("an effect");
    }
    round_trip(&doc, body).expect("round trip");
    let file = write(&doc, body);
    assert!(
        file.contains("\"fans\"") && file.contains("\"schema\": 1"),
        "{file}"
    );
    engine.submit(Command::LoadDocument { json: file.clone() });
    let u = update(&mut engine);
    assert_eq!(refusal(&u), None);
    assert_eq!(engine.document(), &doc);
    engine.submit(Command::SaveDocument {});
    engine.process();
    assert_eq!(engine.take_document(), file);

    let first = format!("\"curve\": {}", curves[0].0);
    let hostile = [
        file.replacen("\"deg\": 90.0", "\"deg\": 0.0", 1),
        file.replacen("\"deg\": 90.0", "\"deg\": -90.0", 1),
        file.replacen("\"deg\": 90.0", "\"deg\": 360.5", 1),
        file.replacen("\"deg\": 90.0", "\"deg\": 1e400", 1),
        file.replacen("\"deg\": 90.0", "\"deg\": null", 1),
        file.replacen("\"deg\": 90.0", "\"deg\": \"90\"", 1),
        file.replacen("\"deg\": 90.0", "\"deg\": 90.0, \"ratio\": 2.0", 1),
        // A list that is not one, a field that does not exist.
        file.replacen("\"fans\": [", "\"fans\": 90, \"fan\": [", 1),
        file.replacen("\"fans\": [", "\"fans\": [], \"fan\": [", 1),
        file.replacen(&first, "\"curve\": 4294967294", 1),
        file.replacen(&first, "\"curve\": 4294967295", 1),
        file.replacen(&first, &format!("\"curve\": {}", curves[1].0), 1),
    ];
    for json in hostile {
        assert_ne!(json, file, "the case must change the file");
        assert!(read_project(&json, body).is_err(), "{json}");
        let before = engine.document().clone();
        let undo = engine.history().undo_len();
        engine.submit(Command::LoadDocument { json: json.clone() });
        let u = update(&mut engine);
        assert_eq!(refusal(&u), Some(DocumentRefusal::Invalid {}), "{json}");
        assert_eq!(engine.document(), &before);
        assert_eq!(engine.history().undo_len(), undo);
    }
}

/// The waistbands (M8-T14): as the closures. A document without them does not say so.
#[test]
fn bands_go_round_and_hostile_ones_are_refused() {
    let mut engine = Engine::new();
    let body = engine.body_stamp();
    let mut doc: Document = serde_json::from_str(GOLDEN[0].1).expect("the skirt");
    assert!(!write(&doc, body).contains("bands"));
    let curves = doc.lines.curve_ids().to_vec();
    for (curve, mm) in [(curves[0], 41.5), (curves[1], 80.0)] {
        doc.apply(&Edit::SetBand {
            curve,
            mm: Some(mm),
        })
        .expect("a band")
        .expect("an effect");
    }
    round_trip(&doc, body).expect("round trip");
    let file = write(&doc, body);
    assert!(file.contains("\"schema\": 1"), "{file}");
    let value: serde_json::Value = serde_json::from_str(&file).expect("JSON");
    assert_eq!(
        value["document"]["edges"]["bands"],
        serde_json::json!([
            {"curve": curves[0].0, "mm": 41.5},
            {"curve": curves[1].0, "mm": 80.0},
        ])
    );
    engine.submit(Command::LoadDocument { json: file.clone() });
    assert_eq!(refusal(&update(&mut engine)), None);
    assert_eq!(engine.document(), &doc);

    // From the UI the height goes to the step; Annulla finds the one of the file.
    engine.submit(Command::Edit {
        edit: Edit::SetBand {
            curve: curves[0],
            mm: Some(52.0),
        },
        gesture: None,
    });
    engine.process();
    assert_eq!(engine.document().edges.bands().get(curves[0]), Some(50.0));
    engine.submit(Command::Undo {});
    engine.process();
    assert_eq!(engine.document(), &doc);

    for (from, to) in [
        ("\"mm\": 41.5", "\"mm\": 19.0"),
        ("\"mm\": 41.5", "\"mm\": 81.0"),
        ("\"mm\": 41.5", "\"mm\": 1e400"),
        ("\"mm\": 41.5", "\"mm\": null"),
        ("\"mm\": 41.5", "\"mm\": 41.5, \"piece\": 1"),
        ("\"mm\": 41.5", "\"height\": 41.5"),
        ("\"bands\": [", "\"bands\": [], \"band\": ["),
        // Twice the same line.
        (
            "\"bands\": [",
            "\"bands\": [{\"curve\": 4294967293, \"mm\": 40.0},",
        ),
    ] {
        let json = file.replacen(from, to, 1);
        assert_ne!(json, file, "the case must change the file");
        engine.submit(Command::LoadDocument { json });
        let refused = refusal(&update(&mut engine));
        assert_eq!(refused, Some(DocumentRefusal::Invalid {}), "{to}");
        assert_eq!(engine.document(), &doc);
    }
}

/// The facings (M8): beside the waistband of their line, under the same schema. A document with
/// waistbands alone does not name a kind; undone and done again a facing gives back the bytes.
#[test]
fn facings_go_round_and_hostile_ones_are_refused() {
    let mut engine = Engine::new();
    let body = engine.body_stamp();
    let mut doc: Document = serde_json::from_str(GOLDEN[0].1).expect("the skirt");
    let curves = doc.lines.curve_ids().to_vec();
    let band = Edit::SetBand {
        curve: curves[0],
        mm: Some(40.0),
    };
    doc.apply(&band).expect("a band").expect("an effect");
    let before = write(&doc, body);
    assert!(!before.contains("facing"), "{before}");
    engine.submit(Command::LoadDocument {
        json: before.clone(),
    });
    // The width asked for is kept as it is: it has no steps.
    engine.submit(Command::Edit {
        edit: Edit::SetFacing {
            curve: curves[0],
            mm: Some(61.5),
        },
        gesture: None,
    });
    engine.process();
    let file = write(engine.document(), body);
    assert!(file.contains("\"schema\": 1"), "{file}");
    let value: serde_json::Value = serde_json::from_str(&file).expect("JSON");
    let c = curves[0].0;
    assert_eq!(
        value["document"]["edges"]["bands"],
        serde_json::json!([{"curve": c, "mm": 40.0}, {"curve": c, "mm": 61.5, "kind": "facing"}])
    );
    round_trip(engine.document(), body).expect("round trip");
    engine.submit(Command::Undo {});
    engine.process();
    assert_eq!(write(engine.document(), body), before);
    engine.submit(Command::Redo {});
    engine.process();
    assert_eq!(write(engine.document(), body), file);
    update(&mut engine);

    let doc = engine.document().clone();
    for (from, to) in [
        ("\"mm\": 61.5", "\"mm\": 29.9"),
        ("\"mm\": 61.5", "\"mm\": 80.1"),
        ("\"mm\": 61.5", "\"mm\": null"),
        ("\"kind\": \"facing\"", "\"kind\": \"lining\""),
    ] {
        let json = file.replacen(from, to, 1);
        assert_ne!(json, file, "the case must change the file");
        engine.submit(Command::LoadDocument { json });
        let refused = refusal(&update(&mut engine));
        assert_eq!(refused, Some(DocumentRefusal::Invalid {}), "{to}");
        assert_eq!(engine.document(), &doc);
    }
}

/// The shirt collars and the cuffs (M10): beside the others in the list of the bands, under the same
/// schema; undone and done again they give back the bytes.
#[test]
fn collars_and_cuffs_go_round_and_hostile_ones_are_refused() {
    let mut engine = Engine::new();
    let body = engine.body_stamp();
    let mut doc: Document = serde_json::from_str(GOLDEN[5].1).expect("the bodice with sleeves");
    let curves = doc.lines.curve_ids().to_vec();
    doc.apply(&Edit::SetFacing {
        curve: curves[0],
        mm: Some(60.0),
    })
    .expect("a facing")
    .expect("an effect");
    let before = write(&doc, body);
    assert!(!before.contains("collar") && !before.contains("cuff"));
    engine.submit(Command::LoadDocument {
        json: before.clone(),
    });

    // The collar takes the place of the facing in one step, that of the gesture.
    let gesture = GestureId(7);
    engine.submit(Command::Edit {
        edit: Edit::SetFacing {
            curve: curves[0],
            mm: None,
        },
        gesture: Some(gesture),
    });
    let collar = |curve, on| Command::SetCollar { curve, on, gesture };
    engine.submit(collar(curves[0], true));
    engine.submit(Command::EndGesture { gesture });
    engine.process();
    let collared = write(engine.document(), body);
    assert!(collared.contains("\"schema\": 1"), "{collared}");
    // As it already is: nothing.
    engine.submit(collar(curves[0], true));
    // That of a line that ends no sleeve does nothing; the document takes it.
    let (curve, mm) = (curves[1], Some(62.0));
    engine.submit(Command::SetCuff { curve, mm, gesture });
    engine.process();
    assert_eq!(engine.document().edges.bands().cuff(curve), None);
    let mm = Some(60.0);
    let edit = Edit::SetCuff { curve, mm };
    let put = engine.apply_line_edit(edit, None, mou_core::EditLabel::SetCuff);
    put.expect("a cuff");
    let file = write(engine.document(), body);
    let value: serde_json::Value = serde_json::from_str(&file).expect("JSON");
    assert_eq!(
        value["document"]["edges"]["bands"],
        serde_json::json!([
            {"curve": curves[0].0, "mm": 45.0, "kind": "collar"},
            {"curve": curves[1].0, "mm": 60.0, "kind": "cuff"},
        ])
    );
    round_trip(engine.document(), body).expect("round trip");
    for (step, want) in [
        (Command::Undo {}, &collared),
        (Command::Undo {}, &before),
        (Command::Redo {}, &collared),
        (Command::Redo {}, &file),
    ] {
        engine.submit(step);
        engine.process();
        assert_eq!(&write(engine.document(), body), want);
    }
    update(&mut engine);

    // A line that does not exist, and the edit the command is there for.
    let doc = engine.document().clone();
    let rejected = |engine: &mut Engine, cmd: Command| {
        engine.submit(cmd);
        let events = update(engine).events;
        events.into_iter().find_map(|e| match e {
            Event::CommandRejected { reason, .. } => Some(reason),
            _ => None,
        })
    };
    let nowhere = rejected(&mut engine, collar(CurveId(9999), true));
    assert_eq!(nowhere, Some(RejectReason::UnknownId));
    let centre = rejected(&mut engine, collar(CurveId::CENTRE_FRONT, true));
    assert_eq!(centre, Some(RejectReason::UnknownId));
    let edit = Edit::SetCollar {
        curve: curves[1],
        mm: Some(45.0),
    };
    let alone = Command::Edit {
        edit,
        gesture: None,
    };
    assert_eq!(rejected(&mut engine, alone), Some(RejectReason::Malformed));
    assert_eq!(engine.document(), &doc);

    for (from, to) in [
        ("\"mm\": 45.0", "\"mm\": 39.9"),
        ("\"mm\": 45.0", "\"mm\": 60.1"),
        ("\"mm\": 45.0", "\"mm\": null"),
        ("\"mm\": 60.0", "\"mm\": 29.9"),
        ("\"mm\": 60.0", "\"mm\": 100.1"),
        ("\"kind\": \"collar\"", "\"kind\": \"stand\""),
    ] {
        let json = file.replacen(from, to, 1);
        assert_ne!(json, file, "the case must change the file");
        engine.submit(Command::LoadDocument { json });
        let refused = refusal(&update(&mut engine));
        assert_eq!(refused, Some(DocumentRefusal::Invalid {}), "{to}");
        assert_eq!(engine.document(), &doc);
    }
}

/// The elastics (M11): the width alone is in the list of the bands, under schema 2, which the versions of
/// before say is of a newer one instead of broken; a file
/// without one has not a word of them and stays of schema 1, and undone and done again they give back the bytes.
#[test]
fn an_elastic_goes_round_and_a_hostile_one_is_refused() {
    let mut engine = Engine::new();
    let body = engine.body_stamp();
    let doc: Document = serde_json::from_str(GOLDEN[0].1).expect("the skirt");
    let curve = doc.lines.curve_ids()[0];
    let before = write(&doc, body);
    assert!(!before.contains("elastic"));
    engine.submit(Command::LoadDocument {
        json: before.clone(),
    });
    engine.process();
    let mm = Some(25.0);
    let edit = Edit::SetElastic { curve, mm };
    let put = engine.apply_line_edit(edit.clone(), None, mou_core::EditLabel::SetElastic);
    put.expect("an elastic");
    let file = write(engine.document(), body);
    assert!(file.contains("\"schema\": 2"), "{file}");
    assert!(before.contains("\"schema\": 1"), "{before}");
    let value: serde_json::Value = serde_json::from_str(&file).expect("JSON");
    let bands = &value["document"]["edges"]["bands"];
    let kept = bands.as_array().expect("a list").iter();
    let own = serde_json::json!({"curve": curve.0, "mm": 25.0, "kind": "elastic"});
    assert_eq!(kept.filter(|b| **b == own).count(), 1, "{bands}");
    round_trip(engine.document(), body).expect("round trip");
    for (step, want) in [(Command::Undo {}, &before), (Command::Redo {}, &file)] {
        engine.submit(step);
        engine.process();
        assert_eq!(&write(engine.document(), body), want);
    }
    update(&mut engine);
    let doc = engine.document().clone();
    // The edit alone would leave the garment with a zip nobody can open.
    let gesture = None;
    engine.submit(Command::Edit { edit, gesture });
    let mut rejected = update(&mut engine).events.into_iter();
    assert!(rejected.any(|e| matches!(
        e,
        Event::CommandRejected {
            reason: RejectReason::Malformed,
            ..
        }
    )));
    assert_eq!(engine.document(), &doc);
    let kind = "\"kind\": \"elastic\"";
    for (from, to) in [
        ("\"mm\": 25.0", "\"mm\": 9.9"),
        ("\"mm\": 25.0", "\"mm\": 50.1"),
        ("\"mm\": 25.0", "\"mm\": null"),
        (kind, "\"kind\": \"rubber\""),
        (kind, "\"kind\": \"elastic\", \"ratio\": 1.4"),
    ] {
        let json = file.replacen(from, to, 1);
        assert_ne!(json, file, "the case must change the file");
        engine.submit(Command::LoadDocument { json });
        let refused = refusal(&update(&mut engine));
        assert_eq!(refused, Some(DocumentRefusal::Invalid {}), "{to}");
        assert_eq!(engine.document(), &doc);
    }
}

/// The collars and the cuffs of a file are on the table with their line, whether they hold or not; one
/// that does not changes nothing of the pieces.
#[test]
fn the_collars_and_the_cuffs_of_a_file_are_on_the_table() {
    let table = |finish: &[Edit]| {
        let mut doc: Document = serde_json::from_str(GOLDEN[5].1).expect("the bodice with sleeves");
        for edit in finish {
            doc.apply(edit).expect("a finish").expect("an effect");
        }
        let mut engine = Engine::new();
        let json = write(&doc, engine.body_stamp());
        engine.submit(Command::LoadDocument { json });
        engine.submit(Command::SetMode {
            mode: mou_core::Mode::Pattern,
        });
        assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES);
        let view = engine.scene().pattern.view().clone();
        (view, engine.pattern_geometry().to_vec())
    };
    let doc: Document = serde_json::from_str(GOLDEN[5].1).expect("the bodice with sleeves");
    let lines = doc.lines.curve_ids();
    let mm = Some(45.0);
    let collars: Vec<Edit> = (lines.iter())
        .map(|&curve| Edit::SetCollar { curve, mm })
        .collect();
    let (view, geometry) = table(&collars);
    let (plain, plain_geometry) = table(&[]);
    assert_eq!(geometry, plain_geometry);
    assert_eq!((view.extras, view.sewing), (plain.extras, plain.sewing));
    let said: Vec<_> = view.collars.iter().map(|c| (c.curve, c.problem)).collect();
    // The neckline, of a garment that opens behind, and all the others.
    let all = lines.iter().map(|&curve| {
        let neck = plain.collarable.contains(&curve);
        let why = [CollarProblem::NotNeckline, CollarProblem::NotFront];
        (curve, Some(why[usize::from(neck)]))
    });
    let table_lines = |c: &(CurveId, _)| said.iter().any(|(on, _)| *on == c.0);
    assert_eq!(said, all.filter(table_lines).collect::<Vec<_>>());
    assert!(said.contains(&(plain.collarable[0], Some(CollarProblem::NotFront))));

    let mm = Some(60.0);
    let cuffs: Vec<Edit> = (lines.iter())
        .map(|&curve| Edit::SetCuff { curve, mm })
        .collect();
    let (view, _) = table(&cuffs);
    let held = view.cuffs.iter().filter(|c| c.problem.is_none());
    let held: Vec<_> = held.map(|c| c.curve).collect();
    assert_eq!(held, view.cuffable, "the ends of the sleeves");
    assert_eq!(held.len(), 1);
    assert!(view.cuffs.iter().all(|c| lines.contains(&c.curve)));
}

/// A file written before there were slits (M8, "Tappa spacco"), its zip with and without its
/// kind, opens as it did and is saved with the same bytes; a slit goes beside the zip of its
/// line, under the same schema, and without a length or twice on a line it is refused.
#[test]
fn a_file_of_before_the_slits_opens_and_a_slit_goes_round() {
    let mut engine = Engine::new();
    let body = engine.body_stamp();
    let mut doc: Document = serde_json::from_str(GOLDEN[0].1).expect("the skirt");
    let curve = doc.lines.curve_ids()[0];
    let zip = Closure {
        from: ClosureFrom::Start,
        mm: Some(200.0),
        kind: ClosureKind::Zip,
    };
    let put = |doc: &mut Document, edit: Edit| {
        doc.apply(&edit).expect("valid").expect("an effect");
    };
    let closure = Some(zip);
    put(&mut doc, Edit::SetClosure { curve, closure });
    let of = |entries: &serde_json::Value| {
        let mut value: serde_json::Value = serde_json::from_str(&write(&doc, body)).expect("JSON");
        value["document"]["edges"]["closures"] = entries.clone();
        value.to_string()
    };
    let c = curve.0;
    // As the version before wrote it.
    let old = serde_json::json!([{"curve": c, "from": "start", "mm": 200.0, "kind": "zip"}]);
    let no_kind = serde_json::json!([{"curve": c, "from": "start", "mm": 200.0}]);
    for entries in [&old, &no_kind] {
        engine.submit(Command::LoadDocument { json: of(entries) });
        assert_eq!(refusal(&update(&mut engine)), None);
        assert_eq!(engine.document(), &doc);
        let again: serde_json::Value =
            serde_json::from_str(&write(engine.document(), body)).expect("JSON");
        assert_eq!(again["document"]["edges"]["closures"], old);
    }

    let (from, mm) = (ClosureFrom::End, 180.0);
    let slit = serde_json::json!({"curve": c, "from": "end", "mm": 180.0, "kind": "slit"});
    let mut with = doc.clone();
    let of_slit = Some(mou_core::Slit { from, mm });
    put(
        &mut with,
        Edit::SetSlit {
            curve,
            slit: of_slit,
        },
    );
    round_trip(&with, body).expect("round trip");
    let both = serde_json::json!([old[0], slit]);
    engine.submit(Command::LoadDocument { json: of(&both) });
    assert_eq!(refusal(&update(&mut engine)), None);
    assert_eq!(engine.document(), &with);

    let whole = serde_json::json!({"curve": c, "from": "end", "mm": null, "kind": "slit"});
    for hostile in [
        serde_json::json!([whole]),
        serde_json::json!([slit, slit]),
        serde_json::json!([slit, old[0]]),
    ] {
        engine.submit(Command::LoadDocument { json: of(&hostile) });
        assert!(refusal(&update(&mut engine)).is_some(), "{hostile}");
        assert_eq!(engine.document(), &with);
    }
}

/// The closures (M8-T08): saved, opened in another engine and saved again, the same document
/// and the same bytes, with no new schema; a hostile one is refused as `invalid` and changes
/// nothing. A length off the step of the commands is kept, and Annulla gives it back.
#[test]
fn closures_go_round_and_hostile_ones_are_refused() {
    let zip = |from, mm| Closure {
        from,
        mm,
        kind: ClosureKind::Zip,
    };
    let mut engine = Engine::new();
    let body = engine.body_stamp();
    let mut doc: Document = serde_json::from_str(GOLDEN[0].1).expect("the skirt");
    let curves = doc.lines.curve_ids().to_vec();
    let odd = zip(ClosureFrom::Start, Some(223.5));
    for (curve, closure) in [(curves[0], odd), (curves[1], zip(ClosureFrom::End, None))] {
        let closure = Some(closure);
        doc.apply(&Edit::SetClosure { curve, closure })
            .expect("a closure")
            .expect("an effect");
    }
    round_trip(&doc, body).expect("round trip");
    let file = write(&doc, body);
    assert!(file.contains("\"schema\": 1"), "{file}");
    let value: serde_json::Value = serde_json::from_str(&file).expect("JSON");
    assert_eq!(
        value["document"]["edges"]["closures"],
        serde_json::json!([
            {"curve": curves[0].0, "from": "start", "mm": 223.5, "kind": "zip"},
            {"curve": curves[1].0, "from": "end", "mm": null, "kind": "zip"},
        ])
    );
    engine.submit(Command::LoadDocument { json: file.clone() });
    let u = update(&mut engine);
    assert_eq!(refusal(&u), None);
    assert_eq!(engine.document(), &doc);

    // From the UI the length goes to the centimetre; Annulla finds the one of the file.
    engine.submit(Command::Edit {
        edit: Edit::SetClosure {
            curve: curves[0],
            closure: Some(zip(ClosureFrom::Start, Some(187.0))),
        },
        gesture: None,
    });
    engine.process();
    assert_eq!(
        engine.document().edges.closures().get(curves[0]),
        Some(zip(ClosureFrom::Start, Some(190.0)))
    );
    engine.submit(Command::Undo {});
    engine.process();
    assert_eq!(engine.document(), &doc);

    let first = format!("\"curve\": {},\n          \"from\"", curves[0].0);
    let curve = |id: u32| file.replacen(&first, &format!("\"curve\": {id},\"from\""), 1);
    let hostile = [
        file.replacen("\"mm\": 223.5", "\"mm\": 0.0", 1),
        file.replacen("\"mm\": 223.5", "\"mm\": -0.0", 1),
        file.replacen("\"mm\": 223.5", "\"mm\": -220.0", 1),
        file.replacen("\"mm\": 223.5", "\"mm\": 1e400", 1),
        file.replacen("\"mm\": 223.5", "\"mm\": \"220\"", 1),
        file.replacen("\"mm\": 223.5,", "", 1),
        file.replacen("\"mm\": 223.5", "\"mm\": 223.5, \"piece\": 1", 1),
        file.replacen("\"from\": \"start\"", "\"from\": \"top\"", 1),
        file.replacen("\"from\": \"start\",", "", 1),
        file.replacen("\"kind\": \"zip\"", "\"kind\": \"buttons\"", 1),
        file.replacen("\"kind\": \"zip\"", "\"kind\": null", 1),
        file.replacen("\"closures\": [", "\"closures\": 1, \"closure\": [", 1),
        file.replacen("\"closures\": [", "\"closures\": [], \"closure\": [", 1),
        // Two on one line, out of order, no line at all.
        curve(curves[1].0),
        curve(CurveId::CENTRE_BACK.0),
        curve(u32::MAX),
    ];
    for json in hostile {
        assert_ne!(json, file, "the case must change the file");
        let before = engine.document().clone();
        let undo = engine.history().undo_len();
        engine.submit(Command::LoadDocument { json: json.clone() });
        let u = update(&mut engine);
        assert_eq!(refusal(&u), Some(DocumentRefusal::Invalid {}), "{json}");
        assert_eq!(engine.document(), &before);
        assert_eq!(engine.history().undo_len(), undo);
    }
}

/// The ease of a garment (M3-T31a): saved, opened in another engine and saved again, the same
/// document and the same bytes, with no new schema; the body of the engine takes it. An ease
/// set back to 0 leaves the file as it was without. A hostile `fit` is refused as `invalid`
/// and changes nothing.
#[test]
fn an_ease_goes_round_and_hostile_fits_are_refused() {
    let mut engine = Engine::new();
    let body = engine.body_stamp();
    let bare: Document = serde_json::from_str(GOLDEN[1].1).expect("the bodice");
    let mut doc = bare.clone();
    doc.apply(&Edit::SetEase { mm: 12.5 })
        .expect("an ease")
        .expect("an effect");
    round_trip(&doc, body).expect("round trip");
    let file = write(&doc, body);
    assert!(
        file.contains("\"fit\": {\n      \"easeMm\": 12.5\n    }")
            && file.contains("\"schema\": 1"),
        "{file}"
    );
    engine.submit(Command::LoadDocument { json: file.clone() });
    let u = update(&mut engine);
    assert_eq!(refusal(&u), None);
    assert_eq!(engine.document(), &doc);
    assert_eq!(engine.scene().body.ease_mm(), 12.5);
    assert_eq!(u.avatar.expect("the avatar section").ease_mm, 12.5);
    engine.submit(Command::SaveDocument {});
    engine.process();
    assert_eq!(engine.take_document(), file);
    // Back to no ease: the bytes of the file without.
    let mut none = doc.clone();
    none.apply(&Edit::SetEase { mm: 0.0 })
        .expect("no ease")
        .expect("an effect");
    assert_eq!(write(&none, body), write(&bare, body));

    let field = "\"easeMm\": 12.5";
    // Above the largest ease (20 mm, M3-T30): refused with the reason, not clamped.
    let wide = file.replacen(field, "\"easeMm\": 35", 1);
    let why = read_project(&wide, body)
        .expect_err("35 mm is too much")
        .to_string();
    assert!(
        why.contains("easeMm 35") && why.contains("0 to 20 mm"),
        "{why}"
    );
    let hostile = [
        wide,
        file.replacen(field, "\"easeMm\": 20.5", 1),
        file.replacen(field, "\"easeMm\": 40", 1),
        file.replacen(field, "\"easeMm\": -0.5", 1),
        file.replacen(field, "\"easeMm\": 1e400", 1),
        file.replacen(field, "\"easeMm\": 1e39", 1),
        file.replacen(field, "\"easeMm\": null", 1),
        file.replacen(field, "\"easeMm\": \"12.5\"", 1),
        file.replacen(field, "\"easeMm\": [12.5]", 1),
        file.replacen(field, "\"easeMm\": 12.5, \"formMm\": 1", 1),
        file.replacen(field, "\"ease\": 12.5", 1),
        file.replacen(field, "", 1),
        file.replacen("\"fit\": {", "\"fit\": 12.5, \"fat\": {", 1),
        file.replacen("\"fit\": {", "\"fit\": null, \"fat\": {", 1),
        file.replacen("\"fit\": {", "\"fit\": {}, \"fit\": {", 1),
    ];
    for json in hostile {
        assert_ne!(json, file, "the case must change the file");
        assert!(read_project(&json, body).is_err(), "{json}");
        let before = engine.document().clone();
        let undo = engine.history().undo_len();
        engine.submit(Command::LoadDocument { json: json.clone() });
        let u = update(&mut engine);
        assert_eq!(refusal(&u), Some(DocumentRefusal::Invalid {}), "{json}");
        assert_eq!(engine.document(), &before);
        assert_eq!(engine.history().undo_len(), undo);
    }
}

/// The fabric of a garment (M4-T22, D72): saved, opened in another engine and saved again,
/// the same document and the same bytes, with no new schema; the avatar section says it.
/// Tela set back leaves the file byte for byte as it was before the fabric existed
/// (criterion 6 of M4). An unknown fabric is refused as `invalid` with a readable reason,
/// never a panic, and changes nothing.
#[test]
fn a_fabric_goes_round_and_unknown_fabrics_are_refused() {
    let mut engine = Engine::new();
    let body = engine.body_stamp();
    let bare: Document = serde_json::from_str(GOLDEN[0].1).expect("the skirt");
    let mut doc = bare.clone();
    doc.apply(&Edit::SetFabric {
        fabric: FabricPreset::Seta,
    })
    .expect("a fabric")
    .expect("an effect");
    round_trip(&doc, body).expect("round trip");
    let file = write(&doc, body);
    assert!(
        file.contains("\"fabric\": \"seta\"") && file.contains("\"schema\": 1"),
        "{file}"
    );
    engine.submit(Command::LoadDocument { json: file.clone() });
    let u = update(&mut engine);
    assert_eq!(refusal(&u), None);
    assert_eq!(engine.document(), &doc);
    assert_eq!(
        u.avatar.expect("the avatar section").fabric,
        FabricPreset::Seta
    );
    engine.submit(Command::SaveDocument {});
    engine.process();
    assert_eq!(engine.take_document(), file);
    // Back to Tela: the bytes of the file without, and of the file of before M4-T22.
    let mut tela = doc.clone();
    tela.apply(&Edit::SetFabric {
        fabric: FabricPreset::Tela,
    })
    .expect("tela")
    .expect("an effect");
    assert_eq!(write(&tela, body), write(&bare, body));
    let mut again = serde_json::to_string_pretty(&tela).expect("serializes");
    again.push('\n');
    assert_eq!(again, GOLDEN[0].1);

    let field = "\"fabric\": \"seta\"";
    let unknown = file.replacen(field, "\"fabric\": \"cotone\"", 1);
    let why = read_project(&unknown, body)
        .expect_err("an unknown fabric")
        .to_string();
    assert!(
        why.contains("unknown variant `cotone`") && why.contains("`seta`"),
        "{why}"
    );
    let hostile = [
        unknown,
        file.replacen(field, "\"fabric\": \"Seta\"", 1),
        file.replacen(field, "\"fabric\": \"\"", 1),
        file.replacen(field, "\"fabric\": null", 1),
        file.replacen(field, "\"fabric\": 2", 1),
        file.replacen(field, "\"fabric\": [\"seta\"]", 1),
        file.replacen(field, "\"fabric\": {\"seta\": 1}", 1),
        file.replacen(field, "\"fabric\": \"seta\", \"fabric\": \"lana\"", 1),
    ];
    for json in hostile {
        assert_ne!(json, file, "the case must change the file");
        assert!(read_project(&json, body).is_err(), "{json}");
        let before = engine.document().clone();
        let undo = engine.history().undo_len();
        engine.submit(Command::LoadDocument { json: json.clone() });
        let u = update(&mut engine);
        assert_eq!(refusal(&u), Some(DocumentRefusal::Invalid {}), "{json}");
        assert_eq!(engine.document(), &before);
        assert_eq!(engine.history().undo_len(), undo);
    }
}

#[test]
fn a_newer_schema_and_another_body_are_refused() {
    let mut engine = Engine::new();
    let body = engine.body_stamp();
    let doc = read_project(GOLDEN[0].1, body).expect("the skirt");
    let file = write(&doc, body);
    let cases = [
        (
            file.replacen("\"schema\": 1", "\"schema\": 3", 1),
            DocumentRefusal::Newer { schema: 3 },
        ),
        (
            write(
                &doc,
                BodyStamp {
                    topology: body.topology ^ 1,
                    ..body
                },
            ),
            DocumentRefusal::OtherBody {},
        ),
        (
            write(
                &doc,
                BodyStamp {
                    base: body.base + 1,
                    ..body
                },
            ),
            DocumentRefusal::OtherBody {},
        ),
        (
            GOLDEN[0].1.replacen("\"base\": 1", "\"base\": 7", 1),
            DocumentRefusal::OtherBody {},
        ),
        (
            "{\"pdf\": true}".to_owned(),
            DocumentRefusal::NotAProject {},
        ),
        ("%PDF-1.7".to_owned(), DocumentRefusal::NotAProject {}),
        (
            file.replacen("\"face\": ", "\"face\": 99999", 1),
            DocumentRefusal::Invalid {},
        ),
    ];
    for (json, want) in cases {
        for example in [false, true] {
            let before = engine.document().clone();
            let undo = engine.history().undo_len();
            engine.submit(if example {
                Command::OpenExample { json: json.clone() }
            } else {
                Command::LoadDocument { json: json.clone() }
            });
            let u = update(&mut engine);
            assert_eq!(refusal(&u), Some(want), "{}", &json[..json.len().min(200)]);
            assert_eq!(engine.document(), &before);
            assert_eq!(engine.history().undo_len(), undo);
        }
    }
    // The same file, as it is, opens: one undo step.
    engine.submit(Command::LoadDocument { json: file });
    let u = update(&mut engine);
    assert_eq!(refusal(&u), None);
    assert_eq!(engine.document(), &doc);
    assert!(engine.history().can_undo());
}

#[test]
fn saving_is_no_undo_step() {
    let mut engine = Engine::new();
    engine.submit(Command::LoadDocument {
        json: GOLDEN[1].1.to_owned(),
    });
    update(&mut engine);
    // A measurement dragged, and a save in the middle of the drag (the autosave of a UI
    // that does not wait): the drag stays one step.
    let gesture = GestureId(5);
    let drag = |value_mm| Command::Edit {
        edit: Edit::SetMeasurement {
            key: Measurement::Waist,
            value_mm,
        },
        gesture: Some(gesture),
    };
    engine.submit(drag(721.0));
    update(&mut engine);
    let (undo, redo) = (engine.history().undo_len(), engine.history().redo_len());
    let label = engine.history().undo_label();
    let before = engine.document().clone();
    engine.submit(Command::SaveDocument {});
    let u = update(&mut engine);
    assert_eq!(engine.document(), &before);
    assert_eq!(engine.history().undo_len(), undo);
    assert_eq!(engine.history().redo_len(), redo);
    assert_eq!(engine.history().undo_label(), label);
    assert_eq!(u.history, None, "the history section does not change");
    let bytes = u
        .events
        .iter()
        .find_map(|e| match *e {
            Event::DocumentReady { bytes } => Some(bytes),
            _ => None,
        })
        .expect("documentReady");
    let file = engine.take_document();
    assert_eq!(usize::try_from(bytes).expect("small"), file.len());
    assert_eq!(engine.take_document(), "", "handed over once");
    assert_eq!(read_project(&file, engine.body_stamp()), Ok(before));
    engine.submit(drag(722.0));
    engine.submit(Command::EndGesture { gesture });
    update(&mut engine);
    assert_eq!(engine.history().undo_len(), undo, "the drag merged");
    engine.submit(Command::Undo {});
    update(&mut engine);
    assert_eq!(
        engine
            .document()
            .avatar
            .measurements
            .get(Measurement::Waist),
        720.0
    );
    // The file saved in the middle of the drag reopens as it was then.
    engine.submit(Command::Redo {});
    engine.submit(Command::LoadDocument { json: file });
    update(&mut engine);
    assert_eq!(
        engine
            .document()
            .avatar
            .measurements
            .get(Measurement::Waist),
        721.0
    );
}

/// A small deterministic generator (xorshift64*).
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn below(&mut self, n: usize) -> usize {
        usize::try_from(self.next() % u64::try_from(n).expect("small")).expect("small")
    }
}

/// `file` damaged in one of many ways.
fn hostile(file: &str, rng: &mut Rng) -> String {
    const FRAGMENTS: [&str; 16] = [
        "null",
        "true",
        "-1",
        "1e999",
        "18446744073709551616",
        "\"\"",
        "\"\\ud800\"",
        "[]",
        "{}",
        "0.5",
        "\"moulage-project\"",
        "{\"format\":\"moulage-project\",\"schema\":1}",
        "\"ffffffffffffffff\"",
        "4294967296",
        "-0.0",
        "\"\\u0000\"",
    ];
    let bytes = file.as_bytes();
    let at = |rng: &mut Rng| {
        let mut i = rng.below(bytes.len());
        while !file.is_char_boundary(i) {
            i -= 1;
        }
        i
    };
    match rng.below(7) {
        // Cut short.
        0 => file[..at(rng)].to_owned(),
        // A character dropped.
        1 => {
            let i = at(rng);
            let mut s = file.to_owned();
            if i < s.len() {
                s.remove(i);
            }
            s
        }
        // A value replaced, after a colon.
        2 | 3 => {
            let colons: Vec<usize> = file.match_indices(": ").map(|(i, _)| i + 2).collect();
            let i = colons[rng.below(colons.len())];
            let end = file[i..].find([',', '\n']).map_or(file.len(), |k| i + k);
            let frag = FRAGMENTS[rng.below(FRAGMENTS.len())];
            format!("{}{frag}{}", &file[..i], &file[end..])
        }
        // A digit changed.
        4 => {
            let digits: Vec<usize> = file
                .bytes()
                .enumerate()
                .filter(|(_, b)| b.is_ascii_digit())
                .map(|(i, _)| i)
                .collect();
            let i = digits[rng.below(digits.len())];
            let d = char::from(b'0' + u8::try_from(rng.below(10)).expect("small"));
            format!("{}{d}{}", &file[..i], &file[i + 1..])
        }
        // Deep nesting.
        5 => {
            let n = 1 + rng.below(4000);
            format!(
                "{{\"format\":\"moulage-project\",\"schema\":1,\"document\":{}{}}}",
                "[".repeat(n),
                "]".repeat(n)
            )
        }
        // A key renamed or duplicated.
        _ => {
            let keys: Vec<usize> = file.match_indices("\": ").map(|(i, _)| i).collect();
            let i = keys[rng.below(keys.len())];
            if rng.below(2) == 0 {
                format!("{}x{}", &file[..i], &file[i..])
            } else {
                format!("{{\"schema\": 1, {}", &file[1..])
            }
        }
    }
}

#[test]
fn hostile_files_never_panic_and_change_nothing() {
    let mut engine = Engine::new();
    let body = engine.body_stamp();
    let files: Vec<String> = GOLDEN
        .iter()
        .flat_map(|(_, text)| {
            let doc = read_project(text, body).expect("a golden");
            // With an ease and a fabric too (M3-T31a, M4-T22): the hostile cases reach
            // `fit` and `fabric`.
            let mut eased = doc.clone();
            eased.apply(&Edit::SetEase { mm: 10.0 }).expect("an ease");
            eased
                .apply(&Edit::SetFabric {
                    fabric: FabricPreset::Jersey,
                })
                .expect("a fabric");
            [write(&doc, body), (*text).to_owned(), write(&eased, body)]
        })
        .collect();
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    let (mut refused, mut opened) = (0, 0);
    for k in 0..2000 {
        let json = hostile(&files[k % files.len()], &mut rng);
        let read = read_project(&json, body);
        let before = engine.document().clone();
        engine.submit(Command::LoadDocument { json: json.clone() });
        // The commands only: the scene would recompute every garment that opens.
        engine.process_commands();
        let u: UiUpdate = engine
            .write_update_json()
            .map(|j| serde_json::from_str(j).expect("an update"))
            .unwrap_or_default();
        match (read, refusal(&u)) {
            (Err(err), Some(why)) => {
                refused += 1;
                assert_eq!(why, DocumentRefusal::from(&err), "{k}");
                assert_eq!(engine.document(), &before, "{k}");
            }
            (Ok(doc), None) => {
                opened += 1;
                assert_eq!(engine.document(), &doc, "{k}");
            }
            // Read, but an anchor or a seed off the body.
            (Ok(_), Some(why)) => {
                refused += 1;
                assert_eq!(why, DocumentRefusal::Invalid {}, "{k}");
                assert_eq!(engine.document(), &before, "{k}");
            }
            (Err(err), None) => panic!("{k}: {err} but opened"),
        }
    }
    assert!(
        refused > 1000 && opened > 50,
        "{refused} refused, {opened} opened"
    );
    assert!(matches!(
        read_project("{\"a\":", body),
        Err(FileError::NotJson(_))
    ));
}

/// The pieces, allowances and drops of a generated document.
fn add_pieces(
    doc: &mut Document,
    pieces: Vec<(u32, String, bool)>,
    allowances: Vec<(usize, usize, Option<f64>)>,
    drops: Vec<(usize, f64)>,
) {
    for (i, (face, name, pair)) in pieces.into_iter().enumerate() {
        let id = PieceId(u32::try_from(i).expect("small"));
        let seed = Anchor {
            face,
            u: 0.25,
            v: 0.25,
        };
        let _ = doc.apply(&Edit::AddPiece {
            id,
            seed,
            name: Box::new(name),
        });
        if pair {
            let _ = doc.apply(&Edit::SetPieceCopies {
                id,
                copies: Copies::MirroredPair,
            });
        }
    }
    for (curve, piece, mm) in allowances {
        let edge = EdgeKey {
            piece: PieceId(u32::try_from(piece).expect("small")),
            curve: CurveId(u32::try_from(curve).expect("small")),
        };
        let _ = doc.apply(&Edit::SetEdgeAllowance { edge, mm });
    }
    for (curve, mm) in drops {
        let _ = doc.apply(&Edit::SetCurveDrop {
            curve: CurveId(u32::try_from(curve).expect("small")),
            mm,
        });
    }
}

/// The mirror and the kinds of the centre edges of a generated document (M3-T11): the
/// centres set with the mirror on, which then stays on or goes off (the settings stay).
fn add_centres(
    doc: &mut Document,
    on: bool,
    centres: Vec<(usize, bool, Option<CentreKind>, Option<f64>)>,
) {
    doc.apply(&Edit::SetSymmetry { on: true })
        .expect("a switch");
    for (piece, back, kind, mm) in centres {
        let edge = EdgeKey {
            piece: PieceId(u32::try_from(piece).expect("small")),
            curve: if back {
                CurveId::CENTRE_BACK
            } else {
                CurveId::CENTRE_FRONT
            },
        };
        let _ = doc.apply(&Edit::SetEdgeCentre { edge, kind });
        let _ = doc.apply(&Edit::SetEdgeAllowance { edge, mm });
    }
    doc.apply(&Edit::SetSymmetry { on }).expect("a switch");
}

/// The openings and the gathered edges of a generated document (M3-T23), the hem fans
/// (D59), the closures (M8-T08).
fn add_spreads(
    doc: &mut Document,
    spreads: Vec<(usize, usize, Option<f64>, bool)>,
    fans: Vec<(usize, Option<f64>)>,
    closures: Vec<(usize, bool, Option<f64>)>,
) {
    for (curve, piece, ratio, on) in spreads {
        let edge = EdgeKey {
            piece: PieceId(u32::try_from(piece).expect("small")),
            curve: CurveId(u32::try_from(curve).expect("small")),
        };
        let _ = doc.apply(&Edit::SetEdgeSpread { edge, ratio });
        let _ = doc.apply(&Edit::SetEdgeGathered { edge, on });
    }
    for (curve, deg) in fans {
        let curve = CurveId(u32::try_from(curve).expect("small"));
        let _ = doc.apply(&Edit::SetHemFan { curve, deg });
    }
    for (curve, end, mm) in closures {
        let closure = Some(Closure {
            from: if end {
                ClosureFrom::End
            } else {
                ClosureFrom::Start
            },
            mm,
            kind: ClosureKind::Zip,
        });
        let curve = CurveId(u32::try_from(curve).expect("small"));
        let _ = doc.apply(&Edit::SetClosure { curve, closure });
    }
}

fn centre_kind() -> impl Strategy<Value = Option<CentreKind>> {
    prop_oneof![
        Just(None),
        Just(Some(CentreKind::Fold)),
        Just(Some(CentreKind::Seam)),
        Just(Some(CentreKind::Open)),
    ]
}

/// Any document the edits can make: measurements, form and ease to the last bit, the fabric, nodes,
/// curves, pieces with any name, allowances, drops and copies, the mirror and the centres,
/// the openings, the gathered edges, the hem fans and the closures.
// One strategy for every part of a document: the fabric (M4-T22) took it over 100 lines.
#[allow(clippy::too_many_lines)]
fn document() -> impl Strategy<Value = Document> {
    (
        proptest::collection::vec(0.0..=1.0_f64, Measurement::COUNT),
        (
            0.0..=1.0_f32,
            prop_oneof![Just(0.0_f32), 0.0..=mou_core::EASE_MAX_MM],
            proptest::sample::select(FabricPreset::ALL.to_vec()),
        ),
        proptest::collection::vec((0..60_000_u32, 0.0..=1.0_f32, 0.0..=1.0_f32), 0..24),
        proptest::collection::vec(
            (
                any::<bool>(),
                proptest::collection::vec(0..24_usize, 2..6),
                any::<bool>(),
            ),
            0..10,
        ),
        proptest::collection::vec((0..60_000_u32, "\\PC{0,40}", any::<bool>()), 0..6),
        proptest::collection::vec(
            (
                0..10_usize,
                0..6_usize,
                proptest::option::of(0.0..=50.0_f64),
            ),
            0..8,
        ),
        proptest::collection::vec((0..10_usize, 0.0..=1500.0_f64), 0..4),
        any::<bool>(),
        proptest::collection::vec(
            (
                0..6_usize,
                any::<bool>(),
                centre_kind(),
                proptest::option::of(0.0..=50.0_f64),
            ),
            0..5,
        ),
        (
            proptest::collection::vec(
                (
                    0..10_usize,
                    0..6_usize,
                    proptest::option::of(1.0..=6.0_f64),
                    any::<bool>(),
                ),
                0..5,
            ),
            proptest::collection::vec((0..10_usize, proptest::option::of(0.0..=360.0_f64)), 0..4),
            proptest::collection::vec(
                (
                    0..10_usize,
                    any::<bool>(),
                    proptest::option::of(0.0..=2000.0_f64),
                ),
                0..4,
            ),
        ),
    )
        .prop_map(
            |(fractions, form, nodes, curves, pieces, allowances, drops, on, centres, opens)| {
                let mut doc = Document::default();
                for (key, t) in Measurement::ALL.into_iter().zip(&fractions) {
                    let spec = key.spec();
                    let value_mm = (spec.min_mm + t * (spec.max_mm - spec.min_mm))
                        .clamp(spec.min_mm, spec.max_mm);
                    doc.apply(&Edit::SetMeasurement { key, value_mm })
                        .expect("in range");
                }
                let (form, ease, fabric) = form;
                doc.apply(&Edit::SetForm { amount: form })
                    .expect("in range");
                doc.apply(&Edit::SetEase { mm: ease }).expect("in range");
                doc.apply(&Edit::SetFabric { fabric }).expect("a preset");
                for (i, &(face, u, v)) in nodes.iter().enumerate() {
                    let at = Anchor {
                        face,
                        u,
                        v: v * (1.0 - u),
                    };
                    let _ = doc.apply(&Edit::AddNode {
                        id: NodeId(u32::try_from(i).expect("small")),
                        at,
                    });
                }
                for (i, (geodesic, picks, closed)) in curves.into_iter().enumerate() {
                    let mut nodes: Vec<NodeId> = picks
                        .into_iter()
                        .map(|k| NodeId(u32::try_from(k).expect("small")))
                        .collect();
                    nodes.dedup();
                    if closed && nodes.len() > 2 {
                        nodes.push(nodes[0]);
                    }
                    let kind = if geodesic {
                        CurveKind::Geodesic
                    } else {
                        CurveKind::Spline
                    };
                    let _ = doc.apply(&Edit::AddCurve {
                        id: CurveId(u32::try_from(i).expect("small")),
                        kind,
                        nodes,
                    });
                }
                add_pieces(&mut doc, pieces, allowances, drops);
                add_centres(&mut doc, on, centres);
                add_spreads(&mut doc, opens.0, opens.1, opens.2);
                doc
            },
        )
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 500,
        ..ProptestConfig::default()
    })]

    /// Any document: written, read and written again, the same document and the same bytes
    /// (`float_roundtrip`, M2 review m5).
    #[test]
    fn any_document_goes_round_byte_for_byte(doc in document()) {
        let body = BodyStamp { base: 1, topology: 0x00ff_00ff_1234_5678 };
        let done = round_trip(&doc, body);
        prop_assert!(done.is_ok(), "{:?}", done);
    }
}
