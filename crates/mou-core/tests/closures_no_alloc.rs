//! What the drag of a zip along its seam allocates (M8-T09; CONTRIBUTING.md: no allocation in the
//! frame loop): once the buffers have grown, nothing, whatever the length, over the waist, on
//! and off its shortest and its longest. No cut line is made again: the margin of the seam
//! does not depend on the length.
//!
//! A test binary of its own with a single test: dhat's global allocator counts every block
//! allocated by the process, so nothing else may run concurrently.

#[path = "../../../tests/alloc/alone.rs"]
mod alone;

use mou_core::{
    Closure, ClosureFrom, ClosureKind, Command, CurveId, Edit, Engine, GestureId, Mode,
    PatternTarget, PointerPhase,
};

const FRAMES: u32 = 120;

fn frame(engine: &mut Engine, curve: CurveId, i: u32) -> bool {
    // Out to a length no seam has and back, 10 mm a frame.
    let steps = i % FRAMES;
    let steps = steps.min(FRAMES - steps) + 1;
    let edit = Edit::SetClosure {
        curve,
        closure: Some(Closure {
            from: ClosureFrom::Start,
            mm: Some(f64::from(steps) * 20.0),
            kind: ClosureKind::Zip,
        }),
    };
    engine.submit(Command::Edit {
        edit,
        gesture: Some(GestureId(9)),
    });
    engine.process();
    engine.write_update_json().is_some()
}

/// The slider of the zip along `curve` on the table: its target, where it is, and the way to
/// a longer zip.
fn slider(engine: &Engine, curve: CurveId) -> (PatternTarget, [f32; 2], [f32; 2]) {
    let view = engine.scene().pattern.view();
    let is_of = |c: u32| view.closures[c as usize].curve == curve;
    let mark = view
        .closure_marks
        .iter()
        .find(|m| m.slider && is_of(m.closure))
        .expect("a slider");
    let edge = view
        .closure_edges
        .iter()
        .find(|e| (e.piece, e.edge) == (mark.piece, mark.edge))
        .expect("its edge");
    let way = (edge.chain_mm[1] - edge.chain_mm[0]).signum();
    let target = PatternTarget::Closure {
        piece: mark.piece,
        curve,
    };
    #[allow(clippy::cast_possible_truncation)]
    let along = mark.along.map(|x| x * way as f32);
    (target, mark.at_mm, along)
}

/// The pointer `by` mm down the seam from where the slider was.
fn slide(
    engine: &mut Engine,
    (target, at, along): (PatternTarget, [f32; 2], [f32; 2]),
    phase: PointerPhase,
    i: u32,
) -> bool {
    #[allow(clippy::cast_precision_loss)]
    let by = 3.0 * (i % FRAMES).min(FRAMES - i % FRAMES) as f32;
    engine.submit(Command::PatternPointer {
        phase,
        gesture: GestureId(10),
        at_mm: [at[0] + along[0] * by, at[1] + along[1] * by],
        target,
    });
    engine.process();
    engine.write_update_json().is_some()
}

fn main() {
    alone::run(a_zip_dragged_along_its_seam_allocates_nothing);
}

fn a_zip_dragged_along_its_seam_allocates_nothing() {
    let _profiler = dhat::Profiler::builder().testing().build();
    for (name, curve) in [
        ("abito", CurveId::CENTRE_BACK),
        ("abito-monospalla", CurveId(4)),
        ("pantaloni", CurveId(2)),
    ] {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/golden")
            .join(name)
            .join("project.json");
        let json = std::fs::read_to_string(&path).expect("a golden garment");
        let mut engine = Engine::new();
        engine.submit(Command::LoadDocument { json });
        engine.submit(Command::SetMode {
            mode: Mode::Pattern,
        });
        assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES);
        for i in 0..2 * FRAMES {
            frame(&mut engine, curve, i);
        }
        let before = dhat::HeapStats::get().total_blocks;
        let cuts = engine.scene().pattern.cut_lines();
        let mut shown = 0;
        for i in 0..2 * FRAMES {
            shown += u32::from(frame(&mut engine, curve, i));
        }
        let blocks = dhat::HeapStats::get().total_blocks - before;
        assert!(shown > FRAMES, "{name}: {shown} frames changed the table");
        assert_eq!(engine.scene().pattern.cut_lines(), cuts, "{name}");
        assert_eq!(blocks, 0, "{name}: {blocks} blocks in {FRAMES} frames");

        // The same from the slider, with its chip (M8-T10).
        engine.submit(Command::EndGesture {
            gesture: GestureId(9),
        });
        let from = slider(&engine, curve);
        slide(&mut engine, from, PointerPhase::Down, 0);
        for i in 0..2 * FRAMES {
            slide(&mut engine, from, PointerPhase::Move, i);
        }
        assert!(engine.interaction().closure.is_some(), "{name}: the chip");
        let before = dhat::HeapStats::get().total_blocks;
        let mut shown = 0;
        for i in 0..2 * FRAMES {
            shown += u32::from(slide(&mut engine, from, PointerPhase::Move, i));
        }
        let blocks = dhat::HeapStats::get().total_blocks - before;
        assert!(shown > 10, "{name}: {shown} frames changed the table");
        assert_eq!(blocks, 0, "{name}: {blocks} blocks with the slider");
    }
}
