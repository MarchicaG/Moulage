//! The line tool (T24): bending a line, joining and attaching nodes, closing a curve,
//! deleting the selection, as sequences of `Pointer` commands against the engine with the
//! front camera of a new engine. Every operation: the expected document, one undo step, a
//! redo that gives the same document, and `History::verify`.
//!
//! The twin proptest of the random gestures adds the pieces mode, taps, sizes and stale
//! curves, and compares the scene with the one a new engine computes for the same document.

// Also a module of `make_golden`, which keeps it private.
#[allow(clippy::duplicate_mod)]
#[path = "common/lines.rs"]
mod lines;

// The garments of `garments_pdf.rs` (M3-T07) are starting points of the twin proptest.
#[allow(dead_code)]
#[path = "../examples/make_golden.rs"]
mod make_golden;

#[allow(dead_code)]
#[path = "common/garments.rs"]
mod garments;

// The golden halves traced for the mirror (M3-T16): pieces on the fold, sewn and open at the
// centre as the steps say.
#[allow(dead_code)]
#[path = "common/mirrored.rs"]
mod mirrored;

use glam::{Vec2, Vec3A};
use mou_core::{
    Anchor, Command, CurveId, CurveKind, Edit, EditLabel, Engine, Event, GestureId, HoverKind,
    LandmarkKey, Mode, NodeId, PieceId, PieceStatus, PointerDevice, PointerPhase, PointerRole,
    RefLineKey, RejectReason, SelectionView, SnapKey, ViewPreset,
};
use proptest::prelude::*;

// ---------------------------------------------------------------------------------------------
// Helpers

/// A new engine in the lines mode with the mirror off (lines on both halves, as in M2: a new
/// engine has it on since M3-T15), its first update taken.
fn lines_engine() -> Engine {
    let mut engine = Engine::new();
    engine.submit(Command::SetMode { mode: Mode::Lines });
    engine.submit(Command::Edit {
        edit: Edit::SetSymmetry { on: false },
        gesture: None,
    });
    engine.process();
    engine.write_update_json();
    engine
}

/// `p` on the canvas, CSS px.
fn px_of(engine: &Engine, p: Vec3A) -> Vec2 {
    let camera = engine.camera();
    let viewport = engine.viewport();
    let view_proj = camera.proj(viewport.aspect()) * camera.view();
    mou_math::project_to_px(view_proj, p.into(), viewport.size_css())
        .expect("in front of the camera")
        .0
}

fn position(engine: &Engine, at: Anchor) -> Vec3A {
    let body = &engine.scene().body;
    let surface = body.surface();
    body.surface_point(at)
        .expect("an anchor of the body")
        .position(surface.topo, surface.pos)
}

fn node_px(engine: &Engine, id: NodeId) -> Vec2 {
    let at = engine.document().lines.node(id).expect("the node exists");
    px_of(engine, position(engine, at))
}

fn landmark_px(engine: &Engine, key: LandmarkKey) -> Vec2 {
    px_of(engine, engine.scene().body.landmark(key))
}

/// Point `index` of the polyline of `curve`, on screen.
fn curve_point_px(engine: &Engine, curve: CurveId, index: usize) -> Vec2 {
    let points = engine
        .scene()
        .curves
        .get(curve)
        .expect("derived")
        .polyline()
        .points;
    px_of(engine, points[index])
}

/// The point of `curve` at `fraction` (0 to 1) of its polyline points, on screen.
fn curve_at_px(engine: &Engine, curve: CurveId, fraction: f32) -> Vec2 {
    let n = engine
        .scene()
        .curves
        .get(curve)
        .expect("derived")
        .polyline()
        .points
        .len();
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    let index = ((n - 1) as f32 * fraction.clamp(0.0, 1.0)).round() as usize;
    curve_point_px(engine, curve, index)
}

fn pointer_with(
    engine: &mut Engine,
    device: PointerDevice,
    phase: PointerPhase,
    at: Vec2,
    gesture: u32,
) {
    engine.submit(Command::Pointer {
        phase,
        x_px: at.x,
        y_px: at.y,
        role: PointerRole::Tool,
        device,
        gesture: GestureId(gesture),
    });
}

/// A whole drag from `from` to `to` with `device`, one move per frame.
fn drag_with(engine: &mut Engine, device: PointerDevice, from: Vec2, to: Vec2, gesture: u32) {
    pointer_with(engine, device, PointerPhase::Down, from, gesture);
    engine.process();
    for k in 1..=8_u8 {
        let at = from.lerp(to, f32::from(k) / 8.0);
        pointer_with(engine, device, PointerPhase::Move, at, gesture);
        engine.process();
    }
    pointer_with(engine, device, PointerPhase::Up, to, gesture);
    engine.process();
}

fn drag(engine: &mut Engine, from: Vec2, to: Vec2, gesture: u32) {
    drag_with(engine, PointerDevice::Pen, from, to, gesture);
}

fn tap(engine: &mut Engine, at: Vec2, gesture: u32) {
    pointer_with(engine, PointerDevice::Pen, PointerPhase::Down, at, gesture);
    pointer_with(engine, PointerDevice::Pen, PointerPhase::Up, at, gesture);
    engine.process();
}

/// A drag that moves the node or the line at `from`: a tap selects it first.
fn pull(engine: &mut Engine, from: Vec2, to: Vec2, gesture: u32) {
    tap(engine, from, gesture + 5_000);
    drag(engine, from, to, gesture);
}

fn hover(engine: &mut Engine, at: Vec2) {
    engine.submit(Command::Hover {
        x_px: at.x,
        y_px: at.y,
        device: PointerDevice::Mouse,
    });
    engine.process();
}

fn delete(engine: &mut Engine, gesture: u32) {
    engine.submit(Command::DeleteSelection {
        gesture: GestureId(gesture),
    });
    engine.process();
}

fn events(engine: &mut Engine) -> Vec<Event> {
    engine
        .write_update_json()
        .map(|json| serde_json::from_str::<mou_core::UiUpdate>(json).expect("valid update"))
        .map(|u| u.events)
        .unwrap_or_default()
}

fn rejected(events: &[Event], reason: RejectReason) -> bool {
    events
        .iter()
        .any(|e| matches!(e, Event::CommandRejected { reason: r, .. } if *r == reason))
}

fn nodes_of(engine: &Engine, curve: CurveId) -> Vec<NodeId> {
    engine
        .document()
        .lines
        .curve(curve)
        .expect("the curve")
        .nodes
        .to_vec()
}

/// The last operation was one undo step labelled `label`: undo gives `before`, redo gives
/// the document back exactly, and the history agrees with the document.
fn one_step(
    engine: &mut Engine,
    steps_before: usize,
    label: EditLabel,
    before: &mou_core::Document,
) {
    assert_eq!(engine.history().undo_steps(), steps_before + 1);
    assert_eq!(engine.history().undo_label(), Some(label));
    assert_eq!(engine.history().open_gesture(), None);
    engine
        .document()
        .lines
        .check_invariants()
        .expect("invariants");
    assert_no_orphans(engine);
    let after = engine.document().clone();
    engine.submit(Command::Undo {});
    engine.process();
    assert_eq!(
        engine.document(),
        before,
        "one undo reverts the whole gesture"
    );
    engine.submit(Command::Redo {});
    engine.process();
    assert_eq!(*engine.document(), after, "redo is identical, same ids");
    assert!(engine.history().verify(engine.document()));
}

fn assert_no_orphans(engine: &Engine) {
    let lines = &engine.document().lines;
    for &id in lines.node_ids() {
        assert!(lines.node_in_use(id), "node {id:?} is used by no curve");
    }
}

/// The anchor of the body under the CSS pixel `px`.
fn body_anchor(engine: &Engine, px: Vec2) -> Anchor {
    let hit = mou_core::hit_test(
        engine.scene(),
        &mou_core::Lines::default(),
        engine.camera(),
        px,
        engine.viewport().size_css(),
        PointerDevice::Pen,
    );
    match hit {
        mou_core::Hit::Body(point) => mou_core::scene::anchor(point),
        other => panic!("{px} is not on the body: {other:?}"),
    }
}

/// An open soft curve through four nodes on the right of the torso (the viewer's left),
/// away from the left princess line: from beside the bust point down to the waist.
fn four_node_curve(engine: &mut Engine) -> (CurveId, Vec<NodeId>) {
    let apex = landmark_px(engine, LandmarkKey::BustApexR);
    let waist = landmark_px(engine, LandmarkKey::WaistSideR);
    let anchors = [0.0_f32, 0.3, 0.6, 0.9].map(|t| {
        let px = apex.lerp(waist, t) + Vec2::new(-10.0 + 25.0 * t, -30.0 + 10.0 * t);
        body_anchor(engine, px)
    });
    lines::add_curve(engine, CurveKind::Spline, &anchors, false)
}

// ---------------------------------------------------------------------------------------------
// Bend

#[test]
fn bending_a_line_inserts_a_node_in_the_right_span() {
    let mut engine = lines_engine();
    let (curve, nodes) = lines::princess(&mut engine, true);
    engine.process();
    for (fraction, slot) in [(0.25_f32, 1_usize), (0.8, 3)] {
        let before = engine.document().clone();
        let steps = engine.history().undo_steps();
        let count = nodes_of(&engine, curve).len();
        let from = curve_at_px(&engine, curve, fraction);
        let to = from + Vec2::new(-25.0, 4.0);
        pull(
            &mut engine,
            from,
            to,
            10 + u32::try_from(slot).expect("small"),
        );

        let list = nodes_of(&engine, curve);
        assert_eq!(list.len(), count + 1, "{list:?}");
        let new = list[slot];
        assert!(!nodes.contains(&new), "a new node, in span {}", slot - 1);
        // The other nodes keep their order.
        let mut rest = list.clone();
        rest.remove(slot);
        assert_eq!(rest, nodes_of_doc(&before, curve));
        // The new node followed the pointer, within the snap radius.
        let followed = node_px(&engine, new).distance(to);
        assert!(
            followed < mou_core::tool::consts::PEN.snap_px + 0.5,
            "{followed}"
        );
        assert_eq!(
            engine.interaction().selection,
            Some(SelectionView::Curve {
                id: curve,
                kind: CurveKind::Spline
            }),
            "the bent line is selected"
        );
        one_step(&mut engine, steps, EditLabel::BendLine, &before);
    }
}

fn nodes_of_doc(doc: &mou_core::Document, curve: CurveId) -> Vec<NodeId> {
    doc.lines.curve(curve).expect("the curve").nodes.to_vec()
}

#[test]
fn bending_a_closed_curve_on_its_closing_span() {
    let mut engine = lines_engine();
    let (curve, nodes) = lines::girth(&mut engine, mou_core::RefLineKey::Waist, 4);
    engine.process();
    // The closing span runs from the last node back to the first: find a view where a point
    // of it is visible and away from the nodes.
    let derived = engine.scene().curves.get(curve).expect("derived");
    let path = derived.path();
    let from_index = *path.node_index.last().expect("nodes") as usize;
    let count = path.path.points.len();
    let mut found = None;
    'views: for view in [
        ViewPreset::Front,
        ViewPreset::Left,
        ViewPreset::Back,
        ViewPreset::Right,
    ] {
        engine.submit(Command::CameraView { view });
        engine.process();
        for k in 1..8 {
            let index = from_index + (count - from_index) * k / 8;
            let at = curve_point_px(&engine, curve, index.min(count - 1));
            hover(&mut engine, at);
            if engine.interaction().hover == HoverKind::Curve {
                found = Some(at);
                break 'views;
            }
        }
    }
    let from = found.expect("the closing span is visible from some side");
    engine.submit(Command::HoverEnd {});
    let before = engine.document().clone();
    let steps = engine.history().undo_steps();
    pull(&mut engine, from, from + Vec2::new(0.0, 20.0), 1);
    let list = nodes_of(&engine, curve);
    assert_eq!(list.len(), nodes.len() + 1);
    assert_eq!(list[..4], nodes[..4], "{list:?}");
    assert_eq!(list[5], nodes[0], "still closed");
    one_step(&mut engine, steps, EditLabel::BendLine, &before);
}

// ---------------------------------------------------------------------------------------------
// A drag moves only what a tap selected

/// What stays of the line `curve` as it was in `before`: every node where it was, in order.
fn stays(engine: &Engine, before: &mou_core::Document, curve: CurveId) {
    let nodes = nodes_of_doc(before, curve);
    let now = nodes_of(engine, curve);
    let kept: Vec<NodeId> = now.into_iter().filter(|n| nodes.contains(n)).collect();
    assert_eq!(kept, nodes);
    for &id in &nodes {
        let at = |doc: &mou_core::Document| doc.lines.node(id);
        assert_eq!(at(engine.document()), at(before), "{id:?} moved");
    }
}

