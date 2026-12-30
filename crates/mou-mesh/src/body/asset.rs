//! The body asset in memory: what a base body is made of, and the rules it obeys.
//!
//! A base body (decision D17) is a fixed [`Topology`], the positions of its
//! neutral shape and a set of morph targets. Every size of the body is
//! `neutral + Σ weight · target` (decision D18) over the same topology, so a
//! point drawn on one size stays on the body for every other size.
//!
//! **Rules** (checked by [`BodyAsset::validate`], which decoding always runs):
//! - one finite neutral position per vertex, in mm;
//! - `meta.topology_hash` is [`topology_hash`] of the topology;
//! - `quad_of_face` names the source polygon of every triangle, see
//!   [`BodyAsset::quad_of_face`];
//! - targets are sorted by key without repetitions; inside a target the vertex
//!   indices are strictly increasing and in range, with one finite delta each;
//! - landmarks, reference lines and measurement definitions obey the rules of
//!   [`refs`](super::refs);
//! - `zones` has one entry per face, each a single zone or none.
//!
//! The byte layout is in [`format`](super::format).

use glam::Vec3A;

use super::refs::{BodyRefs, LandmarkKey, MeasureDefect, MeasureDefs, RefLineKey};
use super::zones::FaceZone;
use crate::ids::HalfEdgeId;
use crate::path::PathError;
use crate::topology::{Topology, TopologyError};

/// Version of the `.moubody` layout this build reads and writes. Version 2
/// added the zones of the faces (M2, decision D33).
pub const FORMAT_VERSION: u32 = 2;

/// [`BodyMeta::body_id`] of the female base body, `assets/body/female-v1.moubody`.
pub const BODY_FEMALE_V1: u32 = 1;

/// A direction in which the body can be morphed: one weight of the model
/// `neutral + Σ weight · target` (decision D18).
///
/// Each axis has two targets, [`TargetSide::Decr`] for negative weights and
/// [`TargetSide::Incr`] for positive ones. The discriminant is the index of
/// the weight and part of the file format: variants are only ever appended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum TargetAxis {
    /// Body mass, uniformly: from lean to heavy.
    Weight,
    /// Stature.
    Height,
    /// Breast volume.
    Cup,
    BustCirc,
    UnderbustCirc,
    WaistCirc,
    HipsCirc,
    /// Shoulder width.
    ShoulderDist,
    NeckHeight,
    /// Length of the back from the nape to the waist.
    NapeToWaist,
    WaistToHip,
    UpperArmLength,
    LowerArmLength,
    UpperLegHeight,
    LowerLegHeight,
}

impl TargetAxis {
    /// Number of axes.
    pub const COUNT: usize = 15;

    /// Every axis, in index order.
    pub const ALL: [Self; Self::COUNT] = [
        Self::Weight,
        Self::Height,
        Self::Cup,
        Self::BustCirc,
        Self::UnderbustCirc,
        Self::WaistCirc,
        Self::HipsCirc,
        Self::ShoulderDist,
        Self::NeckHeight,
        Self::NapeToWaist,
        Self::WaistToHip,
        Self::UpperArmLength,
        Self::LowerArmLength,
        Self::UpperLegHeight,
        Self::LowerLegHeight,
    ];

    /// Index of the axis, `0..COUNT`: the position of its weight.
    #[inline]
    pub const fn index(self) -> usize {
        self as usize
    }

    /// The axis with the given index.
    #[inline]
    pub fn from_index(index: usize) -> Option<Self> {
        Self::ALL.get(index).copied()
    }
}

/// Which half of an axis a target covers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum TargetSide {
    /// Applied with weight `-w` when the weight `w` of the axis is negative.
    Decr,
    /// Applied with weight `w` when it is positive.
    Incr,
}

/// Identifies a morph target: an axis and one of its two sides.
///
/// Keys are ordered by axis, then `Decr` before `Incr`: the order of
/// [`BodyAsset::targets`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TargetKey {
    pub axis: TargetAxis,
    pub side: TargetSide,
}

impl TargetKey {
    #[inline]
    pub const fn new(axis: TargetAxis, side: TargetSide) -> Self {
        Self { axis, side }
    }

