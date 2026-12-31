//! Cloth pass: the simulated garment, opaque and two-sided, drawn by `cloth.wgsl` in the
//! `main` pass after the body and before the pieces (M4-T08, D66).
//!
//! # Buffer layouts (fixed here; `mou-sim` writes them, the renderer only reads)
//!
//! All but `trim`, `closing` and `around` are of the simulation, which knows nothing of these: whoever
//! builds the garment fills them ([`ClothTrimBuffer`]) when it uploads the garment.
//!
//! The renderer never creates nor copies these buffers: it keeps the handles given to
//! [`Renderer::set_cloth`](crate::Renderer::set_cloth) and binds them as vertex and index
//! buffers. One vertex stream for the whole garment, all pieces together; world space, mm.
//!
//! | Buffer | Stride | Content per element | Read as | Usages, at least |
//! | --- | --- | --- | --- | --- |
//! | `positions` | 16 | `x, y, z: f32`, inverse mass `f32` (not read) | `Float32x3` at 0 | [`CLOTH_POSITION_USAGES`] |
//! | `normals` | 16 | `x, y, z: f32` towards the face side, `f32` free (not read) | `Float32x3` at 0 | [`CLOTH_NORMAL_USAGES`] |
//! | `rest` | 16 | [`ClothRest`]: rest `u, v: f32` (mm on the flat piece), piece `u32`, `u32` free | `Float32x2` at 0, `Uint32` at 8 | [`CLOTH_REST_USAGES`] |
//! | `trim` | 32 | [`ClothTrim`]: closeness to seams and edges `4 × f32`, place along them `4 × f32` | `Float32x4` at 0 and at 16 | [`CLOTH_TRIM_USAGES`] |
//! | `zips` | 16 | only with a zip: `ClothZipVertex`, see `zip.rs` | `Float32x4` at 0 | `VERTEX` |
//! | `around` | 32 | [`ClothAround`]: the neighbours on the lattice | storage only | `STORAGE` |
//! | `indices` | 4 | `u32`, three per triangle | `Uint32` index | [`CLOTH_INDEX_USAGES`] |
//! | `closing` | 4 | `u32`, three per triangle: the gap the solver leaves between the two sides of a seam | `Uint32` index | [`CLOTH_CLOSING_USAGES`] |
//!
//! WGSL storage view of the same bytes: `array<vec4<f32>>` for positions and normals,
//! `array<ClothRest>` with `struct ClothRest { uv: vec2<f32>, piece: u32, pad: u32 }`,
//! `array<u32>` for indices.
//!
//! **Faces.** A triangle is counter-clockwise seen from the face side of the fabric (the
//! "dritto", the outside of the garment) and its normal points to that side. The renderer
//! tells the sides apart by the winding (`front_facing`), not by the normal: the face side
//! gets [`ClothStyle::face`], the back side [`ClothStyle::back`], each lit from its own
//! side. Mirrored copies are separate vertices in the simulation (D62), so the cloth is
//! never redrawn by the renderer's mirror.
//!
//! **Rounder than its triangles** (D204). With `around` the garment is drawn by
//! `cloth_smooth.wgsl`, which reads all of these as storage: a spline on the nodes of the
//! lattice, each triangle nine small ones on it ([`SMOOTH_PATCH`]). Without, the triangles are
//! drawn as they are. Those of `closing` go the same way as the others: a side
//! they share with a piece has the same points to the bit, or a seam would open.
//!
//! **Off the skin** (D210). With [`ClothBuffers::skin`] too, what the triangles cut under the
//! skin between two nodes is drawn [`CLOTH_LIFT_MM`] off it. The simulation knows nothing of it.
//!
//! Buffers may be larger than needed (capacity only grows, D66): only `index_count`
//! indices are drawn, and the vertex buffers are bound whole.

use crate::band::{BandPass, BandStyle, ClothBands, ClothSkin, skin_layout};
use crate::body::POSITION_STRIDE;
use crate::buttons::{ButtonPass, ClothButtons};
use crate::collar::{ClothCollars, CollarPass};
use crate::scene_targets::DEPTH_FORMAT;
use crate::zip::{CLOTH_ZIP_STRIDE, ClothZips, ZipPass, ZipStyle};

/// Bytes per vertex in the cloth normal buffer: `xyz` plus one free `f32`.
pub const CLOTH_NORMAL_STRIDE: u64 = 16;
/// Bytes per vertex in the cloth rest buffer: one [`ClothRest`].
pub const CLOTH_REST_STRIDE: u64 = 16;

/// Bytes per vertex in the cloth trim buffer: one [`ClothTrim`].
pub const CLOTH_TRIM_STRIDE: u64 = 32;
/// Usages of the cloth trim buffer: drawn, read for what lies on the garment (`buttons.rs`),
/// written once per garment.
pub const CLOTH_TRIM_USAGES: wgpu::BufferUsages = wgpu::BufferUsages::VERTEX
    .union(wgpu::BufferUsages::STORAGE)
    .union(wgpu::BufferUsages::COPY_DST);
/// Usages of the indices that close the seams: drawn, read as the other triangles are
/// (`cloth_smooth.wgsl`), written once per garment.
pub const CLOTH_CLOSING_USAGES: wgpu::BufferUsages = wgpu::BufferUsages::INDEX
    .union(wgpu::BufferUsages::STORAGE)
    .union(wgpu::BufferUsages::COPY_DST);
