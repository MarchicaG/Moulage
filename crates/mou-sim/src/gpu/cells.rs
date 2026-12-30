//! The count and the prefix sum of the hash table of the contact pass (AC-T05, first
//! commit): the probe of the atomics of `shaders/cells.wgsl` on every backend (plan
//! `docs/plans/autocollisione.md` §8, AC-D7). Only the tests (`tests/gpu_cells.rs`) and the
//! browser probe (`apps/web/e2e/atomics.spec.ts`) use [`Cells`]; the contact runs the same
//! shader, with the fifth entry point that fills the buckets, from [`crate::gpu::touch`],
//! and takes from here the limits and the uniform.
//!
//! Nothing here owns a buffer. [`Cells::new`] makes the four pipelines, once per device;
//! [`Cells::bind`] makes the bind group; [`Cells::encode`] clears the table and records one
//! compute pass of four dispatches (count, block scan, scan of the block totals, offsets),
//! creating nothing. Three storage buffers and one uniform.

use super::normals::{U32_BYTES, VEC4_BYTES, sized, storage};

/// Label of the pass.
pub const LABEL: &str = "sim.cells";

/// Buckets per block of the scan and invocations per workgroup: `BLOCK` of
/// `shaders/cells.wgsl`.
pub const BLOCK: u32 = 256;

/// The most items one dispatch along `x` covers (`maxComputeWorkgroupsPerDimension` =
/// 65 535 of WebGPU).
pub const MAX_ITEMS: u32 = 65_535 * BLOCK;

/// The largest table: its blocks are scanned by one invocation (§8), and one dispatch along
/// `x` covers them.
pub const MAX_TABLE: u32 = 1 << 22;

/// Bytes of the uniform `Params`.
pub const PARAMS_BYTES: u64 = 16;

/// The uniform of the pass, as `Params` of the shader.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct CellsParams {
    /// Items to count.
    pub item_count: u32,
    /// Buckets − 1.
    pub mask: u32,
    /// Blocks of [`BLOCK`] buckets.
    pub block_count: u32,
    /// The table is `2^shift` sections of the same size, one per kind of item; 0 for one.
    pub shift: u32,
}

impl CellsParams {
    /// The uniform for `item_count` items in a table of `table` buckets.
    ///
    /// # Errors
    /// [`CellsError`] when `table` is not a power of two up to [`MAX_TABLE`], or there are
    /// more than [`MAX_ITEMS`] items.
    pub fn new(item_count: u32, table: u32) -> Result<Self, CellsError> {
        if !table.is_power_of_two() || table > MAX_TABLE {
            return Err(CellsError::BadTable);
        }
        if item_count > MAX_ITEMS {
            return Err(CellsError::TooManyItems);
        }
        Ok(Self {
            item_count,
            mask: table - 1,
            block_count: table.div_ceil(BLOCK),
            shift: 0,
        })
    }

    /// The uniform of the table of the contact: `item_count` items in two sections of
    /// `section` buckets each, a power of two within the limits
    /// ([`TouchCounts`](crate::gpu::touch::TouchCounts) checks them).
    pub(crate) fn sections(item_count: u32, section: u32) -> Self {
        debug_assert!(section.is_power_of_two() && section <= MAX_TABLE / 2);
        let table = 2 * section;
        Self {
            item_count,
            mask: table - 1,
            block_count: table.div_ceil(BLOCK),
            shift: 1,
        }
    }

    /// Buckets.
    pub fn table(&self) -> u32 {
        self.mask + 1
    }
}

/// The buffers of the pass. All but `params` need `STORAGE`; `cells` needs `COPY_DST` too
/// (it is cleared before the count).
#[derive(Clone, Copy, Debug)]
pub struct CellsBuffers<'a> {
    /// [`PARAMS_BYTES`], `UNIFORM`, holding a [`CellsParams`].
    pub params: &'a wgpu::Buffer,
    /// `vec4<i32>` per item: the integer cell in `xyz`, and 0 in `w` (a negative `w` is an
    /// item in no bucket).
    pub items: &'a wgpu::Buffer,
    /// `table + 1` `u32`: the offsets of the buckets and the item count.
    pub cells: &'a wgpu::Buffer,
    /// `block_count` `u32`: the scan's block totals.
    pub block_sums: &'a wgpu::Buffer,
}

/// Why the buffers cannot be bound.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CellsError {
    /// The table is not a power of two up to [`MAX_TABLE`].
    BadTable,
    /// More than [`MAX_ITEMS`].
    TooManyItems,
    /// A buffer is shorter than the items or the table.
    BufferTooSmall,
}