/// From a node of a line, and from the line between two nodes, with every device: a drag draws
/// a new line attached there, and moves the old one only once a tap selected it.
#[test]
fn a_drag_from_a_line_draws_until_a_tap_selects_it() {
    for device in [
        PointerDevice::Mouse,
        PointerDevice::Pen,
        PointerDevice::Touch,
    ] {
        for from_node in [true, false] {
            let mut engine = lines_engine();
            let (curve, nodes) = lines::princess(&mut engine, true);
            engine.process();
            let what = format!("{device:?}, from a node: {from_node}");
            let from = if from_node {
                node_px(&engine, nodes[1])
            } else {
                curve_at_px(&engine, curve, 0.8)
            };
            let to = from + Vec2::new(-32.0, 24.0);
            let before = engine.document().clone();
            let steps = engine.history().undo_steps();
            // At the press the mark shows where the line starts.
            pointer_with(&mut engine, device, PointerPhase::Down, from, 1);
            engine.process();
            let snap = engine.interaction().snap;
            let on = [SnapKey::Node {}, SnapKey::Curve {}];
            assert!(snap.is_some_and(|s| on.contains(&s)), "{what}: {snap:?}");
            pointer_with(&mut engine, device, PointerPhase::Cancel, from, 1);
            engine.process();

            drag_with(&mut engine, device, from, to, 2);
            assert_eq!(events(&mut engine), [], "{what}");
            assert_eq!(engine.document().lines.curve_count(), 2, "{what}");
            stays(&engine, &before, curve);
            let new = last_curve(&engine);
            let start = nodes_of(&engine, new)[0];
            assert!(nodes_of(&engine, curve).contains(&start), "{what}");
            // A finger on the line is near enough to a node to start from it.
            if from_node || device != PointerDevice::Touch {
                assert_eq!(start == nodes[1], from_node, "{what}");
            }
            one_step(&mut engine, steps, EditLabel::DrawLine, &before);
            engine.submit(Command::Undo {});
            engine.process();

            pointer_with(&mut engine, device, PointerPhase::Down, from, 3);
            pointer_with(&mut engine, device, PointerPhase::Up, from, 3);
            engine.process();
            assert!(engine.interaction().selection.is_some(), "{what}");
            drag_with(&mut engine, device, from, to, 4);
            assert_eq!(engine.document().lines.curve_count(), 1, "{what}: moved");
            let label = if from_node {
                EditLabel::MoveNode
            } else {
                EditLabel::BendLine
            };
            one_step(&mut engine, steps, label, &before);
        }
    }
}

/// A line just drawn is highlighted, but nobody tapped it: a line started at its end does not
/// pull it. The same of a line just traced.
#[test]
fn a_line_just_drawn_or_traced_is_not_pulled_by_the_next() {
    let mut engine = lines_engine();
    let apex = landmark_px(&engine, LandmarkKey::BustApexR);
    let waist = landmark_px(&engine, LandmarkKey::WaistSideR);
    drag(&mut engine, apex, apex.lerp(waist, 0.6), 1);
    let first = last_curve(&engine);
    let end = nodes_of(&engine, first)[1];
    let before = engine.document().clone();
    let at = node_px(&engine, end);
    drag(&mut engine, at, at + Vec2::new(30.0, 25.0), 2);
    stays(&engine, &before, first);
    let second = last_curve(&engine);
    assert_ne!(second, first);
    assert_eq!(nodes_of(&engine, second)[0], end, "from the same node");

    let mut engine = lines_engine();
    trace(&mut engine, RefLineKey::Waist);
    settle(&mut engine);
    let traced = last_curve(&engine);
    let before = engine.document().clone();
    let front = landmark_px(&engine, LandmarkKey::WaistFront);
    drag(&mut engine, front, front + Vec2::new(8.0, 40.0), 3);
    stays(&engine, &before, traced);
    assert_ne!(last_curve(&engine), traced);
}

/// With its line tapped every node of it moves, one drag after the other, and the line stays
/// selected; a node of another line does not.
#[test]
fn a_tapped_line_gives_all_its_nodes() {
    let mut engine = lines_engine();
    let (curve, nodes) = lines::princess(&mut engine, true);
    let (other, other_nodes) = four_node_curve(&mut engine);
    engine.process();
    let on_line = curve_at_px(&engine, curve, 0.8);
    tap(&mut engine, on_line, 1);
    let selected = Some(SelectionView::Curve {
        id: curve,
        kind: CurveKind::Spline,
    });
    assert_eq!(engine.interaction().selection, selected);
    for (gesture, &node) in (2..).zip(&nodes[1..]) {
        let before = engine.document().lines.node(node);
        let at = node_px(&engine, node);
        drag(&mut engine, at, at + Vec2::new(-14.0, 12.0), gesture);
        assert_ne!(engine.document().lines.node(node), before, "{node:?}");
        assert_eq!(engine.document().lines.curve_count(), 2);
        assert_eq!(engine.interaction().selection, selected);
    }
    let before = engine.document().clone();
    let at = node_px(&engine, other_nodes[1]);
    drag(&mut engine, at, at + Vec2::new(40.0, 5.0), 20);
    stays(&engine, &before, other);
    assert_eq!(engine.document().lines.curve_count(), 3, "a new line");
}

// ---------------------------------------------------------------------------------------------
// Join and close

#[test]
fn a_node_released_on_another_joins_into_it() {
    let mut engine = lines_engine();
    let (left, left_nodes) = lines::princess(&mut engine, true);
    let (other, other_nodes) = four_node_curve(&mut engine);
    engine.process();
    let before = engine.document().clone();
    let steps = engine.history().undo_steps();
    // The waist end of the princess line onto the waist end of the other curve.
    let from = node_px(&engine, left_nodes[2]);
    let to = node_px(&engine, other_nodes[3]) + Vec2::new(2.0, -2.0);
    pull(&mut engine, from, to, 1);
    assert_eq!(events(&mut engine), []);
    assert_eq!(
        nodes_of(&engine, left),
        [left_nodes[0], left_nodes[1], other_nodes[3]]
    );
    assert_eq!(nodes_of(&engine, other), other_nodes);
    assert!(engine.document().lines.node(left_nodes[2]).is_none());
    assert_eq!(
        engine.interaction().selection,
        Some(SelectionView::Node { id: other_nodes[3] }),
        "the node it joined into is selected"
    );
    one_step(&mut engine, steps, EditLabel::MoveNode, &before);
}

#[test]
fn the_last_node_released_on_the_first_closes_the_curve() {
    let mut engine = lines_engine();
    let (curve, nodes) = four_node_curve(&mut engine);
    engine.process();
    let before = engine.document().clone();
    let steps = engine.history().undo_steps();
    let from = node_px(&engine, nodes[3]);
    let to = node_px(&engine, nodes[0]);
    pull(&mut engine, from, to, 1);
    assert_eq!(events(&mut engine), []);
    let list = nodes_of(&engine, curve);
    assert_eq!(list, [nodes[0], nodes[1], nodes[2], nodes[0]]);
    let derived = engine.scene().curves.get(curve).expect("derived");
    assert!(derived.path().path.closed);
    assert!(derived.error().is_none());
    one_step(&mut engine, steps, EditLabel::MoveNode, &before);
}

#[test]
fn a_join_that_breaks_a_curve_is_refused_and_reverted() {
    let mut engine = lines_engine();
    let (_, nodes) = lines::princess(&mut engine, true);
    engine.process();
    events(&mut engine);
    let before = engine.document().clone();
    let steps = engine.history().undo_steps();
    // Neighbours: the bust point onto the shoulder end.
    let (a, b) = (node_px(&engine, nodes[1]), node_px(&engine, nodes[0]));
    pull(&mut engine, a, b, 1);
    assert!(rejected(&events(&mut engine), RejectReason::InvalidCurve));
    assert_eq!(*engine.document(), before, "the whole gesture is reverted");
    assert_eq!(engine.history().undo_steps(), steps);
    // Closing a curve of three nodes would leave a loop of two.
    let (a, b) = (node_px(&engine, nodes[2]), node_px(&engine, nodes[0]));
    pull(&mut engine, a, b, 2);
    assert!(rejected(&events(&mut engine), RejectReason::InvalidCurve));
    assert_eq!(*engine.document(), before);
    assert!(engine.history().verify(engine.document()));
}

/// Review M1-1, M1: C0 = [0, 1]; a line drawn from the free body onto node 1 gives
/// C1 = [2, 1]; node 2 dragged onto node 0 would make C1 = [0, 1], a second line over C0.
#[test]
fn a_join_that_doubles_a_line_is_refused_and_reverted() {
    let mut engine = lines_engine();
    let apex = landmark_px(&engine, LandmarkKey::BustApexR);
    let waist = landmark_px(&engine, LandmarkKey::WaistSideR);
    let ends = [apex, waist].map(|px| body_anchor(&engine, px));
    let (c0, n) = lines::add_curve(&mut engine, CurveKind::Spline, &ends, false);
    engine.process();
    events(&mut engine);
    let to = node_px(&engine, n[1]);
    let from = apex.lerp(waist, 0.5) + Vec2::new(-70.0, 0.0);
    drag(&mut engine, from, to + Vec2::new(1.0, 1.0), 1);
    assert_eq!(events(&mut engine), []);
    let c1 = *engine
        .document()
        .lines
        .curve_ids()
        .iter()
        .find(|&&c| c != c0)
        .expect("the new line");
    let drawn = nodes_of(&engine, c1);
    assert_eq!(drawn[1], n[1], "the line ends on node 1");
    let before = engine.document().clone();
    let steps = engine.history().undo_steps();
    // Node 2 onto node 0.
    let (a, b) = (node_px(&engine, drawn[0]), node_px(&engine, n[0]));
    pull(&mut engine, a, b, 2);
    assert!(rejected(&events(&mut engine), RejectReason::InvalidCurve));
    assert_eq!(*engine.document(), before, "the whole gesture is reverted");
    assert_eq!(engine.history().undo_steps(), steps);
    assert_eq!(shared_segment(&engine.document().lines), None);
    assert!(engine.history().verify(engine.document()));
}

#[test]
fn a_line_drawn_onto_a_node_ends_on_it() {
    let mut engine = lines_engine();
    let (curve, nodes) = lines::princess(&mut engine, true);
    engine.process();
    let before = engine.document().clone();
    let steps = engine.history().undo_steps();
    let target = node_px(&engine, nodes[1]);
    let from = target + Vec2::new(-60.0, 30.0);
    drag(&mut engine, from, target + Vec2::new(1.0, 1.0), 1);
    let lines = &engine.document().lines;
    assert_eq!(lines.curve_count(), 2);
    assert_eq!(lines.node_count(), 4, "the end joined into the bust point");
    let new = lines
        .curves()
        .find(|c| c.id != curve)
        .expect("the new line");
    assert_eq!(new.nodes[1], nodes[1]);
    assert_eq!(nodes_of(&engine, curve), nodes);
    one_step(&mut engine, steps, EditLabel::DrawLine, &before);
}

// ---------------------------------------------------------------------------------------------
// Attach

#[test]
fn a_line_drawn_onto_a_curve_is_attached_to_it() {
    let mut engine = lines_engine();
    let (curve, nodes) = lines::princess(&mut engine, true);
    engine.process();
    let before = engine.document().clone();
    let steps = engine.history().undo_steps();
    // Onto the princess line between the bust point and the waist, from the side. (On the
    // tailoring form the line bridges the fold under the bust and has fewer points there: at
    // three quarters of them it is 9 px from the bust point, 13 on the skin, and the bust
    // point takes the snap.)
    let target = curve_at_px(&engine, curve, 0.8);
    let from = target + Vec2::new(70.0, 10.0);
    drag(&mut engine, from, target + Vec2::new(3.0, 0.0), 1);
    let lines = &engine.document().lines;
    let new = lines
        .curves()
        .find(|c| c.id != curve)
        .expect("the new line");
    let end = new.nodes[1];
    assert_eq!(
        nodes_of(&engine, curve),
        [nodes[0], nodes[1], end, nodes[2]],
        "inserted between the bust point and the waist"
    );
    // On the princess line as it was drawn: the point it snapped to.
    let p = position(&engine, lines.node(end).expect("the end"));
    let near = engine
        .scene()
        .curves
        .get(curve)
        .expect("derived")
        .polyline()
        .points
        .iter()
        .map(|q| q.distance(p))
        .fold(f32::INFINITY, f32::min);
    assert!(near < 0.01, "{near} mm off the line");
    one_step(&mut engine, steps, EditLabel::DrawLine, &before);
}

#[test]
fn a_moved_node_released_on_a_curve_is_attached_to_it() {
    let mut engine = lines_engine();
    let (princess, p_nodes) = lines::princess(&mut engine, true);
    let (other, o_nodes) = four_node_curve(&mut engine);
    engine.process();
    let before = engine.document().clone();
    let steps = engine.history().undo_steps();
    // The underarm node of the other curve onto the princess line above the bust point.
    let target = curve_at_px(&engine, princess, 0.3);
    let from = node_px(&engine, o_nodes[2]);
    pull(&mut engine, from, target, 1);
    assert_eq!(events(&mut engine), []);
    assert_eq!(
        nodes_of(&engine, princess),
        [p_nodes[0], o_nodes[2], p_nodes[1], p_nodes[2]]
    );
    assert_eq!(nodes_of(&engine, other), o_nodes);
    one_step(&mut engine, steps, EditLabel::MoveNode, &before);
}

#[test]
fn a_line_started_by_a_curve_is_attached_at_its_start() {
    let mut engine = lines_engine();
    let (curve, nodes) = lines::princess(&mut engine, true);
    engine.process();
    // Just outside the hit radius of the line, within its snap radius (mouse: 6 and 8 px),
    // away from the reference lines it crosses.
    let mut candidates = Vec::new();
    for fraction in [0.6_f32, 0.65, 0.85, 0.55, 0.9] {
        let on = curve_at_px(&engine, curve, fraction);
        for k in 0_u8..12 {
            let dx = 6.2 + 0.15 * f32::from(k);
            candidates.push((on + Vec2::new(dx, 0.0), 1.0));
            candidates.push((on - Vec2::new(dx, 0.0), -1.0));
        }
    }
    let (start, side) = candidates
        .into_iter()
        .find(|&(at, _)| {
            hover(&mut engine, at);
            engine.interaction().hover == HoverKind::Body
                && engine.interaction().snap == Some(SnapKey::Curve {})
        })
        .expect("a point that snaps onto the line without hitting it");
    engine.submit(Command::HoverEnd {});
    let before = engine.document().clone();
    let steps = engine.history().undo_steps();
    drag_with(
        &mut engine,
        PointerDevice::Mouse,
        start,
        // Away from the line, on its side.
        start + Vec2::new(25.0 * side, 40.0),
        1,
    );
    let lines = &engine.document().lines;
    let new = lines
        .curves()
        .find(|c| c.id != curve)
        .expect("the new line");
    let first = new.nodes[0];
    assert_eq!(
        nodes_of(&engine, curve),
        [nodes[0], nodes[1], first, nodes[2]]
    );
    one_step(&mut engine, steps, EditLabel::DrawLine, &before);
}

