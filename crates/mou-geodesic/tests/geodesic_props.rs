//! Tests of the geodesic solver: known solutions (plane, cube, sphere),
//! properties on generated shapes, and degenerate input.
//!
//! What every path must satisfy, whatever the mesh (`assert_sound`):
//! - it is a valid `SurfacePath` that starts and ends at the two points;
//! - it is a geodesic (`check_straight`) when the solver says it converged;
//! - it is no longer than the shortest path along the edges, computed here by
//!   a separate Dijkstra, and no shorter than the chord between its ends;
//! - its edge points are far enough from the ends of their edges to be edge
//!   points for every reader.

// a, b are the two ends of a path, as everywhere in this crate.
#![allow(clippy::many_single_char_names)]

use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::f64::consts::PI;

use glam::{DMat3, DVec3, Vec3A};
use mou_geodesic::{
    CROSSING_SNAP, GeodesicError, GeodesicInfo, GeodesicSolver, MAX_ITERATIONS, check_straight,
};
use mou_mesh::shapes::{self, CUBE_SIDE_MM, GRID_CELL_MM, ICOSPHERE_RADIUS_MM, Shape};
use mou_mesh::{Bvh, FaceId, HalfEdgeId, PathPoint, SurfacePath, SurfacePoint, Topology, VertexId};
use proptest::prelude::*;

/// Angle tolerance of `check_straight`, radians. The unfolding carries about
/// 1e-13 of relative error; the rest of the room is for segments as short as
/// a thousandth of an edge, where a rounding of 1e-9 mm is 1e-7 rad.
const STRAIGHT_TOL: f64 = 1e-6;

/// Slack on lengths compared with a closed form, mm.
const LEN_TOL_MM: f64 = 1e-6;

/// How far from the exact line a crossing stored as a vertex can be on the
/// grid: `CROSSING_SNAP` of a cell diagonal, 1.4 µm, with room.
const GRID_SNAP_MM: f64 = 2e-3;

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
                // Near a vertex: on either side of the snap threshold.
                let d = self.range(0.2e-4, 5.0e-4);
                SurfacePoint::new(face, [d, d * self.unit()]).expect("inside the face")
            }
            6 => {
                // Near an edge.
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
}

// ---------------------------------------------------------------------------
// Oracles and common assertions
// ---------------------------------------------------------------------------

/// The vertices of the element a point lies on.
fn element(topo: &Topology, point: &PathPoint) -> Vec<VertexId> {
    match *point {
        PathPoint::Vertex(v) => vec![v],
        PathPoint::Edge { edge, .. } => topo.edge_vertices(edge).to_vec(),
        PathPoint::Face(p) => topo.face_vertices(p.face).to_vec(),
    }
}

/// Length of the shortest path from `a` to `b` that runs along the edges
/// between its first and last vertex; infinite if there is none. Plain
/// Dijkstra in `f64`, with nothing in common with the solver's search.
fn edge_path_length(topo: &Topology, pos: &[Vec3A], a: &PathPoint, b: &PathPoint) -> f64 {
    let at = |v: VertexId| pos[v.index()].as_dvec3();
    let (pa, pb) = (a.position_f64(topo, pos), b.position_f64(topo, pos));
    let mut dist = vec![f64::INFINITY; topo.vertex_count() as usize];
    // Non-negative floats order like their bits.
    let mut queue = BinaryHeap::new();
    for v in element(topo, a) {
        dist[v.index()] = pa.distance(at(v));
        queue.push(Reverse((dist[v.index()].to_bits(), v.0)));
    }
    while let Some(Reverse((bits, v))) = queue.pop() {
        let v = VertexId(v);
        if f64::from_bits(bits) > dist[v.index()] {
            continue;
        }
        for n in topo.neighbors(v) {
            let d = dist[v.index()] + at(v).distance(at(n));
            if d < dist[n.index()] {
                dist[n.index()] = d;
                queue.push(Reverse((d.to_bits(), n.0)));
            }
        }
    }
    element(topo, b)
        .into_iter()
        .map(|v| dist[v.index()] + at(v).distance(pb))
        .fold(f64::INFINITY, f64::min)
}

/// Number of points of the path, ends excluded, that are vertices.
fn inner_vertices(path: &SurfacePath) -> usize {
    let n = path.points.len();
    path.points
        .iter()
        .take(n.saturating_sub(1))
        .skip(1)
        .filter(|p| matches!(p, PathPoint::Vertex(_)))
        .count()
}

/// How much the length of a path can differ from that of the exact line it
/// stands for: every point that is a vertex may be a crossing moved there,
/// by at most `CROSSING_SNAP` of the longest edge at that vertex, and the
/// two segments that meet there change by at most that much each.
fn snap_allowance(shape: &Shape, path: &SurfacePath) -> f64 {
    let (topo, pos) = (&shape.topology, &shape.positions);
    let n = path.points.len();
    path.points
        .iter()
        .take(n.saturating_sub(1))
        .skip(1)
        .filter_map(|p| match *p {
            PathPoint::Vertex(v) => Some(v),
            _ => None,
        })
        .map(|v| {
            let longest = topo
                .neighbors(v)
                .map(|n| f64::from(pos[v.index()].distance(pos[n.index()])))
                .fold(0.0, f64::max);
            2.0 * CROSSING_SNAP * longest
        })
        .sum()
}

