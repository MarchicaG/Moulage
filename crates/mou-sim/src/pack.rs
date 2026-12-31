//! The garment packed for the GPU: the buffers of the renderer and of the solver, byte for
//! byte (M4-T06; D62, D65, D66).
//!
//! [`pack`] takes the simulation meshes of the pieces as worn (every piece, each mirrored
//! copy and each unfolded half being vertices of its own: D62), where they start in space,
//! the metric they start from and the links that sew them, and writes one [`Garment`]: one
//! vertex stream for all the pieces, `f32`, ready to upload. `f64` becomes `f32` here and
//! nowhere else.
//!
//! # Vertices and triangles of the garment
//!
//! The pieces follow each other in the order given: vertex `i` of piece `p` is vertex
//! `vertex_base[p] + i` of the garment and its triangle `t` is `triangle_base[p] + t`, both
//! running sums of the sizes of the meshes ([`vertex_bases`] gives the first before any
//! packing, for whoever makes the links). Windings are kept: counter-clockwise seen from
//! the right side of the fabric, which is what the renderer tells the sides apart by.
//!
//! # Buffers
//!
//! For the renderer (layouts fixed in `mou-render/src/cloth.rs`, M4-T08; 16 bytes per
//! vertex each):
//!
//! | Buffer | Element | Content |
//! | --- | --- | --- |
//! | `positions` | `[f32; 4]` | xyz mm in space; `w` = one over the nodal area, 1/mm² (0 = pinned) |
//! | `normals` | `[f32; 4]` | unit normal towards the right side, `w` = 0 |
//! | `rest` | [`RestVertex`] | `(weft, warp)` in mm on the cloth, the piece, the twin plus one ([`crate::mirror`]) |
//! | `indices` | `u32` | three per triangle: the index buffer, and `tris` of the solver |
//!
//! For the solver (formats fixed in [`crate::cpu`], M4-T05):
//!
//! | Buffer | Element | Content |
//! | --- | --- | --- |
//! | `tri_rest` | [`TriRest`], 32 B | inverse of the rest edges, start metric, 1/area |
//! | `tri_order` | `u32` | triangles grouped by colour; colour `c` is the range `tri_colors[c]..tri_colors[c + 1]` |
//! | `vert_tri_offsets`, `vert_tri_entries` | `u32` | vertex → corners `3·triangle + corner`, increasing in a row |
//! | `hinges` | [`Hinge`], 32 B | the four vertices and the four weights |
//! | `vert_hinge_offsets`, `vert_hinge_entries` | `u32` | vertex → corners `4·hinge + corner`, increasing in a row |
//! | `links` | [`Link`], 16 B | grouped by colour; colour `c` is the range `link_colors[c]..link_colors[c + 1]` |
//! | `bands` | [`Band`], 16 B | one per tape: its loop in `band_vertices`, how long it may be |
//! | `band_vertices` | `u32` | the loops of the tapes one after the other, [`crate::cpu::BAND_JUMP`] set where the next step is a seam |
//!
//! `tri_colors` and `link_colors` are not buffers: a colour is the range of one dispatch.
//! The uniform block is [`crate::cpu::Uniforms`] (64 bytes, [`uniform_bytes`]): it depends
//! on the fabric and on the settings, not on the garment. The buffers that change and start
//! at zero (`vel`, `disp`, `delta`: 16 bytes per vertex) are not packed: whoever owns the
//! state on the GPU clears them.
//!
//! # Storage buffers of each pass
//!
//! WebGPU gives a shader stage 8 storage buffers by default (D66). What each pass of a
//! substep binds, and the normals after the step, is the table [`PASSES`], checked in
//! `tests/pack.rs`; the distance field of `collide` is a texture and does not count.
//!
//! | Pass | Reads | Writes | Storage buffers |
//! | --- | --- | --- | --- |
//! | `predict` | `pos`, `vel` | `pos`, `vel`, `disp` | 3 |
//! | `strain`, once per colour | `pos`, `disp`, `indices`, `tri_rest`, `tri_order` | `pos`, `disp` | 5 |
//! | `strain_gather` (Jacobi, if ever) | `pos`, `indices`, `tri_rest`, `vert_tri_offsets`, `vert_tri_entries` | `delta` | 6 |
//! | `bend` (gather) | `pos`, `hinges`, `vert_hinge_offsets`, `vert_hinge_entries` | `delta` | 5 |
//! | `apply` (after a gather) | `pos`, `disp`, `delta` | `pos`, `disp` | 3 |
//! | `links`, once per colour | `pos`, `disp`, `links` | `pos`, `disp` | 3 |
//! | `bands` (one workgroup per tape) | `pos`, `disp`, `delta`, `bands`, `band_vertices` | `pos`, `disp`, `delta` | 5 |
//! | `collide` | `pos`, `disp` (+ the field) | `pos`, `disp` | 2 |
//! | `velocity` | `disp` | `vel` | 2 |
//! | `weld_speeds`, once per colour of the links at the end of a step ([`Garment::shared_speed`]) | `pos`, `vel`, `links` | `vel` | 3 |
//! | `mirror`, once at the end of a step ([`Garment::mirrored`]) | `pos`, `vel`, `rest` | `pos`, `vel` | 3 |
//! | `normals` | `pos`, `indices`, `vert_tri_offsets`, `vert_tri_entries` | `normals` | 5 |
//!
//! # The contact of cloth on cloth (AC-T04; AC-D4, AC-D13, AC-D16)
//!
//! [`pack_touch`] adds to a packed garment what the passes of the contact read, and only
//! if it is called: [`pack`] and [`pack_taped`] leave these empty and give the bytes they
//! always gave.
//!
//! | Buffer | Element | Content |
//! | --- | --- | --- |
//! | `touch_skip_offsets`, `touch_skip_entries` | `u32` | vertex → the triangles it never touches, increasing in a row ([`crate::touch::skip_rows`] at [`crate::touch::SKIP_RINGS`]) |
//! | `edge_ends` | `[u32; 4]` | one per edge, in increasing order of its ends: the two ends, the lower first, and the welded class of each ([`crate::cross::weld_classes`]) |
//!
//! Two edges are never a contact when an end of one is in the welded class of an end of the
//! other ([`crate::touch::EDGE_RINGS`] is 0): with the classes next to the ends the pass
//! reads one element per edge and no list. The edges are those of
//! [`crate::touch::Near::watch_edges`], in the same order. The rest buffer keeps its bytes:
//! the class does not go in its free word, which is [`RestVertex::twin`].
//!
//! What the passes of the contact bind is the table [`TOUCH_PASSES`]: `near` binds eight
//! storage buffers, the most WebGPU gives.
//!
//! | Pass | Reads | Writes | Storage buffers |
//! | --- | --- | --- | --- |
//! | `touch_items` (per triangle and per edge) | `pos`, `indices`, `edge_ends` | `items`, `cells`, `balls` | 6 |
//! | `cells_count` | `items` | `cells` | 2 |
//! | `cells_scan` (three dispatches) | `cells`, `block_sums` | `cells`, `block_sums` | 2 |
//! | `cells_fill` | `items`, `cells` | `cells`, `cell_items` | 3 |
//! | `touch_sorted` (per item) | `cell_items`, `balls` | `sorted` | 3 |
//! | `near` (per vertex) | `pos`, `indices`, `cells`, `cell_items`, `sorted`, `touch_skip_offsets`, `touch_skip_entries`, `near` | `near` | 8 |
//! | `near_edges` (per edge) | `pos`, `edge_ends`, `cells`, `cell_items`, `items`, `sorted`, `edge_near` | `edge_near` | 7 |
//! | `touch` (per vertex) | `pos`, `disp`, `indices`, `near` | `near`, `delta`, `push` | 6 |
//! | `touch_edges` (per edge) | `pos`, `disp`, `edge_ends`, `edge_near` | `edge_near`, `push` | 5 |
//! | `apply_touch` (per vertex) | `pos`, `disp`, `delta`, `push` | `pos`, `disp`, `delta`, `push` | 4 |
//! | `finish` (per vertex) | `pos`, `disp`, `delta`, `push` | `pos`, `disp`, `delta`, `push`, `vel` | 5 |
//!
//! `settle_main`, at the end of a substep with the contact, is on the bind group of
//! `apply_touch`: it reads `delta` and writes `disp`. With a skin and nothing in the hand
//! `finish` is `apply_touch`, `collide` twice, `settle_main` and `velocity` in one dispatch.
//!
//! # What is computed how
//!
//! - **Rest of a triangle**, in `f64` from [`SimMesh::fabric`]: the inverse of the matrix of
//!   its two edges, as [`TriRest::inv`] says. A triangle under
//!   [`REST_AREA_MIN_MM2`] is inert (zeros).
//! - **Nodal area**: a third of the area of each triangle of the vertex (lumped mass), the
//!   areas being the ones the solver has (`1 / TriRest::inv_area`), so that the mass of a
//!   triangle and its stiffness come from the same number.
//! - **Hinges**: one per edge with a triangle on each side, in the order of the edges
//!   (smaller vertex, larger vertex); the cotangent weights of Bergou et al. 2006 with the
//!   factor `1/(A0 + A1)` that [`crate::cpu::hinges_from_uv`] explains. There is none
//!   across a seam: a link joins two vertices, the cloth is free to fold along it.
//!   [`pack_stiffened`] is the garment as it is made: a hinge across every seam as well,
//!   and every hinge as many times as stiff as the layers of cloth there make it.
//! - **Tapes** ([`pack_taped`], M4-T06b): the loops of free border that have one
//!   ([`Loops`]: [`LoopClass::High`] and [`LoopClass::Cord`]), one [`Band`] each, in their
//!   order; the bare loops are not packed. The tape of a cord starts as long as its loop
//!   is at the positions given, not as long as its paper (D93), and ends as long as its
//!   cord; but the tape of a cord the garment hangs from (a gathered waist) is as long as
//!   its cord from the first step (D192), as the tape of a high loop is as long as its
//!   paper: see [`hangs`]. A high loop, and a cord whose cosine is at
//!   least [`crate::sew::HIGH_COSINE`] (D90: a gathered waist), has the weight of a
//!   finished edge (D83): [`BAND_CLOTH_MM`] of cloth for every mm of its length on the paper, added to the
//!   nodal areas of its vertices in `pos.w` ([`crate::cpu::inv_area_with`]) as
//!   [`crate::cpu::band_areas`] shares it out (half to each of the two vertices a seam
//!   sews into one point): the two functions the probes of M4-T07c and T13a weighed the
//!   waist with, so the same bits. No pass and no buffer more: the solver finds a heavier
//!   vertex.
//! - **Colours**: [`crate::color`], triangles and links each on their own; a triangle of a piece
//!   on the fold with its image, so that the two halves are solved alike.
//! - **Normals**: [`write_normals`], the sum of the cross products of the triangles of the
//!   vertex (area weights), normalised, gathered in the order of `vert_tris`: what the
//!   compute pass of M4-T10 does after every step.
//!
//! Everything [`crate::cpu`] offered as a stand-in (`ClothBuffers::build`,
//! `tri_rest_from_uv`, `hinges_from_uv`, `vertex_rows`, `inverse_nodal_areas`,
//! `greedy_colors`) gives the same bytes as this module on one piece (`tests/pack.rs`);
//! those stay for the tests of the solver on sheets made by hand.
//!
//! Nothing here allocates once the workspace and the garment have held a garment as large.

