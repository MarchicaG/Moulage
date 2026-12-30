//! The orbit camera and the view state of the engine (T12).

use std::f32::consts::PI;

use glam::{Vec2, Vec3, Vec3A};
use mou_core::camera::{
    FOV_Y_RAD, FRAMING_MARGIN, MAX_DISTANCE_MM, MAX_PITCH_RAD, MIN_DISTANCE_MM, NEAR_MM,
    ORBIT_RAD_PER_PX,
};
use mou_core::view::PROVISIONAL_BODY_BOUNDS;
use mou_core::{
    Camera, Command, Document, Engine, Event, GestureId, Mode, PointerDevice, PointerPhase,
    PointerRole, RejectReason, UiUpdate, ViewPreset,
};
use mou_math::{Aabb, project_to_px};
use proptest::prelude::*;

const VIEWPORT: Vec2 = Vec2::new(1280.0, 720.0);

fn bounds() -> Aabb {
    PROVISIONAL_BODY_BOUNDS
}

fn aspect() -> f32 {
    VIEWPORT.x / VIEWPORT.y
}

fn to_px(cam: &Camera, p: Vec3) -> Vec2 {
    let view_proj = cam.proj(aspect()) * cam.view();
    project_to_px(view_proj, p, VIEWPORT)
        .expect("in front of the camera")
        .0
}

fn assert_close(a: Vec3, b: Vec3, tol: f32) {
    assert!(a.distance(b) <= tol, "{a} vs {b}");
}

// --- Camera ----------------------------------------------------------------------------------

#[test]
fn constants_match_the_plan() {
    assert!((FOV_Y_RAD.to_degrees() - 35.0).abs() < 1e-4);
    assert!((NEAR_MM - 10.0).abs() < f32::EPSILON);
    assert!((MAX_PITCH_RAD.to_degrees() - 85.0).abs() < 1e-4);
    assert!((MIN_DISTANCE_MM - 150.0).abs() < f32::EPSILON);
    assert!((MAX_DISTANCE_MM - 8000.0).abs() < f32::EPSILON);
}

#[test]
fn framing_shows_all_the_bounds() {
    for aspect in [16.0 / 9.0, 1.0, 0.5, 3.0] {
        let viewport = Vec2::new(720.0 * aspect, 720.0);
        let cam = Camera::framing(bounds(), aspect);
        assert_close(cam.target, Vec3::from(bounds().center()), 1e-3);
        assert!(cam.eye().z > cam.target.z, "framing looks at the front");
        let view_proj = cam.proj(aspect) * cam.view();
        let (min, max) = (bounds().min, bounds().max);
        for i in 0..8 {
            let corner = Vec3::new(
                if i & 1 == 0 { min.x } else { max.x },
                if i & 2 == 0 { min.y } else { max.y },
                if i & 4 == 0 { min.z } else { max.z },
            );
            let (px, _) = project_to_px(view_proj, corner, viewport).unwrap();
            assert!(
                px.cmpge(Vec2::ZERO).all() && px.cmple(viewport).all(),
                "aspect {aspect}: corner {corner} at {px}"
            );
        }
    }
    // Degenerate inputs fall back to the default camera or to aspect 1.
    assert_eq!(Camera::framing(Aabb::EMPTY, 1.0), Camera::default());
    assert_eq!(
        Camera::framing(bounds(), f32::NAN),
        Camera::framing(bounds(), 1.0)
    );
}

