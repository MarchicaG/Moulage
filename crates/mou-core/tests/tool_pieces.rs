//! The piece tool (M2-T10): hover lights the region under the pointer, a tap makes a free
//! region a piece (one undo step) or selects a piece, a tap on the head is refused, a drag
//! orbits; `selectPiece` and `deleteSelection` from the list. Sequences of `Pointer` and
//! `Hover` commands against the engine, front camera of a new engine.

#[allow(dead_code)]
#[path = "../examples/make_golden.rs"]
mod make_golden;

// Also a module of `make_golden`, which keeps it private.
#[allow(clippy::duplicate_mod)]
#[path = "common/lines.rs"]
mod lines;

use std::sync::atomic::{AtomicU64, Ordering};

use glam::{Vec2, Vec3A};
use make_golden::{Garment, golden_dir, replay};
use mou_core::{
    Command, Document, DrapeState, DrapeUnavailable, EditLabel, Engine, Event, GestureId,
    HoverKind, LandmarkKey, Mode, PieceId, PieceStatus, PointerDevice, PointerPhase, PointerRole,
    RefLineKey, RejectReason, SelectionView, UiUpdate, ViewPreset,
};
use mou_math::Ray;

/// The bodice of `tests/golden/` without its pieces, in the pieces mode, front view.
fn bare_bodice() -> Engine {
    let path = golden_dir()
        .join(Garment::Bodice.dir())
        .join("project.json");
    let text = std::fs::read_to_string(&path).expect("the golden bodice");
    let mut doc: Document = serde_json::from_str(&text).expect("a document");
    doc.pieces = mou_core::Pieces::default();
    let mut engine = Engine::new();
    replay(&mut engine, &doc);
    pieces_mode(&mut engine);
    engine
}

fn pieces_mode(engine: &mut Engine) {
    engine.submit(Command::SetMode { mode: Mode::Pieces });
    engine.submit(Command::CameraView {
        view: ViewPreset::Front,
    });
    frame(engine);
}

