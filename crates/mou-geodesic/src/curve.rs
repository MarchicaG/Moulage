//! Curves on the surface: a line through a list of nodes, as a valid
//! [`SurfacePath`] (decision D19).
//!
//! A [`CurveKind::Geodesic`] curve joins every node to the next with the
//! locally shortest path, the same one whichever of the two nodes comes
//! first (see "One way" below). A [`CurveKind::Spline`] curve is the centripetal
//! Catmull-Rom spline through the nodes brought back on the surface, in four
//! steps.
//!
//! **1. The spline and its lift.** The Catmull-Rom spline through the
//! positions of the nodes (`spline`) passes through the nodes, but between
//! them it leaves the surface: it cuts under the skin where the body is
//! convex and hangs in the air where it is concave. Projecting its points on
//! the surface one by one from there works badly exactly where a pattern
//! needs it most. In a hollow (armpit, under the bust) the closest point of
//! a surface, seen from a distance comparable to its radius of curvature,
//! moves much faster than the point that is projected, and jumps from one
//! slope to the other: the line comes out jagged.
//!
//! So a point of the spline is never projected from far away, except the
//! first of each span. The curve is the spline plus a *lift*: for every
//! point of the curve, the vector from the point of the spline at the same
//! parameter to the point on the surface. The lift is zero at the nodes and
//! is found level by level. The curve starts as the nodes alone; between
//! every two consecutive points more than [`SPLINE_STEP_MM`] apart a new one
//! is added at the parameter halfway between them:
//!
//! ```text
//! new point = project( spline(t) + lift estimated at t )
//! ```
//!
//! where the estimate is the cubic through the lifts of the two points and
//! of their two neighbours, at their parameters. At the first level every
//! lift is zero and the middle of each span is projected as it is; from then
//! on the estimate lands close to the surface, off by the error of a cubic
//! interpolation of a smooth function, which shrinks sixteen times each time
//! the points get twice as dense, and the projection only removes that.
//!
//! This is interpolatory subdivision of the lift: the four-point scheme
//! (Dubuc, "Interpolation through an iterative scheme", J. Math. Anal. Appl.
//! 114, 1986; Dyn, Levin, Gregory, "A 4-point interpolatory subdivision
//! scheme for curve design", CAGD 4, 1987), in its form for unevenly spaced
//! parameters, composed with the projection on the surface (Wallner, Dyn,
//! "Convergence and C¹ analysis of subdivision schemes on manifolds by
//! proximity", CAGD 22, 2005: on a smooth surface the projected scheme
//! converges, and its limit is C¹ like that of the linear scheme). The
//! neighbours of a point next to a node are on the other side of the node:
//! the lift is smooth through the nodes, and so is the curve, which is the
//! spline (C¹ at the nodes) plus the lift. On a plane every lift is zero and
//! the curve is the Catmull-Rom spline itself.
//!
//! **2. Reprojection, with the normal that agrees.** A new point is brought
//! to the closest point of the surface with the BVH. "Closest" alone is
//! wrong where two sheets of the surface face each other: a line that climbs
//! the side of the chest into the armpit passes a few millimetres from the
//! inside of the arm. What tells the two sheets apart is the side they face.
//! The body is one surface with one outward side, and between two points of
//! a line its outward normal turns from the normal at the first to the
//! normal at the second: the new point accepts only the faces whose normal
//! `n` *agrees* with the mean `r` of the two (smooth, vertex-interpolated)
//! normals of the points it lies between, `n · r > 0`. The inside of the arm
//! faces the chest: its normals are opposite to those of the chest and it is
//! never chosen. The search is limited to the distance from the nearer of
//! those two points: they are on the surface, so the right point is never
//! farther than that, and the limit keeps the query cheap and the result
//! between the two.
//!
//! The closest point is also a bad answer where two places of the surface are
//! as good as closest: near the medial axis of the surface the projection
//! jumps from one to the other (Blum, "A transformation for extracting new
//! descriptors of shape", 1967). The middle of a long span is 30 mm and more
//! inside the body, and under the arm, where the side flares out to it, the
//! two places are one above the line and one below: the rim of a bodice
//! traced level ran 2 mm under its nodes at size 50 and 20 mm under them at
//! 52, with the nodes at the same heights. A rim with such a dip is longer on paper than the
//! taut line round the body, and the bodice slid down by 28 to 61 mm. So,
//! where the closest point is more than [`ASIDE_MM`] off to a side of the
//! line, the point *straight out* is looked for too: along the reference
//! normal `r` made square to the chord, inwards or outwards, whichever is
//! nearer. It is taken instead if it is as near as the closest, to within
//! [`AS_NEAR`]. Where it is farther than that the surface itself leans to
//! one side, and the closest point stands: a neckline across the shoulder
//! blade is where it was.
//!
//! A new point is accepted only *between* the two it is added between: seen
//! from it they are on opposite sides (an angle of at least 90°), and
//! neither is closer than a fraction of the step. Where the spline in space
//! is far from the surface (three nodes around the waist: it cuts through
//! the body, with lifts of 100 mm and more) the cubic estimate can overshoot
//! by more than the distance between the two points, and its projection
//! lands past one of them: the line would go forwards, back and forwards
//! again. Then the estimate is repeated with the lift halfway on the
//! straight line between those of the two points, which aims at the middle
//! of their chord.
//!
//! An interval is left alone, and not halved again, when its midpoint finds
//! nothing with either estimate: no face that agrees within reach, or no
//! usable reference (the two normals nearly opposite: nothing says which
//! way round the body the line should go); or when the midpoint does not
//! land between the two ends or lands on one of them, which means that the
//! surface between them cannot be reached (it faces the wrong way, as under
//! an overhang) and halving would never close the gap.
//!
//! **3. Stitching.** A list of points on the surface is not a path: two
//! consecutive points are usually in different faces, and a [`SurfacePath`]
//! needs every segment to lie in one face. Each point is therefore joined to
//! the next with the geodesic between them ([`GeodesicSolver`]): a segment
//! when they share a face, a couple of edge crossings otherwise. Every such
//! piece is a valid path that starts at the very path point where the
//! previous one ended, so their concatenation is valid: by construction, and
//! whatever the geometry and the arithmetic did before. The intervals that
//! were left alone are joined in the same way, by a longer geodesic: the
//! path over the surface between the two sides. Those longer than
//! [`MAX_SURFACE_STEP_MM`] are counted in [`CurveInfo::fallback_spans`]; in
//! the limit a whole span between two nodes is the geodesic between them.
//!
//! **4. Fairing.** The line is smooth in space; laid flat with the surface
//! around it, which is how a pattern cuts it, it is not where the mesh has
//! a crease: across the fold of an armpit it turned by up to 37° at a point
//! (review M2-1, m9). The points around such a corner are moved sideways
//! on the surface, by under a millimetre, until the line laid flat is
//! smooth, and the line is stitched again (`fair`, where the method is
//! written out). A corner is a turn that the spline in space does not have:
//! a line without one is left as it is, bit for bit, and so is every spline
//! on a plane. Nodes do not move. Only splines are faired: a taut line, and
//! a soft one of two nodes, are geodesics, straight on the surface as they
//! are.
//!
//! **No folds.** Where two pieces meet at a point that is not a node the
//! path does not turn by more than 120°: a point that would make it do so is
//! taken out again and its neighbours are joined directly. This happens at
//! the ends of the stretches left to a geodesic, which may reach the far
//! side of a gap from behind (over the edge of the jaw, between two
//! fingers), and where the points of a spline far from the surface come out
//! of order. Inside a piece the path is a geodesic, straight on the surface.
//! This is all a spline promises about its shape: it is a *valid* path, not
//! a *simple* one. It can cross itself (nodes laid out as an eight), pass
//! twice through one point or along one edge, and turn back at a node if
//! the nodes ask for it.
//!
//! **One way.** A stretch between two nodes that is a geodesic (every span
//! of a geodesic curve, and the one span of a spline of two nodes) is the
//! same line whichever node comes first: the curve through `[A, B]` and the
//! curve through `[B, A]` have the same path points, bit for bit, in the
//! opposite order (decision D31). The solver does not give this on its own.
//! Its path is *locally* shortest, a line that is straight on the surface,
//! and between two points there are several: which one it settles on depends
//! on the end it starts from, because the edge path it begins with and the
//! order in which it straightens the bends are not symmetric. On the torso
//! (60 000 pairs, `tests/curve_direction.rs`) one pair of points in thirty
//! gets a path the other way round that crosses other edges, one in six
//! hundred a path longer or shorter by more than 0.5 mm, up to 20 mm; and
//! nearly all the rest, the same line with the crossings rounded
//! differently in the last bits. A seam and a cut need both sides to be one
//! line, point for point, so the solver is always run from the *lesser* of the two
//! nodes to the greater, in the order of `canonical_key`, and the path is
//! turned round if the curve runs the other way. The order is on the path
//! points of the nodes, not on the surface points given: a node on an edge
//! or on a vertex is the same node whichever of its faces names it.
//!
//! This holds for the stretches *between nodes*. The pieces between the
//! points of a longer spline are joined in the order of the curve: those
//! points are not shared with anything, and their order is what the check
//! against folds relies on.
//!
//! **One stretch, one way.** Two lines can run together without sharing
//! their nodes: the shortest paths from one node to two targets close to
//! each other coincide up to a vertex, a saddle of the surface, and part
//! there (a dart drawn as a V, two seams from one point); two lines through
//! the same two saddles share what lies between. The cut makes one arc of
//! such a stretch only if both lines have the very same points on it, and
//! the direction above is not enough for that: it is chosen per pair of
//! nodes, and the solver's rounding of a stretch depends on everything the
//! path crossed before it. So every geodesic the solver returns, between
//! nodes or between the points of a spline, is passed through `retrace`:
//! each stretch between two of its anchors (its ends and the vertices it
//! passes through) is written again from the anchor with the lesser key,
//! as a function of the two anchors and of the edges crossed. The line is
//! the same, to the rounding; its points no longer depend on which line
//! the stretch belongs to or on the way it was computed.
//!
//! **Ends on the plane of symmetry.** The spline needs a neighbour beyond
//! each end of an open line. With nothing there it is the next node mirrored
//! through the end, and the line leaves along the chord. A line that ends on
//! the plane of symmetry of the body and is drawn with its mirror image
//! (`SplineEnd::Mirror`) goes on beyond the plane as that image: the
//! neighbour is the mirror image of the next node in a plane through the
//! end, the tangent of the spline at the end is along the normal of that
//! plane, and the spline and its image are one smooth line in space, as if
//! the image of every node were a node.
//!
//! The same is done for the lift, and it has to be: the direction of the
//! line on the surface at a node is that of the spline *plus the slope of
//! the lift* there, and a lift estimated from one side only has a slope (the
//! estimate overshoots next to the end, and the projection brings the point
//! back along the normal of the face it lands on, not along the overshoot:
//! 0.1 mm sideways at 5 mm from the end, 1° to 2° on a neckline). The lift
//! of the image is the image of the lift, so the neighbour before the end,
//! for the estimate, is the image of the point after it: across the end the
//! part of the lift along the plane is even, with no slope, and the part
//! along the normal is odd, which moves the points along the line and not
//! off it.
//!
//! The normal is given by the caller and must be a direction of the surface
//! at the end, in the face it points into: then the first points are on that
//! face along it, and the line leaves the end that way. The mesh has a
//! crease along the middle line (the faces of the two halves meet at an
//! angle) and x is in neither half: which direction of the surface is square
//! to the middle line is for the caller to say (`mou-core`,
//! `scene/mirror.rs`; what it gives on the reference garments, on the body
//! and laid flat, is measured in its `tests/centre_square.rs`).
//!
//! **Nodes.** The path passes exactly through every node: nodes are points
//! of the list from the start and are never moved or projected, and the
//! pieces that meet at a node start and end with
//! `PathPoint::from_surface_point` of it. Two curves that share a node
//! therefore share a path point, bit for bit.

