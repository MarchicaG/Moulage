//! Cut mesh: triangulation per face, topology and regions (D30, steps 2 and 3).
//!
//! [`cut`] turns an [`Overlay`] into a [`CutMesh`]: the same surface as the
//! body, refined so that every arc of the overlay is a chain of edges, with
//! the faces grouped into the **regions** the curves separate.
//!
//! # Vertices
//!
//! The vertices of the body come first and keep their index. After them comes
//! one vertex per node of the overlay that is not on a vertex of the body, in
//! the order of the nodes. Nothing else is ever added: the triangulation has
//! no Steiner points.
//!
//! # Faces
//!
//! A face of the body is **split** when a curve runs inside it or a node lies
//! on one of its edges; the others are copied. An edge with nodes is split at
//! each of them in *both* its faces, also in the one no curve enters, so the
//! result has no T-junction and is the same manifold as the body. The
//! children of a face follow each other, faces in the order of the body:
//! [`CutMesh::children`].
//!
//! A split face is triangulated in its own barycentric frame, on the exact
//! coordinates of [`Overlay::node_uv`]:
//!
//! - **fixed schemes**, without `spade`: one node on one side (two
//!   triangles), and the common case of one arc between two nodes on two
//!   sides (three triangles; the quadrilateral is split along its Delaunay
//!   diagonal, found without a determinant: `delaunay_diagonal`);
//! - everything else: the constrained Delaunay triangulation of `spade`
//!   (Chew 1989, as an incremental insertion followed by edge flips) over the
//!   three corners, the nodes on the sides and the nodes inside, with the
//!   arcs as constraints. `spade` uses the same exact predicates as the
//!   overlay (Shewchuk 1997), so the points of a side are collinear for it
//!   too and the hull is the triangle.
//!
//! The Delaunay criterion is applied in the frame of the face, not in space:
//! the connectivity of the cut does not depend on the size of the body.
//!
//! **Both paths give the same triangles.** A fixed scheme is the constrained
//! Delaunay triangulation of its face, worked out by hand, and where that
//! triangulation is not unique (four points of the quadrilateral on one
//! circle) the face is left to `spade`. So the children of a face depend on
//! its points and arcs, not on the path that made them. And an arc that
//! crosses a face from side to side hides each of its two sides from the
//! other: in a constrained Delaunay triangulation a triangle answers only to
//! the points it can see (Chew 1989), so the triangles on one side of the
//! arc do not change when something happens on the other side, as long as
//! no four of their points are on one circle. A piece keeps the triangles of
//! its boundary faces when a line is drawn in the piece next to it (D34).
//!
//! What comes out of either path is checked before it is used (every child
//! is counter-clockwise by [`orient2d`], and there are `2 i + b - 2` of them
//! for `b` points on the boundary and `i` inside) and written in a canonical
//! order (each triangle from its smallest local point, triangles sorted), so
//! the result does not depend on the order `spade` lists its faces in.
//!
//! # Cut edges and arcs
//!
//! An edge of the cut mesh that lies on a curve is a **cut edge**. Edges on
//! the boundary of an open surface never are: nothing is on their other side.
//! Cut edges are chained into **arcs** ([`CutArc`]), each a stretch of one
//! curve between two junctions, in the direction of the curve. A chain ends
//! where the curve does, at a vertex where another cut edge arrives, where
//! the curve changes, and on the boundary of the surface.
//!
//! **Curves that run together.** Where several curves share a stretch (two
//! lines from one node that part at a vertex further on: the overlay's
//! "curves that run together") the stretch is cut once. Its cut edges and
//! its arc belong to the curve with the smallest key, in the direction of
//! that curve; the others are the **sharers** of the arc
//! ([`CutMesh::arc_sharers`]), each with the way it runs along it. An arc
//! has the same sharers on all its edges: a chain also ends where a curve
//! joins or leaves. The two sides of a shared arc are the two half-edges of
//! the same edges, as for any arc: the pieces beside it have the same
//! boundary there, whichever of the curves one asks about.
//!
//! **Tails** (D31). A chain with an end in the open (a vertex no other cut
//! edge reaches, not on the boundary of the surface) that measures less than
//! [`TAIL_MIN_MM`] is `ignored`: a line drawn a little past a crossing. Tails
//! are dropped in rounds: every round measures all the dangling chains of the
//! cut graph that is left and drops the short ones together, until a round
//! drops nothing. The arcs that are not ignored are chained as if the ignored
//! ones were not there. A dangling chain never separates two regions, so the
//! regions do not depend on this; the pieces do (a dangling chain that stays
//! is an internal cut, D34).
//!
//! # Regions
//!
//! Faces joined through edges that are not cut edges are one region. Regions
//! are numbered in the order of their smallest face.
//!
//! # Determinism
//!
//! The mesh is a function of the topology, the overlay and, through the
//! tails only, of the positions: no hashing, every list in a declared order.

// Exact comparisons of coordinates are the point of this module.
#![allow(clippy::float_cmp)]

use std::ops::Range;

use glam::{DVec2, DVec3, Vec3A};
use mou_math::orient2d;
use spade::handles::FixedVertexHandle;
use spade::{ConstrainedDelaunayTriangulation, Point2, Triangulation, validate_coordinate};

use super::{CutWorkspace, Overlay, OverlayArc};
use crate::ids::{FaceId, HalfEdgeId, VertexId};
use crate::path::PathPoint;
use crate::surface_point::SurfacePoint;
use crate::topology::{Topology, TopologyError, TopologyScratch};

/// "No value" in the `u32` tables.
const NONE: u32 = u32::MAX;

/// A node that will be a point inside the face being split, before it has
/// its local index.
const PENDING: u32 = u32::MAX - 1;

/// Length, mm, under which a stretch of curve that ends in the open is
/// ignored (D31). From here up it is an internal cut.
pub const TAIL_MIN_MM: f64 = 10.0;

/// How far along its arc, mm, the turn of a line at a node is measured
/// from ([`CutMesh::arc_node`]): the two directions are those of the chords
/// to the points of the arc this far before and after the node. Long
/// enough for the slivers the cut makes beside other lines (edges down to a
/// micron) not to count, short enough for a geodesic on a body to be
/// straight (at a radius of 30 mm a chord of 5 mm turns by under 5°).
pub const NODE_REACH_MM: f64 = 5.0;

/// The turn stored for a vertex that is not a node: no angle is negative.
/// (Not a NaN: two cuts that are the same must compare equal.)
const NOT_A_NODE: f32 = -1.0;

/// The corners of a face in its own frame.
const CORNER_UV: [DVec2; 3] = [
    DVec2::new(0.0, 0.0),
    DVec2::new(1.0, 0.0),
    DVec2::new(0.0, 1.0),
];

// ---------------------------------------------------------------------------
// Public types
// ---------------------------------------------------------------------------

/// Why the cut could not be made. The [`CutMesh`] is then left empty.
///
/// None of these can come out of an [`Overlay`] of the same topology (its
/// guarantee on the arcs of a face is what the triangulation needs); they
/// exist so that nothing here can panic.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum CutError {
    /// The overlay was not computed on this topology, or there are fewer
    /// positions than vertices.
    #[error("the overlay or the positions do not belong to this topology")]
    Mismatch,
    /// An arc of the curve with key `curve` could not be made an edge of
    /// the triangulation of `face`. The caller treats the curve as
    /// [`CurveDefect::Unsplittable`](super::CurveDefect::Unsplittable) and
    /// cuts again without it.
    #[error("face {face} cannot be triangulated along the curve with key {curve}")]
    Unsplittable { curve: u32, face: FaceId },
    /// The triangulation of `face` failed for a reason no single curve
    /// answers for.
    #[error("face {face} cannot be triangulated")]
    Face { face: FaceId },
    /// The refined triangles are not an oriented manifold.
    #[error("the cut mesh is not a manifold: {0}")]
    Topology(#[from] TopologyError),
    /// The refined mesh is a manifold, but not the surface of the body.
    #[error("the cut mesh is not the surface it was cut from")]
    NotSameSurface,
}

/// A stretch of one curve between two junctions: a chain of cut edges.
#[derive(Debug, Clone, PartialEq)]
pub struct CutArc {
    /// Key of the curve ([`CutCurve::key`](super::CutCurve::key)). Where
    /// several curves run together, the smallest of their keys; the others
    /// are in [`CutMesh::arc_sharers`].
    pub curve: u32,
    /// The edges of the chain: a range of [`CutMesh::arc_halfedges`], in the
    /// direction of the curve.
    pub edges: Range<u32>,
    /// The regions on the left and on the right of the chain, walking along
    /// the curve and seen from outside. Equal for a chain that separates
    /// nothing (a tail, an internal cut).
    pub sides: [u32; 2],
    /// Length on the body the cut was made on, mm.
    pub length_mm: f64,
    /// A tail shorter than [`TAIL_MIN_MM`]: it is drawn, but it does not cut.
    pub ignored: bool,
}

