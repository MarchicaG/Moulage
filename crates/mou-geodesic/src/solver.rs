//! Locally shortest paths between two points of the surface (decision D19).
//!
//! The method is of the family of Martínez, Velho and Carvalho ("Computing
//! geodesics on triangular meshes", Computers & Graphics 29, 2005) in the form
//! given by Xin and Wang ("Efficiently determining a locally exact shortest
//! path on polyhedral surfaces", Computer-Aided Design 39, 2007): a path
//! along the edges fixes on which side of each vertex the geodesic passes,
//! and that choice is corrected until the path is straight.
//!
//! 1. **First guess** (`dijkstra`): the shortest path along the edges, from
//!    the vertices around the first point to those around the second.
//! 2. **Strip** (`unfold`): the faces that path runs beside. At every vertex
//!    of the path the strip turns around it on one side, the one on which
//!    the edge path makes the smaller angle.
//! 3. **Funnel** (`funnel`): the shortest path inside the unfolded strip. It
//!    is straight except where it bends around a vertex of the strip's
//!    boundary.
//! 4. **Iteration at the vertices.** A bend is where the strip is in the way.
//!    At a bend around the vertex `v` the path makes, on the side of the
//!    strip, an angle `α > π`; on the other side the angle is `β = Θ - α`,
//!    with `Θ` the sum of the angles of the faces around `v`. If `β < π` the
//!    path is not locally shortest: cutting the corner on the other side of
//!    `v` is shorter. The strip is then *flipped*: the faces around `v` on
//!    the strip's side are replaced by those on the other side, and the
//!    funnel is run again. All the bends of a pass are flipped together. The
//!    old path still lies in the closure of the new strip (it only touches
//!    `v`), so the length never grows, and it drops at every flip.
//!
//!    When no bend can be flipped the path is a geodesic: unfolded, it is
//!    straight across every edge, and where it passes through a vertex both
//!    angles are at least π, or the vertex is on the boundary of the surface
//!    (Mitchell, Mount, Papadimitriou 1987, section 3: that is the general
//!    form of a locally shortest path). On a smooth body `Θ` is near 2π and
//!    bends survive only at saddle points and along the boundary.
//!
//!    The edge path can be far from the geodesic (it follows the directions
//!    of the mesh), and the bends alone move the strip slowly: the passes
//!    also move the rest of the strip's boundary towards the straight line,
//!    as `GeodesicSolver::flip_bends` explains. That only changes how fast
//!    the iteration gets there, not what it stops at.
//!
//! The result is the shortest path *in the class of the first guess*: the one
//! obtained by pulling the edge path tight without letting it jump over a
//! handle or a hole. It is not guaranteed to be the globally shortest one.
//!
//! **Validity.** The output is built from the strip, not from coordinates:
//! one point on each portal the path crosses, in order, between the two end
//! points. Two consecutive portals are edges of one face, so consecutive
//! points share a face whatever the arithmetic produced. Parameters are
//! clamped into the edge, the ones too close to an end become the vertex,
//! and equal consecutive points are merged; none of this can separate two
//! neighbours from their common face (see `GeodesicSolver::write_path`).
//! Non-finite or degenerate positions give a path that is valid and
//! meaningless, never an invalid one or a panic.

use std::f64::consts::PI;

use glam::{DVec2, Vec3A};
use mou_math::orient2d;
use mou_math::tol::{ANGLE_EPS, BARY_SNAP};
use mou_mesh::{FaceId, HalfEdgeId, PathPoint, SurfacePath, SurfacePoint, Topology, VertexId};

use crate::dijkstra::VertexSearch;
use crate::funnel::{Corner, Funnel};
use crate::unfold::{
    Strip, Unfolded, across, angle_2d, angle_3d, corner_angle, index_u32, locate, portal_crossing,
    touches,
};

/// Most passes of the iteration at the vertices before giving up.
///
/// A pass moves the strip by one ring of faces, so a path needs about as
/// many passes as there are rings between the edge path and the geodesic. On
/// meshes of the size of the body the most seen is 46 on the body itself, 98
/// on other shapes, 167 on a sphere between points 175° apart; only within a
/// degree of the antipode, where every direction is almost as short, does
/// the count approach the cap (figures in `docs/DECISIONS.md`). Beyond the
/// cap the path returned is still valid and no longer than the edge path,
/// with [`GeodesicInfo::straight`] false. The cap also bounds the time: a
/// pass costs a few microseconds per hundred faces of the strip.
pub const MAX_ITERATIONS: u32 = 512;

/// A crossing closer than this to an end of its edge, as a fraction of the
/// edge, becomes that vertex.
///
/// [`BARY_SNAP`] plus one percent. The margin absorbs the `f32` rounding of
/// `PathPoint::on_face`: every edge point of a path is still an edge point,
/// on the same edge, when read back as a surface point of either face.
// `f64::from` is not usable in a constant.
#[allow(clippy::cast_lossless)]
pub const CROSSING_SNAP: f64 = BARY_SNAP as f64 * 1.01;

/// Tag of a path point that is not a plain crossing of a portal: an end, a
/// bend, or a crossing that became a vertex.
const ANCHOR: u32 = u32::MAX;

/// Why a geodesic could not be computed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum GeodesicError {
    /// The two points are on parts of the surface that no path joins.
    #[error("the two points are not connected by the surface")]
    Unreachable,
    /// A point is not a point of the topology
    /// ([`SurfacePoint::is_on`]), or its position is not finite.
    #[error("a point is not on the mesh or has no finite position")]
    InvalidPoint,
    /// The topology is not the one the solver was built for, or there are
    /// fewer positions than vertices.
    #[error("the mesh is not the one the solver was built for")]
    MeshMismatch,
}

/// What [`GeodesicSolver::shortest_path`] found.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GeodesicInfo {
    /// Length of the path written, in mm: `SurfacePath::length` of it.
    pub length_mm: f64,
    /// Passes of the iteration at the vertices that changed the strip.
    pub iterations: u32,
    /// Whether the iteration reached a locally shortest path. False only if
    /// it was stopped by [`MAX_ITERATIONS`] or the length is not finite; the
    /// path is valid in both cases.
    pub straight: bool,
}

