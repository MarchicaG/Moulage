//! The mesh of a piece and its rim (M2-T13, D34): what `extract` gives for
//! every region of a cut, against an oracle written apart from it.
//!
//! The oracle ([`naive`]) divides the fans of a region into sectors with a
//! union of corners, counts vertices, edges and boundary loops from that,
//! and says whether the region is a disk; [`check_piece`] then compares the
//! mesh with it and with the cut: the half-edge invariants, one boundary,
//! the same faces and the same area as the region, every vertex one sector,
//! the rim as the boundary cycle with the piece on its left, every rim edge
//! on the arc and the side its stretch says, no cut edge left inside.
//! [`check_cut_pieces`] adds what holds between the pieces of one cut: every
//! side of every arc on one rim, the two sides the same points and the same
//! length to the bit; and [`untouched_pieces_keep_their_shape`] the numbering
//! that does not depend on the cut (D34).
//!
//! Cases written by hand on a plane of known lengths: a region without
//! internal cuts, one dart, a dart drawn as a V with its common stem, two
//! darts, a hole, a cut that floats, a ring opened by a line, an outline
//! that touches itself, the whole of an open and of a closed surface.

// Exact comparisons are the point: the two sides of a seam measure the same
// to the last bit. a, b, f, h, i, j, u, v, x, y are the usual names of
// points, faces, half-edges, indices and coordinates.
#![allow(clippy::float_cmp, clippy::many_single_char_names)]

use std::collections::{BTreeMap, BTreeSet};

use glam::{DVec3, Vec3A};
use mou_mesh::cut::{CutCurve, CutMesh, CutWorkspace, Overlay, cut, overlay, overlay_with_nodes};
use mou_mesh::shapes::{self, Shape};
use mou_mesh::{FaceId, HalfEdgeId, PathPoint, SurfacePath, SurfacePoint, Topology, VertexId};
use mou_pattern::piece::{CORNER_TURN_MIN_DEG, RimArc};
use mou_pattern::piece::{
    NO_ARC, NO_CURVE, PieceError, PieceMesh, PieceWorkspace, RimCurve, RimKind, extract,
};
use proptest::prelude::*;

#[path = "../../mou-mesh/tests/cut_common/mod.rs"]
mod cut_common;
use cut_common::{Rng, Walker, canon, faces_of, key_of};

// ---------------------------------------------------------------------------
// Running the cut
// ---------------------------------------------------------------------------

/// Overlay and cut of `paths` on `shape`, curve `i` with key `keys[i]`; the
/// number of curves that do not cut comes with the mesh.
fn cut_with_keys(shape: &Shape, paths: &[SurfacePath], keys: &[u32]) -> (CutMesh, usize) {
    let (topo, pos) = (&shape.topology, shape.positions.as_slice());
    let curves: Vec<CutCurve<'_>> = paths
        .iter()
        .zip(keys)
        .map(|(path, &key)| CutCurve { key, path })
        .collect();
    let mut ws = CutWorkspace::new();
    let mut ov = Overlay::new();
    overlay(topo, &curves, &mut ws, &mut ov);
    let mut mesh = CutMesh::new();
    assert_eq!(cut(topo, pos, &ov, &mut ws, &mut mesh), Ok(()));
    (mesh, ov.defects().len())
}

/// [`cut_with_keys`], with the cut told the nodes of the lines: `nodes[i]`
/// are the points of `paths[i]` that are nodes.
fn cut_with_nodes(
    shape: &Shape,
    paths: &[SurfacePath],
    keys: &[u32],
    nodes: &[Vec<u32>],
) -> (CutMesh, usize) {
    let (topo, pos) = (&shape.topology, shape.positions.as_slice());
    let curves: Vec<CutCurve<'_>> = paths
        .iter()
        .zip(keys)
        .map(|(path, &key)| CutCurve { key, path })
        .collect();
    let nodes: Vec<&[u32]> = nodes.iter().map(Vec::as_slice).collect();
    let mut ws = CutWorkspace::new();
    let mut ov = Overlay::new();
    overlay_with_nodes(topo, &curves, &nodes, &mut ws, &mut ov);
    let mut mesh = CutMesh::new();
    assert_eq!(cut(topo, pos, &ov, &mut ws, &mut mesh), Ok(()));
    (mesh, ov.defects().len())
}

/// Every point of every path: the lines of the random cases are walks, and
/// each point of a walk is a place the line may turn at.
fn every_point(paths: &[SurfacePath]) -> Vec<Vec<u32>> {
    paths
        .iter()
        .map(|path| (0..u32::try_from(path.points.len()).expect("few points")).collect())
        .collect()
}

/// The cut of `paths`, with the keys of the tests of the cut.
fn cut_of(shape: &Shape, paths: &[SurfacePath]) -> CutMesh {
    let keys: Vec<u32> = (0..paths.len()).map(key_of).collect();
    for (i, path) in paths.iter().enumerate() {
        assert_eq!(path.validate(&shape.topology), Ok(()), "path {i}");
    }
    cut_with_keys(shape, paths, &keys).0
}

fn piece_of(mesh: &CutMesh, region: u32) -> Result<PieceMesh, PieceError> {
    let mut piece = PieceMesh::new();
    extract(mesh, region, &mut PieceWorkspace::new(), &mut piece).map(|()| piece)
}

/// Positions of the vertices of the cut mesh, in `f64`.
fn cut_positions(shape: &Shape, mesh: &CutMesh) -> Vec<DVec3> {
    mesh.origin
        .iter()
        .map(|p| p.position_f64(&shape.topology, &shape.positions))
        .collect()
}

fn piece_positions(shape: &Shape, piece: &PieceMesh) -> Vec<DVec3> {
    let mut pos = Vec::new();
    piece.positions(&shape.topology, &shape.positions, &mut pos);
    pos
}

fn area(tris: &[[u32; 3]], pos: &[DVec3]) -> f64 {
    tris.iter()
        .map(|t| {
            let [a, b, c] = t.map(|v| pos[v as usize]);
            0.5 * (b - a).cross(c - a).length()
        })
        .sum()
}

// ---------------------------------------------------------------------------
// The oracle
// ---------------------------------------------------------------------------

/// Union-find with path halving.
struct Sets(Vec<u32>);

impl Sets {
    fn new(n: u32) -> Self {
        Self((0..n).collect())
    }

    fn find(&mut self, mut x: u32) -> u32 {
        while self.0[x as usize] != x {
            self.0[x as usize] = self.0[self.0[x as usize] as usize];
            x = self.0[x as usize];
        }
        x
    }

    fn join(&mut self, a: u32, b: u32) {
        let (a, b) = (self.find(a), self.find(b));
        self.0[a.max(b) as usize] = a.min(b);
    }
}

/// A region as the oracle sees it.
struct Naive {
    /// Per half-edge of the cut mesh: the sector of the corner it leaves
    /// (the smallest half-edge of the sector). Only for the region.
    sector: Vec<u32>,
    /// The sectors.
    vertices: usize,
    /// The half-edges of the region on a cut edge or on the boundary.
    rim: Vec<HalfEdgeId>,
    /// What `extract` must answer.
    verdict: Result<(), PieceError>,
}

fn on_rim(mesh: &CutMesh, h: HalfEdgeId) -> bool {
    mesh.is_cut(h) || mesh.topo.twin(h).is_none()
}

fn halfedges(face: FaceId) -> [HalfEdgeId; 3] {
    [0, 1, 2].map(|c| HalfEdgeId(3 * face.0 + c))
}

/// Sectors, counts and verdict of `region`, by a union of the corners that
/// face each other across the edges that are not cut.
fn naive(mesh: &CutMesh, region: u32) -> Naive {
    let topo = &mesh.topo;
    let faces = mesh.region_faces(region);
    let mut sets = Sets::new(topo.halfedge_count());
    let mut rim = Vec::new();
    for &face in faces {
        for h in halfedges(face) {
            if on_rim(mesh, h) {
                rim.push(h);
            } else {
                let twin = topo.twin(h).expect("not on the boundary");
                assert_eq!(mesh.region[twin.face().index()], region);
                // The corners at the origin of `h`, and those at its end.
                sets.join(h.0, twin.next().0);
                sets.join(h.next().0, twin.0);
            }
        }
    }
    let mut sector = vec![u32::MAX; topo.halfedge_count() as usize];
    let mut all = BTreeSet::new();
    for &face in faces {
        for h in halfedges(face) {
            sector[h.index()] = sets.find(h.0);
            all.insert(sector[h.index()]);
        }
    }
    let (vertices, f, b) = (all.len(), faces.len(), rim.len());
    // 3 F = 2 E − B.
    let sides = 3 * f + b;
    assert!(sides.is_multiple_of(2));
    let euler =
        i32::try_from(vertices + f).expect("small") - i32::try_from(sides / 2).expect("small");

    // The rim half-edges by the sector they leave: one each.
    let leaving: BTreeMap<u32, HalfEdgeId> = rim.iter().map(|&h| (sector[h.index()], h)).collect();
    assert_eq!(
        leaving.len(),
        rim.len(),
        "two rim half-edges leave a sector"
    );
    let mut seen = BTreeSet::new();
    let (mut loops, mut slits) = (0, 0);
    for &start in &rim {
        if seen.contains(&start) {
            continue;
        }
        loops += 1;
        let mut slit = true;
        let mut h = start;
        loop {
            assert!(seen.insert(h));
            slit &= mesh.arc_at(h).is_some_and(|side| {
                mesh.arcs[side.arc as usize].sides[0] == mesh.arcs[side.arc as usize].sides[1]
            });
            h = leaving[&sector[h.next().index()]];
            if h == start {
                break;
            }
        }
        slits += u32::from(slit);
    }
    let verdict = if faces.is_empty() {
        Err(PieceError::NoRegion)
    } else if loops != 1 || euler != 1 {
        Err(PieceError::NotDisk {
            boundaries: loops,
            euler,
            slits,
        })
    } else if b < 3 {
        Err(PieceError::SlitOnly)
    } else {
        Ok(())
    };
    Naive {
        sector,
        vertices,
        rim,
        verdict,
    }
}

/// Rounding of the area of a region of the test shapes summed in two
/// orders, mm²: a few hundred triangles with sides up to 300 mm.
const AREA_ROUNDING_MM2: f64 = 1e-8;