/// Per vertex, its neighbours on the lattice the piece was cut in: one step more and one less
/// along the weft, the same along the warp, then the four across. Without all eight the first
/// is [`CLOTH_AROUND_NONE`] and the second says whether the vertex is on the border of its piece
/// (1) or not (0).
pub type ClothAround = [u32; 8];
/// The first of a [`ClothAround`] that is not on the lattice. Must stay `AROUND_NONE` of
/// `cloth_smooth.wgsl` (checked by `tests/shaders.rs`).
pub const CLOTH_AROUND_NONE: u32 = u32::MAX;
/// The nearest to the skin a point of the garment is drawn, mm (D210). Must stay `LIFT_MM` of
/// `cloth_smooth.wgsl` (checked by `tests/shaders.rs`).
pub const CLOTH_LIFT_MM: f32 = 1.5;
/// The same at a free edge, and how far from the edge it takes to be the other, mm:
/// `LIFT_EDGE_MM` and `LIFT_EDGE_WIDTH_MM`.
pub const CLOTH_LIFT_EDGE_MM: f32 = 1.0;
pub const CLOTH_LIFT_EDGE_WIDTH_MM: f32 = 15.0;
/// The nine triangles each triangle of the garment is drawn as, counter-clockwise like it, on the
/// ten points `smooth_point` in `cloth_smooth.wgsl` gives: the corners 0, 1, 2; two on the side
/// 0-1 (3, 4), on 1-2 (5, 6), on 2-0 (7, 8); the middle (9). Of the 15 mm of the lattice this
/// makes 5: two points on a side are the least that leave no chord to see (a circle of 50 mm of
/// radius: 0.06 mm off instead of 0.56).
pub const SMOOTH_PATCH: [u16; 27] = [
    0, 3, 8, 3, 9, 8, 3, 4, 9, 4, 5, 9, 4, 1, 5, 8, 9, 7, 9, 6, 7, 9, 5, 6, 7, 6, 2,
];

/// How many indices [`SMOOTH_PATCH`] has.
const SMOOTH_PATCH_COUNT: u32 = 27;
const _: () = assert!(SMOOTH_PATCH.len() == SMOOTH_PATCH_COUNT as usize);

/// How far from a seam or an edge a [`ClothTrim`] tells of it, mm. Must stay `TRIM_REACH` of
/// `cloth.wgsl` (checked by `tests/shaders.rs`).
pub const CLOTH_TRIM_REACH_MM: f32 = 64.0;

/// Usages the cloth position buffer must have: drawn, written by the solver, and by the
/// queue for the initial pose (D71).
pub const CLOTH_POSITION_USAGES: wgpu::BufferUsages = wgpu::BufferUsages::VERTEX
    .union(wgpu::BufferUsages::STORAGE)
    .union(wgpu::BufferUsages::COPY_DST);
/// Usages of the cloth normal buffer: drawn and written in compute (T10). `COPY_DST` lets
/// tests and the first pose fill it from the CPU.
pub const CLOTH_NORMAL_USAGES: wgpu::BufferUsages = wgpu::BufferUsages::VERTEX
    .union(wgpu::BufferUsages::STORAGE)
    .union(wgpu::BufferUsages::COPY_DST);
/// Usages of the cloth rest buffer: drawn (uv and piece for the shading of T25, T26) and
/// read by the solver.
pub const CLOTH_REST_USAGES: wgpu::BufferUsages = wgpu::BufferUsages::VERTEX
    .union(wgpu::BufferUsages::STORAGE)
    .union(wgpu::BufferUsages::COPY_DST);
/// Usages of the cloth index buffer: drawn and read by the solver and the normals pass.
pub const CLOTH_INDEX_USAGES: wgpu::BufferUsages = wgpu::BufferUsages::INDEX
    .union(wgpu::BufferUsages::STORAGE)
    .union(wgpu::BufferUsages::COPY_DST);

/// One element of the cloth rest buffer, 16 bytes.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct ClothRest {
    /// Rest position on the flat piece, mm.
    pub uv: [f32; 2],
    /// Index of the piece in the garment.
    pub piece: u32,
    /// Not read here. The simulation keeps there the twin of the vertex plus one, 0 for none
    /// (`mou_sim::pack::RestVertex::twin`).
    pub pad: u32,
}

const _: () = assert!(size_of::<ClothRest>() as u64 == CLOTH_REST_STRIDE);

/// One element of the cloth trim buffer, 32 bytes: where the seams and the finished edges are.
/// The channels are two for the seams (so that a triangle in the corner of two of them speaks
/// of each), the hems, the other free edges. Zeros: nothing near.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct ClothTrim {
    /// Per channel, [`CLOTH_TRIM_REACH_MM`] less the distance on the flat piece, mm.
    pub close: [f32; 4],
    /// Per channel, how far along the border the nearest point is, mm: the stitches.
    /// Not above 0 along a seam: a dart, which has no row of stitches beside it. Below 0 in
    /// the channel of the hems: an edge that is not one.
    pub along: [f32; 4],
}

const _: () = assert!(size_of::<ClothTrim>() as u64 == CLOTH_TRIM_STRIDE);

/// The buffers of the garment that are not of the simulation: one [`ClothTrim`] and one
/// [`ClothAround`] per vertex, and the triangles that close its seams. Their capacity only grows.
#[derive(Debug, Default)]
pub struct ClothTrimBuffer {
    trim: Option<wgpu::Buffer>,
    around: Option<wgpu::Buffer>,
    closing: Option<wgpu::Buffer>,
    closing_count: u32,
}

