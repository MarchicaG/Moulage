//! Conventions shared by every crate (decision D15 of `docs/plans/M1.md`).
//!
//! **Units and axes**
//! - Lengths are millimetres.
//! - Right-handed frame, Y up, +Z in front of the body, +X towards the body's left
//!   (the right of someone facing it). `BODY_LEFT x UP = FRONT`.
//! - The origin is on the floor, on the body's plane of symmetry (`x = 0`).
//!
//! **Surfaces and screen**
//! - Front faces wind counter-clockwise.
//! - Pixel coordinates have the origin in the top-left corner and y pointing down.
//! - Every screen coordinate of the protocol is in CSS px relative to the canvas;
//!   the core knows the device scale.
//!
//! **Depth**
//! - Reversed depth on `Depth32Float`: cleared to [`DEPTH_FAR`], compared with
//!   `GreaterEqual`, perspective projection with the far plane at infinity
//!   (see [`crate::projection::perspective_reverse_z`]). Near is 1, far is 0.
//!
//! **Precision**
//! - Positions on the CPU are `f32`, the very same values uploaded to the GPU.
//!   Unfoldings and lengths are computed in `f64`.

use glam::Vec3A;

/// Up direction: +Y.
pub const UP: Vec3A = Vec3A::Y;
/// Direction the body faces: +Z.
pub const FRONT: Vec3A = Vec3A::Z;
/// Direction of the body's own left side: +X.
pub const BODY_LEFT: Vec3A = Vec3A::X;

/// Depth value of the near plane with reversed depth.
pub const DEPTH_NEAR: f32 = 1.0;
/// Depth value at infinity with reversed depth; also the clear value.
pub const DEPTH_FAR: f32 = 0.0;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_is_right_handed() {
        assert_eq!(BODY_LEFT.cross(UP), FRONT);
        assert_eq!(UP.cross(FRONT), BODY_LEFT);
    }
}
