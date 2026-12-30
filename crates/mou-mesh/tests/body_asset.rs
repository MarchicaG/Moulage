//! Tests of the body asset (task M1-T10; references added by M1-T14, whose
//! own tests are in `body_refs.rs`; face zones added by M2-T02, whose own
//! tests are in `body_zones.rs`):
//!
//! - the versioned asset `assets/body/female-v1.moubody`: it decodes, it is
//!   the body the plan describes, and its mesh has none of the defects the
//!   later tasks would trip on;
//! - the format: encoding and decoding are inverse, and no input, however
//!   truncated or falsified, makes the decoder panic or accept a non-canonical
//!   encoding;
//! - the triangulation of the quads (decision D16);
//! - the converter: its parsers on malformed input, and, when the `MakeHuman`
//!   source files are present, a rebuild identical to the versioned asset.

#![cfg(feature = "body")]
// Exact comparisons are the point; a, b, c, d, p, q are the usual names.
#![allow(clippy::float_cmp, clippy::many_single_char_names)]

use std::collections::HashSet;
use std::path::Path;

use glam::Vec3A;
use mou_math::Ray;
use mou_mesh::body::{
    AssetError, BODY_FEMALE_V1, BodyAsset, BodyRefs, ChunkTag, FORMAT_VERSION, LandmarkKey,
    MeasureDef, MeasureDefs, MorphTarget, RefLineKey, TargetAxis, TargetKey, TargetSide,
    format::MAGIC, recipes::section_loops, topology_hash, triangulate_quads, zones::FaceZone,
};
use mou_mesh::{Bvh, FaceId, SurfacePath, SurfacePoint, Topology, TopologyError, shapes};
use proptest::prelude::*;

/// The converter, included as a module: it is an example, not library code.
#[path = "../examples/build_body.rs"]
#[allow(dead_code)]
mod build_body;

/// The asset under version control.
const ASSET: &[u8] = include_bytes!("../../../assets/body/female-v1.moubody");

/// The topology of a published body never changes (decision D17). If this
/// fails, the asset is a new body: give it a new id and a new file.
const FEMALE_V1_TOPOLOGY_HASH: u64 = 0x078e_57a6_600d_6b4b;
const FEMALE_V1_VERTICES: u32 = 13_380;
const FEMALE_V1_QUADS: u32 = 13_378;

/// Smallest height a triangle of the body may have over its longest side, mm.
/// Measured: 0.20 mm (fingers and eyes). Far above the `f32` noise at 2 m.
const MIN_ALTITUDE_MM: f64 = 0.1;

/// Largest ratio between the longest side of a triangle and its height.
/// Measured: 20.8. `mou-math` treats triangles as segments from 1e5.
const MAX_ASPECT: f64 = 100.0;

/// Distance, mm, from which the rays of the visibility test start above a face.
const RAY_START_MM: f32 = 0.5;

/// Slack, mm, on the distance at which such a ray must hit.
const RAY_TOL_MM: f32 = 1e-2;

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// `SplitMix64` (Steele, Lea, Flood 2014). One seed drawn by proptest drives
/// everything: float range strategies trip a debug assertion of proptest 1.12
/// once in a million samples (docs/plans/M1-note.md).
struct Rng(u64);

impl Rng {
    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    #[allow(clippy::cast_possible_truncation)]
    fn next_u32(&mut self) -> u32 {
        (self.next_u64() >> 32) as u32
    }

    /// Uniform over the multiples of 2^-24 in `[0, 1)`.
    #[allow(clippy::cast_precision_loss)]
    fn unit(&mut self) -> f32 {
        (self.next_u64() >> 40) as f32 / (1_u32 << 24) as f32
    }

    fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.unit()
    }

    #[allow(clippy::cast_possible_truncation)]
    fn below(&mut self, n: usize) -> usize {
        (self.next_u64() % n as u64) as usize
    }

    fn chance(&mut self, p: f32) -> bool {
        self.unit() < p
    }
}

fn decode_versioned() -> BodyAsset {
    BodyAsset::decode(ASSET).expect("the versioned asset decodes")
}

/// A closed quad mesh: a torus of `n × m` quads with jittered vertices, so
/// that the diagonals differ in length at random.
fn quad_torus(n: u32, m: u32, rng: &mut Rng) -> (Vec<Vec3A>, Vec<[u32; 4]>) {
    let mut positions = Vec::new();
    let mut quads = Vec::new();
    for i in 0..n {
        for j in 0..m {
            #[allow(clippy::cast_precision_loss)]
            let (u, v) = (
                std::f32::consts::TAU * i as f32 / n as f32,
                std::f32::consts::TAU * j as f32 / m as f32,
            );
            let major = 300.0 + 100.0 * v.cos();
            let jitter = Vec3A::new(
                rng.range(-10.0, 10.0),
                rng.range(-10.0, 10.0),
                rng.range(-10.0, 10.0),
            );
            positions.push(Vec3A::new(major * u.cos(), 100.0 * v.sin(), major * u.sin()) + jitter);
            let at = |i: u32, j: u32| (i % n) * m + j % m;
            quads.push([at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1)]);
        }
    }
    (positions, quads)
}

/// Random morph targets over `vertex_count` vertices: a random subset of the
/// keys, each with runs of vertices of random length and deltas that include
/// the awkward floats (zeros of both signs, subnormals, huge values).
fn random_targets(rng: &mut Rng, vertex_count: u32) -> Vec<MorphTarget> {
    let mut targets = Vec::new();
    for axis in TargetAxis::ALL {
        for side in [TargetSide::Decr, TargetSide::Incr] {
            if !rng.chance(0.2) {
                continue;
            }
            let density = rng.unit();
            let indices: Vec<u32> = (0..vertex_count).filter(|_| rng.chance(density)).collect();
            let deltas = indices
                .iter()
                .map(|_| {
                    [(); 3].map(|()| match rng.below(8) {
                        0 => 0.0,
                        1 => -0.0,
                        2 => f32::MIN_POSITIVE / 4.0,
                        3 => f32::MAX,
                        _ => rng.range(-100.0, 100.0),
                    })
                })
                .collect();
            targets.push(MorphTarget {
                key: TargetKey::new(axis, side),
                indices,
                deltas,
            });
        }
    }
    targets
}

