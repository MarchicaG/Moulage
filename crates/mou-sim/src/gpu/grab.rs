//! The cloth taken with the mouse in compute shaders: the ray that finds the triangle
//! taken, and the constraint that makes the vertices round it follow a target
//! ([`crate::grab`] is the reference on the CPU and says what the constraint is).
//!
//! # A grab, from the mouse down to its release
//! 1. [`write_ray`], then [`Grab::encode_pick`] in a compute pass (three dispatches), then
//!    a copy of [`GrabBindings::result`] ([`PICK_BYTES`]) to a buffer that is mapped as
//!    `sim.rest` is: the positions never leave the GPU, sixteen bytes do.
//! 2. When they are back, [`hit_of`]; if the ray met the garment,
//!    [`select`](crate::grab::select) picks the vertices from the paper, [`write_list`]
//!    uploads them, and [`write_block`] says where the point taken was
//!    (`origin + t · direction`) and where it must go (the same point at first).
//! 3. The next step is encoded with [`Grabbing::seize`](crate::gpu::solver::Grabbing)
//!    set, once: the offsets are measured on the GPU where the garment is.
//! 4. Every step while the cloth is held: [`follow`](crate::grab::follow) moves the
//!    target, [`write_block`] uploads it, and the step is encoded with `Some(Grabbing)`:
//!    one dispatch more a substep, after the prediction.
//! 5. At the release the step is encoded with `None`: the bytes and the dispatches of a
//!    step without a grab.
//!
//! The bindings own five small buffers; nothing is created in a frame.

use std::num::NonZeroU64;

use bytemuck::{Pod, Zeroable};
use glam::Vec3;
use wgpu::util::DeviceExt as _;

use crate::gpu::solver::WORKGROUP_SIZE;
use crate::grab::{GRAB_MAX, GRAB_STEP_MAX_MM, GRAB_STIFFNESS, GrabVertex, PickHit};
use crate::touch::TOUCH_SLOTS;

/// Bytes of the result of a pick: the triangle and the bits of `t`, `u`, `v`.
pub const PICK_BYTES: u64 = 16;
/// Dispatches of [`Grab::encode_pick`].
pub const PICK_DISPATCHES: u32 = 3;
/// Dispatches a substep of [`Grab::encode_grab`].
pub const GRAB_DISPATCHES: u32 = 1;

const VEC4_BYTES: u64 = 16;
const U32_BYTES: u64 = 4;
const ENTRY_BYTES: u64 = size_of::<GrabVertex>() as u64;
const BLOCK_BYTES: u64 = size_of::<GrabBlock>() as u64;
const RAY_BYTES: u64 = size_of::<RayBlock>() as u64;
const NONE: u32 = u32::MAX;

/// The uniform block of the grab: `Grab` of `grab.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct GrabBlock {
    /// Where the point taken must go, mm.
    pub target: [f32; 3],
    /// Entries of the list in use, [`GRAB_MAX`] at most.
    pub count: u32,
    /// The point taken where it was when it was taken, mm: the offsets are from it.
    pub anchor: [f32; 3],
    stiffness: f32,
    step_max: f32,
    pad: [u32; 3],
}

impl GrabBlock {
    /// `count` vertices taken at `anchor` that must go to `target`, as stiff as decided
    /// ([`GRAB_STIFFNESS`], [`GRAB_STEP_MAX_MM`]).
    #[must_use]
    pub fn new(anchor: Vec3, target: Vec3, count: u32) -> Self {
        Self {
            target: target.to_array(),
            count: count.min(SLOTS),
            anchor: anchor.to_array(),
            stiffness: GRAB_STIFFNESS,
            step_max: GRAB_STEP_MAX_MM,
            pad: [0; 3],
        }
    }
}

/// `Ray` of `pick.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct RayBlock {
    origin: [f32; 3],
    triangles: u32,
    direction: [f32; 3],
    pad: u32,
}

/// [`GRAB_MAX`] as the shaders count it.
#[allow(clippy::cast_possible_truncation)] // 64
const SLOTS: u32 = GRAB_MAX as u32;

