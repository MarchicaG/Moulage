//! Fairing of a line on the surface: the points of a spline are moved
//! sideways, on the surface, until the line laid flat has no corners.
//!
//! **Why.** A spline is smooth in space, and its points are brought to the
//! surface one by one (`curve`, "Reprojection"). What a pattern cuts is not
//! the line in space but the line *laid flat* with the surface around it,
//! and the two differ where the mesh has a crease: a line that crosses a
//! crease of 60° at 45° to it and is straight seen from outside turns by
//! about 20° once the two faces are unfolded, and across the bottom of a
//! fold the closest point of the surface jumps from one slope to the other.
//! Around the armpit the line of an armhole came out with turns of 12° to
//! 37° between points 3 mm apart, with the opposite curvature in between: a
//! scalloped cutting line (review M2-1, m9).
//!
//! **The line laid flat.** Between two consecutive points of a spline the
//! path is a geodesic: laid flat, a straight segment of length `ℓ`. All the
//! turning of the line is at its points, and [`turn`] measures it there on
//! the surface itself, with the faces around the point unfolded. Lengths
//! `ℓ(i)` (from point `i` to the next) and turns `κ(i)` are the *development*
//! of the line: a polygon in the plane, exact along the line whatever the
//! curvature of the surface.
//!
//! **What is minimised.** Each point that may move is given a sideways shift
//! `δ(i)`, along the normal to the line in the surface, positive to the left.
//! To first order a shift changes the turn of its point and of the two next
//! to it:
//!
//! ```text
//! κ'(i) = κ(i) + (δ(i-1) - δ(i)) / ℓ(i-1) + (δ(i+1) - δ(i)) / ℓ(i)
//! ```
//!
//! (the second difference of `δ`: moving a point to the left makes the line
//! turn right there and left at its neighbours). The shifts minimise
//!
//! ```text
//! E = Σ (κ'(i) - κ*(i))² / h(i)  +  Σ h(i) · δ(i)² / L⁴     h(i) = (ℓ(i-1) + ℓ(i)) / 2
//! ```
//!
//! With `κ* = 0` the first sum is the bending energy `∫ k² ds` of the
//! polygon (`k = κ / h` the curvature at a point, `h` the length it stands
//! for); the second keeps the line where it was. This is the smoothing
//! spline of Reinsch ("Smoothing by spline functions", Numer. Math. 10,
//! 1967) written for the normal offset of a curve. Its Euler-Lagrange
//! equation, `δ'''' + δ / L⁴ = -k''`, says what it does: a ripple of the
//! curvature of wavelength `Λ` is reduced by the factor
//! `1 / (1 + (2πL / Λ)⁴)`. With [`FAIR_LENGTH_MM`] = 5 mm the scallops (8 to
//! 16 mm) lose nine tenths and more, and the shape the nodes give the line
//! (60 mm and more) keeps 95%: where the curvature is already even,
//! `k'' = 0` and nothing moves. A single corner of angle `θ` is spread over
//! a few `L` with the curvature at most `θ / (2√2 L)`: under 1/10 mm for any
//! corner up to 80°.
//!
//! The nodes do not move (`δ = 0`), but their turn is in the sum: the points
//! next to a node move so that the line is smooth *through* it. The same
//! holds for the points just outside the stretch being faired, so the faired
//! stretch joins the rest of the line without a corner.
//!
//! The energy is quadratic in `δ`: one linear system, symmetric, positive
//! definite and pentadiagonal, solved by an `LDLᵀ` factorisation along the
//! band in `O(n)` (Golub, Van Loan, "Matrix computations", 4.3.5). On a
//! closed line the turn at the first node couples the points before and
//! after it, one entry far from the band; it is a term of rank one, added
//! back with the formula of Sherman and Morrison.
//!
//! **Only where it is needed.** A point is a corner if the line laid flat
//! turns there by [`FAIR_EXCESS_DEG`] more than the spline in space does
//! (the angle between the chords of the spline itself, before the surface
//! moved it): a corner that the surface put there. The turn the spline has
//! of its own is not one, however tight: the spline in space turns *with*
//! the body as well as along it, so it turns at least as much as an even
//! line on the surface does. The shifts are solved only for the points
//! within [`FAIR_WINDOW_MM`] of a corner. A line without corners is not
//! touched at all and keeps its points bit for bit: on a plane, where the
//! line laid flat is the line in space, every spline.
//!
//! **What is left as it was.** Three kinds of corner are not the fairing's
//! to take out, and keep their turn (`κ*` is the turn they have, and neither
//! they nor the two points next to them move, so it does not change):
//! - a corner of the line as it was drawn, where the spline in space turns
//!   by more than [`FAIR_DRAWN_DEG`]: nodes a few millimetres apart, a line
//!   that turns back at a node;
//! - a corner past what moving points by a millimetre can do
//!   ([`FAIR_MOST_DEG`], and [`FAIR_MOST_FIXED_DEG`] at a point that cannot
//!   move: rounding the corner of a node means bulging the line on both
//!   sides of it);
//! - the two ends of a stretch left to a geodesic, whose turn is not the
//!   spline's.
//!
//! **On the surface.** The shifts come from the linear model, and the
//! surface is not flat: each point is moved by [`walk`]ing straight on the
//! surface (the faces unfolded one into the next), the line is stitched
//! again and measured again, and the system is solved for what is left
//! (Gauss-Newton). A round is kept only if the energy, measured on the new
//! line, went down; if no piece went another way round a hill
//! ([`Fairing::same_way`]: the length of a geodesic changes by no more than
//! its ends are moved); and if the line is not longer than it was at the
//! start by more than [`FAIR_LONGER_MM`]. Otherwise it is tried again with
//! half the shifts.
//!
//! **Beside a saddle.** The fold of an armpit is made of saddles of the
//! mesh: vertices where the angles of the faces add up to 20° to 45° more
//! than a turn. A line that passes such a vertex on one side turns, in all,
//! by that much more than one that passes it on the other: the corner *is*
//! the vertex, seen from the wrong side, and the model, which is flat, does
//! not know. Between the two sides there is a band of positions where the
//! geodesic between two points goes *through* the vertex, and there the two
//! pieces of cloth along the line see different corners ([`turn`], "Two
//! sides") whose difference no shift takes away. The energy counts what
//! both sides see, so a round that takes the line through a vertex is not
//! kept; the points that took it there are held ([`Fairing::hold_caught`])
//! and the round is solved again with the others, which spread the turn on
//! the side the line is on.
//!
//! **Length.** A scalloped line is longer than the smooth one through the
//! same nodes, and fairing gives the difference back: 0.05 to 0.2 mm for a
//! corner of 12° to 25°, 0.45 to 0.55 mm for one of 33° to 37° (the armhole
//! of the reference bodice at sizes 50 to 54). Nothing here keeps the
//! length: doing so means bulging the line between its nodes, by 2 to 3 mm
//! to keep the turns under 12° (measured: `docs/DECISIONS.md`, "M3-T03").

