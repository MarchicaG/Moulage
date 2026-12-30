//! The contact of cloth on cloth in compute shaders (AC-T05, AC-T06; AC-D12, AC-D16): the
//! lists of what is near every vertex and every edge, made again every few substeps, and
//! the three passes of every substep that keep two layers a thickness apart.
//!
//! The specification is the oracle on the CPU, [`crate::touch`] with
//! [`TouchTuning::GPU`](crate::touch::TouchTuning::GPU): variant V3 of the plan (a vertex
//! against a triangle with the reaction on the triangle, an edge against an edge) with the
//! ends of the edges, what is scattered summed in fixed point.
//!
//! # Dispatches
//! A refresh of the lists, [`REFRESH_DISPATCHES`], before the first pass of a substep:
//!
//! | Dispatch | Shader, entry point | Storage buffers | Invocation |
//! | --- | --- | --- | --- |
//! | items | `touch_items.wgsl`, `items_main` | `pos`, `indices`, `edge_ends`, `items`, `cells`, `balls` (6) | triangle, then edge |
//! | count | `cells.wgsl`, `cells_count` | `items`, `cells` (2) | item |
//! | scan, three dispatches | `cells.wgsl`, `cells_scan_blocks`, `cells_scan_totals`, `cells_add_offsets` | `cells`, `block_sums` (2) | bucket, once, bucket |
//! | fill | `cells.wgsl`, `cells_fill` | `items`, `cells`, `cell_items` (3) | item |
//! | sorted | `touch_sorted.wgsl`, `sorted_main` | `cell_items`, `balls`, `sorted` (3) | item |
//! | near | `touch.wgsl`, `near_main` | `pos`, `indices`, `near`, `cells`, `cell_items`, `sorted`, `skip_offsets`, `skip_entries` (8) | vertex |
//! | near edges | `touch_edges.wgsl`, `near_edges_main` | `pos`, `edge_ends`, `edge_near`, `cells`, `cell_items`, `items`, `sorted` (7) | edge |
//!
//! Those nine make the lists. Round them, three more of `touch_moved.wgsl` (`pos`, and two
//! buffers of the bindings' own, 3) say whether they run at all (AC-T08): before them
//! `force_main` (new lists, [`Touch::encode_refresh`]) or `moved_main`
//! ([`Touch::encode_refresh_if_moved`]: a vertex is farther than [`TOUCH_MOVED_MM`] from
//! where the lists last saw it) opens a gate, after them `keep_main` keeps the positions
//! and `close_main` shuts it. In the second case the nine are indirect dispatches that
//! read their workgroups from the gate, zero while it is shut: a garment that hangs still
//! pays three small dispatches and no list. The step asks every
//! [`Touching::refresh`](crate::gpu::solver::Touching::refresh) substeps, when the oracle
//! makes its lists: nothing is read back, and the same garment makes the same lists at the
//! same substeps on the same adapter.
//!
//! The contact, [`TOUCH_DISPATCHES`], in every substep between the tapes and the skin:
//!
//! | Dispatch | Shader, entry point | Storage buffers | Invocation |
//! | --- | --- | --- | --- |
//! | touch | `touch.wgsl`, `touch_main` | `pos`, `disp`, `indices`, `near`, `delta`, `push` (6) | vertex |
//! | touch edges | `touch_edges.wgsl`, `touch_edges_main` | `pos`, `disp`, `edge_ends`, `edge_near`, `push` (5) | edge |
//! | apply | `apply_touch.wgsl`, `apply_touch_main` | `pos`, `disp`, `delta`, `push` (4) | vertex |
//!
//! And at the end of the substep, after the skin and before the velocity,
//! [`SETTLE_DISPATCHES`] ([`Touch::encode_settle`]): `settle_main` of `apply_touch.wgsl`
//! on the same bind group, per vertex, reads `delta` and writes `disp`. The contact gives
//! back no speed ([`touch::settled`](crate::touch::settled)).
//!
//! That is what [`TOUCH_PASSES`](crate::pack::TOUCH_PASSES) says each binds: eight at most.
//!
//! # The table
//! One hash table of two sections of the same size, a power of two
//! ([`TouchCounts::section`]): the triangles in the first, in the cell of their centroid,
//! the edges in the second, in the cell of their middle. The rows do not depend on the
//! table, nor on the hash, nor on the order inside a bucket ([`crate::touch`], "The list"):
//! they are ordered by (distance, index).
//!
//! The cells of a row along x are side by side in the table, and those of the edges are half as large as
//! the oracle's (`CELL_SPLIT`): a row of the lists reads 9 or 25 stretches of items and not 27
//! cells. It walks them all in one loop and looks in another at what the balls do not turn
//! away: invocations that go in step wait for one another at the end of every loop, and nested
//! they waited at every cell. On the trousers at 54 the rows of the edges take 210 µs
//! instead of 395, those of the vertices 65 instead of 124 (Apple M6), with the same bytes.
//!
//! # What changes when
//! - [`Touch::new`], once per device: the sixteen pipelines and their layouts.
//! - [`Touch::bind`], whenever a buffer is made anew or the garment changes: the bind
//!   groups, what a dispatch covers, and the two buffers of the gate (new bindings have
//!   never seen the garment: their first refresh makes the lists).
//! - [`write_block`], whenever the garment or the fabric changes: the two small uniform
//!   blocks.
//! - [`clear`], at every new garment and whenever it is put on again: empty lists, so that
//!   no side is remembered (AC-D2), and nothing scattered.
//! - [`Touch::encode_refresh`], [`Touch::encode_refresh_if_moved`],
//!   [`Touch::encode_touch`], in a step
//!   ([`Solver::encode_touching`](crate::gpu::solver::Solver::encode_touching)): they
//!   record dispatches in a compute pass that is open and create nothing.
//!
//! Nothing here owns a buffer but [`TouchBindings`]: the gate, the positions of the last
//! refresh, and the balls round the items (the centre and the radius of a triangle, the middle and
//! half the length of an edge), as the items write them and in the order of the buckets: a
//! row turns most of a bucket away on that one load, side by side in memory, and opens the
//! triangle or the edge of the few that are left.
//!
//! # Numbers
//! The lists hold indices and one bit, but they are decided by distances in `f32`: the
//! order of a row, who is left out of a full one, the side. On a lattice many of those
//! distances are equal, and a backend that joins a product and a sum into one operation
//! (Metal does, with its fast mathematics, which `wgpu` leaves on) or divides by
//! multiplying by a reciprocal gives them a last bit of its own: measured, the rows of the
//! edges of the scenes of the plan differed from the oracle in 1 to 3 in 100 (the same
//! edges in another order, and now and then another edge last in a full row). So the
//! shaders can compute what decides a row one operation at a time, in the order of the
//! oracle (`ex`, `dot_e`, `cross_e` of `touch.wgsl` and `touch_edges.wgsl`), and divide to
//! the nearest (`div_e`): with that the rows are those of the oracle to the bit on every
//! scene (`tests/gpu_near.rs`) and on the dress (`mou-core`, `tests/gpu_touch_abito.rs`).
//! The square root is the backend's: it decides no row. A quick test with room to spare
//! leaves out most of what the cells hold before any of that is computed.
//!
//! That is [`Touch::exact`], which is how the lists were shown to be right. The lists of
//! the product ([`Touch::new`], AC-T08) round as the backend does, a quarter cheaper to
//! make (0.9 ms against 1.2 on the dress): they are the same bytes at every run on one
//! adapter, and differ from the oracle's where two distances are a rounding apart, in
//! under a quarter of the rows of the edges for their order and under 2 in 100 for who is
//! in them (`tests/gpu_near.rs`, where the tolerance is declared).
//!
//! The passes of a substep decide no row and round as the backend does: that is half their
//! cost (measured on the dress, 0.8 ms a step against 1.8). They are the oracle within the
//! tolerance of the solver (`tests/gpu_touch.rs`); the side they write for a pair that is
//! side by side in one flat sheet, the sign of a number that is zero but for its rounding,
//! may be the other one.

