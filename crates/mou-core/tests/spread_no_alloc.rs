//! What an opening allocates (M3-T21; CONTRIBUTING.md: no allocation in the frame loop): on the
//! pieces of the reference garments as the scene has them, with buffers that have already
//! held them, nothing: neither the copy of the outline, nor the flags of its edges, nor the
//! opening, at any ratio, also when it is refused (the line of a dart, a dart in the way, a
//! fold reached across) and when the garments alternate in the same buffers. It is what runs at every
//! frame of the drag of an opening.
//!
//! A test binary of its own with a single test: dhat's global allocator counts every block
//! allocated by the process, so nothing else may run concurrently.

#[path = "../../../tests/alloc/alone.rs"]
mod alone;
#[allow(dead_code)]
#[path = "../examples/make_golden.rs"]
mod make_golden;

use make_golden::golden_dir;
use mou_core::{Command, Engine, Mode, PatternEdgeKind, UiUpdate};
use mou_pattern::hem::copy_piece;
use mou_pattern::outline::{CentreKind, PatternPiece};
use mou_pattern::spread::{Rigid, SpreadError, SpreadWorkspace, spread, spread_edges};

fn blocks() -> u64 {
    dhat::HeapStats::get().total_blocks
}

/// The ratios of a drag: up to the largest and back to none.
const RATIOS: [f64; 8] = [1.02, 1.3, 1.6, 2.5, 6.0, 3.0, 1.1, 1.0];

/// A piece on the table: lengthened outline, centres, legs of its darts, its lines.
type Part = (
    PatternPiece,
    Vec<Option<CentreKind>>,
    Vec<[u32; 2]>,
    Vec<u32>,
);

/// Opens every line of every piece at `ratio`, each on a copy of the outline in `opened`.
/// Returns how many slits were made and how many openings were refused.
fn open(
    parts: &[Part],
    ratio: f64,
    opened: &mut PatternPiece,
    flags: &mut Vec<bool>,
    ws: &mut SpreadWorkspace,
) -> (u32, u32) {
    let (mut slits, mut refused) = (0, 0);
    for (piece, centre, legs, lines) in parts {
        let rigid = Rigid {
            centre,
            legs,
            rise: &[],
        };
        for &curve in lines {
            copy_piece(piece, opened);
            spread_edges(piece, curve, rigid, flags);
            match spread(opened, curve, ratio, rigid, ws) {
                Ok(done) => slits += done.slits,
                Err(error) => {
                    // Every line of the piece is asked: also those of its darts and of
                    // its centres, which cannot be opened.
                    assert_ne!(error, SpreadError::Malformed);
                    refused += 1;
                }
            }
        }
    }
    (slits, refused)
}

fn main() {
    alone::run(an_opening_does_not_allocate_once_the_buffers_have_grown);
}

fn an_opening_does_not_allocate_once_the_buffers_have_grown() {
    let _profiler = dhat::Profiler::builder().testing().build();

    let mut parts: Vec<Part> = Vec::new();
    for dir in ["gonna", "gonna-piega", "corpetto-piega"] {
        let path = golden_dir().join(dir).join("project.json");
        let json =
            std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let mut engine = Engine::new();
        engine.submit(Command::LoadDocument { json });
        engine.submit(Command::SetMode {
            mode: Mode::Pattern,
        });
        assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES);
        engine.mark_all_dirty();
        engine.process();
        let json = engine.write_update_json().expect("an update").to_owned();
        let update: UiUpdate = serde_json::from_str(&json).expect("an update");
        let view = update.pattern.expect("the pattern section");
        let pattern = &engine.scene().pattern;
        for piece_view in &view.pieces {
            let piece = pattern.hemmed(piece_view.id).expect("on the table").clone();
            let centre: Vec<Option<CentreKind>> = (piece_view.edges.iter())
                .map(|edge| match edge.kind {
                    PatternEdgeKind::Fold => Some(CentreKind::Fold),
                    PatternEdgeKind::CentreSeam => Some(CentreKind::Seam),
                    PatternEdgeKind::CentreOpen => Some(CentreKind::Open),
                    _ => None,
                })
                .collect();
            let slot = (pattern.seam_pieces())
                .position(|id| id == piece_view.id)
                .expect("in the seams");
            let legs: Vec<[u32; 2]> = pattern.seams().legs_of(slot).collect();
            let mut lines: Vec<u32> = piece.edges.iter().map(|edge| edge.curve).collect();
            lines.sort_unstable();
            lines.dedup();
            parts.push((piece, centre, legs, lines));
        }
    }
    assert_eq!(parts.len(), 6, "front and back of three garments");

    // Warm-up: the buffers hold every opening once.
    let mut opened = PatternPiece::new();
    let mut flags = Vec::new();
    let mut ws = SpreadWorkspace::new();
    for ratio in RATIOS {
        open(&parts, ratio, &mut opened, &mut flags, &mut ws);
    }

    let before = blocks();
    let (mut slits, mut refused) = (0, 0);
    for _ in 0..3 {
        for ratio in RATIOS {
            let (made, not) = open(&parts, ratio, &mut opened, &mut flags, &mut ws);
            slits += made;
            refused += not;
        }
    }
    let after = blocks();
    assert!(
        slits > 5000 && refused > 100,
        "{slits} slits, {refused} refusals"
    );
    assert_eq!(after - before, 0, "blocks allocated by the openings");
}
