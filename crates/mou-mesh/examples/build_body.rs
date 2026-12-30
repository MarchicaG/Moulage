//! Builds the body asset from the `MakeHuman` CC0 data files (tasks M1-T10
//! and M1-T14).
//!
//! ```text
//! cargo run -p mou-mesh --example build_body -- --sources assets/sources/makehuman \
//!     --out assets/body/female-v1.moubody \
//!     [--report target/mou-body/report.json] [--scene target/mou-body/neutral.bin] [--size 44] \
//!     [--form] [--hide-arms] [--zones target/mou-body/zones.bin]
//! ```
//!
//! With `--size` the scene holds the body fitted to that Italian size
//! instead of the neutral one (task M1-T17), with the same lines drawn on
//! it; the asset written is the same. With `--form` the scene holds the
//! tailoring form of that body instead of its skin (task M2-F01): the trunk
//! of a dress stand, with the skin of arms, legs and head. With
//! `--hide-arms` the scene of a size leaves arms and hands out, to see the
//! trunk from the side.
//!
//! Steps (decisions D15, D16, D17 of `docs/plans/M1.md`):
//! 1. read `base.obj` (mesh "hm08") and the `.target` files with the two
//!    minimal parsers below;
//! 2. female shape: the base plus one third of each of the three
//!    `*-female-young` targets;
//! 3. keep the body, vertices `0..13380`, and the faces made of them; the
//!    rest of the file is helper geometry (joint cubes, eyes, teeth, hair…);
//! 4. decimetres to millimetres, soles on the plane `y = 0`;
//! 5. split every quad along its shorter diagonal;
//! 6. pair the morph targets (decr, incr), restrict them to the body and
//!    make each its own mirror image to the bit (`symmetrize_target`);
//! 7. find landmarks, reference lines and measurement rings with the
//!    recipes of `mou_mesh::body::recipes`, from the surface and from the
//!    centres of the arm joints (the joint cubes of `base.obj`);
//! 8. find the zone of every face (head, hands, feet, arms) with the
//!    recipes of `mou_mesh::body::zones`, from the references and from the
//!    height of the ankle joints (task M2-T02);
//! 9. encode; measure the mesh and write the report.
//!
//! Same inputs, same bytes. The tool **stops without writing the asset** when
//! the mesh is not an oriented manifold, when the stature is outside
//! 1.5–1.9 m, when the arms are outside 30–60° from the vertical or when a
//! recipe cannot place a reference where it belongs: the report and the
//! scene are still written, to look at what is wrong.
//!
//! The scene holds the body and, drawn on it, the reference lines, the path
//! of the shoulder width and the landmarks: render it from the front, the
//! side and the back with the `snapshot` example of `mou-render` and look at
//! it before publishing an asset. `--zones` writes a second scene, with the
//! faces of every zone dotted in its colour and the limits between zones
//! drawn: look at that one too.
//!
//! The source files are untrusted data: they are only parsed, by the code
//! below, which reports malformed input as an error and never executes or
//! interprets anything. Only data files are read, never `MakeHuman` code.
//!
//! The test `tests/body_asset.rs` includes this file as a module to rebuild
//! the asset and to exercise the parsers.

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};

use glam::{DVec3, Vec3A};
use mou_mesh::body::zones::{FaceZone, body_zones};
use mou_mesh::body::{
    ArmJoints, BODY_FEMALE_V1, BodyAsset, BodyJoints, Fitter, FormStencil, FormWorkspace,
    LandmarkKey, MeasureDef, MeasureKey, MorphTarget, MorphWeights, RefLineKey, SIZES_IT, SizeRow,
    TargetAxis, TargetKey, TargetSide, apply_form, apply_morph, body_references, triangulate_quads,
};
use mou_mesh::{Bvh, SurfacePath, Topology};

/// Vertices `0..BODY_VERTEX_COUNT` of `base.obj` are the visible body; the
/// ones after are helper geometry.
pub const BODY_VERTEX_COUNT: u32 = 13_380;

/// The unit of the `MakeHuman` files is the decimetre.
const MM_PER_UNIT: f64 = 100.0;

/// Stature the body must have, mm (stop condition of the task).
pub const HEIGHT_RANGE_MM: [f64; 2] = [1500.0, 1900.0];

/// Angle between the arm (shoulder to wrist) and the vertical the body must
/// have, degrees (stop condition of the task): an A-pose.
pub const ARM_ANGLE_RANGE_DEG: [f64; 2] = [30.0, 60.0];

/// A source file larger than this is refused before it is read.
const MAX_SOURCE_BYTES: u64 = 64 << 20;

/// Area, mm², under which a triangle counts as degenerate in the report.
const DEGENERATE_AREA_MM2: f64 = 1e-4;

/// The base mesh, relative to the sources directory.
pub const BASE_OBJ: &str = "makehuman/data/3dobjs/base.obj";
const TARGETS_DIR: &str = "makehuman/data/targets";

/// The three targets whose average is the female shape (decision D17).
const FEMALE_FORM: [&str; 3] = [
    "macrodetails/african-female-young.target",
    "macrodetails/asian-female-young.target",
    "macrodetails/caucasian-female-young.target",
];

/// File of a morph target, relative to the targets directory.
fn target_file(key: TargetKey) -> String {
    // The measure targets are named decr/incr, the macro ones min/max.
    let (side, extreme) = match key.side {
        TargetSide::Decr => ("decr", "min"),
        TargetSide::Incr => ("incr", "max"),
    };
    let measure = |name: &str| format!("measure/measure-{name}-{side}.target");
    match key.axis {
        TargetAxis::Weight => {
            format!("macrodetails/universal-female-young-averagemuscle-{extreme}weight.target")
        }
        TargetAxis::Height => format!(
            "macrodetails/height/female-young-averagemuscle-averageweight-{extreme}height.target"
        ),
        TargetAxis::Cup => format!(
            "breast/female-young-averagemuscle-averageweight-{extreme}cup-averagefirmness.target"
        ),
        TargetAxis::BustCirc => measure("bust-circ"),
        TargetAxis::UnderbustCirc => measure("underbust-circ"),
        TargetAxis::WaistCirc => measure("waist-circ"),
        TargetAxis::HipsCirc => measure("hips-circ"),
        TargetAxis::ShoulderDist => measure("shoulder-dist"),
        TargetAxis::NeckHeight => measure("neck-height"),
        TargetAxis::NapeToWaist => measure("napetowaist-dist"),
        TargetAxis::WaistToHip => measure("waisttohip-dist"),
        TargetAxis::UpperArmLength => measure("upperarm-length"),
        TargetAxis::LowerArmLength => measure("lowerarm-length"),
        TargetAxis::UpperLegHeight => measure("upperleg-height"),
        TargetAxis::LowerLegHeight => measure("lowerleg-height"),
    }
}

// ---------------------------------------------------------------------------
// Parsers
// ---------------------------------------------------------------------------

/// What this tool needs of a Wavefront OBJ file: positions, polygons and the
/// group of each polygon.
#[derive(Debug, Default)]
pub struct ObjMesh {
    pub vertices: Vec<DVec3>,
    /// Group names; index 0 is the unnamed group of faces before any `g`.
    pub groups: Vec<String>,
    pub faces: Vec<ObjFace>,
}

#[derive(Debug)]
pub struct ObjFace {
    /// Index into [`ObjMesh::groups`].
    pub group: usize,
    /// Zero-based vertex indices, all in range.
    pub vertices: Vec<u32>,
}

/// A finite decimal number, or `None`.
fn parse_number(field: Option<&str>) -> Option<f64> {
    field?.parse::<f64>().ok().filter(|x| x.is_finite())
}

/// Three numbers and nothing else.
fn parse_vector<'a>(mut fields: impl Iterator<Item = &'a str>) -> Option<DVec3> {
    let v = DVec3::new(
        parse_number(fields.next())?,
        parse_number(fields.next())?,
        parse_number(fields.next())?,
    );
    fields.next().is_none().then_some(v)
}

/// Parses the subset of OBJ that `base.obj` uses: `v`, `g`, `f` with
/// `index` or `index/…` corners (one-based, absolute); `vt`, `vn`, `s`, `o`,
/// `usemtl`, `mtllib` and comments are skipped. Anything else is an error.
///
/// # Errors
/// The line and what is wrong with it.
pub fn parse_obj(text: &str) -> Result<ObjMesh, String> {
    let mut mesh = ObjMesh {
        groups: vec![String::new()],
        ..ObjMesh::default()
    };
    let mut group = 0;
    for (number, line) in text.lines().enumerate() {
        let bad = |what: &str| format!("line {}: {what}", number + 1);
        let mut fields = line.split_ascii_whitespace();
        match fields.next() {
            None | Some("vt" | "vn" | "s" | "o" | "usemtl" | "mtllib") => {}
            Some(comment) if comment.starts_with('#') => {}
            Some("v") => {
                let v = parse_vector(fields).ok_or_else(|| bad("expected `v x y z`"))?;
                mesh.vertices.push(v);
            }
            Some("g") => {
                let name = fields.collect::<Vec<_>>().join(" ");
                group = if let Some(found) = mesh.groups.iter().position(|g| *g == name) {
                    found
                } else {
                    mesh.groups.push(name);
                    mesh.groups.len() - 1
                };
            }
            Some("f") => {
                let mut vertices = Vec::with_capacity(4);
                for corner in fields {
                    let index = corner.split('/').next().unwrap_or_default();
                    let index = index
                        .parse::<u32>()
                        .ok()
                        .and_then(|i| i.checked_sub(1))
                        .ok_or_else(|| bad("a face corner is not a positive vertex number"))?;
                    vertices.push(index);
                }
                if vertices.len() < 3 {
                    return Err(bad("a face with fewer than three corners"));
                }
                mesh.faces.push(ObjFace { group, vertices });
            }
            Some(other) => return Err(bad(&format!("unknown record {other:?}"))),
        }
    }
    let count = u32::try_from(mesh.vertices.len()).map_err(|_| "too many vertices".to_owned())?;
    for (index, face) in mesh.faces.iter().enumerate() {
        if face.vertices.iter().any(|&v| v >= count) {
            return Err(format!(
                "face {index} refers to a vertex the file does not have"
            ));
        }
    }
    Ok(mesh)
}

