//! Strips of faces and their unfolding in the plane.
//!
//! **Strip.** A geodesic that does not touch vertices crosses a sequence of
//! edges; the faces between them form a *strip* (a "sleeve" in the literature
//! on shortest paths in polygons): each face is joined to the next across one
//! edge, the *portal*. A strip is stored as its first face and the list of
//! portals, each as the half-edge of the face one leaves.
//!
//! **Unfolding.** A strip can be laid flat without stretching: the first face
//! is drawn in the plane with its true shape, and every other face is rotated
//! about its portal until it lies in the plane of the one before (Mitchell,
//! Mount, Papadimitriou, "The discrete geodesic problem", 1987, section 2).
//! Lengths and angles measured across the strip in the plane are the lengths
//! and angles on the surface, so a path inside the strip is a geodesic exactly
//! when its unfolding is a straight segment. The flat strip may overlap itself
//! when the surface is curved; nothing here needs it to be simple.
//!
//! Faces keep their orientation (counter-clockwise in the plane), so walking
//! along the strip the *left* end of a portal is the destination of its
//! half-edge and the *right* end is its origin.
//!
//! Positions are `f32`, the unfolding is `f64` (decision D15). Each face adds
//! a few ulps to the coordinates of the next: over a strip of a thousand faces
//! that is about 1e-13 of its length.

use glam::{DVec2, DVec3, Vec3A};
use mou_math::tol::LEN_EPS_MM;
use mou_mesh::{FaceId, HalfEdgeId, PathPoint, Topology, VertexId};

/// A sequence of faces, each joined to the next across an edge.
#[derive(Debug, Clone)]
pub(crate) struct Strip {
    /// The face the strip starts in.
    pub start_face: FaceId,
    /// `portals[i]` is the half-edge of face `i` of the strip across which
    /// face `i + 1` lies. Every portal has a twin.
    pub portals: Vec<HalfEdgeId>,
}

/// The half-edge on the other side of a portal.
///
/// Portals are only ever built from half-edges that have a twin; falling back
/// to the half-edge itself keeps the function total without a panic path.
#[inline]
pub(crate) fn across(topo: &Topology, portal: HalfEdgeId) -> HalfEdgeId {
    let twin = topo.twin(portal);
    debug_assert!(twin.is_some(), "a portal on the boundary");
    twin.unwrap_or(portal)
}

/// Whether the point lies on `face`, boundary included.
#[inline]
pub(crate) fn touches(topo: &Topology, point: &PathPoint, face: FaceId) -> bool {
    match *point {
        PathPoint::Vertex(v) => topo.corner_of(face, v).is_some(),
        PathPoint::Edge { edge, .. } => {
            let h = edge.halfedge();
            h.face() == face || topo.twin(h).is_some_and(|twin| twin.face() == face)
        }
        PathPoint::Face(p) => p.face == face,
    }
}

/// Whether the point lies on the edge of `h`, ends included.
#[inline]
pub(crate) fn on_edge_of(topo: &Topology, point: &PathPoint, h: HalfEdgeId) -> bool {
    match *point {
        PathPoint::Vertex(v) => topo.origin(h) == v || topo.dest(h) == v,
        PathPoint::Edge { edge, .. } => topo.edge(h) == edge,
        PathPoint::Face(_) => false,
    }
}

impl Strip {
    pub(crate) fn with_capacity(capacity: usize) -> Self {
        Self {
            start_face: FaceId(0),
            portals: Vec::with_capacity(capacity),
        }
    }

    /// Removes every place where the strip crosses an edge and comes straight
    /// back (`f, g, f`): the two crossings cancel, and so on outwards. Such
    /// U-turns appear when two neighbouring vertices of the path change side
    /// in the same pass (see `solver`), and a strip with one is not a sleeve.
    pub(crate) fn cancel_u_turns(&mut self, topo: &Topology) {
        let mut kept = 0;
        for read in 0..self.portals.len() {
            let h = self.portals[read];
            if kept > 0 && topo.twin(self.portals[kept - 1]) == Some(h) {
                kept -= 1;
            } else {
                self.portals[kept] = h;
                kept += 1;
            }
        }
        self.portals.truncate(kept);
    }

