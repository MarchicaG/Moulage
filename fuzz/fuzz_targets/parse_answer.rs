//! The sketch answers of M6: `parse_answer` and `parse_answer_all` never panic, and the
//! failure is a typed list of problems that is never empty.
#![no_main]

use libfuzzer_sys::fuzz_target;
use mou_core::sketch::{parse_answer, parse_answer_all};

const MAX_BYTES: usize = 1 << 18;

fuzz_target!(|data: &[u8]| {
    if data.len() > MAX_BYTES {
        return;
    }
    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };
    if let Err(problems) = parse_answer_all(text) {
        assert!(!problems.is_empty(), "an empty list of problems");
    }
    let _ = parse_answer(text);
});
