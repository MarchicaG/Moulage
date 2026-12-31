//! What "can it be put on?" allocates (M8-T04; CONTRIBUTING.md: no allocation in the frame loop):
//! nothing, once its buffers have seen the garments, with a "no" and its remedy too, one zip,
//! two, or what to widen.
//!
//! A test binary of its own with a single test: dhat's global allocator counts every block
//! allocated by the process, so nothing else may run concurrently.

#[path = "../../../tests/alloc/alone.rs"]
mod alone;
#[allow(dead_code)]
#[path = "common/entry_garment.rs"]
mod entry_garment;
#[allow(dead_code)]
#[path = "common/sim_garment.rs"]
mod sim_garment;

use entry_garment::EntryGarment;
use mou_core::scene::entry::{EntryOpenings, EntryWork, Verdict, check};
use mou_core::{CentreKind, Command, CurveId, EdgeKey, Edit, Engine, PieceId};

/// Both centres of every piece on the fold.
fn fold(engine: &mut Engine) {
    let pieces: Vec<PieceId> = engine.scene().pattern.seam_pieces().collect();
    for piece in pieces {
        for curve in [CurveId::CENTRE_BACK, CurveId::CENTRE_FRONT] {
            let edge = EdgeKey { piece, curve };
            let kind = Some(CentreKind::Fold);
            engine.submit(Command::Edit {
                edit: Edit::SetEdgeCentre { edge, kind },
                gesture: None,
            });
        }
    }
    assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES);
}

fn main() {
    alone::run(the_check_allocates_nothing);
}

fn the_check_allocates_nothing() {
    let _profiler = dhat::Profiler::builder().testing().build();
    let garments: Vec<_> = ["abito-lungo", "tuta", "abito-monospalla", "gonna-guidata"]
        .iter()
        .flat_map(|name| {
            let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../tests/golden")
                .join(name)
                .join("project.json");
            let json = std::fs::read_to_string(path).expect("a garment");
            [(38, false), (54, false), (38, true), (54, true)].map(|(size, folded)| {
                let mut engine = sim_garment::garment(&json, size);
                if folded {
                    fold(&mut engine);
                }
                let read = EntryGarment::of(&engine);
                let worn = read.worn(&engine);
                (read, worn)
            })
        })
        .collect();
    let pieces: Vec<_> = garments.iter().map(|g| g.0.pieces()).collect();
    let shut = EntryOpenings::default();
    let mut ws = EntryWork::default();
    let mut round = || {
        let (mut no, mut remedies, mut two, mut widen) = (0, 0, 0, 0);
        for ((garment, worn), pieces) in garments.iter().zip(&pieces) {
            for openings in [&shut, worn] {
                let found = check(&garment.input(pieces, openings), &mut ws);
                no += u32::from(found.verdict == Verdict::No);
                remedies += u32::from(found.remedy.is_some());
                two += u32::from(found.also.is_some());
                widen += u32::from(found.widen[0].is_some());
            }
        }
        (no, remedies, two, widen)
    };
    let first = round();
    assert!(first.0 >= 8 && first.1 >= 8, "{first:?}");
    assert!(first.2 >= 4 && first.3 >= 1, "{first:?}");
    let before = dhat::HeapStats::get().total_blocks;
    for _ in 0..10 {
        assert_eq!(round(), first);
    }
    let blocks = dhat::HeapStats::get().total_blocks - before;
    assert_eq!(blocks, 0, "{blocks} blocks in 10 rounds");
}