/// The boundary half-edge of `topo` from `a` to `b`.
fn boundary_halfedge(topo: &Topology, a: u32, b: u32) -> Option<HalfEdgeId> {
    topo.outgoing(VertexId(a))
        .find(|&h| topo.dest(h).0 == b && topo.twin(h).is_none())
}

/// The corner of a line that leaves another and comes back to it, read
/// from the cut (`piece.rs`, "The corner of a line that comes back"): for
/// the side of an arc that starts at rim edge `start` of `piece`, region
/// `region`, the index of the rim vertex it is divided at, if it is.
/// `under` is the half-edge of the cut under each half-edge of the piece,
/// `rim_h` the half-edges of the rim.
fn corner_by_cut(
    mesh: &CutMesh,
    piece: &PieceMesh,
    region: u32,
    under: &[HalfEdgeId],
    rim_h: &[HalfEdgeId],
    start: usize,
) -> Option<usize> {
    let n = rim_h.len();
    let side = |k: usize| mesh.arc_at(under[rim_h[k % n].index()]);
    let first = side(start)?;
    let arc = &mesh.arcs[first.arc as usize];
    let len = arc.edges.len();
    // The region on the other side of a rim edge.
    let across =
        |k: usize| side(k).map(|s| mesh.arcs[s.arc as usize].sides[usize::from(s.forward)]);
    let other = across(start)?;
    if other == region || len >= n || len < 2 {
        return None;
    }
    // A loop is left whole.
    if piece.source[piece.rim[start % n] as usize]
        == piece.source[piece.rim[(start + len) % n] as usize]
    {
        return None;
    }
    if (len..n).any(|k| across(start + k) == Some(other)) {
        return None;
    }
    // The lines along a rim edge, each with whether the rim runs against it.
    let lines = |k: usize| {
        side(k).map_or(Vec::new(), |s| {
            let mut all = vec![(mesh.arcs[s.arc as usize].curve, !s.forward)];
            all.extend(
                mesh.arc_sharers(s.arc)
                    .iter()
                    .map(|sharer| (sharer.curve, sharer.forward != s.forward)),
            );
            all
        })
    };
    let (before, after) = (lines(start + n - 1), lines(start + len));
    // The same on the rim of the region across, which runs the other way:
    // round the vertex at each end of the stretch, from the twin of the rim
    // edge to the next cut edge.
    let lines_at = |h: HalfEdgeId| {
        mesh.arc_at(h).map_or(Vec::new(), |s| {
            let mut all = vec![(mesh.arcs[s.arc as usize].curve, !s.forward)];
            all.extend(
                mesh.arc_sharers(s.arc)
                    .iter()
                    .map(|sharer| (sharer.curve, sharer.forward != s.forward)),
            );
            all
        })
    };
    let twin = |k: usize| {
        mesh.topo
            .twin(under[rim_h[k % n].index()])
            .expect("a cut edge")
    };
    let mut leaves = mesh.topo.next(twin(start));
    while !on_rim(mesh, leaves) {
        leaves = mesh.topo.next(mesh.topo.twin(leaves).expect("inside"));
    }
    let mut arrives = mesh.topo.prev(twin(start + len - 1));
    while !on_rim(mesh, arrives) {
        arrives = mesh.topo.prev(mesh.topo.twin(arrives).expect("inside"));
    }
    let across_too = {
        let after = lines_at(leaves);
        lines_at(arrives).iter().any(|line| after.contains(line))
    };
    if !before.iter().any(|line| after.contains(line)) && !across_too {
        return None;
    }
    // The nodes of the line where it turns back, if the cut knows the nodes:
    // each vertex inside the stretch is looked for among the edges of the
    // arc, as the vertex one of them starts from along the curve.
    let turns_back = |k: usize| {
        let vertex = piece.source[piece.rim[k] as usize];
        let along = mesh.arc_edges(first.arc);
        let at = along
            .iter()
            .position(|&h| mesh.topo.origin(h).0 == vertex)
            .expect("a vertex inside the arc");
        let edge = arc.edges.start + u32::try_from(at).expect("few edges");
        mesh.arc_node(edge)
            .is_some_and(|turn| turn >= CORNER_TURN_MIN_DEG)
    };
    let inside_a_face =
        |k: usize| matches!(piece.points[piece.rim[k] as usize], PathPoint::Face(_));
    let known = mesh.arc_nodes_known(first.arc);
    let nodes: Vec<usize> = (1..len)
        .map(|k| (start + k) % n)
        .filter(|&k| {
            if known {
                turns_back(k)
            } else {
                inside_a_face(k)
            }
        })
        .collect();
    match nodes[..] {
        [k] => Some(k),
        _ => None,
    }
}

/// Checks `piece`, extracted from `region` of `mesh`, against the oracle and
/// the cut; returns the half-edge of the cut mesh under every half-edge of
/// the piece.
#[allow(clippy::too_many_lines)]
fn check_piece(
    shape: &Shape,
    mesh: &CutMesh,
    region: u32,
    piece: &PieceMesh,
    oracle: &Naive,
) -> Vec<HalfEdgeId> {
    let topo = &piece.topo;
    assert_eq!(topo.check_invariants(), Ok(()));
    assert_eq!(topo.boundary_loops(), 1);
    assert_eq!(topo.euler_characteristic(), 1);

    // The faces: those of the region in their order, which is the order of
    // the body; each the triangle of its face of the cut mesh, corner for
    // corner.
    let region_faces = mesh.region_faces(region);
    assert_eq!(topo.face_count() as usize, region_faces.len());
    assert_eq!(piece.parent.len(), region_faces.len());
    assert!(piece.parent.is_sorted(), "faces in the order of the body");
    let mut under = Vec::new();
    for (local, tri) in topo.triangles().iter().enumerate() {
        let face = region_faces[local];
        assert_eq!(piece.parent[local], mesh.parent[face.index()]);
        assert_eq!(
            tri.map(|v| piece.source[v as usize]),
            mesh.topo.triangles()[face.index()]
        );
        under.extend(halfedges(face));
    }

    // The vertices: one per sector, numbered as the faces first use them,
    // each where its source is.
    assert_eq!(topo.vertex_count() as usize, oracle.vertices);
    assert_eq!(piece.source.len(), oracle.vertices);
    assert_eq!(piece.points.len(), oracle.vertices);
    let mut sector_of = BTreeMap::new();
    let mut vertex_of = BTreeMap::new();
    let mut next = 0;
    for (h, &v) in topo.indices().iter().enumerate() {
        let sector = oracle.sector[under[h].index()];
        assert_eq!(
            *sector_of.entry(v).or_insert(sector),
            sector,
            "a vertex of two sectors"
        );
        assert_eq!(
            *vertex_of.entry(sector).or_insert(v),
            v,
            "a sector of two vertices"
        );
        assert!(v <= next, "vertices in the order of first use");
        next = next.max(v + 1);
    }
    for (v, point) in piece.points.iter().enumerate() {
        assert_eq!(*point, mesh.origin[piece.source[v] as usize]);
    }

    // The area of the region. The triangles are the same, written from
    // another corner: the cross products round differently, by about
    // 10^-16 of a squared side (100 mm) each.
    let pos = piece_positions(shape, piece);
    let of_region: Vec<[u32; 3]> = region_faces
        .iter()
        .map(|f| mesh.topo.triangles()[f.index()])
        .collect();
    let (got, want) = (
        area(topo.triangles(), &pos),
        area(&of_region, &cut_positions(shape, mesh)),
    );
    assert!(
        (got - want).abs() <= 1e-12 * want + AREA_ROUNDING_MM2,
        "area {got} of a region of {want}"
    );

    // No cut edge is left inside, and the edges of the boundary are the rim
    // half-edges of the region.
    let mut boundary = 0;
    for h in (0..topo.halfedge_count()).map(HalfEdgeId) {
        let cut_h = under[h.index()];
        assert_eq!(topo.twin(h).is_none(), on_rim(mesh, cut_h));
        boundary += usize::from(topo.twin(h).is_none());
    }
    assert_eq!(boundary, oracle.rim.len());

    // The rim: the boundary cycle, the piece on its left.
    let n = piece.rim.len();
    assert_eq!(n, boundary);
    assert_eq!(
        piece.rim.iter().collect::<BTreeSet<_>>().len(),
        n,
        "a rim vertex twice"
    );
    let rim_h: Vec<HalfEdgeId> = (0..n)
        .map(|k| {
            boundary_halfedge(topo, piece.rim[k], piece.rim[(k + 1) % n]).expect("a boundary edge")
        })
        .collect();

    // It starts where a stretch starts, and of those places at the smallest
    // half-edge of the piece (of all, when the rim is one free stretch).
    let starts: Vec<HalfEdgeId> = if piece.rim_arcs.len() == 1 && piece.rim_arcs[0].arc == NO_ARC {
        rim_h.clone()
    } else {
        piece
            .rim_arcs
            .iter()
            .map(|arc| rim_h[arc.rim.start as usize])
            .collect()
    };
    assert_eq!(starts.iter().min(), Some(&rim_h[0]));

    // The stretches: they cover the rim in order, each is one whole side of
    // one arc, and a new one starts only where something changes.
    assert_ne!(piece.rim_arcs, []);
    assert_eq!(piece.rim_arcs[0].rim.start, 0);
    assert_eq!(piece.rim_arcs[piece.rim_arcs.len() - 1].rim.end as usize, n);
    let mut sharers_at = 0;
    for (i, arc) in piece.rim_arcs.iter().enumerate() {
        assert!(!arc.is_empty());
        if i > 0 {
            assert_eq!(arc.rim.start, piece.rim_arcs[i - 1].rim.end);
        }
        assert_eq!(arc.sharers.start, sharers_at);
        sharers_at = arc.sharers.end;
        let sides: Vec<_> = arc
            .rim
            .clone()
            .map(|k| mesh.arc_at(under[rim_h[k as usize].index()]))
            .collect();
        let vertices: Vec<u32> = piece.arc_vertices(i).collect();
        assert_eq!(vertices.len(), arc.len() + 1);
        assert_eq!(vertices[0], piece.rim[arc.rim.start as usize]);
        assert_eq!(vertices[arc.len()], piece.rim[arc.rim.end as usize % n]);
        if arc.arc == NO_ARC {
            assert!(sides.iter().all(Option::is_none));
            assert_eq!(
                (arc.curve, arc.kind, arc.reversed),
                (NO_CURVE, RimKind::Free, false)
            );
            assert!(arc.sharers.is_empty());
            assert_eq!(piece.arc_curves(i).count(), 0);
            continue;
        }
        let of_cut = &mesh.arcs[arc.arc as usize];
        assert!(!of_cut.ignored);
        assert_eq!(arc.curve, of_cut.curve);
        // One whole side of the arc, or one of the two halves a corner
        // divides it in: `skipped` edges of the side come before it on the
        // rim.
        let count = piece.rim_arcs.len();
        let (j_before, j_after) = ((i + count - 1) % count, (i + 1) % count);
        let half_of = |j: usize| {
            let o = &piece.rim_arcs[j];
            j != i
                && (o.arc, o.reversed) == (arc.arc, arc.reversed)
                && o.len() + arc.len() == of_cut.edges.len()
        };
        let skipped = if arc.len() == of_cut.edges.len() {
            assert_eq!(
                corner_by_cut(mesh, piece, region, &under, &rim_h, arc.rim.start as usize),
                None,
                "a line that comes back through a corner, not divided"
            );
            0
        } else if half_of(j_after) {
            // The first half: the corner is where it ends.
            assert_eq!(
                corner_by_cut(mesh, piece, region, &under, &rim_h, arc.rim.start as usize),
                Some(arc.rim.end as usize % n),
                "divided where the line turns"
            );
            0
        } else {
            assert!(half_of(j_before), "one whole side of the arc, or a half");
            piece.rim_arcs[j_before].len()
        };
        assert_eq!(of_cut.sides[arc.side()], region);
        let other = of_cut.sides[1 - arc.side()];
        let kind = if other == region {
            RimKind::Dart
        } else {
            RimKind::Seam { region: other }
        };
        assert_eq!(arc.kind, kind);
        for (k, side) in sides.iter().enumerate() {
            let side = side.expect("on an arc");
            assert_eq!((side.arc, side.forward), (arc.arc, !arc.reversed));
            // Along the chain of the arc, or against it.
            let k = skipped + k;
            let along = u32::try_from(if arc.reversed {
                of_cut.edges.len() - 1 - k
            } else {
                k
            })
            .expect("small");
            assert_eq!(side.edge, of_cut.edges.start + along);
        }
        // The curves along it: the owner, then the sharers of the arc.
        let mut curves = vec![RimCurve {
            curve: of_cut.curve,
            reversed: arc.reversed,
        }];
        curves.extend(mesh.arc_sharers(arc.arc).iter().map(|s| RimCurve {
            curve: s.curve,
            reversed: s.forward == arc.reversed,
        }));
        assert_eq!(piece.arc_curves(i).collect::<Vec<_>>(), curves);
        assert_eq!(
            &piece.sharers[arc.sharers.start as usize..arc.sharers.end as usize],
            &curves[1..]
        );
        for c in &curves {
            assert_eq!(piece.runs_along(i, c.curve), Some(c.reversed));
        }
        // The length is the sum along the curve.
        let chain: Vec<DVec3> = mesh
            .arc_edges(arc.arc)
            .iter()
            .map(|&h| pos_of(shape, mesh, mesh.topo.origin(h)))
            .chain(
                mesh.arc_edges(arc.arc)
                    .last()
                    .map(|&h| pos_of(shape, mesh, mesh.topo.dest(h))),
            )
            .collect();
        // Of a half: its part of the chain.
        let first = if arc.reversed {
            of_cut.edges.len() - skipped - arc.len()
        } else {
            skipped
        };
        let mut length = 0.0;
        for pair in chain[first..=first + arc.len()].windows(2) {
            length += pair[0].distance(pair[1]);
        }
        assert_eq!(piece.arc_length(i, &pos), length);
    }
    assert_eq!(sharers_at as usize, piece.sharers.len());
    let count = piece.rim_arcs.len();
    for i in 0..count {
        let (a, b) = (&piece.rim_arcs[i], &piece.rim_arcs[(i + 1) % count]);
        // Two stretches in a row are never the same side of the same arc,
        // but for the two halves of one (checked above against the cut).
        let halves = a.arc != NO_ARC
            && a.len() + b.len() == mesh.arcs[a.arc as usize].edges.len()
            && a.len() < mesh.arcs[a.arc as usize].edges.len();
        assert!(
            count == 1 || halves || (a.arc, a.reversed) != (b.arc, b.reversed),
            "stretch {i} and the next are one"
        );
    }

    // The lips of the internal cuts: the same points, the other way.
    for (i, arc) in piece.rim_arcs.iter().enumerate() {
        let mate = piece.dart_mate(i);
        if arc.kind != RimKind::Dart {
            assert_eq!(mate, None);
            continue;
        }
        let j = mate.expect("the other lip");
        assert_ne!(i, j);
        assert_eq!(piece.dart_mate(j), Some(i));
        assert_eq!(piece.rim_arcs[j].arc, arc.arc);
        assert_ne!(piece.rim_arcs[j].reversed, arc.reversed);
        let mine: Vec<u32> = piece
            .arc_vertices(i)
            .map(|v| piece.source[v as usize])
            .collect();
        let mut theirs: Vec<u32> = piece
            .arc_vertices(j)
            .map(|v| piece.source[v as usize])
            .collect();
        theirs.reverse();
        assert_eq!(mine, theirs);
        assert_eq!(piece.arc_length(i, &pos), piece.arc_length(j, &pos));
    }
    under
}

