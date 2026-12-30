//! `common::lang::italian` (M9, T10) gives an Italian print also after English, and is no edit.

#[path = "common/lang.rs"]
mod lang;

use mou_core::{Command, Engine, Lang, Paper};

#[test]
fn italian_is_set_whatever_was_before() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/golden/gonna-piega/project.json");
    let json = std::fs::read_to_string(path).expect("a golden garment");
    let mut engine = Engine::new();
    engine.submit(Command::SetLanguage { lang: Lang::En });
    lang::italian(&mut engine);
    engine.submit(Command::LoadDocument { json });
    assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES);
    engine.submit(Command::ExportPdf {
        paper: Paper::A4,
        title: None,
        sizes: Box::default(),
    });
    engine.process();
    let _ = engine.write_update_json();
    let pdf = engine.take_export();
    let says = |words: &[u8]| pdf.windows(words.len()).any(|w| w == words);
    assert!(says(b"(Tagliare 1 sulla piega)"));
    assert!(!says(b"(Cut 1 on the fold)"));
}
