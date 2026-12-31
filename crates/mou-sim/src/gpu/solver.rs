//! The XPBD solver of the garment in compute shaders (M4-T13; D64, D65, D66): one step of
//! [`STEP_SECONDS`](crate::cpu::STEP_SECONDS) recorded as one compute pass, [`LABEL`].
//!
//! The specification is the reference solver on the CPU ([`crate::cpu`]): every shader of
//! `shaders/` is one of its passes, with the same operations in the same order, and the
//! tests hold the positions of the two within a micron after ten substeps.
//!
//! # Dispatches of one substep, in the order of [`crate::cpu::substep`]
//! | Dispatch | Shader | Storage buffers | Invocation |
//! | --- | --- | --- | --- |
//! | predict | `predict.wgsl` | `pos`, `vel`, `disp` (3) | vertex |
//! | strain, once per colour | `strain.wgsl` | `pos`, `disp`, `indices`, `tri_rest`, `tri_order` (5) | triangle of the colour |
//! | bend | `bend.wgsl` | `pos`, `hinges`, `vert_hinge_offsets`, `vert_hinge_entries`, `delta` (5) | vertex |
//! | apply | `apply.wgsl` | `pos`, `disp`, `delta` (3) | vertex |
//! | links, once per colour and per [`Passes::link_passes`] | `sew.wgsl` | `pos`, `disp`, `links` (3) | link of the colour |
//! | bands | `band.wgsl` | `pos`, `disp`, `delta`, `bands`, `band_vertices` (5) | place of a loop, a workgroup per tape |
//! | collide, [`SKIN_PASSES`] times if there is a field | `collide.wgsl` | `pos`, `disp` (2), and the field: a 3D texture | vertex |
//! | velocity | `velocity.wgsl` | `disp`, `vel` (2) | vertex |
//!
//! With the contact of cloth on cloth ([`Solver::encode_touching`]), a skin and nothing in the
//! hand, all that comes after the contacts (their mean, the collision twice, their end, the velocity)
//! is one dispatch, `finish.wgsl` with `pos`, `disp`, `delta`, `push`, `vel` (5) and the field: the same
//! bytes, for each of those passes looks at one vertex alone.
//!
//! At the end of a step of a garment that asks for it ([`Garment::shared_speed`]), once per colour
//! of the links: `sew_speed.wgsl`, with `pos`, `vel`, `links` (3), makes the speed of what is sewn
//! together one ([`crate::cpu::weld_speeds`]).
//!
//! At the end of a step of a garment that starts as its own mirror image and has a flounce
//! ([`Garment::mirrored`]), until a hand takes the cloth ([`Plan::fall_free`]): `mirror.wgsl`, per
//! vertex, with `pos`, `vel`, `rest` (3), makes its two halves the image of each other again
//! ([`crate::mirror`], [`crate::cpu::mirror`]). After the speeds of the seams: what is sewn
//! together and has one speed has one after it too, the mean of means.
//!
//! That is what [`PASSES`](crate::pack::PASSES) says each binds, under the eight of WebGPU.
//! A garment without hinges skips bend and apply, one without seams the links, one without
//! tapes bands ([`Plan::dispatches_per_substep`]); without a field of the skin
//! ([`FieldBuffers`]) there is no collision.
//!
//! # The skin
//! The distance field of the body ([`SdfGrid`], D67) is a 3D texture of [`FIELD_FORMAT`]
//! that holds the bytes of the grid, and a block of [`FIELD_BYTES`] that says where the
//! grid is ([`write_field`]). `collide.wgsl` reads the eight texels round a vertex with
//! `textureLoad` and blends them itself, as [`SdfGrid::sample_slope`] does: no sampler. A
//! hardware filter blends with fixed-point weights and gives the value only, so the slope
//! would take more samples than the eight texels cost; measured in `tests/gpu_collide.rs`
//! and written in `docs/plans/M4-note.md` ("Da T15"). The pass is dispatched
//! [`SKIN_PASSES`] times in a substep, as the reference runs it: a vertex pulled into a
//! crease narrower than the cloth is pushed out of one wall and then of the other, or of both
//! at once where they push together ([`crate::cpu::collide`]): there, and for every vertex on
//! the skin, a dispatch reads the field twice.
//!
//! # What changes when
//! - [`Solver::new`], once per device: the ten pipelines and their layouts.
//! - [`Solver::bind`], whenever a buffer of the garment is made anew or its vertex count
//!   changes, never in a frame: the bind groups.
//! - [`Solver::bind_field`], whenever the texture of the field is made anew or the field
//!   comes or goes: the bind group of the collision alone. [`write_field`] whenever the
//!   grid changes.
//! - [`Plan::write`], at every new garment: the ranges of the colours, written to a small
//!   uniform buffer, and what to dispatch. The colours of a garment may change while its
//!   buffers stay.
//! - [`write_uniforms`], whenever the fabric or the settings change (the growth and the
//!   ramp move at every step): 64 bytes.
//! - [`Solver::encode`], every step: records the dispatches and creates nothing.
//!
//! Nothing here owns a buffer: those of the garment and the two small uniform buffers
//! ([`UNIFORM_BYTES`], [`RANGES_BYTES`]) are made by whoever owns the state
//! ([`ClothState`](crate::gpu::state::ClothState)).
//!
//! # The colour of a dispatch
//! A dispatch has no parameters in WebGPU, so the range of `tri_order` of a colour is a
//! uniform of eight bytes read at a dynamic offset: slot `c` of the ranges buffer, every
//! [`RANGE_STRIDE`] bytes (the default `minUniformBufferOffsetAlignment`, which a device
//! may only lower). One bind group serves all the colours. The tapes have a slot too,
//! [`BAND_SLOT`], because their buffers may hold more than the garment has, and the
//! colours of the links the [`MAX_COLORS`] slots from [`LINK_SLOT`]: a range of `links`.
//!
//! # Numbers
//! `f32` as on the CPU, but a backend may contract a product and a sum into one operation
//! and round a division or a square root differently: the positions are not the same to
//! the bit. Measured on Metal in `tests/gpu_solver.rs`.

