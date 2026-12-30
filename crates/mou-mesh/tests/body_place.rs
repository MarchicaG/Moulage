//! Tests of the placements by the references (`mou_mesh::body::place`, M6-T03), on the real
//! body: the tailoring form at the nine sizes of the table (the surface the lines of a
//! document lie on) and random bodies with measurements in the range of the table, skin and
//! form.
//!
//! - every placement the sketches of M6 use is found;
//! - every point found is a point of the surface, and of the line it was placed on;
//! - `on_ref_line` at `t = 0` and `t = 1` is the two landmarks;
//! - `on_ref_line` moves forwards along the line as `t` grows;
//! - a crossing of a girth with a centre or side line is where the landmark of that crossing
//!   is, when the body has one (the waist): a known answer.

#![cfg(feature = "body")]
// a, b, p, n, t are the usual names of a segment and a point.
#![allow(clippy::many_single_char_names)]

use glam::Vec3A;
use mou_mesh::body::{
    BodyAsset, Fitter, FormStencil, FormWorkspace, Half, LandmarkKey as L, MeasureKey,
    MorphWeights, Placer, RING_TIE_SHARE, RefLineKey as R, RefPoints, SIZES_IT, apply_form,
    apply_morph, ring_goes_forward,
};
use mou_mesh::{PathPoint, SurfacePoint, Topology};
use proptest::prelude::*;

/// The asset under version control.
const ASSET: &[u8] = include_bytes!("../../../assets/body/female-v1.moubody");

/// How far two positions that should coincide may be, mm: the rounding of `f32` positions
/// at 2 m, with room to spare.
const SAME_POINT_MM: f32 = 1e-3;

/// How far a point placed inside a face may be from the line it was placed on, mm: a
/// barycentric coordinate below `BARY_SNAP` (1e-4) is snapped to 0, which moves the point
/// onto the edge by up to 1e-4 of the edge length, about 5 µm on the longest edges of the
/// body (49 mm). Found by the proptest: 1.3 µm off a taut line of a body in range.
const ON_LINE_MM: f32 = 5e-3;

/// How far a crossing found by sampling may be from the line it crosses, mm: the samples
/// are at most 1 mm apart on lines with points every 5 to 25 mm.
const CROSSING_MM: f32 = 1.0;

/// How far the crossing of the waist with a centre or side line may be from the landmark
/// the asset puts there, mm: the landmark is a point of both lines, the crossing a sample
/// of the waist.
const KNOWN_CROSSING_MM: f32 = 1.0;

/// The `onLine` placements: a line and two landmarks on it, from first the way it runs.
/// The four quarters of the waist and the two side lines are those of the sketches of M6
/// (`docs/plans/M6-note.md`, "Da M6-T01"); the others are every other line that has two
/// landmarks on it.
const ON_LINE: [(R, L, L); 13] = [
    (R::Waist, L::WaistFront, L::WaistSideL),
    (R::Waist, L::WaistSideL, L::WaistBack),
    (R::Waist, L::WaistBack, L::WaistSideR),
    (R::Waist, L::WaistSideR, L::WaistFront),
    (R::SideL, L::UnderarmL, L::WaistSideL),
    (R::SideR, L::UnderarmR, L::WaistSideR),
    (R::CenterFront, L::NeckFront, L::WaistFront),
    (R::CenterBack, L::NeckBack, L::WaistBack),
    (R::ShoulderLineL, L::NeckSideL, L::ShoulderL),
    (R::ShoulderLineR, L::NeckSideR, L::ShoulderR),
    // Backwards along an open line.
    (R::SideL, L::WaistSideL, L::UnderarmL),
    // Round a ring past its first point.
    (R::NeckBase, L::NeckBack, L::NeckFront),
    // Round a ring against its way: the shorter one (review M6-a-1, m4).
    (R::Waist, L::WaistFront, L::WaistSideR),
];

/// The `cross` placements: two lines and the half they cross in. The four of the hips are
/// those of the sketches of M6.
const CROSSINGS: [(R, R, Half); 7] = [
    (R::Hips, R::CenterFront, Half::Front),
    (R::Hips, R::SideL, Half::Any),
    (R::Hips, R::CenterBack, Half::Back),
    (R::Hips, R::SideR, Half::Any),
    (R::Bust, R::CenterFront, Half::Front),
    (R::Underbust, R::SideL, Half::Any),
    (R::Waist, R::CenterBack, Half::Back),
];

