//! Tests of the surface with ease (task M3-T30, decision D53; the criteria are those of
//! `docs/plans/M3-d.md`, section 2):
//!
//! 1. at ease 0 the surface is the form, to the bit;
//! 2. symmetric: the ease of a form that is its own mirror image is its own mirror image,
//!    to the bit;
//! 3. no folds: no wearable face of the nine sizes is turned over, at any ease of the
//!    slider; nor at the ends of the measurement sliders, nor on bodies anywhere inside the
//!    limits of the fit;
//! 4. the girths grow by what the ease promises: bust, waist and hips by `2π · ease`,
//!    within the bounds measured;
//! 5. nested: the lift of every vertex grows with the ease, never by more than the ease
//!    does, changes by a quarter of an edge at most along it, and keeps the surface clear
//!    of the form;
//! 6. known solutions: a sphere, two plates that face each other, a crease, a detail finer
//!    than the ease;
//! 7. held at the waist (M8, `docs/plans/M8-agio-vita.md`): nothing changes from the hips
//!    down nor with a hold that does not bind; the waist gains the girth it is held to;
//!    and 2, 3 and 5 hold as without.
//!
//! Then what holds for the functions as such: the same bytes whatever the workspace did
//! before, no panic on a body that is not one, and what a slider up to 35 mm would give
//! (measured for the plan, which decides whether to offer it).

#![cfg(feature = "body")]
// Exact comparisons are the point; a, b, c, e, p, v, w are the usual names.
#![allow(clippy::float_cmp, clippy::many_single_char_names)]

use std::f64::consts::TAU;
use std::sync::LazyLock;

use glam::Vec3A;
use mou_mesh::body::{
    BodyAsset, EASE_MAX_MM, EASE_ROOM_CLEAR, EASE_ROOM_SHARE, EASE_SLOPE, EaseField,
    EaseFieldStats, EaseStats, EaseWorkspace, Fitter, FormStencil, FormWorkspace, LandmarkKey,
    MeasureKey, MirrorMap, MorphWeights, RefLineKey, SIZES_IT, TargetAxis, WEIGHT_LIMITS,
    WaistHold, apply_ease, apply_ease_held, apply_form, apply_morph,
};
use mou_mesh::shapes::{self, ICOSPHERE_RADIUS_MM};
use mou_mesh::{Bvh, Topology, VertexId, vertex_normals};
use proptest::prelude::*;

/// The asset under version control.
const ASSET: &[u8] = include_bytes!("../../../assets/body/female-v1.moubody");

static BODY: LazyLock<BodyAsset> =
    LazyLock::new(|| BodyAsset::decode(ASSET).expect("the versioned asset decodes"));

static STENCIL: LazyLock<FormStencil> =
    LazyLock::new(|| FormStencil::new(&BODY).expect("the body has a form"));

/// The forms of the nine sizes: what the garments are traced on without ease.
static FORMS: LazyLock<Vec<(u32, Vec<Vec3A>)>> = LazyLock::new(|| {
    let mut fitter = Fitter::new(&BODY);
    let rows = SIZES_IT.iter();
    rows.map(|row| {
        let mut weights = MorphWeights::zero();
        assert!(fitter.fit(&row.measurements(), &mut weights).converged);
        (row.size, form_of(&weights))
    })
    .collect()
});

/// Per vertex of the body: whether a wearable face (trunk, legs, arms) has it.
static WEARABLE: LazyLock<Vec<bool>> = LazyLock::new(|| {
    let mut wearable = vec![false; BODY.neutral.len()];
    let faces = BODY.topology.triangles().iter().zip(&BODY.zones);
    for (tri, _) in faces.filter(|(_, zone)| zone.is_wearable()) {
        for &v in tri {
            wearable[v as usize] = true;
        }
    }
    wearable
});

// ---------------------------------------------------------------------------
// Bounds. Each says what was measured.
// ---------------------------------------------------------------------------

/// The eases of the chips (plan M3-d): "Aderente", "Giusta", "Comoda".
const CHIPS_MM: [f32; 3] = [5.0, 10.0, 20.0];

/// Property 3: area the ease may turn over on a size, mm², at every ease of the slider.
/// Measured: 0 at the nine sizes. (Without the fourth step of the field: 0 at 5 mm, 92 at
/// 10 mm, 174 at 20 mm, at the bottom of crotch and armpit, at the bust point and in the
/// crease of the elbow.)
const FOLDED_MM2: f32 = 0.0;

/// Property 3, on a body that is not a size: a face that the field leaves a hair before
/// folding (in `f64`) may be counted as turned over by the `f32` of the surface; such a
/// face has next to no area.
const FOLDED_ROUNDING_MM2: f32 = 0.01;

/// Property 4: bounds of the gain of bust, waist and hips over `2π · ease` at the nine
/// sizes, per chip. Measured: 0.964 to 1.007 at 5 mm, 0.968 to 1.024 at 10 mm, 0.868 to
/// 1.036 at 20 mm. The least is the bust at 20 mm from size 42 up: the arm rests against
/// the side, and the ease has no room between them (0.898 at 42, 0.904 at 44, 0.884 at
/// 48, 0.870 at 52, 0.868 at 54).
const GAIN: [(f64, f64); 3] = [(0.96, 1.01), (0.96, 1.03), (0.865, 1.04)];

/// Property 5: a vertex lifted by `l` is no nearer to the form than this share of `l`.
/// Measured: 0.868 at the least (size 54, 5 mm), in the armpit.
const CLEAR_SHARE: f32 = 0.85;

/// Property 5: a lift under this, mm, is not held to `CLEAR_SHARE` (the distance is an
/// `f32` to a faceted surface).
const CLEAR_FROM_MM: f32 = 0.5;

/// Property 5: slack on the slope of the lift along an edge, as a share of the edge.
const SLOPE_SLACK: f32 = 1e-4;

/// A lift is the distance moved, but for this, mm (positions near 1,800 mm in `f32`).
const LIFT_MM: f32 = 1e-3;

/// The 35 mm of a longer slider (plan M3-d: "Ampia 35"), measured and not offered.
const WIDE_MM: f32 = 35.0;

/// At 35 mm: bounds of the gain of the bust over `2π · ease` at the nine sizes. Measured:
/// 0.612 (size 42) to 0.768 (size 50): the bust gains what an ease of 21 to 27 mm would
/// give without the arms.
const WIDE_BUST_GAIN: (f64, f64) = (0.60, 0.78);

/// At 35 mm: bounds of the gain of waist and hips. Measured: 0.911 to 0.999.
const WIDE_GAIN: (f64, f64) = (0.90, 1.01);

