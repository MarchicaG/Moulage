//! A measurement, not a check (M3-T28, D53): what ease does to the reference bodice and to
//! the pieces that must still warn, on three candidate surfaces, so that T30 knows which
//! one to build.
//!
//! ```text
//! cargo test --release -p mou-core --test ease_probe -- --ignored --nocapture
//! ```
//!
//! The surface the garment is traced on is `ease(form(skin))`: same topology as the form,
//! every vertex lifted along the unit normal the form has there, by a lift that depends on
//! the candidate. The lines are anchored to faces, so the pieces cut on the form are read
//! on the new positions as they are (as `form_probe` did with the form: the lines are not
//! traced again, which moved the numbers of the form by a quarter of a point at most).
//!
//! The candidates, simplest first:
//!
//! 1. **offset**: the lift is the ease, everywhere;
//! 2. **smoothed**: the offset, then a smoothing that only moves outwards
//!    ([`smoothed`]): a vertex that lies under the mean of its neighbours, along its
//!    normal, goes towards it; one above stays. A diffusion over [`SMOOTH_REACH`] times the
//!    ease, with at most [`SMOOTH_MOST`] times the ease of lift added;
//! 3. **closed**: the offset closed by a rolling ball of radius [`BALL_RADIUS`] times the
//!    ease ([`closed`]): the surface a ball that keeps clear of the offset cannot enter,
//!    read along the normals.
//!
//! A fourth was added when the three were seen to fold at the armpit and at the crotch
//! (it is as simple as the first, and is tried right after it):
//!
//! - **clamped** (1b): the offset, with the lift of a vertex held under [`ROOM_SHARE`] of
//!   the room it has: the radius of the largest empty ball that touches the form there
//!   ([`clamped`]), and changing by a quarter of an edge at most along it. In a cleft
//!   narrower than twice the ease the walls stop short of meeting: there the garment is
//!   nearer than the ease, and a girth that passes there gains less.
//!
//! Also measured and not kept in the file, because they fold as the offset does (worst
//! size, 10 mm / 20 mm): the offset along normals blended over twice the ease, a Gaussian
//! in space (3,900 / 13,000 mm²), and the creases of the form filled outwards first, the
//! offset along the new normals after (4,800 / 14,800 mm²). What folds is not a matter of
//! direction or of smoothness: at the bottom of the armpit and of the crotch two walls
//! stand 30°–60° apart, and a surface at `e` from both does not exist under `e / sin` of
//! half that angle from the bottom.
//!
//! At ease 0 all are the form, to the bit.
//!
//! Why the first cannot be a remedy by itself (Gauss–Bonnet, as the cap of M2-F06c): an
//! offset by `e` of a patch with principal curvatures `k1`, `k2` has area element
//! `(1 + e k1)(1 + e k2) dA` and Gauss curvature `K / ((1 + e k1)(1 + e k2))`: the total
//! curvature `∫ K dA` of the patch is the same. What flattens badly on the form flattens
//! as badly one ease away; only filling hollows (candidates 2 and 3) takes curvature out,
//! and only the negative part next to the positive one.
//!
//! It prints, for each size of the table and each surface: the area turned over
//! (`folded_mm2`: faces of the wearable zones whose normal is more than a right angle away
//! from the one they have on the form), where it is (armpit, crotch, arm, elsewhere), the
//! gain of the three girths over `2π × ease`, and how much each piece of the bodice pulls
//! (D45); at the sizes 38, 44, 54 also the front without its darts and with the waist dart
//! alone (the counter-proofs of `flatten_golden.rs`). Then the tables of the report and
//! what the stopping rule of `docs/plans/M3.md` (2.6) says. Pictures in `target/agio/`:
//! the flat pieces (`corpetto-<size>.svg`) and level sections of the surfaces at 20 mm
//! (`sezioni-<size>.svg`).

#![allow(
    // A probe that prints tables: counts and indices become numbers to print, and
    // millimetres go from the f64 of the pattern to the f32 of the body and back.
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap,
    clippy::too_many_lines,
    // The algebra of a ray and a ball reads best with its letters.
    clippy::many_single_char_names
)]

#[allow(dead_code)]
#[path = "../examples/make_golden.rs"]
mod make_golden;

use std::collections::HashMap;
use std::fmt::Write as _;
use std::path::PathBuf;

use glam::{DVec2, DVec3, Vec3A};
use make_golden::{CHECK_SIZES, GOLDEN_SIZE, Garment, apply_size, golden_dir, replay};
use mou_core::scene::body::BodyScene;
use mou_core::{Document, Edit, EditLabel, Engine, LandmarkKey};
use mou_mesh::body::RefLineKey;
use mou_mesh::body::zones::FaceZone;
use mou_mesh::{Bvh, Topology};
use mou_pattern::flatten::checks::{TIGHT_LIMIT, TIGHT_NOTE};
use mou_pattern::flatten::{FlatPiece, FlattenIssue, FlattenJob};
use mou_pattern::piece::{PieceMesh, PieceWorkspace, RimKind, extract};

/// The eases measured, mm (plan 2.6): none, and the chips up to "Comoda".
const EASES_MM: [f32; 4] = [0.0, 5.0, 10.0, 20.0];
/// Which of [`EASES_MM`] the remedy is judged at: 10 mm.
const JUDGED: usize = 2;
/// The sizes of the table.
const ALL_SIZES: [u32; 9] = [38, 40, 42, 44, 46, 48, 50, 52, 54];

