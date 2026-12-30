//! Paths on the surface: polylines whose every segment lies in one face.
//!
//! A [`SurfacePath`] is what geodesics, splines and reference lines all produce
//! and what the cut of M2 will consume (decision D16). Its points say where
//! they are in the terms the cut needs: *this vertex*, *this edge at this
//! parameter*, or *inside this face*. A point on an edge belongs to the edge,
//! not to one of the two faces beside it, so both pieces a curve separates see
//! the same crossing; the parameter is `f64` because the cut compares crossings
//! on the same edge.
//!
//! The path is purely topological: it stays on the body when the positions
//! change, and its geometry is re-evaluated from the new positions.

use crate::ids::{EdgeId, FaceId, HalfEdgeId, VertexId};
use crate::surface_point::{Local, SurfacePoint};
use crate::topology::Topology;
use glam::{DVec3, Vec3A};

/// A point of a [`SurfacePath`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PathPoint {
    Vertex(VertexId),
    /// Strictly inside an edge: `t` in (0, 1), from the origin to the
    /// destination of the half-edge that names the edge
    /// ([`Topology::edge_vertices`]).
    Edge {
        edge: EdgeId,
        t: f64,
    },
    /// Strictly inside a face, in canonical form.
    Face(SurfacePoint),
}

/// Why a [`SurfacePath`] is not valid. `index` is the position of the offending
/// point in `points`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum PathError {
    #[error("point {index} names a vertex, edge or face that is not in the topology")]
    OutOfRange { index: usize },
    /// The edge id is the larger of the two twin half-edges.
    #[error("point {index} names its edge by the wrong half-edge")]
    NonCanonicalEdge { index: usize },
    /// Not finite, or not strictly between 0 and 1: an end of an edge is a
    /// `Vertex` point.
    #[error("point {index} has an edge parameter outside (0, 1)")]
    EdgeParameter { index: usize },
    /// The surface point is on the boundary of its face (it should be a
    /// `Vertex` or an `Edge` point), outside it, or not canonical.
    #[error("point {index} is not a canonical point strictly inside its face")]
    NotInsideFace { index: usize },
    #[error("a closed path needs at least three points")]
    ClosedTooShort,
    /// Point `index` is equal to the one before it (for index 0 of a closed
    /// path, to the last one).
    #[error("point {index} repeats the previous one")]
    DuplicatePoint { index: usize },
    /// The segment from point `index` to the next one (the first, after the
    /// last point of a closed path) does not lie in a face.
    #[error("point {index} and the next one do not share a face")]
    NoCommonFace { index: usize },
}

/// A polyline on the surface.
///
/// **Invariant** (checked by [`SurfacePath::validate`]): two consecutive points
/// lie on a common face, so every segment is a straight segment inside one
/// face (possibly along one of its edges).
///
/// If `closed`, a last segment joins the last point to the first; the first
/// point is *not* repeated at the end. An open path may have any number of
/// points: none, or one (a path between coincident ends).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SurfacePath {
    pub points: Vec<PathPoint>,
    pub closed: bool,
}

/// What is wrong with a single point; becomes a [`PathError`] with its index.
enum PointDefect {
    OutOfRange,
    NonCanonicalEdge,
    EdgeParameter,
    NotInsideFace,
}

impl PathPoint {
    /// The path point for the surface point `p`: `Vertex` or `Edge` if `p` is
    /// within `BARY_SNAP` of one, `Face` with the canonical form of `p` otherwise.
    ///
    /// Total: if `p` is not a point of `topo` ([`SurfacePoint::is_on`]) the
    /// result is `Face(p)`, which no path validates.
    pub fn from_surface_point(topo: &Topology, p: SurfacePoint) -> Self {
        if !p.is_on(topo) {
            return Self::Face(p);
        }
        match p.local() {
            Local::Corner(corner) => Self::Vertex(topo.face_vertices(p.face)[usize::from(corner)]),
            Local::Side { corner, s } => {
                let h = topo.halfedge(p.face, corner);
                let edge = topo.edge(h);
                let s = f64::from(s);
                let t = if edge.halfedge() == h { s } else { 1.0 - s };
                Self::Edge { edge, t }
            }
            Local::Interior => Self::Face(p.canonical()),
        }
    }