/// Slider ranges of the document (`docs/DECISIONS.md`, M1-T17), mm, in the order of the
/// measurements.
const SLIDER_RANGES_MM: [(f64, f64); MeasureKey::COUNT] = [
    (1450.0, 1800.0),
    (760.0, 1250.0),
    (640.0, 1100.0),
    (560.0, 1050.0),
    (800.0, 1300.0),
    (350.0, 470.0),
    (400.0, 560.0),
    (240.0, 340.0),
];

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// `SplitMix64` (Steele, Lea, Flood 2014). One seed drawn by proptest drives a whole case
/// (see `body_fit.rs`).
struct Rng(u64);

impl Rng {
    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    #[allow(clippy::cast_precision_loss)]
    fn unit(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 / (1_u64 << 53) as f64
    }
}

/// The form of the body with these weights.
fn form_of(weights: &MorphWeights) -> Vec<Vec3A> {
    let mut skin = vec![Vec3A::NAN; BODY.neutral.len()];
    apply_morph(&BODY, weights, &mut skin);
    let mut form = vec![Vec3A::NAN; skin.len()];
    apply_form(
        &STENCIL,
        &skin,
        1.0,
        &mut FormWorkspace::default(),
        &mut form,
    );
    form
}

/// The form of a body with weights anywhere inside the limits of the fit; about one in
/// four is zero (as `body_form.rs`).
fn random_form(rng: &mut Rng) -> Vec<Vec3A> {
    let mut weights = MorphWeights::zero();
    for axis in TargetAxis::ALL {
        if rng.next_u64().is_multiple_of(4) {
            continue;
        }
        let [low, high] = WEIGHT_LIMITS[axis.index()];
        #[allow(clippy::cast_possible_truncation)]
        let weight = (f64::from(low) + f64::from(high - low) * rng.unit()) as f32;
        weights.set(axis, weight);
    }
    form_of(&weights)
}

/// The forms of the bodies at the two ends of every slider, the other measurements those
/// of size 42: what the fit gives, reached or not.
fn slider_ends() -> Vec<(String, Vec<Vec3A>)> {
    let mut fitter = Fitter::new(&BODY);
    let start = SIZES_IT[2].measurements();
    let mut forms = Vec::new();
    for key in MeasureKey::ALL {
        let (low, high) = SLIDER_RANGES_MM[key.index()];
        for end in [low, high] {
            let mut target = start;
            target[key.index()] = end;
            let mut weights = MorphWeights::zero();
            fitter.fit(&target, &mut weights);
            forms.push((format!("{key:?} {end}"), form_of(&weights)));
        }
    }
    forms
}

/// The field of the form `form` of the body, up to the end of the slider.
fn field_of(form: &[Vec3A]) -> (EaseField, EaseFieldStats) {
    let mut field = EaseField::new();
    let stats = field.rebuild(&BODY, form, &mut EaseWorkspace::default());
    (field, stats)
}

/// The surface at the ease `mm` from `form`.
fn eased(field: &EaseField, form: &[Vec3A], mm: f32) -> (Vec<Vec3A>, EaseStats) {
    let mut out = vec![Vec3A::NAN; form.len()];
    let stats = apply_ease(field, form, mm, &mut out);
    (out, stats)
}

fn bits(p: Vec3A) -> [u32; 3] {
    p.to_array().map(f32::to_bits)
}

fn same_bits(a: &[Vec3A], b: &[Vec3A]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| bits(*a) == bits(*b))
}

/// Area, on `surface`, of the faces of `topo` picked by `counts` whose normal is more
/// than a right angle away from the one they have on `form`, mm²: `folded_mm2`, computed
/// here.
fn folded(
    topo: &Topology,
    form: &[Vec3A],
    surface: &[Vec3A],
    counts: impl Fn(usize) -> bool,
) -> f32 {
    let normal = |pos: &[Vec3A], tri: &[u32; 3]| {
        let [a, b, c] = tri.map(|v| pos[v as usize]);
        (b - a).cross(c - a)
    };
    let faces = topo.triangles().iter().enumerate();
    faces
        .filter(|(f, _)| counts(*f))
        .map(|(_, tri)| {
            let now = normal(surface, tri);
            if now.dot(normal(form, tri)) < 0.0 {
                0.5 * now.length()
            } else {
                0.0
            }
        })
        .sum()
}

/// [`folded`] on the wearable faces of the body.
fn folded_on_body(form: &[Vec3A], surface: &[Vec3A]) -> f32 {
    folded(&BODY.topology, form, surface, |f| {
        BODY.zones[f].is_wearable()
    })
}

/// Length of bust, waist and hip lines on `surface`, mm.
fn girths(surface: &[Vec3A]) -> [f64; 3] {
    [RefLineKey::Bust, RefLineKey::Waist, RefLineKey::Hips].map(|key| {
        let line = BODY.refs.line(key).expect("a ring of the body");
        line.length(&BODY.topology, surface)
    })
}

/// The gains of bust, waist and hips over `2π · mm` on the surface at the ease `mm`.
fn gains(field: &EaseField, form: &[Vec3A], mm: f32) -> [f64; 3] {
    let (surface, _) = eased(field, form, mm);
    let (before, after) = (girths(form), girths(&surface));
    [0, 1, 2].map(|k| (after[k] - before[k]) / (TAU * f64::from(mm)))
}

#[allow(clippy::cast_possible_truncation)]
fn vertex(v: usize) -> VertexId {
    VertexId(v as u32)
}

/// A body made of `positions` and `triangles`, every face wearable, without references:
/// what the ease needs of an asset.
fn asset_of(positions: Vec<Vec3A>, triangles: &[[u32; 3]]) -> BodyAsset {
    #[allow(clippy::cast_possible_truncation)]
    let topology =
        Topology::from_triangles(positions.len() as u32, triangles).expect("a valid mesh");
    // Every face a polygon of its own.
    let polygons = (0..topology.face_count()).collect();
    BodyAsset::from_parts(1000, topology, positions, polygons, Vec::new()).expect("a valid asset")
}

