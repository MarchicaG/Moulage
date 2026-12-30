//! Reversed-depth projection and the mapping between pixels and world space.
//!
//! Conventions (see [`crate::conventions`]): pixel origin in the top-left corner,
//! y down; NDC x right, y up, depth 1 on the near plane and 0 at infinity.
//! `px` and `viewport` only need to share a unit (CSS px in the protocol).

use glam::camera::rh::proj::directx;
use glam::{Mat4, Vec2, Vec3, Vec3A};

use crate::geom::Ray;

/// Clip-space `w` under which a point counts as behind the camera. For a
/// perspective matrix `w` is the distance in front of the eye plane, in mm.
pub const MIN_CLIP_W: f32 = 1e-6;

/// NDC depth at which [`pixel_ray`] unprojects its second point: `near * 256`
/// in front of the eye. Unprojecting on the near plane itself would subtract two
/// nearly equal positions (eye and a point a few mm away) and lose about two
/// digits of direction; unprojecting at depth 0 is a point at infinity.
const PIXEL_RAY_DEPTH: f32 = 1.0 / 256.0;

/// Right-handed perspective projection with reversed depth and the far plane at
/// infinity: view-space `z = -near_mm` maps to depth 1, `z -> -inf` to depth 0.
///
/// Reversed depth on a float buffer spreads precision evenly over the distance
/// (the float exponent compensates the `1/z` of the projection), which is what
/// lets lines sit a fraction of a millimetre above the body without z-fighting.
/// Use with `Depth32Float`, clear to 0, compare `GreaterEqual`.
///
/// NDC is the one of wgpu: y up, depth in `[0, 1]`. In glam 0.34 that is the
/// `directx` flavour of `camera::rh::proj` (the former
/// `Mat4::perspective_infinite_reverse_rh`).
#[inline]
pub fn perspective_reverse_z(fov_y_rad: f32, aspect: f32, near_mm: f32) -> Mat4 {
    directx::perspective_infinite_reverse(fov_y_rad, aspect, near_mm)
}

/// World-space ray from the eye through the pixel `px`.
///
/// `inv_view_proj` is the inverse of `projection * view`, `eye` the camera
/// position (the origin of the returned ray, so `t` is the distance from the
/// eye). The direction is normalized; it is zero if the inputs are degenerate
/// (singular matrix, empty viewport), and the queries in [`crate::geom`] then
/// report no hit.
pub fn pixel_ray(inv_view_proj: Mat4, eye: Vec3, px: Vec2, viewport: Vec2) -> Ray {
    let ndc = Vec3::new(
        2.0 * px.x / viewport.x - 1.0,
        1.0 - 2.0 * px.y / viewport.y,
        PIXEL_RAY_DEPTH,
    );
    let through = inv_view_proj.project_point3(ndc);
    Ray {
        origin: Vec3A::from(eye),
        dir: Vec3A::from(through - eye).normalize_or_zero(),
    }
}

