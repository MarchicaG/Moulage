//! Tests of the references of the body (task M1-T14):
//!
//! - sections ([`section_loops`]): the invariants of the loops on spheres,
//!   tori and cubes, for planes in general position and for the degenerate
//!   ones (through vertices, along edges, along whole faces);
//! - the references of the versioned asset: every key, valid lines, closed
//!   where they must be, through their landmarks, mirror-symmetric, at
//!   plausible places, and the eight measurements of the neutral body;
//! - the recipes: they give the versioned references back, and refuse what
//!   is not a body;
//! - the rules of [`BodyAsset::validate`] and the layout of the `REFS` and
//!   `MEAS` chunks: every defect is an error with a name, never a panic.

#![cfg(feature = "body")]
// Exact comparisons are the point; x, y, z, a, b, n, p are the usual names.
#![allow(clippy::float_cmp, clippy::many_single_char_names)]

use std::f64::consts::TAU;

use glam::{DVec3, Vec3A};
use mou_mesh::body::recipes::{
    self, ArmJoints, BodyJoints, EDGE_END_SNAP, RecipeError, body_references, section_loops,
};
use mou_mesh::body::{
    AssetError, BodyAsset, BodyRefs, LandmarkKey, MeasureDef, MeasureDefect, MeasureDefs,
    MeasureKey, RefLineKey,
};
use mou_mesh::{
    EdgeId, FaceId, PathError, PathPoint, SurfacePath, SurfacePoint, Topology, VertexId, shapes,
};
use proptest::prelude::*;

/// The asset under version control.
const ASSET: &[u8] = include_bytes!("../../../assets/body/female-v1.moubody");

/// Centres of the joint cubes of the left arm of `base.obj` in the female
/// shape, mm, as the converter reports them (`target/mou-body/report.json`):
/// CC0 data. The right arm is the mirror image.
const SHOULDER_JOINT: DVec3 = DVec3::new(153.5875, 1_261.803_333, 20.788_333);
const ELBOW_JOINT: DVec3 = DVec3::new(310.494_583, 1_090.458_75, 24.613_75);
const WRIST_JOINT: DVec3 = DVec3::new(419.785, 970.679_583, 158.988_333);

/// How far two points that should coincide may be, mm: the rounding of
/// positions in `f32` at 2 m, with room to spare.
const SAME_POINT_MM: f64 = 1e-3;

/// How far a point of a planar line may be from its plane, mm: a crossing
/// within [`EDGE_END_SNAP`] of a vertex is moved onto it, along edges of at
/// most 49 mm.
const ON_PLANE_MM: f64 = 0.1;

/// The measurements of the neutral body, mm (`MeasureKey` order), and how
/// far the asset may drift from them before someone must look: half a
/// millimetre. They are close to an Italian size 40 (84, 72, 64, 90 cm).
/// The hips are measured at the middle of the seat (decision "M2 — linea
/// del fianco"): 10 mm more than through its most backward point.
const NEUTRAL_MM: [f64; MeasureKey::COUNT] =
    [1589.8, 841.3, 703.7, 651.8, 914.2, 404.9, 461.2, 291.6];
const NEUTRAL_DRIFT_MM: f64 = 0.5;

/// How far from its rule the side line may split the half girth of waist
/// and hips of the neutral body, mm of front arc minus back arc. Measured:
/// 0.3 and 0.5. The line is a section of a field that is linear on each
/// face, and the profile it follows is a cubic: across a facet of 10 mm the
/// two differ by a few tenths of a millimetre of depth.
const SIDE_BALANCE_MM: f64 = 1.0;

/// How far a point of a side line may be, in depth, on the wrong side of
/// the point before it where the line must only go forward, only go
/// backward or hang plumb, mm: the same few tenths.
const SIDE_WOBBLE_MM: f64 = 0.3;

/// The steepest a side line may lean seen from the side, mm of depth per mm
/// of height over any stretch at least [`SIDE_LEAN_SPAN_MM`] tall. Measured:
/// 0.29, half-way between waist and hips; a zigzag or a jump under the arm
/// would be far steeper.
const SIDE_LEAN: f64 = 0.35;
const SIDE_LEAN_SPAN_MM: f64 = 20.0;

/// How far from the middle of the seat the hip line may be, mm, and how far
/// forward of the most backward point of the seat it may pass. Measured: 0.1
/// and 0.9.
const SEAT_MIDDLE_MM: f64 = 1.0;
const SEAT_DEPTH_MM: f64 = 1.5;

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// `SplitMix64` (Steele, Lea, Flood 2014). One seed drawn by proptest drives
/// everything: float range strategies trip a debug assertion of proptest 1.12
/// once in a million samples (docs/plans/M1-note.md).
struct Rng(u64);

impl Rng {
    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Uniform over the multiples of 2^-53 in `[0, 1)`.
    #[allow(clippy::cast_precision_loss)]
    fn unit(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 / (1_u64 << 53) as f64
    }

    fn range(&mut self, lo: f64, hi: f64) -> f64 {
        lo + (hi - lo) * self.unit()
    }

    #[allow(clippy::cast_possible_truncation)]
    fn below(&mut self, n: usize) -> usize {
        (self.next_u64() % n as u64) as usize
    }

    /// A direction, uniform on the sphere (rejection from the cube).
    fn direction(&mut self) -> DVec3 {
        loop {
            let v = DVec3::new(
                self.range(-1.0, 1.0),
                self.range(-1.0, 1.0),
                self.range(-1.0, 1.0),
            );
            if (0.01..=1.0).contains(&v.length_squared()) {
                return v.normalize();
            }
        }
    }
}

fn body() -> BodyAsset {
    BodyAsset::decode(ASSET).expect("the versioned asset decodes")
}

fn joints() -> BodyJoints {
    let arm = |sign: f64| {
        let side = |p: DVec3| DVec3::new(sign * p.x, p.y, p.z);
        ArmJoints {
            shoulder: side(SHOULDER_JOINT),
            elbow: side(ELBOW_JOINT),
            wrist: side(WRIST_JOINT),
        }
    };
    BodyJoints {
        arms: [arm(1.0), arm(-1.0)],
    }
}

fn mirror(p: DVec3) -> DVec3 {
    DVec3::new(-p.x, p.y, p.z)
}

/// What the tests ask of a body: its landmarks, its lines, their positions.
struct Refs<'a> {
    asset: &'a BodyAsset,
}

impl Refs<'_> {
    fn at(&self, key: LandmarkKey) -> DVec3 {
        self.asset
            .refs
            .landmark_position(key, &self.asset.topology, &self.asset.neutral)
            .unwrap_or_else(|| panic!("no landmark {key:?}"))
    }

    /// The landmark as a point of a path: what a line through it contains.
    fn on_path(&self, key: LandmarkKey) -> PathPoint {
        let point = self.asset.refs.landmark(key).expect("the landmark");
        PathPoint::from_surface_point(&self.asset.topology, point)
    }

    fn line(&self, key: RefLineKey) -> &SurfacePath {
        self.asset
            .refs
            .line(key)
            .unwrap_or_else(|| panic!("no line {key:?}"))
    }

    fn positions(&self, path: &SurfacePath) -> Vec<DVec3> {
        path.points
            .iter()
            .map(|p| p.position_f64(&self.asset.topology, &self.asset.neutral))
            .collect()
    }

    fn points(&self, key: RefLineKey) -> Vec<DVec3> {
        self.positions(self.line(key))
    }

    fn length(&self, key: RefLineKey) -> f64 {
        self.line(key)
            .length(&self.asset.topology, &self.asset.neutral)
    }

    /// Height of `y` as a fraction of the stature.
    fn level(&self, y: f64) -> f64 {
        y / self.at(LandmarkKey::TopOfHead).y
    }

    /// The path of the shoulder width.
    fn shoulders(&self) -> &SurfacePath {
        match self.asset.measures.get(MeasureKey::Shoulders) {
            MeasureDef::PathLength { path } => path,
            other => panic!("the shoulder width is {other:?}"),
        }
    }
}

/// Front arc and back arc, mm, into which the point of `ring` closest to `p`
/// splits its left half: `ring` is a girth that starts on the centre front
/// and goes round by the body's left.
fn half_arcs(ring: &[DVec3], p: DVec3) -> (f64, f64) {
    let back = (1..ring.len())
        .find(|&i| ring[i].x == 0.0)
        .expect("the ring crosses the centre back");
    let (mut walked, mut front, mut nearest) = (0.0, 0.0, f64::INFINITY);
    for i in 0..back {
        let (a, b) = (ring[i], ring[i + 1]);
        let t = ((p - a).dot(b - a) / (b - a).length_squared()).clamp(0.0, 1.0);
        let distance = a.lerp(b, t).distance(p);
        if distance < nearest {
            (nearest, front) = (distance, walked + t * a.distance(b));
        }
        walked += a.distance(b);
    }
    (front, walked - front)
}