impl ClothTrimBuffer {
    /// Writes `trim`, one element per vertex (the fields of [`ClothTrim`]), `around`, the same
    /// ([`ClothAround`]), and `closing`, three vertices per triangle: outside the frame, when the garment changes. Whether the
    /// renderer must be given the garment again: a buffer is new, or the count is another.
    ///
    /// # Panics
    ///
    /// If the count of `closing` does not fit in `u32`.
    pub fn write(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        trim: &[[[f32; 4]; 2]],
        around: &[ClothAround],
        closing: &[u32],
    ) -> bool {
        let count = u32::try_from(closing.len()).expect("index count fits in u32");
        let recounted = count != self.closing_count;
        self.closing_count = count;
        let trim = fill(
            &mut self.trim,
            "mou.cloth.trim",
            CLOTH_TRIM_USAGES,
            (device, queue),
            bytemuck::cast_slice(trim),
        );
        let around = fill(
            &mut self.around,
            "mou.cloth.around",
            wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            (device, queue),
            bytemuck::cast_slice(around),
        );
        let closing = fill(
            &mut self.closing,
            "mou.cloth.closing",
            CLOTH_CLOSING_USAGES,
            (device, queue),
            bytemuck::cast_slice(closing),
        );
        trim || around || closing || recounted
    }

    /// The trim and the closing indices; `None` before the first garment.
    pub fn buffers(&self) -> Option<(&wgpu::Buffer, &wgpu::Buffer)> {
        self.trim.as_ref().zip(self.closing.as_ref())
    }

    pub fn closing_count(&self) -> u32 {
        self.closing_count
    }

    /// The neighbours on the lattice, for [`ClothBuffers::around`]; `None` before the first
    /// garment.
    pub fn around(&self) -> Option<&wgpu::Buffer> {
        self.around.as_ref()
    }
}

/// Writes `bytes` into `slot`, in a new buffer if they do not fit in the one there is; whether
/// it is new.
fn fill(
    slot: &mut Option<wgpu::Buffer>,
    label: &'static str,
    usage: wgpu::BufferUsages,
    (device, queue): (&wgpu::Device, &wgpu::Queue),
    bytes: &[u8],
) -> bool {
    let size = bytes.len() as u64;
    let grows = slot.as_ref().is_none_or(|b| b.size() < size);
    if grows {
        *slot = Some(device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            // A zero-sized buffer cannot be bound: keep at least one element.
            size: size.max(CLOTH_TRIM_STRIDE),
            usage,
            mapped_at_creation: false,
        }));
    }
    if let Some(buffer) = slot.as_ref().filter(|_| size > 0) {
        queue.write_buffer(buffer, 0, bytes);
    }
    grows
}

/// GPU buffers of the garment, owned by the simulation and drawn by the renderer.
///
/// Layouts in the [module documentation](self). Cloning clones the handles, not the data.
#[derive(Clone, Debug)]
pub struct ClothBuffers {
    pub positions: wgpu::Buffer,
    pub normals: wgpu::Buffer,
    pub rest: wgpu::Buffer,
    pub trim: wgpu::Buffer,
    pub indices: wgpu::Buffer,
    pub index_count: u32,
    /// Triangles between the two sides of the seams, drawn after the others.
    pub closing: wgpu::Buffer,
    pub closing_count: u32,
    /// One [`ClothAround`] per vertex: the garment is drawn rounder than its triangles (D204).
    /// `None`: the triangles as they are.
    pub around: Option<wgpu::Buffer>,
    /// The field of the skin the garment collides with: with `around`, no point of the garment
    /// is drawn nearer to the skin than [`CLOTH_LIFT_MM`] (D210). `None`: where it is.
    pub skin: Option<ClothSkin>,
    /// The zips, if the garment has one (M8-T12).
    pub zips: Option<ClothZips>,
    /// The waistbands, if the garment has one (M8-T17).
    pub bands: Option<ClothBands>,
    /// The buttoned centres, if the garment has one (M8).
    pub buttons: Option<ClothButtons>,
    /// The shirt collar, if it has one (M10).
    pub collars: Option<ClothCollars>,
}