use std::num::NonZeroU64;

use crate::color::MAX_COLORS;
use crate::cpu::{SKIN_PASSES, Uniforms};
use crate::gpu::grab::{Grab, GrabBindings};
use crate::gpu::normals::{MAX_VERTICES, U32_BYTES, VEC4_BYTES, sized, storage, whole};
use crate::gpu::touch::{self, Touch, TouchBindings};
use crate::pack::{Garment, RestVertex, uniform_bytes};
use crate::sdf::{STEP_MM, SdfGrid};

/// Label of the pass and of its timestamp query.
pub const LABEL: &str = "sim.solve";

/// Invocations per workgroup: the `@workgroup_size` of every shader of the solver.
pub const WORKGROUP_SIZE: u32 = 64;

/// Bytes of the uniform block of the passes ([`Uniforms`]).
pub const UNIFORM_BYTES: u64 = 64;

/// Bytes between two slots of the ranges buffer: the default
/// `minUniformBufferOffsetAlignment` of WebGPU. A device may have a smaller alignment,
/// never a larger one, so a multiple of this is a valid dynamic offset everywhere.
pub const RANGE_STRIDE: u32 = 256;

/// Bytes of a range: `first`, `count`.
const RANGE_BYTES: u64 = 8;

/// Bytes of one rest vertex: as many as a place, so the pass of the mirror binds the three it
/// reads for the same vertices.
const TWIN_BYTES: u64 = size_of::<RestVertex>() as u64;
const _: () = assert!(TWIN_BYTES == VEC4_BYTES);

/// The slot of the ranges buffer the tapes read: after those of the triangle colours.
#[allow(clippy::cast_possible_truncation)] // 64
pub const BAND_SLOT: u32 = MAX_COLORS as u32;

/// The slot of the first colour of the links: colour `c` reads slot `LINK_SLOT + c`.
pub const LINK_SLOT: u32 = BAND_SLOT + 1;

/// Slots of the ranges buffer: the colours of the triangles, the tapes, the colours of the
/// links.
#[allow(clippy::cast_possible_truncation)] // 64
pub const RANGE_SLOTS: u32 = LINK_SLOT + MAX_COLORS as u32;

/// Bytes of the ranges buffer.
pub const RANGES_BYTES: u64 = RANGE_SLOTS as u64 * RANGE_STRIDE as u64;

/// Usages of the two uniform buffers.
pub const UNIFORM_USAGES: wgpu::BufferUsages =
    wgpu::BufferUsages::UNIFORM.union(wgpu::BufferUsages::COPY_DST);

/// Bytes of the block that places the field of the skin: `origin` (three `f32`),
/// `1 / STEP_MM`, `dims` (three `u32`) and four spare bytes ([`write_field`]).
pub const FIELD_BYTES: u64 = 32;

/// Format of the texture of the field: the half floats of [`SdfGrid::bytes`].
pub const FIELD_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::R16Float;

/// Usages of the texture of the field: read in compute, written by the queue.
pub const FIELD_USAGES: wgpu::TextureUsages =
    wgpu::TextureUsages::TEXTURE_BINDING.union(wgpu::TextureUsages::COPY_DST);

/// Bytes of a [`TriRest`](crate::cpu::TriRest) and of a [`Hinge`](crate::cpu::Hinge).
const REST_BYTES: u64 = 32;
/// Bytes of a [`Band`](crate::cpu::Band).
const BAND_BYTES: u64 = 16;
/// Bytes of a [`Link`](crate::cpu::Link).
const LINK_BYTES: u64 = 16;

/// How many times the passes run in a step. Parameters of the encoder and not constants of
/// the shaders (D86): the product runs 30 substeps with the links once, and 15 and 20 are
/// measured too.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Passes {
    /// Substeps in the step, at least 1: the `Settings::substeps` the uniforms were made
    /// with ([`Uniforms::new`]), or the substep the shaders integrate is not the one run.
    pub substeps: u32,
    /// How many times the seams and the cords are solved in a substep
    /// ([`Tuning::link_passes`](crate::cpu::Tuning)): every time, one dispatch per colour
    /// of the links. 0 leaves the garment unsewn.
    pub link_passes: u32,
}

/// The contact of cloth on cloth in a step ([`Solver::encode_touching`]).
#[derive(Debug)]
pub struct Touching<'a> {
    pub touch: &'a Touch,
    /// The buffers of the same garment as the bindings of the solver, bound for the
    /// contact ([`Touch::bind`]).
    pub bindings: &'a TouchBindings,
    /// Substeps between two refreshes of the lists
    /// ([`TOUCH_REFRESH_GPU`](crate::touch::TOUCH_REFRESH_GPU)); 0 is the contact off.
    pub refresh: u32,
    /// Substeps since the last refresh, counted across the steps: whoever owns the lists
    /// keeps it, and sets it to [`TOUCH_AGE_NEW`] with [`touch::clear`](crate::gpu::touch::clear)
    /// so that the next substep refreshes first.
    pub age: &'a mut u32,
}

/// The cloth taken with the mouse in a step ([`Solver::encode_grabbing`]).
#[derive(Clone, Copy, Debug)]
pub struct Grabbing<'a> {
    pub grab: &'a Grab,
    /// The buffers of the same garment as the bindings of the solver, bound for the grab
    /// ([`Grab::bind`]), their block and their list written
    /// ([`grab::write_block`](crate::gpu::grab::write_block),
    /// [`grab::write_list`](crate::gpu::grab::write_list)).
    pub bindings: &'a GrabBindings,
    /// The first step after the cloth is taken: the offsets of its vertices from the
    /// point taken are measured before anything moves.
    pub seize: bool,
}

/// The age of lists that were never made: the next substep makes them.
pub const TOUCH_AGE_NEW: u32 = u32::MAX;

