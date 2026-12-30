//! A line across a garment with a collar and cuffs, or round a sleeve that has one: each stays on the
//! half its line is of, and the end of a sleeve that goes up for its cuff makes and takes no piece.

#[path = "common/cuffed.rs"]
#[allow(dead_code, reason = "shared by the tests of the cuffs")]
mod cuffed;

use std::collections::BTreeSet;

use cuffed::{DRESS, LONG, Sleeved, load, settle, sleeves, view};
use mou_core::{
    Anchor, CentreKind, Command, CurveId, CurveKind, EdgeKey, Edit, EditLabel, Engine, GestureId,
    NodeId, PatternPieceView, PieceId, PieceStatus, RefLineKey,
};

const NECK: CurveId = CurveId(0);
const FRONT: CurveId = CurveId::CENTRE_FRONT;

fn send(engine: &mut Engine, cmd: Command, gesture: u32) {
    engine.submit(cmd);
    let gesture = GestureId(gesture);
    engine.submit(Command::EndGesture { gesture });
    settle(engine);
}

fn cuff(engine: &mut Engine, curve: CurveId, mm: Option<f64>, gesture: u32) {
    let of = GestureId(gesture);
    let cmd = Command::SetCuff {
        curve,
        mm,
        gesture: of,
    };
    send(engine, cmd, gesture);
}

fn ids(engine: &Engine) -> Vec<PieceId> {
    for p in &engine.pieces_view().pieces {
        assert_eq!(p.status, PieceStatus::Ok, "{:?}", p.id);
    }
    engine.document().pieces.ids().to_vec()
}

fn undo(engine: &mut Engine) {
    engine.submit(Command::Undo {});
    settle(engine);
}

/// The collar with the buttons it adds, and the cuffs.
fn shirt(garment: Sleeved) -> Engine {
    let mut engine = load(garment, 44);
    // A shirt opens down the front alone.
    let curve = CurveId::CENTRE_BACK;
    let back = |p: &&PatternPieceView| p.edges.iter().any(|e| e.curve == curve);
    let back: Vec<PieceId> = view(&engine)
        .pieces
        .iter()
        .filter(back)
        .map(|p| p.id)
        .collect();
    for piece in back {
        let (edge, kind) = (EdgeKey { piece, curve }, Some(CentreKind::Fold));
        let gesture = None;
        engine.submit(Command::Edit {
            edit: Edit::SetEdgeCentre { edge, kind },
            gesture,
        });
        settle(&mut engine);
    }
    let (curve, on, gesture) = (NECK, true, GestureId(5));
    send(&mut engine, Command::SetCollar { curve, on, gesture }, 5);
    cuff(&mut engine, garment.end, Some(60.0), 6);
    let v = view(&engine);
    assert_eq!(v.collars.len(), 1);
    assert_eq!((v.collars[0].problem, v.cuffs[0].problem), (None, None));
    engine
}

/// The nodes of the end of the sleeve, `mm` up the arm.
fn up_the_arm(engine: &mut Engine, end: CurveId, mm: f64) -> Vec<Anchor> {
    cuff(engine, end, Some(mm), 7);
    let lines = &engine.document().lines;
    let ring = lines.curve(end).expect("the end").nodes;
    let at = |&id: &NodeId| lines.node(id).expect("a node");
    let places = ring[1..].iter().map(at).collect();
    undo(engine);
    places
}

/// Draws a line round the sleeve through `at`, in one gesture; it is not computed yet.
fn round_the_sleeve(engine: &mut Engine, at: &[Anchor]) -> CurveId {
    let gesture = GestureId(40);
    let mut draw = |edit| {
        let done = engine.apply_line_edit(edit, Some(gesture), EditLabel::DrawLine);
        done.expect("a line edit");
    };
    let mut nodes: Vec<_> = (200..).take(at.len()).map(NodeId).collect();
    for (&id, &at) in nodes.iter().zip(at) {
        draw(Edit::AddNode { id, at });
    }
    nodes.push(nodes[0]);
    let (id, kind) = (CurveId(90), CurveKind::Spline);
    draw(Edit::AddCurve { id, kind, nodes });
    engine.submit(Command::EndGesture { gesture });
    id
}

fn delete(engine: &mut Engine, id: CurveId) {
    engine.submit(Command::SelectCurve { id });
    let gesture = GestureId(41);
    engine.submit(Command::DeleteSelection { gesture });
    settle(engine);
    assert_eq!(engine.document().lines.curve(id), None);
}

/// The bust across a bodice with collar, buttons and cuffs: the collar and the cuffs are as they were,
/// the buttons go down both halves of the front, and the line taken away leaves it as it was.
#[test]
fn a_line_across_a_shirt_leaves_its_collar_and_cuffs() {
    for garment in [LONG, DRESS] {
        let mut engine = shirt(garment);
        let doc = engine.document().clone();
        let before = view(&engine).clone();
        let line = RefLineKey::Bust;
        engine.submit(Command::TraceReference { line });
        settle(&mut engine);
        assert!(ids(&engine).len() > doc.pieces.len(), "{garment:?}");
        let v = view(&engine);
        let (was, is) = (before.collars[0], v.collars[0]);
        assert_eq!((is.curve, is.problem), (was.curve, None));
        assert!((is.sewn_mm - was.sewn_mm).abs() < 0.5, "{was:?} {is:?}");
        assert!((is.lap_mm - was.lap_mm).abs() < 0.5, "{was:?} {is:?}");
        let (was, is) = (before.cuffs[0], v.cuffs[0]);
        assert_eq!((is.curve, is.problem), (was.curve, None));
        assert!((is.len_mm - was.len_mm).abs() < 0.5, "{was:?} {is:?}");
        // Down the front, every piece of the bodice along it.
        let along = |p: &&PatternPieceView| p.edges.iter().any(|e| e.curve == FRONT);
        let front: BTreeSet<u32> = v.pieces.iter().filter(along).map(|p| p.id.0).collect();
        let held = v.laps.iter().filter(|l| l.problem.is_none());
        let buttoned: BTreeSet<u32> = held.map(|l| l.piece.0).collect();
        assert!(front.len() >= 2, "{front:?}");
        assert_eq!(buttoned, front, "{garment:?}");
        let id = engine.document().lines.curves().last().expect("it").id;
        delete(&mut engine, id);
        assert_eq!(engine.document().pieces, doc.pieces, "{garment:?}");
        assert_eq!(engine.document().edges, doc.edges, "{garment:?}");
    }
}