impl ClothBuffers {
    /// Zero-filled buffers with the usages above for up to `vertex_capacity` vertices and
    /// `index_capacity` indices, with `index_count` 0.
    pub fn create(device: &wgpu::Device, vertex_capacity: u32, index_capacity: u32) -> Self {
        let buffer = |label, size, usage| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                // A zero-sized buffer cannot be bound: keep at least one element.
                size: u64::max(size, 16),
                usage,
                mapped_at_creation: false,
            })
        };
        let vertices = u64::from(vertex_capacity);
        Self {
            positions: buffer(
                "mou.cloth.positions",
                vertices * POSITION_STRIDE,
                CLOTH_POSITION_USAGES,
            ),
            normals: buffer(
                "mou.cloth.normals",
                vertices * CLOTH_NORMAL_STRIDE,
                CLOTH_NORMAL_USAGES,
            ),
            rest: buffer(
                "mou.cloth.rest",
                vertices * CLOTH_REST_STRIDE,
                CLOTH_REST_USAGES,
            ),
            trim: buffer(
                "mou.cloth.trim",
                vertices * CLOTH_TRIM_STRIDE,
                CLOTH_TRIM_USAGES,
            ),
            indices: buffer(
                "mou.cloth.indices",
                u64::from(index_capacity) * 4,
                CLOTH_INDEX_USAGES,
            ),
            index_count: 0,
            closing: buffer("mou.cloth.closing", 0, CLOTH_CLOSING_USAGES),
            closing_count: 0,
            around: None,
            skin: None,
            zips: None,
            bands: None,
            buttons: None,
            collars: None,
        }
    }

    /// Exactly sized buffers holding the given vertices and indices (tests, first pose), with
    /// no seam and no edge (`trim` zero).
    ///
    /// # Panics
    ///
    /// If `normals` or `rest` differ in length from `positions`, or a count does not fit in
    /// `u32`.
    pub fn upload(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        positions: &[[f32; 4]],
        normals: &[[f32; 4]],
        rest: &[ClothRest],
        indices: &[u32],
    ) -> Self {
        assert_eq!(positions.len(), normals.len(), "one normal per position");
        assert_eq!(positions.len(), rest.len(), "one rest element per position");
        let vertices = u32::try_from(positions.len()).expect("vertex count fits in u32");
        let index_count = u32::try_from(indices.len()).expect("index count fits in u32");
        let mut cloth = Self::create(device, vertices, index_count);
        queue.write_buffer(&cloth.positions, 0, bytemuck::cast_slice(positions));
        queue.write_buffer(&cloth.normals, 0, bytemuck::cast_slice(normals));
        queue.write_buffer(&cloth.rest, 0, bytemuck::cast_slice(rest));
        queue.write_buffer(&cloth.indices, 0, bytemuck::cast_slice(indices));
        cloth.index_count = index_count;
        cloth
    }

    /// # Panics
    ///
    /// If a buffer lacks its draw usage, `index_count` is not a multiple of 3 or `indices`
    /// is too small for it.
    fn validate(&self) {
        for (buffer, name) in [
            (&self.positions, "positions"),
            (&self.normals, "normals"),
            (&self.rest, "rest"),
            (&self.trim, "trim"),
        ] {
            assert!(
                buffer.usage().contains(wgpu::BufferUsages::VERTEX),
                "cloth {name} must have VERTEX usage"
            );
        }
        assert!(
            self.indices.usage().contains(wgpu::BufferUsages::INDEX)
                && self.closing.usage().contains(wgpu::BufferUsages::INDEX),
            "cloth indices must have INDEX usage"
        );
        assert!(
            self.closing_count.is_multiple_of(3)
                && u64::from(self.closing_count) * 4 <= self.closing.size(),
            "cloth closing count {} is not whole triangles of its buffer",
            self.closing_count
        );
        assert!(
            self.index_count.is_multiple_of(3),
            "cloth index count {} is not whole triangles",
            self.index_count
        );
        assert!(
            u64::from(self.index_count) * 4 <= self.indices.size(),
            "cloth index buffer too small for {} indices",
            self.index_count
        );
    }
}

/// Face colour of [`ClothStyle::default`], linear RGB: unbleached calico, the fabric of the
/// fitting (D72 "Tela").
pub const DEFAULT_CLOTH_FACE_LINEAR: [f32; 4] = [0.78, 0.70, 0.55, 1.0];
/// Back colour of [`ClothStyle::default`]: the same calico, a little darker.
pub const DEFAULT_CLOTH_BACK_LINEAR: [f32; 4] = [0.66, 0.59, 0.46, 1.0];

/// How the yarns of a fabric cross: the pattern `cloth.wgsl` draws, along the threads of the
/// flat piece (the rest uv: weft, warp). It fades into its mean as it gets finer than a pixel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum Weave {
    /// One over, one under (calico).
    Plain = 0,
    /// Fine, steep diagonal ribs, the other yarn showing in dots between them (denim).
    Twill = 1,
    /// Long floats, no pattern but the fine lines of the warp (silk satin).
    Satin = 2,
    /// Columns of stitches (jersey).
    Knit = 3,
    /// Diagonal ribs that turn at every stripe (wool cloth).
    Herringbone = 4,
}

/// How the seams and the finished edges of a fabric look ([`ClothTrim`] says where they are).
/// Lengths in mm on the flat piece; everything fades with the size of a pixel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TrimStyle {
    /// Half width of the groove where two pieces meet.
    pub seam_mm: f32,
    /// How steep the cloth turns into the groove, 0 for flat, 1 for 45 degrees.
    pub seam_depth: f32,
    /// How dark the bottom of the groove is, 0 to 1.
    pub seam_shade: f32,
    /// How far from a seam, but not from a dart, the row of stitches that holds it down is; 0
    /// for none.
    pub seam_stitch_mm: f32,
    /// How deep a hem is turned up: its row of stitches is there.
    pub hem_mm: f32,
    /// The same for a neckline, an armhole, a waist.
    pub edge_mm: f32,
    /// How round the folded edge is and how much the doubled cloth stands out, 0 to 1.
    pub fold: f32,
    /// Length of a stitch.
    pub stitch_mm: f32,
    /// Width of the thread.
    pub thread_mm: f32,
    /// Colour of the thread (linear RGB) and how much of it is seen (a).
    pub thread: [f32; 4],
    /// How much the stitches gather the cloth beside them, 0 to 1.
    pub pucker: f32,
}

impl TrimStyle {
    /// Calico: a plain machine stitch in a thread of its colour.
    pub const TELA: Self = Self {
        seam_mm: 0.9,
        seam_depth: 0.7,
        seam_shade: 0.45,
        seam_stitch_mm: 0.0,
        hem_mm: 20.0,
        edge_mm: 6.0,
        fold: 0.45,
        stitch_mm: 2.8,
        thread_mm: 0.55,
        thread: [0.88, 0.82, 0.68, 0.85],
        pucker: 0.3,
    };
}

