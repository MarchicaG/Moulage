//! Overlay of the curves on the faces of the body (D30, step 1).
//!
//! The curves are polylines whose every segment lies in one face. The overlay
//! turns them into a planar graph on the surface: **nodes** (each place once)
//! and **arcs** between nodes, such that two arcs never meet except at a node
//! they share. That is what the triangulation of the next step needs: with
//! this guarantee a constrained Delaunay triangulation of a face can take
//! every arc as a constraint and none can fail.
//!
//! # Nodes
//!
//! Every point of a path is a node, and two points are the same node exactly
//! when they are equal bit for bit as [`PathPoint`]s (after the rounding
//! below): a vertex, a point of an edge, a point inside a face. So curves
//! that share a node of the document, or pass through the same vertex, meet
//! in one node. Nodes are numbered in the order of
//! their key: vertices by id, then edge points by edge and parameter, then
//! face points by face, `u`, `v` (the order of the geodesics' canonical
//! direction, M2-T03). The nodes on one edge are therefore consecutive and in
//! increasing parameter. After the points of the paths come the **crossing
//! nodes**, where two curves cross without a shared point, in increasing
//! face.
//!
//! # Exact coordinates
//!
//! Inside a face everything is decided in the barycentric frame `(u, v)` of
//! the face, in `f64` ([`point_uv`]): corner 0 is `(0, 0)`, corner 1 `(1, 0)`,
//! corner 2 `(0, 1)`. The frame does not depend on the size of the body, so
//! the same curves give the same graph at every size. The three sides are
//! exact in it:
//!
//! - a point of the side from corner 0 to corner 1 is `(s, 0)`, one of the
//!   side from corner 2 to corner 0 is `(0, 1 - s)`: a coordinate is exactly
//!   zero;
//! - a point of the side from corner 1 to corner 2 is `(1 - s, s)`. Edge
//!   parameters are rounded to multiples of 2⁻⁵³ ([`EDGE_PARAM_STEPS`]), for
//!   which `1 - s` is computed without error: `u + v` is exactly 1, and the
//!   point is the same seen from the two faces of the edge (one sees `s`,
//!   the other `1 - s`).
//!
//! So a segment between two points of the closed triangle that are not on
//! the same side runs strictly inside the triangle, in exact arithmetic: it
//! meets the boundary only at its ends. Segments along an edge are handled
//! on the edge, in one dimension (comparisons of parameters, which are
//! exact); everything else is handled face by face with
//! [`mou_math::orient2d`], whose sign is the sign of the exact determinant.
//! No decision uses a tolerance.
//!
//! # Crossings
//!
//! Where two curves cross inside a face the crossing point is computed in
//! floating point and becomes a node, at `f64` coordinates of the face
//! ([`Overlay::node_uv`]); the two segments are split there. The rounding of
//! the point moves it by a few parts in 10¹⁶ of the face, so the two halves
//! of a segment are no longer exactly aligned. Nothing relies on that: after
//! every split the arcs of the face are compared again, pair by pair, until
//! one whole pass finds every pair either apart or joined at a shared node.
//! The guarantee on the output is what that last pass has checked, with
//! exact predicates, on the very coordinates [`Overlay::node_uv`] returns. If
//! the passes do not settle (crossings piled within the rounding of an `f64`
//! of each other) one curve is declared [`CurveDefect::Unsplittable`] and
//! left out.
//!
//! **A crossing node has two descriptions.** Its exact place is the `f64`
//! pair of [`Overlay::node_uv`], which the triangulation must use. Its
//! [`PathPoint`] in [`Overlay::node_points`] is that pair rounded to `f32`,
//! good for positions on the body and nothing else: it is a
//! `PathPoint::Face` of the right face but need not be canonical (it can be
//! closer to the boundary than `BARY_SNAP`, or on it), and two crossings
//! closer than an `f32` can tell apart have the same one. An `f32` cannot do
//! better: a curve that passes a hundredth of a micron from a corner of
//! another crosses it twice within one `f32` step. Snapping the node onto
//! the edge instead would move two curves onto a mesh edge they do not
//! touch.
//!
//! # Curves that run together
//!
//! Two curves may share a stretch: the shortest paths from one node to two
//! targets close to each other coincide up to a vertex and part there (a
//! dart drawn as a V, two seams from one point), and lines through the same
//! two vertices share what lies between. A stretch between two nodes that
//! several curves run along is **one arc**, written once: it belongs to the
//! curve with the smallest key (the oldest line), in the direction of that
//! curve. The other curves do not get an arc of their own there; what they
//! would have got is listed apart ([`Overlay::shared_arcs`],
//! [`Overlay::sharers`]), each in the direction of its own curve, so that
//! whoever needs every curve of a seam can find them.
//!
//! What counts as the same stretch is decided on the nodes, without a
//! tolerance. Along a mesh edge the stretches between consecutive nodes of
//! the edge are compared, so any two curves that run along the edge share
//! exactly what they have in common. Inside a face two segments are the same
//! stretch when they join the same two nodes. The curves have to be equal
//! bit for bit where they run together, which is what the curve evaluator
//! guarantees for its geodesics (`mou-geodesic`, "One stretch, one way").
//!
//! # Defects (D31)
//!
//! Found in this order, each on the curves the previous ones left:
//! 1. [`CurveDefect::Invalid`]: the path is not a valid path of the topology;
//! 2. [`CurveDefect::SelfContact`]: the curve is not simple;
//! 3. [`CurveDefect::Overlap`], first form: inside a face a segment of the
//!    curve lies on a segment of an older curve for a part of it only. No
//!    two traced lines do that (it takes three nodes of two curves exactly
//!    on one line inside a face); the younger curve is left out;
//! 4. [`CurveDefect::Unsplittable`]: see above;
//! 5. [`CurveDefect::Overlap`], second form: the curve has no arc of its
//!    own. Every stretch of it runs along older curves: a line drawn twice,
//!    or one drawn over stretches of two or more older lines. It adds
//!    nothing to the graph, so leaving it out changes no arc.
//!
//! Defective curves are removed and the overlay is the one of the others. An
//! overlap is never the fault of the older curve: drawing a line cannot stop
//! a line that was there from cutting.
//!
//! Contacts between different curves that are *not* defects: a shared node
//! (anywhere: vertex, edge or face), a crossing, an end of one curve on a
//! segment of another (a T), a point of one curve on a mesh edge another
//! curve runs along, a stretch they run along together.
//!
//! # Determinism
//!
//! The output is a function of the topology and of the curves in the order
//! given: no hashing, every list in a declared order.

// Exact comparisons of coordinates are the point of this module.
#![allow(clippy::float_cmp)]

use std::ops::Range;

use glam::DVec2;
use mou_math::orient2d;

use super::{CurveDefect, CutCurve, CutWorkspace};
use crate::ids::{EdgeId, FaceId, VertexId};
use crate::path::{PathError, PathPoint, SurfacePath};
use crate::surface_point::SurfacePoint;
use crate::topology::Topology;

/// "No value" in the `u32` tables.
const NONE: u32 = u32::MAX;

/// 2⁵³. Edge parameters are rounded to multiples of its inverse: for those,
/// and only for those, `1 - t` is exact for every `t` in (0, 1) (Sterbenz for
/// `t >= 1/2`; below, `1 - t` is a multiple of 2⁻⁵³ under 1 and fits in the
/// 53 bits of the significand).
pub const EDGE_PARAM_STEPS: f64 = 9_007_199_254_740_992.0;

/// Passes over the arcs of one face before the crossings are declared
/// impossible to write. A crossing settles in two passes (split, check);
/// each further pass means that a rounding created a new contact.
const MAX_SPLIT_PASSES: u32 = 16;

/// Arcs in one face beyond which the splitting stops. Out of reach for
/// curves a person draws (a face of the body is a few millimetres wide); it
/// bounds the time of the quadratic passes on hostile input.
const MAX_FACE_ARCS: usize = 4096;

/// How many times a computed crossing that fell on the side `u + v = 1`, or
/// beyond it, is moved one step of an `f64` back inside.
const INSIDE_NUDGES: u32 = 4;

// ---------------------------------------------------------------------------
// Public types
// ---------------------------------------------------------------------------

/// A piece of a curve between two nodes, with no node in between.
///
/// Where several curves run together the arc is of the curve with the
/// smallest key; see [`Overlay::sharers`] for the others.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OverlayArc {
    /// The two nodes, in the direction of the curve.
    pub a: u32,
    pub b: u32,
    /// Key of the curve ([`CutCurve::key`]).
    pub curve: u32,
    /// Which segment of the curve's path the arc is a piece of: the index of
    /// the path point the segment starts from.
    pub segment: u32,
}

/// The curves as a planar graph on the surface. See the [module docs](self).
///
/// Reused from one call of [`overlay`] to the next: once it has grown to the
/// size of the cut it does not allocate.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Overlay {
    nodes: Nodes,
    tables: Tables,
    defects: Vec<(u32, CurveDefect)>,
    lines: LineNodes,
}

/// The nodes of the lines the curves are ([`overlay_with_nodes`]): for each
/// curve whose nodes were given, which points of its path they are.
#[derive(Debug, Clone, Default, PartialEq)]
struct LineNodes {
    /// Key of each such curve, increasing, and where its nodes start in
    /// `points` (one entry more than curves).
    keys: Vec<u32>,
    first: Vec<u32>,
    /// Indices into the points of the path, increasing within a curve.
    points: Vec<u32>,
}

impl LineNodes {
    fn clear(&mut self) {
        self.keys.clear();
        self.first.clear();
        self.points.clear();
    }

