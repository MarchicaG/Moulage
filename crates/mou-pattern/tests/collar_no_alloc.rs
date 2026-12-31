//! What [`collar`] allocates with buffers that have held one: nothing
//! (CONTRIBUTING.md: no allocation in the frame loop), refusals and outlines
//! included.
//!
//! A test binary of its own with a single test: dhat's global allocator counts
//! every block allocated by the process, so nothing else may run concurrently.

#[path = "../../../tests/alloc/alone.rs"]
mod alone;
mod band_common;

use band_common::{Panel, Skirt};
use mou_pattern::band::{BandInput, BandPiece, BandSpec, waistband};
use mou_pattern::collar::{CollarInput, CollarPart, CollarPiece, collar};
use mou_pattern::outline::{CentreKind, PatternPiece};

fn main() {
    alone::run(nothing_is_allocated_once_the_buffers_have_grown);
}

fn nothing_is_allocated_once_the_buffers_have_grown() {
    let panel = Panel {
        waist: 110.0,
        flare: 80.0,
        dart: 5.0,
        gather: 1.0,
    };
    let cut = Skirt {
        panels: vec![panel; 2],
        front: CentreKind::Open,
        back: CentreKind::Fold,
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
    let bands = [0.0, 13.0, 15.0, 30.0].map(|lap_mm| {
        let spec = BandSpec {
            lap_mm,
            ..BandSpec::default()
        };
        let mut band = BandPiece::new();
        waistband(&input, &spec, &mut band).expect("a strip");
        band
    });

    let _profiler = dhat::Profiler::builder().testing().build();
    let (mut piece, mut out) = (CollarPiece::new(), PatternPiece::new());
    let mut all = || {
        let mut points = 0;
        for band in &bands {
            for fall_mm in [30.0, 40.0, 60.0] {
                let i = CollarInput {
                    band,
                    fall_mm,
                    button_mm: None,
                };
                let done = collar(&i, &mut piece);
                assert_eq!(done.is_ok(), fall_mm >= 40.0);
                for part in [CollarPart::Stand, CollarPart::Fall] {
                    piece.outline(part, &mut out);
                    points += out.points.len();
                }
            }
        }
        points
    };
    let points = all();
    assert!(points > 1000);
    let grown = dhat::HeapStats::get().total_blocks;
    assert!(grown > 0, "the counter counts");
    assert_eq!(all(), points);
    assert_eq!(dhat::HeapStats::get().total_blocks, grown);
}
