//! The finished sleeve ends where it was drawn, cuff included (M10, `docs/plans/M10-colletto.md`,
//! "Polsino"): `setCuff` moves the end of the sleeve up the arm by the height of the cuff in the same
//! step of undo, with the slider and back down with the cuff; no higher than there is room for, so that
//! a file opened again is read as it was drawn.

#[path = "common/cuffed.rs"]
#[allow(dead_code, reason = "shared by the tests of the cuffs")]
mod cuffed;

use cuffed::{
    DRESS, DRESS_GATHERED, EASY_MM, LONG, LONG_GATHERED, SHIRT, SIZES, Sleeved, girth, load, open,
    resize, settle, shown, sleeves, view,
};
use mou_core::scene::arm_shift::{ArmShift, Around};
use mou_core::scene::curves::anchor;
use mou_core::{
    Anchor, Command, CurveId, CurveKind, Edit, EditLabel, Engine, GestureId, NodeId, PieceId,
};

/// A short sleeve in one piece on a bodice.
const SHORT: Sleeved = Sleeved {
    name: "corpetto-manica",
    end: CurveId(11),
    gathered: false,
};
const LONGS: [Sleeved; 4] = [LONG, LONG_GATHERED, DRESS, DRESS_GATHERED];

fn set(engine: &mut Engine, curve: CurveId, mm: Option<f64>, gesture: u32) {
    let gesture = GestureId(gesture);
    engine.submit(Command::SetCuff { curve, mm, gesture });
    settle(engine);
}

fn tap(engine: &mut Engine, curve: CurveId, mm: Option<f64>, gesture: u32) {
    set(engine, curve, mm, gesture);
    engine.submit(Command::EndGesture {
        gesture: GestureId(gesture),
    });
    settle(engine);
}

/// The highest cuff the chip gives room for; `Some(None)`: not even the lowest.
#[allow(clippy::option_option, reason = "no chip, and no room")]
fn most(engine: &mut Engine, curve: CurveId) -> Option<Option<f64>> {
    engine.submit(Command::SelectCurve { id: curve });
    settle(engine);
    let chip = engine.interaction().cuff?;
    assert_eq!(chip.curve, curve);
    Some(chip.most_mm)
}

fn height(engine: &Engine, curve: CurveId) -> Option<f64> {
    engine.document().edges.bands().cuff(curve)
}

fn reopened(engine: &mut Engine) -> Engine {
    engine.submit(Command::SaveDocument {});
    engine.process();
    open(engine.take_document())
}

/// The lengths of the sleeve down to its end, mm: every seam that reaches it, on each side (that of the
/// outside starts at the shoulder), and the height of each piece over the chord of its end.
fn lengths(engine: &Engine, end: CurveId) -> Vec<f64> {
    let mut all = Vec::new();
    for id in sleeves(engine, end) {
        let piece = view(engine)
            .pieces
            .iter()
            .find(|p| p.id == id)
            .expect("a piece");
        let lines = &engine.document().lines;
        let ring = lines.curve(end).expect("the end").nodes;
        for edge in &piece.edges {
            let line = lines.curve(edge.curve);
            if edge.curve != end && line.is_some_and(|l| l.nodes.iter().any(|n| ring.contains(n))) {
                all.push(edge.len_mm);
            }
        }
        let flat = engine.scene().pattern.opened(id).expect("flat");
        let hem = flat.edges.iter().find(|e| e.curve == end.0).expect("a hem");
        let hem = &flat.points[hem.line.start as usize..hem.line.end as usize];
        let across = (hem[hem.len() - 1] - hem[0]).normalize().perp();
        let far = flat.points.iter().map(|p| (*p - hem[0]).dot(across).abs());
        all.push(far.fold(0.0, f64::max));
    }
    all
}

