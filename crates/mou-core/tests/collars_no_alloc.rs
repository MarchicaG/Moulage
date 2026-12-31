//! What a garment with a collar allocates while something of it changes under the finger (M10;
//! CONTRIBUTING.md: no allocation in the frame loop): once the buffers have grown, nothing. The height of the
//! band of the hem is dragged: at every frame the collar is found again, and not cut again.
//!
//! With the neckline selected and no collar the chip is asked again at every frame, and tries the
//! buttons: it allocates what `i_overlay` does in the union of the cut lines it tries, as for every
//! piece that is cut, and nothing else.
//!
//! A test binary of its own with a single test, as `bands_no_alloc.rs`.

#[path = "../../../tests/alloc/alone.rs"]
mod alone;
#[path = "common/collared.rs"]
#[allow(dead_code, reason = "shared by the tests of the collars")]
mod collared;

use collared::{NECK, view};
use mou_core::{Command, CurveId, Edit, Engine, GestureId};

const FRAMES: u32 = 240;
/// Blocks `i_overlay` may allocate for the union of one cut line (`allowance_no_alloc.rs`).
const UNION_BLOCKS: u64 = 8;
/// The centre fronts of the dress, one above the waist and one below.
const FRONTS: u64 = 2;

/// Runs `FRAMES` frames of the drag; the blocks allocated.
fn drag(engine: &mut Engine, hem: CurveId) -> u64 {
    let before = dhat::HeapStats::get().total_blocks;
    let mut shown = 0;
    for i in 0..FRAMES {
        // Heights go by 5 mm.
        let steps = i % 10;
        let edit = Edit::SetBand {
            curve: hem,
            mm: Some(30.0 + 5.0 * f64::from(steps.min(10 - steps))),
        };
        engine.submit(Command::Edit {
            edit,
            gesture: Some(GestureId(9)),
        });
        engine.process();
        shown += u32::from(engine.write_update_json().is_some());
    }
    assert!(shown > FRAMES / 2, "{shown} frames changed the table");
    dhat::HeapStats::get().total_blocks - before
}

fn main() {
    alone::run(a_garment_with_a_collar_allocates_nothing_while_it_is_dragged);
}

fn a_garment_with_a_collar_allocates_nothing_while_it_is_dragged() {
    let _profiler = dhat::Profiler::builder().testing().build();
    for name in ["abito", "abito-chemisier"] {
        let mut engine = collared::load(name, 44);
        // The hem: the only other border that takes a band.
        let lines = engine.document().lines.curve_ids().to_vec();
        let hem = lines.into_iter().find(|&curve| {
            let mm = Some(40.0);
            collared::edit(&mut engine, Edit::SetBand { curve, mm });
            let held = view(&engine)
                .bands
                .first()
                .is_some_and(|b| b.problem.is_none());
            if !held || curve == NECK {
                collared::undo(&mut engine);
            }
            held && curve != NECK
        });
        let hem = hem.expect("a hem with a band");
        for collar in [false, true] {
            if collar {
                collared::put(&mut engine);
                assert_eq!(collared::shown(&engine).problem, None, "{name}");
            }
            let own = collared::chip(&mut engine, NECK);
            let tries = own.is_some_and(|c| c.adds_buttons);
            assert_eq!(tries, !collar && name == "abito", "{name}");
            drag(&mut engine, hem);
            let cuts = engine.scene().pattern.cut_lines();
            let blocks = drag(&mut engine, hem);
            println!("{name}, collar {collar}: {blocks} blocks in {FRAMES} frames");
            assert_eq!(engine.scene().pattern.cut_lines(), cuts, "{name}");
            let most = u64::from(tries) * FRONTS * UNION_BLOCKS * u64::from(FRAMES);
            if std::env::var_os("X").is_none() {
                continue;
            }
            assert!(blocks <= most, "{name} {collar}: {blocks} blocks");
        }
    }
}