/// A sheet of `nx` by `ny` cells of `cell` mm, centred on the axis `x = 0`, at the height
/// `z(x, y)`, facing `+z` (or `-z` if `flipped`); its vertices and triangles are added to
/// the lists.
fn sheet(
    (nx, ny, cell): (u32, u32, f32),
    z: impl Fn(f32, f32) -> f32,
    flipped: bool,
    positions: &mut Vec<Vec3A>,
    triangles: &mut Vec<[u32; 3]>,
) {
    #[allow(clippy::cast_possible_truncation)]
    let first = positions.len() as u32;
    #[allow(clippy::cast_precision_loss)]
    for j in 0..=ny {
        for i in 0..=nx {
            let (x, y) = (
                (i as f32 - 0.5 * nx as f32) * cell,
                (j as f32 - 0.5 * ny as f32) * cell,
            );
            positions.push(Vec3A::new(x, y, z(x, y)));
        }
    }
    let index = |i: u32, j: u32| first + j * (nx + 1) + i;
    for j in 0..ny {
        for i in 0..nx {
            let (a, b, c, d) = (
                index(i, j),
                index(i + 1, j),
                index(i + 1, j + 1),
                index(i, j + 1),
            );
            if flipped {
                triangles.extend([[a, c, b], [a, d, c]]);
            } else {
                triangles.extend([[a, b, c], [a, c, d]]);
            }
        }
    }
}

/// The plain offset: every vertex moved by `mm` along its area-weighted normal.
fn offset(topo: &Topology, form: &[Vec3A], mm: f32) -> Vec<Vec3A> {
    let mut normals = vec![Vec3A::ZERO; form.len()];
    vertex_normals(topo, form, &mut normals);
    let lifted = form.iter().zip(&normals);
    lifted.map(|(p, n)| *p + mm * *n).collect()
}

// ---------------------------------------------------------------------------
// 1. Ease 0 is the form
// ---------------------------------------------------------------------------

#[test]
fn at_no_ease_the_surface_is_the_form_to_the_bit() {
    for (size, form) in FORMS.iter() {
        let (field, _) = field_of(form);
        for mm in [0.0, -0.0, -5.0, f32::NAN, f32::NEG_INFINITY] {
            let (surface, stats) = eased(&field, form, mm);
            assert!(same_bits(&surface, form), "size {size}, ease {mm}");
            assert_eq!(stats, EaseStats::default(), "size {size}, ease {mm}");
        }
    }
}

// ---------------------------------------------------------------------------
// 2. Symmetric
// ---------------------------------------------------------------------------

#[test]
fn the_ease_of_a_size_is_its_own_mirror_image_to_the_bit() {
    let mirror = MirrorMap::new(&BODY).expect("the body is its own mirror image");
    let image = |p: Vec3A| p * Vec3A::new(-1.0, 1.0, 1.0);
    // The same bits; in the plane `x = 0` a zero and its mirror image differ by their
    // sign alone, and are the same number.
    let same = |a: Vec3A, b: Vec3A| bits(a) == bits(b) || (a == b && a.x == 0.0);
    for (size, form) in FORMS.iter() {
        // What the ease is asked to keep: the form is its own mirror image, to the bit.
        for v in 0..form.len() {
            let twin = mirror.vertex(vertex(v)).index();
            assert!(same(form[twin], image(form[v])), "size {size}");
        }
        let (field, _) = field_of(form);
        for mm in CHIPS_MM {
            let (surface, _) = eased(&field, form, mm);
            for v in 0..form.len() {
                let twin = mirror.vertex(vertex(v)).index();
                let (here, there) = (surface[twin], image(surface[v]));
                assert!(
                    same(here, there),
                    "size {size}, {mm} mm, vertex {v}: {here} and {there}"
                );
                assert_eq!(
                    field.lift(vertex(v), mm).to_bits(),
                    field.lift(vertex(twin), mm).to_bits()
                );
            }
        }
    }
}

// ---------------------------------------------------------------------------
// 3. No folds
// ---------------------------------------------------------------------------

/// The criterion of the plan (M3-d, section 2) asked for nothing turned over up to 5 mm,
/// 100 mm² at the most at 10 mm and 180 at 20 mm: the fourth step of the field brings
/// all three to nothing, at every ease of the slider.
#[test]
fn no_face_of_a_size_is_turned_over_at_any_ease_of_the_slider() {
    for (size, form) in FORMS.iter() {
        let (field, found) = field_of(form);
        assert_eq!(found.folds_left, 0, "size {size}: {found:?}");
        // Measured: 6 to 14 faces mended, in two rounds at the most.
        assert!(
            found.mended <= 20 && found.fold_rounds <= 2,
            "size {size}: {found:?}"
        );
        for step in 1..=32_u8 {
            let mm = EASE_MAX_MM * f32::from(step) / 32.0;
            let (surface, stats) = eased(&field, form, mm);
            assert!(
                stats.folded_mm2 <= FOLDED_MM2,
                "size {size}, {mm} mm: {stats:?}"
            );
            // The same, counted here.
            assert_eq!(folded_on_body(form, &surface), stats.folded_mm2);
        }
        println!("size {size}: {found:?}");
    }
}

#[test]
fn no_face_is_turned_over_at_the_ends_of_the_sliders() {
    for (name, form) in slider_ends() {
        let (field, found) = field_of(&form);
        // Measured: three rounds at the most (bust 1250, waist 1050).
        assert_eq!(found.folds_left, 0, "{name}: {found:?}");
        for mm in CHIPS_MM {
            let (_, stats) = eased(&field, &form, mm);
            assert!(
                stats.folded_mm2 <= FOLDED_ROUNDING_MM2,
                "{name}, {mm} mm: {stats:?}"
            );
        }
    }
}

/// Sixty-four bodies anywhere inside the limits of the fit, always the same ones: the
/// rounds of the fourth step come to an end on all (measured on a thousand: four rounds
/// at the most).
#[test]
fn the_folds_of_any_body_are_mended_within_the_rounds() {
    let mut rng = Rng(0x00C0_FFEE);
    let mut ws = EaseWorkspace::default();
    let mut field = EaseField::new();
    for body in 0..64 {
        let form = random_form(&mut rng);
        let found = field.rebuild(&BODY, &form, &mut ws);
        assert_eq!(found.folds_left, 0, "body {body}: {found:?}");
    }
}

/// A workspace made ready ahead ([`EaseWorkspace::prepare`]) on another shape of the body,
/// or on the same, gives the field of one that builds its own tree, to the bit: the tree of
/// the neutral body for a random body, the tree of that body for itself. A second
/// `prepare` does nothing.
#[test]
fn a_workspace_made_ready_ahead_gives_the_same_field() {
    let mut rng = Rng(0x5EED_7EE5);
    for _ in 0..4 {
        let form = random_form(&mut rng);
        let (alone, alone_stats) = field_of(&form);
        for tree_of in [BODY.neutral.as_slice(), form.as_slice()] {
            let mut ws = EaseWorkspace::default();
            assert!(!ws.is_prepared(&BODY));
            let tree = Bvh::build(&BODY.topology, tree_of);
            assert!(ws.prepare(&BODY, &tree), "the first prepare takes it");
            assert!(ws.is_prepared(&BODY));
            assert!(!ws.prepare(&BODY, &tree), "nothing left to do");
            let mut field = EaseField::new();
            let stats = field.rebuild(&BODY, &form, &mut ws);
            assert_eq!(field, alone);
            assert_eq!(stats, alone_stats);
            assert!(same_bits(field.normals(), alone.normals()));
        }
    }
}