use bytemuck::{Pod, Zeroable};
use glam::{DVec2, DVec3, Vec3, Vec4};

use crate::color::{ColorError, ColorOrder, Coloring, NO_TWIN, ROUNDS_NONE};
use crate::cpu::{
    BAND_CLOTH_MM, BAND_JUMP, Band, Cloth, Csr, Hinge, Link, REST_AREA_MIN_MM2, State, TriRest,
    Uniforms, band_areas, inv_area_with,
};
use crate::cross::weld_classes;
use crate::mesh::SimMesh;
use crate::sew::{HIGH_COSINE, LoopClass, Loops};
use crate::touch::{SKIP_RINGS, SkipWork, skip_rows_in};

/// Storage buffers a compute pass may bind: the default limit of WebGPU
/// (`maxStorageBuffersPerShaderStage`), D66.
pub const MAX_STORAGE_BUFFERS: usize = 8;

/// A normal shorter than this before normalising (twice an area, mm²) is not a direction:
/// the vertex gets [`NORMAL_FALLBACK`].
pub const NORMAL_FLOOR_MM2: f32 = 1e-12;

/// The normal of a vertex with no area around it: up (D15), so that the shading has a
/// direction.
pub const NORMAL_FALLBACK: [f32; 4] = [0.0, 1.0, 0.0, 0.0];

/// A storage buffer of the simulation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Buffer {
    /// Positions, `w` the inverse nodal area: the vertex buffer of the renderer.
    Pos,
    /// Velocities.
    Vel,
    /// Displacement of the substep (the `prev` of D66).
    Disp,
    /// Scratch of the gathers.
    Delta,
    /// Normals: a vertex buffer of the renderer.
    Normals,
    /// Rest uv and piece: a vertex buffer of the renderer.
    Rest,
    /// Three vertices per triangle: the index buffer of the renderer.
    Indices,
    TriRest,
    TriOrder,
    VertTriOffsets,
    VertTriEntries,
    Hinges,
    VertHingeOffsets,
    VertHingeEntries,
    Links,
    /// The tapes, one [`Band`] each.
    Bands,
    /// The loops of the tapes, one after the other.
    BandVertices,
    /// The triangles each vertex never touches: offsets of the rows ([`pack_touch`]).
    TouchSkipOffsets,
    /// The triangles each vertex never touches: the rows.
    TouchSkipEntries,
    /// The ends of every edge and their welded classes ([`pack_touch`]).
    EdgeEnds,
    /// The cell of every triangle and of every edge at the last refresh of the lists.
    Items,
    /// The hash table of the broad phase: where every bucket ends.
    Cells,
    /// The triangles and the edges grouped by bucket.
    CellItems,
    /// Scratch of the prefix sum of the table.
    BlockSums,
    /// The triangles near every vertex, [`crate::touch::TOUCH_SLOTS`] each.
    Near,
    /// The edges near every edge, [`crate::touch::TOUCH_SLOTS`] each.
    EdgeNear,
    /// What the contact scatters on every vertex, in fixed point: eight `i32`.
    Push,
    /// The ball round every triangle and every edge, for the rows: made by the bindings of
    /// the contact, not by the state, as the next.
    Balls,
    /// The balls in the order of `CellItems`.
    BallsSorted,
}

/// What a compute pass binds as storage. A buffer both read and written is bound once.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pass {
    pub name: &'static str,
    pub reads: &'static [Buffer],
    pub writes: &'static [Buffer],
}

impl Pass {
    /// How many storage buffers the pass binds: those it reads and those it writes, each
    /// once.
    pub fn storage_buffers(&self) -> usize {
        let extra = self
            .writes
            .iter()
            .enumerate()
            .filter(|(k, b)| !self.reads.contains(b) && !self.writes[..*k].contains(b))
            .count();
        let reads = self
            .reads
            .iter()
            .enumerate()
            .filter(|(k, b)| !self.reads[..*k].contains(b))
            .count();
        reads + extra
    }
}

/// The passes of a substep in order, then the normals of the step. See the
/// [module docs](self) for the table.
pub const PASSES: [Pass; 12] = [
    Pass {
        name: "predict",
        reads: &[Buffer::Pos, Buffer::Vel],
        writes: &[Buffer::Pos, Buffer::Vel, Buffer::Disp],
    },
    Pass {
        name: "strain",
        reads: &[
            Buffer::Pos,
            Buffer::Disp,
            Buffer::Indices,
            Buffer::TriRest,
            Buffer::TriOrder,
        ],
        writes: &[Buffer::Pos, Buffer::Disp],
    },
    Pass {
        name: "strain_gather",
        reads: &[
            Buffer::Pos,
            Buffer::Indices,
            Buffer::TriRest,
            Buffer::VertTriOffsets,
            Buffer::VertTriEntries,
        ],
        writes: &[Buffer::Delta],
    },
    Pass {
        name: "bend",
        reads: &[
            Buffer::Pos,
            Buffer::Hinges,
            Buffer::VertHingeOffsets,
            Buffer::VertHingeEntries,
        ],
        writes: &[Buffer::Delta],
    },
    Pass {
        name: "apply",
        reads: &[Buffer::Pos, Buffer::Disp, Buffer::Delta],
        writes: &[Buffer::Pos, Buffer::Disp],
    },
    Pass {
        name: "links",
        reads: &[Buffer::Pos, Buffer::Disp, Buffer::Links],
        writes: &[Buffer::Pos, Buffer::Disp],
    },
    // One workgroup per tape, two walks along its loop: the first finds the gradient and the
    // inverse mass of every vertex, the second applies ([`crate::cpu::bands`]). What the first adds to
    // the sums goes through `delta`, not through workgroup memory: `band.wgsl` says why.
    Pass {
        name: "bands",
        reads: &[
            Buffer::Pos,
            Buffer::Disp,
            Buffer::Delta,
            Buffer::Bands,
            Buffer::BandVertices,
        ],
        writes: &[Buffer::Pos, Buffer::Disp, Buffer::Delta],
    },
    Pass {
        name: "collide",
        reads: &[Buffer::Pos, Buffer::Disp],
        writes: &[Buffer::Pos, Buffer::Disp],
    },
    Pass {
        name: "velocity",
        reads: &[Buffer::Disp],
        writes: &[Buffer::Vel],
    },
    Pass {
        name: "weld_speeds",
        reads: &[Buffer::Pos, Buffer::Vel, Buffer::Links],
        writes: &[Buffer::Vel],
    },
    Pass {
        name: "mirror",
        reads: &[Buffer::Pos, Buffer::Vel, Buffer::Rest],
        writes: &[Buffer::Pos, Buffer::Vel],
    },
    Pass {
        name: "normals",
        reads: &[
            Buffer::Pos,
            Buffer::Indices,
            Buffer::VertTriOffsets,
            Buffer::VertTriEntries,
        ],
        writes: &[Buffer::Normals],
    },
];