/// Computes geodesics on one topology. Holds only scratch memory: positions
/// are passed at every call, so one solver serves every size of the body.
#[derive(Debug, Clone)]
pub struct GeodesicSolver {
    halfedge_count: u32,
    search: VertexSearch,
    /// Vertices of the edge path.
    vertex_path: Vec<u32>,
    strip: Strip,
    /// The strip being rebuilt by a pass of flips.
    next_portals: Vec<HalfEdgeId>,
    /// Portals crossed turning around a vertex, one list per direction.
    fan_ccw: Vec<HalfEdgeId>,
    fan_cw: Vec<HalfEdgeId>,
    flat: Unfolded,
    funnel: Funnel,
    /// Bends of the path in the current strip.
    corners: Vec<Corner>,
    /// What a pass decided for each bend, and the portals of the bends that
    /// flip, one after the other.
    verdicts: Vec<Verdict>,
    spokes: Vec<HalfEdgeId>,
    /// For every portal that starts the run of a left (right) vertex: the
    /// index of the bend at that vertex, or [`NO_BEND`].
    bend_of_left: Vec<u32>,
    bend_of_right: Vec<u32>,
    /// For every vertex of the mesh: the query in which the strip was last
    /// moved across it ahead of the path.
    moved_ahead: Vec<u32>,
    /// Number of the current query, compared with `moved_ahead`.
    query: u32,
    /// The two end points in the unfolded strip.
    start: DVec2,
    end: DVec2,
    /// For every point written: the portal it crosses, or [`ANCHOR`].
    crossing_of: Vec<u32>,
}

/// Relative growth of the unfolded length, from the first funnel to the last,
/// that counts as rounding and not as a longer path.
const LENGTH_SLACK: f64 = 1e-9;

/// What the iteration at the vertices did.
#[derive(Debug, Clone, Copy)]
struct Straightened {
    /// Passes that changed the strip.
    iterations: u32,
    /// Whether the last funnel found no bend that can be shortened.
    converged: bool,
    /// Whether any pass moved the strip ahead of the path.
    moved_ahead: bool,
    /// Length of the path in the strip, unfolded, at the first funnel and at
    /// the last (0 if the strip shrank to one face).
    first_mm: f64,
    last_mm: f64,
}

/// "Not a bend" in `bend_of_left` and `bend_of_right`.
const NO_BEND: u32 = u32::MAX;

/// A vertex of the strip's boundary: the run of portals it is an end of, and
/// the side it is on.
#[derive(Debug, Clone, Copy)]
struct Run {
    first: usize,
    last: usize,
    left: bool,
}

/// What a pass decided for a bend.
#[derive(Debug, Clone, Copy)]
struct Verdict {
    /// Last portal of the run of the bend's vertex.
    last: usize,
    /// Whether the strip moves to the other side of the vertex.
    flips: bool,
    /// If it does: where in `spokes` the portals around the other side are.
    spokes: (u32, u32),
}

impl GeodesicSolver {
    /// Allocates the scratch memory for geodesics on `topo`.
    ///
    /// The search buffers are sized for the whole mesh. The strip buffers are
    /// sized for strips of `16 √F` faces, several times what a path across a
    /// body-like mesh of `F` faces crosses; a longer strip makes them grow
    /// once, and they keep their size. After that, and normally from the
    /// first call, [`GeodesicSolver::shortest_path`] does not allocate.
    pub fn new(topo: &Topology) -> Self {
        let search = VertexSearch::new(topo);
        // Truncation is the intent: a size estimate.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let strip = 16 * (f64::from(topo.face_count()).sqrt() as usize) + 64;
        let fan = search.max_valence() + 1;
        Self {
            halfedge_count: topo.halfedge_count(),
            vertex_path: Vec::with_capacity(search.vertex_count()),
            search,
            strip: Strip::with_capacity(strip),
            next_portals: Vec::with_capacity(strip),
            fan_ccw: Vec::with_capacity(fan),
            fan_cw: Vec::with_capacity(fan),
            flat: Unfolded::with_capacity(strip),
            funnel: Funnel::with_capacity(strip),
            corners: Vec::with_capacity(strip),
            verdicts: Vec::with_capacity(strip),
            spokes: Vec::with_capacity(strip),
            bend_of_left: Vec::with_capacity(strip),
            bend_of_right: Vec::with_capacity(strip),
            moved_ahead: vec![0; topo.vertex_count() as usize],
            query: 0,
            start: DVec2::ZERO,
            end: DVec2::ZERO,
            crossing_of: Vec::with_capacity(strip),
        }
    }

    /// Writes into `out` a locally shortest path from `a` to `b` on the mesh
    /// `topo` with vertex positions `pos` (see the [module docs](self) for
    /// what is guaranteed).
    ///
    /// `out` is overwritten: an open path that starts with
    /// `PathPoint::from_surface_point(topo, a)`, ends with the same for `b`,
    /// and always passes `SurfacePath::validate`. In between, one point per
    /// edge crossed (parameter in `f64`) or vertex touched. Coincident ends
    /// give a path of one point. The ends may be anywhere: inside a face, on
    /// an edge, on a vertex, on the boundary.
    ///
    /// `topo` must be the topology given to [`GeodesicSolver::new`].
    ///
    /// # Errors
    /// See [`GeodesicError`]. `out` is left empty.
    pub fn shortest_path(
        &mut self,
        topo: &Topology,
        pos: &[Vec3A],
        a: SurfacePoint,
        b: SurfacePoint,
        out: &mut SurfacePath,
    ) -> Result<GeodesicInfo, GeodesicError> {
        let _span = tracing::trace_span!("geodesic").entered();
        self.solve(topo, pos, [a, b], out, true)
    }

