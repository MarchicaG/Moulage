//! One way to write a straight stretch: the crossings of a geodesic between
//! two of its anchors, recomputed so that they depend on the stretch alone
//! (review M2-a-1, problem G1).
//!
//! **Why.** Two shortest paths from one point to two targets close to each
//! other run together up to a vertex (a saddle of the surface) and part
//! there; two paths through the same two saddles share the stretch between
//! them. The cut can treat such a stretch as one arc only if both paths have
//! the very same points on it. The solver does not give that: it lays its
//! whole strip flat from the face it starts in, each face adding a few ulps
//! to the next, so the crossings of one stretch come out differently in a
//! path that reaches it from somewhere else (from the other end, or around
//! the other side of a vertex on the way). The lines were then 10⁻¹³ mm
//! apart, and the cut made a region of no area between them.
//!
//! **What.** A path of the solver is a chain of *anchors* (its two ends and
//! the vertices it passes through) joined by *stretches* of edge crossings.
//! On a stretch the geodesic is one straight segment in the unfolding of the
//! faces it crosses (Mitchell, Mount, Papadimitriou 1987, section 2). Here
//! every stretch is unfolded on its own, starting from its anchor with the
//! lesser [`canonical_key`], and its crossings are computed again as the
//! intersections of the segment between the two anchors with the edges, in
//! that frame and with the formula of the solver. The result is a function
//! of the two anchors and of the edges crossed, and of nothing else: the
//! same stretch in two paths, or in one path computed in either direction,
//! has the same points bit for bit.
//!
//! **What changes.** The edges crossed stay the same; only the parameters
//! move. Between two anchors the solver itself aimed at (its ends, its
//! bends) they move by the rounding of the two unfoldings. An anchor may
//! also be a crossing that fell within `CROSSING_SNAP` of a vertex and
//! became that vertex: the solver's segment passes up to that far from it,
//! and the stretches on its two sides now aim at the vertex exactly, so
//! their crossings move by up to `CROSSING_SNAP` of an edge (half a micron
//! on the body). A crossing that would land closer than `CROSSING_SNAP` to
//! an end of its edge is held at that distance instead of becoming a vertex:
//! the anchors of the path do not change, so applying this twice changes
//! nothing more.
//!
//! **Validity.** A path stays valid: the points are on the same edges, in
//! the same order, with parameters strictly inside (0, 1). A stretch that
//! cannot be read as a strip of faces (which no path of the solver gives) or
//! whose geometry is not finite is left as it is.

use glam::{DVec2, Vec3A};
use mou_mesh::{HalfEdgeId, PathPoint, Topology};

use crate::solver::CROSSING_SNAP;
use crate::unfold::{Strip, Unfolded, across, locate, on_edge_of, portal_crossing, touches};

/// The key that orders the points of a mesh: the solver runs from the end
/// with the lesser key, and a stretch is unfolded from the anchor with the
/// lesser key.
///
/// A total order, compared as arrays: vertices first, by id; then the points
/// on edges, by edge and parameter; then the points inside faces, by face,
/// `u` and `v`. Two keys are equal exactly when the path points are equal
/// bit for bit. The parameters are finite and positive (strictly inside the
/// edge or the face), where the order of the bits of a float is the order of
/// its value.
pub(crate) fn canonical_key(point: &PathPoint) -> [u64; 4] {
    match *point {
        PathPoint::Vertex(v) => [0, u64::from(v.0), 0, 0],
        PathPoint::Edge { edge, t } => [1, u64::from(edge.0), t.to_bits(), 0],
        PathPoint::Face(p) => [
            2,
            u64::from(p.face.0),
            u64::from(p.uv[0].to_bits()),
            u64::from(p.uv[1].to_bits()),
        ],
    }
}

/// Scratch memory to retrace the stretches of a path. See the
/// [module docs](self).
#[derive(Debug, Clone)]
pub(crate) struct Retracer {
    strip: Strip,
    flat: Unfolded,
    /// The parameters of the stretch being retraced, before they are
    /// written: a stretch is replaced whole or not at all.
    params: Vec<f64>,
}

