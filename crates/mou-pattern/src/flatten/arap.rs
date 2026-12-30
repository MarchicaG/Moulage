//! As-rigid-as-possible flattening with a rim that keeps its lengths (D35,
//! steps 2 and 3).
//!
//! # The energy
//!
//! Liu, Zhang, Xu, Gotsman, Gortler, *A Local/Global Approach to Mesh
//! Parameterization*, SGP 2008. A flattening is linear on every triangle;
//! lay the triangle in its own plane, corners `z_j` (complex numbers,
//! counter-clockwise), images `U_j`. Any real-linear map of the plane is
//! `z ↦ α z + β z̄`: `α` is its part that is a similarity, `β` the part that
//! mirrors. With `W_j = z_{j+2} − z_{j+1}` the edge opposite corner `j` and
//! `d` twice the area,
//!
//! ```text
//! P = Σ conj(W_j) U_j = 2 i d α        Q = Σ W_j U_j = −2 i d β
//! ```
//!
//! (`Q = 0` is the Cauchy-Riemann equation of the conformal map, see
//! [`lscm`](mod@super::lscm)). The singular values are `|α| ± |β|`, the rotation
//! closest to the map is `R = α / |α|`, and the distance of the map from
//! the rotations, squared and times the area, is
//!
//! ```text
//! E_T = d ((|α| − 1)² + |β|²) = ((|P| − 2 d)² + |Q|²) / (4 d)
//! ```
//!
//! which is zero exactly when the triangle keeps its shape and its size.
//! Summed over the triangles it is what is made small. With the rotations
//! held, `E` is quadratic in the `U`: `Σ L_jk (U_j − R z_j)·(U_k − R z_k)`
//! with `L` the cotangent Laplacian, per triangle `L_jk = W_j·W_k / (2 d)`,
//! and its minimum solves `L U = b` with, per triangle and corner,
//! `b_j = R · i W_j / 2` (from `Σ_k (W_j·W_k) z_k = i d W_j`). So one
//! iteration is a *local* step (the rotation of every triangle from the
//! current `U`, in closed form) and a *global* step (a solve with a matrix
//! that never changes, factorised once per piece). The energy never goes up.
//!
//! # The rim
//!
//! A pattern is sewn along its rim: every stretch of it has to be as long
//! flat as the line is on the body, or the two sides of a seam do not meet
//! (D36). So the energy has one more term per edge of the rim, a spring
//! that wants the edge as long as it is on the body:
//!
//! ```text
//! E_b = μ_b (|U_q − U_p| − l_b)²        μ_b = RIM_STIFFNESS · √area / l_b
//! ```
//!
//! In the local step the edge has a direction, the one it has now, and the
//! term is `μ_b |U_q − U_p − l_b dir|²`: quadratic, with a matrix that does
//! not depend on the direction. The global matrix is still constant (D35).
//! With that weight an edge counts as a band of fabric `RIM_STIFFNESS √area
//! / 2` wide along it, whatever the size of the piece and of its triangles:
//! the rim is far stiffer than the fabric inside, which takes up what
//! cannot be flattened.
//!
//! A spring only makes the rim nearly true. When the steps are over every
//! stretch of the rim is made exactly as long as on the body, with the
//! smallest change in the norm of the same matrix (see [`Closing`]).
//!
//! # The rim does not kink
//!
//! The springs keep the lengths of the rim and say nothing of its shape:
//! an edge of the rim may turn about its ends for nothing. Where the body
//! has a vertex with more than a whole turn of surface around it (a
//! saddle: the crease between the chest and the arm has them, 25° to 44°
//! too many) half a millimetre inside the rim, the cheapest way to lay it
//! flat is to take all those degrees out of the two triangles of a square
//! millimetre between it and the rim, and the rim comes out with a corner
//! of 47° that is not on the body (the armhole of the reference bodice
//! from size 48 up, the crown of a sleeve; M3-T13). A cut edge of fabric
//! does not do that, and neither does who trues a pattern.
//!
//! So the rim is also a thin elastic rod: at every vertex inside a stretch
//! of it, the two edges that meet there want to keep the angle they make
//! on the body, as seen from the piece (a straight angle less the fabric
//! of the piece around the vertex):
//!
//! ```text
//! E_v = β min_R (|e₁ − R a|² + |e₂ − R b|²)
//!     = β (|e₁|² + |e₂|² + |a|² + |b|² − 2 |conj(a) e₁ + conj(b) e₂|)
//! ```
//!
//! with `a`, `b` the two edges at rest and `R` a rotation: in the local
//! step, one more rotation per vertex, in closed form as that of a
//! triangle; in the global step, a weight `β` more on the two edges, in
//! the matrix that never changes. `β` is that of a rod of bending
//! stiffness [`RIM_BENDING_MM3`], whatever the lengths of the edges
//! (Bergou et al., *Discrete Elastic Rods*, SIGGRAPH 2008, in the plane):
//! a turn of `φ` at one vertex costs `EI φ² / l`, the same turn spread
//! over a length `L` costs `EI φ² / L`, so a corner is spread over the
//! centimetres around it. The ends of a stretch are left alone: where two
//! lines meet, or a dart opens, the rim has a corner of its own, and how
//! far a dart opens is not to be paid for.
//!
//! # The rim goes on beyond the fold
//!
//! One end of a stretch is not a corner: where the stretch meets the line
//! that is kept straight (the fold of a half piece, [`Rim::held`]). The
//! piece is half of a whole one, whose rim goes on beyond the fold as the
//! mirror image of this one: the end of the stretch is the middle of a rod.
//! Left alone, nothing holds the angle between the rim and the fold: the
//! neckline of the reference bodice, square to the centre front on the body
//! (90.4° to 90.9°), met the fold at 75.9° to 86.2°, and the piece opened
//! had a point there (review of M3 stage B, M3).
//!
//! The bend of the whole rim at the end `c` of the fold is between the
//! first edge of the rod, to `q`, and its image, to `q′`. A whole piece that
//! is symmetric turns the two, at rest, by a rotation that keeps the fold
//! where it is, so each edge is compared with one direction of the table:
//! the first edge as it lies on the body, at the angle from the fold that
//! the piece has of fabric around `c`. The two halves of the bend are
//! equal, and this half piece has one:
//!
//! ```text
//! E_c = β |U_q − (U_c + t)|²        β = 2 EI / l³
//! ```
//!
//! with `t` that edge, `l` long, and `β` the weight of a bend between two
//! edges `l` long. `U_c` is held, so this is a spring of rest length zero
//! from `q` to a point of the table: quadratic, with `β` on the diagonal of
//! the matrix that never changes and nothing off it; in the settling its
//! gradient is `2 β (U_q − U_c − t)` and its second derivatives `2 β`,
//! exactly. Turned by `φ` it costs `2 EI φ² / l`, half of what a rod pays
//! for a turn of `2 φ` between two edges `l` long. Where a dart opens at
//! the end of the fold there is none: the fold passes through the mouth.
//!
//! **Edges too short for the rod.** A line that passes next to a vertex of
//! the body leaves edges of a few thousandths of a millimetre on the rim.
//! The weight of a bend between an edge that short and its neighbour is
//! above the bound of the matrix ([`MAX_RIM_WEIGHT`]); bounded, it holds a
//! turn a hundred and sixty times less than the rod would (an edge of
//! 0.002 mm after one of 0.9 mm), and the rim has a hinge there: next to
//! the fold, such an edge 5.6 mm from the centre front turned by 9.7°. On
//! every stretch the rod therefore goes through the vertices that are far
//! enough from each other for its weights to be under the bound, and its
//! edges are the rim between them rolled out ([`rod_vertices`]); `q` is the
//! first of them. A vertex the rod leaves out is held by the fabric and by
//! the springs of its two edges, within 0.084 mm of the rod. (Until M3-T30a
//! only the stretches that leave the fold were so; now the matrix has the
//! same entries with the fold and without.)
//!
//! **What the rod does not take away.** Far from the fold most of the turn
//! across a short edge is not a hinge. The bound is reached only where
//! `l² L < 6 × 10⁻⁴ mm³` for a short edge `l` next to one `L` long (0.012 mm
//! next to 4 mm): most short edges are longer, and their bends had the
//! weight of the rod all along. A line leaves a short edge where it passes
//! next to a vertex of the body, which is then within a tenth of a
//! millimetre of the rim. If it is inside the piece, the angle the body has
//! there more or less than a full turn has to go somewhere when the piece
//! is laid flat, and the cheapest place is the rim next to it: cut from the
//! vertex to the rim, the two lips turn by that angle, and the fabric pays
//! over a tenth of a millimetre. The rod pays `EI φ² / l` for it, a few
//! tenths of a mm² for 3° between edges of 3 mm, as at any other vertex.
//! Measured on the reference bodice at the nine sizes (`flatten_golden`,
//! `the_rim_turns_little_across_a_short_edge`): of 115 short edges 52 turn
//! by more than 1° from how the rim lies on the body, 26 by more than 2°,
//! the worst by 4.2° (50, 28 and 4.3° before the rod left them out); 21 of
//! the 26 have a vertex of the body within 0.08 mm inside the piece where
//! the body is 2.5° to 5.4° from flat, and they turn by 0.6 to 1.1 of it.
//! With a rod ten times as stiff they are 29 and 2, the worst 3.4°; a
//! hundred times, 5 and 2, the worst 2.4°. Of the vertices of the rim
//! between two edges that are not short, 9% turn by more than 1° and 4% by
//! more than 2°.
//!
//! # The lips of a dart do not cross
//!
//! A dart is a cut from the rim into the piece: flat, its two lips open and
//! the fabric between them is what the dart takes away. Where the body is
//! hollow instead of round (the small of the back, the waist of an
//! hourglass) the two lips would cross: the piece wants more fabric there
//! than it has, and a pattern with fabric on fabric cannot be cut. So the
//! lips are kept from crossing, as two edges of real fabric are: every
//! point of a lip is *linked* to the point of the other lip that was the
//! same point on the body, and a link is either loose (the lips are apart
//! there, and nothing holds them) or tied (the two points are held
//! together by a spring of rest length zero, as if the cut had not been
//! made there). A loose link whose lips have crossed is tied; a tied link
//! whose spring is pulled is let go (and no link of a dart that is wide
//! open is ever tied: see [`TIE_MAX_OPENING`]). A spring of rest length zero is
//! quadratic, so the global step takes it exactly; tying or letting go
//! changes the matrix, which is factorised again (the structure has an
//! entry for every link from the start). A link changes state a few times
//! at most, then stays tied, so the steps cannot go round in circles.
//!
//! A dart drawn where none is needed thus comes out closed, lips side by
//! side, and the fabric around it carries what the overlap would have
//! hidden: it shows as stretch.
//!
//! # Faster: Anderson acceleration
//!
//! Local/global steps crawl once they are close: the rim is stiff, and each
//! step lets an edge turn only a little. Peng, Deng, Zhang, Guo, Qu, Liu,
//! *Anderson Acceleration for Geometry Optimization and Physics Simulation*,
//! SIGGRAPH 2018: the step is a map `G` whose fixed point is wanted; from
//! the last few iterates and their images, the combination that would be a
//! fixed point if `G` were affine is the next iterate. If the energy there
//! is not lower, the plain step is taken instead, so the energy still never
//! goes up. Everything is a function of the iterates, so stopping and
//! resuming changes nothing (D39).
//!
//! # Slivers
//!
//! As in the conformal map: the numbers of a triangle come from its three
//! edges laid in its plane, and `d` is not allowed below
//! [`MIN_SHAPE`] times the square of the longest
//! edge, which keeps the block of every triangle positive semidefinite and
//! its entries bounded. The weight of a rim edge is bounded the same way.

