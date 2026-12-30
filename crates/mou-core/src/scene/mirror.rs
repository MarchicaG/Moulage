//! The mirrored half of the scene (D48): the symmetry of the body, the middle line as the two
//! centres of the cut, and the reflection of what the user touches.
//!
//! With the mirror on ([`Document::symmetry`](crate::Document::symmetry)) the user draws half
//! a garment and sees the whole: the document holds the left half of the body only (`x > 0`,
//! D15), the renderer draws its reflection, and every touch on the right half is reflected
//! before anything else.
//!
//! - **The middle line in the cut.** The ring of the vertices on the plane of symmetry
//!   ([`MirrorMap::midline`]) enters the cut as two implicit lines with the reserved ids
//!   [`CurveId::CENTRE_FRONT`] and [`CurveId::CENTRE_BACK`]: the front from the top of the
//!   head down the face, the throat and the centre front to the crotch; the back from the
//!   crotch up the centre back and the nape to the top of the head. The whole ring cuts, so a
//!   neckline that meets the centre above the pit of the throat or above the nape closes its
//!   zone too. They are paths of vertices: topological, the same at every size, never stale,
//!   never edited.
//! - **On the centre, to the bit.** A node snapped to the centre is a vertex of the ring or a
//!   point strictly inside one of its edges ([`MirrorScene::centre_point`]), so the overlay puts
//!   it on the centre line exactly and the zone closes. The middle line of the larger sizes
//!   leaves the plane by up to 0.07 mm (`docs/DECISIONS.md`, M3-T10): nothing here looks at
//!   `x`, only at the ring.
//! - **Square to the centre.** A smooth line that ends on the middle line must leave it
//!   square, or the piece opened along the fold has a corner there (review of M3 stage B,
//!   M3). On a mesh the two halves meet at an angle along the middle line and x is in
//!   neither: [`MirrorScene::square`] gives the direction *in the surface*, on the left
//!   half, that divides in two equal parts the angle the left half has around the point.
//! - **Sides.** [`MirrorScene::side_of`] says which half a point of the body is on, `None` on
//!   the middle line; [`MirrorScene::to_left`] reflects a point of the right half.
//!
//! The map is built once, when the body is loaded (about 1 ms); the positions of the ring
//! follow the body revision. Nothing here allocates once built.

use glam::{DVec3, Vec3A};
use mou_mesh::body::{BodyAsset, MirrorMap, Side};
use mou_mesh::{HalfEdgeId, Location, PathPoint, SurfacePath, SurfacePoint, Topology, VertexId};

use crate::lines::{Anchor, CurveId};
use crate::refs::RefLineKey;
use crate::scene::body::{BodyScene, Polyline};

/// Fraction of a ring edge within which a point snapped to the centre goes to the vertex: a
/// point that close to an end would be a sliver for the cut, and [`SurfacePoint::on_halfedge`]
/// may put a parameter just under `BARY_SNAP` on the next edge (M3-T10).
const CENTRE_VERTEX_SNAP: f32 = 1e-3;

/// Most faces of one half around a vertex of the middle line: a bound for the walk of
/// [`MirrorScene::square`]. The body has up to 6.
const MAX_FAN: usize = 64;

/// The two centres, in the order of their ids.
pub const CENTRES: [CurveId; 2] = [CurveId::CENTRE_FRONT, CurveId::CENTRE_BACK];

/// The symmetry of the body and the middle line. See the [module docs](self).
pub struct MirrorScene {
    /// `None` if the body is not symmetric or has no centre lines: the mirror then does
    /// nothing (it never happens with the built-in body).
    map: Option<MirrorMap>,
    /// The centre front and the centre back as paths of ring vertices, in [`CENTRES`] order.
    paths: [SurfacePath; 2],
    /// Positions of the points of `paths` on the working surface.
    points: [Vec<Vec3A>; 2],
    /// Body revision of `points`.
    points_for: Option<u32>,
}