use glam::{DVec3, Vec3A};
use mou_math::Ray;
use mou_mesh::{Bvh, PathPoint, SurfacePath, SurfacePoint, Topology, VertexId};

use crate::fair::{FAIR_DONE_MM, FAIR_GAIN, FAIR_HALVINGS, FAIR_ROUNDS, FAIR_STITCHES, Fairing};
use crate::retrace::{Retracer, canonical_key};
use crate::solver::{GeodesicError, GeodesicSolver};
use crate::spline::{Span, mirrored, reflected};

/// Largest distance in space between two consecutive points of a spline
/// before a point is added between them, mm (decision D19). At the
/// curvatures of a body (radii above 30 mm) a chord of this length is within
/// 0.1 mm of its arc. The points of a finished spline are about half this
/// to this apart.
pub const SPLINE_STEP_MM: f64 = 5.0;

/// Length on the surface, mm, above which the geodesic that joins two
/// consecutive points of a spline counts as a stretch that did not follow
/// the spline ([`CurveInfo::fallback_spans`]): three steps. Two points one
/// step apart in space are at most this far on the surface across any
/// crease of the mesh that is not folded tighter than 40°.
pub const MAX_SURFACE_STEP_MM: f64 = 3.0 * SPLINE_STEP_MM;

/// A new point closer than this, mm, to one of the two it should lie
/// between has not moved into the gap: the gap is one the projection cannot
/// enter, and the point is not accepted. A sixteenth of the step: no two
/// consecutive points of a spline are closer than 0.3 mm.
const MIN_STEP_MM: f64 = SPLINE_STEP_MM / 16.0;

/// Cosine of the sharpest turn that the path of a spline may make where two
/// pieces meet at a point that is not a node: 120°. A smooth line sampled
/// every few millimetres turns by a few degrees per point, and a piece over
/// a crease of the mesh by the angle of the crease; a sharper turn is the
/// line going back over itself, and the point is left out (see `stitch`).
const MAX_TURN_COS: f64 = -0.5;

/// Most levels of refinement: enough to bring a span of several kilometres
/// down to the step. A bound for the loop; the spans of a body take six to
/// eight.
const MAX_LEVELS: u32 = 24;

/// Two points closer than this in space, mm, are one point for the spline:
/// neither is used as the neighbour of the other, for the tangent of the
/// spline or for the lift (a direction between two nodes a micrometre apart
/// is noise).
const MIN_NODE_GAP_MM: f64 = 1e-3;

/// Shortest mean of the two unit normals of its parents that still tells a
/// new point which side the surface faces: the length of the mean is the
/// cosine of half the angle between the two, and 0.25 is 151° apart.
const MIN_REFERENCE_NORMAL: f32 = 0.25;

/// How far off to a side of the line, mm, the closest point of the surface may be
/// before the one straight out is looked for (module docs, "Reprojection").
/// On the reference garments of `tests/golden/` at the nine sizes only the
/// long spans of the necklines of `abito-monospalla` are over 3 mm; where the
/// line jumped under the arm it was 5 to 13.
const ASIDE_MM: f64 = 5.0;

