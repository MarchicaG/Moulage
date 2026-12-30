//! The tool of the table (M2-T24): margins and hems dragged on the table of the skirt, as
//! sequences of `PatternPointer` commands against the engine. Every drag: the value the
//! pointer asks for, in steps, one undo step (or none for a drag back to the start), a redo
//! that gives the same document, `History::verify`; a cancel or a refused undo in the middle;
//! a gesture of the table that waits for one of the body and the other way round; the
//! values on the table.

#![allow(clippy::float_cmp, reason = "the values are whole steps of mm, exact")]

use glam::{DVec2, Vec2, Vec3A};
use mou_core::{
    Command, Copies, CurveId, DEFAULT_ALLOWANCE_MM, Document, EdgeKey, Edit, EditLabel, Engine,
    Event, GestureId, Mode, NodeId, PatternEdgeKind, PatternTarget, PatternView, PieceId,
    PointerDevice, PointerPhase, PointerRole, RejectReason, SelectionView,
};

const SKIRT: &str = include_str!("../../../tests/golden/gonna/project.json");

/// A new engine with the skirt on the table, settled, its updates taken. The skirt as traced,
/// without the hem and the margins of its document (the garment of the cloth test, M2
/// review): every drag starts from the defaults.
fn skirt() -> Engine {
    let mut doc: serde_json::Value = serde_json::from_str(SKIRT).expect("the skirt");
    let edges = doc
        .as_object_mut()
        .and_then(|d| d.remove("edges"))
        .expect("the skirt has its edges");
    assert!(edges.get("drops").is_some(), "{edges}");
    let mut engine = Engine::new();
    engine.submit(Command::LoadDocument {
        json: doc.to_string(),
    });
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    settle(&mut engine);
    assert!(
        !table(&engine).pieces.is_empty(),
        "the skirt is on the table"
    );
    engine
}

fn settle(engine: &mut Engine) {
    assert!(
        engine.settle() < mou_core::SETTLE_MAX_UPDATES,
        "the pattern never settles"
    );
    events(engine);
}

fn table(engine: &Engine) -> &PatternView {
    engine.scene().pattern.view()
}

fn events(engine: &mut Engine) -> Vec<Event> {
    engine
        .write_update_json()
        .map(|json| serde_json::from_str::<mou_core::UiUpdate>(json).expect("valid update"))
        .map(|u| u.events)
        .unwrap_or_default()
}

fn table_pointer(
    engine: &mut Engine,
    phase: PointerPhase,
    at: DVec2,
    target: PatternTarget,
    g: u32,
) {
    #[allow(clippy::cast_possible_truncation)]
    let at_mm = [at.x as f32, at.y as f32];
    engine.submit(Command::PatternPointer {
        phase,
        gesture: GestureId(g),
        at_mm,
        target,
    });
    engine.process();
}

/// The `k`-th stretch of the table that is not a dart and has `kind`, if given: its piece,
/// its line, a point in the middle of it on the table and the outward normal there.
fn stretch(engine: &Engine, kind: PatternEdgeKind, k: usize) -> (EdgeKey, DVec2, DVec2) {
    stretch_where(engine, |e| e.kind == kind, k)
}

/// The `k`-th hem on the table (`PatternEdgeView::hem`).
fn hem(engine: &Engine, k: usize) -> (EdgeKey, DVec2, DVec2) {
    stretch_where(engine, |e| e.hem, k)
}

fn stretch_where(
    engine: &Engine,
    pick: impl Fn(&mou_core::PatternEdgeView) -> bool,
    k: usize,
) -> (EdgeKey, DVec2, DVec2) {
    let view = table(engine);
    let geometry = engine.pattern_geometry();
    let (piece, edge) = view
        .pieces
        .iter()
        .flat_map(|p| p.edges.iter().map(move |e| (p, e)))
        .filter(|(_, e)| pick(e))
        .nth(k)
        .expect("such a stretch on the table");
    let point = |i: u32| {
        let i = 2 * i as usize;
        DVec2::new(
            f64::from(piece.at_mm[0] + geometry[i]),
            f64::from(piece.at_mm[1] + geometry[i + 1]),
        )
    };
    let mid = edge.span.offset + (edge.span.count - 1) / 2;
    let (a, b) = (point(mid), point(mid + 1));
    let d = (b - a).normalize();
    // Outside is on the left of the outline in the orientation of `orient2d` (y up), that
    // is (-dy, dx).
    let normal = DVec2::new(-d.y, d.x);
    let key = EdgeKey {
        piece: piece.id,
        curve: edge.curve,
    };
    (key, (a + b) / 2.0, normal)
}