fn pos_of(shape: &Shape, mesh: &CutMesh, v: VertexId) -> DVec3 {
    mesh.origin[v.index()].position_f64(&shape.topology, &shape.positions)
}

/// What the pieces of the cases held.
#[derive(Debug, Default)]
struct Totals {
    cuts: u32,
    regions: u32,
    disks: u32,
    not_disks: u32,
    with_slits: u32,
    slit_only: u32,
    seams: u32,
    darts: u32,
    free: u32,
    shared: u32,
    /// Vertices of the cut mesh that are more than one vertex of a piece.
    divided: u32,
    same_shape: u32,
    /// Stretches that are a half of a side of an arc divided at a corner.
    halves: u32,
    /// The same in the cuts that were told the nodes of the lines, and the
    /// sides those cuts have that were left whole.
    halves_at_nodes: u32,
    whole_with_nodes: u32,
}

impl Totals {
    fn add(&mut self, other: &Self) {
        self.cuts += other.cuts;
        self.regions += other.regions;
        self.disks += other.disks;
        self.not_disks += other.not_disks;
        self.with_slits += other.with_slits;
        self.slit_only += other.slit_only;
        self.seams += other.seams;
        self.darts += other.darts;
        self.free += other.free;
        self.shared += other.shared;
        self.divided += other.divided;
        self.same_shape += other.same_shape;
        self.halves += other.halves;
        self.halves_at_nodes += other.halves_at_nodes;
        self.whole_with_nodes += other.whole_with_nodes;
    }
}

/// A side of an arc on a rim, or a half of it: its vertices in the cut
/// along the curve, and its length.
type SidePart = (Vec<u32>, f64);

/// Every region of `mesh`: what `extract` answers is what the oracle says,
/// the mesh passes [`check_piece`], the buffers do not matter; and between
/// the pieces, every side of every arc that cuts is on the rim of its
/// region once, with the same points and the same length as the other side;
/// a side divided at a corner is divided at the same vertex on the other.
#[allow(clippy::too_many_lines)]
fn check_cut_pieces(shape: &Shape, mesh: &CutMesh, totals: &mut Totals) -> Vec<Option<PieceMesh>> {
    let mut ws = PieceWorkspace::new();
    let mut piece = PieceMesh::new();
    let mut pieces = Vec::new();
    // Per arc and side: the sources along the curve and the length, of
    // the whole side or of each of its two halves.
    let mut sides: BTreeMap<(u32, usize), Vec<SidePart>> = BTreeMap::new();
    let mut halves = 0;
    totals.cuts += 1;
    for region in 0..mesh.region_count {
        totals.regions += 1;
        let oracle = naive(mesh, region);
        let result = extract(mesh, region, &mut ws, &mut piece);
        assert_eq!(result, oracle.verdict, "region {region}");
        match result {
            Err(PieceError::NotDisk { slits, .. }) => {
                totals.not_disks += 1;
                totals.with_slits += u32::from(slits > 0);
            }
            Err(PieceError::SlitOnly) => totals.slit_only += 1,
            Err(e) => panic!("region {region}: {e}"),
            Ok(()) => {}
        }
        if result.is_err() {
            assert_eq!(piece, PieceMesh::new(), "an error leaves the mesh empty");
            pieces.push(None);
            continue;
        }
        totals.disks += 1;
        check_piece(shape, mesh, region, &piece, &oracle);
        // The same from new buffers: nothing is left of the piece before.
        assert_eq!(piece_of(mesh, region).as_ref(), Ok(&piece));
        let pos = piece_positions(shape, &piece);
        for (i, arc) in piece.rim_arcs.iter().enumerate() {
            match arc.kind {
                RimKind::Seam { .. } => totals.seams += 1,
                RimKind::Dart => totals.darts += 1,
                RimKind::Free => totals.free += 1,
            }
            totals.shared += u32::from(!arc.sharers.is_empty());
            if arc.arc == NO_ARC {
                continue;
            }
            let mut sources: Vec<u32> = piece
                .arc_vertices(i)
                .map(|v| piece.source[v as usize])
                .collect();
            if arc.reversed {
                sources.reverse();
            }
            let whole = arc.len() == mesh.arcs[arc.arc as usize].edges.len();
            let parts = sides.entry((arc.arc, arc.side())).or_default();
            parts.push((sources, piece.arc_length(i, &pos)));
            // Once, or as the two halves a corner divides it in
            // (`check_piece` has checked that they are of this rim).
            assert_eq!(
                parts.len(),
                if whole { 1 } else { parts.len().min(2) },
                "a side of arc {} on two rims",
                arc.arc
            );
            halves += u32::from(!whole);
        }
        let mut copies = BTreeMap::new();
        for &v in &piece.source {
            *copies.entry(v).or_insert(0_u32) += 1;
        }
        totals.divided +=
            u32::try_from(copies.values().filter(|&&c| c > 1).count()).expect("small");
        pieces.push(Some(piece.clone()));
    }
    // The arcs that cut: each on two sides in all.
    for (a, arc) in (0_u32..).zip(&mesh.arcs) {
        let found = [0, 1].map(|s| sides.get(&(a, s)));
        for (s, side) in found.iter().enumerate() {
            let disk = pieces[arc.sides[s] as usize].is_some();
            assert_eq!(side.is_some(), disk && !arc.ignored, "arc {a} side {s}");
        }
        if let [Some(left), Some(right)] = found {
            let chain: Vec<u32> = mesh
                .arc_edges(a)
                .iter()
                .map(|&h| mesh.topo.origin(h).0)
                .chain(mesh.arc_edges(a).last().map(|&h| mesh.topo.dest(h).0))
                .collect();
            // Along the curve: the half that starts where the arc does first.
            let along = |parts: &[SidePart]| {
                let mut parts = parts.to_vec();
                parts.sort_by_key(|(sources, _)| sources[0] != chain[0]);
                parts
            };
            let (left, right) = (along(left), along(right));
            assert_eq!(
                left.iter().map(|p| &p.0).collect::<Vec<_>>(),
                right.iter().map(|p| &p.0).collect::<Vec<_>>(),
                "arc {a}: the two sides are the same points, divided alike"
            );
            for (l, r) in left.iter().zip(&right) {
                assert_eq!(l.1, r.1, "arc {a}: the two sides measure the same");
            }
            let mut joined = left[0].0.clone();
            for part in &left[1..] {
                assert_eq!(joined.last(), part.0.first(), "arc {a}: the halves meet");
                joined.extend(&part.0[1..]);
            }
            assert_eq!(joined, chain);
        }
    }
    totals.halves += halves;
    pieces
}

