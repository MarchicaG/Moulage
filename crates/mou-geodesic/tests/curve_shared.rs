//! Lines that run together are one line, point for point (review M2-a-1,
//! problem G1).
//!
//! On a mesh the shortest paths from one point to two targets close to each
//! other coincide up to a vertex (a saddle: under the bust, in the armpit)
//! and part there. That is right geometry, and the cut can only treat the
//! common stretch as one arc if the two paths have the very same points on
//! it. Before the fix they did only when both were computed from the shared
//! node: with one computed towards it, the crossings of the common stretch
//! differed in the last bits (the solver lays the strip flat from the end it
//! starts from) and the cut saw two lines a few 10⁻¹³ mm apart.
//!
//! The bodies are built like the document builds them (`mou-mesh` with the
//! feature `body`, for these tests only).

// Whether two crossings are the same bits is the point.
#![allow(clippy::float_cmp)]

use glam::{DVec3, Vec3A};
use mou_geodesic::{BodySurface, CurveEvaluator, CurveKind, CurvePath};
use mou_math::Ray;
use mou_mesh::body::zones::FaceZone;
use mou_mesh::body::{BodyAsset, Fitter, MorphWeights, SizeRow, apply_morph};
use mou_mesh::{Bvh, FaceId, PathPoint, SurfacePoint, Topology, vertex_normals};

const ASSET: &[u8] = include_bytes!("../../../assets/body/female-v1.moubody");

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

fn asset() -> BodyAsset {
    BodyAsset::decode(ASSET).expect("the body asset of the repository")
}

/// The points of the line through `nodes`, in the order of the nodes.
fn line(
    body: &Body,
    evaluator: &mut CurveEvaluator,
    nodes: [SurfacePoint; 2],
    kind: CurveKind,
) -> Vec<PathPoint> {
    let mut out = CurvePath::new();
    evaluator
        .evaluate(&body.surface(), &nodes, kind, false, &mut out)
        .unwrap_or_else(|e| panic!("{nodes:?}: {e}"));
    assert_eq!(out.path.validate(&body.topo), Ok(()), "{nodes:?}");
    out.path.points
}

/// How two lines that start from the same point run together.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Stem {
    /// Leading points equal bit for bit.
    points: usize,
    /// Length of the stretch they span, mm.
    length_mm: f64,
    /// The last of them.
    last: PathPoint,
    /// Crossings of one edge by both lines whose parameters differ by less
    /// than [`SAME_PLACE`] and are not equal: one place written twice.
    twice: usize,
    /// Length, mm, over which the second line runs within [`HAIR_MM`] of
    /// the first after they have parted.
    hair_mm: f64,
}

/// Parameters of an edge closer than this are the same crossing computed
/// twice: the rounding of a strip laid flat is about 10⁻¹³ of its length.
const SAME_PLACE: f64 = 1e-9;

/// Two lines closer than this, mm, away from the point where they part, are
/// on top of each other for the cut: a region a micron wide between them.
const HAIR_MM: f64 = 1e-3;

/// Distance from the point where two lines part, mm, within which they are
/// of course close: two lines that leave a vertex 0.1° apart are a micron
/// apart half a millimetre later.
const PARTING_MM: f64 = 2.0;

fn stem(body: &Body, p: &[PathPoint], q: &[PathPoint]) -> Stem {
    assert_eq!(p.first(), q.first(), "the two lines start from one point");
    let points = p.iter().zip(q).take_while(|(a, b)| a == b).count();
    let at = |point: &PathPoint| point.position_f64(&body.topo, &body.pos);
    let length_mm = p[..points]
        .windows(2)
        .map(|w| at(&w[0]).distance(at(&w[1])))
        .sum();
    let mut twice = 0;
    for a in p {
        let PathPoint::Edge { edge, t } = *a else {
            continue;
        };
        for b in q {
            if let PathPoint::Edge { edge: other, t: s } = *b
                && other == edge
                && s != t
            {
                twice += usize::from((s - t).abs() < SAME_PLACE);
            }
        }
    }
    // After the stem: how long the second line stays on top of the first.
    let first: Vec<DVec3> = p.iter().map(at).collect();
    let distance = |x: DVec3| {
        first
            .windows(2)
            .map(|w| {
                let along = w[1] - w[0];
                let t = ((x - w[0]).dot(along) / along.length_squared()).clamp(0.0, 1.0);
                x.distance(w[0] + along * t)
            })
            .fold(f64::INFINITY, f64::min)
    };
    let parting = at(&p[points - 1]);
    let mut hair_mm = 0.0;
    for w in q[points - 1..].windows(2) {
        let (a, b) = (at(&w[0]), at(&w[1]));
        let middle = (a + b) * 0.5;
        if middle.distance(parting) >= PARTING_MM
            && distance(a) < HAIR_MM
            && distance(middle) < HAIR_MM
            && distance(b) < HAIR_MM
        {
            hair_mm += a.distance(b);
        }
    }
    Stem {
        points,
        length_mm,
        last: p[points - 1],
        twice,
        hair_mm,
    }
}

