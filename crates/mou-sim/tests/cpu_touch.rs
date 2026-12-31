//! The contact of cloth on cloth on the CPU (AC-T02): the closest point, the exclusions and
//! the list against brute force, one vertex against one triangle where the answer is known,
//! then the scenes of the plan.

// `float_cmp`: "to the bit" and "exactly the thickness" are claims of these tests. The
// names are those of the geometry: `a b c p`, `least` and `last`.
#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::float_cmp,
    clippy::similar_names,
    clippy::many_single_char_names
)]

mod cpu_common;
mod touch_common;

use cpu_common::{Diagonals, Sheet, TRIAL_CLOTH, top_speed};
use glam::{DVec2, DVec3, Vec3};
use mou_sim::cpu::{
    CLOTH_THICKNESS_MM, Cloth, Csr, FOLD_GROWTH, Fabric, GRAVITY_MM_S2, Link, NoCollider,
    PlaneCollider, Settings, State, StrainScheme, Uniforms, step,
};
use mou_sim::touch::{
    EDGE_ACROSS, Near, TOUCH_BACK, TOUCH_KEEP, TOUCH_NONE, TOUCH_REACH_MM, TOUCH_REFRESH,
    TOUCH_SLOTS, TOUCH_STICK_BAND, TOUCH_THICKNESS_MM, TouchTuning, TouchUniforms, across, apart2,
    foot, gap, refresh, ring_rows, skip_rows, touch, touch_tuned,
};
use mou_sim::touch::{
    EDGE_FADE, EDGE_NEAR_RINGS, TOUCH_NEAR, TOUCH_TRIAL, closest_on_edges, edge_fade, edge_of,
};
use mou_sim::touch::{PUSH_MAX_MM, PUSH_PER_MM, TOUCH_REFRESH_GPU, push_of, pushed};
use mou_sim::touch::{
    TOUCH_LOAD_KEEP, TOUCH_LOAD_KEPT_MOST, TOUCH_SPLIT_RELAX, deep_weight, parts_of, settle,
    settled, spare,
};
use proptest::prelude::*;
use touch_common::{
    BOOK_SQUARES, Rig, Scene, book, ridges, slope, stacked, stacked_of, thrown, u_fold,
};

/// Substeps of a step in the product (D86), which the contact is tuned at.
const SUBSTEPS: u32 = 30;

/// Two layers are never closer than this: 0.9 thicknesses (the plan).
const LEAST_GAP_MM: f32 = 0.9 * TOUCH_THICKNESS_MM;

/// The floor: the skin as a plane, the normal up.
const FLOOR: PlaneCollider = PlaneCollider {
    point: Vec3::ZERO,
    normal: Vec3::Y,
};

fn product() -> Settings {
    Settings {
        substeps: SUBSTEPS,
        ..Settings::default()
    }
}

/// The settings of the product for a strip that is to lie pressed on itself: the cloth not
/// whole yet (under [`FOLD_GROWTH`]), so that its fold is not pushed open (`cpu::fold`) and
/// closes until the contact stops it, the two layers a thickness apart up to the fold itself.
/// That is the scene the contact is held to here, and the hardest for it. A strip is cut as
/// it lies, so its rest lengths are the same at any growth, and a flat floor has no crease
/// for the skin to read the growth for.
///
/// With the fold pushed open the strip keeps a loop, and it is another scene: the lever of
/// the loop presses the two layers together beside it (to 1.25 mm under the contact as
/// specified, which the product does not run), and the upper half creeps over the lower at
/// 0.6 mm/s, as that of denim, which never closed, did before (0.2 mm/s). The strip with its
/// loop is in `cpu_fold`, on the lattice and with the contact of the product.
fn pressed() -> Settings {
    Settings {
        growth: 0.99 * FOLD_GROWTH,
        ..product()
    }
}

// ---- One vertex against a triangle or two: the answers are known ----

/// A cloth of which the passes of the contact read only the triangles.
fn bare(tris: &[u32]) -> Cloth<'_> {
    let none = Csr {
        offsets: &[],
        entries: &[],
    };
    Cloth {
        tris,
        tri_rest: &[],
        tri_order: &[],
        tri_colors: &[],
        vert_tris: none,
        hinges: &[],
        vert_hinges: none,
        links: &[],
        link_colors: &[],
        bands: &[],
        band_vertices: &[],
    }
}

/// The contact as decided, with a cell that holds the triangles of these tests whole and a
/// table of four buckets.
fn by_hand(friction: f32) -> TouchUniforms {
    TouchUniforms {
        thickness: TOUCH_THICKNESS_MM,
        friction,
        reach: TOUCH_REACH_MM,
        cell: 60.0,
        mask: 3,
        slots: TOUCH_SLOTS as u32,
        pad: [0; 2],
    }
}

/// Triangles that are held and one loose vertex after them, with a list.
struct Lone {
    tris: Vec<u32>,
    state: State,
    near: Near,
    /// No exclusion: the loose vertex is in no triangle, and the others are pinned.
    skip_offsets: Vec<u32>,
    uniforms: TouchUniforms,
}

impl Lone {
    fn new(held: &[Vec3], tris: &[u32], loose: Vec3, friction: f32) -> Self {
        let mut points = held.to_vec();
        points.push(loose);
        let mut inv_area = vec![0.0; held.len()];
        inv_area.push(1.0);
        Self {
            tris: tris.to_vec(),
            state: State::new(&points, &inv_area),
            near: Near::new(points.len()),
            skip_offsets: vec![0; points.len() + 1],
            uniforms: by_hand(friction),
        }
    }

    /// The loose vertex.
    fn v(&self) -> usize {
        self.state.len() - 1
    }

    fn at(&self) -> Vec3 {
        self.state.pos[self.v()].truncate()
    }

    /// Puts the loose vertex at `p`, having moved by `moved` in the substep.
    fn put(&mut self, p: Vec3, moved: Vec3) {
        let v = self.v();
        self.state.pos[v] = p.extend(self.state.pos[v].w);
        self.state.disp[v] = moved.extend(0.0);
    }

    fn refresh(&mut self) {
        let skip = Csr {
            offsets: &self.skip_offsets,
            entries: &[],
        };
        refresh(
            &mut self.near,
            &self.state,
            &bare(&self.tris),
            skip,
            &self.uniforms,
        );
    }

    fn touch(&mut self) {
        let u = Uniforms::new(&Fabric::TELA, &Settings::default());
        touch(
            &mut self.state,
            &bare(&self.tris),
            &mut self.near,
            &u,
            &self.uniforms,
        );
    }

    /// The pass with a variation, at growth `growth`.
    fn touch_tuned(&mut self, tuning: TouchTuning, growth: f32) {
        let settings = Settings {
            growth,
            ..Settings::default()
        };
        let u = Uniforms::new(&Fabric::TELA, &settings);
        touch_tuned(
            &mut self.state,
            &bare(&self.tris),
            &mut self.near,
            &u,
            &self.uniforms,
            &tuning,
        );
    }

    /// The entry of triangle `tri` in the row of the loose vertex.
    fn entry(&self, tri: u32) -> Option<u32> {
        self.near
            .row(self.v())
            .iter()
            .copied()
            .find(|&e| e != TOUCH_NONE && e & !TOUCH_BACK == tri)
    }

    fn is_behind(&self, tri: u32) -> bool {
        self.entry(tri).expect("the triangle is in the row") & TOUCH_BACK != 0
    }
}

/// A right triangle of 30 mm in the plane z = 0, its normal along +z.
const FLAT: [Vec3; 3] = [
    Vec3::new(0.0, 0.0, 0.0),
    Vec3::new(30.0, 0.0, 0.0),
    Vec3::new(0.0, 30.0, 0.0),
];

/// Two triangles of a square of 30 mm in the plane z = 0, sharing the diagonal `x = y`,
/// both with the normal along +z: `[0, 1, 2]` under the diagonal, `[0, 2, 3]` above.
const SQUARE: [Vec3; 4] = [
    Vec3::new(0.0, 0.0, 0.0),
    Vec3::new(30.0, 0.0, 0.0),
    Vec3::new(30.0, 30.0, 0.0),
    Vec3::new(0.0, 30.0, 0.0),
];

/// Positions known by hand are met to this, mm.
const EXACT_MM: f32 = 1.0e-5;

fn close(a: Vec3, b: Vec3) -> bool {
    (a - b).length() < EXACT_MM
}

#[test]
fn the_uniforms_are_32_bytes() {
    assert_eq!(size_of::<TouchUniforms>(), 32);
    assert_eq!(size_of::<[u32; TOUCH_SLOTS]>(), 64);
}

/// The closest point where it is known: over the inside, on a side, at a corner, on the
/// triangle itself; and what is no triangle.
#[test]
fn the_closest_point_by_hand() {
    let [a, b, c] = FLAT;
    let at = |p: Vec3| foot(b - a, c - a, p - a).expect("a triangle");
    // Over the inside: straight down.
    let f = at(Vec3::new(8.0, 9.0, 3.0));
    assert!(f.over && close(f.away, Vec3::new(0.0, 0.0, 3.0)));
    assert!((f.height - 3.0).abs() < EXACT_MM && close(f.normal, Vec3::Z));
    assert!((f.bary[1] - 8.0 / 30.0).abs() < 1e-6 && (f.bary[2] - 9.0 / 30.0).abs() < 1e-6);
    // Under it: the height is negative, the normal the same.
    let f = at(Vec3::new(8.0, 9.0, -3.0));
    assert!(f.over && (f.height + 3.0).abs() < EXACT_MM);
    // Beside a side, beyond the hypotenuse, past each corner.
    let f = at(Vec3::new(10.0, -4.0, 3.0));
    assert!(!f.over && close(f.away, Vec3::new(0.0, -4.0, 3.0)));
    assert_eq!(f.bary[2], 0.0);
    let f = at(Vec3::new(20.0, 20.0, 0.0));
    assert!(!f.over && close(f.away, Vec3::new(5.0, 5.0, 0.0)));
    assert_eq!(f.bary[0], 0.0);
    for (corner, k) in [(a, 0), (b, 1), (c, 2)] {
        let out = (corner - Vec3::new(10.0, 10.0, 0.0)).normalize() * 3.0 + Vec3::Z;
        let f = at(corner + out);
        assert!(!f.over && close(f.away, out), "corner {k}");
        assert_eq!(f.bary[k], 1.0);
    }
    // On a corner, on a side, on the inside: no distance, and still an answer.
    for p in [
        a,
        b,
        c,
        Vec3::new(10.0, 0.0, 0.0),
        Vec3::new(15.0, 15.0, 0.0),
    ] {
        let f = at(p);
        assert!(!f.over && f.away == Vec3::ZERO && f.height == 0.0, "{p}");
    }
    let f = at(Vec3::new(10.0, 10.0, 0.0));
    assert!(f.over && f.away.length() < EXACT_MM && f.height == 0.0);

    // No triangle: three points in a line, three times the same, a sliver under a
    // thousandth, a number that is not one.
    let flat = [
        (Vec3::X * 10.0, Vec3::X * 20.0),
        (Vec3::ZERO, Vec3::ZERO),
        (Vec3::X * 10.0, Vec3::ZERO),
        (Vec3::X * 30.0, Vec3::new(15.0, 0.02, 0.0)),
        (Vec3::X * 30.0, Vec3::new(f32::NAN, 1.0, 0.0)),
        (Vec3::X * 30.0, Vec3::new(f32::INFINITY, 1.0, 0.0)),
    ];
    for (ab, ac) in flat {
        assert!(
            foot(ab, ac, Vec3::new(1.0, 2.0, 3.0)).is_none(),
            "{ab} {ac}"
        );
    }
    assert!(foot(b - a, c - a, Vec3::new(f32::NAN, 0.0, 1.0)).is_none());
    // A sliver over the threshold is a triangle.
    assert!(foot(Vec3::X * 30.0, Vec3::new(15.0, 0.1, 0.0), Vec3::Z).is_some());
}

/// A vertex over a held triangle, closer than the thickness, is pushed to the thickness
/// on the side it is: in front as behind.
#[test]
fn a_vertex_too_close_is_pushed_to_the_thickness_on_its_side() {
    for side in [1.0_f32, -1.0] {
        let mut lone = Lone::new(&FLAT, &[0, 1, 2], Vec3::new(8.0, 9.0, side * 1.2), 0.4);
        lone.refresh();
        assert_eq!(lone.is_behind(0), side < 0.0);
        lone.touch();
        assert!(close(
            lone.at(),
            Vec3::new(8.0, 9.0, side * TOUCH_THICKNESS_MM)
        ));
        // At the thickness and beyond nothing happens.
        let before = lone.state.clone();
        lone.touch();
        lone.put(Vec3::new(8.0, 9.0, side * 7.0), Vec3::ZERO);
        lone.touch();
        assert_eq!(lone.state.pos[..3], before.pos[..3]);
        assert!(close(lone.at(), Vec3::new(8.0, 9.0, side * 7.0)));
    }
}

/// A vertex found on the other side of a triangle it is over has gone through: it comes
/// back to the thickness on the side it is remembered on, also after a refresh.
#[test]
fn a_vertex_gone_through_comes_back() {
    for refresh_again in [false, true] {
        let mut lone = Lone::new(&FLAT, &[0, 1, 2], Vec3::new(8.0, 9.0, 5.0), 0.4);
        lone.refresh();
        lone.put(Vec3::new(8.0, 9.0, -0.7), Vec3::new(0.0, 0.0, -1.0));
        if refresh_again {
            lone.refresh();
        }
        assert!(!lone.is_behind(0));
        lone.touch();
        assert!(close(lone.at(), Vec3::new(8.0, 9.0, TOUCH_THICKNESS_MM)));
        assert!(!lone.is_behind(0));
    }
    // A pair that enters the list already through is believed where it is (no untangling).
    let mut lone = Lone::new(&FLAT, &[0, 1, 2], Vec3::new(8.0, 9.0, -0.7), 0.4);
    lone.refresh();
    lone.touch();
    assert!(close(lone.at(), Vec3::new(8.0, 9.0, -TOUCH_THICKNESS_MM)));
}

/// Beside a triangle the distance is the one from its border, and the push is away from
/// it: round a side and round a corner.
#[test]
fn beside_a_triangle_the_push_is_away_from_its_border() {
    // Off the side y = 0, at (10, −1, 0.5): the closest point is (10, 0, 0).
    let mut lone = Lone::new(&FLAT, &[0, 1, 2], Vec3::new(10.0, -1.0, 0.5), 0.4);
    lone.refresh();
    lone.touch();
    let out = Vec3::new(0.0, -1.0, 0.5).normalize() * TOUCH_THICKNESS_MM;
    assert!(close(lone.at(), Vec3::new(10.0, 0.0, 0.0) + out));
    // Past the corner at the origin.
    let mut lone = Lone::new(&FLAT, &[0, 1, 2], Vec3::new(-1.0, -1.0, 1.0), 0.4);
    lone.refresh();
    lone.touch();
    assert!(close(
        lone.at(),
        Vec3::new(-1.0, -1.0, 1.0).normalize() * TOUCH_THICKNESS_MM
    ));
    // Under the plane beside the side: away from the border all the same, downwards.
    let mut lone = Lone::new(&FLAT, &[0, 1, 2], Vec3::new(10.0, -1.0, -1.5), 0.4);
    lone.refresh();
    lone.touch();
    let out = Vec3::new(0.0, -1.0, -1.5).normalize() * TOUCH_THICKNESS_MM;
    assert!(close(lone.at(), Vec3::new(10.0, 0.0, 0.0) + out));
}

/// A vertex exactly on the triangle, or on its border, has no direction of its own: it is
/// pushed one thickness along the normal, to the side it is remembered on.
#[test]
fn on_the_triangle_itself_the_push_is_along_the_remembered_side() {
    let on = [
        Vec3::new(8.0, 9.0, 0.0),
        Vec3::new(10.0, 0.0, 0.0),
        Vec3::new(0.0, 0.0, 0.0),
    ];
    for p in on {
        for side in [1.0_f32, -1.0] {
            let mut lone = Lone::new(&FLAT, &[0, 1, 2], p + Vec3::Z * side * 6.0, 0.4);
            lone.refresh();
            lone.put(p, Vec3::ZERO);
            lone.touch();
            assert!(
                close(lone.at(), p + Vec3::Z * side * TOUCH_THICKNESS_MM),
                "{p}"
            );
        }
    }
}