/// Runs the solver and checks everything that holds on any mesh with finite
/// positions. Returns the result for the checks of the single test.
fn assert_sound(
    shape: &Shape,
    solver: &mut GeodesicSolver,
    a: SurfacePoint,
    b: SurfacePoint,
    out: &mut SurfacePath,
) -> GeodesicInfo {
    let (topo, pos) = (&shape.topology, &shape.positions);
    let info = solver
        .shortest_path(topo, pos, a, b, out)
        .unwrap_or_else(|e| panic!("{a:?} -> {b:?}: {e}"));
    let context = format!("{a:?} -> {b:?}: {:?}", out.points);

    // A valid open path between the two points.
    assert_eq!(out.validate(topo), Ok(()), "{context}");
    assert!(!out.closed);
    let from = PathPoint::from_surface_point(topo, a);
    let to = PathPoint::from_surface_point(topo, b);
    assert_eq!(out.points.first(), Some(&from), "{context}");
    assert_eq!(out.points.last(), Some(&to), "{context}");
    assert_eq!(out.points.len() == 1, from == to, "{context}");

    // Straight.
    assert!(info.straight, "{context}");
    assert!(info.iterations < MAX_ITERATIONS, "{context}");
    assert_eq!(
        check_straight(topo, pos, out, STRAIGHT_TOL),
        Ok(()),
        "{context}"
    );

    // Between the chord and the edge path.
    let length = out.length(topo, pos);
    assert_eq!(info.length_mm.to_bits(), length.to_bits(), "{context}");
    let chord = from
        .position_f64(topo, pos)
        .distance(to.position_f64(topo, pos));
    assert!(
        length >= chord - LEN_TOL_MM,
        "{length} < {chord}; {context}"
    );
    let along_edges = edge_path_length(topo, pos, &from, &to);
    assert!(
        length <= along_edges + LEN_TOL_MM + snap_allowance(shape, out),
        "{length} > {along_edges}; {context}"
    );

    // Edge points: inside their edge, and edge points of that edge when read
    // back as surface points of either face.
    for point in &out.points[1..out.points.len().max(2) - 1] {
        let PathPoint::Edge { edge, t } = *point else {
            continue;
        };
        assert!(
            (CROSSING_SNAP..=1.0 - CROSSING_SNAP).contains(&t),
            "{t}; {context}"
        );
        let h = edge.halfedge();
        for face in [Some(h.face()), topo.twin(h).map(HalfEdgeId::face)]
            .into_iter()
            .flatten()
        {
            let seen = point.on_face(topo, face).expect("the edge is on the face");
            let back = PathPoint::from_surface_point(topo, seen);
            assert!(
                matches!(back, PathPoint::Edge { edge: e, .. } if e == edge),
                "{point:?} read from {face} is {back:?}"
            );
        }
    }
    info
}

/// The surface point nearest to a point in space.
fn nearest(shape: &Shape, bvh: &Bvh, p: Vec3A) -> SurfacePoint {
    bvh.closest_point(&shape.topology, &shape.positions, p, 1.0e4, |_| true)
        .expect("the mesh is within reach")
        .point
}

// ---------------------------------------------------------------------------
// Plane: the geodesic is the straight segment
// ---------------------------------------------------------------------------

/// Vertex `(i, j)` of `grid(nx, ny)`.
fn grid_vertex(nx: u32, i: u32, j: u32) -> VertexId {
    VertexId(j * (nx + 1) + i)
}

/// Checks that the path between two points of a flat convex mesh is the
/// straight segment: Euclidean length, every point on the segment.
fn assert_segment(shape: &Shape, out: &SurfacePath, info: &GeodesicInfo) {
    let (topo, pos) = (&shape.topology, &shape.positions);
    let a = out.points[0].position_f64(topo, pos);
    let b = out.points[out.points.len() - 1].position_f64(topo, pos);
    let tol = LEN_TOL_MM + snap_allowance(shape, out);
    assert!(
        (info.length_mm - a.distance(b)).abs() <= tol,
        "{} against {}: {:?}",
        info.length_mm,
        a.distance(b),
        out.points
    );
    for point in &out.points {
        let p = point.position_f64(topo, pos);
        let off = (p - a).cross(b - a).length() / a.distance(b).max(LEN_TOL_MM);
        // A crossing stored as a vertex is off by the snap, the others are on.
        let allowed = if matches!(point, PathPoint::Vertex(_)) {
            GRID_SNAP_MM
        } else {
            LEN_TOL_MM
        };
        assert!(off <= allowed, "{point:?} is {off} mm off the segment");
    }
}

#[test]
fn plane_straight_segment_between_face_points() {
    let shape = shapes::grid(12, 9);
    let mut solver = GeodesicSolver::new(&shape.topology);
    let mut out = SurfacePath::new();
    let bvh = Bvh::build(&shape.topology, &shape.positions);
    let cases = [
        ((3.0, 4.0), (113.0, 82.0)),
        ((117.0, 3.0), (2.0, 88.0)),
        ((1.5, 45.2), (118.5, 44.1)),
        ((60.3, 0.7), (59.1, 89.6)),
        // Against the diagonals of the cells.
        ((5.0, 85.0), (85.0, 5.0)),
        // Almost along them.
        ((5.0, 5.1), (85.0, 85.2)),
    ];
    for ((ax, ay), (bx, by)) in cases {
        let a = nearest(&shape, &bvh, Vec3A::new(ax, ay, 0.0));
        let b = nearest(&shape, &bvh, Vec3A::new(bx, by, 0.0));
        let info = assert_sound(&shape, &mut solver, a, b, &mut out);
        assert_segment(&shape, &out, &info);
        let expected = f64::from(ax - bx).hypot(f64::from(ay - by));
        assert!((info.length_mm - expected).abs() < 1e-3, "{info:?}");
        // And back.
        let back = assert_sound(&shape, &mut solver, b, a, &mut out);
        assert!((back.length_mm - info.length_mm).abs() < 1e-9);
    }
}

