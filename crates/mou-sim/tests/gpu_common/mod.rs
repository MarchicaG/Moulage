//! A device and the buffers of a garment for the tests and the measures of the GPU passes
//! (M4-T10): what `gpu/state.rs` (M4-T09) does in the application, without its life cycle.

#![allow(dead_code, clippy::unused_self, clippy::similar_names)]

use mou_sim::cpu::Uniforms;
use mou_sim::gpu::normals::{Normals, NormalsBindings, NormalsBuffers};
use mou_sim::gpu::solver::{
    self, BandBuffers, FieldBuffers, HingeBuffers, Passes, Plan, Solver, SolverBindings,
    SolverBuffers,
};
use mou_sim::pack::{Garment, RestVertex};
use mou_sim::sdf::SdfGrid;

/// A device of the machine, with timestamp queries when the adapter has them.
pub struct Gpu {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub timestamp_query: bool,
    pub adapter: String,
    pub backend: wgpu::Backend,
}

/// The device, or `None` with a warning when the machine has no adapter (a failure with
/// `MOU_REQUIRE_GPU=1`, as in `mou-render`).
///
/// # Panics
/// If the adapter refuses the device, or there is none and one is required.
pub fn gpu_or_skip() -> Option<Gpu> {
    let instance =
        wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        force_fallback_adapter: false,
        compatible_surface: None,
        apply_limit_buckets: false,
    }));
    let Ok(adapter) = adapter else {
        assert!(
            std::env::var("MOU_REQUIRE_GPU").as_deref() != Ok("1"),
            "GPU required but no adapter found"
        );
        eprintln!("warning: no GPU adapter, skipping (set MOU_REQUIRE_GPU=1 to fail)");
        return None;
    };
    // The default limits: those of WebGPU, eight storage buffers per stage among them.
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("mou.test"),
        required_features: wgpu::Features::TIMESTAMP_QUERY & adapter.features(),
        required_limits: wgpu::Limits::default(),
        ..Default::default()
    }))
    .expect("a device");
    let info = adapter.get_info();
    Some(Gpu {
        timestamp_query: device.features().contains(wgpu::Features::TIMESTAMP_QUERY),
        device,
        queue,
        adapter: info.name,
        backend: info.backend,
    })
}

/// The five buffers of the normals pass, with the usages of the application
/// (`mou-render/src/cloth.rs`) plus `COPY_SRC` on the normals, to read them here.
pub struct NormalsSet {
    pub positions: wgpu::Buffer,
    pub indices: wgpu::Buffer,
    pub vert_tri_offsets: wgpu::Buffer,
    pub vert_tri_entries: wgpu::Buffer,
    pub normals: wgpu::Buffer,
    pub vertex_count: u32,
}

/// What the normals buffer holds before the pass: not a normal, so that an element the
/// pass skipped shows.
pub const UNWRITTEN: [f32; 4] = [7.0; 4];

