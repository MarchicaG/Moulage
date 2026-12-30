//! Piece mesh extracted from a cut region (D34).
//!
//! [`extract`] turns one region of a [`CutMesh`] into a [`PieceMesh`]: a
//! triangle mesh of its own, with a boundary, numbered locally, and the
//! boundary as an ordered cycle of **rim arcs**, each on one arc of the cut.
//! It is what gets flattened (D35) and, through the rim, what is printed and
//! sewn (D36, D37).
//!
//! # Sectors
//!
//! The cut edges ([`CutMesh::is_cut`]) that run *inside* a region, an
//! internal cut, a dart, must open when the piece is flattened, so the mesh
//! of the piece is not the faces of the region with their vertices: around a
//! vertex the fan of faces is divided at the cut edges (and at the boundary
//! of an open surface) into **sectors**, and every sector of the region is a
//! vertex of the piece. A vertex inside the region is one sector; a vertex in
//! the middle of a dart is two, one per lip; the apex of a dart, where a
//! single cut edge arrives, is one sector that goes all the way round, so the
//! two lips meet there in one vertex; a vertex where the outline of the
//! region touches itself is one sector per side.
//!
//! A sector of the region is bounded clockwise by exactly one half-edge of
//! the region that lies on a cut edge and leaves the vertex: the sectors are
//! the rim half-edges by their origin. That is how they are told apart here,
//! by turning clockwise from a corner until a cut edge is met, with no
//! geometry and no tolerance.
//!
//! # Disk
//!
//! A piece can be flattened only if it is a topological disk. The region is
//! connected and oriented, so by the classification of surfaces with
//! boundary (`χ = 2 − 2g − b`) it is a disk exactly when it has one boundary
//! loop and Euler characteristic `V − E + F = 1`, with `E = (3F + B) / 2`
//! for `B` rim edges. Both are counted before the topology is built;
//! anything else is [`PieceError::NotDisk`]: a ring, a region with a hole,
//! an internal cut that does not reach the boundary (D34).
//!
//! # The corner of a line that comes back
//!
//! A rim arc is one side of one arc of the cut, with one exception. A dart
//! can be drawn as a V with **one** line through three nodes: from a line
//! of the boundary to the apex and back to the same line. There is no
//! junction at the apex, so the two legs are one arc of the cut; on paper
//! they are two edges that meet in a corner, sewn to each other, and all
//! that follows (the outline, the seams, the cutting line) wants them as
//! the two legs drawn with two lines are: two stretches of rim. So a
//! stretch is divided in two at a vertex when
//!
//! - it borders another region, and no other stretch of the rim does;
//! - the stretch before it and the one after it run along one same line in
//!   the same direction: the line leaves that line and comes back to it.
//!   On the rim of this piece, or on the rim of the region across: the
//!   wedge of a V has the mouth before and after its legs;
//! - of the **nodes** of the line inside it, exactly one is a place where
//!   the line turns back: by [`CORNER_TURN_MIN_DEG`] or more. That node is
//!   the corner.
//!
//! An arc that is a loop, from a junction back to the same, is left whole.
//!
//! **Nodes.** The corner is a node of the line, one of the points the user
//! placed, and the cut says which vertices of an arc those are and by how
//! much the line turns at each ([`CutMesh::arc_node`]), when it was told
//! ([`overlay_with_nodes`](mou_mesh::cut::overlay_with_nodes)). The points
//! themselves do not say: the apex of a dart is, as often as not, snapped
//! to a landmark, which is a vertex of the body, or to another line, on an
//! edge; a point inside a face is a node of a taut line but also a sample
//! of a soft one (review M3-a-1, A1). Other nodes along the legs, where
//! the line bends a little, do not matter; two nodes where it turns back
//! (a notch with a flat bottom) are not a V, and the stretch stays one.
//!
//! **The turn.** A line that bends at a node and goes on, the side seam
//! through a node at the hip, is one edge of the pattern, with one letter
//! and its notches along its whole length (A2 of the same review); one
//! that comes back is two edges with a corner. The limit is a right angle,
//! well clear of both: a dart is a V whose mouth is no wider than its
//! legs ([`seams`](crate::seams) decides that, on the flat outline), so
//! its apex is under 60° and the line turns there by more than 120°, and
//! every V that rule could call a dart, measured flat or on the body, at
//! any size, is divided here as the V of two lines is. Between 90° and
//! 120° the stretch is divided and is not a dart: two edges and a corner.
//!
//! A cut that was not told the nodes of a line (`overlay` alone) falls
//! back on what a node of a taut line usually is: of the vertices inside
//! the stretch, exactly one is a point inside a face of the body
//! ([`PathPoint::Face`]), a taut line being a chain of geodesics, which
//! meet the mesh only at its edges and vertices. An apex on an edge or on
//! a vertex is then not seen.
//!
//! The turn is a number the cut measured on the body it was made on, and
//! everything else is read from the cut without positions. Every
//! condition says the same of the two sides of the arc (the second is
//! asked of both), so the two regions an arc is between divide it at the
//! same vertex, or neither does: [`seams`](crate::seams) pairs the halves
//! by their ends.
//!
//! # Numbering (D34, D39)
//!
//! The same piece must come out the same, also from two different cuts (a
//! line moved elsewhere on the body renumbers the vertices, the arcs and
//! the regions of the cut mesh):
//!
//! - faces in the order of the region, which is the order of the faces of
//!   the body, each with the corners the cut mesh gives it. The cut writes
//!   the children of a face in an order that depends only on the points of
//!   that face (M2-T05), and numbers those points by where they are;
//! - vertices in the order in which the faces first use them.
//!
//! So topology, [`PieceMesh::parent`] and [`PieceMesh::points`] depend only
//! on what the piece is ([`PieceMesh::same_shape`]); the indices into the
//! cut mesh ([`PieceMesh::source`], [`RimArc::arc`], [`RimKind::Seam`]) are
//! those of the cut at hand. Face `i` of the piece is face
//! `cut.region_faces(region)[i]` of the cut mesh, corner for corner.
//!
//! # Lengths
//!
//! Nothing here depends on the positions: a piece is the same mesh at every
//! size, and its geometry comes from [`PieceMesh::positions`], in `f64`
//! (a tenth of the triangles of a real piece are slivers with sides down to
//! a micron, which `f32` positions turn into noise). The length of a rim arc
//! is [`PieceMesh::arc_length`] on those positions, never
//! [`CutArc::length_mm`](mou_mesh::cut::CutArc::length_mm), which is of the
//! body the cut was made on. It is summed along the curve whichever way the
//! rim runs, so the two sides of a seam, and the two lips of a dart, measure
//! the same to the last bit.

