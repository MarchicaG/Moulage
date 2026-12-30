//! Lines on the body for tests, benchmarks and the `snapshot` example, built with the edits
//! the line tool will produce (`Engine::apply_line_edit`), on the body's references.
//!
//! Shared by path (`#[path = ".../tests/common/lines.rs"] mod lines;`): the tests of
//! `mou-core`, `examples/snapshot.rs` and `benches/benches/scene.rs`.
#![allow(dead_code)]

use glam::Vec3A;
use mou_core::scene::{anchor, path_point_anchor};
use mou_core::{
    Anchor, CurveId, CurveKind, Edit, EditLabel, Engine, GestureId, LandmarkKey, NodeId, RefLineKey,
};

/// The anchor of the landmark `key`.
pub fn landmark(engine: &Engine, key: LandmarkKey) -> Anchor {
    let body = &engine.scene().body;
    let point = body
        .asset()
        .refs
        .landmark(key.to_mesh())
        .expect("the body has every landmark");
    anchor(point)
}

/// The anchor of point `index` of the reference line `key`.
pub fn line_point(engine: &Engine, key: RefLineKey, index: usize) -> Anchor {
    let body = &engine.scene().body;
    let path = body
        .ref_path(key)
        .expect("the body has every reference line");
    path_point_anchor(body.topology(), &path.points[index]).expect("a point of the body")
}

/// Number of points of the reference line `key`.
pub fn line_len(engine: &Engine, key: RefLineKey) -> usize {
    engine.scene().body.ref_line(key).points.len()
}

/// The anchor at `fraction` (0 to 1) of the points of the reference line `key`.
pub fn line_at(engine: &Engine, key: RefLineKey, fraction: f64) -> Anchor {
    let last = line_len(engine, key) - 1;
    // Fractions in 0..=1 of a few hundred points.
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    let index = (fraction.clamp(0.0, 1.0) * last as f64).round() as usize;
    line_point(engine, key, index)
}

/// A new node at `at`.
pub fn add_node(engine: &mut Engine, at: Anchor) -> NodeId {
    let id = engine.new_node_id().expect("ids left");
    engine
        .apply_line_edit(Edit::AddNode { id, at }, None, EditLabel::DrawLine)
        .expect("a valid node");
    id
}

/// A new curve through new nodes at `anchors`; `closed` repeats the first node at the end.
pub fn add_curve(
    engine: &mut Engine,
    kind: CurveKind,
    anchors: &[Anchor],
    closed: bool,
) -> (CurveId, Vec<NodeId>) {
    let mut nodes: Vec<NodeId> = anchors.iter().map(|&at| add_node(engine, at)).collect();
    if closed {
        nodes.push(nodes[0]);
    }
    let id = engine.new_curve_id().expect("ids left");
    engine
        .apply_line_edit(
            Edit::AddCurve {
                id,
                kind,
                nodes: nodes.clone(),
            },
            None,
            EditLabel::DrawLine,
        )
        .expect("a valid curve");
    (id, nodes)
}

/// Moves node `id` to `at` as part of the drag `gesture`.
pub fn move_node(engine: &mut Engine, id: NodeId, at: Anchor, gesture: u32) {
    engine
        .apply_line_edit(
            Edit::MoveNode { id, at },
            Some(GestureId(gesture)),
            EditLabel::MoveNode,
        )
        .expect("a valid move");
}

/// The point of the waist line under the bust point of side `left`: the front point closest
/// to it across.
pub fn waist_under_bust(engine: &Engine, left: bool) -> Anchor {
    let body = &engine.scene().body;
    let apex = body.landmark(if left {
        LandmarkKey::BustApexL
    } else {
        LandmarkKey::BustApexR
    });
    let waist = body.ref_line(RefLineKey::Waist).points;
    let index = waist
        .iter()
        .enumerate()
        .filter(|(_, p)| p.z > 0.0)
        .min_by(|(_, a), (_, b)| (a.x - apex.x).abs().total_cmp(&(b.x - apex.x).abs()))
        .map(|(i, _)| i)
        .expect("the waist has a front");
    line_point(engine, RefLineKey::Waist, index)
}

/// A princess line of side `left`: from the middle of the shoulder line through the bust
/// point to the waist under it, soft. Returns the curve and its three nodes.
pub fn princess(engine: &mut Engine, left: bool) -> (CurveId, Vec<NodeId>) {
    let (shoulder, apex) = if left {
        (RefLineKey::ShoulderLineL, LandmarkKey::BustApexL)
    } else {
        (RefLineKey::ShoulderLineR, LandmarkKey::BustApexR)
    };
    let anchors = [
        line_at(engine, shoulder, 0.5),
        landmark(engine, apex),
        waist_under_bust(engine, left),
    ];
    add_curve(engine, CurveKind::Spline, &anchors, false)
}

/// A closed soft curve through `nodes` points spread along the reference line `key`.
pub fn girth(engine: &mut Engine, key: RefLineKey, nodes: u32) -> (CurveId, Vec<NodeId>) {
    let anchors: Vec<Anchor> = (0..nodes)
        .map(|k| line_at(engine, key, f64::from(k) / f64::from(nodes)))
        .collect();
    add_curve(engine, CurveKind::Spline, &anchors, true)
}

