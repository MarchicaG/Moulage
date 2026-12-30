//! The distance field of the skin on the bodies of the product (M4-T14, D67): the nine
//! sizes, the ends of the sliders, a thousand random bodies.
//!
//! The judges are slow and exact, and none of them is the builder: the distance from the
//! BVH of the skin, and the winding number of the skin round a point by the solid angles of
//! every triangle (`sdf_common`).
//!
//! What is held, in order: the grid of every body is sound (no NaN, the surface closed, no
//! jump between two nodes); a node holds the distance and the side; between the nodes the
//! field is within the tolerance of the plan on most of what a garment covers and says by
//! how much it is not in the creases; the side is right where the skin touches itself
//! (between the legs, the armpits, the cleft of the buttocks, under and between the
//! breasts) and where it goes through itself (random bodies); which surface
//! `BodyScene::bvh` serves.
//!
//! Two measures print a table and hold nothing: `--ignored the_slope_in_the_cleft` and
//! `--ignored a_thousand_bodies_in_slices` (run them with `--release --nocapture`).

// Exact comparisons are the point; a, b, c, p, q, i, j, k, n, v, w are the usual names; the
// casts are between counts, indices and millimetres far inside their ranges.
#![allow(
    clippy::float_cmp,
    clippy::many_single_char_names,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss
)]

#[allow(dead_code)]
#[path = "../../mou-sim/tests/sdf_common/mod.rs"]
mod sdf_common;

use std::fmt::Write as _;
use std::sync::LazyLock;
use std::time::Instant;

use glam::{Vec3, Vec3A};
use mou_core::{Command, Edit, Engine, GestureId};
use mou_math::Ray;
use mou_mesh::body::{
    BodyAsset, Fitter, LandmarkKey, MeasureKey, MorphWeights, SIZES_IT, TargetAxis, WEIGHT_LIMITS,
    apply_morph,
};
use mou_mesh::{Bvh, vertex_normals};
use mou_sim::cpu::Collider;
use mou_sim::sdf::{
    BAND_MM, HALF_STEP, STEP_MM, SdfBuilder, SdfGrid, SdfStats, TRUSTED_MM, UNIT_WORK, half_to_f32,
};
use sdf_common::{Rng, winding};

/// The asset under version control.
const ASSET: &[u8] = include_bytes!("../../../assets/body/female-v1.moubody");

static BODY: LazyLock<BodyAsset> =
    LazyLock::new(|| BodyAsset::decode(ASSET).expect("the versioned asset decodes"));

/// The nine sizes of the table.
const SIZES: [u32; 9] = [38, 40, 42, 44, 46, 48, 50, 52, 54];

/// Slider ranges of the document (`docs/DECISIONS.md`, M1-T17), mm, in the order of the
/// measurements: as in `mou-mesh/tests/body_form.rs`.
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
// Tolerances, mm. Each says what was measured (2026-11-26, the nine sizes).
// ---------------------------------------------------------------------------

/// A node against the distance from the BVH: half a step of a half float at the end of the
/// band (2⁻⁷ mm between 16 and 32), half a quantum of the build, the `f32` of two ways of
/// computing a distance. Measured: 0.0080.
const NODE_MM: f32 = 0.012;

/// Two nodes a step apart differ by a step at most: a distance is 1-Lipschitz and its sign
/// changes only on the skin. A node on the wrong side shows here as a jump of twice its
/// distance. Plus two of [`NODE_MM`].
const LIPSCHITZ_MM: f32 = STEP_MM + 2.0 * NODE_MM;

/// The plan: between the nodes, within the band, the field is this close to the distance.
const PLAN_MM: f32 = 0.5;

/// The share of the points on what a garment covers (trunk, legs, arms) that may be
/// farther than [`PLAN_MM`]. At a step of 6 mm the plan does not hold everywhere: a
/// trilinear blend rounds a crease of the distance by a quarter of a step times the jump
/// of its slope, and the distance from the skin has creases on the middle of every hollow
/// (armpit, groin, cleft, under the breasts, between the hands and the belly) and, inside,
/// on the axis of every limb. Measured: 1.2% to 1.7% of the points (at a step of 4 mm,
/// tried: 0.2% to 0.4%, with three times the nodes).
const OVER_PLAN_SHARE: f64 = 0.025;

/// The farthest the field is from the distance on what a garment covers, within the
/// trusted band: half a step, where two walls face each other. Measured: 3.06 (the hollow
/// of the armpit 13 mm from the skin, the axis of the wrist 12 mm inside, between the
/// thighs).
const CREASE_MM: f32 = 4.0;

/// Where a cloth 2 mm thick rests (outside, within 4 mm of the skin of what a garment
/// covers): how much farther than it is the field may say the skin is. This is how deep
/// the cloth can sink towards the skin. Measured: 0.86 on the ten thousand points (the tip
/// of a breast, the rim of the navel), 1.00 in the armpit of size 54.
const REST_OVER_MM: f32 = 1.4;

/// The same, the other way: how much nearer than it is. This is how far the cloth floats
/// off the bottom of a crease. Measured: 2.66 (the groin, the cleft of the buttocks).
const REST_UNDER_MM: f32 = 3.3;

/// Between the nodes, a point of what a garment covers that is inside the skin by more
/// than this is inside for the field too. Measured: 0.89 (the tip of a breast).
const SIDE_IN_MM: f32 = 1.25;

/// Between the nodes, a point outside the skin by more than this is outside for the field
/// too: a slit narrower than a step has no node in it and is closed. Measured: 1.92.
const SIDE_OUT_MM: f32 = 3.0;

/// Most nodes of the grid of a body of the sliders: the plan estimated 3 million. Measured:
/// 3.27 to 3.87 million at the sizes (6.5 to 7.7 MB), 2.99 to 4.14 at the ends of the
/// sliders (the height and the length of the arm).
const MAX_BODY_NODES: usize = 4_500_000;

/// Most nodes of the grid of a random body, whose weights go past the sliders (tall, long
/// arms held wide). Measured: 7.9 million, 15.8 MB.
const MAX_RANDOM_NODES: usize = 9_000_000;

// ---------------------------------------------------------------------------
// Bodies
// ---------------------------------------------------------------------------