impl Retracer {
    pub(crate) fn with_capacity(capacity: usize) -> Self {
        Self {
            strip: Strip::with_capacity(capacity),
            flat: Unfolded::with_capacity(capacity),
            params: Vec::with_capacity(capacity),
        }
    }

    /// Total capacity of the buffers, for the test that nothing grows.
    #[cfg(test)]
    pub(crate) fn capacity(&self) -> usize {
        self.strip.portals.capacity()
            + self.flat.tri.capacity()
            + self.flat.left.capacity()
            + self.flat.right.capacity()
            + self.params.capacity()
    }

    /// Retraces every stretch of `points`, the points of a geodesic between
    /// its first and its last point as the solver wrote them: the anchors
    /// are those two and every point in between that is not on an edge.
    ///
    /// `alone` says, for the first and for the last point, whether it is a
    /// point of this curve alone: a point of a spline that is not a node.
    ///
    /// A path that is one stretch from end to end is often left as it is:
    /// - if the solver ran from its lesser end, it already is in its one
    ///   way: the solver unfolds the same faces from the same face and uses
    ///   the same formula (checked, where assertions are on);
    /// - if one of its ends is of this curve alone and not on a vertex, no
    ///   other line has that point and none can run along the stretch.
    ///
    /// These are nearly all the pieces of a spline and every taut line that
    /// passes through no vertex, which then cost nothing more.
    ///
    /// Does not allocate once the buffers have grown to the longest stretch.
    /// Never panics; `pos` must hold a position for every vertex.
    pub(crate) fn retrace(
        &mut self,
        topo: &Topology,
        pos: &[Vec3A],
        points: &mut [PathPoint],
        alone: [bool; 2],
    ) {
        let count = points.len();
        if count < 3 {
            return;
        }
        let last = count - 1;
        let crossing = |point: &PathPoint| matches!(point, PathPoint::Edge { .. });
        if points[1..last].iter().all(crossing) {
            if canonical_key(&points[0]) <= canonical_key(&points[last]) {
                debug_assert!(
                    self.settled(topo, pos, points),
                    "the solver and the retracer write a stretch differently"
                );
                return;
            }
            let shared =
                |end: usize, alone: bool| !alone || matches!(points[end], PathPoint::Vertex(_));
            if !(shared(0, alone[0]) && shared(last, alone[1])) {
                return;
            }
        }
        let mut start = 0;
        while start < last {
            let mut end = start + 1;
            while end < last && crossing(&points[end]) {
                end += 1;
            }
            if end - start >= 2 {
                self.stretch(topo, pos, &mut points[start..=end]);
            }
            start = end;
        }
    }

    /// Retraces one stretch: `points` are its two anchors with the crossings
    /// between them, at least one.
    fn stretch(&mut self, topo: &Topology, pos: &[Vec3A], points: &mut [PathPoint]) {
        let Some(turned) = self.measure(topo, pos, points) else {
            return;
        };
        let last = points.len() - 1;
        for (i, &t) in self.params.iter().enumerate() {
            let k = if turned { last - 1 - i } else { i + 1 };
            if let PathPoint::Edge { edge, .. } = points[k] {
                points[k] = PathPoint::Edge { edge, t };
            }
        }
    }

    /// Whether retracing the stretch `points` would leave it as it is.
    fn settled(&mut self, topo: &Topology, pos: &[Vec3A], points: &[PathPoint]) -> bool {
        let Some(turned) = self.measure(topo, pos, points) else {
            return true;
        };
        let last = points.len() - 1;
        self.params.iter().enumerate().all(|(i, &t)| {
            let k = if turned { last - 1 - i } else { i + 1 };
            // The same bits.
            matches!(points[k], PathPoint::Edge { t: written, .. } if written.to_bits() == t.to_bits())
        })
    }

