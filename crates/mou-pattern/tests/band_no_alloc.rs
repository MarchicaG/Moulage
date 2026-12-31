//! What [`waistband`] allocates with buffers that have held the ring:
//! nothing (CONTRIBUTING.md: no allocation in the frame loop), refusals and the
//! outlines of the parts included.
//!
//! A test binary of its own with a single test: dhat's global allocator
//! counts every block allocated by the process, so nothing else may run
//! concurrently.

#[path = "../../../tests/alloc/alone.rs"]
mod alone;
mod band_common;

use band_common::{Panel, Skirt};
use mou_pattern::band::{BandInput, BandPiece, BandSpec, PART_MAX_LEAST_MM, waistband};
use mou_pattern::outline::{CentreKind, PatternPiece};

fn main() {
    alone::run(nothing_is_allocated_once_the_buffers_have_grown);
}

fn nothing_is_allocated_once_the_buffers_have_grown() {
    let panel = Panel {
        waist: 200.0,
        flare: 80.0,
        dart: 20.0,
        gather: 1.0,
    };
    let cut = Skirt {
        panels: vec![panel; 6],
        front: CentreKind::Fold,
        back: CentreKind::Seam,
    }
    .cut();
    let (pieces, sides) = (cut.pieces(), cut.sides());
    let input = BandInput {
        table: &cut.table,
        pieces: &pieces,
        sides: &sides,
        unopened: &[],
        rings: &cut.rings,
        ring: cut.ring_of(2),
    };
    let short = BandSpec {
        max_mm: PART_MAX_LEAST_MM,
        ..BandSpec::default()
    };
    let refused = BandSpec {
        around: Some(false),
        ..BandSpec::default()
    };

    let _profiler = dhat::Profiler::builder().testing().build();
    let (mut band, mut piece) = (BandPiece::new(), PatternPiece::new());
    waistband(&input, &short, &mut band).expect("a band");
    band.outline(0, &mut piece);
    assert!(band.parts.len() >= 12, "{} parts", band.parts.len());
    let before = dhat::HeapStats::get().total_blocks;
    assert!(before > 0, "the counter counts");
    for _ in 0..3 {
        waistband(&input, &refused, &mut band).expect_err("no band");
        waistband(&input, &BandSpec::default(), &mut band).expect("a band");
        waistband(&input, &short, &mut band).expect("a band");
        for part in 0..band.parts.len() {
            band.outline(part, &mut piece);
        }
    }
    assert_eq!(dhat::HeapStats::get().total_blocks, before);
}