    /// Drops the portals at the two ends on whose edge an end point lies.
    ///
    /// A point on an edge or a vertex belongs to more than one face, and the
    /// strip is free to start in any of them: after the trim the first portal
    /// does not pass through `from` and the last does not pass through `to`,
    /// so neither point is crossed by its own path. `from` stays on the first
    /// face and `to` on the last.
    pub(crate) fn trim(&mut self, topo: &Topology, from: &PathPoint, to: &PathPoint) {
        let mut skip = 0;
        while let Some(&h) = self.portals.get(skip) {
            if !on_edge_of(topo, from, h) {
                break;
            }
            self.start_face = across(topo, h).face();
            skip += 1;
        }
        self.portals.drain(..skip);
        while let Some(&h) = self.portals.last() {
            if !on_edge_of(topo, to, h) {
                break;
            }
            self.portals.pop();
        }
    }
}

/// A strip laid flat. See the [module docs](self).
#[derive(Debug, Clone)]
pub(crate) struct Unfolded {
    /// The three corners of every face of the strip, in the corner order of
    /// the face: one entry more than there are portals.
    pub tri: Vec<[DVec2; 3]>,
    /// Left and right end of every portal, walking along the strip.
    pub left: Vec<DVec2>,
    pub right: Vec<DVec2>,
    /// For every portal, the first portal that has the same left (right) end.
    ///
    /// Two consecutive portals are two edges of one face, so they share one
    /// end and it is on the same side: the portals around one vertex of the
    /// strip's boundary are a run with the same value here. That value names
    /// the vertex *of the strip*: a strip that comes back to a vertex of the
    /// mesh a second time has it twice, in two different places of the plane.
    pub left_first: Vec<u32>,
    pub right_first: Vec<u32>,
}

impl Unfolded {
    pub(crate) fn with_capacity(capacity: usize) -> Self {
        Self {
            tri: Vec::with_capacity(capacity + 1),
            left: Vec::with_capacity(capacity),
            right: Vec::with_capacity(capacity),
            left_first: Vec::with_capacity(capacity),
            right_first: Vec::with_capacity(capacity),
        }
    }

    /// Lays `strip` flat. The first face has its corner 0 in the origin and
    /// its corner 1 on the positive x axis.
    ///
    /// Total: degenerate or non-finite triangles give degenerate or non-finite
    /// coordinates, never a panic. `pos` must hold a position for every vertex.
    ///
    /// `#[inline]`: the solver and the retracer each get their own copy,
    /// compiled into their one call. Without it the solver's benchmarks
    /// (`geodesic/short`, `medium`, `long`) lose 15 to 30% as soon as a
    /// second module calls this function.
    // a, b, c are the corners of a triangle.
    #[allow(clippy::many_single_char_names)]
    #[inline]
    pub(crate) fn unfold(&mut self, topo: &Topology, pos: &[Vec3A], strip: &Strip) {
        self.tri.clear();
        self.left.clear();
        self.right.clear();
        self.left_first.clear();
        self.right_first.clear();

        let [a, b, c] = face_positions(topo, pos, strip.start_face);
        let base = DVec2::new(a.distance(b), 0.0);
        let mut tri = [DVec2::ZERO, base, apex(DVec2::ZERO, base, a, b, c)];
        self.tri.push(tri);

        let mut previous_twin = None;
        for (i, &h) in strip.portals.iter().enumerate() {
            let i = index_u32(i);
            let corner = usize::from(h.corner());
            // Seen from the face being left: the half-edge runs right to left.
            let right = tri[corner];
            let left = tri[(corner + 1) % 3];
            // The portal before entered this face as `previous_twin`; this one
            // leaves it by the next half-edge (which starts where the twin
            // ends: the right end is kept) or by the previous one (the left
            // end is kept).
            let (left_first, right_first) = match previous_twin {
                Some(t) if h == HalfEdgeId::next(t) => (i, self.right_first[i as usize - 1]),
                Some(t) if h == HalfEdgeId::prev(t) => (self.left_first[i as usize - 1], i),
                _ => (i, i),
            };
            self.left.push(left);
            self.right.push(right);
            self.left_first.push(left_first);
            self.right_first.push(right_first);

            // The face beyond: its half-edge `twin` runs left to right, and
            // its third corner goes on the far side of the portal.
            let twin = across(topo, h);
            let [a, b, c] = halfedge_positions(topo, pos, twin);
            let twin_corner = usize::from(twin.corner());
            tri[twin_corner] = left;
            tri[(twin_corner + 1) % 3] = right;
            tri[(twin_corner + 2) % 3] = apex(left, right, a, b, c);
            self.tri.push(tri);
            previous_twin = Some(twin);
        }
    }