    /// Computes into `self.params` the parameters of the crossings of the
    /// stretch `points` (its two anchors with the crossings between them, at
    /// least one), in the order from its lesser anchor. Returns whether that
    /// is the order of `points` reversed; `None` if the stretch cannot be
    /// read as a strip of faces or its geometry is not finite.
    fn measure(&mut self, topo: &Topology, pos: &[Vec3A], points: &[PathPoint]) -> Option<bool> {
        let last = points.len() - 1;
        // From the lesser anchor: `index(k)` is where point `k` is, counted
        // in that direction.
        let turned = canonical_key(&points[last]) < canonical_key(&points[0]);
        let index = |k: usize| if turned { last - k } else { k };
        if !self.lay_strip(topo, points, index) {
            return None;
        }
        self.flat.unfold(topo, pos, &self.strip);
        let (from, to) = (points[index(0)], points[index(last)]);
        let &end_portal = self.strip.portals.last()?;
        let faces = self.flat.tri.len();
        let start = locate(topo, &self.flat.tri[0], self.strip.start_face, &from);
        let end_face = across(topo, end_portal).face();
        let end = locate(topo, &self.flat.tri[faces - 1], end_face, &to);
        let direction = end - start;
        if !start.is_finite() || !direction.is_finite() || direction == DVec2::ZERO {
            return None;
        }

        self.params.clear();
        for (i, &h) in self.strip.portals.iter().enumerate() {
            // The same function as `GeodesicSolver::write_crossings`. The
            // portal runs from its right end, the origin of `h`, to its left.
            let s = portal_crossing(start, direction, self.flat.right[i], self.flat.left[i])?;
            // Strictly inside the edge, as far from its ends as every
            // crossing of the solver: the point stays a point of this edge.
            let s = s.clamp(CROSSING_SNAP, 1.0 - CROSSING_SNAP);
            // The parameter of a path point follows the half-edge that names
            // the edge.
            let along = topo.edge(h).halfedge() == h;
            self.params.push(if along { s } else { 1.0 - s });
        }
        Some(turned)
    }

