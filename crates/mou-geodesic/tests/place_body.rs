//! A point along the taut line between two points (`TautPlacer`, M6-T03), on the real body:
//! the tailoring form at the nine sizes of the table and random bodies with measurements in
//! the range of the table.
//!
//! - every `toward` placement of the sketches of M6 is found (`docs/plans/M6-note.md`,
//!   "Da M6-T01");
//! - the point lies on the surface and on the taut line;
//! - it is as far along as asked: the taut line from the start to it is that long;
//! - a fraction of 0 is the start, 1 the end, and the point moves forwards as it grows;
//! - a point off the line (past its ends, a fraction outside `[0, 1]`) is refused.

#[path = "common/body.rs"]
mod body;

use body::{Body, asset};
use glam::Vec3A;
use mou_geodesic::{Along, CurveEvaluator, CurveKind, CurvePath, TautPlacer};
use mou_mesh::body::{FormStencil, LandmarkKey as L, MeasureKey, SIZES_IT};
use mou_mesh::{PathPoint, SurfacePoint};
use proptest::prelude::*;

/// How far a point found may be from the taut line it is on, and the start or the end from
/// the point at a fraction of 0 or 1, mm.
const SAME_POINT_MM: f32 = 1e-3;

/// How far a point placed inside a face may be from the line it was placed on, mm: a
/// barycentric coordinate below `BARY_SNAP` (1e-4) is snapped to 0, which moves the point
/// onto the edge by up to 1e-4 of the edge length, about 5 µm on the longest edges of the
/// body (49 mm). Found by the proptest: 1.3 µm off a taut line of a body in range.
const ON_LINE_MM: f32 = 5e-3;

/// How far the arc length of the taut line up to the point found may be from the distance
/// asked, mm: the point is rounded to `f32` on its face, and the arc is summed in `f32`.
const ALONG_MM: f64 = 0.01;

/// The `toward` placements of the sketches of M6 that start and end at landmarks: the strap
/// on the shoulder, the middles of the two necklines, the shoulder blades, a dart that stops
/// short of the bust point.
const TOWARD: [(L, L, Along); 7] = [
    (L::NeckSideL, L::ShoulderL, Along::Fraction(0.3)),
    (L::NeckFront, L::WaistFront, Along::FromStart(70.0)),
    (L::NeckBack, L::WaistBack, Along::FromStart(90.0)),
    (L::NeckBack, L::UnderarmL, Along::Fraction(0.5)),
    (L::NeckBack, L::UnderarmR, Along::Fraction(0.5)),
    (L::WaistSideL, L::BustApexL, Along::BeforeEnd(15.0)),
    (L::WaistFront, L::BustApexR, Along::BeforeEnd(80.0)),
];

/// The taut line from `from` to `to` on `body`, and its length.
fn taut(
    body: &Body,
    evaluator: &mut CurveEvaluator,
    from: SurfacePoint,
    to: SurfacePoint,
) -> (Vec<Vec3A>, f64) {
    let mut out = CurvePath::new();
    let info = evaluator
        .evaluate(
            &body.surface(),
            &[from, to],
            CurveKind::Geodesic,
            false,
            &mut out,
        )
        .expect("a taut line");
    let mut points = Vec::new();
    out.path.positions(&body.topo, &body.pos, &mut points);
    (points, info.length_mm)
}

fn position(body: &Body, p: SurfacePoint) -> Vec3A {
    PathPoint::from_surface_point(&body.topo, p).position(&body.topo, &body.pos)
}

/// Arc length along the polyline of its point nearest to `p`, and the distance to it.
fn along_polyline(points: &[Vec3A], p: Vec3A) -> (f32, f32) {
    let mut best = (0.0, f32::INFINITY);
    let mut s = 0.0;
    for w in points.windows(2) {
        let ab = w[1] - w[0];
        let t = ((p - w[0]).dot(ab) / ab.length_squared().max(f32::MIN_POSITIVE)).clamp(0.0, 1.0);
        let d = p.distance(w[0] + ab * t);
        if d < best.1 {
            best = (s + t * ab.length(), d);
        }
        s += ab.length();
    }
    best
}

