//! The cloth taken with the mouse, on the CPU (`mou_sim::grab`): the ray against known
//! triangles, the vertices that go with the point taken, the target that does not run and
//! the constraint that follows it without tearing.

#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::float_cmp,
    clippy::many_single_char_names
)]

mod cpu_common;
mod grab_common;

use glam::{Vec3, Vec4};
use grab_common::{COPY_BEHIND_MM, Dice, PITCH_MM, SQUARES, lattice};
use mou_sim::grab::{
    GRAB_MAX, GRAB_RADIUS_MM, GRAB_SPEED_MM_S, GRAB_STEP_MAX_MM, GRAB_YIELD_FROM_MM, GRAB_YIELD_MM,
    GrabVertex, GrabWork, PICK_TIE, PickHit, Pressing, felt, follow, grab, pick, ray_triangle,
    seize, select, step_max, weight,
};
use mou_sim::touch::{TOUCH_BACK, TOUCH_NONE, TOUCH_SLOTS};
use proptest::prelude::*;

/// What two computations of the same point may differ by, mm.
const POINT_TOL_MM: f32 = 1e-3;
/// A hit beside a triangle is put on its border ([`PICK_EDGE`] of a side of
/// [`grab_common::PITCH_MM`], along two of them): the point on the triangle and the
/// point on the ray are then this far apart at most, mm.
const EDGE_TOL_MM: f32 = 0.05;

#[test]
fn a_ray_meets_a_known_triangle_from_either_side() {
    let (a, b, c) = (
        Vec3::ZERO,
        Vec3::new(30.0, 0.0, 0.0),
        Vec3::new(0.0, 30.0, 0.0),
    );
    // Through (10, 5): u = 1/3, v = 1/6, from 50 mm in front and from 20 behind.
    for (origin, direction, t) in [
        (Vec3::new(10.0, 5.0, 50.0), Vec3::NEG_Z, 50.0),
        (Vec3::new(10.0, 5.0, -20.0), Vec3::Z, 20.0),
        (Vec3::new(10.0, 5.0, 50.0), Vec3::new(0.0, 0.0, -2.0), 25.0),
    ] {
        let [got, u, v] = ray_triangle(origin, direction, a, b, c).expect("a hit");
        assert!(
            (got - t).abs() < 1e-4 && (u - 1.0 / 3.0).abs() < 1e-6 && (v - 1.0 / 6.0).abs() < 1e-6
        );
    }
    // Outside, behind the origin, along the triangle, and a triangle with no area.
    assert!(ray_triangle(Vec3::new(20.0, 20.0, 50.0), Vec3::NEG_Z, a, b, c).is_none());
    assert!(ray_triangle(Vec3::new(10.0, 5.0, 50.0), Vec3::Z, a, b, c).is_none());
    assert!(ray_triangle(Vec3::new(-5.0, 5.0, 0.0), Vec3::X, a, b, c).is_none());
    assert!(ray_triangle(Vec3::new(10.0, 0.0, 50.0), Vec3::NEG_Z, a, b, b * 2.0).is_none());
    // On a corner and on an edge: taken.
    assert!(ray_triangle(Vec3::new(0.0, 0.0, 5.0), Vec3::NEG_Z, a, b, c).is_some());
    assert!(ray_triangle(Vec3::new(15.0, 0.0, 5.0), Vec3::NEG_Z, a, b, c).is_some());
}

