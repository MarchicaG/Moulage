//! The `.moubody` byte layout, version 2, and its reader and writer.
//!
//! Everything is little-endian and read with explicit conversions: no
//! alignment requirement, no `unsafe`, the same bytes on every platform.
//!
//! ```text
//! header, 24 bytes
//!   0   8  signature "MOUBODY\0"
//!   8   4  u32 format version (2)
//!  12   4  u32 body id
//!  16   8  u64 topology hash (FNV-1a, see `topology_hash`)
//! then seven chunks, always these, always in this order, and nothing after:
//!   4  tag     "TOPO" "NEUT" "QUAD" "TARG" "REFS" "MEAS" "ZONE"
//!   8  u64     length of the content in bytes
//!   …  content
//!
//! TOPO  u32 vertex count V, u32 face count F, then F × 3 u32 vertex indices
//! NEUT  V × 3 f32: neutral positions, mm
//! QUAD  F × u32: source polygon of every face
//! TARG  u32 target count, then for each target
//!         u32 key (2 × axis + side), u32 run count R, u32 entry count N,
//!         R × (u32 first vertex, u32 length),
//!         N × 3 f32: deltas, mm
//! REFS  u32 landmark count, then for each landmark, by increasing key
//!         u32 key, u32 face, f32 u, f32 v
//!       u32 line count, then for each line, by increasing key
//!         u32 key, path
//! MEAS  the eight measurements in the order of `MeasureKey`, each
//!         u32 kind, then
//!           0 height      nothing
//!           1 hull girth  u32 line key
//!           2 path length path
//!           3 polyline    u32 count, count × u32 landmark key
//!           4 drop        u32 line key, u32 landmark key
//! ZONE  F × u8: zone of every face, the bits of `FaceZone`
//!         0 none (trunk and legs), 1 head, 2 hand, 4 foot, 8 arm
//!
//! path  u32 closed (0 or 1), u32 point count, then for each point
//!         u32 kind, then
//!           0 vertex  u32 vertex
//!           1 edge    u32 edge, f64 parameter
//!           2 face    u32 face, f32 u, f32 v
//! ```
//!
//! Version 1 had no `ZONE` chunk. A version 1 file is refused, not read
//! with empty zones: the only assets are the ones built into the program,
//! and they are rebuilt with it.
//!
//! **Runs.** The vertices of a target are stored as runs of consecutive
//! indices instead of one index per entry: morph targets move whole regions
//! of the body, whose vertices are numbered together, so the runs take a
//! few hundred bytes where the indices would take a quarter of the file.
//! Runs are maximal: each one starts after a gap from the one before.
//!
//! **One encoding per asset.** The decoder accepts exactly the bytes the
//! encoder writes: fixed chunk order, exact lengths, maximal runs, no
//! padding, no trailing bytes. Encoding what was decoded gives back the
//! input, so "same bytes" and "same asset" mean the same thing.
//!
//! **Untrusted input.** Every count is checked against the bytes that are
//! actually there before anything is allocated or indexed: memory use is
//! bounded by the length of the input, and no input makes the decoder panic.

use glam::Vec3A;

use super::asset::{
    AssetError, BodyAsset, BodyMeta, ChunkTag, FORMAT_VERSION, MorphTarget, TargetKey,
};
use super::refs::{BodyRefs, LandmarkKey, MeasureDef, MeasureDefs, MeasureKey, RefLineKey};
use super::zones::FaceZone;
use crate::ids::{EdgeId, FaceId, VertexId};
use crate::path::{PathPoint, SurfacePath};
use crate::surface_point::SurfacePoint;
use crate::topology::Topology;

/// First eight bytes of every `.moubody` file.
pub const MAGIC: [u8; 8] = *b"MOUBODY\0";

const TOPO: ChunkTag = ChunkTag(*b"TOPO");
const NEUT: ChunkTag = ChunkTag(*b"NEUT");
const QUAD: ChunkTag = ChunkTag(*b"QUAD");
const TARG: ChunkTag = ChunkTag(*b"TARG");
const REFS: ChunkTag = ChunkTag(*b"REFS");
const MEAS: ChunkTag = ChunkTag(*b"MEAS");
const ZONE: ChunkTag = ChunkTag(*b"ZONE");

