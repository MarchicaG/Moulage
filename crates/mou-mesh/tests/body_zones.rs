//! Tests of the body zones (task M2-T02, decision D33): the flags, and the
//! zones of the versioned asset `assets/body/female-v1.moubody`.
//!
//! The zones are judged by eye on the control images of `build_body
//! --zones`; here is what must hold for them to be usable: every zone in
//! one piece per side, left and right alike, the limits where the recipes
//! put them, nothing of head, hands and feet left wearable, nothing of
//! trunk and legs taken away.

#![cfg(feature = "body")]
// Exact comparisons are the point.
#![allow(clippy::float_cmp)]

use std::collections::HashMap;

use glam::DVec3;
use mou_mesh::body::recipes::RecipeError;
use mou_mesh::body::zones::{FaceZone, body_zones};
use mou_mesh::body::{BodyAsset, BodyRefs, LandmarkKey, RefLineKey};
use mou_mesh::{FaceId, HalfEdgeId, PathPoint, SurfacePath, VertexId};
use proptest::prelude::*;

/// The asset under version control.
const ASSET: &[u8] = include_bytes!("../../../assets/body/female-v1.moubody");

/// The topology of a published body never changes (decision D17): the zones
/// are one more chunk of the same body.
const FEMALE_V1_TOPOLOGY_HASH: u64 = 0x078e_57a6_600d_6b4b;

/// Height of the ankle joints of the female body, mm: the centre of the
/// joint cube `joint-l-ankle` of `base.obj`, as the converter computes it.
const ANKLE_HEIGHT_MM: f64 = 68.225_833;

/// The four zones.
const ZONES: [FaceZone; 4] = [
    FaceZone::HEAD,
    FaceZone::HAND,
    FaceZone::FOOT,
    FaceZone::ARM,
];

/// A limit between zones runs along edges of faces that the ring or the
/// plane of the recipe passes through: it is never farther from it than the
/// size of a face. Longest edge on the limits of this body: under 25 mm.
const LIMIT_SLACK_MM: f64 = 25.0;

/// Margin, mm, by which a vertex must be past a limit to be asked to be in
/// the zone: more than the size of the faces there.
const DEEP_MM: f64 = 25.0;

/// Vertices where, by the review of M1, a correct geodesic folds by almost
/// 180°; with their mirror images they must be out of the wearable body.
const FOLD_VERTICES: [u32; 2] = [5866, 12463];

fn body() -> BodyAsset {
    BodyAsset::decode(ASSET).expect("the versioned asset decodes")
}

fn mirror(p: DVec3) -> DVec3 {
    DVec3::new(-p.x, p.y, p.z)
}

/// The asset with what the tests ask of it.
struct Body {
    asset: BodyAsset,
    points: Vec<DVec3>,
}

impl Body {
    fn new() -> Self {
        let asset = body();
        let points = asset.neutral.iter().map(|p| p.as_dvec3()).collect();
        Self { asset, points }
    }

    fn at(&self, key: LandmarkKey) -> DVec3 {
        let (topo, pos) = (&self.asset.topology, &self.asset.neutral);
        self.asset
            .refs
            .landmark_position(key, topo, pos)
            .expect("the landmark exists")
    }

    fn line(&self, key: RefLineKey) -> &SurfacePath {
        self.asset.refs.line(key).expect("the line exists")
    }

    fn ring_points(&self, key: RefLineKey) -> Vec<DVec3> {
        let (topo, pos) = (&self.asset.topology, &self.asset.neutral);
        let mut points: Vec<DVec3> = self
            .line(key)
            .points
            .iter()
            .map(|p| p.position_f64(topo, pos))
            .collect();
        points.push(points[0]);
        points
    }

    fn zone(&self, face: FaceId) -> FaceZone {
        self.asset.zones[face.index()]
    }