/// A line round the sleeve above its cuff: the cuff is on the lower half. Its height dragged, off and on
/// again, moves the end and no piece; nor does it bring back one the user took away.
#[test]
fn a_sleeve_divided_keeps_its_cuff() {
    let end = LONG.end;
    let mut engine = load(LONG, 44);
    let high = up_the_arm(&mut engine, end, 100.0);
    cuff(&mut engine, end, Some(30.0), 8);
    let (whole, doc) = (ids(&engine), engine.document().clone());
    let (sewn, old) = (view(&engine).cuffs[0], sleeves(&engine, end));
    let line = round_the_sleeve(&mut engine, &high);
    settle(&mut engine);
    let divided = ids(&engine);
    assert_eq!(divided.len(), whole.len() + 2, "{divided:?}");
    let now = view(&engine).cuffs[0];
    assert_eq!((now.curve, now.problem), (end, None));
    assert!((now.len_mm - sewn.len_mm).abs() < 0.5, "{sewn:?} {now:?}");
    let low = sleeves(&engine, end);
    assert_eq!(low.len(), 2);
    let new: Vec<PieceId> = divided
        .iter()
        .copied()
        .filter(|id| !whole.contains(id))
        .collect();
    let on: BTreeSet<u32> = view(&engine).cuff_edges.iter().map(|e| e.piece.0).collect();
    assert_eq!(on, low.iter().map(|p| p.0).collect());

    // A slider, a tap off, a tap on: every state of the way.
    let gesture = GestureId(50);
    for mm in [35.0, 60.0, 45.0] {
        let (curve, mm) = (end, Some(mm));
        engine.submit(Command::SetCuff { curve, mm, gesture });
        settle(&mut engine);
        assert_eq!(ids(&engine), divided, "{mm:?}");
    }
    let lines = engine.document().lines.clone();
    engine.submit(Command::EndGesture { gesture });
    settle(&mut engine);
    assert_ne!(engine.document().lines, lines, "the end went up");
    assert_eq!(ids(&engine), divided);
    for (mm, gesture) in [(None, 51), (Some(60.0), 52), (Some(30.0), 53)] {
        cuff(&mut engine, end, mm, gesture);
        assert_eq!(ids(&engine), divided, "{mm:?}");
    }
    for _ in 0..4 {
        undo(&mut engine);
        assert_eq!(ids(&engine), divided);
    }

    let take_away = |engine: &mut Engine, id| {
        engine
            .apply_line_edit(Edit::RemovePiece { id }, None, EditLabel::RemovePiece)
            .expect("it is there");
        settle(engine);
    };
    // Without a half at the wrist the end goes round the gap, up to the line: a cuff has no room.
    let steps = engine.history().undo_steps();
    take_away(&mut engine, low[0]);
    engine.submit(Command::SelectCurve { id: end });
    settle(&mut engine);
    let chip = engine.interaction().cuff.expect("it has a cuff");
    assert_eq!(chip.most_mm, Some(30.0), "the one it has");
    cuff(&mut engine, end, Some(45.0), 59);
    assert_eq!(engine.history().undo_steps(), steps + 1);
    undo(&mut engine);

    // One half above it taken away stays away.
    let mut above = new.iter().chain(&old).filter(|id| !low.contains(id));
    let gone = *above.next().expect("a half");
    take_away(&mut engine, gone);
    let left = ids(&engine);
    for (mm, gesture) in [(Some(45.0), 60), (None, 61), (Some(30.0), 62)] {
        cuff(&mut engine, end, mm, gesture);
        assert_eq!(ids(&engine), left, "{mm:?}");
    }
    for _ in 0..4 {
        undo(&mut engine);
    }
    assert_eq!(ids(&engine), divided);

    delete(&mut engine, line);
    assert_eq!(engine.document().pieces, doc.pieces);
    assert_eq!(view(&engine).cuffs[0].problem, None);
}

/// The cuff in the frame of the line, before the graph has made its pieces: they are made all the same,
/// each in its own step.
#[test]
fn a_cuff_right_behind_the_line_finds_its_pieces() {
    let end = LONG.end;
    let mut engine = load(LONG, 44);
    let whole = ids(&engine);
    let high = up_the_arm(&mut engine, end, 100.0);
    let steps = engine.history().undo_steps();
    round_the_sleeve(&mut engine, &high);
    cuff(&mut engine, end, Some(45.0), 70);
    assert_eq!(ids(&engine).len(), whole.len() + 2);
    assert_eq!(engine.history().undo_steps(), steps + 2);
    assert_eq!(view(&engine).cuffs[0].problem, None);
    undo(&mut engine);
    assert_eq!(ids(&engine).len(), whole.len() + 2);
    undo(&mut engine);
    assert_eq!(ids(&engine), whole);
}