/// The nodes of `curve` on the body, mm.
fn nodes(engine: &Engine, curve: CurveId) -> Vec<glam::Vec3A> {
    let body = &engine.scene().body;
    let surface = body.surface();
    let lines = &engine.document().lines;
    let place = |&id: &NodeId| {
        let at = body
            .surface_point(lines.node(id).expect("a node"))
            .expect("on the body");
        at.position(surface.topo, surface.pos)
    };
    let ids = lines.curve(curve).expect("a line").nodes;
    ids.iter().map(place).collect()
}

fn farthest(a: &[glam::Vec3A], b: &[glam::Vec3A]) -> f32 {
    let far = a.iter().zip(b).map(|(a, b)| a.distance(*b));
    far.fold(0.0, f32::max)
}

/// The seam from the shoulder to the end of the sleeve, the one under the arm and the height of the
/// piece of the outside, at the nine sizes; and the cuff is as long as the end up there. A hand passes:
/// 60 mm higher the end is wider, so also the gathered one, that opened at the wrist.
#[test]
fn the_finished_sleeve_is_as_long_as_drawn() {
    for garment in LONGS {
        let mut plain = load(garment, 44);
        let mut engine = load(garment, 44);
        tap(&mut engine, garment.end, Some(60.0), 7);
        for size in SIZES {
            let what = format!("{garment:?} {size}");
            resize(&mut plain, size);
            resize(&mut engine, size);
            let (drawn, now) = (lengths(&plain, garment.end), lengths(&engine, garment.end));
            assert_eq!((drawn.len(), now.len()), (6, 6), "{what}");
            for (i, (drawn, now)) in drawn.iter().zip(&now).enumerate() {
                let off = now + 60.0 - drawn;
                // The piece under the arm bends at the elbow: the chord of its end turns.
                let most = if i == 5 { 3.5 } else { 1.5 };
                assert!(off.abs() < most, "{what}: {i} {off}");
            }
            let (own, sewn) = (shown(&engine), girth(&engine, garment.end));
            assert!((own.len_mm - sewn).abs() < 0.01, "{what}: {own:?} {sewn}");
            assert_eq!((own.problem, own.opens_mm), (None, None), "{what}");
            assert!(sewn >= EASY_MM, "{what}: {sewn}");
        }
    }
}

/// The tap, a drag and the switch are one step each, and each comes back with undo and redo. The
/// lines stay the same, and a drag back to where it began leaves nothing.
#[test]
fn each_is_one_step() {
    let end = LONG.end;
    let mut engine = load(LONG, 44);
    let steps = engine.history().undo_steps();
    let drawn = engine.document().clone();
    let ids: Vec<_> = view(&engine).pieces.iter().map(|p| p.id).collect();
    let mut docs = vec![drawn.clone()];
    tap(&mut engine, end, Some(60.0), 7);
    docs.push(engine.document().clone());
    for mm in [65.0, 80.0, 100.0, 45.0, 30.0] {
        set(&mut engine, end, Some(mm), 8);
    }
    engine.submit(Command::EndGesture {
        gesture: GestureId(8),
    });
    // Until then the cuff alone changed: the garment is not cut again at every step of the slider.
    assert_eq!(engine.document().lines, docs[1].lines);
    assert_eq!(most(&mut engine, end), Some(Some(100.0)));
    assert_ne!(engine.document().lines, docs[1].lines);
    docs.push(engine.document().clone());
    tap(&mut engine, end, None, 9);
    assert_eq!(engine.document(), &drawn);
    docs.push(drawn.clone());
    assert_eq!(engine.history().undo_steps(), steps + 3);
    assert_eq!(engine.history().undo_label(), Some(EditLabel::SetCuff));
    for doc in docs.iter().rev().skip(1) {
        engine.submit(Command::Undo {});
        settle(&mut engine);
        assert_eq!(engine.document(), doc);
    }
    for doc in &docs[1..] {
        engine.submit(Command::Redo {});
        settle(&mut engine);
        assert_eq!(engine.document(), doc);
        let now: Vec<_> = view(&engine).pieces.iter().map(|p| p.id).collect();
        assert_eq!(now, ids);
    }
    // After an undo the cuff still knows where the line was drawn.
    engine.submit(Command::Undo {});
    tap(&mut engine, end, Some(75.0), 10);
    tap(&mut engine, end, Some(30.0), 11);
    assert_eq!(engine.document(), &docs[2]);
    for mm in [50.0, 90.0, 30.0] {
        set(&mut engine, end, Some(mm), 12);
    }
    engine.submit(Command::EndGesture {
        gesture: GestureId(12),
    });
    settle(&mut engine);
    assert_eq!(engine.document(), &docs[2]);
    tap(&mut engine, end, None, 13);
    assert_eq!(engine.document(), &drawn);
}