// ---------------------------------------------------------------------------------------------
// Delete

#[test]
fn deleting_the_selected_line_removes_its_lone_nodes() {
    let mut engine = lines_engine();
    let (princess, p_nodes) = lines::princess(&mut engine, true);
    let (other, o_nodes) = four_node_curve(&mut engine);
    engine.process();
    // Share a node: the other curve's underarm node attached to the princess line.
    let (a, b) = (
        node_px(&engine, o_nodes[2]),
        curve_at_px(&engine, princess, 0.3),
    );
    drag(&mut engine, a, b, 1);
    let at = curve_at_px(&engine, princess, 0.85);
    tap(&mut engine, at, 2);
    assert_eq!(
        engine.interaction().selection,
        Some(SelectionView::Curve {
            id: princess,
            kind: CurveKind::Spline
        })
    );
    let before = engine.document().clone();
    let steps = engine.history().undo_steps();
    delete(&mut engine, 3);
    let lines = &engine.document().lines;
    assert!(lines.curve(princess).is_none());
    for id in &p_nodes {
        assert!(
            lines.node(*id).is_none(),
            "{id:?} was used by the princess only"
        );
    }
    assert_eq!(nodes_of(&engine, other), o_nodes, "the shared node stays");
    assert_eq!(engine.interaction().selection, None);
    one_step(&mut engine, steps, EditLabel::DeleteLine, &before);
}

#[test]
fn deleting_the_selected_node_takes_it_out_of_its_curves() {
    let mut engine = lines_engine();
    let (curve, nodes) = lines::princess(&mut engine, true);
    engine.process();
    let at = node_px(&engine, nodes[1]);
    tap(&mut engine, at, 1);
    assert_eq!(
        engine.interaction().selection,
        Some(SelectionView::Node { id: nodes[1] })
    );
    let before = engine.document().clone();
    let steps = engine.history().undo_steps();
    delete(&mut engine, 2);
    assert_eq!(nodes_of(&engine, curve), [nodes[0], nodes[2]]);
    assert!(engine.document().lines.node(nodes[1]).is_none());
    one_step(&mut engine, steps, EditLabel::DeleteNode, &before);

    // A line of two nodes goes with the node, and so does its other node.
    let at = node_px(&engine, nodes[2]);
    tap(&mut engine, at, 3);
    let before = engine.document().clone();
    let steps = engine.history().undo_steps();
    delete(&mut engine, 4);
    assert!(engine.document().lines.is_empty());
    one_step(&mut engine, steps, EditLabel::DeleteNode, &before);
}

#[test]
fn delete_without_a_selection_or_during_a_drag_does_nothing() {
    let mut engine = lines_engine();
    let (curve, nodes) = lines::princess(&mut engine, true);
    engine.process();
    let doc = engine.document().clone();
    let steps = engine.history().undo_steps();
    delete(&mut engine, 1);
    assert_eq!(*engine.document(), doc);
    // Selected, then a drag of a node is going on.
    let at = curve_at_px(&engine, curve, 0.8);
    tap(&mut engine, at, 2);
    let at = node_px(&engine, nodes[0]);
    pointer_with(&mut engine, PointerDevice::Pen, PointerPhase::Down, at, 3);
    engine.process();
    delete(&mut engine, 4);
    assert!(engine.document().lines.curve(curve).is_some());
    pointer_with(&mut engine, PointerDevice::Pen, PointerPhase::Up, at, 3);
    engine.process();
    assert_eq!(*engine.document(), doc);
    assert_eq!(engine.history().undo_steps(), steps);
}

// ---------------------------------------------------------------------------------------------
// Kind

#[test]
fn the_kind_of_a_curve_is_one_step() {
    let mut engine = lines_engine();
    let (curve, _) = lines::princess(&mut engine, true);
    engine.process();
    let before = engine.document().clone();
    let steps = engine.history().undo_steps();
    engine.submit(Command::Edit {
        edit: Edit::SetCurveKind {
            id: curve,
            kind: CurveKind::Geodesic,
        },
        gesture: Some(GestureId(1)),
    });
    engine.process();
    assert_eq!(
        engine.document().lines.curve(curve).expect("curve").kind,
        CurveKind::Geodesic
    );
    let derived = engine.scene().curves.get(curve).expect("derived");
    assert_eq!(derived.kind(), CurveKind::Geodesic, "re-evaluated");
    one_step(&mut engine, steps, EditLabel::SetLineKind, &before);
}

// ---------------------------------------------------------------------------------------------
// Trace a reference (M3-T33)

/// The references "Ricalca" is for (M3 2.5): the armhole, the waist, the hips, the bust.
const TRACED: [RefLineKey; 4] = [
    RefLineKey::ArmholeL,
    RefLineKey::Waist,
    RefLineKey::Hips,
    RefLineKey::Bust,
];

/// Most a traced line strays from its reference, both ways, mm, at sizes 38, 44 and 54 and
/// after a change between them: the smooth line through nodes 60 mm apart on the reference
/// rounds the corners of its polyline, which crosses the faces of the body in straight
/// chords (up to 20 mm long at the underarm). Measured (M3-T33): armhole 3.8 (traced at 38,
/// worn at 54), waist 1.4, hips 4.4, bust 5.7 (traced at 38, worn at 54; 2.6 traced at the
/// size).
fn deviation_limit_mm(key: RefLineKey) -> f64 {
    match key {
        RefLineKey::Waist => 2.0,
        RefLineKey::ArmholeL | RefLineKey::Hips => 5.0,
        _ => 6.0,
    }
}

/// `traceReference` of `line`, processed; the events it gave.
fn trace(engine: &mut Engine, line: RefLineKey) -> Vec<Event> {
    events(engine);
    engine.submit(Command::TraceReference { line });
    engine.process();
    events(engine)
}

fn apply_size(engine: &mut Engine, size: u32, gesture: u32) {
    engine.submit(Command::ApplySize {
        size,
        gesture: GestureId(gesture),
    });
    settle(engine);
}