/// Where a half-edge stands on the cut: see [`CutMesh::arc_at`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ArcSide {
    /// Index into [`CutMesh::arcs`].
    pub arc: u32,
    /// Index of the edge into [`CutMesh::arc_halfedges`].
    pub edge: u32,
    /// Whether the half-edge runs in the direction of the curve; its face is
    /// then on the left of the curve.
    pub forward: bool,
}

/// A curve that runs along an arc of another curve, one with a smaller key:
/// see [`CutMesh::arc_sharers`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ArcSharer {
    /// Key of the curve.
    pub curve: u32,
    /// Whether it runs along the arc the way the arc does.
    pub forward: bool,
}

/// How the faces were split in the last cut.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CutStats {
    /// Faces split by a fixed scheme.
    pub fixed_faces: u32,
    /// Faces split by the constrained Delaunay triangulation.
    pub delaunay_faces: u32,
    /// Rounds of the search for tails.
    pub tail_rounds: u32,
}

/// The body cut along the curves. See the [module docs](self).
///
/// Reused from one call of [`cut`] to the next: once it has grown to the size
/// of the cut it does not allocate.
#[derive(Debug, Clone, PartialEq)]
pub struct CutMesh {
    /// The surface of the body, refined.
    pub topo: Topology,
    /// Per vertex, where it is on the body. The first are the vertices of
    /// the body in their order (`PathPoint::Vertex`); for a vertex at a
    /// crossing the point is the `f32` rounding of the exact place
    /// ([`Overlay::node_points`]).
    pub origin: Vec<PathPoint>,
    /// Per face, the face of the body it is a part of. Zones and anything
    /// else known per face of the body are inherited through it.
    pub parent: Vec<FaceId>,
    /// Per face, its region.
    pub region: Vec<u32>,
    pub region_count: u32,
    /// The arcs: curve after curve in increasing key, and along each curve.
    pub arcs: Vec<CutArc>,
    /// The cut edges, arc after arc: for each, the half-edge that runs in
    /// the direction of the curve.
    pub arc_halfedges: Vec<HalfEdgeId>,

    /// Vertices of the body the mesh was cut from.
    base_vertices: u32,
    /// Per face of the body, its first child; one entry more than faces.
    face_first: Vec<u32>,
    /// The faces of the body that were split, increasing, and for each where
    /// the corners of its children start in `child_uv` (one entry more).
    split_faces: Vec<u32>,
    split_first: Vec<u32>,
    /// Corners of the children of the split faces, in the frame of their
    /// parent.
    child_uv: Vec<[DVec2; 3]>,
    /// Per half-edge: index of its edge into `arc_halfedges`, or [`NONE`].
    edge_slot: Vec<u32>,
    /// Per entry of `arc_halfedges`, its arc.
    slot_arc: Vec<u32>,
    /// Faces by region: where each region starts in `region_faces` (one
    /// entry more than regions).
    region_first: Vec<u32>,
    region_faces: Vec<FaceId>,
    /// Sharers by arc: where those of each arc start in `sharers` (one entry
    /// more than arcs).
    sharer_first: Vec<u32>,
    sharers: Vec<ArcSharer>,
    /// Per entry of `arc_halfedges`: [`NOT_A_NODE`], or the turn of the
    /// line, in degrees, at the vertex the edge starts from, where that
    /// vertex is a node of the line of the arc strictly inside the arc.
    node_turn: Vec<f32>,
    /// Per arc, whether the cut was told the nodes of its curve.
    nodes_known: Vec<bool>,
}

impl Default for CutMesh {
    fn default() -> Self {
        Self {
            topo: Topology::empty(),
            origin: Vec::new(),
            parent: Vec::new(),
            region: Vec::new(),
            region_count: 0,
            arcs: Vec::new(),
            arc_halfedges: Vec::new(),
            base_vertices: 0,
            face_first: Vec::new(),
            split_faces: Vec::new(),
            split_first: Vec::new(),
            child_uv: Vec::new(),
            edge_slot: Vec::new(),
            slot_arc: Vec::new(),
            region_first: Vec::new(),
            region_faces: Vec::new(),
            sharer_first: Vec::new(),
            sharers: Vec::new(),
            node_turn: Vec::new(),
            nodes_known: Vec::new(),
        }
    }
}

impl CutMesh {
    /// An empty mesh.
    pub fn new() -> Self {
        Self::default()
    }

    /// Number of vertices of the body the mesh was cut from: the vertices
    /// below this index are those of the body.
    pub fn base_vertex_count(&self) -> u32 {
        self.base_vertices
    }

    /// The faces `face` of the body was split into (one, itself, if it was
    /// not split): a range of face indices. Empty if the face is not of the
    /// body. `O(1)`.
    pub fn children(&self, face: FaceId) -> Range<u32> {
        match self
            .face_first
            .get(face.index()..face.index().saturating_add(2))
        {
            Some(&[first, end]) => first..end,
            _ => 0..0,
        }
    }

    /// The face of the cut mesh that contains `p`, a point of the body;
    /// `None` if `p` is not on a face of the body or is not finite.
    ///
    /// Exact where it matters: `p` is located with [`orient2d`] on the very
    /// coordinates the face was split at, so a point is never in a face it
    /// is strictly outside of. A point exactly on an edge between two
    /// children goes to the one with the smaller index. Cost: linear in the
    /// number of children of the face.
    pub fn face_at(&self, p: SurfacePoint) -> Option<FaceId> {
        let children = self.children(p.face);
        if children.is_empty() {
            return None;
        }
        let Ok(slot) = self.split_faces.binary_search(&p.face.0) else {
            return Some(FaceId(children.start));
        };
        let q = DVec2::new(f64::from(p.uv[0]), f64::from(p.uv[1]));
        if !q.is_finite() {
            return None;
        }
        let first = self.split_first[slot] as usize;
        let corners = &self.child_uv[first..self.split_first[slot + 1] as usize];
        let inside = |&[a, b, c]: &[DVec2; 3]| {
            orient2d(a, b, q) >= 0.0 && orient2d(b, c, q) >= 0.0 && orient2d(c, a, q) >= 0.0
        };
        if let Some(child) = corners.iter().position(inside) {
            return Some(FaceId(children.start + to_u32(child)));
        }
        // In no child: `p` is outside its face by a rounding (a canonical
        // point of the side opposite to the first corner can be). The child
        // it is least outside of: the one whose smallest barycentric
        // coordinate of `q` is largest.
        let depth = |&[a, b, c]: &[DVec2; 3]| {
            let area = orient2d(a, b, c);
            orient2d(a, b, q)
                .min(orient2d(b, c, q))
                .min(orient2d(c, a, q))
                / area
        };
        let mut best = 0;
        let mut best_depth = f64::NEG_INFINITY;
        for (child, corners) in corners.iter().enumerate() {
            let d = depth(corners);
            if d > best_depth {
                best = child;
                best_depth = d;
            }
        }
        Some(FaceId(children.start + to_u32(best)))
    }

    /// The region that contains `p`: the piece of a seed, the zone under the
    /// pointer. See [`CutMesh::face_at`]; a point exactly on a cut edge
    /// belongs to one of the two regions beside it.
    pub fn region_at(&self, p: SurfacePoint) -> Option<u32> {
        let face = self.face_at(p)?;
        self.region.get(face.index()).copied()
    }

    /// The faces of `region`, increasing: the children of a face of the body
    /// follow each other, faces in the order of the body. Empty if there is
    /// no such region. `O(1)`.
    pub fn region_faces(&self, region: u32) -> &[FaceId] {
        let r = region as usize;
        match self.region_first.get(r..r.saturating_add(2)) {
            Some(&[first, end]) => &self.region_faces[first as usize..end as usize],
            _ => &[],
        }
    }

    /// The arc the edge of `h` is on and which way `h` runs along it; `None`
    /// if the edge is not a cut edge (or `h` is not a half-edge of the
    /// mesh). The two half-edges of a cut edge give the same arc, one
    /// forward and one not. `O(1)`.
    pub fn arc_at(&self, h: HalfEdgeId) -> Option<ArcSide> {
        let edge = *self.edge_slot.get(h.index())?;
        if edge == NONE {
            return None;
        }
        Some(ArcSide {
            arc: self.slot_arc[edge as usize],
            edge,
            forward: self.arc_halfedges[edge as usize] == h,
        })
    }

    /// Whether the edge of `h` separates the surface: it is on an arc that
    /// is not ignored. The fan around a vertex is divided into sectors at
    /// these edges (D34).
    pub fn is_cut(&self, h: HalfEdgeId) -> bool {
        self.arc_at(h)
            .is_some_and(|side| !self.arcs[side.arc as usize].ignored)
    }

    /// The edges of arc `arc`, in the direction of its curve: for each, the
    /// half-edge that runs that way (the region on its face is `sides[0]`).
    /// Empty if there is no such arc.
    pub fn arc_edges(&self, arc: u32) -> &[HalfEdgeId] {
        match self.arcs.get(arc as usize) {
            Some(arc) => &self.arc_halfedges[arc.edges.start as usize..arc.edges.end as usize],
            None => &[],
        }
    }