fn morphed(weights: &MorphWeights) -> Vec<Vec3A> {
    let mut positions = vec![Vec3A::NAN; BODY.neutral.len()];
    apply_morph(&BODY, weights, &mut positions);
    positions
}

fn fitted(fitter: &mut Fitter, target: &[f64; MeasureKey::COUNT]) -> Vec<Vec3A> {
    let mut weights = MorphWeights::zero();
    fitter.fit(target, &mut weights);
    morphed(&weights)
}

/// The skin of a size: what the engine has at that size
/// (`the_tree_of_the_scene_is_not_of_the_skin`).
fn size_body(size: u32) -> Vec<Vec3A> {
    let row = SIZES_IT.iter().find(|r| r.size == size).expect("a size");
    fitted(&mut Fitter::new(&BODY), &row.measurements())
}

/// The bodies at the two ends of every slider, the other measurements those of size 42.
fn slider_ends() -> Vec<(String, Vec<Vec3A>)> {
    let mut fitter = Fitter::new(&BODY);
    let start = SIZES_IT[2].measurements();
    let mut bodies = Vec::new();
    for key in MeasureKey::ALL {
        let (low, high) = SLIDER_RANGES_MM[key.index()];
        for end in [low, high] {
            let mut target = start;
            target[key.index()] = end;
            bodies.push((format!("{key:?} {end}"), fitted(&mut fitter, &target)));
        }
    }
    bodies
}

/// The weights of the random body of a seed: anywhere inside the limits of the fit, about
/// one in four zero. The bodies of `mou-mesh/tests/body_form.rs`, seed for seed.
fn random_weights(seed: u64) -> MorphWeights {
    let mut rng = Rng(seed);
    let mut weights = MorphWeights::zero();
    for axis in TargetAxis::ALL {
        if rng.next_u64().is_multiple_of(4) {
            continue;
        }
        let [low, high] = WEIGHT_LIMITS[axis.index()];
        weights.set(axis, rng.between(f64::from(low), f64::from(high)) as f32);
    }
    weights
}

/// Vertices of one side of the body that are on the other side of the plane of symmetry,
/// and how far across the farthest is, mm: where the skin goes through itself.
fn across_the_middle(pos: &[Vec3A]) -> (Vec<usize>, f32) {
    let mut across = Vec::new();
    let mut deepest = 0.0_f32;
    for (v, (p, neutral)) in pos.iter().zip(&BODY.neutral).enumerate() {
        if neutral.x.abs() > 0.01 && p.x * neutral.x < 0.0 {
            across.push(v);
            deepest = deepest.max(p.x.abs());
        }
    }
    (across, deepest)
}

// ---------------------------------------------------------------------------
// Judges
// ---------------------------------------------------------------------------

/// The skin of a body with what the judges need.
struct Skin {
    pos: Vec<Vec3A>,
    bvh: Bvh,
    normals: Vec<Vec3A>,
}

impl Skin {
    fn new(pos: Vec<Vec3A>) -> Self {
        let mut normals = vec![Vec3A::ZERO; pos.len()];
        vertex_normals(&BODY.topology, &pos, &mut normals);
        Self {
            bvh: Bvh::build(&BODY.topology, &pos),
            normals,
            pos,
        }
    }

    /// Distance of `p` from the skin, by the BVH; whether the nearest face is of what a
    /// garment covers; and the side the normal at the nearest point says (D67 as written:
    /// "the sign from the normal"), to count how often it is wrong.
    fn nearest(&self, p: Vec3) -> (f32, bool, bool) {
        let hit = self
            .bvh
            .closest_point(
                &BODY.topology,
                &self.pos,
                Vec3A::from(p),
                f32::INFINITY,
                |_| true,
            )
            .expect("a body");
        let [a, b, c] = BODY.topology.face_vertices(hit.point.face);
        let [w0, w1, w2] = hit.point.barycentric();
        let normal = self.normals[a.index()] * w0
            + self.normals[b.index()] * w1
            + self.normals[c.index()] * w2;
        let inside_by_normal = (Vec3A::from(p) - hit.position).dot(normal) < 0.0;
        let wearable = BODY.zones[hit.point.face.index()].is_wearable();
        (hit.dist, wearable, inside_by_normal)
    }

    /// Whether `p` is inside the skin: the skin winds round it once or more.
    fn inside(&self, p: Vec3) -> bool {
        let number = winding(&self.pos, BODY.topology.triangles(), p.as_dvec3());
        assert!(
            (number - number.round()).abs() < 1e-6,
            "the skin is closed: {number} at {p}"
        );
        number > 0.5
    }

    fn landmark(&self, key: LandmarkKey) -> Vec3 {
        let point = BODY.refs.landmark(key).expect("a landmark");
        Vec3::from(point.position(&BODY.topology, &self.pos))
    }
}

fn build(pos: &[Vec3A]) -> (SdfGrid, SdfStats) {
    let tris = BODY.topology.triangles();
    let mut builder = SdfBuilder::new();
    builder.start(pos, tris);
    assert!(builder.advance(pos, tris, u32::MAX));
    let stats = *builder.stats();
    let mut grid = SdfGrid::new();
    assert!(builder.take(&mut grid));
    (grid, stats)
}

/// What the grid of any body must be: closed, nothing left out, no NaN, nothing beyond
/// the band, the faces of the box far outside, no jump between two nodes. `values` is a
/// buffer for the texels as numbers.
fn check_grid(what: &str, grid: &SdfGrid, stats: &SdfStats, most: usize, values: &mut Vec<f32>) {
    assert_eq!(
        (
            stats.open_rows,
            stats.skipped_triangles,
            stats.inverted_nodes,
            stats.clipped
        ),
        (0, 0, 0, false),
        "{what}"
    );
    assert!(
        stats.longest_unit <= UNIT_WORK + UNIT_WORK / 10,
        "{what}: {stats:?}"
    );
    let [nx, ny, nz] = grid.dims().map(|n| n as usize);
    assert!(grid.len() <= most, "{what}: {} nodes", grid.len());
    values.clear();
    values.extend(grid.texels().iter().map(|&bits| half_to_f32(bits)));
    for (index, &v) in values.iter().enumerate() {
        // A NaN fails the comparison.
        assert!(v.abs() <= BAND_MM, "{what}: {v} at {index}");
        let (i, j, k) = (index % nx, index / nx % ny, index / (nx * ny));
        if i == 0 || j == 0 || k == 0 || i + 1 == nx || j + 1 == ny || k + 1 == nz {
            assert_eq!(v, BAND_MM, "{what}: node {i} {j} {k} on the box");
        }
        for (ok, next) in [(i + 1 < nx, 1), (j + 1 < ny, nx), (k + 1 < nz, nx * ny)] {
            if ok {
                let w = values[index + next];
                assert!(
                    (v - w).abs() <= LIPSCHITZ_MM,
                    "{what}: {v} at node {i} {j} {k}, {w} at the next"
                );
            }
        }
    }
}