use std::ops::Range;

use glam::{DVec2, DVec3, Vec3A};
use mou_mesh::cut::CutMesh;
use mou_mesh::{FaceId, HalfEdgeId, PathPoint, Topology, TopologyError, TopologyScratch};

/// [`RimArc::arc`] of a stretch of rim on the boundary of an open surface.
pub const NO_ARC: u32 = u32::MAX;

/// [`RimArc::curve`] of a stretch of rim on the boundary of an open surface.
pub const NO_CURVE: u32 = u32::MAX;

/// The angle, in degrees, a line must turn by at a node to be two edges
/// with a corner there and not one edge that bends (module docs, "The
/// corner of a line that comes back"): a right angle. The apex of a dart
/// turns by more than 120°, a seam that bends by a few degrees.
pub const CORNER_TURN_MIN_DEG: f32 = 90.0;

/// "No value" in the `u32` tables.
const NONE: u32 = u32::MAX;

/// In a slot of a vertex of the cut mesh: the vertex is on the rim, and the
/// rest of the slot is the first of its sectors.
const ON_RIM: u32 = 1 << 31;

/// The part of a slot that is an index.
const INDEX: u32 = ON_RIM - 1;

/// End of the list of sectors of a vertex.
const NO_SECTOR: u32 = INDEX;

// ---------------------------------------------------------------------------
// Public types
// ---------------------------------------------------------------------------

/// Why a region is not a piece. The [`PieceMesh`] is then left empty.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum PieceError {
    /// The cut mesh has no such region.
    #[error("the cut mesh has no such region")]
    NoRegion,
    /// The region is not a topological disk: it goes all the way round, it
    /// has a hole, or a cut inside it does not reach its boundary (D34).
    #[error("the region is not a disk: {boundaries} boundary loops, Euler characteristic {euler}")]
    NotDisk {
        /// Boundary loops of the region opened along its internal cuts; a
        /// disk has one.
        boundaries: u32,
        /// `V − E + F`; a disk has 1.
        euler: i32,
        /// How many of the loops are the two lips of a cut that floats
        /// inside the region: joining such a line to the boundary removes
        /// the loop.
        slits: u32,
    },
    /// The region is a whole closed surface cut along a single edge. It is
    /// a disk, but its rim is two edges between the same two vertices, which
    /// a [`Topology`] does not hold. Nothing one can wear is this.
    #[error("the region is a closed surface cut along a single edge")]
    SlitOnly,
    /// The tables of the cut mesh do not agree with each other. No mesh
    /// that [`cut`](mou_mesh::cut::cut) returns gets here.
    #[error("the cut mesh is not consistent")]
    Mismatch,
    /// The triangles of the piece are not an oriented manifold. No mesh
    /// that [`cut`](mou_mesh::cut::cut) returns gets here.
    #[error("the piece is not a manifold: {0}")]
    Topology(#[from] TopologyError),
}

/// What is on the other side of a stretch of rim.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RimKind {
    /// Another region of the cut mesh, `region`. Whether it is a seam or a
    /// free edge depends on that region being a piece (D36): the seams
    /// decide, not the mesh.
    Seam { region: u32 },
    /// The piece itself: one lip of an internal cut. The other lip is
    /// another rim arc of this piece on the same arc of the cut
    /// ([`PieceMesh::dart_mate`]). A dart if the two meet along the rim
    /// ([`PieceMesh::is_dart_lip`]); otherwise the piece goes round
    /// something and the cut is a seam of the piece with itself.
    Dart,
    /// Nothing: the boundary of an open surface. Never on the body, which
    /// is closed.
    Free,
}

/// A stretch of the rim of a piece: one side of one arc of the cut, all of
/// it; or one of the two halves of it, where the arc is a line that leaves
/// another and comes back to it through one corner (module docs, "The
/// corner of a line that comes back"). The two halves follow each other on
/// the rim and differ only in [`RimArc::rim`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RimArc {
    /// Index into [`CutMesh::arcs`]; [`NO_ARC`] for [`RimKind::Free`].
    pub arc: u32,
    /// Key of the curve the arc belongs to: where several curves run
    /// together, the oldest ([`CutArc::curve`](mou_mesh::cut::CutArc::curve));
    /// the others are in [`RimArc::sharers`]. [`NO_CURVE`] for
    /// [`RimKind::Free`].
    pub curve: u32,
    /// Whether the rim runs against the curve. The rim keeps the piece on
    /// its left, so the piece is on the left of the curve when this is
    /// `false` and on its right when it is `true`: see [`RimArc::side`].
    pub reversed: bool,
    /// The edges of the stretch, as a range of rim edges: edge `k` runs
    /// from `rim[k]` to `rim[(k + 1) % rim.len()]`. The arcs follow each
    /// other and cover the rim: the first starts at 0, each starts where
    /// the one before ends, the last ends at `rim.len()`.
    pub rim: Range<u32>,
    pub kind: RimKind,
    /// The other curves that run along the arc: a range of
    /// [`PieceMesh::sharers`]. Empty for nearly every arc.
    pub sharers: Range<u32>,
}