/// Random references over a closed mesh: a random subset of the landmarks at
/// random points, a random subset of the lines taken from the loops of a
/// random plane section (whole for the rings, a piece for the open lines),
/// and measurements of every kind that name only what is there.
fn random_refs(rng: &mut Rng, topology: &Topology, positions: &[Vec3A]) -> (BodyRefs, MeasureDefs) {
    let normal = Vec3A::new(
        rng.range(-1.0, 1.0),
        rng.range(-1.0, 1.0),
        rng.range(-1.0, 1.0),
    );
    let offset = rng.range(-50.0, 50.0);
    let field: Vec<f64> = positions
        .iter()
        .map(|p| f64::from(normal.dot(*p) - offset))
        .collect();
    let loops = section_loops(topology, &field).expect("a closed mesh");

    let mut refs = BodyRefs::default();
    for key in LandmarkKey::ALL {
        if rng.chance(0.5) {
            #[allow(clippy::cast_possible_truncation)]
            let face = FaceId(rng.below(topology.face_count() as usize) as u32);
            let u = rng.unit();
            let v = rng.unit() * (1.0 - u);
            let point = SurfacePoint::new(face, [u, v]).expect("inside the triangle");
            refs.landmarks.push((key, point));
        }
    }
    let piece = |rng: &mut Rng, closed: bool| -> Option<SurfacePath> {
        let whole = loops.get(rng.below(loops.len().max(1)))?;
        let keep = if closed {
            whole.points.len()
        } else {
            2 + rng.below(whole.points.len() - 1)
        };
        Some(SurfacePath {
            points: whole.points[..keep].to_vec(),
            closed,
        })
    };
    for key in RefLineKey::ALL {
        if rng.chance(0.5)
            && let Some(path) = piece(rng, key.is_closed())
        {
            refs.lines.push((key, path));
        }
    }

    let mut measures = MeasureDefs::default();
    for def in &mut measures.defs {
        let line = (!refs.lines.is_empty()).then(|| refs.lines[rng.below(refs.lines.len())].0);
        let has = |key: LandmarkKey| refs.landmark(key).is_some();
        let closed = rng.chance(0.5);
        *def = match (rng.below(5), line) {
            (0, _) if has(LandmarkKey::TopOfHead) && has(LandmarkKey::Sole) => MeasureDef::Height,
            (1, Some(line)) => MeasureDef::HullGirth { line },
            (2, _) => MeasureDef::PathLength {
                path: piece(rng, closed).unwrap_or_default(),
            },
            (3, Some(from)) if !refs.landmarks.is_empty() => MeasureDef::Drop {
                from,
                to: refs.landmarks[rng.below(refs.landmarks.len())].0,
            },
            _ => MeasureDef::Polyline {
                points: refs
                    .landmarks
                    .iter()
                    .filter(|_| rng.chance(0.5))
                    .map(|l| l.0)
                    .collect(),
            },
        };
    }
    (refs, measures)
}

/// A small valid asset derived from `seed`: a quad torus split in triangles,
/// or a triangle mesh in which every face is its own source polygon; most of
/// the times with references, and with a random zone on every face.
fn small_asset(seed: u64) -> BodyAsset {
    let mut rng = Rng(seed);
    let (topology, positions, quad_of_face) = if rng.chance(0.7) {
        #[allow(clippy::cast_possible_truncation)]
        let (n, m) = (4 + rng.below(4) as u32, 4 + rng.below(4) as u32);
        let (positions, quads) = quad_torus(n, m, &mut rng);
        let split = triangulate_quads(&positions, &quads).expect("few quads");
        let topology = Topology::from_triangles(n * m, &split.triangles).expect("a torus");
        (topology, positions, split.quad_of_face)
    } else {
        #[allow(clippy::cast_possible_truncation)]
        let shape = shapes::icosphere(1 + rng.below(3) as u32);
        let faces = shape.topology.face_count();
        (shape.topology, shape.positions, (0..faces).collect())
    };
    let targets = random_targets(&mut rng, topology.vertex_count());
    let body_id = rng.next_u32();
    let (refs, measures) = if rng.chance(0.8) {
        random_refs(&mut rng, &topology, &positions)
    } else {
        (BodyRefs::default(), MeasureDefs::default())
    };
    let zones = [
        FaceZone::NONE,
        FaceZone::HEAD,
        FaceZone::HAND,
        FaceZone::FOOT,
        FaceZone::ARM,
    ];
    let zones = (0..topology.face_count())
        .map(|_| zones[rng.below(zones.len())])
        .collect();
    BodyAsset::from_parts(body_id, topology, positions, quad_of_face, targets)
        .and_then(|asset| asset.with_refs(refs, measures))
        .and_then(|asset| asset.with_zones(zones))
        .expect("the parts fit together")
}

/// The chunks of an encoded asset: tag, offset of the length field, range of
/// the content.
fn chunks(bytes: &[u8]) -> Vec<([u8; 4], usize, std::ops::Range<usize>)> {
    let mut out = Vec::new();
    let mut at = 24;
    while at < bytes.len() {
        let tag: [u8; 4] = bytes[at..at + 4].try_into().expect("four bytes");
        let len: [u8; 8] = bytes[at + 4..at + 12].try_into().expect("eight bytes");
        let len = usize::try_from(u64::from_le_bytes(len)).expect("fits");
        out.push((tag, at + 4, at + 12..at + 12 + len));
        at += 12 + len;
    }
    out
}

fn chunk(bytes: &[u8], tag: [u8; 4]) -> std::ops::Range<usize> {
    chunks(bytes)
        .into_iter()
        .find(|(t, _, _)| *t == tag)
        .expect("the chunk exists")
        .2
}

fn put_u32(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

fn get_u32(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().expect("four bytes"))
}

/// What must hold for any input: decoding does not panic, and what it accepts
/// is a valid asset in its one canonical encoding.
fn check_decode(bytes: &[u8]) -> Result<BodyAsset, AssetError> {
    let result = BodyAsset::decode(bytes);
    if let Ok(asset) = &result {
        assert_eq!(asset.validate(), Ok(()));
        assert_eq!(asset.topology.check_invariants(), Ok(()));
        assert_eq!(asset.encode(), bytes, "accepted a non-canonical encoding");
    }
    result
}

// ---------------------------------------------------------------------------
// The versioned asset
// ---------------------------------------------------------------------------

#[test]
fn versioned_asset_decodes_and_encodes_to_the_same_bytes() {
    let asset = decode_versioned();
    assert_eq!(asset.validate(), Ok(()));
    assert_eq!(asset.topology.check_invariants(), Ok(()));
    assert_eq!(asset.encode(), ASSET);
}

#[test]
fn versioned_asset_is_the_female_body_v1() {
    let asset = decode_versioned();
    assert_eq!(asset.meta.format_version, FORMAT_VERSION);
    assert_eq!(asset.meta.body_id, BODY_FEMALE_V1);
    assert_eq!(asset.meta.topology_hash, FEMALE_V1_TOPOLOGY_HASH);
    assert_eq!(topology_hash(&asset.topology), FEMALE_V1_TOPOLOGY_HASH);

    // hm08 without helper geometry: a closed surface of genus 0, all quads.
    let topo = &asset.topology;
    assert_eq!(topo.vertex_count(), FEMALE_V1_VERTICES);
    assert_eq!(topo.face_count(), 2 * FEMALE_V1_QUADS);
    assert_eq!(asset.source_polygon_count(), FEMALE_V1_QUADS);
    assert_eq!(topo.boundary_loops(), 0);
    assert_eq!(topo.euler_characteristic(), 2);
    assert_eq!(asset.neutral.len(), FEMALE_V1_VERTICES as usize);

    // Both sides of every axis, in key order.
    let keys: Vec<TargetKey> = asset.targets.iter().map(|t| t.key).collect();
    let expected: Vec<TargetKey> = TargetAxis::ALL
        .iter()
        .flat_map(|&axis| [TargetSide::Decr, TargetSide::Incr].map(|s| TargetKey::new(axis, s)))
        .collect();
    assert_eq!(keys, expected);
    for target in &asset.targets {
        assert!(!target.indices.is_empty(), "{:?} is empty", target.key);
        assert_eq!(
            asset.target(target.key).map(|t| t.key),
            Some(target.key),
            "lookup by key"
        );
        // No entry is there to move nothing.
        assert!(target.deltas.iter().all(|d| *d != [0.0; 3]));
    }

    // Every landmark, every line and the eight measurements: what they are
    // is tested in `body_refs.rs`.
    assert!(asset.refs.is_complete());
    assert_ne!(asset.measures, MeasureDefs::default());
}