use std::num::NonZeroU64;

use wgpu::util::DeviceExt as _;

use bytemuck::{Pod, Zeroable};

use crate::cpu::{Cloth, Fabric};
use crate::gpu::cells::{BLOCK, CellsParams, MAX_ITEMS, MAX_TABLE, PARAMS_BYTES};
use crate::gpu::normals::{MAX_VERTICES, U32_BYTES, VEC4_BYTES, sized, storage, whole};
use crate::gpu::solver::WORKGROUP_SIZE;
use crate::pack::Garment;
use crate::touch::{
    TOUCH_NONE, TOUCH_SLOTS, TouchUniforms, cell_of_garment, rest_edge_max, rest_radius_max,
};

/// Dispatches of a refresh of the lists.
pub const REFRESH_DISPATCHES: u32 = 12;

/// The dispatches of a refresh that make the lists: the others open and close its gate.
const LIST_DISPATCHES: usize = 9;

/// How far a vertex may go from where the lists last saw it before they are made again,
/// mm ([`Touch::encode_refresh_if_moved`]).
///
/// A pair that is in no row was farther than the reach when the lists were made, and
/// touches at the thickness: with every vertex within `m` of where it was, the two have
/// come nearer by `2 m` at most, so `m` under `(reach − thickness) / 2` = 5 mm loses no
/// contact while the rows have room. The rows of the edges are full at places: on the
/// dress the nearest edge left out of a full row was 6.6 mm away (AC-T03d), which asks for
/// `2 m` under 4.6 mm if the two were to run at each other.
///
/// They do not: two neighbouring layers move together. At 2 mm the lists were made again
/// at nearly every look of the first second of a fall, two or three times a step. At 4 mm
/// the nearest pair that is in no row, over the first 90 steps of nine garments and with
/// the lists as old as they get, is 3.84 mm apart, the same as at 2 mm: nearly twice the
/// thickness (measured on 2026-12-23). The oracle, which makes its lists every ten substeps whatever moves, lets
/// a vertex go 9 mm between two refreshes in the first step of a fall.
pub const TOUCH_MOVED_MM: f32 = 4.0;

/// Words of the gate before its records, and bytes of the whole
/// (`touch_moved.wgsl`).
const GATE_RECORDS: usize = 12;
const GATE_WORDS: usize = GATE_RECORDS + 3 * LIST_DISPATCHES;
const GATE_BYTES: u64 = GATE_WORDS as u64 * U32_BYTES;

/// Dispatches of the contact in a substep.
pub const TOUCH_DISPATCHES: u32 = 3;
/// Dispatches of [`Touch::encode_settle`], at the end of every substep with the contact.
pub const SETTLE_DISPATCHES: u32 = 1;

/// Bytes of the uniform block of the contact ([`TouchBlock`]).
pub const BLOCK_BYTES: u64 = 48;

/// Bytes of a row of a list: [`TOUCH_SLOTS`] entries.
pub const ROW_BYTES: u64 = TOUCH_SLOTS as u64 * U32_BYTES;

/// Bytes of an element of `push`: eight `i32`, the sum of the corrections and that of their
/// weights, the sum of the parts that are no speed ([`touch::spare`](crate::touch::spare))
/// and a word unused.
pub const PUSH_BYTES: u64 = 32;

/// Bytes of an element of `edge_ends` and of `items`.
const ITEM_BYTES: u64 = 16;

/// The sizes of the contact of one garment: what the buffers hold and the dispatches cover.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TouchCounts {
    pub vertices: u32,
    pub triangles: u32,
    pub edges: u32,
    /// Buckets of each of the two sections of the hash table: a power of two.
    pub section: u32,
}

impl TouchCounts {
    /// The sizes for `garment`, with sections of the first power of two that is at least
    /// twice the triangles and twice the edges (AC-D5).
    ///
    /// # Errors
    /// [`TouchError::NoLists`] if the garment was packed without
    /// [`pack_touch`](crate::pack::pack_touch); [`TouchError::TooLarge`] past what a
    /// dispatch or the table covers.
    pub fn of(garment: &Garment) -> Result<Self, TouchError> {
        if !garment.touches() {
            return Err(TouchError::NoLists);
        }
        let count = |n: usize| u32::try_from(n).map_err(|_| TouchError::TooLarge);
        let triangles = count(garment.triangle_count())?;
        let edges = count(garment.edge_ends.len())?;
        let section = triangles
            .max(edges)
            .checked_mul(2)
            .and_then(u32::checked_next_power_of_two)
            .ok_or(TouchError::TooLarge)?;
        Self {
            vertices: count(garment.vertex_count())?,
            triangles,
            edges,
            section: section.max(1),
        }
        .checked()
    }