fn margin(edge: EdgeKey) -> PatternTarget {
    PatternTarget::Margin {
        piece: edge.piece,
        curve: edge.curve,
    }
}

fn edge_target(edge: EdgeKey) -> PatternTarget {
    PatternTarget::Edge {
        piece: edge.piece,
        curve: edge.curve,
    }
}

/// The allowances the table shows for `edge`, one per stretch.
fn shown_allowances(engine: &Engine, edge: EdgeKey) -> Vec<f64> {
    let piece = table(engine)
        .pieces
        .iter()
        .find(|p| p.id == edge.piece)
        .expect("on the table");
    piece
        .edges
        .iter()
        .filter(|e| e.curve == edge.curve && e.kind != PatternEdgeKind::Dart)
        .map(|e| e.allowance_mm)
        .collect()
}

/// After an effective gesture: one more undo step labelled `label`, undo gives `before`
/// back, redo gives `after`, and the history checks itself.
fn one_step(engine: &mut Engine, before: &Document, steps: usize, label: EditLabel) {
    let after = engine.document().clone();
    assert_ne!(&after, before);
    assert_eq!(engine.history().undo_steps(), steps + 1);
    assert_eq!(engine.history().undo_label(), Some(label));
    engine.submit(Command::Undo {});
    engine.process();
    assert_eq!(engine.document(), before);
    engine.submit(Command::Redo {});
    engine.process();
    assert_eq!(engine.document(), &after);
    assert!(engine.history().verify(engine.document()));
}

#[test]
fn dragging_a_margin_sets_the_allowance_in_steps_of_one_mm() {
    let mut engine = skirt();
    let (edge, at, out) = stretch(&engine, PatternEdgeKind::Seam, 0);
    let before = engine.document().clone();
    let steps = engine.history().undo_steps();
    assert_eq!(
        engine.document().edges.allowance(edge),
        DEFAULT_ALLOWANCE_MM
    );

    // Grabbed 5 mm out, in the band of 10 mm: no jump.
    table_pointer(
        &mut engine,
        PointerPhase::Down,
        at + 5.0 * out,
        margin(edge),
        1,
    );
    assert_eq!(
        engine.interaction().selection,
        Some(SelectionView::Edge {
            piece: edge.piece,
            curve: edge.curve
        })
    );
    assert!(engine.interaction().gesture_active);
    table_pointer(
        &mut engine,
        PointerPhase::Move,
        at + 5.3 * out,
        margin(edge),
        1,
    );
    assert_eq!(engine.document(), &before, "within half a step");
    table_pointer(
        &mut engine,
        PointerPhase::Move,
        at + 11.2 * out,
        margin(edge),
        1,
    );
    assert_eq!(engine.document().edges.allowance(edge), 16.0);
    // The table shows it at once, on every stretch of the edge.
    let shown = shown_allowances(&engine, edge);
    assert!(
        !shown.is_empty() && shown.iter().all(|&mm| mm == 16.0),
        "{shown:?}"
    );
    table_pointer(
        &mut engine,
        PointerPhase::Move,
        at - 30.0 * out,
        margin(edge),
        1,
    );
    assert_eq!(engine.document().edges.allowance(edge), 0.0, "clamped at 0");
    table_pointer(
        &mut engine,
        PointerPhase::Move,
        at + 400.0 * out,
        margin(edge),
        1,
    );
    assert_eq!(
        engine.document().edges.allowance(edge),
        50.0,
        "clamped at 50"
    );
    table_pointer(
        &mut engine,
        PointerPhase::Up,
        at + 9.0 * out,
        margin(edge),
        1,
    );
    assert_eq!(engine.document().edges.allowance(edge), 14.0);
    assert!(!engine.interaction().gesture_active);
    one_step(&mut engine, &before, steps, EditLabel::SetAllowance);
    assert_eq!(events(&mut engine), []);

    // A drag back to where it started leaves no step.
    let steps = engine.history().undo_steps();
    let with = engine.document().clone();
    table_pointer(
        &mut engine,
        PointerPhase::Down,
        at + 2.0 * out,
        margin(edge),
        2,
    );
    table_pointer(
        &mut engine,
        PointerPhase::Move,
        at + 20.0 * out,
        margin(edge),
        2,
    );
    table_pointer(
        &mut engine,
        PointerPhase::Up,
        at + 2.0 * out,
        margin(edge),
        2,
    );
    assert_eq!(engine.document(), &with);
    assert_eq!(engine.history().undo_steps(), steps);
}