impl MirrorScene {
    /// The symmetry of `asset`; allocates. A body without one gives a scene that reflects
    /// nothing and has no centres.
    pub fn new(asset: &BodyAsset) -> Self {
        let _span = tracing::debug_span!("mirror_scene_new").entered();
        let map = match MirrorMap::new(asset) {
            Ok(map) if !map.centre_front().is_empty() && !map.centre_back().is_empty() => Some(map),
            Ok(_) => {
                tracing::error!("the body has no centre lines: no mirror");
                None
            }
            Err(error) => {
                tracing::error!(%error, "the body is not symmetric: no mirror");
                None
            }
        };
        let paths = map
            .as_ref()
            .map_or_else(Default::default, |map| centre_paths(map, &asset.neutral));
        let points = [
            Vec::with_capacity(paths[0].points.len()),
            Vec::with_capacity(paths[1].points.len()),
        ];
        Self {
            map,
            paths,
            points,
            points_for: None,
        }
    }

    /// Whether the body has a mirror: without one the switch changes nothing.
    pub fn available(&self) -> bool {
        self.map.is_some()
    }

    /// The map of the body, if it has one.
    pub fn map(&self) -> Option<&MirrorMap> {
        self.map.as_ref()
    }

    /// The centre front and the centre back as paths of the cut, in [`CENTRES`] order; empty
    /// without a mirror.
    pub fn centre_paths(&self) -> &[SurfacePath; 2] {
        &self.paths
    }

    /// Brings the positions of the centres to the body of `body`. Nothing to do when its
    /// revision did not change; no allocation.
    pub fn refresh(&mut self, body: &BodyScene) {
        let revision = body.revision();
        if self.points_for == Some(revision) {
            return;
        }
        self.points_for = Some(revision);
        let surface = body.surface();
        for (points, path) in self.points.iter_mut().zip(&self.paths) {
            points.clear();
            points.extend(path.points.iter().map(|p| match *p {
                PathPoint::Vertex(v) => surface.pos.get(v.index()).copied().unwrap_or(Vec3A::NAN),
                _ => p.position(surface.topo, surface.pos),
            }));
        }
    }