/// The point of the polyline `line`, which runs downward, at height `y`.
fn at_height(line: &[DVec3], y: f64) -> DVec3 {
    let segment = line
        .windows(2)
        .find(|w| w[0].y >= y && y >= w[1].y)
        .expect("the line passes the height");
    let (a, b) = (segment[0], segment[1]);
    if a.y == b.y {
        a
    } else {
        a.lerp(b, (a.y - y) / (a.y - b.y))
    }
}

/// How far back the trunk of `asset` reaches at height `y`, seen from the
/// side: the largest `-z` of the level section that crosses the plane of
/// symmetry.
fn seat_depth(asset: &BodyAsset, y: f64) -> f64 {
    let field: Vec<f64> = asset.neutral.iter().map(|p| f64::from(p.y) - y).collect();
    section_loops(&asset.topology, &field)
        .expect("a closed body")
        .iter()
        .map(|path| -> Vec<DVec3> {
            path.points
                .iter()
                .map(|p| p.position_f64(&asset.topology, &asset.neutral))
                .collect()
        })
        .filter(|ring| ring.iter().any(|p| p.x > 1.0) && ring.iter().any(|p| p.x < -1.0))
        .flatten()
        .map(|p| -p.z)
        .fold(f64::NEG_INFINITY, f64::max)
}

/// Distance of `p` from the polyline through `points`.
fn distance_to_polyline(p: DVec3, points: &[DVec3], closed: bool) -> f64 {
    let n = points.len();
    let segments = if closed { n } else { n - 1 };
    (0..segments)
        .map(|i| {
            let (a, b) = (points[i], points[(i + 1) % n]);
            let s = ((p - a).dot(b - a) / (b - a).length_squared()).clamp(0.0, 1.0);
            p.distance(a + (b - a) * s)
        })
        .fold(f64::INFINITY, f64::min)
}

/// The mesh edge with ends `a` and `b`.
fn edge_between(topo: &Topology, a: VertexId, b: VertexId) -> EdgeId {
    topo.outgoing(a)
        .find(|&h| topo.dest(h) == b)
        .map(|h| topo.edge(h))
        .expect("the vertices are joined by an edge")
}

/// The invariants of [`section_loops`] for the field `field` on `shape`.
/// Returns the loops.
fn check_section(shape: &shapes::Shape, field: &[f64]) -> Vec<SurfacePath> {
    let topo = &shape.topology;
    let loops = section_loops(topo, field).expect("a closed surface");
    let positive = |v: VertexId| field[v.index()] > 0.0;
    for path in &loops {
        assert!(path.closed);
        assert!(path.points.len() >= 3);
        assert_eq!(path.validate(topo), Ok(()));
        for point in &path.points {
            match *point {
                // A vertex of a loop is not positive or has a neighbour that
                // is not; either way it touches the border of the positive part.
                PathPoint::Vertex(v) => {
                    let border = topo.neighbors(v).any(|w| positive(w) != positive(v));
                    assert!(border, "vertex {v} is not on the border");
                }
                // A crossing is where the interpolated field is zero.
                PathPoint::Edge { edge, t } => {
                    let [a, b] = topo.edge_vertices(edge);
                    assert_ne!(positive(a), positive(b));
                    assert!((EDGE_END_SNAP..=1.0 - EDGE_END_SNAP).contains(&t));
                    let value = field[a.index()] + (field[b.index()] - field[a.index()]) * t;
                    let scale = field[a.index()].abs().max(field[b.index()].abs());
                    assert!(value.abs() <= 1e-9 * scale, "field {value} at a crossing");
                }
                PathPoint::Face(_) => panic!("a section has a point inside a face"),
            }
        }
    }
    // No edge is crossed twice.
    let mut crossed = vec![false; topo.halfedge_count() as usize];
    for point in loops.iter().flat_map(|path| &path.points) {
        if let PathPoint::Edge { edge, .. } = *point {
            assert!(!crossed[edge.index()], "edge {edge} is crossed twice");
            crossed[edge.index()] = true;
        }
    }
    // Deterministic.
    assert_eq!(section_loops(topo, field).as_ref(), Ok(&loops));
    loops
}

/// What a plane that cuts nothing gives.
fn no_loops() -> Vec<SurfacePath> {
    Vec::new()
}

fn plane_field(shape: &shapes::Shape, normal: DVec3, offset: f64) -> Vec<f64> {
    shape
        .positions
        .iter()
        .map(|p| normal.dot(p.as_dvec3()) - offset)
        .collect()
}

/// Twice the area vector of a closed polyline: the sum of the cross products
/// of consecutive points. It points to the side from which the polyline is
/// seen turning counter-clockwise.
fn area_vector(points: &[DVec3]) -> DVec3 {
    let n = points.len();
    (0..n).map(|i| points[i].cross(points[(i + 1) % n])).sum()
}

// ---------------------------------------------------------------------------
// Sections
// ---------------------------------------------------------------------------

/// A level section of the sphere is one circle, walked counter-clockwise
/// round the positive cap.
#[test]
fn level_section_of_a_sphere_is_a_circle() {
    let sphere = shapes::icosphere(12);
    let radius = f64::from(sphere.positions[0].length());
    for height in [-300.0, -120.5, 0.25, 77.0, 310.0] {
        let loops = check_section(&sphere, &plane_field(&sphere, DVec3::Y, height));
        let [path] = loops.as_slice() else {
            panic!("{} loops at height {height}", loops.len());
        };
        let points: Vec<DVec3> = path
            .points
            .iter()
            .map(|p| p.position_f64(&sphere.topology, &sphere.positions))
            .collect();
        for p in &points {
            assert!((p.y - height).abs() < 1e-3 * 2.0 * radius / 12.0 + 1e-9);
        }
        // The faceted sphere is inside the round one: a little shorter.
        let circle = TAU * (radius * radius - height * height).sqrt();
        let length = path.length(&sphere.topology, &sphere.positions);
        assert!(
            (0.97 * circle..=circle).contains(&length),
            "length {length}, circle {circle}"
        );
        // Positive above: counter-clockwise seen from above.
        assert!(area_vector(&points).y > 0.0);
    }
    // A plane that misses the sphere, on either side, cuts nothing.
    for height in [-400.0, 400.0] {
        assert_eq!(
            check_section(&sphere, &plane_field(&sphere, DVec3::Y, height)),
            no_loops()
        );
    }
}

/// The plane through four vertices of the cube: the section runs through
/// the vertices and, on the two faces whose diagonal goes the other way,
/// through the middle of that diagonal.
#[test]
fn section_through_vertices_of_a_cube() {
    let cube = shapes::cube();
    // x = y holds on vertices 0, 3, 4, 7; vertices 1 and 5 are positive.
    let field: Vec<f64> = cube
        .positions
        .iter()
        .map(|p| f64::from(p.x) - f64::from(p.y))
        .collect();
    let loops = check_section(&cube, &field);
    let [path] = loops.as_slice() else {
        panic!("{} loops", loops.len());
    };
    let vertices: Vec<u32> = path
        .points
        .iter()
        .filter_map(|p| match p {
            PathPoint::Vertex(v) => Some(v.0),
            _ => None,
        })
        .collect();
    let mut sorted = vertices.clone();
    sorted.sort_unstable();
    assert_eq!(sorted, [0, 3, 4, 7]);
    for point in &path.points {
        if let PathPoint::Edge { t, .. } = point {
            assert_eq!(*t, 0.5);
        }
    }
    // The rectangle of the diagonal plane: 100 by 100 √2.
    let length = path.length(&cube.topology, &cube.positions);
    assert!((length - (200.0 + 200.0 * 2.0_f64.sqrt())).abs() < 1e-9);

    // A plane along a whole face: the face is not positive, so the boundary
    // of the positive part is empty, and so is the section with the face
    // on the other side of nothing.
    let along_face: Vec<f64> = cube
        .positions
        .iter()
        .map(|p| f64::from(p.x) - 50.0)
        .collect();
    assert_eq!(check_section(&cube, &along_face), no_loops());
    // Just inside it, the square round the face, through no vertex.
    let inside: Vec<f64> = cube
        .positions
        .iter()
        .map(|p| f64::from(p.x) - 25.0)
        .collect();
    let loops = check_section(&cube, &inside);
    assert_eq!(loops.len(), 1);
    assert!((loops[0].length(&cube.topology, &cube.positions) - 400.0).abs() < 1e-9);
}