#[test]
fn dragging_a_free_edge_down_drops_the_hem_of_its_line() {
    let mut engine = skirt();
    let (edge, at, _) = hem(&engine, 0);
    let curve = edge.curve;
    let before = engine.document().clone();
    let steps = engine.history().undo_steps();
    let down = |dy: f64| at + DVec2::new(0.0, dy);

    table_pointer(&mut engine, PointerPhase::Down, at, edge_target(edge), 3);
    table_pointer(
        &mut engine,
        PointerPhase::Move,
        down(12.0),
        edge_target(edge),
        3,
    );
    assert_eq!(engine.document().edges.drop(curve), 10.0, "steps of 5 mm");
    table_pointer(
        &mut engine,
        PointerPhase::Move,
        down(-50.0),
        edge_target(edge),
        3,
    );
    assert_eq!(
        engine.document().edges.drop(curve),
        0.0,
        "not above the line"
    );
    assert_eq!(engine.document(), &before);
    table_pointer(
        &mut engine,
        PointerPhase::Move,
        down(398.0),
        edge_target(edge),
        3,
    );
    table_pointer(
        &mut engine,
        PointerPhase::Up,
        down(401.0),
        edge_target(edge),
        3,
    );
    assert_eq!(engine.document().edges.drop(curve), 400.0);
    // Every free stretch along the line shows it, on every piece.
    let free: Vec<f64> = table(&engine)
        .pieces
        .iter()
        .flat_map(|p| p.edges.iter())
        .filter(|e| e.curve == curve && e.kind == PatternEdgeKind::Free)
        .map(|e| e.drop_mm)
        .collect();
    assert!(
        !free.is_empty() && free.iter().all(|&mm| mm == 400.0),
        "{free:?}"
    );
    one_step(&mut engine, &before, steps, EditLabel::SetHemDrop);

    // A seam does not drop: the drag only selects it.
    let (seam, at, _) = stretch(&engine, PatternEdgeKind::Seam, 0);
    let with = engine.document().clone();
    table_pointer(&mut engine, PointerPhase::Down, at, edge_target(seam), 4);
    table_pointer(
        &mut engine,
        PointerPhase::Move,
        at + DVec2::new(0.0, 100.0),
        edge_target(seam),
        4,
    );
    table_pointer(
        &mut engine,
        PointerPhase::Up,
        at + DVec2::new(0.0, 100.0),
        edge_target(seam),
        4,
    );
    assert_eq!(engine.document(), &with);
    assert_eq!(
        engine.interaction().selection,
        Some(SelectionView::Edge {
            piece: seam.piece,
            curve: seam.curve
        })
    );
}