/// Crossings with a landmark at them.
const KNOWN: [(R, R, Half, L); 4] = [
    (R::Waist, R::CenterFront, Half::Front, L::WaistFront),
    (R::Waist, R::CenterBack, Half::Back, L::WaistBack),
    (R::Waist, R::SideL, Half::Any, L::WaistSideL),
    (R::Waist, R::SideR, Half::Any, L::WaistSideR),
];

fn asset() -> BodyAsset {
    BodyAsset::decode(ASSET).expect("the versioned asset decodes")
}

/// The skin for `measurements` and its full tailoring form.
fn skin_and_form(
    asset: &BodyAsset,
    stencil: &FormStencil,
    measurements: &[f64; MeasureKey::COUNT],
) -> [Vec<Vec3A>; 2] {
    let mut weights = MorphWeights::zero();
    Fitter::new(asset).fit(measurements, &mut weights);
    let mut skin = vec![Vec3A::NAN; asset.neutral.len()];
    apply_morph(asset, &weights, &mut skin);
    let mut form = skin.clone();
    apply_form(
        stencil,
        &skin,
        1.0,
        &mut FormWorkspace::default(),
        &mut form,
    );
    [skin, form]
}

fn position(topo: &Topology, pos: &[Vec3A], p: SurfacePoint) -> Vec3A {
    PathPoint::from_surface_point(topo, p).position(topo, pos)
}

/// Distance from `p` to the polyline `points`.
fn distance_to_line(points: &[Vec3A], closed: bool, p: Vec3A) -> f32 {
    let n = points.len();
    let segments = if closed { n } else { n - 1 };
    (0..segments)
        .map(|i| {
            let (a, b) = (points[i], points[(i + 1) % n]);
            let ab = b - a;
            let t = ((p - a).dot(ab) / ab.length_squared().max(f32::MIN_POSITIVE)).clamp(0.0, 1.0);
            p.distance(a + ab * t)
        })
        .fold(f32::INFINITY, f32::min)
}

/// Checks a point found on `line`: on the surface, on the line, and returns its position.
fn on_the_line(placer: &Placer<'_>, pos: &[Vec3A], line: R, p: SurfacePoint) -> Vec3A {
    assert!(
        p.is_on(placer.topo),
        "{line:?}: {p:?} is not a point of the body"
    );
    let at = position(placer.topo, pos, p);
    assert!(at.is_finite(), "{line:?}: {p:?}");
    let d = distance_to_line(placer.points.line(line), line.is_closed(), at);
    assert!(d < ON_LINE_MM, "{line:?}: {d} mm off the line");
    at
}

/// How far `p` is along `line` from the landmark `from`, forwards the way the placement
/// runs: round a ring, the arc length past `from` the shorter way; along an open line backwards from a
/// later landmark, the arc length back from it.
fn run_from(placer: &Placer<'_>, line: R, from: L, to: L, p: Vec3A) -> f32 {
    let along = |q: Vec3A| placer.along_line(line, q).expect("the line");
    let start = along(placer.landmark_position(from).expect("the landmark"));
    let end = along(placer.landmark_position(to).expect("the landmark"));
    let here = along(p);
    if line.is_closed() {
        let total = placer.line_length(line).expect("the line");
        // The shorter way round, as `on_ref_line` takes it (forwards on a tie).
        let ahead = (end - start).rem_euclid(total);
        let d = if ring_goes_forward(f64::from(ahead), f64::from(total)) {
            here - start
        } else {
            start - here
        };
        // The landmark itself may come out a rounding past the end of the ring.
        if d < -SAME_POINT_MM {
            d + total
        } else {
            d.max(0.0)
        }
    } else if end >= start {
        here - start
    } else {
        start - here
    }
}

