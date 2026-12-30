//! Tests of the tailoring form (task M2-F01, decisions D42 and D43 of
//! `docs/plans/M2-forma.md`), numbered as in the plan:
//!
//! 1. never inside the skin;
//! 2. a convex body is its own form, and so is the body where it is convex;
//! 3. symmetric;
//! 4. continuous in the measurements;
//! 5. the skin, to the bit, outside the trunk and with `amount == 0`; the
//!    displacement grows with `amount`;
//! 6. closed: the form of the form is the form, as far as the size of the
//!    faces lets it be;
//! 7. the tape: bust, waist and hip lines are as long on the form as the
//!    measurements are;
//! 8. the waist stays: the template does not fill it;
//! 9. no folds: a lobe that hangs below its own fold is unfolded, and the
//!    bodies of the sizes and of the ends of the sliders are not folded.
//!
//! Then what holds for the function as such: the same bytes at every call,
//! no panic on a body that is not one, the errors of the stencil.

#![cfg(feature = "body")]
// Exact comparisons are the point; a, b, c, p, q, v, y are the usual names.
#![allow(clippy::float_cmp, clippy::many_single_char_names)]

use std::collections::HashMap;
use std::sync::LazyLock;

use glam::{DVec2, Vec3A};
use mou_math::orient2d;
use mou_mesh::body::zones::FaceZone;
use mou_mesh::body::{
    BodyAsset, FORM_BRIDGE_RADIUS_MM, FORM_CROTCH_CLEARANCE_MM, FORM_FADE_MM, FORM_RING_STEP_MM,
    Fitter, FormError, FormSpan, FormStats, FormStencil, FormWorkspace, LandmarkKey, MeasureKey,
    MorphWeights, RefLineKey, SIZES_IT, TargetAxis, WEIGHT_LIMITS, apply_form,
    apply_form_with_radius, apply_morph,
};
use mou_mesh::{Bvh, FaceId, Location, SurfacePoint, Topology, VertexId};
use proptest::prelude::*;

/// The asset under version control.
const ASSET: &[u8] = include_bytes!("../../../assets/body/female-v1.moubody");

static BODY: LazyLock<BodyAsset> =
    LazyLock::new(|| BodyAsset::decode(ASSET).expect("the versioned asset decodes"));

static STENCIL: LazyLock<FormStencil> =
    LazyLock::new(|| FormStencil::new(&BODY).expect("the body has a form"));

/// The bodies of the nine sizes.
static SIZES: LazyLock<Vec<(u32, Vec<Vec3A>)>> = LazyLock::new(|| {
    let mut fitter = Fitter::new(&BODY);
    let rows = SIZES_IT.iter();
    rows.map(|row| (row.size, fitted(&mut fitter, &row.measurements())))
        .collect()
});

const MEASURES: usize = MeasureKey::COUNT;

// ---------------------------------------------------------------------------
// Tolerances, mm. Each says what was measured.
// ---------------------------------------------------------------------------

/// Property 1: how far inside the skin a point of a face of the form may be.
/// Measured: 0.0002 on the sizes; the bound is that of the plan.
const INSIDE_MM: f32 = 0.05;

/// Property 1: the same on any body inside the limits of the weights. Next to the
/// armhole the form fades towards the arm, and a vertex in the fold of the
/// armpit, moved part of the way to the bridge across the fold, can end
/// inside the wall of the fold: not on the sizes. Measured on 25000 bodies
/// without an undercut and without narrow shoulders: under 0.05 for nine in
/// ten, 1.7 at most; 1.92 at the corners of the limits.
const ANY_BODY_INSIDE_MM: f32 = 2.0;

/// Property 1: a body with `ShoulderDist` under this has narrow shoulders: the fold
/// of the armpit closes as they narrow, down to nothing at the limit of the
/// weight (-2.5, the fit of a shoulder width at the low end of its slider).
const NARROW_SHOULDERS: f32 = -1.0;

/// Property 1: the same on a body with narrow shoulders, where the wall of the fold
/// of the armpit is a few mm from the vertex the form moves, and closer the
/// larger the body (`Weight` and `UnderbustCirc` at their high ends). Two
/// faces a side. Measured at the corners of the limits of the other
/// weights, with `ShoulderDist` at -1, -1.25, -1.5, -2 and -2.5: 1.3, 1.9,
/// 3.4, 4.8 and 5.0; on random bodies 4.2; at the corners of the sliders
/// 7.0 (shoulders 350, underbust 1100, waist 1050, bust 760).
const NARROW_INSIDE_MM: f32 = 8.0;

/// Properties 1 and 9: a body whose skin the form lowers by more than this, mm, has
/// breasts that hang below their own fold: an undercut. (The steepest fold
/// without one, at the end of the underbust slider, is lowered by 0.6 mm.)
const HANGING_MM: f32 = 1.0;

/// Property 1: the same on a body with an undercut. The rings are a step apart, and
/// the lowest part of a lobe that ends between two of them is where the
/// bridge under it starts: the skin gathered under the lobe can be inside
/// it there. Measured on 30000 bodies with an undercut: 0.4 for half of
/// them, 10.8 at most.
const HANGING_INSIDE_MM: f32 = 12.0;

/// Property 2: how far the form may move a vertex of a convex shape.
const CONVEX_SHAPE_MM: f32 = 1e-3;

/// Property 2: how far the hull of the sections may move a vertex of the body that
/// is on the hull of its own level section and is not in a hollow between
/// two sections a step apart.
const CONVEX_BODY_MM: f32 = 0.2;

/// Property 2: a vertex is on the hull of its section when it is this close to it,
/// and not in a hollow when the mean of the two sections beside it is not
/// farther out than it by more than this.
const ON_HULL_MM: f64 = 1e-3;

/// Property 3: how far the form of the mirror image may be from the mirror image of
/// the form.
const MIRROR_MM: f32 = 1e-4;

/// Property 4: the form may move by this many times what the skin moves, plus
/// `CONTINUITY_SLACK_MM`, when a measurement changes by 1 mm.
const CONTINUITY_FACTOR: f32 = 4.0;
const CONTINUITY_SLACK_MM: f32 = 0.1;

/// Property 6: slack on the bound of the form of the form, which is the sagitta of
/// the longest edge of the trunk on a circle of the radius of the template
/// (see the test).
const CLOSED_SLACK_MM: f32 = 0.05;

/// Property 7: how far the level length of a girth line on the form may be from the
/// measurement. Measured: 2.99 (bust, size 54), under 2 for waist and hips.
const TAPE_MM: f64 = 3.0;

/// Property 8: how far the template may move a waist point.
const WAIST_MM: f64 = 1.0;

/// Property 9: area of the faces the form may turn inside out on a body, mm².
/// Measured: 0 on the sizes and at the ends of the sliders but for three.
const FOLDED_MM2: f32 = 100.0;

/// Property 9: the same on a body with an undercut: the lowering gathers the skin
/// under a lobe that hangs by up to about 25 mm; under one that hangs more
/// the faces at the two ends of the fold, where the skin gathered meets the
/// skin that is not, are still turned over. Measured at the ends of the
/// sliders: 6250 (bust 1250 with the other measurements of size 42, a lobe
/// that hangs by 74 mm), 2860 (underbust 640), 92 (waist 1050).
const HANGING_FOLDED_MM2: f32 = 9_000.0;

