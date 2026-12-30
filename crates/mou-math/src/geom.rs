//! Rays, boxes and the elementary queries behind picking and snapping.
//!
//! Barycentric coordinates are always returned as `[wa, wb, wc]`, the weights of
//! the three vertices in the order they were passed: `p = wa*a + wb*b + wc*c`.
//! In the `(u, v)` form of a surface point (decision D16), `u = wb`, `v = wc`.

use glam::{DVec2, Vec3A};

/// Squared sine of the smallest corner angle under which a triangle is treated
/// as a segment by [`closest_point_on_triangle`]: an aspect ratio of 1e5, about
/// a hundred times the noise of an `f32` cross product.
const DEGENERATE_SIN2: f32 = 1e-10;

/// Half-line `origin + t * dir`, `t >= 0`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ray {
    pub origin: Vec3A,
    /// Unit length, so that `t` is a distance in mm. Zero marks a degenerate
    /// ray, which hits nothing.
    pub dir: Vec3A,
}

impl Ray {
    /// Builds a ray, normalizing `dir` (zero if it cannot be normalized).
    #[inline]
    pub fn new(origin: Vec3A, dir: Vec3A) -> Self {
        Self {
            origin,
            dir: dir.normalize_or_zero(),
        }
    }

    /// Point at parameter `t`.
    #[inline]
    pub fn at(&self, t: f32) -> Vec3A {
        self.origin + self.dir * t
    }
}

/// Axis-aligned box. Empty when `min > max` on some axis.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Aabb {
    pub min: Vec3A,
    pub max: Vec3A,
}

impl Aabb {
    /// The empty box: the neutral element of [`Aabb::union`] and [`Aabb::grow`].
    pub const EMPTY: Self = Self {
        min: Vec3A::INFINITY,
        max: Vec3A::NEG_INFINITY,
    };

    /// Smallest box containing all `points`; [`Aabb::EMPTY`] for no points.
    pub fn from_points(points: &[Vec3A]) -> Self {
        points.iter().fold(Self::EMPTY, |mut b, p| {
            b.grow(*p);
            b
        })
    }

    /// Extends the box to contain `p`.
    #[inline]
    pub fn grow(&mut self, p: Vec3A) {
        self.min = self.min.min(p);
        self.max = self.max.max(p);
    }

    /// Smallest box containing both.
    #[inline]
    #[must_use]
    pub fn union(self, other: Self) -> Self {
        Self {
            min: self.min.min(other.min),
            max: self.max.max(other.max),
        }
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.min.cmpgt(self.max).any()
    }

    /// Centre of the box. Not meaningful for an empty box.
    #[inline]
    pub fn center(&self) -> Vec3A {
        (self.min + self.max) * 0.5
    }

    /// Edge lengths. Not meaningful for an empty box.
    #[inline]
    pub fn size(&self) -> Vec3A {
        self.max - self.min
    }
}

/// Intersection of a ray with the triangle `a`, `b`, `c`, both sides.
///
/// Returns the distance `t >= 0` along the ray and the barycentric coordinates
/// `[wa, wb, wc]` of the hit, or `None`. A ray through an edge or a vertex hits.
/// Degenerate triangles and degenerate rays (zero or non-finite direction) give
/// `None`; nothing panics.
///
/// The test is two-sided: a caller that only wants front faces compares the
/// face normal with the ray direction.
///
/// Method: Woop, Benthin, Wald, "Watertight Ray/Triangle Intersection" (JCGT
/// 2013). The triangle is translated to the ray origin and sheared so that the
/// ray becomes the +z axis; the hit test is then the sign of three 2D edge
/// functions evaluated at the origin. The transform depends on the ray alone, so
/// the two triangles sharing an edge evaluate bit-identical values for that
/// edge, with opposite signs: a ray cannot slip between them, which with
/// Möller-Trumbore it occasionally does. When an edge function is exactly zero
/// it is recomputed in `f64`, where the products of `f32` values are exact.
#[allow(clippy::many_single_char_names, clippy::similar_names)]
pub fn ray_triangle(ray: &Ray, a: Vec3A, b: Vec3A, c: Vec3A) -> Option<(f32, [f32; 3])> {
    // Permutation that makes z the dominant axis of the direction, keeping the
    // winding (swap x and y when the direction is negative along z).
    let d = ray.dir.to_array();
    let abs = ray.dir.abs().to_array();
    let kz = if abs[0] > abs[1] {
        if abs[0] > abs[2] { 0 } else { 2 }
    } else if abs[1] > abs[2] {
        1
    } else {
        2
    };
    let (mut kx, mut ky) = ((kz + 1) % 3, (kz + 2) % 3);
    if d[kz] < 0.0 {
        std::mem::swap(&mut kx, &mut ky);
    }
    let sx = d[kx] / d[kz];
    let sy = d[ky] / d[kz];
    let sz = 1.0 / d[kz];

    let pa = (a - ray.origin).to_array();
    let pb = (b - ray.origin).to_array();
    let pc = (c - ray.origin).to_array();
    let (ax, ay) = (pa[kx] - sx * pa[kz], pa[ky] - sy * pa[kz]);
    let (bx, by) = (pb[kx] - sx * pb[kz], pb[ky] - sy * pb[kz]);
    let (cx, cy) = (pc[kx] - sx * pc[kz], pc[ky] - sy * pc[kz]);

    // Scaled barycentric coordinates: twice the signed areas of the 2D
    // triangles (origin, b, c), (origin, c, a), (origin, a, b).
    let mut u = cx * by - cy * bx;
    let mut v = ax * cy - ay * cx;
    let mut w = bx * ay - by * ax;
    if u == 0.0 || v == 0.0 || w == 0.0 {
        let cross = |p: (f32, f32), q: (f32, f32)| -> f32 {
            let p = DVec2::new(f64::from(p.0), f64::from(p.1));
            let q = DVec2::new(f64::from(q.0), f64::from(q.1));
            // Exact sign; narrowing can at worst turn a tiny value into zero,
            // which counts as "on the edge" and therefore as a hit.
            #[allow(clippy::cast_possible_truncation)]
            {
                p.perp_dot(q) as f32
            }
        };
        u = -cross((cx, cy), (bx, by));
        v = -cross((ax, ay), (cx, cy));
        w = -cross((bx, by), (ax, ay));
    }
    // Outside when the three signs disagree (zero agrees with both).
    if (u < 0.0 || v < 0.0 || w < 0.0) && (u > 0.0 || v > 0.0 || w > 0.0) {
        return None;
    }
    let det = u + v + w;
    if det == 0.0 {
        return None; // edge-on or zero-area triangle
    }
    let inv_det = 1.0 / det;
    let t = (u * (sz * pa[kz]) + v * (sz * pb[kz]) + w * (sz * pc[kz])) * inv_det;
    // NaN (degenerate ray) fails `is_finite`.
    if !t.is_finite() || t < 0.0 {
        return None;
    }
    Some((t, [u * inv_det, v * inv_det, w * inv_det]))
}

