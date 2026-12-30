//! The trial slit of a piece (M3-T37, `mou_pattern::darts::slit`).
//!
//! - **The slit is the cut.** For a dart drawn along edges of the body from
//!   the rim of a piece to a vertex inside it, the piece opened by `slit`
//!   is the piece the cut of the body gives: the same triangles and
//!   vertices ([`PieceMesh::same_shape`]), the same rim from the same
//!   vertex, the same stretches; and, flattened, the same pattern
//!   ([`SLIT_FLAT_TOL_MM`]). On a cap of a sphere (a rim that is one closed
//!   line), on a square of a plane between four lines (a mouth inside a
//!   stretch and at a corner) and on a whole open surface (a free rim).
//! - **Invariants** of the opened mesh, for any chain of edges: the
//!   half-edge structure, a disk, the rim its boundary, the lips paired and
//!   the same points in opposite order, every stretch of the piece still
//!   there with the same edges.
//! - **Errors**, never panics: whatever the chain.

use glam::{DVec2, DVec3};
use mou_mesh::cut::{CutCurve, CutMesh, CutWorkspace, Overlay, cut, overlay};
use mou_mesh::shapes::{self, Shape};
use mou_mesh::{HalfEdgeId, PathPoint, SurfacePath, VertexId};
use mou_pattern::darts::{NO_ORIGIN, SLIT_CURVE, Slit, SlitError, SlitWorkspace, slit};
use mou_pattern::flatten::{FlatPiece, FlattenJob};
use mou_pattern::piece::{PieceMesh, PieceWorkspace, RimKind, extract};
use proptest::prelude::*;

/// The pattern of a piece opened by `slit` may differ by this, mm, at any
/// vertex, from the pattern of the piece cut for real along the same
/// edges. The two are the same mesh with the same positions, so the same
/// arithmetic in the same order: the difference found is 0. A nanometre is
/// what is left to a compiler that reorders a sum.
const SLIT_FLAT_TOL_MM: f64 = 1e-6;

// ---------------------------------------------------------------------------
// Pieces to slit
// ---------------------------------------------------------------------------

/// A sequence of numbers from a seed (xorshift64*).
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Self(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }

    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn below(&mut self, n: usize) -> usize {
        usize::try_from(self.next() % n.max(1) as u64).expect("small")
    }
}

/// The cut of `shape` along `paths`, none refused.
fn cut_of(shape: &Shape, paths: &[SurfacePath]) -> CutMesh {
    let topo = &shape.topology;
    let curves: Vec<CutCurve<'_>> = (100_u32..)
        .step_by(10)
        .zip(paths)
        .map(|(key, path)| {
            assert_eq!(path.validate(topo), Ok(()));
            CutCurve { key, path }
        })
        .collect();
    let mut ws = CutWorkspace::new();
    let mut ov = Overlay::new();
    overlay(topo, &curves, &mut ws, &mut ov);
    assert!(ov.defects().is_empty(), "{:?}", ov.defects());
    let mut mesh = CutMesh::new();
    assert_eq!(cut(topo, &shape.positions, &ov, &mut ws, &mut mesh), Ok(()));
    mesh
}

/// The piece of `cut` that has the vertex `inside` of the body in it, off
/// its rim.
fn piece_around(cut: &CutMesh, inside: u32) -> PieceMesh {
    let mut ws = PieceWorkspace::new();
    let mut piece = PieceMesh::new();
    for region in 0..cut.region_count {
        if extract(cut, region, &mut ws, &mut piece).is_err() {
            continue;
        }
        let found = piece
            .points
            .iter()
            .position(|p| *p == PathPoint::Vertex(VertexId(inside)));
        if found.is_some_and(|v| !piece.rim.contains(&u32::try_from(v).expect("few"))) {
            return piece;
        }
    }
    panic!("no piece around vertex {inside}");
}

/// The piece of `cut` made of the same faces of the body as `piece`.
fn piece_like(cut: &CutMesh, piece: &PieceMesh) -> PieceMesh {
    let mut ws = PieceWorkspace::new();
    let mut found = PieceMesh::new();
    for region in 0..cut.region_count {
        if extract(cut, region, &mut ws, &mut found).is_ok() && found.parent == piece.parent {
            return found;
        }
    }
    panic!("no piece with the faces of the one that was slit");
}