fn frame(engine: &mut Engine) -> Option<UiUpdate> {
    engine.process();
    engine
        .write_update_json()
        .map(|json| serde_json::from_str(json).expect("valid JSON"))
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

/// The point of the front of the body at `x`, `y` on the canvas.
fn front_px(engine: &Engine, x: f32, y: f32) -> Vec2 {
    let ray = Ray::new(Vec3A::new(x, y, 1000.0), Vec3A::new(0.0, 0.0, -1.0));
    let hit = engine
        .scene()
        .body
        .raycast(&ray, f32::INFINITY)
        .expect("the ray hits the body");
    let surface = engine.scene().body.surface();
    px_of(engine, hit.point.position(surface.topo, surface.pos))
}

fn landmark(engine: &Engine, key: LandmarkKey) -> Vec3A {
    engine.scene().body.landmark(key)
}

/// Above the bust point, on the upper chest of the left half: the front of the bodice.
fn chest_px(engine: &Engine) -> Vec2 {
    let apex = landmark(engine, LandmarkKey::BustApexL);
    front_px(engine, 60.0, apex.y + 70.0)
}

/// The face, below the top of the head.
fn head_px(engine: &Engine) -> Vec2 {
    let top = landmark(engine, LandmarkKey::TopOfHead);
    front_px(engine, 0.0, top.y - 110.0)
}

fn pointer(engine: &mut Engine, phase: PointerPhase, at: Vec2, gesture: u32) {
    engine.submit(Command::Pointer {
        phase,
        x_px: at.x,
        y_px: at.y,
        role: PointerRole::Tool,
        device: PointerDevice::Mouse,
        gesture: GestureId(gesture),
    });
}

fn tap(engine: &mut Engine, at: Vec2, gesture: u32) -> Option<UiUpdate> {
    pointer(engine, PointerPhase::Down, at, gesture);
    pointer(engine, PointerPhase::Up, at, gesture);
    frame(engine)
}

fn hover(engine: &mut Engine, at: Vec2) -> HoverKind {
    engine.submit(Command::Hover {
        x_px: at.x,
        y_px: at.y,
        device: PointerDevice::Mouse,
    });
    frame(engine);
    engine.interaction().hover
}

fn rejected(update: Option<&UiUpdate>, reason: RejectReason) -> bool {
    update.is_some_and(|u| {
        u.events
            .iter()
            .any(|e| matches!(e, Event::CommandRejected { reason: r, .. } if *r == reason))
    })
}

fn pieces(engine: &Engine) -> Vec<PieceId> {
    engine.document().pieces.ids().to_vec()
}

#[test]
fn hover_lights_the_free_region_under_the_pointer() {
    let mut engine = bare_bodice();
    assert_eq!(engine.scene().pieces.draw().indices.len(), 0);
    let chest = chest_px(&engine);
    assert_eq!(hover(&mut engine, chest), HoverKind::Region);
    let draw = engine.scene().pieces.draw();
    assert_ne!(draw.indices.len(), 0, "the region is lit before the tap");
    let lit = mou_core::theme::unorm(
        mou_core::theme::REGION_HOVER,
        mou_core::theme::REGION_HOVER_ALPHA,
    );
    assert!(draw.colors.iter().all(|&c| c == lit));
    let revision = draw.revision();

    // The same region a little further: nothing to redraw.
    assert_eq!(
        hover(&mut engine, chest + Vec2::new(3.0, 2.0)),
        HoverKind::Region
    );
    assert_eq!(engine.scene().pieces.draw().revision(), revision);

    // The head cannot be a piece: not lit.
    let head = head_px(&engine);
    assert_eq!(hover(&mut engine, head), HoverKind::Body);
    assert_eq!(engine.scene().pieces.draw().indices.len(), 0);
    // Off the body.
    assert_eq!(
        hover(&mut engine, Vec2::new(2.0, 2.0)),
        HoverKind::Background
    );
    engine.submit(Command::HoverEnd {});
    frame(&mut engine);
    assert_eq!(engine.interaction().hover, HoverKind::None);

    // In the lines mode the piece tool does not hover.
    assert_eq!(hover(&mut engine, chest), HoverKind::Region);
    engine.submit(Command::SetMode { mode: Mode::Lines });
    frame(&mut engine);
    assert_eq!(engine.scene().pieces.draw().indices.len(), 0);
}

#[test]
fn a_tap_makes_a_piece_in_one_undo_step() {
    let mut engine = bare_bodice();
    let chest = chest_px(&engine);
    let update = tap(&mut engine, chest, 1).expect("an update");
    let ids = pieces(&engine);
    assert_eq!(ids.len(), 1);
    let id = ids[0];
    assert_eq!(
        engine.interaction().selection,
        Some(SelectionView::Piece { id })
    );
    let view = update.pieces.expect("the pieces section");
    assert_eq!(view.pieces[0].status, PieceStatus::Ok);
    assert!(view.pieces[0].area_mm2 > 30_000.0);
    assert_eq!(
        engine.history().undo_label(),
        Some(EditLabel::AddPiece),
        "one step"
    );
    // Drawn in the colour of the piece, opaque as the selection.
    let draw = engine.scene().pieces.draw();
    let selected = mou_core::theme::unorm(id.color_linear(), mou_core::theme::PIECE_ALPHA_SELECTED);
    assert!(draw.colors.contains(&selected));

    // A tap on the piece selects it; no second piece.
    engine.submit(Command::Deselect {});
    frame(&mut engine);
    tap(&mut engine, chest + Vec2::new(4.0, -3.0), 2);
    assert_eq!(pieces(&engine), [id]);
    assert_eq!(
        engine.interaction().selection,
        Some(SelectionView::Piece { id })
    );
    assert_eq!(hover(&mut engine, chest), HoverKind::Piece);

    // One undo, one piece less; redo brings it back with the same id.
    engine.submit(Command::Undo {});
    frame(&mut engine);
    assert_eq!(pieces(&engine), []);
    assert_eq!(engine.interaction().selection, None);
    assert_eq!(engine.interaction().hover, HoverKind::Region);
    engine.submit(Command::Redo {});
    frame(&mut engine);
    assert_eq!(pieces(&engine), [id]);
    assert_eq!(engine.scene().pieces.status(id).0, PieceStatus::Ok);

    // Off the body: deselects.
    tap(&mut engine, chest, 3);
    tap(&mut engine, Vec2::new(2.0, 2.0), 4);
    assert_eq!(engine.interaction().selection, None);
}

#[test]
fn a_tap_on_the_head_is_refused() {
    let mut engine = bare_bodice();
    let head = head_px(&engine);
    let update = tap(&mut engine, head, 1);
    assert!(rejected(update.as_ref(), RejectReason::NotWearable));
    assert_eq!(pieces(&engine), []);
    assert!(
        !engine.history().can_undo() || engine.history().undo_label() != Some(EditLabel::AddPiece)
    );
}

#[test]
fn a_drag_orbits_and_makes_no_piece() {
    let mut engine = bare_bodice();
    let chest = chest_px(&engine);
    let eye = engine.camera().eye();
    pointer(&mut engine, PointerPhase::Down, chest, 1);
    frame(&mut engine);
    for k in 1..=5_u8 {
        let at = chest + Vec2::new(12.0 * f32::from(k), 0.0);
        pointer(&mut engine, PointerPhase::Move, at, 1);
        frame(&mut engine);
    }
    // Back where it started: still a drag, not a tap.
    pointer(&mut engine, PointerPhase::Up, chest, 1);
    frame(&mut engine);
    assert_eq!(pieces(&engine), []);
    assert_ne!(engine.camera().eye(), eye, "orbited");
}

#[test]
fn a_tap_in_a_ring_makes_a_piece_that_is_not_a_disc() {
    let mut engine = Engine::new();
    // Lines on both halves: the mirror off (M3-T15).
    make_golden::mirror_off(&mut engine);
    lines::girth(&mut engine, RefLineKey::Bust, 6);
    lines::girth(&mut engine, RefLineKey::Waist, 6);
    pieces_mode(&mut engine);
    let bust = landmark(&engine, LandmarkKey::BustApexL).y;
    let waist = landmark(&engine, LandmarkKey::WaistFront).y;
    let at = front_px(&engine, 60.0, f32::midpoint(bust, waist));
    assert_eq!(hover(&mut engine, at), HoverKind::Region);
    tap(&mut engine, at, 1);
    let ids = pieces(&engine);
    assert_eq!(ids.len(), 1);
    assert_eq!(
        engine.scene().pieces.status(ids[0]),
        (PieceStatus::NotDisk, 0.0)
    );
}

#[test]
fn the_list_selects_and_removes_a_piece() {
    let mut engine = bare_bodice();
    let chest = chest_px(&engine);
    tap(&mut engine, chest, 1);
    let id = pieces(&engine)[0];
    engine.submit(Command::Edit {
        edit: mou_core::Edit::SetPieceName {
            id,
            name: "Davanti".into(),
        },
        gesture: Some(GestureId(2)),
    });
    engine.submit(Command::EndGesture {
        gesture: GestureId(2),
    });
    engine.submit(Command::Deselect {});
    frame(&mut engine);

    // The chip of the piece selects it, as a tap on the body does.
    engine.submit(Command::SelectPiece { id });
    frame(&mut engine);
    assert_eq!(
        engine.interaction().selection,
        Some(SelectionView::Piece { id })
    );
    engine.submit(Command::SelectPiece { id: PieceId(99) });
    assert!(rejected(
        frame(&mut engine).as_ref(),
        RejectReason::UnknownId
    ));
    assert_eq!(
        engine.interaction().selection,
        Some(SelectionView::Piece { id }),
        "unchanged"
    );

    // "Togli": one undo step, `RemovePiece`.
    engine.submit(Command::DeleteSelection {
        gesture: GestureId(3),
    });
    frame(&mut engine);
    assert_eq!(pieces(&engine), []);
    assert_eq!(engine.interaction().selection, None);
    assert_eq!(engine.history().undo_label(), Some(EditLabel::RemovePiece));
    // The mouse is still over the region: free again, it is lit.
    let lit = mou_core::theme::unorm(
        mou_core::theme::REGION_HOVER,
        mou_core::theme::REGION_HOVER_ALPHA,
    );
    assert_eq!(engine.interaction().hover, HoverKind::Region);
    assert!(
        engine
            .scene()
            .pieces
            .draw()
            .colors
            .iter()
            .all(|&c| c == lit)
    );
    engine.submit(Command::Undo {});
    frame(&mut engine);
    let piece = engine.document().pieces.get(id).expect("back");
    assert_eq!(piece.name, "Davanti");
    assert_eq!(engine.scene().pieces.status(id).0, PieceStatus::Ok);
}

static NOW_MS: AtomicU64 = AtomicU64::new(0);

/// A clock that jumps 10 ms at every reading: every update evaluates one stale curve.
fn slow_clock() -> f64 {
    #[allow(clippy::cast_precision_loss)]
    let ms = NOW_MS.fetch_add(10, Ordering::Relaxed) as f64;
    ms
}

#[test]
fn without_regions_yet_a_tap_on_the_head_is_refused() {
    // The bodice lines, never cut (no pieces, never in the pieces mode), made stale by a new
    // size: entering the pieces mode, the regions are not known yet.
    let path = golden_dir()
        .join(Garment::Bodice.dir())
        .join("project.json");
    let text = std::fs::read_to_string(&path).expect("the golden bodice");
    let mut doc: Document = serde_json::from_str(&text).expect("a document");
    doc.pieces = mou_core::Pieces::default();
    let mut engine = Engine::new();
    replay(&mut engine, &doc);
    frame(&mut engine);
    assert_eq!(engine.scene().pieces.cuts(), 0);
    engine.set_clock(Some(slow_clock));
    engine.submit(Command::ApplySize {
        size: 54,
        gesture: GestureId(90),
    });
    frame(&mut engine);
    pieces_mode(&mut engine);
    assert!(engine.curves_pending() > 2, "the curves wait for the cap");
    assert_eq!(engine.scene().pieces.cuts(), 0, "no regions yet");

    let head = head_px(&engine);
    let update = tap(&mut engine, head, 1);
    assert!(rejected(update.as_ref(), RejectReason::NotWearable));
    assert_eq!(pieces(&engine), []);
    // On the chest the piece is made, and waits for the cut.
    assert!(engine.curves_pending() > 0);
    let chest = chest_px(&engine);
    tap(&mut engine, chest, 2);
    let ids = pieces(&engine);
    assert_eq!(ids.len(), 1);
    while engine.curves_pending() > 0 {
        frame(&mut engine);
    }
    frame(&mut engine);
    assert_eq!(engine.scene().pieces.status(ids[0]).0, PieceStatus::Ok);
}

/// Beside the table (M2, "capi d'esempio"): a tap on a piece of the body selects it, also on
/// one of its lines, and never makes a piece; a tap off the body deselects. The whole bodice,
/// opened with `loadDocument` as the UI does.
#[test]
fn beside_the_table_a_tap_selects_the_piece() {
    let path = golden_dir()
        .join(Garment::Bodice.dir())
        .join("project.json");
    let json = std::fs::read_to_string(&path).expect("the golden bodice");
    let mut engine = Engine::new();
    engine.submit(Command::LoadDocument { json });
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    engine.submit(Command::CameraView {
        view: ViewPreset::Front,
    });
    frame(&mut engine);
    let before = pieces(&engine);
    assert_eq!(before.len(), 2);
    let steps = engine.history().undo_steps();

    let chest = chest_px(&engine);
    tap(&mut engine, chest, 1);
    let Some(SelectionView::Piece { id: front }) = engine.interaction().selection else {
        panic!("{:?}", engine.interaction().selection);
    };
    assert_eq!(pieces(&engine), before);
    assert_eq!(engine.history().undo_steps(), steps);

    // On a line (or a node) of the front piece: the middle of the curve nearest to the chest, a little
    // towards the chest so that the body point is inside the piece.
    let mid = engine
        .document()
        .lines
        .curves()
        .map(|c| c.id)
        .filter_map(|id| {
            let points = engine.scene().curves.get(id)?.polyline().points;
            let at = px_of(&engine, points[points.len() / 2]);
            Some((at.distance(chest), at))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .expect("curves")
        .1;
    let on_line = mid + (chest - mid).normalize() * 3.0;
    let on = hover(&mut engine, on_line);
    assert!(matches!(on, HoverKind::Curve | HoverKind::Node), "{on:?}");
    tap(&mut engine, Vec2::ZERO, 2);
    assert_eq!(engine.interaction().selection, None, "off the body");
    tap(&mut engine, on_line, 3);
    assert_eq!(
        engine.interaction().selection,
        Some(SelectionView::Piece { id: front })
    );
    assert_eq!(engine.history().undo_steps(), steps);
}

/// With the mirror on (M3-T15) the pieces mode sees the left half on the right too: hovering
/// the right chest lights the region of the left front, and a tap there makes the piece with
/// its seed on the left half, the same region as a tap on the left chest.
#[test]
fn with_the_mirror_a_tap_on_the_right_makes_the_piece_on_the_left() {
    let path = golden_dir()
        .join(Garment::Bodice.dir())
        .join("project.json");
    let text = std::fs::read_to_string(&path).expect("the golden bodice");
    let mut doc: Document = serde_json::from_str(&text).expect("a document");
    doc.pieces = mou_core::Pieces::default();
    doc.symmetry = true;
    let mut engine = Engine::new();
    replay(&mut engine, &doc);
    pieces_mode(&mut engine);
    assert!(engine.mirror_on());
    let left = chest_px(&engine);
    let apex = landmark(&engine, LandmarkKey::BustApexL);
    let right = front_px(&engine, -60.0, apex.y + 70.0);
    assert!(
        (right.x - left.x).abs() > 30.0,
        "the other half: {left} {right}"
    );
    assert_eq!(hover(&mut engine, right), HoverKind::Region);
    tap(&mut engine, right, 1);
    let ids = pieces(&engine);
    assert_eq!(ids.len(), 1);
    let seed = engine
        .document()
        .pieces
        .iter()
        .next()
        .expect("one piece")
        .seed;
    let scene = engine.scene();
    let p = scene.body.surface_point(seed).expect("on the body");
    assert_eq!(
        scene.mirror.side_of(scene.body.topology(), p),
        Some(mou_mesh::body::Side::Left)
    );
    assert_eq!(engine.scene().pieces.status(ids[0]).0, PieceStatus::Ok);
    // The left chest is the same piece.
    engine.submit(Command::Deselect {});
    frame(&mut engine);
    tap(&mut engine, left, 2);
    assert_eq!(pieces(&engine), ids);
    assert_eq!(
        engine.interaction().selection,
        Some(SelectionView::Piece { id: ids[0] })
    );
}

/// The first point of a grid over the canvas where the pointer lights a free region.
fn free_region_px(engine: &mut Engine) -> Option<Vec2> {
    let size = engine.viewport().size_css();
    let n = 40_u8;
    for i in 0..n {
        for k in 0..n {
            let at = Vec2::new(
                size.x * (f32::from(i) + 0.5) / f32::from(n),
                size.y * (f32::from(k) + 0.5) / f32::from(n),
            );
            if hover(engine, at) == HoverKind::Region {
                return Some(at);
            }
        }
    }
    None
}

/// D118 (in place of M4-b M4): with the garment drawn ("Addosso" on) the piece tool works as
/// with it off. A tap on a piece selects it, and the selected piece and the one under the
/// pointer are the ones the garment tints; a tap on a free region (bare body beside the
/// garment, as a sleeve on the arm) makes the piece, and the garment is put on again with it.
#[test]
fn with_the_garment_on_a_tap_still_makes_a_piece() {
    let path = golden_dir()
        .join(Garment::Bodice.dir())
        .join("project.json");
    let json = std::fs::read_to_string(&path).expect("the golden bodice");
    let mut engine = Engine::new();
    engine.submit(Command::LoadDocument { json });
    pieces_mode(&mut engine);
    // The front alone: the back of the body is a free region, the front can be worn.
    let chest = chest_px(&engine);
    tap(&mut engine, chest, 1);
    let Some(SelectionView::Piece { id: front }) = engine.interaction().selection else {
        panic!("{:?}", engine.interaction().selection);
    };
    let back = pieces(&engine)
        .into_iter()
        .find(|&id| id != front)
        .expect("the back");
    engine.submit(Command::SelectPiece { id: back });
    engine.submit(Command::DeleteSelection {
        gesture: GestureId(2),
    });
    engine.submit(Command::CameraView {
        view: ViewPreset::Back,
    });
    frame(&mut engine);
    assert_eq!(pieces(&engine), [front]);
    let free = free_region_px(&mut engine).expect("the back is free");

    engine.submit(Command::SetWorn { on: true });
    frame(&mut engine);
    assert!(engine.garment_drawn(), "the garment is built and drawn");
    let steps = engine.history().undo_steps();

    // A tap on the front selects it; the garment tints it, and the piece under the pointer.
    engine.submit(Command::CameraView {
        view: ViewPreset::Front,
    });
    frame(&mut engine);
    tap(&mut engine, chest, 3);
    assert_eq!(
        engine.interaction().selection,
        Some(SelectionView::Piece { id: front })
    );
    assert_eq!(engine.history().undo_steps(), steps);
    assert_eq!(engine.scene().pieces.marked().0, Some(front));
    hover(&mut engine, chest);
    assert_eq!(engine.scene().pieces.marked(), (Some(front), Some(front)));

    // A tap on the free back, beside the garment, makes the piece and selects it.
    engine.submit(Command::CameraView {
        view: ViewPreset::Back,
    });
    frame(&mut engine);
    tap(&mut engine, free, 4);
    let made = pieces(&engine);
    assert_eq!(made.len(), 2, "the piece is made with the garment on");
    let back = made
        .into_iter()
        .find(|&id| id != front)
        .expect("the new piece");
    assert_eq!(
        engine.interaction().selection,
        Some(SelectionView::Piece { id: back })
    );
    assert_eq!(engine.history().undo_steps(), steps + 1);
    assert_eq!(engine.history().undo_label(), Some(EditLabel::AddPiece));
    // The garment follows the new piece: the first free region of the grid is not sewn to
    // the front, and "Addosso" says so instead of drawing the old garment.
    frame(&mut engine);
    assert_eq!(
        engine.drape_view().state,
        DrapeState::Unavailable {
            reason: DrapeUnavailable::NotSewn
        }
    );
}