    /// The key as stored in the file: `2 * axis + side`. Increasing with the
    /// order of the keys.
    #[inline]
    pub const fn code(self) -> u32 {
        2 * (self.axis as u32) + self.side as u32
    }

    /// Inverse of [`TargetKey::code`]; `None` for a code no key has.
    pub fn from_code(code: u32) -> Option<Self> {
        let axis = TargetAxis::from_index(usize::try_from(code / 2).ok()?)?;
        let side = if code.is_multiple_of(2) {
            TargetSide::Decr
        } else {
            TargetSide::Incr
        };
        Some(Self { axis, side })
    }
}

/// A sparse displacement field: `deltas[i]`, in mm, is added to the vertex
/// `indices[i]` with the weight of the target.
///
/// `indices` is strictly increasing, so a target can be applied in one forward
/// pass and two targets can be merged like sorted lists.
#[derive(Debug, Clone, PartialEq)]
pub struct MorphTarget {
    pub key: TargetKey,
    pub indices: Vec<u32>,
    pub deltas: Vec<[f32; 3]>,
}

/// Identity of an asset.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BodyMeta {
    /// [`FORMAT_VERSION`] of the layout the asset was read from.
    pub format_version: u32,
    /// Which base body this is, e.g. [`BODY_FEMALE_V1`]. A document names its
    /// body with this id.
    pub body_id: u32,
    /// [`topology_hash`] of the topology. The topology of a published body
    /// never changes (decision D17): points saved in a document are a face
    /// index and two barycentric coordinates, and this hash is what tells
    /// that they still mean the same place.
    pub topology_hash: u64,
}

/// A base body. See the [module docs](self).
#[derive(Debug, Clone, PartialEq)]
pub struct BodyAsset {
    pub meta: BodyMeta,
    pub topology: Topology,
    /// Neutral shape, mm, in the frame of decision D15: Y up, +Z in front of
    /// the body, +X on the body's left, soles on the plane `y = 0`.
    pub neutral: Vec<Vec3A>,
    /// For every triangle, the index of the polygon of the source mesh it
    /// comes from, counted in face order: the values start at 0 and grow by 0
    /// or 1 from one face to the next.
    ///
    /// A source quad is two consecutive faces `f`, `f + 1` with the same
    /// value. They meet along the diagonal chosen by [`triangulate_quads`]:
    /// corner 2 of face `f` and corner 0 of face `f + 1` are the two twin
    /// half-edges of that diagonal. A source triangle is one face.
    pub quad_of_face: Vec<u32>,
    /// Sorted by key.
    pub targets: Vec<MorphTarget>,
    pub refs: BodyRefs,
    pub measures: MeasureDefs,
    /// The zone of every face: head, hand, foot, arm or none (decision D33).
    /// See [`zones`](super::zones).
    pub zones: Vec<FaceZone>,
}