/// On an upright screen the body is framed by its height and its width: whole at every turn, and
/// much larger than its sphere would leave it. A screen as wide as tall or wider keeps the sphere,
/// to the bit.
#[test]
fn an_upright_screen_frames_the_body_whole_at_every_turn() {
    let body = Aabb {
        min: Vec3A::new(-485.4, 0.0, -91.4),
        max: Vec3A::new(485.4, 1589.8, 292.0),
    };
    let sphere = |aspect: f32| {
        let half_v = 0.5 * FOV_Y_RAD;
        let half = half_v.min((half_v.tan() * aspect).atan());
        0.5 * body.size().length() * FRAMING_MARGIN / half.sin()
    };
    for aspect in [1.0, 1.2, 16.0 / 9.0, 3.0] {
        let distance = Camera::framing(body, aspect).distance_mm;
        assert_eq!(distance.to_bits(), sphere(aspect).to_bits(), "{aspect}");
    }
    for aspect in [0.35, 390.0 / 844.0, 0.6, 0.75, 0.9, 0.999] {
        let viewport = Vec2::new(844.0 * aspect, 844.0);
        let mut cam = Camera::framing(body, aspect);
        assert!(cam.distance_mm < sphere(aspect), "{aspect}");
        let mut air = f32::INFINITY;
        for turn in 0..360_u16 {
            cam.yaw = f32::from(turn).to_radians() - PI;
            let view_proj = cam.proj(aspect) * cam.view();
            for i in 0..8 {
                let pick = |bit: u8, k: usize| {
                    if i & bit == 0 {
                        body.min[k]
                    } else {
                        body.max[k]
                    }
                };
                let corner = Vec3::new(pick(1, 0), pick(2, 1), pick(4, 2));
                let (px, _) = project_to_px(view_proj, corner, viewport).unwrap();
                air = air.min(px.min(viewport - px).min_element() / viewport.x);
            }
        }
        // Whole, and no farther than it takes.
        assert!((0.0..0.06).contains(&air), "{aspect}: {air}");
    }
    let phone = 390.0 / 844.0;
    assert!(Camera::framing(body, phone).distance_mm < 0.6 * sphere(phone));
}

#[test]
fn orbit_keeps_the_distance_and_limits_the_pitch() {
    let mut cam = Camera::framing(bounds(), aspect());
    let target = cam.target;
    let distance = cam.eye().distance(target);
    for (dx, dy) in [(10.0, 0.0), (0.0, 10.0), (-300.0, 75.0), (5000.0, -40.0)] {
        cam.orbit(dx, dy);
        assert_eq!(cam.target, target);
        assert!((cam.eye().distance(target) - distance).abs() < 1e-2);
        assert!((-PI..PI).contains(&cam.yaw));
    }
    cam.orbit(0.0, 1e6);
    assert!((cam.pitch - MAX_PITCH_RAD).abs() < f32::EPSILON);
    assert!(cam.eye().y > target.y, "positive pitch looks from above");
    cam.orbit(0.0, -1e6);
    assert!((cam.pitch + MAX_PITCH_RAD).abs() < f32::EPSILON);
    // Still a valid view at the limit.
    assert!(cam.view().is_finite());
    assert!((cam.eye().distance(target) - distance).abs() < 1e-2);
}

#[test]
fn orbit_follows_the_drag() {
    let mut cam = Camera::framing(bounds(), aspect());
    // Dragging right turns the body to the right: the eye goes to the body's right (-X).
    cam.orbit(100.0, 0.0);
    assert!(cam.eye().x < 0.0);
    assert!((cam.yaw + 100.0 * ORBIT_RAD_PER_PX).abs() < 1e-6);
    // Half a turn in 500 px.
    let mut cam = Camera::framing(bounds(), aspect());
    cam.orbit(500.0, 0.0);
    assert!(cam.yaw.abs() > PI - 1e-4);
}

#[test]
fn pan_moves_the_target_plane_with_the_pointer() {
    let mut cam = Camera::framing(bounds(), aspect());
    cam.orbit(123.0, 45.0);
    let target = cam.target;
    let px_before = to_px(&cam, target);
    let distance = cam.distance_mm;
    cam.pan(40.0, -25.0, VIEWPORT);
    assert!((cam.distance_mm - distance).abs() < f32::EPSILON);
    // The old target followed the pointer.
    let px_after = to_px(&cam, target);
    assert!(
        px_after.distance(px_before + Vec2::new(40.0, -25.0)) < 0.05,
        "{px_before} -> {px_after}"
    );
    // Panning along the view plane: the view direction does not change.
    assert!((cam.target - target).dot(cam.forward()).abs() < 1e-2);
}