/// The passes of the contact of cloth on cloth (AC-D16), in the order they are
/// dispatched: the six of a refresh of the lists (`cells_scan` is three dispatches), then
/// the three of every substep, between the tapes and the skin, and `finish`, which stands for
/// the last of them and for what follows it. See the [module docs](self) for the table.
pub const TOUCH_PASSES: [Pass; 11] = [
    Pass {
        name: "touch_items",
        reads: &[Buffer::Pos, Buffer::Indices, Buffer::EdgeEnds],
        writes: &[Buffer::Items, Buffer::Cells, Buffer::Balls],
    },
    Pass {
        name: "cells_count",
        reads: &[Buffer::Items],
        writes: &[Buffer::Cells],
    },
    Pass {
        name: "cells_scan",
        reads: &[Buffer::Cells, Buffer::BlockSums],
        writes: &[Buffer::Cells, Buffer::BlockSums],
    },
    Pass {
        name: "cells_fill",
        reads: &[Buffer::Items, Buffer::Cells],
        writes: &[Buffer::Cells, Buffer::CellItems],
    },
    Pass {
        name: "touch_sorted",
        reads: &[Buffer::CellItems, Buffer::Balls],
        writes: &[Buffer::BallsSorted],
    },
    Pass {
        name: "near",
        reads: &[
            Buffer::Pos,
            Buffer::Indices,
            Buffer::Cells,
            Buffer::CellItems,
            Buffer::BallsSorted,
            Buffer::TouchSkipOffsets,
            Buffer::TouchSkipEntries,
            Buffer::Near,
        ],
        writes: &[Buffer::Near],
    },
    Pass {
        name: "near_edges",
        reads: &[
            Buffer::Pos,
            Buffer::EdgeEnds,
            Buffer::Cells,
            Buffer::CellItems,
            Buffer::Items,
            Buffer::BallsSorted,
            Buffer::EdgeNear,
        ],
        writes: &[Buffer::EdgeNear],
    },
    Pass {
        name: "touch",
        reads: &[Buffer::Pos, Buffer::Disp, Buffer::Indices, Buffer::Near],
        writes: &[Buffer::Near, Buffer::Delta, Buffer::Push],
    },
    Pass {
        name: "touch_edges",
        reads: &[
            Buffer::Pos,
            Buffer::Disp,
            Buffer::EdgeEnds,
            Buffer::EdgeNear,
        ],
        writes: &[Buffer::EdgeNear, Buffer::Push],
    },
    Pass {
        name: "apply_touch",
        reads: &[Buffer::Pos, Buffer::Disp, Buffer::Delta, Buffer::Push],
        writes: &[Buffer::Pos, Buffer::Disp, Buffer::Delta, Buffer::Push],
    },
    Pass {
        name: "finish",
        reads: &[Buffer::Pos, Buffer::Disp, Buffer::Delta, Buffer::Push],
        writes: &[
            Buffer::Pos,
            Buffer::Disp,
            Buffer::Delta,
            Buffer::Push,
            Buffer::Vel,
        ],
    },
];

/// One element of the rest buffer of the renderer, 16 bytes: the same bytes as
/// `mou_render::cloth::ClothRest` (`uv` at 0, `piece` at 8), which this crate cannot name.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct RestVertex {
    /// Rest position in the cloth, `(weft, warp)`, mm ([`SimMesh::fabric`]).
    pub uv: [f32; 2],
    /// The piece the vertex belongs to, as given in [`PackPiece::piece`].
    pub piece: u32,
    /// The twin of the vertex plus one, or 0: where the half of the garment it is in starts as
    /// the mirror image of the other, the vertex that starts at its image
    /// ([`crate::mirror::twins`]). The renderer does not read it.
    pub twin: u32,
}

/// The mesh of one piece as worn. A mirrored copy is a mesh of its own
/// ([`SimMesh::write_mirrored`]); a piece on the fold is already its two halves.
#[derive(Clone, Copy, Debug)]
pub struct PackPiece<'a> {
    pub mesh: &'a SimMesh,
    /// What goes in [`RestVertex::piece`] for its vertices: the piece of the scene, the
    /// same or not for a mirrored copy, as the caller wants to shade it.
    pub piece: u32,
}

/// Where the vertices of the garment start, one per vertex in the order of the pieces: mm
/// in space (Y up, origin at the pelvis). Either precision; `f64` is rounded here.
#[derive(Clone, Copy, Debug)]
pub enum Positions<'a> {
    F32(&'a [Vec3]),
    /// As `place::Placed::positions` has them.
    Xyz(&'a [[f32; 3]]),
    F64(&'a [DVec3]),
}

impl Positions<'_> {
    fn len(&self) -> usize {
        match self {
            Self::F32(p) => p.len(),
            Self::Xyz(p) => p.len(),
            Self::F64(p) => p.len(),
        }
    }

    #[inline]
    fn at(&self, i: usize) -> Vec3 {
        match self {
            Self::F32(p) => p[i],
            Self::Xyz(p) => Vec3::from_array(p[i]),
            Self::F64(p) => p[i].as_vec3(),
        }
    }
}

/// The metric every triangle of the garment starts from (D61), `(g_uu, g_uv, g_vv)` in
/// fabric coordinates, one per triangle in the order of the pieces: [`TriRest::metric0`].
#[derive(Clone, Copy, Debug)]
pub enum Metric<'a> {
    /// No growth: `(1, 0, 1)` everywhere.
    Paper,
    F32(&'a [[f32; 3]]),
    F64(&'a [[f64; 3]]),
}

impl Metric<'_> {
    fn len(&self) -> Option<usize> {
        match self {
            Self::Paper => None,
            Self::F32(m) => Some(m.len()),
            Self::F64(m) => Some(m.len()),
        }
    }

    #[inline]
    #[allow(clippy::cast_possible_truncation)] // f64 → f32 is the point
    fn at(&self, t: usize) -> [f32; 3] {
        match self {
            Self::Paper => [1.0, 0.0, 1.0],
            Self::F32(m) => m[t],
            Self::F64(m) => m[t].map(|x| x as f32),
        }
    }
}

/// What [`pack`] packs.
#[derive(Clone, Copy, Debug)]
pub struct PackInput<'a> {
    /// The pieces as worn, in the order of the vertices of the garment.
    pub pieces: &'a [PackPiece<'a>],
    pub positions: Positions<'a>,
    pub metric0: Metric<'a>,
    /// Seam pairs and cords between vertices **of the garment** ([`vertex_bases`]), in any
    /// order: they are grouped by colour, see [`Garment::link_source`].
    pub links: &'a [Link],
    /// The order the colours of the triangles are solved in. The links are always
    /// [`ColorOrder::Ascending`].
    pub tri_order: ColorOrder,
    /// Rounds of iterated greedy on the colours of the triangles:
    /// [`crate::color::ROUNDS_NONE`] is the colouring of the stand-ins of the reference
    /// solver, [`crate::color::ROUNDS_COMPACT`] two colours fewer on a garment. The links
    /// get none: a seam takes two colours as it is.
    pub tri_rounds: u32,
}

/// Why a garment cannot be packed. The garment is then empty.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PackError {
    /// A slice has the wrong length for the meshes: which one.
    Length(&'static str),
    /// An index points past the end of what it indexes: where.
    Index(&'static str),
    /// The triangles cannot be coloured.
    Triangles(ColorError),
    /// The links cannot be coloured: one joins a vertex to itself, or a vertex is in more
    /// than [`crate::color::MAX_COLORS`] of them.
    Links(ColorError),
    /// More vertices or corners than a `u32` counts.
    TooLarge,
}

impl std::fmt::Display for PackError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Length(what) => write!(f, "{what}: wrong length for the meshes"),
            Self::Index(what) => write!(f, "{what}: an index past the end"),
            Self::Triangles(e) => write!(f, "colours of the triangles: {e}"),
            Self::Links(e) => write!(f, "colours of the links: {e}"),
            Self::TooLarge => write!(f, "more vertices or corners than a u32 counts"),
        }
    }
}

impl std::error::Error for PackError {}

/// The packed garment: typed buffers, each a slice of plain bytes ([`Garment::bytes`]).
/// Reused from one call of [`pack`] to the next. See the [module docs](self).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Garment {
    /// Per vertex: xyz, and the inverse nodal area.
    pub positions: Vec<[f32; 4]>,
    /// Per vertex: the unit normal of the start, `w` = 0.
    pub normals: Vec<[f32; 4]>,
    pub rest: Vec<RestVertex>,
    /// Three vertices per triangle.
    pub indices: Vec<u32>,
    pub tri_rest: Vec<TriRest>,
    /// Triangles grouped by colour.
    pub tri_order: Vec<u32>,
    /// Colour `c` is `tri_order[tri_colors[c]..tri_colors[c + 1]]`: one more than the
    /// colours. Ranges of dispatches, not a buffer.
    pub tri_colors: Vec<u32>,
    pub vert_tri_offsets: Vec<u32>,
    pub vert_tri_entries: Vec<u32>,
    pub hinges: Vec<Hinge>,
    pub vert_hinge_offsets: Vec<u32>,
    pub vert_hinge_entries: Vec<u32>,
    /// The links grouped by colour, in the order given inside a colour.
    pub links: Vec<Link>,
    /// Colour `c` is `links[link_colors[c]..link_colors[c + 1]]`.
    pub link_colors: Vec<u32>,
    /// `links[k]` is link `link_source[k]` of the input. A seam pair that a link of a later
    /// colour has at one end (a seam that ends on a cord or on another seam) is there twice,
    /// the second time in a colour after all the others, and so is the seam a flounce hangs in
    /// ([`pack_flounced`]).
    pub link_source: Vec<u32>,
    /// The vertices sewn together have one speed at the end of every step
    /// ([`crate::cpu::weld_speeds`]): a garment with a flounce ([`pack_flounced`]). Not a buffer.
    pub shared_speed: bool,
    /// How many triangles, the first, are not of a flounce: all without one. Not a buffer.
    pub own_triangles: u32,
    /// The tapes of the garment (D76, D83): one per closed loop of free border that has
    /// one. Each is one invocation of the pass `bands`.
    pub bands: Vec<Band>,
    /// The loops of the tapes one after the other: vertices of the garment, with
    /// [`crate::cpu::BAND_JUMP`] set where the step to the next crosses a seam.
    pub band_vertices: Vec<u32>,
    /// The first vertex of each piece; one more at the end, the number of vertices.
    pub vertex_base: Vec<u32>,
    /// The first triangle of each piece; one more at the end, the number of triangles.
    pub triangle_base: Vec<u32>,
    /// The triangles each vertex never touches (AC-D4): row `v` is
    /// `touch_skip_entries[touch_skip_offsets[v]..touch_skip_offsets[v + 1]]`, increasing.
    /// Empty, both, until [`pack_touch`].
    pub touch_skip_offsets: Vec<u32>,
    pub touch_skip_entries: Vec<u32>,
    /// One per edge, in increasing order of its ends: the two ends, the lower first, then
    /// the welded class of each. Empty until [`pack_touch`].
    pub edge_ends: Vec<[u32; 4]>,
}