/// How the cloth is shaded: the `Cloth` uniform of `cloth.wgsl`, written only when it
/// changes ([`Renderer::set_cloth_style`](crate::Renderer::set_cloth_style)).
///
/// Both sides take the light of the scene as a fabric does: diffuse, a sheen (Charlie: the
/// fibres lit at grazing angles), a gloss (GGX on a dielectric, F0 0.04: the highlight of a
/// smooth weave, drawn out across the warp by `anisotropy`), and the fuzz of a hairy surface at
/// its silhouette. The back side ("rovescio") is dimmed a little and has no gloss: the inside of
/// the garment, still the same cloth. Every value is per fabric.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClothStyle {
    /// Face side ("dritto"), linear RGB; alpha ignored (the cloth is opaque).
    pub face: [f32; 4],
    /// Back side ("rovescio"), linear RGB; alpha ignored.
    pub back: [f32; 4],
    /// Strength of the sheen, 0 for none, 1 for a velvet; tinted by the face colour.
    pub sheen: f32,
    /// Roughness of the sheen, in `(0, 1]`: low gathers it at the silhouette.
    pub sheen_roughness: f32,
    /// Strength of the gloss, 0 for none, 1 for a satin.
    pub gloss: f32,
    /// Roughness of the gloss, in `(0, 1]`: low is a small, bright highlight.
    pub roughness: f32,
    /// How much the gloss is drawn out across the warp, 0 for round, below 1.
    pub anisotropy: f32,
    /// Hairs that catch the light at the silhouette and soften the edge of the shade, 0 to 1.
    pub fuzz: f32,
    pub weave: Weave,
    /// Width of the repeat of the weave, mm on the flat piece.
    pub thread_mm: f32,
    /// How dark the hollows between the yarns are, 0 to 1.
    pub relief: f32,
    /// Unevenness of the yarns, some millimetres to some centimetres wide, 0 to 1: what is
    /// left of the cloth from afar.
    pub mottle: f32,
    /// How much the dye is worn off the ridges beside the seams and off the folded edges, down
    /// to the other yarn, 0 to 1.
    pub wear: f32,
    /// The other yarn that shows between the first, linear RGB, and how much of it (a).
    pub yarn: [f32; 4],
    pub trim: TrimStyle,
    pub zip: ZipStyle,
    pub band: BandStyle,
}

impl ClothStyle {
    /// Unbleached calico (D72 "Tela"): matte, a faint sheen, a broad, weak highlight.
    pub const TELA: Self = Self {
        face: DEFAULT_CLOTH_FACE_LINEAR,
        back: DEFAULT_CLOTH_BACK_LINEAR,
        sheen: 0.35,
        sheen_roughness: 0.6,
        gloss: 0.25,
        roughness: 0.7,
        anisotropy: 0.0,
        fuzz: 0.1,
        weave: Weave::Plain,
        thread_mm: 1.6,
        relief: 0.35,
        mottle: 0.12,
        wear: 0.0,
        yarn: [0.55, 0.45, 0.30, 0.2],
        trim: TrimStyle::TELA,
        zip: ZipStyle::TELA,
        band: BandStyle::TELA,
    };
}

impl Default for ClothStyle {
    fn default() -> Self {
        Self::TELA
    }
}

/// A piece of the garment shown apart: its vertices (the `piece` of [`ClothRest`]) take
/// `color` (linear RGB) by `weight` (0: the fabric, 1: the colour), on both sides.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClothMark {
    pub piece: u32,
    pub color: [f32; 3],
    pub weight: f32,
}

/// The pieces of the garment shown apart (M4-b M4): with the garment drawn the pieces are
/// hidden under it, and the selected one and the one under the pointer are tinted in it.
/// Written with the style, only when they change
/// ([`Renderer::set_cloth_marks`](crate::Renderer::set_cloth_marks)); none at creation.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ClothMarks {
    pub selected: Option<ClothMark>,
    pub hovered: Option<ClothMark>,
}

/// The `piece` of a mark that is not there: no vertex has it.
const NO_PIECE: u32 = u32::MAX;

/// The `Cloth` uniform of `cloth.wgsl`, 256 bytes.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
struct ClothUniform {
    face: [f32; 4],
    back: [f32; 4],
    /// `x` sheen, `y` sheen roughness, `z` gloss, `w` roughness.
    params: [f32; 4],
    /// `x` the selected piece, `y` the piece under the pointer; [`NO_PIECE`] for none; `z`
    /// the [`Weave`].
    pieces: [u32; 4],
    /// The colour (rgb) and weight (a) of each.
    selected: [f32; 4],
    hovered: [f32; 4],
    /// The other yarn (rgb) and its share (a).
    yarn: [f32; 4],
    /// `x` repeat in mm, `y` relief, `z` mottle, `w` wear.
    weave: [f32; 4],
    /// `x` anisotropy, `y` fuzz, `z` width of the thread in mm, `w` pucker.
    finish: [f32; 4],
    /// `x` half width in mm, `y` depth, `z` shade, `w` its row of stitches in mm.
    seam: [f32; 4],
    /// `x` depth of a hem in mm, `y` of another edge, `z` fold, `w` length of a stitch in mm.
    hem: [f32; 4],
    /// The colour of the thread (rgb) and how much it shows (a).
    thread: [f32; 4],
    /// `x` half of what is seen of the teeth in mm, `y` pitch in mm, `z` 1 for metal, `w` its
    /// rows of stitches in mm.
    zip: [f32; 4],
    /// The teeth (rgb) and the size of the slider (a).
    zip_teeth: [f32; 4],
    /// The tape (rgb) and how thick a waistband is, mm (a).
    zip_tape: [f32; 4],
    /// The slider (rgb) and how wide the button of a waistband is, mm (a).
    zip_slider: [f32; 4],
}

const CLOTH_UNIFORM_SIZE: u64 = size_of::<ClothUniform>() as u64;
const _: () = assert!(CLOTH_UNIFORM_SIZE == 256);

