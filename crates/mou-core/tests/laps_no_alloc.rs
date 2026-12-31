//! What a buttoned garment allocates (M8, T3; CONTRIBUTING.md: no allocation in the frame loop), once
//! the buffers have grown: nothing at rest, and while a margin is dragged only what the union of
//! `cut_line` does (`i_overlay`), as for every piece that is cut: the lap itself does not.
//!
//! A test binary of its own with a single test: dhat's global allocator counts every block
//! allocated by the process, so nothing else may run concurrently.

#[path = "../../../tests/alloc/alone.rs"]
mod alone;

use mou_core::{CentreKind, Command, CurveId, EdgeKey, Edit, Engine, GestureId, Mode, PieceId};

/// The front.
const PIECE: PieceId = PieceId(0);
const FRAMES: u32 = 240;
/// Blocks the front with its lap and the facing take more than the front alone, 9 measured: all of
/// `i_overlay` (its union of two pieces, one with corners it has to simplify).
const BLOCKS_MORE: u64 = 9;

/// Runs `FRAMES` frames of `edit`; how many changed the table, and the blocks allocated.
fn run(engine: &mut Engine, edit: impl Fn(u32) -> Option<Edit>) -> (u32, u64) {
    let before = dhat::HeapStats::get().total_blocks;
    let mut shown = 0;
    for i in 0..FRAMES {
        if let Some(edit) = edit(i) {
            engine.submit(Command::Edit {
                edit,
                gesture: Some(GestureId(9)),
            });
        }
        engine.process();
        shown += u32::from(engine.write_update_json().is_some());
    }
    (shown, dhat::HeapStats::get().total_blocks - before)
}

fn main() {
    alone::run(a_buttoned_garment_allocates_only_its_cut_lines);
}

fn a_buttoned_garment_allocates_only_its_cut_lines() {
    let _profiler = dhat::Profiler::builder().testing().build();
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/golden/corpetto-piega/project.json");
    let json = std::fs::read_to_string(&path).expect("a golden garment");
    let mut engine = Engine::new();
    engine.submit(Command::LoadDocument { json });
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES);
    let front = |engine: &mut Engine, kind| {
        let edit = Edit::SetEdgeCentre {
            edge: EdgeKey {
                piece: PIECE,
                curve: CurveId::CENTRE_FRONT,
            },
            kind: Some(kind),
        };
        engine.submit(Command::Edit {
            edit,
            gesture: None,
        });
        assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES);
    };
    // The neckline: its margin is on the front, on the lap and on the facing.
    let margin = |i: u32| {
        Some(Edit::SetEdgeAllowance {
            edge: EdgeKey {
                piece: PIECE,
                curve: CurveId(0),
            },
            mm: Some(6.0 + f64::from((i % 24).min(24 - i % 24))),
        })
    };
    // What the front alone takes, open.
    front(&mut engine, CentreKind::Open);
    run(&mut engine, margin);
    let (_, open) = run(&mut engine, margin);
    front(&mut engine, CentreKind::Buttons { mm: 12 });
    let laps = engine.scene().pattern.laps();
    assert_eq!(laps.parts().len(), 1);
    run(&mut engine, margin);
    let (shown, blocks) = run(&mut engine, margin);
    assert!(shown > FRAMES / 2, "{shown}");
    println!("{blocks} blocks, {open} without the lap");
    let most = open + BLOCKS_MORE * u64::from(FRAMES);
    assert!(blocks <= most, "{blocks}, at most {most}");

    let (_, blocks) = run(&mut engine, |_| None);
    assert_eq!(blocks, 0, "at rest");
}