// The list is the work of one workgroup: past a barrier `grab_yielding_main` of `grab.wgsl`
// reads in it what every entry feels, and a barrier holds within a workgroup.
const _: () = assert!(SLOTS <= WORKGROUP_SIZE);

/// Bytes of a row of the contact of a vertex ([`TOUCH_SLOTS`] triangles).
const ROW_BYTES: u64 = TOUCH_SLOTS as u64 * U32_BYTES;

/// The pipelines of the grab and of the pick. Made once per device.
#[derive(Debug)]
pub struct Grab {
    layout: wgpu::BindGroupLayout,
    hold: wgpu::ComputePipeline,
    hold_yielding: wgpu::ComputePipeline,
    seize: wgpu::ComputePipeline,
    pick_layout: wgpu::BindGroupLayout,
    pick_near: wgpu::ComputePipeline,
    pick_first: wgpu::ComputePipeline,
    pick_done: wgpu::ComputePipeline,
}

/// The buffers of a garment bound for the grab, with the five small buffers of its own.
#[derive(Debug)]
pub struct GrabBindings {
    group: wgpu::BindGroup,
    pick: wgpu::BindGroup,
    block: wgpu::Buffer,
    list: wgpu::Buffer,
    ray: wgpu::Buffer,
    result: wgpu::Buffer,
    triangles: u32,
    /// The rows of the contact are bound: the hand can give.
    feels: bool,
}

impl GrabBindings {
    /// The result of the last pick, [`PICK_BYTES`]: copy it to a buffer that can be
    /// mapped and give its bytes to [`hit_of`].
    #[must_use]
    pub fn result(&self) -> &wgpu::Buffer {
        &self.result
    }

    /// Whether the rows of the contact of cloth on cloth were bound ([`Grab::bind`]): the
    /// hand gives where the cloth within its reach is pressed into another layer. Without
    /// them it never does.
    #[must_use]
    pub fn feels(&self) -> bool {
        self.feels
    }
}

fn entry(binding: u32, ty: wgpu::BufferBindingType, bytes: u64) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::COMPUTE,
        ty: wgpu::BindingType::Buffer {
            ty,
            has_dynamic_offset: false,
            min_binding_size: NonZeroU64::new(bytes),
        },
        count: None,
    }
}

fn storage(binding: u32, read_only: bool, bytes: u64) -> wgpu::BindGroupLayoutEntry {
    entry(
        binding,
        wgpu::BufferBindingType::Storage { read_only },
        bytes,
    )
}

fn bound(binding: u32, buffer: &wgpu::Buffer, bytes: Option<u64>) -> wgpu::BindGroupEntry<'_> {
    wgpu::BindGroupEntry {
        binding,
        resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
            buffer,
            offset: 0,
            size: bytes.and_then(NonZeroU64::new),
        }),
    }
}