/// The smallest roughness the shader is given: below it the lobes are sharper than a
/// fabric and a pixel.
const MIN_ROUGHNESS: f32 = 0.05;
/// The finest repeat of a weave the shader is given, mm.
const MIN_THREAD_MM: f32 = 0.1;
/// The thinnest thread and groove and the shortest stitch the shader is given, mm.
const MIN_TRIM_MM: f32 = 0.05;
/// The most the gloss is drawn out.
const MAX_ANISOTROPY: f32 = 0.95;

impl ClothUniform {
    fn new(style: ClothStyle, marks: ClothMarks) -> Self {
        let rough = |r: f32| {
            if r.is_finite() {
                r.clamp(MIN_ROUGHNESS, 1.0)
            } else {
                1.0
            }
        };
        let amount = |a: f32| if a.is_finite() { a.max(0.0) } else { 0.0 };
        let mark = |m: Option<ClothMark>| match m {
            Some(m) if m.weight.is_finite() && m.weight > 0.0 => {
                let [r, g, b] = m.color;
                (m.piece, [r, g, b, m.weight.min(1.0)])
            }
            _ => (NO_PIECE, [0.0; 4]),
        };
        let (trim, zip) = (style.trim, style.zip);
        let color = |[r, g, b]: [f32; 3], a: f32| [r, g, b, a].map(amount);
        let (selected, selected_color) = mark(marks.selected);
        let (hovered, hovered_color) = mark(marks.hovered);
        Self {
            face: style.face,
            back: style.back,
            params: [
                amount(style.sheen),
                rough(style.sheen_roughness),
                amount(style.gloss),
                rough(style.roughness),
            ],
            pieces: [selected, hovered, style.weave as u32, 0],
            selected: selected_color,
            hovered: hovered_color,
            yarn: style.yarn.map(|c| amount(c).min(1.0)),
            weave: [
                // `max` also turns a NaN into the minimum.
                style.thread_mm.max(MIN_THREAD_MM),
                amount(style.relief).min(1.0),
                amount(style.mottle).min(1.0),
                amount(style.wear).min(1.0),
            ],
            finish: [
                amount(style.anisotropy).min(MAX_ANISOTROPY),
                amount(style.fuzz).min(1.0),
                trim.thread_mm.max(MIN_TRIM_MM),
                amount(trim.pucker).min(1.0),
            ],
            seam: [
                trim.seam_mm.max(MIN_TRIM_MM),
                amount(trim.seam_depth),
                amount(trim.seam_shade).min(1.0),
                amount(trim.seam_stitch_mm),
            ],
            hem: [
                amount(trim.hem_mm),
                amount(trim.edge_mm),
                amount(trim.fold),
                trim.stitch_mm.max(MIN_TRIM_MM),
            ],
            thread: trim.thread.map(|c| amount(c).min(1.0)),
            zip: [
                amount(zip.half_mm),
                zip.pitch_mm.max(MIN_THREAD_MM),
                amount(zip.metal).min(1.0),
                amount(zip.stitch_mm),
            ],
            zip_teeth: color(zip.teeth, zip.slider_size),
            zip_tape: color(zip.tape, style.band.thick_mm),
            zip_slider: color(zip.slider, style.band.button_mm),
        }
    }
}

/// The module of the pass: the cloth, and the garment drawn rounder than its triangles.
const SOURCE: &str = concat!(
    include_str!("shaders/cloth.wgsl"),
    "\n",
    include_str!("shaders/skin.wgsl"),
    "\n",
    include_str!("shaders/cloth_smooth.wgsl")
);

/// Bytes per element of the storage buffers of group 2 of `cloth_smooth.wgsl`, by binding:
/// positions, normals, rest, trim, indices, neighbours; and the zips, only with one.
pub(crate) const SMOOTH_ELEMENTS: [u64; 7] = [
    POSITION_STRIDE,
    CLOTH_NORMAL_STRIDE,
    CLOTH_REST_STRIDE,
    CLOTH_TRIM_STRIDE,
    4,
    size_of::<ClothAround>() as u64,
    CLOTH_ZIP_STRIDE,
];

/// The layout of group 2 of `vs_smooth` (the first six bindings) or of `vs_smooth_zip` (all),
/// with the field of the skin.
fn smooth_layout(device: &wgpu::Device, bindings: usize) -> wgpu::BindGroupLayout {
    let entry = |binding: u32| wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::VERTEX,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Storage { read_only: true },
            has_dynamic_offset: false,
            min_binding_size: wgpu::BufferSize::new(SMOOTH_ELEMENTS[binding as usize]),
        },
        count: None,
    };
    let mut entries = [0, 1, 2, 3, 4, 5, 6].map(entry)[..bindings].to_vec();
    entries.extend(skin_layout());
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("mou.cloth.smooth"),
        entries: &entries,
    })
}

/// The layout of group 1: the uniform.
fn uniform_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("mou.cloth"),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            // The vertices of a zip's solid parts read the size of the slider.
            visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: wgpu::BufferSize::new(CLOTH_UNIFORM_SIZE),
            },
            count: None,
        }],
    })
}

/// [`SMOOTH_PATCH`] on the GPU.
fn patch_buffer(device: &wgpu::Device, queue: &wgpu::Queue) -> wgpu::Buffer {
    // A `write_buffer` is whole words: the 27 indices and one that is not drawn.
    let mut corners = [0_u16; SMOOTH_PATCH.len() + 1];
    corners[..SMOOTH_PATCH.len()].copy_from_slice(&SMOOTH_PATCH);
    let patch = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("mou.cloth.patch"),
        size: size_of_val(&corners) as u64,
        usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    queue.write_buffer(&patch, 0, bytemuck::cast_slice(&corners));
    patch
}