    /// Centre `i` ([`CENTRES`] order) on the body of the last [`MirrorScene::refresh`].
    pub fn polyline(&self, i: usize) -> Polyline<'_> {
        Polyline {
            points: self.points.get(i).map_or(&[], Vec::as_slice),
            closed: false,
        }
    }

    /// The points of centre `i` ([`CENTRES`] order) on the body with the vertices `body`.
    pub(super) fn path_points<'a>(
        &'a self,
        i: usize,
        topo: &'a Topology,
        body: &'a [Vec3A],
    ) -> impl Iterator<Item = Vec3A> + 'a {
        self.paths[i].points.iter().map(|p| p.position(topo, body))
    }

    /// The reference line that names centre `i` in the snap chip ("Centro davanti",
    /// "Centro dietro").
    pub fn key(i: usize) -> RefLineKey {
        if i == 0 {
            RefLineKey::CenterFront
        } else {
            RefLineKey::CenterBack
        }
    }

    /// The point at `s` (0 to 1) of segment `segment` of centre `i`, on the centre to the bit:
    /// a vertex of the ring, or a point strictly inside one of its edges. Near an end of the
    /// edge (within [`CENTRE_VERTEX_SNAP`]) it is the vertex. `None` for a segment the centre
    /// does not have.
    pub fn centre_point(
        &self,
        topo: &Topology,
        centre: usize,
        segment: u32,
        along: f32,
    ) -> Option<SurfacePoint> {
        let points = &self.paths.get(centre)?.points;
        let segment = segment as usize;
        let (PathPoint::Vertex(a), PathPoint::Vertex(b)) =
            (*points.get(segment)?, *points.get(segment + 1)?)
        else {
            return None;
        };
        let h = halfedge_between(topo, a, b)?;
        let vertex = |v| SurfacePoint::at_vertex(topo, v);
        if along.is_nan() || along <= CENTRE_VERTEX_SNAP {
            return Some(vertex(a));
        }
        if along >= 1.0 - CENTRE_VERTEX_SNAP {
            return Some(vertex(b));
        }
        let p = SurfacePoint::on_halfedge(h, along);
        let edge = topo.edge(h);
        Some(match p.location(topo) {
            Location::Edge { edge: on, .. } if on == edge => p,
            // A parameter so close to an end that the canonical form left the edge.
            _ => vertex(if along < 0.5 { a } else { b }),
        })
    }

    /// The unit direction in the surface at the point `point` of the middle line that is square to
    /// the middle line, towards the left half, on the body at `pos`; `None` for a point that
    /// is not on the middle line, without a mirror, and where the faces are degenerate.
    ///
    /// Inside an edge of the ring it is the perpendicular to the edge in the left face of
    /// the edge. At a vertex of the ring the faces of the left half around it are a fan
    /// from one edge of the ring to the other, with a total angle `Θ` at the vertex that is
    /// π only where the surface is flat: the direction is the one at `Θ/2` from both edges,
    /// measured in the fan. The surface around the vertex is that fan and its mirror image,
    /// so a line that leaves this way and its image divide the angle around the vertex in
    /// two equal parts: together they are straight there (the straightest geodesics of
    /// Polthier and Schmies, "Straightest geodesics on polyhedral surfaces", 1998).
    ///
    /// No allocation.
    pub fn square(&self, topo: &Topology, pos: &[Vec3A], point: SurfacePoint) -> Option<DVec3> {
        let map = self.map.as_ref()?;
        let on_plane = |v: VertexId| map.vertex(v) == v;
        let at = |v: VertexId| pos.get(v.index()).map(|p| p.as_dvec3());
        match point.location(topo) {
            Location::Face(_) => None,
            Location::Edge { edge, .. } => {
                let [a, b] = topo.edge_vertices(edge);
                if !(on_plane(a) && on_plane(b)) {
                    return None;
                }
                // The face of the left half on the edge, and its third vertex.
                let h = [edge.halfedge()]
                    .into_iter()
                    .chain(topo.twin(edge.halfedge()))
                    .find(|&h| map.side(topo.face_of(h)) == Side::Left)?;
                let origin = at(topo.origin(h))?;
                let along = (at(topo.dest(h))? - origin).try_normalize()?;
                let across = at(topo.dest(topo.next(h)))? - origin;
                (across - along * across.dot(along)).try_normalize()
            }
            Location::Vertex(v) => {
                if !on_plane(v) {
                    return None;
                }
                let centre = at(v)?;
                // The fan of the left half around `v`: from the half-edge out of `v` along
                // the ring that has a face of the left half on its left, turning about `v`
                // face by face (`twin(prev(h))` is the half-edge out of `v` on the far
                // edge of the face of `h`) up to the other edge of the ring.
                let first = topo
                    .outgoing(v)
                    .find(|&h| on_plane(topo.dest(h)) && map.side(topo.face_of(h)) == Side::Left)?;
                // The two edges of the face of `h` at `v`, as unit vectors, and the
                // half-edge of the next face of the fan, if there is one.
                let wedge = |h: HalfEdgeId| -> Option<(DVec3, DVec3, Option<HalfEdgeId>)> {
                    let far = topo.dest(topo.next(h));
                    let u = (at(topo.dest(h))? - centre).try_normalize()?;
                    let w = (at(far)? - centre).try_normalize()?;
                    let next = if on_plane(far) {
                        None
                    } else {
                        topo.twin(topo.prev(h))
                    };
                    Some((u, w, next))
                };
                let mut total = 0.0;
                let mut edge = Some(first);
                for _ in 0..MAX_FAN {
                    let Some(now) = edge else { break };
                    let (from, to, next) = wedge(now)?;
                    total += from.angle_between(to);
                    edge = next;
                }
                if edge.is_some() {
                    return None;
                }
                let mut left_to_turn = 0.5 * total;
                let mut edge = Some(first);
                for _ in 0..MAX_FAN {
                    let (from, to, next) = wedge(edge?)?;
                    let angle = from.angle_between(to);
                    if left_to_turn <= angle {
                        // In this face, `left_to_turn` from `from` towards `to`.
                        let side = (to - from * to.dot(from)).try_normalize()?;
                        return (from * left_to_turn.cos() + side * left_to_turn.sin())
                            .try_normalize();
                    }
                    left_to_turn -= angle;
                    edge = next;
                }
                None
            }
        }
    }

    /// Which half of the body `p` is on; `None` on the middle line (one of its vertices or
    /// inside one of its edges) and without a mirror.
    pub fn side_of(&self, topo: &Topology, p: SurfacePoint) -> Option<Side> {
        let map = self.map.as_ref()?;
        let on_plane = |v: VertexId| map.vertex(v) == v;
        let centre = match p.location(topo) {
            Location::Vertex(v) => on_plane(v),
            Location::Edge { edge, .. } => topo.edge_vertices(edge).into_iter().all(on_plane),
            Location::Face(_) => false,
        };
        (!centre).then(|| map.side(p.face))
    }

    /// Which half of the body the point `p` of a path is on; `None` on the middle line.
    pub fn path_side(&self, topo: &Topology, p: &PathPoint) -> Option<Side> {
        let map = self.map.as_ref()?;
        let on_plane = |v: VertexId| map.vertex(v) == v;
        match *p {
            PathPoint::Vertex(v) => {
                if on_plane(v) {
                    return None;
                }
                Some(map.side(topo.face_of(topo.vertex_halfedge(v))))
            }
            PathPoint::Edge { edge, .. } => {
                if topo.edge_vertices(edge).into_iter().all(on_plane) {
                    return None;
                }
                Some(map.side(edge.halfedge().face()))
            }
            PathPoint::Face(point) => Some(map.side(point.face)),
        }
    }

    /// `p` on the left half: its mirror image if it is on the right, otherwise `p`. A point of
    /// the middle line stays as it is.
    pub fn to_left(&self, topo: &Topology, p: SurfacePoint) -> SurfacePoint {
        match (&self.map, self.side_of(topo, p)) {
            (Some(map), Some(Side::Right)) => map.point(p),
            _ => p,
        }
    }

    /// `true` if the anchor `at` is on the right half of the body, off the middle line.
    pub fn anchor_on_right(&self, topo: &Topology, at: Anchor) -> bool {
        let Some(p) = SurfacePoint::new(mou_mesh::FaceId(at.face), [at.u, at.v]) else {
            return false;
        };
        p.face.0 < topo.face_count() && self.side_of(topo, p) == Some(Side::Right)
    }
}

