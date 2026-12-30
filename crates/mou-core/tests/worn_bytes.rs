//! A garment without a flounce is packed as it was before there were any (M8,
//! `docs/plans/M8-volant.md`, T7): every buffer of the golden garments as worn, to the byte.
//!
//! The digests of the garments of the solver are not written here: they change with any other
//! work on the pose. Against another version of the program: `MOU_WORN_BYTES=<file>` writes one
//! line per garment and size, to run in both and compare. Done on 2026-12-29 between 4ab4393c,
//! the last without a flounce worn, and the version with it.
//!
//! That a flounce put on a garment and taken off leaves no trace is in `flounce_worn.rs`.
#![cfg(not(target_arch = "wasm32"))]

use std::fmt::Write as _;
use std::path::Path;

use mou_core::scene::{DrapeInput, DrapeScene, DrapeStatus};
use mou_core::{Command, Engine, GestureId, Mode};

/// FNV-1a, 64 bits.
fn digest(h: u64, bytes: &[u8]) -> u64 {
    bytes.iter().fold(h, |h, b| {
        (h ^ u64::from(*b)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

fn worn(scene: &mut DrapeScene, engine: &Engine) -> Option<u64> {
    scene.update(&DrapeInput {
        body: &engine.scene().body,
        pattern: &engine.scene().pattern,
        on: true,
        curves_done: true,
        clock: None,
        hold: false,
    });
    if scene.status() != DrapeStatus::Ready {
        return None;
    }
    let garment = scene.garment()?;
    let mut h = 0xcbf2_9ce4_8422_2325;
    for bytes in garment.bytes().all() {
        h = digest(h, bytes);
    }
    for bytes in garment.touch_bytes().all() {
        h = digest(h, bytes);
    }
    for x in scene.trim().iter().flatten().flatten() {
        h = digest(h, &x.to_le_bytes());
    }
    for v in scene.closing() {
        h = digest(h, &v.to_le_bytes());
    }
    Some(h)
}

#[test]
fn a_garment_without_a_flounce_is_what_it_was() {
    let golden = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/golden");
    let mut names: Vec<_> = std::fs::read_dir(&golden)
        .expect("the golden garments")
        .map(|d| d.expect("a folder").path().join("project.json"))
        .filter(|p| p.exists())
        .collect();
    names.sort();
    let mut lines = String::new();
    for path in names {
        let json = std::fs::read_to_string(&path).expect("a garment");
        let name = path.parent().and_then(Path::file_name);
        let name = name.expect("a name").to_string_lossy().into_owned();
        if json.contains("\"flounces\"") {
            continue;
        }
        for size in [38, 44, 54] {
            let mut engine = Engine::new();
            engine.submit(Command::LoadDocument { json: json.clone() });
            engine.submit(Command::SetMode {
                mode: Mode::Pattern,
            });
            let gesture = GestureId(1);
            engine.submit(Command::ApplySize { size, gesture });
            engine.settle();
            let mut scene = DrapeScene::new();
            let was = worn(&mut scene, &engine);
            let _ = writeln!(lines, "{name} {size}: {was:016x?}");
        }
    }
    if let Ok(out) = std::env::var("MOU_WORN_BYTES") {
        std::fs::write(out, lines).expect("written");
    }
}