use std::f64::consts::{PI, TAU};

use glam::{DVec3, Vec3A};
use mou_mesh::{FaceId, PathPoint, SurfacePath, SurfacePoint, Topology};

use crate::curve::MAX_SURFACE_STEP_MM;
use crate::unfold::{angle_3d, face_positions, touches};

/// Smoothing length `L`, mm: ripples of the curvature shorter than `2πL`
/// (31 mm) are taken out, longer ones are kept (module docs). Half the
/// radius asked of the line where it had a corner, 10 mm.
pub(crate) const FAIR_LENGTH_MM: f64 = 5.0;

/// A point where the line laid flat turns by this much more than the spline
/// in space does, degrees, is a corner: one that the surface put there. On
/// the armhole of the reference bodice the corners are 9° to 36° more, and
/// the points of the smooth stretches are less: the spline in space turns
/// with the body as well as along it, so its turn is never below that of an
/// even line on the surface.
pub(crate) const FAIR_EXCESS_DEG: f64 = 6.0;

/// A point where the spline *in space* turns by more than this, degrees, is
/// a corner of the line as it was drawn: nodes a few millimetres apart, a
/// line that turns back at a node. It keeps its turn.
pub(crate) const FAIR_DRAWN_DEG: f64 = 20.0;

/// A corner sharper than this on the line laid flat, degrees, is past what
/// moving points by a millimetre or two can take out, and keeps its turn:
/// a line that turns back over a ridge, or round the root of an arm. The
/// corners of a crease are up to 40°.
pub(crate) const FAIR_MOST_DEG: f64 = 60.0;

/// The same at a point that cannot move (a node, a point on a vertex): to
/// make its corner rounder the line on both sides would have to bulge
/// around it.
pub(crate) const FAIR_MOST_FIXED_DEG: f64 = 30.0;

/// Fairing never leaves a line longer than it was by more than this, mm: a
/// line without its scallops is shorter, and one that got longer has bulged
/// around a point that could not move.
pub(crate) const FAIR_LONGER_MM: f64 = 0.2;

/// The points within this distance along the line from a corner, mm, are
/// the ones that move: three smoothing lengths, where the kernel of the
/// smoothing spline has fallen to 5%.
pub(crate) const FAIR_WINDOW_MM: f64 = 3.0 * FAIR_LENGTH_MM;

/// Most a point is moved in all, mm. The shifts that take out the corners of
/// a crease are under a millimetre; past this the linear model has nothing
/// to say.
pub(crate) const FAIR_REACH_MM: f64 = 2.0;

/// Rounds of solving and moving. On a stretch without curved vertices the
/// second round moves the points by hundredths of a millimetre; beside a
/// saddle of the mesh points are held and shifts are halved, and the rounds
/// are three or four.
pub(crate) const FAIR_ROUNDS: u32 = 8;

/// Times the shifts of a round are halved when the line they give is not
/// better, before giving up.
pub(crate) const FAIR_HALVINGS: u32 = 3;

/// Most times a line is stitched again while it is faired: what bounds the
/// cost of a curve.
pub(crate) const FAIR_STITCHES: u32 = 12;

/// A round whose largest shift is below this, mm, is not made: the line has
/// settled.
pub(crate) const FAIR_DONE_MM: f64 = 0.02;

/// A round that lowers the energy by less than this fraction is the last:
/// the next would cost a stitching of the whole line for less still.
pub(crate) const FAIR_GAIN: f64 = 0.02;

/// A segment of a path shorter than this, mm, is a stub: it has no
/// direction to speak of ([`Fairing::measure`]). Positions are `f32`, exact
/// to 10⁻⁴ mm on a body, and a point is brought onto an edge or a vertex it
/// is within a micrometre of.
const STUB_MM: f64 = 0.05;

/// Added to the bound on the change of length of a piece
/// ([`Fairing::same_way`]), mm: positions are rounded to `f32`, and a point
/// moved onto an edge is brought to it.
const SAME_WAY_SLACK_MM: f64 = 0.01;

/// A barycentric coordinate below this at the point where a walk leaves a
/// face means that it leaves through a corner: there is no straight on
/// through a vertex, and the walk stops.
const WALK_CORNER: f64 = 1e-6;

/// Faces a walk may cross: a walk of [`FAIR_REACH_MM`] crosses two or three.
const WALK_FACES: u32 = 16;

/// Turn of a path at `here`, between the segment that comes from `before`
/// and the one that goes to `after`, radians: positive to the left, seen
/// from outside the surface. Zero where the path is straight on the surface.
///
/// The directions of the two segments are angles on a scale that goes once
/// round the point counter-clockwise: the plane of the face inside a face;
/// the two faces unfolded about the edge on an edge (`2π` in all); the fan
/// of the faces around a vertex, whose angles there add up to `Θ`, which is
/// not `2π` where the surface is curved. The path is straight when it leaves
/// half of the scale on each side, and the turn is what the left side lacks:
/// `Θ/2 − (angle from the way out, counter-clockwise, to the way in)`. At a
/// vertex this is the straightest geodesic of Polthier and Schmies
/// ("Straightest geodesics on polyhedral surfaces", 1998).
///
/// **Two sides.** A piece of cloth cut along the path sees its own side of
/// the point: laid flat, the piece on the left has there the angle from the
/// way out to the way in, and its edge turns by `π` less that; the piece on
/// the right has the rest of `Θ`. Inside a face and on an edge the two agree.
/// At a vertex they differ by `Θ − 2π`, the curvature of the surface there
/// with its sign changed: with `e = Θ/2 − π` (the second value returned,
/// zero off the vertices, positive at a saddle) the edge of the left piece
/// turns by `turn − e` and that of the right one by `turn + e`. A path that
/// goes through a saddle of the mesh has a corner of `2e` shared between
/// the two pieces, whatever its turn.
///
/// `None` where there is no turn to speak of: a neighbour at the very place
/// of the point, a vertex on the boundary, points that do not share a face.
pub(crate) fn turn(
    topo: &Topology,
    pos: &[Vec3A],
    before: &PathPoint,
    here: &PathPoint,
    after: &PathPoint,
) -> Option<(f64, f64)> {
    let at = here.position_f64(topo, pos);
    let ends = [before, after].map(|point| (point, point.position_f64(topo, pos) - at));
    // False for NaN too.
    if !ends.iter().all(|(_, offset)| offset.length_squared() > 0.0) {
        return None;
    }
    let (total, [back, ahead]) = match *here {
        PathPoint::Face(inside) => {
            // Two axes of the plane of the face, counter-clockwise.
            let [corner, second, third] = face_positions(topo, pos, inside.face);
            let first = (second - corner).try_normalize()?;
            let across = (second - corner)
                .cross(third - corner)
                .cross(first)
                .try_normalize()?;
            (
                TAU,
                ends.map(|(_, offset)| offset.dot(across).atan2(offset.dot(first))),
            )
        }
        PathPoint::Edge { edge, .. } => {
            // `[0, π]` is the face of the half-edge that names the edge,
            // `[π, 2π]` the one of its twin, where that half-edge runs
            // backwards (as `check::direction_at_edge`).
            let h = edge.halfedge();
            let [a, b] = topo.edge_vertices(edge).map(|v| pos[v.index()].as_dvec3());
            let along = b - a;
            (
                TAU,
                ends.map(|(point, offset)| {
                    if touches(topo, point, h.face()) {
                        angle_3d(along, offset)
                    } else {
                        PI + angle_3d(-along, offset)
                    }
                }),
            )
        }
        PathPoint::Vertex(v) => {
            if topo.is_boundary_vertex(v) {
                return None;
            }
            // The fan, counter-clockwise from its first edge (as
            // `check::fan`): a direction is the sum of the angles of the
            // faces before the one that holds the point, plus the angle
            // inside that face.
            let mut total = 0.0;
            let mut direction = [f64::NAN; 2];
            for h in topo.outgoing(v) {
                let first = pos[topo.dest(h).index()].as_dvec3() - at;
                let last = pos[topo.origin(topo.prev(h)).index()].as_dvec3() - at;
                for (slot, (point, offset)) in direction.iter_mut().zip(ends) {
                    if slot.is_nan() && touches(topo, point, h.face()) {
                        *slot = total + angle_3d(first, offset);
                    }
                }
                total += angle_3d(first, last);
            }
            (total, direction)
        }
    };
    // NaN: a neighbour on none of the faces of the point.
    if total.is_nan() || total <= 0.0 {
        return None;
    }
    let left = (back - ahead).rem_euclid(total);
    let turn = 0.5 * total - left;
    turn.is_finite().then_some((turn, 0.5 * total - PI))
}