/// The half-edge from `a` to `b`, if they are joined by one.
fn halfedge_between(topo: &Topology, a: VertexId, b: VertexId) -> Option<HalfEdgeId> {
    if a.0 >= topo.vertex_count() {
        return None;
    }
    let found = topo.outgoing(a).find(|&h| topo.dest(h) == b);
    // The last edge of the fan of a boundary vertex has no outgoing half-edge: its twin.
    found.or_else(|| {
        topo.outgoing(b)
            .find(|&h| topo.dest(h) == a)
            .and_then(|h| topo.twin(h).or(Some(h)))
            .filter(|&h| topo.origin(h) == a)
    })
}

/// The two centres of the cut: the ring split at the crotch and at its highest vertex above
/// the two centre lines (the top of the head). The front runs from there down the face to the
/// crotch, the back from the crotch up to there.
fn centre_paths(map: &MirrorMap, neutral: &[Vec3A]) -> [SurfacePath; 2] {
    let ring = map.midline();
    // The front is `ring[0..=crotch]`, the back `ring[crotch..=nape]` (M3-T10).
    let crotch = map.centre_front().len() - 1;
    let nape = crotch + map.centre_back().len() - 1;
    let height = |v: VertexId| neutral.get(v.index()).map_or(f32::NEG_INFINITY, |p| p.y);
    // The ring past the nape and back to the pit of the throat: neck and head.
    let top = (nape + 1..ring.len())
        .max_by(|&i, &j| height(ring[i]).total_cmp(&height(ring[j])))
        .unwrap_or(nape);
    let vertices = |range: &mut dyn Iterator<Item = usize>| SurfacePath {
        points: range.map(|i| PathPoint::Vertex(ring[i])).collect(),
        closed: false,
    };
    let front = vertices(&mut (top..ring.len()).chain(0..=crotch));
    let back = vertices(&mut (crotch..=top));
    [front, back]
}