    fn faces(&self) -> impl Iterator<Item = FaceId> + '_ {
        (0..self.asset.topology.face_count()).map(FaceId)
    }

    fn face_points(&self, face: FaceId) -> [DVec3; 3] {
        self.asset
            .topology
            .face_vertices(face)
            .map(|v| self.points[v.index()])
    }

    /// The faces round a vertex.
    fn fan(&self, v: VertexId) -> Vec<FaceId> {
        self.asset
            .topology
            .outgoing(v)
            .map(HalfEdgeId::face)
            .collect()
    }

    /// The faces a point of a path lies on.
    fn faces_at(&self, point: &PathPoint) -> Vec<FaceId> {
        let topo = &self.asset.topology;
        match *point {
            PathPoint::Vertex(v) => self.fan(v),
            PathPoint::Edge { edge, .. } => {
                let h = edge.halfedge();
                let twin = topo.twin(h).expect("the body is closed");
                vec![h.face(), twin.face()]
            }
            PathPoint::Face(p) => vec![p.face],
        }
    }

    /// Signed distance of the points beyond the wrist of the side `sign`
    /// (+1 the body's left): the plane of the recipe.
    fn past_wrist(&self, sign: f64) -> impl Fn(DVec3) -> f64 {
        let side = |p: DVec3| DVec3::new(p.x * sign, p.y, p.z);
        let (wrist, elbow) = (self.at(LandmarkKey::WristL), self.at(LandmarkKey::ElbowL));
        let (origin, normal) = (side(wrist), side((wrist - elbow).normalize()));
        move |p| normal.dot(p - origin)
    }

    /// The groups of faces of `zone` joined across edges, as lists of faces.
    fn components(&self, zone: FaceZone) -> Vec<Vec<FaceId>> {
        let topo = &self.asset.topology;
        let mut seen = vec![false; self.asset.zones.len()];
        let mut out = Vec::new();
        for start in self.faces().filter(|f| self.zone(*f) == zone) {
            if seen[start.index()] {
                continue;
            }
            seen[start.index()] = true;
            let (mut group, mut stack) = (Vec::new(), vec![start]);
            while let Some(face) = stack.pop() {
                group.push(face);
                for corner in 0..3 {
                    let twin = topo.twin(topo.halfedge(face, corner));
                    let next = twin.expect("the body is closed").face();
                    if self.zone(next) == zone && !seen[next.index()] {
                        seen[next.index()] = true;
                        stack.push(next);
                    }
                }
            }
            out.push(group);
        }
        out
    }

    /// The edges between a face of `zone` and a face that is not, as pairs
    /// of end points.
    fn limit_of(&self, zone: FaceZone) -> Vec<[DVec3; 2]> {
        let topo = &self.asset.topology;
        let mut out = Vec::new();
        for edge in topo.edges() {
            let h = edge.halfedge();
            let twin = topo.twin(h).expect("the body is closed");
            if (self.zone(h.face()) == zone) != (self.zone(twin.face()) == zone) {
                out.push(topo.edge_vertices(edge).map(|v| self.points[v.index()]));
            }
        }
        out
    }
}

fn distance_to_segment(p: DVec3, a: DVec3, b: DVec3) -> f64 {
    let ab = b - a;
    let t = ((p - a).dot(ab) / ab.length_squared()).clamp(0.0, 1.0);
    let foot = if t.is_finite() { a + ab * t } else { a };
    p.distance(foot)
}

fn distance_to_polyline(p: DVec3, points: &[DVec3]) -> f64 {
    points
        .windows(2)
        .map(|w| distance_to_segment(p, w[0], w[1]))
        .fold(f64::INFINITY, f64::min)
}

// ---------------------------------------------------------------------------
// The flags
// ---------------------------------------------------------------------------

#[test]
fn flags_have_stable_bits() {
    assert_eq!(FaceZone::NONE.bits(), 0);
    assert_eq!(FaceZone::HEAD.bits(), 1);
    assert_eq!(FaceZone::HAND.bits(), 2);
    assert_eq!(FaceZone::FOOT.bits(), 4);
    assert_eq!(FaceZone::ARM.bits(), 8);
    assert_eq!(FaceZone::NOT_WEARABLE.bits(), 7);
    assert_eq!(FaceZone::ALL.bits(), 15);
    assert_eq!(FaceZone::default(), FaceZone::NONE);
    assert_eq!(std::mem::size_of::<FaceZone>(), 1);

    assert!(FaceZone::NONE.is_wearable());
    assert!(FaceZone::ARM.is_wearable());
    for zone in [FaceZone::HEAD, FaceZone::HAND, FaceZone::FOOT] {
        assert!(!zone.is_wearable(), "{zone:?}");
        // One forbidden face is enough to spoil a region.
        assert!(!zone.union(FaceZone::ARM).is_wearable());
        assert!(!zone.union(FaceZone::NONE).is_wearable());
    }
    for zone in ZONES {
        assert!(zone.is_single() && zone.intersects(zone) && zone.intersects(FaceZone::ALL));
        assert!(!zone.intersects(FaceZone::NONE));
        assert_eq!(FaceZone::from_bits(zone.bits()), Some(zone));
    }
    assert!(FaceZone::NONE.is_single());
    assert!(!FaceZone::ALL.is_single() && !FaceZone::NOT_WEARABLE.is_single());
    assert_eq!(FaceZone::from_bits(16), None);
    assert_eq!(FaceZone::from_bits(0xff), None);

    // The zones of a region: sleeve and hand of one side.
    let zones = [FaceZone::NONE, FaceZone::ARM, FaceZone::HAND];
    let of = |faces: &[u32]| FaceZone::of_faces(&zones, faces.iter().map(|f| FaceId(*f)));
    assert_eq!(of(&[]), FaceZone::NONE);
    assert_eq!(of(&[0, 1]), FaceZone::ARM);
    assert_eq!(of(&[0, 1, 2]), FaceZone::ARM.union(FaceZone::HAND));
    assert!(of(&[0, 1]).is_wearable() && !of(&[1, 2]).is_wearable());
    // Out of range: no zone, no panic.
    assert_eq!(of(&[3, u32::MAX]), FaceZone::NONE);
}