/// One positive vertex alone: the loop is its ring of neighbours when they
/// are on the plane, a small ring of crossings when they are below.
#[test]
fn section_round_a_single_vertex() {
    let sphere = shapes::icosphere(4);
    let top = VertexId(0);
    let ring: Vec<VertexId> = sphere.topology.neighbors(top).collect();
    let mut field = vec![-1.0; sphere.positions.len()];
    field[top.index()] = 1.0;
    let loops = check_section(&sphere, &field);
    assert_eq!(loops.len(), 1);
    assert_eq!(loops[0].points.len(), ring.len());
    assert!(
        loops[0]
            .points
            .iter()
            .all(|p| matches!(p, PathPoint::Edge { t, .. } if *t == 0.5))
    );

    for &v in &ring {
        field[v.index()] = 0.0;
    }
    let loops = check_section(&sphere, &field);
    assert_eq!(loops.len(), 1);
    let mut on_loop: Vec<VertexId> = loops[0]
        .points
        .iter()
        .map(|p| match p {
            PathPoint::Vertex(v) => *v,
            other => panic!("{other:?} in a loop of vertices"),
        })
        .collect();
    let mut expected = ring.clone();
    on_loop.sort_unstable();
    expected.sort_unstable();
    assert_eq!(on_loop, expected);

    // Nothing positive, nothing cut; NaN counts as not positive.
    assert_eq!(
        check_section(&sphere, &vec![0.0; sphere.positions.len()]),
        no_loops()
    );
    assert_eq!(
        check_section(&sphere, &vec![f64::NAN; sphere.positions.len()]),
        no_loops()
    );
    // All positive but one vertex: its ring of crossings shrinks onto it
    // when it is on the plane, and the loop is dropped.
    let mut field = vec![1.0; sphere.positions.len()];
    field[top.index()] = 0.0;
    assert_eq!(check_section(&sphere, &field), no_loops());
    field[top.index()] = -1.0;
    assert_eq!(check_section(&sphere, &field).len(), 1);
}

#[test]
fn sections_need_a_closed_surface_and_one_value_per_vertex() {
    let sphere = shapes::icosphere(2);
    assert_eq!(
        section_loops(&sphere.topology, &[1.0, -1.0]),
        Err(RecipeError::NotABody)
    );
    // A sheet: a loop that runs into the border has nowhere to go.
    let sheet = shapes::grid(4, 4);
    let field: Vec<f64> = sheet
        .positions
        .iter()
        .map(|p| f64::from(p.x) - 15.0)
        .collect();
    assert_eq!(
        section_loops(&sheet.topology, &field),
        Err(RecipeError::NotABody)
    );
}

proptest! {
    /// Planes in general position on a sphere and on a torus.
    #[test]
    fn sections_are_valid_closed_paths(seed in any::<u64>()) {
        let mut rng = Rng(seed);
        let shape = if rng.below(2) == 0 {
            shapes::icosphere(1 + u32::try_from(rng.below(8)).unwrap_or(0))
        } else {
            shapes::torus(
                3 + u32::try_from(rng.below(12)).unwrap_or(0),
                3 + u32::try_from(rng.below(8)).unwrap_or(0),
            )
        };
        let normal = rng.direction();
        let offset = rng.range(-420.0, 420.0);
        let loops = check_section(&shape, &plane_field(&shape, normal, offset));
        for path in &loops {
            let points: Vec<DVec3> = path
                .points
                .iter()
                .map(|p| p.position_f64(&shape.topology, &shape.positions))
                .collect();
            // On the plane, but for the crossings moved onto a vertex: by at
            // most `EDGE_END_SNAP` of an edge, and no edge is longer than 700 mm.
            for p in &points {
                prop_assert!((normal.dot(*p) - offset).abs() <= EDGE_END_SNAP * 700.0);
            }
            // Positive on the left, seen from outside: counter-clockwise
            // round the normal on a convex shape. (On the torus a loop can
            // go either way round the hole.)
            if shape.topology.euler_characteristic() == 2 && points.len() > 3 {
                prop_assert!(area_vector(&points).dot(normal) > 0.0);
            }
        }
    }

    /// Planes through vertices, and fields that take only the values -1, 0
    /// and 1: zeros everywhere, along edges and over whole faces.
    #[test]
    fn degenerate_sections_are_valid_closed_paths(seed in any::<u64>()) {
        let mut rng = Rng(seed);
        let shape = match rng.below(3) {
            0 => shapes::cube(),
            1 => shapes::icosphere(1 + u32::try_from(rng.below(5)).unwrap_or(0)),
            _ => shapes::torus(
                3 + u32::try_from(rng.below(6)).unwrap_or(0),
                3 + u32::try_from(rng.below(6)).unwrap_or(0),
            ),
        };
        let count = shape.positions.len();
        let field: Vec<f64> = if rng.below(2) == 0 {
            // Through one, two or three vertices, exactly.
            let pick = |rng: &mut Rng| shape.positions[rng.below(count)].as_dvec3();
            let (a, b, c) = (pick(&mut rng), pick(&mut rng), pick(&mut rng));
            let normal = match rng.below(3) {
                0 => rng.direction(),
                1 => (b - a).cross(rng.direction()),
                _ => (b - a).cross(c - a),
            };
            shape
                .positions
                .iter()
                .map(|p| {
                    let d = normal.dot(p.as_dvec3() - a);
                    if d.abs() <= 1e-6 * normal.length().max(1.0) { 0.0 } else { d }
                })
                .collect()
        } else {
            let zeros = rng.below(4);
            (0..count)
                .map(|_| match rng.below(2 + zeros) {
                    0 => -1.0,
                    1 => 1.0,
                    _ => 0.0,
                })
                .collect()
        };
        check_section(&shape, &field);
    }
}

// ---------------------------------------------------------------------------
// Keys
// ---------------------------------------------------------------------------

/// The codes are part of the file format and the names are the ones of the
/// protocol (`mou_core::refs`): neither changes.
#[test]
fn keys_have_stable_codes_and_names() {
    let landmarks: Vec<String> = LandmarkKey::ALL.iter().map(|k| format!("{k:?}")).collect();
    assert_eq!(
        landmarks,
        [
            "TopOfHead",
            "Sole",
            "Crotch",
            "BustApexL",
            "BustApexR",
            "NeckFront",
            "NeckBack",
            "NeckSideL",
            "NeckSideR",
            "ShoulderL",
            "ShoulderR",
            "UnderarmL",
            "UnderarmR",
            "ElbowL",
            "ElbowR",
            "WristL",
            "WristR",
            "WaistFront",
            "WaistBack",
            "WaistSideL",
            "WaistSideR",
        ]
    );
    let lines: Vec<String> = RefLineKey::ALL.iter().map(|k| format!("{k:?}")).collect();
    assert_eq!(
        lines,
        [
            "CenterFront",
            "CenterBack",
            "Bust",
            "Underbust",
            "Waist",
            "Hips",
            "SideL",
            "SideR",
            "ShoulderLineL",
            "ShoulderLineR",
            "NeckBase",
            "ArmholeL",
            "ArmholeR",
        ]
    );
    let measures: Vec<String> = MeasureKey::ALL.iter().map(|k| format!("{k:?}")).collect();
    assert_eq!(
        measures,
        [
            "Height",
            "Bust",
            "Underbust",
            "Waist",
            "Hips",
            "Shoulders",
            "ArmLength",
            "Rise"
        ]
    );
    for (index, key) in LandmarkKey::ALL.into_iter().enumerate() {
        assert_eq!(key.index(), index);
        assert_eq!(LandmarkKey::from_code(key.code()), Some(key));
    }
    for (index, key) in RefLineKey::ALL.into_iter().enumerate() {
        assert_eq!(key.index(), index);
        assert_eq!(RefLineKey::from_code(key.code()), Some(key));
    }
    assert_eq!(LandmarkKey::from_code(21), None);
    assert_eq!(RefLineKey::from_code(13), None);
    assert_eq!(MeasureKey::from_code(8), None);
    assert_eq!(LandmarkKey::WaistSideR.code(), 20);
    assert_eq!(RefLineKey::ArmholeR.code(), 12);

    let closed: Vec<String> = RefLineKey::ALL
        .into_iter()
        .filter(|k| k.is_closed())
        .map(|k| format!("{k:?}"))
        .collect();
    assert_eq!(
        closed,
        [
            "Bust",
            "Underbust",
            "Waist",
            "Hips",
            "NeckBase",
            "ArmholeL",
            "ArmholeR"
        ]
    );
}

// ---------------------------------------------------------------------------
// The references of the female body
// ---------------------------------------------------------------------------