#[cfg(test)]
mod tests {
    use mou_mesh::body::BODY_FEMALE_V1;

    use super::*;

    fn asset() -> BodyAsset {
        let bytes = crate::assets::base_body(BODY_FEMALE_V1).expect("built in");
        BodyAsset::decode(bytes).expect("valid asset")
    }

    #[test]
    fn the_two_centres_close_the_ring_and_are_valid_paths() {
        let asset = asset();
        let mirror = MirrorScene::new(&asset);
        assert!(mirror.available());
        let [front, back] = mirror.centre_paths();
        let topo = &asset.topology;
        front.validate(topo).expect("a valid front");
        back.validate(topo).expect("a valid back");
        let ring = mirror.map().expect("a map").midline().len();
        // Every vertex of the ring once, the two ends shared.
        assert_eq!(front.points.len() + back.points.len(), ring + 2);
        assert_eq!(front.points.first(), back.points.last());
        assert_eq!(front.points.last(), back.points.first());
        // The front holds the whole centre front, the back the whole centre back.
        let map = mirror.map().expect("a map");
        let holds = |path: &SurfacePath, chain: &[VertexId]| {
            chain
                .iter()
                .all(|&v| path.points.contains(&PathPoint::Vertex(v)))
        };
        assert!(holds(front, map.centre_front()));
        assert!(holds(back, map.centre_back()));
        // Every vertex is on the middle line.
        for p in front.points.iter().chain(&back.points) {
            assert_eq!(mirror.path_side(topo, p), None);
        }
    }

    #[test]
    fn a_point_of_the_centre_is_on_the_ring_to_the_bit() {
        let asset = asset();
        let mirror = MirrorScene::new(&asset);
        let topo = &asset.topology;
        for i in 0..2 {
            let segments = mirror.centre_paths()[i].points.len() - 1;
            for segment in 0..u32::try_from(segments).expect("short") {
                for s in [
                    0.0,
                    1e-4,
                    9.99e-5,
                    1e-3,
                    0.3,
                    0.5,
                    0.999,
                    0.9999,
                    1.0,
                    f32::NAN,
                ] {
                    let p = mirror
                        .centre_point(topo, i, segment, s)
                        .expect("a segment of the centre");
                    assert!(p.is_canonical());
                    assert_eq!(mirror.side_of(topo, p), None, "{i} {segment} {s}");
                }
            }
            assert!(mirror.centre_point(topo, i, 10_000, 0.5).is_none());
        }
    }

