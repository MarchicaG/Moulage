//! The rings of the elbow, the wrist, the knee and the ankle: one tap traces the end of a sleeve
//! or of a trouser leg, at every size, and the cuff takes it.

use glam::Vec3A;
use mou_core::{
    Anchor, Command, CurveId, CurveKind, Edit, EditLabel, Engine, GestureId, LandmarkKey, Mode,
    NodeId, PieceId, PieceStatus, RefLineKey,
};
use mou_mesh::{PathPoint, SurfacePoint};

const SIZES: [u32; 9] = [38, 40, 42, 44, 46, 48, 50, 52, 54];

fn settle(engine: &mut Engine) {
    assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES);
}

fn at_size(size: u32) -> Engine {
    let mut engine = Engine::new();
    let gesture = GestureId(1);
    engine.submit(Command::ApplySize { size, gesture });
    engine.submit(Command::SetMode { mode: Mode::Lines });
    settle(&mut engine);
    engine
}

fn trace(engine: &mut Engine, line: RefLineKey) -> CurveId {
    let steps = engine.history().undo_steps();
    engine.submit(Command::TraceReference { line });
    settle(engine);
    assert_eq!(engine.history().undo_steps(), steps + 1, "{line:?}");
    *engine.document().lines.curve_ids().last().expect("a line")
}

fn length(points: &[Vec3A]) -> f32 {
    let steps = points.windows(2).map(|w| w[0].distance(w[1]));
    steps.sum::<f32>() + points[0].distance(points[points.len() - 1])
}

/// How long each ring is, mm, on the smallest and on the largest of the bodies.
fn plausible(key: RefLineKey) -> [f32; 2] {
    match key.on_the_left().unwrap_or(key) {
        RefLineKey::ElbowL => [190.0, 330.0],
        RefLineKey::WristL => [115.0, 200.0],
        RefLineKey::KneeL => [300.0, 480.0],
        _ => [180.0, 290.0],
    }
}

#[test]
fn a_ring_goes_once_round_its_limb_and_no_piece_takes_the_hand() {
    for size in SIZES {
        let mut engine = at_size(size);
        for key in RefLineKey::LIMBS {
            let body = &engine.scene().body;
            let ring = body.ref_line(key);
            assert!(ring.closed && ring.points.len() > 10, "{key:?} at {size}");
            let len = length(ring.points);
            let [least, most] = plausible(key);
            assert!((least..=most).contains(&len), "{key:?} at {size}: {len} mm");
            let left = key.on_the_left().is_none();
            assert!(
                ring.points.iter().all(|p| (p.x > 0.0) == left),
                "{key:?} at {size} is on one side"
            );
        }
        // With the mirror one tap is both sides, and the right is its twin.
        for key in RefLineKey::LIMBS {
            if key.on_the_left().is_none() {
                let curve = trace(&mut engine, key);
                let path = engine.scene().curves.get(curve).expect("a line").path();
                let topo = engine.scene().body.topology();
                // The line keeps to the ring between its nodes.
                let mut ring = engine.scene().body.ref_line(key).points.to_vec();
                ring.push(ring[0]);
                let traced = engine.scene().curves.get(curve).expect("a line").polyline();
                let off = |p: &Vec3A| {
                    let to = |w: &[Vec3A]| {
                        let along = w[1] - w[0];
                        let t = (*p - w[0]).dot(along) / along.length_squared().max(1e-9);
                        p.distance(w[0] + along * t.clamp(0.0, 1.0))
                    };
                    ring.windows(2).map(to).fold(f32::MAX, f32::min)
                };
                let off = traced.points.iter().map(off).fold(0.0, f32::max);
                assert!(off < 1.5, "{key:?} at {size}: {off} mm off");
                let mut steps = path.path.points.windows(2);
                assert!(
                    steps.all(|w| {
                        let face = PathPoint::common_face(topo, &w[0], &w[1]).expect("a step");
                        engine.scene().body.zone(face).is_wearable()
                    }),
                    "{key:?} at {size}: on the hand or on the foot"
                );
            } else {
                let steps = engine.history().undo_steps();
                engine.submit(Command::TraceReference { line: key });
                settle(&mut engine);
                assert_eq!(engine.history().undo_steps(), steps, "{key:?} is traced");
            }
        }
        let traced = &engine.guide_view().traced;
        for key in RefLineKey::LIMBS {
            assert!(traced.contains(&key), "{key:?} at {size}");
        }
    }
}