use glam::{DVec2, DVec3};

use super::lscm::{MIN_SHAPE, opposite_edges};
use super::newton::Newton;
use super::sparse::{SolveError, SpdSystem};
use super::{FlattenError, FlattenWorkspace};

/// How stiff the rim is: an edge of the rim counts as a band of fabric this
/// many times the square root of the area of the piece, halved, wide.
///
/// Measured on the reference garments (M2-T15): at 30 the stretches of the
/// rim are within a few hundredths of a millimetre of their length before
/// they are closed exactly, so closing them moves nothing that matters. At
/// 300 the steps stall: each lets an edge of the rim turn so little that
/// they stop moving the piece long before it has settled.
pub const RIM_STIFFNESS: f64 = 30.0;

/// A triangle smaller than this on the body, mm², weighs in the energy as
/// one of this area.
///
/// The energy of a triangle is its area times how far it is from rigid, so
/// a small one is cheap to crush, and to turn over: a triangle of half a
/// square millimetre next to the rim, the kind a line leaves where it
/// passes next to a vertex of the body, costs half a square millimetre of
/// energy folded flat, and can give more than that back by letting the
/// fabric behind it through. At the minimum of the energy as it was, at
/// least 19 of the 69 pieces of the reference and test garments had one to
/// eight such triangles turned over (0.01 to 0.9 mm² each, all with two corners on the
/// rim; M3-T13b): fabric folded over at the edge, which stops the print.
/// The rigid steps never got that far, which hid it. Fabric does not fold
/// over itself at that scale: with this floor a triangle cannot be turned
/// over cheaper than a patch 3 mm across, and none is, at any size. It
/// also takes away what made the valley rough: without it the minimum is
/// reached in two to three times the work, and on one piece there were two
/// minima 0.05 mm apart.
///
/// The fragments of a line are the only triangles this small (a triangle
/// of the body has 20 to 50 mm²); at 2 and at 10 nothing is turned over
/// either, and how much a piece pulls changes by 0.1 to 0.3 points.
pub const SMALL_FACE_MM2: f64 = 5.0;

/// How stiff the rim is against bending, mm³: see the [module docs](self),
/// "The rim does not kink".
///
/// Measured (M3-T13b; `how_stiff_the_rim_should_be` and `sleeve_probe` in
/// `mou-core`). With none, where the piece settles the rim has corners of
/// 100° to 160° on the front of the reference bodice and on the crown of a
/// sleeve: the energy is lowest with the rim folded at a saddle of the
/// body. At 30 the crown of the sleeve still turns by 15.1° at size 44 and
/// the armhole of the bodice by 21° at 54; from 150 on neither turns by
/// more than 15° at any size, and nothing is turned over. At 150 the rim
/// of the skirt, which has no fold near it, moves by 0.17 mm, and no piece
/// pulls more than 0.2 points more; at 300 they are 0.24 mm and 0.3
/// points. So 150: the least that takes the corners away.
pub const RIM_BENDING_MM3: f64 = 150.0;

/// Largest weight of a spring of the rim: the same bound as the entries of
/// a triangle (see [`MIN_SHAPE`]), halved as they are.
const MAX_RIM_WEIGHT: f64 = 0.5 / MIN_SHAPE;

/// The weight of the spring of a tied link. The largest the matrix takes
/// (see [`MAX_RIM_WEIGHT`]): the two points are one, to a ten-thousandth of
/// a millimetre.
pub(super) const TIE_WEIGHT: f64 = MAX_RIM_WEIGHT;

/// A loose link is tied when its lips have crossed by more than this, mm.
/// Above the rounding of lips that lie side by side; far below
/// [`OVERLAP_SLACK_MM`](super::checks::OVERLAP_SLACK_MM).
pub const TIE_DEPTH_MM: f64 = 1e-3;

/// A tied link is let go when its spring is stretched open by more than
/// this, mm: a pull of a twentieth of the weight of a millimetre of rim.
const TIE_PULL_MM: f64 = 1e-7;

/// A dart open by more than this at its apex, radians, has no lips to tie.
///
/// Whether two lips have crossed is read from which side of one the other
/// is, and that only means something while they are close: once a dart is
/// open by more than a straight angle, each lip is behind the line of the
/// other, exactly as if they had crossed. The angle of the dart is known
/// without that doubt from the fabric around its apex (a whole turn less
/// the angles of the triangles there), so a dart that is wide open is left
/// alone. A conformal map can open a short cut that wide.
pub const TIE_MAX_OPENING: f64 = 1.0;

/// The links are looked at again this many steps after they last changed,
/// not before: the piece has to answer first.
const TIE_EVERY: u32 = 3;

/// How many times a link may change state: odd, so that the last change
/// ties it. After that it stays tied.
const TIE_CHANGES: u8 = 5;

/// How many past iterates the acceleration combines.
pub const ANDERSON_DEPTH: usize = 5;

/// The steps stop when one moves no vertex by more than this, mm.
pub const STEP_TOL_MM: f64 = 1e-3;

/// A stretch of the rim is closed when it is this close to its length on
/// the body, mm.
pub const CLOSE_TOL_MM: f64 = 1e-7;

/// How much the matrix between the stretches is damped when they are
/// closed: its diagonal grows by this fraction.
///
/// Two stretches can be all but one constraint: the two lips of a dart held
/// closed at the mouth are two lines of the same length between the same
/// two points, and making one a hundredth of a millimetre longer and the
/// other shorter means bowing both by half a millimetre. That is a
/// correction a hundred times the error. With the damping, what the
/// stretches can give easily is closed as before (the error left shrinks by
/// this factor at every correction), and what they cannot is left as the
/// springs had it, a few hundredths of a millimetre at most, far inside the
/// tolerance.
pub const CLOSE_DAMPING: f64 = 0.01;

/// How many times the stretches of the rim are closed with new directions
/// before giving up.
const CLOSE_PASSES: u32 = 2;
/// How many corrections are tried with the directions of a pass.
const CLOSE_CORRECTIONS: u32 = 6;

/// A triangle at rest.
#[derive(Debug, Clone, Copy)]
pub(super) struct RestFace {
    /// `i W_j · d / (2 d')`, with `d'` the bounded `d`: what a corner adds
    /// to the right-hand side, before the rotation.
    turn: [DVec2; 3],
    /// `W_j`, the edge opposite corner `j` in the plane of the triangle.
    pub(super) w: [DVec2; 3],
    /// Twice the area, `d`.
    pub(super) twice_area: f64,
    /// `1 / (4 d')`; 0 for a triangle with all its corners in one place.
    pub(super) quarter: f64,
}

/// An edge of the rim.
#[derive(Debug, Clone, Copy)]
pub(super) struct RimEdge {
    pub(super) from: u32,
    pub(super) to: u32,
    /// Length on the body, mm.
    pub(super) len: f64,
    /// `μ_b`.
    pub(super) weight: f64,
    /// Entry of the matrix between `from` and `to`.
    pub(super) slot: u32,
}