/// What the passes of the contact read of a [`Garment`] besides its buffers, as bytes:
/// all empty unless [`pack_touch`] was called.
#[derive(Clone, Copy, Debug)]
pub struct TouchBytes<'a> {
    pub skip_offsets: &'a [u8],
    pub skip_entries: &'a [u8],
    pub edge_ends: &'a [u8],
}

impl<'a> TouchBytes<'a> {
    /// Every buffer in the order of the fields, for "the same bytes twice".
    pub fn all(&self) -> [&'a [u8]; 3] {
        [self.skip_offsets, self.skip_entries, self.edge_ends]
    }
}

/// The buffers of a [`Garment`] as bytes, ready to upload.
#[derive(Clone, Copy, Debug)]
pub struct GarmentBytes<'a> {
    pub positions: &'a [u8],
    pub normals: &'a [u8],
    pub rest: &'a [u8],
    pub indices: &'a [u8],
    pub tri_rest: &'a [u8],
    pub tri_order: &'a [u8],
    pub vert_tri_offsets: &'a [u8],
    pub vert_tri_entries: &'a [u8],
    pub hinges: &'a [u8],
    pub vert_hinge_offsets: &'a [u8],
    pub vert_hinge_entries: &'a [u8],
    /// Empty for a garment without seams: a buffer of no bytes cannot be created, whoever
    /// uploads gives it one element of padding and dispatches no colour.
    pub links: &'a [u8],
    /// Empty, both, for a garment without tapes: as for `links`, no buffer and no dispatch.
    pub bands: &'a [u8],
    pub band_vertices: &'a [u8],
}

impl<'a> GarmentBytes<'a> {
    /// Every buffer in the order of the fields, for "the same bytes twice".
    pub fn all(&self) -> [&'a [u8]; 14] {
        [
            self.positions,
            self.normals,
            self.rest,
            self.indices,
            self.tri_rest,
            self.tri_order,
            self.vert_tri_offsets,
            self.vert_tri_entries,
            self.hinges,
            self.vert_hinge_offsets,
            self.vert_hinge_entries,
            self.links,
            self.bands,
            self.band_vertices,
        ]
    }
}

impl Garment {
    /// An empty garment.
    pub fn new() -> Self {
        Self::default()
    }

    /// Empties the garment, keeping its buffers.
    pub fn clear(&mut self) {
        self.positions.clear();
        self.normals.clear();
        self.rest.clear();
        self.indices.clear();
        self.tri_rest.clear();
        self.tri_order.clear();
        self.tri_colors.clear();
        self.vert_tri_offsets.clear();
        self.vert_tri_entries.clear();
        self.hinges.clear();
        self.vert_hinge_offsets.clear();
        self.vert_hinge_entries.clear();
        self.links.clear();
        self.link_colors.clear();
        self.link_source.clear();
        self.shared_speed = false;
        self.own_triangles = 0;
        self.bands.clear();
        self.band_vertices.clear();
        self.vertex_base.clear();
        self.triangle_base.clear();
        self.touch_skip_offsets.clear();
        self.touch_skip_entries.clear();
        self.edge_ends.clear();
    }

    /// Whether `other` is this garment but for how stiff its hinges are ([`Hinge::k`]):
    /// the same vertices, triangles, links and hinges on the same vertices. Then `other`
    /// goes on the GPU by its hinges alone (`ClothState::write_hinges`) and the garment
    /// goes on from where it is: a zip moved along its seam changes nothing else.
    #[must_use]
    pub fn same_but_stiffness(&self, other: &Self) -> bool {
        self.hinges.len() == other.hinges.len()
            && self
                .hinges
                .iter()
                .zip(&other.hinges)
                .all(|(a, b)| a.v == b.v)
            && self.positions == other.positions
            && self.normals == other.normals
            && self.rest == other.rest
            && self.indices == other.indices
            && self.tri_rest == other.tri_rest
            && self.tri_order == other.tri_order
            && self.tri_colors == other.tri_colors
            && self.vert_tri_offsets == other.vert_tri_offsets
            && self.vert_tri_entries == other.vert_tri_entries
            && self.vert_hinge_offsets == other.vert_hinge_offsets
            && self.vert_hinge_entries == other.vert_hinge_entries
            && self.links == other.links
            && self.link_colors == other.link_colors
            && self.link_source == other.link_source
            && self.shared_speed == other.shared_speed
            && self.own_triangles == other.own_triangles
            && self.bands == other.bands
            && self.band_vertices == other.band_vertices
            && self.vertex_base == other.vertex_base
            && self.triangle_base == other.triangle_base
            && self.touch_skip_offsets == other.touch_skip_offsets
            && self.touch_skip_entries == other.touch_skip_entries
            && self.edge_ends == other.edge_ends
    }

    /// Whether the two halves of the garment are kept the mirror image of each other as it
    /// falls ([`crate::mirror`]): it has a flounce and starts as its own image. Its vertices
    /// then have their twins in the rest buffer ([`RestVertex::twin`]), all of them.
    #[must_use]
    pub fn mirrored(&self) -> bool {
        self.rest
            .first()
            .is_some_and(|vertex| vertex.twin != crate::mirror::ALONE)
    }

    /// Whether some of the triangles are of a flounce ([`Garment::own_triangles`]).
    #[must_use]
    pub fn has_flounce(&self) -> bool {
        (self.own_triangles as usize) < self.triangle_count()
    }

    pub fn vertex_count(&self) -> usize {
        self.positions.len()
    }

    pub fn triangle_count(&self) -> usize {
        self.indices.len() / 3
    }

    /// The buffers as bytes.
    pub fn bytes(&self) -> GarmentBytes<'_> {
        GarmentBytes {
            positions: bytemuck::cast_slice(&self.positions),
            normals: bytemuck::cast_slice(&self.normals),
            rest: bytemuck::cast_slice(&self.rest),
            indices: bytemuck::cast_slice(&self.indices),
            tri_rest: bytemuck::cast_slice(&self.tri_rest),
            tri_order: bytemuck::cast_slice(&self.tri_order),
            vert_tri_offsets: bytemuck::cast_slice(&self.vert_tri_offsets),
            vert_tri_entries: bytemuck::cast_slice(&self.vert_tri_entries),
            hinges: bytemuck::cast_slice(&self.hinges),
            vert_hinge_offsets: bytemuck::cast_slice(&self.vert_hinge_offsets),
            vert_hinge_entries: bytemuck::cast_slice(&self.vert_hinge_entries),
            links: bytemuck::cast_slice(&self.links),
            bands: bytemuck::cast_slice(&self.bands),
            band_vertices: bytemuck::cast_slice(&self.band_vertices),
        }
    }

    /// What the passes of the contact read besides [`Garment::bytes`], as bytes: not in
    /// [`GarmentBytes::all`], whose buffers are those of every garment.
    pub fn touch_bytes(&self) -> TouchBytes<'_> {
        TouchBytes {
            skip_offsets: bytemuck::cast_slice(&self.touch_skip_offsets),
            skip_entries: bytemuck::cast_slice(&self.touch_skip_entries),
            edge_ends: bytemuck::cast_slice(&self.edge_ends),
        }
    }

    /// Whether [`pack_touch`] filled the lists of the contact for this garment.
    pub fn touches(&self) -> bool {
        self.touch_skip_offsets.len() == self.positions.len() + 1 && !self.positions.is_empty()
    }

    /// The triangles each vertex never touches, as the oracle of the contact takes them
    /// ([`crate::touch::refresh`]).
    pub fn touch_skip(&self) -> Csr<'_> {
        Csr {
            offsets: &self.touch_skip_offsets,
            entries: &self.touch_skip_entries,
        }
    }

    /// The topology as the reference solver takes it ([`crate::cpu`]).
    pub fn cloth(&self) -> Cloth<'_> {
        Cloth {
            tris: &self.indices,
            tri_rest: &self.tri_rest,
            tri_order: &self.tri_order,
            tri_colors: &self.tri_colors,
            vert_tris: Csr {
                offsets: &self.vert_tri_offsets,
                entries: &self.vert_tri_entries,
            },
            hinges: &self.hinges,
            vert_hinges: Csr {
                offsets: &self.vert_hinge_offsets,
                entries: &self.vert_hinge_entries,
            },
            links: &self.links,
            link_colors: &self.link_colors,
            bands: &self.bands,
            band_vertices: &self.band_vertices,
        }
    }

    /// The state of the reference solver at the start: the positions packed, at rest.
    /// Allocates: for the tests and the probes.
    pub fn state(&self) -> State {
        let n = self.positions.len();
        State {
            pos: self
                .positions
                .iter()
                .map(|&p| Vec4::from_array(p))
                .collect(),
            vel: vec![Vec4::ZERO; n],
            disp: vec![Vec4::ZERO; n],
            delta: vec![Vec4::ZERO; n],
        }
    }
}

/// The uniform block of the passes as bytes (64).
pub fn uniform_bytes(uniforms: &Uniforms) -> &[u8] {
    bytemuck::bytes_of(uniforms)
}

