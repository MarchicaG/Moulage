//! The verification of a sketch (M6-T05) allocates nothing once it is done: the frames after
//! it run nothing and send nothing of it (`docs/plans/M6.md` §14, rule 4).
//!
//! A test binary of its own with a single test: dhat's global allocator counts every block
//! allocated by the process.

#[path = "../../../tests/alloc/alone.rs"]
mod alone;

use mou_core::update::SketchState;
use mou_core::{Command, Engine, GestureId};

fn blocks() -> u64 {
    dhat::HeapStats::get().total_blocks
}

fn main() {
    alone::run(a_sketch_checked_allocates_nothing);
}

fn a_sketch_checked_allocates_nothing() {
    let _profiler = dhat::Profiler::builder().testing().build();
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/sketches/gonna.json");
    let json = std::fs::read_to_string(path).expect("the sketch of the skirt");
    let mut engine = Engine::new();
    engine.settle();
    engine.submit(Command::DrawSketch {
        json: json.into(),
        gesture: GestureId(1),
    });
    engine.settle();
    assert_eq!(engine.sketch_view().state, SketchState::Accepted);
    assert!(
        engine
            .write_update_json()
            .is_some_and(|j| j.contains("\"sketch\":{\"state\":\"accepted\""))
    );

    let before = blocks();
    for _ in 0..200 {
        engine.process();
        assert!(engine.write_update_json().is_none());
    }
    assert_eq!(blocks() - before, 0, "blocks allocated after the check");
}