    /// Sets the nodes of `curves`, one list per curve; a curve without a
    /// list has no known nodes. An index one past the last point of a
    /// closed path is its first point again, as in the node indices of a
    /// curve evaluator.
    fn set(&mut self, curves: &[CutCurve<'_>], nodes: &[&[u32]]) {
        self.clear();
        // Curve after curve in increasing key (between equal keys, the
        // first given); `first` holds the indices of the curves meanwhile.
        self.first.extend(0..to_u32(curves.len().min(nodes.len())));
        self.first
            .sort_unstable_by_key(|&index| (curves[index as usize].key, index));
        self.first.dedup_by_key(|index| curves[*index as usize].key);
        for slot in 0..self.first.len() {
            let index = self.first[slot] as usize;
            let (curve, list) = (&curves[index], nodes[index]);
            let count = to_u32(curve.path.points.len());
            let start = self.points.len();
            self.keys.push(curve.key);
            self.first[slot] = to_u32(start);
            self.points.extend(list.iter().filter_map(|&point| {
                let wrapped = curve.path.closed && point == count;
                let point = if wrapped { 0 } else { point };
                (point < count).then_some(point)
            }));
            self.points[start..].sort_unstable();
        }
        self.first.push(to_u32(self.points.len()));
    }

    /// Whether point `point` of the path of the curve with key `curve` is
    /// a node of its line; `None` if the nodes of that curve are not known.
    fn is_node(&self, curve: u32, point: u32) -> Option<bool> {
        let slot = self.keys.binary_search(&curve).ok()?;
        let (start, end) = (self.first[slot] as usize, self.first[slot + 1] as usize);
        Some(self.points[start..end].binary_search(&point).is_ok())
    }
}

/// The nodes: first those that are points of the paths, sorted by key, then
/// the crossings.
#[derive(Debug, Clone, Default, PartialEq)]
struct Nodes {
    points: Vec<PathPoint>,
    /// Keys of the path nodes, increasing.
    keys: Vec<u128>,
    /// Exact coordinates of the crossing nodes in their face, in the order
    /// of the nodes after the path nodes.
    crossings: Vec<DVec2>,
    /// Index of the first node on an edge, and of the first inside a face.
    first_edge: u32,
    first_face: u32,
}

/// Arcs by face and by edge.
#[derive(Debug, Clone, Default, PartialEq)]
struct Tables {
    /// Faces with arcs inside, increasing, and where the arcs of each start
    /// in `face_arcs` (one entry more than faces).
    faces: Vec<FaceId>,
    face_first: Vec<u32>,
    face_arcs: Vec<OverlayArc>,
    /// Edges with nodes or arcs on them, increasing; per edge the range of
    /// its nodes and where its arcs start in `edge_arcs` (one entry more).
    edges: Vec<EdgeId>,
    edge_nodes: Vec<[u32; 2]>,
    edge_first: Vec<u32>,
    edge_arcs: Vec<OverlayArc>,
    /// What the curves that run along an arc of an older curve would have
    /// as their own arc there, sorted by the two nodes (smaller first), then
    /// by curve and segment.
    shared: Vec<OverlayArc>,
    /// Per face and per half-edge of the topology: index into `faces` and
    /// `edges`, or [`NONE`]. Only the entries of the listed faces and edges
    /// are ever set, and they are cleared one by one.
    face_slot: Vec<u32>,
    edge_slot: Vec<u32>,
}

impl Overlay {
    /// An empty overlay.
    pub fn new() -> Self {
        Self::default()
    }

    /// The curves that were left out, in the order of the curves given, each
    /// with its key and the reason. At most one entry per curve.
    pub fn defects(&self) -> &[(u32, CurveDefect)] {
        &self.defects
    }

    /// Whether point `point` of the path of the curve with key `curve` is a
    /// node of the line the curve is: one of the points the user placed,
    /// where a taut line may turn. `None` if the overlay was not told the
    /// nodes of that curve ([`overlay`] knows none, [`overlay_with_nodes`]
    /// those it is given).
    pub fn line_node(&self, curve: u32, point: u32) -> Option<bool> {
        self.lines.is_node(curve, point)
    }

    /// Number of nodes.
    pub fn node_count(&self) -> u32 {
        to_u32(self.nodes.points.len())
    }

    /// Where every node is. See the [module docs](self) for the order.
    ///
    /// The path nodes are valid, canonical points of the topology, with edge
    /// parameters that are multiples of 2⁻⁵³, and no two are equal. For a
    /// crossing node (index from [`Overlay::path_node_count`] on) the point
    /// is only the `f32` rounding of [`Overlay::node_uv`], to compute a
    /// position from: see the [module docs](self).
    pub fn node_points(&self) -> &[PathPoint] {
        &self.nodes.points
    }

    /// Number of nodes that are points of the paths; the nodes after them
    /// are crossings.
    pub fn path_node_count(&self) -> u32 {
        to_u32(self.nodes.keys.len())
    }

    /// The node at `point`, if a curve that cuts has a point there. Crossing
    /// nodes are not found: they are not points of a path. `O(log n)`.
    pub fn find_node(&self, topo: &Topology, point: &PathPoint) -> Option<u32> {
        let in_range = match *point {
            PathPoint::Vertex(_) | PathPoint::Face(_) => true,
            PathPoint::Edge { edge, .. } => edge.0 < topo.halfedge_count(),
        };
        if !in_range {
            return None;
        }
        let key = node_key(topo, point);
        self.nodes.keys.binary_search(&key).ok().map(to_u32)
    }

    /// Exact coordinates of `node` in the frame of `face`: [`point_uv`] of
    /// its point for a path node, the `f64` place of the crossing for a
    /// crossing node (strictly inside its face, and on no other). `None` if
    /// the node does not exist or is not on the face.
    ///
    /// These are the coordinates the guarantee of [`Overlay::face_arcs`] is
    /// stated in; in a face, distinct nodes have distinct coordinates.
    pub fn node_uv(&self, topo: &Topology, node: u32, face: FaceId) -> Option<DVec2> {
        let point = self.nodes.points.get(node as usize)?;
        match (node as usize).checked_sub(self.nodes.keys.len()) {
            None => point_uv(topo, point, face),
            Some(crossing) => match *point {
                PathPoint::Face(p) if p.face == face => self.nodes.crossings.get(crossing).copied(),
                _ => None,
            },
        }
    }

    /// The faces that have arcs inside them, in increasing order.
    pub fn faces(&self) -> &[FaceId] {
        &self.tables.faces
    }

    /// The arcs inside `face`: pieces of segments that are not along one of
    /// its edges. Their ends are nodes on the face (inside, on an edge or on
    /// a corner) and the arcs touch the boundary of the face only there.
    ///
    /// **Guarantee**: in the coordinates of [`Overlay::node_uv`], two arcs of
    /// a face have no common point other than a node they share, and no two
    /// arcs join the same two nodes.
    ///
    /// Order: by curve (as given), then by segment; the pieces of one
    /// segment follow each other from its start to its end. `O(1)`.
    pub fn face_arcs(&self, face: FaceId) -> &[OverlayArc] {
        let t = &self.tables;
        let Some(&slot) = t.face_slot.get(face.index()) else {
            return &[];
        };
        if slot == NONE {
            return &[];
        }
        let slot = slot as usize;
        &t.face_arcs[t.face_first[slot] as usize..t.face_first[slot + 1] as usize]
    }

    /// The edges that carry a node strictly inside them or an arc along
    /// them, in increasing order.
    pub fn edges(&self) -> &[EdgeId] {
        &self.tables.edges
    }

    /// The nodes strictly inside `edge`, in increasing parameter: a range of
    /// node indices. Both faces of the edge must be split at each of them,
    /// also the face no curve enters there. `O(1)`.
    pub fn edge_nodes(&self, edge: EdgeId) -> Range<u32> {
        match self.edge_slot(edge) {
            Some(slot) => {
                let [first, end] = self.tables.edge_nodes[slot];
                first..end
            }
            None => 0..0,
        }
    }

    /// The arcs along `edge`, in increasing parameter of the edge. Each joins
    /// two consecutive places of the edge (its two vertices and the nodes of
    /// [`Overlay::edge_nodes`]), written in the direction of its curve; two
    /// arcs never cover the same stretch. The pieces of one segment are in
    /// this order too, but need not follow each other: where an older curve
    /// runs along a part of the segment, the arc there is of that curve.
    /// `O(1)`.
    pub fn edge_arcs(&self, edge: EdgeId) -> &[OverlayArc] {
        let t = &self.tables;
        match self.edge_slot(edge) {
            Some(slot) => {
                &t.edge_arcs[t.edge_first[slot] as usize..t.edge_first[slot + 1] as usize]
            }
            None => &[],
        }
    }

    /// Number of arcs, inside faces and along edges. Each stretch counts
    /// once, however many curves run along it.
    pub fn arc_count(&self) -> u32 {
        to_u32(self.tables.face_arcs.len() + self.tables.edge_arcs.len())
    }

    /// Where curves run together (see the [module docs](self)): for every
    /// arc and every curve that runs along it without owning it, the arc
    /// that curve would have had. Same two nodes as an arc of
    /// [`Overlay::face_arcs`] or [`Overlay::edge_arcs`], written in the
    /// direction of its own curve, with its own key and segment.
    ///
    /// Sorted by the two nodes (the smaller first), then by curve and
    /// segment. Empty when no two curves share a stretch.
    pub fn shared_arcs(&self) -> &[OverlayArc] {
        &self.tables.shared
    }

    /// The curves that run along the arc between nodes `a` and `b` (in
    /// either order) besides the one the arc belongs to: the entries of
    /// [`Overlay::shared_arcs`] for those two nodes, in increasing key.
    /// Empty for an arc of one curve alone, which is nearly all of them.
    /// `O(log n)`.
    pub fn sharers(&self, a: u32, b: u32) -> &[OverlayArc] {
        let ends = (a.min(b), a.max(b));
        let shared = &self.tables.shared;
        let first = shared.partition_point(|arc| arc_ends(arc) < ends);
        let count = shared[first..]
            .iter()
            .take_while(|arc| arc_ends(arc) == ends)
            .count();
        &shared[first..first + count]
    }

    fn edge_slot(&self, edge: EdgeId) -> Option<usize> {
        let slot = *self.tables.edge_slot.get(edge.index())?;
        (slot != NONE).then_some(slot as usize)
    }