/// The hinges of the garment: the three buffers of the bend pass.
#[derive(Clone, Copy, Debug)]
pub struct HingeBuffers<'a> {
    /// One [`Hinge`](crate::cpu::Hinge) each, 32 bytes.
    pub hinges: &'a wgpu::Buffer,
    /// `vertex_count + 1` `u32`.
    pub vert_hinge_offsets: &'a wgpu::Buffer,
    /// One `u32` per corner of a hinge.
    pub vert_hinge_entries: &'a wgpu::Buffer,
}

/// The tapes of the garment: the two buffers of the bands pass.
#[derive(Clone, Copy, Debug)]
pub struct BandBuffers<'a> {
    /// One [`Band`](crate::cpu::Band) each, 16 bytes.
    pub bands: &'a wgpu::Buffer,
    /// The loops, one after the other: `u32`.
    pub band_vertices: &'a wgpu::Buffer,
}

/// The distance field of the skin: what the collision reads besides the garment.
#[derive(Clone, Copy, Debug)]
pub struct FieldBuffers<'a> {
    /// [`FIELD_BYTES`], written by [`write_field`]; usages [`UNIFORM_USAGES`].
    pub uniforms: &'a wgpu::Buffer,
    /// The whole of a 3D texture of [`FIELD_FORMAT`] at least as large as the grid, the
    /// bytes of the grid from its texel `(0, 0, 0)`.
    pub view: &'a wgpu::TextureView,
}

/// The buffers of the solver. Those of the garment are as it is packed
/// ([`GarmentBytes`](crate::pack::GarmentBytes)) and may be longer than the garment; all
/// need `STORAGE`, the two uniform buffers [`UNIFORM_USAGES`].
#[derive(Clone, Copy, Debug)]
pub struct SolverBuffers<'a> {
    /// `vec4<f32>` per vertex: xyz, and the inverse nodal area (0 = pinned).
    pub positions: &'a wgpu::Buffer,
    /// `vec4<f32>` per vertex, zero at the start.
    pub vel: &'a wgpu::Buffer,
    /// `vec4<f32>` per vertex: the displacement of the substep. Written before it is read.
    pub disp: &'a wgpu::Buffer,
    /// `vec4<f32>` per vertex: scratch of the gathers. Written before it is read.
    pub delta: &'a wgpu::Buffer,
    /// Three `u32` per triangle.
    pub indices: &'a wgpu::Buffer,
    /// One [`TriRest`](crate::cpu::TriRest) per triangle, 32 bytes.
    pub tri_rest: &'a wgpu::Buffer,
    /// The triangles grouped by colour: `u32`.
    pub tri_order: &'a wgpu::Buffer,
    /// `None` for a garment without hinges: no bending.
    pub hinges: Option<HingeBuffers<'a>>,
    /// One [`Link`](crate::cpu::Link) each, 16 bytes, grouped by colour. `None` for a
    /// garment that never had a seam or a cord.
    pub links: Option<&'a wgpu::Buffer>,
    /// `None` for a garment that never had a tape.
    pub bands: Option<BandBuffers<'a>>,
    /// [`UNIFORM_BYTES`], written by [`write_uniforms`].
    pub uniforms: &'a wgpu::Buffer,
    /// [`RANGES_BYTES`], written by [`Plan::write`].
    pub ranges: &'a wgpu::Buffer,
    /// `None` while there is no skin to stay out of: no collision.
    pub field: Option<FieldBuffers<'a>>,
    /// The rest vertices, of which the pass of the mirror reads the twins
    /// ([`RestVertex::twin`](crate::pack::RestVertex::twin)). `None`: no garment falls with
    /// its two halves as one, whatever its plan says.
    pub rest: Option<&'a wgpu::Buffer>,
}

impl SolverBuffers<'_> {
    /// Whether the per-vertex buffers hold `per_vertex` bytes, the offsets of the hinges
    /// `offsets`, and the uniform buffers their blocks.
    fn hold(&self, per_vertex: u64, offsets: u64) -> bool {
        [self.positions, self.vel, self.disp, self.delta]
            .iter()
            .all(|b| b.size() >= per_vertex)
            && self
                .hinges
                .is_none_or(|h| h.vert_hinge_offsets.size() >= offsets)
            && self.uniforms.size() >= UNIFORM_BYTES
            && self.ranges.size() >= RANGES_BYTES
            && self.field.is_none_or(|f| f.uniforms.size() >= FIELD_BYTES)
    }
}

/// Why the solver cannot run a garment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SolverError {
    /// No vertex: there is nothing to solve, and an empty binding does not exist.
    Empty,
    /// More than [`MAX_VERTICES`].
    TooManyVertices,
    /// A per-vertex buffer is shorter than the vertices asked for, or a uniform buffer than
    /// its block.
    BufferTooSmall,
    /// More colours of triangles or of links than [`MAX_COLORS`], or colours that are not
    /// ranges in order.
    Colours,
}

impl std::fmt::Display for SolverError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Empty => "a garment with no vertex has nothing to solve",
            Self::TooManyVertices => "more vertices than one dispatch covers",
            Self::BufferTooSmall => "a buffer is shorter than the solver reads",
            Self::Colours => "the colours of the garment are not what the solver dispatches",
        })
    }
}

impl std::error::Error for SolverError {}

/// The pipelines of the solver; one per device.
#[derive(Debug)]
pub struct Solver {
    predict: Stage,
    strain: Stage,
    bend: Stage,
    apply: Stage,
    links: Stage,
    weld_speeds: Stage,
    mirror: Stage,
    bands: Stage,
    collide: Stage,
    velocity: Stage,
    finish: Stage,
}

/// One shader: its layout and its pipeline.
#[derive(Debug)]
struct Stage {
    layout: wgpu::BindGroupLayout,
    pipeline: wgpu::ComputePipeline,
}

