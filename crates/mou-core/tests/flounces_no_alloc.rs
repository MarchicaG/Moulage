//! What a garment with a flounce allocates (CONTRIBUTING.md: no allocation in the frame loop), once the
//! buffers have grown: nothing at rest, and nothing while the depth or the fullness follows the
//! finger, for the garment keeps its cut lines and those of the rings are written by hand.
//!
//! A test binary of its own with a single test: dhat counts every block of the process.

#[path = "../../../tests/alloc/alone.rs"]
mod alone;
#[path = "common/fly.rs"]
#[allow(dead_code)]
mod common;

use common::load;
use mou_core::{Command, CurveId, Engine, FlounceSpec, GestureId};

const FRAMES: u32 = 240;

fn run(
    engine: &mut Engine,
    curve: CurveId,
    spec: impl Fn(u32) -> Option<FlounceSpec>,
) -> (u32, u64) {
    let before = dhat::HeapStats::get().total_blocks;
    let mut shown = 0;
    for i in 0..FRAMES {
        if let Some(flounce) = spec(i) {
            engine.submit(Command::SetFlounce {
                curve,
                flounce: Some(flounce),
                gesture: GestureId(9),
            });
        }
        engine.process();
        shown += u32::from(engine.write_update_json().is_some());
    }
    (shown, dhat::HeapStats::get().total_blocks - before)
}

fn main() {
    alone::run(a_garment_with_a_flounce_allocates_nothing_in_the_loop);
}

fn a_garment_with_a_flounce_allocates_nothing_in_the_loop() {
    let _profiler = dhat::Profiler::builder().testing().build();
    let there_and_back = |i: u32| f64::from((i % 40).min(40 - i % 40));
    let depth = |i| {
        let (depth_mm, fullness) = (50.0 + 5.0 * there_and_back(i), 2.0);
        Some(FlounceSpec { depth_mm, fullness })
    };
    let fullness = |i| {
        let (depth_mm, fullness) = (80.0, 1.5 + there_and_back(i) / 20.0);
        Some(FlounceSpec { depth_mm, fullness })
    };
    // A hem, and a seam.
    for (name, curve) in [("gonna-ruota", CurveId(1)), ("abito", CurveId(14))] {
        let mut engine = load(name, 44);
        for spec in [&depth as &dyn Fn(u32) -> _, &fullness] {
            run(&mut engine, curve, spec);
            run(&mut engine, curve, spec);
            let (shown, blocks) = run(&mut engine, curve, spec);
            assert!(shown > FRAMES / 2, "{shown}");
            assert_eq!(blocks, 0, "{name}: in the gesture");
        }
        let (_, blocks) = run(&mut engine, curve, |_| None);
        assert_eq!(blocks, 0, "{name}: at rest");
    }
}
