//! Tests of curves on the surface: properties on generated shapes, known
//! solutions (plane, sphere, torus), hollows and facing sheets, degenerate
//! input.
//!
//! What every curve must satisfy, whatever the mesh (`check_valid`), and on
//! a mesh that is not degenerate also the last point (`check_sound`):
//! - its path is a valid `SurfacePath`;
//! - the path goes through every node, in order, at the very path point of
//!   the node, and `node_index` says where;
//! - its length is the length of the path, and no less than the chords
//!   between consecutive nodes;
//! - a geodesic curve has no fallback stretches, and a spline without them
//!   has no segment longer than `MAX_SURFACE_STEP_MM`;
//! - away from the nodes the path does not turn back on itself: no turn
//!   sharper than 150° between two consecutive segments (review M1-1, M3).
//!
//! And a taut line is the same whichever way it is drawn (decision D31): the
//! nodes in the opposite order give the same path points in the opposite
//! order, bit for bit (`check_reversal`).

// a, b, c are nodes; x, y, z and u, v coordinates.
#![allow(clippy::many_single_char_names)]

use std::f64::consts::{PI, TAU};

use glam::{DVec2, DVec3, Vec3A};
use mou_geodesic::{
    BodySurface, CurveError, CurveEvaluator, CurveInfo, CurveKind, CurvePath, GeodesicSolver,
    MAX_SURFACE_STEP_MM, SPLINE_STEP_MM,
};
use mou_mesh::shapes::{
    self, ICOSPHERE_RADIUS_MM, Shape, TORUS_MAJOR_RADIUS_MM, TORUS_MINOR_RADIUS_MM,
};
use mou_mesh::{
    Bvh, FaceId, PathPoint, SurfacePath, SurfacePoint, Topology, VertexId, vertex_normals,
};
use proptest::prelude::*;

mod common;

use common::{FOLD_DEG, sharpest_turn_off_nodes};

/// Slack on lengths compared with each other, mm.
const LEN_TOL_MM: f64 = 1e-6;

// ---------------------------------------------------------------------------
// Deterministic pseudo-random numbers
// ---------------------------------------------------------------------------
//
// Points are derived from one `u64` seed drawn by proptest instead of float
// range strategies: those trip a debug assertion of proptest 1.12 once in a
// million samples (docs/plans/M1-note.md).

/// `SplitMix64` (Steele, Lea, Flood 2014).
struct Rng(u64);

impl Rng {
    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Uniform over the multiples of 2^-24 in `[0, 1)`.
    #[allow(clippy::cast_precision_loss)]
    fn unit(&mut self) -> f32 {
        (self.next_u64() >> 40) as f32 / (1_u32 << 24) as f32
    }

    fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.unit()
    }

    #[allow(clippy::cast_possible_truncation)]
    fn below(&mut self, n: u32) -> u32 {
        (self.next_u64() % u64::from(n)) as u32
    }

    /// A point of the mesh: mostly inside a face, sometimes on an edge, on a
    /// vertex, or within a hair of one (inside and outside the snap).
    fn point(&mut self, topo: &Topology) -> SurfacePoint {
        let face = FaceId(self.below(topo.face_count()));
        let h = topo.halfedge(face, u8::try_from(self.below(3)).expect("below 3"));
        match self.below(20) {
            0 | 1 => SurfacePoint::on_halfedge(h, 0.0),
            2..=4 => SurfacePoint::on_halfedge(h, self.range(0.05, 0.95)),
            5 => {
                let d = self.range(0.2e-4, 5.0e-4);
                SurfacePoint::new(face, [d, d * self.unit()]).expect("inside the face")
            }
            6 => {
                let d = self.range(0.2e-4, 5.0e-4);
                SurfacePoint::new(face, [self.range(0.1, 0.8), d]).expect("inside the face")
            }
            _ => {
                let u = self.range(0.01, 0.98);
                let v = self.range(0.01, 0.99 - u);
                SurfacePoint::new(face, [u, v]).expect("inside the face")
            }
        }
    }

    /// Up to `most` nodes: random points, with now and then a node repeated
    /// or put right next to the one before.
    fn nodes(&mut self, topo: &Topology, most: u32) -> Vec<SurfacePoint> {
        let mut nodes: Vec<SurfacePoint> = Vec::new();
        for _ in 0..self.below(most + 1) {
            let node = match (self.below(8), nodes.last().copied()) {
                (0, Some(last)) => last,
                (1, Some(last)) => {
                    // A few micrometres away, in the same face.
                    let d = self.range(0.0, 2.0e-4);
                    let [u, v] = last.uv;
                    SurfacePoint::new(last.face, [(u + d).min(1.0 - v), v]).unwrap_or(last)
                }
                _ => self.point(topo),
            };
            nodes.push(node);
        }
        nodes
    }
}

// ---------------------------------------------------------------------------
// Meshes and common assertions
// ---------------------------------------------------------------------------

/// A mesh with what a curve needs of it.
struct World {
    shape: Shape,
    normals: Vec<Vec3A>,
    bvh: Bvh,
}

impl World {
    fn new(shape: Shape) -> Self {
        let mut normals = vec![Vec3A::ZERO; shape.positions.len()];
        vertex_normals(&shape.topology, &shape.positions, &mut normals);
        let bvh = Bvh::build(&shape.topology, &shape.positions);
        Self {
            shape,
            normals,
            bvh,
        }
    }

    fn topo(&self) -> &Topology {
        &self.shape.topology
    }

    fn body(&self) -> BodySurface<'_> {
        BodySurface {
            topo: &self.shape.topology,
            pos: &self.shape.positions,
            normals: &self.normals,
            bvh: &self.bvh,
        }
    }

    /// The surface point nearest to a point in space.
    fn nearest(&self, p: DVec3) -> SurfacePoint {
        self.bvh
            .closest_point(
                &self.shape.topology,
                &self.shape.positions,
                p.as_vec3a(),
                1.0e4,
                |_| true,
            )
            .expect("the mesh is within reach")
            .point
    }

    fn at(&self, point: &PathPoint) -> DVec3 {
        point.position_f64(&self.shape.topology, &self.shape.positions)
    }

    fn node_at(&self, node: SurfacePoint) -> DVec3 {
        self.at(&PathPoint::from_surface_point(&self.shape.topology, node))
    }

    /// The positions of the points of a path; a closed one ends on its
    /// first point again.
    fn polyline(&self, path: &SurfacePath) -> Vec<DVec3> {
        let mut points: Vec<DVec3> = path.points.iter().map(|p| self.at(p)).collect();
        if path.closed {
            points.push(points[0]);
        }
        points
    }
}

/// Sum of the chords between consecutive nodes, the closing one included.
fn chords(world: &World, nodes: &[SurfacePoint], closed: bool) -> f64 {
    let at: Vec<DVec3> = nodes.iter().map(|&n| world.node_at(n)).collect();
    let mut sum: f64 = at.windows(2).map(|p| p[0].distance(p[1])).sum();
    if closed && at.len() > 1 {
        sum += at[at.len() - 1].distance(at[0]);
    }
    sum
}

