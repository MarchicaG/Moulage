//! The body derived from the measurements in the engine (T20, D27).

use glam::Vec3A;
use mou_core::scene::body::{WAIST_EASE_GIRTH_MM, test_util::set_waist_girth};
use mou_core::{Command, Edit, Engine, GestureId, Measurement, RefLineKey, UiUpdate};
use mou_math::Ray;
use mou_mesh::body::{REACHED_TOLERANCE_MM, SizeRow};

fn set(key: Measurement, value_mm: f64, gesture: Option<u32>) -> Command {
    Command::Edit {
        edit: Edit::SetMeasurement { key, value_mm },
        gesture: gesture.map(GestureId),
    }
}

fn update(engine: &mut Engine) -> Option<UiUpdate> {
    engine
        .write_update_json()
        .map(|json| serde_json::from_str(json).expect("a valid update"))
}

fn bits(points: &[Vec3A]) -> Vec<[u32; 3]> {
    points
        .iter()
        .map(|p| p.to_array().map(f32::to_bits))
        .collect()
}

/// A vertical ray down the middle of the trunk at height `y`, from the front.
fn hit_front(engine: &Engine, y: f32) -> f32 {
    let ray = Ray::new(Vec3A::new(0.0, y, 2000.0), Vec3A::NEG_Z);
    let body = &engine.scene().body;
    let hit = body
        .raycast(&ray, f32::INFINITY)
        .expect("the trunk is there");
    ray.at(hit.t).z
}

#[test]
fn a_measurement_updates_positions_bvh_and_measured_values() {
    let mut engine = Engine::new();
    engine.process();
    let body = &engine.scene().body;
    let (positions, normals) = (body.positions().to_vec(), body.normals().to_vec());
    let revision = body.revision();
    let hips = body.actual_mm(Measurement::Hips);
    let hips_line = body.ref_line(RefLineKey::Hips).points.to_vec();
    let front = hit_front(&engine, 900.0);

    engine.submit(set(Measurement::Hips, 1100.0, None));
    engine.process();
    let body = &engine.scene().body;
    assert_eq!(body.revision(), revision.wrapping_add(1));
    assert_ne!(body.positions(), positions.as_slice());
    assert_ne!(body.normals(), normals.as_slice());
    assert!(
        (body.actual_mm(Measurement::Hips) - 1100.0).abs() <= REACHED_TOLERANCE_MM,
        "{} for {hips} before",
        body.actual_mm(Measurement::Hips)
    );
    assert!(body.reached(Measurement::Hips));
    assert_ne!(body.ref_line(RefLineKey::Hips).points, hips_line.as_slice());
    // The BVH was refitted: the ray meets the new, rounder front.
    assert!(hit_front(&engine, 900.0) > front + 5.0);
    // The surface for the curves is the same body.
    let surface = body.surface();
    assert_eq!(surface.pos, body.positions());
    assert_eq!(surface.normals, body.normals());
    assert_eq!(
        surface.bvh.bounds(),
        mou_math::Aabb::from_points(body.positions())
    );

    // The same measurements again: nothing to do.
    engine.submit(set(Measurement::Hips, 1100.0, None));
    engine.process();
    assert_eq!(
        engine.scene().body.revision(),
        revision.wrapping_add(1),
        "unchanged"
    );
}

/// D18: the body is a pure function of the measurements.
#[test]
fn two_histories_to_the_same_measurements_give_the_same_body() {
    let mut a = Engine::new();
    for (key, value) in [
        (Measurement::Waist, 760.0),
        (Measurement::Height, 1700.0),
        (Measurement::Bust, 1000.0),
        (Measurement::Waist, 720.0),
    ] {
        a.submit(set(key, value, None));
        a.process();
    }
    let mut b = Engine::new();
    b.submit(Command::ApplySize {
        size: 54,
        gesture: GestureId(1),
    });
    b.process();
    b.submit(Command::Undo {});
    b.process();
    for (key, value) in [
        (Measurement::Bust, 1000.0),
        (Measurement::Height, 1700.0),
        (Measurement::Waist, 720.0),
    ] {
        // One gesture, through intermediate values.
        b.submit(set(key, value - 15.0, Some(9)));
        b.submit(set(key, value, Some(9)));
        b.process();
    }
    assert_eq!(a.document(), b.document());
    let (a, b) = (&a.scene().body, &b.scene().body);
    assert_eq!(bits(a.positions()), bits(b.positions()));
    assert_eq!(bits(a.normals()), bits(b.normals()));
    assert_eq!(a.bvh().nodes(), b.bvh().nodes());
    for key in Measurement::ALL {
        assert_eq!(a.actual_mm(key).to_bits(), b.actual_mm(key).to_bits());
    }
}

