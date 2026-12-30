//! A taut line does not depend on the way it was drawn (decision D31,
//! review M1-1 "the geodesics depend on the direction"): on the real body at
//! the sizes of the table, the curve through `[A, B]` and the curve through
//! `[B, A]` are the same path point for point, one the reverse of the other.
//!
//! The solver alone does not promise it. Its path is *locally* shortest, and
//! which of several it finds depends on the end it starts from: the edge
//! path it begins with and the order in which it straightens the bends are
//! not symmetric. Over 60 000 pairs on the torso (the ignored test below)
//! the two paths are the same points bit for bit for 1 pair in 80; for the
//! others they are the same line with the crossings rounded differently,
//! except 3.5% that cross other edges and 0.18% whose lengths differ by more
//! than 0.5 mm, up to 23 mm. The curve evaluator always solves from the
//! lesser end to the greater and turns the result round; the tests here
//! measure both.
//!
//! The bodies are built like the document builds them: the asset, fitted to
//! the measurements of the size and morphed (`mou-mesh` with the feature
//! `body`, for these tests only).

use std::sync::LazyLock;

use glam::Vec3A;
use mou_geodesic::{BodySurface, CurveEvaluator, CurveKind, CurvePath};
use mou_math::Ray;
use mou_mesh::body::{BodyAsset, Fitter, MorphWeights, SizeRow, apply_morph};
use mou_mesh::{Bvh, PathPoint, SurfacePath, SurfacePoint, Topology, vertex_normals};
use proptest::prelude::*;

const ASSET: &[u8] = include_bytes!("../../../assets/body/female-v1.moubody");

/// The sizes of the table the lines are drawn on.
const SIZES: [u32; 3] = [38, 44, 54];

/// The body at one size of the table.
struct Body {
    topo: Topology,
    pos: Vec<Vec3A>,
    normals: Vec<Vec3A>,
    bvh: Bvh,
}

impl Body {
    fn of_size(asset: &BodyAsset, size: u32) -> Self {
        let row = SizeRow::of(size).expect("a size of the table");
        let mut weights = MorphWeights::zero();
        Fitter::new(asset).fit(&row.measurements(), &mut weights);
        let mut pos = vec![Vec3A::NAN; asset.neutral.len()];
        apply_morph(asset, &weights, &mut pos);
        let topo = asset.topology.clone();
        let mut normals = vec![Vec3A::ZERO; pos.len()];
        vertex_normals(&topo, &pos, &mut normals);
        let bvh = Bvh::build(&topo, &pos);
        Self {
            topo,
            pos,
            normals,
            bvh,
        }
    }

    fn surface(&self) -> BodySurface<'_> {
        BodySurface {
            topo: &self.topo,
            pos: &self.pos,
            normals: &self.normals,
            bvh: &self.bvh,
        }
    }
}

/// The bodies of [`SIZES`], built once for all the tests of this file.
static BODIES: LazyLock<Vec<Body>> = LazyLock::new(|| {
    let asset = BodyAsset::decode(ASSET).expect("the body asset of the repository");
    SIZES
        .iter()
        .map(|&size| Body::of_size(&asset, size))
        .collect()
});

/// `SplitMix64` (Steele, Lea, Flood 2014).
struct Rng(u64);

impl Rng {
    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Uniform over the multiples of 2^-24 in `[0, 1)`.
    #[allow(clippy::cast_precision_loss)]
    fn unit(&mut self) -> f32 {
        (self.next_u64() >> 40) as f32 / (1_u32 << 24) as f32
    }

    fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.unit()
    }
}

/// Heights between which the lines start, mm: from the hips to the
/// shoulders of every size.
const TORSO_Y_MM: [f32; 2] = [820.0, 1380.0];

/// Distance in space between the two nodes, mm: from a dart to a line
/// across the torso.
const NODE_GAP_MM: [f32; 2] = [30.0, 450.0];