/// Bytes of a `u32` or an `f32`.
const WORD: usize = 4;

/// Kinds of a path point in the file.
const POINT_VERTEX: u32 = 0;
const POINT_EDGE: u32 = 1;
const POINT_FACE: u32 = 2;

/// Bytes of the smallest path point (a vertex): what a point count is
/// checked against before anything is allocated.
const MIN_POINT_BYTES: usize = 2 * WORD;

/// Kinds of a measurement in the file.
const MEASURE_HEIGHT: u32 = 0;
const MEASURE_HULL_GIRTH: u32 = 1;
const MEASURE_PATH_LENGTH: u32 = 2;
const MEASURE_POLYLINE: u32 = 3;
const MEASURE_DROP: u32 = 4;

/// Cursor over the input. Offsets in errors are from the start of the file,
/// also inside a chunk.
pub(super) struct Reader<'a> {
    /// The input up to the end of what this reader may see.
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    pub(super) fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, pos: 0 }
    }

    pub(super) fn remaining(&self) -> usize {
        self.bytes.len() - self.pos
    }

    /// The next `len` bytes.
    pub(super) fn take(&mut self, len: u64) -> Result<&'a [u8], AssetError> {
        let truncated = AssetError::Truncated {
            offset: self.pos,
            needed: len,
            available: self.remaining(),
        };
        let Ok(len) = usize::try_from(len) else {
            return Err(truncated);
        };
        let Some(slice) = self.bytes.get(self.pos..).and_then(|rest| rest.get(..len)) else {
            return Err(truncated);
        };
        self.pos += len;
        Ok(slice)
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N], AssetError> {
        let slice = self.take(N as u64)?;
        let mut out = [0; N];
        out.copy_from_slice(slice);
        Ok(out)
    }

    pub(super) fn u32(&mut self) -> Result<u32, AssetError> {
        self.array().map(u32::from_le_bytes)
    }

    pub(super) fn u64(&mut self) -> Result<u64, AssetError> {
        self.array().map(u64::from_le_bytes)
    }

    pub(super) fn f32(&mut self) -> Result<f32, AssetError> {
        self.array().map(f32::from_le_bytes)
    }

    pub(super) fn f64(&mut self) -> Result<f64, AssetError> {
        self.array().map(f64::from_le_bytes)
    }

    /// The bytes of `count` items of `size` bytes each. Nothing is allocated:
    /// a count larger than what the input holds is an error here.
    pub(super) fn items(&mut self, count: u32, size: usize) -> Result<&'a [u8], AssetError> {
        self.take(u64::from(count) * size as u64)
    }

    /// Enters the chunk `tag`, which must be the next one: the reader returned
    /// sees its content only, and `self` moves past it.
    pub(super) fn chunk(&mut self, tag: ChunkTag) -> Result<Reader<'a>, AssetError> {
        let offset = self.pos;
        let found = ChunkTag(self.array()?);
        if found != tag {
            return Err(AssetError::UnexpectedChunk {
                offset,
                expected: tag,
                found,
            });
        }
        let len = self.u64()?;
        let start = self.pos;
        self.take(len)?;
        Ok(Reader {
            bytes: &self.bytes[..self.pos],
            pos: start,
        })
    }

    /// Ends a chunk: all of its content must have been read.
    pub(super) fn finish(self, tag: ChunkTag) -> Result<(), AssetError> {
        match self.remaining() {
            0 => Ok(()),
            extra => Err(AssetError::ChunkTooLong { chunk: tag, extra }),
        }
    }
}

/// Iterates the little-endian `u32` words of `bytes`.
pub(super) fn words(bytes: &[u8]) -> impl Iterator<Item = u32> + '_ {
    let (whole, _) = bytes.as_chunks::<WORD>();
    whole.iter().map(|word| u32::from_le_bytes(*word))
}