/// Slider ranges of the document (`docs/DECISIONS.md`, M1-T17), mm, in the
/// order of the measurements.
const SLIDER_RANGES_MM: [(f64, f64); MEASURES] = [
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
/// a whole case (see `body_fit.rs`).
struct Rng(u64);

impl Rng {
    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    #[allow(clippy::cast_precision_loss)]
    fn unit(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 / (1_u64 << 53) as f64
    }

    fn between(&mut self, low: f64, high: f64) -> f64 {
        low + (high - low) * self.unit()
    }

    #[allow(clippy::cast_possible_truncation)]
    fn below(&mut self, n: usize) -> usize {
        (self.next_u64() % n as u64) as usize
    }
}

fn morphed(weights: &MorphWeights) -> Vec<Vec3A> {
    let mut positions = vec![Vec3A::NAN; BODY.neutral.len()];
    apply_morph(&BODY, weights, &mut positions);
    positions
}

fn fitted(fitter: &mut Fitter, target: &[f64; MEASURES]) -> Vec<Vec3A> {
    let mut weights = MorphWeights::zero();
    fitter.fit(target, &mut weights);
    morphed(&weights)
}

/// A body with weights anywhere inside the limits of the fit; about one in
/// four is zero, so that every case has axes on the kink.
fn random_body(rng: &mut Rng) -> Vec<Vec3A> {
    morphed(&random_weights(rng))
}

/// The weights of `random_body`.
fn random_weights(rng: &mut Rng) -> MorphWeights {
    let mut weights = MorphWeights::zero();
    for axis in TargetAxis::ALL {
        if rng.next_u64().is_multiple_of(4) {
            continue;
        }
        let [low, high] = WEIGHT_LIMITS[axis.index()];
        #[allow(clippy::cast_possible_truncation)]
        weights.set(axis, rng.between(f64::from(low), f64::from(high)) as f32);
    }
    weights
}

/// The bodies at the two ends of every slider, the other measurements
/// those of size 42: what the fit gives, reached or not.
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

fn form_with(
    stencil: &FormStencil,
    skin: &[Vec3A],
    amount: f32,
    radius: f64,
) -> (Vec<Vec3A>, FormStats) {
    let mut out = vec![Vec3A::NAN; skin.len()];
    let mut ws = FormWorkspace::default();
    let stats = apply_form_with_radius(stencil, skin, amount, radius, &mut ws, &mut out);
    (out, stats)
}

/// The form of the body `skin`, in full.
fn form_of(skin: &[Vec3A]) -> (Vec<Vec3A>, FormStats) {
    form_with(&STENCIL, skin, 1.0, FORM_BRIDGE_RADIUS_MM)
}

/// Whether the face of the body is trunk or leg: not arm, hand, head or
/// foot.
fn body_trunk(face: FaceId) -> bool {
    BODY.zones[face.index()] == FaceZone::NONE
}

fn largest_move(a: &[Vec3A], b: &[Vec3A]) -> f32 {
    let moves = a.iter().zip(b).map(|(a, b)| a.distance(*b));
    moves.fold(0.0, f32::max)
}

fn same_bits(a: Vec3A, b: Vec3A) -> bool {
    a.to_array().map(f32::to_bits) == b.to_array().map(f32::to_bits)
}

/// The faces of `topo` with a vertex the form may move.
fn moved_faces<'a>(
    topo: &'a Topology,
    stencil: &'a FormStencil,
) -> impl Iterator<Item = [u32; 3]> + 'a {
    let moves = |tri: &&[u32; 3]| tri.iter().any(|&v| stencil.weight(VertexId(v)) > 0.0);
    topo.triangles().iter().filter(moves).copied()
}

/// The angle-weighted pseudo-normal of the mesh at `point` (Bærentzen and
/// Aanæs, "Signed distance computation using the angle weighted
/// pseudonormal", 2005): the normal of the face inside a face, the sum of
/// the normals of its two faces on an edge, the sum of the normals of its
/// faces weighted by their angle at a vertex. A point in space is outside a
/// closed mesh that does not cross itself exactly when it is on the
/// positive side of the pseudo-normal at its closest point; the normal of
/// one face of the edge or the vertex does not say so (a point over the
/// mouth of the navel is behind the plane of the belly next to it).
///
/// Where the mesh crosses itself, or is folded flat on itself, the
/// pseudo-normal says nothing: see `winding_number`.
fn pseudo_normal(topo: &Topology, pos: &[Vec3A], point: SurfacePoint) -> Vec3A {
    let normal = |face: FaceId| {
        let [a, b, c] = topo.face_vertices(face).map(|v| pos[v.index()]);
        (b - a).cross(c - a).normalize_or_zero()
    };
    match point.location(topo) {
        Location::Face(face) => normal(face),
        Location::Edge { edge, .. } => {
            let h = edge.halfedge();
            let other = topo.twin(h).map_or(Vec3A::ZERO, |twin| normal(twin.face()));
            normal(h.face()) + other
        }
        Location::Vertex(v) => {
            let mut sum = Vec3A::ZERO;
            for h in topo.outgoing(v) {
                let (to, from) = (
                    pos[topo.dest(h).index()],
                    pos[topo.origin(topo.prev(h)).index()],
                );
                let (a, b) = (
                    (to - pos[v.index()]).normalize_or_zero(),
                    (from - pos[v.index()]).normalize_or_zero(),
                );
                sum += normal(h.face()) * a.dot(b).clamp(-1.0, 1.0).acos();
            }
            sum
        }
    }
}

/// How many times the mesh winds round `point`: the solid angles its faces
/// subtend at the point, summed, over 4π. The solid angle Ω of a triangle
/// with corners `a`, `b`, `c` seen from the origin is that of Van Oosterom
/// and Strackee, "The solid angle of a plane triangle", 1983:
///
/// ```text
/// tan(Ω/2) = a·(b×c) / (|a||b||c| + (a·b)|c| + (b·c)|a| + (c·a)|b|)
/// ```
///
/// On a closed mesh it is a whole number, 1 inside and 0 outside, and it
/// is so wherever the point is and however the mesh lies: it does not look
/// at the closest face. On a tube open at its ends it is more than a half
/// inside and less outside, away from the mouths.
///
/// It is the judge where the pseudo-normal cannot be one. At the ends of
/// the weights the skin of the body is not always a surface that bounds a
/// solid: where the breasts press on each other a vertex of one side can
/// cross the plane of symmetry (by 0.34 mm, body 7338713893707164314: the
/// two faces on the middle line are turned over, and a point of the bridge
/// 29 mm in front of them was "inside"), and in the armpit of the
/// narrowest shoulders the two walls of the fold lie flat on each other
/// (body 14618154987885078747: two normals that cancel, 5.1 mm).
fn winding_number(topo: &Topology, pos: &[Vec3A], point: Vec3A) -> f64 {
    let mut solid = 0.0_f64;
    for tri in topo.triangles() {
        let [a, b, c] = tri.map(|v| (pos[v as usize] - point).as_dvec3());
        let (la, lb, lc) = (a.length(), b.length(), c.length());
        let above = a.dot(b.cross(c));
        let below = la * lb * lc + a.dot(b) * lc + b.dot(c) * la + c.dot(a) * lb;
        solid += 2.0 * above.atan2(below);
    }
    solid / (4.0 * std::f64::consts::PI)
}

/// A point is inside the mesh when the mesh winds round it more than this.
const INSIDE_WINDING: f64 = 0.5;

