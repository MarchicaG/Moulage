//! The girths a garment has to get past (M8-T01, `mou_mesh::body::passage`), on
//! the versioned body at the nine sizes: the values, against a plain
//! reckoning of foot and hand and against the measurements of the body; the
//! invariants on any body the weights give; the bodies that have none.

#![cfg(feature = "body")]
// The names of the geometry: a plane of `u` and `v`, an edge from `p` to `q`.
#![allow(clippy::many_single_char_names, clippy::similar_names)]

use glam::{DVec2, Vec3A};
use mou_math::convex_hull_perimeter;
use mou_mesh::FaceId;
use mou_mesh::body::passage::{
    ADULT_FOOT_MM, ADULT_HAND_MM, ADULT_HEAD_MM, KNUCKLES_MM, adult_shoulders_mm,
};
use mou_mesh::body::{
    BodyAsset, BodyRefs, Fitter, LandmarkKey, MeasureKey, MorphWeights, PassageGirths,
    PassageWorkspace, SIZES_IT, SizeRow, TargetAxis, TrunkGirths, WEIGHT_LIMITS, apply_morph,
    passage_girths,
};
use proptest::prelude::*;

/// The asset under version control.
const ASSET: &[u8] = include_bytes!("../../../assets/body/female-v1.moubody");

/// The girths of the body, mm, by size: head, hand, foot, bust, shoulders, hips.
const EXPECTED: [(u32, [f64; 6]); 9] = [
    (38, [517.1, 185.3, 246.6, 800.0, 841.9, 860.0]),
    (40, [517.4, 185.5, 246.2, 840.0, 879.0, 900.0]),
    (42, [517.8, 185.7, 246.1, 880.0, 912.0, 940.0]),
    (44, [518.0, 185.7, 246.3, 920.0, 941.3, 980.0]),
    (46, [518.2, 185.8, 246.4, 960.0, 974.4, 1020.0]),
    (48, [518.5, 185.9, 246.7, 1020.0, 1033.2, 1080.0]),
    (50, [518.6, 185.9, 246.8, 1060.0, 1073.8, 1120.0]),
    (52, [518.6, 185.9, 246.8, 1100.0, 1108.6, 1160.0]),
    (54, [518.6, 185.9, 246.8, 1140.0, 1141.5, 1200.0]),
];

/// The values above are rounded to 0.1 mm.
const EXPECTED_TOL_MM: f64 = 0.06;

/// The plain reckoning takes only the edges that cross the plane, not the
/// vertices on it. The heel is a vertex on the plane of the foot, so it left the
/// heel out: 1.5 mm less.
const PLAIN_TOL_MM: f64 = 2.0;

fn body() -> BodyAsset {
    BodyAsset::decode(ASSET).expect("the versioned asset decodes")
}

fn skin_of(asset: &BodyAsset, row: &SizeRow) -> Vec<Vec3A> {
    let mut weights = MorphWeights::zero();
    assert!(
        Fitter::new(asset)
            .fit(&row.measurements(), &mut weights)
            .converged
    );
    morphed(asset, &weights)
}

fn morphed(asset: &BodyAsset, weights: &MorphWeights) -> Vec<Vec3A> {
    let mut skin = vec![Vec3A::ZERO; asset.neutral.len()];
    apply_morph(asset, weights, &mut skin);
    skin
}

fn list(g: &PassageGirths) -> [f64; 6] {
    [g.head, g.hand, g.foot, g.bust, g.shoulders, g.hips].map(|g| g.body_mm)
}

/// The tape round the section of the left half within `reach` of `at` by the
/// plane of `u` and `v` through it: the one the tests of the trousers and of
/// the long sleeve had before this module (M7).
fn plain(asset: &BodyAsset, skin: &[Vec3A], at: Vec3A, [u, v]: [Vec3A; 2], reach: f32) -> f64 {
    let n = u.cross(v);
    let mut points = Vec::new();
    for f in 0..asset.topology.face_count() {
        let corners = asset
            .topology
            .face_vertices(FaceId(f))
            .map(|v| skin[v.index()]);
        for k in 0..3 {
            let (p, q) = (corners[k], corners[(k + 1) % 3]);
            let (dp, dq) = ((p - at).dot(n), (q - at).dot(n));
            if dp * dq < 0.0 && p.x > 0.0 && p.distance(at) < reach {
                let x = p.lerp(q, dp / (dp - dq));
                points.push(DVec2::new(f64::from(x.dot(u)), f64::from(x.dot(v))));
            }
        }
    }
    convex_hull_perimeter(&points, &mut Vec::new())
}

