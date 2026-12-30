//! View state of the engine (D24): camera, canvas size and the camera drag in progress.
//!
//! Nothing here is saved, undone or sent to the UI. Changes only raise a flag
//! ([`Engine::take_view_changed`](crate::Engine::take_view_changed)) so the frame loop redraws.

use glam::{Vec2, Vec3, Vec3A};
use mou_math::{Aabb, Ray};

use crate::camera::{Camera, viewport_aspect};
use crate::command::{PointerRole, ViewPreset};
use crate::edit::GestureId;

/// Body bounds of an engine that was never given a body (tests, no GPU): a standing adult
/// about 1.7 m tall, centred on the symmetry plane, feet on the ground (D15). The app sets the
/// real ones with [`Engine::set_body_bounds`](crate::Engine::set_body_bounds).
pub const PROVISIONAL_BODY_BOUNDS: Aabb = Aabb {
    min: Vec3A::new(-300.0, 0.0, -170.0),
    max: Vec3A::new(300.0, 1700.0, 170.0),
};

/// Size of the canvas in CSS px and the device pixel ratio.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Viewport {
    pub width_css: f32,
    pub height_css: f32,
    /// Physical pixels per CSS pixel.
    pub scale: f32,
}

impl Default for Viewport {
    /// 1280×720 CSS px at scale 1, until the frame loop gives the real size.
    fn default() -> Self {
        Self {
            width_css: 1280.0,
            height_css: 720.0,
            scale: 1.0,
        }
    }
}

impl Viewport {
    /// Size in CSS px.
    pub fn size_css(&self) -> Vec2 {
        Vec2::new(self.width_css, self.height_css)
    }

    /// Width over height; 1 for an empty canvas.
    pub fn aspect(&self) -> f32 {
        viewport_aspect(self.size_css())
    }
}

/// What a pointer drag does to the camera.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DragKind {
    Orbit,
    Pan,
}

impl DragKind {
    /// The camera drag of a pointer role; `None` for the line tool (T23). In body mode the
    /// tool orbits (D26).
    pub(crate) fn of(role: PointerRole, tool_orbits: bool) -> Option<Self> {
        match role {
            PointerRole::Orbit => Some(Self::Orbit),
            PointerRole::Pan => Some(Self::Pan),
            PointerRole::Tool => tool_orbits.then_some(Self::Orbit),
        }
    }
}

/// A camera drag between the pointer `down` and its `up` or `cancel`.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Drag {
    gesture: GestureId,
    kind: DragKind,
    /// Last pointer position, CSS px.
    last: Vec2,
}

/// Camera, viewport and camera drag.
#[derive(Debug)]
pub(crate) struct ViewState {
    camera: Camera,
    viewport: Viewport,
    /// Bounds framed by the presets and by a viewport change before the first user move:
    /// [`PROVISIONAL_BODY_BOUNDS`] until the body's are set.
    body_bounds: Aabb,
    drag: Option<Drag>,
    /// The camera or the viewport changed since the last [`ViewState::take_changed`].
    changed: bool,
    /// The user moved the camera: a new viewport no longer reframes the body.
    user_moved: bool,
    /// The user zoomed in on something: the presets turn round it, no longer round the whole body.
    zoomed: bool,
    /// Grows (wrapping) with every change of the camera or the viewport: what depends on the
    /// view (the anchor overlay) compares it with the one it was computed for.
    revision: u32,
}

impl Default for ViewState {
    fn default() -> Self {
        let viewport = Viewport::default();
        Self {
            camera: Camera::framing(PROVISIONAL_BODY_BOUNDS, viewport.aspect()),
            viewport,
            body_bounds: PROVISIONAL_BODY_BOUNDS,
            drag: None,
            changed: true,
            user_moved: false,
            zoomed: false,
            revision: 0,
        }
    }
}

impl ViewState {
    pub(crate) fn camera(&self) -> &Camera {
        &self.camera
    }

    pub(crate) fn viewport(&self) -> Viewport {
        self.viewport
    }

    /// Non-finite or negative sizes and non-positive scales are ignored; an empty canvas is
    /// accepted (minimized window).
    pub(crate) fn set_viewport(&mut self, width_css: f32, height_css: f32, scale: f32) {
        let valid = |v: f32| v.is_finite() && v >= 0.0;
        if !(valid(width_css) && valid(height_css) && scale.is_finite() && scale > 0.0) {
            return;
        }
        let viewport = Viewport {
            width_css,
            height_css,
            scale,
        };
        if viewport == self.viewport {
            return;
        }
        self.viewport = viewport;
        self.touch();
        if !self.user_moved {
            self.camera = Camera::framing(self.body_bounds, viewport.aspect());
        }
    }