/// Parses a `MakeHuman` `.target` file: one `index dx dy dz` per line, the
/// displacement of a vertex of the base mesh in decimetres; `#` starts a
/// comment. Indices must be strictly increasing and below `vertex_count`.
///
/// # Errors
/// The line and what is wrong with it.
pub fn parse_target(text: &str, vertex_count: usize) -> Result<Vec<(u32, DVec3)>, String> {
    let mut out: Vec<(u32, DVec3)> = Vec::new();
    for (number, line) in text.lines().enumerate() {
        let bad = |what: &str| format!("line {}: {what}", number + 1);
        let mut fields = line.split_ascii_whitespace();
        let Some(first) = fields.next() else { continue };
        if first.starts_with('#') {
            continue;
        }
        let index = first
            .parse::<u32>()
            .ok()
            .filter(|&i| (i as usize) < vertex_count)
            .ok_or_else(|| bad("expected the number of a vertex of the mesh"))?;
        if out.last().is_some_and(|&(last, _)| last >= index) {
            return Err(bad("vertex numbers are not strictly increasing"));
        }
        let delta = parse_vector(fields).ok_or_else(|| bad("expected `index dx dy dz`"))?;
        out.push((index, delta));
    }
    Ok(out)
}

fn read_text(path: &Path) -> Result<String, String> {
    let at = |e: &dyn std::fmt::Display| format!("{}: {e}", path.display());
    let size = std::fs::metadata(path).map_err(|e| at(&e))?.len();
    if size > MAX_SOURCE_BYTES {
        return Err(at(&format!("{size} bytes, larger than any source file")));
    }
    let bytes = std::fs::read(path).map_err(|e| at(&e))?;
    String::from_utf8(bytes).map_err(|e| at(&e))
}

// ---------------------------------------------------------------------------
// Report
// ---------------------------------------------------------------------------

/// How the edges of a polygon mesh are shared.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct EdgeCensus {
    pub edges: usize,
    /// Edges with one polygon.
    pub boundary: usize,
    /// Edges with more than two polygons.
    pub non_manifold: usize,
    /// Edges whose two polygons traverse them in the same direction.
    pub misoriented: usize,
}

/// What only a valid topology can tell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TopologyStats {
    pub edges: u32,
    pub boundary_loops: u32,
    pub euler_characteristic: i32,
    pub bvh_depth: u32,
    pub bvh_nodes: usize,
}

/// Shape of the triangles of the neutral body. Lengths in mm.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct GeometryStats {
    pub min: [f64; 3],
    pub max: [f64; 3],
    pub height_mm: f64,
    /// Volume enclosed, litres; positive when the faces are counter-clockwise
    /// seen from outside.
    pub signed_volume_l: f64,
    pub min_area_mm2: f64,
    /// Smallest height of a triangle over its longest side.
    pub min_altitude_mm: f64,
    /// Largest ratio between the longest side of a triangle and that height.
    pub max_aspect: f64,
    pub degenerate_triangles: usize,
    pub min_edge_mm: f64,
    pub mean_edge_mm: f64,
    pub max_edge_mm: f64,
}

/// Pose of one arm and one leg, from the centres of the joint cubes of
/// `base.obj`. Angles in degrees.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct LimbPose {
    pub shoulder_mm: [f64; 3],
    pub elbow_mm: [f64; 3],
    pub wrist_mm: [f64; 3],
    /// Shoulder to wrist against the downward vertical: the stop condition.
    pub arm_from_vertical_deg: f64,
    /// Shoulder to elbow against the downward vertical.
    pub upper_arm_from_vertical_deg: f64,
    /// Angle between upper arm and forearm; 0 is a straight arm.
    pub elbow_flexion_deg: f64,
    /// How much the forearm points forward, out of the frontal plane.
    pub forearm_forward_deg: f64,
    /// Hip joint to ankle against the downward vertical.
    pub leg_from_vertical_deg: f64,
}

/// Mirror symmetry through the plane `x = 0`.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct SymmetryStats {
    /// Vertices exactly on the plane.
    pub vertices_on_plane: usize,
    /// Vertices whose mirror image is not exactly another vertex.
    pub vertices_without_exact_mirror: usize,
    /// Largest distance from the mirror image of a vertex to the nearest vertex.
    pub max_deviation_mm: f64,
    /// Triangles whose mirror image is not a triangle; `None` when the
    /// vertices are not exactly symmetric.
    pub asymmetric_triangles: Option<usize>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TargetStats {
    pub key: TargetKey,
    pub file: String,
    /// Entries of the file, helper geometry included.
    pub source_entries: usize,
    /// Entries kept: on the body and not zero.
    pub entries: usize,
    pub runs: usize,
    pub max_delta_mm: f64,
    /// What `symmetrize_target` repaired: entries of vertices of the plane
    /// of symmetry that moved sideways, and the largest such move; pairs of
    /// mirror vertices whose displacements were not mirror images to the
    /// bit, and the largest distance between one and the image of the other.
    pub midline_sideways: usize,
    pub midline_sideways_mm: f64,
    pub asymmetric_pairs: usize,
    pub asymmetry_mm: f64,
    /// With this target fully applied to the neutral (weight 1): the smallest
    /// triangle height, the stature, and the height of the lowest point (0 on
    /// the neutral: a target that moves the soles moves the ground).
    pub min_altitude_mm: f64,
    pub height_mm: f64,
    pub ground_mm: f64,
}

/// Where the references are on the neutral body. Lengths in mm.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct ReferenceStats {
    /// Position of every landmark.
    pub landmarks: Vec<(LandmarkKey, [f64; 3])>,
    /// Number of points and length of every line.
    pub lines: Vec<(RefLineKey, usize, f64)>,
    /// The eight measurements, in the order of [`MeasureKey`].
    pub measures: [f64; MeasureKey::COUNT],
}

/// The zones of the faces of the body.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct ZoneStats {
    /// Height of the ankle joints, the upper limit of the feet.
    pub ankle_height_mm: f64,
    /// Faces in no zone, then in each zone in the order of [`ZONES`].
    pub faces: [usize; 1 + ZONES.len()],
}

/// The zones, with their names in the report.
pub const ZONES: [(FaceZone, &str); 4] = [
    (FaceZone::HEAD, "head"),
    (FaceZone::HAND, "hand"),
    (FaceZone::FOOT, "foot"),
    (FaceZone::ARM, "arm"),
];

/// Everything the task asks to measure.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Report {
    pub obj_vertices: usize,
    pub obj_faces: usize,
    pub obj_groups: usize,
    pub body_quads: usize,
    /// Faces of the body that are not quads.
    pub body_non_quads: usize,
    /// Faces that use both body and helper vertices.
    pub mixed_faces: usize,
    pub unused_body_vertices: usize,
    pub quad_edges: EdgeCensus,
    pub components: usize,
    pub triangles: usize,
    pub diagonal_ties: u32,
    /// Why the triangles are not an oriented manifold, if they are not.
    pub manifold_defect: Option<String>,
    pub topology: Option<TopologyStats>,
    pub geometry: GeometryStats,
    /// Left, right.
    pub limbs: [LimbPose; 2],
    pub symmetry: SymmetryStats,
    pub targets: Vec<TargetStats>,
    /// `None` when the recipes could not place the references.
    pub references: Option<ReferenceStats>,
    /// `None` when the recipes could not find the zones.
    pub zones: Option<ZoneStats>,
    pub topology_hash: Option<u64>,
    pub asset_bytes: Option<usize>,
    /// Size after `gzip -9`, when the system has `gzip`.
    pub asset_gzip_bytes: Option<usize>,
    /// Stop conditions that hold; empty when the body is fit to be used.
    pub stops: Vec<String>,
}

/// Counts how the edges of the polygons are shared, without assuming a manifold.
fn edge_census<'a>(polygons: impl Iterator<Item = &'a [u32]>) -> EdgeCensus {
    // (smaller vertex, larger vertex, runs from the smaller to the larger).
    let mut sides: Vec<(u32, u32, bool)> = Vec::new();
    for polygon in polygons {
        for (i, &a) in polygon.iter().enumerate() {
            let b = polygon[(i + 1) % polygon.len()];
            sides.push((a.min(b), a.max(b), a < b));
        }
    }
    sides.sort_unstable();
    let mut census = EdgeCensus::default();
    for edge in sides.chunk_by(|x, y| (x.0, x.1) == (y.0, y.1)) {
        census.edges += 1;
        match edge {
            [_] => census.boundary += 1,
            [x, y] => census.misoriented += usize::from(x.2 == y.2),
            _ => census.non_manifold += 1,
        }
    }
    census
}