#[test]
fn neutral_body_stands_on_the_ground_and_is_mirror_symmetric() {
    let asset = decode_versioned();
    let low = asset
        .neutral
        .iter()
        .map(|p| p.y)
        .fold(f32::INFINITY, f32::min);
    let high = asset
        .neutral
        .iter()
        .map(|p| p.y)
        .fold(f32::NEG_INFINITY, f32::max);
    assert_eq!(low, 0.0, "the soles are on the plane y = 0");
    let [min_height, max_height] = build_body::HEIGHT_RANGE_MM;
    assert!(
        (min_height..=max_height).contains(&f64::from(high)),
        "stature {high} mm"
    );

    // Every vertex has its exact mirror image through x = 0 (D15: the origin
    // is on the plane of symmetry), and the mirror image of every triangle is
    // a triangle: the two halves of the body are cut the same way.
    let key = |p: Vec3A| p.to_array().map(|x| (x + 0.0).to_bits());
    let by_position: std::collections::HashMap<[u32; 3], u32> = (0_u32..)
        .zip(&asset.neutral)
        .map(|(i, &p)| (key(p), i))
        .collect();
    let mirror: Vec<u32> = asset
        .neutral
        .iter()
        .map(|&p| {
            *by_position
                .get(&key(Vec3A::new(-p.x, p.y, p.z)))
                .expect("every vertex has an exact mirror image")
        })
        .collect();
    let canonical = |[a, b, c]: [u32; 3]| {
        if a <= b && a <= c {
            [a, b, c]
        } else if b <= c {
            [b, c, a]
        } else {
            [c, a, b]
        }
    };
    let faces: HashSet<[u32; 3]> = asset
        .topology
        .triangles()
        .iter()
        .map(|&t| canonical(t))
        .collect();
    for &[a, b, c] in asset.topology.triangles() {
        let image = [mirror[a as usize], mirror[c as usize], mirror[b as usize]];
        assert!(faces.contains(&canonical(image)), "triangle {a} {b} {c}");
    }

    // Faces are counter-clockwise seen from outside (D15): the signed volume
    // (divergence theorem) is positive, and that of a body.
    let volume_mm3: f64 = asset
        .topology
        .triangles()
        .iter()
        .map(|t| {
            let [a, b, c] = t.map(|v| asset.neutral[v as usize].as_dvec3());
            a.dot(b.cross(c)) / 6.0
        })
        .sum();
    let litres = volume_mm3 / 1e6;
    assert!((30.0..80.0).contains(&litres), "volume {litres} l");
}

#[test]
fn no_triangle_of_the_body_is_degenerate() {
    let asset = decode_versioned();
    for (face, t) in asset.topology.triangles().iter().enumerate() {
        let [a, b, c] = t.map(|v| asset.neutral[v as usize].as_dvec3());
        let longest = (b - a).length().max((c - b).length()).max((a - c).length());
        let altitude = (b - a).cross(c - a).length() / longest;
        assert!(
            altitude >= MIN_ALTITUDE_MM,
            "face {face}: height {altitude} mm"
        );
        assert!(
            longest / altitude <= MAX_ASPECT,
            "face {face}: aspect {}",
            longest / altitude
        );
    }
}

/// Degenerate triangles are invisible to rays (note from M1-T08): here every
/// face is hit by a ray that falls on it from just outside.
#[test]
fn every_face_of_the_body_is_visible_to_rays() {
    let asset = decode_versioned();
    let (topo, pos) = (&asset.topology, asset.neutral.as_slice());
    let bvh = Bvh::build(topo, pos);
    assert!(bvh.depth() <= Bvh::MAX_DEPTH);
    assert!(bvh.depth() <= 24, "depth {}", bvh.depth());

    let mut own = 0_u32;
    for face in (0..topo.face_count()).map(FaceId) {
        let [a, b, c] = topo.face_positions(face, pos).expect("positions");
        let normal = (b - a).cross(c - a).normalize();
        let centre = (a + b + c) / 3.0;
        let ray = Ray::new(centre + normal * RAY_START_MM, -normal);
        let hit = bvh
            .raycast(topo, pos, &ray, 10.0)
            .unwrap_or_else(|| panic!("face {face} is not hit"));
        // Another surface can be in the way (lips, fingers, eyelids), but
        // nothing may be farther than the face itself.
        assert!(
            hit.t <= RAY_START_MM + RAY_TOL_MM,
            "face {face}: hit at {}",
            hit.t
        );
        own += u32::from(hit.point.face == face && hit.front_facing);
    }
    // Almost always the ray reaches the face it was aimed at, from outside.
    assert!(
        own * 100 >= topo.face_count() * 99,
        "{own} faces hit directly"
    );
}

#[test]
fn quads_of_the_body_are_split_along_the_shorter_diagonal() {
    let asset = decode_versioned();
    let tris = asset.topology.triangles();
    let dist2 = |i: u32, j: u32| {
        (asset.neutral[i as usize].as_dvec3() - asset.neutral[j as usize].as_dvec3())
            .length_squared()
    };
    let (pairs, rest) = tris.as_chunks::<2>();
    assert_eq!(rest, [] as [[u32; 3]; 0]);
    for (first, &[[p, q, r], [p2, r2, s]]) in pairs.iter().enumerate() {
        // (p, q, r), (p, r, s): the quad p q r s split along p–r.
        assert_eq!(
            (p, r),
            (p2, r2),
            "faces {} and {}",
            2 * first,
            2 * first + 1
        );
        assert_eq!(
            asset.quad_of_face[2 * first],
            asset.quad_of_face[2 * first + 1]
        );
        let (chosen, other) = (dist2(p, r), dist2(q, s));
        assert!(
            chosen < other || (chosen == other && p.min(r) < q.min(s)),
            "quad {first}: split along {chosen}, the other diagonal is {other}"
        );
    }
}

// ---------------------------------------------------------------------------
// The format
// ---------------------------------------------------------------------------