/// Up and down ten times the line does not drift: exact in a session, also with another size in
/// between, and within a hundredth of a millimetre if the file is opened again every time.
#[test]
fn the_line_does_not_drift() {
    for garment in [LONG, DRESS] {
        let end = garment.end;
        let mut engine = load(garment, 44);
        let drawn = nodes(&engine, end);
        let mut again = load(garment, 44);
        for i in 0..10 {
            let gesture = 20 + 4 * i;
            tap(&mut engine, end, Some(60.0), gesture);
            tap(&mut engine, end, Some(100.0), gesture + 1);
            resize(&mut engine, SIZES[i as usize % SIZES.len()]);
            tap(&mut engine, end, Some(35.0), gesture + 2);
            tap(&mut engine, end, None, gesture + 3);
            resize(&mut engine, 44);
            assert_eq!(farthest(&nodes(&engine, end), &drawn), 0.0, "{i}");
            again = reopened(&mut again);
            tap(&mut again, end, Some(60.0), 7);
            again = reopened(&mut again);
            assert_eq!(most(&mut again, end), Some(Some(100.0)));
            tap(&mut again, end, Some(95.0), 7);
            again = reopened(&mut again);
            tap(&mut again, end, None, 7);
        }
        let off = farthest(&nodes(&again, end), &drawn);
        assert!(off < 0.01, "{garment:?}: {off}");
    }
}

/// How far the end is above `drawn`, the farthest of its nodes, mm.
fn up(engine: &Engine, end: CurveId, drawn: &[glam::Vec3A]) -> f64 {
    f64::from(farthest(&nodes(engine, end), drawn))
}

/// A short sleeve takes a cuff as high as there is room for, and no higher: it is always the height of
/// the cuff under its line that the sleeve was drawn. So a file opened again gives another height, and
/// the end drawn, as if it had never been closed.
#[test]
fn a_file_opened_again_knows_where_the_sleeve_was_drawn() {
    let mut capped = 0;
    for garment in [SHIRT, SHORT, LONG] {
        for size in [38, 44, 54] {
            let end = garment.end;
            let mut engine = load(garment, size);
            let drawn = nodes(&engine, end);
            let room = most(&mut engine, end).expect("a sleeve").expect("room");
            for asked in [30.0, 40.0, 60.0, 80.0, 100.0] {
                let what = format!("{garment:?} {size}: {asked} of {room}");
                let mut engine = load(garment, size);
                tap(&mut engine, end, Some(asked), 7);
                let own = height(&engine, end).expect("a cuff");
                assert_eq!(own.to_bits(), asked.min(room).to_bits(), "{what}");
                capped += u32::from(own < asked);
                assert!((up(&engine, end, &drawn) - own).abs() < 0.5, "{what}");
                assert_eq!(shown(&engine).problem, None, "{what}");
                let mut engine = reopened(&mut engine);
                assert_eq!(most(&mut engine, end), Some(Some(room)), "{what}");
                for mm in [30.0, room, 35.0] {
                    tap(&mut engine, end, Some(mm), 8);
                    let mm = mm.min(room);
                    assert_eq!(height(&engine, end), Some(mm), "{what}");
                    assert!((up(&engine, end, &drawn) - mm).abs() < 0.5, "{what} {mm}");
                    engine = reopened(&mut engine);
                }
                tap(&mut engine, end, None, 9);
                assert!(up(&engine, end, &drawn) < 0.05, "{what}");
            }
        }
    }
    assert!(capped > 0);
}