/// Checks everything that holds for any curve that was evaluated, whatever
/// the geometry of the mesh.
fn check_valid(
    world: &World,
    nodes: &[SurfacePoint],
    kind: CurveKind,
    closed: bool,
    out: &CurvePath,
    info: &CurveInfo,
) {
    let topo = world.topo();
    let path = &out.path;
    let context = format!("{nodes:?} {kind:?} closed {closed}: {:?}", path.points);
    assert_eq!(path.validate(topo), Ok(()), "{context}");

    // Closed as asked, unless the loop collapsed: then it is open and ends
    // where it started.
    let count = path.points.len();
    if closed && nodes.len() > 1 && !path.closed {
        assert!(count <= 3, "{context}");
        assert_eq!(path.points.first(), path.points.last(), "{context}");
    } else {
        assert_eq!(path.closed, closed && nodes.len() > 1, "{context}");
    }

    // Through every node, in order.
    assert_eq!(out.node_index.len(), nodes.len(), "{context}");
    let mut previous = 0;
    for (i, (&node, &index)) in nodes.iter().zip(&out.node_index).enumerate() {
        let expected = PathPoint::from_surface_point(topo, node);
        assert_eq!(out.node_point(i), Some(expected), "node {i}: {context}");
        assert!(index >= previous, "node {i}: {context}");
        previous = index;
        let index = index as usize;
        if index >= count {
            // Only the wrapped index of a closed path.
            assert!(path.closed && index == count, "node {i}: {context}");
            assert_eq!(path.points[0], expected, "node {i}: {context}");
        } else {
            assert_eq!(path.points[index], expected, "node {i}: {context}");
        }
    }
    assert_eq!(out.node_index.first().copied().unwrap_or(0), 0, "{context}");
    assert_eq!(out.node_point(nodes.len()), None);

    // Length.
    let length = path.length(topo, &world.shape.positions);
    assert_eq!(info.length_mm.to_bits(), length.to_bits(), "{context}");
    // On a mesh with vertices that have no position a path may cross them:
    // valid, and without a length.
    if !world.shape.positions.iter().all(|p| p.is_finite()) {
        return;
    }
    let least = chords(world, nodes, closed);
    assert!(
        length >= least - LEN_TOL_MM * (1.0 + least),
        "{length} is shorter than the chords, {least}: {context}"
    );

    // Fallback stretches.
    if kind == CurveKind::Geodesic || nodes.len() <= 2 {
        assert_eq!(info.fallback_spans, 0, "{context}");
    } else if info.fallback_spans == 0 {
        let longest = world
            .polyline(path)
            .windows(2)
            .map(|p| p[0].distance(p[1]))
            .fold(0.0, f64::max);
        assert!(
            longest <= MAX_SURFACE_STEP_MM + LEN_TOL_MM,
            "a step of {longest} mm and no stretch counted: {context}"
        );
    }
}

/// Checks everything that holds for a curve evaluated on a mesh whose faces
/// have an area: `check_valid`, and no fold. Away from the nodes the path
/// does not turn back on itself; the turns are those of the points of the
/// path, not of a resampled line, which would not show a fold shorter than
/// its step. (On faces without area "back" means nothing, and the shortest
/// path itself goes to and fro along a line.)
fn check_sound(
    world: &World,
    nodes: &[SurfacePoint],
    kind: CurveKind,
    closed: bool,
    out: &CurvePath,
    info: &CurveInfo,
) {
    check_valid(world, nodes, kind, closed, out, info);
    let turn = sharpest_turn_off_nodes(
        world.topo(),
        &world.shape.positions,
        &out.path,
        &out.node_index,
    );
    if let Some((index, degrees)) = turn {
        assert!(
            degrees <= FOLD_DEG,
            "a turn of {degrees}° at point {index}: {nodes:?} {kind:?} closed {closed}: {:?}",
            out.path.points
        );
    }
}

/// Checks that the curve through `nodes` taken in the opposite order is the
/// same line run the other way (decision D31): the same path points, bit for
/// bit, and the nodes at the mirrored places. For the curves whose spans are
/// geodesics between nodes: a geodesic curve, or a spline of two nodes.
///
/// A closed curve the other way round starts from what was its last node:
/// the points are compared around the loop.
fn check_reversal(
    world: &World,
    evaluator: &mut CurveEvaluator,
    nodes: &[SurfacePoint],
    kind: CurveKind,
    closed: bool,
) {
    assert!(kind == CurveKind::Geodesic || nodes.len() <= 2);
    let (mut forwards, mut backwards) = (CurvePath::new(), CurvePath::new());
    let reversed: Vec<SurfacePoint> = nodes.iter().rev().copied().collect();
    let there = evaluate(world, evaluator, nodes, kind, closed, &mut forwards);
    let back = evaluate(world, evaluator, &reversed, kind, closed, &mut backwards);
    let context = format!("{nodes:?} {kind:?} closed {closed}");
    assert_eq!(forwards.path.closed, backwards.path.closed, "{context}");
    let count = forwards.path.points.len();
    assert_eq!(backwards.path.points.len(), count, "{context}");
    // The same segments added up in the opposite order.
    assert!(
        (there.length_mm - back.length_mm).abs() <= 1e-9 * (1.0 + there.length_mm),
        "{} and {} mm: {context}",
        there.length_mm,
        back.length_mm
    );
    if count == 0 {
        return;
    }

    let mut mirrored = backwards.path.points.clone();
    mirrored.reverse();
    let mut points = forwards.path.points.clone();
    // A loop that collapsed is left open and ends on the point it started
    // from: a loop all the same, once that point is taken off.
    let collapsed = closed && nodes.len() > 1 && !forwards.path.closed && count > 1;
    if collapsed {
        assert_eq!(points.pop(), points.first().copied(), "{context}");
        mirrored.remove(0);
    }
    let count = points.len();
    if forwards.path.closed || collapsed {
        // Backwards the loop starts at the last node, which comes last when
        // the points are read in the order of `forwards`: the first node is
        // at the mirrored index of where `backwards` has it.
        let first = backwards.node_index[nodes.len() - 1] as usize % count;
        mirrored.rotate_left(count - 1 - first);
    }
    assert_eq!(points, mirrored, "{context}");

    if !forwards.path.closed && !collapsed {
        let last = u32::try_from(count - 1).expect("a short path");
        let indices: Vec<u32> = backwards
            .node_index
            .iter()
            .rev()
            .map(|&i| last - i)
            .collect();
        assert_eq!(forwards.node_index, indices, "{context}");
    }
}

/// Evaluates a curve that must succeed and checks it.
fn evaluate(
    world: &World,
    evaluator: &mut CurveEvaluator,
    nodes: &[SurfacePoint],
    kind: CurveKind,
    closed: bool,
    out: &mut CurvePath,
) -> CurveInfo {
    let info = evaluator
        .evaluate(&world.body(), nodes, kind, closed, out)
        .unwrap_or_else(|e| panic!("{nodes:?} {kind:?} closed {closed}: {e}"));
    check_sound(world, nodes, kind, closed, out, &info);
    info
}

/// Largest distance from a point of `points` to the polyline `line`.
fn farthest_from(points: &[DVec3], line: &[DVec3]) -> f64 {
    points
        .iter()
        .map(|&p| {
            line.windows(2)
                .map(|s| {
                    let d = s[1] - s[0];
                    let t = ((p - s[0]).dot(d) / d.length_squared().max(1e-300)).clamp(0.0, 1.0);
                    p.distance(s[0] + d * t)
                })
                .fold(f64::INFINITY, f64::min)
        })
        .fold(0.0, f64::max)
}

/// The polyline cut in chords of `step` mm (the last one shorter): the shape
/// of the line at that scale, without the points that the crossings of the
/// mesh edges add.
fn resample(line: &[DVec3], step: f64) -> Vec<DVec3> {
    let mut out = vec![line[0]];
    let mut left = step;
    for s in line.windows(2) {
        let length = s[0].distance(s[1]);
        let mut done = 0.0;
        while length - done >= left {
            done += left;
            out.push(s[0].lerp(s[1], done / length));
            left = step;
        }
        left -= length - done;
    }
    out.push(line[line.len() - 1]);
    out
}