/// The buffers [`pack`] works in. Reused from one call to the next.
#[derive(Clone, Debug, Default)]
pub struct PackWorkspace {
    tri_colors: Coloring,
    /// Per triangle, its mirror image in a piece on the fold, or [`NO_TWIN`].
    twins: Vec<u32>,
    link_colors: Coloring,
    /// The two vertices of every link, flat.
    link_vertices: Vec<u32>,
    /// Where the next corner of each vertex goes, in the making of a vertex table.
    cursor: Vec<u32>,
    /// Nodal areas, mm².
    area: Vec<f64>,
    /// The sides of the triangles of one vertex towards larger vertices: (other end,
    /// opposite vertex).
    sides: Vec<[u32; 2]>,
    /// The welded class of every vertex ([`pack_touch`]).
    weld: Vec<u32>,
    /// The scratch of the rows of the exclusions ([`pack_touch`]).
    skip: SkipWork,
    /// The larger ends of the edges of one vertex ([`pack_touch`]).
    ends: Vec<u32>,
    /// The sides with one triangle, in the order of their ends: the two ends, the lower
    /// first, and the opposite vertex ([`pack_stiffened`]).
    border: Vec<[u32; 3]>,
    /// Per end of a seam pair that starts closed, the other end; in order
    /// ([`pack_stiffened`]).
    sewn_to: Vec<[u32; 2]>,
    /// What every vertex has of the seam a flounce hangs in ([`seam_again`]).
    holds: Vec<Holds>,
    /// The scratch of the twins of the vertices ([`crate::mirror::twins`]).
    mirror: crate::mirror::TwinWork,
}

/// What a vertex has of the seam a flounce hangs in ([`seam_again`]), or of the links solved
/// after the one looked at ([`opened_again`]: there `Flounce` reads "a later link has it").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Holds {
    Nothing,
    /// The flounce is sewn to it.
    Flounce,
    /// A link of the colour made for that seam has it.
    Taken,
}

/// The flounce of a garment ([`pack_flounced`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Flounced {
    /// Its vertices are those from this on.
    pub first: u32,
    /// It hangs in a seam of the garment, not on a border: three layers are sewn there.
    pub in_seam: bool,
}

impl PackWorkspace {
    /// An empty workspace.
    pub fn new() -> Self {
        Self::default()
    }
}