fn plain_foot(asset: &BodyAsset, skin: &[Vec3A]) -> f64 {
    let heel = skin
        .iter()
        .copied()
        .filter(|p| p.x > 0.0 && p.y < 30.0)
        .min_by(|a, b| a.z.total_cmp(&b.z))
        .expect("a heel");
    (30_u8..60)
        .map(|deg| {
            let (sin, cos) = f32::from(deg).to_radians().sin_cos();
            plain(
                asset,
                skin,
                heel,
                [Vec3A::X, Vec3A::new(0.0, sin, cos)],
                180.0,
            )
        })
        .fold(f64::MAX, f64::min)
}

fn plain_hand(asset: &BodyAsset, skin: &[Vec3A]) -> f64 {
    let at = |key| {
        let at = asset.refs.landmark_position(key, &asset.topology, skin);
        at.expect("a landmark").as_vec3a()
    };
    let (elbow, wrist) = (at(LandmarkKey::ElbowL), at(LandmarkKey::WristL));
    let n = (wrist - elbow).normalize();
    let u = n.cross(Vec3A::Y).normalize();
    #[allow(clippy::cast_possible_truncation)]
    let middle = wrist + n * KNUCKLES_MM as f32;
    plain(asset, skin, middle, [u, n.cross(u)], 90.0)
}

#[test]
fn the_girths_of_the_nine_sizes() {
    let asset = body();
    let mut ws = PassageWorkspace::default();
    let mut found = Vec::new();
    println!("| size | head | hand | foot | bust | shoulders | hips | plain foot | plain hand |");
    for row in &SIZES_IT {
        let skin = skin_of(&asset, row);
        let girths = passage_girths(&asset, &skin, &mut ws);
        let all = list(&girths);
        let was = [plain_foot(&asset, &skin), plain_hand(&asset, &skin)];
        println!("| {} | {all:.1?} | {was:.2?} |", row.size);
        found.push((row.size, all));

        // f32 in the plain one: a hair under is the rounding.
        for (now, was) in [girths.foot, girths.hand].iter().zip(was) {
            let more = now.body_mm - was;
            assert!((-0.01..PLAIN_TOL_MM).contains(&more), "{now:?}, was {was}");
        }
        // The same tape on the same line, to the bit.
        let measures = asset
            .measures
            .evaluate(&asset.refs, &asset.topology, &skin)
            .expect("the measurements");
        for (girth, key) in [
            (girths.bust, MeasureKey::Bust),
            (girths.hips, MeasureKey::Hips),
        ] {
            assert_eq!(
                girth.body_mm.to_bits(),
                measures[key.index()].to_bits(),
                "{key:?}"
            );
        }
        // The body is small of head and foot: the woman of the survey says.
        assert!(girths.head.body_mm < ADULT_HEAD_MM && girths.foot.body_mm < ADULT_FOOT_MM);
        let needed = |girth: mou_mesh::body::Girth, adult: f64| girth.needed_mm() >= adult;
        assert!(needed(girths.head, ADULT_HEAD_MM));
        assert!(needed(girths.hand, ADULT_HAND_MM));
        assert!(needed(girths.foot, ADULT_FOOT_MM));
        for girth in [girths.bust, girths.hips] {
            assert_eq!(girth.adult_mm, None);
        }
        // Over the arms, by the bust; the body without them passes it from size 52.
        let adult = adult_shoulders_mm(girths.bust.body_mm);
        assert_eq!(girths.shoulders.adult_mm, Some(adult));
        assert_eq!(girths.shoulders.body_mm > adult, row.size >= 52);
    }
    assert_eq!(found.len(), EXPECTED.len());
    for ((size, all), (want_size, want)) in found.iter().zip(&EXPECTED) {
        assert_eq!(size, want_size);
        for (a, b) in all.iter().zip(want) {
            assert!((a - b).abs() < EXPECTED_TOL_MM, "{size}: {all:.1?}");
        }
    }
}