/// Largest angle, in degrees, between consecutive chords of the polyline
/// resampled every `step` mm: what a jagged line fails.
fn sharpest_turn(line: &[DVec3], step: f64) -> f64 {
    let coarse = resample(line, step);
    coarse
        .windows(3)
        .filter(|w| w[1].distance(w[2]) > 0.5 * step)
        .map(|w| (w[1] - w[0]).angle_between(w[2] - w[1]).to_degrees())
        .fold(0.0, f64::max)
}

// ---------------------------------------------------------------------------
// Properties on generated shapes
// ---------------------------------------------------------------------------

fn kind_of(k: u32) -> CurveKind {
    if k.is_multiple_of(3) {
        CurveKind::Geodesic
    } else {
        CurveKind::Spline
    }
}

/// A grid bent into waves: hollows and bumps, saddles, a boundary.
fn wavy_grid(nx: u32, ny: u32, amplitude: f32) -> Shape {
    let mut shape = shapes::grid(nx, ny);
    for p in &mut shape.positions {
        p.z = amplitude * (p.x / 17.0).sin() * (p.y / 23.0).cos();
    }
    shape
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]

    #[test]
    fn sphere_curves_are_sound(seed in any::<u64>(), subdiv in 3_u32..12) {
        let world = World::new(shapes::icosphere(subdiv));
        let mut evaluator = CurveEvaluator::new(world.topo());
        let mut out = CurvePath::new();
        let mut rng = Rng(seed);
        for round in 0..8 {
            let nodes = rng.nodes(world.topo(), 6);
            let closed = rng.below(3) == 0;
            evaluate(&world, &mut evaluator, &nodes, kind_of(round), closed, &mut out);
        }
    }

    #[test]
    fn torus_curves_are_sound(seed in any::<u64>(), n in 6_u32..40, m in 4_u32..24) {
        let world = World::new(shapes::torus(n, m));
        let mut evaluator = CurveEvaluator::new(world.topo());
        let mut out = CurvePath::new();
        let mut rng = Rng(seed);
        for round in 0..8 {
            let nodes = rng.nodes(world.topo(), 6);
            let closed = rng.below(3) == 0;
            evaluate(&world, &mut evaluator, &nodes, kind_of(round), closed, &mut out);
        }
    }

    /// Hollows, saddles and a boundary the spline can run off.
    #[test]
    fn wavy_surface_curves_are_sound(seed in any::<u64>(), amplitude in 0_u32..40) {
        #[allow(clippy::cast_precision_loss)]
        let world = World::new(wavy_grid(18, 14, amplitude as f32));
        let mut evaluator = CurveEvaluator::new(world.topo());
        let mut out = CurvePath::new();
        let mut rng = Rng(seed);
        for round in 0..8 {
            let nodes = rng.nodes(world.topo(), 6);
            let closed = rng.below(3) == 0;
            evaluate(&world, &mut evaluator, &nodes, kind_of(round), closed, &mut out);
        }
    }

    /// A taut line through the same nodes in the opposite order is the same
    /// line, on every kind of shape: closed surfaces, a tube, hollows and a
    /// boundary; nodes inside faces, on edges, on vertices and a hair from
    /// them, repeated and nearly repeated; open and closed. So is a spline
    /// of two nodes.
    #[test]
    fn reversed_nodes_give_the_reversed_curve(
        seed in any::<u64>(),
        which in 0_u32..3,
        size in 0_u32..8,
    ) {
        #[allow(clippy::cast_precision_loss)]
        let world = World::new(match which {
            0 => shapes::icosphere(3 + size),
            1 => shapes::torus(8 + 4 * size, 5 + 2 * size),
            _ => wavy_grid(18, 14, 5.0 * size as f32),
        });
        let topo = world.topo();
        let mut evaluator = CurveEvaluator::new(topo);
        let mut rng = Rng(seed);
        for _ in 0..6 {
            let nodes = rng.nodes(topo, 6);
            let closed = rng.below(3) == 0;
            check_reversal(&world, &mut evaluator, &nodes, CurveKind::Geodesic, closed);
            let pair = [rng.point(topo), rng.point(topo)];
            check_reversal(&world, &mut evaluator, &pair, CurveKind::Spline, false);
        }
    }

    /// A node on an edge or on a vertex is the same node whichever of its
    /// faces names it: the line between two nodes does not change. (On an
    /// edge only for the parameters that both faces can write, `s` and
    /// `1 - s` in `f32`: otherwise the two names are two points an ulp
    /// apart.)
    #[test]
    fn the_face_that_names_a_node_does_not_matter(seed in any::<u64>(), subdiv in 3_u32..10) {
        let world = World::new(shapes::icosphere(subdiv));
        let topo = world.topo();
        let mut evaluator = CurveEvaluator::new(topo);
        let (mut one, mut other) = (CurvePath::new(), CurvePath::new());
        let mut rng = Rng(seed);
        for _ in 0..8 {
            // The same place as a point of each face around it.
            let h = topo.halfedge(FaceId(rng.below(topo.face_count())), 0);
            let choice = rng.below(6) as usize;
            let s = [0.0, 0.0, 0.25, 0.5, 0.625, rng.range(0.05, 0.95)][choice];
            let place = PathPoint::from_surface_point(topo, SurfacePoint::on_halfedge(h, s));
            let names: Vec<SurfacePoint> = (0..topo.face_count())
                .filter_map(|f| place.on_face(topo, FaceId(f)))
                .filter(|&name| PathPoint::from_surface_point(topo, name) == place)
                .collect();
            prop_assert!(!names.is_empty());
            // A vertex of the sphere has five faces or six, an edge two.
            prop_assert!(choice > 1 || names.len() >= 5);
            prop_assert!(!(2..5).contains(&choice) || names.len() == 2);
            let far = rng.point(topo);
            for forwards in [true, false] {
                let line = |node: SurfacePoint| if forwards { [node, far] } else { [far, node] };
                evaluate(&world, &mut evaluator, &line(names[0]), CurveKind::Geodesic, false, &mut one);
                for &name in &names[1..] {
                    evaluate(&world, &mut evaluator, &line(name), CurveKind::Geodesic, false, &mut other);
                    prop_assert_eq!(&one, &other);
                }
            }
        }
    }

    /// Whatever the positions (collapsed, folded flat, not finite) nothing
    /// panics, and a curve that comes out is a valid path through its nodes.
    #[test]
    fn broken_geometry_still_gives_valid_curves(seed in any::<u64>(), kind in 0_u32..5) {
        broken_geometry(seed, kind)?;
    }
}