/// Where the vertices of each piece start in the garment: `out[p]` is the first vertex of
/// piece `p`, and one more at the end. `None` (and `out` empty) past `u32::MAX` vertices.
/// For whoever writes the links before the garment is packed.
pub fn vertex_bases(pieces: &[PackPiece<'_>], out: &mut Vec<u32>) -> Option<()> {
    out.clear();
    let mut at = 0_u32;
    out.push(at);
    for piece in pieces {
        let Some(next) = u32::try_from(piece.mesh.fabric.len())
            .ok()
            .and_then(|n| at.checked_add(n))
        else {
            out.clear();
            return None;
        };
        at = next;
        out.push(at);
    }
    Some(())
}

/// Packs a garment without tapes: [`Garment::bands`] is empty and no vertex has the weight
/// of a finished edge. See the [module docs](self).
///
/// The same input gives the same bytes, whatever the workspace and the garment held before.
///
/// # Errors
/// See [`PackError`]; `out` is then empty.
pub fn pack(
    input: &PackInput<'_>,
    ws: &mut PackWorkspace,
    out: &mut Garment,
) -> Result<(), PackError> {
    let done = pack_into(input, None, None, None, ws, out);
    if done.is_err() {
        out.clear();
    }
    done
}

/// Packs a garment with the tapes of its loops of free border (M4-T06b, D83): as [`pack`],
/// and the loops of `loops` that have a tape go into [`Garment::bands`] and
/// [`Garment::band_vertices`], in their order; the vertices of the high ones, and of the
/// cords with the cloth under them (cosine at least [`HIGH_COSINE`], D90), get the weight
/// of their edge in `pos.w`. `loops` is what [`crate::sew::loops`] wrote for the sewing the
/// links come from, classified on the positions given ([`Loops::classify`]): its vertices
/// are those of the garment. The tape of a cord starts ([`Band::rest0`]) as long as its loop
/// is at the positions of `input` (D93), or as long as its cord if the garment hangs from
/// it (D192, [`hangs`]); its weight is still that of its paper.
///
/// With no loop that has a tape, the bytes are those of [`pack`].
///
/// # Errors
/// See [`PackError`]; `out` is then empty.
pub fn pack_taped(
    input: &PackInput<'_>,
    loops: &Loops,
    ws: &mut PackWorkspace,
    out: &mut Garment,
) -> Result<(), PackError> {
    let done = pack_into(input, Some(loops), None, None, ws, out);
    if done.is_err() {
        out.clear();
    }
    done
}

/// A seam pair that starts farther apart than this has no hinge across it, mm
/// ([`pack_stiffened`]): the hinge is on the four vertices of one side and of the far
/// corner, so it reads the gap as a fold, of `gap / height` radians. At rest the gap is
/// some tenths of a millimetre (a degree); the legs of a dart start a wedge apart, and the
/// hinge would close them at once instead of in the ramp of the seams (D63).
pub const SEAM_HINGE_GAP_MM: f32 = 3.0;

/// Packs a garment as it is made (M8, "rigidezza"): as [`pack_taped`], and
///
/// - **every hinge is `times` as stiff as the cloth**, the mean of `times` at the two
///   ends of its edge: one number per vertex of the garment, how many layers of cloth the
///   garment is there, as stiffness (1: the cloth alone; a seam allowance, a turned hem,
///   the tape of a zip are more). The energy of a hinge is `½·k_bend·|Σ kᵢxᵢ|²`, so the
///   square root of the factor goes into the weights [`Hinge::k`] and the solver reads a
///   stiffer hinge without knowing: the correction of the pass is
///   `−wᵢ·√s·kᵢ·√s·q / (s·Σ wⱼkⱼ² + α̃)`, that of a compliance `α̃/s`. No buffer, no pass
///   and no uniform more.
/// - **a seam has a hinge across it**, after those of the pieces: where the two ends of a
///   border edge are sewn (links with [`Link::rest1`] 0 that start within
///   [`SEAM_HINGE_GAP_MM`]) to the two ends of another border edge, or one end is shared
///   (the apex of a dart), the two triangles are a hinge like any other, each with the
///   cotangents of its own paper. It is on the two ends of the first edge (the lower pair
///   of vertices) and the two far corners. Its factor is the mean of `times` at the four
///   ends. Without it a seam is a line the cloth folds along for nothing, and the folds of
///   a garment gather there.
///
/// With every `times` 1 the hinges of the pieces are those of [`pack_taped`], to the bit,
/// and those of the seams come after them.
///
/// # Errors
/// See [`PackError`]; `out` is then empty.
pub fn pack_stiffened(
    input: &PackInput<'_>,
    loops: &Loops,
    times: &[f32],
    ws: &mut PackWorkspace,
    out: &mut Garment,
) -> Result<(), PackError> {
    pack_flounced(input, loops, times, None, ws, out)
}

/// [`pack_stiffened`] for a garment with a `flounce` sewn on, if there is one. Three things are
/// different.
///
/// **No hinge across a pair that has one end on the flounce and one on the garment.**
///
/// A seam between two pieces of a garment goes straight on from one to the other, and its hinge is
/// flat there. A flounce does not go on from what it is sewn to: its rings are turned by the seam
/// from flat to round, and it hangs from that line as it can. A hinge there would hold it out
/// like a shelf. The rings are sewn to each other as any two pieces, and have their hinges.
///
/// **The seam it hangs in is solved once more**, by a last colour of the links ([`Flounced::in_seam`]):
/// a chain of three layers does not close in one sweep.
///
/// **What is sewn together has one speed** ([`Garment::shared_speed`]).
///
/// **The two halves fall as one** ([`Garment::mirrored`]), if the garment starts as its own
/// mirror image: the waves of a flounce stand on the lobes the hem makes to carry it, and where
/// those can slide to one side they do ([`crate::mirror`]).
///
/// Without a flounce the bytes are those of [`pack_stiffened`].
///
/// # Errors
/// See [`PackError`]; `out` is then empty.
pub fn pack_flounced(
    input: &PackInput<'_>,
    loops: &Loops,
    times: &[f32],
    flounce: Option<Flounced>,
    ws: &mut PackWorkspace,
    out: &mut Garment,
) -> Result<(), PackError> {
    let done = pack_into(input, Some(loops), Some(times), flounce, ws, out);
    if done.is_err() {
        out.clear();
    }
    done
}

/// Adds to a garment already packed what the contact of cloth on cloth reads (AC-T04):
/// the triangles each vertex never touches ([`Garment::touch_skip_offsets`],
/// [`Garment::touch_skip_entries`]) and the edges with the welded classes of their ends
/// ([`Garment::edge_ends`]). Nothing else of the garment changes, to the byte. Call it
/// after [`pack`] or [`pack_taped`], which empty the three; without it the garment has no
/// contact ([`Garment::touches`]).
///
/// The welded classes are those of the links of the garment with a final rest of 0
/// ([`weld_classes`]); the rows are [`crate::touch::skip_rows`] at [`SKIP_RINGS`], to the
/// entry; the edges are every side of a triangle, once, ordered by their ends, the lower
/// first: those of [`crate::touch::Near::watch_edges`], in its order.
///
/// Allocates nothing once the workspace and the garment have held a garment as large.
///
/// # Errors
/// [`PackError::TooLarge`] if the rows have more entries than a `u32` counts; the three
/// are then empty and the rest of the garment is as it was.
pub fn pack_touch(ws: &mut PackWorkspace, garment: &mut Garment) -> Result<(), PackError> {
    let n = garment.positions.len();
    weld_classes(n, &garment.links, &mut ws.weld);
    // The rows are written into the garment they are read from: out of it meanwhile.
    let mut offsets = std::mem::take(&mut garment.touch_skip_offsets);
    let mut entries = std::mem::take(&mut garment.touch_skip_entries);
    let done = skip_rows_in(
        &garment.cloth(),
        &ws.weld,
        SKIP_RINGS,
        &mut ws.skip,
        &mut offsets,
        &mut entries,
    );
    garment.touch_skip_offsets = offsets;
    garment.touch_skip_entries = entries;
    garment.edge_ends.clear();
    if done.is_none() {
        garment.touch_skip_offsets.clear();
        garment.touch_skip_entries.clear();
        return Err(PackError::TooLarge);
    }
    // The edges of vertex `i` towards larger vertices, from the triangles round it: in
    // the order of `i`, and of the other end for one `i`, they are all the edges in order.
    for i in 0..n {
        let row = garment.vert_tri_offsets[i] as usize..garment.vert_tri_offsets[i + 1] as usize;
        let lower = count_u32(i);
        ws.ends.clear();
        for &corner in &garment.vert_tri_entries[row] {
            let (t, c) = (corner as usize / 3, corner as usize % 3);
            for other in [
                garment.indices[3 * t + (c + 1) % 3],
                garment.indices[3 * t + (c + 2) % 3],
            ] {
                if other > lower {
                    ws.ends.push(other);
                }
            }
        }
        ws.ends.sort_unstable();
        ws.ends.dedup();
        garment.edge_ends.extend(
            ws.ends
                .iter()
                .map(|&j| [lower, j, ws.weld[i], ws.weld[j as usize]]),
        );
    }
    Ok(())
}

/// A vertex index as `u32`: [`bases`] refused a garment with more.
#[allow(clippy::cast_possible_truncation)]
fn count_u32(i: usize) -> u32 {
    i as u32
}

fn pack_into(
    input: &PackInput<'_>,
    loops: Option<&Loops>,
    times: Option<&[f32]>,
    flounce: Option<Flounced>,
    ws: &mut PackWorkspace,
    out: &mut Garment,
) -> Result<(), PackError> {
    out.clear();
    bases(input, out)?;
    let n = out.vertex_base.last().map_or(0, |&n| n as usize);
    let tri_count = out.triangle_base.last().map_or(0, |&t| t as usize);
    if input.positions.len() != n {
        return Err(PackError::Length("positions"));
    }
    if times.is_some_and(|t| t.len() != n) {
        return Err(PackError::Length("times"));
    }
    if input.metric0.len().is_some_and(|len| len != tri_count) {
        return Err(PackError::Length("metric0"));
    }
    if u32::try_from(input.links.len()).is_err() {
        return Err(PackError::TooLarge);
    }
    let in_range = |l: &Link| (l.a as usize) < n && (l.b as usize) < n;
    if !input.links.iter().all(in_range) {
        return Err(PackError::Index("links"));
    }

    triangles(input, out)?;
    rows(
        n,
        out.indices.len(),
        |corner| out.indices[corner],
        &mut out.vert_tri_offsets,
        &mut out.vert_tri_entries,
        &mut ws.cursor,
    );
    vertices(input, ws, out);
    if let Some(loops) = loops {
        tapes(loops, out)?;
    }
    hinges(input, times, ws, out);
    if let Some(times) = times {
        let first = flounce.map_or(u32::MAX, |r| r.first);
        seam_hinges(input, times, first, ws, out);
        // `bases` counted the corners of the hinges of the pieces alone.
        if u32::try_from(4 * out.hinges.len()).is_err() {
            return Err(PackError::TooLarge);
        }
    }
    rows(
        n,
        4 * out.hinges.len(),
        |corner| out.hinges[corner / 4].v[corner % 4],
        &mut out.vert_hinge_offsets,
        &mut out.vert_hinge_entries,
        &mut ws.cursor,
    );

    twins(input.pieces, &out.triangle_base, &mut ws.twins);
    ws.tri_colors
        .color_twinned(
            n,
            3,
            &out.indices,
            &ws.twins,
            input.tri_order,
            input.tri_rounds,
        )
        .map_err(PackError::Triangles)?;
    out.tri_order.extend_from_slice(ws.tri_colors.order());
    out.tri_colors.extend_from_slice(ws.tri_colors.offsets());

    ws.link_vertices.clear();
    ws.link_vertices
        .extend(input.links.iter().flat_map(|l| [l.a, l.b]));
    ws.link_colors
        .color(n, 2, &ws.link_vertices, ColorOrder::Ascending, ROUNDS_NONE)
        .map_err(PackError::Links)?;
    out.link_source.extend_from_slice(ws.link_colors.order());
    out.link_colors.extend_from_slice(ws.link_colors.offsets());
    // The pieces are one after the other, and so are their triangles.
    let first = flounce.map_or(u32::MAX, |r| r.first);
    let (tris, _) = out.indices.as_chunks::<3>();
    out.own_triangles = count_u32(tris.partition_point(|t| t[0] < first));
    opened_again(input.links, first, ws, out);
    if let Some(flounce) = flounce {
        out.shared_speed = (flounce.first as usize) < n;
        if flounce.in_seam {
            seam_again(input.links, flounce.first, ws, out);
        }
        if out.shared_speed {
            // The two halves fall as one, if they start as the image of each other.
            let (places, bases) = (&out.positions, &out.vertex_base);
            crate::mirror::twins(places, bases, &out.indices, &mut out.rest, &mut ws.mirror);
        }
    }
    out.links
        .extend(out.link_source.iter().map(|&k| input.links[k as usize]));

    write_normals(
        &out.positions,
        &out.indices,
        &out.vert_tri_offsets,
        &out.vert_tri_entries,
        &mut out.normals,
    );
    Ok(())
}

/// Per triangle of the garment, its image in the other half of its piece
/// ([`SimMesh::image_from`]), or [`NO_TWIN`]. The two copies of a piece cut twice need none: they
/// have no common vertex, and first fit gives both the same colours.
fn twins(pieces: &[PackPiece<'_>], triangle_base: &[u32], out: &mut Vec<u32>) {
    out.clear();
    for (piece, &base) in pieces.iter().zip(triangle_base) {
        let (half, count) = (piece.mesh.image_from, count_u32(piece.mesh.triangles.len()));
        let on_fold = half > 0 && count == 2 * half;
        out.extend((0..count).map(|t| match t {
            _ if !on_fold => NO_TWIN,
            t if t < half => base + t + half,
            t => base + t - half,
        }));
    }
}

/// One colour of links more, solved after the others: the seam a flounce hangs in, again.
///
/// There a point of the garment is three vertices, `a` and `b` of the two pieces and `c` of the
/// flounce, and two links: `ab`, then `ac`. One sweep closes the first and then opens it again by
/// what the second moves `a`: up to half the way to `c`. The first once more, and what is left is
/// shared between the two (block Gauss–Seidel on a chain: every sweep leaves a part of the error,
/// the last link solved leaves none).
///
/// Links that share a vertex cannot be of one colour: where three pieces meet the first is in.
fn seam_again(links: &[Link], first: u32, ws: &mut PackWorkspace, out: &mut Garment) {
    let own = |v: u32| v < first;
    ws.holds.clear();
    ws.holds.resize(out.positions.len(), Holds::Nothing);
    for link in links.iter().filter(|l| own(l.a) != own(l.b)) {
        ws.holds[link.a.min(link.b) as usize] = Holds::Flounce;
    }
    let before = out.link_source.len();
    for (k, link) in (0..).zip(links) {
        let (a, b) = (link.a as usize, link.b as usize);
        #[allow(clippy::float_cmp)] // a weld ends at exactly 0, a cord does not
        let seam = link.rest1 == 0.0 && own(link.a) && own(link.b);
        let ends = [ws.holds[a], ws.holds[b]];
        if seam && ends.contains(&Holds::Flounce) && !ends.contains(&Holds::Taken) {
            (ws.holds[a], ws.holds[b]) = (Holds::Taken, Holds::Taken);
            out.link_source.push(k);
        }
    }
    if out.link_source.len() > before {
        out.link_colors.push(count_u32(out.link_source.len()));
    }
}

/// One colour of links more, solved after the others: the seam pairs that a later link opened,
/// again.
///
/// One sweep solves the links colour after colour, and a pair is left closed only if no link
/// solved after it moves one of its ends. Along a seam every vertex has one pair; not so where a
/// seam ends on something else:
///
/// - **on a gathered border**: two vertices `a` and `b` with three links, the pair `ab` and the
///   cord of each towards its own piece. The pair is closed, then each cord pulls its end back
///   along the border, away from the other: the seam is left open by what the cords had to give
///   (0.86 mm at the cuff of the shirt in silk at 54, 0.13 after);
/// - **on another seam**: where the side seams meet the seam of the waist four vertices are one
///   point, held by four pairs in a ring. The two solved first, front to back, are closed; the
///   two solved after, bodice to skirt, bring each side to the middle of its two by their
///   weights, which are not the same on the front and on the back: the first two are left open
///   by that difference of what the cloth pulls the bodice and the skirt apart (0.65 mm on the
///   dress at 38, across the waist).
///
/// Those pairs once more, as in [`seam_again`] and before the colour of that one: block
/// Gauss–Seidel on a ring leaves at every half sweep a part of the error, and the links solved
/// last none. A garment where no pair has a later link at an end gets nothing: its bytes are
/// what they were. The links of the garment only, those between vertices under `first`: what
/// holds a flounce is as it was.
///
/// The links of a colour share no vertex, so going through them from the last to the first a
/// vertex already met is one a later colour has. Links that share a vertex cannot be of one
/// colour: where three pairs meet at a vertex the one solved last of those opened is in.
fn opened_again(links: &[Link], first: u32, ws: &mut PackWorkspace, out: &mut Garment) {
    ws.holds.clear();
    ws.holds.resize(out.positions.len(), Holds::Nothing);
    let before = out.link_source.len();
    for at in (0..before).rev() {
        let k = out.link_source[at];
        let link = &links[k as usize];
        if link.a >= first || link.b >= first {
            continue;
        }
        let (a, b) = (link.a as usize, link.b as usize);
        let ends = [ws.holds[a], ws.holds[b]];
        #[allow(clippy::float_cmp)] // a weld ends at exactly 0, a cord does not
        let opened = link.rest1 == 0.0 && ends != [Holds::Nothing; 2];
        if opened && !ends.contains(&Holds::Taken) {
            (ws.holds[a], ws.holds[b]) = (Holds::Taken, Holds::Taken);
            out.link_source.push(k);
        } else {
            for end in [a, b] {
                if ws.holds[end] == Holds::Nothing {
                    ws.holds[end] = Holds::Flounce;
                }
            }
        }
    }
    if out.link_source.len() > before {
        out.link_colors.push(count_u32(out.link_source.len()));
    }
}

/// Where each piece starts, and that everything is counted in `u32`: the corners of the
/// hinges are the most, four per hinge and at most three hinges for two triangles.
fn bases(input: &PackInput<'_>, out: &mut Garment) -> Result<(), PackError> {
    vertex_bases(input.pieces, &mut out.vertex_base).ok_or(PackError::TooLarge)?;
    let mut at = 0_u32;
    out.triangle_base.push(at);
    for piece in input.pieces {
        at = u32::try_from(piece.mesh.triangles.len())
            .ok()
            .and_then(|t| at.checked_add(t))
            .ok_or(PackError::TooLarge)?;
        out.triangle_base.push(at);
    }
    if at > u32::MAX / 6 {
        return Err(PackError::TooLarge);
    }
    Ok(())
}

/// The index buffer and the rest of every triangle.
#[allow(clippy::cast_possible_truncation)] // f64 → f32 is the point
fn triangles(input: &PackInput<'_>, out: &mut Garment) -> Result<(), PackError> {
    for (piece, &base) in input.pieces.iter().zip(&out.vertex_base) {
        let uv = &piece.mesh.fabric;
        for tri in &piece.mesh.triangles {
            if tri.iter().any(|&v| v as usize >= uv.len()) {
                return Err(PackError::Index("triangles"));
            }
            let metric0 = input.metric0.at(out.tri_rest.len());
            out.indices.extend(tri.map(|v| base + v));
            let p0 = uv[tri[0] as usize];
            let e1 = uv[tri[1] as usize] - p0;
            let e2 = uv[tri[2] as usize] - p0;
            // [e1 e2]⁻¹ = 1/det · [[e2.v, −e2.u], [−e1.v, e1.u]]; the area is |det| / 2.
            let det = e1.perp_dot(e2);
            out.tri_rest.push(if det.abs() < 2.0 * REST_AREA_MIN_MM2 {
                TriRest {
                    inv: [0.0; 4],
                    metric0,
                    inv_area: 0.0,
                }
            } else {
                let inv = [e2.y / det, -e2.x / det, -e1.y / det, e1.x / det];
                TriRest {
                    inv: inv.map(|x| x as f32),
                    metric0,
                    inv_area: (2.0 / det.abs()) as f32,
                }
            });
        }
    }
    Ok(())
}

/// The table vertex → corners of constraints: `vertex_of(corner)` for `corners` corners.
/// A counting sort, so the corners of a row are increasing.
#[allow(clippy::cast_possible_truncation)] // corners are counted in u32 by `bases`
fn rows(
    vertex_count: usize,
    corners: usize,
    vertex_of: impl Fn(usize) -> u32,
    offsets: &mut Vec<u32>,
    entries: &mut Vec<u32>,
    cursor: &mut Vec<u32>,
) {
    offsets.clear();
    offsets.resize(vertex_count + 1, 0);
    for corner in 0..corners {
        offsets[vertex_of(corner) as usize + 1] += 1;
    }
    for i in 0..vertex_count {
        offsets[i + 1] += offsets[i];
    }
    cursor.clear();
    cursor.extend_from_slice(&offsets[..vertex_count]);
    entries.clear();
    entries.resize(corners, 0);
    for corner in 0..corners {
        let slot = &mut cursor[vertex_of(corner) as usize];
        entries[*slot as usize] = corner as u32;
        *slot += 1;
    }
}

/// Positions with the inverse nodal areas, and the rest buffer.
#[allow(clippy::cast_possible_truncation)] // f64 → f32 is the point
fn vertices(input: &PackInput<'_>, ws: &mut PackWorkspace, out: &mut Garment) {
    let n = input.positions.len();
    // A third of each triangle to each of its vertices, summed in the order of the
    // triangles; the area is the one the solver has, back from `inv_area`.
    ws.area.clear();
    ws.area.resize(n, 0.0);
    for (tri, rest) in out.indices.as_chunks::<3>().0.iter().zip(&out.tri_rest) {
        if rest.inv_area > 0.0 {
            let third = 1.0 / (3.0 * f64::from(rest.inv_area));
            for &v in tri {
                ws.area[v as usize] += third;
            }
        }
    }
    out.positions
        .extend(ws.area.iter().enumerate().map(|(i, &a)| {
            let w = if a > 0.0 { (1.0 / a) as f32 } else { 0.0 };
            input.positions.at(i).extend(w).to_array()
        }));
    for piece in input.pieces {
        out.rest
            .extend(piece.mesh.fabric.iter().map(|uv| RestVertex {
                uv: [uv.x as f32, uv.y as f32],
                piece: piece.piece,
                twin: crate::mirror::ALONE,
            }));
    }
}

/// The tapes of the loops that have one, and the weight of the high ones: after the nodal
/// areas, once.
fn tapes(loops: &Loops, out: &mut Garment) -> Result<(), PackError> {
    if loops.class.len() != loops.bands.len() || loops.cosine.len() != loops.bands.len() {
        return Err(PackError::Length("loops"));
    }
    let n = out.positions.len();
    for ((band, class), &cosine) in loops.bands.iter().zip(&loops.class).zip(&loops.cosine) {
        if !class.taped() {
            continue;
        }
        let first = band.first as usize;
        let ring = first
            .checked_add(band.count as usize)
            .and_then(|end| loops.vertices.get(first..end))
            .ok_or(PackError::Length("loops"))?;
        if ring.iter().any(|v| (v & !BAND_JUMP) as usize >= n) {
            return Err(PackError::Index("loops"));
        }
        let first = u32::try_from(out.band_vertices.len()).map_err(|_| PackError::TooLarge)?;
        // The tape of a cord starts as long as its loop starts (D93), as its pieces of
        // cord do (`Sewing::set_start`): a tape that started from the paper would be
        // slack by all that the edge was opened by while the ramp runs, and hold nothing.
        // Not the tape of a cord the garment hangs from (D192): it is as long as its cord
        // at once.
        let rest0 = match class {
            LoopClass::Cord if hangs(*class, cosine) => band.rest1,
            LoopClass::Cord => posed_mm(ring, &out.positions),
            _ => band.rest0,
        };
        out.bands.push(Band {
            first,
            rest0,
            ..*band
        });
        out.band_vertices.extend_from_slice(ring);
        if hangs(*class, cosine) {
            // The edge of the loop, as long as it is on the paper: `band_areas` gives
            // every vertex its share and `inv_area_with` adds it under the inverse. A
            // cord weighs as long as its paper too: the cloth gathered on it is all there.
            band_areas(ring, band.rest0, BAND_CLOTH_MM, |v, mm2| {
                out.positions[v][3] = inv_area_with(out.positions[v][3], mm2);
            });
        }
    }
    Ok(())
}

/// How long a loop is where the garment starts, mm: its sides one after the other, the
/// seams it crosses left out, summed as [`crate::cpu::bands`] sums them.
fn posed_mm(ring: &[u32], positions: &[[f32; 4]]) -> f32 {
    let at = |k: usize| {
        let [x, y, z, _] = positions[(ring[k % ring.len()] & !BAND_JUMP) as usize];
        Vec3::new(x, y, z)
    };
    (0..ring.len())
        .filter(|&k| ring[k] & BAND_JUMP == 0)
        .map(|k| at(k).distance(at(k + 1)))
        .sum()
}

/// Whether the garment hangs from a taped loop: the cosine decides, not the class (D90,
/// completing D83). A high loop by definition; a cord when the cloth hangs under it as
/// under a waist (a gathered waist, an elastic), and not when the cloth is over it (the
/// gathered bottom of a sleeve, −0.76).
///
/// Such a loop has the weight of a finished edge (D83, D90), and its tape presses from the
/// first step of the fall (D192). What holds a waist where it is put is the friction of
/// the skin under the pressure of its tape, and the tape presses only by what the loop is
/// longer than it. A high loop starts on the working surface, some 10 mm longer than its
/// paper, so its tape presses at once. The tape of a gathered waist started as long as the
/// loop was posed (D93) and came in to its cord along the ramp, a ninetieth of those 10 mm
/// a step: for the first steps it pressed nothing, the waist slid, and it stopped where
/// the body is as wide as the loop, 9 to 42 mm lower on the guided skirt. A millimetre of
/// tape less than the loop at the first step is enough to hold it (measured: 1.1 holds,
/// 0.5 does not); the cord's length gives the 10 of a high loop.
fn hangs(class: LoopClass, cosine: f64) -> bool {
    match class {
        LoopClass::High => true,
        LoopClass::Cord => cosine >= HIGH_COSINE,
        LoopClass::Bare => false,
    }
}

/// The hinges, piece by piece and vertex by vertex: the sides of the triangles of vertex
/// `i` towards larger vertices `j`, sorted by `j` and then by the opposite vertex, give the
/// edges `(i, j)` in order with their triangles next to each other. An edge with one
/// triangle is on the border; one with more than two gives the hinge of its first two.
///
/// The weights are those of [`crate::cpu::hinges_from_uv`], which says why, in `f64` from
/// the fabric coordinates of the piece.
///
/// With `times` ([`pack_stiffened`]) each hinge is as many times as stiff as the mean of
/// the two ends of its edge says, and the sides with one triangle are kept in
/// `ws.border`, in order, for [`seam_hinges`].
#[allow(clippy::cast_possible_truncation, clippy::many_single_char_names)]
fn hinges(input: &PackInput<'_>, times: Option<&[f32]>, ws: &mut PackWorkspace, out: &mut Garment) {
    ws.border.clear();
    for (piece, &base) in input.pieces.iter().zip(&out.vertex_base) {
        let uv = &piece.mesh.fabric;
        for i in base..base + uv.len() as u32 {
            let row = out.vert_tri_offsets[i as usize] as usize
                ..out.vert_tri_offsets[i as usize + 1] as usize;
            ws.sides.clear();
            for &corner in &out.vert_tri_entries[row] {
                let (t, c) = (corner as usize / 3, corner as usize % 3);
                let (j, k) = (
                    out.indices[3 * t + (c + 1) % 3],
                    out.indices[3 * t + (c + 2) % 3],
                );
                if j > i {
                    ws.sides.push([j, k]);
                }
                if k > i {
                    ws.sides.push([k, j]);
                }
            }
            ws.sides.sort_unstable();
            let mut s = 0;
            while s < ws.sides.len() {
                let [j, k] = ws.sides[s];
                let Some(&[_, l]) = ws.sides.get(s + 1).filter(|next| next[0] == j) else {
                    // One triangle: the border.
                    if times.is_some() {
                        ws.border.push([i, j, k]);
                    }
                    s += 1;
                    continue;
                };
                // Skip every further triangle on this edge.
                s += 2;
                while s < ws.sides.len() && ws.sides[s][0] == j {
                    s += 1;
                }
                let [x0, x1, x2, x3] = [i, j, k, l].map(|v| uv[(v - base) as usize]);
                let stiff = times.map_or(1.0, |t| {
                    f64::midpoint(f64::from(t[i as usize]), f64::from(t[j as usize]))
                });
                if let Some(weights) = hinge_weights([x0, x1, x2], [x0, x1, x3], stiff) {
                    out.hinges.push(Hinge {
                        v: [i, j, k, l],
                        k: weights,
                    });
                }
            }
        }
    }
}

/// The weights of the hinge of two triangles on an edge, each given on its own paper with
/// the two ends of the edge first and its far corner last: those of
/// [`crate::cpu::hinges_from_uv`], `stiff` times as stiff (its square root in the
/// weights). `None` if either triangle is under [`REST_AREA_MIN_MM2`].
///
/// The cotangents of a triangle are its own, so the two need not be on the same paper: a
/// seam joins two pieces, and its hinge is flat where the cloth goes straight on from one
/// to the other.
#[allow(clippy::cast_possible_truncation)] // f64 → f32 is the point
fn hinge_weights(
    [x0, x1, x2]: [DVec2; 3],
    [y0, y1, y3]: [DVec2; 3],
    stiff: f64,
) -> Option<[f32; 4]> {
    let cot = |at: DVec2, p: DVec2, q: DVec2| {
        let (a, b) = (p - at, q - at);
        a.dot(b) / a.perp_dot(b).abs()
    };
    let (area0, area1) = (
        0.5 * (x1 - x0).perp_dot(x2 - x0).abs(),
        0.5 * (y1 - y0).perp_dot(y3 - y0).abs(),
    );
    if area0 < REST_AREA_MIN_MM2 || area1 < REST_AREA_MIN_MM2 {
        return None;
    }
    let (c02, c03) = (cot(x0, x1, x2), cot(y0, y1, y3));
    let (c12, c13) = (cot(x1, x0, x2), cot(y1, y0, y3));
    let scale = (stiff / (area0 + area1)).sqrt();
    let k1 = ((c02 + c03) * scale) as f32;
    let k2 = (-(c02 + c12) * scale) as f32;
    let k3 = (-(c03 + c13) * scale) as f32;
    Some([-(k1 + k2 + k3), k1, k2, k3])
}

/// The hinges across the seams ([`pack_stiffened`]), after those of the pieces: for every
/// border edge `(i, j)` of `ws.border`, in order, and every other border edge `(i2, j2)`
/// with `i` sewn to `i2` (or the same vertex) and `j` to `j2` (or the same), the hinge
/// of their two triangles. None across a pair that sews on the flounce ([`pack_flounced`]).
///
/// It is two hinges of half the stiffness, one on `i`, `j` and one on `i2`, `j2`, both with the two
/// far corners. In a closed seam the two edges are one and so the two are the one hinge; but the
/// solver leaves a seam open by some hundredths of a millimetre, and a hinge on one edge pulls that
/// side of the seam alone. On the edge of the first piece, as it was, that is the outer ring at one
/// joint of a flounce and the middle one at the other, and always the same back at the centre back:
/// the two sides of the body started apart there, and the waves of a flounce grew from it.
fn seam_hinges(
    input: &PackInput<'_>,
    times: &[f32],
    flounce_first: u32,
    ws: &mut PackWorkspace,
    out: &mut Garment,
) {
    ws.sewn_to.clear();
    for link in input.links {
        let sews_on = (link.a >= flounce_first) != (link.b >= flounce_first);
        if link.rest1 == 0.0 && link.rest0 <= SEAM_HINGE_GAP_MM && link.a != link.b && !sews_on {
            ws.sewn_to.push([link.a, link.b]);
            ws.sewn_to.push([link.b, link.a]);
        }
    }
    ws.sewn_to.sort_unstable();
    ws.sewn_to.dedup();
    let (border, sewn_to) = (&ws.border, &ws.sewn_to);
    // What `v` is sewn to, and `v` itself last.
    let ends_of = |v: u32| {
        let first = sewn_to.partition_point(|s| s[0] < v);
        sewn_to[first..]
            .iter()
            .take_while(move |s| s[0] == v)
            .map(|s| s[1])
            .chain(std::iter::once(v))
    };
    // The piece of a vertex, for its place on the paper.
    let paper = |v: u32| {
        let piece = out.vertex_base.partition_point(|&base| base <= v) - 1;
        input.pieces[piece].mesh.fabric[(v - out.vertex_base[piece]) as usize]
    };
    for &[i, j, k] in border {
        for i2 in ends_of(i) {
            for j2 in ends_of(j) {
                let other = [i2.min(j2), i2.max(j2)];
                // Each pair of edges from both, half each; never an edge with itself.
                if other == [i, j] {
                    continue;
                }
                let at = border.partition_point(|b| [b[0], b[1]] < other);
                let Some(&[_, _, l]) = border.get(at).filter(|b| [b[0], b[1]] == other) else {
                    continue;
                };
                // A triangle sewn to itself (two of its sides, at a corner) is no hinge.
                if l == i || l == j || l == k {
                    continue;
                }
                let stiff = 0.5
                    * 0.25
                    * [i, j, i2, j2]
                        .iter()
                        .map(|&v| f64::from(times[v as usize]))
                        .sum::<f64>();
                let near = [paper(i), paper(j), paper(k)];
                let far = [paper(i2), paper(j2), paper(l)];
                if let Some(weights) = hinge_weights(near, far, stiff) {
                    out.hinges.push(Hinge {
                        v: [i, j, k, l],
                        k: weights,
                    });
                }
            }
        }
    }
}

/// The normals of the vertices at `positions`, in `f32` as a shader computes them: for each
/// vertex the sum, over the corners of its row of `vert_tris` in order, of
/// `(p1 − p0) × (p2 − p0)` of the triangle of the corner (its three vertices in the order
/// of `indices`: twice its area along its normal, so large triangles weigh more), then
/// normalised. Counter-clockwise triangles seen from the right side give normals towards
/// the right side. A vertex with no triangle, or with triangles that cancel, gets
/// [`NORMAL_FALLBACK`]; `w` is 0.
///
/// The reference of the compute pass of M4-T10.
///
/// # Panics
/// If the table is not that of `indices` over `positions`.
pub fn write_normals(
    positions: &[[f32; 4]],
    indices: &[u32],
    vert_tri_offsets: &[u32],
    vert_tri_entries: &[u32],
    out: &mut Vec<[f32; 4]>,
) {
    let at = |v: u32| {
        let [x, y, z, _] = positions[v as usize];
        Vec3::new(x, y, z)
    };
    out.clear();
    out.extend((0..positions.len()).map(|i| {
        let row = vert_tri_offsets[i] as usize..vert_tri_offsets[i + 1] as usize;
        let mut sum = Vec3::ZERO;
        for &corner in &vert_tri_entries[row] {
            let t = corner as usize / 3;
            let p0 = at(indices[3 * t]);
            sum += (at(indices[3 * t + 1]) - p0).cross(at(indices[3 * t + 2]) - p0);
        }
        let len = sum.length();
        if len > NORMAL_FLOOR_MM2 {
            (sum / len).extend(0.0).to_array()
        } else {
            NORMAL_FALLBACK
        }
    }));
}
