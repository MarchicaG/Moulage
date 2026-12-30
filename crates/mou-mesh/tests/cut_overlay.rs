//! Tests of the overlay of the curves (task M2-T04).
//!
//! - one case written by hand for every way curves meet the mesh and each
//!   other: through a vertex, along an edge, touching an edge and coming
//!   back, crossing inside a face, ending on another curve (T), two curves
//!   through one point of an edge, a figure eight, a fold-back, curves that
//!   run together (along an edge, inside a face, three at once, one way and
//!   the other, crossed by another), a line drawn twice, a short tail, a
//!   crossing a hair from an edge, three curves through one point;
//! - property tests on sphere, torus, plane and cube with random valid
//!   paths, on a lattice (where exact degeneracies are the rule) and with
//!   free coordinates (where the rounding of the crossings is at work): no
//!   panic, every node once, the arcs of a face meet only at shared nodes,
//!   every segment of every curve that cuts is a chain of arcs (its own, or
//!   those of older curves it runs along), and the defects are exactly
//!   those a quadratic oracle finds;
//! - with the feature `body`: sections of the shapes through vertices and
//!   along edges, and bodice lines on the real body at sizes 38, 44 and 54.
//!
//! The oracle is written apart from the overlay: it compares every pair of
//! segments that share a face with the textbook segment test (Cormen et al.,
//! "Introduction to Algorithms", 33.1) on `orient2d`.

#![cfg(feature = "cut")]
// Exact comparisons are the point; a, b, c, d, f, p, q, s, t, u, v are the
// usual names of points, faces and parameters.
#![allow(clippy::float_cmp, clippy::many_single_char_names)]

use std::collections::{BTreeMap, HashSet};

use glam::DVec2;
use mou_math::orient2d;
use mou_mesh::cut::overlay::EDGE_PARAM_STEPS;
use mou_mesh::cut::{CurveDefect, CutCurve, CutWorkspace, Overlay, OverlayArc, overlay, point_uv};
use mou_mesh::{EdgeId, FaceId, HalfEdgeId, PathPoint, SurfacePath, Topology, VertexId, shapes};
use proptest::prelude::*;

#[path = "cut_common/mod.rs"]
mod cut_common;
use cut_common::{
    Rng, Seg, Walker, canon, closed, common_faces, corner_point, faces_of, inside, key_of,
    neighbour, open, run, segments, side_point, test_shapes, uv,
};

// ---------------------------------------------------------------------------
// The oracle
// ---------------------------------------------------------------------------

/// Bits of a point: equal exactly when the points are the same place.
fn bits(point: &PathPoint) -> (u8, u32, u64, u64) {
    match *point {
        PathPoint::Vertex(v) => (0, v.0, 0, 0),
        PathPoint::Edge { edge, t } => (1, edge.0, t.to_bits(), 0),
        PathPoint::Face(p) => (
            2,
            p.face.0,
            u64::from(p.uv[0].to_bits()),
            u64::from(p.uv[1].to_bits()),
        ),
    }
}

fn sign(x: f64) -> i8 {
    if x > 0.0 {
        1
    } else if x < 0.0 {
        -1
    } else {
        0
    }
}

/// Whether `p` is on the closed segment `a b`.
fn on_segment(a: DVec2, b: DVec2, p: DVec2) -> bool {
    orient2d(a, b, p) == 0.0
        && a.x.min(b.x) <= p.x
        && p.x <= a.x.max(b.x)
        && a.y.min(b.y) <= p.y
        && p.y <= a.y.max(b.y)
}

/// Whether the closed segments `a b` and `c d` have a common point.
fn segments_meet(a: DVec2, b: DVec2, c: DVec2, d: DVec2) -> bool {
    let d1 = sign(orient2d(c, d, a));
    let d2 = sign(orient2d(c, d, b));
    let d3 = sign(orient2d(a, b, c));
    let d4 = sign(orient2d(a, b, d));
    (d1 * d2 < 0 && d3 * d4 < 0)
        || on_segment(c, d, a)
        || on_segment(c, d, b)
        || on_segment(a, b, c)
        || on_segment(a, b, d)
}

/// Whether the segments `a b` and `c d` share a stretch of positive length.
fn segments_overlap(a: DVec2, b: DVec2, c: DVec2, d: DVec2) -> bool {
    if orient2d(a, b, c) != 0.0 || orient2d(a, b, d) != 0.0 {
        return false;
    }
    // On one line: project on the axis along which `a b` is not degenerate.
    let axis = usize::from(a.x == b.x);
    let (lo1, hi1) = (a[axis].min(b[axis]), a[axis].max(b[axis]));
    let (lo2, hi2) = (c[axis].min(d[axis]), c[axis].max(d[axis]));
    lo1.max(lo2) < hi1.min(hi2)
}

/// The segments of a path by the faces they lie on (one, or two for a
/// segment along an edge).
fn by_face(topo: &Topology, path: &SurfacePath) -> BTreeMap<u32, Vec<Seg>> {
    let mut map: BTreeMap<u32, Vec<Seg>> = BTreeMap::new();
    for seg in segments(topo, path) {
        for face in common_faces(topo, &[seg.a, seg.b]) {
            map.entry(face.0).or_default().push(seg);
        }
    }
    map
}

/// Whether the path is simple: no point twice, no two segments with a common
/// point other than the joint of two consecutive ones.
fn oracle_simple(topo: &Topology, path: &SurfacePath) -> bool {
    let n = path.points.len();
    let mut seen = HashSet::new();
    if !path
        .points
        .iter()
        .all(|p| seen.insert(bits(&canon(topo, p))))
    {
        return false;
    }
    let count = if path.closed { n } else { n.saturating_sub(1) };
    for (&face, segs) in &by_face(topo, path) {
        for (k, s) in segs.iter().enumerate() {
            for t in &segs[k + 1..] {
                let (a, b) = (uv(topo, &s.a, face), uv(topo, &s.b, face));
                let (c, d) = (uv(topo, &t.a, face), uv(topo, &t.b, face));
                // `t` comes after `s` in the path.
                let follows = t.index == s.index + 1;
                let wraps = path.closed && s.index == 0 && t.index + 1 == count;
                let touch = if follows {
                    // Joint: b == c. Anything more is a fold.
                    on_segment(c, d, a) || on_segment(a, b, d)
                } else if wraps {
                    // Joint: d == a.
                    on_segment(c, d, b) || on_segment(a, b, c)
                } else {
                    segments_meet(a, b, c, d)
                };
                if touch {
                    return false;
                }
            }
        }
    }
    true
}

/// The segments of `p` that run along a segment of `q`: their indices.
fn oracle_overlaps(topo: &Topology, p: &SurfacePath, q: &SurfacePath) -> Vec<usize> {
    let (mp, mq) = (by_face(topo, p), by_face(topo, q));
    let mut found = Vec::new();
    for (&face, segs) in &mp {
        let Some(others) = mq.get(&face) else {
            continue;
        };
        for s in segs {
            for t in others {
                let (a, b) = (uv(topo, &s.a, face), uv(topo, &s.b, face));
                let (c, d) = (uv(topo, &t.a, face), uv(topo, &t.b, face));
                if segments_overlap(a, b, c, d) {
                    found.push(s.index);
                }
            }
        }
    }
    found.sort_unstable();
    found.dedup();
    found
}

/// Whether the segment `a b` of a face runs along one of its sides.
fn on_side(a: DVec2, b: DVec2) -> bool {
    let on_hypotenuse = |p: DVec2| orient2d(DVec2::X, DVec2::Y, p) == 0.0;
    (a.x == 0.0 && b.x == 0.0)
        || (a.y == 0.0 && b.y == 0.0)
        || (on_hypotenuse(a) && on_hypotenuse(b))
}

/// Whether two segments join the same two places.
fn same_segment(s: &Seg, t: &Seg) -> bool {
    let (sa, sb, ta, tb) = (bits(&s.a), bits(&s.b), bits(&t.a), bits(&t.b));
    (sa == ta && sb == tb) || (sa == tb && sb == ta)
}

/// The pairs of a segment of `p` and a segment of `q` that, inside a face,
/// have a stretch in common without being the same segment. Along a mesh
/// edge any two segments share what they have in common, and nothing is
/// found.
fn oracle_partial(topo: &Topology, p: &SurfacePath, q: &SurfacePath) -> Vec<(Seg, Seg)> {
    let (mp, mq) = (by_face(topo, p), by_face(topo, q));
    let mut found = Vec::new();
    for (&face, segs) in &mp {
        let Some(others) = mq.get(&face) else {
            continue;
        };
        for s in segs {
            for t in others {
                let (a, b) = (uv(topo, &s.a, face), uv(topo, &s.b, face));
                let (c, d) = (uv(topo, &t.a, face), uv(topo, &t.b, face));
                if !on_side(a, b) && !same_segment(s, t) && segments_overlap(a, b, c, d) {
                    found.push((*s, *t));
                }
            }
        }
    }
    found
}

/// Whether all of segment `s` runs along segments of the paths `older`:
/// inside a face, one of them is the same segment; along a mesh edge, their
/// stretches of the edge cover it.
fn oracle_ridden(topo: &Topology, s: &Seg, older: &[&SurfacePath]) -> bool {
    let face = common_faces(topo, &[s.a, s.b])[0];
    let (a, b) = (uv(topo, &s.a, face.0), uv(topo, &s.b, face.0));
    let axis = usize::from(a.x == b.x);
    let (lo, hi) = (a[axis].min(b[axis]), a[axis].max(b[axis]));
    let mut covered: Vec<(f64, f64)> = Vec::new();
    for path in older {
        for t in segments(topo, path) {
            if !common_faces(topo, &[t.a, t.b]).contains(&face) {
                continue;
            }
            let (c, d) = (uv(topo, &t.a, face.0), uv(topo, &t.b, face.0));
            if orient2d(a, b, c) != 0.0 || orient2d(a, b, d) != 0.0 {
                continue;
            }
            if on_side(a, b) {
                covered.push((c[axis].min(d[axis]), c[axis].max(d[axis])));
            } else if same_segment(s, &t) {
                covered.push((lo, hi));
            }
        }
    }
    covered.sort_by(|x, y| x.0.total_cmp(&y.0));
    let mut reach = lo;
    for (from, to) in covered {
        if from > reach {
            break;
        }
        reach = reach.max(to);
    }
    reach >= hi
}