/// The deepest a point of a face of `form` is inside the surface `skin`,
/// mm (zero if none is): its distance from the skin, if it is on the inner
/// side of it. Seven points per face: the middle, the middles of the sides
/// and a point next to each corner. `trunk` says which faces of the skin
/// count: the form of a trunk may well be inside an arm that hangs next to
/// it (a dress stand has no arms).
///
/// The inner side is that of the pseudo-normal at the closest point, and
/// then, for a point that would be the deepest, that of the winding number
/// of the whole skin: the first is cheap and wrong only where the skin
/// crosses or touches itself, the second is the definition.
fn deepest_inside(
    topo: &Topology,
    stencil: &FormStencil,
    skin: &[Vec3A],
    form: &[Vec3A],
    trunk: impl Fn(FaceId) -> bool,
) -> f32 {
    const SAMPLES: [[f32; 3]; 7] = [
        [1.0 / 3.0, 1.0 / 3.0, 1.0 / 3.0],
        [0.5, 0.5, 0.0],
        [0.0, 0.5, 0.5],
        [0.5, 0.0, 0.5],
        [0.9, 0.05, 0.05],
        [0.05, 0.9, 0.05],
        [0.05, 0.05, 0.9],
    ];
    let bvh = Bvh::build(topo, skin);
    let mut deepest = 0.0_f32;
    for tri in moved_faces(topo, stencil) {
        let [a, b, c] = tri.map(|v| form[v as usize]);
        for [u, v, w] in SAMPLES {
            let q = a * u + b * v + c * w;
            let hit = bvh
                .closest_point(topo, skin, q, f32::MAX, &trunk)
                .expect("a closest point");
            if hit.dist > deepest
                && (q - hit.position).dot(pseudo_normal(topo, skin, hit.point)) < 0.0
                && winding_number(topo, skin, q) > INSIDE_WINDING
            {
                deepest = hit.dist;
            }
        }
    }
    deepest
}

// ---------------------------------------------------------------------------
// Level sections, computed here from scratch: what the form is checked
// against must not be the lattice of the form.
// ---------------------------------------------------------------------------

fn cross(a: DVec2, b: DVec2) -> f64 {
    a.x * b.y - a.y * b.x
}

/// Convex hull, counter-clockwise (Andrew's monotone chain).
fn hull(points: &[DVec2]) -> Vec<DVec2> {
    let mut sorted: Vec<DVec2> = points.iter().map(|p| *p + DVec2::ZERO).collect();
    sorted.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    sorted.dedup();
    let mut chain: Vec<DVec2> = Vec::new();
    let push = |chain: &mut Vec<DVec2>, floor: usize, p: DVec2| {
        while chain.len() >= floor + 2
            && orient2d(chain[chain.len() - 2], chain[chain.len() - 1], p) <= 0.0
        {
            chain.pop();
        }
        chain.push(p);
    };
    for &p in &sorted {
        push(&mut chain, 0, p);
    }
    let floor = chain.len() - 1;
    for &p in sorted.iter().rev().skip(1) {
        push(&mut chain, floor, p);
    }
    chain.pop();
    chain
}

/// Distance from `p`, inside or on the hull, to its boundary.
fn depth_in(hull: &[DVec2], p: DVec2) -> f64 {
    let sides = hull.iter().zip(hull.iter().cycle().skip(1));
    sides
        .map(|(a, b)| cross(*b - *a, p - *a) / a.distance(*b))
        .fold(f64::INFINITY, f64::min)
}

/// Distance at which the ray from `centre` along `dir` (a unit vector)
/// leaves the hull.
fn reach(hull: &[DVec2], centre: DVec2, dir: DVec2) -> f64 {
    let sides = hull.iter().zip(hull.iter().cycle().skip(1));
    sides
        .filter_map(|(a, b)| {
            let (edge, to_a) = (*b - *a, *a - centre);
            let t = cross(to_a, edge) / cross(dir, edge);
            let s = cross(to_a, dir) / cross(dir, edge);
            (t > 0.0 && (-1e-12..=1.0 + 1e-12).contains(&s)).then_some(t)
        })
        .fold(0.0, f64::max)
}

/// The trunk of the body as the edges of its faces, each once.
static TRUNK_EDGES: LazyLock<Vec<[u32; 2]>> = LazyLock::new(|| {
    let topo = &BODY.topology;
    let trunk = |h: mou_mesh::HalfEdgeId| BODY.zones[h.face().index()] == FaceZone::NONE;
    topo.edges()
        .filter(|edge| {
            let h = edge.halfedge();
            trunk(h) || topo.twin(h).is_some_and(trunk)
        })
        .map(|edge| topo.edge_vertices(edge).map(|v| v.0))
        .collect()
});

/// The level section of the trunk of the body `skin` at the height `y`,
/// from `x = 0`, `z = 0`: where its edges cross the level.
fn section(skin: &[Vec3A], y: f32) -> Vec<DVec2> {
    let mut points = Vec::new();
    for [a, b] in TRUNK_EDGES.iter() {
        let (a, b) = (skin[*a as usize], skin[*b as usize]);
        if (a.y > y) != (b.y > y) {
            let p = a.lerp(b, (y - a.y) / (b.y - a.y));
            points.push(DVec2::new(f64::from(p.x), f64::from(p.z)));
        }
    }
    points
}

// ---------------------------------------------------------------------------
// Shapes: closed surfaces with level rings of vertices, and tubes
// ---------------------------------------------------------------------------

/// A surface made of `levels` rings of `sectors` vertices, vertex `s` of
/// ring `i` at `at(i, s)`, the rings going up and round from `+x` towards
/// `+z`; closed by a vertex below and one above if `poles` gives them,
/// open otherwise. Faces counter-clockwise seen from outside.
fn rings_mesh(
    levels: u32,
    sectors: u32,
    poles: Option<[Vec3A; 2]>,
    at: impl Fn(u32, u32) -> Vec3A,
) -> (Topology, Vec<Vec3A>) {
    let mut positions = Vec::new();
    for i in 0..levels {
        positions.extend((0..sectors).map(|s| at(i, s)));
    }
    let v = |i: u32, s: u32| i * sectors + s % sectors;
    let mut tris = Vec::new();
    for i in 0..levels - 1 {
        for s in 0..sectors {
            // A the lower corner, D above it, B and C one sector on.
            let (a, b, c, d) = (v(i, s), v(i, s + 1), v(i + 1, s + 1), v(i + 1, s));
            tris.push([a, c, b]);
            tris.push([a, d, c]);
        }
    }
    if let Some([below, above]) = poles {
        let (low, high) = (levels * sectors, levels * sectors + 1);
        positions.extend([below, above]);
        for s in 0..sectors {
            tris.push([low, v(0, s), v(0, s + 1)]);
            tris.push([high, v(levels - 1, s + 1), v(levels - 1, s)]);
        }
    }
    let count = u32::try_from(positions.len()).expect("few vertices");
    let topo = Topology::from_triangles(count, &tris).expect("a manifold");
    (topo, positions)
}

/// Direction of sector `s` of `sectors`, level.
#[allow(clippy::cast_precision_loss)]
fn sector(s: u32, sectors: u32) -> (f32, f32) {
    let angle = std::f32::consts::TAU * s as f32 / sectors as f32;
    (angle.cos(), angle.sin())
}

