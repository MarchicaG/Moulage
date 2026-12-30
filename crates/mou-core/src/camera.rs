//! Orbit camera (T12): a turntable around a target point, reversed-depth projection (D15).
//!
//! The camera is view state (D24): it lives in the engine, is never saved, never undone and
//! never sent to the UI. Every input is in CSS px (D15); the projection needs only the aspect
//! ratio, so the device pixel ratio does not matter here.
//!
//! Orientation: `yaw` turns around +Y (world up), `pitch` lifts the eye above the horizon.
//! `yaw = 0`, `pitch = 0` puts the eye on +Z, in front of the body, looking at it.

use std::f32::consts::{PI, TAU};

use glam::{Mat4, Vec2, Vec3};
use mou_math::{Aabb, Ray};

use crate::command::ViewPreset;

/// Vertical field of view, in degrees.
pub const FOV_Y_DEG: f32 = 35.0;
/// Vertical field of view, in radians.
pub const FOV_Y_RAD: f32 = FOV_Y_DEG * PI / 180.0;
/// Near plane, in mm. Must stay above 1 mm: `lines.wgsl` clips segments at `w = 1`.
pub const NEAR_MM: f32 = 10.0;
/// The pitch is limited to ±85°: `look_at` is singular looking straight up or down.
pub const MAX_PITCH_RAD: f32 = 85.0 * PI / 180.0;
/// Closest distance from the eye to the target, in mm.
pub const MIN_DISTANCE_MM: f32 = 150.0;
/// Farthest distance from the eye to the target, in mm.
pub const MAX_DISTANCE_MM: f32 = 8000.0;
/// Orbit speed: a drag of 1000 CSS px turns the camera once around the target.
pub const ORBIT_RAD_PER_PX: f32 = TAU / 1000.0;
/// Free space around the framed bounds: what must fit the view (their bounding sphere, or on an
/// upright screen the cylinder they turn in) is taken this much larger.
pub const FRAMING_MARGIN: f32 = 1.05;
/// Distance of [`Camera::default`], in mm.
const DEFAULT_DISTANCE_MM: f32 = 3000.0;

/// Turntable camera looking at `target` from `distance_mm` away.
///
/// The methods ignore non-finite inputs (the engine rejects them before), so the fields stay
/// finite and within their limits.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    /// The point the camera looks at and orbits around, mm.
    pub target: Vec3,
    /// Rotation around +Y, radians in `[-π, π)`. Positive moves the eye towards +X.
    pub yaw: f32,
    /// Elevation of the eye above the target's horizontal plane, radians in
    /// `[-MAX_PITCH_RAD, MAX_PITCH_RAD]`.
    pub pitch: f32,
    /// Distance from the eye to `target`, mm in `[MIN_DISTANCE_MM, MAX_DISTANCE_MM]`.
    pub distance_mm: f32,
}

impl Default for Camera {
    /// In front of the origin, 3 m away.
    fn default() -> Self {
        Self {
            target: Vec3::ZERO,
            yaw: 0.0,
            pitch: 0.0,
            distance_mm: DEFAULT_DISTANCE_MM,
        }
    }
}

impl Camera {
    /// Front view of `bounds`, far enough for their bounding sphere to fit the view with
    /// [`FRAMING_MARGIN`]. On a view taller than wide, for the cylinder they sweep turning around
    /// +Y: a body is much taller than wide, and its sphere would leave it small. Level with the
    /// target, they are then whole in view at every `yaw`. Empty or non-finite bounds give [`Camera::default`].
    pub fn framing(bounds: Aabb, aspect: f32) -> Self {
        let mut camera = Self::default();
        camera.frame(bounds, aspect);
        camera
    }

    /// Turntable orbit for a drag of `dx_px`, `dy_px` CSS px: dragging right turns the body
    /// to the right (the eye moves to its left), dragging down shows it from above.
    #[expect(clippy::similar_names, reason = "the x and y of a drag")]
    pub fn orbit(&mut self, dx_px: f32, dy_px: f32) {
        if !(dx_px.is_finite() && dy_px.is_finite()) {
            return;
        }
        self.yaw = wrap_angle(self.yaw - dx_px * ORBIT_RAD_PER_PX);
        self.pitch = (self.pitch + dy_px * ORBIT_RAD_PER_PX).clamp(-MAX_PITCH_RAD, MAX_PITCH_RAD);
    }