/// A place where the skin touches itself or nearly: a box round it.
struct Zone {
    name: &'static str,
    min: Vec3,
    max: Vec3,
}

fn zones(skin: &Skin) -> Vec<Zone> {
    let crotch = skin.landmark(LandmarkKey::Crotch);
    let (arm_l, arm_r) = (
        skin.landmark(LandmarkKey::UnderarmL),
        skin.landmark(LandmarkKey::UnderarmR),
    );
    let (bust_l, bust_r) = (
        skin.landmark(LandmarkKey::BustApexL),
        skin.landmark(LandmarkKey::BustApexR),
    );
    let back = skin.pos.iter().map(|p| p.z).fold(f32::INFINITY, f32::min);
    vec![
        Zone {
            name: "between the legs",
            min: Vec3::new(-70.0, crotch.y - 300.0, crotch.z - 110.0),
            max: Vec3::new(70.0, crotch.y + 15.0, crotch.z + 110.0),
        },
        Zone {
            name: "cleft of the buttocks",
            min: Vec3::new(-45.0, crotch.y, back - 10.0),
            max: Vec3::new(45.0, crotch.y + 170.0, crotch.z - 20.0),
        },
        Zone {
            name: "armpit, left",
            min: arm_l - Vec3::splat(70.0),
            max: arm_l + Vec3::splat(70.0),
        },
        Zone {
            name: "armpit, right",
            min: arm_r - Vec3::splat(70.0),
            max: arm_r + Vec3::splat(70.0),
        },
        Zone {
            name: "under the breasts",
            min: Vec3::new(bust_r.x - 70.0, bust_l.y - 110.0, bust_l.z - 110.0),
            max: Vec3::new(bust_l.x + 70.0, bust_l.y - 15.0, bust_l.z + 20.0),
        },
        Zone {
            name: "between the breasts",
            min: Vec3::new(-40.0, bust_l.y - 60.0, bust_l.z - 90.0),
            max: Vec3::new(40.0, bust_l.y + 60.0, bust_l.z + 20.0),
        },
    ]
}

/// Nodes of the band in a box: `most` of them at most, evenly taken.
fn band_nodes(grid: &SdfGrid, min: Vec3, max: Vec3, most: usize) -> Vec<(u32, u32, u32)> {
    let [nx, ny, nz] = grid.dims();
    let mut nodes = Vec::new();
    for k in 0..nz {
        for j in 0..ny {
            for i in 0..nx {
                let p = grid.node_position(i, j, k);
                if p.cmpge(min).all() && p.cmple(max).all() && grid.node(i, j, k).abs() < BAND_MM {
                    nodes.push((i, j, k));
                }
            }
        }
    }
    let stride = nodes.len().div_ceil(most).max(1);
    nodes.into_iter().step_by(stride).collect()
}

/// Nodes against the judges: the distance from the BVH and the side of the winding number.
/// Returns how many were looked at, the worst distance, and how many the normal at the
/// nearest point would have put on the wrong side.
fn check_nodes(
    what: &str,
    grid: &SdfGrid,
    skin: &Skin,
    nodes: &[(u32, u32, u32)],
) -> (usize, f32, usize) {
    let (mut worst, mut by_normal) = (0.0_f32, 0);
    for &(i, j, k) in nodes {
        let p = grid.node_position(i, j, k);
        let v = grid.node(i, j, k);
        let (d, _, inside_by_normal) = skin.nearest(p);
        worst = worst.max((v.abs() - d.min(BAND_MM)).abs());
        assert!(
            (v.abs() - d.min(BAND_MM)).abs() <= NODE_MM,
            "{what}: node at {p} holds {v}, the skin is at {d}"
        );
        if d > NODE_MM {
            let inside = skin.inside(p);
            assert_eq!(v < 0.0, inside, "{what}: node at {p} holds {v}");
            by_normal += usize::from(inside_by_normal != inside);
        }
    }
    (nodes.len(), worst, by_normal)
}

/// The field between the nodes against the judges.
#[derive(Default)]
struct Between {
    /// Field less signed distance, of the points on what a garment covers.
    errors: Vec<f32>,
    /// The same of the points on the head, the hands and the feet.
    errors_elsewhere: Vec<f32>,
    /// The extremes of the error where a cloth rests (outside, within 4 mm).
    rest: (f32, f32),
    /// The deepest point inside that the field puts outside, the farthest outside that it
    /// puts inside: on what a garment covers.
    wrong_side: (f32, f32),
}

impl Between {
    /// Looks at `p` if it is within the trusted band of the skin.
    fn add(&mut self, grid: &SdfGrid, skin: &Skin, p: Vec3) {
        let (d, wearable, _) = skin.nearest(p);
        if d > TRUSTED_MM {
            return;
        }
        let inside = skin.inside(p);
        let signed = if inside { -d } else { d };
        let (value, slope) = grid.sample_slope(p);
        assert!(value.is_finite() && slope.is_finite());
        let error = value - signed;
        if !wearable {
            self.errors_elsewhere.push(error);
            return;
        }
        self.errors.push(error);
        if (0.0..4.0).contains(&signed) {
            self.rest = (self.rest.0.min(error), self.rest.1.max(error));
        }
        if inside && value > 0.0 {
            self.wrong_side.0 = self.wrong_side.0.max(d);
        }
        if !inside && value < 0.0 {
            self.wrong_side.1 = self.wrong_side.1.max(d);
        }
    }

    fn len(&self) -> usize {
        self.errors.len() + self.errors_elsewhere.len()
    }

    fn over(&self, tolerance: f32) -> usize {
        self.errors.iter().filter(|e| e.abs() > tolerance).count()
    }

