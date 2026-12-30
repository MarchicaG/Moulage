//! The cut of lines *traced* on the real body (review M2-a-1, "Casi non testati" 1 and 2):
//! geodesics and splines from the curve evaluator, at the sizes 38, 44 and 54, overlaid,
//! cut and checked with the oracle of `mou-mesh` (`tests/cut_common/check.rs`). The fans
//! and the sets of the property tests are traced on the skin and on the tailoring form,
//! the surface the lines of a document live on since M2-F04; the rest on the skin.
//!
//! The tests of `mou-mesh` cut plane sections and reference lines, which never run
//! together; traced lines do. Two shortest paths from one node to two targets close to each
//! other coincide up to a vertex and part there (G1 of the review): the dart drawn as a V,
//! two seams from one point. Here:
//!
//! - the two pairs of lines of the review, which were refused or left a region of no area;
//! - pairs of taut and soft lines from one node at a narrow angle, closed by a third line:
//!   the arcs two of the three share are exactly the stretches their paths have in common,
//!   found a second time on the points of the paths alone ([`common_stretches`]). Those
//!   need not start at the node: the two lines can pass a vertex on its two sides and meet
//!   again further on, and the closing line can reach a target along the line that ends
//!   there;
//! - darts drawn as a V under the bust, three from one apex, at the nine sizes;
//! - sets of lines as a person draws them: rings, lines down the torso, lines from the
//!   nodes of other lines, nodes on vertices and edges.
//!
//! Everything goes through `mou-mesh` and `mou-geodesic` directly, as the scene of the
//! pieces does, without an engine: this is a test of the cut, kept here because this crate
//! is the first that has the body, the evaluator and the cut together.

// Exact comparisons are the point of a test about lines that are the same bits.
#![allow(clippy::float_cmp)]

#[path = "../../mou-mesh/tests/cut_common/check.rs"]
mod check;

use std::sync::LazyLock;

use check::{Report, check_cut};
use glam::Vec3A;
use mou_geodesic::{BodySurface, CurveEvaluator, CurveKind, CurvePath, check_straight};
use mou_math::Ray;
use mou_mesh::body::zones::FaceZone;
use mou_mesh::body::{
    BodyAsset, Fitter, FormStencil, FormWorkspace, LandmarkKey, MorphWeights, SIZES_IT, SizeRow,
    apply_form, apply_morph,
};
use mou_mesh::cut::overlay::EDGE_PARAM_STEPS;
use mou_mesh::cut::{
    ArcSharer, CurveDefect, CutArc, CutCurve, CutMesh, CutWorkspace, Overlay, cut, overlay,
};
use mou_mesh::{
    Bvh, EdgeId, FaceId, PathPoint, SurfacePath, SurfacePoint, Topology, VertexId, vertex_normals,
};
use proptest::prelude::*;

const ASSET: &[u8] = include_bytes!("../../../assets/body/female-v1.moubody");

/// The sizes the lines are traced on.
const SIZES: [u32; 3] = [38, 44, 54];

/// A region smaller than this, mm², between two lines is not one they were drawn to make:
/// it is what was left between two lines on top of each other before G1 was closed
/// (3·10⁻⁶ mm²). Two lines from one node to two points millimetres apart enclose, with the
/// line that joins those, tens of mm² at least.
const REGION_MIN_MM2: f64 = 1e-3;

/// How far the length of the arcs two lines share may be, mm, from the length of what
/// their paths have in common ([`common_stretches`]). Both are sums in `f64` over the same
/// stretches; the arcs are split where the third line crosses them, at a point rounded to
/// `f32` (a few 10⁻⁷ mm beside the stretch, which lengthens it by its square).
const SHARED_LENGTH_TOL_MM: f64 = 1e-6;

// ---------------------------------------------------------------------------
// The body and the lines
// ---------------------------------------------------------------------------

/// The body at one size of the table, built like the document builds it: the skin, or the
/// tailoring form of that skin, which is the surface the lines of a document are traced on
/// (M2-F04).
struct Body {
    size: u32,
    /// Whether this is the form.
    form: bool,
    topo: Topology,
    pos: Vec<Vec3A>,
    normals: Vec<Vec3A>,
    bvh: Bvh,
    zones: Vec<FaceZone>,
    /// The left bust point, under which the darts are drawn, and the height of the
    /// waist, where they end, mm.
    bust: Vec3A,
    waist_y: f32,
}

impl Body {
    fn of_size(asset: &BodyAsset, size: u32) -> Self {
        let row = SizeRow::of(size).expect("a size of the table");
        let mut weights = MorphWeights::zero();
        Fitter::new(asset).fit(&row.measurements(), &mut weights);
        let mut pos = vec![Vec3A::NAN; asset.neutral.len()];
        apply_morph(asset, &weights, &mut pos);
        Self::with_positions(asset, size, false, pos)
    }

    /// The full tailoring form of this skin (`BodyScene` with `form = 1`), with its own
    /// normals, BVH and landmarks.
    fn form(&self, asset: &BodyAsset, stencil: &FormStencil) -> Self {
        let mut pos = self.pos.clone();
        apply_form(
            stencil,
            &self.pos,
            1.0,
            &mut FormWorkspace::default(),
            &mut pos,
        );
        Self::with_positions(asset, self.size, true, pos)
    }

    fn with_positions(asset: &BodyAsset, size: u32, form: bool, pos: Vec<Vec3A>) -> Self {
        let topo = asset.topology.clone();
        let mut normals = vec![Vec3A::ZERO; pos.len()];
        vertex_normals(&topo, &pos, &mut normals);
        let bvh = Bvh::build(&topo, &pos);
        let landmark = |key: LandmarkKey| {
            asset
                .refs
                .landmark_position(key, &topo, &pos)
                .expect("the body has every landmark")
                .as_vec3a()
        };
        let bust = landmark(LandmarkKey::BustApexL);
        let waist_y = landmark(LandmarkKey::WaistFront).y;
        Self {
            size,
            form,
            topo,
            pos,
            normals,
            bvh,
            zones: asset.zones.clone(),
            bust,
            waist_y,
        }
    }

    /// What the body is called in the messages of the tests.
    fn name(&self) -> String {
        let surface = if self.form { " (form)" } else { "" };
        format!("size {}{surface}", self.size)
    }