proptest! {
    #[test]
    fn flags_are_a_set(a in any::<u8>(), b in any::<u8>()) {
        let known = |bits: u8| bits & !FaceZone::ALL.bits() == 0;
        prop_assert_eq!(FaceZone::from_bits(a).is_some(), known(a));
        let (Some(x), Some(y)) = (FaceZone::from_bits(a), FaceZone::from_bits(b)) else {
            return Ok(());
        };
        prop_assert_eq!(x.bits(), a);
        prop_assert_eq!(x.union(y).bits(), a | b);
        prop_assert_eq!(x.union(y), y.union(x));
        prop_assert_eq!(x.intersects(y), a & b != 0);
        prop_assert_eq!(x.union(y).is_wearable(), x.is_wearable() && y.is_wearable());
        prop_assert_eq!(x.is_single(), a.count_ones() <= 1);
    }
}

// ---------------------------------------------------------------------------
// The zones of the body
// ---------------------------------------------------------------------------

#[test]
fn zones_do_not_change_the_topology() {
    let asset = body();
    assert_eq!(asset.meta.topology_hash, FEMALE_V1_TOPOLOGY_HASH);
    assert_eq!(asset.zones.len(), asset.topology.triangles().len());
    assert!(asset.zones.iter().all(|zone| zone.is_single()));
}

/// The recipes give back the zones of the versioned asset.
#[test]
fn recipes_give_the_versioned_zones() {
    let asset = body();
    let zones = body_zones(
        &asset.topology,
        &asset.neutral,
        &asset.refs,
        ANKLE_HEIGHT_MM,
    );
    assert_eq!(zones.as_ref(), Ok(&asset.zones));
}

/// Head, trunk with legs: one piece each. Hands, feet, arms: one per side.
#[test]
fn every_zone_is_connected() {
    let body = Body::new();
    for (zone, pieces) in [
        (FaceZone::NONE, 1),
        (FaceZone::HEAD, 1),
        (FaceZone::HAND, 2),
        (FaceZone::FOOT, 2),
        (FaceZone::ARM, 2),
    ] {
        let groups = body.components(zone);
        assert_eq!(groups.len(), pieces, "{zone:?}");
        if pieces == 2 {
            // One on each side of the body, never across the plane of symmetry.
            let sides: Vec<f64> = groups
                .iter()
                .map(|group| {
                    let xs = group.iter().flat_map(|f| body.face_points(*f)).map(|p| p.x);
                    let (lo, hi) = xs.fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), x| {
                        (lo.min(x), hi.max(x))
                    });
                    assert!(
                        lo > 0.0 || hi < 0.0,
                        "{zone:?} crosses the plane of symmetry"
                    );
                    lo.signum()
                })
                .collect();
            assert_eq!(sides[0], -sides[1], "{zone:?}");
            assert_eq!(groups[0].len(), groups[1].len(), "{zone:?}");
        }
    }
}

/// The mirror image of every face is a face, in the same zone.
#[test]
fn zones_are_mirror_symmetric() {
    let body = Body::new();
    let topo = &body.asset.topology;
    let key = |p: DVec3| [p.x + 0.0, p.y, p.z].map(f64::to_bits);
    let by_position: HashMap<[u64; 3], u32> = (0_u32..)
        .zip(&body.points)
        .map(|(v, p)| (key(*p), v))
        .collect();
    let mirror_vertex = |v: u32| by_position[&key(mirror(body.points[v as usize]))];
    let sorted = |mut t: [u32; 3]| {
        t.sort_unstable();
        t
    };
    let by_vertices: HashMap<[u32; 3], FaceId> = (0..)
        .map(FaceId)
        .zip(topo.triangles())
        .map(|(f, t)| (sorted(*t), f))
        .collect();
    for (face, triangle) in body.faces().zip(topo.triangles()) {
        let image = by_vertices[&sorted(triangle.map(mirror_vertex))];
        assert_eq!(body.zone(face), body.zone(image), "{face:?} and {image:?}");
    }
}