    fn worst(errors: &[f32]) -> f32 {
        errors.iter().fold(0.0, |w, e| w.max(e.abs()))
    }

    /// The bounds that hold at every point of what a garment covers.
    fn check(&self, what: &str) {
        let worst = Self::worst(&self.errors);
        assert!(worst <= CREASE_MM, "{what}: {worst}");
        assert!(
            -REST_UNDER_MM <= self.rest.0 && self.rest.1 <= REST_OVER_MM,
            "{what}: where a cloth rests {:?}",
            self.rest
        );
        assert!(
            self.wrong_side.0 <= SIDE_IN_MM && self.wrong_side.1 <= SIDE_OUT_MM,
            "{what}: the wrong side {:?}",
            self.wrong_side
        );
    }
}

/// Points spread on the skin by area, each moved off its face along the normal by up to
/// the trusted band either way.
fn points_round_the_skin(skin: &Skin, seed: u64, count: usize) -> Vec<Vec3> {
    let tris = BODY.topology.triangles();
    let mut upto = Vec::with_capacity(tris.len());
    let mut total = 0.0_f64;
    for tri in tris {
        let [a, b, c] = tri.map(|v| skin.pos[v as usize].as_dvec3());
        total += 0.5 * (b - a).cross(c - a).length();
        upto.push(total);
    }
    let mut rng = Rng(seed);
    (0..count)
        .map(|_| {
            let at = rng.unit() * total;
            let face = upto.partition_point(|&area| area < at).min(tris.len() - 1);
            let [a, b, c] = tris[face].map(|v| skin.pos[v as usize]);
            let (mut u, mut v) = (rng.unit() as f32, rng.unit() as f32);
            if u + v > 1.0 {
                (u, v) = (1.0 - u, 1.0 - v);
            }
            let normal = (b - a).cross(c - a).normalize_or_zero();
            let off = rng.between(f64::from(-TRUSTED_MM), f64::from(TRUSTED_MM)) as f32;
            Vec3::from(a + (b - a) * u + (c - a) * v + normal * off)
        })
        .collect()
}

// ---------------------------------------------------------------------------
// The sizes
// ---------------------------------------------------------------------------

/// A size, all of it: the grid, ten thousand points between the nodes (the criterion of
/// the plan), nodes anywhere, and the places where the skin touches itself.
fn check_size(size: u32) -> String {
    let skin = Skin::new(size_body(size));
    let (grid, stats) = build(&skin.pos);
    let what = format!("size {size}");
    check_grid(&what, &grid, &stats, MAX_BODY_NODES, &mut Vec::new());
    let (across, _) = across_the_middle(&skin.pos);
    assert!(across.is_empty(), "{what}: the skin goes through itself");
    assert_eq!(stats.overlap_nodes, 0, "{what}");

    // Ten thousand points within the trusted band of the skin.
    let mut between = Between::default();
    let mut seed = u64::from(size);
    while between.len() < 10_000 {
        for p in points_round_the_skin(&skin, seed, 10_000 - between.len()) {
            between.add(&grid, &skin, p);
        }
        seed += 1000;
    }
    between.check(&what);
    let share = between.over(PLAN_MM) as f64 / between.errors.len() as f64;
    assert!(
        share <= OVER_PLAN_SHARE,
        "{what}: {share} of the points past the plan"
    );

    // Nodes of the band anywhere on the body.
    let [nx, ny, nz] = grid.dims();
    let everywhere = band_nodes(
        &grid,
        grid.origin(),
        grid.node_position(nx - 1, ny - 1, nz - 1),
        2_000,
    );
    let (count, worst_node, mut by_normal) = check_nodes(&what, &grid, &skin, &everywhere);
    assert!(count >= 1_900, "{what}: {count} nodes");

    // The places where the skin touches itself: nodes, and points anywhere in the box.
    let mut report = String::new();
    for zone in zones(&skin) {
        let what = format!("{what}, {}", zone.name);
        let nodes = band_nodes(&grid, zone.min, zone.max, 500);
        let (count, _, wrong) = check_nodes(&what, &grid, &skin, &nodes);
        assert!(count >= 300, "{what}: {count} nodes");
        by_normal += wrong;
        let mut rng = Rng(u64::from(size) * 31 + zone.name.len() as u64);
        let mut here = Between::default();
        for _ in 0..200_000 {
            if here.errors.len() >= 500 {
                break;
            }
            let t = Vec3::new(rng.unit() as f32, rng.unit() as f32, rng.unit() as f32);
            here.add(&grid, &skin, zone.min + (zone.max - zone.min) * t);
        }
        assert!(
            here.errors.len() >= 500,
            "{what}: {} points",
            here.errors.len()
        );
        // The share of the plan is of the whole body: here only the bounds.
        here.check(&what);
        write!(
            report,
            "\n    {:22} {count:3} nodes right; between them: worst {:.2}, {} of {} past \
             {PLAN_MM}, where a cloth rests {:+.2} to {:+.2}, wrong side up to {:.2} inside \
             and {:.2} outside",
            zone.name,
            Between::worst(&here.errors),
            here.over(PLAN_MM),
            here.errors.len(),
            here.rest.0,
            here.rest.1,
            here.wrong_side.0,
            here.wrong_side.1,
        )
        .expect("a string takes anything");
    }
    format!(
        "size {size}: {:?} = {} nodes, {:.2} MB, {} in the band, {} units\n    nodes: worst \
         {worst_node:.4} mm; the normal at the nearest point is wrong at {by_normal}\n    \
         between the nodes, {} points on what a garment covers: {} past {PLAN_MM} mm \
         ({:.2}%), worst {:.2}; where a cloth rests {:+.2} to {:+.2}; wrong side up to {:.2} \
         inside and {:.2} outside; head, hands and feet ({} points): worst {:.2}{report}",
        grid.dims(),
        grid.len(),
        grid.bytes().len() as f64 / 1e6,
        stats.band_nodes,
        stats.units,
        between.errors.len(),
        between.over(PLAN_MM),
        100.0 * share,
        Between::worst(&between.errors),
        between.rest.0,
        between.rest.1,
        between.wrong_side.0,
        between.wrong_side.1,
        between.errors_elsewhere.len(),
        Between::worst(&between.errors_elsewhere),
    )
}