#[test]
fn zoom_with_an_anchor_keeps_it_under_its_pixel() {
    let mut cam = Camera::framing(bounds(), aspect());
    cam.orbit(-80.0, 30.0);
    let anchor = Vec3::new(120.0, 1350.0, 110.0);
    let px = to_px(&cam, anchor);
    for factor in [1.25, 2.0, 0.5, 1.1, 3.0] {
        cam.zoom(factor, Some(anchor));
        let after = to_px(&cam, anchor);
        assert!(
            after.distance(px) < 0.05,
            "factor {factor}: {px} -> {after}"
        );
    }
}

#[test]
fn zoom_without_an_anchor_keeps_the_target_and_respects_the_limits() {
    let mut cam = Camera::framing(bounds(), aspect());
    let target = cam.target;
    let distance = cam.distance_mm;
    cam.zoom(2.0, None);
    assert_eq!(cam.target, target);
    assert!((cam.distance_mm - distance / 2.0).abs() < 1e-3);
    cam.zoom(1e9, None);
    assert!((cam.distance_mm - MIN_DISTANCE_MM).abs() < f32::EPSILON);
    cam.zoom(1e-9, None);
    assert!((cam.distance_mm - MAX_DISTANCE_MM).abs() < f32::EPSILON);
    // At the limit an anchored zoom does not move the target either.
    let anchor = Vec3::new(0.0, 900.0, 200.0);
    cam.zoom(0.5, Some(anchor));
    assert_eq!(cam.target, target);
    // Invalid inputs are ignored.
    let before = cam;
    cam.zoom(0.0, None);
    cam.zoom(-2.0, None);
    cam.zoom(f32::NAN, None);
    cam.zoom(2.0, Some(Vec3::NAN));
    assert_eq!(cam.target, before.target);
    assert!((cam.distance_mm - before.distance_mm / 2.0).abs() < 1e-3);
}

#[test]
fn presets_look_along_the_axes() {
    let cases = [
        // The eye is on the side the preset names (D15: +Z front, +X the body's left).
        (ViewPreset::Front, Vec3::Z),
        (ViewPreset::Back, -Vec3::Z),
        (ViewPreset::Left, Vec3::X),
        (ViewPreset::Right, -Vec3::X),
    ];
    for (preset, side) in cases {
        let mut cam = Camera::framing(bounds(), aspect());
        cam.orbit(321.0, -77.0);
        cam.pan(50.0, 50.0, VIEWPORT);
        cam.zoom(3.0, None);
        cam.preset(preset, bounds(), aspect());
        assert_eq!(cam.pitch, 0.0);
        assert_close(cam.target, Vec3::from(bounds().center()), 1e-3);
        assert_close(cam.forward(), -side, 1e-6);
        assert_eq!(cam, {
            let mut c = Camera::framing(bounds(), aspect());
            c.preset(preset, bounds(), aspect());
            c
        });
        // Screen up is world up.
        let above = to_px(&cam, cam.target + Vec3::Y * 100.0);
        assert!(above.y < VIEWPORT.y * 0.5);
        assert!((above.x - VIEWPORT.x * 0.5).abs() < 1e-2);
    }
    // From the front, the body's left (+X) is on the right of the screen.
    let mut cam = Camera::default();
    cam.preset(ViewPreset::Front, bounds(), aspect());
    assert!(to_px(&cam, cam.target + Vec3::X * 100.0).x > VIEWPORT.x * 0.5);
}