/// A vertex of the rim with the two edges of the rim that meet there: the
/// rim resists being bent at it.
#[derive(Debug, Clone, Copy)]
pub(super) struct Bend {
    /// The vertex before, the vertex, the vertex after, along the rim.
    pub(super) v: [u32; 3],
    /// The two edges at rest, laid in a plane: the first along x, the
    /// second turned from it as the rim turns on the body.
    pub(super) a: DVec2,
    pub(super) b: DVec2,
    /// `β`.
    pub(super) weight: f64,
    /// Entries of the matrix between the second and the third vertex,
    /// between the third and the first, between the first and the second.
    pub(super) slots: [u32; 3],
}

/// A vertex of the rim next to an end of the fold: a spring of rest length
/// zero, `weight` stiff, holds it to the point `at` of the table. See the
/// [module docs](self), "The rim goes on beyond the fold".
#[derive(Debug, Clone, Copy)]
pub(super) struct FoldEnd {
    pub(super) v: u32,
    pub(super) at: DVec2,
    /// `β`.
    pub(super) weight: f64,
}

/// Two points of the two lips of a dart that are the same point on the
/// body: `a` on the lip that has the piece on its left walking along the
/// curve, `b` on the other.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Link {
    pub a: u32,
    pub b: u32,
    /// The points before and after along the curve, on each lip (the point
    /// itself at the mouth): for the direction of the lips there.
    pub a_along: [u32; 2],
    pub b_along: [u32; 2],
    /// The apex of the dart: the vertex the two lips share.
    pub apex: u32,
}

/// The state of a [`Link`].
#[derive(Debug, Clone, Copy)]
pub(super) struct Tie {
    pub(super) link: Link,
    /// Entry of the matrix between `a` and `b`.
    pub(super) slot: u32,
    pub(super) tied: bool,
    changes: u8,
}

/// What a step did.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Step {
    /// The iterate moved: the farthest a plain step would move a vertex
    /// from it, mm.
    Moved(f64),
    /// Links were tied or let go: the piece has not settled, however
    /// little it moved.
    Retied,
    /// The numbers went wrong; the iterate is the last good one.
    Stuck,
}

/// What closing the rim did.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Closing {
    /// Largest difference between a stretch and its length on the body
    /// before, mm.
    pub before_mm: f64,
    /// The same after.
    pub after_mm: f64,
    /// Farthest a vertex was moved, mm.
    pub moved_mm: f64,
    /// Solves of the system it took.
    pub solves: u32,
}

/// The state of an as-rigid-as-possible flattening. See the
/// [module docs](self).
///
/// The iterate is kept by columns: the `u` of every vertex, then the `v`.
#[derive(Debug, Default)]
pub(super) struct Arap {
    pub(super) faces: Vec<RestFace>,
    pub(super) rim: Vec<RimEdge>,
    pub(super) bends: Vec<Bend>,
    pub(super) fold_ends: Vec<FoldEnd>,
    /// Per vertex, the angles of the triangles around it on the body; the
    /// vertices of a stretch the rod goes through ([`rod_vertices`]):
    /// scratch of [`Arap::bend`].
    fabric: Vec<f64>,
    rod: Vec<u32>,
    pub(super) ties: Vec<Tie>,
    /// The triangles around the apex of every dart, the apex first.
    fans: Vec<[u32; 3]>,
    /// Steps since the links last changed.
    since_tied: u32,
    /// The vertices that stay where they are: one, so that the piece does
    /// not drift, or those of the line that is kept straight (see
    /// [`Arap::setup`]). Per vertex, whether it is one of them; and the
    /// entries of their rows that were taken out of the matrix: `(held
    /// vertex, neighbour that moves, value)`.
    pub(super) pins: Vec<u32>,
    held: Vec<bool>,
    pin_rows: Vec<(u32, u32, f64)>,
    /// The iterate.
    pub(super) x: Vec<f64>,
    /// Its energy, once a step has measured it.
    pub(super) energy: f64,
    /// The plain step from the iterate before: where to go if the energy of
    /// `x` is not lower.
    plain: Vec<f64>,
    /// `x` is an accelerated iterate, and `plain` the way back.
    accelerated: bool,
    /// The image of the iterate before and how far it was from it.
    g_prev: Vec<f64>,
    f_prev: Vec<f64>,
    /// The last differences of the images and of the residuals: a ring of
    /// [`ANDERSON_DEPTH`] columns, `filled` of them in use, the next to be
    /// written at `head`.
    dg: Vec<f64>,
    df: Vec<f64>,
    gram: [[f64; ANDERSON_DEPTH]; ANDERSON_DEPTH],
    filled: usize,
    head: usize,
    has_prev: bool,
    /// Accelerated iterates turned down because their energy was not lower.
    pub(super) rejected: u32,
    /// For [`Arap::close`]: per stretch, what a unit pull along it does to
    /// the piece; the matrix between the stretches and its factor.
    pulls: Vec<f64>,
    schur: Vec<f64>,
    lambda: Vec<f64>,
    /// The settling: see [`newton`](super::newton).
    pub(super) newton: Newton,
}

/// The rim of the piece that is set up.
#[derive(Debug, Clone, Copy)]
pub(super) struct Rim<'a> {
    /// Its vertices in order.
    pub vertices: &'a [u32],
    /// Its stretches.
    pub spans: &'a [Span],
    /// The links between the lips of its darts.
    pub links: &'a [Link],
    /// The vertices that are held: see [`Arap::setup`].
    pub held: &'a [u32],
    /// How stiff it is against bending ([`RIM_BENDING_MM3`]).
    pub bending: f64,
    /// The ends of the held line beyond which the rim goes on as its own
    /// mirror image (the fold): where in `vertices` each is, and whether
    /// the rim leaves the line there (`true`) or comes to it.
    pub mirrored: &'a [(u32, bool)],
}

/// The stretch of the rim from edge `start` to edge `end`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Span {
    pub start: u32,
    pub end: u32,
    /// The rim runs against the curve: lengths are added from the end.
    pub reversed: bool,
}

/// The vertices of the stretch `span` that the rod of the rim goes through,
/// as places in the rim, into `out` (emptied first); `len(k)` is the length
/// on the body of edge `k` of the rim.
///
/// `stiffness`: how stiff the rod is, mm³. The first vertex, then each one
/// that is far enough along the rim from the one taken before it, and the
/// last, in place of the one before if that is too near to it (a rod that
/// is not stiff at all goes through every vertex). Far enough is the length
/// `l` of the shortest
/// two edges the rod can have under [`MAX_RIM_WEIGHT`]: two edges that long
/// weigh `2 EI / l³` (0.084 mm at [`RIM_BENDING_MM3`]). Between two
/// vertices that near the rod has nothing to hold: the weight of its bends
/// there would be bounded, the stiffness against turning with it, and the
/// rim would have a hinge (the [module docs](self), "Edges too short for
/// the rod"). The vertices left out stay within that length of the rod.
pub(super) fn rod_vertices(
    span: Span,
    stiffness: f64,
    len: impl Fn(usize) -> f64,
    out: &mut Vec<u32>,
) {
    out.clear();
    out.push(span.start);
    let mut along = 0.0;
    for k in span.start..span.end {
        along += len(k as usize);
        // No root is taken: the same on every machine.
        let far = along * along * along * MAX_RIM_WEIGHT >= 2.0 * stiffness;
        if k + 1 == span.end {
            if !far && out.len() > 1 {
                out.pop();
            }
            out.push(span.end);
        } else if far {
            out.push(k + 1);
            along = 0.0;
        }
    }
}

impl Arap {
    /// Sets up the flattening of the triangles `ws` was prepared for, at
    /// `pos`, with the rim `rim` and the links `links` between the lips of
    /// its darts, starting from `start`: rest shapes, matrix,
    /// factorisation.
    ///
    /// [`Rim::held`]: the vertices that stay where `start` has them,
    /// whatever the steps do. They are taken out of the unknowns (a Dirichlet condition:
    /// their rows and columns become those of the identity and what they
    /// held goes to the right-hand side), so they are where they were put
    /// exactly, at every iterate, and the one matrix still serves both
    /// coordinates. With none, one vertex of the rim is held, which is all
    /// it takes to keep the piece from drifting.
    pub(super) fn setup(
        &mut self,
        ws: &mut FlattenWorkspace,
        pos: &[DVec3],
        start: &[DVec2],
        shape: &Rim<'_>,
    ) -> Result<(), FlattenError> {
        let Rim {
            vertices: rim,
            links,
            held,
            ..
        } = *shape;
        let vertices = pos.len();
        let assemble = tracing::trace_span!("arap_assemble").entered();
        let twice_area = self.rest(ws, pos);
        if !twice_area.is_finite() || twice_area <= 0.0 {
            return Err(FlattenError::Degenerate);
        }
        // The triangles around the apex of every dart.
        self.fans.clear();
        for (i, link) in links.iter().enumerate() {
            if links[..i].iter().any(|before| before.apex == link.apex) {
                continue;
            }
            for tri in ws.shape.as_chunks::<3>().0 {
                if let Some(corner) = tri.iter().position(|&v| v == link.apex) {
                    self.fans
                        .push([tri[corner], tri[(corner + 1) % 3], tri[(corner + 2) % 3]]);
                }
            }
        }
        let rigid = &mut ws.rigid;
        self.spring(rigid, pos, rim, RIM_STIFFNESS * (0.5 * twice_area).sqrt())?;
        self.bend(ws, pos, start, shape)?;
        let rigid = &mut ws.rigid;
        self.fasten(rigid, rim, links, held)?;

        // The iterate; the links whose lips cross in it are tied at once.
        self.x.clear();
        self.x.extend(start.iter().map(|p| p.x));
        self.x.extend(start.iter().map(|p| p.y));
        Self::retie(&mut self.ties, &self.fans, rigid, &self.x);
        drop(assemble);
        {
            let _span = tracing::trace_span!("arap_factorize").entered();
            rigid.factorize()?;
        }
        self.energy = f64::INFINITY;
        self.accelerated = false;
        self.has_prev = false;
        self.filled = 0;
        self.head = 0;
        self.rejected = 0;
        self.newton_reset();
        for buffer in [&mut self.plain, &mut self.g_prev, &mut self.f_prev] {
            buffer.clear();
            buffer.resize(2 * vertices, 0.0);
        }
        for buffer in [&mut self.dg, &mut self.df] {
            buffer.clear();
            buffer.resize(ANDERSON_DEPTH * 2 * vertices, 0.0);
        }
        Ok(())
    }