    /// [`GeodesicSolver::shortest_path`] from `ends[0]` to `ends[1]`. With
    /// `ahead` false the iteration flips the bends only, as it does when it
    /// has to start again (see [`GeodesicSolver::flip_bends`]).
    fn solve(
        &mut self,
        topo: &Topology,
        pos: &[Vec3A],
        [a, b]: [SurfacePoint; 2],
        out: &mut SurfacePath,
        ahead: bool,
    ) -> Result<GeodesicInfo, GeodesicError> {
        out.points.clear();
        out.closed = false;
        if topo.halfedge_count() != self.halfedge_count
            || topo.vertex_count() as usize != self.search.vertex_count()
            || pos.len() < self.search.vertex_count()
        {
            return Err(GeodesicError::MeshMismatch);
        }
        if !a.is_on(topo) || !b.is_on(topo) {
            return Err(GeodesicError::InvalidPoint);
        }
        let from = PathPoint::from_surface_point(topo, a);
        let to = PathPoint::from_surface_point(topo, b);
        let from_at = from.position(topo, pos);
        let to_at = to.position(topo, pos);
        if !from_at.is_finite() || !to_at.is_finite() {
            return Err(GeodesicError::InvalidPoint);
        }

        // Direct cases: the same point, or two points of one face, joined by
        // a segment that is a straight line in space.
        if from == to {
            out.points.push(from);
            return Ok(done(topo, pos, out, 0, true));
        }
        if PathPoint::common_face(topo, &from, &to).is_some() {
            out.points.extend([from, to]);
            return Ok(done(topo, pos, out, 0, true));
        }
        // Two adjacent faces, and the straight segment crosses their edge.
        if self.across_one_edge(topo, pos, &from, &to) {
            self.write_path(topo, &from, &to, out);
            return Ok(done(topo, pos, out, 0, true));
        }

        self.next_query();
        let (seeds, seed_count) = element_vertices(topo, pos, &from, from_at);
        let (targets, target_count) = element_vertices(topo, pos, &to, to_at);
        let targets = targets.map(|(v, _)| v);
        if !self.search.run(
            pos,
            &seeds[..seed_count],
            &targets[..target_count],
            to_at,
            &mut self.vertex_path,
        ) {
            return Err(GeodesicError::Unreachable);
        }
        if !self.strip_along_vertex_path(topo, pos, &from, &to) {
            // Not on a manifold: around every vertex of the edge path the
            // faces form one fan, which holds the next vertex.
            return Err(GeodesicError::Unreachable);
        }
        let mut result = self.straighten(topo, pos, &from, &to, ahead);
        // False also for a length that is not a number.
        let no_longer = result.last_mm <= result.first_mm * (1.0 + LENGTH_SLACK);
        if result.moved_ahead && !no_longer {
            // Moving the strip ahead of the path took it to a longer
            // geodesic than the edge path it started from (or to none, with
            // broken positions). Start again with the bends alone: every
            // step of that iteration shortens the path.
            let passes = result.iterations;
            if !self.strip_along_vertex_path(topo, pos, &from, &to) {
                return Err(GeodesicError::Unreachable);
            }
            result = self.straighten(topo, pos, &from, &to, false);
            result.iterations += passes;
        }
        self.write_path(topo, &from, &to, out);
        Ok(done(topo, pos, out, result.iterations, result.converged))
    }

    /// Starts a new query for `moved_ahead`. Query 0 means "never": when the
    /// counter wraps the marks are wiped once.
    fn next_query(&mut self) {
        if self.query == u32::MAX {
            self.moved_ahead.fill(0);
            self.query = 0;
        }
        self.query += 1;
    }

    /// The direct case of two adjacent faces: if `from` and `to` lie on two
    /// faces that share an edge and the segment between them, unfolded
    /// across that edge, is straight, leaves that one-portal strip ready for
    /// [`GeodesicSolver::write_path`] and returns true.
    ///
    /// A point on a vertex is left to the general case, where it costs
    /// nothing: the search starts and ends on it.
    fn across_one_edge(
        &mut self,
        topo: &Topology,
        pos: &[Vec3A],
        from: &PathPoint,
        to: &PathPoint,
    ) -> bool {
        let faces = match *from {
            PathPoint::Vertex(_) => [None, None],
            PathPoint::Edge { edge, .. } => {
                let h = edge.halfedge();
                [Some(h.face()), topo.twin(h).map(HalfEdgeId::face)]
            }
            PathPoint::Face(p) => [Some(p.face), None],
        };
        for face in faces.into_iter().flatten() {
            for corner in 0..3 {
                let h = topo.halfedge(face, corner);
                let Some(twin) = topo.twin(h) else { continue };
                if !touches(topo, to, twin.face()) {
                    continue;
                }
                self.strip.start_face = face;
                self.strip.portals.clear();
                self.strip.portals.push(h);
                if self.shortest_in_strip(topo, pos, from, to) && self.corners.is_empty() {
                    return true;
                }
            }
        }
        false
    }

    /// Builds the strip that runs beside the edge path in `vertex_path`,
    /// from a face that holds `from` to one that holds `to`.
    ///
    /// The vertices of the path, except an end point that is itself a
    /// vertex, are *pivots*: at each the strip turns around the vertex, from
    /// the face it is in to the first face that holds the next vertex of the
    /// path (or `to`, after the last). There are two ways around, and the
    /// strip takes the one on which the edge path makes the smaller angle:
    /// that is where a straight path can cut the corner, so most pivots are
    /// not bends from the first funnel on. Around a vertex with a marked
    /// curvature (a corner of a cube) a straight path may exist on both
    /// sides, each a local minimum the iteration would not leave: the side
    /// of the smaller angle is the one of the shorter path when the edge
    /// path is a fair picture of the geodesic.
    fn strip_along_vertex_path(
        &mut self,
        topo: &Topology,
        pos: &[Vec3A],
        from: &PathPoint,
        to: &PathPoint,
    ) -> bool {
        self.strip.portals.clear();
        let mut pivots = 0..self.vertex_path.len();
        if self
            .vertex_path
            .first()
            .map(|&v| PathPoint::Vertex(VertexId(v)))
            == Some(*from)
        {
            pivots.start += 1;
        }
        if !pivots.is_empty()
            && self
                .vertex_path
                .last()
                .map(|&v| PathPoint::Vertex(VertexId(v)))
                == Some(*to)
        {
            pivots.end -= 1;
        }
        let first = match self.vertex_path.get(pivots.start) {
            Some(&v) if !pivots.is_empty() => PathPoint::Vertex(VertexId(v)),
            _ => *to,
        };
        let Some(mut face) = PathPoint::common_face(topo, from, &first) else {
            return false;
        };
        self.strip.start_face = face;
        let mut previous = *from;
        for i in pivots.clone() {
            let pivot = VertexId(self.vertex_path[i]);
            let next = if i + 1 < pivots.end {
                PathPoint::Vertex(VertexId(self.vertex_path[i + 1]))
            } else {
                *to
            };
            let Some(reached) = self.turn_to(topo, pos, pivot, face, [&previous, &next]) else {
                return false;
            };
            face = reached;
            previous = PathPoint::Vertex(pivot);
        }
        true
    }