/// Walks straight on the surface from `start` for `dist` mm in the direction
/// `dir`, and returns where it ends.
///
/// `dir` is a direction of space; what counts is its part in the plane of
/// the face of `start`. Inside a face the walk is a segment. Where it meets
/// an edge it goes on in the face on the other side with that face turned
/// about the edge into the plane of the first, as a hinge: the part of the
/// direction along the edge stays, the part across it becomes the one that
/// enters the new face. Laid flat, the walk is one straight segment: the
/// exponential map of the surface, exact as long as no vertex is met.
///
/// A start on an edge, expressed in either of its faces, walks into
/// whichever face the direction points to.
///
/// `None` if the walk meets a vertex (there is no straight on through one),
/// the boundary of the surface, or a face without area; or if `dir` has no
/// part in the plane of the face.
pub(crate) fn walk(
    topo: &Topology,
    pos: &[Vec3A],
    start: SurfacePoint,
    dir: DVec3,
    dist: f64,
) -> Option<SurfacePoint> {
    let mut face = start.face;
    let mut weights = start.barycentric().map(f64::from);
    let mut dir = dir;
    let mut left = dist;
    for _ in 0..WALK_FACES {
        let corners = face_positions(topo, pos, face);
        let sides = [
            corners[2] - corners[1],
            corners[0] - corners[2],
            corners[1] - corners[0],
        ];
        let normal = sides[2].cross(-sides[1]);
        let area = normal.length_squared();
        if area.is_nan() || area <= 0.0 {
            return None;
        }
        let ahead = (dir - normal * (dir.dot(normal) / area)).try_normalize()?;
        // How fast each barycentric coordinate changes along the walk: the
        // gradient of the coordinate of a corner is perpendicular to the
        // opposite side, towards the corner, one over the height long.
        let rate = sides.map(|side| normal.cross(side).dot(ahead) / area);
        // The walk leaves the face where the first coordinate reaches zero.
        let mut exit: Option<(f64, usize)> = None;
        for (corner, (&weight, &rate)) in weights.iter().zip(&rate).enumerate() {
            if rate < 0.0 {
                let reach = weight.max(0.0) / -rate;
                if exit.is_none_or(|(nearest, _)| reach < nearest) {
                    exit = Some((reach, corner));
                }
            }
        }
        // The three rates add up to zero and are not all zero.
        let (reach, opposite) = exit?;
        if left <= reach {
            let end = [0, 1, 2].map(|corner| weights[corner] + rate[corner] * left);
            // Rounding to the precision of a surface point is the intent.
            #[allow(clippy::cast_possible_truncation)]
            return SurfacePoint::new(face, [end[1] as f32, end[2] as f32]);
        }
        // Through the edge opposite that corner, which runs from corner
        // `from` to corner `to`.
        let (from, to) = ((opposite + 1) % 3, (opposite + 2) % 3);
        let on_edge = [
            weights[from] + rate[from] * reach,
            weights[to] + rate[to] * reach,
        ];
        if !(on_edge[0] > WALK_CORNER && on_edge[1] > WALK_CORNER) {
            return None;
        }
        let along = on_edge[1] / (on_edge[0] + on_edge[1]);
        // Corners are 0, 1 or 2.
        #[allow(clippy::cast_possible_truncation)]
        let twin = topo.twin(topo.halfedge(face, from as u8))?;
        // The twin runs from corner `to` back to corner `from`.
        let (next, origin) = (twin.face(), usize::from(twin.corner()));
        let edge = (corners[to] - corners[from]).try_normalize()?;
        // Unit vectors across the edge, each into its own face.
        let inward = normal.cross(edge).try_normalize()?;
        let beyond = face_positions(topo, pos, next);
        let onward = (beyond[1] - beyond[0])
            .cross(beyond[2] - beyond[0])
            .cross(-edge)
            .try_normalize()?;
        dir = edge * ahead.dot(edge) - onward * ahead.dot(inward);
        weights = [0.0; 3];
        weights[origin] = along;
        weights[(origin + 1) % 3] = 1.0 - along;
        left -= reach;
        face = next;
    }
    None
}

/// A line laid flat: what [`Fairing::measure`] reads on a path, one entry
/// per point of the spline in the order of the line.
#[derive(Debug, Clone, Default)]
struct Reading {
    /// Index in the path of each point.
    index: Vec<u32>,
    /// Points that never move: nodes, points on a vertex, ends of a stretch
    /// left to a geodesic.
    fixed: Vec<bool>,
    /// Length of the piece from each point to the next, mm; on a closed line
    /// the last entry is the piece back to the first point, on an open one it
    /// is zero.
    len: Vec<f64>,
    /// Turn of the line at each point, radians ([`turn`]); NaN where it has
    /// none.
    turn: Vec<f64>,
    /// What the two sides of a point on a vertex see on top of its turn,
    /// squared ([`turn`], "Two sides"); zero elsewhere.
    own: Vec<f64>,
    /// The same plus the turn squared, added up over the vertices that the
    /// piece from each point to the next passes through.
    inside: Vec<f64>,
}

impl Reading {
    fn with_capacity(capacity: usize) -> Self {
        Self {
            index: Vec::with_capacity(capacity),
            fixed: Vec::with_capacity(capacity),
            len: Vec::with_capacity(capacity),
            turn: Vec::with_capacity(capacity),
            own: Vec::with_capacity(capacity),
            inside: Vec::with_capacity(capacity),
        }
    }