/// A ray through a vertex of the garment, or through a point of one of its edges, meets
/// the garment there. Each of the triangles round the point finds it on its border to
/// within a rounding, and without [`PICK_EDGE`] now and then every one of them finds it
/// just outside: the ray went through the sheet and met what is behind, or nothing (in the
/// product: a press on the foremost vertex of the skirt at rest turned the view).
#[test]
fn a_ray_through_a_vertex_or_an_edge_meets_the_garment() {
    let garment = lattice(1, false);
    let corner = |i: u32| Vec3::from_slice(&garment.positions[i as usize][..3]);
    let eyes = [
        Vec3::new(0.0, 0.0, 2600.0),
        Vec3::new(431.7, -212.3, 2377.1),
        Vec3::new(-97.3, 1255.9, 1810.4),
    ];
    let mut tried = 0;
    for tri in garment.indices.as_chunks::<3>().0 {
        let [a, b, c] = tri.map(corner);
        // The corners, and a point of each side.
        for through in [a, b, c, a.lerp(b, 0.37), b.lerp(c, 0.5), c.lerp(a, 0.81)] {
            for eye in eyes {
                for direction in [through - eye, (through - eye).normalize()] {
                    tried += 1;
                    let hit = pick(&garment.positions, &garment.indices, eye, direction)
                        .unwrap_or_else(|| panic!("the ray from {eye} through {through} misses"));
                    let k = 3 * hit.triangle as usize;
                    let (p, q, r) = (
                        corner(garment.indices[k]),
                        corner(garment.indices[k + 1]),
                        corner(garment.indices[k + 2]),
                    );
                    // On the triangle, to the rounding of the two shares.
                    assert!(
                        hit.u >= 0.0 && hit.v >= 0.0 && hit.u + hit.v <= 1.0 + 1e-6,
                        "{hit:?}"
                    );
                    let on_triangle = p + hit.u * (q - p) + hit.v * (r - p);
                    // The sheet is waved: a ray that grazes it may meet it before the point.
                    let met = eye + hit.t * direction;
                    assert!(
                        met.distance(on_triangle) < EDGE_TOL_MM,
                        "{hit:?}: {met} on the ray, {on_triangle} on the triangle"
                    );
                    assert!(
                        (met - eye).length() <= (through - eye).length() + EDGE_TOL_MM,
                        "the ray from {eye} through {through} went through: {hit:?}"
                    );
                }
            }
        }
    }
    assert!(tried > 10_000);
}

#[test]
fn the_nearer_of_two_sheets_is_picked() {
    let garment = lattice(2, false);
    let per_copy = garment.triangle_count() / 2;
    let front = pick(
        &garment.positions,
        &garment.indices,
        Vec3::new(3.0, 4.0, 300.0),
        Vec3::NEG_Z,
    )
    .expect("the sheet in front");
    assert!((front.triangle as usize) < per_copy);
    let back = pick(
        &garment.positions,
        &garment.indices,
        Vec3::new(3.0, 4.0, -300.0),
        Vec3::Z,
    )
    .expect("the sheet behind");
    assert!(back.triangle as usize >= per_copy);
    assert!(
        pick(
            &garment.positions,
            &garment.indices,
            Vec3::new(900.0, 0.0, 300.0),
            Vec3::NEG_Z
        )
        .is_none()
    );
}

/// The point the ray from `origin` gives is on the triangle it names, and no triangle is met
/// nearer by more than the units in the last place [`pick`] calls the same hit
/// ([`PICK_TIE`]): from 128 to 256 mm away, where the sheet is, 8 of them are 1.22e-4 mm.
fn the_pick_is_the_first(origin: Vec3, direction: Vec3) {
    let garment = lattice(2, false);
    let corner = |i: u32| Vec3::from_slice(&garment.positions[i as usize][..3]);
    let Some(hit) = pick(&garment.positions, &garment.indices, origin, direction) else {
        return;
    };
    let k = 3 * hit.triangle as usize;
    let [a, b, c] = [0, 1, 2].map(|i| corner(garment.indices[k + i]));
    let on_triangle = a + hit.u * (b - a) + hit.v * (c - a);
    assert!((origin + hit.t * direction).distance(on_triangle) < EDGE_TOL_MM);
    for tri in garment.indices.as_chunks::<3>().0 {
        if let Some([t, ..]) = ray_triangle(
            origin,
            direction,
            corner(tri[0]),
            corner(tri[1]),
            corner(tri[2]),
        ) {
            // Positive floats are in the order of their bits.
            assert!(
                hit.t.to_bits() <= t.to_bits() + PICK_TIE,
                "{hit:?}, and {tri:?} at {t}"
            );
        }
    }
}