    /// Extends the strip from `from`, a face of `pivot`, around `pivot` to a
    /// face that holds the next point of the edge path, and returns that
    /// face. `around` are the points of the edge path before and after the
    /// pivot. `None` if no face around `pivot` holds the next one.
    ///
    /// Of the two ways around, the one on which the edge path makes the
    /// smaller angle at the pivot is taken, counter-clockwise in a tie.
    fn turn_to(
        &mut self,
        topo: &Topology,
        pos: &[Vec3A],
        pivot: VertexId,
        from: FaceId,
        around: [&PathPoint; 2],
    ) -> Option<FaceId> {
        if touches(topo, around[1], from) {
            return Some(from);
        }
        let ccw = fan_to(topo, pos, pivot, from, around, true, &mut self.fan_ccw);
        let cw = fan_to(topo, pos, pivot, from, around, false, &mut self.fan_cw);
        let (fan, reached) = match (ccw, cw) {
            (Some((face, angle)), Some((_, other))) if angle <= other => (&self.fan_ccw, face),
            (_, Some((face, _))) => (&self.fan_cw, face),
            (Some((face, _)), None) => (&self.fan_ccw, face),
            (None, None) => return None,
        };
        self.strip.portals.extend_from_slice(fan);
        Some(reached)
    }

    /// The iteration at the vertices: funnel, flip, again, until no bend can
    /// be shortened or [`MAX_ITERATIONS`] passes have changed the strip.
    /// With `ahead`, passes may also move the strip ahead of the path (see
    /// [`GeodesicSolver::flip_bends`]).
    ///
    /// On return `strip`, `flat`, `corners`, `start` and `end` describe the
    /// final path, ready for [`GeodesicSolver::write_path`].
    fn straighten(
        &mut self,
        topo: &Topology,
        pos: &[Vec3A],
        from: &PathPoint,
        to: &PathPoint,
        ahead: bool,
    ) -> Straightened {
        let mut result = Straightened {
            iterations: 0,
            converged: true,
            moved_ahead: false,
            first_mm: 0.0,
            last_mm: 0.0,
        };
        loop {
            if !self.shortest_in_strip(topo, pos, from, to) {
                // Both points on one face: nothing is shorter than that.
                result.last_mm = 0.0;
                return result;
            }
            result.last_mm = self.taut_length();
            if result.iterations == 0 {
                result.first_mm = result.last_mm;
            }
            if self.corners.is_empty() {
                return result;
            }
            if result.iterations >= MAX_ITERATIONS {
                result.converged = false;
                return result;
            }
            if !self.flip_bends(topo, pos, ahead, &mut result.moved_ahead) {
                return result;
            }
            result.iterations += 1;
        }
    }

    /// Length of the path found by the last funnel: start, bends, end.
    fn taut_length(&self) -> f64 {
        let mut length = 0.0;
        let mut previous = self.start;
        for corner in &self.corners {
            let at = corner.position(&self.flat);
            length += previous.distance(at);
            previous = at;
        }
        length + previous.distance(self.end)
    }

    /// Cleans the strip (U-turns, portals through the end points), unfolds
    /// it and runs the funnel. False if nothing is left of the strip: the two
    /// points are then on one face.
    fn shortest_in_strip(
        &mut self,
        topo: &Topology,
        pos: &[Vec3A],
        from: &PathPoint,
        to: &PathPoint,
    ) -> bool {
        self.strip.cancel_u_turns(topo);
        self.strip.trim(topo, from, to);
        self.corners.clear();
        let Some(&last) = self.strip.portals.last() else {
            return false;
        };
        self.flat.unfold(topo, pos, &self.strip);
        let faces = self.flat.tri.len();
        self.start = locate(topo, &self.flat.tri[0], self.strip.start_face, from);
        let end_face = across(topo, last).face();
        self.end = locate(topo, &self.flat.tri[faces - 1], end_face, to);
        self.funnel
            .run(self.start, self.end, &self.flat, &mut self.corners);
        true
    }

