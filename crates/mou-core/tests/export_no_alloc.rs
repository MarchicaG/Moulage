//! An export does not leave the frame loop allocating (M2-T30; CONTRIBUTING.md: no allocation in
//! the frame loop): after `exportPdf` and `takeExport`, with the print preview on the table,
//! the frames at rest and those that orbit the camera allocate nothing.
//!
//! A test binary of its own with a single test: dhat's global allocator counts every block
//! allocated by the process, so nothing else may run concurrently.

#[path = "../../../tests/alloc/alone.rs"]
mod alone;
#[allow(dead_code)]
#[path = "../examples/make_golden.rs"]
mod make_golden;

use make_golden::{Garment, golden_dir};
use mou_core::{Command, Engine, Event, Mode, Paper};

fn blocks() -> u64 {
    dhat::HeapStats::get().total_blocks
}

fn frame(engine: &mut Engine) {
    engine.process();
    let _ = engine.write_update_json();
}

fn main() {
    alone::run(frames_after_an_export_do_not_allocate);
}

fn frames_after_an_export_do_not_allocate() {
    let _profiler = dhat::Profiler::builder().testing().build();

    let path = golden_dir()
        .join(Garment::Bodice.dir())
        .join("project.json");
    let json = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let mut engine = Engine::new();
    engine.submit(Command::LoadDocument { json });
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    engine.submit(Command::PreviewPrint {
        paper: Some(Paper::A4),
        sizes: Box::default(),
    });
    frame(&mut engine);
    while engine.curves_pending() > 0 || engine.pattern_pending() > 0 {
        frame(&mut engine);
    }
    // Two exports, the second one over the buffer of the first that was never taken.
    for paper in [Paper::A0, Paper::A4] {
        engine.submit(Command::ExportPdf {
            paper,
            title: None,
            sizes: Box::default(),
        });
        engine.process();
        let json = engine.write_update_json().expect("the event").to_owned();
        assert!(json.contains("\"exportReady\""), "{json}");
    }
    let pdf = engine.take_export();
    assert!(pdf.starts_with(b"%PDF-"));
    drop(pdf);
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
    assert_eq!(blocks() - before, 0, "frames after an export");
    assert_eq!(engine.take_export().len(), 0, "the buffer is released");

    // The rejection allocates its detail; the frames after it do not.
    let mut empty = Engine::new();
    empty.submit(Command::ExportPdf {
        paper: Paper::A4,
        title: None,
        sizes: Box::default(),
    });
    empty.process();
    let json = empty.write_update_json().expect("the event").to_owned();
    let update: mou_core::UiUpdate = serde_json::from_str(&json).expect("an update");
    assert!(
        update
            .events
            .iter()
            .any(|e| matches!(e, Event::CommandRejected { .. })),
        "{json}"
    );
    for _ in 0..3 {
        frame(&mut empty);
    }
    let before = blocks();
    for _ in 0..100 {
        frame(&mut empty);
    }
    assert_eq!(blocks() - before, 0, "frames after a rejected export");
}