/// A convex closed surface of revolution about a vertical axis through
/// `(shift.x, _, shift.z)`, with the profile `(y, radius)` of `profile`
/// between two poles, flattened by `depth` along `z`.
fn revolved(
    profile: &[(f32, f32)],
    poles: [f32; 2],
    sectors: u32,
    depth: f32,
    shift: Vec3A,
) -> (Topology, Vec<Vec3A>) {
    let levels = u32::try_from(profile.len()).expect("few levels");
    let pole = |y: f32| Vec3A::new(0.0, y, 0.0) + shift;
    rings_mesh(levels, sectors, Some(poles.map(pole)), |i, s| {
        let (y, radius) = profile[i as usize];
        let (cos, sin) = sector(s, sectors);
        Vec3A::new(radius * cos, y, depth * radius * sin) + shift
    })
}

/// The profile of a sphere of radius 1 centred at height 0, without its
/// poles: `levels` levels evenly spaced in latitude.
#[allow(clippy::cast_precision_loss)]
fn sphere_profile(levels: u32) -> Vec<(f32, f32)> {
    (1..=levels)
        .map(|i| {
            let latitude = std::f32::consts::PI * (i as f32 / (levels + 1) as f32 - 0.5);
            (latitude.sin(), latitude.cos())
        })
        .collect()
}

/// The span of the form of a shape that stands between the heights `low`
/// and `high`: rings on whole steps, well inside the shape.
fn span_between(low: f32, high: f32) -> FormSpan {
    let step = FORM_RING_STEP_MM;
    let bottom = ((f64::from(low) + 25.0) / step).ceil() * step;
    let top = ((f64::from(high) - 25.0) / step).floor() * step;
    FormSpan {
        bottom_mm: bottom,
        full_from_mm: bottom + FORM_FADE_MM,
        full_to_mm: top - FORM_FADE_MM,
        top_mm: top,
        tie_mm: None,
    }
}

fn whole(topo: &Topology) -> Vec<bool> {
    vec![true; topo.face_count() as usize]
}

/// The mirror image of every vertex of the body through the plane of
/// symmetry, on the neutral shape.
static MIRROR: LazyLock<Vec<u32>> = LazyLock::new(|| {
    let key = |p: Vec3A| [p.x + 0.0, p.y, p.z].map(f32::to_bits);
    let places: HashMap<[u32; 3], u32> = (0..)
        .zip(&BODY.neutral)
        .map(|(v, p)| (key(*p), v))
        .collect();
    let mirror = |p: &Vec3A| places.get(&key(Vec3A::new(-p.x, p.y, p.z))).copied();
    let pairs: Option<Vec<u32>> = BODY.neutral.iter().map(mirror).collect();
    pairs.expect("the neutral body is its own mirror image, vertex by vertex")
});

fn mirrored(positions: &[Vec3A]) -> Vec<Vec3A> {
    let image = |v: &u32| positions[*v as usize] * Vec3A::new(-1.0, 1.0, 1.0);
    MIRROR.iter().map(image).collect()
}

// ---------------------------------------------------------------------------
// 1. Never inside the skin
// ---------------------------------------------------------------------------

#[test]
fn the_form_of_a_size_is_never_inside_the_skin() {
    for (size, skin) in SIZES.iter() {
        let (form, stats) = form_of(skin);
        let inside = deepest_inside(&BODY.topology, &STENCIL, skin, &form, body_trunk);
        println!("size {size}: {stats:?}, {inside:.4} mm inside at most");
        assert!(inside <= INSIDE_MM, "size {size}: {inside}");
        // The hull alone is not inside either.
        let (form, _) = form_with(&STENCIL, skin, 1.0, 0.0);
        let inside = deepest_inside(&BODY.topology, &STENCIL, skin, &form, body_trunk);
        assert!(inside <= INSIDE_MM, "size {size}, the hull: {inside}");
    }
    // The ends of the sliders, but for the bodies with an undercut.
    for (name, skin) in slider_ends() {
        let (form, _) = form_of(&skin);
        if lowered(&skin, &form) > HANGING_MM {
            continue;
        }
        let inside = deepest_inside(&BODY.topology, &STENCIL, &skin, &form, body_trunk);
        println!("{name}: {inside:.4} mm inside at most");
        assert!(inside <= INSIDE_MM, "{name}: {inside}");
    }
}

/// How far the form lowers a vertex of the body `skin`, mm: more than
/// nothing only under a breast that hangs below its own fold.
fn lowered(skin: &[Vec3A], form: &[Vec3A]) -> f32 {
    let down = skin.iter().zip(form).map(|(skin, form)| skin.y - form.y);
    down.fold(0.0, f32::max)
}

/// How deep the form of the random body `seed` is inside its skin, mm, and
/// how deep it may be: the bound of the kind of body it is.
fn inside_of_random_body(seed: u64) -> (f32, f32) {
    let weights = random_weights(&mut Rng(seed));
    let skin = morphed(&weights);
    let (form, _) = form_of(&skin);
    let inside = deepest_inside(&BODY.topology, &STENCIL, &skin, &form, body_trunk);
    let bound = if lowered(&skin, &form) > HANGING_MM {
        HANGING_INSIDE_MM
    } else if weights.get(TargetAxis::ShoulderDist) < NARROW_SHOULDERS {
        NARROW_INSIDE_MM
    } else {
        ANY_BODY_INSIDE_MM
    };
    (inside, bound)
}

/// Random bodies (the seeds of `random_body`) that the default sample of
/// the property does not draw:
///
/// - the breasts pressed on each other, a vertex 0.34 mm across the plane
///   of symmetry: the pseudo-normal alone said 29.1 mm inside, 39 mm in
///   front of the skin (2026-11-22). An undercut: 0.9 mm;
/// - the fold of the armpit shut flat: the pseudo-normal alone said 5.1 mm
///   inside, outside the skin;
/// - narrow shoulders on a large body (`ShoulderDist` -2.50, -2.40 and
///   -1.97): 2.34, 3.44 and 2.49 mm inside the wall of the fold of the
///   armpit, and it is so.
const INSIDE_CASES: [u64; 5] = [
    7_338_713_893_707_164_314,
    14_618_154_987_885_078_747,
    16_037_205_346_909_024_841,
    16_458_462_116_354_672_221,
    13_017_431_084_230_431_849,
];

#[test]
fn the_form_of_the_kept_bodies_is_not_inside_the_skin() {
    for seed in INSIDE_CASES {
        let (inside, bound) = inside_of_random_body(seed);
        println!("body {seed}: {inside:.4} mm inside at most, of {bound}");
        assert!(inside <= bound, "body {seed}: {inside} of {bound}");
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]

    /// Any body inside the limits of the weights: the bounds are wider
    /// than on the sizes, see `ANY_BODY_INSIDE_MM` and, where a breast
    /// hangs below its fold (one body in three with weights drawn evenly),
    /// `HANGING_INSIDE_MM`, or with narrow shoulders,
    /// `NARROW_INSIDE_MM`.
    #[test]
    fn the_form_is_never_inside_the_skin(seed in any::<u64>()) {
        let (inside, bound) = inside_of_random_body(seed);
        prop_assert!(inside <= bound, "{inside} of {bound}");
        let skin = random_body(&mut Rng(seed));
        let (form, _) = form_of(&skin);
        // No vertex moves towards the axis, and none goes up.
        for &v in STENCIL.vertices() {
            let (p, q) = (skin[v as usize], form[v as usize]);
            prop_assert!(q.x.abs() >= p.x.abs() && q.y <= p.y, "{v}: {p} {q}");
        }
    }
}