    /// The triangles at rest and their entries of the matrix, off the
    /// diagonal. Returns twice the area of the piece.
    fn rest(&mut self, ws: &mut FlattenWorkspace, pos: &[DVec3]) -> f64 {
        let FlattenWorkspace {
            rigid,
            rigid_slots,
            shape,
            ..
        } = ws;
        self.faces.clear();
        let values = rigid.values_mut();
        values.fill(0.0);
        let mut twice_area = 0.0;
        for (tri, slots) in shape.as_chunks::<3>().0.iter().zip(rigid_slots.iter()) {
            let (w, twice) = opposite_edges(tri.map(|v| pos[v as usize]));
            twice_area += twice;
            let longest = w.iter().map(|w| w.length_squared()).fold(0.0, f64::max);
            let bounded = twice.max(MIN_SHAPE * longest);
            if bounded > 0.0 {
                // A small triangle weighs as one of `SMALL_FACE_MM2` (see
                // there), as far as the bound on the entries allows.
                let most = bounded / (MIN_SHAPE * longest);
                let scale = if twice > 0.0 {
                    (2.0 * SMALL_FACE_MM2 / twice).clamp(1.0, most.max(1.0))
                } else {
                    1.0
                };
                // L_jk = W_j·W_k / (2 d), for the edge opposite each corner.
                let half = 0.5 / bounded * scale;
                for (corner, &slot) in slots.iter().enumerate() {
                    values[slot as usize] += w[(corner + 1) % 3].dot(w[(corner + 2) % 3]) * half;
                }
                self.faces.push(RestFace {
                    turn: w.map(|w| DVec2::new(-w.y, w.x) * (twice * half)),
                    w,
                    twice_area: twice,
                    quarter: 0.5 * half,
                });
            } else {
                // All in one place: three unit springs, as in the conformal
                // map. They keep the three images together.
                for &slot in slots {
                    values[slot as usize] -= 1.0;
                }
                self.faces.push(RestFace {
                    turn: [DVec2::ZERO; 3],
                    w: [DVec2::ZERO; 3],
                    twice_area: 0.0,
                    quarter: 0.0,
                });
            }
        }
        twice_area
    }

    /// The springs of the rim `rim`, each `scale` over its length stiff, and
    /// their entries of the matrix.
    fn spring(
        &mut self,
        rigid: &mut SpdSystem,
        pos: &[DVec3],
        rim: &[u32],
        scale: f64,
    ) -> Result<(), FlattenError> {
        self.rim.clear();
        for (k, &from) in rim.iter().enumerate() {
            let to = rim[(k + 1) % rim.len()];
            let len = pos[from as usize].distance(pos[to as usize]);
            let weight = if len > 0.0 {
                (scale / len).min(MAX_RIM_WEIGHT)
            } else {
                MAX_RIM_WEIGHT
            };
            let slot = rigid
                .entry(from.max(to) as usize, from.min(to) as usize)
                .filter(|_| from != to)
                .ok_or(FlattenError::Mismatch)?;
            rigid.values_mut()[slot] -= weight;
            self.rim.push(RimEdge {
                from,
                to,
                len,
                weight,
                slot: u32::try_from(slot).map_err(|_| FlattenError::Mismatch)?,
            });
        }
        Ok(())
    }

    /// The bending of the rim `shape`, as stiff as it says (mm³): at every
    /// vertex of the rod inside a stretch of it, the two edges that meet
    /// there, at rest as they lie on the body, and their entries of the
    /// matrix; and what holds the rim at the ends of the fold, with the
    /// piece at `start`. See the [module docs](self).
    fn bend(
        &mut self,
        ws: &mut FlattenWorkspace,
        pos: &[DVec3],
        start: &[DVec2],
        shape: &Rim<'_>,
    ) -> Result<(), FlattenError> {
        let Rim {
            vertices: rim,
            spans,
            bending: stiffness,
            ..
        } = *shape;
        self.bends.clear();
        self.fold_ends.clear();
        if stiffness.is_nan() || stiffness <= 0.0 {
            return Ok(());
        }
        // The fabric of the piece around every vertex, radians.
        self.fabric.clear();
        self.fabric.resize(pos.len(), 0.0);
        for tri in ws.shape.as_chunks::<3>().0 {
            for corner in 0..3 {
                let [a, b, c] = [0, 1, 2].map(|k| pos[tri[(corner + k) % 3] as usize]);
                let angle = (b - a).angle_between(c - a);
                if angle.is_finite() {
                    self.fabric[tri[corner] as usize] += angle;
                }
            }
        }
        let rigid = &mut ws.rigid;
        let count = rim.len();
        let mut rod = std::mem::take(&mut self.rod);
        for &span in spans {
            rod_vertices(span, stiffness, |k| self.rim[k % count].len, &mut rod);
            for triple in rod.windows(3) {
                let [kp, kq, kr] = [0, 1, 2].map(|i| triple[i] as usize);
                let (before, at, after) = (rim[kp % count], rim[kq % count], rim[kr % count]);
                // The two edges of the rod at rest: the rim from one of
                // its vertices to the next rolled out on a plane, the first
                // edge of the rim along x. Two edges of the rim, unless
                // the rod left some vertex out.
                let mut heading = 0.0;
                let (a, first) = self.rolled(rim, kp..kq, &mut heading, 1.0);
                let (b, second) = self.rolled(rim, kq..kr, &mut heading, 1.0);
                // An edge with no length has no direction to keep; a rim
                // that comes back on itself has no third vertex.
                if first <= 0.0 || second <= 0.0 || before == after {
                    continue;
                }
                // As stiff as a rod of that stiffness: turned
                // by `φ` from its rest at the vertex, the two edges share
                // the turn so as to cost least, `β φ² l₁² l₂² / (l₁² + l₂²)`,
                // and a rod costs `EI φ² / ((l₁ + l₂) / 2)`.
                let (l1, l2) = (first * first, second * second);
                let weight = (stiffness * (l1 + l2) / (l1 * l2 * 0.5 * (first + second)))
                    .min(MAX_RIM_WEIGHT);
                let slot = |from: u32, to: u32| {
                    rigid
                        .entry(from.max(to) as usize, from.min(to) as usize)
                        .filter(|_| from != to)
                        .and_then(|slot| u32::try_from(slot).ok())
                        .ok_or(FlattenError::Mismatch)
                };
                let slots = [slot(at, after)?, slot(before, after)?, slot(before, at)?];
                let values = rigid.values_mut();
                values[slots[2] as usize] -= weight;
                values[slots[0] as usize] -= weight;
                self.bends.push(Bend {
                    v: [before, at, after],
                    a,
                    b,
                    weight,
                    slots,
                });
            }
        }
        let held = self.hold_fold_ends(start, shape, &mut rod);
        self.rod = rod;
        held
    }

    /// What holds the rim `shape` at the ends of the fold, with the piece
    /// at `start`: the first vertex of the rod beyond each end wants to be
    /// where the rim, rolled out from the fold as it lies on the body, has
    /// it. See the [module docs](self), "The rim goes on beyond the fold".
    /// `rod`: scratch.
    fn hold_fold_ends(
        &mut self,
        start: &[DVec2],
        shape: &Rim<'_>,
        rod: &mut Vec<u32>,
    ) -> Result<(), FlattenError> {
        let Rim {
            vertices: rim,
            spans,
            held,
            bending: stiffness,
            mirrored,
            ..
        } = *shape;
        let count = rim.len();
        let is_held = |v: u32| held.contains(&v);
        for &(k, forwards) in mirrored {
            let k = k as usize % count;
            let found = spans.iter().find(|span| {
                let end = if forwards { span.start } else { span.end };
                end as usize % count == k
            });
            let Some(&span) = found else {
                return Err(FlattenError::Mismatch);
            };
            rod_vertices(span, stiffness, |k| self.rim[k % count].len, rod);
            let (corner, on_fold) = if forwards {
                (rim[k], rim[(k + count - 1) % count])
            } else {
                (rim[k], rim[(k + 1) % count])
            };
            // Along the fold towards its end is x; there the rim turns
            // towards the piece by what the piece has of fabric less than a
            // straight angle, as at every vertex after it: to the left
            // walking with the rim, to the right against it.
            let (next, sign, edges) = if forwards {
                let next = rod.get(1).copied().unwrap_or(span.end) as usize;
                (next, 1.0, span.start as usize..next)
            } else {
                let next = rod[rod.len().saturating_sub(2)] as usize;
                (next, -1.0, next..span.end as usize)
            };
            let free = rim[next % count];
            let mut heading = sign * (std::f64::consts::PI - self.fabric[corner as usize]);
            let (chord, length) = self.rolled(rim, edges, &mut heading, sign);
            let along = start
                .get(corner as usize)
                .zip(start.get(on_fold as usize))
                .and_then(|(end, before)| (*end - *before).try_normalize());
            let (Some(along), false) = (along, is_held(free) || !is_held(on_fold)) else {
                continue;
            };
            if length <= 0.0 {
                continue;
            }
            let turned = DVec2::new(
                along.x * chord.x - along.y * chord.y,
                along.y * chord.x + along.x * chord.y,
            );
            self.fold_ends.push(FoldEnd {
                v: free,
                at: start[corner as usize] + turned,
                // Half of the bend of the whole rim at the end of the fold,
                // between this edge and its image: `2 EI / l³` on each.
                weight: (2.0 * stiffness / (length * length * length)).min(MAX_RIM_WEIGHT),
            });
        }
        Ok(())
    }