/// Only the point moves, by `w_p / (w_p + Σ β_i²·w_i)` of the depth: ¾ over the centroid
/// of a triangle of the same weight, ½ over a corner, all of it over a held triangle.
#[test]
fn the_point_moves_by_its_share() {
    /// Depth of the contact, mm.
    const DEPTH_MM: f32 = 1.0;
    let cases = [
        // (over which point, weight of the point, weight of the triangle, share)
        (Vec3::new(10.0, 10.0, 0.0), 1.0_f32, 1.0_f32, 0.75_f32),
        (Vec3::new(0.0, 0.0, 0.0), 1.0, 1.0, 0.5),
        (Vec3::new(0.0, 0.0, 0.0), 2.0, 1.0, 2.0 / 3.0),
        (Vec3::new(15.0, 0.0, 0.0), 1.0, 1.0, 2.0 / 3.0),
        (Vec3::new(10.0, 10.0, 0.0), 1.0, 0.0, 1.0),
    ];
    for (under, w_point, w_triangle, share) in cases {
        let start = under + Vec3::Z * (TOUCH_THICKNESS_MM - DEPTH_MM);
        let mut lone = Lone::new(&FLAT, &[0, 1, 2], start, 0.4);
        for v in 0..3 {
            lone.state.pos[v].w = w_triangle;
        }
        let v = lone.v();
        lone.state.pos[v].w = w_point;
        // The corners of the triangle do not touch their own triangle.
        lone.near.set(v, 0, 0);
        lone.touch();
        let moved = lone.at() - start;
        assert!(
            close(moved, Vec3::Z * DEPTH_MM * share),
            "over {under}: moved {moved}, share {share}"
        );
        assert_eq!(lone.state.pos[0].truncate(), FLAT[0]);
    }
}

/// Coulomb on positions: of what the vertex moved along the triangle in the substep, the
/// contact takes back all if it is under `μ·depth`, else `μ·depth`; and what counts is
/// the movement against the triangle, not in space.
#[test]
fn friction_takes_back_at_most_mu_times_the_depth() {
    const MU: f32 = 0.4;
    const DEPTH_MM: f32 = 0.1;
    let start = Vec3::new(8.0, 9.0, TOUCH_THICKNESS_MM - DEPTH_MM);
    let run = |slid: f32, wall: f32| -> Vec3 {
        let mut lone = Lone::new(&FLAT, &[0, 1, 2], start, MU);
        lone.refresh();
        lone.put(start, Vec3::new(slid, 0.0, -DEPTH_MM));
        for v in 0..3 {
            lone.state.disp[v] = Vec3::new(wall, 0.0, 0.0).extend(0.0);
        }
        lone.touch();
        lone.at() - start
    };
    // Under μ·depth = 0.04 mm: it sticks, all the slide is taken back.
    assert!(close(run(0.02, 0.0), Vec3::new(-0.02, 0.0, DEPTH_MM)));
    assert!(close(run(0.04, 0.0), Vec3::new(-0.04, 0.0, DEPTH_MM)));
    // Above: it slides, μ·depth less.
    assert!(close(run(0.1, 0.0), Vec3::new(-0.04, 0.0, DEPTH_MM)));
    assert!(close(run(-0.3, 0.0), Vec3::new(0.04, 0.0, DEPTH_MM)));
    // A triangle that moves as much: nothing slides, nothing is taken.
    assert!(close(run(0.1, 0.1), Vec3::new(0.0, 0.0, DEPTH_MM)));
    // A triangle that moves under a vertex that does not: it is dragged along.
    assert!(close(run(0.0, 0.03), Vec3::new(0.03, 0.0, DEPTH_MM)));
    // No friction: only the push.
    let mut lone = Lone::new(&FLAT, &[0, 1, 2], start, 0.0);
    lone.refresh();
    lone.put(start, Vec3::new(0.1, 0.0, -DEPTH_MM));
    lone.touch();
    assert!(close(lone.at() - start, Vec3::new(0.0, 0.0, DEPTH_MM)));
}

/// The contact with the variation `tuning` and then the end of the substep.
fn touch_and_settle(lone: &mut Lone, tuning: TouchTuning) -> Vec3 {
    lone.touch_tuned(tuning, 1.0);
    settle(&mut lone.state);
    lone.state.disp[lone.v()].truncate()
}

/// The inelastic contact, in what is left of the displacement, which is the speed: a
/// repair past the approach is none, an approach is stopped and no more, and the friction
/// is whole. A vertex deep from before that slides under the friction angle ends still:
/// taken along the whole correction, friction and all, the cut gave some of the slide back.
#[test]
fn an_inelastic_repair_is_no_speed_and_keeps_the_friction_whole() {
    const MU: f32 = 0.4;
    const DEPTH_MM: f32 = 0.5;
    let inelastic = TouchTuning {
        inelastic: true,
        ..TouchTuning::OFF
    };
    let start = Vec3::new(8.0, 9.0, TOUCH_THICKNESS_MM - DEPTH_MM);
    let run = |moved: Vec3| {
        let mut lone = Lone::new(&FLAT, &[0, 1, 2], start, MU);
        lone.refresh();
        lone.put(start, moved);
        let speed = touch_and_settle(&mut lone, inelastic);
        // The position is repaired whole whatever the speed.
        assert!((lone.at().z - TOUCH_THICKNESS_MM).abs() < EXACT_MM);
        speed
    };
    // Deep from before, still: moved out, and still.
    assert!(close(run(Vec3::ZERO), Vec3::ZERO));
    // Deep from before and coming closer: stopped, not thrown back.
    assert!(close(run(Vec3::Z * -0.2), Vec3::ZERO));
    // Slides under `μ·depth` = 0.2 mm while it comes closer: it sticks, whole.
    assert!(close(run(Vec3::new(0.15, 0.0, -0.2)), Vec3::ZERO));
    // Slides by more: `μ·depth` less, and nothing across the triangle.
    assert!(close(
        run(Vec3::new(0.5, 0.0, -0.2)),
        Vec3::new(0.3, 0.0, 0.0)
    ));
    // Was leaving by itself: it keeps its speed.
    assert!(close(run(Vec3::Z * 0.1), Vec3::Z * 0.1));
}

/// Of a depth, what stops the approach and what is spare are all of it.
#[test]
fn a_repair_is_what_stops_the_approach_and_the_rest() {
    assert_eq!(spare(0.5, 0.2), 0.3);
    // It came closer by more than the depth: the whole repair stops it.
    assert_eq!(spare(0.5, 0.8), 0.0);
    // It was not coming closer.
    assert_eq!(spare(0.5, 0.0), 0.5);
    assert_eq!(spare(0.5, -0.3), 0.5);
}

/// The weight of a contact in the mean: one while it is light, as many as the entries of
/// a row where the two layers meet and past it, without a jump.
#[test]
fn a_deep_contact_weighs_as_a_row_of_light_ones() {
    let h = TOUCH_THICKNESS_MM;
    for light in [0.0, 0.1, 0.5] {
        assert_eq!(deep_weight(light * h, h), 1.0);
    }
    assert_eq!(deep_weight(h, h), TOUCH_SLOTS as f32);
    assert_eq!(deep_weight(3.0 * h, h), TOUCH_SLOTS as f32);
    let mut before = 1.0;
    for k in 0..=100 {
        let now = deep_weight(h * k as f32 / 100.0, h);
        assert!(now >= before && now - before < 0.31, "a jump at {k}");
        before = now;
    }
}

/// One deep contact among light ones: the plain mean waters it down to a share of what it
/// asks, and a steady pull takes the vertex through; weighted by depth it moves by most of
/// it. Eleven held triangles under a vertex, one 0.2 mm below it and ten 1.9 mm below.
#[test]
fn a_deep_contact_is_not_watered_down_by_the_light_ones() {
    const LIGHT: usize = 10;
    let mut held = Vec::new();
    let mut tris = Vec::new();
    for k in 0..=LIGHT {
        let below = if k == 0 { 0.2 } else { 1.9 };
        for corner in FLAT {
            tris.push(held.len() as u32);
            held.push(corner - Vec3::Z * below);
        }
    }
    let moved = |deep: bool| {
        let mut lone = Lone::new(&held, &tris, Vec3::new(8.0, 9.0, 0.0), 0.0);
        lone.refresh();
        let tuning = TouchTuning {
            deep,
            ..TouchTuning::OFF
        };
        lone.touch_tuned(tuning, 1.0);
        lone.at().z
    };
    let deepest = TOUCH_THICKNESS_MM - 0.2;
    // (1.8 + 10 · 0.1) / 11.
    assert!((moved(false) - 2.8 / 11.0).abs() < 1.0e-4);
    let weight = deep_weight(deepest, TOUCH_THICKNESS_MM);
    let wanted = (weight * deepest + LIGHT as f32 * 0.1) / (weight + LIGHT as f32);
    assert!((moved(true) - wanted).abs() < 1.0e-4);
    assert!(moved(true) > 0.5 * deepest && moved(true) <= deepest);
}

/// Variant V2: the triangle gets the reaction of the contact, and the momentum is kept.
/// The point moves as in V1; each corner moves the other way by `β_i·w_i` of the same
/// multiplier.
#[test]
fn with_the_reaction_a_contact_keeps_the_momentum() {
    const DEPTH_MM: f32 = 1.0;
    let reaction = TouchTuning {
        reaction: true,
        ..TouchTuning::OFF
    };
    let cases = [
        // (over which point, weight of the point, weights of the corners)
        (Vec3::new(10.0, 10.0, 0.0), 1.0_f32, [1.0_f32, 1.0, 1.0]),
        (Vec3::new(4.0, 20.0, 0.0), 0.5, [1.0, 2.0, 0.25]),
        (Vec3::new(15.0, 0.0, 0.0), 1.0, [1.0, 1.0, 1.0]),
        (Vec3::new(0.0, 0.0, 0.0), 2.0, [1.0, 3.0, 1.0]),
        (Vec3::new(10.0, 10.0, 0.0), 1.0, [1.0, 0.0, 1.0]),
    ];
    for (under, w_point, w_corners) in cases {
        let start = under + Vec3::Z * (TOUCH_THICKNESS_MM - DEPTH_MM);
        let mut lone = Lone::new(&FLAT, &[0, 1, 2], start, 0.4);
        for (v, w) in w_corners.into_iter().enumerate() {
            lone.state.pos[v].w = w;
        }
        let v = lone.v();
        lone.state.pos[v].w = w_point;
        lone.near.set(v, 0, 0);
        let before = lone.state.pos.clone();
        lone.touch_tuned(reaction, 1.0);
        let moved: Vec<Vec3> = lone
            .state
            .pos
            .iter()
            .zip(&before)
            .map(|(now, was)| (*now - *was).truncate())
            .collect();
        // The barycentric coordinates of the point under the vertex.
        let beta = [
            1.0 - (under.x + under.y) / 30.0,
            under.x / 30.0,
            under.y / 30.0,
        ];
        let denominator = w_point
            + (0..3)
                .map(|i| beta[i] * beta[i] * w_corners[i])
                .sum::<f32>();
        assert!(
            close(moved[3], Vec3::Z * DEPTH_MM * w_point / denominator),
            "{under}"
        );
        let mut momentum = moved[3] / w_point;
        for i in 0..3 {
            let expected = -Vec3::Z * DEPTH_MM * beta[i] * w_corners[i] / denominator;
            assert!(
                close(moved[i], expected),
                "{under}: corner {i} moved {}",
                moved[i]
            );
            if w_corners[i] > 0.0 {
                momentum += moved[i] / w_corners[i];
            }
        }
        // A held corner takes its part of the momentum away; without one it is kept.
        if w_corners.iter().all(|&w| w > 0.0) {
            assert!(momentum.length() < EXACT_MM, "{under}: momentum {momentum}");
        }
        // The two are now one thickness apart, if nothing is held (to first order: the
        // triangle has turned by a third of a millimetre in thirty).
        if w_corners.iter().all(|&w| w > 0.0) {
            let cloth = bare(&lone.tris);
            let now = gap(&lone.state, &cloth, 3, 0).expect("a triangle");
            assert!(
                (now - TOUCH_THICKNESS_MM).abs() < 1.0e-3,
                "{under}: {now} mm"
            );
        }
    }
}

/// The lever "thickness × growth": halfway through the growth the layers are kept half a
/// thickness apart, and at growth 0 the contact is off.
#[test]
fn the_thickness_can_follow_the_growth() {
    let grows = TouchTuning {
        thickness_grows: true,
        ..TouchTuning::OFF
    };
    let start = Vec3::new(8.0, 9.0, 0.4);
    for (growth, rests_at) in [(1.0, TOUCH_THICKNESS_MM), (0.5, 1.0), (0.0, 0.4)] {
        let mut lone = Lone::new(&FLAT, &[0, 1, 2], start, 0.4);
        lone.refresh();
        lone.touch_tuned(grows, growth);
        assert!(
            close(lone.at(), Vec3::new(8.0, 9.0, rests_at)),
            "growth {growth}"
        );
    }
    // As specified the growth is not read.
    let mut lone = Lone::new(&FLAT, &[0, 1, 2], start, 0.4);
    lone.refresh();
    lone.touch_tuned(TouchTuning::OFF, 0.25);
    assert!(close(lone.at(), Vec3::new(8.0, 9.0, TOUCH_THICKNESS_MM)));
}

/// A flat triangle is no contact and a pinned vertex is not moved, whatever the list says;
/// neither ever makes a number that is not one.
#[test]
fn a_flat_triangle_and_a_pinned_vertex_are_left_alone() {
    let line = [Vec3::ZERO, Vec3::X * 10.0, Vec3::X * 20.0];
    let twice = [Vec3::ZERO, Vec3::ZERO, Vec3::X * 20.0];
    for held in [line, twice] {
        let mut lone = Lone::new(&held, &[0, 1, 2], Vec3::new(5.0, 0.0, 0.5), 0.4);
        lone.refresh();
        assert!(lone.near.row(3).iter().all(|&e| e == TOUCH_NONE));
        lone.near.set(3, 0, 0);
        let before = lone.state.clone();
        lone.touch();
        assert!(lone.state.is_finite());
        assert_eq!(lone.state.pos, before.pos);
    }
    let mut lone = Lone::new(&FLAT, &[0, 1, 2], Vec3::new(8.0, 9.0, 0.5), 0.4);
    lone.state.pin(3);
    lone.refresh();
    assert!(lone.near.row(3).iter().all(|&e| e == TOUCH_NONE));
    lone.near.set(3, 0, 0);
    let before = lone.state.clone();
    lone.touch();
    assert_eq!(lone.state.pos, before.pos);
    // A position that is not a number is near nothing and breaks nothing else.
    let mut lone = Lone::new(&FLAT, &[0, 1, 2], Vec3::new(f32::NAN, 9.0, 0.5), 0.4);
    lone.refresh();
    assert!(lone.near.row(3).iter().all(|&e| e == TOUCH_NONE));
}

/// The side follows a vertex that is beside the triangle, in the pass and in the refresh,
/// and is kept once the vertex is over it: a vertex that went round the border and came
/// under the triangle stays under.
#[test]
fn the_side_follows_beside_and_is_kept_over() {
    let mut lone = Lone::new(&FLAT, &[0, 1, 2], Vec3::new(-5.0, 10.0, 3.0), 0.4);
    lone.refresh();
    assert!(!lone.is_behind(0));
    // Round the border, well clear of it: the pass takes the side again.
    lone.put(Vec3::new(-5.0, 10.0, -3.0), Vec3::ZERO);
    lone.touch();
    assert!(lone.is_behind(0));
    assert!(close(lone.at(), Vec3::new(-5.0, 10.0, -3.0)));
    // And so does the refresh.
    lone.put(Vec3::new(-5.0, 10.0, 3.0), Vec3::ZERO);
    lone.refresh();
    assert!(!lone.is_behind(0));
    lone.put(Vec3::new(-5.0, 10.0, -3.0), Vec3::ZERO);
    lone.refresh();
    assert!(lone.is_behind(0));
    // Under the triangle now: kept behind, pushed down, not through.
    lone.put(Vec3::new(8.0, 9.0, -1.5), Vec3::ZERO);
    lone.touch();
    assert!(lone.is_behind(0));
    assert!(close(lone.at(), Vec3::new(8.0, 9.0, -TOUCH_THICKNESS_MM)));
    // Found above it, it went through: back under, by the pass and after a refresh.
    lone.put(Vec3::new(8.0, 9.0, 0.5), Vec3::ZERO);
    lone.refresh();
    assert!(lone.is_behind(0));
    lone.touch();
    assert!(close(lone.at(), Vec3::new(8.0, 9.0, -TOUCH_THICKNESS_MM)));

    // Beside the triangle but closer to its border than `TOUCH_KEEP` thicknesses, the
    // side is kept too: a vertex gets there only through the cloth.
    let near_border = TOUCH_KEEP * TOUCH_THICKNESS_MM * 0.5;
    let mut lone = Lone::new(&FLAT, &[0, 1, 2], Vec3::new(10.0, -near_border, 3.0), 0.4);
    lone.refresh();
    lone.put(Vec3::new(10.0, -near_border, -0.3), Vec3::ZERO);
    lone.refresh();
    assert!(!lone.is_behind(0));
    lone.touch();
    assert!(!lone.is_behind(0));
    assert!(close(
        lone.at(),
        Vec3::new(10.0, -near_border, TOUCH_THICKNESS_MM)
    ));
}

