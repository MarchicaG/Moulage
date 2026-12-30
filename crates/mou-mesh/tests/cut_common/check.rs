//! The checker of the cut mesh: what a [`CutMesh`] must be, given the body
//! and the overlay it was cut from.
//!
//! [`check_cut`] is written apart from the cut and trusts nothing it
//! stores: the half-edge invariants, the same surface as the body, every
//! child inside its parent with a positive area by the exact predicate, the
//! areas, every arc of the overlay on a cut edge with the curves that run
//! along it, the regions (by a union of faces of its own), their
//! boundaries, the number of regions against Euler's formula on the cut
//! graph, and the arcs and the tails against a naive oracle.
//!
//! A file on its own, with no need of the test shapes: `tests/cut_props.rs`
//! uses it through `cut_common`, and the tests of the crates that trace
//! lines on the body include it by path
//! (`#[path = ".../mou-mesh/tests/cut_common/check.rs"] mod check;`).

// Each test binary uses a part of this. Exact comparisons are the point; a,
// b, c, f, h, p, q, u, v are the usual names of points, faces, half-edges
// and coordinates.
#![allow(dead_code, clippy::float_cmp, clippy::many_single_char_names)]

use std::collections::{BTreeMap, BTreeSet};

use glam::{DVec2, DVec3, Vec3A};
use mou_math::orient2d;
use mou_mesh::cut::{ArcSharer, CutMesh, Overlay, TAIL_MIN_MM, point_uv};
use mou_mesh::{FaceId, HalfEdgeId, PathPoint, SurfacePoint, Topology, VertexId};

/// "No region": the far side of an edge of the boundary.
const NONE: u32 = u32::MAX;

/// What [`check_cut`] measured.
#[derive(Debug, Clone, Default)]
pub struct Report {
    pub faces: u32,
    pub split_faces: u32,
    pub regions: u32,
    pub cut_edges: u32,
    pub arcs: u32,
    pub ignored_arcs: u32,
    /// Arcs with a different region on each side.
    pub separating_arcs: u32,
    /// Arcs that more than one curve runs along.
    pub shared_arcs: u32,
    /// Area of every region, mm², in the order of the regions.
    pub region_areas: Vec<f64>,
    /// Among the children of the faces that were split: the triangles
    /// without area in space, and those with an angle under [`SLIVER_DEG`]
    /// (the first are among the second).
    pub zero_area_faces: u32,
    pub sliver_faces: u32,
}

impl Report {
    pub fn counts(&self) -> [u32; 8] {
        [
            self.faces,
            self.split_faces,
            self.regions,
            self.cut_edges,
            self.arcs,
            self.ignored_arcs,
            self.separating_arcs,
            self.shared_arcs,
        ]
    }
}

/// Union-find with path halving.
struct Sets(Vec<u32>);

impl Sets {
    fn new(n: usize) -> Self {
        Self((0..u32::try_from(n).expect("fits in u32")).collect())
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
        // The smaller index is the root: the root of a set is its minimum.
        self.0[a.max(b) as usize] = a.min(b);
    }
}

/// A cut edge as the oracle sees it: from an arc of the overlay.
#[derive(Debug, Clone)]
struct OracleEdge {
    /// The half-edge that runs along the curve.
    h: HalfEdgeId,
    a: VertexId,
    b: VertexId,
    curve: u32,
    /// The other curves that run along it, in increasing key, each with
    /// whether it runs the same way: from [`Overlay::sharers`].
    sharers: Vec<ArcSharer>,
    length: f64,
}

/// Smallest angle of a triangle, degrees; 0 for one without area.
fn smallest_angle_deg(p: [DVec3; 3]) -> f64 {
    (0..3)
        .map(|k| {
            let (u, v) = (p[(k + 1) % 3] - p[k], p[(k + 2) % 3] - p[k]);
            u.cross(v).length().atan2(u.dot(v)).to_degrees()
        })
        .fold(f64::INFINITY, f64::min)
}

/// A triangle with an angle under this, degrees, is counted as a sliver.
pub const SLIVER_DEG: f64 = 1.0;

/// Twice the signed area of the triangle `a b c` along the unit normal `n`.
fn signed_area2(a: DVec3, b: DVec3, c: DVec3, n: DVec3) -> f64 {
    (b - a).cross(c - a).dot(n)
}

