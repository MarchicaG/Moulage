//! The scenario of the M1 criterion (plan M1, section 1, point 4): a princess line made with
//! two strokes of the line tool, as `Pointer` commands against the engine with the front
//! camera. Stroke 1 draws a line from the middle of the left shoulder line down to the
//! waist line under the bust point; a tap on it (a drag moves only what a tap selected), then
//! stroke 2 bends it onto the bust point. Then, for every
//! size of the table, the line stays on the body as it was drawn: a valid surface path, the
//! same anchors, its ends on the shoulder and waist lines, its middle node on the bust point,
//! and a length that grows with the size.

#[path = "common/lines.rs"]
mod lines;

use glam::{Vec2, Vec3A};
use mou_core::{
    Anchor, Command, CurveId, CurveKind, EditLabel, Engine, GestureId, LandmarkKey, Mode,
    PointerDevice, PointerPhase, PointerRole, RefLineKey, SnapKey,
};
use mou_mesh::body::SIZES_IT;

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

/// One gesture of the pen from `from` to `to`, a move per frame. Returns what the snap chip
/// showed at the `down` and just before the `up`.
fn stroke(
    engine: &mut Engine,
    from: Vec2,
    to: Vec2,
    gesture: u32,
) -> (Option<SnapKey>, Option<SnapKey>) {
    pointer(engine, PointerPhase::Down, from, gesture);
    engine.process();
    let at_down = engine.interaction().snap;
    for k in 1..=12_u8 {
        let at = from.lerp(to, f32::from(k) / 12.0);
        pointer(engine, PointerPhase::Move, at, gesture);
        engine.process();
    }
    let at_up = engine.interaction().snap;
    pointer(engine, PointerPhase::Up, to, gesture);
    engine.process();
    (at_down, at_up)
}

/// Distance from `p` to the polyline `points` (closed: the last point joins the first), mm.
fn distance_to(points: &[Vec3A], closed: bool, point: Vec3A) -> f32 {
    let count = points.len();
    let segments = if closed { count } else { count - 1 };
    (0..segments)
        .map(|i| {
            let (start, end) = (points[i], points[(i + 1) % count]);
            let along = end - start;
            let t = ((point - start).dot(along) / along.length_squared().max(f32::MIN_POSITIVE))
                .clamp(0.0, 1.0);
            point.distance(start + along * t)
        })
        .fold(f32::INFINITY, f32::min)
}

/// The two gestures; returns the curve and the anchors of its three nodes.
fn draw_princess(engine: &mut Engine) -> (CurveId, [Anchor; 3]) {
    // Gesture 1: from the middle of the shoulder line to the waist under the bust point.
    let shoulder = position(
        &*engine,
        lines::line_at(&*engine, RefLineKey::ShoulderLineL, 0.5),
    );
    let waist = position(&*engine, lines::waist_under_bust(&*engine, true));
    let from = px_of(&*engine, shoulder) + Vec2::new(1.0, 1.0);
    // Released just off the waist line under the bust point. Seen from the front with the
    // whole body in view, the side point of the waist is 8.5 px away: on the line, not on
    // the landmark, whose radius is half the snap radius (decision "Aggancio a corpo intero").
    let to = px_of(&*engine, waist) + Vec2::new(-1.0, 2.0);
    let side = px_of(
        &*engine,
        engine.scene().body.landmark(LandmarkKey::WaistSideL),
    );
    let pen = mou_core::tool::consts::PEN;
    assert!(
        to.distance(side) > pen.landmark_px + 3.0,
        "the release is far from the side point of the waist: {} px",
        to.distance(side)
    );
    let (start, end) = stroke(engine, from, to, 1);
    assert_eq!(
        start,
        Some(SnapKey::RefLine {
            key: RefLineKey::ShoulderLineL
        })
    );
    assert_eq!(
        end,
        Some(SnapKey::RefLine {
            key: RefLineKey::Waist
        })
    );
    let curve = {
        let lines = &engine.document().lines;
        assert_eq!(lines.curve_count(), 1);
        lines.curve_ids()[0]
    };

    // Stroke 2, after a tap: bend it from the point nearest to the bust point onto the bust point.
    let apex = engine.scene().body.landmark(LandmarkKey::BustApexL);
    let apex_px = px_of(&*engine, apex);
    let grab = {
        let points = engine
            .scene()
            .curves
            .get(curve)
            .expect("derived")
            .polyline()
            .points;
        let nearest = points
            .iter()
            .map(|&p| px_of(&*engine, p))
            .min_by(|a, b| a.distance(apex_px).total_cmp(&b.distance(apex_px)))
            .expect("points");
        // Farther than the radius of a landmark: the bend really moves the line onto it.
        assert!(
            nearest.distance(apex_px) > 1.5 * pen.landmark_px,
            "the straight line does not pass on the bust point already: {} px",
            nearest.distance(apex_px)
        );
        nearest
    };
    pointer(engine, PointerPhase::Down, grab, 3);
    pointer(engine, PointerPhase::Up, grab, 3);
    engine.process();
    let (_, end) = stroke(engine, grab, apex_px, 2);
    assert_eq!(
        end,
        Some(SnapKey::Landmark {
            key: LandmarkKey::BustApexL
        })
    );

    // Two strokes, two undo steps, one curve through three nodes.
    let history = engine.history();
    assert_eq!(history.undo_steps(), 2);
    assert_eq!(history.undo_label(), Some(EditLabel::BendLine));
    assert!(history.verify(engine.document()));
    let lines = &engine.document().lines;
    lines.check_invariants().expect("invariants");
    let princess = lines.curve(curve).expect("the princess line");
    assert_eq!(princess.kind, CurveKind::Spline);
    assert_eq!(princess.nodes.len(), 3, "{:?}", princess.nodes);
    let nodes = [0, 1, 2].map(|k| lines.node(princess.nodes[k]).expect("node"));
    assert_eq!(
        nodes[1],
        lines::landmark(engine, LandmarkKey::BustApexL),
        "the middle node is the bust point's anchor"
    );
    (curve, nodes)
}