#[test]
fn body_has_every_reference_and_every_line_is_valid() {
    let asset = body();
    assert!(asset.refs.is_complete());
    let keys: Vec<LandmarkKey> = asset.refs.landmarks.iter().map(|l| l.0).collect();
    assert_eq!(keys, LandmarkKey::ALL);
    let keys: Vec<RefLineKey> = asset.refs.lines.iter().map(|l| l.0).collect();
    assert_eq!(keys, RefLineKey::ALL);

    for (key, point) in &asset.refs.landmarks {
        assert!(point.is_on(&asset.topology), "{key:?}");
        assert!(point.is_canonical(), "{key:?}");
        assert_eq!(asset.refs.landmark(*key), Some(*point));
    }
    let paths = asset
        .refs
        .lines
        .iter()
        .map(|(key, path)| (format!("{key:?}"), key.is_closed(), path));
    let refs = Refs { asset: &asset };
    let shoulders = [("shoulder width".to_owned(), false, refs.shoulders())];
    for (name, closed, path) in paths.chain(shoulders) {
        assert_eq!(path.validate(&asset.topology), Ok(()), "{name}");
        assert_eq!(path.closed, closed, "{name}");
        assert!(path.points.len() >= 8, "{name}");
        // Lines are made of points on edges and vertices only.
        assert!(
            path.points.iter().all(|p| !matches!(p, PathPoint::Face(_))),
            "{name} has a point inside a face"
        );
        // No line passes twice through the same place.
        let mut places: Vec<(u8, u32)> = path
            .points
            .iter()
            .map(|p| match p {
                PathPoint::Vertex(v) => (0, v.0),
                PathPoint::Edge { edge, .. } => (1, edge.0),
                PathPoint::Face(p) => (2, p.face.0),
            })
            .collect();
        places.sort_unstable();
        places.dedup();
        assert_eq!(places.len(), path.points.len(), "{name} repeats a place");
        let length = path.length(&asset.topology, &asset.neutral);
        assert!(length.is_finite() && length > 100.0, "{name}: {length} mm");
    }
}

/// Lines start, end and pass where their landmarks are: exactly, as points
/// of the path, where the landmark is on an edge or a vertex.
#[test]
fn lines_pass_through_their_landmarks() {
    use LandmarkKey as L;
    use RefLineKey as R;
    let asset = body();
    let refs = Refs { asset: &asset };
    let first = |key: R| refs.line(key).points[0];
    let last = |key: R| *refs.line(key).points.last().expect("points");
    let contains = |key: R, landmark: L| refs.line(key).points.contains(&refs.on_path(landmark));

    assert_eq!(first(R::CenterFront), refs.on_path(L::NeckFront));
    assert_eq!(last(R::CenterFront), refs.on_path(L::Crotch));
    assert_eq!(first(R::CenterBack), refs.on_path(L::NeckBack));
    assert_eq!(last(R::CenterBack), refs.on_path(L::Crotch));

    assert_eq!(
        first(R::Bust)
            .position_f64(&asset.topology, &asset.neutral)
            .x,
        0.0
    );
    assert!(contains(R::Bust, L::BustApexL) && contains(R::Bust, L::BustApexR));
    assert_eq!(first(R::Waist), refs.on_path(L::WaistFront));
    assert!(contains(R::Waist, L::WaistBack));

    assert_eq!(first(R::NeckBase), refs.on_path(L::NeckFront));
    for landmark in [L::NeckSideL, L::NeckBack, L::NeckSideR] {
        assert!(contains(R::NeckBase, landmark), "{landmark:?}");
    }
    for (line, neck, shoulder) in [
        (R::ShoulderLineL, L::NeckSideL, L::ShoulderL),
        (R::ShoulderLineR, L::NeckSideR, L::ShoulderR),
    ] {
        assert_eq!(first(line), refs.on_path(neck));
        assert_eq!(last(line), refs.on_path(shoulder));
    }
    for (side, armhole, shoulder, underarm) in [
        (R::SideL, R::ArmholeL, L::ShoulderL, L::UnderarmL),
        (R::SideR, R::ArmholeR, L::ShoulderR, L::UnderarmR),
    ] {
        assert_eq!(first(side), refs.on_path(underarm));
        assert_eq!(first(armhole), refs.on_path(shoulder));
        assert!(contains(armhole, underarm));
    }
    let shoulders = refs.shoulders();
    assert_eq!(shoulders.points[0], refs.on_path(L::ShoulderL));
    assert_eq!(shoulders.points.last(), Some(&refs.on_path(L::ShoulderR)));
    assert!(shoulders.points.contains(&refs.on_path(L::NeckBack)));

    // The side waist points are where two lines cross, inside a face: on
    // both lines, to the rounding.
    for (landmark, side) in [(L::WaistSideL, R::SideL), (L::WaistSideR, R::SideR)] {
        let p = refs.at(landmark);
        assert!(distance_to_polyline(p, &refs.points(R::Waist), true) < SAME_POINT_MM);
        assert!(distance_to_polyline(p, &refs.points(side), false) < SAME_POINT_MM);
    }
    // The side lines cross the hip line and end at the knee, the height
    // `SIDE_LINE_END_HEIGHT`, or just past it, by less than an edge.
    let hips = refs.points(R::Hips);
    let end_y = recipes::SIDE_LINE_END_HEIGHT * refs.at(L::TopOfHead).y;
    for side in [R::SideL, R::SideR] {
        let points = refs.points(side);
        let end = points[points.len() - 1].y;
        assert!(end <= end_y && end_y - end < 20.0, "{side:?} ends at {end}");
        assert!(points[points.len() - 2].y > end_y);
        let on_hips = at_height(&points, hips[0].y);
        assert!(distance_to_polyline(on_hips, &hips, true) < SAME_POINT_MM);
    }
    // Landmarks that are vertices of the mesh, by their recipes.
    for landmark in [
        L::TopOfHead,
        L::Sole,
        L::Crotch,
        L::BustApexL,
        L::UnderarmL,
        L::NeckFront,
    ] {
        assert!(
            matches!(refs.on_path(landmark), PathPoint::Vertex(_)),
            "{landmark:?}"
        );
    }
}

#[test]
fn references_are_mirror_symmetric() {
    use LandmarkKey as L;
    use RefLineKey as R;
    let asset = body();
    let refs = Refs { asset: &asset };
    for (left, right) in [
        (L::BustApexL, L::BustApexR),
        (L::NeckSideL, L::NeckSideR),
        (L::ShoulderL, L::ShoulderR),
        (L::UnderarmL, L::UnderarmR),
        (L::ElbowL, L::ElbowR),
        (L::WristL, L::WristR),
        (L::WaistSideL, L::WaistSideR),
    ] {
        let (l, r) = (refs.at(left), refs.at(right));
        assert!(l.x > 0.0 && r.x < 0.0, "{left:?} is not on the body's left");
        assert!(
            l.distance(mirror(r)) < SAME_POINT_MM,
            "{left:?}: {l} and {r}"
        );
    }
    for on_plane in [
        L::TopOfHead,
        L::Crotch,
        L::NeckFront,
        L::NeckBack,
        L::WaistFront,
        L::WaistBack,
    ] {
        assert_eq!(refs.at(on_plane).x, 0.0, "{on_plane:?}");
    }
    // A left line is the mirror image of the right one, point by point.
    for (left, right) in [
        (R::SideL, R::SideR),
        (R::ShoulderLineL, R::ShoulderLineR),
        (R::ArmholeL, R::ArmholeR),
    ] {
        let (l, r) = (refs.points(left), refs.points(right));
        assert_eq!(l.len(), r.len(), "{left:?}");
        for (p, q) in l.iter().zip(&r) {
            assert!(p.distance(mirror(*q)) < SAME_POINT_MM, "{left:?}");
        }
    }
    // A ring that starts on the centre front is its own mirror image walked
    // the other way; so is the path of the shoulder width.
    for ring in [R::Bust, R::Underbust, R::Waist, R::Hips, R::NeckBase] {
        let points = refs.points(ring);
        let n = points.len();
        for i in 0..n {
            let q = mirror(points[(n - i) % n]);
            assert!(points[i].distance(q) < SAME_POINT_MM, "{ring:?} at {i}");
        }
    }
    let points = refs.positions(refs.shoulders());
    for (p, q) in points.iter().zip(points.iter().rev()) {
        assert!(p.distance(mirror(*q)) < SAME_POINT_MM);
    }
    for line in [R::CenterFront, R::CenterBack] {
        assert!(refs.points(line).iter().all(|p| p.x == 0.0), "{line:?}");
    }
}