/// A cancel in the middle reverts the drag; an undo in the middle waits for its end.
#[test]
#[allow(clippy::too_many_lines)]
fn a_drag_cancelled_or_undone_in_the_middle() {
    let mut engine = skirt();
    let (edge, at, out) = stretch(&engine, PatternEdgeKind::Seam, 1);
    let before = engine.document().clone();
    let chosen = engine.interaction().selection;
    let steps = engine.history().undo_steps();

    table_pointer(
        &mut engine,
        PointerPhase::Down,
        at + 5.0 * out,
        margin(edge),
        5,
    );
    table_pointer(
        &mut engine,
        PointerPhase::Move,
        at + 25.0 * out,
        margin(edge),
        5,
    );
    assert_eq!(engine.document().edges.allowance(edge), 30.0);
    table_pointer(
        &mut engine,
        PointerPhase::Cancel,
        at + 25.0 * out,
        margin(edge),
        5,
    );
    assert_eq!(engine.document(), &before);
    assert_eq!(engine.history().undo_steps(), steps);
    assert!(!engine.interaction().gesture_active);
    // The first finger of a pinch had chosen the edge: the cancel gives back what was chosen.
    assert_eq!(engine.interaction().selection, chosen);
    // Moves after the cancel do nothing.
    table_pointer(
        &mut engine,
        PointerPhase::Move,
        at + 15.0 * out,
        margin(edge),
        5,
    );
    assert_eq!(engine.document(), &before);

    // The same through `cancelGesture` (blur, hidden page).
    table_pointer(
        &mut engine,
        PointerPhase::Down,
        at + 5.0 * out,
        margin(edge),
        6,
    );
    table_pointer(
        &mut engine,
        PointerPhase::Move,
        at + 8.0 * out,
        margin(edge),
        6,
    );
    engine.submit(Command::CancelGesture {
        gesture: GestureId(6),
    });
    engine.process();
    assert_eq!(engine.document(), &before);
    table_pointer(
        &mut engine,
        PointerPhase::Move,
        at + 15.0 * out,
        margin(edge),
        6,
    );
    assert_eq!(engine.document(), &before);

    // Undo, redo, an edit from the UI and a mode change wait while the margin moves.
    table_pointer(
        &mut engine,
        PointerPhase::Down,
        at + 5.0 * out,
        margin(edge),
        7,
    );
    table_pointer(
        &mut engine,
        PointerPhase::Move,
        at + 7.0 * out,
        margin(edge),
        7,
    );
    engine.submit(Command::Undo {});
    engine.submit(Command::Edit {
        edit: Edit::SetEdgeAllowance {
            edge,
            mm: Some(40.0),
        },
        gesture: Some(GestureId(99)),
    });
    engine.submit(Command::SetMode { mode: Mode::Lines });
    engine.process();
    assert_eq!(engine.document().edges.allowance(edge), 12.0);
    assert_eq!(engine.interaction().mode, Mode::Pattern);
    table_pointer(
        &mut engine,
        PointerPhase::Move,
        at + 9.0 * out,
        margin(edge),
        7,
    );
    table_pointer(
        &mut engine,
        PointerPhase::Up,
        at + 9.0 * out,
        margin(edge),
        7,
    );
    assert_eq!(engine.document().edges.allowance(edge), 14.0);
    one_step(&mut engine, &before, steps, EditLabel::SetAllowance);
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

/// A node of the skirt in front, on the canvas.
fn front_node_px(engine: &Engine) -> (NodeId, Vec2) {
    let body = &engine.scene().body;
    let surface = body.surface();
    let lines = &engine.document().lines;
    let eye = engine.camera().eye();
    lines
        .node_ids()
        .iter()
        .zip(lines.node_anchors())
        .map(|(&id, &at)| {
            let p = body
                .surface_point(at)
                .expect("on the body")
                .position(surface.topo, surface.pos);
            (id, p)
        })
        .min_by(|a, b| {
            let da = glam::Vec3::from(a.1).distance(eye);
            let db = glam::Vec3::from(b.1).distance(eye);
            da.total_cmp(&db)
        })
        .map(|(id, p)| (id, px_of(engine, p)))
        .expect("the skirt has nodes")
}

fn body_pointer(engine: &mut Engine, phase: PointerPhase, at: Vec2, g: u32) {
    engine.submit(Command::Pointer {
        phase,
        x_px: at.x,
        y_px: at.y,
        role: PointerRole::Tool,
        device: PointerDevice::Pen,
        gesture: GestureId(g),
    });
    engine.process();
}

/// One gesture edits at a time: the table waits while the pen moves a node on the body, and
/// a `down` on the body closes a drag of the table, keeping it.
#[test]
fn one_gesture_at_a_time() {
    let mut engine = skirt();
    let (edge, at, out) = stretch(&engine, PatternEdgeKind::Seam, 0);
    let (node, node_px) = front_node_px(&engine);
    let before = engine.document().clone();

    body_pointer(&mut engine, PointerPhase::Down, node_px, 10);
    table_pointer(
        &mut engine,
        PointerPhase::Down,
        at + 5.0 * out,
        margin(edge),
        11,
    );
    table_pointer(
        &mut engine,
        PointerPhase::Move,
        at + 20.0 * out,
        margin(edge),
        11,
    );
    table_pointer(
        &mut engine,
        PointerPhase::Up,
        at + 20.0 * out,
        margin(edge),
        11,
    );
    assert_eq!(engine.document().edges, before.edges, "the table waited");
    assert_ne!(
        engine.interaction().selection,
        Some(SelectionView::Edge {
            piece: edge.piece,
            curve: edge.curve
        })
    );
    body_pointer(
        &mut engine,
        PointerPhase::Move,
        node_px + Vec2::new(0.0, 20.0),
        10,
    );
    body_pointer(
        &mut engine,
        PointerPhase::Up,
        node_px + Vec2::new(0.0, 20.0),
        10,
    );
    // The pen had the node: the body tool, not the table, took the gesture.
    assert_eq!(
        engine.interaction().selection,
        Some(SelectionView::Node { id: node })
    );
    assert_eq!(engine.document().edges, before.edges);
    settle(&mut engine);

    let steps = engine.history().undo_steps();
    let (edge, at, out) = stretch(&engine, PatternEdgeKind::Seam, 0);
    table_pointer(
        &mut engine,
        PointerPhase::Down,
        at + 5.0 * out,
        margin(edge),
        12,
    );
    table_pointer(
        &mut engine,
        PointerPhase::Move,
        at + 8.0 * out,
        margin(edge),
        12,
    );
    assert!(engine.interaction().gesture_active);
    // The orbit of a finger on the body: the drag of the table ends where it is.
    body_pointer(&mut engine, PointerPhase::Down, Vec2::new(2.0, 2.0), 13);
    table_pointer(
        &mut engine,
        PointerPhase::Move,
        at + 30.0 * out,
        margin(edge),
        12,
    );
    body_pointer(&mut engine, PointerPhase::Up, Vec2::new(2.0, 2.0), 13);
    assert_eq!(engine.document().edges.allowance(edge), 13.0);
    assert_eq!(engine.history().undo_steps(), steps + 1);
    assert_eq!(engine.history().undo_label(), Some(EditLabel::SetAllowance));
}

/// Taps: a piece selects it, the table between the pieces deselects; a margin selects its
/// edge at once. Unknown pieces and lines are refused; outside the pattern mode the table is
/// not there.
#[test]
fn taps_select_and_unknown_targets_are_refused() {
    let mut engine = skirt();
    let id = table(&engine).pieces[0].id;
    let piece = PatternTarget::Piece { piece: id };
    table_pointer(&mut engine, PointerPhase::Down, DVec2::ZERO, piece, 20);
    assert_eq!(engine.interaction().selection, None, "a tap acts at its up");
    table_pointer(&mut engine, PointerPhase::Up, DVec2::ZERO, piece, 20);
    assert_eq!(
        engine.interaction().selection,
        Some(SelectionView::Piece { id })
    );
    let none = PatternTarget::None {};
    table_pointer(&mut engine, PointerPhase::Down, DVec2::ZERO, none, 21);
    table_pointer(&mut engine, PointerPhase::Up, DVec2::ZERO, none, 21);
    assert_eq!(engine.interaction().selection, None);
    // A pan: the UI cancels, nothing changes.
    table_pointer(&mut engine, PointerPhase::Down, DVec2::ZERO, piece, 22);
    table_pointer(&mut engine, PointerPhase::Cancel, DVec2::ZERO, piece, 22);
    assert_eq!(engine.interaction().selection, None);
    events(&mut engine);

    let before = engine.document().clone();
    let unknown = EdgeKey {
        piece: PieceId(999),
        curve: CurveId(0),
    };
    table_pointer(
        &mut engine,
        PointerPhase::Down,
        DVec2::ZERO,
        margin(unknown),
        23,
    );
    table_pointer(
        &mut engine,
        PointerPhase::Move,
        DVec2::new(5.0, 5.0),
        margin(unknown),
        23,
    );
    table_pointer(
        &mut engine,
        PointerPhase::Up,
        DVec2::new(5.0, 5.0),
        margin(unknown),
        23,
    );
    let got = events(&mut engine);
    assert!(
        got.iter().any(|e| matches!(
            e,
            Event::CommandRejected {
                reason: RejectReason::UnknownId,
                ..
            }
        )),
        "{got:?}"
    );
    assert_eq!(engine.document(), &before);
    assert_eq!(engine.interaction().selection, None);

    engine.submit(Command::SetMode { mode: Mode::Pieces });
    engine.process();
    let (edge, at, out) = {
        engine.submit(Command::SetMode {
            mode: Mode::Pattern,
        });
        engine.process();
        let s = stretch(&engine, PatternEdgeKind::Seam, 0);
        engine.submit(Command::SetMode { mode: Mode::Pieces });
        engine.process();
        s
    };
    table_pointer(
        &mut engine,
        PointerPhase::Down,
        at + 5.0 * out,
        margin(edge),
        24,
    );
    table_pointer(
        &mut engine,
        PointerPhase::Move,
        at + 9.0 * out,
        margin(edge),
        24,
    );
    assert_eq!(
        engine.document(),
        &before,
        "no table outside the pattern mode"
    );
    assert!(!engine.interaction().gesture_active);
}

/// The allowances, drops and copies set from the UI: values of the selected edge and the
/// switch of the piece.
#[test]
fn edits_from_the_ui() {
    let mut engine = skirt();
    let (edge, _, _) = stretch(&engine, PatternEdgeKind::Seam, 0);
    let before = engine.document().clone();
    for mm in [12.0, 13.0] {
        engine.submit(Command::Edit {
            edit: Edit::SetEdgeAllowance { edge, mm: Some(mm) },
            gesture: Some(GestureId(30)),
        });
    }
    engine.submit(Command::EndGesture {
        gesture: GestureId(30),
    });
    engine.process();
    assert_eq!(engine.document().edges.allowance(edge), 13.0);
    assert_eq!(shown_allowances(&engine, edge)[0], 13.0);
    assert_eq!(engine.history().undo_label(), Some(EditLabel::SetAllowance));
    engine.submit(Command::Undo {});
    engine.process();
    assert_eq!(engine.document(), &before, "one step");

    // The reference garments are cut as mirrored pairs: the switch turns it off.
    assert_eq!(
        engine.document().mirrored.copies(edge.piece),
        Copies::MirroredPair
    );
    let copies = Edit::SetPieceCopies {
        id: edge.piece,
        copies: Copies::One,
    };
    engine.submit(Command::Edit {
        edit: copies,
        gesture: Some(GestureId(31)),
    });
    engine.process();
    let piece = table(&engine)
        .pieces
        .iter()
        .find(|p| p.id == edge.piece)
        .expect("on the table");
    assert_eq!(piece.copies, Copies::One);
    assert_eq!(engine.history().undo_label(), Some(EditLabel::SetCopies));
    let u: mou_core::UiUpdate = serde_json::from_str(engine.write_update_json().unwrap()).unwrap();
    let pieces = u.pieces.expect("the pieces section");
    assert!(
        pieces
            .pieces
            .iter()
            .any(|p| p.id == edge.piece && p.copies == Copies::One)
    );

    // An unknown line is refused.
    engine.submit(Command::Edit {
        edit: Edit::SetCurveDrop {
            curve: CurveId(9999),
            mm: 5.0,
        },
        gesture: None,
    });
    engine.process();
    let got = events(&mut engine);
    assert!(got.iter().any(|e| matches!(
        e,
        Event::CommandRejected {
            reason: RejectReason::UnknownId,
            ..
        }
    )));
}