impl std::fmt::Display for CellsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::BadTable => "the table is not a power of two within the limit",
            Self::TooManyItems => "more items than one dispatch covers",
            Self::BufferTooSmall => "a buffer is shorter than the items or the table",
        })
    }
}

impl std::error::Error for CellsError {}

/// The pipelines of the pass; one set per device.
#[derive(Debug)]
pub struct Cells {
    layout: wgpu::BindGroupLayout,
    count: wgpu::ComputePipeline,
    scan_blocks: wgpu::ComputePipeline,
    scan_totals: wgpu::ComputePipeline,
    add_offsets: wgpu::ComputePipeline,
}

/// The buffers bound for the pass; made by [`Cells::bind`].
#[derive(Debug)]
pub struct CellsBindings {
    bind_group: wgpu::BindGroup,
    cells: wgpu::Buffer,
    cells_bytes: u64,
    item_groups: u32,
    block_count: u32,
}

impl Cells {
    /// Compiles the shader and makes the pipelines.
    pub fn new(device: &wgpu::Device) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("mou.sim.cells"),
            source: wgpu::ShaderSource::Wgsl(include_str!("../shaders/cells.wgsl").into()),
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("mou.sim.cells"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: std::num::NonZeroU64::new(PARAMS_BYTES),
                    },
                    count: None,
                },
                storage(1, true, VEC4_BYTES),
                // At least one bucket and the item count.
                storage(2, false, 2 * U32_BYTES),
                storage(3, false, U32_BYTES),
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("mou.sim.cells"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = |entry: &str| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(entry),
                layout: Some(&pipeline_layout),
                module: &module,
                entry_point: Some(entry),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                cache: None,
            })
        };
        Self {
            count: pipeline("cells_count"),
            scan_blocks: pipeline("cells_scan_blocks"),
            scan_totals: pipeline("cells_scan_totals"),
            add_offsets: pipeline("cells_add_offsets"),
            layout,
        }
    }

    /// Binds the buffers for the counts of `params`. `items` is bound whole (it must hold
    /// at least one element), `cells` for exactly `table + 1` words, `block_sums` for
    /// `block_count`.
    ///
    /// # Errors
    /// [`CellsError::BufferTooSmall`] when a buffer is short.
    pub fn bind(
        &self,
        device: &wgpu::Device,
        buffers: &CellsBuffers<'_>,
        params: &CellsParams,
    ) -> Result<CellsBindings, CellsError> {
        let cells_bytes = (u64::from(params.table()) + 1) * U32_BYTES;
        let blocks_bytes = u64::from(params.block_count) * U32_BYTES;
        let items_bytes = u64::from(params.item_count.max(1)) * VEC4_BYTES;
        if buffers.params.size() < PARAMS_BYTES
            || buffers.items.size() < items_bytes
            || buffers.cells.size() < cells_bytes
            || buffers.block_sums.size() < blocks_bytes
        {
            return Err(CellsError::BufferTooSmall);
        }
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("mou.sim.cells"),
            layout: &self.layout,
            entries: &[
                sized(0, buffers.params, PARAMS_BYTES),
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: buffers.items.as_entire_binding(),
                },
                sized(2, buffers.cells, cells_bytes),
                sized(3, buffers.block_sums, blocks_bytes),
            ],
        });
        Ok(CellsBindings {
            bind_group,
            cells: buffers.cells.clone(),
            cells_bytes,
            item_groups: params.item_count.div_ceil(BLOCK),
            block_count: params.block_count,
        })
    }

    /// Clears the table and records the pass [`LABEL`]: count, block scan, scan of the block
    /// totals, offsets. Creates no buffer and no bind group.
    pub fn encode(&self, encoder: &mut wgpu::CommandEncoder, bindings: &CellsBindings) {
        encoder.clear_buffer(&bindings.cells, 0, Some(bindings.cells_bytes));
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some(LABEL),
            timestamp_writes: None,
        });
        pass.set_bind_group(0, &bindings.bind_group, &[]);
        if bindings.item_groups > 0 {
            pass.set_pipeline(&self.count);
            pass.dispatch_workgroups(bindings.item_groups, 1, 1);
        }
        pass.set_pipeline(&self.scan_blocks);
        pass.dispatch_workgroups(bindings.block_count, 1, 1);
        pass.set_pipeline(&self.scan_totals);
        pass.dispatch_workgroups(1, 1, 1);
        pass.set_pipeline(&self.add_offsets);
        pass.dispatch_workgroups(bindings.block_count, 1, 1);
    }
}