/// Lines that pass exactly through vertices: along the diagonals (edges all
/// the way), along a row, and across the grid through a lattice of vertices.
#[test]
fn plane_lines_through_vertices() {
    let n = 8;
    let shape = shapes::grid(n, n);
    let topo = &shape.topology;
    let mut solver = GeodesicSolver::new(topo);
    let mut out = SurfacePath::new();
    let vertex = |i, j| SurfacePoint::at_vertex(topo, grid_vertex(n, i, j));
    let cell = f64::from(GRID_CELL_MM);

    // The main diagonal: nine vertices joined by edges.
    let info = assert_sound(&shape, &mut solver, vertex(0, 0), vertex(n, n), &mut out);
    assert!((info.length_mm - f64::from(n) * cell * 2.0_f64.sqrt()).abs() < LEN_TOL_MM);
    let expected: Vec<PathPoint> = (0..=n)
        .map(|i| PathPoint::Vertex(grid_vertex(n, i, i)))
        .collect();
    assert_eq!(out.points, expected);

    // A row.
    let info = assert_sound(&shape, &mut solver, vertex(1, 3), vertex(7, 3), &mut out);
    assert!((info.length_mm - 6.0 * cell).abs() < LEN_TOL_MM);
    let expected: Vec<PathPoint> = (1..=7)
        .map(|i| PathPoint::Vertex(grid_vertex(n, i, 3)))
        .collect();
    assert_eq!(out.points, expected);

    // The other diagonal: through the middle of every cell diagonal and
    // through the vertices in between.
    let info = assert_sound(&shape, &mut solver, vertex(0, n), vertex(n, 0), &mut out);
    assert!((info.length_mm - f64::from(n) * cell * 2.0_f64.sqrt()).abs() < LEN_TOL_MM);
    assert_eq!(out.points.len(), 2 * n as usize + 1);
    for (k, point) in out.points.iter().enumerate() {
        match *point {
            PathPoint::Vertex(_) => assert_eq!(k % 2, 0),
            PathPoint::Edge { t, .. } => {
                assert_eq!(k % 2, 1);
                assert!((t - 0.5).abs() < 1e-12);
            }
            PathPoint::Face(_) => panic!("{point:?}"),
        }
    }

    // Slope 1/2: every other crossing is a vertex.
    let info = assert_sound(&shape, &mut solver, vertex(0, 1), vertex(8, 5), &mut out);
    assert!((info.length_mm - cell * 80.0_f64.sqrt()).abs() < LEN_TOL_MM);
    assert_segment(&shape, &out, &info);
    assert_eq!(inner_vertices(&out), 3);
}

#[test]
fn plane_ends_on_edges_vertices_and_boundary() {
    let n = 6;
    let shape = shapes::grid(n, n);
    let topo = &shape.topology;
    let mut solver = GeodesicSolver::new(topo);
    let mut out = SurfacePath::new();
    let bvh = Bvh::build(topo, &shape.positions);
    let at = |x: f32, y: f32| nearest(&shape, &bvh, Vec3A::new(x, y, 0.0));

    // Coincident ends: one point, whatever face they are given in.
    for p in [at(12.3, 33.3), at(20.0, 30.0), at(25.0, 30.0), at(0.0, 0.0)] {
        let info = assert_sound(&shape, &mut solver, p, p, &mut out);
        assert_eq!(out.points.len(), 1);
        assert_eq!(info.length_mm, 0.0);
        assert_eq!(info.iterations, 0);
    }
    // The same vertex seen from each of its faces.
    let v = grid_vertex(n, 3, 3);
    let seen: Vec<SurfacePoint> = topo
        .outgoing(v)
        .map(|h| SurfacePoint::on_halfedge(h, 0.0))
        .collect();
    assert_eq!(seen.len(), 6);
    for &p in &seen {
        assert_sound(&shape, &mut solver, seen[0], p, &mut out);
        assert_eq!(out.points, [PathPoint::Vertex(v)]);
    }

    // Two points of one edge; of one face; of two faces across an edge.
    let info = assert_sound(
        &shape,
        &mut solver,
        at(20.0, 32.0),
        at(20.0, 38.0),
        &mut out,
    );
    assert_eq!(out.points.len(), 2);
    assert!((info.length_mm - 6.0).abs() < 1e-4);
    let info = assert_sound(
        &shape,
        &mut solver,
        at(22.0, 31.0),
        at(28.0, 33.0),
        &mut out,
    );
    assert_eq!(out.points.len(), 2);
    assert!((info.length_mm - 40.0_f64.sqrt()).abs() < 1e-4);
    let info = assert_sound(
        &shape,
        &mut solver,
        at(18.0, 33.0),
        at(23.0, 36.0),
        &mut out,
    );
    assert_eq!(out.points.len(), 3);
    assert_eq!(info.iterations, 0);
    assert_segment(&shape, &out, &info);

    // From a vertex to the middle of a far edge, from an edge to an edge,
    // from corner to corner of the boundary, and along the boundary.
    let cases = [
        (at(10.0, 10.0), at(45.0, 30.0)),
        (at(5.0, 20.0), at(50.0, 44.0)),
        (at(0.0, 0.0), at(60.0, 60.0)),
        (at(0.0, 60.0), at(60.0, 0.0)),
        (at(0.0, 13.0), at(60.0, 47.0)),
        (at(4.0, 0.0), at(57.0, 0.0)),
        (at(0.0, 0.0), at(0.0, 60.0)),
        (at(60.0, 3.0), at(60.0, 58.0)),
    ];
    for (a, b) in cases {
        let info = assert_sound(&shape, &mut solver, a, b, &mut out);
        assert_segment(&shape, &out, &info);
    }
}

/// The L made of three cells, each split in a finer grid: between the two
/// arms the path turns around the inner corner, a boundary vertex.
#[test]
fn plane_path_bends_around_a_reflex_boundary_corner() {
    // A 12 x 12 grid without its upper right quarter.
    let n = 12;
    let full = shapes::grid(n, n);
    let keep = |v: u32| {
        let (i, j) = (v % (n + 1), v / (n + 1));
        i <= n / 2 || j <= n / 2
    };
    let mut new_id = vec![u32::MAX; full.positions.len()];
    let mut positions = Vec::new();
    for v in 0..u32::try_from(full.positions.len()).unwrap() {
        if keep(v) {
            new_id[v as usize] = u32::try_from(positions.len()).unwrap();
            positions.push(full.positions[v as usize]);
        }
    }
    let tris: Vec<[u32; 3]> = full
        .topology
        .triangles()
        .iter()
        .filter(|t| t.iter().all(|&v| keep(v)))
        .map(|t| t.map(|v| new_id[v as usize]))
        .collect();
    let topology =
        Topology::from_triangles(u32::try_from(positions.len()).unwrap(), &tris).unwrap();
    let shape = Shape {
        topology,
        positions,
    };
    let topo = &shape.topology;
    assert_eq!(topo.boundary_loops(), 1);
    let corner_at = Vec3A::new(60.0, 60.0, 0.0);
    let corner = match nearest_vertex(&shape, corner_at) {
        v if topo.is_boundary_vertex(v) => v,
        v => panic!("{v} is not on the boundary"),
    };

    let mut solver = GeodesicSolver::new(topo);
    let mut out = SurfacePath::new();
    let bvh = Bvh::build(topo, &shape.positions);
    let at = |x: f32, y: f32| nearest(&shape, &bvh, Vec3A::new(x, y, 0.0));
    // (start, end): one in each arm, out of sight of each other.
    let hidden = [
        ((103.0, 17.0), (22.0, 111.0)),
        ((115.0, 55.0), (55.0, 115.0)),
        ((110.0, 30.0), (10.0, 118.0)),
        ((119.0, 1.0), (59.0, 119.0)),
    ];
    for ((ax, ay), (bx, by)) in hidden {
        let info = assert_sound(&shape, &mut solver, at(ax, ay), at(bx, by), &mut out);
        assert!(
            out.points.contains(&PathPoint::Vertex(corner)),
            "{:?}",
            out.points
        );
        let a = DVec3::new(f64::from(ax), f64::from(ay), 0.0);
        let b = DVec3::new(f64::from(bx), f64::from(by), 0.0);
        let c = corner_at.as_dvec3();
        let expected = a.distance(c) + c.distance(b);
        assert!(
            (info.length_mm - expected).abs() < 1e-3,
            "{info:?} against {expected}"
        );
    }
    // In sight of each other: the segment, even when it grazes the corner.
    let visible = [
        ((100.0, 10.0), (10.0, 50.0)),
        ((58.0, 10.0), (30.0, 100.0)),
        ((70.0, 30.0), (10.0, 118.0)),
        ((100.0, 20.0), (20.0, 100.0)),
    ];
    for ((ax, ay), (bx, by)) in visible {
        let info = assert_sound(&shape, &mut solver, at(ax, ay), at(bx, by), &mut out);
        let expected = f64::from(ax - bx).hypot(f64::from(ay - by));
        assert!(
            (info.length_mm - expected).abs() < 1e-3,
            "{info:?} against {expected}"
        );
    }
}