/// Put at a size and taken away at another the line is back where it was drawn, to the bit, in the same
/// session. A file saved at another size than the cuff was put at is read at that one: the arm is as
/// much longer or shorter there, and so far is the line, the more the shorter the sleeve
/// (`docs/plans/M10-colletto.md`, "Polsino").
#[test]
fn another_size_in_between() {
    for (garment, most_off) in [(LONG, 5.0), (DRESS, 5.0), (SHIRT, 26.0)] {
        let end = garment.end;
        for (a, b) in [(38, 54), (54, 38), (44, 50)] {
            let mut plain = load(garment, a);
            resize(&mut plain, b);
            let mut engine = load(garment, a);
            tap(&mut engine, end, Some(60.0), 7);
            resize(&mut engine, b);
            let mut again = reopened(&mut engine);
            tap(&mut engine, end, None, 9);
            assert_eq!(engine.document().lines, plain.document().lines);
            tap(&mut again, end, None, 9);
            let off = up(&again, end, &nodes(&plain, end));
            assert!(off < most_off, "{garment:?} {a} {b}: {off}");
        }
    }
}

/// The slider stops where the room ends, with the finger beyond it.
#[test]
fn the_slider_stops_at_the_room() {
    let end = SHIRT.end;
    let mut engine = load(SHIRT, 44);
    let room = most(&mut engine, end).expect("a sleeve").expect("room");
    assert!((30.0..100.0).contains(&room), "{room}");
    for mm in [30.0, room, room + 5.0, 100.0, 35.0, 100.0] {
        set(&mut engine, end, Some(mm), 7);
        assert_eq!(height(&engine, end), Some(mm.min(room)));
        assert_eq!(most(&mut engine, end), Some(Some(room)));
    }
    let gesture = GestureId(7);
    engine.submit(Command::EndGesture { gesture });
    settle(&mut engine);
    assert_eq!(height(&engine, end), Some(room));
    // No end of a sleeve, no chip.
    engine.submit(Command::SelectCurve { id: CurveId(0) });
    settle(&mut engine);
    assert_eq!(engine.interaction().cuff, None);
}

/// Undo in the middle of a drag takes the whole drag back, and redo gives it back whole; and a file
/// saved then has the line where the cuff puts it.
#[test]
fn a_drag_left_half_way() {
    let end = LONG.end;
    let mut engine = load(LONG, 44);
    let drawn = nodes(&engine, end);
    tap(&mut engine, end, Some(60.0), 7);
    let before = engine.document().clone();
    set(&mut engine, end, Some(100.0), 8);
    let mut saved = reopened(&mut engine);
    assert_eq!(height(&saved, end), Some(100.0));
    tap(&mut saved, end, None, 9);
    assert!(up(&saved, end, &drawn) < 0.05);
    // The same drag goes on after it, in the same step.
    set(&mut engine, end, Some(80.0), 8);
    engine.submit(Command::Undo {});
    let gesture = GestureId(8);
    engine.submit(Command::EndGesture { gesture });
    settle(&mut engine);
    assert_eq!(engine.document(), &before);
    engine.submit(Command::Redo {});
    settle(&mut engine);
    assert_eq!(height(&engine, end), Some(80.0));
    assert!((up(&engine, end, &drawn) - 80.0).abs() < 0.5);
    tap(&mut engine, end, None, 10);
    assert_eq!(up(&engine, end, &drawn).to_bits(), 0.0_f64.to_bits());
}