/// Each line lies in the plane its recipe cuts with, and goes the way its
/// key promises.
#[test]
fn lines_are_planar_and_run_the_right_way() {
    use LandmarkKey as L;
    use RefLineKey as R;
    let asset = body();
    let refs = Refs { asset: &asset };

    // Girths are level, start on the centre front and go round by the
    // body's left: counter-clockwise seen from above.
    for ring in [R::Bust, R::Underbust, R::Waist, R::Hips] {
        let points = refs.points(ring);
        let y = points[0].y;
        assert!(
            points.iter().all(|p| (p.y - y).abs() < ON_PLANE_MM),
            "{ring:?}"
        );
        assert_eq!(points[0].x, 0.0);
        assert!(points[0].z > 0.0 && points[1].x > 0.0, "{ring:?}");
        assert!(area_vector(&points).y > 0.0, "{ring:?}");
        // The trunk only: no arm, no hand.
        let underarm = refs.at(L::UnderarmL).x;
        assert!(
            points.iter().all(|p| p.x.abs() < underarm + 40.0),
            "{ring:?}"
        );
    }
    // The neck base: a plane through the three neck points, rising to the back.
    let (front, left, right) = (
        refs.at(L::NeckFront),
        refs.at(L::NeckSideL),
        refs.at(L::NeckSideR),
    );
    let normal = (left - front).cross(right - front).normalize();
    assert!(normal.y > 0.9 && normal.z > 0.0);
    let points = refs.points(R::NeckBase);
    assert!(
        points
            .iter()
            .all(|p| normal.dot(*p - front).abs() < ON_PLANE_MM)
    );
    assert!(points[1].x > 0.0 && area_vector(&points).y > 0.0);

    // Side plane: the shoulder lines, at the depth of the underarm points.
    // They and the side lines, which start at that depth, run downward.
    let z = refs.at(L::UnderarmL).z;
    for line in [R::ShoulderLineL, R::ShoulderLineR] {
        let points = refs.points(line);
        assert!(
            points.iter().all(|p| (p.z - z).abs() < ON_PLANE_MM),
            "{line:?}"
        );
    }
    for line in [R::SideL, R::SideR, R::ShoulderLineL, R::ShoulderLineR] {
        let points = refs.points(line);
        assert!(
            points.windows(2).all(|w| w[1].y < w[0].y + ON_PLANE_MM),
            "{line:?} climbs"
        );
    }
    assert_eq!(refs.points(R::SideL)[0].z, z);
    for line in [R::ShoulderLineL, R::ShoulderLineR] {
        let points = refs.points(line);
        assert!(
            points.windows(2).all(|w| w[1].x.abs() > w[0].x.abs()),
            "{line:?}"
        );
    }
    // Armholes: seen edge-on from the front, down the front first.
    for (ring, shoulder, underarm) in [
        (R::ArmholeL, L::ShoulderL, L::UnderarmL),
        (R::ArmholeR, L::ShoulderR, L::UnderarmR),
    ] {
        let (s, u) = (refs.at(shoulder), refs.at(underarm));
        let normal = (u - s).cross(DVec3::Z).normalize();
        let points = refs.points(ring);
        assert!(
            points
                .iter()
                .all(|p| normal.dot(*p - s).abs() < ON_PLANE_MM),
            "{ring:?}"
        );
        assert!(points[1].z > points[0].z && points[points.len() - 1].z < points[0].z);
        // The underarm point is the lowest of the ring, the shoulder point
        // the highest but for the facets beside it.
        let lowest = points.iter().map(|p| p.y).fold(f64::INFINITY, f64::min);
        let highest = points.iter().map(|p| p.y).fold(f64::NEG_INFINITY, f64::max);
        assert_eq!(lowest, u.y);
        assert!(highest - s.y < 2.0);
    }
    // Centre lines run from the neck down to the crotch.
    for line in [R::CenterFront, R::CenterBack] {
        let points = refs.points(line);
        assert!(points[0].y > points[points.len() - 1].y + 500.0);
    }
    assert!(refs.points(R::CenterFront).iter().all(|p| p.z > 0.0));
    // The shoulder width passes behind the neck, over the back.
    let across = refs.positions(refs.shoulders());
    assert!(across.iter().all(|p| p.z <= z + ON_PLANE_MM));
}

/// The side line is a side seam (decision "M2 — linea del fianco"): it
/// gives the front and the back the same width at the waist and at the hips,
/// and seen from the side it is one smooth line: forward from the underarm
/// point to the waist, back to the hips, plumb from there down.
#[test]
fn side_lines_balance_waist_and_hips() {
    use LandmarkKey as L;
    use RefLineKey as R;
    let asset = body();
    let refs = Refs { asset: &asset };
    let (waist, hips) = (refs.points(R::Waist), refs.points(R::Hips));
    let side = refs.points(R::SideL);
    let (waist_y, hips_y) = (waist[0].y, hips[0].y);

    let (front, back) = half_arcs(&waist, refs.at(L::WaistSideL));
    assert!(
        (front - back - recipes::SIDE_WAIST_FRONT_EXTRA_MM).abs() < SIDE_BALANCE_MM,
        "waist: front {front}, back {back}"
    );
    let on_hips = at_height(&side, hips_y);
    let (front, back) = half_arcs(&hips, on_hips);
    assert!(
        (front - back - recipes::SIDE_HIPS_FRONT_EXTRA_MM).abs() < SIDE_BALANCE_MM,
        "hips: front {front}, back {back}"
    );
    // The old line, plumb from the underarm point, gave a front 67 mm wider
    // than the back at the waist: the new one is well in front of it there.
    let on_waist = refs.at(L::WaistSideL);
    assert!(on_waist.z > side[0].z + 20.0);
    assert!(on_waist.z > on_hips.z + 20.0);

    // Seen from the side: only forward down to the waist, only backward down
    // to the hips, then plumb.
    for w in side.windows(2) {
        let (a, b) = (w[0], w[1]);
        if b.y >= waist_y {
            assert!(b.z > a.z - SIDE_WOBBLE_MM, "backward at {}", b.y);
        } else if a.y <= waist_y && b.y >= hips_y {
            assert!(b.z < a.z + SIDE_WOBBLE_MM, "forward at {}", b.y);
        } else if a.y <= hips_y {
            assert!(
                (b.z - on_hips.z).abs() < SIDE_WOBBLE_MM,
                "not plumb at {}",
                b.y
            );
        }
    }
    // No zigzag and no jump: over any stretch 20 mm tall or more the line
    // leans less than `SIDE_LEAN`.
    for (i, a) in side.iter().enumerate() {
        for b in &side[i + 1..] {
            if a.y - b.y >= SIDE_LEAN_SPAN_MM {
                let lean = (b.z - a.z).abs() / (a.y - b.y);
                assert!(lean < SIDE_LEAN, "lean {lean} from {} to {}", a.y, b.y);
            }
        }
    }
    // Along the side of the body: never far inside its outline seen from
    // the front, at the waist on its very edge.
    let widest = waist.iter().map(|p| p.x).fold(f64::MIN, f64::max);
    assert!(widest - on_waist.x < 2.0);
}