impl NormalsSet {
    /// Buffers holding the given tables, the per-vertex ones with room for `spare` more
    /// vertices (filled with [`UNWRITTEN`]).
    ///
    /// # Panics
    /// If a table is empty or too long for `u32`.
    pub fn upload(
        gpu: &Gpu,
        positions: &[[f32; 4]],
        indices: &[u32],
        vert_tri_offsets: &[u32],
        vert_tri_entries: &[u32],
        spare: usize,
    ) -> Self {
        use wgpu::BufferUsages as U;
        let buffer = |label, bytes: &[u8], usage| {
            assert!(!bytes.is_empty(), "{label} is empty");
            let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: bytes.len() as u64,
                usage: usage | U::STORAGE | U::COPY_DST,
                mapped_at_creation: false,
            });
            gpu.queue.write_buffer(&buffer, 0, bytes);
            buffer
        };
        let padded = |v: &[[f32; 4]]| -> Vec<[f32; 4]> {
            let mut all = v.to_vec();
            all.resize(v.len() + spare, UNWRITTEN);
            all
        };
        let mut offsets = vert_tri_offsets.to_vec();
        // Rows that would read far out of the tables, were the spare vertices visited.
        offsets.resize(vert_tri_offsets.len() + spare, u32::MAX);
        Self {
            positions: buffer(
                "test.positions",
                bytemuck::cast_slice(&padded(positions)),
                U::VERTEX,
            ),
            indices: buffer("test.indices", bytemuck::cast_slice(indices), U::INDEX),
            vert_tri_offsets: buffer(
                "test.vert_tri_offsets",
                bytemuck::cast_slice(&offsets),
                U::empty(),
            ),
            vert_tri_entries: buffer(
                "test.vert_tri_entries",
                bytemuck::cast_slice(vert_tri_entries),
                U::empty(),
            ),
            normals: buffer(
                "test.normals",
                bytemuck::cast_slice(&vec![UNWRITTEN; positions.len() + spare]),
                U::VERTEX | U::COPY_SRC,
            ),
            vertex_count: u32::try_from(positions.len()).expect("few vertices"),
        }
    }

    /// The buffers of a packed garment.
    pub fn of(gpu: &Gpu, garment: &Garment, spare: usize) -> Self {
        Self::upload(
            gpu,
            &garment.positions,
            &garment.indices,
            &garment.vert_tri_offsets,
            &garment.vert_tri_entries,
            spare,
        )
    }

    pub fn buffers(&self) -> NormalsBuffers<'_> {
        NormalsBuffers {
            positions: &self.positions,
            indices: &self.indices,
            vert_tri_offsets: &self.vert_tri_offsets,
            vert_tri_entries: &self.vert_tri_entries,
            normals: &self.normals,
        }
    }

    /// # Panics
    /// If the buffers cannot be bound.
    pub fn bind(&self, gpu: &Gpu, normals: &Normals) -> NormalsBindings {
        normals
            .bind(&gpu.device, &self.buffers(), self.vertex_count)
            .expect("buffers of a garment")
    }

    /// Fills the whole normals buffer with [`UNWRITTEN`] again.
    pub fn forget(&self, gpu: &Gpu) {
        let elements = usize::try_from(self.normals.size() / 16).expect("a small buffer");
        gpu.queue.write_buffer(
            &self.normals,
            0,
            bytemuck::cast_slice(&vec![UNWRITTEN; elements]),
        );
    }

    /// Runs the pass once and waits for it.
    pub fn run(&self, gpu: &Gpu, normals: &Normals, bindings: &NormalsBindings) {
        let mut encoder = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("test"),
            });
        normals.encode(&mut encoder, bindings, None);
        gpu.queue.submit([encoder.finish()]);
        gpu.device
            .poll(wgpu::PollType::wait_indefinitely())
            .expect("poll");
    }

    /// The whole normals buffer, the spare elements too.
    pub fn read(&self, gpu: &Gpu) -> Vec<[f32; 4]> {
        bytemuck::pod_collect_to_vec(&read(gpu, &self.normals))
    }
}

/// The bytes of `buffer` (which needs `COPY_SRC`), read through a staging buffer.
///
/// # Panics
/// If the buffer cannot be copied or mapped.
pub fn read(gpu: &Gpu, buffer: &wgpu::Buffer) -> Vec<u8> {
    let staging = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("test.readback"),
        size: buffer.size(),
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut encoder = gpu
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("test"),
        });
    encoder.copy_buffer_to_buffer(buffer, 0, &staging, 0, buffer.size());
    gpu.queue.submit([encoder.finish()]);
    staging.map_async(wgpu::MapMode::Read, .., |result| result.expect("mapped"));
    gpu.device
        .poll(wgpu::PollType::wait_indefinitely())
        .expect("poll");
    let bytes = staging.get_mapped_range(..).expect("mapped").to_vec();
    staging.unmap();
    bytes
}

/// A query set of two timestamps and where they are resolved and read: the time of one
/// pass, waited for. Not the ring of `mou-render` (which the application uses and which
/// `mou-sim` cannot reach): a measure, one pass at a time.
pub struct PassTimer {
    query_set: wgpu::QuerySet,
    resolve: wgpu::Buffer,
    period_ns: f64,
}

impl PassTimer {
    /// `None` without `TIMESTAMP_QUERY`.
    pub fn new(gpu: &Gpu) -> Option<Self> {
        gpu.timestamp_query.then(|| Self {
            query_set: gpu.device.create_query_set(&wgpu::QuerySetDescriptor {
                label: Some("test.timer"),
                ty: wgpu::QueryType::Timestamp,
                count: 2,
            }),
            resolve: gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("test.timer.resolve"),
                size: 2 * u64::from(wgpu::QUERY_SIZE),
                usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            }),
            period_ns: f64::from(gpu.queue.get_timestamp_period()),
        })
    }

    /// The writes to hand to the pass.
    pub fn writes(&self) -> wgpu::ComputePassTimestampWrites<'_> {
        wgpu::ComputePassTimestampWrites {
            query_set: &self.query_set,
            beginning_of_pass_write_index: Some(0),
            end_of_pass_write_index: Some(1),
        }
    }

    /// The time of the pass submitted with [`writes`](Self::writes), ms; `None` when the
    /// end does not follow the beginning. Call after the submit: the resolve goes in a
    /// command buffer of its own, because on Metal one recorded with the pass reads a stale
    /// end (`mou-render/src/timers.rs`).
    pub fn wait(&self, gpu: &Gpu) -> Option<f64> {
        let mut encoder = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("test"),
            });
        encoder.resolve_query_set(&self.query_set, 0..2, &self.resolve, 0);
        gpu.queue.submit([encoder.finish()]);
        let ticks: Vec<u64> = bytemuck::pod_collect_to_vec(&read(gpu, &self.resolve));
        #[allow(clippy::cast_precision_loss)]
        (ticks[0] != 0 && ticks[1] >= ticks[0])
            .then(|| (ticks[1] - ticks[0]) as f64 * self.period_ns / 1e6)
    }
}