/// The nodes of `end`, in its order without the last, `mm` up the arm.
fn raised(engine: &Engine, end: CurveId, mm: f64) -> Vec<Anchor> {
    let (scene, lines) = (engine.scene(), &engine.document().lines);
    let ids = lines.curve(end).expect("the end").nodes;
    let from: Vec<_> = (ids[1..].iter())
        .map(|&id| (id, lines.node(id).expect("a node")))
        .collect();
    let around = Around {
        body: &scene.body,
        lines,
        curves: &scene.curves,
        end: &[end],
        nodes: from.len(),
    };
    let mut to = Vec::new();
    assert!(ArmShift::default().shift(around, &from, mm, &mut to));
    to.into_iter().map(|(_, at)| at).collect()
}

/// Draws a line through `ring` that parts the sleeve in two, with the `seeds` of the two pieces under it.
fn around_the_forearm(engine: &mut Engine, ring: &[Anchor], seeds: [Anchor; 2]) {
    let mut draw = |edit| {
        let done = engine.apply_line_edit(edit, None, EditLabel::DrawLine);
        done.expect("a line edit");
    };
    let mut nodes: Vec<_> = (80..).take(ring.len()).map(NodeId).collect();
    for (&id, &at) in nodes.iter().zip(ring) {
        draw(Edit::AddNode { id, at });
    }
    nodes.push(nodes[0]);
    let (id, kind) = (CurveId(90), CurveKind::Spline);
    draw(Edit::AddCurve { id, kind, nodes });
    for (id, seed) in (80..).map(PieceId).zip(seeds) {
        let name = Box::default();
        draw(Edit::AddPiece { id, seed, name });
    }
    settle(engine);
}

/// A line around the forearm, 80 mm up, that parts the sleeve in two: the end stays 30 mm under it.
#[test]
fn a_line_in_the_way() {
    let end = LONG.end;
    let mut engine = load(LONG, 44);
    let up = [40.0, 80.0].map(|mm| raised(&engine, end, mm));
    around_the_forearm(&mut engine, &up[1], [up[0][1], up[0][5]]);
    assert_eq!(view(&engine).cuffable, vec![end]);
    let drawn = engine.document().clone();
    assert_eq!(most(&mut engine, end), Some(Some(45.0)));
    for mm in [40.0, 45.0, 50.0, 100.0] {
        tap(&mut engine, end, Some(mm), 8);
        assert_eq!(height(&engine, end), Some(mm.min(45.0)));
        assert_ne!(engine.document().lines, drawn.lines, "{mm}");
        tap(&mut engine, end, None, 9);
        assert_eq!(engine.document().lines, drawn.lines, "{mm}");
    }
}

/// With less than the lowest cuff between the end and the line above there is no room: the chip says
/// so, and the tap does nothing.
#[test]
fn no_room_at_all() {
    let end = LONG.end;
    let mut engine = load(LONG, 44);
    let up = [20.0, 50.0];
    let up = up.map(|mm| raised(&engine, end, mm));
    around_the_forearm(&mut engine, &up[1], [up[0][1], up[0][5]]);
    assert_eq!(view(&engine).cuffable, vec![end]);
    let drawn = engine.document().clone();
    assert_eq!(most(&mut engine, end), Some(None));
    for mm in [30.0, 60.0] {
        tap(&mut engine, end, Some(mm), 8);
        assert_eq!(engine.document(), &drawn);
    }
}

/// A piece tapped near the wrist, where the end passes, stays the piece it is, with its name.
#[test]
fn a_piece_is_not_lost() {
    let end = LONG.end;
    let mut engine = load(LONG, 44);
    let low = raised(&engine, end, 30.0)[1];
    let cut = engine.scene().pieces.last_cut().unwrap();
    let point = engine.scene().body.surface_point(low).unwrap();
    let region = cut.region_at(point).unwrap();
    let id = engine
        .scene()
        .pieces
        .region_owner(region)
        .expect("a sleeve");
    let mut draw = |edit| {
        let done = engine.apply_line_edit(edit, None, EditLabel::AddPiece);
        done.expect("a piece edit");
    };
    let name = Box::new("Manica".to_owned());
    draw(Edit::RemovePiece { id });
    draw(Edit::AddPiece {
        id,
        seed: low,
        name,
    });
    settle(&mut engine);
    let drawn = engine.document().clone();
    let ids: Vec<_> = view(&engine).pieces.iter().map(|p| p.id).collect();
    for mm in [35.0, 60.0, 100.0] {
        tap(&mut engine, end, Some(mm), 8);
        let now: Vec<_> = view(&engine).pieces.iter().map(|p| p.id).collect();
        assert_eq!(now, ids, "{mm}");
        let pieces = &engine.document().pieces;
        assert_eq!(pieces.get(id).map(|p| p.name), Some("Manica"));
    }
    for _ in 0..3 {
        engine.submit(Command::Undo {});
    }
    settle(&mut engine);
    assert_eq!(engine.document(), &drawn);
}