/// Ten curves of both kinds, open and closed: two princess lines, four girths, the centre
/// front, two side lines and a shoulder seam.
pub fn ten_curves(engine: &mut Engine) -> Vec<(CurveId, Vec<NodeId>)> {
    let mut curves = vec![princess(engine, true), princess(engine, false)];
    for key in [
        RefLineKey::Bust,
        RefLineKey::Underbust,
        RefLineKey::Waist,
        RefLineKey::Hips,
    ] {
        curves.push(girth(engine, key, 6));
    }
    let centre = [
        line_at(engine, RefLineKey::CenterFront, 0.1),
        line_at(engine, RefLineKey::CenterFront, 0.9),
    ];
    curves.push(add_curve(engine, CurveKind::Geodesic, &centre, false));
    for key in [RefLineKey::SideL, RefLineKey::SideR] {
        let side = [
            line_at(engine, key, 0.05),
            line_at(engine, key, 0.5),
            line_at(engine, key, 0.95),
        ];
        curves.push(add_curve(engine, CurveKind::Geodesic, &side, false));
    }
    let shoulder = [
        landmark(engine, LandmarkKey::NeckSideL),
        landmark(engine, LandmarkKey::ShoulderL),
    ];
    curves.push(add_curve(engine, CurveKind::Geodesic, &shoulder, false));
    curves
}

/// `count` anchors of the bust line around the bust point of side `left`, in order across
/// it: where a drag of the middle node of a princess line goes.
pub fn across_bust(engine: &Engine, left: bool, count: usize) -> Vec<Anchor> {
    let body = &engine.scene().body;
    let apex = body.landmark(if left {
        LandmarkKey::BustApexL
    } else {
        LandmarkKey::BustApexR
    });
    let bust = body.ref_line(RefLineKey::Bust).points;
    let centre = bust
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| a.distance(apex).total_cmp(&b.distance(apex)))
        .map(|(i, _)| i)
        .expect("the bust line has points");
    let first = centre.saturating_sub(count / 2);
    (first..first + count)
        .map(|i| line_point(engine, RefLineKey::Bust, i % bust.len()))
        .collect()
}

/// The point of the torso at height `y` (mm) seen from its axis at `angle_deg` around it
/// (0 the front, 90 the side of +x, 180 the back): the first hit of a ray from the middle of
/// the torso at that height, so that the arms never stand in the way.
pub fn torso_point(engine: &Engine, y: f32, angle_deg: f32) -> Anchor {
    let body = &engine.scene().body;
    let hit = |origin: Vec3A, dir: Vec3A| {
        body.raycast(&mou_math::Ray::new(origin, dir), f32::INFINITY)
            .expect("the ray hits the torso")
    };
    let front = hit(Vec3A::new(0.0, y, 1000.0), Vec3A::NEG_Z)
        .point
        .position(body.surface().topo, body.surface().pos);
    let back = hit(Vec3A::new(0.0, y, -1000.0), Vec3A::Z)
        .point
        .position(body.surface().topo, body.surface().pos);
    let centre = Vec3A::new(0.0, y, f32::midpoint(front.z, back.z));
    let a = angle_deg.to_radians();
    anchor(hit(centre, Vec3A::new(a.sin(), 0.0, a.cos())).point)
}

/// The mean height of the reference line `key`, mm.
pub fn line_height(engine: &Engine, key: RefLineKey) -> f32 {
    let points = engine.scene().body.ref_line(key).points;
    #[allow(clippy::cast_precision_loss)]
    let n = points.len().max(1) as f32;
    points.iter().map(|p| p.y).sum::<f32>() / n
}

/// The angles of the verticals of [`torso_grid`], degrees.
pub const GRID_ANGLES: [f32; 8] = [0.0, 40.0, 90.0, 140.0, 180.0, 220.0, 270.0, 320.0];

/// A grid on the torso: the four girths of bust, underbust, waist and hips, and eight
/// verticals around it from above the bust to below the hips (geodesics through three nodes,
/// at [`GRID_ANGLES`]). Three bands by eight: 24 regions, each a disc. Returns a seed in
/// each, band after band from the top, sector after sector around.
pub fn torso_grid(engine: &mut Engine) -> Vec<Anchor> {
    let keys = [
        RefLineKey::Bust,
        RefLineKey::Underbust,
        RefLineKey::Waist,
        RefLineKey::Hips,
    ];
    for key in keys {
        girth(engine, key, 8);
    }
    let heights = keys.map(|k| line_height(engine, k));
    let (top, bottom) = (heights[0] + 40.0, heights[3] - 50.0);
    let middle = f32::midpoint(heights[1], heights[2]);
    for angle in GRID_ANGLES {
        let nodes = [top, middle, bottom].map(|y| torso_point(engine, y, angle));
        add_curve(engine, CurveKind::Geodesic, &nodes, false);
    }
    let mut seeds = Vec::new();
    for band in heights.windows(2) {
        let y = f32::midpoint(band[0], band[1]);
        for (k, &angle) in GRID_ANGLES.iter().enumerate() {
            let next = GRID_ANGLES.get(k + 1).copied().unwrap_or(360.0);
            seeds.push(torso_point(engine, y, f32::midpoint(angle, next)));
        }
    }
    seeds
}