    /// The same point as a surface point of `face`; `None` if the point is not
    /// on that face (or names something that is not in `topo`).
    ///
    /// The result is canonical: an edge point closer than `BARY_SNAP` to an end
    /// of its edge comes back on the vertex.
    pub fn on_face(&self, topo: &Topology, face: FaceId) -> Option<SurfacePoint> {
        if face.0 >= topo.face_count() || !self.ids_in_range(topo) {
            return None;
        }
        match *self {
            Self::Vertex(v) => {
                let corner = topo.corner_of(face, v)?;
                Some(SurfacePoint::on_halfedge(topo.halfedge(face, corner), 0.0))
            }
            Self::Edge { edge, t } => {
                let h = edge.halfedge();
                let (h, s) = if h.face() == face {
                    (h, t)
                } else {
                    let twin = topo.twin(h).filter(|twin| twin.face() == face)?;
                    (twin, 1.0 - t)
                };
                // Rounding to the precision of a surface point.
                #[allow(clippy::cast_possible_truncation)]
                let s = s as f32;
                Some(SurfacePoint::on_halfedge(h, s))
            }
            Self::Face(p) => (p.face == face).then(|| p.canonical()),
        }
    }

    /// A face both points lie on: the one a segment between them runs in.
    /// When there are two (both points on the same edge) the one with the
    /// smaller id; the answer does not depend on the order of the arguments.
    ///
    /// `None` if there is none, or if a point names something not in `topo`.
    /// `O(1)` unless both points are vertices, then linear in the valence.
    pub fn common_face(topo: &Topology, a: &Self, b: &Self) -> Option<FaceId> {
        if !a.ids_in_range(topo) || !b.ids_in_range(topo) {
            return None;
        }
        // List the faces of the point that has fewer and test the other.
        let (few, other) = if matches!(a, Self::Vertex(_)) {
            (b, a)
        } else {
            (a, b)
        };
        match *few {
            Self::Face(p) => other.touches(topo, p.face).then_some(p.face),
            Self::Edge { edge, .. } => {
                let h = edge.halfedge();
                [Some(h.face()), topo.twin(h).map(HalfEdgeId::face)]
                    .into_iter()
                    .flatten()
                    .filter(|&f| other.touches(topo, f))
                    .min()
            }
            Self::Vertex(v) => topo
                .outgoing(v)
                .map(HalfEdgeId::face)
                .filter(|&f| other.touches(topo, f))
                .min(),
        }
    }

    /// The same point as a surface point of one face it lies on: its own face, the face of
    /// the half-edge that names its edge, or the face of the first outgoing half-edge of its
    /// vertex. `None` if it names something not in `topo`.
    ///
    /// The choice of face is fixed, so the result is the same bits every time: what an
    /// anchor of a document saved from a path point holds.
    pub fn to_surface_point(&self, topo: &Topology) -> Option<SurfacePoint> {
        let face = match *self {
            Self::Face(p) => p.face,
            Self::Edge { edge, .. } => edge.halfedge().face(),
            Self::Vertex(v) => {
                if v.0 >= topo.vertex_count() {
                    return None;
                }
                topo.outgoing(v).next()?.face()
            }
        };
        if face.0 >= topo.face_count() {
            return None;
        }
        self.on_face(topo, face)
    }

