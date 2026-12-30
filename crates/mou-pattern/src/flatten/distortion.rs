//! How much a flattening stretches a triangle.
//!
//! A flattening is linear on every triangle: it takes the triangle, laid in
//! its own plane, to its image with a 2×2 matrix `J`. The singular values
//! `σ1 ≥ σ2` of `J` are the largest and the smallest factor by which a
//! length in the triangle changes: both 1 for an isometry, equal for a
//! similarity (what a conformal map is, triangle by triangle), and
//! `σ1 σ2` is the factor of the area.
//!
//! # The weave
//!
//! The singular values treat the fabric as a sheet that is the same in
//! every direction. A woven fabric is not: it is two families of threads,
//! the warp along the grain (the y of the table, D35) and the weft across
//! (the x). A thread does not get longer; but the threads turn on one
//! another where they cross, so the square between four of them becomes a
//! rhombus at no cost. That is how a flat cloth lies on a dome
//! (Chebyshev, "Sur la coupe des vêtements", 1878; the fishnet or
//! pin-jointed net of the draping literature: Mack and Taylor, "The fitting
//! of woven cloth to surfaces", J. Textile Inst. 47, 1956).
//!
//! [`weave`] reads the map the other way, table → body, `F = J⁻¹`, and
//! gives what the threads have to do: `|F x̂|` and `|F ŷ|`, the factors of
//! a length along weft and warp, and the sine of the shear, the change of
//! the right angle between them. With `G = FᵀF` the metric of the body in
//! the coordinates of the table these are `√G11`, `√G22` and
//! `G12 / √(G11 G22)`.

use glam::{DVec2, DVec3};

/// The stretch of one triangle. See the [module docs](self).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stretch {
    /// Largest and smallest factor of a length, `σ1 ≥ σ2 ≥ 0`.
    pub sigma: [f64; 2],
    /// The image has the opposite orientation, or no area: the fabric would
    /// be folded over there.
    pub flipped: bool,
}

impl Stretch {
    /// Factor of the area, `σ1 σ2`.
    pub fn area(&self) -> f64 {
        self.sigma[0] * self.sigma[1]
    }
}

/// The stretch of the triangle `p` (3D, mm) flattened to `q`, corner for
/// corner. `None` if the triangle has no area or a number is not finite: it
/// has no stretch to speak of.
// The letters are those of the formulas.
#[allow(clippy::many_single_char_names)]
pub fn stretch(p: [DVec3; 3], q: [DVec2; 3]) -> Option<Stretch> {
    // The triangle in its own plane: first edge along x.
    let (e1, e2) = (p[1] - p[0], p[2] - p[0]);
    let x1 = e1.length();
    let x2 = e1.dot(e2) / x1;
    let y2 = e1.cross(e2).length() / x1;
    // J = [a b] [e1 e2]⁻¹ with [e1 e2] = [[x1, x2], [0, y2]].
    let (a, b) = (q[1] - q[0], q[2] - q[0]);
    let c1 = a / x1;
    let c2 = (b - c1 * x2) / y2;
    // Singular values of a 2×2 matrix from JᵀJ = [[E, F], [F, G]].
    let (e, f, g) = (c1.length_squared(), c1.dot(c2), c2.length_squared());
    let mean = f64::midpoint(e, g);
    let spread = (0.5 * (e - g)).hypot(f);
    let sigma = [(mean + spread).sqrt(), (mean - spread).max(0.0).sqrt()];
    let det = c1.perp_dot(c2);
    (sigma[0].is_finite() && det.is_finite() && x1 > 0.0 && y2 > 0.0).then_some(Stretch {
        sigma,
        flipped: det <= 0.0,
    })
}

/// What the weave of the fabric has to do on one triangle to lie on the
/// body. See the [module docs](self).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Weave {
    /// Factor of a length from the table to the body along the weft (the x
    /// of the table) and along the warp (the y, the grain): more than 1
    /// where the thread on the table is shorter than its way on the body.
    pub thread: [f64; 2],
    /// Sine of the shear: of the angle by which weft and warp, at right
    /// angles on the table, are closer to each other (positive) or farther
    /// apart (negative) on the body. In `[−1, 1]`.
    pub shear: f64,
}