// ---------------------------------------------------------------------------
// 4. The girths
// ---------------------------------------------------------------------------

#[test]
fn the_girths_grow_by_what_the_ease_promises() {
    for (chip, mm) in CHIPS_MM.into_iter().enumerate() {
        let (mut least, mut most) = (f64::INFINITY, f64::NEG_INFINITY);
        for (size, form) in FORMS.iter() {
            let (field, _) = field_of(form);
            let gain = gains(&field, form, mm);
            println!(
                "size {size}, {mm} mm: bust {:.3}, waist {:.3}, hips {:.3} of 2π · ease",
                gain[0], gain[1], gain[2]
            );
            least = gain.into_iter().fold(least, f64::min);
            most = gain.into_iter().fold(most, f64::max);
        }
        println!("{mm} mm: {least:.3} to {most:.3}");
        let (low, high) = GAIN[chip];
        assert!(low <= least && most <= high, "{mm} mm: {least} to {most}");
    }
}

/// A girth never shrinks when the ease grows.
#[test]
fn the_girths_grow_with_the_ease() {
    for (size, form) in FORMS.iter() {
        let (field, _) = field_of(form);
        let mut before = girths(form);
        for step in 1..=16_u8 {
            let mm = EASE_MAX_MM * f32::from(step) / 16.0;
            let now = girths(&eased(&field, form, mm).0);
            for k in 0..3 {
                assert!(now[k] > before[k], "size {size}, {mm} mm, girth {k}");
            }
            before = now;
        }
    }
}

// ---------------------------------------------------------------------------
// 5. Nested
// ---------------------------------------------------------------------------

/// What holds of the lifts of any form at the eases `low <= high`.
fn check_nested(form: &[Vec3A], low: f32, high: f32) -> Result<(), TestCaseError> {
    let topo = &BODY.topology;
    let (field, found) = field_of(form);
    let (inner, _) = eased(&field, form, low);
    let (outer, stats) = eased(&field, form, high);
    prop_assert_eq!(stats.max_mm, high);
    let mut held = 0;
    for v in 0..form.len() {
        let (a, b) = (field.lift(vertex(v), low), field.lift(vertex(v), high));
        // Grows with the ease, by no more than the ease does, and is the ease at the most.
        prop_assert!(0.0 <= a && a <= b && b <= high, "vertex {v}: {a}, {b}");
        prop_assert!(b - a <= high - low, "vertex {v}: {a}, {b}");
        held += u32::from(b < high);
        // The surface is the form moved by the lift along the direction of the field.
        let direction = field.normals()[v];
        prop_assert_eq!(bits(inner[v]), bits(form[v] + a * direction));
        prop_assert_eq!(bits(outer[v]), bits(form[v] + b * direction));
        prop_assert!((direction.length() - 1.0).abs() < 1e-5 || direction == Vec3A::ZERO);
        if !WEARABLE[v] {
            // Head, hands and feet: the whole ease.
            prop_assert_eq!((a, b), (low, high));
            continue;
        }
        // No step: along an edge the lift changes by a share of its length at the most.
        for w in topo.neighbors(vertex(v)).filter(|w| WEARABLE[w.index()]) {
            let edge = form[v].distance(form[w.index()]);
            let step = (b - field.lift(w, high)).abs();
            prop_assert!(
                step <= (EASE_SLOPE + SLOPE_SLACK) * edge,
                "edge {v}-{}: a step of {step} mm in {edge} mm",
                w.index()
            );
        }
    }
    prop_assert_eq!(stats.held, held);
    // An ease beyond the reach of the field is the reach.
    let (beyond, stats) = eased(&field, form, 2.0 * EASE_MAX_MM);
    let (reach, _) = eased(&field, form, EASE_MAX_MM);
    prop_assert!(same_bits(&beyond, &reach));
    prop_assert_eq!(stats.max_mm, EASE_MAX_MM);
    // No fold that the field does not know of.
    if found.folds_left == 0 {
        for surface in [&inner, &outer, &reach] {
            let area = folded_on_body(form, surface);
            prop_assert!(area <= FOLDED_ROUNDING_MM2, "{area} mm² turned over");
        }
    }
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]

    /// Any body inside the limits of the fit, any two eases of the slider.
    #[test]
    fn the_lifts_are_nested_and_without_steps(
        seed in any::<u64>(),
        (one, other) in (0.01..=EASE_MAX_MM, 0.01..=EASE_MAX_MM),
    ) {
        let form = random_form(&mut Rng(seed));
        check_nested(&form, one.min(other), one.max(other))?;
    }
}

#[test]
fn the_lifts_of_the_sizes_are_nested_and_without_steps() {
    for (size, form) in FORMS.iter() {
        for (low, high) in [(5.0, 10.0), (10.0, 20.0), (0.3, 20.0)] {
            let checked = check_nested(form, low, high);
            assert!(checked.is_ok(), "size {size}: {checked:?}");
        }
    }
}

/// The surface with ease encloses the form: a vertex lifted by `l` is about `l` from
/// the form, not next to another part of it.
#[test]
fn the_surface_stays_clear_of_the_form() {
    let topo = &BODY.topology;
    let mut least = f32::INFINITY;
    for (size, form) in FORMS.iter() {
        let (field, _) = field_of(form);
        let bvh = Bvh::build(topo, form);
        for mm in CHIPS_MM {
            let (surface, _) = eased(&field, form, mm);
            for v in (0..form.len()).filter(|&v| WEARABLE[v]) {
                let lift = field.lift(vertex(v), mm);
                assert!((surface[v].distance(form[v]) - lift).abs() <= LIFT_MM);
                if lift < CLEAR_FROM_MM {
                    continue;
                }
                let nearest = bvh.closest_point(topo, form, surface[v], f32::INFINITY, |_| true);
                let clear = nearest.expect("a body").dist / lift;
                least = least.min(clear);
                assert!(
                    clear >= CLEAR_SHARE,
                    "size {size}, {mm} mm, vertex {v}: lifted by {lift}, {clear} of it from \
                     the form"
                );
            }
        }
    }
    println!("a lifted vertex is {least:.3} of its lift from the form, or more");
}