/// Why a byte string is not a body asset, or why the parts of an asset do not
/// fit together.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AssetError {
    #[error("not a body asset: the file does not start with the .moubody signature")]
    BadMagic,
    #[error("body asset format version {found}; this build reads version {supported}")]
    UnsupportedVersion { found: u32, supported: u32 },
    /// The data ends, or a count promises more than what is there.
    #[error("truncated: {needed} bytes needed at offset {offset}, {available} available")]
    Truncated {
        offset: usize,
        needed: u64,
        available: usize,
    },
    #[error("expected chunk {expected} at offset {offset}, found {found}")]
    UnexpectedChunk {
        offset: usize,
        expected: ChunkTag,
        found: ChunkTag,
    },
    #[error("chunk {chunk} has {extra} bytes more than its content")]
    ChunkTooLong { chunk: ChunkTag, extra: usize },
    #[error("{0} bytes after the last chunk")]
    TrailingBytes(usize),
    #[error("the triangles are not an oriented manifold: {0}")]
    Topology(#[from] TopologyError),
    #[error("topology hash: {stored:#018x} stored, {computed:#018x} computed")]
    TopologyHash { stored: u64, computed: u64 },
    #[error("{what}: {found} entries, {expected} expected")]
    Count {
        what: &'static str,
        found: usize,
        expected: usize,
    },
    #[error("{what} {index} is not finite")]
    NonFinite { what: &'static str, index: usize },
    /// `quad_of_face` breaks its rule at this face, see [`BodyAsset::quad_of_face`].
    #[error("face {face} breaks the rule of the source polygon indices")]
    QuadOfFace { face: u32 },
    #[error("unknown morph target key {code}")]
    UnknownTargetKey { code: u32 },
    /// Target `index` has a key not greater than the one before.
    #[error("morph target {index} is out of order or repeated")]
    TargetOrder { index: usize },
    /// Entry `entry` of target `index` names a vertex out of range or not
    /// greater than the one before.
    #[error("morph target {index}: the vertex of entry {entry} is out of range or out of order")]
    TargetEntry { index: usize, entry: usize },
    /// Run `run` of target `index` is empty, out of range, or touches the run
    /// before (which would then be one run).
    #[error("morph target {index}: run {run} is empty, out of range or not after a gap")]
    TargetRun { index: usize, run: usize },
    #[error("too many elements for 32-bit indices")]
    TooLarge,
    /// A code no key or kind of `what` has.
    #[error("unknown {what} {code}")]
    UnknownCode { what: &'static str, code: u32 },
    /// Entry `index` of the landmarks or of the reference lines has a key not
    /// greater than the one before.
    #[error("{what} {index} is out of order or repeated")]
    RefOrder { what: &'static str, index: usize },
    #[error("landmark {key:?} is not a canonical point of the body")]
    Landmark { key: LandmarkKey },
    #[error("reference line {key:?} is not a valid path: {error}")]
    RefLine { key: RefLineKey, error: PathError },
    /// The line is open where its key wants a ring (or the reverse), or it
    /// has fewer than two points.
    #[error(
        "reference line {key:?} is open instead of closed, closed instead of open, or too short"
    )]
    RefLineShape { key: RefLineKey },
    /// Measurement `index` (see `MeasureKey`) cannot be evaluated.
    #[error("measurement {index}: {defect}")]
    Measure { index: usize, defect: MeasureDefect },
    /// The zone of this face is not one zone or none.
    #[error("the zone of face {face} is not a single known zone")]
    FaceZone { face: u32 },
}

/// Four-byte name of a chunk of the file, for error messages.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ChunkTag(pub [u8; 4]);

impl std::fmt::Display for ChunkTag {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "\"{}\"", self.0.escape_ascii())
    }
}

/// Offset basis and prime of the 64-bit FNV-1a hash (Fowler, Noll, Vo).
const FNV_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

/// Fingerprint of a topology: the 64-bit FNV-1a hash of the vertex count, the
/// face count and the triangle list, each as little-endian `u32`.
///
/// Two topologies with the same hash have, for our purposes, the same faces in
/// the same order with the same corners: a face index and a pair of
/// barycentric coordinates name the same place in both. FNV-1a is not a
/// cryptographic hash; it guards against mistakes, not against forgery.
pub fn topology_hash(topology: &Topology) -> u64 {
    let counts = [topology.vertex_count(), topology.face_count()];
    counts
        .iter()
        .chain(topology.indices())
        .flat_map(|value| value.to_le_bytes())
        .fold(FNV_OFFSET_BASIS, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(FNV_PRIME)
        })
}

/// Result of [`triangulate_quads`].
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Triangulation {
    /// Two triangles per quad, in quad order.
    pub triangles: Vec<[u32; 3]>,
    /// The quad of every triangle: `0, 0, 1, 1, 2, 2, …`.
    pub quad_of_face: Vec<u32>,
    /// Quads whose two diagonals have exactly the same length, decided by the
    /// index rule.
    pub ties: u32,
}

