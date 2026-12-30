//! The legs of a garment with ease (`body::legs`, D164), on the bodies of the nine sizes:
//!
//! 1. at no amount nothing moves, and at any amount no vertex above the groin does, bit for bit;
//! 2. nothing goes into the body, the two legs are mirror images to the bit and neither
//!    crosses the middle;
//! 3. the knee is bridged: down the leg the girth has no hollow;
//! 4. the hem lets a foot through, the amount moves the surface without jumps, a body that is
//!    not one does not panic, and nothing is allocated at steady state (`body_ease_no_alloc.rs`).

#![cfg(feature = "body")]

use std::sync::LazyLock;

use glam::Vec3A;
use mou_mesh::VertexId;
use mou_mesh::body::{
    BodyAsset, EaseField, EaseWorkspace, Fitter, FormStencil, FormWorkspace, LandmarkKey,
    LegStencil, LegWorkspace, MirrorMap, MorphWeights, SIZES_IT, apply_ease, apply_form,
    apply_legs, apply_morph, leg_amount,
};
use proptest::prelude::*;

const EASE_MM: f32 = 10.0;
/// The groin ends this far above the crotch, mm.
const GROIN_TOP_MM: f32 = 80.0;

static BODY: LazyLock<BodyAsset> = LazyLock::new(|| {
    BodyAsset::decode(include_bytes!("../../../assets/body/female-v1.moubody")).expect("decodes")
});
static LEGS: LazyLock<LegStencil> = LazyLock::new(|| LegStencil::new(&BODY).expect("legs"));

/// A size with an ease of [`EASE_MM`]: the normals of its form and the surface before the legs.
struct Eased {
    size: u32,
    normals: Vec<Vec3A>,
    surface: Vec<Vec3A>,
    crotch: f32,
}

static SIZES: LazyLock<Vec<Eased>> = LazyLock::new(|| {
    let stencil = FormStencil::new(&BODY).expect("a form");
    let mut fitter = Fitter::new(&BODY);
    let n = BODY.neutral.len();
    let (mut form_ws, mut ease_ws) = (FormWorkspace::default(), EaseWorkspace::default());
    let sizes = SIZES_IT.iter().map(|row| {
        let mut weights = MorphWeights::zero();
        fitter.fit(&row.measurements(), &mut weights);
        let (mut skin, mut form) = (vec![Vec3A::ZERO; n], vec![Vec3A::ZERO; n]);
        apply_morph(&BODY, &weights, &mut skin);
        apply_form(&stencil, &skin, 1.0, &mut form_ws, &mut form);
        let mut normals = vec![Vec3A::ZERO; n];
        mou_mesh::vertex_normals(&BODY.topology, &form, &mut normals);
        let mut field = EaseField::new();
        field.rebuild(&BODY, &form, &mut ease_ws);
        let mut surface = vec![Vec3A::ZERO; n];
        apply_ease(&field, &form, EASE_MM, &mut surface);
        let crotch = BODY
            .refs
            .landmark_position(LandmarkKey::Crotch, &BODY.topology, &surface);
        #[allow(clippy::cast_possible_truncation)]
        let crotch = crotch.expect("a crotch").y as f32;
        Eased {
            size: row.size,
            normals,
            surface,
            crotch,
        }
    });
    sizes.collect()
});

fn legs(of: &Eased, amount: f32) -> (Vec<Vec3A>, f32) {
    let mut out = of.surface.clone();
    let mut ws = LegWorkspace::default();
    let most = apply_legs(&LEGS, amount, &mut ws, &of.normals, &mut out);
    (out, most)
}

fn bits(p: Vec3A) -> [u32; 3] {
    p.to_array().map(f32::to_bits)
}

/// The points where the edges of the left leg of `pos` cross the level `y`.
fn section(pos: &[Vec3A], y: f32) -> Vec<Vec3A> {
    let topo = &BODY.topology;
    let edges = topo.edges().map(|e| topo.edge_vertices(e));
    let points = edges.filter_map(|[a, b]| {
        let (a, b) = (pos[a.index()], pos[b.index()]);
        ((a.y - y) * (b.y - y) < 0.0 && a.x > 0.0 && b.x > 0.0)
            .then(|| a.lerp(b, (y - a.y) / (b.y - a.y)))
    });
    points.collect()
}

/// The girth of the hull of points of a level, by its width in every direction (Cauchy).
fn girth(points: &[Vec3A]) -> f32 {
    let steps = 180_u8;
    let widths = (0..steps).map(|k| {
        let a = (f32::from(k) * 180.0 / f32::from(steps)).to_radians();
        let along = points.iter().map(|p| p.x * a.cos() + p.z * a.sin());
        let (low, high) = along.fold((f32::MAX, f32::MIN), |(l, h), d| (l.min(d), h.max(d)));
        high - low
    });
    widths.sum::<f32>() * std::f32::consts::PI / f32::from(steps)
}