    /// The point at `along` (0 to 1) of the straight segment from `from` to `to`, two
    /// consecutive points of a path, on the face they share
    /// ([`PathPoint::common_face`]); `from` itself ([`PathPoint::to_surface_point`]) for
    /// `along == 0`. `None` if they share no face.
    ///
    /// Barycentric coordinates are affine on a face, so the point at `along` of the segment
    /// is the same lerp of the coordinates of its ends. Rounding may take a coordinate a
    /// hair below 0 or their sum above 1: they are clamped back into the triangle.
    pub fn lerp(topo: &Topology, from: &Self, to: &Self, along: f32) -> Option<SurfacePoint> {
        if along == 0.0 {
            return from.to_surface_point(topo);
        }
        let face = Self::common_face(topo, from, to)?;
        let (start, end) = (from.on_face(topo, face)?, to.on_face(topo, face)?);
        let lerp = |k: usize| (start.uv[k] + (end.uv[k] - start.uv[k]) * along).max(0.0);
        let (mut u, mut v) = (lerp(0), lerp(1));
        if u + v > 1.0 {
            let sum = u + v;
            u /= sum;
            v /= sum;
        }
        SurfacePoint::new(face, [u, v])
    }

    /// Position on the mesh with vertex positions `pos`, computed in `f64`
    /// from the `f32` positions. NaN if the point names something that is not
    /// in `topo` or `pos` is too short; never panics.
    ///
    /// An edge point is evaluated along its edge, so it does not depend on
    /// which face one looks at it from.
    #[inline]
    pub fn position_f64(&self, topo: &Topology, pos: &[Vec3A]) -> DVec3 {
        self.try_position(topo, pos).unwrap_or(DVec3::NAN)
    }

    /// [`PathPoint::position_f64`] rounded to `f32`.
    #[inline]
    pub fn position(&self, topo: &Topology, pos: &[Vec3A]) -> Vec3A {
        self.position_f64(topo, pos).as_vec3a()
    }

    #[inline]
    fn try_position(&self, topo: &Topology, pos: &[Vec3A]) -> Option<DVec3> {
        match *self {
            Self::Vertex(v) => Some(pos.get(v.index())?.as_dvec3()),
            Self::Edge { edge, t } => {
                let indices = topo.indices();
                let h = edge.halfedge();
                let a = pos.get(*indices.get(h.index())? as usize)?.as_dvec3();
                let b = pos
                    .get(*indices.get(h.next().index())? as usize)?
                    .as_dvec3();
                Some(a + (b - a) * t)
            }
            Self::Face(point) => {
                let [v0, v1, v2] = topo.face_positions(point.face, pos)?;
                let (w1, w2) = (f64::from(point.uv[0]), f64::from(point.uv[1]));
                Some(v0.as_dvec3() * (1.0 - w1 - w2) + v1.as_dvec3() * w1 + v2.as_dvec3() * w2)
            }
        }
    }

    /// Whether the vertex, edge or face named by the point exists in `topo`.
    fn ids_in_range(&self, topo: &Topology) -> bool {
        match *self {
            Self::Vertex(v) => v.0 < topo.vertex_count(),
            Self::Edge { edge, .. } => edge.0 < topo.halfedge_count(),
            Self::Face(p) => p.face.0 < topo.face_count(),
        }
    }

    /// Whether the point lies on `face` (boundary included). Ids must be in range.
    fn touches(&self, topo: &Topology, face: FaceId) -> bool {
        match *self {
            Self::Vertex(v) => topo.corner_of(face, v).is_some(),
            Self::Edge { edge, .. } => {
                let h = edge.halfedge();
                h.face() == face || topo.twin(h).is_some_and(|twin| twin.face() == face)
            }
            Self::Face(p) => p.face == face,
        }
    }

    /// Checks the point on its own, as [`SurfacePath::validate`] requires it.
    fn check(&self, topo: &Topology) -> Result<(), PointDefect> {
        if !self.ids_in_range(topo) {
            return Err(PointDefect::OutOfRange);
        }
        match *self {
            Self::Vertex(_) => Ok(()),
            Self::Edge { edge, t } => {
                if topo.edge(edge.halfedge()) != edge {
                    Err(PointDefect::NonCanonicalEdge)
                } else if t > 0.0 && t < 1.0 {
                    Ok(())
                } else {
                    // Also NaN, for which both comparisons are false.
                    Err(PointDefect::EdgeParameter)
                }
            }
            Self::Face(p) => {
                if p.is_canonical() && p.local() == Local::Interior {
                    Ok(())
                } else {
                    Err(PointDefect::NotInsideFace)
                }
            }
        }
    }
}