fn nearest_vertex(shape: &Shape, p: Vec3A) -> VertexId {
    let (i, _) = shape
        .positions
        .iter()
        .enumerate()
        .min_by(|a, b| a.1.distance(p).total_cmp(&b.1.distance(p)))
        .expect("the mesh has vertices");
    VertexId(u32::try_from(i).expect("vertex ids fit in u32"))
}

// ---------------------------------------------------------------------------
// Cube: comparison with the development
// ---------------------------------------------------------------------------

const HALF: f64 = CUBE_SIDE_MM as f64 / 2.0;

/// Outward normals of the six faces of the cube.
const NORMALS: [DVec3; 6] = [
    DVec3::X,
    DVec3::NEG_X,
    DVec3::Y,
    DVec3::NEG_Y,
    DVec3::Z,
    DVec3::NEG_Z,
];

/// Whether `p` is on the square face with normal `n`.
fn on_cube_face(p: DVec3, n: DVec3) -> bool {
    (p.dot(n) - HALF).abs() < 1e-3
}

/// Lengths of the straight segments from `a` to `b` in every development of
/// the cube in which such a segment exists.
///
/// A geodesic of the cube crosses a sequence of distinct square faces. For
/// every such sequence from a face of `a` to a face of `b` the squares are
/// unfolded into the plane of the first, each rotated by a right angle about
/// the edge it shares with the one before; the segment from `a` to the image
/// of `b` is a geodesic if it crosses those edges, in that order. The
/// shortest of them is the distance on the cube. Nothing here knows about
/// the triangles.
fn cube_developments(a: DVec3, b: DVec3) -> Vec<f64> {
    /// Extends `sequence` in every way and collects the valid segments.
    fn extend(
        a: DVec3,
        b: DVec3,
        sequence: &mut Vec<usize>,
        // Maps the last face of the sequence into the plane of the first.
        (matrix, offset): (DMat3, DVec3),
        // Unfolded ends of the edges crossed so far.
        edges: &mut Vec<(DVec3, DVec3)>,
        found: &mut Vec<f64>,
    ) {
        let last = NORMALS[*sequence.last().expect("a sequence starts with a face")];
        if on_cube_face(b, last) {
            let image = matrix * b + offset;
            if crosses_in_order(a, image, edges) {
                found.push(a.distance(image));
            }
        }
        for (next, &n) in NORMALS.iter().enumerate() {
            if sequence.contains(&next) || n.dot(last).abs() > 0.5 {
                continue;
            }
            // The shared edge, and the rotation about it that lays the next
            // face in the plane of the last: it takes the direction that
            // goes into the next face (`-last`) to the one that leaves the
            // last face across the edge (`n`), and `n` to `last`.
            let along = last.cross(n);
            let e0 = (last + n - along) * HALF;
            let e1 = (last + n + along) * HALF;
            let rotation =
                DMat3::from_cols(along, n, last) * DMat3::from_cols(along, -last, n).transpose();
            let next_matrix = matrix * rotation;
            let next_offset = matrix * e0 + offset - next_matrix * e0;
            sequence.push(next);
            edges.push((matrix * e0 + offset, matrix * e1 + offset));
            extend(a, b, sequence, (next_matrix, next_offset), edges, found);
            edges.pop();
            sequence.pop();
        }
    }

    /// Whether the segment `a -> b` crosses the given segments, all in one
    /// plane, each within its ends and one after the other.
    fn crosses_in_order(a: DVec3, b: DVec3, edges: &[(DVec3, DVec3)]) -> bool {
        let d = b - a;
        let mut previous = 0.0;
        for &(e0, e1) in edges {
            let e = e1 - e0;
            // a + s d = e0 + t e, solved with cross products in the plane.
            let normal = d.cross(e);
            let denominator = normal.length_squared();
            if denominator < 1e-18 {
                return false;
            }
            let s = (e0 - a).cross(e).dot(normal) / denominator;
            let t = (e0 - a).cross(d).dot(normal) / denominator;
            if !(-1e-9..=1.0 + 1e-9).contains(&t) || s < previous - 1e-9 || s > 1.0 + 1e-9 {
                return false;
            }
            previous = s;
        }
        true
    }

    let mut found = Vec::new();
    for (first, &n) in NORMALS.iter().enumerate() {
        if on_cube_face(a, n) {
            let mut sequence = vec![first];
            let identity = (DMat3::IDENTITY, DVec3::ZERO);
            extend(a, b, &mut sequence, identity, &mut Vec::new(), &mut found);
        }
    }
    found
}