    /// One pass of flips. Returns whether the strip changed; if not, no bend
    /// can be shortened and the path is a geodesic.
    ///
    /// **Bends.** Every bend whose other side is narrower than π moves the
    /// strip to that side ([`other_way_around`]).
    ///
    /// **Moving ahead of the path.** Flipping only the bends is correct but
    /// slow when the edge path is far from the geodesic, and it can be a
    /// quarter of its length away: edge paths follow the directions of the
    /// mesh, not the straight line. The taut path touches the strip's
    /// boundary in few places, each pass moves the strip by one ring of faces
    /// only there, and the path has to peel off the rest of the boundary
    /// pass after pass. So, in a pass in which every bend flips, the
    /// boundary vertices that are not bends are moved too, if they are on the
    /// wrong side of the straight line from start to end in the unfolded
    /// strip: left-hand vertices on its right, right-hand vertices on its
    /// left. On a flat surface that line is the geodesic and those are
    /// exactly the vertices the strip has to cross; the whole boundary then
    /// advances by one ring per pass. On a curved surface the line is only a
    /// prediction, and a vertex crossed by mistake becomes a bend on the
    /// other side later and flips back by the rule of the bends.
    ///
    /// Such a move is a guess, not a shortening, so it is made at most once
    /// per vertex and query: after that only the bends drive the iteration,
    /// each of their flips shortens the path, and the iteration ends. Moves
    /// around interior vertices never change which way the path goes around
    /// a handle or a hole. And if the geodesic reached with these moves is
    /// longer than the path the first funnel found, `shortest_path` discards
    /// it and repeats the iteration without them (`ahead` false): the result
    /// is never longer than the edge path.
    ///
    /// **Joining the pieces.** Runs of portals that do not overlap flip
    /// independently (two vertices on opposite sides can share a portal:
    /// the second then waits for the next pass). Each flip replaces its run
    /// with the portals around the vertex the other way, between the same
    /// two faces of the *old* strip, so the pieces still join. Where two
    /// neighbouring vertices of one side both flip, the face between them is
    /// entered and left through the same edge: `Strip::cancel_u_turns`
    /// removes it afterwards, and what remains is the strip on the far side
    /// of both.
    fn flip_bends(
        &mut self,
        topo: &Topology,
        pos: &[Vec3A],
        ahead: bool,
        moved_ahead: &mut bool,
    ) -> bool {
        let Some(all) = self.judge_bends(topo, pos) else {
            return false;
        };
        *moved_ahead |= self.rebuild_strip(topo, pos, ahead && all);
        true
    }

    /// Decides for every bend whether it flips, leaving the answers in
    /// `verdicts`, the portals of the flips in `spokes` and the index of
    /// each bend at the portal that starts its run. `None` if no bend flips,
    /// otherwise whether all of them do.
    fn judge_bends(&mut self, topo: &Topology, pos: &[Vec3A]) -> Option<bool> {
        let portals = &self.strip.portals;
        let flat = &self.flat;
        self.verdicts.clear();
        self.spokes.clear();
        self.bend_of_left.clear();
        self.bend_of_left.resize(portals.len(), NO_BEND);
        self.bend_of_right.clear();
        self.bend_of_right.resize(portals.len(), NO_BEND);
        let mut any = false;
        let mut all = true;
        let mut before = self.start;
        for (i, &corner) in self.corners.iter().enumerate() {
            let after = self
                .corners
                .get(i + 1)
                .map_or(self.end, |c| c.position(flat));
            let run = Run {
                first: corner.first as usize,
                last: flat.last_of(corner.first, corner.left),
                left: corner.left,
            };
            let from = self.spokes.len();
            let path = Some((before, after));
            let flips = other_way_around(topo, pos, portals, flat, run, path, &mut self.spokes);
            if !flips {
                self.spokes.truncate(from);
            }
            any |= flips;
            all &= flips;
            self.verdicts.push(Verdict {
                last: run.last,
                flips,
                spokes: (index_u32(from), index_u32(self.spokes.len())),
            });
            let bend_of = if corner.left {
                &mut self.bend_of_left
            } else {
                &mut self.bend_of_right
            };
            bend_of[run.first] = index_u32(i);
            before = corner.position(flat);
        }
        any.then_some(all)
    }

    /// Writes the next strip: the current one with the runs of the bends
    /// that flip replaced and, if `ahead`, with the boundary vertices that
    /// are between the path and the straight line moved to the other side.
    /// Returns whether any of the latter was moved.
    fn rebuild_strip(&mut self, topo: &Topology, pos: &[Vec3A], ahead: bool) -> bool {
        let portals = &self.strip.portals;
        let flat = &self.flat;
        let next = &mut self.next_portals;
        next.clear();
        let mut moved = false;
        // Old portals before this index are already in `next`, as they were
        // or replaced.
        let mut copied = 0;
        // The vertices of the boundary in the order of their runs.
        for first in 0..portals.len() {
            for left in [true, false] {
                let (run_first, bend_of, at) = if left {
                    (&flat.left_first, &self.bend_of_left, flat.left[first])
                } else {
                    (&flat.right_first, &self.bend_of_right, flat.right[first])
                };
                // Not the start of a run, or a run that overlaps one already
                // replaced.
                if run_first[first] as usize != first || first < copied {
                    continue;
                }
                let bend = bend_of[first];
                if bend != NO_BEND {
                    let verdict = self.verdicts[bend as usize];
                    if verdict.flips {
                        next.extend_from_slice(&portals[copied..first]);
                        let (from, to) = verdict.spokes;
                        next.extend_from_slice(&self.spokes[from as usize..to as usize]);
                        copied = verdict.last + 1;
                    }
                    continue;
                }
                if !ahead {
                    continue;
                }
                // Not a bend: is it between the path and the straight line?
                let side = orient2d(self.start, self.end, at);
                let in_the_way = if left { side < 0.0 } else { side > 0.0 };
                if !in_the_way {
                    continue;
                }
                let h = portals[first];
                let vertex = if left { topo.dest(h) } else { topo.origin(h) };
                if self.moved_ahead[vertex.index()] == self.query {
                    continue;
                }
                let run = Run {
                    first,
                    last: flat.last_of(run_first[first], left),
                    left,
                };
                let mark = next.len();
                next.extend_from_slice(&portals[copied..first]);
                if other_way_around(topo, pos, portals, flat, run, None, next) {
                    copied = run.last + 1;
                    self.moved_ahead[vertex.index()] = self.query;
                    moved = true;
                } else {
                    next.truncate(mark);
                }
            }
        }
        next.extend_from_slice(&portals[copied..]);
        std::mem::swap(&mut self.strip.portals, &mut self.next_portals);
        moved
    }

