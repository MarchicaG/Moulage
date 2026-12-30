//! A spline does not fold back on itself (review M1-1, problem M3): on the
//! real body at the sizes of the table, the curve of the review and a sample
//! of splines drawn at random over the torso.
//!
//! Before the fix about one spline in two thousand went forwards, back over
//! itself for a few tenths of a millimetre and forwards again, with two
//! overlapping segments in one face: a valid `SurfacePath` that a cut cannot
//! use.
//!
//! The bodies are built like the document builds them (`common/body.rs`):
//! the asset, fitted to the measurements of the size and morphed. This is
//! the skin; the same lines on the tailoring form are in `curve_form.rs`.

#[path = "common/body.rs"]
mod body;
mod common;

use body::{Body, Rng, asset, random_nodes};
use common::{FOLD_DEG, sharpest_turn_off_nodes};
use mou_geodesic::{CurveEvaluator, CurveKind, CurvePath};
use mou_mesh::{FaceId, PathPoint, SurfacePoint};

/// What a spline is checked for. A valid path through its nodes, always;
/// the rest is counted.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct Tally {
    curves: u32,
    /// Curves with a turn sharper than `FOLD_DEG` away from the nodes.
    folded: u32,
    /// Curves with a stretch left to a geodesic.
    with_fallback: u32,
    /// Curves that pass twice through one path point.
    revisiting: u32,
}

/// Evaluates the spline through `nodes` and checks what holds by
/// construction; returns its sharpest turn away from the nodes, degrees,
/// with the index of the point, and adds the curve to `tally`.
fn spline(
    body: &Body,
    evaluator: &mut CurveEvaluator,
    nodes: &[SurfacePoint],
    closed: bool,
    out: &mut CurvePath,
    tally: &mut Tally,
) -> Option<(usize, f64)> {
    let info = evaluator
        .evaluate(&body.surface(), nodes, CurveKind::Spline, closed, out)
        .unwrap_or_else(|e| panic!("{nodes:?} closed {closed}: {e}"));
    assert_eq!(out.path.validate(&body.topo), Ok(()), "{nodes:?}");
    for (i, &node) in nodes.iter().enumerate() {
        let expected = PathPoint::from_surface_point(&body.topo, node);
        assert_eq!(out.node_point(i), Some(expected), "node {i} of {nodes:?}");
    }
    let turn = sharpest_turn_off_nodes(&body.topo, &body.pos, &out.path, &out.node_index);
    tally.curves += 1;
    tally.folded += u32::from(turn.is_some_and(|(_, degrees)| degrees > FOLD_DEG));
    tally.with_fallback += u32::from(info.fallback_spans > 0);
    // Bit for bit the same point: a key that can be sorted.
    let mut seen: Vec<[u64; 4]> = out
        .path
        .points
        .iter()
        .map(|point| match *point {
            PathPoint::Vertex(v) => [0, u64::from(v.0), 0, 0],
            PathPoint::Edge { edge, t } => [1, u64::from(edge.0), t.to_bits(), 0],
            PathPoint::Face(p) => [
                2,
                u64::from(p.face.0),
                u64::from(p.uv[0].to_bits()),
                u64::from(p.uv[1].to_bits()),
            ],
        })
        .collect();
    seen.sort_unstable();
    tally.revisiting += u32::from(seen.windows(2).any(|w| w[0] == w[1]));
    turn
}

/// The curve of the review: size 38, three nodes around the bust. Its path
/// went `Face(7451)` → `Edge(22352, t = 0.13952)` → `Face(7451)` →
/// `Edge(22352, t = 0.14118)`: 0.87 mm forwards, 0.42 mm back, forwards
/// again.
#[test]
fn the_curve_of_the_review_does_not_fold() {
    let body = Body::of_size(&asset(), 38);
    let node = |face, u, v| SurfacePoint::new(FaceId(face), [u, v]).expect("inside the face");
    let nodes = [
        node(3072, 0.0, 0.407_698_45),
        node(7416, 0.564_107_24, 0.258_171_65),
        node(20633, 0.664_051_35, 0.104_112_24),
    ];
    let mut evaluator = CurveEvaluator::new(&body.topo);
    let mut out = CurvePath::new();
    let mut tally = Tally::default();
    let turn = spline(&body, &mut evaluator, &nodes, false, &mut out, &mut tally);
    let (index, degrees) = turn.expect("a line of many points");
    assert!(
        degrees <= FOLD_DEG,
        "a turn of {degrees}° at point {index}: {:?}",
        &out.path.points[index.saturating_sub(2)..(index + 3).min(out.path.points.len())]
    );
    assert_eq!(tally.with_fallback, 0);
}

// ---------------------------------------------------------------------------
// Splines at random over the torso
// ---------------------------------------------------------------------------

/// `curves` random splines on each of the sizes 38, 44 and 54; one line in
/// eight is closed. Panics on the first that is not valid or misses a node.
fn sample(curves: u32, seed: u64) -> Tally {
    let asset = asset();
    let mut tally = Tally::default();
    let mut worst = (0.0_f64, String::new());
    for size in [38, 44, 54] {
        let body = Body::of_size(&asset, size);
        let mut evaluator = CurveEvaluator::new(&body.topo);
        let mut out = CurvePath::new();
        let mut rng = Rng(seed ^ u64::from(size));
        let mut done = 0;
        while done < curves {
            let Some(nodes) = random_nodes(&body, &mut rng) else {
                continue;
            };
            let closed = nodes.len() > 3 && rng.next_u64().is_multiple_of(8);
            let turn = spline(&body, &mut evaluator, &nodes, closed, &mut out, &mut tally);
            if let Some((index, degrees)) = turn
                && degrees > worst.0
            {
                let gaps: Vec<f64> = nodes
                    .windows(2)
                    .map(|n| body.at(n[0]).distance(body.at(n[1])))
                    .collect();
                worst = (
                    degrees,
                    format!(
                        "size {size}, closed {closed}, point {index} of {:?}, node gaps {gaps:.0?}: {nodes:?}",
                        &out.path.points
                            [index.saturating_sub(1)..(index + 2).min(out.path.points.len())]
                    ),
                );
            }
            done += 1;
        }
    }
    eprintln!("{tally:?}; sharpest turn {:.1}°: {}", worst.0, worst.1);
    tally
}

/// A few hundred lines per size: seconds in a debug build.
#[test]
fn random_splines_on_the_torso_do_not_fold() {
    let tally = sample(400, 0x4D33);
    assert_eq!(tally.folded, 0, "{tally:?}");
}

/// The measure of the review, larger: 20 000 lines per size by default, or
/// `MOU_FOLD_SAMPLES` of them, from the seed `MOU_FOLD_SEED`. Run with
/// `cargo test --release -p mou-geodesic --test curve_folds -- --ignored
/// --nocapture`.
#[test]
#[ignore = "a minute in a release build"]
fn many_random_splines_on_the_torso_do_not_fold() {
    let number = |name: &str| std::env::var(name).ok().and_then(|v| v.parse::<u64>().ok());
    let curves =
        number("MOU_FOLD_SAMPLES").map_or(20_000, |n| u32::try_from(n).unwrap_or(u32::MAX));
    let tally = sample(curves, number("MOU_FOLD_SEED").unwrap_or(0x4D33));
    assert_eq!(tally.folded, 0, "{tally:?}");
}