/// The point straight out is as near as the closest if its distance is at most
/// this many times that of the closest. Measured where the line jumped under
/// the arm: 1.03 to 1.06; on the necklines of `abito-monospalla`, over
/// [`ASIDE_MM`], 1.064 to 1.74: those lines keep every bit.
const AS_NEAR: f64 = 1.06;

/// Added to the reach of the reprojection, mm: positions are rounded to
/// `f32`, and a point right next to its parent must still find the parent's
/// face.
const REACH_SLACK_MM: f32 = 0.01;

/// Points a spline may have for every step of the distance between its
/// nodes, plus [`EXTRA_POINTS`] per node. A line on the surface is longer
/// than the chords between its nodes, by half as much again around a limb
/// held by three nodes, and its points are closer than the step: three per
/// step in the worst sane case. Past the allowance the refinement stops and
/// the remaining intervals are joined as they are, so the cost of a curve
/// stays proportional to the distance between its nodes even when every
/// projection lands somewhere else (a spline along the middle of a limb).
const POINTS_PER_STEP: f64 = 6.0;
const EXTRA_POINTS: usize = 64;

/// How a curve runs between its nodes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CurveKind {
    /// The locally shortest path from each node to the next: the same line
    /// for the same two nodes, whichever comes first.
    Geodesic,
    /// A smooth line through the nodes. With two nodes it is the geodesic.
    Spline,
}

/// What an open spline does at one of its two ends.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum SplineEnd {
    /// Nothing follows: the line leaves its end along the chord to the next
    /// node, with no curvature there.
    #[default]
    Free,
    /// The line goes on beyond the end as its own mirror image in the plane
    /// through the end with the unit normal `normal`: it leaves the end
    /// along `normal`, square to the plane, so that the line and its image
    /// are one smooth line. The missing neighbour of the end is the mirror
    /// image of the next node (review of M3 stage B, M3).
    ///
    /// For an end on the middle line of the body the normal is the
    /// direction of the surface that is square to the middle line there, in
    /// the face it points into (the [module docs](self), "Ends on the plane
    /// of symmetry"): the caller knows the middle line, the evaluator does
    /// not look for it. A normal that is not finite or not of unit length
    /// within 1e-6 counts as [`SplineEnd::Free`].
    Mirror { normal: DVec3 },
}

/// What an open spline does at its first and at its last node
/// ([`CurveEvaluator::evaluate_with_ends`]). The default is free at both.
///
/// Only a spline of three nodes or more reads it: a geodesic curve, a
/// spline of two nodes (the geodesic, D19) and a closed curve have no ends
/// to shape.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct SplineEnds {
    pub first: SplineEnd,
    pub last: SplineEnd,
}

impl SplineEnds {
    /// Free at both ends.
    pub const FREE: Self = Self {
        first: SplineEnd::Free,
        last: SplineEnd::Free,
    };
}

/// A normal of [`SplineEnd::Mirror`] is of unit length within this.
const UNIT_NORMAL_TOL: f64 = 1e-6;

/// The body a curve lies on: the mesh at its current size.
#[derive(Debug, Clone, Copy)]
pub struct BodySurface<'a> {
    pub topo: &'a Topology,
    /// One position per vertex, mm.
    pub pos: &'a [Vec3A],
    /// One unit normal per vertex (`mou_mesh::vertex_normals`), for the same
    /// positions.
    pub normals: &'a [Vec3A],
    /// Built or last refitted with `topo` and `pos`.
    pub bvh: &'a Bvh,
}

/// A curve evaluated on the surface.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CurvePath {
    /// Always passes `SurfacePath::validate`.
    pub path: SurfacePath,
    /// For every node, in order, the index in `path.points` of the point the
    /// node is at: `path.points[i] == PathPoint::from_surface_point(node)`.
    ///
    /// Starts at 0 and never decreases; two nodes at the same point have the
    /// same index. Span `k` of the curve is the run of points from
    /// `node_index[k]` to `node_index[k + 1]`, both included; in a closed
    /// path the last span runs from `node_index[n - 1]` to
    /// `path.points.len()`, which stands for the first point again.
    ///
    /// For the same reason, in a closed path a last node that coincides with
    /// the first one has the index `path.points.len()`: indices of a closed
    /// path are to be read modulo the number of points, as
    /// [`CurvePath::node_point`] does.
    pub node_index: Vec<u32>,
}

impl CurvePath {
    /// An empty curve.
    pub fn new() -> Self {
        Self::default()
    }

    /// The path point of node `node`; `None` if there is no such node.
    pub fn node_point(&self, node: usize) -> Option<PathPoint> {
        let index = *self.node_index.get(node)? as usize;
        let points = &self.path.points;
        // Only the wrapped index of a closed path is out of range.
        points.get(index).or_else(|| points.first()).copied()
    }
}

/// What [`CurveEvaluator::evaluate`] produced.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CurveInfo {
    /// Length of the path, mm: `SurfacePath::length` of it.
    pub length_mm: f64,
    /// Stretches of a spline, longer than [`MAX_SURFACE_STEP_MM`], that could
    /// not follow the spline and are the geodesic between their two ends: a
    /// gap the projection could not enter, or a place with no surface facing
    /// the right way (see the [module docs](self)). Always 0 for a geodesic
    /// curve; 0 for a spline on the open parts of the body.
    pub fallback_spans: u32,
}

/// Why a curve could not be evaluated.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum CurveError {
    /// Node `node` is not a point of the topology
    /// ([`SurfacePoint::is_on`]) or its position is not finite.
    #[error("node {node} is not on the mesh or has no finite position")]
    InvalidNode { node: u32 },
    /// The two nodes of span `span` (from node `span` to the next one) are
    /// on parts of the surface that no path joins.
    #[error("the nodes of span {span} are not connected by the surface")]
    Unreachable { span: u32 },
    /// The topology is not the one the evaluator was built for, or positions,
    /// normals or BVH are not those of that topology.
    #[error("the mesh is not the one the evaluator was built for")]
    MeshMismatch,
}

/// Evaluates curves on one topology. Holds only scratch memory, a
/// [`GeodesicSolver`] included: one evaluator serves every size of the body
/// and every curve.
#[derive(Debug, Clone)]
pub struct CurveEvaluator {
    solver: GeodesicSolver,
    vertex_count: usize,
    face_count: usize,
    /// The points of the curve being evaluated, and the next level of them.
    points: Vec<Sample>,
    refined: Vec<Sample>,
    /// The spans of the spline in space, one per node that starts one.
    spans: Vec<Span>,
    /// Knots of one turn of a closed spline.
    period: f64,
    /// The unit normals of the planes the open spline being evaluated is
    /// mirrored in at its first and at its last node
    /// ([`SplineEnd::Mirror`]), if it is.
    mirrors: [Option<DVec3>; 2],
    /// The geodesic between two points, before it is appended.
    piece: SurfacePath,
    /// Writes every stretch of `piece` in its one way (module docs, "One
    /// stretch, one way").
    retracer: Retracer,
    /// The line laid flat and the shifts that take its corners out (module
    /// docs, "Fairing").
    fairing: Fairing,
    /// Whether splines are faired: [`FAIR_SPLINES`], unless set otherwise
    /// ([`CurveEvaluator::set_fairing`]).
    fair: bool,
}

/// Whether a new evaluator fairs its splines (module docs, "Fairing").
///
/// On. What it does to the reference garments: the armhole of the golden
/// bodice has no corners at any size, moves by up to 0.8 mm and is 0.44 to
/// 0.55 mm shorter at sizes 50 to 54 (`docs/DECISIONS.md`, "M3-T03": the
/// smooth line through the same nodes *is* that much shorter than the
/// scalloped one). The tests turn it off and on to measure what it does
/// ([`CurveEvaluator::set_fairing`]).
const FAIR_SPLINES: bool = true;