    /// Writes the path found by the last funnel into `out`.
    ///
    /// The path is the polyline `from`, bends, `to` in the unfolded strip.
    /// Each straight stretch crosses the portals between the run of the bend
    /// it starts from and the run of the bend it ends at, and gives one
    /// point on each: the crossing, at the parameter where the segment meets
    /// the portal, or the vertex when that is within [`CROSSING_SNAP`] of an
    /// end.
    ///
    /// **Why the result is valid.** Call `f(i)` the face of the strip before
    /// portal `i`; portal `i` is an edge of `f(i)` and of `f(i + 1)`.
    /// - A crossing of portal `i` follows a crossing of portal `i - 1`: both
    ///   are on `f(i)`.
    /// - A vertex `v` of the strip's boundary is an end of a run of portals
    ///   `[a, b]` and a corner of the faces `f(a)..=f(b + 1)`. When a
    ///   crossing becomes `v`, the crossings already written on portals of
    ///   that run are removed and the rest of the run is skipped, so the
    ///   path does not zig-zag across the spokes of `v` within a hair of it.
    ///   What is left before `v` is on portal `a - 1`, an edge of `f(a)`, or
    ///   is an end or vertex written while inside the run, on some
    ///   `f(a)..=f(b + 1)`; what comes after is on portal `b + 1`, an edge
    ///   of `f(b + 1)`. The same holds for a bend, whose run no stretch
    ///   crosses.
    /// - Points are compared before being written, so no two neighbours are
    ///   equal.
    fn write_path(
        &mut self,
        topo: &Topology,
        from: &PathPoint,
        to: &PathPoint,
        out: &mut SurfacePath,
    ) {
        out.points.clear();
        self.crossing_of.clear();
        push(out, &mut self.crossing_of, *from, ANCHOR);
        let portals = self.strip.portals.len();
        if portals > 0 {
            let mut start = self.start;
            let mut next_portal = 0;
            for i in 0..=self.corners.len() {
                let corner = self.corners.get(i).copied();
                let (end, until) = corner.map_or((self.end, portals), |c| {
                    (c.position(&self.flat), c.first as usize)
                });
                self.write_crossings(topo, start, end, next_portal..until, out);
                if let Some(corner) = corner {
                    let h = self.strip.portals[corner.first as usize];
                    let vertex = if corner.left {
                        topo.dest(h)
                    } else {
                        topo.origin(h)
                    };
                    push(
                        out,
                        &mut self.crossing_of,
                        PathPoint::Vertex(vertex),
                        ANCHOR,
                    );
                    next_portal = self.flat.last_of(corner.first, corner.left) + 1;
                    start = end;
                }
            }
        }
        push(out, &mut self.crossing_of, *to, ANCHOR);
    }

    /// Writes the points where the unfolded segment `start -> end` crosses
    /// the portals in `range`.
    fn write_crossings(
        &mut self,
        topo: &Topology,
        start: DVec2,
        end: DVec2,
        range: std::ops::Range<usize>,
        out: &mut SurfacePath,
    ) {
        let direction = end - start;
        let mut i = range.start;
        while i < range.end {
            let h = self.strip.portals[i];
            // The portal runs from its right end (parameter 0) to its left
            // end. Geometry that is not finite goes to the right end.
            let s = portal_crossing(start, direction, self.flat.right[i], self.flat.left[i])
                .unwrap_or(0.0);
            if s < CROSSING_SNAP {
                let run = self.flat.right_first[i];
                snap(out, &mut self.crossing_of, topo.origin(h), run);
                i = self.flat.last_of(run, false) + 1;
            } else if s > 1.0 - CROSSING_SNAP {
                let run = self.flat.left_first[i];
                snap(out, &mut self.crossing_of, topo.dest(h), run);
                i = self.flat.last_of(run, true) + 1;
            } else {
                let edge = topo.edge(h);
                // The parameter of a path point follows the half-edge that
                // names the edge.
                let t = if edge.halfedge() == h { s } else { 1.0 - s };
                push(
                    out,
                    &mut self.crossing_of,
                    PathPoint::Edge { edge, t },
                    index_u32(i),
                );
                i += 1;
            }
        }
    }

    /// Total capacity of the scratch buffers, for the test that nothing grows.
    #[cfg(test)]
    pub(crate) fn scratch_capacity(&self) -> usize {
        self.search.capacities().iter().sum::<usize>()
            + self.vertex_path.capacity()
            + self.strip.portals.capacity()
            + self.next_portals.capacity()
            + self.fan_ccw.capacity()
            + self.fan_cw.capacity()
            + self.flat.tri.capacity()
            + self.flat.left.capacity()
            + self.flat.right.capacity()
            + self.flat.left_first.capacity()
            + self.flat.right_first.capacity()
            + self.funnel.capacity()
            + self.corners.capacity()
            + self.verdicts.capacity()
            + self.spokes.capacity()
            + self.bend_of_left.capacity()
            + self.bend_of_right.capacity()
            + self.moved_ahead.capacity()
            + self.crossing_of.capacity()
    }
}

/// The result for the path now in `out`.
fn done(
    topo: &Topology,
    pos: &[Vec3A],
    out: &SurfacePath,
    iterations: u32,
    converged: bool,
) -> GeodesicInfo {
    let length_mm = out.length(topo, pos);
    GeodesicInfo {
        length_mm,
        iterations,
        straight: converged && length_mm.is_finite(),
    }
}

/// The vertices of the element `point` lies on (one for a vertex, two for an
/// edge, three for a face), each with its straight distance from the point,
/// which is at `at`. Returns the array and how many entries are used.
fn element_vertices(
    topo: &Topology,
    pos: &[Vec3A],
    point: &PathPoint,
    at: Vec3A,
) -> ([(u32, f32); 3], usize) {
    let entry = |v: VertexId| (v.0, at.distance(pos[v.index()]));
    let unused = (u32::MAX, f32::INFINITY);
    match *point {
        PathPoint::Vertex(v) => ([(v.0, 0.0), unused, unused], 1),
        PathPoint::Edge { edge, .. } => {
            let [a, b] = topo.edge_vertices(edge);
            ([entry(a), entry(b), unused], 2)
        }
        PathPoint::Face(p) => (topo.face_vertices(p.face).map(entry), 3),
    }
}