fn line(vertices: impl IntoIterator<Item = u32>, closed: bool) -> SurfacePath {
    SurfacePath {
        points: vertices
            .into_iter()
            .map(|v| PathPoint::Vertex(VertexId(v)))
            .collect(),
        closed,
    }
}

/// A piece of a shape, the lines that bound it, and a vertex of the body
/// inside it.
struct Bed {
    shape: Shape,
    outline: Vec<SurfacePath>,
    inside: u32,
    piece: PieceMesh,
}

impl Bed {
    fn new(shape: Shape, outline: Vec<SurfacePath>, inside: u32) -> Self {
        let piece = piece_around(&cut_of(&shape, &outline), inside);
        Self {
            shape,
            outline,
            inside,
            piece,
        }
    }

    fn positions(&self, piece: &PieceMesh) -> Vec<DVec3> {
        let mut pos = Vec::new();
        piece.positions(&self.shape.topology, &self.shape.positions, &mut pos);
        pos
    }

    /// The piece cut for real along the chain `path` of vertices of the
    /// piece, drawn from the mouth to the apex (or the other way).
    fn cut_along(&self, path: &[u32], from_apex: bool) -> PieceMesh {
        let mut points: Vec<PathPoint> = path
            .iter()
            .map(|&v| self.piece.points[v as usize])
            .collect();
        if from_apex {
            points.reverse();
        }
        let mut paths = self.outline.clone();
        paths.push(SurfacePath {
            points,
            closed: false,
        });
        piece_like(&cut_of(&self.shape, &paths), &self.piece)
    }
}

const SPHERE_SUBDIV: u32 = 6;

/// The cap of a sphere within `rings` edges of vertex `centre`: its rim is
/// one closed line. `None` if the vertices at that distance are not a
/// simple loop.
fn cap(centre: u32, rings: u32) -> Option<Bed> {
    let shape = shapes::icosphere(SPHERE_SUBDIV);
    let topo = &shape.topology;
    let n = topo.vertex_count() as usize;
    let mut dist = vec![u32::MAX; n];
    dist[centre as usize] = 0;
    let mut queue = std::collections::VecDeque::from([centre]);
    while let Some(v) = queue.pop_front() {
        for w in topo.neighbors(VertexId(v)) {
            if dist[w.index()] == u32::MAX {
                dist[w.index()] = dist[v as usize] + 1;
                queue.push_back(w.0);
            }
        }
    }
    // The boundary of the faces that have their three vertices in the cap.
    let inside = |h: HalfEdgeId| {
        topo.face_vertices(topo.face_of(h))
            .iter()
            .all(|v| dist[v.index()] <= rings)
    };
    let mut next = vec![u32::MAX; n];
    let mut edges = 0;
    for h in (0..topo.halfedge_count()).map(HalfEdgeId) {
        if inside(h) && !topo.twin(h).is_some_and(inside) {
            let from = topo.origin(h).index();
            if next[from] != u32::MAX {
                return None;
            }
            next[from] = topo.dest(h).0;
            edges += 1;
        }
    }
    let start = (0..n).find(|&v| next[v] != u32::MAX)?;
    let mut ring = vec![u32::try_from(start).ok()?];
    loop {
        let to = next[*ring.last()? as usize];
        if to == u32::MAX || ring.len() > edges {
            return None;
        }
        if to == ring[0] {
            break;
        }
        ring.push(to);
    }
    (ring.len() == edges).then(|| Bed::new(shape, vec![line(ring, true)], centre))
}

const GRID_CELLS: u32 = 8;

fn grid_vertex(i: u32, j: u32) -> u32 {
    j * (GRID_CELLS + 1) + i
}

/// A square of a plane between four lines along the rows and columns of
/// the mesh: a rim of four stretches.
fn square() -> Bed {
    let (lo, hi) = (1, GRID_CELLS - 1);
    let outline = vec![
        line((lo..=hi).map(|i| grid_vertex(i, lo)), false),
        line((lo..=hi).map(|j| grid_vertex(hi, j)), false),
        line((lo..=hi).rev().map(|i| grid_vertex(i, hi)), false),
        line((lo..=hi).rev().map(|j| grid_vertex(lo, j)), false),
    ];
    Bed::new(
        shapes::grid(GRID_CELLS, GRID_CELLS),
        outline,
        grid_vertex(3, 4),
    )
}