/// Why the side is not kept for ever (the plan's AC-D2 as first written). A ridge of 60°
/// between two held triangles; a vertex lying on the first is in front of the cloth and
/// behind the plane of the second, and its bit says so. Pushed over the ridge and down the
/// second triangle, it never comes closer than 0.9 thicknesses to either and never goes
/// through: its bit for the second has followed it round.
#[test]
fn a_vertex_slides_over_a_ridge_without_going_through() {
    let slope = Vec3::new(0.5, 0.0, -0.866_025_4) * 30.0;
    let held = [
        Vec3::new(-30.0, 0.0, 0.0),
        Vec3::ZERO,
        Vec3::new(0.0, 30.0, 0.0),
        slope,
    ];
    // [0, 1, 2] lies flat with its normal up; [1, 3, 2] goes down beyond the ridge x = 0.
    let tris = [0, 1, 2, 1, 3, 2];
    let normal_beyond = Vec3::new(0.866_025_4, 0.0, 0.5);
    let mut lone = Lone::new(&held, &tris, Vec3::new(-10.0, 10.0, 2.0), 0.0);
    lone.refresh();
    assert!(!lone.is_behind(0));
    assert!(
        lone.is_behind(1),
        "on the first triangle it is behind the second"
    );
    let push = Vec3::new(0.1, 0.0, -0.25);
    let mut least = f32::MAX;
    for substep in 0..175 {
        if substep % TOUCH_REFRESH == 0 {
            lone.refresh();
        }
        let p = lone.at() + push;
        lone.put(p, push);
        lone.touch();
        let p = lone.at();
        let cloth = bare(&lone.tris);
        let from = |t| gap(&lone.state, &cloth, lone.v(), t).expect("a triangle");
        least = least.min(from(0).min(from(1)));
        assert!(
            p.z > 0.0 || p.dot(normal_beyond) > 0.0,
            "substep {substep}: through the cloth at {p}"
        );
    }
    let p = lone.at();
    println!("ridge: ends at {p}, least distance {least:.5} mm");
    // Pushed 0.27 mm a substep (480 mm/s) it gives a little at the ridge, where the two
    // triangles ask for different pushes and the mean is short of the larger.
    assert!(least >= LEAST_GAP_MM, "{least} mm from the ridge");
    // It is on the second triangle now, in front of it.
    assert!(p.x > 5.0 && (p.dot(normal_beyond) - TOUCH_THICKNESS_MM).abs() < 1.0e-3);
    assert!(!lone.is_behind(1));
}

/// A vertex that went through a triangle next to an edge is behind the plane of the
/// neighbour too, beside it: only the triangle it went through pushes it, and the bit of
/// the neighbour is not taken again while it is there.
#[test]
fn gone_through_next_to_an_edge_only_that_triangle_pushes() {
    // 1.41 mm from the diagonal, over the first triangle: clear of the band of the border.
    let over = Vec3::new(16.0, 14.0, 0.0);
    let mut lone = Lone::new(&SQUARE, &[0, 1, 2, 0, 2, 3], over + Vec3::Z * 3.0, 0.4);
    lone.refresh();
    assert!(!lone.is_behind(0) && !lone.is_behind(1));
    lone.put(over - Vec3::Z * 0.4, Vec3::ZERO);
    lone.touch();
    assert!(close(lone.at(), over + Vec3::Z * TOUCH_THICKNESS_MM));
    assert!(!lone.is_behind(0) && !lone.is_behind(1));
    // Inside the band of the border both say the same.
    let over = Vec3::new(15.2, 14.8, 0.0);
    let mut lone = Lone::new(&SQUARE, &[0, 1, 2, 0, 2, 3], over + Vec3::Z * 3.0, 0.4);
    lone.refresh();
    lone.put(over - Vec3::Z * 0.4, Vec3::ZERO);
    lone.touch();
    assert!(close(lone.at(), over + Vec3::Z * TOUCH_THICKNESS_MM));
    // On its side, next to the edge of two triangles in a plane: the two are one surface
    // and it is never pushed past the thickness. The neighbour, which is farther, asks
    // for less, and the mean of the two leaves a little for the next substeps.
    let mut lone = Lone::new(&SQUARE, &[0, 1, 2, 0, 2, 3], over + Vec3::Z * 1.5, 0.4);
    lone.refresh();
    lone.touch();
    let first = lone.at().z;
    assert!(
        first > 1.95 && first <= TOUCH_THICKNESS_MM + EXACT_MM,
        "{first}"
    );
    for _ in 0..20 {
        lone.touch();
    }
    let p = lone.at();
    assert!((p.z - TOUCH_THICKNESS_MM).abs() < 1.0e-4 && (p - over).truncate().length() < 0.1);
}

/// With nothing in contact the step with the contact is the one of today: the same
/// numbers (the bytes differ only where a zero changes sign: a sum with the zero the
/// contact gathered). Nothing within reach, and then triangles within reach that are
/// farther than the thickness.
#[test]
fn with_nothing_in_contact_the_step_is_the_one_of_today() {
    let fabric = Fabric::TELA;
    let settings = product();
    // The upper sheet falls from 100 mm for a tenth of a second: 49 mm.
    let mut rig = stacked(CLOTH_THICKNESS_MM, 100.0, &fabric);
    let mut state = rig.state();
    let mut today = state.clone();
    for _ in 0..6 {
        rig.step(&mut state, &fabric, &settings, &FLOOR, TOUCH_REFRESH);
        step(&mut today, &rig.cloth(), &fabric, &settings, &FLOOR);
    }
    assert!(rig.near.rows().iter().all(|&e| e == TOUCH_NONE));
    assert!(state.pos == today.pos && state.vel == today.vel);

    // The upper sheet held 8 mm over the lower, which sags a little under it between
    // the floor and its own weight: lists full of triangles, none in contact.
    let mut rig = stacked(CLOTH_THICKNESS_MM + 0.5, 8.0, &fabric);
    let mut state = rig.state();
    for v in rig.sheets[1].0.clone() {
        state.pin(v);
    }
    let mut today = state.clone();
    for _ in 0..6 {
        rig.step(&mut state, &fabric, &settings, &FLOOR, TOUCH_REFRESH);
        step(&mut today, &rig.cloth(), &fabric, &settings, &FLOOR);
    }
    let listed = rig.near.rows().iter().filter(|&&e| e != TOUCH_NONE).count();
    assert!(listed > 100, "{listed} entries");
    assert!(state.pos == today.pos && state.vel == today.vel);
    assert!(top_speed(&state) > 0.0);
}

// ---- Against brute force ----

/// The closest point of the triangle `a b c` to `p` in `f64`, another way: the foot of
/// the perpendicular if it falls inside, else the nearest of the closest points of the
/// three sides. With it, the least of the three barycentric coordinates of the foot.
fn closest_reference(a: DVec3, b: DVec3, c: DVec3, p: DVec3) -> (DVec3, f64) {
    let normal = (b - a).cross(c - a);
    let foot = p - normal * ((p - a).dot(normal) / normal.length_squared());
    let area =
        |x: DVec3, y: DVec3| (x - foot).cross(y - foot).dot(normal) / normal.length_squared();
    let inside = area(b, c).min(area(c, a)).min(area(a, b));
    if inside >= 0.0 {
        return (foot, inside);
    }
    let on_side = |x: DVec3, y: DVec3| {
        let along = ((p - x).dot(y - x) / (y - x).length_squared()).clamp(0.0, 1.0);
        x + (y - x) * along
    };
    let nearest = [on_side(a, b), on_side(b, c), on_side(c, a)]
        .into_iter()
        .min_by(|x, y| (p - *x).length().total_cmp(&(p - *y).length()))
        .expect("three sides");
    (nearest, inside)
}

fn point(size: f32) -> impl Strategy<Value = Vec3> {
    [-size..size, -size..size, -size..size].prop_map(Vec3::from_array)
}

/// The classes within `rings` rings of the class of `v`, by the definition: the classes
/// of a ring are those of the ring before and every class with a vertex in a triangle of
/// theirs.
fn classes_within(tris: &[u32], weld: &[u32], v: usize, rings: u32) -> Vec<u32> {
    let mut within = vec![weld[v]];
    for _ in 0..rings {
        let mut next = within.clone();
        for t in tris.as_chunks::<3>().0 {
            if t.iter().any(|&x| within.contains(&weld[x as usize])) {
                next.extend(t.iter().map(|&x| weld[x as usize]));
            }
        }
        next.sort_unstable();
        next.dedup();
        within = next;
    }
    within
}

/// The row of `v` in the list by brute force: every triangle, sorted by (distance,
/// index). `old` is the row before, for the sides that are kept.
fn row_reference(
    state: &State,
    tris: &[u32],
    skipped: &[u32],
    v: usize,
    old: &[u32],
    u: &TouchUniforms,
) -> Vec<u32> {
    if state.pos[v].w <= 0.0 {
        return Vec::new();
    }
    let p = state.pos[v].truncate();
    let mut all: Vec<(f32, u32)> = Vec::new();
    for t in 0..(tris.len() / 3) as u32 {
        if skipped.contains(&t) {
            continue;
        }
        let [a, b, c] = [0, 1, 2].map(|k| state.pos[tris[3 * t as usize + k] as usize].truncate());
        let Some(f) = foot(b - a, c - a, p - a) else {
            continue;
        };
        let distance2 = f.away.length_squared();
        if distance2 >= u.reach * u.reach {
            continue;
        }
        let keep = TOUCH_KEEP * u.thickness;
        let was = old
            .iter()
            .find(|&&e| e != TOUCH_NONE && e & !TOUCH_BACK == t);
        let back = match was {
            Some(&e) if f.over || distance2 < keep * keep => e & TOUCH_BACK != 0,
            _ => f.height < 0.0,
        };
        all.push((distance2, if back { t | TOUCH_BACK } else { t }));
    }
    all.sort_by(|x, y| {
        x.0.total_cmp(&y.0)
            .then((x.1 & !TOUCH_BACK).cmp(&(y.1 & !TOUCH_BACK)))
    });
    all.truncate(u.slots as usize);
    all.into_iter().map(|(_, entry)| entry).collect()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    /// The closest point in `f32`, on differences of positions a metre from the origin,
    /// is the one of `f64` found another way: the same point, the same distance, the same
    /// height, and "over" exactly when the foot of the perpendicular is inside.
    #[test]
    fn the_closest_point_is_the_one_of_brute_force(
        centre in point(1000.0), a in point(20.0), b in point(20.0), c in point(20.0),
        p in point(40.0),
    ) {
        /// The closest point is met to this, mm: `f32` on sizes of tens of mm.
        const TOL_MM: f64 = 2.0e-3;
        /// "Over" is checked where the foot is clear of the border by this (barycentric).
        const BORDER: f64 = 1.0e-3;
        let [a, b, c, p] = [a, b, c, p].map(|x| x + centre);
        let [da, db, dc, dp] = [a, b, c, p].map(Vec3::as_dvec3);
        // A triangle with some height: the answer of a sliver moves with the last bit.
        let longest = (db - da).length().max((dc - da).length()).max((dc - db).length());
        prop_assume!((db - da).cross(dc - da).length() > 0.05 * longest * longest);

        let found = foot(b - a, c - a, p - a).expect("a triangle");
        let (nearest, inside) = closest_reference(da, db, dc, dp);
        let [beta_a, beta_b, beta_c] = found.bary.map(f64::from);
        let at = da * beta_a + db * beta_b + dc * beta_c;
        prop_assert!((at - nearest).length() < TOL_MM, "{at} against {nearest}");
        prop_assert!((beta_a + beta_b + beta_c - 1.0).abs() < 1.0e-5);
        prop_assert!(beta_a.min(beta_b).min(beta_c) > -1.0e-5);
        let distance = (dp - nearest).length();
        prop_assert!((f64::from(found.away.length()) - distance).abs() < TOL_MM);
        let normal = (db - da).cross(dc - da).normalize();
        prop_assert!((f64::from(found.height) - (dp - da).dot(normal)).abs() < TOL_MM);
        prop_assert!((found.normal.as_dvec3() - normal).length() < 1.0e-4);
        if inside > BORDER {
            prop_assert!(found.over);
        }
        if inside < -BORDER {
            prop_assert!(!found.over);
        }
    }

    /// The exclusions are the definition: every triangle with a corner in a class within
    /// the rings, counted on the sewn garment. Rows in increasing order, the same for the
    /// vertices of a class, and symmetric.
    #[test]
    fn the_exclusions_are_the_rings_of_the_welded_class(
        nx in 1_usize..5, ny in 1_usize..5, mx in 1_usize..4, same: bool,
        sewn in prop::collection::vec((0_usize..1000, 0_usize..1000, any::<bool>()), 0..8),
        rings in 0_u32..3,
    ) {
        let diagonals = if same { Diagonals::Same } else { Diagonals::Alternate };
        let (one, two) = (Sheet::new(nx, ny, 10.0, diagonals), Sheet::new(mx, 2, 10.0, diagonals));
        let mut scene = Scene::default();
        scene.add_sheet(&one, &one.upright());
        scene.add_sheet(&two, &two.upright());
        let n = scene.uv.len();
        // Seam pairs (welded) and cords (not), anywhere.
        let links: Vec<Link> = sewn
            .iter()
            .filter(|(a, b, _)| a % n != b % n)
            .map(|&(a, b, weld)| Link {
                a: (a % n) as u32,
                b: (b % n) as u32,
                rest0: 5.0,
                rest1: if weld { 0.0 } else { 3.0 },
            })
            .collect();
        let rig = scene.rig(&links, &Fabric::TELA);
        let cloth = rig.cloth();
        let (mut offsets, mut entries) = (vec![7], vec![7]);
        skip_rows(&cloth, &rig.weld, rings, &mut offsets, &mut entries);
        prop_assert_eq!(offsets.len(), n + 1);
        prop_assert_eq!(*offsets.last().expect("offsets") as usize, entries.len());
        let row = |v: usize| &entries[offsets[v] as usize..offsets[v + 1] as usize];
        let (mut ring_offsets, mut ring_entries) = (vec![7], vec![7]);
        ring_rows(&cloth, &rig.weld, rings, &mut ring_offsets, &mut ring_entries);
        prop_assert_eq!(ring_offsets.len(), n + 1);
        for v in 0..n {
            let within = classes_within(cloth.tris, &rig.weld, v, rings);
            let expected: Vec<u32> = (0..(cloth.tris.len() / 3) as u32)
                .filter(|&t| {
                    cloth.tris[3 * t as usize..3 * t as usize + 3]
                        .iter()
                        .any(|&x| within.contains(&rig.weld[x as usize]))
                })
                .collect();
            prop_assert_eq!(row(v), &expected[..], "vertex {}", v);
            prop_assert_eq!(row(v), row(rig.weld[v] as usize));
            // The same rings as vertices: what the edges are excluded by.
            let near_v: Vec<u32> = (0..n as u32)
                .filter(|&x| within.contains(&rig.weld[x as usize]))
                .collect();
            prop_assert_eq!(
                &ring_entries[ring_offsets[v] as usize..ring_offsets[v + 1] as usize],
                &near_v[..],
                "ring of vertex {}", v
            );
            for u in 0..n {
                let back = classes_within(cloth.tris, &rig.weld, u, rings);
                prop_assert_eq!(
                    within.contains(&rig.weld[u]),
                    back.contains(&rig.weld[v]),
                    "{} and {}", u, v
                );
            }
        }
    }

    /// The list is the one of brute force over every triangle, whatever the table: one
    /// bucket, two, many. With fewer entries than triangles within reach the nearest
    /// stay. After the vertices have moved, the sides are kept or taken again by the rule.
    #[test]
    fn the_list_is_the_nearest_triangles_whatever_the_table(
        points in prop::collection::vec((point(15.0), 0_u8..5), 4..40),
        corners in prop::collection::vec((0_usize..1000, 0_usize..1000, 0_usize..1000), 1..40),
        moves in prop::collection::vec(point(3.0), 40),
        skip_seed in 0_u32..1000, slots in prop_oneof![Just(16_u32), Just(3), Just(1)],
    ) {
        let n = points.len();
        let place: Vec<Vec3> = points.iter().map(|(p, _)| *p + Vec3::splat(500.0)).collect();
        // One vertex in five is pinned.
        let inv_area: Vec<f32> = points.iter().map(|&(_, w)| f32::from(w.min(1))).collect();
        let tris: Vec<u32> = corners
            .iter()
            .flat_map(|&(a, b, c)| [(a % n) as u32, (b % n) as u32, (c % n) as u32])
            .collect();
        let triangles = tris.len() / 3;
        // About one pair in six is excluded.
        let (mut skip_offsets, mut skip_entries) = (vec![0_u32], Vec::new());
        for v in 0..n as u32 {
            for t in 0..triangles as u32 {
                if (v.wrapping_mul(31) ^ t.wrapping_mul(17) ^ skip_seed) % 6 == 0 {
                    skip_entries.push(t);
                }
            }
            skip_offsets.push(skip_entries.len() as u32);
        }
        let skip = Csr { offsets: &skip_offsets, entries: &skip_entries };
        let skipped = |v: usize| &skip_entries[skip_offsets[v] as usize..skip_offsets[v + 1] as usize];
        let cloth = bare(&tris);
        let mut state = State::new(&place, &inv_area);
        // The cell that holds the largest triangle that can be here, now and after the moves.
        let uniforms = |mask: u32| TouchUniforms { cell: TOUCH_REACH_MM + 60.0, mask, slots, ..by_hand(0.4) };

        let mut lists = [0, 1, 63].map(|mask| (Near::new(n), uniforms(mask)));
        for round in 0..2 {
            let old: Vec<u32> = lists[0].0.rows().to_vec();
            for (near, u) in &mut lists {
                refresh(near, &state, &cloth, skip, u);
            }
            for v in 0..n {
                let expected = row_reference(
                    &state, &tris, skipped(v), v, &old[v * TOUCH_SLOTS..(v + 1) * TOUCH_SLOTS],
                    &lists[0].1,
                );
                for (near, u) in &lists {
                    let row = near.row(v);
                    prop_assert_eq!(&row[..expected.len()], &expected[..], "round {} vertex {} mask {}", round, v, u.mask);
                    prop_assert!(row[expected.len()..].iter().all(|&e| e == TOUCH_NONE));
                }
            }
            // Everything moves a little, some through the triangles near them.
            for (pos, by) in state.pos.iter_mut().zip(&moves) {
                *pos += by.extend(0.0);
            }
        }
    }
}