/// Splits every quad in two triangles along the diagonal fixed by decision
/// D16: the shorter one on `positions`, and when the two are equally long the
/// one that starts from the vertex with the smallest index.
///
/// The quad `(a, b, c, d)` becomes `(a, b, c), (a, c, d)` when split along
/// `a–c` and `(b, c, d), (b, d, a)` when split along `b–d`: the winding is
/// kept, and the diagonal is always corner 2 of the first triangle and corner
/// 0 of the second.
///
/// Lengths are compared as squared lengths computed in `f64` from the `f32`
/// positions. Mirroring the positions through a coordinate plane changes no
/// squared length, so a mirror-symmetric mesh gets a mirror-symmetric
/// triangulation, except for quads that straddle the plane.
///
/// A vertex index out of range is not an error here: its diagonal counts as a
/// tie, and [`Topology::from_triangles`] will report the index.
///
/// # Errors
/// [`AssetError::TooLarge`] with more than `u32::MAX` quads.
pub fn triangulate_quads(
    positions: &[Vec3A],
    quads: &[[u32; 4]],
) -> Result<Triangulation, AssetError> {
    let diagonal_sq = |i: u32, j: u32| -> f64 {
        let p = usize::try_from(i).ok().and_then(|i| positions.get(i));
        let q = usize::try_from(j).ok().and_then(|j| positions.get(j));
        match (p, q) {
            (Some(p), Some(q)) => (p.as_dvec3() - q.as_dvec3()).length_squared(),
            _ => f64::NAN,
        }
    };
    let mut out = Triangulation {
        triangles: Vec::with_capacity(quads.len() * 2),
        quad_of_face: Vec::with_capacity(quads.len() * 2),
        ties: 0,
    };
    for (index, &[a, b, c, d]) in quads.iter().enumerate() {
        let quad = u32::try_from(index).map_err(|_| AssetError::TooLarge)?;
        let (ac, bd) = (diagonal_sq(a, c), diagonal_sq(b, d));
        let along_ac = if ac < bd {
            true
        } else if bd < ac {
            false
        } else {
            out.ties += 1;
            a.min(c) < b.min(d)
        };
        if along_ac {
            out.triangles.extend([[a, b, c], [a, c, d]]);
        } else {
            out.triangles.extend([[b, c, d], [b, d, a]]);
        }
        out.quad_of_face.extend([quad, quad]);
    }
    Ok(out)
}

impl BodyAsset {
    /// Puts together an asset of the current format version, with no
    /// reference lines and no measurements (see [`BodyAsset::with_refs`]) and
    /// every face in no zone (see [`BodyAsset::with_zones`]), and validates
    /// it.
    ///
    /// # Errors
    /// The first rule of the [module docs](self) the parts break.
    pub fn from_parts(
        body_id: u32,
        topology: Topology,
        neutral: Vec<Vec3A>,
        quad_of_face: Vec<u32>,
        targets: Vec<MorphTarget>,
    ) -> Result<Self, AssetError> {
        let meta = BodyMeta {
            format_version: FORMAT_VERSION,
            body_id,
            topology_hash: topology_hash(&topology),
        };
        let asset = Self {
            meta,
            topology,
            neutral,
            quad_of_face,
            targets,
            refs: BodyRefs::default(),
            measures: MeasureDefs::default(),
            zones: Vec::new(),
        };
        let faces = asset.topology.triangles().len();
        let asset = Self {
            zones: vec![FaceZone::NONE; faces],
            ..asset
        };
        asset.validate()?;
        Ok(asset)
    }

    /// The same body with these landmarks, reference lines and measurement
    /// definitions, validated.
    ///
    /// # Errors
    /// The first rule of [`refs`](super::refs) they break.
    pub fn with_refs(mut self, refs: BodyRefs, measures: MeasureDefs) -> Result<Self, AssetError> {
        self.refs = refs;
        self.measures = measures;
        self.validate()?;
        Ok(self)
    }

    /// The same body with these face zones, validated.
    ///
    /// # Errors
    /// `zones` does not have one entry per face, or an entry is not a single
    /// zone.
    pub fn with_zones(mut self, zones: Vec<FaceZone>) -> Result<Self, AssetError> {
        self.zones = zones;
        self.validate()?;
        Ok(self)
    }