/// Distance from `p` to the polyline `points` (closed: the last point joins the first), mm.
fn polyline_distance(p: Vec3A, points: &[Vec3A], closed: bool) -> f64 {
    let count = points.len();
    let segments = if closed {
        count
    } else {
        count.saturating_sub(1)
    };
    let mut best = f32::INFINITY;
    for i in 0..segments {
        let (from, to) = (points[i], points[(i + 1) % count]);
        let along = to - from;
        let len2 = along.length_squared();
        let t = if len2 > 0.0 {
            ((p - from).dot(along) / len2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        best = best.min((from + along * t).distance(p));
    }
    f64::from(best)
}

/// How far the line `curve` strays from the reference `key`, both ways, mm: the farthest
/// point of the line from the reference, and the farthest point of the reference (on the
/// left half only, `x >= 0`, with `left`) from the line.
fn deviation(engine: &Engine, curve: CurveId, key: RefLineKey, left: bool) -> f64 {
    let scene = engine.scene();
    let reference = scene.body.ref_line(key);
    let line = scene.curves.get(curve).expect("derived").polyline();
    let out = line
        .points
        .iter()
        .map(|&p| polyline_distance(p, reference.points, reference.closed))
        .fold(0.0, f64::max);
    let back = reference
        .points
        .iter()
        .filter(|p| !left || p.x >= 0.0)
        .map(|&p| polyline_distance(p, line.points, line.closed))
        .fold(0.0, f64::max);
    out.max(back)
}

/// The line `curve` is evaluated without error and is simple for the cut.
fn check_traced(engine: &Engine, curve: CurveId, what: &str) {
    let scene = engine.scene();
    let derived = scene.curves.get(curve).expect("derived");
    assert_eq!(derived.error(), None, "{what}");
    assert!(!derived.stale(), "{what}");
    let mut ws = mou_mesh::cut::CutWorkspace::new();
    derived
        .path()
        .path
        .check_simple(scene.body.topology(), &mut ws)
        .unwrap_or_else(|d| panic!("{what}: {d:?}"));
}

/// The newest line of the document.
fn last_curve(engine: &Engine) -> CurveId {
    *engine
        .document()
        .lines
        .curve_ids()
        .iter()
        .max()
        .expect("a line")
}

/// The four references traced at sizes 38, 44 and 54 with the mirror off: each a smooth
/// line, closed for the rings, nodes about 60 mm apart, one undo step, selected, valid for
/// the cut and within [`deviation_limit_mm`] of its reference; after a change of size the
/// lines are still on the references within the same distance.
#[test]
fn a_traced_reference_is_a_smooth_line_on_it_at_every_size() {
    for (k, (size, then)) in [(38, 54), (44, 38), (54, 44)].into_iter().enumerate() {
        let mut engine = lines_engine();
        let g = 100 * u32::try_from(k).expect("three");
        apply_size(&mut engine, size, g + 1);
        let mut traced = Vec::new();
        for key in TRACED {
            let before = engine.document().clone();
            let steps = engine.history().undo_steps();
            let got = trace(&mut engine, key);
            assert!(got.is_empty(), "{key:?} at {size}: {got:?}");
            let curve = last_curve(&engine);
            assert_eq!(
                engine.interaction().selection,
                Some(SelectionView::Curve {
                    id: curve,
                    kind: CurveKind::Spline
                })
            );
            let c = engine.document().lines.curve(curve).expect("the line");
            assert_eq!(c.kind, CurveKind::Spline);
            assert!(c.is_closed(), "{key:?} is a ring");
            let reference = engine.scene().body.ref_line(key);
            let length: f64 = reference
                .points
                .windows(2)
                .map(|w| f64::from(w[0].distance(w[1])))
                .sum::<f64>()
                + f64::from(reference.points[0].distance(*reference.points.last().unwrap()));
            #[allow(clippy::cast_precision_loss)]
            let step = length / c.distinct_nodes() as f64;
            // About 60 mm apart, or the fewest nodes of a ring on a short one.
            let fewest = c.distinct_nodes() == 10 && step < 60.0;
            assert!(
                fewest || (55.0..=65.0).contains(&step),
                "{key:?}: {step} mm apart"
            );
            one_step(&mut engine, steps, EditLabel::DrawLine, &before);
            settle(&mut engine);
            let what = format!("{key:?} at {size}");
            check_traced(&engine, curve, &what);
            let off = deviation(&engine, curve, key, false);
            eprintln!("{what}: {off:.2} mm off, nodes {step:.1} mm apart");
            assert!(off <= deviation_limit_mm(key), "{what}: {off} mm");
            traced.push((key, curve));
        }
        apply_size(&mut engine, then, g + 2);
        for (key, curve) in traced {
            let what = format!("{key:?} traced at {size}, now {then}");
            check_traced(&engine, curve, &what);
            let off = deviation(&engine, curve, key, false);
            eprintln!("{what}: {off:.2} mm off");
            assert!(off <= deviation_limit_mm(key), "{what}: {off} mm");
        }
    }
}

/// With the mirror on only the left half is traced: the waist, the hips and the bust from
/// the middle line to the middle line, their ends on it to the bit; the armhole of the right
/// half traces the one of the left, a ring. Nothing on the right half, and the centre front
/// (the middle line itself) is refused.
#[test]
fn with_the_mirror_on_the_left_half_is_traced() {
    let mut engine = Engine::new();
    engine.submit(Command::SetMode { mode: Mode::Lines });
    engine.process();
    assert!(engine.mirror_on());
    for (k, size) in [38, 44, 54].into_iter().enumerate() {
        apply_size(&mut engine, size, 10 * u32::try_from(k + 1).expect("three"));
        for asked in [
            RefLineKey::ArmholeR,
            RefLineKey::Waist,
            RefLineKey::Hips,
            RefLineKey::Bust,
        ] {
            let key = if asked == RefLineKey::ArmholeR {
                RefLineKey::ArmholeL
            } else {
                asked
            };
            let before = engine.document().clone();
            let steps = engine.history().undo_steps();
            let got = trace(&mut engine, asked);
            assert!(got.is_empty(), "{asked:?} at {size}: {got:?}");
            let curve = last_curve(&engine);
            one_step(&mut engine, steps, EditLabel::DrawLine, &before);
            settle(&mut engine);
            let what = format!("{asked:?} at {size}, mirror on");
            check_traced(&engine, curve, &what);
            let off = deviation(&engine, curve, key, true);
            eprintln!("{what}: {off:.2} mm off");
            assert!(off <= deviation_limit_mm(key), "{what}: {off} mm");

            let scene = engine.scene();
            let topo = scene.body.topology();
            let mirror = &scene.mirror;
            let c = engine.document().lines.curve(curve).expect("the line");
            assert_eq!(c.is_closed(), key == RefLineKey::ArmholeL, "{what}");
            let side = |id: NodeId| {
                let at = engine.document().lines.node(id).expect("a node");
                mirror.side_of(topo, scene.body.surface_point(at).expect("on the body"))
            };
            for (i, &id) in c.nodes.iter().enumerate() {
                let end = !c.is_closed() && (i == 0 || i + 1 == c.nodes.len());
                let expected = if end {
                    None
                } else {
                    Some(mou_mesh::body::Side::Left)
                };
                assert_eq!(side(id), expected, "{what}: node {i}");
            }
            let path = &scene.curves.get(curve).expect("derived").path().path;
            assert!(
                path.points
                    .iter()
                    .all(|p| mirror.path_side(topo, p) != Some(mou_mesh::body::Side::Right)),
                "{what}: on the right"
            );
            // Next size: a new start.
            engine.submit(Command::Undo {});
            engine.process();
        }
    }
    let steps = engine.history().undo_steps();
    let before = engine.document().clone();
    for line in [RefLineKey::CenterFront, RefLineKey::CenterBack] {
        let got = trace(&mut engine, line);
        assert!(
            rejected(&got, RejectReason::OverlapsLine),
            "{line:?}: {got:?}"
        );
    }
    assert_eq!(*engine.document(), before);
    assert_eq!(engine.history().undo_steps(), steps);
}

/// A reference already traced is refused, with nothing changed; a line that only crosses it
/// (the side, traced first) does not stop it.
#[test]
fn a_trace_over_a_line_is_refused() {
    let mut engine = lines_engine();
    assert_eq!(trace(&mut engine, RefLineKey::SideL), []);
    assert_eq!(
        trace(&mut engine, RefLineKey::Waist),
        [],
        "crosses the side"
    );
    settle(&mut engine);
    let before = engine.document().clone();
    let steps = engine.history().undo_steps();
    for line in [RefLineKey::Waist, RefLineKey::SideL] {
        let got = trace(&mut engine, line);
        assert!(
            rejected(&got, RejectReason::OverlapsLine),
            "{line:?}: {got:?}"
        );
        assert_eq!(*engine.document(), before);
        assert_eq!(engine.history().undo_steps(), steps);
    }
    // A hand-drawn waist along the reference is a line along it too.
    let mut engine = lines_engine();
    let anchors: Vec<Anchor> = (0..8)
        .map(|k| lines::line_at(&engine, RefLineKey::Hips, f64::from(k) / 8.0))
        .collect();
    lines::add_curve(&mut engine, CurveKind::Spline, &anchors, true);
    settle(&mut engine);
    let got = trace(&mut engine, RefLineKey::Hips);
    assert!(rejected(&got, RejectReason::OverlapsLine), "{got:?}");
}

/// The point of the reference `key` nearest to `target` among those the camera sees.
fn reference_px(engine: &Engine, key: RefLineKey, target: Vec3A) -> Vec2 {
    let points = engine.scene().body.ref_line(key).points;
    let p = points
        .iter()
        .copied()
        .min_by(|a, b| a.distance(target).total_cmp(&b.distance(target)))
        .expect("points");
    px_of(engine, p)
}

/// `referenceUnderPointer` names the reference under a hovering pointer in the lines mode,
/// as the chip "Ricalca" needs; nothing on the free body, beside the table or in the body
/// mode; with the mirror on the right armhole is the left one, and the middle line nothing.
#[test]
fn the_reference_under_the_pointer_is_the_one_to_trace() {
    let mut engine = lines_engine();
    let body = &engine.scene().body;
    let front = body.landmark(LandmarkKey::WaistFront);
    let side = body.landmark(LandmarkKey::WaistSideL);
    let on_waist = reference_px(&engine, RefLineKey::Waist, front.lerp(side, 0.3));
    hover(&mut engine, on_waist);
    assert_eq!(
        engine.interaction().reference_under_pointer,
        Some(RefLineKey::Waist)
    );
    // Its chip: then the trace, after which the pointer is over a line.
    engine.submit(Command::TraceReference {
        line: RefLineKey::Waist,
    });
    engine.process();
    assert_eq!(engine.interaction().reference_under_pointer, None);
    settle(&mut engine);
    hover(&mut engine, on_waist);
    assert!(matches!(
        engine.interaction().hover,
        HoverKind::Curve | HoverKind::Node
    ));
    assert_eq!(engine.interaction().reference_under_pointer, None);
    // On a landmark the point snaps to it, and the chip offers the reference it lies on
    // (review M3-d-1, m4).
    let apex = landmark_px(&engine, LandmarkKey::BustApexL);
    hover(&mut engine, apex);
    assert_eq!(
        engine.interaction().snap,
        Some(SnapKey::Landmark {
            key: LandmarkKey::BustApexL
        })
    );
    assert_eq!(
        engine.interaction().reference_under_pointer,
        Some(RefLineKey::Bust)
    );
    engine.submit(Command::Undo {});
    engine.process();
    hover(&mut engine, on_waist);
    assert_eq!(
        engine.interaction().reference_under_pointer,
        Some(RefLineKey::Waist)
    );
    // A gesture starting there: no chip.
    pointer_with(
        &mut engine,
        PointerDevice::Pen,
        PointerPhase::Down,
        on_waist,
        7,
    );
    engine.process();
    assert_eq!(engine.interaction().reference_under_pointer, None);
    pointer_with(
        &mut engine,
        PointerDevice::Pen,
        PointerPhase::Up,
        on_waist,
        7,
    );
    engine.process();
    for mode in [Mode::Body, Mode::Pattern] {
        engine.submit(Command::SetMode { mode });
        hover(&mut engine, on_waist);
        assert_eq!(
            engine.interaction().reference_under_pointer,
            None,
            "{mode:?}"
        );
    }

    // The mirror on: the right armhole (the left of the screen) is the left one.
    let mut engine = Engine::new();
    engine.submit(Command::SetMode { mode: Mode::Lines });
    engine.process();
    let eye = Vec3A::from(engine.camera().eye());
    let on_armhole = reference_px(&engine, RefLineKey::ArmholeR, eye);
    hover(&mut engine, on_armhole);
    assert_eq!(
        engine.interaction().reference_under_pointer,
        Some(RefLineKey::ArmholeL)
    );
    let centre = engine.scene().body.landmark(LandmarkKey::WaistFront);
    let neck = engine.scene().body.landmark(LandmarkKey::NeckFront);
    let on_centre = px_of(&engine, centre.lerp(neck, 0.5));
    hover(&mut engine, on_centre);
    assert_eq!(
        engine.interaction().snap,
        Some(SnapKey::RefLine {
            key: RefLineKey::CenterFront
        })
    );
    // Never the middle line; the bust that crosses it there is offered (review M3-d-1, m4).
    assert_eq!(
        engine.interaction().reference_under_pointer,
        Some(RefLineKey::Bust)
    );
}

/// The body small on a phone, as wide as half the screen: farther than it is framed (D198).
fn far_on_a_phone(engine: &mut Engine) {
    engine.set_viewport(390.0, 844.0, 3.0);
    engine.submit(Command::CameraZoom {
        factor: 0.55,
        x_px: 195.0,
        y_px: 422.0,
    });
    engine.process();
}

/// "Ricalca" with a finger on a phone, the body small (review M3-d-1, m4): on a canvas of
/// 390 × 844 CSS px the waist is 47 px from side to side, and nearly all of its front half
/// is within the radius of the centre (with the mirror on) or of a landmark. A finger on the waist near the centre front, or near the side
/// of the waist, snaps to the centre or to the landmark as before, and the chip offers the
/// waist at the press, until the finger moves.
#[test]
fn a_finger_on_the_waist_of_a_phone_is_offered_the_waist() {
    for mirror in [true, false] {
        let mut engine = Engine::new();
        far_on_a_phone(&mut engine);
        engine.submit(Command::SetMode { mode: Mode::Lines });
        engine.submit(Command::Edit {
            edit: Edit::SetSymmetry { on: mirror },
            gesture: None,
        });
        engine.process();
        let body = &engine.scene().body;
        let front = body.landmark(LandmarkKey::WaistFront);
        let side = body.landmark(LandmarkKey::WaistSideL);
        let torso =
            px_of(&engine, side).distance(px_of(&engine, body.landmark(LandmarkKey::WaistSideR)));
        assert!((40.0..80.0).contains(&torso), "a small body: {torso} px");
        let near_centre = reference_px(&engine, RefLineKey::Waist, front.lerp(side, 0.15));
        let near_side = reference_px(&engine, RefLineKey::Waist, front.lerp(side, 0.85));
        // Beyond the radius of the landmark at the front, within that of the centre.
        let mid = reference_px(&engine, RefLineKey::Waist, front.lerp(side, 0.3));
        for (gesture, at) in [near_centre, mid, near_side].into_iter().enumerate() {
            let gesture = 40 + u32::try_from(gesture).expect("small");
            let what = format!("mirror {mirror}, {at}");
            pointer_with(
                &mut engine,
                PointerDevice::Touch,
                PointerPhase::Down,
                at,
                gesture,
            );
            engine.process();
            let interaction = engine.interaction();
            // Not the waist: the centre or a landmark on the waist takes the snap there; the
            // middle, without the mirror, is on the waist itself.
            let expected = match gesture {
                40 => Some(SnapKey::Landmark {
                    key: LandmarkKey::WaistFront,
                }),
                41 if mirror => Some(SnapKey::RefLine {
                    key: RefLineKey::CenterFront,
                }),
                41 => Some(SnapKey::RefLine {
                    key: RefLineKey::Waist,
                }),
                _ => Some(SnapKey::Landmark {
                    key: LandmarkKey::WaistSideL,
                }),
            };
            assert_eq!(interaction.snap, expected, "{what}: the snap as before");
            assert_eq!(
                interaction.reference_under_pointer,
                Some(RefLineKey::Waist),
                "{what}: snap {:?}",
                interaction.snap
            );
            // The finger moves: a line is drawn, no chip.
            pointer_with(
                &mut engine,
                PointerDevice::Touch,
                PointerPhase::Move,
                at + Vec2::new(0.0, 40.0),
                gesture,
            );
            engine.process();
            assert_eq!(engine.interaction().reference_under_pointer, None, "{what}");
            engine.submit(Command::CancelGesture {
                gesture: GestureId(gesture),
            });
            engine.process();
        }
    }
}

/// The body small on a phone, the mirror off, in `Mode::Lines`.
fn phone() -> Engine {
    let mut engine = lines_engine();
    far_on_a_phone(&mut engine);
    engine
}

/// What a press of `device` at `at` takes and the reference it offers; the gesture is cancelled.
fn pressed(
    engine: &mut Engine,
    device: PointerDevice,
    at: Vec2,
) -> (HoverKind, Option<RefLineKey>) {
    pointer_with(engine, device, PointerPhase::Down, at, 90);
    engine.process();
    let now = engine.interaction();
    let taken = (now.hover, now.reference_under_pointer);
    engine.submit(Command::CancelGesture {
        gesture: GestureId(90),
    });
    engine.process();
    taken
}

/// Found on a phone: the waist and the hips are some 40 px apart, so the radius of a finger
/// around the nodes of a line on both covered all of the line between them.
#[test]
fn a_finger_takes_the_line_between_two_nodes_and_the_nodes_at_them() {
    let mut engine = phone();
    let (waist, hips) = (RefLineKey::Waist, RefLineKey::Hips);
    let ends = [waist, hips].map(|key| {
        let y = lines::line_height(&engine, key);
        lines::torso_point(&engine, y, 40.0)
    });
    let (id, ends) = lines::add_curve(&mut engine, CurveKind::Spline, &ends, false);
    engine.process();
    let ends = [ends[0], ends[1]];
    let [top, low] = ends.map(|n| node_px(&engine, n));
    let long = top.distance(low);
    assert!((30.0..44.0).contains(&long), "{long} px");
    let touch = PointerDevice::Touch;
    let middle = curve_at_px(&engine, id, 0.5);
    assert_eq!(pressed(&mut engine, touch, middle).0, HoverKind::Curve);
    let down = (low - top) / long;
    for (node, out) in [(top, -down), (low, down)] {
        // On it and a little off it, along the line too; and beyond the end of the line.
        for by in [Vec2::ZERO, 8.0 * out, -8.0 * out, 8.0 * out.perp()] {
            let taken = pressed(&mut engine, touch, node + by).0;
            assert_eq!(taken, HoverKind::Node, "{by}");
        }
    }
    // The line is no nearer than its end, beside it.
    let beside = low + 14.0 * down.perp();
    assert_eq!(pressed(&mut engine, touch, beside).0, HoverKind::Node);
}

/// A tap of a finger, and what it selects.
fn tapped(engine: &mut Engine, at: Vec2) -> Option<SelectionView> {
    for phase in [PointerPhase::Down, PointerPhase::Up] {
        pointer_with(engine, PointerDevice::Touch, phase, at, 91);
    }
    engine.process();
    engine.interaction().selection
}

/// A node 18 px under the waist: near the waist a finger is offered the waist and a tap leaves
/// the node alone; on the node it takes the node. A drag from beside the node moves it still.
#[test]
fn a_finger_is_offered_a_reference_nearer_than_the_node() {
    let mut engine = phone();
    let y = lines::line_height(&engine, RefLineKey::Waist);
    let on_waist = lines::torso_point(&engine, y, 45.0);
    let waist = px_of(&engine, position(&engine, on_waist));
    let below = body_anchor(&engine, waist + Vec2::new(0.0, 18.0));
    let id = lines::add_node(&mut engine, below);
    engine.process();
    let node = node_px(&engine, id);
    let touch = PointerDevice::Touch;
    let up = |px: f32| node - Vec2::new(0.0, px);
    for px in [14.0, 18.0, 21.0] {
        let (_, offered) = pressed(&mut engine, touch, up(px));
        assert_eq!(offered, Some(RefLineKey::Waist), "{px} px over the node");
        assert_eq!(tapped(&mut engine, up(px)), None, "{px} px over the node");
    }
    for px in [0.0, 4.0, 8.0, -8.0] {
        let taken = pressed(&mut engine, touch, up(px));
        assert_eq!(taken, (HoverKind::Node, None), "{px} px over the node");
        let selected = tapped(&mut engine, up(px));
        assert_eq!(selected, Some(SelectionView::Node { id }), "{px} px");
    }
    // Beside the table there is nothing to trace.
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    engine.process();
    let taken = pressed(&mut engine, touch, up(14.0));
    assert_eq!(taken, (HoverKind::Node, None));
    engine.submit(Command::SetMode { mode: Mode::Lines });
    engine.process();
    let before = engine.document().lines.node(id);
    drag_with(&mut engine, touch, up(14.0), up(-26.0), 92);
    engine.process();
    assert_ne!(engine.document().lines.node(id), before, "moved");
    assert_eq!(engine.document().lines.curves().count(), 0, "no line drawn");
}

/// The nodes of a wrist leave a finger no place between them: the first tap takes the line, the
/// next one the node. So does the waist with the whole body in view, its nodes 12 px apart; seen from
/// near there is room, and the node comes at once.
#[test]
fn a_tap_on_a_crowded_line_takes_the_line_first() {
    let mut engine = phone();
    trace(&mut engine, RefLineKey::WristL);
    trace(&mut engine, RefLineKey::Waist);
    engine.process();
    let lines: Vec<_> = engine.document().lines.curves().map(|c| c.id).collect();
    let eye = Vec3A::from(engine.camera().eye());
    let front = |engine: &Engine, curve| {
        let far = |id: &NodeId| {
            let at = engine.document().lines.node(*id).expect("a node");
            position(engine, at).distance(eye)
        };
        let nodes = nodes_of(engine, curve);
        *nodes
            .iter()
            .min_by(|a, b| far(a).total_cmp(&far(b)))
            .expect("nodes")
    };
    let (wrist, middle) = (front(&engine, lines[0]), front(&engine, lines[1]));
    engine.submit(Command::Deselect {});
    engine.process();
    let at = node_px(&engine, wrist);
    let first = tapped(&mut engine, at);
    assert!(
        matches!(first, Some(SelectionView::Curve { id, .. }) if id == lines[0]),
        "{first:?}"
    );
    let node = Some(SelectionView::Node { id: wrist });
    assert_eq!(tapped(&mut engine, at), node);
    assert_eq!(tapped(&mut engine, at), node, "it stays on its nodes");
    let at = node_px(&engine, middle);
    let far = tapped(&mut engine, at);
    assert!(matches!(far, Some(SelectionView::Curve { id, .. }) if id == lines[1]));
    engine.submit(Command::Deselect {});
    engine.submit(Command::CameraZoom {
        factor: 3.0,
        x_px: at.x,
        y_px: at.y,
    });
    engine.process();
    let at = node_px(&engine, middle);
    let node = Some(SelectionView::Node { id: middle });
    assert_eq!(tapped(&mut engine, at), node, "from near there is room");
}

/// A line on the reference: it is traced already, and is not offered again beside its nodes.
#[test]
fn a_finger_beside_a_node_of_a_traced_line_is_not_offered_it_again() {
    let mut engine = phone();
    trace(&mut engine, RefLineKey::Waist);
    engine.process();
    let curve = engine.document().lines.curves().next().expect("traced").id;
    let nodes = nodes_of(&engine, curve);
    let eye = Vec3A::from(engine.camera().eye());
    let front = |id: &NodeId| {
        let at = engine.document().lines.node(*id).expect("a node");
        position(&engine, at).distance(eye)
    };
    let nearest = *nodes
        .iter()
        .min_by(|a, b| front(a).total_cmp(&front(b)))
        .expect("nodes");
    let at = node_px(&engine, nearest);
    for by in [
        Vec2::new(4.0, 12.0),
        Vec2::new(12.0, 0.0),
        Vec2::new(-3.0, -13.0),
    ] {
        let (hover, offered) = pressed(&mut engine, PointerDevice::Touch, at + by);
        assert!(matches!(hover, HoverKind::Node | HoverKind::Curve), "{by}");
        // The middle line may be nearer.
        assert_ne!(offered, Some(RefLineKey::Waist), "{by}");
    }
}

/// A mouse and a pen: a node within their radius wins over all, as before.
#[test]
fn a_node_wins_whole_for_a_mouse_and_a_pen() {
    let mut engine = phone();
    let y = lines::line_height(&engine, RefLineKey::Waist);
    let on_waist = lines::torso_point(&engine, y, 35.0);
    let waist = px_of(&engine, position(&engine, on_waist));
    let below = body_anchor(&engine, waist + Vec2::new(0.0, 7.0));
    let node = lines::add_node(&mut engine, below);
    engine.process();
    let node = node_px(&engine, node);
    for (device, radius) in [(PointerDevice::Mouse, 8.0), (PointerDevice::Pen, 10.0)] {
        let near = node - Vec2::new(0.0, radius - 0.5);
        assert_eq!(pressed(&mut engine, device, near).0, HoverKind::Node);
        let far = node - Vec2::new(0.0, radius + 0.5);
        assert_eq!(pressed(&mut engine, device, far).0, HoverKind::Body);
    }
}

// ---------------------------------------------------------------------------------------------
// Random gestures

/// A gesture of the property test; positions are fractions of the torso on screen, nodes
/// and curves are picked by index modulo how many there are.
#[derive(Clone, Debug)]
enum Gesture {
    Draw {
        from: (f32, f32),
        to: (f32, f32),
    },
    /// A line drawn from a node to another, neither selected.
    Between {
        node: usize,
        onto: usize,
    },
    MoveNode {
        node: usize,
        to: (f32, f32),
    },
    NodeOntoNode {
        node: usize,
        onto: usize,
    },
    NodeOntoCurve {
        node: usize,
        curve: usize,
        at: f32,
    },
    Bend {
        curve: usize,
        at: f32,
        to: (f32, f32),
    },
    DeleteCurve {
        curve: usize,
    },
    DeleteNode {
        node: usize,
    },
    /// "Ricalca" on the `line`-th reference line (M3-T33): refused where it runs along a
    /// line already there.
    Trace {
        line: usize,
    },
    Undo,
    Redo,
}

fn fraction() -> impl Strategy<Value = (f32, f32)> {
    (0.0_f32..1.0, 0.0_f32..1.0)
}

fn gesture() -> impl Strategy<Value = Gesture> {
    prop_oneof![
        3 => (fraction(), fraction()).prop_map(|(from, to)| Gesture::Draw { from, to }),
        1 => (any::<usize>(), any::<usize>())
            .prop_map(|(node, onto)| Gesture::Between { node, onto }),
        2 => (any::<usize>(), fraction()).prop_map(|(node, to)| Gesture::MoveNode { node, to }),
        2 => (any::<usize>(), any::<usize>())
            .prop_map(|(node, onto)| Gesture::NodeOntoNode { node, onto }),
        2 => (any::<usize>(), any::<usize>(), 0.05_f32..0.95)
            .prop_map(|(node, curve, at)| Gesture::NodeOntoCurve { node, curve, at }),
        2 => (any::<usize>(), 0.1_f32..0.9, fraction())
            .prop_map(|(curve, at, to)| Gesture::Bend { curve, at, to }),
        1 => any::<usize>().prop_map(|curve| Gesture::DeleteCurve { curve }),
        1 => any::<usize>().prop_map(|node| Gesture::DeleteNode { node }),
        1 => any::<usize>().prop_map(|line| Gesture::Trace { line }),
        1 => Just(Gesture::Undo),
        1 => Just(Gesture::Redo),
    ]
}

/// The torso on screen: from the shoulders to the hips.
fn torso_px(engine: &Engine, (x, y): (f32, f32)) -> Vec2 {
    let top_left = landmark_px(engine, LandmarkKey::ShoulderR);
    let top_right = landmark_px(engine, LandmarkKey::ShoulderL);
    let waist = landmark_px(engine, LandmarkKey::WaistFront);
    let bottom = waist.y + (waist.y - top_left.y) * 0.3;
    let left = top_left.x.min(top_right.x);
    let right = top_left.x.max(top_right.x);
    Vec2::new(
        left + (right - left) * x,
        top_left.y + 15.0 + (bottom - top_left.y - 15.0) * y,
    )
}

fn pick<T: Copy>(items: &[T], k: usize) -> Option<T> {
    (!items.is_empty()).then(|| items[k % items.len()])
}

fn perform(engine: &mut Engine, g: &Gesture, gesture: u32) {
    let lines = &engine.document().lines;
    let node_ids = lines.node_ids().to_vec();
    let curve_ids = lines.curve_ids().to_vec();
    match *g {
        Gesture::Draw { from, to } => {
            let (a, b) = (torso_px(engine, from), torso_px(engine, to));
            drag(engine, a, b, gesture);
        }
        Gesture::Between { node, onto } => {
            if let (Some(a), Some(b)) = (pick(&node_ids, node), pick(&node_ids, onto)) {
                let (a, b) = (node_px(engine, a), node_px(engine, b));
                drag(engine, a, b, gesture);
            }
        }
        Gesture::MoveNode { node, to } => {
            if let Some(id) = pick(&node_ids, node) {
                let (a, b) = (node_px(engine, id), torso_px(engine, to));
                pull(engine, a, b, gesture);
            }
        }
        Gesture::NodeOntoNode { node, onto } => {
            if let (Some(a), Some(b)) = (pick(&node_ids, node), pick(&node_ids, onto)) {
                let (a, b) = (node_px(engine, a), node_px(engine, b));
                pull(engine, a, b, gesture);
            }
        }
        Gesture::NodeOntoCurve { node, curve, at } => {
            if let (Some(a), Some(c)) = (pick(&node_ids, node), pick(&curve_ids, curve))
                && engine
                    .scene()
                    .curves
                    .get(c)
                    .is_some_and(|d| d.polyline().points.len() >= 2)
            {
                let (a, b) = (node_px(engine, a), curve_at_px(engine, c, at));
                pull(engine, a, b, gesture);
            }
        }
        Gesture::Bend { curve, at, to } => {
            if let Some(c) = pick(&curve_ids, curve)
                && engine
                    .scene()
                    .curves
                    .get(c)
                    .is_some_and(|d| d.polyline().points.len() >= 2)
            {
                let (a, b) = (curve_at_px(engine, c, at), torso_px(engine, to));
                pull(engine, a, b, gesture);
            }
        }
        Gesture::DeleteCurve { curve } => {
            if let Some(c) = pick(&curve_ids, curve) {
                let at = curve_at_px(engine, c, 0.5);
                tap(engine, at, gesture);
                delete(engine, gesture + 1);
            }
        }
        Gesture::DeleteNode { node } => {
            if let Some(id) = pick(&node_ids, node) {
                let at = node_px(engine, id);
                tap(engine, at, gesture);
                delete(engine, gesture + 1);
            }
        }
        Gesture::Trace { line } => {
            let line = RefLineKey::ALL[line % RefLineKey::COUNT];
            engine.submit(Command::TraceReference { line });
            engine.process();
        }
        Gesture::Undo => {
            engine.submit(Command::Undo {});
            engine.process();
        }
        Gesture::Redo => {
            engine.submit(Command::Redo {});
            engine.process();
        }
    }
}

/// Two segments, of one curve or of two, between the same two nodes in either direction,
/// found with a set: independent of the pairwise check of the document.
fn shared_segment(lines: &mou_core::Lines) -> Option<(NodeId, NodeId)> {
    let mut seen = std::collections::HashSet::new();
    lines
        .curves()
        .flat_map(|c| c.nodes.windows(2).map(|w| (w[0].min(w[1]), w[0].max(w[1]))))
        .find(|&pair| !seen.insert(pair))
}

proptest! {
    #![proptest_config(ProptestConfig {
        // `PROPTEST_CASES` runs more.
        cases: std::env::var("PROPTEST_CASES").ok().and_then(|v| v.parse().ok()).unwrap_or(12),
        max_shrink_iters: 64,
        ..ProptestConfig::default()
    })]

    /// After every gesture the document keeps its invariants, no node is left without a
    /// curve, every curve is evaluated on the body, a gesture is at most one undo step, and
    /// the history agrees with the document.
    #[test]
    fn random_gestures_keep_the_lines_valid(gestures in proptest::collection::vec(gesture(), 1..10)) {
        let mut engine = lines_engine();
        // Something to work on from the first gesture, drawn with gestures.
        for (k, seed) in [
            Gesture::Draw { from: (0.25, 0.25), to: (0.3, 0.8) },
            Gesture::Draw { from: (0.75, 0.2), to: (0.7, 0.75) },
            Gesture::Bend { curve: 0, at: 0.5, to: (0.4, 0.5) },
        ]
        .iter()
        .enumerate()
        {
            perform(&mut engine, seed, 1000 + 10 * u32::try_from(k).expect("few"));
        }
        for (k, g) in gestures.iter().enumerate() {
            let steps = engine.history().undo_steps();
            let id = 10 * (u32::try_from(k).expect("few gestures") + 1);
            perform(&mut engine, g, id);
            let lines = &engine.document().lines;
            prop_assert_eq!(lines.check_invariants(), Ok(()), "{:?}", g);
            prop_assert_eq!(shared_segment(lines), None, "{:?}", g);
            for &node in lines.node_ids() {
                prop_assert!(lines.node_in_use(node), "orphan {:?} after {:?}", node, g);
            }
            for curve in lines.curves() {
                let derived = engine.scene().curves.get(curve.id);
                prop_assert!(derived.is_some_and(|d| d.error().is_none()), "{:?} after {:?}", curve.id, g);
            }
            prop_assert!(engine.history().undo_steps() <= steps + 1, "{:?}", g);
            prop_assert_eq!(engine.history().open_gesture(), None);
            prop_assert!(engine.history().verify(engine.document()));
            events(&mut engine);
        }
    }
}