#[test]
fn the_field_of_the_nine_sizes() {
    let reports: Vec<String> = std::thread::scope(|scope| {
        let threads: Vec<_> = SIZES
            .into_iter()
            .map(|size| scope.spawn(move || check_size(size)))
            .collect();
        threads
            .into_iter()
            .map(|t| t.join().expect("a size"))
            .collect()
    });
    for report in reports {
        println!("{report}");
    }
}

/// The ends of the sliders: the grid is sound and the nodes are right where the skin
/// touches itself. One of them goes through itself (underbust 640: two vertices across the
/// plane of symmetry by 0.13 mm, 206 nodes in an overlap, and the normal at the nearest
/// point on the wrong side at 43 of the nodes looked at).
#[test]
fn the_field_at_the_ends_of_the_sliders() {
    let bodies = slider_ends();
    let reports: Vec<String> = std::thread::scope(|scope| {
        let threads: Vec<_> = bodies
            .into_iter()
            .map(|(name, pos)| {
                scope.spawn(move || {
                    let skin = Skin::new(pos);
                    let (grid, stats) = build(&skin.pos);
                    check_grid(&name, &grid, &stats, MAX_BODY_NODES, &mut Vec::new());
                    let (across, deepest) = across_the_middle(&skin.pos);
                    let mut by_normal = 0;
                    for zone in zones(&skin) {
                        let nodes = band_nodes(&grid, zone.min, zone.max, 150);
                        by_normal += check_nodes(&name, &grid, &skin, &nodes).2;
                    }
                    format!(
                        "{name}: {} nodes, {} of them where parts overlap, {} vertices across \
                         the middle ({deepest:.2} mm), the normal wrong at {by_normal} nodes",
                        grid.len(),
                        stats.overlap_nodes,
                        across.len()
                    )
                })
            })
            .collect();
        threads
            .into_iter()
            .map(|t| t.join().expect("a body"))
            .collect()
    });
    for report in &reports {
        println!("{report}");
    }
    assert_eq!(reports.len(), 16);
}

// ---------------------------------------------------------------------------
// Random bodies
// ---------------------------------------------------------------------------

/// What the random bodies told.
#[derive(Default)]
struct Told {
    bodies: usize,
    /// Bodies whose skin goes through itself at the plane of symmetry, the most vertices
    /// across in one and the farthest, mm.
    crossed: usize,
    most_across: usize,
    deepest: f32,
    /// Bodies with nodes in an overlap, and the most nodes.
    overlapping: usize,
    most_overlap: u32,
    /// Nodes next to a crossing checked against the winding number, and how many of them
    /// the normal at the nearest point puts on the wrong side.
    nodes: usize,
    by_normal: usize,
    most_nodes: usize,
    most_units: u32,
    longest_unit: u32,
}

impl Told {
    fn merge(&mut self, other: &Told) {
        self.bodies += other.bodies;
        self.crossed += other.crossed;
        self.most_across = self.most_across.max(other.most_across);
        self.deepest = self.deepest.max(other.deepest);
        self.overlapping += other.overlapping;
        self.most_overlap = self.most_overlap.max(other.most_overlap);
        self.nodes += other.nodes;
        self.by_normal += other.by_normal;
        self.most_nodes = self.most_nodes.max(other.most_nodes);
        self.most_units = self.most_units.max(other.most_units);
        self.longest_unit = self.longest_unit.max(other.longest_unit);
    }
}

/// A random body: the grid is sound, and where the skin goes through itself the nodes
/// round the place are on the side the winding number says.
fn check_random(seed: u64, builder: &mut SdfBuilder, values: &mut Vec<f32>, told: &mut Told) {
    let pos = morphed(&random_weights(seed));
    let tris = BODY.topology.triangles();
    builder.start(&pos, tris);
    while !builder.advance(&pos, tris, 64) {}
    let stats = *builder.stats();
    let grid = builder.grid().expect("ready");
    let what = format!("body {seed}");
    check_grid(&what, grid, &stats, MAX_RANDOM_NODES, values);
    told.bodies += 1;
    told.most_nodes = told.most_nodes.max(grid.len());
    told.most_units = told.most_units.max(stats.units);
    told.longest_unit = told.longest_unit.max(stats.longest_unit);
    told.overlapping += usize::from(stats.overlap_nodes > 0);
    told.most_overlap = told.most_overlap.max(stats.overlap_nodes);
    let (across, deepest) = across_the_middle(&pos);
    if across.is_empty() {
        return;
    }
    told.crossed += 1;
    told.most_across = told.most_across.max(across.len());
    told.deepest = told.deepest.max(deepest);
    // The nodes within 30 mm of the vertices across, the far ones too: in front of faces
    // turned over the normal is wrong 40 mm away.
    let skin = Skin::new(pos);
    let (mut min, mut max) = (Vec3::INFINITY, Vec3::NEG_INFINITY);
    for &v in &across {
        min = min.min(Vec3::from(skin.pos[v]));
        max = max.max(Vec3::from(skin.pos[v]));
    }
    let (min, max) = (min - Vec3::splat(30.0), max + Vec3::splat(30.0));
    let [nx, ny, nz] = grid.dims();
    let mut nodes = Vec::new();
    for k in 0..nz {
        for j in 0..ny {
            for i in 0..nx {
                let p = grid.node_position(i, j, k);
                if p.cmpge(min).all() && p.cmple(max).all() {
                    nodes.push((i, j, k));
                }
            }
        }
    }
    let stride = nodes.len().div_ceil(400).max(1);
    for &(i, j, k) in nodes.iter().step_by(stride) {
        let p = grid.node_position(i, j, k);
        let v = grid.node(i, j, k);
        let (d, _, inside_by_normal) = skin.nearest(p);
        assert!(
            (v.abs() - d.min(BAND_MM)).abs() <= NODE_MM,
            "{what}: node at {p} holds {v}, the skin is at {d}"
        );
        if d > NODE_MM {
            let inside = skin.inside(p);
            assert_eq!(v < 0.0, inside, "{what}: node at {p} holds {v}");
            told.nodes += 1;
            told.by_normal += usize::from(inside_by_normal != inside);
        }
    }
}