/// Point of the triangle `a`, `b`, `c` closest to `p`, with its barycentric
/// coordinates `[wa, wb, wc]`.
///
/// The coordinates are canonical: exactly `[1, 0, 0]` (or a permutation) when
/// the closest point is a vertex, and an exact `0.0` for the opposite vertex
/// when it is on an edge. Degenerate triangles (zero area, coincident
/// vertices) are handled as the segment or point they are.
///
/// Method: Ericson, "Real-Time Collision Detection" (2005), section 5.1.5:
/// classify `p` in the Voronoi regions of the three vertices, the three edges
/// and the face, using only dot products; no square roots, and a division only
/// in the region that needs it.
#[allow(clippy::many_single_char_names, clippy::similar_names)]
pub fn closest_point_on_triangle(p: Vec3A, a: Vec3A, b: Vec3A, c: Vec3A) -> (Vec3A, [f32; 3]) {
    let ab = b - a;
    let ac = c - a;

    // |ab x ac|^2 = |ab|^2 |ac|^2 sin^2(A). Below the threshold the region
    // tests are decided by rounding noise: use the edges alone. The check is
    // done for the corners at a and at b, so a needle is caught wherever its
    // short edge is. (`!(x > y)` also sends NaN to the fallback.)
    let n2 = ab.cross(ac).length_squared();
    let ab2 = ab.length_squared();
    let ac2 = ac.length_squared();
    let bc2 = (c - b).length_squared();
    let sound = n2 > DEGENERATE_SIN2 * ab2 * ac2 && n2 > DEGENERATE_SIN2 * ab2 * bc2;
    if !sound {
        return closest_on_edges(p, a, b, c);
    }

    let ap = p - a;
    let d1 = ab.dot(ap);
    let d2 = ac.dot(ap);
    if d1 <= 0.0 && d2 <= 0.0 {
        return (a, [1.0, 0.0, 0.0]);
    }

    let bp = p - b;
    let d3 = ab.dot(bp);
    let d4 = ac.dot(bp);
    if d3 >= 0.0 && d4 <= d3 {
        return (b, [0.0, 1.0, 0.0]);
    }

    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let t = unit_ratio(d1, d1 - d3);
        return (a + ab * t, [1.0 - t, t, 0.0]);
    }

    let cp = p - c;
    let d5 = ab.dot(cp);
    let d6 = ac.dot(cp);
    if d6 >= 0.0 && d5 <= d6 {
        return (c, [0.0, 0.0, 1.0]);
    }

    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let t = unit_ratio(d2, d2 - d6);
        return (a + ac * t, [1.0 - t, 0.0, t]);
    }

    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        let t = unit_ratio(d4 - d3, (d4 - d3) + (d5 - d6));
        return (b + (c - b) * t, [0.0, 1.0 - t, t]);
    }

    // Inside the face: va, vb, vc are all positive here.
    let denom = va + vb + vc;
    if denom > 0.0 && denom.is_finite() {
        let v = vb / denom;
        let w = vc / denom;
        (a + ab * v + ac * w, [1.0 - v - w, v, w])
    } else {
        closest_on_edges(p, a, b, c)
    }
}

