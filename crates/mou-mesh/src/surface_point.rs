//! A point on the surface: a face and barycentric coordinates in it.
//!
//! **Coordinates** (decision D16). With `v0, v1, v2` the vertices of the face,
//! `p = (1 - u - v) * v0 + u * v1 + v * v2`. In the `[wa, wb, wc]` form of
//! `mou-math`, `uv = [wb, wc]`. A point follows its face through any change of
//! the positions: this is what keeps a line attached to the body across sizes.
//!
//! **Canonical form.** A barycentric coordinate below [`BARY_SNAP`] is exactly
//! zero. "On a vertex", "on an edge" and "inside the face" are then explicit
//! states that can be read with comparisons to zero, and a point near an edge
//! cannot be on it for one caller and beside it for another.
//!
//! The first coordinate is implicit, and `1 - u - v` computed in `f32` is not
//! exactly zero for most points with `u + v = 1`. Two conventions fix that:
//! - the weight of `v0` is always evaluated as `(1 - v) - u`;
//! - a canonical point on the side `v1`-`v2` stores `u = fl(1 - v)`.
//!
//! Together they make that weight exactly `0.0` on that side (the two operands
//! of the subtraction are the same float).

use crate::ids::{EdgeId, FaceId, HalfEdgeId, VertexId};
use crate::topology::Topology;
use glam::Vec3A;
use mou_math::tol::BARY_SNAP;

/// A point on the surface. See the [module docs](self).
///
/// The fields are public and can hold anything: [`SurfacePoint::new`] is the
/// checked constructor, [`SurfacePoint::is_on`] the check against a topology.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SurfacePoint {
    pub face: FaceId,
    pub uv: [f32; 2],
}

/// The mesh element a surface point lies on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Location {
    Vertex(VertexId),
    /// Strictly inside an edge; `t` runs from the origin (0) to the
    /// destination (1) of the half-edge that names the edge
    /// ([`Topology::edge_vertices`]).
    Edge {
        edge: EdgeId,
        t: f32,
    },
    /// Strictly inside the face.
    Face(FaceId),
}

/// Where a canonical point sits in its own face.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Local {
    /// On the vertex at this corner.
    Corner(u8),
    /// On the half-edge that leaves `corner`, at parameter `s` from its
    /// origin; strictly between the two ends.
    Side {
        corner: u8,
        s: f32,
    },
    Interior,
}

impl SurfacePoint {
    /// A point of `face`, in canonical form.
    ///
    /// `None` if `uv` is not finite or is outside the triangle by more than
    /// [`BARY_SNAP`] (the slack absorbs the rounding of whoever computed it).
    pub fn new(face: FaceId, uv: [f32; 2]) -> Option<Self> {
        let point = Self { face, uv };
        point.has_valid_uv().then(|| point.canonical())
    }

    /// The point at parameter `s` (clamped to `[0, 1]`) along the half-edge `h`,
    /// expressed in the face of `h`; canonical. `s = 0` is the origin of `h`.
    pub fn on_halfedge(h: HalfEdgeId, s: f32) -> Self {
        // Not `clamp`, which returns NaN for NaN: `max` then `min` sends it to 0.
        #[allow(clippy::manual_clamp)]
        let s = s.max(0.0).min(1.0);
        // The ends are decided here, on `s` itself, and not left to
        // `canonical`. From corner 1 the point is `[1 - s, s]`: with `s` a few
        // bits under the snap the second coordinate is dropped and the first
        // stays, and what it lacks to be 1 is `s` rounded to a multiple of
        // 2^-24, which can land on or above the snap: the point would sit
        // inside the edge v0-v1, beside the one asked for.
        let s = if s < BARY_SNAP {
            0.0
        } else if 1.0 - s < BARY_SNAP {
            1.0
        } else {
            s
        };
        let uv = match h.corner() {
            0 => [s, 0.0],
            1 => [1.0 - s, s],
            _ => [0.0, 1.0 - s],
        };
        Self { face: h.face(), uv }.canonical()
    }

    /// The vertex `v` as a surface point, in the first face of its fan.
    pub fn at_vertex(topo: &Topology, v: VertexId) -> Self {
        Self::on_halfedge(topo.vertex_halfedge(v), 0.0)
    }