/// Checks `mesh` against the body and the overlay it was cut from. See the
/// head of the file.
#[allow(clippy::too_many_lines)]
pub fn check_cut(base: &Topology, pos: &[Vec3A], ov: &Overlay, mesh: &CutMesh) -> Report {
    let topo = &mesh.topo;
    let faces = topo.face_count();
    let base_vertices = base.vertex_count();

    // 1. A manifold, and the same surface.
    assert_eq!(topo.check_invariants(), Ok(()));
    assert_eq!(topo.euler_characteristic(), base.euler_characteristic());
    assert_eq!(topo.boundary_loops(), base.boundary_loops());

    // 2. Vertices: those of the body keep their index, then one per node
    // that is not on a vertex.
    let points = ov.node_points();
    let vertex_nodes = points
        .iter()
        .filter(|p| matches!(p, PathPoint::Vertex(_)))
        .count();
    assert_eq!(mesh.base_vertex_count(), base_vertices);
    assert_eq!(
        topo.vertex_count() as usize,
        base_vertices as usize + points.len() - vertex_nodes
    );
    assert_eq!(mesh.origin.len(), topo.vertex_count() as usize);
    for v in 0..base_vertices {
        assert_eq!(mesh.origin[v as usize], PathPoint::Vertex(VertexId(v)));
    }
    assert_eq!(
        &mesh.origin[base_vertices as usize..],
        &points[vertex_nodes..]
    );
    let vertex_of_node = |node: u32| -> VertexId {
        match points[node as usize] {
            PathPoint::Vertex(v) => v,
            _ => VertexId(base_vertices + node - u32::try_from(vertex_nodes).expect("few nodes")),
        }
    };
    // Where a vertex is in the frame of a face of the body, exactly.
    let uv_in = |v: VertexId, face: FaceId| -> DVec2 {
        let uv = if v.0 < base_vertices {
            point_uv(base, &PathPoint::Vertex(v), face)
        } else {
            let node = v.0 - base_vertices + u32::try_from(vertex_nodes).expect("few nodes");
            ov.node_uv(base, node, face)
        };
        uv.unwrap_or_else(|| panic!("vertex {v} is not on face {face}"))
    };
    let mut positions = Vec::new();
    mesh.positions(base, pos, &mut positions);
    assert_eq!(positions.len(), mesh.origin.len());
    for (v, p) in positions.iter().enumerate() {
        assert_eq!(*p, mesh.origin[v].position(base, pos), "vertex {v}");
    }
    assert_eq!(
        &positions[..base_vertices as usize],
        &pos[..base_vertices as usize]
    );
    let at = |v: VertexId| mesh.origin[v.index()].position_f64(base, pos);

    // 3. Faces: the children of each face of the body follow each other,
    // lie in it, wind like it and tile it.
    assert_eq!(mesh.parent.len(), faces as usize);
    let mut next = 0_u32;
    let mut split_faces = 0_u32;
    let mut total_area = 0.0;
    let mut base_area = 0.0;
    let mut face_area = vec![0.0; faces as usize];
    let (mut zero_area_faces, mut sliver_faces) = (0_u32, 0_u32);
    for f in 0..base.face_count() {
        let parent = FaceId(f);
        let children = mesh.children(parent);
        assert_eq!(children.start, next, "children of face {f}");
        assert!(!children.is_empty(), "face {f} has no child");
        next = children.end;
        let corners = base.face_vertices(parent).map(at);
        let normal = (corners[1] - corners[0]).cross(corners[2] - corners[0]);
        let parent_area2 = normal.length();
        base_area += 0.5 * parent_area2;
        if children.len() == 1 {
            assert_eq!(
                topo.face_vertices(FaceId(children.start)),
                base.face_vertices(parent)
            );
        } else {
            split_faces += 1;
        }
        let mut uv_area2 = 0.0;
        let mut signed2 = 0.0;
        for child in children.clone() {
            assert_eq!(mesh.parent[child as usize], parent, "face {child}");
            let vertices = topo.face_vertices(FaceId(child));
            let [a, b, c] = vertices.map(|v| uv_in(v, parent));
            let area2 = orient2d(a, b, c);
            assert!(area2 > 0.0, "face {child} of {f}: not counter-clockwise");
            uv_area2 += area2;
            let [pa, pb, pc] = vertices.map(at);
            let area = 0.5 * (pb - pa).cross(pc - pa).length();
            face_area[child as usize] = area;
            total_area += area;
            if children.len() > 1 {
                zero_area_faces += u32::from(area == 0.0);
                sliver_faces += u32::from(smallest_angle_deg([pa, pb, pc]) < SLIVER_DEG);
            }
            if parent_area2 > 0.0 {
                signed2 += signed_area2(pa, pb, pc, normal / parent_area2);
            }
        }
        // In the frame of the face the parent has twice-area 1.
        assert!((uv_area2 - 1.0).abs() < 1e-9, "face {f}: {uv_area2}");
        assert!(
            (signed2 - parent_area2).abs() <= 1e-9 * parent_area2.max(1.0),
            "face {f}: children {signed2}, parent {parent_area2}"
        );
    }
    assert_eq!(next, faces);
    assert!(
        (total_area - base_area).abs() <= 1e-6 * base_area,
        "area {total_area}, body {base_area}"
    );

    // 4. Every arc of the overlay is an edge; inside the surface it is a cut
    // edge of its curve, in its direction, with the curves that run along
    // it as its sharers.
    let half_edge: BTreeMap<(u32, u32), HalfEdgeId> = (0..topo.halfedge_count())
        .map(HalfEdgeId)
        .map(|h| ((topo.origin(h).0, topo.dest(h).0), h))
        .collect();
    assert_eq!(half_edge.len(), topo.halfedge_count() as usize);
    let half_edge_between = |a: VertexId, b: VertexId| half_edge.get(&(a.0, b.0)).copied();
    let mut edges: Vec<OracleEdge> = Vec::new();
    let all_arcs = ov
        .faces()
        .iter()
        .flat_map(|&f| ov.face_arcs(f))
        .chain(ov.edges().iter().flat_map(|&e| ov.edge_arcs(e)));
    for arc in all_arcs {
        let (a, b) = (vertex_of_node(arc.a), vertex_of_node(arc.b));
        let forward = half_edge_between(a, b);
        let backward = half_edge_between(b, a);
        assert!(
            forward.is_some() || backward.is_some(),
            "arc {arc:?} is not an edge"
        );
        let (Some(h), Some(twin)) = (forward, backward) else {
            // On the boundary: not a cut.
            let h = forward.or(backward).expect("one of the two");
            assert_eq!(mesh.arc_at(h), None);
            continue;
        };
        let side = mesh.arc_at(h).expect("a cut edge");
        let other = mesh.arc_at(twin).expect("a cut edge");
        assert!(side.forward && !other.forward, "arc {arc:?}");
        assert_eq!((side.arc, side.edge), (other.arc, other.edge));
        assert_eq!(mesh.arcs[side.arc as usize].curve, arc.curve);
        assert_eq!(mesh.arc_halfedges[side.edge as usize], h);
        let sharers: Vec<ArcSharer> = ov
            .sharers(arc.a, arc.b)
            .iter()
            .map(|shared| {
                assert!(shared.curve > arc.curve, "{shared:?} on {arc:?}");
                ArcSharer {
                    curve: shared.curve,
                    forward: shared.a == arc.a,
                }
            })
            .collect();
        assert_eq!(mesh.arc_sharers(side.arc), sharers, "arc {arc:?}");
        edges.push(OracleEdge {
            h,
            a,
            b,
            curve: arc.curve,
            sharers,
            length: at(a).distance(at(b)),
        });
    }
    let marked = (0..topo.halfedge_count())
        .filter(|&h| mesh.arc_at(HalfEdgeId(h)).is_some())
        .count();
    assert_eq!(
        marked,
        2 * edges.len(),
        "cut edges that are on no arc of the overlay"
    );
    assert_eq!(mesh.arc_halfedges.len(), edges.len());
    assert_eq!(mesh.arc_at(HalfEdgeId(topo.halfedge_count())), None);

    // 5. Regions, by a union of faces through the edges that are not cut.
    let mut sets = Sets::new(faces as usize);
    for h in (0..topo.halfedge_count()).map(HalfEdgeId) {
        if mesh.arc_at(h).is_none()
            && let Some(twin) = topo.twin(h)
        {
            sets.join(h.face().0, twin.face().0);
        }
    }
    let mut number: BTreeMap<u32, u32> = BTreeMap::new();
    let mut region_areas: Vec<f64> = Vec::new();
    assert_eq!(mesh.region.len(), faces as usize);
    for f in 0..faces {
        let root = sets.find(f);
        let count = u32::try_from(number.len()).expect("fits in u32");
        let region = *number.entry(root).or_insert(count);
        assert_eq!(mesh.region[f as usize], region, "region of face {f}");
        if region as usize == region_areas.len() {
            region_areas.push(0.0);
        }
        region_areas[region as usize] += face_area[f as usize];
    }
    let regions = u32::try_from(number.len()).expect("fits in u32");
    assert_eq!(mesh.region_count, regions);
    let mut listed = 0;
    for region in 0..regions {
        let list = mesh.region_faces(region);
        assert_ne!(list.len(), 0, "region {region} has no face");
        assert!(list.windows(2).all(|w| w[0] < w[1]), "region {region}");
        assert!(list.iter().all(|f| mesh.region[f.index()] == region));
        listed += list.len();
    }
    assert_eq!(listed, faces as usize);
    assert_eq!(mesh.region_faces(regions), &[]);
    // The boundary of a region: cut edges that are not ignored, and the
    // boundary of the surface.
    for h in (0..topo.halfedge_count()).map(HalfEdgeId) {
        let Some(twin) = topo.twin(h) else { continue };
        let apart = mesh.region[h.face().index()] != mesh.region[twin.face().index()];
        if apart {
            assert!(mesh.is_cut(h), "half-edge {h} separates two regions");
        }
        assert_eq!(
            mesh.is_cut(h),
            mesh.arc_at(h)
                .is_some_and(|s| !mesh.arcs[s.arc as usize].ignored)
        );
    }

    // 6. Euler on the cut graph. On a surface whose every component is a
    // sphere, a graph with E edges, V vertices and C components divides it
    // into E - V + C + (components of the surface) faces.
    let mut surface = Sets::new(base.face_count() as usize);
    for h in (0..base.halfedge_count()).map(HalfEdgeId) {
        if let Some(twin) = base.twin(h) {
            surface.join(h.face().0, twin.face().0);
        }
    }
    let components = (0..base.face_count())
        .filter(|&f| surface.find(f) == f)
        .count();
    let spheres = base.boundary_loops() == 0
        && i64::from(base.euler_characteristic()) == 2 * i64::try_from(components).expect("few");
    if spheres {
        let mut graph = Sets::new(topo.vertex_count() as usize);
        let mut on_graph: BTreeSet<u32> = BTreeSet::new();
        for e in &edges {
            graph.join(e.a.0, e.b.0);
            on_graph.extend([e.a.0, e.b.0]);
        }
        let parts = on_graph.iter().filter(|&&v| graph.find(v) == v).count();
        assert_eq!(
            regions as usize + on_graph.len(),
            edges.len() + parts + components,
            "Euler: {} edges, {} vertices, {parts} parts",
            edges.len(),
            on_graph.len()
        );
    }

    // 7. Tails and arcs against the oracle.
    let ignored = oracle_tails(topo, &edges);
    let chains = oracle_chains(topo, &edges, &ignored);
    assert_eq!(mesh.arcs.len(), chains.len(), "number of arcs");
    let index_of: BTreeMap<u32, usize> =
        edges.iter().enumerate().map(|(i, e)| (e.h.0, i)).collect();
    let mut expected_start = 0_u32;
    let mut ignored_arcs = 0;
    let mut separating_arcs = 0;
    let mut shared_arcs = 0;
    for (index, arc) in mesh.arcs.iter().enumerate() {
        let index = u32::try_from(index).expect("fits in u32");
        assert_eq!(arc.edges.start, expected_start, "arc {index}");
        assert!(arc.edges.end > arc.edges.start, "arc {index} is empty");
        expected_start = arc.edges.end;
        let chain = mesh.arc_edges(index);
        assert_eq!(chain.len(), arc.edges.len());
        let members: BTreeSet<usize> = chain.iter().map(|h| index_of[&h.0]).collect();
        assert_eq!(members.len(), chain.len());
        assert!(
            chains.contains(&members),
            "arc {index} is not a chain between junctions"
        );
        let mut length = 0.0;
        for (k, &h) in chain.iter().enumerate() {
            let e = &edges[index_of[&h.0]];
            assert_eq!(e.curve, arc.curve, "arc {index}");
            assert_eq!(ignored[index_of[&h.0]], arc.ignored, "arc {index}");
            if k + 1 < chain.len() {
                assert_eq!(topo.dest(h), topo.origin(chain[k + 1]), "arc {index}");
            }
            let side = mesh.arc_at(h).expect("a cut edge");
            assert_eq!(side.arc, index);
            assert_eq!(side.edge as usize, arc.edges.start as usize + k);
            let twin = topo.twin(h).expect("a cut edge has two faces");
            assert_eq!(
                arc.sides,
                [
                    mesh.region[h.face().index()],
                    mesh.region[twin.face().index()]
                ],
                "arc {index}"
            );
            length += e.length;
        }
        assert!(
            (arc.length_mm - length).abs() <= 1e-9 * length.max(1.0),
            "arc {index}: {} against {length}",
            arc.length_mm
        );
        if arc.ignored {
            ignored_arcs += 1;
            assert_eq!(arc.sides[0], arc.sides[1], "an ignored arc separates");
            assert!(arc.length_mm < TAIL_MIN_MM);
        }
        assert!(arc.sides[0] != NONE && arc.sides[1] != NONE);
        separating_arcs += u32::from(arc.sides[0] != arc.sides[1]);
        let sharers = mesh.arc_sharers(index);
        assert!(sharers.windows(2).all(|w| w[0].curve < w[1].curve));
        assert!(sharers.iter().all(|sharer| sharer.curve > arc.curve));
        shared_arcs += u32::from(!sharers.is_empty());
    }
    assert_eq!(expected_start as usize, edges.len());
    assert_eq!(
        mesh.arc_edges(u32::try_from(mesh.arcs.len()).expect("few")),
        &[]
    );
    assert_eq!(
        mesh.arc_sharers(u32::try_from(mesh.arcs.len()).expect("few")),
        &[]
    );
    assert!(
        mesh.arcs.windows(2).all(|w| w[0].curve <= w[1].curve),
        "arcs are not in the order of the curves"
    );

    // 8. Locating points: the face found contains the point.
    check_face_at(base, ov, mesh, &uv_in);

    Report {
        faces,
        split_faces,
        regions,
        cut_edges: u32::try_from(edges.len()).expect("fits in u32"),
        arcs: u32::try_from(mesh.arcs.len()).expect("fits in u32"),
        ignored_arcs,
        separating_arcs,
        shared_arcs,
        region_areas,
        zero_area_faces,
        sliver_faces,
    }
}