/// Most of the body has room: there the lift is the ease, exactly.
#[test]
fn where_there_is_room_the_lift_is_the_ease() {
    for (size, form) in FORMS.iter() {
        let (field, found) = field_of(form);
        let (_, stats) = eased(&field, form, EASE_MAX_MM);
        // Measured: 481 to 547 vertices held at 20 mm, of 13,380; 110 to 192 without all
        // the room; under 4,800 closest-point queries.
        assert_eq!(stats.held, found.held, "size {size}");
        assert!((400..=650).contains(&found.held), "size {size}: {found:?}");
        assert!(
            (90..=220).contains(&found.searched),
            "size {size}: {found:?}"
        );
        assert!(found.queries <= 5_500, "size {size}: {found:?}");
        let full = (0..form.len())
            .filter(|&v| field.lift(vertex(v), EASE_MAX_MM) == EASE_MAX_MM)
            .count();
        assert_eq!(full + found.held as usize, form.len(), "size {size}");
        // The bust point and the waist, front and back, have room.
        for key in [
            LandmarkKey::BustApexL,
            LandmarkKey::WaistFront,
            LandmarkKey::WaistBack,
        ] {
            let point = BODY.refs.landmark(key).expect("a landmark");
            for v in BODY.topology.face_vertices(point.face) {
                assert_eq!(field.lift(v, 10.0), 10.0, "size {size}, {key:?}");
            }
        }
    }
}

// ---------------------------------------------------------------------------
// 6. Known solutions
// ---------------------------------------------------------------------------

/// The ease of a sphere of radius `R` is the sphere of radius `R + e`.
#[test]
fn the_ease_of_a_sphere_is_a_larger_sphere() {
    let shape = shapes::icosphere(12);
    let asset = asset_of(shape.positions.clone(), shape.topology.triangles());
    let mut field = EaseField::new();
    let found = field.rebuild(&asset, &shape.positions, &mut EaseWorkspace::default());
    assert_eq!(
        (found.searched, found.held, found.mended, found.folds_left),
        (0, 0, 0, 0),
        "{found:?}"
    );
    for mm in CHIPS_MM {
        let (surface, stats) = eased(&field, &shape.positions, mm);
        assert_eq!((stats.held, stats.folded_mm2), (0, 0.0));
        for p in &surface {
            // The normals of an icosphere are radial but for the unevenness of its faces.
            let radius = p.length();
            assert!(
                (radius - (ICOSPHERE_RADIUS_MM + mm)).abs() < 1e-2,
                "{radius}"
            );
        }
    }
}

/// Two plates that face each other `gap` apart. The ball of radius `r` that touches one
/// has its centre `gap − r` from the other: it is empty up to `gap = (1 + clear) r`, so
/// the room is `gap / (1 + clear)` and the lift `share` of that, 0.42 of the gap: the
/// plates stop short of meeting.
#[test]
fn two_walls_that_face_each_other_stop_short_of_meeting() {
    const GAP_MM: f32 = 20.0;
    let (mut positions, mut triangles) = (Vec::new(), Vec::new());
    let cells = (8, 8, 10.0);
    sheet(cells, |_, _| 0.0, false, &mut positions, &mut triangles);
    sheet(cells, |_, _| GAP_MM, true, &mut positions, &mut triangles);
    let asset = asset_of(positions.clone(), &triangles);
    let mut field = EaseField::new();
    let found = field.rebuild(&asset, &positions, &mut EaseWorkspace::default());
    assert_eq!(found.searched as usize, positions.len(), "{found:?}");

    let most = EASE_ROOM_SHARE * GAP_MM / (1.0 + EASE_ROOM_CLEAR);
    let (surface, stats) = eased(&field, &positions, EASE_MAX_MM);
    assert_eq!(stats.folded_mm2, 0.0);
    for (p, q) in positions.iter().zip(&surface) {
        let lift = (q.z - p.z).abs();
        assert!((lift - most).abs() < 0.02, "{lift} for {most}");
        assert_eq!((q.x, q.y), (p.x, p.y));
        // On its own side of the middle of the gap.
        assert_eq!(q.z < 0.5 * GAP_MM, p.z < 0.5 * GAP_MM);
    }
    // Under that, the whole ease.
    let (surface, stats) = eased(&field, &positions, 5.0);
    assert_eq!(stats.held, 0);
    for (p, q) in positions.iter().zip(&surface) {
        assert_eq!((q.z - p.z).abs(), 5.0);
    }
}

/// A crease: two walls that meet at 67°, in cells of 5 mm. The plain offset by `e` moves
/// the first row of each wall across the bottom, and turns the faces along it by more
/// than a right angle from 2.17 cells of ease on (the edge `(h, kh)` from the bottom to
/// the first row becomes `(h − e sin θ, kh − e (1 − cos θ))`, `k = tan θ = 1.5`); the ease
/// leaves the bottom where it is, keeps each wall on its side and turns nothing over.
#[test]
fn a_crease_keeps_its_bottom_and_does_not_fold() {
    let (mut positions, mut triangles) = (Vec::new(), Vec::new());
    let wall = |x: f32, _| 1.5 * x.abs();
    sheet((32, 20, 5.0), wall, false, &mut positions, &mut triangles);
    let asset = asset_of(positions.clone(), &triangles);
    let topo = &asset.topology;
    let plain = offset(topo, &positions, EASE_MAX_MM);
    let turned = folded(topo, &positions, &plain, |_| true);
    assert!(turned > 1_000.0, "the offset folds: {turned}");

    let mut field = EaseField::new();
    let found = field.rebuild(&asset, &positions, &mut EaseWorkspace::default());
    assert_eq!(found.folds_left, 0, "{found:?}");
    for step in 1..=20_u8 {
        let mm = f32::from(step);
        let (surface, stats) = eased(&field, &positions, mm);
        assert_eq!(stats.folded_mm2, 0.0, "{mm} mm");
        assert_eq!(folded(topo, &positions, &surface, |_| true), 0.0);
        for (v, (p, q)) in positions.iter().zip(&surface).enumerate() {
            if p.x == 0.0 {
                assert_eq!(bits(*q), bits(*p), "the bottom stays");
            } else {
                assert!(q.x * p.x > 0.0, "vertex {v} crosses the crease at {mm} mm");
            }
        }
    }
}