    /// Last portal that has the same left (if `left`) or right end as portal
    /// `first`, the first of its run.
    pub(crate) fn last_of(&self, first: u32, left: bool) -> usize {
        let run = if left {
            &self.left_first
        } else {
            &self.right_first
        };
        let mut last = first as usize;
        while run.get(last + 1) == Some(&first) {
            last += 1;
        }
        last
    }
}

/// Position in the plane of the third corner of a triangle whose first two
/// corners are already placed at `a2` and `b2`, on the left of `a2 -> b2`.
///
/// `a`, `b`, `c` are the corners in space. With `e = b - a`, the third corner
/// has coordinate `x = (c - a)·e / |e|` along the edge and height
/// `y = |(c - a) × e| / |e|` above it. Both are divided by `|e|` once more and
/// applied to the edge as it is drawn (`b2 - a2`, whose length is `|e|` up to
/// rounding) and to its left normal: no square root of `|e|²` is needed, and
/// the drawn edge, not an independent recomputation, carries the frame.
// a, b, c are the corners of the triangle; e, d, x, y as in the formula.
#[allow(clippy::many_single_char_names)]
#[inline]
fn apex(a2: DVec2, b2: DVec2, a: DVec3, b: DVec3, c: DVec3) -> DVec2 {
    let e = b - a;
    let d = c - a;
    let len2 = e.length_squared();
    if len2 < LEN_EPS_MM * LEN_EPS_MM {
        // The portal has no length and gives no direction: any will do.
        return a2 + DVec2::new(0.0, d.length());
    }
    let x = d.dot(e) / len2;
    let y = d.cross(e).length() / len2;
    let e2 = b2 - a2;
    a2 + e2 * x + e2.perp() * y
}

/// The three corners of `face` in space.
#[inline]
pub(crate) fn face_positions(topo: &Topology, pos: &[Vec3A], face: FaceId) -> [DVec3; 3] {
    topo.face_vertices(face).map(|v| pos[v.index()].as_dvec3())
}

/// Origin, destination and opposite corner of `h` in space.
#[inline]
fn halfedge_positions(topo: &Topology, pos: &[Vec3A], h: HalfEdgeId) -> [DVec3; 3] {
    let corners = face_positions(topo, pos, h.face());
    let c = usize::from(h.corner());
    [corners[c], corners[(c + 1) % 3], corners[(c + 2) % 3]]
}

/// Where `point` falls in the plane, given the flat corners `tri` of a face
/// it lies on.
///
/// Uses the same formulas as `PathPoint::position_f64`, so the flat point is
/// the unfolding of exactly the position the path will report. NaN if the
/// point is not on the face.
///
/// `#[inline]` for the same reason as [`Unfolded::unfold`].
#[inline]
pub(crate) fn locate(topo: &Topology, tri: &[DVec2; 3], face: FaceId, point: &PathPoint) -> DVec2 {
    match *point {
        PathPoint::Vertex(v) => topo
            .corner_of(face, v)
            .map_or(DVec2::NAN, |c| tri[usize::from(c)]),
        PathPoint::Edge { edge, t } => {
            let h = edge.halfedge();
            // Origin and destination of the edge, as corners of this face.
            let (from, to) = if h.face() == face {
                let c = usize::from(h.corner());
                (c, (c + 1) % 3)
            } else if let Some(twin) = topo.twin(h).filter(|twin| twin.face() == face) {
                let c = usize::from(twin.corner());
                ((c + 1) % 3, c)
            } else {
                return DVec2::NAN;
            };
            tri[from] + (tri[to] - tri[from]) * t
        }
        PathPoint::Face(p) => {
            if p.face != face {
                return DVec2::NAN;
            }
            let (w1, w2) = (f64::from(p.uv[0]), f64::from(p.uv[1]));
            tri[0] * (1.0 - w1 - w2) + tri[1] * w1 + tri[2] * w2
        }
    }
}