// ---------------------------------------------------------------------------
// 2. Equal where convex
// ---------------------------------------------------------------------------

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]

    /// An ellipsoid, and the same stretched and moved, is its own form.
    #[test]
    fn an_ellipsoid_is_its_own_form(
        (width, height, depth) in (90.0..260.0_f32, 250.0..420.0_f32, 0.5..1.2_f32),
        (levels, sectors) in (14..40_u32, 12..64_u32),
        (aside, forward) in (-20.0..20.0_f32, -60.0..60.0_f32),
        (wider, taller, deeper) in (0.7..1.5_f32, 0.8..1.3_f32, 0.7..1.5_f32),
    ) {
        let centre = 1000.0;
        let profile: Vec<(f32, f32)> = sphere_profile(levels)
            .into_iter()
            .map(|(y, r)| (centre + height * y, width * r))
            .collect();
        let shift = Vec3A::new(aside, 0.0, forward);
        let poles = [centre - height, centre + height];
        let (topo, neutral) = revolved(&profile, poles, sectors, depth, shift);
        let span = span_between(profile[0].0, profile[profile.len() - 1].0);
        let stencil = FormStencil::with_span(&topo, &neutral, &whole(&topo), span).expect("a stencil");
        prop_assert!(!stencil.vertices().is_empty());

        let (form, stats) = form_with(&stencil, &neutral, 1.0, FORM_BRIDGE_RADIUS_MM);
        prop_assert!(largest_move(&neutral, &form) <= CONVEX_SHAPE_MM, "{stats:?}");
        prop_assert_eq!(stats.lifted, 0);
        prop_assert_eq!(stats.folded_mm2, 0.0);

        // Another size of the same body: stretched along the three axes
        // (about the plane of symmetry) and moved.
        let scale = Vec3A::new(wider, taller, deeper);
        let skin: Vec<Vec3A> = neutral.iter().map(|p| *p * scale + Vec3A::new(0.0, 31.0, -17.0)).collect();
        let (form, stats) = form_with(&stencil, &skin, 1.0, FORM_BRIDGE_RADIUS_MM);
        prop_assert!(largest_move(&skin, &form) <= CONVEX_SHAPE_MM, "{stats:?}");
    }

    /// A capsule: two half spheres and a cylinder between them.
    #[test]
    fn a_capsule_is_its_own_form(
        (radius, half, depth) in (80.0..200.0_f32, 60.0..250.0_f32, 0.5..1.2_f32),
        (levels, sectors, straight) in (8..20_u32, 12..64_u32, 2..14_u32),
        forward in -50.0..50.0_f32,
    ) {
        let centre = 1000.0;
        let cap = sphere_profile(2 * levels);
        let (below, above) = cap.split_at(levels as usize);
        let mut profile: Vec<(f32, f32)> = below.iter().map(|(y, r)| (centre - half + radius * y, radius * r)).collect();
        #[allow(clippy::cast_precision_loss)]
        profile.extend((0..=straight).map(|i| (centre - half + 2.0 * half * i as f32 / straight as f32, radius)));
        profile.extend(above.iter().map(|(y, r)| (centre + half + radius * y, radius * r)));
        let poles = [centre - half - radius, centre + half + radius];
        let (topo, neutral) = revolved(&profile, poles, sectors, depth, Vec3A::new(0.0, 0.0, forward));
        let span = span_between(profile[0].0, profile[profile.len() - 1].0);
        let stencil = FormStencil::with_span(&topo, &neutral, &whole(&topo), span).expect("a stencil");
        prop_assert!(!stencil.vertices().is_empty());
        let (form, stats) = form_with(&stencil, &neutral, 1.0, FORM_BRIDGE_RADIUS_MM);
        prop_assert!(largest_move(&neutral, &form) <= CONVEX_SHAPE_MM, "{stats:?}");
        prop_assert_eq!(stats.lifted, 0);
    }
}

/// On the body: the hull of the sections leaves alone the vertices that are
/// on the hull of their own level section and not in a hollow between two
/// sections a step apart, one below and one above. The sections are
/// computed here, round the height of the vertex, not on the rings of the
/// form.
#[test]
fn the_form_keeps_the_body_where_it_is_convex() {
    #[allow(clippy::cast_possible_truncation)]
    let step = FORM_RING_STEP_MM as f32;
    for (size, skin) in SIZES.iter() {
        let (form, _) = form_with(&STENCIL, skin, 1.0, 0.0);
        let (mut convex, mut worst) = (0, 0.0_f32);
        for &v in STENCIL.vertices() {
            if STENCIL.weight(VertexId(v)) < 1.0 {
                continue;
            }
            let p = skin[v as usize];
            let at = DVec2::new(f64::from(p.x), f64::from(p.z));
            let mut own = section(skin, p.y);
            own.push(at);
            let own = hull(&own);
            if depth_in(&own, at) > ON_HULL_MM {
                continue;
            }
            #[allow(clippy::cast_precision_loss)]
            let centre = own.iter().sum::<DVec2>() / own.len() as f64;
            let (dir, radius) = ((at - centre).normalize(), at.distance(centre));
            // Every pair of levels a step apart with the vertex between
            // them, a quarter of a step from one pair to the next.
            let hollow = [0.0_f32, 0.25, 0.5, 0.75, 1.0].iter().any(|share| {
                let below = step * share;
                let levels = [p.y - below, p.y - below + step];
                let [low, high] = levels.map(|y| reach(&hull(&section(skin, y)), centre, dir));
                let between = low + (high - low) * f64::from(below / step);
                between > radius + ON_HULL_MM
            });
            if hollow {
                continue;
            }
            convex += 1;
            worst = worst.max(form[v as usize].distance(p));
        }
        println!("size {size}: {convex} convex vertices, moved by {worst:.4} mm at most");
        assert!(convex > 200, "size {size}: {convex}");
        assert!(worst <= CONVEX_BODY_MM, "size {size}: {worst}");
    }
}

// ---------------------------------------------------------------------------
// 3. Symmetric
// ---------------------------------------------------------------------------

proptest! {
    #![proptest_config(ProptestConfig::with_cases(24))]

    #[test]
    fn the_form_of_the_mirror_image_is_the_mirror_image_of_the_form(seed in any::<u64>()) {
        let skin = random_body(&mut Rng(seed));
        let (form, _) = form_of(&skin);
        let (image, _) = form_of(&mirrored(&skin));
        let apart = largest_move(&image, &mirrored(&form));
        prop_assert!(apart <= MIRROR_MM, "{apart}");
    }
}

// ---------------------------------------------------------------------------
// 4. Continuous
// ---------------------------------------------------------------------------

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]

    /// One measurement moved by 1 mm near a size: the form moves little
    /// more than the skin does.
    #[test]
    fn the_form_is_continuous_in_the_measurements(seed in any::<u64>()) {
        let mut rng = Rng(seed);
        let mut fitter = Fitter::new(&BODY);
        let mut target = SIZES_IT[rng.below(SIZES_IT.len())].measurements();
        let moved = rng.below(MEASURES);
        target[moved] += rng.between(-12.0, 12.0);
        let before = fitted(&mut fitter, &target);
        target[moved] += 1.0;
        let after = fitted(&mut fitter, &target);
        let skin = largest_move(&before, &after);
        let form = largest_move(&form_of(&before).0, &form_of(&after).0);
        prop_assert!(
            form <= CONTINUITY_FACTOR * skin + CONTINUITY_SLACK_MM,
            "{target:?}: the form moves by {form}, the skin by {skin}"
        );
    }
}