/// A line drawn exactly on a limit bounds a piece that can be worn: the
/// faces the neck base and the armholes pass through (also where they pass
/// through a vertex, like the underarm point) are in no zone, and so are
/// the faces of every other reference line.
#[test]
fn faces_of_the_reference_lines_are_in_no_zone() {
    let body = Body::new();
    let mut through_vertices = 0;
    for (key, path) in &body.asset.refs.lines {
        for point in &path.points {
            through_vertices += usize::from(matches!(point, PathPoint::Vertex(_)));
            for face in body.faces_at(point) {
                assert_eq!(body.zone(face), FaceZone::NONE, "{key:?} at {point:?}");
            }
        }
    }
    // The degenerate case is there: lines do pass through vertices.
    assert!(through_vertices >= 20, "{through_vertices}");
    let underarm = body.asset.refs.landmark(LandmarkKey::UnderarmL);
    let on_path = PathPoint::from_surface_point(&body.asset.topology, underarm.expect("exists"));
    assert!(matches!(on_path, PathPoint::Vertex(_)));
    assert!(body.line(RefLineKey::ArmholeL).points.contains(&on_path));
}

/// Each limit is where its recipe puts it, within the size of a face.
#[test]
fn limits_are_where_the_recipes_put_them() {
    let body = Body::new();
    let near_any = |p: DVec3, rings: &[&[DVec3]]| {
        rings
            .iter()
            .map(|ring| distance_to_polyline(p, ring))
            .fold(f64::INFINITY, f64::min)
    };

    // Head: along the neck base, and above its plane.
    let neck = body.ring_points(RefLineKey::NeckBase);
    let limit = body.limit_of(FaceZone::HEAD);
    assert!(limit.len() >= neck.len() / 2);
    for end in limit.iter().flatten() {
        assert!(near_any(*end, &[&neck]) < LIMIT_SLACK_MM, "head at {end}");
    }
    let front = body.at(LandmarkKey::NeckFront);
    let up =
        (body.at(LandmarkKey::NeckSideL) - front).cross(body.at(LandmarkKey::NeckSideR) - front);
    let up = up.normalize();
    assert!(up.y > 0.5);

    // Hands: beyond the wrist plane, limit on it.
    for sign in [1.0, -1.0] {
        let past = body.past_wrist(sign);
        let wrist = DVec3::new(sign, 1.0, 1.0) * body.at(LandmarkKey::WristL);
        for face in body.faces().filter(|f| body.zone(*f) == FaceZone::HAND) {
            let points = body.face_points(face);
            if points[0].x * sign > 0.0 {
                assert!(points.iter().all(|p| past(*p) > 0.0), "{face:?}");
            }
        }
        for end in body.limit_of(FaceZone::HAND).iter().flatten() {
            if end.x * sign > 0.0 {
                assert!(
                    past(*end) > 0.0 && past(*end) < LIMIT_SLACK_MM,
                    "hand at {end}"
                );
                // Round the wrist, not somewhere else on that plane.
                assert!(end.distance(wrist) < 80.0, "hand at {end}");
            }
        }
    }

    // Feet: below the ankle, limit just under it.
    for face in body.faces().filter(|f| body.zone(*f) == FaceZone::FOOT) {
        assert!(body.face_points(face).iter().all(|p| p.y < ANKLE_HEIGHT_MM));
    }
    for end in body.limit_of(FaceZone::FOOT).iter().flatten() {
        assert!(end.y > ANKLE_HEIGHT_MM - LIMIT_SLACK_MM, "foot at {end}");
    }

    // Arms: between the armhole of their side and the wrist plane.
    let armholes = [
        body.ring_points(RefLineKey::ArmholeL),
        body.ring_points(RefLineKey::ArmholeR),
    ];
    for end in body.limit_of(FaceZone::ARM).iter().flatten() {
        let sign = end.x.signum();
        let ring = &armholes[usize::from(sign < 0.0)];
        let to_wrist = body.past_wrist(sign)(*end).abs();
        assert!(
            near_any(*end, &[ring]) < LIMIT_SLACK_MM || to_wrist < LIMIT_SLACK_MM,
            "arm at {end}"
        );
    }

    // Above the neck plane by more than a face: head, whatever it is.
    for (face, zone) in body.faces().zip(&body.asset.zones) {
        let points = body.face_points(face);
        if points.iter().all(|p| up.dot(*p - front) > DEEP_MM) {
            assert_eq!(*zone, FaceZone::HEAD, "{face:?}");
        }
    }
}