    #[cfg(test)]
    fn capacity(&self) -> usize {
        self.index.capacity()
            + self.fixed.capacity()
            + self.len.capacity()
            + self.turn.capacity()
            + self.own.capacity()
            + self.inside.capacity()
    }

    /// The point before `j` and the one after, around the loop on a closed
    /// line; `None` at the ends of an open one.
    fn beside(&self, closed: bool, j: usize) -> Option<(usize, usize)> {
        let count = self.index.len();
        if count < 3 {
            None
        } else if closed {
            Some(((j + count - 1) % count, (j + 1) % count))
        } else {
            (j > 0 && j + 1 < count).then(|| (j - 1, j + 1))
        }
    }

    /// Length of the line that point `j` stands for, mm: half of each of its
    /// two pieces. Zero at the ends of an open line.
    fn span(&self, closed: bool, j: usize) -> f64 {
        self.beside(closed, j).map_or(0.0, |(before, _)| {
            f64::midpoint(self.len[before], self.len[j])
        })
    }

    /// Whether point `j` has a turn to speak of, and it is the spline's:
    /// not at an end of a stretch left to a geodesic.
    fn turns(&self, closed: bool, j: usize) -> bool {
        self.beside(closed, j).is_some_and(|(before, _)| {
            let long = self.len[before] > MAX_SURFACE_STEP_MM || self.len[j] > MAX_SURFACE_STEP_MM;
            self.turn[j].is_finite() && self.span(closed, j) > 0.0 && !long
        })
    }
}

/// The development of a spline and the shifts that fair it: scratch memory
/// for [`curve`](crate::curve), which owns the points and the path.
///
/// The caller [`measure`](Self::measure)s the path it stitched,
/// [`keep`](Self::keep)s the reading and asks whether there is anything to
/// fair ([`begin`](Self::begin)). Then, round after round, it
/// [`solve`](Self::solve)s for the shifts, takes the [`frames`](Self::frames)
/// of the points on the path, moves them to where [`trial`](Self::trial)
/// says, stitches and measures again, and [`accept`](Self::accept)s the
/// round if the [`energy`](Self::energy) went down.
#[derive(Debug, Clone)]
pub(crate) struct Fairing {
    /// The line that is kept, and the one being tried.
    now: Reading,
    next: Reading,
    /// The points being faired: within reach of a corner, and not fixed.
    free: Vec<bool>,
    /// The turn each point should have, radians: zero, or for a corner that
    /// is left as it was (module docs) the turn it has; NaN for a point
    /// without a turn, which is not in the energy.
    want: Vec<f64>,
    /// How far each point has been moved so far, mm, to the left.
    shift: Vec<f64>,
    /// The shift of the round, mm.
    step: Vec<f64>,
    /// Where each free point is on the path that is kept, in the face the
    /// line leaves it by, and the unit normal to the line there, to the
    /// left; zero for a point that cannot be moved.
    from: Vec<SurfacePoint>,
    side: Vec<DVec3>,
    /// The band of the system: diagonal and the two above it; right-hand
    /// side; the vector of the rank-one term of a closed line.
    diag: Vec<f64>,
    over: Vec<f64>,
    over2: Vec<f64>,
    rhs: Vec<f64>,
    wrap: Vec<f64>,
    /// Whether the line is closed.
    closed: bool,
    /// Length of the line when the fairing began, mm.
    length: f64,
}

impl Fairing {
    pub(crate) fn with_capacity(capacity: usize) -> Self {
        let floats = || Vec::with_capacity(capacity);
        Self {
            now: Reading::with_capacity(capacity),
            next: Reading::with_capacity(capacity),
            free: Vec::with_capacity(capacity),
            want: floats(),
            shift: floats(),
            step: floats(),
            from: Vec::with_capacity(capacity),
            side: Vec::with_capacity(capacity),
            diag: floats(),
            over: floats(),
            over2: floats(),
            rhs: floats(),
            wrap: floats(),
            closed: false,
            length: 0.0,
        }
    }

    /// Total capacity of the buffers, for the test that nothing grows.
    #[cfg(test)]
    pub(crate) fn capacity(&self) -> usize {
        self.now.capacity()
            + self.next.capacity()
            + self.free.capacity()
            + self.want.capacity()
            + self.shift.capacity()
            + self.step.capacity()
            + self.from.capacity()
            + self.side.capacity()
            + self.diag.capacity()
            + self.over.capacity()
            + self.over2.capacity()
            + self.rhs.capacity()
            + self.wrap.capacity()
    }

    /// Reads the development of `path` at the points of the spline, as the
    /// line being tried: `points` gives, in order, the index in the path of
    /// each point and whether it is a node. The first is the first point of
    /// the path.
    pub(crate) fn measure(
        &mut self,
        topo: &Topology,
        pos: &[Vec3A],
        path: &SurfacePath,
        points: impl Iterator<Item = (u32, bool)>,
    ) {
        let line = &path.points;
        let count = line.len();
        // The turn at point `at` of the path, if it has one.
        let turn_at = |at: usize| {
            let inner = path.closed || (at > 0 && at + 1 < count);
            (inner && at < count && count >= 3)
                .then(|| {
                    let before = &line[(at + count - 1) % count];
                    let after = &line[(at + 1) % count];
                    turn(topo, pos, before, &line[at], after)
                })
                .flatten()
        };
        self.closed = path.closed;
        let reading = &mut self.next;
        reading.index.clear();
        reading.fixed.clear();
        reading.len.clear();
        reading.turn.clear();
        reading.own.clear();
        reading.inside.clear();
        // Whether the segment from point `at` of the path to the next is too
        // short to have a direction.
        let stub = |at: usize| {
            let from = line[at % count].position_f64(topo, pos);
            let to = line[(at + 1) % count].position_f64(topo, pos);
            // False for NaN.
            from.distance(to) < STUB_MM
        };
        for (index, node) in points {
            let at = index as usize;
            let vertex = matches!(line.get(at), Some(PathPoint::Vertex(_)));
            reading.index.push(index);
            reading.fixed.push(node || vertex);
            let (mut bend, excess) = turn_at(at).unwrap_or((f64::NAN, 0.0));
            // A point within micrometres of an edge has the crossing of the
            // edge right next to it, and the direction of the stub between
            // the two is noise (a node brought onto a vertex is moved by
            // more than the stub is long). The turn of the line there is
            // that of the three points together: from the segment before
            // the stub to the one after it.
            if bend.is_finite() && count >= 5 {
                if (path.closed || at >= 2) && stub((at + count - 1) % count) {
                    bend += turn_at((at + count - 1) % count).map_or(0.0, |(turn, _)| turn);
                }
                if (path.closed || at + 2 < count) && stub(at) {
                    bend += turn_at((at + 1) % count).map_or(0.0, |(turn, _)| turn);
                }
            }
            reading.turn.push(bend);
            reading.own.push(excess * excess);
        }
        // The pieces: from each point to the next, along the path.
        let points = reading.index.len();
        let mut from = line.first().map(|p| p.position_f64(topo, pos));
        let mut walked = 0;
        for j in 0..points {
            let to = match reading.index.get(j + 1) {
                Some(&next) => next as usize,
                None if path.closed => count,
                None => walked,
            };
            let (mut length, mut inside) = (0.0, 0.0);
            while walked < to {
                walked += 1;
                let here = line.get(walked % count).map(|p| p.position_f64(topo, pos));
                if let (Some(a), Some(b)) = (from, here) {
                    length += a.distance(b);
                }
                from = here;
                // A vertex inside the piece: a geodesic goes through a
                // saddle, and the two sides see a corner there.
                if walked < to
                    && matches!(line.get(walked), Some(PathPoint::Vertex(_)))
                    && let Some((bend, excess)) = turn_at(walked)
                {
                    inside += bend * bend + excess * excess;
                }
            }
            reading.len.push(length);
            reading.inside.push(inside);
        }
        // The ends of a stretch left to a geodesic stay where they are.
        for j in 0..points {
            if reading.len[j] > MAX_SURFACE_STEP_MM {
                reading.fixed[j] = true;
                reading.fixed[(j + 1) % points] = true;
            }
        }
    }

