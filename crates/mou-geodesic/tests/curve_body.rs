//! Splines on the real body, in the hollows that the test shapes do not
//! have: under the bust, between the breasts, in the armpit.
//!
//! The body is read from `assets/body/female-v1.moubody` with a few lines of
//! code of its own (`neutral_body`): this crate depends on `mou-mesh` without
//! the `body` feature, by design (decision D28), and only the first two
//! chunks of the file are needed. The places are found with rays on the
//! neutral shape, in the frame of decision D15: Y up, +Z in front, +X on the
//! body's left.
//!
//! What "follows the hollow" means here: no stretch left to a geodesic
//! (`fallback_spans == 0`), points at most one step apart, and a length
//! within 1% of the geodesics between the same nodes. A line that zigzags
//! between the two slopes of a hollow fails the last one: the armhole below
//! was 1.6% longer when every point of the spline was projected on its own.

use glam::{DVec3, Vec3A};
use mou_geodesic::{BodySurface, CurveEvaluator, CurveInfo, CurveKind, CurvePath, SPLINE_STEP_MM};
use mou_math::Ray;
use mou_mesh::{Bvh, PathPoint, SurfacePoint, Topology, vertex_normals};

const ASSET: &[u8] = include_bytes!("../../../assets/body/female-v1.moubody");

/// Most that a spline may be longer than the geodesics between its nodes.
const LENGTH_SLACK: f64 = 0.01;

/// The neutral body: topology and positions, from the chunks `TOPO` and
/// `NEUT` of the asset (layout in `mou_mesh::body::format`: a header of 24
/// bytes, then chunks of a 4-byte tag, a `u64` length and the content).
fn neutral_body() -> (Topology, Vec<Vec3A>) {
    fn word(bytes: &[u8], at: usize) -> u32 {
        let mut word = [0; 4];
        word.copy_from_slice(&bytes[at..at + 4]);
        u32::from_le_bytes(word)
    }
    fn chunk<'a>(bytes: &'a [u8], at: &mut usize, tag: [u8; 4]) -> &'a [u8] {
        assert_eq!(bytes[*at..*at + 4], tag, "chunk order of the body asset");
        let mut length = [0; 8];
        length.copy_from_slice(&bytes[*at + 4..*at + 12]);
        let length = usize::try_from(u64::from_le_bytes(length)).expect("a chunk fits in memory");
        let content = &bytes[*at + 12..*at + 12 + length];
        *at += 12 + length;
        content
    }
    assert_eq!(&ASSET[..8], b"MOUBODY\0");
    let mut at = 24;
    let topo = chunk(ASSET, &mut at, *b"TOPO");
    let (vertices, faces) = (word(topo, 0), word(topo, 4));
    let tris: Vec<[u32; 3]> = (0..faces as usize)
        .map(|f| [0, 1, 2].map(|corner| word(topo, 8 + 4 * (3 * f + corner))))
        .collect();
    let neutral = chunk(ASSET, &mut at, *b"NEUT");
    let positions = (0..vertices as usize)
        .map(|v| {
            Vec3A::from_array([0, 1, 2].map(|k| f32::from_bits(word(neutral, 4 * (3 * v + k)))))
        })
        .collect();
    let topology = Topology::from_triangles(vertices, &tris).expect("the body is a manifold");
    (topology, positions)
}

struct Body {
    topo: Topology,
    pos: Vec<Vec3A>,
    normals: Vec<Vec3A>,
    bvh: Bvh,
}

impl Body {
    fn new() -> Self {
        let (topo, pos) = neutral_body();
        let mut normals = vec![Vec3A::ZERO; pos.len()];
        vertex_normals(&topo, &pos, &mut normals);
        let bvh = Bvh::build(&topo, &pos);
        Self {
            topo,
            pos,
            normals,
            bvh,
        }
    }

