//! Property tests of the topology, of surface points and of surface paths.
//!
//! The half-edge invariants are asserted here from the public accessors alone
//! ([`assert_halfedge_invariants`]), independently of `check_invariants`, and
//! `from_triangles` is compared with a brute-force oracle that decides
//! manifoldness in a different way (connected vertex links instead of fans).

// Exact comparisons are the point of several tests (canonical zeros, vertex
// positions bit for bit).
#![allow(clippy::float_cmp)]

use glam::{DVec3, Vec3A};
use mou_math::closest_point_on_triangle;
use mou_math::tol::BARY_SNAP;
use mou_mesh::shapes::{self, GRID_CELL_MM, Shape};
use mou_mesh::{
    EdgeId, FaceId, HalfEdgeId, Location, PathError, PathPoint, SurfacePath, SurfacePoint,
    Topology, TopologyError, VertexId,
};
use proptest::prelude::*;
use proptest::sample::Index;
use std::collections::{BTreeMap, BTreeSet};

/// Slack, in mm, when comparing two `f32` evaluations of the same point: a
/// few dozen ulps of a coordinate at the scale of the test shapes (the ulp at
/// 400 mm is 3e-5 mm).
const POS_TOL_MM: f64 = 2e-3;

/// Slack, in mm, for geometry computed in `f64` from the `f32` positions.
const EXACT_TOL_MM: f64 = 1e-9;

/// Slack on barycentric coordinates recovered from an `f32` position.
const BARY_TOL: f64 = 1e-5;

/// Relative accuracy asked of `mou_math::closest_point_on_triangle`, which
/// works in `f32` with products of squared lengths: distances are compared
/// with this fraction of the size of the triangle.
const MATH_REL_TOL: f32 = 1e-5;

// ---------------------------------------------------------------------------
// Floats
// ---------------------------------------------------------------------------
//
// Float ranges are built from integers. The float range strategies of proptest
// 1.12 trip a debug assertion of their own sampler about once in a million
// samples (`float_samplers.rs`, "self.low - result < initial.step"), which
// would make these tests fail at random a few times in a thousand runs.

/// Uniform over the multiples of 2^-24 in `[0, 1]`, both ends included.
fn unit_f32() -> impl Strategy<Value = f32> {
    // Integers up to 2^24 are exact in f32.
    #[allow(clippy::cast_precision_loss)]
    (0_u32..=1 << 24).prop_map(|k| k as f32 / (1_u32 << 24) as f32)
}

/// A parameter along a half-edge: anywhere in `[0, 1]`, or within a few
/// thousand floats of one of the two thresholds of the snap, where the
/// rounding of `1 - s` decides which element the point is on (the multiples
/// of 2^-24 alone never get there: for them `1 - (1 - s)` is `s`).
fn halfedge_parameter() -> impl Strategy<Value = f32> {
    let near = |x: f32| {
        (-4096_i32..=4096).prop_map(move |k| f32::from_bits(x.to_bits().wrapping_add_signed(k)))
    };
    prop_oneof![
        2 => unit_f32(),
        3 => near(BARY_SNAP),
        3 => near(1.0 - BARY_SNAP),
        1 => near(0.5 * BARY_SNAP),
    ]
}

/// Uniform in `[lo, hi]`.
fn range_f32(lo: f32, hi: f32) -> impl Strategy<Value = f32> {
    unit_f32().prop_map(move |x| lo + (hi - lo) * x)
}

/// Uniform in `[lo, hi]`.
fn range_f64(lo: f64, hi: f64) -> impl Strategy<Value = f64> {
    any::<u32>().prop_map(move |k| lo + (hi - lo) * (f64::from(k) / f64::from(u32::MAX)))
}

// ---------------------------------------------------------------------------
// Shapes
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy)]
enum Kind {
    Sphere(u32),
    Torus(u32, u32),
    Grid(u32, u32),
    Cube,
}

impl Kind {
    fn build(self) -> Shape {
        match self {
            Kind::Sphere(n) => shapes::icosphere(n),
            Kind::Torus(n, m) => shapes::torus(n, m),
            Kind::Grid(nx, ny) => shapes::grid(nx, ny),
            Kind::Cube => shapes::cube(),
        }
    }

    fn euler(self) -> i32 {
        match self {
            Kind::Sphere(_) | Kind::Cube => 2,
            Kind::Torus(..) => 0,
            Kind::Grid(..) => 1,
        }
    }

    fn boundary_loops(self) -> u32 {
        u32::from(matches!(self, Kind::Grid(..)))
    }
}

fn kind() -> impl Strategy<Value = Kind> {
    prop_oneof![
        (1_u32..=6).prop_map(Kind::Sphere),
        (3_u32..=9, 3_u32..=9).prop_map(|(n, m)| Kind::Torus(n, m)),
        (1_u32..=8, 1_u32..=8).prop_map(|(nx, ny)| Kind::Grid(nx, ny)),
        Just(Kind::Cube),
    ]
}

fn closed_kind() -> impl Strategy<Value = Kind> {
    prop_oneof![
        (1_u32..=4).prop_map(Kind::Sphere),
        (3_u32..=6, 3_u32..=6).prop_map(|(n, m)| Kind::Torus(n, m)),
        Just(Kind::Cube),
    ]
}

fn triangles(topo: &Topology) -> Vec<[u32; 3]> {
    topo.triangles().to_vec()
}

fn faces(topo: &Topology) -> impl Iterator<Item = FaceId> {
    (0..topo.face_count()).map(FaceId)
}

fn vertices(topo: &Topology) -> impl Iterator<Item = VertexId> {
    (0..topo.vertex_count()).map(VertexId)
}

fn halfedges(topo: &Topology) -> impl Iterator<Item = HalfEdgeId> {
    (0..topo.halfedge_count()).map(HalfEdgeId)
}

// ---------------------------------------------------------------------------
// Half-edge invariants, from the public accessors alone
// ---------------------------------------------------------------------------

