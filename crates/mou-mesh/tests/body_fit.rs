//! Tests of morph, measurements, fitting and sizes (task M1-T17):
//!
//! - the morph: weights zero give the neutral body, the sum is the one of
//!   decision D18, the body stands on the ground;
//! - the measurer: the same values as the reference evaluation of the
//!   definitions on the morphed body, for any weights;
//! - the fitting: the nine sizes within tolerance, a pure function of the
//!   measurements, continuous around the sizes, honest about what it cannot
//!   reach, never a panic;
//! - the size table and the reachable ranges;
//! - the normals of the bodies of the sizes.

#![cfg(feature = "body")]
// Exact comparisons are the point; a, b, k, n, p, w are the usual names.
#![allow(clippy::float_cmp, clippy::many_single_char_names)]

use std::sync::LazyLock;

use glam::{DVec3, Vec3A};
use mou_math::Ray;
use mou_mesh::body::recipes::{SEAT_PLATEAU_MM, section_loops};
use mou_mesh::body::{
    BIAS_CAP_MM, BODY_FEMALE_V1, BodyAsset, DEFAULT_ARM_LENGTH_MM, DEFAULT_HEIGHT_MM,
    DEFAULT_RISE_MM, DEFAULT_SIZE, FLANK_START, FitResult, Fitter, LandmarkKey, MeasureKey,
    MeasureScratch, Measurer, MorphTarget, MorphWeights, REACHED_TOLERANCE_MM, RefLineKey,
    SIZES_IT, SizeRow, TargetAxis, TargetKey, TargetSide, WEIGHT_LIMITS, apply_morph,
    reachable_ranges,
};
use mou_mesh::{Bvh, shapes, vertex_normals};
use proptest::prelude::*;

/// The asset under version control.
const ASSET: &[u8] = include_bytes!("../../../assets/body/female-v1.moubody");

static BODY: LazyLock<BodyAsset> =
    LazyLock::new(|| BodyAsset::decode(ASSET).expect("the versioned asset decodes"));

const MEASURES: usize = MeasureKey::COUNT;

/// Tolerances of the plan on the nine sizes, mm: bust, waist and hips, then
/// the other five measurements.
const MAIN_GIRTH_MM: f64 = 5.0;
const OTHER_MEASURE_MM: f64 = 10.0;

/// What the fit actually leaves on the sizes, mm. Measured: 0.008 at most
/// (size 54). If this fails the fit got worse, even if still inside the
/// tolerances of the plan.
const SIZE_RESIDUAL_MM: f64 = 0.05;

/// How far the measurer (points combined in `f64`) may be from the reference
/// evaluation on the morphed body (positions rounded to `f32`), mm. Measured:
/// 2e-4 on girths of a metre.
const MEASURER_AGREEMENT_MM: f64 = 2e-3;

/// How far a morphed vertex may be from the sum of decision D18 computed in
/// `f64`, mm: the rounding of fifteen terms in `f32` at 2 m.
const MORPH_ROUNDING_MM: f64 = 2e-3;

/// How far above the lowest vertex of the body the `Sole` landmark may be,
/// mm, for weights inside their limits. Measured: 0.19 with `Height` at
/// +0.5 (a toe goes lower than the ball of the foot). It is the error of
/// the stature measured at the landmark.
const SOLE_ABOVE_GROUND_MM: f64 = 0.3;

/// Continuity: how far a vertex may move when one measurement changes by
/// 1 mm, in mm, around the sizes of the table. Measured in the sweep of the
/// test: 2.5 at most (size 40, hips). Sweeping wider, the worst found
/// where every measurement is still reached is 3.9: size 42 with a stature
/// of 1673 mm, where the body-mass weight crosses zero and the minimum of
/// the objective jumps (see the docs of `body::fit`).
const MAX_SHIFT_PER_MM: f32 = 5.0;

/// What the fit may leave on measurements within half a size of a size of
/// the table, mm. Measured on 20,000 sets: under 0.05 for 94 % of them, 1.3
/// at most, next to size 54 where the body-mass weight is at its limit.
const NEAR_SIZE_RESIDUAL_MM: f64 = BIAS_CAP_MM;

/// How far around each size the continuity test sweeps each measurement, mm.
const CONTINUITY_SWEEP_MM: i32 = 12;

/// How far the other measurements may move when only the waist changes, mm
/// (the plan asks for 5).
const WAIST_ONLY_MM: f64 = 0.5;

/// Distance from a vertex, along its normal, of the point that must be
/// outside the body, mm.
const OUTSIDE_PROBE_MM: f32 = 0.05;

/// Vertices whose probe may be inside the body: the folds where two parts
/// of the skin touch (between the toes, at the corners of the eyes).
/// Measured: 8 on size 38, 6 on sizes 44 and 54, of 13,380.
const FOLD_VERTICES: usize = 16;

/// How unevenly the side line may split the half girth of waist and hips on
/// the body of a size, mm of front arc minus back arc. The line is fixed on
/// the neutral body, where it splits both in half, and follows the morph.
/// Measured: at most 9.1 at the waist (size 54, back longer) and 5.4 at the
/// hips (size 38, front longer). The line it replaced gave 56 to 94 at the
/// waist.
const SIZE_SIDE_BALANCE_MM: f64 = 12.0;

/// How far from the middle of the seat of a size its hip line may be, mm,
/// and how far forward of the most backward point of the seat it may pass.
/// Measured: at most 3.3 (size 54, above the middle) and 0.9.
const SIZE_SEAT_MIDDLE_MM: f64 = 5.0;
const SIZE_SEAT_DEPTH_MM: f64 = 1.5;