/// Checks the placement `along` from `from` to `to`: found, on the surface and on the taut
/// line, as far along as asked.
fn check(
    body: &Body,
    placer: &mut TautPlacer,
    evaluator: &mut CurveEvaluator,
    from: SurfacePoint,
    to: SurfacePoint,
    along: Along,
    what: &str,
) -> SurfacePoint {
    let p = placer
        .point_along(&body.surface(), from, to, along)
        .unwrap_or_else(|| panic!("{what}: {along:?} not found"));
    assert!(p.is_on(&body.topo), "{what}: {p:?} not on the body");
    let (line, total) = taut(body, evaluator, from, to);
    let at = position(body, p);
    let (_, off) = along_polyline(&line, at);
    assert!(off < ON_LINE_MM, "{what}: {off} mm off the taut line");
    let expected = match along {
        Along::FromStart(mm) => mm,
        Along::BeforeEnd(mm) => total - mm,
        Along::Fraction(f) => total * f,
    };
    // As far along the taut line as asked: the arc length of the polyline up to the point.
    // Not the length of a new taut line from the start to the point: on some bodies the
    // solver finds another locally shortest line to it, longer by a few tenths of a
    // millimetre (0.15 mm on the body of `a_second_taut_line_to_the_point_may_be_longer`).
    let reached = f64::from(along_polyline(&line, at).0);
    assert!(
        (reached - expected).abs() < ALONG_MM,
        "{what}: {along:?} is {reached} mm along, not {expected}"
    );
    p
}

/// Every placement of [`TOWARD`] on `body`, the two ends, monotone fractions, refusals.
fn check_body(body: &Body, fractions: &[f64], what: &str) {
    let refs = &asset_refs();
    let landmark = |key| refs.landmark(key).expect("the landmark");
    let mut placer = TautPlacer::new(&body.topo);
    let mut evaluator = CurveEvaluator::new(&body.topo);
    for (from, to, along) in TOWARD {
        let what = format!("{what} {from:?}→{to:?}");
        let (a, b) = (landmark(from), landmark(to));
        check(body, &mut placer, &mut evaluator, a, b, along, &what);

        let (line, total) = taut(body, &mut evaluator, a, b);
        for (f, end) in [(0.0, a), (1.0, b)] {
            let p = check(
                body,
                &mut placer,
                &mut evaluator,
                a,
                b,
                Along::Fraction(f),
                &what,
            );
            let d = position(body, p).distance(position(body, end));
            assert!(
                d < SAME_POINT_MM,
                "{what}: fraction {f} is {d} mm from its end"
            );
        }
        let mut last = f32::NEG_INFINITY;
        for &f in fractions {
            let p = placer
                .point_along(&body.surface(), a, b, Along::Fraction(f))
                .expect("a fraction of the way");
            let (s, _) = along_polyline(&line, position(body, p));
            assert!(
                s >= last - ON_LINE_MM,
                "{what}: back at {f}: {s} after {last}"
            );
            last = s;
        }
        for refused in [
            Along::FromStart(total + 1.0),
            Along::FromStart(-1.0),
            Along::BeforeEnd(total + 1.0),
            Along::BeforeEnd(-1.0),
            Along::Fraction(1.01),
            Along::Fraction(-0.01),
            Along::Fraction(f64::NAN),
            Along::FromStart(f64::INFINITY),
        ] {
            assert_eq!(
                placer.point_along(&body.surface(), a, b, refused),
                None,
                "{what}: {refused:?}"
            );
        }
    }
}

fn asset_refs() -> mou_mesh::body::BodyRefs {
    asset().refs
}

fn steps() -> Vec<f64> {
    (0..=20_u8).map(|k| f64::from(k) / 20.0).collect()
}