impl RimArc {
    /// The side of the curve the piece is on, as an index into
    /// [`CutArc::sides`](mou_mesh::cut::CutArc::sides): 0 left, 1 right,
    /// walking along the curve and seen from outside. The two lips of a
    /// dart are sides 0 and 1 of the same arc.
    pub fn side(&self) -> usize {
        usize::from(self.reversed)
    }

    /// Number of edges of the stretch.
    pub fn len(&self) -> usize {
        self.rim.len()
    }

    /// Never: a stretch has at least one edge.
    pub fn is_empty(&self) -> bool {
        self.rim.is_empty()
    }
}

/// A curve along a stretch of rim.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RimCurve {
    /// Key of the curve.
    pub curve: u32,
    /// Whether the rim runs against it.
    pub reversed: bool,
}

/// The mesh of a piece. See the [module docs](self).
///
/// Reused from one call of [`extract`] to the next: once it has grown to
/// the size of the piece it does not allocate. Equality compares everything,
/// the indices into the cut mesh too; [`PieceMesh::same_shape`] is the
/// comparison between cuts.
#[derive(Debug, Clone, PartialEq)]
pub struct PieceMesh {
    /// A disk with one boundary, faces counter-clockwise seen from outside
    /// the body.
    pub topo: Topology,
    /// Per vertex, the vertex of the cut mesh it is a sector of; repeated
    /// along the internal cuts and where the outline touches itself.
    pub source: Vec<u32>,
    /// Per vertex, where it is on the body:
    /// [`CutMesh::origin`] of its source.
    pub points: Vec<PathPoint>,
    /// Per face, the face of the body it is a part of. Face `i` is face
    /// `i` of the region in the cut mesh ([`CutMesh::region_faces`]), with
    /// the same corners.
    pub parent: Vec<FaceId>,
    /// The vertices of the boundary in order, counter-clockwise seen from
    /// outside the body (the piece is on the left). It starts where a rim
    /// arc starts.
    pub rim: Vec<u32>,
    /// The stretches of the rim, in its order.
    pub rim_arcs: Vec<RimArc>,
    /// The curves that share the arcs of the rim with older ones
    /// ([`CutMesh::arc_sharers`]), rim arc after rim arc, by increasing key.
    pub sharers: Vec<RimCurve>,
}

impl Default for PieceMesh {
    fn default() -> Self {
        Self {
            topo: Topology::empty(),
            source: Vec::new(),
            points: Vec::new(),
            parent: Vec::new(),
            rim: Vec::new(),
            rim_arcs: Vec::new(),
            sharers: Vec::new(),
        }
    }
}

impl PieceMesh {
    /// An empty mesh.
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether `other` is the same piece of the same body: same triangles,
    /// each on the same face of the body, same vertices at the same places.
    /// Exact, and independent of the cut the two were extracted from: what
    /// D39 compares to decide whether a piece must be flattened again.
    ///
    /// The rim is the boundary of the triangles, so it is the same cycle;
    /// its stretches, and with them the vertex it starts from, may differ
    /// (a line that ends on the outline from the other side splits an arc
    /// without changing the piece): compare [`PieceMesh::rim_arcs`] for
    /// those.
    pub fn same_shape(&self, other: &Self) -> bool {
        self.topo == other.topo && self.parent == other.parent && self.points == other.points
    }

    /// Writes the position of every vertex into `out` (cleared first), for
    /// the body `base` with vertex positions `body`: any size of the body,
    /// not only the one the cut was made on. In `f64`, from the `f32`
    /// positions of the body, each vertex evaluated where it is on the body
    /// (a point of a curve inside a face stays on its segment).
    ///
    /// Does not allocate once `out` has the capacity. Never panics: a
    /// vertex that needs positions that are not there is NaN.
    pub fn positions(&self, base: &Topology, body: &[Vec3A], out: &mut Vec<DVec3>) {
        out.clear();
        out.extend(self.points.iter().map(|p| p.position_f64(base, body)));
    }