fn edit(engine: &mut Engine, edit: Edit, label: EditLabel) {
    engine.apply_line_edit(edit, None, label).expect("an edit");
    settle(engine);
}

/// The node of `curve` nearest to `to`.
fn node_near(engine: &Engine, curve: CurveId, to: Vec3A) -> NodeId {
    let lines = &engine.document().lines;
    let nodes = lines.curve(curve).expect("the line").nodes.iter().copied();
    let far = |&id: &NodeId| place(engine, lines.node(id).expect("a node")).distance(to);
    nodes
        .min_by(|a, b| far(a).total_cmp(&far(b)))
        .expect("nodes")
}

fn place(engine: &Engine, at: Anchor) -> Vec3A {
    let body = &engine.scene().body;
    let at = body.surface_point(at).expect("on the body");
    at.position(body.topology(), body.positions())
}

/// The point of the body nearest to `to`.
fn on_body(engine: &Engine, to: Vec3A) -> Anchor {
    let body = &engine.scene().body;
    let hit =
        body.bvh()
            .closest_point(body.topology(), body.positions(), to, f32::INFINITY, |_| {
                true
            });
    let at: SurfacePoint = hit.expect("the body").point;
    let [u, v] = at.uv;
    Anchor {
        face: at.face.0,
        u,
        v,
    }
}

fn centre(engine: &Engine, key: RefLineKey) -> Vec3A {
    let points = engine.scene().body.ref_line(key).points;
    #[allow(clippy::cast_precision_loss)]
    let count = points.len() as f32;
    points.iter().copied().sum::<Vec3A>() / count
}

/// Sews `top` and `end` with a taut line on the inner side, from the node of each nearest to the
/// middle of the trunk, and takes the tube between the two as a piece.
fn sew(engine: &mut Engine, top: CurveId, end: CurveId, centres: [Vec3A; 2]) -> PieceId {
    let inner = Vec3A::new(-400.0, -200.0, 0.0);
    let [a, b] = centres;
    let nodes = vec![
        node_near(engine, top, a + inner),
        node_near(engine, end, b + inner),
    ];
    let (id, kind) = (CurveId(90), CurveKind::Geodesic);
    edit(
        engine,
        Edit::AddCurve { id, kind, nodes },
        EditLabel::DrawLine,
    );
    let seed = on_body(engine, (a + b) / 2.0 + Vec3A::X * 50.0);
    let (id, name) = (PieceId(90), Box::default());
    edit(
        engine,
        Edit::AddPiece { id, seed, name },
        EditLabel::AddPiece,
    );
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    settle(engine);
    id
}

/// A bodice with its armhole and no sleeve, on a body of `size` with `mm` of ease.
fn bodice(size: u32, mm: f32) -> Engine {
    let mut engine = Engine::new();
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/golden/corpetto-piega/project.json"
    );
    let json = std::fs::read_to_string(path).expect("a golden garment");
    engine.submit(Command::LoadDocument { json });
    let gesture = GestureId(1);
    engine.submit(Command::ApplySize { size, gesture });
    let gesture = None;
    let edit = Edit::SetEase { mm };
    engine.submit(Command::Edit { edit, gesture });
    engine.submit(Command::SetMode { mode: Mode::Lines });
    settle(&mut engine);
    engine
}