/// The buffers of one garment bound for the solver; made by [`Solver::bind`].
#[derive(Debug)]
pub struct SolverBindings {
    predict: wgpu::BindGroup,
    strain: wgpu::BindGroup,
    /// Bend and apply.
    bend: Option<[wgpu::BindGroup; 2]>,
    /// `None` without a buffer of links.
    links: Option<wgpu::BindGroup>,
    weld_speeds: Option<wgpu::BindGroup>,
    mirror: Option<wgpu::BindGroup>,
    bands: Option<wgpu::BindGroup>,
    /// The collision and the end of a substep with the contact; `None` without a field.
    collide: Option<[wgpu::BindGroup; 2]>,
    velocity: wgpu::BindGroup,
    vertex_count: u32,
    /// Workgroups of a dispatch per vertex.
    workgroups: u32,
}

impl SolverBindings {
    /// Workgroups of a dispatch per vertex: the vertices over [`WORKGROUP_SIZE`], rounded
    /// up.
    pub fn workgroups(&self) -> u32 {
        self.workgroups
    }

    /// Takes the field away: no collision until [`Solver::bind_field`] binds one.
    pub fn clear_field(&mut self) {
        self.collide = None;
    }

    /// Whether a field of the skin is bound: a substep then has one dispatch more, the
    /// collision ([`Plan::dispatches_per_substep`]).
    pub fn collides(&self) -> bool {
        self.collide.is_some()
    }
}

/// What a step dispatches for one garment: the colours of its triangles and of its links
/// and how many tapes it has. Made by [`Plan::write`] at every new garment; plain numbers,
/// no heap.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Plan {
    colours: u32,
    /// Workgroups of each colour.
    colour_workgroups: [u32; MAX_COLORS],
    hinges: bool,
    link_colours: u32,
    /// Workgroups of each colour of the links.
    link_workgroups: [u32; MAX_COLORS],
    /// Workgroups of the tapes, one each; 0 for none.
    band_workgroups: u32,
    /// [`Garment::shared_speed`].
    shared_speed: bool,
    /// [`Garment::mirrored`], until a hand takes the cloth ([`Plan::fall_free`]).
    mirrored: bool,
}

impl Plan {
    /// Reads from `garment` what a step dispatches and writes the ranges of its colours and
    /// of its tapes to `ranges` (through the queue: they are there at the next submit).
    ///
    /// # Errors
    /// [`SolverError::Colours`] when `tri_colors` or `link_colors` has more than
    /// [`MAX_COLORS`] colours or is not increasing; [`SolverError::BufferTooSmall`] when
    /// `ranges` is shorter than [`RANGES_BYTES`]. Nothing is written then.
    pub fn write(
        queue: &wgpu::Queue,
        ranges: &wgpu::Buffer,
        garment: &Garment,
    ) -> Result<Self, SolverError> {
        let colours = garment.tri_colors.len().saturating_sub(1);
        // A garment without links has no colour of them, whatever its offsets say.
        let link_colours = if garment.links.is_empty() {
            0
        } else {
            garment.link_colors.len().saturating_sub(1)
        };
        let ordered = |offsets: &[u32]| offsets.windows(2).all(|w| w[0] <= w[1]);
        if colours > MAX_COLORS
            || link_colours > MAX_COLORS
            || !ordered(&garment.tri_colors)
            || !ordered(&garment.link_colors)
        {
            return Err(SolverError::Colours);
        }
        let mut plan = Self {
            colours: count(colours),
            colour_workgroups: [0; MAX_COLORS],
            hinges: !garment.hinges.is_empty(),
            link_colours: count(link_colours),
            link_workgroups: [0; MAX_COLORS],
            band_workgroups: count(garment.bands.len()),
            shared_speed: garment.shared_speed,
            mirrored: garment.mirrored(),
        };
        let size = NonZeroU64::new(RANGES_BYTES)
            .filter(|size| ranges.size() >= size.get())
            .ok_or(SolverError::BufferTooSmall)?;
        let mut view = queue
            .write_buffer_with(ranges, 0, size)
            .ok_or(SolverError::BufferTooSmall)?;
        // The view is write-only memory of the queue: every byte of it is written.
        view.slice(..).fill(0);
        let mut put = |slot: usize, first: u32, len: u32| {
            let at = slot * RANGE_STRIDE as usize;
            view.slice(at..at + 8)
                .copy_from_slice(bytemuck::cast_slice(&[first, len]));
        };
        for (c, range) in garment.tri_colors.windows(2).enumerate() {
            let len = range[1] - range[0];
            plan.colour_workgroups[c] = len.div_ceil(WORKGROUP_SIZE);
            put(c, range[0], len);
        }
        put(BAND_SLOT as usize, 0, count(garment.bands.len()));
        let link_ranges = garment.link_colors.windows(2).take(link_colours);
        for (c, range) in link_ranges.enumerate() {
            let len = range[1] - range[0];
            plan.link_workgroups[c] = len.div_ceil(WORKGROUP_SIZE);
            put(LINK_SLOT as usize + c, range[0], len);
        }
        Ok(plan)
    }

    /// Whether a step ends with the pass of the mirror ([`crate::mirror`]).
    pub fn mirrors(&self) -> bool {
        self.mirrored
    }

    /// From now on the two halves of the garment fall each by itself: a hand has taken the
    /// cloth, and what it did to one half is not undone.
    pub fn fall_free(&mut self) {
        self.mirrored = false;
    }

    /// Colours of the triangles: dispatches of the strain in a substep.
    pub fn colours(&self) -> u32 {
        self.colours
    }

    /// Colours of the links: dispatches of one pass of the seams.
    pub fn link_colours(&self) -> u32 {
        self.link_colours
    }

    /// Dispatches a substep records for this garment: predict, one per colour of the
    /// triangles, bend and apply if it has hinges, `link_passes` times one per colour of
    /// the links ([`Passes::link_passes`]), bands if it has tapes, the collision
    /// [`SKIN_PASSES`] times if `collides` (a field is bound, [`SolverBindings::collides`]:
    /// it is not of the garment), velocity.
    pub fn dispatches_per_substep(&self, link_passes: u32, collides: bool) -> u32 {
        let nonempty = |workgroups: &[u32]| count(workgroups.iter().filter(|w| **w > 0).count());
        2 + nonempty(&self.colour_workgroups)
            + 2 * u32::from(self.hinges)
            + link_passes * nonempty(&self.link_workgroups)
            + u32::from(self.band_workgroups > 0)
            + SKIN_PASSES * u32::from(collides)
    }
}

