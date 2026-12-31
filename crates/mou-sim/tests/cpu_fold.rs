//! A hinge folded past 105° is pushed open (`cpu::fold`, the second term of
//! `cpu::bend`): the law, its invariants, the degenerate hinges, a known answer and a strip of
//! silk laid back on itself (`docs/plans/seta-pieghe-note.md`).

// Small whole numbers of degrees and of millimetres; the names are those of a hinge, `a b` its
// edge and `c d` the two opposite vertices.
#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::many_single_char_names
)]

mod cpu_common;
mod touch_common;

use cpu_common::{Diagonals, Sheet, buffers, buffers_uv, top_speed};
use glam::{DVec2, DVec3, Quat, Vec3, Vec4};
use mou_sim::cpu::{
    CLOTH_THICKNESS_MM, COMPRESSION_SOFT, Cloth, DENOMINATOR_FLOOR, FOLD_FROM_COS, FOLD_OPEN_FLOOR,
    FOLD_WHOLE_COS, Fabric, PlaneCollider, Settings, State, Uniforms, bend, fold, fold_torque,
};
use mou_sim::fabric::FabricPreset;
use mou_sim::touch::{TOUCH_REFRESH_GPU, TOUCH_THICKNESS_MM, TouchTuning};
use proptest::prelude::*;
use touch_common::Scene;

/// Substeps of a step in the product (D86).
const SUBSTEPS: u32 = 30;
/// The lattice of the product, mm (D188).
const PITCH_MM: f64 = 15.0;
/// The step of the central differences the gradient is checked against, mm, and how far a
/// component of the gradient may be from them, as a share of the largest.
const DIFFERENCE_MM: f64 = 1e-5;
const GRADIENT_TOL: f32 = 2e-3;
/// How far the torque of a pass may be from the law, as a share of it.
const TORQUE_TOL: f32 = 1e-3;
/// A fold of silk laid on itself is not sharper than this at rest, degrees: with the quadratic
/// term alone it closes to 172°, the two layers a thickness apart.
const LOOP_FOLD_DEG: f32 = 140.0;
/// And one step of the lattice from the fold its two layers are at least this far apart, mm.
const LOOP_GAP_MM: f32 = 6.0;
/// Two layers are never closer than this: 0.9 thicknesses (the plan of the contact).
const LEAST_GAP_MM: f32 = 0.9 * TOUCH_THICKNESS_MM;

fn product() -> Settings {
    Settings {
        substeps: SUBSTEPS,
        compression: COMPRESSION_SOFT,
        ..Settings::default()
    }
}

/// A hinge: the edge `length` long, the two opposite vertices `heights` from it with their
/// feet at the shares `feet` of the edge, folded by `fold` radians (0 flat, π back on itself)
/// to the side `side`, then turned by `turn` and moved by `moved`.
#[derive(Clone, Copy, Debug)]
struct Shape {
    length: f32,
    heights: [f32; 2],
    feet: [f32; 2],
    fold: f32,
    side: f32,
    turn: Quat,
    moved: Vec3,
}

impl Shape {
    fn vertices(&self) -> [Vec3; 4] {
        let (sin, cos) = self.fold.sin_cos();
        let [h0, h1] = self.heights;
        let [f0, f1] = self.feet;
        [
            Vec3::ZERO,
            Vec3::new(self.length, 0.0, 0.0),
            Vec3::new(f0 * self.length, h0, 0.0),
            Vec3::new(f1 * self.length, -h1 * cos, -self.side * h1 * sin),
        ]
        .map(|p| self.turn * p + self.moved)
    }
}