impl Grab {
    /// Compiles the two shaders and makes the five pipelines.
    #[must_use]
    pub fn new(device: &wgpu::Device) -> Self {
        let module = |label, source: &'static str| {
            device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some(label),
                source: wgpu::ShaderSource::Wgsl(source.into()),
            })
        };
        let pipeline =
            |label, layout: &wgpu::BindGroupLayout, module: &wgpu::ShaderModule, entry| {
                let pipeline_layout =
                    device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                        label: Some(label),
                        bind_group_layouts: &[Some(layout)],
                        immediate_size: 0,
                    });
                device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                    label: Some(label),
                    layout: Some(&pipeline_layout),
                    module,
                    entry_point: Some(entry),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    cache: None,
                })
            };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("mou.sim.grab"),
            entries: &[
                entry(0, wgpu::BufferBindingType::Uniform, BLOCK_BYTES),
                storage(1, false, VEC4_BYTES),
                storage(2, false, VEC4_BYTES),
                storage(3, false, ENTRY_BYTES),
                storage(4, true, VEC4_BYTES),
                storage(5, true, U32_BYTES),
                storage(6, true, U32_BYTES),
            ],
        });
        let pick_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("mou.sim.pick"),
            entries: &[
                entry(0, wgpu::BufferBindingType::Uniform, RAY_BYTES),
                storage(1, true, VEC4_BYTES),
                storage(2, true, U32_BYTES),
                storage(3, false, 2 * U32_BYTES),
                storage(4, false, PICK_BYTES),
            ],
        });
        let grab = module("mou.sim.grab", include_str!("../shaders/grab.wgsl"));
        let pick = module("mou.sim.pick", include_str!("../shaders/pick.wgsl"));
        Self {
            hold: pipeline("mou.sim.grab", &layout, &grab, "grab_main"),
            hold_yielding: pipeline("mou.sim.grab", &layout, &grab, "grab_yielding_main"),
            seize: pipeline("mou.sim.grab", &layout, &grab, "seize_main"),
            pick_near: pipeline("mou.sim.pick", &pick_layout, &pick, "pick_near_main"),
            pick_first: pipeline("mou.sim.pick", &pick_layout, &pick, "pick_first_main"),
            pick_done: pipeline("mou.sim.pick", &pick_layout, &pick, "pick_done_main"),
            layout,
            pick_layout,
        }
    }

    /// Binds the positions, the displacements of the substep, what the contact leaves in
    /// `delta` and the triangles of a garment of `vertices` vertices and `triangles`
    /// triangles (the buffers of the solver), and makes the small buffers of the grab.
    /// `near` is the rows of the contact of cloth on cloth of the same garment
    /// ([`TouchBuffers::near`](crate::gpu::touch::TouchBuffers)), by which the hand gives
    /// ([`crate::grab::felt`]); `None` for a garment without that contact, or with rows
    /// shorter than its vertices, and the hand then never gives. Call when a buffer is made
    /// or replaced or the garment changes, not in the frame; whatever was held is let go.
    #[must_use]
    #[allow(clippy::too_many_arguments)] // the buffers of a garment
    pub fn bind(
        &self,
        device: &wgpu::Device,
        positions: &wgpu::Buffer,
        [disp, delta]: [&wgpu::Buffer; 2],
        indices: &wgpu::Buffer,
        near: Option<&wgpu::Buffer>,
        vertices: u32,
        triangles: u32,
    ) -> GrabBindings {
        let near = near.filter(|near| near.size() >= u64::from(vertices.max(1)) * ROW_BYTES);
        let small = |label, size, usage| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size,
                usage,
                mapped_at_creation: false,
            })
        };
        let uniform = wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST;
        let block = small("mou.sim.grab.block", BLOCK_BYTES, uniform);
        let ray = small("mou.sim.pick.ray", RAY_BYTES, uniform);
        let list = small(
            "mou.sim.grab.list",
            GRAB_MAX as u64 * ENTRY_BYTES,
            wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        );
        let result = small(
            "mou.sim.pick.result",
            PICK_BYTES,
            wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        );
        // Nothing hit yet.
        let best = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("mou.sim.pick.best"),
            contents: bytemuck::bytes_of(&[NONE; 2]),
            usage: wgpu::BufferUsages::STORAGE,
        });
        let per_vertex = Some(u64::from(vertices.max(1)) * VEC4_BYTES);
        GrabBindings {
            group: device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("mou.sim.grab"),
                layout: &self.layout,
                entries: &[
                    bound(0, &block, None),
                    bound(1, positions, per_vertex),
                    bound(2, disp, per_vertex),
                    bound(3, &list, None),
                    bound(4, delta, per_vertex),
                    // Without the rows the triangles stand in: the pass that reads them
                    // is then never recorded ([`Grab::encode_grab`]).
                    bound(5, near.unwrap_or(indices), None),
                    bound(6, indices, None),
                ],
            }),
            pick: device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("mou.sim.pick"),
                layout: &self.pick_layout,
                entries: &[
                    bound(0, &ray, None),
                    bound(1, positions, per_vertex),
                    bound(2, indices, None),
                    bound(3, &best, None),
                    bound(4, &result, None),
                ],
            }),
            block,
            list,
            ray,
            result,
            triangles,
            feels: near.is_some(),
        }
    }

    /// Records the three dispatches that find the triangle the ray of [`write_ray`] meets
    /// first; the answer is in [`GrabBindings::result`]. Creates nothing.
    pub fn encode_pick(&self, pass: &mut wgpu::ComputePass<'_>, bindings: &GrabBindings) {
        let triangles = bindings.triangles.max(1).div_ceil(WORKGROUP_SIZE);
        pass.set_bind_group(0, &bindings.pick, &[]);
        pass.set_pipeline(&self.pick_near);
        pass.dispatch_workgroups(triangles, 1, 1);
        pass.set_pipeline(&self.pick_first);
        pass.dispatch_workgroups(triangles, 1, 1);
        pass.set_pipeline(&self.pick_done);
        pass.dispatch_workgroups(1, 1, 1);
    }

    /// Records the dispatch that measures the offsets of the vertices of the list from the
    /// anchor of the block, where the garment is: once, when the cloth is taken.
    pub fn encode_seize(&self, pass: &mut wgpu::ComputePass<'_>, bindings: &GrabBindings) {
        pass.set_bind_group(0, &bindings.group, &[]);
        pass.set_pipeline(&self.seize);
        pass.dispatch_workgroups((SLOTS).div_ceil(WORKGROUP_SIZE), 1, 1);
    }

    /// Records the constraint of the grab, one dispatch: in every substep, after the
    /// prediction ([`crate::grab::grab`]). With `yielding`, for a step with the contact of
    /// cloth on cloth, the whole hand pulls less where the cloth within its reach is pressed
    /// into another layer ([`crate::grab::felt`]), if the rows of that contact were bound
    /// ([`Grab::bind`]); without the contact `delta` says nothing of the kind. Creates
    /// nothing.
    pub fn encode_grab(
        &self,
        pass: &mut wgpu::ComputePass<'_>,
        bindings: &GrabBindings,
        yielding: bool,
    ) {
        pass.set_bind_group(0, &bindings.group, &[]);
        pass.set_pipeline(if yielding && bindings.feels {
            &self.hold_yielding
        } else {
            &self.hold
        });
        pass.dispatch_workgroups((SLOTS).div_ceil(WORKGROUP_SIZE), 1, 1);
    }
}