/// Slider ranges proposed for the document (docs/DECISIONS.md, M1-T17), mm.
const PROPOSED_RANGES_MM: [(f64, f64); MEASURES] = [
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

/// `SplitMix64` (Steele, Lea, Flood 2014). One seed drawn by proptest drives
/// a whole case: float range strategies trip a debug assertion of proptest
/// 1.12 once in a million samples (docs/plans/M1-note.md).
struct Rng(u64);

impl Rng {
    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Uniform over the multiples of 2^-53 in `[0, 1)`.
    #[allow(clippy::cast_precision_loss)]
    fn unit(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 / (1_u64 << 53) as f64
    }

    fn between(&mut self, low: f64, high: f64) -> f64 {
        low + (high - low) * self.unit()
    }
}

/// Weights anywhere inside the limits of the fit; about one in four is zero,
/// so that every case has axes on the kink.
fn random_weights(rng: &mut Rng) -> MorphWeights {
    let mut weights = MorphWeights::zero();
    for axis in TargetAxis::ALL {
        if rng.next_u64().is_multiple_of(4) {
            continue;
        }
        // Also the axes the fit does not use: the morph and the measurer
        // take any weight.
        let [low, high] = match WEIGHT_LIMITS[axis.index()] {
            [0.0, 0.0] => [-1.0, 1.0],
            limits => limits,
        };
        #[allow(clippy::cast_possible_truncation)]
        weights.set(axis, rng.between(f64::from(low), f64::from(high)) as f32);
    }
    weights
}

/// Measurements a user could ask for: around a size of the table, each one
/// moved independently.
fn random_target(rng: &mut Rng) -> [f64; MEASURES] {
    let rows = SIZES_IT.len() as u64;
    #[allow(clippy::cast_possible_truncation)]
    let row = &SIZES_IT[(rng.next_u64() % rows) as usize];
    let mut target = row.measurements();
    let spread = [150.0, 80.0, 80.0, 80.0, 80.0, 40.0, 80.0, 40.0];
    for (value, spread) in target.iter_mut().zip(spread) {
        *value += rng.between(-spread, spread);
    }
    target
}

fn morphed(asset: &BodyAsset, weights: &MorphWeights) -> Vec<Vec3A> {
    let mut positions = vec![Vec3A::NAN; asset.neutral.len()];
    apply_morph(asset, weights, &mut positions);
    positions
}

fn reference_measures(asset: &BodyAsset, positions: &[Vec3A]) -> [f64; MEASURES] {
    asset
        .measures
        .evaluate(&asset.refs, &asset.topology, positions)
        .expect("the body has every reference")
}

fn fit(target: &[f64; MEASURES]) -> (MorphWeights, FitResult) {
    let mut weights = MorphWeights::zero();
    let result = Fitter::new(&BODY).fit(target, &mut weights);
    (weights, result)
}

fn lowest(positions: &[Vec3A]) -> f32 {
    positions.iter().fold(f32::INFINITY, |low, p| low.min(p.y))
}

fn largest_shift(a: &[Vec3A], b: &[Vec3A]) -> f32 {
    a.iter()
        .zip(b)
        .fold(0.0, |most, (p, q)| most.max(p.distance(*q)))
}

fn bits(weights: &MorphWeights) -> Vec<u32> {
    weights.0.iter().map(|w| w.to_bits()).collect()
}

/// A small body with no references: a sphere with one made-up pair of
/// targets on the `Weight` axis.
fn sphere_body() -> BodyAsset {
    let shape = shapes::icosphere(4);
    let count = u32::try_from(shape.positions.len()).expect("small");
    let target = |side: TargetSide, scale: f32| MorphTarget {
        key: TargetKey::new(TargetAxis::Weight, side),
        indices: (0..count).collect(),
        deltas: shape
            .positions
            .iter()
            .map(|p| (*p * scale).to_array())
            .collect(),
    };
    let faces = shape.topology.face_count();
    BodyAsset::from_parts(
        BODY_FEMALE_V1 + 100,
        shape.topology.clone(),
        shape.positions.clone(),
        (0..faces).collect(),
        vec![
            target(TargetSide::Decr, -0.1),
            target(TargetSide::Incr, 0.2),
        ],
    )
    .expect("a valid body")
}

// ---------------------------------------------------------------------------
// Morph
// ---------------------------------------------------------------------------

#[test]
fn zero_weights_give_the_neutral_body_bit_for_bit() {
    let neutral: Vec<[u32; 3]> = BODY
        .neutral
        .iter()
        .map(|p| p.to_array().map(f32::to_bits))
        .collect();
    let same = |weights: &MorphWeights| {
        let positions: Vec<[u32; 3]> = morphed(&BODY, weights)
            .iter()
            .map(|p| p.to_array().map(f32::to_bits))
            .collect();
        positions == neutral
    };
    assert!(same(&MorphWeights::zero()));
    assert!(same(&MorphWeights::default()));
    // Missing entries are zero, a NaN is zero, minus zero is zero.
    assert!(same(&MorphWeights(Vec::new())));
    assert!(same(&MorphWeights(vec![0.0; 3])));
    assert!(same(&MorphWeights(vec![f32::NAN; TargetAxis::COUNT])));
    assert!(same(&MorphWeights(vec![-0.0; TargetAxis::COUNT])));
    // Entries beyond the axes are ignored.
    let mut long = vec![0.0; TargetAxis::COUNT];
    long.extend([5.0, -3.0]);
    assert!(same(&MorphWeights(long)));
}

#[test]
fn weights_are_read_by_axis_and_side() {
    let mut weights = MorphWeights(Vec::new());
    assert_eq!(weights.get(TargetAxis::HipsCirc), 0.0);
    weights.set(TargetAxis::HipsCirc, -0.75);
    assert_eq!(weights.0.len(), TargetAxis::COUNT);
    assert_eq!(weights.get(TargetAxis::HipsCirc), -0.75);
    let key = |side| TargetKey::new(TargetAxis::HipsCirc, side);
    assert_eq!(weights.of_target(key(TargetSide::Decr)), 0.75);
    assert_eq!(weights.of_target(key(TargetSide::Incr)), 0.0);
    weights.set(TargetAxis::HipsCirc, f32::NAN);
    assert_eq!(weights.of_target(key(TargetSide::Decr)), 0.0);
    assert_eq!(weights.of_target(key(TargetSide::Incr)), 0.0);
}

/// One axis at a time: a positive weight adds the `Incr` target, a negative
/// one the `Decr` target, and nothing else moves but the height of the
/// whole body over the ground.
#[test]
fn each_side_of_an_axis_adds_its_own_target() {
    for axis in TargetAxis::ALL {
        // `FLANK_START` exactly: beyond it `HipsCirc` also fills the flanks (`body_flank.rs`).
        let size = FLANK_START;
        for (weight, side) in [(size, TargetSide::Incr), (-size, TargetSide::Decr)] {
            let mut weights = MorphWeights::zero();
            weights.set(axis, weight);
            let positions = morphed(&BODY, &weights);
            let target = BODY
                .target(TargetKey::new(axis, side))
                .expect("the body has every target");
            let mut expected: Vec<DVec3> = BODY.neutral.iter().map(|p| p.as_dvec3()).collect();
            for (&vertex, delta) in target.indices.iter().zip(&target.deltas) {
                expected[vertex as usize] +=
                    DVec3::from_array(delta.map(f64::from)) * f64::from(size);
            }
            let ground = expected.iter().fold(f64::INFINITY, |low, p| low.min(p.y));
            for (p, q) in positions.iter().zip(&expected) {
                let q = DVec3::new(q.x, q.y - ground, q.z);
                assert!(
                    p.as_dvec3().distance(q) < MORPH_ROUNDING_MM,
                    "{axis:?} {weight}: {p} vs {q}"
                );
            }
        }
    }
}

#[test]
fn the_neutral_body_stands_on_the_ground() {
    assert_eq!(lowest(&BODY.neutral), 0.0);
}

#[test]
fn a_hand_made_asset_with_a_bad_index_does_not_panic() {
    let mut asset = sphere_body();
    asset.targets[1].indices[0] = u32::MAX;
    let mut weights = MorphWeights::zero();
    weights.set(TargetAxis::Weight, 1.0);
    let positions = morphed(&asset, &weights);
    assert!(positions.iter().all(|p| p.is_finite()));
    // The measurer and the fit take it too.
    let _ = Fitter::new(&asset).fit(&[100.0; MEASURES], &mut weights);
}

#[test]
#[should_panic(expected = "one position per vertex")]
fn morph_wants_one_position_per_vertex() {
    let mut short = vec![Vec3A::ZERO; BODY.neutral.len() - 1];
    apply_morph(&BODY, &MorphWeights::zero(), &mut short);
}

#[test]
fn an_infinite_weight_gives_positions_that_say_so() {
    let mut weights = MorphWeights::zero();
    weights.set(TargetAxis::Height, f32::INFINITY);
    let positions = morphed(&BODY, &weights);
    assert!(positions.iter().any(|p| !p.is_finite()));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]

    /// Decision D18: `neutral + Σ weight · target`, then the ground. Checked
    /// against the sum in `f64`, where the flanks are not filled (`body_flank.rs` has the
    /// rest).
    #[test]
    fn morph_is_the_weighted_sum_put_on_the_ground(seed in any::<u64>()) {
        let mut weights = random_weights(&mut Rng(seed));
        weights.set(TargetAxis::HipsCirc, weights.get(TargetAxis::HipsCirc).min(FLANK_START));
        let positions = morphed(&BODY, &weights);
        let mut expected: Vec<DVec3> = BODY.neutral.iter().map(|p| p.as_dvec3()).collect();
        for target in &BODY.targets {
            let amount = f64::from(weights.of_target(target.key));
            for (&vertex, delta) in target.indices.iter().zip(&target.deltas) {
                expected[vertex as usize] += DVec3::from_array(delta.map(f64::from)) * amount;
            }
        }
        let ground = expected.iter().fold(f64::INFINITY, |low, p| low.min(p.y));
        let mut worst = 0.0_f64;
        for (p, q) in positions.iter().zip(&expected) {
            worst = worst.max(p.as_dvec3().distance(DVec3::new(q.x, q.y - ground, q.z)));
        }
        prop_assert!(worst < MORPH_ROUNDING_MM, "{worst} mm, weights {weights:?}");
        // The lowest vertex is on the ground, to the rounding of one sum.
        prop_assert!(lowest(&positions).abs() < 1e-3, "{}", lowest(&positions));
    }

    /// The landmark the stature is measured from stays (almost) the lowest
    /// point of the body, also when the legs change length.
    #[test]
    fn the_sole_landmark_stays_on_the_ground(seed in any::<u64>()) {
        let weights = random_weights(&mut Rng(seed));
        let positions = morphed(&BODY, &weights);
        let sole = BODY
            .refs
            .landmark_position(LandmarkKey::Sole, &BODY.topology, &positions)
            .expect("the body has the landmark");
        let above = sole.y - f64::from(lowest(&positions));
        prop_assert!((0.0..SOLE_ABOVE_GROUND_MM).contains(&above), "{above} mm, {weights:?}");
    }

    /// The morph depends on the weights alone: not on what `out` held.
    #[test]
    fn morph_overwrites_whatever_was_there(seed in any::<u64>()) {
        let weights = random_weights(&mut Rng(seed));
        let fresh = morphed(&BODY, &weights);
        let mut reused = morphed(&BODY, &random_weights(&mut Rng(seed ^ 1)));
        apply_morph(&BODY, &weights, &mut reused);
        prop_assert!(fresh.iter().zip(&reused).all(|(a, b)| a.to_array().map(f32::to_bits) == b.to_array().map(f32::to_bits)));
    }
}

