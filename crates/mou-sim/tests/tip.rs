//! The ball that makes a tip of the skin blunt (`mou_sim::tip`, D203) and its union with the
//! field (`SdfGrid::add_ball`): what the ball holds, what a triangle of the mesh does on it,
//! which nodes change, and tips that are not there.
#![allow(clippy::cast_precision_loss)] // counts and indices, small

#[allow(dead_code)]
mod sdf_common;

use glam::{Vec3, Vec3A};
use mou_sim::cpu::CLOTH_THICKNESS_MM;
use mou_sim::sdf::{BAND_MM, SdfGrid, TRUSTED_MM};
use mou_sim::tip::{Ball, TIP_CLEAR_MM, TIP_HELD_MM, TIP_RADIUS_MM, tip_ball};
use proptest::prelude::*;
use sdf_common::{Shape, sphere};

/// A breast: a ball, and on it a point as sharp as the one of the body (5 mm).
const BREAST_MM: f32 = 70.0;
const POINT_MM: f32 = 5.0;
/// How far the point stands out of the breast.
const PROUD_MM: f32 = 4.0;

/// Two half floats a step apart near the band, and the `f32` of a distance, mm.
const NODE_MM: f32 = 0.02;

fn breast() -> (Shape, Vec3A) {
    let mut shape = sphere(Vec3A::ZERO, BREAST_MM, 4);
    let up = BREAST_MM + PROUD_MM - POINT_MM;
    shape.push(&sphere(Vec3A::new(0.0, 0.0, up), POINT_MM, 3));
    (shape, Vec3A::new(0.0, 0.0, BREAST_MM + PROUD_MM))
}

fn ball_of(shape: &Shape, tip: Vec3A) -> Ball {
    tip_ball(&shape.pos, &shape.tris, tip).expect("a tip")
}

#[test]
fn the_ball_holds_the_tip_and_stands_out_of_it_by_the_clearance() {
    let (shape, tip) = breast();
    let ball = ball_of(&shape, tip);
    let depth = |p: Vec3A| ball.radius - p.distance(ball.centre);
    for &p in shape.pos.iter().filter(|p| p.distance(tip) < TIP_HELD_MM) {
        assert!(depth(p) >= 0.9 * TIP_CLEAR_MM, "{p} is {} deep", depth(p));
    }
    // The tip itself is the farthest out here: the clearance and no more.
    let over = depth(tip);
    assert!((over - TIP_CLEAR_MM).abs() < 0.05, "{over}");
    // It faces the way the breast does.
    let axis = (tip - ball.centre).normalize();
    assert!(axis.z > 0.999, "{axis}");
}

#[test]
fn the_mesh_of_the_cloth_goes_through_the_tip_and_not_through_the_blunt_one() {
    let (shape, tip) = breast();
    let sharp = SdfGrid::build(&shape.pos, &shape.tris);
    let mut blunt = sharp.clone();
    let ball = ball_of(&shape, tip);
    blunt.add_ball(ball.centre.into(), ball.radius);
    // A triangle of 15 mm of side lying across the tip, as low as its corners may be.
    let side = 15.0_f32;
    let corner = |k: usize| {
        let turn = std::f32::consts::TAU * k as f32 / 3.0;
        Vec3::new(turn.cos(), turn.sin(), 0.0) * (side / 3.0_f32.sqrt())
    };
    let lowest = |field: &SdfGrid| {
        (0..4000)
            .map(|k| BREAST_MM - 10.0 + 0.01 * k as f32)
            .find(|&z| {
                (0..3).all(|k| field.sample_slope(corner(k) + Vec3::Z * z).0 >= CLOTH_THICKNESS_MM)
            })
            .expect("out of the skin")
    };
    let (through, over) = (lowest(&sharp) - tip.z, lowest(&blunt) - tip.z);
    assert!(through < -1.0, "the case shows nothing: {through}");
    assert!(over > 0.0, "still {over} under the tip");
}

#[test]
fn only_the_nodes_in_reach_of_the_ball_change() {
    let (shape, tip) = breast();
    let before = SdfGrid::build(&shape.pos, &shape.tris);
    let mut after = before.clone();
    let ball = ball_of(&shape, tip);
    after.add_ball(ball.centre.into(), ball.radius);
    let [nx, ny, nz] = before.dims();
    let mut changed = 0;
    for (i, j, k) in
        (0..nz).flat_map(|k| (0..ny).flat_map(move |j| (0..nx).map(move |i| (i, j, k))))
    {
        let from_ball = before.node_position(i, j, k).distance(ball.centre.into()) - ball.radius;
        let (was, is) = (before.node(i, j, k), after.node(i, j, k));
        assert!((is - was.min(from_ball.max(-BAND_MM))).abs() < NODE_MM);
        assert!(from_ball < BAND_MM || is.to_bits() == was.to_bits());
        changed += usize::from(is.to_bits() != was.to_bits());
    }
    assert!(changed > 0);
}