/// Iterates `bytes` as triples of little-endian `f32`.
fn triples(bytes: &[u8]) -> impl Iterator<Item = [f32; 3]> + '_ {
    let mut values = words(bytes).map(f32::from_bits);
    std::iter::from_fn(move || Some([values.next()?, values.next()?, values.next()?]))
}

/// Output buffer.
pub(super) struct Writer {
    bytes: Vec<u8>,
}

impl Writer {
    pub(super) fn u32(&mut self, value: u32) {
        self.bytes.extend_from_slice(&value.to_le_bytes());
    }

    pub(super) fn f32(&mut self, value: f32) {
        self.bytes.extend_from_slice(&value.to_le_bytes());
    }

    pub(super) fn f64(&mut self, value: f64) {
        self.bytes.extend_from_slice(&value.to_le_bytes());
    }

    /// A count of elements of an asset. Counts above `u32::MAX` cannot come
    /// from a valid asset (indices are `u32`); they saturate, and the result
    /// does not decode.
    pub(super) fn count(&mut self, len: usize) {
        self.u32(u32::try_from(len).unwrap_or(u32::MAX));
    }

    /// Writes a chunk: the tag, the length of what `content` writes, the content.
    pub(super) fn chunk(&mut self, tag: ChunkTag, content: impl FnOnce(&mut Self)) {
        self.bytes.extend_from_slice(&tag.0);
        let len_at = self.bytes.len();
        self.bytes.extend_from_slice(&0_u64.to_le_bytes());
        let start = self.bytes.len();
        content(self);
        let len = (self.bytes.len() - start) as u64;
        self.bytes[len_at..start].copy_from_slice(&len.to_le_bytes());
    }
}

/// Reads a key of the references; `what` names its kind in the error.
fn decode_key<K>(
    content: &mut Reader<'_>,
    what: &'static str,
    from_code: impl FnOnce(u32) -> Option<K>,
) -> Result<K, AssetError> {
    let code = content.u32()?;
    from_code(code).ok_or(AssetError::UnknownCode { what, code })
}

/// Reads a path. What it holds is checked later, by `BodyAsset::validate`:
/// here only the layout.
fn decode_path(content: &mut Reader<'_>) -> Result<SurfacePath, AssetError> {
    let closed = match content.u32()? {
        0 => false,
        1 => true,
        code => {
            return Err(AssetError::UnknownCode {
                what: "closed flag of a path",
                code,
            });
        }
    };
    let count = content.u32()?;
    // Every point takes at least `MIN_POINT_BYTES`: a count the input cannot
    // hold is refused before the allocation.
    let needed = u64::from(count) * MIN_POINT_BYTES as u64;
    if needed > content.remaining() as u64 {
        return Err(AssetError::Truncated {
            offset: content.pos,
            needed,
            available: content.remaining(),
        });
    }
    // u32 to usize: lossless on every supported target.
    let mut points = Vec::with_capacity(count as usize);
    for _ in 0..count {
        points.push(match content.u32()? {
            POINT_VERTEX => PathPoint::Vertex(VertexId(content.u32()?)),
            POINT_EDGE => PathPoint::Edge {
                edge: EdgeId(content.u32()?),
                t: content.f64()?,
            },
            POINT_FACE => PathPoint::Face(SurfacePoint {
                face: FaceId(content.u32()?),
                uv: [content.f32()?, content.f32()?],
            }),
            code => {
                return Err(AssetError::UnknownCode {
                    what: "kind of path point",
                    code,
                });
            }
        });
    }
    Ok(SurfacePath { points, closed })
}

/// Writes a path.
fn encode_path(path: &SurfacePath, out: &mut Writer) {
    out.u32(u32::from(path.closed));
    out.count(path.points.len());
    for point in &path.points {
        match *point {
            PathPoint::Vertex(vertex) => {
                out.u32(POINT_VERTEX);
                out.u32(vertex.0);
            }
            PathPoint::Edge { edge, t } => {
                out.u32(POINT_EDGE);
                out.u32(edge.0);
                out.f64(t);
            }
            PathPoint::Face(point) => {
                out.u32(POINT_FACE);
                out.u32(point.face.0);
                out.f32(point.uv[0]);
                out.f32(point.uv[1]);
            }
        }
    }
}