/// The vertex buffers of the pass: positions, normals, rest, trim; and the zips, for the
/// pipeline of the garments that have one.
fn vertex_layouts() -> [Option<wgpu::VertexBufferLayout<'static>>; 5] {
    const {
        [
            Some(wgpu::VertexBufferLayout {
                array_stride: POSITION_STRIDE,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &wgpu::vertex_attr_array![0 => Float32x3],
            }),
            Some(wgpu::VertexBufferLayout {
                array_stride: CLOTH_NORMAL_STRIDE,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &wgpu::vertex_attr_array![1 => Float32x3],
            }),
            Some(wgpu::VertexBufferLayout {
                array_stride: CLOTH_REST_STRIDE,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &wgpu::vertex_attr_array![2 => Float32x2, 3 => Uint32],
            }),
            Some(wgpu::VertexBufferLayout {
                array_stride: CLOTH_TRIM_STRIDE,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &wgpu::vertex_attr_array![4 => Float32x4, 5 => Float32x4],
            }),
            Some(wgpu::VertexBufferLayout {
                array_stride: CLOTH_ZIP_STRIDE,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &wgpu::vertex_attr_array![6 => Float32x4],
            }),
        ]
    }
}

pub(crate) struct ClothPass {
    device: wgpu::Device,
    pipeline: wgpu::RenderPipeline,
    /// The same for a garment with a zip: a vertex buffer more, and the zip in the shader.
    /// The others are not drawn any slower for it.
    zipped: wgpu::RenderPipeline,
    /// The two again for a garment with its neighbours on the lattice: `[plain, with a zip]`,
    /// with the layout of their group 2.
    smooth: [(wgpu::RenderPipeline, wgpu::BindGroupLayout); 2],
    /// [`SMOOTH_PATCH`].
    patch: wgpu::Buffer,
    /// Group 2 of the garment given last, if it is drawn so: with the triangles of the pieces,
    /// and with those that close the seams.
    around: Option<[wgpu::BindGroup; 2]>,
    /// For a garment given without the field of the skin.
    no_skin: ClothSkin,
    solids: ZipPass,
    bands: BandPass,
    buttons: ButtonPass,
    collars: CollarPass,
    uniform: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    style: ClothStyle,
    marks: ClothMarks,
    cloth: Option<ClothBuffers>,
}