/// D34: the pieces that a new line does not touch are the same shapes in
/// the cut with the line, though that cut numbers vertices, faces, arcs and
/// regions otherwise. `before` and `after` are the pieces of the two cuts;
/// `touched` the faces of the body the new line has a point on.
///
/// (The same lines under keys in another order, or drawn the other way, are
/// not the same cut to the bit: the point where two lines cross is computed
/// from the two in the order of their keys. The document never does that:
/// ids are not reused and every stretch is traced in one direction.)
fn untouched_pieces_keep_their_shape(
    before: &[Option<PieceMesh>],
    after: &[Option<PieceMesh>],
    touched: &BTreeSet<FaceId>,
    totals: &mut Totals,
) {
    for (region, piece) in before.iter().enumerate() {
        let Some(piece) = piece else { continue };
        if piece.parent.iter().any(|f| touched.contains(f)) {
            continue;
        }
        let same = after
            .iter()
            .flatten()
            .filter(|other| piece.same_shape(other))
            .count();
        // Two crossings can round to one place (M2-T05): the slivers
        // between such points are told apart by nothing but the cut.
        let places: Vec<String> = piece.points.iter().map(|p| format!("{p:?}")).collect();
        let twice = places.iter().collect::<BTreeSet<_>>().len() < places.len();
        assert!(
            same == 1 || (twice && same > 1),
            "region {region} is {same} pieces of the cut with one more line"
        );
        totals.same_shape += 1;
    }
}

// ---------------------------------------------------------------------------
// Lines on the plane, in millimetres
// ---------------------------------------------------------------------------

/// Cells per side of [`plane`].
const PLANE_CELLS: u32 = 8;

/// A square of 80 mm in cells of 10 mm, each split along the diagonal from
/// its corner nearest to the origin, normal +Z: every length is known.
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
    let PathPoint::Face(p) = plane_point(&shape.topology, x, y) else {
        panic!("({x}, {y}) is on an edge of the mesh");
    };
    mesh.region_at(p).expect("a point of the plane")
}

/// The square of the cases: counter-clockwise seen from +Z, its lower side
/// through two points where darts start.
const SQUARE: [(f64, f64); 6] = [
    (20.3, 20.4),
    (35.0, 20.4),
    (47.5, 20.4),
    (60.2, 20.4),
    (60.2, 60.7),
    (20.3, 60.7),
];
const SQUARE_PERIMETER_MM: f64 = 2.0 * (39.9 + 40.3);
const SQUARE_AREA_MM2: f64 = 39.9 * 40.3;

/// Slack of a length on the plane, mm: the points are `f32` coordinates of
/// their faces.
const PLANE_MM: f64 = 1e-3;

/// The stretches of the rim as `(curve, kind, reversed)`, the curve by its
/// position among the lines of the test (`None` for a free stretch).
fn stretches(piece: &PieceMesh) -> Vec<(Option<usize>, RimKind, bool)> {
    piece
        .rim_arcs
        .iter()
        .map(|arc| {
            let curve = (arc.curve != NO_CURVE).then(|| ((arc.curve - 100) / 10) as usize);
            (curve, arc.kind, arc.reversed)
        })
        .collect()
}

/// The rim is a cycle: `expected` is the stretches of `piece` in order, from
/// any of them.
fn assert_rim(piece: &PieceMesh, expected: &[(Option<usize>, RimKind, bool)]) {
    let got = stretches(piece);
    let n = got.len();
    let matches = n == expected.len()
        && (0..n).any(|turn| (0..n).all(|i| got[(i + turn) % n] == expected[i]));
    assert!(matches, "the rim is {got:?}, not a turn of {expected:?}");
}

fn lengths(shape: &Shape, piece: &PieceMesh) -> Vec<f64> {
    let pos = piece_positions(shape, piece);
    (0..piece.rim_arcs.len())
        .map(|i| piece.arc_length(i, &pos))
        .collect()
}

fn close(got: f64, want: f64) -> bool {
    (got - want).abs() < PLANE_MM
}

// ---------------------------------------------------------------------------
// Cases written by hand
// ---------------------------------------------------------------------------

#[test]
fn a_region_without_internal_cuts_is_a_disk_with_one_stretch() {
    let shape = plane();
    let topo = &shape.topology;
    for clockwise in [false, true] {
        let mut corners = SQUARE.to_vec();
        if clockwise {
            corners[1..].reverse();
        }
        let square = plane_line(topo, &corners, true);
        let mesh = cut_of(&shape, std::slice::from_ref(&square));
        let pieces = check_cut_pieces(&shape, &mesh, &mut Totals::default());
        let (inside, outside) = (
            region_at_mm(&shape, &mesh, 41.0, 37.0),
            region_at_mm(&shape, &mesh, 5.0, 3.0),
        );
        let piece = pieces[inside as usize].as_ref().expect("a disk");
        // One arc, the whole rim, with the piece on the left of a square
        // drawn counter-clockwise; it starts where the line starts.
        assert_eq!(piece.rim_arcs.len(), 1);
        let arc = &piece.rim_arcs[0];
        assert_eq!(arc.kind, RimKind::Seam { region: outside });
        assert_eq!(
            (arc.curve, arc.reversed, arc.side()),
            (key_of(0), clockwise, usize::from(clockwise))
        );
        assert_eq!(arc.rim, 0..u32::try_from(piece.rim.len()).expect("small"));
        assert_eq!(
            piece.points[piece.rim[0] as usize],
            canon(topo, &square.points[0])
        );
        let pos = piece_positions(&shape, piece);
        assert!(close(piece.arc_length(0, &pos), SQUARE_PERIMETER_MM));
        assert!(close(area(piece.topo.triangles(), &pos), SQUARE_AREA_MM2));
        // No vertex is divided.
        assert_eq!(
            piece.source.iter().collect::<BTreeSet<_>>().len(),
            piece.source.len()
        );

        // Around it, the plane with a hole.
        assert_eq!(
            piece_of(&mesh, outside),
            Err(PieceError::NotDisk {
                boundaries: 2,
                euler: 0,
                slits: 0
            })
        );
    }
}

/// How many vertices of the piece each vertex of the cut mesh is.
fn copies(piece: &PieceMesh) -> BTreeMap<u32, usize> {
    let mut copies = BTreeMap::new();
    for &v in &piece.source {
        *copies.entry(v).or_insert(0) += 1;
    }
    copies
}

#[test]
fn a_dart_opens_into_two_lips_that_meet_at_its_apex() {
    let shape = plane();
    let topo = &shape.topology;
    let square = plane_line(topo, &SQUARE, true);
    let dart = plane_line(topo, &[SQUARE[1], (35.0, 41.7)], false);
    let whole = cut_of(&shape, std::slice::from_ref(&square));
    let mesh = cut_of(&shape, &[square, dart.clone()]);
    assert_eq!(mesh.region_count, 2);
    let pieces = check_cut_pieces(&shape, &mesh, &mut Totals::default());
    let inside = region_at_mm(&shape, &mesh, 41.0, 37.0);
    let outside = region_at_mm(&shape, &mesh, 5.0, 3.0);
    let piece = pieces[inside as usize].as_ref().expect("a disk");

    // Up the left lip, down the right one, around the square.
    let seam = RimKind::Seam { region: outside };
    assert_rim(
        piece,
        &[
            (Some(0), seam, false),
            (Some(1), RimKind::Dart, false),
            (Some(1), RimKind::Dart, true),
        ],
    );
    let by_curve = |curve: usize| -> Vec<usize> {
        (0..piece.rim_arcs.len())
            .filter(|&i| piece.rim_arcs[i].curve == key_of(curve))
            .collect()
    };
    let [up, down] = by_curve(1)[..] else {
        panic!("two lips")
    };
    assert_eq!(piece.dart_mate(up), Some(down));
    assert_eq!(
        (piece.rim_arcs[up].side(), piece.rim_arcs[down].side()),
        (0, 1)
    );
    let len = lengths(&shape, piece);
    assert_eq!(len[up], len[down]);
    assert!(close(len[up], 21.3), "{}", len[up]);
    assert!(close(len[by_curve(0)[0]], SQUARE_PERIMETER_MM));

    // The apex is one vertex, where the first lip ends and the second
    // starts; every other point of the dart is two, the mouth included.
    let copies = copies(piece);
    let apex = piece.arc_vertices(up).last().expect("the lip has vertices");
    assert_eq!(piece.arc_vertices(down).next(), Some(apex));
    assert_eq!(
        piece.points[apex as usize],
        canon(topo, &dart.points[dart.points.len() - 1])
    );
    assert_eq!(copies[&piece.source[apex as usize]], 1);
    let on_dart: Vec<u32> = piece
        .arc_vertices(up)
        .map(|v| piece.source[v as usize])
        .collect();
    assert!(on_dart.len() >= 4, "the dart crosses several faces");
    for &v in &on_dart[..on_dart.len() - 1] {
        assert_eq!(copies[&v], 2, "vertex {v} of the dart");
    }
    assert_eq!(
        copies.values().filter(|&&c| c > 1).count(),
        on_dart.len() - 1
    );
    let mouth = piece.arc_vertices(up).next().expect("the lip has vertices");
    assert_eq!(piece.points[mouth as usize], canon(topo, &dart.points[0]));
    assert_ne!(piece.arc_vertices(down).last(), Some(mouth));

    // The same area as the square without the dart, and more vertices than
    // the region has by one per point of the dart but the apex.
    let pos = piece_positions(&shape, piece);
    assert!(close(area(piece.topo.triangles(), &pos), SQUARE_AREA_MM2));
    let without = piece_of(&whole, region_at_mm(&shape, &whole, 41.0, 37.0)).expect("a disk");
    assert!(piece.topo.vertex_count() > without.topo.vertex_count());
}