/// The whole of an open surface: a rim that is all free.
fn whole() -> Bed {
    Bed::new(
        shapes::grid(GRID_CELLS, GRID_CELLS),
        Vec::new(),
        grid_vertex(3, 4),
    )
}

/// A chain of edges of `piece` from a vertex of its rim into it, of up to
/// `most` edges, at random; `None` if the vertex chosen has no neighbour
/// inside.
fn chain(piece: &PieceMesh, rng: &mut Rng, most: usize) -> Option<Vec<u32>> {
    let topo = &piece.topo;
    let mut path = vec![piece.rim[rng.below(piece.rim.len())]];
    while path.len() <= most {
        let at = VertexId(*path.last()?);
        let free: Vec<u32> = topo
            .neighbors(at)
            .filter(|&w| !topo.is_boundary_vertex(w) && !path.contains(&w.0))
            .map(|w| w.0)
            .collect();
        if free.is_empty() {
            break;
        }
        path.push(free[rng.below(free.len())]);
    }
    (path.len() > 1).then_some(path)
}

// ---------------------------------------------------------------------------
// What an opened piece must be
// ---------------------------------------------------------------------------

/// The invariants of `opened`, the piece `mesh` opened along `path`.
#[allow(clippy::too_many_lines)]
fn check_slit(mesh: &PieceMesh, path: &[u32], opened: &PieceMesh, found: Slit, ws: &SlitWorkspace) {
    let (topo, old) = (&opened.topo, &mesh.topo);
    let edges = path.len() - 1;
    let origin = ws.origin();

    // A half-edge mesh, a disk, with the faces of the piece.
    assert_eq!(topo.check_invariants(), Ok(()));
    assert_eq!((topo.boundary_loops(), topo.euler_characteristic()), (1, 1));
    assert_eq!(
        topo.vertex_count() as usize,
        old.vertex_count() as usize + edges
    );
    assert_eq!(origin.len(), topo.vertex_count() as usize);
    assert_eq!(topo.triangles().len(), old.triangles().len());
    for (tri, was) in topo.triangles().iter().zip(old.triangles()) {
        assert_eq!(tri.map(|v| origin[v as usize]), *was);
    }
    // Every vertex once, those of the chain but the apex twice; numbered
    // as the faces first use them.
    let mut copies = vec![0; old.vertex_count() as usize];
    for &v in origin {
        copies[v as usize] += 1;
    }
    for (v, &n) in copies.iter().enumerate() {
        let on_chain = path[..edges].contains(&u32::try_from(v).expect("few"));
        assert_eq!(n, 1 + usize::from(on_chain), "vertex {v}");
    }
    let mut seen = 0;
    for &v in topo.triangles().iter().flatten() {
        assert!(v <= seen, "vertex {v} before {seen}");
        seen = seen.max(v + 1);
    }
    // What is per vertex and per face is carried.
    assert_eq!(opened.parent, mesh.parent);
    for (v, &was) in origin.iter().enumerate() {
        assert_eq!(opened.points[v], mesh.points[was as usize]);
        assert_eq!(opened.source[v], mesh.source[was as usize]);
    }

    // The rim is the boundary, in order, each vertex once.
    let rim = &opened.rim;
    assert_eq!(rim.len(), mesh.rim.len() + 2 * edges);
    let on_boundary = (0..topo.vertex_count())
        .filter(|&v| topo.is_boundary_vertex(VertexId(v)))
        .count();
    assert_eq!(on_boundary, rim.len());
    let leaves = |k: usize| topo.vertex_halfedge(VertexId(rim[k % rim.len()]));
    for k in 0..rim.len() {
        assert_eq!(topo.twin(leaves(k)), None);
        assert_eq!(topo.dest(leaves(k)).0, rim[(k + 1) % rim.len()]);
    }
    // Its stretches follow each other and cover it; it starts at the one
    // whose first half-edge is the smallest.
    let arcs = &opened.rim_arcs;
    assert_eq!(ws.arc_origin().len(), arcs.len());
    let mut at = 0;
    for arc in arcs {
        assert_eq!(arc.rim.start, at);
        assert!(arc.rim.start < arc.rim.end);
        at = arc.rim.end;
        assert!(leaves(0) <= leaves(arc.rim.start as usize));
    }
    assert_eq!(at as usize, rim.len());

    // The lips: two stretches that follow each other, the same points of
    // the piece in opposite order, the chain from the mouth to the apex.
    let [left, right] = found.lips.map(|lip| lip as usize);
    assert_eq!((right + arcs.len() - left) % arcs.len(), 1);
    for (lip, reversed) in [(left, false), (right, true)] {
        assert_eq!(arcs[lip].kind, RimKind::Dart);
        assert_eq!(arcs[lip].curve, SLIT_CURVE);
        assert_eq!(arcs[lip].reversed, reversed);
        assert_eq!(arcs[lip].len(), edges);
        assert_eq!(ws.arc_origin()[lip], NO_ORIGIN);
        assert!(opened.is_dart_lip(lip));
    }
    assert_eq!(opened.dart_mate(left), Some(right));
    assert_eq!(opened.dart_mate(right), Some(left));
    let was = |lip: usize| -> Vec<u32> {
        opened
            .arc_vertices(lip)
            .map(|v| origin[v as usize])
            .collect()
    };
    assert_eq!(was(left), path);
    assert_eq!(was(right), path.iter().rev().copied().collect::<Vec<_>>());
    assert_eq!(opened.arc_vertices(left).next(), Some(found.mouth[0]));
    assert_eq!(opened.arc_vertices(left).last(), Some(found.apex));
    assert_eq!(opened.arc_vertices(right).next(), Some(found.apex));
    assert_eq!(opened.arc_vertices(right).last(), Some(found.mouth[1]));
    assert_ne!(found.mouth[0], found.mouth[1]);
    let two_sides = opened
        .arc_vertices(left)
        .zip(opened.arc_vertices(right).rev())
        .filter(|(a, b)| a != b)
        .count();
    assert_eq!(two_sides, edges, "only the apex is one vertex");

    // The stretches of the piece are all there, with the same edges; the
    // one the mouth was inside of in two halves.
    let mut halves = 0;
    for (i, arc) in mesh.rim_arcs.iter().enumerate() {
        let parts: Vec<usize> = (0..arcs.len())
            .filter(|&k| ws.arc_origin()[k] as usize == i)
            .collect();
        assert!(
            !parts.is_empty() && parts.len() <= 2,
            "stretch {i}: {parts:?}"
        );
        halves += parts.len() - 1;
        let mut along: Vec<u32> = Vec::new();
        for &k in &parts {
            let part = &arcs[k];
            assert_eq!(
                (part.arc, part.curve, part.reversed, part.kind),
                (arc.arc, arc.curve, arc.reversed, arc.kind)
            );
            assert_eq!(
                opened.arc_curves(k).collect::<Vec<_>>(),
                mesh.arc_curves(i).collect::<Vec<_>>()
            );
            let vertices: Vec<u32> = opened.arc_vertices(k).map(|v| origin[v as usize]).collect();
            // The halves meet at the mouth, which is the end of one and
            // the start of the other.
            if along.last() == vertices.first() && mesh.rim_arcs.len() > 1 {
                along.pop();
            }
            along.extend(vertices);
        }
        let whole: Vec<u32> = mesh.arc_vertices(i).collect();
        if mesh.rim_arcs.len() > 1 {
            // In two halves the second comes first if the rim now starts
            // between them.
            let turned = parts.len() == 2 && along != whole;
            if turned {
                let first: Vec<u32> = opened
                    .arc_vertices(parts[1])
                    .map(|v| origin[v as usize])
                    .collect();
                let second: Vec<u32> = opened
                    .arc_vertices(parts[0])
                    .map(|v| origin[v as usize])
                    .collect();
                along = first;
                along.pop();
                along.extend(second);
            }
            assert_eq!(along, whole, "stretch {i}");
        } else {
            // One stretch all the way round: from the mouth to the mouth.
            assert_eq!(along.len(), whole.len());
            assert_eq!((along[0], along[along.len() - 1]), (path[0], path[0]));
        }
    }
    assert!(halves <= 1);
    assert_eq!(arcs.len(), mesh.rim_arcs.len().max(1) + 2 + halves);
}