/// The cut edges at each vertex.
fn incidence(edges: &[OracleEdge]) -> BTreeMap<u32, Vec<usize>> {
    let mut at: BTreeMap<u32, Vec<usize>> = BTreeMap::new();
    for (i, e) in edges.iter().enumerate() {
        at.entry(e.a.0).or_default().push(i);
        at.entry(e.b.0).or_default().push(i);
    }
    at
}

/// Which cut edges are part of a tail shorter than [`TAIL_MIN_MM`]: the
/// rule of D31 as the cut states it, applied naively. In rounds: every
/// chain that hangs from a tip (a vertex off the boundary with one edge
/// left) up to the first vertex that does not have exactly two edges left
/// is measured, and the short ones are dropped together.
fn oracle_tails(topo: &Topology, edges: &[OracleEdge]) -> Vec<bool> {
    let at = incidence(edges);
    let mut ignored = vec![false; edges.len()];
    loop {
        let live = |v: u32, ignored: &[bool]| -> Vec<usize> {
            at[&v].iter().copied().filter(|&e| !ignored[e]).collect()
        };
        let mut drop: BTreeSet<usize> = BTreeSet::new();
        for &tip in at.keys() {
            if topo.is_boundary_vertex(VertexId(tip)) || live(tip, &ignored).len() != 1 {
                continue;
            }
            let mut chain = Vec::new();
            let mut length = 0.0;
            let mut v = tip;
            let mut edge = live(tip, &ignored)[0];
            loop {
                chain.push(edge);
                length += edges[edge].length;
                v = if edges[edge].a.0 == v {
                    edges[edge].b.0
                } else {
                    edges[edge].a.0
                };
                let here = live(v, &ignored);
                if topo.is_boundary_vertex(VertexId(v)) || here.len() != 2 {
                    break;
                }
                edge = if here[0] == edge { here[1] } else { here[0] };
            }
            if length < TAIL_MIN_MM {
                drop.extend(chain);
            }
        }
        if drop.is_empty() {
            return ignored;
        }
        for e in drop {
            ignored[e] = true;
        }
    }
}