#[test]
fn apply_size_is_undone_in_one_step() {
    let mut engine = Engine::new();
    engine.process();
    let before = bits(engine.scene().body.positions());
    engine.submit(Command::ApplySize {
        size: 38,
        gesture: GestureId(5),
    });
    engine.process();
    let row = SizeRow::of(38).expect("in the table");
    for (key, value) in row.entries() {
        let key = Measurement::from_mesh(key);
        assert_eq!(engine.document().avatar.measurements.get(key), value);
        assert!(engine.scene().body.reached(key), "{key:?}");
    }
    assert_eq!(update(&mut engine).unwrap().avatar.unwrap().size, Some(38));
    engine.submit(Command::Undo {});
    engine.process();
    assert!(!engine.history().can_undo());
    assert_eq!(bits(engine.scene().body.positions()), before);
    assert_eq!(update(&mut engine).unwrap().avatar.unwrap().size, Some(42));
}

/// Every size of the table is a body that has all its measurements.
#[test]
fn every_size_is_reached() {
    let mut engine = Engine::new();
    for row in &mou_mesh::body::SIZES_IT {
        engine.submit(Command::ApplySize {
            size: row.size,
            gesture: GestureId(row.size),
        });
        engine.process();
        let avatar = update(&mut engine).unwrap().avatar.unwrap();
        assert_eq!(avatar.size, Some(row.size));
        for view in avatar.measurements {
            assert!(view.reached, "size {}: {view:?}", row.size);
        }
    }
}

#[test]
fn every_measurement_has_a_line_to_light_up() {
    let engine = Engine::new();
    let body = &engine.scene().body;
    for key in Measurement::ALL {
        let line = body.measure_line(key);
        assert!(line.points.len() >= 2, "{key:?}");
        assert!(line.points.iter().all(|p| p.is_finite()), "{key:?}");
        let girth = matches!(
            key,
            Measurement::Bust | Measurement::Underbust | Measurement::Waist | Measurement::Hips
        );
        assert_eq!(line.closed, girth, "{key:?}");
    }
    let bust = body.measure_line(Measurement::Bust);
    assert_eq!(bust.points, body.ref_line(RefLineKey::Bust).points);
    for key in RefLineKey::ALL {
        let line = body.ref_line(key);
        assert!(line.points.len() >= 2, "{key:?}");
        assert!(line.points.iter().all(|p| p.is_finite()), "{key:?}");
    }
    // The stature is a vertical segment as long as the measured stature.
    let height = body.measure_line(Measurement::Height).points;
    let length = f64::from(height[0].distance(height[1]));
    assert!((length - body.actual_mm(Measurement::Height)).abs() < 0.5);
}

#[test]
fn anchors_name_faces_of_the_body() {
    let engine = Engine::new();
    let body = &engine.scene().body;
    let faces = body.topology().face_count();
    let at = |face, u, v| mou_core::Anchor { face, u, v };
    assert!(body.surface_point(at(0, 0.2, 0.3)).is_some());
    assert!(body.surface_point(at(faces - 1, 1.0, 0.0)).is_some());
    assert!(body.surface_point(at(faces, 0.2, 0.3)).is_none());
    assert!(body.surface_point(at(u32::MAX, 0.0, 0.0)).is_none());
    assert!(body.surface_point(at(0, 0.8, 0.8)).is_none());
}

// ---------------------------------------------------------------------------------------------
// The tailoring form (M2-F04, D44)

fn set_form(amount: f32, gesture: Option<u32>) -> Command {
    Command::Edit {
        edit: Edit::SetForm { amount },
        gesture: gesture.map(GestureId),
    }
}

fn at_size(size: u32, form: f32) -> Engine {
    let mut engine = Engine::new();
    engine.submit(Command::ApplySize {
        size,
        gesture: GestureId(1),
    });
    engine.submit(set_form(form, None));
    engine.process();
    engine
}

/// The measurements and the sizes come from the skin: the form changes none of them, to the
/// bit, and neither the skin nor the fit.
#[test]
fn measurements_and_sizes_do_not_depend_on_the_form() {
    for size in [38, 44, 54] {
        let mut on = at_size(size, 1.0);
        let mut off = at_size(size, 0.0);
        let (a, b) = (&on.scene().body, &off.scene().body);
        assert!(a.on_form() && !b.on_form());
        assert_ne!(bits(a.positions()), bits(b.positions()), "size {size}");
        assert_eq!(bits(a.skin_positions()), bits(b.skin_positions()));
        assert_eq!(bits(a.skin_normals()), bits(b.skin_normals()));
        assert_eq!(a.weights(), b.weights());
        for key in Measurement::ALL {
            assert_eq!(
                a.actual_mm(key).to_bits(),
                b.actual_mm(key).to_bits(),
                "{key:?}"
            );
            assert_eq!(a.reached(key), b.reached(key), "{key:?}");
        }
        let avatar = |engine: &mut Engine| update(engine).unwrap().avatar.unwrap();
        let (mut with, without) = (avatar(&mut on), avatar(&mut off));
        assert_eq!((with.form, without.form), (1.0, 0.0));
        with.form = 0.0;
        assert_eq!(with, without, "size {size}");
        assert_eq!(with.size, Some(size));
    }
}

