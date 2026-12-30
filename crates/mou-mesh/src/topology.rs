//! Connectivity of a triangle mesh: an oriented manifold, with or without boundary.
//!
//! **Layout** (decision D16). The half-edge structure is implicit: half-edge
//! `h = 3 * face + corner` runs from the face's vertex `corner` to its vertex
//! `(corner + 1) % 3`. `next` and `prev` are arithmetic; only two things are
//! stored besides the triangle list: the twin of each half-edge and one outgoing
//! half-edge per vertex. Three flat `u32` arrays, no pointers.
//!
//! **What a `Topology` guarantees** (checked by [`Topology::from_triangles`],
//! and again from scratch by [`Topology::check_invariants`]):
//! - every face has three distinct vertices, all in range;
//! - an edge has one face (boundary) or two, and two faces traverse it in
//!   opposite directions: the surface is consistently oriented;
//! - a pair of vertices is joined by at most one edge;
//! - the faces around a vertex form a single fan, closed (interior vertex) or
//!   open from one boundary edge to another (boundary vertex): no vertex is a
//!   pinch point, and none is unused.
//!
//! Positions are not part of the topology: they are a separate slice, one
//! `Vec3A` per vertex, so that every size of the body shares one topology.
//!
//! **Towards M2.** Cutting will split edges and faces. The layout allows it
//! without moving anything: a split appends faces and rewrites a handful of
//! twins. `check_invariants` trusts nothing that is stored, so it is the check
//! the property tests of the cut will run after every operation.

use crate::ids::{EdgeId, FaceId, HalfEdgeId, VertexId};
use glam::Vec3A;

/// Marks a half-edge on the boundary in the twin array, and "none" in the
/// iterators. Never a valid half-edge: the largest one is `u32::MAX - 1`.
const NONE: u32 = u32::MAX;

/// Why a triangle list is not an oriented manifold.
///
/// Errors are reported in a fixed order: first the faces in input order (range,
/// then degeneracy), then the edges in increasing order of their vertex pair,
/// then the vertices in increasing order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum TopologyError {
    /// More than `u32::MAX / 3` faces: half-edge indices would not fit in `u32`.
    #[error("too many faces for 32-bit half-edge indices")]
    TooManyFaces,
    #[error("face {face} refers to vertex {vertex}, which is out of range")]
    IndexOutOfRange { face: FaceId, vertex: VertexId },
    #[error("face {face} uses the same vertex twice")]
    DegenerateFace { face: FaceId },
    /// `a < b`.
    #[error("the edge between vertices {a} and {b} is shared by more than two faces")]
    NonManifoldEdge { a: VertexId, b: VertexId },
    /// Two faces traverse the edge in the same direction; `a < b`. A face
    /// listed twice is reported this way too.
    #[error("the two faces on the edge between vertices {a} and {b} disagree on orientation")]
    InconsistentOrientation { a: VertexId, b: VertexId },
    /// The faces around the vertex form more than one fan ("butterfly").
    #[error("the faces around vertex {vertex} do not form a single fan")]
    NonManifoldVertex { vertex: VertexId },
    #[error("vertex {vertex} is not used by any face")]
    IsolatedVertex { vertex: VertexId },
}

/// A broken invariant found by [`Topology::check_invariants`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum InvariantError {
    #[error("the arrays do not have the lengths the counts require")]
    ArrayLength,
    #[error("half-edge {halfedge} starts from a vertex out of range")]
    VertexOutOfRange { halfedge: HalfEdgeId },
    #[error("face {face} uses the same vertex twice")]
    DegenerateFace { face: FaceId },
    #[error("the twin of half-edge {halfedge} is out of range")]
    TwinOutOfRange { halfedge: HalfEdgeId },
    #[error("the twin of the twin of half-edge {halfedge} is not itself")]
    TwinNotInvolution { halfedge: HalfEdgeId },
    #[error(
        "half-edge {halfedge} and its twin do not join the same vertices in opposite directions"
    )]
    TwinEndpoints { halfedge: HalfEdgeId },
    /// More than two half-edges on one pair of vertices, or two in the same direction.
    #[error("half-edge {halfedge} is on an edge with more than one face per side")]
    NonManifoldEdge { halfedge: HalfEdgeId },
    /// Two opposite half-edges on the same pair of vertices that are not twins.
    #[error("half-edge {halfedge} has an opposite half-edge that is not its twin")]
    UnmatchedTwin { halfedge: HalfEdgeId },
    #[error("the half-edge stored for vertex {vertex} does not start from it")]
    VertexHalfEdge { vertex: VertexId },
    #[error("vertex {vertex} is not used by any face")]
    IsolatedVertex { vertex: VertexId },
    /// The fan that starts at the stored half-edge does not reach every face of
    /// the vertex: either the vertex is a pinch point, or it is on the boundary
    /// and its stored half-edge is not the boundary one.
    #[error("the fan of vertex {vertex} does not cover all its faces")]
    VertexFan { vertex: VertexId },
    #[error("stored edge count {stored}, counted {counted}")]
    EdgeCount { stored: u32, counted: u32 },
    #[error("stored boundary loop count {stored}, counted {counted}")]
    BoundaryLoops { stored: u32, counted: u32 },
}

