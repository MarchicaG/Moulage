//! What a garment with pockets allocates (M8, T4; CONTRIBUTING.md: no allocation in the frame loop),
//! once the buffers have grown: nothing at rest nor in a gesture that leaves the pieces as they
//! are, and in one that changes a margin only what the union of `cut_line` does (`i_overlay`), as
//! for every piece that is cut: the piece itself, and the bag cut again at every finish.
//!
//! A test binary of its own with a single test: dhat's global allocator counts every block
//! allocated by the process, so nothing else may run concurrently.

#[path = "../../../tests/alloc/alone.rs"]
mod alone;

use mou_core::{Command, CurveId, EdgeKey, Edit, Engine, GestureId, Mode};

const FRAMES: u32 = 240;
/// Blocks of one cut line: 3 to 6 measured, by the shape of the piece.
const BLOCKS_A_CUT: u64 = 6;

/// Runs `FRAMES` frames of `edit`; how many changed the table, and the blocks allocated.
fn run(engine: &mut Engine, edit: impl Fn(u32) -> Option<Edit>) -> (u32, u64) {
    let before = dhat::HeapStats::get().total_blocks;
    let mut shown = 0;
    for i in 0..FRAMES {
        if let Some(edit) = edit(i) {
            engine.submit(Command::Edit {
                edit,
                gesture: Some(GestureId(9)),
            });
        }
        engine.process();
        shown += u32::from(engine.write_update_json().is_some());
    }
    (shown, dhat::HeapStats::get().total_blocks - before)
}

fn main() {
    alone::run(a_garment_with_pockets_allocates_only_its_cut_lines);
}

fn a_garment_with_pockets_allocates_only_its_cut_lines() {
    let _profiler = dhat::Profiler::builder().testing().build();
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/golden/gonna-guidata/project.json");
    let json = std::fs::read_to_string(&path).expect("a golden garment");
    let mut engine = Engine::new();
    engine.submit(Command::LoadDocument { json });
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES);
    let side = CurveId(2);
    engine.submit(Command::SetPocket {
        curve: side,
        on: true,
        gesture: GestureId(1),
    });
    assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES);
    assert_eq!(engine.scene().pattern.pockets().1.parts().len(), 2);

    let piece = engine.scene().pattern.view().pieces[0].id;
    let margin = |i: u32| {
        Some(Edit::SetEdgeAllowance {
            edge: EdgeKey { piece, curve: side },
            mm: Some(16.0 + f64::from((i % 24).min(24 - i % 24))),
        })
    };
    run(&mut engine, margin);
    let (shown, blocks) = run(&mut engine, margin);
    assert!(shown > FRAMES / 2, "{shown}");
    // The two pieces along the seam and the bag.
    let cuts = 3 * u64::from(FRAMES);
    println!("{blocks} blocks for {cuts} cut lines");
    assert!(blocks <= BLOCKS_A_CUT * cuts, "{blocks} for {cuts}");

    let (_, blocks) = run(&mut engine, |_| None);
    assert_eq!(blocks, 0, "at rest");
}