proptest! {
    #[test]
    fn encoding_and_decoding_are_inverse(seed in any::<u64>()) {
        let asset = small_asset(seed);
        let bytes = asset.encode();
        let decoded = check_decode(&bytes);
        prop_assert_eq!(decoded.as_ref(), Ok(&asset));
        // Deterministic: the same asset gives the same bytes.
        prop_assert_eq!(asset.clone().encode(), bytes);
    }

    /// Bytes at random, alone and after a valid header.
    #[test]
    fn random_bytes_never_panic(
        noise in proptest::collection::vec(any::<u8>(), 0..2048),
        seed in any::<u64>(),
    ) {
        prop_assert!(check_decode(&noise).is_err());
        let valid = small_asset(seed).encode();
        // The valid file up to a random point, then noise.
        let keep = Rng(seed).below(valid.len() + 1);
        let mut bytes = valid[..keep].to_vec();
        bytes.extend_from_slice(&noise);
        let _ = check_decode(&bytes);
    }

    /// A valid file with a few random edits: bytes overwritten, words set to
    /// values that falsify a count, bytes removed or inserted.
    #[test]
    fn edited_files_never_panic(seed in any::<u64>(), edits in 1_usize..5) {
        let mut rng = Rng(seed);
        let mut bytes = small_asset(rng.next_u64()).encode();
        for _ in 0..edits {
            let at = rng.below(bytes.len());
            match rng.below(5) {
                0 => bytes[at] = rng.next_u32().to_le_bytes()[0],
                1 if at + 4 <= bytes.len() => {
                    let word = at / 4 * 4;
                    let old = get_u32(&bytes, word);
                    let new = [0, 1, old.wrapping_add(1), old.wrapping_sub(1), u32::MAX, rng.next_u32()];
                    put_u32(&mut bytes, word, new[rng.below(new.len())]);
                }
                2 => { bytes.remove(at); }
                3 => bytes.insert(at, rng.next_u32().to_le_bytes()[0]),
                _ => bytes.truncate(at),
            }
            if bytes.is_empty() {
                break;
            }
        }
        let _ = check_decode(&bytes);
    }
}

proptest! {
    // Each case decodes two megabytes: fewer cases.
    #![proptest_config(ProptestConfig::with_cases(48))]

    #[test]
    fn truncated_body_is_an_error(cut in 0..ASSET.len()) {
        prop_assert!(BodyAsset::decode(&ASSET[..cut]).is_err());
    }

    #[test]
    fn body_with_a_false_word_never_panics(at in 0..ASSET.len() / 4, value in any::<u32>()) {
        let mut bytes = ASSET.to_vec();
        put_u32(&mut bytes, 4 * at, value);
        let result = BodyAsset::decode(&bytes);
        if let Ok(asset) = result {
            // Only a float or an index replaced by another valid one gets through.
            prop_assert_eq!(asset.encode(), bytes);
        }
    }
}

/// No vertices, no faces, no targets, no references: the smallest file.
#[test]
fn empty_asset_round_trips() {
    let empty = Topology::from_triangles(0, &[]).expect("empty");
    let asset =
        BodyAsset::from_parts(3, empty, Vec::new(), Vec::new(), Vec::new()).expect("a valid asset");
    let bytes = asset.encode();
    // Header, seven chunk headers, the two counts of TOPO, the count of TARG,
    // the two counts of REFS and eight empty polylines (kind, count) in MEAS.
    assert_eq!(bytes.len(), 24 + 7 * 12 + 8 + 4 + 8 + 8 * 8);
    assert_eq!(asset.zones, Vec::new());
    assert_eq!(asset.refs, BodyRefs::default());
    assert_eq!(asset.measures, MeasureDefs::default());
    assert_eq!(check_decode(&bytes), Ok(asset));
}

/// Every proper prefix of a file is an error: the last chunk closes the file.
#[test]
fn every_truncation_is_an_error() {
    for seed in 0..4 {
        let bytes = small_asset(seed).encode();
        for cut in 0..bytes.len() {
            let result = BodyAsset::decode(&bytes[..cut]);
            assert!(
                result.is_err(),
                "seed {seed}: a prefix of {cut} bytes decodes"
            );
        }
    }
}

/// Every word of a file, in turn, set to the values that falsify a count or a
/// length: never a panic, never a huge allocation, never a non-canonical file
/// accepted.
#[test]
fn every_false_count_is_handled() {
    for seed in 0..4 {
        let valid = small_asset(seed).encode();
        // The counts and lengths are in the file header, in the chunk headers
        // and in the first words of the chunks. `counts` are the words where
        // any other value must be an error: signature, version, chunk tags and
        // lengths, vertex, face and target counts.
        let mut words: Vec<usize> = (0..24).step_by(4).collect();
        let mut counts = vec![0, 4, 8];
        for (tag, len_at, content) in chunks(&valid) {
            words.extend([len_at - 4, len_at, len_at + 4]);
            words.extend(content.clone().step_by(4).take(8));
            counts.extend([len_at - 4, len_at, len_at + 4]);
            match &tag {
                b"TOPO" => counts.extend([content.start, content.start + 4]),
                b"TARG" => counts.push(content.start),
                _ => {}
            }
        }
        // ZONE is bytes, and the last chunk: its last word may be cut short.
        for at in words.into_iter().filter(|at| at + 4 <= valid.len()) {
            let old = get_u32(&valid, at);
            let values = [
                0,
                1,
                2,
                old / 2,
                old.wrapping_sub(1),
                old.wrapping_add(1),
                old.wrapping_mul(2),
                0x7fff_ffff,
                u32::MAX,
            ];
            for value in values.into_iter().filter(|&v| v != old) {
                let mut bytes = valid.clone();
                put_u32(&mut bytes, at, value);
                let result = check_decode(&bytes);
                assert!(
                    result.is_err() || !counts.contains(&at),
                    "seed {seed}: word {at} set to {value} is accepted"
                );
            }
        }
    }
}