/// Number of connected components of the polygons (vertices joined by a polygon).
fn component_count<'a>(vertex_count: usize, polygons: impl Iterator<Item = &'a [u32]>) -> usize {
    fn find(parent: &mut [usize], mut x: usize) -> usize {
        while parent[x] != x {
            parent[x] = parent[parent[x]];
            x = parent[x];
        }
        x
    }
    let mut parent: Vec<usize> = (0..vertex_count).collect();
    let mut used = vec![false; vertex_count];
    for polygon in polygons {
        let first = find(&mut parent, polygon[0] as usize);
        for &v in polygon {
            used[v as usize] = true;
            let root = find(&mut parent, v as usize);
            parent[root] = first;
        }
    }
    (0..vertex_count)
        .filter(|&v| used[v] && find(&mut parent, v) == v)
        .count()
}

/// Smallest height of a triangle over its longest side, mm.
fn min_altitude(positions: &[DVec3], triangles: &[[u32; 3]]) -> f64 {
    triangles
        .iter()
        .map(|t| {
            let [a, b, c] = t.map(|v| positions[v as usize]);
            let longest = (b - a).length().max((c - b).length()).max((a - c).length());
            (b - a).cross(c - a).length() / longest
        })
        .fold(f64::INFINITY, f64::min)
}

fn geometry_stats(positions: &[DVec3], triangles: &[[u32; 3]]) -> GeometryStats {
    let mut stats = GeometryStats {
        min: [f64::INFINITY; 3],
        max: [f64::NEG_INFINITY; 3],
        min_area_mm2: f64::INFINITY,
        min_altitude_mm: f64::INFINITY,
        min_edge_mm: f64::INFINITY,
        ..GeometryStats::default()
    };
    for p in positions {
        stats.min = DVec3::from(stats.min).min(*p).to_array();
        stats.max = DVec3::from(stats.max).max(*p).to_array();
    }
    stats.height_mm = stats.max[1] - stats.min[1];
    let (mut volume, mut edge_sum) = (0.0, 0.0);
    for t in triangles {
        let [a, b, c] = t.map(|v| positions[v as usize]);
        // Divergence theorem: the volume is the sum of the signed volumes of
        // the tetrahedra from the origin to each face.
        volume += a.dot(b.cross(c)) / 6.0;
        let sides = [(b - a).length(), (c - b).length(), (a - c).length()];
        let longest = sides.iter().copied().fold(0.0, f64::max);
        let area = (b - a).cross(c - a).length() / 2.0;
        let altitude = 2.0 * area / longest;
        stats.min_area_mm2 = stats.min_area_mm2.min(area);
        stats.min_altitude_mm = stats.min_altitude_mm.min(altitude);
        stats.max_aspect = stats.max_aspect.max(longest / altitude);
        stats.degenerate_triangles += usize::from(area.is_nan() || area < DEGENERATE_AREA_MM2);
        stats.min_edge_mm = sides.iter().copied().fold(stats.min_edge_mm, f64::min);
        stats.max_edge_mm = stats.max_edge_mm.max(longest);
        edge_sum += sides.iter().sum::<f64>();
    }
    stats.signed_volume_l = volume / 1e6;
    // Every edge of a closed mesh is a side of two triangles.
    #[allow(clippy::cast_precision_loss)]
    {
        stats.mean_edge_mm = edge_sum / (3 * triangles.len()) as f64;
    }
    stats
}

/// Centre of the joint cube `name`: the mean of the vertices of its group.
fn joint(obj: &ObjMesh, positions: &[DVec3], name: &str) -> Result<DVec3, String> {
    let group = obj.groups.iter().position(|g| g == name);
    let mut vertices: Vec<u32> = obj
        .faces
        .iter()
        .filter(|f| Some(f.group) == group)
        .flat_map(|f| f.vertices.iter().copied())
        .collect();
    vertices.sort_unstable();
    vertices.dedup();
    if vertices.is_empty() {
        return Err(format!("base.obj has no group {name:?}"));
    }
    #[allow(clippy::cast_precision_loss)]
    let count = vertices.len() as f64;
    Ok(vertices
        .iter()
        .map(|&v| positions[v as usize])
        .sum::<DVec3>()
        / count)
}

fn limb_pose(obj: &ObjMesh, positions: &[DVec3], side: char) -> Result<LimbPose, String> {
    let at = |part: &str| joint(obj, positions, &format!("joint-{side}-{part}"));
    let (shoulder, elbow, wrist) = (at("shoulder")?, at("elbow")?, at("hand")?);
    let (hip, ankle) = (at("upper-leg")?, at("ankle")?);
    let degrees = |u: DVec3, v: DVec3| u.angle_between(v).to_degrees();
    let forearm = wrist - elbow;
    Ok(LimbPose {
        shoulder_mm: shoulder.to_array(),
        elbow_mm: elbow.to_array(),
        wrist_mm: wrist.to_array(),
        arm_from_vertical_deg: degrees(wrist - shoulder, DVec3::NEG_Y),
        upper_arm_from_vertical_deg: degrees(elbow - shoulder, DVec3::NEG_Y),
        elbow_flexion_deg: degrees(elbow - shoulder, forearm),
        forearm_forward_deg: (forearm.z / forearm.length()).asin().to_degrees(),
        leg_from_vertical_deg: degrees(ankle - hip, DVec3::NEG_Y),
    })
}

/// Bit patterns of a position, with `-0.0` folded onto `0.0`.
fn position_key(p: Vec3A) -> [u32; 3] {
    p.to_array().map(|x| (x + 0.0).to_bits())
}

fn symmetry_stats(positions: &[Vec3A], triangles: &[[u32; 3]]) -> SymmetryStats {
    let mirror_of = |p: Vec3A| Vec3A::new(-p.x, p.y, p.z);
    let by_position: HashMap<[u32; 3], u32> = (0_u32..)
        .zip(positions)
        .map(|(i, &p)| (position_key(p), i))
        .collect();
    let mirror: Vec<Option<u32>> = positions
        .iter()
        .map(|&p| by_position.get(&position_key(mirror_of(p))).copied())
        .collect();

    let mut stats = SymmetryStats {
        vertices_on_plane: positions.iter().filter(|p| p.x == 0.0).count(),
        vertices_without_exact_mirror: mirror.iter().filter(|m| m.is_none()).count(),
        ..SymmetryStats::default()
    };
    // Only for the vertices without an exact mirror: nearest vertex, by brute force.
    for (&p, _) in positions.iter().zip(&mirror).filter(|(_, m)| m.is_none()) {
        let image = mirror_of(p);
        let nearest = positions
            .iter()
            .map(|&q| f64::from(q.distance(image)))
            .fold(f64::INFINITY, f64::min);
        stats.max_deviation_mm = stats.max_deviation_mm.max(nearest);
    }
    if stats.vertices_without_exact_mirror == 0 {
        // A triangle up to rotation of its corners, starting from the smallest.
        let canonical = |[a, b, c]: [u32; 3]| {
            if a <= b && a <= c {
                [a, b, c]
            } else if b <= c {
                [b, c, a]
            } else {
                [c, a, b]
            }
        };
        let faces: HashSet<[u32; 3]> = triangles.iter().map(|&t| canonical(t)).collect();
        let image = |v: u32| mirror[v as usize].unwrap_or(v);
        // Mirroring reverses the winding.
        let missing = triangles
            .iter()
            .filter(|&&[a, b, c]| !faces.contains(&canonical([image(a), image(c), image(b)])))
            .count();
        stats.asymmetric_triangles = Some(missing);
    }
    stats
}