/// Every placement on the body with positions `pos`: found, on the surface and its line,
/// landmarks at the two ends, forwards along the line as `t` grows (the fractions `ts`, in
/// increasing order).
fn check_body(asset: &BodyAsset, pos: &[Vec3A], ts: &[f32], what: &str) {
    let mut points = RefPoints::new();
    points.refresh(&asset.refs, &asset.topology, pos);
    let placer = Placer::new(&asset.topology, &asset.refs, &points);
    for (line, from, to) in ON_LINE {
        let place = |t: f32| {
            let p = placer
                .on_ref_line(line, from, to, t)
                .unwrap_or_else(|| panic!("{what}: {line:?} {from:?}→{to:?} at {t}"));
            on_the_line(&placer, pos, line, p)
        };
        for (t, key) in [(0.0, from), (1.0, to)] {
            let landmark = placer.landmark_position(key).expect("the landmark");
            let d = place(t).distance(landmark);
            assert!(
                d < SAME_POINT_MM,
                "{what}: {line:?} at {t} is {d} mm from {key:?}"
            );
        }
        let mut last = f32::NEG_INFINITY;
        for &t in ts {
            let run = run_from(&placer, line, from, to, place(t));
            assert!(
                run >= last - SAME_POINT_MM,
                "{what}: {line:?} {from:?}→{to:?} goes back at {t}: {run} after {last}"
            );
            last = run;
        }
    }
    for (line, other, half) in CROSSINGS {
        let p = placer
            .crossing(line, other, half)
            .unwrap_or_else(|| panic!("{what}: {line:?} × {other:?}"));
        let at = on_the_line(&placer, pos, line, p);
        let split = placer.split_z(line).expect("the line");
        assert!(
            half.contains(at, split),
            "{what}: {line:?} × {other:?} in {half:?}"
        );
        let d = distance_to_line(placer.points.line(other), other.is_closed(), at);
        assert!(d < CROSSING_MM, "{what}: {line:?} × {other:?} {d} mm off");
    }
    for (line, other, half, key) in KNOWN {
        let p = placer.crossing(line, other, half).expect("the crossing");
        let at = position(placer.topo, pos, p);
        let d = at.distance(placer.landmark_position(key).expect("the landmark"));
        assert!(
            d < KNOWN_CROSSING_MM,
            "{what}: {line:?} × {other:?} {d} mm from {key:?}"
        );
    }
}

/// Fractions every 0.05 from 0 to 1.
fn steps() -> Vec<f32> {
    (0..=20_u8).map(|k| f32::from(k) / 20.0).collect()
}

#[test]
fn placements_are_found_at_every_size() {
    let asset = asset();
    let stencil = FormStencil::new(&asset).expect("a form");
    for row in &SIZES_IT {
        let [skin, form] = skin_and_form(&asset, &stencil, &row.measurements());
        check_body(&asset, &form, &steps(), &format!("form {}", row.size));
        check_body(&asset, &skin, &steps(), &format!("skin {}", row.size));
    }
}

#[test]
fn the_crossing_skips_only_boxes_that_cannot_win() {
    // The boxes of `crossing` are a speed-up: the same answer as the plain least distance
    // over every segment, bit for bit.
    let asset = asset();
    let stencil = FormStencil::new(&asset).expect("a form");
    for size in [38, 46, 54] {
        let row = SIZES_IT.iter().find(|r| r.size == size).expect("a size");
        let [_, form] = skin_and_form(&asset, &stencil, &row.measurements());
        let mut points = RefPoints::new();
        points.refresh(&asset.refs, &asset.topology, &form);
        let placer = Placer::new(&asset.topology, &asset.refs, &points);
        for (line, other, half) in CROSSINGS.into_iter().chain(KNOWN.map(|k| (k.0, k.1, k.2))) {
            let target = placer.points.line(other);
            let plain = placer.best_on_line(line, half, |p| {
                let n = target.len();
                let segments = if other.is_closed() { n } else { n - 1 };
                (0..segments)
                    .map(|i| {
                        let (a, b) = (target[i], target[(i + 1) % n]);
                        let ab = b - a;
                        let t = ((p - a).dot(ab) / ab.length_squared().max(f32::MIN_POSITIVE))
                            .clamp(0.0, 1.0);
                        p.distance(a + ab * t)
                    })
                    .min_by(f32::total_cmp)
                    .expect("segments")
            });
            assert_eq!(
                placer.crossing(line, other, half),
                plain,
                "{size} {line:?} × {other:?}"
            );
        }
    }
}