/// What the oracle expects of each curve.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Expect {
    Cuts,
    SelfContact,
    /// Inside a face, on a part of a segment of an older curve.
    Overlap,
    /// Every stretch of it runs along older curves.
    Double,
}

/// The defects, by the rules of the overlay. The curves of the tests are in
/// the order of their keys: the older curves are those before.
///
/// A segment on a part of another, inside a face, is charged to the younger
/// of the two curves the segments belong to, where a segment that several
/// curves have belongs to the oldest of them. The curves charged leave
/// together, and the rest is looked at again, until nothing is found.
fn oracle_defects(topo: &Topology, paths: &[SurfacePath]) -> Vec<Expect> {
    let count = paths.len();
    let simple: Vec<bool> = paths.iter().map(|p| oracle_simple(topo, p)).collect();
    let segs: Vec<Vec<Seg>> = paths.iter().map(|p| segments(topo, p)).collect();
    let mut active = simple.clone();
    let mut partial = vec![false; count];
    loop {
        let owner = |i: usize, s: &Seg| {
            (0..i)
                .find(|&k| active[k] && segs[k].iter().any(|t| same_segment(s, t)))
                .unwrap_or(i)
        };
        let mut charged = vec![false; count];
        for i in (0..count).filter(|&i| active[i]) {
            for j in (0..i).filter(|&j| active[j]) {
                for (s, t) in oracle_partial(topo, &paths[i], &paths[j]) {
                    charged[owner(i, &s).max(owner(j, &t))] = true;
                }
            }
        }
        if !charged.contains(&true) {
            break;
        }
        for k in (0..count).filter(|&k| charged[k]) {
            active[k] = false;
            partial[k] = true;
        }
    }
    (0..count)
        .map(|i| {
            if !simple[i] {
                return Expect::SelfContact;
            }
            if partial[i] {
                return Expect::Overlap;
            }
            let older: Vec<&SurfacePath> =
                (0..i).filter(|&j| active[j]).map(|j| &paths[j]).collect();
            if !segs[i].is_empty() && segs[i].iter().all(|s| oracle_ridden(topo, s, &older)) {
                Expect::Double
            } else {
                Expect::Cuts
            }
        })
        .collect()
}

/// Sizes of an overlay, for the reports of the tests.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct Stats {
    nodes: u32,
    crossings: u32,
    face_arcs: u32,
    edge_arcs: u32,
    /// Arcs of curves that run along an arc of an older curve.
    shared: u32,
    unsplittable: u32,
}

/// Where an arc is: inside a face or along an edge.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Home {
    Face(u32),
    Edge(u32),
}

/// Checks everything the overlay promises, against the paths it was given.
/// Returns its sizes.
#[allow(clippy::too_many_lines)]
fn check_overlay(topo: &Topology, paths: &[SurfacePath], out: &Overlay) -> Stats {
    let points = out.node_points();
    let count = out.node_count();
    assert_eq!(count as usize, points.len());
    let path_nodes = out.path_node_count();
    assert!(path_nodes <= count);

    // Defects: at most one per curve, in the order of the curves.
    let mut defect: Vec<Option<CurveDefect>> = vec![None; paths.len()];
    let mut last = None;
    for &(key, d) in out.defects() {
        let index = (0..paths.len())
            .find(|&i| key_of(i) == key)
            .expect("the defect names a curve");
        assert!(last < Some(index), "defects out of order");
        last = Some(index);
        defect[index] = Some(d);
    }

    // Nodes: valid, each place once, in key order; crossings strictly inside
    // their face, at coordinates no other node of the face has.
    let mut seen = HashSet::new();
    let mut previous = None;
    for (n, point) in points.iter().enumerate() {
        let is_path_node = n < path_nodes as usize;
        match *point {
            PathPoint::Vertex(v) => assert!(v.0 < topo.vertex_count()),
            PathPoint::Edge { edge, t } => {
                assert_eq!(topo.edge(edge.halfedge()), edge);
                assert!(t > 0.0 && t < 1.0);
                assert_eq!((t * EDGE_PARAM_STEPS).fract(), 0.0, "parameter not rounded");
            }
            PathPoint::Face(p) => {
                assert!(p.face.0 < topo.face_count());
                let at = out
                    .node_uv(topo, u32::try_from(n).expect("fits in u32"), p.face)
                    .expect("a node in a face has coordinates there");
                assert!(at.x > 0.0 && at.y > 0.0, "node {n} not inside its face");
                let hyp = orient2d(DVec2::X, DVec2::Y, at);
                assert!(hyp > 0.0, "node {n} not inside its face");
                assert!(
                    seen.insert((p.face.0, at.x.to_bits(), at.y.to_bits())),
                    "node {n} repeats a place"
                );
                // The point is the place, at the precision of a path point.
                #[allow(clippy::cast_possible_truncation)]
                let rounded = [at.x as f32, at.y as f32];
                assert_eq!(p.uv, rounded, "node {n}");
                if is_path_node {
                    assert!(p.is_canonical());
                }
            }
        }
        if is_path_node {
            assert!(previous < Some(bits(point)), "path nodes out of order");
            previous = Some(bits(point));
        } else {
            assert!(
                matches!(point, PathPoint::Face(_)),
                "a crossing is in a face"
            );
        }
    }

    // Every point of every curve that cuts is a node; nothing else is.
    let mut used = HashSet::new();
    for (i, path) in paths.iter().enumerate() {
        if defect[i].is_some() || path.points.len() < 2 {
            continue;
        }
        for p in &path.points {
            let node = out
                .find_node(topo, p)
                .expect("a point of a curve is a node");
            assert_eq!(bits(&points[node as usize]), bits(&canon(topo, p)));
            used.insert(node);
        }
    }
    assert_eq!(
        used.len(),
        path_nodes as usize,
        "a node belongs to no curve"
    );

    // Arcs by (curve, segment), with where they are.
    let mut arcs_of: BTreeMap<(u32, u32), Vec<(OverlayArc, Home)>> = BTreeMap::new();
    let mut stats = Stats {
        nodes: count,
        crossings: count - path_nodes,
        ..Stats::default()
    };

    // Faces.
    let faces = out.faces();
    assert!(
        faces.windows(2).all(|w| w[0] < w[1]),
        "faces not increasing"
    );
    let listed: HashSet<u32> = faces.iter().map(|f| f.0).collect();
    for f in 0..topo.face_count() {
        assert_eq!(
            out.face_arcs(FaceId(f)).is_empty(),
            !listed.contains(&f),
            "face {f}"
        );
    }
    for &face in faces {
        let arcs = out.face_arcs(face);
        stats.face_arcs += u32::try_from(arcs.len()).expect("few arcs");
        let ends: Vec<(DVec2, DVec2)> = arcs
            .iter()
            .map(|arc| {
                assert!(arc.a < count && arc.b < count && arc.a != arc.b);
                let a = out.node_uv(topo, arc.a, face).expect("arc end on the face");
                let b = out.node_uv(topo, arc.b, face).expect("arc end on the face");
                // Not along a side of the face.
                let on_side = (a.x == 0.0 && b.x == 0.0)
                    || (a.y == 0.0 && b.y == 0.0)
                    || (orient2d(DVec2::X, DVec2::Y, a) == 0.0
                        && orient2d(DVec2::X, DVec2::Y, b) == 0.0);
                assert!(!on_side, "face {face}: an arc along a side");
                (a, b)
            })
            .collect();
        for (i, s) in arcs.iter().enumerate() {
            arcs_of
                .entry((s.curve, s.segment))
                .or_default()
                .push((*s, Home::Face(face.0)));
            for (j, t) in arcs.iter().enumerate().skip(i + 1) {
                let ((a, b), (c, d)) = (ends[i], ends[j]);
                let shared = [s.a == t.a, s.a == t.b, s.b == t.a, s.b == t.b];
                let ok = match shared.iter().filter(|&&x| x).count() {
                    0 => !segments_meet(a, b, c, d),
                    1 => {
                        // The far end of each is off the other.
                        let far_s = if shared[0] || shared[1] { b } else { a };
                        let far_t = if shared[0] || shared[2] { d } else { c };
                        !on_segment(c, d, far_s) && !on_segment(a, b, far_t)
                    }
                    _ => false,
                };
                assert!(ok, "face {face}: arcs {s:?} and {t:?} meet outside a node");
            }
        }
    }

    // Edges.
    let edges = out.edges();
    assert!(
        edges.windows(2).all(|w| w[0] < w[1]),
        "edges not increasing"
    );
    let mut edge_nodes_total = 0;
    for &edge in edges {
        assert_eq!(topo.edge(edge.halfedge()), edge);
        let nodes = out.edge_nodes(edge);
        let arcs = out.edge_arcs(edge);
        assert!(
            !nodes.is_empty() || !arcs.is_empty(),
            "edge {edge} is empty"
        );
        edge_nodes_total += nodes.len();
        let param = |n: u32| match points[n as usize] {
            PathPoint::Edge { edge: e, t } if e == edge => t,
            PathPoint::Vertex(v) if v == topo.edge_vertices(edge)[0] => 0.0,
            PathPoint::Vertex(v) if v == topo.edge_vertices(edge)[1] => 1.0,
            other => panic!("edge {edge}: node {n} at {other:?} is not on the edge"),
        };
        let inner: Vec<f64> = nodes.clone().map(param).collect();
        assert!(inner.iter().all(|&t| t > 0.0 && t < 1.0));
        assert!(inner.windows(2).all(|w| w[0] < w[1]), "edge {edge}: order");
        stats.edge_arcs += u32::try_from(arcs.len()).expect("few arcs");
        let mut reach = 0.0;
        for arc in arcs {
            arcs_of
                .entry((arc.curve, arc.segment))
                .or_default()
                .push((*arc, Home::Edge(edge.0)));
            let (ta, tb) = (param(arc.a), param(arc.b));
            let (lo, hi) = (ta.min(tb), ta.max(tb));
            assert!(lo < hi);
            assert!(lo >= reach, "edge {edge}: two arcs on one stretch");
            assert!(
                !inner.iter().any(|&t| lo < t && t < hi),
                "edge {edge}: a node inside an arc"
            );
            reach = hi;
        }
    }
    let on_edges = points
        .iter()
        .filter(|p| matches!(p, PathPoint::Edge { .. }))
        .count();
    assert_eq!(
        edge_nodes_total, on_edges,
        "a node on an edge is not listed"
    );
    let unlisted = topo.edges().filter(|e| !edges.contains(e)).take(64);
    for edge in unlisted {
        assert!(out.edge_nodes(edge).is_empty() && out.edge_arcs(edge).is_empty());
    }
    assert_eq!(out.arc_count(), stats.face_arcs + stats.edge_arcs);

    // Where curves run together: every shared arc rides on an arc of an
    // older curve between the same two nodes, and is found from them.
    let ends = |arc: &OverlayArc| (arc.a.min(arc.b), arc.a.max(arc.b));
    let owner_at: BTreeMap<(u32, u32), OverlayArc> = arcs_of
        .values()
        .flatten()
        .map(|(arc, _)| (ends(arc), *arc))
        .collect();
    assert_eq!(
        owner_at.len(),
        out.arc_count() as usize,
        "two arcs between the same two nodes"
    );
    let shared = out.shared_arcs();
    stats.shared = u32::try_from(shared.len()).expect("few arcs");
    let order = |arc: &OverlayArc| (ends(arc), arc.curve, arc.segment);
    assert!(
        shared.windows(2).all(|w| order(&w[0]) < order(&w[1])),
        "shared arcs out of order"
    );
    let mut riding_of: BTreeMap<(u32, u32), Vec<OverlayArc>> = BTreeMap::new();
    for arc in shared {
        let owner = owner_at
            .get(&ends(arc))
            .unwrap_or_else(|| panic!("{arc:?} rides on no arc"));
        assert!(owner.curve < arc.curve, "{arc:?} rides on {owner:?}");
        assert!(out.sharers(arc.a, arc.b).contains(arc));
        assert_eq!(out.sharers(arc.a, arc.b), out.sharers(arc.b, arc.a));
        riding_of
            .entry((arc.curve, arc.segment))
            .or_default()
            .push(*arc);
    }
    for (&(a, b), owner) in &owner_at {
        let sharers = out.sharers(a, b);
        assert!(
            sharers
                .iter()
                .all(|arc| ends(arc) == (a, b) && arc.curve > owner.curve)
        );
        assert!(sharers.windows(2).all(|w| w[0].curve < w[1].curve));
    }
    assert_eq!(
        owner_at
            .keys()
            .map(|&(a, b)| out.sharers(a, b).len())
            .sum::<usize>(),
        shared.len()
    );

    // Every segment of every curve that cuts is one chain of arcs, in one
    // face or along one edge: its own, or those of the older curves it runs
    // along. No other arc exists.
    let none = Vec::new();
    let mut chained = 0;
    let mut riding = 0;
    for (i, path) in paths.iter().enumerate() {
        if matches!(defect[i], Some(CurveDefect::Unsplittable { .. })) {
            stats.unsplittable += 1;
        }
        if defect[i].is_some() {
            continue;
        }
        let mut own = false;
        for seg in segments(topo, path) {
            let tag = (key_of(i), u32::try_from(seg.index).expect("short path"));
            let arcs = arcs_of.get(&tag).map_or(&[][..], Vec::as_slice);
            let rides = riding_of.get(&tag).unwrap_or(&none);
            assert!(
                !arcs.is_empty() || !rides.is_empty(),
                "curve {i}, segment {}: no arc",
                seg.index
            );
            own |= !arcs.is_empty();
            assert!(
                arcs.iter().all(|(_, home)| *home == arcs[0].1),
                "curve {i}, segment {}: arcs in several places",
                seg.index
            );
            let end = out.find_node(topo, &seg.b).expect("node");
            let mut at = out.find_node(topo, &seg.a).expect("node");
            let mut left: Vec<OverlayArc> = arcs.iter().map(|(arc, _)| *arc).collect();
            left.extend(rides);
            while at != end {
                let next = left
                    .iter()
                    .position(|arc| arc.a == at)
                    .unwrap_or_else(|| panic!("curve {i}, segment {}: broken chain", seg.index));
                at = left.swap_remove(next).b;
            }
            assert!(
                left.is_empty(),
                "curve {i}, segment {}: spare arcs",
                seg.index
            );
            chained += arcs.len();
            riding += rides.len();
        }
        // A curve that cuts has an arc of its own.
        assert!(own || path.points.len() < 2, "curve {i} only rides");
    }
    assert_eq!(chained, out.arc_count() as usize, "arcs of no curve");
    assert_eq!(riding, shared.len(), "shared arcs of no curve");
    stats
}