    /// The vertices of rim arc `arc`, in the order of the rim: one more
    /// than its edges, the last being the first of the next arc. Empty if
    /// there is no such arc.
    pub fn arc_vertices(&self, arc: usize) -> impl DoubleEndedIterator<Item = u32> + '_ {
        let range = match self.rim_arcs.get(arc) {
            Some(arc) if !self.rim.is_empty() => arc.rim.start as usize..arc.rim.end as usize + 1,
            _ => 0..0,
        };
        range.map(|k| self.rim[k % self.rim.len()])
    }

    /// Length of rim arc `arc` with the vertices of the piece at `pos`
    /// ([`PieceMesh::positions`]), mm.
    ///
    /// The edges are added up along the curve, also where the rim runs
    /// against it: the two pieces a seam joins, and the two lips of a dart,
    /// add the same numbers in the same order and get the same length
    /// exactly. NaN if there is no such arc or `pos` is too short.
    pub fn arc_length(&self, arc: usize, pos: &[DVec3]) -> f64 {
        self.arc_sum(arc, |a, b| {
            match (pos.get(a as usize), pos.get(b as usize)) {
                (Some(a), Some(b)) => a.distance(*b),
                _ => f64::NAN,
            }
        })
    }

    /// [`PieceMesh::arc_length`] on the flattened piece: `uv` per vertex.
    pub fn arc_length_2d(&self, arc: usize, uv: &[DVec2]) -> f64 {
        self.arc_sum(arc, |a, b| match (uv.get(a as usize), uv.get(b as usize)) {
            (Some(a), Some(b)) => a.distance(*b),
            _ => f64::NAN,
        })
    }

    /// Sum of `edge(from, to)` over the edges of rim arc `arc`, each taken
    /// in the direction of the curve and in the order of the curve.
    fn arc_sum(&self, arc: usize, edge: impl Fn(u32, u32) -> f64) -> f64 {
        let (Some(arc), false) = (self.rim_arcs.get(arc), self.rim.is_empty()) else {
            return f64::NAN;
        };
        let at = |k: u32| self.rim[k as usize % self.rim.len()];
        let mut total = 0.0;
        if arc.reversed {
            for k in arc.rim.clone().rev() {
                total += edge(at(k + 1), at(k));
            }
        } else {
            for k in arc.rim.clone() {
                total += edge(at(k), at(k + 1));
            }
        }
        total
    }

    /// The curves along rim arc `arc`: the one the arc belongs to, then
    /// those that share it, by increasing key. Empty for a free stretch and
    /// if there is no such arc.
    pub fn arc_curves(&self, arc: usize) -> impl Iterator<Item = RimCurve> + '_ {
        let arc = self.rim_arcs.get(arc).filter(|arc| arc.arc != NO_ARC);
        let owner = arc.map(|arc| RimCurve {
            curve: arc.curve,
            reversed: arc.reversed,
        });
        let sharers = arc.map_or(0..0, |arc| {
            arc.sharers.start as usize..arc.sharers.end as usize
        });
        owner
            .into_iter()
            .chain(self.sharers.get(sharers).unwrap_or(&[]).iter().copied())
    }

    /// Whether the curve with key `curve` runs along rim arc `arc`, as its
    /// own or as a sharer, and then whether the rim runs against it. "All
    /// the boundary of the piece along a line" (D37, `EdgeKey`) is the rim
    /// arcs for which this is `Some`.
    pub fn runs_along(&self, arc: usize, curve: u32) -> Option<bool> {
        self.arc_curves(arc)
            .find(|c| c.curve == curve)
            .map(|c| c.reversed)
    }

    /// For a lip of a dart, the rim arc that is the other lip: the same arc
    /// of the cut seen from its other side. `None` for any other rim arc.
    pub fn dart_mate(&self, arc: usize) -> Option<usize> {
        let lip = self.rim_arcs.get(arc)?;
        if lip.kind != RimKind::Dart {
            return None;
        }
        self.rim_arcs
            .iter()
            .position(|other| other.arc == lip.arc && other.reversed != lip.reversed)
    }

    /// Whether rim arc `arc` is a lip of a dart: a lip whose other lip
    /// ([`PieceMesh::dart_mate`]) is reached along the rim, one way round
    /// or the other, over nothing but lips. The two lips of an internal cut
    /// meet at its apex, with at most the lips of the rest of the cut
    /// between them.
    ///
    /// `false` for a lip whose other lip is across other stretches of the
    /// rim: the piece goes all the way round something (a tube, a front
    /// and a back in one piece around a side) and is on both sides of the
    /// line that opens it. That line is a **seam of the piece with
    /// itself**, not a dart: nothing of it is folded, and its two edges are
    /// on opposite sides of the pattern. `false` also for any arc that is
    /// not a lip.
    pub fn is_dart_lip(&self, arc: usize) -> bool {
        let Some(mate) = self.dart_mate(arc) else {
            return false;
        };
        let count = self.rim_arcs.len();
        let lips_only = |from: usize, to: usize| {
            let mut at = (from + 1) % count;
            while at != to && self.rim_arcs[at].kind == RimKind::Dart {
                at = (at + 1) % count;
            }
            at == to
        };
        lips_only(arc, mate) || lips_only(mate, arc)
    }

    /// Empties the vectors, keeping their buffers; the topology is left to
    /// the caller.
    pub(crate) fn reset(&mut self) {
        self.source.clear();
        self.points.clear();
        self.parent.clear();
        self.rim.clear();
        self.rim_arcs.clear();
        self.sharers.clear();
    }

    /// Empties the mesh, keeping its buffers.
    pub(crate) fn clear(&mut self) {
        self.reset();
        // An empty triangle list is always a topology.
        let _ = self.topo.rebuild(0, &[], &mut TopologyScratch::default());
    }
}

// ---------------------------------------------------------------------------
// Entry point
// ---------------------------------------------------------------------------

/// Extracts region `region` of `cut` as the mesh of a piece, in `out`. See
/// the [module docs](self).
///
/// Purely combinatorial: no positions, no tolerances. The same region gives
/// the same mesh, whatever `ws` and `out` held before; the same piece gives
/// the same shape from another cut ([`PieceMesh::same_shape`]).
///
/// Never panics. Does not allocate once `ws` and `out` have grown to the
/// size of the cut and of the piece.
///
/// Cost: linear in the faces of the region, plus one sort of its half-edges
/// for the topology.
///
/// # Errors
/// See [`PieceError`]; `out` is then empty.
pub fn extract(
    cut: &CutMesh,
    region: u32,
    ws: &mut PieceWorkspace,
    out: &mut PieceMesh,
) -> Result<(), PieceError> {
    let _span = tracing::trace_span!("piece_extract").entered();
    let result = ws.build(cut, region, out);
    if result.is_err() {
        out.clear();
    }
    result
}