/// Buffers of [`Topology::rebuild`], reused from one call to the next.
#[derive(Debug, Default)]
pub struct TopologyScratch {
    /// Half-edges keyed by their vertex pair.
    keyed: Vec<(u64, u32)>,
    /// Corners per vertex.
    corners: Vec<u32>,
    /// Boundary half-edges already walked.
    seen: Vec<bool>,
}

/// Connectivity of an oriented manifold triangle mesh. See the [module docs](self).
///
/// Accessors that take an id index plain arrays: an id that does not come from
/// this topology panics like an out-of-range slice index. Data from outside
/// (files, documents) goes through [`Topology::from_triangles`],
/// [`SurfacePoint::is_on`](crate::SurfacePoint::is_on) and
/// [`SurfacePath::validate`](crate::SurfacePath::validate), which never panic.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Topology {
    vertex_count: u32,
    face_count: u32,
    /// Origin vertex of every half-edge, three per face: this is the triangle
    /// list itself, in the order it was given.
    origin: Vec<u32>,
    /// Twin of every half-edge, [`NONE`] on the boundary.
    twin: Vec<u32>,
    /// One outgoing half-edge per vertex: for a boundary vertex the one on the
    /// boundary, from which the counter-clockwise fan visits every face.
    vertex_halfedge: Vec<u32>,
    edge_count: u32,
    boundary_loops: u32,
}

impl Topology {
    /// The topology of no faces at all: what [`Topology::rebuild`] starts from.
    pub fn empty() -> Self {
        Self {
            vertex_count: 0,
            face_count: 0,
            origin: Vec::new(),
            twin: Vec::new(),
            vertex_halfedge: Vec::new(),
            edge_count: 0,
            boundary_loops: 0,
        }
    }

    /// Builds the topology of the triangles `tris` over `vertex_count` vertices.
    ///
    /// Faces keep their order and their corner order: face `i` is `tris[i]`, and
    /// [`Topology::indices`] is `tris` flattened.
    ///
    /// Cost: one sort of the half-edges, `O(F log F)`; a few arrays of `3 F`
    /// entries are allocated.
    ///
    /// # Errors
    /// The first reason, in the order documented on [`TopologyError`], why the
    /// triangles are not an oriented manifold in which every vertex is used.
    pub fn from_triangles(vertex_count: u32, tris: &[[u32; 3]]) -> Result<Self, TopologyError> {
        let mut topology = Self::empty();
        topology.rebuild(vertex_count, tris, &mut TopologyScratch::default())?;
        Ok(topology)
    }

    /// [`Topology::from_triangles`] in place: the arrays of `self` and of
    /// `scratch` are reused, so a topology that is rebuilt at every cut (M2,
    /// D30) stops allocating once they have grown to its size.
    ///
    /// # Errors
    /// As [`Topology::from_triangles`]; `self` is then left
    /// [empty](Topology::empty).
    pub fn rebuild(
        &mut self,
        vertex_count: u32,
        tris: &[[u32; 3]],
        scratch: &mut TopologyScratch,
    ) -> Result<(), TopologyError> {
        let result = self.rebuild_unchecked(vertex_count, tris, scratch);
        if result.is_err() {
            self.vertex_count = 0;
            self.face_count = 0;
            self.origin.clear();
            self.twin.clear();
            self.vertex_halfedge.clear();
            self.edge_count = 0;
            self.boundary_loops = 0;
        }
        debug_assert_eq!(self.check_invariants(), Ok(()));
        result
    }

