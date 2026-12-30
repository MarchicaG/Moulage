//! The side of the large sizes (`body/flank.rs`): what the fill above and below the hips moves,
//! and above all what it must not move.

use std::sync::LazyLock;

use glam::Vec3A;
use mou_mesh::body::zones::FaceZone;
use mou_mesh::body::{
    BodyAsset, FLANK_START, Fitter, MeasureKey, MorphWeights, REACHED_TOLERANCE_MM, SIZES_IT,
    TargetAxis, WEIGHT_LIMITS, apply_morph,
};
use mou_mesh::{FaceId, Topology};
use proptest::prelude::*;

static BODY: LazyLock<BodyAsset> = LazyLock::new(|| {
    BodyAsset::decode(include_bytes!("../../../assets/body/female-v1.moubody")).expect("the asset")
});

/// The largest move of a vertex at the size 54, mm. Measured: 12.2.
const LARGEST_MOVE_MM: f32 = 13.0;
/// The outline of the skin seen from the front turns by at most this at the hips, degrees,
/// between two chords of 100 mm. Measured without the fill: 20.2 at the 48, 28.7 at the 54.
const TURN_DEG: f32 = 21.0;
const CHORD_MM: f32 = 100.0;

/// The body with the fill, and the plain sum of the targets put on the ground, as `apply_morph`
/// computes it without the fill.
fn filled_and_plain(w: &MorphWeights) -> (Vec<Vec3A>, Vec<Vec3A>) {
    let mut filled = vec![Vec3A::ZERO; BODY.neutral.len()];
    apply_morph(&BODY, w, &mut filled);
    let mut plain = BODY.neutral.clone();
    for target in &BODY.targets {
        let weight = w.of_target(target.key);
        if weight != 0.0 {
            for (&v, delta) in target.indices.iter().zip(&target.deltas) {
                plain[v as usize] += Vec3A::from_array(*delta) * weight;
            }
        }
    }
    let low = |p: &[Vec3A]| p.iter().fold(f32::INFINITY, |low, p| low.min(p.y));
    let shift = low(&BODY.neutral) - low(&plain);
    if shift != 0.0 {
        for p in &mut plain {
            p.y += shift;
        }
    }
    (filled, plain)
}

fn normal(topo: &Topology, pos: &[Vec3A], face: u32) -> Vec3A {
    let [a, b, c] = topo.face_vertices(FaceId(face)).map(|v| pos[v.0 as usize]);
    (b - a).cross(c - a)
}

/// The largest |x| of the section at the height `level`, the arms left out.
fn outline(pos: &[Vec3A], level: f32) -> f32 {
    let mut most = 0.0_f32;
    for f in 0..BODY.topology.face_count() {
        let corners = BODY
            .topology
            .face_vertices(FaceId(f))
            .map(|v| pos[v.0 as usize]);
        for k in 0..3 {
            let (a, b) = (corners[k], corners[(k + 1) % 3]);
            if (a.y > level) != (b.y > level) {
                let x = (a.x + (b.x - a.x) * (level - a.y) / (b.y - a.y)).abs();
                if x < 300.0 {
                    most = most.max(x);
                }
            }
        }
    }
    most
}

#[test]
fn the_sizes_up_to_the_48_are_the_plain_morph_to_the_bit() {
    let mut fitter = Fitter::new(&BODY);
    let mut w = MorphWeights::zero();
    for row in &SIZES_IT {
        fitter.fit(&row.measurements(), &mut w);
        let (filled, plain) = filled_and_plain(&w);
        let most = filled
            .iter()
            .zip(&plain)
            .fold(0.0_f32, |most, (a, b)| most.max(a.distance(*b)));
        println!("{}: moved by {most:.2} mm at most", row.size);
        if row.size <= 48 {
            assert_eq!(filled, plain, "size {}", row.size);
        } else {
            assert!(
                most > 0.0 && most <= LARGEST_MOVE_MM,
                "{}: {most}",
                row.size
            );
        }
    }
}

#[test]
fn every_size_keeps_its_measurements() {
    let mut fitter = Fitter::new(&BODY);
    let mut w = MorphWeights::zero();
    for row in &SIZES_IT {
        let target = row.measurements();
        fitter.fit(&target, &mut w);
        let (filled, plain) = filled_and_plain(&w);
        let measure = |pos: &[Vec3A]| {
            BODY.measures
                .evaluate(&BODY.refs, &BODY.topology, pos)
                .expect("measured")
        };
        let (with, without) = (measure(&filled), measure(&plain));
        assert_eq!(with, without, "size {}", row.size);
        for key in [MeasureKey::Bust, MeasureKey::Waist, MeasureKey::Hips] {
            let off = with[key.index()] - target[key.index()];
            assert!(
                off.abs() <= REACHED_TOLERANCE_MM,
                "{} {key:?}: {off}",
                row.size
            );
        }
    }
}

#[test]
fn no_size_has_a_bump_at_the_hips() {
    let hips = BODY
        .refs
        .line(mou_mesh::body::RefLineKey::Hips)
        .expect("the line of the hips");
    let mut fitter = Fitter::new(&BODY);
    let mut w = MorphWeights::zero();
    for row in &SIZES_IT {
        fitter.fit(&row.measurements(), &mut w);
        let (filled, _) = filled_and_plain(&w);
        let y0 = hips.points[0].position(&BODY.topology, &filled).y;
        let lean = |over: f32, under: f32| ((under - over) / CHORD_MM).atan().to_degrees();
        for step in -14_i8..=8 {
            let y = y0 + 10.0 * f32::from(step);
            let [over, at, under] = [y + CHORD_MM, y, y - CHORD_MM].map(|y| outline(&filled, y));
            let turn = lean(over, at) - lean(at, under);
            assert!(
                turn <= TURN_DEG,
                "{}: {turn:.1}° at {:.0}",
                row.size,
                y - y0
            );
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    /// Whatever the weights: only the outer side of trunk and thighs moves, outwards and level;
    /// the arms stay, the body stays its own mirror image, no face is turned over by the fill.
    #[test]
    fn the_fill_only_widens_the_side(shares in prop::array::uniform15(0.0_f32..=1.0)) {
        let w = MorphWeights(
            WEIGHT_LIMITS.iter().zip(shares).map(|([lo, hi], s)| lo + (hi - lo) * s).collect(),
        );
        let (filled, plain) = filled_and_plain(&w);
        if w.get(TargetAxis::HipsCirc) <= FLANK_START {
            prop_assert_eq!(&filled, &plain);
        }
        for ((p, q), n) in filled.iter().zip(&plain).zip(&BODY.neutral) {
            prop_assert_eq!((p.y, p.z), (q.y, q.z));
            prop_assert!((p.x - q.x) * n.x >= 0.0);
        }
        for f in 0..BODY.topology.face_count() {
            let corners = BODY.topology.face_vertices(FaceId(f)).map(|v| v.0 as usize);
            let moved = corners.iter().any(|&v| filled[v] != plain[v]);
            let zone = BODY.zones[f as usize];
            prop_assert!(!moved || zone == FaceZone::NONE, "face {} of {:?} moved", f, zone);
            if moved {
                let (a, b) = (normal(&BODY.topology, &filled, f), normal(&BODY.topology, &plain, f));
                prop_assert!(a.dot(b) > 0.0, "face {} is turned over", f);
            }
        }
    }
}