/// Two triangles on the edge the ray meets, exactly [`PICK_TIE`] apart: the farther has the
/// lower index and is taken. Found by the test below, which then allowed 1e-4 mm and not
/// what the code says (2026-12-24).
#[test]
fn a_tie_at_its_limit_is_one_hit() {
    let origin = Vec3::new(-0.412_552_9, -62.085_82, 250.0);
    let direction = Vec3::new(0.096_720_81, 0.191_568_5, -1.0);
    the_pick_is_the_first(origin, direction);
    let garment = lattice(2, false);
    let hit = pick(&garment.positions, &garment.indices, origin, direction).expect("the sheet");
    let nearest = garment
        .indices
        .as_chunks::<3>()
        .0
        .iter()
        .filter_map(|tri| {
            let [a, b, c] = tri.map(|i| Vec3::from_slice(&garment.positions[i as usize][..3]));
            ray_triangle(origin, direction, a, b, c).map(|[t, ..]| t.to_bits())
        })
        .min()
        .expect("the sheet");
    assert_eq!(hit.t.to_bits() - nearest, PICK_TIE, "the case is the limit");
}

proptest! {
    /// Wherever the ray comes from, the point it gives is on the triangle it names, and
    /// no triangle is met nearer.
    #[test]
    fn a_pick_is_the_first_point_of_the_ray_on_the_garment(
        x in -140.0_f32..140.0, y in -140.0_f32..140.0,
        dx in -0.4_f32..0.4, dy in -0.4_f32..0.4,
    ) {
        the_pick_is_the_first(Vec3::new(x, y, 250.0), Vec3::new(dx, dy, -1.0));
    }

    /// The target never moves faster than decided, and gets there.
    #[test]
    fn the_target_does_not_run(
        wanted in (-500.0_f32..500.0, -500.0_f32..500.0, -500.0_f32..500.0),
    ) {
        let wanted = Vec3::from(wanted);
        let dt = 1.0 / 60.0;
        let mut held = Vec3::ZERO;
        for _ in 0..200 {
            let next = follow(held, wanted, dt);
            prop_assert!(next.distance(held) <= GRAB_SPEED_MM_S * dt * 1.0001);
            held = next;
        }
        prop_assert!(held.distance(wanted) < POINT_TOL_MM);
    }
}

#[test]
fn a_target_that_is_not_a_number_is_not_followed() {
    let held = Vec3::new(1.0, 2.0, 3.0);
    assert_eq!(follow(held, Vec3::NAN, 1.0 / 60.0), held);
    assert_eq!(follow(held, Vec3::INFINITY, 1.0 / 60.0), held);
    assert_eq!(follow(held, held, 1.0 / 60.0), held);
}