    /// Empties the overlay and fits the slot tables to `topo`.
    fn reset(&mut self, topo: &Topology) {
        self.nodes.clear();
        self.tables.reset(topo);
    }
}

impl Nodes {
    fn clear(&mut self) {
        self.points.clear();
        self.keys.clear();
        self.crossings.clear();
        self.first_edge = 0;
        self.first_face = 0;
    }
}

impl Tables {
    fn reset(&mut self, topo: &Topology) {
        let faces = topo.face_count() as usize;
        let halfedges = topo.halfedge_count() as usize;
        if self.face_slot.len() == faces && self.edge_slot.len() == halfedges {
            // Same topology as last time: undo only what was set.
            for face in &self.faces {
                self.face_slot[face.index()] = NONE;
            }
            for edge in &self.edges {
                self.edge_slot[edge.index()] = NONE;
            }
        } else {
            self.face_slot.clear();
            self.face_slot.resize(faces, NONE);
            self.edge_slot.clear();
            self.edge_slot.resize(halfedges, NONE);
        }
        self.faces.clear();
        self.face_first.clear();
        self.face_arcs.clear();
        self.edges.clear();
        self.edge_nodes.clear();
        self.edge_first.clear();
        self.edge_arcs.clear();
        self.shared.clear();
    }

    /// Closes the two offset lists once every face and edge is written, and
    /// puts the shared arcs in their order.
    fn finish(&mut self) {
        self.face_first.push(to_u32(self.face_arcs.len()));
        self.edge_first.push(to_u32(self.edge_arcs.len()));
        self.shared
            .sort_unstable_by_key(|arc| (arc_ends(arc), arc.curve, arc.segment, arc.a));
    }
}

/// The two nodes of an arc, the smaller first: what names the stretch,
/// whichever way a curve runs along it.
#[inline]
fn arc_ends(arc: &OverlayArc) -> (u32, u32) {
    (arc.a.min(arc.b), arc.a.max(arc.b))
}

// ---------------------------------------------------------------------------
// Entry points
// ---------------------------------------------------------------------------

/// Overlays `curves` on `topo`: the result, in `out`, is the planar graph of
/// the curves that cut and the list of those that do not
/// ([`Overlay::defects`]). See the [module docs](self).
///
/// Never panics, whatever the paths hold. The positions of the body do not
/// enter: the overlay is the same at every size for the same paths.
///
/// Cost: one sort of the path points and one of the segments; quadratic only
/// in the number of segments that share a face. A defect costs one more
/// round over the curves that are left.
pub fn overlay(topo: &Topology, curves: &[CutCurve<'_>], ws: &mut CutWorkspace, out: &mut Overlay) {
    overlay_with_nodes(topo, curves, &[], ws, out);
}

/// [`overlay`], told which points of each path are the **nodes** of its
/// line: `nodes[i]` are indices into the points of `curves[i].path` (the
/// `node_index` of a curve evaluator; an index one past the end of a closed
/// path is its first point). A curve past the end of `nodes` has no known
/// nodes.
///
/// The overlay itself is the same with or without them. The nodes travel
/// with it to the cut mesh ([`CutMesh::arc_node`](super::CutMesh::arc_node)),
/// where a line that turns back at a node is two edges of a piece with a
/// corner between them (a dart drawn as a V with one line). The points of
/// a path do not say which of them are nodes: a node may be on a vertex of
/// the body (a landmark), on an edge or inside a face, as any other point.
///
/// Allocates nothing once the overlay has held as many nodes.
pub fn overlay_with_nodes(
    topo: &Topology,
    curves: &[CutCurve<'_>],
    nodes: &[&[u32]],
    ws: &mut CutWorkspace,
    out: &mut Overlay,
) {
    let _span = tracing::trace_span!("cut_overlay").entered();
    out.lines.set(curves, nodes);
    let scratch = &mut ws.overlay;
    scratch.begin(curves.len());
    for (index, curve) in curves.iter().enumerate() {
        if let Err(error) = curve.path.validate(topo) {
            scratch.drop_curve(index, invalid(error));
        }
    }
    // Every round but the last drops at least one curve.
    loop {
        out.reset(topo);
        scratch.build(topo, curves, &mut out.nodes);
        scratch.edge_pass(curves, &out.nodes, Some(&mut out.tables));
        scratch.face_pass(topo, curves, &mut out.nodes, Some(&mut out.tables));
        out.tables.finish();
        if !scratch.settle() {
            break;
        }
    }
    out.defects.clear();
    for (curve, defect) in curves.iter().zip(&scratch.defect) {
        if let Some(defect) = *defect {
            out.defects.push((curve.key, defect));
        }
    }
}

/// [`SurfacePath::check_simple`]: the overlay of one path alone, stopped
/// before anything is split.
pub(crate) fn check_simple(
    path: &SurfacePath,
    topo: &Topology,
    ws: &mut CutWorkspace,
) -> Result<(), CurveDefect> {
    path.validate(topo).map_err(invalid)?;
    let scratch = &mut ws.overlay;
    let curves = [CutCurve { key: 0, path }];
    scratch.begin(1);
    let mut nodes = std::mem::take(&mut scratch.nodes);
    nodes.clear();
    scratch.build(topo, &curves, &mut nodes);
    scratch.edge_pass(&curves, &nodes, None);
    scratch.face_pass(topo, &curves, &mut nodes, None);
    scratch.nodes = nodes;
    scratch.settle();
    match scratch.defect.first().copied().flatten() {
        Some(defect) => Err(defect),
        None => Ok(()),
    }
}

/// Exact coordinates `(u, v)` of `point` in the barycentric frame of `face`
/// (corner 0 at the origin, corner 1 at `(1, 0)`, corner 2 at `(0, 1)`);
/// `None` if the point is not on the face.
///
/// For the points of an [`Overlay`] the result is exact: a point of a side
/// has a coordinate equal to zero or `u + v` equal to one, without rounding
/// (the edge parameters of the nodes are multiples of 2⁻⁵³). The ids of the
/// point must be in range for `topo`, as they are for a node or for a point
/// of a valid path.
pub fn point_uv(topo: &Topology, point: &PathPoint, face: FaceId) -> Option<DVec2> {
    if face.0 >= topo.face_count() {
        return None;
    }
    match *point {
        PathPoint::Vertex(v) => Some(match topo.corner_of(face, v)? {
            0 => DVec2::new(0.0, 0.0),
            1 => DVec2::new(1.0, 0.0),
            _ => DVec2::new(0.0, 1.0),
        }),
        PathPoint::Edge { edge, t } => {
            let h = edge.halfedge();
            let (corner, s) = if h.face() == face {
                (h.corner(), t)
            } else {
                let twin = topo.twin(h).filter(|twin| twin.face() == face)?;
                (twin.corner(), 1.0 - t)
            };
            Some(match corner {
                0 => DVec2::new(s, 0.0),
                1 => DVec2::new(1.0 - s, s),
                _ => DVec2::new(0.0, 1.0 - s),
            })
        }
        PathPoint::Face(p) => {
            (p.face == face).then(|| DVec2::new(f64::from(p.uv[0]), f64::from(p.uv[1])))
        }
    }
}

/// The defect of a path that does not validate.
fn invalid(error: PathError) -> CurveDefect {
    let index = match error {
        PathError::OutOfRange { index }
        | PathError::NonCanonicalEdge { index }
        | PathError::EdgeParameter { index }
        | PathError::NotInsideFace { index }
        | PathError::DuplicatePoint { index }
        | PathError::NoCommonFace { index } => index,
        PathError::ClosedTooShort => 0,
    };
    CurveDefect::Invalid {
        point: to_u32(index),
    }
}

/// Counts of points, nodes and arcs are far below 2³²; one that is not
/// saturates instead of wrapping.
#[inline]
fn to_u32(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

// ---------------------------------------------------------------------------
// Node keys
// ---------------------------------------------------------------------------

/// A key is `kind` (vertex 0, edge 1, face 2) in the bits from 96, the id of
/// the vertex, edge or face in the bits from 64, and below them the edge
/// parameter (the 64 bits of the `f64`) or `u` and `v` (the 32 bits of each
/// `f32`). The parameters are positive, where the order of the bits of a
/// float is the order of its value: keys sort by kind, id, parameters.
const KEY_EDGE: u128 = 1 << 96;
const KEY_FACE: u128 = 2 << 96;

/// `t` rounded to the nearest multiple of 2⁻⁵³. The scaling by a power of two
/// and the rounding to an integer are exact; from 1/2 up every `f64` already
/// is such a multiple.
#[inline]
fn round_edge_param(t: f64) -> f64 {
    (t * EDGE_PARAM_STEPS).round() / EDGE_PARAM_STEPS
}

#[inline]
fn vertex_key(v: VertexId) -> u128 {
    u128::from(v.0) << 64
}

/// The key of the node at `point`. An edge parameter that rounds to an end
/// of the edge gives the vertex there (parameters below 2⁻⁵⁴, which no
/// geodesic produces). The ids must be in range.
fn node_key(topo: &Topology, point: &PathPoint) -> u128 {
    match *point {
        PathPoint::Vertex(v) => vertex_key(v),
        PathPoint::Edge { edge, t } => {
            let t = round_edge_param(t);
            if t <= 0.0 {
                vertex_key(topo.edge_vertices(edge)[0])
            } else if t >= 1.0 {
                vertex_key(topo.edge_vertices(edge)[1])
            } else {
                KEY_EDGE | u128::from(edge.0) << 64 | u128::from(t.to_bits())
            }
        }
        PathPoint::Face(p) => {
            KEY_FACE
                | u128::from(p.face.0) << 64
                | u128::from(p.uv[0].to_bits()) << 32
                | u128::from(p.uv[1].to_bits())
        }
    }
}

/// The vertex, edge or face id of a key.
// Keeps bits 64..96.
#[allow(clippy::cast_possible_truncation)]
#[inline]
fn key_id(key: u128) -> u32 {
    (key >> 64) as u32
}

/// The edge parameter of the key of an edge node.
// Keeps the low 64 bits.
#[allow(clippy::cast_possible_truncation)]
#[inline]
fn key_param(key: u128) -> f64 {
    f64::from_bits(key as u64)
}

/// The point a key stands for.
// Each cast keeps the 32 bits it is meant to.
#[allow(clippy::cast_possible_truncation)]
fn key_point(key: u128) -> PathPoint {
    let id = key_id(key);
    match key >> 96 {
        0 => PathPoint::Vertex(VertexId(id)),
        1 => PathPoint::Edge {
            edge: EdgeId(id),
            t: key_param(key),
        },
        _ => PathPoint::Face(SurfacePoint {
            face: FaceId(id),
            uv: [
                f32::from_bits((key >> 32) as u32),
                f32::from_bits(key as u32),
            ],
        }),
    }
}

// ---------------------------------------------------------------------------
// Workspace
// ---------------------------------------------------------------------------

/// One use of a node: point `point` of curve `curve` (an index into the
/// curves given). Sorted by key, then curve, then point.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Use {
    key: u128,
    curve: u32,
    point: u32,
}

/// A segment along an edge: the stretch `lo..hi` of the edge's parameter.
#[derive(Debug, Clone, Copy)]
struct Span {
    edge: u32,
    lo: f64,
    hi: f64,
    node_lo: u32,
    node_hi: u32,
    curve: u32,
    segment: u32,
    /// Whether the curve runs from `lo` to `hi`.
    forward: bool,
}

/// A segment inside a face: its ends are not on a common edge.
#[derive(Debug, Clone, Copy)]
struct FaceSeg {
    face: u32,
    curve: u32,
    segment: u32,
    a: u32,
    b: u32,
}

/// An arc of the face being worked on, with the coordinates of its ends.
///
/// The arcs start as the **stretches** of the face: its segments, those
/// that join the same two nodes counted once, as a segment of the curve
/// with the smallest key among them. The other curves of a stretch are in
/// the list of [`Rider`]s.
#[derive(Debug, Clone, Copy)]
struct LocalArc {
    a: u32,
    b: u32,
    pa: DVec2,
    pb: DVec2,
    curve: u32,
    segment: u32,
    /// Index, among the stretches of the face, of the one this is a piece
    /// of.
    source: u32,
    /// Already written to the output.
    written: bool,
}

/// A segment that joins the same two nodes as a segment of an older curve
/// in its face: it rides on the stretch of that curve.
#[derive(Debug, Clone, Copy)]
struct Rider {
    /// The stretch: its index among those of the face.
    stretch: u32,
    curve: u32,
    segment: u32,
    /// Whether it runs the way the stretch does.
    forward: bool,
}

/// What the passes found wrong, per curve; [`NONE`] where nothing.
#[derive(Debug, Default)]
struct Hits {
    /// Keys of the curves, for the `other` of an overlap.
    keys: Vec<u32>,
    /// A segment that is in no face: the index of its first point. Cannot
    /// happen for a path that validates; kept so that it could never panic.
    broken: Vec<u32>,
    /// Smallest point index of a self contact.
    self_at: Vec<u32>,
    /// Smallest `[key of the other curve, point]` of a segment that lies on
    /// a part of a segment of an older curve, inside a face.
    overlap: Vec<[u32; 2]>,
    /// Smallest face where the splitting gave up on this curve.
    unsplit: Vec<u32>,
    /// Whether the curve has an arc of its own.
    owns: Vec<bool>,
    /// Smallest `[key of the curve the arc belongs to, point]` of a stretch
    /// the curve runs along without owning it.
    rides: Vec<[u32; 2]>,
}

impl Hits {
    fn reset(&mut self, curves: &[CutCurve<'_>]) {
        self.keys.clear();
        self.keys.extend(curves.iter().map(|curve| curve.key));
        let curves = curves.len();
        for list in [&mut self.broken, &mut self.self_at, &mut self.unsplit] {
            list.clear();
            list.resize(curves, NONE);
        }
        for list in [&mut self.overlap, &mut self.rides] {
            list.clear();
            list.resize(curves, [NONE; 2]);
        }
        self.owns.clear();
        self.owns.resize(curves, false);
    }

    fn broken(&mut self, curve: u32, point: u32) {
        let slot = &mut self.broken[curve as usize];
        *slot = (*slot).min(point);
    }

    fn self_contact(&mut self, curve: u32, point: u32) {
        let slot = &mut self.self_at[curve as usize];
        *slot = (*slot).min(point);
    }

    fn unsplit(&mut self, curve: u32, face: u32) {
        let slot = &mut self.unsplit[curve as usize];
        *slot = (*slot).min(face);
    }

    /// Whether curve `c1` is older than curve `c2`: the smaller key, and
    /// between equal keys the one given first.
    fn older(&self, c1: u32, c2: u32) -> bool {
        (self.keys[c1 as usize], c1) < (self.keys[c2 as usize], c2)
    }

    /// Inside a face, two segments of different curves have a stretch in
    /// common without being the same segment: the younger curve answers.
    fn overlap(&mut self, (c1, s1): (u32, u32), (c2, s2): (u32, u32)) {
        let (old, young, segment) = if self.older(c1, c2) {
            (c1, c2, s2)
        } else {
            (c2, c1, s1)
        };
        let slot = &mut self.overlap[young as usize];
        *slot = (*slot).min([self.keys[old as usize], segment]);
    }

    /// The curve has an arc of its own.
    fn own(&mut self, curve: u32) {
        self.owns[curve as usize] = true;
    }

    /// The segment of `curve` that starts at `point` runs along an arc of
    /// curve `owner`.
    fn ride(&mut self, curve: u32, point: u32, owner: u32) {
        let slot = &mut self.rides[curve as usize];
        *slot = (*slot).min([self.keys[owner as usize], point]);
    }
}

/// The buffers of the overlay inside a [`CutWorkspace`].
#[derive(Debug, Default)]
pub(crate) struct Scratch {
    /// Per curve: still taking part.
    active: Vec<bool>,
    /// Per curve: why it was dropped.
    defect: Vec<Option<CurveDefect>>,
    /// Every point of every active curve, sorted: the uses of one node are
    /// adjacent.
    uses: Vec<Use>,
    /// Per path node, where its uses start in `uses` (one entry more).
    use_start: Vec<u32>,
    /// Node of every point of every active curve, curve after curve, and
    /// where each curve starts in it (one entry more than curves).
    point_node: Vec<u32>,
    curve_start: Vec<u32>,
    spans: Vec<Span>,
    /// The spans that cover the stretch of the edge being written.
    live: Vec<u32>,
    face_segs: Vec<FaceSeg>,
    work: FaceWork,
    hits: Hits,
    /// Nodes of [`check_simple`], which has no [`Overlay`] to put them in.
    nodes: Nodes,
}

/// The face being worked on.
#[derive(Debug, Default)]
struct FaceWork {
    /// Its arcs: the stretches first, then the pieces they are split into.
    local: Vec<LocalArc>,
    /// Per segment of the face: its stretch, [`NONE`] for a rider.
    stretch_of: Vec<u32>,
    riders: Vec<Rider>,
}

/// Where a segment lies.
enum Place {
    Along(EdgeId),
    In(FaceId),
}

impl Scratch {
    /// Starts a call over `curves` curves, all active.
    fn begin(&mut self, curves: usize) {
        self.active.clear();
        self.active.resize(curves, true);
        self.defect.clear();
        self.defect.resize(curves, None);
    }

    fn drop_curve(&mut self, index: usize, defect: CurveDefect) {
        self.active[index] = false;
        self.defect[index] = Some(defect);
    }

    /// Whether curve `index` contributes segments in this round.
    fn takes_part(&self, index: usize, curve: &CutCurve<'_>) -> bool {
        // A path of one point has no segment and cuts nothing.
        self.active[index] && curve.path.points.len() >= 2
    }

    /// Numbers the nodes of the active curves and sorts their segments into
    /// those along an edge and those inside a face. Records the curves that
    /// visit a node twice.
    fn build(&mut self, topo: &Topology, curves: &[CutCurve<'_>], nodes: &mut Nodes) {
        self.hits.reset(curves);

        // 1. One use per path point, sorted by key: equal points are adjacent.
        self.uses.clear();
        self.curve_start.clear();
        let mut total = 0_usize;
        for (index, curve) in curves.iter().enumerate() {
            self.curve_start.push(to_u32(total));
            if !self.takes_part(index, curve) {
                continue;
            }
            let index = to_u32(index);
            for (point, path_point) in curve.path.points.iter().enumerate() {
                self.uses.push(Use {
                    key: node_key(topo, path_point),
                    curve: index,
                    point: to_u32(point),
                });
            }
            total += curve.path.points.len();
        }
        self.curve_start.push(to_u32(total));
        self.uses.sort_unstable();

        // 2. One node per distinct key.
        self.point_node.clear();
        self.point_node.resize(total, NONE);
        self.use_start.clear();
        let mut previous: Option<Use> = None;
        for (position, used) in self.uses.iter().enumerate() {
            match previous {
                Some(before) if before.key == used.key => {
                    // The same curve at the same place twice: uses of one
                    // curve are adjacent and in increasing point index.
                    if before.curve == used.curve {
                        self.hits.self_contact(used.curve, used.point);
                    }
                }
                _ => {
                    nodes.keys.push(used.key);
                    nodes.points.push(key_point(used.key));
                    self.use_start.push(to_u32(position));
                }
            }
            let slot = self.curve_start[used.curve as usize] as usize + used.point as usize;
            self.point_node[slot] = to_u32(nodes.keys.len() - 1);
            previous = Some(*used);
        }
        self.use_start.push(to_u32(self.uses.len()));
        nodes.first_edge = to_u32(nodes.keys.partition_point(|&key| key < KEY_EDGE));
        nodes.first_face = to_u32(nodes.keys.partition_point(|&key| key < KEY_FACE));

        // 3. Segments.
        self.spans.clear();
        self.face_segs.clear();
        for (index, curve) in curves.iter().enumerate() {
            if !self.takes_part(index, curve) {
                continue;
            }
            let count = curve.path.points.len();
            let base = self.curve_start[index] as usize;
            let index = to_u32(index);
            let segments = if curve.path.closed { count } else { count - 1 };
            for segment in 0..segments {
                let next = if segment + 1 == count { 0 } else { segment + 1 };
                let (a, b) = (
                    self.point_node[base + segment],
                    self.point_node[base + next],
                );
                if a == b {
                    // Two points in a row on one node (they differ by less
                    // than the rounding of the parameters): already recorded
                    // as a node visited twice.
                    continue;
                }
                let (pa, pb) = (&nodes.points[a as usize], &nodes.points[b as usize]);
                let segment = to_u32(segment);
                match place(topo, pa, pb) {
                    Some(Place::Along(edge)) => {
                        let (ta, tb) = (edge_param(topo, edge, pa), edge_param(topo, edge, pb));
                        let forward = ta < tb;
                        let (lo, hi, node_lo, node_hi) = if forward {
                            (ta, tb, a, b)
                        } else {
                            (tb, ta, b, a)
                        };
                        self.spans.push(Span {
                            edge: edge.0,
                            lo,
                            hi,
                            node_lo,
                            node_hi,
                            curve: index,
                            segment,
                            forward,
                        });
                    }
                    Some(Place::In(face)) => self.face_segs.push(FaceSeg {
                        face: face.0,
                        curve: index,
                        segment,
                        a,
                        b,
                    }),
                    None => self.hits.broken(index, segment),
                }
            }
        }
    }

    /// The segments along edges: the arcs they are cut into by the nodes of
    /// the edge, each stretch once, and the curves that come back onto
    /// themselves.
    ///
    /// On an edge everything is one-dimensional and exact: a comparison of
    /// two parameters. The places of an edge are its two ends and its nodes;
    /// every segment along it starts and ends at one of them, so between two
    /// consecutive places a segment is either there for the whole stretch or
    /// not at all. Stretch by stretch: of the segments that cover it, the
    /// one of the oldest curve gets the arc and the others ride on it.
    fn edge_pass(&mut self, curves: &[CutCurve<'_>], nodes: &Nodes, mut out: Option<&mut Tables>) {
        self.spans.sort_unstable_by(|a, b| {
            a.edge
                .cmp(&b.edge)
                .then(a.lo.total_cmp(&b.lo))
                .then(a.hi.total_cmp(&b.hi))
                .then(a.curve.cmp(&b.curve))
                .then(a.segment.cmp(&b.segment))
        });
        let keys = &nodes.keys;
        let path_nodes_end = nodes.first_face as usize;
        let mut node = nodes.first_edge as usize;
        let mut span = 0_usize;
        // Edge after edge, in increasing id: the edges that have nodes and
        // those that have spans are two sorted lists, merged here.
        while node < path_nodes_end || span < self.spans.len() {
            let edge_of_node = keys[node..path_nodes_end]
                .first()
                .map_or(NONE, |&k| key_id(k));
            let edge_of_span = self.spans.get(span).map_or(NONE, |s| s.edge);
            let edge = edge_of_node.min(edge_of_span);
            let node_end = node
                + keys[node..path_nodes_end]
                    .iter()
                    .take_while(|&&key| key_id(key) == edge)
                    .count();
            let span_end = span
                + self.spans[span..]
                    .iter()
                    .take_while(|s| s.edge == edge)
                    .count();
            let on_edge = &keys[node..node_end];
            let spans = &self.spans[span..span_end];

            if let Some(tables) = out.as_deref_mut() {
                tables.edge_slot[edge as usize] = to_u32(tables.edges.len());
                tables.edges.push(EdgeId(edge));
                tables.edge_nodes.push([to_u32(node), to_u32(node_end)]);
                tables.edge_first.push(to_u32(tables.edge_arcs.len()));
            }
            for s in spans {
                // The nodes strictly inside the span. One of them used by
                // the span's own curve: the curve comes back onto itself.
                let first = node + on_edge.partition_point(|&key| key_param(key) <= s.lo);
                let end = node + on_edge.partition_point(|&key| key_param(key) < s.hi);
                for inner in first..end {
                    let uses = self.use_start[inner] as usize..self.use_start[inner + 1] as usize;
                    for used in &self.uses[uses] {
                        if used.curve == s.curve {
                            self.hits.self_contact(s.curve, s.segment.max(used.point));
                        }
                    }
                }
            }

            // Most edges only carry nodes: curves cross them.
            if !spans.is_empty() {
                share_edge(
                    spans,
                    on_edge,
                    node,
                    curves,
                    &mut self.live,
                    &mut self.hits,
                    out.as_deref_mut(),
                );
            }
            node = node_end;
            span = span_end;
        }
    }

    /// The segments inside faces: contacts between them and, where curves
    /// cross or end on each other, the arcs they are split into.
    fn face_pass(
        &mut self,
        topo: &Topology,
        curves: &[CutCurve<'_>],
        nodes: &mut Nodes,
        mut out: Option<&mut Tables>,
    ) {
        self.face_segs
            .sort_unstable_by_key(|s| (s.face, s.curve, s.segment));
        let Self {
            face_segs,
            work,
            hits,
            ..
        } = self;
        let mut start = 0_usize;
        while start < face_segs.len() {
            let face = face_segs[start].face;
            let end = start
                + face_segs[start..]
                    .iter()
                    .take_while(|s| s.face == face)
                    .count();
            let segs = &face_segs[start..end];
            start = end;

            if let Some(tables) = out.as_deref_mut() {
                tables.face_slot[face as usize] = to_u32(tables.faces.len());
                tables.faces.push(FaceId(face));
                tables.face_first.push(to_u32(tables.face_arcs.len()));
            }
            if let [only] = segs {
                // The common case: nothing to compare it with.
                hits.own(only.curve);
                if let Some(tables) = out.as_deref_mut() {
                    tables.face_arcs.push(OverlayArc {
                        a: only.a,
                        b: only.b,
                        curve: curves[only.curve as usize].key,
                        segment: only.segment,
                    });
                }
                continue;
            }

            let stretches = gather_stretches(topo, curves, nodes, segs, work, hits);
            let FaceWork { local, riders, .. } = &mut *work;
            let (clean, split) = first_look(local, riders, hits);
            let Some(tables) = out.as_deref_mut() else {
                continue;
            };
            if clean
                && split
                && let Err(curve) = split_arcs(FaceId(face), local, nodes, curves)
            {
                hits.unsplit(curve, face);
            }
            if let Err(curve) = emit_face(local, stretches, riders, curves, tables) {
                hits.unsplit(curve, face);
            }
        }
    }

    /// Turns what the passes found into defects, by priority: only the
    /// first kind found is acted on, because removing those curves can make
    /// the other findings disappear. Returns whether a curve was dropped,
    /// that is whether the overlay must be computed again.
    ///
    /// A curve without an arc of its own is looked for last, when every face
    /// has been split: it adds nothing to the graph, so the curves found
    /// before do not depend on it, while it may get its arcs back when one
    /// of those leaves.
    fn settle(&mut self) -> bool {
        let curves = self.active.len();
        let kinds: [fn(&Hits, usize) -> Option<CurveDefect>; 5] = [
            |hits, c| {
                (hits.broken[c] != NONE).then(|| CurveDefect::Invalid {
                    point: hits.broken[c],
                })
            },
            |hits, c| {
                (hits.self_at[c] != NONE).then(|| CurveDefect::SelfContact {
                    point: hits.self_at[c],
                })
            },
            |hits, c| {
                (hits.overlap[c] != [NONE; 2]).then(|| CurveDefect::Overlap {
                    other: hits.overlap[c][0],
                    point: hits.overlap[c][1],
                })
            },
            |hits, c| {
                (hits.unsplit[c] != NONE).then(|| CurveDefect::Unsplittable {
                    face: FaceId(hits.unsplit[c]),
                })
            },
            |hits, c| {
                (!hits.owns[c] && hits.rides[c] != [NONE; 2]).then(|| CurveDefect::Overlap {
                    other: hits.rides[c][0],
                    point: hits.rides[c][1],
                })
            },
        ];
        for kind in kinds {
            let mut dropped = false;
            for curve in 0..curves {
                if !self.active[curve] {
                    continue;
                }
                if let Some(defect) = kind(&self.hits, curve) {
                    self.drop_curve(curve, defect);
                    dropped = true;
                }
            }
            if dropped {
                return true;
            }
        }
        false
    }
}

/// The edge that joins two vertices, looked for around `a`.
fn edge_between(topo: &Topology, a: VertexId, b: VertexId) -> Option<EdgeId> {
    for h in topo.outgoing(a) {
        if topo.dest(h) == b {
            return Some(topo.edge(h));
        }
        // The edge that arrives at `a` in the same face: around a boundary
        // vertex the last edge of the fan has no outgoing half-edge.
        let back = h.prev();
        if topo.origin(back) == b {
            return Some(topo.edge(back));
        }
    }
    None
}

/// Where the segment between two distinct nodes lies: along the edge both
/// are on, or inside the face they share. `None` if they share nothing.
fn place(topo: &Topology, a: &PathPoint, b: &PathPoint) -> Option<Place> {
    match (*a, *b) {
        (PathPoint::Vertex(va), PathPoint::Vertex(vb)) => {
            edge_between(topo, va, vb).map(Place::Along)
        }
        (PathPoint::Vertex(v), PathPoint::Edge { edge, .. })
        | (PathPoint::Edge { edge, .. }, PathPoint::Vertex(v))
            if topo.edge_vertices(edge).contains(&v) =>
        {
            Some(Place::Along(edge))
        }
        (PathPoint::Edge { edge: e1, .. }, PathPoint::Edge { edge: e2, .. }) if e1 == e2 => {
            Some(Place::Along(e1))
        }
        _ => PathPoint::common_face(topo, a, b).map(Place::In),
    }
}

/// Parameter along `edge` of a node that lies on it or at one of its ends.
fn edge_param(topo: &Topology, edge: EdgeId, point: &PathPoint) -> f64 {
    match *point {
        PathPoint::Edge { t, .. } => t,
        PathPoint::Vertex(v) if v == topo.edge_vertices(edge)[0] => 0.0,
        _ => 1.0,
    }
}

// ---------------------------------------------------------------------------
// Two segments in a face
// ---------------------------------------------------------------------------

/// How two arcs of a face stand to each other. Exact.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Relation {
    /// No common point, or only an end node they share.
    Apart,
    /// A common stretch of positive length (collinear), or the same two end
    /// nodes.
    Overlap,
    /// Their interiors cross at one point.
    Cross,
    /// This end of the second arc (node, coordinates) lies strictly inside
    /// the first.
    EndOnFirst(u32, DVec2),
    /// This end of the first arc lies strictly inside the second.
    EndOnSecond(u32, DVec2),
}

/// Sign of the orientation of `c` with respect to `a -> b`: 1 on the left,
/// -1 on the right, 0 exactly on the line.
#[inline]
fn side(a: DVec2, b: DVec2, c: DVec2) -> i8 {
    let d = orient2d(a, b, c);
    if d > 0.0 {
        1
    } else if d < 0.0 {
        -1
    } else {
        0
    }
}

/// The coordinate along which a segment is not degenerate. For points that
/// are exactly collinear with the segment, comparing this coordinate is
/// comparing positions along the line, without arithmetic.
#[inline]
fn main_axis(a: DVec2, b: DVec2) -> usize {
    usize::from(a.x == b.x)
}

/// See [`Relation`]. Ends are the same place exactly when they are the same
/// node; the coordinates of distinct nodes of a face are distinct.
fn relate(s: &LocalArc, t: &LocalArc) -> Relation {
    // A shared node. Two straight segments from one point have nothing else
    // in common unless they leave it in the same direction.
    let shared = if s.a == t.a {
        Some((s.pa, s.pb, t.pb, s.b == t.b))
    } else if s.a == t.b {
        Some((s.pa, s.pb, t.pa, s.b == t.a))
    } else if s.b == t.a {
        Some((s.pb, s.pa, t.pb, false))
    } else if s.b == t.b {
        Some((s.pb, s.pa, t.pa, false))
    } else {
        None
    };
    if let Some((joint, p, q, both)) = shared {
        if both {
            return Relation::Overlap;
        }
        if side(joint, p, q) != 0 {
            return Relation::Apart;
        }
        let axis = main_axis(joint, p);
        let same_way = (p[axis] > joint[axis]) == (q[axis] > joint[axis]);
        return if same_way {
            Relation::Overlap
        } else {
            Relation::Apart
        };
    }

    // Boxes apart: nothing in common. Comparisons only, so exact.
    if s.pa.max(s.pb).cmplt(t.pa.min(t.pb)).any() || t.pa.max(t.pb).cmplt(s.pa.min(s.pb)).any() {
        return Relation::Apart;
    }
    let (ta, tb) = (side(s.pa, s.pb, t.pa), side(s.pa, s.pb, t.pb));
    if ta == tb && ta != 0 {
        return Relation::Apart;
    }
    let (sa, sb) = (side(t.pa, t.pb, s.pa), side(t.pa, t.pb, s.pb));
    if sa == sb && sa != 0 {
        return Relation::Apart;
    }
    if ta == 0 && tb == 0 {
        // On one line. Without a shared node the two stretches are apart or
        // share more than a point (a single common point would be one place
        // with two nodes: counted with the overlaps, to stay safe).
        let axis = main_axis(s.pa, s.pb);
        let (s_lo, s_hi) = (s.pa[axis].min(s.pb[axis]), s.pa[axis].max(s.pb[axis]));
        let (t_lo, t_hi) = (t.pa[axis].min(t.pb[axis]), t.pa[axis].max(t.pb[axis]));
        return if s_lo.max(t_lo) <= s_hi.min(t_hi) {
            Relation::Overlap
        } else {
            Relation::Apart
        };
    }
    // Not on one line, and neither segment is entirely on one side of the
    // other. An end exactly on the other's line lies strictly inside it when
    // the other's ends are on opposite sides of this segment; an end of the
    // other on this line too would again be one place with two nodes.
    let touch = |inside: bool, relation: Relation| {
        if inside { relation } else { Relation::Overlap }
    };
    if ta == 0 {
        return touch(sa * sb < 0, Relation::EndOnFirst(t.a, t.pa));
    }
    if tb == 0 {
        return touch(sa * sb < 0, Relation::EndOnFirst(t.b, t.pb));
    }
    if sa == 0 {
        return touch(ta * tb < 0, Relation::EndOnSecond(s.a, s.pa));
    }
    if sb == 0 {
        return touch(ta * tb < 0, Relation::EndOnSecond(s.b, s.pb));
    }
    Relation::Cross
}

/// The stretches of one edge and who they belong to: `spans` are the
/// segments along the edge, sorted by their lower end, `on_edge` the keys of
/// its nodes, the first of which is node `first_node`.
///
/// The stretches run, in increasing parameter, from the origin of the edge
/// to its first node, between consecutive nodes, and from the last node to
/// the destination. Of the spans that cover a stretch the one of the oldest
/// curve gets the arc; the others ride on it.
fn share_edge(
    spans: &[Span],
    on_edge: &[u128],
    first_node: usize,
    curves: &[CutCurve<'_>],
    live: &mut Vec<u32>,
    hits: &mut Hits,
    mut out: Option<&mut Tables>,
) {
    live.clear();
    let mut next = 0_usize;
    for k in 0..=on_edge.len() {
        let lo = if k == 0 {
            0.0
        } else {
            key_param(on_edge[k - 1])
        };
        // The spans are sorted by their lower end: those that cover the
        // stretch are the ones met so far that have not ended yet.
        live.retain(|&s| spans[s as usize].hi > lo);
        while let Some(s) = spans.get(next).filter(|s| s.lo <= lo) {
            // A span that starts here ends further on.
            if s.hi > lo {
                live.push(to_u32(next));
            }
            next += 1;
        }
        // One curve twice on the stretch: it folds back onto itself.
        for (i, &first) in live.iter().enumerate() {
            for &second in &live[i + 1..] {
                let (s, r) = (&spans[first as usize], &spans[second as usize]);
                if s.curve == r.curve {
                    hits.self_contact(s.curve, s.segment.max(r.segment));
                }
            }
        }
        // The oldest curve on the stretch.
        let age = |s: u32| {
            let curve = spans[s as usize].curve;
            (curves[curve as usize].key, curve, s)
        };
        let Some(&owner) = live.iter().min_by_key(|&&s| age(s)) else {
            continue;
        };
        let owner_curve = spans[owner as usize].curve;
        // The two places. At the ends of the edge they are vertices, which
        // every span that reaches them names.
        let from = if k == 0 {
            spans[owner as usize].node_lo
        } else {
            to_u32(first_node + k - 1)
        };
        let to = if k == on_edge.len() {
            spans[owner as usize].node_hi
        } else {
            to_u32(first_node + k)
        };
        for &index in live.iter() {
            let s = &spans[index as usize];
            let (a, b) = if s.forward { (from, to) } else { (to, from) };
            let arc = OverlayArc {
                a,
                b,
                curve: curves[s.curve as usize].key,
                segment: s.segment,
            };
            if index == owner {
                hits.own(s.curve);
                if let Some(tables) = out.as_deref_mut() {
                    tables.edge_arcs.push(arc);
                }
            } else if s.curve != owner_curve {
                hits.ride(s.curve, s.segment, owner_curve);
                if let Some(tables) = out.as_deref_mut() {
                    tables.shared.push(arc);
                }
            }
        }
    }
}

/// The stretches of a face, into `work.local`, and the segments that ride
/// on them, into `work.riders`; returns the number of stretches.
///
/// Segments that join the same two nodes are one stretch, a segment of the
/// oldest of their curves (the first of the segments, between two of one
/// curve: a curve that goes twice between two nodes folds back). `segs` are
/// the segments of the face, sorted by curve and segment.
fn gather_stretches(
    topo: &Topology,
    curves: &[CutCurve<'_>],
    nodes: &Nodes,
    segs: &[FaceSeg],
    work: &mut FaceWork,
    hits: &mut Hits,
) -> usize {
    let FaceWork {
        local,
        stretch_of,
        riders,
    } = work;
    let same_ends =
        |s: &FaceSeg, t: &FaceSeg| (s.a == t.a && s.b == t.b) || (s.a == t.b && s.b == t.a);
    let age = |s: &FaceSeg| (curves[s.curve as usize].key, s.curve, s.segment);
    let owner_of = |s: &FaceSeg| -> FaceSeg {
        segs.iter()
            .filter(|t| same_ends(s, t))
            .min_by_key(|t| age(t))
            .map_or(*s, |t| *t)
    };
    local.clear();
    stretch_of.clear();
    for s in segs {
        if age(&owner_of(s)) != age(s) {
            stretch_of.push(NONE);
            continue;
        }
        let face = FaceId(s.face);
        let uv = |n: u32| point_uv(topo, &nodes.points[n as usize], face);
        let (Some(pa), Some(pb)) = (uv(s.a), uv(s.b)) else {
            hits.broken(s.curve, s.segment);
            stretch_of.push(NONE);
            continue;
        };
        hits.own(s.curve);
        let stretch = to_u32(local.len());
        stretch_of.push(stretch);
        local.push(LocalArc {
            a: s.a,
            b: s.b,
            pa,
            pb,
            curve: s.curve,
            segment: s.segment,
            source: stretch,
            written: false,
        });
    }
    riders.clear();
    for s in segs {
        let owner = owner_of(s);
        if age(&owner) == age(s) {
            continue;
        }
        if owner.curve == s.curve {
            hits.self_contact(s.curve, s.segment.max(owner.segment));
            continue;
        }
        hits.ride(s.curve, s.segment, owner.curve);
        // The segments are sorted by curve and segment: the owner is found
        // by its own.
        let position =
            segs.partition_point(|t| (t.curve, t.segment) < (owner.curve, owner.segment));
        let stretch = stretch_of.get(position).copied().unwrap_or(NONE);
        if stretch == NONE {
            continue;
        }
        // Twice along one stretch: the curve folds back.
        for earlier in riders.iter() {
            if earlier.stretch == stretch && earlier.curve == s.curve {
                hits.self_contact(s.curve, s.segment.max(earlier.segment));
            }
        }
        riders.push(Rider {
            stretch,
            curve: s.curve,
            segment: s.segment,
            forward: s.a == owner.a,
        });
    }
    local.len()
}

/// The stretches of a face as given: what touches what. Returns whether
/// they are free of defects, and whether there is a place to split at.
///
/// Two stretches of different curves that cross or end on each other are a
/// place to split at. If a curve runs along both, as the curve of the
/// stretch or as a rider, it touches itself there instead.
fn first_look(local: &[LocalArc], riders: &[Rider], hits: &mut Hits) -> (bool, bool) {
    let mut clean = true;
    let mut split = false;
    for (i, s) in local.iter().enumerate() {
        for t in &local[i + 1..] {
            let relation = relate(s, t);
            if relation == Relation::Apart {
                continue;
            }
            if touches_itself(s, t, riders, hits) {
                clean = false;
            } else if relation == Relation::Overlap {
                clean = false;
                hits.overlap((s.curve, s.segment), (t.curve, t.segment));
            } else {
                split = true;
            }
        }
    }
    (clean, split)
}

/// Records a self contact for every curve that runs along both stretches
/// `s` and `t`, as the curve of the stretch or as a rider, at the later of
/// its two segments. Returns whether there is such a curve.
fn touches_itself(s: &LocalArc, t: &LocalArc, riders: &[Rider], hits: &mut Hits) -> bool {
    if riders.is_empty() {
        // The common case: one curve per stretch.
        if s.curve == t.curve {
            hits.self_contact(s.curve, s.segment.max(t.segment));
        }
        return s.curve == t.curve;
    }
    // Few riders, and fewer on these two stretches.
    let on = |arc: &LocalArc| {
        let (own, stretch) = ((arc.curve, arc.segment), arc.source);
        let riding = riders
            .iter()
            .filter(move |rider| rider.stretch == stretch)
            .map(|rider| (rider.curve, rider.segment));
        std::iter::once(own).chain(riding)
    };
    let mut found = false;
    for (curve, first) in on(s) {
        for (other, second) in on(t) {
            if curve == other {
                hits.self_contact(curve, first.max(second));
                found = true;
            }
        }
    }
    found
}

// ---------------------------------------------------------------------------
// Splitting the arcs of a face
// ---------------------------------------------------------------------------

/// Cuts arc `index` at `node`, unless the node is one of its ends: the arc
/// keeps its first half and the second is appended.
fn split_at(local: &mut Vec<LocalArc>, index: usize, node: u32, at: DVec2) -> bool {
    let arc = local[index];
    if arc.a == node || arc.b == node {
        return false;
    }
    local[index].b = node;
    local[index].pb = at;
    local.push(LocalArc {
        a: node,
        pa: at,
        ..arc
    });
    true
}

/// The node where arcs `s` and `t`, which cross, are split: their crossing
/// point as computed, strictly inside the face. An existing node of the face
/// at those very coordinates is reused. `None` if no such point exists.
fn crossing_node(
    face: FaceId,
    s: &LocalArc,
    t: &LocalArc,
    local: &[LocalArc],
    nodes: &mut Nodes,
) -> Option<(u32, DVec2)> {
    // With d(p) the signed distance of p from the line of `t` (up to a
    // factor), the crossing is at the fraction d(a) / (d(a) - d(b)) of `s`.
    // The two values have opposite signs, so the fraction is in (0, 1). Its
    // rounding does not matter: whatever point comes out is checked below
    // and by the next pass over the face.
    let da = orient2d(t.pa, t.pb, s.pa);
    let db = orient2d(t.pa, t.pb, s.pb);
    let mut at = s.pa + (s.pb - s.pa) * (da / (da - db));
    // Strictly inside the triangle. The true crossing is, but it can be
    // nearer to the side `u + v = 1` than the rounding of the sum: step the
    // larger coordinate back until it is inside again.
    let corner1 = DVec2::new(1.0, 0.0);
    let corner2 = DVec2::new(0.0, 1.0);
    let inside = |p: DVec2| p.x > 0.0 && p.y > 0.0 && side(corner1, corner2, p) > 0;
    for _ in 0..INSIDE_NUDGES {
        if inside(at) || !(at.x > 0.0 && at.y > 0.0) {
            break;
        }
        // Positive and finite: the float just below has the bits just below.
        let axis = usize::from(at.y > at.x);
        at[axis] = f64::from_bits(at[axis].to_bits() - 1);
    }
    if !inside(at) {
        return None;
    }
    // A node already there: an end of some arc of this face (every node
    // inside a face is one).
    for arc in local {
        if arc.pa == at {
            return Some((arc.a, at));
        }
        if arc.pb == at {
            return Some((arc.b, at));
        }
    }
    let node = to_u32(nodes.points.len());
    if node == NONE {
        return None;
    }
    // The point of the node: its place at the precision of a path point.
    #[allow(clippy::cast_possible_truncation)]
    let uv = [at.x as f32, at.y as f32];
    nodes
        .points
        .push(PathPoint::Face(SurfacePoint { face, uv }));
    nodes.crossings.push(at);
    Some((node, at))
}

/// Splits the arcs of a face where they cross or end on each other, until a
/// whole pass finds every pair apart. The curves here are simple and do not
/// overlap, so the first pass meets only crossings and T contacts between
/// different curves; whatever else shows up later was created by the
/// rounding of a crossing and cannot be resolved.
///
/// # Errors
/// The index of the curve to blame: of the two whose arcs conflict, the one
/// with the larger key.
fn split_arcs(
    face: FaceId,
    local: &mut Vec<LocalArc>,
    nodes: &mut Nodes,
    curves: &[CutCurve<'_>],
) -> Result<(), u32> {
    let blame = |s: &LocalArc, t: &LocalArc| {
        let (ks, kt) = (curves[s.curve as usize].key, curves[t.curve as usize].key);
        if (kt, t.curve) > (ks, s.curve) {
            t.curve
        } else {
            s.curve
        }
    };
    for _ in 0..MAX_SPLIT_PASSES {
        let mut changed = false;
        let mut i = 0;
        while i < local.len() {
            let mut j = i + 1;
            while j < local.len() {
                let (s, t) = (local[i], local[j]);
                let relation = relate(&s, &t);
                if relation == Relation::Apart {
                    j += 1;
                    continue;
                }
                if relation == Relation::Overlap || s.curve == t.curve {
                    return Err(blame(&s, &t));
                }
                match relation {
                    Relation::EndOnFirst(node, at) => {
                        changed |= split_at(local, i, node, at);
                    }
                    Relation::EndOnSecond(node, at) => {
                        changed |= split_at(local, j, node, at);
                    }
                    _ => {
                        let Some((node, at)) = crossing_node(face, &s, &t, local, nodes) else {
                            return Err(blame(&s, &t));
                        };
                        // The node is an end of at most one of the two
                        // (they share none), so at least one is split.
                        changed |= split_at(local, i, node, at);
                        changed |= split_at(local, j, node, at);
                    }
                }
                if local.len() > MAX_FACE_ARCS {
                    return Err(blame(&s, &t));
                }
                j += 1;
            }
            i += 1;
        }
        if !changed {
            return Ok(());
        }
    }
    // Did not settle: blame the curve with the largest key in the face.
    let worst = local
        .iter()
        .map(|arc| (curves[arc.curve as usize].key, arc.curve))
        .max()
        .map_or(0, |(_, curve)| curve);
    Err(worst)
}

/// Writes the arcs of a face: stretch after stretch (they are sorted by
/// curve and segment), the pieces of each from its start to its end. The
/// first `stretches` arcs are the first pieces of the stretches. Then, for
/// every rider, the same pieces in its own direction, among the shared arcs.
///
/// # Errors
/// The curve of a stretch whose pieces are not a simple chain. Its pieces
/// are written all the same, so that the face is complete.
fn emit_face(
    local: &mut [LocalArc],
    stretches: usize,
    riders: &[Rider],
    curves: &[CutCurve<'_>],
    tables: &mut Tables,
) -> Result<(), u32> {
    let mut result = Ok(());
    let stretches = stretches.min(local.len());
    for source in 0..stretches {
        let first = local[source];
        let key = curves[first.curve as usize].key;
        let of_source = |arc: &LocalArc| arc.source as usize == source;
        let mut write = |arc: &mut LocalArc| {
            arc.written = true;
            tables.face_arcs.push(OverlayArc {
                a: arc.a,
                b: arc.b,
                curve: key,
                segment: arc.segment,
            });
        };
        write(&mut local[source]);
        // Follow the chain: the next piece is the one that starts where the
        // last one ended. In a simple chain exactly one piece starts from
        // each node but the last, and none from the last.
        let mut at = first.b;
        let mut simple = true;
        loop {
            let mut leaving = local
                .iter()
                .enumerate()
                .filter(|(_, p)| of_source(p) && p.a == at);
            let Some((next, _)) = leaving.next() else {
                break;
            };
            simple &= leaving.next().is_none();
            if local[next].written {
                simple = false;
                break;
            }
            at = local[next].b;
            write(&mut local[next]);
        }
        // Pieces the chain did not reach, or a node met twice: cannot come
        // out of straight pieces that passed a clean pass, but if it did
        // the curve must not cut. Nothing is left unwritten.
        for arc in local.iter_mut().filter(|p| of_source(p) && !p.written) {
            simple = false;
            write(arc);
        }
        if !simple {
            result = Err(first.curve);
        }
    }
    for rider in riders {
        let key = curves[rider.curve as usize].key;
        for piece in local.iter().filter(|p| p.source == rider.stretch) {
            let (a, b) = if rider.forward {
                (piece.a, piece.b)
            } else {
                (piece.b, piece.a)
            };
            tables.shared.push(OverlayArc {
                a,
                b,
                curve: key,
                segment: rider.segment,
            });
        }
    }
    result
}

#[cfg(test)]
// a, b, c, d are the ends of two segments, s and t the segments.
#[allow(clippy::many_single_char_names)]
mod tests {
    use super::*;
    use crate::shapes;

    fn arc(points: &[(i64, i64)], a: usize, b: usize) -> LocalArc {
        // Quarters: exact in binary.
        #[allow(clippy::cast_precision_loss)]
        let at = |k: usize| DVec2::new(points[k].0 as f64 * 0.25, points[k].1 as f64 * 0.25);
        LocalArc {
            a: to_u32(a),
            b: to_u32(b),
            pa: at(a),
            pb: at(b),
            curve: 0,
            segment: 0,
            source: 0,
            written: false,
        }
    }

    /// What `relate` should say, in integer arithmetic on the lattice.
    #[derive(Debug, PartialEq)]
    enum Truth {
        Apart,
        Overlap,
        Cross,
        /// An end of the second (its node) inside the first.
        EndOnFirst(usize),
        EndOnSecond(usize),
    }

    fn cross(o: (i64, i64), p: (i64, i64), q: (i64, i64)) -> i64 {
        (p.0 - o.0) * (q.1 - o.1) - (p.1 - o.1) * (q.0 - o.0)
    }

    /// Whether `p`, on the line of `a b`, is strictly between the two.
    fn between(a: (i64, i64), b: (i64, i64), p: (i64, i64)) -> bool {
        let dot = (p.0 - a.0) * (b.0 - a.0) + (p.1 - a.1) * (b.1 - a.1);
        let len = (b.0 - a.0).pow(2) + (b.1 - a.1).pow(2);
        dot > 0 && dot < len
    }

    fn truth(points: &[(i64, i64)], s: (usize, usize), t: (usize, usize)) -> Truth {
        let (a, b, c, d) = (points[s.0], points[s.1], points[t.0], points[t.1]);
        let collinear = cross(a, b, c) == 0 && cross(a, b, d) == 0;
        let shared = [s.0 == t.0, s.0 == t.1, s.1 == t.0, s.1 == t.1];
        if shared.iter().filter(|&&x| x).count() == 2 {
            return Truth::Overlap;
        }
        if collinear {
            // A common stretch: an end of one strictly inside the other.
            let inside =
                between(a, b, c) || between(a, b, d) || between(c, d, a) || between(c, d, b);
            return if inside { Truth::Overlap } else { Truth::Apart };
        }
        if shared.iter().any(|&x| x) {
            return Truth::Apart;
        }
        if cross(a, b, c) == 0 && between(a, b, c) {
            return Truth::EndOnFirst(t.0);
        }
        if cross(a, b, d) == 0 && between(a, b, d) {
            return Truth::EndOnFirst(t.1);
        }
        if cross(c, d, a) == 0 && between(c, d, a) {
            return Truth::EndOnSecond(s.0);
        }
        if cross(c, d, b) == 0 && between(c, d, b) {
            return Truth::EndOnSecond(s.1);
        }
        let proper = cross(a, b, c).signum() * cross(a, b, d).signum() < 0
            && cross(c, d, a).signum() * cross(c, d, b).signum() < 0;
        if proper { Truth::Cross } else { Truth::Apart }
    }

    /// Every pair of segments between the points of a 5 x 5 lattice, in both
    /// directions: about 360,000 pairs, with every degenerate position.
    #[test]
    fn relate_agrees_with_integer_arithmetic_on_a_lattice() {
        let points: Vec<(i64, i64)> = (0..5).flat_map(|x| (0..5).map(move |y| (x, y))).collect();
        let n = points.len();
        let segments: Vec<(usize, usize)> = (0..n)
            .flat_map(|a| (0..n).filter(move |&b| b != a).map(move |b| (a, b)))
            .collect();
        let mut seen = [0_u32; 5];
        for &s in &segments {
            for &t in &segments {
                if (s.0, s.1) == (t.0, t.1) {
                    continue;
                }
                let got = relate(&arc(&points, s.0, s.1), &arc(&points, t.0, t.1));
                let want = truth(&points, s, t);
                let same = match (&got, &want) {
                    (Relation::Apart, Truth::Apart)
                    | (Relation::Overlap, Truth::Overlap)
                    | (Relation::Cross, Truth::Cross) => true,
                    (Relation::EndOnFirst(node, at), Truth::EndOnFirst(k))
                    | (Relation::EndOnSecond(node, at), Truth::EndOnSecond(k)) => {
                        *node as usize == *k && *at == arc(&points, *k, *k).pa
                    }
                    _ => false,
                };
                assert!(same, "{s:?} {t:?}: got {got:?}, want {want:?}");
                seen[match want {
                    Truth::Apart => 0,
                    Truth::Overlap => 1,
                    Truth::Cross => 2,
                    Truth::EndOnFirst(_) => 3,
                    Truth::EndOnSecond(_) => 4,
                }] += 1;
            }
        }
        assert!(seen.iter().all(|&count| count > 1000), "{seen:?}");
    }

    #[test]
    fn keys_sort_like_the_points_and_come_back() {
        let topo = shapes::icosphere(2).topology;
        let edge = topo.edge(crate::HalfEdgeId(7));
        let face = |f: u32, u: f32, v: f32| {
            PathPoint::Face(SurfacePoint {
                face: FaceId(f),
                uv: [u, v],
            })
        };
        let ordered = [
            PathPoint::Vertex(VertexId(0)),
            PathPoint::Vertex(VertexId(41)),
            PathPoint::Edge {
                edge: EdgeId(0),
                t: 0.75,
            },
            PathPoint::Edge { edge, t: 0.125 },
            PathPoint::Edge { edge, t: 0.5 },
            face(0, 0.5, 0.25),
            face(3, 0.125, 0.5),
            face(3, 0.25, 0.125),
            face(3, 0.25, 0.25),
        ];
        let keys: Vec<u128> = ordered.iter().map(|p| node_key(&topo, p)).collect();
        assert!(keys.windows(2).all(|w| w[0] < w[1]));
        for (point, &key) in ordered.iter().zip(&keys) {
            assert_eq!(key_point(key), *point);
        }
        // A parameter that rounds to an end of the edge is the vertex there.
        let [origin, dest] = topo.edge_vertices(edge);
        let low = PathPoint::Edge { edge, t: 1e-17 };
        let high = PathPoint::Edge {
            edge,
            t: 1.0 - 1e-17,
        };
        assert_eq!(key_point(node_key(&topo, &low)), PathPoint::Vertex(origin));
        assert_eq!(key_point(node_key(&topo, &high)), PathPoint::Vertex(dest));
    }

    #[test]
    #[allow(clippy::float_cmp)]
    fn rounded_parameters_have_an_exact_complement() {
        let mut t = 0.3_f64;
        for _ in 0..10_000 {
            // A few thousand parameters spread over (0, 1).
            t = (t * std::f64::consts::GOLDEN_RATIO + 0.123_456_789).fract();
            let r = round_edge_param(t);
            assert!((r - t).abs() <= 0.5 / EDGE_PARAM_STEPS);
            assert_eq!((r * EDGE_PARAM_STEPS).fract(), 0.0);
            // 1 - r is exact: it gives r back, and is rounded already.
            assert_eq!(1.0 - (1.0 - r), r);
            assert_eq!(round_edge_param(1.0 - r), 1.0 - r);
        }
    }

    /// The second identical call writes into the buffers of the first: no
    /// buffer moves or grows, which is what "does not allocate" means here.
    #[test]
    fn a_repeated_overlay_reuses_its_buffers() {
        let topo = shapes::icosphere(3).topology;
        let f = FaceId(40);
        let side = |corner: u8, s: f64| {
            let h = topo.halfedge(f, corner);
            let edge = topo.edge(h);
            let t = if edge.halfedge() == h { s } else { 1.0 - s };
            PathPoint::Edge { edge, t }
        };
        let path = |points: &[PathPoint]| SurfacePath {
            points: points.to_vec(),
            closed: false,
        };
        // Two that cross, one along an edge, one that is not simple.
        let paths = [
            path(&[side(0, 0.25), side(1, 0.5)]),
            path(&[side(0, 0.75), side(2, 0.5)]),
            path(&[side(1, 0.125), side(1, 0.875)]),
            path(&[side(0, 0.125), side(1, 0.25), side(0, 0.875), side(2, 0.25)]),
        ];
        let curves: Vec<CutCurve<'_>> = paths
            .iter()
            .zip(0..)
            .map(|(path, key)| CutCurve { key, path })
            .collect();
        let mut ws = CutWorkspace::new();
        let mut out = Overlay::new();
        overlay(&topo, &curves, &mut ws, &mut out);
        assert_eq!(out.defects().len(), 1);
        assert_eq!(out.node_count(), out.path_node_count() + 1);
        let before = footprint(&ws.overlay, &out);
        overlay(&topo, &curves, &mut ws, &mut out);
        assert_eq!(footprint(&ws.overlay, &out), before);
        // The check of one path uses the same buffers.
        assert!(paths[3].check_simple(&topo, &mut ws).is_err());
        assert!(paths[0].check_simple(&topo, &mut ws).is_ok());
        let before = footprint(&ws.overlay, &out);
        assert!(paths[3].check_simple(&topo, &mut ws).is_err());
        assert_eq!(footprint(&ws.overlay, &out), before);
    }

    /// Address and capacity of every buffer.
    fn footprint(s: &Scratch, o: &Overlay) -> Vec<(usize, usize)> {
        fn of<T>(v: &Vec<T>) -> (usize, usize) {
            (v.as_ptr() as usize, v.capacity())
        }
        let nodes = |n: &Nodes| [of(&n.points), of(&n.keys), of(&n.crossings)];
        let (t, h) = (&o.tables, &s.hits);
        let mut all = vec![
            of(&s.active),
            of(&s.defect),
            of(&s.uses),
            of(&s.use_start),
            of(&s.point_node),
            of(&s.curve_start),
            of(&s.spans),
            of(&s.live),
            of(&s.face_segs),
            of(&s.work.local),
            of(&s.work.stretch_of),
            of(&s.work.riders),
            of(&h.keys),
            of(&h.broken),
            of(&h.self_at),
            of(&h.overlap),
            of(&h.unsplit),
            of(&h.owns),
            of(&h.rides),
            of(&t.faces),
            of(&t.face_first),
            of(&t.face_arcs),
            of(&t.edges),
            of(&t.edge_nodes),
            of(&t.edge_first),
            of(&t.edge_arcs),
            of(&t.shared),
            of(&t.face_slot),
            of(&t.edge_slot),
            of(&o.defects),
        ];
        all.extend(nodes(&s.nodes));
        all.extend(nodes(&o.nodes));
        all
    }
}