/// Candidate 2: standard deviation of the diffusion, as a multiple of the ease.
const SMOOTH_REACH: f64 = 2.0;
/// Candidate 2: share of the way to the mean of the neighbours taken in a round.
const SMOOTH_STEP: f64 = 0.5;
/// Candidate 2: most lift the smoothing adds to the offset, as a multiple of the ease.
const SMOOTH_MOST: f32 = 1.0;
/// Candidate 3: radius of the rolling ball, as a multiple of the ease.
const BALL_RADIUS: f32 = 2.0;
/// Candidate 3: the centres of the balls are no farther apart than this on the form, mm.
const BALL_SPACING_MM: f32 = 5.0;
/// Candidate 1b: the share of the room a vertex has (the radius of the largest empty ball
/// that touches the form there) that its lift may take.
const ROOM_SHARE: f32 = 0.8;
/// Candidate 1b: a ball of radius `r` is empty if its centre is this share of `r` from the
/// form, or more.
const ROOM_CLEAR: f32 = 0.9;
/// Candidate 1b: the lift changes along an edge by this share of its length at most.
const ROOM_SLOPE: f32 = 0.25;
/// Candidate 1b: steps of the search for the room, from `ease / ROOM_SHARE` down.
const ROOM_STEPS: u32 = 16;
/// Candidate 3: how close to `ease + radius` from the form the centre of a ball must be to
/// count as clear of the offset, mm (the distance is an `f32` to a faceted surface).
const BALL_CLEAR_MM: f32 = 1e-3;
/// Lifts of two eases are in order if the larger ease lifts no less than the smaller, but
/// for this, mm.
const ORDER_MM: f32 = 1e-3;
/// A face is "at the armpit" or "at the crotch" within this distance of the landmark, on
/// the form, mm.
const NEAR_MM: f32 = 80.0;
/// The remedy of the plan: ease is one if at 10 mm a piece pulls three quarters of what it
/// did, or less.
const REMEDY: f32 = 0.75;

/// The lines of the bodice, in the order the recipe draws them, that are the two darts of
/// the front: from the waist and from the side seam (as in `flatten_golden.rs`).
const FRONT_WAIST_DART: usize = 7;
const FRONT_SIDE_DART: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Candidate {
    Offset,
    Smoothed,
    Closed,
    /// Not one of the three of the plan: see [`clamped`].
    Clamped,
}

impl Candidate {
    /// Simplest first: the order the stopping rule tries them in.
    const ALL: [Self; 4] = [Self::Offset, Self::Clamped, Self::Smoothed, Self::Closed];

    fn name(self) -> &'static str {
        match self {
            Self::Offset => "offset",
            Self::Smoothed => "smoothed",
            Self::Closed => "closed",
            Self::Clamped => "clamped",
        }
    }

    fn colour(self) -> &'static str {
        match self {
            Self::Offset => "#d00",
            Self::Smoothed => "#080",
            Self::Closed => "#06c",
            Self::Clamped => "#c0c",
        }
    }
}

fn document() -> Document {
    let path = golden_dir()
        .join(Garment::Bodice.dir())
        .join("project.json");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// A new engine with the reference bodice, less the lines `without`, on the body of `size`:
/// every curve exact and the cut made, on the form (as `flatten_golden.rs` does).
fn bodice_without(without: &[usize], size: u32) -> Engine {
    let mut engine = Engine::new();
    let doc = document();
    replay(&mut engine, &doc);
    for &line in without {
        let curve = doc.lines.curve_at(line);
        assert_eq!(curve.nodes.len(), 2, "a dart");
        engine
            .apply_line_edit(
                Edit::RemoveCurve { id: curve.id },
                None,
                EditLabel::DeleteLine,
            )
            .expect("a line of the garment");
    }
    if size != GOLDEN_SIZE {
        apply_size(&mut engine, size, 50);
    }
    engine.process();
    while engine.curves_pending() > 0 {
        engine.process();
    }
    engine.process();
    engine
}

/// The pieces of the document in the order of their ids: name and mesh.
fn pieces_of(engine: &Engine) -> Vec<(String, PieceMesh)> {
    let scene = engine.scene();
    let cut = scene.pieces.mesh().expect("the cut of the current lines");
    let body = &scene.body;
    let mut ws = PieceWorkspace::new();
    engine
        .document()
        .pieces
        .iter()
        .map(|piece| {
            let seed = body.surface_point(piece.seed).expect("a seed on the body");
            let region = cut.region_at(seed).expect("a region under the seed");
            let mut mesh = PieceMesh::new();
            assert_eq!(extract(cut, region, &mut ws, &mut mesh), Ok(()));
            (piece.name.to_owned(), mesh)
        })
        .collect()
}

/// `mesh` flattened from the positions `surface` of the body.
fn flatten(
    job: &mut FlattenJob,
    topo: &Topology,
    mesh: &PieceMesh,
    surface: &[Vec3A],
) -> FlatPiece {
    let mut pos: Vec<DVec3> = Vec::new();
    mesh.positions(topo, surface, &mut pos);
    assert_eq!(job.start(mesh, &pos, None), Ok(()));
    assert!(job.advance(u32::MAX));
    job.flat().clone()
}

/// Area of the triangles of the piece `mesh` that `surface` turns over, mm²: those whose
/// normal there is more than a right angle away from the one they have on `form`.
fn folded_in(topo: &Topology, mesh: &PieceMesh, form: &[Vec3A], surface: &[Vec3A]) -> f64 {
    let (mut before, mut after): (Vec<DVec3>, Vec<DVec3>) = (Vec::new(), Vec::new());
    mesh.positions(topo, form, &mut before);
    mesh.positions(topo, surface, &mut after);
    let normal = |pos: &[DVec3], tri: &[u32; 3]| {
        let [a, b, c] = tri.map(|v| pos[v as usize]);
        (b - a).cross(c - a)
    };
    mesh.topo
        .triangles()
        .iter()
        .map(|tri| {
            let now = normal(&after, tri);
            if now.dot(normal(&before, tri)) < 0.0 {
                0.5 * now.length()
            } else {
                0.0
            }
        })
        .sum()
}

/// What the candidates read of the form of one size.
struct Form<'a> {
    topo: &'a Topology,
    pos: &'a [Vec3A],
    normals: &'a [Vec3A],
    bvh: &'a Bvh,
    /// Per vertex: whether a face of a wearable zone (trunk, legs, arms) has it. Only
    /// these are smoothed or closed; head, hands and feet get the offset.
    wearable: Vec<bool>,
    /// Per vertex, its neighbours.
    ring: Vec<Vec<u32>>,
    /// Mean length of the edges between wearable vertices, mm.
    edge_mm: f64,
    /// Per face: whether it is of an arm or a hand.
    arm_face: Vec<bool>,
    /// Per vertex: whether every face that has it is of an arm or a hand.
    arm_vertex: Vec<bool>,
}