/// The mirror image of the vector `v` in a plane with the unit normal
/// `normal`.
#[inline]
fn image(v: DVec3, normal: DVec3) -> DVec3 {
    v - normal * (2.0 * v.dot(normal))
}

/// "Not a node" in [`Sample::node`].
const NO_NODE: u32 = u32::MAX;

/// A point of the curve on the surface.
#[derive(Debug, Clone, Copy)]
struct Sample {
    point: SurfacePoint,
    /// Where `point` is in space.
    at: DVec3,
    /// Unit normal of the body there; zero if unknown or not needed.
    normal: Vec3A,
    /// Index of the node this point is, or [`NO_NODE`].
    node: u32,
    /// While refining: whether the interval from this point to the next may
    /// still be halved. While stitching: whether the piece that reached this
    /// point was counted as a fallback stretch.
    open: bool,
    /// The span of the spline the point belongs to (for a node, the one
    /// that starts there) and the fraction of it the point is at.
    span: u32,
    fraction: f64,
    /// Knot of the point: the parameter of the whole spline, which grows
    /// along the curve. On a closed curve, less than one turn.
    knot: f64,
    /// From the point of the spline in space at `knot` to `at`: what the
    /// surface did to the spline there. Zero at the nodes.
    lift: DVec3,
    /// While stitching: the index in the path of the point this one became.
    joined: u32,
}

/// Initial capacity of the lists of points: a spline of 2.5 m at least. A
/// longer one makes them grow once.
const POINT_CAPACITY: usize = 1024;

/// Initial capacity of the list of spans: more nodes make it grow once.
const NODE_CAPACITY: usize = 64;

impl CurveEvaluator {
    /// Allocates the scratch memory for curves on `topo`: that of a
    /// [`GeodesicSolver`] (about 1.5 MB for the body) and about 0.5 MB of
    /// its own (two lists of points, and the line laid flat for the
    /// fairing). After this, [`CurveEvaluator::evaluate`] does not allocate,
    /// as long as the output keeps its capacity from one call to the next.
    pub fn new(topo: &Topology) -> Self {
        // A geodesic between two points of a spline is a few points; one
        // that replaces a whole span crosses about √F faces. Sized like the
        // solver's strip. Truncation is the intent: a size estimate.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let piece = 16 * (f64::from(topo.face_count()).sqrt() as usize) + 64;
        Self {
            solver: GeodesicSolver::new(topo),
            vertex_count: topo.vertex_count() as usize,
            face_count: topo.face_count() as usize,
            points: Vec::with_capacity(POINT_CAPACITY),
            refined: Vec::with_capacity(POINT_CAPACITY),
            spans: Vec::with_capacity(NODE_CAPACITY),
            period: 0.0,
            mirrors: [None; 2],
            piece: SurfacePath {
                points: Vec::with_capacity(piece),
                closed: false,
            },
            retracer: Retracer::with_capacity(piece),
            fairing: Fairing::with_capacity(POINT_CAPACITY),
            fair: FAIR_SPLINES,
        }
    }

    /// Turns the fairing of splines on or off (module docs, "Fairing"), for
    /// the curves evaluated from now on: what a new evaluator does is
    /// `FAIR_SPLINES`. With it off a spline is the line of M1 and M2,
    /// corners included; the tests turn it on and off to measure what it
    /// does.
    #[doc(hidden)]
    pub fn set_fairing(&mut self, on: bool) {
        self.fair = on;
    }

    /// The geodesic solver of this evaluator, for callers that need single
    /// geodesics on the same topology without a second set of scratch
    /// buffers.
    pub fn solver(&mut self) -> &mut GeodesicSolver {
        &mut self.solver
    }

    /// Writes into `out` the curve through `nodes` on `body`.
    ///
    /// `nodes` are the nodes in order, each one once. With `closed` a last
    /// span joins the last node to the first: the first node is **not**
    /// repeated at the end of `nodes` (a closed curve of the document, which
    /// repeats it, is passed without its last entry).
    ///
    /// `out` is overwritten:
    /// - `out.path` always passes `SurfacePath::validate` and goes exactly
    ///   through every node, in order; `out.node_index` says where
    ///   ([`CurvePath::node_index`]).
    /// - `out.path.closed` is `closed`, unless the loop collapsed to fewer
    ///   than three points (all the nodes at one point, or on two points of
    ///   one face): then the path is left open and ends on the point it
    ///   started from.
    /// - No nodes give an empty path, one node a path of one point.
    /// - Away from the nodes a spline does not fold back on itself (see the
    ///   [module docs](self), "No folds"). The path is valid, not simple: it
    ///   may cross itself or pass twice through one point.
    /// - Laid flat with the surface, a spline has no corner that the spline
    ///   in space does not have, where moving its points by a millimetre can
    ///   take it out ([module docs](self), "Fairing").
    ///
    /// A spline of two nodes is the geodesic between them. A geodesic
    /// between two nodes does not depend on which comes first: with the
    /// nodes in the opposite order an open geodesic curve, or a spline of
    /// two nodes, has the same path points in the opposite order, bit for
    /// bit (see the [module docs](self), "One way"; the two lengths are sums
    /// of the same terms in opposite orders, equal but for the rounding of
    /// the last bits). Nodes may
    /// coincide or be anywhere on the mesh: inside a face, on an edge, on a
    /// vertex.
    ///
    /// Does not allocate once the buffers of `out` have grown to the size of
    /// the curve. The result depends only on the arguments, not on earlier
    /// calls.
    ///
    /// # Errors
    /// See [`CurveError`]. `out` is left empty.
    pub fn evaluate(
        &mut self,
        body: &BodySurface<'_>,
        nodes: &[SurfacePoint],
        kind: CurveKind,
        closed: bool,
        out: &mut CurvePath,
    ) -> Result<CurveInfo, CurveError> {
        self.evaluate_with_ends(body, nodes, kind, closed, SplineEnds::FREE, out)
    }

    /// [`CurveEvaluator::evaluate`] for a line whose ends may be on the
    /// plane of symmetry of the body: an open spline of three nodes or more
    /// leaves an end that is [`SplineEnd::Mirror`] along the normal given,
    /// wherever the next node is. With [`SplineEnds::FREE`], and for every
    /// other curve, it is `evaluate` bit for bit.
    ///
    /// The caller says which ends are on the plane, and which way is square
    /// to it there: the evaluator does not look at where the nodes are.
    ///
    /// # Errors
    /// See [`CurveError`]. `out` is left empty.
    pub fn evaluate_with_ends(
        &mut self,
        body: &BodySurface<'_>,
        nodes: &[SurfacePoint],
        kind: CurveKind,
        closed: bool,
        ends: SplineEnds,
        out: &mut CurvePath,
    ) -> Result<CurveInfo, CurveError> {
        let _span = tracing::trace_span!("curve").entered();
        out.path.points.clear();
        out.path.closed = false;
        out.node_index.clear();
        let result = self.build(body, nodes, kind, closed, ends, out);
        if result.is_err() {
            out.path.points.clear();
            out.path.closed = false;
            out.node_index.clear();
        }
        result
    }