    /// The work of [`Topology::rebuild`]; on error `self` is half written.
    fn rebuild_unchecked(
        &mut self,
        vertex_count: u32,
        tris: &[[u32; 3]],
        scratch: &mut TopologyScratch,
    ) -> Result<(), TopologyError> {
        let face_count = u32::try_from(tris.len())
            .ok()
            .filter(|f| f.checked_mul(3).is_some())
            .ok_or(TopologyError::TooManyFaces)?;
        let halfedge_count = face_count * 3;
        let Self {
            origin,
            twin,
            vertex_halfedge,
            ..
        } = self;

        // Faces.
        origin.clear();
        origin.reserve(tris.len() * 3);
        for (face, tri) in (0..face_count).map(FaceId).zip(tris) {
            if let Some(&vertex) = tri.iter().find(|&&v| v >= vertex_count) {
                return Err(TopologyError::IndexOutOfRange {
                    face,
                    vertex: VertexId(vertex),
                });
            }
            if tri[0] == tri[1] || tri[1] == tri[2] || tri[2] == tri[0] {
                return Err(TopologyError::DegenerateFace { face });
            }
            origin.extend_from_slice(tri);
        }

        // Edges: after sorting by vertex pair, the half-edges of an edge are
        // adjacent. One is a boundary edge; two must run in opposite directions.
        sort_by_vertex_pair(origin, &mut scratch.keyed);
        twin.clear();
        twin.resize(origin.len(), NONE);
        for group in scratch.keyed.chunk_by(|x, y| x.0 == y.0) {
            match *group {
                [] | [_] => {}
                [(key, h0), (_, h1)] => {
                    if origin[h0 as usize] == origin[h1 as usize] {
                        let (a, b) = unpack_pair(key);
                        return Err(TopologyError::InconsistentOrientation { a, b });
                    }
                    twin[h0 as usize] = h1;
                    twin[h1 as usize] = h0;
                }
                [(key, _), ..] => {
                    let (a, b) = unpack_pair(key);
                    return Err(TopologyError::NonManifoldEdge { a, b });
                }
            }
        }

        // Vertices: count the corners at each vertex and pick its half-edge,
        // preferring one on the boundary; then the fan from that half-edge must
        // reach every corner.
        let corners = &mut scratch.corners;
        corners.clear();
        corners.resize(vertex_count as usize, 0);
        vertex_halfedge.clear();
        vertex_halfedge.resize(vertex_count as usize, NONE);
        let mut boundary_halfedges = 0_u32;
        for h in 0..halfedge_count {
            let v = origin[h as usize] as usize;
            corners[v] += 1;
            let on_boundary = twin[h as usize] == NONE;
            boundary_halfedges += u32::from(on_boundary);
            if vertex_halfedge[v] == NONE || on_boundary {
                vertex_halfedge[v] = h;
            }
        }
        for v in 0..vertex_count {
            let vertex = VertexId(v);
            let count = corners[v as usize];
            if count == 0 {
                return Err(TopologyError::IsolatedVertex { vertex });
            }
            if fan_len(twin, vertex_halfedge[v as usize], count) != count {
                return Err(TopologyError::NonManifoldVertex { vertex });
            }
        }

        // A closed surface has no boundary to walk.
        self.boundary_loops = if boundary_halfedges == 0 {
            0
        } else {
            count_boundary_loops(origin, twin, vertex_halfedge, &mut scratch.seen)
        };
        self.vertex_count = vertex_count;
        self.face_count = face_count;
        // 3 F = 2 E - (boundary edges): every interior edge has two half-edges.
        self.edge_count = (halfedge_count - boundary_halfedges) / 2 + boundary_halfedges;
        Ok(())
    }

    #[inline]
    pub fn vertex_count(&self) -> u32 {
        self.vertex_count
    }

    #[inline]
    pub fn face_count(&self) -> u32 {
        self.face_count
    }

    /// Number of half-edges: `3 * face_count`. Edge ids are below this value.
    #[inline]
    pub fn halfedge_count(&self) -> u32 {
        self.face_count * 3
    }

    /// Number of undirected edges.
    #[inline]
    pub fn edge_count(&self) -> u32 {
        self.edge_count
    }

    /// The triangle list, three vertex indices per face: the index buffer.
    #[inline]
    pub fn indices(&self) -> &[u32] {
        &self.origin
    }

    /// The triangle list, one `[u32; 3]` per face: what
    /// [`Topology::from_triangles`] was given.
    #[inline]
    pub fn triangles(&self) -> &[[u32; 3]] {
        // The length is a multiple of three: the remainder is empty.
        self.origin.as_chunks::<3>().0
    }

    /// The three vertices of `f`, counter-clockwise seen from outside.
    #[inline]
    pub fn face_vertices(&self, f: FaceId) -> [VertexId; 3] {
        let i = f.index() * 3;
        [
            VertexId(self.origin[i]),
            VertexId(self.origin[i + 1]),
            VertexId(self.origin[i + 2]),
        ]
    }

    /// Positions of the three vertices of `f`; `None` if the face is not in the
    /// topology or `pos` is too short. Never panics.
    #[inline]
    pub fn face_positions(&self, f: FaceId, pos: &[Vec3A]) -> Option<[Vec3A; 3]> {
        let i = f.index().checked_mul(3)?;
        let tri = self.origin.get(i..i.checked_add(3)?)?;
        Some([
            *pos.get(tri[0] as usize)?,
            *pos.get(tri[1] as usize)?,
            *pos.get(tri[2] as usize)?,
        ])
    }

    /// The corner of `f` (0, 1 or 2) where vertex `v` sits, if it is one of its vertices.
    #[inline]
    pub fn corner_of(&self, f: FaceId, v: VertexId) -> Option<u8> {
        let [v0, v1, v2] = self.face_vertices(f);
        if v0 == v {
            Some(0)
        } else if v1 == v {
            Some(1)
        } else if v2 == v {
            Some(2)
        } else {
            None
        }
    }

    /// The half-edge that leaves corner `corner` of `f` (taken modulo 3).
    #[inline]
    pub fn halfedge(&self, f: FaceId, corner: u8) -> HalfEdgeId {
        HalfEdgeId(f.0 * 3 + u32::from(corner % 3))
    }

    /// The next half-edge around the face. Same as [`HalfEdgeId::next`].
    #[inline]
    pub fn next(&self, h: HalfEdgeId) -> HalfEdgeId {
        h.next()
    }

    /// The previous half-edge around the face. Same as [`HalfEdgeId::prev`].
    #[inline]
    pub fn prev(&self, h: HalfEdgeId) -> HalfEdgeId {
        h.prev()
    }

    /// The half-edge on the other side of the edge; `None` on the boundary.
    #[inline]
    pub fn twin(&self, h: HalfEdgeId) -> Option<HalfEdgeId> {
        let t = self.twin[h.index()];
        (t != NONE).then_some(HalfEdgeId(t))
    }

