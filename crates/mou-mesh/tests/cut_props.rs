//! Tests of the cut mesh (task M2-T05).
//!
//! - cases written by hand for every way curves meet the mesh and each
//!   other (the same list as the overlay: through a vertex, along an edge,
//!   touching an edge and coming back, crossing inside a face, a T, three
//!   curves through one point), for the curves that run together (a dart
//!   drawn as a V, a curve that joins another halfway), for the tails
//!   (short, long, nested) and for an open surface;
//! - property tests on sphere, torus, plane and cube with random valid
//!   paths: whatever the overlay accepts is cut into a mesh that passes
//!   [`check_cut`];
//! - with the feature `body`: plane sections of the closed shapes (many
//!   closed loops, hence many regions), the bodice of
//!   `benches/cut/bodice.rs` on the real body at sizes 38, 44 and 54, and
//!   2,000 sets of random lines on it.
//!
//! [`check_cut`] (`cut_common/check.rs`) is written apart from the cut and
//! trusts nothing it stores: the half-edge invariants, the same surface as
//! the body, every child inside its parent with a positive area by the
//! exact predicate, the areas, every arc of the overlay on a cut edge with
//! the curves that run along it, the regions (by a union of faces of its
//! own), their boundaries, the number of regions against Euler's formula on
//! the cut graph, and the arcs and the tails against a naive oracle.

#![cfg(feature = "cut")]
// Exact comparisons are the point; a, b, c, f, h, p, q, u, v are the usual
// names of points, faces, half-edges and coordinates.
#![allow(clippy::float_cmp, clippy::many_single_char_names)]

use glam::{DVec3, Vec3A};
use mou_mesh::cut::{
    ArcSharer, CutCurve, CutError, CutMesh, CutStats, CutWorkspace, NODE_REACH_MM, Overlay,
    TAIL_MIN_MM, cut, overlay, overlay_with_nodes,
};
use mou_mesh::shapes::{self, Shape};
use mou_mesh::{FaceId, PathPoint, SurfacePath, SurfacePoint, Topology, VertexId};
use proptest::prelude::*;

#[path = "cut_common/mod.rs"]
mod cut_common;
use cut_common::check::{Report, check_cut};
use cut_common::{Rng, Walker, canon, corner_point, inside, key_of, neighbour, open, side_point};

// ---------------------------------------------------------------------------
// Running the cut
// ---------------------------------------------------------------------------

fn curves_of(paths: &[SurfacePath]) -> Vec<CutCurve<'_>> {
    paths
        .iter()
        .enumerate()
        .map(|(index, path)| CutCurve {
            key: key_of(index),
            path,
        })
        .collect()
}

/// What a test looks at after a cut.
struct Cut {
    overlay: Overlay,
    mesh: CutMesh,
    stats: CutStats,
    report: Report,
}

/// Overlay and cut of `paths` on `shape`, checked: the mesh passes
/// [`check_cut`], does not depend on what the buffers held, and the same
/// faces sent all to the Delaunay triangulation give the very same mesh.
fn run_cut(shape: &Shape, paths: &[SurfacePath]) -> Cut {
    let (topo, pos) = (&shape.topology, shape.positions.as_slice());
    for (i, path) in paths.iter().enumerate() {
        assert_eq!(path.validate(topo), Ok(()), "path {i} of the test");
    }
    let curves = curves_of(paths);
    let mut ws = CutWorkspace::new();
    let mut ov = Overlay::new();
    overlay(topo, &curves, &mut ws, &mut ov);
    let mut mesh = CutMesh::new();
    assert_eq!(cut(topo, pos, &ov, &mut ws, &mut mesh), Ok(()));
    let stats = ws.cut_stats();
    let report = check_cut(topo, pos, &ov, &mesh);

    // The same from buffers that held another cut (of the first curve
    // alone), and from new ones.
    let mut dirty = CutWorkspace::new();
    let mut other = Overlay::new();
    let mut again = CutMesh::new();
    overlay(topo, &curves[..curves.len().min(1)], &mut dirty, &mut other);
    assert_eq!(cut(topo, pos, &other, &mut dirty, &mut again), Ok(()));
    overlay(topo, &curves, &mut dirty, &mut other);
    assert_eq!(other, ov);
    assert_eq!(cut(topo, pos, &other, &mut dirty, &mut again), Ok(()));
    assert_eq!(again, mesh, "the cut depends on what the buffers held");

    // Every split face through the Delaunay triangulation: the same mesh.
    let mut general = CutMesh::new();
    ws.set_delaunay_only(true);
    assert_eq!(cut(topo, pos, &ov, &mut ws, &mut general), Ok(()));
    assert_eq!(ws.cut_stats().fixed_faces, 0);
    assert_eq!(
        ws.cut_stats().delaunay_faces,
        stats.fixed_faces + stats.delaunay_faces
    );
    assert_eq!(
        general.topo.triangles(),
        mesh.topo.triangles(),
        "the fixed schemes are not the Delaunay triangulation"
    );
    assert_eq!(general, mesh);
    ws.set_delaunay_only(false);
    check_nodes(shape, paths, &ov, &mesh, &mut ws);
    Cut {
        overlay: ov,
        mesh,
        stats,
        report,
    }
}

/// Which points of path `index` the node oracle calls nodes of its line:
/// the two ends and about two in three of the others.
fn test_nodes(index: usize, path: &SurfacePath) -> Vec<u32> {
    let last = path.points.len().saturating_sub(1);
    (0..path.points.len())
        .filter(|&i| i == 0 || i == last || !(i * 7 + index).is_multiple_of(3))
        .map(|i| u32::try_from(i).expect("few points"))
        .collect()
}

/// The nodes of the lines in the cut ([`CutMesh::arc_node`]), against an
/// oracle that goes by place: `mesh` is the cut of `paths` without nodes.
///
/// - Without nodes nothing is marked. With them the cut is the same mesh,
///   with the same regions and arcs.
/// - A vertex strictly inside an arc is marked exactly when it is at the
///   place of a node of the curve of the arc. (A curve that cuts is simple:
///   it is at a place once.) The first vertex of an arc never is.
/// - A turn is an angle between 0 and 180 degrees.
fn check_nodes(
    shape: &Shape,
    paths: &[SurfacePath],
    plain: &Overlay,
    mesh: &CutMesh,
    ws: &mut CutWorkspace,
) {
    let (topo, pos) = (&shape.topology, shape.positions.as_slice());
    let edges = u32::try_from(mesh.arc_halfedges.len()).expect("few edges");
    for arc in 0..u32::try_from(mesh.arcs.len()).expect("few arcs") {
        assert!(!mesh.arc_nodes_known(arc));
    }
    assert!((0..edges).all(|edge| mesh.arc_node(edge).is_none()));

    let curves = curves_of(paths);
    let lists: Vec<Vec<u32>> = paths
        .iter()
        .enumerate()
        .map(|(index, path)| test_nodes(index, path))
        .collect();
    let nodes: Vec<&[u32]> = lists.iter().map(Vec::as_slice).collect();
    let mut ov = Overlay::new();
    overlay_with_nodes(topo, &curves, &nodes, ws, &mut ov);
    assert_eq!(ov.defects(), plain.defects());
    assert_eq!(ov.node_points(), plain.node_points());
    let mut marked = CutMesh::new();
    assert_eq!(cut(topo, pos, &ov, ws, &mut marked), Ok(()));
    assert_eq!(marked.topo.triangles(), mesh.topo.triangles());
    assert_eq!(marked.region, mesh.region);
    assert_eq!(marked.arcs, mesh.arcs);
    assert_eq!(marked.arc_halfedges, mesh.arc_halfedges);

    // The vertex of the cut mesh at each node of the overlay: the vertices
    // of the body, then the other nodes in their order.
    let points = ov.node_points();
    let on_vertices = points.partition_point(|p| matches!(p, PathPoint::Vertex(_)));
    let vertex_of = |node: u32| match points[node as usize] {
        PathPoint::Vertex(v) => v.0,
        _ => marked.base_vertex_count() + node - u32::try_from(on_vertices).expect("few nodes"),
    };
    for (index, arc) in marked.arcs.iter().enumerate() {
        let arc_index = u32::try_from(index).expect("few arcs");
        assert!(marked.arc_nodes_known(arc_index));
        let curve = (0..paths.len())
            .find(|&i| key_of(i) == arc.curve)
            .expect("the curve of an arc");
        let places: Vec<u32> = lists[curve]
            .iter()
            .filter_map(|&i| ov.find_node(topo, &paths[curve].points[i as usize]))
            .map(vertex_of)
            .collect();
        assert_eq!(
            marked.arc_node(arc.edges.start),
            None,
            "the start of an arc"
        );
        for edge in arc.edges.start + 1..arc.edges.end {
            let h = marked.arc_halfedges[edge as usize];
            let vertex = marked.topo.origin(h).0;
            let turn = marked.arc_node(edge);
            assert_eq!(
                turn.is_some(),
                places.contains(&vertex),
                "arc {index} of curve {curve}, edge {edge}, vertex {vertex}"
            );
            assert!(turn.is_none_or(|turn| (0.0..=180.0).contains(&turn)));
        }
    }
}

// ---------------------------------------------------------------------------
// Lines on the plane, in millimetres
// ---------------------------------------------------------------------------

/// Cells per side of [`plane`].
const PLANE_CELLS: u32 = 8;

/// A square of 80 mm in cells of 10 mm, each split along the diagonal from
/// its corner nearest to the origin: every length is known.
fn plane() -> Shape {
    shapes::grid(PLANE_CELLS, PLANE_CELLS)
}