    fn build(
        &mut self,
        body: &BodySurface<'_>,
        nodes: &[SurfacePoint],
        kind: CurveKind,
        closed: bool,
        ends: SplineEnds,
        out: &mut CurvePath,
    ) -> Result<CurveInfo, CurveError> {
        let topo = body.topo;
        if topo.vertex_count() as usize != self.vertex_count
            || topo.face_count() as usize != self.face_count
            || body.pos.len() < self.vertex_count
            || body.normals.len() < self.vertex_count
            || body.bvh.faces().len() != self.face_count
        {
            return Err(CurveError::MeshMismatch);
        }
        // Two nodes have no shape to give to a spline: the geodesic (D19).
        let spline = kind == CurveKind::Spline && nodes.len() > 2;
        // A loop needs two nodes; a single one is a point.
        let closed = closed && nodes.len() > 1;

        // The curve starts as its nodes.
        self.points.clear();
        for (i, node) in nodes.iter().enumerate() {
            let at = if node.is_on(topo) {
                PathPoint::from_surface_point(topo, *node).position_f64(topo, body.pos)
            } else {
                DVec3::NAN
            };
            if !at.is_finite() {
                return Err(CurveError::InvalidNode { node: index_u32(i) });
            }
            self.points.push(Sample {
                point: *node,
                at,
                normal: if spline {
                    normal_at(body, *node)
                } else {
                    Vec3A::ZERO
                },
                node: index_u32(i),
                open: spline,
                span: index_u32(i),
                fraction: 0.0,
                knot: 0.0,
                lift: DVec3::ZERO,
                joined: 0,
            });
        }
        if spline {
            self.lay_spline(closed, ends);
            self.refine(body, closed);
        }
        let mut fallback_spans = self.stitch(body, closed, spline, out)?;
        if spline && self.fair {
            fallback_spans = self.fair_spline(body, closed, out, fallback_spans)?;
        }
        Ok(CurveInfo {
            length_mm: out.path.length(topo, body.pos),
            fallback_spans,
        })
    }

    /// Refines `self.points` until no two consecutive points are more than
    /// [`SPLINE_STEP_MM`] apart, except across the intervals that cannot be
    /// halved (see the [module docs](self)).
    ///
    /// Every level reads the points of the level before and writes the next
    /// list: a new point depends on the old ones only, so the result does
    /// not depend on the order in which the intervals are visited.
    fn refine(&mut self, body: &BodySurface<'_>, closed: bool) {
        let count = self.points.len();
        let chords: f64 = (0..if closed { count } else { count - 1 })
            .map(|k| self.points[k].at.distance(self.points[(k + 1) % count].at))
            .sum();
        // Truncation is the intent: an allowance, finite because the nodes are.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let allowance = (chords / SPLINE_STEP_MM * POINTS_PER_STEP) as usize + EXTRA_POINTS * count;

        for _ in 0..MAX_LEVELS {
            let count = self.points.len();
            let intervals = if closed { count } else { count - 1 };
            let mut room = allowance.saturating_sub(count);
            let mut added = false;
            self.refined.clear();
            for k in 0..count {
                let mut a = self.points[k];
                if k >= intervals {
                    // The last point of an open curve starts no interval.
                    a.open = false;
                } else if a.open {
                    let b = self.points[(k + 1) % count];
                    let middle = if a.at.distance(b.at) > SPLINE_STEP_MM && room > 0 {
                        self.midpoint(body, k, closed)
                    } else {
                        None
                    };
                    if let Some(middle) = middle {
                        self.refined.push(a);
                        self.refined.push(middle);
                        room -= 1;
                        added = true;
                        continue;
                    }
                    // Short enough, or it cannot be halved: settled.
                    a.open = false;
                }
                self.refined.push(a);
            }
            std::mem::swap(&mut self.points, &mut self.refined);
            if !added {
                break;
            }
        }
    }

    /// Lays the spline in space through the nodes, which are the points of
    /// `self.points`: one span per node that starts one, and the knot of
    /// every node.
    ///
    /// The neighbour that gives a span its tangent at a node is the nearest
    /// node on that side that is not at the same place (around the loop, if
    /// the curve is closed): a cluster of coincident nodes counts as one.
    /// Where there is none, at the ends of an open curve, it is the other
    /// end of the span mirrored through the end (see [`mirrored`]) or, at an
    /// end that is [`SplineEnd::Mirror`], in the plane given (see
    /// [`reflected`]).
    fn lay_spline(&mut self, closed: bool, ends: SplineEnds) {
        self.mirrors = [ends.first, ends.last].map(|end| match end {
            // Also false for NaN. A closed curve has no ends.
            SplineEnd::Mirror { normal }
                if !closed && (normal.length() - 1.0).abs() <= UNIT_NORMAL_TOL =>
            {
                Some(normal)
            }
            _ => None,
        });
        let [first, last] = self.mirrors;
        let ghost = |mirror: Option<DVec3>, at: DVec3, inner: DVec3| match mirror {
            Some(normal) => reflected(at, inner, normal),
            None => mirrored(at, inner),
        };
        let points = &mut self.points;
        let count = points.len();
        let spans = if closed { count } else { count - 1 };
        self.spans.clear();
        let mut knot = 0.0;
        for i in 0..count {
            points[i].knot = knot;
            if i >= spans {
                break;
            }
            let j = (i + 1) % count;
            let (a, b) = (points[i].at, points[j].at);
            let before = (1..count)
                .map_while(|step| match (i.checked_sub(step), closed) {
                    (Some(index), _) => Some(index),
                    (None, true) => Some(i + count - step),
                    (None, false) => None,
                })
                .map(|index| points[index].at)
                .find(|p| p.distance(a) >= MIN_NODE_GAP_MM)
                .unwrap_or_else(|| ghost(first, a, b));
            let after = (2..=count)
                .map_while(|step| match (i + step < count, closed) {
                    (true, _) => Some(i + step),
                    (false, true) => Some(i + step - count),
                    (false, false) => None,
                })
                .map(|index| points[index].at)
                .find(|p| p.distance(b) >= MIN_NODE_GAP_MM)
                .unwrap_or_else(|| ghost(last, b, a));
            let curve = Span::new([before, a, b, after]);
            self.spans.push(curve);
            knot += curve.width();
        }
        self.period = knot;
    }