// ---------------------------------------------------------------------------
// Measurer
// ---------------------------------------------------------------------------

#[test]
fn the_measurer_gives_the_reference_measures_of_the_neutral_body() {
    let measurer = Measurer::new(&BODY);
    let values = measurer.measure(&MorphWeights::zero(), &mut MeasureScratch::new());
    let reference = reference_measures(&BODY, &BODY.neutral);
    // Same points, same operations in the same order: the same bits.
    assert_eq!(values.map(f64::to_bits), reference.map(f64::to_bits));
    // 541 points: four rings, the waist again for the rise, the path of the
    // shoulder width, the landmarks of arm, rise and stature.
    assert_eq!(measurer.point_count(), 541);
}

#[test]
fn a_body_without_references_measures_nothing() {
    let asset = sphere_body();
    let measurer = Measurer::new(&asset);
    assert_eq!(measurer.point_count(), 0);
    let mut weights = MorphWeights::zero();
    weights.set(TargetAxis::Weight, 0.7);
    assert_eq!(
        measurer.measure(&weights, &mut MeasureScratch::new()),
        [0.0; MEASURES]
    );
    // Nothing to fit: the weights stay at zero and the fit says how far
    // the measurements are.
    let mut fitter = Fitter::new(&asset);
    let result = fitter.fit(&[100.0; MEASURES], &mut weights);
    assert_eq!(weights, MorphWeights::zero());
    assert_eq!(result.achieved_mm, [0.0; MEASURES]);
    assert_eq!(result.residual_mm, [-100.0; MEASURES]);
    assert!(result.converged);
    // And no value is reachable but the one it has.
    assert_eq!(reachable_ranges(&asset), [(0.0, 0.0); MEASURES]);
}

