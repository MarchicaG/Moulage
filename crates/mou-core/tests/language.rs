//! `setLanguage` and the names the product gives (M9, T6): those of the pieces it adds to a
//! garment, the size, the title, and the names it wrote itself in its documents (decision 7 of
//! `docs/plans/M9-english.md`). What the user typed, and the file, stay as they are.

#[path = "common/pdf_read.rs"]
mod pdf_read;

use std::path::{Path, PathBuf};

use mou_core::{
    Command, Edit, Engine, HistoryView, Lang, Mode, Paper, PatternView, PieceId, PieceView,
    UiUpdate,
};
use mou_io::lang::{Lang as PrintLang, shown_name};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// A garment of the repository on the table in Italian, settled, with nothing left to send.
fn open(path: &str) -> Engine {
    let mut engine = Engine::new();
    engine.submit(Command::SetLanguage { lang: Lang::It });
    engine.submit(Command::LoadDocument {
        json: read(&root().join(path)),
    });
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    settle(&mut engine);
    engine
}

fn settle(engine: &mut Engine) {
    assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES);
    let _ = engine.write_update_json();
}

/// One frame after `setLanguage`: what the UI receives.
fn speak(engine: &mut Engine, lang: Lang) -> Option<UiUpdate> {
    engine.submit(Command::SetLanguage { lang });
    engine.process();
    let json = engine.write_update_json()?;
    Some(serde_json::from_str(json).expect("an update"))
}

fn rename(engine: &mut Engine, id: PieceId, name: &str) {
    engine.submit(Command::Edit {
        edit: Edit::SetPieceName {
            id,
            name: name.into(),
        },
        gesture: None,
    });
    settle(engine);
}

fn save(engine: &mut Engine) -> String {
    engine.submit(Command::SaveDocument {});
    engine.process();
    let _ = engine.write_update_json();
    engine.take_document()
}

/// All that is written on the print, `sizes` nested if there are any.
fn print(engine: &mut Engine, sizes: &[u32]) -> Vec<String> {
    engine.submit(Command::ExportPdf {
        paper: Paper::A0,
        title: None,
        sizes: Box::new(sizes.to_vec()),
    });
    settle(engine);
    let bytes = engine.take_export();
    assert!(bytes.starts_with(b"%PDF-"));
    let pages = pdf_read::read(&bytes).pages;
    pages.into_iter().flat_map(|p| p.texts).collect()
}

fn extras(view: &PatternView) -> Vec<&str> {
    view.extras.iter().map(|e| e.name.as_str()).collect()
}

fn labels(pieces: &[PieceView]) -> Vec<[&str; 2]> {
    let both = pieces.iter().map(|p| [p.name.as_str(), p.label.as_str()]);
    both.collect()
}

fn has(texts: &[String], line: &str) -> bool {
    texts.iter().any(|t| t == line)
}

const FLY: &str = "tests/golden/pantaloni-patta/project.json";
const BUTTONS: &str = "tests/golden/camicetta/project.json";
const FLOUNCES: &str = "tests/golden/abito-volant/project.json";
const POCKETS: &str = "apps/web/src/core/abito-tasche.json";