fn cube_distance(a: DVec3, b: DVec3) -> f64 {
    cube_developments(a, b)
        .into_iter()
        .fold(f64::INFINITY, f64::min)
}

#[test]
fn the_cube_oracle_knows_the_classic_answers() {
    let s = f64::from(CUBE_SIDE_MM);
    // Opposite corners: the diagonal of a 2 x 1 rectangle.
    let d = cube_distance(DVec3::splat(-HALF), DVec3::splat(HALF));
    assert!((d - s * 5.0_f64.sqrt()).abs() < 1e-9, "{d}");
    // Centres of opposite faces.
    let d = cube_distance(DVec3::Z * HALF, DVec3::NEG_Z * HALF);
    assert!((d - 2.0 * s).abs() < 1e-9, "{d}");
    // Same face.
    let d = cube_distance(DVec3::new(HALF, 10.0, 20.0), DVec3::new(HALF, -30.0, 5.0));
    assert!((d - 40.0_f64.hypot(15.0)).abs() < 1e-9, "{d}");
    // Adjacent faces, across their edge.
    let d = cube_distance(DVec3::new(HALF, 20.0, 10.0), DVec3::new(30.0, HALF, -25.0));
    assert!((d - 50.0_f64.hypot(35.0)).abs() < 1e-9, "{d}");
}

