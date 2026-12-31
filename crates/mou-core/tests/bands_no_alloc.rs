//! What the drag of the height of a waistband allocates (M8-T14; CONTRIBUTING.md: no allocation in
//! the frame loop): once the buffers have grown, nothing, with a band in one part and with one
//! in several. No cut line of the garment is made again: its margin does not depend on the
//! height. The same for the width of the elastic of a waist (M11).
//!
//! A test binary of its own with a single test: dhat's global allocator counts every block
//! allocated by the process, so nothing else may run concurrently.

#[path = "../../../tests/alloc/alone.rs"]
mod alone;

use mou_core::{Command, CurveId, Edit, Engine, GestureId, Mode};

const FRAMES: u32 = 120;

fn frame(engine: &mut Engine, curve: CurveId, elastic: bool, i: u32) -> bool {
    // From the lowest to the highest and back, 5 mm a frame.
    let steps = i % 24;
    if elastic {
        let steps = i % 14;
        engine.submit(Command::SetElastic {
            curve,
            mm: Some(15.0 + 5.0 * f64::from(steps.min(14 - steps))),
            gesture: GestureId(9),
        });
        engine.process();
        return engine.write_update_json().is_some();
    }
    let edit = Edit::SetBand {
        curve,
        mm: Some(20.0 + 5.0 * f64::from(steps.min(24 - steps))),
    };
    engine.submit(Command::Edit {
        edit,
        gesture: Some(GestureId(9)),
    });
    engine.process();
    engine.write_update_json().is_some()
}

fn main() {
    alone::run(a_band_dragged_higher_allocates_nothing);
}

fn a_band_dragged_higher_allocates_nothing() {
    let _profiler = dhat::Profiler::builder().testing().build();
    for (name, curve, parts, elastic) in [
        ("gonna-piega", CurveId(0), 1, false),
        ("gonna-ruota", CurveId(1), 4, false),
        ("pantaloni", CurveId(0), 1, false),
        ("gonna-guidata", CurveId(0), 1, true),
    ] {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/golden")
            .join(name)
            .join("project.json");
        let json = std::fs::read_to_string(&path).expect("a golden garment");
        let mut engine = Engine::new();
        engine.submit(Command::LoadDocument { json });
        engine.submit(Command::SetMode {
            mode: Mode::Pattern,
        });
        assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES);
        for i in 0..2 * FRAMES {
            frame(&mut engine, curve, elastic, i);
        }
        assert_eq!(engine.scene().pattern.view().extras.len(), parts, "{name}");
        let before = dhat::HeapStats::get().total_blocks;
        let cuts = engine.scene().pattern.cut_lines();
        let mut shown = 0;
        for i in 0..2 * FRAMES {
            shown += u32::from(frame(&mut engine, curve, elastic, i));
        }
        let blocks = dhat::HeapStats::get().total_blocks - before;
        assert!(shown > FRAMES, "{name}: {shown} frames changed the table");
        assert_eq!(engine.scene().pattern.cut_lines(), cuts, "{name}");
        assert_eq!(
            blocks,
            0,
            "{name}: {blocks} blocks in {} frames",
            2 * FRAMES
        );
    }
}