#[test]
fn a_definition_that_names_a_missing_reference_measures_nan() {
    let mut asset = BODY.clone();
    asset
        .refs
        .lines
        .retain(|(key, _)| *key != mou_mesh::body::RefLineKey::Waist);
    let measured = Measurer::new(&asset).measure(&MorphWeights::zero(), &mut MeasureScratch::new());
    for key in MeasureKey::ALL {
        // The waist girth and the rise (waist line to crotch) need the line.
        let needs_waist = matches!(key, MeasureKey::Waist | MeasureKey::Rise);
        assert_eq!(measured[key.index()].is_nan(), needs_waist, "{key:?}");
    }
    // The fit works with the measurements that are left.
    let mut weights = MorphWeights::zero();
    let target = SizeRow::of(46).expect("in the table").measurements();
    let result = Fitter::new(&asset).fit(&target, &mut weights);
    assert!(result.residual_mm[MeasureKey::Waist.index()].is_nan());
    assert!(result.residual_mm[MeasureKey::Bust.index()].abs() < SIZE_RESIDUAL_MM);
    assert!(result.residual_mm[MeasureKey::Hips.index()].abs() < SIZE_RESIDUAL_MM);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]

    /// The reduced basis against the full body: for any weights the
    /// measurer gives what the definitions measure on the morphed body.
    #[test]
    fn the_measurer_agrees_with_the_reference(seed in any::<u64>()) {
        let weights = random_weights(&mut Rng(seed));
        let values = Measurer::new(&BODY).measure(&weights, &mut MeasureScratch::new());
        let reference = reference_measures(&BODY, &morphed(&BODY, &weights));
        for key in MeasureKey::ALL {
            let (a, b) = (values[key.index()], reference[key.index()]);
            prop_assert!((a - b).abs() < MEASURER_AGREEMENT_MM, "{key:?}: {a} vs {b}, {weights:?}");
        }
    }

    /// The scratch is working memory: whatever it holds, the same bits.
    #[test]
    fn the_scratch_carries_no_result(seed in any::<u64>()) {
        let mut rng = Rng(seed);
        let (first, second) = (random_weights(&mut rng), random_weights(&mut rng));
        let measurer = Measurer::new(&BODY);
        let fresh = measurer.measure(&second, &mut MeasureScratch::new());
        let mut scratch = MeasureScratch::new();
        measurer.measure(&first, &mut scratch);
        let reused = measurer.measure(&second, &mut scratch);
        prop_assert_eq!(fresh.map(f64::to_bits), reused.map(f64::to_bits));
    }
}

// ---------------------------------------------------------------------------
// Sizes
// ---------------------------------------------------------------------------

#[test]
fn the_size_table_follows_its_rule() {
    let sizes: Vec<u32> = SIZES_IT.iter().map(|row| row.size).collect();
    assert_eq!(sizes, [38, 40, 42, 44, 46, 48, 50, 52, 54]);
    // Bust of Marfy from 40 to 54; 38 continues the series downwards.
    let bust: Vec<f64> = SIZES_IT.iter().map(|row| row.bust_mm).collect();
    assert_eq!(
        bust,
        [
            800.0, 840.0, 880.0, 920.0, 960.0, 1020.0, 1060.0, 1100.0, 1140.0
        ]
    );
    for (index, row) in SIZES_IT.iter().enumerate() {
        assert_eq!(row.waist_mm, row.bust_mm - 200.0, "{}", row.size);
        assert_eq!(row.hips_mm, row.bust_mm + 60.0, "{}", row.size);
        let under = if row.size <= 46 { 120.0 } else { 130.0 };
        assert_eq!(row.underbust_mm, row.bust_mm - under, "{}", row.size);
        #[allow(clippy::cast_precision_loss)]
        let shoulders = 370.0 + 10.0 * index as f64;
        assert_eq!(row.shoulders_mm, shoulders, "{}", row.size);
    }
}

#[test]
fn a_size_sets_five_measurements_and_leaves_three() {
    let row = SizeRow::of(48).expect("in the table");
    assert_eq!(row.size, 48);
    assert!(SizeRow::of(47).is_none());
    assert!(SizeRow::of(56).is_none());
    assert!(SizeRow::of(DEFAULT_SIZE).is_some());

    let mut measurements = [1700.0, 1.0, 2.0, 3.0, 4.0, 5.0, 610.0, 300.0];
    row.apply(&mut measurements);
    assert_eq!(
        measurements,
        [1700.0, 1020.0, 890.0, 820.0, 1080.0, 420.0, 610.0, 300.0]
    );
    assert_eq!(SizeRow::matching(&measurements), Some(row));
    measurements[MeasureKey::Waist.index()] += 5.0;
    assert_eq!(SizeRow::matching(&measurements), None);

    let all = row.measurements();
    assert_eq!(all[MeasureKey::Height.index()], DEFAULT_HEIGHT_MM);
    assert_eq!(all[MeasureKey::ArmLength.index()], DEFAULT_ARM_LENGTH_MM);
    assert_eq!(all[MeasureKey::Rise.index()], DEFAULT_RISE_MM);
    assert_eq!(SizeRow::matching(&all), Some(row));
}

/// Stature, arm length and rise of a new document are the ones of the
/// neutral body, rounded to 5 mm.
#[test]
fn the_defaults_are_the_neutral_body_rounded_to_5_mm() {
    let neutral = reference_measures(&BODY, &BODY.neutral);
    let rounded = |key: MeasureKey| (neutral[key.index()] / 5.0).round() * 5.0;
    assert_eq!(rounded(MeasureKey::Height), DEFAULT_HEIGHT_MM);
    assert_eq!(rounded(MeasureKey::ArmLength), DEFAULT_ARM_LENGTH_MM);
    assert_eq!(rounded(MeasureKey::Rise), DEFAULT_RISE_MM);
}