#[test]
fn two_darts_are_four_lips_between_the_stretches_of_the_line_they_leave() {
    let shape = plane();
    let topo = &shape.topology;
    let square = plane_line(topo, &SQUARE, true);
    let first = plane_line(topo, &[SQUARE[1], (33.1, 44.9)], false);
    let second = plane_line(topo, &[SQUARE[2], (49.2, 38.3)], false);
    let mesh = cut_of(&shape, &[square, first, second]);
    let pieces = check_cut_pieces(&shape, &mesh, &mut Totals::default());
    let inside = region_at_mm(&shape, &mesh, 41.0, 37.0);
    let outside = region_at_mm(&shape, &mesh, 5.0, 3.0);
    let piece = pieces[inside as usize].as_ref().expect("a disk");
    let seam = RimKind::Seam { region: outside };
    // The square is two arcs, from one mouth to the other and back around.
    assert_rim(
        piece,
        &[
            (Some(0), seam, false),
            (Some(2), RimKind::Dart, false),
            (Some(2), RimKind::Dart, true),
            (Some(0), seam, false),
            (Some(1), RimKind::Dart, false),
            (Some(1), RimKind::Dart, true),
        ],
    );
    let len = lengths(&shape, piece);
    let total: f64 = len.iter().sum();
    let darts = f64::hypot(1.9, 24.5) + f64::hypot(1.7, 17.9);
    assert!(close(total, SQUARE_PERIMETER_MM + 2.0 * darts), "{total}");
    for (i, arc) in piece.rim_arcs.iter().enumerate() {
        if let Some(j) = piece.dart_mate(i) {
            assert_eq!(len[i], len[j]);
            assert_eq!(arc.arc, piece.rim_arcs[j].arc);
        }
    }
}

/// The dart drawn as a V whose legs leave the apex together (M2-A coda):
/// the common stem is an internal cut of the piece, one arc of the older
/// leg that the younger shares, and each leg from the parting down is a
/// seam with the dart.
#[test]
#[allow(clippy::too_many_lines)]
fn a_dart_drawn_as_a_v_has_its_stem_as_two_lips_and_its_legs_as_seams() {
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
        if backwards {
            right.points.reverse();
        }
        let mesh = cut_of(&shape, &[waist.clone(), left, right]);
        assert_eq!(mesh.region_count, 3);
        let pieces = check_cut_pieces(&shape, &mesh, &mut Totals::default());
        let above = region_at_mm(&shape, &mesh, 12.3, 61.7);
        let below = region_at_mm(&shape, &mesh, 12.3, 8.4);
        let wedge = region_at_mm(&shape, &mesh, 36.9, 27.1);
        let piece = pieces[above as usize].as_ref().expect("a disk");
        let (to_below, to_wedge) = (
            RimKind::Seam { region: below },
            RimKind::Seam { region: wedge },
        );
        let len = lengths(&shape, piece);
        let find = |curve: usize, kind: RimKind, reversed: bool| -> usize {
            let found: Vec<usize> = (0..piece.rim_arcs.len())
                .filter(|&i| {
                    let arc = &piece.rim_arcs[i];
                    (arc.curve, arc.kind, arc.reversed) == (key_of(curve), kind, reversed)
                })
                .collect();
            assert_eq!(found.len(), 1, "curve {curve} {kind:?} reversed {reversed}");
            found[0]
        };
        let leg_mm = [0, 1].map(|k| f64::hypot(parting.0 - feet[k].0, parting.1 - feet[k].1));
        if stem_mm < 10.0 {
            // A short stem does not cut: the dart has its point where the
            // legs part, and the stem stays inside the piece.
            assert_rim(
                piece,
                &[
                    (None, RimKind::Free, false),
                    (Some(0), to_below, false),
                    (Some(1), to_wedge, true),
                    (Some(2), to_wedge, false),
                    (Some(0), to_below, false),
                ],
            );
            assert_eq!(piece.sharers, []);
            assert_eq!(copies(piece).values().filter(|&&c| c > 1).count(), 0);
        } else {
            // Up the older leg, up one lip of the stem, down the other,
            // down the younger leg.
            assert_rim(
                piece,
                &[
                    (None, RimKind::Free, false),
                    (Some(0), to_below, false),
                    (Some(1), to_wedge, true),
                    (Some(1), RimKind::Dart, true),
                    (Some(1), RimKind::Dart, false),
                    (Some(2), to_wedge, backwards),
                    (Some(0), to_below, false),
                ],
            );
            let (up, down) = (find(1, RimKind::Dart, true), find(1, RimKind::Dart, false));
            assert_eq!(piece.dart_mate(up), Some(down));
            assert_eq!(len[up], len[down]);
            assert!(close(len[up], stem_mm));
            // The stem is of both legs: the younger one shares it.
            for (lip, against_older) in [(up, true), (down, false)] {
                assert_eq!(
                    piece.arc_curves(lip).collect::<Vec<_>>(),
                    [
                        RimCurve {
                            curve: key_of(1),
                            reversed: against_older
                        },
                        RimCurve {
                            curve: key_of(2),
                            reversed: against_older != backwards
                        },
                    ]
                );
                assert_eq!(
                    piece.runs_along(lip, key_of(2)),
                    Some(against_older != backwards)
                );
                assert_eq!(piece.runs_along(lip, key_of(0)), None);
            }
        }
        let legs = [find(1, to_wedge, true), find(2, to_wedge, backwards)];
        for (leg, mm) in legs.into_iter().zip(leg_mm) {
            assert!(close(len[leg], mm), "{} for {mm}", len[leg]);
            assert!(piece.rim_arcs[leg].sharers.is_empty());
        }

        // The dart itself: the waist between the feet and the two legs.
        let dart = pieces[wedge as usize].as_ref().expect("a disk");
        assert_eq!(dart.rim_arcs.len(), 3);
        let dart_len = lengths(&shape, dart);
        for (i, arc) in dart.rim_arcs.iter().enumerate() {
            if arc.kind == (RimKind::Seam { region: above }) {
                let twin = (0..piece.rim_arcs.len())
                    .find(|&j| piece.rim_arcs[j].arc == arc.arc)
                    .expect("on both");
                assert_ne!(piece.rim_arcs[twin].reversed, arc.reversed);
                assert_eq!(
                    dart_len[i], len[twin],
                    "the leg measures the same from both sides"
                );
            }
        }
    }
}

// A V drawn with one line, and lines that are not one (review M3-a-1, A1
// and A2).

/// The waist of the cases below, and the mouths of the V's on it.
const WAIST_Y: f64 = 52.5;
const MOUTHS: [(f64, f64); 2] = [(20.0, WAIST_Y), (44.0, WAIST_Y)];

/// The line through `corners`, with the place of each corner among its
/// points: its nodes.
fn line_with_nodes(topo: &Topology, corners: &[(f64, f64)]) -> (SurfacePath, Vec<u32>) {
    let line = plane_line(topo, corners, false);
    let nodes = corners
        .iter()
        .map(|&(x, y)| {
            let at = canon(topo, &plane_point(topo, x, y));
            let found = line.points.iter().position(|p| canon(topo, p) == at);
            u32::try_from(found.expect("a corner of the line")).expect("few points")
        })
        .collect();
    (line, nodes)
}

/// The waist across the plane with one line from it and back to it through
/// `corners`, cut with the nodes of both known (or not): the mesh, with
/// its pieces checked, and the regions under the waist beside the line and
/// between the line and the waist.
fn hanging_line(
    shape: &Shape,
    corners: &[(f64, f64)],
    known: bool,
) -> (CutMesh, Vec<Option<PieceMesh>>, [u32; 2]) {
    let topo = &shape.topology;
    let (first, last) = (corners[0], corners[corners.len() - 1]);
    let (waist, waist_nodes) =
        line_with_nodes(topo, &[(0.0, WAIST_Y), first, last, (80.0, WAIST_Y)]);
    let (line, nodes) = line_with_nodes(topo, corners);
    let paths = [waist, line];
    let keys = [key_of(0), key_of(1)];
    let (mesh, defects) = if known {
        cut_with_nodes(shape, &paths, &keys, &[waist_nodes, nodes])
    } else {
        cut_with_keys(shape, &paths, &keys)
    };
    assert_eq!(defects, 0);
    assert_eq!(mesh.region_count, 3);
    let pieces = check_cut_pieces(shape, &mesh, &mut Totals::default());
    let beside = region_at_mm(shape, &mesh, 4.3, 8.4);
    let between = region_at_mm(shape, &mesh, first.0 + 3.1, WAIST_Y - 1.3);
    assert_ne!(beside, between);
    (mesh, pieces, [beside, between])
}

/// The stretches of `piece` along the line with key `key`: how many edges
/// each has, in the order of the rim.
fn stretches_along(piece: &PieceMesh, key: u32) -> Vec<usize> {
    let along = |arc: &&RimArc| arc.curve == key;
    piece
        .rim_arcs
        .iter()
        .filter(along)
        .map(RimArc::len)
        .collect()
}