impl<'a> Form<'a> {
    fn new(body: &'a BodyScene) -> Self {
        let topo = body.topology();
        let pos = body.positions();
        let zones = &body.asset().zones;
        assert_eq!(zones.len(), topo.triangles().len(), "a zone per face");
        let n = pos.len();
        let mut wearable = vec![false; n];
        let mut edges: Vec<[u32; 2]> = Vec::new();
        let limb = FaceZone::ARM.union(FaceZone::HAND);
        let arm_face: Vec<bool> = zones.iter().map(|z| z.intersects(limb)).collect();
        let mut arm_vertex = vec![true; n];
        for (f, (tri, zone)) in topo.triangles().iter().zip(zones).enumerate() {
            for k in 0..3 {
                arm_vertex[tri[k] as usize] &= arm_face[f];
                let (a, b) = (tri[k], tri[(k + 1) % 3]);
                edges.push([a.min(b), a.max(b)]);
                wearable[a as usize] |= zone.is_wearable();
            }
        }
        edges.sort_unstable();
        edges.dedup();
        let mut ring = vec![Vec::new(); n];
        let (mut sum, mut count) = (0.0_f64, 0.0_f64);
        for &[a, b] in &edges {
            ring[a as usize].push(b);
            ring[b as usize].push(a);
            if wearable[a as usize] && wearable[b as usize] {
                sum += f64::from(pos[a as usize].distance(pos[b as usize]));
                count += 1.0;
            }
        }
        Self {
            topo,
            pos,
            normals: body.normals(),
            bvh: body.bvh(),
            wearable,
            ring,
            edge_mm: sum / count,
            arm_face,
            arm_vertex,
        }
    }

    /// The form with every vertex lifted by its `lift` along its normal.
    fn lifted(&self, lift: &[f32]) -> Vec<Vec3A> {
        (0..self.pos.len())
            .map(|v| self.pos[v] + lift[v] * self.normals[v])
            .collect()
    }
}

/// Candidate 2: the lifts of the offset by `ease`, smoothed outwards only.
///
/// Jacobi rounds of the umbrella operator on the lifted positions, read along the normal
/// of the form: `δ = (mean of the neighbours − x) · n`, and the lift grows by
/// `SMOOTH_STEP · δ` where `δ > 0` (the vertex lies in a hollow of the offset), never
/// shrinks. A round of step `λ` on a mesh of edge `h` is a diffusion for the time
/// `λ h² / 4`, that is a Gaussian of variance `λ h² / 2`: the rounds are as many as give
/// the standard deviation `SMOOTH_REACH · ease`, the last one a fraction of a round, so
/// that the surface is continuous in the ease.
fn smoothed(form: &Form, ease: f32) -> Vec<f32> {
    let n = form.pos.len();
    let mut lift = vec![ease; n];
    let reach = SMOOTH_REACH * f64::from(ease) / form.edge_mm;
    let mut rounds = 2.0 * reach * reach / SMOOTH_STEP;
    let most = ease * (1.0 + SMOOTH_MOST);
    let mut next = lift.clone();
    while rounds > 0.0 {
        let step = (SMOOTH_STEP * rounds.min(1.0)) as f32;
        let at = form.lifted(&lift);
        for v in 0..n {
            if !form.wearable[v] || form.ring[v].is_empty() {
                continue;
            }
            let sum: Vec3A = form.ring[v].iter().map(|&w| at[w as usize]).sum();
            let mean = sum / form.ring[v].len() as f32;
            let delta = (mean - at[v]).dot(form.normals[v]);
            next[v] = (lift[v] + step * delta.max(0.0)).min(most);
        }
        lift.copy_from_slice(&next);
        rounds -= 1.0;
    }
    lift
}

/// Candidate 3: the lifts of the offset by `ease` closed by a ball of radius
/// `BALL_RADIUS · ease`, and how many wearable vertices no ball reaches.
///
/// The closing of a solid by a ball of radius `R` (Serra, *Image Analysis and Mathematical
/// Morphology*, 1982) is what is left when every ball of radius `R` that lies outside the
/// solid is taken away. Outside the offset by `e` means: centre at `e + R` or more from
/// the form. The centres are sampled: above the points of a lattice on every face, no
/// farther apart than [`BALL_SPACING_MM`] or a third of the radius (the envelope of balls
/// a distance `s` apart has bumps of `s² / 8R`), at `e + R` along the normal, or as much
/// farther along it as it takes to be clear (in a hollow the ball rests on the far wall
/// too; given up beyond one radius more). The lift of a vertex is where the ray along its
/// normal first enters a ball, which on a convex part is its own, at `e`. It is at least
/// the offset, and at most `e + R`: a vertex whose ray meets no ball by then (the bottom
/// of a cleft too narrow for the ball) is counted and left there.
///
/// Arms and trunk are closed apart, each as if the other were not there: together, the
/// ball does not pass between arm and side, and the closing joins them (measured: the
/// bust girth gains 1.5 times `2π · ease` at 10 mm and the pieces fold under the arm).
fn closed(form: &Form, ease: f32) -> (Vec<f32>, u32) {
    let mut lift = vec![ease; form.pos.len()];
    let mut unreached = 0;
    for arm in [false, true] {
        unreached += closed_part(form, ease, arm, &mut lift);
    }
    (lift, unreached)
}

