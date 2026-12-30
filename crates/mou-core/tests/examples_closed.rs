//! The garments of the menu Esempi that open finished at the waist (M8-T19): trousers with a zip
//! down the left side, a straight skirt and a wheel skirt with one at the centre back, each with
//! its waistband. `tests/golden/<garment>/esempio.json` is the golden garment beside it with only
//! that added, so the golden files stay as they were for the tests of the geometry.
//!
//! From M10 also the blouse and the shirt dress, with their collar on.
//!
//! With `MOU_EXAMPLES_WRITE=1` the files are written again from the golden ones.

use mou_core::scene::entry::Verdict;
use mou_core::{
    Closure, ClosureFrom, ClosureKind, ClosurePlace, Command, CurveId, Document, Edit, Engine,
    GestureId, Mode, Paper, PrintWarning,
};

/// The two buttoned garments that open with their shirt collar (M10).
const COLLARED: [&str; 2] = ["camicetta", "abito-chemisier"];
/// The neckline: the first line drawn, in both.
const NECK: CurveId = CurveId(0);
const SIZES: [u32; 9] = [38, 40, 42, 44, 46, 48, 50, 52, 54];
/// The waist: the first line drawn in all.
const WAIST: CurveId = CurveId(0);
const BAND_MM: f64 = 40.0;

/// A garment, the line of its zip, how long, and which place that is. The lengths are of zips on
/// sale that let the wearer in at the nine sizes: at 160 mm neither the trousers (52, 54) nor the
/// straight skirt do, and in the trousers 200 mm end within 20 mm of the next seam.
const EXAMPLES: [(&str, CurveId, f64, ClosurePlace); 3] = [
    ("pantaloni", CurveId(2), 180.0, ClosurePlace::Left),
    (
        "gonna-piega",
        CurveId::CENTRE_BACK,
        250.0,
        ClosurePlace::CentreBack,
    ),
    (
        "gonna-ruota",
        CurveId::CENTRE_BACK,
        200.0,
        ClosurePlace::CentreBack,
    ),
];

fn path(name: &str, file: &str) -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/golden")
        .join(name)
        .join(file)
}

fn read(name: &str, file: &str) -> String {
    let path = path(name, file);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// The example made from the golden garment with the edits of the user.
fn recipe(name: &str, zip: CurveId, mm: f64) -> String {
    let mut engine = Engine::new();
    engine.submit(Command::LoadDocument {
        json: read(name, "project.json"),
    });
    let closure = Some(Closure {
        from: ClosureFrom::Start,
        mm: Some(mm),
        kind: ClosureKind::Zip,
    });
    let zip = Edit::SetClosure {
        curve: zip,
        closure,
    };
    let band = Edit::SetBand {
        curve: WAIST,
        mm: Some(BAND_MM),
    };
    for edit in [zip, band] {
        engine.submit(Command::Edit {
            edit,
            gesture: None,
        });
    }
    engine.process();
    let mut json = serde_json::to_string_pretty(engine.document()).expect("a document");
    json.push('\n');
    json
}

/// The files are the golden garments with a zip and a band, and nothing else.
#[test]
fn an_example_is_its_golden_garment_closed() {
    for (name, zip, mm, _) in EXAMPLES {
        let json = recipe(name, zip, mm);
        if std::env::var_os("MOU_EXAMPLES_WRITE").is_some() {
            std::fs::write(path(name, "esempio.json"), &json).expect("written");
        }
        assert!(read(name, "esempio.json") == json, "{name}: not the recipe");
        let doc: Document = serde_json::from_str(&json).expect("a document");
        assert_eq!(doc.edges.closures().iter().count(), 1, "{name}");
        assert_eq!(doc.edges.bands().get(WAIST), Some(BAND_MM), "{name}");
    }
}

/// Opened from the menu at every size: ready to print, the zip and the band as asked, and one
/// gets in.
#[test]
fn an_example_is_ready_at_every_size() {
    for (name, zip, mm, place) in EXAMPLES {
        for size in SIZES {
            let what = format!("{name} {size}");
            let mut engine = Engine::new();
            engine.submit(Command::ApplySize {
                size,
                gesture: GestureId(1),
            });
            engine.submit(Command::OpenExample {
                json: read(name, "esempio.json"),
            });
            engine.submit(Command::SetMode {
                mode: Mode::Pattern,
            });
            for paper in [Paper::A4, Paper::A0] {
                engine.submit(Command::PreviewPrint {
                    paper: Some(paper),
                    sizes: Box::default(),
                });
                assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES, "{what}");
                let view = engine.scene().pattern.view();
                let pages = view.pages.as_ref().expect("a preview");
                assert_eq!(pages.blocked, None, "{what}");
                // As the golden garment: where it is snug on the body.
                let snug = |w: &PrintWarning| matches!(w, PrintWarning::Snug { .. });
                assert!(
                    pages.warnings.iter().all(snug),
                    "{what}: {:?}",
                    pages.warnings
                );
            }
            let pattern = &engine.scene().pattern;
            let view = pattern.view();
            let entry = pattern.entry().expect("a garment");
            assert!(
                matches!(entry.verdict, Verdict::Yes | Verdict::Just),
                "{what}: {entry:?}"
            );
            let [closure] = &view.closures[..] else {
                panic!("{what}: {:?}", view.closures);
            };
            assert_eq!((closure.curve, closure.place), (zip, place), "{what}");
            assert_eq!((closure.problem, closure.note), (None, None), "{what}");
            assert!(
                (f64::from(closure.label_cm) * 10.0 - mm).abs() < 0.1,
                "{what}"
            );
            let [band] = &view.bands[..] else {
                panic!("{what}: {:?}", view.bands);
            };
            assert_eq!(band.problem, None, "{what}");
            assert!(!band.better_shaped, "{what}");
        }
    }
}