    /// Writes into `self.strip` the faces the stretch crosses, read in the
    /// direction of `index`: the face its first anchor and its first
    /// crossing share, then one portal per crossing. False if the points are
    /// not such a strip: a crossing on the boundary of the surface, on an
    /// edge an anchor lies on, or between faces its neighbours are not on.
    fn lay_strip(
        &mut self,
        topo: &Topology,
        points: &[PathPoint],
        index: impl Fn(usize) -> usize,
    ) -> bool {
        let last = points.len() - 1;
        self.strip.portals.clear();
        for k in 1..last {
            let PathPoint::Edge { edge, .. } = points[index(k)] else {
                return false;
            };
            let (before, after) = (&points[index(k - 1)], &points[index(k + 1)]);
            // The half-edge of the face the path leaves: the one before is
            // on that face, the one after on the face across.
            let h = edge.halfedge();
            let leaves = |h: HalfEdgeId| {
                topo.twin(h).is_some_and(|twin| {
                    touches(topo, before, h.face()) && touches(topo, after, twin.face())
                })
            };
            let portal = match (leaves(h), topo.twin(h).filter(|&twin| leaves(twin))) {
                (true, None) => h,
                (false, Some(twin)) => twin,
                // Neither way, or both: not a path across this edge.
                _ => return false,
            };
            match self.strip.portals.last() {
                None => self.strip.start_face = portal.face(),
                Some(&previous) if across(topo, previous).face() == portal.face() => {}
                Some(_) => return false,
            }
            self.strip.portals.push(portal);
        }
        // An anchor on the line of the portal next to it has no crossing
        // there: the solver trims such portals away.
        match (self.strip.portals.first(), self.strip.portals.last()) {
            (Some(&first), Some(&end)) => {
                !on_edge_of(topo, &points[index(0)], first)
                    && !on_edge_of(topo, &points[index(last)], end)
            }
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::solver::GeodesicSolver;
    use mou_mesh::{FaceId, SurfacePath, SurfacePoint, shapes};

    fn point(topo: &Topology, i: u32) -> SurfacePoint {
        let face = FaceId(i.wrapping_mul(2_654_435_761) % topo.face_count());
        let u = 0.1 + 0.6 * f32::from(u8::try_from(i % 7).unwrap_or(0)) / 7.0;
        let v = 0.1 + 0.2 * f32::from(u8::try_from(i % 3).unwrap_or(0)) / 3.0;
        SurfacePoint::new(face, [u, v]).expect("inside the face")
    }

    fn param_gap(a: &[PathPoint], b: &[PathPoint]) -> f64 {
        assert_eq!(a.len(), b.len());
        let mut gap = 0.0_f64;
        for (p, q) in a.iter().zip(b) {
            match (*p, *q) {
                (PathPoint::Edge { edge, t }, PathPoint::Edge { edge: other, t: s }) => {
                    assert_eq!(edge, other);
                    gap = gap.max((t - s).abs());
                }
                _ => assert_eq!(p, q),
            }
        }
        gap
    }

    /// On shapes with saddles and without: the retraced path is valid, has
    /// the same edges, moves by no more than the snap of a crossing, does
    /// not change when retraced again, and is the same from both ends.
    #[test]
    fn a_retraced_path_is_the_same_line_from_both_ends() {
        let shapes = [shapes::torus(24, 12), shapes::icosphere(4)];
        let (mut stretches, mut through_vertices) = (0, 0);
        for shape in &shapes {
            let (topo, pos) = (&shape.topology, shape.positions.as_slice());
            let mut solver = GeodesicSolver::new(topo);
            let mut retracer = Retracer::with_capacity(8);
            let mut path = SurfacePath::new();
            let mut back = SurfacePath::new();
            for i in 0..400_u32 {
                let (a, b) = (point(topo, i), point(topo, 7919 * i + 13));
                if solver.shortest_path(topo, pos, a, b, &mut path).is_err() {
                    continue;
                }
                let before = path.points.clone();
                retracer.retrace(topo, pos, &mut path.points, [false; 2]);
                assert_eq!(path.validate(topo), Ok(()), "{a:?} to {b:?}");
                assert!(param_gap(&before, &path.points) <= 2.0 * CROSSING_SNAP);
                let once = path.points.clone();
                retracer.retrace(topo, pos, &mut path.points, [false; 2]);
                assert_eq!(path.points, once, "{a:?} to {b:?}: not settled");

                // The same edges the other way: only the rounding differs
                // before, nothing after.
                solver
                    .shortest_path(topo, pos, b, a, &mut back)
                    .expect("joined one way, joined the other");
                let same_edges = back.points.len() == once.len()
                    && back
                        .points
                        .iter()
                        .rev()
                        .zip(&once)
                        .all(|(p, q)| match (p, q) {
                            (PathPoint::Edge { edge, .. }, PathPoint::Edge { edge: other, .. }) => {
                                edge == other
                            }
                            _ => p == q,
                        });
                if same_edges {
                    // In the order the solver wrote it, as the evaluator does.
                    retracer.retrace(topo, pos, &mut back.points, [false; 2]);
                    back.points.reverse();
                    assert_eq!(back.points, once, "{a:?} to {b:?}: two lines");
                    stretches += 1;
                    let inner = &once[1..once.len() - 1];
                    through_vertices +=
                        usize::from(inner.iter().any(|p| matches!(p, PathPoint::Vertex(_))));
                }
            }
        }
        assert!(stretches > 300, "{stretches} paths compared");
        assert!(through_vertices > 0, "no path through a vertex");
    }

    /// A stretch that is not a strip of faces is left alone.
    #[test]
    fn points_that_are_not_a_strip_are_left_alone() {
        let shape = shapes::icosphere(3);
        let (topo, pos) = (&shape.topology, shape.positions.as_slice());
        let mut retracer = Retracer::with_capacity(8);
        let h = topo.halfedge(FaceId(5), 0);
        let far = topo.halfedge(FaceId(topo.face_count() - 1), 1);
        let on = |h: HalfEdgeId, t: f64| PathPoint::Edge {
            edge: topo.edge(h),
            t,
        };
        // A crossing between two points that are not beside its edge, and a
        // crossing of the edge its anchor is an end of.
        let cases = [
            vec![
                PathPoint::Face(point(topo, 1)),
                on(far, 0.25),
                PathPoint::Face(point(topo, 2)),
            ],
            vec![
                PathPoint::Vertex(topo.origin(h)),
                on(h, 0.5),
                PathPoint::Vertex(topo.dest(h.next())),
            ],
            vec![PathPoint::Face(point(topo, 3))],
            vec![],
        ];
        for case in cases {
            let mut points = case.clone();
            retracer.retrace(topo, pos, &mut points, [false; 2]);
            assert_eq!(points, case);
        }
    }
}