// ---------------------------------------------------------------------------
// Fitting
// ---------------------------------------------------------------------------

/// The acceptance test of the task: the nine sizes, measured on the morphed
/// body by the reference evaluation (not by the fit's own account).
#[test]
fn the_nine_sizes_are_within_tolerance() {
    for row in &SIZES_IT {
        let target = row.measurements();
        let (weights, result) = fit(&target);
        assert!(result.converged, "size {}", row.size);
        let measured = reference_measures(&BODY, &morphed(&BODY, &weights));
        for key in MeasureKey::ALL {
            let k = key.index();
            let off = measured[k] - target[k];
            let allowed = match key {
                MeasureKey::Bust | MeasureKey::Waist | MeasureKey::Hips => MAIN_GIRTH_MM,
                _ => OTHER_MEASURE_MM,
            };
            assert!(
                off.abs() <= allowed,
                "size {} {key:?}: {off:+.3} mm",
                row.size
            );
            assert!(
                off.abs() <= SIZE_RESIDUAL_MM,
                "size {} {key:?}: {off:+.4} mm",
                row.size
            );
            // The fit's own account says the same.
            assert!((result.achieved_mm[k] - measured[k]).abs() < MEASURER_AGREEMENT_MM);
            assert_eq!(result.residual_mm[k], result.achieved_mm[k] - target[k]);
        }
    }
}

/// Larger sizes are heavier bodies all over, not thin bodies with wide
/// rings: the body-mass weight grows with the size and reaches its limit.
#[test]
fn larger_sizes_are_heavier_bodies() {
    let mass: Vec<f32> = SIZES_IT
        .iter()
        .map(|row| fit(&row.measurements()).0.get(TargetAxis::Weight))
        .collect();
    assert!(mass.windows(2).all(|pair| pair[0] <= pair[1]), "{mass:?}");
    assert!(
        mass[0] < -0.3 && mass[8] == WEIGHT_LIMITS[TargetAxis::Weight.index()][1],
        "{mass:?}"
    );
    // The local girth targets of the largest size stay about inside the
    // range they were drawn for.
    let (weights, _) = fit(&SIZES_IT[8].measurements());
    for axis in [
        TargetAxis::BustCirc,
        TargetAxis::UnderbustCirc,
        TargetAxis::WaistCirc,
        TargetAxis::HipsCirc,
    ] {
        assert!(
            weights.get(axis).abs() < 1.2,
            "{axis:?} {}",
            weights.get(axis)
        );
    }
}

#[test]
fn the_neutral_measurements_give_the_neutral_body() {
    let neutral = reference_measures(&BODY, &BODY.neutral);
    let (weights, result) = fit(&neutral);
    assert_eq!(weights, MorphWeights::zero());
    assert_eq!(result.residual_mm, [0.0; MEASURES]);
    assert!(result.converged);
}

/// Continuity around the sizes: one millimetre more on one measurement
/// moves every vertex by little.
#[test]
fn one_millimetre_moves_the_body_by_little() {
    let mut fitter = Fitter::new(&BODY);
    let mut weights = MorphWeights::zero();
    let mut previous = vec![Vec3A::ZERO; BODY.neutral.len()];
    let mut current = previous.clone();
    let mut worst = (0.0_f32, 0, MeasureKey::Height, 0);
    for row in &SIZES_IT {
        for key in MeasureKey::ALL {
            for offset in -CONTINUITY_SWEEP_MM..=CONTINUITY_SWEEP_MM {
                let mut target = row.measurements();
                target[key.index()] += f64::from(offset);
                fitter.fit(&target, &mut weights);
                apply_morph(&BODY, &weights, &mut current);
                if offset > -CONTINUITY_SWEEP_MM {
                    let shift = largest_shift(&current, &previous);
                    if shift > worst.0 {
                        worst = (shift, row.size, key, offset);
                    }
                }
                std::mem::swap(&mut current, &mut previous);
            }
        }
    }
    assert!(worst.0 < MAX_SHIFT_PER_MM, "{worst:?}");
}

/// Changing the waist alone leaves the other measurements where they were.
#[test]
fn the_waist_changes_alone() {
    for row in &SIZES_IT {
        for offset in [-40.0, -15.0, 15.0, 40.0] {
            let mut target = row.measurements();
            target[MeasureKey::Waist.index()] += offset;
            let (_, result) = fit(&target);
            for key in MeasureKey::ALL {
                let off = result.residual_mm[key.index()];
                assert!(
                    off.abs() < WAIST_ONLY_MM,
                    "size {} waist {offset:+}: {key:?} {off:+.3}",
                    row.size
                );
            }
        }
    }
}

/// What cannot be reached is declared, and the body is still a body.
#[test]
fn an_unreachable_measurement_is_declared_in_the_residual() {
    let mut target = SizeRow::of(42).expect("in the table").measurements();
    target[MeasureKey::Bust.index()] = 3000.0;
    let (weights, result) = fit(&target);
    let bust = result.residual_mm[MeasureKey::Bust.index()];
    assert!(bust < -1000.0, "{bust}");
    assert!(bust.abs() > REACHED_TOLERANCE_MM);
    // The compromise goes towards what was asked: the bust is larger than
    // on the size alone, the weights that enlarge it are at their limits.
    assert!(result.achieved_mm[MeasureKey::Bust.index()] > 1300.0);
    for axis in [TargetAxis::Cup, TargetAxis::BustCirc] {
        assert_eq!(
            weights.get(axis),
            WEIGHT_LIMITS[axis.index()][1],
            "{axis:?}"
        );
    }
    let positions = morphed(&BODY, &weights);
    assert!(positions.iter().all(|p| p.is_finite()));
}