/// The tapes of the trunk pass by those of the waist and of the hips, which are measured on their lines,
/// and from the waist down they do not jump: a hem is lengthened to them.
#[test]
fn the_trunk_at_every_height() {
    let asset = body();
    let mut ws = PassageWorkspace::default();
    let mut trunk = TrunkGirths::default();
    for row in &SIZES_IT {
        let skin = skin_of(&asset, row);
        trunk.measure(&asset, &skin, &mut ws);
        let height = |key| {
            let at = asset.refs.landmark_position(key, &asset.topology, &skin);
            at.expect("a landmark").y
        };
        let (crotch, armpit) = (height(LandmarkKey::Crotch), height(LandmarkKey::UnderarmL));
        assert_eq!(trunk.at(crotch - 1.0), None);
        assert_eq!(trunk.at(armpit + 20.0), None);
        assert_eq!(trunk.at(f64::NAN), None);
        assert_eq!(trunk.below(armpit + 20.0).count(), 0);

        let measures = asset
            .measures
            .evaluate(&asset.refs, &asset.topology, &skin)
            .expect("the measurements");
        let (waist, hips) = (
            measures[MeasureKey::Waist.index()],
            measures[MeasureKey::Hips.index()],
        );
        let tapes: Vec<(f64, f64)> = trunk.below(armpit - 20.0).collect();
        let least = tapes.iter().map(|t| t.1).fold(f64::MAX, f64::min);
        let (hip_y, most) = tapes
            .iter()
            .filter(|t| t.0 < crotch + 0.5 * (armpit - crotch))
            .fold((0.0, 0.0), |a, &t| if t.1 > a.1 { t } else { a });
        println!(
            "{}: waist {waist:.0}, least {least:.1}; hips {hips:.0}, most {most:.1} at {hip_y:.0}",
            row.size
        );
        assert!((least - waist).abs() < 0.02 * waist);
        // A little under the line of the hips the thighs are wider than it.
        assert!((hips - 0.5..1.05 * hips).contains(&most));
        let mut under_waist = false;
        for pair in tapes.windows(2) {
            let ([y, tape], [lower, next]) = ([pair[0].0, pair[0].1], [pair[1].0, pair[1].1]);
            assert!(lower < y);
            // From the waist down no jump, 3 mm of tape at most for each of height; under the bust the
            // fold of the breast is steeper.
            if tape < 1.001 * least {
                under_waist = true;
            }
            let step = (next - tape).abs();
            assert!(!under_waist || step < 3.0 * (y - lower), "{pair:?}");
            // Between two of them, evenly.
            let middle = trunk.at(y.midpoint(lower)).expect("the trunk");
            assert!((middle - tape.midpoint(next)).abs() < 1e-6);
        }
    }
    // Not of this body, not a number, a point: none.
    for skin in [
        vec![],
        vec![Vec3A::NAN; asset.neutral.len()],
        vec![Vec3A::ZERO; asset.neutral.len()],
    ] {
        trunk.measure(&asset, &skin, &mut ws);
        assert_eq!(trunk.at(0.0), None);
        assert_eq!(trunk.below(1000.0).count(), 0);
    }
}

#[test]
fn a_body_that_has_no_girth_has_nan() {
    let asset = body();
    let mut ws = PassageWorkspace::default();
    let nan = |g: &PassageGirths| list(g).map(f64::is_nan);

    // A skin that is not of this body, and one that is not a number.
    assert_eq!(nan(&passage_girths(&asset, &[], &mut ws)), [true; 6]);
    let broken = vec![Vec3A::NAN; asset.neutral.len()];
    let girths = passage_girths(&asset, &broken, &mut ws);
    assert_eq!(nan(&girths), [true; 6]);
    assert!(girths.foot.needed_mm().is_nan(), "not that of the survey");

    // Everything in one point: no plane to cut the hand with, no section.
    let point = vec![Vec3A::ZERO; asset.neutral.len()];
    let girths = passage_girths(&asset, &point, &mut ws);
    assert!(girths.hand.body_mm.is_nan() && girths.foot.body_mm.is_nan());

    // No references: the foot alone asks for none.
    let mut bare = asset.clone();
    bare.refs = BodyRefs::default();
    let girths = passage_girths(&bare, &asset.neutral, &mut ws);
    assert_eq!(nan(&girths), [true, true, false, true, true, true]);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(24))]

    /// On any body the weights give: every girth is there, a workspace used
    /// before changes nothing, and where the body stands neither.
    #[test]
    fn any_body_has_its_girths(
        shares in prop::collection::vec(-1.0_f32..1.0, TargetAxis::COUNT),
        forward in -500.0_f32..500.0,
    ) {
        let asset = body();
        let mut weights = MorphWeights::zero();
        for (axis, share) in TargetAxis::ALL.into_iter().zip(&shares) {
            let [low, high] = WEIGHT_LIMITS[axis.index()];
            weights.set(axis, if *share < 0.0 { -share * low } else { share * high });
        }
        let mut skin = morphed(&asset, &weights);
        let mut ws = PassageWorkspace::default();
        let girths = passage_girths(&asset, &skin, &mut ws);
        for mm in list(&girths) {
            prop_assert!((100.0..3000.0).contains(&mm), "{girths:?}");
        }
        prop_assert_eq!(passage_girths(&asset, &skin, &mut ws), girths);

        for p in &mut skin {
            p.z += forward;
        }
        let moved = passage_girths(&asset, &skin, &mut ws);
        for (a, b) in list(&moved).iter().zip(list(&girths)) {
            // The rounding of the positions to f32.
            prop_assert!((a - b).abs() < 0.02, "{moved:?} {girths:?}");
        }
    }
}

/// The line goes through the means of the survey: chest 946.9 mm, shoulders 1028.2.
#[test]
fn the_shoulders_of_the_mean_woman() {
    assert!((adult_shoulders_mm(946.9) - 1028.2).abs() < 0.1);
}