// ---------------------------------------------------------------------------------------------
// The incremental scene against a new one

/// A step of the twin proptest: a line gesture, a change of mode, a tap of the piece tool
/// (in the pieces mode), a size, the tailoring form (`setForm`, M2-F03), a reference garment
/// opened (`loadDocument`) or as an example (`openExample`), or an undo.
#[derive(Clone, Debug)]
enum Step {
    Line(Gesture),
    Mode(Mode),
    Tap((f32, f32)),
    Size(u32),
    /// The form, sent through gesture `id` and then closed: the switch on and off, and a
    /// value in between.
    Form(f32),
    Load(usize),
    /// A reference garment opened as an example (`openExample`): on the body as it is.
    Example(usize),
    Undo,
    /// A seam allowance from the UI: the `k`-th piece, the `k`-th line, mm or the default.
    Allowance(usize, usize, Option<u8>),
    /// A hem drop from the UI on the `k`-th line, mm.
    Drop(usize, u16),
    /// A hem drop from the UI on the line of the `k`-th stretch of the table that is a hem
    /// or a dart, mm: the leg of a V, a dart or not (M2 review 3, N2).
    LegDrop(usize, u16),
    /// The copies of the `k`-th piece.
    Copies(usize, bool),
    /// A margin dragged on the table of the pattern mode: the `k`-th stretch that is not a
    /// dart, by so many mm outwards.
    Margin(usize, i8),
    /// The `k`-th node moved a little inside its triangle (`du`, `dv` in hundredths): with a
    /// hem lengthened, an outline that starts from another edge (M2 review 2, N1).
    Nudge(usize, i8, i8),
    /// The `k`-th region of [`SEEDS`] made a piece, or no longer one: other edges free on
    /// the pieces around it, under a hem lengthened (M2 review 2, N1).
    Toggle(usize),
    /// The project saved and opened again (D47, M3-T01): the same document, no undo step.
    SaveReopen,
    /// The switch "Specchio" (M3-T11), from the UI.
    Symmetry(bool),
    /// The kind of a centre edge from the UI (M3-T11): the `k`-th piece, the centre back or
    /// front, a kind or the default. Refused while the mirror is off.
    Centre(usize, bool, Option<mou_core::CentreKind>),
    /// The opening of the `k`-th stretch of the table that is free or a seam (M3-T24), from
    /// the UI: a ratio, or `null` (the double tap). A hem writes every piece of its line.
    Spread(usize, Option<u8>),
    /// "Arriccia" on the `k`-th free stretch of the table (M3-T24).
    Gather(usize, bool),
    /// The switch "Addosso" (M4-T03): the garment built from the table as it settles.
    Worn(bool),
    /// "Rimetti addosso" (M4-T03).
    Redrape,
    /// The `k`-th fabric chip touched (M4-T22, D201): another one poses the garment
    /// again, the one there is does nothing.
    Fabric(usize),
    /// A slider of the body held through a few updates, then released (M4-T23, D68): the
    /// hips moved by `mm` in `moves` moves. Nothing is built on what the gesture has half way.
    Held(i8, u8),
}

