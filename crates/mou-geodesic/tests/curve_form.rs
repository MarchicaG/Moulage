//! Splines on the tailoring form: since M2-F04 the lines of the document are
//! drawn on the form (the skin with its hollows bridged, `mou_mesh::body::form`),
//! not on the skin. The form has bands that are nearly flat or ruled (the
//! chords of the hull of a section) and fades back to the skin towards the
//! crotch, the shoulders and the armholes. This file checks that a spline
//! follows the form as well as it follows the skin, and says where it does
//! not, and why (`docs/DECISIONS.md`, "M2 — spline sulla forma").
//!
//! **What was found.** The stretches of a spline left to a geodesic
//! (`CurveInfo::fallback_spans`) do not come from the form. On the trunk
//! they have one cause, on both surfaces: two consecutive nodes that face
//! *opposite ways*, their normals more than 151° apart, so that nothing
//! says which way round the body the line should go between them (module
//! docs of `curve.rs`, "Reprojection, with the normal that agrees"). Lines
//! at random over the trunk put a node on the front and the next on the
//! back of a slim waist (3% of them at size 38, 1% at 44, none to speak of
//! at 54); the same lines on the form fall back no more often than on the
//! skin, and of the lines whose nodes face less than 120° apart fewer than
//! one in ten thousand does, on either surface.
//!
//! **The line that showed it.** Shoulder tip → armpit → waist at the side →
//! crotch was one of the lines of `real/curve_spline_4_<size>`
//! (`benches/benches/body_real.rs`), with the guard "no stretch left to a
//! geodesic". Its first span goes from the top of the shoulder to the bottom
//! of the armpit, through the root of the arm. The armpit landmark is a
//! vertex at the bottom of the fold between chest and arm, and the fold
//! closes as the body grows: its normal is 96° from that of the shoulder tip
//! at size 38 and 150° at size 54, on the skin. On the form the vertex does
//! not move (it touches the arm), but its two neighbours on the chest rise
//! by 1 and 2 mm where the form fades in, and its normal turns by 4°: 152°,
//! past the limit. The guard held on the skin by 1.4°. The span is
//! ambiguous on both surfaces and the line was replaced in the benchmark by
//! one whose nodes say which way it goes.

#[path = "common/body.rs"]
mod body;
mod common;

use body::{Body, Rng, asset, random_nodes, trunk_faces};
use common::{FOLD_DEG, sharpest_turn_off_nodes};
use mou_geodesic::{CurveEvaluator, CurveInfo, CurveKind, CurvePath};
use mou_mesh::body::{FormStencil, LandmarkKey, SIZES_IT};
use mou_mesh::{PathPoint, SurfacePoint};

/// Angle between the normals of two consecutive nodes, degrees, past which a
/// spline has no reference for the side the body faces between them and
/// leaves the span to the geodesic: `MIN_REFERENCE_NORMAL` of `curve.rs` is
/// the cosine of half of it (0.25: 151.04°).
const NO_REFERENCE_DEG: f32 = 151.0;

/// Margin on [`NO_REFERENCE_DEG`], degrees, inside which the tests claim
/// nothing: the angle is recomputed here in `f32`.
const NO_REFERENCE_MARGIN_DEG: f32 = 0.5;

/// Nodes whose normals are less than this apart, degrees, say which way
/// round the body the line goes: a line with all its consecutive nodes this
/// clear is one a spline must follow. A right angle and a third: what the
/// nodes of a line over one side of the trunk are within.
const CLEAR_DEG: f32 = 120.0;

/// The nodes of the lines of the benchmark are less than this apart,
/// degrees: `CLEAR_NODES_DEG` of `benches/benches/body_real.rs`. The widest
/// is 117°, from the armpit to the waist on the form of size 54, and the
/// form turns the normal of the armpit by 4° at most.
const BENCHMARK_NODES_DEG: f32 = 135.0;

/// Most lines with clear nodes that may have a stretch left to a geodesic,
/// in ten thousand. Measured on 20 000 lines per size: 6 in 58 330 on the
/// skin, 1 in 58 384 on the form.
const CLEAR_FALLBACKS_PER_10K: u32 = 5;