    /// The vertex `h` starts from.
    #[inline]
    pub fn origin(&self, h: HalfEdgeId) -> VertexId {
        VertexId(self.origin[h.index()])
    }

    /// The vertex `h` points to.
    #[inline]
    pub fn dest(&self, h: HalfEdgeId) -> VertexId {
        VertexId(self.origin[h.next().index()])
    }

    /// The face on the left of `h`. Same as [`HalfEdgeId::face`].
    #[inline]
    pub fn face_of(&self, h: HalfEdgeId) -> FaceId {
        h.face()
    }

    /// The edge `h` lies on: the smaller of `h` and its twin.
    #[inline]
    pub fn edge(&self, h: HalfEdgeId) -> EdgeId {
        // On the boundary the twin is `NONE`, larger than any half-edge.
        EdgeId(h.0.min(self.twin[h.index()]))
    }

    /// Origin and destination of the half-edge that names `e`: where the
    /// parameter along the edge is 0 and where it is 1.
    #[inline]
    pub fn edge_vertices(&self, e: EdgeId) -> [VertexId; 2] {
        [self.origin(e.halfedge()), self.dest(e.halfedge())]
    }

    /// All the edges, in increasing order of id.
    pub fn edges(&self) -> impl Iterator<Item = EdgeId> + '_ {
        // The twin of a boundary half-edge is `NONE`, larger than any index.
        (0..self.halfedge_count())
            .filter(|&h| h < self.twin[h as usize])
            .map(EdgeId)
    }

    /// The first half-edge of [`Topology::outgoing`]: for a boundary vertex,
    /// the one that lies on the boundary.
    #[inline]
    pub fn vertex_halfedge(&self, v: VertexId) -> HalfEdgeId {
        HalfEdgeId(self.vertex_halfedge[v.index()])
    }

    /// The half-edges that leave `v`, one per face around it, counter-clockwise
    /// seen from outside. Does not allocate.
    ///
    /// Around an interior vertex the fan is closed and starts anywhere. Around a
    /// boundary vertex it starts from the boundary half-edge and ends in the
    /// face whose *incoming* half-edge is on the boundary: the last edge of the
    /// fan has no outgoing half-edge, so there is one edge more than there are
    /// items. [`Topology::neighbors`] visits every edge.
    #[inline]
    pub fn outgoing(&self, v: VertexId) -> Outgoing<'_> {
        let start = self.vertex_halfedge[v.index()];
        Outgoing {
            twin: &self.twin,
            start,
            current: start,
        }
    }

    /// The vertices joined to `v` by an edge, counter-clockwise, each once.
    /// Does not allocate.
    #[inline]
    pub fn neighbors(&self, v: VertexId) -> Neighbors<'_> {
        Neighbors {
            topology: self,
            fan: self.outgoing(v),
            tail: NONE,
        }
    }

    /// Whether `v` is on the boundary of the surface.
    #[inline]
    pub fn is_boundary_vertex(&self, v: VertexId) -> bool {
        self.twin[self.vertex_halfedge[v.index()] as usize] == NONE
    }

    /// Number of closed loops the boundary is made of; 0 for a closed surface.
    #[inline]
    pub fn boundary_loops(&self) -> u32 {
        self.boundary_loops
    }

    /// `V - E + F`: for a connected surface of genus `g` with `b` boundary loops
    /// it is `2 - 2 g - b`.
    pub fn euler_characteristic(&self) -> i32 {
        let chi =
            i64::from(self.vertex_count) - i64::from(self.edge_count) + i64::from(self.face_count);
        // Three u32 counts: the clamp is out of reach for any real mesh.
        #[allow(clippy::cast_possible_truncation)]
        {
            chi.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
        }
    }

    /// The boundary loops counted from the stored arrays.
    fn counted_boundary_loops(&self) -> u32 {
        let mut seen = Vec::new();
        count_boundary_loops(&self.origin, &self.twin, &self.vertex_halfedge, &mut seen)
    }

    /// Checks every invariant from the stored arrays alone, trusting none of
    /// them: sizes, ranges, faces, twins, one edge per vertex pair, one fan per
    /// vertex, and the cached counts. `O(F log F)`, allocates; meant for tests
    /// and for data read from a file.
    ///
    /// # Errors
    /// The first broken invariant.
    pub fn check_invariants(&self) -> Result<(), InvariantError> {
        let n = self.origin.len();
        let Ok(halfedge_count) = u32::try_from(n) else {
            return Err(InvariantError::ArrayLength);
        };
        if self.face_count.checked_mul(3) != Some(halfedge_count)
            || self.twin.len() != n
            || self.vertex_halfedge.len() != self.vertex_count as usize
        {
            return Err(InvariantError::ArrayLength);
        }

        // Faces.
        for h in 0..halfedge_count {
            if self.origin[h as usize] >= self.vertex_count {
                return Err(InvariantError::VertexOutOfRange {
                    halfedge: HalfEdgeId(h),
                });
            }
        }
        for f in 0..self.face_count {
            let [a, b, c] = self.face_vertices(FaceId(f));
            if a == b || b == c || c == a {
                return Err(InvariantError::DegenerateFace { face: FaceId(f) });
            }
        }

        // Twins.
        for h in 0..halfedge_count {
            let halfedge = HalfEdgeId(h);
            let t = self.twin[h as usize];
            if t == NONE {
                continue;
            }
            if t >= halfedge_count {
                return Err(InvariantError::TwinOutOfRange { halfedge });
            }
            if t == h || self.twin[t as usize] != h {
                return Err(InvariantError::TwinNotInvolution { halfedge });
            }
            let twin = HalfEdgeId(t);
            if self.origin(twin) != self.dest(halfedge) || self.dest(twin) != self.origin(halfedge)
            {
                return Err(InvariantError::TwinEndpoints { halfedge });
            }
        }

        // One edge per vertex pair. A twin shares the pair of its half-edge (just
        // checked), so a group of one is a boundary half-edge, and a group of
        // two must be a pair of twins.
        for group in sorted_by_vertex_pair(&self.origin).chunk_by(|x, y| x.0 == y.0) {
            match *group {
                [] | [_] => {}
                [(_, h0), (_, h1)] => {
                    if self.twin[h0 as usize] == h1 {
                        continue;
                    }
                    let halfedge = HalfEdgeId(h0);
                    return Err(if self.origin[h0 as usize] == self.origin[h1 as usize] {
                        InvariantError::NonManifoldEdge { halfedge }
                    } else {
                        InvariantError::UnmatchedTwin { halfedge }
                    });
                }
                [(_, h0), ..] => {
                    return Err(InvariantError::NonManifoldEdge {
                        halfedge: HalfEdgeId(h0),
                    });
                }
            }
        }

        // Vertices.
        let mut corners = vec![0_u32; self.vertex_count as usize];
        for &v in &self.origin {
            corners[v as usize] += 1;
        }
        for v in 0..self.vertex_count {
            let vertex = VertexId(v);
            let count = corners[v as usize];
            if count == 0 {
                return Err(InvariantError::IsolatedVertex { vertex });
            }
            let start = self.vertex_halfedge[v as usize];
            if start >= halfedge_count || self.origin[start as usize] != v {
                return Err(InvariantError::VertexHalfEdge { vertex });
            }
            if fan_len(&self.twin, start, count) != count {
                return Err(InvariantError::VertexFan { vertex });
            }
        }

        // Cached counts.
        let boundary_halfedges = self.twin.iter().fold(0, |n, &t| n + u32::from(t == NONE));
        let edges = (halfedge_count - boundary_halfedges) / 2 + boundary_halfedges;
        if edges != self.edge_count {
            return Err(InvariantError::EdgeCount {
                stored: self.edge_count,
                counted: edges,
            });
        }
        let loops = self.counted_boundary_loops();
        if loops != self.boundary_loops {
            return Err(InvariantError::BoundaryLoops {
                stored: self.boundary_loops,
                counted: loops,
            });
        }
        Ok(())
    }
}

