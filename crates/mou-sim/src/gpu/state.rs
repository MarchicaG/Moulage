//! The GPU buffers of the garment, on the device the renderer draws with (D66, M4-T09).
//!
//! [`ClothState`] owns one buffer per packed array of the [`Garment`] (positions, normals,
//! rest, indices, triangle rests, colour order, the two CSR, hinges, links, the tapes and
//! their loops). The positions, normals and rest buffers are the vertex buffers of the
//! renderer and the indices its index buffer: `mou-core` hands their handles on
//! (`Renderer::set_cloth`) and nothing is read back.
//!
//! It owns as well what only the solver touches (M4-T13): the velocities, the displacements
//! of the substep and the scratch of the gathers ([`Work`]), one `vec4<f32>` per vertex each,
//! and the two small uniform buffers of [`solver`].
//!
//! **Life cycle.** [`ClothState::sync`] does something only when the revision of the garment
//! changed: it writes the bytes of the garment into the buffers in place, and makes a buffer
//! anew only when the garment no longer fits (capacity grows only, by powers of two). Then,
//! and only then, the normals pass and the solver are bound again. A frame at steady state
//! makes no buffer and no bind group: [`ClothState::encode_normals`] and
//! [`ClothState::encode_solve`] only record. A packed array with no bytes (a garment with no
//! seam has no links, one with no tape neither `bands` nor `band_vertices`) makes no buffer.
//!
//! Every new revision starts at rest where it was packed: the positions are written again,
//! the velocities and the displacements are zeroed, and the dispatches of the solver are
//! planned again ([`Plan`]), because the colours of a garment may change while its buffers
//! stay.
//!
//! **Steps and rest** (M4-T17). [`ClothState::encode_step`] records one step of the solver
//! with uniforms of its own: the block of each step of a frame goes to a slot of a small
//! ring ([`MAX_STEPS_PER_FRAME`] slots) and is copied into the uniforms in the encoder
//! before its pass, so that several steps in one frame each see their growth and ramp. The
//! pass of [`rest`](crate::gpu::rest) reduces the velocities to the fastest vertex and reads it back without
//! waiting ([`ClothState::encode_rest`], [`ClothState::take_rest`]); it is bound with the
//! solver.
//!
//! **The skin** (M4-T15). The state owns the 3D texture of the distance field of the body
//! and the small block that places it. [`ClothState::set_field`] writes a grid into them
//! when the body changes, in place: a texture is made anew only when the grid outgrows it
//! on some axis (it grows only, by [`FIELD_GROW_NODES`]), and then, and when the field
//! comes or goes, the bind group of the collision alone is made again. The field does not
//! belong to the garment: a new garment keeps it, and a new field leaves the garment as it
//! is.
//!
//! **The contact of cloth on cloth** (AC-T07). A garment packed with the lists of the
//! contact ([`pack_touch`](crate::pack::pack_touch)) has the buffers of [`touch`] too, by
//! the same rule: made only when outgrown, bound again and its lists emptied at every new
//! revision. The steps run it once [`ClothState::set_touch`] gave it a fabric; another
//! fabric keeps the lists. If the device holds the garment but not its contact, the garment
//! falls without it and [`ClothState::touch_refused`] says why.
//!
//! **The hand.** The state owns what takes the cloth with the mouse too ([`grab`]):
//! [`ClothState::encode_pick`] and [`ClothState::take_pick`] find the triangle under a ray
//! without waiting, [`ClothState::hold`] takes the cloth there, [`ClothState::pull`] moves
//! it, [`ClothState::release`] lets it go. Nothing held, a step is what it was without. A
//! new revision lets go. The hand is bound to the rows of the contact of the garment, and
//! bound again when they are made anew: by them it gives where the cloth within its reach
//! is pressed into another layer ([`ClothState::hand_feels`]).
//!
//! [`touch`]: crate::gpu::touch
//! [`grab`]: crate::gpu::grab

mod hand;

use std::num::NonZeroU64;

use glam::Vec3;

use self::hand::Hand;
use crate::cpu::{Fabric, Uniforms};
use crate::gpu::contact::Contact;
use crate::gpu::normals::{self, Normals, NormalsBindings, NormalsBuffers, NormalsError};
use crate::gpu::rest::{Reading, Rest, RestBindings, RestError};
use crate::gpu::solver::{
    self, BandBuffers, FieldBuffers, HingeBuffers, Passes, Plan, Solver, SolverBindings,
    SolverBuffers, SolverError,
};
use crate::gpu::touch::TouchError;
use crate::grab::PickHit;
use crate::pack::{Garment, PASSES, TOUCH_PASSES};
use crate::sdf::{MAX_DIM, SdfGrid};

pub use self::hand::{LEASH_MM, PICK_LABEL};

/// Usages of the per-vertex buffers the renderer draws from (positions, normals, rest): drawn,
/// read and written in compute, written by the queue. The same as `CLOTH_POSITION_USAGES`,
/// `CLOTH_NORMAL_USAGES` and `CLOTH_REST_USAGES` of `mou-render`, which this crate cannot
/// name; `mou-core` checks that they contain them. With the feature `test-util` they can be
/// copied out too, for the tests that read them back (D71); the product copies out the positions
/// alone ([`POSITION_USAGES`]).
pub const VERTEX_USAGES: wgpu::BufferUsages = wgpu::BufferUsages::VERTEX
    .union(wgpu::BufferUsages::STORAGE)
    .union(wgpu::BufferUsages::COPY_DST)
    .union(TEST_READBACK);