    /// The same garment with sections of `section` buckets, a power of two: the lists do
    /// not depend on it (the tests run a table of two buckets).
    ///
    /// # Errors
    /// [`TouchError::TooLarge`] if `section` is not a power of two the table covers.
    pub fn with_section(self, section: u32) -> Result<Self, TouchError> {
        Self { section, ..self }.checked()
    }

    fn checked(self) -> Result<Self, TouchError> {
        let table = self.section.checked_mul(2);
        if self.vertices == 0 || self.triangles == 0 {
            return Err(TouchError::NoLists);
        }
        if !self.section.is_power_of_two()
            || table.is_none_or(|t| t > MAX_TABLE)
            || self.vertices > MAX_VERTICES
            || self
                .triangles
                .checked_add(self.edges)
                .is_none_or(|items| items > MAX_ITEMS.min(MAX_VERTICES))
        {
            return Err(TouchError::TooLarge);
        }
        Ok(self)
    }

    /// Triangles and edges: the items of the table.
    pub fn items(&self) -> u32 {
        self.triangles + self.edges
    }

    /// Buckets of the whole table.
    pub fn table(&self) -> u32 {
        2 * self.section
    }

    /// Blocks of the prefix sum of the table.
    pub fn blocks(&self) -> u32 {
        self.table().div_ceil(BLOCK)
    }

    /// Bytes `near` holds: a row per vertex.
    pub fn near_bytes(&self) -> u64 {
        u64::from(self.vertices) * ROW_BYTES
    }

    /// Bytes `edge_near` holds: a row per edge (one, unread, for a garment with no edge).
    pub fn edge_near_bytes(&self) -> u64 {
        u64::from(self.edges.max(1)) * ROW_BYTES
    }

    /// Bytes `push` holds.
    pub fn push_bytes(&self) -> u64 {
        u64::from(self.vertices) * PUSH_BYTES
    }

    /// Bytes `items` holds.
    pub fn items_bytes(&self) -> u64 {
        u64::from(self.items()) * ITEM_BYTES
    }

    /// Bytes `cells` holds: a word per bucket and one more.
    pub fn cells_bytes(&self) -> u64 {
        (u64::from(self.table()) + 1) * U32_BYTES
    }

    /// Bytes `cell_items` holds.
    pub fn cell_items_bytes(&self) -> u64 {
        u64::from(self.items()) * U32_BYTES
    }

    /// Bytes `block_sums` holds.
    pub fn block_sums_bytes(&self) -> u64 {
        u64::from(self.blocks()) * U32_BYTES
    }

    /// Bytes of everything the contact adds to the buffers of the solver for this garment,
    /// the lists of the packing too ([`Garment::touch_bytes`]).
    pub fn bytes(&self, garment: &Garment) -> u64 {
        let packed: usize = garment.touch_bytes().all().iter().map(|b| b.len()).sum();
        self.near_bytes()
            + self.edge_near_bytes()
            + self.push_bytes()
            + self.items_bytes()
            + self.cells_bytes()
            + self.cell_items_bytes()
            + self.block_sums_bytes()
            // The positions of the last refresh, its gate and the balls round the items,
            // in their order and in that of the buckets, which the bindings own.
            + u64::from(self.vertices) * VEC4_BYTES
            + GATE_BYTES
            + 2 * u64::from(self.items().max(1)) * VEC4_BYTES
            + packed as u64
    }
}

/// The workgroups of the nine dispatches that make the lists, in their order.
fn list_workgroups(counts: &TouchCounts) -> [u32; LIST_DISPATCHES] {
    let items = counts.items();
    [
        // The items, and the buckets to zero.
        items.max(counts.table()).div_ceil(WORKGROUP_SIZE),
        items.div_ceil(BLOCK),
        counts.blocks(),
        1,
        counts.blocks(),
        items.div_ceil(BLOCK),
        items.max(1).div_ceil(WORKGROUP_SIZE),
        counts.vertices.div_ceil(WORKGROUP_SIZE),
        // A garment with no edge still records its dispatch: one workgroup that returns.
        counts.edges.max(1).div_ceil(WORKGROUP_SIZE),
    ]
}

/// The uniform block of the passes of the contact, [`BLOCK_BYTES`]: `Touch` of the
/// shaders. Written when the garment or the fabric changes.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct TouchBlock {
    /// Distance kept between two layers, mm.
    pub thickness: f32,
    /// Coulomb friction of cloth on cloth.
    pub friction: f32,
    /// A triangle or an edge farther than this is in no row, mm.
    pub reach: f32,
    /// Side of a cell of the triangles, mm.
    pub cell: f32,
    /// Side of a cell of the edges, mm.
    pub edge_cell: f32,
    /// Buckets of a section of the table less one.
    pub mask: u32,
    /// Entries of a row in use, at most [`TOUCH_SLOTS`].
    pub slots: u32,
    pub triangles: u32,
    pub edges: u32,
    /// Always 0, read by the shaders (`zero`): they mix it into the result of every
    /// operation that decides a row when the lists round as the oracle's, so that no
    /// compiler joins two of them (see the module, "Numbers").
    zero: u32,
    /// [`TOUCH_MOVED_MM`].
    moved: f32,
    pad: u32,
}

impl TouchBlock {
    /// The block of a garment whose contact is `uniforms` on the CPU
    /// ([`TouchUniforms::new`]: thickness, friction, reach, the cell of the triangles and
    /// the slots; its mask is not read, the table here is [`TouchCounts::section`]), with
    /// cells of `edge_cell` mm for the edges.
    pub fn new(uniforms: &TouchUniforms, edge_cell: f32, counts: &TouchCounts) -> Self {
        Self {
            thickness: uniforms.thickness,
            friction: uniforms.friction,
            reach: uniforms.reach,
            cell: uniforms.cell,
            edge_cell,
            mask: counts.section - 1,
            slots: uniforms.slots,
            triangles: counts.triangles,
            edges: counts.edges,
            zero: 0,
            moved: TOUCH_MOVED_MM,
            pad: 0,
        }
    }