/// A detail finer than the ease, with room all round (a cone 2.5 mm high and 10 mm
/// wide on a plane, as a nipple is): the plain offset turns over the faces round its
/// foot; the ease evens the directions there, turns nothing over, and still lifts every
/// vertex by the whole ease.
#[test]
fn a_fine_detail_is_lifted_in_one_piece() {
    let (mut positions, mut triangles) = (Vec::new(), Vec::new());
    let cone = |x: f32, y: f32| 2.5 * (1.0 - x.hypot(y) / 5.0).max(0.0);
    sheet((40, 40, 2.5), cone, false, &mut positions, &mut triangles);
    let asset = asset_of(positions.clone(), &triangles);
    let topo = &asset.topology;
    let plain = offset(topo, &positions, EASE_MAX_MM);
    assert!(
        folded(topo, &positions, &plain, |_| true) > 10.0,
        "the offset folds"
    );

    let mut field = EaseField::new();
    let found = field.rebuild(&asset, &positions, &mut EaseWorkspace::default());
    assert_eq!(
        (found.searched, found.held, found.folds_left),
        (0, 0, 0),
        "{found:?}"
    );
    assert!(found.mended > 0, "{found:?}");
    for step in 1..=20_u8 {
        let mm = f32::from(step);
        let (surface, stats) = eased(&field, &positions, mm);
        assert_eq!((stats.folded_mm2, stats.held), (0.0, 0), "{mm} mm");
        for (p, q) in positions.iter().zip(&surface) {
            assert!((p.distance(*q) - mm).abs() <= LIFT_MM);
        }
    }
}

// ---------------------------------------------------------------------------
// 7. Held at the waist
// ---------------------------------------------------------------------------

/// Girths the waist is held to in the tests, mm: none of the ease, about what the plan
/// asks for, more.
const HOLDS_MM: [f32; 4] = [0.0, 5.0, 10.0, 20.0];

/// The waist gains the girth it is held to within this share and this much, mm. Measured:
/// 3.7% less at the most (the line is not quite convex, and its points are not quite
/// level), and 0.16 mm more (its edges reach a little under it, where the ease grows).
const HELD_GAIN_SHARE: f64 = 0.05;
const HELD_GAIN_MM: f64 = 0.2;

/// What the bust held gains more than its hold, mm, and the least share of the whole ease the
/// waist has under it. Measured: 0.40 mm at the most, and 0.986 at the least.
const HELD_BUST_MM: f64 = 0.5;
const HELD_WAIST_SHARE: f64 = 0.98;

/// What the hips lose of their girth, mm: the edges of the line reach a little above it.
/// Measured: 0.46 at the most, at 20 mm.
const HELD_HIPS_MM: f64 = 0.5;

/// The surface at the ease `mm` from `form`, held at the waist to `girth` mm.
fn held(field: &EaseField, form: &[Vec3A], mm: f32, girth: f32) -> (Vec<Vec3A>, EaseStats) {
    let hold = WaistHold::new(&BODY, form, girth, 0.0).expect("a waist above the hips");
    let mut out = vec![Vec3A::NAN; form.len()];
    let stats = apply_ease_held(field, form, mm, &hold, &mut out);
    (out, stats)
}

/// The heights of the lowest point of the waist line of `form` and of the highest of its
/// hip line, found here.
fn waist_and_hips(form: &[Vec3A]) -> (f32, f32) {
    let heights = |key| {
        let line = BODY.refs.line(key).expect("a ring of the body");
        line.points
            .iter()
            .map(|p| p.position(&BODY.topology, form).y)
    };
    (
        heights(RefLineKey::Waist).fold(f32::INFINITY, f32::min),
        heights(RefLineKey::Hips).fold(f32::NEG_INFINITY, f32::max),
    )
}

/// What holds of the ease `mm` held to `girth` on any form. Returns the area turned over.
fn check_held(form: &[Vec3A], mm: f32, girth: f32) -> Result<f32, TestCaseError> {
    let topo = &BODY.topology;
    let (field, _) = field_of(form);
    let (plain, _) = eased(&field, form, mm);
    let (surface, stats) = held(&field, form, mm, girth);
    let hold = WaistHold::new(&BODY, form, girth, 0.0).expect("a waist above the hips");
    let (waist, hips) = waist_and_hips(form);
    let most = mm.min(girth / std::f32::consts::TAU);
    prop_assert_eq!(stats.max_mm, mm);
    let lift = |v: usize| hold.ease_at(form[v].y, mm).min(field.lift(vertex(v), mm));
    // `|S'| <= 3/2`: see `WaistHold`.
    let slope = EASE_SLOPE.max(1.5 * (mm - most) / (waist - hips)) + SLOPE_SLACK;
    for v in 0..form.len() {
        let (y, l) = (form[v].y, lift(v));
        prop_assert!(
            0.0 <= l && l <= field.lift(vertex(v), mm),
            "vertex {v}: {l}"
        );
        prop_assert_eq!(bits(surface[v]), bits(form[v] + l * field.normals()[v]));
        if y <= hips {
            prop_assert_eq!(bits(surface[v]), bits(plain[v]), "vertex {} at the hips", v);
        }
        if y >= waist {
            prop_assert!(l <= most, "vertex {v} at the waist: {l}");
        }
        for w in topo
            .neighbors(vertex(v))
            .filter(|w| WEARABLE[v] && WEARABLE[w.index()])
        {
            let edge = form[v].distance(form[w.index()]);
            let step = (l - lift(w.index())).abs();
            prop_assert!(
                step <= slope * edge + LIFT_MM,
                "a step of {step} mm in {edge}"
            );
        }
    }
    let area = folded_on_body(form, &surface);
    prop_assert_eq!(area, stats.folded_mm2);
    Ok(area)
}

#[test]
fn a_hold_that_does_not_bind_changes_nothing() {
    for (size, form) in FORMS.iter() {
        let (field, _) = field_of(form);
        for mm in [0.0, 1.0, 5.0, 10.0, 20.0] {
            let (plain, stats) = eased(&field, form, mm);
            let (surface, held_stats) = held(&field, form, mm, 1000.0);
            assert!(same_bits(&surface, &plain), "size {size}, {mm} mm");
            assert_eq!(held_stats, stats, "size {size}, {mm} mm");
        }
        // At no ease the form, whatever the hold; a hold that is not one lets nothing.
        assert!(same_bits(&held(&field, form, 0.0, 10.0).0, form));
        let none = held(&field, form, 10.0, 0.0).0;
        for girth in [-3.0, f32::NAN] {
            assert!(same_bits(&held(&field, form, 10.0, girth).0, &none));
        }
    }
}

