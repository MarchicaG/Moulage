//! The retry loop of the cut (review M2-a-1, m3): a curve the triangulation refuses
//! (`CutError::Unsplittable`, forced with `CutWorkspace::refuse_curves`) is left out and the
//! body is cut again, at most [`MAX_CUT_ROUNDS`] times. No overlay of `mou-mesh` makes the cut
//! fail that way, so only the hook runs this branch.

use glam::Vec3A;
use mou_math::Ray;

use super::MAX_CUT_ROUNDS;
use crate::edit::{Edit, EditLabel, GestureId};
use crate::lines::{Anchor, CurveId, CurveKind, NodeId};
use crate::pieces::PieceId;
use crate::refs::LandmarkKey;
use crate::scene::{PieceTarget, anchor};
use crate::update::{CurveProblem, PieceStatus, UiUpdate};
use crate::{Engine, Mode};

/// Radius of the rings, mm: small discs well apart on the front of the torso.
const RADIUS: f32 = 15.0;

/// Frames until no curve is stale, then one more: the cut follows.
fn settle(engine: &mut Engine) {
    engine.process();
    while engine.curves_pending() > 0 {
        engine.process();
    }
    engine.process();
}

/// The point hit by a horizontal ray from the front at `(x, y)`.
fn front(engine: &Engine, x: f32, y: f32) -> Anchor {
    let ray = Ray::new(Vec3A::new(x, y, 1000.0), Vec3A::new(0.0, 0.0, -1.0));
    let hit = engine
        .scene()
        .body
        .raycast(&ray, f32::INFINITY)
        .expect("the ray hits the body");
    anchor(hit.point)
}

fn edit(engine: &mut Engine, edit: Edit, label: EditLabel) {
    engine
        .apply_line_edit(edit, None, label)
        .expect("a valid edit");
}

/// A ring cut out of the front, with a piece inside it.
struct Ring {
    curve: CurveId,
    nodes: Vec<NodeId>,
    centre: (f32, f32),
    piece: PieceId,
}

/// A closed taut curve through eight points on a circle around `(x, y)`, seen from the
/// front, and a piece at its centre.
fn ring(engine: &mut Engine, x: f32, y: f32) -> Ring {
    let mut nodes = Vec::new();
    for k in 0..8_u8 {
        let a = f32::from(k) * std::f32::consts::FRAC_PI_4;
        let at = front(engine, x + RADIUS * a.cos(), y + RADIUS * a.sin());
        let id = engine.new_node_id().expect("ids left");
        edit(engine, Edit::AddNode { id, at }, EditLabel::DrawLine);
        nodes.push(id);
    }
    let mut closed = nodes.clone();
    closed.push(nodes[0]);
    let curve = engine.new_curve_id().expect("ids left");
    edit(
        engine,
        Edit::AddCurve {
            id: curve,
            kind: CurveKind::Geodesic,
            nodes: closed,
        },
        EditLabel::DrawLine,
    );
    let seed = front(engine, x, y);
    let piece = engine.new_piece_id().expect("ids left");
    edit(
        engine,
        Edit::AddPiece {
            id: piece,
            seed,
            name: Box::default(),
        },
        EditLabel::AddPiece,
    );
    Ring {
        curve,
        nodes,
        centre: (x, y),
        piece,
    }
}

/// `count` rings in rows of three between the bust and the waist, 50 mm apart.
fn rings(engine: &mut Engine, count: usize) -> Vec<Ring> {
    engine.process();
    let bust = engine.scene().body.landmark(LandmarkKey::BustApexL).y;
    let waist = engine.scene().body.landmark(LandmarkKey::WaistFront).y;
    let mid = f32::midpoint(bust, waist);
    (0..count)
        .map(|k| {
            #[allow(clippy::cast_precision_loss)] // A few rings.
            let (col, row) = ((k % 3) as f32, (k / 3) as f32);
            ring(engine, -50.0 + 50.0 * col, mid + 50.0 - 50.0 * row)
        })
        .collect()
}

/// Moves the first node of `ring` by 2 mm: the paths change and the body is cut again.
fn nudge(engine: &mut Engine, ring: &Ring, gesture: u32) {
    let (x, y) = ring.centre;
    let at = front(engine, x + RADIUS + 2.0, y);
    engine
        .apply_line_edit(
            Edit::MoveNode {
                id: ring.nodes[0],
                at,
            },
            Some(GestureId(gesture)),
            EditLabel::MoveNode,
        )
        .expect("a valid move");
}

fn refuse(engine: &mut Engine, rings: &[Ring]) {
    let keys: Vec<u32> = rings.iter().map(|r| r.curve.0).collect();
    engine
        .scene_mut()
        .pieces
        .workspace_mut()
        .refuse_curves(&keys);
}

fn update(engine: &mut Engine) -> UiUpdate {
    let json = engine.write_update_json().expect("an update");
    serde_json::from_str(json).expect("valid JSON")
}

/// The problem of every curve in the lines section of the update.
fn problems(engine: &mut Engine) -> Vec<(CurveId, Option<CurveProblem>)> {
    let lines = update(engine).lines.expect("the lines section");
    lines.curves.iter().map(|c| (c.id, c.problem)).collect()
}

fn target(engine: &Engine, ring: &Ring) -> PieceTarget {
    let (x, y) = ring.centre;
    let at = front(engine, x, y);
    let point = engine.scene().body.surface_point(at).expect("on the body");
    engine.scene().pieces.target(point)
}

