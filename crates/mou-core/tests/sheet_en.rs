//! The sheets of a print in English (M9, T1): the same garment printed in both languages through
//! `setLanguage`. Only the pages of the pieces: the cover has its own test in `mou-io`.

use mou_core::{Command, Engine, Lang, Mode, Paper};

/// The PDF of a golden garment at its own size, in `lang`.
fn print(engine: &mut Engine, lang: Lang) -> String {
    engine.submit(Command::SetLanguage { lang });
    engine.submit(Command::ExportPdf {
        paper: Paper::A4,
        title: None,
        sizes: Box::default(),
    });
    engine.process();
    let _ = engine.write_update_json();
    let bytes = engine.take_export();
    assert!(bytes.starts_with(b"%PDF-"));
    bytes.iter().map(|&b| char::from(b)).collect()
}

/// The strings of the pages of the pieces: those whose first words are the label of the sheet
/// come after the cover, so the pages with a cutting line in them.
fn sheet_words(pdf: &str, sheet: &str) -> Vec<String> {
    let pages = pdf.split("\nstream\n").skip(1);
    let pages = pages.map(|p| p.split("\nendstream").next().unwrap_or_default());
    let mut out = Vec::new();
    for page in pages {
        let words: Vec<String> = page
            .lines()
            .filter_map(|l| {
                let (_, rest) = l.split_once('(')?;
                Some(rest.rsplit_once(')')?.0.to_owned())
            })
            .collect();
        let label = format!("\\267 {sheet} ");
        if words.iter().any(|w| w.contains(&label)) {
            out.extend(words);
        }
    }
    out
}

#[test]
fn the_sheets_are_in_the_language_of_the_command() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/golden/gonna-piega/project.json");
    let json = std::fs::read_to_string(path).expect("a golden garment");
    let mut engine = Engine::new();
    engine.submit(Command::LoadDocument { json });
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES);

    let before = print(&mut engine, Lang::It);
    let english = print(&mut engine, Lang::En);
    let after = print(&mut engine, Lang::It);
    assert!(before == after, "the language leaves nothing behind");
    assert!(english.contains("/Lang (en-GB)"));
    assert!(!before.contains("/Lang"), "the Italian bytes are pinned");

    let words = sheet_words(&english, "sheet");
    for said in ["Cut 1 on the fold", "grainline"] {
        assert!(words.iter().any(|w| w == said), "{said}: {words:?}");
    }
    let italian = [
        "Tagliare",
        "piega",
        "drittofilo",
        "foglio",
        "CENTRO",
        "cucitura",
        "apertura",
        "aperto",
        "arricciare",
        "molleggiare",
    ];
    for word in &words {
        assert!(!italian.iter().any(|it| word.contains(it)), "{word}");
    }
    let words = sheet_words(&before, "foglio");
    for said in ["Tagliare 1 sulla piega", "drittofilo"] {
        assert!(words.iter().any(|w| w == said), "{said}: {words:?}");
    }
}