fn random_bodies(seeds: &[u64]) -> Told {
    let threads = std::thread::available_parallelism().map_or(4, usize::from);
    let mut all = Told::default();
    std::thread::scope(|scope| {
        let handles: Vec<_> = seeds
            .chunks(seeds.len().div_ceil(threads))
            .map(|chunk| {
                scope.spawn(move || {
                    let mut told = Told::default();
                    // One builder for all the bodies of the thread: buffers used again.
                    let (mut builder, mut values) = (SdfBuilder::new(), Vec::new());
                    for &seed in chunk {
                        check_random(seed, &mut builder, &mut values, &mut told);
                    }
                    told
                })
            })
            .collect();
        for handle in handles {
            all.merge(&handle.join().expect("the bodies of a thread"));
        }
    });
    all
}

/// Random bodies of `mou-mesh/tests/body_form.rs` whose skin is not the border of a solid:
/// the breasts pressed through each other across the plane of symmetry (the pseudo-normal
/// said "29 mm inside" 39 mm in front of the skin), the fold of the armpit shut flat, and
/// three with narrow shoulders on a large body.
const KEPT_BODIES: [u64; 5] = [
    7_338_713_893_707_164_314,
    14_618_154_987_885_078_747,
    16_037_205_346_909_024_841,
    16_458_462_116_354_672_221,
    13_017_431_084_230_431_849,
];

#[test]
fn a_thousand_random_bodies() {
    let mut seeds: Vec<u64> = (0..1000).collect();
    seeds.extend(KEPT_BODIES);
    let told = random_bodies(&seeds);
    println!(
        "{} bodies: up to {} nodes ({:.2} MB) and {} units, the longest of {} steps; {} with \
         the skin through itself at the middle (up to {} vertices, {:.2} mm), {} with nodes \
         in an overlap (up to {}); {} nodes next to a crossing on the right side, {} of them \
         on the wrong one by the normal",
        told.bodies,
        told.most_nodes,
        2.0 * told.most_nodes as f64 / 1e6,
        told.most_units,
        told.longest_unit,
        told.crossed,
        told.most_across,
        told.deepest,
        told.overlapping,
        told.most_overlap,
        told.nodes,
        told.by_normal,
    );
    assert_eq!(told.bodies, 1005);
    // Measured: 25 bodies through themselves at the middle (up to 10 vertices, 6.37 mm),
    // 132 with nodes in an overlap; of 8777 nodes next to a crossing, all on the side of
    // the winding number, the normal at the nearest point puts 796 on the wrong one.
    assert!(told.crossed >= 20 && told.nodes >= 5000);
    assert!(
        told.by_normal > 0,
        "the bodies that need the winding number"
    );
}

/// The first of the kept bodies: round the breasts pressed through each other, and out to
/// 60 mm in front of them, every node is on the side the winding number says. (The
/// pseudo-normal by angles of `body_form.rs` said inside there; the normal by areas the
/// probes use is right on this body and wrong on others: `a_thousand_random_bodies`.)
#[test]
fn in_front_of_a_skin_that_goes_through_itself() {
    let skin = Skin::new(morphed(&random_weights(KEPT_BODIES[0])));
    let (across, deepest) = across_the_middle(&skin.pos);
    assert!(!across.is_empty(), "the body goes through itself");
    let (grid, stats) = build(&skin.pos);
    check_grid(
        "kept body",
        &grid,
        &stats,
        MAX_RANDOM_NODES,
        &mut Vec::new(),
    );
    let middle = across
        .iter()
        .fold(Vec3::ZERO, |sum, &v| sum + Vec3::from(skin.pos[v]))
        / across.len() as f32;
    let (min, max) = (
        middle - Vec3::new(40.0, 40.0, 30.0),
        middle + Vec3::new(40.0, 40.0, 60.0),
    );
    let [nx, ny, nz] = grid.dims();
    let (mut checked, mut by_normal, mut far) = (0, 0, 0.0_f32);
    for k in 0..nz {
        for j in 0..ny {
            for i in 0..nx {
                let p = grid.node_position(i, j, k);
                if !(p.cmpge(min).all() && p.cmple(max).all()) {
                    continue;
                }
                let (d, _, inside_by_normal) = skin.nearest(p);
                if d <= NODE_MM {
                    continue;
                }
                let inside = skin.inside(p);
                assert_eq!(grid.node(i, j, k) < 0.0, inside, "node at {p}");
                checked += 1;
                if inside_by_normal != inside {
                    by_normal += 1;
                    far = far.max(d);
                }
            }
        }
    }
    println!(
        "{} vertices across the middle by up to {deepest:.2} mm, {} nodes in an overlap; \
         {checked} nodes round the place on the right side; the normal at the nearest point \
         is wrong at {by_normal}, up to {far:.1} mm from the skin",
        across.len(),
        stats.overlap_nodes
    );
    assert!(checked > 1000);
}

// ---------------------------------------------------------------------------
// The surface of the scene
// ---------------------------------------------------------------------------