/// Checks the pieces of a cut where the rings in `out` are left out and the others cut: the
/// mesh has no arc of a ring left out, one disc per ring that cuts and the rest of the body;
/// the piece of a ring that cuts is a disc of about the area of the ring, the piece of a ring
/// left out is on the rest of the body, which holds the head: `out` is increasing, and the
/// piece of its first ring, the one with the smallest id there, owns that region.
fn check_cut(engine: &mut Engine, rings: &[Ring], out: &[usize]) {
    let scene = &engine.scene().pieces;
    let mesh = scene.mesh().expect("the cut of the current paths");
    for (k, r) in rings.iter().enumerate() {
        let arcs = mesh.arcs.iter().filter(|a| a.curve == r.curve.0).count();
        assert_eq!(arcs > 0, !out.contains(&k), "ring {k}: {arcs} arcs");
    }
    assert_eq!(
        scene.region_areas().len(),
        rings.len() - out.len() + 1,
        "a disc per ring that cuts, and the rest"
    );
    let disc = std::f64::consts::PI * f64::from(RADIUS * RADIUS);
    for (k, r) in rings.iter().enumerate() {
        let (status, area) = scene.status(r.piece);
        if let Some(&first) = out.first().filter(|_| out.contains(&k)) {
            // The rest of the body belongs to the piece of the first ring left out.
            let owner = rings[first].piece;
            let expected = if k == first {
                PieceStatus::NotWearable
            } else {
                PieceStatus::Twin { of: owner }
            };
            assert_eq!(status, expected, "ring {k}");
            assert_eq!(target(engine, r), PieceTarget::Piece(owner), "ring {k}");
        } else {
            assert_eq!(status, PieceStatus::Ok, "ring {k}");
            assert!(
                (0.7 * disc..1.3 * disc).contains(&area),
                "ring {k}: {area} mm² for a disc of {disc}"
            );
            assert_eq!(target(engine, r), PieceTarget::Piece(r.piece), "ring {k}");
        }
    }
    let problems = problems(engine);
    assert_eq!(problems.len(), rings.len());
    for (k, (r, &(id, problem))) in rings.iter().zip(&problems).enumerate() {
        assert_eq!(id, r.curve);
        let expected = out.contains(&k).then_some(CurveProblem::Unsplittable);
        assert_eq!(problem, expected, "ring {k}");
    }
}

/// A new engine with the mirror off: the rings go round the whole body, and the middle line
/// would split each region in two.
fn mirror_off() -> Engine {
    let mut engine = Engine::new();
    engine.submit(crate::Command::Edit {
        edit: crate::Edit::SetSymmetry { on: false },
        gesture: None,
    });
    engine.process();
    engine
}

#[test]
fn a_refused_curve_is_left_out_and_the_rest_cuts() {
    let mut engine = mirror_off();
    engine.submit(crate::Command::SetMode { mode: Mode::Pieces });
    let rings = rings(&mut engine, 3);
    // Every ring cuts.
    settle(&mut engine);
    check_cut(&mut engine, &rings, &[]);
    let cuts = engine.scene().pieces.cuts();

    // The middle ring is refused: one cut with two rounds, the ring left out with a warning,
    // its piece on the rest of the body.
    refuse(&mut engine, &rings[1..2]);
    nudge(&mut engine, &rings[0], 1);
    settle(&mut engine);
    assert_eq!(engine.scene().pieces.cuts(), cuts + 1);
    check_cut(&mut engine, &rings, &[1]);

    // No longer refused: at the next cut it cuts again and the warning goes.
    refuse(&mut engine, &[]);
    nudge(&mut engine, &rings[2], 2);
    settle(&mut engine);
    check_cut(&mut engine, &rings, &[]);
}

#[test]
fn the_rounds_stop_at_the_cap_and_the_pieces_wait() {
    let mut engine = mirror_off();
    let rings = rings(&mut engine, MAX_CUT_ROUNDS + 1);
    let last = rings.len() - 1;

    // One round fewer than the cap for the refusals: the last round cuts.
    refuse(&mut engine, &rings[..MAX_CUT_ROUNDS - 1]);
    settle(&mut engine);
    let out: Vec<usize> = (0..MAX_CUT_ROUNDS - 1).collect();
    check_cut(&mut engine, &rings, &out);

    // As many refusals as rounds: every round leaves one curve out, the last cut still
    // fails. No regions, every piece waits, each refused curve has its warning.
    refuse(&mut engine, &rings[..MAX_CUT_ROUNDS]);
    nudge(&mut engine, &rings[last], 1);
    settle(&mut engine);
    let scene = &engine.scene().pieces;
    assert!(scene.mesh().is_none());
    assert_eq!(scene.region_areas().len(), 0);
    for (k, r) in rings.iter().enumerate() {
        assert_eq!(
            scene.status(r.piece),
            (PieceStatus::Waiting, 0.0),
            "ring {k}"
        );
        assert_eq!(target(&engine, r), PieceTarget::Unknown, "ring {k}");
    }
    let view = update(&mut engine);
    let pieces = view.pieces.expect("the pieces section").pieces;
    assert!(pieces.iter().all(|p| p.status == PieceStatus::Waiting));
    let curves = view.lines.expect("the lines section").curves;
    for (k, c) in curves.iter().enumerate() {
        let expected = (k < MAX_CUT_ROUNDS).then_some(CurveProblem::Unsplittable);
        assert_eq!(c.problem, expected, "ring {k}");
    }

    // The hook off: everything cuts again.
    refuse(&mut engine, &[]);
    nudge(&mut engine, &rings[0], 2);
    settle(&mut engine);
    check_cut(&mut engine, &rings, &[]);
}
