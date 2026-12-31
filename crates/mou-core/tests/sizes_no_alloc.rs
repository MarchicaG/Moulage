//! The check of the sizes (M5-T08) allocates nothing once it is done: the frames after it,
//! and a `checkSizes` for the same document, run nothing.
//!
//! A test binary of its own with a single test: dhat's global allocator counts every block
//! allocated by the process.

#[path = "../../../tests/alloc/alone.rs"]
mod alone;

use mou_core::{Command, Engine, GestureId, Mode};

fn blocks() -> u64 {
    dhat::HeapStats::get().total_blocks
}

fn main() {
    alone::run(a_check_done_allocates_nothing);
}

fn a_check_done_allocates_nothing() {
    let _profiler = dhat::Profiler::builder().testing().build();
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/golden/gonna-guidata/project.json");
    let json = std::fs::read_to_string(path).expect("the golden garment");
    let mut engine = Engine::new();
    engine.submit(Command::LoadDocument { json });
    engine.submit(Command::ApplySize {
        size: 44,
        gesture: GestureId(1),
    });
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    engine.settle();
    engine.submit(Command::CheckSizes {});
    engine.process();
    assert_eq!(engine.sizes_view().checks.len(), 9);
    assert!(
        engine
            .write_update_json()
            .is_some_and(|j| j.contains("\"sizes\"") && j.contains("\"sewing\""))
    );

    let before = blocks();
    for _ in 0..200 {
        engine.submit(Command::CheckSizes {});
        engine.process();
        let _ = engine.write_update_json();
    }
    assert_eq!(blocks() - before, 0, "blocks allocated after the check");
}
