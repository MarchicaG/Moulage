//! One span of a centripetal Catmull-Rom spline in space.
//!
//! A Catmull-Rom spline passes through its control points `P0 … Pn`. The
//! span from `P1` to `P2` depends on those two points and on one neighbour on
//! each side, `P0` and `P3`, which fix the tangents at its two ends: the
//! tangent at `P1` is that of the parabola through `P0, P1, P2`. Two
//! consecutive spans share that parabola, so the curve is C¹ at every point.
//!
//! **Knots.** Each point has a parameter (knot) `t0 < t1 < t2 < t3`, with
//! `t(k+1) − t(k) = |P(k+1) − P(k)|^α`. With `α = 0` (uniform) the curve
//! overshoots and can loop when the points are unevenly spaced; with `α = 1`
//! (chordal) it bulges on the long spans. `α = ½` (centripetal) is the only
//! value for which a span has no cusp and no self-intersection (Yuksel,
//! Schaefer, Keyser, "Parameterization and applications of Catmull-Rom
//! curves", Computer-Aided Design 43, 2011), and the curve stays close to
//! the polygon of the points: what a hand-drawn line through a few nodes
//! needs.
//!
//! **Evaluation.** The pyramid of Barry and Goldman ("A recursive evaluation
//! algorithm for a class of Catmull-Rom splines", SIGGRAPH 1988): three
//! levels of linear interpolations between the knots,
//!
//! ```text
//! A1 = lerp(P0, P1; t0, t1)   A2 = lerp(P1, P2; t1, t2)   A3 = lerp(P2, P3; t2, t3)
//! B1 = lerp(A1, A2; t0, t2)   B2 = lerp(A2, A3; t1, t3)
//! C  = lerp(B1, B2; t1, t2)
//! ```
//!
//! where `lerp(X, Y; a, b)` is the point of the line through `X` (at `a`) and
//! `Y` (at `b`) at the parameter `t`, here with `t` in `[t1, t2]`. It needs
//! no tangents and no basis matrix. At `t = t1` the weights of `P1` add up to
//! 1 and the others vanish, up to rounding: a curve on the surface takes its
//! nodes as they are, not from here.

use glam::DVec3;

/// The point that stands in for the missing neighbour at an end of an open
/// spline: the mirror image of `inner` (the other end of the span) through
/// `end`.
///
/// With it the parabola through the three points is the straight line of the
/// span: the curve leaves its end along the chord, with no curvature there
/// (the "natural" end condition), and a spline of two points is a segment.
#[inline]
pub(crate) fn mirrored(end: DVec3, inner: DVec3) -> DVec3 {
    end + (end - inner)
}

/// The point that stands in for the missing neighbour at an end of a spline
/// that goes on, beyond `end`, as its own mirror image in the plane through
/// `end` with the unit normal `normal`: the mirror image of `inner` (the
/// other end of the span) in that plane.
///
/// `end` is as far from the two as they are from each other
/// (`|end − image| = |end − inner|`), so the tangent there is that of the
/// parabola through three points at equal knot steps: along `inner − image`,
/// which is along `normal`. The curve leaves `end` square to the plane,
/// wherever `inner` is; with its image it is one C¹ line (and the parabola
/// is symmetric, so the two halves have the same curvature at `end`).
#[inline]
pub(crate) fn reflected(end: DVec3, inner: DVec3, normal: DVec3) -> DVec3 {
    inner - normal * (2.0 * (inner - end).dot(normal))
}

/// The span from `p[1]` to `p[2]` of the centripetal Catmull-Rom spline
/// through `p[0] … p[3]`.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Span {
    p: [DVec3; 4],
    /// Knots of the four points; `knots[1] < knots[2]` unless the span is a
    /// single point.
    knots: [f64; 4],
}

impl Span {
    /// The span through four points. Coincident points are tolerated (the
    /// interpolations between two equal knots return the point they share),
    /// but the caller gets a better curve by passing as neighbours points
    /// that are distinct from the ends, or [`mirrored`] ones.
    pub(crate) fn new(p: [DVec3; 4]) -> Self {
        let mut knots = [0.0; 4];
        for k in 0..3 {
            // |d|^(1/2): the centripetal parameterization.
            knots[k + 1] = knots[k] + p[k].distance(p[k + 1]).sqrt();
        }
        Self { p, knots }
    }