/// The point of [`plane`] at `(x, y)` mm.
fn plane_point(topo: &Topology, x: f64, y: f64) -> PathPoint {
    let cell = f64::from(shapes::GRID_CELL_MM);
    let last = f64::from(PLANE_CELLS - 1);
    let (i, j) = (
        (x / cell).floor().clamp(0.0, last),
        (y / cell).floor().clamp(0.0, last),
    );
    let (fx, fy) = (x / cell - i, y / cell - j);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let first = 2 * (j as u32 * PLANE_CELLS + i as u32);
    // Lower triangle (corners at (0,0), (1,0), (1,1) of the cell) below the
    // diagonal, upper one ((0,0), (1,1), (0,1)) above.
    let (face, u, v) = if fx >= fy {
        (first, fx - fy, fy)
    } else {
        (first + 1, fx, fy - fx)
    };
    #[allow(clippy::cast_possible_truncation)]
    let p = SurfacePoint::new(FaceId(face), [u as f32, v as f32]).expect("a point of the plane");
    PathPoint::from_surface_point(topo, p)
}

/// The polyline through `corners` (mm) on [`plane`], with a point wherever
/// it crosses an edge of the mesh.
fn plane_line(topo: &Topology, corners: &[(f64, f64)], closed: bool) -> SurfacePath {
    let cell = f64::from(shapes::GRID_CELL_MM);
    let mut points: Vec<PathPoint> = Vec::new();
    let legs = if closed {
        corners.len()
    } else {
        corners.len() - 1
    };
    for leg in 0..legs {
        let (p, q) = (corners[leg], corners[(leg + 1) % corners.len()]);
        // Where the leg crosses the lines x = 10 k, y = 10 k, x - y = 10 k.
        let mut stops = vec![0.0, 1.0];
        for (from, to) in [(p.0, q.0), (p.1, q.1), (p.0 - p.1, q.0 - q.1)] {
            if from == to {
                continue;
            }
            let (lo, hi) = (from.min(to), from.max(to));
            let mut k = (lo / cell).ceil();
            while k * cell <= hi {
                let t = (k * cell - from) / (to - from);
                if t > 0.0 && t < 1.0 {
                    stops.push(t);
                }
                k += 1.0;
            }
        }
        stops.sort_by(f64::total_cmp);
        for t in stops {
            let point = plane_point(topo, p.0 + (q.0 - p.0) * t, p.1 + (q.1 - p.1) * t);
            if points
                .last()
                .is_none_or(|last| canon(topo, last) != canon(topo, &point))
            {
                points.push(point);
            }
        }
    }
    if closed
        && points.len() > 1
        && canon(topo, &points[0]) == canon(topo, &points[points.len() - 1])
    {
        points.pop();
    }
    let path = SurfacePath { points, closed };
    assert_eq!(path.validate(topo), Ok(()), "the line of the test");
    path
}

fn region_at_mm(shape: &Shape, mesh: &CutMesh, x: f64, y: f64) -> u32 {
    let point = plane_point(&shape.topology, x, y);
    let PathPoint::Face(p) = point else {
        panic!("({x}, {y}) is on an edge of the mesh");
    };
    mesh.region_at(p).expect("a point of the plane")
}

// ---------------------------------------------------------------------------
// Cases written by hand
// ---------------------------------------------------------------------------

/// A closed shape and a face of it; its edges measure more than 100 mm, so
/// a tenth of a side is longer than a tail.
fn fixture() -> (Shape, FaceId) {
    let shape = shapes::icosphere(3);
    let face = FaceId(40);
    let [a, b, c] = shape
        .topology
        .face_positions(face, &shape.positions)
        .expect("a face of the sphere");
    for side in [a.distance(b), b.distance(c), c.distance(a)] {
        assert!(side > 100.0 && side < 200.0, "side of {side} mm");
    }
    (shape, face)
}

#[test]
fn no_curve_no_cut() {
    for shape in [shapes::icosphere(2), plane(), shapes::torus(5, 4)] {
        let cut = run_cut(&shape, &[]);
        assert_eq!(cut.mesh.topo, shape.topology);
        assert_eq!(cut.mesh.region_count, 1);
        assert_eq!(cut.mesh.arcs.len(), 0);
        assert_eq!(
            cut.stats,
            CutStats {
                tail_rounds: 1,
                ..CutStats::default()
            }
        );
    }
}

#[test]
fn a_lone_segment_splits_three_faces_by_the_fixed_schemes() {
    let (shape, f) = fixture();
    let topo = &shape.topology;
    let path = open(&[side_point(topo, f, 0, 0.5), side_point(topo, f, 1, 0.5)]);
    let cut = run_cut(&shape, &[path]);
    // The face in three, each neighbour across a node in two.
    assert_eq!(cut.stats.fixed_faces, 3);
    assert_eq!(cut.stats.delaunay_faces, 0);
    assert_eq!(cut.mesh.children(f).len(), 3);
    assert_eq!(cut.mesh.children(neighbour(topo, f, 0)).len(), 2);
    assert_eq!(cut.mesh.children(neighbour(topo, f, 1)).len(), 2);
    assert_eq!(cut.mesh.children(neighbour(topo, f, 2)).len(), 1);
    assert_eq!(cut.mesh.topo.face_count(), topo.face_count() + 4);
    assert_eq!(cut.mesh.topo.vertex_count(), topo.vertex_count() + 2);
    // A cut in the middle of nowhere: long enough to stay, it separates
    // nothing.
    assert_eq!(cut.mesh.region_count, 1);
    assert_eq!(cut.mesh.arcs.len(), 1);
    let arc = &cut.mesh.arcs[0];
    assert_eq!(arc.curve, key_of(0));
    assert!(!arc.ignored && arc.length_mm > 50.0);
    assert_eq!(arc.sides, [0, 0]);
}

#[test]
fn a_ring_around_a_vertex_is_a_region() {
    let (shape, f) = fixture();
    let topo = &shape.topology;
    // Around corner 0 of the face: a point on every edge that leaves it, at
    // a quarter of the edge and a little more on each.
    let centre = topo.face_vertices(f)[0];
    let ring_at = |step: f64| SurfacePath {
        points: topo
            .outgoing(centre)
            .zip(0_u8..)
            .map(|(h, k)| {
                let edge = topo.edge(h);
                let s = 0.25 + step * f64::from(k);
                let t = if edge.halfedge() == h { s } else { 1.0 - s };
                PathPoint::Edge { edge, t }
            })
            .collect(),
        closed: true,
    };
    // At the very same distance on every edge the quadrilateral left in a
    // face whose first corner is the centre has its four points on one
    // circle: no diagonal is the one of Delaunay, and `spade` picks.
    let even = run_cut(&shape, &[ring_at(0.0)]);
    let first_corners = topo.outgoing(centre).filter(|h| h.corner() == 0).count();
    assert!(first_corners > 0);
    assert_eq!(even.stats.delaunay_faces as usize, first_corners);
    let cut = run_cut(&shape, &[ring_at(1.0 / 64.0)]);
    let mesh = &cut.mesh;
    assert_eq!(mesh.region_count, 2);
    assert_eq!(
        cut.stats.delaunay_faces, 0,
        "every face has one arc from side to side"
    );
    // One closed arc, the cap on its left: the ring turns like the fan,
    // counter-clockwise seen from outside.
    assert_eq!(mesh.arcs.len(), 1);
    let cap = mesh
        .region_at(SurfacePoint::at_vertex(topo, centre))
        .expect("a region");
    let far = mesh
        .region_at(SurfacePoint {
            face: FaceId(0),
            uv: [0.3, 0.3],
        })
        .expect("a region");
    assert_ne!(cap, far);
    assert_eq!(mesh.arcs[0].sides, [cap, far]);
    let valence = topo.outgoing(centre).count();
    assert_eq!(mesh.arcs[0].edges.len(), valence);
    assert_eq!(mesh.region_faces(cap).len(), valence);
    // Closed: the chain ends where it starts.
    let chain = mesh.arc_edges(0);
    assert_eq!(
        mesh.topo.dest(chain[chain.len() - 1]),
        mesh.topo.origin(chain[0])
    );
    assert!(
        (cut.report.region_areas[cap as usize] + cut.report.region_areas[far as usize]
            - cut.report.region_areas.iter().sum::<f64>())
        .abs()
            < 1e-9
    );
}

#[test]
fn curves_through_a_vertex_meet_at_the_vertex_of_the_body() {
    let shape = plane();
    let topo = &shape.topology;
    // Both through the vertex at (30, 30); the first runs along edges.
    let level = plane_line(topo, &[(10.0, 30.0), (50.0, 30.0)], false);
    let slanted = plane_line(topo, &[(25.0, 17.0), (35.0, 43.0)], false);
    assert!(
        level
            .points
            .iter()
            .all(|p| matches!(p, PathPoint::Vertex(_)))
    );
    let cut = run_cut(&shape, &[level, slanted]);
    let mesh = &cut.mesh;
    // No vertex was added for the edges, nor at the meeting point.
    let hub = match plane_point(topo, 30.0, 30.0) {
        PathPoint::Vertex(v) => v,
        other => panic!("{other:?}"),
    };
    let around = mesh.topo.outgoing(hub).filter(|&h| mesh.is_cut(h)).count();
    assert_eq!(around, 4);
    // A cross: four arcs from the vertex, one region.
    assert_eq!(mesh.region_count, 1);
    assert_eq!(mesh.arcs.len(), 4);
    assert!(mesh.arcs.iter().all(|arc| !arc.ignored));
    let lengths: Vec<f64> = mesh.arcs.iter().map(|arc| arc.length_mm).collect();
    assert!(
        (lengths[0] - 20.0).abs() < 1e-9 && (lengths[1] - 20.0).abs() < 1e-9,
        "{lengths:?}"
    );
    // The edges of the body the first line runs along are cut edges as
    // they are: the faces beside them are not split.
    let along = plane_point(topo, 10.0, 30.0);
    let PathPoint::Vertex(start) = along else {
        panic!("{along:?}")
    };
    assert!(mesh.topo.outgoing(start).any(|h| mesh.is_cut(h)));
    assert!(cut.report.split_faces < 12, "{:?}", cut.report);
}