#[test]
fn centre_pixel_ray_passes_through_the_target() {
    let mut cam = Camera::framing(bounds(), aspect());
    for (dx, dy) in [(0.0, 0.0), (250.0, -90.0), (-700.0, 140.0)] {
        cam.orbit(dx, dy);
        let ray = cam.pixel_ray(VIEWPORT * 0.5, VIEWPORT);
        assert_eq!(ray.origin, Vec3A::from(cam.eye()));
        let target = Vec3A::from(cam.target);
        let t = ray.dir.dot(target - ray.origin);
        assert!((t - cam.distance_mm).abs() < 0.5);
        assert!(
            ray.at(t).distance(target) < 0.05,
            "miss by {}",
            ray.at(t).distance(target)
        );
    }
    // An empty viewport gives a ray that hits nothing.
    assert_eq!(cam.pixel_ray(Vec2::ZERO, Vec2::ZERO).dir, Vec3A::ZERO);
}

#[test]
fn view_and_projection_follow_the_depth_convention() {
    let cam = Camera::framing(bounds(), aspect());
    let view_proj = cam.proj(aspect()) * cam.view();
    let near = cam.eye() + cam.forward() * NEAR_MM;
    let (_, depth) = project_to_px(view_proj, near, VIEWPORT).unwrap();
    assert!(
        (depth - 1.0).abs() < 1e-4,
        "depth {depth} on the near plane"
    );
    let (_, depth) = project_to_px(view_proj, cam.target, VIEWPORT).unwrap();
    assert!((depth - NEAR_MM / cam.distance_mm).abs() < 1e-6);
}

/// `lo..hi` in tenths, built from integers: the float range strategies of proptest 1.12 trip
/// an internal `debug_assert` about once in a million samples (see `docs/DECISIONS.md`, T05).
fn tenths(lo: i16, hi: i16) -> impl Strategy<Value = f32> {
    (lo..hi).prop_map(|v| f32::from(v) / 10.0)
}

proptest! {
    #[test]
    fn camera_stays_valid_under_any_input(
        moves in prop::collection::vec((0u8..4, tenths(-20000, 20000), tenths(-20000, 20000)), 1..40),
    ) {
        let mut cam = Camera::framing(bounds(), aspect());
        for (kind, a, b) in moves {
            match kind {
                0 => cam.orbit(a, b),
                1 => cam.pan(a, b, VIEWPORT),
                2 => {
                    let factor = (a / 1000.0).exp();
                    let anchor = cam.target_plane_point(Vec2::new(b.abs() % VIEWPORT.x, a.abs() % VIEWPORT.y), VIEWPORT);
                    cam.zoom(factor, anchor);
                }
                _ => cam.zoom(1.0 + b.abs() / 1000.0, None),
            }
            prop_assert!(cam.target.is_finite());
            prop_assert!((-PI..PI).contains(&cam.yaw));
            prop_assert!(cam.pitch.abs() <= MAX_PITCH_RAD);
            prop_assert!((MIN_DISTANCE_MM..=MAX_DISTANCE_MM).contains(&cam.distance_mm));
            prop_assert!(cam.view().is_finite());
        }
    }

    /// The zoom fallback anchor: the point of the target plane under the cursor stays there.
    #[test]
    fn target_plane_anchor_stays_under_the_cursor(
        x in tenths(0, 12800), y in tenths(0, 7200),
        yaw in tenths(-20000, 20000), pitch in tenths(-2000, 2000),
        factor in tenths(3, 30),
    ) {
        let mut cam = Camera::framing(bounds(), aspect());
        cam.orbit(yaw, pitch);
        let px = Vec2::new(x, y);
        let anchor = cam.target_plane_point(px, VIEWPORT).unwrap();
        prop_assert!(to_px(&cam, anchor).distance(px) < 0.05);
        cam.zoom(factor, Some(anchor));
        prop_assert!(to_px(&cam, anchor).distance(px) < 0.05);
    }
}