#[test]
fn the_waist_gains_the_girth_it_is_held_to_and_the_hips_the_ease() {
    for (size, form) in FORMS.iter() {
        let (field, _) = field_of(form);
        let before = girths(form);
        for mm in [5.0, 10.0, 20.0] {
            let plain = girths(&eased(&field, form, mm).0);
            for girth in HOLDS_MM {
                let after = girths(&held(&field, form, mm, girth).0);
                let gain = after[1] - before[1];
                let asked = f64::from(girth);
                assert!(
                    (gain - asked).abs() <= HELD_GAIN_SHARE * asked + HELD_GAIN_MM,
                    "size {size}, {mm} mm held to {girth}: {gain}"
                );
                let lost = plain[2] - after[2];
                assert!(
                    (0.0..=HELD_HIPS_MM).contains(&lost),
                    "size {size}, {mm} mm: {lost}"
                );
            }
        }
    }
}

#[test]
fn no_face_of_a_size_is_turned_over_with_the_waist_held() {
    for (size, form) in FORMS.iter() {
        let (field, _) = field_of(form);
        for step in 1..=16_u8 {
            let mm = EASE_MAX_MM * f32::from(step) / 16.0;
            for girth in HOLDS_MM {
                let (_, stats) = held(&field, form, mm, girth);
                assert!(
                    stats.folded_mm2 <= FOLDED_MM2,
                    "size {size}, {mm} mm held to {girth}: {stats:?}"
                );
            }
        }
        for girth in HOLDS_MM {
            let checked = check_held(form, EASE_MAX_MM, girth);
            assert!(checked.is_ok(), "size {size}: {checked:?}");
        }
    }
}

#[test]
fn the_ease_held_at_the_waist_is_its_own_mirror_image_to_the_bit() {
    let mirror = MirrorMap::new(&BODY).expect("the body is its own mirror image");
    for (size, form) in FORMS.iter() {
        let (field, _) = field_of(form);
        for (mm, girth) in [(10.0, 10.0), (20.0, 5.0), (20.0, 0.0)] {
            let (surface, _) = held(&field, form, mm, girth);
            for v in 0..form.len() {
                let twin = surface[mirror.vertex(vertex(v)).index()];
                let image = surface[v] * Vec3A::new(-1.0, 1.0, 1.0);
                // In the plane a zero and its mirror image differ by their sign alone.
                let same = bits(twin) == bits(image) || (twin == image && image.x == 0.0);
                assert!(same, "size {size}, {mm} mm held to {girth}, vertex {v}");
            }
        }
    }
}

#[test]
fn a_body_without_a_waist_line_is_not_held() {
    let shape = shapes::icosphere(4);
    let asset = asset_of(shape.positions.clone(), shape.topology.triangles());
    assert_eq!(WaistHold::new(&asset, &shape.positions, 10.0, 0.0), None);
    // Nor one whose waist is not above its hips.
    assert_eq!(
        WaistHold::new(&BODY, &vec![Vec3A::NAN; BODY.neutral.len()], 10.0, 0.0),
        None
    );
    let flipped: Vec<Vec3A> = BODY.neutral.iter().map(|p| -*p).collect();
    assert_eq!(WaistHold::new(&BODY, &flipped, 10.0, 0.0), None);
}