    /// Checks every rule of the [module docs](self). The topology is valid by
    /// construction; this is about how the other parts fit it.
    ///
    /// Cost: one pass over each array, no allocation.
    ///
    /// # Errors
    /// The first broken rule, in the order: version, neutral positions,
    /// topology hash, source polygons, targets, landmarks, reference lines,
    /// measurements, face zones.
    pub fn validate(&self) -> Result<(), AssetError> {
        if self.meta.format_version != FORMAT_VERSION {
            return Err(AssetError::UnsupportedVersion {
                found: self.meta.format_version,
                supported: FORMAT_VERSION,
            });
        }
        let vertex_count = self.topology.vertex_count();
        if u32::try_from(self.neutral.len()) != Ok(vertex_count) {
            return Err(AssetError::Count {
                what: "neutral positions",
                found: self.neutral.len(),
                expected: vertex_count as usize,
            });
        }
        if let Some(index) = self.neutral.iter().position(|p| !p.is_finite()) {
            return Err(AssetError::NonFinite {
                what: "neutral position",
                index,
            });
        }
        let computed = topology_hash(&self.topology);
        if self.meta.topology_hash != computed {
            return Err(AssetError::TopologyHash {
                stored: self.meta.topology_hash,
                computed,
            });
        }
        self.validate_quads()?;
        self.validate_targets()?;
        self.refs.validate(&self.topology)?;
        self.measures.validate(&self.refs, &self.topology)?;
        self.validate_zones()
    }

    fn validate_zones(&self) -> Result<(), AssetError> {
        let faces = self.topology.triangles().len();
        if self.zones.len() != faces {
            return Err(AssetError::Count {
                what: "face zones",
                found: self.zones.len(),
                expected: faces,
            });
        }
        match (0_u32..).zip(&self.zones).find(|(_, z)| !z.is_single()) {
            Some((face, _)) => Err(AssetError::FaceZone { face }),
            None => Ok(()),
        }
    }

    fn validate_quads(&self) -> Result<(), AssetError> {
        let faces = self.topology.triangles().len();
        if self.quad_of_face.len() != faces {
            return Err(AssetError::Count {
                what: "source polygon indices",
                found: self.quad_of_face.len(),
                expected: faces,
            });
        }
        // `prev` is the polygon of the face before, `run` how many faces it has so far.
        let (mut prev, mut run) = (0_u32, 0_u32);
        for (face, &quad) in (0_u32..).zip(&self.quad_of_face) {
            let ok = if face == 0 {
                run = 1;
                quad == 0
            } else if quad == prev {
                run += 1;
                // The two triangles of a quad meet along its diagonal.
                run == 2
                    && self.topology.twin(HalfEdgeId(3 * (face - 1) + 2))
                        == Some(HalfEdgeId(3 * face))
            } else {
                run = 1;
                prev.checked_add(1) == Some(quad)
            };
            if !ok {
                return Err(AssetError::QuadOfFace { face });
            }
            prev = quad;
        }
        Ok(())
    }

    fn validate_targets(&self) -> Result<(), AssetError> {
        let vertex_count = self.topology.vertex_count();
        for (index, target) in self.targets.iter().enumerate() {
            if index > 0 && self.targets[index - 1].key >= target.key {
                return Err(AssetError::TargetOrder { index });
            }
            if target.indices.len() != target.deltas.len() {
                return Err(AssetError::Count {
                    what: "morph target deltas",
                    found: target.deltas.len(),
                    expected: target.indices.len(),
                });
            }
            let mut prev = None;
            for (entry, &vertex) in target.indices.iter().enumerate() {
                if vertex >= vertex_count || prev.is_some_and(|p| p >= vertex) {
                    return Err(AssetError::TargetEntry { index, entry });
                }
                prev = Some(vertex);
            }
            let finite = |d: &[f32; 3]| d.iter().all(|x| x.is_finite());
            if let Some(entry) = target.deltas.iter().position(|d| !finite(d)) {
                return Err(AssetError::NonFinite {
                    what: "morph target delta",
                    index: entry,
                });
            }
        }
        Ok(())
    }

    /// The target with the given key, if the body has it.
    pub fn target(&self, key: TargetKey) -> Option<&MorphTarget> {
        let index = self.targets.binary_search_by_key(&key, |t| t.key).ok()?;
        self.targets.get(index)
    }

    /// Number of polygons of the source mesh (quads, for a `MakeHuman` body).
    pub fn source_polygon_count(&self) -> u32 {
        self.quad_of_face
            .last()
            .map_or(0, |last| last.saturating_add(1))
    }
}