/// Usages of the positions: they are copied out in the product too, once when a garment with a
/// flounce comes to rest ([`Look`](crate::gpu::look::Look)).
pub const POSITION_USAGES: wgpu::BufferUsages = VERTEX_USAGES.union(wgpu::BufferUsages::COPY_SRC);

/// `COPY_SRC` with the feature `test-util`, nothing without.
#[cfg(feature = "test-util")]
pub(crate) const TEST_READBACK: wgpu::BufferUsages = wgpu::BufferUsages::COPY_SRC;
#[cfg(not(feature = "test-util"))]
pub(crate) const TEST_READBACK: wgpu::BufferUsages = wgpu::BufferUsages::empty();

/// The most steps of the solver one frame records ([`ClothState::encode_step`]).
pub const MAX_STEPS_PER_FRAME: u32 = 4;
/// Usages of the index buffer: drawn and read in compute (`CLOTH_INDEX_USAGES`).
pub const INDEX_USAGES: wgpu::BufferUsages = wgpu::BufferUsages::INDEX
    .union(wgpu::BufferUsages::STORAGE)
    .union(wgpu::BufferUsages::COPY_DST);
/// Usages of the buffers only the solver reads.
pub const STORAGE_USAGES: wgpu::BufferUsages =
    wgpu::BufferUsages::STORAGE.union(wgpu::BufferUsages::COPY_DST);

/// Usages of the buffers of [`Work`]: the solver reads and writes them, the queue zeroes
/// them, and whoever measures the solver copies them out (the tests; nothing in a frame).
pub const WORK_USAGES: wgpu::BufferUsages = STORAGE_USAGES.union(wgpu::BufferUsages::COPY_SRC);

/// The smallest buffer made: one `vec4<f32>`.
pub(crate) const MIN_BYTES: u64 = 16;

/// Bytes of an element of a [`Work`] buffer (`vec4<f32>`).
const WORK_ELEMENT_BYTES: u64 = 16;

/// The texture of the field is made a whole number of these nodes a side, so that a body
/// that grows by a few millimetres does not make another: 96 mm.
pub const FIELD_GROW_NODES: u32 = 16;

/// A per-vertex buffer of the solver that is not packed with the garment: it starts at
/// zero at every new revision.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub enum Work {
    /// Velocities, mm/s.
    Vel,
    /// The displacement accumulated in the substep (the `prev` of D66).
    Disp,
    /// Scratch of the gathers.
    Delta,
}

/// Number of [`Work`] buffers.
pub const WORKS: usize = 3;

const WORK_LABELS: [&str; WORKS] = ["mou.cloth.vel", "mou.cloth.disp", "mou.cloth.delta"];

/// A packed array of the garment, in the order of
/// [`GarmentBytes::all`](crate::pack::GarmentBytes::all).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub enum Slot {
    Positions,
    Normals,
    Rest,
    Indices,
    TriRest,
    TriOrder,
    VertTriOffsets,
    VertTriEntries,
    Hinges,
    VertHingeOffsets,
    VertHingeEntries,
    Links,
    /// One [`Band`](crate::cpu::Band) per tape; none for a garment without tapes.
    Bands,
    /// The loops of the tapes; none for a garment without tapes.
    BandVertices,
}

/// Number of [`Slot`]s.
pub const SLOTS: usize = 14;

const LABELS: [&str; SLOTS] = [
    "mou.cloth.positions",
    "mou.cloth.normals",
    "mou.cloth.rest",
    "mou.cloth.indices",
    "mou.cloth.tri_rest",
    "mou.cloth.tri_order",
    "mou.cloth.vert_tri_offsets",
    "mou.cloth.vert_tri_entries",
    "mou.cloth.hinges",
    "mou.cloth.vert_hinge_offsets",
    "mou.cloth.vert_hinge_entries",
    "mou.cloth.links",
    "mou.cloth.bands",
    "mou.cloth.band_vertices",
];

const USAGES: [wgpu::BufferUsages; SLOTS] = [
    POSITION_USAGES,
    VERTEX_USAGES,
    VERTEX_USAGES,
    INDEX_USAGES,
    STORAGE_USAGES,
    STORAGE_USAGES,
    STORAGE_USAGES,
    STORAGE_USAGES,
    STORAGE_USAGES,
    STORAGE_USAGES,
    STORAGE_USAGES,
    STORAGE_USAGES,
    STORAGE_USAGES,
    STORAGE_USAGES,
];

// The tests cannot see this one missing: with `test-util` every buffer drawn from has it.
const _: () = assert!(USAGES[Slot::Positions as usize].contains(wgpu::BufferUsages::COPY_SRC));

/// A device limit the simulation needs and the device does not have (D74).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LimitsError {
    /// Name of the limit, as in `wgpu::Limits`.
    pub limit: &'static str,
    /// What the simulation needs.
    pub needed: u64,
    /// What the device has.
    pub device: u64,
}

impl std::fmt::Display for LimitsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "device limit {} is {}, the simulation needs {}",
            self.limit, self.device, self.needed
        )
    }
}

impl std::error::Error for LimitsError {}

/// The storage buffers the busiest pass binds, of the solver ([`PASSES`]) or of the contact
/// of cloth on cloth ([`TOUCH_PASSES`]).
pub fn storage_buffers_needed() -> u32 {
    let most = PASSES
        .iter()
        .chain(&TOUCH_PASSES)
        .map(crate::pack::Pass::storage_buffers)
        .max()
        .unwrap_or(0);
    u32::try_from(most).unwrap_or(u32::MAX)
}