/// Most lines over the trunk, out of a hundred, with a stretch left to a
/// geodesic, on either surface at any size. Measured: 2.9 at size 38.
const TRUNK_FALLBACKS_PER_100: u32 = 6;

/// The sizes of the benchmarks.
const SIZES: [u32; 3] = [38, 44, 54];

/// The skin and the form at `size`.
fn surfaces(size: u32, stencil: &FormStencil) -> [Body; 2] {
    let skin = Body::of_size(&asset(), size);
    let form = skin.form(stencil);
    [skin, form]
}

/// Widest angle between the normals of two consecutive nodes, degrees.
fn widest_turn_of_the_normals(body: &Body, nodes: &[SurfacePoint], closed: bool) -> f32 {
    let spans = if closed { nodes.len() } else { nodes.len() - 1 };
    (0..spans)
        .map(|k| {
            let (a, b) = (nodes[k], nodes[(k + 1) % nodes.len()]);
            body.normal(a).angle_between(body.normal(b)).to_degrees()
        })
        .fold(0.0, f32::max)
}

/// Evaluates the spline through `nodes` and checks what a curve promises on
/// any surface: a valid path, through its nodes, that does not fold back on
/// itself away from them.
fn spline(
    body: &Body,
    evaluator: &mut CurveEvaluator,
    nodes: &[SurfacePoint],
    closed: bool,
    out: &mut CurvePath,
) -> CurveInfo {
    let info = evaluator
        .evaluate(&body.surface(), nodes, CurveKind::Spline, closed, out)
        .unwrap_or_else(|e| panic!("{nodes:?} closed {closed}: {e}"));
    assert_eq!(out.path.validate(&body.topo), Ok(()), "{nodes:?}");
    for (i, &node) in nodes.iter().enumerate() {
        let expected = PathPoint::from_surface_point(&body.topo, node);
        assert_eq!(out.node_point(i), Some(expected), "node {i} of {nodes:?}");
    }
    let turn = sharpest_turn_off_nodes(&body.topo, &body.pos, &out.path, &out.node_index);
    assert!(
        turn.is_none_or(|(_, degrees)| degrees <= FOLD_DEG),
        "a fold of {turn:?} in {nodes:?} closed {closed}"
    );
    info
}

/// The geodesic between two nodes is the same line whichever comes first,
/// bit for bit (decision D31), on this surface too.
fn assert_one_way(
    body: &Body,
    evaluator: &mut CurveEvaluator,
    a: SurfacePoint,
    b: SurfacePoint,
    out: &mut CurvePath,
) {
    let surface = body.surface();
    evaluator
        .evaluate(&surface, &[a, b], CurveKind::Geodesic, false, out)
        .expect("two points of the trunk");
    let mut there = out.path.points.clone();
    evaluator
        .evaluate(&surface, &[b, a], CurveKind::Geodesic, false, out)
        .expect("two points of the trunk");
    there.reverse();
    assert_eq!(there, out.path.points, "{a:?} and {b:?}");
}

/// The four lines of `real/curve_spline_4_<size>`: neck → bust point → waist
/// at the front → crotch and bust point → armpit → waist at the side →
/// crotch, on both sides.
fn lines_of_the_benchmark(asset: &mou_mesh::body::BodyAsset) -> [[SurfacePoint; 4]; 4] {
    use LandmarkKey as L;
    [
        [L::NeckSideL, L::BustApexL, L::WaistFront, L::Crotch],
        [L::NeckSideR, L::BustApexR, L::WaistFront, L::Crotch],
        [L::BustApexL, L::UnderarmL, L::WaistSideL, L::Crotch],
        [L::BustApexR, L::UnderarmR, L::WaistSideR, L::Crotch],
    ]
    .map(|line| {
        line.map(|key| {
            asset
                .refs
                .landmark(key)
                .expect("the body has every landmark")
        })
    })
}