/// Where a dressmaker expects them: anatomical proportions of an adult
/// woman, as fractions of the stature unless they are lengths.
#[test]
#[allow(clippy::too_many_lines)]
fn references_are_at_plausible_places() {
    use LandmarkKey as L;
    use RefLineKey as R;
    let asset = body();
    let refs = Refs { asset: &asset };
    let level = |key: L| refs.level(refs.at(key).y);
    let within = |what: &str, value: f64, lo: f64, hi: f64| {
        assert!(
            (lo..=hi).contains(&value),
            "{what}: {value} is outside {lo}..{hi}"
        );
    };

    assert_eq!(refs.at(L::Sole).y, 0.0);
    let stature = refs.at(L::TopOfHead).y;
    let top = asset.neutral.iter().map(|p| p.y).fold(f32::MIN, f32::max);
    assert_eq!(stature, f64::from(top));

    within("crotch", level(L::Crotch), 0.44, 0.49);
    within(
        "hip line",
        refs.level(refs.points(R::Hips)[0].y),
        0.49,
        0.55,
    );
    // The plan's example: the waist between 58 and 66 % of the stature.
    within("waist", level(L::WaistFront), 0.58, 0.66);
    within(
        "underbust",
        refs.level(refs.points(R::Underbust)[0].y),
        0.67,
        0.72,
    );
    within("bust points", level(L::BustApexL), 0.70, 0.75);
    within("underarm", level(L::UnderarmL), 0.73, 0.78);
    within("shoulder points", level(L::ShoulderL), 0.79, 0.84);
    within("pit of the throat", level(L::NeckFront), 0.80, 0.85);
    within("neck side", level(L::NeckSideL), 0.82, 0.86);
    within("back neck point", level(L::NeckBack), 0.83, 0.87);
    within("elbow", level(L::ElbowL), 0.60, 0.75);
    within("wrist", level(L::WristL), 0.50, 0.68);

    // In order up the body, and the neck base rises from front to side to back.
    let heights = [
        refs.at(L::Crotch).y,
        refs.points(R::Hips)[0].y,
        refs.at(L::WaistFront).y,
        refs.points(R::Underbust)[0].y,
        refs.at(L::BustApexL).y,
        refs.at(L::UnderarmL).y,
        refs.at(L::ShoulderL).y,
        refs.at(L::NeckFront).y,
        refs.at(L::NeckSideL).y,
        refs.at(L::NeckBack).y,
    ];
    assert!(heights.windows(2).all(|w| w[0] < w[1]), "{heights:?}");

    // Bust points: symmetric within 2 mm (the plan's example), in front of
    // everything else on the bust line, 16 to 23 cm apart.
    let (apex_l, apex_r) = (refs.at(L::BustApexL), refs.at(L::BustApexR));
    assert!(apex_l.distance(mirror(apex_r)) < 2.0);
    within("bust point distance", apex_l.distance(apex_r), 160.0, 230.0);
    let front = refs
        .points(R::Bust)
        .iter()
        .map(|p| p.z)
        .fold(f64::MIN, f64::max);
    assert_eq!(front, apex_l.z);
    // Hip line: at the middle of the seat, the stretch where the buttocks
    // are within `SEAT_PLATEAU_MM` of their most backward point. The stretch
    // is found here level by level, upward from the crotch.
    let hips = refs.points(R::Hips);
    let seat = hips.iter().map(|p| -p.z).fold(f64::MIN, f64::max);
    let behind_all = asset
        .neutral
        .iter()
        .filter(|p| {
            f64::from(p.y) > refs.at(L::Crotch).y && f64::from(p.y) < refs.at(L::WaistFront).y
        })
        .map(|p| -f64::from(p.z))
        .fold(f64::MIN, f64::max);
    assert!(
        seat <= behind_all && behind_all - seat < SEAT_DEPTH_MM,
        "seat {seat}, most backward {behind_all}"
    );
    let levels: Vec<f64> = (1..2000_u32)
        .map(|k| refs.at(L::Crotch).y + 0.25 * f64::from(k))
        .take_while(|&y| y < refs.at(L::WaistFront).y)
        .filter(|&y| seat_depth(&asset, y) >= behind_all - recipes::SEAT_PLATEAU_MM)
        .collect();
    let (low, high) = (levels[0], levels[levels.len() - 1]);
    // One stretch, a few centimetres tall, with the hip line in the middle.
    assert!(levels.windows(2).all(|w| w[1] - w[0] < 0.3));
    within("height of the seat", high - low, 20.0, 60.0);
    assert!(
        (hips[0].y - f64::midpoint(low, high)).abs() < SEAT_MIDDLE_MM,
        "hip line at {}, seat from {low} to {high}",
        hips[0].y
    );
    // Waist: no level section of the trunk nearby is tighter.
    let waist = MeasureDef::HullGirth { line: R::Waist }
        .evaluate(&asset.refs, &asset.topology, &asset.neutral)
        .expect("the waist");
    for other in [R::Underbust, R::Hips, R::Bust] {
        let girth = MeasureDef::HullGirth { line: other }
            .evaluate(&asset.refs, &asset.topology, &asset.neutral)
            .expect("a girth");
        assert!(girth > waist + 30.0, "{other:?}: {girth}");
    }

    // Shoulders, neck, armholes.
    within("shoulder line", refs.length(R::ShoulderLineL), 110.0, 150.0);
    within("neck base", refs.length(R::NeckBase), 330.0, 420.0);
    within("armhole", refs.length(R::ArmholeL), 320.0, 420.0);
    within(
        "shoulder point from the plane of symmetry",
        refs.at(L::ShoulderL).x,
        160.0,
        200.0,
    );
    within(
        "neck side from the plane of symmetry",
        refs.at(L::NeckSideL).x,
        45.0,
        75.0,
    );
    // The shoulder point is above the joint, the skin a few centimetres from it.
    let joint = SHOULDER_JOINT;
    within(
        "skin over the shoulder joint",
        refs.at(L::ShoulderL).distance(joint),
        30.0,
        60.0,
    );
    within(
        "skin over the elbow joint",
        refs.at(L::ElbowL).distance(ELBOW_JOINT),
        10.0,
        40.0,
    );
    within(
        "skin over the wrist joint",
        refs.at(L::WristL).distance(WRIST_JOINT),
        5.0,
        25.0,
    );
    // Underarm points: where the trunk ends and the arm begins.
    within(
        "underarm from the plane of symmetry",
        refs.at(L::UnderarmL).x,
        120.0,
        170.0,
    );
    // Centre front longer than centre back from the neck: it starts lower
    // but goes over the bust and round the belly.
    within("centre front", refs.length(R::CenterFront), 600.0, 760.0);
    within("centre back", refs.length(R::CenterBack), 600.0, 760.0);
}

#[test]
fn neutral_body_measures_what_it_should() {
    use LandmarkKey as L;
    use RefLineKey as R;
    let asset = body();
    let refs = Refs { asset: &asset };
    let (topo, pos) = (&asset.topology, asset.neutral.as_slice());
    let measured = asset
        .measures
        .evaluate(&asset.refs, topo, pos)
        .expect("every measurement");
    for ((key, value), expected) in MeasureKey::ALL.iter().zip(measured).zip(NEUTRAL_MM) {
        assert!(
            (value - expected).abs() < NEUTRAL_DRIFT_MM,
            "{key:?}: {value} mm, expected {expected}"
        );
    }
    // Anatomical ranges of an adult woman, mm: what the fitting starts from.
    let ranges: [(f64, f64); MeasureKey::COUNT] = [
        (1500.0, 1900.0),
        (780.0, 1000.0),
        (650.0, 850.0),
        (580.0, 800.0),
        (840.0, 1050.0),
        (340.0, 440.0),
        (430.0, 620.0),
        (230.0, 320.0),
    ];
    for ((key, value), (lo, hi)) in MeasureKey::ALL.iter().zip(measured).zip(ranges) {
        assert!((lo..=hi).contains(&value), "{key:?}: {value} mm");
    }

    // The definitions, one by one, against what they mean.
    let defs = &asset.measures;
    assert_eq!(defs.get(MeasureKey::Height), &MeasureDef::Height);
    assert_eq!(measured[0], refs.at(L::TopOfHead).y - refs.at(L::Sole).y);
    for (key, line) in [
        (MeasureKey::Bust, R::Bust),
        (MeasureKey::Underbust, R::Underbust),
        (MeasureKey::Waist, R::Waist),
        (MeasureKey::Hips, R::Hips),
    ] {
        assert_eq!(defs.get(key), &MeasureDef::HullGirth { line });
        // A taut tape is never longer than the line on the skin, and not
        // much shorter: the hollows it bridges are shallow.
        let on_skin = refs.length(line);
        let taut = measured[key.index()];
        assert!(
            taut <= on_skin + 1e-9 && taut > 0.95 * on_skin,
            "{key:?}: {taut} of {on_skin}"
        );
    }
    // Between the breasts the tape leaves the skin: centimetres, not mm.
    assert!(refs.length(R::Bust) - measured[MeasureKey::Bust.index()] > 10.0);
    assert_eq!(measured[5], refs.shoulders().length(topo, pos));
    // Across the back, longer than the straight line between the shoulder points.
    let straight = refs.at(L::ShoulderL).distance(refs.at(L::ShoulderR));
    assert!(measured[5] > straight && measured[5] < 1.2 * straight);
    assert_eq!(
        defs.get(MeasureKey::ArmLength),
        &MeasureDef::Polyline {
            points: vec![L::ShoulderL, L::ElbowL, L::WristL]
        }
    );
    let arm = refs.at(L::ShoulderL).distance(refs.at(L::ElbowL))
        + refs.at(L::ElbowL).distance(refs.at(L::WristL));
    assert!((measured[6] - arm).abs() < 1e-9);
    assert_eq!(
        defs.get(MeasureKey::Rise),
        &MeasureDef::Drop {
            from: R::Waist,
            to: L::Crotch
        }
    );
    let rise = refs.at(L::WaistFront).y - refs.at(L::Crotch).y;
    assert!((measured[7] - rise).abs() < ON_PLANE_MM);

    // Measurements follow the body: twice the size, twice the lengths.
    let doubled: Vec<Vec3A> = pos.iter().map(|p| *p * 2.0).collect();
    let twice = defs
        .evaluate(&asset.refs, topo, &doubled)
        .expect("measurements");
    for (a, b) in measured.iter().zip(twice) {
        assert!((b - 2.0 * a).abs() < 1e-6, "{a} and {b}");
    }
    // Too few positions: not a number, not a panic.
    let short = defs
        .evaluate(&asset.refs, topo, &pos[..100])
        .expect("measurements");
    assert!(short.iter().any(|x| x.is_nan()));
    // A body without references measures nothing.
    let nothing = MeasureDefs::default().evaluate(&BodyRefs::default(), topo, pos);
    assert_eq!(nothing, Some([0.0; MeasureKey::COUNT]));
    assert_eq!(
        MeasureDef::Height.evaluate(&BodyRefs::default(), topo, pos),
        None
    );
}

// ---------------------------------------------------------------------------
// The recipes
// ---------------------------------------------------------------------------