#[test]
fn targets_that_are_not_numbers_are_ignored() {
    // No target at all: the neutral body.
    let (weights, result) = fit(&[f64::NAN; MEASURES]);
    assert_eq!(weights, MorphWeights::zero());
    assert!(result.residual_mm.iter().all(|r| r.is_nan()));
    assert!(result.achieved_mm.iter().all(|m| m.is_finite()));

    // One missing: the others are met.
    let mut target = SizeRow::of(46).expect("in the table").measurements();
    target[MeasureKey::Hips.index()] = f64::INFINITY;
    let (weights, result) = fit(&target);
    assert!(weights.0.iter().all(|w| w.is_finite()));
    for key in MeasureKey::ALL {
        let off = result.residual_mm[key.index()];
        if key == MeasureKey::Hips {
            assert!(!off.is_finite());
        } else {
            assert!(off.abs() < SIZE_RESIDUAL_MM, "{key:?} {off}");
        }
    }
}

#[test]
fn fit_resizes_the_weights_it_is_given() {
    let target = SizeRow::of(44).expect("in the table").measurements();
    let (expected, _) = fit(&target);
    for start in [Vec::new(), vec![9.0; 3], vec![f32::NAN; 40]] {
        let mut weights = MorphWeights(start);
        Fitter::new(&BODY).fit(&target, &mut weights);
        assert_eq!(bits(&weights), bits(&expected));
    }
}

/// The weights of size 44, under version control. A document saves the
/// measurements, not the body: if these change, every saved project opens
/// with a slightly different body, so the change must be meant.
#[test]
fn the_weights_of_size_44_are_pinned() {
    let (weights, _) = fit(&SizeRow::of(44).expect("in the table").measurements());
    for (axis, expected) in TargetAxis::ALL.into_iter().zip(PINNED_SIZE_44) {
        let off = (weights.get(axis) - expected).abs();
        assert!(
            off < PINNED_SLACK,
            "{axis:?}: {} vs {expected}",
            weights.get(axis)
        );
    }
}

/// Weights of size 44 in axis order: a slightly heavier body with a smaller
/// cup and narrower shoulders than the neutral one.
///
/// Changed once, with the decision "M2 — linea del fianco": the hip line
/// moved from the most backward point of the seat to its middle, 10 mm
/// lower, where the same body measures 10 mm more; the body of a size is a
/// little lighter for it (`Weight` was 0.829).
const PINNED_SIZE_44: [f32; TargetAxis::COUNT] = [
    0.752_549_2,
    0.005_214_778,
    -0.190_491_14,
    0.187_143_79,
    0.195_357_89,
    0.042_163_04,
    0.030_538_97,
    -0.492_690_03,
    0.0,
    0.0,
    -0.073_977_92,
    -0.003_321_386_6,
    -0.003_577_020_3,
    0.0,
    0.0,
];

/// Slack on the pinned weights: far below anything one could see (1e-5 of
/// weight is a few microns of skin), far above the rounding of the fit.
const PINNED_SLACK: f32 = 1e-5;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    /// Purity: the same measurements give the same weights bit for bit,
    /// whatever the fitter did before, and whichever fitter does it.
    #[test]
    fn fit_is_a_pure_function_of_the_measurements(seed in any::<u64>()) {
        let mut rng = Rng(seed);
        let (target, other) = (random_target(&mut rng), random_target(&mut rng));
        let mut fitter = Fitter::new(&BODY);
        let mut first = MorphWeights::zero();
        let result = fitter.fit(&target, &mut first);
        // Another fit in between, then again; and a fitter that never saw
        // anything else.
        let mut scratch = MorphWeights::zero();
        fitter.fit(&other, &mut scratch);
        let mut again = MorphWeights(vec![3.0; 2]);
        let result_again = fitter.fit(&target, &mut again);
        let (fresh, result_fresh) = fit(&target);
        prop_assert_eq!(bits(&first), bits(&again));
        prop_assert_eq!(bits(&first), bits(&fresh));
        for other in [result_again, result_fresh] {
            prop_assert_eq!(result.achieved_mm.map(f64::to_bits), other.achieved_mm.map(f64::to_bits));
            prop_assert_eq!(result.converged, other.converged);
        }
    }

    /// Whatever is asked, the weights are finite and inside their limits,
    /// the axes the fit does not use stay at zero, and the account is
    /// consistent.
    #[test]
    fn fit_stays_inside_the_limits(seed in any::<u64>(), wild in any::<bool>()) {
        let mut rng = Rng(seed);
        let mut target = random_target(&mut rng);
        if wild {
            // Far from any body, and sometimes not a number.
            for value in &mut target {
                *value = match rng.next_u64() % 6 {
                    0 => rng.between(-5000.0, 5000.0),
                    1 => f64::NAN,
                    2 => f64::INFINITY,
                    _ => *value,
                };
            }
        }
        let (weights, result) = fit(&target);
        prop_assert_eq!(weights.0.len(), TargetAxis::COUNT);
        for axis in TargetAxis::ALL {
            let [low, high] = WEIGHT_LIMITS[axis.index()];
            let w = weights.get(axis);
            prop_assert!(w >= low && w <= high, "{axis:?} {w}");
        }
        for (k, asked) in target.iter().enumerate() {
            prop_assert!(result.achieved_mm[k].is_finite());
            let expected = result.achieved_mm[k] - asked;
            prop_assert!(result.residual_mm[k] == expected || expected.is_nan());
        }
    }

    /// Measurements that a body of the table can take are met.
    #[test]
    fn measurements_near_a_size_are_reached(seed in any::<u64>()) {
        let mut rng = Rng(seed);
        let rows = SIZES_IT.len() as u64;
        #[allow(clippy::cast_possible_truncation)]
        let row = &SIZES_IT[(rng.next_u64() % rows) as usize];
        let mut target = row.measurements();
        // Half a size up or down on every girth, a little on the lengths.
        for (value, spread) in target.iter_mut().zip([60.0, 20.0, 20.0, 20.0, 20.0, 10.0, 30.0, 15.0]) {
            *value += rng.between(-spread, spread);
        }
        let (_, result) = fit(&target);
        for key in MeasureKey::ALL {
            let off = result.residual_mm[key.index()];
            prop_assert!(off.abs() < NEAR_SIZE_RESIDUAL_MM, "{key:?} {off:+.3}, target {target:?}");
        }
    }
}

// ---------------------------------------------------------------------------
// Reachable ranges
// ---------------------------------------------------------------------------