    fn surface(&self) -> BodySurface<'_> {
        BodySurface {
            topo: &self.topo,
            pos: &self.pos,
            normals: &self.normals,
            bvh: &self.bvh,
        }
    }

    /// The first point of the body, seen from outside, along a ray.
    fn seen(&self, from: [f32; 3], towards: [f32; 3]) -> SurfacePoint {
        let ray = Ray::new(Vec3A::from_array(from), Vec3A::from_array(towards));
        let hit = self
            .bvh
            .raycast(&self.topo, &self.pos, &ray, 3000.0)
            .unwrap_or_else(|| panic!("nothing along the ray from {from:?}"));
        assert!(hit.front_facing, "the ray from {from:?} starts inside");
        hit.point
    }

    /// The point of the front of the body at `x`, `y`.
    fn front(&self, x: f32, y: f32) -> SurfacePoint {
        self.seen([x, y, 600.0], [0.0, 0.0, -1.0])
    }

    /// The tip of the left breast: the frontmost vertex of that part of the
    /// chest.
    fn bust_point(&self) -> Vec3A {
        self.pos
            .iter()
            .filter(|p| p.x > 20.0 && p.x < 200.0 && p.y > 1050.0 && p.y < 1350.0)
            .copied()
            .max_by(|a, b| a.z.total_cmp(&b.z))
            .expect("the chest has vertices")
    }

    /// Outward normal of the face a path point is in; `None` on an edge or
    /// a vertex.
    fn face_normal(&self, point: &PathPoint) -> Option<Vec3A> {
        let PathPoint::Face(p) = point else {
            return None;
        };
        let [a, b, c] = self.topo.face_positions(p.face, &self.pos)?;
        Some((b - a).cross(c - a).normalize())
    }
}

/// A spline evaluated and checked: what every line in these tests must be.
struct Line {
    path: CurvePath,
    info: CurveInfo,
    /// Positions of the points of the path.
    points: Vec<DVec3>,
    /// Length of the geodesics between the same nodes.
    taut_mm: f64,
}

fn spline(body: &Body, nodes: &[SurfacePoint], closed: bool) -> Line {
    let mut evaluator = CurveEvaluator::new(&body.topo);
    let mut path = CurvePath::new();
    let taut_mm = evaluator
        .evaluate(
            &body.surface(),
            nodes,
            CurveKind::Geodesic,
            closed,
            &mut path,
        )
        .expect("the nodes are on one body")
        .length_mm;
    let info = evaluator
        .evaluate(&body.surface(), nodes, CurveKind::Spline, closed, &mut path)
        .expect("the nodes are on one body");

    assert_eq!(path.path.validate(&body.topo), Ok(()));
    assert_eq!(path.path.closed, closed);
    for (i, &node) in nodes.iter().enumerate() {
        let expected = PathPoint::from_surface_point(&body.topo, node);
        assert_eq!(path.node_point(i), Some(expected), "node {i}");
    }
    let mut points: Vec<DVec3> = path
        .path
        .points
        .iter()
        .map(|p| p.position_f64(&body.topo, &body.pos))
        .collect();
    if closed {
        points.push(points[0]);
    }
    // The spline was followed everywhere, in steps of 5 mm at most.
    assert_eq!(info.fallback_spans, 0);
    let longest = points
        .windows(2)
        .map(|p| p[0].distance(p[1]))
        .fold(0.0, f64::max);
    assert!(longest <= SPLINE_STEP_MM + 1e-6, "a step of {longest} mm");
    // And without wandering.
    assert!(
        info.length_mm < taut_mm * (1.0 + LENGTH_SLACK),
        "{} mm against {taut_mm} mm of geodesics",
        info.length_mm
    );
    if closed {
        points.pop();
    }
    Line {
        path,
        info,
        points,
        taut_mm,
    }
}