/// The recipes on the versioned body give its references back: the lines
/// exactly, the landmarks to the rounding (the joints here have six
/// decimals, the converter's have all of them).
#[test]
fn recipes_give_the_versioned_references() {
    let asset = body();
    let (found, measures) =
        body_references(&asset.topology, &asset.neutral, &joints()).expect("a body");
    assert_eq!(found.lines, asset.refs.lines);
    assert_eq!(measures, asset.measures);
    let found_asset = asset
        .clone()
        .with_refs(found, measures)
        .expect("valid references");
    let (new, old) = (
        Refs {
            asset: &found_asset,
        },
        Refs { asset: &asset },
    );
    for key in LandmarkKey::ALL {
        assert!(new.at(key).distance(old.at(key)) < SAME_POINT_MM, "{key:?}");
    }
    // Deterministic.
    let again = body_references(&asset.topology, &asset.neutral, &joints()).expect("a body");
    assert_eq!(again.0, found_asset.refs);
}

/// The recipes read a body by its shape, not by its size or by where it
/// stands: bigger and moved along the plane of symmetry, the same references.
#[test]
fn recipes_do_not_depend_on_size_or_place() {
    let asset = body();
    let offset = Vec3A::new(0.0, 250.0, -75.0);
    let scale = 1.125_f32;
    let moved: Vec<Vec3A> = asset.neutral.iter().map(|p| *p * scale + offset).collect();
    let mut joints = joints();
    for arm in &mut joints.arms {
        for joint in [&mut arm.shoulder, &mut arm.elbow, &mut arm.wrist] {
            *joint = *joint * f64::from(scale) + offset.as_dvec3();
        }
    }
    let (found, _) = body_references(&asset.topology, &moved, &joints).expect("a body");
    assert!(found.is_complete());
    let moved_asset = BodyAsset {
        neutral: moved,
        ..asset.clone()
    }
    .with_refs(found, MeasureDefs::default())
    .expect("valid references");
    let (new, old) = (
        Refs {
            asset: &moved_asset,
        },
        Refs { asset: &asset },
    );
    // The same places on the body, within a facet: the search of the waist
    // level and the nearest points round differently.
    for key in LandmarkKey::ALL {
        let expected = old.at(key) * f64::from(scale) + offset.as_dvec3();
        assert!(new.at(key).distance(expected) < 1.0, "{key:?}");
    }
    for key in RefLineKey::ALL {
        let ratio = new.length(key) / old.length(key);
        assert!((ratio - f64::from(scale)).abs() < 2e-3, "{key:?}: {ratio}");
    }
}

#[test]
fn recipes_refuse_what_is_not_a_body() {
    let joints = joints();
    // A sphere has no limbs.
    let sphere = shapes::icosphere(8);
    assert!(matches!(
        body_references(&sphere.topology, &sphere.positions, &joints),
        Err(RecipeError::Shape(_))
    ));
    // A sheet is not closed; positions must fit the topology and be finite.
    let sheet = shapes::grid(4, 4);
    assert_eq!(
        body_references(&sheet.topology, &sheet.positions, &joints),
        Err(RecipeError::NotABody)
    );
    let asset = body();
    assert_eq!(
        body_references(&asset.topology, &asset.neutral[1..], &joints),
        Err(RecipeError::NotABody)
    );
    let mut broken = asset.neutral.clone();
    broken[77].y = f32::NAN;
    assert_eq!(
        body_references(&asset.topology, &broken, &joints),
        Err(RecipeError::NotABody)
    );
    // A body lying on its back: the recipes are for a standing figure.
    let lying: Vec<Vec3A> = asset
        .neutral
        .iter()
        .map(|p| Vec3A::new(p.x, p.z, -p.y))
        .collect();
    assert!(body_references(&asset.topology, &lying, &joints).is_err());
    // A body that is not symmetric: shifted off the plane.
    let shifted: Vec<Vec3A> = asset.neutral.iter().map(|p| *p + Vec3A::X * 3.0).collect();
    assert!(matches!(
        body_references(&asset.topology, &shifted, &joints),
        Err(RecipeError::Shape(_))
    ));
    // A child's size: arms shorter than a limb is long. Refused, not misread.
    let small: Vec<Vec3A> = asset.neutral.iter().map(|p| *p * 0.5).collect();
    assert!(body_references(&asset.topology, &small, &joints).is_err());
    // Joints that are nowhere.
    let mut nowhere = joints;
    nowhere.arms[0].elbow = DVec3::NAN;
    assert!(body_references(&asset.topology, &asset.neutral, &nowhere).is_err());
    // The messages say what and how much.
    let error = RecipeError::Implausible {
        what: "height of the waist line",
        value: 0.7,
        range: recipes::WAIST_HEIGHT,
    };
    assert_eq!(
        error.to_string(),
        "height of the waist line is 0.7000, outside the plausible range [0.58, 0.66]"
    );
}

// ---------------------------------------------------------------------------
// Rules and layout
// ---------------------------------------------------------------------------

/// A cube with two landmarks, a ring and an open line.
fn cube_with_refs() -> BodyAsset {
    let cube = shapes::cube();
    let faces = cube.topology.face_count();
    let field: Vec<f64> = cube
        .positions
        .iter()
        .map(|p| f64::from(p.y) - 10.0)
        .collect();
    let ring = section_loops(&cube.topology, &field)
        .expect("closed")
        .pop()
        .expect("one loop");
    let edge = edge_between(&cube.topology, VertexId(0), VertexId(1));
    let line = SurfacePath {
        points: vec![
            PathPoint::Vertex(VertexId(0)),
            PathPoint::Edge { edge, t: 0.25 },
            PathPoint::Vertex(VertexId(1)),
        ],
        closed: false,
    };
    let refs = BodyRefs {
        landmarks: vec![
            (
                LandmarkKey::TopOfHead,
                SurfacePoint::at_vertex(&cube.topology, VertexId(7)),
            ),
            (
                LandmarkKey::Sole,
                SurfacePoint::at_vertex(&cube.topology, VertexId(0)),
            ),
            (
                LandmarkKey::Crotch,
                SurfacePoint::new(FaceId(3), [0.25, 0.5]).expect("inside"),
            ),
        ],
        lines: vec![
            (RefLineKey::CenterFront, line.clone()),
            (RefLineKey::Waist, ring),
        ],
    };
    let mut measures = MeasureDefs::default();
    measures.defs[0] = MeasureDef::Height;
    measures.defs[1] = MeasureDef::HullGirth {
        line: RefLineKey::Waist,
    };
    measures.defs[2] = MeasureDef::PathLength { path: line };
    measures.defs[3] = MeasureDef::Polyline {
        points: vec![
            LandmarkKey::Sole,
            LandmarkKey::Crotch,
            LandmarkKey::TopOfHead,
        ],
    };
    measures.defs[4] = MeasureDef::Drop {
        from: RefLineKey::Waist,
        to: LandmarkKey::Sole,
    };
    BodyAsset::from_parts(
        5,
        cube.topology,
        cube.positions,
        (0..faces).collect(),
        Vec::new(),
    )
    .and_then(|asset| asset.with_refs(refs, measures))
    .expect("a valid asset")
}

#[test]
fn cube_measures_what_its_definitions_say() {
    let asset = cube_with_refs();
    let bytes = asset.encode();
    assert_eq!(BodyAsset::decode(&bytes).as_ref(), Ok(&asset));
    let measured = asset
        .measures
        .evaluate(&asset.refs, &asset.topology, &asset.neutral)
        .expect("measurements");
    // Stature of the cube, perimeter of its section, an edge, two segments,
    // the height of the section above the bottom; then nothing, three times.
    assert_eq!(measured[0], 100.0);
    assert!((measured[1] - 400.0).abs() < 1e-9);
    assert_eq!(measured[2], 100.0);
    let crotch = asset
        .refs
        .landmark_position(LandmarkKey::Crotch, &asset.topology, &asset.neutral)
        .expect("the landmark");
    let (bottom, top) = (DVec3::splat(-50.0), DVec3::splat(50.0));
    assert!((measured[3] - (bottom.distance(crotch) + crotch.distance(top))).abs() < 1e-4);
    assert!((measured[4] - 60.0).abs() < 1e-9);
    assert_eq!(measured[5..], [0.0; 3]);
    assert!(!asset.refs.is_complete());
    assert_eq!(asset.refs.landmark(LandmarkKey::NeckBack), None);
    assert!(asset.refs.line(RefLineKey::Hips).is_none());
}