    /// Whether the cut was told which points of the curve of arc `arc` are
    /// the nodes of its line ([`overlay_with_nodes`](super::overlay_with_nodes)).
    /// False if there is no such arc.
    pub fn arc_nodes_known(&self, arc: u32) -> bool {
        self.nodes_known.get(arc as usize).copied().unwrap_or(false)
    }

    /// For the cut edge `edge` (an index into [`CutMesh::arc_halfedges`],
    /// as in [`ArcSide::edge`]): if the vertex it starts from, in the
    /// direction of the curve, is a **node** of the line of its arc and is
    /// strictly inside the arc, the angle the line turns by there, in
    /// degrees: 0 where it goes straight on, 180 where it comes back on
    /// itself. `None` for any other vertex, for the first vertex of an arc
    /// and when the nodes of the curve are not known
    /// ([`CutMesh::arc_nodes_known`]).
    ///
    /// The turn is measured on the body the cut was made on, between the
    /// two points of the arc [`NODE_REACH_MM`] before and after the node
    /// along it (or the nearest node, or the end of the arc, if that comes
    /// first): the cut edges themselves can be a micron long. It is the
    /// same number from the two sides of the arc. The nodes of the curves
    /// that only *share* the arc are not marked.
    pub fn arc_node(&self, edge: u32) -> Option<f32> {
        self.node_turn
            .get(edge as usize)
            .copied()
            .filter(|&turn| turn >= 0.0)
    }

    /// The other curves that run along arc `arc`, in increasing key: empty
    /// for an arc of one curve alone (nearly all of them), and if there is
    /// no such arc. The arc itself is of the curve with the smallest key
    /// ([`CutArc::curve`]); every edge of the arc has the same sharers.
    ///
    /// A seam or a boundary that follows the arc follows all these curves
    /// at once: there is one chain of edges, with one length.
    pub fn arc_sharers(&self, arc: u32) -> &[ArcSharer] {
        let a = arc as usize;
        match self.sharer_first.get(a..a.saturating_add(2)) {
            Some(&[first, end]) => &self.sharers[first as usize..end as usize],
            _ => &[],
        }
    }

    /// Writes the position of every vertex into `out` (cleared first), for
    /// the body with vertex positions `pos`: any size of the body the mesh
    /// was cut from, not only the one of the cut.
    ///
    /// Does not allocate once `out` has the capacity. Never panics: with
    /// positions that are too few the vertices that need them are NaN.
    pub fn positions(&self, base: &Topology, pos: &[Vec3A], out: &mut Vec<Vec3A>) {
        out.clear();
        let own = (self.base_vertices as usize).min(self.origin.len());
        let copied = if pos.len() >= own { own } else { 0 };
        out.extend_from_slice(&pos[..copied]);
        out.extend(self.origin[copied..].iter().map(|p| p.position(base, pos)));
    }

    /// Empties the mesh, keeping its buffers.
    fn clear(&mut self) {
        // An empty triangle list is always a topology.
        let _ = self.topo.rebuild(0, &[], &mut TopologyScratch::default());
        self.origin.clear();
        self.parent.clear();
        self.region.clear();
        self.region_count = 0;
        self.arcs.clear();
        self.arc_halfedges.clear();
        self.base_vertices = 0;
        self.face_first.clear();
        self.split_faces.clear();
        self.split_first.clear();
        self.child_uv.clear();
        self.edge_slot.clear();
        self.slot_arc.clear();
        self.region_first.clear();
        self.region_faces.clear();
        self.sharer_first.clear();
        self.sharers.clear();
        self.node_turn.clear();
        self.nodes_known.clear();
    }
}

// ---------------------------------------------------------------------------
// Entry point
// ---------------------------------------------------------------------------

/// Cuts the body `base` along the arcs of `overlay`: the result, in `out`,
/// is the refined mesh with its cut edges, arcs and regions. See the
/// [module docs](self).
///
/// `pos` are the positions of the body at the size it is cut at. They decide
/// only which tails are short enough to be ignored and the lengths of the
/// arcs: faces, vertices and regions are the same at every size.
///
/// Never panics. Does not allocate once `ws` and `out` have grown to the
/// size of the cut, but for what `spade` allocates in the faces that need it
/// (see `docs/DECISIONS.md`, M2-T05).
///
/// Cost: linear in the faces of the body (they are copied), plus one sort of
/// the half-edges for the topology.
///
/// # Errors
/// See [`CutError`]; `out` is then empty.
pub fn cut(
    base: &Topology,
    pos: &[Vec3A],
    overlay: &Overlay,
    ws: &mut CutWorkspace,
    out: &mut CutMesh,
) -> Result<(), CutError> {
    let _span = tracing::trace_span!("cut_mesh").entered();
    let result = ws.mesh.build(base, pos, overlay, out);
    if result.is_err() {
        out.clear();
    }
    result
}

/// Counts of vertices, faces and edges are far below 2³²; one that is not
/// saturates instead of wrapping (and the topology then refuses the mesh).
#[inline]
fn to_u32(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

// ---------------------------------------------------------------------------
// Workspace
// ---------------------------------------------------------------------------

/// How the nodes of the overlay become vertices.
#[derive(Debug, Clone, Copy)]
struct Layout {
    /// Vertices of the body.
    base_vertices: u32,
    /// Nodes that are vertices of the body: the first of the overlay.
    vertex_nodes: u32,
    /// All the nodes.
    nodes: u32,
}

impl Layout {
    /// Checks that `overlay` can be one of `base` and that there is a
    /// position per vertex, so that nothing below indexes out of range.
    fn check(base: &Topology, pos: &[Vec3A], overlay: &Overlay) -> Result<Self, CutError> {
        let points = overlay.node_points();
        let base_vertices = base.vertex_count();
        if pos.len() < base_vertices as usize {
            return Err(CutError::Mismatch);
        }
        let vertex_nodes = points.partition_point(|p| matches!(p, PathPoint::Vertex(_)));
        let total = (base_vertices as usize)
            .checked_add(points.len() - vertex_nodes)
            .and_then(|n| u32::try_from(n).ok());
        if total.is_none() {
            return Err(CutError::Mismatch);
        }
        let on_base = |p: &PathPoint| match *p {
            PathPoint::Vertex(_) => false,
            PathPoint::Edge { edge, .. } => {
                edge.0 < base.halfedge_count() && base.edge(edge.halfedge()) == edge
            }
            PathPoint::Face(p) => p.face.0 < base.face_count(),
        };
        let vertices_ok = points[..vertex_nodes]
            .iter()
            .all(|p| matches!(*p, PathPoint::Vertex(v) if v.0 < base_vertices));
        if !vertices_ok || !points[vertex_nodes..].iter().all(on_base) {
            return Err(CutError::Mismatch);
        }
        let faces_ok = overlay.faces().iter().all(|f| f.0 < base.face_count());
        let edges_ok = overlay
            .edges()
            .iter()
            .all(|e| e.0 < base.halfedge_count() && base.edge(e.halfedge()) == *e);
        if !faces_ok || !edges_ok {
            return Err(CutError::Mismatch);
        }
        Ok(Self {
            base_vertices,
            vertex_nodes: to_u32(vertex_nodes),
            nodes: to_u32(points.len()),
        })
    }

    /// The vertex of the cut mesh at `node`.
    fn vertex(&self, points: &[PathPoint], node: u32) -> Option<u32> {
        if node >= self.nodes {
            None
        } else if node < self.vertex_nodes {
            match points[node as usize] {
                PathPoint::Vertex(v) => Some(v.0),
                _ => None,
            }
        } else {
            Some(self.base_vertices + (node - self.vertex_nodes))
        }
    }
}

/// The face being split: its points, in local numbering, and its arcs.
///
/// Local points: the boundary of the face counter-clockwise from corner 0
/// (corner, the nodes of the side that leaves it, next corner...), then the
/// nodes inside the face in increasing node index.
#[derive(Debug, Default)]
struct Local {
    /// Per local point: vertex of the cut mesh, coordinates in the face, and
    /// node of the overlay ([`NONE`] for a corner).
    vertex: Vec<u32>,
    uv: Vec<DVec2>,
    node: Vec<u32>,
    /// Local index of the three corners.
    corner: [u32; 3],
    /// Number of points on the boundary.
    boundary: u32,
    /// Nodes inside the face.
    interior: Vec<u32>,
    /// The arcs, as pairs of local points, and their curves.
    arcs: Vec<[u32; 2]>,
    arc_curve: Vec<u32>,
    /// The children, as triples of local points.
    tris: Vec<[u32; 3]>,
    /// `spade` handle of each local point, and local point of each handle.
    handles: Vec<FixedVertexHandle>,
    point_of_handle: Vec<u32>,
}

/// A cut edge while the arcs are being chained.
#[derive(Debug, Clone, Copy)]
struct Mark {
    /// The half-edge in the direction of the curve.
    h: u32,
    curve: u32,
    segment: u32,
    /// Rank along the curve among the pieces of one segment.
    seq: u32,
}

/// A curve that rides on a cut edge of an older curve.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Rider {
    /// The cut edge.
    mark: u32,
    curve: u32,
    /// Whether it runs the way the cut edge does.
    forward: bool,
}