// --- Engine ----------------------------------------------------------------------------------

fn update(engine: &mut Engine) -> Option<UiUpdate> {
    engine
        .write_update_json()
        .map(|json| serde_json::from_str(json).expect("a valid update"))
}

fn settled() -> Engine {
    let mut engine = Engine::new();
    engine.set_viewport(VIEWPORT.x, VIEWPORT.y, 2.0);
    engine.process();
    update(&mut engine).expect("the first update");
    assert!(engine.take_view_changed(), "a new engine draws once");
    assert!(!engine.take_view_changed());
    engine
}

fn pointer(phase: PointerPhase, x: f32, y: f32, role: PointerRole, gesture: u32) -> Command {
    Command::Pointer {
        phase,
        x_px: x,
        y_px: y,
        role,
        device: PointerDevice::Mouse,
        gesture: GestureId(gesture),
    }
}

#[test]
fn camera_commands_move_the_view_only() {
    let mut engine = settled();
    let start = *engine.camera();
    let commands = [
        Command::CameraOrbit {
            dx_px: 30.0,
            dy_px: 10.0,
        },
        Command::CameraPan {
            dx_px: 5.0,
            dy_px: -5.0,
        },
        Command::CameraZoom {
            factor: 1.5,
            x_px: 100.0,
            y_px: 200.0,
        },
        Command::CameraView {
            view: ViewPreset::Left,
        },
    ];
    for cmd in commands {
        let before = *engine.camera();
        engine.submit(cmd.clone());
        assert!(engine.process().is_empty(), "{cmd:?}");
        assert_ne!(*engine.camera(), before, "{cmd:?}");
        assert!(engine.take_view_changed(), "{cmd:?}");
        assert!(!engine.take_view_changed());
        // The camera never reaches the UI and never enters the history.
        assert!(engine.write_update_json().is_none(), "{cmd:?}");
    }
    assert_eq!(*engine.document(), Document::new_project());
    assert!(!engine.history().can_undo());
    assert_ne!(*engine.camera(), start);

    // A command that changes nothing does not ask for a redraw.
    engine.submit(Command::CameraOrbit {
        dx_px: 0.0,
        dy_px: 0.0,
    });
    engine.process();
    assert!(!engine.take_view_changed());
}

/// Zoomed in on the waist, the buttons of the views go round it from as near; the same button
/// again shows the whole body, and from there they show it whole.
#[test]
fn a_view_keeps_the_zoom_and_asked_again_shows_the_whole_body() {
    let mut engine = settled();
    let show = |engine: &mut Engine, view| {
        engine.submit(Command::CameraView { view });
        engine.process();
        *engine.camera()
    };
    let whole = |engine: &Engine, view| {
        let mut camera = Camera::framing(engine.body_bounds(), aspect());
        camera.preset(view, engine.body_bounds(), aspect());
        camera
    };
    let px = VIEWPORT * Vec2::new(0.5, 0.4);
    engine.submit(Command::CameraZoom {
        factor: 4.0,
        x_px: px.x,
        y_px: px.y,
    });
    engine.process();
    let near = *engine.camera();
    for view in [ViewPreset::Back, ViewPreset::Left, ViewPreset::Right] {
        let seen = show(&mut engine, view);
        assert_eq!(seen.distance_mm.to_bits(), near.distance_mm.to_bits());
        assert!((seen.target.y - near.target.y).abs() < 1e-3, "{view:?}");
        assert_eq!(seen.pitch.to_bits(), 0.0_f32.to_bits());
        let ray = seen.pixel_ray(VIEWPORT * 0.5, VIEWPORT);
        let body = &engine.scene().body;
        assert!(body.raycast(&ray, f32::INFINITY).is_some(), "{view:?}");
    }
    let right = ViewPreset::Right;
    assert_eq!(show(&mut engine, right), whole(&engine, right));
    let front = ViewPreset::Front;
    assert_eq!(show(&mut engine, front), whole(&engine, front));
}