/// Checks the defects against the oracle. `Unsplittable` is the only one
/// the oracle does not predict: it may replace `Cuts`, and since a curve
/// that leaves gives its arcs to those that ran along it, with one of them
/// around the oracle no longer knows which curves have no arc of their own.
fn check_defects(topo: &Topology, paths: &[SurfacePath], out: &Overlay) {
    let expected = oracle_defects(topo, paths);
    let got: BTreeMap<u32, CurveDefect> = out.defects().iter().copied().collect();
    let impossible = got
        .values()
        .any(|d| matches!(d, CurveDefect::Unsplittable { .. }));
    let mut ws = CutWorkspace::new();
    for (i, path) in paths.iter().enumerate() {
        let d = got.get(&key_of(i)).copied();
        let n = u32::try_from(path.points.len()).expect("short path");
        // The older curve the defect names, and that this one runs along it
        // from the segment named.
        let along_older = |other: u32, point: u32| {
            let j = (0..i)
                .find(|&j| key_of(j) == other)
                .unwrap_or_else(|| panic!("curve {i}: {other} is not the key of an older curve"));
            assert!(
                oracle_overlaps(topo, path, &paths[j]).contains(&(point as usize)),
                "curve {i}: segment {point} does not run along curve {j}"
            );
            assert_ne!(expected[j], Expect::SelfContact);
            j
        };
        match (expected[i], d) {
            (Expect::Cuts, None | Some(CurveDefect::Unsplittable { .. })) => {}
            (Expect::SelfContact, Some(CurveDefect::SelfContact { point })) => {
                assert!(point < n, "curve {i}: point {point} of {n}");
            }
            (Expect::Overlap, Some(CurveDefect::Overlap { other, point })) => {
                let j = along_older(other, point);
                assert!(
                    oracle_partial(topo, path, &paths[j])
                        .iter()
                        .any(|(s, _)| s.index == point as usize),
                    "curve {i}: segment {point} is not on a part of a segment of curve {j}"
                );
            }
            (Expect::Double, Some(CurveDefect::Overlap { other, point })) => {
                along_older(other, point);
            }
            (Expect::Cuts, Some(CurveDefect::Overlap { other, point })) if impossible => {
                along_older(other, point);
            }
            (Expect::Double, None | Some(CurveDefect::Unsplittable { .. })) if impossible => {}
            (e, d) => panic!("curve {i}: the oracle says {e:?}, the overlay {d:?}"),
        }
        // The check of one path alone agrees.
        let alone = path.check_simple(topo, &mut ws);
        match expected[i] {
            Expect::SelfContact => {
                assert!(
                    matches!(alone, Err(CurveDefect::SelfContact { .. })),
                    "curve {i}: {alone:?}"
                );
                assert_eq!(alone.err(), d, "curve {i}");
            }
            _ => assert_eq!(alone, Ok(()), "curve {i}"),
        }
    }
}

/// Runs the overlay, checks it against the oracle and for determinism (a
/// second run with other buffers, and one that reuses dirty buffers).
fn run_checked(topo: &Topology, paths: &[SurfacePath]) -> (Overlay, Stats) {
    for (i, path) in paths.iter().enumerate() {
        assert_eq!(
            path.validate(topo),
            Ok(()),
            "path {i} of the test is not valid"
        );
    }
    let out = run(topo, paths);
    let stats = check_overlay(topo, paths, &out);
    check_defects(topo, paths, &out);
    // Same answer from buffers that held something else: the same curves in
    // reverse order first.
    let curves: Vec<CutCurve<'_>> = paths
        .iter()
        .enumerate()
        .map(|(index, path)| CutCurve {
            key: key_of(index),
            path,
        })
        .collect();
    let reversed: Vec<CutCurve<'_>> = curves.iter().rev().copied().collect();
    let mut ws = CutWorkspace::new();
    let mut again = Overlay::new();
    overlay(topo, &reversed, &mut ws, &mut again);
    // Which curves cut, and which of those that run together an arc belongs
    // to, depends on their keys, not on the order they are given in (the
    // blame for an impossible crossing may).
    let impossible = |o: &Overlay| {
        o.defects()
            .iter()
            .any(|(_, d)| matches!(d, CurveDefect::Unsplittable { .. }))
    };
    if !impossible(&out) && !impossible(&again) {
        let by_key = |o: &Overlay| o.defects().iter().copied().collect::<BTreeMap<_, _>>();
        assert_eq!(by_key(&again), by_key(&out));
        assert_eq!(again.path_node_count(), out.path_node_count());
        // Without crossings the nodes have the same numbers: the same arcs.
        if again.node_count() == again.path_node_count()
            && out.node_count() == out.path_node_count()
        {
            assert_eq!(again.arc_count(), out.arc_count());
            assert_eq!(again.shared_arcs(), out.shared_arcs());
        }
    }
    overlay(topo, &curves, &mut ws, &mut again);
    assert_eq!(again, out, "the overlay depends on what the buffers held");
    (out, stats)
}

