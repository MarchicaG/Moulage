//! Convex hull perimeter of a planar point set.
//!
//! This is the "taut tape" measure of a body girth (decision D18): the ring of
//! points is projected on its plane and the tape follows the convex hull,
//! bridging the concavities like a real measuring tape does.

use glam::DVec2;

use crate::predicates::orient2d;

/// Perimeter of the convex hull of `points`, in the unit of the input.
///
/// - Fewer than two points: `0.0`.
/// - Two points, or all points collinear: twice the extent, the length of a tape
///   wrapped around a flat set. It is the limit of the perimeter of a thin hull,
///   so the function is continuous when a ring flattens.
///
/// `scratch` is working memory, overwritten on every call. It needs room for
/// `3 * points.len()` elements; once it has that capacity the call does not allocate.
///
/// Method: Andrew's monotone chain (A. M. Andrew, "Another efficient algorithm
/// for convex hulls in two dimensions", 1979): sort lexicographically, then build
/// the lower and the upper chain, dropping every point that does not make a
/// strict left turn. Turns are decided by the exact [`orient2d`], so collinear
/// and duplicate points are removed consistently. `O(n log n)`.
pub fn convex_hull_perimeter(points: &[DVec2], scratch: &mut Vec<DVec2>) -> f64 {
    let n = points.len();
    scratch.clear();
    if n < 2 {
        return 0.0;
    }
    // Layout of `scratch`: [0, n) the sorted points, [n, ..) the hull being built
    // (at most n points per chain).
    scratch.reserve(3 * n);
    // `+ 0.0` turns -0.0 into +0.0: `total_cmp` would order them as different
    // values and break the lexicographic order the chains rely on.
    scratch.extend(points.iter().map(|p| DVec2::new(p.x + 0.0, p.y + 0.0)));
    scratch.sort_unstable_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));

    // Lower chain, left to right.
    for i in 0..n {
        let p = scratch[i];
        push_left_turn(scratch, n, p);
    }
    // Upper chain, right to left. It starts from the last point of the lower
    // chain, which must not be popped; it ends by pushing the first point again,
    // closing the polygon.
    let floor = scratch.len() - 1;
    for i in (0..n - 1).rev() {
        let p = scratch[i];
        push_left_turn(scratch, floor, p);
    }

    scratch[n..].windows(2).map(|w| w[0].distance(w[1])).sum()
}