/// The four ways to compute two lines from one node: each of them from the
/// node or towards it. The stem must be the same in all four.
fn stems(
    body: &Body,
    evaluator: &mut CurveEvaluator,
    node: SurfacePoint,
    targets: [SurfacePoint; 2],
    kind: CurveKind,
) -> Stem {
    let mut both_ways = |target: SurfacePoint| {
        let out = line(body, evaluator, [node, target], kind);
        let mut back = line(body, evaluator, [target, node], kind);
        back.reverse();
        assert_eq!(out, back, "{node:?} to {target:?}: not the same line back");
        out
    };
    let (p, q) = (both_ways(targets[0]), both_ways(targets[1]));
    stem(body, &p, &q)
}

fn anchor(face: u32, u: f32, v: f32) -> SurfacePoint {
    SurfacePoint::new(FaceId(face), [u, v]).expect("inside the face")
}

/// Variant A of the review: size 44, two taut lines of 270 and 264 mm whose
/// first 110.9 mm, up to vertex 1851, are one stretch (110.6 on the body of
/// the review: size 44 is a little lighter since the hip line moved). Both are computed
/// from the node, and were equal there already.
#[test]
fn the_lines_of_the_review_that_were_refused_share_their_stem() {
    let body = Body::of_size(&asset(), 44);
    let mut evaluator = CurveEvaluator::new(&body.topo);
    let node = anchor(2259, 0.441_208_84, 0.501_912_8);
    let targets = [
        anchor(20861, 0.011_728_392, 0.325_724_12),
        anchor(20854, 0.059_646_282, 0.232_187_18),
    ];
    for kind in [CurveKind::Geodesic, CurveKind::Spline] {
        let stem = stems(&body, &mut evaluator, node, targets, kind);
        assert_eq!(stem.points, 15, "{kind:?}: {stem:?}");
        assert!((stem.length_mm - 110.9).abs() < 0.1, "{kind:?}: {stem:?}");
        assert!(matches!(stem.last, PathPoint::Vertex(v) if v.0 == 1851));
        assert_eq!(stem.twice, 0, "{kind:?}: {stem:?}");
        assert!(stem.hair_mm == 0.0, "{kind:?}: {stem:?}");
    }
}

/// Variant B of the review: size 44, two taut lines of 292 mm whose first
/// 58.6 mm run together. The solver computes them from their far ends: the
/// common stretch came out twice, with crossings 10⁻¹⁵ apart, and the cut
/// made a region of 3·10⁻⁶ mm² between the two.
#[test]
fn the_lines_of_the_review_that_ran_a_hair_apart_share_their_stem() {
    let body = Body::of_size(&asset(), 44);
    let mut evaluator = CurveEvaluator::new(&body.topo);
    let node = anchor(15732, 0.840_007_07, 0.034_120_7);
    let targets = [
        anchor(15671, 0.459_362_33, 0.075_105_55),
        anchor(15669, 0.499_262_8, 0.038_447_138),
    ];
    for kind in [CurveKind::Geodesic, CurveKind::Spline] {
        let stem = stems(&body, &mut evaluator, node, targets, kind);
        assert!((stem.length_mm - 58.6).abs() < 0.1, "{kind:?}: {stem:?}");
        assert!(matches!(stem.last, PathPoint::Vertex(_)), "{stem:?}");
        assert_eq!(stem.twice, 0, "{kind:?}: {stem:?}");
        assert!(stem.hair_mm == 0.0, "{kind:?}: {stem:?}");
    }
}

// ---------------------------------------------------------------------------
// Pairs of lines at random over the torso
// ---------------------------------------------------------------------------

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