#[test]
fn toward_placements_are_found_at_every_size() {
    let asset = asset();
    let stencil = FormStencil::new(&asset).expect("a form");
    for row in &SIZES_IT {
        let skin = Body::of_size(&asset, row.size);
        check_body(
            &skin.form(&stencil),
            &steps(),
            &format!("form {}", row.size),
        );
    }
}

#[test]
fn the_same_point_every_time() {
    // A placement depends only on its arguments, not on the placements before it.
    let asset = asset();
    let body = Body::of_size(&asset, 44);
    let refs = &asset.refs;
    let landmark = |key| refs.landmark(key).expect("the landmark");
    let fresh = || {
        TautPlacer::new(&body.topo).point_along(
            &body.surface(),
            landmark(L::NeckBack),
            landmark(L::UnderarmL),
            Along::Fraction(0.5),
        )
    };
    let first = fresh();
    let mut placer = TautPlacer::new(&body.topo);
    for (from, to, along) in TOWARD {
        let _ = placer.point_along(&body.surface(), landmark(from), landmark(to), along);
    }
    let again = placer.point_along(
        &body.surface(),
        landmark(L::NeckBack),
        landmark(L::UnderarmL),
        Along::Fraction(0.5),
    );
    assert_eq!(first, again);
    assert_eq!(first, fresh());
}

/// The body the proptest found (an underbust larger than the bust, both in the range of the
/// table): the dart from the side waist towards the bust point, 15 mm short of it, is placed
/// 171.00 mm along the taut line, as asked, on the skin. A new taut line from the side waist to
/// that point is 171.15 mm long: another locally shortest line, not the stretch of the first.
/// The placement measures along the line the user sees, so the point is right.
#[test]
fn a_second_taut_line_to_the_point_may_be_longer() {
    let asset = asset();
    let stencil = FormStencil::new(&asset).expect("a form");
    let measurements = [
        1590.0,
        885.056_287_252_726_6,
        945.930_295_650_417_5,
        914.711_930_542_781_1,
        1_029.739_993_259_485_8,
        434.166_386_959_722_2,
        460.0,
        290.0,
    ];
    let skin = Body::of_measurements(&asset, &measurements);
    check_body(&skin, &steps(), "skin");
    check_body(&skin.form(&stencil), &steps(), "form");
}

/// The body the proptest found next: the point 90 mm down the back from the nape, inside a
/// face, comes out 1.3 µm off the taut line once its position is read through the canonical
/// form of a surface point (snapped onto an edge, `ON_LINE_MM`). Not a placement error.
#[test]
fn a_point_snapped_onto_an_edge_is_still_on_the_line() {
    let asset = asset();
    let stencil = FormStencil::new(&asset).expect("a form");
    let measurements = [
        1590.0,
        1_034.764_702_996_491_2,
        927.822_018_063_392_5,
        675.842_722_353_628_1,
        1_102.241_370_246_765_9,
        389.236_210_153_130_6,
        460.0,
        290.0,
    ];
    let skin = Body::of_measurements(&asset, &measurements);
    check_body(&skin.form(&stencil), &steps(), "form");
    check_body(&skin, &steps(), "skin");
}

/// Measurements anywhere in the range of the table (as in `mou-mesh`, `tests/body_place.rs`).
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
    #![proptest_config(ProptestConfig::with_cases(cases(8)))]

    #[test]
    fn toward_placements_are_found_on_random_bodies(
        measurements in measurements_in_range(),
        mut fractions in proptest::collection::vec(0.0..=1.0_f64, 2..6),
    ) {
        let asset = asset();
        let stencil = FormStencil::new(&asset).expect("a form");
        let skin = Body::of_measurements(&asset, &measurements);
        fractions.sort_by(f64::total_cmp);
        check_body(&skin.form(&stencil), &fractions, &format!("form {measurements:?}"));
        check_body(&skin, &fractions, &format!("skin {measurements:?}"));
    }
}