/// Writes the uniform block of the passes to `uniforms` (through the queue: it is there at
/// the next submit). The `substeps` it was made with are those to give [`Solver::encode`].
pub fn write_uniforms(queue: &wgpu::Queue, uniforms: &wgpu::Buffer, block: &Uniforms) {
    queue.write_buffer(uniforms, 0, uniform_bytes(block));
}

/// Writes where the grid of `grid` is to the block `uniforms` of [`FIELD_BYTES`] (through
/// the queue: it is there at the next submit). The texels go to the texture with
/// `Queue::write_texture`, [`SdfGrid::bytes`] as they are. A grid without nodes is not a
/// field: bind none ([`SolverBuffers::field`]).
pub fn write_field(queue: &wgpu::Queue, uniforms: &wgpu::Buffer, grid: &SdfGrid) {
    let origin = grid.origin();
    let [nx, ny, nz] = grid.dims();
    // The same `1 / STEP_MM` the reference multiplies by.
    let floats = [origin.x, origin.y, origin.z, 1.0 / STEP_MM];
    // Two halves of sixteen bytes: `FIELD_BYTES`.
    let mut block = [0_u8; 32];
    block[..16].copy_from_slice(bytemuck::cast_slice(&floats));
    block[16..].copy_from_slice(bytemuck::cast_slice(&[nx, ny, nz, 0]));
    queue.write_buffer(uniforms, 0, &block);
}

/// A count of elements as `u32`; the garment is far from the edge ([`MAX_VERTICES`]).
fn count(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

fn uniform(binding: u32, dynamic: bool, bytes: u64) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::COMPUTE,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: dynamic,
            min_binding_size: NonZeroU64::new(bytes),
        },
        count: None,
    }
}

/// The field of the skin.
fn field_texture(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::COMPUTE,
        // Read with `textureLoad` only: no filter is asked of the format.
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: false },
            view_dimension: wgpu::TextureViewDimension::D3,
            multisampled: false,
        },
        count: None,
    }
}

impl Stage {
    fn new(
        device: &wgpu::Device,
        label: &'static str,
        source: &'static str,
        entry_point: &'static str,
        entries: &[wgpu::BindGroupLayoutEntry],
    ) -> Self {
        Self::with_second(device, label, source, entry_point, entries, None)
    }

    /// The same with a second bind group, of the layout given.
    fn with_second(
        device: &wgpu::Device,
        label: &'static str,
        source: &'static str,
        entry_point: &'static str,
        entries: &[wgpu::BindGroupLayoutEntry],
        second: Option<&wgpu::BindGroupLayout>,
    ) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some(label),
            source: wgpu::ShaderSource::Wgsl(source.into()),
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some(label),
            entries,
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some(label),
            bind_group_layouts: &[Some(&layout), second][..=usize::from(second.is_some())],
            immediate_size: 0,
        });
        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some(label),
            layout: Some(&pipeline_layout),
            module: &module,
            entry_point: Some(entry_point),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            cache: None,
        });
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

impl Solver {
    /// Compiles the shaders and makes the pipelines.
    #[allow(clippy::too_many_lines)] // one entry per pass
    pub fn new(device: &wgpu::Device) -> Self {
        let block = |binding| uniform(binding, false, UNIFORM_BYTES);
        let range = |binding| uniform(binding, true, RANGE_BYTES);
        Self {
            predict: Stage::new(
                device,
                "mou.sim.predict",
                include_str!("../shaders/predict.wgsl"),
                "predict_main",
                &[
                    block(0),
                    storage(1, false, VEC4_BYTES),
                    storage(2, false, VEC4_BYTES),
                    storage(3, false, VEC4_BYTES),
                ],
            ),
            strain: Stage::new(
                device,
                "mou.sim.strain",
                include_str!("../shaders/strain.wgsl"),
                "strain_main",
                &[
                    block(0),
                    range(1),
                    storage(2, false, VEC4_BYTES),
                    storage(3, false, VEC4_BYTES),
                    storage(4, true, U32_BYTES),
                    storage(5, true, REST_BYTES),
                    storage(6, true, U32_BYTES),
                ],
            ),
            bend: Stage::new(
                device,
                "mou.sim.bend",
                include_str!("../shaders/bend.wgsl"),
                "bend_main",
                &[
                    block(0),
                    storage(1, true, VEC4_BYTES),
                    storage(2, true, REST_BYTES),
                    // At least the two ends of one row.
                    storage(3, true, 2 * U32_BYTES),
                    storage(4, true, U32_BYTES),
                    storage(5, false, VEC4_BYTES),
                ],
            ),
            apply: Stage::new(
                device,
                "mou.sim.apply",
                include_str!("../shaders/apply.wgsl"),
                "apply_main",
                &[
                    storage(0, false, VEC4_BYTES),
                    storage(1, false, VEC4_BYTES),
                    storage(2, true, VEC4_BYTES),
                ],
            ),
            links: Stage::new(
                device,
                "mou.sim.links",
                include_str!("../shaders/sew.wgsl"),
                "sew_main",
                &[
                    block(0),
                    range(1),
                    storage(2, false, VEC4_BYTES),
                    storage(3, false, VEC4_BYTES),
                    storage(4, true, LINK_BYTES),
                ],
            ),
            weld_speeds: Stage::new(
                device,
                "mou.sim.weld_speeds",
                include_str!("../shaders/sew_speed.wgsl"),
                "sew_speed_main",
                &[
                    block(0),
                    range(1),
                    storage(2, true, VEC4_BYTES),
                    storage(3, false, VEC4_BYTES),
                    storage(4, true, LINK_BYTES),
                ],
            ),
            mirror: Stage::new(
                device,
                "mou.sim.mirror",
                include_str!("../shaders/mirror.wgsl"),
                "mirror_main",
                &[
                    storage(0, false, VEC4_BYTES),
                    storage(1, false, VEC4_BYTES),
                    storage(2, true, TWIN_BYTES),
                ],
            ),
            bands: Stage::new(
                device,
                "mou.sim.bands",
                include_str!("../shaders/band.wgsl"),
                "band_main",
                &[
                    block(0),
                    range(1),
                    storage(2, false, VEC4_BYTES),
                    storage(3, false, VEC4_BYTES),
                    storage(4, false, VEC4_BYTES),
                    storage(5, true, BAND_BYTES),
                    storage(6, true, U32_BYTES),
                ],
            ),
            collide: Self::collide_stage(device),
            finish: Self::finish_stage(device),
            velocity: Stage::new(
                device,
                "mou.sim.velocity",
                include_str!("../shaders/velocity.wgsl"),
                "velocity_main",
                &[
                    block(0),
                    storage(1, true, VEC4_BYTES),
                    storage(2, false, VEC4_BYTES),
                ],
            ),
        }
    }

