//! What a flounce allocates with buffers that have held one: nothing (CONTRIBUTING.md:
//! no allocation in the frame loop), refusals included.
//!
//! A test binary of its own with a single test: dhat's global allocator
//! counts every block allocated by the process, so nothing else may run
//! concurrently.

#[path = "../../../tests/alloc/alone.rs"]
mod alone;

use glam::DVec2;
use mou_pattern::flounce::{FlounceInput, FlounceOrigin, FlouncePiece, flounce};
use mou_pattern::outline::PatternPiece;

fn main() {
    alone::run(nothing_is_allocated_once_the_buffers_have_grown);
}

fn nothing_is_allocated_once_the_buffers_have_grown() {
    let _profiler = dhat::Profiler::builder().testing().build();
    let (mut piece, mut out) = (FlouncePiece::new(), PatternPiece::new());
    let mut joined = FlouncePiece::new();
    let mut all = || {
        let mut rings = 0;
        for line in [&[1150.0, 1150.0][..], &[120.0, 540.0], &[100.0]] {
            for (depth_mm, closed) in [(50.0, true), (80.0, true), (150.0, true), (80.0, false)] {
                let input = FlounceInput {
                    stretches_mm: line,
                    closed,
                    tapered: [true; 2],
                    depth_mm,
                    fullness: 2.0,
                    sheet_mm: DVec2::new(811.0, 1159.0),
                };
                if flounce(&input, &mut piece).is_ok() {
                    for k in 0..piece.parts().len() {
                        piece.outline(k, &mut out);
                        rings += 1;
                    }
                    let joint = FlounceOrigin {
                        stretch: 0,
                        along_mm: 40.0,
                    };
                    piece.joined_at(&[joint], &mut joined);
                }
            }
        }
        rings
    };
    let rings = all();
    assert!(rings > 6);
    let grown = dhat::HeapStats::get().total_blocks;
    assert_eq!(all(), rings);
    assert_eq!(dhat::HeapStats::get().total_blocks, grown);
}