    /// The edges `edges` of the rim rolled out on a plane, one after the
    /// other in the direction `heading` (radians from x), which turns at
    /// the vertex after each by what the piece lacks of a straight angle
    /// there on the body, times `sign`: 1 walking with the rim (the edges
    /// in their order), −1 against it (from the last to the first). Returns
    /// their sum and the sum of their lengths.
    fn rolled(
        &self,
        rim: &[u32],
        edges: std::ops::Range<usize>,
        heading: &mut f64,
        sign: f64,
    ) -> (DVec2, f64) {
        let count = rim.len();
        let (mut chord, mut length) = (DVec2::ZERO, 0.0);
        let mut step = |edge: usize, vertex: usize| {
            let len = self.rim[edge % count].len;
            chord += len * DVec2::new(heading.cos(), heading.sin());
            length += len;
            *heading += sign * (std::f64::consts::PI - self.fabric[rim[vertex % count] as usize]);
        };
        if sign >= 0.0 {
            for edge in edges {
                step(edge, edge + 1);
            }
        } else {
            for edge in edges.rev() {
                step(edge, edge);
            }
        }
        (chord, length)
    }

    /// What is left of the matrix once triangles and rim are in: the
    /// diagonal, the links (all loose), the vertices that stay put.
    fn fasten(
        &mut self,
        rigid: &mut SpdSystem,
        rim: &[u32],
        links: &[Link],
        held: &[u32],
    ) -> Result<(), FlattenError> {
        // Diagonal: minus the sum of the rest of each row. Every entry off
        // the diagonal is stored once, in the column of its smaller vertex
        // (those of the links are still zero).
        for lo in 0..rigid.dim() {
            let at = rigid.column_start(lo).ok_or(FlattenError::Mismatch)?;
            let end = rigid.column_start(lo + 1).unwrap_or(rigid.nnz());
            for entry in at + 1..end {
                let hi = rigid.row(entry).ok_or(FlattenError::Mismatch)?;
                let diag = rigid.column_start(hi).ok_or(FlattenError::Mismatch)?;
                let values = rigid.values_mut();
                let value = values[entry];
                values[at] -= value;
                values[diag] -= value;
            }
        }
        // And what holds a vertex to a point of the table.
        for end in &self.fold_ends {
            let at = rigid
                .column_start(end.v as usize)
                .ok_or(FlattenError::Mismatch)?;
            rigid.values_mut()[at] += end.weight;
        }

        // The vertices that stay where they are (the energy does not change
        // when the piece is shifted, so one at least): their rows and their
        // columns become those of the identity, and what they held goes to
        // the right-hand side at every solve. They keep their unknowns, so
        // the pattern depends only on the triangles and the links. With no
        // line to keep straight it is the first vertex of the rim that no
        // link touches: the entries of the links come and go, those of a
        // held vertex must not.
        let linked = |v: u32| links.iter().any(|l| l.a == v || l.b == v);
        self.pins.clear();
        if held.is_empty() {
            self.pins
                .push(rim.iter().copied().find(|&v| !linked(v)).unwrap_or(rim[0]));
        } else {
            self.pins.extend_from_slice(held);
        }
        self.held.clear();
        self.held.resize(rigid.dim(), false);
        for &pin in &self.pins {
            *self
                .held
                .get_mut(pin as usize)
                .ok_or(FlattenError::Mismatch)? = true;
        }

        // A link with an end that is held is left out: a point of a lip
        // that is on the straight line stays on it, tied or not, and the
        // matrix has nothing to say about a vertex that does not move. (If
        // the one vertex held for the drift is on a lip, every vertex of
        // the rim is: no piece is like that, and none of its links is
        // made.)
        let no_ties = held.is_empty() && linked(self.pins[0]);
        self.ties.clear();
        for &link in links {
            let on_held = |v: u32| self.held.get(v as usize).copied().unwrap_or(true);
            if no_ties || on_held(link.a) || on_held(link.b) {
                continue;
            }
            let slot = rigid
                .entry(link.a.max(link.b) as usize, link.a.min(link.b) as usize)
                .filter(|_| link.a != link.b)
                .and_then(|slot| u32::try_from(slot).ok())
                .ok_or(FlattenError::Mismatch)?;
            self.ties.push(Tie {
                link,
                slot,
                tied: false,
                changes: 0,
            });
        }
        self.since_tied = 0;

        // Every entry between a held vertex and another: out of the matrix
        // and, if the other moves, into what the right-hand side takes from
        // where the held one is. One sweep over the columns.
        self.pin_rows.clear();
        for lo in 0..rigid.dim() {
            let at = rigid.column_start(lo).ok_or(FlattenError::Mismatch)?;
            let end = rigid.column_start(lo + 1).unwrap_or(rigid.nnz());
            for entry in at + 1..end {
                let hi = rigid.row(entry).ok_or(FlattenError::Mismatch)?;
                let (lo_held, hi_held) = (self.held[lo], self.held[hi]);
                if !lo_held && !hi_held {
                    continue;
                }
                let values = rigid.values_mut();
                let value = values[entry];
                values[entry] = 0.0;
                let (lo, hi) = (
                    u32::try_from(lo).map_err(|_| FlattenError::Mismatch)?,
                    u32::try_from(hi).map_err(|_| FlattenError::Mismatch)?,
                );
                match (lo_held, hi_held) {
                    (true, false) => self.pin_rows.push((lo, hi, value)),
                    (false, true) => self.pin_rows.push((hi, lo, value)),
                    _ => {}
                }
            }
            if self.held[lo] {
                rigid.values_mut()[at] = 1.0;
            }
        }
        Ok(())
    }

    /// Looks at every link with the piece at `x`: ties the loose ones whose
    /// lips have crossed, lets go the tied ones whose spring is pulled
    /// open, and all those of a dart that is wide open. Writes the change
    /// into the values of `rigid` and returns whether there was any.
    fn retie(ties: &mut [Tie], fans: &[[u32; 3]], rigid: &mut SpdSystem, x: &[f64]) -> bool {
        let n = x.len() / 2;
        let at = |v: u32| DVec2::new(x[v as usize], x[n + v as usize]);
        // How far the dart with its apex at `apex` is open, radians: a
        // whole turn less the fabric around the apex. Negative if the lips
        // have crossed.
        let opening = |apex: u32| {
            let around: f64 = fans
                .iter()
                .filter(|fan| fan[0] == apex)
                .map(|fan| {
                    let (to_first, to_second) = (at(fan[1]) - at(apex), at(fan[2]) - at(apex));
                    to_first.perp_dot(to_second).atan2(to_first.dot(to_second))
                })
                .sum();
            std::f64::consts::TAU - around
        };
        let mut changed = false;
        for tie in ties.iter_mut() {
            let link = tie.link;
            // The direction of the curve there, from both lips; the gap
            // opens to its right, where lip `a` has no fabric.
            let along = (at(link.a_along[1]) - at(link.a_along[0])).normalize_or_zero()
                + (at(link.b_along[1]) - at(link.b_along[0])).normalize_or_zero();
            let across = DVec2::new(along.y, -along.x).normalize_or_zero();
            let gap = (at(link.b) - at(link.a)).dot(across);
            // A gap that is not a number leaves the link as it is.
            let tie_it = if opening(link.apex) > TIE_MAX_OPENING {
                false
            } else if tie.tied {
                tie.changes >= TIE_CHANGES || gap.is_nan() || gap <= TIE_PULL_MM
            } else {
                gap < -TIE_DEPTH_MM
            };
            if tie_it == tie.tied {
                continue;
            }
            tie.tied = tie_it;
            tie.changes += 1;
            changed = true;
            let weight = if tie_it { TIE_WEIGHT } else { -TIE_WEIGHT };
            let (Some(da), Some(db)) = (
                rigid.column_start(link.a as usize),
                rigid.column_start(link.b as usize),
            ) else {
                continue;
            };
            let values = rigid.values_mut();
            values[da] += weight;
            values[db] += weight;
            values[tie.slot as usize] -= weight;
        }
        changed
    }

    /// Looks at the links with the piece as the settling left it; if any
    /// changes state, the matrix of the rigid steps is factorised again
    /// (closing the rim needs it) and the settling goes on, on another
    /// energy. Returns whether any did.
    pub(super) fn retie_settled(&mut self, ws: &mut FlattenWorkspace) -> Result<bool, SolveError> {
        if !Self::retie(&mut self.ties, &self.fans, &mut ws.rigid, &self.x) {
            return Ok(false);
        }
        ws.rigid.factorize()?;
        self.since_tied = 0;
        self.newton_retied(ws);
        Ok(true)
    }