/// The body of `broken_geometry_still_gives_valid_curves`, apart so that the
/// cases found in long runs can be kept by their own seed.
fn broken_geometry(seed: u64, kind: u32) -> Result<(), TestCaseError> {
    let mut shape = match seed % 3 {
        0 => shapes::icosphere(5),
        1 => shapes::torus(12, 8),
        _ => shapes::grid(9, 7),
    };
    let mut rng = Rng(seed);
    let topo = shape.topology.clone();
    let count = topo.vertex_count();
    match kind {
        // Squashed onto a plane: the two sides of a closed shape coincide.
        0 => shape.positions.iter_mut().for_each(|p| p.y = 0.0),
        // Squashed onto a line: every face has no area, and no side.
        1 => shape
            .positions
            .iter_mut()
            .for_each(|p| *p = Vec3A::new(p.x, 0.0, 0.0)),
        // Some vertices moved onto a neighbour: needles and zero edges.
        2 => {
            for _ in 0..count / 4 {
                let v = VertexId(rng.below(count));
                let n = topo.neighbors(v).next().expect("no lone vertices");
                shape.positions[v.index()] = shape.positions[n.index()];
            }
        }
        // Everything in one point.
        3 => shape
            .positions
            .iter_mut()
            .for_each(|p| *p = Vec3A::splat(7.0)),
        // Some vertices without a position.
        _ => {
            for _ in 0..count / 6 {
                let v = rng.below(count);
                shape.positions[v as usize] = Vec3A::NAN;
            }
        }
    }
    let world = World::new(shape);
    let mut evaluator = CurveEvaluator::new(world.topo());
    let mut out = CurvePath::new();
    for round in 0..8 {
        let nodes = rng.nodes(world.topo(), 5);
        let closed = rng.below(3) == 0;
        let curve_kind = kind_of(round);
        match evaluator.evaluate(&world.body(), &nodes, curve_kind, closed, &mut out) {
            Ok(info) => check_valid(&world, &nodes, curve_kind, closed, &out, &info),
            // A node on a face without a position, or a wall of missing
            // positions between two nodes.
            Err(error) => {
                prop_assert!(kind == 4, "{error}");
                prop_assert!(!matches!(error, CurveError::MeshMismatch));
                prop_assert_eq!(&out, &CurvePath::new());
            }
        }
    }
    Ok(())
}

/// Cases of `broken_geometry_still_gives_valid_curves` found in long runs,
/// as `(seed, kind)`.
///
/// - M3, 3.000 cases, needles and zero edges: a spline whose path went out to
///   the far end of a needle of 79 mm and back, with no stretch counted. The
///   retracer rewrote a crossing of a portal that lay along the line
///   (`unfold::portal_crossing`).
const BROKEN_GEOMETRY_CASES: [(u64, u32); 1] = [(11_651_510_485_977_990_429, 2)];

#[test]
fn broken_geometry_cases_found_in_long_runs() {
    for &(seed, kind) in &BROKEN_GEOMETRY_CASES {
        broken_geometry(seed, kind).unwrap_or_else(|e| panic!("seed {seed}, kind {kind}: {e}"));
    }
}

// ---------------------------------------------------------------------------
// Plane: the Catmull-Rom spline itself
// ---------------------------------------------------------------------------

/// The centripetal Catmull-Rom spline through `nodes`, sampled densely:
/// Hermite form with the tangents written out, nothing in common with the
/// evaluation in the crate. Open splines end with mirrored neighbours.
fn catmull_rom(nodes: &[DVec2], closed: bool) -> Vec<DVec3> {
    const PER_SPAN: u32 = 2000;
    let n = nodes.len();
    let spans = if closed { n } else { n - 1 };
    let mut line = Vec::new();
    for i in 0..spans {
        let (p1, p2) = (nodes[i], nodes[(i + 1) % n]);
        let p0 = if i > 0 {
            nodes[i - 1]
        } else if closed {
            nodes[n - 1]
        } else {
            p1 + (p1 - p2)
        };
        let p3 = if i + 2 < n {
            nodes[i + 2]
        } else if closed {
            nodes[(i + 2) % n]
        } else {
            p2 + (p2 - p1)
        };
        let d = |a: DVec2, b: DVec2| a.distance(b).sqrt();
        let (d01, d12, d23) = (d(p0, p1), d(p1, p2), d(p2, p3));
        // Derivatives at P1 and P2 of the parabolas through three points.
        let m1 = ((p1 - p0) / d01 - (p2 - p0) / (d01 + d12) + (p2 - p1) / d12) * d12;
        let m2 = ((p2 - p1) / d12 - (p3 - p1) / (d12 + d23) + (p3 - p2) / d23) * d12;
        for k in 0..=PER_SPAN {
            let s = f64::from(k) / f64::from(PER_SPAN);
            let (s2, s3) = (s * s, s * s * s);
            let p = p1 * (2.0 * s3 - 3.0 * s2 + 1.0)
                + m1 * (s3 - 2.0 * s2 + s)
                + p2 * (-2.0 * s3 + 3.0 * s2)
                + m2 * (s3 - s2);
            line.push(p.extend(0.0));
        }
    }
    line
}

/// How far the curve on a flat mesh is from the Catmull-Rom spline through
/// the same nodes, in both directions, mm.
fn distance_from_catmull_rom(at: &[(f64, f64)], closed: bool) -> f64 {
    let world = World::new(shapes::grid(40, 30));
    let nodes: Vec<SurfacePoint> = at
        .iter()
        .map(|&(x, y)| world.nearest(DVec3::new(x, y, 0.0)))
        .collect();
    let mut evaluator = CurveEvaluator::new(world.topo());
    let mut out = CurvePath::new();
    let info = evaluate(
        &world,
        &mut evaluator,
        &nodes,
        CurveKind::Spline,
        closed,
        &mut out,
    );
    assert_eq!(info.fallback_spans, 0);

    let exact: Vec<DVec2> = nodes.iter().map(|&n| world.node_at(n).truncate()).collect();
    let spline = catmull_rom(&exact, closed);
    let line = world.polyline(&out.path);
    // Every 20th point of the dense spline: one every few tenths of a mm.
    let sparse: Vec<DVec3> = spline.iter().step_by(20).copied().collect();
    farthest_from(&line, &spline).max(farthest_from(&sparse, &line))
}

/// On a plane the curve is the Catmull-Rom spline through the nodes: its
/// points are on the spline, and between two of them, at most one sampling
/// step apart, the chord is a few tenths of a millimetre from the arc.
#[test]
fn plane_spline_is_the_catmull_rom_spline() {
    // A gentle line, nodes 80 to 150 mm apart.
    let gentle = [
        (40.0, 60.0),
        (120.0, 200.0),
        (220.0, 180.0),
        (300.0, 60.0),
        (360.0, 150.0),
    ];
    // Uneven spacing and a right angle.
    let uneven = [
        (30.0, 30.0),
        (60.0, 40.0),
        (250.0, 60.0),
        (260.0, 250.0),
        (180.0, 270.0),
    ];
    // A loop.
    let ring = [(100.0, 60.0), (300.0, 80.0), (320.0, 220.0), (120.0, 240.0)];
    for (nodes, closed) in [
        (&gentle[..], false),
        (&uneven[..], false),
        (&ring[..], true),
    ] {
        let off = distance_from_catmull_rom(nodes, closed);
        assert!(off < 0.4, "{off} mm");
    }
}

/// Nodes in a row on a plane: the spline is the segment through them.
#[test]
fn plane_spline_through_aligned_nodes_is_straight() {
    let world = World::new(shapes::grid(40, 30));
    let at = |x: f64| DVec3::new(x, 20.0 + 0.6 * x, 0.0);
    let nodes: Vec<SurfacePoint> = [20.0, 95.0, 130.0, 310.0]
        .iter()
        .map(|&x| world.nearest(at(x)))
        .collect();
    let mut evaluator = CurveEvaluator::new(world.topo());
    let mut out = CurvePath::new();
    let info = evaluate(
        &world,
        &mut evaluator,
        &nodes,
        CurveKind::Spline,
        false,
        &mut out,
    );
    let (first, last) = (world.node_at(nodes[0]), world.node_at(nodes[3]));
    // Positions are `f32`: micrometres.
    assert!((info.length_mm - first.distance(last)).abs() < 1e-3);
    for p in world.polyline(&out.path) {
        let off = (p - first).cross(last - first).length() / first.distance(last);
        assert!(off < 1e-3, "{p} is {off} mm off the line");
    }
}