impl Weave {
    /// The shear without its sign, radians: by how much the angle between
    /// weft and warp on the body is not a right angle.
    pub fn shear_angle(&self) -> f64 {
        self.shear.abs().min(1.0).asin()
    }

    /// Factors of a length from the table to the body along the two
    /// diagonals of a square of threads (the bias), the longer first:
    /// `√((a² + b² ± 2 a b |s|) / 2)` with `a`, `b` the factors of the
    /// threads and `s` the sine of the shear. With threads that keep their
    /// length, `√(1 ± |s|)`.
    pub fn bias(&self) -> [f64; 2] {
        let [a, b] = self.thread;
        let mean = f64::midpoint(a * a, b * b);
        let cross = a * b * self.shear.abs();
        [(mean + cross).sqrt(), (mean - cross).max(0.0).sqrt()]
    }
}

/// What the weave has to do on the triangle `q` of the table (mm, weft
/// along x, warp along y) to lie on the triangle `p` of the body, corner for
/// corner. `None` if either triangle has no area or a number is not finite.
pub fn weave(p: [DVec3; 3], q: [DVec2; 3]) -> Option<Weave> {
    let (e1, e2) = (p[1] - p[0], p[2] - p[0]);
    let (a, b) = (q[1] - q[0], q[2] - q[0]);
    // F takes a to e1 and b to e2. The unit vectors of the table in terms
    // of a and b: x̂ = (b.y a − a.y b) / det, ŷ = (a.x b − b.x a) / det.
    let det = a.perp_dot(b);
    let weft = (b.y * e1 - a.y * e2) / det;
    let warp = (a.x * e2 - b.x * e1) / det;
    let thread = [weft.length(), warp.length()];
    let shear = (weft.dot(warp) / (thread[0] * thread[1])).clamp(-1.0, 1.0);
    let on_body = e1.cross(e2).length_squared();
    (det != 0.0 && on_body > 0.0 && thread[0] > 0.0 && thread[1] > 0.0 && shear.is_finite())
        .then_some(Weave { thread, shear })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_stretches() {
        let p = [
            DVec3::new(1.0, 2.0, 3.0),
            DVec3::new(4.0, 2.0, 3.0),
            DVec3::new(1.0, 2.0, 7.0),
        ];
        // In the plane y = 2, counter-clockwise with x to the right and z up.
        let flat = |f: fn(f64, f64) -> DVec2| p.map(|p| f(p.x, p.z));
        let same = stretch(p, flat(DVec2::new)).expect("a triangle");
        assert!((same.sigma[0] - 1.0).abs() < 1e-14 && (same.sigma[1] - 1.0).abs() < 1e-14);
        assert!(!same.flipped);
        let wide = stretch(p, flat(|x, y| DVec2::new(3.0 * x, 0.5 * y))).expect("a triangle");
        assert!((wide.sigma[0] - 3.0).abs() < 1e-14 && (wide.sigma[1] - 0.5).abs() < 1e-14);
        assert!((wide.area() - 1.5).abs() < 1e-14 && !wide.flipped);
        let turned = stretch(p, flat(|x, y| DVec2::new(-2.0 * y, 2.0 * x))).expect("a triangle");
        assert!((turned.sigma[0] - 2.0).abs() < 1e-14 && (turned.sigma[1] - 2.0).abs() < 1e-14);
        assert!(!turned.flipped);
        let mirrored = stretch(p, flat(|x, y| DVec2::new(x, -y))).expect("a triangle");
        assert!(mirrored.flipped);
        assert_eq!(stretch([p[0], p[1], p[1]], flat(DVec2::new)), None);
        assert_eq!(stretch([p[0], p[0], p[2]], flat(DVec2::new)), None);
    }

    /// The triangle of the table with corners `q` laid on the body by the
    /// linear map with columns `weft` and `warp` (where x̂ and ŷ go), then
    /// moved.
    fn laid(q: [DVec2; 3], weft: DVec3, warp: DVec3) -> [DVec3; 3] {
        q.map(|q| DVec3::new(7.0, -3.0, 11.0) + q.x * weft + q.y * warp)
    }

    const TABLE: [DVec2; 3] = [
        DVec2::new(2.0, 1.0),
        DVec2::new(9.0, 3.0),
        DVec2::new(4.0, 8.0),
    ];

    #[test]
    fn known_weaves() {
        let close = |a: f64, b: f64| (a - b).abs() < 1e-14;
        // As it is: threads of their length, at right angles.
        let same = weave(laid(TABLE, DVec3::X, DVec3::Z), TABLE).expect("a triangle");
        assert!(close(same.thread[0], 1.0) && close(same.thread[1], 1.0));
        assert!(close(same.shear, 0.0) && close(same.shear_angle(), 0.0));
        assert!(close(same.bias()[0], 1.0) && close(same.bias()[1], 1.0));
        // The body three times as wide and half as tall as the table.
        let wide = weave(laid(TABLE, 3.0 * DVec3::X, 0.5 * DVec3::Z), TABLE).expect("a triangle");
        assert!(close(wide.thread[0], 3.0) && close(wide.thread[1], 0.5));
        assert!(close(wide.shear, 0.0));
        // Threads of their length, the warp leaning 30° towards the weft:
        // the angle between them is 60°, the diagonals are those of the
        // rhombus.
        let lean = 30f64.to_radians();
        let warp = DVec3::new(lean.sin(), 0.0, lean.cos());
        let rhombus = weave(laid(TABLE, DVec3::X, warp), TABLE).expect("a triangle");
        assert!(close(rhombus.thread[0], 1.0) && close(rhombus.thread[1], 1.0));
        assert!(close(rhombus.shear, 0.5) && close(rhombus.shear_angle(), lean));
        assert!(close(rhombus.bias()[0], 1.5f64.sqrt()) && close(rhombus.bias()[1], 0.5f64.sqrt()));
        // Leaning away: the sign of the shear, the same angle and diagonals.
        let warp = DVec3::new(-lean.sin(), 0.0, lean.cos());
        let away = weave(laid(TABLE, DVec3::X, warp), TABLE).expect("a triangle");
        assert!(close(away.shear, -0.5) && close(away.shear_angle(), lean));
        assert!(close(away.bias()[0], 1.5f64.sqrt()) && close(away.bias()[1], 0.5f64.sqrt()));
        // A stretch of 10% along the bias, nothing across: the threads take
        // half of it each, about, and turn.
        let (along, across) = (DVec3::new(1.0, 0.0, 1.0), DVec3::new(1.0, 0.0, -1.0));
        let weft = 0.5 * (1.1 * along + across);
        let warp = 0.5 * (1.1 * along - across);
        let bias = weave(laid(TABLE, weft, warp), TABLE).expect("a triangle");
        let thread = f64::midpoint(1.1f64 * 1.1, 1.0).sqrt();
        assert!(close(bias.thread[0], thread) && close(bias.thread[1], thread));
        assert!(close(bias.bias()[0], 1.1) && close(bias.bias()[1], 1.0));
    }

    #[test]
    fn the_weave_of_a_triangle_without_area_is_none() {
        let p = laid(TABLE, DVec3::X, DVec3::Z);
        // Flat triangles, on the table or on the body: two corners in one
        // place, the third on the edge of the other two.
        let on_edge = TABLE[0].lerp(TABLE[1], 0.25);
        assert_eq!(weave(p, [TABLE[0], TABLE[1], TABLE[1]]), None);
        assert_eq!(weave(p, [TABLE[0], TABLE[1], on_edge]), None);
        assert_eq!(weave(p, [TABLE[0]; 3]), None);
        assert_eq!(weave([p[0], p[1], p[1]], TABLE), None);
        assert_eq!(weave([p[0], p[1], p[0].lerp(p[1], 0.25)], TABLE), None);
        assert_eq!(weave([p[0]; 3], TABLE), None);
        // Numbers that are not.
        let mut q = TABLE;
        q[2].x = f64::NAN;
        assert_eq!(weave(p, q), None);
        let mut far = p;
        far[1].y = f64::INFINITY;
        assert_eq!(weave(far, TABLE), None);
    }

    /// How far the sine of the shear may be from the exact one, in units of
    /// [`f64::EPSILON`]: it is a dot product of two vectors of three
    /// components over two lengths.
    const SHEAR_ULPS: f64 = 16.0;

    /// How far `weft × warp × cos(shear) × σ1 σ2` may be from 1: both sides
    /// of that check lose digits on a triangle of the table that is a
    /// sliver, where the threads nearly lie on one another on the body, and
    /// neither loss is an error of [`weave`] (threads and sine are right to
    /// the rounding; `1 / det J` is the area to 1e-12 in both cases below).
    ///
    /// - The cosine is `√(1 − s²)` of the sine `s` of the shear, known to
    ///   [`SHEAR_ULPS`]: with `|s|` near 1 the subtraction cancels, and by
    ///   `d√(1 − s²) = −s ds / √(1 − s²)` the cosine is off by
    ///   `|s| δs / (1 − s²)` of itself.
    /// - [`stretch`] finds `σ2²` as `mean − spread`, two numbers near
    ///   `σ1² / 2` each right to the rounding: `σ2`, and the area `σ1 σ2`
    ///   with it, is off by about `ε (σ1 / σ2)²` of itself.
    fn area_slack(w: &Weave, s: &Stretch) -> f64 {
        let cos2 = (1.0 - w.shear * w.shear).max(f64::MIN_POSITIVE);
        let ratio = s.sigma[0] / s.sigma[1];
        1e-7 + f64::EPSILON * (SHEAR_ULPS * w.shear.abs() / cos2 + ratio * ratio)
    }

    /// The two cases the proptest below found with a slack of 1e-7 for the
    /// area whatever the triangle, both slivers on the table (95 by 148 mm
    /// and half a square millimetre; 191 by 173 mm and as much).
    ///
    /// In the first the sine of the shear is −1 + 1.3e-10 and `σ1 / σ2` is
    /// 3.8e5: the area by the threads is 6.1e-7 off the exact one and
    /// `σ1 σ2` 1.4e-6 the other way, 2.0e-6 between them for the 4.6e-5 of
    /// [`area_slack`]. In the second (`1 − s²` = 2.5e-6, `σ1 / σ2` =
    /// 7.5e4) the threads are right to 2e-11 and `σ1 σ2` is 1.3e-7 off.
    /// Every other property holds to the rounding.
    #[test]
    fn the_area_of_a_sliver_is_within_the_cancellation() {
        let first = (
            [
                DVec3::new(0.0, 0.0, 62.048_512_288_396_98),
                DVec3::new(89.603_414_124_617_9, 0.0, 0.0),
                DVec3::new(0.0, 0.0, 69.698_698_028_591_21),
            ],
            [
                DVec2::new(19.988_871_848_638_66, 56.639_975_873_929_67),
                DVec2::new(4.189_343_807_934_711, -37.691_648_073_080_47),
                DVec2::new(-4.506_939_163_706_502, -89.679_963_365_234_29),
            ],
        );
        let second = (
            [
                DVec3::new(0.0, 0.0, 55.763_418_598_194_07),
                DVec3::new(
                    -70.172_108_541_757_15,
                    74.699_347_399_865_35,
                    -29.847_923_299_294_97,
                ),
                DVec3::new(96.010_607_057_331_65, 0.0, 0.0),
            ],
            [
                DVec2::new(-98.667_893_783_592_58, -66.449_137_064_662_74),
                DVec2::new(92.215_592_900_491_23, -68.068_596_843_896_46),
                DVec2::new(73.953_031_754_842_41, -67.908_359_882_592_92),
            ],
        );
        for (k, (p, q)) in [first, second].into_iter().enumerate() {
            let w = weave(p, q).expect("a triangle");
            let s = stretch(p, q).expect("a triangle");
            let area = w.thread[0] * w.thread[1] * (1.0 - w.shear * w.shear).sqrt();
            let off = (area * s.area() - 1.0).abs();
            assert!(off < area_slack(&w, &s), "{k}: {off:e}");
            // The first is well beyond what a slack for every triangle allows.
            assert!(k == 1 || off > 1e-6, "{k}: {off:e}");
            // The threads lie between the extremes, and the same from any corner.
            let (least, most) = (1.0 / s.sigma[0], 1.0 / s.sigma[1]);
            for factor in w.thread {
                assert!(least * (1.0 - 1e-9) <= factor && factor <= most * (1.0 + 1e-9));
            }
            let again = weave([p[1], p[2], p[0]], [q[1], q[2], q[0]]).expect("a triangle");
            assert!((again.thread[0] - w.thread[0]).abs() <= 1e-9 * most);
            assert!((again.thread[1] - w.thread[1]).abs() <= 1e-9 * most);
            assert!((again.shear - w.shear).abs() <= 1e-7);
        }
    }

    use proptest::prelude::*;

    fn coordinate() -> impl Strategy<Value = f64> {
        -100.0..100.0f64
    }

    fn triangles() -> impl Strategy<Value = ([DVec3; 3], [DVec2; 3])> {
        let body = [(); 3].map(|()| [coordinate(), coordinate(), coordinate()]);
        let table = [(); 3].map(|()| [coordinate(), coordinate()]);
        (body, table)
            .prop_map(|(p, q)| (p.map(DVec3::from_array), q.map(DVec2::from_array)))
            .prop_filter("triangles with some area, counter-clockwise", |(p, q)| {
                let on_body = (p[1] - p[0]).cross(p[2] - p[0]).length();
                let on_table = (q[1] - q[0]).perp_dot(q[2] - q[0]);
                on_body > 1.0 && on_table > 1.0
            })
    }

    proptest! {
        /// The threads and the two diagonals are four directions of the
        /// table: their factors lie between the extremes over every
        /// direction, which are the inverses of the singular values; the
        /// squares of the diagonals add up to those of the threads
        /// (parallelogram law); and what the weave has to do does not
        /// depend on which corner comes first, nor on where the body is.
        #[test]
        fn the_weave_agrees_with_the_stretch((p, q) in triangles(), turn in 0.0..6.3f64) {
            let w = weave(p, q).expect("a triangle");
            let s = stretch(p, q).expect("a triangle");
            let (least, most) = (1.0 / s.sigma[0], 1.0 / s.sigma[1]);
            let slack = 1e-9 * most;
            let [long, short] = w.bias();
            for factor in [w.thread[0], w.thread[1], long, short] {
                prop_assert!(least - slack <= factor && factor <= most + slack);
            }
            prop_assert!(long >= short && (-1.0..=1.0).contains(&w.shear));
            let (threads, diagonals) = (
                w.thread[0].powi(2) + w.thread[1].powi(2),
                long * long + short * short,
            );
            prop_assert!((threads - diagonals).abs() <= 1e-12 * threads);
            // Area: weft × warp × cos(shear) is the factor of the area.
            let area = w.thread[0] * w.thread[1] * (1.0 - w.shear * w.shear).sqrt();
            prop_assert!(
                (area * s.area() - 1.0).abs() < area_slack(&w, &s),
                "{area} {}",
                s.area()
            );

            let again = weave([p[1], p[2], p[0]], [q[1], q[2], q[0]]).expect("a triangle");
            let moved = {
                let turn = glam::DQuat::from_axis_angle(DVec3::new(1.0, 2.0, -2.0) / 3.0, turn);
                weave(p.map(|p| turn * p + DVec3::new(5.0, -70.0, 31.0)), q).expect("a triangle")
            };
            for other in [again, moved] {
                prop_assert!((other.thread[0] - w.thread[0]).abs() <= 1e-9 * most);
                prop_assert!((other.thread[1] - w.thread[1]).abs() <= 1e-9 * most);
                prop_assert!((other.shear - w.shear).abs() <= 1e-7);
            }
            // The table turned a quarter: weft and warp change places, and
            // the shear its sign.
            let quarter = weave(p, q.map(DVec2::perp)).expect("a triangle");
            prop_assert!((quarter.thread[0] - w.thread[1]).abs() <= 1e-9 * most);
            prop_assert!((quarter.thread[1] - w.thread[0]).abs() <= 1e-9 * most);
            prop_assert!((quarter.shear + w.shear).abs() <= 1e-7);
        }
    }
}