#[test]
fn cube_known_paths() {
    let shape = shapes::cube();
    let (topo, pos) = (&shape.topology, &shape.positions);
    let bvh = Bvh::build(topo, pos);
    let mut solver = GeodesicSolver::new(topo);
    let mut out = SurfacePath::new();
    let s = f64::from(CUBE_SIDE_MM);
    let half = CUBE_SIDE_MM / 2.0;
    let cases = [
        // Same face, across its diagonal.
        (
            Vec3A::new(half, 10.0, 20.0),
            Vec3A::new(half, -30.0, 5.0),
            40.0_f64.hypot(15.0),
        ),
        // Adjacent faces.
        (
            Vec3A::new(half, 20.0, 10.0),
            Vec3A::new(30.0, half, -25.0),
            50.0_f64.hypot(35.0),
        ),
        // Centres of opposite faces: four ways of the same length.
        (Vec3A::Z * half, Vec3A::NEG_Z * half, 2.0 * s),
        // Opposite corners: six ways.
        (Vec3A::splat(-half), Vec3A::splat(half), s * 5.0_f64.sqrt()),
        // Middles of two opposite edges of the top face: straight across it.
        (Vec3A::new(half, 0.0, half), Vec3A::new(-half, 0.0, half), s),
        // Middles of two skew edges.
        (
            Vec3A::new(half, half, 0.0),
            Vec3A::new(-half, 0.0, half),
            100.0_f64.hypot(100.0),
        ),
    ];
    for (a3, b3, expected) in cases {
        let (a, b) = (nearest(&shape, &bvh, a3), nearest(&shape, &bvh, b3));
        let info = assert_sound(&shape, &mut solver, a, b, &mut out);
        let oracle = cube_distance(a3.as_dvec3(), b3.as_dvec3());
        assert!(
            (oracle - expected).abs() < 1e-6,
            "{oracle} against {expected}"
        );
        assert!(
            (info.length_mm - expected).abs() < 1e-4,
            "{a3} -> {b3}: {} against {expected}: {:?}",
            info.length_mm,
            out.points
        );
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    /// Random points of the cube: the path is a geodesic, so its length is
    /// the length of a straight segment in some development, and never less
    /// than the shortest of them.
    #[test]
    fn cube_paths_are_straight_in_a_development(seed in any::<u64>()) {
        let shape = shapes::cube();
        let (topo, pos) = (&shape.topology, &shape.positions);
        let mut solver = GeodesicSolver::new(topo);
        let mut out = SurfacePath::new();
        let mut rng = Rng(seed);
        for _ in 0..8 {
            let (a, b) = (rng.point(topo), rng.point(topo));
            let info = assert_sound(&shape, &mut solver, a, b, &mut out);
            let a3 = out.points[0].position_f64(topo, pos);
            let b3 = out.points[out.points.len() - 1].position_f64(topo, pos);
            let developments = cube_developments(a3, b3);
            let shortest = developments.iter().copied().fold(f64::INFINITY, f64::min);
            let tol = 1e-4 + snap_allowance(&shape, &out);
            prop_assert!(info.length_mm >= shortest - tol, "{} < {shortest}", info.length_mm);
            let nearest = developments
                .iter()
                .map(|d| (d - info.length_mm).abs())
                .fold(f64::INFINITY, f64::min);
            prop_assert!(
                nearest <= tol,
                "{} is not the length of a development ({developments:?}): {:?}",
                info.length_mm,
                out.points
            );
        }
    }
}

/// How often the path found on the cube is the shortest of all the
/// developments, not just a geodesic.
///
/// Around a corner of the cube (a quarter of a turn missing) there can be a
/// straight path on each side, and the iteration does not leave the side the
/// edge path chose. With twelve triangles the edge path is a crude picture
/// of the geodesic, and still the choice is the right one for most pairs
/// (85% measured); on a mesh fine enough to look smooth the two sides of a
/// vertex give the same path. The bound guards the choice of the side
/// (`strip_along_vertex_path`) against regressions.
#[test]
fn cube_paths_are_mostly_the_shortest_ones() {
    let shape = shapes::cube();
    let (topo, pos) = (&shape.topology, &shape.positions);
    let mut solver = GeodesicSolver::new(topo);
    let mut out = SurfacePath::new();
    let mut rng = Rng(0x00C0_FFEE);
    let (mut shortest_found, total) = (0, 2000);
    for _ in 0..total {
        let (a, b) = (rng.point(topo), rng.point(topo));
        let info = solver.shortest_path(topo, pos, a, b, &mut out).unwrap();
        let a3 = out.points[0].position_f64(topo, pos);
        let b3 = out.points[out.points.len() - 1].position_f64(topo, pos);
        if info.length_mm <= cube_distance(a3, b3) + 0.05 {
            shortest_found += 1;
        }
    }
    assert!(
        shortest_found * 100 >= total * 80,
        "{shortest_found} of {total}"
    );
}

// ---------------------------------------------------------------------------
// Sphere: great circles
// ---------------------------------------------------------------------------

/// Great circle distance between the radial projections of two points.
fn arc(a: DVec3, b: DVec3) -> f64 {
    f64::from(ICOSPHERE_RADIUS_MM) * a.cross(b).length().atan2(a.dot(b))
}

/// On the fine sphere a geodesic is a great circle up to the discretisation.
///
/// The faceted sphere is inscribed in the round one: with edges of length
/// `h` its faces sag by `h² / 8R` at most, and lengths along it are shorter
/// than arcs by a fraction of the order of `(h / R)² / 24` (the chord of an
/// arc `h`). With `h / R ≈ 1 / 30` that is 5e-5; the bound used is 2e-4.
#[test]
fn fine_sphere_great_circles() {
    let shape = shapes::icosphere(shapes::ICOSPHERE_BODY_SUBDIV);
    let (topo, pos) = (&shape.topology, &shape.positions);
    let mut solver = GeodesicSolver::new(topo);
    let mut out = SurfacePath::new();
    let mut rng = Rng(0x5EED);
    let mut worst = 0.0_f64;
    let mut passes = 0;
    for _ in 0..300 {
        let (a, b) = (rng.point(topo), rng.point(topo));
        let info = assert_sound(&shape, &mut solver, a, b, &mut out);
        let a3 = out.points[0].position_f64(topo, pos);
        let b3 = out.points[out.points.len() - 1].position_f64(topo, pos);
        let expected = arc(a3, b3);
        // Near the antipode every direction is almost as short: the path
        // found is a geodesic, but which one is not determined by the round
        // sphere. Up to 150° it is the great circle.
        if expected > f64::from(ICOSPHERE_RADIUS_MM) * 150.0_f64.to_radians() {
            continue;
        }
        let error = (info.length_mm - expected).abs() / expected.max(1.0);
        worst = worst.max(error);
        assert!(
            error < 2e-4,
            "{} against {expected}: {:?} -> {:?}",
            info.length_mm,
            a,
            b
        );
        passes = passes.max(info.iterations);
        // The same line from the other end.
        let back = assert_sound(&shape, &mut solver, b, a, &mut out);
        assert!(
            (back.length_mm - info.length_mm).abs() < 0.05,
            "{} against {}",
            back.length_mm,
            info.length_mm
        );
    }
    assert!(worst > 0.0);
    assert!(passes < MAX_ITERATIONS / 4, "{passes} passes");
}

// ---------------------------------------------------------------------------
// Properties on generated shapes
// ---------------------------------------------------------------------------

/// A grid bent into waves: flat triangles, cone-like and saddle vertices, a
/// boundary. `amplitude` in mm.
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
    fn sphere_paths_are_sound_great_circles(seed in any::<u64>(), subdiv in 3_u32..12) {
        let shape = shapes::icosphere(subdiv);
        let (topo, pos) = (&shape.topology, &shape.positions);
        let mut solver = GeodesicSolver::new(topo);
        let mut out = SurfacePath::new();
        let mut rng = Rng(seed);
        // Edges are about 1.1 R / subdiv long; see `fine_sphere_great_circles`
        // for the order of the error, here with a wide margin.
        let tolerance = 0.5 / f64::from(subdiv * subdiv);
        for _ in 0..12 {
            let (a, b) = (rng.point(topo), rng.point(topo));
            let info = assert_sound(&shape, &mut solver, a, b, &mut out);
            let a3 = out.points[0].position_f64(topo, pos);
            let b3 = out.points[out.points.len() - 1].position_f64(topo, pos);
            let expected = arc(a3, b3);
            if expected < f64::from(ICOSPHERE_RADIUS_MM) * 150.0_f64.to_radians() {
                prop_assert!(
                    (info.length_mm - expected).abs() <= tolerance * expected + 1e-3,
                    "{} against {expected}",
                    info.length_mm
                );
            }
        }
    }

    #[test]
    fn torus_paths_are_sound(seed in any::<u64>(), n in 6_u32..40, m in 4_u32..24) {
        let shape = shapes::torus(n, m);
        let mut solver = GeodesicSolver::new(&shape.topology);
        let mut out = SurfacePath::new();
        let mut rng = Rng(seed);
        for _ in 0..12 {
            let (a, b) = (rng.point(&shape.topology), rng.point(&shape.topology));
            assert_sound(&shape, &mut solver, a, b, &mut out);
        }
    }

    #[test]
    fn plane_paths_are_segments(seed in any::<u64>(), nx in 1_u32..24, ny in 1_u32..24) {
        let shape = shapes::grid(nx, ny);
        let mut solver = GeodesicSolver::new(&shape.topology);
        let mut out = SurfacePath::new();
        let mut rng = Rng(seed);
        for _ in 0..12 {
            let (a, b) = (rng.point(&shape.topology), rng.point(&shape.topology));
            let info = assert_sound(&shape, &mut solver, a, b, &mut out);
            if out.points.len() > 1 {
                assert_segment(&shape, &out, &info);
            }
        }
    }

    /// Curvature of both signs and a boundary: paths bend at saddle vertices
    /// and around the border, and are still geodesics.
    #[test]
    fn wavy_surface_paths_are_sound(seed in any::<u64>(), amplitude in 0_u32..40) {
        #[allow(clippy::cast_precision_loss)]
        let shape = wavy_grid(18, 14, amplitude as f32);
        let mut solver = GeodesicSolver::new(&shape.topology);
        let mut out = SurfacePath::new();
        let mut rng = Rng(seed);
        for _ in 0..12 {
            let (a, b) = (rng.point(&shape.topology), rng.point(&shape.topology));
            assert_sound(&shape, &mut solver, a, b, &mut out);
        }
    }

    /// Whatever the positions (collapsed, folded flat, not finite) the solver
    /// does not panic, and what it returns is a valid path between the two
    /// points.
    #[test]
    fn broken_geometry_still_gives_valid_paths(seed in any::<u64>(), kind in 0_u32..5) {
        let mut shape = match seed % 3 {
            0 => shapes::icosphere(5),
            1 => shapes::torus(12, 8),
            _ => shapes::grid(9, 7),
        };
        let mut rng = Rng(seed);
        let topo = shape.topology.clone();
        let count = topo.vertex_count();
        let finite = kind != 4;
        match kind {
            // Squashed onto a plane: the two sides of a closed shape coincide.
            0 => shape.positions.iter_mut().for_each(|p| p.y = 0.0),
            // Squashed onto a line: every face has no area.
            1 => shape.positions.iter_mut().for_each(|p| *p = Vec3A::new(p.x, 0.0, 0.0)),
            // Some vertices moved onto a neighbour: needles and zero edges.
            2 => for _ in 0..count / 4 {
                let v = VertexId(rng.below(count));
                let n = topo.neighbors(v).next().unwrap();
                shape.positions[v.index()] = shape.positions[n.index()];
            },
            // Everything in one point.
            3 => shape.positions.iter_mut().for_each(|p| *p = Vec3A::splat(7.0)),
            // Some vertices without a position.
            _ => for _ in 0..count / 6 {
                let v = rng.below(count);
                shape.positions[v as usize] = Vec3A::NAN;
            },
        }
        let pos = &shape.positions;
        let mut solver = GeodesicSolver::new(&topo);
        let mut out = SurfacePath::new();
        for _ in 0..12 {
            let (a, b) = (rng.point(&topo), rng.point(&topo));
            match solver.shortest_path(&topo, pos, a, b, &mut out) {
                Ok(info) => {
                    prop_assert_eq!(out.validate(&topo), Ok(()));
                    let from = PathPoint::from_surface_point(&topo, a);
                    let to = PathPoint::from_surface_point(&topo, b);
                    prop_assert_eq!(out.points.first(), Some(&from));
                    prop_assert_eq!(out.points.last(), Some(&to));
                    let length = out.length(&topo, pos);
                    prop_assert_eq!(info.length_mm.to_bits(), length.to_bits());
                    if finite {
                        let chord = from.position_f64(&topo, pos).distance(to.position_f64(&topo, pos));
                        prop_assert!(length.is_finite());
                        prop_assert!(length >= chord - LEN_TOL_MM);
                    } else {
                        prop_assert_eq!(info.straight, info.straight && length.is_finite());
                    }
                }
                // A wall of missing positions between the two points, or an
                // end on a face without a position.
                Err(error) => {
                    prop_assert!(!finite, "{error}");
                    prop_assert_eq!(&out.points, &[]);
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Vertices the path has to go through
// ---------------------------------------------------------------------------

/// A fan of eight triangles whose rim goes up and down: the angles at the
/// centre add up to much more than 2π. Every path between two opposite sides
/// of the rim goes through the centre, with more than π on both sides.
#[test]
fn path_through_a_saddle_vertex() {
    let rim = 8_u32;
    let mut positions = vec![Vec3A::ZERO];
    for i in 0..rim {
        #[allow(clippy::cast_precision_loss)]
        let a = std::f32::consts::TAU * i as f32 / rim as f32;
        let z = if i % 2 == 0 { 6.0 } else { -6.0 };
        positions.push(Vec3A::new(10.0 * a.cos(), 10.0 * a.sin(), z));
    }
    let tris: Vec<[u32; 3]> = (0..rim).map(|i| [0, 1 + i, 1 + (i + 1) % rim]).collect();
    let shape = Shape {
        topology: Topology::from_triangles(rim + 1, &tris).unwrap(),
        positions,
    };
    let (topo, pos) = (&shape.topology, &shape.positions);
    let mut solver = GeodesicSolver::new(topo);
    let mut out = SurfacePath::new();
    let centre = PathPoint::Vertex(VertexId(0));
    let c = pos[0].as_dvec3();
    // Points of the rim edges and of the faces, on opposite sides.
    let in_face = |f: u32, u: f32, v: f32| SurfacePoint::new(FaceId(f), [u, v]).unwrap();
    let cases = [
        (in_face(0, 0.5, 0.5), in_face(4, 0.5, 0.5)),
        (in_face(0, 0.3, 0.3), in_face(4, 0.2, 0.5)),
        (in_face(1, 0.6, 0.2), in_face(5, 0.25, 0.25)),
        (in_face(7, 0.1, 0.8), in_face(3, 0.4, 0.4)),
        // Two faces apart: still more than π on the short side (150°).
        (in_face(0, 0.4, 0.4), in_face(3, 0.4, 0.4)),
    ];
    for (a, b) in cases {
        let info = assert_sound(&shape, &mut solver, a, b, &mut out);
        assert_eq!(out.points.len(), 3, "{:?}", out.points);
        assert_eq!(out.points[1], centre);
        let a3 = out.points[0].position_f64(topo, pos);
        let b3 = out.points[2].position_f64(topo, pos);
        assert!((info.length_mm - (a3.distance(c) + c.distance(b3))).abs() < LEN_TOL_MM);
    }
    // Neighbouring faces: the straight segment across the spoke.
    let info = assert_sound(
        &shape,
        &mut solver,
        in_face(0, 0.4, 0.4),
        in_face(1, 0.4, 0.4),
        &mut out,
    );
    assert_eq!(out.points.len(), 3);
    assert!(matches!(out.points[1], PathPoint::Edge { .. }));
    assert_eq!(info.iterations, 0);
}

/// A start beside a saddle vertex of the torus (vertex 39, cone angle 6.33
/// rad, a corner of the start face) on which the iteration once built a strip
/// that wrapped once around the vertex plus one face. The flip then measured
/// the wrong side and left the path bending there with 2.78 rad on its own
/// side, 204.378 mm long; with the full turn removed the path leaves the
/// vertex and is 203.867 mm. Seed 10677841705740360883 of
/// `torus_paths_are_sound`.
#[test]
fn a_strip_wrapped_around_a_vertex_is_unwound() {
    let shape = shapes::torus(13, 23);
    let mut solver = GeodesicSolver::new(&shape.topology);
    let mut out = SurfacePath::new();
    let a = SurfacePoint::new(FaceId(33), [0.032_822_49, 0.902_990_34]).unwrap();
    let b = SurfacePoint::new(FaceId(87), [0.924_091_2, 0.022_125_75]).unwrap();
    let info = assert_sound(&shape, &mut solver, a, b, &mut out);
    assert!(!out.points.contains(&PathPoint::Vertex(VertexId(39))));
    assert!(info.length_mm < 203.9, "{}", info.length_mm);
}

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

#[test]
fn points_on_separate_components_are_unreachable() {
    // Two cubes side by side in one topology.
    let cube = shapes::cube();
    let mut tris: Vec<[u32; 3]> = cube.topology.triangles().to_vec();
    tris.extend(cube.topology.triangles().iter().map(|t| t.map(|v| v + 8)));
    let mut positions = cube.positions.clone();
    positions.extend(cube.positions.iter().map(|&p| p + Vec3A::X * 300.0));
    let shape = Shape {
        topology: Topology::from_triangles(16, &tris).unwrap(),
        positions,
    };
    let (topo, pos) = (&shape.topology, &shape.positions);
    let mut solver = GeodesicSolver::new(topo);
    let mut out = SurfacePath::new();
    let here = SurfacePoint::new(FaceId(2), [0.3, 0.3]).unwrap();
    let there = SurfacePoint::new(FaceId(12 + 7), [0.3, 0.3]).unwrap();
    out.points.push(PathPoint::Vertex(VertexId(0)));
    assert_eq!(
        solver.shortest_path(topo, pos, here, there, &mut out),
        Err(GeodesicError::Unreachable)
    );
    assert_eq!(out.points, []);
    // From a vertex and from an edge too.
    let corner = SurfacePoint::at_vertex(topo, VertexId(3));
    let edge = SurfacePoint::on_halfedge(HalfEdgeId(3 * 15), 0.5);
    assert_eq!(
        solver.shortest_path(topo, pos, corner, edge, &mut out),
        Err(GeodesicError::Unreachable)
    );
    // The solver is as good as new: each cube on its own works.
    let same_side = SurfacePoint::new(FaceId(9), [0.2, 0.5]).unwrap();
    assert_sound(&shape, &mut solver, here, same_side, &mut out);
    let other_side = SurfacePoint::new(FaceId(12 + 1), [0.2, 0.5]).unwrap();
    assert_sound(&shape, &mut solver, there, other_side, &mut out);
}

#[test]
fn invalid_points_are_refused() {
    let shape = shapes::icosphere(3);
    let (topo, pos) = (&shape.topology, &shape.positions);
    let mut solver = GeodesicSolver::new(topo);
    let mut out = SurfacePath::new();
    let good = SurfacePoint::new(FaceId(3), [0.2, 0.2]).unwrap();
    let bad = [
        SurfacePoint {
            face: FaceId(topo.face_count()),
            uv: [0.2, 0.2],
        },
        SurfacePoint {
            face: FaceId(u32::MAX),
            uv: [0.2, 0.2],
        },
        SurfacePoint {
            face: FaceId(0),
            uv: [f32::NAN, 0.2],
        },
        SurfacePoint {
            face: FaceId(0),
            uv: [0.9, 0.9],
        },
        SurfacePoint {
            face: FaceId(0),
            uv: [-0.1, 0.5],
        },
        SurfacePoint {
            face: FaceId(0),
            uv: [f32::INFINITY, 0.0],
        },
    ];
    for point in bad {
        for (a, b) in [(point, good), (good, point), (point, point)] {
            assert_eq!(
                solver.shortest_path(topo, pos, a, b, &mut out),
                Err(GeodesicError::InvalidPoint),
                "{point:?}"
            );
            assert_eq!(out.points, []);
        }
    }
    // A point of a face that has no finite position.
    let mut broken = pos.clone();
    broken[topo.face_vertices(FaceId(3))[1].index()] = Vec3A::NAN;
    let elsewhere = SurfacePoint::new(FaceId(40), [0.2, 0.2]).unwrap();
    assert_eq!(
        solver.shortest_path(topo, &broken, good, elsewhere, &mut out),
        Err(GeodesicError::InvalidPoint)
    );
    // Points that are not canonical but are on the mesh are fine.
    let loose = SurfacePoint {
        face: FaceId(3),
        uv: [0.5, 0.500_05],
    };
    assert_sound(&shape, &mut solver, loose, elsewhere, &mut out);
}

/// The path is a function of the mesh and of the two points only: a solver
/// that has answered other queries gives the same bits as a new one.
#[test]
fn results_do_not_depend_on_previous_queries() {
    let shape = shapes::torus(20, 12);
    let (topo, pos) = (&shape.topology, &shape.positions);
    let mut used = GeodesicSolver::new(topo);
    let mut rng = Rng(42);
    let queries: Vec<(SurfacePoint, SurfacePoint)> = (0..40)
        .map(|_| (rng.point(topo), rng.point(topo)))
        .collect();
    let mut first = Vec::new();
    let mut out = SurfacePath::new();
    for &(a, b) in &queries {
        used.shortest_path(topo, pos, a, b, &mut out).unwrap();
        first.push(out.clone());
    }
    for (i, &(a, b)) in queries.iter().enumerate().rev() {
        let mut fresh = GeodesicSolver::new(topo);
        let mut expected = SurfacePath::new();
        let fresh_info = fresh.shortest_path(topo, pos, a, b, &mut expected).unwrap();
        let used_info = used.shortest_path(topo, pos, a, b, &mut out).unwrap();
        assert_eq!(out, expected);
        assert_eq!(out, first[i]);
        assert_eq!(used_info, fresh_info);
    }
}

/// The half circle of 180° is not measured (see `fine_sphere_great_circles`),
/// but it must still be a geodesic, found within the cap.
#[test]
fn antipodal_points_of_the_sphere() {
    let shape = shapes::icosphere(12);
    let topo = &shape.topology;
    let bvh = Bvh::build(topo, &shape.positions);
    let mut solver = GeodesicSolver::new(topo);
    let mut out = SurfacePath::new();
    let mut rng = Rng(7);
    for _ in 0..40 {
        let d = Vec3A::new(
            rng.range(-1.0, 1.0),
            rng.range(-1.0, 1.0),
            rng.range(-1.0, 1.0),
        );
        if d.length() < 0.1 {
            continue;
        }
        let d = d.normalize() * ICOSPHERE_RADIUS_MM;
        let (a, b) = (nearest(&shape, &bvh, d), nearest(&shape, &bvh, -d));
        let info = assert_sound(&shape, &mut solver, a, b, &mut out);
        let half_circle = PI * f64::from(ICOSPHERE_RADIUS_MM);
        assert!(
            (info.length_mm - half_circle).abs() < 0.02 * half_circle,
            "{info:?}"
        );
    }
}