#[test]
fn reachable_ranges_hold_the_table_and_the_proposed_sliders() {
    let ranges = reachable_ranges(&BODY);
    let neutral = reference_measures(&BODY, &BODY.neutral);
    for key in MeasureKey::ALL {
        let k = key.index();
        let (low, high) = ranges[k];
        assert!(
            low < neutral[k] && neutral[k] < high,
            "{key:?}: {low} .. {high}"
        );
        // The sliders proposed for the document are inside…
        let (min, max) = PROPOSED_RANGES_MM[k];
        assert!(low <= min && max <= high, "{key:?}: {low} .. {high}");
        // …on the 5 mm grid of the interface, and hold every size and the
        // defaults with room to spare.
        assert!(min % 5.0 == 0.0 && max % 5.0 == 0.0);
        for row in &SIZES_IT {
            let value = row.measurements()[k];
            assert!(min <= value && value <= max, "{key:?} of size {}", row.size);
        }
    }
    // The values measured when the task was done, mm: if the body or the
    // limits of the weights change, these move and the proposal is to be
    // looked at again.
    let expected = [
        (1334.0, 2065.0),
        (383.0, 1689.0),
        (387.0, 1436.0),
        (365.0, 1161.0),
        (611.0, 1478.0),
        (313.0, 558.0),
        (265.0, 783.0),
        (182.0, 464.0),
    ];
    for (key, ((low, high), (expected_low, expected_high))) in
        MeasureKey::ALL.iter().zip(ranges.iter().zip(expected))
    {
        assert!((low - expected_low).abs() < 1.0, "{key:?} low {low}");
        assert!((high - expected_high).abs() < 1.0, "{key:?} high {high}");
    }
}

/// Values of a slider that are reached from the default body beyond the end
/// of the stretch of reached values: the known exceptions to "never isolated
/// points", mm. With the underbust 25 mm under the bust, far from any real
/// body, the fit jumps to its other branch (the body-mass weight changes
/// sign: the limit declared in the docs of `body::fit`) and lands 4.98 mm
/// from the request, inside the 5 mm of `REACHED_TOLERANCE_MM`; at 845 and
/// 850 it is still on the first branch, 6.7 and 8.4 mm away. Before the hip
/// line moved (decision "M2 — linea del fianco") the jump was at 860, with
/// 5.99 mm: the same jump, just outside the tolerance.
const ISOLATED_REACHED: [(MeasureKey, f64); 1] = [(MeasureKey::Underbust, 855.0)];

/// Every value of a proposed slider is reached from the default body, the
/// other seven staying where they are, or the fit says it is not.
#[test]
fn the_default_body_follows_each_slider() {
    let base = SizeRow::of(DEFAULT_SIZE)
        .expect("in the table")
        .measurements();
    let mut fitter = Fitter::new(&BODY);
    let mut weights = MorphWeights::zero();
    for key in MeasureKey::ALL {
        let (min, max) = PROPOSED_RANGES_MM[key.index()];
        let mut reached = Vec::new();
        let mut value = min;
        while value <= max {
            let mut target = base;
            target[key.index()] = value;
            let result = fitter.fit(&target, &mut weights);
            if result
                .residual_mm
                .iter()
                .all(|r| r.abs() <= REACHED_TOLERANCE_MM)
            {
                reached.push(value);
            }
            value += 5.0;
        }
        // The values reached are one stretch around the default, never
        // isolated points; lengths and hips are reached everywhere.
        for (_, value) in ISOLATED_REACHED.iter().filter(|(k, _)| *k == key) {
            assert!(
                reached.contains(value),
                "{key:?} {value} is no longer reached"
            );
            reached.retain(|v| v != value);
        }
        let stretch = reached.windows(2).all(|pair| pair[1] - pair[0] == 5.0);
        assert!(stretch, "{key:?}: {reached:?}");
        assert!(reached.contains(&base[key.index()]), "{key:?}");
        if matches!(
            key,
            MeasureKey::Hips | MeasureKey::ArmLength | MeasureKey::Rise | MeasureKey::Shoulders
        ) {
            assert_eq!(
                (reached[0], reached[reached.len() - 1]),
                (min, max),
                "{key:?}"
            );
        }
    }
}

// ---------------------------------------------------------------------------
// Normals
// ---------------------------------------------------------------------------

/// On the smallest, the middle and the largest size: every normal has
/// length one, and a point just off the skin along it is outside the body.
///
/// "Outside" is decided by a ray, not by the faces around the vertex (which
/// is how the normal is computed): from a point outside a closed surface,
/// the first thing a ray meets, if anything, is the outer side of a face;
/// from a point inside, the inner side.
#[test]
fn normals_point_out_of_the_body() {
    let topo = &BODY.topology;
    for size in [38, 44, 54] {
        let (weights, _) = fit(&SizeRow::of(size).expect("in the table").measurements());
        let positions = morphed(&BODY, &weights);
        let mut normals = vec![Vec3A::ZERO; positions.len()];
        vertex_normals(topo, &positions, &mut normals);
        let bvh = Bvh::build(topo, &positions);
        let mut inside = 0;
        for (p, n) in positions.iter().zip(&normals) {
            assert!((n.length() - 1.0).abs() < 1e-5, "size {size}: {n}");
            let ray = Ray::new(*p + *n * OUTSIDE_PROBE_MM, *n);
            if bvh
                .raycast(topo, &positions, &ray, f32::INFINITY)
                .is_some_and(|hit| !hit.front_facing)
            {
                inside += 1;
            }
        }
        assert!(
            inside <= FOLD_VERTICES,
            "size {size}: {inside} probes inside the body"
        );
    }
}

// ---------------------------------------------------------------------------
// Side line and hip line on the sizes (decision "M2 — linea del fianco")
// ---------------------------------------------------------------------------

/// The body of a size and its reference lines on it.
struct Sized {
    positions: Vec<Vec3A>,
}

impl Sized {
    fn of(row: &SizeRow) -> Self {
        let (weights, _) = fit(&row.measurements());
        Self {
            positions: morphed(&BODY, &weights),
        }
    }