/// Counts are far below 2³¹; one that is not saturates instead of wrapping
/// (and the topology then refuses the mesh).
#[inline]
fn to_u32(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

// ---------------------------------------------------------------------------
// Workspace
// ---------------------------------------------------------------------------

/// A sector of a rim vertex of the cut mesh that is a vertex of the piece.
#[derive(Debug, Clone, Copy)]
struct Sector {
    /// The rim half-edge of the cut mesh that bounds the sector clockwise.
    start: u32,
    /// The vertex of the piece.
    vertex: u32,
    /// The next sector of the same vertex of the cut mesh, or [`NO_SECTOR`].
    next: u32,
}

/// Where an edge of the rim stands on the cut.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Side {
    /// Arc of the cut, or [`NO_ARC`] on the boundary of an open surface.
    arc: u32,
    /// Index of the edge in the chain of cut edges.
    edge: u32,
    /// Whether the rim runs along the curve.
    forward: bool,
}

impl Side {
    /// Whether a new rim arc starts at `next`, the edge that follows this
    /// one along the rim: another arc, the other side of the same arc (the
    /// apex of a dart), or the same side again from its first edge (a
    /// closed arc that is the whole rim).
    fn ends_before(self, next: Self) -> bool {
        if self.arc != next.arc || self.forward != next.forward {
            return true;
        }
        if self.arc == NO_ARC {
            return false;
        }
        if self.forward {
            next.edge != self.edge.wrapping_add(1)
        } else {
            self.edge != next.edge.wrapping_add(1)
        }
    }
}

/// Buffers reused from one piece to the next: after the first piece of a
/// given size nothing here allocates. One per engine; any state left inside
/// is overwritten by the next call.
#[derive(Debug, Default)]
pub struct PieceWorkspace {
    /// Per vertex of the cut mesh: the call that wrote its slot. A slot of
    /// another call is not read, so nothing is cleared between calls.
    stamp: Vec<u32>,
    /// Per vertex of the cut mesh seen by this call: its vertex of the
    /// piece, or [`ON_RIM`] and the first of its sectors.
    slot: Vec<u32>,
    /// The call under way; never 0.
    call: u32,
    /// Per face of the piece, bit `c`: the half-edge that leaves its corner
    /// `c` is on the rim.
    rim_bits: Vec<u8>,
    /// Their triangles, in vertices of the piece.
    tris: Vec<[u32; 3]>,
    /// The sectors of the rim vertices, as lists by vertex of the cut mesh.
    sectors: Vec<Sector>,
    /// Per vertex of the piece: the rim half-edge of the piece that leaves
    /// it, or [`NONE`].
    rim_out: Vec<u32>,
    /// Per vertex of the piece: already walked.
    seen: Vec<bool>,
    /// The rim half-edges of the piece along the rim, and where each stands
    /// on the cut.
    walk: Vec<u32>,
    sides: Vec<Side>,
    /// Per edge of the rim along `walk`: a stretch starts with it.
    starts: Vec<bool>,
    /// The edges of `walk` that start the second half of a stretch divided
    /// at its corner.
    corners: Vec<u32>,
    /// Edges of the rim.
    rim_edges: u32,
    topology: TopologyScratch,
}

/// Whether `h`, a half-edge of a face of a region, is on the outline of the
/// region opened along its internal cuts: its edge is cut, or it is on the
/// boundary of the surface.
#[inline]
fn on_rim(cut: &CutMesh, h: HalfEdgeId) -> bool {
    cut.is_cut(h) || cut.topo.twin(h).is_none()
}

impl PieceWorkspace {
    /// An empty workspace.
    pub fn new() -> Self {
        Self::default()
    }

    fn build(&mut self, cut: &CutMesh, region: u32, out: &mut PieceMesh) -> Result<(), PieceError> {
        out.reset();
        let faces = cut.region_faces(region);
        if faces.is_empty() {
            return Err(PieceError::NoRegion);
        }
        let (vertex_count, face_count) = (
            cut.topo.vertex_count() as usize,
            cut.topo.face_count() as usize,
        );
        if cut.origin.len() != vertex_count
            || cut.parent.len() != face_count
            || faces.iter().any(|f| f.index() >= face_count)
        {
            return Err(PieceError::Mismatch);
        }
        self.mark_rim(cut, faces);
        self.number_vertices(cut, faces, out)?;
        self.check_disk(cut, faces)?;
        out.topo
            .rebuild(to_u32(out.source.len()), &self.tris, &mut self.topology)?;
        // What was counted is what was built.
        if out.topo.boundary_loops() != 1 || out.topo.euler_characteristic() != 1 {
            return Err(PieceError::Mismatch);
        }
        self.write_rim(cut, faces, region, out)
    }

    /// Finds the rim half-edges and marks the vertices they join: those are
    /// the vertices whose fan has to be divided.
    fn mark_rim(&mut self, cut: &CutMesh, faces: &[FaceId]) {
        let vertices = cut.topo.vertex_count() as usize;
        if self.stamp.len() < vertices {
            self.stamp.resize(vertices, 0);
            self.slot.resize(vertices, 0);
        }
        self.call = self.call.wrapping_add(1);
        if self.call == 0 {
            // Once in 2³² calls: the stamps start over.
            self.stamp.fill(0);
            self.call = 1;
        }
        self.rim_bits.clear();
        for face in faces {
            let mut bits = 0;
            for corner in 0..3_u8 {
                let h = HalfEdgeId(3 * face.0 + u32::from(corner));
                if on_rim(cut, h) {
                    bits |= 1 << corner;
                    for v in [cut.topo.origin(h), cut.topo.dest(h)] {
                        self.stamp[v.index()] = self.call;
                        self.slot[v.index()] = ON_RIM | NO_SECTOR;
                    }
                }
            }
            self.rim_bits.push(bits);
        }
    }