/// The pattern of `mesh` at `pos`.
fn flattened(job: &mut FlattenJob, mesh: &PieceMesh, pos: &[DVec3]) -> FlatPiece {
    assert_eq!(job.start(mesh, pos, None), Ok(()));
    assert!(job.advance(u32::MAX));
    job.flat().clone()
}

/// Farthest two flattenings of the same vertices are from each other, mm.
fn farthest(a: &[DVec2], b: &[DVec2]) -> f64 {
    assert_eq!(a.len(), b.len());
    a.iter()
        .zip(b)
        .map(|(p, q)| p.distance(*q))
        .fold(0.0, f64::max)
}

/// `opened`, the piece of `bed` opened along `path`, is the piece cut for
/// real along it from the mouth to the apex: the same mesh, rim and
/// stretches.
fn assert_is_the_cut(bed: &Bed, path: &[u32], opened: &PieceMesh) -> PieceMesh {
    let real = bed.cut_along(path, false);
    assert!(real.same_shape(opened), "{path:?}");
    assert_eq!(real.rim, opened.rim, "{path:?}");
    let stretches = |piece: &PieceMesh| -> Vec<_> {
        piece
            .rim_arcs
            .iter()
            .map(|arc| {
                (
                    arc.rim.clone(),
                    arc.reversed,
                    std::mem::discriminant(&arc.kind),
                )
            })
            .collect()
    };
    assert_eq!(stretches(&real), stretches(opened), "{path:?}");
    // The lips are the lips.
    for (i, arc) in real.rim_arcs.iter().enumerate() {
        assert_eq!(real.dart_mate(i), opened.dart_mate(i), "{path:?}");
        assert_eq!(arc.sharers.len(), opened.rim_arcs[i].sharers.len());
    }
    real
}