/// Sine of the angle between a segment and a portal under which the portal
/// counts as lying *along* the segment. The unfolding of a strip of a few
/// hundred faces is good to about 1e-13; a line that meets an edge of
/// 100 mm at this angle stays within 1e-7 mm of it from end to end.
pub(crate) const PARALLEL_SIN: f64 = 1e-9;

/// Where the line from `start` along `direction` crosses the portal that
/// runs from `right_end` (parameter 0) to `left_end` (parameter 1), in the
/// unfolding of a strip: the parameter along the portal, in `[0, 1]`. `None`
/// if the geometry is not finite.
///
/// The signed distances of the two ends from the line, each towards its own
/// side, divide the portal at the crossing (up to the common factor
/// `|direction|`). A line that misses the portal by rounding is clamped to
/// the nearer end.
///
/// **A portal along the line.** On a face without area (a needle, an edge of
/// no length) the portal can lie on the line itself: both distances are
/// zero, or rounding noise of either sign, and their ratio says nothing.
/// Clamping "to the nearer end" then picked an end by the sign of the noise,
/// which may be the far end of the edge: a path of 3 mm came back 160 mm
/// long, out to the other end of a needle and back (`curve_props`, seed
/// 11651510485977990429). Every point of the portal that is on the segment
/// is a crossing, and they all give the same length; the one taken is the
/// point of the portal nearest to `start`. If the portal and the segment
/// meet at all, that point is on both.
///
/// The solver and the retracer both write their crossings with this, so a
/// stretch written by one is read back the same by the other.
pub(crate) fn portal_crossing(
    start: DVec2,
    direction: DVec2,
    right_end: DVec2,
    left_end: DVec2,
) -> Option<f64> {
    let right = -direction.perp_dot(right_end - start);
    let left = direction.perp_dot(left_end - start);
    if !right.is_finite() || !left.is_finite() {
        return None;
    }
    let portal = left_end - right_end;
    // `right + left` in exact arithmetic: |direction| |portal| sin(angle).
    let across = direction.perp_dot(portal);
    // False also when the product is not finite.
    let transverse = across.abs() > PARALLEL_SIN * direction.length() * portal.length();
    if !transverse {
        let along = (start - right_end).dot(portal) / portal.length_squared();
        // A portal of no length: its two ends are one place; NaN goes to 0.
        #[allow(clippy::manual_clamp)]
        return Some(along.max(0.0).min(1.0));
    }
    Some(if right > 0.0 {
        if left > 0.0 {
            right / (right + left)
        } else {
            1.0
        }
    } else {
        0.0
    })
}

/// Unsigned angle between two vectors of the plane, in `[0, π]`.
///
/// `atan2` of cross and dot product: accurate at every angle, where `acos` of
/// the normalised dot product loses half the digits near 0 and π.
#[inline]
pub(crate) fn angle_2d(a: DVec2, b: DVec2) -> f64 {
    a.perp_dot(b).abs().atan2(a.dot(b))
}

/// Unsigned angle between two vectors of space, in `[0, π]`.
#[inline]
pub(crate) fn angle_3d(a: DVec3, b: DVec3) -> f64 {
    a.cross(b).length().atan2(a.dot(b))
}

/// Angle of `face` at its vertex `v`; NaN if `v` is not one of its vertices.
#[inline]
pub(crate) fn corner_angle(topo: &Topology, pos: &[Vec3A], face: FaceId, v: VertexId) -> f64 {
    let Some(c) = topo.corner_of(face, v) else {
        return f64::NAN;
    };
    let corners = face_positions(topo, pos, face);
    let c = usize::from(c);
    angle_3d(
        corners[(c + 1) % 3] - corners[c],
        corners[(c + 2) % 3] - corners[c],
    )
}

/// Strip indices fit in `u32`: a strip that long would not fit in memory.
#[allow(clippy::cast_possible_truncation)]
#[inline]
pub(crate) fn index_u32(i: usize) -> u32 {
    debug_assert!(u32::try_from(i).is_ok());
    i as u32
}

#[cfg(test)]
mod tests {
    use super::*;
    use mou_mesh::shapes;