// ---------------------------------------------------------------------------
// Cases written by hand
// ---------------------------------------------------------------------------

/// A closed shape and a face of it, with its three neighbours.
fn fixture() -> (Topology, FaceId) {
    (shapes::icosphere(3).topology, FaceId(40))
}

#[test]
fn a_lone_segment_is_one_arc() {
    let (topo, f) = fixture();
    let path = open(&[side_point(&topo, f, 0, 0.25), side_point(&topo, f, 1, 0.5)]);
    let (out, stats) = run_checked(&topo, &[path]);
    assert_eq!(out.defects(), &[]);
    assert_eq!(
        stats,
        Stats {
            nodes: 2,
            face_arcs: 1,
            ..Stats::default()
        }
    );
    assert_eq!(out.faces(), &[f]);
    // The nodes are numbered by edge, not by the order in the path.
    let a = out
        .find_node(&topo, &side_point(&topo, f, 0, 0.25))
        .expect("a node");
    let b = out
        .find_node(&topo, &side_point(&topo, f, 1, 0.5))
        .expect("a node");
    assert_eq!((a.min(b), a.max(b)), (0, 1));
    assert_eq!(
        out.face_arcs(f),
        &[OverlayArc {
            a,
            b,
            curve: key_of(0),
            segment: 0
        }]
    );
    // Both edges carry a node: the faces beyond them must be split too.
    assert_eq!(out.edges().len(), 2);
    for &edge in out.edges() {
        assert_eq!(out.edge_nodes(edge).len(), 1);
        assert_eq!(out.edge_arcs(edge), []);
    }
}

#[test]
fn nothing_in_nothing_out() {
    let (topo, f) = fixture();
    let (out, stats) = run_checked(&topo, &[]);
    assert_eq!(stats, Stats::default());
    assert!(out.faces().is_empty() && out.edges().is_empty() && out.defects().is_empty());
    // Paths without segments cut nothing and are not defects.
    let (out, stats) = run_checked(&topo, &[SurfacePath::new(), open(&[inside(f, 0.25, 0.25)])]);
    assert_eq!(stats, Stats::default());
    assert_eq!(out.defects(), []);
}

#[test]
fn two_curves_through_a_vertex_share_it() {
    let (topo, f) = fixture();
    let v = topo.face_vertices(f)[0];
    let fan: Vec<FaceId> = topo.outgoing(v).map(HalfEdgeId::face).collect();
    assert!(fan.len() >= 5);
    let others: Vec<FaceId> = fan.iter().copied().filter(|&g| g != f).collect();
    let a = open(&[
        inside(f, 0.25, 0.5),
        PathPoint::Vertex(v),
        inside(others[1], 0.25, 0.25),
    ]);
    let b = open(&[
        side_point(&topo, f, 1, 0.5),
        PathPoint::Vertex(v),
        inside(others[2], 0.25, 0.5),
    ]);
    let (out, stats) = run_checked(&topo, &[a, b]);
    assert_eq!(out.defects(), &[]);
    // Four points of their own and the shared vertex; no crossing node.
    assert_eq!(
        stats,
        Stats {
            nodes: 5,
            face_arcs: 4,
            ..Stats::default()
        }
    );
    assert_eq!(out.node_points()[0], PathPoint::Vertex(v));
    assert_eq!(out.face_arcs(f).len(), 2);
}

#[test]
fn a_curve_along_an_edge_is_split_where_another_crosses_it() {
    let (topo, f) = fixture();
    let g = neighbour(&topo, f, 0);
    let along = open(&[corner_point(&topo, f, 0), corner_point(&topo, f, 1)]);
    let across = open(&[
        inside(f, 0.25, 0.25),
        side_point(&topo, f, 0, 0.5),
        inside(g, 0.25, 0.25),
    ]);
    let edge = topo.edge(topo.halfedge(f, 0));
    let (out, stats) = run_checked(&topo, &[along.clone(), across]);
    assert_eq!(out.defects(), &[]);
    assert_eq!(
        stats,
        Stats {
            nodes: 5,
            face_arcs: 2,
            edge_arcs: 2,
            ..Stats::default()
        }
    );
    assert_eq!(out.edge_nodes(edge).len(), 1);
    let middle = out.edge_nodes(edge).start;
    let arcs = out.edge_arcs(edge);
    assert!(
        arcs.iter()
            .all(|arc| arc.curve == key_of(0) && arc.segment == 0)
    );
    // The two pieces follow each other in the direction of the curve.
    let (first, second) = if arcs[0].b == middle {
        (arcs[0], arcs[1])
    } else {
        (arcs[1], arcs[0])
    };
    assert_eq!((first.b, second.a), (middle, middle));
    assert_eq!(out.node_points()[first.a as usize], along.points[0]);
    assert_eq!(out.node_points()[second.b as usize], along.points[1]);

    // Alone, the edge is one arc and carries no node.
    let (out, stats) = run_checked(&topo, &[along]);
    assert_eq!(
        stats,
        Stats {
            nodes: 2,
            edge_arcs: 1,
            ..Stats::default()
        }
    );
    assert_eq!(out.edges(), &[edge]);
    assert!(out.edge_nodes(edge).is_empty() && out.faces().is_empty());
}

#[test]
fn a_stretch_inside_an_edge_and_a_curve_that_ends_on_it() {
    let (topo, f) = fixture();
    let along = open(&[side_point(&topo, f, 0, 0.25), side_point(&topo, f, 0, 0.75)]);
    // Ends on the edge, inside the stretch: a T on a mesh edge.
    let tee = open(&[inside(f, 0.25, 0.5), side_point(&topo, f, 0, 0.5)]);
    // Ends on the edge outside the stretch.
    let beside = open(&[inside(f, 0.5, 0.25), side_point(&topo, f, 0, 0.875)]);
    let edge = topo.edge(topo.halfedge(f, 0));
    let (out, stats) = run_checked(&topo, &[along, tee, beside]);
    assert_eq!(out.defects(), &[]);
    assert_eq!(
        stats,
        Stats {
            nodes: 6,
            face_arcs: 2,
            edge_arcs: 2,
            ..Stats::default()
        }
    );
    assert_eq!(out.edge_nodes(edge).len(), 4);
}

#[test]
fn touching_an_edge_and_coming_back_leaves_a_node_for_the_other_face() {
    let (topo, f) = fixture();
    let g = neighbour(&topo, f, 0);
    let path = open(&[
        inside(f, 0.25, 0.25),
        side_point(&topo, f, 0, 0.5),
        inside(f, 0.5, 0.25),
    ]);
    let edge = topo.edge(topo.halfedge(f, 0));
    let (out, stats) = run_checked(&topo, &[path]);
    assert_eq!(out.defects(), &[]);
    assert_eq!(
        stats,
        Stats {
            nodes: 3,
            face_arcs: 2,
            ..Stats::default()
        }
    );
    assert_eq!(out.faces(), &[f]);
    assert_eq!(out.face_arcs(g), []);
    assert_eq!(out.edge_nodes(edge).len(), 1);
}

#[test]
fn two_curves_that_cross_in_a_face_get_a_node_there() {
    let (topo, f) = fixture();
    // (0.25, 0) -> (0.5, 0.5) and (0.75, 0) -> (0, 0.5) cross at (0.375, 0.25).
    let a = open(&[side_point(&topo, f, 0, 0.25), side_point(&topo, f, 1, 0.5)]);
    let b = open(&[side_point(&topo, f, 0, 0.75), side_point(&topo, f, 2, 0.5)]);
    let (out, stats) = run_checked(&topo, &[a, b]);
    assert_eq!(out.defects(), &[]);
    assert_eq!(
        stats,
        Stats {
            nodes: 5,
            crossings: 1,
            face_arcs: 4,
            ..Stats::default()
        }
    );
    assert_eq!(out.path_node_count(), 4);
    assert_eq!(out.node_points()[4], inside(f, 0.375, 0.25));
    // In order: the two pieces of the first curve, then those of the second.
    let arcs = out.face_arcs(f);
    assert_eq!(
        arcs.iter().map(|arc| arc.curve).collect::<Vec<_>>(),
        [100, 100, 110, 110]
    );
    assert_eq!((arcs[0].b, arcs[1].a, arcs[2].b, arcs[3].a), (4, 4, 4, 4));
    // A crossing is not a point of a path.
    assert_eq!(out.find_node(&topo, &inside(f, 0.375, 0.25)), None);
}

#[test]
fn a_curve_that_ends_on_another_splits_it_without_a_new_node() {
    let (topo, f) = fixture();
    // (0.25, 0) -> (0.25, 0.75), and one that ends on it at (0.25, 0.5).
    let through = open(&[side_point(&topo, f, 0, 0.25), side_point(&topo, f, 1, 0.75)]);
    let tee = open(&[side_point(&topo, f, 2, 0.5), inside(f, 0.25, 0.5)]);
    let (out, stats) = run_checked(&topo, &[through, tee]);
    assert_eq!(out.defects(), &[]);
    assert_eq!(
        stats,
        Stats {
            nodes: 4,
            face_arcs: 3,
            ..Stats::default()
        }
    );
    let end = out.find_node(&topo, &inside(f, 0.25, 0.5)).expect("a node");
    let arcs = out.face_arcs(f);
    assert_eq!((arcs[0].b, arcs[1].a, arcs[2].b), (end, end, end));
}

#[test]
fn a_short_tail_past_a_crossing_stays_as_an_arc() {
    let (topo, f) = fixture();
    let through = open(&[side_point(&topo, f, 0, 0.25), side_point(&topo, f, 1, 0.75)]);
    // Crosses at (0.25, 0.5) and stops just beyond, in the middle of the face.
    let tail = open(&[side_point(&topo, f, 2, 0.5), inside(f, 0.375, 0.5)]);
    let (out, stats) = run_checked(&topo, &[through, tail]);
    assert_eq!(out.defects(), &[]);
    assert_eq!(
        stats,
        Stats {
            nodes: 5,
            crossings: 1,
            face_arcs: 4,
            ..Stats::default()
        }
    );
    // The tail: from the crossing to the free end, which no other arc touches.
    let free = out
        .find_node(&topo, &inside(f, 0.375, 0.5))
        .expect("a node");
    let touching: Vec<_> = out
        .face_arcs(f)
        .iter()
        .filter(|arc| arc.a == free || arc.b == free)
        .collect();
    assert_eq!(touching.len(), 1);
    assert_eq!(touching[0].a, 4);
}