/// One random chain on `bed`: opened, checked, compared with the cut;
/// then the opened piece opened again.
fn case(bed: &Bed, seed: u64, ws: &mut SlitWorkspace, out: &mut PieceMesh) -> bool {
    let mut rng = Rng::new(seed);
    let most = 1 + rng.below(6);
    let Some(path) = chain(&bed.piece, &mut rng, most) else {
        return false;
    };
    let found = slit(&bed.piece, &path, ws, out).unwrap_or_else(|e| panic!("{path:?}: {e}"));
    check_slit(&bed.piece, &path, out, found, ws);
    assert_is_the_cut(bed, &path, out);
    // Whatever the buffers held.
    let mut fresh = PieceMesh::new();
    let mut fresh_ws = SlitWorkspace::new();
    assert_eq!(
        slit(&bed.piece, &path, &mut fresh_ws, &mut fresh),
        Ok(found)
    );
    assert_eq!(&fresh, out);
    assert_eq!(fresh_ws.origin(), ws.origin());
    assert_eq!(fresh_ws.arc_origin(), ws.arc_origin());

    // A second dart in the opened piece: off the lips of the first.
    if let Some(second) = chain(out, &mut rng, most) {
        let mut twice = PieceMesh::new();
        match slit(out, &second, &mut fresh_ws, &mut twice) {
            Ok(found) => {
                check_slit(out, &second, &twice, found, &fresh_ws);
                let lips = twice
                    .rim_arcs
                    .iter()
                    .enumerate()
                    .filter(|(i, arc)| arc.kind == RimKind::Dart && twice.is_dart_lip(*i))
                    .count();
                assert_eq!(lips, 4, "two darts");
            }
            Err(e) => {
                assert_eq!(e, SlitError::MouthOnLip, "{second:?}");
                assert!(twice.rim.is_empty() && twice.topo.face_count() == 0);
            }
        }
    }
    true
}