/// Uploads the ray of the next pick: from `origin` along `direction`, in the space of the
/// positions, mm. The direction need not be a unit.
pub fn write_ray(queue: &wgpu::Queue, bindings: &GrabBindings, origin: Vec3, direction: Vec3) {
    let block = RayBlock {
        origin: origin.to_array(),
        triangles: bindings.triangles,
        direction: direction.to_array(),
        pad: 0,
    };
    queue.write_buffer(&bindings.ray, 0, bytemuck::bytes_of(&block));
}

/// Uploads the vertices taken, the first [`GRAB_MAX`] of `list`. Their offsets are
/// measured by the next step that is encoded with `seize` set.
pub fn write_list(queue: &wgpu::Queue, bindings: &GrabBindings, list: &[GrabVertex]) {
    let list = &list[..list.len().min(GRAB_MAX)];
    if !list.is_empty() {
        queue.write_buffer(&bindings.list, 0, bytemuck::cast_slice(list));
    }
}

/// Uploads the block: when the cloth is taken, and whenever the target moves.
pub fn write_block(queue: &wgpu::Queue, bindings: &GrabBindings, block: &GrabBlock) {
    queue.write_buffer(&bindings.block, 0, bytemuck::bytes_of(block));
}

/// What the bytes of [`GrabBindings::result`] say: the hit, or `None` when the ray met
/// nothing (or the bytes are not [`PICK_BYTES`], or not finite).
#[must_use]
pub fn hit_of(bytes: &[u8]) -> Option<PickHit> {
    let words: &[u32; 4] = bytemuck::try_from_bytes(bytes).ok()?;
    let [t, u, v] = [words[1], words[2], words[3]].map(f32::from_bits);
    (words[0] != NONE && t.is_finite() && u.is_finite() && v.is_finite()).then_some(PickHit {
        triangle: words[0],
        t,
        u,
        v,
    })
}