    fn surface(&self) -> BodySurface<'_> {
        BodySurface {
            topo: &self.topo,
            pos: &self.pos,
            normals: &self.normals,
            bvh: &self.bvh,
        }
    }

    /// The point of the torso seen from around the body at height `y`, mm, and angle
    /// `angle`; `None` off the body or on head, arms, hands and feet.
    fn around(&self, y: f32, angle: f32) -> Option<SurfacePoint> {
        let inwards = Vec3A::new(-angle.sin(), 0.0, -angle.cos());
        let ray = Ray::new(Vec3A::new(0.0, y, 0.0) - inwards * 700.0, inwards);
        self.hit(&ray)
    }

    /// The point of the torso seen from the front, or from the back, at `(x, y)`, mm.
    fn facing(&self, x: f32, y: f32, front: bool) -> Option<SurfacePoint> {
        let z = if front { 1.0 } else { -1.0 };
        self.hit(&Ray::new(Vec3A::new(x, y, 1000.0 * z), Vec3A::Z * -z))
    }

    fn hit(&self, ray: &Ray) -> Option<SurfacePoint> {
        let hit = self.bvh.raycast(&self.topo, &self.pos, ray, 2000.0)?;
        (self.zones[hit.point.face.index()] == FaceZone::NONE).then_some(hit.point)
    }
}

fn asset() -> BodyAsset {
    BodyAsset::decode(ASSET).expect("the body asset of the repository")
}

/// The bodies of [`SIZES`], built once for all the tests of this file.
static BODIES: LazyLock<Vec<Body>> = LazyLock::new(|| {
    let asset = asset();
    SIZES
        .iter()
        .map(|&size| Body::of_size(&asset, size))
        .collect()
});

/// The tailoring forms of [`BODIES`].
static FORMS: LazyLock<Vec<Body>> = LazyLock::new(|| {
    let asset = asset();
    let stencil = FormStencil::new(&asset).expect("the asset has a form");
    BODIES
        .iter()
        .map(|body| body.form(&asset, &stencil))
        .collect()
});

/// Traces lines on one body.
struct Tracer<'a> {
    body: &'a Body,
    evaluator: CurveEvaluator,
    out: CurvePath,
}

impl<'a> Tracer<'a> {
    fn new(body: &'a Body) -> Self {
        Self {
            body,
            evaluator: CurveEvaluator::new(&body.topo),
            out: CurvePath::new(),
        }
    }

    /// The line through `nodes`: a valid path through them.
    fn line(&mut self, nodes: &[SurfacePoint], kind: CurveKind, closed: bool) -> SurfacePath {
        self.evaluator
            .evaluate(&self.body.surface(), nodes, kind, closed, &mut self.out)
            .unwrap_or_else(|e| panic!("{}, {nodes:?}: {e}", self.body.name()));
        assert_eq!(self.out.path.validate(&self.body.topo), Ok(()), "{nodes:?}");
        self.out.path.clone()
    }
}

/// Key of line `index`: not the index, so that a mix-up between the two shows.
fn key_of(index: usize) -> u32 {
    10 + 3 * u32::try_from(index).expect("few lines")
}

/// What a test looks at after a cut.
struct Cut {
    overlay: Overlay,
    mesh: CutMesh,
    /// Area of every region, mm².
    areas: Vec<f64>,
    /// Triangles without area in space among the children of the faces that were split.
    zero_area: u32,
    /// What the oracle measured, when it was run.
    report: Option<Report>,
}

impl Cut {
    fn shared_arcs(&self) -> usize {
        (0_u32..)
            .zip(&self.mesh.arcs)
            .filter(|&(arc, _)| !self.mesh.arc_sharers(arc).is_empty())
            .count()
    }

    fn smallest_region(&self) -> f64 {
        self.areas.iter().copied().fold(f64::INFINITY, f64::min)
    }
}

/// Overlays and cuts `lines` on `body`. The cut never fails; with `full` the mesh goes
/// through the oracle of `mou-mesh` and must not depend on what the buffers held.
fn cut_lines(body: &Body, lines: &[SurfacePath], ws: &mut CutWorkspace, full: bool) -> Cut {
    let (topo, pos) = (&body.topo, body.pos.as_slice());
    let curves: Vec<CutCurve<'_>> = lines
        .iter()
        .enumerate()
        .map(|(index, path)| CutCurve {
            key: key_of(index),
            path,
        })
        .collect();
    let mut ov = Overlay::new();
    overlay(topo, &curves, ws, &mut ov);
    let mut mesh = CutMesh::new();
    assert_eq!(
        cut(topo, pos, &ov, ws, &mut mesh),
        Ok(()),
        "{}",
        body.name()
    );

    // Areas by region, and the triangles the cut made that have none.
    let mut positions = Vec::new();
    mesh.positions(topo, pos, &mut positions);
    let mut areas = vec![0.0_f64; mesh.region_count as usize];
    let mut zero_area = 0;
    for (face, tri) in mesh.topo.triangles().iter().enumerate() {
        let [a, b, c] = tri.map(|v| positions[v as usize].as_dvec3());
        let area = 0.5 * (b - a).cross(c - a).length();
        areas[mesh.region[face] as usize] += area;
        let split = mesh.children(mesh.parent[face]).len() > 1;
        zero_area += u32::from(split && area == 0.0);
    }

    let report = full.then(|| {
        let report = check_cut(topo, pos, &ov, &mesh);
        let (mut fresh, mut again, mut same) =
            (CutWorkspace::new(), Overlay::new(), CutMesh::new());
        overlay(topo, &curves, &mut fresh, &mut again);
        assert_eq!(again, ov, "the overlay depends on what the buffers held");
        assert_eq!(cut(topo, pos, &again, &mut fresh, &mut same), Ok(()));
        assert_eq!(same, mesh, "the cut depends on what the buffers held");
        report
    });
    Cut {
        overlay: ov,
        mesh,
        areas,
        zero_area,
        report,
    }
}

// ---------------------------------------------------------------------------
// What two lines have in common
// ---------------------------------------------------------------------------