    /// The block of `garment` in `fabric`, as decided ([`TouchUniforms::new`]); the cell of
    /// the edges is the reach plus [`TOUCH_CELL_SLACK`](crate::touch::TOUCH_CELL_SLACK) times the
    /// longest edge on the paper, as the oracle has it. The triangles of a flounce have a smaller slack
    /// ([`cell_of_garment`]). It reads every triangle: not in the frame.
    pub fn of(fabric: &Fabric, garment: &Garment, counts: &TouchCounts) -> Self {
        let cloth = garment.cloth();
        let mut uniforms = TouchUniforms::new(fabric, &cloth);
        let own = garment.own_triangles as usize;
        let [garment, flounce] = [&cloth.tri_rest[..own], &cloth.tri_rest[own..]]
            .map(|tri_rest| Cloth { tri_rest, ..cloth });
        uniforms.cell = cell_of_garment(rest_radius_max(&garment), rest_radius_max(&flounce));
        let edge_cell = cell_of_garment(rest_edge_max(&garment), rest_edge_max(&flounce));
        Self::new(&uniforms, edge_cell, counts)
    }
}

/// The buffers of the contact. Those of the solver ([`SolverBuffers`]) are the same
/// buffers; the others are made by whoever owns the state, as large as [`TouchCounts`]
/// says at least. All need `STORAGE` but the two uniform blocks
/// ([`UNIFORM_USAGES`](crate::gpu::solver::UNIFORM_USAGES)); `near`, `edge_near` and `push`
/// need `COPY_DST` too ([`clear`]).
///
/// [`SolverBuffers`]: crate::gpu::solver::SolverBuffers
#[derive(Clone, Copy, Debug)]
pub struct TouchBuffers<'a> {
    /// Of the solver: `vec4<f32>` per vertex.
    pub positions: &'a wgpu::Buffer,
    pub disp: &'a wgpu::Buffer,
    pub delta: &'a wgpu::Buffer,
    /// Of the solver: three `u32` per triangle.
    pub indices: &'a wgpu::Buffer,
    /// [`Garment::touch_skip_offsets`]: `vertices + 1` `u32`.
    pub skip_offsets: &'a wgpu::Buffer,
    /// [`Garment::touch_skip_entries`]; one element of padding if the garment has none.
    pub skip_entries: &'a wgpu::Buffer,
    /// [`Garment::edge_ends`]: four `u32` per edge.
    pub edge_ends: &'a wgpu::Buffer,
    /// [`TouchCounts::near_bytes`]: the triangles near every vertex.
    pub near: &'a wgpu::Buffer,
    /// [`TouchCounts::edge_near_bytes`]: the edges near every edge.
    pub edge_near: &'a wgpu::Buffer,
    /// [`TouchCounts::push_bytes`]: what the contacts scatter, and in the last `i32` of a vertex
    /// the load it had. Between two substeps the sums are zero and the load stays (D184).
    pub push: &'a wgpu::Buffer,
    /// [`TouchCounts::items_bytes`]: scratch of a refresh.
    pub items: &'a wgpu::Buffer,
    /// [`TouchCounts::cells_bytes`]: the table.
    pub cells: &'a wgpu::Buffer,
    /// [`TouchCounts::cell_items_bytes`].
    pub cell_items: &'a wgpu::Buffer,
    /// [`TouchCounts::block_sums_bytes`].
    pub block_sums: &'a wgpu::Buffer,
    /// [`BLOCK_BYTES`], written by [`write_block`].
    pub block: &'a wgpu::Buffer,
    /// [`PARAMS_BYTES`], written by [`write_block`].
    pub params: &'a wgpu::Buffer,
}

/// Why the contact cannot run a garment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TouchError {
    /// The garment has no lists of the contact ([`pack_touch`](crate::pack::pack_touch)),
    /// or no triangle.
    NoLists,
    /// More vertices, items or buckets than a dispatch covers.
    TooLarge,
    /// A buffer is shorter than [`TouchCounts`] says.
    BufferTooSmall,
}

impl std::fmt::Display for TouchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::NoLists => "the garment was packed without the lists of the contact",
            Self::TooLarge => "more vertices, edges or buckets than one dispatch covers",
            Self::BufferTooSmall => "a buffer is shorter than the contact reads",
        })
    }
}

impl std::error::Error for TouchError {}

/// The pipelines of the contact; one set per device.
#[derive(Debug)]
pub struct Touch {
    items: Stage,
    table: Table,
    sorted: Stage,
    near: Stage,
    near_edges: Stage,
    vertices: Stage,
    edges: Stage,
    apply: Stage,
    /// `settle_main`, on the layout and the bind group of `apply`.
    settle: wgpu::ComputePipeline,
    gate: Gate,
}

/// The four entry points of `touch_moved.wgsl`, on one layout.
#[derive(Debug)]
struct Gate {
    layout: wgpu::BindGroupLayout,
    moved: wgpu::ComputePipeline,
    force: wgpu::ComputePipeline,
    keep: wgpu::ComputePipeline,
    close: wgpu::ComputePipeline,
}

impl Gate {
    fn new(device: &wgpu::Device) -> Self {
        let module = module(
            device,
            "mou.sim.touch_moved",
            include_str!("../shaders/touch_moved.wgsl"),
        );
        let layout = layout(
            device,
            "mou.sim.touch_moved",
            &[
                uniform(0, BLOCK_BYTES),
                storage(1, true, VEC4_BYTES),
                storage(2, false, VEC4_BYTES),
                storage(3, false, GATE_BYTES),
            ],
        );
        let entry = |entry| pipeline(device, "mou.sim.touch_moved", &layout, &module, entry);
        Self {
            moved: entry("moved_main"),
            force: entry("force_main"),
            keep: entry("keep_main"),
            close: entry("close_main"),
            layout,
        }
    }
}

/// The five entry points of `cells.wgsl`, on one layout.
#[derive(Debug)]
struct Table {
    layout: wgpu::BindGroupLayout,
    count: wgpu::ComputePipeline,
    scan_blocks: wgpu::ComputePipeline,
    scan_totals: wgpu::ComputePipeline,
    add_offsets: wgpu::ComputePipeline,
    fill: wgpu::ComputePipeline,
}

/// One entry point: its layout and its pipeline.
#[derive(Debug)]
struct Stage {
    layout: wgpu::BindGroupLayout,
    pipeline: wgpu::ComputePipeline,
}

