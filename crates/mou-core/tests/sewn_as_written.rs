//! The printed steps can be done in the order they are in: for every document of the golden garments,
//! in both languages, at 38, 44 and 54, read from the cover of the PDF and compared with the
//! outlines of the pieces, not with what put the steps in order. The rule is in `common/sewing_steps.rs`.

#[path = "common/documents.rs"]
mod documents;
#[path = "common/sewing_steps.rs"]
mod sewing_steps;

use mou_core::{Command, Engine, GestureId, Lang, Mode};
use mou_pattern::seams::{SeamKind, letters};
use sewing_steps::{edges, faults, print};

fn open(json: &str, size: u32, lang: Lang) -> Engine {
    let mut engine = Engine::new();
    engine.submit(Command::SetLanguage { lang });
    engine.submit(Command::LoadDocument {
        json: json.to_owned(),
    });
    engine.submit(Command::ApplySize {
        size,
        gesture: GestureId(1),
    });
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES);
    engine
}

#[test]
fn no_step_closes_what_another_needs() {
    let (mut with, mut seams) = (0, 0);
    for (name, json) in documents::documents() {
        for (lang, size) in [
            (Lang::En, 38),
            (Lang::En, 44),
            (Lang::En, 54),
            (Lang::It, 44),
        ] {
            let what = format!("{name} {lang:?} {size}");
            let mut engine = open(&json, size, lang);
            let (said, sheets) = print(&mut engine);
            let written = sewing_steps::read(&engine, &said, &sheets);
            let written = written.unwrap_or_else(|wrong| panic!("{what}: {wrong}"));
            let table = engine.scene().pattern.seams();
            let joins = table.seams.iter().filter(|s| s.kind == SeamKind::Join);
            seams += joins.count();

            // The check sees what it is for: with the steps the other way round it finds them.
            let last = written.steps;
            let turned: Vec<Option<usize>> =
                (written.at.iter()).map(|k| k.map(|k| last - k)).collect();
            with += usize::from(!faults(table, &edges(&engine), &turned).is_empty());
        }
    }
    println!("{seams} seams, {with} prints where the order matters");
    assert!(with >= 24 && seams > 500, "{with} {seams}");
}

/// The dress as it was printed on 29 December: the sides of the skirt after the waist.
#[test]
fn a_side_after_the_waist_is_found() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/golden/abito/project.json");
    let json = std::fs::read_to_string(path).expect("the dress");
    let engine = open(&json, 44, Lang::En);
    let pattern = &engine.scene().pattern;
    let table = pattern.seams();
    let edges = edges(&engine);
    let order = |said: &str| -> Vec<Option<usize>> {
        let step = |label: u32| {
            let letter = letters(label).to_string();
            said.split(' ').position(|s| s.contains(&letter))
        };
        table.seams.iter().map(|s| step(s.label)).collect()
    };
    let now = order("ABGH CD EF N JK LM I O");
    assert_eq!(faults(table, &edges, &now), [""; 0]);
    let then = order("ABGH CD EF JK LM N I O");
    assert_eq!(faults(table, &edges, &then), ["N after K"]);
    // And the centre back in two, with the waist between them.
    let split = order("ABGH CD EF N I JK LM O");
    let found = faults(table, &edges, &split).len();
    assert!(found > 0, "the fault is not found");
}