/// The stretches two lines run along together, found on the points of the two paths alone:
/// what the shared arcs of the cut are checked against.
///
/// It is the rule of the overlay ("Curves that run together"), written a second time
/// without nodes or arcs. Along a mesh edge two segments have in common the part of the
/// edge that both cover, whatever their ends. Anywhere else two segments are one stretch
/// when they join the same two points, bit for bit.
///
/// The stretch need not start where the lines do. Two lines from one node can leave it on
/// the two sides of a vertex, a fraction of a millimetre apart, meet again at a saddle
/// further on and run together from there (`two_routes_around_a_vertex_meet_in_one_arc`).
#[derive(Debug, Clone, Copy, PartialEq)]
struct Common {
    /// Runs of consecutive segments of the first line that the second runs along too.
    runs: u32,
    /// Whether the first segment of the first line is one of them.
    from_start: bool,
    /// Length of everything the two lines have in common, mm.
    length_mm: f64,
    /// Of that, what the two lines run along in the same direction, mm.
    same_way_mm: f64,
}

/// A point of a path as the overlay reads it: an edge parameter is a multiple of 2⁻⁵³.
fn rounded(point: &PathPoint) -> PathPoint {
    match *point {
        PathPoint::Edge { edge, t } => PathPoint::Edge {
            edge,
            t: (t * EDGE_PARAM_STEPS).round() / EDGE_PARAM_STEPS,
        },
        other => other,
    }
}

/// The edge between two vertices, if they are the ends of one.
fn edge_between(topo: &Topology, a: VertexId, b: VertexId) -> Option<EdgeId> {
    // Around a boundary vertex the last edge of the fan has no outgoing half-edge: every
    // face is asked for the edge it leaves `a` by and the one it comes back by.
    topo.outgoing(a)
        .flat_map(|h| [h, topo.prev(h)])
        .find(|&h| {
            [topo.origin(h), topo.dest(h)] == [a, b] || [topo.dest(h), topo.origin(h)] == [a, b]
        })
        .map(|h| topo.edge(h))
}

/// Where `v` is along `edge`: 0 or 1, or nothing for a vertex that is not an end of it.
fn end_of(topo: &Topology, edge: EdgeId, v: VertexId) -> Option<f64> {
    let [origin, dest] = topo.edge_vertices(edge);
    if v == origin {
        Some(0.0)
    } else if v == dest {
        Some(1.0)
    } else {
        None
    }
}

/// The mesh edge a segment runs along, with the parameters of its two ends on it; nothing
/// for a segment that crosses a face.
fn along_edge(topo: &Topology, from: &PathPoint, to: &PathPoint) -> Option<(EdgeId, [f64; 2])> {
    match (*from, *to) {
        (PathPoint::Vertex(a), PathPoint::Vertex(b)) => {
            let edge = edge_between(topo, a, b)?;
            Some((edge, [end_of(topo, edge, a)?, end_of(topo, edge, b)?]))
        }
        (PathPoint::Vertex(a), PathPoint::Edge { edge, t }) => {
            Some((edge, [end_of(topo, edge, a)?, t]))
        }
        (PathPoint::Edge { edge, t }, PathPoint::Vertex(b)) => {
            Some((edge, [t, end_of(topo, edge, b)?]))
        }
        (PathPoint::Edge { edge, t: s }, PathPoint::Edge { edge: other, t }) if edge == other => {
            Some((edge, [s, t]))
        }
        _ => None,
    }
}

/// What the lines `first` and `second` have in common. See [`Common`].
fn common_stretches(
    topo: &Topology,
    pos: &[Vec3A],
    first: &SurfacePath,
    second: &SurfacePath,
) -> Common {
    let points =
        |path: &SurfacePath| -> Vec<PathPoint> { path.points.iter().map(rounded).collect() };
    let (a, b) = (points(first), points(second));
    let mut common = Common {
        runs: 0,
        from_start: false,
        length_mm: 0.0,
        same_way_mm: 0.0,
    };
    let mut in_a_run = false;
    for (index, p) in a.windows(2).enumerate() {
        let on_edge = along_edge(topo, &p[0], &p[1]);
        let length = p[0]
            .position_f64(topo, pos)
            .distance(p[1].position_f64(topo, pos));
        let mut shared = false;
        for q in b.windows(2) {
            // The part of `p` that `q` covers, as a fraction of `p`, and whether `q` runs
            // the way `p` does.
            let (part, same_way) = match (on_edge, along_edge(topo, &q[0], &q[1])) {
                (Some((edge, [p0, p1])), Some((other, [q0, q1]))) if edge == other => {
                    let covered = p0.max(p1).min(q0.max(q1)) - p0.min(p1).max(q0.min(q1));
                    (covered / (p1 - p0).abs(), (p1 > p0) == (q1 > q0))
                }
                _ if p[0] == q[0] && p[1] == q[1] => (1.0, true),
                _ if p[0] == q[1] && p[1] == q[0] => (1.0, false),
                _ => continue,
            };
            if part > 0.0 {
                shared = true;
                common.length_mm += part * length;
                common.same_way_mm += if same_way { part * length } else { 0.0 };
            }
        }
        if shared && !in_a_run {
            common.runs += 1;
            common.from_start |= index == 0;
        }
        in_a_run = shared;
    }
    common
}

// ---------------------------------------------------------------------------
// Two lines from one node
// ---------------------------------------------------------------------------

/// The pairs of lines of a fan: the two lines from the node, then each with the line that
/// closes them.
const PAIRS: [(usize, usize); 3] = [(0, 1), (0, 2), (1, 2)];