/// The guard of the benchmark, at every size of the table and not only at
/// the three it measures: the nodes of its lines are clear and the splines
/// follow the skin and the form everywhere.
#[test]
fn the_lines_of_the_benchmark_follow_the_skin_and_the_form() {
    let asset = asset();
    let stencil = FormStencil::new(&asset).expect("the body has a trunk");
    let lines = lines_of_the_benchmark(&asset);
    for row in SIZES_IT {
        for (surface, body) in ["skin", "form"]
            .into_iter()
            .zip(surfaces(row.size, &stencil))
        {
            let mut evaluator = CurveEvaluator::new(&body.topo);
            let mut out = CurvePath::new();
            for (i, nodes) in lines.iter().enumerate() {
                let widest = widest_turn_of_the_normals(&body, nodes, false);
                assert!(
                    widest < BENCHMARK_NODES_DEG,
                    "line {i}, size {} on the {surface}: nodes {widest}° apart",
                    row.size
                );
                let info = spline(&body, &mut evaluator, nodes, false, &mut out);
                assert_eq!(
                    info.fallback_spans, 0,
                    "line {i}, size {} on the {surface}",
                    row.size
                );
            }
        }
    }
}

/// The line that tripped the guard of the benchmark (module docs): from the
/// shoulder tip to the armpit the span is the geodesic exactly where the
/// normals of the two nodes are past the limit, which is the form of size 54
/// alone; everywhere else the whole line is a spline. The rest of the line
/// follows the surface at every size.
#[test]
fn shoulder_to_armpit_is_taut_only_where_the_two_face_opposite_ways() {
    use LandmarkKey as L;
    let asset = asset();
    let stencil = FormStencil::new(&asset).expect("the body has a trunk");
    let mut taut = Vec::new();
    for side in [
        [L::ShoulderL, L::UnderarmL, L::WaistSideL, L::Crotch],
        [L::ShoulderR, L::UnderarmR, L::WaistSideR, L::Crotch],
    ] {
        let nodes = side.map(|key| asset.refs.landmark(key).expect("a landmark"));
        for row in SIZES_IT {
            for (surface, body) in ["skin", "form"]
                .into_iter()
                .zip(surfaces(row.size, &stencil))
            {
                let mut evaluator = CurveEvaluator::new(&body.topo);
                let mut out = CurvePath::new();
                let info = spline(&body, &mut evaluator, &nodes, false, &mut out);
                let first = widest_turn_of_the_normals(&body, &nodes[..2], false);
                let rest = widest_turn_of_the_normals(&body, &nodes[1..], false);
                assert!(
                    rest < BENCHMARK_NODES_DEG,
                    "size {} on the {surface}: {rest}°",
                    row.size
                );
                let what = format!(
                    "size {} on the {surface}: shoulder and armpit {first}° apart, {} taut",
                    row.size, info.fallback_spans
                );
                if first < NO_REFERENCE_DEG - NO_REFERENCE_MARGIN_DEG {
                    assert_eq!(info.fallback_spans, 0, "{what}");
                } else if first > NO_REFERENCE_DEG + NO_REFERENCE_MARGIN_DEG {
                    assert_eq!(info.fallback_spans, 1, "{what}");
                    taut.push((row.size, surface));
                }
            }
        }
    }
    assert_eq!(taut, [(54, "form"), (54, "form")]);
}

// ---------------------------------------------------------------------------
// Lines at random over the trunk, on the skin and on the form
// ---------------------------------------------------------------------------

/// What the same lines did on one surface.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct Tally {
    /// Lines with a stretch left to a geodesic.
    with_fallback: u32,
    /// Lines whose consecutive nodes all face less than [`CLEAR_DEG`] apart
    /// on this surface, and those of them with a stretch left to a geodesic.
    clear: u32,
    clear_with_fallback: u32,
}