#[test]
fn the_language_changes_the_names_and_nothing_else() {
    for (path, said) in [
        (
            FLY,
            vec![
                "Fly facing, cut 1 + 1 in fusible interfacing",
                "Fly guard, cut 1",
            ],
        ),
        (
            BUTTONS,
            vec!["Button facing \u{2013} Front, cut 2 + 2 in fusible interfacing"],
        ),
        (
            FLOUNCES,
            vec!["Flounce 1 of 2, cut 2", "Flounce 2 of 2, cut 2"],
        ),
        (
            POCKETS,
            vec!["Left pocket bag, cut 2", "Right pocket bag, cut 2"],
        ),
    ] {
        let mut engine = open(path);
        let before = engine.scene().pattern.view().clone();
        let geometry = engine.pattern_geometry().to_vec();
        assert!(speak(&mut engine, Lang::It).is_none(), "{path}: no change");

        let update = speak(&mut engine, Lang::En).expect("the names");
        let sent = serde_json::to_value(&update).expect("json");
        let sections = sent.as_object().expect("an object").iter();
        let sections = sections.filter(|(_, v)| {
            let empty = v.as_array().is_some_and(Vec::is_empty);
            !v.is_null() && !empty
        });
        let sections: Vec<&str> = sections.map(|(k, _)| k.as_str()).collect();
        assert_eq!(sections, ["pattern", "pieces", "revision"], "{path}");

        let mut after = update.pattern.expect("the table");
        for line in said {
            assert!(
                extras(&after).contains(&line),
                "{path}: {:?}",
                extras(&after)
            );
        }
        assert_eq!(engine.pattern_geometry(), geometry, "{path}");
        for (new, old) in after.extras.iter_mut().zip(&before.extras) {
            assert_ne!(new.name, old.name, "{path}");
            new.name.clone_from(&old.name);
        }
        assert_eq!(after, before, "{path}: only the names");

        // And back.
        let back = speak(&mut engine, Lang::It).expect("the names");
        assert_eq!(back.pattern.as_ref(), Some(&before), "{path}");
        let pieces = back.pieces.expect("the pieces").pieces;
        assert!(pieces.iter().all(|p| p.label.is_empty()), "{path}");
    }
}

/// English is what an engine speaks that nobody told anything (M9, T12).
#[test]
fn without_a_language_the_names_and_the_print_are_english() {
    let mut engine = Engine::new();
    engine.submit(Command::LoadDocument {
        json: read(&root().join(BUTTONS)),
    });
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES);
    engine.mark_all_dirty();
    engine.process();
    let json = engine.write_update_json().expect("an update");
    let update: UiUpdate = serde_json::from_str(json).expect("an update");
    let pieces = update.pieces.expect("the pieces").pieces;
    assert_eq!(
        labels(&pieces),
        [
            ["Davanti", "Front"],
            ["Dietro", "Back"],
            ["Manica", "Sleeve"]
        ]
    );
    let texts = print(&mut engine, &[]);
    assert!(has(&texts, "Pattern"), "{texts:?}");
    assert!(!has(&texts, "Cartamodello"));
}

#[test]
fn a_garment_opened_in_english_says_what_one_switched_does() {
    let mut switched = open(BUTTONS);
    let _ = speak(&mut switched, Lang::En);
    let mut fresh = Engine::new();
    fresh.submit(Command::SetLanguage { lang: Lang::En });
    fresh.submit(Command::LoadDocument {
        json: read(&root().join(BUTTONS)),
    });
    fresh.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    settle(&mut fresh);
    assert_eq!(
        extras(fresh.scene().pattern.view()),
        extras(switched.scene().pattern.view())
    );
    let [a, b] = [&fresh, &switched].map(|e| labels(&e.pieces_view().pieces));
    assert_eq!(a, b);
    assert_eq!(
        a,
        [
            ["Davanti", "Front"],
            ["Dietro", "Back"],
            ["Manica", "Sleeve"]
        ]
    );
}

#[test]
fn a_name_of_the_user_stays_as_typed() {
    let mut engine = open(BUTTONS);
    let _ = speak(&mut engine, Lang::En);
    let ids: Vec<PieceId> = engine.pieces_view().pieces.iter().map(|p| p.id).collect();
    rename(&mut engine, ids[0], "Davanti di Anna");
    rename(&mut engine, ids[1], "");
    assert_eq!(
        labels(&engine.pieces_view().pieces),
        [["Davanti di Anna", ""], ["", ""], ["Manica", "Sleeve"]]
    );
    let typed = "Button facing \u{2013} Davanti di Anna";
    assert!(extras(engine.scene().pattern.view())[0].starts_with(typed));
    // On the sheet what it is and the piece it goes along are two lines.
    let texts = print(&mut engine, &[]);
    for line in ["Davanti di Anna", "Button facing", "Piece 2", "Sleeve"] {
        assert!(has(&texts, line), "{line}: {texts:?}");
    }

    // A built-in name in the other language is one too, and is stored as it was typed.
    rename(&mut engine, ids[0], "Front");
    let _ = speak(&mut engine, Lang::It);
    let pieces = &engine.pieces_view().pieces;
    assert_eq!(labels(pieces)[0], ["Front", "Davanti"]);
}