// One list of invariants, read top to bottom.
#[allow(clippy::too_many_lines)]
fn assert_halfedge_invariants(topo: &Topology) -> Result<(), TestCaseError> {
    prop_assert_eq!(topo.check_invariants(), Ok(()));
    prop_assert_eq!(topo.halfedge_count(), topo.face_count() * 3);

    // Faces are cycles of three half-edges; twins are an involution that
    // reverses the direction and changes face.
    let mut boundary_halfedges = 0_u32;
    let mut boundary_from = BTreeMap::new();
    for h in halfedges(topo) {
        let (n1, n2, n3) = {
            let n1 = topo.next(h);
            let n2 = topo.next(n1);
            (n1, n2, topo.next(n2))
        };
        prop_assert_eq!(n3, h);
        prop_assert!(n1 != h && n2 != h && n1 != n2);
        prop_assert_eq!(topo.prev(h), n2);
        prop_assert_eq!(topo.prev(n1), h);
        prop_assert_eq!(topo.face_of(n1), topo.face_of(h));
        prop_assert_eq!(topo.dest(h), topo.origin(n1));
        prop_assert_ne!(topo.dest(h), topo.origin(h));
        prop_assert_eq!(topo.halfedge(topo.face_of(h), h.corner()), h);
        prop_assert_eq!(
            topo.face_vertices(topo.face_of(h))[usize::from(h.corner())],
            topo.origin(h)
        );
        prop_assert_eq!(
            topo.corner_of(topo.face_of(h), topo.origin(h)),
            Some(h.corner())
        );

        let edge = topo.edge(h);
        if let Some(t) = topo.twin(h) {
            prop_assert_eq!(topo.twin(t), Some(h), "twin of twin");
            prop_assert_ne!(t, h);
            prop_assert_ne!(topo.face_of(t), topo.face_of(h));
            prop_assert_eq!(topo.origin(t), topo.dest(h));
            prop_assert_eq!(topo.dest(t), topo.origin(h));
            prop_assert_eq!(topo.edge(t), edge);
            prop_assert_eq!(edge.0, h.0.min(t.0));
        } else {
            boundary_halfedges += 1;
            prop_assert_eq!(edge.0, h.0);
            // At most one boundary half-edge leaves a manifold vertex.
            prop_assert!(boundary_from.insert(topo.origin(h), h).is_none());
        }
        let [a, b] = topo.edge_vertices(edge);
        let ends = (topo.origin(h), topo.dest(h));
        prop_assert!(ends == (a, b) || ends == (b, a));
        prop_assert_eq!((a, b) == ends, edge.halfedge() == h);
    }

    // Edges.
    let edges: Vec<EdgeId> = topo.edges().collect();
    prop_assert_eq!(edges.len(), topo.edge_count() as usize);
    prop_assert!(edges.windows(2).all(|w| w[0] < w[1]));
    for &e in &edges {
        prop_assert_eq!(topo.edge(e.halfedge()), e);
    }
    prop_assert_eq!(
        topo.edge_count() * 2,
        topo.halfedge_count() + boundary_halfedges
    );
    prop_assert_eq!(
        i64::from(topo.euler_characteristic()),
        i64::from(topo.vertex_count()) - i64::from(topo.edge_count())
            + i64::from(topo.face_count())
    );

    // The fan around every vertex: closed, or from boundary to boundary.
    let mut corners = vec![0_usize; topo.vertex_count() as usize];
    for h in halfedges(topo) {
        corners[topo.origin(h).index()] += 1;
    }
    let mut degree_sum = 0;
    for v in vertices(topo) {
        let fan: Vec<HalfEdgeId> = topo.outgoing(v).collect();
        prop_assert_eq!(fan.len(), corners[v.index()], "fan of {:?}", v);
        prop_assert!(!fan.is_empty());
        prop_assert_eq!(fan[0], topo.vertex_halfedge(v));
        prop_assert_eq!(fan.iter().collect::<BTreeSet<_>>().len(), fan.len());
        for (i, &h) in fan.iter().enumerate() {
            prop_assert_eq!(topo.origin(h), v);
            // Counter-clockwise: the next face is across the incoming half-edge.
            let across = topo.twin(topo.prev(h));
            if i + 1 < fan.len() {
                prop_assert_eq!(across, Some(fan[i + 1]));
            } else if topo.is_boundary_vertex(v) {
                prop_assert_eq!(across, None, "open fan ends on the boundary");
            } else {
                prop_assert_eq!(across, Some(fan[0]), "closed fan returns to its start");
            }
            // Only the first half-edge of an open fan is on the boundary.
            let starts_open_fan = i == 0 && topo.is_boundary_vertex(v);
            prop_assert_eq!(topo.twin(h).is_none(), starts_open_fan);
        }
        prop_assert_eq!(topo.is_boundary_vertex(v), boundary_from.contains_key(&v));

        let around: Vec<VertexId> = topo.neighbors(v).collect();
        let open = usize::from(topo.is_boundary_vertex(v));
        prop_assert_eq!(around.len(), fan.len() + open);
        for (i, &h) in fan.iter().enumerate() {
            prop_assert_eq!(around[i], topo.dest(h));
        }
        if open == 1 {
            let last = fan[fan.len() - 1];
            prop_assert_eq!(around[fan.len()], topo.origin(topo.prev(last)));
        }
        prop_assert_eq!(around.iter().collect::<BTreeSet<_>>().len(), around.len());
        prop_assert!(!around.contains(&v));
        degree_sum += around.len();
    }
    prop_assert_eq!(degree_sum, 2 * topo.edge_count() as usize);

    // Boundary loops, recounted by following the boundary from vertex to vertex.
    let mut seen = BTreeSet::new();
    let mut loops = 0;
    for &start in boundary_from.values() {
        if seen.contains(&start) {
            continue;
        }
        loops += 1;
        let mut h = start;
        while seen.insert(h) {
            h = *boundary_from
                .get(&topo.dest(h))
                .expect("the boundary continues");
        }
        prop_assert_eq!(h, start, "a boundary loop closes where it started");
    }
    prop_assert_eq!(seen.len(), boundary_halfedges as usize);
    prop_assert_eq!(topo.boundary_loops(), loops);
    Ok(())
}

// ---------------------------------------------------------------------------
// Brute-force oracle for `from_triangles`
// ---------------------------------------------------------------------------

/// Decides whether the triangles are an oriented manifold, reporting the same
/// first error as `from_triangles`, with maps and a flood fill of each vertex
/// link instead of sorting and fans.
fn oracle(vertex_count: u32, tris: &[[u32; 3]]) -> Result<(), TopologyError> {
    for (f, tri) in tris.iter().enumerate() {
        let face = FaceId(u32::try_from(f).expect("few faces"));
        if let Some(&v) = tri.iter().find(|&&v| v >= vertex_count) {
            return Err(TopologyError::IndexOutOfRange {
                face,
                vertex: VertexId(v),
            });
        }
        if tri[0] == tri[1] || tri[1] == tri[2] || tri[2] == tri[0] {
            return Err(TopologyError::DegenerateFace { face });
        }
    }

    // Directed traversals of every undirected edge, with their faces.
    let mut by_pair: BTreeMap<(u32, u32), Vec<(u32, usize)>> = BTreeMap::new();
    for (f, tri) in tris.iter().enumerate() {
        for c in 0..3 {
            let (a, b) = (tri[c], tri[(c + 1) % 3]);
            by_pair
                .entry((a.min(b), a.max(b)))
                .or_default()
                .push((a, f));
        }
    }
    for (&(a, b), uses) in &by_pair {
        let (a, b) = (VertexId(a), VertexId(b));
        if uses.len() > 2 {
            return Err(TopologyError::NonManifoldEdge { a, b });
        }
        if uses.len() == 2 && uses[0].0 == uses[1].0 {
            return Err(TopologyError::InconsistentOrientation { a, b });
        }
    }

    // A vertex is manifold when the faces around it are connected through the
    // edges that contain it.
    for v in 0..vertex_count {
        let around: Vec<usize> = (0..tris.len()).filter(|&f| tris[f].contains(&v)).collect();
        let Some(&first) = around.first() else {
            return Err(TopologyError::IsolatedVertex {
                vertex: VertexId(v),
            });
        };
        let mut reached = BTreeSet::from([first]);
        let mut stack = vec![first];
        while let Some(f) = stack.pop() {
            for &w in tris[f].iter().filter(|&&w| w != v) {
                for &(_, g) in &by_pair[&(v.min(w), v.max(w))] {
                    if reached.insert(g) {
                        stack.push(g);
                    }
                }
            }
        }
        if reached.len() != around.len() {
            return Err(TopologyError::NonManifoldVertex {
                vertex: VertexId(v),
            });
        }
    }
    Ok(())
}

/// Builds the topology and checks the outcome against the oracle; when it is
/// valid, checks every invariant too.
fn build_checked(vertex_count: u32, tris: &[[u32; 3]]) -> Result<Option<Topology>, TestCaseError> {
    let built = Topology::from_triangles(vertex_count, tris);
    prop_assert_eq!(
        built.as_ref().map(|_| ()).map_err(|e| *e),
        oracle(vertex_count, tris)
    );
    match built {
        Ok(topo) => {
            prop_assert_eq!(topo.vertex_count(), vertex_count);
            prop_assert_eq!(triangles(&topo), tris);
            assert_halfedge_invariants(&topo)?;
            Ok(Some(topo))
        }
        Err(_) => Ok(None),
    }
}

/// Connected components of the faces, joined across shared edges.
fn face_components(topo: &Topology) -> u32 {
    let mut seen = vec![false; topo.face_count() as usize];
    let mut components = 0;
    for start in faces(topo) {
        if seen[start.index()] {
            continue;
        }
        components += 1;
        seen[start.index()] = true;
        let mut stack = vec![start];
        while let Some(f) = stack.pop() {
            for corner in 0..3 {
                if let Some(t) = topo.twin(topo.halfedge(f, corner)) {
                    let g = topo.face_of(t);
                    if !std::mem::replace(&mut seen[g.index()], true) {
                        stack.push(g);
                    }
                }
            }
        }
    }
    components
}