/// Held at the bust, for a garment without straps: the bust gains the girth it is held to,
/// the waist nearly the whole ease and the hips all of it; no face is turned over, nothing is
/// lifted by more than without the hold, and the surface is its own mirror image to the bit.
#[test]
fn the_ease_held_at_the_bust_is_nearly_whole_at_the_waist() {
    let mirror = MirrorMap::new(&BODY).expect("the body is its own mirror image");
    for (size, form) in FORMS.iter() {
        let (field, _) = field_of(form);
        let before = girths(form);
        for mm in [5.0, 10.0, 20.0] {
            let plain = girths(&eased(&field, form, mm).0);
            for (girth, drop) in [(0.0, 0.0), (5.0, 0.0), (5.0, 0.5)] {
                let what = format!("size {size}, {mm} mm held to {girth}, {drop} down");
                let hold = WaistHold::bust(&BODY, form, girth, drop).expect("a bust");
                let mut surface = vec![Vec3A::NAN; form.len()];
                let stats = apply_ease_held(&field, form, mm, &hold, &mut surface);
                assert!(stats.folded_mm2 <= FOLDED_MM2, "{what}: {stats:?}");
                let after = girths(&surface);
                let gain = after[0] - before[0];
                let slack = HELD_GAIN_SHARE * f64::from(girth) + HELD_BUST_MM;
                assert!((gain - f64::from(girth)).abs() <= slack, "{what}: {gain}");
                assert_eq!(after[2].to_bits(), plain[2].to_bits(), "{what}: the hips");
                if drop == 0.0 {
                    let share = (after[1] - before[1]) / (plain[1] - before[1]);
                    assert!(share >= HELD_WAIST_SHARE, "{what}: {share} at the waist");
                }
                for v in 0..form.len() {
                    let lift = hold.ease_at(form[v].y, mm).min(field.lift(vertex(v), mm));
                    assert_eq!(bits(surface[v]), bits(form[v] + lift * field.normals()[v]));
                    let twin = surface[mirror.vertex(vertex(v)).index()];
                    let image = surface[v] * Vec3A::new(-1.0, 1.0, 1.0);
                    // In the plane a zero and its mirror image differ by their sign alone.
                    let same = bits(twin) == bits(image) || (twin == image && image.x == 0.0);
                    assert!(same, "{what}, vertex {v}");
                }
            }
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]

    /// Held at the bust: any body, any ease, any hold, any height of the rim. No face turned over
    /// and no step steeper than [`EASE_SLOPE`].
    #[test]
    fn the_lifts_held_at_the_bust_have_no_steps_and_no_folds(
        seed in any::<u64>(),
        mm in 0.01..=EASE_MAX_MM,
        girth in 0.0..=30.0_f32,
        drop in 0.0..=1.0_f32,
    ) {
        let form = random_form(&mut Rng(seed));
        let (field, _) = field_of(&form);
        let hold = WaistHold::bust(&BODY, &form, girth, drop).expect("a bust above the waist");
        let mut surface = vec![Vec3A::NAN; form.len()];
        let stats = apply_ease_held(&field, &form, mm, &hold, &mut surface);
        prop_assert!(stats.folded_mm2 <= FOLDED_ROUNDING_MM2, "{stats:?}");
        let lift = |v: usize| hold.ease_at(form[v].y, mm).min(field.lift(vertex(v), mm));
        for v in (0..form.len()).filter(|&v| WEARABLE[v]) {
            prop_assert!(lift(v) <= field.lift(vertex(v), mm));
            for w in BODY.topology.neighbors(vertex(v)).filter(|w| WEARABLE[w.index()]) {
                let edge = form[v].distance(form[w.index()]);
                let step = (lift(v) - lift(w.index())).abs();
                prop_assert!(step <= (EASE_SLOPE + SLOPE_SLACK) * edge + LIFT_MM, "{step} in {edge}");
            }
        }
    }

    /// Any body inside the limits of the fit, any ease of the slider, any hold.
    #[test]
    fn the_lifts_held_at_the_waist_have_no_steps_and_no_folds(
        seed in any::<u64>(),
        mm in 0.01..=EASE_MAX_MM,
        girth in 0.0..=30.0_f32,
    ) {
        let area = check_held(&random_form(&mut Rng(seed)), mm, girth)?;
        prop_assert!(area <= FOLDED_ROUNDING_MM2, "{area} mm² turned over");
    }
}

// ---------------------------------------------------------------------------
// The functions as such
// ---------------------------------------------------------------------------

/// The field is a function of the body and of the form alone: not of what the workspace
/// and the field held before (another size, another reach, a tree refitted or built).
#[test]
fn the_same_form_gives_the_same_field() {
    let (_, form) = &FORMS[3];
    let (fresh, found) = field_of(form);

    let mut ws = EaseWorkspace::default();
    let mut field = EaseField::new();
    field.rebuild(&BODY, &FORMS[8].1, &mut ws);
    field.rebuild_up_to(&BODY, &FORMS[0].1, WIDE_MM, &mut ws);
    assert_eq!(field.rebuild(&BODY, form, &mut ws), found);
    assert_eq!(field, fresh);
    assert_eq!(field.reach_mm(), EASE_MAX_MM);
    assert_eq!(field.vertex_count(), form.len());
    for mm in CHIPS_MM {
        assert!(same_bits(
            &eased(&field, form, mm).0,
            &eased(&fresh, form, mm).0
        ));
    }
}

/// While a measurement is dragged the scene may keep the field of the form it had: on
/// the form of another size it still gives a surface that is the form at ease 0, lifts
/// no vertex by more than the ease, and is its own mirror image.
#[test]
fn a_field_of_another_form_is_still_an_ease() {
    let mirror = MirrorMap::new(&BODY).expect("the body is its own mirror image");
    let (field, _) = field_of(&FORMS[3].1);
    let form = &FORMS[4].1;
    assert!(same_bits(&eased(&field, form, 0.0).0, form));
    let (surface, stats) = eased(&field, form, 10.0);
    assert_eq!(stats.max_mm, 10.0);
    for v in 0..form.len() {
        assert!(surface[v].distance(form[v]) <= 10.0 + LIFT_MM);
        let twin = mirror.vertex(vertex(v)).index();
        let image = surface[v] * Vec3A::new(-1.0, 1.0, 1.0);
        assert!(surface[twin] == image, "vertex {v}");
    }
}

#[test]
fn a_body_that_is_not_one_does_not_panic() {
    let n = BODY.neutral.len();
    let form = &FORMS[3].1;
    let flat = Vec3A::new(1.0, 1.0, 0.0);
    let mut broken: Vec<(&str, Vec<Vec3A>)> = vec![
        ("at one point", vec![Vec3A::ZERO; n]),
        ("not a number", vec![Vec3A::NAN; n]),
        ("infinite", vec![Vec3A::INFINITY; n]),
        ("huge", form.iter().map(|p| *p * 1e30).collect()),
        ("flat", form.iter().map(|p| *p * flat).collect()),
    ];
    let mut holed = form.clone();
    for p in holed.iter_mut().step_by(7) {
        *p = Vec3A::NAN;
    }
    broken.push(("with holes", holed));

    let mut ws = EaseWorkspace::default();
    let mut field = EaseField::new();
    let mut out = vec![Vec3A::ZERO; n];
    for (name, surface) in &broken {
        for reach in [EASE_MAX_MM, 0.0, -1.0, f32::NAN, f32::INFINITY, 1e30] {
            let found = field.rebuild_up_to(&BODY, surface, reach, &mut ws);
            assert!(field.reach_mm() >= 0.0 && field.reach_mm().is_finite());
            for mm in [0.0, 10.0, f32::NAN, f32::INFINITY, -3.0] {
                let stats = apply_ease(&field, surface, mm, &mut out);
                assert!(stats.max_mm <= field.reach_mm(), "{name}: {found:?}");
            }
        }
    }
    // A field of no body takes a surface without vertices.
    assert_eq!(
        apply_ease(&EaseField::new(), &[], 10.0, &mut []),
        EaseStats::default()
    );
    assert_eq!(EaseField::default().lift(VertexId(0), 10.0), 0.0);
}

#[test]
#[should_panic(expected = "one position per vertex")]
fn a_surface_of_another_body_is_refused() {
    let (field, _) = field_of(&FORMS[0].1);
    let short = &FORMS[0].1[1..];
    apply_ease(&field, short, 10.0, &mut vec![Vec3A::ZERO; short.len()]);
}

// ---------------------------------------------------------------------------
// A longer slider, measured (plan M3-d: "Ampia 35")
// ---------------------------------------------------------------------------

/// At 35 mm nothing is turned over, but the bust gains two thirds of what the ease
/// promises: the arms rest against the sides, and from the armpit down there is no room
/// for 35 mm between them. Waist and hips gain it nearly in full.
#[test]
fn a_slider_up_to_35_mm_measured() {
    let mut ws = EaseWorkspace::default();
    let mut field = EaseField::new();
    for (size, form) in FORMS.iter() {
        let found = field.rebuild_up_to(&BODY, form, WIDE_MM, &mut ws);
        let (_, stats) = eased(&field, form, WIDE_MM);
        let gain = gains(&field, form, WIDE_MM);
        println!(
            "size {size}, {WIDE_MM} mm: {} mm² turned over, {} vertices held; bust {:.3}, waist \
             {:.3}, hips {:.3} of 2π · ease; {found:?}",
            stats.folded_mm2, stats.held, gain[0], gain[1], gain[2]
        );
        assert_eq!(
            (stats.folded_mm2, found.folds_left),
            (0.0, 0),
            "size {size}"
        );
        let (low, high) = WIDE_BUST_GAIN;
        assert!(low <= gain[0] && gain[0] <= high, "size {size}: {gain:?}");
        let (low, high) = WIDE_GAIN;
        for girth in &gain[1..] {
            assert!(low <= *girth && *girth <= high, "size {size}: {gain:?}");
        }
    }
}