/// `BodyScene::bvh` is the tree of the working surface (the ease, or the form, or the
/// skin), not of the skin: with the form of a new document it answers for the form, which
/// bridges the hollow between the breasts. The field is built from
/// `BodyScene::skin_positions` and the triangles of the topology, and needs no tree.
#[test]
fn the_tree_of_the_scene_is_not_of_the_skin() {
    let mut engine = Engine::new();
    engine.submit(Command::ApplySize {
        size: 44,
        gesture: GestureId(1),
    });
    engine.process();
    let body = &engine.scene().body;
    // The bodies of this file are those of the engine, to the bit.
    let skin = size_body(44);
    assert!(
        body.skin_positions()
            .iter()
            .zip(&skin)
            .all(|(a, b)| a.to_array().map(f32::to_bits) == b.to_array().map(f32::to_bits)),
        "the skin of the engine at size 44"
    );
    assert_eq!(body.topology().triangles(), BODY.topology.triangles());

    // A new document has the form on: the tree is of the form.
    assert!(body.on_form() && !body.on_ease());
    assert!(!std::ptr::eq(body.positions(), body.skin_positions()));
    let judge = Skin::new(skin);
    let bust = judge.landmark(LandmarkKey::BustApexL);
    let between = Vec3A::new(0.0, bust.y, bust.z - 10.0);
    let from = |bvh: &Bvh, pos: &[Vec3A]| {
        bvh.closest_point(&BODY.topology, pos, between, f32::INFINITY, |_| true)
            .expect("a body")
            .dist
    };
    let (to_tree, to_skin) = (
        from(body.bvh(), body.positions()),
        from(&judge.bvh, &judge.pos),
    );
    println!(
        "between the breasts: {to_tree:.1} mm from the tree of the scene, {to_skin:.1} mm \
         from the skin"
    );
    assert!((to_tree - to_skin).abs() > 5.0);
    // The field is of the skin: there it says what the tree of the skin says.
    let grid = SdfGrid::build(body.skin_positions(), body.topology().triangles());
    let (value, _) = Collider::sample(&grid, Vec3::from(between));
    assert!((value.abs() - to_skin).abs() < CREASE_MM);

    // With the ease on, the tree is of the ease; with form and ease off, of the skin.
    engine.submit(Command::Edit {
        edit: Edit::SetEase { mm: 20.0 },
        gesture: Some(GestureId(2)),
    });
    engine.process();
    let body = &engine.scene().body;
    assert!(body.on_ease());
    assert!(!std::ptr::eq(body.positions(), body.skin_positions()));
    for edit in [Edit::SetEase { mm: 0.0 }, Edit::SetForm { amount: 0.0 }] {
        engine.submit(Command::Edit {
            edit,
            gesture: Some(GestureId(3)),
        });
    }
    engine.process();
    let body = &engine.scene().body;
    assert!(!body.on_form() && !body.on_ease());
    assert!(std::ptr::eq(body.positions(), body.skin_positions()));
    let to_tree = from(body.bvh(), body.positions());
    assert!((to_tree - to_skin).abs() < 1e-3);
}

// ---------------------------------------------------------------------------
// Measures
// ---------------------------------------------------------------------------

/// The field of a body on a lattice of its own, to compare.
fn build_on(pos: &[Vec3A], half: [bool; 3]) -> SdfGrid {
    let tris = BODY.topology.triangles();
    let mut builder = SdfBuilder::with_half_steps(half);
    builder.start(pos, tris);
    builder.advance(pos, tris, u32::MAX);
    let mut grid = SdfGrid::new();
    builder.take(&mut grid);
    grid
}

fn degrees(a: Vec3, b: Vec3) -> f32 {
    a.normalize_or_zero()
        .angle_between(b.normalize_or_zero())
        .to_degrees()
}

/// The slope of the field in a narrow hollow, the cleft of the buttocks, at sizes 38 and
/// 54: where a vertex of the centre back seam rests when it collides with the exact
/// distance (2 mm from both walls, on the plane of symmetry), what the exact distance and
/// the field push it along on the two sides of the plane. For the field on the lattice of
/// the product (the plane half way between two planes of nodes) and on one with a plane of
/// nodes on it. A measure: it prints.
#[test]
#[ignore = "a measure: prints the slope of the field in the cleft of the buttocks"]
// One table, column by column.
#[allow(clippy::too_many_lines)]
fn the_slope_in_the_cleft() {
    for size in [38, 54] {
        let skin = Skin::new(size_body(size));
        let astride = build_on(&skin.pos, HALF_STEP);
        let on_plane = build_on(&skin.pos, [false; 3]);
        let crotch = skin.landmark(LandmarkKey::Crotch);
        let towards = |p: Vec3| {
            let hit = skin
                .bvh
                .closest_point(
                    &BODY.topology,
                    &skin.pos,
                    Vec3A::from(p),
                    f32::INFINITY,
                    |_| true,
                )
                .expect("a body");
            (hit.dist, (p - Vec3::from(hit.position)).normalize_or_zero())
        };
        println!(
            "size {size}, crotch at y = {:.0}. Columns: height; depth of the cleft; how far \
             behind its bottom the exact rest point is; the turn of the exact direction \
             across the plane; then for each lattice: the field at the rest point, how far \
             behind it its own rest point is, the length of the slope at x = 0.25 and the \
             least for |x| < 3, its turn across the plane, its angle off the middle of the \
             hollow, and the largest turn over 0.5 mm for |x| < 9 with where",
            crotch.y
        );
        println!(
            "      y  depth  rest  exact turn | astride: field  shift |slope|   min  turn   off  \
             max turn at x | on plane: field  shift |slope|   min  turn   off  max turn at x"
        );
        let mut rows = Vec::new();
        let mut y = crotch.y;
        while y < crotch.y + 180.0 {
            y += 5.0;
            let from_behind = |x: f32| {
                let ray = Ray::new(Vec3A::new(x, y, -600.0), Vec3A::Z);
                skin.bvh
                    .raycast(&BODY.topology, &skin.pos, &ray, 1200.0)
                    .map(|hit| -600.0 + hit.t)
            };
            let Some(bottom) = from_behind(0.0) else {
                continue;
            };
            let crest = (1..=18)
                .filter_map(|n| from_behind(5.0 * n as f32))
                .fold(bottom, f32::min);
            // The exact rest point: on the plane, the first point behind the bottom that is
            // 2 mm from the skin.
            let rest_of = |distance: &dyn Fn(Vec3) -> f32| {
                (0..400)
                    .map(|n| 0.1 * n as f32)
                    .find(|&t| distance(Vec3::new(0.0, y, bottom - t)) >= 2.0)
            };
            let Some(rest) = rest_of(&|p| towards(p).0) else {
                continue;
            };
            let p = Vec3::new(0.0, y, bottom - rest);
            let (left, right) = (towards(p - Vec3::X * 0.25).1, towards(p + Vec3::X * 0.25).1);
            let exact_turn = degrees(left, right);
            // A hollow: the walls push more than 30 degrees apart.
            if exact_turn < 30.0 {
                continue;
            }
            let middle = (left + right).normalize_or_zero();
            let mut line = format!(
                "{y:7.0} {:6.1} {rest:5.1}  {exact_turn:10.1}",
                bottom - crest
            );
            let mut row = vec![exact_turn];
            for grid in [&astride, &on_plane] {
                let (value, _) = grid.sample_slope(p);
                let shift = rest_of(&|q| grid.sample_slope(q).0).map_or(f32::NAN, |t| t - rest);
                let (l, r) = (
                    grid.sample_slope(p - Vec3::X * 0.25).1,
                    grid.sample_slope(p + Vec3::X * 0.25).1,
                );
                let turn = degrees(l, r);
                let off = degrees(r, middle);
                let mut least = f32::INFINITY;
                let (mut most, mut at) = (0.0_f32, 0.0_f32);
                let mut before = grid.sample_slope(p - Vec3::X * 9.0).1;
                for n in -17..=18 {
                    let x = 0.5 * n as f32;
                    let slope = grid.sample_slope(p + Vec3::X * x).1;
                    if x.abs() < 3.0 {
                        least = least.min(slope.length());
                    }
                    let step = degrees(before, slope);
                    if step > most {
                        (most, at) = (step, x - 0.25);
                    }
                    before = slope;
                }
                write!(
                    line,
                    " | {value:14.2} {shift:6.1} {:7.2} {least:5.2} {turn:5.1} {off:5.1} \
                     {most:6.1} {at:+5.2}",
                    r.length()
                )
                .expect("a string takes anything");
                row.extend([value, shift, r.length(), least, turn, off, most]);
            }
            println!("{line}");
            rows.push(row);
        }
        // The middle and the extremes of each column.
        let column = |c: usize| {
            let mut values: Vec<f32> = rows.iter().map(|r| r[c]).collect();
            values.sort_by(f32::total_cmp);
            (
                values[0],
                values[values.len() / 2],
                values[values.len() - 1],
            )
        };
        println!(
            "  {} heights with a hollow. Least, middle, greatest:",
            rows.len()
        );
        for (name, c) in [
            ("exact: turn across the plane, degrees", 0),
            ("astride: field at the exact rest point, mm", 1),
            ("astride: its rest point behind the exact one, mm", 2),
            ("astride: length of the slope at x = 0.25", 3),
            ("astride: least length for |x| < 3", 4),
            ("astride: turn across the plane, degrees", 5),
            ("astride: off the middle of the hollow, degrees", 6),
            ("astride: largest turn over 0.5 mm, degrees", 7),
            ("on plane: field at the exact rest point, mm", 8),
            ("on plane: its rest point behind the exact one, mm", 9),
            ("on plane: length of the slope at x = 0.25", 10),
            ("on plane: least length for |x| < 3", 11),
            ("on plane: turn across the plane, degrees", 12),
            ("on plane: off the middle of the hollow, degrees", 13),
            ("on plane: largest turn over 0.5 mm, degrees", 14),
        ] {
            let (least, middle, most) = column(c);
            println!("    {name:52} {least:7.2} {middle:7.2} {most:7.2}");
        }
    }
}