/// The distance field of a grid on the GPU (M4-T15): a texture of exactly the nodes of the
/// grid and the block that places it. What `gpu/state.rs` owns in the application, without
/// its life cycle.
pub struct FieldSet {
    pub texture: wgpu::Texture,
    pub view: wgpu::TextureView,
    pub uniforms: wgpu::Buffer,
}

impl FieldSet {
    /// # Panics
    /// If the grid has no node.
    pub fn of(gpu: &Gpu, grid: &SdfGrid) -> Self {
        assert!(!grid.is_empty(), "a grid without nodes is no field");
        let [nx, ny, nz] = grid.dims();
        let size = wgpu::Extent3d {
            width: nx,
            height: ny,
            depth_or_array_layers: nz,
        };
        let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("test.field"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D3,
            format: solver::FIELD_FORMAT,
            usage: solver::FIELD_USAGES,
            view_formats: &[],
        });
        gpu.queue.write_texture(
            texture.as_image_copy(),
            grid.bytes(),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(2 * nx),
                rows_per_image: Some(ny),
            },
            size,
        );
        let uniforms = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("test.field"),
            size: solver::FIELD_BYTES,
            usage: solver::UNIFORM_USAGES,
            mapped_at_creation: false,
        });
        solver::write_field(&gpu.queue, &uniforms, grid);
        Self {
            view: texture.create_view(&wgpu::TextureViewDescriptor::default()),
            texture,
            uniforms,
        }
    }
}

/// The buffers of the solver for one garment (M4-T13), with `COPY_SRC` on the per-vertex
/// ones to read them here: what `gpu/state.rs` owns in the application, without its life
/// cycle.
pub struct SolverSet {
    pub positions: wgpu::Buffer,
    pub vel: wgpu::Buffer,
    pub disp: wgpu::Buffer,
    pub delta: wgpu::Buffer,
    pub indices: wgpu::Buffer,
    tri_rest: wgpu::Buffer,
    tri_order: wgpu::Buffer,
    hinges: Option<[wgpu::Buffer; 3]>,
    links: Option<wgpu::Buffer>,
    bands: Option<[wgpu::Buffer; 2]>,
    pub uniforms: wgpu::Buffer,
    ranges: wgpu::Buffer,
    /// The skin, for whoever sets one before binding: `None` is no collision.
    pub field: Option<FieldSet>,
    /// The rest vertices: the twins of the pass of the mirror.
    rest: wgpu::Buffer,
    pub vertex_count: u32,
    /// Elements of the per-vertex buffers past the garment.
    pub spare: usize,
    pub plan: Plan,
}