#[test]
fn decoding_errors_say_what_is_wrong() {
    let asset = small_asset(1);
    let valid = asset.encode();
    assert_eq!(BodyAsset::decode(&valid).as_ref(), Ok(&asset));
    let decode_with = |edit: &dyn Fn(&mut Vec<u8>)| {
        let mut bytes = valid.clone();
        edit(&mut bytes);
        check_decode(&bytes).expect_err("the edit breaks the file")
    };

    assert_eq!(
        BodyAsset::decode(&[]),
        Err(AssetError::Truncated {
            offset: 0,
            needed: 8,
            available: 0
        })
    );
    assert_eq!(decode_with(&|b| b[0] = b'X'), AssetError::BadMagic);
    assert_eq!(MAGIC.len(), 8);
    // The version before (no face zones) and the one after.
    for found in [FORMAT_VERSION - 1, FORMAT_VERSION + 1] {
        assert_eq!(
            decode_with(&|b| put_u32(b, 8, found)),
            AssetError::UnsupportedVersion {
                found,
                supported: FORMAT_VERSION
            }
        );
    }
    assert_eq!(
        decode_with(&|b| b[16] ^= 1),
        AssetError::TopologyHash {
            stored: asset.meta.topology_hash ^ 1,
            computed: asset.meta.topology_hash
        }
    );
    assert_eq!(
        decode_with(&|b| b[24..28].copy_from_slice(b"NEUT")),
        AssetError::UnexpectedChunk {
            offset: 24,
            expected: ChunkTag(*b"TOPO"),
            found: ChunkTag(*b"NEUT")
        }
    );
    assert_eq!(decode_with(&|b| b.push(0)), AssetError::TrailingBytes(1));

    // A chunk one word longer than its content: the file grows with it, so
    // that only this is wrong.
    let quad = chunks(&valid)
        .into_iter()
        .find(|(t, _, _)| t == b"QUAD")
        .expect("QUAD");
    let grown = decode_with(&|b| {
        let len = u32::try_from(quad.2.len()).expect("small");
        put_u32(b, quad.1, len + 4);
        b.splice(quad.2.end..quad.2.end, [0; 4]);
    });
    assert_eq!(
        grown,
        AssetError::ChunkTooLong {
            chunk: ChunkTag(*b"QUAD"),
            extra: 4
        }
    );

    // The first vertex index of the first face out of range.
    let topo = chunk(&valid, *b"TOPO");
    assert!(matches!(
        decode_with(&|b| put_u32(b, topo.start + 8, u32::MAX)),
        AssetError::Topology(TopologyError::IndexOutOfRange {
            face: FaceId(0),
            ..
        })
    ));
    // The first face listed twice.
    assert!(matches!(
        decode_with(&|b| b.copy_within(topo.start + 8..topo.start + 20, topo.start + 20)),
        AssetError::Topology(_)
    ));
    // A position that is not a number.
    let neut = chunk(&valid, *b"NEUT");
    assert_eq!(
        decode_with(&|b| put_u32(b, neut.start + 12, f32::NAN.to_bits())),
        AssetError::NonFinite {
            what: "neutral position",
            index: 1
        }
    );
    assert_eq!(
        decode_with(&|b| put_u32(b, neut.start + 4, f32::INFINITY.to_bits())),
        AssetError::NonFinite {
            what: "neutral position",
            index: 0
        }
    );
    // Source polygons that do not start from 0.
    let quads = chunk(&valid, *b"QUAD");
    assert_eq!(
        decode_with(&|b| put_u32(b, quads.start, 1)),
        AssetError::QuadOfFace { face: 0 }
    );
}

#[test]
fn zone_errors_say_what_is_wrong() {
    let asset = small_asset(1);
    let valid = asset.encode();
    let decode_with = |edit: &dyn Fn(&mut Vec<u8>)| {
        let mut bytes = valid.clone();
        edit(&mut bytes);
        check_decode(&bytes).expect_err("the edit breaks the file")
    };
    // A zone that is not one: a bit without meaning, two zones at once.
    let zone = chunk(&valid, *b"ZONE");
    assert_eq!(zone.len(), asset.zones.len());
    assert_eq!(zone.end, valid.len());
    for bits in [16, 0x80, 0xff, 3, 12] {
        assert_eq!(
            decode_with(&|b| b[zone.start + 2] = bits),
            AssetError::FaceZone { face: 2 }
        );
    }
    // One zone too few: the chunk is shorter than the faces.
    let short = decode_with(&|b| {
        let len = u32::try_from(zone.len()).expect("small");
        put_u32(b, zone.start - 8, len - 1);
        b.pop();
    });
    assert!(matches!(short, AssetError::Truncated { needed, .. } if needed == zone.len() as u64));
    // The same in memory.
    let mut zones = asset.zones.clone();
    zones.pop();
    assert_eq!(
        asset.clone().with_zones(zones),
        Err(AssetError::Count {
            what: "face zones",
            found: asset.zones.len() - 1,
            expected: asset.zones.len()
        })
    );
}

/// A cube with one target over its vertices 2, 3, 4 and 7: two runs.
fn cube_asset() -> BodyAsset {
    let cube = shapes::cube();
    let faces = cube.topology.face_count();
    let target = MorphTarget {
        key: TargetKey::new(TargetAxis::WaistCirc, TargetSide::Incr),
        indices: vec![2, 3, 4, 7],
        deltas: vec![[1.0, 2.0, 3.0]; 4],
    };
    BodyAsset::from_parts(
        9,
        cube.topology,
        cube.positions,
        (0..faces).collect(),
        vec![target],
    )
    .expect("a valid asset")
}

#[test]
fn target_errors_say_what_is_wrong() {
    let asset = cube_asset();
    let key = asset.targets[0].key;
    let valid = asset.encode();
    let targ = chunk(&valid, *b"TARG").start;
    // TARG: count, then key, run count, entry count, (first, length) × 2, deltas.
    assert_eq!(get_u32(&valid, targ), 1);
    assert_eq!(get_u32(&valid, targ + 4), key.code());
    assert_eq!(
        [get_u32(&valid, targ + 8), get_u32(&valid, targ + 12)],
        [2, 4]
    );
    let runs: Vec<u32> = (0..4).map(|i| get_u32(&valid, targ + 16 + 4 * i)).collect();
    assert_eq!(runs, [2, 3, 7, 1]);

    let decode_with = |at: usize, value: u32| {
        let mut bytes = valid.clone();
        put_u32(&mut bytes, at, value);
        check_decode(&bytes).expect_err("the edit breaks the file")
    };
    assert_eq!(
        decode_with(targ + 4, 30),
        AssetError::UnknownTargetKey { code: 30 }
    );
    // Runs: empty, touching the one before, overlapping it, past the last
    // vertex, longer than the entries.
    let run = |run: usize| AssetError::TargetRun { index: 0, run };
    assert_eq!(decode_with(targ + 20, 0), run(0));
    assert_eq!(decode_with(targ + 24, 5), run(1));
    assert_eq!(decode_with(targ + 24, 4), run(1));
    assert_eq!(decode_with(targ + 28, 2), run(1));
    assert_eq!(decode_with(targ + 20, 5), run(0));
    assert_eq!(decode_with(targ + 16, u32::MAX), run(0));
    // Fewer vertices in the runs than deltas.
    assert!(matches!(
        decode_with(targ + 20, 2),
        AssetError::Count { .. } | AssetError::TargetRun { .. }
    ));
    // A delta that is not a number.
    assert_eq!(
        decode_with(targ + 32 + 12, f32::NAN.to_bits()),
        AssetError::NonFinite {
            what: "morph target delta",
            index: 1
        }
    );
}

/// Rules the in-memory asset must obey, which the encoder does not check:
/// `validate` names the broken one, and what `encode` writes does not decode.
#[test]
fn validation_errors_say_what_is_wrong() {
    let asset = cube_asset();
    let broken = |edit: &dyn Fn(&mut BodyAsset)| {
        let mut asset = asset.clone();
        edit(&mut asset);
        let error = asset.validate().expect_err("the edit breaks a rule");
        assert!(
            BodyAsset::decode(&asset.encode()).is_err(),
            "an invalid asset decodes"
        );
        error
    };
    assert_eq!(
        broken(&|a| a.targets[0].indices[1] = 2),
        AssetError::TargetEntry { index: 0, entry: 1 }
    );
    assert_eq!(
        broken(&|a| a.targets[0].indices[3] = 8),
        AssetError::TargetEntry { index: 0, entry: 3 }
    );
    assert_eq!(
        broken(&|a| a.targets.push(a.targets[0].clone())),
        AssetError::TargetOrder { index: 1 }
    );
    assert!(matches!(
        broken(&|a| {
            a.targets[0].deltas.pop();
        }),
        AssetError::Count { .. }
    ));
    assert!(matches!(
        broken(&|a| {
            a.neutral.pop();
        }),
        AssetError::Count { .. }
    ));
    assert_eq!(
        broken(&|a| a.quad_of_face[5] = 9),
        AssetError::QuadOfFace { face: 5 }
    );
    assert!(matches!(
        broken(&|a| a.meta.topology_hash ^= 1),
        AssetError::TopologyHash { .. }
    ));
    assert!(matches!(
        broken(&|a| a.meta.format_version = 0),
        AssetError::UnsupportedVersion { .. }
    ));
}