    /// Makes the line last measured the one that is kept.
    pub(crate) fn keep(&mut self) {
        std::mem::swap(&mut self.now, &mut self.next);
    }

    /// What is minimised (module docs, "What is minimised"), per millimetre:
    /// the bending energy of a line laid flat, `Σ (κ − κ*)² / h` over its
    /// points, with what the two sides of the vertices on it see, plus
    /// `Σ h δ² / L⁴`. With `tried`, of the line last measured, each point
    /// moved by its shift so far and `scale` times its step of the round;
    /// without, of the line that is kept.
    pub(crate) fn energy(&self, tried: Option<f64>) -> f64 {
        let reading = if tried.is_some() {
            &self.next
        } else {
            &self.now
        };
        let scale = tried.unwrap_or(0.0);
        let keep = 1.0 / FAIR_LENGTH_MM.powi(4);
        let mut energy = 0.0;
        for j in 0..reading.index.len() {
            let span = reading.span(self.closed, j);
            if span > 0.0 {
                let off = reading.turn[j] - self.want[j];
                if off.is_finite() {
                    energy += (off * off + reading.own[j]) / span;
                }
                if self.free[j] {
                    let shift = self.shift[j] + scale * self.step[j];
                    energy += keep * span * shift * shift;
                }
            }
            // A corner inside a piece stands for half the piece.
            if reading.inside[j] > 0.0 && reading.len[j] > 0.0 {
                energy += reading.inside[j] / (0.5 * reading.len[j]);
            }
        }
        energy
    }

    /// Finds the corners of the line that is kept and marks the points to
    /// fair around them. False if there is none: the line is left alone.
    ///
    /// `in_space` gives for each point, in order, the turn of the spline in
    /// space there, radians: the angle between the chords of the spline
    /// itself, before the surface moved it, to the point before and to the
    /// point after (anything at the ends of an open line).
    pub(crate) fn begin(&mut self, in_space: impl Iterator<Item = f64>) -> bool {
        let (line, closed) = (&self.now, self.closed);
        let count = line.index.len();
        self.free.clear();
        self.free.resize(count, false);
        self.shift.clear();
        self.shift.resize(count, 0.0);
        self.step.clear();
        self.step.resize(count, 0.0);
        self.want.clear();
        self.want.resize(count, f64::NAN);
        self.length = line.len.iter().sum();
        for (j, in_space) in in_space.take(count).enumerate() {
            let turn = line.turn[j];
            if !line.turns(closed, j) {
                // The turn at an end of a stretch left to a geodesic is not
                // the spline's: it stays as it is.
                self.want[j] = turn;
                continue;
            }
            // Also for NaN: a corner of the line as drawn keeps its turn,
            // and so does one too sharp to take out.
            let most = if line.fixed[j] {
                FAIR_MOST_FIXED_DEG
            } else {
                FAIR_MOST_DEG
            };
            if !(in_space <= FAIR_DRAWN_DEG.to_radians() && turn.abs() <= most.to_radians()) {
                self.want[j] = turn;
                continue;
            }
            self.want[j] = 0.0;
            if turn.abs() - in_space <= FAIR_EXCESS_DEG.to_radians() {
                continue;
            }
            // The points within reach, on both sides.
            self.free[j] = true;
            let mut reach = 0.0;
            let mut k = j;
            while let Some((before, _)) = line.beside(closed, k) {
                reach += line.len[before];
                if reach > FAIR_WINDOW_MM || before == j {
                    break;
                }
                self.free[before] = true;
                k = before;
            }
            let mut reach = 0.0;
            let mut k = j;
            while let Some((_, after)) = line.beside(closed, k) {
                reach += line.len[k];
                if reach > FAIR_WINDOW_MM || after == j {
                    break;
                }
                self.free[after] = true;
                k = after;
            }
        }
        let mut any = false;
        for j in 0..count {
            // The first point is a node; the ends of an open line too. A
            // corner of the line as drawn stays as it was: the point and the
            // two next to it, which make its turn, do not move.
            let drawn = |k: usize| self.want[k] != 0.0 && self.want[k].is_finite();
            let Some((before, after)) = line.beside(closed, j) else {
                self.free[j] = false;
                continue;
            };
            self.free[j] &= !line.fixed[j] && j > 0 && !drawn(j) && !drawn(before) && !drawn(after);
            any |= self.free[j];
        }
        any
    }