    /// The triangles of the piece: every corner gets the vertex of its
    /// sector, new vertices numbered as they are met.
    fn number_vertices(
        &mut self,
        cut: &CutMesh,
        faces: &[FaceId],
        out: &mut PieceMesh,
    ) -> Result<(), PieceError> {
        self.tris.clear();
        self.sectors.clear();
        self.rim_out.clear();
        self.rim_edges = 0;
        for (local, (face, &bits)) in (0_u32..).zip(faces.iter().zip(&self.rim_bits)) {
            let mut tri = [NONE; 3];
            for corner in 0..3_u8 {
                let h = HalfEdgeId(3 * face.0 + u32::from(corner));
                let v = cut.topo.origin(h).index();
                let known = self.stamp[v] == self.call;
                let id = if known && self.slot[v] & ON_RIM != 0 {
                    // A vertex on the rim: the vertex of the sector of this
                    // corner, among those of the sectors already met.
                    let start = sector_start(cut, h, bits & (1 << corner) != 0)?;
                    let head = self.slot[v] & INDEX;
                    let mut at = head;
                    let mut found = NONE;
                    while at != NO_SECTOR {
                        let sector = self.sectors[at as usize];
                        if sector.start == start {
                            found = sector.vertex;
                            break;
                        }
                        at = sector.next;
                    }
                    if found == NONE {
                        found = to_u32(out.source.len());
                        self.slot[v] = ON_RIM | (to_u32(self.sectors.len()) & INDEX);
                        self.sectors.push(Sector {
                            start,
                            vertex: found,
                            next: head,
                        });
                    }
                    found
                } else if known {
                    self.slot[v]
                } else {
                    self.stamp[v] = self.call;
                    self.slot[v] = to_u32(out.source.len()) & INDEX;
                    self.slot[v]
                };
                if id as usize == out.source.len() {
                    out.source.push(to_u32(v));
                    out.points.push(cut.origin[v]);
                    self.rim_out.push(NONE);
                }
                tri[usize::from(corner)] = id;
            }
            for corner in 0..3_u8 {
                if bits & (1 << corner) != 0 {
                    self.rim_out[tri[usize::from(corner)] as usize] = 3 * local + u32::from(corner);
                    self.rim_edges += 1;
                }
            }
            self.tris.push(tri);
            out.parent.push(cut.parent[face.index()]);
        }
        Ok(())
    }

    /// The vertex of the piece a rim half-edge of the piece arrives at.
    #[inline]
    fn dest(&self, h: u32) -> u32 {
        self.tris[(h / 3) as usize][((h % 3 + 1) % 3) as usize]
    }

    /// Counts the boundary loops and the Euler characteristic of the
    /// triangles (module docs, "Disk").
    fn check_disk(&mut self, cut: &CutMesh, faces: &[FaceId]) -> Result<(), PieceError> {
        let (vertices, rim) = (self.rim_out.len(), self.rim_edges as usize);
        // Every edge inside has two half-edges, every rim edge one:
        // 3 F = 2 E − B.
        let sides = 3 * faces.len() + rim;
        if !sides.is_multiple_of(2) {
            return Err(PieceError::Mismatch);
        }
        let edges = sides / 2;
        let euler = i64::try_from(vertices + faces.len())
            .ok()
            .zip(i64::try_from(edges).ok())
            .and_then(|(vf, e)| i32::try_from(vf - e).ok())
            .ok_or(PieceError::Mismatch)?;

        // Every vertex of the piece on the rim has one rim half-edge that
        // leaves it (its sector starts there) and one that arrives: the
        // rim half-edges are a permutation, and its cycles are the loops.
        self.seen.clear();
        self.seen.resize(vertices, false);
        let (mut loops, mut slits, mut walked) = (0_u32, 0_u32, 0_usize);
        for start in 0..vertices {
            if self.rim_out[start] == NONE || self.seen[start] {
                continue;
            }
            loops += 1;
            let mut slit = true;
            let mut at = start;
            loop {
                self.seen[at] = true;
                walked += 1;
                let h = self.rim_out[at];
                slit &= cut
                    .arc_at(cut_halfedge(faces, h))
                    .and_then(|side| cut.arcs.get(side.arc as usize))
                    .is_some_and(|arc| arc.sides[0] == arc.sides[1]);
                at = self.dest(h) as usize;
                if at == start {
                    break;
                }
                if self.rim_out[at] == NONE || self.seen[at] {
                    return Err(PieceError::Mismatch);
                }
            }
            slits += u32::from(slit);
        }
        if walked != rim {
            return Err(PieceError::Mismatch);
        }
        if loops != 1 || euler != 1 {
            // A disk has its internal cuts on its one loop: every loop of
            // lips alone is a cut that floats.
            return Err(PieceError::NotDisk {
                boundaries: loops,
                euler,
                slits,
            });
        }
        if rim < 3 {
            return Err(PieceError::SlitOnly);
        }
        Ok(())
    }