/// The thousand bodies one at a time, by the clock: the units of each build, the slices of
/// 6 ms the scene will cut it in, and the whole. A measure: run it alone, in release.
///
/// Each unit is timed in three builds of the same body and its time is the least of the
/// three (the builds are the same work, unit for unit; what another process takes from one
/// it does not take from all). The slices are those the rule of
/// `SdfBuilder::advance_within` cuts with those times. What the clock saw in the first
/// build, slices and all, is printed beside it and holds nothing: on a machine that is
/// compiling, a unit of a quarter of a millisecond has been seen to take a hundred.
#[test]
#[ignore = "a measure: prints the slices of a thousand bodies, minutes"]
fn a_thousand_bodies_in_slices() {
    const SLICE_MS: f64 = 6.0;
    let tris = BODY.topology.triangles();
    let started = Instant::now();
    let now = || started.elapsed().as_secs_f64() * 1e3;
    let mut builder = SdfBuilder::new();
    let mut units: Vec<f64> = Vec::new();
    // As the clock saw them, in a build by slices.
    let (mut seen_slice, mut seen_over, mut seen_slices) = (0.0_f64, 0, 0);
    // With the least of three for each unit.
    let (mut worst_unit, mut worst_start, mut worst_total, mut sum) =
        (0.0_f64, 0.0_f64, 0.0_f64, 0.0_f64);
    let (mut worst_slice, mut over, mut slices) = (0.0_f64, 0, 0);
    for seed in 0..1000 {
        let pos = morphed(&random_weights(seed));
        builder.start(&pos, tris);
        loop {
            let before = now();
            let done = builder.advance_within(&pos, tris, SLICE_MS, now);
            let slice = now() - before;
            seen_slice = seen_slice.max(slice);
            seen_over += usize::from(slice > SLICE_MS);
            seen_slices += 1;
            if done {
                break;
            }
        }
        units.clear();
        let mut start = f64::INFINITY;
        for pass in 0..3 {
            let before = now();
            builder.start(&pos, tris);
            start = start.min(now() - before);
            let mut unit = 0;
            loop {
                let before = now();
                let done = builder.advance(&pos, tris, 1);
                let took = now() - before;
                if pass == 0 {
                    units.push(took);
                } else {
                    units[unit] = units[unit].min(took);
                }
                unit += 1;
                if done {
                    break;
                }
            }
            assert_eq!(unit, units.len(), "the same units at every build");
        }
        let total = start + units.iter().sum::<f64>();
        sum += total;
        worst_total = worst_total.max(total);
        worst_start = worst_start.max(start);
        // The slices of the rule: a unit more while it fits twice over, as long as the
        // last took.
        let mut slice = 0.0_f64;
        for (index, &unit) in units.iter().enumerate() {
            worst_unit = worst_unit.max(unit);
            slice += unit;
            if slice + 2.0 * unit > SLICE_MS || index + 1 == units.len() {
                worst_slice = worst_slice.max(slice);
                over += usize::from(slice > SLICE_MS);
                slices += 1;
                slice = 0.0;
            }
        }
    }
    println!(
        "1000 bodies, each unit the least of three builds: a build {:.1} ms on average and \
         {worst_total:.1} at most, the start {worst_start:.2} ms at most, the longest unit \
         {worst_unit:.3} ms; {slices} slices, the longest {worst_slice:.2} ms, {over} over \
         {SLICE_MS}. As the clock saw one build of each: {seen_slices} slices, the longest \
         {seen_slice:.2} ms, {seen_over} over {SLICE_MS}",
        sum / 1000.0
    );
    assert_eq!(over, 0, "slices over {SLICE_MS} ms");
}