/// Appends `p` to the chain stored in `chain[floor..]`, first removing the points
/// that would make the chain turn right or go straight.
#[inline]
fn push_left_turn(chain: &mut Vec<DVec2>, floor: usize, p: DVec2) {
    while chain.len() >= floor + 2 {
        let len = chain.len();
        if orient2d(chain[len - 2], chain[len - 1], p) > 0.0 {
            break;
        }
        chain.pop();
    }
    chain.push(p);
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn perimeter(points: &[DVec2]) -> f64 {
        convex_hull_perimeter(points, &mut Vec::new())
    }

    fn assert_close(a: f64, b: f64) {
        assert!(
            (a - b).abs() <= 1e-9 * (1.0 + a.abs().max(b.abs())),
            "{a} vs {b}"
        );
    }

    #[test]
    fn fewer_than_two_points() {
        assert_close(perimeter(&[]), 0.0);
        assert_close(perimeter(&[DVec2::new(3.0, 4.0)]), 0.0);
    }

    #[test]
    fn two_points_wrap_back_and_forth() {
        assert_close(perimeter(&[DVec2::ZERO, DVec2::new(3.0, 4.0)]), 10.0);
    }

    #[test]
    fn coincident_points() {
        assert_close(perimeter(&[DVec2::new(1.0, 2.0); 5]), 0.0);
    }

    #[test]
    fn square_with_interior_and_boundary_points() {
        let points = [
            DVec2::new(5.0, 5.0),
            DVec2::new(10.0, 10.0),
            DVec2::new(0.0, 0.0),
            DVec2::new(2.0, 7.0),
            DVec2::new(10.0, 0.0),
            DVec2::new(5.0, 0.0), // on a side
            DVec2::new(0.0, 10.0),
            DVec2::new(10.0, 10.0), // duplicate corner
            DVec2::new(9.0, 1.0),
            DVec2::new(0.0, 5.0), // on a side
        ];
        assert_close(perimeter(&points), 40.0);
    }

    #[test]
    fn collinear_points() {
        let horizontal: Vec<_> = (0..7)
            .map(|i| DVec2::new(f64::from(i) * 1.5, 2.0))
            .collect();
        assert_close(perimeter(&horizontal), 18.0);
        let vertical: Vec<_> = (0..7).map(|i| DVec2::new(-3.0, f64::from(i))).collect();
        assert_close(perimeter(&vertical), 12.0);
        let diagonal: Vec<_> = (0..7).map(|i| DVec2::splat(f64::from(i))).collect();
        assert_close(perimeter(&diagonal), 12.0 * 2.0_f64.sqrt());
    }

    #[test]
    fn concavity_is_bridged() {
        // An L shape: the tape goes straight across the notch.
        let points = [
            DVec2::new(0.0, 0.0),
            DVec2::new(4.0, 0.0),
            DVec2::new(4.0, 1.0),
            DVec2::new(1.0, 1.0),
            DVec2::new(1.0, 4.0),
            DVec2::new(0.0, 4.0),
        ];
        assert_close(perimeter(&points), 4.0 + 1.0 + 4.0 + 1.0 + 18.0_f64.sqrt());
    }

    #[test]
    fn negative_zero_does_not_break_the_order() {
        let points = [
            DVec2::new(0.0, 0.0),
            DVec2::new(-0.0, 5.0),
            DVec2::new(0.0, 10.0),
            DVec2::new(5.0, 5.0),
        ];
        assert_close(perimeter(&points), 10.0 + 2.0 * 50.0_f64.sqrt());
    }

    #[test]
    fn regular_polygon() {
        let (n, r) = (96_u32, 150.0_f64);
        let points: Vec<_> = (0..n)
            .map(|i| {
                let a = std::f64::consts::TAU * f64::from(i) / f64::from(n);
                DVec2::new(a.cos(), a.sin()) * r + DVec2::new(20.0, 1000.0)
            })
            .collect();
        let expected = 2.0 * f64::from(n) * r * (std::f64::consts::PI / f64::from(n)).sin();
        assert!((perimeter(&points) - expected).abs() < 1e-9);
    }

    #[test]
    fn scratch_is_reused_without_growing() {
        let points: Vec<_> = (0..50)
            .map(|i| DVec2::new(f64::from(i), f64::from(i * i % 17)))
            .collect();
        let mut scratch = Vec::new();
        let first = convex_hull_perimeter(&points, &mut scratch);
        let capacity = scratch.capacity();
        let second = convex_hull_perimeter(&points, &mut scratch);
        assert_eq!(scratch.capacity(), capacity);
        assert_close(first, second);
    }

    #[test]
    fn non_finite_input_does_not_panic() {
        let points = [
            DVec2::new(f64::NAN, 0.0),
            DVec2::new(1.0, f64::INFINITY),
            DVec2::ONE,
            DVec2::ZERO,
        ];
        let _ = perimeter(&points);
    }

    fn points(max: usize) -> impl Strategy<Value = Vec<DVec2>> {
        prop::collection::vec((-500.0..500.0_f64, -500.0..500.0_f64), 0..max)
            .prop_map(|v| v.into_iter().map(|(x, y)| DVec2::new(x, y)).collect())
    }

    proptest! {
        #[test]
        fn independent_of_order(mut pts in points(40), seed in any::<u64>()) {
            let expected = perimeter(&pts);
            pts.reverse();
            if !pts.is_empty() {
                let k = usize::try_from(seed % pts.len() as u64).expect("fits");
                pts.rotate_left(k);
            }
            prop_assert!((perimeter(&pts) - expected).abs() < 1e-9);
        }

        /// A tape around the set is at least twice as long as the set is wide,
        /// and at most as long as the bounding box perimeter.
        #[test]
        fn bounded_by_diameter_and_box(pts in points(40)) {
            let p = perimeter(&pts);
            let mut diameter = 0.0_f64;
            let (mut lo, mut hi) = (DVec2::splat(f64::INFINITY), DVec2::splat(f64::NEG_INFINITY));
            for a in &pts {
                lo = lo.min(*a);
                hi = hi.max(*a);
                for b in &pts {
                    diameter = diameter.max(a.distance(*b));
                }
            }
            prop_assert!(p >= 2.0 * diameter - 1e-9);
            if pts.len() >= 2 {
                let size = hi - lo;
                prop_assert!(p <= 2.0 * (size.x + size.y) + 1e-9);
            }
        }

        /// Points inside the hull (convex combinations of the input) change nothing.
        #[test]
        fn interior_points_do_not_matter(
            pts in points(30).prop_filter("needs a point", |p| !p.is_empty()),
            picks in prop::collection::vec((any::<prop::sample::Index>(), any::<prop::sample::Index>(), 0.0..1.0_f64), 0..20),
        ) {
            let expected = perimeter(&pts);
            let mut more = pts.clone();
            for (i, j, t) in picks {
                let (a, b) = (pts[i.index(pts.len())], pts[j.index(pts.len())]);
                more.push(a.lerp(b, t));
            }
            // Rounding can push a combination of two hull points a hair outside.
            prop_assert!((perimeter(&more) - expected).abs() < 1e-9);
        }

        #[test]
        fn translation_and_scale(pts in points(30), dx in -1000.0..1000.0_f64, dy in -1000.0..1000.0_f64, s in 0.1..10.0_f64) {
            let expected = perimeter(&pts) * s;
            let moved: Vec<_> = pts.iter().map(|p| *p * s + DVec2::new(dx, dy)).collect();
            prop_assert!((perimeter(&moved) - expected).abs() < 1e-8 * (1.0 + expected));
        }
    }
}