/// What a fan of two lines from one node, closed by a line between their far ends, must
/// be after the cut: nothing refused, no region of no area, no triangle of no area, and
/// the arcs that two lines share exactly the stretches their paths have in common, each
/// with one region on both its sides, while every other arc is between two regions.
///
/// Returns the cut and what the lines have in common, in the order of [`PAIRS`], for the
/// totals.
fn check_fan(
    tracer: &mut Tracer<'_>,
    ws: &mut CutWorkspace,
    node: SurfacePoint,
    targets: [SurfacePoint; 2],
    kind: CurveKind,
    full: bool,
) -> (Cut, [Common; 3]) {
    let body = tracer.body;
    let what = format!("{}, {node:?} to {targets:?}, {kind:?}", body.name());
    let lines = [
        tracer.line(&[node, targets[0]], kind, false),
        // The second towards the node: the same line, whichever way it is drawn.
        tracer.line(&[targets[1], node], kind, false),
        tracer.line(&targets, CurveKind::Geodesic, false),
    ];
    // With a stretch in common the oracle is always run.
    let common = PAIRS.map(|(i, j)| common_stretches(&body.topo, &body.pos, &lines[i], &lines[j]));
    let cut = cut_lines(
        body,
        &lines,
        ws,
        full || common.iter().any(|pair| pair.runs > 0),
    );
    assert_eq!(cut.overlay.defects(), &[], "{what}");
    assert!(
        cut.mesh.region_count >= 2,
        "{what}: the three lines close nothing"
    );
    assert!(
        cut.smallest_region() >= REGION_MIN_MM2,
        "{what}: a region of {} mm²",
        cut.smallest_region()
    );
    assert_eq!(cut.zero_area, 0, "{what}");
    // A stretch two of the lines run along is a bridge of the graph the three lines draw,
    // with one region on both its sides. The two lines from the node run together from the
    // node to where they part, or, when they leave the node on the two sides of a vertex,
    // from where they meet again: what they enclose before that is a region of its own.
    // The closing line leaves a target along the line that ends there, if both make for
    // the same vertex: that stretch ends in the open, at the target, and the fan closes
    // where the closing line leaves it. Every other arc is between two regions.
    //
    // Per pair of lines: the length of the arcs both run along, and of those they run
    // along in the same direction.
    let mut shared_mm = [[0.0_f64; 2]; 3];
    for (index, arc) in (0_u32..).zip(&cut.mesh.arcs) {
        let sharers = cut.mesh.arc_sharers(index);
        // Whether line `line` runs along the arc, and which way.
        let way = |line: usize| {
            if arc.curve == key_of(line) {
                return Some(true);
            }
            let sharer = sharers.iter().find(|sharer| sharer.curve == key_of(line));
            sharer.map(|sharer| sharer.forward)
        };
        for (pair, (i, j)) in PAIRS.into_iter().enumerate() {
            if let (Some(first), Some(second)) = (way(i), way(j)) {
                shared_mm[pair][0] += arc.length_mm;
                shared_mm[pair][1] += if first == second { arc.length_mm } else { 0.0 };
            }
        }
        if sharers.is_empty() {
            assert_ne!(arc.sides[0], arc.sides[1], "{what}: arc {index}");
        } else {
            assert_eq!(arc.sides[0], arc.sides[1], "{what}: arc {index}");
        }
    }
    // The arcs two lines share are what their paths have in common, no more and no less:
    // nothing was merged that the lines do not both run along, nothing they both run along
    // was written twice, and each line is said to run the way it does.
    for (pair, (i, j)) in PAIRS.into_iter().enumerate() {
        let (found, expected) = (shared_mm[pair], &common[pair]);
        let lines = format!("{what}: lines {i} and {j}, shared arcs {found:?} mm, {expected:?}");
        assert_eq!(found[0] > 0.0, expected.runs > 0, "{lines}");
        assert!(
            (found[0] - expected.length_mm).abs() <= SHARED_LENGTH_TOL_MM,
            "{lines}"
        );
        assert!(
            (found[1] - expected.same_way_mm).abs() <= SHARED_LENGTH_TOL_MM,
            "{lines}"
        );
        // Two of these lines never run along a stretch the same way: the first leaves the
        // node and the second comes to it, and the closing line leaves the end of the
        // first and comes to the start of the second.
        assert_eq!(expected.same_way_mm, 0.0, "{lines}");
    }
    (cut, common)
}

fn anchor(face: u32, u: f32, v: f32) -> SurfacePoint {
    SurfacePoint::new(FaceId(face), [u, v]).expect("inside the face")
}

/// The two pairs of the review, at size 44. Variant A (the first 110.9 mm in common; 110.6 on
/// the body of the review, before the hip line moved) was
/// refused: `Overlap` to both lines, no arc. Variant B (the first 58.6 mm, the two lines
/// computed from different ends) was not noticed: two arcs a few 10⁻¹³ mm apart with a
/// region of 3·10⁻⁶ mm² and seven triangles of no area between them.
#[test]
fn the_pairs_of_the_review_cut_with_their_stem_as_one_arc() {
    let body = &BODIES[1];
    assert_eq!(body.size, 44);
    let mut tracer = Tracer::new(body);
    let mut ws = CutWorkspace::new();
    let cases = [
        (
            anchor(2259, 0.441_208_84, 0.501_912_8),
            [
                anchor(20861, 0.011_728_392, 0.325_724_12),
                anchor(20854, 0.059_646_282, 0.232_187_18),
            ],
            110.9,
        ),
        (
            anchor(15732, 0.840_007_07, 0.034_120_7),
            [
                anchor(15671, 0.459_362_33, 0.075_105_55),
                anchor(15669, 0.499_262_8, 0.038_447_138),
            ],
            58.6,
        ),
    ];
    for (node, targets, stem_mm) in cases {
        for kind in [CurveKind::Geodesic, CurveKind::Spline] {
            let (cut, [common, first_closing, second_closing]) =
                check_fan(&mut tracer, &mut ws, node, targets, kind, true);
            // One stretch, from the node; nothing along the closing line.
            assert!(common.from_start && common.runs == 1, "{common:?}");
            assert!((common.length_mm - stem_mm).abs() < 0.1, "{common:?}");
            assert_eq!((first_closing.runs, second_closing.runs), (0, 0));
            let mesh = &cut.mesh;
            // The stem, the two lines beyond it, the line that closes them.
            assert_eq!(mesh.region_count, 2);
            assert_eq!(mesh.arcs.len(), 4);
            let stem = &mesh.arcs[0];
            assert_eq!(mesh.arc_sharers(0).len(), 1);
            assert!((stem.length_mm - stem_mm).abs() < 0.1, "{}", stem.length_mm);
            assert!(!stem.ignored);
            // Beyond the stem every arc is between the two regions.
            assert!(
                mesh.arcs[1..]
                    .iter()
                    .all(|arc| arc.sides[0] != arc.sides[1])
            );
            assert!(cut.smallest_region() > 100.0);
            let report = cut.report.as_ref().expect("the oracle was run");
            assert_eq!((report.shared_arcs, report.zero_area_faces), (1, 0));
        }
    }
}

