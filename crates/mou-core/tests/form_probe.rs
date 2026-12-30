//! A measurement, not a check (M2-F01, M2-F06a): the pieces of the reference garments
//! flattened from the tailoring form instead of the skin, at the sizes 38, 44 and 54, and
//! with them the pieces that must still warn (D45): the front of the bodice without its
//! darts, and with the dart from the waist alone, and one that must not: its darts taken
//! up to the bust point.
//!
//! ```text
//! cargo test -p mou-core --test form_probe -- --ignored --nocapture
//! ```
//!
//! What the experiments left in the repository as checks is in `flatten_golden.rs` (M2-F06):
//! the table of the reference garments on the form, `a_front_without_darts_is_tight` and
//! `a_front_with_the_waist_dart_alone_is_snug_at_least`. Since M2-F06 the garments are
//! traced on the form: the tables of `docs/DECISIONS.md` up to M2-F06c were measured with
//! the garments traced on the skin, and differ from what this prints by 0.25 points at most.
//!
//! Three surfaces for every piece:
//!
//! - `skin`: the lines of the document with `form` 0, positions of the skin;
//! - `form R<radius>`: the same lines and piece meshes, positions of the form;
//! - `scene`: what the engine flattens for the document as it is (`form` 1): lines drawn on
//!   the working surface of the scene and its positions. The skin again until the scene
//!   knows the form (M2-F04).
//!
//! `MOU_FORM_RADII=0,120` measures the form with those radii of the template instead of
//! the constant (0: the hull of the sections alone); `MOU_FORM_PICTURES=<dir>` writes the
//! flat pieces, one column for each surface, in `<dir>/<garment>-<size>-pelle-forma.svg`.
//!
//! Two experiments on what decides "a dart is wanted here" (M2-F06b), printed for each
//! piece and surface after its numbers; neither passes the calibration of D45
//! (`docs/DECISIONS.md`, "M2-F06b"):
//!
//! - the curvature left in the piece: the angle defects of the body in windows on the
//!   table, alone and less the curvature of the pattern with its darts sewn, and inside
//!   the rectangles of threads that lie whole within the piece (the formula of Hazzidakis:
//!   a quarter of it is the shear the weave has to take);
//! - the inside laid as a cloth lies, its rim where it is ([`cloth_inside`]), and how much
//!   it pulls along the threads then.
//!
//! A third experiment (M2-F06c): `MOU_BUST_ROUND=b20,h30` adds, for each item, the form with
//! the tip of the breasts rounded ([`round_bust`]): the vertices within that many
//! millimetres of the bust point put back as a plate (`b`) or a membrane (`h`) on the rim
//! they had. It does not pass either: a cap that keeps its rim keeps its curvature
//! (Gauss–Bonnet).
//!
//! The cases are the reference garments, the front of the bodice without its darts, with
//! the waist dart alone and with both darts taken up to the bust point; a second test does
//! the same for a hemisphere.
//!
//! It prints, for each piece and surface: how much it pulls and how much fabric it has to
//! spare (the numbers of the warning, D45: the fabric as a sheet), the unsigned stretch
//! reached by the worst 4 cm² (the number of M2-T15, to compare with the tables of
//! `docs/DECISIONS.md`), and the same two numbers along the threads (M2-F06a,
//! `mou_pattern::flatten::checks::weave_tight`), with the shear.

/// The pieces made by hand of the tests of the flattening: the hemisphere.
#[path = "../../mou-pattern/tests/flatten_common/mod.rs"]
mod flatten_common;
#[allow(dead_code)]
#[path = "../examples/make_golden.rs"]
mod make_golden;

use glam::{DVec2, DVec3, Vec3A};
use make_golden::{CHECK_SIZES, GOLDEN_SIZE, Garment, apply_size, golden_dir, replay};
use mou_core::scene::anchor;
use mou_core::{Document, Edit, EditLabel, Engine, LandmarkKey};
use mou_math::Ray;
use mou_mesh::body::{FORM_BRIDGE_RADIUS_MM, FormStencil, FormWorkspace, apply_form_with_radius};
use mou_pattern::flatten::checks::{SLIVER_HEIGHT_MM, STRAIN_PATCH_MM2, weave_loose, weave_tight};
use mou_pattern::flatten::distortion::{stretch, weave};
use mou_pattern::flatten::{FlatPiece, FlattenJob};
use mou_pattern::piece::{PieceMesh, PieceWorkspace, RimKind, extract};

/// Area of the worst fabric the number of M2-T15 was read on, mm².
const OLD_PATCH_MM2: f64 = 400.0;

fn document(garment: Garment) -> Document {
    let path = golden_dir().join(garment.dir()).join("project.json");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// The lines of the bodice, in the order the recipe draws them, that are the two darts of
/// the front: from the waist and from the side seam.
const FRONT_WAIST_DART: usize = 7;
const FRONT_SIDE_DART: usize = 8;

/// What is flattened: a reference garment, or the bodice with some of its darts left out
/// (the pieces that must still warn, D45).
#[derive(Debug, Clone, Copy, PartialEq)]
enum Case {
    Golden(Garment),
    /// The bodice without the front darts.
    NoFrontDarts,
    /// The bodice with the front dart from the waist alone.
    WaistDartOnly,
    /// The bodice with its two front darts taken up to `TO_APEX_MM` from the bust point.
    DartsToApex,
}

/// How far from the bust point the darts of [`Case::DartsToApex`] stop, mm: as near as two
/// lines that must not meet can be.
const TO_APEX_MM: f32 = 1.0;

impl Case {
    const ALL: [Self; 5] = [
        Self::Golden(Garment::Skirt),
        Self::Golden(Garment::Bodice),
        Self::NoFrontDarts,
        Self::WaistDartOnly,
        Self::DartsToApex,
    ];

    fn garment(self) -> Garment {
        match self {
            Self::Golden(garment) => garment,
            Self::NoFrontDarts | Self::WaistDartOnly | Self::DartsToApex => Garment::Bodice,
        }
    }

    /// The lines of the garment that are left out.
    fn without(self) -> &'static [usize] {
        match self {
            Self::Golden(_) | Self::DartsToApex => &[],
            Self::NoFrontDarts => &[FRONT_WAIST_DART, FRONT_SIDE_DART],
            Self::WaistDartOnly => &[FRONT_SIDE_DART],
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Golden(Garment::Skirt) => "gonna",
            Self::Golden(Garment::Bodice) => "corpetto",
            Self::NoFrontDarts => "corpetto-senza-pince",
            Self::WaistDartOnly => "corpetto-pince-vita",
            Self::DartsToApex => "corpetto-pince-al-seno",
        }
    }
}