/// `curves` lines at random over the trunk at each of the three sizes, the
/// same on the skin and on the form: the walk of `curve_folds.rs` on the
/// form, where the user draws, kept when every node is on a face of the
/// trunk. Returns, per size, the tally on the skin and on the form. Panics
/// on a line that breaks a promise of the curves on either surface.
fn sample(curves: u32, seed: u64) -> [[Tally; 2]; 3] {
    let asset = asset();
    let stencil = FormStencil::new(&asset).expect("the body has a trunk");
    let trunk = trunk_faces(&asset, &stencil);
    SIZES.map(|size| {
        let bodies = surfaces(size, &stencil);
        let mut evaluator = CurveEvaluator::new(&bodies[0].topo);
        let mut out = CurvePath::new();
        let mut rng = Rng(seed ^ u64::from(size));
        let mut tallies = [Tally::default(); 2];
        let mut done = 0;
        while done < curves {
            let Some(nodes) = random_nodes(&bodies[1], &mut rng) else {
                continue;
            };
            let closed = nodes.len() > 3 && rng.next_u64().is_multiple_of(8);
            if !nodes.iter().all(|node| trunk[node.face.0 as usize]) {
                continue;
            }
            for (body, tally) in bodies.iter().zip(&mut tallies) {
                let info = spline(body, &mut evaluator, &nodes, closed, &mut out);
                let clear = widest_turn_of_the_normals(body, &nodes, closed) < CLEAR_DEG;
                let fallback = u32::from(info.fallback_spans > 0);
                tally.with_fallback += fallback;
                tally.clear += u32::from(clear);
                tally.clear_with_fallback += u32::from(clear) * fallback;
                assert_one_way(body, &mut evaluator, nodes[0], nodes[1], &mut out);
            }
            done += 1;
        }
        eprintln!(
            "size {size}, {curves} lines on the trunk: skin {:?}, form {:?}",
            tallies[0], tallies[1]
        );
        tallies
    })
}

/// The form does not make splines fall back: no more often than the skin
/// over the whole trunk, and next to never where the nodes are clear.
fn assert_the_form_is_followed(curves: u32, tallies: &[[Tally; 2]; 3]) {
    let mut total = [Tally::default(); 2];
    for (size, [skin, form]) in SIZES.into_iter().zip(tallies) {
        for (surface, tally, sum) in [("skin", skin, 0), ("form", form, 1)] {
            assert!(
                tally.with_fallback * 100 <= curves * TRUNK_FALLBACKS_PER_100,
                "size {size} on the {surface}: {tally:?} of {curves}"
            );
            total[sum].with_fallback += tally.with_fallback;
            total[sum].clear += tally.clear;
            total[sum].clear_with_fallback += tally.clear_with_fallback;
        }
    }
    let [skin, form] = total;
    // A tenth more than on the skin, and two lines: the two surfaces put the
    // limit of 151° on different lines.
    assert!(
        form.with_fallback * 10 <= skin.with_fallback * 11 + 20,
        "skin {skin:?}, form {form:?}"
    );
    for tally in total {
        assert!(
            tally.clear * 10 > curves * 3 * 9,
            "{tally:?}: few clear lines"
        );
        assert!(
            tally.clear_with_fallback * 10_000 <= tally.clear * CLEAR_FALLBACKS_PER_10K,
            "skin {skin:?}, form {form:?}"
        );
    }
}

/// A few hundred lines per size: seconds in a debug build.
#[test]
fn random_lines_on_the_trunk_follow_the_form_as_well_as_the_skin() {
    let curves = 300;
    assert_the_form_is_followed(curves, &sample(curves, 0x4D33));
}

/// The measure of `docs/DECISIONS.md`: 20 000 lines per size by default, or
/// `MOU_FORM_SAMPLES` of them, from the seed `MOU_FORM_SEED`. Run with
/// `cargo test --release -p mou-geodesic --test curve_form -- --ignored
/// --nocapture`.
#[test]
#[ignore = "a minute in a release build"]
fn many_random_lines_on_the_trunk_follow_the_form_as_well_as_the_skin() {
    let number = |name: &str| std::env::var(name).ok().and_then(|v| v.parse::<u64>().ok());
    let curves =
        number("MOU_FORM_SAMPLES").map_or(20_000, |n| u32::try_from(n).unwrap_or(u32::MAX));
    let tallies = sample(curves, number("MOU_FORM_SEED").unwrap_or(0x4D33));
    assert_the_form_is_followed(curves, &tallies);
}