#[test]
fn the_vertices_taken_are_round_the_point_on_its_own_sheet() {
    let garment = lattice(2, false);
    let per_copy = garment.vertex_count() / 2;
    let mut work = GrabWork::default();
    let mut list = Vec::new();
    let mut dice = Dice(7);
    for _ in 0..50 {
        let triangle = (dice.roll() * garment.triangle_count() as f32) as u32;
        let (u, v) = (0.5 * dice.roll(), 0.5 * dice.roll());
        let hit = PickHit {
            triangle,
            t: 1.0,
            u,
            v,
        };
        select(&garment, &hit, &mut work, &mut list);
        let k = 3 * triangle as usize;
        let corners = [
            garment.indices[k],
            garment.indices[k + 1],
            garment.indices[k + 2],
        ];
        let paper = |i: u32| glam::Vec2::from_array(garment.rest[i as usize].uv);
        let taken = paper(corners[0])
            + u * (paper(corners[1]) - paper(corners[0]))
            + v * (paper(corners[2]) - paper(corners[0]));
        assert!(list.len() >= 3 && list.len() <= GRAB_MAX);
        let copy = corners[0] as usize / per_copy;
        for (n, entry) in list.iter().enumerate() {
            assert!(entry.weight > 0.0 && entry.weight <= 1.0);
            assert_eq!(entry.index as usize / per_copy, copy, "the other sheet");
            assert!(list[..n].iter().all(|e| e.index != entry.index), "twice");
            if !corners.contains(&entry.index) {
                let distance = paper(entry.index).distance(taken);
                assert!(distance < GRAB_RADIUS_MM);
                assert!((entry.weight - weight(distance)).abs() < 1e-6);
            }
        }
        for corner in corners {
            assert!(list.iter().any(|e| e.index == corner));
        }
        // Every vertex of the sheet within the radius is there: the disc is whole.
        let inside = (0..per_copy as u32)
            .map(|i| i + (copy * per_copy) as u32)
            .filter(|&i| weight(paper(i).distance(taken)) > 0.0)
            .count();
        assert!(list.len() >= inside, "{} of {inside}", list.len());
    }
    // The sheets are far enough apart for the test to mean something.
    assert!(COPY_BEHIND_MM > GRAB_RADIUS_MM && SQUARES as f64 * PITCH_MM > 100.0);
    assert!(
        weight(0.0) == 1.0 && weight(GRAB_RADIUS_MM) == 0.0 && weight(2.0 * GRAB_RADIUS_MM) == 0.0
    );
}

#[test]
fn the_grab_follows_by_steps_and_leaves_the_pinned() {
    let mut pos = vec![
        Vec4::new(0.0, 0.0, 0.0, 1.0),
        Vec4::new(10.0, 0.0, 0.0, 1.0),
        Vec4::new(20.0, 0.0, 0.0, 0.0),
    ];
    let mut disp = vec![Vec4::ZERO; 3];
    let mut list = vec![
        GrabVertex::new(0, 1.0),
        GrabVertex::new(1, 0.5),
        GrabVertex::new(2, 1.0),
        // Past the garment: ignored.
        GrabVertex::new(9, 1.0),
    ];
    let anchor = Vec3::new(1.0, 0.0, 0.0);
    seize(&pos, anchor, &mut list);
    assert_eq!(list[1].offset, [9.0, 0.0, 0.0]);
    // Held where it is: nothing moves.
    let before = pos.clone();
    grab(&mut pos, &mut disp, None, &list, anchor);
    assert_eq!(pos, before);
    // A target 100 mm away: every substep a step of the most allowed, the same in `disp`.
    let target = anchor + Vec3::new(0.0, 100.0, 0.0);
    grab(&mut pos, &mut disp, None, &list, target);
    for i in 0..2 {
        let moved = (pos[i] - before[i]).truncate();
        assert!((moved.length() - GRAB_STEP_MAX_MM).abs() < 1e-6);
        assert_eq!(disp[i].truncate(), moved);
        assert_eq!(pos[i].w, before[i].w);
    }
    assert_eq!(pos[2], before[2], "pinned");
    // Held long enough it gets there, each vertex at its offset.
    for _ in 0..2000 {
        grab(&mut pos, &mut disp, None, &list, target);
    }
    for (i, entry) in list.iter().take(2).enumerate() {
        let goal = target + Vec3::from_array(entry.offset);
        assert!(pos[i].truncate().distance(goal) < POINT_TOL_MM);
    }
    // What is not a number moves nothing.
    let there = pos.clone();
    grab(&mut pos, &mut disp, None, &list, Vec3::NAN);
    assert_eq!(pos, there);
}