    /// The rim in order and its stretches.
    fn write_rim(
        &mut self,
        cut: &CutMesh,
        faces: &[FaceId],
        region: u32,
        out: &mut PieceMesh,
    ) -> Result<(), PieceError> {
        let count = self.rim_edges as usize;
        // One loop: walk it from any of its half-edges.
        let Some(&first) = self.rim_out.iter().find(|&&h| h != NONE) else {
            return Err(PieceError::Mismatch);
        };
        self.walk.clear();
        self.sides.clear();
        let mut h = first;
        for _ in 0..count {
            self.walk.push(h);
            self.sides.push(match cut.arc_at(cut_halfedge(faces, h)) {
                Some(side) => Side {
                    arc: side.arc,
                    edge: side.edge,
                    forward: side.forward,
                },
                None => Side {
                    arc: NO_ARC,
                    edge: 0,
                    forward: true,
                },
            });
            h = self.rim_out[self.dest(h) as usize];
        }

        // A stretch starts where the side of the cut changes, and at the
        // corner of a line that comes back (module docs).
        self.starts.clear();
        self.starts.extend(
            (0..count).map(|k| self.sides[(k + count - 1) % count].ends_before(self.sides[k])),
        );
        self.find_corners(cut, faces, &out.points);
        for &k in &self.corners {
            self.starts[k as usize] = true;
        }

        // The rim starts where a stretch starts; of those places, at the
        // smallest half-edge of the piece. A rim that is all boundary of the
        // surface has no such place and starts at its smallest half-edge.
        let starts_arc = |k: usize| self.starts[k];
        let start = (0..count)
            .filter(|&k| starts_arc(k))
            .min_by_key(|&k| self.walk[k])
            .or_else(|| (0..count).min_by_key(|&k| self.walk[k]))
            .ok_or(PieceError::Mismatch)?;

        let origin = |h: u32| self.tris[(h / 3) as usize][(h % 3) as usize];
        out.rim
            .extend((0..count).map(|k| origin(self.walk[(start + k) % count])));
        let mut from = 0;
        while from < count {
            let side = self.sides[(start + from) % count];
            let mut to = from + 1;
            while to < count && !starts_arc((start + to) % count) {
                to += 1;
            }
            let rim = to_u32(from)..to_u32(to);
            let sharers_from = to_u32(out.sharers.len());
            let arc = if side.arc == NO_ARC {
                RimArc {
                    arc: NO_ARC,
                    curve: NO_CURVE,
                    reversed: false,
                    rim,
                    kind: RimKind::Free,
                    sharers: sharers_from..sharers_from,
                }
            } else {
                let arc = cut
                    .arcs
                    .get(side.arc as usize)
                    .ok_or(PieceError::Mismatch)?;
                let reversed = !side.forward;
                // A half-edge that runs along the curve has its face on the
                // left of the curve, `sides[0]`.
                let (own, other) = (
                    arc.sides[usize::from(reversed)],
                    arc.sides[usize::from(!reversed)],
                );
                if own != region {
                    return Err(PieceError::Mismatch);
                }
                out.sharers
                    .extend(cut.arc_sharers(side.arc).iter().map(|s| RimCurve {
                        curve: s.curve,
                        // Against the curve if exactly one of the two, rim
                        // and sharer, runs against the arc.
                        reversed: reversed == s.forward,
                    }));
                RimArc {
                    arc: side.arc,
                    curve: arc.curve,
                    reversed,
                    rim,
                    kind: if own == other {
                        RimKind::Dart
                    } else {
                        RimKind::Seam { region: other }
                    },
                    sharers: sharers_from..to_u32(out.sharers.len()),
                }
            };
            out.rim_arcs.push(arc);
            from = to;
        }
        Ok(())
    }
}

/// Whether the curve with key `curve` runs along the edge of the rim that
/// stands at `side` on the cut, as the curve of its arc or as a sharer, and
/// then whether the rim runs against it there.
fn runs_against(cut: &CutMesh, side: Side, curve: u32) -> Option<bool> {
    let arc = cut.arcs.get(side.arc as usize)?;
    if arc.curve == curve {
        return Some(!side.forward);
    }
    cut.arc_sharers(side.arc)
        .iter()
        .find(|sharer| sharer.curve == curve)
        // Against the curve if exactly one of the two, rim and sharer, runs
        // against the arc.
        .map(|sharer| side.forward != sharer.forward)
}

/// Whether the edges of the rim at `a` and at `b` run along one same line
/// in the same direction: the line goes on from one to the other.
fn one_line(cut: &CutMesh, a: Side, b: Side) -> bool {
    let Some(arc) = cut.arcs.get(a.arc as usize) else {
        return false;
    };
    let along = |curve: u32| {
        let against = runs_against(cut, a, curve);
        against.is_some() && against == runs_against(cut, b, curve)
    };
    along(arc.curve)
        || cut
            .arc_sharers(a.arc)
            .iter()
            .any(|sharer| along(sharer.curve))
}

/// Where the half-edge `h` of the cut mesh stands on the cut, if it is on
/// an arc.
fn side_at(cut: &CutMesh, h: HalfEdgeId) -> Option<Side> {
    cut.arc_at(h).map(|side| Side {
        arc: side.arc,
        edge: side.edge,
        forward: side.forward,
    })
}

/// The rim half-edge of the cut mesh that follows (`forward`) or precedes
/// the rim half-edge `h` along the outline of the region of `h`: the next
/// cut edge around the vertex between the two, inside the sector of `h`.
fn rim_neighbour(cut: &CutMesh, h: HalfEdgeId, forward: bool) -> Option<HalfEdgeId> {
    let step = |h: HalfEdgeId| if forward { h.next() } else { h.prev() };
    let mut at = step(h);
    let mut turns = 0;
    while !on_rim(cut, at) {
        at = step(cut.topo.twin(at)?);
        turns += 1;
        if turns > cut.topo.face_count() {
            return None;
        }
    }
    Some(at)
}

/// For a stretch of rim whose first and last half-edges in the cut mesh
/// are `first` and `last`: whether, on the rim of the region across, the
/// edge before it and the edge after it run along one same line in the
/// same direction. That rim runs the other way: it arrives at the stretch
/// along the twin of `last` and leaves it along the twin of `first`.
fn comes_back_across(cut: &CutMesh, first: HalfEdgeId, last: HalfEdgeId) -> bool {
    let neighbour = |h: HalfEdgeId, forward: bool| {
        let twin = cut.topo.twin(h)?;
        side_at(cut, rim_neighbour(cut, twin, forward)?)
    };
    match (neighbour(last, false), neighbour(first, true)) {
        (Some(before), Some(after)) => one_line(cut, before, after),
        _ => false,
    }
}