/// The source polygon of every face: indices that start at 0 and grow by 0 or
/// 1, at most two faces per polygon, and the two faces of a quad joined by
/// its diagonal at corner 2 of the first and corner 0 of the second.
#[test]
fn source_polygons_obey_their_rule() {
    use mou_mesh::HalfEdgeId;
    let with_polygons = |asset: &BodyAsset, quad_of_face: Vec<u32>| {
        let mut asset = asset.clone();
        asset.quad_of_face = quad_of_face;
        let result = asset.validate();
        // What `encode` writes decodes exactly when the asset is valid.
        assert_eq!(BodyAsset::decode(&asset.encode()).is_ok(), result.is_ok());
        result
    };

    // A triangle mesh: every face its own polygon.
    let cube = cube_asset();
    let faces = cube.topology.face_count();
    let identity: Vec<u32> = (0..faces).collect();
    assert_eq!(with_polygons(&cube, identity.clone()), Ok(()));
    // Pairing two consecutive faces is right only where they share the edge
    // from corner 2 of the first to corner 0 of the second.
    let mut joined_pairs = 0;
    for first in 0..faces - 1 {
        let paired: Vec<u32> = (0..faces)
            .map(|f| if f > first { f - 1 } else { f })
            .collect();
        let joined =
            cube.topology.twin(HalfEdgeId(3 * first + 2)) == Some(HalfEdgeId(3 * first + 3));
        let expected = if joined {
            Ok(())
        } else {
            Err(AssetError::QuadOfFace { face: first + 1 })
        };
        assert_eq!(
            with_polygons(&cube, paired),
            expected,
            "faces {first} and {}",
            first + 1
        );
        joined_pairs += u32::from(joined);
    }
    // Both cases occur on the cube.
    assert!(
        0 < joined_pairs && joined_pairs < faces - 1,
        "{joined_pairs} pairs"
    );

    // A quad mesh: 0, 0, 1, 1, …
    let (positions, quads) = quad_torus(4, 5, &mut Rng(3));
    let split = triangulate_quads(&positions, &quads).expect("few quads");
    let topology = Topology::from_triangles(20, &split.triangles).expect("a torus");
    let torus = BodyAsset::from_parts(
        0,
        topology,
        positions,
        split.quad_of_face.clone(),
        Vec::new(),
    )
    .expect("a valid asset");
    let edited = |edit: &dyn Fn(&mut Vec<u32>)| {
        let mut polygons = split.quad_of_face.clone();
        edit(&mut polygons);
        with_polygons(&torus, polygons)
    };
    let at = |face| Err(AssetError::QuadOfFace { face });
    // Three faces in one polygon (the rest still grows by 0 or 1).
    assert_eq!(edited(&|q| q[2] = 0), at(2));
    // Not from 0, a step of two, a step back.
    assert_eq!(edited(&|q| q.iter_mut().for_each(|x| *x += 1)), at(0));
    assert_eq!(
        edited(&|q| q.iter_mut().skip(6).for_each(|x| *x += 1)),
        at(6)
    );
    assert_eq!(edited(&|q| q[9] = 3), at(9));
    assert_eq!(
        edited(&|q| {
            q.pop();
        }),
        Err(AssetError::Count {
            what: "source polygon indices",
            found: 39,
            expected: 40,
        })
    );
    assert_eq!(edited(&|_| ()), Ok(()));
}

#[test]
fn target_keys_have_stable_codes() {
    assert_eq!(TargetAxis::ALL.len(), TargetAxis::COUNT);
    for (index, axis) in TargetAxis::ALL.into_iter().enumerate() {
        assert_eq!(axis.index(), index);
        assert_eq!(TargetAxis::from_index(index), Some(axis));
    }
    assert_eq!(TargetAxis::from_index(TargetAxis::COUNT), None);
    // The codes are in the file: these never change.
    let code = |axis, side| TargetKey::new(axis, side).code();
    assert_eq!(code(TargetAxis::Weight, TargetSide::Decr), 0);
    assert_eq!(code(TargetAxis::Weight, TargetSide::Incr), 1);
    assert_eq!(code(TargetAxis::Cup, TargetSide::Incr), 5);
    assert_eq!(code(TargetAxis::WaistCirc, TargetSide::Decr), 10);
    assert_eq!(code(TargetAxis::LowerLegHeight, TargetSide::Incr), 29);
    let mut last = None;
    for raw in 0..30 {
        let key = TargetKey::from_code(raw).expect("a key");
        assert_eq!(key.code(), raw);
        assert!(last < Some(key), "keys grow with their codes");
        last = Some(key);
    }
    assert_eq!(TargetKey::from_code(30), None);
    assert_eq!(TargetKey::from_code(u32::MAX), None);
}

#[test]
fn topology_hash_tells_topologies_apart() {
    let cube = shapes::cube();
    let hash = topology_hash(&cube.topology);
    assert_eq!(hash, topology_hash(&cube.topology.clone()));
    // Same surface, faces listed from another corner: another topology, since
    // barycentric coordinates would name other points.
    let rotated: Vec<[u32; 3]> = cube
        .topology
        .triangles()
        .iter()
        .map(|&[a, b, c]| [b, c, a])
        .collect();
    let rotated = Topology::from_triangles(cube.topology.vertex_count(), &rotated).expect("a cube");
    assert_ne!(hash, topology_hash(&rotated));
    assert_ne!(hash, topology_hash(&shapes::icosphere(1).topology));
    // FNV-1a of nothing but the two zero counts: eight zero bytes.
    let empty = Topology::from_triangles(0, &[]).expect("empty");
    let expected = (0..8).fold(0xcbf2_9ce4_8422_2325_u64, |h, _| {
        h.wrapping_mul(0x0100_0000_01b3)
    });
    assert_eq!(topology_hash(&empty), expected);
}

// ---------------------------------------------------------------------------
// Triangulation of the quads (D16)
// ---------------------------------------------------------------------------