/// Reads the `REFS` chunk.
fn decode_refs(content: &mut Reader<'_>) -> Result<BodyRefs, AssetError> {
    let landmark_count = content.u32()?;
    let landmarks = content.items(landmark_count, 4 * WORD)?;
    let mut refs = BodyRefs::default();
    for entry in landmarks.as_chunks::<{ 4 * WORD }>().0 {
        let mut fields = words(entry);
        let (Some(code), Some(face), Some(u), Some(v)) =
            (fields.next(), fields.next(), fields.next(), fields.next())
        else {
            break;
        };
        let key = LandmarkKey::from_code(code).ok_or(AssetError::UnknownCode {
            what: "landmark key",
            code,
        })?;
        let point = SurfacePoint {
            face: FaceId(face),
            uv: [f32::from_bits(u), f32::from_bits(v)],
        };
        refs.landmarks.push((key, point));
    }
    let line_count = content.u32()?;
    for _ in 0..line_count {
        let key = decode_key(content, "reference line key", RefLineKey::from_code)?;
        refs.lines.push((key, decode_path(content)?));
    }
    Ok(refs)
}

/// Writes the `REFS` chunk.
fn encode_refs(refs: &BodyRefs, out: &mut Writer) {
    out.count(refs.landmarks.len());
    for (key, point) in &refs.landmarks {
        out.u32(key.code());
        out.u32(point.face.0);
        out.f32(point.uv[0]);
        out.f32(point.uv[1]);
    }
    out.count(refs.lines.len());
    for (key, path) in &refs.lines {
        out.u32(key.code());
        encode_path(path, out);
    }
}

/// Reads one measurement of the `MEAS` chunk.
fn decode_measure(content: &mut Reader<'_>) -> Result<MeasureDef, AssetError> {
    let line =
        |content: &mut Reader<'_>| decode_key(content, "reference line key", RefLineKey::from_code);
    Ok(match content.u32()? {
        MEASURE_HEIGHT => MeasureDef::Height,
        MEASURE_HULL_GIRTH => MeasureDef::HullGirth {
            line: line(content)?,
        },
        MEASURE_PATH_LENGTH => MeasureDef::PathLength {
            path: decode_path(content)?,
        },
        MEASURE_POLYLINE => {
            let count = content.u32()?;
            let keys = content.items(count, WORD)?;
            let points = words(keys)
                .map(|code| {
                    LandmarkKey::from_code(code).ok_or(AssetError::UnknownCode {
                        what: "landmark key",
                        code,
                    })
                })
                .collect::<Result<_, _>>()?;
            MeasureDef::Polyline { points }
        }
        MEASURE_DROP => MeasureDef::Drop {
            from: line(content)?,
            to: decode_key(content, "landmark key", LandmarkKey::from_code)?,
        },
        code => {
            return Err(AssetError::UnknownCode {
                what: "kind of measurement",
                code,
            });
        }
    })
}

/// Reads the `MEAS` chunk.
fn decode_measures(content: &mut Reader<'_>) -> Result<MeasureDefs, AssetError> {
    let mut measures = MeasureDefs::default();
    for def in &mut measures.defs {
        *def = decode_measure(content)?;
    }
    Ok(measures)
}

/// Writes the `MEAS` chunk.
fn encode_measures(measures: &MeasureDefs, out: &mut Writer) {
    // The array has one definition per key: nothing to count.
    const _: () = assert!(MeasureKey::COUNT == 8);
    for def in &measures.defs {
        match def {
            MeasureDef::Height => out.u32(MEASURE_HEIGHT),
            MeasureDef::HullGirth { line } => {
                out.u32(MEASURE_HULL_GIRTH);
                out.u32(line.code());
            }
            MeasureDef::PathLength { path } => {
                out.u32(MEASURE_PATH_LENGTH);
                encode_path(path, out);
            }
            MeasureDef::Polyline { points } => {
                out.u32(MEASURE_POLYLINE);
                out.count(points.len());
                for key in points {
                    out.u32(key.code());
                }
            }
            MeasureDef::Drop { from, to } => {
                out.u32(MEASURE_DROP);
                out.u32(from.code());
                out.u32(to.code());
            }
        }
    }
}

