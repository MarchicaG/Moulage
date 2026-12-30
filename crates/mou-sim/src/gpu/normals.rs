//! The compute pass that writes the vertex normals of the garment from its positions
//! (M4-T10, D66): the renderer draws from the buffer it writes, nothing is read back.
//!
//! The reference is [`write_normals`](crate::pack::write_normals); the shader
//! (`shaders/normals.wgsl`) makes the same sum in the same order.
//!
//! Nothing here owns a buffer. [`Normals::new`] makes the pipeline, once per device;
//! [`Normals::bind`] makes the bind group, once per set of buffers (whenever the garment is
//! packed into new buffers, never in a frame); [`Normals::encode`] records the pass and
//! creates nothing. The pass binds five storage buffers
//! ([`PASSES`](crate::pack::PASSES), under the eight of WebGPU).

use std::num::NonZeroU64;

/// Label of the pass and of its timestamp query.
pub const LABEL: &str = "sim.normals";

/// Invocations per workgroup: the `@workgroup_size` of `shaders/normals.wgsl`.
pub const WORKGROUP_SIZE: u32 = 64;

/// The most vertices one dispatch along `x` covers with the default limit of WebGPU
/// (`maxComputeWorkgroupsPerDimension` = 65 535): about four million.
pub const MAX_VERTICES: u32 = 65_535 * WORKGROUP_SIZE;

/// Bytes of a position and of a normal (`vec4<f32>`).
pub(super) const VEC4_BYTES: u64 = 16;
/// Bytes of an index, of an offset and of a corner (`u32`).
pub(super) const U32_BYTES: u64 = 4;

/// The buffers of the pass, as the garment is packed
/// ([`GarmentBytes`](crate::pack::GarmentBytes)); they may be longer than the garment.
/// All need `STORAGE`.
#[derive(Clone, Copy, Debug)]
pub struct NormalsBuffers<'a> {
    /// `vec4<f32>` per vertex, `xyz` read.
    pub positions: &'a wgpu::Buffer,
    /// Three `u32` per triangle.
    pub indices: &'a wgpu::Buffer,
    /// `vertex_count + 1` `u32`.
    pub vert_tri_offsets: &'a wgpu::Buffer,
    /// One `u32` per corner.
    pub vert_tri_entries: &'a wgpu::Buffer,
    /// `vec4<f32>` per vertex, written: unit normal, `w` 0.
    pub normals: &'a wgpu::Buffer,
}

/// Why the buffers cannot be bound.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NormalsError {
    /// No vertex: there is nothing to compute, and an empty binding does not exist.
    Empty,
    /// More than [`MAX_VERTICES`].
    TooManyVertices,
    /// `positions`, `normals` or `vert_tri_offsets` is shorter than the vertices asked for.
    BufferTooSmall,
}

impl std::fmt::Display for NormalsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Empty => "a garment with no vertex has no normals",
            Self::TooManyVertices => "more vertices than one dispatch covers",
            Self::BufferTooSmall => "a buffer is shorter than the vertices of the garment",
        })
    }
}

impl std::error::Error for NormalsError {}

/// The pipeline of the pass; one per device.
#[derive(Debug)]
pub struct Normals {
    layout: wgpu::BindGroupLayout,
    pipeline: wgpu::ComputePipeline,
}

/// The buffers of one garment bound for the pass; made by [`Normals::bind`].
#[derive(Debug)]
pub struct NormalsBindings {
    bind_group: wgpu::BindGroup,
    workgroups: u32,
}

impl NormalsBindings {
    /// Workgroups dispatched: the vertices over [`WORKGROUP_SIZE`], rounded up.
    pub fn workgroups(&self) -> u32 {
        self.workgroups
    }
}

pub(super) fn storage(binding: u32, read_only: bool, element: u64) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::COMPUTE,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Storage { read_only },
            has_dynamic_offset: false,
            // Declared here so that the sizes are checked at `bind`, not at every dispatch.
            min_binding_size: NonZeroU64::new(element),
        },
        count: None,
    }
}