impl ClothPass {
    /// `globals` is the layout of group 0 (the `Globals` of D25); the cloth uniform is
    /// group 1.
    pub(crate) fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        globals: &wgpu::BindGroupLayout,
        color_format: wgpu::TextureFormat,
        samples: u32,
    ) -> Self {
        let cloth_layout = uniform_layout(device);
        let layout_of = |bind_group_layouts: &[Option<&wgpu::BindGroupLayout>]| {
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("mou.cloth"),
                bind_group_layouts,
                immediate_size: 0,
            })
        };
        let layout = layout_of(&[Some(globals), Some(&cloth_layout)]);
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("mou.cloth.style"),
            size: CLOTH_UNIFORM_SIZE,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("mou.cloth"),
            layout: &cloth_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform.as_entire_binding(),
            }],
        });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("mou.cloth"),
            source: wgpu::ShaderSource::Wgsl(SOURCE.into()),
        });
        let pipeline = |layout: &wgpu::PipelineLayout, vertex, fragment, buffers: &[_]| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("mou.cloth"),
                layout: Some(layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some(vertex),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    buffers,
                },
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleList,
                    // Counter-clockwise from the face side: `front_facing` is the face side.
                    front_face: wgpu::FrontFace::Ccw,
                    // Both sides are seen (inside of a skirt, a turned-back hem).
                    cull_mode: None,
                    ..Default::default()
                },
                // Opaque: depth-tested and written, like the body it lies on.
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: DEPTH_FORMAT,
                    depth_write_enabled: Some(true),
                    depth_compare: Some(wgpu::CompareFunction::GreaterEqual),
                    stencil: wgpu::StencilState::default(),
                    bias: wgpu::DepthBiasState::default(),
                }),
                multisample: wgpu::MultisampleState {
                    count: samples,
                    ..Default::default()
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(fragment),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: color_format,
                        blend: None,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let layouts = vertex_layouts();
        let smooth = [("vs_smooth", "fs_main", 6), ("vs_smooth_zip", "fs_zip", 7)].map(
            |(vertex, fragment, bindings)| {
                let group = smooth_layout(device, bindings);
                let layout = layout_of(&[Some(globals), Some(&cloth_layout), Some(&group)]);
                (pipeline(&layout, vertex, fragment, &[]), group)
            },
        );
        let pass = Self {
            device: device.clone(),
            pipeline: pipeline(&layout, "vs_main", "fs_main", &layouts[..4]),
            zipped: pipeline(&layout, "vs_zip", "fs_zip", &layouts),
            smooth,
            patch: patch_buffer(device, queue),
            around: None,
            no_skin: ClothSkin::none(device, queue),
            solids: ZipPass::new(device, queue, globals, &cloth_layout, color_format, samples),
            bands: BandPass::new(device, queue, globals, &cloth_layout, color_format, samples),
            buttons: ButtonPass::new(device, queue, globals, &cloth_layout, color_format, samples),
            collars: CollarPass::new(device, queue, globals, &cloth_layout, color_format, samples),
            uniform,
            bind_group,
            style: ClothStyle::default(),
            marks: ClothMarks::default(),
            cloth: None,
        };
        pass.write(queue);
        pass
    }

    pub(crate) fn set(&mut self, cloth: Option<ClothBuffers>) {
        if let Some(cloth) = &cloth {
            cloth.validate();
        }
        self.solids.set(&self.device, cloth.as_ref());
        self.bands.set(&self.device, cloth.as_ref());
        self.collars.set(&self.device, cloth.as_ref());
        self.buttons
            .set(&self.device, cloth.as_ref(), &self.no_skin);
        self.around = cloth.as_ref().and_then(|c| {
            let around = c.around.as_ref()?;
            Some([&c.indices, &c.closing].map(|triangles| self.smooth_group(c, around, triangles)))
        });
        self.cloth = cloth;
    }

    /// Group 2 of `cloth_smooth.wgsl` for the `triangles` of `cloth`.
    fn smooth_group(
        &self,
        cloth: &ClothBuffers,
        around: &wgpu::Buffer,
        triangles: &wgpu::Buffer,
    ) -> wgpu::BindGroup {
        let zips = cloth.zips.as_ref().map(|z| &z.vertices);
        // The last is not in the group when there is no zip.
        let zip = zips.unwrap_or(around);
        let buffers = [
            (0, &cloth.positions),
            (1, &cloth.normals),
            (2, &cloth.rest),
            (3, &cloth.trim),
            (4, triangles),
            (5, around),
            (6, zip),
        ];
        let bound = if zips.is_some() { 7 } else { 6 };
        let mut entries: Vec<_> = buffers[..bound]
            .iter()
            .map(|&(binding, buffer)| wgpu::BindGroupEntry {
                binding,
                resource: buffer.as_entire_binding(),
            })
            .collect();
        entries.extend(cloth.skin.as_ref().unwrap_or(&self.no_skin).entries());
        self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("mou.cloth.smooth"),
            layout: &self.smooth[usize::from(zips.is_some())].1,
            entries: &entries,
        })
    }

    /// Writes the uniform when `style` differs from the one written: outside the frame.
    pub(crate) fn set_style(&mut self, queue: &wgpu::Queue, style: ClothStyle) {
        if style != self.style {
            self.style = style;
            self.write(queue);
        }
    }

    /// Writes the uniform when `marks` differ from the ones written: outside the frame.
    /// Whether they did.
    pub(crate) fn set_marks(&mut self, queue: &wgpu::Queue, marks: ClothMarks) -> bool {
        let changed = marks != self.marks;
        if changed {
            self.marks = marks;
            self.write(queue);
        }
        changed
    }

    fn write(&self, queue: &wgpu::Queue) {
        let uniform = ClothUniform::new(self.style, self.marks);
        queue.write_buffer(&self.uniform, 0, bytemuck::bytes_of(&uniform));
    }

    pub(crate) fn style(&self) -> ClothStyle {
        self.style
    }

    pub(crate) fn marks(&self) -> ClothMarks {
        self.marks
    }

    /// Whether [`draw`](Self::draw) draws a garment: one is set, with triangles.
    pub(crate) fn drawn(&self) -> bool {
        self.cloth.as_ref().is_some_and(|c| c.index_count > 0)
    }

    pub(crate) fn buffers(&self) -> Option<&ClothBuffers> {
        self.cloth.as_ref()
    }

    /// Draws the cloth; expects the (unreflected) globals bind group at group 0 and leaves
    /// it there. Binds group 1. Whether there was a garment to draw.
    pub(crate) fn draw(&self, pass: &mut wgpu::RenderPass<'_>) -> bool {
        let Some(cloth) = &self.cloth else {
            return false;
        };
        if cloth.index_count == 0 {
            return false;
        }
        pass.set_bind_group(1, &self.bind_group, &[]);
        if let Some(groups) = &self.around {
            pass.set_pipeline(&self.smooth[usize::from(cloth.zips.is_some())].0);
            pass.set_index_buffer(self.patch.slice(..), wgpu::IndexFormat::Uint16);
            for (group, count) in groups.iter().zip([cloth.index_count, cloth.closing_count]) {
                if count > 0 {
                    pass.set_bind_group(2, group, &[]);
                    pass.draw_indexed(0..SMOOTH_PATCH_COUNT, 0, 0..count / 3);
                }
            }
        } else {
            self.draw_flat(pass, cloth);
        }
        if let Some(zips) = &cloth.zips {
            self.solids.draw(pass, zips);
        }
        if let Some(bands) = &cloth.bands {
            self.bands.draw(pass, bands);
        }
        if let Some(collars) = &cloth.collars {
            self.collars.draw(pass, collars);
        }
        if let Some(buttons) = &cloth.buttons {
            self.buttons.draw(pass, buttons);
        }
        true
    }

    /// Draws the triangles as they are, for a garment without its neighbours on the lattice.
    fn draw_flat(&self, pass: &mut wgpu::RenderPass<'_>, cloth: &ClothBuffers) {
        pass.set_pipeline(match &cloth.zips {
            Some(_) => &self.zipped,
            None => &self.pipeline,
        });
        pass.set_vertex_buffer(0, cloth.positions.slice(..));
        pass.set_vertex_buffer(1, cloth.normals.slice(..));
        pass.set_vertex_buffer(2, cloth.rest.slice(..));
        pass.set_vertex_buffer(3, cloth.trim.slice(..));
        if let Some(zips) = &cloth.zips {
            pass.set_vertex_buffer(4, zips.vertices.slice(..));
        }
        pass.set_index_buffer(
            cloth.indices.slice(..u64::from(cloth.index_count) * 4),
            wgpu::IndexFormat::Uint32,
        );
        pass.draw_indexed(0..cloth.index_count, 0, 0..1);
        if cloth.closing_count > 0 {
            pass.set_index_buffer(
                cloth.closing.slice(..u64::from(cloth.closing_count) * 4),
                wgpu::IndexFormat::Uint32,
            );
            pass.draw_indexed(0..cloth.closing_count, 0, 0..1);
        }
    }
}
