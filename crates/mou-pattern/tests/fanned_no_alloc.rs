//! What a hem lengthened for a fan allocates (M7; CONTRIBUTING.md: no allocation
//! in the frame loop): with buffers that have already held the outlines,
//! nothing, whether the piece is opened first, lengthened as it is, or
//! refused, alternating in the same buffers.
//!
//! A test binary of its own with a single test: dhat's global allocator
//! counts every block allocated by the process, so nothing else may run
//! concurrently.

mod allowance_common;
#[path = "../../../tests/alloc/alone.rs"]
mod alone;

use allowance_common::{SEAM, piece_of};
use glam::DVec2;
use mou_pattern::fanned::{drop_hem_covering, drop_hem_fanned};
use mou_pattern::hem::{Cover, HemWorkspace, copy_piece};
use mou_pattern::outline::PatternPiece;
use mou_pattern::piece::RimKind;
use mou_pattern::spread::{Rigid, SpreadWorkspace, spread_to_fan};

const NOBODY: RimKind = RimKind::Seam { region: 9 };
const HEM: u32 = 11;
const FREE: [bool; 4] = [false, true, false, true];

/// The band of a skirt: a level waist over a level hem, 40 mm below.
fn band(waist: f64, hem: f64) -> PatternPiece {
    let left = 0.5 * (waist - hem);
    let v = DVec2::new;
    let points = [
        v(0.0, 0.0),
        v(left, 40.0),
        v(left + hem, 40.0),
        v(waist, 0.0),
    ];
    let edges = [(1, SEAM), (1, NOBODY), (1, SEAM), (1, NOBODY)];
    let mut piece = piece_of(&points, &edges);
    for (edge, curve) in piece.edges.iter_mut().zip([10, HEM, 12, 13]) {
        edge.curve = curve;
    }
    for rim in &mut piece.rim_at {
        *rim *= 16;
    }
    piece
}

/// A drag of the fan and of the hem: opened first, as it is, refused.
fn drag(
    bands: &[PatternPiece],
    out: &mut PatternPiece,
    hem: &mut HemWorkspace,
    opening: &mut SpreadWorkspace,
) -> [u32; 3] {
    let mut count = [0; 3];
    for fan in [-30.0, -20.0, -12.0, -5.0, 0.0, 22.5, 60.0] {
        for mm in [100.0, 340.0, 800.0] {
            for piece in bands {
                let rigid = Rigid::default();
                copy_piece(piece, out);
                let made =
                    drop_hem_fanned(out, &FREE, &[], HEM, mm, Some(fan), rigid, hem, opening);
                let how = match made.done {
                    Ok(_) if made.opened_deg > 0.0 => 0,
                    Ok(_) => 1,
                    Err(_) => 2,
                };
                count[how] += 1;
                if made.done.is_ok() {
                    let _ = spread_to_fan(out, HEM, fan, rigid, opening);
                }
                // The same over a body that grows under it.
                copy_piece(piece, out);
                let moves = &[true, false, true, false];
                let cover = Some(Cover { rate: 0.002, moves });
                let fan = Some(fan);
                drop_hem_covering(out, &FREE, &[], HEM, mm, fan, cover, rigid, hem, opening);
            }
        }
    }
    count
}

fn main() {
    alone::run(a_hem_lengthened_for_a_fan_does_not_allocate_once_the_buffers_have_grown);
}

fn a_hem_lengthened_for_a_fan_does_not_allocate_once_the_buffers_have_grown() {
    let _profiler = dhat::Profiler::builder().testing().build();
    let bands = [band(100.0, 90.0), band(120.0, 130.0), band(300.0, 270.0)];
    let mut out = PatternPiece::new();
    let (mut hem, mut opening) = (HemWorkspace::new(), SpreadWorkspace::new());
    // Twice to grow: the buffers change hands.
    let first = drag(&bands, &mut out, &mut hem, &mut opening);
    drag(&bands, &mut out, &mut hem, &mut opening);
    let before = dhat::HeapStats::get().total_blocks;
    let again = drag(&bands, &mut out, &mut hem, &mut opening);
    let allocated = dhat::HeapStats::get().total_blocks - before;
    println!("opened first, as they are, refused: {first:?}; {allocated} blocks");
    assert_eq!(again, first);
    assert!(first.iter().all(|&n| n >= 3), "{first:?}");
    assert_eq!(allocated, 0, "blocks allocated");
}