#[test]
fn an_edge_with_a_node_is_split_in_both_its_faces() {
    let shape = plane();
    let topo = &shape.topology;
    // Along the edges of y = 30, crossed in the middle of an edge.
    let level = plane_line(topo, &[(10.0, 30.0), (50.0, 30.0)], false);
    let upright = plane_line(topo, &[(25.0, 12.0), (25.0, 48.0)], false);
    let node = plane_point(topo, 25.0, 30.0);
    let PathPoint::Edge { edge, .. } = node else {
        panic!("{node:?}")
    };
    let cut = run_cut(&shape, &[level, upright]);
    let mesh = &cut.mesh;
    assert_eq!(cut.overlay.edge_nodes(edge).len(), 1);
    let h = edge.halfedge();
    let twin = topo.twin(h).expect("inside the plane");
    assert!(mesh.children(h.face()).len() >= 2);
    assert!(mesh.children(twin.face()).len() >= 2);
    // Four arcs meet at the node; the level line is two arcs of 15 + 25.
    assert_eq!(mesh.arcs.len(), 4);
    let mut level_lengths: Vec<f64> = mesh
        .arcs
        .iter()
        .filter(|arc| arc.curve == key_of(0))
        .map(|arc| arc.length_mm)
        .collect();
    level_lengths.sort_by(f64::total_cmp);
    assert!(
        (level_lengths[0] - 15.0).abs() < 1e-3 && (level_lengths[1] - 25.0).abs() < 1e-3,
        "{level_lengths:?}"
    );
    assert_eq!(mesh.region_count, 1);
}

#[test]
fn touching_an_edge_and_coming_back_splits_the_face_beyond() {
    let (shape, f) = fixture();
    let topo = &shape.topology;
    let g = neighbour(topo, f, 0);
    let path = open(&[
        inside(f, 0.25, 0.25),
        side_point(topo, f, 0, 0.5),
        inside(f, 0.5, 0.25),
    ]);
    let cut = run_cut(&shape, &[path]);
    let mesh = &cut.mesh;
    // No curve enters `g`, but the node on its side splits it in two; the
    // mesh would have a T-junction otherwise (and would not be a manifold:
    // the checker has verified it is).
    assert_eq!(cut.overlay.face_arcs(g), []);
    assert_eq!(mesh.children(g).len(), 2);
    // The face itself: three points on the boundary... four with the node,
    // two inside: 2 * 2 + 4 - 2 children.
    assert_eq!(mesh.children(f).len(), 6);
    assert_eq!(
        cut.stats,
        CutStats {
            fixed_faces: 1,
            delaunay_faces: 1,
            tail_rounds: 1
        }
    );
    assert_eq!(mesh.region_count, 1);
    // One curve, no junction: one arc of two edges.
    assert_eq!(mesh.arcs.len(), 1);
    assert_eq!(mesh.arcs[0].edges.len(), 2);
}

#[test]
fn a_crossing_inside_a_face_is_a_vertex_with_four_arcs() {
    let (shape, f) = fixture();
    let topo = &shape.topology;
    let a = open(&[side_point(topo, f, 0, 0.25), side_point(topo, f, 1, 0.75)]);
    let b = open(&[side_point(topo, f, 2, 0.5), side_point(topo, f, 1, 0.25)]);
    let cut = run_cut(&shape, &[a, b]);
    let mesh = &cut.mesh;
    assert_eq!(cut.overlay.node_count(), cut.overlay.path_node_count() + 1);
    // The crossing is the last vertex, inside the face.
    let crossing = VertexId(mesh.topo.vertex_count() - 1);
    assert!(matches!(mesh.origin[crossing.index()], PathPoint::Face(p) if p.face == f));
    let around: Vec<_> = mesh
        .topo
        .outgoing(crossing)
        .filter(|&h| mesh.is_cut(h))
        .collect();
    assert_eq!(around.len(), 4);
    assert_eq!(mesh.arcs.len(), 4);
    assert_eq!(
        mesh.arcs
            .iter()
            .filter(|arc| arc.curve == key_of(0))
            .count(),
        2
    );
    // Four points on the sides, one inside: 2 + 7 - 2 children.
    assert_eq!(mesh.children(f).len(), 7);
    // The face, and the neighbour that gets two nodes on one side and no
    // arc: neither has a fixed scheme.
    assert_eq!(mesh.children(neighbour(topo, f, 1)).len(), 3);
    assert_eq!(cut.stats.delaunay_faces, 2);
    assert_eq!(cut.stats.fixed_faces, 2);
    assert_eq!(mesh.region_count, 1);
}

#[test]
fn a_curve_that_ends_on_another_makes_a_junction_of_three() {
    let (shape, f) = fixture();
    let topo = &shape.topology;
    // From (0.5, 0) to (0, 0.5); the other ends on it at (0.25, 0.25).
    let through = open(&[side_point(topo, f, 0, 0.5), side_point(topo, f, 2, 0.5)]);
    let stem = open(&[inside(f, 0.5, 0.25), inside(f, 0.25, 0.25)]);
    let cut = run_cut(&shape, &[through, stem]);
    let mesh = &cut.mesh;
    assert_eq!(cut.overlay.node_count(), cut.overlay.path_node_count());
    assert_eq!(mesh.arcs.len(), 3);
    assert!(
        mesh.arcs
            .iter()
            .all(|arc| !arc.ignored && arc.edges.len() == 1)
    );
    let joint = cut
        .overlay
        .find_node(topo, &inside(f, 0.25, 0.25))
        .expect("a node");
    let joint = VertexId(topo.vertex_count() + joint);
    assert_eq!(mesh.origin[joint.index()], inside(f, 0.25, 0.25));
    assert_eq!(
        mesh.topo
            .outgoing(joint)
            .filter(|&h| mesh.is_cut(h))
            .count(),
        3
    );
    assert_eq!(mesh.region_count, 1);
}

#[test]
fn three_curves_through_one_point_meet_in_one_vertex() {
    let (shape, f) = fixture();
    let topo = &shape.topology;
    let a = open(&[side_point(topo, f, 0, 0.25), side_point(topo, f, 1, 0.75)]);
    let b = open(&[side_point(topo, f, 2, 0.75), side_point(topo, f, 1, 0.25)]);
    let c = open(&[corner_point(topo, f, 0), side_point(topo, f, 1, 0.5)]);
    let cut = run_cut(&shape, &[a, b, c]);
    let mesh = &cut.mesh;
    assert_eq!(cut.overlay.defects(), &[]);
    let crossing = VertexId(mesh.topo.vertex_count() - 1);
    assert_eq!(mesh.origin[crossing.index()], inside(f, 0.25, 0.25));
    assert_eq!(
        mesh.topo
            .outgoing(crossing)
            .filter(|&h| mesh.is_cut(h))
            .count(),
        6
    );
    assert_eq!(mesh.arcs.len(), 6);
    // The three curves fence off triangles against the far side, but all
    // their ends are free: still one region.
    assert_eq!(mesh.region_count, 1);

    // Through a point that is not a float: whatever crossings the overlay
    // makes of it, the cut is a mesh.
    let third = 1.0 / 3.0;
    let a = open(&[
        side_point(topo, f, 0, third),
        side_point(topo, f, 1, 2.0 * third),
    ]);
    let b = open(&[
        side_point(topo, f, 2, 2.0 * third),
        side_point(topo, f, 1, third),
    ]);
    let c = open(&[corner_point(topo, f, 0), side_point(topo, f, 1, 0.5)]);
    let cut = run_cut(&shape, &[a, b, c]);
    assert_eq!(cut.overlay.defects(), &[]);
    assert!(cut.mesh.arcs.len() >= 6);
}

/// Length in mm of the step `(du, dv)` in the frame of `face`.
fn step_mm(shape: &Shape, face: FaceId, du: f64, dv: f64) -> f64 {
    let [a, b, c] = shape
        .topology
        .face_positions(face, &shape.positions)
        .expect("a face")
        .map(Vec3A::as_dvec3);
    ((b - a) * du + (c - a) * dv).length()
}

