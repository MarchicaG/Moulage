//! When a sleeve is set in: both it and the armhole are closed by then, on every golden garment at
//! every size, and what goes on a seam or a border still comes at a moment when it can.

#[path = "common/documents.rs"]
mod documents;

use mou_core::{Command, Engine, GestureId, Mode, SewingStepKind};
use mou_pattern::seams::{SeamKind, SeamStep, SeamTable, letters, sewing_order};

const SIZES: [u32; 9] = [38, 40, 42, 44, 46, 48, 50, 52, 54];

fn open(json: &str, size: u32) -> Engine {
    let mut engine = Engine::new();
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

/// The seams of a tube of its own on each side of the line of `step`.
fn own_seams(table: &SeamTable, step: &SeamStep) -> [Vec<u32>; 2] {
    let curve = table.seams[step.seams.start as usize].curve;
    let joins = || table.seams.iter().filter(|s| s.kind == SeamKind::Join);
    [0, 1].map(|side| {
        let on = |piece: u32| {
            let mut ring = joins().filter(|s| s.curve == curve);
            ring.any(|s| s.sides[side].piece == piece)
        };
        let own =
            joins().filter(|s| s.curve != curve && s.sides.iter().all(|x| !x.twin && on(x.piece)));
        own.map(|s| s.label).collect()
    })
}

#[test]
fn a_sleeve_waits_for_both_tubes() {
    let mut with = Vec::new();
    for (name, json) in documents::documents() {
        for size in SIZES {
            let what = format!("{name} {size}");
            let engine = open(&json, size);
            let pattern = &engine.scene().pattern;
            let table = pattern.seams();
            let mut steps = Vec::new();
            sewing_order(table, true, &mut steps);
            // Every run once.
            assert_eq!(steps.len(), table.runs.len() + 1, "{what}");
            let mut seen: Vec<u32> = steps.iter().flat_map(|s| s.seams.clone()).collect();
            seen.sort_unstable();
            assert!((0..).zip(&seen).all(|(n, &s)| n == s), "{what}: {seen:?}");
            assert_eq!(seen.len(), table.seams.len(), "{what}");

            for (k, step) in steps.iter().enumerate().filter(|(_, s)| s.round) {
                for own in own_seams(table, step) {
                    assert!(!own.is_empty(), "{what}: {step:?} is no tube");
                    let done = |s: &u32| steps[..k].iter().any(|b| b.seams.contains(s));
                    assert!(own.iter().all(done), "{what}: {step:?} before {own:?}");
                }
            }
            if steps.iter().any(|s| s.round) && size == 44 {
                with.push(name.clone());
            }

            // What finishes a border, and what lies on the end of a sleeve, comes after its seams.
            let sewing = &pattern.view().sewing;
            let kind = |k: &SewingStepKind| {
                use SewingStepKind::{Close, Dart, Gathered, Seam};
                matches!(k, Dart | Seam | Gathered | Close)
            };
            let late = |k: &SewingStepKind| {
                use SewingStepKind::{Band, Bias, Facing, Hem};
                matches!(k, Band | Bias | Facing | Hem)
            };
            let caught = sewing.iter().any(|s| s.kind == SewingStepKind::Overlap);
            let last = sewing.iter().rposition(|s| kind(&s.kind));
            let first = sewing.iter().position(|s| late(&s.kind));
            if let Some((last, first)) = last.zip(first) {
                assert!(caught || last < first, "{what}: {sewing:?}");
            }
        }
    }
    let gowns = [
        "abito-lungo/project",
        "camicetta/esempio",
        "camicetta/project",
        "camicia/project",
        "corpetto-manica/project",
        "corpetto-manica/tracciata",
        "corpetto-manica-lunga/project",
    ];
    assert_eq!(with, gowns.map(|g| format!("tests/golden/{g}.json")));
}

/// The order a book of home sewing gives, by the letters of the print.
#[test]
fn the_order_of_the_garments_with_sleeves() {
    for (name, want) in [
        ("camicia", "A F BC DE J K G H I"),
        ("corpetto-manica", "A B G H CD EF K I J"),
        ("corpetto-manica-lunga", "A B G H CD EF L M I J K"),
        ("abito-lungo", "A B G H CD EF O T U Q R S L JK MN I P"),
    ] {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/golden")
            .join(name)
            .join("project.json");
        let json = std::fs::read_to_string(path).expect("a garment");
        let engine = open(&json, 44);
        let mut steps = Vec::new();
        sewing_order(engine.scene().pattern.seams(), false, &mut steps);
        let said = |s: &SeamStep| -> String {
            let all = s.seams.clone().map(|n| letters(n).to_string());
            all.collect()
        };
        let said: Vec<String> = steps.iter().map(said).collect();
        assert_eq!(said.join(" "), want, "{name}");
    }
}