/// A dart drawn as a V with one line is the two legs of the V drawn with
/// two, **wherever its apex is**: on a vertex of the body (a landmark, the
/// point of the bust), inside an edge, inside a face. The same pieces, the
/// rim divided at the same vertex, on both sides of the legs.
///
/// A cut that was not told the nodes sees only the apex inside a face.
#[test]
fn a_v_of_one_line_is_two_legs_wherever_its_apex_is() {
    let shape = plane();
    let topo = &shape.topology;
    for (what, apex) in [
        ("on a vertex", (30.0, 20.0)),
        ("inside an edge", (35.0, 20.0)),
        ("inside a face", (33.0, 22.0)),
    ] {
        let at = plane_point(topo, apex.0, apex.1);
        assert_eq!(matches!(at, PathPoint::Vertex(_)), what == "on a vertex");
        assert_eq!(
            matches!(at, PathPoint::Edge { .. }),
            what == "inside an edge"
        );
        let (mesh, pieces, [beside, wedge]) =
            hanging_line(&shape, &[MOUTHS[0], apex, MOUTHS[1]], true);

        // The same V with two lines, drawn the same way.
        let (waist, _) = line_with_nodes(
            topo,
            &[(0.0, WAIST_Y), MOUTHS[0], MOUTHS[1], (80.0, WAIST_Y)],
        );
        let legs = [
            plane_line(topo, &[MOUTHS[0], apex], false),
            plane_line(topo, &[apex, MOUTHS[1]], false),
        ];
        let leg_edges = legs.clone().map(|leg| leg.points.len() - 1);
        let [first, second] = legs;
        let two = cut_of(&shape, &[waist, first, second]);
        let two_pieces = check_cut_pieces(&shape, &two, &mut Totals::default());
        let two_regions = [
            region_at_mm(&shape, &two, 4.3, 8.4),
            region_at_mm(&shape, &two, MOUTHS[0].0 + 3.1, WAIST_Y - 1.3),
        ];

        for (region, other) in [beside, wedge].into_iter().zip(two_regions) {
            let piece = pieces[region as usize].as_ref().expect("a disk");
            let same = two_pieces[other as usize].as_ref().expect("a disk");
            assert!(piece.same_shape(same), "{what}");
            assert_eq!(piece.rim, same.rim, "{what}: the rim starts elsewhere");
            let ranges = |p: &PieceMesh| -> Vec<_> {
                p.rim_arcs.iter().map(|arc| arc.rim.clone()).collect()
            };
            assert_eq!(ranges(piece), ranges(same), "{what}");
            // Two stretches along the line, one per leg, each a seam with
            // the region on the other side of the legs.
            let mut along = stretches_along(piece, key_of(1));
            along.sort_unstable();
            let mut wanted = leg_edges.to_vec();
            wanted.sort_unstable();
            assert_eq!(along, wanted, "{what}");
            let across = if region == beside { wedge } else { beside };
            for arc in piece.rim_arcs.iter().filter(|arc| arc.curve == key_of(1)) {
                assert_eq!(arc.kind, RimKind::Seam { region: across }, "{what}");
            }
        }
        assert_eq!(
            mesh.arcs
                .iter()
                .filter(|arc| arc.curve == key_of(1))
                .count(),
            1
        );

        // Not told the nodes: the corner is seen only inside a face.
        let (_, blind, [beside, _]) = hanging_line(&shape, &[MOUTHS[0], apex, MOUTHS[1]], false);
        let piece = blind[beside as usize].as_ref().expect("a disk");
        let divided = stretches_along(piece, key_of(1)).len() == 2;
        assert_eq!(divided, what == "inside a face", "{what}");
    }
}

/// Nodes along the legs, where the line bends a little, do not hide the
/// apex: the V is divided there and nowhere else.
#[test]
fn a_v_with_nodes_along_its_legs_is_divided_at_its_apex() {
    let shape = plane();
    let apex = (30.0, 20.0);
    // Each leg through a node 1.5 mm off its chord: a bend of about 10°.
    let corners = [MOUTHS[0], (23.6, 36.0), apex, (38.4, 36.5), MOUTHS[1]];
    let (mesh, pieces, [beside, wedge]) = hanging_line(&shape, &corners, true);
    for region in [beside, wedge] {
        let piece = pieces[region as usize].as_ref().expect("a disk");
        let legs: Vec<&RimArc> = piece
            .rim_arcs
            .iter()
            .filter(|arc| arc.curve == key_of(1))
            .collect();
        assert_eq!(legs.len(), 2);
        // The two meet at the apex.
        let pos = piece_positions(&shape, piece);
        let n = piece.rim.len();
        let ends: Vec<DVec3> = legs
            .iter()
            .flat_map(|arc| [arc.rim.start, arc.rim.end])
            .map(|k| pos[piece.rim[k as usize % n] as usize])
            .collect();
        let at_apex = |p: &&DVec3| p.distance(DVec3::new(apex.0, apex.1, 0.0)) < PLANE_MM;
        assert_eq!(ends.iter().filter(at_apex).count(), 2, "{ends:?}");
    }
    // Three nodes inside the arc, one that turns back.
    let arc = mesh
        .arcs
        .iter()
        .find(|arc| arc.curve == key_of(1))
        .expect("the V");
    let turns: Vec<f32> = arc.edges.clone().filter_map(|e| mesh.arc_node(e)).collect();
    assert_eq!(turns.len(), 3, "{turns:?}");
    assert_eq!(
        turns
            .iter()
            .filter(|&&turn| turn >= CORNER_TURN_MIN_DEG)
            .count(),
        1,
        "{turns:?}"
    );
}

/// A line that is not a V is one edge (A2): a line of three nodes that
/// bends by a few degrees and goes on, between two points of one line, is
/// not divided, whether its node is inside a face or not; nor is a notch
/// with a flat bottom, which turns back at two nodes. A wide V, which turns
/// by more than a right angle and less than a dart, is two edges.
#[test]
fn a_line_that_bends_and_goes_on_is_one_edge() {
    let shape = plane();
    // From the waist down and back up far away: the node in the middle of
    // a nearly straight stretch, 2 mm off the chord of 60 mm (a bend of 8°).
    let far = [(10.0, WAIST_Y), (64.0, WAIST_Y)];
    for (what, corners, stretches) in [
        (
            "a bend inside a face",
            vec![far[0], (12.0, 12.0), (37.0, 10.3), (62.0, 12.0), far[1]],
            1,
        ),
        (
            "a bend on a vertex",
            vec![far[0], (12.0, 12.0), (40.0, 10.0), (62.0, 12.0), far[1]],
            1,
        ),
        (
            "a flat bottom",
            vec![MOUTHS[0], (20.0, 21.7), (44.0, 21.7), MOUTHS[1]],
            1,
        ),
        ("a wide V", vec![far[0], (37.0, 17.3), far[1]], 2),
        (
            "a wide V on a vertex",
            vec![far[0], (40.0, 20.0), far[1]],
            2,
        ),
    ] {
        let (mesh, pieces, regions) = hanging_line(&shape, &corners, true);
        for region in regions {
            let piece = pieces[region as usize].as_ref().expect("a disk");
            assert_eq!(stretches_along(piece, key_of(1)).len(), stretches, "{what}");
        }
        let arc = mesh
            .arcs
            .iter()
            .find(|arc| arc.curve == key_of(1))
            .expect("the line");
        let turns: Vec<f32> = arc.edges.clone().filter_map(|e| mesh.arc_node(e)).collect();
        assert_eq!(turns.len(), corners.len() - 2, "{what}: {turns:?}");
        if what.starts_with("a wide V") {
            // Not a dart: the apex is wider than 60°.
            assert!(
                turns[0] > CORNER_TURN_MIN_DEG && turns[0] < 120.0,
                "{what}: {turns:?}"
            );
        }
    }
}

/// The case of the review (A2): a patch closed by one line, divided in two
/// pieces by a taut line of three nodes that bends by 12° at the one in the
/// middle. One seam between the two pieces, as the line is one; a cut that
/// was not told the nodes takes the node inside a face for a corner and
/// makes two.
#[test]
fn a_patch_divided_by_a_line_that_bends_is_two_pieces_with_one_seam() {
    let shape = plane();
    let topo = &shape.topology;
    let (square, square_nodes) = line_with_closed_nodes(topo, &SQUARE);
    // From the lower side to the upper, 2.1 mm off the chord halfway: 6° each way.
    let corners = [(35.0, 20.4), (37.1, 40.3), (35.0, 60.7)];
    let (line, nodes) = line_with_nodes(topo, &corners);
    assert!(matches!(
        plane_point(topo, corners[1].0, corners[1].1),
        PathPoint::Face(_)
    ));
    let paths = [square, line];
    let keys = [key_of(0), key_of(1)];
    for (known, stretches) in [(false, 2), (true, 1)] {
        let (mesh, defects) = if known {
            cut_with_nodes(
                &shape,
                &paths,
                &keys,
                &[square_nodes.clone(), nodes.clone()],
            )
        } else {
            cut_with_keys(&shape, &paths, &keys)
        };
        assert_eq!((defects, mesh.region_count), (0, 3));
        let pieces = check_cut_pieces(&shape, &mesh, &mut Totals::default());
        for x in [27.3, 52.1] {
            let region = region_at_mm(&shape, &mesh, x, 41.7);
            let piece = pieces[region as usize].as_ref().expect("a disk");
            assert_eq!(
                stretches_along(piece, key_of(1)).len(),
                stretches,
                "known: {known}"
            );
        }
        if known {
            let arc = mesh.arcs.iter().find(|arc| arc.curve == key_of(1));
            let arc = arc.expect("the line");
            let turns: Vec<f32> = arc.edges.clone().filter_map(|e| mesh.arc_node(e)).collect();
            assert!(
                matches!(turns[..], [turn] if turn > 5.0 && turn < 13.0),
                "{turns:?}"
            );
        }
    }
}

/// [`line_with_nodes`] for a closed line.
fn line_with_closed_nodes(topo: &Topology, corners: &[(f64, f64)]) -> (SurfacePath, Vec<u32>) {
    let line = plane_line(topo, corners, true);
    let nodes = corners
        .iter()
        .map(|&(x, y)| {
            let at = canon(topo, &plane_point(topo, x, y));
            let found = line.points.iter().position(|p| canon(topo, p) == at);
            u32::try_from(found.expect("a corner of the line")).expect("few points")
        })
        .collect();
    (line, nodes)
}

