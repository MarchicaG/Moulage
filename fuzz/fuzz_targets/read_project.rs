//! Loading a `.mou.json` through the entry point of the app (`file::read_project`, migrations
//! included): any bytes give a document or a typed `FileError`, never a panic.
#![no_main]

use libfuzzer_sys::fuzz_target;
use mou_core::{engine::Engine, file::{BodyStamp, read_project}};
use std::sync::OnceLock;

/// Inputs above this are not interesting and only slow the run (the app files are ~100 KB).
const MAX_BYTES: usize = 1 << 20;

fuzz_target!(|data: &[u8]| {
    static BODY: OnceLock<BodyStamp> = OnceLock::new();
    if data.len() > MAX_BYTES {
        return;
    }
    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };
    let body = *BODY.get_or_init(|| Engine::new().body_stamp());
    let _ = read_project(text, body);
});