/// Off the body the zoom anchors on the plane through the target.
#[test]
fn zoom_keeps_the_point_under_the_cursor() {
    let mut engine = settled();
    let px = Vec2::new(1250.0, 30.0);
    let anchor = {
        let cam = engine.camera();
        let ray = cam.pixel_ray(px, VIEWPORT);
        assert!(engine.scene().body.raycast(&ray, f32::INFINITY).is_none());
        cam.target_plane_point(px, VIEWPORT).unwrap()
    };
    engine.submit(Command::CameraZoom {
        factor: 2.0,
        x_px: px.x,
        y_px: px.y,
    });
    engine.process();
    let cam = engine.camera();
    assert!(to_px(cam, anchor).distance(px) < 0.05);
    assert!(
        cam.target
            .distance(Camera::framing(engine.body_bounds(), aspect()).target)
            > 10.0
    );
}

/// On the body the zoom anchors on the body point under the cursor, which is in front of
/// the target plane: zooming in comes closer to it than the plane point would.
#[test]
fn zoom_anchors_on_the_body_under_the_cursor() {
    let mut engine = settled();
    let px = Vec2::new(640.0, 300.0);
    let (on_body, on_plane) = {
        let cam = engine.camera();
        let ray = cam.pixel_ray(px, VIEWPORT);
        let hit = engine
            .scene()
            .body
            .raycast(&ray, f32::INFINITY)
            .expect("the body is at the centre");
        assert!(hit.front_facing);
        (
            Vec3::from(ray.at(hit.t)),
            cam.target_plane_point(px, VIEWPORT).unwrap(),
        )
    };
    assert!(on_body.distance(on_plane) > 20.0, "the body is in front");
    for factor in [4.0, 0.5] {
        engine.submit(Command::CameraZoom {
            factor,
            x_px: px.x,
            y_px: px.y,
        });
        engine.process();
        let cam = engine.camera();
        assert!(to_px(cam, on_body).distance(px) < 0.05, "{factor}");
    }
}

#[test]
fn non_finite_camera_commands_are_rejected() {
    let mut engine = settled();
    let before = *engine.camera();
    for cmd in [
        Command::CameraOrbit {
            dx_px: f32::NAN,
            dy_px: 0.0,
        },
        Command::CameraPan {
            dx_px: 0.0,
            dy_px: f32::INFINITY,
        },
        Command::CameraZoom {
            factor: f32::INFINITY,
            x_px: 0.0,
            y_px: 0.0,
        },
        Command::CameraZoom {
            factor: 2.0,
            x_px: f32::NAN,
            y_px: 0.0,
        },
        pointer(PointerPhase::Down, f32::NAN, 0.0, PointerRole::Orbit, 1),
    ] {
        engine.submit(cmd);
    }
    engine.submit(Command::CameraZoom {
        factor: 0.0,
        x_px: 0.0,
        y_px: 0.0,
    });
    engine.process();
    assert_eq!(*engine.camera(), before);
    assert!(!engine.take_view_changed());
    let u = update(&mut engine).unwrap();
    let reasons: Vec<_> = u
        .events
        .iter()
        .map(|e| {
            let Event::CommandRejected { reason, .. } = e else {
                panic!("{e:?}")
            };
            *reason
        })
        .collect();
    assert_eq!(
        reasons,
        [
            RejectReason::NotFinite,
            RejectReason::NotFinite,
            RejectReason::NotFinite,
            RejectReason::NotFinite,
            RejectReason::NotFinite,
            RejectReason::OutOfRange,
        ]
    );
}

