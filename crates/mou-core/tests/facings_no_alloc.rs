//! What a garment with facings allocates (M8, T3; CONTRIBUTING.md: no allocation in the frame loop),
//! once the buffers have grown: nothing at rest, nothing in a gesture that leaves the facings as
//! they are, and in one that changes them only what the union of the margins of `cut_line` does
//! (`i_overlay`), as for every piece that is cut.
//!
//! A test binary of its own with a single test: dhat's global allocator counts every block
//! allocated by the process, so nothing else may run concurrently.

#[path = "../../../tests/alloc/alone.rs"]
mod alone;

use mou_core::{Command, CurveId, Edit, Engine, GestureId, Mode};

const FRAMES: u32 = 240;
/// Blocks of one cut line: 3 to 6 measured, by the shape of the piece.
const BLOCKS_A_CUT: u64 = 6;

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
    alone::run(a_garment_with_facings_allocates_only_its_cut_lines);
}

fn a_garment_with_facings_allocates_only_its_cut_lines() {
    let _profiler = dhat::Profiler::builder().testing().build();
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/golden/abito/project.json");
    let json = std::fs::read_to_string(&path).expect("a golden garment");
    let mut engine = Engine::new();
    engine.submit(Command::LoadDocument { json });
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES);
    let faceable = engine.scene().pattern.view().faceable.clone();
    assert_eq!(faceable.len(), 2, "neckline and armhole");
    for &curve in &faceable {
        engine.submit(Command::Edit {
            edit: Edit::SetFacing {
                curve,
                mm: Some(60.0),
            },
            gesture: None,
        });
        assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES);
    }
    let parts = engine.scene().pattern.facings().parts().len();
    assert_eq!(parts, 4);

    // From 1 to 13 and back.
    let wave = |i: u32| f64::from((i % 24).min(24 - i % 24) + 1);
    let width = |i: u32| {
        Some(Edit::SetFacing {
            curve: faceable[0],
            mm: Some(30.0 + 2.0 * wave(i)),
        })
    };
    run(&mut engine, width);
    let (shown, blocks) = run(&mut engine, width);
    assert!(shown > FRAMES / 2, "{shown}");
    let cuts = u64::from(shown) * parts as u64;
    println!("{blocks} blocks for {cuts} cut lines");
    assert!(blocks <= BLOCKS_A_CUT * cuts, "{blocks} for {cuts}");

    // A waistband that no border takes: the facings stay as they are.
    let other = |i: u32| {
        Some(Edit::SetBand {
            curve: CurveId(4),
            mm: Some(15.0 + 5.0 * wave(i)),
        })
    };
    run(&mut engine, other);
    let (shown, blocks) = run(&mut engine, other);
    assert!(shown > FRAMES / 2, "{shown}");
    assert_eq!(blocks, 0, "a gesture beside the facings");

    let (_, blocks) = run(&mut engine, |_| None);
    assert_eq!(blocks, 0, "at rest");
}