fn beds() -> Vec<Bed> {
    let mut beds = vec![square(), whole()];
    beds.extend(
        [(0, 3), (17, 2), (101, 3), (200, 4)].map(|(centre, rings)| {
            cap(centre, rings).unwrap_or_else(|| panic!("the cap around {centre} is not a disk"))
        }),
    );
    beds
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(96))]

    /// Half-edge invariants of the opened mesh, and the slit is the cut,
    /// for chains at random on every kind of rim.
    #[test]
    fn a_slit_piece_is_a_piece_and_is_the_cut(seed in any::<u64>()) {
        thread_local! {
            static BEDS: Vec<Bed> = beds();
        }
        BEDS.with(|beds| {
            let mut ws = SlitWorkspace::new();
            let mut out = PieceMesh::new();
            let mut done = 0;
            for (i, bed) in beds.iter().enumerate() {
                done += usize::from(case(bed, seed.wrapping_add(i as u64), &mut ws, &mut out));
            }
            assert!(done > 0);
        });
    }

    /// Any chain at all is a slit or an error; after an error there is
    /// nothing in the output.
    #[test]
    fn any_chain_is_a_slit_or_an_error(
        path in prop::collection::vec(0_u32..70, 0..7),
        from_rim in any::<bool>(),
        seed in any::<u64>(),
    ) {
        thread_local! {
            static BED: Bed = square();
        }
        BED.with(|bed| {
            let piece = &bed.piece;
            let mut path = path;
            if from_rim && !path.is_empty() {
                path[0] = piece.rim[Rng::new(seed).below(piece.rim.len())];
            }
            let mut ws = SlitWorkspace::new();
            let mut out = PieceMesh::new();
            // Something to overwrite.
            let _ = slit(piece, &[piece.rim[1], bed_inside(bed)], &mut ws, &mut out);
            if let Ok(found) = slit(piece, &path, &mut ws, &mut out) {
                check_slit(piece, &path, &out, found, &ws);
            } else {
                assert!(out.rim.is_empty() && out.rim_arcs.is_empty());
                assert!(out.source.is_empty() && out.parent.is_empty());
                assert_eq!(out.topo.face_count(), 0);
                assert!(ws.origin().is_empty() && ws.arc_origin().is_empty());
            }
        });
    }
}

/// The vertex of the piece of `bed` that is its vertex inside.
fn bed_inside(bed: &Bed) -> u32 {
    let at = bed
        .piece
        .points
        .iter()
        .position(|p| *p == PathPoint::Vertex(VertexId(bed.inside)))
        .expect("the vertex inside");
    u32::try_from(at).expect("few")
}

/// The vertex of the piece of `bed` at `(i, j)` of the grid.
fn at_grid(bed: &Bed, i: u32, j: u32) -> u32 {
    let at = bed
        .piece
        .points
        .iter()
        .position(|p| *p == PathPoint::Vertex(VertexId(grid_vertex(i, j))))
        .expect("a vertex of the piece");
    u32::try_from(at).expect("few")
}

// ---------------------------------------------------------------------------
// Known cases
// ---------------------------------------------------------------------------

/// The criterion of M3-T37: for a dart along edges, the piece opened by
/// `slit` and the piece cut for real have the same outline and, flattened,
/// the same shape. On a cap of a sphere, where a dart from the rim to the
/// middle opens and the piece pulls less for it.
#[test]
fn the_pattern_of_a_slit_piece_is_the_pattern_of_the_cut() {
    let mut job = FlattenJob::new();
    let mut ws = SlitWorkspace::new();
    let mut opened = PieceMesh::new();
    let mut worst = 0.0_f64;
    let mut patterns = 0;
    for bed in beds() {
        let pos = bed.positions(&bed.piece);
        let before = flattened(&mut job, &bed.piece, &pos);
        assert_eq!(before.darts.len(), 0);
        let mut rng = Rng::new(7);
        for _ in 0..6 {
            let Some(path) = chain(&bed.piece, &mut rng, 5) else {
                continue;
            };
            let found = slit(&bed.piece, &path, &mut ws, &mut opened).expect("a slit");
            let real = assert_is_the_cut(&bed, &path, &opened);
            // The positions of the piece, carried: those of the cut.
            let mut carried = Vec::new();
            ws.carry(&pos, &mut carried);
            assert_eq!(carried, bed.positions(&real));

            let trial = flattened(&mut job, &opened, &carried);
            let cut = flattened(&mut job, &real, &carried);
            let off = farthest(&trial.uv, &cut.uv);
            assert!(off <= SLIT_FLAT_TOL_MM, "{path:?}: {off} mm");
            worst = worst.max(off);
            patterns += 1;
            // The same dart, as wide.
            let [dart] = trial.darts[..] else {
                panic!("{path:?}: {:?}", trial.darts);
            };
            assert_eq!([dart.arc, dart.mate], found.lips);
            assert_eq!(trial.darts, cut.darts);
            assert_eq!((trial.tight, trial.issue), (cut.tight, cut.issue));
            // The rim of the outline: the same lengths, stretch by stretch.
            assert_eq!(trial.arc_len, cut.arc_len);

            // Drawn from the apex to the mouth the cut has its lips the
            // other way round, and the pattern is the same piece of
            // fabric: the same lengths and the same mouth.
            let back = bed.cut_along(&path, true);
            assert!(back.same_shape(&opened));
            let other = flattened(&mut job, &back, &carried);
            let [flipped] = other.darts[..] else {
                panic!("{path:?}: {:?}", other.darts);
            };
            assert!((flipped.mouth_mm - dart.mouth_mm).abs() < 0.05, "{path:?}");
        }
    }
    assert!(patterns >= 30, "{patterns} patterns compared");
    println!("slit against cut: {patterns} patterns, farthest {worst:e} mm");
}