#[test]
fn the_print_is_in_the_language_of_the_app() {
    let mut engine = open(FLY);
    let _ = speak(&mut engine, Lang::En);
    let one = print(&mut engine, &[]);
    for line in [
        "Front",
        "Back",
        "Fly facing",
        "Fly guard",
        "Size IT 44",
        "Pattern",
    ] {
        assert!(has(&one, line), "{line}: {one:?}");
    }
    let nested = print(&mut engine, &[42, 44]);
    for line in ["Front", "Back", "Fly facing", "Fly guard", "Sizes IT 42-44"] {
        assert!(has(&nested, line), "{line}: {nested:?}");
    }
    // The check of the sizes is done: only the language is new.
    let _ = speak(&mut engine, Lang::It);
    let nested = print(&mut engine, &[42, 44]);
    for line in ["Davanti", "Dietro", "Finta", "Controfinta", "Taglie 42-44"] {
        assert!(has(&nested, line), "{line}: {nested:?}");
    }
}

#[test]
fn a_garment_is_saved_the_same_in_both_languages() {
    for path in [FLY, BUTTONS, POCKETS] {
        let mut engine = open(path);
        let history = HistoryView::of(engine.history());
        let before = save(&mut engine);
        assert!(before.contains("Davanti"), "{path}");
        let _ = speak(&mut engine, Lang::En);
        settle(&mut engine);
        assert!(save(&mut engine) == before, "{path}: in English");
        let _ = print(&mut engine, &[]);
        assert!(save(&mut engine) == before, "{path}: after a print");
        let _ = speak(&mut engine, Lang::It);
        assert!(save(&mut engine) == before, "{path}: back in Italian");
        // Not an edit.
        assert_eq!(HistoryView::of(engine.history()), history, "{path}");
    }
}

/// The names of the pieces of the documents in `dir` and below, with the file.
fn stored_names(dir: &Path, out: &mut Vec<(PathBuf, String)>) {
    let entries = std::fs::read_dir(dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display()));
    for entry in entries {
        let path = entry.expect("an entry").path();
        if path.is_dir() {
            stored_names(&path, out);
        } else if path.extension().is_some_and(|e| e == "json") {
            let json: serde_json::Value = serde_json::from_str(&read(&path)).expect("json");
            names_in(&json, &path, out);
        }
    }
}

/// Every `name` of a list `pieces`, wherever the document is in the file.
fn names_in(json: &serde_json::Value, path: &Path, out: &mut Vec<(PathBuf, String)>) {
    match json {
        serde_json::Value::Object(fields) => {
            for piece in fields
                .get("pieces")
                .and_then(serde_json::Value::as_array)
                .into_iter()
                .flatten()
            {
                if let Some(name) = piece.get("name").and_then(serde_json::Value::as_str) {
                    out.push((path.to_path_buf(), name.to_owned()));
                }
            }
            for value in fields.values() {
                names_in(value, path, out);
            }
        }
        serde_json::Value::Array(values) => {
            for value in values {
                names_in(value, path, out);
            }
        }
        _ => {}
    }
}

#[test]
fn every_name_in_the_examples_and_the_goldens_has_both_languages() {
    let mut names = Vec::new();
    for dir in ["tests/golden", "tests/files", "apps/web/src/core"] {
        let before = names.len();
        stored_names(&root().join(dir), &mut names);
        assert!(names.len() > before, "{dir}: no name read");
    }
    // A piece without a name is "Piece N".
    names.retain(|(_, name)| !name.is_empty());
    for (path, name) in &names {
        let shown = [PrintLang::En, PrintLang::It].map(|lang| shown_name(name, lang));
        let [Some(en), Some(it)] = shown else {
            panic!("{}: \"{name}\" is not in the table", path.display());
        };
        assert!(en != it && [en, it].contains(&name.as_str()), "{name}");
    }
    assert!(names.iter().any(|(_, name)| name == "Pantalone davanti"));
}
