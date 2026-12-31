//! What counting the fabric and ordering the sewing allocate (M5-T11; CONTRIBUTING.md: no
//! allocation in the frame loop): once the buffers have held the largest garment, nothing,
//! for it and for the smaller ones.
//!
//! A test binary of its own with a single test: dhat's global allocator counts every block
//! allocated by the process, so nothing else may run concurrently.

#[path = "../../../tests/alloc/alone.rs"]
mod alone;
mod fabric_common;

use fabric_common::{GARMENTS, Garment, SIZES, load};
use mou_pattern::outline::PatternPiece;
use mou_pattern::seams::sewing_order;
use mou_pattern::sheet::{
    FABRIC_WIDTH_MM, FabricLayout, PrintPiece, fabric_need, fabric_need_either_way,
};
use mou_pattern::strips::Strip;

fn blocks() -> u64 {
    dhat::HeapStats::get().total_blocks
}

fn main() {
    alone::run(counting_the_fabric_and_the_steps_does_not_allocate_once_grown);
}

fn counting_the_fabric_and_the_steps_does_not_allocate_once_grown() {
    let _profiler = dhat::Profiler::builder().testing().build();
    let outline = PatternPiece::new();
    let garments: Vec<Garment> = GARMENTS
        .iter()
        .flat_map(|g| SIZES.iter().map(move |&s| load(g, s)))
        .collect();
    let lists: Vec<Vec<PrintPiece<'_>>> =
        garments.iter().map(|g| g.print_pieces(&outline)).collect();
    let mut out = FabricLayout::new();
    let mut steps = Vec::new();
    let strips = [
        (450.0, 40.0, true),
        (430.0, 40.0, true),
        (900.0, 100.0, false),
    ];
    let strips = strips.map(|(long_mm, wide_mm, bias)| Strip {
        long_mm,
        wide_mm,
        bias,
    });
    // Grow the buffers on every garment.
    for (g, pieces) in garments.iter().zip(&lists) {
        fabric_need(pieces, FABRIC_WIDTH_MM, &mut out).expect("it fits");
        fabric_need_either_way(pieces, 0, &strips, FABRIC_WIDTH_MM, &mut out).expect("it fits");
        sewing_order(&g.table, g.hem, &mut steps);
    }
    let before = blocks();
    for (g, pieces) in garments.iter().zip(&lists).rev() {
        fabric_need(pieces, FABRIC_WIDTH_MM, &mut out).expect("it fits");
        fabric_need(pieces, 1500.0, &mut out).expect("it fits");
        fabric_need_either_way(pieces, 0, &strips, FABRIC_WIDTH_MM, &mut out).expect("it fits");
        sewing_order(&g.table, g.hem, &mut steps);
    }
    assert_eq!(blocks() - before, 0, "blocks allocated");
}