impl SurfacePath {
    /// An empty open path.
    pub fn new() -> Self {
        Self::default()
    }

    /// Checks the path against `topo`: every point names an existing element
    /// in its canonical form (edges by their smaller half-edge with `t` in
    /// (0, 1), face points strictly inside), no point repeats the previous
    /// one, and consecutive points share a face. A closed path has at least
    /// three points.
    ///
    /// Never panics, whatever the path holds. Cost: linear in the number of
    /// points (times the valence where two consecutive points are vertices).
    ///
    /// # Errors
    /// The first defect: points are checked one by one first, then the segments
    /// in order.
    pub fn validate(&self, topo: &Topology) -> Result<(), PathError> {
        for (index, point) in self.points.iter().enumerate() {
            point.check(topo).map_err(|defect| match defect {
                PointDefect::OutOfRange => PathError::OutOfRange { index },
                PointDefect::NonCanonicalEdge => PathError::NonCanonicalEdge { index },
                PointDefect::EdgeParameter => PathError::EdgeParameter { index },
                PointDefect::NotInsideFace => PathError::NotInsideFace { index },
            })?;
        }
        let n = self.points.len();
        if self.closed && n < 3 {
            return Err(PathError::ClosedTooShort);
        }
        let segments = if self.closed { n } else { n.saturating_sub(1) };
        for index in 0..segments {
            let next = if index + 1 == n { 0 } else { index + 1 };
            let (a, b) = (&self.points[index], &self.points[next]);
            if a == b {
                return Err(PathError::DuplicatePoint { index: next });
            }
            if PathPoint::common_face(topo, a, b).is_none() {
                return Err(PathError::NoCommonFace { index });
            }
        }
        Ok(())
    }

    /// Checks that the path is simple: it does not pass twice through a
    /// point, does not cross or touch itself and does not fold back onto
    /// itself. A curve that is not simple cannot cut the body (D31), and
    /// [`SurfacePath::validate`] does not look at any of this.
    ///
    /// It is the overlay of the cut ([`mod@crate::cut::overlay`]) applied to this
    /// path alone: the same exact decisions, so a path that passes here is a
    /// curve the cut accepts on its own. Never panics; does not allocate once
    /// `ws` has grown to the size of the path.
    ///
    /// # Errors
    /// [`CurveDefect::Invalid`](crate::cut::CurveDefect::Invalid) if the path
    /// does not validate, otherwise
    /// [`CurveDefect::SelfContact`](crate::cut::CurveDefect::SelfContact) with
    /// the place of the first contact.
    #[cfg(feature = "cut")]
    pub fn check_simple(
        &self,
        topo: &Topology,
        ws: &mut crate::cut::CutWorkspace,
    ) -> Result<(), crate::cut::CurveDefect> {
        crate::cut::overlay::check_simple(self, topo, ws)
    }

    /// Writes the position of every point into `out` (cleared first): one
    /// position per point, also for a closed path, whose closing segment the
    /// caller draws from `closed`.
    ///
    /// Does not allocate once `out` has the capacity. Points that name
    /// something not in `topo` give NaN; nothing panics.
    pub fn positions(&self, topo: &Topology, pos: &[Vec3A], out: &mut Vec<Vec3A>) {
        out.clear();
        out.extend(self.points.iter().map(|p| p.position(topo, pos)));
    }

    /// Length of the polyline in mm, closing segment included, summed in `f64`
    /// from positions evaluated in `f64`. NaN if a point is not in `topo`.
    pub fn length(&self, topo: &Topology, pos: &[Vec3A]) -> f64 {
        let mut points = self.points.iter().map(|p| p.position_f64(topo, pos));
        let Some(first) = points.next() else {
            return 0.0;
        };
        let mut length = 0.0;
        let mut previous = first;
        for p in points {
            length += previous.distance(p);
            previous = p;
        }
        if self.closed {
            length += previous.distance(first);
        }
        length
    }
}