    /// The collision: the block of the passes, where the field is, positions,
    /// displacements, and the field.
    fn collide_stage(device: &wgpu::Device) -> Stage {
        Stage::new(
            device,
            "mou.sim.collide",
            include_str!("../shaders/collide.wgsl"),
            "collide_main",
            &[
                uniform(0, false, UNIFORM_BYTES),
                uniform(1, false, FIELD_BYTES),
                storage(2, false, VEC4_BYTES),
                storage(3, false, VEC4_BYTES),
                field_texture(4),
            ],
        )
    }

    /// The end of a substep with the contact: the block of the passes, where the field is,
    /// velocities and the field; the second group is that of `apply_touch.wgsl`.
    fn finish_stage(device: &wgpu::Device) -> Stage {
        Stage::with_second(
            device,
            "mou.sim.finish",
            include_str!("../shaders/finish.wgsl"),
            "finish_main",
            &[
                uniform(0, false, UNIFORM_BYTES),
                uniform(1, false, FIELD_BYTES),
                storage(2, false, VEC4_BYTES),
                field_texture(3),
            ],
            Some(&touch::apply_layout(device)),
        )
    }

    /// Binds the buffers of a garment of `vertex_count` vertices. Call when a buffer is
    /// made or replaced or the vertex count changes, not in the frame.
    ///
    /// The per-vertex buffers are bound for exactly `vertex_count` elements and the
    /// offsets of the hinges for `vertex_count + 1`: what the buffers hold past them is
    /// neither read nor written. The others are bound whole: the colours, the rows, the
    /// links and the tapes say what is read ([`Plan`]).
    ///
    /// # Errors
    /// [`SolverError`] when there is no vertex, too many, or a buffer is short.
    #[allow(clippy::too_many_lines)] // one group per pass
    pub fn bind(
        &self,
        device: &wgpu::Device,
        buffers: &SolverBuffers<'_>,
        vertex_count: u32,
    ) -> Result<SolverBindings, SolverError> {
        if vertex_count == 0 {
            return Err(SolverError::Empty);
        }
        if vertex_count > MAX_VERTICES {
            return Err(SolverError::TooManyVertices);
        }
        let vertices = u64::from(vertex_count);
        let (per_vertex, offsets) = (vertices * VEC4_BYTES, (vertices + 1) * U32_BYTES);
        let state = [buffers.positions, buffers.vel, buffers.disp, buffers.delta];
        if !buffers.hold(per_vertex, offsets) {
            return Err(SolverError::BufferTooSmall);
        }
        let [pos, vel, disp, delta] = state;
        let block = |binding| sized(binding, buffers.uniforms, UNIFORM_BYTES);
        // The window the dynamic offset moves along the ranges.
        let range = |binding| sized(binding, buffers.ranges, RANGE_BYTES);
        let vertex = |binding, buffer| sized(binding, buffer, per_vertex);

        let predict = self.predict.group(
            device,
            "mou.sim.predict",
            &[block(0), vertex(1, pos), vertex(2, vel), vertex(3, disp)],
        );
        let strain = self.strain.group(
            device,
            "mou.sim.strain",
            &[
                block(0),
                range(1),
                vertex(2, pos),
                vertex(3, disp),
                whole(4, buffers.indices),
                whole(5, buffers.tri_rest),
                whole(6, buffers.tri_order),
            ],
        );
        let bend = buffers.hinges.map(|h| {
            [
                self.bend.group(
                    device,
                    "mou.sim.bend",
                    &[
                        block(0),
                        vertex(1, pos),
                        whole(2, h.hinges),
                        sized(3, h.vert_hinge_offsets, offsets),
                        whole(4, h.vert_hinge_entries),
                        vertex(5, delta),
                    ],
                ),
                self.apply.group(
                    device,
                    "mou.sim.apply",
                    &[vertex(0, pos), vertex(1, disp), vertex(2, delta)],
                ),
            ]
        });
        let links = buffers.links.map(|links| {
            self.links.group(
                device,
                "mou.sim.links",
                &[
                    block(0),
                    range(1),
                    vertex(2, pos),
                    vertex(3, disp),
                    whole(4, links),
                ],
            )
        });
        let weld_speeds = buffers.links.map(|links| {
            self.weld_speeds.group(
                device,
                "mou.sim.weld_speeds",
                &[
                    block(0),
                    range(1),
                    vertex(2, pos),
                    vertex(3, vel),
                    whole(4, links),
                ],
            )
        });
        // One rest vertex is as long as a place ([`TWIN_BYTES`]).
        let mirror = buffers
            .rest
            .filter(|rest| rest.size() >= per_vertex)
            .map(|rest| {
                self.mirror.group(
                    device,
                    "mou.sim.mirror",
                    &[vertex(0, pos), vertex(1, vel), vertex(2, rest)],
                )
            });
        let bands = buffers.bands.map(|b| {
            self.bands.group(
                device,
                "mou.sim.bands",
                &[
                    block(0),
                    range(1),
                    vertex(2, pos),
                    vertex(3, disp),
                    vertex(4, delta),
                    whole(5, b.bands),
                    whole(6, b.band_vertices),
                ],
            )
        });
        let velocity = self.velocity.group(
            device,
            "mou.sim.velocity",
            &[block(0), vertex(1, disp), vertex(2, vel)],
        );
        Ok(SolverBindings {
            predict,
            strain,
            bend,
            links,
            weld_speeds,
            mirror,
            bands,
            collide: self.collide_group(device, buffers, per_vertex),
            velocity,
            vertex_count,
            workgroups: vertex_count.div_ceil(WORKGROUP_SIZE),
        })
    }