/// [`closed`] for the arms (`arm`) or for the rest of the body.
fn closed_part(form: &Form, ease: f32, arm: bool, lift: &mut [f32]) -> u32 {
    let radius = BALL_RADIUS * ease;
    let clear = ease + radius;
    let most = clear;
    let distance = |p: Vec3A| {
        form.bvh
            .closest_point(form.topo, form.pos, p, f32::INFINITY, |f| {
                form.arm_face[f.index()] == arm
            })
            .expect("a part of the body")
            .dist
    };

    // The centres of the balls.
    let mut centres: Vec<DVec3> = Vec::new();
    let mut settle = |p: Vec3A, normal: Vec3A| {
        let gap = |s: f32| distance(p + s * normal) - clear;
        let mut inside = clear;
        if gap(inside) < -BALL_CLEAR_MM {
            let step = radius / 8.0;
            let mut outside = inside + step;
            while gap(outside) < 0.0 {
                inside = outside;
                outside += step;
                if outside > clear + radius {
                    return;
                }
            }
            for _ in 0..16 {
                let middle = f32::midpoint(inside, outside);
                if gap(middle) < 0.0 {
                    inside = middle;
                } else {
                    outside = middle;
                }
            }
            inside = outside;
        }
        centres.push((p + inside * normal).as_dvec3());
    };
    let spacing = BALL_SPACING_MM.min(radius / 3.0);
    for (f, tri) in form.topo.triangles().iter().enumerate() {
        if form.arm_face[f] != arm {
            continue;
        }
        let p = tri.map(|v| form.pos[v as usize]);
        let normals = tri.map(|v| form.normals[v as usize]);
        let longest = (0..3)
            .map(|k| p[k].distance(p[(k + 1) % 3]))
            .fold(0.0, f32::max);
        // The centroids of the `parts²` triangles the face divides into.
        let parts = (longest / spacing).ceil().max(1.0) as u32;
        for i in 0..parts {
            for j in 0..parts - i {
                for (down, third) in [(false, 1.0), (true, 2.0)] {
                    if down && i + j + 1 >= parts {
                        continue;
                    }
                    let u = (i as f32 + third / 3.0) / parts as f32;
                    let v = (j as f32 + third / 3.0) / parts as f32;
                    let w = 1.0 - u - v;
                    let normal =
                        (w * normals[0] + u * normals[1] + v * normals[2]).normalize_or_zero();
                    if normal != Vec3A::ZERO {
                        settle(w * p[0] + u * p[1] + v * p[2], normal);
                    }
                }
            }
        }
    }

    // A grid of cells wider than the radius: a ball that a ray enters at `t` has its
    // centre within the radius of the ray there, hence within √(1 + 1/16) radii of the
    // nearest of the samples taken every half radius, hence in the 27 cells around it.
    let cell = 1.25 * f64::from(radius);
    let key = |p: DVec3| {
        let c = (p / cell).floor();
        [c.x as i32, c.y as i32, c.z as i32]
    };
    let mut grid: HashMap<[i32; 3], Vec<u32>> = HashMap::new();
    for (i, &centre) in centres.iter().enumerate() {
        grid.entry(key(centre)).or_default().push(i as u32);
    }

    let (radius, most) = (f64::from(radius), f64::from(most));
    let mut unreached = 0;
    for (v, lift) in lift.iter_mut().enumerate() {
        if !form.wearable[v] || form.arm_vertex[v] != arm {
            continue;
        }
        let (p, normal) = (form.pos[v].as_dvec3(), form.normals[v].as_dvec3());
        let mut first = f64::INFINITY;
        let mut t = 0.0;
        while t - 0.25 * radius <= first.min(most) {
            let [x, y, z] = key(p + t * normal);
            for cell in (0..27).map(|k| [x + k % 3 - 1, y + k / 3 % 3 - 1, z + k / 9 - 1]) {
                for &i in grid.get(&cell).map_or(&[][..], Vec::as_slice) {
                    // |p + t n − c|² = R²  ⇔  t² − 2 b t + (|w|² − R²) = 0, w = c − p.
                    let w = centres[i as usize] - p;
                    let b = w.dot(normal);
                    let disc = b * b - (w.length_squared() - radius * radius);
                    if disc >= 0.0 {
                        let enter = b - disc.sqrt();
                        if enter >= 0.0 {
                            first = first.min(enter);
                        }
                    }
                }
            }
            t += 0.5 * radius;
        }
        unreached += u32::from(first > most);
        *lift = (first.min(most) as f32).max(ease);
    }
    unreached
}

/// Candidate 1b: the offset, held back where there is no room for it.
///
/// An offset by `e` is a surface without folds exactly where `e` is less than the radius
/// of the largest ball that touches the surface at the point from outside and holds
/// nothing of it (the distance to the medial axis: half the gap of a cleft, the radius of
/// a hollow; Blum 1967, and the reach of Federer 1959). So the lift of a vertex is the
/// ease or [`ROOM_SHARE`] of that radius, whichever is less: in the armpit and in the
/// crotch the two walls stop short of meeting, and the bottom of the crease stays. Then
/// the lift is made to change by [`ROOM_SLOPE`] of an edge at most along it: without, a
/// held vertex next to a free one is a step of a whole ease, and the pieces pull half as
/// much again (front at 44, 10 mm: 11.1% against 7.8%) and still fold (740 mm² against
/// 170, worst size, 20 mm).
///
/// The radius is measured on a mesh with edges of 20 mm, where a ball that touches at a
/// vertex of a shallow hollow always holds a little of the neighbouring faces: a ball of
/// radius `r` along the normal counts as empty if its centre is [`ROOM_CLEAR`] of `r`
/// from the form, or more. The largest such `r` up to `e / ROOM_SHARE` is searched from
/// the top, in [`ROOM_STEPS`] steps and then by bisection.
fn clamped(form: &Form, ease: f32) -> Vec<f32> {
    let full = ease / ROOM_SHARE;
    let distance = |p: Vec3A| {
        form.bvh
            .closest_point(form.topo, form.pos, p, f32::INFINITY, |_| true)
            .expect("a body")
            .dist
    };
    let mut lift: Vec<f32> = (0..form.pos.len())
        .map(|v| {
            if !form.wearable[v] {
                return ease;
            }
            let (p, normal) = (form.pos[v], form.normals[v]);
            let empty = |r: f32| distance(p + r * normal) >= ROOM_CLEAR * r;
            if empty(full) {
                return ease;
            }
            let mut holds = full;
            let mut room = 0.0;
            for step in (1..ROOM_STEPS).rev() {
                let r = full * step as f32 / ROOM_STEPS as f32;
                if empty(r) {
                    room = r;
                    break;
                }
                holds = r;
            }
            if room > 0.0 {
                for _ in 0..10 {
                    let middle = f32::midpoint(room, holds);
                    if empty(middle) {
                        room = middle;
                    } else {
                        holds = middle;
                    }
                }
            }
            (ROOM_SHARE * room).min(ease)
        })
        .collect();
    // No step: a vertex is lifted no more than a neighbour plus `ROOM_SLOPE` of the edge
    // between them (the largest such lift under the one found: relaxed until it holds).
    loop {
        let mut changed = false;
        for v in 0..lift.len() {
            if !form.wearable[v] {
                continue;
            }
            for &w in &form.ring[v] {
                let w = w as usize;
                let most = lift[w] + ROOM_SLOPE * form.pos[v].distance(form.pos[w]);
                if lift[v] > most + ORDER_MM {
                    lift[v] = most;
                    changed = true;
                }
            }
        }
        if !changed {
            return lift;
        }
    }
}