#[test]
fn two_curves_through_one_point_of_an_edge_share_the_node() {
    let (topo, f) = fixture();
    let g = neighbour(&topo, f, 0);
    let shared = side_point(&topo, f, 0, 0.5);
    let a = open(&[inside(f, 0.25, 0.25), shared, inside(g, 0.25, 0.25)]);
    let b = open(&[inside(f, 0.5, 0.25), shared, inside(g, 0.5, 0.25)]);
    let (out, stats) = run_checked(&topo, &[a, b]);
    assert_eq!(out.defects(), &[]);
    assert_eq!(
        stats,
        Stats {
            nodes: 5,
            face_arcs: 4,
            ..Stats::default()
        }
    );
    let edge = topo.edge(topo.halfedge(f, 0));
    assert_eq!(out.edge_nodes(edge).len(), 1);
}

#[test]
fn edge_parameters_closer_than_the_rounding_are_one_node() {
    let (topo, f) = fixture();
    let g = neighbour(&topo, f, 0);
    // Below 1/4 an f64 is finer than 2^-53: the next float rounds back.
    let t = (0.2_f64 * EDGE_PARAM_STEPS).round() / EDGE_PARAM_STEPS;
    let next = f64::from_bits(t.to_bits() + 1);
    assert!(next > t && next < 0.25);
    let edge = topo.edge(topo.halfedge(f, 0));
    let (p, q) = (
        PathPoint::Edge { edge, t },
        PathPoint::Edge { edge, t: next },
    );
    let a = open(&[inside(f, 0.25, 0.25), p, inside(g, 0.25, 0.25)]);
    let b = open(&[inside(f, 0.5, 0.25), q, inside(g, 0.5, 0.25)]);
    let (out, stats) = run_checked(&topo, &[a, b]);
    assert_eq!(out.defects(), &[]);
    assert_eq!(stats.nodes, 5);
    assert_eq!(out.find_node(&topo, &p), out.find_node(&topo, &q));
    assert_eq!(
        out.node_points()[out.find_node(&topo, &q).expect("a node") as usize],
        p
    );
}

#[test]
fn a_parameter_that_rounds_to_an_end_is_the_vertex() {
    let (topo, f) = fixture();
    let g = neighbour(&topo, f, 0);
    let edge = topo.edge(topo.halfedge(f, 0));
    let [origin, _] = topo.edge_vertices(edge);
    // 1e-17 is below half of 2^-53: the node is the origin of the edge.
    let hair = PathPoint::Edge { edge, t: 1e-17 };
    let a = open(&[inside(f, 0.25, 0.5), hair]);
    let b = open(&[PathPoint::Vertex(origin), inside(g, 0.25, 0.5)]);
    let (out, stats) = run_checked(&topo, &[a, b]);
    assert_eq!(out.defects(), &[]);
    assert_eq!(
        stats,
        Stats {
            nodes: 3,
            face_arcs: 2,
            ..Stats::default()
        }
    );
    assert_eq!(out.find_node(&topo, &hair), Some(0));
    assert_eq!(out.node_points()[0], PathPoint::Vertex(origin));
    // A path that steps from the vertex to such a point stands still there.
    let still = open(&[inside(f, 0.25, 0.5), PathPoint::Vertex(origin), hair]);
    assert_eq!(
        still.check_simple(&topo, &mut CutWorkspace::new()),
        Err(CurveDefect::SelfContact { point: 2 })
    );
}

#[test]
fn a_figure_eight_is_a_self_contact_and_the_others_still_cut() {
    let (topo, f) = fixture();
    let g = neighbour(&topo, f, 1);
    // Segments 0 and 2 cross at (0.375, 0.25).
    let eight = open(&[
        side_point(&topo, f, 0, 0.25),
        side_point(&topo, f, 1, 0.5),
        side_point(&topo, f, 0, 0.75),
        side_point(&topo, f, 2, 0.5),
    ]);
    let other = open(&[inside(g, 0.25, 0.25), inside(g, 0.5, 0.25)]);
    let mut ws = CutWorkspace::new();
    assert_eq!(
        eight.check_simple(&topo, &mut ws),
        Err(CurveDefect::SelfContact { point: 2 })
    );
    assert_eq!(other.check_simple(&topo, &mut ws), Ok(()));
    let (out, stats) = run_checked(&topo, &[eight, other]);
    assert_eq!(
        out.defects(),
        &[(key_of(0), CurveDefect::SelfContact { point: 2 })]
    );
    assert_eq!(
        stats,
        Stats {
            nodes: 2,
            face_arcs: 1,
            ..Stats::default()
        }
    );
    assert_eq!(out.faces(), &[g]);
}

#[test]
fn coming_back_to_a_point_is_a_self_contact() {
    let (topo, f) = fixture();
    let knot = inside(f, 0.25, 0.25);
    let path = open(&[
        side_point(&topo, f, 0, 0.25),
        knot,
        side_point(&topo, f, 1, 0.5),
        side_point(&topo, f, 2, 0.5),
        knot,
        side_point(&topo, f, 0, 0.75),
    ]);
    assert_eq!(
        path.check_simple(&topo, &mut CutWorkspace::new()),
        Err(CurveDefect::SelfContact { point: 4 })
    );
    // Also through a vertex, and for a path that ends where it started.
    let v = corner_point(&topo, f, 0);
    let twice = open(&[
        side_point(&topo, f, 1, 0.25),
        v,
        inside(f, 0.25, 0.25),
        side_point(&topo, f, 1, 0.75),
        v,
    ]);
    assert_eq!(
        twice.check_simple(&topo, &mut CutWorkspace::new()),
        Err(CurveDefect::SelfContact { point: 4 })
    );
    run_checked(&topo, &[path, twice]);
}

/// A fold found by the review of M1: the path reaches an edge, comes
/// back along the segment it arrived on, and leaves again.
#[test]
fn a_fold_back_is_a_self_contact() {
    let (topo, f) = fixture();
    let fold = open(&[
        inside(f, 0.25, 0.25),
        side_point(&topo, f, 0, 0.25),
        inside(f, 0.25, 0.125),
        side_point(&topo, f, 0, 0.5),
    ]);
    assert_eq!(
        fold.check_simple(&topo, &mut CutWorkspace::new()),
        Err(CurveDefect::SelfContact { point: 1 })
    );
    // One step of an f32 to the side it is a sharp turn, and simple.
    let beside = f32::from_bits(0.25_f32.to_bits() + 1);
    let turn = open(&[
        inside(f, 0.25, 0.25),
        side_point(&topo, f, 0, 0.25),
        inside(f, beside, 0.125),
        side_point(&topo, f, 0, 0.5),
    ]);
    assert_eq!(turn.check_simple(&topo, &mut CutWorkspace::new()), Ok(()));
    // Along an edge: forward to 3/4, back to 1/2.
    let on_edge = open(&[
        side_point(&topo, f, 0, 0.25),
        side_point(&topo, f, 0, 0.75),
        side_point(&topo, f, 0, 0.5),
    ]);
    assert_eq!(
        on_edge.check_simple(&topo, &mut CutWorkspace::new()),
        Err(CurveDefect::SelfContact { point: 1 })
    );
    // A closed path of three points on one line.
    let flat = closed(&[
        inside(f, 0.25, 0.25),
        inside(f, 0.5, 0.25),
        inside(f, 0.375, 0.25),
    ]);
    assert!(flat.check_simple(&topo, &mut CutWorkspace::new()).is_err());
    run_checked(&topo, &[fold, turn, on_edge, flat]);
}

/// The node of `out` at `point`.
fn node_at(topo: &Topology, out: &Overlay, point: &PathPoint) -> u32 {
    out.find_node(topo, point).expect("a point of a curve")
}

fn arc(a: u32, b: u32, curve: usize, segment: u32) -> OverlayArc {
    OverlayArc {
        a,
        b,
        curve: key_of(curve),
        segment,
    }
}

#[test]
fn curves_along_an_edge_share_what_they_have_in_common() {
    let (topo, f) = fixture();
    let g = neighbour(&topo, f, 1);
    let (c0, c1) = (corner_point(&topo, f, 0), corner_point(&topo, f, 1));
    let (quarter, half) = (side_point(&topo, f, 0, 0.25), side_point(&topo, f, 0, 0.5));
    // On an edge: [0, 1/2] one way and [1/4, 1] the other.
    let a = open(&[c0, half]);
    let b = open(&[c1, quarter, inside(f, 0.25, 0.25)]);
    let far = open(&[inside(g, 0.25, 0.25), inside(g, 0.5, 0.25)]);
    let (out, stats) = run_checked(&topo, &[a, b, far]);
    assert_eq!(out.defects(), &[]);
    assert_eq!(
        stats,
        Stats {
            nodes: 7,
            face_arcs: 2,
            edge_arcs: 3,
            shared: 1,
            ..Stats::default()
        }
    );
    // Three stretches: the first of the older curve alone, the middle one of
    // both and written once, as an arc of the older, the last of the other.
    let node = |point: &PathPoint| node_at(&topo, &out, point);
    let (n0, n1, q, h) = (node(&c0), node(&c1), node(&quarter), node(&half));
    let mut arcs = out.edge_arcs(topo.edge(topo.halfedge(f, 0))).to_vec();
    arcs.sort_unstable_by_key(|arc| (arc.curve, arc.a));
    let mut expected = [arc(n0, q, 0, 0), arc(q, h, 0, 0), arc(n1, h, 1, 0)];
    expected.sort_unstable_by_key(|arc| (arc.curve, arc.a));
    assert_eq!(arcs, expected);
    // The younger curve runs along the middle stretch against the older.
    assert_eq!(out.shared_arcs(), &[arc(h, q, 1, 0)]);
    assert_eq!(out.sharers(q, h), out.shared_arcs());
    assert_eq!(out.sharers(n0, q), &[]);
}