#[test]
fn a_hole_or_a_floating_cut_is_not_a_disk() {
    let shape = plane();
    let topo = &shape.topology;
    let square = plane_line(topo, &SQUARE, true);
    // An island inside the square.
    let island = plane_line(
        topo,
        &[(31.2, 33.4), (44.6, 33.4), (44.6, 47.1), (31.2, 47.1)],
        true,
    );
    let mesh = cut_of(&shape, &[square.clone(), island]);
    check_cut_pieces(&shape, &mesh, &mut Totals::default());
    let ring = region_at_mm(&shape, &mesh, 25.0, 27.0);
    assert_eq!(
        piece_of(&mesh, ring),
        Err(PieceError::NotDisk {
            boundaries: 2,
            euler: 0,
            slits: 0
        })
    );
    assert!(piece_of(&mesh, region_at_mm(&shape, &mesh, 37.0, 41.0)).is_ok());

    // A line inside the square that touches nothing: it has to be joined
    // to the outline to become a dart.
    let floating = plane_line(topo, &[(31.2, 33.4), (44.6, 47.1)], false);
    let mesh = cut_of(&shape, &[square.clone(), floating]);
    assert_eq!(mesh.region_count, 2);
    check_cut_pieces(&shape, &mesh, &mut Totals::default());
    let inside = region_at_mm(&shape, &mesh, 25.0, 27.0);
    assert_eq!(
        piece_of(&mesh, inside),
        Err(PieceError::NotDisk {
            boundaries: 2,
            euler: 0,
            slits: 1
        })
    );

    // Two of them, and the island: four loops.
    let other = plane_line(topo, &[(50.3, 26.1), (55.7, 52.4)], false);
    let island = plane_line(topo, &[(24.1, 50.2), (29.3, 50.2), (27.2, 57.9)], true);
    let floating = plane_line(topo, &[(31.2, 33.4), (44.6, 47.1)], false);
    let mesh = cut_of(&shape, &[square, floating, other, island]);
    check_cut_pieces(&shape, &mesh, &mut Totals::default());
    let inside = region_at_mm(&shape, &mesh, 25.0, 27.0);
    assert_eq!(
        piece_of(&mesh, inside),
        Err(PieceError::NotDisk {
            boundaries: 4,
            euler: -2,
            slits: 2
        })
    );

    // A cut of a single edge of the mesh, both ends free.
    let v = |i: u32, j: u32| PathPoint::Vertex(VertexId(j * (PLANE_CELLS + 1) + i));
    let edge = SurfacePath {
        points: vec![v(3, 3), v(4, 4)],
        closed: false,
    };
    let mesh = cut_of(&shape, &[edge]);
    assert_eq!(mesh.arcs.len(), 1);
    assert!(!mesh.arcs[0].ignored);
    check_cut_pieces(&shape, &mesh, &mut Totals::default());
    assert_eq!(
        piece_of(&mesh, 0),
        Err(PieceError::NotDisk {
            boundaries: 2,
            euler: 0,
            slits: 1
        })
    );
}

#[test]
fn a_ring_opened_by_a_line_is_a_disk() {
    let shape = plane();
    let topo = &shape.topology;
    let square = plane_line(topo, &SQUARE, true);
    // From a corner of the square to the boundary of the plane.
    let opening = plane_line(topo, &[SQUARE[3], (80.0, 13.7)], false);
    let mesh = cut_of(&shape, &[square, opening]);
    assert_eq!(mesh.region_count, 2);
    let pieces = check_cut_pieces(&shape, &mesh, &mut Totals::default());
    let inside = region_at_mm(&shape, &mesh, 41.0, 37.0);
    let outside = region_at_mm(&shape, &mesh, 5.0, 3.0);
    let piece = pieces[outside as usize].as_ref().expect("a disk");
    // The boundary of the plane, in along one lip, around the square (which
    // the ring has on its right), out along the other lip.
    assert_rim(
        piece,
        &[
            (None, RimKind::Free, false),
            (Some(1), RimKind::Dart, true),
            (Some(0), RimKind::Seam { region: inside }, true),
            (Some(1), RimKind::Dart, false),
        ],
    );
    let len = lengths(&shape, piece);
    let total: f64 = len.iter().sum();
    let opening_mm = f64::hypot(19.8, 6.7);
    assert!(
        close(total, 320.0 + SQUARE_PERIMETER_MM + 2.0 * opening_mm),
        "{total}"
    );
    let pos = piece_positions(&shape, piece);
    assert!(close(
        area(piece.topo.triangles(), &pos),
        6400.0 - SQUARE_AREA_MM2
    ));
    // A free stretch has no curve.
    let free = piece
        .rim_arcs
        .iter()
        .position(|arc| arc.kind == RimKind::Free)
        .expect("free");
    assert_eq!(piece.rim_arcs[free].arc, NO_ARC);
    assert_eq!(piece.runs_along(free, key_of(0)), None);
}

#[test]
fn an_outline_that_touches_itself_is_one_vertex_per_side() {
    let shape = plane();
    let topo = &shape.topology;
    let touch = (40.3, 40.6);
    let first = plane_line(
        topo,
        &[(20.3, 20.4), (40.3, 20.4), touch, (20.3, 40.6)],
        true,
    );
    let second = plane_line(
        topo,
        &[touch, (60.2, 40.6), (60.2, 60.7), (40.3, 60.7)],
        true,
    );
    let touch_point = canon(topo, &plane_point(topo, touch.0, touch.1));
    assert!(first.points.contains(&touch_point) && second.points.contains(&touch_point));

    // The two squares in the plane: around them, a ring whose inner
    // boundary is a figure of eight.
    let mesh = cut_of(&shape, &[first.clone(), second.clone()]);
    assert_eq!(mesh.region_count, 3);
    check_cut_pieces(&shape, &mesh, &mut Totals::default());
    let outside = region_at_mm(&shape, &mesh, 5.0, 3.0);
    assert_eq!(
        piece_of(&mesh, outside),
        Err(PieceError::NotDisk {
            boundaries: 2,
            euler: 0,
            slits: 0
        })
    );

    // Opened by a line to the boundary, it is a disk that passes twice
    // through the point where the squares touch.
    let opening = plane_line(topo, &[(60.2, 60.7), (80.0, 66.3)], false);
    let mesh = cut_of(&shape, &[first, second, opening]);
    let pieces = check_cut_pieces(&shape, &mesh, &mut Totals::default());
    let outside = region_at_mm(&shape, &mesh, 5.0, 3.0);
    let piece = pieces[outside as usize].as_ref().expect("a disk");
    let at_touch: Vec<u32> = (0..piece.topo.vertex_count())
        .filter(|&v| piece.points[v as usize] == touch_point)
        .collect();
    assert_eq!(at_touch.len(), 2);
    assert!(at_touch.iter().all(|v| piece.rim.contains(v)));
    assert_eq!(piece.rim_arcs.len(), 6);
    assert_eq!(
        piece
            .rim_arcs
            .iter()
            .filter(|arc| arc.kind == RimKind::Dart)
            .count(),
        2
    );
}

#[test]
fn the_whole_of_a_surface() {
    // An open one without lines: a disk whose rim is its boundary.
    let shape = plane();
    let mesh = cut_of(&shape, &[]);
    let pieces = check_cut_pieces(&shape, &mesh, &mut Totals::default());
    let piece = pieces[0].as_ref().expect("a disk");
    assert_eq!(piece.rim_arcs.len(), 1);
    assert_eq!(piece.rim_arcs[0].kind, RimKind::Free);
    assert_eq!(piece.rim.len(), 32);
    assert!(close(lengths(&shape, piece)[0], 320.0));
    // It starts at its smallest half-edge: the first edge of the first face.
    assert_eq!(piece.rim[..2], [0, 1]);
    assert_eq!(piece_of(&mesh, 1), Err(PieceError::NoRegion));
    assert_eq!(piece_of(&mesh, u32::MAX), Err(PieceError::NoRegion));

    // A closed one without lines: no boundary at all.
    let sphere = shapes::icosphere(3);
    let mesh = cut_of(&sphere, &[]);
    assert_eq!(
        piece_of(&mesh, 0),
        Err(PieceError::NotDisk {
            boundaries: 0,
            euler: 2,
            slits: 0
        })
    );
    // A torus: no boundary, and a handle.
    let torus = shapes::torus(6, 4);
    let mesh = cut_of(&torus, &[]);
    assert_eq!(
        piece_of(&mesh, 0),
        Err(PieceError::NotDisk {
            boundaries: 0,
            euler: 0,
            slits: 0
        })
    );

    // A closed one cut along one edge is a disk no topology holds; along
    // two edges it is a disk whose rim is the two lips.
    let topo = &sphere.topology;
    let h = HalfEdgeId(0);
    let (a, b) = (topo.origin(h), topo.dest(h));
    let c = topo.dest(h.next());
    let one = SurfacePath {
        points: vec![PathPoint::Vertex(a), PathPoint::Vertex(b)],
        closed: false,
    };
    let mesh = cut_of(&sphere, &[one]);
    assert!(!mesh.arcs[0].ignored);
    check_cut_pieces(&sphere, &mesh, &mut Totals::default());
    assert_eq!(piece_of(&mesh, 0), Err(PieceError::SlitOnly));
    let two = SurfacePath {
        points: vec![a, b, c].into_iter().map(PathPoint::Vertex).collect(),
        closed: false,
    };
    let mesh = cut_of(&sphere, &[two]);
    let pieces = check_cut_pieces(&sphere, &mesh, &mut Totals::default());
    let piece = pieces[0].as_ref().expect("a disk");
    assert_eq!(piece.topo.vertex_count(), topo.vertex_count() + 1);
    assert_eq!(piece.rim.len(), 4);
    assert_rim(
        piece,
        &[
            (Some(0), RimKind::Dart, false),
            (Some(0), RimKind::Dart, true),
        ],
    );
    // A torus opened along a line is still not a disk.
    let ring = SurfacePath {
        points: vec![
            PathPoint::Vertex(VertexId(0)),
            PathPoint::Vertex(VertexId(1)),
            PathPoint::Vertex(VertexId(2)),
        ],
        closed: false,
    };
    if ring.validate(&torus.topology).is_ok() {
        let mesh = cut_of(&torus, &[ring]);
        check_cut_pieces(&torus, &mesh, &mut Totals::default());
        assert_eq!(
            piece_of(&mesh, 0),
            Err(PieceError::NotDisk {
                boundaries: 1,
                euler: -1,
                slits: 1
            })
        );
    }
}