/// Two lines from one node that run together without leaving it together, at size 44: the
/// fan a run of `two_lines_from_one_node_cut_whatever_they_share` found (its seed is in
/// `cut_traced.proptest-regressions`), when that test still looked for the common stretch
/// from the node only.
///
/// Both lines go from the node to the vertex 1612, 126.8 mm away, and on through the same
/// point of an edge to the vertex 1668, where they part. Between the node and the first vertex
/// lies the vertex 1562, where the body is slightly convex (the angles around it add up to
/// 359.31°): the first line passes 0.21 mm from it on one side and the second 0.12 mm on
/// the other. Both are geodesics, straight across every edge, 126.7967 and 126.7973 mm
/// long: around a convex vertex there are two, and the solver gives the one in the class
/// of its first guess, which depends on where the line goes. So the lines enclose a lens
/// 0.33 mm wide, 20.9 mm², which is a region; the 33.4 mm they both run along are one arc
/// with the rest of the body on both sides; and beyond it comes the fan. The same as taut
/// and as soft lines: a soft line through two nodes is the geodesic.
#[test]
fn two_routes_around_a_vertex_meet_in_one_arc() {
    let body = &BODIES[1];
    assert_eq!(body.size, 44);
    let mut tracer = Tracer::new(body);
    let mut ws = CutWorkspace::new();
    let node = anchor(2526, 0.835_945_6, 0.032_966_036);
    let targets = [
        anchor(2257, 0.162_184_3, 0.768_315_2),
        anchor(2273, 0.188_536_72, 0.308_910_13),
    ];
    for kind in [CurveKind::Geodesic, CurveKind::Spline] {
        for target in targets {
            let line = tracer.line(&[node, target], kind, false);
            assert_eq!(check_straight(&body.topo, &body.pos, &line, 1e-6), Ok(()));
        }
        let (cut, [common, first_closing, second_closing]) =
            check_fan(&mut tracer, &mut ws, node, targets, kind, true);
        // One stretch in common, and not from the node; nothing along the closing line.
        assert!(common.runs == 1 && !common.from_start, "{common:?}");
        assert!((common.length_mm - 33.44).abs() < 0.1, "{common:?}");
        assert_eq!((first_closing.runs, second_closing.runs), (0, 0));
        let mesh = &cut.mesh;
        // The rest of the body, the fan and the lens.
        assert_eq!(mesh.region_count, 3);
        let by_area = |a: &u32, b: &u32| cut.areas[*a as usize].total_cmp(&cut.areas[*b as usize]);
        let rest = (0..3).max_by(by_area).expect("three regions");
        let lens = (0..3).min_by(by_area).expect("three regions");
        assert!(
            (cut.areas[lens as usize] - 20.9).abs() < 1.0,
            "{:?}",
            cut.areas
        );
        // The stretch in common: one arc, long enough to cut, inside the rest of the body.
        let stems: Vec<_> = (0_u32..)
            .zip(&mesh.arcs)
            .filter(|&(arc, _)| !mesh.arc_sharers(arc).is_empty())
            .map(|(_, arc)| arc)
            .collect();
        assert_eq!(stems.len(), 1);
        assert!(!stems[0].ignored && stems[0].sides == [rest, rest]);
        // The lens: one arc of each line, from the node to where they meet, the first on
        // its way out and the second on its way back, so that the lens is on the same
        // side of both.
        let around: Vec<_> = mesh
            .arcs
            .iter()
            .filter(|arc| arc.sides.contains(&lens))
            .collect();
        assert_eq!(around.len(), 2);
        assert_eq!([around[0].curve, around[1].curve], [key_of(0), key_of(1)]);
        assert_eq!(around[0].sides, around[1].sides);
        assert!(around.iter().all(|arc| (arc.length_mm - 126.8).abs() < 0.1));
        assert!((around[0].length_mm - around[1].length_mm).abs() < 1e-3);
        assert_eq!(mesh.arcs.len(), 6);
        let report = cut.report.as_ref().expect("the oracle was run");
        assert_eq!((report.shared_arcs, report.zero_area_faces), (1, 0));
    }
}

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

    fn below(&mut self, n: usize) -> usize {
        usize::try_from(self.next_u64() % n as u64).expect("below a usize")
    }
}

/// Radius of the torso used to turn a distance around it into an angle, mm.
const TORSO_RADIUS_MM: f32 = 140.0;

/// A node on the torso and two targets 80 to 300 mm from it and 5 to 40 mm from each other:
/// the sample of the review.
fn random_fan(body: &Body, rng: &mut Rng) -> Option<(SurfacePoint, [SurfacePoint; 2])> {
    let (y, angle) = (
        rng.range(830.0, 1380.0),
        rng.range(0.0, std::f32::consts::TAU),
    );
    let node = body.around(y, angle)?;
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
    let first = body.around(y + dy, angle + da)?;
    let second = body.around(y + dy + sy, angle + da + sa)?;
    Some((node, [first, second]))
}

/// What the fans of a sample came to.
#[derive(Debug, Default)]
struct FanTotals {
    fans: u32,
    /// Fans whose two lines run together for a stretch.
    sharing: u32,
    /// Of those, the ones whose common stretch is long enough to cut.
    cutting_stems: u32,
    /// Fans whose two lines leave the node apart and run together further on, or part and
    /// come together again: between the node and the common stretch, or between two
    /// stretches, they enclose a region.
    rejoining: u32,
    /// Fans whose closing line runs along one of the two lines for a stretch.
    closing_along: u32,
    /// Fans with a lens: a region between the two lines from the node alone, which the
    /// closing line does not touch. The largest and the smallest of the lenses, mm².
    lenses: u32,
    largest_lens_mm2: f64,
    smallest_lens_mm2: Option<f64>,
    /// The smallest region of any fan, mm².
    smallest_region_mm2: Option<f64>,
}