    #[test]
    fn square_to_the_centre_is_a_direction_of_the_left_half() {
        let asset = asset();
        let mirror = MirrorScene::new(&asset);
        let topo = &asset.topology;
        let pos = &asset.neutral;
        let map = mirror.map().expect("a map");
        let at = |v: VertexId| pos[v.index()].as_dvec3();
        let ring = map.midline();
        let mut widest: f64 = 0.0;
        for (i, &v) in ring.iter().enumerate() {
            let after = ring[(i + 1) % ring.len()];
            let before = ring[(i + ring.len() - 1) % ring.len()];
            // At the vertex: a unit direction in a face of the left half, inside its corner.
            let d = mirror
                .square(topo, pos, SurfacePoint::at_vertex(topo, v))
                .expect("on the ring");
            assert!((d.length() - 1.0).abs() < 1e-12);
            let left = || {
                topo.outgoing(v)
                    .filter(|&h| map.side(topo.face_of(h)) == Side::Left)
                    .map(|h| {
                        (
                            at(topo.dest(h)) - at(v),
                            at(topo.dest(topo.next(h))) - at(v),
                        )
                    })
            };
            let inside = left().any(|(u, w)| {
                let n = u.cross(w).normalize();
                d.dot(n).abs() < 1e-9 && u.cross(d).dot(n) >= -1e-9 && d.cross(w).dot(n) >= -1e-9
            });
            assert!(inside, "vertex {v:?}: in a face of the left half");
            // Where the fan is flat and the ring straight, half of its angle is a right
            // angle to the ring.
            let total: f64 = left().map(|(u, w)| u.angle_between(w)).sum();
            widest = widest.max((total - std::f64::consts::PI).abs());
            let (e1, e2) = (
                (at(before) - at(v)).normalize(),
                (at(after) - at(v)).normalize(),
            );
            let planar =
                left().all(|(u, w)| u.cross(w).normalize().dot(e1.cross(d)).abs() > 0.999_999);
            if planar && e1.dot(e2) < -0.999_999 {
                assert!(d.dot(e1).abs() < 2e-3, "vertex {v:?}");
            }
            // Inside the edge to the next vertex: square to the edge, in its left face,
            // towards the left half.
            let h = halfedge_between(topo, v, after).expect("an edge of the ring");
            let d = mirror
                .square(topo, pos, SurfacePoint::on_halfedge(h, 0.5))
                .expect("on the ring");
            assert!((d.length() - 1.0).abs() < 1e-12);
            assert!(d.dot((at(after) - at(v)).normalize()).abs() < 1e-9);
            assert!(d.x > 0.0, "vertex {v:?}: {d}");
        }
        // The body is not flat along its middle line: some fan is this far from π.
        assert!(widest > 0.05, "{widest}");
        // Off the middle line there is no such direction.
        let off = SurfacePoint::new(mou_mesh::FaceId(0), [0.3, 0.3]).expect("inside");
        assert!(mirror.side_of(topo, off).is_some());
        assert!(mirror.square(topo, pos, off).is_none());
    }

    #[test]
    fn sides_and_reflection() {
        let asset = asset();
        let mirror = MirrorScene::new(&asset);
        let topo = &asset.topology;
        let map = mirror.map().expect("a map");
        let mut seen = [0_u32; 2];
        for f in (0..topo.face_count()).step_by(97) {
            let p = SurfacePoint::new(mou_mesh::FaceId(f), [0.3, 0.3]).expect("inside");
            let side = mirror.side_of(topo, p).expect("inside a face");
            seen[usize::from(side == Side::Right)] += 1;
            let left = mirror.to_left(topo, p);
            assert_eq!(mirror.side_of(topo, left), Some(Side::Left));
            if side == Side::Left {
                assert_eq!(left, p);
            } else {
                assert_eq!(left, map.point(p));
            }
        }
        assert!(seen[0] > 0 && seen[1] > 0, "{seen:?}");
    }

    #[test]
    fn the_landmarks_of_the_centre_are_on_the_middle_line_to_the_bit() {
        // A landmark snapped to wins over the centre (it is nearer): on the centre it must be
        // on the ring, or a zone closed there would stay open.
        let asset = asset();
        let mirror = MirrorScene::new(&asset);
        let topo = &asset.topology;
        let mut on_centre = 0;
        for key in mou_mesh::body::LandmarkKey::ALL {
            let p = asset.refs.landmark(key).expect("every landmark");
            let x = p.position(topo, &asset.neutral).x;
            if x == 0.0 {
                on_centre += 1;
                assert_eq!(mirror.side_of(topo, p), None, "{key:?}");
            } else {
                let side = if x > 0.0 { Side::Left } else { Side::Right };
                assert_eq!(mirror.side_of(topo, p), Some(side), "{key:?}");
            }
        }
        // Top of the head, crotch, neck front and back, waist front and back.
        assert_eq!(on_centre, 6);
    }
}