/// How far `candidate` moves every vertex of the form at `ease`, and the vertices the
/// ball did not reach.
fn moves(form: &Form, candidate: Candidate, ease: f32) -> (Vec<Vec3A>, u32) {
    let along = |lift: Vec<f32>| -> Vec<Vec3A> {
        lift.iter()
            .zip(form.normals)
            .map(|(&lift, &normal)| lift * normal)
            .collect()
    };
    if ease == 0.0 {
        return (vec![Vec3A::ZERO; form.pos.len()], 0);
    }
    match candidate {
        Candidate::Offset => (along(vec![ease; form.pos.len()]), 0),
        Candidate::Smoothed => (along(smoothed(form, ease)), 0),
        Candidate::Closed => {
            let (lift, unreached) = closed(form, ease);
            (along(lift), unreached)
        }
        Candidate::Clamped => (along(clamped(form, ease)), 0),
    }
}

/// Where a wearable face is, for the table of what folds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Place {
    Armpit,
    Crotch,
    Arm,
    Elsewhere,
}

/// Area turned over, mm², by place: armpit, crotch, arm, elsewhere.
type Folded = [f32; 4];

/// The place of every face (`None`: head, hand or foot), from the form.
fn places(body: &BodyScene) -> Vec<Option<Place>> {
    let (topo, pos) = (body.topology(), body.positions());
    let armpits = [LandmarkKey::UnderarmL, LandmarkKey::UnderarmR].map(|k| body.landmark(k));
    let crotch = body.landmark(LandmarkKey::Crotch);
    topo.triangles()
        .iter()
        .zip(&body.asset().zones)
        .map(|(tri, zone)| {
            if !zone.is_wearable() {
                return None;
            }
            let centre = tri.iter().map(|&v| pos[v as usize]).sum::<Vec3A>() / 3.0;
            Some(if armpits.iter().any(|a| a.distance(centre) < NEAR_MM) {
                Place::Armpit
            } else if crotch.distance(centre) < NEAR_MM {
                Place::Crotch
            } else if zone.intersects(FaceZone::ARM) {
                Place::Arm
            } else {
                Place::Elsewhere
            })
        })
        .collect()
}

/// `folded_mm2` as T30 will report it, by place: the area, on `surface`, of the wearable
/// faces whose normal is more than a right angle away from the one they have on the form.
fn folded(topo: &Topology, form: &[Vec3A], surface: &[Vec3A], places: &[Option<Place>]) -> Folded {
    let mut area = [0.0_f32; 4];
    for (tri, place) in topo.triangles().iter().zip(places) {
        let Some(place) = place else { continue };
        let normal = |pos: &[Vec3A]| {
            let [a, b, c] = tri.map(|v| pos[v as usize]);
            (b - a).cross(c - a)
        };
        let after = normal(surface);
        if after.dot(normal(form)) < 0.0 {
            area[*place as usize] += 0.5 * after.length();
        }
    }
    area
}

/// The three girths the panel shows: bust, waist, hips.
const GIRTHS: [RefLineKey; 3] = [RefLineKey::Bust, RefLineKey::Waist, RefLineKey::Hips];

fn girths(body: &BodyScene, surface: &[Vec3A]) -> [f64; 3] {
    GIRTHS.map(|key| {
        let ring = body.asset().refs.line(key).expect("a ring of the body");
        ring.length(body.topology(), surface)
    })
}

/// One surface of one size, measured.
struct Row {
    size: u32,
    candidate: Candidate,
    /// Index into [`EASES_MM`].
    ease: usize,
    folded: Folded,
    unreached: u32,
    /// Largest lift of a wearable vertex, mm.
    most_mm: f32,
    /// How far under the lift of the ease before the lift of a vertex falls at the most,
    /// mm: 0 when the surfaces are nested.
    back_mm: f32,
    /// Gain of bust, waist and hips over the form, mm.
    gain_mm: [f64; 3],
    /// Per piece of the bodice (front, back): how much it pulls, and what it says.
    tight: Vec<(String, f32, Option<FlattenIssue>)>,
    /// Area turned over inside the pieces of the bodice, mm².
    folded_in_pieces: f64,
    /// At the sizes of the counter-proofs: how much the front pulls with no dart and with
    /// the waist dart alone.
    counter: Option<[f32; 2]>,
}

impl Row {
    /// How much the piece that pulls most does.
    fn worst(&self) -> f32 {
        self.tight.iter().map(|t| t.1).fold(0.0, f32::max)
    }

    fn front(&self) -> f32 {
        self.tight
            .iter()
            .find(|t| t.0 == "Davanti")
            .expect("the front")
            .1
    }

    fn folded_all(&self) -> f32 {
        self.folded.iter().sum()
    }
}

/// Strain at which the colours of the pictures are full (as in `flatten_golden.rs`).
const PICTURE_FULL: f64 = 0.08;

/// Adds to `svg` the piece flattened as `flat`, its centroid at `centre`: red where the
/// pattern is longer than the surface, blue where it is shorter (fabric that pulls); the
/// rim in black, the lips of the darts in green.
fn draw_piece(svg: &mut String, mesh: &PieceMesh, flat: &FlatPiece, centre: DVec2) {
    let mean = flat.uv.iter().sum::<DVec2>() / flat.uv.len() as f64;
    let at = |v: u32| {
        let point = flat.uv[v as usize] - mean;
        DVec2::new(centre.x + point.x, centre.y - point.y)
    };
    for (triangle, sigma) in mesh.topo.triangles().iter().zip(&flat.sigma) {
        let (long, short) = (f64::from(sigma[0]) - 1.0, 1.0 - f64::from(sigma[1]));
        let fade = 255.0 * (1.0 - (long.max(short) / PICTURE_FULL).clamp(0.0, 1.0));
        let colour = if long >= short {
            format!("rgb(255,{fade:.0},{fade:.0})")
        } else {
            format!("rgb({fade:.0},{fade:.0},255)")
        };
        let corners: Vec<String> = triangle
            .iter()
            .map(|&v| format!("{:.1},{:.1}", at(v).x, at(v).y))
            .collect();
        writeln!(
            svg,
            "<polygon points=\"{}\" fill=\"{colour}\"/>",
            corners.join(" ")
        )
        .expect("a string");
    }
    for (i, arc) in mesh.rim_arcs.iter().enumerate() {
        let points: Vec<String> = mesh
            .arc_vertices(i)
            .map(|v| format!("{:.1},{:.1}", at(v).x, at(v).y))
            .collect();
        let colour = if arc.kind == RimKind::Dart {
            "#070"
        } else {
            "#000"
        };
        writeln!(
            svg,
            "<polyline points=\"{}\" fill=\"none\" stroke=\"{colour}\" stroke-width=\"1.2\"/>",
            points.join(" ")
        )
        .expect("a string");
    }
}