/// The region across the edge of the rim at `side`, seen from the region
/// the rim is of; `None` on the boundary of the surface.
fn across(cut: &CutMesh, side: Side) -> Option<u32> {
    let arc = cut.arcs.get(side.arc as usize)?;
    // A half-edge that runs along the curve has its face on the left of the
    // curve, `sides[0]`.
    Some(arc.sides[usize::from(side.forward)])
}

impl PieceWorkspace {
    /// Finds the stretches of the rim that are a line which leaves another
    /// and comes back to it through one corner (module docs), and writes
    /// into `corners`, for each, the edge of `walk` that leaves the corner.
    /// `faces` are those of the region, `points` the places of the vertices
    /// of the piece.
    fn find_corners(&mut self, cut: &CutMesh, faces: &[FaceId], points: &[PathPoint]) {
        self.corners.clear();
        let count = self.sides.len();
        let Some(first) = (0..count).find(|&k| self.starts[k]) else {
            return;
        };
        let mut from = first;
        loop {
            let mut len = 1;
            while len < count && !self.starts[(from + len) % count] {
                len += 1;
            }
            if let Some(corner) = self.corner_of(cut, faces, points, from, len) {
                self.corners.push(to_u32(corner));
            }
            from = (from + len) % count;
            if from == first {
                break;
            }
        }
    }

    /// The corner of the stretch of `len` edges that starts at edge `from`
    /// of `walk`, as the edge that leaves it, if the stretch is to be
    /// divided there.
    fn corner_of(
        &self,
        cut: &CutMesh,
        faces: &[FaceId],
        points: &[PathPoint],
        from: usize,
        len: usize,
    ) -> Option<usize> {
        let count = self.sides.len();
        // Two edges at least, and a stretch before and one after that are
        // not this one.
        if len < 2 || len >= count {
            return None;
        }
        let side = self.sides[from];
        let (before, after) = (
            self.sides[(from + count - 1) % count],
            self.sides[(from + len) % count],
        );
        let other = across(cut, side)?;
        let own = cut.arcs.get(side.arc as usize)?.sides[usize::from(!side.forward)];
        if other == own {
            return None;
        }
        let h = |k: usize| cut_halfedge(faces, self.walk[(from + k) % count]);
        // A loop from a junction back to it has no line to come back to on
        // its inside, where it is the whole rim.
        if cut.topo.origin(h(0)) == cut.topo.dest(h(len - 1)) {
            return None;
        }
        // The line comes back to the line it left: seen from here, or from
        // the region across.
        if !one_line(cut, before, after) && !comes_back_across(cut, h(0), h(len - 1)) {
            return None;
        }
        // Nothing else of the rim borders that region.
        let alone =
            (len..count).all(|k| across(cut, self.sides[(from + k) % count]) != Some(other));
        if !alone {
            return None;
        }
        if cut.arc_nodes_known(side.arc) {
            // The nodes of the line inside the stretch where it turns
            // back. The vertex an edge of the rim starts from is where an
            // edge of the arc starts, in the direction of the curve: that
            // edge if the rim runs along the curve, the next if against.
            let turns_back = |k: &usize| {
                let side = self.sides[(from + k) % count];
                let edge = side.edge + u32::from(!side.forward);
                cut.arc_node(edge)
                    .is_some_and(|turn| turn >= CORNER_TURN_MIN_DEG)
            };
            let mut corners = (1..len).filter(turns_back);
            return match (corners.next(), corners.next()) {
                (Some(k), None) => Some((from + k) % count),
                _ => None,
            };
        }
        // The nodes are not known: the vertices inside the stretch (the
        // origins of its edges but the first) that are inside a face.
        let origin = |k: usize| {
            let h = self.walk[(from + k) % count];
            self.tris[(h / 3) as usize][(h % 3) as usize]
        };
        let is_node =
            |k: &usize| matches!(points.get(origin(*k) as usize), Some(PathPoint::Face(_)));
        let mut nodes = (1..len).filter(is_node);
        match (nodes.next(), nodes.next()) {
            (Some(k), None) => Some((from + k) % count),
            _ => None,
        }
    }
}

/// The half-edge of the cut mesh that half-edge `h` of the piece is: the
/// same corner of the same face of the region.
#[inline]
fn cut_halfedge(faces: &[FaceId], h: u32) -> HalfEdgeId {
    HalfEdgeId(3 * faces[(h / 3) as usize].0 + h % 3)
}

/// The rim half-edge of the cut mesh that bounds clockwise the sector of the
/// corner `h` leaves; `rim` says whether `h` itself is on the rim.
///
/// Turning clockwise around the vertex (seen from outside, where the faces
/// are counter-clockwise), the half-edge that leaves it in the next face is
/// the one after the twin of `h`. The vertex is on the rim, so a cut edge
/// or the boundary of the surface is met before the turn is complete.
fn sector_start(cut: &CutMesh, h: HalfEdgeId, rim: bool) -> Result<u32, PieceError> {
    let mut h = h;
    let mut rim = rim;
    let mut turns = 0;
    while !rim {
        // Not on the rim: not on the boundary of the surface.
        let twin = cut.topo.twin(h).ok_or(PieceError::Mismatch)?;
        h = twin.next();
        rim = on_rim(cut, h);
        turns += 1;
        if turns > cut.topo.face_count() {
            return Err(PieceError::Mismatch);
        }
    }
    Ok(h.0)
}