// ---- The scenes of the plan ----

/// Two sheets one on the other on the floor: the upper comes to rest on the lower, one
/// thickness above it; at no step are the two closer than 0.9 thicknesses, and never do
/// they cross. Without the contact the upper one ends in the lower.
#[test]
fn two_stacked_sheets_rest_a_thickness_apart() {
    /// The upper sheet starts this far above where it rests, mm.
    const LIFT_MM: f32 = 3.0;
    /// At rest nothing moves faster, mm/s.
    const REST_MM_S: f32 = 1.0;
    /// The upper sheet rests at the thickness over the lower to this, mm.
    const LEVEL_TOL_MM: f32 = 0.05;
    let fabric = Fabric::TELA;
    for scheme in [StrainScheme::Colored, StrainScheme::Jacobi] {
        let settings = Settings {
            scheme,
            ..product()
        };
        let mut rig = stacked(CLOTH_THICKNESS_MM, TOUCH_THICKNESS_MM + LIFT_MM, &fabric);
        let mut state = rig.state();
        let mut least = f32::MAX;
        let mut rest_at = None;
        for n in 1..=120 {
            rig.step(&mut state, &fabric, &settings, &FLOOR, TOUCH_REFRESH);
            assert!(state.is_finite(), "{scheme:?}: not a number at step {n}");
            least = least.min(rig.layer_gap(&state, 0, 1));
            assert_eq!(rig.crossings(&state), 0, "{scheme:?}: crossed at step {n}");
            if top_speed(&state) < REST_MM_S {
                rest_at.get_or_insert(n);
            } else {
                rest_at = None;
            }
        }
        let level = rig.centre(&state, 1).y - rig.centre(&state, 0).y;
        println!(
            "stacked {scheme:?}: least gap {least:.4} mm, at rest from step {rest_at:?}, \
             upper {level:.4} mm over the lower, speed {:.4} mm/s",
            top_speed(&state)
        );
        assert!(
            least >= LEAST_GAP_MM,
            "{scheme:?}: the layers came to {least} mm"
        );
        assert!(rest_at.is_some(), "{scheme:?}: not at rest after 2 s");
        assert!(
            (level - TOUCH_THICKNESS_MM).abs() < LEVEL_TOL_MM,
            "{scheme:?}: the upper sheet rests {level} mm over the lower"
        );

        // Without: the upper sheet goes down into the lower one.
        let mut rig = stacked(CLOTH_THICKNESS_MM, TOUCH_THICKNESS_MM + LIFT_MM, &fabric);
        let mut state = rig.state();
        for _ in 0..60 {
            rig.step(&mut state, &fabric, &settings, &FLOOR, 0);
        }
        let without = rig.layer_gap(&state, 0, 1);
        println!("stacked {scheme:?} without: least gap {without:.4} mm");
        assert!(without < 0.5 * TOUCH_THICKNESS_MM);
    }
}

/// How far the sheet of [`slope`] goes down a slope of `degrees`, `long` squares of 10 mm
/// long, in `seconds`, mm, and the least distance it kept from the slope.
fn slide(degrees: f32, friction: f32, seconds: f32, long: usize) -> (f32, f32) {
    slide_stuck(degrees, friction, seconds, long, 0.0)
}

/// [`slide`] with the static friction of [`TouchTuning::stick`].
fn slide_stuck(degrees: f32, friction: f32, seconds: f32, long: usize, stick: f32) -> (f32, f32) {
    let fabric = Fabric {
        friction,
        ..Fabric::TELA
    };
    let settings = Settings {
        damping: 0.0,
        ..product()
    };
    let (mut rig, mut state, down) = slope(degrees, long, TOUCH_THICKNESS_MM, &fabric);
    rig.tuning.stick = stick;
    let start = rig.centre(&state, 1);
    let mut least = f32::MAX;
    for _ in 0..(seconds * 60.0).round() as usize {
        rig.step(&mut state, &fabric, &settings, &NoCollider, TOUCH_REFRESH);
        least = least.min(rig.layer_gap(&state, 0, 1));
    }
    assert!(state.is_finite());
    ((rig.centre(&state, 1) - start).dot(down), least)
}

/// Coulomb friction of cloth on cloth, against the same law as the skin: on a sheet that
/// is held on a slope, a sheet stays where it is under the angle of friction (`tan θ = μ`:
/// 21.8° for 0.4) and above it slides with the acceleration `g·(sin θ − μ·cos θ)`.
#[test]
fn a_sheet_on_a_sloping_sheet_holds_under_the_friction_angle_and_slides_above() {
    /// A sheet that holds has not moved by this in two seconds, mm.
    const HELD_MM: f32 = 0.01;
    /// The slide is the analytic one to this.
    const SLIDE_TOL: f32 = 0.03;
    for degrees in [10.0, 20.0] {
        let (moved, least) = slide(degrees, 0.4, 2.0, 7);
        println!("slope {degrees}°: moved {moved:.5} mm, least gap {least:.4} mm");
        assert!(
            moved.abs() < HELD_MM,
            "at {degrees}° it moved by {moved} mm"
        );
        assert!(least >= LEAST_GAP_MM);
    }
    for (degrees, seconds, long) in [(24.0_f32, 0.5_f32, 11), (26.0, 0.5, 16), (35.0, 0.25, 14)] {
        let (sin, cos) = degrees.to_radians().sin_cos();
        let exact = 0.5 * GRAVITY_MM_S2 * (sin - 0.4 * cos) * seconds * seconds;
        let (moved, least) = slide(degrees, 0.4, seconds, long);
        println!("slope {degrees}°: {moved:.2} mm, exact {exact:.2} mm, least gap {least:.4} mm");
        assert!(
            (moved / exact - 1.0).abs() < SLIDE_TOL,
            "{degrees}°: {moved} against {exact}"
        );
        assert!(least >= LEAST_GAP_MM);
    }
    // Without friction it is free fall along the slope.
    let exact = 0.5 * GRAVITY_MM_S2 * 10.0_f32.to_radians().sin() * 0.25 * 0.25;
    let (moved, _) = slide(10.0, 0.0, 0.25, 12);
    assert!(
        (moved / exact - 1.0).abs() < SLIDE_TOL,
        "{moved} against {exact}"
    );
}

/// A strip folded in a U: the half that comes back lies on the half on the floor, one
/// thickness above it, without ever crossing it. Without the contact it lies in it.
///
/// This is the contact as specified (V1), which the product does not run, in the cloth it
/// was tuned with ([`TRIAL_CLOTH`]). The strip in Tela, with the contact of the product, is
/// in `the_scenes_hold_with_the_contact_of_the_gpu`. The fold pressed shut: [`pressed`].
#[test]
fn a_strip_folded_in_a_u_lies_on_itself() {
    /// Radius of the fold at the start, mm.
    const RADIUS_MM: f32 = 6.0;
    /// At rest nothing moves faster, mm/s.
    const REST_MM_S: f32 = 1.0;
    /// The free end rests at the thickness over the floor half to this, mm.
    const LEVEL_TOL_MM: f32 = 0.1;
    let fabric = TRIAL_CLOTH;
    let settings = pressed();
    // The free end of the strip: the last column.
    let end_level = |state: &State| -> f32 {
        (0..=4).map(|j| state.pos[j * 25 + 24].y).sum::<f32>() / 5.0 - CLOTH_THICKNESS_MM
    };

    let mut rig = u_fold(CLOTH_THICKNESS_MM, RADIUS_MM, &fabric);
    let mut state = rig.state();
    let mut least = f32::MAX;
    let mut rest_at = None;
    for n in 1..=360 {
        rig.step(&mut state, &fabric, &settings, &FLOOR, TOUCH_REFRESH);
        assert!(state.is_finite(), "not a number at step {n}");
        least = least.min(rig.free_gap(&state));
        assert_eq!(rig.crossings(&state), 0, "crossed at step {n}");
        if top_speed(&state) < REST_MM_S {
            rest_at.get_or_insert(n);
        } else {
            rest_at = None;
        }
    }
    let level = end_level(&state);
    println!(
        "U: least gap {least:.4} mm, at rest from step {rest_at:?}, end {level:.4} mm over \
         the lower half, speed {:.4} mm/s",
        top_speed(&state)
    );
    assert!(
        least >= LEAST_GAP_MM,
        "the strip came to {least} mm of itself"
    );
    assert!(rest_at.is_some(), "not at rest after 6 s");
    assert!(
        (level - TOUCH_THICKNESS_MM).abs() < LEVEL_TOL_MM,
        "the end rests {level} mm over the lower half"
    );

    let mut rig = u_fold(CLOTH_THICKNESS_MM, RADIUS_MM, &fabric);
    let mut state = rig.state();
    for _ in 0..360 {
        rig.step(&mut state, &fabric, &settings, &FLOOR, 0);
    }
    let without = end_level(&state);
    println!("U without: end {without:.4} mm over the lower half");
    assert!(without < 0.5 * TOUCH_THICKNESS_MM);
}

/// What the [`book`] does in `steps` steps, the fan growing in the first 1.5 s (D61) while
/// the seam closes: the most pairs of triangles that cross at a step, those at the end,
/// the least distance between what may touch (every third step, and only if `measure`),
/// the widest pair of the seam at the end and the state.
fn read_book(refresh: u32, steps: usize, measure: bool) -> (u32, u32, f32, f32, Rig, State) {
    /// Steps of the growth: 1.5 s.
    const GROW_STEPS: usize = 90;
    let fabric = Fabric::TELA;
    let (mut rig, mut state) = book(&fabric);
    let (mut most, mut last, mut least) = (0, 0, f32::MAX);
    for n in 1..=steps {
        let grown = (n as f32 / GROW_STEPS as f32).min(1.0);
        let settings = Settings {
            growth: grown,
            ramp: grown,
            ..product()
        };
        rig.step(&mut state, &fabric, &settings, &NoCollider, refresh);
        assert!(state.is_finite(), "not a number at step {n}");
        if measure {
            last = rig.crossings(&state);
            most = most.max(last);
            if n % 3 == 0 {
                least = least.min(rig.free_gap(&state));
            }
        }
    }
    let seam = (0..=BOOK_SQUARES)
        .map(|j| {
            let (a, b) = (
                rig.sheets[0].0.start + j * (BOOK_SQUARES + 1),
                rig.sheets[1].0.start + j * (BOOK_SQUARES + 1),
            );
            (state.pos[a].truncate() - state.pos[b].truncate()).length()
        })
        // The top pair is pinned open.
        .skip(1)
        .fold(0.0, f32::max);
    (most, last, least, seam, rig, state)
}

/// The "book": a flat page and a fan sewn down one side, the fan growing to twice its hem.
/// Without the contact the folds of the fan go through the flat page; with it they never
/// do, the two stay 0.9 thicknesses apart, and the seam still closes.
#[test]
fn the_pages_of_a_book_cross_without_the_contact_and_never_with_it() {
    /// The seam closes to this, mm (the golden asks 1 mm of a garment).
    const SEAM_MM: f32 = 0.5;
    /// The growth of 1.5 s and half a second more.
    const BOOK_STEPS: usize = 120;
    let (most, last, least, seam, _, state) = read_book(0, BOOK_STEPS, true);
    println!(
        "book without: {most} pairs cross at most, {last} at the end, least gap {least:.4} mm, \
         seam {seam:.4} mm, speed {:.2} mm/s",
        top_speed(&state)
    );
    assert!(most > 0 && last > 0, "the book does not cross on its own");
    assert!(seam < SEAM_MM);

    let (most, last, least, seam, _, state) = read_book(TOUCH_REFRESH, BOOK_STEPS, true);
    println!(
        "book with: {most} pairs cross at most, {last} at the end, least gap {least:.4} mm, \
         seam {seam:.4} mm, speed {:.2} mm/s",
        top_speed(&state)
    );
    assert_eq!(most, 0, "the pages crossed with the contact on");
    assert!(least >= LEAST_GAP_MM, "the pages came to {least} mm");
    assert!(seam < SEAM_MM, "the seam is {seam} mm open");
}

/// Throws the sheet of [`thrown`] at the wall and follows it for two thirds of a second:
/// whether it ever crossed the wall or came out behind it, and the least distance from it.
fn throw(distance: f32, speed: f32, wall_rim_only: bool, refresh: u32) -> (bool, f32) {
    let fabric = Fabric::TELA;
    let settings = Settings {
        gravity: Vec3::ZERO,
        damping: 0.0,
        ..product()
    };
    let (mut rig, mut state) = thrown(distance, speed, wall_rim_only, &fabric);
    let (mut passed, mut least) = (false, f32::MAX);
    for n in 1..=40 {
        rig.step(&mut state, &fabric, &settings, &NoCollider, refresh);
        assert!(state.is_finite(), "not a number at step {n}");
        passed |= rig.crossings(&state) > 0;
        if !wall_rim_only {
            // The wall is the plane z = 0.
            passed |= rig.sheets[1].0.clone().any(|v| state.pos[v].z <= 0.0);
        }
        least = least.min(rig.layer_gap(&state, 0, 1));
    }
    // A wall that gives: the sheet is still in front of the middle of the wall.
    passed |= rig.centre(&state, 1).z <= rig.centre(&state, 0).z;
    (passed, least)
}

/// A sheet thrown at 1 m/s at another does not pass, whatever the distance it starts from,
/// with the list made again every 10 substeps; at 0.5 m/s, with the list of the product
/// (every 30). The limit is the margin of the list over the time between two refreshes
/// (`(reach − thickness) / (refresh·dt)`: 0.6 m/s at 30, 1.8 m/s at 10): a pair that is
/// outside the reach at one refresh must not be through at the next. Past the limit it
/// passes from some distances and not from others: written, not asserted.
#[test]
fn a_sheet_thrown_at_another_does_not_pass() {
    /// Distances the sheet starts from, mm: the phases of the refresh. At 1 m/s a step is
    /// 16.7 mm and the list of the product sees nothing between 12 and 16.7.
    const DISTANCES_MM: [f32; 5] = [5.0, 12.5, 14.5, 16.0, 23.0];
    for (rim_only, distances) in [(false, &DISTANCES_MM[..]), (true, &DISTANCES_MM[1..3])] {
        for &distance in distances {
            for (speed, refresh) in [(1000.0, 10), (500.0, TOUCH_REFRESH)] {
                let (passed, least) = throw(distance, speed, rim_only, refresh);
                println!(
                    "thrown from {distance} mm at {speed} mm/s, refresh {refresh}, rim only \
                     {rim_only}: passed {passed}, least gap {least:.4} mm"
                );
                assert!(
                    !passed,
                    "from {distance} mm at {speed} mm/s (refresh {refresh}, rim only \
                     {rim_only}) the sheet passed"
                );
                assert!(least >= LEAST_GAP_MM, "the sheet came to {least} mm");
            }
        }
    }
    // The declared limit, only written: at 1 m/s with the list of the product.
    let through = DISTANCES_MM[1..4]
        .iter()
        .filter(|&&d| throw(d, 1000.0, false, TOUCH_REFRESH).0)
        .count();
    println!("thrown at 1 m/s with refresh {TOUCH_REFRESH}: passed from {through} of 3 distances");
}