/// The documents of the reference garments, as the UI sends them.
const GOLDEN: [&str; 2] = [
    include_str!("../../../tests/golden/gonna/project.json"),
    include_str!("../../../tests/golden/corpetto/project.json"),
];

/// Garments to start from, besides the lines of `ten_curves` (M2 review 2, N1): a bodice with
/// its waist dart drawn as a V on the hem, the hem lengthened by 100 mm; a bodice over the
/// lines of a skirt in gores, its waist lengthened by 40 mm, the gores not pieces; the bodice
/// of N2 (M2 review 3) at size 54, a wide V at the waist at the limit of the rule (not a
/// dart), its leg on line 8 a hem lengthened by 40 mm. And the seven garments of
/// `garments_pdf.rs` (M3-T07), at size 44, with their margins and with a longer hem.
const STARTS: [&str; 3] = [
    include_str!("data/v_bodice.json"),
    include_str!("data/bodice_over_gores.json"),
    include_str!("data/v_waist_bodice_54.json"),
];

/// [`STARTS`], the documents of the seven garments of T07 and the golden halves traced for
/// the mirror (M3-T16), built once.
fn starts() -> &'static [String] {
    static ALL: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    ALL.get_or_init(|| {
        let mut all: Vec<String> = STARTS.iter().map(|&json| json.to_owned()).collect();
        for kind in garments::Kind::ALL {
            all.push(garments::document_json(kind, false));
            all.push(garments::document_json(kind, true));
        }
        for garment in make_golden::Garment::ALL {
            all.push(mirrored::document_json(garment));
        }
        all
    })
}

/// How many documents [`starts`] has.
const START_DOCUMENTS: usize = STARTS.len() + 2 * garments::Kind::ALL.len() + 2;

/// Seeds of regions that [`Step::Toggle`] makes pieces: the centre and the side gore of
/// `bodice_over_gores.json`, below its waist.
const SEEDS: [Anchor; 2] = [
    Anchor {
        face: 21535,
        u: 0.326_929_33,
        v: 0.266_546_88,
    },
    Anchor {
        face: 21469,
        u: 0.056_583_248,
        v: 0.921_556_7,
    },
];

fn step() -> impl Strategy<Value = Step> {
    prop_oneof![
        6 => gesture().prop_map(Step::Line),
        2 => prop_oneof![Just(Mode::Lines), Just(Mode::Pieces), Just(Mode::Body), Just(Mode::Pattern)]
            .prop_map(Step::Mode),
        2 => fraction().prop_map(Step::Tap),
        1 => prop_oneof![Just(38_u32), Just(44), Just(54)].prop_map(Step::Size),
        1 => prop_oneof![Just(0.0_f32), Just(0.5), Just(1.0)].prop_map(Step::Form),
        1 => (0..GOLDEN.len()).prop_map(Step::Load),
        1 => (0..GOLDEN.len()).prop_map(Step::Example),
        1 => Just(Step::Undo),
        1 => (0..8_usize, 0..12_usize, proptest::option::of(0..=50_u8))
            .prop_map(|(p, c, mm)| Step::Allowance(p, c, mm)),
        1 => (0..12_usize, prop_oneof![Just(0_u16), Just(5), Just(100), Just(400), Just(700), Just(1500)])
            .prop_map(|(c, mm)| Step::Drop(c, mm)),
        1 => (0..8_usize, prop_oneof![Just(0_u16), Just(5), Just(40), Just(100), Just(1100), Just(1500)])
            .prop_map(|(k, mm)| Step::LegDrop(k, mm)),
        1 => (0..8_usize, any::<bool>()).prop_map(|(p, pair)| Step::Copies(p, pair)),
        1 => (0..16_usize, -12..30_i8).prop_map(|(k, mm)| Step::Margin(k, mm)),
        4 => (any::<usize>(), -15..=15_i8, -15..=15_i8).prop_map(|(k, du, dv)| Step::Nudge(k, du, dv)),
        3 => (0..SEEDS.len()).prop_map(Step::Toggle),
        1 => Just(Step::SaveReopen),
        1 => any::<bool>().prop_map(Step::Symmetry),
        1 => (
            0..8_usize,
            any::<bool>(),
            prop_oneof![
                Just(None),
                Just(Some(mou_core::CentreKind::Fold)),
                Just(Some(mou_core::CentreKind::Seam)),
                Just(Some(mou_core::CentreKind::Open)),
            ],
        )
            .prop_map(|(p, back, kind)| Step::Centre(p, back, kind)),
        // Tenths above 1: ×1 (an edit of no effect), ×1.2, ×1.5, ×2.4 (about a quarter of
        // a circle on the hem of the skirt), ×6.
        2 => (0..16_usize, proptest::option::of(prop_oneof![Just(0_u8), Just(2), Just(5), Just(14), Just(50)]))
            .prop_map(|(k, r)| Step::Spread(k, r)),
        1 => (0..16_usize, any::<bool>()).prop_map(|(k, on)| Step::Gather(k, on)),
        1 => any::<bool>().prop_map(Step::Worn),
        1 => Just(Step::Redrape),
        1 => (0..mou_core::FabricPreset::ALL.len()).prop_map(Step::Fabric),
        1 => (-30..=30_i8, 1..=4_u8).prop_map(|(mm, moves)| Step::Held(mm, moves)),
    ]
}

/// The edit of [`Step::Nudge`] on the document of `engine`: the node at `k` moved by `du`,
/// `dv` hundredths in its triangle, kept inside it.
fn nudge_edit(engine: &Engine, k: usize, du: i8, dv: i8) -> Option<Edit> {
    let lines = &engine.document().lines;
    let i = k % lines.node_ids().len().max(1);
    let (&id, &at) = lines.node_ids().get(i).zip(lines.node_anchors().get(i))?;
    let u = (at.u + f32::from(du) / 100.0).clamp(0.0, 1.0);
    let v = (at.v + f32::from(dv) / 100.0).clamp(0.0, 1.0 - u);
    Some(Edit::MoveNode {
        id,
        at: Anchor {
            face: at.face,
            u,
            v,
        },
    })
}

/// The edit of [`Step::Toggle`]: the piece of seed `SEEDS[k]` removed, or one made there.
fn toggle_edit(engine: &mut Engine, k: usize) -> Option<Edit> {
    let seed = SEEDS[k];
    if let Some(piece) = engine.document().pieces.iter().find(|p| p.seed == seed) {
        return Some(Edit::RemovePiece { id: piece.id });
    }
    Some(Edit::AddPiece {
        id: engine.new_piece_id()?,
        seed,
        name: Box::new(format!("Telo {k}")),
    })
}

/// The edit of a step of the cutting settings on the document of `engine`, if it has the
/// piece and the line.
fn cutting_edit(engine: &Engine, step: &Step) -> Option<Edit> {
    let doc = engine.document();
    let piece = |k: usize| doc.pieces.ids().get(k % doc.pieces.len().max(1)).copied();
    let curve = |k: usize| {
        let ids = doc.lines.curve_ids();
        ids.get(k % ids.len().max(1)).copied()
    };
    match *step {
        Step::Allowance(p, c, mm) => Some(Edit::SetEdgeAllowance {
            edge: mou_core::EdgeKey {
                piece: piece(p)?,
                curve: curve(c)?,
            },
            mm: mm.map(f64::from),
        }),
        Step::Drop(c, mm) => Some(Edit::SetCurveDrop {
            curve: curve(c)?,
            mm: f64::from(mm),
        }),
        Step::LegDrop(k, mm) => {
            let view = engine.scene().pattern.view();
            let legs: Vec<_> = view
                .pieces
                .iter()
                .flat_map(|p| &p.edges)
                .filter(|e| e.hem || e.kind == mou_core::PatternEdgeKind::Dart)
                .map(|e| e.curve)
                .collect();
            Some(Edit::SetCurveDrop {
                curve: *legs.get(k % legs.len().max(1))?,
                mm: f64::from(mm),
            })
        }
        Step::Symmetry(on) => Some(Edit::SetSymmetry { on }),
        Step::Spread(k, tenths) => {
            let edge = table_stretch(engine, k, true)?;
            Some(Edit::SetEdgeSpread {
                edge,
                ratio: tenths.map(|t| 1.0 + f64::from(t) / 10.0),
            })
        }
        Step::Gather(k, on) => Some(Edit::SetEdgeGathered {
            edge: table_stretch(engine, k, false)?,
            on,
        }),
        Step::Centre(p, back, kind) => Some(Edit::SetEdgeCentre {
            edge: mou_core::EdgeKey {
                piece: piece(p)?,
                curve: if back {
                    CurveId::CENTRE_BACK
                } else {
                    CurveId::CENTRE_FRONT
                },
            },
            kind,
        }),
        Step::Copies(p, pair) => Some(Edit::SetPieceCopies {
            id: piece(p)?,
            copies: if pair {
                mou_core::Copies::MirroredPair
            } else {
                mou_core::Copies::One
            },
        }),
        _ => None,
    }
}

/// The edge of the `k`-th stretch of the table that is free (or, with `seams`, a seam): what
/// an opening can open. `None` if the table has none.
fn table_stretch(engine: &Engine, k: usize, seams: bool) -> Option<mou_core::EdgeKey> {
    let view = engine.scene().pattern.view();
    let stretches: Vec<_> = view
        .pieces
        .iter()
        .flat_map(|p| p.edges.iter().map(move |e| (p.id, *e)))
        .filter(|(_, e)| {
            e.kind == mou_core::PatternEdgeKind::Free
                || (seams && e.kind == mou_core::PatternEdgeKind::Seam)
        })
        .collect();
    let &(piece, edge) = stretches.get(k % stretches.len().max(1))?;
    Some(mou_core::EdgeKey {
        piece,
        curve: edge.curve,
    })
}