    /// Moves the target in the screen plane so that the points at the target's depth follow
    /// a drag of `dx_px`, `dy_px` CSS px exactly. `viewport_css` is the canvas size.
    #[expect(clippy::similar_names, reason = "the x and y of a drag")]
    pub fn pan(&mut self, dx_px: f32, dy_px: f32, viewport_css: Vec2) {
        let height = viewport_css.y;
        if !(dx_px.is_finite() && dy_px.is_finite() && height.is_finite() && height > 0.0) {
            return;
        }
        let mm_per_px = 2.0 * self.distance_mm * (0.5 * FOV_Y_RAD).tan() / height;
        let (right, up) = self.screen_axes();
        self.target += (up * dy_px - right * dx_px) * mm_per_px;
    }

    /// Divides the distance by `factor` (> 1 closer), within the distance limits. With an
    /// `anchor` the camera moves along the line from the anchor to the eye, so the anchor
    /// stays under the same pixel; without, it moves towards `target`.
    pub fn zoom(&mut self, factor: f32, anchor: Option<Vec3>) {
        if !(factor.is_finite() && factor > 0.0) {
            return;
        }
        let distance = (self.distance_mm / factor).clamp(MIN_DISTANCE_MM, MAX_DISTANCE_MM);
        // A homothety of centre `anchor`: it keeps every direction, so the anchor keeps its
        // pixel. `target` and the eye both scale by `ratio`.
        let ratio = distance / self.distance_mm;
        if let Some(anchor) = anchor.filter(|a| a.is_finite()) {
            self.target = anchor + (self.target - anchor) * ratio;
        }
        self.distance_mm = distance;
    }

    /// Frames `bounds` (see [`Camera::framing`]) from the side of `view`, level with the
    /// target.
    pub fn preset(&mut self, view: ViewPreset, bounds: Aabb, aspect: f32) {
        self.frame(bounds, aspect);
        self.look_from(view);
    }

    /// Goes round to the side of `view` from as near as it is: what was looked at stays in the
    /// middle, seen from there. `bounds` are those of the body: a target off it, from which there
    /// would be nothing to see, comes back to it.
    pub fn turn_to(&mut self, view: ViewPreset, bounds: Aabb) {
        if !bounds.is_empty() && bounds.min.is_finite() && bounds.max.is_finite() {
            let (min, max) = (Vec3::from(bounds.min), Vec3::from(bounds.max));
            self.target = self.target.clamp(min, max);
        }
        self.look_from(view);
    }

    fn look_from(&mut self, view: ViewPreset) {
        self.yaw = match view {
            ViewPreset::Front => 0.0,
            ViewPreset::Back => -PI,
            // The body's left is +X (D15): the eye goes there.
            ViewPreset::Left => 0.5 * PI,
            ViewPreset::Right => -0.5 * PI,
        };
        self.pitch = 0.0;
    }

    /// World (mm) to view space, right-handed, +Y up.
    pub fn view(&self) -> Mat4 {
        glam::camera::rh::view::look_at_mat4(self.eye(), self.target, Vec3::Y)
    }

    /// View to clip space: reversed depth, far plane at infinity, [`FOV_Y_RAD`] and
    /// [`NEAR_MM`]. A non-finite or non-positive `aspect` counts as 1.
    pub fn proj(&self, aspect: f32) -> Mat4 {
        mou_math::perspective_reverse_z(FOV_Y_RAD, sane_aspect(aspect), NEAR_MM)
    }

    /// Eye position, mm.
    pub fn eye(&self) -> Vec3 {
        self.target + self.offset_dir() * self.distance_mm
    }

    /// Unit vector from the eye towards the target.
    pub fn forward(&self) -> Vec3 {
        -self.offset_dir()
    }

    /// World ray from the eye through the CSS pixel `px` of a canvas of `viewport_css`. The
    /// direction is zero for an empty viewport.
    pub fn pixel_ray(&self, px: Vec2, viewport_css: Vec2) -> Ray {
        let view_proj = self.proj(viewport_aspect(viewport_css)) * self.view();
        mou_math::pixel_ray(view_proj.inverse(), self.eye(), px, viewport_css)
    }