/// The dart drawn as a V of the review (M2-a-1, G1): two lines from one node
/// whose first segment is the same, to a point where they part.
#[test]
fn curves_through_the_same_two_nodes_share_the_arc() {
    let (topo, f) = fixture();
    let g = neighbour(&topo, f, 1);
    let (apex, parting) = (inside(f, 0.25, 0.25), side_point(&topo, f, 1, 0.5));
    let left = open(&[apex, parting, inside(g, 0.25, 0.25)]);
    let right = open(&[apex, parting, inside(g, 0.5, 0.25)]);
    let (out, stats) = run_checked(&topo, &[left.clone(), right.clone()]);
    assert_eq!(out.defects(), &[]);
    assert_eq!(
        stats,
        Stats {
            nodes: 4,
            face_arcs: 3,
            shared: 1,
            ..Stats::default()
        }
    );
    let ends = |out: &Overlay| (node_at(&topo, out, &apex), node_at(&topo, out, &parting));
    let (n, v) = ends(&out);
    assert_eq!(out.face_arcs(f), &[arc(n, v, 0, 0)]);
    assert_eq!(out.shared_arcs(), &[arc(n, v, 1, 0)]);

    // Drawn the other way, towards the apex: the same arc, of the older
    // curve; the younger runs along it backwards.
    let back = open(&[inside(g, 0.5, 0.25), parting, apex]);
    let (out, _) = run_checked(&topo, &[left.clone(), back]);
    assert_eq!(out.defects(), &[]);
    let (n, v) = ends(&out);
    assert_eq!(out.face_arcs(f), &[arc(n, v, 0, 0)]);
    assert_eq!(out.shared_arcs(), &[arc(v, n, 1, 1)]);

    // A third line from the apex: two sharers, in the order of their keys.
    let third = open(&[apex, parting, inside(g, 0.25, 0.5)]);
    let (out, stats) = run_checked(&topo, &[left.clone(), right.clone(), third]);
    assert_eq!(out.defects(), &[]);
    assert_eq!((stats.face_arcs, stats.shared), (4, 2));
    let (n, v) = ends(&out);
    assert_eq!(out.sharers(v, n), &[arc(n, v, 1, 0), arc(n, v, 2, 0)]);

    // A line across the common segment splits it for both: one crossing,
    // two arcs of the older curve, and the younger rides on both.
    let across = open(&[side_point(&topo, f, 0, 0.75), side_point(&topo, f, 2, 0.25)]);
    let (out, stats) = run_checked(&topo, &[left, right, across]);
    assert_eq!(out.defects(), &[]);
    assert_eq!(
        stats,
        Stats {
            nodes: 7,
            crossings: 1,
            face_arcs: 6,
            shared: 2,
            ..Stats::default()
        }
    );
    let (n, v) = ends(&out);
    let x = out.path_node_count();
    assert_eq!(out.shared_arcs().len(), 2);
    assert_eq!(out.sharers(n, x), &[arc(n, x, 1, 0)]);
    assert_eq!(out.sharers(x, v), &[arc(x, v, 1, 0)]);
}

#[test]
fn a_line_drawn_twice_is_an_overlap_of_the_second_only() {
    let (topo, f) = fixture();
    let g = neighbour(&topo, f, 1);
    let first = open(&[
        inside(f, 0.25, 0.25),
        side_point(&topo, f, 1, 0.5),
        inside(g, 0.25, 0.25),
    ]);
    // The same line the other way, and one that stops halfway.
    let mut again = first.clone();
    again.points.reverse();
    let part = open(&first.points[..2]);
    let (out, stats) = run_checked(&topo, &[first.clone(), again, part]);
    assert_eq!(
        out.defects(),
        &[
            (
                key_of(1),
                CurveDefect::Overlap {
                    other: key_of(0),
                    point: 0
                }
            ),
            (
                key_of(2),
                CurveDefect::Overlap {
                    other: key_of(0),
                    point: 0
                }
            ),
        ]
    );
    // What is left is the first line alone.
    assert_eq!(
        stats,
        Stats {
            nodes: 3,
            face_arcs: 2,
            ..Stats::default()
        }
    );

    // A line that runs along two older ones, a stretch on each, and has
    // nothing of its own.
    let (c0, c1) = (corner_point(&topo, f, 0), corner_point(&topo, f, 1));
    let half = side_point(&topo, f, 0, 0.5);
    let (near, far) = (open(&[c0, half]), open(&[half, c1]));
    let whole = open(&[c0, c1]);
    let (out, _) = run_checked(&topo, &[near.clone(), far.clone(), whole.clone()]);
    assert_eq!(
        out.defects(),
        &[(
            key_of(2),
            CurveDefect::Overlap {
                other: key_of(0),
                point: 0
            }
        )]
    );
    // The older line is never the one at fault: drawn first, the whole edge
    // cuts and the two halves ride on it.
    let (out, stats) = run_checked(&topo, &[whole, near, far]);
    assert_eq!(
        out.defects(),
        &[
            (
                key_of(1),
                CurveDefect::Overlap {
                    other: key_of(0),
                    point: 0
                }
            ),
            (
                key_of(2),
                CurveDefect::Overlap {
                    other: key_of(0),
                    point: 0
                }
            ),
        ]
    );
    assert_eq!((stats.edge_arcs, stats.shared), (1, 0));
}

/// A curve that runs along an older one where that one crosses itself
/// touches itself there too, and says so at the same point as on its own:
/// the contact is found on the stretches the two share (found by the soak:
/// only the older curve was charged, and the younger got the point of a
/// later contact).
#[test]
fn a_curve_that_rides_on_a_self_contact_reports_its_own() {
    let (topo, f) = fixture();
    // The first segment and the third cross.
    let eight = [
        inside(f, 0.125, 0.125),
        inside(f, 0.5, 0.375),
        inside(f, 0.5, 0.125),
        inside(f, 0.125, 0.5),
    ];
    let older = open(&eight);
    // The same line, and then back along its last segment: a later contact.
    let mut younger = older.clone();
    younger.points.push(eight[2]);
    let (out, _) = run_checked(&topo, &[older, younger]);
    assert_eq!(
        out.defects(),
        &[
            (key_of(0), CurveDefect::SelfContact { point: 2 }),
            (key_of(1), CurveDefect::SelfContact { point: 2 }),
        ]
    );
}

#[test]
fn a_segment_on_a_part_of_another_inside_a_face_is_an_overlap_of_the_younger() {
    let (topo, f) = fixture();
    let g = neighbour(&topo, f, 1);
    let far = open(&[inside(g, 0.25, 0.25), inside(g, 0.5, 0.25)]);
    // The first segment of the second lies on the first, strictly inside.
    let long = open(&[side_point(&topo, f, 0, 0.25), side_point(&topo, f, 1, 0.75)]);
    let short = open(&[
        inside(f, 0.25, 0.25),
        inside(f, 0.25, 0.5),
        inside(f, 0.5, 0.25),
    ]);
    let (out, _) = run_checked(&topo, &[far.clone(), long.clone(), short.clone()]);
    assert_eq!(
        out.defects(),
        &[(
            key_of(2),
            CurveDefect::Overlap {
                other: key_of(1),
                point: 0
            }
        )]
    );
    assert_eq!(out.arc_count(), 2);
    // The other way round it is the long one that came later.
    let (out, _) = run_checked(&topo, &[far, short, long]);
    assert_eq!(
        out.defects(),
        &[(
            key_of(2),
            CurveDefect::Overlap {
                other: key_of(1),
                point: 0
            }
        )]
    );
    assert_eq!(out.arc_count(), 3);
}

#[test]
fn meeting_end_to_end_on_a_line_is_not_an_overlap() {
    let (topo, f) = fixture();
    // Two curves on the line x = 0.25 that share only the point between.
    let a = open(&[side_point(&topo, f, 0, 0.25), inside(f, 0.25, 0.25)]);
    let b = open(&[inside(f, 0.25, 0.25), side_point(&topo, f, 1, 0.75)]);
    // And two stretches of an edge that share an end.
    let c = open(&[corner_point(&topo, f, 1), side_point(&topo, f, 1, 0.5)]);
    let d = open(&[side_point(&topo, f, 1, 0.5), side_point(&topo, f, 1, 0.625)]);
    let (out, stats) = run_checked(&topo, &[a, b, c, d]);
    assert_eq!(out.defects(), &[]);
    assert_eq!(
        stats,
        Stats {
            nodes: 6,
            face_arcs: 2,
            edge_arcs: 2,
            ..Stats::default()
        }
    );
}

#[test]
fn a_curve_that_overlaps_a_defective_one_still_cuts() {
    let (topo, f) = fixture();
    let eight = open(&[
        side_point(&topo, f, 0, 0.25),
        side_point(&topo, f, 1, 0.5),
        side_point(&topo, f, 0, 0.75),
        side_point(&topo, f, 2, 0.5),
    ]);
    // On the first segment of the eight, from a quarter to half of it.
    let on_it = open(&[inside(f, 0.3125, 0.125), inside(f, 0.375, 0.25)]);
    let (out, stats) = run_checked(&topo, &[eight, on_it]);
    assert_eq!(
        out.defects(),
        &[(key_of(0), CurveDefect::SelfContact { point: 2 })]
    );
    assert_eq!(
        stats,
        Stats {
            nodes: 2,
            face_arcs: 1,
            ..Stats::default()
        }
    );
}