/// The buffers of one garment bound for the contact; made by [`Touch::bind`].
#[derive(Debug)]
pub struct TouchBindings {
    items: wgpu::BindGroup,
    cells: wgpu::BindGroup,
    sorted: wgpu::BindGroup,
    near: wgpu::BindGroup,
    near_edges: wgpu::BindGroup,
    touch: wgpu::BindGroup,
    touch_edges: wgpu::BindGroup,
    apply: wgpu::BindGroup,
    /// The gate of the refresh and where the vertices were at the last one: two buffers
    /// of the bindings' own, made with them.
    moved: wgpu::BindGroup,
    gate: wgpu::Buffer,
    counts: TouchCounts,
}

impl TouchBindings {
    /// What the bindings were made for.
    pub fn counts(&self) -> &TouchCounts {
        &self.counts
    }

    /// The group of `apply_touch.wgsl` ([`apply_layout`]).
    pub(crate) fn apply_group(&self) -> &wgpu::BindGroup {
        &self.apply
    }
}

/// Writes the two uniform blocks of the contact (through the queue: they are there at the
/// next submit): `block` to the buffer of [`BLOCK_BYTES`] and the parameters of the table
/// of `counts` to the one of [`PARAMS_BYTES`].
pub fn write_block(
    queue: &wgpu::Queue,
    buffers: &TouchBuffers<'_>,
    block: &TouchBlock,
    counts: &TouchCounts,
) {
    queue.write_buffer(buffers.block, 0, bytemuck::bytes_of(block));
    let params = CellsParams::sections(counts.items(), counts.section);
    queue.write_buffer(buffers.params, 0, bytemuck::bytes_of(&params));
}

/// Empties the lists and what is scattered (through the queue): every row of `near` and of
/// `edge_near` is [`TOUCH_NONE`], so that the next refresh remembers no side (AC-D2), and
/// `push` is zero. Call at every new garment and when it is put on again, never in a
/// frame at steady state; a garment that only wakes up keeps its lists.
pub fn clear(queue: &wgpu::Queue, buffers: &TouchBuffers<'_>, counts: &TouchCounts) {
    // `TOUCH_NONE` is all ones: every byte of a list is 0xff.
    const _: () = assert!(TOUCH_NONE == u32::MAX);
    for (buffer, bytes, byte) in [
        (buffers.near, counts.near_bytes(), 0xff),
        (buffers.edge_near, counts.edge_near_bytes(), 0xff),
        (buffers.push, counts.push_bytes(), 0),
    ] {
        let Some(size) = NonZeroU64::new(bytes.min(buffer.size())) else {
            continue;
        };
        if let Some(mut view) = queue.write_buffer_with(buffer, 0, size) {
            view.slice(..).fill(byte);
        }
    }
}

fn uniform(binding: u32, bytes: u64) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::COMPUTE,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: NonZeroU64::new(bytes),
        },
        count: None,
    }
}

fn layout(
    device: &wgpu::Device,
    label: &'static str,
    entries: &[wgpu::BindGroupLayoutEntry],
) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some(label),
        entries,
    })
}

/// The entries of the bind group of `apply_touch.wgsl`, the second of `finish.wgsl` too.
fn apply_entries() -> [wgpu::BindGroupLayoutEntry; 4] {
    [
        storage(0, false, VEC4_BYTES),
        storage(1, false, VEC4_BYTES),
        storage(2, false, VEC4_BYTES),
        storage(3, false, PUSH_BYTES),
    ]
}

/// The layout of that group, for the pipeline of `finish.wgsl`: two layouts of the same entries
/// take the same groups.
pub(crate) fn apply_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    layout(device, "mou.sim.apply_touch", &apply_entries())
}

fn pipeline(
    device: &wgpu::Device,
    label: &'static str,
    layout: &wgpu::BindGroupLayout,
    module: &wgpu::ShaderModule,
    entry_point: &'static str,
) -> wgpu::ComputePipeline {
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some(label),
        bind_group_layouts: &[Some(layout)],
        immediate_size: 0,
    });
    device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some(label),
        layout: Some(&pipeline_layout),
        module,
        entry_point: Some(entry_point),
        compilation_options: wgpu::PipelineCompilationOptions::default(),
        cache: None,
    })
}

impl Stage {
    fn new(
        device: &wgpu::Device,
        label: &'static str,
        module: &wgpu::ShaderModule,
        entry_point: &'static str,
        entries: &[wgpu::BindGroupLayoutEntry],
    ) -> Self {
        let layout = layout(device, label, entries);
        let pipeline = pipeline(device, label, &layout, module, entry_point);
        Self { layout, pipeline }
    }

    fn group(
        &self,
        device: &wgpu::Device,
        label: &'static str,
        entries: &[wgpu::BindGroupEntry<'_>],
    ) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(label),
            layout: &self.layout,
            entries,
        })
    }
}

fn module(device: &wgpu::Device, label: &'static str, source: &'static str) -> wgpu::ShaderModule {
    device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some(label),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    })
}

/// The constant of `touch.wgsl` and of `touch_edges.wgsl` that says how the lists round.
const ROUNDS_AS_BACKEND: &str = "const EXACT: bool = false;";
const ROUNDS_AS_ORACLE: &str = "const EXACT: bool = true;";

/// The module of a file whose lists round as the oracle does if `exact`, as the backend
/// does otherwise (the file as it is).
fn lists_module(
    device: &wgpu::Device,
    label: &'static str,
    source: &'static str,
    exact: bool,
) -> wgpu::ShaderModule {
    if !exact {
        return module(device, label, source);
    }
    debug_assert!(source.contains(ROUNDS_AS_BACKEND));
    device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some(label),
        source: wgpu::ShaderSource::Wgsl(
            source.replace(ROUNDS_AS_BACKEND, ROUNDS_AS_ORACLE).into(),
        ),
    })
}

impl Table {
    fn new(device: &wgpu::Device) -> Self {
        let module = module(
            device,
            "mou.sim.cells",
            include_str!("../shaders/cells.wgsl"),
        );
        // One layout for the five entry points: each uses what it reads.
        let layout = layout(
            device,
            "mou.sim.cells",
            &[
                uniform(0, PARAMS_BYTES),
                storage(1, true, ITEM_BYTES),
                // At least one bucket and the item count.
                storage(2, false, 2 * U32_BYTES),
                storage(3, false, U32_BYTES),
                storage(4, false, U32_BYTES),
            ],
        );
        let entry = |entry| pipeline(device, "mou.sim.cells", &layout, &module, entry);
        Self {
            count: entry("cells_count"),
            scan_blocks: entry("cells_scan_blocks"),
            scan_totals: entry("cells_scan_totals"),
            add_offsets: entry("cells_add_offsets"),
            fill: entry("cells_fill"),
            layout,
        }
    }
}