#[test]
fn nothing_is_placed_off_the_body() {
    let asset = asset();
    let stencil = FormStencil::new(&asset).expect("a form");
    let [_, form] = skin_and_form(&asset, &stencil, &SIZES_IT[3].measurements());
    let mut points = RefPoints::new();
    points.refresh(&asset.refs, &asset.topology, &form);
    let placer = Placer::new(&asset.topology, &asset.refs, &points);
    assert_eq!(
        placer.on_ref_line(R::Waist, L::WaistFront, L::WaistBack, f32::NAN),
        None
    );
    // A body without the waist line, or without the side landmark.
    let mut refs = asset.refs.clone();
    refs.lines.retain(|(key, _)| *key != R::Waist);
    refs.landmarks.retain(|(key, _)| *key != L::UnderarmL);
    let partial = Placer::new(&asset.topology, &refs, &points);
    assert_eq!(
        partial.on_ref_line(R::Waist, L::WaistFront, L::WaistBack, 0.5),
        None
    );
    assert_eq!(partial.crossing(R::Waist, R::SideL, Half::Any), None);
    assert_eq!(partial.crossing(R::Hips, R::Waist, Half::Any), None);
    assert!(partial.crossing(R::Hips, R::SideL, Half::Any).is_some());
    // No positions yet: nothing.
    let empty = RefPoints::new();
    let blind = Placer::new(&asset.topology, &asset.refs, &empty);
    assert_eq!(
        blind.on_ref_line(R::Waist, L::WaistFront, L::WaistBack, 0.5),
        None
    );
    assert_eq!(blind.crossing(R::Hips, R::SideL, Half::Any), None);
}

/// How far the point at `t = 0.5` may be from halfway, mm: it is a point of the line, the
/// nearest to the arc length asked, so off by half a segment of the waist at most.
const HALFWAY_MM: f32 = 10.0;

/// From the front of the waist to its right side at `t = 0.5` (review M6-a-1, m4): the ring
/// runs the other way (front, left side, back, right side), so the way round it was three
/// quarters, and the point fell on the back left. The shorter way is what a person means:
/// the point is in front, halfway between the two landmarks.
#[test]
fn a_ring_is_taken_the_shorter_way() {
    let asset = asset();
    let stencil = FormStencil::new(&asset).expect("a form");
    for size in [&SIZES_IT[0], &SIZES_IT[3], &SIZES_IT[8]] {
        let [_, form] = skin_and_form(&asset, &stencil, &size.measurements());
        let mut points = RefPoints::new();
        points.refresh(&asset.refs, &asset.topology, &form);
        let placer = Placer::new(&asset.topology, &asset.refs, &points);
        let p = placer
            .on_ref_line(R::Waist, L::WaistFront, L::WaistSideR, 0.5)
            .expect("the point");
        let at = on_the_line(&placer, &form, R::Waist, p);
        let split = placer.split_z(R::Waist).expect("the line");
        assert!(
            Half::Front.contains(at, split),
            "{}: not in front",
            size.size
        );
        let quarter = run_from(&placer, R::Waist, L::WaistFront, L::WaistSideR, at);
        let whole = run_from(
            &placer,
            R::Waist,
            L::WaistFront,
            L::WaistSideR,
            placer
                .landmark_position(L::WaistSideR)
                .expect("the landmark"),
        );
        assert!(
            (quarter - whole / 2.0).abs() < HALFWAY_MM,
            "{}: {quarter} mm of {whole}",
            size.size
        );
    }
}