/// Projects the world-space point `p` to pixels.
///
/// Returns the pixel position and the reversed depth (1 on the near plane,
/// towards 0 far away, above 1 between the eye and the near plane), or `None`
/// if the point is on or behind the eye plane. Points outside the viewport are
/// returned as they are: the caller decides whether that matters.
pub fn project_to_px(view_proj: Mat4, p: Vec3, viewport: Vec2) -> Option<(Vec2, f32)> {
    let clip = view_proj * p.extend(1.0);
    // Written so that a NaN `w` also yields `None`.
    if clip.w.is_nan() || clip.w <= MIN_CLIP_W {
        return None;
    }
    let ndc = clip.truncate() / clip.w;
    let px = Vec2::new(
        (0.5 + 0.5 * ndc.x) * viewport.x,
        (0.5 - 0.5 * ndc.y) * viewport.y,
    );
    Some((px, ndc.z))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::conventions::{DEPTH_NEAR, FRONT, UP};
    use proptest::prelude::*;

    const VIEWPORT: Vec2 = Vec2::new(1280.0, 720.0);
    const NEAR: f32 = 10.0;

    #[derive(Debug)]
    struct Camera {
        eye: Vec3,
        forward: Vec3,
        view_proj: Mat4,
        inv: Mat4,
    }

    fn camera(eye: Vec3, target: Vec3, fov_y: f32, viewport: Vec2, near: f32) -> Camera {
        let view = glam::camera::rh::view::look_at_mat4(eye, target, Vec3::Y);
        let view_proj = perspective_reverse_z(fov_y, viewport.x / viewport.y, near) * view;
        Camera {
            eye,
            forward: (target - eye).normalize(),
            view_proj,
            inv: view_proj.inverse(),
        }
    }

    /// Camera in front of the body, at chest height, looking at it.
    fn front_camera() -> Camera {
        let target = Vec3::new(0.0, 1000.0, 0.0);
        camera(
            target + Vec3::from(FRONT) * 3000.0,
            target,
            0.6,
            VIEWPORT,
            NEAR,
        )
    }

    #[test]
    fn screen_centre_gives_the_view_direction() {
        let cam = front_camera();
        let ray = pixel_ray(cam.inv, cam.eye, VIEWPORT * 0.5, VIEWPORT);
        assert_eq!(ray.origin, Vec3A::from(cam.eye));
        assert!((ray.dir.length() - 1.0).abs() < 1e-6);
        assert!(
            ray.dir.distance(Vec3A::from(cam.forward)) < 1e-6,
            "{:?}",
            ray.dir
        );
        // Looking at the front of the body means looking along -FRONT.
        assert!(ray.dir.distance(-FRONT) < 1e-6);
    }

    #[test]
    fn pixel_axes_follow_the_conventions() {
        let cam = front_camera();
        // Top-left pixel: the ray goes up and, facing the body, to the viewer's
        // left, which is the body's right (-X).
        let ray = pixel_ray(cam.inv, cam.eye, Vec2::ZERO, VIEWPORT);
        assert!(ray.dir.dot(UP) > 0.1);
        assert!(ray.dir.x < -0.1);
        // And a point above the target lands in the upper half of the screen.
        let (px, _) = project_to_px(cam.view_proj, Vec3::new(0.0, 1500.0, 0.0), VIEWPORT)
            .expect("in front of the camera");
        assert!(px.y < VIEWPORT.y * 0.5);
        assert!((px.x - VIEWPORT.x * 0.5).abs() < 1e-2);
        // The body's left (+X) is on the right of the screen.
        let (px, _) = project_to_px(cam.view_proj, Vec3::new(300.0, 1000.0, 0.0), VIEWPORT)
            .expect("in front of the camera");
        assert!(px.x > VIEWPORT.x * 0.5);
    }

    #[test]
    fn depth_is_one_on_the_near_plane_and_falls_to_zero() {
        let cam = front_camera();
        let depth_at = |dist: f32| {
            project_to_px(cam.view_proj, cam.eye + cam.forward * dist, VIEWPORT)
                .expect("in front of the camera")
                .1
        };
        assert!((depth_at(NEAR) - DEPTH_NEAR).abs() < 1e-4);
        // Reversed infinite projection: depth = near / distance.
        assert!((depth_at(4.0 * NEAR) - 0.25).abs() < 1e-4);
        assert!((depth_at(1000.0 * NEAR) - 1e-3).abs() < 1e-6);
        assert!(depth_at(0.5 * NEAR) > 1.0);
        let far = depth_at(1e7);
        assert!(far > 0.0 && far < 1e-5);
    }

    #[test]
    fn points_behind_the_camera_are_rejected() {
        let cam = front_camera();
        assert!(project_to_px(cam.view_proj, cam.eye - cam.forward * 100.0, VIEWPORT).is_none());
        assert!(project_to_px(cam.view_proj, cam.eye, VIEWPORT).is_none());
        assert!(project_to_px(Mat4::NAN, Vec3::ZERO, VIEWPORT).is_none());
    }

    #[test]
    fn degenerate_inputs_give_a_zero_direction() {
        let cam = front_camera();
        let ray = pixel_ray(Mat4::ZERO, cam.eye, Vec2::ONE, VIEWPORT);
        assert_eq!(ray.dir, Vec3A::ZERO);
        let ray = pixel_ray(cam.inv, cam.eye, Vec2::ONE, Vec2::ZERO);
        assert_eq!(ray.dir, Vec3A::ZERO);
    }

    prop_compose! {
        /// Cameras around the body: eye within a few metres, looking at a point
        /// near the body, never straight up or down (`look_at` is singular there).
        fn any_camera()(
            yaw in 0.0..std::f32::consts::TAU,
            pitch in -1.2..1.2_f32,
            dist in 300.0..6000.0_f32,
            tx in -300.0..300.0_f32, ty in 0.0..1800.0_f32, tz in -300.0..300.0_f32,
            fov_y in 0.3..1.2_f32,
            w in 320.0..2560.0_f32, h in 240.0..1600.0_f32,
            near in 1.0..50.0_f32,
        ) -> (Camera, Vec2) {
            let target = Vec3::new(tx, ty, tz);
            let offset = Vec3::new(pitch.cos() * yaw.sin(), pitch.sin(), pitch.cos() * yaw.cos());
            let viewport = Vec2::new(w, h);
            (camera(target + offset * dist, target, fov_y, viewport, near), viewport)
        }
    }

    proptest! {
        /// pixel -> ray -> point on the ray -> pixel.
        #[test]
        fn project_inverts_pixel_ray(
            (cam, viewport) in any_camera(),
            u in 0.0..1.0_f32, v in 0.0..1.0_f32,
            t in 100.0..8000.0_f32,
        ) {
            let px = Vec2::new(u, v) * viewport;
            let ray = pixel_ray(cam.inv, cam.eye, px, viewport);
            prop_assert!((ray.dir.length() - 1.0).abs() < 1e-5);
            let p = Vec3::from(ray.at(t));
            let (back, depth) = project_to_px(cam.view_proj, p, viewport).expect("in front");
            prop_assert!(back.distance(px) < 0.05, "{px} -> {back}");
            prop_assert!(depth > 0.0 && depth < 1.0);
        }

        /// point -> pixel -> ray passes through the point.
        #[test]
        fn pixel_ray_inverts_project(
            (cam, viewport) in any_camera(),
            x in -400.0..400.0_f32, y in 0.0..1800.0_f32, z in -400.0..400.0_f32,
        ) {
            let p = Vec3::new(x, y, z);
            let Some((px, depth)) = project_to_px(cam.view_proj, p, viewport) else {
                // Only possible when the eye is inside the sampled volume.
                return Ok(());
            };
            let dist = p.distance(cam.eye);
            prop_assume!(dist > 100.0);
            let ray = pixel_ray(cam.inv, cam.eye, px, viewport);
            let closest = ray.at(ray.dir.dot(Vec3A::from(p) - ray.origin));
            // Angular error below a hundredth of a pixel at any distance.
            prop_assert!(closest.distance(Vec3A::from(p)) < 2e-5 * dist + 1e-3,
                "miss by {} at {dist}", closest.distance(Vec3A::from(p)));
            prop_assert!(depth > 0.0);
        }
    }
}