/// `num / den` clamped to `[0, 1]`; 0 when the ratio is undefined.
#[inline]
fn unit_ratio(num: f32, den: f32) -> f32 {
    if den > 0.0 {
        (num / den).clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// Closest point on the boundary of the triangle: the best of the three edges.
/// Used for triangles too thin to have a meaningful interior.
#[allow(clippy::many_single_char_names)]
fn closest_on_edges(p: Vec3A, a: Vec3A, b: Vec3A, c: Vec3A) -> (Vec3A, [f32; 3]) {
    let on_edge = |from: Vec3A, to: Vec3A| -> (Vec3A, f32, f32) {
        let e = to - from;
        let t = unit_ratio(e.dot(p - from), e.length_squared());
        let q = from + e * t;
        (q, t, q.distance_squared(p))
    };
    let (q_ab, t_ab, d_ab) = on_edge(a, b);
    let (q_bc, t_bc, d_bc) = on_edge(b, c);
    let (q_ca, t_ca, d_ca) = on_edge(c, a);
    // Comparisons written so that NaN distances fall through to the first edge.
    if d_bc < d_ab && d_bc <= d_ca {
        (q_bc, [0.0, 1.0 - t_bc, t_bc])
    } else if d_ca < d_ab {
        (q_ca, [t_ca, 0.0, 1.0 - t_ca])
    } else {
        (q_ab, [1.0 - t_ab, t_ab, 0.0])
    }
}

/// Closest approach between a ray and the segment `a`-`b`.
///
/// Returns `(t, s, distance)`: the closest points are `ray.at(t)` with `t >= 0`
/// and `a + s * (b - a)` with `s` in `[0, 1]`. A zero-length segment is treated
/// as a point; for a segment parallel to the ray any closest pair is valid and
/// the one nearest to the ray origin is returned.
///
/// Method: Ericson, "Real-Time Collision Detection" (2005), section 5.1.9
/// (closest points of two segments), with the first segment unbounded on one
/// side: solve the unconstrained 2x2 problem, clamp `t`, recompute `s` for that
/// `t`, clamp it, and recompute `t` if `s` was clamped. The squared distance is
/// convex in `(t, s)`, so this sequence of clamps reaches the constrained minimum.
#[allow(clippy::many_single_char_names)]
pub fn closest_ray_segment(ray: &Ray, a: Vec3A, b: Vec3A) -> (f32, f32, f32) {
    let d1 = ray.dir;
    let d2 = b - a;
    let r = ray.origin - a;
    let dd = d1.length_squared(); // 1 for a proper ray, 0 for a degenerate one
    let e = d2.length_squared();
    let c = d1.dot(r);
    let f = d2.dot(r);

    // Parameter on the ray closest to a fixed point of the segment, given
    // `num = dir . (point - origin)`.
    let ray_param = |num: f32| if dd > 0.0 { (num / dd).max(0.0) } else { 0.0 };

    let (t, s) = if e > 0.0 {
        let bb = d1.dot(d2);
        // denom = |d1|^2 |d2|^2 sin^2(angle) >= 0; zero when parallel.
        let denom = dd * e - bb * bb;
        let t0 = if denom > f32::EPSILON * dd * e {
            ((bb * f - c * e) / denom).max(0.0)
        } else {
            0.0
        };
        let s0 = (bb * t0 + f) / e;
        if s0 < 0.0 {
            (ray_param(-c), 0.0)
        } else if s0 > 1.0 {
            (ray_param(bb - c), 1.0)
        } else {
            (t0, s0)
        }
    } else {
        (ray_param(-c), 0.0)
    };

    let distance = ray.at(t).distance(a + d2 * s);
    (t, s, distance)
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Quat;
    use proptest::prelude::*;

    const A: Vec3A = Vec3A::new(0.0, 0.0, 0.0);
    const B: Vec3A = Vec3A::new(4.0, 0.0, 0.0);
    const C: Vec3A = Vec3A::new(0.0, 4.0, 0.0);

    fn down_at(x: f32, y: f32) -> Ray {
        Ray::new(Vec3A::new(x, y, 5.0), -Vec3A::Z)
    }

    fn assert_bary(got: [f32; 3], want: [f32; 3], eps: f32) {
        for i in 0..3 {
            assert!((got[i] - want[i]).abs() <= eps, "{got:?} vs {want:?}");
        }
    }

    fn combine(w: [f32; 3], a: Vec3A, b: Vec3A, c: Vec3A) -> Vec3A {
        a * w[0] + b * w[1] + c * w[2]
    }

    // ---- Ray and Aabb ----

    #[test]
    fn ray_new_normalizes() {
        let ray = Ray::new(Vec3A::ONE, Vec3A::new(0.0, 0.0, -7.0));
        assert_eq!(ray.dir, -Vec3A::Z);
        assert_eq!(ray.at(2.0), Vec3A::new(1.0, 1.0, -1.0));
        assert_eq!(Ray::new(Vec3A::ONE, Vec3A::ZERO).dir, Vec3A::ZERO);
    }

    #[test]
    fn aabb_basics() {
        assert!(Aabb::EMPTY.is_empty());
        assert!(Aabb::from_points(&[]).is_empty());
        let b = Aabb::from_points(&[A, B, C, Vec3A::new(1.0, 1.0, -2.0)]);
        assert!(!b.is_empty());
        assert_eq!(b.min, Vec3A::new(0.0, 0.0, -2.0));
        assert_eq!(b.max, Vec3A::new(4.0, 4.0, 0.0));
        assert_eq!(b.center(), Vec3A::new(2.0, 2.0, -1.0));
        assert_eq!(b.size(), Vec3A::new(4.0, 4.0, 2.0));
        assert_eq!(b.union(Aabb::EMPTY), b);
        let single = Aabb::from_points(&[B]);
        assert!(!single.is_empty());
        assert_eq!(single.union(b), b);
    }

    // ---- ray_triangle ----

    #[test]
    fn ray_hits_the_interior() {
        let (t, w) = ray_triangle(&down_at(1.0, 1.0), A, B, C).expect("hit");
        assert!((t - 5.0).abs() < 1e-6);
        assert_bary(w, [0.5, 0.25, 0.25], 1e-6);
    }

    #[test]
    fn ray_hits_both_sides() {
        let from_below = Ray::new(Vec3A::new(1.0, 1.0, -3.0), Vec3A::Z);
        let (t, w) = ray_triangle(&from_below, A, B, C).expect("hit");
        assert!((t - 3.0).abs() < 1e-6);
        assert_bary(w, [0.5, 0.25, 0.25], 1e-6);
        // Same triangle with the opposite winding.
        let (t, w) = ray_triangle(&down_at(1.0, 1.0), A, C, B).expect("hit");
        assert!((t - 5.0).abs() < 1e-6);
        assert_bary(w, [0.5, 0.25, 0.25], 1e-6);
    }

    #[test]
    fn ray_through_vertices_and_edges_hits() {
        for (x, y, want) in [
            (0.0, 0.0, [1.0, 0.0, 0.0]),
            (4.0, 0.0, [0.0, 1.0, 0.0]),
            (0.0, 4.0, [0.0, 0.0, 1.0]),
            (2.0, 0.0, [0.5, 0.5, 0.0]),
            (0.0, 1.0, [0.75, 0.0, 0.25]),
            (2.0, 2.0, [0.0, 0.5, 0.5]),
        ] {
            let (t, w) = ray_triangle(&down_at(x, y), A, B, C).expect("boundary counts as hit");
            assert!((t - 5.0).abs() < 1e-6);
            assert_bary(w, want, 1e-6);
        }
    }

    #[test]
    fn ray_misses() {
        // Outside, on each side.
        assert!(ray_triangle(&down_at(-0.01, 1.0), A, B, C).is_none());
        assert!(ray_triangle(&down_at(1.0, -0.01), A, B, C).is_none());
        assert!(ray_triangle(&down_at(2.01, 2.01), A, B, C).is_none());
        // Triangle behind the origin.
        let away = Ray::new(Vec3A::new(1.0, 1.0, 5.0), Vec3A::Z);
        assert!(ray_triangle(&away, A, B, C).is_none());
        // Parallel to the plane, above it and inside it.
        let above = Ray::new(Vec3A::new(-1.0, 1.0, 1.0), Vec3A::X);
        assert!(ray_triangle(&above, A, B, C).is_none());
        let in_plane = Ray::new(Vec3A::new(-1.0, 1.0, 0.0), Vec3A::X);
        assert!(ray_triangle(&in_plane, A, B, C).is_none());
    }

    #[test]
    fn oblique_ray_matches_the_plane_intersection() {
        let origin = Vec3A::new(-3.0, 7.0, 6.0);
        let target = Vec3A::new(1.0, 2.0, 0.0);
        let ray = Ray::new(origin, target - origin);
        let (t, w) = ray_triangle(&ray, A, B, C).expect("hit");
        assert!((t - origin.distance(target)).abs() < 1e-5);
        assert_bary(w, [0.25, 0.25, 0.5], 1e-6);
    }

    #[test]
    fn degenerate_triangles_and_rays_do_not_panic() {
        let rays = [
            down_at(1.0, 1.0),
            down_at(0.0, 0.0),
            Ray::new(Vec3A::new(-5.0, 0.0, 0.0), Vec3A::X), // along the collinear points
            Ray {
                origin: Vec3A::ZERO,
                dir: Vec3A::ZERO,
            },
            Ray {
                origin: Vec3A::ZERO,
                dir: Vec3A::NAN,
            },
            Ray {
                origin: Vec3A::NAN,
                dir: Vec3A::X,
            },
        ];
        let triangles = [
            (A, A, A),
            (A, B, B),
            (A, B, A),
            (A, B, Vec3A::new(2.0, 0.0, 0.0)), // collinear
            (A, B, Vec3A::NAN),
            (A, B, Vec3A::INFINITY),
        ];
        for ray in &rays {
            for (a, b, c) in triangles {
                if let Some((t, w)) = ray_triangle(ray, a, b, c) {
                    assert!(t.is_finite() && t >= 0.0);
                    assert!(w.iter().all(|x| !x.is_nan()));
                }
            }
            // A proper triangle with a degenerate ray is a miss.
            if ray.dir.is_nan() || ray.dir == Vec3A::ZERO || ray.origin.is_nan() {
                assert!(ray_triangle(ray, A, B, C).is_none());
            }
        }
        // Zero-area triangles are never hit by a ray that is not inside their line.
        assert!(ray_triangle(&down_at(1.0, 1.0), A, B, Vec3A::new(2.0, 0.0, 0.0)).is_none());
        assert!(ray_triangle(&down_at(0.0, 0.0), A, A, A).is_none());
    }

    // ---- closest_point_on_triangle ----

    #[test]
    fn closest_point_in_every_region() {
        // (query, expected point, expected barycentric coordinates)
        let cases = [
            // Face, from above and from below.
            (
                Vec3A::new(1.0, 1.0, 3.0),
                Vec3A::new(1.0, 1.0, 0.0),
                [0.5, 0.25, 0.25],
            ),
            (
                Vec3A::new(1.0, 2.0, -9.0),
                Vec3A::new(1.0, 2.0, 0.0),
                [0.25, 0.25, 0.5],
            ),
            // Vertex regions.
            (Vec3A::new(-1.0, -2.0, 1.0), A, [1.0, 0.0, 0.0]),
            (Vec3A::new(6.0, -1.0, 0.0), B, [0.0, 1.0, 0.0]),
            (Vec3A::new(-0.5, 7.0, -2.0), C, [0.0, 0.0, 1.0]),
            // Edge regions.
            (
                Vec3A::new(1.0, -3.0, 2.0),
                Vec3A::new(1.0, 0.0, 0.0),
                [0.75, 0.25, 0.0],
            ),
            (
                Vec3A::new(-2.0, 3.0, 0.0),
                Vec3A::new(0.0, 3.0, 0.0),
                [0.25, 0.0, 0.75],
            ),
            (
                Vec3A::new(4.0, 4.0, 1.0),
                Vec3A::new(2.0, 2.0, 0.0),
                [0.0, 0.5, 0.5],
            ),
            // Exactly on a vertex, on an edge, in the face.
            (A, A, [1.0, 0.0, 0.0]),
            (B, B, [0.0, 1.0, 0.0]),
            (C, C, [0.0, 0.0, 1.0]),
            (
                Vec3A::new(2.0, 0.0, 0.0),
                Vec3A::new(2.0, 0.0, 0.0),
                [0.5, 0.5, 0.0],
            ),
            (
                Vec3A::new(0.0, 1.0, 0.0),
                Vec3A::new(0.0, 1.0, 0.0),
                [0.75, 0.0, 0.25],
            ),
            (
                Vec3A::new(3.0, 1.0, 0.0),
                Vec3A::new(3.0, 1.0, 0.0),
                [0.0, 0.75, 0.25],
            ),
            (
                Vec3A::new(1.0, 1.0, 0.0),
                Vec3A::new(1.0, 1.0, 0.0),
                [0.5, 0.25, 0.25],
            ),
        ];
        for (p, want_q, want_w) in cases {
            let (q, w) = closest_point_on_triangle(p, A, B, C);
            assert!(q.distance(want_q) < 1e-6, "{p}: {q} vs {want_q}");
            assert_bary(w, want_w, 1e-6);
        }
    }

    /// On vertices and edges the vanishing coordinates are exact zeros, so the
    /// "on vertex / on edge / in face" state can be read off without a tolerance.
    #[test]
    #[allow(clippy::float_cmp)]
    fn closest_point_coordinates_are_canonical() {
        let (_, w) = closest_point_on_triangle(Vec3A::new(-1.0, -2.0, 1.0), A, B, C);
        assert_eq!(w, [1.0, 0.0, 0.0]);
        let (_, w) = closest_point_on_triangle(Vec3A::new(1.3, -3.0, 2.0), A, B, C);
        assert!(w[2] == 0.0 && w[0] > 0.0 && w[1] > 0.0);
        let (_, w) = closest_point_on_triangle(Vec3A::new(-2.0, 3.1, 0.0), A, B, C);
        assert!(w[1] == 0.0 && w[0] > 0.0 && w[2] > 0.0);
        let (_, w) = closest_point_on_triangle(Vec3A::new(4.0, 4.5, 1.0), A, B, C);
        assert!(w[0] == 0.0 && w[1] > 0.0 && w[2] > 0.0);
    }

    #[test]
    fn closest_point_on_degenerate_triangles() {
        let p = Vec3A::new(1.0, 3.0, 0.0);
        // A single point.
        let (q, w) = closest_point_on_triangle(p, B, B, B);
        assert_eq!(q, B);
        assert!((w.iter().sum::<f32>() - 1.0).abs() < 1e-6);
        // Two coincident vertices, in each position: the segment A-B.
        for (a, b, c) in [
            (A, A, B),
            (A, B, A),
            (B, A, A),
            (A, B, B),
            (B, B, A),
            (B, A, B),
        ] {
            let (q, w) = closest_point_on_triangle(p, a, b, c);
            assert!(q.distance(Vec3A::new(1.0, 0.0, 0.0)) < 1e-6, "{q}");
            assert!(combine(w, a, b, c).distance(q) < 1e-6);
            assert!(w.iter().all(|x| (0.0..=1.0).contains(x)));
        }
        // Collinear, with the third vertex inside or outside the other two.
        let mid = Vec3A::new(2.0, 0.0, 0.0);
        let far = Vec3A::new(10.0, 0.0, 0.0);
        for (a, b, c) in [
            (A, B, mid),
            (A, mid, B),
            (mid, A, B),
            (A, B, far),
            (far, A, B),
        ] {
            for px in [-3.0, 1.0, 3.0, 7.0, 12.0] {
                let p = Vec3A::new(px, 2.0, -1.0);
                let hi = a.x.max(b.x).max(c.x);
                let want = Vec3A::new(px.clamp(0.0, hi), 0.0, 0.0);
                let (q, w) = closest_point_on_triangle(p, a, b, c);
                assert!(q.distance(want) < 1e-5, "{p}: {q} vs {want}");
                assert!(combine(w, a, b, c).distance(q) < 1e-5);
            }
        }
        // A needle: 1000 mm long, 1 µm wide.
        let tip = Vec3A::new(1000.0, 0.0, 0.0);
        let side = Vec3A::new(0.0, 1e-3, 0.0);
        let (q, _) = closest_point_on_triangle(Vec3A::new(400.0, 50.0, 0.0), A, tip, side);
        assert!(q.distance(Vec3A::new(400.0, 0.0, 0.0)) < 2e-3, "{q}");
        // Non-finite input: no panic.
        let _ = closest_point_on_triangle(Vec3A::NAN, A, B, C);
        let _ = closest_point_on_triangle(p, A, Vec3A::NAN, C);
        let _ = closest_point_on_triangle(p, A, B, Vec3A::INFINITY);
    }

    // ---- closest_ray_segment ----

    #[test]
    fn ray_segment_known_cases() {
        let ray = Ray::new(Vec3A::ZERO, Vec3A::X);
        // Skew: segment crossing above the ray.
        let (t, s, d) =
            closest_ray_segment(&ray, Vec3A::new(3.0, -1.0, 2.0), Vec3A::new(3.0, 3.0, 2.0));
        assert!((t - 3.0).abs() < 1e-6 && (s - 0.25).abs() < 1e-6 && (d - 2.0).abs() < 1e-6);
        // Intersecting.
        let (t, s, d) =
            closest_ray_segment(&ray, Vec3A::new(2.0, -1.0, 0.0), Vec3A::new(2.0, 1.0, 0.0));
        assert!((t - 2.0).abs() < 1e-6 && (s - 0.5).abs() < 1e-6 && d < 1e-6);
        // Closest at a segment end.
        let (t, s, d) =
            closest_ray_segment(&ray, Vec3A::new(5.0, 1.0, 0.0), Vec3A::new(5.0, 4.0, 0.0));
        assert!((t - 5.0).abs() < 1e-6 && s.abs() < 1e-6 && (d - 1.0).abs() < 1e-6);
        let (t, s, d) =
            closest_ray_segment(&ray, Vec3A::new(5.0, 4.0, 0.0), Vec3A::new(5.0, 1.0, 0.0));
        assert!((t - 5.0).abs() < 1e-6 && (s - 1.0).abs() < 1e-6 && (d - 1.0).abs() < 1e-6);
        // Segment behind the origin: the ray is clamped at t = 0.
        let (t, s, d) = closest_ray_segment(
            &ray,
            Vec3A::new(-3.0, -4.0, 0.0),
            Vec3A::new(-3.0, 4.0, 0.0),
        );
        assert!(t.abs() < 1e-6 && (s - 0.5).abs() < 1e-6 && (d - 3.0).abs() < 1e-6);
        // Zero-length segment: a point.
        let point = Vec3A::new(4.0, 3.0, 0.0);
        let (t, s, d) = closest_ray_segment(&ray, point, point);
        assert!((t - 4.0).abs() < 1e-6 && s.abs() < 1e-6 && (d - 3.0).abs() < 1e-6);
    }

    #[test]
    fn ray_segment_parallel() {
        let ray = Ray::new(Vec3A::ZERO, Vec3A::X);
        // Ahead of the origin, same and opposite direction.
        for (a, b) in [(2.0, 6.0), (6.0, 2.0)] {
            let (t, s, d) =
                closest_ray_segment(&ray, Vec3A::new(a, 1.0, 0.0), Vec3A::new(b, 1.0, 0.0));
            assert!((d - 1.0).abs() < 1e-6, "{d}");
            assert!((0.0..=1.0).contains(&s) && t >= 0.0);
            assert!((ray.at(t).x - (a + s * (b - a))).abs() < 1e-5);
        }
        // Straddling the origin.
        let (t, s, d) =
            closest_ray_segment(&ray, Vec3A::new(-2.0, 1.0, 0.0), Vec3A::new(2.0, 1.0, 0.0));
        assert!((d - 1.0).abs() < 1e-6 && t.abs() < 1e-6 && (s - 0.5).abs() < 1e-6);
        // Entirely behind: the nearest end.
        let (t, s, d) =
            closest_ray_segment(&ray, Vec3A::new(-6.0, 0.0, 0.0), Vec3A::new(-2.0, 0.0, 0.0));
        assert!(t.abs() < 1e-6 && (s - 1.0).abs() < 1e-6 && (d - 2.0).abs() < 1e-6);
    }

    #[test]
    fn ray_segment_degenerate_inputs_do_not_panic() {
        let zero = Ray {
            origin: Vec3A::ONE,
            dir: Vec3A::ZERO,
        };
        let (t, s, d) =
            closest_ray_segment(&zero, Vec3A::new(1.0, 5.0, 1.0), Vec3A::new(1.0, -5.0, 1.0));
        assert!(t.abs() < 1e-6 && (s - 0.4).abs() < 1e-6 && d < 1e-5);
        let (t, s, _) = closest_ray_segment(&zero, A, A);
        assert!(t.abs() < 1e-6 && s.abs() < 1e-6);
        let nan = Ray {
            origin: Vec3A::ZERO,
            dir: Vec3A::NAN,
        };
        let _ = closest_ray_segment(&nan, A, B);
        let _ = closest_ray_segment(&down_at(0.0, 0.0), Vec3A::NAN, B);
    }

    // ---- properties ----

    fn vec3(range: f32) -> impl Strategy<Value = Vec3A> {
        (-range..range, -range..range, -range..range).prop_map(|(x, y, z)| Vec3A::new(x, y, z))
    }

    fn rotation() -> impl Strategy<Value = Quat> {
        (vec3(1.0), 0.0..std::f32::consts::TAU).prop_filter_map(
            "axis too short",
            |(axis, angle)| {
                (axis.length() > 0.1).then(|| Quat::from_axis_angle(axis.normalize().into(), angle))
            },
        )
    }

    /// Triangles with corner angles away from 0, at body scale (edges of a few
    /// mm to a few hundred mm, coordinates up to 2 m).
    fn fat_triangle() -> impl Strategy<Value = (Vec3A, Vec3A, Vec3A)> {
        (vec3(2000.0), vec3(200.0), vec3(200.0)).prop_filter_map("thin triangle", |(a, e1, e2)| {
            let n = e1.cross(e2).length();
            let longest = e1.length().max(e2.length()).max((e2 - e1).length());
            (longest > 1.0 && n > 0.05 * longest * longest).then_some((a, a + e1, a + e2))
        })
    }

    /// Barycentric coordinates, uniformly, with a margin from the boundary.
    fn inner_bary(margin: f32) -> impl Strategy<Value = [f32; 3]> {
        (0.0..1.0_f32, 0.0..1.0_f32).prop_map(move |(r1, r2)| {
            let (r1, r2) = if r1 + r2 > 1.0 {
                (1.0 - r1, 1.0 - r2)
            } else {
                (r1, r2)
            };
            let k = 1.0 - 3.0 * margin;
            [
                margin + k * (1.0 - r1 - r2),
                margin + k * r1,
                margin + k * r2,
            ]
        })
    }

    proptest! {
        #[test]
        fn ray_aimed_at_a_point_of_the_triangle_finds_it(
            (a, b, c) in fat_triangle(),
            w in inner_bary(0.02),
            dir in vec3(1.0),
            dist in 10.0..5000.0_f32,
        ) {
            prop_assume!(dir.length() > 0.1);
            let dir = dir.normalize();
            let normal = (b - a).cross(c - a).normalize();
            // Not grazing: there the hit point is ill-conditioned.
            prop_assume!(dir.dot(normal).abs() > 0.05);
            let target = combine(w, a, b, c);
            let ray = Ray { origin: target - dir * dist, dir };
            let (t, got) = ray_triangle(&ray, a, b, c).expect("aimed inside the triangle");
            let scale = 2000.0 + dist;
            prop_assert!((t - dist).abs() < 1e-4 * scale, "t {t} vs {dist}");
            prop_assert!((got[0] + got[1] + got[2] - 1.0).abs() < 1e-5);
            prop_assert!(got.iter().all(|x| (0.0..=1.0).contains(x)));
            prop_assert!(combine(got, a, b, c).distance(target) < 1e-4 * scale);
            prop_assert!(ray.at(t).distance(target) < 1e-4 * scale);
            // The winding does not matter.
            prop_assert!(ray_triangle(&ray, a, c, b).is_some());
        }

        #[test]
        fn ray_aimed_outside_the_triangle_misses(
            (a, b, c) in fat_triangle(),
            w in inner_bary(0.02),
            which in 0..3_usize,
            dir in vec3(1.0),
            dist in 10.0..5000.0_f32,
        ) {
            prop_assume!(dir.length() > 0.1);
            let dir = dir.normalize();
            let normal = (b - a).cross(c - a).normalize();
            prop_assume!(dir.dot(normal).abs() > 0.05);
            // Reflect an interior point across one edge: one negative coordinate.
            let mut w = w;
            w[which] = -w[which];
            let sum = w[0] + w[1] + w[2];
            let w = w.map(|x| x / sum);
            let target = combine(w, a, b, c);
            let ray = Ray { origin: target - dir * dist, dir };
            prop_assert!(ray_triangle(&ray, a, b, c).is_none());
        }

        /// Watertightness: a ray aimed at a shared edge hits at least one of the
        /// two triangles, in any orientation of the pair.
        #[test]
        fn ray_cannot_slip_through_a_shared_edge(
            len in 1.0..200.0_f32,
            (cx, cy) in (-100.0..300.0_f32, 1.0..200.0_f32),
            (dx, dy) in (-100.0..300.0_f32, 1.0..200.0_f32),
            s in 0.05..0.95_f32,
            (ox, oy, oz) in (-500.0..500.0_f32, -500.0..500.0_f32, 50.0..3000.0_f32),
            rot in rotation(),
            shift in vec3(2000.0),
        ) {
            // A flat pair in the plane z = 0, sharing the edge a-b, then moved rigidly.
            let place = |x: f32, y: f32, z: f32| Vec3A::from(rot * glam::Vec3::new(x, y, z)) + shift;
            let a = place(0.0, 0.0, 0.0);
            let b = place(len, 0.0, 0.0);
            let c = place(cx, cy, 0.0);
            let d = place(dx, -dy, 0.0);
            let origin = place(ox, oy, oz);
            let ray = Ray::new(origin, a.lerp(b, s) - origin);
            let first = ray_triangle(&ray, a, b, c);
            let second = ray_triangle(&ray, b, a, d);
            prop_assert!(first.is_some() || second.is_some());
        }

        #[test]
        fn closest_point_is_in_the_triangle_and_not_beaten(
            (a, b, c) in fat_triangle(),
            offset in vec3(300.0),
            w0 in inner_bary(0.0),
            samples in prop::collection::vec(inner_bary(0.0), 16),
        ) {
            let p = combine(w0, a, b, c) + offset;
            let (q, w) = closest_point_on_triangle(p, a, b, c);
            prop_assert!(w.iter().all(|x| (0.0..=1.0).contains(x)), "{w:?}");
            prop_assert!((w[0] + w[1] + w[2] - 1.0).abs() < 1e-5);
            prop_assert!(combine(w, a, b, c).distance(q) < 2e-3);
            let best = q.distance(p);
            let corners = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
            for other in samples.iter().chain(&corners) {
                let d = combine(*other, a, b, c).distance(p);
                prop_assert!(best <= d + 2e-3, "{best} > {d}");
            }
            // A point of the triangle is its own closest point.
            let inside = combine(w0, a, b, c);
            let (q, _) = closest_point_on_triangle(inside, a, b, c);
            prop_assert!(q.distance(inside) < 2e-3);
        }

        /// Any triangle at all, however thin: valid coordinates, never worse
        /// than the nearest vertex.
        #[test]
        fn closest_point_survives_thin_triangles(
            a in vec3(100.0),
            e in vec3(100.0),
            k in -2.0..3.0_f32,
            noise in vec3(1.0),
            noise_scale in prop::sample::select(vec![0.0_f32, 1e-6, 1e-4, 1e-2, 1.0]),
            p in vec3(200.0),
        ) {
            let (b, c) = (a + e, a + e * k + noise * noise_scale);
            let (q, w) = closest_point_on_triangle(p, a, b, c);
            prop_assert!(w.iter().all(|x| (0.0..=1.0).contains(x)), "{w:?}");
            prop_assert!((w[0] + w[1] + w[2] - 1.0).abs() < 1e-5);
            prop_assert!(combine(w, a, b, c).distance(q) < 1e-3);
            let best = q.distance(p);
            for corner in [a, b, c] {
                prop_assert!(best <= corner.distance(p) + 1e-3);
            }
        }

        #[test]
        fn ray_segment_result_is_consistent_and_not_beaten(
            origin in vec3(2000.0),
            dir in vec3(1.0),
            a in vec3(2000.0),
            e in vec3(300.0),
            samples in prop::collection::vec((0.0..6000.0_f32, 0.0..1.0_f32), 24),
        ) {
            prop_assume!(dir.length() > 0.1);
            let ray = Ray::new(origin, dir);
            let b = a + e;
            let (t, s, d) = closest_ray_segment(&ray, a, b);
            prop_assert!(t >= 0.0 && (0.0..=1.0).contains(&s));
            prop_assert!((ray.at(t).distance(a.lerp(b, s)) - d).abs() < 1e-2);
            for (t2, s2) in samples {
                let other = ray.at(t2).distance(a.lerp(b, s2));
                prop_assert!(d <= other + 2e-2, "{d} > {other}");
            }
            for (t2, s2) in [(0.0, 0.0), (0.0, 1.0), (0.0, s), (t, 0.0), (t, 1.0)] {
                prop_assert!(d <= ray.at(t2).distance(a.lerp(b, s2)) + 2e-2);
            }
        }
    }
}