/// From the centre front to the centre back the two ways round the waist differ by a
/// rounding (1e-5 of the ring): the tie margin keeps the way the ring runs at every size,
/// so the halfway point is on the same side (the side of the landmark `ahead` of the front
/// a quarter of the ring forwards) at 38, 44 and 54.
#[test]
fn a_tie_round_a_ring_keeps_the_way_it_runs() {
    let asset = asset();
    let stencil = FormStencil::new(&asset).expect("a form");
    for size in [&SIZES_IT[0], &SIZES_IT[3], &SIZES_IT[8]] {
        let [_, form] = skin_and_form(&asset, &stencil, &size.measurements());
        let mut points = RefPoints::new();
        points.refresh(&asset.refs, &asset.topology, &form);
        let placer = Placer::new(&asset.topology, &asset.refs, &points);
        let along = |q: Vec3A| placer.along_line(R::Waist, q).expect("the line");
        let at = |l: L| along(placer.landmark_position(l).expect("the landmark"));
        let total = placer.line_length(R::Waist).expect("the line");
        let (front, back) = (at(L::WaistFront), at(L::WaistBack));
        let ahead = (back - front).rem_euclid(total);
        let gap = f64::from((ahead - (total - ahead)).abs() / total);
        assert!(gap < RING_TIE_SHARE, "{}: halves {gap} apart", size.size);
        assert!(ring_goes_forward(f64::from(ahead), f64::from(total)));
        let p = placer
            .on_ref_line(R::Waist, L::WaistFront, L::WaistBack, 0.5)
            .expect("the point");
        let here = along(on_the_line(&placer, &form, R::Waist, p));
        // Forwards from the front: a quarter of the ring ahead of it.
        let run = (here - front).rem_euclid(total);
        assert!(
            (run - ahead / 2.0).abs() < HALFWAY_MM,
            "{}: {run} mm forwards, {ahead} to the back",
            size.size
        );
    }
}

/// A body with a large bust on a small waist (found by the proptest): its back waist is in
/// front of the plane `z = 0`, at `z = +2.3` mm at the centre back. With the halves split
/// at `z = 0` the back of the waist had no point near the centre back line, and the crossing
/// of the waist with it came out 17 mm to the side (57 mm with a smaller underbust).
#[test]
fn the_back_of_a_hollow_back_is_the_back() {
    let asset = asset();
    let stencil = FormStencil::new(&asset).expect("a form");
    for underbust in [888.5, 680.0] {
        let measurements = [
            1590.0, 1131.9, underbust, 653.5, 1056.4, 381.1, 460.0, 290.0,
        ];
        let [skin, form] = skin_and_form(&asset, &stencil, &measurements);
        let mut points = RefPoints::new();
        points.refresh(&asset.refs, &asset.topology, &skin);
        let placer = Placer::new(&asset.topology, &asset.refs, &points);
        let back = placer
            .landmark_position(L::WaistBack)
            .expect("the landmark");
        let p = placer
            .crossing(R::Waist, R::CenterBack, Half::Back)
            .expect("the crossing");
        let d = position(placer.topo, &skin, p).distance(back);
        assert!(
            d < KNOWN_CROSSING_MM,
            "{underbust}: {d} mm from the back waist"
        );
        check_body(&asset, &skin, &steps(), &format!("skin {measurements:?}"));
        check_body(&asset, &form, &steps(), &format!("form {measurements:?}"));
    }
}

/// Measurements anywhere in the range of the table: each of the five of the table between
/// its values at the sizes 38 and 54, independently; the rest as the table has them.
fn measurements_in_range() -> impl Strategy<Value = [f64; MeasureKey::COUNT]> {
    let low = SIZES_IT[0].measurements();
    let high = SIZES_IT[SIZES_IT.len() - 1].measurements();
    proptest::collection::vec(0.0..=1.0_f64, MeasureKey::COUNT)
        .prop_map(move |mix| std::array::from_fn(|k| low[k] + (high[k] - low[k]) * mix[k]))
}

/// Cases of a proptest: `default`, or `PROPTEST_CASES` when set, for long runs
/// (`ProptestConfig::with_cases` alone ignores the variable).
fn cases(default: u32) -> u32 {
    std::env::var("PROPTEST_CASES")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(cases(16)))]

    #[test]
    fn placements_are_found_on_random_bodies(
        measurements in measurements_in_range(),
        mut ts in proptest::collection::vec(0.0..=1.0_f32, 2..8),
    ) {
        let asset = asset();
        let stencil = FormStencil::new(&asset).expect("a form");
        let [skin, form] = skin_and_form(&asset, &stencil, &measurements);
        ts.sort_by(f32::total_cmp);
        check_body(&asset, &form, &ts, &format!("form {measurements:?}"));
        check_body(&asset, &skin, &ts, &format!("skin {measurements:?}"));
    }
}
