//! What [`pocket_bag`] allocates with buffers that have held a bag: nothing
//! (CONTRIBUTING.md: no allocation in the frame loop), refusals included.
//!
//! A test binary of its own with a single test: dhat's global allocator
//! counts every block allocated by the process, so nothing else may run
//! concurrently.

#[path = "../../../tests/alloc/alone.rs"]
mod alone;
mod pocket_common;

use mou_pattern::outline::PatternPiece;
use mou_pattern::pocket::{PocketInput, PocketWorkspace, pocket_bag};
use pocket_common::Seam;

fn main() {
    alone::run(nothing_is_allocated_once_the_buffers_have_grown);
}

fn nothing_is_allocated_once_the_buffers_have_grown() {
    let piece = Seam {
        len: 400.0,
        bend: 1.0 / 400.0,
        step: 6.0,
        top_first: false,
        tilt: 0.2,
    }
    .piece();
    let input = |span_mm| PocketInput {
        outline: &piece,
        edge: 0,
        span_mm,
        top_first: false,
    };

    let _profiler = dhat::Profiler::builder().testing().build();
    let (mut ws, mut out) = (PocketWorkspace::new(), PatternPiece::new());
    // The longest stretch first: the buffers grow once.
    pocket_bag(&input([70.0, 310.0]), &mut ws, &mut out).expect("a bag");
    let grown = dhat::HeapStats::get().total_blocks;
    for from in [0.0, 35.0, 70.0, 300.0] {
        let done = pocket_bag(&input([from, from + 190.0]), &mut ws, &mut out);
        assert_eq!(done.is_ok(), from < 300.0);
    }
    assert_eq!(dhat::HeapStats::get().total_blocks, grown);
}