// ---------------------------------------------------------------------------
// Sphere
// ---------------------------------------------------------------------------

fn on_sphere(world: &World, lon: f64, lat: f64) -> SurfacePoint {
    let dir = DVec3::new(lat.cos() * lon.cos(), lat.sin(), lat.cos() * lon.sin());
    world.nearest(dir * f64::from(ICOSPHERE_RADIUS_MM))
}

/// Nodes on a parallel of a fine sphere: the closed spline through them is
/// a smooth ring, the closer to the parallel the more nodes it has, and the
/// same whichever node comes first.
#[test]
fn closed_spline_on_the_sphere_is_a_smooth_ring() {
    let world = World::new(shapes::icosphere(24));
    let mut evaluator = CurveEvaluator::new(world.topo());
    let mut out = CurvePath::new();
    let lat: f64 = 1.0;
    let radius = f64::from(ICOSPHERE_RADIUS_MM) * lat.cos();
    let height = f64::from(ICOSPHERE_RADIUS_MM) * lat.sin();
    // A Catmull-Rom spline through the corners of a regular polygon is that
    // polygon with its corners rounded, not a circle: with three nodes it is
    // 13% of the radius off the parallel and turns tightly at the nodes,
    // with six it is within 1.2%. Slack on the distance from the parallel
    // and on the length, as fractions; sharpest turn in 5 mm, degrees.
    for (count, slack, sharpest) in [(3_u32, 0.16, 16.0), (4, 0.06, 8.0), (6, 0.015, 5.0)] {
        let nodes: Vec<SurfacePoint> = (0..count)
            .map(|k| on_sphere(&world, TAU * f64::from(k) / f64::from(count), lat))
            .collect();
        let info = evaluate(
            &world,
            &mut evaluator,
            &nodes,
            CurveKind::Spline,
            true,
            &mut out,
        );
        assert!(out.path.closed);
        assert_eq!(info.fallback_spans, 0);
        let line = world.polyline(&out.path);
        for p in &line {
            let off = (p.y - height).abs();
            assert!(off < slack * radius, "{count} nodes: {off} mm off the ring");
        }
        let around = TAU * radius;
        assert!(
            info.length_mm < around && info.length_mm > (1.0 - slack) * around,
            "{count} nodes: {} against {around}",
            info.length_mm
        );
        // No corner, at the nodes or anywhere else.
        let turn = sharpest_turn(&line, SPLINE_STEP_MM);
        assert!(turn < sharpest, "{count} nodes: a turn of {turn}°");

        // Starting from another node: the same ring.
        let mut rotated = nodes.clone();
        rotated.rotate_left(1);
        let mut other = CurvePath::new();
        let again = evaluate(
            &world,
            &mut evaluator,
            &rotated,
            CurveKind::Spline,
            true,
            &mut other,
        );
        assert!((again.length_mm - info.length_mm).abs() < 1e-4 * around);
        let off = farthest_from(&world.polyline(&other.path), &line);
        assert!(off < 0.05, "{count} nodes: {off} mm between the two rings");
    }
}

/// An open spline is smooth through its nodes and close to the great
/// circles between them when the nodes are on one.
#[test]
fn spline_through_nodes_on_a_great_circle_follows_it() {
    let world = World::new(shapes::icosphere(24));
    let mut evaluator = CurveEvaluator::new(world.topo());
    let mut out = CurvePath::new();
    let nodes: Vec<SurfacePoint> = [0.0, 0.3, 0.5, 1.1, 1.4]
        .iter()
        .map(|&lon| on_sphere(&world, lon, 0.0))
        .collect();
    let info = evaluate(
        &world,
        &mut evaluator,
        &nodes,
        CurveKind::Spline,
        false,
        &mut out,
    );
    assert_eq!(info.fallback_spans, 0);
    let arc = 1.4 * f64::from(ICOSPHERE_RADIUS_MM);
    assert!(
        (info.length_mm - arc).abs() < 0.01 * arc,
        "{} against {arc}",
        info.length_mm
    );
    let line = world.polyline(&out.path);
    for p in &line {
        assert!(p.y.abs() < 2.0, "{p} is off the equator");
    }
    // The points of a spline are at most one step apart.
    let longest = line
        .windows(2)
        .map(|p| p[0].distance(p[1]))
        .fold(0.0, f64::max);
    assert!(longest <= SPLINE_STEP_MM + LEN_TOL_MM, "{longest}");
}

// ---------------------------------------------------------------------------
// Hollows: the inner side of the torus, and two sheets that face each other
// ---------------------------------------------------------------------------

/// The point of the torus at the angle `theta` around the axis and `phi`
/// around the tube (0 is the outer equator, π the inner one).
fn on_torus(world: &World, theta: f64, phi: f64) -> SurfacePoint {
    let (major, minor) = (
        f64::from(TORUS_MAJOR_RADIUS_MM),
        f64::from(TORUS_MINOR_RADIUS_MM),
    );
    let ring = major + minor * phi.cos();
    world.nearest(DVec3::new(
        ring * theta.cos(),
        minor * phi.sin(),
        ring * theta.sin(),
    ))
}

/// Distance from the axis of the torus.
fn from_axis(p: DVec3) -> f64 {
    p.x.hypot(p.z)
}

/// Along the inner equator, where the surface is a saddle and the spline in
/// space hangs in the hole: the curve stays on the inner side, on the
/// equator, without fallbacks.
#[test]
fn spline_along_the_inside_of_the_torus_stays_there() {
    let world = World::new(shapes::torus(96, 32));
    let mut evaluator = CurveEvaluator::new(world.topo());
    let mut out = CurvePath::new();
    let nodes: Vec<SurfacePoint> = [0.2, 0.6, 1.0, 1.4]
        .iter()
        .map(|&theta| on_torus(&world, theta, PI))
        .collect();
    let info = evaluate(
        &world,
        &mut evaluator,
        &nodes,
        CurveKind::Spline,
        false,
        &mut out,
    );
    assert_eq!(info.fallback_spans, 0);
    let inner = f64::from(TORUS_MAJOR_RADIUS_MM - TORUS_MINOR_RADIUS_MM);
    for p in world.polyline(&out.path) {
        assert!(from_axis(p) < inner + 2.0, "{p} left the inner equator");
        assert!(p.y.abs() < 12.0, "{p} left the inner equator");
    }
    let arc = 1.2 * inner;
    assert!(
        (info.length_mm - arc).abs() < 0.01 * arc,
        "{} against {arc}",
        info.length_mm
    );
}

/// Around the tube through the hole, from the upper side to the lower one:
/// the spline in space cuts through the tube, close to its middle, where the
/// outer side is about as near as the inner one. The curve goes round the
/// inner side and never shows up on the outer one.
#[test]
fn spline_around_the_tube_does_not_jump_to_the_other_side() {
    let world = World::new(shapes::torus(96, 32));
    let mut evaluator = CurveEvaluator::new(world.topo());
    let mut out = CurvePath::new();
    let theta = 0.5;
    let nodes: Vec<SurfacePoint> = [100.0_f64, 180.0, 260.0]
        .iter()
        .map(|phi| on_torus(&world, theta, phi.to_radians()))
        .collect();
    let info = evaluate(
        &world,
        &mut evaluator,
        &nodes,
        CurveKind::Spline,
        false,
        &mut out,
    );
    assert_eq!(info.fallback_spans, 0);
    let major = f64::from(TORUS_MAJOR_RADIUS_MM);
    let line = world.polyline(&out.path);
    for p in &line {
        // The nodes are 17 mm inside the middle of the tube.
        assert!(from_axis(*p) < major - 15.0, "{p} is on the outer side");
        let around = p.z.atan2(p.x);
        assert!((around - theta).abs() < 0.03, "{p} left its meridian");
    }
    let arc = f64::from(TORUS_MINOR_RADIUS_MM) * 160.0_f64.to_radians();
    assert!(
        (info.length_mm - arc).abs() < 0.03 * arc,
        "{} against {arc}",
        info.length_mm
    );
    assert!(sharpest_turn(&line, SPLINE_STEP_MM) < 25.0);
}