impl SolverSet {
    /// Buffers holding the garment at rest, the per-vertex ones with room for `spare` more
    /// vertices filled with [`UNWRITTEN`]. The displacements and the scratch hold
    /// [`UNWRITTEN`] everywhere: the solver writes them before it reads them.
    ///
    /// # Panics
    /// If the garment has no triangle or the solver cannot plan it.
    pub fn of(gpu: &Gpu, garment: &Garment, spare: usize) -> Self {
        use wgpu::BufferUsages as U;
        let make = |label, bytes: &[u8], usage| {
            assert!(!bytes.is_empty(), "{label} is empty");
            let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: bytes.len() as u64,
                usage: usage | U::COPY_DST,
                mapped_at_creation: false,
            });
            gpu.queue.write_buffer(&buffer, 0, bytes);
            buffer
        };
        let storage = |label, bytes: &[u8]| make(label, bytes, U::STORAGE);
        let n = garment.vertex_count();
        let state = |label, usage| {
            make(
                label,
                bytemuck::cast_slice(&vec![UNWRITTEN; n + spare]),
                usage | U::STORAGE | U::COPY_SRC,
            )
        };
        let bytes = garment.bytes();
        let mut offsets = garment.vert_hinge_offsets.clone();
        // Rows that would read far out of the tables, were the spare vertices visited.
        offsets.resize(garment.vert_hinge_offsets.len() + spare, u32::MAX);
        let ranges = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("test.ranges"),
            size: solver::RANGES_BYTES,
            usage: solver::UNIFORM_USAGES,
            mapped_at_creation: false,
        });
        let set = Self {
            positions: state("test.positions", U::VERTEX),
            vel: state("test.vel", U::empty()),
            disp: state("test.disp", U::empty()),
            delta: state("test.delta", U::empty()),
            indices: make("test.indices", bytes.indices, U::INDEX | U::STORAGE),
            tri_rest: storage("test.tri_rest", bytes.tri_rest),
            tri_order: storage("test.tri_order", bytes.tri_order),
            hinges: (!garment.hinges.is_empty()).then(|| {
                [
                    storage("test.hinges", bytes.hinges),
                    storage("test.vert_hinge_offsets", bytemuck::cast_slice(&offsets)),
                    storage("test.vert_hinge_entries", bytes.vert_hinge_entries),
                ]
            }),
            links: (!garment.links.is_empty()).then(|| storage("test.links", bytes.links)),
            bands: (!garment.bands.is_empty()).then(|| {
                [
                    storage("test.bands", bytes.bands),
                    storage("test.band_vertices", bytes.band_vertices),
                ]
            }),
            uniforms: gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("test.uniforms"),
                size: solver::UNIFORM_BYTES,
                usage: solver::UNIFORM_USAGES,
                mapped_at_creation: false,
            }),
            plan: Plan::write(&gpu.queue, &ranges, garment).expect("a plan"),
            ranges,
            field: None,
            rest: {
                // The spare vertices name twins far out of the garment.
                let mut rest = garment.rest.clone();
                let far = RestVertex {
                    twin: u32::MAX,
                    ..RestVertex::default()
                };
                rest.resize(n + spare, far);
                storage("test.rest", bytemuck::cast_slice(&rest))
            },
            vertex_count: u32::try_from(n).expect("few vertices"),
            spare,
        };
        set.restart(gpu, garment);
        set
    }

    /// The garment at rest where it was packed again: its positions, no velocity.
    pub fn restart(&self, gpu: &Gpu, garment: &Garment) {
        let n = garment.vertex_count();
        gpu.queue
            .write_buffer(&self.positions, 0, garment.bytes().positions);
        gpu.queue
            .write_buffer(&self.vel, 0, bytemuck::cast_slice(&vec![[0.0_f32; 4]; n]));
        let dirty = vec![UNWRITTEN; n];
        for buffer in [&self.disp, &self.delta] {
            gpu.queue
                .write_buffer(buffer, 0, bytemuck::cast_slice(&dirty));
        }
    }

    pub fn buffers(&self) -> SolverBuffers<'_> {
        SolverBuffers {
            positions: &self.positions,
            vel: &self.vel,
            disp: &self.disp,
            delta: &self.delta,
            indices: &self.indices,
            tri_rest: &self.tri_rest,
            tri_order: &self.tri_order,
            hinges: self
                .hinges
                .as_ref()
                .map(|[h, offsets, entries]| HingeBuffers {
                    hinges: h,
                    vert_hinge_offsets: offsets,
                    vert_hinge_entries: entries,
                }),
            links: self.links.as_ref(),
            bands: self.bands.as_ref().map(|[bands, vertices]| BandBuffers {
                bands,
                band_vertices: vertices,
            }),
            uniforms: &self.uniforms,
            ranges: &self.ranges,
            field: self.field.as_ref().map(|f| FieldBuffers {
                uniforms: &f.uniforms,
                view: &f.view,
            }),
            rest: Some(&self.rest),
        }
    }

    /// # Panics
    /// If the buffers cannot be bound.
    pub fn bind(&self, gpu: &Gpu, solver: &Solver) -> SolverBindings {
        solver
            .bind(&gpu.device, &self.buffers(), self.vertex_count)
            .expect("buffers of a garment")
    }

    pub fn set_uniforms(&self, gpu: &Gpu, block: &Uniforms) {
        solver::write_uniforms(&gpu.queue, &self.uniforms, block);
    }

    /// Runs one step of `passes` and waits for it; with a timer, its timestamps go round
    /// the step.
    pub fn step(
        &self,
        gpu: &Gpu,
        solver: &Solver,
        bindings: &SolverBindings,
        passes: Passes,
        timer: Option<&PassTimer>,
    ) {
        let mut encoder = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("test"),
            });
        solver.encode(
            &mut encoder,
            bindings,
            &self.plan,
            passes,
            timer.map(PassTimer::writes),
        );
        gpu.queue.submit([encoder.finish()]);
        gpu.device
            .poll(wgpu::PollType::wait_indefinitely())
            .expect("poll");
    }

    /// A whole per-vertex buffer, the spare elements too.
    pub fn read(&self, gpu: &Gpu, buffer: &wgpu::Buffer) -> Vec<[f32; 4]> {
        bytemuck::pod_collect_to_vec(&read(gpu, buffer))
    }
}