/// The point of the torso seen from around the body at height `y`, mm, and
/// angle `angle`; `None` off the body or on head, arms, hands and feet.
fn on_torso(body: &Body, zones: &[FaceZone], y: f32, angle: f32) -> Option<SurfacePoint> {
    let inwards = Vec3A::new(-angle.sin(), 0.0, -angle.cos());
    let ray = Ray::new(Vec3A::new(0.0, y, 0.0) - inwards * 700.0, inwards);
    let hit = body.bvh.raycast(&body.topo, &body.pos, &ray, 700.0)?;
    (zones[hit.point.face.index()] == FaceZone::NONE).then_some(hit.point)
}

/// Radius of the torso used to turn a distance around it into an angle, mm.
const TORSO_RADIUS_MM: f32 = 140.0;

/// A node and two targets 80 to 300 mm from it and 5 to 40 mm from each
/// other: the sample of the review.
fn fan(
    body: &Body,
    zones: &[FaceZone],
    rng: &mut Rng,
) -> Option<(SurfacePoint, [SurfacePoint; 2])> {
    let (y, angle) = (
        rng.range(830.0, 1380.0),
        rng.range(0.0, std::f32::consts::TAU),
    );
    let node = on_torso(body, zones, y, angle)?;
    let heading = rng.range(0.0, std::f32::consts::TAU);
    let reach = rng.range(80.0, 300.0);
    let (dy, da) = (
        reach * heading.sin(),
        reach * heading.cos() / TORSO_RADIUS_MM,
    );
    let apart = rng.range(5.0, 40.0);
    let (sy, sa) = (
        -apart * heading.cos(),
        apart * heading.sin() / TORSO_RADIUS_MM,
    );
    let first = on_torso(body, zones, y + dy, angle + da)?;
    let second = on_torso(body, zones, y + dy + sy, angle + da + sa)?;
    Some((node, [first, second]))
}

/// Six hundred pairs of lines from a shared node at sizes 38, 44 and 54,
/// taut and smooth, each computed both ways. Where two of them cross the
/// same edge at the same place, the place is written once: the stretch they
/// share has the very same points in both. Before the fix one pair in
/// seventy had a common stretch written twice.
#[test]
fn lines_from_one_node_write_their_common_stretch_once() {
    let asset = asset();
    let mut rng = Rng(0x6731_0A5E);
    let (mut pairs, mut sharing, mut longest) = (0_u32, 0_u32, 0.0_f64);
    let (mut hairs, mut hair_mm) = (0_u32, 0.0_f64);
    for size in [38, 44, 54] {
        let body = Body::of_size(&asset, size);
        let mut evaluator = CurveEvaluator::new(&body.topo);
        let mut made = 0;
        while made < 200 {
            let Some((node, targets)) = fan(&body, &asset.zones, &mut rng) else {
                continue;
            };
            made += 1;
            let kind = if made % 2 == 0 {
                CurveKind::Geodesic
            } else {
                CurveKind::Spline
            };
            let stem = stems(&body, &mut evaluator, node, targets, kind);
            assert_eq!(
                stem.twice, 0,
                "size {size}, {node:?} to {targets:?}: a common stretch written twice, {stem:?}"
            );
            pairs += 1;
            if stem.points > 1 {
                // Lines part at a vertex: nowhere else can a straight line
                // on a mesh become two.
                assert!(
                    matches!(stem.last, PathPoint::Vertex(_)),
                    "size {size}, {node:?} to {targets:?}: {stem:?}"
                );
                sharing += 1;
                longest = longest.max(stem.length_mm);
            }
            hairs += u32::from(stem.hair_mm > 0.0);
            hair_mm += stem.hair_mm;
        }
    }
    println!(
        "{pairs} pairs: {sharing} share a stretch (the longest {longest:.1} mm); \
         {hairs} run a hair apart after parting, for {hair_mm:.1} mm in all"
    );
    // One pair of the sample is two different lines that leave their node
    // 0.007° apart, with no stretch in common: at size 38, two smooth lines
    // towards the saddle at vertex 8170, 100 mm away, one through the vertex
    // and one 12 µm beside it. They are 0.3 µm apart at the first edge and
    // within `HAIR_MM` up to 2.9 mm from the node, 0.9 mm beyond
    // `PARTING_MM`. Right geometry, the "true slivers" of the decision on
    // lines that run together; any other pair is a defect.
    assert_eq!(hairs, 1, "lines on top of each other after parting");
    assert!(hair_mm < 1.0, "{hair_mm} mm of lines on top of each other");
    // The sample does contain what the test is about.
    assert!(sharing >= 10, "only {sharing} pairs share a stretch");
    assert!(longest > 50.0);
}