#[test]
fn a_sleeve_traced_to_the_ring_is_one_piece_and_takes_a_cuff() {
    let eases = [0.0, 5.0, 10.0, 20.0];
    for (size, mm) in SIZES.into_iter().flat_map(|s| eases.map(|mm| (s, mm))) {
        for to in [RefLineKey::WristL, RefLineKey::ElbowL] {
            let what = format!("{to:?} at {size} with {mm} mm of ease");
            let mut engine = bodice(size, mm);
            let pieces = engine.document().pieces.ids().len();
            // Neckline, shoulder, armhole, side, waist, darts.
            let top = engine.document().lines.curve_ids()[2];
            let end = trace(&mut engine, to);
            let centres = [RefLineKey::ArmholeL, to].map(|key| centre(&engine, key));
            let sleeve = sew(&mut engine, top, end, centres);
            assert_eq!(engine.pieces_view().pieces.len(), pieces + 1, "{what}");
            for id in engine.document().pieces.ids() {
                let (status, _) = engine.scene().pieces.status(*id);
                assert_eq!(status, PieceStatus::Ok, "{what}: {id:?}");
            }
            engine.submit(Command::SelectCurve { id: end });
            settle(&mut engine);
            assert_eq!(
                engine.interaction().cuff.map(|c| c.curve),
                Some(end),
                "{what}"
            );
            let (gesture, height) = (GestureId(7), Some(60.0));
            engine.submit(Command::SetCuff {
                curve: end,
                mm: height,
                gesture,
            });
            engine.submit(Command::EndGesture { gesture });
            settle(&mut engine);
            let (status, _) = engine.scene().pieces.status(sleeve);
            assert_eq!(status, PieceStatus::Ok, "{what} with its cuff");
            let cuffs = &engine.scene().pattern.view().cuffs;
            let [cuff] = cuffs[..] else {
                panic!("{what}: {cuffs:?}");
            };
            assert_eq!(cuff.problem, None, "{what}");
            assert!(cuff.pair, "{what}: on both arms");
        }
    }
}

#[test]
fn a_leg_ends_at_the_knee_or_at_the_ankle() {
    for size in SIZES {
        let mut engine = at_size(size);
        let ends = [RefLineKey::KneeL, RefLineKey::AnkleL];
        let [top, end] = ends.map(|key| trace(&mut engine, key));
        let centres = ends.map(|key| centre(&engine, key));
        let leg = sew(&mut engine, top, end, centres);
        assert_eq!(engine.pieces_view().pieces.len(), 1, "{size}");
        let (status, _) = engine.scene().pieces.status(leg);
        assert_eq!(status, PieceStatus::Ok, "{size}");
    }
}

/// The traced side ends on the ring of the knee: the two are tied, whichever comes first.
#[test]
fn the_side_reaches_the_ring_of_the_knee() {
    use RefLineKey::{KneeL, SideL};
    for size in SIZES {
        for order in [[SideL, KneeL], [KneeL, SideL]] {
            let mut engine = at_size(size);
            let curves = order.map(|key| trace(&mut engine, key));
            let lines = &engine.document().lines;
            let [a, b] = curves.map(|id| lines.curve(id).expect("a line").nodes.to_vec());
            assert!(a.iter().any(|n| b.contains(n)), "{order:?} at {size}");
        }
    }
}

/// The bone of the wrist and its ring are told apart by a finger, and the elbow lies on its own.
#[test]
fn the_rings_pass_by_their_landmarks() {
    let engine = at_size(44);
    let body = &engine.scene().body;
    for (key, line, most) in [
        (LandmarkKey::ElbowL, RefLineKey::ElbowL, 5.0),
        (LandmarkKey::ElbowR, RefLineKey::ElbowR, 5.0),
        (LandmarkKey::WristL, RefLineKey::WristL, 14.0),
        (LandmarkKey::WristR, RefLineKey::WristR, 14.0),
    ] {
        let at = body.landmark(key);
        let points = body.ref_line(line).points.iter();
        let far = points.map(|p| p.distance(at)).fold(f32::MAX, f32::min);
        assert!(far < most, "{line:?}: {far} mm");
    }
}

/// Without the mirror each side is traced on its own.
#[test]
fn without_the_mirror_each_side_has_its_own() {
    let mut engine = at_size(44);
    let (edit, gesture) = (Edit::SetSymmetry { on: false }, None);
    engine.submit(Command::Edit { edit, gesture });
    settle(&mut engine);
    for key in RefLineKey::LIMBS {
        trace(&mut engine, key);
    }
    assert_eq!(engine.document().lines.curves().count(), 8);
}