/// A closed curve around the tube, three nodes 120° apart: the normals turn
/// by 120° from one node to the next and the spline in space cuts deep into
/// the tube, yet the curve is the ring around it.
#[test]
fn closed_spline_with_three_nodes_goes_around_the_tube() {
    let world = World::new(shapes::torus(96, 32));
    let mut evaluator = CurveEvaluator::new(world.topo());
    let mut out = CurvePath::new();
    let theta = 2.0;
    let nodes: Vec<SurfacePoint> = [0.0_f64, 120.0, 240.0]
        .iter()
        .map(|phi| on_torus(&world, theta, phi.to_radians()))
        .collect();
    let info = evaluate(
        &world,
        &mut evaluator,
        &nodes,
        CurveKind::Spline,
        true,
        &mut out,
    );
    assert!(out.path.closed);
    assert_eq!(info.fallback_spans, 0);
    let (major, minor) = (
        f64::from(TORUS_MAJOR_RADIUS_MM),
        f64::from(TORUS_MINOR_RADIUS_MM),
    );
    let line = world.polyline(&out.path);
    // Angle around the tube, accumulated: one full turn.
    let phi = |p: DVec3| p.y.atan2(from_axis(p) - major);
    let mut turned = 0.0;
    for s in line.windows(2) {
        let step = (phi(s[1]) - phi(s[0]) + PI).rem_euclid(TAU) - PI;
        turned += step;
        let around = s[0].z.atan2(s[0].x);
        assert!((around - theta).abs() < 0.03, "{} left its meridian", s[0]);
    }
    assert!((turned - TAU).abs() < 1e-6, "turned {turned}");
    let ring = TAU * minor;
    assert!(
        (info.length_mm - ring).abs() < 0.03 * ring,
        "{} against {ring}",
        info.length_mm
    );
}

/// Two sheets back to back, 2 mm apart: a plate with a ridge 30 mm high,
/// facing up, and a flat plate under it, facing down. In `Shape` order the
/// vertices and faces of the upper plate come first.
fn ridge_over_a_plate() -> (Shape, u32, u32) {
    let upper = shapes::grid(24, 8);
    let (vertices, faces) = (upper.topology.vertex_count(), upper.topology.face_count());
    let mut positions = upper.positions.clone();
    for p in &mut positions {
        p.z = (30.0 - (p.x - 120.0).abs()).max(0.0);
    }
    let mut tris = upper.topology.triangles().to_vec();
    // The same grid turned over: clockwise seen from above.
    tris.extend(
        upper
            .topology
            .triangles()
            .iter()
            .map(|&[a, b, c]| [a + vertices, c + vertices, b + vertices]),
    );
    positions.extend(upper.positions.iter().map(|&p| p - Vec3A::Z * 2.0));
    let shape = Shape {
        topology: Topology::from_triangles(2 * vertices, &tris).expect("two manifold sheets"),
        positions,
    };
    (shape, vertices, faces)
}

/// The spline between two nodes at the foot of the ridge, one on each side,
/// passes under the ridge: 2 mm from the lower plate and 20 mm from the
/// slopes above. The lower plate faces the other way and is never taken:
/// the curve climbs over the ridge.
#[test]
fn spline_under_a_ridge_ignores_the_sheet_that_faces_away() {
    let (shape, vertices, faces) = ridge_over_a_plate();
    let world = World::new(shape);
    let topo = world.topo();
    let on_upper = |x: f32, y: f32| {
        world
            .bvh
            .closest_point(
                topo,
                &world.shape.positions,
                Vec3A::new(x, y, 5.0),
                100.0,
                |f| f.0 < faces,
            )
            .unwrap()
            .point
    };
    // The test is about something: seen from under the ridge, the lower
    // plate is the closest surface by far.
    let under = world.nearest(DVec3::new(120.0, 41.0, 0.0));
    assert!(under.face.0 >= faces);

    let nodes = [
        on_upper(78.0, 37.0),
        on_upper(163.0, 43.0),
        on_upper(221.0, 31.0),
    ];
    let mut evaluator = CurveEvaluator::new(topo);
    let mut out = CurvePath::new();
    for nodes in [nodes, [nodes[2], nodes[1], nodes[0]]] {
        let info = evaluate(
            &world,
            &mut evaluator,
            &nodes,
            CurveKind::Spline,
            false,
            &mut out,
        );
        assert_eq!(info.fallback_spans, 0);
        for point in &out.path.points {
            let on_upper_plate = match *point {
                PathPoint::Vertex(v) => v.0 < vertices,
                PathPoint::Edge { edge, .. } => {
                    topo.edge_vertices(edge).iter().all(|v| v.0 < vertices)
                }
                PathPoint::Face(p) => p.face.0 < faces,
            };
            assert!(on_upper_plate, "{point:?} is on the lower plate");
        }
        let line = world.polyline(&out.path);
        let top = line.iter().map(|p| p.z).fold(0.0, f64::max);
        assert!(top > 29.0, "the curve does not cross the ridge: {top}");
        // Over the ridge and down: about 2 × 30 √2 for 60 mm, the rest flat.
        assert!(info.length_mm < chords(&world, &nodes, false) + 30.0);
    }
}

// ---------------------------------------------------------------------------
// Kinds, and what they reduce to
// ---------------------------------------------------------------------------

/// A geodesic curve is the geodesics between consecutive nodes, one after
/// the other, and a spline of two nodes is a geodesic. Each is the solver's
/// path between the two nodes from one of them: from the first, or from the
/// second and turned round (decision D31); which of the two is the same for
/// the same pair of nodes (`reversed_nodes_give_the_reversed_curve`). Where
/// the path passes through vertices, the stretches between them are written
/// again in their one way (`same_line`).
#[test]
fn geodesic_curves_are_chains_of_geodesics() {
    let world = World::new(shapes::torus(24, 12));
    let (topo, pos) = (world.topo(), &world.shape.positions);
    let mut evaluator = CurveEvaluator::new(topo);
    let mut solver = GeodesicSolver::new(topo);
    let mut out = CurvePath::new();
    let mut piece = SurfacePath::new();
    let mut rng = Rng(11);
    for round in 0..40 {
        let count = 2 + rng.below(4) as usize;
        let nodes: Vec<SurfacePoint> = (0..count).map(|_| rng.point(topo)).collect();
        let closed = round % 2 == 1;
        // Two nodes: the kind makes no difference.
        let kind = if count == 2 {
            CurveKind::Spline
        } else {
            CurveKind::Geodesic
        };
        let info = evaluate(&world, &mut evaluator, &nodes, kind, closed, &mut out);

        let mut points = out.path.points.clone();
        if out.path.closed {
            points.push(points[0]);
        }
        let mut length = 0.0;
        let spans = if closed { count } else { count - 1 };
        for i in 0..spans {
            let (a, b) = (nodes[i], nodes[(i + 1) % count]);
            let from = out.node_index[i] as usize;
            let to = if i + 1 < count {
                out.node_index[i + 1] as usize
            } else {
                points.len() - 1
            };
            let span = &points[from..=to];
            let there = solver.shortest_path(topo, pos, a, b, &mut piece).unwrap();
            if same_line(topo, pos, span, &piece.points) {
                length += there.length_mm;
                continue;
            }
            let back = solver.shortest_path(topo, pos, b, a, &mut piece).unwrap();
            piece.points.reverse();
            assert!(
                same_line(topo, pos, span, &piece.points),
                "span {i} of {nodes:?}: {span:?} against {:?}",
                piece.points
            );
            length += back.length_mm;
        }
        assert!((info.length_mm - length).abs() < LEN_TOL_MM);
    }
}