    /// The three barycentric coordinates `[w0, w1, w2] = [1 - u - v, u, v]`.
    /// For a canonical point each is either exactly 0 or at least [`BARY_SNAP`].
    #[inline]
    pub fn barycentric(&self) -> [f32; 3] {
        let [u, v] = self.uv;
        // This order of evaluation is part of the canonical form (module docs).
        [(1.0 - v) - u, u, v]
    }

    /// The canonical form of the point: coordinates below [`BARY_SNAP`] become
    /// exactly zero, and the point is brought inside the triangle.
    ///
    /// Idempotent. Total: a point outside the triangle is clamped onto it and
    /// non-finite coordinates count as zero, so the result is always a valid
    /// canonical point. A point accepted by [`SurfacePoint::new`] moves by less
    /// than `4 * BARY_SNAP` in each coordinate.
    #[must_use]
    pub fn canonical(self) -> Self {
        // `x >= BARY_SNAP` is false for NaN, which therefore becomes 0.
        let snap = |x: f32| if x >= BARY_SNAP { x.min(1.0) } else { 0.0 };
        let u = snap(self.uv[0]);
        let v = snap(self.uv[1]);
        let w0 = (1.0 - v) - u;
        if w0 >= BARY_SNAP {
            return Self {
                face: self.face,
                uv: [u, v],
            };
        }
        // On the side v1-v2, or beyond it: `w0` is what `u + v` lacks to be 1
        // (negative beyond the side). Give half of it to each coordinate and
        // store the point as `v` alone, with `u = fl(1 - v)`.
        //
        // Idempotence: for a point already in this form `w0` is exactly 0,
        // `v` does not move, and the same two comparisons give the same result.
        let v = (v + 0.5 * w0).clamp(0.0, 1.0);
        let u = 1.0 - v;
        let uv = if v < BARY_SNAP {
            [1.0, 0.0]
        } else if u < BARY_SNAP {
            [0.0, 1.0]
        } else {
            [u, v]
        };
        Self {
            face: self.face,
            uv,
        }
    }

    /// Whether the point is already in canonical form.
    pub fn is_canonical(&self) -> bool {
        let c = self.canonical();
        // Bit comparison: NaN is not canonical, and neither is -0.0.
        c.uv[0].to_bits() == self.uv[0].to_bits() && c.uv[1].to_bits() == self.uv[1].to_bits()
    }

    /// Whether the point is a point of `topo`: its face exists and its
    /// coordinates are finite and inside the triangle (within [`BARY_SNAP`]).
    /// The check to run on points that come from a document.
    pub fn is_on(&self, topo: &Topology) -> bool {
        self.face.0 < topo.face_count() && self.has_valid_uv()
    }

    /// Vertex, edge or face the point lies on, read from its canonical form.
    ///
    /// Total: if the face is not in `topo` the answer is `Location::Face` of
    /// that face (check with [`SurfacePoint::is_on`] first).
    pub fn location(&self, topo: &Topology) -> Location {
        if self.face.0 >= topo.face_count() {
            return Location::Face(self.face);
        }
        match self.local() {
            Local::Corner(corner) => {
                Location::Vertex(topo.face_vertices(self.face)[usize::from(corner)])
            }
            Local::Side { corner, s } => {
                let h = topo.halfedge(self.face, corner);
                let edge = topo.edge(h);
                let t = if edge.halfedge() == h { s } else { 1.0 - s };
                Location::Edge { edge, t }
            }
            Local::Interior => Location::Face(self.face),
        }
    }

    /// Position of the point on the mesh with vertex positions `pos`.
    ///
    /// The plain weighted sum of the stored coordinates, in `f32`: for a
    /// canonical point on a vertex it is that vertex's position bit for bit.
    ///
    /// Total: NaN if the face is not in `topo` or `pos` is too short.
    #[inline]
    pub fn position(&self, topo: &Topology, pos: &[Vec3A]) -> Vec3A {
        let Some([a, b, c]) = topo.face_positions(self.face, pos) else {
            return Vec3A::NAN;
        };
        let [w0, w1, w2] = self.barycentric();
        a * w0 + b * w1 + c * w2
    }

    /// Where the canonical form of the point sits in its face.
    pub(crate) fn local(&self) -> Local {
        let [w0, w1, w2] = self.canonical().barycentric();
        match (w0 > 0.0, w1 > 0.0, w2 > 0.0) {
            // All three zero cannot happen (they sum to 1); any answer will do.
            (_, false, false) => Local::Corner(0),
            (false, true, false) => Local::Corner(1),
            (false, false, true) => Local::Corner(2),
            (true, true, false) => Local::Side { corner: 0, s: w1 },
            (false, true, true) => Local::Side { corner: 1, s: w2 },
            (true, false, true) => Local::Side { corner: 2, s: w0 },
            (true, true, true) => Local::Interior,
        }
    }