/// Drags the margin of the `k`-th stretch of the table that is not a dart by `mm` outwards,
/// in the pattern mode; nothing if the table has no such stretch yet.
fn drag_margin(engine: &mut Engine, k: usize, mm: i8, gesture: u32) {
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    engine.process();
    let view = engine.scene().pattern.view();
    let geometry = engine.pattern_geometry();
    let stretches: Vec<_> = view
        .pieces
        .iter()
        .flat_map(|p| p.edges.iter().map(move |e| (p, *e)))
        .filter(|(p, e)| e.kind != mou_core::PatternEdgeKind::Dart && p.outline.count > 0)
        .collect();
    let Some(&(piece, edge)) = stretches.get(k % stretches.len().max(1)) else {
        return;
    };
    let point = |i: u32| {
        let i = 2 * i as usize;
        glam::DVec2::new(
            f64::from(piece.at_mm[0] + geometry[i]),
            f64::from(piece.at_mm[1] + geometry[i + 1]),
        )
    };
    let (a, b) = (point(edge.span.offset), point(edge.span.offset + 1));
    let d = (b - a).normalize_or_zero();
    let out = glam::DVec2::new(-d.y, d.x);
    let at = (a + b) / 2.0;
    let target = mou_core::PatternTarget::Margin {
        piece: piece.id,
        curve: edge.curve,
    };
    #[allow(clippy::cast_possible_truncation)]
    let send = |engine: &mut Engine, phase, p: glam::DVec2| {
        engine.submit(Command::PatternPointer {
            phase,
            gesture: GestureId(gesture),
            at_mm: [p.x as f32, p.y as f32],
            target,
        });
        engine.process();
    };
    send(engine, PointerPhase::Down, at + 2.0 * out);
    send(
        engine,
        PointerPhase::Move,
        at + (2.0 + f64::from(mm) / 2.0) * out,
    );
    send(engine, PointerPhase::Up, at + (2.0 + f64::from(mm)) * out);
}

static NOW_MS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// A clock that jumps 10 ms at every reading: every update evaluates one stale curve.
fn slow_clock() -> f64 {
    #[allow(clippy::cast_precision_loss)]
    let ms = NOW_MS.fetch_add(10, std::sync::atomic::Ordering::Relaxed) as f64;
    ms
}

/// The anchor of the body under `at` on the canvas.
fn on_body(engine: &Engine, at: Vec2) -> Anchor {
    let camera = engine.camera();
    let viewport = engine.viewport();
    let ray = camera.pixel_ray(at, viewport.size_css());
    let hit = engine
        .scene()
        .body
        .raycast(&ray, f32::INFINITY)
        .expect("the torso is on the body");
    mou_core::scene::anchor(hit.point)
}

/// Half a front traced with the mirror on (M3-T15): one taut line from the pit of the throat
/// round the neck, the shoulder, the armhole, the side and the waist to the centre front, the
/// middle line closing it, and a piece at the bust point.
fn mirror_half_front(engine: &mut Engine) {
    assert!(engine.document().symmetry);
    let anchors = [
        LandmarkKey::NeckFront,
        LandmarkKey::NeckSideL,
        LandmarkKey::ShoulderL,
        LandmarkKey::UnderarmL,
        LandmarkKey::WaistSideL,
        LandmarkKey::WaistFront,
    ]
    .map(|key| lines::landmark(engine, key));
    lines::add_curve(engine, CurveKind::Geodesic, &anchors, false);
    let id = engine.new_piece_id().expect("ids left");
    let seed = lines::landmark(engine, LandmarkKey::BustApexL);
    let edit = Edit::AddPiece {
        id,
        seed,
        name: Box::new("Davanti".to_owned()),
    };
    engine
        .apply_line_edit(edit, None, EditLabel::AddPiece)
        .expect("a piece");
    engine.process();
}

/// Frames until no curve is stale, then one more: the cut follows.
fn settle(engine: &mut Engine) {
    engine.process();
    while engine.curves_pending() > 0 {
        engine.process();
    }
    engine.process();
}

/// A new engine with the document of `old`, on its body, in the pieces mode (it always
/// cuts), settled.
fn fresh_like(old: &Engine) -> Engine {
    let doc = old.document();
    let mut engine = Engine::new();
    for key in mou_core::Measurement::ALL {
        let value_mm = doc.avatar.measurements.get(key);
        engine.submit(Command::Edit {
            edit: Edit::SetMeasurement { key, value_mm },
            gesture: None,
        });
    }
    engine.submit(Command::Edit {
        edit: Edit::SetForm {
            amount: doc.avatar.form,
        },
        gesture: None,
    });
    engine.process();
    let lines = &doc.lines;
    for (&id, &at) in lines.node_ids().iter().zip(lines.node_anchors()) {
        engine
            .apply_line_edit(Edit::AddNode { id, at }, None, EditLabel::DrawLine)
            .expect("a node of the document");
    }
    for curve in lines.curves() {
        let edit = Edit::AddCurve {
            id: curve.id,
            kind: curve.kind,
            nodes: curve.nodes.to_vec(),
        };
        engine
            .apply_line_edit(edit, None, EditLabel::DrawLine)
            .expect("a curve of the document");
    }
    for piece in doc.pieces.iter() {
        let edit = Edit::AddPiece {
            id: piece.id,
            seed: piece.seed,
            name: Box::new(piece.name.to_owned()),
        };
        engine
            .apply_line_edit(edit, None, EditLabel::AddPiece)
            .expect("a piece of the document");
    }
    // The settings of the cutting, orphans included (no edit sets those), and the mirror: the
    // document whole.
    if !doc.edges.is_empty()
        || !doc.mirrored.is_empty()
        || doc.symmetry != engine.document().symmetry
        || doc.fabric != engine.document().fabric
    {
        let json = serde_json::to_string(doc).expect("a document serializes");
        engine.submit(Command::LoadDocument { json });
    }
    engine.submit(Command::SetMode { mode: Mode::Pieces });
    settle(&mut engine);
    engine
}

fn bits(points: &[Vec3A]) -> Vec<[u32; 3]> {
    points
        .iter()
        .map(|p| p.to_array().map(f32::to_bits))
        .collect()
}

/// The statuses and areas of the pieces, bit for bit.
fn statuses(engine: &Engine) -> Vec<(PieceId, PieceStatus, u64)> {
    let scene = &engine.scene().pieces;
    engine
        .document()
        .pieces
        .ids()
        .iter()
        .map(|&id| {
            let (status, area) = scene.status(id);
            (id, status, area.to_bits())
        })
        .collect()
}

/// The pattern mode, settled, with the preview of an A4 print: the `pattern` section, its
/// geometry and the bytes of the A4 PDF (none if the print is blocked).
fn pattern(engine: &mut Engine) -> (mou_core::PatternView, Vec<f32>, Vec<u8>) {
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    engine.submit(Command::PreviewPrint {
        paper: Some(mou_core::Paper::A4),
        sizes: Box::default(),
    });
    settle(engine);
    while engine.pattern_pending() > 0 {
        engine.process();
    }
    let view = engine.scene().pattern.view().clone();
    let geometry = engine.pattern_geometry().to_vec();
    engine.submit(Command::ExportPdf {
        paper: mou_core::Paper::A4,
        title: None,
        sizes: Box::default(),
    });
    engine.process();
    (view, geometry, engine.take_export())
}

/// The table of `engine`, in the pattern mode, settled, against the one of a new engine on
/// its document: the same pieces and seams, bit for bit, and the same geometry.
fn same_table(engine: &mut Engine) -> Result<(), String> {
    settle(engine);
    while engine.pattern_pending() > 0 {
        engine.process();
    }
    let mut fresh = fresh_like(engine);
    fresh.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    settle(&mut fresh);
    while fresh.pattern_pending() > 0 {
        fresh.process();
    }
    let (old, new) = (engine.scene().pattern.view(), fresh.scene().pattern.view());
    if old.pieces != new.pieces || old.seams != new.seams {
        return Err(format!("the table: {old:?}\nnew engine: {new:?}"));
    }
    if engine.pattern_geometry() != fresh.pattern_geometry() {
        return Err("the geometry of the table".to_owned());
    }
    Ok(())
}

/// What the preview of the print says (M2 review G1, M3). A drop holds for every piece of
/// its line or for none, as the table says it: each piece names the first refused line that concerns it (`refused`), so a piece
/// along line `c` that names none means no piece refuses `c`, and one that names `c` means
/// every piece along `c` names `c` or a line before it. A refused drop stops the print.
fn check_print(engine: &Engine, table: &mou_core::PatternView) -> Result<(), String> {
    let edges = &engine.document().edges;
    let named = |p: &mou_core::PatternPieceView| match p.refused {
        Some(mou_core::PatternRefusal::HemCrossing { curve, .. }) => Some(curve),
        _ => None,
    };
    for (curve, mm) in edges.drops() {
        if mm <= 0.0 {
            continue;
        }
        let along: Vec<_> = table
            .pieces
            .iter()
            .filter(|p| p.edges.iter().any(|e| e.hem && e.curve == curve))
            .collect();
        let refused = along.iter().any(|p| named(p) == Some(curve));
        if let Some(p) = along
            .iter()
            .find(|p| refused && named(p).is_none_or(|c| c.0 > curve.0))
        {
            return Err(format!(
                "{curve:?} refused, {:?} names {:?}",
                p.id,
                named(p)
            ));
        }
    }
    // Every seam that differs is in the warnings of the print, with its millimetres (M2
    // review M3), and so is every piece that pulls.
    let warnings = table.pages.as_ref().map_or(&[][..], |p| &p.warnings[..]);
    for seam in &table.seams {
        if let Some(diff_mm) = seam.diff_mm {
            let said = warnings.iter().any(|w| {
                matches!(*w, mou_core::PrintWarning::SeamOff { label, diff_mm: d, .. }
                    if label == seam.label && d.to_bits() == diff_mm.to_bits())
            });
            if !said {
                return Err(format!(
                    "seam {} differs, not said: {warnings:?}",
                    seam.label
                ));
            }
        }
    }
    for p in &table.pieces {
        if p.issue == Some(mou_core::FlattenIssueKind::Tight)
            && !warnings
                .iter()
                .any(|w| matches!(*w, mou_core::PrintWarning::Tight { piece, .. } if piece == p.id))
        {
            return Err(format!("{:?} pulls, not said: {warnings:?}", p.id));
        }
    }
    let any = table.pieces.iter().any(|p| named(p).is_some());
    let blocked = table.pages.as_ref().and_then(|p| p.blocked);
    if any && blocked.is_none() {
        return Err("a refused drop does not stop the print".to_owned());
    }
    check_spreads(engine, table)
}

/// An opening is taken by every piece with one along its line or by none (M3-T24), and a
/// refused one stops the print.
fn check_spreads(engine: &Engine, table: &mou_core::PatternView) -> Result<(), String> {
    let edges = &engine.document().edges;
    let blocked = table.pages.as_ref().and_then(|p| p.blocked);
    let mut lines: Vec<CurveId> = edges.spreads().map(|(e, _)| e.curve).collect();
    lines.sort_unstable();
    lines.dedup();
    for curve in lines {
        let mut taken = Vec::new();
        for p in &table.pieces {
            let ratio = edges.spread(mou_core::EdgeKey { piece: p.id, curve });
            let along: Vec<_> = p
                .edges
                .iter()
                .filter(|e| {
                    e.curve == curve
                        && matches!(
                            e.kind,
                            mou_core::PatternEdgeKind::Free | mou_core::PatternEdgeKind::Seam
                        )
                })
                .collect();
            if ratio <= 1.0 || along.is_empty() || p.outline.count == 0 {
                continue;
            }
            if along.iter().all(|e| e.spread.to_bits() == ratio.to_bits()) {
                taken.push(true);
            } else if along
                .iter()
                .all(|e| e.spread.to_bits() == 1.0_f64.to_bits())
            {
                taken.push(false);
            } else {
                return Err(format!("{curve:?} opened in part on {:?}", p.id));
            }
        }
        if taken.iter().any(|&t| t != taken[0]) {
            return Err(format!("{curve:?} opened on some pieces only: {taken:?}"));
        }
    }
    let spread_refused = table.pieces.iter().any(|p| {
        matches!(
            p.refused,
            Some(mou_core::PatternRefusal::SpreadRefused { .. })
        )
    });
    if spread_refused && blocked.is_none() {
        return Err("a refused opening does not stop the print".to_owned());
    }
    Ok(())
}

/// The garment on the body once worn and settled, outside the lines mode (M4-T03): what
/// the `drape` section says, and the bytes of every buffer with the ranges of its colours,
/// and those of the field of the skin it was placed on (M4-T17: never an old field).
fn worn(engine: &mut Engine) -> (mou_core::DrapeState, Option<Vec<Vec<u8>>>) {
    engine.submit(Command::SetWorn { on: true });
    if engine.interaction().mode == Mode::Lines {
        engine.submit(Command::SetMode { mode: Mode::Body });
    }
    engine.settle();
    let garment = engine.scene().drape.garment().map(|g| {
        let mut all: Vec<Vec<u8>> = g.bytes().all().iter().map(|b| b.to_vec()).collect();
        for extra in [
            &g.tri_colors,
            &g.link_colors,
            &g.link_source,
            &g.vertex_base,
        ] {
            all.push(extra.iter().flat_map(|x| x.to_le_bytes()).collect());
        }
        let field = engine
            .scene()
            .drape
            .field()
            .expect("the field of the garment");
        all.push(field.bytes().to_vec());
        all.push(field.dims().iter().flat_map(|x| x.to_le_bytes()).collect());
        all
    });
    (engine.drape_view().state, garment)
}

fn region_areas(engine: &Engine) -> Vec<u64> {
    engine
        .scene()
        .pieces
        .region_areas()
        .map(f64::to_bits)
        .collect()
}

