//! What [`facing`] allocates with buffers that have held the ring: nothing
//! (CONTRIBUTING.md: no allocation in the frame loop), refusals and the outlines
//! of the parts included.
//!
//! A test binary of its own with a single test: dhat's global allocator
//! counts every block allocated by the process, so nothing else may run
//! concurrently.

#[path = "../../../tests/alloc/alone.rs"]
mod alone;
mod facing_common;

use facing_common::{Dart, Garment, Panel};
use mou_pattern::facing::{
    FACING_WIDTH_MM, FacingInput, FacingPiece, FacingSpec, FacingWorkspace, facing,
};
use mou_pattern::outline::{CentreKind, PatternPiece};

fn main() {
    alone::run(nothing_is_allocated_once_the_buffers_have_grown);
}

fn nothing_is_allocated_once_the_buffers_have_grown() {
    let mut panel = Panel::plain(150.0, 300.0, -30.0);
    panel.darts = vec![
        Dart {
            at: 0.4,
            mouth: 20.0,
            depth: 90.0,
        },
        Dart {
            at: -0.4,
            mouth: 14.0,
            depth: 50.0,
        },
    ];
    let cut = Garment {
        panels: vec![panel; 3],
        front: CentreKind::Fold,
        back: CentreKind::Seam,
        copies: true,
    }
    .cut();
    let pieces = cut.pieces();
    let input = FacingInput {
        table: &cut.table,
        pieces: &pieces,
        rings: &cut.rings,
        ring: cut.top_ring(),
    };
    let spec = FacingSpec {
        width_mm: FACING_WIDTH_MM,
        open: &[],
    };
    let narrow = FacingSpec {
        width_mm: 10.0,
        open: &[],
    };

    let _profiler = dhat::Profiler::builder().testing().build();
    let (mut ws, mut out) = (FacingWorkspace::new(), FacingPiece::new());
    let mut piece = PatternPiece::new();
    facing(&input, &spec, &mut ws, &mut out).expect("a facing");
    assert_eq!(out.parts.len(), 3);
    for part in 0..out.parts.len() {
        out.outline(part, &mut piece);
    }
    let before = dhat::HeapStats::get().total_blocks;
    assert!(before > 0, "the counter counts");
    for _ in 0..3 {
        facing(&input, &narrow, &mut ws, &mut out).expect_err("no facing");
        facing(&input, &spec, &mut ws, &mut out).expect("a facing");
        for part in 0..out.parts.len() {
            out.outline(part, &mut piece);
        }
    }
    assert_eq!(dhat::HeapStats::get().total_blocks, before);
}