/// Area of the regions of a fan that the line that closes it does not touch, mm².
fn lenses(cut: &Cut) -> impl Iterator<Item = f64> + '_ {
    let closing = |region: u32| {
        let touches = |arc: &CutArc| arc.curve == key_of(2) && arc.sides.contains(&region);
        cut.mesh.arcs.iter().any(touches)
    };
    (0..cut.mesh.region_count)
        .filter(move |&region| !closing(region))
        .map(|region| cut.areas[region as usize])
}

/// `count` fans on `body`, taut and soft in turn.
fn fans(body: &Body, rng: &mut Rng, count: u32, totals: &mut FanTotals) {
    let mut tracer = Tracer::new(body);
    let mut ws = CutWorkspace::new();
    let mut made = 0;
    while made < count {
        let Some((node, targets)) = random_fan(body, rng) else {
            continue;
        };
        made += 1;
        let kind = if made % 2 == 0 {
            CurveKind::Geodesic
        } else {
            CurveKind::Spline
        };
        // One fan in sixteen through the oracle, and all those with a stretch in common.
        let (cut, [common, first_closing, second_closing]) =
            check_fan(&mut tracer, &mut ws, node, targets, kind, made % 16 == 0);
        totals.fans += 1;
        totals.sharing += u32::from(common.runs > 0);
        totals.cutting_stems += u32::from((0_u32..).zip(&cut.mesh.arcs).any(|(arc, cut_arc)| {
            let second = |sharer: &ArcSharer| sharer.curve == key_of(1);
            cut_arc.curve == key_of(0)
                && cut.mesh.arc_sharers(arc).iter().any(second)
                && !cut_arc.ignored
        }));
        totals.rejoining += u32::from(common.runs > u32::from(common.from_start));
        totals.closing_along += u32::from(first_closing.runs + second_closing.runs > 0);
        totals.lenses += u32::from(lenses(&cut).next().is_some());
        for lens in lenses(&cut) {
            totals.largest_lens_mm2 = totals.largest_lens_mm2.max(lens);
            totals.smallest_lens_mm2 = Some(
                totals
                    .smallest_lens_mm2
                    .map_or(lens, |least| least.min(lens)),
            );
        }
        let smallest = cut.smallest_region();
        totals.smallest_region_mm2 = Some(
            totals
                .smallest_region_mm2
                .map_or(smallest, |least| least.min(smallest)),
        );
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(8))]

    /// Two lines from one node towards two points 5 to 40 mm apart, closed by a third, on
    /// the skin and on the form: no defect, no region under a thousandth of a mm², every
    /// shared stretch one arc.
    #[test]
    fn two_lines_from_one_node_cut_whatever_they_share(seed in any::<u64>()) {
        let mut rng = Rng(seed);
        let mut totals = FanTotals::default();
        // The skins first: the seeds of the regressions file were found on those alone.
        for body in BODIES.iter().chain(FORMS.iter()) {
            fans(body, &mut rng, 4, &mut totals);
        }
    }
}

/// The same with fixed seeds, 120 fans per size and surface: the sample does contain lines
/// that run together (one pair in thirty), which is what the test is about.
#[test]
fn the_fans_of_the_fixed_sample_share_stretches() {
    for bodies in [&*BODIES, &*FORMS] {
        let mut totals = FanTotals::default();
        for body in bodies {
            let mut rng = Rng(0x00F4_17A5 ^ u64::from(body.size));
            fans(body, &mut rng, 120, &mut totals);
        }
        println!("{}: {totals:?}", surface_name(bodies));
        assert_eq!(totals.fans, 360);
        assert!(totals.sharing >= 6, "{totals:?}");
        assert!(totals.cutting_stems >= 3, "{totals:?}");
    }
}

fn surface_name(bodies: &[Body]) -> &'static str {
    if bodies[0].form { "form" } else { "skin" }
}

/// The measure of how often two lines from one node run together, and how: 2 000 fans per
/// size and surface by default, or `MOU_FAN_SAMPLES` of them, from the seed `MOU_FAN_SEED`.
/// Run with `cargo test --release -p mou-core --test cut_traced -- --ignored --nocapture`.
#[test]
#[ignore = "a minute in a release build"]
fn many_fans_on_the_skin_and_on_the_form() {
    let number = |name: &str| std::env::var(name).ok().and_then(|v| v.parse::<u64>().ok());
    let count = number("MOU_FAN_SAMPLES").map_or(2_000, |n| u32::try_from(n).unwrap_or(u32::MAX));
    let seed = number("MOU_FAN_SEED").unwrap_or(0x00FA_4175);
    for bodies in [&*BODIES, &*FORMS] {
        let mut totals = FanTotals::default();
        for body in bodies {
            let mut rng = Rng(seed ^ u64::from(body.size));
            fans(body, &mut rng, count, &mut totals);
        }
        println!("{}: {totals:?}", surface_name(bodies));
    }
}

// ---------------------------------------------------------------------------
// Darts drawn as a V
// ---------------------------------------------------------------------------

/// Half widths of the darts drawn from one apex, mm: three darts one inside the other.
const DART_HALF_WIDTHS_MM: [f32; 3] = [10.0, 15.0, 20.0];