    /// New bounds of the body for the presets and the framing. Until the user moves the
    /// camera they are framed at once. Empty or non-finite bounds are ignored.
    pub(crate) fn set_body_bounds(&mut self, bounds: Aabb) {
        if bounds.is_empty() || !bounds.min.is_finite() || !bounds.max.is_finite() {
            return;
        }
        if bounds == self.body_bounds {
            return;
        }
        self.body_bounds = bounds;
        if !self.user_moved {
            let camera = Camera::framing(bounds, self.viewport.aspect());
            if camera != self.camera {
                self.camera = camera;
                self.touch();
            }
        }
    }

    pub(crate) fn body_bounds(&self) -> Aabb {
        self.body_bounds
    }

    pub(crate) fn take_changed(&mut self) -> bool {
        std::mem::take(&mut self.changed)
    }

    /// See the field `revision`.
    pub(crate) fn revision(&self) -> u32 {
        self.revision
    }

    fn touch(&mut self) {
        self.changed = true;
        self.revision = self.revision.wrapping_add(1);
    }

    #[expect(clippy::similar_names, reason = "the x and y of a drag")]
    pub(crate) fn orbit(&mut self, dx_px: f32, dy_px: f32) {
        self.update(|camera, _| camera.orbit(dx_px, dy_px));
    }

    #[expect(clippy::similar_names, reason = "the x and y of a drag")]
    pub(crate) fn pan(&mut self, dx_px: f32, dy_px: f32) {
        self.update(|camera, viewport| camera.pan(dx_px, dy_px, viewport.size_css()));
    }

    /// Zooms keeping still the point under (`x_px`, `y_px`): the first point of the body
    /// along the pixel's ray, as `pick` finds it, or off the body the point on the plane
    /// through the target facing the camera.
    pub(crate) fn zoom(
        &mut self,
        factor: f32,
        x_px: f32,
        y_px: f32,
        pick: impl FnOnce(&Ray) -> Option<Vec3>,
    ) {
        self.update(|camera, viewport| {
            let px = Vec2::new(x_px, y_px);
            let ray = camera.pixel_ray(px, viewport.size_css());
            let anchor = pick(&ray).or_else(|| camera.target_plane_point(px, viewport.size_css()));
            camera.zoom(factor, anchor);
        });
        let whole = Camera::framing(self.body_bounds, self.viewport.aspect());
        self.zoomed = self.camera.distance_mm < whole.distance_mm;
    }

    /// The body from the side of `view`: whole, or, zoomed in, what is looked at from as near as
    /// it is. Asked again from there, whole.
    pub(crate) fn preset(&mut self, view: ViewPreset) {
        let (bounds, before) = (self.body_bounds, self.camera);
        if self.zoomed {
            self.update(|camera, _| camera.turn_to(view, bounds));
        }
        if self.camera == before {
            self.zoomed = false;
            self.update(|camera, viewport| camera.preset(view, bounds, viewport.aspect()));
        }
    }

    /// Starts a camera drag for `gesture`, replacing any other.
    pub(crate) fn drag_start(&mut self, gesture: GestureId, kind: Option<DragKind>, at: Vec2) {
        self.drag = kind.map(|kind| Drag {
            gesture,
            kind,
            last: at,
        });
    }

    /// Moves the camera drag of `gesture` to `at`. Nothing for another gesture.
    pub(crate) fn drag_move(&mut self, gesture: GestureId, at: Vec2) {
        let Some(drag) = self.drag.as_mut().filter(|d| d.gesture == gesture) else {
            return;
        };
        let delta = at - drag.last;
        drag.last = at;
        match drag.kind {
            DragKind::Orbit => self.orbit(delta.x, delta.y),
            DragKind::Pan => self.pan(delta.x, delta.y),
        }
    }

    /// Ends the camera drag of `gesture`; the camera stays where it is, also on cancel.
    pub(crate) fn drag_end(&mut self, gesture: GestureId) {
        if self.drag.is_some_and(|d| d.gesture == gesture) {
            self.drag = None;
        }
    }

    /// Applies `f` to the camera; marks the view changed (and moved by the user) if it did.
    fn update(&mut self, f: impl FnOnce(&mut Camera, Viewport)) {
        let before = self.camera;
        f(&mut self.camera, self.viewport);
        if self.camera != before {
            self.touch();
            self.user_moved = true;
        }
    }
}