    /// A portal crossed squarely is divided where the line meets it; one the
    /// line misses is clamped to its nearer end.
    #[test]
    #[allow(clippy::float_cmp)]
    fn a_portal_is_divided_where_the_line_meets_it() {
        let (right, left) = (DVec2::new(1.0, -1.0), DVec2::new(1.0, 3.0));
        let cross = |start: DVec2, to: DVec2| portal_crossing(start, to - start, right, left);
        assert_eq!(cross(DVec2::ZERO, DVec2::new(2.0, 0.0)), Some(0.25));
        assert_eq!(cross(DVec2::ZERO, DVec2::new(1.0, -5.0)), Some(0.0));
        assert_eq!(cross(DVec2::ZERO, DVec2::new(1.0, 5.0)), Some(1.0));
        assert_eq!(cross(DVec2::ZERO, DVec2::new(f64::NAN, 0.0)), None);
    }

    /// A portal that lies along the line (a face without area): the crossing
    /// is the point of the portal nearest to the start, whatever the sign of
    /// the noise in the two distances. The numbers are those of the case
    /// found by `curve_props` (seed 11651510485977990429): the start on the
    /// left end of a needle of 79 mm, which used to be left by its far end.
    #[test]
    #[allow(clippy::float_cmp)]
    fn a_portal_along_the_line_is_left_at_the_point_nearest_to_the_start() {
        let (right, left) = (DVec2::new(0.0, 78.990_023_579_858_69), DVec2::ZERO);
        let direction = DVec2::new(0.0, 0.040_543_517_659_050_815);
        assert_eq!(
            portal_crossing(DVec2::ZERO, direction, right, left),
            Some(1.0)
        );
        // Noise of either sign in the direction changes nothing.
        for noise in [-1e-14, -1e-17, 1e-17, 1e-14] {
            let direction = DVec2::new(noise, direction.y);
            assert_eq!(
                portal_crossing(DVec2::ZERO, direction, right, left),
                Some(1.0),
                "{noise:e}"
            );
        }
        // From the middle of the portal, and from before its right end.
        let from = |y: f64| portal_crossing(DVec2::new(0.0, y), -direction, right, left);
        assert!((from(20.0).expect("finite") - (1.0 - 20.0 / right.y)).abs() < 1e-15);
        assert_eq!(from(100.0), Some(0.0));
        // A portal of no length: one place.
        assert_eq!(
            portal_crossing(DVec2::ZERO, direction, right, right),
            Some(0.0)
        );
        assert_eq!(
            portal_crossing(DVec2::ZERO, DVec2::ZERO, right, left),
            Some(1.0)
        );
    }

    /// Strip that crosses `portals` starting from the face of the first.
    fn strip_of(portals: &[HalfEdgeId]) -> Strip {
        Strip {
            start_face: portals[0].face(),
            portals: portals.to_vec(),
        }
    }

    /// A strip that winds around the tube of a torus: every face once.
    fn band(topo: &Topology, len: usize) -> Strip {
        // Greedy walk: leave each face by the half-edge after the one entered.
        let mut portals = vec![HalfEdgeId(0)];
        while portals.len() < len {
            let twin = topo.twin(*portals.last().unwrap()).unwrap();
            let step = if portals.len() % 2 == 0 {
                twin.next()
            } else {
                twin.prev()
            };
            portals.push(step);
        }
        strip_of(&portals)
    }

    #[test]
    fn unfolding_keeps_the_shape_of_every_face() {
        let shape = shapes::torus(16, 10);
        let (topo, pos) = (&shape.topology, &shape.positions);
        let strip = band(topo, 40);
        let mut flat = Unfolded::with_capacity(8);
        flat.unfold(topo, pos, &strip);
        assert_eq!(flat.tri.len(), strip.portals.len() + 1);

        let mut face = strip.start_face;
        for (i, tri) in flat.tri.iter().enumerate() {
            let corners = face_positions(topo, pos, face);
            for c in 0..3 {
                let flat_len = tri[c].distance(tri[(c + 1) % 3]);
                let true_len = corners[c].distance(corners[(c + 1) % 3]);
                assert!(
                    (flat_len - true_len).abs() < 1e-9,
                    "face {i}, side {c}: {flat_len} against {true_len}"
                );
            }
            // Counter-clockwise in the plane.
            assert!((tri[1] - tri[0]).perp_dot(tri[2] - tri[0]) > 0.0);
            if let Some(&h) = strip.portals.get(i) {
                face = across(topo, h).face();
            }
        }
    }