/// Darts at every size of the table, front and back (the grid of the review): from an apex
/// 20 to 65 mm under the bust point and up to 24 mm beside it, three darts one inside the
/// other, their six legs to the waist 10, 15 and 20 mm on each side, and the waist from
/// foot to foot. The legs on one side end 5 mm from each other: one time in thirty two of
/// them leave the apex along the same segment, to a corner of its face, and before G1 was
/// closed both were refused.
///
/// Every dart is a region: the six legs and the waist make five wedges, with no line
/// refused and no region of no area; where legs run together the stretch is one arc.
#[test]
fn darts_from_one_apex_are_regions_at_every_size() {
    let asset = asset();
    let (mut fans, mut sharing, mut three) = (0_u32, 0_u32, 0_u32);
    for row in &SIZES_IT {
        let body = Body::of_size(&asset, row.size);
        let mut tracer = Tracer::new(&body);
        let mut ws = CutWorkspace::new();
        for front in [true, false] {
            for (beside, below) in (-2_i8..=2).flat_map(|i| (0_u8..4).map(move |j| (i, j))) {
                let x = body.bust.x + 12.0 * f32::from(beside);
                let y = body.bust.y - 20.0 - 15.0 * f32::from(below);
                let offsets = DART_HALF_WIDTHS_MM
                    .iter()
                    .rev()
                    .map(|w| -w)
                    .chain(DART_HALF_WIDTHS_MM);
                let feet: Vec<SurfacePoint> = offsets
                    .filter_map(|dx| body.facing(x + dx, body.waist_y, front))
                    .collect();
                // Where the waist is narrower than the bust the outer feet fall beside the
                // body: those darts are not drawn.
                let (Some(apex), 6) = (body.facing(x, y, front), feet.len()) else {
                    continue;
                };
                let what = format!("size {}, apex {apex:?}", body.size);
                let mut lines: Vec<SurfacePath> = feet
                    .iter()
                    .map(|&foot| tracer.line(&[apex, foot], CurveKind::Geodesic, false))
                    .collect();
                lines.push(tracer.line(&feet, CurveKind::Geodesic, false));
                let cut = cut_lines(&body, &lines, &mut ws, fans % 12 == 0);
                fans += 1;
                assert_eq!(cut.overlay.defects(), &[], "{what}");
                // Five wedges and the rest of the body.
                assert_eq!(cut.mesh.region_count, 6, "{what}");
                assert!(
                    cut.smallest_region() >= REGION_MIN_MM2,
                    "{what}: a region of {} mm²",
                    cut.smallest_region()
                );
                assert_eq!(cut.zero_area, 0, "{what}");
                let most = (0_u32..)
                    .zip(&cut.mesh.arcs)
                    .map(|(arc, _)| cut.mesh.arc_sharers(arc).len())
                    .max()
                    .unwrap_or(0);
                sharing += u32::from(most >= 1);
                three += u32::from(most >= 2);
            }
        }
    }
    println!("{fans} apexes: at {sharing} two legs run together, at {three} three do");
    assert!(fans >= 250, "only {fans} apexes on the torso");
    assert!(
        sharing >= 10 && three >= 1,
        "{sharing} and {three} of {fans}"
    );
}

// ---------------------------------------------------------------------------
// Sets of lines
// ---------------------------------------------------------------------------

/// What the sets of a sample came to.
#[derive(Debug, Default)]
struct SetTotals {
    sets: u32,
    lines: u32,
    regions: u32,
    arcs: u32,
    shared_arcs: u32,
    crossings: u32,
    /// Regions under [`REGION_MIN_MM2`], and triangles without area.
    small_regions: u32,
    zero_area: u32,
    self_contact: u32,
    overlap: u32,
    /// Triangles of the cut meshes checked in full, and those with an angle under 1°.
    faces: u64,
    slivers: u64,
}

/// A point of the torso moved, one time in eight, onto the nearest corner of its face or
/// onto a side: lines start on vertices and edges wherever they snap.
fn snapped(rng: &mut Rng, point: SurfacePoint) -> SurfacePoint {
    let [u, v] = point.uv;
    let moved = match rng.below(16) {
        0 => SurfacePoint::new(
            point.face,
            [u.round(), if u < 0.5 { v.round() } else { 0.0 }],
        ),
        1 => SurfacePoint::new(point.face, [u, 0.0]),
        _ => None,
    };
    moved.unwrap_or(point)
}

/// A set of lines as a person draws a garment: a ring or two around the torso, lines down
/// it, lines from the nodes of the lines already there (taut, to two points close to each
/// other: the fans of G1), a line across. Taut and soft, with nodes on vertices and edges.
fn random_set(body: &Body, rng: &mut Rng) -> Vec<SurfacePath> {
    let mut tracer = Tracer::new(body);
    let mut lines = Vec::new();
    let mut nodes: Vec<SurfacePoint> = Vec::new();
    let turn = std::f32::consts::TAU;
    // Rings: closed soft lines through six nodes at one height, give or take.
    for _ in 0..=rng.below(2) {
        let y = rng.range(900.0, 1250.0);
        let start = rng.range(0.0, turn);
        let mut around = Vec::new();
        for k in 0..6_u8 {
            let angle = start + turn * f32::from(k) / 6.0;
            if let Some(point) = body.around(y + rng.range(-12.0, 12.0), angle) {
                around.push(snapped(rng, point));
            }
        }
        if around.len() == 6 {
            lines.push(tracer.line(&around, CurveKind::Spline, true));
            nodes.extend(around);
        }
    }
    // Lines down the torso, through two or three nodes.
    for _ in 0..2 + rng.below(3) {
        let angle = rng.range(0.0, turn);
        let (top, bottom) = (rng.range(1180.0, 1360.0), rng.range(850.0, 1000.0));
        let count = 2 + rng.below(2);
        let mut down = Vec::new();
        for k in 0..count {
            #[allow(clippy::cast_precision_loss)]
            let t = k as f32 / (count - 1) as f32;
            let drift = rng.range(-0.1, 0.1) * t;
            if let Some(point) = body.around(top + (bottom - top) * t, angle + drift) {
                down.push(snapped(rng, point));
            }
        }
        if down.len() == count {
            let kind = [CurveKind::Geodesic, CurveKind::Spline][rng.below(2)];
            lines.push(tracer.line(&down, kind, false));
            nodes.extend(down);
        }
    }
    // From a node that is there already, two lines to two points close to each other.
    for _ in 0..=rng.below(3) {
        if nodes.is_empty() {
            break;
        }
        let from = nodes[rng.below(nodes.len())];
        let at = from.position(&body.topo, &body.pos);
        let (y, angle) = (
            at.y + rng.range(-220.0, 220.0),
            at.x.atan2(at.z) + rng.range(-0.8, 0.8),
        );
        let apart = rng.range(5.0, 40.0) / TORSO_RADIUS_MM;
        let (Some(first), Some(second)) = (body.around(y, angle), body.around(y, angle + apart))
        else {
            continue;
        };
        for target in [first, second] {
            if target != from {
                lines.push(tracer.line(&[from, target], CurveKind::Geodesic, false));
            }
        }
    }
    lines
}

