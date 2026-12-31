//! What the table allocates with the mirror on (M3-T16; CONTRIBUTING.md: no allocation in the frame
//! loop): a half front traced with the mirror, on the fold, then sewn at the centre. Idle
//! frames allocate nothing; a margin dragged on the table allocates only what `i_overlay`
//! allocates inside the union of each cut line it makes, as without a centre
//! (`no_alloc.rs`); the other half of the piece on the fold, the centres of the edges and the
//! seam of the piece with its copy allocate nothing.
//!
//! A test binary of its own with a single test: dhat's global allocator counts every block
//! allocated by the process, so nothing else may run concurrently.

#[path = "../../../tests/alloc/alone.rs"]
mod alone;
#[path = "common/lines.rs"]
mod lines;

use mou_core::{
    CentreKind, Command, CurveId, CurveKind, EdgeKey, Edit, EditLabel, Engine, GestureId,
    LandmarkKey, Mode, PatternEdgeKind, PatternTarget, PieceId, PointerPhase,
};

/// Blocks `i_overlay` may allocate for the union of one cut line (`no_alloc.rs`).
const UNION_BLOCKS: u64 = 8;

const FRAMES: u32 = 400;

fn blocks() -> u64 {
    dhat::HeapStats::get().total_blocks
}

fn frame(engine: &mut Engine) -> bool {
    engine.process();
    engine.write_update_json().is_some()
}

/// Idle frames: nothing.
fn idle(engine: &mut Engine, what: &str) {
    while frame(engine) {}
    let before = blocks();
    for _ in 0..FRAMES {
        assert!(!frame(engine), "{what}: idle");
    }
    let idle = blocks() - before;
    assert_eq!(idle, 0, "{what}: idle frames allocated {idle} blocks");
}

/// The margin of the first edge of `kind` of piece `id` dragged back and forth on the table;
/// returns the blocks and the cut lines made.
fn margin_drag(
    engine: &mut Engine,
    id: PieceId,
    kind: PatternEdgeKind,
    gesture: u32,
) -> (u64, u64) {
    let view = engine.scene().pattern.view();
    let geometry = engine.pattern_geometry();
    let p = view
        .pieces
        .iter()
        .find(|p| p.id == id)
        .expect("on the table");
    let e = p
        .edges
        .iter()
        .find(|e| e.kind == kind)
        .expect("an edge of that kind");
    let i = 2 * (e.span.offset + e.span.count / 2) as usize;
    let at = [p.at_mm[0] + geometry[i], p.at_mm[1] + geometry[i + 1]];
    let target = PatternTarget::Margin {
        piece: id,
        curve: e.curve,
    };
    let send = |engine: &mut Engine, phase, i: u32| {
        #[allow(clippy::cast_precision_loss)]
        let d = (i % 40) as f32 - 20.0;
        engine.submit(Command::PatternPointer {
            phase,
            gesture: GestureId(gesture),
            at_mm: [at[0] + d, at[1] + d],
            target,
        });
    };
    send(engine, PointerPhase::Down, 0);
    for i in 0..80 {
        send(engine, PointerPhase::Move, i);
        frame(engine);
    }
    let (flattens, cuts) = (
        engine.scene().pattern.flattens(),
        engine.scene().pattern.cut_lines(),
    );
    let before = blocks();
    for i in 0..FRAMES {
        send(engine, PointerPhase::Move, i);
        frame(engine);
    }
    let dragged = blocks() - before;
    let pattern = &engine.scene().pattern;
    assert_eq!(pattern.flattens(), flattens, "a margin flattens nothing");
    let cut = pattern.cut_lines() - cuts;
    send(engine, PointerPhase::Up, 0);
    frame(engine);
    (dragged, cut)
}

fn main() {
    alone::run(the_table_with_the_mirror_does_not_allocate);
}

fn the_table_with_the_mirror_does_not_allocate() {
    let _profiler = dhat::Profiler::builder().testing().build();
    let mut engine = Engine::new();
    assert!(engine.document().symmetry);
    let anchors = [
        LandmarkKey::NeckFront,
        LandmarkKey::NeckSideL,
        LandmarkKey::ShoulderL,
        LandmarkKey::UnderarmL,
        LandmarkKey::WaistSideL,
        LandmarkKey::WaistFront,
    ]
    .map(|key| lines::landmark(&engine, key));
    lines::add_curve(&mut engine, CurveKind::Geodesic, &anchors, false);
    let id = engine.new_piece_id().expect("ids left");
    let seed = lines::landmark(&engine, LandmarkKey::BustApexL);
    let edit = Edit::AddPiece {
        id,
        seed,
        name: Box::default(),
    };
    engine
        .apply_line_edit(edit, None, EditLabel::AddPiece)
        .expect("a piece");
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    engine.settle();
    let view = engine.scene().pattern.view();
    assert!(
        view.pieces[0]
            .edges
            .iter()
            .any(|e| e.kind == PatternEdgeKind::Fold)
    );
    assert!(view.pieces[0].unfolded.count > 0, "the other half");

    idle(&mut engine, "on the fold");
    let (dragged, cut) = margin_drag(&mut engine, id, PatternEdgeKind::Free, 10);
    println!("on the fold, margin drag, {FRAMES} frames: {dragged} blocks, {cut} cut lines");
    assert!(
        cut > 0 && dragged <= cut * UNION_BLOCKS,
        "{dragged} blocks, {cut} cut lines"
    );
    idle(&mut engine, "on the fold, after the drag");

    // Sewn at the centre: the margin of the centre itself.
    engine.submit(Command::Edit {
        edit: Edit::SetEdgeCentre {
            edge: EdgeKey {
                piece: id,
                curve: CurveId::CENTRE_FRONT,
            },
            kind: Some(CentreKind::Seam),
        },
        gesture: None,
    });
    engine.settle();
    idle(&mut engine, "sewn");
    let (dragged, cut) = margin_drag(&mut engine, id, PatternEdgeKind::CentreSeam, 11);
    println!("sewn, margin drag of the centre, {FRAMES} frames: {dragged} blocks, {cut} cut lines");
    assert!(
        cut > 0 && dragged <= cut * UNION_BLOCKS,
        "{dragged} blocks, {cut} cut lines"
    );
    idle(&mut engine, "sewn, after the drag");
}