/// Reads one target of the `TARG` chunk; `index` is its position, for errors.
fn decode_target(
    content: &mut Reader<'_>,
    index: usize,
    vertex_count: u32,
) -> Result<MorphTarget, AssetError> {
    let code = content.u32()?;
    let key = TargetKey::from_code(code).ok_or(AssetError::UnknownTargetKey { code })?;
    let run_count = content.u32()?;
    let entry_count = content.u32()?;
    let runs = content.items(run_count, 2 * WORD)?;
    let deltas = content.items(entry_count, 3 * WORD)?;

    // The deltas are there, so `entry_count` is bounded by the input; the
    // runs may still promise more vertices than that, hence the check inside.
    let mut indices = Vec::with_capacity(deltas.len() / (3 * WORD));
    // One past the last vertex of the run before.
    let mut end = 0_u32;
    for (run, pair) in runs.as_chunks::<{ 2 * WORD }>().0.iter().enumerate() {
        let mut pair = words(pair);
        let (Some(first), Some(len)) = (pair.next(), pair.next()) else {
            break;
        };
        let bad = AssetError::TargetRun { index, run };
        let after_gap = run == 0 || first > end;
        let Some(run_end) = first.checked_add(len).filter(|&e| e <= vertex_count) else {
            return Err(bad);
        };
        if !after_gap || len == 0 || len > entry_count - indices_len(&indices) {
            return Err(bad);
        }
        indices.extend(first..run_end);
        end = run_end;
    }
    if indices_len(&indices) != entry_count {
        return Err(AssetError::Count {
            what: "morph target deltas",
            found: deltas.len() / (3 * WORD),
            expected: indices.len(),
        });
    }
    Ok(MorphTarget {
        key,
        indices,
        deltas: triples(deltas).collect(),
    })
}

/// Length of a list that is known to hold at most `u32::MAX` entries.
fn indices_len(indices: &[u32]) -> u32 {
    u32::try_from(indices.len()).unwrap_or(u32::MAX)
}

/// Writes one target of the `TARG` chunk.
fn encode_target(target: &MorphTarget, out: &mut Writer) {
    // Maximal runs of consecutive indices, as (first, length).
    let mut runs: Vec<(u32, u32)> = Vec::new();
    for &vertex in &target.indices {
        match runs.last_mut() {
            Some((first, len)) if first.checked_add(*len) == Some(vertex) => *len += 1,
            _ => runs.push((vertex, 1)),
        }
    }
    out.u32(target.key.code());
    out.count(runs.len());
    out.count(target.deltas.len());
    for (first, len) in runs {
        out.u32(first);
        out.u32(len);
    }
    for delta in &target.deltas {
        for &value in delta {
            out.f32(value);
        }
    }
}