    /// The point to add between point `k` and the next one (see the
    /// [module docs](self), "Spline, by halving"). `None` if it cannot be
    /// projected or does not come to lie between the two.
    fn midpoint(&self, body: &BodySurface<'_>, k: usize, closed: bool) -> Option<Sample> {
        let points = &self.points;
        let count = points.len();
        let (a, b) = (points[k], points[(k + 1) % count]);

        // The two points are in one span of the spline, `b` possibly the
        // node that ends it: the new point is halfway between them in the
        // parameter of that span.
        let span = self.spans.get(a.span as usize)?;
        let width = span.width();
        let b_fraction = if b.node == NO_NODE { b.fraction } else { 1.0 };
        let fraction = f64::midpoint(a.fraction, b_fraction);
        let b_knot = a.knot + (b_fraction - a.fraction) * width;
        let knot = a.knot + (fraction - a.fraction) * width;
        // Also false for NaN.
        if !(a.knot < knot && knot < b_knot) {
            return None;
        }
        let on_spline = span.at(fraction);

        // The lift of the new point, from those of the two points and of one
        // neighbour on each side: the nearest that is not at the same place
        // (coincident nodes have the same knot). Around the loop the knots
        // go on by one period.
        let mut knots = [0.0; 4];
        let mut lifts = [DVec3::ZERO; 4];
        let mut len = 0;
        let before = (1..count)
            .map_while(|step| match (k.checked_sub(step), closed) {
                (Some(index), _) => Some((index, 0.0)),
                (None, true) => Some((k + count - step, -self.period)),
                (None, false) => None,
            })
            .map(|(index, turn)| (points[index], points[index].knot + turn))
            .find(|(p, _)| p.at.distance(a.at) >= MIN_NODE_GAP_MM)
            .filter(|&(_, p_knot)| p_knot < a.knot);
        if let Some((p, p_knot)) = before {
            (knots[len], lifts[len]) = (p_knot, p.lift);
            len += 1;
        } else if let Some(normal) = self.mirrors[0] {
            // `a` is the first node of a line that goes on as its mirror
            // image: the neighbour before it is the image of `b`, as far
            // back in the knots, with the image of its lift (module docs,
            // "Ends on the plane of symmetry").
            (knots[len], lifts[len]) = (2.0 * a.knot - b_knot, image(b.lift, normal));
            len += 1;
        }
        (knots[len], lifts[len]) = (a.knot, a.lift);
        (knots[len + 1], lifts[len + 1]) = (b_knot, b.lift);
        len += 2;
        // `b` itself may be past the end of the list: its knot is `b_knot`
        // either way, and the turn of what follows is counted from `k`.
        let after = (2..=count)
            .map_while(|step| match (k + step < count, closed) {
                (true, _) => Some((k + step, 0.0)),
                (false, true) => Some((k + step - count, self.period)),
                (false, false) => None,
            })
            .map(|(index, turn)| (points[index], points[index].knot + turn))
            .find(|(p, _)| p.at.distance(b.at) >= MIN_NODE_GAP_MM)
            .filter(|&(_, p_knot)| p_knot > b_knot);
        if let Some((p, p_knot)) = after {
            (knots[len], lifts[len]) = (p_knot, p.lift);
            len += 1;
        } else if let Some(normal) = self.mirrors[1] {
            // `b` is the last node: the neighbour after it is the image of
            // `a`.
            (knots[len], lifts[len]) = (2.0 * b_knot - a.knot, image(a.lift, normal));
            len += 1;
        }
        let cubic = interpolate(&knots[..len], &lifts[..len], knot);
        // The second estimate, for when the first finds nothing or does not
        // land between the two points (a cubic through lifts of 100 mm and
        // more, where the spline in space cuts through the body, overshoots
        // by more than the few millimetres between the two): the lift
        // halfway along the straight line between theirs. It puts the target
        // at the middle of the chord, moved by the sagitta of the spline
        // over the interval.
        let straight = a.lift.lerp(b.lift, (knot - a.knot) / (b_knot - a.knot));

        // The side the body faces between the two points.
        let reference = (a.normal + b.normal) * 0.5;
        // False for NaN too.
        let tells = reference.length_squared() >= MIN_REFERENCE_NORMAL * MIN_REFERENCE_NORMAL;
        if !tells {
            return None;
        }
        let (topo, pos) = (body.topo, body.pos);
        for lift in [cubic, straight] {
            let target = on_spline + lift;
            // Both points are on the surface: the closest point is no
            // farther than the nearer of the two.
            #[allow(clippy::cast_possible_truncation)]
            let reach = target.distance(a.at).min(target.distance(b.at)) as f32 + REACH_SLACK_MM;
            let hit = body
                .bvh
                .closest_point(topo, pos, target.as_vec3a(), reach, |face| {
                    // The sign of the dot product with the face's own normal
                    // (not normalized: only the sign matters). A face
                    // without area has no side and is refused.
                    topo.face_positions(face, pos)
                        .is_some_and(|[p, q, r]| (q - p).cross(r - p).dot(reference) > 0.0)
                });
            let Some(hit) = hit else {
                continue;
            };
            let closest = (hit.point, hit.position.as_dvec3());
            let (point, at) =
                straight_out(body, [a.at, b.at], target, closest.1, reference).unwrap_or(closest);
            // Between the two: seen from the new point they are on opposite
            // sides (an angle of 90° or more, which is the ball that has
            // them as poles), so that going from one to the other through
            // it does not turn back. And not on top of either: there the
            // projection has not entered the gap. Both false for NaN.
            let between = (a.at - at).dot(b.at - at) <= 0.0
                && at.distance(a.at) >= MIN_STEP_MM
                && at.distance(b.at) >= MIN_STEP_MM;
            if between {
                return Some(Sample {
                    point,
                    at,
                    normal: normal_at(body, point),
                    node: NO_NODE,
                    open: true,
                    span: a.span,
                    fraction,
                    knot,
                    lift: at - on_spline,
                    joined: 0,
                });
            }
        }
        None
    }

    /// Joins the consecutive points of `self.points` into `out`, and returns
    /// the number of stretches of a spline that fell back to a geodesic.
    ///
    /// A point that is not a node and that no path reaches from the one
    /// before (a projection that landed on another component of the mesh)
    /// is skipped. Two nodes that no path joins are an error.
    ///
    /// So is skipped, after the fact, a point that is not a node where the
    /// path would turn back by more than 120° ([`MAX_TURN_COS`]): the piece
    /// that reached it is taken out of the path again and the point before
    /// is joined to the one after. The points come from `refine` in the
    /// order of their knots and between their parents, so this is rare: it
    /// takes two points a fraction of a millimetre apart next to an edge of
    /// the mesh, or a spline bent tighter than its step between nodes a few
    /// millimetres apart. What it guarantees is checked on the path itself,
    /// where the pieces meet.
    fn stitch(
        &mut self,
        body: &BodySurface<'_>,
        closed: bool,
        spline: bool,
        out: &mut CurvePath,
    ) -> Result<u32, CurveError> {
        let (topo, pos) = (body.topo, body.pos);
        let Some(first) = self.points.first().copied() else {
            return Ok(0);
        };
        let path = &mut out.path.points;
        path.push(PathPoint::from_surface_point(topo, first.point));
        out.node_index.push(0);
        let count = self.points.len();
        // The points joined so far are the first `joined` of `self.points`,
        // a stack: one is written there when it is joined, no further on
        // than where it was read from.
        (self.points[0].open, self.points[0].joined) = (false, 0);
        let mut joined = 1;
        // The node the stretch being joined started from.
        let mut span = 0;
        let mut fallback_spans = 0;
        for k in 1..count + usize::from(closed) {
            let to = self.points[k % count];
            // Ends by joining `to` or by skipping it; goes round again each
            // time a point already joined is taken out, and there are
            // finitely many.
            loop {
                let from = self.points[joined - 1];
                // Between two nodes the geodesic is the one from the lesser
                // node to the greater, whichever way the curve runs (module
                // docs, "One way"). Without a spline every point is a node.
                let turned = !spline
                    && canonical_key(&PathPoint::from_surface_point(topo, to.point))
                        < canonical_key(&PathPoint::from_surface_point(topo, from.point));
                let (start, end) = if turned {
                    (to.point, from.point)
                } else {
                    (from.point, to.point)
                };
                match self
                    .solver
                    .shortest_path(topo, pos, start, end, &mut self.piece)
                {
                    Ok(info) => {
                        // The same stretch in two lines has the same points
                        // (module docs, "One stretch, one way"). The points
                        // of a spline that are not nodes are of this curve
                        // alone; a piece is turned only between two nodes.
                        let alone = [from.node == NO_NODE, to.node == NO_NODE];
                        self.retracer
                            .retrace(topo, pos, &mut self.piece.points, alone);
                        if turned {
                            // In place: the points of a path are places, and
                            // a path read backwards is as valid.
                            self.piece.points.reverse();
                        }
                        // `piece` starts with the point `path` ends on: both
                        // are `from_surface_point` of `from`. That shared
                        // point is what makes the concatenation valid: the
                        // first new point shares a face with it because the
                        // piece is valid. Two points at the same place give
                        // a piece of one point, which adds nothing.
                        //
                        // Valid is all it is. No two *consecutive* points of
                        // the result are equal, but the line may pass again
                        // through a point it has been at, or cross itself: a
                        // spline through nodes laid out as an eight does.
                        debug_assert_eq!(self.piece.points.first(), path.last());
                        if from.node == NO_NODE && turns_back(topo, pos, path, &self.piece.points) {
                            // `from` is not the first point, which is a node:
                            // there is one before it, and the path goes back
                            // to end there.
                            joined -= 1;
                            fallback_spans -= u32::from(from.open);
                            path.truncate(self.points[joined - 1].joined as usize + 1);
                            continue;
                        }
                        path.extend_from_slice(self.piece.points.get(1..).unwrap_or(&[]));
                        let long = spline && info.length_mm > MAX_SURFACE_STEP_MM;
                        fallback_spans += u32::from(long);
                        // The first point again, at the end of a loop, is
                        // not joined twice.
                        if k < count {
                            self.points[joined] = Sample {
                                open: long,
                                joined: index_u32(path.len() - 1),
                                ..to
                            };
                            joined += 1;
                        }
                    }
                    Err(GeodesicError::Unreachable) if to.node == NO_NODE => {}
                    Err(GeodesicError::Unreachable) => {
                        return Err(CurveError::Unreachable { span });
                    }
                    // The nodes were checked and the other points come from
                    // the BVH: only a mesh that is not the evaluator's can
                    // make the solver refuse them.
                    Err(GeodesicError::InvalidPoint | GeodesicError::MeshMismatch) => {
                        return Err(CurveError::MeshMismatch);
                    }
                }
                break;
            }
            if to.node != NO_NODE && k < count {
                debug_assert_eq!(
                    path.last(),
                    Some(&PathPoint::from_surface_point(topo, to.point)),
                    "a span ends on its node"
                );
                out.node_index.push(index_u32(path.len() - 1));
                span = to.node;
            }
        }

        // The last span of a closed curve ended on the first point again. A
        // closed path does not repeat it; and it needs three points, so a
        // loop that collapsed stays as the open path it is.
        if closed && path.len() >= 4 {
            debug_assert_eq!(path.first(), path.last());
            path.pop();
            out.path.closed = true;
        }
        // What is left of the list is the points that are in the path.
        self.points.truncate(joined);
        Ok(fallback_spans)
    }