/// Iterator of [`Topology::outgoing`].
#[derive(Debug, Clone)]
pub struct Outgoing<'a> {
    twin: &'a [u32],
    start: u32,
    /// The half-edge to yield next, [`NONE`] when the fan is over.
    current: u32,
}

impl Iterator for Outgoing<'_> {
    type Item = HalfEdgeId;

    #[inline]
    fn next(&mut self) -> Option<HalfEdgeId> {
        if self.current == NONE {
            return None;
        }
        let h = HalfEdgeId(self.current);
        // See `fan_len` for the step. Past the last face of an open fan the
        // twin is `NONE`, which ends the iteration by itself.
        let across = self.twin[h.prev().index()];
        self.current = if across == self.start { NONE } else { across };
        Some(h)
    }
}

impl std::iter::FusedIterator for Outgoing<'_> {}

/// Iterator of [`Topology::neighbors`].
#[derive(Debug, Clone)]
pub struct Neighbors<'a> {
    topology: &'a Topology,
    fan: Outgoing<'a>,
    /// Incoming boundary half-edge that closes an open fan: its origin is the
    /// one neighbour no outgoing half-edge points to. [`NONE`] otherwise.
    tail: u32,
}

impl Iterator for Neighbors<'_> {
    type Item = VertexId;

    #[inline]
    fn next(&mut self) -> Option<VertexId> {
        if let Some(h) = self.fan.next() {
            let back = h.prev();
            let ends_on_boundary = self.topology.twin[back.index()] == NONE;
            self.tail = if ends_on_boundary { back.0 } else { NONE };
            return Some(self.topology.dest(h));
        }
        if self.tail == NONE {
            return None;
        }
        let v = self.topology.origin(HalfEdgeId(self.tail));
        self.tail = NONE;
        Some(v)
    }
}

impl std::iter::FusedIterator for Neighbors<'_> {}

/// Half-edges paired with the key of their undirected vertex pair, sorted, so
/// that the half-edges of one edge are adjacent; written to `keyed`, whose
/// previous content is dropped. The order is total (the half-edge index
/// breaks ties), hence deterministic.
fn sort_by_vertex_pair(origin: &[u32], keyed: &mut Vec<(u64, u32)>) {
    keyed.clear();
    keyed.extend((0..origin.len() / 3 * 3).map(|h| {
        let a = origin[h];
        let b = origin[if h % 3 == 2 { h - 2 } else { h + 1 }];
        let key = (u64::from(a.min(b)) << 32) | u64::from(a.max(b));
        // At most `u32::MAX` half-edges: checked by both callers.
        #[allow(clippy::cast_possible_truncation)]
        let h = h as u32;
        (key, h)
    }));
    keyed.sort_unstable();
}