    /// How many links are tied: points where a dart is held closed.
    pub(super) fn tied(&self) -> u32 {
        // As many as the points of the lips at most.
        #[allow(clippy::cast_possible_truncation)]
        let count = self.ties.iter().filter(|tie| tie.tied).count() as u32;
        count
    }

    /// The local step at `x`: the rotation of every triangle and the
    /// direction of every edge of the rim, straight into the right-hand
    /// side of the global step, `rhs`. Returns the energy of `x`.
    // The letters are those of the module docs.
    #[allow(clippy::many_single_char_names)]
    fn local(&self, tris: &[[u32; 3]], x: &[f64], rhs: &mut [f64]) -> f64 {
        let n = x.len() / 2;
        let (xu, xv) = x.split_at(n);
        rhs.fill(0.0);
        let (bu, bv) = rhs.split_at_mut(n);
        let mut energy = 0.0;
        for (tri, face) in tris.iter().zip(&self.faces) {
            let [a, b, c] = tri.map(|v| v as usize);
            let u = [
                DVec2::new(xu[a], xv[a]),
                DVec2::new(xu[b], xv[b]),
                DVec2::new(xu[c], xv[c]),
            ];
            let w = &face.w;
            // P = Σ conj(W_j) U_j, Q = Σ W_j U_j.
            let p = DVec2::new(
                w[0].dot(u[0]) + w[1].dot(u[1]) + w[2].dot(u[2]),
                w[0].perp_dot(u[0]) + w[1].perp_dot(u[1]) + w[2].perp_dot(u[2]),
            );
            let q = DVec2::new(
                w[0].x * u[0].x - w[0].y * u[0].y + w[1].x * u[1].x - w[1].y * u[1].y
                    + w[2].x * u[2].x
                    - w[2].y * u[2].y,
                w[0].x * u[0].y
                    + w[0].y * u[0].x
                    + w[1].x * u[1].y
                    + w[1].y * u[1].x
                    + w[2].x * u[2].y
                    + w[2].y * u[2].x,
            );
            let size = p.length();
            let apart = size - 2.0 * face.twice_area;
            energy += (apart * apart + q.length_squared()) * face.quarter;
            // R = α / |α| = −i P / |P|. A triangle flattened to a point or
            // to its mirror image has no closest rotation: it is left as it
            // lies on the table.
            let r = if size > 0.0 {
                DVec2::new(p.y, -p.x) / size
            } else {
                DVec2::X
            };
            for (v, t) in [a, b, c].into_iter().zip(face.turn) {
                bu[v] += r.x * t.x - r.y * t.y;
                bv[v] += r.x * t.y + r.y * t.x;
            }
        }
        for edge in &self.rim {
            let (from, to) = (edge.from as usize, edge.to as usize);
            let e = DVec2::new(xu[to] - xu[from], xv[to] - xv[from]);
            let len = e.length();
            energy += edge.weight * (len - edge.len) * (len - edge.len);
            if len > 0.0 {
                let pull = e * (edge.weight * edge.len / len);
                bu[to] += pull.x;
                bv[to] += pull.y;
                bu[from] -= pull.x;
                bv[from] -= pull.y;
            }
        }
        // The bending of the rim: the two edges at a vertex, turned
        // together as one rigid piece to where they are nearest.
        for bend in &self.bends {
            let [p, q, r] = bend.v.map(|v| v as usize);
            let e1 = DVec2::new(xu[q] - xu[p], xv[q] - xv[p]);
            let e2 = DVec2::new(xu[r] - xu[q], xv[r] - xv[q]);
            // R = Σ conj(rest) · edge, over its length.
            let z = DVec2::new(
                bend.a.dot(e1) + bend.b.dot(e2),
                bend.a.perp_dot(e1) + bend.b.perp_dot(e2),
            );
            let size = z.length();
            let rot = if size > 0.0 { z / size } else { DVec2::X };
            let turned =
                |t: DVec2| DVec2::new(rot.x * t.x - rot.y * t.y, rot.x * t.y + rot.y * t.x);
            let (t1, t2) = (turned(bend.a), turned(bend.b));
            energy += bend.weight * ((e1 - t1).length_squared() + (e2 - t2).length_squared());
            let (t1, t2) = (bend.weight * t1, bend.weight * t2);
            bu[q] += t1.x - t2.x;
            bv[q] += t1.y - t2.y;
            bu[p] -= t1.x;
            bv[p] -= t1.y;
            bu[r] += t2.x;
            bv[r] += t2.y;
        }
        // Next to an end of the fold: a spring of rest length zero to a
        // point that does not move.
        for end in &self.fold_ends {
            let v = end.v as usize;
            energy += end.weight * DVec2::new(xu[v], xv[v]).distance_squared(end.at);
            bu[v] += end.weight * end.at.x;
            bv[v] += end.weight * end.at.y;
        }
        // A tied link: a spring of rest length zero, all in the matrix.
        for tie in self.ties.iter().filter(|tie| tie.tied) {
            let (a, b) = (tie.link.a as usize, tie.link.b as usize);
            let apart = DVec2::new(xu[b] - xu[a], xv[b] - xv[a]);
            energy += TIE_WEIGHT * apart.length_squared();
        }
        // The held vertices stay; their neighbours get what their columns
        // held.
        for &pin in &self.pins {
            bu[pin as usize] = xu[pin as usize];
            bv[pin as usize] = xv[pin as usize];
        }
        for &(pin, v, value) in &self.pin_rows {
            bu[v as usize] -= value * xu[pin as usize];
            bv[v as usize] -= value * xv[pin as usize];
        }
        energy
    }

    /// One iteration: a local/global step from the iterate, then the
    /// accelerated iterate for the next. See the [module docs](self).
    pub(super) fn step(&mut self, ws: &mut FlattenWorkspace) -> Result<Step, SolveError> {
        let n2 = self.x.len();
        ws.rhs.clear();
        ws.rhs.resize(n2, 0.0);
        let tris = ws.shape.as_chunks::<3>().0;
        let local = tracing::trace_span!("arap_local").entered();
        let mut energy = self.local(tris, &self.x, &mut ws.rhs);
        // An accelerated iterate must not cost more; one whose energy is
        // not a number is turned down too.
        if self.accelerated && (energy.is_nan() || energy > self.energy) {
            self.x.copy_from_slice(&self.plain);
            self.rejected += 1;
            energy = self.local(tris, &self.x, &mut ws.rhs);
        }
        drop(local);
        if !energy.is_finite() {
            return Ok(Step::Stuck);
        }
        {
            let _span = tracing::trace_span!("arap_solve").entered();
            ws.rigid.solve(&mut ws.rhs, 2)?;
        }
        let g = &ws.rhs;
        if !g.iter().all(|v| v.is_finite()) {
            return Ok(Step::Stuck);
        }
        self.energy = energy;

        // The links, on the plain step: its energy is known not to be
        // above that of the iterate. If any changes state the matrix is
        // another, and so are the energy and the map whose fixed point is
        // wanted: start again from here.
        self.since_tied += 1;
        if self.since_tied >= TIE_EVERY && Self::retie(&mut self.ties, &self.fans, &mut ws.rigid, g)
        {
            ws.rigid.factorize()?;
            self.x.copy_from_slice(g);
            self.energy = f64::INFINITY;
            self.accelerated = false;
            self.has_prev = false;
            self.filled = 0;
            self.head = 0;
            self.since_tied = 0;
            return Ok(Step::Retied);
        }

        let _span = tracing::trace_span!("arap_anderson").entered();
        let moved = self.accelerate(g);
        Ok(Step::Moved(moved))
    }

    /// Given the plain step `g` from the iterate, makes the accelerated
    /// iterate for the next step. Returns how far `g` is from the iterate:
    /// the farthest a vertex moves, mm.
    fn accelerate(&mut self, g: &[f64]) -> f64 {
        let n2 = self.x.len();
        let n = n2 / 2;
        let mut moved: f64 = 0.0;
        for v in 0..n {
            let du = g[v] - self.x[v];
            let dv = g[n + v] - self.x[n + v];
            moved = moved.max(du * du + dv * dv);
        }

        // The newest column of differences: of the images, and of how far
        // each was from its iterate (f = g − x).
        if self.has_prev {
            let newest = self.head;
            let column = newest * n2..(newest + 1) * n2;
            let (dg, df) = (&mut self.dg[column.clone()], &mut self.df[column]);
            for i in 0..n2 {
                dg[i] = g[i] - self.g_prev[i];
                df[i] = (g[i] - self.x[i]) - self.f_prev[i];
            }
            self.head = (self.head + 1) % ANDERSON_DEPTH;
            self.filled = (self.filled + 1).min(ANDERSON_DEPTH);
            for other in 0..self.filled {
                let dot = dot(
                    &self.df[newest * n2..(newest + 1) * n2],
                    &self.df[other * n2..(other + 1) * n2],
                );
                self.gram[newest][other] = dot;
                self.gram[other][newest] = dot;
            }
        }
        for ((f, g), x) in self.f_prev.iter_mut().zip(g).zip(&self.x) {
            *f = g - x;
        }
        self.g_prev.copy_from_slice(g);
        self.has_prev = true;
        self.plain.copy_from_slice(g);

        // The next iterate: g − ΔG γ, with γ the least squares solution of
        // ΔF γ = f.
        let mut gamma = [0.0; ANDERSON_DEPTH];
        for (column, gamma) in gamma.iter_mut().enumerate().take(self.filled) {
            *gamma = dot(&self.df[column * n2..(column + 1) * n2], &self.f_prev);
        }
        self.x.copy_from_slice(g);
        if self.filled > 0 && solve_small(&self.gram, &mut gamma, self.filled) {
            for (column, &gamma) in gamma.iter().enumerate().take(self.filled) {
                let dg = &self.dg[column * n2..(column + 1) * n2];
                for (x, dg) in self.x.iter_mut().zip(dg) {
                    *x -= gamma * dg;
                }
            }
            self.accelerated = true;
        } else {
            // No history, or columns that say the same thing: start again
            // from the plain step.
            self.accelerated = false;
            self.filled = 0;
            self.head = 0;
        }
        moved.sqrt()
    }