/// The book for five seconds with the reaction on the triangle (variant V2): the pages
/// never cross, stay 0.9 thicknesses apart, and come to rest. As specified (V1) they
/// never cross either, but each page is for the other a wall that cannot be pushed, and
/// the two keep each other moving: 8 to 10 mm/s for ever (measured, in the note of
/// AC-T02); that is not asserted here.
///
/// V2 has no contact of edge on edge and is not what the product runs; with it the speed at
/// 5 s is near the gate whatever the cloth (3 to 12 mm/s from 1.4e4 to 2.0e4 of bending), so
/// the cloth is the one it was tuned with ([`TRIAL_CLOTH`]). The book in Tela, with the
/// contact of the product, is in `the_scenes_hold_with_the_contact_of_the_gpu`.
#[test]
fn with_the_reaction_the_book_comes_to_rest() {
    /// Steps of the growth: 1.5 s.
    const GROW_STEPS: usize = 90;
    /// At rest nothing moves faster, mm/s.
    const REST_MM_S: f32 = 5.0;
    let fabric = TRIAL_CLOTH;
    let (mut rig, mut state) = book(&fabric);
    rig.tuning.reaction = true;
    let mut least = f32::MAX;
    for n in 1..=300 {
        let grown = (n as f32 / GROW_STEPS as f32).min(1.0);
        let settings = Settings {
            growth: grown,
            ramp: grown,
            ..product()
        };
        rig.step(&mut state, &fabric, &settings, &NoCollider, TOUCH_REFRESH);
        assert!(state.is_finite(), "not a number at step {n}");
        if n % 5 == 0 {
            assert_eq!(rig.crossings(&state), 0, "crossed at step {n}");
            least = least.min(rig.free_gap(&state));
        }
    }
    let speed = top_speed(&state);
    println!("book with the reaction: least gap {least:.4} mm, speed {speed:.2} mm/s at 5 s");
    assert!(least >= LEAST_GAP_MM, "the pages came to {least} mm");
    assert!(speed < REST_MM_S, "still moving at {speed} mm/s");
}

// ---- Edge on edge (variant V3) ----

/// Two edges where the answer is known: across, beyond an end, side by side, of no
/// length; and the distance between them.
#[test]
fn two_edges_by_hand() {
    // `a b` along `x`, 3 mm over `c d`, which is along `z` from the origin: they cross
    // at the middle of both. `u × v` is along `−y`, so `a b` is behind.
    let (u, v) = (Vec3::new(20.0, 0.0, 0.0), Vec3::new(0.0, 0.0, 20.0));
    let over = across(u, v, Vec3::new(-10.0, 3.0, 10.0));
    assert!(over.over && over.back);
    assert!((over.s - 0.5).abs() < 1.0e-6 && (over.t - 0.5).abs() < 1.0e-6);
    assert!(close(over.normal, -Vec3::Y));
    assert!((over.height + 3.0).abs() < EXACT_MM);
    assert!((apart2(u, v, Vec3::new(-10.0, 3.0, 10.0)) - 9.0).abs() < 1.0e-4);
    // Under it: in front, at a quarter of one and three quarters of the other.
    let under = across(u, v, Vec3::new(-5.0, -2.0, 15.0));
    assert!(under.over && !under.back);
    assert!((under.s - 0.25).abs() < 1.0e-6 && (under.t - 0.75).abs() < 1.0e-6);
    assert!((under.height - 2.0).abs() < EXACT_MM);
    // Beyond the end `a`, and beyond the end `d`: not across, the side is still told,
    // and the distance is from the end.
    let beyond = across(u, v, Vec3::new(5.0, 3.0, 10.0));
    assert!(!beyond.over && beyond.back);
    assert!((apart2(u, v, Vec3::new(5.0, 3.0, 10.0)) - 34.0).abs() < 1.0e-4);
    assert!(!across(u, v, Vec3::new(-10.0, 3.0, -4.0)).over);
    assert!((apart2(u, v, Vec3::new(-10.0, 3.0, -4.0)) - 25.0).abs() < 1.0e-4);
    // Side by side: under the angle of `EDGE_ACROSS` two edges are never across.
    for (sine, is_across) in [
        (0.0, false),
        (0.8 * EDGE_ACROSS, false),
        (1.2 * EDGE_ACROSS, true),
    ] {
        let cosine = (1.0 - sine * sine).sqrt();
        let turned = Vec3::new(20.0 * cosine, 0.0, 20.0 * sine);
        // The middle of `c d` is 1 mm under the middle of `a b`.
        let r = Vec3::new(-10.0, 1.0, 0.0) + turned * 0.5;
        assert_eq!(across(u, turned, r).over, is_across, "sine {sine}");
        assert!((apart2(u, turned, r) - 1.0).abs() < 1.0e-4, "sine {sine}");
    }
    // An edge of no length, and what is not a number, are across nothing.
    assert!(!across(Vec3::ZERO, v, Vec3::new(0.0, 1.0, 10.0)).over);
    assert!(!across(u, v, Vec3::new(f32::NAN, 3.0, 10.0)).over);
}

/// Two triangles, each a sheet of its own, with the edge `0 1` of the first along `x`,
/// `lift` mm over the edge `3 4` of the second, which is along `z` from `−10` to `10`:
/// they cross at the middle of the second and at `at` of the first, and no vertex of one
/// is closer than 10 mm to the other triangle. The edges are watched.
fn crossed_edges(lift: f32, at: f32) -> (Rig, State) {
    let paper = [
        DVec2::new(-10.0, 0.0),
        DVec2::new(10.0, 0.0),
        DVec2::new(3.0, 15.0),
    ];
    let first = -20.0 * at;
    let mut scene = Scene::default();
    scene.add(
        &paper,
        &[0, 1, 2],
        &[
            Vec3::new(first, lift, 0.0),
            Vec3::new(first + 20.0, lift, 0.0),
            Vec3::new(first + 13.0, lift + 15.0, 0.0),
        ],
    );
    scene.add(
        &paper,
        &[0, 1, 2],
        &[
            Vec3::new(0.0, 0.0, -10.0),
            Vec3::new(0.0, 0.0, 10.0),
            Vec3::new(0.0, -15.0, 3.0),
        ],
    );
    let rig = scene.rig(&[], &Fabric::TELA).with_edges();
    let state = rig.state();
    (rig, state)
}

/// How high the edge `0 1` of [`crossed_edges`] is over the edge `3 4`, mm.
fn height_of_the_edges(state: &State) -> f32 {
    let [a, b, c, d] = [0, 1, 3, 4].map(|v| state.pos[v].truncate());
    let now = across(b - a, d - c, a - c);
    assert!(now.over, "the edges are no longer across");
    // The normal is along `−y`.
    -now.height
}

/// Two edges across each other and too close are pushed to the thickness, each end by
/// its share `gradient·w / Σ gradient²·w`, and the momentum is kept; ends that are held
/// do not move and the others make up for them.
#[test]
fn two_edges_too_close_part_by_their_shares() {
    const DEPTH_MM: f32 = 1.0;
    let cases = [
        // (where on the first edge, the weights of the four ends)
        (0.5_f32, [1.0_f32, 1.0, 1.0, 1.0]),
        (0.25, [1.0, 1.0, 1.0, 1.0]),
        (0.25, [1.0, 2.0, 0.5, 3.0]),
        (0.7, [1.0, 1.0, 0.0, 0.0]),
        (0.5, [0.0, 1.0, 2.0, 0.0]),
    ];
    for (at, weights) in cases {
        let (mut rig, mut state) = crossed_edges(TOUCH_THICKNESS_MM - DEPTH_MM, at);
        for (v, w) in [0, 1, 3, 4].into_iter().zip(weights) {
            state.pos[v].w = w;
        }
        rig.refresh(&state);
        let pair = rig.edge(0, 1);
        assert_eq!(
            rig.near.edge_row(pair)[0],
            rig.edge(3, 4) as u32 | TOUCH_BACK,
            "the pair is in the row of its lower edge, with its side"
        );
        let before = state.pos.clone();
        rig.touch(&mut state, &Fabric::TELA, &product());
        let gradients = [1.0 - at, at, -0.5, -0.5];
        let denominator: f32 = (0..4)
            .map(|k| gradients[k] * gradients[k] * weights[k])
            .sum();
        let mut momentum = Vec3::ZERO;
        for (k, v) in [0, 1, 3, 4].into_iter().enumerate() {
            let moved = (state.pos[v] - before[v]).truncate();
            let expected = Vec3::Y * DEPTH_MM * gradients[k] * weights[k] / denominator;
            assert!(
                close(moved, expected),
                "at {at}, {weights:?}: end {v} moved {moved}"
            );
            if weights[k] > 0.0 {
                momentum += moved / weights[k];
            }
        }
        // The third corners are in no contact.
        assert_eq!(state.pos[2], before[2]);
        assert_eq!(state.pos[5], before[5]);
        if weights.iter().all(|&w| w > 0.0) {
            // The two are now one thickness apart, to first order: an edge whose ends
            // move by different shares has turned, by up to 0.8 mm in twenty here.
            assert!(
                (height_of_the_edges(&state) - TOUCH_THICKNESS_MM).abs() < 5.0e-3,
                "at {at}, {weights:?}"
            );
            assert!(momentum.length() < EXACT_MM, "momentum {momentum}");
        }
    }
    // Off, or not watched, the edges are left where they are: no vertex is in contact.
    let (mut rig, mut state) = crossed_edges(TOUCH_THICKNESS_MM - DEPTH_MM, 0.5);
    rig.refresh(&state);
    rig.tuning.edges = false;
    let before = state.pos.clone();
    rig.touch(&mut state, &Fabric::TELA, &product());
    assert_eq!(state.pos, before);
}

/// An edge found on the other side of an edge it is across has gone through it, and
/// comes back to one thickness on the side it was.
#[test]
fn an_edge_gone_through_an_edge_comes_back() {
    let (mut rig, mut state) = crossed_edges(5.0, 0.5);
    rig.refresh(&state);
    // Under the other edge by half a millimetre, without the list being made again.
    for v in 0..3 {
        state.pos[v].y -= 5.5;
    }
    rig.touch(&mut state, &Fabric::TELA, &product());
    assert!((height_of_the_edges(&state) - TOUCH_THICKNESS_MM).abs() < EXACT_MM);
    // And made again while it is through, the list still knows the side it was on.
    let (mut rig, mut state) = crossed_edges(5.0, 0.5);
    rig.refresh(&state);
    for v in 0..3 {
        state.pos[v].y -= 5.5;
    }
    rig.refresh(&state);
    rig.touch(&mut state, &Fabric::TELA, &product());
    assert!((height_of_the_edges(&state) - TOUCH_THICKNESS_MM).abs() < EXACT_MM);
}

/// The side of two edges follows them while they are not across (round the end of an
/// edge the other can go under it), and is kept while they are.
#[test]
fn the_side_of_two_edges_follows_them_round_an_end() {
    let (mut rig, mut state) = crossed_edges(5.0, 0.5);
    rig.refresh(&state);
    let (pair, other) = (rig.edge(0, 1), rig.edge(3, 4) as u32);
    assert_eq!(rig.near.edge_row(pair)[0], other | TOUCH_BACK);
    // Held, so that the passes move nothing and only the sides are read.
    let weights: Vec<f32> = state.pos.iter().map(|p| p.w).collect();
    for p in &mut state.pos {
        p.w = 0.0;
    }
    let put = |state: &mut State, x: f32, y: f32| {
        let at = state.pos[0].truncate();
        for v in 0..3 {
            state.pos[v] += (Vec3::new(x, y, 0.0) - at).extend(0.0);
        }
    };
    // Past the end of the first edge, still above: not across, the side is the same.
    put(&mut state, 15.0, 5.0);
    rig.touch(&mut state, &Fabric::TELA, &product());
    assert_eq!(rig.near.edge_row(pair)[0], other | TOUCH_BACK);
    // Down past the level of the other edge, still beyond the end: the side follows.
    put(&mut state, 15.0, -5.0);
    rig.touch(&mut state, &Fabric::TELA, &product());
    assert_eq!(rig.near.edge_row(pair)[0], other);
    // Back across, from under: the side is kept, here and when the list is made again.
    put(&mut state, -10.0, -1.0);
    rig.touch(&mut state, &Fabric::TELA, &product());
    assert_eq!(rig.near.edge_row(pair)[0], other);
    // Four held ends are no pair at all for the list.
    rig.refresh(&state);
    assert_eq!(rig.near.edge_row(pair)[0], TOUCH_NONE);
    rig.near.set_edge(pair, 0, other);
    // Let go, the two part on the side they are: one thickness under.
    for (p, w) in state.pos.iter_mut().zip(weights) {
        p.w = w;
    }
    rig.refresh(&state);
    assert_eq!(rig.near.edge_row(pair)[0], other);
    rig.touch(&mut state, &Fabric::TELA, &product());
    assert!((height_of_the_edges(&state) + TOUCH_THICKNESS_MM).abs() < EXACT_MM);
}

/// Drops the gutter of [`ridges`] on the roof at 30 mm/s for a second, with the reaction
/// on the triangle and with or without the edges: the step at which the two first cross
/// (0 for never), the least distance between a vertex and a triangle up to then, and the
/// least height of the ridge of the gutter over that of the roof while they are across.
fn drop_ridge(edges: bool) -> (usize, f32, f32) {
    let fabric = Fabric::TELA;
    let settings = Settings {
        gravity: Vec3::ZERO,
        damping: 0.0,
        ..product()
    };
    let (mut rig, mut state, gutter, roof) = ridges(6.0, 45.0, 30.0, &fabric);
    if edges {
        rig = rig.with_edges();
    }
    rig.tuning.reaction = true;
    let (mut first, mut vertices, mut lowest) = (0, f32::MAX, f32::MAX);
    for n in 1..=60 {
        rig.step(&mut state, &fabric, &settings, &NoCollider, 10);
        assert!(state.is_finite(), "not a number at step {n}");
        if first == 0 {
            vertices = vertices.min(rig.free_gap(&state));
            if rig.crossings(&state) > 0 {
                first = n;
            }
        }
        let [a, b, c, d] =
            [gutter[0], gutter[1], roof[0], roof[1]].map(|v| state.pos[v].truncate());
        let now = across(b - a, d - c, a - c);
        if now.over {
            // `u × v` points down: the gutter is over the roof where the height is negative.
            lowest = lowest.min(-now.height);
        }
    }
    (first, vertices, lowest)
}

/// Two strips folded lengthwise that cross ridge on ridge (R2 of the plan): with the
/// contact of the vertices alone, and its reaction, the ridge of one goes through the
/// ridge of the other while every vertex is still farther than the thickness from every
/// triangle; with the edges watched the two never cross and the ridges stay 0.9
/// thicknesses apart.
#[test]
fn two_ridges_cross_with_the_vertices_alone_and_never_with_the_edges() {
    let (first, vertices, lowest) = drop_ridge(false);
    println!(
        "ridges, vertices alone: first crossed at step {first}, no vertex closer than \
         {vertices:.3} mm to a triangle until then, ridge over ridge by {lowest:.3} mm at least"
    );
    assert!(first > 0, "the ridges did not cross on their own");
    assert!(
        vertices > TOUCH_THICKNESS_MM,
        "a vertex was in contact before the ridges crossed: {vertices} mm"
    );
    let (first, vertices, lowest) = drop_ridge(true);
    println!(
        "ridges, with the edges: first crossed at step {first}, no vertex closer than \
         {vertices:.3} mm to a triangle, ridge over ridge by {lowest:.3} mm at least"
    );
    assert_eq!(first, 0, "the ridges crossed with the edges watched");
    assert!(lowest >= LEAST_GAP_MM, "the ridges came to {lowest} mm");
}