/// Rules the references must obey: `validate` names the broken one, and what
/// `encode` writes of a broken asset does not decode.
#[test]
#[allow(clippy::too_many_lines)]
fn validation_errors_say_what_is_wrong() {
    use AssetError as E;
    let asset = cube_with_refs();
    let broken = |edit: &dyn Fn(&mut BodyAsset)| {
        let mut asset = asset.clone();
        edit(&mut asset);
        let error = asset.validate().expect_err("the edit breaks a rule");
        assert!(
            BodyAsset::decode(&asset.encode()).is_err(),
            "an invalid asset decodes"
        );
        assert_ne!(error.to_string(), "");
        error
    };
    assert_eq!(
        broken(&|a| a.refs.landmarks.swap(0, 1)),
        E::RefOrder {
            what: "landmark",
            index: 1
        }
    );
    assert_eq!(
        broken(&|a| a.refs.landmarks[1].0 = LandmarkKey::TopOfHead),
        E::RefOrder {
            what: "landmark",
            index: 1
        }
    );
    assert_eq!(
        broken(&|a| a.refs.lines.swap(0, 1)),
        E::RefOrder {
            what: "reference line",
            index: 1
        }
    );
    // Landmarks: off the mesh, outside the face, not canonical, not a number.
    for point in [
        SurfacePoint {
            face: FaceId(12),
            uv: [0.2, 0.2],
        },
        SurfacePoint {
            face: FaceId(0),
            uv: [0.8, 0.8],
        },
        SurfacePoint {
            face: FaceId(0),
            uv: [0.5, 1e-6],
        },
        SurfacePoint {
            face: FaceId(0),
            uv: [-0.0, 0.5],
        },
        SurfacePoint {
            face: FaceId(0),
            uv: [f32::NAN, 0.5],
        },
    ] {
        assert_eq!(
            broken(&|a| a.refs.landmarks[2].1 = point),
            E::Landmark {
                key: LandmarkKey::Crotch
            },
            "{point:?}"
        );
    }
    // Lines: open or closed against their key, too short, not a path.
    assert_eq!(
        broken(&|a| a.refs.lines[1].1.closed = false),
        E::RefLineShape {
            key: RefLineKey::Waist
        }
    );
    assert_eq!(
        broken(&|a| a.refs.lines[0].1.closed = true),
        E::RefLineShape {
            key: RefLineKey::CenterFront
        }
    );
    assert_eq!(
        broken(&|a| a.refs.lines[0].1.points.truncate(1)),
        E::RefLineShape {
            key: RefLineKey::CenterFront
        }
    );
    assert_eq!(
        broken(&|a| a.refs.lines[0].1.points[2] = PathPoint::Vertex(VertexId(7))),
        E::RefLine {
            key: RefLineKey::CenterFront,
            error: PathError::NoCommonFace { index: 1 }
        }
    );
    assert_eq!(
        broken(&|a| a.refs.lines[0].1.points[1] = PathPoint::Edge {
            edge: EdgeId(0),
            t: 1.0
        }),
        E::RefLine {
            key: RefLineKey::CenterFront,
            error: PathError::EdgeParameter { index: 1 }
        }
    );
    assert_eq!(
        broken(&|a| a.refs.lines[0].1.points[0] = PathPoint::Vertex(VertexId(8))),
        E::RefLine {
            key: RefLineKey::CenterFront,
            error: PathError::OutOfRange { index: 0 }
        }
    );
    // Measurements: only what the body has.
    assert_eq!(
        broken(&|a| {
            a.refs.landmarks.remove(0);
        }),
        E::Measure {
            index: 0,
            defect: MeasureDefect::MissingLandmark(LandmarkKey::TopOfHead)
        }
    );
    assert_eq!(
        broken(&|a| a.measures.defs[1] = MeasureDef::HullGirth {
            line: RefLineKey::Hips
        }),
        E::Measure {
            index: 1,
            defect: MeasureDefect::MissingLine(RefLineKey::Hips)
        }
    );
    assert_eq!(
        broken(&|a| {
            if let MeasureDef::PathLength { path } = &mut a.measures.defs[2] {
                path.points[2] = PathPoint::Vertex(VertexId(7));
            }
        }),
        E::Measure {
            index: 2,
            defect: MeasureDefect::Path(PathError::NoCommonFace { index: 1 })
        }
    );
    assert_eq!(
        broken(&|a| a.measures.defs[7] = MeasureDef::Polyline {
            points: vec![LandmarkKey::WristL]
        }),
        E::Measure {
            index: 7,
            defect: MeasureDefect::MissingLandmark(LandmarkKey::WristL)
        }
    );
    assert_eq!(
        broken(&|a| {
            a.measures.defs[4] = MeasureDef::Drop {
                from: RefLineKey::Waist,
                to: LandmarkKey::ElbowR,
            };
        }),
        E::Measure {
            index: 4,
            defect: MeasureDefect::MissingLandmark(LandmarkKey::ElbowR)
        }
    );
}

/// The content of the chunk `tag` of an encoded asset.
fn chunk(bytes: &[u8], tag: [u8; 4]) -> std::ops::Range<usize> {
    let mut at = 24;
    while at < bytes.len() {
        let len: [u8; 8] = bytes[at + 4..at + 12].try_into().expect("eight bytes");
        let len = usize::try_from(u64::from_le_bytes(len)).expect("fits");
        if bytes[at..at + 4] == tag {
            return at + 12..at + 12 + len;
        }
        at += 12 + len;
    }
    panic!("no chunk {tag:?}");
}

fn put_u32(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

#[test]
fn layout_errors_say_what_is_wrong() {
    use AssetError as E;
    let asset = cube_with_refs();
    let valid = asset.encode();
    let refs = chunk(&valid, *b"REFS");
    let meas = chunk(&valid, *b"MEAS");
    let decode_with = |at: usize, value: u32| {
        let mut bytes = valid.clone();
        put_u32(&mut bytes, at, value);
        BodyAsset::decode(&bytes).expect_err("the edit breaks the file")
    };
    // REFS: three landmarks of 16 bytes, the line count, then the first
    // line: key, closed flag, point count, points.
    assert_eq!(
        u32::from_le_bytes(valid[refs.start..refs.start + 4].try_into().expect("word")),
        3
    );
    assert_eq!(
        decode_with(refs.start + 4, 99),
        E::UnknownCode {
            what: "landmark key",
            code: 99
        }
    );
    let lines = refs.start + 4 + 3 * 16;
    assert_eq!(
        decode_with(lines + 4, 13),
        E::UnknownCode {
            what: "reference line key",
            code: 13
        }
    );
    assert_eq!(
        decode_with(lines + 8, 2),
        E::UnknownCode {
            what: "closed flag of a path",
            code: 2
        }
    );
    assert_eq!(
        decode_with(lines + 16, 3),
        E::UnknownCode {
            what: "kind of path point",
            code: 3
        }
    );
    // A point count the file cannot hold: refused before any allocation.
    assert!(matches!(
        decode_with(lines + 12, u32::MAX),
        E::Truncated {
            needed: 0x7_ffff_fff8,
            ..
        }
    ));
    assert!(matches!(
        decode_with(refs.start, u32::MAX),
        E::Truncated { .. }
    ));
    assert!(matches!(
        decode_with(lines, u32::MAX),
        E::Truncated { .. } | E::UnknownCode { .. }
    ));
    // MEAS: height (kind only), then the hull girth with its line.
    assert_eq!(
        decode_with(meas.start, 5),
        E::UnknownCode {
            what: "kind of measurement",
            code: 5
        }
    );
    assert_eq!(
        decode_with(meas.start + 8, 77),
        E::UnknownCode {
            what: "reference line key",
            code: 77
        }
    );
    // Every prefix of the two chunks is an error, and so is every word of
    // them set to an awkward value, unless it is another valid file.
    for cut in refs.start..valid.len() {
        assert!(
            BodyAsset::decode(&valid[..cut]).is_err(),
            "prefix of {cut} bytes"
        );
    }
    for at in (refs.start..valid.len() - 3).step_by(4) {
        for value in [0, 1, 2, 3, 7, 0x7fff_ffff, u32::MAX, f32::NAN.to_bits()] {
            let mut bytes = valid.clone();
            put_u32(&mut bytes, at, value);
            if let Ok(decoded) = BodyAsset::decode(&bytes) {
                assert_eq!(decoded.validate(), Ok(()));
                assert_eq!(decoded.encode(), bytes, "a non-canonical file is accepted");
            }
        }
    }
}

proptest! {
    // Each case decodes two megabytes: fewer cases.
    #![proptest_config(ProptestConfig::with_cases(64))]

    /// A word of the references of the real body replaced at random: an
    /// error or another valid body, never a panic.
    #[test]
    fn body_with_a_false_reference_never_panics(seed in any::<u64>()) {
        let mut rng = Rng(seed);
        let start = chunk(ASSET, *b"REFS").start;
        let at = start + 4 * rng.below((ASSET.len() - start) / 4);
        #[allow(clippy::cast_possible_truncation)]
        let value = match rng.below(4) {
            0 => rng.below(4) as u32,
            1 => u32::MAX - rng.below(2) as u32,
            2 => rng.below(30_000) as u32,
            _ => rng.next_u64() as u32,
        };
        let mut bytes = ASSET.to_vec();
        put_u32(&mut bytes, at, value);
        if let Ok(asset) = BodyAsset::decode(&bytes) {
            prop_assert_eq!(asset.validate(), Ok(()));
            prop_assert_eq!(asset.encode(), bytes);
        }
    }
}