/// Ears, fingers, toes and the vertices where geodesics fold: every face
/// round them is out of the wearable body.
#[test]
fn ears_fingers_and_toes_are_not_wearable() {
    let body = Body::new();
    let all_round = |v: VertexId, zone: FaceZone, what: &str| {
        for face in body.fan(v) {
            assert_eq!(body.zone(face), zone, "{what}: {face:?} round {v:?}");
        }
    };
    let vertices = || (0..).map(VertexId).zip(body.points.iter().copied());

    // Ears: the widest points of the head. Everything from the chin up.
    let neck_top = body.at(LandmarkKey::NeckBack).y + 2.0 * DEEP_MM;
    let ear = |sign: f64| {
        vertices()
            .filter(|(_, p)| p.y > neck_top)
            .max_by(|a, b| (a.1.x * sign).total_cmp(&(b.1.x * sign)))
            .expect("the head has vertices")
    };
    for sign in [1.0, -1.0] {
        let (v, at) = ear(sign);
        assert!(at.x * sign > 60.0, "an ear at {at}");
        all_round(v, FaceZone::HEAD, "ear");
    }
    let mut head = 0;
    for (v, _) in vertices().filter(|(_, p)| p.y > neck_top) {
        all_round(v, FaceZone::HEAD, "head");
        head += 1;
    }
    assert!(head > 3000);

    // Fingers: everything beyond the wrist by more than a face, on the arm.
    for sign in [1.0, -1.0] {
        let past = body.past_wrist(sign);
        let wrist = DVec3::new(sign, 1.0, 1.0) * body.at(LandmarkKey::WristL);
        let mut hand = 0;
        for (v, p) in vertices() {
            if past(p) > DEEP_MM && p.distance(wrist) < 250.0 {
                all_round(v, FaceZone::HAND, "hand");
                hand += 1;
            }
        }
        assert!(hand > 1000, "{hand} vertices in a hand");
        // The fingertip farthest from the wrist is 150 mm and more away.
        let reach = vertices()
            .filter(|(v, _)| body.zone(body.fan(*v)[0]) == FaceZone::HAND)
            .filter(|(_, p)| p.x * sign > 0.0)
            .map(|(_, p)| past(p))
            .fold(0.0, f64::max);
        assert!((150.0..230.0).contains(&reach), "hand of {reach} mm");
    }

    // Toes and heels: everything below the ankle by more than a face.
    let mut feet = 0;
    for (v, p) in vertices() {
        if p.y < ANKLE_HEIGHT_MM - DEEP_MM {
            all_round(v, FaceZone::FOOT, "foot");
            feet += 1;
        }
    }
    assert!(feet > 1000);

    // The folds found by the review of M1 (they are between the toes).
    for v in FOLD_VERTICES {
        let zone = body.zone(body.fan(VertexId(v))[0]);
        assert!(!zone.is_wearable(), "vertex {v} is in {zone:?}");
        all_round(VertexId(v), zone, "fold");
    }
}

/// Trunk and legs are all wearable, and so are the arms: nothing between
/// the neck base, the wrists and the ankles is forbidden.
#[test]
fn trunk_legs_and_arms_are_wearable() {
    let body = Body::new();
    let crotch = body.at(LandmarkKey::Crotch);
    let neck_front = body.at(LandmarkKey::NeckFront);
    let underarm = body.at(LandmarkKey::UnderarmL);
    let (mut trunk, mut legs) = (0, 0);
    for (face, zone) in body.faces().zip(&body.asset.zones) {
        let points = body.face_points(face);
        let all = |test: &dyn Fn(DVec3) -> bool| points.iter().all(|p| test(*p));
        // The trunk between the armpits, from the crotch to the pit of the throat.
        if all(&|p| p.y >= crotch.y && p.y <= neck_front.y && p.x.abs() <= underarm.x) {
            assert_eq!(*zone, FaceZone::NONE, "trunk: {face:?}");
            trunk += 1;
        }
        // The legs from the ankle up: the hands hang above the crotch.
        if all(&|p| p.y >= ANKLE_HEIGHT_MM && p.y <= crotch.y) {
            assert_eq!(*zone, FaceZone::NONE, "leg: {face:?}");
            legs += 1;
        }
        // Arms are a zone, but a wearable one.
        assert_eq!(
            zone.is_wearable(),
            *zone == FaceZone::NONE || *zone == FaceZone::ARM
        );
    }
    assert!(trunk > 1500 && legs > 1500, "{trunk} and {legs} faces");
    // A sleeve: the arm with the trunk it hangs from.
    let sleeve = FaceZone::of_faces(
        &body.asset.zones,
        body.faces()
            .filter(|f| body.face_points(*f)[0].y > crotch.y),
    );
    assert!(sleeve.intersects(FaceZone::ARM) && !sleeve.is_wearable());
}