/// [`sort_by_vertex_pair`] into a new list.
fn sorted_by_vertex_pair(origin: &[u32]) -> Vec<(u64, u32)> {
    let mut keyed = Vec::new();
    sort_by_vertex_pair(origin, &mut keyed);
    keyed
}

/// The vertex pair `(a, b)`, `a < b`, of a key of [`sort_by_vertex_pair`].
fn unpack_pair(key: u64) -> (VertexId, VertexId) {
    // The two halves of the key are the two u32 indices.
    #[allow(clippy::cast_possible_truncation)]
    let (a, b) = ((key >> 32) as u32, key as u32);
    (VertexId(a), VertexId(b))
}

/// Number of half-edges in the fan that starts at `start` and turns
/// counter-clockwise around its origin, stopping after `limit` steps.
///
/// The step is `h -> twin(prev(h))`: in the face `(v, a, b)` of the outgoing
/// half-edge `v -> a`, `prev` is `b -> v`, and its twin is the outgoing
/// half-edge `v -> b` of the next face. On the outgoing half-edges of a vertex
/// this map is injective and undefined exactly where the incoming half-edge
/// is on the boundary, so its orbits are cycles (closed fans) and chains that
/// start at a boundary half-edge (open fans). A vertex is manifold when one
/// orbit holds all its half-edges: the fan from a boundary half-edge if there is
/// one, from any half-edge otherwise.
fn fan_len(twin: &[u32], start: u32, limit: u32) -> u32 {
    let mut h = start;
    let mut len = 0;
    while len < limit {
        len += 1;
        let Some(&across) = twin.get(HalfEdgeId(h).prev().index()) else {
            break;
        };
        if across == NONE || across == start {
            break;
        }
        h = across;
    }
    len
}

