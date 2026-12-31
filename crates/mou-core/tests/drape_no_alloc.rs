//! What the garment on the body allocates (M4-T03; CONTRIBUTING.md: no allocation in the frame
//! loop): nothing in an update with nothing to do while it is worn, nothing when the pose is
//! asked for again ("Rimetti addosso": placed and packed again), nothing when the dress is
//! built again with every piece meshed anew, once the buffers have held it.
//!
//! A test binary of its own with a single test: dhat's global allocator counts every block
//! allocated by the process, so nothing else may run concurrently.

#[path = "../../../tests/alloc/alone.rs"]
mod alone;

use mou_core::scene::{DrapeInput, DrapeScene, DrapeStatus};
use mou_core::{Command, CurveId, Engine, FlounceSpec, GestureId, Mode};

const ABITO: &str = include_str!("../../../tests/golden/abito/project.json");

fn blocks() -> u64 {
    dhat::HeapStats::get().total_blocks
}

fn main() {
    alone::run(the_garment_allocates_nothing_once_it_has_grown);
}

fn the_garment_allocates_nothing_once_it_has_grown() {
    let _profiler = dhat::Profiler::builder().testing().build();
    let mut engine = Engine::new();
    engine.submit(Command::LoadDocument {
        json: ABITO.to_owned(),
    });
    engine.submit(Command::ApplySize {
        size: 44,
        gesture: GestureId(9000),
    });
    engine.submit(Command::SetMode { mode: Mode::Body });
    engine.submit(Command::SetWorn { on: true });
    engine.settle();
    assert_eq!(engine.scene().drape.status(), DrapeStatus::Ready);

    // Worn and still: the frames of the graph allocate nothing.
    let before = blocks();
    for _ in 0..20 {
        engine.process();
    }
    assert_eq!(blocks() - before, 0, "an update with the garment still");

    built_again(&engine);
    // The same with a flounce in the side seams, and with buttons down the front (M8).
    let side = |flounce| Command::SetFlounce {
        curve: CurveId(14),
        flounce,
        gesture: GestureId(2),
    };
    engine.submit(side(Some(FlounceSpec {
        depth_mm: 80.0,
        fullness: 2.0,
    })));
    engine.settle();
    assert!(built_again(&engine).flounce().is_some());
    engine.submit(side(None));
    engine.submit(Command::SetButtons {
        curve: CurveId::CENTRE_FRONT,
        mm: Some(18),
        gesture: GestureId(1),
    });
    engine.settle();
    assert!(built_again(&engine).buttons().buttons.len() > 4);
}

fn built_again(engine: &Engine) -> DrapeScene {
    // The scene by itself: built twice to grow, then the pose again, then from nothing.
    let input = DrapeInput {
        body: &engine.scene().body,
        pattern: &engine.scene().pattern,
        on: true,
        curves_done: true,
        clock: None,
        hold: false,
    };
    let mut scene = DrapeScene::new();
    scene.update(&input);
    scene.request_pose();
    scene.update(&input);
    let before = blocks();
    scene.request_pose();
    scene.update(&input);
    assert_eq!(scene.status(), DrapeStatus::Ready);
    assert_eq!(blocks() - before, 0, "the pose asked for again");

    // Every piece meshed anew, in buffers that held the dress.
    let off = DrapeInput { on: false, ..input };
    scene.update(&off);
    scene.forget_meshes();
    let meshed = scene.builds().1;
    let before = blocks();
    scene.update(&input);
    let after = blocks();
    assert_eq!(scene.builds().1 - meshed, 4, "the four pieces of the dress");
    assert_eq!(scene.status(), DrapeStatus::Ready);
    assert_eq!(after - before, 0, "the dress built again");
    scene
}