    /// Solves for the shifts of the round (module docs, "What is
    /// minimised"), from the line that is kept and the shifts made so far.
    /// Returns the largest, mm.
    pub(crate) fn solve(&mut self) -> f64 {
        let (line, closed) = (&self.now, self.closed);
        let count = line.index.len();
        let keep = 1.0 / FAIR_LENGTH_MM.powi(4);
        for band in [&mut self.over, &mut self.over2, &mut self.wrap] {
            band.clear();
            band.resize(count, 0.0);
        }
        self.diag.clear();
        self.rhs.clear();
        for j in 0..count {
            // A point that does not move has the equation `δ = 0`.
            let (diag, rhs) = if self.free[j] {
                let weight = keep * line.span(closed, j);
                (weight, -weight * self.shift[j])
            } else {
                (1.0, 0.0)
            };
            self.diag.push(diag);
            self.rhs.push(rhs);
        }
        // The term of the first node of a closed line, when it couples two
        // points too far apart for the band: its weight.
        let mut far: Option<f64> = None;
        for j in 0..count {
            let Some((before, after)) = line.beside(closed, j) else {
                continue;
            };
            // What the turn is off by: the term is `w (off + Σ c · δ)²`.
            let (turn, back, ahead) = (line.turn[j] - self.want[j], line.len[before], line.len[j]);
            // False for NaN too.
            if !(turn.is_finite() && back > 0.0 && ahead > 0.0) {
                continue;
            }
            let weight = 2.0 / (back + ahead);
            // κ' = κ + Σ c · δ over the three points, those that move.
            let mut terms = [
                (before, 1.0 / back),
                (j, -(1.0 / back + 1.0 / ahead)),
                (after, 1.0 / ahead),
            ];
            for term in &mut terms {
                if !self.free[term.0] {
                    term.1 = 0.0;
                }
            }
            if before.abs_diff(after) > 2 && terms[0].1 != 0.0 && terms[2].1 != 0.0 {
                // Only at the first point of a closed line, which is a node:
                // `w (κ + u·δ)²` with `u` on the last point and the second.
                debug_assert!(j == 0 && far.is_none());
                self.wrap[before] = terms[0].1;
                self.wrap[after] = terms[2].1;
                self.rhs[before] -= weight * turn * terms[0].1;
                self.rhs[after] -= weight * turn * terms[2].1;
                far = Some(weight);
                continue;
            }
            for &(p, cp) in &terms {
                if cp == 0.0 {
                    continue;
                }
                self.rhs[p] -= weight * turn * cp;
                for &(q, cq) in &terms {
                    if cq == 0.0 || q < p {
                        continue;
                    }
                    let entry = weight * cp * cq;
                    match q - p {
                        0 => self.diag[p] += entry,
                        1 => self.over[p] += entry,
                        2 => self.over2[p] += entry,
                        // Two points that move on either side of a point
                        // that wraps: only the case above.
                        _ => debug_assert!(false, "an entry off the band"),
                    }
                }
            }
        }
        solve_band(
            &mut self.diag,
            &mut self.over,
            &mut self.over2,
            &mut [&mut self.rhs, &mut self.wrap],
        );
        // Sherman-Morrison: (B + w u uᵀ)⁻¹ b = y − z · w (u·y) / (1 + w (u·z)),
        // with y = B⁻¹ b and z = B⁻¹ u. `wrap` held u and now holds z; u is
        // read back from the lengths it came from.
        let correction = far.map_or(0.0, |weight| {
            let (last, second) = (count - 1, 1);
            let u = [1.0 / line.len[last], 1.0 / line.len[0]];
            let uy = u[0] * self.rhs[last] + u[1] * self.rhs[second];
            let uz = u[0] * self.wrap[last] + u[1] * self.wrap[second];
            weight * uy / (1.0 + weight * uz)
        });
        let mut largest = 0.0_f64;
        for j in 0..count {
            let mut step = 0.0;
            if self.free[j] {
                step = self.rhs[j] - correction * self.wrap[j];
                // Within reach of where the point started. NaN moves nothing.
                let total = (self.shift[j] + step).clamp(-FAIR_REACH_MM, FAIR_REACH_MM);
                step = total - self.shift[j];
                if !step.is_finite() {
                    step = 0.0;
                }
            }
            self.step[j] = step;
            largest = largest.max(step.abs());
        }
        largest
    }

    /// Reads on `path`, the one that is kept, where each free point is and
    /// which way is sideways: what [`trial`](Self::trial) moves it from.
    ///
    /// The normal is that of the direction halfway between the way in and
    /// the way out, laid flat: the way out turned back by half the turn of
    /// the point, then a quarter turn to the left, in the face the line
    /// leaves the point by.
    pub(crate) fn frames(&mut self, topo: &Topology, pos: &[Vec3A], path: &SurfacePath) {
        let count = path.points.len();
        self.from.clear();
        self.side.clear();
        for j in 0..self.now.index.len() {
            let at = self.now.index[j] as usize;
            let frame = self.free[j]
                .then(|| {
                    let here = path.points.get(at)?;
                    let next = path.points.get((at + 1) % count)?;
                    let face = PathPoint::common_face(topo, here, next)?;
                    let from = here.on_face(topo, face)?;
                    let out = (next.position_f64(topo, pos) - here.position_f64(topo, pos))
                        .try_normalize()?;
                    let [a, b, c] = face_positions(topo, pos, face);
                    let normal = (b - a).cross(c - a).try_normalize()?;
                    let half = -0.5 * self.now.turn[j];
                    let tangent = out * half.cos() + normal.cross(out) * half.sin();
                    Some((from, normal.cross(tangent)))
                })
                .flatten();
            let (from, side) = frame.unwrap_or((
                SurfacePoint {
                    face: FaceId(0),
                    uv: [0.0, 0.0],
                },
                DVec3::ZERO,
            ));
            self.from.push(from);
            self.side.push(side);
        }
    }

    /// Where point `j` goes with `scale` times its step of the round: from
    /// its place on the path, along the normal to the line in the surface.
    /// `None` for a point that does not move, or cannot (the walk meets a
    /// vertex): it stays where it is.
    pub(crate) fn trial(
        &self,
        topo: &Topology,
        pos: &[Vec3A],
        j: usize,
        scale: f64,
    ) -> Option<SurfacePoint> {
        let step = scale * self.step[j];
        let side = self.side[j];
        // False for NaN too.
        if !(self.free[j] && step.abs() > 0.0 && side != DVec3::ZERO) {
            return None;
        }
        walk(topo, pos, self.from[j], side * step.signum(), step.abs())
    }

    /// Whether the line last measured is the line that is kept with its
    /// points moved by `scale` times their steps, and not another one: no
    /// piece is longer or shorter than the moves of its two ends allow.
    ///
    /// The distance on the surface between two points changes by no more
    /// than the two are moved (the triangle inequality). The geodesic the
    /// solver returns is locally shortest, in the class of its first
    /// attempt: when a piece changes by more, it has gone the other way
    /// round a hill or a vertex.
    pub(crate) fn same_way(&self, scale: f64) -> bool {
        let count = self.now.index.len();
        if self.next.index.len() != count {
            return false;
        }
        // Nor is the whole line longer than it was to begin with.
        let length: f64 = self.next.len.iter().sum();
        if length.is_nan() || length > self.length + FAIR_LONGER_MM {
            return false;
        }
        (0..count).all(|j| {
            let moved = scale * (self.step[j].abs() + self.step[(j + 1) % count].abs());
            // False for NaN.
            (self.next.len[j] - self.now.len[j]).abs() <= moved + SAME_WAY_SLACK_MM
        })
    }

    /// Takes the round as made with `scale` times its steps: the line last
    /// measured is the one that is kept.
    pub(crate) fn accept(&mut self, scale: f64) {
        for (shift, step) in self.shift.iter_mut().zip(&self.step) {
            *shift += scale * step;
        }
        self.keep();
    }

    /// Holds where they are the two ends of every piece that, in the line
    /// last measured, passes through a vertex it did not pass through in the
    /// line that is kept. True if any point was held.
    ///
    /// A geodesic goes through a saddle of the mesh over a whole band of
    /// positions of its ends, and there the two sides of the line see a
    /// corner that no shift of its points takes away: the energy goes up at
    /// once. The points that would take the line there stay, and the others
    /// are solved again around them.
    pub(crate) fn hold_caught(&mut self) -> bool {
        let count = self.now.index.len().min(self.next.index.len());
        let mut any = false;
        for j in 0..count {
            if self.next.inside[j] > self.now.inside[j] {
                for end in [j, (j + 1) % count] {
                    any |= self.free[end];
                    self.free[end] = false;
                }
            }
        }
        any
    }
}