/// Walks around `pivot` from `from`, in one direction, to the first face that
/// holds `around[1]`, writing the portals crossed into `fan`. Returns that
/// face and the angle that the edge path (`around[0]`, pivot, `around[1]`)
/// makes at the pivot on the side walked. `None` if the walk meets the
/// boundary of the surface, or comes back to `from`, first.
///
/// The angle is the sum of: the angle in the first face between the
/// direction of `around[0]` and the first portal; the angles of the faces in
/// between; the angle in the last face between the last portal and the
/// direction of `around[1]`.
fn fan_to(
    topo: &Topology,
    pos: &[Vec3A],
    pivot: VertexId,
    from: FaceId,
    around: [&PathPoint; 2],
    counter_clockwise: bool,
    fan: &mut Vec<HalfEdgeId>,
) -> Option<(FaceId, f64)> {
    fan.clear();
    let centre = pos[pivot.index()].as_dvec3();
    // Direction of the portal as seen from the pivot: it has the pivot at
    // one end.
    let spoke = |portal: HalfEdgeId| {
        let end = if counter_clockwise {
            topo.origin(portal)
        } else {
            topo.dest(portal)
        };
        pos[end.index()].as_dvec3() - centre
    };
    let mut face = from;
    let mut angle = 0.0;
    loop {
        let (portal, next) = turn(topo, pivot, face, counter_clockwise)?;
        if face == from {
            angle = angle_3d(around[0].position_f64(topo, pos) - centre, spoke(portal));
        }
        fan.push(portal);
        if touches(topo, around[1], next) {
            angle += angle_3d(spoke(portal), around[1].position_f64(topo, pos) - centre);
            return Some((next, angle));
        }
        if next == from {
            return None;
        }
        angle += corner_angle(topo, pos, next, pivot);
        face = next;
    }
}

/// One step around `pivot` from `face`: the portal crossed and the face
/// reached. `None` at the boundary of the surface, or if `pivot` is not a
/// vertex of `face`.
///
/// In `face`, one half-edge leaves `pivot` and one arrives. Crossing the one
/// that arrives turns counter-clockwise (seen from outside) and keeps `pivot`
/// on the left of the strip; crossing the one that leaves turns clockwise
/// and keeps it on the right.
#[inline]
fn turn(
    topo: &Topology,
    pivot: VertexId,
    face: FaceId,
    counter_clockwise: bool,
) -> Option<(HalfEdgeId, FaceId)> {
    let leaving = topo.halfedge(face, topo.corner_of(face, pivot)?);
    let portal = if counter_clockwise {
        leaving.prev()
    } else {
        leaving
    };
    Some((portal, topo.twin(portal)?.face()))
}

/// Appends to `out` the portals that take the strip around a vertex of its
/// boundary the other way: from the face before the first portal of the
/// vertex's run to the face after the last. Returns whether the strip is to
/// be moved; if not, what was appended is to be discarded.
///
/// With `path` (the points of the path before and after the vertex, which is
/// then a bend) the move is made only if the path is shorter on the other
/// side: if the angle `β` it leaves there is less than π. Without, it is
/// made whenever the vertex has another side.
///
/// **The angle on the other side** is summed while walking there:
/// - in the first face, the angle between the direction the path arrives
///   from and the edge the walk leaves by;
/// - the whole angle of every face in between;
/// - in the last face, the angle between the edge the walk enters by and the
///   direction the path leaves in.
///
/// The two partial angles are measured in the unfolded strip, where the path
/// is drawn; the path arrives inside the first face and leaves inside the
/// last, so both are plain angles between two directions of one triangle.
/// The walk stops as soon as the sum reaches π: the bend stays.
///
/// The comparison leaves [`ANGLE_EPS`] of room, far above the rounding of
/// the unfolding (about 1e-13): a path that passes through a vertex of a
/// flat region without bending is not flipped back and forth by noise.
fn other_way_around(
    topo: &Topology,
    pos: &[Vec3A],
    portals: &[HalfEdgeId],
    flat: &Unfolded,
    run: Run,
    path: Option<(DVec2, DVec2)>,
    out: &mut Vec<HalfEdgeId>,
) -> bool {
    let first_portal = portals[run.first];
    let vertex = if run.left {
        topo.dest(first_portal)
    } else {
        topo.origin(first_portal)
    };
    // On the boundary there is no other side.
    if topo.is_boundary_vertex(vertex) {
        return false;
    }
    // The strip goes all the way around the vertex at least once: the run
    // crosses `n` spokes of a vertex that has `faces` of them, and around an
    // interior vertex the spokes repeat with period `faces`. The full turns
    // are removed, keeping the first `n mod faces` portals of the run, which
    // reach the same last face on the same side. A full turn around a vertex
    // encloses nothing (the vertex is a point of the surface, not a hole), so
    // this keeps the class of the path; and the path through the vertex lies
    // in the closure of the shorter strip, so the length does not grow.
    //
    // It must come before the walk the other way: with a full turn in the
    // run, the angle on the strip's side is the angle the path really leaves
    // on that side plus the whole cone angle, and the walk would compare the
    // wrong side with π (found by `torus_paths_are_sound`, seed
    // 10677841705740360883: a strip from a start beside the vertex that
    // wrapped once around it plus one face, and a path left bending there
    // with 2.78 rad on its own side).
    let crossed = run.last + 1 - run.first;
    let faces = topo.outgoing(vertex).count();
    if crossed >= faces {
        out.extend_from_slice(&portals[run.first..run.first + crossed % faces]);
        return true;
    }
    let first_face = first_portal.face();
    let last_face = across(topo, portals[run.last]).face();
    // The strip keeps a vertex on its left by turning counter-clockwise.
    let counter_clockwise = !run.left;
    let limit = PI - ANGLE_EPS;

    let mut angle = 0.0;
    if let Some((before, _)) = path {
        let Some(corner) = topo.corner_of(first_face, vertex) else {
            return false;
        };
        let corner = usize::from(corner);
        let tri = &flat.tri[run.first];
        // The other end of the edge the walk leaves the first face by.
        let spoke = if counter_clockwise {
            tri[(corner + 2) % 3]
        } else {
            tri[(corner + 1) % 3]
        };
        angle = angle_2d(before - tri[corner], spoke - tri[corner]);
    }

    let mut face = first_face;
    loop {
        // False also for NaN.
        let narrow = angle < limit;
        if !narrow {
            return false;
        }
        let Some((portal, next)) = turn(topo, vertex, face, counter_clockwise) else {
            return false;
        };
        out.push(portal);
        if next == last_face {
            break;
        }
        if next == first_face {
            // Went around without meeting the last face: not a fan.
            return false;
        }
        if path.is_some() {
            angle += corner_angle(topo, pos, next, vertex);
        }
        face = next;
    }

    let Some((_, after)) = path else {
        return true;
    };
    let Some(corner) = topo.corner_of(last_face, vertex) else {
        return false;
    };
    let corner = usize::from(corner);
    let tri = &flat.tri[run.last + 1];
    // The other end of the edge the walk entered the last face by.
    let spoke = if counter_clockwise {
        tri[(corner + 1) % 3]
    } else {
        tri[(corner + 2) % 3]
    };
    angle += angle_2d(spoke - tri[corner], after - tri[corner]);
    angle < limit
}