/// Farthest a crossing of a curve may be from the crossing of the solver's
/// path on the same edge, mm: the stretches between the vertices of a path
/// are written again in one way (`retrace`), which moves a crossing by the
/// rounding of an unfolding, or, next to a vertex the solver snapped a
/// crossing onto, by what that snap moved the line.
const RETRACE_SHIFT_MM: f64 = 0.05;

/// Whether `span` is the path `solved` with its stretches retraced: the same
/// vertices and face points, crossings of the same edges within
/// [`RETRACE_SHIFT_MM`], and the very same points if the path passes through
/// no vertex.
fn same_line(topo: &Topology, pos: &[Vec3A], span: &[PathPoint], solved: &[PathPoint]) -> bool {
    if span == solved {
        return true;
    }
    let through_vertex = span[1..span.len().max(2) - 1]
        .iter()
        .any(|point| matches!(point, PathPoint::Vertex(_)));
    through_vertex
        && span.len() == solved.len()
        && span.iter().zip(solved).all(|(p, q)| match (p, q) {
            (PathPoint::Edge { edge, .. }, PathPoint::Edge { edge: other, .. }) => {
                let at = |point: &PathPoint| point.position_f64(topo, pos);
                edge == other && at(p).distance(at(q)) <= RETRACE_SHIFT_MM
            }
            _ => p == q,
        })
}

/// The evaluator's solver is the one to use for single geodesics.
#[test]
fn the_solver_of_the_evaluator_is_usable() {
    let world = World::new(shapes::icosphere(6));
    let (topo, pos) = (world.topo(), &world.shape.positions);
    let mut evaluator = CurveEvaluator::new(topo);
    let mut out = CurvePath::new();
    let (a, b) = (on_sphere(&world, 0.0, 0.1), on_sphere(&world, 1.0, 0.4));
    let info = evaluate(
        &world,
        &mut evaluator,
        &[a, b],
        CurveKind::Geodesic,
        false,
        &mut out,
    );
    // The curve is the solver's path from one of the two nodes (D31).
    let mut path = SurfacePath::new();
    let solver = evaluator.solver();
    let there = solver.shortest_path(topo, pos, a, b, &mut path).unwrap();
    if path != out.path {
        solver.shortest_path(topo, pos, b, a, &mut path).unwrap();
        path.points.reverse();
        assert_eq!(path, out.path);
    }
    assert!((there.length_mm - info.length_mm).abs() < LEN_TOL_MM);
}

// ---------------------------------------------------------------------------
// Coincident and nearly coincident nodes
// ---------------------------------------------------------------------------

/// Nodes on top of each other, or a few micrometres apart, anywhere in the
/// list: a valid curve through all of them, about as long as without the
/// extra nodes and without loops around them.
#[test]
fn nearly_coincident_nodes_do_not_disturb_the_curve() {
    let world = World::new(shapes::icosphere(16));
    let mut evaluator = CurveEvaluator::new(world.topo());
    let mut out = CurvePath::new();
    let plain: Vec<SurfacePoint> = [(0.0, 0.0), (0.25, 0.1), (0.5, -0.05), (0.8, 0.1)]
        .iter()
        .map(|&(lon, lat)| on_sphere(&world, lon, lat))
        .collect();
    for kind in [CurveKind::Spline, CurveKind::Geodesic] {
        for closed in [false, true] {
            let reference = evaluate(&world, &mut evaluator, &plain, kind, closed, &mut out);
            // A node doubled at each position, at each of these distances, mm.
            for gap in [0.0, 1e-5, 1e-4, 1e-3, 1e-2, 0.1] {
                for at in 0..plain.len() {
                    let (lon, lat) = [(0.0, 0.0), (0.25, 0.1), (0.5, -0.05), (0.8, 0.1)][at];
                    let twin = on_sphere(&world, lon + gap / f64::from(ICOSPHERE_RADIUS_MM), lat);
                    let mut nodes = plain.clone();
                    nodes.insert(at + 1, twin);
                    let info = evaluate(&world, &mut evaluator, &nodes, kind, closed, &mut out);
                    assert_eq!(info.fallback_spans, 0);
                    let change = (info.length_mm - reference.length_mm).abs();
                    assert!(
                        change < 0.02 * reference.length_mm,
                        "{kind:?} closed {closed}, node {at} doubled {gap} mm away: \
                         {} against {}",
                        info.length_mm,
                        reference.length_mm
                    );
                }
            }
        }
    }
}

/// Curves that collapse: every node at one point, with and without closing.
#[test]
fn nodes_at_one_point_give_a_single_point() {
    let world = World::new(shapes::icosphere(4));
    let topo = world.topo();
    let mut evaluator = CurveEvaluator::new(topo);
    let mut out = CurvePath::new();
    let mut rng = Rng(5);
    for _ in 0..30 {
        let node = rng.point(topo);
        for count in 1..5 {
            for kind in [CurveKind::Spline, CurveKind::Geodesic] {
                for closed in [false, true] {
                    let nodes = vec![node; count];
                    let info = evaluate(&world, &mut evaluator, &nodes, kind, closed, &mut out);
                    assert_eq!(out.path.points, [PathPoint::from_surface_point(topo, node)]);
                    assert!(!out.path.closed);
                    assert_eq!(out.node_index, vec![0; count]);
                    assert_eq!(info.length_mm.to_bits(), 0.0_f64.to_bits());
                }
            }
        }
    }
}

/// A closed curve between two points of one face is the segment there and
/// back: too short for a closed path, it stays open and ends where it began.
#[test]
fn a_loop_of_two_points_is_left_open() {
    let world = World::new(shapes::icosphere(4));
    let topo = world.topo();
    let mut evaluator = CurveEvaluator::new(topo);
    let mut out = CurvePath::new();
    let a = SurfacePoint::new(FaceId(7), [0.2, 0.3]).unwrap();
    let b = SurfacePoint::new(FaceId(7), [0.5, 0.4]).unwrap();
    let (pa, pb) = (
        PathPoint::from_surface_point(topo, a),
        PathPoint::from_surface_point(topo, b),
    );
    for kind in [CurveKind::Spline, CurveKind::Geodesic] {
        let info = evaluate(&world, &mut evaluator, &[a, b], kind, true, &mut out);
        assert_eq!(out.path.points, [pa, pb, pa]);
        assert!(!out.path.closed);
        assert_eq!(out.node_index, [0, 1]);
        let chord = world.node_at(a).distance(world.node_at(b));
        assert!((info.length_mm - 2.0 * chord).abs() < LEN_TOL_MM);
    }
}