/// The buffers of the cut mesh inside a [`CutWorkspace`].
#[derive(Debug, Default)]
pub(crate) struct Scratch {
    /// Faces of the body to split, increasing.
    touched: Vec<u32>,
    /// The triangles of the cut mesh.
    tris: Vec<[u32; 3]>,
    topology: TopologyScratch,
    /// Per node of the overlay: its local point in the face being split.
    /// All [`NONE`] between two faces.
    local_of_node: Vec<u32>,
    local: Local,
    cdt: ConstrainedDelaunayTriangulation<Point2<f64>>,
    /// The cut edges, in the order of the arcs of the overlay.
    marks: Vec<Mark>,
    /// The curves that ride on cut edges, sorted by cut edge and key, and
    /// where those of each cut edge start (one entry more than cut edges).
    riders: Vec<Rider>,
    rider_first: Vec<u32>,
    /// Per cut edge: dropped as part of a short tail.
    ignored: Vec<bool>,
    /// Per cut edge: its arc.
    arc_of_mark: Vec<u32>,
    /// Cut edges sorted along the curves.
    order: Vec<u32>,
    /// Cut edges of the tail being walked, and of the tails to drop at the
    /// end of the round.
    walk: Vec<u32>,
    pending: Vec<u32>,
    /// Faces to visit while a region is filled.
    stack: Vec<u32>,
    /// The vertices of the arc whose nodes are being marked, and how far
    /// along the arc each is, mm.
    chain_at: Vec<DVec3>,
    chain_along: Vec<f64>,
    stats: CutStats,
    /// Tests only: no fixed scheme, every split face goes to `spade`.
    pub(crate) delaunay_only: bool,
    /// Tests only: keys of the curves the cut refuses to split along.
    pub(crate) refused: Vec<u32>,
}

impl Scratch {
    pub(crate) fn stats(&self) -> CutStats {
        self.stats
    }

    fn build(
        &mut self,
        base: &Topology,
        pos: &[Vec3A],
        overlay: &Overlay,
        out: &mut CutMesh,
    ) -> Result<(), CutError> {
        let layout = Layout::check(base, pos, overlay)?;
        self.stats = CutStats::default();
        if let Some(error) = self.refusal(overlay) {
            return Err(error);
        }
        set_vertices(&layout, overlay, out);
        self.collect_touched(base, overlay);
        self.triangulate(base, overlay, &layout, out)?;
        let vertices = to_u32(out.origin.len());
        out.topo.rebuild(vertices, &self.tris, &mut self.topology)?;
        // Same Euler characteristic and same boundary: with a consistent
        // orientation, the same surface. A side split differently in its two
        // faces would show here as a boundary that was not there.
        if out.topo.euler_characteristic() != base.euler_characteristic()
            || out.topo.boundary_loops() != base.boundary_loops()
        {
            return Err(CutError::NotSameSurface);
        }
        self.mark(base, overlay, &layout, out)?;
        self.fill_regions(out);
        self.drop_tails(base, pos, out);
        self.chain(base, pos, out);
        self.mark_nodes(base, pos, overlay, out);
        index_regions(out);
        Ok(())
    }

    /// The error of the test hook (`CutWorkspace::refuse_curves`): of the
    /// curves to refuse that have an arc in `overlay`, their own or shared,
    /// the one with the smallest key, with the first face it is met in.
    fn refusal(&self, overlay: &Overlay) -> Option<CutError> {
        if self.refused.is_empty() {
            return None;
        }
        let in_faces = overlay
            .faces()
            .iter()
            .flat_map(|&face| overlay.face_arcs(face).iter().map(move |arc| (arc, face)));
        let on_edges = overlay.edges().iter().flat_map(|&edge| {
            let face = edge.halfedge().face();
            overlay.edge_arcs(edge).iter().map(move |arc| (arc, face))
        });
        // A shared arc does not say where it is: the face of its first node.
        let shared = overlay.shared_arcs().iter().map(|arc| {
            let face = match overlay.node_points().get(arc.a as usize) {
                Some(PathPoint::Face(p)) => p.face,
                Some(PathPoint::Edge { edge, .. }) => edge.halfedge().face(),
                _ => FaceId(0),
            };
            (arc, face)
        });
        in_faces
            .chain(on_edges)
            .chain(shared)
            .filter(|(arc, _)| self.refused.contains(&arc.curve))
            .min_by_key(|(arc, _)| arc.curve)
            .map(|(arc, face)| CutError::Unsplittable {
                curve: arc.curve,
                face,
            })
    }

    /// The faces to split: those with arcs inside and the two beside every
    /// edge that carries a node.
    fn collect_touched(&mut self, base: &Topology, overlay: &Overlay) {
        self.touched.clear();
        self.touched.extend(overlay.faces().iter().map(|f| f.0));
        for &edge in overlay.edges() {
            if overlay.edge_nodes(edge).is_empty() {
                continue;
            }
            let h = edge.halfedge();
            self.touched.push(h.face().0);
            if let Some(twin) = base.twin(h) {
                self.touched.push(twin.face().0);
            }
        }
        self.touched.sort_unstable();
        self.touched.dedup();
    }

    /// Writes the triangles of the cut mesh: the faces of the body in
    /// order, each copied or replaced by its children.
    fn triangulate(
        &mut self,
        base: &Topology,
        overlay: &Overlay,
        layout: &Layout,
        out: &mut CutMesh,
    ) -> Result<(), CutError> {
        self.tris.clear();
        out.parent.clear();
        out.face_first.clear();
        out.split_faces.clear();
        out.split_first.clear();
        out.child_uv.clear();
        self.local_of_node.clear();
        self.local_of_node.resize(layout.nodes as usize, NONE);

        let triangles = base.triangles();
        let mut next = 0_u32;
        for index in 0..self.touched.len() {
            let face = self.touched[index];
            copy_faces(triangles, next..face, &mut self.tris, out);
            out.face_first.push(to_u32(self.tris.len()));
            out.split_faces.push(face);
            out.split_first.push(to_u32(out.child_uv.len()));
            let result = self.split_face(base, overlay, layout, FaceId(face), out);
            // Whatever happened, the node table is empty again.
            for &node in self.local.node.iter().chain(&self.local.interior) {
                if let Some(slot) = self.local_of_node.get_mut(node as usize) {
                    *slot = NONE;
                }
            }
            result?;
            next = face + 1;
        }
        copy_faces(triangles, next..base.face_count(), &mut self.tris, out);
        out.face_first.push(to_u32(self.tris.len()));
        out.split_first.push(to_u32(out.child_uv.len()));
        Ok(())
    }

    /// Splits one face: gathers its points and arcs, triangulates, checks
    /// and writes the children.
    fn split_face(
        &mut self,
        base: &Topology,
        overlay: &Overlay,
        layout: &Layout,
        face: FaceId,
        out: &mut CutMesh,
    ) -> Result<(), CutError> {
        self.gather(base, overlay, layout, face)?;
        let fixed = !self.delaunay_only && self.local.fixed_scheme();
        if fixed {
            self.stats.fixed_faces += 1;
        } else {
            self.stats.delaunay_faces += 1;
            self.local.delaunay(&mut self.cdt, face)?;
        }
        self.local.check(face)?;
        let local = &self.local;
        for tri in &local.tris {
            self.tris.push(tri.map(|l| local.vertex[l as usize]));
            out.parent.push(face);
            out.child_uv.push(tri.map(|l| local.uv[l as usize]));
        }
        Ok(())
    }