#[test]
fn a_short_tail_past_a_crossing_is_ignored() {
    let (shape, f) = fixture();
    let topo = &shape.topology;
    let through = open(&[side_point(topo, f, 0, 0.5), side_point(topo, f, 2, 0.5)]);
    // Crosses at (0.25, 0.25) and stops 1/32 of a side beyond.
    let over = 1.0 / 32.0;
    assert!(step_mm(&shape, f, over, 0.0) < TAIL_MIN_MM);
    let tail = open(&[inside(f, 0.5, 0.25), inside(f, 0.21875, 0.25)]);
    let cut = run_cut(&shape, &[through, tail]);
    let mesh = &cut.mesh;
    assert_eq!(mesh.arcs.len(), 4);
    let ignored: Vec<_> = mesh.arcs.iter().filter(|arc| arc.ignored).collect();
    assert_eq!(ignored.len(), 1);
    assert_eq!(ignored[0].curve, key_of(1));
    assert!((ignored[0].length_mm - step_mm(&shape, f, over, 0.0)).abs() < 1e-3);
    // The edge is still on the cut, but it does not cut.
    let dropped = mesh
        .arcs
        .iter()
        .position(|arc| arc.ignored)
        .expect("one ignored arc");
    let h = mesh.arc_edges(u32::try_from(dropped).expect("few arcs"))[0];
    assert!(mesh.arc_at(h).is_some() && !mesh.is_cut(h));
    assert_eq!(cut.stats.tail_rounds, 2);

    // A sixteenth more and it is an internal cut.
    let over = 1.0 / 32.0 + 1.0 / 16.0;
    assert!(step_mm(&shape, f, over, 0.0) >= TAIL_MIN_MM);
    let through = open(&[side_point(topo, f, 0, 0.5), side_point(topo, f, 2, 0.5)]);
    let tail = open(&[inside(f, 0.5, 0.25), inside(f, 0.15625, 0.25)]);
    let cut = run_cut(&shape, &[through, tail]);
    assert_eq!(cut.mesh.arcs.len(), 4);
    assert!(cut.mesh.arcs.iter().all(|arc| !arc.ignored));
}

#[test]
fn a_stub_across_a_line_does_not_break_its_arc() {
    let (shape, f) = fixture();
    let topo = &shape.topology;
    let through = open(&[side_point(topo, f, 0, 0.5), side_point(topo, f, 2, 0.5)]);
    // Short on both sides of the line it crosses.
    let stub = open(&[inside(f, 0.28125, 0.25), inside(f, 0.21875, 0.25)]);
    let cut = run_cut(&shape, &[through, stub]);
    let mesh = &cut.mesh;
    assert_eq!(mesh.arcs.len(), 3);
    // The line is one arc of two edges, through the crossing: the stub is
    // not there for it.
    let line: Vec<_> = mesh
        .arcs
        .iter()
        .filter(|arc| arc.curve == key_of(0))
        .collect();
    assert_eq!(line.len(), 1);
    assert_eq!(line[0].edges.len(), 2);
    assert!(!line[0].ignored);
    assert_eq!(mesh.arcs.iter().filter(|arc| arc.ignored).count(), 2);
}

#[test]
fn nested_tails_are_dropped_round_by_round() {
    let (shape, f) = fixture();
    let topo = &shape.topology;
    let unit = 1.0 / 32.0;
    // A stem from the line to a fork, and two twigs from the fork: each
    // piece is short, stem and twig together are not.
    let stem = step_mm(&shape, f, unit, unit);
    let twig = step_mm(&shape, f, unit, 0.0).max(step_mm(&shape, f, 0.0, unit));
    assert!(stem < TAIL_MIN_MM && twig < TAIL_MIN_MM && stem + twig > TAIL_MIN_MM);
    let through = open(&[side_point(topo, f, 0, 0.5), side_point(topo, f, 2, 0.5)]);
    let fork = inside(f, 0.28125, 0.28125);
    let first = open(&[inside(f, 0.25, 0.25), fork, inside(f, 0.3125, 0.28125)]);
    let second = open(&[fork, inside(f, 0.28125, 0.3125)]);
    let cut = run_cut(&shape, &[through, first, second]);
    let mesh = &cut.mesh;
    // The twigs go in the first round, together; the stem, which only then
    // hangs free, in the second. Dropping one twig at a time would have
    // left the other with the stem, long enough to stay.
    assert_eq!(cut.stats.tail_rounds, 3);
    assert_eq!(mesh.arcs.iter().filter(|arc| arc.ignored).count(), 3);
    let line: Vec<_> = mesh.arcs.iter().filter(|arc| !arc.ignored).collect();
    assert_eq!(line.len(), 1);
    assert_eq!(line[0].curve, key_of(0));
    assert_eq!(line[0].edges.len(), 2);
}

#[test]
fn a_closed_line_on_the_plane_is_a_region_of_known_area() {
    let shape = plane();
    let topo = &shape.topology;
    let corners = [(12.0, 13.0), (47.0, 13.0), (47.0, 52.0), (12.0, 52.0)];
    let cut = run_cut(&shape, &[plane_line(topo, &corners, true)]);
    let mesh = &cut.mesh;
    assert_eq!(mesh.region_count, 2);
    let inner = region_at_mm(&shape, mesh, 31.0, 29.0);
    let outer = region_at_mm(&shape, mesh, 5.0, 3.0);
    assert_ne!(inner, outer);
    assert!((cut.report.region_areas[inner as usize] - 35.0 * 39.0).abs() < 1e-2);
    assert!((cut.report.region_areas[outer as usize] - (6400.0 - 35.0 * 39.0)).abs() < 1e-2);
    // Counter-clockwise seen from the side of the normal: the inside is on
    // the left.
    assert_eq!(mesh.arcs.len(), 1);
    assert_eq!(mesh.arcs[0].sides, [inner, outer]);
    assert!((mesh.arcs[0].length_mm - 148.0).abs() < 1e-2);
    // Seeds a hair from the line fall on the right side of it.
    assert_eq!(region_at_mm(&shape, mesh, 12.01, 31.3), inner);
    assert_eq!(region_at_mm(&shape, mesh, 11.99, 31.3), outer);
    assert_eq!(region_at_mm(&shape, mesh, 33.3, 51.99), inner);
    assert_eq!(region_at_mm(&shape, mesh, 33.3, 52.01), outer);
}

#[test]
fn two_lines_that_share_their_ends_make_two_arcs_and_a_dart_stays_inside() {
    let shape = plane();
    let topo = &shape.topology;
    // A lens between two lines from (15, 25) to (55, 25), and a dart from
    // the lower one into the lens.
    let lower = plane_line(topo, &[(15.3, 25.2), (35.0, 14.0), (55.4, 25.1)], false);
    let ends = [lower.points[0], lower.points[lower.points.len() - 1]];
    let mut upper = plane_line(topo, &[(15.3, 25.2), (35.0, 44.0), (55.4, 25.1)], false);
    assert_eq!(
        [upper.points[0], upper.points[upper.points.len() - 1]],
        ends
    );
    upper.points.reverse();
    let dart = plane_line(topo, &[(35.0, 14.0), (35.0, 29.5)], false);
    assert_eq!(
        dart.points[0],
        lower
            .points
            .iter()
            .copied()
            .find(|p| *p == dart.points[0])
            .expect("shared")
    );
    let cut = run_cut(&shape, &[lower, upper, dart]);
    let mesh = &cut.mesh;
    assert_eq!(mesh.region_count, 2);
    let lens = region_at_mm(&shape, mesh, 31.0, 27.0);
    let around = region_at_mm(&shape, mesh, 5.0, 3.0);
    // The lower line is two arcs (the dart leaves from its middle), the
    // upper one arc, the dart one arc with the lens on both sides.
    assert_eq!(mesh.arcs.len(), 4);
    let of = |curve: usize| -> Vec<_> {
        mesh.arcs
            .iter()
            .filter(|arc| arc.curve == key_of(curve))
            .collect()
    };
    assert_eq!(of(0).len(), 2);
    assert!(of(0).iter().all(|arc| arc.sides == [lens, around]));
    assert_eq!(of(1).len(), 1);
    assert_eq!(of(1)[0].sides, [lens, around]);
    assert_eq!(of(2).len(), 1);
    assert_eq!(of(2)[0].sides, [lens, lens]);
    assert!(!of(2)[0].ignored);
    assert!((of(2)[0].length_mm - 15.5).abs() < 1e-3);
}