/// Where the pictures go: `target/agio/` of the workspace.
fn picture_dir() -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/agio");
    std::fs::create_dir_all(&dir).expect("a directory for the pictures");
    dir
}

/// Adds to `svg` the section of `surface` with the level plane `y = level`, seen from
/// above (x to the right, the front of the body down), `origin` being x = 0, z = 0.
fn draw_section(
    svg: &mut String,
    topo: &Topology,
    surface: &[Vec3A],
    places: &[Option<Place>],
    level: f32,
    origin: DVec2,
    colour: &str,
) {
    let mut path = String::new();
    for (tri, place) in topo.triangles().iter().zip(places) {
        if place.is_none() {
            continue;
        }
        let p = tri.map(|v| surface[v as usize]);
        let mut ends: Vec<Vec3A> = Vec::new();
        for k in 0..3 {
            let (a, b) = (p[k], p[(k + 1) % 3]);
            if (a.y < level) != (b.y < level) {
                ends.push(a.lerp(b, (level - a.y) / (b.y - a.y)));
            }
        }
        if let [a, b] = ends[..] {
            write!(
                path,
                "M{:.1},{:.1}L{:.1},{:.1}",
                origin.x + f64::from(a.x),
                origin.y + f64::from(a.z),
                origin.x + f64::from(b.x),
                origin.y + f64::from(b.z)
            )
            .expect("a string");
        }
    }
    writeln!(
        svg,
        "<path d=\"{path}\" fill=\"none\" stroke=\"{colour}\" stroke-width=\"0.8\"/>"
    )
    .expect("a string");
}

/// `sezioni-<size>.svg`: the form (black) and the three candidates at the largest ease,
/// cut level at the bust point, at the armpit, 40 mm under it, at the waist and 40 mm
/// under the crotch.
fn draw_sections(
    body: &BodyScene,
    places: &[Option<Place>],
    surfaces: &[(Candidate, &[Vec3A])],
    size: u32,
) {
    let levels = [
        ("seno", body.landmark(LandmarkKey::BustApexL).y),
        ("ascella", body.landmark(LandmarkKey::UnderarmL).y),
        (
            "ascella − 40",
            body.landmark(LandmarkKey::UnderarmL).y - 40.0,
        ),
        ("vita", body.landmark(LandmarkKey::WaistFront).y),
        ("cavallo − 40", body.landmark(LandmarkKey::Crotch).y - 40.0),
    ];
    let (wide, high) = (1100.0, 520.0 * levels.len() as f64);
    let mut svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{wide}\" height=\"{high}\" \
         viewBox=\"0 0 {wide} {high}\"><rect width=\"{wide}\" height=\"{high}\" fill=\"#fff\"/>\n"
    );
    for (row, (name, level)) in levels.into_iter().enumerate() {
        let origin = DVec2::new(0.5 * wide, 520.0 * row as f64 + 260.0);
        draw_section(
            &mut svg,
            body.topology(),
            body.positions(),
            places,
            level,
            origin,
            "#000",
        );
        for (candidate, surface) in surfaces {
            draw_section(
                &mut svg,
                body.topology(),
                surface,
                places,
                level,
                origin,
                candidate.colour(),
            );
        }
        writeln!(
            svg,
            "<text x=\"20\" y=\"{:.0}\" font-family=\"sans-serif\" font-size=\"20\">taglia {size}, \
             {name}: forma (nero), scostamento (rosso), lisciata (verde), chiusa (blu), trattenuta (viola) a {} mm</text>",
            520.0 * row as f64 + 30.0,
            EASES_MM[EASES_MM.len() - 1]
        )
        .expect("a string");
    }
    svg.push_str("</svg>\n");
    let file = picture_dir().join(format!("sezioni-{size}.svg"));
    std::fs::write(&file, svg).unwrap_or_else(|e| panic!("{}: {e}", file.display()));
}

/// The rows of `candidate` at the ease of index `ease`, one per size.
fn of(rows: &[Row], candidate: Candidate, ease: usize) -> impl Iterator<Item = &Row> {
    rows.iter()
        .filter(move |r| r.candidate == candidate && r.ease == ease)
}

/// The largest of `values`.
fn most(values: impl Iterator<Item = f32>) -> f32 {
    values.fold(f32::NEG_INFINITY, f32::max)
}