/// Checks the limits of a device against what the passes of the simulation need, whatever
/// the garment: storage buffers per pass, the workgroup size, one bind group. The sizes that
/// depend on the garment are checked by [`ClothState::sync`].
///
/// # Errors
/// The first limit that falls short.
pub fn check_limits(limits: &wgpu::Limits) -> Result<(), LimitsError> {
    let checks = [
        (
            "max_storage_buffers_per_shader_stage",
            storage_buffers_needed(),
            limits.max_storage_buffers_per_shader_stage,
        ),
        (
            "max_compute_workgroup_size_x",
            normals::WORKGROUP_SIZE.max(solver::WORKGROUP_SIZE),
            limits.max_compute_workgroup_size_x,
        ),
        (
            "max_compute_invocations_per_workgroup",
            normals::WORKGROUP_SIZE.max(solver::WORKGROUP_SIZE),
            limits.max_compute_invocations_per_workgroup,
        ),
        ("max_bind_groups", 1, limits.max_bind_groups),
        // The block of the passes and the range of a colour (`solver`).
        (
            "max_uniform_buffers_per_shader_stage",
            2,
            limits.max_uniform_buffers_per_shader_stage,
        ),
        (
            "max_dynamic_uniform_buffers_per_pipeline_layout",
            1,
            limits.max_dynamic_uniform_buffers_per_pipeline_layout,
        ),
        // The field of the skin: one 3D texture as large as a grid may be, no sampler.
        (
            "max_texture_dimension_3d",
            MAX_DIM,
            limits.max_texture_dimension_3d,
        ),
        (
            "max_sampled_textures_per_shader_stage",
            1,
            limits.max_sampled_textures_per_shader_stage,
        ),
    ];
    for (limit, needed, device) in checks {
        if device < needed {
            return Err(LimitsError {
                limit,
                needed: u64::from(needed),
                device: u64::from(device),
            });
        }
    }
    Ok(())
}

/// Why a garment cannot go on the GPU.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StateError {
    /// A buffer of the garment is larger than the device binds or makes.
    Limits(LimitsError),
    /// The normals pass cannot bind the garment (no vertex, too many).
    Normals(NormalsError),
    /// The solver cannot bind or plan the garment (no triangle, too many colours).
    Solver(SolverError),
    /// The pass of the rest cannot bind the velocities.
    Rest(RestError),
    /// The contact of cloth on cloth cannot run the garment ([`ClothState::touch_refused`]):
    /// never an error of [`ClothState::sync`].
    Touch(TouchError),
}

impl std::fmt::Display for StateError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Limits(e) => e.fmt(f),
            Self::Normals(e) => e.fmt(f),
            Self::Solver(e) => e.fmt(f),
            Self::Rest(e) => e.fmt(f),
            Self::Touch(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for StateError {}

/// The handles the renderer draws the garment from (`mou_render::ClothBuffers`).
#[derive(Clone, Copy, Debug)]
pub struct DrawBuffers<'a> {
    pub positions: &'a wgpu::Buffer,
    pub normals: &'a wgpu::Buffer,
    pub rest: &'a wgpu::Buffer,
    pub indices: &'a wgpu::Buffer,
    /// Indices to draw: three per triangle.
    pub index_count: u32,
}

/// The garment on the GPU. See the [module docs](self).
#[derive(Debug)]
pub struct ClothState {
    normals: Normals,
    solver: Solver,
    buffers: [Option<wgpu::Buffer>; SLOTS],
    work: [Option<wgpu::Buffer>; WORKS],
    /// The block of the passes of the solver ([`solver::UNIFORM_BYTES`]).
    uniforms: wgpu::Buffer,
    /// The ranges of the colours ([`solver::RANGES_BYTES`]).
    ranges: wgpu::Buffer,
    /// The blocks of the steps of a frame, a slot of [`solver::RANGE_STRIDE`] bytes each:
    /// copied into `uniforms` before each step.
    steps: wgpu::Buffer,
    /// Where the grid of the field is ([`solver::FIELD_BYTES`]).
    field_uniforms: wgpu::Buffer,
    /// The texture of the field, its view and its nodes a side; `None` before the first.
    field: Option<(wgpu::Texture, wgpu::TextureView, [u32; 3])>,
    /// Whether the texture holds a field: not before the first, nor after an empty grid.
    collides: bool,
    bindings: Option<NormalsBindings>,
    solver_bindings: Option<SolverBindings>,
    /// The pass that reads the fastest vertex back, and the velocities bound for it.
    rest: Rest,
    rest_bindings: Option<RestBindings>,
    /// The contact of cloth on cloth, and why the garment in the buffers has none.
    contact: Contact,
    touch_refused: Option<StateError>,
    /// The cloth taken with the mouse.
    hand: Hand,
    /// What a step dispatches for the garment in the buffers.
    plan: Option<Plan>,
    /// Revision of the garment in the buffers; `None` before the first.
    revision: Option<u64>,
    vertex_count: u32,
    index_count: u32,
    /// Moves whenever a buffer is made anew or the counts change: whoever was given the
    /// handles gets them again.
    generation: u64,
}