proptest! {
    #![proptest_config(ProptestConfig {
        // `PROPTEST_CASES` runs more.
        cases: std::env::var("PROPTEST_CASES").ok().and_then(|v| v.parse().ok()).unwrap_or(32),
        max_shrink_iters: 32,
        ..ProptestConfig::default()
    })]

    /// After random gestures in the lines and the pieces modes, sizes, tailoring forms,
    /// reference garments opened in the middle (M2, "capi d'esempio"), saves reopened (M3-T01),
    /// the mirror turned on and off between the gestures, also from a half garment traced with
    /// it on (M3-T15) and from the golden halves traced for it, whose centres go on the fold,
    /// sewn or open as the steps say (M3-T16, the bytes of the PDF included), and undos, half
    /// of the time with a slow clock (stale curves), the scene is the one a new engine computes for
    /// the same document and body: the same working surface (the form, or the skin) and skin;
    /// the same statuses; the same cut mesh, region areas and warnings, or (nobody needs the
    /// regions) no mesh, no areas and no warnings; and, in the pattern mode, the same table
    /// (M2-T18) and the same preview of the print, whatever the table showed on the way; a
    /// hem drop taken by every piece of its line or by none (M2 review G1); and, with
    /// "Addosso" on from the start or switched along the way, the same garment on the body,
    /// byte for byte (M4-T03, rule 2 of the plan M4).
    #[test]
    fn the_incremental_scene_is_that_of_a_new_engine(
        steps in proptest::collection::vec(step(), 1..12),
        slow in any::<bool>(),
        crossed in any::<bool>(),
        start in 0..=(START_DOCUMENTS + 1),
        wear in any::<bool>(),
    ) {
        let mut engine = lines_engine();
        if start == starts().len() + 1 {
            // The mirror on, as a new project has it (M3-T15): half a front traced on the left
            // half to the centre, a piece on it, and one line drawn with a gesture across the
            // centre (it stops there).
            engine = Engine::new();
            engine.submit(Command::SetMode { mode: Mode::Lines });
            engine.process();
            mirror_half_front(&mut engine);
            if slow {
                engine.set_clock(Some(slow_clock));
            }
            perform(&mut engine, &Gesture::Draw { from: (0.2, 0.95), to: (0.8, 0.9) }, 1000);
        } else if let Some(json) = start.checked_sub(1).map(|k| starts()[k].as_str()) {
            // A garment on the table, its hem lengthened.
            engine.submit(Command::LoadDocument { json: json.to_owned() });
            engine.submit(Command::SetMode { mode: Mode::Pattern });
            if slow {
                engine.set_clock(Some(slow_clock));
            }
            // The table done, as the user sees it before touching it.
            settle(&mut engine);
            while engine.pattern_pending() > 0 {
                engine.process();
            }
        } else {
            // Regions to make pieces of: princess lines, girths, centre front, sides; and,
            // sometimes, a closed line that crosses itself (a warning).
            lines::ten_curves(&mut engine);
            if crossed {
                let corners = [(0.3, 0.55), (0.7, 0.7), (0.3, 0.7), (0.7, 0.55)]
                    .map(|at| on_body(&engine, torso_px(&engine, at)));
                lines::add_curve(&mut engine, CurveKind::Geodesic, &corners, true);
            }
            engine.process();
            if slow {
                engine.set_clock(Some(slow_clock));
            }
            // And one line drawn with a gesture, below the waist.
            perform(&mut engine, &Gesture::Draw { from: (0.2, 0.95), to: (0.8, 0.9) }, 1000);
        }
        if wear {
            // The garment on from the start: every step after is followed by it.
            engine.submit(Command::SetWorn { on: true });
            engine.process();
        }
        for (k, s) in steps.iter().enumerate() {
            let id = 10 * (u32::try_from(k).expect("few steps") + 1);
            match *s {
                Step::Line(ref g) => perform(&mut engine, g, id),
                Step::Worn(on) => {
                    engine.submit(Command::SetWorn { on });
                    engine.process();
                }
                Step::Redrape => {
                    engine.submit(Command::Redrape {});
                    engine.process();
                }
                Step::Fabric(k) => {
                    let drape = &engine.scene().drape;
                    let (revision, builds) = (drape.revision(), drape.builds());
                    let fabric = mou_core::FabricPreset::ALL[k];
                    let same = engine.document().fabric == fabric;
                    let before = engine.drape_view().state;
                    let done = engine.curves_pending() == 0
                        && engine.pattern_pending() == 0
                        && !engine.drape_pending();
                    engine.submit(Command::Edit {
                        edit: Edit::SetFabric { fabric },
                        gesture: Some(GestureId(id)),
                    });
                    engine.process();
                    prop_assert_eq!(engine.document().fabric, fabric);
                    if done && matches!(before, mou_core::DrapeState::Still {} | mou_core::DrapeState::Falling {}) {
                        // D201: another fabric is a new pose of the same meshes, the same one
                        // nothing. In the lines mode the garment waits; with a clock the
                        // build may still be going.
                        let drape = &engine.scene().drape;
                        let waits = engine.interaction().mode == Mode::Lines || engine.drape_pending();
                        let new = u64::from(!same && !waits);
                        prop_assert_eq!(drape.revision(), revision + new, "{:?}", steps);
                        prop_assert_eq!(drape.builds(), (builds.0 + new, builds.1), "{:?}", steps);
                        if same {
                            prop_assert_eq!(engine.drape_view().state, before, "{:?}", steps);
                        }
                    }
                }
                Step::Held(mm, moves) => {
                    let gesture = GestureId(id);
                    let hips = engine.document().avatar.measurements.get(mou_core::Measurement::Hips);
                    let built = engine.scene().drape.builds();
                    let (body, revision) = (engine.scene().body.revision(), engine.scene().drape.revision());
                    for m in 1..=moves {
                        let value_mm = hips + f64::from(mm) * f64::from(m) / f64::from(moves);
                        engine.submit(Command::Edit {
                            edit: Edit::SetMeasurement { key: mou_core::Measurement::Hips, value_mm },
                            gesture: Some(gesture),
                        });
                        engine.process();
                        let drape = &engine.scene().drape;
                        if engine.scene().body.revision() != body {
                            // Never a garment of a body half way, never an old one on it
                            // (in the lines mode the garment is not shown nor brought up to
                            // date).
                            if engine.interaction().mode != Mode::Lines {
                                prop_assert!(drape.garment().is_none(), "{:?}", steps);
                            }
                            prop_assert_eq!(drape.builds(), built, "{:?}", steps);
                            prop_assert_eq!(drape.revision(), revision, "{:?}", steps);
                        }
                    }
                    engine.submit(Command::EndGesture { gesture });
                    engine.process();
                }
                Step::Mode(mode) => {
                    engine.submit(Command::SetMode { mode });
                    engine.process();
                }
                Step::Tap(at) => {
                    engine.submit(Command::SetMode { mode: Mode::Pieces });
                    engine.process();
                    let at = torso_px(&engine, at);
                    tap(&mut engine, at, id);
                }
                Step::Size(size) => {
                    engine.submit(Command::ApplySize { size, gesture: GestureId(id) });
                    engine.process();
                }
                Step::Form(amount) => {
                    let gesture = GestureId(id);
                    engine.submit(Command::Edit {
                        edit: Edit::SetForm { amount },
                        gesture: Some(gesture),
                    });
                    engine.submit(Command::EndGesture { gesture });
                    engine.process();
                    prop_assert_eq!(engine.document().avatar.form.to_bits(), amount.to_bits());
                }
                Step::Load(garment) => {
                    engine.submit(Command::LoadDocument { json: GOLDEN[garment].to_owned() });
                    engine.process();
                    prop_assert_eq!(engine.interaction().selection, None);
                    let loaded: mou_core::Document =
                        serde_json::from_str(GOLDEN[garment]).expect("a golden document");
                    prop_assert_eq!(engine.document(), &loaded);
                }
                Step::Example(garment) => {
                    let avatar = engine.document().avatar;
                    engine.submit(Command::OpenExample { json: GOLDEN[garment].to_owned() });
                    engine.process();
                    let example: mou_core::Document =
                        serde_json::from_str(GOLDEN[garment]).expect("a golden document");
                    let doc = engine.document();
                    prop_assert_eq!(&doc.avatar, &avatar);
                    prop_assert_eq!(&doc.lines, &example.lines);
                    prop_assert_eq!(&doc.pieces, &example.pieces);
                }
                Step::Undo => {
                    engine.submit(Command::Undo {});
                    engine.process();
                }
                Step::SaveReopen => {
                    let (before, undo) = (engine.document().clone(), engine.history().undo_len());
                    engine.submit(Command::SaveDocument {});
                    engine.process();
                    let json = engine.take_document();
                    engine.submit(Command::LoadDocument { json });
                    engine.process();
                    prop_assert_eq!(engine.document(), &before);
                    prop_assert_eq!(engine.history().undo_len(), undo);
                }
                Step::Allowance(..)
                | Step::Drop(..)
                | Step::LegDrop(..)
                | Step::Copies(..)
                | Step::Symmetry(..)
                | Step::Centre(..)
                | Step::Spread(..)
                | Step::Gather(..) => {
                    if let Some(edit) = cutting_edit(&engine, s) {
                        let gesture = GestureId(id);
                        engine.submit(Command::Edit { edit, gesture: Some(gesture) });
                        engine.submit(Command::EndGesture { gesture });
                        engine.process();
                    }
                }
                Step::Margin(k, mm) => drag_margin(&mut engine, k, mm, id),
                Step::Nudge(..) | Step::Toggle(..) => {
                    // Line edits come from the gestures of the core (D23): as the tools make
                    // them. A node the body refuses, or a piece on a region that has one, is
                    // refused and changes nothing.
                    let edit = match *s {
                        Step::Nudge(k, du, dv) => nudge_edit(&engine, k, du, dv),
                        Step::Toggle(k) => toggle_edit(&mut engine, k),
                        _ => None,
                    };
                    if let Some(edit) = edit {
                        let gesture = GestureId(id);
                        let label = edit.label();
                        let done = engine.apply_line_edit(edit, Some(gesture), label).is_ok();
                        engine.submit(Command::EndGesture { gesture });
                        engine.process();
                        // On the table, once it is done: the same as a new engine at once,
                        // before a later step can hide a hem left behind (M2 review 2, N1).
                        if done && engine.interaction().mode == Mode::Pattern {
                            let same = same_table(&mut engine);
                            prop_assert!(same.is_ok(), "{:?}: {:?}", same, steps);
                        }
                    }
                }
            }
            events(&mut engine);
        }
        settle(&mut engine);
        let fresh = fresh_like(&engine);
        prop_assert_eq!(engine.document(), fresh.document());
        // The switch "Specchio" as the UI sees it (M3-T11).
        prop_assert_eq!(engine.lines_view().symmetry, engine.document().symmetry);
        prop_assert_eq!(fresh.lines_view().symmetry, fresh.document().symmetry);
        // The same working surface (the form, or the skin at `form = 0`) and the same skin,
        // whatever sizes and forms came before (D27).
        let (old, new) = (&engine.scene().body, &fresh.scene().body);
        prop_assert_eq!(old.on_form(), new.on_form(), "{:?}", steps);
        prop_assert!(bits(old.positions()) == bits(new.positions()), "{:?}", steps);
        prop_assert!(bits(old.normals()) == bits(new.normals()), "{:?}", steps);
        prop_assert!(old.bvh().nodes() == new.bvh().nodes(), "{:?}", steps);
        prop_assert!(bits(old.skin_positions()) == bits(new.skin_positions()), "{:?}", steps);
        prop_assert_eq!(statuses(&engine), statuses(&fresh), "{:?}", steps);
        let (old, new) = (&engine.scene().pieces, &fresh.scene().pieces);
        prop_assert!(new.mesh().is_some(), "{:?}", steps);
        let needed = !engine.document().pieces.is_empty() || engine.interaction().mode == Mode::Pieces;
        if let Some(mesh) = old.mesh() {
            // Not `assert_eq`: a mesh prints as megabytes.
            prop_assert!(Some(mesh) == new.mesh(), "{:?}", steps);
            prop_assert_eq!(old.warnings(), new.warnings(), "{:?}", steps);
            let areas = region_areas(&engine);
            prop_assert!(areas.is_empty() || areas == region_areas(&fresh), "{:?}", steps);
        } else {
            prop_assert!(!needed, "{:?}", steps);
            prop_assert_eq!(old.warnings(), &[], "{:?}", steps);
            prop_assert_eq!(old.region_areas().len(), 0, "{:?}", steps);
        }
        if needed {
            prop_assert_eq!(region_areas(&engine), region_areas(&fresh), "{:?}", steps);
        }
        // The table, once both look at it and are done: the same pieces, bit for bit.
        let (table, geometry, pdf) = pattern(&mut engine);
        let checked = check_print(&engine, &table);
        prop_assert!(checked.is_ok(), "{:?}: {:?}", checked, steps);
        let (mut fresh_table, fresh_geometry, fresh_pdf) = pattern(&mut fresh_like(&engine));
        fresh_table.revision = table.revision;
        prop_assert_eq!(table, fresh_table, "{:?}", steps);
        prop_assert!(geometry == fresh_geometry, "{:?}", steps);
        prop_assert!(pdf == fresh_pdf, "the bytes of the PDF: {:?}", steps);
        // The garment on the body, worn or not along the way: the bytes a new engine packs
        // (rule 2 of the plan M4).
        let (state, garment) = worn(&mut engine);
        let (fresh_state, fresh_garment) = worn(&mut fresh_like(&engine));
        prop_assert_eq!(state, fresh_state, "{:?}", steps);
        prop_assert!(garment == fresh_garment, "the bytes of the garment: {:?}", steps);
    }
}