/// The arcs as sets of cut edges: two edges of the same kind (ignored or
/// not) are in one arc when they meet at a vertex off the boundary that
/// has exactly those two edges of that kind, of one curve and with the same
/// other curves along them, one arriving and one leaving, and, for ignored
/// edges, no edge that counts.
fn oracle_chains(
    topo: &Topology,
    edges: &[OracleEdge],
    ignored: &[bool],
) -> BTreeSet<BTreeSet<usize>> {
    let at = incidence(edges);
    let mut sets = Sets::new(edges.len());
    for (&v, around) in &at {
        if topo.is_boundary_vertex(VertexId(v)) {
            continue;
        }
        for kind in [false, true] {
            let same: Vec<usize> = around
                .iter()
                .copied()
                .filter(|&e| ignored[e] == kind)
                .collect();
            if same.len() != 2 || (kind && same.len() != around.len()) {
                continue;
            }
            let (e, g) = (&edges[same[0]], &edges[same[1]]);
            let through = (e.b.0 == v && g.a.0 == v) || (g.b.0 == v && e.a.0 == v);
            if e.curve == g.curve && e.sharers == g.sharers && through {
                sets.join(
                    u32::try_from(same[0]).expect("few"),
                    u32::try_from(same[1]).expect("few"),
                );
            }
        }
    }
    let mut chains: BTreeMap<u32, BTreeSet<usize>> = BTreeMap::new();
    for e in 0..edges.len() {
        let root = sets.find(u32::try_from(e).expect("few"));
        chains.entry(root).or_default().insert(e);
    }
    chains.into_values().collect()
}

