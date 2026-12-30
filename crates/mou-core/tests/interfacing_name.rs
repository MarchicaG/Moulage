//! The interfacing has one name in the whole print, in each language, and its length is on the cover
//! and in the table, one number for every piece that is cut in it.

#[path = "common/documents.rs"]
mod documents;
#[path = "common/pdf_read.rs"]
mod pdf_read;

use mou_core::{Command, Engine, FabricView, GestureId, Lang, Mode, Paper};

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
    engine.settle();
    engine
}

fn print(json: &str, size: u32, sizes: &[u32], lang: Lang) -> String {
    let mut engine = open(json, size, lang);
    engine.submit(Command::ExportPdf {
        paper: Paper::A4,
        title: None,
        sizes: Box::new(sizes.to_vec()),
    });
    engine.settle();
    let bytes = engine.take_export();
    assert!(!bytes.is_empty(), "no print");
    let pages = pdf_read::read(&bytes).pages;
    let all: Vec<String> = pages.into_iter().flat_map(|p| p.texts).collect();
    all.join(" ")
}

#[test]
fn it_has_one_name() {
    for (name, json) in documents::documents() {
        for sizes in [&[][..], &[38, 44, 54]] {
            let said = print(&json, 44, sizes, Lang::It).to_lowercase();
            for other in ["rinforzo", "teletta", "fliselina"] {
                assert!(!said.contains(other), "{name} {sizes:?}: {other}");
            }
            // "On the interfacing" and the like speak of what was named already.
            let said = print(&json, 44, sizes, Lang::En).to_lowercase();
            assert!(!said.contains("+ interfacing"), "{name} {sizes:?}");
            let named = said.contains("fusible interfacing");
            assert_eq!(named, said.contains("interfacing"), "{name} {sizes:?}");
        }
    }
}

/// One length for all the pieces that have it, whichever they are.
#[test]
fn the_cover_counts_it_once() {
    let mut with = 0;
    for (name, json) in documents::documents() {
        for sizes in [&[][..], &[38, 44, 54]] {
            let en = print(&json, 44, sizes, Lang::En);
            let it = print(&json, 44, sizes, Lang::It);
            let pieces = en.contains(" in fusible interfacing");
            let count = |said: &str, what: &str| said.matches(what).count();
            let what = format!("{name} {sizes:?}");
            let once = usize::from(pieces);
            assert_eq!(
                count(&en, "cm of fusible interfacing 90 cm wide"),
                once,
                "{what}"
            );
            assert_eq!(count(&it, "cm di tela adesiva alta 90 cm"), once, "{what}");
            assert_eq!(count(&en, "of fusible interfacing"), once, "{what}");
            with += once;
        }
    }
    assert!(with >= 14, "{with}");
}

/// The shirt: two facings 54 cm long; beside them a stand and a collar as wide as the neck, one above
/// the other; two cuffs.
#[test]
fn the_shirt_and_the_skirt_with_a_waistband() {
    for (garment, long) in [
        ("camicia/project", "80 cm"),
        ("gonna-piega/esempio", "10 cm"),
    ] {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(format!("../../tests/golden/{garment}.json"));
        let json = std::fs::read_to_string(path).expect("the garment");
        let en = print(&json, 44, &[], Lang::En);
        let said = format!("You need about {long} of fusible interfacing 90 cm wide");
        assert!(en.contains(&said), "{garment}: {en}");
    }
}

/// The table says the length of the cover, for every document and at the ends of the sizes.
#[test]
fn the_table_says_the_same() {
    let mut with = 0;
    for (name, json) in documents::documents() {
        for size in [38, 44, 54] {
            let en = print(&json, size, &[], Lang::En);
            let engine = open(&json, size, Lang::En);
            let Some(FabricView::Need { interfacing_mm, .. }) =
                engine.scene().pattern.view().fabric
            else {
                panic!("{name} {size}: no fabric");
            };
            let told = en.contains("cm of fusible interfacing");
            assert_eq!(told, interfacing_mm.is_some(), "{name} {size}");
            let Some(mm) = interfacing_mm else { continue };
            let cm = (mm / 100.0 - 1e-6).ceil() * 10.0;
            let said = format!("You need about {cm} cm of fusible interfacing 90 cm wide");
            assert!(en.contains(&said), "{name} {size}: {mm} in {en}");
            with += 1;
        }
    }
    assert!(with >= 18, "{with}");
}