/// Two nodes on the torso: one seen from somewhere around the body, the
/// other where the body is closest to a point 30 to 450 mm from it in a
/// random direction. One node in eight is moved onto the nearest corner of
/// its face and one in eight onto a side: lines start on vertices and edges
/// wherever they snap to another line. `None` if a point missed the body.
fn random_pair(body: &Body, rng: &mut Rng) -> Option<[SurfacePoint; 2]> {
    let (topo, pos) = (&body.topo, &body.pos);
    let angle = rng.range(0.0, std::f32::consts::TAU);
    let y = rng.range(TORSO_Y_MM[0], TORSO_Y_MM[1]);
    let inwards = Vec3A::new(-angle.sin(), 0.0, -angle.cos());
    let ray = Ray::new(Vec3A::new(0.0, y, 0.0) - inwards * 700.0, inwards);
    let first = body.bvh.raycast(topo, pos, &ray, 700.0)?.point;
    let heading = Vec3A::new(
        rng.range(-1.0, 1.0),
        rng.range(-1.0, 1.0),
        rng.range(-1.0, 1.0),
    )
    .try_normalize()?;
    let gap = rng.range(NODE_GAP_MM[0], NODE_GAP_MM[1]);
    let target = first.position(topo, pos) + heading * gap;
    let second = body
        .bvh
        .closest_point(topo, pos, target, 2.0 * gap, |_| true)?
        .point;
    let mut snapped = |point: SurfacePoint| {
        let [u, v] = point.uv;
        let moved = match rng.next_u64() % 8 {
            0 => SurfacePoint::new(
                point.face,
                [u.round(), if u < 0.5 { v.round() } else { 0.0 }],
            ),
            1 => SurfacePoint::new(point.face, [u, 0.0]),
            _ => None,
        };
        moved.unwrap_or(point)
    };
    Some([snapped(first), snapped(second)])
}

/// The curve through `nodes`, which must exist and be a valid path through
/// them.
fn curve(
    body: &Body,
    evaluator: &mut CurveEvaluator,
    nodes: &[SurfacePoint],
    kind: CurveKind,
    out: &mut CurvePath,
) -> f64 {
    let info = evaluator
        .evaluate(&body.surface(), nodes, kind, false, out)
        .unwrap_or_else(|e| panic!("{nodes:?} {kind:?}: {e}"));
    assert_eq!(out.path.validate(&body.topo), Ok(()), "{nodes:?}");
    for (i, &node) in nodes.iter().enumerate() {
        let expected = PathPoint::from_surface_point(&body.topo, node);
        assert_eq!(out.node_point(i), Some(expected), "node {i} of {nodes:?}");
    }
    assert_eq!(info.fallback_spans, 0, "{nodes:?}");
    info.length_mm
}

/// What was measured over a sample of pairs.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
struct Tally {
    pairs: u32,
    /// Pairs whose two geodesics, one from each end, are not the same
    /// points bit for bit: what the solver does on its own.
    solver_differs: u32,
    /// Of those, the pairs whose two geodesics do not even cross the same
    /// edges and vertices: two different lines, not one line rounded in two
    /// ways.
    solver_other_route: u32,
    /// Of those, the pairs whose lengths differ by more than 0.5 mm.
    solver_differs_half_mm: u32,
    /// Largest difference between the two lengths, mm.
    solver_worst_mm: f64,
    /// Pairs whose two curves, `[A, B]` and `[B, A]`, are not the same
    /// points in the opposite order. Must stay 0.
    curve_differs: u32,
    /// Largest difference between the lengths of the two curves, mm: the
    /// same segments added up in the opposite order.
    curve_worst_mm: f64,
    /// Curves that are not the solver's path point for point: they pass
    /// through a vertex, and their stretches were written again.
    curve_retraced: u32,
    /// Farthest a point of a curve is from the same point of the solver's
    /// path, mm.
    curve_shift_mm: f64,
}

/// Farthest a crossing of a curve may be from the crossing of the solver's
/// path on the same edge, mm. A crossing of the solver that falls within
/// `CROSSING_SNAP` of a vertex becomes the vertex, while its line passes up
/// to 10⁻⁴ of an edge from it (a micron); the curve aims the stretches on
/// the two sides at the vertex itself. The line moves sideways by that
/// micron at most; a crossing of an edge it meets at a grazing angle slides
/// along the edge by much more. Measured over 9,000 pairs: 0.021 mm.
const RETRACE_SHIFT_MM: f64 = 0.05;