/// On the right arm as on the left one.
#[test]
fn the_right_arm() {
    let engine = load(LONG, 38);
    let scene = engine.scene();
    let body = &scene.body;
    let surface = body.surface();
    let map = scene.mirror.map().expect("a symmetric body");
    let lines = &engine.document().lines;
    let left: Vec<_> = lines.curve(LONG.end).unwrap().nodes[1..]
        .iter()
        .map(|&id| (id, lines.node(id).unwrap()))
        .collect();
    let mirrored = |at| {
        let point = map.point(body.surface_point(at).unwrap());
        anchor(point)
    };
    let right: Vec<_> = left.iter().map(|&(id, at)| (id, mirrored(at))).collect();
    let around = Around {
        body,
        lines,
        curves: &scene.curves,
        end: &[LONG.end],
        nodes: left.len(),
    };
    let place = |at| {
        let point = body.surface_point(at).unwrap();
        point.position(surface.topo, surface.pos)
    };
    let mut shift = ArmShift::default();
    let (mut a, mut b) = (Vec::new(), Vec::new());
    assert!(shift.shift(around, &left, 60.0, &mut a));
    assert!(shift.shift(around, &right, 60.0, &mut b));
    for (a, b) in a.iter().zip(&b) {
        let (a, b) = (place(a.1), place(b.1));
        assert!(a.distance(b * glam::Vec3A::new(-1.0, 1.0, 1.0)) < 0.1);
    }
}

/// The line dragged by hand back down to the wrist with its cuff on: without the cuff it stays there,
/// the hand is no place for it.
#[test]
fn a_line_at_the_wrist_does_not_go_on_the_hand() {
    let end = LONG.end;
    let mut engine = load(LONG, 44);
    let drawn = engine.document().lines.clone();
    tap(&mut engine, end, Some(60.0), 7);
    for &id in drawn.node_ids() {
        let at = drawn.node(id).unwrap();
        let edit = Edit::MoveNode { id, at };
        let done = engine.apply_line_edit(edit, Some(GestureId(8)), EditLabel::MoveNode);
        done.expect("a node");
    }
    settle(&mut engine);
    assert_eq!(engine.document().lines, drawn);
    tap(&mut engine, end, None, 9);
    assert_eq!(engine.document().lines, drawn);
    assert_eq!(view(&engine).cuffable, vec![end]);
}

/// Beyond the limits, on no line, while another gesture goes on: as any edit.
#[test]
fn what_is_refused() {
    let mut engine = load(LONG, 44);
    let doc = engine.document().clone();
    tap(&mut engine, LONG.end, Some(120.0), 7);
    tap(&mut engine, LONG.end, Some(f64::NAN), 7);
    tap(&mut engine, CurveId(500), Some(60.0), 7);
    tap(&mut engine, LONG.end, None, 7);
    assert_eq!(engine.document(), &doc);
    // Snapped to the step, line and cuff alike.
    tap(&mut engine, LONG.end, Some(61.0), 8);
    let snapped = engine.document().clone();
    tap(&mut engine, LONG.end, None, 9);
    tap(&mut engine, LONG.end, Some(60.0), 10);
    assert_eq!(engine.document(), &snapped);
}