proptest! {
    #[test]
    fn quads_are_split_along_the_shorter_diagonal(seed in any::<u64>(), n in 4_u32..9, m in 4_u32..9) {
        let (positions, quads) = quad_torus(n, m, &mut Rng(seed));
        let split = triangulate_quads(&positions, &quads).expect("few quads");
        prop_assert_eq!(split.triangles.len(), 2 * quads.len());
        let dist2 = |i: u32, j: u32| {
            (positions[i as usize].as_dvec3() - positions[j as usize].as_dvec3()).length_squared()
        };
        for (index, (&[a, b, c, d], pair)) in quads.iter().zip(split.triangles.as_chunks::<2>().0).enumerate() {
            let quad = u32::try_from(index).expect("few quads");
            prop_assert_eq!(&split.quad_of_face[2 * index..2 * index + 2], &[quad, quad]);
            // The two triangles keep the winding of the quad and share the
            // diagonal as corner 2 of the first and corner 0 of the second.
            let along_ac = [[a, b, c], [a, c, d]];
            let along_bd = [[b, c, d], [b, d, a]];
            let (ac, bd) = (dist2(a, c), dist2(b, d));
            if ac < bd {
                prop_assert_eq!(pair, &along_ac);
            } else if bd < ac {
                prop_assert_eq!(pair, &along_bd);
            } else {
                prop_assert_eq!(pair, if a.min(c) < b.min(d) { &along_ac } else { &along_bd });
            }
        }

        // The triangles are an oriented closed surface, a torus, and the
        // source polygon indices obey the rule the asset checks.
        let topology = Topology::from_triangles(n * m, &split.triangles).expect("a manifold");
        prop_assert_eq!(topology.boundary_loops(), 0);
        prop_assert_eq!(topology.euler_characteristic(), 0);
        let asset = BodyAsset::from_parts(0, topology, positions.clone(), split.quad_of_face.clone(), Vec::new());
        prop_assert!(asset.is_ok(), "{:?}", asset.err());

        // Lengths do not change in a mirror: the mirrored mesh is split the
        // same way, so a symmetric body gets a symmetric triangulation.
        let mirrored: Vec<Vec3A> = positions.iter().map(|p| Vec3A::new(-p.x, p.y, p.z)).collect();
        prop_assert_eq!(triangulate_quads(&mirrored, &quads).expect("few quads"), split);
    }
}

#[test]
fn equal_diagonals_are_split_from_the_smallest_index() {
    // A unit square in every numbering: the diagonals are exactly equal.
    let corners = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
    for shift in 0..4 {
        for flip in [false, true] {
            // Position of the vertex with index i.
            let mut positions = vec![Vec3A::ZERO; 4];
            let mut quad = [0_u32; 4];
            for (corner, &[x, y]) in (0_u32..).zip(&corners) {
                let index = if flip {
                    (7 - corner - shift) % 4
                } else {
                    (corner + shift) % 4
                };
                positions[index as usize] = Vec3A::new(x, y, 0.0);
                quad[corner as usize] = index;
            }
            let split = triangulate_quads(&positions, &[quad]).expect("one quad");
            assert_eq!(split.ties, 1);
            let [first, second] = [split.triangles[0], split.triangles[1]];
            // The shared diagonal runs from corner 0 of the second triangle to its corner 1.
            assert_eq!([second[0], second[1]], [first[0], first[2]]);
            assert!(
                second[0] == 0 || second[1] == 0,
                "quad {quad:?} split along {second:?}"
            );
            let mut all = [first[0], first[1], first[2], second[2]];
            all.sort_unstable();
            assert_eq!(all, [0, 1, 2, 3]);
        }
    }
    // An index out of range is left to the topology to report.
    let split = triangulate_quads(&[Vec3A::ZERO; 3], &[[0, 1, 2, 9]]).expect("one quad");
    assert!(matches!(
        Topology::from_triangles(3, &split.triangles),
        Err(TopologyError::IndexOutOfRange { .. })
    ));
    assert_eq!(
        triangulate_quads(&[], &[]).expect("nothing"),
        mou_mesh::body::Triangulation::default()
    );
}

// ---------------------------------------------------------------------------
// The converter
// ---------------------------------------------------------------------------

#[test]
fn obj_parser_reads_what_base_obj_uses() {
    let text = "# comment\nv 0 0 0\nv 1 0 0\nv 1 1 0\n\nv -.5 1e0 +0.25\nvt 0.5 0.5\ns off\n\
                f 1 2 3\ng body\nf 1/1 2/2 3/3 4/4\ng joint-l-eye extra\nf 4//1 3//1 2//1\ng body\nf 1 3 4\n";
    let mesh = build_body::parse_obj(text).expect("valid");
    assert_eq!(mesh.vertices.len(), 4);
    assert_eq!(mesh.vertices[3].to_array(), [-0.5, 1.0, 0.25]);
    assert_eq!(mesh.groups, ["", "body", "joint-l-eye extra"]);
    let faces: Vec<(usize, &[u32])> = mesh
        .faces
        .iter()
        .map(|f| (f.group, f.vertices.as_slice()))
        .collect();
    assert_eq!(
        faces,
        [
            (0, &[0, 1, 2][..]),
            (1, &[0, 1, 2, 3][..]),
            (2, &[3, 2, 1][..]),
            (1, &[0, 2, 3][..])
        ]
    );

    for (bad, why) in [
        ("v 1 2", "too few coordinates"),
        ("v 1 2 3 4", "too many coordinates"),
        ("v 1 2 nan", "not a number"),
        ("v 1 2 inf", "infinite"),
        ("v 1 2 1e999", "overflow"),
        ("v 1 2 x", "not a number"),
        ("v 0 0 0\nf 1 1", "two corners"),
        ("v 0 0 0\nf 1 1 2", "vertex that does not exist"),
        ("v 0 0 0\nf 0 1 1", "zero index"),
        ("v 0 0 0\nf -1 -1 -1", "relative index"),
        ("v 0 0 0\nf 1 1 99999999999", "index overflow"),
        ("v 0 0 0\nf a b c", "not an index"),
        ("curv 1 2 3", "unknown record"),
        ("call evil.obj", "unknown record"),
    ] {
        assert!(build_body::parse_obj(bad).is_err(), "{why}: {bad:?}");
    }
}

#[test]
fn target_parser_reads_sorted_displacements() {
    let text = "# header\n\n3 .1 0 -.2\n7 1 2 3\n  9\t0 0 0  \n";
    let target = build_body::parse_target(text, 10).expect("valid");
    let entries: Vec<(u32, [f64; 3])> = target.iter().map(|(i, d)| (*i, d.to_array())).collect();
    assert_eq!(
        entries,
        [
            (3, [0.1, 0.0, -0.2]),
            (7, [1.0, 2.0, 3.0]),
            (9, [0.0, 0.0, 0.0])
        ]
    );
    assert_eq!(build_body::parse_target("", 10), Ok(Vec::new()));

    for (bad, why) in [
        ("10 0 0 0", "vertex out of range"),
        ("-1 0 0 0", "negative vertex"),
        ("1.5 0 0 0", "fractional vertex"),
        ("3 0 0", "too few numbers"),
        ("3 0 0 0 0", "too many numbers"),
        ("3 0 0 nan", "not a number"),
        ("3 0 0 0\n3 0 0 0", "repeated vertex"),
        ("4 0 0 0\n3 0 0 0", "decreasing vertex"),
        ("x 0 0 0", "not a vertex"),
    ] {
        assert!(build_body::parse_target(bad, 10).is_err(), "{why}: {bad:?}");
    }
}