/// How far `line` is from `solved`, mm: the largest distance between points
/// at the same place in the two, which must be the same vertices and face
/// points and crossings of the same edges; infinite if they are not.
fn retrace_shift_mm(body: &Body, line: &[PathPoint], solved: &[PathPoint]) -> f64 {
    if line.len() != solved.len() {
        return f64::INFINITY;
    }
    let at = |point: &PathPoint| point.position_f64(&body.topo, &body.pos);
    line.iter()
        .zip(solved)
        .map(|(p, q)| match (p, q) {
            (PathPoint::Edge { edge, .. }, PathPoint::Edge { edge: other, .. })
                if edge == other =>
            {
                at(p).distance(at(q))
            }
            _ if p == q => 0.0,
            _ => f64::INFINITY,
        })
        .fold(0.0, f64::max)
}

/// Evaluates the pair both ways, as a taut line and as a spline of two
/// nodes, and adds it to `tally`. Panics if a curve is not a valid path
/// through its nodes.
fn measure(
    body: &Body,
    evaluator: &mut CurveEvaluator,
    [a, b]: [SurfacePoint; 2],
    tally: &mut Tally,
) {
    let (topo, pos) = (&body.topo, &body.pos);
    tally.pairs += 1;

    // The solver alone, from each end.
    let (mut there, mut back) = (SurfacePath::new(), SurfacePath::new());
    let solver = evaluator.solver();
    let there_mm = solver
        .shortest_path(topo, pos, a, b, &mut there)
        .unwrap_or_else(|e| panic!("{a:?} {b:?}: {e}"))
        .length_mm;
    let back_mm = solver
        .shortest_path(topo, pos, b, a, &mut back)
        .unwrap_or_else(|e| panic!("{b:?} {a:?}: {e}"))
        .length_mm;
    back.points.reverse();
    if there.points != back.points {
        let difference = (there_mm - back_mm).abs();
        tally.solver_differs += 1;
        let route = |path: &SurfacePath| -> Vec<(u8, u32)> {
            path.points
                .iter()
                .map(|point| match *point {
                    PathPoint::Vertex(v) => (0, v.0),
                    PathPoint::Edge { edge, .. } => (1, edge.0),
                    PathPoint::Face(p) => (2, p.face.0),
                })
                .collect()
        };
        tally.solver_other_route += u32::from(route(&there) != route(&back));
        tally.solver_differs_half_mm += u32::from(difference > 0.5);
        tally.solver_worst_mm = tally.solver_worst_mm.max(difference);
    }

    // The curves.
    let (mut forwards, mut backwards) = (CurvePath::new(), CurvePath::new());
    for kind in [CurveKind::Geodesic, CurveKind::Spline] {
        let forwards_mm = curve(body, evaluator, &[a, b], kind, &mut forwards);
        let backwards_mm = curve(body, evaluator, &[b, a], kind, &mut backwards);
        backwards.path.points.reverse();
        let same = forwards.path.points == backwards.path.points;
        if kind == CurveKind::Geodesic {
            tally.curve_differs += u32::from(!same);
            tally.curve_worst_mm = tally.curve_worst_mm.max((forwards_mm - backwards_mm).abs());
        }
        assert!(
            same,
            "{kind:?} from {a:?} to {b:?} is {forwards_mm} mm one way and {backwards_mm} mm the other"
        );
        // One of the two is the solver's own path: the very same points
        // when it passes through no vertex, and otherwise the same vertices
        // and edges with every stretch between two vertices written in its
        // one way (`retrace`).
        let line = &forwards.path.points;
        let through_vertex = line[1..line.len().max(2) - 1]
            .iter()
            .any(|point| matches!(point, PathPoint::Vertex(_)));
        let shift = retrace_shift_mm(body, line, &there.points).min(retrace_shift_mm(
            body,
            line,
            &back.points,
        ));
        assert!(
            if through_vertex {
                shift <= RETRACE_SHIFT_MM
            } else {
                shift == 0.0
            },
            "{kind:?} from {a:?} to {b:?} is neither geodesic of the solver: {shift} mm away"
        );
        if kind == CurveKind::Geodesic {
            tally.curve_retraced += u32::from(shift > 0.0);
            tally.curve_shift_mm = tally.curve_shift_mm.max(shift);
        }
    }
}