// ---------------------------------------------------------------------------
// 5. The skin outside the trunk and at amount zero; monotone in the amount
// ---------------------------------------------------------------------------

/// The vertices that are certainly not trunk: those of a face with a zone
/// (arms, hands, head, feet) and those at or below the crotch or at or above
/// the shoulder points on the neutral body.
static NOT_TRUNK: LazyLock<Vec<bool>> = LazyLock::new(|| {
    let height = |key| {
        let at = BODY
            .refs
            .landmark_position(key, &BODY.topology, &BODY.neutral);
        at.expect("the landmark").y
    };
    let (crotch, shoulder) = (height(LandmarkKey::Crotch), height(LandmarkKey::ShoulderL));
    let mut out: Vec<bool> = BODY
        .neutral
        .iter()
        .map(|p| f64::from(p.y) <= crotch || f64::from(p.y) >= shoulder)
        .collect();
    for (tri, zone) in BODY.topology.triangles().iter().zip(&BODY.zones) {
        if *zone != FaceZone::NONE {
            for &v in tri {
                out[v as usize] = true;
            }
        }
    }
    out
});

proptest! {
    #![proptest_config(ProptestConfig::with_cases(24))]

    #[test]
    fn the_form_is_the_skin_outside_the_trunk_and_grows_with_the_amount(
        seed in any::<u64>(),
        (low, high) in (0.0..1.0_f32, 0.0..1.0_f32),
    ) {
        let skin = random_body(&mut Rng(seed));
        let (low, high) = (low.min(high), low.max(high));
        let radius = FORM_BRIDGE_RADIUS_MM;
        let (none, stats) = form_with(&STENCIL, &skin, 0.0, radius);
        prop_assert_eq!(stats, FormStats::default());
        let (less, _) = form_with(&STENCIL, &skin, low, radius);
        let (more, _) = form_with(&STENCIL, &skin, high, radius);
        let (full, stats) = form_of(&skin);
        prop_assert!(stats.lifted > 300, "{stats:?}");
        let mut outside = 0;
        for v in 0..skin.len() {
            let p = skin[v];
            prop_assert!(same_bits(none[v], p), "{v}");
            #[allow(clippy::cast_possible_truncation)]
            let weight = STENCIL.weight(VertexId(v as u32));
            if NOT_TRUNK[v] {
                outside += 1;
                prop_assert_eq!(weight, 0.0, "{}", v);
            }
            if weight == 0.0 {
                prop_assert!(same_bits(less[v], p) && same_bits(full[v], p), "{v}");
            }
            // The displacement is the full one times the amount.
            let whole = full[v] - p;
            prop_assert!((less[v] - p).distance(whole * low) <= 1e-3, "{v}");
            prop_assert!((more[v] - p).distance(whole * high) <= 1e-3, "{v}");
            prop_assert!(less[v].distance(p) <= more[v].distance(p) + 1e-3, "{v}");
        }
        prop_assert!(outside > 10_000, "{outside}");
        // Out of range: less than nothing is nothing, more than all is all.
        let (under, _) = form_with(&STENCIL, &skin, -0.5, radius);
        let (nan, _) = form_with(&STENCIL, &skin, f32::NAN, radius);
        let (over, _) = form_with(&STENCIL, &skin, 2.0, radius);
        for v in 0..skin.len() {
            prop_assert!(same_bits(under[v], skin[v]) && same_bits(nan[v], skin[v]));
            prop_assert!(same_bits(over[v], full[v]));
        }
    }
}

// ---------------------------------------------------------------------------
// 6. Closed
// ---------------------------------------------------------------------------

/// The form of the form is the form, where the form applies in full, up to
/// what the size of the faces allows. A vertex the template lifted is on a
/// parabola of radius R; an edge between two such vertices is a chord of
/// it, and the points of the rings are on edges: the second form sees them
/// farther out than the first lattice by the sagitta of the chord, at most
/// `l² / 8R` for an edge that is `l` long, and lifts the vertices to them.
/// (The plan asked for 0.2 mm, the sagitta of an edge of 14 mm; the faces of
/// the trunk are 20 to 40 mm.)
#[test]
fn the_form_of_the_form_is_the_form() {
    for (size, skin) in SIZES.iter() {
        let (form, _) = form_of(skin);
        let (twice, _) = form_of(&form);
        let full = |v: &&u32| STENCIL.weight(VertexId(**v)) >= 1.0;
        let moved = |v: &u32| twice[*v as usize].distance(form[*v as usize]);
        let worst = STENCIL
            .vertices()
            .iter()
            .filter(full)
            .map(moved)
            .fold(0.0, f32::max);
        let longest = moved_faces(&BODY.topology, &STENCIL)
            .flat_map(|[a, b, c]| [[a, b], [b, c], [c, a]])
            .map(|[a, b]| form[a as usize].distance(form[b as usize]))
            .fold(0.0, f32::max);
        #[allow(clippy::cast_possible_truncation)]
        let sagitta = longest * longest / (8.0 * FORM_BRIDGE_RADIUS_MM as f32);
        println!(
            "size {size}: the form of the form moves by {worst:.3} mm; longest edge {longest:.1} mm, sagitta {sagitta:.3} mm"
        );
        assert!(
            worst <= sagitta + CLOSED_SLACK_MM,
            "size {size}: {worst} > {sagitta}"
        );
    }
}

// ---------------------------------------------------------------------------
// 7. The tape
// ---------------------------------------------------------------------------

/// Length of the line `key` on the body `positions`, and of its level
/// projection.
fn line_lengths(key: RefLineKey, positions: &[Vec3A]) -> (f64, f64) {
    let line = BODY.refs.line(key).expect("the line");
    let mut points = Vec::new();
    line.positions(&BODY.topology, positions, &mut points);
    let level: Vec<Vec3A> = points
        .iter()
        .map(|p| *p * Vec3A::new(1.0, 0.0, 1.0))
        .collect();
    let length = |points: &[Vec3A]| {
        let closing = points.first().into_iter().filter(|_| line.closed);
        let ends = points.iter().skip(1).chain(closing);
        points
            .iter()
            .zip(ends)
            .map(|(a, b)| f64::from(a.distance(*b)))
            .sum::<f64>()
    };
    (length(&points), length(&level))
}

/// On the form a girth line is as long as the measurement: the measurement
/// is the hull of the line seen from above, and so is the form. The line is
/// level on the neutral body only; on a size it rises and falls (by 35 mm
/// on the bust of size 54), which makes it longer in space and not from
/// above: the level length is held to the bound of the plan, the length in
/// space is printed and held to the level one plus what the slopes add.
#[test]
fn the_girth_lines_are_as_long_on_the_form_as_the_measurements() {
    let lines = [
        (RefLineKey::Bust, MeasureKey::Bust),
        (RefLineKey::Waist, MeasureKey::Waist),
        (RefLineKey::Hips, MeasureKey::Hips),
    ];
    let mut worst = 0.0_f64;
    for (size, skin) in SIZES.iter() {
        let (form, _) = form_of(skin);
        let measures = BODY
            .measures
            .evaluate(&BODY.refs, &BODY.topology, skin)
            .expect("the measurements");
        for (line, measure) in lines {
            let tape = measures[measure.index()];
            let (on_skin, _) = line_lengths(line, skin);
            let (on_form, level) = line_lengths(line, &form);
            println!(
                "size {size} {measure:?}: tape {tape:.1}, on the skin {on_skin:.1}, on the form \
                 {on_form:.1} ({level:.1} seen from above)"
            );
            worst = worst.max((level - tape).abs());
            assert!(on_form >= level - 1e-6);
        }
    }
    println!("{worst:.3} mm from the tape at most");
    assert!(worst <= TAPE_MM, "{worst}");
}