#[test]
fn an_invalid_path_is_a_defect_not_a_panic() {
    let (topo, f) = fixture();
    let good = open(&[side_point(&topo, f, 0, 0.25), side_point(&topo, f, 1, 0.5)]);
    let far_face = FaceId(topo.face_count() - 1);
    let bad = [
        open(&[inside(f, 0.25, 0.25), PathPoint::Vertex(VertexId(u32::MAX))]),
        open(&[inside(f, 0.25, 0.25), inside(far_face, 0.25, 0.25)]),
        open(&[
            inside(f, 0.25, 0.25),
            PathPoint::Edge {
                edge: EdgeId(0),
                t: f64::NAN,
            },
        ]),
        open(&[inside(f, 0.25, 0.25), inside(f, 0.25, 0.25)]),
        closed(&[inside(f, 0.25, 0.25), inside(f, 0.5, 0.25)]),
    ];
    let mut ws = CutWorkspace::new();
    for path in &bad {
        assert!(matches!(
            path.check_simple(&topo, &mut ws),
            Err(CurveDefect::Invalid { .. })
        ));
    }
    let mut paths = bad.to_vec();
    paths.insert(2, good);
    let out = run(&topo, &paths);
    let stats = check_overlay(&topo, &paths, &out);
    assert_eq!(
        stats,
        Stats {
            nodes: 2,
            face_arcs: 1,
            ..Stats::default()
        }
    );
    let points: Vec<u32> = out
        .defects()
        .iter()
        .map(|&(_, d)| match d {
            CurveDefect::Invalid { point } => point,
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(points, [1, 0, 1, 1, 0]);
    assert_eq!(
        out.defects().iter().map(|d| d.0).collect::<Vec<_>>(),
        [100, 110, 130, 140, 150]
    );
}

#[test]
fn a_crossing_a_hair_from_an_edge_stays_inside_the_face() {
    let (topo, f) = fixture();
    // Two curves that leave side 0 two millionths apart and cross at once.
    let a = open(&[side_point(&topo, f, 0, 0.4), inside(f, 0.6, 0.3)]);
    let b = open(&[side_point(&topo, f, 0, 0.400_002), inside(f, 0.2, 0.3)]);
    let (out, stats) = run_checked(&topo, &[a, b]);
    assert_eq!(out.defects(), &[]);
    assert_eq!(
        stats,
        Stats {
            nodes: 5,
            crossings: 1,
            face_arcs: 4,
            ..Stats::default()
        }
    );
    let PathPoint::Face(p) = out.node_points()[4] else {
        panic!("the crossing is in the face");
    };
    assert!(p.uv[1] > 0.0 && p.uv[1] < mou_math::BARY_SNAP, "{p:?}");

    // The same against the side u + v = 1, where an f32 is coarsest.
    let a = open(&[side_point(&topo, f, 1, 0.4), inside(f, 0.3, 0.2)]);
    let b = open(&[side_point(&topo, f, 1, 0.399_999_99), inside(f, 0.3, 0.6)]);
    let (out, stats) = run_checked(&topo, &[a, b]);
    assert_eq!(out.defects(), &[]);
    assert_eq!(
        stats,
        Stats {
            nodes: 5,
            crossings: 1,
            face_arcs: 4,
            ..Stats::default()
        }
    );
}

#[test]
fn three_curves_through_one_point_share_one_crossing() {
    let (topo, f) = fixture();
    // All through (0.25, 0.25), which no path has as a point.
    let a = open(&[side_point(&topo, f, 0, 0.25), side_point(&topo, f, 1, 0.75)]);
    let b = open(&[side_point(&topo, f, 2, 0.75), side_point(&topo, f, 1, 0.25)]);
    let c = open(&[corner_point(&topo, f, 0), side_point(&topo, f, 1, 0.5)]);
    let (out, stats) = run_checked(&topo, &[a, b, c]);
    assert_eq!(out.defects(), &[]);
    assert_eq!(
        stats,
        Stats {
            nodes: 7,
            crossings: 1,
            face_arcs: 6,
            ..Stats::default()
        }
    );
    assert_eq!(out.node_points()[6], inside(f, 0.25, 0.25));

    // Through a point that is not a float, (1/3, 1/3): the rounded crossings
    // need not coincide, but the arcs still meet only at nodes.
    let third = 1.0 / 3.0;
    let a = open(&[
        side_point(&topo, f, 0, third),
        side_point(&topo, f, 1, 2.0 * third),
    ]);
    let b = open(&[
        side_point(&topo, f, 2, 2.0 * third),
        side_point(&topo, f, 1, third),
    ]);
    let c = open(&[corner_point(&topo, f, 0), side_point(&topo, f, 1, 0.5)]);
    let (out, stats) = run_checked(&topo, &[a, b, c]);
    assert_eq!(out.defects(), &[]);
    assert!((1..=3).contains(&stats.crossings), "{stats:?}");
}

#[test]
fn the_side_opposite_to_the_first_corner_is_exact() {
    let (topo, _) = fixture();
    let mut rng = Rng(7);
    for _ in 0..20_000 {
        let h = HalfEdgeId(
            u32::try_from(rng.below(topo.halfedge_count() as usize)).expect("fits in u32"),
        );
        let edge = topo.edge(h);
        let t = canon(
            &topo,
            &PathPoint::Edge {
                edge,
                t: rng.range(1e-9, 1.0),
            },
        );
        let PathPoint::Edge { t: rounded, .. } = t else {
            unreachable!()
        };
        if rounded <= 0.0 || rounded >= 1.0 {
            continue;
        }
        for face in faces_of(&topo, &t) {
            let p = point_uv(&topo, &t, face).expect("on the face");
            // On a side: a coordinate is zero or the two sum to one, exactly.
            let sides = [
                p.y == 0.0,
                orient2d(DVec2::X, DVec2::Y, p) == 0.0,
                p.x == 0.0,
            ];
            assert_eq!(
                sides.iter().filter(|&&s| s).count(),
                1,
                "{t:?} in {face}: {p:?}"
            );
            let corner = sides.iter().position(|&s| s).expect("on a side");
            assert_eq!(
                topo.edge(topo.halfedge(face, u8::try_from(corner).expect("a corner"))),
                edge
            );
        }
    }
}

/// Totals over the cases of a property test.
#[derive(Debug, Default)]
struct Totals {
    curves: u32,
    cutting: u32,
    self_contact: u32,
    overlap: u32,
    unsplittable: u32,
    crossings: u32,
    /// Arcs of curves that run along an arc of an older curve.
    shared: u32,
}

impl Totals {
    fn add(&mut self, out: &Overlay, paths: &[SurfacePath], stats: Stats) {
        self.curves += u32::try_from(paths.len()).expect("fits in u32");
        self.cutting += u32::try_from(paths.len() - out.defects().len()).expect("fits in u32");
        self.crossings += stats.crossings;
        self.shared += stats.shared;
        for (_, d) in out.defects() {
            match d {
                CurveDefect::SelfContact { .. } => self.self_contact += 1,
                CurveDefect::Overlap { .. } => self.overlap += 1,
                CurveDefect::Unsplittable { .. } => self.unsplittable += 1,
                CurveDefect::Invalid { .. } => panic!("the walks are valid"),
            }
        }
    }
}

/// One case on a lattice: a few short walks in a handful of faces, so that
/// they meet often, and exactly: on vertices, on shared points, on common
/// lines, at crossings that are lattice points.
fn lattice_case(seed: u64, totals: &mut Totals) {
    let mut rng = Rng(seed);
    let shapes = test_shapes();
    let (_, topo) = &shapes[rng.below(shapes.len())];
    // 2, 4, 8: every lattice point is a float and the degeneracies are
    // exact. 3, 5, 6: they are off by a rounding.
    let lattice = [2, 3, 4, 4, 5, 6, 8, 8][rng.below(8)];
    let faces = 1 + u32::try_from(rng.below(6)).expect("fits in u32");
    let curves = 1 + rng.below(5);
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
            let len = 2 + walker.rng.below(5);
            walker.walk(len)
        })
        .collect();
    let (out, stats) = run_checked(topo, &paths);
    totals.add(&out, &paths, stats);
}

/// One case with free coordinates: longer walks that cross where no path has
/// a point, pass again through each other's points, and end a few steps of a
/// float away from each other's segments.
fn free_case(seed: u64, totals: &mut Totals) {
    let mut rng = Rng(seed);
    let shapes = test_shapes();
    let (_, topo) = &shapes[rng.below(shapes.len())];
    let faces = 1 + u32::try_from(rng.below(8)).expect("fits in u32");
    let curves = 2 + rng.below(6);
    let reuse = [0.0, 0.1, 0.3][rng.below(3)];
    let near = [0.0, 0.3][rng.below(2)];
    let mut walker = Walker {
        topo,
        rng,
        lattice: 0,
        faces: faces.min(topo.face_count()),
        pool: Vec::new(),
        reuse,
    };
    let mut paths: Vec<SurfacePath> = Vec::new();
    for _ in 0..curves {
        let len = 2 + walker.rng.below(4);
        let mut path = walker.walk(len);
        // End the walk on (or a hair from) a segment of an earlier one.
        if !paths.is_empty()
            && walker.rng.chance(near)
            && let Some(point) = walker.near(&paths)
        {
            let last = *path.points.last().expect("not empty");
            let joins = PathPoint::common_face(topo, &last, &point).is_some()
                && canon(topo, &last) != canon(topo, &point)
                && !path.closed;
            if joins {
                path.points.push(point);
            }
        }
        paths.push(path);
    }
    let (out, stats) = run_checked(topo, &paths);
    totals.add(&out, &paths, stats);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1500))]

    #[test]
    fn lattice_walks_overlay_to_a_planar_graph(seed in any::<u64>()) {
        lattice_case(seed, &mut Totals::default());
    }

    #[test]
    fn free_walks_overlay_to_a_planar_graph(seed in any::<u64>()) {
        free_case(seed, &mut Totals::default());
    }
}

