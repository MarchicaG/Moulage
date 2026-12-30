//! A top and a skirt that do not touch, each on its own body with the ease (`scene::hang`,
//! "Garments apart"): dragging a border of one past the strip between them does not move it onto
//! the body of the other, and a node is taken where it is drawn.
#![cfg(not(target_arch = "wasm32"))]

#[allow(dead_code)]
#[path = "common/apart.rs"]
mod apart;
#[allow(dead_code)]
#[path = "../examples/make_golden.rs"]
mod make_golden;

use apart::{GAP_MM, two};
use glam::{Vec2, Vec3, Vec3A};
use mou_core::{
    Command, CurveId, Edit, Engine, GestureId, Hit, Mode, NodeId, PointerDevice, PointerPhase,
    PointerRole, ViewPreset, hit_test,
};

const VIEWPORT: Vec2 = Vec2::new(3000.0, 3000.0);

fn worn(view: ViewPreset) -> Engine {
    let mut e = Engine::new();
    e.set_viewport(VIEWPORT.x, VIEWPORT.y, 1.0);
    e.submit(Command::LoadDocument { json: two().0 });
    e.submit(Command::Edit {
        edit: Edit::SetEase { mm: 20.0 },
        gesture: None,
    });
    e.submit(Command::SetMode { mode: Mode::Lines });
    e.submit(Command::CameraView { view });
    e.settle();
    assert_eq!(e.scene().body.garments(), 2);
    e
}

/// Where `node` is drawn, in the document and on screen, CSS px.
fn drawn(e: &Engine, node: NodeId) -> (Vec3A, Vec2) {
    let body = &e.scene().body;
    let at = e.document().lines.node(node).expect("a node");
    let on = body.positions_of(body.garment_of_node(node, at));
    let point = body.surface_point(at).expect("on the body");
    let p = point.position(body.topology(), on);
    let camera = e.camera();
    let view_proj = camera.proj(e.viewport().aspect()) * camera.view();
    let (px, _) = mou_math::project_to_px(view_proj, Vec3::from(p), VIEWPORT).expect("in view");
    (p, px)
}

/// The garment and the points of line `id` as drawn.
fn line(e: &Engine, id: CurveId) -> (u32, Vec<Vec3A>) {
    let curve = e.scene().curves.get(id).expect("a line");
    (curve.garment(), curve.polyline().points.to_vec())
}

/// Drags `node`, of line `id`, down by `by` mm in steps of 2; its line and the node are of
/// `garment` all along, and the line goes no farther than the node.
fn drag(id: CurveId, node: NodeId, by: f32, garment: u32) {
    let mut e = worn(ViewPreset::Front);
    let start = drawn(&e, node).1;
    let px_per_mm = {
        let (camera, p) = (*e.camera(), drawn(&e, node).0);
        let view_proj = camera.proj(e.viewport().aspect()) * camera.view();
        let px = |p| {
            mou_math::project_to_px(view_proj, Vec3::from(p), VIEWPORT)
                .expect("seen")
                .0
        };
        px(p).distance(px(p + Vec3A::Y))
    };
    assert_eq!(line(&e, id).0, garment);
    let mut before = line(&e, id).1;
    let mut node_at = drawn(&e, node).0;
    let mut left = false;
    // A drag moves the node a tap selected.
    for phase in [PointerPhase::Down, PointerPhase::Up] {
        e.submit(Command::Pointer {
            phase,
            x_px: start.x,
            y_px: start.y,
            role: PointerRole::Tool,
            device: PointerDevice::Mouse,
            gesture: GestureId(49),
        });
    }
    e.process();
    let mut send = |e: &mut Engine, phase, dy: f32| {
        e.submit(Command::Pointer {
            phase,
            x_px: start.x,
            y_px: start.y + dy,
            role: PointerRole::Tool,
            device: PointerDevice::Mouse,
            gesture: GestureId(50),
        });
        e.process();
        e.update_graph();
        let at = e.document().lines.node(node).expect("a node");
        let body = &e.scene().body;
        let (on, points) = line(e, id);
        if phase != PointerPhase::Up {
            left |= body.garment_at(at) != garment;
            assert_eq!(on, garment, "{dy} px: the line changes body");
            assert_eq!(body.garment_of_node(node, at), garment, "{dy} px");
        }
        // As far from the line of the step before as the node went, which may snap, and no more.
        let now = drawn(e, node).0;
        let went = now.distance(node_at);
        node_at = now;
        let far = points.iter().map(|p| {
            let to = |w: &[Vec3A]| {
                let d = w[1] - w[0];
                let t = (*p - w[0]).dot(d) / d.length_squared().max(1e-9);
                p.distance(w[0] + d * t.clamp(0.0, 1.0))
            };
            before.windows(2).map(to).fold(f32::INFINITY, f32::min)
        });
        let far = far.fold(0.0, f32::max);
        if phase != PointerPhase::Up {
            assert!(
                far < went + 1.0,
                "{dy} px: the node goes {went} mm, the line {far}"
            );
        }
        before = points;
    };
    send(&mut e, PointerPhase::Down, 0.0);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let steps = (by.abs() / 2.0) as u16;
    for k in 1..=steps {
        let dy = 2.0 * f32::from(k) * by.signum() * px_per_mm;
        send(&mut e, PointerPhase::Move, dy);
    }
    send(&mut e, PointerPhase::Up, by * px_per_mm);
    assert!(left, "the drag never leaves the garment");
    // Then each line is on the body of the garment its nodes are of now.
    e.settle();
    let curve = e.document().lines.curve(id).expect("a line");
    let body = &e.scene().body;
    let nodes = curve.nodes.to_vec();
    let on: Vec<u32> = (nodes.iter())
        .map(|&id| body.garment_at(e.document().lines.node(id).expect("a node")))
        .collect();
    let same = on.iter().all(|&g| g == on[0]);
    assert_eq!(line(&e, id).0, if same { on[0] } else { 0 });
}