    #[test]
    fn portal_ends_are_shared_with_the_next_face() {
        let shape = shapes::icosphere(4);
        let (topo, pos) = (&shape.topology, &shape.positions);
        let strip = band(topo, 12);
        let mut flat = Unfolded::with_capacity(8);
        flat.unfold(topo, pos, &strip);
        for (i, &h) in strip.portals.iter().enumerate() {
            let twin = across(topo, h);
            let c = usize::from(twin.corner());
            // Left is the destination of the portal, the origin of its twin.
            assert_eq!(flat.left[i], flat.tri[i + 1][c]);
            assert_eq!(flat.right[i], flat.tri[i + 1][(c + 1) % 3]);
            // The far corner is beyond the portal: on the left of its twin,
            // which runs from the left end to the right end.
            let far = flat.tri[i + 1][(c + 2) % 3];
            assert!((flat.right[i] - flat.left[i]).perp_dot(far - flat.left[i]) > 0.0);
        }
    }

    #[test]
    fn runs_name_the_vertices_of_the_boundary() {
        let shape = shapes::icosphere(4);
        let (topo, pos) = (&shape.topology, &shape.positions);
        let strip = band(topo, 12);
        let mut flat = Unfolded::with_capacity(8);
        flat.unfold(topo, pos, &strip);
        for (i, &h) in strip.portals.iter().enumerate() {
            let (l, r) = (flat.left_first[i] as usize, flat.right_first[i] as usize);
            assert!(l <= i && r <= i);
            // Same run, same vertex of the mesh and same place in the plane.
            assert_eq!(topo.dest(h), topo.dest(strip.portals[l]));
            assert_eq!(topo.origin(h), topo.origin(strip.portals[r]));
            assert_eq!(flat.left[i], flat.left[l]);
            assert_eq!(flat.right[i], flat.right[r]);
            // Exactly one end is new at every portal after the first.
            if i > 0 {
                assert_ne!(l == i, r == i);
            }
            assert!(flat.last_of(flat.left_first[i], true) >= i);
            assert!(flat.last_of(flat.right_first[i], false) >= i);
        }
    }

    /// On a flat mesh the unfolding is a rigid motion of the mesh itself.
    #[test]
    fn a_flat_strip_unfolds_onto_itself() {
        let shape = shapes::grid(6, 1);
        let (topo, pos) = (&shape.topology, &shape.positions);
        // The single row of cells from one end to the other: in cell `i` the
        // faces are `2 i` and `2 i + 1`, joined by the diagonal; `2 i` shares
        // its right side with face `2 i + 3`.
        let faces: [u32; 12] = [1, 0, 3, 2, 5, 4, 7, 6, 9, 8, 11, 10];
        let portals: Vec<HalfEdgeId> = faces
            .windows(2)
            .map(|w| {
                (0..3)
                    .map(|c| topo.halfedge(FaceId(w[0]), c))
                    .find(|&h| topo.twin(h).is_some_and(|t| t.face() == FaceId(w[1])))
                    .unwrap()
            })
            .collect();
        assert_eq!(portals.len(), 11);
        let strip = strip_of(&portals);
        let mut flat = Unfolded::with_capacity(8);
        flat.unfold(topo, pos, &strip);
        // Distances between any two flat corners equal the distances in space.
        let mut face = strip.start_face;
        let mut placed: Vec<(DVec2, DVec3)> = Vec::new();
        for (i, tri) in flat.tri.iter().enumerate() {
            let corners = face_positions(topo, pos, face);
            placed.extend(tri.iter().copied().zip(corners));
            if let Some(&h) = strip.portals.get(i) {
                face = across(topo, h).face();
            }
        }
        for (p2, p3) in &placed {
            for (q2, q3) in &placed {
                assert!((p2.distance(*q2) - p3.distance(*q3)).abs() < 1e-9);
            }
        }
    }