#[test]
fn pointer_drags_orbit_and_pan() {
    let mut engine = settled();
    engine.submit(Command::SetMode { mode: Mode::Lines });

    // Orbit drag: the same as one orbit by the total delta.
    let mut expected = *engine.camera();
    expected.orbit(60.0, -20.0);
    engine.submit(pointer(
        PointerPhase::Down,
        100.0,
        100.0,
        PointerRole::Orbit,
        1,
    ));
    engine.submit(pointer(
        PointerPhase::Move,
        130.0,
        95.0,
        PointerRole::Orbit,
        1,
    ));
    engine.process();
    assert!(engine.take_view_changed());
    // A move of another gesture does nothing.
    engine.submit(pointer(
        PointerPhase::Move,
        500.0,
        500.0,
        PointerRole::Orbit,
        7,
    ));
    engine.submit(pointer(
        PointerPhase::Up,
        160.0,
        80.0,
        PointerRole::Orbit,
        1,
    ));
    engine.process();
    let cam = *engine.camera();
    assert!((cam.yaw - expected.yaw).abs() < 1e-5);
    assert!((cam.pitch - expected.pitch).abs() < 1e-5);
    // After the up, moves of the gesture do nothing.
    engine.submit(pointer(
        PointerPhase::Move,
        400.0,
        80.0,
        PointerRole::Orbit,
        1,
    ));
    engine.process();
    assert_eq!(*engine.camera(), cam);

    // Pan drag; a cancel keeps the camera where it is.
    let mut expected = cam;
    expected.pan(-20.0, 10.0, VIEWPORT);
    engine.submit(pointer(PointerPhase::Down, 10.0, 10.0, PointerRole::Pan, 2));
    engine.submit(pointer(
        PointerPhase::Move,
        -10.0,
        20.0,
        PointerRole::Pan,
        2,
    ));
    engine.submit(pointer(
        PointerPhase::Cancel,
        50.0,
        50.0,
        PointerRole::Pan,
        2,
    ));
    engine.process();
    assert!(engine.camera().target.distance(expected.target) < 1e-2);
    assert!(!engine.interaction().gesture_active);
}

#[test]
fn the_tool_orbits_only_in_body_mode() {
    let mut engine = settled();
    engine.submit(Command::SetMode { mode: Mode::Lines });
    // In lines mode a tool drag from the body draws and leaves the camera alone (T23)...
    let cam = *engine.camera();
    engine.take_view_changed();
    engine.submit(pointer(
        PointerPhase::Down,
        640.0,
        300.0,
        PointerRole::Tool,
        3,
    ));
    engine.submit(pointer(
        PointerPhase::Move,
        660.0,
        340.0,
        PointerRole::Tool,
        3,
    ));
    engine.submit(pointer(
        PointerPhase::Up,
        660.0,
        340.0,
        PointerRole::Tool,
        3,
    ));
    engine.process();
    assert_eq!(*engine.camera(), cam);
    assert!(!engine.take_view_changed());
    assert_eq!(engine.document().lines.curve_count(), 1, "a line was drawn");

    // ...and one from the background orbits (D26).
    engine.submit(pointer(
        PointerPhase::Down,
        10.0,
        10.0,
        PointerRole::Tool,
        30,
    ));
    engine.submit(pointer(
        PointerPhase::Move,
        90.0,
        40.0,
        PointerRole::Tool,
        30,
    ));
    engine.submit(pointer(PointerPhase::Up, 90.0, 40.0, PointerRole::Tool, 30));
    engine.process();
    assert_ne!(*engine.camera(), cam);
    assert!(engine.take_view_changed());
    assert_eq!(engine.document().lines.curve_count(), 1);
    let cam = *engine.camera();

    // In body mode the tool orbits (D26).
    engine.submit(Command::SetMode { mode: Mode::Body });
    engine.submit(pointer(
        PointerPhase::Down,
        10.0,
        10.0,
        PointerRole::Tool,
        4,
    ));
    engine.submit(pointer(
        PointerPhase::Move,
        90.0,
        10.0,
        PointerRole::Tool,
        4,
    ));
    engine.process();
    assert!((engine.camera().yaw - (cam.yaw - 80.0 * ORBIT_RAD_PER_PX)).abs() < 1e-5);
    assert!(engine.history().open_gesture().is_none());
    assert_eq!(engine.history().undo_steps(), 1, "only the line drawn");
}