/// The nodes of a line in the cut: a V drawn with one line from a line to
/// an apex and back, with the apex on a vertex of the mesh, inside an edge
/// and inside a face, and with a node more on each leg. The apex is marked
/// with the angle the line turns by; the nodes on the legs with none; the
/// crossings of the mesh are not nodes; the mouths are the ends of the arc.
#[test]
fn the_nodes_of_a_line_are_marked_with_the_turn_of_the_line() {
    let shape = plane();
    let (topo, pos) = (&shape.topology, shape.positions.as_slice());
    // The waist, and V's from it: mouths at x = 20 and x = 44 on y = 52.5.
    let waist = [(5.0, 52.5), (75.0, 52.5)];
    let mouths = [(20.0, 52.5), (44.0, 52.5)];
    for (what, apex) in [
        ("on a vertex", (30.0, 20.0)),
        ("inside an edge", (35.0, 20.0)),
        ("inside a face", (33.0, 22.0)),
    ] {
        let on_plane = |p: (f64, f64)| plane_point(topo, p.0, p.1);
        assert_eq!(
            matches!(on_plane(apex), PathPoint::Vertex(_)),
            what == "on a vertex"
        );
        assert_eq!(
            matches!(on_plane(apex), PathPoint::Edge { .. }),
            what == "inside an edge"
        );
        // A node halfway down each leg, on the leg: the line does not turn.
        let half =
            |a: (f64, f64), b: (f64, f64)| (f64::midpoint(a.0, b.0), f64::midpoint(a.1, b.1));
        let corners = [
            mouths[0],
            half(mouths[0], apex),
            apex,
            half(apex, mouths[1]),
            mouths[1],
        ];
        let line = plane_line(topo, &corners, false);
        let waist_line = plane_line(topo, &[waist[0], mouths[0], mouths[1], waist[1]], false);
        let place = |p: (f64, f64)| {
            let at = canon(topo, &on_plane(p));
            let found = line.points.iter().position(|q| canon(topo, q) == at);
            u32::try_from(found.expect("a point of the line")).expect("few points")
        };
        let nodes: Vec<u32> = corners.iter().map(|&p| place(p)).collect();
        let paths = [waist_line, line];
        let curves = curves_of(&paths);
        // The oracle of every cut, then this one with the nodes it has.
        run_cut(&shape, &paths);
        let mut ws = CutWorkspace::new();
        let mut ov = Overlay::new();
        overlay_with_nodes(topo, &curves, &[&[], &nodes], &mut ws, &mut ov);
        let mut mesh = CutMesh::new();
        assert_eq!(cut(topo, pos, &ov, &mut ws, &mut mesh), Ok(()));

        let v: Vec<u32> = (0..u32::try_from(mesh.arcs.len()).expect("few"))
            .filter(|&arc| mesh.arcs[arc as usize].curve == key_of(1))
            .collect();
        let &[arc] = v.as_slice() else {
            panic!("{what}: the V is {} arcs", v.len());
        };
        // The waist was given a list without nodes: known, and none.
        assert!((0..u32::try_from(mesh.arcs.len()).expect("few")).all(|a| mesh.arc_nodes_known(a)));
        let edges = mesh.arcs[arc as usize].edges.clone();
        let turns: Vec<(DVec3, f32)> = edges
            .clone()
            .filter_map(|edge| {
                let h = mesh.arc_halfedges[edge as usize];
                let at = mesh.origin[mesh.topo.origin(h).index()].position_f64(topo, pos);
                mesh.arc_node(edge).map(|turn| (at, turn))
            })
            .collect();
        assert_eq!(turns.len(), 3, "{what}: {turns:?}");
        assert!(edges.len() > 8, "{what}: the legs cross the mesh");
        // The angle at the apex, from the corners.
        let leg = |to: (f64, f64)| DVec3::new(to.0 - apex.0, to.1 - apex.1, 0.0);
        let expected = 180.0 - leg(mouths[0]).angle_between(leg(mouths[1])).to_degrees();
        for (k, (at, turn)) in turns.iter().enumerate() {
            let corner = corners[k + 1];
            assert!(at.distance(DVec3::new(corner.0, corner.1, 0.0)) < 1e-3);
            let wanted = if k == 1 { expected } else { 0.0 };
            assert!(
                (f64::from(*turn) - wanted).abs() < 0.01,
                "{what}, node {k}: turns by {turn}, not {wanted}"
            );
        }
        assert!(expected > 120.0, "a dart: {expected}");
        // The turn is measured over a reach shorter than half a leg.
        let shortest = leg(mouths[0]).length().min(leg(mouths[1]).length());
        assert!(NODE_REACH_MM < 0.5 * shortest);
    }
}

/// The dart drawn as a V of the review (M2-a-1, G1): the two legs leave the
/// apex together and part further down. The common stretch is cut once, as
/// an arc of the older leg that the younger shares; below it each leg is
/// its own arc, and the dart is a region.
#[test]
fn a_dart_whose_legs_start_together_is_a_stem_and_two_legs() {
    let shape = plane();
    let topo = &shape.topology;
    let (parting, feet) = ((36.4, 37.2), [(28.4, 22.3), (44.7, 22.3)]);
    let waist = plane_line(topo, &[(0.0, 22.3), feet[0], feet[1], (80.0, 22.3)], false);
    for (apex, backwards) in [
        ((36.1, 53.4), false),
        ((36.1, 53.4), true),
        ((36.3, 43.1), false),
    ] {
        let stem_mm = f64::hypot(apex.0 - parting.0, apex.1 - parting.1);
        let left = plane_line(topo, &[apex, parting, feet[0]], false);
        let mut right = plane_line(topo, &[apex, parting, feet[1]], false);
        // The same points on the common stretch, as the curve evaluator
        // gives them; the younger leg may be drawn towards the apex.
        let together = left
            .points
            .iter()
            .zip(&right.points)
            .take_while(|(a, b)| a == b)
            .count();
        assert!(together >= 3);
        if backwards {
            right.points.reverse();
        }
        let cut = run_cut(&shape, &[waist.clone(), left, right]);
        assert_eq!(cut.overlay.defects(), &[]);
        let mesh = &cut.mesh;
        assert_eq!(mesh.region_count, 3);
        let above = region_at_mm(&shape, mesh, 12.3, 61.7);
        let below = region_at_mm(&shape, mesh, 12.3, 8.4);
        let dart = region_at_mm(&shape, mesh, 36.9, 27.1);
        assert!(above != below && above != dart && below != dart);
        // The waist in three arcs, the older leg in two, the younger in one.
        let arcs = |curve: usize| -> Vec<(u32, &_)> {
            (0_u32..)
                .zip(&mesh.arcs)
                .filter(|(_, arc)| arc.curve == key_of(curve))
                .collect()
        };
        assert_eq!(arcs(0).len(), 3);
        let [(stem, stem_arc), (leg, leg_arc)] = arcs(1)[..] else {
            panic!("the older leg is {} arcs", arcs(1).len());
        };
        let [(other, other_arc)] = arcs(2)[..] else {
            panic!("the younger leg is {} arcs", arcs(2).len());
        };
        // The stem: one chain for both curves, inside the piece above.
        assert_eq!(
            mesh.arc_sharers(stem),
            &[ArcSharer {
                curve: key_of(2),
                forward: !backwards
            }]
        );
        assert_eq!(stem_arc.sides, [above, above]);
        assert!((stem_arc.length_mm - stem_mm).abs() < 1e-3);
        assert_eq!(stem_arc.ignored, stem_mm < TAIL_MIN_MM);
        assert_eq!(cut.report.shared_arcs, 1);
        // The legs: each of one curve, between the dart and the piece.
        assert_eq!(
            (mesh.arc_sharers(leg), mesh.arc_sharers(other)),
            (&[][..], &[][..])
        );
        // Seen from outside, the dart is on the left of the left leg going
        // down, and on the right of the right one.
        assert_eq!(leg_arc.sides, [dart, above]);
        let expected = if backwards {
            [dart, above]
        } else {
            [above, dart]
        };
        assert_eq!(other_arc.sides, expected);
        assert!(!leg_arc.ignored && !other_arc.ignored);
        // Nothing of no area came out of the common stretch.
        assert!(cut.report.region_areas.iter().all(|&area| area > 1.0));
        assert_eq!(cut.report.zero_area_faces, 0);
    }
}

/// An arc has the same curves along all of it: where a curve joins another
/// halfway, the arc of the older ends and a shared one starts, though only
/// two cut edges meet there.
#[test]
fn an_arc_ends_where_another_curve_joins_it() {
    let (shape, f) = fixture();
    let topo = &shape.topology;
    let g = neighbour(topo, f, 1);
    let (joint, parting) = (side_point(topo, f, 1, 0.5), inside(g, 0.25, 0.25));
    let older = open(&[inside(f, 0.25, 0.25), joint, parting, inside(g, 0.5, 0.25)]);
    let younger = open(&[inside(g, 0.25, 0.5), parting, joint]);
    let cut = run_cut(&shape, &[older, younger]);
    assert_eq!(cut.overlay.defects(), &[]);
    let mesh = &cut.mesh;
    assert_eq!(mesh.region_count, 1);
    let shape_of: Vec<(u32, usize, Vec<ArcSharer>)> = (0_u32..)
        .zip(&mesh.arcs)
        .map(|(index, arc)| (arc.curve, arc.edges.len(), mesh.arc_sharers(index).to_vec()))
        .collect();
    let shared = vec![ArcSharer {
        curve: key_of(1),
        forward: false,
    }];
    assert_eq!(
        shape_of,
        [
            (key_of(0), 1, vec![]),
            (key_of(0), 1, shared),
            (key_of(0), 1, vec![]),
            (key_of(1), 1, vec![]),
        ]
    );
    assert!(mesh.arcs.iter().all(|arc| !arc.ignored));
}

/// The hook that makes the cut refuse a curve: the error no overlay of this
/// crate can produce, for the callers that must handle it.
#[test]
fn the_cut_refuses_the_curves_it_is_told_to() {
    let (shape, f) = fixture();
    let (topo, pos) = (&shape.topology, shape.positions.as_slice());
    let g = neighbour(topo, f, 1);
    let (joint, parting) = (side_point(topo, f, 1, 0.5), inside(g, 0.25, 0.25));
    let paths = [
        open(&[inside(f, 0.25, 0.25), joint, parting, inside(g, 0.5, 0.25)]),
        // Only along the first: every arc of it is shared.
        open(&[joint, parting]),
        open(&[side_point(topo, f, 0, 0.5), side_point(topo, f, 2, 0.5)]),
    ];
    let curves = curves_of(&paths);
    let mut ws = CutWorkspace::new();
    let mut ov = Overlay::new();
    let mut mesh = CutMesh::new();
    let refused = |curve: usize| {
        Err(CutError::Unsplittable {
            curve: key_of(curve),
            face: f,
        })
    };
    // The smallest key of those named that are in the overlay.
    ws.refuse_curves(&[key_of(2), key_of(0), 999]);
    overlay(topo, &curves, &mut ws, &mut ov);
    assert_eq!(cut(topo, pos, &ov, &mut ws, &mut mesh), refused(0));
    assert_eq!(mesh, CutMesh::new());
    // Without that curve the next one named is refused, and so on: what a
    // caller does, one curve per round.
    overlay(topo, &curves[1..], &mut ws, &mut ov);
    assert_eq!(ov.defects(), &[]);
    assert_eq!(cut(topo, pos, &ov, &mut ws, &mut mesh), refused(2));
    overlay(topo, &curves[1..2], &mut ws, &mut ov);
    assert_eq!(cut(topo, pos, &ov, &mut ws, &mut mesh), Ok(()));
    assert_eq!(mesh.arcs.len(), 1);
    // A curve that only shares the arcs of another is refused as well.
    ws.refuse_curves(&[key_of(1)]);
    overlay(topo, &curves[..2], &mut ws, &mut ov);
    assert_eq!(
        ov.defects(),
        &[(
            key_of(1),
            mou_mesh::cut::CurveDefect::Overlap {
                other: key_of(0),
                point: 0
            }
        )]
    );
    assert_eq!(cut(topo, pos, &ov, &mut ws, &mut mesh), Ok(()));
    // Off again.
    ws.refuse_curves(&[]);
    overlay(topo, &curves, &mut ws, &mut ov);
    assert_eq!(cut(topo, pos, &ov, &mut ws, &mut mesh), Ok(()));
    check_cut(topo, pos, &ov, &mesh);
}