/// The blouse and the shirt dress are the golden ones after a tap on "Collar", which finds the
/// buttons there already.
#[test]
fn a_buttoned_example_is_its_golden_garment_with_a_collar() {
    for name in COLLARED {
        let mut engine = Engine::new();
        engine.submit(Command::LoadDocument {
            json: read(name, "project.json"),
        });
        engine.submit(Command::SetMode {
            mode: Mode::Pattern,
        });
        engine.settle();
        let (curve, on, gesture) = (NECK, true, GestureId(1));
        engine.submit(Command::SetCollar { curve, on, gesture });
        engine.submit(Command::EndGesture { gesture });
        engine.settle();
        let mut json = serde_json::to_string_pretty(engine.document()).expect("a document");
        json.push('\n');
        if std::env::var_os("MOU_EXAMPLES_WRITE").is_some() {
            std::fs::write(path(name, "esempio.json"), &json).expect("written");
        }
        assert!(read(name, "esempio.json") == json, "{name}: not the recipe");
        let plain: Document =
            serde_json::from_str(&read(name, "project.json")).expect("a document");
        let mut doc: Document = serde_json::from_str(&json).expect("a document");
        let collar = Edit::SetCollar { curve, mm: None };
        doc.apply(&collar)
            .expect("valid")
            .expect("a collar was there");
        assert_eq!(doc, plain, "{name}: more than the collar");
    }
}

/// Opened from the menu at every size: ready to print, the collar and the buttons as asked.
#[test]
fn a_buttoned_example_is_ready_at_every_size() {
    for name in COLLARED {
        for size in SIZES {
            let what = format!("{name} {size}");
            let mut engine = Engine::new();
            let gesture = GestureId(1);
            engine.submit(Command::ApplySize { size, gesture });
            engine.submit(Command::OpenExample {
                json: read(name, "esempio.json"),
            });
            engine.submit(Command::SetMode {
                mode: Mode::Pattern,
            });
            for paper in [Paper::A4, Paper::A0] {
                engine.submit(Command::PreviewPrint {
                    paper: Some(paper),
                    sizes: Box::default(),
                });
                assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES, "{what}");
                let view = engine.scene().pattern.view();
                let pages = view.pages.as_ref().expect("a preview");
                assert_eq!(pages.blocked, None, "{what}");
                let snug = |w: &PrintWarning| matches!(w, PrintWarning::Snug { .. });
                assert!(
                    pages.warnings.iter().all(snug),
                    "{what}: {:?}",
                    pages.warnings
                );
            }
            let pattern = &engine.scene().pattern;
            let entry = pattern.entry().expect("a garment");
            assert_eq!(entry.verdict, Verdict::Yes, "{what}");
            let [collar] = pattern.view().collars[..] else {
                panic!("{what}: {:?}", pattern.view().collars);
            };
            assert_eq!((collar.curve, collar.problem), (NECK, None), "{what}");
            assert!(!pattern.view().laps.is_empty(), "{what}");
        }
    }
}
