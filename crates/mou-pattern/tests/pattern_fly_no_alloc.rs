//! What the fly allocates with buffers that have held one: nothing (CONTRIBUTING.md:
//! no allocation in the frame loop), refusals included.
//!
//! A test binary of its own with a single test: dhat's global allocator
//! counts every block allocated by the process, so nothing else may run
//! concurrently.

#[path = "../../../tests/alloc/alone.rs"]
mod alone;
mod fly_common;

use fly_common::trousers;
use mou_pattern::fly::{
    FLY_BENT_MM, FlyInput, FlyWorkspace, fly_facing, fly_shield, fly_stitch, straight_run_mm,
};
use mou_pattern::outline::PatternPiece;

fn main() {
    alone::run(nothing_is_allocated_once_the_buffers_have_grown);
}

fn nothing_is_allocated_once_the_buffers_have_grown() {
    let fronts = trousers();
    let _profiler = dhat::Profiler::builder().testing().build();
    let (mut ws, mut out) = (FlyWorkspace::new(), PatternPiece::new());
    let (mut shield, mut stitch) = (PatternPiece::new(), Vec::new());
    let mut all = || {
        let mut made = 0;
        for (_, front) in &fronts {
            for over_is_copy in [true, false] {
                for open in [100.0, 150.0, 330.0] {
                    let input = FlyInput {
                        outline: front,
                        edge: 0,
                        open_mm: [0.0, open],
                        top_first: true,
                        over_is_copy,
                    };
                    made += u32::from(fly_facing(&input, &mut ws, &mut out).is_ok());
                    fly_stitch(&input, &mut stitch);
                    fly_shield(open, &mut shield);
                    assert!(straight_run_mm(front, 0, true, FLY_BENT_MM) > 100.0);
                }
            }
        }
        made
    };
    assert_eq!(all(), 36);
    let grown = dhat::HeapStats::get().total_blocks;
    assert_eq!(all(), 36);
    assert_eq!(dhat::HeapStats::get().total_blocks, grown);
}