    /// Finite and inside the triangle, within [`BARY_SNAP`]. Every comparison
    /// is false for NaN; an infinite coordinate fails one of the three.
    fn has_valid_uv(&self) -> bool {
        let [u, v] = self.uv;
        u >= -BARY_SNAP && v >= -BARY_SNAP && u + v <= 1.0 + BARY_SNAP
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const F: FaceId = FaceId(0);

    fn canon(u: f32, v: f32) -> [f32; 2] {
        SurfacePoint {
            face: F,
            uv: [u, v],
        }
        .canonical()
        .uv
    }

    fn local(u: f32, v: f32) -> Local {
        SurfacePoint {
            face: F,
            uv: [u, v],
        }
        .local()
    }

    #[test]
    #[allow(clippy::float_cmp)]
    fn corners_are_exact() {
        assert_eq!(canon(0.0, 0.0), [0.0, 0.0]);
        assert_eq!(canon(1.0, 0.0), [1.0, 0.0]);
        assert_eq!(canon(0.0, 1.0), [0.0, 1.0]);
        assert_eq!(local(0.0, 0.0), Local::Corner(0));
        assert_eq!(local(1.0, 0.0), Local::Corner(1));
        assert_eq!(local(0.0, 1.0), Local::Corner(2));
    }

    #[test]
    #[allow(clippy::float_cmp)]
    fn coordinates_under_the_snap_become_zero() {
        let half = BARY_SNAP * 0.5;
        // Near v0, v1, v2.
        assert_eq!(canon(half, half), [0.0, 0.0]);
        assert_eq!(canon(1.0 - half, 0.0), [1.0, 0.0]);
        assert_eq!(canon(1.0 - half, half * 0.5), [1.0, 0.0]);
        assert_eq!(canon(0.0, 1.0 - half), [0.0, 1.0]);
        assert_eq!(canon(half * 0.5, 1.0 - half), [0.0, 1.0]);
        // Near the three sides.
        assert_eq!(canon(0.3, half), [0.3, 0.0]);
        assert_eq!(canon(half, 0.3), [0.0, 0.3]);
        let [u, v] = canon(0.3, 0.7 - half);
        assert_eq!((1.0 - v) - u, 0.0);
        assert!((u - 0.3).abs() < BARY_SNAP && (v - 0.7).abs() < BARY_SNAP);
    }

    #[test]
    fn coordinates_at_the_snap_are_kept() {
        assert_eq!(
            local(BARY_SNAP, 0.3),
            Local::Interior,
            "the threshold is inclusive"
        );
        assert_eq!(local(0.3, BARY_SNAP), Local::Interior);
        assert!(matches!(local(0.3, 0.7 - 2.0 * BARY_SNAP), Local::Interior));
    }

    #[test]
    #[allow(clippy::float_cmp)]
    fn sides_report_the_parameter_along_their_half_edge() {
        assert_eq!(local(0.25, 0.0), Local::Side { corner: 0, s: 0.25 });
        assert_eq!(local(0.75, 0.25), Local::Side { corner: 1, s: 0.25 });
        assert_eq!(local(0.0, 0.75), Local::Side { corner: 2, s: 0.25 });
        // Built from the half-edge, read back the same.
        for corner in 0..3_u8 {
            let h = HalfEdgeId(u32::from(corner));
            for s in [0.125_f32, 0.3, 0.5, 0.9, 1.0 - 2.0 * BARY_SNAP] {
                let Local::Side { corner: c, s: got } = SurfacePoint::on_halfedge(h, s).local()
                else {
                    panic!("corner {corner}, s {s}: not on a side");
                };
                assert_eq!(c, corner);
                assert!((got - s).abs() <= 2.0 * f32::EPSILON, "{got} vs {s}");
            }
            assert_eq!(
                SurfacePoint::on_halfedge(h, 0.0).local(),
                Local::Corner(corner)
            );
            assert_eq!(
                SurfacePoint::on_halfedge(h, 1.0).local(),
                Local::Corner((corner + 1) % 3)
            );
            assert_eq!(
                SurfacePoint::on_halfedge(h, f32::NAN).local(),
                Local::Corner(corner)
            );
        }
    }

    /// From corner 1, `[1 - s, s]` with `s` just under the snap used to keep
    /// `1 - s` and land inside the edge before (found by M3-T10).
    #[test]
    fn a_parameter_just_under_the_snap_is_the_origin_of_its_half_edge() {
        for corner in 0..3_u8 {
            let h = HalfEdgeId(u32::from(corner));
            let mut s = BARY_SNAP;
            for _ in 0..4096 {
                s = f32::from_bits(s.to_bits() - 1);
                assert_eq!(
                    SurfacePoint::on_halfedge(h, s).local(),
                    Local::Corner(corner),
                    "corner {corner}, s = {s:e}"
                );
                let far = SurfacePoint::on_halfedge(h, 1.0 - s).local();
                assert!(
                    far == Local::Corner((corner + 1) % 3)
                        || matches!(far, Local::Side { corner: c, .. } if c == corner),
                    "corner {corner}, s = 1 - {s:e}: {far:?}"
                );
            }
        }
    }

    /// The case that makes the storage convention necessary: for these values
    /// `1 - u - v` is not zero in `f32` when evaluated in the other order.
    #[test]
    #[allow(clippy::float_cmp)]
    fn side_opposite_to_v0_has_an_exactly_zero_weight() {
        let mut other_order_fails = false;
        for i in 1..1000_u16 {
            let v = f32::from(i) / 1000.0;
            let p = SurfacePoint::on_halfedge(HalfEdgeId(1), v);
            let [w0, w1, w2] = p.barycentric();
            assert_eq!(w0, 0.0, "v = {v}");
            assert!(w1 >= BARY_SNAP && w2 >= BARY_SNAP);
            assert!(p.is_canonical());
            other_order_fails |= (1.0 - p.uv[0]) - p.uv[1] != 0.0;
        }
        assert!(
            other_order_fails,
            "the case is meant to defeat the naive order"
        );
    }

    #[test]
    #[allow(clippy::float_cmp)]
    fn points_outside_are_clamped_onto_the_triangle() {
        assert_eq!(canon(-3.0, -2.0), [0.0, 0.0]);
        assert_eq!(canon(5.0, -2.0), [1.0, 0.0]);
        assert_eq!(canon(-1.0, 7.0), [0.0, 1.0]);
        assert_eq!(canon(1.0, 1.0), [0.5, 0.5]);
        assert_eq!(canon(f32::NAN, 0.25), [0.0, 0.25]);
        assert_eq!(canon(f32::NAN, f32::NAN), [0.0, 0.0]);
        assert_eq!(canon(f32::INFINITY, 0.0), [1.0, 0.0]);
        assert_eq!(canon(f32::NEG_INFINITY, f32::INFINITY), [0.0, 1.0]);
    }

    #[test]
    fn new_rejects_what_is_not_in_the_triangle() {
        assert!(SurfacePoint::new(F, [0.2, 0.3]).is_some());
        assert!(SurfacePoint::new(F, [-0.5 * BARY_SNAP, 0.3]).is_some());
        assert!(SurfacePoint::new(F, [0.5, 0.5 + 0.5 * BARY_SNAP]).is_some());
        assert!(SurfacePoint::new(F, [-2.0 * BARY_SNAP, 0.3]).is_none());
        assert!(SurfacePoint::new(F, [0.3, -2.0 * BARY_SNAP]).is_none());
        assert!(SurfacePoint::new(F, [0.5, 0.5 + 2.0 * BARY_SNAP]).is_none());
        assert!(SurfacePoint::new(F, [f32::NAN, 0.0]).is_none());
        assert!(SurfacePoint::new(F, [0.0, f32::NAN]).is_none());
        assert!(SurfacePoint::new(F, [f32::INFINITY, 0.0]).is_none());
        assert!(SurfacePoint::new(F, [f32::NEG_INFINITY, f32::INFINITY]).is_none());
    }

    #[test]
    fn negative_zero_is_not_canonical() {
        let p = SurfacePoint {
            face: F,
            uv: [-0.0, 0.5],
        };
        assert!(!p.is_canonical());
        assert!(p.canonical().is_canonical());
        assert!(
            !SurfacePoint {
                face: F,
                uv: [f32::NAN, 0.5]
            }
            .is_canonical()
        );
    }
}