/// A hinge of any shape a lattice may have, folded between `low` and `high` degrees, within
/// half a metre of the origin (D65).
fn shape(low: f32, high: f32) -> impl Strategy<Value = Shape> {
    (
        5.0_f32..30.0,
        [4.0_f32..25.0, 4.0_f32..25.0],
        [-0.2_f32..1.2, -0.2_f32..1.2],
        low..high,
        prop::bool::ANY,
        [
            -1.0_f32..1.0,
            -1.0_f32..1.0,
            -1.0_f32..1.0,
            0.0_f32..std::f32::consts::TAU,
        ],
        [-500.0_f32..500.0, -500.0_f32..500.0, -500.0_f32..500.0],
    )
        .prop_map(|(length, heights, feet, degrees, side, turn, moved)| {
            let axis = Vec3::new(turn[0], turn[1], turn[2]);
            let axis = if axis.length() > 1e-3 {
                axis.normalize()
            } else {
                Vec3::Y
            };
            Shape {
                length,
                heights,
                feet,
                fold: degrees.to_radians(),
                side: if side { 1.0 } else { -1.0 },
                turn: Quat::from_axis_angle(axis, turn[3]),
                moved: Vec3::from_array(moved),
            }
        })
}

/// The fold angle of four vertices, radians, in `f64`.
fn angle(x: [DVec3; 4]) -> f64 {
    let edge = x[1] - x[0];
    let n0 = edge.cross(x[2] - x[0]);
    let n1 = (x[3] - x[0]).cross(edge);
    n0.cross(n1).length().atan2(n0.dot(n1))
}

fn angle_of(x: [Vec3; 4]) -> f64 {
    angle(x.map(Vec3::as_dvec3))
}

/// The weights of a hinge whose energy is `½·k_bend·c²·…` with `c² = 1`, whatever its shape:
/// only the product of the last two is read by `fold`, and with the two triangles as they
/// are it comes to `c²`.
fn weights(x: [Vec3; 4]) -> [f32; 4] {
    let edge = x[1] - x[0];
    let (n0, n1) = (edge.cross(x[2] - x[0]), (x[3] - x[0]).cross(edge));
    let k = (edge.length_squared() / (n0.length() * n1.length())).sqrt();
    [2.0 * k, 0.0, -k, -k]
}

/// The inverse area of a vertex of the lattice of the product, 1/mm², and the compliance of
/// silk at the substeps of the product.
const W: f32 = 1.0 / (PITCH_MM * PITCH_MM) as f32;

fn silk() -> Fabric {
    FabricPreset::Seta.fabric()
}

fn alpha_of_silk() -> f32 {
    Uniforms::new(&silk(), &product()).alpha_bend
}

/// The energy of a loop between the two triangles of a hinge, over `k_bend·c²`: one over the
/// distance between them one step from the fold, `2·h·cos(θ/2)`, with the constant that
/// gives it the torque of the quadratic model at the right angle. In `f64`.
fn loop_energy(theta: f64) -> f64 {
    std::f64::consts::SQRT_2 / (0.5 * theta).cos()
}

/// The torque of the loop: the slope of its energy, by central differences.
fn loop_torque(theta: f64) -> f64 {
    let d = 1e-6;
    (loop_energy(theta + d) - loop_energy(theta - d)) / (2.0 * d)
}

/// The whole torque of a hinge over `k_bend·c²`: the quadratic model's, `sin θ`, and what
/// `fold_torque` adds. The angle in tenths of a degree.
fn torque_at(tenths: u32) -> f64 {
    let theta = (f64::from(tenths) / 10.0).to_radians();
    theta.sin() + f64::from(fold_torque(theta.cos() as f32)[0])
}