/// Size of `bytes` after `gzip -9`, if the system has `gzip`.
fn gzip_size(bytes: &[u8]) -> Option<usize> {
    let mut child = Command::new("gzip")
        .args(["-9", "-c"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut stdin = child.stdin.take()?;
    let input = bytes.to_vec();
    // Feed from another thread: gzip writes while it reads.
    let feeder = std::thread::spawn(move || stdin.write_all(&input));
    let output = child.wait_with_output().ok()?;
    feeder.join().ok()?.ok()?;
    output.status.success().then_some(output.stdout.len())
}

// --- JSON -------------------------------------------------------------------

/// A JSON value; just enough to write the report.
enum Json {
    Null,
    Bool(bool),
    Int(i128),
    Num(f64),
    Str(String),
    Arr(Vec<Json>),
    Obj(Vec<(&'static str, Json)>),
}

macro_rules! json_from_int {
    ($($t:ty),*) => {$(
        impl From<$t> for Json {
            fn from(value: $t) -> Self {
                // Every count of the report fits in i128.
                #[allow(clippy::cast_possible_wrap, clippy::cast_lossless)]
                Self::Int(value as i128)
            }
        }
    )*};
}
json_from_int!(usize, u32, i32);

impl From<f64> for Json {
    fn from(value: f64) -> Self {
        Self::Num(value)
    }
}

impl From<bool> for Json {
    fn from(value: bool) -> Self {
        Self::Bool(value)
    }
}

impl From<&str> for Json {
    fn from(value: &str) -> Self {
        Self::Str(value.to_owned())
    }
}

impl From<[f64; 3]> for Json {
    fn from(value: [f64; 3]) -> Self {
        Self::Arr(value.into_iter().map(Self::Num).collect())
    }
}

impl<T: Into<Json>> From<Option<T>> for Json {
    fn from(value: Option<T>) -> Self {
        value.map_or(Self::Null, Into::into)
    }
}

impl Json {
    fn write(&self, out: &mut String, depth: usize) {
        let pad = |out: &mut String, depth: usize| out.push_str(&"  ".repeat(depth));
        match self {
            Self::Bool(b) => _ = write!(out, "{b}"),
            Self::Int(i) => _ = write!(out, "{i}"),
            // Six decimals are plenty for mm and degrees.
            Self::Num(x) if x.is_finite() => _ = write!(out, "{}", (x * 1e6).round() / 1e6),
            // JSON has no NaN or infinity.
            Self::Null | Self::Num(_) => out.push_str("null"),
            Self::Str(s) => {
                out.push('"');
                for c in s.chars() {
                    match c {
                        '"' => out.push_str("\\\""),
                        '\\' => out.push_str("\\\\"),
                        c if u32::from(c) < 0x20 => _ = write!(out, "\\u{:04x}", u32::from(c)),
                        c => out.push(c),
                    }
                }
                out.push('"');
            }
            Self::Arr(items) if items.iter().all(|i| matches!(i, Self::Num(_))) => {
                out.push('[');
                for (n, item) in items.iter().enumerate() {
                    out.push_str(if n == 0 { "" } else { ", " });
                    item.write(out, depth);
                }
                out.push(']');
            }
            Self::Arr(items) => {
                out.push('[');
                for (n, item) in items.iter().enumerate() {
                    out.push_str(if n == 0 { "\n" } else { ",\n" });
                    pad(out, depth + 1);
                    item.write(out, depth + 1);
                }
                out.push('\n');
                pad(out, depth);
                out.push(']');
            }
            Self::Obj(fields) => {
                out.push('{');
                for (n, (name, value)) in fields.iter().enumerate() {
                    out.push_str(if n == 0 { "\n" } else { ",\n" });
                    pad(out, depth + 1);
                    _ = write!(out, "\"{name}\": ");
                    value.write(out, depth + 1);
                }
                out.push('\n');
                pad(out, depth);
                out.push('}');
            }
        }
    }
}

/// Name of a target in the report, e.g. `WaistCirc-incr`.
fn key_name(key: TargetKey) -> String {
    let side = match key.side {
        TargetSide::Decr => "decr",
        TargetSide::Incr => "incr",
    };
    format!("{:?}-{side}", key.axis)
}

impl EdgeCensus {
    fn json(&self) -> Json {
        Json::Obj(vec![
            ("edges", self.edges.into()),
            ("boundary_edges", self.boundary.into()),
            ("non_manifold_edges", self.non_manifold.into()),
            ("misoriented_edges", self.misoriented.into()),
        ])
    }
}

impl TopologyStats {
    fn json(&self) -> Json {
        Json::Obj(vec![
            ("edges", self.edges.into()),
            ("boundary_loops", self.boundary_loops.into()),
            ("euler_characteristic", self.euler_characteristic.into()),
            ("bvh_depth", self.bvh_depth.into()),
            ("bvh_nodes", self.bvh_nodes.into()),
        ])
    }
}

impl GeometryStats {
    fn json(&self) -> Json {
        Json::Obj(vec![
            ("bounds_min_mm", self.min.into()),
            ("bounds_max_mm", self.max.into()),
            ("height_mm", self.height_mm.into()),
            ("signed_volume_l", self.signed_volume_l.into()),
            (
                "faces_counter_clockwise",
                (self.signed_volume_l > 0.0).into(),
            ),
            ("min_triangle_area_mm2", self.min_area_mm2.into()),
            ("min_triangle_altitude_mm", self.min_altitude_mm.into()),
            ("max_triangle_aspect", self.max_aspect.into()),
            ("degenerate_triangles", self.degenerate_triangles.into()),
            ("min_edge_mm", self.min_edge_mm.into()),
            ("mean_edge_mm", self.mean_edge_mm.into()),
            ("max_edge_mm", self.max_edge_mm.into()),
        ])
    }
}

impl LimbPose {
    fn json(&self) -> Json {
        Json::Obj(vec![
            ("shoulder_mm", self.shoulder_mm.into()),
            ("elbow_mm", self.elbow_mm.into()),
            ("wrist_mm", self.wrist_mm.into()),
            ("arm_from_vertical_deg", self.arm_from_vertical_deg.into()),
            (
                "upper_arm_from_vertical_deg",
                self.upper_arm_from_vertical_deg.into(),
            ),
            ("elbow_flexion_deg", self.elbow_flexion_deg.into()),
            ("forearm_forward_deg", self.forearm_forward_deg.into()),
            ("leg_from_vertical_deg", self.leg_from_vertical_deg.into()),
        ])
    }
}

impl SymmetryStats {
    fn json(&self) -> Json {
        Json::Obj(vec![
            ("vertices_on_plane", self.vertices_on_plane.into()),
            (
                "vertices_without_exact_mirror",
                self.vertices_without_exact_mirror.into(),
            ),
            ("max_deviation_mm", self.max_deviation_mm.into()),
            ("asymmetric_triangles", self.asymmetric_triangles.into()),
        ])
    }
}

impl TargetStats {
    fn json(&self) -> Json {
        Json::Obj(vec![
            ("key", Json::Str(key_name(self.key))),
            ("file", self.file.as_str().into()),
            ("source_entries", self.source_entries.into()),
            ("entries", self.entries.into()),
            ("runs", self.runs.into()),
            ("max_delta_mm", self.max_delta_mm.into()),
            ("midline_sideways", self.midline_sideways.into()),
            ("midline_sideways_mm", self.midline_sideways_mm.into()),
            ("asymmetric_pairs", self.asymmetric_pairs.into()),
            ("asymmetry_mm", self.asymmetry_mm.into()),
            ("min_altitude_mm", self.min_altitude_mm.into()),
            ("height_mm", self.height_mm.into()),
            ("ground_mm", self.ground_mm.into()),
        ])
    }
}

impl ReferenceStats {
    fn json(&self, height_mm: f64) -> Json {
        let landmarks = self.landmarks.iter().map(|(key, at)| {
            Json::Obj(vec![
                ("key", Json::Str(format!("{key:?}"))),
                ("position_mm", (*at).into()),
                ("height_over_stature", (at[1] / height_mm).into()),
            ])
        });
        let lines = self.lines.iter().map(|(key, points, length)| {
            Json::Obj(vec![
                ("key", Json::Str(format!("{key:?}"))),
                ("closed", key.is_closed().into()),
                ("points", (*points).into()),
                ("length_mm", (*length).into()),
            ])
        });
        let measures = MeasureKey::ALL.iter().zip(self.measures).map(|(key, mm)| {
            Json::Obj(vec![
                ("key", Json::Str(format!("{key:?}"))),
                ("neutral_mm", mm.into()),
            ])
        });
        Json::Obj(vec![
            ("landmarks", Json::Arr(landmarks.collect())),
            ("lines", Json::Arr(lines.collect())),
            ("measures", Json::Arr(measures.collect())),
        ])
    }
}

impl ZoneStats {
    /// One line of text for the terminal.
    fn summary(&self) -> String {
        let names = std::iter::once("none").chain(ZONES.iter().map(|zone| zone.1));
        let faces: Vec<String> = names
            .zip(self.faces)
            .map(|(name, count)| format!("{name} {count}"))
            .collect();
        format!(
            "zones: ankle at {:.1} mm; faces: {}",
            self.ankle_height_mm,
            faces.join(", ")
        )
    }

    fn json(&self) -> Json {
        let names = std::iter::once("none").chain(ZONES.iter().map(|zone| zone.1));
        let faces = names
            .zip(self.faces)
            .map(|(name, count)| (name, count.into()));
        Json::Obj(vec![
            ("ankle_height_mm", self.ankle_height_mm.into()),
            ("faces", Json::Obj(faces.collect())),
        ])
    }
}

impl Report {
    /// The report as JSON text. Lengths in mm, angles in degrees.
    pub fn to_json(&self) -> String {
        let source = Json::Obj(vec![
            ("obj_vertices", self.obj_vertices.into()),
            ("obj_faces", self.obj_faces.into()),
            ("obj_groups", self.obj_groups.into()),
            ("body_vertices", BODY_VERTEX_COUNT.into()),
            ("body_quads", self.body_quads.into()),
            ("body_non_quads", self.body_non_quads.into()),
            ("faces_mixing_body_and_helpers", self.mixed_faces.into()),
            ("unused_body_vertices", self.unused_body_vertices.into()),
            ("quad_mesh", self.quad_edges.json()),
            ("connected_components", self.components.into()),
        ]);
        let topology = self.topology.as_ref().map(TopologyStats::json);
        let triangulation = Json::Obj(vec![
            ("triangles", self.triangles.into()),
            ("diagonal_ties", self.diagonal_ties.into()),
            ("manifold", self.manifold_defect.is_none().into()),
            ("manifold_defect", self.manifold_defect.as_deref().into()),
            ("topology", topology.unwrap_or(Json::Null)),
        ]);
        let hash = self.topology_hash.map(|h| Json::Str(format!("{h:#018x}")));
        let asset = Json::Obj(vec![
            ("topology_hash", hash.unwrap_or(Json::Null)),
            ("bytes", self.asset_bytes.into()),
            ("gzip_bytes", self.asset_gzip_bytes.into()),
        ]);
        let pose = Json::Obj(vec![
            ("left", self.limbs[0].json()),
            ("right", self.limbs[1].json()),
        ]);
        let targets = self.targets.iter().map(TargetStats::json);
        let references = self
            .references
            .as_ref()
            .map(|r| r.json(self.geometry.height_mm));
        let zones = self.zones.as_ref().map(ZoneStats::json);
        let stops = self.stops.iter().map(|s| s.as_str().into());
        let root = Json::Obj(vec![
            ("source", source),
            ("triangulation", triangulation),
            ("geometry", self.geometry.json()),
            ("pose", pose),
            ("symmetry", self.symmetry.json()),
            ("targets", Json::Arr(targets.collect())),
            ("references", references.unwrap_or(Json::Null)),
            ("zones", zones.unwrap_or(Json::Null)),
            ("asset", asset),
            ("stops", Json::Arr(stops.collect())),
        ]);
        let mut out = String::new();
        root.write(&mut out, 0);
        out.push('\n');
        out
    }
}

// ---------------------------------------------------------------------------
// Scene for the snapshot example of mou-render
// ---------------------------------------------------------------------------

/// Area-weighted vertex normals (the cross product of two sides of a triangle
/// has the length of twice its area).
fn vertex_normals(positions: &[Vec3A], triangles: &[[u32; 3]]) -> Vec<Vec3A> {
    let mut normals = vec![Vec3A::ZERO; positions.len()];
    for t in triangles {
        let [a, b, c] = t.map(|v| positions[v as usize]);
        let n = (b - a).cross(c - a);
        for &v in t {
            normals[v as usize] += n;
        }
    }
    normals.iter().map(|n| n.normalize_or_zero()).collect()
}

/// A line of the scene: a segment drawn with round ends, `width_px` wide. A
/// segment of length zero is a dot.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SceneLine {
    pub a: Vec3A,
    pub b: Vec3A,
    pub width_px: f32,
    /// Red, green, blue, alpha.
    pub color: [u8; 4],
}

/// Width of a reference line in the control images, px.
const LINE_WIDTH_PX: f32 = 3.0;

/// Diameter of the rim and of the centre of a landmark dot, px.
const DOT_RIM_PX: f32 = 11.0;
const DOT_FILL_PX: f32 = 6.0;

const INK: [u8; 4] = [20, 20, 24, 255];
const WHITE: [u8; 4] = [255, 255, 255, 255];

/// Colour of a reference line in the control images, by what it is.
fn line_color(key: RefLineKey) -> [u8; 4] {
    use RefLineKey as R;
    match key {
        R::CenterFront | R::CenterBack => [40, 110, 255, 255],
        R::Bust | R::Underbust | R::Waist | R::Hips => [255, 130, 0, 255],
        R::SideL | R::SideR => [0, 190, 110, 255],
        R::ShoulderLineL | R::ShoulderLineR => [230, 50, 200, 255],
        R::NeckBase => [255, 215, 0, 255],
        R::ArmholeL | R::ArmholeR => [0, 200, 230, 255],
    }
}

/// The references of `asset` as lines to draw on its neutral body: every
/// reference line, the path of the shoulder width (white) and a dot on every
/// landmark.
pub fn reference_lines(asset: &BodyAsset) -> Vec<SceneLine> {
    reference_lines_on(asset, &asset.neutral)
}

/// [`reference_lines`] on the body with vertex positions `pos`: the
/// references are fixed on the topology, so they follow every size.
pub fn reference_lines_on(asset: &BodyAsset, pos: &[Vec3A]) -> Vec<SceneLine> {
    let topo = &asset.topology;
    let mut lines = Vec::new();
    let mut points = Vec::new();
    let mut draw = |path: &SurfacePath, color: [u8; 4]| {
        path.positions(topo, pos, &mut points);
        let closing = if path.closed { points.first() } else { None };
        let ends = points.iter().skip(1).chain(closing);
        for (&a, &b) in points.iter().zip(ends) {
            lines.push(SceneLine {
                a,
                b,
                width_px: LINE_WIDTH_PX,
                color,
            });
        }
    };
    for (key, path) in &asset.refs.lines {
        draw(path, line_color(*key));
    }
    for def in &asset.measures.defs {
        if let MeasureDef::PathLength { path } = def {
            draw(path, WHITE);
        }
    }
    for (_, point) in &asset.refs.landmarks {
        let at = point.position(topo, pos);
        for (width_px, color) in [(DOT_RIM_PX, INK), (DOT_FILL_PX, WHITE)] {
            lines.push(SceneLine {
                a: at,
                b: at,
                width_px,
                color,
            });
        }
    }
    lines
}

/// Colour of a zone in the control images.
fn zone_color(zone: FaceZone) -> [u8; 4] {
    match zone {
        FaceZone::HEAD => [235, 60, 60, 255],
        FaceZone::HAND => [255, 150, 0, 255],
        FaceZone::FOOT => [200, 70, 230, 255],
        FaceZone::ARM => [40, 140, 255, 255],
        _ => WHITE,
    }
}

/// Diameter of the dot on a face of a zone and width of a limit between
/// zones in the control images, px.
const ZONE_DOT_PX: f32 = 3.0;
const ZONE_LIMIT_PX: f32 = 2.0;

/// The neutral body of `asset` as a scene that shows its zones: a dot in the
/// colour of the zone at the centre of every face that has one, and the
/// edges between faces of different zones in white. Trunk and legs stay
/// bare.
pub fn zones_scene(asset: &BodyAsset) -> Vec<u8> {
    let (topo, pos) = (&asset.topology, asset.neutral.as_slice());
    let zone = |face: mou_mesh::FaceId| asset.zones.get(face.index()).copied().unwrap_or_default();
    let mut lines = Vec::new();
    for (face, triangle) in (0..).map(mou_mesh::FaceId).zip(topo.triangles()) {
        if zone(face) == FaceZone::NONE {
            continue;
        }
        let [a, b, c] = triangle.map(|v| pos[v as usize]);
        let centre = (a + b + c) / 3.0;
        lines.push(SceneLine {
            a: centre,
            b: centre,
            width_px: ZONE_DOT_PX,
            color: zone_color(zone(face)),
        });
    }
    for edge in topo.edges() {
        let h = edge.halfedge();
        let Some(twin) = topo.twin(h) else { continue };
        if zone(h.face()) != zone(twin.face()) {
            let [a, b] = topo.edge_vertices(edge).map(|v| pos[v.index()]);
            lines.push(SceneLine {
                a,
                b,
                width_px: ZONE_LIMIT_PX,
                color: WHITE,
            });
        }
    }
    scene_bytes(pos, topo.triangles(), &lines)
}

/// The mesh as a `MOUSCENE1` file, the input of
/// `cargo run -p mou-render --example snapshot`: signature; vertex, index and
/// line counts; positions and normals as four `f32` per vertex; indices; lines
/// as 32 bytes each (start, width, end, colour).
pub fn scene_bytes(positions: &[Vec3A], triangles: &[[u32; 3]], lines: &[SceneLine]) -> Vec<u8> {
    let count = |n: usize| u32::try_from(n).unwrap_or(u32::MAX).to_le_bytes();
    let mut out = b"MOUSCENE1".to_vec();
    out.extend(count(positions.len()));
    out.extend(count(triangles.len() * 3));
    out.extend(count(lines.len()));
    for list in [positions, vertex_normals(positions, triangles).as_slice()] {
        for v in list {
            for x in [v.x, v.y, v.z, 0.0] {
                out.extend(x.to_le_bytes());
            }
        }
    }
    for index in triangles.iter().flatten() {
        out.extend(index.to_le_bytes());
    }
    for line in lines {
        out.extend(line.a.to_array().iter().flat_map(|x| x.to_le_bytes()));
        out.extend(line.width_px.to_le_bytes());
        out.extend(line.b.to_array().iter().flat_map(|x| x.to_le_bytes()));
        out.extend(line.color);
    }
    out
}

// ---------------------------------------------------------------------------
// Build
// ---------------------------------------------------------------------------

/// Result of [`build`].
pub struct Build {
    /// The asset and its bytes; `None` when the triangles are not a manifold.
    /// When [`Report::stops`] is not empty the asset must not be used.
    pub asset: Option<(BodyAsset, Vec<u8>)>,
    pub report: Report,
    /// The neutral body, with its references drawn on it when the recipes
    /// placed them, as a scene for the snapshot example.
    pub scene: Vec<u8>,
}

/// The centres of the arm joints the recipes use, from the joint cubes.
fn body_joints(obj: &ObjMesh, shape: &[DVec3]) -> Result<BodyJoints, String> {
    let arm = |side: char| -> Result<ArmJoints, String> {
        let at = |part: &str| joint(obj, shape, &format!("joint-{side}-{part}"));
        Ok(ArmJoints {
            shoulder: at("shoulder")?,
            elbow: at("elbow")?,
            wrist: at("hand")?,
        })
    };
    Ok(BodyJoints {
        arms: [arm('l')?, arm('r')?],
    })
}

/// Adds the references the recipes find to `asset`. A body the recipes
/// cannot read is not published (a stop condition); it is still returned,
/// without references, to look at.
fn with_references(
    asset: BodyAsset,
    joints: &BodyJoints,
    report: &mut Report,
) -> Result<BodyAsset, String> {
    match body_references(&asset.topology, &asset.neutral, joints) {
        Ok((refs, measures)) => {
            let asset = asset.with_refs(refs, measures).map_err(|e| e.to_string())?;
            report.references = Some(reference_stats(&asset));
            Ok(asset)
        }
        Err(e) => {
            report.stops.push(format!("references: {e}"));
            Ok(asset)
        }
    }
}

/// Adds the zones of the faces to `asset`, which has its references. As for
/// the references, a body the recipes cannot read is not published.
fn with_zones(
    asset: BodyAsset,
    ankle_height_mm: f64,
    report: &mut Report,
) -> Result<BodyAsset, String> {
    if !asset.refs.is_complete() {
        // Already a stop condition: the zones start from the references.
        return Ok(asset);
    }
    match body_zones(
        &asset.topology,
        &asset.neutral,
        &asset.refs,
        ankle_height_mm,
    ) {
        Ok(zones) => {
            let mut faces = [0; 1 + ZONES.len()];
            for zone in &zones {
                let index = ZONES
                    .iter()
                    .position(|(z, _)| z == zone)
                    .map_or(0, |i| i + 1);
                faces[index] += 1;
            }
            report.zones = Some(ZoneStats {
                ankle_height_mm,
                faces,
            });
            asset.with_zones(zones).map_err(|e| e.to_string())
        }
        Err(e) => {
            report.stops.push(format!("zones: {e}"));
            Ok(asset)
        }
    }
}

/// Where the references of `asset` are on its neutral body.
fn reference_stats(asset: &BodyAsset) -> ReferenceStats {
    let (topo, pos, refs) = (&asset.topology, asset.neutral.as_slice(), &asset.refs);
    let landmarks = refs.landmarks.iter().filter_map(|(key, _)| {
        let at = refs.landmark_position(*key, topo, pos)?;
        Some((*key, at.to_array()))
    });
    let lines = refs
        .lines
        .iter()
        .map(|(key, path)| (*key, path.points.len(), path.length(topo, pos)));
    ReferenceStats {
        landmarks: landmarks.collect(),
        lines: lines.collect(),
        measures: asset
            .measures
            .evaluate(refs, topo, pos)
            .unwrap_or([f64::NAN; MeasureKey::COUNT]),
    }
}

/// The female shape of every vertex of the file, helpers included, in mm with
/// the soles of the body on `y = 0`; in `f64`, before rounding.
fn female_shape(sources: &Path, obj: &ObjMesh) -> Result<Vec<DVec3>, String> {
    let mut sum = vec![DVec3::ZERO; obj.vertices.len()];
    for file in FEMALE_FORM {
        let text = read_text(&sources.join(TARGETS_DIR).join(file))?;
        let target = parse_target(&text, obj.vertices.len()).map_err(|e| format!("{file}: {e}"))?;
        for (index, delta) in target {
            sum[index as usize] += delta;
        }
    }
    let shape: Vec<DVec3> = obj
        .vertices
        .iter()
        .zip(&sum)
        .map(|(base, sum)| *base + *sum / 3.0)
        .collect();
    let ground = shape
        .iter()
        .take(BODY_VERTEX_COUNT as usize)
        .map(|p| p.y)
        .fold(f64::INFINITY, f64::min);
    Ok(shape
        .iter()
        .map(|p| DVec3::new(p.x, p.y - ground, p.z) * MM_PER_UNIT)
        .collect())
}

/// Reads the morph target `key` and restricts it to the body.
fn body_target(
    sources: &Path,
    key: TargetKey,
    obj_vertices: usize,
) -> Result<(MorphTarget, TargetStats), String> {
    let file = target_file(key);
    let text = read_text(&sources.join(TARGETS_DIR).join(&file))?;
    let entries = parse_target(&text, obj_vertices).map_err(|e| format!("{file}: {e}"))?;
    let mut target = MorphTarget {
        key,
        indices: Vec::new(),
        deltas: Vec::new(),
    };
    let mut max_delta = 0.0_f64;
    for &(index, delta) in &entries {
        // Entries that move nothing carry no information: dropped.
        if index >= BODY_VERTEX_COUNT || delta == DVec3::ZERO {
            continue;
        }
        let mm = (delta * MM_PER_UNIT).as_vec3();
        max_delta = max_delta.max(f64::from(mm.length()));
        target.indices.push(index);
        target.deltas.push(mm.to_array());
    }
    let runs = target
        .indices
        .chunk_by(|a, b| a.checked_add(1) == Some(*b))
        .count();
    let stats = TargetStats {
        key,
        file,
        source_entries: entries.len(),
        entries: target.indices.len(),
        runs,
        max_delta_mm: max_delta,
        midline_sideways: 0,
        midline_sideways_mm: 0.0,
        asymmetric_pairs: 0,
        asymmetry_mm: 0.0,
        min_altitude_mm: f64::NAN,
        height_mm: f64::NAN,
        ground_mm: f64::NAN,
    };
    Ok((target, stats))
}

/// The mirror vertex of every vertex through the plane `x = 0`: the one at
/// the mirror position, bit for bit. A vertex of the plane is its own.
///
/// # Errors
/// If some vertex has no mirror vertex, or two vertices are at one place.
pub fn mirror_vertices(positions: &[Vec3A]) -> Result<Vec<u32>, String> {
    let by_position: HashMap<[u32; 3], u32> = (0_u32..)
        .zip(positions)
        .map(|(i, &p)| (position_key(p), i))
        .collect();
    if by_position.len() != positions.len() {
        return Err("two vertices of the body are at the same place".to_owned());
    }
    let twin = |p: &Vec3A| by_position.get(&position_key(Vec3A::new(-p.x, p.y, p.z)));
    positions
        .iter()
        .map(|p| twin(p).copied())
        .collect::<Option<Vec<u32>>>()
        .ok_or_else(|| "the body is not its own mirror image".to_owned())
}

/// What [`symmetrize_target`] found and repaired.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct TargetRepair {
    pub midline_sideways: usize,
    pub midline_sideways_mm: f64,
    pub asymmetric_pairs: usize,
    pub asymmetry_mm: f64,
}

/// Makes a morph target its own mirror image, bit for bit (M3, coda B).
///
/// The body is mirror-symmetric to the bit and so must be every body made
/// from it: the middle line is where a garment is cut on the fold. The
/// source targets are symmetric as data, but they are written with three
/// decimals and a few entries are off by the last one (`HipsCirc`/`Incr`
/// moved thirteen vertices of the middle line sideways by 0.1 mm). So:
/// - a vertex of the plane of symmetry (`twin[v] == v`) does not move
///   sideways: the `x` of its displacement becomes zero;
/// - the displacements of two mirror vertices that are not mirror images of
///   each other become the mean of one and the image of the other (computed
///   in `f64`, rounded once), and its image.
///
/// Entries that are already right are not touched, and those left with no
/// displacement are dropped, as everywhere in a target. `target` has
/// strictly increasing indices before and after.
pub fn symmetrize_target(twin: &[u32], target: &mut MorphTarget) -> TargetRepair {
    let mut repair = TargetRepair::default();
    let mut dense: Vec<Option<[f32; 3]>> = vec![None; twin.len()];
    for (&index, &delta) in target.indices.iter().zip(&target.deltas) {
        dense[index as usize] = Some(delta);
    }
    let same = |a: [f32; 3], b: [f32; 3]| position_key(a.into()) == position_key(b.into());
    for (v, &t) in (0_u32..).zip(twin) {
        let (here, there) = (v as usize, t as usize);
        let delta = dense[here].unwrap_or_default();
        if t == v {
            if delta[0] != 0.0 {
                repair.midline_sideways += 1;
                repair.midline_sideways_mm =
                    repair.midline_sideways_mm.max(f64::from(delta[0].abs()));
                dense[here] = Some([0.0, delta[1], delta[2]]);
            }
        } else if v < t {
            let other = dense[there].unwrap_or_default();
            let image = [-other[0], other[1], other[2]];
            if !same(delta, image) {
                let apart = Vec3A::from_array(delta).distance(Vec3A::from_array(image));
                repair.asymmetric_pairs += 1;
                repair.asymmetry_mm = repair.asymmetry_mm.max(f64::from(apart));
                // The rounding of a mean to `f32` is exact here.
                #[allow(clippy::cast_possible_truncation)]
                let mean: [f32; 3] = std::array::from_fn(|k| {
                    f64::midpoint(f64::from(delta[k]), f64::from(image[k])) as f32
                });
                dense[here] = Some(mean);
                dense[there] = Some([-mean[0], mean[1], mean[2]]);
            }
        }
    }
    if repair != TargetRepair::default() {
        target.indices.clear();
        target.deltas.clear();
        for (index, delta) in (0_u32..).zip(&dense) {
            // `+ 0.0` folds `-0.0`, which a mirrored zero is, onto `0.0`.
            let Some(delta) = delta.map(|d| d.map(|x| x + 0.0)) else {
                continue;
            };
            if delta.iter().any(|&x| x != 0.0) {
                target.indices.push(index);
                target.deltas.push(delta);
            }
        }
    }
    repair
}

/// The quads of the body: the faces whose vertices are all body vertices.
fn body_quads(obj: &ObjMesh, report: &mut Report) -> Result<Vec<[u32; 4]>, String> {
    let mut quads: Vec<[u32; 4]> = Vec::new();
    let mut used = vec![false; BODY_VERTEX_COUNT as usize];
    for face in &obj.faces {
        let on_body = face
            .vertices
            .iter()
            .filter(|&&v| v < BODY_VERTEX_COUNT)
            .count();
        if on_body == 0 {
            continue;
        }
        if on_body < face.vertices.len() {
            report.mixed_faces += 1;
        } else if let Ok(quad) = <[u32; 4]>::try_from(face.vertices.as_slice()) {
            quads.push(quad);
            for v in quad {
                used[v as usize] = true;
            }
        } else {
            report.body_non_quads += 1;
        }
    }
    report.body_quads = quads.len();
    report.unused_body_vertices = used.iter().filter(|u| !**u).count();
    if report.body_non_quads + report.mixed_faces + report.unused_body_vertices > 0 {
        return Err(format!(
            "unexpected base mesh: {} body faces are not quads, {} faces mix body and helper \
             vertices, {} body vertices are unused",
            report.body_non_quads, report.mixed_faces, report.unused_body_vertices
        ));
    }
    Ok(quads)
}

/// Reads every morph target, restricted to the body, and records its statistics.
fn morph_targets(
    sources: &Path,
    obj_vertices: usize,
    neutral: &[DVec3],
    twin: &[u32],
    triangles: &[[u32; 3]],
    report: &mut Report,
) -> Result<Vec<MorphTarget>, String> {
    let mut targets = Vec::new();
    for axis in TargetAxis::ALL {
        for side in [TargetSide::Decr, TargetSide::Incr] {
            let key = TargetKey::new(axis, side);
            let (mut target, mut stats) = body_target(sources, key, obj_vertices)?;
            let repair = symmetrize_target(twin, &mut target);
            stats.midline_sideways = repair.midline_sideways;
            stats.midline_sideways_mm = repair.midline_sideways_mm;
            stats.asymmetric_pairs = repair.asymmetric_pairs;
            stats.asymmetry_mm = repair.asymmetry_mm;
            if repair != TargetRepair::default() {
                stats.entries = target.indices.len();
                stats.runs = target
                    .indices
                    .chunk_by(|a, b| a.checked_add(1) == Some(*b))
                    .count();
            }
            let mut moved = neutral.to_vec();
            for (&index, delta) in target.indices.iter().zip(&target.deltas) {
                moved[index as usize] += Vec3A::from_array(*delta).as_dvec3();
            }
            stats.min_altitude_mm = min_altitude(&moved, triangles);
            let (low, high) = moved
                .iter()
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| {
                    (lo.min(p.y), hi.max(p.y))
                });
            stats.ground_mm = low;
            stats.height_mm = high - low;
            report.targets.push(stats);
            targets.push(target);
        }
    }
    Ok(targets)
}

/// The stop conditions on the shape: stature and pose of the arms.
fn check_shape(report: &mut Report) {
    let within = |x: f64, [lo, hi]: [f64; 2]| (lo..=hi).contains(&x);
    if !within(report.geometry.height_mm, HEIGHT_RANGE_MM) {
        report.stops.push(format!(
            "stature {:.1} mm is outside {HEIGHT_RANGE_MM:?}",
            report.geometry.height_mm
        ));
    }
    for (name, limb) in ["left", "right"].iter().zip(&report.limbs) {
        if !within(limb.arm_from_vertical_deg, ARM_ANGLE_RANGE_DEG) {
            report.stops.push(format!(
                "{name} arm at {:.1} degrees from the vertical, outside {ARM_ANGLE_RANGE_DEG:?}",
                limb.arm_from_vertical_deg
            ));
        }
    }
}

/// Builds the asset from the files under `sources` and measures it.
///
/// # Errors
/// A source file that is missing, malformed or not what this tool expects
/// (faces that are not quads, vertices the body does not use). Mesh defects
/// the task asks to report are not errors: they are in [`Report::stops`].
pub fn build(sources: &Path) -> Result<Build, String> {
    let obj =
        parse_obj(&read_text(&sources.join(BASE_OBJ))?).map_err(|e| format!("base.obj: {e}"))?;
    if obj.vertices.len() < BODY_VERTEX_COUNT as usize {
        return Err("base.obj has fewer vertices than the body".to_owned());
    }
    let mut report = Report {
        obj_vertices: obj.vertices.len(),
        obj_faces: obj.faces.len(),
        obj_groups: obj.groups.len(),
        ..Report::default()
    };

    let quads = body_quads(&obj, &mut report)?;
    let polygons = || quads.iter().map(<[u32; 4]>::as_slice);
    report.quad_edges = edge_census(polygons());
    report.components = component_count(BODY_VERTEX_COUNT as usize, polygons());

    // Shape: positions are rounded to f32 once, here.
    let shape = female_shape(sources, &obj)?;
    let neutral: Vec<Vec3A> = shape
        .iter()
        .take(BODY_VERTEX_COUNT as usize)
        .map(|p| p.as_vec3a())
        .collect();
    let neutral_f64: Vec<DVec3> = neutral.iter().map(|p| p.as_dvec3()).collect();
    report.limbs = [limb_pose(&obj, &shape, 'l')?, limb_pose(&obj, &shape, 'r')?];

    let triangulation = triangulate_quads(&neutral, &quads).map_err(|e| e.to_string())?;
    let triangles = &triangulation.triangles;
    report.triangles = triangles.len();
    report.diagonal_ties = triangulation.ties;
    report.geometry = geometry_stats(&neutral_f64, triangles);
    report.symmetry = symmetry_stats(&neutral, triangles);
    let joints = body_joints(&obj, &shape)?;
    // The two ankles are mirror images: the left one gives the height.
    let ankle_height_mm = joint(&obj, &shape, "joint-l-ankle")?.y;
    let scene = scene_bytes(&neutral, triangles, &[]);

    let twin = mirror_vertices(&neutral)?;
    let targets = morph_targets(
        sources,
        obj.vertices.len(),
        &neutral_f64,
        &twin,
        triangles,
        &mut report,
    )?;
    check_shape(&mut report);
    let topology = match Topology::from_triangles(BODY_VERTEX_COUNT, triangles) {
        Ok(topology) => topology,
        Err(defect) => {
            report.manifold_defect = Some(defect.to_string());
            report
                .stops
                .push(format!("not an oriented manifold: {defect}"));
            return Ok(Build {
                asset: None,
                report,
                scene,
            });
        }
    };
    let bvh = Bvh::build(&topology, &neutral);
    report.topology = Some(TopologyStats {
        edges: topology.edge_count(),
        boundary_loops: topology.boundary_loops(),
        euler_characteristic: topology.euler_characteristic(),
        bvh_depth: bvh.depth(),
        bvh_nodes: bvh.nodes().len(),
    });
    if topology.boundary_loops() != 0 || topology.euler_characteristic() != 2 {
        // Still a manifold, so not a stop condition of the task; but the
        // reference lines and the cut assume a closed body.
        report.stops.push(format!(
            "not a closed surface of genus 0: {} boundary loops, Euler characteristic {}",
            topology.boundary_loops(),
            topology.euler_characteristic()
        ));
    }

    let asset = BodyAsset::from_parts(
        BODY_FEMALE_V1,
        topology,
        neutral,
        triangulation.quad_of_face,
        targets,
    )
    .map_err(|e| e.to_string())?;
    let asset = with_references(asset, &joints, &mut report)?;
    let asset = with_zones(asset, ankle_height_mm, &mut report)?;
    let scene = scene_bytes(
        &asset.neutral,
        asset.topology.triangles(),
        &reference_lines(&asset),
    );
    let bytes = asset.encode();
    if BodyAsset::decode(&bytes).as_ref() != Ok(&asset) {
        return Err("the encoded asset does not decode to itself".to_owned());
    }
    report.topology_hash = Some(asset.meta.topology_hash);
    report.asset_bytes = Some(bytes.len());
    report.asset_gzip_bytes = gzip_size(&bytes);
    Ok(Build {
        asset: Some((asset, bytes)),
        report,
        scene,
    })
}

// ---------------------------------------------------------------------------
// A size of the body
// ---------------------------------------------------------------------------

/// The body of `asset` fitted to the Italian size `size` (with the default
/// stature, arm length and rise) as a scene with its references drawn on it,
/// and a line of text that says how close the fit came. With `form` the
/// scene holds the tailoring form of that body and the text says what the
/// form did.
///
/// # Errors
/// If the size is not in the table, or the body has no form.
pub fn size_scene(
    asset: &BodyAsset,
    size: u32,
    form: bool,
    hide_arms: bool,
) -> Result<(Vec<u8>, String), String> {
    let row = SizeRow::of(size).ok_or_else(|| {
        let sizes: Vec<String> = SIZES_IT.iter().map(|row| row.size.to_string()).collect();
        format!("no size {size}: the table has {}", sizes.join(", "))
    })?;
    let mut weights = MorphWeights::zero();
    let fit = Fitter::new(asset).fit(&row.measurements(), &mut weights);
    let mut positions = vec![Vec3A::ZERO; asset.neutral.len()];
    apply_morph(asset, &weights, &mut positions);
    let lifted = if form {
        let (shape, text) = form_of(asset, &positions)?;
        positions = shape;
        format!("; {text}")
    } else {
        String::new()
    };
    let scene = scene_bytes(
        &positions,
        &shown_triangles(asset, hide_arms),
        &reference_lines_on(asset, &positions),
    );
    let measures: Vec<String> = MeasureKey::ALL
        .iter()
        .zip(fit.achieved_mm.iter().zip(fit.residual_mm))
        .map(|(key, (mm, residual))| format!("{key:?} {mm:.1} ({residual:+.2})"))
        .collect();
    let used: Vec<String> = TargetAxis::ALL
        .iter()
        .filter(|axis| weights.get(**axis) != 0.0)
        .map(|axis| format!("{axis:?} {:+.3}", weights.get(*axis)))
        .collect();
    let summary = format!(
        "size {size}: measures, mm (off target): {}; weights: {}{}{lifted}",
        measures.join(", "),
        used.join(", "),
        if fit.converged { "" } else { "; NOT CONVERGED" }
    );
    Ok((scene, summary))
}

/// The triangles of the body of `asset` to draw: all of them, or without
/// arms and hands, as a dress stand is, to see the trunk from the side.
fn shown_triangles(asset: &BodyAsset, hide_arms: bool) -> Vec<[u32; 3]> {
    let arms = FaceZone::ARM.union(FaceZone::HAND);
    let shown = |zone: &FaceZone| !(hide_arms && zone.intersects(arms));
    let triangles = asset.topology.triangles().iter().zip(&asset.zones);
    triangles
        .filter(|(_, zone)| shown(zone))
        .map(|(t, _)| *t)
        .collect()
}

/// The tailoring form of the body of `asset` with vertex positions `skin`,
/// and a line of text that says what the form did: how many vertices it
/// moved, the largest displacement and where the skin was there.
///
/// # Errors
/// If the body has no form (no references, or a trunk that is not one).
pub fn form_of(asset: &BodyAsset, skin: &[Vec3A]) -> Result<(Vec<Vec3A>, String), String> {
    let stencil = FormStencil::new(asset).map_err(|e| format!("no form: {e}"))?;
    let mut form = vec![Vec3A::ZERO; skin.len()];
    let stats = apply_form(
        &stencil,
        skin,
        1.0,
        &mut FormWorkspace::default(),
        &mut form,
    );
    let lift = |v: usize| form[v].distance(skin[v]);
    let most = (0..skin.len()).max_by(|a, b| lift(*a).total_cmp(&lift(*b)));
    let at = most.map_or(Vec3A::ZERO, |v| skin[v]);
    let text = format!(
        "form: {} vertices lifted, {:.1} mm at most, at ({:.0}, {:.0}, {:.0}); {:.1} mm2 folded",
        stats.lifted, stats.max_lift_mm, at.x, at.y, at.z, stats.folded_mm2
    );
    Ok((form, text))
}

/// The scene asked for instead of the neutral body with its references: the
/// body of a size, the tailoring form of the neutral body or of a size; with
/// the line of text that goes with it. `None` if neither was asked for.
fn chosen_scene(
    asset: &BodyAsset,
    size: Option<u32>,
    form: bool,
    hide_arms: bool,
) -> Result<Option<(Vec<u8>, String)>, String> {
    match size {
        Some(size) => size_scene(asset, size, form, hide_arms).map(Some),
        None if form => {
            let (form, text) = form_of(asset, &asset.neutral)?;
            let lines = reference_lines_on(asset, &form);
            let scene = scene_bytes(&form, &shown_triangles(asset, hide_arms), &lines);
            Ok(Some((scene, format!("neutral body; {text}"))))
        }
        None => Ok(None),
    }
}

// ---------------------------------------------------------------------------
// Command line
// ---------------------------------------------------------------------------

const USAGE: &str = "usage: build_body --sources <dir> --out <file.moubody> [--report <file.json>] [--scene <file.bin>] [--size <38..54>] [--form] [--hide-arms] [--zones <file.bin>]";

#[derive(Default)]
struct Args {
    sources: Option<PathBuf>,
    out: Option<PathBuf>,
    report: Option<PathBuf>,
    scene: Option<PathBuf>,
    /// Where to write the scene that shows the zones of the neutral body.
    zones: Option<PathBuf>,
    /// The Italian size of the body in the scene; the neutral body if absent.
    size: Option<u32>,
    /// The scene holds the tailoring form instead of the skin.
    form: bool,
    /// The scene of a size or of the form leaves arms and hands out.
    hide_arms: bool,
}

fn parse_args(args: &[String]) -> Result<Args, String> {
    let mut parsed = Args::default();
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        let slot = match arg.as_str() {
            "--sources" => &mut parsed.sources,
            "--out" => &mut parsed.out,
            "--report" => &mut parsed.report,
            "--scene" => &mut parsed.scene,
            "--zones" => &mut parsed.zones,
            "--size" => {
                let value = it.next().ok_or("--size needs a number")?;
                let size = value
                    .parse()
                    .map_err(|_| format!("--size {value:?} is not a size"))?;
                parsed.size = Some(size);
                continue;
            }
            "--form" => {
                parsed.form = true;
                continue;
            }
            "--hide-arms" => {
                parsed.hide_arms = true;
                continue;
            }
            other => return Err(format!("unknown argument {other:?}")),
        };
        *slot = Some(PathBuf::from(
            it.next().ok_or_else(|| format!("{arg} needs a path"))?,
        ));
    }
    Ok(parsed)
}

