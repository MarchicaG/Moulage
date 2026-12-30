//! The line tool (T23): hover, selection, drawing a line, moving a node, as sequences of
//! `Pointer` and `Hover` commands against the engine, with the front camera of a new engine;
//! with the mirror on (M3-T15): a gesture on the right half, a stroke and a node past the
//! centre, the centre as a snap target.

#[path = "common/lines.rs"]
mod lines;

use glam::{Vec2, Vec3A};
use mou_core::{
    Anchor, Command, CurveKind, Edit, EditLabel, Engine, Event, GestureId, HoverKind, LandmarkKey,
    Mode, NodeId, PointerDevice, PointerPhase, PointerRole, RefLineKey, RejectReason,
    SelectionView, SnapKey, ViewPreset,
};

/// A new engine in the lines mode, its first update taken: the mirror is on (M3-T15).
fn lines_engine() -> Engine {
    let mut engine = Engine::new();
    engine.submit(Command::SetMode { mode: Mode::Lines });
    engine.process();
    engine.write_update_json();
    engine
}

/// [`lines_engine`] with the mirror off, one undo step: the tool of M2, whose lines go on both
/// halves and whose snap knows no centre.
fn both_halves_engine() -> Engine {
    let mut engine = lines_engine();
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

/// Position of an anchor on the current body.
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

fn pointer(engine: &mut Engine, phase: PointerPhase, at: Vec2, gesture: u32) {
    engine.submit(Command::Pointer {
        phase,
        x_px: at.x,
        y_px: at.y,
        role: PointerRole::Tool,
        device: PointerDevice::Pen,
        gesture: GestureId(gesture),
    });
}

/// Down at `from`, moves towards `to` (one per frame), no up.
fn press_and_move(engine: &mut Engine, from: Vec2, to: Vec2, gesture: u32) {
    pointer(engine, PointerPhase::Down, from, gesture);
    engine.process();
    for k in 1..=8_u8 {
        pointer(
            engine,
            PointerPhase::Move,
            from.lerp(to, f32::from(k) / 8.0),
            gesture,
        );
        engine.process();
    }
}

/// A whole drag from `from` to `to`.
fn drag(engine: &mut Engine, from: Vec2, to: Vec2, gesture: u32) {
    press_and_move(engine, from, to, gesture);
    pointer(engine, PointerPhase::Up, to, gesture);
    engine.process();
}

fn tap(engine: &mut Engine, at: Vec2, gesture: u32) {
    pointer(engine, PointerPhase::Down, at, gesture);
    pointer(engine, PointerPhase::Up, at, gesture);
    engine.process();
}

fn hover(engine: &mut Engine, at: Vec2) {
    engine.submit(Command::Hover {
        x_px: at.x,
        y_px: at.y,
        device: PointerDevice::Mouse,
    });
    engine.process();
}

/// Two points of the free torso, below the bust and away from the centre front.
fn torso(engine: &Engine) -> (Vec2, Vec2) {
    let apex = landmark_px(engine, LandmarkKey::BustApexL);
    let waist = landmark_px(engine, LandmarkKey::WaistSideL);
    let from = apex.lerp(waist, 0.35);
    (from, from + Vec2::new(-6.0, 45.0))
}

fn events(engine: &mut Engine) -> Vec<Event> {
    engine
        .write_update_json()
        .map(|json| serde_json::from_str::<mou_core::UiUpdate>(json).expect("valid update"))
        .map(|u| u.events)
        .unwrap_or_default()
}

#[test]
fn drawing_a_line_is_one_undo_step() {
    let mut engine = lines_engine();
    let (from, to) = torso(&engine);
    drag(&mut engine, from, to, 1);

    let lines = &engine.document().lines;
    assert_eq!(lines.curve_count(), 1);
    assert_eq!(lines.node_count(), 2);
    let curve = lines.curves().next().expect("one curve");
    assert_eq!(curve.kind, CurveKind::Spline, "a new line is soft (D20)");
    assert_eq!(curve.nodes.len(), 2);
    assert_eq!(engine.history().undo_steps(), 1);
    assert_eq!(engine.history().undo_label(), Some(EditLabel::DrawLine));
    assert_eq!(engine.history().open_gesture(), None);
    // The line just drawn is selected, with its length.
    assert_eq!(
        engine.interaction().selection,
        Some(SelectionView::Curve {
            id: curve.id,
            kind: CurveKind::Spline
        })
    );
    let length = engine
        .scene()
        .curves
        .get(curve.id)
        .expect("derived")
        .length_mm();
    assert!(length > 50.0, "{length}");
    // The ends are where the pointer went down and up.
    let ends = [curve.nodes[0], curve.nodes[1]].map(|id| node_px(&engine, id));
    assert!(ends[0].distance(from) < 1.0, "{ends:?} {from}");
    assert!(ends[1].distance(to) < 1.0, "{ends:?} {to}");

    let drawn = engine.document().clone();
    engine.submit(Command::Undo {});
    engine.process();
    assert!(engine.document().lines.is_empty());
    assert_eq!(
        engine.interaction().selection,
        None,
        "the selection follows"
    );
    engine.submit(Command::Redo {});
    engine.process();
    assert_eq!(*engine.document(), drawn, "same ids, same anchors");
    assert!(engine.history().verify(engine.document()));
}

#[test]
fn a_line_released_on_a_landmark_ends_on_its_anchor() {
    let mut engine = lines_engine();
    let (from, _) = torso(&engine);
    let target = landmark_px(&engine, LandmarkKey::BustApexL) + Vec2::new(3.0, -2.0);
    press_and_move(&mut engine, from, target, 1);
    assert_eq!(
        engine.interaction().snap,
        Some(SnapKey::Landmark {
            key: LandmarkKey::BustApexL
        }),
        "the chip names the landmark during the drag"
    );
    pointer(&mut engine, PointerPhase::Up, target, 1);
    engine.process();
    let lines = &engine.document().lines;
    let curve = lines.curves().next().expect("one curve");
    let end = lines.node(curve.nodes[1]).expect("the end node");
    assert_eq!(end, lines::landmark(&engine, LandmarkKey::BustApexL));
    assert_eq!(
        engine.interaction().snap,
        Some(SnapKey::Node {}),
        "the next line would start from its end"
    );
}

#[test]
fn a_line_released_on_a_reference_line_stays_on_it_at_every_size() {
    let mut engine = lines_engine();
    // A front point of the waist line, away from the centre front and the side.
    let waist = engine.scene().body.ref_line(RefLineKey::Waist).points;
    let point = *waist
        .iter()
        .filter(|p| p.z > 0.0)
        .min_by(|a, b| (a.x - 70.0).abs().total_cmp(&(b.x - 70.0).abs()))
        .expect("the waist has a front");
    let target = px_of(&engine, point) + Vec2::new(0.0, 4.0);
    let from = target + Vec2::new(10.0, -60.0);
    press_and_move(&mut engine, from, target, 1);
    assert_eq!(
        engine.interaction().snap,
        Some(SnapKey::RefLine {
            key: RefLineKey::Waist
        })
    );
    pointer(&mut engine, PointerPhase::Up, target, 1);
    engine.process();
    let lines = &engine.document().lines;
    let end = lines.node(lines.node_ids()[1]).expect("the end node");

    let distance_to_waist = |engine: &Engine| {
        let waist = engine.scene().body.ref_line(RefLineKey::Waist);
        let p = position(engine, end);
        let n = waist.points.len();
        (0..n)
            .map(|i| segment_distance(p, waist.points[i], waist.points[(i + 1) % n]))
            .fold(f32::INFINITY, f32::min)
    };
    assert!(distance_to_waist(&engine) < 0.01);
    for size in [38, 54] {
        engine.submit(Command::ApplySize {
            size,
            gesture: GestureId(100 + size),
        });
        engine.process();
        let d = distance_to_waist(&engine);
        assert!(d < 0.01, "size {size}: {d} mm off the waist line");
    }
}

fn segment_distance(p: Vec3A, a: Vec3A, b: Vec3A) -> f32 {
    let ab = b - a;
    let t = ((p - a).dot(ab) / ab.length_squared()).clamp(0.0, 1.0);
    p.distance(a + ab * t)
}

#[test]
fn a_line_released_near_its_start_is_not_drawn() {
    let mut engine = lines_engine();
    let (from, to) = torso(&engine);
    press_and_move(&mut engine, from, to, 1);
    assert_eq!(engine.document().lines.curve_count(), 1, "drawing");
    let back = from + Vec2::new(1.0, 1.0);
    pointer(&mut engine, PointerPhase::Move, back, 1);
    pointer(&mut engine, PointerPhase::Up, back, 1);
    engine.process();
    assert!(engine.document().lines.is_empty());
    assert!(!engine.history().can_undo());
    assert_eq!(engine.interaction().selection, None);
}

#[test]
fn a_stroke_without_moves_draws_a_line() {
    let mut engine = lines_engine();
    let (from, to) = torso(&engine);
    pointer(&mut engine, PointerPhase::Down, from, 1);
    pointer(&mut engine, PointerPhase::Up, to, 1);
    engine.process();
    assert_eq!(engine.document().lines.curve_count(), 1);
    assert_eq!(engine.history().undo_steps(), 1);
}

#[test]
fn moving_a_node_is_one_step_and_cancel_restores_it() {
    let mut engine = lines_engine();
    let (curve, nodes) = lines::princess(&mut engine, true);
    engine.process();
    let steps = engine.history().undo_steps();
    let node = nodes[1];
    let before = engine.document().lines.node(node).expect("the node");
    // Grabbed a little off its centre: the node keeps that offset, it does not jump.
    let grab = node_px(&engine, node) + Vec2::new(3.0, 2.0);
    let to = grab + Vec2::new(-14.0, 22.0);
    tap(&mut engine, grab, 6);
    press_and_move(&mut engine, grab, to, 7);
    assert_eq!(
        engine.interaction().selection,
        Some(SelectionView::Node { id: node })
    );
    let snapped = engine.interaction().snap;
    pointer(&mut engine, PointerPhase::Up, to, 7);
    engine.process();
    let after = engine.document().lines.node(node).expect("the node");
    assert_ne!(after, before);
    let moved_to = node_px(&engine, node);
    let expected = to - Vec2::new(3.0, 2.0);
    // On the free surface under the pointer, or within the snap radius of it.
    let within = if snapped.is_some() {
        mou_core::tool::consts::PEN.snap_px + 0.5
    } else {
        1.5
    };
    assert!(
        moved_to.distance(expected) < within,
        "{moved_to} {expected} {snapped:?}"
    );
    assert_eq!(engine.history().undo_steps(), steps + 1);
    assert_eq!(engine.history().undo_label(), Some(EditLabel::MoveNode));
    assert_eq!(
        engine.document().lines.curve(curve).expect("kept").nodes,
        &nodes[..]
    );

    engine.submit(Command::Undo {});
    engine.process();
    assert_eq!(engine.document().lines.node(node), Some(before));

    // Cancelled half way: back where it was, nothing to undo or redo.
    let doc = engine.document().clone();
    let undo_len = engine.history().undo_len();
    press_and_move(&mut engine, grab, to, 8);
    assert_ne!(engine.document().lines.node(node), Some(before));
    pointer(&mut engine, PointerPhase::Cancel, to, 8);
    engine.process();
    assert_eq!(*engine.document(), doc);
    assert_eq!(engine.history().undo_len(), undo_len);
    assert!(!engine.interaction().gesture_active);
}

/// The point of the princess line between its first two nodes, on screen.
fn princess_middle_px(engine: &Engine, curve: mou_core::CurveId) -> Vec2 {
    let points = engine
        .scene()
        .curves
        .get(curve)
        .expect("derived")
        .polyline()
        .points;
    px_of(engine, points[points.len() / 4])
}

#[test]
fn taps_select_and_deselect() {
    let mut engine = both_halves_engine();
    let (curve, nodes) = lines::princess(&mut engine, true);
    engine.process();
    let steps = engine.history().undo_steps();

    let at = node_px(&engine, nodes[0]) + Vec2::new(2.0, 0.0);
    tap(&mut engine, at, 1);
    assert_eq!(
        engine.interaction().selection,
        Some(SelectionView::Node { id: nodes[0] })
    );
    let middle = princess_middle_px(&engine, curve);
    tap(&mut engine, middle, 2);
    assert_eq!(
        engine.interaction().selection,
        Some(SelectionView::Curve {
            id: curve,
            kind: CurveKind::Spline
        })
    );
    // The free body, on the other side.
    let free = landmark_px(&engine, LandmarkKey::BustApexR)
        .lerp(landmark_px(&engine, LandmarkKey::WaistSideR), 0.4);
    tap(&mut engine, free, 3);
    assert_eq!(engine.interaction().selection, None);
    // A tap that moves within the drag radius is still a tap.
    pointer(&mut engine, PointerPhase::Down, middle, 4);
    pointer(
        &mut engine,
        PointerPhase::Move,
        middle + Vec2::new(2.0, 1.0),
        4,
    );
    pointer(&mut engine, PointerPhase::Up, middle, 4);
    engine.process();
    assert!(engine.interaction().selection.is_some());
    tap(&mut engine, Vec2::new(5.0, 5.0), 5);
    assert_eq!(engine.interaction().selection, None, "the background too");
    assert_eq!(engine.history().undo_steps(), steps, "taps change nothing");
}

#[test]
fn a_drag_from_the_background_orbits() {
    let mut engine = lines_engine();
    lines::princess(&mut engine, true);
    engine.process();
    let doc = engine.document().clone();
    let camera = *engine.camera();
    drag(
        &mut engine,
        Vec2::new(20.0, 300.0),
        Vec2::new(120.0, 320.0),
        1,
    );
    assert_ne!(*engine.camera(), camera);
    assert_eq!(*engine.document(), doc);
    assert_eq!(engine.history().open_gesture(), None);
}

#[test]
fn hover_reports_what_is_under_the_pointer() {
    let mut engine = both_halves_engine();
    let (curve, nodes) = lines::princess(&mut engine, true);
    engine.process();
    let draw = engine.scene().draw.revision();

    let at = node_px(&engine, nodes[2]);
    hover(&mut engine, at);
    assert_eq!(engine.interaction().hover, HoverKind::Node);
    assert_ne!(engine.scene().draw.revision(), draw, "highlighted");
    let at = princess_middle_px(&engine, curve);
    hover(&mut engine, at);
    assert_eq!(engine.interaction().hover, HoverKind::Curve);
    let (free, _) = torso(&engine);
    let free = free + Vec2::new(-40.0, 0.0);
    hover(&mut engine, free);
    assert_eq!(engine.interaction().hover, HoverKind::Body);
    hover(&mut engine, Vec2::new(5.0, 5.0));
    assert_eq!(engine.interaction().hover, HoverKind::Background);
    assert_eq!(engine.interaction().snap, None);

    // 5 px from a landmark the mouse is still on the line through it ...
    let neck = landmark_px(&engine, LandmarkKey::NeckFront);
    hover(&mut engine, neck + Vec2::new(4.0, 3.0));
    assert_eq!(
        engine.interaction().snap,
        Some(SnapKey::RefLine {
            key: RefLineKey::NeckBase
        })
    );
    // ... on it the chip names the landmark, and the mark is drawn.
    let near = neck + Vec2::new(2.0, 2.0);
    hover(&mut engine, near);
    assert_eq!(engine.interaction().hover, HoverKind::Body);
    assert_eq!(
        engine.interaction().snap,
        Some(SnapKey::Landmark {
            key: LandmarkKey::NeckFront
        })
    );
    // The same place again: nothing changes, nothing is redrawn.
    let draw = engine.scene().draw.revision();
    hover(&mut engine, near);
    assert_eq!(engine.scene().draw.revision(), draw);
    assert!(engine.write_update_json().is_some());
    hover(&mut engine, near);
    assert!(engine.write_update_json().is_none(), "nothing to send");

    engine.submit(Command::HoverEnd {});
    engine.process();
    assert_eq!(engine.interaction().hover, HoverKind::None);
    assert_eq!(engine.interaction().snap, None);

    // From the back the front node is hidden: the pointer is on the body.
    let node = node_px(&engine, nodes[2]);
    engine.submit(Command::CameraView {
        view: ViewPreset::Back,
    });
    engine.process();
    let hidden = px_of(
        &engine,
        position(
            &engine,
            engine.document().lines.node(nodes[2]).expect("node"),
        ),
    );
    hover(&mut engine, hidden);
    assert_ne!(
        engine.interaction().hover,
        HoverKind::Node,
        "{node} {hidden}"
    );

    // In the body mode nothing hovers.
    engine.submit(Command::SetMode { mode: Mode::Body });
    hover(&mut engine, node);
    assert_eq!(engine.interaction().hover, HoverKind::None);
}

#[test]
fn the_kind_of_the_selected_curve_comes_from_the_ui() {
    let mut engine = lines_engine();
    let (curve, _) = lines::princess(&mut engine, true);
    engine.process();
    let at = princess_middle_px(&engine, curve);
    tap(&mut engine, at, 1);
    let steps = engine.history().undo_steps();
    engine.submit(Command::Edit {
        edit: Edit::SetCurveKind {
            id: curve,
            kind: CurveKind::Geodesic,
        },
        gesture: Some(GestureId(2)),
    });
    engine.process();
    assert!(events(&mut engine).is_empty(), "accepted");
    assert_eq!(
        engine.document().lines.curve(curve).expect("curve").kind,
        CurveKind::Geodesic
    );
    assert_eq!(
        engine.interaction().selection,
        Some(SelectionView::Curve {
            id: curve,
            kind: CurveKind::Geodesic
        })
    );
    assert_eq!(engine.history().undo_steps(), steps + 1);
    assert_eq!(engine.history().undo_label(), Some(EditLabel::SetLineKind));
    assert_eq!(
        engine.history().open_gesture(),
        None,
        "a tap closes its step"
    );
    engine.submit(Command::Undo {});
    engine.process();
    assert_eq!(
        engine.interaction().selection,
        Some(SelectionView::Curve {
            id: curve,
            kind: CurveKind::Spline
        })
    );
}

#[test]
fn a_failed_edit_reverts_the_gesture_and_says_so() {
    let mut engine = lines_engine();
    let (from, to) = torso(&engine);
    press_and_move(&mut engine, from, to, 1);
    events(&mut engine);
    // The line goes behind the tool's back, in its gesture (an undo cannot do it: it is
    // ignored during the drag); the next move cannot apply.
    let curve = engine.document().lines.curves().next().expect("the line");
    let (id, end) = (curve.id, curve.nodes[1]);
    for edit in [Edit::RemoveCurve { id }, Edit::RemoveNode { id: end }] {
        engine
            .apply_line_edit(edit, Some(GestureId(1)), EditLabel::DrawLine)
            .expect("a valid edit");
    }
    pointer(
        &mut engine,
        PointerPhase::Move,
        to + Vec2::new(10.0, 10.0),
        1,
    );
    engine.process();
    let sent = events(&mut engine);
    assert!(
        sent.iter().any(|e| matches!(
            e,
            Event::CommandRejected {
                reason: RejectReason::UnknownId,
                ..
            }
        )),
        "{sent:?}"
    );
    assert!(engine.document().lines.is_empty());
    // The rest of the gesture does nothing.
    pointer(
        &mut engine,
        PointerPhase::Move,
        to + Vec2::new(20.0, 10.0),
        1,
    );
    pointer(&mut engine, PointerPhase::Up, to + Vec2::new(20.0, 10.0), 1);
    engine.process();
    assert!(engine.document().lines.is_empty());
    assert!(engine.history().verify(engine.document()));
}

#[test]
fn touch_uses_larger_radii() {
    let mut engine = lines_engine();
    let (_, nodes) = lines::princess(&mut engine, true);
    engine.process();
    // Over the shoulder line the node is on, not along it: that is nearer than the node there.
    let off = node_px(&engine, nodes[0]) - Vec2::new(0.0, 16.0);
    hover(&mut engine, off);
    assert_ne!(
        engine.interaction().hover,
        HoverKind::Node,
        "too far for a mouse"
    );
    for (phase, gesture) in [(PointerPhase::Down, 1), (PointerPhase::Up, 1)] {
        engine.submit(Command::Pointer {
            phase,
            x_px: off.x,
            y_px: off.y,
            role: PointerRole::Tool,
            device: PointerDevice::Touch,
            gesture: GestureId(gesture),
        });
    }
    engine.process();
    assert_eq!(
        engine.interaction().selection,
        Some(SelectionView::Node { id: nodes[0] })
    );
    assert_eq!(
        engine.interaction().hover,
        HoverKind::None,
        "a finger leaves"
    );
}

// ---------------------------------------------------------------------------------------------
// Buttons during a gesture (review M1-1, M2)

/// Every command that would move the history or the mode under the pointer, as a finger on
/// the buttons sends them while the pen draws.
fn buttons(engine: &mut Engine, gesture: u32) {
    for cmd in [
        Command::ApplySize {
            size: 50,
            gesture: GestureId(gesture),
        },
        Command::Undo {},
        Command::Redo {},
        Command::Edit {
            edit: Edit::SetMeasurement {
                key: mou_core::Measurement::Waist,
                value_mm: 800.0,
            },
            gesture: Some(GestureId(gesture + 1)),
        },
        Command::Edit {
            edit: Edit::SetCurveKind {
                id: mou_core::CurveId(0),
                kind: CurveKind::Geodesic,
            },
            gesture: Some(GestureId(gesture + 2)),
        },
        Command::SetMode { mode: Mode::Body },
    ] {
        engine.submit(cmd);
        engine.process();
    }
}

#[test]
fn a_size_tapped_while_drawing_is_ignored() {
    let mut engine = lines_engine();
    let empty = engine.document().clone();
    let (from, to) = torso(&engine);
    press_and_move(&mut engine, from, from.lerp(to, 0.5), 1);
    assert_eq!(engine.document().lines.curve_count(), 1, "drawing");
    let drawing = engine.document().clone();
    buttons(&mut engine, 50);
    assert_eq!(*engine.document(), drawing, "nothing moved under the pen");
    assert_eq!(engine.interaction().mode, Mode::Lines);
    assert_eq!(engine.history().open_gesture(), Some(GestureId(1)));
    for k in 5..=8_u8 {
        pointer(
            &mut engine,
            PointerPhase::Move,
            from.lerp(to, f32::from(k) / 8.0),
            1,
        );
        engine.process();
    }
    // `cancel` reverts the whole gesture.
    pointer(&mut engine, PointerPhase::Cancel, to, 1);
    engine.process();
    assert_eq!(*engine.document(), empty);
    assert!(!engine.history().can_undo());
    assert!(events(&mut engine).is_empty(), "no toast");

    // The same with an `up`: one undo step, and one undo removes the line.
    press_and_move(&mut engine, from, from.lerp(to, 0.5), 2);
    buttons(&mut engine, 60);
    pointer(&mut engine, PointerPhase::Up, to, 2);
    engine.process();
    assert_eq!(engine.history().undo_steps(), 1);
    assert_eq!(engine.history().undo_label(), Some(EditLabel::DrawLine));
    // Once the pen is up, the buttons work again.
    engine.submit(Command::Undo {});
    engine.process();
    assert_eq!(*engine.document(), empty);
    assert!(engine.history().verify(engine.document()));
}

#[test]
fn an_undo_tapped_while_drawing_keeps_the_line() {
    let mut engine = lines_engine();
    let (from, to) = torso(&engine);
    press_and_move(&mut engine, from, from.lerp(to, 0.5), 1);
    engine.submit(Command::Undo {});
    engine.process();
    assert_eq!(engine.document().lines.curve_count(), 1, "still drawing");
    pointer(&mut engine, PointerPhase::Move, to, 1);
    pointer(&mut engine, PointerPhase::Up, to, 1);
    engine.process();
    assert!(
        !events(&mut engine)
            .iter()
            .any(|e| matches!(e, Event::CommandRejected { .. })),
        "no unknownId toast"
    );
    assert_eq!(engine.document().lines.curve_count(), 1);
    assert_eq!(engine.history().undo_steps(), 1);
    engine.submit(Command::Undo {});
    engine.process();
    assert!(engine.document().lines.is_empty());
}

#[test]
fn buttons_work_while_orbiting() {
    let mut engine = lines_engine();
    engine.submit(Command::ApplySize {
        size: 50,
        gesture: GestureId(9),
    });
    engine.process();
    assert_eq!(engine.history().undo_steps(), 1);
    // A drag from the background orbits: the tool is passive, Undo goes through.
    let corner = Vec2::new(5.0, 5.0);
    pointer(&mut engine, PointerPhase::Down, corner, 1);
    pointer(
        &mut engine,
        PointerPhase::Move,
        corner + Vec2::new(40.0, 0.0),
        1,
    );
    engine.process();
    engine.submit(Command::Undo {});
    engine.process();
    assert_eq!(engine.history().undo_steps(), 0);
    pointer(
        &mut engine,
        PointerPhase::Up,
        corner + Vec2::new(40.0, 0.0),
        1,
    );
    engine.process();
}

// ---------------------------------------------------------------------------------------------
// A `down` without an `up` (review M1-1, m7)

#[test]
fn a_new_down_cancels_a_line_too_short_to_keep() {
    let mut engine = lines_engine();
    let (from, to) = torso(&engine);
    // Past the drag radius, so the line exists, then back to the start; the `up` is lost.
    press_and_move(&mut engine, from, to, 1);
    pointer(
        &mut engine,
        PointerPhase::Move,
        from + Vec2::new(1.0, 1.0),
        1,
    );
    engine.process();
    assert_eq!(engine.document().lines.curve_count(), 1, "drawing");
    pointer(&mut engine, PointerPhase::Down, to, 2);
    pointer(&mut engine, PointerPhase::Up, to, 2);
    engine.process();
    assert!(engine.document().lines.is_empty());
    assert!(!engine.history().can_undo());
    assert_eq!(engine.interaction().selection, None);

    // A line drawn to its length is kept, one step.
    press_and_move(&mut engine, from, to, 3);
    pointer(
        &mut engine,
        PointerPhase::Down,
        to + Vec2::new(30.0, 0.0),
        4,
    );
    pointer(&mut engine, PointerPhase::Up, to + Vec2::new(30.0, 0.0), 4);
    engine.process();
    assert_eq!(engine.document().lines.curve_count(), 1);
    assert_eq!(engine.history().undo_steps(), 1);
    assert!(engine.history().verify(engine.document()));
}

/// Review M1-1, m5: an undo that takes the selected line away, then a delete in the same
/// frame, before `update_graph` refreshes the selection.
#[test]
fn a_delete_after_an_undo_in_the_same_frame_sees_the_selection_gone() {
    let mut engine = lines_engine();
    let (from, to) = torso(&engine);
    drag(&mut engine, from, to, 1);
    assert!(engine.interaction().selection.is_some());
    events(&mut engine);
    engine.submit(Command::Undo {});
    engine.submit(Command::DeleteSelection {
        gesture: GestureId(2),
    });
    engine.process();
    assert_eq!(events(&mut engine), []);
    assert!(engine.document().lines.is_empty());
    assert!(engine.history().can_redo());
    assert_eq!(engine.interaction().selection, None);
}

/// The visible point of the front waist line `d` px from the left side point of the waist
/// on screen, walking towards the centre front and past it.
fn waist_from_side(engine: &Engine, d: f32) -> Vec2 {
    let side = landmark_px(engine, LandmarkKey::WaistSideL);
    let front: Vec<Vec2> = engine
        .scene()
        .body
        .ref_line(RefLineKey::Waist)
        .points
        .iter()
        .filter(|p| p.z > 40.0)
        .map(|&p| px_of(engine, p))
        .collect();
    // From the left side towards the right one.
    let mut points = front;
    points.sort_by(|a, b| b.x.total_cmp(&a.x));
    for w in points.windows(2) {
        if w[1].distance(side) >= d {
            let (a, b) = (w[0].distance(side), w[1].distance(side));
            return w[0].lerp(w[1], ((d - a) / (b - a)).clamp(0.0, 1.0));
        }
    }
    panic!("the waist line is shorter than {d} px on screen")
}

fn hover_with(engine: &mut Engine, at: Vec2, device: PointerDevice) -> Option<SnapKey> {
    engine.submit(Command::Hover {
        x_px: at.x,
        y_px: at.y,
        device,
    });
    engine.process();
    engine.interaction().snap
}

/// Decision "Aggancio a corpo intero": with the whole body in view the side point of the
/// waist is a few px from where a princess line meets the waist; along the waist line the
/// snap stays on the line, and goes to the landmark only when the pointer is on it.
#[test]
fn at_full_body_the_waist_line_wins_until_the_pointer_is_on_the_side_point() {
    let mut engine = both_halves_engine();
    let side = landmark_px(&engine, LandmarkKey::WaistSideL);
    let waist = Some(SnapKey::RefLine {
        key: RefLineKey::Waist,
    });
    let on_side = Some(SnapKey::Landmark {
        key: LandmarkKey::WaistSideL,
    });
    for device in [
        PointerDevice::Mouse,
        PointerDevice::Pen,
        PointerDevice::Touch,
    ] {
        for d in [10.0, 20.0, 30.0] {
            let at = waist_from_side(&engine, d);
            assert_eq!(
                hover_with(&mut engine, at, device),
                waist,
                "{device:?}, {d} px"
            );
        }
        // 40 px from the side is the centre front, about 1.5 px from its own landmark.
        let at = waist_from_side(&engine, 40.0);
        assert_eq!(
            hover_with(&mut engine, at, device),
            Some(SnapKey::Landmark {
                key: LandmarkKey::WaistFront
            }),
            "{device:?}, 40 px"
        );
        assert_eq!(hover_with(&mut engine, side, device), on_side, "{device:?}");
        let near = side + Vec2::new(-2.0, 1.0);
        assert_eq!(hover_with(&mut engine, near, device), on_side, "{device:?}");
    }

    // A pen stroke released on the line 10 px from the side point ends on the waist line.
    let (from, _) = torso(&engine);
    let to = waist_from_side(&engine, 10.0);
    press_and_move(&mut engine, from, to, 1);
    assert_eq!(engine.interaction().snap, waist, "the chip during the drag");
    pointer(&mut engine, PointerPhase::Up, to, 1);
    engine.process();
    let lines = &engine.document().lines;
    let curve = lines.curves().next().expect("one curve");
    let end = position(&engine, lines.node(curve.nodes[1]).expect("the end node"));
    let body = &engine.scene().body;
    let off_side = end.distance(body.landmark(LandmarkKey::WaistSideL));
    assert!(off_side > 20.0, "{off_side} mm from the side point");
    let line = body.ref_line(RefLineKey::Waist).points;
    let off_line = (0..line.len())
        .map(|i| {
            let (a, b) = (line[i], line[(i + 1) % line.len()]);
            let t = ((end - a).dot(b - a) / (b - a).length_squared().max(f32::MIN_POSITIVE))
                .clamp(0.0, 1.0);
            end.distance(a + (b - a) * t)
        })
        .fold(f32::INFINITY, f32::min);
    assert!(off_line < 0.5, "{off_line} mm from the waist line");
}

// ---------------------------------------------------------------------------------------------
// The mirror (M3-T15)

/// A new engine in the lines mode with the mirror on, at size 38 (whose body is its own mirror
/// image to the bit), seen from the front on a canvas 1024 px wide, zoomed on the centre front
/// to about 2 px per mm: a pixel and its mirror
/// image `1024 - x` cast rays that are each other's reflection to the bit.
fn mirror_engine() -> Engine {
    let mut engine = Engine::new();
    assert!(
        engine.document().symmetry,
        "a new project has the mirror on"
    );
    engine.submit(Command::SetMode { mode: Mode::Lines });
    engine.set_viewport(1024.0, 768.0, 1.0);
    engine.submit(Command::ApplySize {
        size: 38,
        gesture: GestureId(900),
    });
    engine.submit(Command::CameraView {
        view: ViewPreset::Front,
    });
    engine.process();
    // Zoomed on the centre: the camera stays on the plane.
    let apex = landmark_px(&engine, LandmarkKey::BustApexL);
    engine.submit(Command::CameraZoom {
        factor: 3.5,
        x_px: 512.0,
        y_px: apex.y,
    });
    engine.process();
    engine.write_update_json();
    assert_eq!(engine.camera().eye().x, 0.0, "a camera on the plane");
    engine
}

/// The mirror image of `p` on the canvas of [`mirror_engine`].
fn mirrored(engine: &Engine, p: Vec2) -> Vec2 {
    Vec2::new(engine.viewport().size_css().x - p.x, p.y)
}

/// The half of the body the anchor `at` is on; `None` on the middle line.
fn side(engine: &Engine, at: Anchor) -> Option<mou_mesh::body::Side> {
    let scene = engine.scene();
    let p = scene.body.surface_point(at).expect("on the body");
    scene.mirror.side_of(scene.body.topology(), p)
}

/// The snap chip of the centre front.
const CENTRE_FRONT: Option<SnapKey> = Some(SnapKey::RefLine {
    key: RefLineKey::CenterFront,
});

/// The gestures of [`with_the_mirror_a_gesture_on_the_right_is_the_same_on_the_left`], on the
/// left half, or their mirror images on the right: a line on the free body; a line from a
/// landmark to the centre front; the end of the first line moved; a bend of the second.
fn mirror_gestures(engine: &mut Engine, right: bool) {
    let flip = |engine: &Engine, p: Vec2| if right { mirrored(engine, p) } else { p };
    let (from, to) = torso(engine);
    let (from, to) = (flip(engine, from), flip(engine, to));
    drag(engine, from, to, 1);
    let side = flip(engine, landmark_px(engine, LandmarkKey::WaistSideL));
    let front = landmark_px(engine, LandmarkKey::WaistFront);
    // Above the waist landmark of the centre, on the centre line.
    let centre = Vec2::new(front.x + if right { -2.0 } else { 2.0 }, front.y - 30.0);
    press_and_move(engine, side, centre, 2);
    assert_eq!(engine.interaction().snap, CENTRE_FRONT, "right: {right}");
    pointer(engine, PointerPhase::Up, centre, 2);
    engine.process();
    let end = engine.document().lines.node_ids()[1];
    let at = node_px(engine, end);
    let at = flip(engine, at);
    tap(engine, at, 30);
    drag(
        engine,
        at,
        at + Vec2::new(if right { -12.0 } else { 12.0 }, 8.0),
        3,
    );
    let bend = flip(engine, side).lerp(flip(engine, centre), 0.5);
    let bend = flip(engine, bend);
    tap(engine, bend, 40);
    drag(engine, bend, bend + Vec2::new(0.0, 15.0), 4);
}

/// With the mirror on a gesture on the right half edits the left half, and gives the document
/// the same gesture gives on the left, to the bit; every node is on the left half or on the
/// centre (M3-T15).
#[test]
fn with_the_mirror_a_gesture_on_the_right_is_the_same_on_the_left() {
    let mut left = mirror_engine();
    let (from, _) = torso(&left);
    let viewport = left.viewport().size_css();
    let ray = |engine: &Engine, p| engine.camera().pixel_ray(p, viewport);
    let (a, b) = (ray(&left, from), ray(&left, mirrored(&left, from)));
    assert_eq!(
        a.dir.x.to_bits(),
        (-b.dir.x).to_bits(),
        "rays reflected to the bit"
    );
    assert_eq!(a.dir.y.to_bits(), b.dir.y.to_bits());

    mirror_gestures(&mut left, false);
    let mut right = mirror_engine();
    mirror_gestures(&mut right, true);
    let doc = left.document();
    assert_eq!(doc.lines.curve_count(), 2);
    assert!(doc.lines.node_count() >= 4);
    assert_eq!(right.document(), doc);
    assert_eq!(right.history().undo_steps(), left.history().undo_steps());
    let lines = &doc.lines;
    let mut on_centre = 0;
    for &at in lines.node_anchors() {
        match side(&left, at) {
            None => on_centre += 1,
            Some(side) => assert_eq!(side, mou_mesh::body::Side::Left),
        }
    }
    assert_eq!(on_centre, 1, "the end of the second line");
}

/// A stroke from the left half past the centre stops on the centre, to the bit: its end is a
/// vertex of the middle line or inside one of its edges, and the chip says "Centro davanti"
/// while the pen is past it (M3-T15).
#[test]
fn a_stroke_past_the_centre_stops_on_the_centre() {
    let mut engine = mirror_engine();
    let (from, _) = torso(&engine);
    let past = mirrored(&engine, from) + Vec2::new(20.0, 20.0);
    press_and_move(&mut engine, from, past, 1);
    assert_eq!(engine.interaction().snap, CENTRE_FRONT);
    pointer(&mut engine, PointerPhase::Up, past, 1);
    engine.process();
    let lines = &engine.document().lines;
    let curve = lines.curves().next().expect("one line");
    let start = lines.node(curve.nodes[0]).expect("the start");
    let end = lines.node(curve.nodes[1]).expect("the end");
    assert_eq!(side(&engine, start), Some(mou_mesh::body::Side::Left));
    assert_eq!(side(&engine, end), None, "on the centre");
    // At the height where the stroke crossed it, not anywhere on the centre.
    let crossing = from.lerp(past, 0.5);
    let gap = node_px(&engine, curve.nodes[1]).distance(Vec2::new(512.0, crossing.y));
    assert!(gap < 60.0, "{gap} px from where the stroke crossed");
    // The size of `mirror_engine`, the line.
    assert_eq!(engine.history().undo_steps(), 2);
}

/// A node dragged from the left half past the centre stays on the centre; dragged back it
/// leaves it (M3-T15).
#[test]
fn a_node_dragged_past_the_centre_stays_on_it() {
    let mut engine = mirror_engine();
    let (from, to) = torso(&engine);
    drag(&mut engine, from, to, 1);
    let end = engine.document().lines.node_ids()[1];
    let at = node_px(&engine, end);
    let past = mirrored(&engine, at) + Vec2::new(30.0, 0.0);
    tap(&mut engine, at, 20);
    press_and_move(&mut engine, at, past, 2);
    let anchor = engine.document().lines.node(end).expect("the node");
    assert_eq!(side(&engine, anchor), None, "on the centre while past it");
    pointer(&mut engine, PointerPhase::Move, at, 2);
    pointer(&mut engine, PointerPhase::Up, at, 2);
    engine.process();
    let anchor = engine.document().lines.node(end).expect("the node");
    assert_eq!(side(&engine, anchor), Some(mou_mesh::body::Side::Left));
    // The size of `mirror_engine`, the line, the move.
    assert_eq!(engine.history().undo_steps(), 3);
}

/// Hovering near the centre on either half snaps to it within the snap radius, before the
/// lines that cross it (M3-T15).
#[test]
fn the_centre_is_a_snap_target_with_the_mirror_on() {
    let mut engine = mirror_engine();
    let apex = landmark_px(&engine, LandmarkKey::BustApexL);
    let front = landmark_px(&engine, LandmarkKey::WaistFront);
    // Between the bust and the waist, a few px off the centre, on both halves.
    let y = f32::midpoint(apex.y, front.y);
    for dx in [-6.0, -3.0, 3.0, 6.0] {
        let at = Vec2::new(512.0 + dx, y);
        assert_eq!(
            hover_with(&mut engine, at, PointerDevice::Pen),
            CENTRE_FRONT,
            "{dx}"
        );
    }
    // Far from it: not the centre.
    let far = Vec2::new(512.0 + 40.0, y);
    assert_ne!(
        hover_with(&mut engine, far, PointerDevice::Pen),
        CENTRE_FRONT
    );
    // Nearer to the waist line than to the centre, off the landmark of the waist: the centre
    // wins with the mirror on, the waist line with it off.
    let at = Vec2::new(512.0 + 7.0, front.y - 1.0);
    assert!(at.distance(front) > 5.0, "off the landmark");
    assert_eq!(
        hover_with(&mut engine, at, PointerDevice::Pen),
        CENTRE_FRONT
    );
    engine.submit(Command::Edit {
        edit: Edit::SetSymmetry { on: false },
        gesture: None,
    });
    engine.process();
    assert_eq!(
        hover_with(&mut engine, at, PointerDevice::Pen),
        Some(SnapKey::RefLine {
            key: RefLineKey::Waist
        })
    );
}

/// A stroke that starts on the centre (a hair to its right) takes the half it goes to: drawn
/// to the right, its end is the mirror image of the pointer on the left, not stuck on the
/// centre; drawn to the left, the same end (M3-T15).
#[test]
fn a_stroke_from_the_centre_takes_the_half_it_goes_to() {
    let mut ends = Vec::new();
    for right in [true, false] {
        let mut engine = mirror_engine();
        let front = landmark_px(&engine, LandmarkKey::WaistFront);
        let (from, _) = torso(&engine);
        let to = if right { mirrored(&engine, from) } else { from };
        // On the right of the centre by a pixel: the face under the pen is of the right half.
        let start = front + Vec2::new(-1.0, -40.0);
        drag(&mut engine, start, to, 1);
        let lines = &engine.document().lines;
        let curve = lines.curves().next().expect("one line");
        let end = lines.node(curve.nodes[1]).expect("the end");
        assert_eq!(
            side(&engine, end),
            Some(mou_mesh::body::Side::Left),
            "right: {right}"
        );
        ends.push(end);
    }
    assert_eq!(ends[0], ends[1], "the same end from either half");
}