/// The two entry points of `touch.wgsl`: the rows of the vertices and their contacts.
fn vertex_stages(device: &wgpu::Device, exact: bool) -> (Stage, Stage) {
    let module = lists_module(
        device,
        "mou.sim.touch",
        include_str!("../shaders/touch.wgsl"),
        exact,
    );
    let block = uniform(0, BLOCK_BYTES);
    let near = Stage::new(
        device,
        "mou.sim.near",
        &module,
        "near_main",
        &[
            block,
            storage(1, true, VEC4_BYTES),
            storage(2, true, U32_BYTES),
            storage(3, false, ROW_BYTES),
            storage(7, true, 2 * U32_BYTES),
            storage(8, true, U32_BYTES),
            storage(9, true, VEC4_BYTES),
            // At least the two ends of one row.
            storage(10, true, 2 * U32_BYTES),
            storage(11, true, U32_BYTES),
        ],
    );
    let touch = Stage::new(
        device,
        "mou.sim.touch",
        &module,
        "touch_main",
        &[
            block,
            storage(1, true, VEC4_BYTES),
            storage(2, true, U32_BYTES),
            storage(3, false, ROW_BYTES),
            storage(4, true, VEC4_BYTES),
            storage(5, false, VEC4_BYTES),
            storage(6, false, PUSH_BYTES),
        ],
    );
    (near, touch)
}

/// The two entry points of `touch_edges.wgsl`: the rows of the edges and their contacts.
fn edge_stages(device: &wgpu::Device, exact: bool) -> (Stage, Stage) {
    let module = lists_module(
        device,
        "mou.sim.touch_edges",
        include_str!("../shaders/touch_edges.wgsl"),
        exact,
    );
    let block = uniform(0, BLOCK_BYTES);
    let near = Stage::new(
        device,
        "mou.sim.near_edges",
        &module,
        "near_edges_main",
        &[
            block,
            storage(1, true, VEC4_BYTES),
            storage(2, true, ITEM_BYTES),
            storage(3, false, ROW_BYTES),
            storage(6, true, 2 * U32_BYTES),
            storage(7, true, U32_BYTES),
            storage(8, true, ITEM_BYTES),
            storage(9, true, VEC4_BYTES),
        ],
    );
    let touch = Stage::new(
        device,
        "mou.sim.touch_edges",
        &module,
        "touch_edges_main",
        &[
            block,
            storage(1, true, VEC4_BYTES),
            storage(2, true, ITEM_BYTES),
            storage(3, false, ROW_BYTES),
            storage(4, true, VEC4_BYTES),
            storage(5, false, PUSH_BYTES),
        ],
    );
    (near, touch)
}

impl Touch {
    /// Compiles the shaders and makes the pipelines: the contact of the product, whose
    /// lists round as the backend does (see the [module docs](self), "Numbers").
    pub fn new(device: &wgpu::Device) -> Self {
        Self::rounding(device, false)
    }

    /// The same with lists that round as the reference on the CPU does, a quarter slower
    /// to make: their rows are the oracle's to the bit, which is how the tests know that
    /// the lists are right.
    pub fn exact(device: &wgpu::Device) -> Self {
        Self::rounding(device, true)
    }

    fn rounding(device: &wgpu::Device, exact: bool) -> Self {
        let items = module(
            device,
            "mou.sim.touch_items",
            include_str!("../shaders/touch_items.wgsl"),
        );
        let apply = module(
            device,
            "mou.sim.apply_touch",
            include_str!("../shaders/apply_touch.wgsl"),
        );
        let (near, vertices) = vertex_stages(device, exact);
        let (near_edges, edges) = edge_stages(device, exact);
        let applying = Stage::new(
            device,
            "mou.sim.apply_touch",
            &apply,
            "apply_touch_main",
            &apply_entries(),
        );
        Self {
            items: Stage::new(
                device,
                "mou.sim.touch_items",
                &items,
                "items_main",
                &[
                    uniform(0, BLOCK_BYTES),
                    storage(1, true, VEC4_BYTES),
                    storage(2, true, U32_BYTES),
                    storage(3, true, ITEM_BYTES),
                    storage(4, false, ITEM_BYTES),
                    storage(5, false, U32_BYTES),
                    storage(6, false, VEC4_BYTES),
                ],
            ),
            table: Table::new(device),
            sorted: Stage::new(
                device,
                "mou.sim.touch_sorted",
                &module(
                    device,
                    "mou.sim.touch_sorted",
                    include_str!("../shaders/touch_sorted.wgsl"),
                ),
                "sorted_main",
                &[
                    storage(0, true, U32_BYTES),
                    storage(1, true, VEC4_BYTES),
                    storage(2, false, VEC4_BYTES),
                ],
            ),
            near,
            near_edges,
            vertices,
            edges,
            settle: pipeline(
                device,
                "mou.sim.touch_settle",
                &applying.layout,
                &apply,
                "settle_main",
            ),
            apply: applying,
            gate: Gate::new(device),
        }
    }