    /// Leaves the plain step from the last iterate as the iterate: what the
    /// steps end on. Its energy is not above that of any iterate before.
    pub(super) fn settle(&mut self) {
        if self.accelerated {
            self.x.copy_from_slice(&self.plain);
            self.accelerated = false;
        }
        self.has_prev = false;
        self.filled = 0;
        self.head = 0;
    }

    /// The iterate to show: never one whose energy has not been measured
    /// yet.
    pub(super) fn shown(&self) -> &[f64] {
        if self.accelerated {
            &self.plain
        } else {
            &self.x
        }
    }

    /// The energy of the iterate, measured now.
    pub(super) fn measure(&self, ws: &mut FlattenWorkspace) -> f64 {
        ws.rhs.clear();
        ws.rhs.resize(self.x.len(), 0.0);
        self.local(ws.shape.as_chunks::<3>().0, &self.x, &mut ws.rhs)
    }

    /// Direction of the edge of the rim between `from` and `to` at the
    /// iterate; zero if it has no length.
    fn direction(&self, from: usize, to: usize) -> DVec2 {
        let n = self.x.len() / 2;
        DVec2::new(self.x[to] - self.x[from], self.x[n + to] - self.x[n + from]).normalize_or_zero()
    }

    /// Length of the stretch `span` of the rim at the iterate, mm.
    fn span_length(&self, span: Span) -> f64 {
        let n = self.x.len() / 2;
        self.rim[span.start as usize..span.end as usize]
            .iter()
            .map(|edge| {
                let (from, to) = (edge.from as usize, edge.to as usize);
                (self.x[to] - self.x[from]).hypot(self.x[n + to] - self.x[n + from])
            })
            .sum()
    }

    /// What a unit pull along the stretch `span` does to the piece, into
    /// column `a` of `pulls`: `A⁻¹ Jᵀ` of [`Arap::close`], one solve.
    /// Returns whether there was anything to solve: a stretch that is all
    /// held (the straight line) has nothing to give, its pull is zero, and
    /// the matrix between the stretches reads its pivot as "leave it".
    fn pull(
        &mut self,
        ws: &mut FlattenWorkspace,
        a: usize,
        span: Span,
    ) -> Result<bool, SolveError> {
        let n2 = self.x.len();
        let n = n2 / 2;
        let edges = &self.rim[span.start as usize..span.end as usize];
        let all_held = edges
            .iter()
            .all(|edge| self.held[edge.from as usize] && self.held[edge.to as usize]);
        if all_held {
            self.pulls[a * n2..(a + 1) * n2].fill(0.0);
            return Ok(false);
        }
        ws.rhs.clear();
        ws.rhs.resize(n2, 0.0);
        for edge in edges {
            let (from, to) = (edge.from as usize, edge.to as usize);
            let dir = self.direction(from, to);
            ws.rhs[to] += dir.x;
            ws.rhs[n + to] += dir.y;
            ws.rhs[from] -= dir.x;
            ws.rhs[n + from] -= dir.y;
        }
        // The held vertices do not move.
        for &pin in &self.pins {
            ws.rhs[pin as usize] = 0.0;
            ws.rhs[n + pin as usize] = 0.0;
        }
        ws.rigid.solve(&mut ws.rhs, 2)?;
        self.pulls[a * n2..(a + 1) * n2].copy_from_slice(&ws.rhs);
        Ok(true)
    }

    /// Makes every stretch `spans` of the rim as long as `targets` says, mm:
    /// the lengths on the body.
    ///
    /// The lengths `ℓ(U)` of the stretches must be `targets`. Newton on the
    /// constraint, with the smallest step in the norm of the matrix `A` of
    /// the global step: `δ = A⁻¹ Jᵀ (J A⁻¹ Jᵀ)⁻¹ (targets − ℓ)`, with `J`
    /// the derivative of the lengths, whose row for a stretch is, on each
    /// of its vertices, the difference of the directions of the two edges
    /// that meet there. `A⁻¹ Jᵀ` is what a unit pull along each stretch does
    /// to the piece, springs of the rim and fabric inside together: the
    /// stretch gives evenly along its length, and the rest follows as far
    /// as it must. One solve per stretch; then the same pulls are used for
    /// a few more corrections, which is enough because the directions
    /// hardly change.
    pub(super) fn close(
        &mut self,
        ws: &mut FlattenWorkspace,
        spans: &[Span],
        targets: &[f64],
    ) -> Result<Closing, SolveError> {
        let n2 = self.x.len();
        let n = n2 / 2;
        let k = spans.len();
        let mut done = Closing::default();
        let off = |arap: &Self| {
            spans
                .iter()
                .zip(targets)
                .map(|(&span, &target)| (arap.span_length(span) - target).abs())
                .fold(0.0, f64::max)
        };
        done.before_mm = off(self);
        done.after_mm = done.before_mm;
        if k == 0 || !done.before_mm.is_finite() {
            return Ok(done);
        }
        // Where the piece was, to say how far it moved.
        self.plain.copy_from_slice(&self.x);
        self.pulls.clear();
        self.pulls.resize(k * n2, 0.0);
        self.schur.clear();
        self.schur.resize(k * k, 0.0);
        self.lambda.clear();
        self.lambda.resize(k, 0.0);
        'passes: for _ in 0..CLOSE_PASSES {
            if done.after_mm <= CLOSE_TOL_MM {
                break;
            }
            // A⁻¹ Jᵀ, stretch by stretch: what a unit pull along each does.
            for (a, &span) in spans.iter().enumerate() {
                if self.pull(ws, a, span)? {
                    done.solves += 1;
                }
            }
            // S = J A⁻¹ Jᵀ: how much stretch a gets longer for a unit pull
            // along stretch b.
            self.schur.fill(0.0);
            for (a, span) in spans.iter().enumerate() {
                for edge in &self.rim[span.start as usize..span.end as usize] {
                    let (from, to) = (edge.from as usize, edge.to as usize);
                    let dir = self.direction(from, to);
                    for b in 0..k {
                        let y = &self.pulls[b * n2..(b + 1) * n2];
                        self.schur[a * k + b] +=
                            dir.x * (y[to] - y[from]) + dir.y * (y[n + to] - y[n + from]);
                    }
                }
            }
            // Symmetric but for the rounding: the factorisation reads the
            // lower triangle. And damped (Levenberg 1944): see
            // `CLOSE_DAMPING`.
            for a in 0..k {
                for b in 0..a {
                    self.schur[a * k + b] =
                        f64::midpoint(self.schur[a * k + b], self.schur[b * k + a]);
                }
                self.schur[a * k + a] *= 1.0 + CLOSE_DAMPING;
            }
            if !factor_small(&mut self.schur, k) {
                break;
            }
            for _ in 0..CLOSE_CORRECTIONS {
                for (a, (&span, &target)) in spans.iter().zip(targets).enumerate() {
                    self.lambda[a] = target - self.span_length(span);
                }
                solve_factored(&self.schur, &mut self.lambda, k);
                if !self.lambda.iter().all(|l| l.is_finite()) {
                    break 'passes;
                }
                for (a, &lambda) in self.lambda.iter().enumerate() {
                    let pull = &self.pulls[a * n2..(a + 1) * n2];
                    for (x, pull) in self.x.iter_mut().zip(pull) {
                        *x += lambda * pull;
                    }
                }
                let before = done.after_mm;
                done.after_mm = off(self);
                if done.after_mm <= CLOSE_TOL_MM {
                    break 'passes;
                }
                // Not getting closer with these directions.
                if done.after_mm > 0.5 * before {
                    break 'passes;
                }
            }
        }
        let mut moved: f64 = 0.0;
        for v in 0..n {
            let du = self.x[v] - self.plain[v];
            let dv = self.x[n + v] - self.plain[n + v];
            moved = moved.max(du * du + dv * dv);
        }
        done.moved_mm = moved.sqrt();
        Ok(done)
    }
}

/// How many partial sums [`dot`] keeps.
const DOT_LANES: usize = 8;

