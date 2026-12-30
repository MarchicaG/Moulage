//! A sketch answer of the model, all the way: parse, plan and check on a fixed body (the
//! default one, size 44). It never panics and the check always ends, whatever the answer.
#![no_main]

use libfuzzer_sys::fuzz_target;
use mou_core::update::SketchState;
use mou_core::{Command, Engine, GestureId, SETTLE_MAX_UPDATES};

const MAX_BYTES: usize = 1 << 16;

fuzz_target!(|data: &[u8]| {
    if data.len() > MAX_BYTES {
        return;
    }
    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };
    let mut engine = Engine::new();
    engine.submit(Command::DrawSketch {
        json: text.into(),
        gesture: GestureId(90),
    });
    assert!(engine.settle() < SETTLE_MAX_UPDATES, "the check never ends");
    let view = engine.sketch_view();
    if view.state == SketchState::Refused {
        assert!(!view.problems.is_empty(), "refused with no problem");
    }
});