    /// Fills [`Local`] with the points and the arcs of `face`.
    fn gather(
        &mut self,
        base: &Topology,
        overlay: &Overlay,
        layout: &Layout,
        face: FaceId,
    ) -> Result<(), CutError> {
        let points = overlay.node_points();
        let local = &mut self.local;
        local.vertex.clear();
        local.uv.clear();
        local.node.clear();
        local.interior.clear();
        local.arcs.clear();
        local.arc_curve.clear();
        local.tris.clear();

        // The boundary, counter-clockwise.
        let corners = base.face_vertices(face);
        for (corner, side) in (0..3_u8).enumerate() {
            local.corner[corner] = to_u32(local.vertex.len());
            local.vertex.push(corners[corner].0);
            local.uv.push(CORNER_UV[corner]);
            local.node.push(NONE);
            let h = base.halfedge(face, side);
            let edge = base.edge(h);
            let nodes = overlay.edge_nodes(edge);
            if !nodes.is_empty() && (nodes.start < layout.vertex_nodes || nodes.end > layout.nodes)
            {
                return Err(CutError::Mismatch);
            }
            // The nodes of an edge are in increasing parameter of the edge,
            // which runs like `h` or against it.
            let along = edge.halfedge() == h;
            let count = nodes.end.saturating_sub(nodes.start);
            for k in 0..count {
                let node = if along {
                    nodes.start + k
                } else {
                    nodes.end - 1 - k
                };
                let uv = overlay
                    .node_uv(base, node, face)
                    .ok_or(CutError::Mismatch)?;
                self.local_of_node[node as usize] = to_u32(local.vertex.len());
                local
                    .vertex
                    .push(layout.base_vertices + (node - layout.vertex_nodes));
                local.uv.push(uv);
                local.node.push(node);
            }
        }
        local.boundary = to_u32(local.vertex.len());

        // The nodes inside: the ends of arcs that are not on the boundary.
        let arcs = overlay.face_arcs(face);
        for arc in arcs {
            for node in [arc.a, arc.b] {
                if node >= layout.nodes {
                    return Err(CutError::Mismatch);
                }
                if node >= layout.vertex_nodes && self.local_of_node[node as usize] == NONE {
                    self.local_of_node[node as usize] = PENDING;
                    local.interior.push(node);
                }
            }
        }
        local.interior.sort_unstable();
        for &node in &local.interior {
            let uv = overlay
                .node_uv(base, node, face)
                .ok_or(CutError::Mismatch)?;
            // Strictly inside, or it would be a node of a side.
            let inside = uv.x > 0.0 && uv.y > 0.0 && orient2d(CORNER_UV[1], CORNER_UV[2], uv) > 0.0;
            if !inside {
                return Err(CutError::Face { face });
            }
            self.local_of_node[node as usize] = to_u32(local.vertex.len());
            local
                .vertex
                .push(layout.base_vertices + (node - layout.vertex_nodes));
            local.uv.push(uv);
            local.node.push(node);
        }

        // The arcs between local points.
        for arc in arcs {
            let mut ends = [NONE; 2];
            for (end, node) in ends.iter_mut().zip([arc.a, arc.b]) {
                *end = if node < layout.vertex_nodes {
                    let PathPoint::Vertex(v) = points[node as usize] else {
                        return Err(CutError::Mismatch);
                    };
                    let corner = base.corner_of(face, v).ok_or(CutError::Mismatch)?;
                    local.corner[usize::from(corner)]
                } else {
                    self.local_of_node[node as usize]
                };
            }
            if ends[0] == ends[1] {
                return Err(CutError::Unsplittable {
                    curve: arc.curve,
                    face,
                });
            }
            local.arcs.push(ends);
            local.arc_curve.push(arc.curve);
        }
        Ok(())
    }

    /// Finds the half-edge of every arc of the overlay and records it as a
    /// cut edge, then the curves that ride on each.
    fn mark(
        &mut self,
        base: &Topology,
        overlay: &Overlay,
        layout: &Layout,
        out: &mut CutMesh,
    ) -> Result<(), CutError> {
        self.marks.clear();
        out.edge_slot.clear();
        out.edge_slot
            .resize(out.topo.halfedge_count() as usize, NONE);
        let points = overlay.node_points();
        for &face in overlay.faces() {
            // The pieces of a segment follow each other along the curve.
            for arc in overlay.face_arcs(face) {
                let seq = to_u32(self.marks.len());
                self.mark_arc(arc, seq, face, points, layout, out)?;
            }
        }
        for &edge in overlay.edges() {
            let arcs = overlay.edge_arcs(edge);
            let face = edge.halfedge().face();
            // The arcs of an edge are in increasing parameter of the edge,
            // and so are the pieces of one segment among them (with arcs of
            // older curves in between, where the segment rides on those). A
            // segment that runs against the edge meets its pieces in the
            // opposite order: those are ranked from the far end.
            let origin = base.edge_vertices(edge)[0];
            let param = |node: u32| match points.get(node as usize) {
                Some(&PathPoint::Vertex(v)) => f64::from(u8::from(v != origin)),
                Some(&PathPoint::Edge { t, .. }) => t,
                _ => f64::NAN,
            };
            let first = self.marks.len();
            for (k, arc) in arcs.iter().enumerate() {
                let against = param(arc.a) > param(arc.b);
                let rank = if against { arcs.len() - 1 - k } else { k };
                let seq = to_u32(first + rank);
                self.mark_arc(arc, seq, face, points, layout, out)?;
            }
        }

        // The riders: each on the cut edge of the arc it runs along.
        self.riders.clear();
        let topo = &out.topo;
        for arc in overlay.shared_arcs() {
            let (Some(a), Some(b)) = (layout.vertex(points, arc.a), layout.vertex(points, arc.b))
            else {
                return Err(CutError::Mismatch);
            };
            let (a, b) = (VertexId(a), VertexId(b));
            // A cut edge has two faces: both half-edges exist. One alone is
            // an edge of the boundary, which is not a cut; none at all is an
            // arc that is not of this overlay.
            let Some(h) = find_halfedge(topo, a, b).or_else(|| find_halfedge(topo, b, a)) else {
                return Err(CutError::Mismatch);
            };
            let mark = out.edge_slot[h.index()];
            if mark == NONE {
                continue;
            }
            let along = HalfEdgeId(self.marks[mark as usize].h);
            self.riders.push(Rider {
                mark,
                curve: arc.curve,
                forward: topo.origin(along) == a,
            });
        }
        self.riders.sort_unstable();
        // Where the riders of each cut edge start, by counting.
        self.rider_first.clear();
        self.rider_first.resize(self.marks.len() + 1, 0);
        for rider in &self.riders {
            self.rider_first[rider.mark as usize + 1] += 1;
        }
        for mark in 0..self.marks.len() {
            self.rider_first[mark + 1] += self.rider_first[mark];
        }
        Ok(())
    }

    fn mark_arc(
        &mut self,
        arc: &OverlayArc,
        seq: u32,
        face: FaceId,
        points: &[PathPoint],
        layout: &Layout,
        out: &mut CutMesh,
    ) -> Result<(), CutError> {
        let unsplittable = CutError::Unsplittable {
            curve: arc.curve,
            face,
        };
        let (Some(a), Some(b)) = (layout.vertex(points, arc.a), layout.vertex(points, arc.b))
        else {
            return Err(CutError::Mismatch);
        };
        let topo = &out.topo;
        let (a, b) = (VertexId(a), VertexId(b));
        let Some(h) = find_halfedge(topo, a, b) else {
            // An edge of the boundary seen from its far side is not a cut;
            // no edge at all is an arc the triangulation lost.
            return if find_halfedge(topo, b, a).is_some() {
                Ok(())
            } else {
                Err(unsplittable)
            };
        };
        let Some(twin) = topo.twin(h) else {
            return Ok(());
        };
        if out.edge_slot[h.index()] != NONE {
            // Two arcs on one edge.
            return Err(unsplittable);
        }
        let mark = to_u32(self.marks.len());
        out.edge_slot[h.index()] = mark;
        out.edge_slot[twin.index()] = mark;
        self.marks.push(Mark {
            h: h.0,
            curve: arc.curve,
            segment: arc.segment,
            seq,
        });
        Ok(())
    }

    /// Regions: faces joined through edges that are not cut edges. A tail
    /// separates nothing, so it does not matter that the short ones are not
    /// known yet.
    fn fill_regions(&mut self, out: &mut CutMesh) {
        let topo = &out.topo;
        out.region.clear();
        out.region.resize(topo.face_count() as usize, NONE);
        let mut count = 0_u32;
        for seed in 0..topo.face_count() {
            if out.region[seed as usize] != NONE {
                continue;
            }
            out.region[seed as usize] = count;
            self.stack.clear();
            self.stack.push(seed);
            while let Some(face) = self.stack.pop() {
                for corner in 0..3 {
                    let h = HalfEdgeId(face * 3 + corner);
                    if out.edge_slot[h.index()] != NONE {
                        continue;
                    }
                    let Some(twin) = topo.twin(h) else {
                        continue;
                    };
                    let beside = twin.face();
                    if out.region[beside.index()] == NONE {
                        out.region[beside.index()] = count;
                        self.stack.push(beside.0);
                    }
                }
            }
            count += 1;
        }
        out.region_count = count;
    }

    /// Marks the tails shorter than [`TAIL_MIN_MM`] as ignored, in rounds
    /// (module docs).
    fn drop_tails(&mut self, base: &Topology, pos: &[Vec3A], out: &CutMesh) {
        self.ignored.clear();
        self.ignored.resize(self.marks.len(), false);
        loop {
            self.stats.tail_rounds += 1;
            self.pending.clear();
            let graph = Graph {
                topo: &out.topo,
                slot: &out.edge_slot,
                marks: &self.marks,
                ignored: &self.ignored,
                riders: &self.riders,
                rider_first: &self.rider_first,
            };
            for mark in 0..to_u32(self.marks.len()) {
                if self.ignored[mark as usize] {
                    continue;
                }
                for tip in graph.ends(mark) {
                    if !graph.is_tip(tip) {
                        continue;
                    }
                    // From the tip to the first vertex where the chain
                    // stops being a plain line: a junction, another tip, the
                    // boundary. A vertex is never met twice (that would take
                    // three edges at it).
                    self.walk.clear();
                    let mut length = 0.0;
                    let mut edge = mark;
                    let mut from = tip;
                    loop {
                        self.walk.push(edge);
                        let [a, b] = graph.ends(edge);
                        length += edge_length(base, pos, &out.origin, a, b);
                        // Long enough already (or not a number): it stays.
                        if length >= TAIL_MIN_MM || length.is_nan() {
                            break;
                        }
                        let to = if a == from { b } else { a };
                        match graph.next_on_line(to, edge) {
                            Some(next) => {
                                edge = next;
                                from = to;
                            }
                            None => break,
                        }
                    }
                    if length < TAIL_MIN_MM {
                        self.pending.extend_from_slice(&self.walk);
                    }
                }
            }
            if self.pending.is_empty() {
                break;
            }
            for &mark in &self.pending {
                self.ignored[mark as usize] = true;
            }
        }
    }

