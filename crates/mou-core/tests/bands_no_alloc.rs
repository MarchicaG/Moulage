//! What the drag of the height of a waistband allocates (M8-T14; CONTRIBUTING.md: no allocation in
//! the frame loop): once the buffers have grown, nothing, with a band in one part and with one
//! in several. No cut line of the garment is made again: its margin does not depend on the
//! height.
//!
//! A test binary of its own with a single test: dhat's global allocator counts every block
//! allocated by the process, so nothing else may run concurrently.

use mou_core::{Command, CurveId, Edit, Engine, GestureId, Mode};

#[global_allocator]
static ALLOC: dhat::Alloc = dhat::Alloc;

const FRAMES: u32 = 120;

fn frame(engine: &mut Engine, curve: CurveId, i: u32) -> bool {
    // From the lowest to the highest and back, 5 mm a frame.
    let steps = i % 24;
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

#[test]
fn a_band_dragged_higher_allocates_nothing() {
    let _profiler = dhat::Profiler::builder().testing().build();
    for (name, curve, parts) in [
        ("gonna-piega", CurveId(0), 1),
        ("gonna-ruota", CurveId(1), 4),
        ("pantaloni", CurveId(0), 1),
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
            frame(&mut engine, curve, i);
        }
        assert_eq!(engine.scene().pattern.view().extras.len(), parts, "{name}");
        let before = dhat::HeapStats::get().total_blocks;
        let cuts = engine.scene().pattern.cut_lines();
        let mut shown = 0;
        for i in 0..2 * FRAMES {
            shown += u32::from(frame(&mut engine, curve, i));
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