/// The working surface is the form: a ray into the hollow between the breasts meets the
/// form, well in front of the skin, and the curves, the BVH and the landmarks use it.
#[test]
fn the_working_surface_is_the_form() {
    let engine = at_size(54, 1.0);
    let body = &engine.scene().body;
    let surface = body.surface();
    assert_eq!(surface.pos, body.positions());
    assert_eq!(surface.normals, body.normals());
    assert_eq!(
        surface.bvh.bounds(),
        mou_math::Aabb::from_points(body.positions())
    );
    assert!(body.form_stats().max_lift_mm > 20.0);
    let y = body.landmark(mou_core::LandmarkKey::BustApexL).y;
    let ray = Ray::new(Vec3A::new(0.0, y, 2000.0), Vec3A::NEG_Z);
    let on_form = ray.at(body.raycast(&ray, f32::INFINITY).expect("the trunk").t);
    let skin = mou_mesh::Bvh::build(body.topology(), body.skin_positions());
    let hit = skin
        .raycast(body.topology(), body.skin_positions(), &ray, f32::INFINITY)
        .expect("the trunk");
    let on_skin = ray.at(hit.t);
    // The 54 is the deepest: 38 mm between the breasts at the height of the bust points.
    assert!(on_form.z > on_skin.z + 20.0, "{on_form} {on_skin}");
}

/// Switching the form on and off in one gesture is one undo step, back to the body before,
/// bit for bit; a change of the form alone keeps the fit and the skin.
#[test]
fn the_switch_is_one_undo_step() {
    let mut engine = Engine::new();
    engine.process();
    let body = &engine.scene().body;
    let (before, skin, revision) = (
        bits(body.positions()),
        bits(body.skin_positions()),
        body.revision(),
    );
    let steps = engine.history().undo_len();
    engine.submit(set_form(0.0, Some(3)));
    engine.process();
    let body = &engine.scene().body;
    assert!(!body.on_form());
    assert_eq!(body.revision(), revision.wrapping_add(1));
    assert_eq!(bits(body.positions()), skin);
    assert_ne!(bits(body.positions()), before);
    for amount in [1.0, 0.0] {
        engine.submit(set_form(amount, Some(3)));
        engine.process();
    }
    engine.submit(Command::EndGesture {
        gesture: GestureId(3),
    });
    engine.process();
    assert_eq!(engine.history().undo_len(), steps + 1);
    engine.submit(Command::Undo {});
    engine.process();
    assert_eq!(engine.history().undo_len(), steps);
    let body = &engine.scene().body;
    assert!(body.on_form());
    assert_eq!(bits(body.positions()), before);
    assert_eq!(bits(body.skin_positions()), skin);
}

// ---------------------------------------------------------------------------------------------
// The ease (M3-T31)

fn set_ease(mm: f32, gesture: Option<u32>) -> Command {
    Command::Edit {
        edit: Edit::SetEase { mm },
        gesture: gesture.map(GestureId),
    }
}

/// The measurements and the sizes come from the skin: the ease changes none of them, to the
/// bit; the working surface stands off the form, and the avatar section reports the gains of
/// the rings of the bust, the waist and the hips.
#[test]
fn measurements_and_sizes_do_not_depend_on_the_ease() {
    for size in [38, 44, 54] {
        let mut none = at_size(size, 1.0);
        let mut eased = at_size(size, 1.0);
        eased.submit(set_ease(10.0, None));
        eased.process();
        let (a, b) = (&eased.scene().body, &none.scene().body);
        assert!(a.on_ease() && !b.on_ease());
        assert_ne!(bits(a.positions()), bits(b.positions()), "size {size}");
        assert_eq!(bits(a.skin_positions()), bits(b.skin_positions()));
        assert_eq!(a.weights(), b.weights());
        for key in Measurement::ALL {
            assert_eq!(a.actual_mm(key).to_bits(), b.actual_mm(key).to_bits());
            assert_eq!(a.reached(key), b.reached(key), "{key:?}");
        }
        let avatar = |engine: &mut Engine| update(engine).unwrap().avatar.unwrap();
        let gains = a.ease_gain_mm();
        let (mut with, without) = (avatar(&mut eased), avatar(&mut none));
        assert_eq!((with.ease_mm, without.ease_mm), (10.0, 0.0));
        assert_eq!(without.ease_gain_mm, [0.0; 3]);
        for gain in with.ease_gain_mm {
            let share = gain / (std::f32::consts::TAU * 10.0);
            assert!((0.87..=1.10).contains(&share), "size {size}: {gain} mm");
        }
        assert_eq!(with.ease_gain_mm, gains);
        with.ease_mm = 0.0;
        with.ease_gain_mm = [0.0; 3];
        assert_eq!(with, without, "size {size}");
        assert_eq!(with.size, Some(size));
    }
}