impl ClothState {
    /// The pipelines of the normals pass, of the solver and of the contact, and their uniform
    /// buffers; no buffer of a garment yet. Call once per device, after [`check_limits`].
    pub fn new(device: &wgpu::Device) -> Self {
        let uniform = |label, size| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size,
                usage: solver::UNIFORM_USAGES,
                mapped_at_creation: false,
            })
        };
        Self {
            normals: Normals::new(device),
            solver: Solver::new(device),
            buffers: Default::default(),
            work: Default::default(),
            uniforms: uniform("mou.cloth.uniforms", solver::UNIFORM_BYTES),
            ranges: uniform("mou.cloth.ranges", solver::RANGES_BYTES),
            steps: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("mou.cloth.steps"),
                size: u64::from(MAX_STEPS_PER_FRAME) * u64::from(solver::RANGE_STRIDE),
                usage: wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            field_uniforms: uniform("mou.cloth.field", solver::FIELD_BYTES),
            field: None,
            collides: false,
            bindings: None,
            solver_bindings: None,
            rest: Rest::new(device),
            rest_bindings: None,
            contact: Contact::new(device),
            touch_refused: None,
            hand: Hand::new(device),
            plan: None,
            revision: None,
            vertex_count: 0,
            index_count: 0,
            generation: 0,
        }
    }

    /// Puts `garment` on the GPU if `revision` is not the one already there; returns whether
    /// it wrote anything (the picture changed). The bytes are written in place; a buffer is
    /// made anew only when the garment outgrows it, and then the normals pass and the solver
    /// are bound again. The garment starts at rest: velocities and displacements are zeroed.
    ///
    /// # Errors
    /// [`StateError`] when a buffer would be larger than the device allows or the normals
    /// or the solver cannot be bound. The state is then empty ([`ClothState::draw`] is
    /// `None`) until a garment of another revision goes on.
    pub fn sync(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        revision: u64,
        garment: &Garment,
    ) -> Result<bool, StateError> {
        if self.revision == Some(revision) {
            return Ok(false);
        }
        self.revision = Some(revision);
        let result = self.write(device, queue, garment);
        if result.is_err() {
            self.bindings = None;
            self.solver_bindings = None;
            self.rest_bindings = None;
            self.contact.drop_garment();
            self.hand.drop_garment();
            self.touch_refused = None;
            self.plan = None;
            if self.vertex_count != 0 || self.index_count != 0 {
                self.generation += 1;
            }
            self.vertex_count = 0;
            self.index_count = 0;
        }
        result.map(|()| true)
    }

    /// Writes the hinges of `garment` over those on the GPU: for a garment that is the one
    /// there but for how stiff its hinges are ([`Garment::same_but_stiffness`]). Nothing
    /// else is touched: the garment stays where it is, with its velocities. Returns
    /// whether it wrote; `false` with no garment there or one with other hinges.
    pub fn write_hinges(&self, queue: &wgpu::Queue, garment: &Garment) -> bool {
        let bytes = garment.bytes().hinges;
        let there = self.revision.is_some() && self.vertex_count == count(garment.vertex_count());
        match self.buffer(Slot::Hinges) {
            Some(buffer) if there && !bytes.is_empty() && buffer.size() >= bytes.len() as u64 => {
                queue.write_buffer(buffer, 0, bytes);
                true
            }
            _ => false,
        }
    }

    fn write(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        garment: &Garment,
    ) -> Result<(), StateError> {
        // One slot per packed array: the type says they are as many.
        let bytes: [&[u8]; SLOTS] = garment.bytes().all();
        let [vertex_count, index_count] =
            [garment.vertex_count(), garment.indices.len()].map(count);
        if vertex_count > normals::MAX_VERTICES {
            return Err(StateError::Normals(NormalsError::TooManyVertices));
        }
        let limits = device.limits();
        let largest = limits
            .max_buffer_size
            .min(limits.max_storage_buffer_binding_size);
        for data in bytes {
            let len = data.len() as u64;
            if len > largest {
                return Err(StateError::Limits(LimitsError {
                    limit: "max_storage_buffer_binding_size",
                    needed: len,
                    device: largest,
                }));
            }
        }

        let mut fresh = false;
        for ((slot, data), (label, usage)) in self
            .buffers
            .iter_mut()
            .zip(bytes)
            .zip(LABELS.into_iter().zip(USAGES))
        {
            let len = data.len() as u64;
            if len == 0 {
                // No buffer of no bytes; one made for an earlier garment stays.
                continue;
            }
            if slot.as_ref().is_none_or(|b| b.size() < len) {
                *slot = Some(device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some(label),
                    size: len.next_power_of_two().max(MIN_BYTES).min(largest),
                    usage,
                    mapped_at_creation: false,
                }));
                fresh = true;
            }
            if let Some(buffer) = slot {
                queue.write_buffer(buffer, 0, data);
            }
        }

        // The solver's own per-vertex buffers: made zeroed, zeroed again at every revision.
        let per_vertex = u64::from(vertex_count) * WORK_ELEMENT_BYTES;
        if per_vertex > largest {
            return Err(StateError::Limits(LimitsError {
                limit: "max_storage_buffer_binding_size",
                needed: per_vertex,
                device: largest,
            }));
        }
        for (slot, label) in self.work.iter_mut().zip(WORK_LABELS) {
            let Some(bytes) = NonZeroU64::new(per_vertex) else {
                continue;
            };
            match slot {
                Some(buffer) if buffer.size() >= per_vertex => {
                    if let Some(mut view) = queue.write_buffer_with(buffer, 0, bytes) {
                        view.slice(..).fill(0);
                    }
                }
                _ => {
                    // wgpu hands out zeroed buffers.
                    *slot = Some(device.create_buffer(&wgpu::BufferDescriptor {
                        label: Some(label),
                        size: per_vertex.next_power_of_two().max(MIN_BYTES).min(largest),
                        usage: WORK_USAGES,
                        mapped_at_creation: false,
                    }));
                    fresh = true;
                }
            }
        }

        let bound = self.bindings.is_some()
            && self.solver_bindings.is_some()
            && self.rest_bindings.is_some();
        if fresh || !bound || vertex_count != self.vertex_count {
            self.bind(device, vertex_count)?;
        }
        // At every revision: the colours may have changed while the buffers stayed.
        self.plan = Some(Plan::write(queue, &self.ranges, garment).map_err(StateError::Solver)?);
        let other = vertex_count != self.vertex_count || index_count != self.index_count;
        if fresh || other {
            self.generation += 1;
        }
        self.hand.let_go();
        self.vertex_count = vertex_count;
        self.index_count = index_count;
        self.sync_contact(device, queue, garment);
        // After the contact: the hand reads its rows, which may have been made anew, or
        // be there for the first time, with every other buffer as it was.
        let rows = self.contact.rows().map(|(_, made)| made);
        if fresh || other || !self.hand.bound_to(rows) {
            self.bind_hand(device, [vertex_count, index_count / 3]);
        }
        Ok(())
    }

    /// The hand on the buffers of a garment of `counts` vertices and triangles, and on the
    /// rows of its contact if it has one.
    fn bind_hand(&mut self, device: &wgpu::Device, counts: [u32; 2]) {
        if let (Some(positions), Some(disp), Some(delta), Some(indices)) = (
            self.buffers[Slot::Positions as usize].as_ref(),
            self.work[Work::Disp as usize].as_ref(),
            self.work[Work::Delta as usize].as_ref(),
            self.buffers[Slot::Indices as usize].as_ref(),
        ) {
            let buffers = [positions, disp, delta, indices];
            self.hand.bind(device, buffers, self.contact.rows(), counts);
        }
    }

    /// The contact of `garment`, just written: off until [`ClothState::set_touch`]. A garment
    /// without lists has none; one whose contact does not fit falls without it.
    fn sync_contact(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, garment: &Garment) {
        self.touch_refused = None;
        if !garment.touches() {
            self.contact.drop_garment();
            return;
        }
        let Some(solver) = solver_buffers(
            &self.buffers,
            &self.work,
            &self.uniforms,
            &self.ranges,
            None,
        ) else {
            self.contact.drop_garment();
            return;
        };
        self.touch_refused = self.contact.sync(device, queue, garment, &solver).err();
    }

    /// The contact of cloth on cloth on, in `fabric`, from the next step (AC-T07): writes its
    /// two small uniform blocks through the queue, and keeps the lists. Call when a garment
    /// went on ([`ClothState::sync`], which leaves the contact off) and when the fabric
    /// changes, never in the frame: it reads every triangle of `garment`, the one of the
    /// last sync. Returns whether the garment has a contact.
    pub fn set_touch(&mut self, queue: &wgpu::Queue, garment: &Garment, fabric: &Fabric) -> bool {
        solver_buffers(
            &self.buffers,
            &self.work,
            &self.uniforms,
            &self.ranges,
            None,
        )
        .is_some_and(|solver| self.contact.write(queue, garment, fabric, &solver))
    }

    /// The next `steps` steps leave the contact out, on or not: for a garment whose pose
    /// already crosses itself, which the contact would hold crossed. Call after
    /// [`ClothState::sync`], which asks for none.
    pub fn delay_touch(&mut self, steps: u32) {
        self.contact.delay(steps);
    }

    /// The contact off, its lists forgotten, until [`ClothState::set_touch`].
    pub fn stop_touch(&mut self, queue: &wgpu::Queue) {
        if let Some(solver) = solver_buffers(
            &self.buffers,
            &self.work,
            &self.uniforms,
            &self.ranges,
            None,
        ) {
            self.contact.stop(queue, &solver);
        }
    }

    /// Whether the steps keep cloth off cloth.
    pub fn touches(&self) -> bool {
        self.contact.on()
    }

    /// Why the garment in the buffers, packed with the lists of the contact, falls without
    /// it: too large for the device, or for a dispatch.
    pub fn touch_refused(&self) -> Option<StateError> {
        self.touch_refused
    }

    /// The bind groups of the normals, the solver and the rest, made anew for the buffers
    /// there are and `vertex_count` vertices.
    fn bind(&mut self, device: &wgpu::Device, vertex_count: u32) -> Result<(), StateError> {
        self.bindings = None;
        self.solver_bindings = None;
        self.rest_bindings = None;
        let buffers = self.normals_buffers().ok_or(NormalsError::Empty);
        let bindings = buffers
            .and_then(|b| self.normals.bind(device, &b, vertex_count))
            .map_err(StateError::Normals)?;
        self.bindings = Some(bindings);
        let buffers = self.solver_buffers().ok_or(SolverError::Empty);
        let bindings = buffers
            .and_then(|b| self.solver.bind(device, &b, vertex_count))
            .map_err(StateError::Solver)?;
        self.solver_bindings = Some(bindings);
        let vel = self
            .work(Work::Vel)
            .ok_or(StateError::Solver(SolverError::Empty))?;
        let pos = self
            .buffer(Slot::Positions)
            .ok_or(StateError::Solver(SolverError::Empty))?;
        let bindings = self
            .rest
            .bind(device, vel, pos, vertex_count)
            .map_err(StateError::Rest)?;
        self.rest_bindings = Some(bindings);
        Ok(())
    }

    fn normals_buffers(&self) -> Option<NormalsBuffers<'_>> {
        Some(NormalsBuffers {
            positions: self.buffer(Slot::Positions)?,
            indices: self.buffer(Slot::Indices)?,
            vert_tri_offsets: self.buffer(Slot::VertTriOffsets)?,
            vert_tri_entries: self.buffer(Slot::VertTriEntries)?,
            normals: self.buffer(Slot::Normals)?,
        })
    }

    fn solver_buffers(&self) -> Option<SolverBuffers<'_>> {
        solver_buffers(
            &self.buffers,
            &self.work,
            &self.uniforms,
            &self.ranges,
            self.field_buffers(),
        )
    }

    fn field_buffers(&self) -> Option<FieldBuffers<'_>> {
        let (_, view, _) = self.field.as_ref().filter(|_| self.collides)?;
        Some(FieldBuffers {
            uniforms: &self.field_uniforms,
            view,
        })
    }

    /// Puts the distance field of the skin on the GPU; returns whether a texture was made
    /// for it. Call when the body changes, never in the frame: it writes the whole grid
    /// (megabytes). The texels and the block that places them are written in place; a
    /// texture is made anew only when the grid has more nodes on some axis than the one
    /// there, and then the collision is bound again. A grid without nodes takes the
    /// collision away and keeps the texture.
    ///
    /// The garment in the buffers stays as it is, moving or at rest.
    ///
    /// # Errors
    /// [`StateError::Limits`] when the grid has more nodes on an axis than the device makes
    /// a 3D texture of, [`StateError::Solver`] when the collision cannot be bound. There is
    /// no collision then, until another field goes on.
    pub fn set_field(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        grid: &SdfGrid,
    ) -> Result<bool, StateError> {
        let result = self.write_field(device, queue, grid);
        if result.is_err() {
            self.collides = false;
            if let Some(bindings) = &mut self.solver_bindings {
                bindings.clear_field();
            }
        }
        result
    }

    fn write_field(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        grid: &SdfGrid,
    ) -> Result<bool, StateError> {
        let dims = grid.dims();
        let was = self.collides;
        let mut fresh = false;
        if grid.is_empty() {
            self.collides = false;
        } else {
            let largest = device.limits().max_texture_dimension_3d;
            if let Some(&needed) = dims.iter().find(|n| **n > largest) {
                return Err(StateError::Limits(LimitsError {
                    limit: "max_texture_dimension_3d",
                    needed: u64::from(needed),
                    device: u64::from(largest),
                }));
            }
            let held = self.field.as_ref().map_or([0; 3], |f| f.2);
            if dims.iter().zip(held).any(|(n, h)| *n > h) {
                let size: [u32; 3] = std::array::from_fn(|k| {
                    dims[k]
                        .next_multiple_of(FIELD_GROW_NODES)
                        .max(held[k])
                        .min(largest)
                });
                let texture = device.create_texture(&wgpu::TextureDescriptor {
                    label: Some("mou.cloth.field"),
                    size: wgpu::Extent3d {
                        width: size[0],
                        height: size[1],
                        depth_or_array_layers: size[2],
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D3,
                    format: solver::FIELD_FORMAT,
                    usage: solver::FIELD_USAGES,
                    view_formats: &[],
                });
                let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
                self.field = Some((texture, view, size));
                fresh = true;
            }
            let Some((texture, ..)) = &self.field else {
                return Ok(false);
            };
            // What the texture holds past the grid is an earlier field's, or nothing: the
            // block says how much of it is read.
            queue.write_texture(
                texture.as_image_copy(),
                grid.bytes(),
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(2 * dims[0]),
                    rows_per_image: Some(dims[1]),
                },
                wgpu::Extent3d {
                    width: dims[0],
                    height: dims[1],
                    depth_or_array_layers: dims[2],
                },
            );
            solver::write_field(queue, &self.field_uniforms, grid);
            self.collides = true;
        }
        if (fresh || was != self.collides)
            && let Some(mut bindings) = self.solver_bindings.take()
        {
            // Out of the state while the buffers of the state are borrowed.
            let bound = self
                .solver_buffers()
                .ok_or(SolverError::Empty)
                .and_then(|b| self.solver.bind_field(device, &mut bindings, &b));
            self.solver_bindings = Some(bindings);
            bound.map_err(StateError::Solver)?;
        }
        Ok(fresh)
    }

    /// Whether a step collides with the skin: a field went on ([`ClothState::set_field`]).
    pub fn collides(&self) -> bool {
        self.collides
    }

    /// The block that places the field of the skin (`Field` of `collide.wgsl`) and its texture,
    /// for a renderer that reads them; `None` while there is none. Others after a
    /// [`ClothState::set_field`] that returned `true`.
    pub fn skin(&self) -> Option<(&wgpu::Buffer, &wgpu::TextureView)> {
        self.field_buffers().map(|f| (f.uniforms, f.view))
    }

    /// Nodes a side of the texture of the field; `None` before the first field.
    pub fn field_size(&self) -> Option<[u32; 3]> {
        self.field.as_ref().map(|f| f.2)
    }

    /// The buffer of `slot`, if one was made. It may be longer than the garment and, for an
    /// array the garment does not have (no links), hold an earlier garment's.
    pub fn buffer(&self, slot: Slot) -> Option<&wgpu::Buffer> {
        self.buffers[slot as usize].as_ref()
    }

    /// The solver's buffer `work`, if a garment went on. It may be longer than the garment.
    pub fn work(&self, work: Work) -> Option<&wgpu::Buffer> {
        self.work[work as usize].as_ref()
    }

    /// What the renderer draws; `None` before the first garment or after a failed one.
    pub fn draw(&self) -> Option<DrawBuffers<'_>> {
        if self.index_count == 0 {
            return None;
        }
        Some(DrawBuffers {
            positions: self.buffer(Slot::Positions)?,
            normals: self.buffer(Slot::Normals)?,
            rest: self.buffer(Slot::Rest)?,
            indices: self.buffer(Slot::Indices)?,
            index_count: self.index_count,
        })
    }

    /// Records the normals pass ([`normals::LABEL`]) on `encoder`; creates nothing. Returns
    /// `false`, recording nothing, when no garment is bound.
    pub fn encode_normals(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        timestamp_writes: Option<wgpu::ComputePassTimestampWrites<'_>>,
    ) -> bool {
        let Some(bindings) = &self.bindings else {
            return false;
        };
        self.normals.encode(encoder, bindings, timestamp_writes);
        true
    }

    /// Writes the uniform block of the solver's passes (through the queue). Call when the
    /// fabric or the settings change; the growth and the ramp move at every step.
    pub fn set_uniforms(&self, queue: &wgpu::Queue, block: &Uniforms) {
        solver::write_uniforms(queue, &self.uniforms, block);
    }

    /// Records one step of the solver ([`solver::LABEL`]) on `encoder`, before the normals;
    /// creates nothing. The contact of cloth on cloth is in it while it is on
    /// ([`ClothState::set_touch`]). `passes.substeps` are those the uniforms were made with
    /// ([`ClothState::set_uniforms`]). Returns `false`, recording nothing, when no garment
    /// is bound.
    pub fn encode_solve(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        passes: Passes,
        timestamp_writes: Option<wgpu::ComputePassTimestampWrites<'_>>,
    ) -> bool {
        let (Some(bindings), Some(plan)) = (&self.solver_bindings, &self.plan) else {
            return false;
        };
        let touching = self.contact.touching();
        let grabbing = self.hand.grabbing();
        self.solver.encode_grabbing(
            encoder,
            bindings,
            plan,
            passes,
            touching,
            grabbing,
            timestamp_writes,
        );
        true
    }

    /// Records the pass that finds the triangle that the ray from `origin` along `direction`
    /// meets first ([`PICK_LABEL`]), and the copy of its answer, tagged `tag`; creates
    /// nothing. Returns whether it recorded: a garment is bound and no pick is on its way
    /// ([`ClothState::pick_ready`]). Call [`ClothState::pick_submitted`] after the submit.
    pub fn encode_pick(
        &mut self,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        tag: u64,
        origin: Vec3,
        direction: Vec3,
        timestamp_writes: Option<wgpu::ComputePassTimestampWrites<'_>>,
    ) -> bool {
        let ray = [origin, direction];
        self.hand
            .encode_pick(queue, encoder, tag, ray, timestamp_writes)
    }

    /// Whether a pick can be recorded.
    pub fn pick_ready(&self) -> bool {
        self.hand.ready()
    }

    /// Whether a pick waits for its map (natively: poll the device).
    pub fn pick_pending(&self) -> bool {
        self.hand.pending()
    }

    /// The encoder of [`ClothState::encode_pick`] was submitted: its map is asked for.
    pub fn pick_submitted(&mut self) {
        self.hand.submitted();
    }

    /// The answer of the pick with its tag, once it is back: `None` in it when the ray met
    /// nothing, the map failed, or another garment went on in the meantime.
    pub fn take_pick(&mut self) -> Option<(u64, Option<PickHit>)> {
        self.hand.take()
    }

    /// Takes the cloth at `hit` of `garment`, the one of the last sync, whose point was
    /// `point` (`origin + t · direction`). The steps hold it there until
    /// [`ClothState::pull`] moves it. Returns whether something was taken. When the mouse
    /// takes the cloth, not in every frame.
    pub fn hold(
        &mut self,
        queue: &wgpu::Queue,
        garment: &Garment,
        hit: &PickHit,
        point: Vec3,
    ) -> bool {
        let taken = self.hand.hold(queue, garment, hit, point);
        if taken && let Some(plan) = &mut self.plan {
            // What the hand does to one half of the garment is not undone on the other.
            plan.fall_free();
        }
        taken
    }

    /// Whether the two halves of the garment are kept the mirror image of each other
    /// ([`crate::mirror`]): the garment of the last sync asks for it and no hand has taken
    /// the cloth since.
    pub fn mirrors(&self) -> bool {
        self.plan.is_some_and(|plan| plan.mirrors())
    }

    /// Moves the cloth held towards `wanted`, as far as the steps of this frame, `dt`
    /// simulated seconds in all, may take it ([`follow`](crate::grab::follow)). Once a
    /// frame, before its steps, which all see the same target. Nothing if nothing is held.
    pub fn pull(&mut self, queue: &wgpu::Queue, wanted: Vec3, dt: f32) {
        self.hand.pull(queue, wanted, dt);
    }

    /// Lets go: the next step is one without a grab.
    pub fn release(&mut self) {
        self.hand.release();
    }

    /// Whether the cloth is held.
    pub fn holds(&self) -> bool {
        self.hand.holds()
    }

    /// Whether the hand reads the rows of the contact of cloth on cloth of the garment in
    /// the buffers: it then gives, in the steps that run that contact, where the cloth
    /// within its reach is pressed into another layer ([`felt`](crate::grab::felt)). So it
    /// is for every garment that has the contact ([`ClothState::sync`]), and for no other.
    pub fn hand_feels(&self) -> bool {
        self.hand.feels()
    }

    /// Records step `step` of a frame (from 0, under [`MAX_STEPS_PER_FRAME`]) with the
    /// uniforms `block` ([`solver::LABEL`]), before the normals; creates nothing. The block
    /// goes to slot `step` of the ring through the queue and is copied into the uniforms in
    /// `encoder`, just before the pass: each step of a frame sees its own. Returns `false`,
    /// recording nothing, when no garment is bound or `step` is past the ring.
    pub fn encode_step(
        &mut self,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        step: u32,
        block: &Uniforms,
        passes: Passes,
        timestamp_writes: Option<wgpu::ComputePassTimestampWrites<'_>>,
    ) -> bool {
        if step >= MAX_STEPS_PER_FRAME || self.solver_bindings.is_none() || self.plan.is_none() {
            return false;
        }
        let slot = u64::from(step) * u64::from(solver::RANGE_STRIDE);
        queue.write_buffer(&self.steps, slot, crate::pack::uniform_bytes(block));
        encoder.copy_buffer_to_buffer(&self.steps, slot, &self.uniforms, 0, solver::UNIFORM_BYTES);
        self.encode_solve(encoder, passes, timestamp_writes)
    }

    /// Records the pass of the rest ([`rest::LABEL`](crate::gpu::rest::LABEL)) after the steps of the frame, and the
    /// copy of its reading, tagged `tag`, if no reading is on its way; creates nothing.
    /// Returns whether it recorded. Call [`ClothState::rest_submitted`] after the submit.
    pub fn encode_rest(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        tag: u64,
        timestamp_writes: Option<wgpu::ComputePassTimestampWrites<'_>>,
    ) -> bool {
        let Some(bindings) = &self.rest_bindings else {
            return false;
        };
        self.rest.encode(encoder, bindings, tag, timestamp_writes)
    }

    /// Whether a reading of the rest can be recorded: none is on its way.
    pub fn rest_ready(&self) -> bool {
        self.rest.ready()
    }

    /// Whether a reading of the rest waits for its map (natively: poll the device).
    pub fn rest_pending(&self) -> bool {
        self.rest.pending()
    }

    /// The encoder of [`ClothState::encode_rest`] was submitted: its map is asked for.
    pub fn rest_submitted(&mut self) {
        self.rest.submitted();
    }

    /// The reading of the rest with its tag, once it is back; see [`Rest::take`].
    pub fn take_rest(&mut self) -> Option<(u64, Result<Reading, RestError>)> {
        self.rest.take()
    }

    /// What a step dispatches for the garment in the buffers.
    pub fn plan(&self) -> Option<&Plan> {
        self.plan.as_ref()
    }

    /// Revision of the garment in the buffers.
    pub fn revision(&self) -> Option<u64> {
        self.revision
    }

    /// Changes whenever a buffer is replaced or the counts change: hand the handles on again.
    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn vertex_count(&self) -> u32 {
        self.vertex_count
    }

    pub fn index_count(&self) -> u32 {
        self.index_count
    }

    /// Bytes of the buffers made for the garment and its contact, for the tests of the
    /// capacity.
    pub fn capacity(&self) -> u64 {
        let buffers = self.buffers.iter().chain(&self.work);
        let own: u64 = buffers.flatten().map(wgpu::Buffer::size).sum();
        own + self.contact.capacity()
    }
}

