//! A save does not leave the frame loop allocating (M3-T01; CONTRIBUTING.md: no allocation in the
//! frame loop): after `saveDocument` and `takeDocument`, the frames at rest and those that
//! orbit the camera allocate nothing, and a save with nothing taken leaves its buffer alone.
//!
//! A test binary of its own with a single test: dhat's global allocator counts every block
//! allocated by the process, so nothing else may run concurrently.

#[path = "../../../tests/alloc/alone.rs"]
mod alone;

use mou_core::{Command, Engine, Mode};

fn blocks() -> u64 {
    dhat::HeapStats::get().total_blocks
}

fn frame(engine: &mut Engine) {
    engine.process();
    let _ = engine.write_update_json();
}

fn main() {
    alone::run(frames_after_a_save_do_not_allocate);
}

fn frames_after_a_save_do_not_allocate() {
    let _profiler = dhat::Profiler::builder().testing().build();

    let mut engine = Engine::new();
    engine.submit(Command::LoadDocument {
        json: include_str!("../../../tests/golden/corpetto/project.json").to_owned(),
    });
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    frame(&mut engine);
    while engine.curves_pending() > 0 || engine.pattern_pending() > 0 {
        frame(&mut engine);
    }
    // Two saves, the second over the buffer of the first that was never taken.
    for _ in 0..2 {
        engine.submit(Command::SaveDocument {});
        engine.process();
        let json = engine.write_update_json().expect("the event").to_owned();
        assert!(json.contains("\"documentReady\""), "{json}");
    }
    let file = engine.take_document();
    assert!(file.starts_with("{\n  \"format\": \"moulage-project\""));
    drop(file);
    // Warm-up: the views and the JSON buffer at their size.
    for _ in 0..3 {
        frame(&mut engine);
    }

    let before = blocks();
    for i in 0..200 {
        if i % 2 == 0 {
            engine.submit(Command::CameraOrbit {
                dx_px: 3.0,
                dy_px: -1.0,
            });
        }
        frame(&mut engine);
    }
    assert_eq!(blocks() - before, 0, "frames after a save");
    assert_eq!(engine.take_document(), "", "the buffer is released");
}