#[test]
fn a_ball_that_is_nowhere_changes_nothing() {
    let (shape, _) = breast();
    let before = SdfGrid::build(&shape.pos, &shape.tris);
    let mut after = before.clone();
    for (centre, radius) in [
        (Vec3::splat(1.0e5), 25.0),
        (Vec3::splat(-1.0e5), 25.0),
        (Vec3::NAN, 25.0),
        (Vec3::ZERO, f32::NAN),
        (Vec3::ZERO, f32::INFINITY),
        (Vec3::ZERO, -1.0e4),
    ] {
        after.add_ball(centre, radius);
        assert!(after == before, "{centre} {radius}");
    }
    let mut none = SdfGrid::new();
    none.add_ball(Vec3::ZERO, 25.0);
    assert!(none.is_empty());
}

#[test]
fn there_is_no_ball_without_a_tip() {
    let (shape, tip) = breast();
    let far = Vec3A::splat(1.0e4);
    assert_eq!(tip_ball(&shape.pos, &shape.tris, far), None);
    assert_eq!(tip_ball(&shape.pos, &shape.tris, Vec3A::NAN), None);
    assert_eq!(tip_ball(&[], &[], tip), None);
    // Triangles without area face no way.
    let flat = [tip, tip + Vec3A::X, tip + 2.0 * Vec3A::X];
    assert_eq!(tip_ball(&flat, &[[0, 1, 2]], tip), None);
    // An index out of the positions, and a vertex that is not a number, are left out.
    let mut broken = shape.clone();
    broken.pos.push(Vec3A::NAN);
    let nan = u32::try_from(broken.pos.len() - 1).unwrap();
    broken.tris.extend([[0, 1, nan], [0, 1, u32::MAX]]);
    assert_eq!(ball_of(&broken, tip), ball_of(&shape, tip));
}

proptest! {
    /// The rule of the module: a triangle whose corners are the thickness of the cloth off the
    /// ball stays out of it while the circle through them has `a² ≤ 2·r·t + t²`.
    #[test]
    fn a_triangle_of_the_mesh_stays_out_of_the_ball(
        turns in prop::array::uniform3(0.0_f32..std::f32::consts::TAU),
        share in 0.1_f32..1.0,
        weights in prop::array::uniform3(0.01_f32..1.0),
    ) {
        let (r, t) = (TIP_RADIUS_MM, CLOTH_THICKNESS_MM);
        let a = share * (2.0 * r * t + t * t).sqrt();
        let up = ((r + t) * (r + t) - a * a).sqrt();
        let corners = turns.map(|w| Vec3::new(a * w.cos(), a * w.sin(), up));
        let sum: f32 = weights.iter().sum();
        let p = (corners[0] * weights[0] + corners[1] * weights[1] + corners[2] * weights[2]) / sum;
        prop_assert!(p.length() >= r - 1e-4, "{} inside", p.length());
        // The mesh of the cloth is within the rule.
        prop_assert!(15.0_f32 / 3.0_f32.sqrt() < (2.0 * r * t + t * t).sqrt());
    }

    /// The ball turns and moves with the skin.
    #[test]
    fn the_ball_follows_the_skin(
        axis in prop::array::uniform3(-1.0_f32..1.0),
        angle in 0.0_f32..std::f32::consts::TAU,
        by in prop::array::uniform3(-300.0_f32..300.0),
    ) {
        let axis = Vec3::from(axis);
        prop_assume!(axis.length() > 0.1);
        let turn = glam::Affine3A::from_rotation_translation(
            glam::Quat::from_axis_angle(axis.normalize(), angle),
            by.into(),
        );
        let (mut shape, tip) = breast();
        let still = ball_of(&shape, tip);
        for p in &mut shape.pos {
            *p = turn.transform_point3a(*p);
        }
        let moved = ball_of(&shape, turn.transform_point3a(tip));
        prop_assert!(moved.centre.distance(turn.transform_point3a(still.centre)) < 0.05);
        prop_assert!(moved.centre.distance(turn.transform_point3a(tip)) < TRUSTED_MM + TIP_RADIUS_MM);
    }
}