#[test]
fn on_an_open_surface_the_boundary_closes_the_regions() {
    let shape = plane();
    let topo = &shape.topology;
    // From one side of the square to the other.
    let across = plane_line(topo, &[(25.0, 0.0), (33.0, 80.0)], false);
    let cut = run_cut(&shape, &[across]);
    assert_eq!(cut.mesh.region_count, 2);
    assert_eq!(cut.mesh.arcs.len(), 1);
    assert_ne!(cut.mesh.arcs[0].sides[0], cut.mesh.arcs[0].sides[1]);

    // Along the boundary: nothing to cut, the mesh is the plane.
    let rim = plane_line(topo, &[(0.0, 0.0), (80.0, 0.0), (80.0, 30.0)], false);
    let cut = run_cut(&shape, &[rim]);
    assert_eq!(cut.mesh.topo, *topo);
    assert_eq!(cut.mesh.arcs.len(), 0);
    assert_eq!(cut.mesh.region_count, 1);

    // Along the boundary through points inside its edges: the edges are
    // split, still nothing is cut.
    let rim = plane_line(topo, &[(3.0, 0.0), (47.0, 0.0)], false);
    let cut = run_cut(&shape, &[rim]);
    assert_eq!(cut.mesh.topo.vertex_count(), topo.vertex_count() + 2);
    assert_eq!(cut.mesh.arcs.len(), 0);

    // From the boundary inwards, 6 mm: it reaches the boundary at one end
    // but hangs free at the other, and it is short.
    let nick = plane_line(topo, &[(25.0, 0.0), (26.0, 6.0)], false);
    let cut = run_cut(&shape, &[nick]);
    assert!(cut.mesh.arcs.iter().all(|arc| arc.ignored));
    // 23 mm: a cut from the boundary, with the same region on both sides.
    let slit = plane_line(topo, &[(25.0, 0.0), (26.0, 23.0)], false);
    let cut = run_cut(&shape, &[slit]);
    assert_eq!(cut.mesh.arcs.len(), 1);
    assert!(!cut.mesh.arcs[0].ignored);
    assert_eq!(cut.mesh.arcs[0].sides, [0, 0]);
}

#[test]
fn a_line_that_runs_onto_the_boundary_and_off_again_is_two_arcs() {
    let shape = plane();
    let topo = &shape.topology;
    // Down to the lower side, along it for two cells, up again.
    let path = plane_line(
        topo,
        &[(20.0, 25.0), (20.0, 0.0), (40.0, 0.0), (40.0, 25.0)],
        false,
    );
    let cut = run_cut(&shape, &[path]);
    let mesh = &cut.mesh;
    // The stretch on the boundary is not a cut; the two stretches inside
    // are, each from its free end to the boundary.
    assert_eq!(mesh.arcs.len(), 2);
    assert!(
        mesh.arcs
            .iter()
            .all(|arc| (arc.length_mm - 25.0).abs() < 1e-6)
    );
    assert_eq!(mesh.region_count, 1);
}

#[test]
fn an_overlay_of_another_body_is_an_error_not_a_panic() {
    let (shape, f) = fixture();
    let topo = &shape.topology;
    let path = open(&[
        inside(f, 0.25, 0.25),
        side_point(topo, f, 0, 0.5),
        inside(neighbour(topo, f, 0), 0.25, 0.25),
    ]);
    let curves = [CutCurve {
        key: 7,
        path: &path,
    }];
    let mut ws = CutWorkspace::new();
    let mut ov = Overlay::new();
    overlay(topo, &curves, &mut ws, &mut ov);
    let mut mesh = CutMesh::new();
    assert_eq!(cut(topo, &shape.positions, &ov, &mut ws, &mut mesh), Ok(()));
    assert!(mesh.topo.face_count() > topo.face_count());

    // Too few positions.
    let short = &shape.positions[..shape.positions.len() - 1];
    assert_eq!(
        cut(topo, short, &ov, &mut ws, &mut mesh),
        Err(CutError::Mismatch)
    );
    assert_eq!(mesh, CutMesh::new());

    // A smaller body: the overlay names faces it does not have.
    let small = shapes::cube();
    assert_eq!(
        cut(&small.topology, &small.positions, &ov, &mut ws, &mut mesh),
        Err(CutError::Mismatch)
    );
    assert_eq!(mesh, CutMesh::new());
    assert_eq!(
        mesh.region_at(SurfacePoint {
            face: f,
            uv: [0.2, 0.2]
        }),
        None
    );
    assert_eq!(mesh.children(f), 0..0);

    // A body of the same size with other faces: whatever comes out, it is
    // an answer.
    let torus = shapes::torus(10, 9);
    assert_eq!(torus.topology.face_count(), topo.face_count());
    let _ = cut(&torus.topology, &torus.positions, &ov, &mut ws, &mut mesh);

    // And the workspace still cuts.
    assert_eq!(cut(topo, &shape.positions, &ov, &mut ws, &mut mesh), Ok(()));
    check_cut(topo, &shape.positions, &ov, &mesh);
}

/// Two faces on the same three vertices are a sphere, and a valid topology.
/// A line from a corner to the opposite side would need two edges between
/// the same two vertices, one in each face, which a topology cannot hold:
/// the cut says so and leaves nothing half done.
#[test]
fn a_cut_the_topology_cannot_hold_is_an_error() {
    let topo = Topology::from_triangles(3, &[[0, 1, 2], [0, 2, 1]]).expect("a pillow");
    let pos = [Vec3A::ZERO, Vec3A::X * 100.0, Vec3A::Y * 100.0];
    let f = FaceId(0);
    let path = open(&[corner_point(&topo, f, 0), side_point(&topo, f, 1, 0.5)]);
    assert_eq!(path.validate(&topo), Ok(()));
    let curves = [CutCurve {
        key: 3,
        path: &path,
    }];
    let mut ws = CutWorkspace::new();
    let mut ov = Overlay::new();
    overlay(&topo, &curves, &mut ws, &mut ov);
    assert_eq!(ov.defects(), &[]);
    let mut mesh = CutMesh::new();
    let result = cut(&topo, &pos, &ov, &mut ws, &mut mesh);
    assert!(matches!(result, Err(CutError::Topology(_))), "{result:?}");
    assert_eq!(mesh, CutMesh::new());
    // Without the line the pillow is cut (into itself).
    overlay(&topo, &[], &mut ws, &mut ov);
    assert_eq!(cut(&topo, &pos, &ov, &mut ws, &mut mesh), Ok(()));
    assert_eq!(mesh.topo, topo);
    assert_eq!(mesh.region_count, 1);
}

#[test]
fn positions_follow_the_body_to_another_size() {
    let (shape, f) = fixture();
    let topo = &shape.topology;
    let a = open(&[side_point(topo, f, 0, 0.25), side_point(topo, f, 1, 0.75)]);
    let b = open(&[side_point(topo, f, 2, 0.5), side_point(topo, f, 1, 0.25)]);
    let cut = run_cut(&shape, &[a, b]);
    let stretched: Vec<Vec3A> = shape
        .positions
        .iter()
        .map(|&p| p * Vec3A::new(1.3, 0.8, 1.1))
        .collect();
    let mut out = vec![Vec3A::ZERO; 3];
    cut.mesh.positions(topo, &stretched, &mut out);
    assert_eq!(out.len(), cut.mesh.topo.vertex_count() as usize);
    for (v, p) in out.iter().enumerate() {
        assert_eq!(*p, cut.mesh.origin[v].position(topo, &stretched));
    }
    // Too few positions: no panic, and nothing made up.
    cut.mesh.positions(topo, &stretched[..10], &mut out);
    assert_eq!(out.len(), cut.mesh.topo.vertex_count() as usize);
    assert!(out[10].is_nan());
}

#[test]
fn the_buffers_stop_growing_after_the_first_cut() {
    let shape = plane();
    let topo = &shape.topology;
    let paths = [
        plane_line(
            topo,
            &[(12.0, 13.0), (47.0, 13.0), (47.0, 52.0), (12.0, 52.0)],
            true,
        ),
        plane_line(topo, &[(5.0, 31.0), (71.0, 36.0)], false),
        plane_line(topo, &[(33.0, 4.0), (29.0, 75.0)], false),
    ];
    let curves = curves_of(&paths);
    let mut ws = CutWorkspace::new();
    let mut ov = Overlay::new();
    let mut mesh = CutMesh::new();
    overlay(topo, &curves, &mut ws, &mut ov);
    assert_eq!(cut(topo, &shape.positions, &ov, &mut ws, &mut mesh), Ok(()));
    let sizes = |mesh: &CutMesh| {
        (
            (mesh.origin.as_ptr(), mesh.origin.capacity()),
            (mesh.parent.as_ptr(), mesh.parent.capacity()),
            (mesh.region.as_ptr(), mesh.region.capacity()),
            (mesh.arcs.as_ptr(), mesh.arcs.capacity()),
            (mesh.arc_halfedges.as_ptr(), mesh.arc_halfedges.capacity()),
            (mesh.topo.indices().as_ptr(), mesh.topo.indices().len()),
        )
    };
    let before = sizes(&mesh);
    let first = mesh.clone();
    for _ in 0..3 {
        assert_eq!(cut(topo, &shape.positions, &ov, &mut ws, &mut mesh), Ok(()));
        assert_eq!(sizes(&mesh), before);
    }
    assert_eq!(mesh, first);
    assert!(mesh.region_count >= 5);
}