    /// Point under the CSS pixel `px` on the plane through `target` facing the camera. The
    /// zoom anchor when nothing better is known (the cursor is off the body).
    pub fn target_plane_point(&self, px: Vec2, viewport_css: Vec2) -> Option<Vec3> {
        let ray = self.pixel_ray(px, viewport_css);
        let forward = self.forward();
        let along = Vec3::from(ray.dir).dot(forward);
        // Rays at less than ~1° from the plane meet it too far away to be useful; the
        // field of view keeps every on-screen ray well above that.
        if along <= 1e-2 {
            return None;
        }
        let t = self.distance_mm / along;
        Some(Vec3::from(ray.at(t)))
    }

    fn frame(&mut self, bounds: Aabb, aspect: f32) {
        if bounds.is_empty() || !bounds.min.is_finite() || !bounds.max.is_finite() {
            *self = Self::default();
            return;
        }
        let radius = 0.5 * bounds.size().length();
        let half_v = 0.5 * FOV_Y_RAD;
        let half_h = (half_v.tan() * sane_aspect(aspect)).atan();
        let half = half_v.min(half_h);
        self.target = Vec3::from(bounds.center());
        self.yaw = 0.0;
        self.pitch = 0.0;
        let mut distance = radius * FRAMING_MARGIN / half.sin();
        if half_h < half_v {
            let size = bounds.size() * (0.5 * FRAMING_MARGIN);
            let around = size.x.hypot(size.z);
            // The sides of the cylinder touch the view from the side; its rim is highest on the
            // screen where it is nearest to the eye.
            let wide = around / half_h.sin();
            let tall = around + size.y / half_v.tan();
            distance = distance.min(wide.max(tall));
        }
        self.distance_mm = distance.clamp(MIN_DISTANCE_MM, MAX_DISTANCE_MM);
    }

    /// Unit vector from the target towards the eye.
    fn offset_dir(&self) -> Vec3 {
        let (sin_yaw, cos_yaw) = self.yaw.sin_cos();
        let (sin_pitch, cos_pitch) = self.pitch.sin_cos();
        Vec3::new(cos_pitch * sin_yaw, sin_pitch, cos_pitch * cos_yaw)
    }

    /// Screen right and screen up in world space, both unit length.
    fn screen_axes(&self) -> (Vec3, Vec3) {
        let forward = self.forward();
        // Never parallel to Y: the pitch stays within ±85°.
        let right = forward.cross(Vec3::Y).normalize();
        (right, right.cross(forward))
    }
}

/// Width over height of a viewport; 1 for an empty one.
pub fn viewport_aspect(viewport: Vec2) -> f32 {
    sane_aspect(viewport.x / viewport.y)
}

fn sane_aspect(aspect: f32) -> f32 {
    if aspect.is_finite() && aspect > 0.0 {
        aspect
    } else {
        1.0
    }
}

/// `a` wrapped into `[-π, π)`; unchanged (bit for bit) if already there.
fn wrap_angle(a: f32) -> f32 {
    if (-PI..PI).contains(&a) {
        a
    } else {
        // Rounding can land exactly on π.
        let w = (a + PI).rem_euclid(TAU) - PI;
        if w < PI { w } else { -PI }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrap_angle_stays_in_range() {
        for a in [0.0, PI, -PI, 3.0 * PI, -7.5, 100.0] {
            let w = wrap_angle(a);
            assert!((-PI..PI).contains(&w), "{a} -> {w}");
            assert!(((a - w) / TAU - ((a - w) / TAU).round()).abs() < 1e-4);
        }
    }

    #[test]
    fn default_looks_at_the_front() {
        let cam = Camera::default();
        assert!(cam.eye().distance(Vec3::Z * DEFAULT_DISTANCE_MM) < 1e-3);
        let (right, up) = cam.screen_axes();
        assert!(right.distance(Vec3::X) < 1e-6);
        assert!(up.distance(Vec3::Y) < 1e-6);
    }

    #[test]
    fn near_plane_is_above_one_millimetre() {
        const { assert!(NEAR_MM > 1.0) };
        const { assert!(MIN_DISTANCE_MM > NEAR_MM) };
    }
}