// ---------------------------------------------------------------------------
// 8. The waist stays
// ---------------------------------------------------------------------------

#[test]
fn the_template_does_not_fill_the_waist() {
    let points = [
        LandmarkKey::WaistFront,
        LandmarkKey::WaistBack,
        LandmarkKey::WaistSideL,
        LandmarkKey::WaistSideR,
    ];
    let mut worst = 0.0_f64;
    for (size, skin) in SIZES.iter() {
        let (form, _) = form_of(skin);
        let (hull, _) = form_with(&STENCIL, skin, 1.0, 0.0);
        for key in points {
            let at = |positions: &[Vec3A]| {
                let at = BODY.refs.landmark_position(key, &BODY.topology, positions);
                at.expect("the landmark")
            };
            let (template, tape) = (at(&form).distance(at(&hull)), at(&hull).distance(at(skin)));
            println!(
                "size {size} {key:?}: the hull lifts by {tape:.2} mm, the template by {template:.2} more"
            );
            worst = worst.max(template);
        }
    }
    assert!(worst <= WAIST_MM, "{worst}");
}

// ---------------------------------------------------------------------------
// 9. No folds
// ---------------------------------------------------------------------------

/// A tube with a lobe on its front. `droop` is how far down, mm, the top of
/// the lobe hangs: every vertex goes down by `droop` times how far out the
/// lobe is there, so with enough of it the lobe hangs below its own fold.
#[allow(clippy::cast_precision_loss)]
fn lobed_tube(droop: f32) -> (Topology, Vec<Vec3A>) {
    const LEVELS: u32 = 90;
    const SECTORS: u32 = 96;
    let (base, low, high) = (150.0_f32, 700.0_f32, 1350.0_f32);
    // The lobe: 70 mm out at its top, 60 mm tall either way, 40° wide
    // either way, round the direction +z.
    let (out, tall, wide, top) = (70.0_f32, 60.0_f32, 40.0_f32.to_radians(), 1050.0_f32);
    let window = |t: f32| {
        if t.abs() < 1.0 {
            (0.5 * std::f32::consts::PI * t).cos().powi(2)
        } else {
            0.0
        }
    };
    rings_mesh(LEVELS, SECTORS, None, |i, s| {
        let y = low + (high - low) * i as f32 / (LEVELS - 1) as f32;
        let angle = std::f32::consts::TAU * s as f32 / SECTORS as f32;
        let lobe = window((y - top) / tall) * window((angle - std::f32::consts::FRAC_PI_2) / wide);
        let radius = base + out * lobe;
        Vec3A::new(radius * angle.cos(), y - droop * lobe, radius * angle.sin())
    })
}

/// Twice the area of the faces of `positions` that face the axis `x = 0`,
/// `z = 0`, among those all of whose vertices have the form in full.
fn facing_the_axis(topo: &Topology, stencil: &FormStencil, positions: &[Vec3A]) -> f32 {
    let mut area = 0.0;
    for tri in topo.triangles() {
        if tri.iter().any(|&v| stencil.weight(VertexId(v)) < 1.0) {
            continue;
        }
        let [a, b, c] = tri.map(|v| positions[v as usize]);
        let normal = (b - a).cross(c - a);
        if normal.dot((a + b + c) * Vec3A::new(1.0, 0.0, 1.0)) < 0.0 {
            area += normal.length();
        }
    }
    area
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(24))]

    /// A lobe that hangs below its own fold: the skin doubles back under
    /// it, the form does not, and it is still outside the skin.
    #[test]
    fn a_lobe_that_hangs_below_its_fold_is_unfolded(droop in 60.0..110.0_f32) {
        let (topo, neutral) = lobed_tube(0.0);
        let (_, skin) = lobed_tube(droop);
        let span = span_between(760.0, 1300.0);
        let stencil = FormStencil::with_span(&topo, &neutral, &whole(&topo), span).expect("a stencil");
        // The test is one: the skin does double back.
        prop_assert!(facing_the_axis(&topo, &stencil, &skin) > 2000.0);

        let (form, stats) = form_with(&stencil, &skin, 1.0, FORM_BRIDGE_RADIUS_MM);
        prop_assert_eq!(facing_the_axis(&topo, &stencil, &form), 0.0, "{:?}", stats);
        prop_assert_eq!(stats.folded_mm2, 0.0);
        // The skin under the lobe was gathered down, and nothing went up.
        let down = |v: usize| skin[v].y - form[v].y;
        prop_assert!((0..skin.len()).all(|v| down(v) >= 0.0));
        prop_assert!((0..skin.len()).any(|v| down(v) > 10.0));
        // The tip of the lobe is where it was.
        let tip = (0..skin.len()).max_by(|a, b| skin[*a].z.total_cmp(&skin[*b].z)).expect("vertices");
        prop_assert!(form[tip].distance(skin[tip]) <= 0.05, "{}", form[tip].distance(skin[tip]));
        let inside = deepest_inside(&topo, &stencil, &skin, &form, |_| true);
        prop_assert!(inside <= INSIDE_MM, "{inside}");
    }
}

/// Without the droop the same lobe is only bridged underneath, level: no
/// vertex goes down.
#[test]
fn a_lobe_that_does_not_hang_is_not_lowered() {
    let (topo, neutral) = lobed_tube(0.0);
    let (_, skin) = lobed_tube(30.0);
    let span = span_between(760.0, 1300.0);
    let stencil = FormStencil::with_span(&topo, &neutral, &whole(&topo), span).expect("a stencil");
    for skin in [&neutral, &skin] {
        let (form, stats) = form_with(&stencil, skin, 1.0, FORM_BRIDGE_RADIUS_MM);
        assert!(stats.lifted > 50, "{stats:?}");
        assert_eq!(stats.folded_mm2, 0.0);
        assert!((0..skin.len()).all(|v| form[v].y.to_bits() == skin[v].y.to_bits()));
    }
}

#[test]
fn the_bodies_of_the_sizes_and_of_the_ends_of_the_sliders_are_not_folded() {
    let sizes = SIZES
        .iter()
        .map(|(size, skin)| (format!("size {size}"), skin.clone()));
    let mut hanging = 0;
    for (name, skin) in sizes.chain(slider_ends()) {
        let (form, stats) = form_of(&skin);
        let lowered = lowered(&skin, &form);
        println!("{name}: {stats:?}, lowered by {lowered:.3} mm at most");
        let bound = if lowered > HANGING_MM {
            HANGING_FOLDED_MM2
        } else {
            FOLDED_MM2
        };
        assert!(stats.folded_mm2 <= bound, "{name}: {stats:?}");
        hanging += usize::from(lowered > HANGING_MM);
    }
    // Of the sixteen ends of the sliders, three have an undercut: the
    // largest bust, the smallest underbust and the largest waist, each
    // with the other measurements of size 42.
    assert_eq!(hanging, 3);
}

// ---------------------------------------------------------------------------
// The function as such
// ---------------------------------------------------------------------------