// ---------------------------------------------------------------------------
// Random paths on the shapes
// ---------------------------------------------------------------------------

fn test_shapes() -> Vec<(&'static str, Shape)> {
    vec![
        ("cube", shapes::cube()),
        ("plane", shapes::grid(3, 2)),
        ("sphere", shapes::icosphere(2)),
        ("torus", shapes::torus(4, 3)),
    ]
}

/// Totals over the cases of a property test.
#[derive(Debug, Default)]
struct Totals {
    cases: u32,
    cutting: u32,
    fixed_faces: u32,
    delaunay_faces: u32,
    regions: u32,
    arcs: u32,
    ignored_arcs: u32,
    separating_arcs: u32,
    tail_rounds_max: u32,
}

impl Totals {
    fn add(&mut self, cut: &Cut, paths: &[SurfacePath]) {
        self.cases += 1;
        self.cutting += u32::try_from(paths.len() - cut.overlay.defects().len()).expect("few");
        self.fixed_faces += cut.stats.fixed_faces;
        self.delaunay_faces += cut.stats.delaunay_faces;
        self.regions += cut.report.regions;
        self.arcs += cut.report.arcs;
        self.ignored_arcs += cut.report.ignored_arcs;
        self.separating_arcs += cut.report.separating_arcs;
        self.tail_rounds_max = self.tail_rounds_max.max(cut.stats.tail_rounds);
    }
}

/// One case on a lattice: short walks in a handful of faces, which meet
/// often and exactly (on vertices, on shared points, at crossings that are
/// lattice points) and close small loops.
fn lattice_case(seed: u64, totals: &mut Totals) {
    let mut rng = Rng(seed);
    let shapes = test_shapes();
    let (_, shape) = &shapes[rng.below(shapes.len())];
    let topo = &shape.topology;
    let lattice = [2, 3, 4, 4, 5, 6, 8, 8][rng.below(8)];
    let faces = 1 + u32::try_from(rng.below(6)).expect("fits in u32");
    let curves = 1 + rng.below(6);
    let reuse = [0.0, 0.2, 0.5][rng.below(3)];
    let mut walker = Walker {
        topo,
        rng,
        lattice,
        faces: faces.min(topo.face_count()),
        pool: Vec::new(),
        reuse,
    };
    let paths: Vec<SurfacePath> = (0..curves)
        .map(|_| {
            let len = 2 + walker.rng.below(6);
            walker.walk(len)
        })
        .collect();
    let cut = run_cut(shape, &paths);
    totals.add(&cut, &paths);
}

/// One case with free coordinates: longer walks that cross where no path
/// has a point and pass a hair from the vertices.
fn free_case(seed: u64, totals: &mut Totals) {
    let mut rng = Rng(seed);
    let shapes = test_shapes();
    let (_, shape) = &shapes[rng.below(shapes.len())];
    let topo = &shape.topology;
    let faces = 1 + u32::try_from(rng.below(8)).expect("fits in u32");
    let curves = 2 + rng.below(7);
    let reuse = [0.0, 0.1, 0.3][rng.below(3)];
    let mut walker = Walker {
        topo,
        rng,
        lattice: 0,
        faces: faces.min(topo.face_count()),
        pool: Vec::new(),
        reuse,
    };
    let paths: Vec<SurfacePath> = (0..curves)
        .map(|_| {
            let len = 2 + walker.rng.below(5);
            walker.walk(len)
        })
        .collect();
    let cut = run_cut(shape, &paths);
    totals.add(&cut, &paths);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1200))]

    #[test]
    fn lattice_walks_cut_into_a_mesh(seed in any::<u64>()) {
        lattice_case(seed, &mut Totals::default());
    }

    #[test]
    fn free_walks_cut_into_a_mesh(seed in any::<u64>()) {
        free_case(seed, &mut Totals::default());
    }
}

/// The two generators with fixed seeds: always the same cases, and the mix
/// the property tests are meant to cover (both ways to split a face, tails
/// that are dropped, lines that separate regions).
#[test]
fn the_random_cases_cover_every_outcome() {
    let mut lattice = Totals::default();
    let mut free = Totals::default();
    for seed in 0..1500 {
        lattice_case(seed, &mut lattice);
        free_case(seed, &mut free);
    }
    eprintln!("lattice: {lattice:?}\nfree: {free:?}");
    for totals in [&lattice, &free] {
        assert!(totals.cutting > 1000, "{totals:?}");
        assert!(totals.fixed_faces > 1000, "{totals:?}");
        assert!(totals.delaunay_faces > 1000, "{totals:?}");
        assert!(totals.arcs > 3000, "{totals:?}");
    }
    assert!(lattice.regions > lattice.cases + 300, "{lattice:?}");
    assert!(lattice.separating_arcs > 300, "{lattice:?}");
    assert!(lattice.ignored_arcs > 100, "{lattice:?}");
    assert!(lattice.tail_rounds_max >= 3, "{lattice:?}");
}

/// A long run of the two generators, to be launched by hand:
/// `cargo test -p mou-mesh --release --test cut_props -- --ignored soak`.
#[test]
#[ignore = "long: run by hand"]
fn soak() {
    let mut lattice = Totals::default();
    let mut free = Totals::default();
    for seed in 0..200_000_u64 {
        lattice_case(seed.wrapping_mul(0x9E37_79B9) + 17, &mut lattice);
        free_case(seed.wrapping_mul(0x85EB_CA6B) + 29, &mut free);
    }
    eprintln!("lattice: {lattice:?}\nfree: {free:?}");
}

// ---------------------------------------------------------------------------
// With the body: sections of the shapes, the bodice and random lines on the
// real body
// ---------------------------------------------------------------------------

#[cfg(feature = "body")]
#[path = "../benches/cut/bodice.rs"]
mod bodice;

#[cfg(feature = "body")]
mod with_body {
    use super::*;
    use mou_mesh::body::recipes::section_loops;
    use mou_mesh::body::zones::FaceZone;
    use mou_mesh::body::{
        BodyAsset, Fitter, LandmarkKey, MorphWeights, RefLineKey, SizeRow, apply_morph,
    };

    /// The asset under version control.
    const ASSET: &[u8] = include_bytes!("../../../assets/body/female-v1.moubody");

    /// The sizes the plan asks for: the smallest, a middle one, the largest.
    const SIZES: [u32; 3] = [38, 44, 54];

    fn body_at(asset: &BodyAsset, size: u32) -> Vec<Vec3A> {
        let target = SizeRow::of(size).expect("the size exists").measurements();
        let mut weights = MorphWeights::zero();
        let fit = Fitter::new(asset).fit(&target, &mut weights);
        assert!(fit.converged, "size {size}");
        let mut pos = vec![Vec3A::ZERO; asset.neutral.len()];
        apply_morph(asset, &weights, &mut pos);
        pos
    }

    /// The loops where the plane through `through` with normal `normal`
    /// cuts the surface.
    fn plane_loops(
        topo: &Topology,
        pos: &[Vec3A],
        through: DVec3,
        normal: DVec3,
    ) -> Vec<SurfacePath> {
        let field: Vec<f64> = pos
            .iter()
            .map(|p| (p.as_dvec3() - through).dot(normal))
            .collect();
        section_loops(topo, &field).expect("the surface is closed")
    }

