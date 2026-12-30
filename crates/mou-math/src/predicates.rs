//! Exact geometric predicates.
//!
//! The sign of the result is always the sign of the exact determinant, whatever
//! the rounding of the inputs: Shewchuk, "Adaptive Precision Floating-Point
//! Arithmetic and Fast Robust Geometric Predicates" (1997), through the `robust`
//! crate. The magnitude is only an approximation of twice the signed area.

use glam::DVec2;
use robust::Coord;

/// Orientation of the triangle `a`, `b`, `c`.
///
/// Positive if the points wind counter-clockwise (`c` is on the left of `a -> b`),
/// negative if clockwise, exactly `0.0` if they are collinear.
#[inline]
pub fn orient2d(a: DVec2, b: DVec2, c: DVec2) -> f64 {
    robust::orient2d(
        Coord { x: a.x, y: a.y },
        Coord { x: b.x, y: b.y },
        Coord { x: c.x, y: c.y },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    /// -1, 0 or 1; unlike `f64::signum`, zero maps to zero.
    fn sign(x: f64) -> i8 {
        if x > 0.0 {
            1
        } else if x < 0.0 {
            -1
        } else {
            0
        }
    }

    /// The six argument orders must agree: even permutations keep the sign,
    /// odd ones flip it.
    fn assert_permutations_agree(a: DVec2, b: DVec2, c: DVec2) -> i8 {
        let s = sign(orient2d(a, b, c));
        assert_eq!(sign(orient2d(b, c, a)), s);
        assert_eq!(sign(orient2d(c, a, b)), s);
        assert_eq!(sign(orient2d(b, a, c)), -s);
        assert_eq!(sign(orient2d(a, c, b)), -s);
        assert_eq!(sign(orient2d(c, b, a)), -s);
        s
    }

    fn next_up(x: f64) -> f64 {
        f64::from_bits(x.to_bits() + 1)
    }

    #[test]
    fn counter_clockwise_is_positive() {
        let (a, b, c) = (DVec2::ZERO, DVec2::X, DVec2::Y);
        assert_eq!(assert_permutations_agree(a, b, c), 1);
    }

    #[test]
    fn exactly_collinear_is_zero() {
        let s = assert_permutations_agree(
            DVec2::new(0.5, 0.5),
            DVec2::new(12.0, 12.0),
            DVec2::new(24.0, 24.0),
        );
        assert_eq!(s, 0);
    }

    /// One ulp off the line `y = x`: the naive determinant rounds to 0 here
    /// (`c.y - a.y` loses the perturbation), the exact predicate does not.
    #[test]
    fn one_ulp_off_the_line_has_the_right_sign() {
        let a = DVec2::new(12.0, 12.0);
        let b = DVec2::new(24.0, 24.0);
        let above = DVec2::new(0.5, next_up(0.5));
        let below = DVec2::new(next_up(0.5), 0.5);

        let naive = (b.x - a.x) * (above.y - a.y) - (b.y - a.y) * (above.x - a.x);
        assert_eq!(
            sign(naive),
            0,
            "the case is meant to defeat the naive formula"
        );

        assert_eq!(assert_permutations_agree(a, b, above), 1);
        assert_eq!(assert_permutations_agree(a, b, below), -1);
    }

    /// Grid of points one to a few ulps around a point of the line: the sign
    /// must match the exact answer, computed here with integers.
    #[test]
    fn ulp_grid_matches_integer_arithmetic() {
        let a = DVec2::new(12.0, 12.0);
        let b = DVec2::new(24.0, 24.0);
        let base = 0.5_f64.to_bits();
        for i in 0..16_u64 {
            for j in 0..16_u64 {
                let c = DVec2::new(f64::from_bits(base + i), f64::from_bits(base + j));
                // c is left of the line y = x exactly when c.y > c.x, i.e. j > i.
                let expected = match j.cmp(&i) {
                    std::cmp::Ordering::Greater => 1,
                    std::cmp::Ordering::Less => -1,
                    std::cmp::Ordering::Equal => 0,
                };
                assert_eq!(assert_permutations_agree(a, b, c), expected, "i={i} j={j}");
            }
        }
    }

    proptest! {
        /// `c` is `a + t (b - a)` after rounding, optionally moved by a few ulps:
        /// nearly collinear triples, in millimetre-scale coordinates.
        #[test]
        fn nearly_collinear_signs_follow_the_permutation(
            ax in -2000.0..2000.0_f64, ay in -2000.0..2000.0_f64,
            bx in -2000.0..2000.0_f64, by in -2000.0..2000.0_f64,
            t in -2.0..3.0_f64,
            dx in -3_i64..=3, dy in -3_i64..=3,
        ) {
            let a = DVec2::new(ax, ay);
            let b = DVec2::new(bx, by);
            let c = a + (b - a) * t;
            let nudge = |x: f64, d: i64| f64::from_bits(x.to_bits().wrapping_add_signed(d));
            let c = DVec2::new(nudge(c.x, dx), nudge(c.y, dy));
            assert_permutations_agree(a, b, c);
        }

        #[test]
        fn generic_triples_match_the_naive_sign(
            ax in -2000.0..2000.0_f64, ay in -2000.0..2000.0_f64,
            bx in -2000.0..2000.0_f64, by in -2000.0..2000.0_f64,
            cx in -2000.0..2000.0_f64, cy in -2000.0..2000.0_f64,
        ) {
            let (a, b, c) = (DVec2::new(ax, ay), DVec2::new(bx, by), DVec2::new(cx, cy));
            let s = assert_permutations_agree(a, b, c);
            let naive = (b - a).perp_dot(c - a);
            // Far from degeneracy the naive formula is right; near it, it proves nothing.
            if naive.abs() > 1e-6 {
                prop_assert_eq!(s, sign(naive));
            }
        }
    }
}