/// Sorted neighbours of every vertex: the connectivity without the orientation.
fn adjacency(topo: &Topology) -> Vec<Vec<VertexId>> {
    vertices(topo)
        .map(|v| {
            let mut around: Vec<_> = topo.neighbors(v).collect();
            around.sort_unstable();
            around
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Topology
// ---------------------------------------------------------------------------

proptest! {
    #[test]
    fn shapes_satisfy_the_halfedge_invariants(kind in kind()) {
        let shape = kind.build();
        let topo = &shape.topology;
        assert_halfedge_invariants(topo)?;
        prop_assert_eq!(topo.euler_characteristic(), kind.euler());
        prop_assert_eq!(topo.boundary_loops(), kind.boundary_loops());
        prop_assert_eq!(face_components(topo), 1);
        prop_assert_eq!(oracle(topo.vertex_count(), &triangles(topo)), Ok(()));
        if kind.boundary_loops() == 0 {
            prop_assert_eq!(topo.edge_count() * 2, topo.face_count() * 3);
            prop_assert!(vertices(topo).all(|v| !topo.is_boundary_vertex(v)));
        }
    }

    /// The order of the faces and the corner each face starts from do not
    /// matter: same surface, same counts, same neighbours.
    #[test]
    fn permuted_triangles_give_the_same_surface(
        (kind, tris, turns) in kind().prop_flat_map(|kind| {
            let tris = triangles(&kind.build().topology);
            let n = tris.len();
            (Just(kind), Just(tris).prop_shuffle(), prop::collection::vec(0_usize..3, n))
        })
    ) {
        let original = kind.build().topology;
        let tris: Vec<[u32; 3]> = tris
            .iter()
            .zip(&turns)
            .map(|(t, &k)| [t[k], t[(k + 1) % 3], t[(k + 2) % 3]])
            .collect();
        let topo = build_checked(original.vertex_count(), &tris)?.expect("still valid");
        prop_assert_eq!(topo.edge_count(), original.edge_count());
        prop_assert_eq!(topo.euler_characteristic(), kind.euler());
        prop_assert_eq!(topo.boundary_loops(), kind.boundary_loops());
        prop_assert_eq!(adjacency(&topo), adjacency(&original));
    }

    /// Reversing every face gives the mirrored surface, which is as valid;
    /// the fans turn the other way.
    #[test]
    fn reversing_every_face_is_valid(kind in kind()) {
        let original = kind.build().topology;
        let tris: Vec<[u32; 3]> =
            triangles(&original).iter().map(|t| [t[0], t[2], t[1]]).collect();
        let topo = build_checked(original.vertex_count(), &tris)?.expect("still valid");
        prop_assert_eq!(topo.euler_characteristic(), kind.euler());
        prop_assert_eq!(topo.boundary_loops(), kind.boundary_loops());
        prop_assert_eq!(adjacency(&topo), adjacency(&original));
        for v in vertices(&topo) {
            let mut mirrored: Vec<_> = topo.neighbors(v).collect();
            mirrored.reverse();
            let around: Vec<_> = original.neighbors(v).collect();
            if original.is_boundary_vertex(v) {
                prop_assert_eq!(mirrored, around);
            } else {
                // Closed fans start anywhere: compare up to a rotation.
                let k = mirrored.iter().position(|&w| w == around[0]).expect("same ring");
                mirrored.rotate_left(k);
                prop_assert_eq!(mirrored, around);
            }
        }
    }

    /// Reversing some faces but not all of a connected surface must leave an
    /// edge traversed twice in the same direction.
    #[test]
    fn reversing_some_faces_is_an_orientation_error(
        (kind, flips) in kind().prop_flat_map(|kind| {
            let n = kind.build().topology.face_count() as usize;
            (Just(kind), prop::collection::vec(any::<bool>(), n))
        })
    ) {
        prop_assume!(flips.contains(&true) && flips.contains(&false));
        let original = kind.build().topology;
        let tris: Vec<[u32; 3]> = triangles(&original)
            .iter()
            .zip(&flips)
            .map(|(t, &flip)| if flip { [t[0], t[2], t[1]] } else { *t })
            .collect();
        let built = Topology::from_triangles(original.vertex_count(), &tris);
        prop_assert!(
            matches!(built, Err(TopologyError::InconsistentOrientation { .. })),
            "{:?}", built.err()
        );
        prop_assert!(build_checked(original.vertex_count(), &tris)?.is_none());
    }

    /// A third face on an interior edge.
    #[test]
    fn third_face_on_an_edge_is_a_nonmanifold_edge(
        kind in kind(), pick in any::<Index>(), reversed in any::<bool>(),
    ) {
        let topo = kind.build().topology;
        let interior: Vec<_> = halfedges(&topo).filter(|&h| topo.twin(h).is_some()).collect();
        let h = interior[pick.index(interior.len())];
        let (a, b) = (topo.origin(h).0, topo.dest(h).0);
        let apex = topo.vertex_count();
        let mut tris = triangles(&topo);
        tris.push(if reversed { [b, a, apex] } else { [a, b, apex] });
        let expected = TopologyError::NonManifoldEdge {
            a: VertexId(a.min(b)),
            b: VertexId(a.max(b)),
        };
        prop_assert_eq!(Topology::from_triangles(apex + 1, &tris).err(), Some(expected));
        prop_assert!(build_checked(apex + 1, &tris)?.is_none());
    }

    /// A second face on a boundary edge: valid if it traverses the edge the
    /// other way (the surface grows), an orientation error otherwise.
    #[test]
    fn second_face_on_a_boundary_edge(
        nx in 1_u32..=6, ny in 1_u32..=6, pick in any::<Index>(), same_direction in any::<bool>(),
    ) {
        let topo = shapes::grid(nx, ny).topology;
        let boundary: Vec<_> = halfedges(&topo).filter(|&h| topo.twin(h).is_none()).collect();
        let h = boundary[pick.index(boundary.len())];
        let (a, b) = (topo.origin(h).0, topo.dest(h).0);
        let apex = topo.vertex_count();
        let mut tris = triangles(&topo);
        tris.push(if same_direction { [a, b, apex] } else { [b, a, apex] });
        let built = build_checked(apex + 1, &tris)?;
        if same_direction {
            let expected = TopologyError::InconsistentOrientation {
                a: VertexId(a.min(b)),
                b: VertexId(a.max(b)),
            };
            prop_assert_eq!(Topology::from_triangles(apex + 1, &tris).err(), Some(expected));
        } else {
            let grown = built.expect("valid");
            prop_assert_eq!(grown.euler_characteristic(), 1);
            prop_assert_eq!(grown.boundary_loops(), 1);
            prop_assert_eq!(grown.edge_count(), topo.edge_count() + 2);
        }
    }

    /// Two surfaces glued at one vertex: a butterfly.
    #[test]
    fn surfaces_glued_at_a_vertex_are_a_nonmanifold_vertex(
        first in kind(), second in kind(), i in any::<Index>(), j in any::<Index>(),
    ) {
        let (first, second) = (first.build().topology, second.build().topology);
        let shared = u32::try_from(i.index(first.vertex_count() as usize)).expect("small");
        let glued = u32::try_from(j.index(second.vertex_count() as usize)).expect("small");
        // Vertices of the second surface follow those of the first, except the
        // glued one, which becomes `shared`.
        let renumber = |v: u32| match v.cmp(&glued) {
            std::cmp::Ordering::Less => first.vertex_count() + v,
            std::cmp::Ordering::Equal => shared,
            std::cmp::Ordering::Greater => first.vertex_count() + v - 1,
        };
        let mut tris = triangles(&first);
        tris.extend(triangles(&second).iter().map(|t| t.map(renumber)));
        let vertex_count = first.vertex_count() + second.vertex_count() - 1;
        let expected = TopologyError::NonManifoldVertex { vertex: VertexId(shared) };
        prop_assert_eq!(Topology::from_triangles(vertex_count, &tris).err(), Some(expected));
        prop_assert!(build_checked(vertex_count, &tris)?.is_none());
    }

    /// Small random triangle soups: whatever comes in, the outcome is the
    /// oracle's, and nothing panics.
    #[test]
    fn random_soups_match_the_oracle(
        (vertex_count, tris) in (1_u32..=7).prop_flat_map(|n| {
            // One index past the end now and then.
            (Just(n), prop::collection::vec(prop::array::uniform3(0..=n), 0..=10))
        })
    ) {
        build_checked(vertex_count, &tris)?;
    }

    /// A valid shape with a few faces removed, duplicated, reversed or rewired:
    /// mostly invalid, sometimes a valid surface with holes.
    #[test]
    fn damaged_shapes_match_the_oracle(
        kind in prop_oneof![
            (1_u32..=2).prop_map(Kind::Sphere),
            (3_u32..=4, 3_u32..=4).prop_map(|(n, m)| Kind::Torus(n, m)),
            (1_u32..=3, 1_u32..=3).prop_map(|(nx, ny)| Kind::Grid(nx, ny)),
            Just(Kind::Cube),
        ],
        edits in prop::collection::vec((0_u8..4, any::<Index>(), any::<Index>(), 0_usize..3), 1..4),
    ) {
        let topo = kind.build().topology;
        let mut tris = triangles(&topo);
        for (op, face, vertex, corner) in edits {
            if tris.is_empty() {
                break;
            }
            let f = face.index(tris.len());
            match op {
                0 => { tris.swap_remove(f); }
                1 => tris.push(tris[f]),
                2 => tris[f].swap(1, 2),
                _ => {
                    let v = vertex.index(topo.vertex_count() as usize);
                    tris[f][corner] = u32::try_from(v).expect("small");
                }
            }
        }
        build_checked(topo.vertex_count(), &tris)?;
    }

    /// Faces removed from a sphere: when what is left is a manifold, each of
    /// its connected components is a sphere with holes, so in total
    /// `V - E + F = 2 * components - boundary loops`.
    #[test]
    fn sphere_with_holes_has_the_expected_euler_characteristic(
        (n, keep) in (1_u32..=4).prop_flat_map(|n| {
            let faces = (20 * n * n) as usize;
            (Just(n), prop::collection::vec(prop::bool::weighted(0.9), faces))
        })
    ) {
        let sphere = shapes::icosphere(n).topology;
        // Keep the chosen faces and renumber the vertices they still use.
        let mut renumbered = BTreeMap::new();
        let tris: Vec<[u32; 3]> = triangles(&sphere)
            .iter()
            .zip(&keep)
            .filter(|&(_, &keep)| keep)
            .map(|(t, _)| t.map(|v| {
                let next = u32::try_from(renumbered.len()).expect("small");
                *renumbered.entry(v).or_insert(next)
            }))
            .collect();
        let vertex_count = u32::try_from(renumbered.len()).expect("small");
        if let Some(topo) = build_checked(vertex_count, &tris)? {
            let expected = 2 * i64::from(face_components(&topo)) - i64::from(topo.boundary_loops());
            prop_assert_eq!(i64::from(topo.euler_characteristic()), expected);
        } else {
            // Removing faces can only pinch the surface at a vertex.
            let error = Topology::from_triangles(vertex_count, &tris).err();
            prop_assert!(
                matches!(error, Some(TopologyError::NonManifoldVertex { .. })),
                "{:?}", error
            );
        }
    }
}

#[test]
fn explicit_defects_give_the_right_error() {
    let build = |n, tris: &[[u32; 3]]| Topology::from_triangles(n, tris).err();
    let (v, f) = (VertexId, FaceId);

    assert_eq!(
        build(3, &[[0, 1, 3]]),
        Some(TopologyError::IndexOutOfRange {
            face: f(0),
            vertex: v(3)
        })
    );
    assert_eq!(
        build(3, &[[0, 1, 2], [0, u32::MAX, 1]]),
        Some(TopologyError::IndexOutOfRange {
            face: f(1),
            vertex: v(u32::MAX)
        })
    );
    assert_eq!(
        build(0, &[[0, 0, 0]]),
        Some(TopologyError::IndexOutOfRange {
            face: f(0),
            vertex: v(0)
        })
    );
    for degenerate in [[0, 0, 1], [0, 1, 1], [1, 0, 1], [2, 2, 2]] {
        assert_eq!(
            build(3, &[[0, 1, 2], degenerate]),
            Some(TopologyError::DegenerateFace { face: f(1) })
        );
    }
    // Faces are checked before edges and vertices, whatever else is wrong.
    assert_eq!(
        build(9, &[[0, 1, 2], [0, 1, 2], [3, 3, 3]]),
        Some(TopologyError::DegenerateFace { face: f(2) })
    );

    // Three faces around the edge 0-1 (a "book" with three pages).
    assert_eq!(
        build(5, &[[0, 1, 2], [1, 0, 3], [0, 1, 4]]),
        Some(TopologyError::NonManifoldEdge { a: v(0), b: v(1) })
    );
    // The same face twice, and two faces that disagree on the shared edge.
    assert_eq!(
        build(3, &[[0, 1, 2], [0, 1, 2]]),
        Some(TopologyError::InconsistentOrientation { a: v(0), b: v(1) })
    );
    assert_eq!(
        build(4, &[[0, 1, 2], [1, 2, 3]]),
        Some(TopologyError::InconsistentOrientation { a: v(1), b: v(2) })
    );

    // Bow tie: two triangles that share only vertex 2.
    assert_eq!(
        build(5, &[[0, 1, 2], [2, 3, 4]]),
        Some(TopologyError::NonManifoldVertex { vertex: v(2) })
    );
    // Two tetrahedra that share only vertex 0: closed fans, no boundary.
    let tetrahedron = |a, b, c, d| [[a, c, b], [a, b, d], [b, c, d], [c, a, d]];
    let mut tris = tetrahedron(0, 1, 2, 3).to_vec();
    tris.extend(tetrahedron(0, 4, 5, 6));
    assert_eq!(
        build(7, &tris),
        Some(TopologyError::NonManifoldVertex { vertex: v(0) })
    );
    // A closed fan and an open one at the same vertex.
    let mut tris = tetrahedron(0, 1, 2, 3).to_vec();
    tris.push([0, 4, 5]);
    assert_eq!(
        build(6, &tris),
        Some(TopologyError::NonManifoldVertex { vertex: v(0) })
    );

    assert_eq!(
        build(4, &[[0, 1, 2]]),
        Some(TopologyError::IsolatedVertex { vertex: v(3) })
    );
    assert_eq!(
        build(2, &[]),
        Some(TopologyError::IsolatedVertex { vertex: v(0) })
    );
}

/// Two triangles with the same three vertices and opposite orientations: a
/// closed surface (a flat "pillow"), degenerate in space but a valid sphere.
#[test]
fn two_faced_pillow_is_a_sphere() {
    let topo = Topology::from_triangles(3, &[[0, 1, 2], [0, 2, 1]]).expect("valid");
    assert_eq!(topo.euler_characteristic(), 2);
    assert_eq!(topo.boundary_loops(), 0);
    assert_eq!(topo.check_invariants(), Ok(()));
    assert_eq!(topo.outgoing(VertexId(0)).count(), 2);
}

/// A tube: a strip of quads closed on itself, with two boundary loops.
#[test]
fn tube_has_two_boundary_loops() {
    for n in 3_u32..12 {
        let mut tris = Vec::new();
        for i in 0..n {
            let (a, b) = (i, (i + 1) % n);
            tris.push([a, b, n + b]);
            tris.push([a, n + b, n + a]);
        }
        let topo = Topology::from_triangles(2 * n, &tris).expect("valid");
        assert_eq!(topo.boundary_loops(), 2);
        assert_eq!(topo.euler_characteristic(), 0);
        assert!(vertices(&topo).all(|v| topo.is_boundary_vertex(v)));
        assert_eq!(topo.check_invariants(), Ok(()));
    }
}

// ---------------------------------------------------------------------------
// Surface points
// ---------------------------------------------------------------------------

/// Coordinates anywhere, including far outside the triangle and not finite.
fn any_coordinate() -> impl Strategy<Value = f32> {
    prop_oneof![
        4 => range_f32(-0.25, 1.25),
        2 => range_f32(-3.0, 3.0).prop_map(|k| k * BARY_SNAP),
        2 => range_f32(-3.0, 3.0).prop_map(|k| 1.0 - k * BARY_SNAP),
        1 => any::<f32>(),
        1 => prop_oneof![
            Just(f32::NAN), Just(f32::INFINITY), Just(f32::NEG_INFINITY),
            Just(0.0), Just(-0.0), Just(1.0), Just(BARY_SNAP),
        ],
    ]
}

/// Coordinates that `SurfacePoint::new` accepts, with vertices, sides and
/// their neighbourhoods (inside and just outside) well represented.
fn valid_uv() -> impl Strategy<Value = [f32; 2]> {
    // Distance from a side in barycentric terms: slightly outside to just inside.
    let near = || range_f32(-0.4, 2.0).prop_map(|k| k * BARY_SNAP);
    let along = || range_f32(0.0, 0.99);
    prop_oneof![
        3 => (unit_f32(), unit_f32())
            .prop_map(|(a, b)| if a + b > 1.0 { [1.0 - a, 1.0 - b] } else { [a, b] }),
        1 => (along(), near()).prop_map(|(u, d)| [u, d]),
        1 => (along(), near()).prop_map(|(v, d)| [d, v]),
        1 => (along(), near()).prop_map(|(u, d)| [u, 1.0 - u - d]),
        1 => (near(), near()).prop_map(|(d1, d2)| [d1, d2]),
        1 => (near(), near()).prop_map(|(d1, d2)| [1.0 - d1 - d2, d2]),
        1 => (near(), near()).prop_map(|(d1, d2)| [d2, 1.0 - d1 - d2]),
        1 => prop_oneof![Just([0.0, 0.0]), Just([1.0, 0.0]), Just([0.0, 1.0]), Just([0.5, 0.5])],
    ]
}

fn same_bits(a: SurfacePoint, b: SurfacePoint) -> bool {
    a.face == b.face && a.uv.map(f32::to_bits) == b.uv.map(f32::to_bits)
}

/// Distance of `p` from the plane of the triangle `tri` and barycentric
/// coordinates of its projection on that plane, in `f64`.
///
/// With `n = e1 x e2`, the coordinates of `d = p - a` in the basis `e1, e2` are
/// `(d x e2) . n / |n|²` and `(e1 x d) . n / |n|²` (Cramer's rule in the plane).
#[allow(clippy::many_single_char_names)]
fn project_on_triangle(p: DVec3, tri: [Vec3A; 3]) -> (f64, [f64; 3]) {
    let [a, b, c] = tri.map(Vec3A::as_dvec3);
    let (e1, e2, d) = (b - a, c - a, p - a);
    let n = e1.cross(e2);
    let nn = n.length_squared();
    let w1 = d.cross(e2).dot(n) / nn;
    let w2 = e1.cross(d).dot(n) / nn;
    (d.dot(n).abs() / nn.sqrt(), [1.0 - w1 - w2, w1, w2])
}

/// Whether `p` is a point of the triangle, within `tol` mm.
fn is_on_triangle(p: DVec3, tri: [Vec3A; 3], tol: f64) -> bool {
    let (distance, w) = project_on_triangle(p, tri);
    // A coordinate of -x is x times a height of the triangle outside it; the
    // shapes have heights below 1000 mm.
    distance <= tol && w.iter().all(|&x| x >= -tol * 1e-3)
}

proptest! {
    #[test]
    fn canonical_is_idempotent_and_explicit(
        face in any::<u32>(), u in any_coordinate(), v in any_coordinate(),
    ) {
        let point = SurfacePoint { face: FaceId(face), uv: [u, v] };
        let canonical = point.canonical();
        prop_assert!(same_bits(canonical.canonical(), canonical), "{:?}", canonical);
        prop_assert!(canonical.is_canonical());
        prop_assert_eq!(canonical.face, point.face);

        // Each coordinate is exactly zero or at least the snap distance, and
        // together they are a point of the triangle.
        let w = canonical.barycentric();
        for x in w {
            prop_assert!(x == 0.0 || (BARY_SNAP..=1.0).contains(&x), "{:?}", w);
            prop_assert!(x.is_sign_positive(), "{:?}", w);
        }
        prop_assert!((w[0] + w[1] + w[2] - 1.0).abs() <= 4.0 * f32::EPSILON, "{:?}", w);
        prop_assert!(same_bits(
            SurfacePoint::new(point.face, canonical.uv).expect("canonical points are valid"),
            canonical
        ));

        // `new` accepts exactly the points within the snap distance of the
        // triangle, and returns them canonical.
        let inside = u >= -BARY_SNAP && v >= -BARY_SNAP && u + v <= 1.0 + BARY_SNAP;
        match SurfacePoint::new(point.face, point.uv) {
            Some(made) => {
                prop_assert!(inside);
                prop_assert!(same_bits(made, canonical));
            }
            None => prop_assert!(!inside),
        }
    }

    #[test]
    fn canonical_moves_a_valid_point_by_less_than_the_snap(uv in valid_uv()) {
        let point = SurfacePoint { face: FaceId(7), uv };
        let canonical = SurfacePoint::new(point.face, uv).expect("valid");
        let (before, after) = (point.barycentric(), canonical.barycentric());
        for k in 0..3 {
            prop_assert!(
                (before[k] - after[k]).abs() < 4.0 * BARY_SNAP,
                "{:?} -> {:?}", before, after
            );
        }
        // Well inside, nothing moves.
        if before.iter().all(|&x| x >= BARY_SNAP) {
            prop_assert!(same_bits(point, canonical));
            prop_assert!(point.is_canonical());
        }
    }

    /// `location` names the right element of the mesh and `position` agrees
    /// with it, from whichever face the point is seen.
    #[test]
    fn position_is_consistent_with_location(
        kind in kind(), face in any::<Index>(), uv in valid_uv(),
    ) {
        let Shape { topology: topo, positions: pos } = kind.build();
        let face = FaceId(u32::try_from(face.index(topo.face_count() as usize)).expect("small"));
        let point = SurfacePoint::new(face, uv).expect("valid");
        prop_assert!(point.is_on(&topo));
        let p = point.position(&topo, &pos);
        let tri = topo.face_positions(face, &pos).expect("face exists");
        let corners = topo.face_vertices(face);

        // The position is the point of the triangle with these coordinates...
        let stored = point.barycentric();
        let (distance, w) = project_on_triangle(p.as_dvec3(), tri);
        prop_assert!(distance <= POS_TOL_MM, "{} mm off the face", distance);
        for k in 0..3 {
            prop_assert!((w[k] - f64::from(stored[k])).abs() <= BARY_TOL, "{:?} vs {:?}", w, stored);
        }
        // ... in the convention of mou-math: uv = [wb, wc].
        let size = (tri[1] - tri[0]).length().max((tri[2] - tri[0]).length());
        let (closest, w) = closest_point_on_triangle(p, tri[0], tri[1], tri[2]);
        prop_assert!(closest.distance(p) <= MATH_REL_TOL * size);
        for k in 0..3 {
            prop_assert!((w[k] - stored[k]).abs() <= 100.0 * MATH_REL_TOL, "{:?} vs {:?}", w, stored);
        }

        let path_point = PathPoint::from_surface_point(&topo, point);
        let q = path_point.position_f64(&topo, &pos);
        prop_assert!(q.distance(p.as_dvec3()) <= POS_TOL_MM);
        prop_assert_eq!(path_point.position(&topo, &pos), q.as_vec3a());

        match point.location(&topo) {
            Location::Vertex(v) => {
                prop_assert!(corners.contains(&v));
                prop_assert_eq!(p, pos[v.index()], "a vertex point is the vertex, bit for bit");
                prop_assert_eq!(path_point, PathPoint::Vertex(v));
                // Seen from every face around the vertex.
                for h in topo.outgoing(v) {
                    let seen = path_point.on_face(&topo, topo.face_of(h)).expect("on the fan");
                    prop_assert_eq!(seen.face, topo.face_of(h));
                    prop_assert_eq!(seen.location(&topo), Location::Vertex(v));
                    prop_assert_eq!(seen.position(&topo, &pos), pos[v.index()]);
                    prop_assert!(same_bits(seen, SurfacePoint::on_halfedge(h, 0.0)));
                }
                prop_assert!(same_bits(
                    SurfacePoint::at_vertex(&topo, v),
                    SurfacePoint::on_halfedge(topo.vertex_halfedge(v), 0.0)
                ));
            }
            Location::Edge { edge, t } => {
                prop_assert!(t > 0.0 && t < 1.0);
                prop_assert!((BARY_SNAP * 0.99..=1.0 - BARY_SNAP * 0.99).contains(&t));
                let h = edge.halfedge();
                prop_assert_eq!(topo.edge(h), edge);
                let sides = [topo.face_of(h)]
                    .into_iter()
                    .chain(topo.twin(h).map(|twin| topo.face_of(twin)));
                prop_assert!(sides.clone().any(|f| f == face));
                let [a, b] = topo.edge_vertices(edge).map(|v| pos[v.index()].as_dvec3());
                let on_edge = a.lerp(b, f64::from(t));
                prop_assert!(on_edge.distance(p.as_dvec3()) <= POS_TOL_MM);

                let PathPoint::Edge { edge: path_edge, t: path_t } = path_point else {
                    return Err(TestCaseError::fail(format!("{path_point:?}")));
                };
                prop_assert_eq!(path_edge, edge);
                prop_assert!((path_t - f64::from(t)).abs() <= 1e-6);

                // Seen from the faces on both sides: same edge, same parameter,
                // same place.
                for f in sides {
                    let seen = path_point.on_face(&topo, f).expect("beside the edge");
                    prop_assert_eq!(seen.face, f);
                    let Location::Edge { edge: seen_edge, t: seen_t } = seen.location(&topo) else {
                        return Err(TestCaseError::fail(format!("{seen:?}")));
                    };
                    prop_assert_eq!(seen_edge, edge);
                    prop_assert!((seen_t - t).abs() <= 1e-6);
                    let seen_p = seen.position(&topo, &pos).as_dvec3();
                    prop_assert!(seen_p.distance(p.as_dvec3()) <= POS_TOL_MM);
                }
            }
            Location::Face(f) => {
                prop_assert_eq!(f, face);
                prop_assert!(stored.iter().all(|&x| x >= BARY_SNAP));
                prop_assert_eq!(path_point, PathPoint::Face(point));
                let seen = path_point.on_face(&topo, face).expect("its own face");
                prop_assert!(same_bits(seen, point));
            }
        }
        // A point is on no face it does not touch.
        let touching = faces(&topo).filter(|&f| path_point.on_face(&topo, f).is_some()).count();
        let expected = match path_point {
            PathPoint::Vertex(v) => topo.outgoing(v).count(),
            PathPoint::Edge { edge, .. } => 1 + usize::from(topo.twin(edge.halfedge()).is_some()),
            PathPoint::Face(_) => 1,
        };
        prop_assert_eq!(touching, expected);
    }

    /// Points built on a half-edge land on its edge, its origin or its destination.
    #[test]
    fn points_on_a_halfedge_are_located_on_its_edge(
        kind in kind(), pick in any::<Index>(), s in halfedge_parameter(),
    ) {
        let topo = kind.build().topology;
        let h = HalfEdgeId(u32::try_from(pick.index(topo.halfedge_count() as usize)).expect("small"));
        let (origin, dest) = (topo.origin(h), topo.dest(h));

        let start = SurfacePoint::on_halfedge(h, 0.0);
        prop_assert_eq!(start.face, topo.face_of(h));
        prop_assert_eq!(start.location(&topo), Location::Vertex(origin));
        prop_assert_eq!(SurfacePoint::on_halfedge(h, 1.0).location(&topo), Location::Vertex(dest));
        prop_assert_eq!(SurfacePoint::at_vertex(&topo, origin).location(&topo), Location::Vertex(origin));

        let point = SurfacePoint::on_halfedge(h, s);
        prop_assert!(point.is_canonical() && point.is_on(&topo));
        match point.location(&topo) {
            Location::Vertex(v) => {
                prop_assert!(s < BARY_SNAP * 1.01 || s > 1.0 - BARY_SNAP * 1.01);
                prop_assert_eq!(v, if s < 0.5 { origin } else { dest });
            }
            Location::Edge { edge, t } => {
                prop_assert_eq!(edge, topo.edge(h));
                let along = if edge.halfedge() == h { s } else { 1.0 - s };
                prop_assert!((t - along).abs() <= 2.0 * f32::EPSILON, "{} vs {}", t, along);
            }
            Location::Face(_) => {
                return Err(TestCaseError::fail(format!("{point:?} is inside the face")));
            }
        }
    }

    /// Positions never panic, whatever the geometry: flat triangles, collapsed
    /// meshes, positions that are not finite.
    #[test]
    fn degenerate_geometry_does_not_change_the_location(
        kind in kind(), face in any::<Index>(), uv in valid_uv(), collapse in 0_u8..4,
    ) {
        let Shape { topology: topo, positions: pos } = kind.build();
        let face = FaceId(u32::try_from(face.index(topo.face_count() as usize)).expect("small"));
        let point = SurfacePoint::new(face, uv).expect("valid");
        let squashed: Vec<Vec3A> = match collapse {
            0 => vec![Vec3A::new(12.5, -3.0, 40.0); pos.len()],       // everything in one point
            1 => pos.iter().map(|p| Vec3A::new(p.x, 0.0, 0.0)).collect(), // everything on a line
            2 => pos.iter().map(|p| Vec3A::new(p.x, p.y, 0.0)).collect(), // flattened, folded over
            _ => vec![Vec3A::NAN; pos.len()],
        };
        let p = point.position(&topo, &squashed);
        match collapse {
            0 => prop_assert!(p.distance(squashed[0]) <= 1e-4),
            1 => prop_assert!(p.is_finite() && p.y == 0.0 && p.z == 0.0),
            2 => prop_assert!(p.is_finite() && p.z == 0.0),
            _ => prop_assert!(p.is_nan()),
        }
        if let Location::Vertex(v) = point.location(&topo)
            && collapse < 3
        {
            prop_assert_eq!(p, squashed[v.index()]);
        }
        // The path machinery is as indifferent to the geometry.
        let path = SurfacePath {
            points: vec![
                PathPoint::from_surface_point(&topo, point),
                PathPoint::Vertex(topo.face_vertices(face)[0]),
            ],
            closed: false,
        };
        let length = path.length(&topo, &squashed);
        match collapse {
            0 => prop_assert!(length <= 1e-4),
            3 => prop_assert!(length.is_nan()),
            _ => prop_assert!(length.is_finite()),
        }
    }
}

#[test]
fn points_off_the_topology_are_handled_without_panic() {
    let Shape {
        topology: topo,
        positions: pos,
    } = shapes::cube();
    for face in [12, 13, u32::MAX / 3, u32::MAX] {
        let point = SurfacePoint {
            face: FaceId(face),
            uv: [0.25, 0.25],
        };
        assert!(!point.is_on(&topo));
        assert!(point.position(&topo, &pos).is_nan());
        assert_eq!(point.location(&topo), Location::Face(FaceId(face)));
        let on_side = SurfacePoint {
            face: FaceId(face),
            uv: [0.5, 0.0],
        };
        assert_eq!(on_side.location(&topo), Location::Face(FaceId(face)));
        assert_eq!(
            PathPoint::from_surface_point(&topo, on_side),
            PathPoint::Face(on_side)
        );
    }
    let point = SurfacePoint::new(FaceId(11), [0.25, 0.25]).expect("valid");
    assert!(point.is_on(&topo));
    assert!(point.position(&topo, &pos[..3]).is_nan());
    assert!(point.position(&topo, &[]).is_nan());
    let outside = SurfacePoint {
        face: FaceId(0),
        uv: [0.9, 0.9],
    };
    assert!(!outside.is_on(&topo));
    let not_finite = SurfacePoint {
        face: FaceId(0),
        uv: [f32::NAN, 0.1],
    };
    assert!(!not_finite.is_on(&topo));
}

// ---------------------------------------------------------------------------
// Surface paths
// ---------------------------------------------------------------------------

/// The path point at parameter `s` along the half-edge `h`.
fn edge_point(topo: &Topology, h: HalfEdgeId, s: f64) -> PathPoint {
    let edge = topo.edge(h);
    let t = if edge.halfedge() == h { s } else { 1.0 - s };
    PathPoint::Edge { edge, t }
}

/// One step of a random walk: what kind of point to add on the current face,
/// where on it, and which of the faces around the new point to continue from.
#[derive(Debug, Clone)]
struct Step {
    kind: u8,
    corner: u8,
    s: f64,
    uv: [f32; 2],
    turn: Index,
}

fn step() -> impl Strategy<Value = Step> {
    (
        0_u8..3,
        0_u8..3,
        range_f64(0.01, 0.99),
        (range_f32(0.05, 0.9), range_f32(0.05, 0.9)),
        any::<Index>(),
    )
        .prop_map(|(kind, corner, s, (a, b), turn)| Step {
            kind,
            corner,
            s,
            // Strictly inside: all three coordinates above 0.03.
            uv: [0.03 + 0.6 * a, 0.03 + 0.4 * b],
            turn,
        })
}

/// Walks over the surface: every point is on the current face, and the walk
/// continues from a face that contains the point just added. Valid by
/// construction; touches vertices, edges and face interiors.
fn walk(topo: &Topology, start: FaceId, steps: &[Step]) -> Vec<PathPoint> {
    let mut face = start;
    let mut points: Vec<PathPoint> = Vec::new();
    for step in steps {
        let h = topo.halfedge(face, step.corner);
        let point = match step.kind {
            0 => PathPoint::Vertex(topo.origin(h)),
            1 => edge_point(topo, h, step.s),
            _ => PathPoint::Face(SurfacePoint::new(face, step.uv).expect("inside")),
        };
        if points.last() == Some(&point) {
            continue;
        }
        points.push(point);
        face = match point {
            PathPoint::Vertex(v) => {
                let fan = topo.outgoing(v).count();
                let k = step.turn.index(fan);
                topo.face_of(topo.outgoing(v).nth(k).expect("in the fan"))
            }
            PathPoint::Edge { edge, .. } => {
                let h = edge.halfedge();
                match topo.twin(h) {
                    Some(twin) if step.turn.index(2) == 1 => topo.face_of(twin),
                    _ => topo.face_of(h),
                }
            }
            PathPoint::Face(_) => face,
        };
    }
    points
}

/// A shape, a face to start from and the steps of a walk; `min_steps` of 1
/// guarantees a path with at least one point.
fn walk_on_a_shape(min_steps: usize) -> impl Strategy<Value = (Kind, Index, Vec<Step>)> {
    (
        kind(),
        any::<Index>(),
        prop::collection::vec(step(), min_steps..40),
    )
}

fn start_face(topo: &Topology, pick: Index) -> FaceId {
    FaceId(u32::try_from(pick.index(topo.face_count() as usize)).expect("small"))
}

fn polyline_length(points: &[DVec3], closed: bool) -> f64 {
    let open: f64 = points.windows(2).map(|w| w[0].distance(w[1])).sum();
    match (closed, points.first(), points.last()) {
        (true, Some(first), Some(last)) => open + last.distance(*first),
        _ => open,
    }
}

proptest! {
    #[test]
    fn walks_are_valid_paths((kind, pick, steps) in walk_on_a_shape(0), closed in any::<bool>()) {
        let Shape { topology: topo, positions: pos } = kind.build();
        let mut path = SurfacePath { points: walk(&topo, start_face(&topo, pick), &steps), closed: false };
        prop_assert_eq!(path.validate(&topo), Ok(()));
        let n = path.points.len();

        // Closing it is valid exactly when the ends are distinct and share a face.
        if closed && n >= 3 {
            let (first, last) = (path.points[0], path.points[n - 1]);
            path.closed = true;
            let expected = if first == last {
                Err(PathError::DuplicatePoint { index: 0 })
            } else if PathPoint::common_face(&topo, &last, &first).is_none() {
                Err(PathError::NoCommonFace { index: n - 1 })
            } else {
                Ok(())
            };
            prop_assert_eq!(path.validate(&topo), expected);
            path.closed = expected.is_ok();
        }

        // Positions: one per point, the point's own.
        let mut out = vec![Vec3A::ZERO; 3];
        path.positions(&topo, &pos, &mut out);
        prop_assert_eq!(out.len(), n);
        let exact: Vec<DVec3> = path.points.iter().map(|p| p.position_f64(&topo, &pos)).collect();
        for (k, point) in path.points.iter().enumerate() {
            prop_assert!(out[k].is_finite());
            prop_assert_eq!(out[k], point.position(&topo, &pos));
            prop_assert_eq!(out[k], exact[k].as_vec3a());
        }
        let capacity = out.capacity();
        path.positions(&topo, &pos, &mut out);
        prop_assert_eq!(out.capacity(), capacity, "a filled buffer is reused");

        // Length: the sum of the segments, in f64; at least the chord.
        let length = path.length(&topo, &pos);
        let expected = polyline_length(&exact, path.closed);
        prop_assert!((length - expected).abs() <= 1e-9 * expected.max(1.0), "{} vs {}", length, expected);
        if let (false, Some(first), Some(last)) = (path.closed, exact.first(), exact.last()) {
            prop_assert!(length >= first.distance(*last) - 1e-9);
        }
        let mut reversed = path.clone();
        reversed.points.reverse();
        prop_assert_eq!(reversed.validate(&topo), Ok(()));
        let back = reversed.length(&topo, &pos);
        prop_assert!((back - length).abs() <= 1e-9 * length.max(1.0));

        // Every segment lies in the face its two ends share.
        let segments = if path.closed { n } else { n.saturating_sub(1) };
        for k in 0..segments {
            let (a, b) = (path.points[k], path.points[(k + 1) % n]);
            let face = PathPoint::common_face(&topo, &a, &b).expect("consecutive points share a face");
            prop_assert_eq!(PathPoint::common_face(&topo, &b, &a), Some(face));
            let tri = topo.face_positions(face, &pos).expect("face exists");
            let (pa, pb) = (exact[k], exact[(k + 1) % n]);
            for (point, p) in [(a, pa), (b, pb)] {
                let seen = point.on_face(&topo, face).expect("on the common face");
                prop_assert_eq!(seen.face, face);
                prop_assert!(seen.position(&topo, &pos).as_dvec3().distance(p) <= POS_TOL_MM);
            }
            for t in [0.0, 0.25, 0.5, 0.75, 1.0] {
                prop_assert!(
                    is_on_triangle(pa.lerp(pb, t), tri, EXACT_TOL_MM),
                    "segment {} leaves face {:?}", k, face
                );
            }
        }
    }

    /// A ring of points on the spokes of an interior vertex: a closed path.
    #[test]
    fn ring_around_a_vertex_is_a_closed_path(
        kind in closed_kind(), pick in any::<Index>(), s in range_f64(0.05, 0.95),
    ) {
        let Shape { topology: topo, positions: pos } = kind.build();
        let v = VertexId(u32::try_from(pick.index(topo.vertex_count() as usize)).expect("small"));
        let points: Vec<_> = topo.outgoing(v).map(|h| edge_point(&topo, h, s)).collect();
        let mut path = SurfacePath { points, closed: true };
        prop_assert_eq!(path.validate(&topo), Ok(()));
        let closed_length = path.length(&topo, &pos);
        path.closed = false;
        prop_assert_eq!(path.validate(&topo), Ok(()));
        let n = path.points.len();
        let gap = path.points[n - 1]
            .position_f64(&topo, &pos)
            .distance(path.points[0].position_f64(&topo, &pos));
        prop_assert!((closed_length - path.length(&topo, &pos) - gap).abs() <= 1e-9 * closed_length);
        // A closed polyline goes from any of its points to any other and back.
        let ring: Vec<DVec3> = path.points.iter().map(|p| p.position_f64(&topo, &pos)).collect();
        let widest = ring
            .iter()
            .flat_map(|a| ring.iter().map(|b| a.distance(*b)))
            .fold(0.0, f64::max);
        prop_assert!(widest > 0.0 && closed_length >= 2.0 * widest - 1e-9);
    }

    /// One defect planted in a valid path is reported, at the right index.
    #[test]
    fn planted_defects_are_reported(
        (kind, pick, steps) in walk_on_a_shape(1),
        at in any::<Index>(), other in any::<Index>(), defect in 0_u8..10,
        bad_t in prop_oneof![
            Just(0.0), Just(1.0), Just(-0.0), Just(f64::NAN), Just(f64::INFINITY),
            Just(f64::NEG_INFINITY), range_f64(-5.0, 0.0), range_f64(1.0, 5.0),
        ],
        beyond in 0_u32..5,
    ) {
        let topo = kind.build().topology;
        let mut points = walk(&topo, start_face(&topo, pick), &steps);
        let index = at.index(points.len());
        let interior: Vec<_> = halfedges(&topo).filter(|&h| topo.twin(h).is_some()).collect();
        let h = interior[other.index(interior.len())];
        let far = [u32::MAX, u32::MAX - 1, u32::MAX / 3, u32::MAX - beyond];

        let expected = match defect {
            0 => {
                points.insert(index, points[index]);
                PathError::DuplicatePoint { index: index + 1 }
            }
            1 => {
                points[index] = PathPoint::Edge { edge: topo.edge(h), t: bad_t };
                PathError::EdgeParameter { index }
            }
            2 => {
                let larger = h.0.max(topo.twin(h).expect("interior").0);
                points[index] = PathPoint::Edge { edge: EdgeId(larger), t: 0.5 };
                PathError::NonCanonicalEdge { index }
            }
            3 => {
                points[index] = PathPoint::Vertex(VertexId(topo.vertex_count() + beyond));
                PathError::OutOfRange { index }
            }
            4 => {
                points[index] = PathPoint::Edge { edge: EdgeId(topo.halfedge_count() + beyond), t: 0.5 };
                PathError::OutOfRange { index }
            }
            5 => {
                let face = FaceId(topo.face_count() + beyond);
                points[index] = PathPoint::Face(SurfacePoint { face, uv: [0.3, 0.3] });
                PathError::OutOfRange { index }
            }
            6 => {
                points[index] = match beyond {
                    0 => PathPoint::Vertex(VertexId(far[other.index(4)])),
                    1 => PathPoint::Edge { edge: EdgeId(far[other.index(4)]), t: 0.5 },
                    _ => PathPoint::Face(SurfacePoint { face: FaceId(far[other.index(4)]), uv: [0.3, 0.3] }),
                };
                PathError::OutOfRange { index }
            }
            7 => {
                // On a vertex, on a side, not canonical, outside, not finite.
                let uv = [
                    [0.0, 0.0], [1.0, 0.0], [0.4, 0.0], [0.0, 0.4], [0.5, 0.5],
                    [0.5 * BARY_SNAP, 0.3], [-0.0, 0.5], [0.8, 0.8], [f32::NAN, 0.2], [-0.2, 0.5],
                ][other.index(10)];
                points[index] = PathPoint::Face(SurfacePoint { face: h.face(), uv });
                PathError::NotInsideFace { index }
            }
            8 => {
                // Two points strictly inside two different faces.
                let inside = |face| PathPoint::Face(SurfacePoint::new(face, [0.3, 0.3]).expect("inside"));
                let twin = topo.twin(h).expect("interior");
                points = vec![inside(h.face()), inside(twin.face())];
                PathError::NoCommonFace { index: 0 }
            }
            _ => {
                let closed = SurfacePath { points: points[..points.len().min(2)].to_vec(), closed: true };
                prop_assert_eq!(closed.validate(&topo), Err(PathError::ClosedTooShort));
                return Ok(());
            }
        };
        let path = SurfacePath { points, closed: false };
        prop_assert_eq!(path.validate(&topo), Err(expected));
    }

    /// Paths made of anything at all: `validate` answers, nothing panics, and
    /// what it accepts has finite positions.
    #[test]
    fn arbitrary_paths_never_panic(
        kind in prop_oneof![Just(Kind::Cube), Just(Kind::Grid(2, 1)), Just(Kind::Sphere(1))],
        raw in prop::collection::vec(
            (0_u8..3, prop_oneof![0_u32..40, any::<u32>()], prop_oneof![range_f64(-0.5, 1.5), any::<f64>()],
             any_coordinate(), any_coordinate()),
            0..12,
        ),
        closed in any::<bool>(),
    ) {
        let Shape { topology: topo, positions: pos } = kind.build();
        let points: Vec<PathPoint> = raw
            .iter()
            .map(|&(variant, id, t, u, v)| match variant {
                0 => PathPoint::Vertex(VertexId(id)),
                1 => PathPoint::Edge { edge: EdgeId(id), t },
                _ => PathPoint::Face(SurfacePoint { face: FaceId(id), uv: [u, v] }),
            })
            .collect();
        let path = SurfacePath { points, closed };
        let verdict = path.validate(&topo);
        let mut out = Vec::new();
        path.positions(&topo, &pos, &mut out);
        prop_assert_eq!(out.len(), path.points.len());
        let length = path.length(&topo, &pos);
        if verdict.is_ok() {
            prop_assert!(out.iter().all(|p| p.is_finite()));
            prop_assert!(length.is_finite() && length >= 0.0);
        }
        for (a, b) in path.points.iter().zip(path.points.iter().skip(1)) {
            let face = PathPoint::common_face(&topo, a, b);
            prop_assert_eq!(face, PathPoint::common_face(&topo, b, a));
            if let Some(face) = face {
                prop_assert!(a.on_face(&topo, face).is_some() && b.on_face(&topo, face).is_some());
            }
        }
        for (point, &(_, id, ..)) in path.points.iter().zip(&raw) {
            let _ = point.on_face(&topo, FaceId(id));
            if let PathPoint::Face(p) = *point {
                let _ = (p.location(&topo), p.position(&topo, &pos), p.is_on(&topo));
                let _ = PathPoint::from_surface_point(&topo, p);
            }
        }
    }

    /// Vertices that are not joined by an edge do not share a face.
    #[test]
    fn distant_vertices_do_not_share_a_face(kind in kind(), i in any::<Index>(), j in any::<Index>()) {
        let topo = kind.build().topology;
        let pick = |k: Index| VertexId(u32::try_from(k.index(topo.vertex_count() as usize)).expect("small"));
        let (v, w) = (pick(i), pick(j));
        let path = SurfacePath { points: vec![PathPoint::Vertex(v), PathPoint::Vertex(w)], closed: false };
        let expected = if v == w {
            Err(PathError::DuplicatePoint { index: 1 })
        } else if topo.neighbors(v).any(|n| n == w) {
            Ok(())
        } else {
            Err(PathError::NoCommonFace { index: 0 })
        };
        prop_assert_eq!(path.validate(&topo), expected);
    }
}

#[test]
fn empty_and_single_point_paths_are_valid_open_paths() {
    let Shape {
        topology: topo,
        positions: pos,
    } = shapes::cube();
    let mut path = SurfacePath::new();
    assert_eq!(path.validate(&topo), Ok(()));
    assert_eq!(path.length(&topo, &pos), 0.0);
    let mut out = vec![Vec3A::ONE];
    path.positions(&topo, &pos, &mut out);
    assert_eq!(out, [] as [Vec3A; 0]);

    path.points.push(PathPoint::Vertex(VertexId(5)));
    assert_eq!(path.validate(&topo), Ok(()));
    assert_eq!(path.length(&topo, &pos), 0.0);
    path.positions(&topo, &pos, &mut out);
    assert_eq!(out, [pos[5]]);

    path.closed = true;
    assert_eq!(path.validate(&topo), Err(PathError::ClosedTooShort));
    assert_eq!(path.length(&topo, &pos), 0.0);
    path.points.clear();
    assert_eq!(path.validate(&topo), Err(PathError::ClosedTooShort));
}

/// Straight lines on the flat grid, where the lengths are known exactly.
#[test]
fn paths_on_the_grid_have_the_euclidean_length() {
    let Shape {
        topology: topo,
        positions: pos,
    } = shapes::grid(4, 4);
    let cell = f64::from(GRID_CELL_MM);
    let vertex = |i: u32, j: u32| VertexId(j * 5 + i);
    // Any half-edge on the edge between two vertices (a boundary edge has only
    // one, which may leave from either end); used at the middle of the edge.
    let halfedge_between = |a: VertexId, b: VertexId| {
        topo.outgoing(a)
            .find(|&h| topo.dest(h) == b)
            .or_else(|| topo.outgoing(b).find(|&h| topo.dest(h) == a))
            .expect("joined by an edge")
    };

    // Along the diagonals of the cells, vertex to vertex.
    let diagonal = SurfacePath {
        points: (0..=4).map(|k| PathPoint::Vertex(vertex(k, k))).collect(),
        closed: false,
    };
    assert_eq!(diagonal.validate(&topo), Ok(()));
    let length = diagonal.length(&topo, &pos);
    assert!(
        (length - 4.0 * cell * 2.0_f64.sqrt()).abs() < 1e-9,
        "{length}"
    );

    // The horizontal line through the middle of the first row of cells: it
    // crosses, alternately, a vertical edge and a diagonal, each at its middle.
    let mut points = Vec::new();
    for i in 0..4 {
        let upright = halfedge_between(vertex(i, 0), vertex(i, 1));
        let slanted = halfedge_between(vertex(i, 0), vertex(i + 1, 1));
        points.push(edge_point(&topo, upright, 0.5));
        points.push(edge_point(&topo, slanted, 0.5));
    }
    points.push(edge_point(
        &topo,
        halfedge_between(vertex(4, 0), vertex(4, 1)),
        0.5,
    ));
    let line = SurfacePath {
        points,
        closed: false,
    };
    assert_eq!(line.validate(&topo), Ok(()));
    assert!((line.length(&topo, &pos) - 4.0 * cell).abs() < 1e-9);
    let mut out = Vec::new();
    line.positions(&topo, &pos, &mut out);
    assert_eq!(out.len(), 9);
    for (k, p) in (0_u8..).zip(&out) {
        let expected = Vec3A::new(GRID_CELL_MM * 0.5 * f32::from(k), GRID_CELL_MM * 0.5, 0.0);
        assert_eq!(*p, expected);
    }

    // Skipping a crossing breaks the invariant: the two ends of the segment
    // are on faces that only touch at a vertex, or not at all.
    let mut broken = line.clone();
    broken.points.remove(2);
    assert_eq!(
        broken.validate(&topo),
        Err(PathError::NoCommonFace { index: 1 })
    );

    // A triangle of cell corners, closed: two sides and a diagonal.
    let triangle = SurfacePath {
        points: vec![
            PathPoint::Vertex(vertex(1, 1)),
            PathPoint::Vertex(vertex(2, 1)),
            PathPoint::Vertex(vertex(2, 2)),
        ],
        closed: true,
    };
    assert_eq!(triangle.validate(&topo), Ok(()));
    let length = triangle.length(&topo, &pos);
    assert!((length - cell * (2.0 + 2.0_f64.sqrt())).abs() < 1e-9);
    // The other diagonal of a cell is not an edge.
    let across = SurfacePath {
        points: vec![
            PathPoint::Vertex(vertex(2, 1)),
            PathPoint::Vertex(vertex(1, 2)),
        ],
        closed: false,
    };
    assert_eq!(
        across.validate(&topo),
        Err(PathError::NoCommonFace { index: 0 })
    );
}

/// On the cube: from a corner, across a face along its diagonal, to the
/// opposite corner of the cube along an edge.
#[test]
fn path_on_the_cube_has_the_unfolded_length() {
    let Shape {
        topology: topo,
        positions: pos,
    } = shapes::cube();
    let side = f64::from(shapes::CUBE_SIDE_MM);
    // Face -Z is the quad 0, 2, 3, 1 split along 0-3; vertex 7 is above 3.
    let diagonal = topo
        .outgoing(VertexId(0))
        .find(|&h| topo.dest(h) == VertexId(3))
        .expect("the diagonal of the face");
    let path = SurfacePath {
        points: vec![
            PathPoint::Vertex(VertexId(0)),
            edge_point(&topo, diagonal, 0.25),
            PathPoint::Vertex(VertexId(3)),
            PathPoint::Vertex(VertexId(7)),
        ],
        closed: false,
    };
    assert_eq!(path.validate(&topo), Ok(()));
    let length = path.length(&topo, &pos);
    assert!(
        (length - side * (2.0_f64.sqrt() + 1.0)).abs() < 1e-9,
        "{length}"
    );
    // Two points on the same edge share both faces beside it: the smaller one
    // is reported.
    let (a, b) = (path.points[1], edge_point(&topo, diagonal, 0.75));
    let twin = topo.twin(diagonal).expect("closed surface");
    let expected = topo.face_of(diagonal).min(topo.face_of(twin));
    assert_eq!(PathPoint::common_face(&topo, &a, &b), Some(expected));
    assert_eq!(PathPoint::common_face(&topo, &b, &a), Some(expected));
}
