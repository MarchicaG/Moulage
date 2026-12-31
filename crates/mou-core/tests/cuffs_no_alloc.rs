//! What the drag of the height of a cuff allocates (M10; CONTRIBUTING.md: no allocation in the frame
//! loop): once the buffers have grown, nothing, with a cuff that opens, for which the sections of the
//! sleeve are measured at every frame, and with a closed one. No cut line of the garment is made
//! again.
//!
//! Not on `camicetta`, which allocates at every edit without a cuff too.
//!
//! A test binary of its own with a single test, as `bands_no_alloc.rs`.

#[path = "../../../tests/alloc/alone.rs"]
mod alone;
#[path = "common/cuffed.rs"]
#[allow(dead_code, reason = "shared by the tests of the cuffs")]
mod cuffed;

use mou_core::{Command, Edit, EditLabel, Engine, GestureId};

const FRAMES: u32 = 120;

/// The height of frame `i`, from the lowest to the highest and back, 5 mm a frame.
fn height(i: u32) -> f64 {
    let steps = i % 28;
    30.0 + 5.0 * f64::from(steps.min(28 - steps))
}

/// Blocks allocated by the last of the frames `frame` makes, once the buffers have grown, and how many
/// of them changed the table.
fn blocks(engine: &mut Engine, mut frame: impl FnMut(&mut Engine, u32)) -> (u64, u32) {
    let mut before = 0;
    let mut shown = 0;
    for i in 0..4 * FRAMES {
        if i == 2 * FRAMES {
            (before, shown) = (dhat::HeapStats::get().total_blocks, 0);
        }
        frame(engine, i);
        engine.process();
        shown += u32::from(engine.write_update_json().is_some());
    }
    (dhat::HeapStats::get().total_blocks - before, shown)
}

fn main() {
    alone::run(a_cuff_dragged_higher_allocates_nothing);
}

fn a_cuff_dragged_higher_allocates_nothing() {
    let _profiler = dhat::Profiler::builder().testing().build();
    let gesture = GestureId(9);
    // The cuff alone, and as in the app, where the line of the sleeve moves when the drag ends.
    for (garment, moves) in [
        (cuffed::LONG_GATHERED, false),
        (cuffed::LONG, false),
        (cuffed::LONG, true),
    ] {
        let what = format!("{garment:?} {moves}");
        let mut engine = cuffed::load(garment, 44);
        let curve = garment.end;
        engine.submit(Command::SelectCurve { id: curve });
        let cuff = |engine: &mut Engine, i| {
            let mm = Some(height(i));
            if moves {
                engine.submit(Command::SetCuff { curve, mm, gesture });
            } else {
                let edit = Edit::SetCuff { curve, mm };
                let put = engine.apply_line_edit(edit, Some(gesture), EditLabel::SetCuff);
                put.expect("a cuff");
            }
        };
        cuff(&mut engine, 0);
        engine.process();
        let cuts = engine.scene().pattern.cut_lines();
        let (blocks, shown) = blocks(&mut engine, cuff);
        let own = cuffed::shown(&engine);
        assert_eq!(own.problem, None);
        assert_eq!(own.opens_mm.is_some(), garment.gathered);
        assert!(shown > FRAMES, "{what}: {shown} frames changed the table");
        assert_eq!(engine.scene().pattern.cut_lines(), cuts, "{what}");
        assert_eq!(blocks, 0, "{what}: {blocks} blocks");
    }
}