#[test]
fn no_amount_moves_nothing_and_nothing_above_the_groin_moves() {
    for of in SIZES.iter() {
        for amount in [0.0, -1.0, f32::NAN] {
            let (out, most) = legs(of, amount);
            assert_eq!(most, 0.0);
            assert!(
                out.iter()
                    .zip(&of.surface)
                    .all(|(a, b)| bits(*a) == bits(*b))
            );
        }
        let (out, most) = legs(of, 1.0);
        assert!(most > 20.0, "{}: {most}", of.size);
        for (v, (now, was)) in out.iter().zip(&of.surface).enumerate() {
            if was.y > of.crotch + GROIN_TOP_MM {
                assert_eq!(bits(*now), bits(*was), "{} vertex {v}", of.size);
            }
        }
    }
    assert_eq!(leg_amount(0.0), 0.0);
    assert_eq!(leg_amount(f32::NAN), 0.0);
    assert_eq!(leg_amount(20.0), 1.0);
}

#[test]
fn the_legs_are_mirror_images_on_their_side_of_the_middle() {
    let mirror = MirrorMap::new(&BODY).expect("the body is its own mirror image");
    for of in SIZES.iter() {
        let (out, _) = legs(of, 1.0);
        for v in 0..out.len() {
            #[allow(clippy::cast_possible_truncation)]
            let twin = mirror.vertex(VertexId(v as u32)).index();
            assert!(
                out[twin] == out[v] * Vec3A::new(-1.0, 1.0, 1.0),
                "vertex {v}"
            );
            let (now, was) = (out[v], of.surface[v]);
            assert!(
                now.x * was.x >= 0.0,
                "{} vertex {v}: {was} to {now}",
                of.size
            );
        }
    }
}

/// The girth of a leg grows only, and between the thigh and the hem it has no waist: that of a
/// level is never under the straight line between those 100 mm above and below by more than a
/// few millimetres. On the surface with the ease alone the knee is some 20 mm under it.
#[test]
fn the_leg_has_no_knee_and_lets_the_foot_through() {
    for of in SIZES.iter() {
        let (out, _) = legs(of, 1.0);
        let hollow = |pos: &[Vec3A]| {
            let at = |y: f32| girth(&section(pos, y));
            let levels = (0..18_u8).map(|k| 210.0 + 20.0 * f32::from(k));
            levels
                .map(|y| f32::midpoint(at(y - 100.0), at(y + 100.0)) - at(y))
                .fold(f32::MIN, f32::max)
        };
        let (was, now) = (hollow(&of.surface), hollow(&out));
        let hem = girth(&section(&out, 110.0));
        println!(
            "{}: hollow {was:.1} to {now:.1} mm, hem {hem:.0} mm",
            of.size
        );
        assert!(was > 10.0 && now < 5.0, "{}: {was} to {now}", of.size);
        assert!(hem > 340.0, "{}: {hem}", of.size);
        for y in [150.0, 300.0, 450.0, 600.0] {
            let (a, b) = (girth(&section(&of.surface, y)), girth(&section(&out, y)));
            assert!(b >= a - 0.5, "{} at {y}: {a} to {b}", of.size);
        }
    }
}

#[test]
fn a_body_that_is_not_one_does_not_panic() {
    let of = &SIZES[3];
    let mut holed = of.surface.clone();
    for p in holed.iter_mut().step_by(7) {
        *p = Vec3A::NAN;
    }
    let n = of.surface.len();
    let huge = of.surface.iter().map(|p| *p * 1e30).collect();
    let flat = of
        .surface
        .iter()
        .map(|p| *p * Vec3A::new(1.0, 1.0, 0.0))
        .collect();
    let upside = of
        .surface
        .iter()
        .map(|p| *p * Vec3A::new(1.0, -1.0, 1.0))
        .collect();
    let mut ws = LegWorkspace::default();
    for mut surface in [
        holed,
        vec![Vec3A::ZERO; n],
        vec![Vec3A::INFINITY; n],
        huge,
        flat,
        upside,
    ] {
        apply_legs(&LEGS, 1.0, &mut ws, &of.normals, &mut surface);
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]

    /// A little more amount is a little more leg, and a used workspace gives the same bytes.
    #[test]
    fn the_amount_moves_the_legs_without_jumps(k in 0..9_usize, amount in 0.0..0.99_f32) {
        let of = &SIZES[k];
        let (a, _) = legs(of, amount);
        let (b, _) = legs(of, amount + 0.01);
        let far = a.iter().zip(&b).map(|(a, b)| a.distance(*b)).fold(0.0, f32::max);
        prop_assert!(far < 1.5, "{} at {amount}: {far} mm", of.size);
        let mut ws = LegWorkspace::default();
        let other = &SIZES[(k + 4) % 9];
        apply_legs(&LEGS, 1.0, &mut ws, &other.normals, &mut other.surface.clone());
        let mut again = of.surface.clone();
        apply_legs(&LEGS, amount, &mut ws, &of.normals, &mut again);
        prop_assert!(a.iter().zip(&again).all(|(a, b)| bits(*a) == bits(*b)));
    }

    /// Any body scaled and stretched keeps the rules: finite, outside the middle.
    #[test]
    fn stretched_bodies_keep_their_legs(k in 0..9_usize, wide in 0.7..1.4_f32, tall in 0.7..1.3_f32) {
        let of = &SIZES[k];
        let by = Vec3A::new(wide, tall, wide);
        let was: Vec<Vec3A> = of.surface.iter().map(|p| *p * by).collect();
        let mut now = was.clone();
        apply_legs(&LEGS, 1.0, &mut LegWorkspace::default(), &of.normals, &mut now);
        for (a, b) in was.iter().zip(&now) {
            prop_assert!(b.is_finite() && a.x * b.x >= 0.0, "{} to {}", a, b);
        }
    }
}
