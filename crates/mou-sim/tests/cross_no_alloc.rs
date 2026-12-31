//! What the count of the crossings allocates (AC-T01; CONTRIBUTING.md: reused buffers): with a
//! [`CrossWork`] and a class buffer that have already held the garment, nothing, also when
//! the sheets move and cross in other places.
//!
//! A test binary of its own with a single test: dhat's global allocator counts every block
//! allocated by the process, so nothing else may run concurrently.

#![allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]

#[path = "../../../tests/alloc/alone.rs"]
mod alone;

use mou_sim::cpu::Link;
use mou_sim::cross::{CrossWork, crossings, weld_classes};

fn blocks() -> u64 {
    dhat::HeapStats::get().total_blocks
}

/// Two sheets of `n × n` squares, 10 mm, the second tilted by `tilt` through the first, sewn
/// along one side; positions, indices and links.
fn sheets(n: u32, tilt: f32) -> (Vec<[f32; 4]>, Vec<u32>, Vec<Link>) {
    let side = n + 1;
    let mut positions = Vec::new();
    for sheet in 0..2 {
        for j in 0..side {
            for i in 0..side {
                // The second lattice off the first, so that their edges do not meet.
                let off = if sheet == 0 { 0.0 } else { 3.3 };
                let (x, y) = (i as f32 * 10.0 + off, j as f32 * 10.0 + off);
                let z = if sheet == 0 {
                    0.0
                } else {
                    (x - 150.0) * tilt + 0.3
                };
                positions.push([x, y, z, 1.0]);
            }
        }
    }
    let mut indices = Vec::new();
    for sheet in 0..2 {
        let base = sheet * side * side;
        for j in 0..n {
            for i in 0..n {
                let v = base + j * side + i;
                indices.extend_from_slice(&[v, v + 1, v + side, v + 1, v + side + 1, v + side]);
            }
        }
    }
    let links = (0..side)
        .map(|j| Link {
            a: j * side,
            b: side * side + j * side,
            rest0: 1.0,
            rest1: 0.0,
        })
        .collect();
    (positions, indices, links)
}

fn main() {
    alone::run(counting_again_allocates_nothing);
}

fn counting_again_allocates_nothing() {
    let _profiler = dhat::Profiler::builder().testing().build();
    let (positions, indices, links) = sheets(50, 0.2);
    let (moved, _, _) = sheets(50, -0.1);
    let mut weld = Vec::new();
    let mut work = CrossWork::new();
    weld_classes(positions.len(), &links, &mut weld);
    let first = crossings(&positions, &indices, &weld, &mut work);
    assert!(first.pairs > 0);
    let other = crossings(&moved, &indices, &weld, &mut work);
    assert!(other.pairs > 0);

    let before = blocks();
    weld_classes(positions.len(), &links, &mut weld);
    assert_eq!(crossings(&positions, &indices, &weld, &mut work), first);
    assert_eq!(crossings(&moved, &indices, &weld, &mut work), other);
    assert_eq!(blocks() - before, 0, "blocks allocated at steady state");
}