    /// Fairs the spline just stitched into `out` (module docs, "Fairing"):
    /// moves the points around its corners sideways on the surface and
    /// stitches the line again, round after round. Returns the number of
    /// stretches left to a geodesic in the line that is in `out` at the end.
    ///
    /// A line without corners is left exactly as it was stitched. A round is
    /// kept only if the line it gives is better: lower energy, no point lost
    /// on the way (the stitching takes out a point where the path would
    /// fold), no stretch more left to a geodesic, no piece gone another way
    /// round a hill and the line no longer than it was. Otherwise the points
    /// that took the line through a vertex are held and the round is solved
    /// again without them; failing that it is tried with half the shifts,
    /// [`FAIR_HALVINGS`] times; and then the line stays as the last round
    /// that was kept left it.
    fn fair_spline(
        &mut self,
        body: &BodySurface<'_>,
        closed: bool,
        out: &mut CurvePath,
        fallback_spans: u32,
    ) -> Result<u32, CurveError> {
        let (topo, pos) = (body.topo, body.pos);
        // A loop that collapsed is an open path that ends where it started.
        if out.path.closed != closed {
            return Ok(fallback_spans);
        }
        self.fairing.measure(
            topo,
            pos,
            &out.path,
            self.points.iter().map(|p| (p.joined, p.node != NO_NODE)),
        );
        self.fairing.keep();
        let count = self.points.len();
        // The turn of the spline in space at each of its points: between
        // the chords of the spline itself, before the surface moved it.
        let (points, spans) = (&self.points, &self.spans);
        let on_spline = |j: usize| {
            let point = &points[j];
            match spans.get(point.span as usize) {
                Some(span) if point.node == NO_NODE => span.at(point.fraction),
                // A node is a point of the spline as it is.
                _ => point.at,
            }
        };
        let in_space = (0..count).map(|j| {
            let (before, after) = if closed {
                ((j + count - 1) % count, (j + 1) % count)
            } else {
                (j.saturating_sub(1), (j + 1).min(count - 1))
            };
            let here = on_spline(j);
            (here - on_spline(before)).angle_between(on_spline(after) - here)
        });
        if !self.fairing.begin(in_space) {
            return Ok(fallback_spans);
        }
        // The line as it is: what a round starts from and goes back to.
        self.refined.clear();
        self.refined.extend_from_slice(&self.points);
        let mut fallback = fallback_spans;
        let mut energy = self.fairing.energy(None);
        // Whether `out` holds the line that is kept, or one that was tried.
        let mut kept = true;
        let mut stitches = 0;
        'rounds: for _ in 0..FAIR_ROUNDS {
            self.fairing.frames(topo, pos, &out.path);
            let mut scale = 1.0;
            let mut halvings = 0;
            loop {
                if stitches >= FAIR_STITCHES || self.fairing.solve() * scale < FAIR_DONE_MM {
                    break 'rounds;
                }
                self.points.clear();
                self.points.extend_from_slice(&self.refined);
                for (j, sample) in self.points.iter_mut().enumerate() {
                    if let Some(point) = self.fairing.trial(topo, pos, j, scale) {
                        sample.point = point;
                        sample.at =
                            PathPoint::from_surface_point(topo, point).position_f64(topo, pos);
                    }
                }
                let left = self.stitch_again(body, closed, out)?;
                stitches += 1;
                kept = false;
                let whole =
                    self.points.len() == count && out.path.closed == closed && left <= fallback;
                if whole {
                    self.fairing.measure(
                        topo,
                        pos,
                        &out.path,
                        self.points.iter().map(|p| (p.joined, p.node != NO_NODE)),
                    );
                    let tried = self.fairing.energy(Some(scale));
                    // Also false for NaN.
                    if tried < energy && self.fairing.same_way(scale) {
                        self.fairing.accept(scale);
                        let gain = energy - tried;
                        energy = tried;
                        fallback = left;
                        kept = true;
                        self.refined.clear();
                        self.refined.extend_from_slice(&self.points);
                        if gain < FAIR_GAIN * energy {
                            break 'rounds;
                        }
                        continue 'rounds;
                    }
                    // Through a vertex: again, without the points that took
                    // the line there.
                    if self.fairing.hold_caught() {
                        continue;
                    }
                }
                if halvings == FAIR_HALVINGS {
                    break 'rounds;
                }
                halvings += 1;
                scale *= 0.5;
            }
        }
        if !kept {
            // Back to the last line that was kept.
            self.points.clear();
            self.points.extend_from_slice(&self.refined);
            fallback = self.stitch_again(body, closed, out)?;
        }
        Ok(fallback)
    }

    /// Stitches the points of a spline, as they are now, into `out` in place
    /// of the line that is there.
    fn stitch_again(
        &mut self,
        body: &BodySurface<'_>,
        closed: bool,
        out: &mut CurvePath,
    ) -> Result<u32, CurveError> {
        out.path.points.clear();
        out.path.closed = false;
        out.node_index.clear();
        self.stitch(body, closed, true, out)
    }

    /// Total capacity of the scratch buffers of the evaluator itself, for
    /// the test that nothing grows.
    #[cfg(test)]
    fn scratch_capacity(&self) -> usize {
        self.piece.points.capacity()
            + self.retracer.capacity()
            + self.points.capacity()
            + self.refined.capacity()
            + self.spans.capacity()
            + self.fairing.capacity()
    }
}