/// From the shoulder over the tip of the breast down to the waist and the
/// hip: between the bust point and the waist the spline in space hangs
/// 18 mm in front of the hollow under the bust. The line goes down into the
/// hollow, on the front of the body, without leaving its side of the chest.
#[test]
fn princess_line_goes_through_the_hollow_under_the_bust() {
    let body = Body::new();
    let bust = body.bust_point();
    let nodes = [
        body.front(95.0, 1300.0),
        body.front(bust.x, bust.y),
        body.front(95.0, 1000.0),
        body.front(100.0, 880.0),
    ];
    let line = spline(&body, &nodes, false);

    for (point, at) in line.path.path.points.iter().zip(&line.points) {
        assert!((75.0..112.0).contains(&at.x), "{at} strays sideways");
        if let Some(normal) = body.face_normal(point) {
            assert!(normal.z > 0.0, "{at} is on a face that looks backwards");
        }
    }
    // Under the bust the surface is 108 mm in front of the axis and the tip
    // of the breast 158: the line is on the surface there, not in the air.
    let under: Vec<&DVec3> = line
        .points
        .iter()
        .filter(|p| p.y > 1060.0 && p.y < 1105.0)
        .collect();
    assert!(under.len() > 8);
    for at in under {
        assert!(at.z < 126.0, "{at} is in front of the hollow");
    }
    // Downwards all the way, but for the millimetres of the mesh.
    for step in line.points.windows(2) {
        assert!(step[1].y < step[0].y + 0.5, "{} turns back up", step[0]);
    }
}

/// From one bust point to the other and on to the sides: the spline in
/// space passes 21 mm in front of the breastbone. The line goes down
/// between the breasts and up again, the same on the two sides.
#[test]
fn bust_line_goes_down_between_the_breasts() {
    let body = Body::new();
    let bust = body.bust_point();
    let nodes = [
        body.front(-122.0, 1150.0),
        body.front(-bust.x, bust.y),
        body.front(bust.x, bust.y),
        body.front(122.0, 1150.0),
    ];
    let line = spline(&body, &nodes, false);

    let middle: Vec<&DVec3> = line.points.iter().filter(|p| p.x.abs() < 15.0).collect();
    assert!(middle.len() > 4);
    for at in middle {
        // The breastbone is 21 mm behind the bust points.
        assert!(at.z < f64::from(bust.z) - 15.0, "{at} is in the air");
    }
    for at in &line.points {
        assert!(
            (at.y - f64::from(bust.y)).abs() < 25.0,
            "{at} leaves the bust line"
        );
    }
    // The body is symmetric and so are the nodes.
    let (left, right): (Vec<&DVec3>, Vec<&DVec3>) = line.points.iter().partition(|p| p.x > 0.0);
    let reach = |side: &[&DVec3]| side.iter().map(|p| p.z).fold(f64::INFINITY, f64::min);
    assert!((reach(&left) - reach(&right)).abs() < 2.0);
    assert!(line.info.length_mm > line.taut_mm - 1.0);
}

/// Up the side of the chest to the top of the armpit, where the inside of
/// the arm is 8 mm away and faces the chest. The line stays on the chest.
#[test]
fn side_seam_into_the_armpit_stays_on_the_chest() {
    let body = Body::new();
    // The test is about something: in the gap at the top of the armpit the
    // closest surface is the arm, not the chest.
    let gap = Vec3A::new(153.0, 1198.0, 0.0);
    let nearest = body
        .bvh
        .closest_point(&body.topo, &body.pos, gap, 50.0, |_| true)
        .unwrap();
    assert!(
        nearest.position.x > gap.x,
        "the arm is no longer the closest"
    );

    let chest_side = |from_x: f32, y: f32| body.seen([from_x, y, 0.0], [-1.0, 0.0, 0.0]);
    let nodes = [
        chest_side(600.0, 1000.0),
        chest_side(180.0, 1100.0),
        chest_side(170.0, 1150.0),
        chest_side(151.0, 1198.0),
    ];
    let line = spline(&body, &nodes, false);
    for (point, at) in line.path.path.points.iter().zip(&line.points) {
        // The chest is at x = 147 at the top of the armpit, the arm at 155.
        assert!(at.x < 148.0, "{at} is not on the chest");
        if let Some(normal) = body.face_normal(point) {
            assert!(normal.x > 0.0, "{at} is on a face that looks at the chest");
        }
    }
}