/// The garment of `case` at `size`; with `form`, that amount of tailoring form instead of
/// the one of the document.
fn garment_at(case: Case, size: u32, form: Option<f32>) -> Engine {
    let mut engine = Engine::new();
    let mut doc = document(case.garment());
    if let Some(amount) = form {
        doc.avatar.form = amount;
    }
    replay(&mut engine, &doc);
    for &line in case.without() {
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
    if case == Case::DartsToApex {
        // The tip of each dart goes where a ray from the front meets the body, on the way
        // from the tip to the bust point and `TO_APEX_MM` short of it (the two at a right
        // angle or so: they do not meet).
        engine.update_graph();
        let body = &engine.scene().body;
        let apex = body.landmark(LandmarkKey::BustApexL);
        let surface = body.surface();
        let tips = [FRONT_WAIST_DART, FRONT_SIDE_DART].map(|line| {
            let tip = doc.lines.curve_at(line).nodes[1];
            let at = doc.lines.node(tip).expect("a node of the dart");
            let from = body
                .surface_point(at)
                .expect("an anchor of the body")
                .position(surface.topo, surface.pos);
            let short = apex + TO_APEX_MM * (from - apex).normalize();
            let ray = Ray::new(Vec3A::new(short.x, short.y, 1000.0), Vec3A::NEG_Z);
            let hit = body.raycast(&ray, f32::INFINITY).expect("the bust");
            (tip, anchor(hit.point))
        });
        for (id, at) in tips {
            engine
                .apply_line_edit(Edit::MoveNode { id, at }, None, EditLabel::MoveNode)
                .expect("a node of the garment");
        }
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

/// The unsigned stretch reached by the `OLD_PATCH_MM2` of the piece that have most of it.
fn old_stretch(mesh: &PieceMesh, pos: &[DVec3], sigma: &[[f32; 2]]) -> f64 {
    let mut worst: Vec<(f64, f64)> = Vec::new();
    for (t, s) in mesh.topo.triangles().iter().zip(sigma) {
        let p = t.map(|v| pos[v as usize]);
        let twice = (p[1] - p[0]).cross(p[2] - p[0]).length();
        let longest = (0..3)
            .map(|k| p[k].distance(p[(k + 1) % 3]))
            .fold(0.0, f64::max);
        if twice / longest < SLIVER_HEIGHT_MM {
            continue;
        }
        let stretch = f64::from((s[0] - 1.0).max(1.0 - s[1]));
        worst.push((stretch, 0.5 * twice));
    }
    worst.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut area = 0.0;
    for (stretch, a) in worst {
        area += a;
        if area >= OLD_PATCH_MM2 {
            return stretch;
        }
    }
    0.0
}

/// How the tip of a breast is rounded (M2-F06c, an experiment).
#[derive(Debug, Clone, Copy, PartialEq)]
enum Fill {
    /// Every vertex at the mean of its neighbours: a membrane on the rim of the cap.
    Harmonic,
    /// The mean of its neighbours as near as can be to each vertex, on the cap and on
    /// the ring around it: a plate that leaves the rim in the direction the body has.
    Biharmonic,
}

/// What rounding the tip of the left breast did.
#[derive(Debug, Clone, Copy, Default)]
struct Rounded {
    /// Vertices of the cap.
    vertices: usize,
    /// How far the bust point went, mm, and how much of it under the surface it was on
    /// (along its normal there, inwards).
    moved_mm: f32,
    lowered_mm: f32,
    /// The farthest any vertex went, mm.
    most_mm: f32,
    /// Curvature of the vertices within 20 mm of the bust point, before and after, sr,
    /// and the sharpest vertex among them after.
    within_before: f64,
    within_after: f64,
    sharpest_after: f64,
}

/// The vertices within `radius` of the landmark `key` along the edges of the neutral body:
/// the same vertices at every size.
fn cap_vertices(
    body: &mou_core::BodyScene,
    key: mou_mesh::body::LandmarkKey,
    radius: f32,
) -> Vec<u32> {
    use mou_mesh::VertexId;
    let asset = body.asset();
    let (topo, neutral) = (&asset.topology, &asset.neutral);
    let at = asset.refs.landmark(key).expect("a bust point");
    let apex = at.position(topo, neutral);
    let mut far = vec![f32::INFINITY; neutral.len()];
    let mut open: Vec<u32> = Vec::new();
    for &v in &topo.triangles()[at.face.0 as usize] {
        far[v as usize] = neutral[v as usize].distance(apex);
        open.push(v);
    }
    // Dijkstra, the plain way: the nearest open vertex each time.
    let mut cap = Vec::new();
    while let Some(k) =
        (0..open.len()).min_by(|&a, &b| far[open[a] as usize].total_cmp(&far[open[b] as usize]))
    {
        let v = open.swap_remove(k);
        if far[v as usize] > radius {
            break;
        }
        cap.push(v);
        for w in topo.neighbors(VertexId(v)) {
            let through = far[v as usize] + neutral[v as usize].distance(neutral[w.0 as usize]);
            if through < far[w.0 as usize] {
                if far[w.0 as usize] == f32::INFINITY {
                    open.push(w.0);
                }
                far[w.0 as usize] = through;
            }
        }
    }
    cap.sort_unstable();
    cap
}

/// The angle defect of vertex `v` of the body, `2π − Σ angles`: its curvature, sr.
fn defect(topo: &mou_mesh::Topology, pos: &[Vec3A], v: u32) -> f64 {
    use mou_mesh::VertexId;
    let at = pos[v as usize].as_dvec3();
    let around: Vec<DVec3> = topo
        .neighbors(VertexId(v))
        .map(|w| pos[w.0 as usize].as_dvec3() - at)
        .collect();
    let mut sum = 0.0;
    for k in 0..around.len() {
        let (a, b) = (around[k], around[(k + 1) % around.len()]);
        sum += a.cross(b).length().atan2(a.dot(b));
    }
    std::f64::consts::TAU - sum
}

/// The surface `positions` with the tips of both breasts rounded: the vertices within
/// `radius` of each bust point (on the neutral body, along its edges) are put back as a
/// smooth cap on the rim they had. Everything else stays, to the bit.
// One system, set up and solved in place.
#[allow(clippy::too_many_lines)]
fn round_bust(
    body: &mou_core::BodyScene,
    positions: &[Vec3A],
    radius: f32,
    fill: Fill,
) -> (Vec<Vec3A>, Rounded) {
    use mou_mesh::VertexId;
    use mou_mesh::body::LandmarkKey as BustKey;
    let topo = body.topology();
    let mut out = positions.to_vec();
    let mut stats = Rounded::default();
    for key in [BustKey::BustApexL, BustKey::BustApexR] {
        let cap = cap_vertices(body, key, radius);
        let m = cap.len();
        let mut slot = vec![usize::MAX; positions.len()];
        for (k, &v) in cap.iter().enumerate() {
            slot[v as usize] = k;
        }
        // The rows of the Laplacian that are asked to vanish: those of the cap, and for a
        // plate those of the ring around it too.
        let mut rows: Vec<u32> = cap.clone();
        if fill == Fill::Biharmonic {
            for &v in &cap {
                for w in topo.neighbors(VertexId(v)) {
                    if slot[w.0 as usize] == usize::MAX && !rows.contains(&w.0) {
                        rows.push(w.0);
                    }
                }
            }
        }
        // Each row: the vertex less the mean of its neighbours. Columns of the cap on the
        // left, what is held on the right.
        let mut a = vec![0.0_f64; rows.len() * m];
        let mut rhs = vec![DVec3::ZERO; rows.len()];
        for (r, &v) in rows.iter().enumerate() {
            let degree =
                f64::from(u32::try_from(topo.neighbors(VertexId(v)).count()).expect("few"));
            let mut put = |w: u32, value: f64| {
                if slot[w as usize] == usize::MAX {
                    rhs[r] -= value * positions[w as usize].as_dvec3();
                } else {
                    a[r * m + slot[w as usize]] += value;
                }
            };
            put(v, 1.0);
            for w in topo.neighbors(VertexId(v)) {
                put(w.0, -1.0 / degree);
            }
        }
        // Least squares (for a membrane the system is square and this is its solution).
        let mut normal = vec![0.0_f64; m * m];
        let mut right = vec![DVec3::ZERO; m];
        for r in 0..rows.len() {
            for i in 0..m {
                let ai = a[r * m + i];
                if ai == 0.0 {
                    continue;
                }
                right[i] += ai * rhs[r];
                for j in 0..m {
                    normal[i * m + j] += ai * a[r * m + j];
                }
            }
        }
        // Cholesky.
        for j in 0..m {
            for k in 0..j {
                let l = normal[j * m + k];
                if l != 0.0 {
                    for i in j..m {
                        normal[i * m + j] -= normal[i * m + k] * l;
                    }
                }
            }
            let root = normal[j * m + j].sqrt();
            assert!(root > 0.0, "the cap hangs together");
            for i in j..m {
                normal[i * m + j] /= root;
            }
        }
        for i in 0..m {
            for k in 0..i {
                let l = normal[i * m + k];
                right[i] = right[i] - l * right[k];
            }
            right[i] /= normal[i * m + i];
        }
        for i in (0..m).rev() {
            for k in i + 1..m {
                let l = normal[k * m + i];
                right[i] = right[i] - l * right[k];
            }
            right[i] /= normal[i * m + i];
        }
        for (k, &v) in cap.iter().enumerate() {
            out[v as usize] = right[k].as_vec3a();
        }
        if key == BustKey::BustApexL {
            let at = body.asset().refs.landmark(key).expect("a bust point");
            let (before, after) = (at.position(topo, positions), at.position(topo, &out));
            let outwards = topo.triangles()[at.face.0 as usize]
                .iter()
                .fold(Vec3A::ZERO, |sum, &v| sum + body.normals()[v as usize])
                .normalize();
            let near = |pos: &[Vec3A], centre: Vec3A| -> Vec<f64> {
                (0..pos.len())
                    .filter(|&v| pos[v].distance(centre) < 20.0)
                    .map(|v| defect(topo, pos, u32::try_from(v).expect("few vertices")))
                    .collect()
            };
            let (was, is) = (near(positions, before), near(&out, after));
            stats = Rounded {
                vertices: m,
                moved_mm: before.distance(after),
                lowered_mm: (before - after).dot(outwards),
                most_mm: cap
                    .iter()
                    .map(|&v| positions[v as usize].distance(out[v as usize]))
                    .fold(0.0, f32::max),
                within_before: was.iter().sum(),
                within_after: is.iter().sum(),
                sharpest_after: is.iter().copied().fold(0.0, f64::max),
            };
        }
    }
    (out, stats)
}

/// The numbers of the weave (M2-F06a), computed here from the triangles in the plainest
/// way: means over the 25 cm² that have most, slivers left out.
struct WeaveNumbers {
    /// How much shorter than the body the weave is: a thread, or the bias beyond the shear
    /// that is free.
    tight: f64,
    /// How much longer.
    loose: f64,
    /// The part of `tight` that is threads alone: as if the shear were free without limit.
    threads: f64,
    /// The shear, degrees: over the 25 cm² that have most of it, and the largest of any
    /// triangle.
    shear: [f64; 2],
}

/// Mean of the values over the `STRAIN_PATCH_MM2` that have most, weighted by area:
/// `(value, area)` per face.
fn patch_mean(mut faces: Vec<(f64, f64)>) -> f64 {
    let total: f64 = faces.iter().map(|f| f.1).sum();
    let patch = STRAIN_PATCH_MM2.min(total);
    faces.sort_by(|a, b| b.0.total_cmp(&a.0));
    let (mut left, mut sum) = (patch, 0.0);
    for (value, area) in faces {
        let part = area.min(left);
        sum += value * part;
        left -= part;
    }
    if patch > 0.0 { sum / patch } else { 0.0 }
}

fn weave_numbers(mesh: &PieceMesh, pos: &[DVec3], flat: &FlatPiece) -> WeaveNumbers {
    let (mut tight, mut loose, mut threads, mut shear) = (vec![], vec![], vec![], vec![]);
    let mut most = 0.0_f64;
    for t in mesh.topo.triangles() {
        let p = t.map(|v| pos[v as usize]);
        let twice = (p[1] - p[0]).cross(p[2] - p[0]).length();
        let longest = (0..3)
            .map(|k| p[k].distance(p[(k + 1) % 3]))
            .fold(0.0, f64::max);
        if !(twice > 0.0 && twice / longest >= SLIVER_HEIGHT_MM) {
            continue;
        }
        let Some(w) = weave(p, t.map(|v| flat.uv[v as usize])) else {
            continue;
        };
        let area = 0.5 * twice;
        tight.push((weave_tight(w), area));
        loose.push((weave_loose(w), area));
        let longer = w.thread[0].max(w.thread[1]);
        threads.push(((1.0 - 1.0 / longer).max(0.0), area));
        let angle = w.shear_angle().to_degrees();
        shear.push((angle, area));
        most = most.max(angle);
    }
    WeaveNumbers {
        tight: patch_mean(tight),
        loose: patch_mean(loose),
        threads: patch_mean(threads),
        shear: [patch_mean(shear), most],
    }
}

/// Radii of the windows the curvature is added up in, mm, on the table.
const WINDOWS_MM: [f64; 5] = [20.0, 30.0, 40.0, 50.0, 70.0];

/// Half the width of the edge of a soft window, mm: about an edge of the mesh, so that a
/// vertex does not come into a window all at once.
const WINDOW_TAPER_MM: f64 = 10.0;

/// The curvature left in a piece (M2-F06b, an experiment): what the weave has to take up
/// by shearing, window by window.
///
/// - `body`: per vertex inside the piece, the angle defect on the body, `2π − Σ angles`:
///   the Gaussian curvature around it (Gauss–Bonnet). 0 on the rim.
/// - `left`: the same, less the curvature of the pattern with its darts sewn. Per vertex,
///   `Σ angles on the table − Σ angles on the body`: the defect of the body inside the
///   piece (the table has none), and on the rim, tips and lips of the darts included, how
///   much more the rim turns on the table than on the body. A dart that opens by `α` gives
///   its tip `−α`. Over the whole piece it adds up to zero (the angles of a triangle add up
///   to π on both).
struct Curvature {
    body: Vec<f64>,
    left: Vec<f64>,
    /// Per vertex, its neighbours.
    next: Vec<Vec<u32>>,
}

/// The angle at `p[0]` of the triangle `p`.
fn corner(p: [DVec3; 3]) -> f64 {
    let (a, b) = (p[1] - p[0], p[2] - p[0]);
    a.cross(b).length().atan2(a.dot(b))
}

impl Curvature {
    fn new(mesh: &PieceMesh, pos: &[DVec3], uv: &[DVec2]) -> Self {
        use std::f64::consts::TAU;
        let n = pos.len();
        let mut on_body = vec![0.0; n];
        let mut next = vec![Vec::new(); n];
        for t in mesh.topo.triangles() {
            for k in 0..3 {
                let (v, a, b) = (t[k], t[(k + 1) % 3], t[(k + 2) % 3]);
                let angle = corner([v, a, b].map(|v| pos[v as usize]));
                if angle.is_finite() {
                    on_body[v as usize] += angle;
                }
                for other in [a, b] {
                    if !next[v as usize].contains(&other) {
                        next[v as usize].push(other);
                    }
                }
            }
        }
        // On the table: a full turn inside; on the rim the angle of the outline, read off
        // the outline itself (counter-clockwise), which no sliver can spoil, and taken
        // within half a turn of the angle on the body: the lips of a dart that lie closed
        // side by side make a full turn, not none.
        let mut on_table = vec![TAU; n];
        let mut inside = vec![true; n];
        let rim = &mesh.rim;
        for (k, &v) in rim.iter().enumerate() {
            let v = v as usize;
            let before = uv[rim[(k + rim.len() - 1) % rim.len()] as usize] - uv[v];
            let after = uv[rim[(k + 1) % rim.len()] as usize] - uv[v];
            let angle = after.perp_dot(before).atan2(after.dot(before));
            on_table[v] = angle + TAU * ((on_body[v] - angle) / TAU).round();
            inside[v] = false;
        }
        let left: Vec<f64> = on_table.iter().zip(&on_body).map(|(t, b)| t - b).collect();
        let body = left
            .iter()
            .zip(&inside)
            .map(|(&d, &inside)| if inside { d } else { 0.0 })
            .collect();
        Self { body, left, next }
    }

    /// Over the windows of radius `radius` on the table, one around each vertex, each the
    /// vertices that can be reached from its centre without leaving it (the two sides of
    /// an open dart are one window only around its tip), steradians:
    /// the most positive curvature of the body alone (`Σ max(0, body)`), the largest and the
    /// smallest of its net curvature, the largest and the smallest of what is left.
    fn windows(&self, uv: &[DVec2], radius: f64, taper: f64) -> [f64; 5] {
        let n = uv.len();
        let mut out = [0.0_f64; 5];
        let mut seen = vec![u32::MAX; n];
        let mut queue = Vec::new();
        for centre in 0..n {
            let stamp = u32::try_from(centre).expect("few vertices");
            queue.clear();
            queue.push(stamp);
            seen[centre] = stamp;
            let (mut positive, mut net, mut left) = (0.0, 0.0, 0.0);
            let mut at = 0;
            while at < queue.len() {
                let v = queue[at] as usize;
                at += 1;
                // All of a vertex up to `radius − taper`, none of it from `radius + taper`.
                let weight = if taper > 0.0 {
                    ((radius + taper - uv[v].distance(uv[centre])) / (2.0 * taper)).clamp(0.0, 1.0)
                } else {
                    1.0
                };
                positive += weight * self.body[v].max(0.0);
                net += weight * self.body[v];
                left += weight * self.left[v];
                for &w in &self.next[v] {
                    let w = w as usize;
                    if seen[w] != stamp && uv[w].distance(uv[centre]) <= radius + taper {
                        seen[w] = stamp;
                        queue.push(u32::try_from(w).expect("few vertices"));
                    }
                }
            }
            out[0] = out[0].max(positive);
            out[1] = out[1].max(net);
            out[2] = out[2].min(net);
            out[3] = out[3].max(left);
            out[4] = out[4].min(left);
        }
        out
    }
}

/// How the inside of a piece is laid as a cloth lies (M2-F06b, an experiment).
#[derive(Debug, Clone, Copy)]
struct Cloth {
    /// The shear that is free, degrees.
    shear_deg: f64,
    /// The least factor of a thread, table to body, that is free: 1 if a thread must keep
    /// its length, less if fabric to spare along a thread costs nothing down to there.
    slack: f64,
    /// Steps, at most.
    steps: u32,
}

/// The inside of the flattening `uv` laid again as a woven cloth would lie, its rim where
/// it is: the pattern that is printed does not change, only where the fabric inside goes.
///
/// The steps are those of the rigid flattening (Sorkine and Alexa, "As-rigid-as-possible
/// surface modeling", 2007; Liu et al., "A local/global approach to mesh parameterization",
/// 2008) with another local step. Local: on each triangle the map table → body is replaced
/// by the nearest one a weave allows: weft and warp in their directions, of their own
/// length (or shorter, down to `slack`), the angle between them free within `shear_deg` of
/// a right angle and no further. Global: the inside vertices go where the triangles are,
/// in the least squares weighted by area, as near as can be to the inverses of those maps:
/// one system with the matrix of the cotangents, the rim held. Each step makes
/// `Σ area · ‖J − J*‖²` smaller, so the steps settle.
///
/// Returns the vertices on the table and the steps taken.
// The letters are those of the formulas; the steps read best in one piece.
#[allow(clippy::many_single_char_names, clippy::too_many_lines)]
fn cloth_inside(mesh: &PieceMesh, pos: &[DVec3], uv: &[DVec2], cloth: Cloth) -> (Vec<DVec2>, u32) {
    let n = pos.len();
    let tris = mesh.topo.triangles();
    // Per triangle: its area and the gradients, in its own plane, of the three functions
    // that are 1 at a corner and 0 at the others.
    let mut frames: Vec<(f64, [DVec2; 3])> = Vec::with_capacity(tris.len());
    for t in tris {
        let p = t.map(|v| pos[v as usize]);
        let (e1, e2) = (p[1] - p[0], p[2] - p[0]);
        let twice = e1.cross(e2).length();
        let x1 = e1.length();
        if !(twice > 0.0 && x1 > 0.0 && twice.is_finite()) {
            frames.push((0.0, [DVec2::ZERO; 3]));
            continue;
        }
        let flat = [
            DVec2::ZERO,
            DVec2::new(x1, 0.0),
            DVec2::new(e1.dot(e2) / x1, twice / x1),
        ];
        let gradient = |i: usize| (flat[(i + 2) % 3] - flat[(i + 1) % 3]).perp() / twice;
        frames.push((0.5 * twice, [gradient(0), gradient(1), gradient(2)]));
    }
    // The inside vertices, numbered; the matrix of the global step among them.
    let mut slot = vec![usize::MAX; n];
    let mut inner = Vec::new();
    {
        let mut on_rim = vec![false; n];
        for &v in &mesh.rim {
            on_rim[v as usize] = true;
        }
        for v in 0..n {
            if !on_rim[v] {
                slot[v] = inner.len();
                inner.push(v);
            }
        }
    }
    let m = inner.len();
    if m == 0 {
        return (uv.to_vec(), 0);
    }
    let mut matrix = vec![0.0; m * m];
    for (t, (area, g)) in tris.iter().zip(&frames) {
        for i in 0..3 {
            let row = slot[t[i] as usize];
            if row == usize::MAX {
                continue;
            }
            for j in 0..3 {
                let column = slot[t[j] as usize];
                if column != usize::MAX {
                    matrix[row * m + column] += area * g[i].dot(g[j]);
                }
            }
        }
    }
    // Cholesky, in place: the lower triangle.
    for j in 0..m {
        for k in 0..j {
            let l = matrix[j * m + k];
            if l != 0.0 {
                for i in j..m {
                    matrix[i * m + j] -= matrix[i * m + k] * l;
                }
            }
        }
        let pivot = matrix[j * m + j];
        assert!(pivot > 0.0, "the inside of the piece hangs together");
        let root = pivot.sqrt();
        for i in j..m {
            matrix[i * m + j] /= root;
        }
    }
    let solve = |rhs: &mut [f64]| {
        for i in 0..m {
            for k in 0..i {
                rhs[i] -= matrix[i * m + k] * rhs[k];
            }
            rhs[i] /= matrix[i * m + i];
        }
        for i in (0..m).rev() {
            for k in i + 1..m {
                rhs[i] -= matrix[k * m + i] * rhs[k];
            }
            rhs[i] /= matrix[i * m + i];
        }
    };
    let sin_free = cloth.shear_deg.to_radians().sin();
    let mut at = uv.to_vec();
    let mut right = [vec![0.0; m], vec![0.0; m]];
    let mut steps = 0;
    while steps < cloth.steps {
        steps += 1;
        for side in &mut right {
            side.fill(0.0);
        }
        for (t, (area, g)) in tris.iter().zip(&frames) {
            if *area == 0.0 {
                continue;
            }
            // J: plane of the triangle → table, rows `u` and `v`.
            let q = t.map(|v| at[v as usize]);
            let row_u = q[0].x * g[0] + q[1].x * g[1] + q[2].x * g[2];
            let row_v = q[0].y * g[0] + q[1].y * g[1] + q[2].y * g[2];
            let det = row_u.perp_dot(row_v);
            // Local step. Weft and warp on the body: the columns of J⁻¹.
            let target = if det > 0.0 && det.is_finite() {
                let weft = DVec2::new(row_v.y, -row_v.x) / det;
                let warp = DVec2::new(-row_u.y, row_u.x) / det;
                let (a, b) = (weft.length(), warp.length());
                let (mut weft, mut warp) = (weft / a, warp / b);
                // The sine of the shear, positive where the threads have closed on each
                // other; beyond what is free, each thread turns back by half of what is
                // too much (the warp is counter-clockwise from the weft).
                let shear = weft.dot(warp);
                if shear.abs() > sin_free {
                    let excess = 0.5 * (shear.abs().min(1.0).asin() - cloth.shear_deg.to_radians());
                    let turn = DVec2::from_angle(excess * shear.signum());
                    warp = turn.rotate(warp);
                    weft = DVec2::new(turn.x, -turn.y).rotate(weft);
                    assert!((weft.dot(warp).abs() - sin_free).abs() < 1e-9);
                }
                let weft = a.clamp(cloth.slack, 1.0) * weft;
                let warp = b.clamp(cloth.slack, 1.0) * warp;
                // The inverse of the matrix with columns weft and warp.
                let d = weft.perp_dot(warp);
                Some([
                    DVec2::new(warp.y, -warp.x) / d,
                    DVec2::new(-weft.y, weft.x) / d,
                ])
            } else {
                None
            };
            // A triangle turned over asks for nothing but to be where it was rigid.
            let [goal_u, goal_v] = target.unwrap_or([DVec2::X, DVec2::Y]);
            for i in 0..3 {
                let row = slot[t[i] as usize];
                if row != usize::MAX {
                    right[0][row] += area * goal_u.dot(g[i]);
                    right[1][row] += area * goal_v.dot(g[i]);
                }
            }
            // What the rim holds goes to the right-hand side.
            for j in 0..3 {
                if slot[t[j] as usize] != usize::MAX {
                    continue;
                }
                for i in 0..3 {
                    let row = slot[t[i] as usize];
                    if row != usize::MAX {
                        let weight = area * g[i].dot(g[j]);
                        right[0][row] -= weight * q[j].x;
                        right[1][row] -= weight * q[j].y;
                    }
                }
            }
        }
        solve(&mut right[0]);
        solve(&mut right[1]);
        let mut moved = 0.0_f64;
        for (k, &v) in inner.iter().enumerate() {
            let new = DVec2::new(right[0][k], right[1][k]);
            moved = moved.max(new.distance(at[v]));
            at[v] = new;
        }
        if moved < 1e-4 {
            break;
        }
    }
    (at, steps)
}

/// Prints the numbers of the piece with its inside laid as a cloth lies, for a few cloths.
fn print_cloth(label: &str, mesh: &PieceMesh, pos: &[DVec3], flat: &FlatPiece) {
    let all = std::env::var_os("MOU_CLOTHS").is_some();
    for (name, cloth) in [
        (
            "threads keep their length, shear 10°",
            Cloth {
                shear_deg: 10.0,
                slack: 1.0,
                steps: 1000,
            },
        ),
        (
            "threads keep their length, shear 15°",
            Cloth {
                shear_deg: 15.0,
                slack: 1.0,
                steps: 1000,
            },
        ),
        (
            "threads may be 10% to spare, shear 10°",
            Cloth {
                shear_deg: 10.0,
                slack: 0.9,
                steps: 1000,
            },
        ),
    ]
    .into_iter()
    .take(if all { 3 } else { 1 })
    {
        let (uv, steps) = cloth_inside(mesh, pos, &flat.uv, cloth);
        let laid = FlatPiece {
            uv,
            ..FlatPiece::default()
        };
        let w = weave_numbers(mesh, pos, &laid);
        let (mut sheet, mut turned) = (Vec::new(), 0);
        for t in mesh.topo.triangles() {
            let p = t.map(|v| pos[v as usize]);
            let twice = (p[1] - p[0]).cross(p[2] - p[0]).length();
            let longest = (0..3)
                .map(|k| p[k].distance(p[(k + 1) % 3]))
                .fold(0.0, f64::max);
            if !(twice > 0.0 && twice / longest >= SLIVER_HEIGHT_MM) {
                continue;
            }
            if let Some(s) = stretch(p, t.map(|v| laid.uv[v as usize])) {
                turned += u32::from(s.flipped);
                sheet.push(((1.0 - s.sigma[1]).max(0.0), 0.5 * twice));
            }
        }
        println!(
            "{label} cloth ({name}): weave tight {:5.2}% (threads {:5.2}%)  loose {:5.2}%  sheet tight {:5.2}%  shear {:4.1}° (max {:4.1}°)  {steps} steps, {turned} turned over",
            100.0 * w.tight,
            100.0 * w.threads,
            100.0 * w.loose,
            100.0 * patch_mean(sheet),
            w.shear[0],
            w.shear[1],
        );
    }
}

/// Side of the cells the rectangles of threads are made of, mm: about an edge of the mesh.
const CELL_MM: f64 = 10.0;

/// Whether the segment `a b` has a point in the closed box from `low` to `high`.
fn crosses(a: DVec2, b: DVec2, low: DVec2, high: DVec2) -> bool {
    // Liang–Barsky: the part of the segment inside the four half-planes.
    let (mut from, mut to) = (0.0_f64, 1.0_f64);
    let d = b - a;
    for (step, start, low, high) in [(d.x, a.x, low.x, high.x), (d.y, a.y, low.y, high.y)] {
        if step == 0.0 {
            if start < low || start > high {
                return false;
            }
        } else {
            let (t0, t1) = ((low - start) / step, (high - start) / step);
            from = from.max(t0.min(t1));
            to = to.min(t0.max(t1));
        }
    }
    from <= to
}

impl Curvature {
    /// The curvature of the body inside the rectangles of threads (sides along weft and
    /// warp, on the table) that lie whole within the piece: no point of the rim inside,
    /// lips and tips of the darts included. The largest and the smallest, steradians, and
    /// the rectangle of the largest (corners, mm).
    ///
    /// By the formula of Hazzidakis the curvature inside such a rectangle is the sum of
    /// what its four angles differ from a right angle by, on the body: a weave whose threads
    /// keep their length shears by a quarter of it at least.
    ///
    /// Only rectangles with both sides of `least_side_mm` or more: a bump smaller than that
    /// (the body has a nipple of 2 mm) the fabric does not follow, it passes over it.
    ///
    /// The table is cut in cells of `CELL_MM`; a vertex gives its curvature to the four
    /// cells around it (bilinear), and the rectangles are those made of cells that no edge
    /// of the rim touches.
    // Cells of a table a few hundred millimetres wide.
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss,
        clippy::too_many_lines
    )]
    fn rectangles(
        &self,
        mesh: &PieceMesh,
        uv: &[DVec2],
        least_side_mm: f64,
    ) -> (f64, f64, [DVec2; 2]) {
        let least_cells = (least_side_mm / CELL_MM).round().max(1.0) as usize;
        let low = uv.iter().copied().fold(DVec2::INFINITY, DVec2::min) - DVec2::splat(CELL_MM);
        let high = uv.iter().copied().fold(DVec2::NEG_INFINITY, DVec2::max) + DVec2::splat(CELL_MM);
        let size = ((high - low) / CELL_MM).ceil();
        let (wide, tall) = (size.x as usize, size.y as usize);
        let cell = |i: usize, j: usize| i + wide * j;
        // The curvature of each cell: cell `(i, j)` has its centre at `low + (i + ½, j + ½)`.
        let mut inside = vec![0.0; wide * tall];
        for (v, &at) in uv.iter().enumerate() {
            let g = (at - low) / CELL_MM - DVec2::splat(0.5);
            let (i, j) = (g.x.floor(), g.y.floor());
            let (fx, fy) = (g.x - i, g.y - j);
            let (i, j) = (i as usize, j as usize);
            for (di, dj, w) in [
                (0, 0, (1.0 - fx) * (1.0 - fy)),
                (1, 0, fx * (1.0 - fy)),
                (0, 1, (1.0 - fx) * fy),
                (1, 1, fx * fy),
            ] {
                inside[cell(i + di, j + dj)] += w * self.body[v];
            }
        }
        // The cells the rim touches, and those outside it (flooded from the border).
        let mut out = vec![false; wide * tall];
        let rim = &mesh.rim;
        for k in 0..rim.len() {
            let (a, b) = (uv[rim[k] as usize], uv[rim[(k + 1) % rim.len()] as usize]);
            let (i0, i1) = (a.x.min(b.x), a.x.max(b.x));
            let (j0, j1) = (a.y.min(b.y), a.y.max(b.y));
            let index = |x: f64, o: f64| ((x - o) / CELL_MM).floor() as usize;
            for j in index(j0, low.y)..=index(j1, low.y) {
                for i in index(i0, low.x)..=index(i1, low.x) {
                    let corner = low + CELL_MM * DVec2::new(i as f64, j as f64);
                    if crosses(a, b, corner, corner + DVec2::splat(CELL_MM)) {
                        out[cell(i, j)] = true;
                    }
                }
            }
        }
        let mut stack = vec![(0usize, 0usize)];
        let mut outside = vec![false; wide * tall];
        while let Some((i, j)) = stack.pop() {
            if out[cell(i, j)] || outside[cell(i, j)] {
                continue;
            }
            outside[cell(i, j)] = true;
            if i > 0 {
                stack.push((i - 1, j));
            }
            if j > 0 {
                stack.push((i, j - 1));
            }
            if i + 1 < wide {
                stack.push((i + 1, j));
            }
            if j + 1 < tall {
                stack.push((i, j + 1));
            }
        }
        // Sums over the cells before `(i, j)`: curvature, and cells that are not fabric.
        let mut sum = vec![0.0; (wide + 1) * (tall + 1)];
        let mut bad = vec![0u32; (wide + 1) * (tall + 1)];
        let corner = |i: usize, j: usize| i + (wide + 1) * j;
        for j in 0..tall {
            for i in 0..wide {
                let not_fabric = u32::from(out[cell(i, j)] || outside[cell(i, j)]);
                sum[corner(i + 1, j + 1)] =
                    inside[cell(i, j)] + sum[corner(i, j + 1)] + sum[corner(i + 1, j)]
                        - sum[corner(i, j)];
                bad[corner(i + 1, j + 1)] =
                    not_fabric + bad[corner(i, j + 1)] + bad[corner(i + 1, j)] - bad[corner(i, j)];
            }
        }
        let (mut most, mut least, mut where_most) = (0.0_f64, 0.0_f64, [DVec2::ZERO; 2]);
        for j0 in 0..tall {
            for j1 in j0 + least_cells..=tall {
                for i0 in 0..wide {
                    for i1 in i0 + least_cells..=wide {
                        let over = |of: &dyn Fn(usize, usize) -> f64| {
                            of(i1, j1) - of(i0, j1) - of(i1, j0) + of(i0, j0)
                        };
                        if over(&|i, j| f64::from(bad[corner(i, j)])) != 0.0 {
                            // Wider is no better.
                            break;
                        }
                        let curvature = over(&|i, j| sum[corner(i, j)]);
                        if curvature > most {
                            most = curvature;
                            where_most = [(i0, j0), (i1, j1)]
                                .map(|(i, j)| low + CELL_MM * DVec2::new(i as f64, j as f64));
                        }
                        least = least.min(curvature);
                    }
                }
            }
        }
        (most, least, where_most)
    }
}

/// Prints the curvature left in the piece: for each window, as the shear it asks of the
/// weave, degrees: a quarter of the curvature (Hazzidakis: the curvature inside a mesh of
/// a net of threads is the sum of what its four angles differ from a right angle by).
fn print_curvature(label: &str, mesh: &PieceMesh, pos: &[DVec3], uv: &[DVec2]) {
    use std::fmt::Write as _;
    let curvature = Curvature::new(mesh, pos, uv);
    let total: f64 = curvature.body.iter().sum();
    let positive: f64 = curvature.body.iter().map(|d| d.max(0.0)).sum();
    let all: f64 = curvature.left.iter().sum();
    let mut worst: Vec<(f64, usize)> = curvature.body.iter().copied().zip(0..).collect();
    worst.sort_by(|a, b| b.0.total_cmp(&a.0));
    let top: Vec<String> = worst
        .iter()
        .take(4)
        .map(|&(d, v)| format!("{d:.2} sr at {:.0}, {:.0}", uv[v].x, uv[v].y))
        .collect();
    println!("{label} sharpest vertices: {}", top.join("; "));
    for least_side in [10.0, 30.0, 40.0, 50.0, 60.0] {
        let (most, least, at) = curvature.rectangles(mesh, uv, least_side);
        let size = at[1] - at[0];
        println!(
            "{label} rectangles of threads, sides from {least_side:.0} mm: shear asked {:5.1}° (curvature {most:5.2} sr in {:.0} x {:.0} mm at {:.0}, {:.0}), spare {:5.1}°",
            (0.25 * most).to_degrees(),
            size.x,
            size.y,
            at[0].x,
            at[0].y,
            (0.25 * least).to_degrees(),
        );
    }
    for (name, taper) in [("hard", 0.0), ("soft", WINDOW_TAPER_MM)] {
        let mut line = format!(
            "{label} curvature {name}: inside {total:5.2} sr (positive {positive:5.2}, left over all {all:8.1e}); shear asked, R: body+ / net max, min / left max, min |"
        );
        for radius in WINDOWS_MM {
            let w = curvature
                .windows(uv, radius, taper)
                .map(|sr| (0.25 * sr).to_degrees());
            write!(
                line,
                " R{radius:.0}: {:4.1} / {:4.1} {:5.1} / {:4.1} {:5.1} |",
                w[0], w[1], w[2], w[3], w[4]
            )
            .expect("a string");
        }
        println!("{line}");
    }
}

/// Strain at which the colours of the pictures are full.
const PICTURE_FULL: f64 = 0.08;

/// Adds to `svg` the piece flattened as `flat`, its centroid at `centre`: red where the
/// pattern is longer than the surface (fabric to spare), blue where it is shorter (fabric
/// that pulls); the rim in black, the lips of the darts in green.
fn draw_piece(svg: &mut String, mesh: &PieceMesh, flat: &FlatPiece, centre: DVec2) {
    use std::fmt::Write as _;
    let at = |v: u32| {
        let point = flat.uv[v as usize];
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
            .map(|&v| format!("{:.2},{:.2}", at(v).x, at(v).y))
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
            .map(|v| format!("{:.2},{:.2}", at(v).x, at(v).y))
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

#[test]
#[ignore = "a measurement: prints the stretch of the reference garments on the form"]
// The columns of a picture are few.
#[allow(clippy::cast_precision_loss, clippy::too_many_lines)]
fn the_reference_garments_on_the_form() {
    use std::fmt::Write as _;
    let radii: Vec<f64> = std::env::var("MOU_FORM_RADII").map_or_else(
        |_| vec![FORM_BRIDGE_RADIUS_MM],
        |list| {
            list.split(',')
                .map(|r| r.parse().expect("a radius"))
                .collect()
        },
    );
    // `MOU_BUST_ROUND=h15,h20,b20`: the tip of the breasts rounded, as a membrane (`h`) or a
    // plate (`b`), within that many millimetres of the bust point.
    let rounds: Vec<(Fill, f32)> = std::env::var("MOU_BUST_ROUND").map_or_else(
        |_| Vec::new(),
        |list| {
            list.split(',')
                .map(|item| {
                    let fill = if item.starts_with('b') {
                        Fill::Biharmonic
                    } else {
                        Fill::Harmonic
                    };
                    (fill, item[1..].parse().expect("a radius"))
                })
                .collect()
        },
    );
    let mut job = FlattenJob::new();
    let mut ws = PieceWorkspace::new();
    let mut form_ws = FormWorkspace::default();
    for case in Case::ALL {
        let garment = case.name();
        for size in CHECK_SIZES {
            // Lines on the skin, and lines where the document has them.
            let engines = [Some(0.0), None].map(|form| Box::new(garment_at(case, size, form)));
            let body = &engines[0].scene().body;
            let stencil = FormStencil::new(body.asset()).expect("the body has a form");
            let skin = body.positions();
            // Per surface: its name, the engine whose cut it is flattened from, positions.
            let mut surfaces: Vec<(String, usize, Vec<Vec3A>)> =
                vec![("skin".to_owned(), 0, skin.to_vec())];
            for &radius in &radii {
                let mut form = vec![Vec3A::ZERO; skin.len()];
                let stats =
                    apply_form_with_radius(&stencil, skin, 1.0, radius, &mut form_ws, &mut form);
                println!("{garment} {size}, radius {radius}: {stats:?}");
                surfaces.push((format!("form R{radius:.0}"), 0, form));
            }
            let scene = engines[1].scene().body.positions().to_vec();
            for &(fill, radius) in &rounds {
                let (rounded, stats) = round_bust(&engines[1].scene().body, &scene, radius, fill);
                let name = format!(
                    "{} r{radius:.0}",
                    if fill == Fill::Harmonic {
                        "harm"
                    } else {
                        "biha"
                    }
                );
                println!(
                    "{garment} {size} {name}: {} vertices; the bust point moves {:.1} mm, {:.1} mm of it \
                     inwards; a vertex {:.1} mm at most; curvature within 20 mm {:.2} sr, {:.2} sr \
                     before; sharpest vertex {:.2} sr",
                    stats.vertices,
                    stats.moved_mm,
                    stats.lowered_mm,
                    stats.most_mm,
                    stats.within_after,
                    stats.within_before,
                    stats.sharpest_after,
                );
                surfaces.push((name, 1, rounded));
            }
            surfaces.push(("scene".to_owned(), 1, scene));
            let pictures = std::env::var_os("MOU_FORM_PICTURES").map(std::path::PathBuf::from);
            let (wide, high) = (560.0 * surfaces.len() as f64, 1200.0);
            let mut svg = format!(
                "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{wide}\" height=\"{high}\" \
                 viewBox=\"0 0 {wide} {high}\"><rect width=\"{wide}\" height=\"{high}\" fill=\"#fff\"/>\n"
            );
            let mut row = 0.0;
            for piece in engines[0].document().pieces.iter() {
                row += 1.0;
                for (column, (name, engine, positions)) in surfaces.iter().enumerate() {
                    let scene = engines[*engine].scene();
                    let cut = scene.pieces.mesh().expect("the cut of the current lines");
                    let seed = scene
                        .body
                        .surface_point(piece.seed)
                        .expect("a seed on the body");
                    let region = cut.region_at(seed).expect("a region under the seed");
                    let mut mesh = PieceMesh::new();
                    assert_eq!(extract(cut, region, &mut ws, &mut mesh), Ok(()));
                    let mut pos = Vec::new();
                    mesh.positions(scene.body.topology(), positions, &mut pos);
                    assert_eq!(job.start(&mesh, &pos, None), Ok(()));
                    assert!(job.advance(u32::MAX));
                    let flat = job.flat();
                    let w = weave_numbers(&mesh, &pos, flat);
                    println!(
                        "{garment} {size} {:<8} {name:<10} tight {:5.2}%  loose {:5.2}%  old stretch {:5.2}%  \
                         weave: tight {:5.2}% (threads {:5.2}%)  loose {:5.2}%  shear {:4.1}° (max {:4.1}°)  {:?}",
                        piece.name,
                        100.0 * flat.tight,
                        100.0 * flat.loose,
                        100.0 * old_stretch(&mesh, &pos, &flat.sigma),
                        100.0 * w.tight,
                        100.0 * w.threads,
                        100.0 * w.loose,
                        w.shear[0],
                        w.shear[1],
                        flat.issue,
                    );
                    let label = format!("{garment} {size} {:<8} {name:<10}", piece.name);
                    print_curvature(&label, &mesh, &pos, &flat.uv);
                    print_cloth(&label, &mesh, &pos, flat);
                    let centre = DVec2::new(560.0 * (column as f64 + 0.5), 600.0 * row - 280.0);
                    draw_piece(&mut svg, &mesh, flat, centre);
                    writeln!(
                        svg,
                        "<text x=\"{:.0}\" y=\"{:.0}\" font-family=\"sans-serif\" font-size=\"20\" \
                         text-anchor=\"middle\">{} {size} {name}: tira {:.1}%, avanza {:.1}%</text>",
                        centre.x,
                        centre.y - 290.0,
                        piece.name,
                        100.0 * flat.tight,
                        100.0 * flat.loose
                    )
                    .expect("a string");
                }
            }
            if let Some(dir) = &pictures {
                svg.push_str("</svg>\n");
                std::fs::create_dir_all(dir).expect("a directory for the pictures");
                let file = dir.join(format!("{garment}-{size}-pelle-forma.svg"));
                std::fs::write(&file, svg).unwrap_or_else(|e| panic!("{}: {e}", file.display()));
            }
        }
    }
}

/// A hemisphere of 150 mm, whole and with a dart from the rim two thirds of the way to the
/// pole: the piece that no weave covers.
#[test]
#[ignore = "a measurement: prints the curvature left in a hemisphere"]
fn the_curvature_left_in_a_hemisphere() {
    use std::f64::consts::TAU;
    let (rings, sectors, radius) = (14u32, 32u32, 150.0);
    let mut job = FlattenJob::new();
    for open in [0, 9] {
        let sample = flatten_common::dome(rings, sectors, open, radius);
        let corners: Vec<DVec3> = (0..4)
            .map(|quarter| {
                let around = TAU * f64::from(quarter) / 4.0;
                radius * DVec3::new(around.cos(), around.sin(), 0.0)
            })
            .collect();
        // The corners as the mesh has them, to the bit.
        let corners: Vec<DVec3> = corners
            .iter()
            .map(|c| {
                *sample
                    .pos
                    .iter()
                    .min_by(|a, b| a.distance(*c).total_cmp(&b.distance(*c)))
                    .expect("a vertex")
            })
            .collect();
        let mesh = flatten_common::with_arcs(sample.mesh(), &sample.pos, &corners);
        assert_eq!(job.start(&mesh, &sample.pos, None), Ok(()));
        assert!(job.advance(u32::MAX));
        let flat = job.flat();
        let w = weave_numbers(&mesh, &sample.pos, flat);
        println!(
            "hemisphere, dart of {open} rings: tight {:5.2}%  loose {:5.2}%  weave: tight {:5.2}%  shear max {:4.1}°  {:?}",
            100.0 * flat.tight,
            100.0 * flat.loose,
            100.0 * w.tight,
            w.shear[1],
            flat.issue
        );
        print_curvature(&format!("hemisphere {open}"), &mesh, &sample.pos, &flat.uv);
        print_cloth(&format!("hemisphere {open}"), &mesh, &sample.pos, flat);
    }
}