    /// Chains the cut edges into arcs and writes them, with the tables that
    /// go from a half-edge to its arc.
    fn chain(&mut self, base: &Topology, pos: &[Vec3A], out: &mut CutMesh) {
        out.arcs.clear();
        out.arc_halfedges.clear();
        out.slot_arc.clear();
        out.sharers.clear();
        out.sharer_first.clear();
        out.sharer_first.push(0);
        self.arc_of_mark.clear();
        self.arc_of_mark.resize(self.marks.len(), NONE);
        let marks = &self.marks;
        self.order.clear();
        self.order.extend(0..to_u32(marks.len()));
        self.order.sort_unstable_by_key(|&m| {
            let mark = &marks[m as usize];
            (mark.curve, mark.segment, mark.seq, m)
        });
        let graph = Graph {
            topo: &out.topo,
            slot: &out.edge_slot,
            marks,
            ignored: &self.ignored,
            riders: &self.riders,
            rider_first: &self.rider_first,
        };
        for &seed in &self.order {
            if self.arc_of_mark[seed as usize] != NONE {
                continue;
            }
            // Back to where the chain starts. The step back is the inverse
            // of the step forward, so it ends or comes back to `seed` (a
            // closed chain, which then starts at `seed`: the first of its
            // edges along the curve).
            let mut start = seed;
            for _ in 0..marks.len() {
                let Some(before) = graph.through(graph.ends(start)[0], start) else {
                    break;
                };
                if before == seed {
                    start = seed;
                    break;
                }
                if self.arc_of_mark[before as usize] != NONE {
                    break;
                }
                start = before;
            }
            let arc = to_u32(out.arcs.len());
            let first = to_u32(out.arc_halfedges.len());
            let mut length = 0.0;
            let mut edge = start;
            loop {
                self.arc_of_mark[edge as usize] = arc;
                out.arc_halfedges.push(HalfEdgeId(marks[edge as usize].h));
                out.slot_arc.push(arc);
                let [a, b] = graph.ends(edge);
                length += edge_length(base, pos, &out.origin, a, b);
                match graph.through(b, edge) {
                    Some(next) if self.arc_of_mark[next as usize] == NONE => edge = next,
                    _ => break,
                }
            }
            let h = HalfEdgeId(marks[start as usize].h);
            let left = out.region[h.face().index()];
            let right = out
                .topo
                .twin(h)
                .map_or(NONE, |twin| out.region[twin.face().index()]);
            out.arcs.push(CutArc {
                curve: marks[start as usize].curve,
                edges: first..to_u32(out.arc_halfedges.len()),
                sides: [left, right],
                length_mm: length,
                ignored: self.ignored[start as usize],
            });
            // The same on every edge of the chain: those of the first.
            out.sharers
                .extend(graph.riders_of(start).iter().map(|rider| ArcSharer {
                    curve: rider.curve,
                    forward: rider.forward,
                }));
            out.sharer_first.push(to_u32(out.sharers.len()));
        }
        // From now on a half-edge names its place among the edges of the
        // arcs, not its mark.
        for (edge, &h) in out.arc_halfedges.iter().enumerate() {
            let edge = to_u32(edge);
            out.edge_slot[h.index()] = edge;
            if let Some(twin) = out.topo.twin(h) {
                out.edge_slot[twin.index()] = edge;
            }
        }
    }
}

impl Scratch {
    /// Marks the vertices of the arcs that are nodes of their lines, each
    /// with the turn of the line there ([`CutMesh::arc_node`]).
    ///
    /// The vertex between two consecutive edges of an arc is a point of the
    /// path of the curve exactly when the two are pieces of two different
    /// segments of it: then it is the point the second segment starts from.
    fn mark_nodes(&mut self, base: &Topology, pos: &[Vec3A], overlay: &Overlay, out: &mut CutMesh) {
        out.node_turn.clear();
        out.node_turn.resize(out.arc_halfedges.len(), NOT_A_NODE);
        out.nodes_known.clear();
        let marks = &self.marks;
        // The mark of each edge of the arcs, arc after arc.
        self.order.clear();
        self.order.resize(out.arc_halfedges.len(), NONE);
        for (index, mark) in marks.iter().enumerate() {
            // Since `chain`, a half-edge names its place among the edges
            // of the arcs.
            let slot = out.edge_slot[mark.h as usize] as usize;
            if let Some(place) = self.order.get_mut(slot) {
                *place = to_u32(index);
            }
        }
        for arc in &out.arcs {
            let (first, end) = (arc.edges.start as usize, arc.edges.end as usize);
            let known = overlay.line_node(arc.curve, 0).is_some();
            out.nodes_known.push(known);
            if !known || end - first < 2 {
                continue;
            }
            // The vertices of the chain, and how far along it each is.
            self.chain_at.clear();
            self.chain_along.clear();
            let at = |v: VertexId| out.origin[v.index()].position_f64(base, pos);
            let mut along = 0.0;
            for &h in &out.arc_halfedges[first..end] {
                let p = at(out.topo.origin(h));
                if let Some(&before) = self.chain_at.last() {
                    along += p.distance(before);
                }
                self.chain_at.push(p);
                self.chain_along.push(along);
            }
            let last = at(out.topo.dest(out.arc_halfedges[end - 1]));
            along += last.distance(self.chain_at[end - first - 1]);
            self.chain_at.push(last);
            self.chain_along.push(along);

            // The nodes strictly inside, as places in the chain.
            self.walk.clear();
            for k in 1..end - first {
                let (before, here) = (self.order[first + k - 1], self.order[first + k]);
                let (Some(before), Some(here)) =
                    (marks.get(before as usize), marks.get(here as usize))
                else {
                    continue;
                };
                if before.segment != here.segment
                    && overlay.line_node(arc.curve, here.segment) == Some(true)
                {
                    self.walk.push(to_u32(k));
                }
            }
            // The turn at each: between the points of the chain a reach
            // before and after, no further than the node or the end next
            // to it.
            let count = self.chain_at.len();
            for (i, &k) in self.walk.iter().enumerate() {
                let k = k as usize;
                let low = if i == 0 { 0 } else { self.walk[i - 1] as usize };
                let high = self
                    .walk
                    .get(i + 1)
                    .map_or(count - 1, |&next| next as usize);
                let here = self.chain_along[k];
                let mut from = k - 1;
                while from > low && here - self.chain_along[from] < NODE_REACH_MM {
                    from -= 1;
                }
                let mut to = k + 1;
                while to < high && self.chain_along[to] - here < NODE_REACH_MM {
                    to += 1;
                }
                let (arrives, leaves) = (
                    self.chain_at[k] - self.chain_at[from],
                    self.chain_at[to] - self.chain_at[k],
                );
                let turn = arrives.angle_between(leaves).to_degrees();
                // A stretch without a length has no direction: a node the
                // line does not turn at.
                #[allow(clippy::cast_possible_truncation)]
                let turn = if turn.is_finite() { turn as f32 } else { 0.0 };
                out.node_turn[first + k] = turn;
            }
        }
    }
}

/// The vertices of the cut mesh: those of the body, then the nodes that are
/// not on one.
fn set_vertices(layout: &Layout, overlay: &Overlay, out: &mut CutMesh) {
    out.origin.clear();
    out.origin
        .extend((0..layout.base_vertices).map(|v| PathPoint::Vertex(VertexId(v))));
    out.origin
        .extend_from_slice(&overlay.node_points()[layout.vertex_nodes as usize..]);
    out.base_vertices = layout.base_vertices;
}

/// Copies the faces `range` of the body, which are not split.
fn copy_faces(
    triangles: &[[u32; 3]],
    range: Range<u32>,
    tris: &mut Vec<[u32; 3]>,
    out: &mut CutMesh,
) {
    if range.is_empty() {
        return;
    }
    let first = to_u32(tris.len());
    tris.extend_from_slice(&triangles[range.start as usize..range.end as usize]);
    out.parent.extend(range.clone().map(FaceId));
    out.face_first
        .extend((0..range.end - range.start).map(|k| first + k));
}