/// From the side of the chest up through the top of the armpit and down the
/// inside of the arm: a line that turns back on itself in a groove 8 mm
/// wide. It stays in the plane it was drawn in and under the armpit.
#[test]
fn line_through_the_armpit_follows_the_groove() {
    let body = Body::new();
    let nodes = [
        body.seen([170.0, 1150.0, 0.0], [-1.0, 0.0, 0.0]),
        body.seen([150.0, 900.0, 0.0], [0.0, 1.0, 0.0]),
        body.seen([170.0, 1150.0, 0.0], [1.0, 0.0, 0.0]),
    ];
    let line = spline(&body, &nodes, false);
    let summit =
        PathPoint::from_surface_point(&body.topo, nodes[1]).position_f64(&body.topo, &body.pos);
    for at in &line.points {
        assert!(at.z.abs() < 6.0, "{at} leaves the plane of the line");
        assert!(at.y < summit.y + 3.0, "{at} climbs out of the armpit");
        assert!((120.0..210.0).contains(&at.x), "{at}");
    }
    // Up on the chest, down on the arm.
    let turn = line.path.node_index[1] as usize;
    for at in &line.points[..turn] {
        assert!(at.x < summit.x + 1.0, "{at} is on the arm before the top");
    }
    for at in &line.points[turn..] {
        assert!(at.x > summit.x - 1.0, "{at} is on the chest after the top");
    }
}

/// A closed line around the joint of the arm: over the shoulder, down the
/// front, through the top of the armpit, up the back.
#[test]
fn armhole_is_a_smooth_closed_line() {
    let body = Body::new();
    let nodes = [
        body.seen([165.0, 1600.0, 0.0], [0.0, -1.0, 0.0]),
        body.front(150.0, 1250.0),
        body.seen([150.0, 900.0, 0.0], [0.0, 1.0, 0.0]),
        body.seen([150.0, 1250.0, -600.0], [0.0, 0.0, 1.0]),
    ];
    let line = spline(&body, &nodes, true);
    assert!(line.path.path.closed);
    for at in &line.points {
        assert!((140.0..175.0).contains(&at.x), "{at} leaves the armhole");
        assert!((1195.0..1315.0).contains(&at.y), "{at} leaves the armhole");
    }
    // In the armpit, between the node at the front and the one at the top,
    // the line runs along the groove in one bow, 5 mm wide: sideways it
    // turns back once. It turned back six times, by up to 5 mm, when it
    // jumped between the two slopes of the groove.
    let (front, top) = (
        line.path.node_index[1] as usize,
        line.path.node_index[2] as usize,
    );
    let turns = reversals(line.points[front..=top].iter().map(|p| p.x), 0.5);
    assert!(turns <= 1, "the line turns back sideways {turns} times");
}

/// How many times a sequence of values turns back by more than `slack`.
fn reversals(values: impl Iterator<Item = f64>, slack: f64) -> u32 {
    let mut count = 0;
    // The extreme reached in the current direction (+1 up, -1 down, 0 not
    // known yet).
    let mut extreme = f64::NAN;
    let mut direction = 0.0;
    for value in values {
        if extreme.is_nan() {
            extreme = value;
        } else if direction == 0.0 {
            if (value - extreme).abs() > slack {
                direction = (value - extreme).signum();
                extreme = value;
            }
        } else if (value - extreme) * direction > 0.0 {
            extreme = value;
        } else if (extreme - value) * direction > slack {
            count += 1;
            direction = -direction;
            extreme = value;
        }
    }
    count
}