/// Cuts one set and adds it to the totals. Every `full`-th set goes through the oracle.
fn check_set(
    body: &Body,
    rng: &mut Rng,
    ws: &mut CutWorkspace,
    full: bool,
    totals: &mut SetTotals,
) {
    let lines = random_set(body, rng);
    let cut = cut_lines(body, &lines, ws, full);
    totals.sets += 1;
    totals.lines += u32::try_from(lines.len()).expect("few lines");
    totals.regions += cut.mesh.region_count;
    totals.arcs += u32::try_from(cut.mesh.arcs.len()).expect("few arcs");
    totals.shared_arcs += u32::try_from(cut.shared_arcs()).expect("few arcs");
    totals.crossings += cut.overlay.node_count() - cut.overlay.path_node_count();
    for (key, defect) in cut.overlay.defects() {
        match defect {
            CurveDefect::SelfContact { .. } => totals.self_contact += 1,
            CurveDefect::Overlap { .. } => totals.overlap += 1,
            other => panic!("{}, line {key}: {other:?}", body.name()),
        }
    }
    // Small regions are counted, not refused: three lines that cross close to one point
    // leave a small triangle, and a taut line from a node of a soft one to a point a
    // millimetre from it leaves slivers. The lines of G1 are those of `check_fan`.
    let small = cut.areas.iter().filter(|&&area| area < REGION_MIN_MM2);
    totals.small_regions += u32::try_from(small.count()).expect("few regions");
    totals.zero_area += cut.zero_area;
    if let Some(report) = &cut.report {
        totals.faces += u64::from(report.faces - body.topo.face_count() + report.split_faces);
        totals.slivers += u64::from(report.sliver_faces);
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(6))]

    /// Sets of traced lines, on the skin and on the form, cut into a mesh that passes the
    /// oracle of `mou-mesh`.
    #[test]
    fn traced_lines_cut_into_a_mesh(seed in any::<u64>()) {
        let mut rng = Rng(seed);
        let mut ws = CutWorkspace::new();
        let mut totals = SetTotals::default();
        for body in BODIES.iter().chain(FORMS.iter()) {
            check_set(body, &mut rng, &mut ws, true, &mut totals);
        }
    }
}

/// Two hundred and ten sets at the three sizes, one in five through the oracle: no cut
/// fails, no line is refused but those that touch themselves, no triangle without area
/// comes out, and the sample has what it is meant to have (regions, crossings, shared
/// arcs).
#[test]
fn the_sets_of_the_fixed_sample_cut_into_meshes() {
    let mut totals = SetTotals::default();
    for body in BODIES.iter() {
        let mut rng = Rng(0x5E75 ^ u64::from(body.size));
        let mut ws = CutWorkspace::new();
        for set in 0..70 {
            check_set(body, &mut rng, &mut ws, set % 5 == 0, &mut totals);
        }
    }
    println!("{totals:?}");
    assert_eq!(totals.sets, 210);
    assert!(totals.regions > 2 * totals.sets, "{totals:?}");
    assert!(totals.crossings > totals.sets, "{totals:?}");
    assert!(totals.shared_arcs >= 4, "{totals:?}");
    assert_eq!((totals.overlap, totals.zero_area), (0, 0), "{totals:?}");
}

// ---------------------------------------------------------------------------
// The middle line (M3-T15)
// ---------------------------------------------------------------------------

/// The point of the centre front at height `y`, mm: inside the edge of the middle line that
/// crosses that height on the front of the torso, at its middle, on the centre to the bit
/// ([`MirrorScene::centre_point`]).
fn centre_at(body: &Body, mirror: &mou_core::scene::MirrorScene, y: f32) -> SurfacePoint {
    let path = &mirror.centre_paths()[0];
    let height = |p: &PathPoint| match *p {
        PathPoint::Vertex(v) => body.pos[v.index()],
        _ => Vec3A::NAN,
    };
    let segment = path
        .points
        .windows(2)
        .position(|w| {
            let (a, b) = (height(&w[0]), height(&w[1]));
            a.z > 0.0 && b.z > 0.0 && (a.y.min(b.y)..=a.y.max(b.y)).contains(&y)
        })
        .expect("the centre front crosses that height");
    let segment = u32::try_from(segment).expect("a short path");
    mirror
        .centre_point(&body.topo, 0, segment, 0.5)
        .expect("a segment of the centre")
}

/// A half front closed by the middle line, at the three sizes on the skin and on the form,
/// also where the middle line leaves the plane by hundredths of a millimetre (M3-T10): one
/// line from a point inside an edge of the centre at the bust, out to the side, down and back
/// to a point inside an edge of the centre at the waist; with the two centres, the cut passes
/// the oracle, and a point of the half front and its mirror image are in two regions, the
/// half front a few dm². Without the centres they are one region.
#[test]
fn a_line_that_ends_on_the_middle_line_closes_its_zone_with_it() {
    let asset = asset();
    let mirror = mou_core::scene::MirrorScene::new(&asset);
    let mut ws = CutWorkspace::new();
    for body in BODIES.iter().chain(FORMS.iter()) {
        let (top, bottom) = (body.bust.y + 40.0, body.waist_y + 20.0);
        let side = |y| body.facing(105.0, y, true).expect("the torso");
        let nodes = [
            centre_at(body, &mirror, top),
            side(top),
            side(bottom),
            centre_at(body, &mirror, bottom),
        ];
        let line = Tracer::new(body).line(&nodes, CurveKind::Geodesic, false);
        let [front, back] = mirror.centre_paths().clone();
        let middle = f32::midpoint(top, bottom);
        let inside = body.facing(50.0, middle, true).expect("the torso");
        let across = body.facing(-50.0, middle, true).expect("the torso");

        let cut = cut_lines(body, &[line.clone(), front, back], &mut ws, true);
        assert_eq!(cut.zero_area, 0, "{}", body.name());
        assert!(cut.overlay.defects().is_empty(), "{}", body.name());
        let (a, b) = (
            cut.mesh.region_at(inside).expect("a region"),
            cut.mesh.region_at(across).expect("a region"),
        );
        assert_ne!(a, b, "{}: the centre closes the half front", body.name());
        let area = cut.areas[a as usize];
        assert!(
            (10_000.0..100_000.0).contains(&area),
            "{}: {area} mm²",
            body.name()
        );

        let open = cut_lines(body, &[line], &mut ws, false);
        assert_eq!(
            open.mesh.region_at(inside),
            open.mesh.region_at(across),
            "{}: the line alone closes nothing",
            body.name()
        );
    }
}