/// Faces by region, by counting: within a region the faces are increasing.
fn index_regions(out: &mut CutMesh) {
    let regions = out.region_count as usize;
    out.region_first.clear();
    out.region_first.resize(regions + 1, 0);
    for &region in &out.region {
        out.region_first[region as usize + 1] += 1;
    }
    for r in 0..regions {
        out.region_first[r + 1] += out.region_first[r];
    }
    out.region_faces.clear();
    out.region_faces.resize(out.region.len(), FaceId(0));
    // `region_first[r]` is used as the cursor of region `r` and ends up at
    // the start of region `r + 1`: shifted back afterwards.
    for (face, &region) in out.region.iter().enumerate() {
        let cursor = &mut out.region_first[region as usize];
        out.region_faces[*cursor as usize] = FaceId(to_u32(face));
        *cursor += 1;
    }
    for r in (1..=regions).rev() {
        out.region_first[r] = out.region_first[r - 1];
    }
    out.region_first[0] = 0;
}

/// The half-edge from `a` to `b`, looked for around `a`.
fn find_halfedge(topo: &Topology, a: VertexId, b: VertexId) -> Option<HalfEdgeId> {
    topo.outgoing(a).find(|&h| topo.dest(h) == b)
}

/// Length in mm of the edge between two vertices of the cut mesh.
fn edge_length(
    base: &Topology,
    pos: &[Vec3A],
    origin: &[PathPoint],
    a: VertexId,
    b: VertexId,
) -> f64 {
    let at = |v: VertexId| -> DVec3 { origin[v.index()].position_f64(base, pos) };
    at(a).distance(at(b))
}

// ---------------------------------------------------------------------------
// Triangulating a face
// ---------------------------------------------------------------------------

impl Local {
    /// The children of the face by a fixed scheme, if it has one (module
    /// docs). Does not allocate.
    fn fixed_scheme(&mut self) -> bool {
        if !self.interior.is_empty() {
            return false;
        }
        match (self.boundary, self.arcs.as_slice()) {
            (4, arcs) => {
                // One node, `j`, on one side: a fan from the corner across.
                // In a convex polygon listed counter-clockwise every triple
                // in cyclic order is counter-clockwise.
                let Some(j) = self.node.iter().position(|&node| node != NONE) else {
                    return false;
                };
                let j = to_u32(j);
                let (before, after, across) = ((j + 3) % 4, (j + 1) % 4, (j + 2) % 4);
                // The only arc such a face can have joins the node to that
                // corner.
                let fits = match *arcs {
                    [] => true,
                    [[a, b]] => (a == j && b == across) || (a == across && b == j),
                    _ => false,
                };
                if !fits {
                    return false;
                }
                self.tris.push([before, j, across]);
                self.tris.push([j, after, across]);
                true
            }
            (5, &[[from, to]]) => {
                // Two nodes, `x < y`, joined by the only arc. On two
                // different sides there is a corner between them, on the one
                // side of the arc or on the other.
                let (x, y) = (from.min(to), from.max(to));
                let is_node = |l: u32| self.node[l as usize] != NONE;
                if !is_node(x) || !is_node(y) || y - x < 2 {
                    return false;
                }
                // The arc cuts a corner off the face: a triangle on one
                // side and a quadrilateral `q` on the other, both listed
                // counter-clockwise. `q` starts with the node after the
                // corner and ends with the node before it.
                let (cut_off, q) = if y - x == 2 {
                    (x + 1, [y, (y + 1) % 5, (y + 2) % 5, x])
                } else {
                    ((y + 1) % 5, [x, x + 1, x + 2, y])
                };
                let Some(corner) = self.corner.iter().position(|&l| l == cut_off) else {
                    return false;
                };
                // The quadrilateral is strictly convex (no three of its
                // points are on one side of the face): either diagonal
                // splits it. The one of Delaunay; if both are, `spade`
                // decides, as it would have.
                let at = |l: u32| self.uv[l as usize];
                let through_first = match delaunay_diagonal(corner, at(q[3]), at(q[0])) {
                    std::cmp::Ordering::Greater => true,
                    std::cmp::Ordering::Less => false,
                    std::cmp::Ordering::Equal => return false,
                };
                self.tris.push([q[3], cut_off, q[0]]);
                if through_first {
                    self.tris.push([q[0], q[1], q[2]]);
                    self.tris.push([q[0], q[2], q[3]]);
                } else {
                    self.tris.push([q[0], q[1], q[3]]);
                    self.tris.push([q[1], q[2], q[3]]);
                }
                true
            }
            _ => false,
        }
    }

    /// The children of the face by constrained Delaunay triangulation.
    ///
    /// `spade` gets only what it accepts: coordinates it validates, points
    /// that are all distinct (checked as they go in), constraints it says it
    /// can add. Anything else is an error, never a panic.
    fn delaunay(
        &mut self,
        cdt: &mut ConstrainedDelaunayTriangulation<Point2<f64>>,
        face: FaceId,
    ) -> Result<(), CutError> {
        // Keeps the capacity of the triangulation.
        cdt.clear();
        let count = self.uv.len();
        self.handles.clear();
        self.handles.resize(count, FixedVertexHandle::from_index(0));
        self.point_of_handle.clear();
        // The corners first, so that the triangulation never goes through a
        // state where all its points are on one line.
        let corners = self.corner;
        let rest = (0..to_u32(count)).filter(|l| !corners.contains(l));
        for l in corners.into_iter().chain(rest) {
            let p = self.uv[l as usize];
            if validate_coordinate(p.x).is_err() || validate_coordinate(p.y).is_err() {
                return Err(CutError::Face { face });
            }
            let handle = cdt
                .insert(Point2::new(p.x, p.y))
                .map_err(|_| CutError::Face { face })?;
            // Handles are given in order; an old one back means that two
            // points have the same coordinates.
            if handle.index() != self.point_of_handle.len() {
                return Err(CutError::Face { face });
            }
            self.handles[l as usize] = handle;
            self.point_of_handle.push(l);
        }
        for (&[a, b], &curve) in self.arcs.iter().zip(&self.arc_curve) {
            let (from, to) = (self.handles[a as usize], self.handles[b as usize]);
            let unsplittable = CutError::Unsplittable { curve, face };
            if !cdt.can_add_constraint(from, to) {
                return Err(unsplittable);
            }
            cdt.add_constraint(from, to);
            // A constraint that passes through a point is added in pieces.
            if !cdt.exists_constraint(from, to) {
                return Err(unsplittable);
            }
        }
        for inner in cdt.inner_faces() {
            let [a, b, c] = inner.vertices().map(|v| v.fix().index());
            let local = |handle: usize| self.point_of_handle.get(handle).copied();
            let (Some(a), Some(b), Some(c)) = (local(a), local(b), local(c)) else {
                return Err(CutError::Face { face });
            };
            self.tris.push([a, b, c]);
        }
        Ok(())
    }

    /// Checks the children, whichever path made them, and puts them in
    /// canonical order.
    ///
    /// A triangulation of `b` points on the boundary of a polygon and `i`
    /// inside has `2 i + b - 2` triangles (Euler). That many
    /// counter-clockwise triangles on these points, which then fit together
    /// into a manifold with the neighbours (checked by the topology), tile
    /// the face.
    fn check(&mut self, face: FaceId) -> Result<(), CutError> {
        let expected = 2 * self.interior.len() + self.boundary as usize - 2;
        if self.tris.len() != expected {
            return Err(CutError::Face { face });
        }
        for tri in &mut self.tris {
            let [a, b, c] = (*tri).map(|l| self.uv[l as usize]);
            let area = orient2d(a, b, c);
            if area.is_nan() || area <= 0.0 {
                return Err(CutError::Face { face });
            }
            // From its smallest point, keeping the winding.
            let first = (0..3).min_by_key(|&k| tri[k]).unwrap_or(0);
            tri.rotate_left(first);
        }
        self.tris.sort_unstable();
        Ok(())
    }
}