/// `buffer` bound for its first `size` bytes.
pub(super) fn sized(binding: u32, buffer: &wgpu::Buffer, size: u64) -> wgpu::BindGroupEntry<'_> {
    wgpu::BindGroupEntry {
        binding,
        resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
            buffer,
            offset: 0,
            size: NonZeroU64::new(size),
        }),
    }
}

pub(super) fn whole(binding: u32, buffer: &wgpu::Buffer) -> wgpu::BindGroupEntry<'_> {
    wgpu::BindGroupEntry {
        binding,
        resource: buffer.as_entire_binding(),
    }
}

impl Normals {
    /// Compiles the shader and makes the pipeline.
    pub fn new(device: &wgpu::Device) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("mou.sim.normals"),
            source: wgpu::ShaderSource::Wgsl(include_str!("../shaders/normals.wgsl").into()),
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("mou.sim.normals"),
            entries: &[
                storage(0, true, VEC4_BYTES),
                storage(1, true, U32_BYTES),
                // At least the two ends of one row.
                storage(2, true, 2 * U32_BYTES),
                storage(3, true, U32_BYTES),
                storage(4, false, VEC4_BYTES),
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("mou.sim.normals"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("mou.sim.normals"),
            layout: Some(&pipeline_layout),
            module: &module,
            entry_point: Some("normals_main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            cache: None,
        });
        Self { layout, pipeline }
    }

    /// Binds the buffers of a garment of `vertex_count` vertices. Call when the buffers are
    /// made or replaced, not in the frame.
    ///
    /// `positions` and `normals` are bound for exactly `vertex_count` elements and
    /// `vert_tri_offsets` for `vertex_count + 1`: what the buffers hold past them is
    /// neither read nor written. `indices` and `vert_tri_entries` are bound whole (the
    /// rows say what is read), so they must hold at least one element: a garment has a
    /// triangle.
    ///
    /// # Errors
    /// [`NormalsError`] when there is no vertex, too many, or a per-vertex buffer is short.
    pub fn bind(
        &self,
        device: &wgpu::Device,
        buffers: &NormalsBuffers<'_>,
        vertex_count: u32,
    ) -> Result<NormalsBindings, NormalsError> {
        if vertex_count == 0 {
            return Err(NormalsError::Empty);
        }
        if vertex_count > MAX_VERTICES {
            return Err(NormalsError::TooManyVertices);
        }
        let vertices = u64::from(vertex_count);
        let (per_vertex, offsets) = (vertices * VEC4_BYTES, (vertices + 1) * U32_BYTES);
        if buffers.positions.size() < per_vertex
            || buffers.normals.size() < per_vertex
            || buffers.vert_tri_offsets.size() < offsets
        {
            return Err(NormalsError::BufferTooSmall);
        }
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("mou.sim.normals"),
            layout: &self.layout,
            entries: &[
                sized(0, buffers.positions, per_vertex),
                whole(1, buffers.indices),
                sized(2, buffers.vert_tri_offsets, offsets),
                whole(3, buffers.vert_tri_entries),
                sized(4, buffers.normals, per_vertex),
            ],
        });
        Ok(NormalsBindings {
            bind_group,
            workgroups: vertex_count.div_ceil(WORKGROUP_SIZE),
        })
    }

    /// Records the pass on `encoder`: one compute pass named [`LABEL`], one dispatch.
    /// Creates no buffer and no bind group.
    ///
    /// `timestamp_writes` are those of the frame's timers for [`LABEL`]
    /// (`GpuTimers::compute_pass(normals::LABEL)` in `mou-render`), or `None`.
    pub fn encode(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        bindings: &NormalsBindings,
        timestamp_writes: Option<wgpu::ComputePassTimestampWrites<'_>>,
    ) {
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some(LABEL),
            timestamp_writes,
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &bindings.bind_group, &[]);
        pass.dispatch_workgroups(bindings.workgroups, 1, 1);
    }
}