/// Two triangles, the first held by two of its corners and the second another layer; the
/// rows of the contact of six vertices, all empty.
fn two_layers() -> (Vec<u32>, Vec<u32>, [GrabVertex; 2]) {
    let indices = vec![0, 1, 2, 3, 4, 5];
    let near = vec![TOUCH_NONE; 6 * TOUCH_SLOTS];
    (
        indices,
        near,
        [GrabVertex::new(0, 1.0), GrabVertex::new(1, 0.4)],
    )
}

/// How far the two vertices held go in a substep towards a target far away.
fn pulled(pressing: Option<&Pressing<'_>>, list: &[GrabVertex]) -> [f32; 2] {
    let mut pos = vec![Vec4::new(0.0, 0.0, 0.0, 1.0); 6];
    let mut disp = vec![Vec4::ZERO; 6];
    grab(&mut pos, &mut disp, pressing, list, Vec3::X * 100.0);
    assert!(pos[2..].iter().all(|p| p.x == 0.0), "not held");
    [pos[0].x, pos[1].x]
}

/// The hand pulls whole what no other layer stops, less where the contact has a repair that
/// stopped no approach, and nothing where it is large; and it gives as one: a vertex held
/// that is pressed stops the others with it.
#[test]
fn the_hand_gives_where_the_cloth_is_pressed_into_another_layer() {
    assert_eq!(step_max(0.0), GRAB_STEP_MAX_MM);
    assert_eq!(step_max(GRAB_YIELD_FROM_MM), GRAB_STEP_MAX_MM);
    let half = step_max(GRAB_YIELD_FROM_MM + 0.5 * GRAB_YIELD_MM);
    assert!((half - 0.5 * GRAB_STEP_MAX_MM).abs() < 1e-6);
    assert!(step_max(GRAB_YIELD_FROM_MM + GRAB_YIELD_MM) < 1e-6);
    assert_eq!(step_max(5.0), 0.0);
    let (indices, near, list) = two_layers();
    let mut spares = [Vec4::ZERO; 6];
    let pressing = |spares: &[Vec4]| -> [f32; 2] {
        pulled(
            Some(&Pressing {
                spares,
                near: &near,
                indices: &indices,
            }),
            &list,
        )
    };
    assert_eq!(pulled(None, &list), [GRAB_STEP_MAX_MM; 2]);
    assert_eq!(pressing(&spares), [GRAB_STEP_MAX_MM; 2]);
    spares[1] = Vec4::new(0.0, 3.0, 0.0, 0.0);
    assert_eq!(pressing(&spares), [0.0; 2], "one pressed, the hand gives");
    assert_eq!(pulled(None, &list), [GRAB_STEP_MAX_MM; 2], "no contact");
    // Halfway: half the step for both, whatever their weights.
    spares[1] = Vec4::new(0.0, 0.0, GRAB_YIELD_FROM_MM + 0.5 * GRAB_YIELD_MM, 7.0);
    for far in pressing(&spares) {
        assert!((far - 0.5 * GRAB_STEP_MAX_MM).abs() < 1e-6, "{far}");
    }
}