/// The lengths are those of the positions given, not of the body the cut
/// was made on: the same piece on a body twice the size measures twice.
#[test]
fn lengths_are_measured_on_the_positions_given() {
    let shape = plane();
    let topo = &shape.topology;
    let square = plane_line(topo, &SQUARE, true);
    let dart = plane_line(topo, &[SQUARE[1], (35.0, 41.7)], false);
    let mesh = cut_of(&shape, &[square, dart]);
    let inside = region_at_mm(&shape, &mesh, 41.0, 37.0);
    let piece = piece_of(&mesh, inside).expect("a disk");
    let bigger: Vec<Vec3A> = shape.positions.iter().map(|p| *p * 2.0).collect();
    let (mut pos, mut twice) = (Vec::new(), Vec::new());
    piece.positions(topo, &shape.positions, &mut pos);
    piece.positions(topo, &bigger, &mut twice);
    for (i, arc) in piece.rim_arcs.iter().enumerate() {
        let (now, then) = (piece.arc_length(i, &twice), piece.arc_length(i, &pos));
        assert!((now - 2.0 * then).abs() < 1e-9, "{now} and {then}");
        // The arc of the cut keeps the length of the body it was cut on.
        assert!(close(mesh.arcs[arc.arc as usize].length_mm, then));
        // On the plane the flat piece is the piece: the same lengths.
        let flat: Vec<_> = twice.iter().map(|p| p.truncate()).collect();
        assert_eq!(piece.arc_length_2d(i, &flat), now);
    }
    // Positions that are not there are NaN, not a panic.
    assert!(piece.arc_length(0, &pos[..1]).is_nan());
    assert!(piece.arc_length(99, &pos).is_nan());
    piece.positions(topo, &shape.positions[..3], &mut pos);
    assert_eq!(pos.len(), piece.points.len());
    assert!(pos.iter().any(|p| p.is_nan()));
}

/// D34: a piece that stays the same when the cut changes is the same mesh,
/// though the cut numbers its vertices, arcs and regions otherwise.
#[test]
fn the_same_piece_from_another_cut_is_the_same_mesh() {
    let shape = plane();
    let topo = &shape.topology;
    let square = plane_line(topo, &SQUARE, true);
    let dart = plane_line(topo, &[SQUARE[1], (35.0, 41.7)], false);
    let inside_of =
        |mesh: &CutMesh| piece_of(mesh, region_at_mm(&shape, mesh, 41.0, 37.0)).expect("a disk");
    let mesh = cut_of(&shape, &[square.clone(), dart.clone()]);
    let piece = inside_of(&mesh);

    // Another line elsewhere, older than these: its points come first in
    // the cut mesh.
    let elsewhere = plane_line(topo, &[(3.1, 62.4), (14.2, 63.9), (9.8, 74.3)], true);
    let other = cut_of(&shape, &[elsewhere.clone(), square.clone(), dart.clone()]);
    let again = inside_of(&other);
    assert!(piece.same_shape(&again));
    assert_ne!(piece.source, again.source);
    assert_ne!(piece, again);
    assert_eq!(piece.rim, again.rim);
    assert_eq!(lengths(&shape, &piece), lengths(&shape, &again));

    // The dart drawn towards the square, and before it.
    let mut back = dart.clone();
    back.points.reverse();
    let other = cut_of(&shape, &[back, square.clone()]);
    let again = inside_of(&other);
    assert!(piece.same_shape(&again));
    assert_eq!(piece.rim, again.rim);

    // A line that ends on a corner of the square from outside: the piece
    // is the same, its outline is in one stretch more.
    let outer = plane_line(topo, &[SQUARE[3], (71.4, 9.3)], false);
    let other = cut_of(&shape, &[square.clone(), dart.clone(), outer]);
    let again = inside_of(&other);
    assert!(piece.same_shape(&again));
    assert_eq!(again.rim_arcs.len(), piece.rim_arcs.len() + 1);
    let (a, b) = (lengths(&shape, &piece), lengths(&shape, &again));
    assert!((a.iter().sum::<f64>() - b.iter().sum::<f64>()).abs() < 1e-9);

    // A line that crosses into the piece changes it.
    let through = plane_line(topo, &[(10.2, 30.1), (30.4, 31.7)], false);
    let other = cut_of(&shape, &[square, dart, through]);
    assert!(!piece.same_shape(&inside_of(&other)));
}

/// The buffers stop growing: a piece extracted again, after another one,
/// is written where it was.
#[test]
fn the_buffers_are_reused() {
    let shape = plane();
    let topo = &shape.topology;
    let square = plane_line(topo, &SQUARE, true);
    let dart = plane_line(topo, &[SQUARE[1], (35.0, 41.7)], false);
    let mesh = cut_of(&shape, &[square, dart]);
    let inside = region_at_mm(&shape, &mesh, 41.0, 37.0);
    let mut ws = PieceWorkspace::new();
    let mut piece = PieceMesh::new();
    assert_eq!(extract(&mesh, inside, &mut ws, &mut piece), Ok(()));
    let first = piece.clone();
    // The ring around it is refused, after its faces have been written: it
    // is the larger of the two, and the buffers grow to its size once.
    assert!(extract(&mesh, 1 - inside, &mut ws, &mut piece).is_err());
    assert_eq!(extract(&mesh, inside, &mut ws, &mut piece), Ok(()));
    let where_at = |piece: &PieceMesh| {
        (
            piece.source.as_ptr() as usize,
            piece.points.as_ptr() as usize,
            piece.parent.as_ptr() as usize,
            piece.rim.as_ptr() as usize,
            piece.rim_arcs.as_ptr() as usize,
            piece.topo.indices().as_ptr() as usize,
        )
    };
    let at = where_at(&piece);
    for _ in 0..3 {
        // A refusal leaves the mesh empty, and its buffers where they were.
        assert!(extract(&mesh, 1 - inside, &mut ws, &mut piece).is_err());
        assert_eq!(piece, PieceMesh::new());
        assert_eq!(extract(&mesh, inside, &mut ws, &mut piece), Ok(()));
        assert_eq!(piece, first);
        assert_eq!(where_at(&piece), at);
    }
}

// ---------------------------------------------------------------------------
// Random cuts
// ---------------------------------------------------------------------------

fn test_shapes() -> Vec<Shape> {
    vec![
        shapes::cube(),
        shapes::grid(3, 2),
        shapes::icosphere(2),
        shapes::torus(4, 3),
    ]
}

/// Walks on a lattice: lines that meet often and exactly, close small
/// loops, hang from each other.
fn lattice_case(seed: u64, totals: &mut Totals) {
    let mut rng = Rng(seed);
    let shapes = test_shapes();
    let shape = &shapes[rng.below(shapes.len())];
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
    let mesh = cut_of(shape, &paths);
    check_cut_pieces(shape, &mesh, totals);
    check_with_nodes(shape, &paths, totals);
}

/// The pieces of the cut of `paths` told that every point of every line is
/// a node: the same checks, with the corners where the lines turn back.
fn check_with_nodes(shape: &Shape, paths: &[SurfacePath], totals: &mut Totals) {
    let keys: Vec<u32> = (0..paths.len()).map(key_of).collect();
    let (mesh, _) = cut_with_nodes(shape, paths, &keys, &every_point(paths));
    let mut part = Totals::default();
    check_cut_pieces(shape, &mesh, &mut part);
    totals.halves_at_nodes += part.halves;
    totals.whole_with_nodes += part.seams + part.darts - part.halves;
}

/// Walks with free coordinates, cut twice: as they are, and with one more
/// line, whose key falls anywhere among theirs. Where both cuts take every
/// line, the pieces the new line does not touch keep their shape.
fn free_case(seed: u64, totals: &mut Totals) {
    let mut rng = Rng(seed);
    let shapes = test_shapes();
    let shape = &shapes[rng.below(shapes.len())];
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
    let mut paths: Vec<SurfacePath> = (0..curves)
        .map(|_| {
            let len = 2 + walker.rng.below(5);
            walker.walk(len)
        })
        .collect();
    let mut keys: Vec<u32> = (0..paths.len()).map(key_of).collect();
    let (mesh, defects) = cut_with_keys(shape, &paths, &keys);
    let pieces = check_cut_pieces(shape, &mesh, totals);
    check_with_nodes(shape, &paths, totals);

    // One more line, anywhere on the shape, older than some of the others.
    walker.faces = topo.face_count();
    let len = 2 + walker.rng.below(5);
    let extra = walker.walk(len);
    let touched: BTreeSet<FaceId> = extra
        .points
        .iter()
        .flat_map(|p| [faces_of(topo, p), faces_of(topo, &canon(topo, p))])
        .flatten()
        .collect();
    let at = walker.rng.below(paths.len() + 1);
    keys.insert(at, key_of(at) - 5);
    paths.insert(at, extra);
    let (other, other_defects) = cut_with_keys(shape, &paths, &keys);
    let others = check_cut_pieces(shape, &other, totals);
    if defects == 0 && other_defects == 0 {
        untouched_pieces_keep_their_shape(&pieces, &others, &touched, totals);
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2000))]

    #[test]
    fn lattice_walks_cut_into_pieces(seed in any::<u64>()) {
        lattice_case(seed, &mut Totals::default());
    }

    #[test]
    fn free_walks_cut_into_pieces(seed in any::<u64>()) {
        free_case(seed, &mut Totals::default());
    }
}

/// The two generators with fixed seeds: always the same cases, and the mix
/// the property tests are meant to cover.
#[test]
fn the_random_cases_cover_every_outcome() {
    let mut totals = Totals::default();
    for seed in 0..400 {
        lattice_case(seed, &mut totals);
        free_case(0x5eed_0000 + seed, &mut totals);
    }
    println!("{totals:?}");
    assert!(totals.disks > 500, "{totals:?}");
    assert!(totals.not_disks > 100, "{totals:?}");
    assert!(totals.with_slits > 20, "{totals:?}");
    assert!(totals.seams > 1000, "{totals:?}");
    assert!(totals.darts > 100, "{totals:?}");
    assert!(totals.free > 20, "{totals:?}");
    assert!(totals.shared > 5, "{totals:?}");
    assert!(totals.divided > 200, "{totals:?}");
    assert!(totals.same_shape > 80, "{totals:?}");
    assert!(totals.halves > 100, "{totals:?}");
    assert!(totals.halves_at_nodes > 100, "{totals:?}");
    assert!(totals.whole_with_nodes > 1000, "{totals:?}");
}

/// A long run of the generators, by hand:
/// `cargo test -p mou-pattern --release --test piece_props -- --ignored soak`.
#[test]
#[ignore = "long: run by hand"]
fn soak() {
    let mut totals = Totals::default();
    for seed in 0..200_000 {
        for (name, case, seed) in [
            (
                "lattice",
                lattice_case as fn(u64, &mut Totals),
                0xa11c_e000_0000 + seed,
            ),
            ("free", free_case, 0xf7ee_0000_0000 + seed),
        ] {
            let mut part = Totals::default();
            let run =
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| case(seed, &mut part)));
            if let Err(panic) = run {
                println!("{name} case, seed {seed:#x}");
                std::panic::resume_unwind(panic);
            }
            totals.add(&part);
        }
    }
    println!("{totals:?}");
}