    fn line(&self, key: RefLineKey) -> Vec<DVec3> {
        let path = BODY.refs.line(key).expect("the body has every line");
        path.points
            .iter()
            .map(|p| p.position_f64(&BODY.topology, &self.positions))
            .collect()
    }

    fn landmark(&self, key: LandmarkKey) -> DVec3 {
        BODY.refs
            .landmark_position(key, &BODY.topology, &self.positions)
            .expect("the body has every landmark")
    }

    /// How far back the trunk reaches at height `y`, seen from the side.
    fn seat_depth(&self, y: f64) -> f64 {
        let field: Vec<f64> = self.positions.iter().map(|p| f64::from(p.y) - y).collect();
        section_loops(&BODY.topology, &field)
            .expect("a closed body")
            .iter()
            .map(|path| -> Vec<DVec3> {
                path.points
                    .iter()
                    .map(|p| p.position_f64(&BODY.topology, &self.positions))
                    .collect()
            })
            .filter(|ring| ring.iter().any(|p| p.x > 1.0) && ring.iter().any(|p| p.x < -1.0))
            .flatten()
            .map(|p| -p.z)
            .fold(f64::NEG_INFINITY, f64::max)
    }
}

/// The point of the segment from `a` to `b` closest to `p`, as a parameter.
fn closest_parameter(a: DVec3, b: DVec3, p: DVec3) -> f64 {
    let along = b - a;
    if along.length_squared() == 0.0 {
        0.0
    } else {
        ((p - a).dot(along) / along.length_squared()).clamp(0.0, 1.0)
    }
}

/// Front arc and back arc, mm, into which the point of `ring` closest to `p`
/// splits its left half, and how far `p` is from the ring. `ring` is a girth:
/// it starts on the centre front and goes round by the body's left.
fn half_arcs(ring: &[DVec3], p: DVec3) -> (f64, f64, f64) {
    // On a morphed body the centre back is on the plane of symmetry only to
    // the rounding.
    let back = (1..ring.len())
        .filter(|&i| ring[i].z < 0.0)
        .min_by(|&i, &j| ring[i].x.abs().total_cmp(&ring[j].x.abs()))
        .expect("the ring goes round the back");
    let (mut walked, mut front, mut nearest) = (0.0, 0.0, f64::INFINITY);
    for i in 0..back {
        let (a, b) = (ring[i], ring[i + 1]);
        let t = closest_parameter(a, b, p);
        let distance = a.lerp(b, t).distance(p);
        if distance < nearest {
            (nearest, front) = (distance, walked + t * a.distance(b));
        }
        walked += a.distance(b);
    }
    (front, walked - front, nearest)
}

/// The point of the polyline `line` closest to the closed polyline `ring`:
/// where the two cross.
fn crossing(line: &[DVec3], ring: &[DVec3]) -> DVec3 {
    let mut best = (f64::INFINITY, DVec3::ZERO);
    for w in line.windows(2) {
        for i in 0..ring.len() {
            let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
            // Closest points of two segments, by alternating projections:
            // exact when they cross, close enough when they do not.
            let (mut s, mut t) = (0.5, 0.5);
            for _ in 0..8 {
                s = closest_parameter(w[0], w[1], a.lerp(b, t));
                t = closest_parameter(a, b, w[0].lerp(w[1], s));
            }
            let p = w[0].lerp(w[1], s);
            let distance = p.distance(a.lerp(b, t));
            if distance < best.0 {
                best = (distance, p);
            }
        }
    }
    best.1
}

/// On the body of every size the side line gives the front and the back
/// nearly the same width at the waist and at the hips.
#[test]
fn the_side_line_balances_every_size() {
    for row in &SIZES_IT {
        let body = Sized::of(row);
        let side = body.line(RefLineKey::SideL);
        for (name, ring, at) in [
            (
                "waist",
                body.line(RefLineKey::Waist),
                body.landmark(LandmarkKey::WaistSideL),
            ),
            {
                let hips = body.line(RefLineKey::Hips);
                let at = crossing(&side, &hips);
                ("hips", hips, at)
            },
        ] {
            let (front, back, off) = half_arcs(&ring, at);
            assert!(
                off < 0.01,
                "size {} {name}: {off} mm off the line",
                row.size
            );
            assert!(
                (front - back).abs() < SIZE_SIDE_BALANCE_MM,
                "size {} {name}: front {front}, back {back}",
                row.size
            );
        }
        // The side line still starts under the arm and runs down the side.
        assert_eq!(side[0], body.landmark(LandmarkKey::UnderarmL));
        assert!(side.iter().all(|p| p.x > 0.0));
    }
}

/// On the body of every size the hip line passes over the middle of the
/// seat: the stretch where the buttocks are within `SEAT_PLATEAU_MM` of
/// their most backward point.
#[test]
fn the_hip_line_is_on_the_seat_of_every_size() {
    for row in &SIZES_IT {
        let body = Sized::of(row);
        let hips = body.line(RefLineKey::Hips);
        let rear = hips
            .iter()
            .copied()
            .min_by(|a, b| a.z.total_cmp(&b.z))
            .expect("points");
        let (crotch, waist) = (
            body.landmark(LandmarkKey::Crotch).y,
            body.landmark(LandmarkKey::WaistBack).y,
        );
        let profile: Vec<(f64, f64)> = (20..500_u32)
            .map(|k| crotch + f64::from(k))
            .take_while(|&y| y < waist - 20.0)
            .map(|y| (y, body.seat_depth(y)))
            .collect();
        let deepest = profile.iter().map(|p| p.1).fold(f64::MIN, f64::max);
        let seat: Vec<f64> = profile
            .iter()
            .filter(|p| p.1 >= deepest - SEAT_PLATEAU_MM)
            .map(|p| p.0)
            .collect();
        let (low, high) = (seat[0], seat[seat.len() - 1]);
        assert!(
            (rear.y - f64::midpoint(low, high)).abs() < SIZE_SEAT_MIDDLE_MM,
            "size {}: hip line at {}, seat from {low} to {high}",
            row.size,
            rear.y
        );
        assert!(
            deepest + rear.z < SIZE_SEAT_DEPTH_MM,
            "size {}: hip line {} mm in front of the seat",
            row.size,
            deepest + rear.z
        );
    }
}