/// Appends `point` to the path unless it repeats the last one. `crossing` is
/// the portal it crosses, or [`ANCHOR`].
fn push(out: &mut SurfacePath, crossing_of: &mut Vec<u32>, point: PathPoint, crossing: u32) {
    if out.points.last() != Some(&point) {
        out.points.push(point);
        crossing_of.push(crossing);
    }
}

/// Writes the vertex whose run of portals starts at `run` in place of a
/// crossing: removes the crossings already written on that run, then appends
/// the vertex.
fn snap(out: &mut SurfacePath, crossing_of: &mut Vec<u32>, vertex: VertexId, run: u32) {
    while let Some(&crossing) = crossing_of.last() {
        if crossing == ANCHOR || crossing < run {
            break;
        }
        crossing_of.pop();
        out.points.pop();
    }
    push(out, crossing_of, PathPoint::Vertex(vertex), ANCHOR);
}

#[cfg(test)]
mod tests {
    use super::*;
    use mou_mesh::shapes;

    /// Deterministic points spread over the faces of a mesh.
    fn point(topo: &Topology, i: u32) -> SurfacePoint {
        let face = FaceId(i.wrapping_mul(2_654_435_761) % topo.face_count());
        let u = f32::from(u8::try_from(i % 7).unwrap()) / 10.0 + 0.05;
        let v = f32::from(u8::try_from(i % 3).unwrap()) / 10.0 + 0.05;
        SurfacePoint::new(face, [u, v]).unwrap()
    }

    /// `new` sizes the scratch for the mesh: a thousand paths on the sphere
    /// that stands in for the body, long ones included, grow nothing.
    #[test]
    fn the_scratch_does_not_grow_on_the_body_sized_sphere() {
        let shape = shapes::icosphere(shapes::ICOSPHERE_BODY_SUBDIV);
        let (topo, pos) = (&shape.topology, &shape.positions);
        let mut solver = GeodesicSolver::new(topo);
        let capacity = solver.scratch_capacity();
        let mut out = SurfacePath::new();
        let mut longest = 0.0_f64;
        let mut passes = 0;
        for i in 0..1000 {
            let info = solver
                .shortest_path(topo, pos, point(topo, i), point(topo, i + 5000), &mut out)
                .unwrap();
            assert!(info.straight);
            longest = longest.max(info.length_mm);
            passes = passes.max(info.iterations);
        }
        assert!(
            longest > 1000.0,
            "no long path among the samples: {longest}"
        );
        assert!(passes < MAX_ITERATIONS / 4, "{passes} passes");
        assert_eq!(solver.scratch_capacity(), capacity);
    }

    /// Moving the strip ahead of the path changes how many passes it takes,
    /// not where it ends: with the bends alone the same geodesics come out,
    /// in several times as many passes.
    ///
    /// "The same" up to the side of a vertex: every vertex of the faceted
    /// sphere is a slight cone, and a path that passes within a millimetre
    /// of one can be straight on either side of it, with lengths a few
    /// micrometres apart.
    #[test]
    fn moving_ahead_only_saves_passes() {
        let shape = shapes::icosphere(16);
        let (topo, pos) = (&shape.topology, &shape.positions);
        let mut solver = GeodesicSolver::new(topo);
        let (mut fast, mut slow) = (SurfacePath::new(), SurfacePath::new());
        let (mut fast_passes, mut slow_passes) = (0, 0);
        let half_turn = std::f64::consts::PI * f64::from(shapes::ICOSPHERE_RADIUS_MM);
        for i in 0..300 {
            let ends = [point(topo, i), point(topo, i + 700)];
            let with = solver.solve(topo, pos, ends, &mut fast, true).unwrap();
            let without = solver.solve(topo, pos, ends, &mut slow, false).unwrap();
            assert!(with.straight && without.straight);
            assert_eq!(slow.validate(topo), Ok(()));
            assert_eq!(crate::check_straight(topo, pos, &slow, 1e-6), Ok(()));
            // Near the antipode there are several geodesics of almost the
            // same length, and the two ways may stop at different ones.
            if without.length_mm < 0.8 * half_turn {
                assert!(
                    (with.length_mm - without.length_mm).abs() < 0.05,
                    "{with:?} against {without:?}"
                );
            }
            fast_passes += with.iterations;
            slow_passes += without.iterations;
        }
        assert!(
            2 * fast_passes < slow_passes,
            "{fast_passes} against {slow_passes}"
        );
    }

    #[test]
    fn a_solver_refuses_another_mesh() {
        let small = shapes::icosphere(2);
        let large = shapes::icosphere(3);
        let mut solver = GeodesicSolver::new(&small.topology);
        let mut out = SurfacePath::new();
        let (a, b) = (point(&large.topology, 1), point(&large.topology, 2));
        assert_eq!(
            solver.shortest_path(&large.topology, &large.positions, a, b, &mut out),
            Err(GeodesicError::MeshMismatch)
        );
        // Too few positions.
        let (a, b) = (point(&small.topology, 1), point(&small.topology, 2));
        assert_eq!(
            solver.shortest_path(&small.topology, &small.positions[..5], a, b, &mut out),
            Err(GeodesicError::MeshMismatch)
        );
        assert_eq!(out.points, []);
    }
}