/// A closed curve whose last node is on the first one: the path is closed,
/// and the index of that node is the number of points, one turn later.
#[test]
fn a_last_node_on_the_first_wraps_its_index() {
    let world = World::new(shapes::icosphere(8));
    let mut evaluator = CurveEvaluator::new(world.topo());
    let mut out = CurvePath::new();
    let nodes = [
        on_sphere(&world, 0.0, 0.0),
        on_sphere(&world, 0.3, 0.2),
        on_sphere(&world, 0.1, 0.4),
        on_sphere(&world, 0.0, 0.0),
    ];
    for kind in [CurveKind::Spline, CurveKind::Geodesic] {
        evaluate(&world, &mut evaluator, &nodes, kind, true, &mut out);
        assert!(out.path.closed);
        let count = u32::try_from(out.path.points.len()).unwrap();
        assert_eq!(out.node_index[3], count);
        assert_eq!(out.node_point(3), out.node_point(0));
        assert!(out.node_index[2] < count);
    }
}

// ---------------------------------------------------------------------------
// Trivial input and errors
// ---------------------------------------------------------------------------

#[test]
fn no_nodes_and_one_node() {
    let world = World::new(shapes::cube());
    let topo = world.topo();
    let mut evaluator = CurveEvaluator::new(topo);
    let mut out = CurvePath::new();
    out.path.points.push(PathPoint::Vertex(VertexId(0)));
    out.node_index.push(9);
    let node = SurfacePoint::on_halfedge(topo.halfedge(FaceId(3), 1), 0.25);
    for kind in [CurveKind::Spline, CurveKind::Geodesic] {
        for closed in [false, true] {
            let info = evaluate(&world, &mut evaluator, &[], kind, closed, &mut out);
            assert_eq!(out, CurvePath::new());
            assert_eq!(info.length_mm.to_bits(), 0.0_f64.to_bits());

            evaluate(&world, &mut evaluator, &[node], kind, closed, &mut out);
            assert_eq!(out.path.points, [PathPoint::from_surface_point(topo, node)]);
            assert_eq!(out.node_index, [0]);
        }
    }
}

#[test]
fn invalid_nodes_are_refused() {
    let world = World::new(shapes::icosphere(3));
    let topo = world.topo();
    let mut evaluator = CurveEvaluator::new(topo);
    let mut out = CurvePath::new();
    let good = SurfacePoint::new(FaceId(4), [0.3, 0.3]).unwrap();
    let bad = [
        SurfacePoint {
            face: FaceId(topo.face_count()),
            uv: [0.2, 0.2],
        },
        SurfacePoint {
            face: FaceId(1),
            uv: [f32::NAN, 0.2],
        },
        SurfacePoint {
            face: FaceId(1),
            uv: [0.8, 0.8],
        },
    ];
    for kind in [CurveKind::Spline, CurveKind::Geodesic] {
        for bad in bad {
            for at in 0..3 {
                let mut nodes = vec![good; 3];
                nodes[at] = bad;
                out.path.points.push(PathPoint::Vertex(VertexId(0)));
                assert_eq!(
                    evaluator.evaluate(&world.body(), &nodes, kind, false, &mut out),
                    Err(CurveError::InvalidNode {
                        node: u32::try_from(at).unwrap()
                    })
                );
                assert_eq!(out, CurvePath::new());
            }
        }
    }

    // A node on a face that has no position.
    let mut broken = shapes::icosphere(3);
    let lost = broken.topology.face_vertices(good.face)[0];
    broken.positions[lost.index()] = Vec3A::NAN;
    let broken = World::new(broken);
    assert_eq!(
        evaluator.evaluate(
            &broken.body(),
            &[good, good],
            CurveKind::Spline,
            false,
            &mut out
        ),
        Err(CurveError::InvalidNode { node: 0 })
    );
    // The evaluator is as good as new.
    evaluate(
        &world,
        &mut evaluator,
        &[good; 3],
        CurveKind::Spline,
        false,
        &mut out,
    );
}

#[test]
fn another_mesh_is_refused() {
    let world = World::new(shapes::icosphere(3));
    let other = World::new(shapes::icosphere(4));
    let mut evaluator = CurveEvaluator::new(world.topo());
    let mut out = CurvePath::new();
    let node = SurfacePoint::new(FaceId(4), [0.3, 0.3]).unwrap();
    let body = world.body();
    let cases = [
        other.body(),
        BodySurface {
            pos: &body.pos[1..],
            ..body
        },
        BodySurface {
            normals: &body.normals[1..],
            ..body
        },
        BodySurface {
            bvh: &other.bvh,
            ..body
        },
    ];
    for case in cases {
        for nodes in [&[][..], &[node][..], &[node; 3][..]] {
            assert_eq!(
                evaluator.evaluate(&case, nodes, CurveKind::Spline, true, &mut out),
                Err(CurveError::MeshMismatch)
            );
            assert_eq!(out, CurvePath::new());
        }
    }
}

#[test]
fn nodes_on_separate_components_are_unreachable() {
    // Two cubes side by side in one topology.
    let cube = shapes::cube();
    let mut tris: Vec<[u32; 3]> = cube.topology.triangles().to_vec();
    tris.extend(cube.topology.triangles().iter().map(|t| t.map(|v| v + 8)));
    let mut positions = cube.positions.clone();
    positions.extend(cube.positions.iter().map(|&p| p + Vec3A::X * 130.0));
    let world = World::new(Shape {
        topology: Topology::from_triangles(16, &tris).unwrap(),
        positions,
    });
    let mut evaluator = CurveEvaluator::new(world.topo());
    let mut out = CurvePath::new();
    let here = SurfacePoint::new(FaceId(2), [0.3, 0.3]).unwrap();
    let near = SurfacePoint::new(FaceId(9), [0.2, 0.5]).unwrap();
    let there = SurfacePoint::new(FaceId(12 + 7), [0.3, 0.3]).unwrap();
    for kind in [CurveKind::Spline, CurveKind::Geodesic] {
        assert_eq!(
            evaluator.evaluate(&world.body(), &[here, near, there], kind, false, &mut out),
            Err(CurveError::Unreachable { span: 1 })
        );
        assert_eq!(out, CurvePath::new());
        assert_eq!(
            evaluator.evaluate(&world.body(), &[there, here, near], kind, false, &mut out),
            Err(CurveError::Unreachable { span: 0 })
        );
        // Only the closing span is broken.
        assert_eq!(
            evaluator.evaluate(
                &world.body(),
                &[here, near, here, there],
                kind,
                true,
                &mut out
            ),
            Err(CurveError::Unreachable { span: 2 })
        );
        // Each cube on its own works: the faces of the other one, 30 mm
        // away, are no closer than its own.
        evaluate(
            &world,
            &mut evaluator,
            &[here, near, here],
            kind,
            true,
            &mut out,
        );
    }
}

/// The result depends on the arguments only: not on what was evaluated
/// before, nor on what the output held.
#[test]
fn results_do_not_depend_on_previous_calls() {
    let world = World::new(shapes::torus(20, 10));
    let topo = world.topo();
    let mut rng = Rng(2024);
    let cases: Vec<(Vec<SurfacePoint>, CurveKind, bool)> = (0..40)
        .map(|round| (rng.nodes(topo, 6), kind_of(round), round % 2 == 0))
        .collect();
    let mut fresh = Vec::new();
    for (nodes, kind, closed) in &cases {
        let mut evaluator = CurveEvaluator::new(topo);
        let mut out = CurvePath::new();
        let info = evaluate(&world, &mut evaluator, nodes, *kind, *closed, &mut out);
        fresh.push((out, info));
    }
    let mut evaluator = CurveEvaluator::new(topo);
    let mut out = CurvePath::new();
    for ((nodes, kind, closed), expected) in cases.iter().zip(&fresh).rev() {
        let info = evaluate(&world, &mut evaluator, nodes, *kind, *closed, &mut out);
        assert_eq!(&(out.clone(), info), expected);
    }
}
