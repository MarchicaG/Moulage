//! What trousers with a fly allocate (CONTRIBUTING.md: no allocation in the frame loop), once the buffers
//! have grown: nothing at rest, and in a gesture on a margin only what the union of the cut lines
//! does, as for every piece that is cut.
//!
//! A test binary of its own with a single test: dhat counts every block of the process.

#[path = "../../../tests/alloc/alone.rs"]
mod alone;
#[path = "common/fly.rs"]
#[allow(dead_code)]
mod fly;

use fly::{FRONT, band, close, load, view};
use mou_core::{ClosureKind, Command, EdgeKey, Edit, Engine, GestureId};

const FRAMES: u32 = 240;
/// Blocks of one cut line: 3 to 6 measured on the garments with pockets.
const BLOCKS_A_CUT: u64 = 6;

fn run(engine: &mut Engine, edit: impl Fn(u32) -> Option<Edit>) -> (u32, u64) {
    let before = dhat::HeapStats::get().total_blocks;
    let mut shown = 0;
    for i in 0..FRAMES {
        if let Some(edit) = edit(i) {
            let gesture = Some(GestureId(9));
            engine.submit(Command::Edit { edit, gesture });
        }
        engine.process();
        shown += u32::from(engine.write_update_json().is_some());
    }
    (shown, dhat::HeapStats::get().total_blocks - before)
}

fn main() {
    alone::run(trousers_with_a_fly_allocate_only_their_cut_lines);
}

fn trousers_with_a_fly_allocate_only_their_cut_lines() {
    let _profiler = dhat::Profiler::builder().testing().build();
    let mut engine = load("pantaloni", 44);
    band(&mut engine);
    close(&mut engine, ClosureKind::Fly, 160.0);
    let (piece, curve) = (view(&engine).flies[0].piece, FRONT);
    let margin = |i: u32| {
        let mm = Some(16.0 + f64::from((i % 24).min(24 - i % 24)));
        let edge = EdgeKey { piece, curve };
        Some(Edit::SetEdgeAllowance { edge, mm })
    };
    run(&mut engine, margin);
    let (shown, blocks) = run(&mut engine, margin);
    assert!(shown > FRAMES / 2, "{shown}");
    // The front, the facing, the shield and the parts of the waistband.
    let parts = 3 + engine.scene().pattern.bands().parts().len() as u64;
    let cuts = parts * u64::from(FRAMES);
    println!("{blocks} blocks for {cuts} cut lines");
    assert!(blocks <= BLOCKS_A_CUT * cuts, "{blocks} for {cuts}");
    let (_, blocks) = run(&mut engine, |_| None);
    assert_eq!(blocks, 0, "at rest");
}