/// The lines round of the document, those with a node on the front centre, from the top: the
/// line and that node.
fn rounds(e: &Engine) -> Vec<(CurveId, NodeId, f32)> {
    let lines = &e.document().lines;
    let mut out: Vec<_> = (lines.curves())
        .filter_map(|c| {
            let ends = [*c.nodes.first()?, *c.nodes.last()?].map(|id| (id, drawn(e, id).0));
            let [front, back] = ends;
            // From the front centre to the back one.
            let round = front.1.x.abs() < 1.0 && back.1.x.abs() < 1.0;
            round.then_some((c.id, front.0, front.1.y))
        })
        .collect();
    out.sort_by(|a, b| b.2.total_cmp(&a.2));
    out
}

#[test]
fn a_border_dragged_past_the_strip_stays_on_its_body() {
    let e = worn(ViewPreset::Front);
    let rounds = rounds(&e);
    // The hem of the top, then the rim of the skirt.
    let k = (rounds.windows(2))
        .position(|w| (w[0].2 - w[1].2 - GAP_MM).abs() < 8.0)
        .expect("the strip");
    let (hem, rim) = (rounds[k], rounds[k + 1]);
    drag(hem.0, hem.1, 1.6 * GAP_MM, 1);
    drag(rim.0, rim.1, -1.6 * GAP_MM, 0);
}

#[test]
fn a_node_is_taken_where_it_is_drawn() {
    for view in [ViewPreset::Left, ViewPreset::Front, ViewPreset::Back] {
        let e = worn(view);
        let (lines, body) = (&e.document().lines, &e.scene().body);
        let mut apart = 0.0_f32;
        let mut seen = 0;
        for (&id, &at) in lines.node_ids().iter().zip(lines.node_anchors()) {
            let (p, px) = drawn(&e, id);
            let garment = body.garment_of_node(id, at);
            // In sight: nothing of the surface it is drawn on is before it.
            let eye = Vec3A::from(e.camera().eye());
            let to = p - eye;
            let ray = mou_math::Ray::new(eye, to);
            if body.raycast_on(garment, &ray, to.length() - 1.0).is_some() {
                continue;
            }
            seen += usize::from(garment == 1);
            let point = body.surface_point(at).expect("on the body");
            let working = point.position(body.topology(), body.positions());
            apart = apart.max(working.distance(p));
            let hit = hit_test(
                e.scene(),
                lines,
                e.camera(),
                px,
                VIEWPORT,
                PointerDevice::Mouse,
            );
            assert_eq!(hit, Hit::Node(id), "{view:?}, {p}");
        }
        assert!(seen > 0, "{view:?}: no node of the top");
        println!("{view:?}: {seen} nodes of the top, up to {apart} mm from the working surface");
    }
}