#[test]
#[ignore = "a measurement: prints what ease does to the reference bodice on three surfaces"]
fn the_reference_bodice_with_ease() {
    let mut job = FlattenJob::new();
    let mut rows: Vec<Row> = Vec::new();
    // `MOU_EASE_SIZES=44,54` and `MOU_EASE_CANDIDATES=offset,filled` measure a part only
    // (the closing takes most of the four minutes).
    let listed = |name: &str| -> Option<Vec<String>> {
        let list = std::env::var(name).ok()?;
        Some(list.split(',').map(str::to_owned).collect())
    };
    let sizes: Vec<u32> = listed("MOU_EASE_SIZES").map_or(ALL_SIZES.to_vec(), |list| {
        list.iter().map(|s| s.parse().expect("a size")).collect()
    });
    let candidates: Vec<Candidate> =
        listed("MOU_EASE_CANDIDATES").map_or(Candidate::ALL.to_vec(), |list| {
            Candidate::ALL
                .into_iter()
                .filter(|c| list.iter().any(|name| name == c.name()))
                .collect()
        });
    for &size in &sizes {
        let engine = bodice_without(&[], size);
        let body = &engine.scene().body;
        assert!(body.on_form(), "the garments are traced on the form");
        let form = Form::new(body);
        let places = places(body);
        let pieces = pieces_of(&engine);
        let on_form = girths(body, form.pos);
        println!(
            "size {size}: {} vertices, mean edge {:.1} mm; bust {:.0}, waist {:.0}, hips {:.0} mm on the form",
            form.pos.len(),
            form.edge_mm,
            on_form[0],
            on_form[1],
            on_form[2]
        );

        // The fronts that must still warn, cut on the same form.
        let counters: Option<[(Engine, PieceMesh); 2]> = CHECK_SIZES.contains(&size).then(|| {
            [
                &[FRONT_WAIST_DART, FRONT_SIDE_DART][..],
                &[FRONT_SIDE_DART][..],
            ]
            .map(|without| {
                let engine = bodice_without(without, size);
                assert_eq!(engine.scene().body.positions(), form.pos, "the same body");
                let (_, front) = pieces_of(&engine)
                    .into_iter()
                    .find(|(name, _)| name == "Davanti")
                    .expect("the front");
                (engine, front)
            })
        });

        let pictures = CHECK_SIZES.contains(&size);
        let (cell_w, cell_h) = (520.0, 560.0);
        let (wide, high) = (
            cell_w * EASES_MM.len() as f64,
            cell_h * (candidates.len() * pieces.len()) as f64,
        );
        let mut svg = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{wide}\" height=\"{high}\" \
             viewBox=\"0 0 {wide} {high}\"><rect width=\"{wide}\" height=\"{high}\" fill=\"#fff\"/>\n"
        );
        let mut at_most_ease: Vec<(Candidate, Vec<Vec3A>)> = Vec::new();

        for (c, &candidate) in candidates.iter().enumerate() {
            let mut before: Option<Vec<f32>> = None;
            for (e, ease) in EASES_MM.into_iter().enumerate() {
                let (moved, unreached) = moves(&form, candidate, ease);
                let surface: Vec<Vec3A> = if ease == 0.0 {
                    form.pos.to_vec()
                } else {
                    form.pos.iter().zip(&moved).map(|(&p, &m)| p + m).collect()
                };
                // How far from the plane it was on each vertex is.
                let lift: Vec<f32> = moved
                    .iter()
                    .zip(form.normals)
                    .map(|(m, n)| m.dot(*n))
                    .collect();
                let wearable = || (0..lift.len()).filter(|&v| form.wearable[v]);
                let back_mm = before
                    .as_ref()
                    .map_or(0.0, |b| most(wearable().map(|v| b[v] - lift[v])).max(0.0));
                let after = girths(body, &surface);
                let mut row = Row {
                    size,
                    candidate,
                    ease: e,
                    folded: folded(form.topo, form.pos, &surface, &places),
                    unreached,
                    most_mm: most(wearable().map(|v| lift[v])),
                    back_mm,
                    gain_mm: [0, 1, 2].map(|k| after[k] - on_form[k]),
                    tight: Vec::new(),
                    folded_in_pieces: pieces
                        .iter()
                        .map(|(_, mesh)| folded_in(form.topo, mesh, form.pos, &surface))
                        .sum(),
                    counter: None,
                };
                for (p, (name, mesh)) in pieces.iter().enumerate() {
                    let flat = flatten(&mut job, form.topo, mesh, &surface);
                    if pictures {
                        let centre = DVec2::new(
                            cell_w * (e as f64 + 0.5),
                            cell_h * ((c * pieces.len() + p) as f64 + 0.5) + 10.0,
                        );
                        draw_piece(&mut svg, mesh, &flat, centre);
                        writeln!(
                            svg,
                            "<text x=\"{:.0}\" y=\"{:.0}\" font-family=\"sans-serif\" font-size=\"18\" \
                             text-anchor=\"middle\">{name} {size}, {} a {ease} mm: tira {:.1}%, avanza {:.1}%</text>",
                            centre.x,
                            centre.y - 0.5 * cell_h + 14.0,
                            candidate.name(),
                            100.0 * flat.tight,
                            100.0 * flat.loose
                        )
                        .expect("a string");
                    }
                    row.tight.push((name.clone(), flat.tight, flat.issue));
                }
                if let Some(counters) = &counters {
                    row.counter = Some(
                        [0, 1]
                            .map(|k| flatten(&mut job, form.topo, &counters[k].1, &surface).tight),
                    );
                }
                let gain = if ease == 0.0 {
                    "      —      ".to_owned()
                } else {
                    let full = std::f64::consts::TAU * f64::from(ease);
                    format!(
                        "{:4.2} {:4.2} {:4.2}",
                        row.gain_mm[0] / full,
                        row.gain_mm[1] / full,
                        row.gain_mm[2] / full
                    )
                };
                let tight: Vec<String> = row
                    .tight
                    .iter()
                    .map(|(name, tight, issue)| {
                        let says = match issue {
                            None => "-",
                            Some(FlattenIssue::Snug { .. }) => "Snug",
                            Some(FlattenIssue::Tight { .. }) => "Tight",
                            Some(FlattenIssue::Loose { .. }) => "Loose",
                            Some(_) => "ALTRO",
                        };
                        format!("{name} {:5.2}% {says}", 100.0 * tight)
                    })
                    .collect();
                let counter = row.counter.map_or_else(String::new, |[none, one]| {
                    format!(
                        "  no darts {:5.2}%  waist dart {:5.2}%",
                        100.0 * none,
                        100.0 * one
                    )
                });
                println!(
                    "{size} {:<8} {ease:>2} mm  folded {:7.0} mm² (armpit {:.0}, crotch {:.0}, arm {:.0}, else {:.0})  \
                     unreached {unreached:>4}  lift ≤ {:5.1}  back {:.3}  gain/2πe {gain}  {}  in pieces {:.0} mm²{counter}",
                    candidate.name(),
                    row.folded_all(),
                    row.folded[0],
                    row.folded[1],
                    row.folded[2],
                    row.folded[3],
                    row.most_mm,
                    row.back_mm,
                    tight.join("  "),
                    row.folded_in_pieces,
                );
                rows.push(row);
                if e + 1 == EASES_MM.len() {
                    at_most_ease.push((candidate, surface));
                }
                before = Some(lift);
            }
        }
        if pictures {
            svg.push_str("</svg>\n");
            let file = picture_dir().join(format!("corpetto-{size}.svg"));
            std::fs::write(&file, svg).unwrap_or_else(|e| panic!("{}: {e}", file.display()));
            let surfaces: Vec<(Candidate, &[Vec3A])> =
                at_most_ease.iter().map(|(c, s)| (*c, &s[..])).collect();
            draw_sections(body, &places, &surfaces, size);
        }
    }

    // At ease 0 every candidate is the form: the same numbers, to the bit.
    for &candidate in &candidates {
        for (a, b) in of(&rows, candidate, 0).zip(of(&rows, candidates[0], 0)) {
            assert_eq!(a.worst().to_bits(), b.worst().to_bits());
            assert_eq!(a.folded_all(), 0.0);
        }
    }

    println!("\n== Tables (\"tira\" in %: worst piece at 44 / worst piece over the nine sizes) ==");
    println!(
        "limits, untouched: note {:.0}%, warning {:.0}%",
        100.0 * TIGHT_NOTE,
        100.0 * TIGHT_LIMIT
    );
    let mut chosen: Option<Candidate> = None;
    let mut remedy: Vec<Candidate> = Vec::new();
    // The golden size, or the first measured if it was left out.
    let golden = sizes.iter().position(|&s| s == GOLDEN_SIZE).unwrap_or(0);
    for &candidate in &candidates {
        println!("-- {} --", candidate.name());
        for (e, ease) in EASES_MM.into_iter().enumerate() {
            let at_44 = of(&rows, candidate, e)
                .nth(golden)
                .expect("the golden size");
            let full = std::f64::consts::TAU * f64::from(ease);
            let gains: Vec<f64> = of(&rows, candidate, e)
                .flat_map(|r| r.gain_mm)
                .map(|g| if ease == 0.0 { 1.0 } else { g / full })
                .collect();
            println!(
                "{ease:>2} mm: tira {:5.2} / {:5.2} (front {:5.2} / {:5.2})  folded_mm2 max {:6.0} \
                 (armpit {:.0}, crotch {:.0}, arm {:.0}, else {:.0})  gain at 44 {:+.0} {:+.0} {:+.0} mm, \
                 over 2πe {:.2}–{:.2} at all sizes  unreached max {}  folded in the pieces max {:.0} mm²",
                100.0 * at_44.worst(),
                100.0 * most(of(&rows, candidate, e).map(Row::worst)),
                100.0 * at_44.front(),
                100.0 * most(of(&rows, candidate, e).map(Row::front)),
                most(of(&rows, candidate, e).map(Row::folded_all)),
                most(of(&rows, candidate, e).map(|r| r.folded[0])),
                most(of(&rows, candidate, e).map(|r| r.folded[1])),
                most(of(&rows, candidate, e).map(|r| r.folded[2])),
                most(of(&rows, candidate, e).map(|r| r.folded[3])),
                at_44.gain_mm[0],
                at_44.gain_mm[1],
                at_44.gain_mm[2],
                gains.iter().copied().fold(f64::INFINITY, f64::min),
                gains.iter().copied().fold(f64::NEG_INFINITY, f64::max),
                of(&rows, candidate, e)
                    .map(|r| r.unreached)
                    .max()
                    .unwrap_or(0),
                of(&rows, candidate, e)
                    .map(|r| r.folded_in_pieces)
                    .fold(0.0, f64::max),
            );
        }

        // The stopping rule, clause by clause.
        let nested = most(
            rows.iter()
                .filter(|r| r.candidate == candidate)
                .map(|r| r.back_mm),
        ) <= ORDER_MM;
        let girths_grow = sizes.iter().all(|&size| {
            let of_size: Vec<&Row> = rows
                .iter()
                .filter(|r| r.candidate == candidate && r.size == size)
                .collect();
            of_size
                .windows(2)
                .all(|w| (0..3).all(|k| w[1].gain_mm[k] > w[0].gain_mm[k]))
        });
        let tight_falls = sizes.iter().all(|&size| {
            let of_size: Vec<&Row> = rows
                .iter()
                .filter(|r| r.candidate == candidate && r.size == size)
                .collect();
            of_size.windows(2).all(|w| w[1].worst() <= w[0].worst())
        });
        let flat = most(
            rows.iter()
                .filter(|r| r.candidate == candidate)
                .map(Row::folded_all),
        ) == 0.0;
        // Two darts < one < none, at every ease and size of the counter-proofs; the
        // narrowest of the two gaps, in points.
        let mut order = true;
        let mut narrowest = f32::INFINITY;
        for row in rows.iter().filter(|r| r.candidate == candidate) {
            if let Some([none, one]) = row.counter {
                order &= row.front() < one && one < none;
                narrowest = narrowest.min(100.0 * (one - row.front()).min(none - one));
            }
        }
        // The remedy: what is left at 10 mm of what pulled at 0, piece that pulls most.
        let left: Vec<f32> = of(&rows, candidate, JUDGED)
            .zip(of(&rows, candidate, 0))
            .map(|(with, without)| with.worst() / without.worst())
            .collect();
        let left_most = most(left.iter().copied());
        let left_44 = left[golden];
        println!(
            "rule: nested in the ease {nested}, girths grow {girths_grow}, no fold up to 20 mm {flat}, \
             order of the counter-proofs {order} (narrowest gap {narrowest:.2} points); \"tira\" never \
             grows with the ease: {tight_falls}; at {} mm {:.0}% of the \"tira\" is left at 44, \
             {:.0}% at the worst size",
            EASES_MM[JUDGED],
            100.0 * left_44,
            100.0 * left_most
        );
        if nested && girths_grow && flat && order {
            chosen = chosen.or(Some(candidate));
        }
        if left_most <= REMEDY {
            remedy.push(candidate);
        }
    }
    println!(
        "\nstopping rule: {}",
        chosen.map_or_else(
            || "no candidate passes its three clauses".to_owned(),
            |c| format!("the simplest that passes is `{}`", c.name())
        )
    );
    if remedy.is_empty() {
        println!(
            "no candidate takes a quarter of the \"tira\" away at {} mm: ease goes in as a \
             measure, and the note must not offer it as a remedy",
            EASES_MM[JUDGED]
        );
    } else {
        let names: Vec<&str> = remedy.iter().map(|c| c.name()).collect();
        println!(
            "a quarter of the \"tira\" or more goes away at {} mm with: {}",
            EASES_MM[JUDGED],
            names.join(", ")
        );
    }
}