// ---------------------------------------------------------------------------
// The recipes on what is not the body they expect
// ---------------------------------------------------------------------------

#[test]
fn recipes_refuse_what_they_cannot_read() {
    let asset = body();
    let (topo, pos, refs) = (&asset.topology, asset.neutral.as_slice(), &asset.refs);
    let zones = |ankle: f64| body_zones(topo, pos, refs, ankle);
    let is_shape =
        |result: Result<Vec<FaceZone>, RecipeError>| matches!(result, Err(RecipeError::Shape(_)));

    // An ankle that is not a height; positions that are not the body's.
    for ankle in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert_eq!(zones(ankle), Err(RecipeError::NotABody));
    }
    let short = &pos[..pos.len() - 1];
    assert_eq!(
        body_zones(topo, short, refs, ANKLE_HEIGHT_MM),
        Err(RecipeError::NotABody)
    );
    assert_eq!(
        body_zones(topo, &[], refs, ANKLE_HEIGHT_MM),
        Err(RecipeError::NotABody)
    );
    let mut broken = pos.to_vec();
    broken[100].y = f32::NAN;
    assert_eq!(
        body_zones(topo, &broken, refs, ANKLE_HEIGHT_MM),
        Err(RecipeError::NotABody)
    );

    // No references to start from.
    assert!(is_shape(body_zones(
        topo,
        pos,
        &BodyRefs::default(),
        ANKLE_HEIGHT_MM
    )));

    // An ankle under the ground: no foot below it, the fill cannot start.
    // On the ground: the same, a vertex on the plane is not beyond it.
    assert!(is_shape(zones(-10.0)));
    assert!(is_shape(zones(0.0)));
    // An ankle above the hips: the "feet" reach the reference lines.
    assert!(is_shape(zones(1000.0)));
    assert!(is_shape(zones(1e9)));

    // A neck base that is not a ring round the neck (here: the waist) leaves
    // the head open, and the fill reaches the bust line.
    let mut open = refs.clone();
    let waist = refs.line(RefLineKey::Waist).expect("exists").clone();
    for (key, path) in &mut open.lines {
        if *key == RefLineKey::NeckBase {
            *path = waist.clone();
        }
    }
    assert!(is_shape(body_zones(topo, pos, &open, ANKLE_HEIGHT_MM)));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(24))]

    /// Whatever the height of the ankle between the sole and the knee, the
    /// recipes give valid zones; only the feet depend on it, and a higher
    /// ankle gives larger feet.
    #[test]
    fn feet_grow_with_the_ankle(a in 5_u32..400, b in 5_u32..400) {
        let asset = body();
        let (topo, pos, refs) = (&asset.topology, asset.neutral.as_slice(), &asset.refs);
        let (low, high) = (f64::from(a.min(b)), f64::from(a.max(b)));
        let small = body_zones(topo, pos, refs, low).expect("valid zones");
        let large = body_zones(topo, pos, refs, high).expect("valid zones");
        prop_assert_eq!(small.len(), asset.zones.len());
        for ((s, l), stored) in small.iter().zip(&large).zip(&asset.zones) {
            prop_assert!(s.is_single() && l.is_single());
            // A foot of the lower ankle is a foot of the higher one.
            prop_assert!(*s != FaceZone::FOOT || *l == FaceZone::FOOT);
            // Nothing else moves.
            if *s != FaceZone::FOOT {
                prop_assert!(*l == FaceZone::FOOT || l == s);
            }
            if *stored != FaceZone::FOOT && *stored != FaceZone::NONE {
                prop_assert_eq!(s, stored);
                prop_assert_eq!(l, stored);
            }
        }
    }
}