#[test]
fn the_stencil_is_the_trunk() {
    let span = STENCIL.span();
    println!(
        "{} rings, {} edges, {} vertices; {span:?}",
        STENCIL.ring_count(),
        STENCIL.edge_count(),
        STENCIL.vertices().len()
    );
    assert_eq!(STENCIL.vertex_count(), BODY.neutral.len());
    assert!((40..80).contains(&STENCIL.ring_count()));
    assert!((1000..3000).contains(&STENCIL.vertices().len()));
    assert!(STENCIL.vertices().windows(2).all(|pair| pair[0] < pair[1]));
    // From the crotch to the shoulder points; in full from the hip line to
    // the middle of the armhole.
    let height = |key| {
        let at = BODY
            .refs
            .landmark_position(key, &BODY.topology, &BODY.neutral);
        at.expect("the landmark").y
    };
    assert_eq!(
        span.bottom_mm,
        height(LandmarkKey::Crotch) + FORM_CROTCH_CLEARANCE_MM
    );
    let waist = height(LandmarkKey::WaistFront);
    assert!((span.tie_mm.expect("a tie") - waist).abs() < 1e-3);
    assert_eq!(span.top_mm, height(LandmarkKey::ShoulderL));
    let middle = f64::midpoint(
        height(LandmarkKey::UnderarmL),
        height(LandmarkKey::ShoulderL),
    );
    assert!((span.full_to_mm - middle).abs() < 1e-9);
    assert!(span.full_from_mm > span.bottom_mm && span.full_from_mm < waist);
    // Every weight is in (0, 1], and one at the waist and at the bust.
    for &v in STENCIL.vertices() {
        let weight = STENCIL.weight(VertexId(v));
        assert!(weight > 0.0 && weight <= 1.0, "{v}: {weight}");
    }
    let full = STENCIL
        .vertices()
        .iter()
        .filter(|v| STENCIL.weight(VertexId(**v)) == 1.0);
    assert!(full.count() > 800);
}

#[test]
fn the_same_body_gives_the_same_bytes() {
    let skin = &SIZES[3].1;
    let (first, stats) = form_of(skin);
    // The same workspace again, after another body; and a new one.
    let mut ws = FormWorkspace::default();
    let mut out = vec![Vec3A::ZERO; skin.len()];
    apply_form(&STENCIL, &SIZES[8].1, 1.0, &mut ws, &mut out);
    let again = apply_form(&STENCIL, skin, 1.0, &mut ws, &mut out);
    assert_eq!(again, stats);
    assert!(first.iter().zip(&out).all(|(a, b)| same_bits(*a, *b)));
    // A stencil built again is the same stencil.
    assert_eq!(FormStencil::new(&BODY).expect("a stencil"), *STENCIL);
    // What the statistics say is what happened.
    let lifts: Vec<f32> = first
        .iter()
        .zip(skin.iter())
        .map(|(a, b)| a.distance(*b))
        .collect();
    let largest = lifts.iter().copied().fold(0.0, f32::max);
    assert!(
        (stats.max_lift_mm - largest).abs() < 1e-3,
        "{stats:?} {largest}"
    );
    let lifted = lifts.iter().filter(|lift| **lift > 0.011).count();
    assert!(stats.lifted as usize >= lifted, "{stats:?} {lifted}");
}

#[test]
fn a_body_that_is_not_one_does_not_panic() {
    let skin = &SIZES[3].1;
    let mut out = vec![Vec3A::ZERO; skin.len()];
    let mut ws = FormWorkspace::default();
    let broken: [&dyn Fn(usize, Vec3A) -> Vec3A; 5] = [
        &|_, _| Vec3A::NAN,
        &|_, _| Vec3A::ZERO,
        &|_, p| p * Vec3A::new(0.0, 1.0, 0.0),
        &|v, p| {
            if v % 7 == 0 {
                Vec3A::splat(f32::INFINITY)
            } else {
                p
            }
        },
        &|v, p| if v % 3 == 0 { -p } else { p * 1e20 },
    ];
    for change in broken {
        let body: Vec<Vec3A> = skin
            .iter()
            .enumerate()
            .map(|(v, p)| change(v, *p))
            .collect();
        let _ = apply_form(&STENCIL, &body, 1.0, &mut ws, &mut out);
        // A vertex the form does not move is still the one it was given.
        assert!(
            NOT_TRUNK
                .iter()
                .zip(body.iter().zip(&out))
                .all(|(outside, (a, b))| !outside || same_bits(*a, *b))
        );
    }
    // And the workspace is still good.
    let stats = apply_form(&STENCIL, skin, 1.0, &mut ws, &mut out);
    assert_eq!(stats, form_of(skin).1);
}

#[test]
fn what_is_not_a_trunk_has_no_stencil() {
    let (topo, neutral) = lobed_tube(0.0);
    let inside = whole(&topo);
    let span = span_between(760.0, 1300.0);
    assert!(FormStencil::with_span(&topo, &neutral, &inside, span).is_ok());
    // Positions or faces that are not those of the topology.
    let short = &neutral[1..];
    assert_eq!(
        FormStencil::with_span(&topo, short, &inside, span),
        Err(FormError::NotABody)
    );
    assert_eq!(
        FormStencil::with_span(&topo, &neutral, &inside[1..], span),
        Err(FormError::NotABody)
    );
    let mut broken = neutral.clone();
    broken[5].x = f32::NAN;
    assert_eq!(
        FormStencil::with_span(&topo, &broken, &inside, span),
        Err(FormError::NotABody)
    );
    // A span out of order, or not finite.
    for span in [
        FormSpan {
            top_mm: span.bottom_mm,
            ..span
        },
        FormSpan {
            full_from_mm: span.bottom_mm,
            ..span
        },
        FormSpan {
            full_to_mm: span.top_mm,
            ..span
        },
        FormSpan {
            full_from_mm: span.full_to_mm + 1.0,
            ..span
        },
        FormSpan {
            bottom_mm: f64::NAN,
            ..span
        },
        FormSpan {
            top_mm: f64::INFINITY,
            ..span
        },
    ] {
        assert_eq!(
            FormStencil::with_span(&topo, &neutral, &inside, span),
            Err(FormError::Span)
        );
    }
    // A span that reaches beyond the tube: a ring that goes round nothing.
    let beyond = FormSpan {
        top_mm: 1500.0,
        ..span
    };
    assert!(matches!(
        FormStencil::with_span(&topo, &neutral, &inside, beyond),
        Err(FormError::Ring { ring }) if ring > 50
    ));
    // A tube that does not go round the axis.
    let aside: Vec<Vec3A> = neutral
        .iter()
        .map(|p| *p + Vec3A::new(0.0, 0.0, 400.0))
        .collect();
    assert!(
        FormStencil::with_span(&topo, &aside, &inside, span).is_ok(),
        "the axis follows the tube"
    );
    // A body without references.
    let mut bare = BODY.clone();
    bare.refs.landmarks.clear();
    assert_eq!(FormStencil::new(&bare), Err(FormError::NoLandmarks));
    let mut bare = BODY.clone();
    bare.zones.pop();
    assert_eq!(FormStencil::new(&bare), Err(FormError::NotABody));
    // Nothing to move: the form is the skin.
    let nothing = vec![false; topo.face_count() as usize];
    let empty = FormStencil::with_span(&topo, &neutral, &nothing, span);
    assert!(
        matches!(empty, Err(FormError::Ring { ring: 0 })),
        "{empty:?}"
    );
}