/// Which diagonal splits, by the rule of Delaunay, the quadrilateral left
/// when an arc cuts corner `corner` off a face: the arc joins `before`, a
/// node on the side that arrives at the corner, to `after`, a node on the
/// side that leaves it, and the quadrilateral is `after`, the next corner,
/// the corner after that, `before`, counter-clockwise.
///
/// `Greater`: the diagonal from `after` to the corner across from it (the
/// second of the two). `Less`: the diagonal from `before` to the first of
/// the two corners. `Equal`: the four points are on one circle and both
/// diagonals are Delaunay.
///
/// **Exact, without a determinant.** The points are in the frame of the
/// face: corners `(0, 0)`, `(1, 0)`, `(0, 1)`, a node of the side from
/// corner 0 to corner 1 at `(p, 0)`, one of the next side at `(1 - q, q)`,
/// one of the last at `(0, r)`. A diagonal is Delaunay when the fourth point
/// is not inside the circle through its two ends and the third (Delaunay
/// 1934; the "empty circle" test of Lawson's flip). With two of the four
/// points on corners the circle is easy to write down, and the test reduces
/// to the sign of an expression of degree one in the coordinates:
///
/// - corner 1 cut off, quadrilateral `(1 - q, q)`, `(0, 1)`, `(0, 0)`,
///   `(p, 0)`. The circle through the last three has centre `(p/2, 1/2)`;
///   the power of the first with respect to it is `(1 - q)(1 - p - 2q)`.
///   Inside, and the diagonal from `after` wins, when `p > 1 - 2q`;
/// - corner 2 cut off, quadrilateral `(0, r)`, `(0, 0)`, `(1, 0)`,
///   `(1 - q, q)`. The circle through the last three has centre
///   `(1/2, q - 1/2)`; the power of the first is `r (r + 1 - 2q)`. Inside
///   when `r < 2q - 1`;
/// - corner 0 cut off, quadrilateral `(p, 0)`, `(1, 0)`, `(0, 1)`, `(0, r)`.
///   The circle through the first three has centre `((1 + p)/2, (1 + p)/2)`;
///   the power of the last is `(1 - r)(p - r)`. The last is inside, and the
///   diagonal from `before` wins, when `p < r`.
///
/// The coordinates of a node on a side are multiples of 2⁻⁵³ in (0, 1)
/// ([`Overlay::node_uv`]), so `1 - 2q` and `2q - 1` are multiples of 2⁻⁵²
/// below 1 in magnitude and are computed without rounding: each case is one
/// exact comparison. `spade` decides the same question with the adaptive
/// predicate of Shewchuk on the same coordinates, and gets the same answer.
fn delaunay_diagonal(corner: usize, before: DVec2, after: DVec2) -> std::cmp::Ordering {
    let (left, right) = match corner {
        // `before` is `(p, 0)`, `after` is `(1 - q, q)`.
        1 => (before.x, 1.0 - 2.0 * after.y),
        // `before` is `(1 - q, q)`, `after` is `(0, r)`.
        2 => (2.0 * before.y - 1.0, after.y),
        // `before` is `(0, r)`, `after` is `(p, 0)`.
        _ => (after.x, before.y),
    };
    // Not a number only for coordinates that are not: no diagonal then.
    left.partial_cmp(&right)
        .unwrap_or(std::cmp::Ordering::Equal)
}

// ---------------------------------------------------------------------------
// The graph of the cut edges
// ---------------------------------------------------------------------------

/// The cut edges as a graph on the vertices of the cut mesh. The edges at a
/// vertex are found by turning around it: nothing is stored per vertex.
struct Graph<'a> {
    topo: &'a Topology,
    /// Per half-edge, its mark.
    slot: &'a [u32],
    marks: &'a [Mark],
    ignored: &'a [bool],
    /// The riders, by cut edge, and where those of each start.
    riders: &'a [Rider],
    rider_first: &'a [u32],
}

impl<'a> Graph<'a> {
    /// The two ends of a cut edge, in the direction of its curve.
    fn ends(&self, mark: u32) -> [VertexId; 2] {
        let h = HalfEdgeId(self.marks[mark as usize].h);
        [self.topo.origin(h), self.topo.dest(h)]
    }

    /// The cut edges at `v`. A cut edge has two faces, so one of its
    /// half-edges leaves `v`, also when `v` is on the boundary.
    fn at(&self, v: VertexId) -> impl Iterator<Item = u32> + '_ {
        self.topo
            .outgoing(v)
            .map(|h| self.slot[h.index()])
            .filter(|&mark| mark != NONE)
    }

    fn live(&self, mark: u32) -> bool {
        !self.ignored[mark as usize]
    }

    /// The curves that ride on a cut edge, in increasing key.
    fn riders_of(&self, mark: u32) -> &'a [Rider] {
        let m = mark as usize;
        match self.rider_first.get(m..m.saturating_add(2)) {
            Some(&[first, end]) => &self.riders[first as usize..end as usize],
            _ => &[],
        }
    }

    /// Whether the same curves ride on two cut edges, each the same way.
    fn same_riders(&self, a: u32, b: u32) -> bool {
        let pairs = |mark: u32| {
            self.riders_of(mark)
                .iter()
                .map(|rider| (rider.curve, rider.forward))
        };
        pairs(a).eq(pairs(b))
    }

    /// Whether a chain ends in the open at `v`: one cut edge that still
    /// counts, away from the boundary of the surface.
    fn is_tip(&self, v: VertexId) -> bool {
        !self.topo.is_boundary_vertex(v) && self.at(v).filter(|&m| self.live(m)).count() == 1
    }

    /// The edge a dangling chain goes on with after reaching `v` by `edge`:
    /// the other of exactly two edges that still count; `None` at a
    /// junction, at a tip and on the boundary.
    fn next_on_line(&self, v: VertexId, edge: u32) -> Option<u32> {
        if self.topo.is_boundary_vertex(v) {
            return None;
        }
        let mut other = None;
        let mut count = 0;
        for mark in self.at(v).filter(|&m| self.live(m)) {
            count += 1;
            if mark != edge {
                other = Some(mark);
            }
        }
        if count == 2 { other } else { None }
    }

    /// The edge the arc of `edge` goes on with through `v`, one of its ends:
    /// `v` has exactly two edges of the kind of `edge` (ignored or not), of
    /// the same curve and with the same riders, one arriving and one
    /// leaving. For an ignored edge, no edge that counts may reach `v` (that
    /// is where the tail hangs from); for one that counts, the ignored ones
    /// are not there.
    ///
    /// The same answer from both edges: the step back along an arc is the
    /// inverse of the step forward.
    fn through(&self, v: VertexId, edge: u32) -> Option<u32> {
        if self.topo.is_boundary_vertex(v) {
            return None;
        }
        let kind = self.ignored[edge as usize];
        let mut other = None;
        let mut count = 0;
        for mark in self.at(v) {
            if self.ignored[mark as usize] != kind {
                if kind {
                    return None;
                }
                continue;
            }
            count += 1;
            if mark != edge {
                other = Some(mark);
            }
        }
        let other = other.filter(|_| count == 2)?;
        let (this, that) = (&self.marks[edge as usize], &self.marks[other as usize]);
        let leaves = |mark: &Mark| self.topo.origin(HalfEdgeId(mark.h)) == v;
        let goes_on = this.curve == that.curve
            && leaves(this) != leaves(that)
            && self.same_riders(edge, other);
        goes_on.then_some(other)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cmp::Ordering;

    /// Sixteenths: exact in binary, and small enough for the determinant of
    /// the circle test to be an integer of a few digits.
    const STEPS: i64 = 16;

    /// The sign of the "in circle" determinant of Delaunay for the
    /// counter-clockwise triangle `corners` and the point `at`, in integers:
    /// positive when the point is inside the circle through the three.
    fn in_circle(corners: [[i64; 2]; 3], at: [i64; 2]) -> i64 {
        // Each corner seen from the point, lifted on the paraboloid.
        let [first, second, third] = corners.map(|p| {
            let (dx, dy) = (p[0] - at[0], p[1] - at[1]);
            [dx, dy, dx * dx + dy * dy]
        });
        let minor = |i: usize, j: usize| second[i] * third[j] - second[j] * third[i];
        (first[0] * minor(1, 2) - first[1] * minor(0, 2) + first[2] * minor(0, 1)).signum()
    }

    /// Every pair of nodes on a lattice of sixteenths, for each corner an
    /// arc can cut off: the diagonal chosen without a determinant is the one
    /// the determinant chooses, ties included.
    #[test]
    fn the_diagonal_of_the_fixed_scheme_is_the_one_of_delaunay() {
        let corners = [[0, 0], [STEPS, 0], [0, STEPS]];
        // The node at `k` sixteenths of the side that leaves `corner`.
        let on_side = |corner: usize, k: i64| match corner {
            0 => [k, 0],
            1 => [STEPS - k, k],
            _ => [0, STEPS - k],
        };
        #[allow(clippy::cast_precision_loss)]
        let uv = |p: [i64; 2]| DVec2::new(p[0] as f64, p[1] as f64) / STEPS as f64;
        let mut seen = [0_u32; 3];
        for corner in 0..3 {
            for i in 1..STEPS {
                for j in 1..STEPS {
                    // `before` on the side that arrives at the corner,
                    // `after` on the side that leaves it.
                    let before = on_side((corner + 2) % 3, i);
                    let after = on_side(corner, j);
                    let quad = [
                        after,
                        corners[(corner + 1) % 3],
                        corners[(corner + 2) % 3],
                        before,
                    ];
                    // The last point inside the circle of the first three:
                    // the diagonal between the first and the third is not
                    // Delaunay, the other one is.
                    let expected = match in_circle([quad[0], quad[1], quad[2]], quad[3]) {
                        1 => Ordering::Less,
                        -1 => Ordering::Greater,
                        _ => Ordering::Equal,
                    };
                    // The same seen from the other triangle.
                    let other = in_circle([quad[1], quad[2], quad[3]], quad[0]);
                    assert_eq!(other.cmp(&0), expected, "{quad:?}");
                    let got = delaunay_diagonal(corner, uv(before), uv(after));
                    assert_eq!(got, expected, "corner {corner}: {quad:?}");
                    seen[match got {
                        Ordering::Less => 0,
                        Ordering::Equal => 1,
                        Ordering::Greater => 2,
                    }] += 1;
                }
            }
        }
        // All three answers come up, ties too.
        assert!(seen.iter().all(|&count| count > 10), "{seen:?}");
    }
}