    #[test]
    fn u_turns_cancel_in_cascade() {
        let shape = shapes::icosphere(3);
        let topo = &shape.topology;
        let h0 = HalfEdgeId(0);
        let t0 = topo.twin(h0).unwrap();
        let h1 = t0.next();
        let t1 = topo.twin(h1).unwrap();
        let h2 = t1.next();
        let t2 = topo.twin(h2).unwrap();
        // Out through three portals and back through the last two.
        let mut strip = strip_of(&[h0, h1, h2, t2, t1]);
        strip.cancel_u_turns(topo);
        assert_eq!(strip.portals, [h0]);
        // All the way back: nothing left.
        let mut strip = strip_of(&[h0, h1, t1, t0]);
        strip.cancel_u_turns(topo);
        assert_eq!(strip.portals, []);
        // No U-turn: untouched.
        let mut strip = strip_of(&[h0, h1, h2]);
        strip.cancel_u_turns(topo);
        assert_eq!(strip.portals, [h0, h1, h2]);
    }

    #[test]
    fn trimming_moves_the_ends_off_the_portals() {
        let shape = shapes::icosphere(3);
        let topo = &shape.topology;
        let h0 = HalfEdgeId(0);
        let t0 = topo.twin(h0).unwrap();
        let h1 = t0.next();
        let t1 = topo.twin(h1).unwrap();
        let h2 = t1.next();
        let inside = PathPoint::Face(mou_mesh::SurfacePoint::new(FaceId(0), [0.3, 0.3]).unwrap());

        // The start is the origin of the first portal, and (the strip turns
        // right twice about it) of the two after.
        let from = PathPoint::Vertex(topo.dest(t0));
        assert_eq!(topo.dest(t0), topo.origin(h0));
        let mut strip = strip_of(&[h0, h1, h2]);
        strip.trim(topo, &from, &inside);
        assert!(strip.portals.len() < 3);
        assert!(touches(topo, &from, strip.start_face));
        for &h in &strip.portals {
            assert!(!on_edge_of(topo, &from, h));
        }

        // The end is on the edge of the last portal.
        let to = PathPoint::Edge {
            edge: topo.edge(h2),
            t: 0.5,
        };
        let mut strip = strip_of(&[h0, h1, h2]);
        strip.trim(topo, &inside, &to);
        assert_eq!(strip.portals, [h0, h1]);
        assert_eq!(strip.start_face, FaceId(0));
    }

    #[test]
    fn located_points_match_their_position_in_space() {
        let shape = shapes::icosphere(3);
        let (topo, pos) = (&shape.topology, &shape.positions);
        let face = FaceId(7);
        let strip = Strip {
            start_face: face,
            portals: Vec::new(),
        };
        let mut flat = Unfolded::with_capacity(1);
        flat.unfold(topo, pos, &strip);
        let tri = &flat.tri[0];
        let h = topo.halfedge(face, 1);
        let points = [
            PathPoint::Vertex(topo.face_vertices(face)[2]),
            PathPoint::Edge {
                edge: topo.edge(h),
                t: 0.25,
            },
            PathPoint::Face(mou_mesh::SurfacePoint::new(face, [0.2, 0.5]).unwrap()),
        ];
        for p in &points {
            let p2 = locate(topo, tri, face, p);
            let p3 = p.position_f64(topo, pos);
            for (c, v) in topo.face_vertices(face).into_iter().enumerate() {
                let d3 = p3.distance(pos[v.index()].as_dvec3());
                assert!((p2.distance(tri[c]) - d3).abs() < 1e-9, "{p:?}");
            }
        }
        // A point that is not on the face.
        let elsewhere =
            PathPoint::Face(mou_mesh::SurfacePoint::new(FaceId(0), [0.2, 0.5]).unwrap());
        assert!(locate(topo, tri, face, &elsewhere).is_nan());
    }

    #[test]
    fn angles_are_accurate_near_zero_and_pi() {
        let tiny = 1e-9_f64;
        let a = DVec2::X;
        let b = DVec2::new(tiny.cos(), tiny.sin());
        assert!((angle_2d(a, b) - tiny).abs() < 1e-18);
        let c = DVec2::new(-tiny.cos(), tiny.sin());
        assert!((angle_2d(a, c) - (std::f64::consts::PI - tiny)).abs() < 1e-15);
        assert!((angle_3d(DVec3::X, DVec3::Y) - std::f64::consts::FRAC_PI_2).abs() < 1e-15);
    }
}