    /// Binds the buffers of a garment of `counts`. Call when a buffer is made or replaced
    /// or the garment changes, not in the frame.
    ///
    /// The per-vertex buffers are bound for exactly the vertices, the lists for exactly
    /// their rows, the table for exactly its buckets: what the buffers hold past them is
    /// neither read nor written. The indices, the exclusions and the edges are bound whole.
    ///
    /// # Errors
    /// [`TouchError::BufferTooSmall`] when a buffer is shorter than `counts` says.
    pub fn bind(
        &self,
        device: &wgpu::Device,
        buffers: &TouchBuffers<'_>,
        counts: &TouchCounts,
    ) -> Result<TouchBindings, TouchError> {
        let vertices = u64::from(counts.vertices);
        let per_vertex = vertices * VEC4_BYTES;
        let offsets = (vertices + 1) * U32_BYTES;
        let needs = [
            (buffers.positions, per_vertex),
            (buffers.disp, per_vertex),
            (buffers.delta, per_vertex),
            (buffers.indices, u64::from(counts.triangles) * 3 * U32_BYTES),
            (buffers.skip_offsets, offsets),
            (buffers.skip_entries, U32_BYTES),
            (
                buffers.edge_ends,
                u64::from(counts.edges.max(1)) * ITEM_BYTES,
            ),
            (buffers.near, counts.near_bytes()),
            (buffers.edge_near, counts.edge_near_bytes()),
            (buffers.push, counts.push_bytes()),
            (buffers.items, counts.items_bytes()),
            (buffers.cells, counts.cells_bytes()),
            (buffers.cell_items, counts.cell_items_bytes()),
            (buffers.block_sums, counts.block_sums_bytes()),
            (buffers.block, BLOCK_BYTES),
            (buffers.params, PARAMS_BYTES),
        ];
        if needs.iter().any(|(buffer, bytes)| buffer.size() < *bytes) {
            return Err(TouchError::BufferTooSmall);
        }
        let [items, cells, sorted, near, near_edges] = self.refresh_groups(device, buffers, counts);
        let block = sized(0, buffers.block, BLOCK_BYTES);
        let (moved, gate) = self.gate_group(device, buffers, counts);
        let vertex = |binding, buffer| sized(binding, buffer, per_vertex);
        let push = |binding| sized(binding, buffers.push, counts.push_bytes());
        Ok(TouchBindings {
            moved,
            gate,
            items,
            cells,
            sorted,
            near,
            near_edges,
            touch: self.vertices.group(
                device,
                "mou.sim.touch",
                &[
                    block.clone(),
                    vertex(1, buffers.positions),
                    whole(2, buffers.indices),
                    sized(3, buffers.near, counts.near_bytes()),
                    vertex(4, buffers.disp),
                    vertex(5, buffers.delta),
                    push(6),
                ],
            ),
            touch_edges: self.edges.group(
                device,
                "mou.sim.touch_edges",
                &[
                    block,
                    vertex(1, buffers.positions),
                    whole(2, buffers.edge_ends),
                    sized(3, buffers.edge_near, counts.edge_near_bytes()),
                    vertex(4, buffers.disp),
                    push(5),
                ],
            ),
            apply: self.apply.group(
                device,
                "mou.sim.apply_touch",
                &[
                    vertex(0, buffers.positions),
                    vertex(1, buffers.disp),
                    vertex(2, buffers.delta),
                    push(3),
                ],
            ),
            counts: *counts,
        })
    }