/// A count of elements as `u32`; [`normals::MAX_VERTICES`] stops anything near the edge.
fn count(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

/// The buffers of the solver among those of the state: a function of the fields, so that the
/// contact can be changed while they are borrowed.
fn solver_buffers<'a>(
    buffers: &'a [Option<wgpu::Buffer>; SLOTS],
    work: &'a [Option<wgpu::Buffer>; WORKS],
    uniforms: &'a wgpu::Buffer,
    ranges: &'a wgpu::Buffer,
    field: Option<FieldBuffers<'a>>,
) -> Option<SolverBuffers<'a>> {
    let buffer = |slot: Slot| buffers[slot as usize].as_ref();
    let work = |slot: Work| work[slot as usize].as_ref();
    // A buffer an earlier garment left is bound too: the plan says what is read.
    let hinges = || {
        Some(HingeBuffers {
            hinges: buffer(Slot::Hinges)?,
            vert_hinge_offsets: buffer(Slot::VertHingeOffsets)?,
            vert_hinge_entries: buffer(Slot::VertHingeEntries)?,
        })
    };
    let bands = || {
        Some(BandBuffers {
            bands: buffer(Slot::Bands)?,
            band_vertices: buffer(Slot::BandVertices)?,
        })
    };
    Some(SolverBuffers {
        positions: buffer(Slot::Positions)?,
        vel: work(Work::Vel)?,
        disp: work(Work::Disp)?,
        delta: work(Work::Delta)?,
        indices: buffer(Slot::Indices)?,
        tri_rest: buffer(Slot::TriRest)?,
        tri_order: buffer(Slot::TriOrder)?,
        hinges: hinges(),
        links: buffer(Slot::Links),
        bands: bands(),
        uniforms,
        ranges,
        field,
        rest: buffer(Slot::Rest),
    })
}