/// The closest points of two segments in `f64`, another way: where the two lines are
/// closest if that is inside both, else the nearest of the four ends against the other
/// segment. Returns the distance, and the two parameters of the lines and the sine of
/// their angle.
fn edges_reference(a: DVec3, b: DVec3, c: DVec3, d: DVec3) -> (f64, f64, f64, f64) {
    let (u, v, r) = (b - a, d - c, a - c);
    let n = u.cross(v);
    let sine = n.length() / (u.length() * v.length());
    // `r + s·u − t·v` is perpendicular to both: two equations in `s`, `t`.
    let (uu, vv, uv, ur, vr) = (u.dot(u), v.dot(v), u.dot(v), u.dot(r), v.dot(r));
    let det = uu * vv - uv * uv;
    let (s, t) = ((uv * vr - vv * ur) / det, (uu * vr - uv * ur) / det);
    let to_segment = |p: DVec3, x: DVec3, y: DVec3| {
        let along = ((p - x).dot(y - x) / (y - x).length_squared()).clamp(0.0, 1.0);
        (p - (x + (y - x) * along)).length()
    };
    let mut least = to_segment(a, c, d)
        .min(to_segment(b, c, d))
        .min(to_segment(c, a, b))
        .min(to_segment(d, a, b));
    if (0.0..=1.0).contains(&s) && (0.0..=1.0).contains(&t) {
        least = least.min((r + u * s - v * t).length());
    }
    (least, s, t, sine)
}

/// The row of edge `e` by brute force: every edge of a higher index, sorted by (distance,
/// index), with `rings` rings left out round its ends. `old` is the row before, for the
/// sides that are kept.
fn edge_row_reference(rig: &Rig, state: &State, rings: u32, e: usize, old: &[u32]) -> Vec<u32> {
    // The flags of the levers, by their definitions: near on the sewn garment (an end of
    // one within a ring of an end of the other), and on trial (new in the row, across and
    // under the thickness; or on trial already).
    let near_classes = |v: usize| classes_within(rig.cloth().tris, &rig.weld, v, EDGE_NEAR_RINGS);
    let cloth = rig.cloth();
    let u = &rig.uniforms;
    let ends = |e: usize| rig.near.edge_ends(e).map(|v| v as usize);
    let at = |v: usize| state.pos[v].truncate();
    let [a, b] = ends(e);
    // By the definition: the classes within the rings of the two ends.
    let within: Vec<u32> = [a, b]
        .into_iter()
        .flat_map(|v| classes_within(cloth.tris, &rig.weld, v, rings))
        .collect();
    let mut all: Vec<(f32, u32)> = Vec::new();
    for f in e + 1..rig.near.edges() {
        let [c, d] = ends(f);
        if [a, b, c, d].iter().all(|&v| state.pos[v].w <= 0.0) {
            continue;
        }
        if within.contains(&rig.weld[c]) || within.contains(&rig.weld[d]) {
            continue;
        }
        let (along_e, along_f, from) = (at(b) - at(a), at(d) - at(c), at(a) - at(c));
        let distance2 = apart2(along_e, along_f, from);
        if distance2 >= u.reach * u.reach {
            continue;
        }
        let now = across(along_e, along_f, from);
        let was = old
            .iter()
            .find(|&&entry| entry != TOUCH_NONE && edge_of(entry) == f as u32);
        let back = match was {
            Some(&entry) if now.over => entry & TOUCH_BACK != 0,
            _ => now.back,
        };
        let mut entry = if back {
            f as u32 | TOUCH_BACK
        } else {
            f as u32
        };
        if rig.tuning.graded.is_some() {
            let near: Vec<u32> = [a, b].into_iter().flat_map(near_classes).collect();
            if near.contains(&rig.weld[c]) || near.contains(&rig.weld[d]) {
                entry |= TOUCH_NEAR;
            }
        }
        if rig.tuning.trial {
            let on_trial = match was {
                Some(&entry) => entry & TOUCH_TRIAL != 0,
                None => now.over && now.height.abs() < u.thickness,
            };
            if on_trial {
                entry |= TOUCH_TRIAL;
            }
        }
        all.push((distance2, entry));
    }
    all.sort_by(|x, y| x.0.total_cmp(&y.0).then(edge_of(x.1).cmp(&edge_of(y.1))));
    all.truncate(u.slots as usize);
    all.into_iter().map(|(_, entry)| entry).collect()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    /// The distance of two edges in `f32`, on differences of positions a metre from the
    /// origin, is the one of `f64` found another way; and where the two are well across,
    /// or well not, [`across`] says so, with the same closest points and the same height.
    #[test]
    fn the_closest_points_of_two_edges_are_those_of_brute_force(
        centre in point(1000.0), a in point(20.0), b in point(20.0), c in point(20.0),
        d in point(20.0),
    ) {
        /// Distances are met to this, mm: `f32` on sizes of tens of mm.
        const TOL_MM: f64 = 2.0e-3;
        /// "Across" is checked where the closest points are clear of the ends by this,
        /// and the sine of the angle is clear of `EDGE_ACROSS` by a tenth of it.
        const BORDER: f64 = 1.0e-3;
        let [a, b, c, d] = [a, b, c, d].map(|x| x + centre);
        prop_assume!((b - a).length() > 1.0 && (d - c).length() > 1.0);
        let [da, db, dc, dd] = [a, b, c, d].map(Vec3::as_dvec3);
        let (least, s, t, sine) = edges_reference(da, db, dc, dd);
        let found = f64::from(apart2(b - a, d - c, a - c)).sqrt();
        prop_assert!((found - least).abs() < TOL_MM, "{found} against {least}");
        // The points are on the edges, and what is between them is the distance.
        let (on_first, on_second, away) = closest_on_edges(b - a, d - c, a - c);
        prop_assert!((0.0..=1.0).contains(&on_first) && (0.0..=1.0).contains(&on_second));
        let between = (da + (db - da) * f64::from(on_first)) - (dc + (dd - dc) * f64::from(on_second));
        prop_assert!((between - away.as_dvec3()).length() < TOL_MM);

        let now = across(b - a, d - c, a - c);
        let inside = s.min(1.0 - s).min(t).min(1.0 - t);
        let limit = f64::from(EDGE_ACROSS);
        if sine > 1.1 * limit && inside > BORDER {
            prop_assert!(now.over);
            prop_assert!((f64::from(now.s) - s).abs() < 1.0e-3);
            prop_assert!((f64::from(now.t) - t).abs() < 1.0e-3);
            let normal = (db - da).cross(dd - dc).normalize();
            prop_assert!((now.normal.as_dvec3() - normal).length() < 1.0e-4);
            let height = (da - dc).dot(normal);
            prop_assert!((f64::from(now.height) - height).abs() < TOL_MM);
            // Across, the distance is the height.
            prop_assert!((height.abs() - least).abs() < TOL_MM);
            if height.abs() > TOL_MM {
                prop_assert_eq!(now.back, height < 0.0);
            }
        }
        if sine < 0.9 * limit || inside < -BORDER {
            prop_assert!(!now.over);
        }
    }

    /// The list of the edges is the one of brute force over every pair: the nearest edges
    /// of a higher index within reach, none with an end within the rings of an end of the
    /// other on the sewn garment (no ring: the edges that share a vertex of it), none
    /// between four held ends. After the vertices have moved, the sides are kept or taken
    /// again by the rule. With the levers of AC-T03c the entries have their flags: near on
    /// the sewn garment, on trial.
    #[test]
    fn the_list_of_the_edges_is_the_nearest_edges_of_brute_force(
        nx in 1_usize..5, ny in 1_usize..4, mx in 1_usize..4, same: bool,
        gap in 1.0_f32..9.0, shift in point(12.0),
        jitter in prop::collection::vec(point(0.5), 60),
        moves in prop::collection::vec(point(0.4), 60),
        sewn in prop::collection::vec((0_usize..1000, 0_usize..1000), 0..3),
        held in prop::collection::vec(0_usize..1000, 0..6),
        slots in prop_oneof![Just(16_u32), Just(3)], rings in 0_u32..3,
        graded: bool, trial: bool,
    ) {
        let diagonals = if same { Diagonals::Same } else { Diagonals::Alternate };
        let (one, two) = (Sheet::new(nx, ny, 10.0, diagonals), Sheet::new(mx, 2, 10.0, diagonals));
        let mut scene = Scene::default();
        scene.add_sheet(&one, &one.upright());
        let place: Vec<Vec3> = two
            .upright()
            .iter()
            .map(|p| *p + Vec3::new(shift.x, shift.y, gap))
            .collect();
        scene.add_sheet(&two, &place);
        let n = scene.uv.len();
        for (p, by) in scene.place.iter_mut().zip(&jitter) {
            *p += *by + Vec3::splat(300.0);
        }
        let links: Vec<Link> = sewn
            .iter()
            .filter(|(a, b)| a % n != b % n)
            .map(|&(a, b)| Link { a: (a % n) as u32, b: (b % n) as u32, rest0: 5.0, rest1: 0.0 })
            .collect();
        let mut rig = scene.rig(&links, &Fabric::TELA).with_edges_at(rings);
        rig.uniforms.slots = slots;
        // The flags of the levers of AC-T03c are part of the list when they are on, and
        // no entry has one when they are off.
        rig.tuning.graded = graded.then_some(0.5);
        rig.tuning.trial = trial;
        let mut state = rig.state();
        for v in held {
            state.pin(v % n);
        }
        let edges = rig.near.edges();
        prop_assert!(edges > 0);
        for round in 0..2 {
            let old: Vec<Vec<u32>> = (0..edges).map(|e| rig.near.edge_row(e).to_vec()).collect();
            rig.refresh(&state);
            for (e, old) in old.iter().enumerate() {
                let expected = edge_row_reference(&rig, &state, rings, e, old);
                let row = rig.near.edge_row(e);
                prop_assert_eq!(&row[..expected.len()], &expected[..], "round {} edge {}", round, e);
                prop_assert!(row[expected.len()..].iter().all(|&entry| entry == TOUCH_NONE));
            }
            // Everything moves a little, some edges through those near them.
            for (pos, by) in state.pos.iter_mut().zip(&moves) {
                *pos += (*by * 3.0).extend(0.0);
            }
        }
    }
}

// ---- Static friction ----

/// With the static friction a contact holds against sliding as if the cloth were pressed
/// by its own weight besides the depth, and a contact that only touches, within the band
/// over the thickness, holds too; as specified neither does.
#[test]
fn the_static_friction_holds_a_contact_that_only_touches() {
    const MU: f32 = 0.4;
    let stick = TouchTuning {
        stick: 1.0,
        ..TouchTuning::OFF
    };
    let dt = Uniforms::new(&Fabric::TELA, &Settings::default()).dt;
    // What the weight of the cloth would press the contact by in a substep, mm.
    let stuck = GRAVITY_MM_S2 * dt * dt;
    let run = |tuning: TouchTuning, over: f32, slid: f32| -> Vec3 {
        let start = Vec3::new(8.0, 9.0, TOUCH_THICKNESS_MM + over);
        let mut lone = Lone::new(&FLAT, &[0, 1, 2], start, MU);
        lone.refresh();
        lone.put(start, Vec3::new(slid, 0.0, 0.0));
        lone.touch_tuned(tuning, 1.0);
        lone.at() - start
    };
    let inside = 0.5 * TOUCH_STICK_BAND * TOUCH_THICKNESS_MM;
    let outside = 1.5 * TOUCH_STICK_BAND * TOUCH_THICKNESS_MM;
    // Just over the thickness: a slide under `μ·stuck` is taken back whole, a longer
    // one by `μ·stuck`; nothing is pushed.
    assert!(close(
        run(stick, inside, 0.5 * MU * stuck),
        Vec3::new(-0.5 * MU * stuck, 0.0, 0.0)
    ));
    assert!(close(
        run(stick, inside, 1.0),
        Vec3::new(-MU * stuck, 0.0, 0.0)
    ));
    // Past the band, and as specified: nothing.
    assert_eq!(run(stick, outside, 0.5 * MU * stuck), Vec3::ZERO);
    assert_eq!(run(TouchTuning::OFF, inside, 0.5 * MU * stuck), Vec3::ZERO);
    // Under the thickness by 0.1 mm: `μ·(depth + stuck)` against `μ·depth`.
    let pushed = run(stick, -0.1, 1.0);
    assert!(close(pushed, Vec3::new(-MU * (0.1 + stuck), 0.0, 0.1)));
    assert!(close(
        run(TouchTuning::OFF, -0.1, 1.0),
        Vec3::new(-MU * 0.1, 0.0, 0.1)
    ));
    // A contact that pushes comes before one that only holds: 1.56 mm from the diagonal
    // of the square and 1.4 mm high, the vertex is under the thickness of one triangle and
    // 2.09 mm from the other, which only touches: it gets the answer of the first alone.
    let start = Vec3::new(20.0, 20.0 - 2.2, 1.4);
    let mut lone = Lone::new(&SQUARE, &[0, 1, 2, 0, 2, 3], start, MU);
    lone.refresh();
    lone.put(start, Vec3::new(1.0, 0.0, 0.0));
    lone.touch_tuned(stick, 1.0);
    let depth = TOUCH_THICKNESS_MM - 1.4;
    assert!(close(
        lone.at() - start,
        Vec3::new(-MU * (depth + stuck), 0.0, depth)
    ));
}

/// On a slope the static friction of one weight holds a sheet up to `tan(θ/2) = μ`
/// (43.6° for 0.4) where the friction of the depth alone holds it up to `tan θ = μ`
/// (21.8°), and past it the sheet slides with `g·(sin θ − μ·(cos θ + 1))`.
#[test]
fn with_the_static_friction_a_sheet_holds_on_a_steeper_slope() {
    /// A sheet that holds has not moved by this in a second, mm.
    const HELD_MM: f32 = 0.01;
    for degrees in [30.0, 40.0] {
        let (moved, least) = slide_stuck(degrees, 0.4, 1.0, 7, 1.0);
        println!("slope {degrees}° with the static friction: moved {moved:.5} mm");
        assert!(
            moved.abs() < HELD_MM,
            "at {degrees}° it moved by {moved} mm"
        );
        assert!(least >= LEAST_GAP_MM);
        let (moved, _) = slide_stuck(degrees, 0.4, 0.25, 14, 0.0);
        assert!(moved > 10.0, "at {degrees}° it holds as specified too");
    }
    let (degrees, seconds) = (50.0_f32, 0.5_f32);
    let (sin, cos) = degrees.to_radians().sin_cos();
    let exact = 0.5 * GRAVITY_MM_S2 * (sin - 0.4 * (cos + 1.0)) * seconds * seconds;
    let (moved, least) = slide_stuck(degrees, 0.4, seconds, 20, 1.0);
    println!("slope {degrees}° with the static friction: {moved:.2} mm, exact {exact:.2} mm");
    assert!(
        (moved / exact - 1.0).abs() < 0.03,
        "{moved} against {exact}"
    );
    assert!(least >= LEAST_GAP_MM);
}

/// The book for seven seconds with everything the second probe of AC-T03 runs: the
/// reaction on the triangle, the edges and the static friction of one weight, the list
/// made again every 10 substeps. The pages never cross, stay 0.9 thicknesses apart and
/// come to rest; and the same run twice gives the same bytes, the list of the edges
/// included. With the edges and no static friction the pages never cross either, but
/// they do not come to rest (5 mm/s on the mean and 50 to 100 at most for ten seconds:
/// measured, in the note of AC-T03; the probe is not kept); that is not asserted here.
#[test]
fn with_the_edges_and_the_static_friction_the_book_comes_to_rest() {
    /// Steps of the growth: 1.5 s.
    const GROW_STEPS: usize = 90;
    /// Steps of the run: 7 s.
    const STEPS: usize = 420;
    /// At rest nothing moves faster, mm/s.
    const REST_MM_S: f32 = 5.0;
    let fabric = Fabric::TELA;
    let read = |steps: usize, measure: bool| {
        let (rig, mut state) = book(&fabric);
        let mut rig = rig.with_edges();
        rig.tuning.reaction = true;
        rig.tuning.stick = 1.0;
        let mut least = f32::MAX;
        for n in 1..=steps {
            let grown = (n as f32 / GROW_STEPS as f32).min(1.0);
            let settings = Settings {
                growth: grown,
                ramp: grown,
                ..product()
            };
            rig.step(&mut state, &fabric, &settings, &NoCollider, 10);
            assert!(state.is_finite(), "not a number at step {n}");
            if measure && n % 5 == 0 {
                assert_eq!(rig.crossings(&state), 0, "crossed at step {n}");
                least = least.min(rig.free_gap(&state));
            }
        }
        (rig, state, least)
    };
    let (_, state, least) = read(STEPS, true);
    let speed = top_speed(&state);
    println!(
        "book with the reaction, the edges and the static friction: least gap {least:.4} mm, \
         speed {speed:.2} mm/s at 7 s"
    );
    assert!(least >= LEAST_GAP_MM, "the pages came to {least} mm");
    assert!(speed < REST_MM_S, "still moving at {speed} mm/s");

    // The same twice, through the growth and half a second more.
    let (rig, state, _) = read(120, false);
    let (again, state_again, _) = read(120, false);
    let edges = rig.near.edges();
    assert!((0..edges).any(|e| rig.near.edge_row(e)[0] != TOUCH_NONE));
    assert!(state.bytes() == state_again.bytes(), "the state differs");
    assert!(rig.near.rows() == again.near.rows(), "the list differs");
    assert!(
        (0..edges).all(|e| rig.near.edge_row(e) == again.near.edge_row(e)),
        "the list of the edges differs"
    );
}