/// A dart from the rim of a cap to its middle: it opens, and the cap pulls
/// less than it did.
#[test]
fn a_slit_to_the_middle_of_a_cap_opens() {
    let bed = cap(0, 3).expect("a cap");
    let piece = &bed.piece;
    // From the rim down the rings to the middle.
    let centre = bed_inside(&bed);
    let mut path = vec![centre];
    let topo = &piece.topo;
    while !topo.is_boundary_vertex(VertexId(path[path.len() - 1])) {
        // Any neighbour farther from the centre, by how many faces of the
        // sphere apart they are: here, the first one not yet nearer.
        let at = path[path.len() - 1];
        let pos = bed.positions(piece);
        let far = |v: u32| pos[v as usize].distance(pos[centre as usize]);
        let next = topo
            .neighbors(VertexId(at))
            .map(|w| w.0)
            .max_by(|&a, &b| far(a).total_cmp(&far(b)))
            .expect("a neighbour");
        path.push(next);
    }
    path.reverse();
    assert_eq!(path.len(), 4, "three rings");

    let mut ws = SlitWorkspace::new();
    let mut opened = PieceMesh::new();
    let found = slit(piece, &path, &mut ws, &mut opened).expect("a slit");
    check_slit(piece, &path, &opened, found, &ws);
    assert_is_the_cut(&bed, &path, &opened);

    let mut job = FlattenJob::new();
    let pos = bed.positions(piece);
    let whole = flattened(&mut job, piece, &pos);
    let mut carried = Vec::new();
    ws.carry(&pos, &mut carried);
    let trial = flattened(&mut job, &opened, &carried);
    let [dart] = trial.darts[..] else {
        panic!("{:?}", trial.darts);
    };
    println!(
        "cap: tight {:.2}% whole, {:.2}% slit; mouth {:.2} mm, widest {:.2} mm",
        100.0 * whole.tight,
        100.0 * trial.tight,
        dart.mouth_mm,
        dart.widest_mm
    );
    assert!(dart.mouth_mm > 1.0, "{dart:?}");
    assert!(
        trial.tight < 0.75 * whole.tight,
        "{} {}",
        trial.tight,
        whole.tight
    );
}