/// Up to 105° nothing is added. From 120° on the torque is that of a loop, whose energy goes
/// as one over the distance between the two layers. In between it goes from the one to the
/// other without a step and without a corner. Where the torque of the quadratic model fell to
/// nothing, it now sags by a thirtieth between 90° and 105° and rises from there on. The
/// second number of `fold_torque` is the slope of the first, and the Newton step it gives
/// goes back by less than the fold has passed 103°.
#[test]
fn the_torque_of_a_fold_is_that_of_a_loop() {
    let from = f64::from(FOLD_FROM_COS).acos().to_degrees();
    let whole = f64::from(FOLD_WHOLE_COS).acos().to_degrees();
    assert!((from - 105.0).abs() < 1e-4 && (whole - 120.0).abs() < 1e-4);
    for tenths in 0..=1770_u32 {
        let degrees = f64::from(tenths) / 10.0;
        let theta = degrees.to_radians();
        let [extra, slope] = fold_torque(theta.cos() as f32).map(f64::from);
        if tenths < 1050 {
            assert_eq!([extra, slope], [0.0, 0.0], "{degrees}°");
            if tenths >= 900 {
                assert!(theta.sin() > 0.965, "{degrees}°");
            }
            continue;
        }
        let torque = theta.sin() + extra;
        if degrees >= whole {
            let of_loop = loop_torque(theta);
            assert!(
                (torque - of_loop).abs() < 1e-3 * of_loop,
                "{degrees}°: {torque} against {of_loop}"
            );
        } else {
            // Fading in: more than the quadratic model's, less than the loop's.
            assert!(
                extra >= 0.0 && torque <= loop_torque(theta) + 1e-6,
                "{degrees}°"
            );
        }
        // Within a degree of 105° it is still the thirtieth under the peak, and from there on
        // a tenth of a degree on it is no smaller.
        let next = torque_at(tenths + 1);
        if tenths < 1060 {
            assert!(torque > 0.965, "{degrees}°: {torque}");
        } else {
            assert!(next >= torque - 1e-6, "{degrees}°: {torque} then {next}");
        }
        if (1060..=1750).contains(&tenths) {
            // The slope, by central differences of the first number a tenth of a degree
            // either side.
            let around = (torque_at(tenths + 1) - (theta + 0.1_f64.to_radians()).sin())
                - (torque_at(tenths - 1) - (theta - 0.1_f64.to_radians()).sin());
            let by_difference = around / 0.2_f64.to_radians();
            assert!(
                (slope - by_difference).abs() < 2e-2 * by_difference.abs().max(0.1),
                "{degrees}°: {slope} against {by_difference}"
            );
            // The Newton step of the hinge alone.
            let newton = extra / slope;
            assert!(newton > 0.0, "{degrees}°: {extra} over {slope}");
            assert!(
                theta - newton > 103.0_f64.to_radians(),
                "{degrees}°: a step of {}°",
                newton.to_degrees()
            );
        }
    }
    // No step at 105°: a fifth of a degree past it less than a thousandth of the torque is
    // added.
    let just_past = fold_torque((105.2_f32).to_radians().cos())[0];
    assert!(just_past > 0.0 && just_past < 1e-3, "{just_past}");
    // Folded flat the pole is cut off, and the numbers are numbers.
    for cos in [-1.0, -1.0 + 0.5 * FOLD_OPEN_FLOOR, -2.0] {
        let [extra, slope] = fold_torque(cos);
        assert!(extra.is_finite() && slope.is_finite());
        assert_eq!(fold_torque(cos), fold_torque(FOLD_OPEN_FLOOR - 1.0));
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    /// Up to 105° a hinge has no second term, whatever its shape and wherever it is.
    #[test]
    fn up_to_105_degrees_nothing_is_added(shape in shape(0.0, 104.5)) {
        let x = shape.vertices();
        prop_assert_eq!(fold(x, [W; 4], weights(x), alpha_of_silk()), None);
    }

    /// Past it the four directions are the gradient of the fold angle (central differences
    /// in `f64`), they push nothing and they turn nothing: the sum of the four is zero and so
    /// is the sum of their moments.
    #[test]
    fn the_four_directions_are_the_gradient_of_the_angle(shape in shape(106.0, 176.0)) {
        let x = shape.vertices();
        let fold = fold(x, [W; 4], weights(x), alpha_of_silk()).expect("past 105°");
        let largest = fold.gradient.iter().map(|g| g.length()).fold(0.0, f32::max);
        prop_assert!(largest > 0.0 && fold.step.is_finite());
        let exact = x.map(Vec3::as_dvec3);
        for (i, got) in fold.gradient.iter().enumerate() {
            for axis in 0..3 {
                let mut step = DVec3::ZERO;
                step[axis] = DIFFERENCE_MM;
                let (mut more, mut less) = (exact, exact);
                more[i] += step;
                less[i] -= step;
                let slope = ((angle(more) - angle(less)) / (2.0 * DIFFERENCE_MM)) as f32;
                prop_assert!(
                    (got[axis] - slope).abs() <= GRADIENT_TOL * largest,
                    "vertex {} axis {}: {} against {}", i, axis, got[axis], slope
                );
            }
        }
        let sum: Vec3 = fold.gradient.iter().sum();
        prop_assert!(sum.length() <= 1e-4 * largest, "pushes: {sum}");
        let middle = (x[0] + x[1] + x[2] + x[3]) / 4.0;
        let moment: Vec3 = (0..4).map(|i| (x[i] - middle).cross(fold.gradient[i])).sum();
        let arm = (0..4).map(|i| (x[i] - middle).length()).fold(0.0, f32::max);
        prop_assert!(moment.length() <= 1e-3 * arm * largest, "turns: {moment}");
    }

    /// One pass opens the fold and does not throw it open: the angle after is smaller, and
    /// still past the right angle. With the compliance of silk, and with none at all, where
    /// the step is the whole Newton step of the hinge. From 108°: nearer 105° the push fades
    /// to less than a coordinate 500 mm from the origin can show.
    #[test]
    fn a_pass_opens_a_fold_and_not_past_the_right_angle(
        shape in shape(108.0, 176.0),
        stiff in prop::bool::ANY,
        valence in 1_u8..9,
    ) {
        let x = shape.vertices();
        let alpha = if stiff { 0.0 } else { alpha_of_silk() };
        let shares = [W * f32::from(valence); 4];
        let fold = fold(x, shares, weights(x), alpha).expect("past 105°");
        prop_assert!(fold.step > 0.0);
        let mut after = x;
        for (p, g) in after.iter_mut().zip(fold.gradient) {
            *p -= g * (W * fold.step);
        }
        let (before, now) = (angle_of(x), angle_of(after));
        prop_assert!(now < before, "{} to {}", before.to_degrees(), now.to_degrees());
        prop_assert!(
            now > std::f64::consts::FRAC_PI_2,
            "{} to {}", before.to_degrees(), now.to_degrees()
        );
    }

    /// Hinges with nothing to fold: a triangle that is a line, an edge that is a point,
    /// two vertices in one place. Nothing is added, or what is added is a number.
    #[test]
    fn a_hinge_with_a_triangle_of_no_area_adds_numbers_or_nothing(
        shape in shape(106.0, 179.0),
        which in 0_usize..6,
    ) {
        let mut x = shape.vertices();
        match which {
            // The second triangle is a line: its vertex on the edge, at an end, in the middle.
            0 => x[3] = x[0],
            1 => x[3] = x[1],
            2 => x[3] = x[0].midpoint(x[1]),
            // The first triangle is a line.
            3 => x[2] = x[0] + (x[1] - x[0]) * 0.3,
            // The edge is a point.
            4 => x[1] = x[0],
            // The two opposite vertices in one place: folded flat.
            _ => x[3] = x[2],
        }
        // Weights of an honest hinge of that size: the shape as it was.
        let k = weights(shape.vertices());
        for alpha in [0.0, alpha_of_silk()] {
            if let Some(fold) = fold(x, [W; 4], k, alpha) {
                prop_assert!(fold.step.is_finite(), "{fold:?}");
                for g in fold.gradient {
                    prop_assert!(g.is_finite(), "{fold:?}");
                    prop_assert!((g * (W * fold.step)).is_finite(), "{fold:?}");
                }
            }
        }
    }
}

/// The cases by hand: flat, short of 105°, a line for a triangle, folded flat.
#[test]
fn the_hinges_with_nothing_to_open() {
    let hinge = |fold: f32| Shape {
        length: 15.0,
        heights: [15.0, 15.0],
        feet: [0.0, 1.0],
        fold,
        side: 1.0,
        turn: Quat::IDENTITY,
        moved: Vec3::ZERO,
    };
    let alpha = alpha_of_silk();
    let x = hinge(0.0).vertices();
    assert_eq!(fold(x, [W; 4], weights(x), alpha), None, "flat");
    let x = hinge(std::f32::consts::FRAC_PI_2 + 1e-3).vertices();
    assert_eq!(
        fold(x, [W; 4], weights(x), alpha),
        None,
        "past a right angle"
    );
    let x = hinge(104.9_f32.to_radians()).vertices();
    assert_eq!(fold(x, [W; 4], weights(x), alpha), None, "short of 105°");
    // Just past it the step is next to nothing: no jump at 105°.
    let x = hinge(105.1_f32.to_radians()).vertices();
    let just = fold(x, [W; 4], weights(x), alpha).expect("past it");
    assert!(just.step.abs() * W / (PITCH_MM as f32) < 1e-4, "{just:?}");
    // A triangle that is a line has no angle.
    let k = weights(hinge(2.0).vertices());
    let mut x = hinge(2.0).vertices();
    x[3] = x[0].midpoint(x[1]);
    assert_eq!(fold(x, [W; 4], k, alpha), None, "a line for a triangle");
    let mut x = hinge(2.0).vertices();
    x[1] = x[0];
    assert_eq!(fold(x, [W; 4], k, alpha), None, "a point for an edge");
    // Folded flat there is no side to open to: the four directions are zero.
    let mut x = hinge(2.0).vertices();
    x[3] = x[2];
    let flat = fold(x, [W; 4], k, alpha).expect("folded flat is past 105°");
    assert!(flat.step.is_finite());
    assert_eq!(flat.gradient, [Vec3::ZERO; 4], "folded flat");
    // Pinned all four, nothing is divided by nothing.
    let x = hinge(2.5).vertices();
    let pinned = fold(x, [0.0; 4], weights(x), 0.0).expect("past it");
    assert!(pinned.step.is_finite(), "{pinned:?}");
}

/// A square of the lattice cut by its diagonal, the hinge on the diagonal: three vertices
/// pinned, the fourth free. Returns the buffers and the place of the four folded by `theta`.
fn flap(theta: f64) -> (mou_sim::cpu::ClothBuffers, Vec<Vec3>, [usize; 4]) {
    let uv = [
        DVec2::new(0.0, 0.0),
        DVec2::new(PITCH_MM, 0.0),
        DVec2::new(PITCH_MM, PITCH_MM),
        DVec2::new(0.0, PITCH_MM),
    ];
    let tris = [0, 1, 2, 0, 2, 3];
    let buffers = buffers_uv(&uv, &tris, &[]);
    assert_eq!(buffers.hinges.len(), 1);
    let [a, b, c, d] = buffers.hinges[0].v.map(|v| v as usize);
    // The edge along x, the first triangle in the plane z = 0, the second turned about the
    // edge: at 0 it is flat, at π it lies on the first.
    let edge = uv[b] - uv[a];
    let along = edge.normalize();
    let across = along.perp();
    let place = |v: usize, turn: f64| {
        let p = uv[v] - uv[a];
        let (s, h) = (p.dot(along), p.dot(across));
        Vec3::new(s as f32, (h * turn.cos()) as f32, (h * turn.sin()) as f32)
    };
    let mut at = vec![Vec3::ZERO; 4];
    at[a] = place(a, 0.0);
    at[b] = place(b, 0.0);
    at[c] = place(c, 0.0);
    at[d] = place(d, theta);
    (buffers, at, [a, b, c, d])
}

/// A known answer: one pass of `bend` turns the free triangle of a hinge with the torque of
/// the law, `k_bend·c²·sin θ` up to 105° and that of a loop from 120°, with
/// `c² = |e|²/(A0 + A1)`, 2 for a square cut by its diagonal; in between, the quadratic
/// model's and what `fold_torque` says. Read from how far the free vertex goes along the
/// normal of its triangle, in a cloth soft enough for the step to be the force itself.
#[test]
fn a_pass_turns_a_triangle_with_the_torque_of_the_law() {
    // Soft: the compliance is a thousand million times what the hinge adds to it.
    let soft = Fabric {
        bend: 1e-3,
        ..silk()
    };
    let u = Uniforms::new(&soft, &product());
    let side = PITCH_MM as f32;
    let c2 = 2.0;
    for degrees in [
        20.0_f64, 60.0, 89.0, 95.0, 104.0, 110.0, 115.0, 120.0, 150.0, 170.0,
    ] {
        let theta = degrees.to_radians();
        let (buffers, at, [a, b, c, d]) = flap(theta);
        let cloth = buffers.view();
        let mut state = State::new(&at, &buffers.inv_area);
        for v in [a, b, c] {
            state.pin(v);
        }
        let w = state.pos[d].w;
        bend(&mut state, &cloth, &u);
        let moved = state.disp[d].truncate();
        // The normal of the free triangle, towards the side that opens the fold, and how far
        // the free vertex is from the edge.
        let edge = (at[b] - at[a]).normalize();
        let arm = at[d] - at[a];
        let height = (arm - edge * arm.dot(edge)).length();
        assert!((height - side / 2.0_f32.sqrt()).abs() < 1e-4);
        let normal = edge.cross(arm).normalize();
        let opening = if (at[c] - at[a]).dot(normal) > 0.0 {
            -normal
        } else {
            normal
        };
        let torque = moved.dot(opening) * height * u.alpha_bend / w;
        let law = if degrees <= 105.0 {
            theta.sin()
        } else if degrees >= 120.0 {
            loop_torque(theta)
        } else {
            theta.sin() + f64::from(fold_torque(theta.cos() as f32)[0])
        };
        let law = c2 * law as f32;
        println!("{degrees}°: torque {torque:.4}, the law {law:.4}");
        assert!(
            (torque - law).abs() < TORQUE_TOL * law,
            "{degrees}°: {torque} against {law}"
        );
    }
}

/// The quadratic term as it was before the folds, operation by operation: what `bend` must
/// still do, to the bit, to a cloth that is not whole yet and to one that folds nowhere past
/// 105°.
fn quadratic_alone(state: &mut State, cloth: &Cloth<'_>, u: &Uniforms) {
    let pos = state.pos.clone();
    let rows = cloth.vert_hinges;
    let row = |v: usize| &rows.entries[rows.offsets[v] as usize..rows.offsets[v + 1] as usize];
    let count = |v: usize| (rows.offsets[v + 1] - rows.offsets[v]) as f32;
    for v in 0..pos.len() {
        let mut sum = Vec3::ZERO;
        for &entry in row(v) {
            let hinge = &cloth.hinges[(entry / 4) as usize];
            let [i0, i1, i2, i3] = hinge.v.map(|i| i as usize);
            let k = hinge.k;
            let p0 = pos[i0].truncate();
            let q = (pos[i1].truncate() - p0) * k[1]
                + (pos[i2].truncate() - p0) * k[2]
                + (pos[i3].truncate() - p0) * k[3];
            let denominator = count(i0) * pos[i0].w * (k[0] * k[0])
                + count(i1) * pos[i1].w * (k[1] * k[1])
                + count(i2) * pos[i2].w * (k[2] * k[2])
                + count(i3) * pos[i3].w * (k[3] * k[3])
                + u.alpha_bend;
            let scale = -(pos[v].w * k[(entry % 4) as usize]) / denominator.max(DENOMINATOR_FLOOR);
            sum += q * scale;
        }
        state.delta[v] = sum.extend(0.0);
        if pos[v].w > 0.0 {
            state.pos[v] += sum.extend(0.0);
            state.disp[v] += sum.extend(0.0);
        }
    }
}

/// A sheet of the lattice of the product folded in a zigzag: by `turn` degrees (0 flat) at
/// every third column, with a ripple along the folds so that no sum is of zeros.
fn zigzag(turn: f32) -> (Sheet, Vec<Vec3>) {
    let sheet = Sheet::new(12, 6, PITCH_MM, Diagonals::Alternate);
    let half = (0.5 * turn).to_radians();
    let place = sheet
        .xy
        .iter()
        .map(|p| {
            let (column, rest) = ((p.x / (3.0 * PITCH_MM)).floor(), p.x % (3.0 * PITCH_MM));
            let (rest, column) = (rest as f32, column as i32);
            // Each leg of three columns leans by half the turn, one way and then the other.
            let (sin, cos) = half.sin_cos();
            let leg = 3.0 * PITCH_MM as f32;
            let up = if column % 2 == 0 { rest } else { leg - rest };
            Vec3::new(
                (column as f32 * leg + rest) * cos,
                p.y as f32,
                up * sin + 0.3 * (p.y as f32 / 20.0).sin(),
            )
        })
        .collect();
    (sheet, place)
}

fn sharpest(state: &State, cloth: &Cloth<'_>) -> f64 {
    cloth
        .hinges
        .iter()
        .map(|h| angle_of(h.v.map(|v| state.pos[v as usize].truncate())))
        .fold(0.0, f64::max)
}

/// The cloth that folds nowhere past 105°, and the cloth that is not whole yet, are
/// bent by the quadratic term alone, to the bit; the cloth that is whole and folded past it
/// is not.
#[test]
fn where_nothing_is_folded_the_pass_is_the_one_of_before() {
    let same = |a: &State, b: &State| {
        let bits = |v: &[Vec4]| -> Vec<u32> {
            v.iter()
                .flat_map(|p| p.to_array().map(f32::to_bits))
                .collect()
        };
        bits(&a.pos) == bits(&b.pos) && bits(&a.disp) == bits(&b.disp)
    };
    let fabric = silk();
    for (turn, growth, folded) in [
        (30.0, 1.0, false),
        (100.0, 1.0, false),
        (110.0, 1.0, true),
        (150.0, 1.0, true),
        (150.0, 0.99, false),
        (150.0, 0.0, false),
    ] {
        let (sheet, place) = zigzag(turn);
        let buffers = buffers(&sheet, &[]);
        let cloth = buffers.view();
        let u = Uniforms::new(
            &fabric,
            &Settings {
                growth,
                ..product()
            },
        );
        let mut state = State::new(&place, &buffers.inv_area);
        state.pin(0);
        let mut before = state.clone();
        let past = sharpest(&state, &cloth).to_degrees() > 105.0;
        assert_eq!(past, turn > 105.0, "zigzag of {turn}°");
        bend(&mut state, &cloth, &u);
        quadratic_alone(&mut before, &cloth, &u);
        assert!(state.is_finite());
        assert_eq!(
            !same(&state, &before),
            folded,
            "zigzag of {turn}°, growth {growth}"
        );
    }
}

/// What a strip laid back on itself is after 8 s: the sharpest fold in degrees, how far apart
/// its two layers are one step of the lattice from the fold, how far the end lies over the
/// start, the least distance there ever was between two parts of it that may touch, mm, and
/// the step it has been at rest from.
struct LaidBack {
    fold_deg: f32,
    gap: f32,
    end: f32,
    least: f32,
    rest_at: Option<u32>,
}

/// A strip of `fabric` on the lattice of the product, laid back on itself on a table and left
/// to itself for 8 s with the contact of the product, the cloth whole (`growth` 1) or not: not
/// whole, it is bent by the quadratic term alone, as every cloth was. It never goes through
/// itself.
fn laid_back(fabric: &Fabric, growth: f32) -> LaidBack {
    /// Squares along the strip and across it; the fold is in the middle.
    const LONG: usize = 20;
    const WIDE: usize = 4;
    /// Radius of the fold at the start, mm.
    const RADIUS_MM: f32 = 6.0;
    const FLOOR: PlaneCollider = PlaneCollider {
        point: Vec3::ZERO,
        normal: Vec3::Y,
    };
    let settings = Settings {
        growth,
        ..product()
    };
    let strip = Sheet::new(LONG, WIDE, PITCH_MM, Diagonals::Alternate);
    let straight = 0.5 * LONG as f32 * PITCH_MM as f32;
    let arc = std::f32::consts::PI * RADIUS_MM;
    let place: Vec<Vec3> = strip
        .xy
        .iter()
        .map(|p| {
            let (s, z) = (p.x as f32, p.y as f32);
            let (x, y) = if s <= straight {
                (s, 0.0)
            } else if s <= straight + arc {
                let turn = (s - straight) / RADIUS_MM;
                (
                    straight + RADIUS_MM * turn.sin(),
                    RADIUS_MM * (1.0 - turn.cos()),
                )
            } else {
                (straight - (s - straight - arc), 2.0 * RADIUS_MM)
            };
            Vec3::new(x, CLOTH_THICKNESS_MM + y, z)
        })
        .collect();
    let mut scene = Scene::default();
    scene.add_sheet(&strip, &place);
    let mut rig = scene.rig(&[], fabric).with_edges();
    rig.tuning = TouchTuning::GPU;
    let mut state = rig.state();
    let (mut rest_at, mut least) = (None, f32::MAX);
    for n in 1..=480 {
        rig.step(&mut state, fabric, &settings, &FLOOR, TOUCH_REFRESH_GPU);
        assert!(state.is_finite(), "not a number at step {n}");
        least = least.min(rig.free_gap(&state));
        if n % 10 == 0 {
            assert_eq!(rig.crossings(&state), 0, "crossed at step {n}");
        }
        if top_speed(&state) < 1.0 {
            rest_at.get_or_insert(n);
        } else {
            rest_at = None;
        }
    }
    let fold_deg = sharpest(&state, &rig.cloth()).to_degrees() as f32;
    // The two layers one step of the lattice from the fold: the columns beside the one that
    // went furthest.
    let column = |i: usize| -> f32 {
        (0..=WIDE)
            .map(|j| state.pos[strip.index(i, j)].y)
            .sum::<f32>()
            / (WIDE + 1) as f32
    };
    let reach = |i: usize| state.pos[strip.index(i, WIDE / 2)].x;
    let middle = (1..LONG)
        .max_by(|&a, &b| reach(a).total_cmp(&reach(b)))
        .expect("columns");
    LaidBack {
        fold_deg,
        gap: (column(middle + 1) - column(middle - 1)).abs(),
        end: column(LONG) - column(0),
        least,
        rest_at,
    }
}

/// The simple panel. With the quadratic term alone the fold of the strip closes until the
/// contact stops it, its two layers a thickness apart one step from the fold: 180° less the
/// angle a thickness is seen under from a step of the lattice, 172.4°, the pressed crease of
/// the skirts. Pushed open it keeps a loop, comes to rest, and away from the fold the upper
/// half still lies on the lower. In silk, where the crease was seen, and in the Tela the
/// contact was tuned in: the loop does not make it tremble, nor let two layers nearer than
/// it holds them.
#[test]
fn silk_laid_back_on_itself_keeps_a_loop() {
    let closed = 180.0
        - 2.0
            * (0.5 * TOUCH_THICKNESS_MM / PITCH_MM as f32)
                .asin()
                .to_degrees();
    let before = laid_back(&silk(), 0.99);
    println!(
        "silk laid back on itself, the quadratic term alone: sharpest {:.1}°, the layers \
         {:.1} mm apart one step from the fold, at rest from step {:?}",
        before.fold_deg, before.gap, before.rest_at
    );
    assert!(
        (before.fold_deg - closed).abs() < 1.0,
        "alone the fold closed to {}°, and the contact stops it at {closed}°",
        before.fold_deg
    );
    for (name, fabric) in [("silk", silk()), ("Tela", Fabric::TELA)] {
        let now = laid_back(&fabric, 1.0);
        println!(
            "{name} laid back on itself, pushed open: sharpest {:.1}°, the layers {:.1} mm \
             apart one step from the fold, the end {:.2} mm over the start, never nearer \
             than {:.2} mm, at rest from step {:?}",
            now.fold_deg, now.gap, now.end, now.least, now.rest_at
        );
        assert!(now.rest_at.is_some(), "{name}: not at rest after 8 s");
        assert!(
            now.fold_deg < LOOP_FOLD_DEG,
            "{name}: the fold closed to {}°",
            now.fold_deg
        );
        assert!(
            now.gap > LOOP_GAP_MM,
            "{name}: the layers are {} mm apart at the fold",
            now.gap
        );
        assert!(
            now.least >= LEAST_GAP_MM,
            "{name}: the strip came to {} mm of itself",
            now.least
        );
        assert!(
            (now.end - TOUCH_THICKNESS_MM).abs() < 0.2,
            "{name}: the end lies {} mm over the start",
            now.end
        );
    }
}