/// Pieces the source files are made of, and pieces they should never contain.
const TOKENS: [&str; 28] = [
    "v",
    "f",
    "g",
    "vt",
    "s",
    "#",
    " ",
    " ",
    " ",
    "\n",
    "\n",
    "\r\n",
    "\t",
    "/",
    "-",
    ".",
    "0",
    "1",
    "2",
    "13380",
    "4294967296",
    "1e999",
    "nan",
    "inf",
    "-.5",
    "body",
    "\u{0}",
    "é",
];

proptest! {
    /// The source files are untrusted: whatever they contain, the parsers
    /// answer with a mesh or an error.
    #[test]
    fn parsers_never_panic(
        pieces in proptest::collection::vec(proptest::sample::select(TOKENS.as_slice()), 0..200),
        noise in any::<String>(),
        limit in 0_usize..20,
    ) {
        let text = pieces.concat();
        for input in [text.as_str(), noise.as_str()] {
            if let Ok(mesh) = build_body::parse_obj(input) {
                let count = u32::try_from(mesh.vertices.len()).expect("few vertices");
                prop_assert!(mesh.vertices.iter().all(|v| v.is_finite()));
                prop_assert!(mesh.faces.iter().all(|f| f.vertices.len() >= 3 && f.group < mesh.groups.len()));
                prop_assert!(mesh.faces.iter().flat_map(|f| &f.vertices).all(|&v| v < count));
            }
            if let Ok(target) = build_body::parse_target(input, limit) {
                prop_assert!(target.iter().all(|(i, d)| (*i as usize) < limit && d.is_finite()));
                prop_assert!(target.windows(2).all(|w| w[0].0 < w[1].0));
            }
        }
    }
}

/// A target that is not its own mirror image is made so: a vertex of the
/// plane loses its sideways move, two twins take the mean of one and the
/// image of the other, what is left without a move is dropped and what was
/// right is not touched.
#[test]
fn a_target_is_made_its_own_mirror_image() {
    // Vertex 0 on the plane; 1 and 2, 3 and 4, 5 and 6 twins; 7 on the plane.
    let twin = [0, 2, 1, 4, 3, 6, 5, 7];
    let key = TargetKey::new(TargetAxis::Weight, TargetSide::Incr);
    let mut target = MorphTarget {
        key,
        indices: vec![0, 1, 2, 3, 5, 6, 7],
        deltas: vec![
            [0.5, 1.0, 2.0], // on the plane, sideways
            [1.0, 2.0, 3.0], // mirrored by 2: untouched
            [-1.0, 2.0, 3.0],
            [0.25, 0.0, 0.0], // its twin, 4, has no entry
            [0.5, 0.0, 0.0],  // 5 and 6 move the same way: nothing is left
            [0.5, 0.0, 0.0],
            [0.25, 0.0, 0.0], // on the plane, only sideways: dropped
        ],
    };
    let repair = build_body::symmetrize_target(&twin, &mut target);
    assert_eq!(
        (repair.midline_sideways, repair.asymmetric_pairs),
        (2, 2),
        "{repair:?}"
    );
    assert!((repair.midline_sideways_mm - 0.5).abs() < 1e-12);
    assert!((repair.asymmetry_mm - 1.0).abs() < 1e-12);
    assert_eq!(target.indices, [0, 1, 2, 3, 4]);
    assert_eq!(
        target.deltas,
        [
            [0.0, 1.0, 2.0],
            [1.0, 2.0, 3.0],
            [-1.0, 2.0, 3.0],
            [0.125, 0.0, 0.0],
            [-0.125, 0.0, 0.0],
        ]
    );
    // Its own mirror image now: nothing more to repair, nothing changes.
    let before = target.clone();
    let again = build_body::symmetrize_target(&twin, &mut target);
    assert_eq!(again, build_body::TargetRepair::default());
    assert_eq!(target, before);
}

/// With the `MakeHuman` source files in `assets/sources/makehuman` (not under
/// version control: `node scripts/fetch-makehuman.mjs` downloads them), the
/// converter must give back the versioned asset byte for byte.
#[test]
fn rebuilding_from_the_sources_gives_the_versioned_asset() {
    let sources = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/sources/makehuman");
    if !sources.join(build_body::BASE_OBJ).is_file() {
        eprintln!(
            "SKIPPED: the MakeHuman sources are not in {}; the rebuild was not compared",
            sources.display()
        );
        return;
    }
    let build = build_body::build(&sources).expect("the sources are complete and well formed");
    let report = &build.report;
    assert_eq!(report.stops, Vec::<String>::new(), "stop conditions");
    let (asset, bytes) = build.asset.as_ref().expect("an asset");
    assert!(
        bytes.as_slice() == ASSET,
        "the rebuilt asset differs from the versioned one"
    );
    assert_eq!(asset, &decode_versioned());
    // Deterministic: a second run gives the same bytes.
    let again = build_body::build(&sources).expect("second run");
    assert!(again.asset.is_some_and(|(_, b)| b == *bytes));

    // What the task asked to measure, as found.
    assert_eq!(
        (report.body_quads, report.body_non_quads),
        (FEMALE_V1_QUADS as usize, 0)
    );
    assert_eq!(
        report.quad_edges.boundary + report.quad_edges.non_manifold + report.quad_edges.misoriented,
        0
    );
    assert_eq!(report.components, 1);
    assert_eq!(report.manifold_defect, None);
    assert_eq!(report.symmetry.vertices_without_exact_mirror, 0);
    assert_eq!(report.symmetry.asymmetric_triangles, Some(0));
    assert_eq!(report.geometry.degenerate_triangles, 0);
    let [low, high] = build_body::ARM_ANGLE_RANGE_DEG;
    for limb in &report.limbs {
        assert!((low..=high).contains(&limb.arm_from_vertical_deg));
    }
    assert_eq!(
        report.limbs[0].arm_from_vertical_deg,
        report.limbs[1].arm_from_vertical_deg
    );
    let zones = report.zones.as_ref().expect("the zones were found");
    assert_eq!(zones.faces.iter().sum::<usize>(), asset.zones.len());
    assert!(zones.faces.iter().all(|&count| count > 0));
    // What `symmetrize_target` repaired: one target, thirteen vertices of
    // the middle line moved sideways by the last decimal of the file.
    let repaired: Vec<_> = report
        .targets
        .iter()
        .filter(|t| t.midline_sideways + t.asymmetric_pairs > 0)
        .map(|t| (t.key, t.midline_sideways, t.asymmetric_pairs))
        .collect();
    let hips = TargetKey::new(TargetAxis::HipsCirc, TargetSide::Incr);
    assert_eq!(repaired, [(hips, 13, 0)]);
    let hips = report.targets.iter().find(|t| t.key == hips);
    assert!(hips.is_some_and(|t| (t.midline_sideways_mm - 0.1).abs() < 1e-6));
    assert!(report.to_json().starts_with("{\n  \"source\": {"));
    assert!(build.scene.starts_with(b"MOUSCENE1"));
}