    /// Binds the field of `buffers` again, or none, and nothing else: call when the texture
    /// of the field is made anew or the field comes or goes, not in the frame. `buffers`
    /// are those `bindings` was made with ([`Solver::bind`]).
    ///
    /// # Errors
    /// [`SolverError::BufferTooSmall`] when the positions or the displacements are shorter
    /// than the vertices bound or the block of the field than [`FIELD_BYTES`]; `bindings`
    /// then has no field.
    pub fn bind_field(
        &self,
        device: &wgpu::Device,
        bindings: &mut SolverBindings,
        buffers: &SolverBuffers<'_>,
    ) -> Result<(), SolverError> {
        bindings.collide = None;
        let per_vertex = u64::from(bindings.vertex_count) * VEC4_BYTES;
        if [buffers.positions, buffers.disp, buffers.vel]
            .iter()
            .any(|b| b.size() < per_vertex)
            || buffers.uniforms.size() < UNIFORM_BYTES
            || buffers
                .field
                .is_some_and(|f| f.uniforms.size() < FIELD_BYTES)
        {
            return Err(SolverError::BufferTooSmall);
        }
        bindings.collide = self.collide_group(device, buffers, per_vertex);
        Ok(())
    }

    /// The bind groups of the collision and of the end of a substep with the contact, if
    /// `buffers` has a field. The sizes are checked by the callers.
    fn collide_group(
        &self,
        device: &wgpu::Device,
        buffers: &SolverBuffers<'_>,
        per_vertex: u64,
    ) -> Option<[wgpu::BindGroup; 2]> {
        let field = buffers.field?;
        let texture = |binding| wgpu::BindGroupEntry {
            binding,
            resource: wgpu::BindingResource::TextureView(field.view),
        };
        let [block, place] = [
            sized(0, buffers.uniforms, UNIFORM_BYTES),
            sized(1, field.uniforms, FIELD_BYTES),
        ];
        Some([
            self.collide.group(
                device,
                "mou.sim.collide",
                &[
                    block.clone(),
                    place.clone(),
                    sized(2, buffers.positions, per_vertex),
                    sized(3, buffers.disp, per_vertex),
                    texture(4),
                ],
            ),
            self.finish.group(
                device,
                "mou.sim.finish",
                &[block, place, sized(2, buffers.vel, per_vertex), texture(3)],
            ),
        ])
    }

    /// Records one step on `encoder`: one compute pass named [`LABEL`] with
    /// `passes.substeps` substeps of [`Plan::dispatches_per_substep`] dispatches each, the
    /// links `passes.link_passes` times and the collision when a field is bound.
    /// Creates no buffer and no bind group.
    ///
    /// `plan` is that of the garment in the buffers of `bindings`, and the uniforms those
    /// of `passes.substeps` substeps ([`write_uniforms`]). `timestamp_writes` are those of
    /// the frame's timers for [`LABEL`] (`GpuTimers::compute_pass(solver::LABEL)` in
    /// `mou-render`), or `None`: one query for the whole step.
    pub fn encode(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        bindings: &SolverBindings,
        plan: &Plan,
        passes: Passes,
        timestamp_writes: Option<wgpu::ComputePassTimestampWrites<'_>>,
    ) {
        self.encode_touching(encoder, bindings, plan, passes, None, timestamp_writes);
    }

    /// [`Solver::encode`] with the contact of cloth on cloth (AC-T06): in every substep the
    /// [`TOUCH_DISPATCHES`](crate::gpu::touch::TOUCH_DISPATCHES) dispatches of
    /// [`Touch::encode_touch`] between the tapes and the skin, which keeps the last word
    /// (AC-D1), after the skin the dispatch of [`Touch::encode_settle`] that makes the
    /// contact inelastic (with a skin these two, the skin and the velocity are the one dispatch of
    /// `finish.wgsl`), and before the first pass of a substep the lists made again
    /// ([`Touch::encode_refresh`]) whenever they are `touching.refresh` substeps old. The
    /// reference is [`touch::step`](crate::touch::step) with
    /// [`TouchTuning::GPU`](crate::touch::TouchTuning::GPU).
    ///
    /// With `touching` `None`, or its `refresh` 0, the dispatches are those of
    /// [`Solver::encode`], one for one. Creates no buffer and no bind group.
    #[allow(clippy::too_many_lines)] // the passes of a substep, in their order
    pub fn encode_touching(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        bindings: &SolverBindings,
        plan: &Plan,
        passes: Passes,
        touching: Option<Touching<'_>>,
        timestamp_writes: Option<wgpu::ComputePassTimestampWrites<'_>>,
    ) {
        self.encode_grabbing(
            encoder,
            bindings,
            plan,
            passes,
            touching,
            None,
            timestamp_writes,
        );
    }