/// Held at the waist (M8), the ease gives the waist the girth of the engine, the hips what they
/// had but for a fraction of a millimetre, and leaves the body under them where it was, within
/// a micrometre: the legs of the garment look at the sections above them too. Measured: 6e-5 mm.
/// Without the hold the body is the one there always was, to the bit.
#[test]
fn the_ease_held_at_the_waist_is_full_at_the_hips() {
    for (size, mm) in [(38, 10.0), (46, 10.0), (54, 10.0), (38, 20.0), (54, 20.0)] {
        let eased = |girth| {
            set_waist_girth(girth);
            let mut engine = at_size(size, 1.0);
            engine.submit(set_ease(mm, None));
            engine.process();
            set_waist_girth(None);
            engine
        };
        let (free, held, again) = (eased(None), eased(Some(WAIST_EASE_GIRTH_MM)), eased(None));
        let (free, held) = (&free.scene().body, &held.scene().body);
        assert_eq!(bits(free.positions()), bits(again.scene().body.positions()));
        let [bust, waist, hips] = held.ease_gain_mm();
        assert!(
            (waist - WAIST_EASE_GIRTH_MM).abs() < 0.5,
            "size {size}: {waist}"
        );
        // Above the waist too: such a garment has nothing there.
        assert!(bust < 1.5 * WAIST_EASE_GIRTH_MM, "size {size}: {bust}");
        assert!(
            (hips - free.ease_gain_mm()[2]).abs() < 0.5,
            "size {size}: {hips}"
        );
        // The lowest point of the hip line on the surface under the ease is under all of it.
        let line = held.ref_line(RefLineKey::Hips).points;
        let level = line.iter().map(|p| p.y).fold(f32::INFINITY, f32::min) - 10.0;
        let under = |v: &usize| held.base_positions()[*v].y < level;
        let moved = (0..held.positions().len())
            .filter(under)
            .map(|v| held.positions()[v].distance(free.positions()[v]))
            .fold(0.0, f32::max);
        assert!(moved < 1e-3, "size {size}: {moved}");
    }
}

/// M3-d R2 in the engine: during a drag of a measurement with ease, the field of the body
/// before the drag holds; the first frame where the body stays still rebuilds it, and so
/// does the end of the gesture. The body then is the one of a new engine on the same
/// document, to the bit, and so are the gains it reports.
#[test]
fn during_a_drag_the_ease_field_waits_for_a_still_frame() {
    let mut engine = at_size(44, 1.0);
    engine.submit(set_ease(10.0, None));
    engine.process();
    update(&mut engine);
    assert!(!engine.scene().body.ease_field_behind());
    for (i, waist) in [700.0, 705.0, 710.0].into_iter().enumerate() {
        engine.submit(set(Measurement::Waist, waist, Some(9)));
        engine.process();
        assert!(engine.scene().body.ease_field_behind(), "frame {i}");
    }
    let revision = engine.scene().body.revision();
    engine.process();
    let body = &engine.scene().body;
    assert!(!body.ease_field_behind(), "a still frame rebuilds it");
    assert_ne!(body.revision(), revision, "a new body for what lies on it");
    let gains = body.ease_gain_mm();
    let sent = update(&mut engine)
        .unwrap()
        .avatar
        .expect("the gains changed");
    assert_eq!(sent.ease_gain_mm, gains);
    engine.submit(set(Measurement::Waist, 715.0, Some(9)));
    engine.process();
    assert!(engine.scene().body.ease_field_behind());
    engine.submit(Command::EndGesture {
        gesture: GestureId(9),
    });
    engine.process();
    assert!(
        !engine.scene().body.ease_field_behind(),
        "the end of the gesture"
    );

    let mut fresh = Engine::new();
    fresh.submit(Command::LoadDocument {
        json: serde_json::to_string(engine.document()).expect("a document"),
    });
    fresh.process();
    let (a, b) = (&engine.scene().body, &fresh.scene().body);
    assert_eq!(bits(a.positions()), bits(b.positions()));
    assert_eq!(bits(a.normals()), bits(b.normals()));
    assert_eq!(a.ease_gain_mm(), b.ease_gain_mm());
}