/// The hand gives for the cloth within its reach too: a vertex it does not hold, pressed, in
/// a triangle that a vertex it holds has in its row of the contact. That is the fold beside
/// the hand that a hard pull throws through a layer (`docs/plans/autocollisione-note.md`,
/// "The hand"). Cloth pressed anywhere else stops nothing.
#[test]
fn the_hand_gives_for_the_cloth_within_its_reach() {
    let (indices, mut near, list) = two_layers();
    let mut spares = [Vec4::ZERO; 6];
    // A corner of the other layer is pressed; no row of the hand has it yet.
    spares[4] = Vec4::new(0.0, -1.2, 0.0, 0.0);
    let felt_now = |near: &[u32], spares: &[Vec4]| {
        let pressing = Pressing {
            spares,
            near,
            indices: &indices,
        };
        (felt(&pressing, &list), pulled(Some(&pressing), &list))
    };
    assert_eq!(felt_now(&near, &spares), (0.0, [GRAB_STEP_MAX_MM; 2]));
    // In the row of a vertex that is not held: still nothing.
    near[2 * TOUCH_SLOTS] = 1;
    assert_eq!(felt_now(&near, &spares).0, 0.0);
    // In the row of one that is held, from either side.
    for side in [0, TOUCH_BACK] {
        near[TOUCH_SLOTS] = 1 | side;
        let (most, far) = felt_now(&near, &spares);
        assert!((most - 1.2).abs() < 1e-6, "{most}");
        assert_eq!(far, [0.0; 2], "the hand goes on into a pressed fold");
    }
    // A row ends at its first empty slot.
    near[TOUCH_SLOTS] = TOUCH_NONE;
    near[TOUCH_SLOTS + 1] = 1;
    assert_eq!(felt_now(&near, &spares).0, 0.0);
    // Rows, triangles and corners that are not there say nothing and break nothing.
    near[TOUCH_SLOTS] = 77;
    near[TOUCH_SLOTS + 1] = TOUCH_NONE;
    assert_eq!(felt_now(&near, &spares).0, 0.0);
    assert_eq!(felt_now(&near[..TOUCH_SLOTS + 3], &spares).0, 0.0);
    near[TOUCH_SLOTS] = 1;
    assert_eq!(felt_now(&near, &spares[..4]).0, 0.0);
    // A vertex past the garment has no row, whatever lies there.
    let astray = [GrabVertex::new(6, 1.0)];
    let mut longer = near.clone();
    longer.resize(7 * TOUCH_SLOTS, TOUCH_NONE);
    longer[6 * TOUCH_SLOTS] = 1;
    let pressing = Pressing {
        spares: &spares,
        near: &longer,
        indices: &indices,
    };
    assert_eq!(felt(&pressing, &astray), 0.0);
}

proptest! {
    /// Whatever the contact left and whatever its rows hold: what the hand feels is no less
    /// than the repair of any vertex it holds and no more than the largest of the garment,
    /// a larger repair never makes it feel less, and no vertex is pulled by more than
    /// [`step_max`] of it.
    #[test]
    fn what_the_hand_feels_bounds_its_pull(
        spares in prop::collection::vec(0.0_f32..0.4, 12),
        rows in prop::collection::vec(prop::option::weighted(0.4, 0_u32..6), 12 * TOUCH_SLOTS),
        // A vertex is in the list once.
        held in prop::collection::btree_map(0_u32..12, 0.05_f32..1.0, 1..6),
        raised in 0_usize..12,
        target in (-50.0_f32..50.0, -50.0_f32..50.0, -50.0_f32..50.0),
    ) {
        // Four triangles of twelve vertices.
        let indices: Vec<u32> = (0..12).collect();
        let near: Vec<u32> = rows.iter().map(|slot| slot.unwrap_or(TOUCH_NONE)).collect();
        let list: Vec<GrabVertex> = held.iter().map(|(&v, &w)| GrabVertex::new(v, w)).collect();
        let mut spares: Vec<Vec4> = spares.iter().map(|&s| Vec4::new(0.0, s, 0.0, 0.0)).collect();
        let most = {
            let pressing = Pressing { spares: &spares, near: &near, indices: &indices };
            let most = felt(&pressing, &list);
            for entry in &list {
                prop_assert!(most >= spares[entry.index as usize].y);
            }
            prop_assert!(most <= spares.iter().map(|s| s.y).fold(0.0, f32::max));
            let mut pos = vec![Vec4::new(1.0, 2.0, 3.0, 1.0); 12];
            let mut disp = vec![Vec4::ZERO; 12];
            grab(&mut pos, &mut disp, Some(&pressing), &list, Vec3::from(target));
            for d in &disp {
                prop_assert!(d.truncate().length() <= step_max(most) + 1e-6);
            }
            most
        };
        spares[raised].y += 0.3;
        let pressing = Pressing { spares: &spares, near: &near, indices: &indices };
        prop_assert!(felt(&pressing, &list) >= most);
    }
}