    /// As [`encode_touching`](Self::encode_touching), with the cloth taken with the mouse
    /// if `grabbing` is given: [`Grab::encode_grab`] in every substep after the
    /// prediction, so that the strain, the seams, the contact and the skin have the last
    /// word, and [`Grab::encode_seize`] before the first if it asks. Without it the pass
    /// is that of [`encode_touching`](Self::encode_touching), dispatch for dispatch.
    #[allow(clippy::too_many_arguments)] // the step, and its two guests
    #[allow(clippy::too_many_lines)]
    pub fn encode_grabbing(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        bindings: &SolverBindings,
        plan: &Plan,
        passes: Passes,
        touching: Option<Touching<'_>>,
        grabbing: Option<Grabbing<'_>>,
        timestamp_writes: Option<wgpu::ComputePassTimestampWrites<'_>>,
    ) {
        let mut touching = touching.filter(|touching| touching.refresh > 0);
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some(LABEL),
            timestamp_writes,
        });
        if let Some(grabbing) = grabbing.filter(|grabbing| grabbing.seize) {
            grabbing.grab.encode_seize(&mut pass, grabbing.bindings);
        }
        let vertices = bindings.workgroups;
        let colours = &plan.colour_workgroups[..plan.colours as usize];
        let links = &plan.link_workgroups[..plan.link_colours as usize];
        // Inside a compute pass every dispatch is a usage scope of its own: what one writes
        // the next reads.
        for _ in 0..passes.substeps.max(1) {
            // The lists of the contact from where the garment is before it moves.
            if let Some(touching) = &mut touching
                && *touching.age >= touching.refresh
            {
                // New lists are made; old ones only if the garment has moved since.
                if *touching.age == TOUCH_AGE_NEW {
                    touching.touch.encode_refresh(&mut pass, touching.bindings);
                } else {
                    touching
                        .touch
                        .encode_refresh_if_moved(&mut pass, touching.bindings);
                }
                *touching.age = 0;
            }

            pass.set_pipeline(&self.predict.pipeline);
            pass.set_bind_group(0, &bindings.predict, &[]);
            pass.dispatch_workgroups(vertices, 1, 1);

            if let Some(grabbing) = grabbing {
                grabbing
                    .grab
                    .encode_grab(&mut pass, grabbing.bindings, touching.is_some());
            }

            pass.set_pipeline(&self.strain.pipeline);
            for (slot, &workgroups) in (0..).zip(colours) {
                if workgroups > 0 {
                    pass.set_bind_group(0, &bindings.strain, &[slot * RANGE_STRIDE]);
                    pass.dispatch_workgroups(workgroups, 1, 1);
                }
            }

            if plan.hinges
                && let Some([bend, apply]) = &bindings.bend
            {
                pass.set_pipeline(&self.bend.pipeline);
                pass.set_bind_group(0, bend, &[]);
                pass.dispatch_workgroups(vertices, 1, 1);
                pass.set_pipeline(&self.apply.pipeline);
                pass.set_bind_group(0, apply, &[]);
                pass.dispatch_workgroups(vertices, 1, 1);
            }

            // The seams and the cords, colour after colour, as many times as asked
            // (`cpu::links`, `Tuning::link_passes`).
            if plan.link_colours > 0
                && let Some(group) = &bindings.links
            {
                pass.set_pipeline(&self.links.pipeline);
                for _ in 0..passes.link_passes {
                    for (slot, &workgroups) in (LINK_SLOT..).zip(links) {
                        if workgroups > 0 {
                            pass.set_bind_group(0, group, &[slot * RANGE_STRIDE]);
                            pass.dispatch_workgroups(workgroups, 1, 1);
                        }
                    }
                }
            }

            if plan.band_workgroups > 0
                && let Some(bands) = &bindings.bands
            {
                pass.set_pipeline(&self.bands.pipeline);
                pass.set_bind_group(0, bands, &[BAND_SLOT * RANGE_STRIDE]);
                pass.dispatch_workgroups(plan.band_workgroups, 1, 1);
            }

            // Cloth on cloth, after everything that pulls the garment and before the skin
            // (`touch::substep_seen`).
            if let Some(touching) = &mut touching {
                *touching.age = touching.age.saturating_add(1);
                // What is left of the substep is each vertex on its own: one dispatch. With
                // the cloth in the hand, and without a skin, the passes one by one.
                if grabbing.is_none()
                    && let Some([_, finish]) = &bindings.collide
                {
                    touching.touch.encode_contacts(&mut pass, touching.bindings);
                    pass.set_pipeline(&self.finish.pipeline);
                    pass.set_bind_group(0, finish, &[]);
                    pass.set_bind_group(1, touching.bindings.apply_group(), &[]);
                    pass.dispatch_workgroups(vertices, 1, 1);
                    continue;
                }
                touching.touch.encode_touch(&mut pass, touching.bindings);
            }

            // The skin, after everything that moves a vertex (`cpu::collide`), as many
            // times as the reference runs it: the second dispatch finds a vertex where
            // the first left it.
            if let Some([collide, _]) = &bindings.collide {
                pass.set_pipeline(&self.collide.pipeline);
                pass.set_bind_group(0, collide, &[]);
                for _ in 0..SKIN_PASSES {
                    pass.dispatch_workgroups(vertices, 1, 1);
                }
            }

            // The contact gives back no speed: counted once the skin has had its word.
            if let Some(touching) = &touching {
                touching.touch.encode_settle(&mut pass, touching.bindings);
            }

            pass.set_pipeline(&self.velocity.pipeline);
            pass.set_bind_group(0, &bindings.velocity, &[]);
            pass.dispatch_workgroups(vertices, 1, 1);
        }
        // What is sewn together has one speed at the end of the step: what the rest is read from
        // ([`crate::cpu::weld_speeds`]).
        if plan.shared_speed
            && let Some(group) = &bindings.weld_speeds
        {
            pass.set_pipeline(&self.weld_speeds.pipeline);
            for (slot, &workgroups) in (LINK_SLOT..).zip(links) {
                if workgroups > 0 {
                    pass.set_bind_group(0, group, &[slot * RANGE_STRIDE]);
                    pass.dispatch_workgroups(workgroups, 1, 1);
                }
            }
        }
        // The two halves as one, last of all ([`crate::cpu::mirror`]); not under a hand, which
        // holds one of them.
        if plan.mirrored
            && grabbing.is_none()
            && let Some(group) = &bindings.mirror
        {
            pass.set_pipeline(&self.mirror.pipeline);
            pass.set_bind_group(0, group, &[]);
            pass.dispatch_workgroups(vertices, 1, 1);
        }
    }
}