/// A mouth inside a stretch divides it; a mouth at a corner divides
/// nothing; on a free rim the stretch goes round from the mouth to the
/// mouth.
#[test]
fn the_stretch_at_the_mouth() {
    let mut ws = SlitWorkspace::new();
    let mut opened = PieceMesh::new();

    let bed = square();
    assert_eq!(bed.piece.rim_arcs.len(), 4);
    // The middle of the lower side, two edges up.
    let path = [
        at_grid(&bed, 4, 1),
        at_grid(&bed, 4, 2),
        at_grid(&bed, 4, 3),
    ];
    let found = slit(&bed.piece, &path, &mut ws, &mut opened).expect("a slit");
    check_slit(&bed.piece, &path, &opened, found, &ws);
    assert_eq!(opened.rim_arcs.len(), 7);
    assert_eq!(
        ws.arc_origin().iter().filter(|&&a| a == NO_ORIGIN).count(),
        2
    );
    // A corner, along the diagonal.
    let path = [
        at_grid(&bed, 1, 1),
        at_grid(&bed, 2, 2),
        at_grid(&bed, 3, 3),
    ];
    let found = slit(&bed.piece, &path, &mut ws, &mut opened).expect("a slit");
    check_slit(&bed.piece, &path, &opened, found, &ws);
    assert_is_the_cut(&bed, &path, &opened);
    assert_eq!(opened.rim_arcs.len(), 6);

    let bed = whole();
    assert_eq!(bed.piece.rim_arcs.len(), 1);
    assert_eq!(bed.piece.rim_arcs[0].kind, RimKind::Free);
    let path = [
        at_grid(&bed, 4, 0),
        at_grid(&bed, 4, 1),
        at_grid(&bed, 5, 2),
    ];
    let found = slit(&bed.piece, &path, &mut ws, &mut opened).expect("a slit");
    check_slit(&bed.piece, &path, &opened, found, &ws);
    assert_is_the_cut(&bed, &path, &opened);
    assert_eq!(opened.rim_arcs.len(), 3);
    let free = (0..3)
        .find(|&i| opened.rim_arcs[i].kind == RimKind::Free)
        .expect("the rim");
    assert_eq!(opened.rim_arcs[free].len(), bed.piece.rim.len());
}

/// Every way a chain can be wrong, by name.
#[test]
fn what_cannot_be_slit() {
    let bed = square();
    let piece = &bed.piece;
    let g = |i: u32, j: u32| at_grid(&bed, i, j);
    let mut ws = SlitWorkspace::new();
    let mut out = PieceMesh::new();
    let mut refuse = |path: &[u32]| {
        let result = slit(piece, path, &mut ws, &mut out);
        assert_eq!(out.topo.face_count(), 0, "{path:?}");
        result.expect_err("refused")
    };
    assert_eq!(refuse(&[]), SlitError::TooShort);
    assert_eq!(refuse(&[g(4, 1)]), SlitError::TooShort);
    assert_eq!(refuse(&[g(4, 1), 9999]), SlitError::NoVertex { index: 1 });
    assert_eq!(refuse(&[g(4, 2), g(4, 3)]), SlitError::MouthInside);
    assert_eq!(
        refuse(&[g(4, 1), g(4, 2), g(4, 3), g(4, 2)]),
        SlitError::Repeated { index: 3 }
    );
    // Along the rim, and across the piece to the rim again.
    assert_eq!(
        refuse(&[g(4, 1), g(5, 1)]),
        SlitError::TouchesRim { index: 1 }
    );
    let across: Vec<u32> = (1..=7).map(|j| g(4, j)).collect();
    assert_eq!(refuse(&across), SlitError::TouchesRim { index: 6 });
    // Two vertices no edge joins: the diagonals go one way only.
    assert_eq!(
        refuse(&[g(4, 1), g(3, 2)]),
        SlitError::NotAnEdge { index: 0 }
    );
    assert_eq!(
        refuse(&[g(4, 1), g(4, 2), g(4, 4)]),
        SlitError::NotAnEdge { index: 1 }
    );

    // On a lip of a dart, at its mouth and at its apex.
    let mut opened = PieceMesh::new();
    let mut ws = SlitWorkspace::new();
    let found = slit(piece, &[g(4, 1), g(4, 2), g(4, 3)], &mut ws, &mut opened).expect("a slit");
    let lip: Vec<u32> = opened.arc_vertices(found.lips[0] as usize).collect();
    let inside = |v: u32| !opened.topo.is_boundary_vertex(VertexId(v));
    let mut tried = 0;
    for &mouth in &lip {
        let Some(next) = opened.topo.neighbors(VertexId(mouth)).find(|w| inside(w.0)) else {
            continue;
        };
        let mut out = PieceMesh::new();
        assert_eq!(
            slit(&opened, &[mouth, next.0], &mut ws, &mut out),
            Err(SlitError::MouthOnLip)
        );
        tried += 1;
    }
    // The mouth on this lip has no neighbour inside: the diagonals go the
    // other way.
    assert_eq!(tried, lip.len() - 1);

    // A mesh whose tables do not belong together.
    let mut broken = piece.clone();
    broken.rim.pop();
    let mut out = PieceMesh::new();
    assert_eq!(
        slit(&broken, &[g(4, 1), g(4, 2)], &mut ws, &mut out),
        Err(SlitError::Mismatch)
    );
}
