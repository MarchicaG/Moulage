//! What an opening to a fan allocates (D59; CONTRIBUTING.md: no allocation in the
//! frame loop): with buffers that have already held the opened outlines,
//! nothing. Neither the base fan, nor the measures at the ratios tried, nor
//! the opening, whatever the fan, also when it is the one the piece has
//! and when it is refused (too many times, slits too short, an outline that
//! would cross),
//! on pieces with one run and with several, alternating in the same
//! buffers. It is what runs for every piece at every frame of the drag of
//! a flared hem.
//!
//! A test binary of its own with a single test: dhat's global allocator
//! counts every block allocated by the process, so nothing else may run
//! concurrently.

mod allowance_common;
#[path = "../../../tests/alloc/alone.rs"]
mod alone;

use allowance_common::{SEAM, piece_of};
use glam::DVec2;
use mou_pattern::hem::copy_piece;
use mou_pattern::outline::{CentreKind, PatternPiece};
use mou_pattern::piece::RimKind;
use mou_pattern::spread::{
    FAN_TOL_DEG, Rigid, SpreadError, SpreadWorkspace, base_fan, spread_to_fan,
};

fn blocks() -> u64 {
    dhat::HeapStats::get().total_blocks
}

const NOBODY: RimKind = RimKind::Seam { region: 9 };
const HEM: u32 = 11;

/// The fans of a drag: out to more than any of the pieces can have and
/// back to less than they have.
const FANS: [f64; 10] = [20.0, 45.0, 90.0, 135.0, 180.0, 400.0, 1e6, 60.0, 5.0, -30.0];

/// A piece with the edges `edges` (segments, kind, line) from the first
/// point, its label in the middle of its box.
fn piece_with(points: &[DVec2], edges: &[(usize, RimKind, u32)]) -> PatternPiece {
    let plain: Vec<(usize, RimKind)> = edges.iter().map(|&(n, kind, _)| (n, kind)).collect();
    let mut piece = piece_of(points, &plain);
    for (edge, &(_, _, curve)) in piece.edges.iter_mut().zip(edges) {
        edge.curve = curve;
    }
    for rim in &mut piece.rim_at {
        *rim *= 16;
    }
    piece.label_at = 0.5 * (piece.bbox[0] + piece.bbox[1]);
    piece.label_room_mm = 10.0;
    piece
}

/// Left side, hem, right side, waist, the hem in `n` segments.
fn panel(waist: f64, hem: f64, h: f64, n: u32) -> PatternPiece {
    let left = 0.5 * (hem - waist);
    let mut points = vec![DVec2::new(left, 0.0)];
    points.extend((0..n).map(|k| DVec2::new(hem * f64::from(k) / f64::from(n), h)));
    points.extend([DVec2::new(hem, h), DVec2::new(left + waist, 0.0)]);
    piece_with(
        &points,
        &[
            (1, SEAM, 10),
            (n as usize, NOBODY, HEM),
            (1, SEAM, 12),
            (1, NOBODY, 13),
        ],
    )
}

/// A band whose two long sides are one line: two runs, each hinged on the
/// other.
fn two_hems() -> PatternPiece {
    let v = DVec2::new;
    piece_with(
        &[v(0.0, 0.0), v(0.0, 300.0), v(200.0, 300.0), v(200.0, 0.0)],
        &[
            (1, SEAM, 10),
            (1, NOBODY, HEM),
            (1, SEAM, 12),
            (1, NOBODY, HEM),
        ],
    )
}

/// Opens every piece to every fan, each on a copy of its outline in
/// `opened`. Returns how many were opened, left as they were and refused.
fn drag(
    parts: &[(PatternPiece, Vec<Option<CentreKind>>)],
    opened: &mut PatternPiece,
    ws: &mut SpreadWorkspace,
) -> [u32; 3] {
    let mut count = [0; 3];
    for &fan in &FANS {
        for (piece, centre) in parts {
            let rigid = Rigid {
                centre,
                legs: &[],
                rise: &[],
            };
            let base = base_fan(piece, HEM, rigid, ws).expect("a fan");
            copy_piece(piece, opened);
            match spread_to_fan(opened, HEM, fan, rigid, ws) {
                Ok((done, ratio)) if done.is_none() => {
                    assert!(fan - base <= FAN_TOL_DEG && ratio.to_bits() == 1.0_f64.to_bits());
                    count[1] += 1;
                }
                Ok((done, _)) => {
                    assert!((done.fan_deg - fan).abs() <= FAN_TOL_DEG, "{done:?}");
                    count[0] += 1;
                }
                Err(error) => {
                    assert!(
                        matches!(
                            error,
                            SpreadError::Ratio | SpreadError::Crossing | SpreadError::Turn
                        ),
                        "{error} at {fan}"
                    );
                    count[2] += 1;
                }
            }
        }
    }
    count
}

fn main() {
    alone::run(an_opening_to_a_fan_does_not_allocate_once_the_buffers_have_grown);
}

fn an_opening_to_a_fan_does_not_allocate_once_the_buffers_have_grown() {
    let _profiler = dhat::Profiler::builder().testing().build();
    let fold = vec![Some(CentreKind::Fold), None, None, None];
    let parts = [
        (panel(175.0, 175.0, 500.0, 1), Vec::new()),
        (panel(300.0, 420.0, 600.0, 9), Vec::new()),
        (panel(600.0, 600.0, 60.0, 3), Vec::new()),
        (panel(100.0, 100.0, 800.0, 2), Vec::new()),
        (two_hems(), Vec::new()),
        {
            // Half a panel on the fold.
            let mut half = panel(200.0, 200.0, 450.0, 4);
            for point in &mut half.points {
                point.x = point.x.max(0.0);
            }
            (half, fold)
        },
    ];
    let mut ws = SpreadWorkspace::new();
    let mut opened = PatternPiece::new();
    // Twice to grow: the buffers of the piece and of the workspace change
    // hands when an outline is copied back.
    let first = drag(&parts, &mut opened, &mut ws);
    drag(&parts, &mut opened, &mut ws);
    let before = blocks();
    let mut again = [0; 3];
    for _ in 0..3 {
        again = drag(&parts, &mut opened, &mut ws);
    }
    let allocated = blocks() - before;
    println!("fans: {first:?} opened, as they were, refused; {allocated} blocks");
    assert_eq!(again, first);
    // The drag does all three.
    assert!(first.iter().all(|&n| n >= 6), "{first:?}");
    assert_eq!(allocated, 0, "blocks allocated by openings to a fan");
}