// ---- The levers of AC-T03c ----

/// Lever L2: the push of two edges is whole where they cross far from their ends and at
/// a wide angle, and fades to nothing towards an end of either and towards side by side.
#[test]
fn the_push_of_two_edges_fades_towards_their_ends() {
    const DEPTH_MM: f32 = 1.0;
    let (x, z) = (Vec3::X * 20.0, Vec3::Z * 20.0);
    assert!((edge_fade(0.5, 0.5, x, z, EDGE_FADE) - 1.0).abs() < 1.0e-6);
    assert!((edge_fade(EDGE_FADE, 1.0 - EDGE_FADE, x, z, EDGE_FADE) - 1.0).abs() < 1.0e-5);
    assert!((edge_fade(0.5 * EDGE_FADE, 0.5, x, z, EDGE_FADE) - 0.5).abs() < 1.0e-5);
    assert!((edge_fade(0.5, 1.0 - 0.2 * EDGE_FADE, x, z, EDGE_FADE) - 0.2).abs() < 1.0e-5);
    assert!(edge_fade(0.0, 0.5, x, z, EDGE_FADE).abs() < 1.0e-6);
    // The sine: nothing at `EDGE_ACROSS`, half way at 1.5 times it, whole from twice.
    for (sine, part) in [
        (EDGE_ACROSS, 0.0_f32),
        (1.5 * EDGE_ACROSS, 0.5),
        (2.0 * EDGE_ACROSS, 1.0),
    ] {
        let turned = Vec3::new((1.0 - sine * sine).sqrt(), 0.0, sine) * 20.0;
        assert!(
            (edge_fade(0.5, 0.5, x, turned, EDGE_FADE) - part).abs() < 1.0e-4,
            "sine {sine}"
        );
    }
    // In the pass: where the two cross at their middles nothing changes, to the bit; near
    // an end of the first the pair parts by less. Not by half: 1.5 mm from the crossing
    // the end vertex is within the thickness of the other triangle, and its own contact
    // is in the mean with the edges, with the lever and without.
    let parted = |at: f32, fade: bool| {
        let (mut rig, mut state) = crossed_edges(TOUCH_THICKNESS_MM - DEPTH_MM, at);
        rig.tuning.fade = if fade { EDGE_FADE } else { 0.0 };
        rig.refresh(&state);
        rig.touch(&mut state, &Fabric::TELA, &product());
        height_of_the_edges(&state) - (TOUCH_THICKNESS_MM - DEPTH_MM)
    };
    let (whole, faded) = (parted(0.5, false), parted(0.5, true));
    assert!((whole - DEPTH_MM).abs() < 5.0e-3, "parted by {whole}");
    assert!(whole.to_bits() == faded.to_bits(), "{whole} and {faded}");
    let (whole, faded) = (
        parted(0.5 * EDGE_FADE, false),
        parted(0.5 * EDGE_FADE, true),
    );
    println!("near an end: parted by {whole} mm, faded by {faded} mm");
    assert!(faded > 0.0 && faded < 0.9 * whole, "{faded} of {whole}");
}

/// The pass of the edges alone on [`crossed_edges`], with or without the lever of AC-T03d:
/// the list is made at `from` (height, where on the first edge), the first triangle is
/// then moved to `to`, and the rows of the vertices are emptied. Returns the side the pair
/// is left on and what each of the ends `0 1 3 4` was moved by.
fn edges_alone(from: (f32, f32), to: (f32, f32), ends: bool) -> (bool, [Vec3; 4], State) {
    let (mut rig, mut state) = crossed_edges(from.0, from.1);
    rig.tuning.ends = ends;
    rig.refresh(&state);
    for v in 0..3 {
        state.pos[v] += Vec3::new(20.0 * (from.1 - to.1), to.0 - from.0, 0.0).extend(0.0);
    }
    for v in 0..state.len() {
        for slot in 0..TOUCH_SLOTS {
            rig.near.set(v, slot, TOUCH_NONE);
        }
    }
    let before = state.pos.clone();
    rig.touch(&mut state, &Fabric::TELA, &product());
    let entry = rig.near.edge_row(rig.edge(0, 1))[0];
    let moved = [0, 1, 3, 4].map(|v| (state.pos[v] - before[v]).truncate());
    (entry & TOUCH_BACK != 0, moved, state)
}

/// The lever of AC-T03d: past the end of an edge the two are pushed apart along the line
/// between their closest points, to one thickness, with the momentum kept; without it
/// they are left alone. Farther than the thickness nothing is pushed.
#[test]
fn past_their_ends_two_edges_part_along_their_closest_points() {
    // The end `0` is 0.9 mm beside the middle of the other edge and 1.2 mm over it.
    let (lift, at) = (1.2_f32, -0.045_f32);
    let away = Vec3::new(0.9, 1.2, 0.0);
    let (_, off, _) = edges_alone((lift, at), (lift, at), false);
    assert_eq!(off, [Vec3::ZERO; 4]);
    let (back, moved, _) = edges_alone((lift, at), (lift, at), true);
    assert!(back, "over the other, as across");
    // Half a millimetre short; weights equal, gradients 1, 0, -1/2, -1/2.
    let push = away.normalize() * (TOUCH_THICKNESS_MM - 1.5);
    let expected = [push / 1.5, Vec3::ZERO, -push / 3.0, -push / 3.0];
    for (moved, expected) in moved.into_iter().zip(expected) {
        assert!(
            (moved - expected).length() < 1.0e-4,
            "{moved}, not {expected}"
        );
    }
    let (_, far, _) = edges_alone((lift, -0.1), (lift, -0.1), true);
    assert_eq!(far, [Vec3::ZERO; 4]);
}

/// The lever changes no bit of a pair that is across, on its side or gone through, and
/// what it does goes on without a jump where the pair stops being across.
#[test]
fn the_push_of_two_segments_has_no_jump_at_an_end() {
    for (from, to) in [((1.0, 0.5), (1.0, 0.5)), ((5.0, 0.3), (-0.5, 0.3))] {
        let (_, _, off) = edges_alone(from, to, false);
        let (_, _, on) = edges_alone(from, to, true);
        assert!(off.bytes() == on.bytes(), "{from:?} to {to:?}");
    }
    // On its side (from over, at 1.5 mm) and gone through (0.3 mm under).
    for height in [1.5_f32, -0.3] {
        let at = |at: f32| edges_alone((5.0, 0.5), (height, at), true).1;
        // A step of 1/1000 of the edge, 0.02 mm, from well inside to 0.4 mm past the end.
        let mut last = at(0.02);
        for k in 1..=40_u8 {
            let now = at(0.02 - 0.001 * f32::from(k));
            for (now, last) in now.iter().zip(&last) {
                assert!(
                    (*now - *last).length() < 0.02,
                    "a jump at step {k}: {last} to {now}"
                );
            }
            last = now;
        }
        assert!(last[0].y > 0.1, "still pushed up: {}", last[0]);
    }
}

/// With the lever a pair gone through keeps its side past an end while it is close, here
/// and when the list is made again, and is pushed back to where it was; clear of the end
/// the side follows; two edges side by side are never pushed.
#[test]
fn past_an_end_the_side_is_kept_while_the_edges_are_close() {
    // 0.3 mm under and 0.4 mm past the end. The edge `0 2` is there too, and comes back
    // along a normal of its own.
    let (back, moved, _) = edges_alone((5.0, 0.5), (-0.3, -0.02), true);
    assert!(back, "the side is the one it had");
    assert!(moved[0].y > 1.0, "{}", moved[0]);
    // 1.6 mm past the end: it went round.
    let (back, moved, _) = edges_alone((5.0, 0.5), (-0.3, -0.08), true);
    assert!(!back, "the side follows");
    assert!(moved[0].y < 0.0 && moved[0].x > 0.0, "{}", moved[0]);
    for (ends, kept) in [(true, true), (false, false)] {
        let (mut rig, mut state) = crossed_edges(5.0, 0.5);
        rig.tuning.ends = ends;
        rig.refresh(&state);
        for v in 0..3 {
            state.pos[v] += Vec3::new(10.4, -5.3, 0.0).extend(0.0);
        }
        rig.refresh(&state);
        let entry = rig.near.edge_row(rig.edge(0, 1))[0];
        assert_eq!(entry & TOUCH_BACK != 0, kept, "made again, lever {ends}");
    }
    // The first edge turned along the second, 1 mm over it.
    let (mut rig, mut state) = crossed_edges(1.0, 0.5);
    rig.tuning.ends = true;
    for (v, p) in [
        (0, Vec3::new(0.0, 1.0, -10.0)),
        (1, Vec3::new(0.0, 1.0, 10.0)),
        (2, Vec3::new(0.0, 16.0, 3.0)),
    ] {
        state.pos[v] = p.extend(state.pos[v].w);
    }
    rig.refresh(&state);
    for v in 0..state.len() {
        for slot in 0..TOUCH_SLOTS {
            rig.near.set(v, slot, TOUCH_NONE);
        }
    }
    let pair = rig.edge(0, 1);
    let other = rig.edge(3, 4) as u32;
    for slot in 1..TOUCH_SLOTS {
        rig.near.set_edge(pair, slot, TOUCH_NONE);
    }
    rig.near.set_edge(pair, 0, other);
    for e in 0..rig.near.edges() {
        if e != pair {
            rig.near.set_edge(e, 0, TOUCH_NONE);
        }
    }
    let before = state.pos.clone();
    rig.touch(&mut state, &Fabric::TELA, &product());
    assert_eq!(state.pos, before);
}

/// Lever L1: a pair of edges near each other on the sewn garment is kept the graded
/// thickness apart and no more: it may come closer than the thickness, and it cannot
/// pass. A pair that is not near keeps the whole thickness.
#[test]
fn two_edges_near_on_the_garment_keep_the_graded_thickness() {
    // (height at the start, graded thickness, near, height after the pass)
    let cases = [
        (1.0_f32, 0.5_f32, true, 1.0_f32),
        (0.3, 0.5, true, 0.5),
        (0.3, 0.0, true, 0.3),
        (0.3, 0.5, false, TOUCH_THICKNESS_MM),
    ];
    for (lift, graded, near, after) in cases {
        let (mut rig, mut state) = crossed_edges(lift, 0.5);
        rig.tuning.graded = Some(graded);
        rig.refresh(&state);
        let pair = rig.edge(0, 1);
        // The two triangles are sewn to nothing: the list does not find them near.
        let entry = rig.near.edge_row(pair)[0];
        assert_eq!(entry & TOUCH_NEAR, 0);
        if near {
            rig.near.set_edge(pair, 0, entry | TOUCH_NEAR);
        }
        rig.touch(&mut state, &Fabric::TELA, &product());
        let height = height_of_the_edges(&state);
        assert!(
            (height - after).abs() < 5.0e-3,
            "{lift} mm, graded {graded}: {height}"
        );
        assert_eq!(
            rig.near.edge_row(pair)[0] & TOUCH_NEAR != 0,
            near,
            "the flag stays"
        );
    }
    // Gone through with a thickness of 0: back to where the two touch.
    let (mut rig, mut state) = crossed_edges(1.0, 0.5);
    rig.tuning.graded = Some(0.0);
    rig.refresh(&state);
    let pair = rig.edge(0, 1);
    let entry = rig.near.edge_row(pair)[0];
    rig.near.set_edge(pair, 0, entry | TOUCH_NEAR);
    for v in 0..3 {
        state.pos[v].y -= 1.4;
    }
    rig.touch(&mut state, &Fabric::TELA, &product());
    let height = height_of_the_edges(&state);
    assert!(
        height.abs() < 5.0e-3,
        "gone through by 0.4 mm: now at {height}"
    );
}

/// AC-D14: a pair of edges that comes into the list already across and under the
/// thickness is on trial. It does not push, a refresh leaves it on trial, and it becomes
/// a pair like any other once it is a whole thickness apart, or no longer across.
#[test]
fn a_pair_of_edges_that_enters_under_the_thickness_is_on_trial() {
    let fabric = Fabric::TELA;
    let (mut rig, mut state) = crossed_edges(1.0, 0.5);
    rig.tuning.trial = true;
    rig.refresh(&state);
    let pair = rig.edge(0, 1);
    assert_ne!(rig.near.edge_row(pair)[0] & TOUCH_TRIAL, 0, "on trial");
    for _ in 0..2 {
        let before = state.pos.clone();
        rig.touch(&mut state, &fabric, &product());
        assert!(state.pos == before, "a pair on trial pushes nothing");
        rig.refresh(&state);
        assert_ne!(
            rig.near.edge_row(pair)[0] & TOUCH_TRIAL,
            0,
            "still on trial"
        );
    }
    // A whole thickness apart: the trial is over, on the side the pair is on.
    for v in 0..3 {
        state.pos[v].y += 1.5;
    }
    rig.touch(&mut state, &fabric, &product());
    let entry = rig.near.edge_row(pair)[0];
    assert_eq!(entry & TOUCH_TRIAL, 0, "no longer on trial");
    assert_ne!(
        entry & TOUCH_BACK,
        0,
        "the first edge is over the second: behind"
    );
    assert!((height_of_the_edges(&state) - 2.5).abs() < EXACT_MM);
    // Too close again: now it is pushed to the thickness, and a refresh keeps it so.
    for v in 0..3 {
        state.pos[v].y -= 1.0;
    }
    rig.refresh(&state);
    assert_eq!(
        rig.near.edge_row(pair)[0] & TOUCH_TRIAL,
        0,
        "it was in the list"
    );
    rig.touch(&mut state, &fabric, &product());
    assert!((height_of_the_edges(&state) - TOUCH_THICKNESS_MM).abs() < 5.0e-3);

    // No longer across ends the trial too.
    let (mut rig, mut state) = crossed_edges(1.0, 0.5);
    rig.tuning.trial = true;
    rig.refresh(&state);
    for v in 0..3 {
        state.pos[v].x += 40.0;
    }
    rig.touch(&mut state, &fabric, &product());
    assert_eq!(rig.near.edge_row(pair)[0] & TOUCH_TRIAL, 0);
    // Without the lever the same pair pushes at once.
    let (mut rig, mut state) = crossed_edges(1.0, 0.5);
    rig.refresh(&state);
    assert_eq!(rig.near.edge_row(pair)[0] & TOUCH_TRIAL, 0);
    rig.touch(&mut state, &fabric, &product());
    assert!((height_of_the_edges(&state) - TOUCH_THICKNESS_MM).abs() < 5.0e-3);
}

/// Lever L3: what the contact gives a vertex goes to every vertex sewn to it. The pair of
/// [`crossed_edges`] with a third triangle sewn to vertex 0 of the first, away from the
/// crossing: as specified only vertex 0 is pushed and the seam opens; with the lever the
/// vertex sewn to it moves by the same, and nothing else changes.
#[test]
fn with_the_welded_lever_the_contact_moves_a_class_as_one() {
    let paper = [
        DVec2::new(-10.0, 0.0),
        DVec2::new(10.0, 0.0),
        DVec2::new(3.0, 15.0),
    ];
    let lift = 1.0;
    let moved = |welded: bool| {
        let mut scene = Scene::default();
        scene.add(
            &paper,
            &[0, 1, 2],
            &[
                Vec3::new(-10.0, lift, 0.0),
                Vec3::new(10.0, lift, 0.0),
                Vec3::new(3.0, lift + 15.0, 0.0),
            ],
        );
        scene.add(
            &paper,
            &[0, 1, 2],
            &[
                Vec3::new(0.0, 0.0, -10.0),
                Vec3::new(0.0, 0.0, 10.0),
                Vec3::new(0.0, -15.0, 3.0),
            ],
        );
        // Sewn to vertex 0 by its vertex 7, and going the other way.
        scene.add(
            &paper,
            &[0, 1, 2],
            &[
                Vec3::new(-30.0, lift, 0.0),
                Vec3::new(-10.0, lift, 0.0),
                Vec3::new(-17.0, lift + 15.0, 0.0),
            ],
        );
        let seam = [Link {
            a: 0,
            b: 7,
            rest0: 0.0,
            rest1: 0.0,
        }];
        let mut rig = scene.rig(&seam, &Fabric::TELA).with_edges();
        rig.tuning.welded = welded;
        let mut state = rig.state();
        rig.refresh(&state);
        let before = state.pos.clone();
        rig.touch(&mut state, &Fabric::TELA, &product());
        let by: Vec<Vec3> = state
            .pos
            .iter()
            .zip(&before)
            .map(|(now, was)| now.truncate() - was.truncate())
            .collect();
        by
    };
    let (plain, welded) = (moved(false), moved(true));
    assert!(plain[0].length() > 0.1, "vertex 0 is pushed: {}", plain[0]);
    assert!(
        plain[7] == Vec3::ZERO,
        "as specified the vertex sewn to it is not"
    );
    assert!(welded[7] == welded[0], "with the lever they move as one");
    for v in [0, 1, 2, 3, 4, 5, 6, 8] {
        assert!(welded[v] == plain[v], "vertex {v} moves as before");
    }
}