fn write_file(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let at = |e: std::io::Error| format!("{}: {e}", path.display());
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir).map_err(at)?;
    }
    std::fs::write(path, bytes).map_err(at)
}

/// Median time of decoding `bytes`, in milliseconds.
fn decode_ms(bytes: &[u8]) -> f64 {
    let mut times: Vec<f64> = (0..15)
        .map(|_| {
            let start = std::time::Instant::now();
            std::hint::black_box(BodyAsset::decode(std::hint::black_box(bytes)).is_ok());
            start.elapsed().as_secs_f64() * 1e3
        })
        .collect();
    times.sort_by(f64::total_cmp);
    times[times.len() / 2]
}

/// Says which morph targets were not their own mirror image, and by how
/// much (`symmetrize_target`).
fn print_repairs(report: &Report) {
    for target in &report.targets {
        if target.midline_sideways + target.asymmetric_pairs > 0 {
            println!(
                "target {}: {} entries of the middle line moved sideways (max {:.4} mm), {} pairs not mirrored (max {:.4} mm): repaired",
                key_name(target.key),
                target.midline_sideways,
                target.midline_sideways_mm,
                target.asymmetric_pairs,
                target.asymmetry_mm
            );
        }
    }
}

fn run(args: &[String]) -> Result<bool, String> {
    let args = parse_args(args)?;
    let sources = args.sources.ok_or("--sources is required")?;
    let out = args.out.ok_or("--out is required")?;
    let build = build(&sources)?;
    let report = &build.report;

    if let Some(path) = &args.report {
        write_file(path, report.to_json().as_bytes())?;
    }
    // The scene of a size or of the form needs the asset; without one (the
    // mesh is not a manifold) the neutral scene is written, to look at what
    // is wrong.
    let sized = match &build.asset {
        Some((asset, _)) => chosen_scene(asset, args.size, args.form, args.hide_arms)?,
        None => None,
    };
    if let Some(path) = &args.scene {
        let scene = sized.as_ref().map_or(&build.scene, |(scene, _)| scene);
        write_file(path, scene)?;
    }
    if let (Some(path), Some((asset, _))) = (&args.zones, &build.asset) {
        write_file(path, &zones_scene(asset))?;
    }
    let g = &report.geometry;
    println!(
        "body: {} vertices, {} quads ({} not quads), {} triangles, {} components",
        BODY_VERTEX_COUNT,
        report.body_quads,
        report.body_non_quads,
        report.triangles,
        report.components
    );
    if let Some(t) = &report.topology {
        println!(
            "topology: {} edges, {} boundary loops, Euler characteristic {}, BVH depth {}",
            t.edges, t.boundary_loops, t.euler_characteristic, t.bvh_depth
        );
    }
    println!(
        "shape: stature {:.1} mm, volume {:.1} l, arms {:.1}/{:.1} degrees from the vertical, \
         elbows bent {:.1} degrees, forearms {:.1} degrees forward",
        g.height_mm,
        g.signed_volume_l,
        report.limbs[0].arm_from_vertical_deg,
        report.limbs[1].arm_from_vertical_deg,
        report.limbs[0].elbow_flexion_deg,
        report.limbs[0].forearm_forward_deg,
    );
    println!(
        "triangles: smallest area {:.4} mm2, smallest height {:.4} mm, worst aspect {:.1}, {} degenerate",
        g.min_area_mm2, g.min_altitude_mm, g.max_aspect, g.degenerate_triangles
    );
    println!(
        "symmetry: {} vertices on the plane, {} without exact mirror (max {:.4} mm), {:?} asymmetric triangles, {} diagonal ties",
        report.symmetry.vertices_on_plane,
        report.symmetry.vertices_without_exact_mirror,
        report.symmetry.max_deviation_mm,
        report.symmetry.asymmetric_triangles,
        report.diagonal_ties
    );
    print_repairs(report);
    if let Some(refs) = &report.references {
        let measures: Vec<String> = MeasureKey::ALL
            .iter()
            .zip(refs.measures)
            .map(|(key, mm)| format!("{key:?} {mm:.1}"))
            .collect();
        println!(
            "references: {} landmarks, {} lines; neutral measures, mm: {}",
            refs.landmarks.len(),
            refs.lines.len(),
            measures.join(", ")
        );
    }
    if let Some(zones) = &report.zones {
        println!("{}", zones.summary());
    }
    if let Some((_, summary)) = &sized {
        println!("{summary}");
    }
    if !report.stops.is_empty() {
        for stop in &report.stops {
            eprintln!("STOP: {stop}");
        }
        eprintln!("the asset was not written");
        return Ok(false);
    }
    let (_, bytes) = build.asset.as_ref().ok_or("no asset was built")?;
    write_file(&out, bytes)?;
    println!(
        "wrote {}: {} bytes ({} gzip), topology hash {:#018x}, decodes in {:.2} ms",
        out.display(),
        bytes.len(),
        report
            .asset_gzip_bytes
            .map_or_else(|| "unknown".to_owned(), |n| n.to_string()),
        report.topology_hash.unwrap_or_default(),
        decode_ms(bytes)
    );
    Ok(true)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(2),
        Err(e) => {
            eprintln!("error: {e}");
            eprintln!("{USAGE}");
            ExitCode::FAILURE
        }
    }
}