#[test]
fn viewport_reframes_until_the_user_moves_the_camera() {
    let mut engine = Engine::new();
    assert_eq!(engine.viewport().size_css(), VIEWPORT);
    // Portrait tablet: the body is reframed for the narrower view.
    engine.set_viewport(600.0, 900.0, 2.0);
    assert!(engine.take_view_changed());
    let body = engine.body_bounds();
    assert_eq!(*engine.camera(), Camera::framing(body, 600.0 / 900.0));
    assert!((engine.viewport().scale - 2.0).abs() < f32::EPSILON);
    // Same size: nothing.
    engine.set_viewport(600.0, 900.0, 2.0);
    assert!(!engine.take_view_changed());
    // Invalid sizes are ignored.
    for (w, h, s) in [
        (f32::NAN, 1.0, 1.0),
        (-1.0, 1.0, 1.0),
        (1.0, f32::INFINITY, 1.0),
        (1.0, 1.0, 0.0),
    ] {
        engine.set_viewport(w, h, s);
        assert!(!engine.take_view_changed());
    }
    // An empty canvas is a size like another (minimized window).
    engine.set_viewport(0.0, 0.0, 2.0);
    assert!(engine.take_view_changed());
    engine.set_viewport(600.0, 900.0, 2.0);
    engine.take_view_changed();

    engine.submit(Command::CameraOrbit {
        dx_px: 10.0,
        dy_px: 0.0,
    });
    engine.process();
    let moved = *engine.camera();
    engine.set_viewport(1600.0, 900.0, 1.0);
    assert!(engine.take_view_changed());
    assert_eq!(*engine.camera(), moved, "the user's camera stays");
    // Presets frame with the current aspect.
    engine.submit(Command::CameraView {
        view: ViewPreset::Front,
    });
    engine.process();
    assert_eq!(*engine.camera(), Camera::framing(body, 1600.0 / 900.0));
}

#[test]
fn body_bounds_are_framed_until_the_user_moves_the_camera() {
    let body = Aabb {
        min: Vec3A::new(-485.4, 0.0, -91.4),
        max: Vec3A::new(485.4, 1589.8, 292.0),
    };
    let mut engine = Engine::new();
    assert_eq!(engine.body_bounds(), engine.scene().body.bounds());
    engine.take_view_changed();
    engine.set_body_bounds(body);
    assert_eq!(engine.body_bounds(), body);
    assert!(engine.take_view_changed(), "reframed at once");
    assert_eq!(*engine.camera(), Camera::framing(body, aspect()));
    engine.set_body_bounds(body);
    assert!(!engine.take_view_changed(), "same bounds: nothing");
    // Empty and non-finite bounds are ignored.
    for bad in [
        Aabb::from_points(&[]),
        Aabb {
            min: Vec3A::splat(f32::NAN),
            max: Vec3A::ONE,
        },
    ] {
        engine.set_body_bounds(bad);
        assert_eq!(engine.body_bounds(), body);
        assert!(!engine.take_view_changed());
    }

    // Once the user moved, new bounds wait for a preset.
    engine.submit(Command::CameraOrbit {
        dx_px: 10.0,
        dy_px: 0.0,
    });
    engine.process();
    let moved = *engine.camera();
    engine.set_body_bounds(bounds());
    assert_eq!(*engine.camera(), moved);
    engine.set_body_bounds(body);
    engine.submit(Command::CameraView {
        view: ViewPreset::Left,
    });
    engine.process();
    let mut left = Camera::framing(body, aspect());
    left.preset(ViewPreset::Left, body, aspect());
    assert_eq!(*engine.camera(), left);
}