    /// Length of the knot interval of the span, from `p[1]` to `p[2]`: the
    /// square root of their distance.
    #[inline]
    pub(crate) fn width(&self) -> f64 {
        self.knots[2] - self.knots[1]
    }

    /// The point at the fraction `s` of the knot interval of the span: 0 is
    /// `p[1]`, 1 is `p[2]`. The speed along the span is not constant.
    pub(crate) fn at(&self, s: f64) -> DVec3 {
        let [t0, t1, t2, t3] = self.knots;
        let [p0, p1, p2, p3] = self.p;
        let t = t1 + (t2 - t1) * s;
        let a1 = between(p0, p1, t0, t1, t);
        let a2 = between(p1, p2, t1, t2, t);
        let a3 = between(p2, p3, t2, t3, t);
        let b1 = between(a1, a2, t0, t2, t);
        let b2 = between(a2, a3, t1, t3, t);
        between(b1, b2, t1, t2, t)
    }
}

/// The point at parameter `t` of the line that is at `from` for `t = start`
/// and at `to` for `t = end`. With `start == end` (two coincident control
/// points) the line is not defined: `from`, so that nothing becomes NaN.
#[inline]
fn between(from: DVec3, to: DVec3, start: f64, end: f64, t: f64) -> DVec3 {
    let width = end - start;
    if width > 0.0 {
        from * ((end - t) / width) + to * ((t - start) / width)
    } else {
        from
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EPS: f64 = 1e-9;

    fn close(a: DVec3, b: DVec3, tol: f64) -> bool {
        a.distance(b) <= tol
    }

    /// The same span in Hermite form, with the tangents of the centripetal
    /// parameterization written out: an independent evaluation.
    ///
    /// The tangent at `P1` is the derivative there of the parabola through
    /// `P0, P1, P2` at the knots `t0, t1, t2` (Lagrange form), and likewise
    /// at `P2`.
    fn hermite(p: [DVec3; 4], s: f64) -> DVec3 {
        let d = |a: DVec3, b: DVec3| a.distance(b).sqrt();
        let (d01, d12, d23) = (d(p[0], p[1]), d(p[1], p[2]), d(p[2], p[3]));
        let m1 = (p[1] - p[0]) / d01 - (p[2] - p[0]) / (d01 + d12) + (p[2] - p[1]) / d12;
        let m2 = (p[2] - p[1]) / d12 - (p[3] - p[1]) / (d12 + d23) + (p[3] - p[2]) / d23;
        let (m1, m2) = (m1 * d12, m2 * d12);
        let (s2, s3) = (s * s, s * s * s);
        p[1] * (2.0 * s3 - 3.0 * s2 + 1.0)
            + m1 * (s3 - 2.0 * s2 + s)
            + p[2] * (-2.0 * s3 + 3.0 * s2)
            + m2 * (s3 - s2)
    }

    fn sample_points() -> [DVec3; 5] {
        [
            DVec3::new(0.0, 0.0, 0.0),
            DVec3::new(40.0, 10.0, -5.0),
            DVec3::new(55.0, 80.0, 12.0),
            DVec3::new(200.0, 90.0, 0.0),
            DVec3::new(210.0, -30.0, 40.0),
        ]
    }

    #[test]
    fn the_span_passes_through_its_two_points() {
        let [p0, p1, p2, p3, _] = sample_points();
        let span = Span::new([p0, p1, p2, p3]);
        assert!(close(span.at(0.0), p1, 1e-12));
        assert!(close(span.at(1.0), p2, 1e-12));
    }

    #[test]
    fn the_pyramid_agrees_with_the_hermite_form() {
        let [p0, p1, p2, p3, _] = sample_points();
        let span = Span::new([p0, p1, p2, p3]);
        for k in 0..=100 {
            let s = f64::from(k) / 100.0;
            assert!(close(span.at(s), hermite([p0, p1, p2, p3], s), 1e-9), "{s}");
        }
    }

    #[test]
    fn consecutive_spans_share_the_tangent() {
        let [p0, p1, p2, p3, p4] = sample_points();
        let first = Span::new([p0, p1, p2, p3]);
        let second = Span::new([p1, p2, p3, p4]);
        // Derivatives with respect to the knot parameter, by differences on
        // each side of P2: the fractions are scaled by the knot intervals.
        let h = 1e-6;
        let before = (first.at(1.0) - first.at(1.0 - h)) / (h * p1.distance(p2).sqrt());
        let after = (second.at(h) - second.at(0.0)) / (h * p2.distance(p3).sqrt());
        assert!(close(before, after, 1e-4), "{before} {after}");
    }

    #[test]
    fn collinear_points_give_the_segment() {
        let at = |x: f64| DVec3::new(x, 2.0 * x, -x);
        let span = Span::new([at(0.0), at(1.0), at(5.0), at(6.5)]);
        for k in 0..=20 {
            let p = span.at(f64::from(k) / 20.0);
            // On the line, between the two points.
            assert!(close(p, at(p.x), 1e-12));
            assert!((1.0..=5.0).contains(&p.x));
        }
    }

    #[test]
    fn a_mirrored_neighbour_makes_the_end_straight() {
        let [_, p1, p2, p3, _] = sample_points();
        let span = Span::new([mirrored(p1, p2), p1, p2, p3]);
        // The curve leaves P1 along the chord to P2.
        let tangent = (span.at(1e-6) - p1).normalize();
        assert!(close(tangent, (p2 - p1).normalize(), 1e-5));
        // Two points with both neighbours mirrored: the segment itself.
        let segment = Span::new([mirrored(p1, p2), p1, p2, mirrored(p2, p1)]);
        for k in 0..=10 {
            let s = f64::from(k) / 10.0;
            assert!(close(segment.at(s), p1.lerp(p2, s), EPS));
        }
    }

    #[test]
    fn a_reflected_neighbour_makes_the_end_square_to_the_plane() {
        let [_, p1, p2, p3, _] = sample_points();
        let tilted = DVec3::new(0.8, -0.36, 0.48);
        for (end, inner, normal) in [
            (p1, p2, DVec3::X),
            (
                DVec3::new(0.05, 5.0, 1.0),
                DVec3::new(30.0, 90.0, -20.0),
                DVec3::X,
            ),
            (
                DVec3::new(0.0, 5.0, 1.0),
                DVec3::new(-30.0, -40.0, 3.0),
                DVec3::X,
            ),
            (p1, p2, tilted),
            (p1, p2, -tilted),
        ] {
            let image = reflected(end, inner, normal);
            assert!((image.distance(end) - inner.distance(end)).abs() < EPS);
            let span = Span::new([image, end, inner, p3]);
            let tangent = (span.at(1e-6) - end).normalize();
            let along = normal * (inner - end).dot(normal).signum();
            // A difference over a step: off by the curvature times the step.
            assert!(close(tangent, along, 1e-4), "{end} {inner}: {tangent}");
        }
        // A next point in the plane has no image of its own: the neighbour
        // is the point itself, which `Span` tolerates.
        let end = DVec3::new(0.0, 5.0, 1.0);
        let above = DVec3::new(0.0, 50.0, 4.0);
        assert_eq!(reflected(end, above, DVec3::X), above);
        let span = Span::new([above, end, above, p3]);
        for k in 0..=10 {
            assert!(span.at(f64::from(k) / 10.0).is_finite());
        }
    }

    #[test]
    fn coincident_points_never_give_nan() {
        let [p0, p1, p2, p3, _] = sample_points();
        for p in [
            [p1, p1, p2, p3],
            [p0, p1, p2, p2],
            [p1, p1, p2, p2],
            [p1, p1, p1, p1],
            [p0, p1, p1, p3],
        ] {
            let span = Span::new(p);
            for k in 0..=10 {
                assert!(span.at(f64::from(k) / 10.0).is_finite(), "{p:?}");
            }
        }
    }
}