/// Solves `A x = b` for each right-hand side `b` of `sides`, in place, with
/// `A` symmetric, positive definite and pentadiagonal: `diag[i] = A[i][i]`,
/// `over[i] = A[i][i+1]`, `over2[i] = A[i][i+2]` (the entries past the end
/// are not read). The band is overwritten by its factors.
///
/// `A = L D Lᵀ` with `L` unit lower triangular with two sub-diagonals
/// (Golub, Van Loan, "Matrix computations", 4.3.5: the factors of a band
/// matrix keep its band): `D` goes to `diag`, the first sub-diagonal of `L`
/// to `over`, the second to `over2`. Then `L y = b`, `D z = y`, `Lᵀ x = z`.
fn solve_band(diag: &mut [f64], over: &mut [f64], over2: &mut [f64], sides: &mut [&mut Vec<f64>]) {
    let count = diag.len();
    for i in 0..count {
        // A[i][i] = D[i] + l1[i-1]² D[i-1] + l2[i-2]² D[i-2]
        if i >= 1 {
            diag[i] -= over[i - 1] * over[i - 1] * diag[i - 1];
        }
        if i >= 2 {
            diag[i] -= over2[i - 2] * over2[i - 2] * diag[i - 2];
        }
        // A[i+1][i] = l1[i] D[i] + l2[i-1] D[i-1] l1[i-1]
        if i >= 1 {
            over[i] -= over2[i - 1] * diag[i - 1] * over[i - 1];
        }
        over[i] /= diag[i];
        // A[i+2][i] = l2[i] D[i]
        over2[i] /= diag[i];
    }
    for side in sides {
        for i in 0..count {
            if i >= 1 {
                side[i] -= over[i - 1] * side[i - 1];
            }
            if i >= 2 {
                side[i] -= over2[i - 2] * side[i - 2];
            }
        }
        for i in 0..count {
            side[i] /= diag[i];
        }
        for i in (0..count).rev() {
            if i + 1 < count {
                side[i] -= over[i] * side[i + 1];
            }
            if i + 2 < count {
                side[i] -= over2[i] * side[i + 2];
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mou_mesh::VertexId;
    use mou_mesh::shapes;

    /// `SplitMix64`.
    struct Rng(u64);

    impl Rng {
        fn unit(&mut self) -> f64 {
            self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut z = self.0;
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            #[allow(clippy::cast_precision_loss)]
            {
                ((z ^ (z >> 31)) >> 11) as f64 / (1_u64 << 53) as f64
            }
        }
    }

    /// The band solver against Gaussian elimination on the full matrix:
    /// random matrices `Mᵀ M + I` with `M` tridiagonal, which are positive
    /// definite and pentadiagonal like those of the fairing.
    #[test]
    fn the_band_solver_agrees_with_elimination() {
        let mut rng = Rng(7);
        for count in [1_usize, 2, 3, 4, 7, 40] {
            let mut m = vec![vec![0.0; count]; count];
            for (i, row) in m.iter_mut().enumerate() {
                for (j, entry) in row.iter_mut().enumerate() {
                    if i.abs_diff(j) <= 1 {
                        *entry = rng.unit() * 4.0 - 2.0;
                    }
                }
            }
            let mut a = vec![vec![0.0; count]; count];
            for i in 0..count {
                for j in 0..count {
                    a[i][j] = (0..count).map(|k| m[k][i] * m[k][j]).sum::<f64>()
                        + f64::from(u8::from(i == j));
                }
            }
            let b: Vec<f64> = (0..count).map(|_| rng.unit() * 10.0 - 5.0).collect();
            let mut diag: Vec<f64> = (0..count).map(|i| a[i][i]).collect();
            let mut over: Vec<f64> = (0..count)
                .map(|i| if i + 1 < count { a[i][i + 1] } else { 0.0 })
                .collect();
            let mut over2: Vec<f64> = (0..count)
                .map(|i| if i + 2 < count { a[i][i + 2] } else { 0.0 })
                .collect();
            let mut x = b.clone();
            solve_band(&mut diag, &mut over, &mut over2, &mut [&mut x]);
            for i in 0..count {
                let back: f64 = (0..count).map(|j| a[i][j] * x[j]).sum();
                assert!(
                    (back - b[i]).abs() < 1e-9,
                    "{count}: row {i}: {back} {}",
                    b[i]
                );
            }
        }
    }

    fn at(nx: u32, i: u32, j: u32) -> VertexId {
        VertexId(j * (nx + 1) + i)
    }

    /// The face of the grid, if any, that holds the three vertices.
    fn face_of(topo: &Topology, vertices: [VertexId; 3]) -> Option<FaceId> {
        (0..topo.face_count())
            .map(FaceId)
            .find(|&f| vertices.iter().all(|v| topo.face_vertices(f).contains(v)))
    }

    /// A grid folded along the line `x = fold`, one of its grid lines, like
    /// a roof, by `angle`: the part past the line is turned down about it.
    /// Every face is still the triangle it was.
    fn folded(nx: u32, ny: u32, fold: f32, angle: f32) -> shapes::Shape {
        let mut shape = shapes::grid(nx, ny);
        for p in &mut shape.positions {
            let past = p.x - fold;
            if past > 0.0 {
                *p = Vec3A::new(fold + past * angle.cos(), p.y, -past * angle.sin());
            }
        }
        shape
    }

    /// Where a point of the folded grid was before the fold.
    fn unfolded(at: DVec3, fold: f64) -> DVec3 {
        if at.z == 0.0 {
            at
        } else {
            let past = (at.x - fold).hypot(at.z);
            DVec3::new(fold + past, at.y, 0.0)
        }
    }

    #[test]
    fn a_walk_on_the_plane_is_a_segment() {
        let shape = shapes::grid(8, 8);
        let (topo, pos) = (&shape.topology, &shape.positions);
        let start = SurfacePoint::new(FaceId(0), [0.3, 0.3]).expect("inside");
        let from = start.position(topo, pos).as_dvec3();
        let mut rng = Rng(11);
        for _ in 0..500 {
            let angle = rng.unit() * TAU;
            // Out of the plane too: only the part in the plane counts.
            let dir = DVec3::new(angle.cos(), angle.sin(), rng.unit() - 0.5);
            let dist = rng.unit() * 45.0;
            let flat = DVec3::new(angle.cos(), angle.sin(), 0.0);
            let expected = from + flat * dist;
            let inside = (0.0..80.0).contains(&expected.x) && (0.0..80.0).contains(&expected.y);
            match walk(topo, pos, start, dir, dist) {
                Some(end) => {
                    let end = end.position(topo, pos).as_dvec3();
                    // The end is rounded to a surface point, and brought
                    // onto an edge it is within a micrometre of.
                    assert!(end.distance(expected) < 5e-3, "{end} {expected}");
                }
                // Out of the grid, or through a vertex: one direction in
                // thousands.
                None => assert!(!inside || dist > 5.0, "{angle} {dist}"),
            }
        }
    }

    #[test]
    fn a_walk_over_a_fold_is_a_segment_of_the_sheet_laid_flat() {
        let fold = 30.0_f32;
        let shape = folded(8, 8, fold, 1.1);
        let (topo, pos) = (&shape.topology, &shape.positions);
        let mut rng = Rng(13);
        let mut crossed = 0;
        for _ in 0..500 {
            // From the flat side, anywhere in a face next to the fold.
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let (i, j) = (2, 1 + (rng.unit() * 6.0) as u32);
            let face = face_of(topo, [at(8, i, j), at(8, i + 1, j), at(8, i + 1, j + 1)])
                .or_else(|| face_of(topo, [at(8, i, j), at(8, i + 1, j + 1), at(8, i, j + 1)]))
                .expect("a face of the cell");
            let (u, v) = (rng.unit() * 0.8 + 0.1, rng.unit() * 0.8 + 0.1);
            #[allow(clippy::cast_possible_truncation)]
            let uv = if u + v > 0.95 {
                [(1.0 - u) as f32 * 0.9, (1.0 - v) as f32 * 0.9]
            } else {
                [u as f32, v as f32]
            };
            let start = SurfacePoint::new(face, uv).expect("inside");
            let from = start.position(topo, pos).as_dvec3();
            let angle = (rng.unit() - 0.5) * 2.0;
            let dir = DVec3::new(angle.cos(), angle.sin(), 0.0);
            let dist = 2.0 + rng.unit() * 20.0;
            let Some(end) = walk(topo, pos, start, dir, dist) else {
                continue;
            };
            let end = end.position(topo, pos).as_dvec3();
            crossed += u32::from(end.z < 0.0);
            let expected = from + dir * dist;
            let flat = unfolded(end, f64::from(fold));
            assert!(flat.distance(expected) < 5e-3, "{flat} {expected}");
        }
        assert!(crossed > 100, "{crossed} walks crossed the fold");
    }

    #[test]
    fn a_walk_from_an_edge_goes_where_the_direction_points() {
        let shape = shapes::grid(4, 4);
        let (topo, pos) = (&shape.topology, &shape.positions);
        // The middle of an inner edge (along `x = 20`), expressed in each of
        // its two faces.
        let ends = [at(4, 2, 1), at(4, 2, 2)];
        let h = (0..topo.halfedge_count())
            .map(mou_mesh::HalfEdgeId)
            .find(|&h| [topo.origin(h), topo.dest(h)] == ends)
            .expect("a vertical inner edge");
        let twin = topo.twin(h).expect("inner");
        let from = SurfacePoint::on_halfedge(h, 0.5)
            .position(topo, pos)
            .as_dvec3();
        for start in [
            SurfacePoint::on_halfedge(h, 0.5),
            SurfacePoint::on_halfedge(twin, 0.5),
        ] {
            for dir in [DVec3::X, -DVec3::X, DVec3::new(0.6, 0.8, 0.0)] {
                let end = walk(topo, pos, start, dir, 3.0).expect("a walk");
                let end = end.position(topo, pos).as_dvec3();
                assert!(
                    end.distance(from + dir * 3.0) < 1e-4,
                    "{start:?} {dir}: {end}"
                );
            }
        }
        // Through a vertex there is no straight on: along the edge, past
        // its end.
        let a = pos[topo.origin(h).index()].as_dvec3();
        let b = pos[topo.dest(h).index()].as_dvec3();
        let along = SurfacePoint::on_halfedge(h, 0.5);
        assert_eq!(walk(topo, pos, along, (b - a).normalize(), 15.0), None);
    }

    #[test]
    fn turns_on_the_plane_are_the_angles_of_the_plane() {
        let shape = shapes::grid(6, 6);
        let (topo, pos) = (&shape.topology, &shape.positions);
        let centre = at(6, 3, 3);
        // A point strictly inside a face, one on an edge, and a vertex, each
        // with neighbours on straight lines at known angles.
        let mut checked = 0;
        for here in [
            PathPoint::Vertex(centre),
            PathPoint::from_surface_point(
                topo,
                SurfacePoint::on_halfedge(topo.vertex_halfedge(centre), 0.4),
            ),
        ] {
            let origin = here.position_f64(topo, pos);
            for h in topo.outgoing(centre) {
                for g in topo.outgoing(centre) {
                    let [before, after] = [h, g].map(|h| PathPoint::Vertex(topo.dest(h)));
                    if before == after
                        || PathPoint::common_face(topo, &before, &here).is_none()
                        || PathPoint::common_face(topo, &after, &here).is_none()
                        || before == here
                        || after == here
                    {
                        continue;
                    }
                    let arriving = origin - before.position_f64(topo, pos);
                    let leaving = after.position_f64(topo, pos) - origin;
                    let expected = arriving.cross(leaving).z.atan2(arriving.dot(leaving));
                    let (got, excess) = turn(topo, pos, &before, &here, &after).expect("a turn");
                    assert!(excess.abs() < 1e-9, "{excess}");
                    // ±π are the same turn.
                    let off = (got - expected).rem_euclid(TAU);
                    assert!(off.min(TAU - off) < 1e-9, "{here:?}: {got} {expected}");
                    checked += 1;
                }
            }
        }
        assert!(checked > 20, "{checked}");
    }

    /// A walk over the fold and the geodesic between its two ends are the
    /// same line: the geodesic is as long as the walk and does not turn at
    /// any of the edges it crosses.
    #[test]
    fn a_walk_is_the_geodesic_between_its_ends() {
        let shape = folded(8, 8, 30.0, 1.1);
        let (topo, pos) = (&shape.topology, &shape.positions);
        let start = SurfacePoint::new(FaceId(0), [0.3, 0.3]).expect("inside");
        let mut solver = crate::GeodesicSolver::new(topo);
        let mut path = SurfacePath::new();
        let mut rng = Rng(17);
        let mut crossings = 0;
        for _ in 0..200 {
            let angle = (rng.unit() - 0.2) * 1.2;
            let dir = DVec3::new(angle.cos(), angle.sin(), 0.0);
            let dist = 20.0 + rng.unit() * 40.0;
            let Some(end) = walk(topo, pos, start, dir, dist) else {
                continue;
            };
            let info = solver
                .shortest_path(topo, pos, start, end, &mut path)
                .expect("connected");
            assert!(
                (info.length_mm - dist).abs() < 5e-3,
                "{} {dist}",
                info.length_mm
            );
            for w in path.points.windows(3) {
                let (got, _) = turn(topo, pos, &w[0], &w[1], &w[2]).expect("a turn");
                assert!(got.abs() < 1e-4, "{got} at {:?}", w[1]);
                crossings += 1;
            }
        }
        assert!(crossings > 300, "{crossings} crossings");
    }
}