/// `pairs` random pairs on each size.
fn sample(pairs: u32, seed: u64) -> Tally {
    let mut tally = Tally::default();
    for (body, size) in BODIES.iter().zip(SIZES) {
        let mut evaluator = CurveEvaluator::new(&body.topo);
        let mut rng = Rng(seed ^ u64::from(size));
        let mut done = 0;
        while done < pairs {
            if let Some(pair) = random_pair(body, &mut rng) {
                measure(body, &mut evaluator, pair, &mut tally);
                done += 1;
            }
        }
    }
    eprintln!("{tally:?}");
    tally
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(24))]

    /// On the real body: `[A, B]` and `[B, A]` are the same points in the
    /// opposite order, bit for bit, as taut lines and as splines.
    #[test]
    fn both_ways_give_the_same_line_on_the_body(seed in any::<u64>()) {
        let mut rng = Rng(seed);
        let mut tally = Tally::default();
        for body in BODIES.iter() {
            let mut evaluator = CurveEvaluator::new(&body.topo);
            let mut done = 0;
            while done < 6 {
                if let Some(pair) = random_pair(body, &mut rng) {
                    measure(body, &mut evaluator, pair, &mut tally);
                    done += 1;
                }
            }
        }
        prop_assert_eq!(tally.curve_differs, 0);
    }
}

/// The curve through a chain of nodes, taken the other way, is the same
/// line: every stretch between two nodes is the same whichever way it is
/// run.
#[test]
fn a_chain_of_taut_stretches_reverses_exactly() {
    let body = &BODIES[0];
    let mut evaluator = CurveEvaluator::new(&body.topo);
    let (mut forwards, mut backwards) = (CurvePath::new(), CurvePath::new());
    let mut rng = Rng(0x7E5A);
    let mut done = 0;
    while done < 60 {
        let (Some([a, b]), Some([c, d])) =
            (random_pair(body, &mut rng), random_pair(body, &mut rng))
        else {
            continue;
        };
        let mut nodes = [a, b, c, d];
        curve(
            body,
            &mut evaluator,
            &nodes,
            CurveKind::Geodesic,
            &mut forwards,
        );
        nodes.reverse();
        curve(
            body,
            &mut evaluator,
            &nodes,
            CurveKind::Geodesic,
            &mut backwards,
        );
        backwards.path.points.reverse();
        assert_eq!(forwards.path.points, backwards.path.points, "{nodes:?}");
        // The nodes are at the mirrored places.
        let last = u32::try_from(forwards.path.points.len() - 1).expect("a short path");
        let mirrored: Vec<u32> = backwards
            .node_index
            .iter()
            .rev()
            .map(|&i| last - i)
            .collect();
        assert_eq!(forwards.node_index, mirrored, "{nodes:?}");
        done += 1;
    }
}

/// The measure of the review, 60 000 pairs: 20 000 per size by default, or
/// `MOU_DIRECTION_SAMPLES` of them, from the seed `MOU_DIRECTION_SEED`.
/// Prints how often the solver alone differs and by how much. Run with
/// `cargo test --release -p mou-geodesic --test curve_direction -- --ignored
/// --nocapture`.
#[test]
#[ignore = "a minute in a release build"]
fn many_pairs_on_the_torso_give_the_same_line_both_ways() {
    let number = |name: &str| std::env::var(name).ok().and_then(|v| v.parse::<u64>().ok());
    let pairs =
        number("MOU_DIRECTION_SAMPLES").map_or(20_000, |n| u32::try_from(n).unwrap_or(u32::MAX));
    let tally = sample(pairs, number("MOU_DIRECTION_SEED").unwrap_or(0xD31));
    assert_eq!(tally.curve_differs, 0, "{tally:?}");
    // The sample does exercise the case: the solver alone is not symmetric.
    assert!(tally.solver_differs > 0, "{tally:?}");
}
