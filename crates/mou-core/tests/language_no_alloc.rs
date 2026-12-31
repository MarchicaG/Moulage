//! `setLanguage` does not leave the frame loop allocating (M9, T6; CONTRIBUTING.md: no allocation in
//! the frame loop), and once both languages were shown a switch writes the names into the
//! buffers they have.
//!
//! A test binary of its own with a single test: dhat's global allocator counts every block
//! allocated by the process, so nothing else may run concurrently.

#[path = "../../../tests/alloc/alone.rs"]
mod alone;

use mou_core::{Command, Engine, Lang, Mode};

fn blocks() -> u64 {
    dhat::HeapStats::get().total_blocks
}

fn frame(engine: &mut Engine) {
    engine.process();
    let _ = engine.write_update_json();
}

fn main() {
    alone::run(a_switch_of_language_does_not_allocate);
}

fn a_switch_of_language_does_not_allocate() {
    let _profiler = dhat::Profiler::builder().testing().build();

    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/golden/pantaloni-patta/project.json");
    let json = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let mut engine = Engine::new();
    engine.submit(Command::LoadDocument { json });
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES);
    // Warm-up: the names, the labels and the JSON buffer at their size.
    for lang in [Lang::En, Lang::It, Lang::En, Lang::It] {
        engine.submit(Command::SetLanguage { lang });
        frame(&mut engine);
    }
    for _ in 0..3 {
        frame(&mut engine);
    }

    let before = blocks();
    for i in 0..100 {
        if i % 10 == 0 {
            let lang = if i % 20 == 0 { Lang::En } else { Lang::It };
            engine.submit(Command::SetLanguage { lang });
        }
        frame(&mut engine);
    }
    assert_eq!(blocks() - before, 0, "frames with a switch of language");
    let extras = &engine.scene().pattern.view().extras;
    assert!(extras.iter().any(|e| e.name.starts_with("Controfinta")));
}