impl BodyAsset {
    /// Reads an asset from the bytes of a `.moubody` file and validates it:
    /// the result obeys every rule of [`BodyAsset::validate`], and its
    /// topology is an oriented manifold.
    ///
    /// Pure and deterministic, with no I/O: it runs the same natively and in
    /// the browser, on bytes embedded with `include_bytes!`. Never panics.
    /// Memory use is bounded by the length of `bytes`.
    ///
    /// # Errors
    /// What is wrong with the bytes, with the offset where the layout breaks.
    pub fn decode(bytes: &[u8]) -> Result<Self, AssetError> {
        let _span = tracing::debug_span!("body_asset_decode").entered();
        let mut file = Reader::new(bytes);
        if file.array()? != MAGIC {
            return Err(AssetError::BadMagic);
        }
        let format_version = file.u32()?;
        if format_version != FORMAT_VERSION {
            return Err(AssetError::UnsupportedVersion {
                found: format_version,
                supported: FORMAT_VERSION,
            });
        }
        let body_id = file.u32()?;
        let topology_hash = file.u64()?;

        // Locate everything first: the vertex and face counts are trusted
        // only once the arrays they size are known to be in the input.
        let mut topo = file.chunk(TOPO)?;
        let vertex_count = topo.u32()?;
        let face_count = topo.u32()?;
        let indices = topo.items(face_count, 3 * WORD)?;
        topo.finish(TOPO)?;

        let mut neut = file.chunk(NEUT)?;
        let positions = neut.items(vertex_count, 3 * WORD)?;
        neut.finish(NEUT)?;

        let mut quad = file.chunk(QUAD)?;
        let quads = quad.items(face_count, WORD)?;
        quad.finish(QUAD)?;

        let mut targ = file.chunk(TARG)?;
        let target_count = targ.u32()?;
        let mut targets = Vec::new();
        for index in 0..target_count {
            // u32 to usize: lossless on every supported target.
            targets.push(decode_target(&mut targ, index as usize, vertex_count)?);
        }
        targ.finish(TARG)?;

        let mut refs_chunk = file.chunk(REFS)?;
        let refs = decode_refs(&mut refs_chunk)?;
        refs_chunk.finish(REFS)?;

        let mut meas_chunk = file.chunk(MEAS)?;
        let measures = decode_measures(&mut meas_chunk)?;
        meas_chunk.finish(MEAS)?;

        let mut zone_chunk = file.chunk(ZONE)?;
        let zone_bytes = zone_chunk.items(face_count, 1)?;
        zone_chunk.finish(ZONE)?;

        if file.remaining() != 0 {
            return Err(AssetError::TrailingBytes(file.remaining()));
        }

        let mut corners = words(indices);
        let triangles: Vec<[u32; 3]> =
            std::iter::from_fn(|| Some([corners.next()?, corners.next()?, corners.next()?]))
                .collect();
        let zones = (0_u32..)
            .zip(zone_bytes)
            .map(|(face, &bits)| FaceZone::from_bits(bits).ok_or(AssetError::FaceZone { face }))
            .collect::<Result<Vec<_>, _>>()?;
        let asset = Self {
            meta: BodyMeta {
                format_version,
                body_id,
                topology_hash,
            },
            topology: Topology::from_triangles(vertex_count, &triangles)?,
            neutral: triples(positions).map(Vec3A::from_array).collect(),
            quad_of_face: words(quads).collect(),
            targets,
            refs,
            measures,
            zones,
        };
        asset.validate()?;
        Ok(asset)
    }

    /// Writes the asset as the bytes of a `.moubody` file.
    ///
    /// Deterministic: equal assets give equal bytes. For an asset that passes
    /// [`BodyAsset::validate`], [`BodyAsset::decode`] of the result gives the
    /// asset back; an invalid one is written all the same and does not decode.
    pub fn encode(&self) -> Vec<u8> {
        let mut out = Writer { bytes: Vec::new() };
        out.bytes.extend_from_slice(&MAGIC);
        out.u32(self.meta.format_version);
        out.u32(self.meta.body_id);
        out.bytes
            .extend_from_slice(&self.meta.topology_hash.to_le_bytes());
        out.chunk(TOPO, |out| {
            out.u32(self.topology.vertex_count());
            out.u32(self.topology.face_count());
            for &vertex in self.topology.indices() {
                out.u32(vertex);
            }
        });
        out.chunk(NEUT, |out| {
            for position in &self.neutral {
                for value in position.to_array() {
                    out.f32(value);
                }
            }
        });
        out.chunk(QUAD, |out| {
            for &quad in &self.quad_of_face {
                out.u32(quad);
            }
        });
        out.chunk(TARG, |out| {
            out.count(self.targets.len());
            for target in &self.targets {
                encode_target(target, out);
            }
        });
        out.chunk(REFS, |out| encode_refs(&self.refs, out));
        out.chunk(MEAS, |out| encode_measures(&self.measures, out));
        out.chunk(ZONE, |out| {
            out.bytes.extend(self.zones.iter().map(|zone| zone.bits()));
        });
        out.bytes
    }
}