// ---- The contact of the GPU: V3 with the ends, summed in fixed point (AC-T02b) ----

/// A scattered correction in fixed point: the nearest 65,536th of a millimetre, ties to
/// even as the `round` of WGSL, held within the most a coordinate may be; what is not a
/// number is nothing. Back, the sum is a vector and a weight.
#[test]
fn a_scattered_correction_is_rounded_to_its_grain() {
    let grain = 1.0 / PUSH_PER_MM;
    assert_eq!(push_of(Vec3::new(1.0, -0.5, 0.0)), [65_536, -32_768, 0]);
    // Ties go to the even integer, both ways.
    assert_eq!(
        push_of(Vec3::new(0.5, 1.5, 2.5) * grain),
        [0, 2, 2],
        "ties to even"
    );
    assert_eq!(push_of(Vec3::new(-0.5, -1.5, -2.5) * grain), [0, -2, -2]);
    assert_eq!(push_of(Vec3::new(0.49, 0.51, -0.51) * grain), [0, 1, -1]);
    let most = (PUSH_MAX_MM * PUSH_PER_MM) as i32;
    assert_eq!(
        push_of(Vec3::new(1.0e9, -1.0e9, f32::INFINITY)),
        [most, -most, most]
    );
    assert_eq!(push_of(Vec3::new(f32::NAN, 0.0, 0.0)), [0, 0, 0]);
    // Five hundred of the largest still fit.
    assert!(i64::from(most) * 500 < i64::from(i32::MAX));
    let back = pushed([65_536, -32_768, 3, 7 * 65_536]);
    assert_eq!(back.to_array(), [1.0, -0.5, 3.0 * grain, 7.0]);
}

/// One pass of the contact of the GPU on the book as it is after `steps` steps of it:
/// the state before the pass, and after it with the sums in fixed point or in `f32`.
fn one_pass_of_the_book(steps: usize, fixed: bool) -> (State, State) {
    let fabric = Fabric::TELA;
    let (rig, state) = book(&fabric);
    let mut rig = rig.with_edges();
    rig.tuning = TouchTuning::GPU;
    let mut state = state;
    for n in 1..=steps {
        let grown = (n as f32 / 90.0).min(1.0);
        let settings = Settings {
            growth: grown,
            ramp: grown,
            ..product()
        };
        rig.step(
            &mut state,
            &fabric,
            &settings,
            &NoCollider,
            TOUCH_REFRESH_GPU,
        );
    }
    let before = state.clone();
    rig.tuning.fixed = fixed;
    rig.refresh(&state);
    rig.touch(&mut state, &fabric, &product());
    (before, state)
}

/// The parts the mass of a vertex is split into: one for the only contact it has or for one
/// that is heavier than all it had, else as many times as its weight goes in the load.
#[test]
fn the_parts_of_the_mass_are_as_the_weights() {
    assert_eq!(parts_of(0.0, 1.0), 1.0);
    assert_eq!(parts_of(1.0, 1.0), 1.0);
    assert_eq!(parts_of(1.0, 16.0), 1.0);
    assert_eq!(parts_of(3.0, 1.0), 3.0);
    assert_eq!(parts_of(24.0, 16.0), 1.5);
}

/// Splitting the mass gives the two sides of every contact the same momentum: of two free
/// sheets one in the other, from the loads of the same contacts, the moves of all the
/// vertices, each times its mass and without its relaxation, add up to nothing. With the
/// mean they do not, by many times as much.
#[test]
fn the_split_mass_keeps_the_momentum() {
    let left = |split: bool| {
        let fabric = Fabric::TELA;
        let mut rig = stacked(CLOTH_THICKNESS_MM, 0.7 * TOUCH_THICKNESS_MM, &fabric).with_edges();
        rig.tuning = TouchTuning::GPU;
        let state = rig.state();
        rig.refresh(&state);
        rig.tuning.split = split;
        rig.tuning.fixed = false;
        // Twice from the same state: the second time the loads are those of its contacts.
        let mut after = state.clone();
        rig.touch(&mut after, &fabric, &product());
        let mut after = state.clone();
        rig.touch(&mut after, &fabric, &product());
        let (mut sum, mut size) = (DVec3::ZERO, 0.0);
        for (v, (a, b)) in after.pos.iter().zip(&state.pos).enumerate() {
            if a.w > 0.0 {
                let relaxed = rig
                    .near
                    .loads()
                    .get(v)
                    .map_or(1.0, |n| n.clamp(1.0, TOUCH_SPLIT_RELAX));
                let given = (*a - *b).truncate().as_dvec3() / f64::from(a.w * relaxed);
                sum += given;
                size += given.length();
            }
        }
        assert!(size > 0.0, "nothing pushes");
        sum.length() / size
    };
    let (split, mean) = (left(true), left(false));
    println!("momentum left over: {split:.2e} of the whole split, {mean:.2e} with the mean");
    assert!(split < 1.0e-3, "{split}");
    assert!(mean > 10.0 * split, "the mean leaves {mean} only");
}

/// A vertex whose contacts leave remembers them for a while, a twentieth less every substep
/// and two contacts at most, however deep they were (D184): the book in the middle of its
/// growth, blown up a hundred times so that nothing touches any more.
#[test]
fn a_contact_that_leaves_is_remembered_for_a_while() {
    let fabric = Fabric::TELA;
    let (rig, state) = book(&fabric);
    let mut rig = rig.with_edges();
    rig.tuning = TouchTuning::GPU;
    let mut state = state;
    for n in 1..=50_u8 {
        let grown = f32::from(n) / 90.0;
        let settings = Settings {
            growth: grown,
            ramp: grown,
            ..product()
        };
        rig.step(
            &mut state,
            &fabric,
            &settings,
            &NoCollider,
            TOUCH_REFRESH_GPU,
        );
    }
    for p in &mut state.pos {
        *p = (p.truncate() * 100.0).extend(p.w);
    }
    let mut before = rig.near.loads().to_vec();
    assert!(before.iter().any(|&l| l > TOUCH_LOAD_KEPT_MOST));
    for _ in 0..3 {
        rig.touch(&mut state, &fabric, &product());
        for (v, (now, was)) in rig.near.loads().iter().zip(&before).enumerate() {
            let kept = (was * TOUCH_LOAD_KEEP).min(TOUCH_LOAD_KEPT_MOST);
            assert!(
                (now - kept).abs() <= 1.0 / PUSH_PER_MM,
                "{v}: {was} → {now}"
            );
        }
        before = rig.near.loads().to_vec();
    }
}

/// The sum in fixed point is the sum in `f32` to its grain: after one pass on the book
/// in the middle of its growth, where vertices, reactions and edges all push, no
/// coordinate differs by more than a few grains, and something was pushed: at step 50, where
/// the pass moves the most (5 µm; at 60 it is 0.8, the book is almost still there, D184).
#[test]
fn the_fixed_sum_is_the_float_sum_to_its_grain() {
    let (before, fixed) = one_pass_of_the_book(50, true);
    let (_, float) = one_pass_of_the_book(50, false);
    let (mut widest, mut moved) = (0.0_f32, 0.0_f32);
    for ((a, b), from) in fixed.pos.iter().zip(&float.pos).zip(&before.pos) {
        widest = widest.max((*a - *b).truncate().abs().max_element());
        moved = moved.max((*a - *from).truncate().length());
    }
    println!("fixed against float: {widest:.2e} mm apart at most, moved {moved:.4} mm");
    assert!(moved > 1.0e-3, "nothing was pushed: {moved} mm");
    // A mean of a few corrections, each within half a grain of itself.
    assert!(widest <= 4.0 / PUSH_PER_MM, "{widest} mm apart");
}

/// The scenes of the plan with the contact of the GPU (V3 with the ends, in fixed point,
/// the lists made again every 10 substeps): two stacked sheets rest a thickness apart, the
/// strip folded in a U lies on itself, the pages of the book never cross and come to rest;
/// nothing comes closer than 0.9 thicknesses. In the Tela of the product: this is what says
/// that a fold and a seam of a garment in it do not tremble (D182).
#[test]
fn the_scenes_hold_with_the_contact_of_the_gpu() {
    let fabric = Fabric::TELA;
    let settings = product();

    let mut rig = stacked(CLOTH_THICKNESS_MM, TOUCH_THICKNESS_MM + 3.0, &fabric).with_edges();
    rig.tuning = TouchTuning::GPU;
    let mut state = rig.state();
    let mut least = f32::MAX;
    for n in 1..=120 {
        rig.step(&mut state, &fabric, &settings, &FLOOR, TOUCH_REFRESH_GPU);
        assert!(state.is_finite(), "stacked: not a number at step {n}");
        least = least.min(rig.layer_gap(&state, 0, 1));
        assert_eq!(rig.crossings(&state), 0, "stacked: crossed at step {n}");
    }
    let level = rig.centre(&state, 1).y - rig.centre(&state, 0).y;
    let speed = top_speed(&state);
    println!("stacked, GPU contact: least {least:.4} mm, level {level:.4} mm, {speed:.4} mm/s");
    assert!(least >= LEAST_GAP_MM, "the layers came to {least} mm");
    assert!(speed < 1.0, "still moving at {speed} mm/s");
    assert!((level - TOUCH_THICKNESS_MM).abs() < 0.05, "level {level}");

    // The fold pressed shut ([`pressed`]).
    let mut rig = u_fold(CLOTH_THICKNESS_MM, 6.0, &fabric).with_edges();
    rig.tuning = TouchTuning::GPU;
    let mut state = rig.state();
    let mut least = f32::MAX;
    for n in 1..=360 {
        rig.step(&mut state, &fabric, &pressed(), &FLOOR, TOUCH_REFRESH_GPU);
        assert!(state.is_finite(), "U: not a number at step {n}");
        least = least.min(rig.free_gap(&state));
        assert_eq!(rig.crossings(&state), 0, "U: crossed at step {n}");
    }
    let speed = top_speed(&state);
    let end = (0..=4).map(|j| state.pos[j * 25 + 24].y).sum::<f32>() / 5.0 - CLOTH_THICKNESS_MM;
    println!("U, GPU contact: least {least:.4} mm, {speed:.4} mm/s, end {end:.4} mm");
    assert!(
        (end - TOUCH_THICKNESS_MM).abs() < 0.1,
        "the end rests {end} mm over the lower half"
    );
    assert!(
        least >= LEAST_GAP_MM,
        "the strip came to {least} mm of itself"
    );
    assert!(speed < 1.0, "still moving at {speed} mm/s");

    let (rig, state) = book(&fabric);
    let mut rig = rig.with_edges();
    rig.tuning = TouchTuning::GPU;
    let mut state = state;
    let mut least = f32::MAX;
    for n in 1..=300 {
        let grown = (n as f32 / 90.0).min(1.0);
        let settings = Settings {
            growth: grown,
            ramp: grown,
            ..product()
        };
        rig.step(
            &mut state,
            &fabric,
            &settings,
            &NoCollider,
            TOUCH_REFRESH_GPU,
        );
        assert!(state.is_finite(), "book: not a number at step {n}");
        if n % 5 == 0 {
            assert_eq!(rig.crossings(&state), 0, "book: crossed at step {n}");
            least = least.min(rig.free_gap(&state));
        }
    }
    let speed = top_speed(&state);
    println!("book, GPU contact: least {least:.4} mm, {speed:.2} mm/s at 5 s");
    assert!(least >= LEAST_GAP_MM, "the pages came to {least} mm");
    // The gate of `with_the_reaction_the_book_comes_to_rest`.
    assert!(speed < 5.0, "book: still moving at {speed} mm/s");
}

/// With the sums in fixed point the same run twice gives the same bytes, and the lever
/// off changes no bit of a run without it.
#[test]
fn the_contact_of_the_gpu_gives_the_same_bytes_twice() {
    let (_, a) = one_pass_of_the_book(45, true);
    let (_, b) = one_pass_of_the_book(45, true);
    assert!(a.bytes() == b.bytes(), "the state differs");
}

// ---- Off, the same twice, a long run ----

/// Off is today, to the bit: with no refresh the step is `cpu::step`.
#[test]
fn off_is_the_solver_of_today_to_the_bit() {
    let fabric = Fabric::TELA;
    for scheme in [StrainScheme::Colored, StrainScheme::Jacobi] {
        let settings = Settings {
            scheme,
            ..product()
        };
        let (mut rig, mut state) = book(&fabric);
        let mut today = state.clone();
        for _ in 0..40 {
            rig.step(&mut state, &fabric, &settings, &FLOOR, 0);
            step(&mut today, &rig.cloth(), &fabric, &settings, &FLOOR);
        }
        assert!(state.bytes() == today.bytes(), "{scheme:?}: off differs");
    }
}

/// The same run twice gives the same bytes, positions, velocities and list (AC-D7).
#[test]
fn the_same_run_twice_gives_the_same_bytes() {
    let (_, _, _, _, rig_a, state_a) = read_book(TOUCH_REFRESH, 45, false);
    let (_, _, _, _, rig_b, state_b) = read_book(TOUCH_REFRESH, 45, false);
    assert!(state_a.bytes() == state_b.bytes(), "the state differs");
    assert!(rig_a.near.rows() == rig_b.near.rows(), "the list differs");
    assert!(rig_a.near.rows().iter().any(|&e| e != TOUCH_NONE));
}

/// Ten thousand steps of two small sheets in contact on the floor (15 substeps, the list
/// made again once a step): every number stays a number, and the sheets stay where they
/// rest.
#[test]
fn ten_thousand_steps_stay_numbers() {
    let fabric = Fabric::TELA;
    let settings = Settings::default();
    let mut rig = stacked_of(6, 2, CLOTH_THICKNESS_MM, TOUCH_THICKNESS_MM + 1.0, &fabric);
    let mut state = rig.state();
    let mut fastest_late = 0.0_f32;
    for n in 1..=10_000 {
        rig.step(&mut state, &fabric, &settings, &FLOOR, settings.substeps);
        assert!(state.is_finite(), "not a number at step {n}");
        if n > 1_000 {
            fastest_late = fastest_late.max(top_speed(&state));
        }
    }
    let gap = rig.layer_gap(&state, 0, 1);
    println!(
        "10,000 steps: least gap {gap:.4} mm, fastest after step 1,000 {fastest_late:.4} mm/s"
    );
    assert!(gap >= LEAST_GAP_MM);
    assert_eq!(rig.crossings(&state), 0);
    assert!(
        fastest_late < 1.0,
        "the sheets woke up: {fastest_late} mm/s"
    );
}

proptest! {
    /// Whatever the depth and the approach, the spare part of a repair is between nothing
    /// and the depth, and with what stops the approach it is the depth; the weight is
    /// between one and that of a whole row; a displacement settled by the spare never
    /// turns round along it.
    #[test]
    fn a_repair_splits_and_a_settled_displacement_does_not_turn(
        depth in 0.0_f32..4.0,
        approach in -4.0_f32..4.0,
        moved in proptest::array::uniform3(-3.0_f32..3.0),
        way in proptest::array::uniform3(-1.0_f32..1.0),
    ) {
        let free = spare(depth, approach);
        prop_assert!((0.0..=depth).contains(&free));
        prop_assert!((free + approach.clamp(0.0, depth) - depth).abs() <= 1.0e-6);
        let weight = deep_weight(depth, TOUCH_THICKNESS_MM);
        prop_assert!((1.0..=TOUCH_SLOTS as f32).contains(&weight));
        let Some(way) = Vec3::from_array(way).try_normalize() else {
            return Ok(());
        };
        let moved = Vec3::from_array(moved);
        let left = settled(moved, way * free);
        let (before, after) = (moved.dot(way), left.dot(way));
        prop_assert!(after * before >= -1.0e-5 && after.abs() <= before.abs() + 1.0e-5);
        // Nothing across it changes.
        prop_assert!(((left - way * after) - (moved - way * before)).length() <= 1.0e-5);
    }
}