/// Number of cycles of boundary half-edges.
///
/// The boundary half-edge that follows `h` starts from the destination of `h`,
/// and at a manifold vertex it is the vertex's stored half-edge. Never loops
/// forever, whatever the arrays hold: every step marks a new half-edge.
fn count_boundary_loops(
    origin: &[u32],
    twin: &[u32],
    vertex_halfedge: &[u32],
    seen: &mut Vec<bool>,
) -> u32 {
    seen.clear();
    seen.resize(twin.len(), false);
    let mut loops = 0;
    for first in 0..twin.len() {
        if twin[first] != NONE || seen[first] {
            continue;
        }
        loops += 1;
        let mut h = first;
        loop {
            seen[h] = true;
            let next_in_face = if h % 3 == 2 { h - 2 } else { h + 1 };
            let following = origin
                .get(next_in_face)
                .and_then(|&dest| vertex_halfedge.get(dest as usize))
                .map(|&f| f as usize);
            match following {
                Some(f) if f < twin.len() && twin[f] == NONE && !seen[f] => h = f,
                _ => break,
            }
        }
    }
    loops
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two triangles sharing the edge 1-2: a square with one diagonal.
    fn square() -> Topology {
        Topology::from_triangles(4, &[[0, 1, 2], [2, 1, 3]]).expect("valid")
    }

    /// Tetrahedron, outward orientation.
    fn tetrahedron() -> Topology {
        Topology::from_triangles(4, &[[0, 2, 1], [0, 1, 3], [1, 2, 3], [2, 0, 3]]).expect("valid")
    }

    #[test]
    fn empty_topology_is_valid() {
        let topo = Topology::from_triangles(0, &[]).expect("valid");
        assert_eq!(topo.vertex_count(), 0);
        assert_eq!(topo.face_count(), 0);
        assert_eq!(topo.edge_count(), 0);
        assert_eq!(topo.boundary_loops(), 0);
        assert_eq!(topo.euler_characteristic(), 0);
        assert_eq!(topo.edges().count(), 0);
        assert_eq!(topo.check_invariants(), Ok(()));
    }

    #[test]
    fn rebuild_gives_what_from_triangles_gives_and_keeps_its_arrays() {
        let small = [[0, 1, 2], [2, 1, 3]];
        let large = [[0, 2, 1], [0, 1, 3], [1, 2, 3], [2, 0, 3]];
        let mut scratch = TopologyScratch::default();
        let mut topo = Topology::empty();
        assert_eq!(topo, Topology::from_triangles(0, &[]).expect("valid"));
        assert_eq!(topo.rebuild(4, &large, &mut scratch), Ok(()));
        assert_eq!(topo, tetrahedron());
        let arrays = |t: &Topology| {
            (
                (t.origin.as_ptr(), t.origin.capacity()),
                (t.twin.as_ptr(), t.twin.capacity()),
                (t.vertex_halfedge.as_ptr(), t.vertex_halfedge.capacity()),
            )
        };
        let before = arrays(&topo);
        // A smaller surface with a boundary, then the first one again: the
        // same answers as from scratch, in the same arrays.
        assert_eq!(topo.rebuild(4, &small, &mut scratch), Ok(()));
        assert_eq!(topo, square());
        assert_eq!(topo.boundary_loops(), 1);
        assert_eq!(topo.rebuild(4, &large, &mut scratch), Ok(()));
        assert_eq!(topo, tetrahedron());
        assert_eq!(arrays(&topo), before);
    }

    #[test]
    fn rebuild_leaves_an_empty_topology_on_error() {
        let mut scratch = TopologyScratch::default();
        let mut topo = tetrahedron();
        // Vertex 4 is not used.
        assert_eq!(
            topo.rebuild(5, &[[0, 1, 2], [2, 1, 3]], &mut scratch),
            Err(TopologyError::IsolatedVertex {
                vertex: VertexId(4)
            })
        );
        assert_eq!(topo, Topology::empty());
        assert_eq!(topo.check_invariants(), Ok(()));
        // Both faces run along 1 -> 2.
        assert_eq!(
            topo.rebuild(4, &[[0, 1, 2], [1, 2, 3]], &mut scratch),
            Err(TopologyError::InconsistentOrientation {
                a: VertexId(1),
                b: VertexId(2)
            })
        );
        assert_eq!(topo, Topology::empty());
        assert_eq!(
            topo.rebuild(4, &[[0, 1, 2], [2, 1, 3]], &mut scratch),
            Ok(())
        );
        assert_eq!(topo, square());
    }

    #[test]
    fn single_triangle() {
        let topo = Topology::from_triangles(3, &[[0, 1, 2]]).expect("valid");
        assert_eq!(topo.edge_count(), 3);
        assert_eq!(topo.boundary_loops(), 1);
        assert_eq!(topo.euler_characteristic(), 1);
        for v in 0..3 {
            let v = VertexId(v);
            assert!(topo.is_boundary_vertex(v));
            assert_eq!(topo.outgoing(v).count(), 1);
            assert_eq!(topo.neighbors(v).count(), 2);
        }
        assert_eq!(topo.check_invariants(), Ok(()));
    }

    #[test]
    fn square_connectivity() {
        let topo = square();
        assert_eq!(topo.indices(), &[0, 1, 2, 2, 1, 3]);
        assert_eq!(topo.triangles(), &[[0, 1, 2], [2, 1, 3]]);
        assert_eq!(topo.edge_count(), 5);
        assert_eq!(topo.boundary_loops(), 1);
        assert_eq!(topo.euler_characteristic(), 1);

        // The diagonal: half-edge 1 (1 -> 2) and half-edge 3 (2 -> 1).
        let diagonal = topo.halfedge(FaceId(0), 1);
        assert_eq!(topo.origin(diagonal), VertexId(1));
        assert_eq!(topo.dest(diagonal), VertexId(2));
        assert_eq!(topo.twin(diagonal), Some(HalfEdgeId(3)));
        assert_eq!(topo.twin(HalfEdgeId(3)), Some(diagonal));
        assert_eq!(topo.edge(diagonal), EdgeId(1));
        assert_eq!(topo.edge(HalfEdgeId(3)), EdgeId(1));
        assert_eq!(topo.edge_vertices(EdgeId(1)), [VertexId(1), VertexId(2)]);
        assert_eq!(topo.twin(HalfEdgeId(0)), None);
        assert_eq!(topo.edge(HalfEdgeId(5)), EdgeId(5));
        assert_eq!(
            topo.edges().collect::<Vec<_>>(),
            [0, 1, 2, 4, 5].map(EdgeId)
        );

        // Vertex 1 sees face 0 then face 1 counter-clockwise, and its three
        // neighbours in the same sense: 2, 3... starting from the boundary.
        let fan: Vec<_> = topo.outgoing(VertexId(1)).collect();
        assert_eq!(fan, [HalfEdgeId(4), HalfEdgeId(1)]);
        let around: Vec<_> = topo.neighbors(VertexId(1)).collect();
        assert_eq!(around, [VertexId(3), VertexId(2), VertexId(0)]);
        assert_eq!(topo.corner_of(FaceId(1), VertexId(3)), Some(2));
        assert_eq!(topo.corner_of(FaceId(1), VertexId(0)), None);
    }

    #[test]
    fn tetrahedron_is_a_sphere() {
        let topo = tetrahedron();
        assert_eq!(topo.edge_count(), 6);
        assert_eq!(topo.boundary_loops(), 0);
        assert_eq!(topo.euler_characteristic(), 2);
        for v in 0..4 {
            assert!(!topo.is_boundary_vertex(VertexId(v)));
            assert_eq!(topo.outgoing(VertexId(v)).count(), 3);
            assert_eq!(topo.neighbors(VertexId(v)).count(), 3);
        }
    }

    #[test]
    fn halfedge_takes_the_corner_modulo_three() {
        let topo = square();
        assert_eq!(topo.halfedge(FaceId(1), 2), HalfEdgeId(5));
        assert_eq!(topo.halfedge(FaceId(1), 5), HalfEdgeId(5));
    }

    #[test]
    fn face_positions_never_panics() {
        let topo = square();
        let pos = [Vec3A::ZERO, Vec3A::X, Vec3A::Y, Vec3A::ONE];
        assert_eq!(
            topo.face_positions(FaceId(1), &pos),
            Some([Vec3A::Y, Vec3A::X, Vec3A::ONE])
        );
        assert_eq!(topo.face_positions(FaceId(2), &pos), None);
        assert_eq!(topo.face_positions(FaceId(u32::MAX), &pos), None);
        assert_eq!(topo.face_positions(FaceId(1), &pos[..3]), None);
    }

    // ---- check_invariants on corrupted arrays ----

    #[test]
    fn check_finds_wrong_lengths() {
        let mut topo = square();
        topo.twin.pop();
        assert_eq!(topo.check_invariants(), Err(InvariantError::ArrayLength));

        let mut topo = square();
        topo.vertex_halfedge.push(0);
        assert_eq!(topo.check_invariants(), Err(InvariantError::ArrayLength));

        let mut topo = square();
        topo.face_count = 3;
        assert_eq!(topo.check_invariants(), Err(InvariantError::ArrayLength));
    }

    #[test]
    fn check_finds_bad_faces() {
        let mut topo = square();
        topo.origin[4] = 9;
        assert_eq!(
            topo.check_invariants(),
            Err(InvariantError::VertexOutOfRange {
                halfedge: HalfEdgeId(4)
            })
        );

        let mut topo = square();
        topo.origin[5] = 2;
        assert_eq!(
            topo.check_invariants(),
            Err(InvariantError::DegenerateFace { face: FaceId(1) })
        );
    }

    #[test]
    fn check_finds_bad_twins() {
        let mut topo = square();
        topo.twin[0] = 77;
        assert_eq!(
            topo.check_invariants(),
            Err(InvariantError::TwinOutOfRange {
                halfedge: HalfEdgeId(0)
            })
        );

        // One-sided twin.
        let mut topo = square();
        topo.twin[0] = 3;
        assert_eq!(
            topo.check_invariants(),
            Err(InvariantError::TwinNotInvolution {
                halfedge: HalfEdgeId(0)
            })
        );

        // Its own twin.
        let mut topo = square();
        topo.twin[0] = 0;
        assert_eq!(
            topo.check_invariants(),
            Err(InvariantError::TwinNotInvolution {
                halfedge: HalfEdgeId(0)
            })
        );

        // Mutual, but between different edges.
        let mut topo = square();
        topo.twin[0] = 5;
        topo.twin[5] = 0;
        assert_eq!(
            topo.check_invariants(),
            Err(InvariantError::TwinEndpoints {
                halfedge: HalfEdgeId(0)
            })
        );
    }

    #[test]
    fn check_finds_unmatched_twins() {
        let mut topo = square();
        topo.twin[1] = NONE;
        topo.twin[3] = NONE;
        assert_eq!(
            topo.check_invariants(),
            Err(InvariantError::UnmatchedTwin {
                halfedge: HalfEdgeId(1)
            })
        );
    }

    #[test]
    fn check_finds_edges_with_two_faces_on_one_side() {
        // Second face flipped by hand: both faces traverse 1 -> 2.
        let mut topo = square();
        topo.origin[3] = 1;
        topo.origin[4] = 2;
        topo.twin[1] = NONE;
        topo.twin[3] = NONE;
        assert_eq!(
            topo.check_invariants(),
            Err(InvariantError::NonManifoldEdge {
                halfedge: HalfEdgeId(1)
            })
        );
    }

    #[test]
    fn check_finds_bad_vertex_half_edges() {
        let mut topo = square();
        topo.vertex_halfedge[0] = 1;
        assert_eq!(
            topo.check_invariants(),
            Err(InvariantError::VertexHalfEdge {
                vertex: VertexId(0)
            })
        );

        let mut topo = square();
        topo.vertex_halfedge[0] = 600;
        assert_eq!(
            topo.check_invariants(),
            Err(InvariantError::VertexHalfEdge {
                vertex: VertexId(0)
            })
        );

        // Vertex 1 is on the boundary; half-edge 1 leaves it but is interior,
        // so the fan from there misses face 1.
        let mut topo = square();
        assert_eq!(topo.vertex_halfedge[1], 4);
        topo.vertex_halfedge[1] = 1;
        assert_eq!(
            topo.check_invariants(),
            Err(InvariantError::VertexFan {
                vertex: VertexId(1)
            })
        );
    }

    #[test]
    fn check_finds_isolated_vertices() {
        let mut topo = square();
        topo.vertex_count = 5;
        topo.vertex_halfedge.push(0);
        assert_eq!(
            topo.check_invariants(),
            Err(InvariantError::IsolatedVertex {
                vertex: VertexId(4)
            })
        );
    }

    #[test]
    fn check_finds_wrong_cached_counts() {
        let mut topo = tetrahedron();
        topo.edge_count = 7;
        assert_eq!(
            topo.check_invariants(),
            Err(InvariantError::EdgeCount {
                stored: 7,
                counted: 6
            })
        );

        let mut topo = square();
        topo.boundary_loops = 0;
        assert_eq!(
            topo.check_invariants(),
            Err(InvariantError::BoundaryLoops {
                stored: 0,
                counted: 1
            })
        );
    }
}