/// The value at `knot` of the polynomial of lowest degree through the given
/// values at the given knots, which are strictly increasing (Lagrange form):
/// a cubic through four, the rule of the four-point scheme for any spacing.
fn interpolate(knots: &[f64], values: &[DVec3], knot: f64) -> DVec3 {
    let mut sum = DVec3::ZERO;
    for (i, (&at, &value)) in knots.iter().zip(values).enumerate() {
        let mut weight = 1.0;
        for (j, &other) in knots.iter().enumerate() {
            if j != i {
                weight *= (knot - other) / (at - other);
            }
        }
        sum += value * weight;
    }
    sum
}

/// Whether appending `piece` to `path`, which ends on the first point of
/// `piece`, makes a turn sharper than [`MAX_TURN_COS`] at that point: the
/// last segment of `path` against the first of `piece`, in space. Points at
/// the very place of the meeting point are passed over, on both sides.
/// False when either side has no segment, or one without a position.
///
/// Across an edge of the mesh the turn in space is no less than the turn on
/// the surface (the two faces laid flat), so that is bounded too.
fn turns_back(topo: &Topology, pos: &[Vec3A], path: &[PathPoint], piece: &[PathPoint]) -> bool {
    let Some(at) = path.last().map(|p| p.position_f64(topo, pos)) else {
        return false;
    };
    let elsewhere = |p: &PathPoint| Some(p.position_f64(topo, pos)).filter(|&p| p != at);
    let (Some(before), Some(after)) = (
        path.iter().rev().skip(1).find_map(elsewhere),
        piece.iter().skip(1).find_map(elsewhere),
    ) else {
        return false;
    };
    let (arriving, leaving) = (at - before, after - at);
    // Not normalized: the product of the lengths is on the other side.
    arriving.dot(leaving) < MAX_TURN_COS * arriving.length() * leaving.length()
}

/// The point of the surface straight out of `target`, square to the chord between
/// `ends` on the side of `reference`, if `closest`, the closest point, is off to a side of
/// the line and this one is as near (module docs, "Reprojection"). `None` leaves the
/// closest. Allocates nothing.
fn straight_out(
    body: &BodySurface<'_>,
    ends: [DVec3; 2],
    target: DVec3,
    closest: DVec3,
    reference: Vec3A,
) -> Option<(SurfacePoint, DVec3)> {
    let along = (ends[1] - ends[0]).try_normalize()?;
    let normal = reference.as_dvec3();
    let out = (normal - along * normal.dot(along)).try_normalize()?;
    let aside = (closest - target).dot(along.cross(out)).abs();
    if aside.is_nan() || aside <= ASIDE_MM {
        return None;
    }
    // Not farther than the ends either, as the closest point.
    let nearer_end = target.distance(ends[0]).min(target.distance(ends[1]));
    #[allow(clippy::cast_possible_truncation)]
    let reach = (AS_NEAR * closest.distance(target)).min(nearer_end) as f32;
    let (topo, pos) = (body.topo, body.pos);
    [out, -out]
        .into_iter()
        .filter_map(|dir| {
            let ray = Ray::new(target.as_vec3a(), dir.as_vec3a());
            let hit = body.bvh.raycast(topo, pos, &ray, reach)?;
            let [p, q, r] = topo.face_positions(hit.point.face, pos)?;
            let agrees = (q - p).cross(r - p).dot(reference) > 0.0;
            agrees.then_some(hit)
        })
        .min_by(|one, other| one.t.total_cmp(&other.t))
        .map(|hit| (hit.point, hit.point.position(topo, pos).as_dvec3()))
}

/// Unit normal of the body at `point`: the vertex normals interpolated with
/// the barycentric coordinates, or the normal of the face where those cancel
/// out; zero if neither exists.
fn normal_at(body: &BodySurface<'_>, point: SurfacePoint) -> Vec3A {
    let [a, b, c] = body.topo.face_vertices(point.face);
    let [wa, wb, wc] = point.barycentric();
    let normal = |v: VertexId| body.normals.get(v.index()).copied().unwrap_or(Vec3A::NAN);
    let smooth = (normal(a) * wa + normal(b) * wb + normal(c) * wc).normalize_or_zero();
    if smooth != Vec3A::ZERO && smooth.is_finite() {
        return smooth;
    }
    let flat = body
        .topo
        .face_positions(point.face, body.pos)
        .map_or(Vec3A::ZERO, |[p, q, r]| {
            (q - p).cross(r - p).normalize_or_zero()
        });
    if flat.is_finite() { flat } else { Vec3A::ZERO }
}

/// Indices of nodes and path points fit in `u32` like every index of the
/// mesh; saturating instead of wrapping if they ever did not.
fn index_u32(i: usize) -> u32 {
    u32::try_from(i).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;
    use mou_mesh::shapes::{self, ICOSPHERE_RADIUS_MM};
    use mou_mesh::vertex_normals;

    /// Nothing grows after `new` and one warm-up of the output: a thousand
    /// curves on the sphere that stands in for the body, closed ones and
    /// spans of half a metre included, with the fairing of splines on.
    #[test]
    fn the_scratch_does_not_grow_on_the_body_sized_sphere() {
        let shape = shapes::icosphere(shapes::ICOSPHERE_BODY_SUBDIV);
        let (topo, pos) = (&shape.topology, &shape.positions);
        let mut normals = vec![Vec3A::ZERO; pos.len()];
        vertex_normals(topo, pos, &mut normals);
        let bvh = Bvh::build(topo, pos);
        let body = BodySurface {
            topo,
            pos,
            normals: &normals,
            bvh: &bvh,
        };
        let on_sphere = |lon: f32, lat: f32| {
            let dir = Vec3A::new(lat.cos() * lon.cos(), lat.sin(), lat.cos() * lon.sin());
            bvh.closest_point(topo, pos, dir * ICOSPHERE_RADIUS_MM, 50.0, |_| true)
                .unwrap()
                .point
        };
        let mut evaluator = CurveEvaluator::new(topo);
        evaluator.set_fairing(true);
        let mut out = CurvePath::new();
        out.path.points.reserve(8192);
        out.node_index.reserve(16);
        let capacity = |evaluator: &CurveEvaluator, out: &CurvePath| {
            (
                evaluator.scratch_capacity(),
                evaluator.solver.scratch_capacity(),
                out.path.points.capacity(),
                out.node_index.capacity(),
            )
        };
        let before = capacity(&evaluator, &out);
        let mut longest = 0.0_f64;
        for i in 0..1000_u16 {
            let phase = f32::from(i) * 0.37;
            let reach = 0.2 + 0.4 * f32::from(i % 7) / 6.0;
            let nodes: Vec<_> = (0..4_u8)
                .map(|k| {
                    let turn = f32::from(k) * reach;
                    on_sphere(phase + turn, 0.5 * (phase + 2.0 * turn).sin())
                })
                .collect();
            let kind = if i % 5 == 0 {
                CurveKind::Geodesic
            } else {
                CurveKind::Spline
            };
            let info = evaluator
                .evaluate(&body, &nodes, kind, i % 3 == 0, &mut out)
                .unwrap();
            assert_eq!(out.path.validate(topo), Ok(()));
            longest = longest.max(info.length_mm);
        }
        assert!(
            longest > 1000.0,
            "no long curve among the samples: {longest}"
        );
        assert_eq!(capacity(&evaluator, &out), before);
    }
}
