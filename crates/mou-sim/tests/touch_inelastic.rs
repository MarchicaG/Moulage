//! The contact gives back no speed (`mou_sim::touch::settled`): what the correction of
//! the contact leaves in the displacement of the substep, which the velocity is read from.

#![allow(clippy::float_cmp)]

use glam::Vec3;
use mou_sim::touch::settled;
use proptest::prelude::*;

/// What two ways to the same displacement may differ by, relative to the sizes involved.
const REL_TOL: f32 = 1e-5;

fn vector(reach: f32) -> impl Strategy<Value = Vec3> {
    (-reach..reach, -reach..reach, -reach..reach).prop_map(Vec3::from)
}

#[test]
fn known_cases() {
    let up = Vec3::new(0.0, 0.5, 0.0);
    // Fell 0.2 on to the other side and was pushed back 0.5: stopped, not thrown back.
    assert_eq!(settled(Vec3::new(0.0, 0.3, 0.0), up), Vec3::ZERO);
    // Fell 0.8, pushed back 0.5: still falling 0.3, as without.
    let slow = settled(Vec3::new(0.0, -0.3, 0.0), up);
    assert_eq!(slow, Vec3::new(0.0, -0.3, 0.0));
    // Was leaving at 0.1 by itself: it keeps 0.1 and gains nothing.
    let leaving = settled(Vec3::new(0.0, 0.6, 0.0), up);
    assert!((leaving - Vec3::new(0.0, 0.1, 0.0)).length() < 1e-6);
    // What slides along is left alone.
    let sliding = settled(Vec3::new(0.3, 0.3, 0.0), up);
    assert!((sliding - Vec3::new(0.3, 0.0, 0.0)).length() < 1e-6);
    // Pressed down 0.5 into the skin, which pushed it back 0.5: it has not moved, and
    // the skin's half is not a speed.
    assert_eq!(settled(Vec3::ZERO, -up), Vec3::ZERO);
    // A correction against the motion that does not pass zero (the friction) is whole.
    let rubbed = settled(Vec3::new(0.6, 0.0, 0.0), Vec3::new(-0.4, 0.0, 0.0));
    assert_eq!(rubbed, Vec3::new(0.6, 0.0, 0.0));
    // No correction, or one that is not a number: as without.
    let moved = Vec3::new(0.1, -0.2, 0.3);
    assert_eq!(settled(moved, Vec3::ZERO), moved);
    assert_eq!(settled(moved, Vec3::NAN), moved);
}

proptest! {
    /// Along the correction the displacement loses `clamp(c, 0, |d|)`; across it,
    /// nothing. So the contact never adds speed and never turns a vertex back: the
    /// displacement is no longer than it was, and is never against the correction more
    /// than it was.
    #[test]
    fn the_contact_gives_back_no_speed(moved in vector(5.0), d in vector(5.0)) {
        prop_assume!(d.length() > 1e-3);
        let after = settled(moved, d);
        let way = d.normalize();
        let scale = moved.length() + d.length();
        let along = moved.dot(way);
        let wanted = along - along.clamp(0.0, d.length());
        prop_assert!((after.dot(way) - wanted).abs() <= REL_TOL * scale);
        let across = |v: Vec3| v - way * v.dot(way);
        prop_assert!((across(after) - across(moved)).length() <= REL_TOL * scale);
        prop_assert!(after.length() <= moved.length() + REL_TOL * scale);
        prop_assert!(after.dot(way) >= along.min(0.0) - REL_TOL * scale);
    }

    /// A vertex still going against the correction at the end of the substep (an
    /// approach only slowed, or the friction) is left as it is, to the bit.
    #[test]
    fn what_only_slows_is_left_whole(moved in vector(5.0), size in 0.001_f32..5.0) {
        prop_assume!(moved.length() > 1e-3);
        let d = -moved.normalize() * size;
        prop_assume!(moved.dot(d / d.length()) <= 0.0);
        prop_assert_eq!(settled(moved, d), moved);
    }
}