/// [`CutMesh::face_at`] on points of every split face (all of them when
/// they are few): the child found contains the point, by the exact
/// predicate on the coordinates of the overlay.
fn check_face_at(
    base: &Topology,
    ov: &Overlay,
    mesh: &CutMesh,
    uv_in: &dyn Fn(VertexId, FaceId) -> DVec2,
) {
    let _ = ov;
    let topo = &mesh.topo;
    // `SplitMix64` (Steele, Lea, Flood 2014): the multiples of 2^-53 in
    // `[0, 1)`.
    let mut state = u64::from(topo.face_count());
    #[allow(clippy::cast_precision_loss)]
    let mut unit = move || {
        state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ (z >> 31)) >> 11) as f64 / (1_u64 << 53) as f64
    };
    let split: Vec<u32> = (0..base.face_count())
        .filter(|&f| mesh.children(FaceId(f)).len() > 1)
        .collect();
    let stride = split.len() / 200 + 1;
    for &f in split.iter().step_by(stride) {
        let parent = FaceId(f);
        let children = mesh.children(parent);
        let mut probes: Vec<[f32; 2]> = Vec::new();
        // The centre of every child, and a few points at random.
        for child in children.clone() {
            let [a, b, c] = topo.face_vertices(FaceId(child)).map(|v| uv_in(v, parent));
            let centre = (a + b + c) / 3.0;
            #[allow(clippy::cast_possible_truncation)]
            probes.push([centre.x as f32, centre.y as f32]);
        }
        for _ in 0..4 {
            let (u, v) = (unit(), unit());
            let (u, v) = if u + v > 1.0 {
                (1.0 - u, 1.0 - v)
            } else {
                (u, v)
            };
            #[allow(clippy::cast_possible_truncation)]
            probes.push([u as f32, v as f32]);
        }
        for uv in probes {
            let p = SurfacePoint { face: parent, uv };
            let found = mesh.face_at(p).expect("a point of the body");
            assert!(
                children.contains(&found.0),
                "face {f}: {found} is not a child"
            );
            assert_eq!(mesh.region_at(p), Some(mesh.region[found.index()]));
            let q = DVec2::new(f64::from(uv[0]), f64::from(uv[1]));
            let inside_parent = q.x >= 0.0
                && q.y >= 0.0
                && orient2d(DVec2::new(1.0, 0.0), DVec2::new(0.0, 1.0), q) >= 0.0;
            if !inside_parent {
                continue;
            }
            let [a, b, c] = topo.face_vertices(found).map(|v| uv_in(v, parent));
            assert!(
                orient2d(a, b, q) >= 0.0 && orient2d(b, c, q) >= 0.0 && orient2d(c, a, q) >= 0.0,
                "face {f}: point {uv:?} is not in the child found"
            );
        }
    }
    // A face that is not split is its own child.
    if let Some(f) = (0..base.face_count()).find(|&f| mesh.children(FaceId(f)).len() == 1) {
        let p = SurfacePoint {
            face: FaceId(f),
            uv: [0.25, 0.25],
        };
        assert_eq!(
            mesh.face_at(p),
            Some(FaceId(mesh.children(FaceId(f)).start))
        );
    }
    let outside = SurfacePoint {
        face: FaceId(base.face_count()),
        uv: [0.25, 0.25],
    };
    assert_eq!(mesh.face_at(outside), None);
    assert_eq!(mesh.region_at(outside), None);
}
