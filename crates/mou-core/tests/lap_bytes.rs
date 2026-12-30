//! A garment without buttons is what it was before there were any (M8, `docs/plans/M8-bottoni.md`):
//! the table, the PDF of one size and of three, and the garment as worn, to the byte.
//!
//! What this checks at every run: the buttons put on and taken off with Annulla leave no trace, and
//! no word of them is in the view of a garment without any. Against another version of the program:
//! `MOU_BYTES_OUT=<file>` writes one line per garment and thing, to run in both and compare. Done
//! on 2026-12-24 between 00703046, the last without buttons, and the version with them worn.

use std::fmt::Write as _;
use std::path::Path;

use mou_core::scene::{DrapeInput, DrapeScene, DrapeStatus};
use mou_core::{Command, CurveId, Edit, Engine, Mode, Paper};

/// FNV-1a, 64 bits.
fn digest(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(*b)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

fn settle(engine: &mut Engine) {
    assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES);
}

fn pdf(engine: &mut Engine, sizes: &[u32]) -> Vec<u8> {
    engine.submit(Command::ExportPdf {
        paper: Paper::A4,
        title: None,
        sizes: Box::new(sizes.to_vec()),
    });
    engine.process();
    engine.take_export()
}

/// The table and what is printed of it.
fn table(engine: &mut Engine) -> [(&'static str, Vec<u8>); 4] {
    let mut view = engine.scene().pattern.view().clone();
    view.revision = 0;
    let view = serde_json::to_vec(&view).expect("a view");
    let geometry = engine.pattern_geometry().iter();
    let geometry = geometry.flat_map(|x| x.to_le_bytes()).collect();
    [
        ("vista", view),
        ("geometria", geometry),
        ("pdf", pdf(engine, &[])),
        ("pdf annidato", pdf(engine, &[42, 44, 46])),
    ]
}

/// The garment as worn: where it starts, its hinges, what is drawn on it.
fn worn(engine: &Engine) -> Vec<u8> {
    let mut scene = DrapeScene::new();
    scene.update(&DrapeInput {
        body: &engine.scene().body,
        pattern: &engine.scene().pattern,
        on: true,
        curves_done: true,
        clock: None,
        hold: false,
    });
    if scene.status() != DrapeStatus::Ready {
        return Vec::new();
    }
    let garment = scene.garment().expect("ready");
    let mut out = Vec::new();
    let mut put = |x: f32| out.extend(x.to_le_bytes());
    garment.positions.iter().flatten().for_each(|x| put(*x));
    garment.hinges.iter().flat_map(|h| h.k).for_each(&mut put);
    scene
        .trim()
        .iter()
        .flatten()
        .flatten()
        .for_each(|x| put(*x));
    #[allow(clippy::cast_precision_loss)] // a few hundred
    let mut number = |n: u32| put(n as f32);
    for c in &scene.bands().columns {
        c.at.into_iter().for_each(&mut number);
    }
    for h in &scene.bands().heads {
        let counts = [h.columns[0], h.columns[1], h.first, h.ring];
        counts.into_iter().for_each(&mut number);
    }
    for c in &scene.bands().columns {
        [c.share, c.along, c.lift, c.cap, c.joint, c.ring]
            .into_iter()
            .for_each(&mut put);
    }
    for h in &scene.bands().heads {
        [h.height_mm, h.up, h.button, h.open]
            .into_iter()
            .for_each(&mut put);
    }
    out
}

#[test]
fn a_garment_without_buttons_is_what_it_was() {
    let golden = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/golden");
    let mut names: Vec<_> = std::fs::read_dir(&golden)
        .expect("the golden garments")
        .map(|d| d.expect("a folder").path().join("project.json"))
        .filter(|p| p.exists())
        .collect();
    names.sort();
    let (mut lines, mut banded) = (String::new(), 0);
    for path in names {
        let json = std::fs::read_to_string(&path).expect("a garment");
        // Nor one with a flounce: the versions to compare with cannot open it.
        if json.contains("\"buttons\"") || json.contains("\"flounces\"") {
            continue;
        }
        let name = path.parent().and_then(Path::file_name);
        let name = name.expect("a name").to_string_lossy();
        let mut engine = Engine::new();
        engine.submit(Command::LoadDocument { json });
        engine.submit(Command::SetMode {
            mode: Mode::Pattern,
        });
        settle(&mut engine);
        let before = table(&mut engine);
        for (what, bytes) in &before {
            let _ = writeln!(
                lines,
                "{name} {what}: {} {:016x}",
                bytes.len(),
                digest(bytes)
            );
        }
        let on_body = worn(&engine);
        let _ = writeln!(
            lines,
            "{name} addosso: {} {:016x}",
            on_body.len(),
            digest(&on_body)
        );
        buttons_and_back(&mut engine, &name, &before, &on_body);
        // The same with a waistband, which has no lap, on every line that takes one.
        for curve in [CurveId(0), CurveId(1)] {
            engine.submit(Command::Edit {
                edit: Edit::SetBand {
                    curve,
                    mm: Some(40.0),
                },
                gesture: None,
            });
            settle(&mut engine);
            let bands = engine.scene().pattern.bands().bands();
            let held = bands.iter().filter(|b| b.problem.is_none()).count();
            let on_body = worn(&engine);
            let _ = writeln!(
                lines,
                "{name} addosso, {held} cinturini: {} {:016x}",
                on_body.len(),
                digest(&on_body)
            );
            banded += held;
        }
    }
    assert!(banded > 4, "{banded} waistbands");
    if let Ok(out) = std::env::var("MOU_BYTES_OUT") {
        std::fs::write(out, lines).expect("written");
    }
}
// WITH BUTTONS
fn buttons_and_back(
    engine: &mut Engine,
    name: &str,
    before: &[(&'static str, Vec<u8>); 4],
    on_body: &[u8],
) {
    let words = String::from_utf8_lossy(&before[0].1);
    assert!(!words.contains("\"laps\""), "{name}");
    for curve in [CurveId::CENTRE_FRONT, CurveId::CENTRE_BACK] {
        engine.submit(Command::SetButtons {
            curve,
            mm: Some(12),
            gesture: mou_core::GestureId(1),
        });
        settle(engine);
        if engine.scene().pattern.laps().laps().is_empty() {
            continue;
        }
        engine.submit(Command::Undo {});
        settle(engine);
        for ((what, was), (_, is)) in before.iter().zip(&table(engine)) {
            assert!(was == is, "{name} {what}: the buttons left a trace");
        }
        assert!(worn(engine) == on_body, "{name}: worn");
    }
}