/// `a · b`, added up in [`DOT_LANES`] partial sums: element `i` goes to sum
/// `i mod 8`, the sums are added two by two in a fixed order, then what is
/// left past the last whole block of eight, in order.
///
/// One running sum is a chain in which every addition waits for the one
/// before; eight chains run side by side and can be vectorised. The
/// acceleration takes ten of these a step over the whole iterate: they were
/// most of its time (M3-T05). The order of the additions depends only on
/// the length of the vectors, never on how the steps are split or on the
/// machine: plain multiplications and additions, none fused, so the same
/// bytes wherever IEEE 754 is kept.
fn dot(a: &[f64], b: &[f64]) -> f64 {
    let (a, a_rest) = a.as_chunks::<DOT_LANES>();
    let (b, b_rest) = b.as_chunks::<DOT_LANES>();
    let mut lanes = [0.0; DOT_LANES];
    for (a, b) in a.iter().zip(b) {
        for lane in 0..DOT_LANES {
            lanes[lane] += a[lane] * b[lane];
        }
    }
    let rest: f64 = a_rest.iter().zip(b_rest).map(|(a, b)| a * b).sum();
    ((lanes[0] + lanes[4]) + (lanes[2] + lanes[6]))
        + ((lanes[1] + lanes[5]) + (lanes[3] + lanes[7]))
        + rest
}

/// Solves `gram γ = rhs` for the leading `m` unknowns, in place, by Cholesky
/// factorisation. `false` if the matrix is not positive definite enough:
/// columns that are nearly combinations of each other.
fn solve_small(
    gram: &[[f64; ANDERSON_DEPTH]; ANDERSON_DEPTH],
    rhs: &mut [f64; ANDERSON_DEPTH],
    m: usize,
) -> bool {
    /// Smallest pivot over the diagonal entry it comes from.
    const PIVOT: f64 = 1e-10;
    let mut lower = [[0.0; ANDERSON_DEPTH]; ANDERSON_DEPTH];
    for i in 0..m {
        for j in 0..=i {
            let done: f64 = (0..j).map(|k| lower[i][k] * lower[j][k]).sum();
            let rest = gram[i][j] - done;
            if i == j {
                // A NaN fails here too.
                if rest.is_nan() || rest <= PIVOT * gram[i][i] {
                    return false;
                }
                lower[i][i] = rest.sqrt();
            } else {
                lower[i][j] = rest / lower[j][j];
            }
        }
    }
    for i in 0..m {
        let done: f64 = (0..i).map(|k| lower[i][k] * rhs[k]).sum();
        rhs[i] = (rhs[i] - done) / lower[i][i];
    }
    for i in (0..m).rev() {
        let done: f64 = (i + 1..m).map(|k| lower[k][i] * rhs[k]).sum();
        rhs[i] = (rhs[i] - done) / lower[i][i];
    }
    rhs.iter().take(m).all(|g| g.is_finite())
}

/// Factorises the symmetric `k × k` matrix `s` (row major) as `L D Lᵀ` in
/// place: `L` below the diagonal, `D` on it. A pivot that is not positive
/// enough is a stretch that cannot be pulled (all its edges have no length
/// flat): its `D` is set to 0, which [`solve_factored`] reads as "leave it".
/// `false` if nothing can be pulled.
fn factor_small(s: &mut [f64], k: usize) -> bool {
    /// Smallest pivot over the diagonal entry it comes from.
    const PIVOT: f64 = 1e-12;
    let mut any = false;
    for j in 0..k {
        let own = s[j * k + j];
        let mut d = own;
        for p in 0..j {
            d -= s[j * k + p] * s[j * k + p] * s[p * k + p];
        }
        if d > PIVOT * own && d.is_finite() {
            any = true;
        } else {
            d = 0.0;
        }
        s[j * k + j] = d;
        for i in j + 1..k {
            let mut sum = s[i * k + j];
            for p in 0..j {
                sum -= s[i * k + p] * s[j * k + p] * s[p * k + p];
            }
            s[i * k + j] = if d > 0.0 { sum / d } else { 0.0 };
        }
    }
    any
}

/// Solves with the factors of [`factor_small`], in place.
fn solve_factored(s: &[f64], x: &mut [f64], k: usize) {
    for i in 0..k {
        for p in 0..i {
            x[i] -= s[i * k + p] * x[p];
        }
    }
    for i in 0..k {
        let d = s[i * k + i];
        x[i] = if d > 0.0 { x[i] / d } else { 0.0 };
    }
    for i in (0..k).rev() {
        for p in i + 1..k {
            x[i] -= s[p * k + i] * x[p];
        }
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    /// The shortest edge the rod takes at `stiffness`: `2 EI / l³` is the
    /// bound of the weights.
    fn shortest(stiffness: f64) -> f64 {
        (2.0 * stiffness / MAX_RIM_WEIGHT).cbrt()
    }

    fn rod_of(lens: &[f64], stiffness: f64) -> Vec<u32> {
        let span = Span {
            start: 0,
            end: u32::try_from(lens.len()).expect("few edges"),
            reversed: false,
        };
        let mut out = vec![7; 3];
        rod_vertices(span, stiffness, |k| lens[k], &mut out);
        out
    }

    #[test]
    fn the_rod_leaves_out_the_edges_too_short_for_it() {
        // Not stiff at all: every vertex, whatever the lengths.
        assert_eq!(rod_of(&[1.0, 0.0, 1e-9, 2.0], 0.0), [0, 1, 2, 3, 4]);
        let ei = RIM_BENDING_MM3;
        assert!((shortest(ei) - 0.0843).abs() < 1e-4, "{}", shortest(ei));
        // Edges long enough: every vertex.
        assert_eq!(rod_of(&[1.0, 0.1, 0.09, 2.0], ei), [0, 1, 2, 3, 4]);
        // The edge of the neckline: its far end is left out, the rod goes
        // on from the near one.
        assert_eq!(rod_of(&[4.674, 0.934, 0.002, 3.846], ei), [0, 1, 2, 4]);
        // Short edges one after the other add up.
        assert_eq!(rod_of(&[1.0, 0.03, 0.03, 0.03, 1.0], ei), [0, 1, 4, 5]);
        // The ends of the stretch are always there: a short first edge
        // loses its far end, a short last edge its near one.
        assert_eq!(rod_of(&[0.002, 3.0, 2.0], ei), [0, 2, 3]);
        assert_eq!(rod_of(&[3.0, 2.0, 0.002], ei), [0, 1, 3]);
        assert_eq!(rod_of(&[0.01, 0.01], ei), [0, 2]);
        assert_eq!(rod_of(&[0.01], ei), [0, 1]);
        // A stiffer rod needs longer edges: 2 EI / l³ at the bound.
        assert_eq!(rod_of(&[1.0, 0.1, 1.0], 8.0 * ei), [0, 1, 3]);
        // A stretch that does not start at the first edge of the rim.
        let span = Span {
            start: 5,
            end: 8,
            reversed: true,
        };
        let mut out = Vec::new();
        rod_vertices(span, ei, |k| [1.0, 0.001, 1.0][k - 5], &mut out);
        assert_eq!(out, [5, 6, 8]);
    }

    proptest! {
        /// Whatever the edges: the rod starts and ends with the stretch,
        /// goes one way, has no two vertices nearer than its shortest edge
        /// but its two ends, and leaves no vertex farther than that from
        /// one it goes through.
        #[test]
        fn the_rod_of_any_stretch(
            lens in prop::collection::vec(
                prop_oneof![0.0..0.2f64, 0.0..0.01f64, 0.5..8.0f64, Just(0.0)],
                1..40,
            ),
            stiffness in 1.0..2000.0f64,
        ) {
            let all = rod_of(&lens, 0.0);
            let count = u32::try_from(lens.len()).expect("few edges");
            prop_assert_eq!(&all, &(0..=count).collect::<Vec<_>>());
            let rod = rod_of(&lens, stiffness);
            prop_assert_eq!(rod[0], 0);
            prop_assert_eq!(rod[rod.len() - 1], count);
            prop_assert!(rod.windows(2).all(|w| w[0] < w[1]));
            let along = |from: u32, to: u32| -> f64 {
                lens[from as usize..to as usize].iter().sum()
            };
            let least = shortest(stiffness);
            for w in rod.windows(2) {
                let weight = 2.0 * stiffness / along(w[0], w[1]).powi(3);
                prop_assert!(
                    rod.len() == 2 || weight <= MAX_RIM_WEIGHT * (1.0 + 1e-9),
                    "{rod:?}: an edge of {} mm", along(w[0], w[1])
                );
                // The vertices left out between the two.
                for k in w[0] + 1..w[1] {
                    let near = along(w[0], k).min(along(k, w[1]));
                    prop_assert!(near < least * (1.0 + 1e-9), "{rod:?}: {k} at {near} mm");
                }
            }
        }
    }

    /// The laned sum is the plain one to the rounding, at every length
    /// around a block of eight, and exactly on numbers that add without
    /// rounding.
    #[test]
    fn dot_is_the_plain_sum() {
        for len in 0..40_u32 {
            let a: Vec<f64> = (0..len).map(|i| f64::from(i) * 0.37 - 3.0).collect();
            let b: Vec<f64> = (0..len).map(|i| 1.0 / (f64::from(i) + 1.5)).collect();
            let plain: f64 = a.iter().zip(&b).map(|(a, b)| a * b).sum();
            assert!(
                (dot(&a, &b) - plain).abs() <= 1e-13 * (1.0 + plain.abs()),
                "{len}"
            );
            let whole: Vec<f64> = (0..len).map(f64::from).collect();
            let exact: f64 = whole.iter().map(|w| w * w).sum();
            // As numbers: the plain sum of nothing is −0.
            #[allow(clippy::float_cmp)]
            let same = dot(&whole, &whole) == exact;
            assert!(same, "{len}");
        }
    }
}