#[test]
fn the_princess_line_takes_two_strokes_and_follows_every_size() {
    let mut engine = Engine::new();
    engine.submit(Command::SetMode { mode: Mode::Lines });
    engine.process();
    let (curve, nodes) = draw_princess(&mut engine);
    let lines = engine.document().lines.clone();

    let mut lengths = Vec::new();
    let mut worst = [0.0_f32; 3];
    for row in &SIZES_IT {
        engine.submit(Command::ApplySize {
            size: row.size,
            gesture: GestureId(100 + row.size),
        });
        engine.process();
        let size = row.size;
        assert_eq!(engine.document().lines, lines, "size {size}: same anchors");
        assert_eq!(engine.curves_pending(), 0, "no clock: every curve exact");

        let body = &engine.scene().body;
        let surface = body.surface();
        let derived = engine.scene().curves.get(curve).expect("derived");
        assert!(
            derived.error().is_none(),
            "size {size}: {:?}",
            derived.error()
        );
        assert!(!derived.stale(), "size {size}");
        let path = derived.path();
        path.path
            .validate(surface.topo)
            .unwrap_or_else(|err| panic!("size {size}: invalid path: {err:?}"));
        assert!(!path.path.closed);

        let ends = [nodes[0], nodes[2]].map(|at| position(&engine, at));
        let shoulder_line = body.ref_line(RefLineKey::ShoulderLineL);
        let top = distance_to(shoulder_line.points, shoulder_line.closed, ends[0]);
        assert!(
            top < 0.5,
            "size {size}: top end {top} mm off the shoulder line"
        );
        let waist_line = body.ref_line(RefLineKey::Waist);
        let bottom = distance_to(waist_line.points, waist_line.closed, ends[1]);
        assert!(
            bottom < 0.5,
            "size {size}: bottom end {bottom} mm off the waist line"
        );
        let middle = position(&engine, nodes[1]).distance(body.landmark(LandmarkKey::BustApexL));
        assert!(
            middle < 1e-3,
            "size {size}: middle node {middle} mm off the bust point"
        );
        // The path goes through its nodes.
        let polyline = derived.polyline().points;
        for (k, &index) in path.node_index.iter().enumerate() {
            let p = polyline[index as usize % polyline.len()];
            let d = p.distance(position(&engine, nodes[k]));
            assert!(d < 1e-3, "size {size}: node {k} {d} mm off the path");
        }
        lengths.push((size, derived.length_mm()));
        for (w, d) in worst.iter_mut().zip([top, bottom, middle]) {
            *w = w.max(d);
        }
    }
    assert!(
        lengths.windows(2).all(|w| w[1].1 > w[0].1),
        "the length grows with the size: {lengths:?}"
    );
    eprintln!("princess length by size, mm: {lengths:?}");
    eprintln!(
        "largest distance to the shoulder line, the waist line, the bust point, mm: {worst:?}"
    );
}