    /// The bind groups of a refresh: the items, the table, the rows of the vertices and
    /// those of the edges.
    fn refresh_groups(
        &self,
        device: &wgpu::Device,
        buffers: &TouchBuffers<'_>,
        counts: &TouchCounts,
    ) -> [wgpu::BindGroup; 5] {
        let vertices = u64::from(counts.vertices);
        let block = sized(0, buffers.block, BLOCK_BYTES);
        let positions = sized(1, buffers.positions, vertices * VEC4_BYTES);
        let items = |binding| sized(binding, buffers.items, counts.items_bytes());
        let cells = |binding| sized(binding, buffers.cells, counts.cells_bytes());
        let cell_items = |binding| sized(binding, buffers.cell_items, counts.cell_items_bytes());
        // The balls round the items, and the same in the order of the buckets: written and
        // read in the same refresh, buffers of the bindings' own.
        let balls = |label| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: u64::from(counts.items().max(1)) * VEC4_BYTES,
                usage: wgpu::BufferUsages::STORAGE,
                mapped_at_creation: false,
            })
        };
        let (by_item, by_bucket) = (
            balls("mou.sim.touch_balls"),
            balls("mou.sim.touch_balls_sorted"),
        );
        [
            self.items.group(
                device,
                "mou.sim.touch_items",
                &[
                    block.clone(),
                    positions.clone(),
                    whole(2, buffers.indices),
                    whole(3, buffers.edge_ends),
                    items(4),
                    cells(5),
                    whole(6, &by_item),
                ],
            ),
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("mou.sim.cells"),
                layout: &self.table.layout,
                entries: &[
                    sized(0, buffers.params, PARAMS_BYTES),
                    items(1),
                    cells(2),
                    sized(3, buffers.block_sums, counts.block_sums_bytes()),
                    cell_items(4),
                ],
            }),
            self.sorted.group(
                device,
                "mou.sim.touch_sorted",
                &[cell_items(0), whole(1, &by_item), whole(2, &by_bucket)],
            ),
            self.near.group(
                device,
                "mou.sim.near",
                &[
                    block.clone(),
                    positions.clone(),
                    whole(2, buffers.indices),
                    sized(3, buffers.near, counts.near_bytes()),
                    cells(7),
                    cell_items(8),
                    whole(9, &by_bucket),
                    sized(10, buffers.skip_offsets, (vertices + 1) * U32_BYTES),
                    whole(11, buffers.skip_entries),
                ],
            ),
            self.near_edges.group(
                device,
                "mou.sim.near_edges",
                &[
                    block,
                    positions,
                    whole(2, buffers.edge_ends),
                    sized(3, buffers.edge_near, counts.edge_near_bytes()),
                    cells(6),
                    cell_items(7),
                    items(8),
                    whole(9, &by_bucket),
                ],
            ),
        ]
    }

    /// The gate of the refresh and the positions of the last one, two buffers made here,
    /// bound with the positions for `touch_moved.wgsl`; and the gate, closed.
    fn gate_group(
        &self,
        device: &wgpu::Device,
        buffers: &TouchBuffers<'_>,
        counts: &TouchCounts,
    ) -> (wgpu::BindGroup, wgpu::Buffer) {
        let per_vertex = u64::from(counts.vertices) * VEC4_BYTES;
        let kept = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("mou.sim.touch_kept"),
            size: per_vertex.max(VEC4_BYTES),
            usage: wgpu::BufferUsages::STORAGE,
            mapped_at_creation: false,
        });
        // The counts of the nine dispatches, and records `(0, 1, 1)`: closed.
        let mut words = [0_u32; GATE_WORDS];
        words[..LIST_DISPATCHES].copy_from_slice(&list_workgroups(counts));
        for record in words[GATE_RECORDS..].as_chunks_mut::<3>().0 {
            *record = [0, 1, 1];
        }
        let gate = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("mou.sim.touch_gate"),
            contents: bytemuck::cast_slice(&words),
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::INDIRECT,
        });
        let moved = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("mou.sim.touch_moved"),
            layout: &self.gate.layout,
            entries: &[
                sized(0, buffers.block, BLOCK_BYTES),
                sized(1, buffers.positions, per_vertex),
                whole(2, &kept),
                whole(3, &gate),
            ],
        });
        (moved, gate)
    }

    /// Records a refresh of the lists in `pass`, [`REFRESH_DISPATCHES`] dispatches: the
    /// items and the table from the positions of now, then the row of every vertex and of
    /// every edge, keeping the sides the oracle keeps
    /// ([`refresh_tuned`](crate::touch::refresh_tuned)); and the positions are kept for
    /// [`encode_refresh_if_moved`](Self::encode_refresh_if_moved). Creates nothing.
    pub fn encode_refresh(&self, pass: &mut wgpu::ComputePass<'_>, bindings: &TouchBindings) {
        let groups = list_workgroups(&bindings.counts);
        pass.set_bind_group(0, &bindings.moved, &[]);
        pass.set_pipeline(&self.gate.force);
        pass.dispatch_workgroups(1, 1, 1);
        self.encode_lists(pass, bindings, |pass, k| {
            pass.dispatch_workgroups(groups[k], 1, 1);
        });
        self.encode_kept(pass, bindings);
    }

    /// As [`encode_refresh`](Self::encode_refresh), as many dispatches, but the lists are
    /// made only if a vertex is farther than [`TOUCH_MOVED_MM`] from where it was when
    /// they were last made: the GPU decides, and its dispatches are indirect, empty
    /// otherwise. For lists that [`encode_refresh`](Self::encode_refresh) made once.
    /// Creates nothing.
    pub fn encode_refresh_if_moved(
        &self,
        pass: &mut wgpu::ComputePass<'_>,
        bindings: &TouchBindings,
    ) {
        pass.set_bind_group(0, &bindings.moved, &[]);
        pass.set_pipeline(&self.gate.moved);
        pass.dispatch_workgroups(bindings.counts.vertices.div_ceil(WORKGROUP_SIZE), 1, 1);
        self.encode_lists(pass, bindings, |pass, k| {
            pass.dispatch_workgroups_indirect(
                &bindings.gate,
                (GATE_RECORDS + 3 * k) as u64 * U32_BYTES,
            );
        });
        self.encode_kept(pass, bindings);
    }

    /// The nine dispatches that make the lists, each sent by `dispatch` with its place.
    fn encode_lists(
        &self,
        pass: &mut wgpu::ComputePass<'_>,
        bindings: &TouchBindings,
        dispatch: impl Fn(&mut wgpu::ComputePass<'_>, usize),
    ) {
        // The items, and the buckets to zero.
        pass.set_pipeline(&self.items.pipeline);
        pass.set_bind_group(0, &bindings.items, &[]);
        dispatch(pass, 0);

        pass.set_bind_group(0, &bindings.cells, &[]);
        let table = [
            &self.table.count,
            &self.table.scan_blocks,
            &self.table.scan_totals,
            &self.table.add_offsets,
            &self.table.fill,
        ];
        for (k, pipeline) in table.into_iter().enumerate() {
            pass.set_pipeline(pipeline);
            dispatch(pass, 1 + k);
        }

        pass.set_pipeline(&self.sorted.pipeline);
        pass.set_bind_group(0, &bindings.sorted, &[]);
        dispatch(pass, 6);
        pass.set_pipeline(&self.near.pipeline);
        pass.set_bind_group(0, &bindings.near, &[]);
        dispatch(pass, 7);
        pass.set_pipeline(&self.near_edges.pipeline);
        pass.set_bind_group(0, &bindings.near_edges, &[]);
        dispatch(pass, 8);
    }

    /// Keeps the positions the lists were made from, if they were, and closes the gate.
    fn encode_kept(&self, pass: &mut wgpu::ComputePass<'_>, bindings: &TouchBindings) {
        pass.set_bind_group(0, &bindings.moved, &[]);
        pass.set_pipeline(&self.gate.keep);
        pass.dispatch_workgroups(bindings.counts.vertices.div_ceil(WORKGROUP_SIZE), 1, 1);
        pass.set_pipeline(&self.gate.close);
        pass.dispatch_workgroups(1, 1, 1);
    }

    /// Records the contact of one substep in `pass`, [`TOUCH_DISPATCHES`] dispatches,
    /// between the tapes and the skin: [`encode_contacts`](Self::encode_contacts), then the
    /// mean moves the vertices ([`touch_tuned`](crate::touch::touch_tuned)). Creates nothing.
    pub fn encode_touch(&self, pass: &mut wgpu::ComputePass<'_>, bindings: &TouchBindings) {
        self.encode_contacts(pass, bindings);
        pass.set_pipeline(&self.apply.pipeline);
        pass.set_bind_group(0, &bindings.apply, &[]);
        pass.dispatch_workgroups(bindings.counts.vertices.div_ceil(WORKGROUP_SIZE), 1, 1);
    }

    /// The first two dispatches of [`encode_touch`](Self::encode_touch): the vertices against
    /// their triangles and the edges against their edges. What they give the vertices is then
    /// for `apply_touch.wgsl`, or for `finish.wgsl` with the rest of the substep.
    pub(crate) fn encode_contacts(
        &self,
        pass: &mut wgpu::ComputePass<'_>,
        bindings: &TouchBindings,
    ) {
        let counts = &bindings.counts;
        pass.set_pipeline(&self.vertices.pipeline);
        pass.set_bind_group(0, &bindings.touch, &[]);
        pass.dispatch_workgroups(counts.vertices.div_ceil(WORKGROUP_SIZE), 1, 1);
        pass.set_pipeline(&self.edges.pipeline);
        pass.set_bind_group(0, &bindings.touch_edges, &[]);
        pass.dispatch_workgroups(counts.edges.max(1).div_ceil(WORKGROUP_SIZE), 1, 1);
    }

    /// Records the end of a substep with the contact in `pass`, [`SETTLE_DISPATCHES`]
    /// dispatch after the skin and before the velocity: the contact gives back no speed
    /// ([`touch::settled`](crate::touch::settled)). It reads what
    /// [`encode_touch`](Self::encode_touch) left of the same substep.
    pub fn encode_settle(&self, pass: &mut wgpu::ComputePass<'_>, bindings: &TouchBindings) {
        pass.set_pipeline(&self.settle);
        pass.set_bind_group(0, &bindings.apply, &[]);
        pass.dispatch_workgroups(bindings.counts.vertices.div_ceil(WORKGROUP_SIZE), 1, 1);
    }
}