    /// Sections of the closed shapes by planes through their vertices and
    /// by planes at random: closed loops that cross each other, pass
    /// through vertices and run along edges. Many regions.
    fn sections_case(seed: u64, totals: &mut Totals) {
        let mut rng = Rng(seed);
        let shapes = [shapes::cube(), shapes::icosphere(3), shapes::torus(6, 5)];
        let shape = &shapes[rng.below(shapes.len())];
        let n = shape.positions.len();
        let mut paths = Vec::new();
        for _ in 0..2 + rng.below(4) {
            let corner = |rng: &mut Rng| shape.positions[rng.below(n)].as_dvec3();
            let free = |rng: &mut Rng| {
                DVec3::new(
                    rng.range(-300.0, 300.0),
                    rng.range(-300.0, 300.0),
                    rng.range(-300.0, 300.0),
                )
            };
            let (a, b, c) = match rng.below(3) {
                0 => (corner(&mut rng), corner(&mut rng), corner(&mut rng)),
                1 => (corner(&mut rng), corner(&mut rng), free(&mut rng)),
                _ => (free(&mut rng), free(&mut rng), free(&mut rng)),
            };
            paths.extend(plane_loops(
                &shape.topology,
                &shape.positions,
                a,
                (b - a).cross(c - a),
            ));
        }
        paths.truncate(12);
        let cut = run_cut(shape, &paths);
        totals.add(&cut, &paths);
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(300))]

        #[test]
        fn sections_cut_into_a_mesh(seed in any::<u64>()) {
            sections_case(seed, &mut Totals::default());
        }
    }

    #[test]
    fn the_section_cases_make_many_regions() {
        let mut totals = Totals::default();
        for seed in 0..400 {
            sections_case(seed, &mut totals);
        }
        eprintln!("sections: {totals:?}");
        assert!(totals.regions > 3 * totals.cases, "{totals:?}");
        assert!(totals.separating_arcs > 1000, "{totals:?}");
        assert!(totals.delaunay_faces > 500, "{totals:?}");
    }

    /// A point of the front half way between centre front and left
    /// princess line and between waist and bust: well inside a panel of the
    /// bodice.
    fn seed_on_the_front(asset: &BodyAsset, pos: &[Vec3A]) -> SurfacePoint {
        let topo = &asset.topology;
        let landmark = |key: LandmarkKey| {
            asset
                .refs
                .landmark_position(key, topo, pos)
                .expect("the body has every landmark")
        };
        let (bust, waist) = (
            landmark(LandmarkKey::BustApexL),
            landmark(LandmarkKey::WaistFront),
        );
        let target = DVec3::new(0.5 * bust.x, f64::midpoint(bust.y, waist.y), bust.z);
        let centre = |f: u32| {
            let [a, b, c] = topo
                .face_positions(FaceId(f), pos)
                .expect("a face of the body");
            ((a + b + c) / 3.0).as_dvec3()
        };
        let nearest = (0..topo.face_count())
            .min_by(|&f, &g| {
                centre(f)
                    .distance_squared(target)
                    .total_cmp(&centre(g).distance_squared(target))
            })
            .expect("the body has faces");
        SurfacePoint {
            face: FaceId(nearest),
            uv: [0.3, 0.3],
        }
    }

    /// The bodice of `benches/cut/bodice.rs` at three sizes: it cuts, the
    /// mesh passes every check, and the regions are the pieces one expects.
    #[test]
    // One story from the lines to the pieces, with the numbers of the report.
    #[allow(clippy::too_many_lines)]
    fn a_bodice_on_the_real_body_cuts_into_pieces() {
        let asset = BodyAsset::decode(ASSET).expect("the versioned asset decodes");
        let topo = &asset.topology;
        for size in SIZES {
            let pos = body_at(&asset, size);
            let shape = Shape {
                topology: topo.clone(),
                positions: pos.clone(),
            };
            let lines = bodice::bodice_lines(&asset, &pos);
            let paths: Vec<SurfacePath> = lines.iter().map(|line| line.path.clone()).collect();
            let cut = run_cut(&shape, &paths);
            let mesh = &cut.mesh;
            assert_eq!(cut.overlay.defects(), &[], "size {size}");

            let ignored: Vec<(&str, f64)> = mesh
                .arcs
                .iter()
                .filter(|arc| arc.ignored)
                .map(|arc| (lines[((arc.curve - 100) / 10) as usize].name, arc.length_mm))
                .collect();
            let mut areas: Vec<f64> = cut.report.region_areas.clone();
            areas.sort_by(|a, b| b.total_cmp(a));
            eprintln!(
                "size {size}: {} faces ({} of the body, {} split: {} fixed, {} Delaunay), \
                 {} vertices (+{}), {} regions, {} cut edges, {} arcs ({} separating, {} ignored: \
                 {ignored:?}), tail rounds {}; areas cm2 {:?}",
                mesh.topo.face_count(),
                topo.face_count(),
                cut.report.split_faces,
                cut.stats.fixed_faces,
                cut.stats.delaunay_faces,
                mesh.topo.vertex_count(),
                mesh.topo.vertex_count() - topo.vertex_count(),
                mesh.region_count,
                cut.report.cut_edges,
                mesh.arcs.len(),
                cut.report.separating_arcs,
                cut.report.ignored_arcs,
                cut.stats.tail_rounds,
                areas
                    .iter()
                    .map(|a| (a / 100.0).round())
                    .collect::<Vec<_>>(),
            );
            assert!(
                mesh.region_count >= 12,
                "size {size}: {}",
                mesh.region_count
            );
            // The lines of the bodice run a little past the lines they end
            // on: the ends under 10 mm are ignored, the others are cuts
            // inside a piece.
            let inner: Vec<(&str, f64)> = mesh
                .arcs
                .iter()
                .filter(|arc| !arc.ignored && arc.sides[0] == arc.sides[1])
                .map(|arc| {
                    let name = lines[((arc.curve - 100) / 10) as usize].name;
                    (name, arc.length_mm.round())
                })
                .collect();
            eprintln!("size {size}: cuts inside a piece {inner:?}");
            assert!(
                cut.report.ignored_arcs >= 2,
                "size {size}: {:?}",
                cut.report
            );
            assert!(
                cut.stats.fixed_faces > 5 * cut.stats.delaunay_faces,
                "size {size}"
            );

            // Zones come down from the face of the body (D33). The region
            // of the bust point is a piece one can wear; the one of the
            // head is not.
            let zone_of = |region: u32| {
                FaceZone::of_faces(
                    &asset.zones,
                    mesh.region_faces(region)
                        .iter()
                        .map(|f| mesh.parent[f.index()]),
                )
            };
            let head = (0..mesh.region_count)
                .filter(|&r| zone_of(r).intersects(FaceZone::HEAD))
                .collect::<Vec<_>>();
            assert_eq!(head.len(), 1, "size {size}: the head is in one region");
            assert!(!zone_of(head[0]).is_wearable());
            let wearable = (0..mesh.region_count)
                .filter(|&r| zone_of(r).is_wearable())
                .count();
            assert!(
                wearable >= 10,
                "size {size}: {wearable} regions one can wear"
            );
            // The body and the lines are symmetric: the regions come in
            // pairs of equal area, left and right, but for those across the
            // middle.
            let paired = areas
                .windows(2)
                .filter(|w| (w[0] - w[1]).abs() < 0.005 * w[0])
                .count();
            assert!(
                2 * paired + 3 >= areas.len(),
                "size {size}: {paired} pairs among {} regions",
                areas.len()
            );
            // A seed on the front is in a piece one can wear, of a
            // sensible size.
            let seed = seed_on_the_front(&asset, &pos);
            let piece = mesh.region_at(seed).expect("a point of the body");
            assert!(zone_of(piece).is_wearable(), "size {size}");
            let area = cut.report.region_areas[piece as usize];
            eprintln!("size {size}: the piece under the seed measures {area:.0} mm2");
            assert!(area > 3_000.0 && area < 60_000.0, "size {size}: {area} mm2");
        }
    }

    /// 2,000 sets of 4 to 12 lines on the real body, at the three sizes:
    /// reference lines and plane sections through the torso. Every set
    /// cuts; one in twenty goes through the whole checker.
    #[test]
    fn random_lines_on_the_real_body() {
        let asset = BodyAsset::decode(ASSET).expect("the versioned asset decodes");
        let topo = &asset.topology;
        let mut ws = CutWorkspace::new();
        let mut ov = Overlay::new();
        let mut mesh = CutMesh::new();
        let mut sets = 0;
        let (mut regions, mut ignored, mut delaunay, mut defects) = (0, 0, 0, 0);
        for size in SIZES {
            let pos = body_at(&asset, size);
            let shape = Shape {
                topology: topo.clone(),
                positions: pos.clone(),
            };
            let mut rng = Rng(u64::from(size));
            // A pool of sections, drawn from again and again: a section of
            // the whole body costs more than the cut.
            let pool: Vec<SurfacePath> = (0..160)
                .filter_map(|_| {
                    let through = DVec3::new(
                        rng.range(-120.0, 120.0),
                        rng.range(900.0, 1350.0),
                        rng.range(-60.0, 60.0),
                    );
                    let normal = DVec3::new(
                        rng.range(-1.0, 1.0),
                        rng.range(-1.0, 1.0),
                        rng.range(-1.0, 1.0),
                    );
                    plane_loops(topo, &pos, through, normal)
                        .into_iter()
                        .max_by_key(|path| path.points.len())
                })
                .collect();
            let per_size = if size == 44 { 668 } else { 666 };
            for set in 0..per_size {
                let count = 4 + rng.below(9);
                let mut paths: Vec<SurfacePath> = Vec::new();
                while paths.len() < count {
                    if rng.chance(0.3) {
                        let key = RefLineKey::ALL[rng.below(RefLineKey::ALL.len())];
                        paths.push(asset.refs.line(key).expect("line").clone());
                    } else {
                        let mut path = pool[rng.below(pool.len())].clone();
                        // Half of the sections are opened: a stretch of
                        // the loop, with two free ends.
                        if rng.chance(0.5) && path.points.len() > 20 {
                            let keep = 10 + rng.below(path.points.len() - 15);
                            let from = rng.below(path.points.len());
                            path.points.rotate_left(from);
                            path.points.truncate(keep);
                            path.closed = false;
                        }
                        paths.push(path);
                    }
                }
                sets += 1;
                if set % 20 == 0 {
                    let cut = run_cut(&shape, &paths);
                    regions += cut.report.regions;
                    ignored += cut.report.ignored_arcs;
                    delaunay += cut.stats.delaunay_faces;
                    defects += cut.overlay.defects().len();
                    continue;
                }
                let curves = curves_of(&paths);
                overlay(topo, &curves, &mut ws, &mut ov);
                assert_eq!(
                    super::cut(topo, &pos, &ov, &mut ws, &mut mesh),
                    Ok(()),
                    "size {size}, set {set}"
                );
                assert!(mesh.region_count >= 1);
            }
        }
        eprintln!(
            "random lines on the body: {sets} sets; in the {} checked: {regions} regions, \
             {ignored} ignored arcs, {delaunay} Delaunay faces, {defects} defective curves",
            sets / 20 + 3
        );
        assert_eq!(sets, 2000);
        assert!(regions > 500);
    }
}
