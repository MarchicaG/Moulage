//! What [`rings`] allocates with buffers that have held the garment:
//! nothing (CONTRIBUTING.md: no allocation in the frame loop). A large garment
//! and a small one alternate in the same buffers.
//!
//! A test binary of its own with a single test: dhat's global allocator
//! counts every block allocated by the process, so nothing else may run
//! concurrently.

mod allowance_common;
#[path = "../../../tests/alloc/alone.rs"]
mod alone;

use allowance_common::piece_of;
use glam::DVec2;
use mou_pattern::outline::CentreKind;
use mou_pattern::piece::RimKind;
use mou_pattern::rings::{RingPiece, Rings, rings};
use mou_pattern::seams::{Seam, SeamKind, SeamSide, SeamTable};

fn main() {
    alone::run(nothing_is_allocated_once_the_buffers_have_grown);
}

fn nothing_is_allocated_once_the_buffers_have_grown() {
    let v = DVec2::new;
    let free = RimKind::Seam { region: 9 };
    let outline = piece_of(
        &[v(0.0, 0.0), v(0.0, 300.0), v(200.0, 300.0), v(200.0, 0.0)],
        &[(1, free); 4],
    );
    let centre = [Some(CentreKind::Fold), None, None, None];
    let piece = RingPiece {
        outline: &outline,
        centre: &centre,
        gather: &[1.0, 1.5, 1.0, 1.0],
        copy: false,
    };
    // The back, on its fold too, sewn to the front along edge 2.
    let pieces = [piece; 12];
    let mut table = SeamTable::new();
    for p in (0..12).step_by(2) {
        let side = |piece: u32, reversed: bool| SeamSide {
            piece,
            edge: 2,
            reversed,
            twin: false,
        };
        table.seams.push(Seam {
            arc: p,
            curve: p,
            kind: SeamKind::Join,
            sides: [side(p, false), side(p + 1, true)],
            label: p / 2,
            len_mm: [300.0; 2],
            fullness: [1.0; 2],
            run: 0,
        });
    }

    let _profiler = dhat::Profiler::builder().testing().build();
    let mut found = Rings::new();
    rings(&table, &pieces, &mut found);
    let edges = found.edges.len();
    assert!(edges >= 48, "{edges} free edges");
    let before = dhat::HeapStats::get().total_blocks;
    assert!(before > 0, "the counter counts");
    for _ in 0..3 {
        rings(&table, &pieces[..2], &mut found);
        assert!(found.edges.len() < edges);
        rings(&table, &pieces, &mut found);
        assert_eq!(found.edges.len(), edges);
    }
    assert_eq!(dhat::HeapStats::get().total_blocks, before);
}