/// The two generators with fixed seeds: the cases run are always the same,
/// and the mix of outcomes is what the property tests above are meant to
/// cover (every kind of defect, and many curves that cut and cross).
#[test]
fn the_random_cases_cover_every_outcome() {
    let mut lattice = Totals::default();
    let mut free = Totals::default();
    for seed in 0..4000 {
        lattice_case(seed, &mut lattice);
        free_case(seed ^ 0xABCD_0000, &mut free);
    }
    eprintln!("lattice: {lattice:?}\nfree: {free:?}");
    for totals in [&lattice, &free] {
        assert!(totals.cutting > 1000, "{totals:?}");
        assert!(totals.self_contact > 100, "{totals:?}");
    }
    assert!(lattice.crossings > 500 && free.crossings > 2000);
    assert!(
        lattice.overlap > 50 && free.overlap > 20,
        "{lattice:?} {free:?}"
    );
    assert!(
        lattice.shared > 200 && free.shared > 200,
        "{lattice:?} {free:?}"
    );
    // With free coordinates nothing is impossible to split. On the lattices
    // whose points are not floats (thirds, fifths) it happens: three curves
    // through one lattice point cross pairwise at points one step of an f64
    // apart, and the pieces between those points coincide.
    assert_eq!(free.unsplittable, 0, "{free:?}");
    assert!(lattice.unsplittable * 500 < lattice.curves, "{lattice:?}");
}

/// A long run of the two generators, for hunting: `MOU_SOAK` cases each
/// (200,000 by default). `cargo test -p mou-mesh --test cut_overlay --
/// --ignored soak`.
#[test]
#[ignore = "minutes; run by hand after touching the overlay"]
fn soak() {
    let cases: u64 = std::env::var("MOU_SOAK")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(200_000);
    let mut lattice = Totals::default();
    let mut free = Totals::default();
    for seed in 0..cases {
        lattice_case(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15), &mut lattice);
        free_case(seed.wrapping_mul(0xD1B5_4A32_D192_ED03), &mut free);
    }
    eprintln!("lattice: {lattice:?}\nfree: {free:?}");
    // What is left with free coordinates (5 curves in 4.5 million, in a
    // million cases): a curve that passes through a corner of a face while
    // another has a point 10^-7 from that corner, so that two crossings, or
    // a crossing and a point, are closer than an f64 can tell apart.
    assert!(free.unsplittable * 100_000 < free.curves, "{free:?}");
}

// ---------------------------------------------------------------------------
// With the body: sections of the shapes, bodice lines on the real body
// ---------------------------------------------------------------------------

#[cfg(feature = "body")]
#[path = "../benches/cut/bodice.rs"]
mod bodice;

#[cfg(feature = "body")]
mod with_body {
    use super::*;
    use glam::{DVec3, Vec3A};
    use mou_mesh::body::recipes::section_loops;
    use mou_mesh::body::{BodyAsset, Fitter, MorphWeights, RefLineKey, SizeRow, apply_morph};
    use mou_mesh::shapes::Shape;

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

    /// The loops of the plane through three points.
    fn plane_through(shape: &Shape, a: DVec3, b: DVec3, c: DVec3) -> Vec<SurfacePath> {
        let normal = (b - a).cross(c - a);
        let field: Vec<f64> = shape
            .positions
            .iter()
            .map(|p| (p.as_dvec3() - a).dot(normal))
            .collect();
        section_loops(&shape.topology, &field).expect("the shape is closed")
    }

    /// Sections of the closed shapes by planes through their vertices: the
    /// loops pass through vertices and run along edges, two planes through
    /// one vertex share it, two through one edge overlap along it.
    fn sections_case(seed: u64, totals: &mut Totals) {
        let mut rng = Rng(seed);
        let shapes = [shapes::cube(), shapes::icosphere(3), shapes::torus(6, 5)];
        let shape = &shapes[rng.below(shapes.len())];
        let n = shape.positions.len();
        let pool: Vec<usize> = (0..4).map(|_| rng.below(n)).collect();
        let mut paths = Vec::new();
        for _ in 0..2 + rng.below(4) {
            // Through three vertices, some of them shared with other planes;
            // now and then one point is off the mesh.
            let corner = |rng: &mut Rng| {
                let v = if rng.chance(0.6) {
                    pool[rng.below(pool.len())]
                } else {
                    rng.below(n)
                };
                shape.positions[v].as_dvec3()
            };
            let (a, b) = (corner(&mut rng), corner(&mut rng));
            let c = if rng.chance(0.3) {
                DVec3::new(
                    rng.range(-300.0, 300.0),
                    rng.range(-300.0, 300.0),
                    rng.range(-300.0, 300.0),
                )
            } else {
                corner(&mut rng)
            };
            paths.extend(plane_through(shape, a, b, c));
        }
        paths.truncate(12);
        let (out, stats) = run_checked(&shape.topology, &paths);
        totals.add(&out, &paths, stats);
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(300))]

        #[test]
        fn sections_through_vertices_overlay_to_a_planar_graph(seed in any::<u64>()) {
            sections_case(seed, &mut Totals::default());
        }
    }

    #[test]
    fn the_section_cases_cover_every_outcome() {
        let mut totals = Totals::default();
        for seed in 0..600 {
            sections_case(seed, &mut totals);
        }
        eprintln!("sections: {totals:?}");
        assert!(totals.cutting > 300, "{totals:?}");
        assert!(totals.shared > 50, "{totals:?}");
        assert!(totals.crossings > 300, "{totals:?}");
    }

    /// The bodice of `benches/cut/bodice.rs` at three sizes: every line
    /// cuts, and the overlay is a planar graph.
    #[test]
    fn a_bodice_on_the_real_body_overlays_without_defects() {
        let asset = BodyAsset::decode(ASSET).expect("the versioned asset decodes");
        let topo = &asset.topology;
        for size in SIZES {
            let pos = body_at(&asset, size);
            let lines = bodice::bodice_lines(&asset, &pos);
            let paths: Vec<SurfacePath> = lines.iter().map(|line| line.path.clone()).collect();
            for line in &lines {
                assert!(
                    line.path.points.len() >= 5,
                    "size {size}: {} is too short",
                    line.name
                );
            }
            let (out, stats) = run_checked(topo, &paths);
            let points: usize = paths.iter().map(|p| p.points.len()).sum();
            let vertices = out
                .node_points()
                .iter()
                .filter(|p| matches!(p, PathPoint::Vertex(_)))
                .count();
            eprintln!(
                "size {size}: {} lines, {points} points, {} nodes ({vertices} on vertices), \
                 {} crossings, {} arcs in {} faces, {} arcs along {} edges, defects {:?}",
                paths.len(),
                stats.nodes,
                stats.crossings,
                stats.face_arcs,
                out.faces().len(),
                stats.edge_arcs,
                out.edges()
                    .iter()
                    .filter(|&&e| !out.edge_arcs(e).is_empty())
                    .count(),
                out.defects()
                    .iter()
                    .map(|&(key, d)| (lines[((key - 100) / 10) as usize].name, d))
                    .collect::<Vec<_>>(),
            );
            assert_eq!(out.defects(), &[], "size {size}");
            assert!(stats.crossings >= 10, "size {size}: {stats:?}");

            // The lines are a garment, not a heap: every one meets another
            // at a node (shared, a crossing or a T).
            let mut curves_at: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
            let all_arcs = out
                .faces()
                .iter()
                .flat_map(|&f| out.face_arcs(f))
                .chain(out.edges().iter().flat_map(|&e| out.edge_arcs(e)));
            for arc in all_arcs {
                for node in [arc.a, arc.b] {
                    let curves = curves_at.entry(node).or_default();
                    if !curves.contains(&arc.curve) {
                        curves.push(arc.curve);
                    }
                }
            }
            let junctions = curves_at.values().filter(|c| c.len() >= 2).count();
            for (index, line) in lines.iter().enumerate() {
                let meets = curves_at
                    .values()
                    .filter(|c| c.len() >= 2 && c.contains(&key_of(index)))
                    .count();
                assert!(meets >= 1, "size {size}: {} meets no other line", line.name);
            }
            eprintln!("size {size}: {junctions} nodes where two or more lines meet");
            assert!(junctions >= 25, "size {size}: {junctions}");
        }
    }

    /// Every reference line of the body is simple.
    #[test]
    fn the_reference_lines_are_simple() {
        let asset = BodyAsset::decode(ASSET).expect("the versioned asset decodes");
        let mut ws = CutWorkspace::new();
        for key in RefLineKey::ALL {
            let line = asset.refs.line(key).expect("the body has every line");
            assert_eq!(
                line.check_simple(&asset.topology, &mut ws),
                Ok(()),
                "{key:?}"
            );
            assert!(oracle_simple(&asset.topology, line), "{key:?}");
        }
    }

    /// Random planes on the real body at three sizes, with the reference
    /// lines: whatever comes out is a planar graph, and the defects are
    /// those of the oracle.
    #[test]
    fn random_sections_of_the_real_body() {
        let asset = BodyAsset::decode(ASSET).expect("the versioned asset decodes");
        let topo = &asset.topology;
        let mut totals = Totals::default();
        for size in SIZES {
            let pos = body_at(&asset, size);
            let mut rng = Rng(u64::from(size));
            for _ in 0..40 {
                let mut paths: Vec<SurfacePath> = Vec::new();
                for key in RefLineKey::ALL {
                    if rng.chance(0.3) {
                        paths.push(asset.refs.line(key).expect("line").clone());
                    }
                }
                for _ in 0..3 + rng.below(6) {
                    // Through a point of the torso, in any direction.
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
                    let field: Vec<f64> = pos
                        .iter()
                        .map(|p| (p.as_dvec3() - through).dot(normal))
                        .collect();
                    let loops = section_loops(topo, &field).expect("the body is closed");
                    paths.extend(loops.into_iter().max_by_key(|path| path.points.len()));
                }
                let (out, stats) = run_checked(topo, &paths);
                totals.add(&out, &paths, stats);
            }
        }
        eprintln!("random sections of the body: {totals:?}");
        assert_eq!(totals.unsplittable, 0, "{totals:?}");
        assert!(totals.crossings > 1000, "{totals:?}");
    }
}
