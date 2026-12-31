//! The contact of cloth on cloth on the GPU (AC-T05, AC-T06) on the dress of
//! `tests/golden/abito` at size 44 as the garment scene packs it, with the buffers of the
//! test: the product does not run the contact yet (AC-T07 puts it in
//! `mou_sim::gpu::state::ClothState`).
//!
//! - The lists the GPU makes at the pose, and again after half a second of the fall, are
//!   those of the oracle on the CPU (`mou_sim::touch::refresh_tuned` with
//!   `TouchTuning::GPU`) to the bit: rows of the vertices and rows of the edges.
//! - A measure that prints, written in `docs/plans/autocollisione-note.md`: the time of a
//!   step of the solver with the contact and without, and the pairs of triangles that
//!   cross (`mou_sim::cross`) as the dress falls with the growth of the product.
//!
//! ```text
//! cargo test -p mou-core --release --test gpu_touch_abito -- --ignored --nocapture
//! ```
//!
//! Without a GPU the tests print why and pass.
#![cfg(all(feature = "gpu", not(target_arch = "wasm32")))]
#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]

#[allow(dead_code)]
#[path = "common/sim_garment.rs"]
mod sim_garment;

use mou_core::scene::drape::{DRAPE_GROW_S, DRAPE_LINK_PASSES, DRAPE_SUBSTEPS};
use mou_core::{Command, LandmarkKey};
use mou_render::wgpu;
use mou_render::{Gpu, GpuRequest};
use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::ops::Range;

use mou_sim::cpu::{COMPRESSION_SOFT, Fabric, Settings, Uniforms};
use mou_sim::cross::{CrossWork, crossings, crossings_each, weld_classes};
use mou_sim::fabric::FabricPreset;
use mou_sim::gpu::cells::PARAMS_BYTES;
use mou_sim::gpu::grab::{self, Grab, GrabBindings, GrabBlock};
use mou_sim::gpu::solver::{
    self, BandBuffers, FieldBuffers, Grabbing, HingeBuffers, Passes, Plan, Solver, SolverBindings,
    SolverBuffers, TOUCH_AGE_NEW, Touching,
};
use mou_sim::gpu::touch::{
    self, BLOCK_BYTES, Touch, TouchBindings, TouchBlock, TouchBuffers, TouchCounts,
};
use mou_sim::grab::{GRAB_MAX, GrabVertex, GrabWork, PickHit, follow, select};
use mou_sim::pack::{Garment, PackWorkspace, pack_touch};
use mou_sim::sdf::SdfGrid;
use mou_sim::touch::{
    EDGE_RINGS, Near, TOUCH_NONE, TOUCH_REFRESH_GPU, TOUCH_SLOTS, TouchTuning, TouchUniforms,
    refresh_tuned,
};

const ABITO: &str = include_str!("../../../tests/golden/abito/project.json");

/// The dress worn at its pose with the lists of the contact, the skin it is worn on and
/// the welded classes of its vertices.
struct Dress {
    garment: Garment,
    skin: SdfGrid,
    weld: Vec<u32>,
    fabric: Fabric,
    /// The most the growth reaches: 1, or a hair less for the skin to push out of one wall at
    /// a time also once the garment is on ([`ONE_WALL`]).
    grown: f32,
    /// Where the armpits and the points of the breasts are.
    marks: [(&'static str, glam::Vec3); 4],
}

/// The growth just under 1: the metric is the paper's to the last bit but one, and the push
/// out of both walls of a crease (D134, D203), which waits for 1, never comes on.
const ONE_WALL: f32 = 1.0 - f32::EPSILON / 2.0;

/// The dress of the measures: `abito` 44, or the garment of [`GARMENTS`] that `MOU_GARMENT`
/// names (`"gonna-ruota 38"`).
fn dress() -> Dress {
    if let Ok(name) = std::env::var("MOU_GARMENT") {
        let (json, size, _) = GARMENTS
            .into_iter()
            .find(|(.., known)| *known == name)
            .expect("a garment of the list");
        return worn(json, size);
    }
    worn(ABITO, 44)
}

/// The garment of the document `json` on the body of `size`, as [`dress`].
fn worn(json: &str, size: u32) -> Dress {
    let mut engine = sim_garment::garment(json, size);
    engine.submit(Command::SetWorn { on: true });
    engine.settle();
    let mut garment = engine
        .scene()
        .drape
        .garment()
        .expect("the dress worn")
        .clone();
    pack_touch(&mut PackWorkspace::new(), &mut garment).expect("the lists of the contact");
    let skin = sim_garment::skin_field(&engine);
    let mut weld = Vec::new();
    weld_classes(garment.vertex_count(), &garment.links, &mut weld);
    let marks = [
        ("armpit", LandmarkKey::UnderarmL),
        ("armpit", LandmarkKey::UnderarmR),
        ("breast", LandmarkKey::BustApexL),
        ("breast", LandmarkKey::BustApexR),
    ]
    .map(|(name, key)| {
        let at = engine.scene().body.skin_landmark(key).expect("a landmark");
        (name, at.into())
    });
    Dress {
        garment,
        skin,
        weld,
        fabric: Fabric::TELA,
        grown: 1.0,
        marks,
    }
}

fn gpu() -> Option<Gpu> {
    let instance =
        wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let gpu = pollster::block_on(Gpu::request(&instance, None, &GpuRequest::default()));
    if gpu.is_err() {
        eprintln!("warning: no GPU adapter, nothing checked");
    }
    gpu.ok()
}

fn wait(gpu: &Gpu) {
    gpu.device
        .poll(wgpu::PollType::wait_indefinitely())
        .expect("poll");
}

/// The bytes of `buffer`, read through a staging buffer.
fn read(gpu: &Gpu, buffer: &wgpu::Buffer) -> Vec<u8> {
    let staging = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("test.readback"),
        size: buffer.size(),
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut encoder = gpu
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    encoder.copy_buffer_to_buffer(buffer, 0, &staging, 0, buffer.size());
    gpu.queue.submit([encoder.finish()]);
    staging.map_async(wgpu::MapMode::Read, .., |result| result.expect("mapped"));
    wait(gpu);
    let bytes = staging.get_mapped_range(..).expect("mapped").to_vec();
    staging.unmap();
    bytes
}

fn words(bytes: &[u8]) -> Vec<u32> {
    bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|b| u32::from_le_bytes(*b))
        .collect()
}

fn vectors(bytes: &[u8]) -> Vec<[f32; 4]> {
    words(bytes)
        .as_chunks::<4>()
        .0
        .iter()
        .map(|w| w.map(f32::from_bits))
        .collect()
}

/// The buffers of the solver and of the contact for the dress: what `ClothState` owns in
/// the application, and what it will own for the contact.
struct Buffers {
    positions: wgpu::Buffer,
    vel: wgpu::Buffer,
    disp: wgpu::Buffer,
    delta: wgpu::Buffer,
    indices: wgpu::Buffer,
    tri_rest: wgpu::Buffer,
    tri_order: wgpu::Buffer,
    hinges: [wgpu::Buffer; 3],
    links: wgpu::Buffer,
    bands: Option<[wgpu::Buffer; 2]>,
    uniforms: wgpu::Buffer,
    ranges: wgpu::Buffer,
    field: wgpu::TextureView,
    field_uniforms: wgpu::Buffer,
    skip_offsets: wgpu::Buffer,
    skip_entries: wgpu::Buffer,
    edge_ends: wgpu::Buffer,
    near: wgpu::Buffer,
    edge_near: wgpu::Buffer,
    push: wgpu::Buffer,
    items: wgpu::Buffer,
    cells: wgpu::Buffer,
    cell_items: wgpu::Buffer,
    block_sums: wgpu::Buffer,
    block: wgpu::Buffer,
    params: wgpu::Buffer,
    plan: Plan,
    counts: TouchCounts,
    fabric: Fabric,
    grown: f32,
}

impl Buffers {
    fn new(gpu: &Gpu, dress: &Dress) -> Self {
        use wgpu::BufferUsages as U;
        let garment = &dress.garment;
        let sized = |label, size: u64, usage| {
            gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: size.max(4),
                usage,
                mapped_at_creation: false,
            })
        };
        let storage = |label, size| sized(label, size, U::STORAGE | U::COPY_DST | U::COPY_SRC);
        let holding = |label, bytes: &[u8]| {
            let buffer = storage(label, bytes.len() as u64);
            gpu.queue.write_buffer(&buffer, 0, bytes);
            buffer
        };
        let uniform = |label, size| sized(label, size, solver::UNIFORM_USAGES);
        let bytes = garment.bytes();
        let touch_bytes = garment.touch_bytes();
        let per_vertex = bytes.positions.len() as u64;
        let counts = TouchCounts::of(garment).expect("a garment with its lists");

        let [nx, ny, nz] = dress.skin.dims();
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
            dress.skin.bytes(),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(2 * nx),
                rows_per_image: Some(ny),
            },
            size,
        );
        let field_uniforms = uniform("test.field", solver::FIELD_BYTES);
        solver::write_field(&gpu.queue, &field_uniforms, &dress.skin);

        let ranges = uniform("test.ranges", solver::RANGES_BYTES);
        let out = Self {
            positions: storage("test.positions", per_vertex),
            vel: storage("test.vel", per_vertex),
            disp: storage("test.disp", per_vertex),
            delta: storage("test.delta", per_vertex),
            indices: holding("test.indices", bytes.indices),
            tri_rest: holding("test.tri_rest", bytes.tri_rest),
            tri_order: holding("test.tri_order", bytes.tri_order),
            hinges: [
                holding("test.hinges", bytes.hinges),
                holding("test.vert_hinge_offsets", bytes.vert_hinge_offsets),
                holding("test.vert_hinge_entries", bytes.vert_hinge_entries),
            ],
            links: holding("test.links", bytes.links),
            bands: (!garment.bands.is_empty()).then(|| {
                [
                    holding("test.bands", bytes.bands),
                    holding("test.band_vertices", bytes.band_vertices),
                ]
            }),
            uniforms: uniform("test.uniforms", solver::UNIFORM_BYTES),
            plan: Plan::write(&gpu.queue, &ranges, garment).expect("a plan"),
            ranges,
            field: texture.create_view(&wgpu::TextureViewDescriptor::default()),
            field_uniforms,
            skip_offsets: holding("test.skip_offsets", touch_bytes.skip_offsets),
            skip_entries: holding("test.skip_entries", touch_bytes.skip_entries),
            edge_ends: holding("test.edge_ends", touch_bytes.edge_ends),
            near: storage("test.near", counts.near_bytes()),
            edge_near: storage("test.edge_near", counts.edge_near_bytes()),
            push: storage("test.push", counts.push_bytes()),
            items: storage("test.items", counts.items_bytes()),
            cells: storage("test.cells", counts.cells_bytes()),
            cell_items: storage("test.cell_items", counts.cell_items_bytes()),
            block_sums: storage("test.block_sums", counts.block_sums_bytes()),
            block: uniform("test.touch_block", BLOCK_BYTES),
            params: uniform("test.cells_params", PARAMS_BYTES),
            counts,
            fabric: dress.fabric,
            grown: dress.grown,
        };
        touch::write_block(
            &gpu.queue,
            &out.touching(),
            &TouchBlock::of(&dress.fabric, garment, &counts),
            &counts,
        );
        out.restart(gpu, garment);
        out
    }

    /// The dress at its pose again, at rest, with empty lists.
    fn restart(&self, gpu: &Gpu, garment: &Garment) {
        let bytes = garment.bytes();
        gpu.queue.write_buffer(&self.positions, 0, bytes.positions);
        let zero = vec![0_u8; bytes.positions.len()];
        for buffer in [&self.vel, &self.disp, &self.delta] {
            gpu.queue.write_buffer(buffer, 0, &zero);
        }
        touch::clear(&gpu.queue, &self.touching(), &self.counts);
    }

    fn solving(&self, skin: bool) -> SolverBuffers<'_> {
        let [hinges, vert_hinge_offsets, vert_hinge_entries] = &self.hinges;
        SolverBuffers {
            positions: &self.positions,
            vel: &self.vel,
            disp: &self.disp,
            delta: &self.delta,
            indices: &self.indices,
            tri_rest: &self.tri_rest,
            tri_order: &self.tri_order,
            hinges: Some(HingeBuffers {
                hinges,
                vert_hinge_offsets,
                vert_hinge_entries,
            }),
            links: Some(&self.links),
            bands: self.bands.as_ref().map(|[bands, vertices]| BandBuffers {
                bands,
                band_vertices: vertices,
            }),
            uniforms: &self.uniforms,
            ranges: &self.ranges,
            field: skin.then_some(FieldBuffers {
                uniforms: &self.field_uniforms,
                view: &self.field,
            }),
            rest: None,
        }
    }

    fn touching(&self) -> TouchBuffers<'_> {
        TouchBuffers {
            positions: &self.positions,
            disp: &self.disp,
            delta: &self.delta,
            indices: &self.indices,
            skip_offsets: &self.skip_offsets,
            skip_entries: &self.skip_entries,
            edge_ends: &self.edge_ends,
            near: &self.near,
            edge_near: &self.edge_near,
            push: &self.push,
            items: &self.items,
            cells: &self.cells,
            cell_items: &self.cell_items,
            block_sums: &self.block_sums,
            block: &self.block,
            params: &self.params,
        }
    }

    /// The rows of the vertices and those of the edges.
    fn lists(&self, gpu: &Gpu) -> (Vec<u32>, Vec<u32>) {
        let mut edges = words(&read(gpu, &self.edge_near));
        edges.truncate(self.counts.edges as usize * TOUCH_SLOTS);
        (words(&read(gpu, &self.near)), edges)
    }
}

/// The pipelines and the bind groups of the dress.
struct Run {
    solver: Solver,
    touch: Touch,
    bindings: SolverBindings,
    touch_bindings: TouchBindings,
}

impl Run {
    /// With the contact of the product, or with the one whose lists round as the oracle
    /// does if `exact`.
    fn new(gpu: &Gpu, buffers: &Buffers, vertices: u32, exact: bool) -> Self {
        let solver = Solver::new(&gpu.device);
        let touch = if exact {
            Touch::exact(&gpu.device)
        } else {
            Touch::new(&gpu.device)
        };
        Self {
            bindings: solver
                .bind(&gpu.device, &buffers.solving(true), vertices)
                .expect("the buffers of the dress"),
            touch_bindings: touch
                .bind(&gpu.device, &buffers.touching(), &buffers.counts)
                .expect("the buffers of the contact"),
            solver,
            touch,
        }
    }

    /// One step of the fall as the product runs it at `frame` (the growth and the ramp
    /// reach 1 in [`DRAPE_GROW_S`]), with the contact every `refresh` substeps (0: off).
    fn step(
        &self,
        gpu: &Gpu,
        buffers: &Buffers,
        frame: u32,
        contact: (u32, &mut u32),
        timestamp_writes: Option<wgpu::ComputePassTimestampWrites<'_>>,
    ) {
        self.step_grabbing(gpu, buffers, frame, contact, None, timestamp_writes);
    }

    /// The same with the cloth taken with the mouse, if `grabbing` is given.
    fn step_grabbing(
        &self,
        gpu: &Gpu,
        buffers: &Buffers,
        frame: u32,
        (refresh, age): (u32, &mut u32),
        grabbing: Option<Grabbing<'_>>,
        timestamp_writes: Option<wgpu::ComputePassTimestampWrites<'_>>,
    ) {
        let grown = (frame as f32 / 60.0 / DRAPE_GROW_S).min(buffers.grown);
        let settings = Settings {
            substeps: DRAPE_SUBSTEPS,
            growth: grown,
            ramp: grown,
            compression: COMPRESSION_SOFT,
            ..Settings::default()
        };
        solver::write_uniforms(
            &gpu.queue,
            &buffers.uniforms,
            &Uniforms::new(&buffers.fabric, &settings),
        );
        let mut encoder = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        self.solver.encode_grabbing(
            &mut encoder,
            &self.bindings,
            &buffers.plan,
            Passes {
                substeps: DRAPE_SUBSTEPS,
                link_passes: DRAPE_LINK_PASSES,
            },
            Some(Touching {
                touch: &self.touch,
                bindings: &self.touch_bindings,
                refresh,
                age,
            }),
            grabbing,
            timestamp_writes,
        );
        gpu.queue.submit([encoder.finish()]);
        wait(gpu);
    }

    /// One substep of the step of `frame`, alone: what [`Run::step`] does in
    /// [`DRAPE_SUBSTEPS`] of them.
    fn substep(&self, gpu: &Gpu, buffers: &Buffers, frame: u32, contact: (u32, &mut u32)) {
        self.substep_grabbing(gpu, buffers, frame, contact, None);
    }

    /// The same with the cloth taken with the mouse, if `grabbing` is given.
    fn substep_grabbing(
        &self,
        gpu: &Gpu,
        buffers: &Buffers,
        frame: u32,
        (refresh, age): (u32, &mut u32),
        grabbing: Option<Grabbing<'_>>,
    ) {
        let grown = (frame as f32 / 60.0 / DRAPE_GROW_S).min(buffers.grown);
        let settings = Settings {
            substeps: DRAPE_SUBSTEPS,
            growth: grown,
            ramp: grown,
            compression: COMPRESSION_SOFT,
            ..Settings::default()
        };
        solver::write_uniforms(
            &gpu.queue,
            &buffers.uniforms,
            &Uniforms::new(&buffers.fabric, &settings),
        );
        let mut encoder = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        self.solver.encode_grabbing(
            &mut encoder,
            &self.bindings,
            &buffers.plan,
            Passes {
                substeps: 1,
                link_passes: DRAPE_LINK_PASSES,
            },
            Some(Touching {
                touch: &self.touch,
                bindings: &self.touch_bindings,
                refresh,
                age,
            }),
            grabbing,
            None,
        );
        gpu.queue.submit([encoder.finish()]);
        wait(gpu);
    }

    /// A refresh of the lists alone.
    fn refresh(&self, gpu: &Gpu) {
        self.refresh_timed(gpu, None);
    }

    fn refresh_timed(
        &self,
        gpu: &Gpu,
        timestamp_writes: Option<wgpu::ComputePassTimestampWrites<'_>>,
    ) {
        let mut encoder = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("test.refresh"),
                timestamp_writes,
            });
            self.touch.encode_refresh(&mut pass, &self.touch_bindings);
        }
        gpu.queue.submit([encoder.finish()]);
        wait(gpu);
    }
}

/// Rows of two lists that are not the same entries with the same sides in the same order.
fn rows_that_differ(a: &[u32], b: &[u32]) -> usize {
    assert_eq!(a.len(), b.len());
    a.chunks(TOUCH_SLOTS)
        .zip(b.chunks(TOUCH_SLOTS))
        .filter(|(x, y)| x != y)
        .count()
}

/// The lists the GPU makes for the dress are those of the oracle to the bit, when they
/// round as it does (`Touch::exact`; those of the product are held to it within a
/// tolerance in `mou-sim`, `tests/gpu_near.rs`): at the pose from empty lists, and after
/// half a second of the fall with the contact, from the lists and the positions the GPU
/// has then.
#[test]
fn the_lists_of_the_dress_are_those_of_the_oracle() {
    let Some(gpu) = gpu() else { return };
    let dress = dress();
    let garment = &dress.garment;
    let n = garment.vertex_count();
    let buffers = Buffers::new(&gpu, &dress);
    let run = Run::new(&gpu, &buffers, n as u32, true);

    let cloth = garment.cloth();
    let uniforms = TouchUniforms::new(&Fabric::TELA, &cloth);
    let mut near = Near::new(n);
    near.watch_edges(&cloth, &dress.weld, EDGE_RINGS);
    let mut state = garment.state();
    let edge_rows = |near: &Near| -> Vec<u32> {
        (0..near.edges())
            .flat_map(|e| near.edge_row(e).to_vec())
            .collect()
    };
    let compare = |what: &str, near: &Near, lists: &(Vec<u32>, Vec<u32>)| {
        let want = edge_rows(near);
        let entries = |rows: &[u32]| rows.iter().filter(|&&e| e != TOUCH_NONE).count();
        let (vertices, edges) = (
            rows_that_differ(&lists.0, near.rows()),
            rows_that_differ(&lists.1, &want),
        );
        eprintln!(
            "abito 44, {what}: {} entries of {} vertices, {} of {} edges; rows that differ: \
             {vertices} of vertices, {edges} of edges",
            entries(near.rows()),
            n,
            entries(&want),
            near.edges(),
        );
        assert!(entries(near.rows()) > 0 && entries(&want) > 0, "{what}");
        assert_eq!((vertices, edges), (0, 0), "{what}");
    };

    // At the pose, from empty lists.
    run.refresh(&gpu);
    refresh_tuned(
        &mut near,
        &state,
        &cloth,
        garment.touch_skip(),
        &uniforms,
        &TouchTuning::GPU,
    );
    compare("the pose", &near, &buffers.lists(&gpu));

    // Half a second of the fall on the GPU, then both from what the GPU has.
    let mut age = TOUCH_AGE_NEW;
    for frame in 1..=30 {
        run.step(&gpu, &buffers, frame, (TOUCH_REFRESH_GPU, &mut age), None);
    }
    let positions = vectors(&read(&gpu, &buffers.positions));
    let (old, old_edges) = buffers.lists(&gpu);
    for (p, q) in state.pos.iter_mut().zip(&positions) {
        *p = glam::Vec4::from_array(*q);
    }
    assert!(state.is_finite(), "the fall on the GPU");
    for (k, &entry) in old.iter().enumerate() {
        near.set(k / TOUCH_SLOTS, k % TOUCH_SLOTS, entry);
    }
    for (k, &entry) in old_edges.iter().enumerate() {
        near.set_edge(k / TOUCH_SLOTS, k % TOUCH_SLOTS, entry);
    }
    run.refresh(&gpu);
    refresh_tuned(
        &mut near,
        &state,
        &cloth,
        garment.touch_skip(),
        &uniforms,
        &TouchTuning::GPU,
    );
    compare("after 30 steps", &near, &buffers.lists(&gpu));
}

/// The two timestamps of the last step, resolved in a command buffer of their own (on
/// Metal one recorded with the pass reads a stale end): its time in ms, `None` when they
/// did not come back.
fn elapsed_ms(gpu: &Gpu, queries: &wgpu::QuerySet, resolve: &wgpu::Buffer) -> Option<f64> {
    let mut encoder = gpu
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    encoder.resolve_query_set(queries, 0..2, resolve, 0);
    gpu.queue.submit([encoder.finish()]);
    let ticks = read(gpu, resolve);
    let tick = |k: usize| {
        let mut eight = [0_u8; 8];
        eight.copy_from_slice(&ticks[8 * k..8 * k + 8]);
        u64::from_le_bytes(eight)
    };
    let (begin, end) = (tick(0), tick(1));
    let period_ns = f64::from(gpu.queue.get_timestamp_period());
    (begin != 0 && end >= begin).then(|| (end - begin) as f64 * period_ns / 1e6)
}

/// Steps of the fall measured: the dress is at rest on the oracle by step 400 (AC-T03d).
const FALL_STEPS: u32 = 420;

#[test]
#[ignore = "a measure that prints: the fall of the dress on the GPU with the contact and without"]
#[allow(clippy::too_many_lines)] // one fall three times and its report
fn the_fall_of_the_dress_with_the_contact_is_timed() {
    /// What a disc of `GRAB_RADIUS_MM` holds on the mesh of the product, about.
    const HAND: u32 = 16;
    let Some(gpu) = gpu() else { return };
    let timed = gpu.caps.timestamp_query;
    if !timed {
        eprintln!("warning: no timestamp queries on this adapter, no time measured");
    }
    let dress = dress();
    let garment = &dress.garment;
    let buffers = Buffers::new(&gpu, &dress);
    let run = Run::new(&gpu, &buffers, garment.vertex_count() as u32, false);
    let queries = gpu.device.create_query_set(&wgpu::QuerySetDescriptor {
        label: Some("test.timer"),
        ty: wgpu::QueryType::Timestamp,
        count: 2,
    });
    let resolve = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("test.timer.resolve"),
        size: 2 * u64::from(wgpu::QUERY_SIZE),
        usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let counts = buffers.counts;
    eprintln!(
        "{} ({:?}), load not controlled; abito 44: {} vertices, {} triangles, {} edges, \
         sections of {} buckets, {} KB for the contact; {} dispatches a substep without it",
        gpu.caps.adapter_name,
        gpu.caps.backend,
        counts.vertices,
        counts.triangles,
        counts.edges,
        counts.section,
        counts.bytes(garment) / 1024,
        buffers.plan.dispatches_per_substep(DRAPE_LINK_PASSES, true),
    );
    let mut work = CrossWork::new();
    // The grab of as many vertices as it takes, so light that it moves nothing: its pass
    // alone, once a substep.
    let grab = Grab::new(&gpu.device);
    let held = grab.bind(
        &gpu.device,
        &buffers.positions,
        [&buffers.disp, &buffers.delta],
        &buffers.indices,
        Some(&buffers.near),
        counts.vertices,
        counts.triangles,
    );
    let list: Vec<GrabVertex> = (0..GRAB_MAX as u32)
        .map(|i| GrabVertex::new(i * 7, 1e-6))
        .collect();
    grab::write_list(&gpu.queue, &held, &list);
    // Off; as decided; as decided with the grab, of as many vertices as it takes and of a
    // hand; and with lists that are made once, which leaves the passes of the substeps alone.
    for (refresh, grabbed) in [
        (0, 0),
        (TOUCH_REFRESH_GPU, 0),
        (TOUCH_REFRESH_GPU, GRAB_MAX as u32),
        (TOUCH_REFRESH_GPU, HAND),
        (u32::MAX - 1, 0),
    ] {
        grab::write_block(
            &gpu.queue,
            &held,
            &GrabBlock::new(glam::Vec3::ZERO, glam::Vec3::ZERO, grabbed),
        );
        buffers.restart(&gpu, garment);
        let mut age = TOUCH_AGE_NEW;
        let mut samples = Vec::with_capacity(FALL_STEPS as usize);
        let mut crossed = Vec::new();
        for frame in 1..=FALL_STEPS {
            let writes = timed.then_some(wgpu::ComputePassTimestampWrites {
                query_set: &queries,
                beginning_of_pass_write_index: Some(0),
                end_of_pass_write_index: Some(1),
            });
            let grabbing = (grabbed > 0).then_some(Grabbing {
                grab: &grab,
                bindings: &held,
                seize: frame == 1,
            });
            run.step_grabbing(&gpu, &buffers, frame, (refresh, &mut age), grabbing, writes);
            if timed && let Some(ms) = elapsed_ms(&gpu, &queries, &resolve) {
                samples.push(ms);
            }
            if frame % 60 == 0 {
                let positions = vectors(&read(&gpu, &buffers.positions));
                assert!(
                    positions.iter().flatten().all(|x| x.is_finite()),
                    "not a number at step {frame}"
                );
                let pairs = crossings(&positions, &garment.indices, &dress.weld, &mut work).pairs;
                crossed.push((frame, pairs));
            }
        }
        samples.sort_by(f64::total_cmp);
        let at = |q: f64| quantile(&samples, q);
        let vel = vectors(&read(&gpu, &buffers.vel));
        let fastest = vel
            .iter()
            .map(|v| (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt())
            .fold(0.0, f32::max);
        eprintln!(
            "sim.solve, abito 44, contact {}{}: least {:.3} ms, 10th {:.3}, median {:.3}, 95th \
             {:.3} over {} steps of {DRAPE_SUBSTEPS} substeps; pairs that cross at step: \
             {crossed:?}; fastest vertex at the end {fastest:.2} mm/s",
            match refresh {
                0 => "off".to_owned(),
                TOUCH_REFRESH_GPU => format!("on, lists every {refresh} substeps"),
                _ => "on, lists made once".to_owned(),
            },
            match grabbed {
                0 => String::new(),
                HAND => format!(" and the grab of {HAND}"),
                _ => " and the grab".to_owned(),
            },
            at(0.0),
            at(0.1),
            at(0.5),
            at(0.95),
            samples.len(),
        );
    }
    // A refresh of the lists alone, where the fall with the lists made once left the dress.
    if timed {
        let mut samples = Vec::new();
        for _ in 0..200 {
            let writes = wgpu::ComputePassTimestampWrites {
                query_set: &queries,
                beginning_of_pass_write_index: Some(0),
                end_of_pass_write_index: Some(1),
            };
            run.refresh_timed(&gpu, Some(writes));
            if let Some(ms) = elapsed_ms(&gpu, &queries, &resolve) {
                samples.push(ms);
            }
        }
        samples.sort_by(f64::total_cmp);
        eprintln!(
            "a refresh of the lists alone, abito 44 at rest: least {:.3} ms, 10th {:.3}, \
             median {:.3}, 95th {:.3} over {} runs",
            quantile(&samples, 0.0),
            quantile(&samples, 0.1),
            quantile(&samples, 0.5),
            quantile(&samples, 0.95),
            samples.len(),
        );
    }
}

/// The value at `q` of the way through `sorted`; not a number if it is empty.
fn quantile(sorted: &[f64], q: f64) -> f64 {
    sorted
        .get(((sorted.len() as f64 - 1.0) * q) as usize)
        .copied()
        .unwrap_or(f64::NAN)
}

const MONOSPALLA: &str = include_str!("../../../tests/golden/abito-monospalla/project.json");

/// Only the garments, and the runs of the drags, whose name holds `MOU_ONLY`, if set: a
/// measure of one case alone.
fn only(name: &str) -> bool {
    std::env::var("MOU_ONLY").map_or(true, |wanted| name.contains(&wanted))
}

/// The garments the contact was never tried on, with the dress: document, size and name.
const GARMENTS: [(&str, u32, &str); 10] = [
    (MONOSPALLA, 38, "abito-monospalla 38"),
    (MONOSPALLA, 42, "abito-monospalla 42"),
    (
        include_str!("../../../tests/golden/tuta/project.json"),
        54,
        "tuta 54",
    ),
    (ABITO, 38, "abito 38"),
    (ABITO, 42, "abito 42"),
    (ABITO, 44, "abito 44"),
    (
        include_str!("../../../tests/golden/gonna-ruota/project.json"),
        38,
        "gonna-ruota 38",
    ),
    (
        include_str!("../../../tests/golden/pantaloni/project.json"),
        44,
        "pantaloni 44",
    ),
    (
        include_str!("../../../tests/golden/tuta/project.json"),
        44,
        "tuta 44",
    ),
    (
        include_str!("../../../tests/golden/abito-lungo/project.json"),
        44,
        "abito-lungo 44",
    ),
];

/// Steps of the fall of [`GARMENTS`]: ten seconds, as the probes on the CPU.
const LONG_FALL_STEPS: u32 = 600;
/// A garment is at rest when no vertex goes faster than this, mm/s, for [`REST_FRAMES`]
/// steps in a row (D81).
const REST_SPEED_MM_S: f32 = 10.0;
const REST_FRAMES: u32 = 30;

/// What a fall of [`LONG_FALL_STEPS`] steps showed: the pairs that cross at every second,
/// the step at which the garment was at rest, the fastest vertex at the end, mm/s.
struct Fall {
    crossed: Vec<u32>,
    rest: Option<u32>,
    fastest: f32,
    /// The longest run of steps with no vertex over [`REST_SPEED_MM_S`], and the fastest
    /// vertex of the last two seconds, mm/s.
    quiet: u32,
    late: f32,
}

/// With the contact of the product, or with lists that round as the oracle's if `exact`.
fn long_fall(gpu: &Gpu, dress: &Dress, refresh: u32, exact: bool, work: &mut CrossWork) -> Fall {
    let garment = &dress.garment;
    let buffers = Buffers::new(gpu, dress);
    let run = Run::new(gpu, &buffers, garment.vertex_count() as u32, exact);
    let (mut longest, mut late) = (0, 0.0_f32);
    let mut age = TOUCH_AGE_NEW;
    let mut crossed = Vec::new();
    let (mut quiet, mut rest, mut fastest) = (0, None, 0.0_f32);
    for frame in 1..=LONG_FALL_STEPS {
        run.step(gpu, &buffers, frame, (refresh, &mut age), None);
        fastest = vectors(&read(gpu, &buffers.vel))
            .iter()
            .map(|v| (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt())
            .fold(0.0, f32::max);
        assert!(fastest.is_finite(), "not a number at step {frame}");
        quiet = if fastest < REST_SPEED_MM_S {
            quiet + 1
        } else {
            0
        };
        if quiet == REST_FRAMES && rest.is_none() {
            rest = Some(frame);
        }
        longest = longest.max(quiet);
        if frame > LONG_FALL_STEPS - 120 {
            late = late.max(fastest);
        }
        if frame % 60 == 0 {
            let positions = vectors(&read(gpu, &buffers.positions));
            crossed.push(crossings(&positions, &garment.indices, &dress.weld, work).pairs);
        }
    }
    Fall {
        crossed,
        rest,
        fastest,
        quiet: longest,
        late,
    }
}

/// Every garment falls on the GPU with the contact of the product: no pair of triangles
/// crosses at any second of the fall, and the garment comes to rest if it does without
/// the contact. The pairs that cross already in the pose are printed, with their pieces
/// and where they are: the contact did not make them.
#[test]
#[ignore = "ten garments fall twice for ten seconds each on the GPU"]
fn the_garments_fall_without_crossing_and_rest() {
    let Some(gpu) = gpu() else { return };
    let mut work = CrossWork::new();
    let mut failed = Vec::new();
    for (json, size, name) in GARMENTS {
        if !only(name) {
            continue;
        }
        let dress = worn(json, size);
        let garment = &dress.garment;
        let mut in_pose = Vec::new();
        crossings_each(
            &garment.positions,
            &garment.indices,
            &dress.weld,
            &mut work,
            |t, u| {
                let corner = |t: u32, k: usize| garment.indices[3 * t as usize + k] as usize;
                let at = garment.positions[corner(t, 0)];
                in_pose.push(format!(
                    "pieces {} and {} at ({:.0}, {:.0}, {:.0})",
                    garment.rest[corner(t, 0)].piece,
                    garment.rest[corner(u, 0)].piece,
                    at[0],
                    at[1],
                    at[2]
                ));
            },
        );
        let on = long_fall(&gpu, &dress, TOUCH_REFRESH_GPU, false, &mut work);
        let off = long_fall(&gpu, &dress, 0, false, &mut work);
        if on.rest.is_none() {
            // Whether it is the rounding of the lists.
            let exact = long_fall(&gpu, &dress, TOUCH_REFRESH_GPU, true, &mut work);
            eprintln!(
                "{name} never rests with the contact: longest quiet run {} steps, fastest \
                 vertex of the last two seconds {:.1} mm/s; with lists that round as the \
                 oracle's: at rest at step {:?}, longest quiet run {}, {:.1} mm/s, pairs \
                 that cross {:?}",
                on.quiet, on.late, exact.rest, exact.quiet, exact.late, exact.crossed
            );
        }
        eprintln!(
            "{name}: {} vertices, {} triangles; with the contact: pairs that cross at every \
             second {:?}, at rest at step {:?}, fastest vertex at the end {:.2} mm/s, of \
             the last two seconds {:.1}, longest quiet run {} steps; \
             without: {:?}, {:?}, {:.2}; in the pose {} pairs cross: {in_pose:?}",
            garment.vertex_count(),
            garment.triangle_count(),
            on.crossed,
            on.rest,
            on.fastest,
            on.late,
            on.quiet,
            off.crossed,
            off.rest,
            off.fastest,
            in_pose.len(),
        );
        if on.crossed.iter().any(|&pairs| pairs > 0) || (on.rest.is_none() && off.rest.is_some()) {
            failed.push(name);
        }
    }
    assert!(
        failed.is_empty(),
        "cross, or rest only without the contact: {failed:?}"
    );
}

/// What the falls come to, to the bit: every garment of [`GARMENTS`] after five seconds of the
/// fall with the contact of the product, the positions and the velocities as one number (FNV-1a
/// of their bytes). The same on one adapter at every run; a change that leaves the fall alone
/// leaves them all.
#[test]
#[ignore = "a measure that prints: ten garments fall for five seconds each on the GPU"]
fn what_the_falls_come_to() {
    let Some(gpu) = gpu() else { return };
    for (json, size, name) in GARMENTS {
        if !only(name) {
            continue;
        }
        let dress = worn(json, size);
        let buffers = Buffers::new(&gpu, &dress);
        let run = Run::new(&gpu, &buffers, dress.garment.vertex_count() as u32, false);
        let mut age = TOUCH_AGE_NEW;
        for frame in 1..=300 {
            run.step(&gpu, &buffers, frame, (TOUCH_REFRESH_GPU, &mut age), None);
        }
        let mut hash = 0xcbf2_9ce4_8422_2325_u64;
        for buffer in [&buffers.positions, &buffers.vel] {
            for byte in read(&gpu, buffer) {
                hash = (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3);
            }
        }
        println!("FALL {name}: {hash:016x}");
    }
}

/// How pressed the cloth nobody touches is: the garments of [`GARMENTS`] (`MOU_ONLY`
/// chooses) fall for ten seconds, and over the last second, after every step, what the
/// contact repaired of every vertex that stopped no approach (`touch::spare`): the most,
/// and how many vertices are over what the hand gives from (`grab::GRAB_YIELD_FROM_MM`) and
/// over where it stops. A hand that reads this must not find a garment at rest pressed.
#[test]
#[ignore = "a measure that prints: ten garments fall for ten seconds each on the GPU"]
fn how_pressed_the_cloth_at_rest_is() {
    let Some(gpu) = gpu() else { return };
    for (json, size, name) in GARMENTS {
        if !only(name) {
            continue;
        }
        let dress = worn(json, size);
        let buffers = Buffers::new(&gpu, &dress);
        let n = dress.garment.vertex_count();
        let run = Run::new(&gpu, &buffers, n as u32, false);
        let mut age = TOUCH_AGE_NEW;
        let mut worst = vec![0.0_f32; n];
        for frame in 1..=LONG_FALL_STEPS {
            run.step(&gpu, &buffers, frame, (TOUCH_REFRESH_GPU, &mut age), None);
            if frame > LONG_FALL_STEPS - 60 {
                for (most, d) in worst.iter_mut().zip(vectors(&read(&gpu, &buffers.delta))) {
                    *most = most.max(glam::Vec3::from_slice(&d[..3]).length());
                }
            }
        }
        let over = |limit: f32| worst.iter().filter(|&&x| x > limit).count();
        let most = worst.iter().copied().fold(0.0, f32::max);
        println!(
            "PRESSED {name}: {n} vertices; the most {most:.4} mm; over 0.005: {}, over 0.01: {}, \
             over 0.02: {}, over 0.05: {}, over 0.12: {}",
            over(0.005),
            over(0.01),
            over(0.02),
            over(0.05),
            over(0.12)
        );
    }
}

/// The widest seam pair at rest, mm (M4-T16, as `gpu_drape_fall.rs`).
const PAIR_MM: f32 = 1.0;
/// Steps the dress is given to come to rest after it is dragged about.
const SETTLE_STEPS: u32 = 720;

/// How the dress is dragged about in a run of [`drags`]: the mouse takes the cloth with a ray
/// from any side, jumps at once to a point some way off, anywhere, into the body too, jumps
/// again every so many steps, and lets go; the target goes after it through `follow`, as in
/// the product.
#[derive(Clone, Copy, Debug)]
struct Series {
    name: &'static str,
    /// Steps of all the drags.
    steps: u32,
    /// Steps the cloth is held in a drag, and steps it is free before the next.
    held: u32,
    free: u32,
    /// Steps between two jumps of the mouse while the cloth is held.
    jump: u32,
    /// How far from the point taken the mouse jumps, mm: at least, at most.
    far: [f32; 2],
    /// The rays aim at heights of the dress between these shares of it, from the hem.
    heights: [f32; 2],
    /// After its first jump in a drag the mouse jumps to the other side of the point taken,
    /// as far: to and fro.
    flip: bool,
}

/// The drags every measure of the note was made with until 2026-12-29: six of them, a second
/// and a third each, the mouse jumps twice. They leave a knot about once in a hundred runs.
const MILD: Series = Series {
    name: "mild",
    steps: 600,
    held: 80,
    free: 20,
    jump: 40,
    far: [150.0, 400.0],
    heights: [0.0, 1.0],
    flip: false,
};

/// Harder, and what the product lets a hand do: the cloth is taken in the lower two fifths
/// of the dress, where 15 of the 19 known knots are, and the mouse jumps four times in a drag
/// to the end of the leash of the product (300 mm), so that the target is always on its way
/// at its full 400 mm/s. Four drags of two seconds and two thirds. On seeds 2001-2096 pairs
/// cross at some count in 13 runs of 96 (once in 40 with [`MILD`]), all of them while the
/// cloth is held, and one run ends with a knot (the note, 2026-12-29).
const HEM: Series = Series {
    name: "hem",
    steps: 720,
    held: 160,
    free: 20,
    jump: 40,
    far: [300.0, 300.0],
    heights: [0.0, 0.4],
    flip: false,
};

/// The series of `MOU_SERIES`: [`MILD`] if it is not set, `hem` for [`HEM`], or nine numbers
/// with commas between, to try another: the steps, those held and free, those between two
/// jumps, how far (least, most), the heights (lowest, highest), and 1 for to and fro.
fn asked_series() -> Series {
    match std::env::var("MOU_SERIES").as_deref() {
        Err(_) | Ok("mild") => MILD,
        Ok("hem") => HEM,
        Ok(spec) if spec.contains(',') => {
            let n: Vec<f32> = spec
                .split(',')
                .map(|x| x.parse().expect("a number"))
                .collect();
            Series {
                name: "asked",
                steps: n[0] as u32,
                held: n[1] as u32,
                free: n[2] as u32,
                jump: n[3] as u32,
                far: [n[4], n[5]],
                heights: [n[6], n[7]],
                flip: n[8] != 0.0,
            }
        }
        Ok(other) => panic!("no series {other}"),
    }
}

/// The longest side of a triangle of `positions` over its length on the paper.
fn stretch(garment: &Garment, positions: &[[f32; 4]]) -> f32 {
    let mut worst = 0.0_f32;
    for tri in garment.indices.as_chunks::<3>().0 {
        for (a, b) in [(tri[0], tri[1]), (tri[1], tri[2]), (tri[2], tri[0])] {
            let (a, b) = (a as usize, b as usize);
            let paper = glam::Vec2::from_array(garment.rest[a].uv)
                .distance(glam::Vec2::from_array(garment.rest[b].uv));
            let now = glam::Vec3::from_slice(&positions[a][..3])
                .distance(glam::Vec3::from_slice(&positions[b][..3]));
            worst = worst.max(now / paper);
        }
    }
    worst
}

/// No side of a triangle is longer than this many times its length on the paper while
/// the dress is dragged about.
const DRAG_STRETCH: f32 = 1.6;

/// The widest seam pair of `positions`, mm, and the vertices inside the skin.
fn seams_and_skin(dress: &Dress, positions: &[[f32; 4]]) -> (f32, usize) {
    let at = |i: u32| glam::Vec3::from_slice(&positions[i as usize][..3]);
    let widest = dress
        .garment
        .links
        .iter()
        .filter(|link| link.rest1 == 0.0)
        .map(|link| at(link.a).distance(at(link.b)))
        .fold(0.0, f32::max);
    let inside = (0..positions.len() as u32)
        .filter(|&i| dress.skin.sample_slope(at(i)).0 < 0.0)
        .count();
    (widest, inside)
}

/// What [`drag_about`] finds once the dress is let go for good.
#[derive(Debug, Clone, Copy)]
struct Dragged {
    /// Pairs of triangles that cross [`SETTLE_STEPS`] steps after the last release, or
    /// at rest if it comes sooner.
    crossed: u32,
    /// Steps from the last release to the rest of D81, if it comes.
    rest: Option<u32>,
}

/// A run of [`drags`], with what is asked of it and how its knots came.
struct Drags {
    run: Dragged,
    /// Pairs that cross at the last release.
    let_go: u32,
    /// How far the drags took a vertex from where it rested, mm, at most.
    carried: f32,
    /// The longest side of a triangle over its length on the paper, dragged.
    stretched: f32,
    /// The widest seam pair, mm, and the vertices inside the skin: before and after.
    seams: [(f32, usize); 2],
    /// Every [`TRACE_STEPS`] steps from the first drag: the step, whether the cloth was
    /// held, the pairs that crossed.
    trace: Vec<(u32, bool, u32)>,
    /// At the first count with pairs that cross while the cloth is held: how far the nearest
    /// of their triangles is from the nearest vertex held, mm.
    from_hand: Option<f32>,
    /// Every place the hand was asked to go.
    legs: Vec<Leg>,
    /// The pairs that cross in the end.
    knots: Vec<[u32; 2]>,
    after: Vec<[f32; 4]>,
    /// The fastest a vertex ended a step of the drags, mm/s, and the steps of the drags that
    /// a vertex ended faster than [`LISTS_HOLD_MM_S`].
    fastest: f32,
    fast_steps: u32,
}

/// What a vertex goes at 0.5 mm a substep, mm/s: two of them close at the 1 mm a substep the
/// lists of the contact hold.
const LISTS_HOLD_MM_S: f32 = 900.0;

/// How often the pairs that cross are counted in a run of [`drags`], steps.
const TRACE_STEPS: u32 = 10;

/// The dress at rest is taken with rays from all round and dragged about for
/// the steps of the series asked for ([`asked_series`]) as the product would: in [`MILD`] the mouse jumps at once to a point 150 to
/// 400 mm away, anywhere, into the body too, and again halfway; the target goes there
/// through `follow`. Nothing is ever not a number.
fn drags(gpu: &Gpu, dress: &Dress, seed: u64) -> Drags {
    drags_seen(gpu, dress, seed, &mut Watch::default())
}

/// Substeps between two looks at the lists once the cloth has been taken: as the product, or
/// `MOU_LOOKS`.
fn looks_held() -> u32 {
    asked("MOU_LOOKS", u64::from(TOUCH_REFRESH_GPU)) as u32
}

/// Who sees a substep, and who sees the positions and the lists after a step.
type See<'a> = &'a mut dyn FnMut(Seen);
type SeeLists<'a> = &'a mut dyn FnMut(&[[f32; 4]], &(Vec<u32>, Vec<u32>));

/// What [`drags_seen`] shows of a run besides its end.
#[derive(Default)]
struct Watch<'a> {
    /// The pairs that cross after every step, from the first drag.
    steps: Option<&'a mut Vec<Vec<[u32; 2]>>>,
    /// The steps, counted from the first drag, taken a substep at a time, and who sees each.
    close: Option<(Range<u32>, See<'a>)>,
    /// The positions and the lists of the vertices and of the edges after every step: with a
    /// look every 1, 2, 3, 5 or 10 substeps the lists are then as old as they get.
    ended: Option<SeeLists<'a>>,
    /// The substeps are shown with the positions alone: the lists are large to read.
    light: bool,
    /// What is done differently: from a step on, for some steps.
    otherwise: Option<(Range<u32>, Otherwise)>,
}

/// What a run of [`drags_seen`] does differently in some steps, to see what a knot hangs on.
#[derive(Clone, Copy, Debug)]
enum Otherwise {
    /// The lists are looked at every so many substeps.
    Looks(u32),
    /// Every coordinate is moved by up to so much, mm, once, before the first step: nothing
    /// that matters, but no longer the same run.
    Jitter(f32),
}

/// The dress after one substep of a run.
struct Seen {
    /// The step from the first drag, and the substep in it.
    at: (u32, u32),
    positions: Vec<[f32; 4]>,
    near: Vec<u32>,
    edge_near: Vec<u32>,
    /// The weights of the contacts every vertex had, `load_of` in `touch.wgsl`.
    loads: Vec<f32>,
    /// Substeps since the lists were last looked at.
    age: u32,
    /// The vertices held and their weights; empty when the cloth is free.
    held: Vec<(u32, f32)>,
    /// What the contact repaired of every vertex that stopped no approach, mm: what the hand
    /// reads in the next substep to give (`grab::step_max`).
    spares: Vec<f32>,
    /// From the point taken to where the hand wants it, mm; zero when the cloth is free.
    pull: glam::Vec3,
}

impl Watch<'_> {
    /// Step `at` of the run, whole or a substep at a time.
    #[allow(clippy::too_many_arguments)] // what a step takes, and what is watched
    fn step(
        &mut self,
        gpu: &Gpu,
        dress: &Dress,
        (run, buffers): (&Run, &Buffers),
        (at, frame): (u32, u32),
        age: &mut u32,
        grabbing: Option<Grabbing<'_>>,
        (list, pull): (&[GrabVertex], glam::Vec3),
        work: &mut CrossWork,
    ) {
        let mut refresh = looks_held();
        match &self.otherwise {
            Some((steps, Otherwise::Looks(every))) if steps.contains(&at) => refresh = *every,
            Some((steps, Otherwise::Jitter(most))) if steps.start == at => {
                let mut positions = vectors(&read(gpu, &buffers.positions));
                let mut seed = 1_u32;
                for x in positions.iter_mut().flat_map(|p| &mut p[..3]) {
                    seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    *x += most * ((seed >> 8) as f32 / (1 << 23) as f32 - 1.0);
                }
                let bytes: Vec<u8> = positions
                    .iter()
                    .flatten()
                    .flat_map(|x| x.to_le_bytes())
                    .collect();
                gpu.queue.write_buffer(&buffers.positions, 0, &bytes);
            }
            _ => {}
        }
        match &mut self.close {
            Some((steps, see)) if steps.contains(&at) => {
                for k in 0..DRAPE_SUBSTEPS {
                    let grabbing = grabbing.map(|held| Grabbing {
                        seize: held.seize && k == 0,
                        ..held
                    });
                    run.substep_grabbing(gpu, buffers, frame, (refresh, &mut *age), grabbing);
                    let (near, edge_near) = if self.light {
                        (Vec::new(), Vec::new())
                    } else {
                        buffers.lists(gpu)
                    };
                    see(Seen {
                        at: (at, k),
                        positions: vectors(&read(gpu, &buffers.positions)),
                        near,
                        edge_near,
                        loads: words(&read(gpu, &buffers.push))
                            .as_chunks::<8>()
                            .0
                            .iter()
                            .map(|w| w[7] as f32 / 65_536.0)
                            .collect(),
                        age: *age,
                        held: if grabbing.is_some() {
                            list.iter().map(|g| (g.index, g.weight)).collect()
                        } else {
                            Vec::new()
                        },
                        spares: vectors(&read(gpu, &buffers.delta))
                            .iter()
                            .map(|d| glam::Vec3::from_slice(&d[..3]).length())
                            .collect(),
                        pull: if grabbing.is_some() {
                            pull
                        } else {
                            glam::Vec3::ZERO
                        },
                    });
                }
            }
            _ => run.step_grabbing(gpu, buffers, frame, (refresh, age), grabbing, None),
        }
        if let Some(ended) = &mut self.ended {
            ended(
                &vectors(&read(gpu, &buffers.positions)),
                &buffers.lists(gpu),
            );
        }
        if let Some(steps) = &mut self.steps {
            let positions = vectors(&read(gpu, &buffers.positions));
            let mut pairs = Vec::new();
            crossings_each(
                &positions,
                &dress.garment.indices,
                &dress.weld,
                work,
                |t, u| {
                    pairs.push([t, u]);
                },
            );
            pairs.sort_unstable();
            steps.push(pairs);
        }
    }
}

/// [`drags`], showing what `watch` asks for.
#[allow(clippy::too_many_lines)] // the fall, the drags and the rest
fn drags_seen(gpu: &Gpu, dress: &Dress, seed: u64, watch: &mut Watch<'_>) -> Drags {
    let garment = &dress.garment;
    let n = garment.vertex_count();
    let buffers = Buffers::new(gpu, dress);
    let run = Run::new(gpu, &buffers, n as u32, false);
    let grab = Grab::new(&gpu.device);
    let held = grab.bind(
        &gpu.device,
        &buffers.positions,
        [&buffers.disp, &buffers.delta],
        &buffers.indices,
        Some(&buffers.near),
        n as u32,
        garment.triangle_count() as u32,
    );
    let mut work = CrossWork::new();
    let mut age = TOUCH_AGE_NEW;
    let mut frame = 0;
    // To rest first, as the dress is when it is taken.
    for _ in 0..FALL_STEPS {
        frame += 1;
        run.step(gpu, &buffers, frame, (TOUCH_REFRESH_GPU, &mut age), None);
    }
    let before = vectors(&read(gpu, &buffers.positions));
    let (pair_before, inside_before) = seams_and_skin(dress, &before);
    let crossed_before = crossings(&before, &garment.indices, &dress.weld, &mut work).pairs;

    // The box of the dress: the rays come from a circle round its axis.
    let (mut low, mut high) = (glam::Vec3::MAX, glam::Vec3::MIN);
    for p in &before {
        let p = glam::Vec3::from_slice(&p[..3]);
        (low, high) = (low.min(p), high.max(p));
    }
    let centre = 0.5 * (low + high);
    let mut seed = seed;
    let first_seed = seed;
    let mut roll = || {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (seed >> 40) as f32 / (1_u64 << 24) as f32
    };
    let mut list = Vec::new();
    let mut select_work = GrabWork::default();
    let (mut drags, mut missed, mut farthest) = (0, 0, 0.0_f32);
    // How far the drags take a vertex from where it rested, mm, at most.
    let mut carried = 0.0_f32;
    // The longest side of a triangle over its length on the paper, at rest and dragged.
    let stretch_before = stretch(garment, &before);
    let mut stretched = 0.0_f32;
    let mut trace = Vec::new();
    let mut from_hand = None;
    let mut legs = Vec::new();
    let mut dragged = 0;
    let (mut fastest_dragged, mut fast_steps) = (0.0_f32, 0);
    let series = asked_series();
    while dragged < series.steps {
        // A ray towards the axis, from any side, at a height of the dress the series takes.
        let angle = roll() * std::f32::consts::TAU;
        let [lowest, highest] = series.heights;
        let height = low.y + (lowest + roll() * (highest - lowest)) * (high.y - low.y);
        let axis = glam::Vec3::new(centre.x, height, centre.z);
        let origin = axis + 900.0 * glam::Vec3::new(angle.sin(), 0.0, angle.cos());
        let direction = (axis - origin).normalize();
        grab::write_ray(&gpu.queue, &held, origin, direction);
        let mut encoder = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
            grab.encode_pick(&mut pass, &held);
        }
        gpu.queue.submit([encoder.finish()]);
        let Some(hit) = grab::hit_of(&read(gpu, held.result())) else {
            missed += 1;
            assert!(missed < 200, "no ray meets the dress");
            continue;
        };
        select(garment, &hit, &mut select_work, &mut list);
        grab::write_list(&gpu.queue, &held, &list);
        let anchor = origin + hit.t * direction;
        let mut target = anchor;
        let mut wanted = anchor;
        for step in 0..series.held + series.free {
            frame += 1;
            dragged += 1;
            if step % series.jump == 0 && step < series.held {
                if series.flip && step > 0 {
                    wanted = anchor - (wanted - anchor);
                } else {
                    // Anywhere that far: outwards, along the cloth, into the body.
                    let way = glam::Vec3::new(roll() - 0.5, roll() - 0.5, roll() - 0.5)
                        .try_normalize()
                        .unwrap_or(glam::Vec3::X);
                    let [nearest, farthest_asked] = series.far;
                    wanted = anchor + way * (nearest + (farthest_asked - nearest) * roll());
                }
                farthest = farthest.max(wanted.distance(anchor));
                // Where the cloth is taken and where it is asked to go, as the hand sees it:
                // out of the body, up, and along the cloth.
                let out = glam::Vec3::new(angle.sin(), 0.0, angle.cos());
                let along = out.cross(glam::Vec3::Y);
                let asked = wanted - anchor;
                legs.push(Leg {
                    step: dragged,
                    height: (anchor.y - low.y) / (high.y - low.y),
                    out: asked.dot(out),
                    up: asked.y,
                    along: asked.dot(along),
                });
            }
            let grabbing = (step < series.held).then(|| {
                target = follow(target, wanted, 1.0 / 60.0);
                grab::write_block(
                    &gpu.queue,
                    &held,
                    &GrabBlock::new(anchor, target, list.len() as u32),
                );
                Grabbing {
                    grab: &grab,
                    bindings: &held,
                    seize: step == 0,
                }
            });
            watch.step(
                gpu,
                dress,
                (&run, &buffers),
                (dragged, frame),
                &mut age,
                grabbing,
                (&list, target - anchor),
                &mut work,
            );
            let quickest = vectors(&read(gpu, &buffers.vel))
                .iter()
                .map(|v| glam::Vec3::from_slice(&v[..3]).length())
                .fold(0.0, f32::max);
            fastest_dragged = fastest_dragged.max(quickest);
            fast_steps += u32::from(quickest > LISTS_HOLD_MM_S);
            if dragged % TRACE_STEPS == 0 {
                let positions = vectors(&read(gpu, &buffers.positions));
                let pairs = crossings(&positions, &garment.indices, &dress.weld, &mut work).pairs;
                trace.push((dragged, step < series.held, pairs));
                if pairs > 0 && step < series.held && from_hand.is_none() {
                    from_hand = Some(nearest_held(dress, &positions, &list, &mut work));
                }
                assert!(
                    positions.iter().flatten().all(|x| x.is_finite()),
                    "not a number in drag {drags}, step {step}"
                );
                stretched = stretched.max(stretch(garment, &positions));
                for (p, q) in positions.iter().zip(&before) {
                    carried = carried.max(
                        glam::Vec3::from_slice(&p[..3]).distance(glam::Vec3::from_slice(&q[..3])),
                    );
                }
            }
        }
        drags += 1;
    }
    let let_go = vectors(&read(gpu, &buffers.positions));
    let crossed_let_go = crossings(&let_go, &garment.indices, &dress.weld, &mut work).pairs;

    // Let go for good: to rest.
    let (mut quiet, mut rest) = (0, None);
    for step in 1..=SETTLE_STEPS {
        frame += 1;
        watch.step(
            gpu,
            dress,
            (&run, &buffers),
            (dragged + step, frame),
            &mut age,
            None,
            (&[], glam::Vec3::ZERO),
            &mut work,
        );
        let fastest = vectors(&read(gpu, &buffers.vel))
            .iter()
            .map(|v| (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt())
            .fold(0.0, f32::max);
        assert!(
            fastest.is_finite(),
            "not a number {step} steps after the release"
        );
        if step % TRACE_STEPS == 0 {
            let positions = vectors(&read(gpu, &buffers.positions));
            let pairs = crossings(&positions, &garment.indices, &dress.weld, &mut work).pairs;
            trace.push((dragged + step, false, pairs));
        }
        quiet = if fastest < REST_SPEED_MM_S {
            quiet + 1
        } else {
            0
        };
        if quiet == REST_FRAMES {
            rest = Some(step);
            break;
        }
    }
    let after = vectors(&read(gpu, &buffers.positions));
    let (pair, inside) = seams_and_skin(dress, &after);
    let mut knots = Vec::new();
    crossings_each(&after, &garment.indices, &dress.weld, &mut work, |t, u| {
        knots.push([t, u]);
    });
    knots.sort_unstable();
    let crossed = knots.len() as u32;
    eprintln!(
        "abito 44, seed {first_seed}: {drags} drags in {dragged} steps ({missed} rays missed), targets up to \
         {farthest:.0} mm away, a vertex carried {carried:.0} mm at most, the longest side {stretched:.3} of its length on the paper ({stretch_before:.3} at rest); before: widest seam pair {pair_before:.3} mm, \
         {inside_before} vertices inside the skin, {crossed_before} pairs cross; at the \
         last release {crossed_let_go} pairs cross; at rest {rest:?} steps after it: \
         {pair:.3} mm, {inside} inside, {crossed} cross"
    );
    Drags {
        run: Dragged { crossed, rest },
        let_go: crossed_let_go,
        carried,
        stretched,
        seams: [(pair_before, inside_before), (pair, inside)],
        trace,
        from_hand,
        legs,
        knots,
        after,
        fastest: fastest_dragged,
        fast_steps,
    }
}

/// A run of [`drags`] of which is asked, besides: no side is stretched past
/// [`DRAG_STRETCH`], and once let go the seams are closed as before and no vertex is inside
/// the skin.
fn drag_about(gpu: &Gpu, dress: &Dress, seed: u64) -> Drags {
    let found = drags(gpu, dress, seed);
    let (carried, stretched) = (found.carried, found.stretched);
    let [(pair_before, inside_before), (pair, inside)] = found.seams;
    assert!(
        carried > 50.0,
        "the drags carried the cloth {carried} mm only"
    );
    assert!(
        stretched < DRAG_STRETCH,
        "a side at {stretched} of its length"
    );
    assert!(
        pair <= PAIR_MM.max(pair_before),
        "a seam pair {pair} mm wide"
    );
    assert!(inside <= inside_before, "{inside} vertices inside the skin");
    found
}

/// One run of [`drag_about`] comes back to rest with no pair that crosses. Not every run
/// does: see the measure below.
#[test]
fn the_dress_dragged_about_comes_back_to_rest() {
    let Some(gpu) = gpu() else { return };
    let found = drag_about(&gpu, &dress(), 2026).run;
    assert!(found.rest.is_some(), "no rest in {SETTLE_STEPS} steps");
    assert_eq!(found.crossed, 0, "pairs cross at rest");
}

/// Runs of [`the_dress_dragged_about_many_times`], from seed 1.
const MANY_RUNS: u64 = 64;

/// Of [`MANY_RUNS`], how many may end with pairs that cross. The contact does not hold every
/// drag: it is measured, not chosen, at 13 runs of 1,280 in Tela and 6 of 1,280 in Seta, with
/// the breasts sharp or blunt alike ([`how_often_the_drags_leave_a_knot`]; the notes, "I nodi
/// dopo i trascinamenti"). At 1 in 100 more than 3 of 64 come 4 times in 1,000; at 1 in 10,
/// 9 times in 10. Which seeds they are changes with the last bit of any number.
const MANY_KNOTTED: usize = 3;

/// No pair crosses nearer than this to the points of the breasts and to the armpits, where the
/// skin of D203 acts, mm: the nearest of the 19 knots measured was 236 mm away.
const KNOT_AWAY_MM: f32 = 200.0;

/// Many more runs, each with other rays and other targets. Every one that ends with no pair
/// that crosses comes to rest, few end with one ([`MANY_KNOTTED`]), and none of those pairs is
/// at the breast or the armpit ([`KNOT_AWAY_MM`]).
#[test]
#[ignore = "sixty-four runs of the drags of the dress, about five seconds each in release"]
fn the_dress_dragged_about_many_times() {
    let Some(gpu) = gpu() else { return };
    let dress = dress();
    let (mut runs, mut knotted) = (0, Vec::new());
    for seed in (1..=MANY_RUNS).filter(|seed| only(&format!("seed {seed}."))) {
        let found = drag_about(&gpu, &dress, seed);
        runs += 1;
        if found.run.crossed == 0 {
            assert!(
                found.run.rest.is_some(),
                "seed {seed}: no pair crosses and no rest in {SETTLE_STEPS} steps"
            );
            continue;
        }
        for &[t, u] in &found.knots {
            let (_, mark, away) = nearest_mark(&dress, &found.after, t);
            assert!(
                away > KNOT_AWAY_MM,
                "seed {seed}: {t} crosses {u} at {away:.0} mm from the {mark}"
            );
        }
        knotted.push((seed, found.run.crossed));
    }
    eprintln!("{runs} runs, those with pairs that cross and how many: {knotted:?}");
    assert!(
        knotted.len() <= MANY_KNOTTED,
        "{} runs of {runs} end with pairs that cross: {knotted:?}",
        knotted.len()
    );
}

/// The skin of the dress with the points of the breasts as sharp as the body has them, before
/// D203.
fn sharp_skin() -> SdfGrid {
    let engine = sim_garment::garment(ABITO, 44);
    let body = &engine.scene().body;
    SdfGrid::build(body.skin_positions(), body.topology().triangles())
}

/// A number of the environment, `or` if it is not set.
fn asked(name: &str, or: u64) -> u64 {
    std::env::var(name).map_or(or, |v| v.parse().expect("a number"))
}

/// The seeds of `MOU_SEEDS`, `5,17`; 5 if it is not set.
fn asked_seeds() -> Vec<u64> {
    let seeds = std::env::var("MOU_SEEDS").unwrap_or_else(|_| "5".to_owned());
    seeds
        .split(',')
        .map(|s| s.parse().expect("a seed"))
        .collect()
}

/// The contacts that no list has in a run, of vertices on triangles and of pairs of edges.
#[derive(Clone, Copy, Debug, Default)]
struct NoRowSums {
    /// Contacts the oracle finds, after every step.
    all: [u64; 2],
    /// Those of them that no row of the GPU holds.
    left: [u64; 2],
    /// Those of them whose row is full: more looks do not mend those.
    full: [u64; 2],
    /// Steps with one that no row holds.
    steps: [u64; 2],
    /// Steps with one of either kind.
    steps_any: u64,
}

impl NoRowSums {
    fn add(&mut self, other: &Self) {
        for k in 0..2 {
            self.all[k] += other.all[k];
            self.left[k] += other.left[k];
            self.full[k] += other.full[k];
            self.steps[k] += other.steps[k];
        }
        self.steps_any += other.steps_any;
    }
}

impl std::fmt::Display for NoRowSums {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{} contacts in no row of {} ({} with the row full) in {} steps",
            self.left[0] + self.left[1],
            self.all[0] + self.all[1],
            self.full[0] + self.full[1],
            self.steps_any
        )
    }
}

/// Who counts the contacts that no list has after every step of a run of [`drags_seen`], when
/// the lists are as old as they get: the vertices and triangles and the pairs of edges nearer
/// than the thickness that the oracle finds and the rows of the GPU do not hold.
struct NoRow<'a> {
    dress: &'a Dress,
    uniforms: TouchUniforms,
    near: Near,
    state: mou_sim::cpu::State,
    sums: NoRowSums,
}

impl<'a> NoRow<'a> {
    fn new(dress: &'a Dress) -> Self {
        let garment = &dress.garment;
        let cloth = garment.cloth();
        let mut uniforms = TouchUniforms::new(&dress.fabric, &cloth);
        uniforms.reach = uniforms.thickness;
        let mut near = Near::new(garment.vertex_count());
        near.watch_edges(&cloth, &dress.weld, EDGE_RINGS);
        Self {
            dress,
            uniforms,
            near,
            state: garment.state(),
            sums: NoRowSums::default(),
        }
    }

    /// The positions and the lists of the GPU after a step.
    fn ended(&mut self, positions: &[[f32; 4]], lists: &(Vec<u32>, Vec<u32>)) {
        let garment = &self.dress.garment;
        for (p, q) in self.state.pos.iter_mut().zip(positions) {
            *p = glam::Vec4::from_array(*q);
        }
        refresh_tuned(
            &mut self.near,
            &self.state,
            &garment.cloth(),
            garment.touch_skip(),
            &self.uniforms,
            &TouchTuning::GPU,
        );
        let sums = &mut self.sums;
        let mut count = |k: usize, want: &[u32], has: &[u32]| {
            let thing = |e: u32| mou_sim::touch::edge_of(e);
            let mut left = 0;
            for &e in want.iter().filter(|&&e| e != TOUCH_NONE) {
                sums.all[k] += 1;
                if !has.iter().any(|&h| h != TOUCH_NONE && thing(h) == thing(e)) {
                    left += 1;
                    sums.full[k] += u64::from(has[TOUCH_SLOTS - 1] != TOUCH_NONE);
                }
            }
            sums.left[k] += left;
            left
        };
        let mut left = [0_u64; 2];
        for (want, has) in self
            .near
            .rows()
            .chunks(TOUCH_SLOTS)
            .zip(lists.0.chunks(TOUCH_SLOTS))
        {
            left[0] += count(0, want, has);
        }
        for (e, has) in lists.1.chunks(TOUCH_SLOTS).enumerate() {
            left[1] += count(1, self.near.edge_row(e), has);
        }
        for (steps, left) in sums.steps.iter_mut().zip(left) {
            *steps += u64::from(left > 0);
        }
        sums.steps_any += u64::from(left[0] + left[1] > 0);
    }
}

/// How far the nearest triangle of a pair that crosses at `positions` is from the nearest of
/// the vertices `held`, mm, from its middle: under the hand or away from it. The cloth is
/// taken within `GRAB_RADIUS_MM` (30) of the point.
fn nearest_held(
    dress: &Dress,
    positions: &[[f32; 4]],
    held: &[GrabVertex],
    work: &mut CrossWork,
) -> f32 {
    let garment = &dress.garment;
    let at = |v: u32| glam::Vec3::from_slice(&positions[v as usize][..3]);
    let middle = |t: u32| {
        let corners = &garment.indices.as_chunks::<3>().0[t as usize];
        corners.iter().map(|&v| at(v)).sum::<glam::Vec3>() / 3.0
    };
    let mut nearest = f32::INFINITY;
    crossings_each(positions, &garment.indices, &dress.weld, work, |t, u| {
        for m in [middle(t), middle(u)] {
            for vertex in held {
                nearest = nearest.min(m.distance(at(vertex.index)));
            }
        }
    });
    nearest
}

/// A place the hand is asked to take the cloth to in a run of [`drags`].
#[derive(Clone, Copy, Debug)]
struct Leg {
    /// The step of the drags at which it is asked, from 1.
    step: u32,
    /// Where the cloth was taken, from the hem (0) to the top of the dress (1).
    height: f32,
    /// How far from there, mm: out of the body, up, and along the cloth.
    out: f32,
    up: f32,
    along: f32,
}

/// The stretches of a trace with pairs that cross: the first and the last count of each
/// (`h` where the cloth is held) and the most pairs in it.
fn spans(trace: &[(u32, bool, u32)]) -> String {
    let mut out = String::new();
    // The first and the last count of the stretch that is open, and the most pairs in it.
    let mut open: Option<[(u32, bool, u32); 2]> = None;
    let mark = |held| if held { "h" } else { "" };
    for &(step, held, pairs) in trace.iter().chain(&[(u32::MAX, false, 0)]) {
        match (&mut open, pairs) {
            (None, 0) => {}
            (None, _) => open = Some([(step, held, pairs); 2]),
            (Some([_, last]), 1..) => *last = (step, held, last.2.max(pairs)),
            (Some([first, last]), 0) => {
                let _ = write!(
                    out,
                    "{}{}-{}{}:{} ",
                    first.0,
                    mark(first.1),
                    last.0,
                    mark(last.1),
                    last.2
                );
                open = None;
            }
        }
    }
    out
}

/// The leg of `legs` that was being followed at `step`.
fn leg_at(legs: &[Leg], step: u32) -> String {
    legs.iter()
        .rfind(|leg| leg.step <= step)
        .map_or_else(String::new, |leg| {
            format!(
                "asked at {}, taken at {:.2} of the height, {:.0} out {:.0} up {:.0} along",
                leg.step, leg.height, leg.out, leg.up, leg.along
            )
        })
}

/// A run of [`drags`] for a measure. With `MOU_JITTER` every coordinate is moved by up to so
/// many µm before the first drag: another run of the same drags, to tell what a change does
/// from what any change does. `no_row` counts the contacts that no list has.
fn drags_measured(
    gpu: &Gpu,
    dress: &Dress,
    seed: u64,
    no_row: Option<&mut NoRow<'_>>,
) -> (Drags, Vec<usize>) {
    let otherwise = std::env::var("MOU_JITTER").ok().map(|um| {
        let um: f32 = um.parse().expect("µm");
        (1..2, Otherwise::Jitter(um / 1000.0))
    });
    // The pairs that cross after every step, from the first drag.
    let mut steps = Vec::new();
    let found = match no_row {
        None => drags_seen(
            gpu,
            dress,
            seed,
            &mut Watch {
                steps: Some(&mut steps),
                otherwise,
                ..Watch::default()
            },
        ),
        Some(no_row) => drags_seen(
            gpu,
            dress,
            seed,
            &mut Watch {
                steps: Some(&mut steps),
                ended: Some(&mut |positions, lists| no_row.ended(positions, lists)),
                otherwise,
                ..Watch::default()
            },
        ),
    };
    (found, steps.iter().map(Vec::len).collect())
}

/// The fabric of `MOU_FABRIC`, Tela if it is not set.
fn asked_fabric() -> FabricPreset {
    match std::env::var("MOU_FABRIC").as_deref() {
        Err(_) | Ok("tela") => FabricPreset::Tela,
        Ok("jeans") => FabricPreset::Jeans,
        Ok("seta") => FabricPreset::Seta,
        Ok("jersey") => FabricPreset::Jersey,
        Ok("lana") => FabricPreset::Lana,
        Ok(other) => panic!("no fabric {other}"),
    }
}

/// How often the drags leave a knot: the runs of [`drags`] from seed `MOU_FROM` (1) on,
/// `MOU_RUNS` (64) of them, in Tela or in the fabric of `MOU_FABRIC`, with the points of the
/// breasts blunt and sharp and the skin pushing out of both walls of a crease and of one at a
/// time (D203); `MOU_VARIANT` keeps the variants whose name holds it. Prints one line a run,
/// one more for a run with pairs that cross at some count (`SPAN`: when, and where the mouse
/// was going) and one for a run that ends with some (`KNOT`: when they came, where they are);
/// then one a variant. `MOU_SEEDS` names the seeds, `MOU_SERIES` the drags
/// ([`asked_series`]).
#[test]
#[ignore = "a measure that prints: hundreds of drags, about five seconds each in release"]
fn how_often_the_drags_leave_a_knot() {
    let Some(gpu) = gpu() else { return };
    let preset = asked_fabric();
    let wanted = std::env::var("MOU_VARIANT").unwrap_or_default();
    let (from, runs) = (asked("MOU_FROM", 1), asked("MOU_RUNS", 64));
    let mut dress = dress();
    dress.fabric = preset.fabric();
    let blunt = dress.skin.clone();
    let sharp = sharp_skin();
    for (name, skin, grown) in [
        ("sharp, one wall", &sharp, ONE_WALL),
        ("sharp, both walls", &sharp, 1.0),
        ("blunt, one wall", &blunt, ONE_WALL),
        ("blunt, both walls", &blunt, 1.0),
    ] {
        if !name.contains(&wanted) {
            continue;
        }
        dress.skin = skin.clone();
        dress.grown = grown;
        let (mut knotted, mut pairs, mut restless, mut at_release) = (0, 0, 0, 0);
        // Runs in which some pair crossed at some count, also if it came undone; and at some
        // step.
        let mut ever = 0;
        let mut ever_step = 0;
        let seeds = if std::env::var("MOU_SEEDS").is_ok() {
            asked_seeds()
        } else {
            (from..from + runs).collect()
        };
        let runs = seeds.len();
        for seed in seeds {
            // With `MOU_MISSED` the contacts that no list has are counted too: an oracle on
            // the CPU after every step.
            let mut no_row = std::env::var("MOU_MISSED")
                .is_ok()
                .then(|| NoRow::new(&dress));
            let (found, by_step) = drags_measured(&gpu, &dress, seed, no_row.as_mut());
            // Counted after every step and not every ten: the steps with pairs that cross,
            // those of them with the cloth held, and the pairs summed over the steps.
            let series = asked_series();
            let is_held = |k: usize| {
                k < series.steps as usize && (k as u32 % (series.held + series.free)) < series.held
            };
            let crossed_steps = by_step.iter().filter(|&&pairs| pairs > 0).count();
            let crossed_held = (0..by_step.len())
                .filter(|&k| by_step[k] > 0 && is_held(k))
                .count();
            let pair_steps: usize = by_step.iter().sum();
            ever_step += u32::from(crossed_steps > 0);
            if let Some(no_row) = &no_row {
                println!("MISSED seed {seed} | {}", no_row.sums);
            }
            restless += u32::from(found.run.rest.is_none());
            at_release += u32::from(found.let_go > 0);
            let crossed_once = found.trace.iter().any(|&(_, _, pairs)| pairs > 0);
            ever += u32::from(crossed_once);
            println!(
                "RUN {preset:?} | {name} | {} | seed {seed} | {} pairs at the end, {} at the \
                 release, some at a count: {crossed_once}, rest {:?}, stretched {:.3}, carried \
                 {:.0} mm, fastest {:.0} mm/s, {} steps over {LISTS_HOLD_MM_S} mm/s; every step: \
                 {crossed_steps} steps with pairs ({crossed_held} held), {pair_steps} pairs \
                 over the steps",
                asked_series().name,
                found.run.crossed,
                found.let_go,
                found.run.rest,
                found.stretched,
                found.carried,
                found.fastest,
                found.fast_steps
            );
            if crossed_once {
                let first = found.trace.iter().find(|&&(_, _, pairs)| pairs > 0);
                println!(
                    "SPAN seed {seed} | {}| {}{}",
                    spans(&found.trace),
                    leg_at(&found.legs, first.map_or(0, |f| f.0)),
                    found.from_hand.map_or_else(String::new, |mm| format!(
                        "; held, the pairs {mm:.0} mm from the nearest vertex held"
                    ))
                );
            }
            if found.run.crossed == 0 {
                continue;
            }
            knotted += 1;
            pairs += found.run.crossed;
            println!(
                "KNOT {preset:?} | {name} | seed {seed} | {} pairs, {} at the release, rest \
                 {:?} | {} | {}",
                found.run.crossed,
                found.let_go,
                found.run.rest,
                born(&found.trace),
                places(&dress, &found)
            );
        }
        println!(
            "RATE {preset:?} | {name} | {} | knotted {knotted} of {runs}, {pairs} pairs; crossed \
             at some count {ever}, at some step {ever_step}, at the release {at_release}; never \
             at rest {restless}",
            asked_series().name
        );
    }
}

/// Substeps of a pair of features written before the one in which it goes through.
const TIED_BEFORE: usize = 14;

/// Substeps kept of a run as it is seen, and as many with no pair that crosses are asked
/// before one for it to be where a knot begins.
const TIED_KEPT: usize = 30;

/// Steps seen a substep at a time before the one with the knot.
const TIED_LOOK: u32 = 40;

/// Steps with no pair that crosses before a knot, for it to be a new one.
const TIED_CLEAN: usize = 10;

/// How a knot is tied: the seeds of `MOU_SEEDS` (`5,17`) in the fabric of `MOU_FABRIC` and the
/// variant of `MOU_VARIANT` ([`how_often_the_drags_leave_a_knot`]). The knots of the note are
/// those of a look at the lists every ten substeps, as in the fall; `MOU_LOOKS=2` is the look
/// every two substeps that was tried and taken back.
///
/// A first run finds the step from which some pair crosses until the end. Then the run is made
/// again with that step alone done otherwise ([`Otherwise`]): what the knot hangs on. With
/// `MOU_CLOSE=1` instead it is made again a substep at a time before that step ([`closely`]).
#[test]
#[ignore = "a measure that prints: two to six runs of the drags a seed"]
fn how_a_knot_is_tied() {
    let Some(gpu) = gpu() else { return };
    let mut dress = dress();
    dress.fabric = asked_fabric().fabric();
    match std::env::var("MOU_VARIANT").as_deref() {
        Err(_) | Ok("blunt, both walls") => {}
        Ok("blunt, one wall") => dress.grown = ONE_WALL,
        Ok("sharp, both walls") => dress.skin = sharp_skin(),
        Ok("sharp, one wall") => (dress.skin, dress.grown) = (sharp_skin(), ONE_WALL),
        Ok(other) => panic!("no variant {other}"),
    }
    let counts =
        |steps: &[Vec<[u32; 2]>]| -> Vec<usize> { steps.iter().take(8).map(Vec::len).collect() };
    for seed in asked_seeds() {
        let run = |otherwise| {
            let mut steps = Vec::new();
            let mut watch = Watch {
                steps: Some(&mut steps),
                otherwise,
                ..Watch::default()
            };
            let end = drags_seen(&gpu, &dress, seed, &mut watch).after;
            (steps, end)
        };
        let (steps, end) = run(None);
        // A knot may come undone for a step and be tied again: before it, ten clean steps.
        let Some(last_clean) = steps
            .windows(TIED_CLEAN)
            .rposition(|w| w.iter().all(Vec::is_empty))
            .map(|k| k + TIED_CLEAN - 1)
            .filter(|k| k + 1 < steps.len())
        else {
            println!("TIED seed {seed}: no knot, or one from the first step");
            continue;
        };
        // `steps[k]` is after step `k + 1`.
        let born = last_clean as u32 + 2;
        println!(
            "TIED seed {seed}: the knot comes in step {born}, then {:?} pairs",
            counts(&steps[last_clean + 1..])
        );
        if std::env::var("MOU_CLOSE").is_ok() {
            let same = closely(&gpu, &dress, seed, born) == end;
            println!("TIED seed {seed}: the two runs end the same to the bit: {same}");
            continue;
        }
        for otherwise in [
            Otherwise::Looks(5),
            Otherwise::Looks(3),
            Otherwise::Looks(1),
            Otherwise::Jitter(1e-3),
            Otherwise::Jitter(1e-2),
        ] {
            let (steps, _) = run(Some((born..born + 1, otherwise)));
            println!(
                "TIED seed {seed}: {otherwise:?} in step {born} alone: pairs after it {:?}, at the \
                 end {}",
                counts(&steps[last_clean + 1..]),
                steps.last().map_or(0, Vec::len)
            );
        }
    }
}

/// The run of `seed` a substep at a time from [`TIED_LOOK`] steps before `born`: for every pair
/// of triangles that begins to cross after [`TIED_KEPT`] clean substeps, what went through what
/// ([`tied`]). Where the run ends.
fn closely(gpu: &Gpu, dress: &Dress, seed: u64, born: u32) -> Vec<[f32; 4]> {
    let mut kept: Vec<Seen> = Vec::new();
    let mut work = CrossWork::new();
    let mut before: Vec<[u32; 2]> = Vec::new();
    let (mut clean, mut told, mut said) = (0, 0, BTreeSet::new());
    // What the hand could have read in every substep ([`felt`]), and whether it was told.
    let mut feelings: Vec<((u32, u32), [f32; 4])> = Vec::new();
    let mut shown = false;
    let mut see = |now: Seen| {
        let mut pairs = Vec::new();
        crossings_each(
            &now.positions,
            &dress.garment.indices,
            &dress.weld,
            &mut work,
            |t, u| pairs.push([t, u]),
        );
        pairs.sort_unstable();
        feelings.push((now.at, felt(dress, &now)));
        if kept.len() > TIED_KEPT {
            kept.remove(0);
        }
        kept.push(now);
        for &pair in pairs.iter().filter(|p| !before.contains(p)) {
            if clean >= TIED_KEPT && told < 12 {
                told += 1;
                tied(dress, &kept, pair, &mut said);
                if !std::mem::replace(&mut shown, true) {
                    felt_before(&feelings);
                }
            }
        }
        clean = if pairs.is_empty() { clean + 1 } else { 0 };
        before = pairs;
    };
    let mut watch = Watch {
        close: Some((born.saturating_sub(TIED_LOOK).max(1)..born + 1, &mut see)),
        ..Watch::default()
    };
    drags_seen(gpu, dress, seed, &mut watch).after
}

/// What a hand could read of how pressed the cloth is, mm of repair that stopped no approach
/// (the most of each): of the vertices it holds; of those and the ring round them on the
/// garment; of those and the corners of every triangle in the rows of the contact of the
/// vertices held, which is the cloth within reach of the hand whatever fold it is of, and
/// what the hand of the product gives by (`mou_sim::grab::felt`); and of the whole garment.
fn felt(dress: &Dress, now: &Seen) -> [f32; 4] {
    let garment = &dress.garment;
    let spare = |v: u32| now.spares[v as usize];
    let mut held = 0.0_f32;
    let mut ring = 0.0_f32;
    let mut rows = 0.0_f32;
    for &(v, weight) in &now.held {
        if weight <= 0.0 {
            continue;
        }
        held = held.max(spare(v));
        let i = v as usize;
        let around = garment.vert_tri_offsets[i] as usize..garment.vert_tri_offsets[i + 1] as usize;
        for &entry in &garment.vert_tri_entries[around] {
            let t = 3 * (entry / 3) as usize;
            for &corner in &garment.indices[t..t + 3] {
                ring = ring.max(spare(corner));
            }
        }
        if let Some(row) = now.near.get(i * TOUCH_SLOTS..(i + 1) * TOUCH_SLOTS) {
            for &e in row.iter().filter(|&&e| e != TOUCH_NONE) {
                let t = 3 * (e & !(1 << 31)) as usize;
                for &corner in &garment.indices[t..t + 3] {
                    rows = rows.max(spare(corner));
                }
            }
        }
    }
    let all = now.spares.iter().copied().fold(0.0, f32::max);
    [held, ring.max(held), rows.max(held), all]
}

/// [`felt`] over the substeps before a crossing: the most in every step, then substep by
/// substep for the last two steps.
fn felt_before(feelings: &[((u32, u32), [f32; 4])]) {
    let Some(&((last, _), _)) = feelings.last() else {
        return;
    };
    println!("      FELT held / held and ring / held and rows / the garment, the most in a step:");
    let mut line = String::new();
    for step in feelings[0].0.0..=last {
        let mut most = [0.0_f32; 4];
        for (_, f) in feelings.iter().filter(|(at, _)| at.0 == step) {
            for k in 0..4 {
                most[k] = most[k].max(f[k]);
            }
        }
        let _ = write!(
            line,
            "{step}: {:.2} {:.2} {:.2} {:.2} | ",
            most[0], most[1], most[2], most[3]
        );
    }
    println!("      {line}");
    let mut line = String::new();
    for (at, f) in feelings.iter().filter(|(at, _)| at.0 + 1 >= last) {
        let _ = write!(
            line,
            "{}.{}: {:.2} {:.2} {:.2} | ",
            at.0, at.1, f[0], f[1], f[2]
        );
    }
    println!("      FELT substeps: {line}");
}

/// How many contacts no list has while the dress is dragged about, with a look at the lists
/// every so many substeps: after every step of the runs of `MOU_SEEDS`, when the lists are as
/// old as they get, the vertices and triangles and the pairs of edges nearer than the
/// thickness that the oracle finds and the rows of the GPU do not hold. The rows that are full
/// are counted apart: more looks do not mend those.
#[test]
#[ignore = "a measure that prints: a run a seed and a rule"]
fn how_many_contacts_no_list_has() {
    let Some(gpu) = gpu() else { return };
    let mut dress = dress();
    dress.fabric = asked_fabric().fabric();
    let looks = std::env::var("MOU_RULES").unwrap_or_else(|_| "10,3,2,1".to_owned());
    for every in looks.split(',').map(|k| k.parse().expect("substeps")) {
        let mut sums = NoRowSums::default();
        for seed in asked_seeds() {
            let mut no_row = NoRow::new(&dress);
            drags_seen(
                &gpu,
                &dress,
                seed,
                &mut Watch {
                    ended: Some(&mut |positions, lists| no_row.ended(positions, lists)),
                    otherwise: Some((
                        1..asked_series().steps + SETTLE_STEPS + 1,
                        Otherwise::Looks(every),
                    )),
                    ..Watch::default()
                },
            );
            println!(
                "MISSED a look every {every:2}, seed {seed}: {}",
                no_row.sums
            );
            sums.add(&no_row.sums);
        }
        for (k, what) in ["vertices", "edges"].into_iter().enumerate() {
            println!(
                "MISSED a look every {every:2}, {what}: {} of {} contacts in no row ({} with the \
                 row full), in {} steps",
                sums.left[k], sums.all[k], sums.full[k], sums.steps[k]
            );
        }
    }
}

/// What looking at the lists more often costs while the cloth is held: over the drags of the
/// seeds of `MOU_SEEDS`, for a look every so many substeps and a move of so many mm that has
/// them made again, how many times they are made in a step (the mean and the most), were the
/// run the same. Work, not time.
#[test]
#[ignore = "a measure that prints: a run a seed, a substep at a time"]
fn how_often_the_lists_are_made() {
    let Some(gpu) = gpu() else { return };
    let mut dress = dress();
    dress.fabric = asked_fabric().fabric();
    let mut rules = Vec::new();
    for every in [10, 5, 3, 2, 1] {
        for moved in [4.0_f32, 3.0, 2.0] {
            rules.push((every, moved, Vec::<[f32; 4]>::new(), vec![0_u32]));
        }
    }
    let mut paces = Vec::new();
    for seed in asked_seeds() {
        let mut before: Vec<[f32; 4]> = Vec::new();
        let mut see = |now: Seen| {
            let far = |a: &[[f32; 4]], b: &[[f32; 4]]| {
                a.iter()
                    .zip(b)
                    .map(|(a, b)| {
                        glam::Vec3::from_slice(&a[..3])
                            .distance_squared(glam::Vec3::from_slice(&b[..3]))
                    })
                    .fold(0.0, f32::max)
                    .sqrt()
            };
            if !before.is_empty() {
                paces.push(far(&before, &now.positions));
            }
            for (every, moved, kept, made) in &mut rules {
                if now.at.1 == 0 {
                    made.push(0);
                }
                if kept.is_empty() {
                    kept.clone_from(&now.positions);
                } else if (now.at.1 + 1).is_multiple_of(*every)
                    && far(kept, &now.positions) > *moved
                {
                    kept.clone_from(&now.positions);
                    *made.last_mut().expect("a step") += 1;
                }
            }
            before = now.positions;
        };
        drags_seen(
            &gpu,
            &dress,
            seed,
            &mut Watch {
                light: true,
                close: Some((1..asked_series().steps + 1, &mut see)),
                ..Watch::default()
            },
        );
    }
    paces.sort_by(f32::total_cmp);
    let pace = |q: f64| paces[((paces.len() - 1) as f64 * q) as usize];
    println!(
        "MADE the fastest vertex goes, mm a substep: median {:.2}, 95% {:.2}, 99% {:.2}, most {:.2}",
        pace(0.5),
        pace(0.95),
        pace(0.99),
        pace(1.0)
    );
    for (every, moved, _, mut made) in rules {
        let steps = made.len() as f64;
        let mean = f64::from(made.iter().sum::<u32>()) / steps;
        made.sort_unstable();
        println!(
            "MADE a look every {every:2}, moved {moved}: {} looks and {mean:.2} times a step, 95% \
             {}, at most {}",
            DRAPE_SUBSTEPS / every,
            made[(steps * 0.95) as usize],
            made[made.len() - 1]
        );
    }
}

/// How fast the cloth goes while it is dragged about, and who makes it go: over the runs of
/// `MOU_SEEDS`, a substep at a time, how far the fastest vertex goes in a substep, how far the
/// fastest of those the hand holds, and how far from the hand the fastest one is. One line a
/// step in which a vertex goes more than `MOU_PACE` hundredths of a mm (100) in a substep.
#[test]
#[ignore = "a measure that prints: a run a seed, a substep at a time"]
fn how_fast_the_cloth_goes() {
    let Some(gpu) = gpu() else { return };
    let mut dress = dress();
    dress.fabric = asked_fabric().fabric();
    let told = asked("MOU_PACE", 100) as f32 / 100.0;
    for seed in asked_seeds() {
        let mut before: Vec<[f32; 4]> = Vec::new();
        // Of every substep: the pace of the fastest vertex, of the fastest one held, how far
        // the fastest is from the nearest one held (mm; -1 with the cloth free), held or not.
        let mut paces: Vec<[f32; 4]> = Vec::new();
        let mut steps: Vec<(u32, [f32; 4])> = Vec::new();
        let mut see = |now: Seen| {
            let at = |s: &[[f32; 4]], v: usize| glam::Vec3::from_slice(&s[v][..3]);
            if before.len() == now.positions.len() {
                let pace = |v: usize| at(&now.positions, v).distance(at(&before, v));
                let (fastest, most) = (0..before.len())
                    .map(|v| (v, pace(v)))
                    .max_by(|a, b| a.1.total_cmp(&b.1))
                    .expect("vertices");
                let held = now
                    .held
                    .iter()
                    .map(|&(v, _)| pace(v as usize))
                    .fold(0.0, f32::max);
                let away = now
                    .held
                    .iter()
                    .map(|&(v, _)| {
                        at(&now.positions, v as usize).distance(at(&now.positions, fastest))
                    })
                    .fold(f32::INFINITY, f32::min);
                let away = if now.held.is_empty() { -1.0 } else { away };
                let row = [most, held, away, f32::from(u8::from(!now.held.is_empty()))];
                paces.push(row);
                match steps.last_mut() {
                    Some((step, worst)) if *step == now.at.0 => {
                        if most > worst[0] {
                            *worst = row;
                        }
                        worst[1] = worst[1].max(held);
                    }
                    _ => steps.push((now.at.0, row)),
                }
            }
            before = now.positions;
        };
        drags_seen(
            &gpu,
            &dress,
            seed,
            &mut Watch {
                light: true,
                close: Some((1..asked_series().steps + 61, &mut see)),
                ..Watch::default()
            },
        );
        for &(step, [most, held, away, on]) in steps.iter().filter(|(_, row)| row[0] > told) {
            println!(
                "FAST seed {seed} step {step:3} {}: the fastest {most:.2} mm a substep, {away:.0} mm \
                 from the hand; the fastest held {held:.2}",
                if on > 0.0 { "held" } else { "free" }
            );
        }
        for (name, on) in [("held", true), ("free", false)] {
            let of = |r: &&[f32; 4]| (r[3] > 0.5) == on;
            let mut all: Vec<f32> = paces.iter().filter(of).map(|r| r[0]).collect();
            let mut hand: Vec<f32> = paces.iter().filter(of).map(|r| r[1]).collect();
            all.sort_by(f32::total_cmp);
            hand.sort_by(f32::total_cmp);
            let q = |v: &[f32], q: f64| {
                v.get(((v.len().max(1) - 1) as f64 * q) as usize)
                    .copied()
                    .unwrap_or(0.0)
            };
            let over = |limit: f32| all.iter().filter(|&&x| x > limit).count();
            let near = paces
                .iter()
                .filter(|r| of(r) && r[0] > 1.0 && r[2] >= 0.0 && r[2] < 60.0)
                .count();
            println!(
                "PACE seed {seed} {name}: {} substeps; the fastest vertex median {:.2}, 95% {:.2}, 99% \
                 {:.2}, most {:.2}; over 0.5: {}, over 1: {} ({near} of them within 60 mm of the hand), \
                 over 1.5: {}; the fastest held: median {:.2}, 95% {:.2}, 99% {:.2}, most {:.2}",
                all.len(),
                q(&all, 0.5),
                q(&all, 0.95),
                q(&all, 0.99),
                q(&all, 1.0),
                over(0.5),
                over(1.0),
                over(1.5),
                q(&hand, 0.5),
                q(&hand, 0.95),
                q(&hand, 0.99),
                q(&hand, 1.0),
            );
        }
    }
}

/// Where the hand crosses the cloth: the runs of `MOU_SEEDS` of the series asked for, and for
/// each of the first `MOU_EVENTS` (2) steps in which pairs begin to cross while the cloth is
/// held, after [`TIED_CLEAN`] clean steps, the run again a substep at a time up to there
/// ([`closely`]): what went through what, whether the lists had it and on which side, what
/// the hand was doing to those vertices and what it felt (`grab::felt`).
#[test]
#[ignore = "a measure that prints: a run a seed and one more for every crossing looked at"]
fn how_the_hand_crosses_the_cloth() {
    let Some(gpu) = gpu() else { return };
    let mut dress = dress();
    dress.fabric = asked_fabric().fabric();
    let series = asked_series();
    let events = asked("MOU_EVENTS", 2) as usize;
    for seed in asked_seeds() {
        let mut steps = Vec::new();
        drags_seen(
            &gpu,
            &dress,
            seed,
            &mut Watch {
                steps: Some(&mut steps),
                ..Watch::default()
            },
        );
        // `steps[k]` is after step `k + 1` of the drags.
        let held = |k: usize| {
            k < series.steps as usize && (k as u32 % (series.held + series.free)) < series.held
        };
        let born: Vec<u32> = (TIED_CLEAN..steps.len())
            .filter(|&k| !steps[k].is_empty() && steps[k - TIED_CLEAN..k].iter().all(Vec::is_empty))
            .filter(|&k| held(k))
            .map(|k| k as u32 + 1)
            .collect();
        println!(
            "HAND seed {seed}: pairs begin to cross with the cloth held in steps {born:?}; at the \
             end {}",
            steps.last().map_or(0, Vec::len)
        );
        for &born in born.iter().take(events) {
            let k = born as usize - 1;
            println!(
                "HAND seed {seed} step {born}: then {:?} pairs",
                steps[k..].iter().take(12).map(Vec::len).collect::<Vec<_>>()
            );
            closely(&gpu, &dress, seed, born);
        }
    }
}

/// Which pair of features of the triangles `pair` went through each other in the last
/// substep of `seen`, and what the contact knew of it before ([`how_a_knot_is_tied`]).
#[allow(clippy::many_single_char_names)] // the corners of two triangles
fn tied(dress: &Dress, seen: &[Seen], pair: [u32; 2], said: &mut BTreeSet<[u32; 4]>) {
    let [.., before, now] = seen else { return };
    let tris = dress.garment.indices.as_chunks::<3>().0;
    let at =
        |seen: &Seen, v: u32| glam::Vec3::from_slice(&seen.positions[v as usize][..3]).as_dvec3();
    let volume = |k: f64, [a, b, c, d]: [u32; 4]| {
        let p = |v| at(before, v).lerp(at(now, v), k);
        (p(b) - p(a)).cross(p(c) - p(a)).dot(p(d) - p(a))
    };
    println!(
        "  step {} substep {}: {}x{} begin to cross",
        now.at.0, now.at.1, pair[0], pair[1]
    );
    let mut found = 0;
    let root = |four: [u32; 4]| {
        let (mut low, mut high) = (0.0, 1.0);
        let start = volume(low, four);
        if (start < 0.0) == (volume(high, four) < 0.0) {
            return None;
        }
        for _ in 0..40 {
            let middle = f64::midpoint(low, high);
            if (volume(middle, four) < 0.0) == (start < 0.0) {
                low = middle;
            } else {
                high = middle;
            }
        }
        Some(f64::midpoint(low, high))
    };
    for [t, u] in [pair, [pair[1], pair[0]]] {
        for v in tris[t as usize] {
            let [a, b, c] = tris[u as usize];
            let Some(k) = root([a, b, c, v]) else {
                continue;
            };
            let p = |v| at(before, v).lerp(at(now, v), k).as_vec3();
            let Some(foot) = mou_sim::touch::foot(p(b) - p(a), p(c) - p(a), p(v) - p(a)) else {
                continue;
            };
            if foot.away.length() < 1e-3 {
                found += 1;
                if !said.insert([u32::MAX, v, u, 0]) {
                    continue;
                }
                println!(
                    "    vertex {v} through triangle {u} {:?}, at {:.2?}",
                    [a, b, c],
                    foot.bary
                );
                known_of_vertex(dress, seen, v, u);
            }
        }
    }
    let sides = |t: u32| {
        let [a, b, c] = tris[t as usize];
        [[a, b], [b, c], [c, a]].map(|[a, b]| [a.min(b), a.max(b)])
    };
    for e in sides(pair[0]) {
        for f in sides(pair[1]) {
            let Some(k) = root([e[0], e[1], f[0], f[1]]) else {
                continue;
            };
            let p = |v| at(before, v).lerp(at(now, v), k).as_vec3();
            let (s, t, away) = mou_sim::touch::closest_on_edges(
                p(e[1]) - p(e[0]),
                p(f[1]) - p(f[0]),
                p(e[0]) - p(f[0]),
            );
            if away.length() < 1e-3 {
                found += 1;
                if !said.insert([e[0], e[1], f[0], f[1]]) {
                    continue;
                }
                println!("    edge {e:?} through edge {f:?} at {s:.2}, {t:.2}");
                known_of_edges(dress, seen, e, f);
            }
        }
    }
    if found == 0 {
        println!("    nothing found that went through");
    }
}

/// The vertices of a pair: where each is, its piece, how far it went in the last substep and
/// how much of that along the pull of the hand, how far it is from the skin, the load, the
/// repair the hand reads, the hand on it.
fn hands(dress: &Dress, seen: &[Seen], vertices: &[u32]) {
    let [.., before, now] = seen else { return };
    let piece = |v: u32| dress.garment.vertex_base.partition_point(|&b| b <= v) - 1;
    let pull = now.pull.normalize_or_zero();
    let mut out = String::new();
    for &v in vertices {
        let p = |s: &Seen| glam::Vec3::from_slice(&s.positions[v as usize][..3]);
        let held = now.held.iter().find(|h| h.0 == v).map_or(0.0, |h| h.1);
        let _ = write!(
            out,
            "\n        v{v} piece {} {:.0?} moved {:.3} mm ({:+.3} along the pull), skin {:.2} mm, load \
             {:.1}, spare {:.3}, held {held:.2};",
            piece(v),
            p(now).to_array(),
            p(now).distance(p(before)),
            (p(now) - p(before)).dot(pull),
            dress.skin.sample_slope(p(now)).0,
            now.loads[v as usize],
            now.spares[v as usize],
        );
    }
    // The hand as a whole: how many vertices it holds, what it feels, how far the point is
    // asked to go.
    println!(
        "      the hand holds {} vertices and feels {:.2} mm; pull {:.0} mm{out}",
        now.held.len(),
        felt(dress, now)[2],
        now.pull.length()
    );
}

/// One line of a feature pair that went through: what kind, whether the contact could see
/// it, of its four vertices the weight of the hand, the pace in the last substep, mm, the
/// load and the repair, and what the hand felt ([`felt`]).
fn summed(
    dress: &Dress,
    seen: &[Seen],
    kind: &str,
    [excluded, listed]: [bool; 2],
    vertices: [u32; 4],
) {
    let [.., before, now] = seen else { return };
    let p = |s: &Seen, v: u32| glam::Vec3::from_slice(&s.positions[v as usize][..3]);
    let held = vertices.map(|v| now.held.iter().find(|h| h.0 == v).map_or(0.0, |h| h.1));
    let pace = vertices.map(|v| p(now, v).distance(p(before, v)));
    let [of_held, _, of_reach, _] = felt(dress, now);
    println!(
        "SUM {:?} {kind} excluded {excluded} listed {listed} | held {held:.2?} | pace {pace:.2?} | \
         load {:.0?} | spare {:.2?} | the hand holds {} and feels {of_reach:.2} ({of_held:.2} \
         of what it holds), pull {:.0}",
        now.at,
        vertices.map(|v| now.loads[v as usize]),
        vertices.map(|v| now.spares[v as usize]),
        now.held.len(),
        now.pull.length(),
    );
}

#[allow(clippy::many_single_char_names)] // the names of the module of the contact
fn known_of_vertex(dress: &Dress, seen: &[Seen], v: u32, t: u32) {
    let garment = &dress.garment;
    let [a, b, c] = garment.indices.as_chunks::<3>().0[t as usize];
    hands(dress, seen, &[v, a, b, c]);
    let row = garment.touch_skip_offsets[v as usize] as usize
        ..garment.touch_skip_offsets[v as usize + 1] as usize;
    let excluded = garment.touch_skip_entries[row].contains(&t);
    if excluded {
        println!("      EXCLUDED: the triangle is within a ring of the vertex");
    }
    let listed = seen.last().is_some_and(|now| {
        now.near[v as usize * TOUCH_SLOTS..][..TOUCH_SLOTS]
            .iter()
            .any(|&e| e != TOUCH_NONE && e & !(1 << 31) == t)
    });
    summed(
        dress,
        seen,
        "vertex-triangle",
        [excluded, listed],
        [v, a, b, c],
    );
    for now in &seen[seen.len().saturating_sub(TIED_BEFORE)..] {
        let p = |v: u32| glam::Vec3::from_slice(&now.positions[v as usize][..3]);
        let row = &now.near[v as usize * TOUCH_SLOTS..][..TOUCH_SLOTS];
        let filled = row.iter().filter(|&&e| e != TOUCH_NONE).count();
        let slot = row
            .iter()
            .position(|&e| e != TOUCH_NONE && e & !(1 << 31) == t);
        let foot = mou_sim::touch::foot(p(b) - p(a), p(c) - p(a), p(v) - p(a));
        println!(
            "      {:?} age {:2}: height {:+.3}, away {:.3}, over {:5}, slot {slot:?} of {filled}, remembered {}, loads {:.0?}, spares {:.2?}",
            now.at,
            now.age,
            foot.map_or(f32::NAN, |f| f.height),
            foot.map_or(f32::NAN, |f| f.away.length()),
            foot.is_some_and(|f| f.over),
            slot.map_or("-", |k| if row[k] >> 31 == 1 { "behind" } else { "front" }),
            [v, a, b, c].map(|v| now.loads[v as usize]),
            [v, a, b, c].map(|v| now.spares[v as usize]),
        );
    }
}

#[allow(clippy::many_single_char_names)] // the names of the module of the contact
fn known_of_edges(dress: &Dress, seen: &[Seen], e: [u32; 2], f: [u32; 2]) {
    let garment = &dress.garment;
    let index = |e: [u32; 2]| {
        garment
            .edge_ends
            .binary_search_by_key(&e, |ends| [ends[0], ends[1]])
            .expect("an edge") as u32
    };
    let (i, j) = (index(e), index(f));
    let (e, f, i, j) = if i < j { (e, f, i, j) } else { (f, e, j, i) };
    hands(dress, seen, &[e[0], e[1], f[0], f[1]]);
    let class = |v: u32| dress.weld[v as usize];
    let excluded = e.iter().any(|&a| f.iter().any(|&b| class(a) == class(b)));
    if excluded {
        println!("      EXCLUDED: the two edges share a point of the sewn garment");
    }
    let listed = seen.last().is_some_and(|now| {
        now.edge_near[i as usize * TOUCH_SLOTS..][..TOUCH_SLOTS]
            .iter()
            .any(|&x| x != TOUCH_NONE && mou_sim::touch::edge_of(x) == j)
    });
    summed(
        dress,
        seen,
        "edge-edge",
        [excluded, listed],
        [e[0], e[1], f[0], f[1]],
    );
    for now in &seen[seen.len().saturating_sub(TIED_BEFORE)..] {
        let p = |v: u32| glam::Vec3::from_slice(&now.positions[v as usize][..3]);
        let (u, v, r) = (p(e[1]) - p(e[0]), p(f[1]) - p(f[0]), p(e[0]) - p(f[0]));
        let normal = u.cross(v).normalize_or_zero();
        let (s, t, away) = mou_sim::touch::closest_on_edges(u, v, r);
        let row = &now.edge_near[i as usize * TOUCH_SLOTS..][..TOUCH_SLOTS];
        let filled = row.iter().filter(|&&x| x != TOUCH_NONE).count();
        let slot = row
            .iter()
            .position(|&x| x != TOUCH_NONE && mou_sim::touch::edge_of(x) == j);
        // How far the last of a row is: what a full row leaves out is farther than that.
        let last = filled.checked_sub(1).map_or(f32::NAN, |k| {
            let g = garment.edge_ends[mou_sim::touch::edge_of(row[k]) as usize];
            mou_sim::touch::closest_on_edges(u, p(g[1]) - p(g[0]), p(e[0]) - p(g[0]))
                .2
                .length()
        });
        println!(
            "      {:?} age {:2}: height {:+.3}, away {:.3} at {s:.2} {t:.2}, sine {:.2}, across {:5}, slot {slot:?} of {filled} (the last {last:.2} mm away), remembered {}, loads {:.0?}, spares {:.2?}",
            now.at,
            now.age,
            r.dot(normal),
            away.length(),
            u.normalize().cross(v.normalize()).length(),
            mou_sim::touch::across(u, v, r).over,
            slot.map_or("-", |k| if row[k] >> 31 == 1 { "behind" } else { "front" }),
            [e[0], e[1], f[0], f[1]].map(|v| now.loads[v as usize]),
            [e[0], e[1], f[0], f[1]].map(|v| now.spares[v as usize]),
        );
    }
}

/// When the pairs of the end came: the last count of zero before them, and the counts since.
fn born(trace: &[(u32, bool, u32)]) -> String {
    let clean = trace.iter().rposition(|&(_, _, pairs)| pairs == 0);
    let since = &trace[clean.map_or(0, |i| i + 1)..];
    let mut out = String::new();
    for &(step, held, pairs) in since.iter().take(12) {
        let _ = write!(out, "{step}{}:{pairs} ", if held { "h" } else { "" });
    }
    out
}

/// The middle of triangle `t` at `positions`, the nearest of the marks of the body and how far
/// it is, mm.
fn nearest_mark(dress: &Dress, positions: &[[f32; 4]], t: u32) -> (glam::Vec3, &'static str, f32) {
    let corners = &dress.garment.indices.as_chunks::<3>().0[t as usize];
    let middle = corners
        .iter()
        .map(|&v| glam::Vec3::from_slice(&positions[v as usize][..3]))
        .sum::<glam::Vec3>()
        / 3.0;
    let (mark, away) = dress
        .marks
        .iter()
        .map(|&(name, at)| (name, at.distance(middle)))
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .expect("marks");
    (middle, mark, away)
}

/// Where the pairs that cross are: the pieces of the two triangles, the middle of the first,
/// the nearest of the marks of the body and how far it is, mm.
fn places(dress: &Dress, found: &Drags) -> String {
    let garment = &dress.garment;
    let piece = |t: u32| garment.triangle_base.partition_point(|&b| b <= t) - 1;
    let mut out = String::new();
    for &[t, u] in found.knots.iter().take(6) {
        let (middle, mark, away) = nearest_mark(dress, &found.after, t);
        let _ = write!(
            out,
            "{t}x{u} pieces {}x{} at {middle:.0} {mark} {away:.0}; ",
            piece(t),
            piece(u)
        );
    }
    out
}

/// Steps the hem is held for: up, and held there.
const HEM_HELD: u32 = 120;
/// How the hem is pulled, mm: up, and out from the body.
const HEM_PULLS: [[f32; 2]; 2] = [[150.0, 0.0], [350.0, 60.0]];
/// Sides the hem is taken from, round the body.
const HEM_SIDES: u32 = 12;
const RUOTA: &str = include_str!("../../../tests/golden/gonna-ruota/project.json");

/// The garment of `json` on the body of `size` at rest, taken by the hem from the `sides`,
/// pulled up by each of [`HEM_PULLS`] and let go, from the same rest every time: the skirt
/// is folded on itself while it is held. How it was for every pull.
fn hem_pulled(gpu: &Gpu, (json, size): (&str, u32), sides: &[u32]) -> Vec<(u32, f32, Dragged)> {
    let dress = worn(json, size);
    let garment = &dress.garment;
    let n = garment.vertex_count() as u32;
    let buffers = Buffers::new(gpu, &dress);
    let run = Run::new(gpu, &buffers, n, false);
    let grab = Grab::new(&gpu.device);
    let held = grab.bind(
        &gpu.device,
        &buffers.positions,
        [&buffers.disp, &buffers.delta],
        &buffers.indices,
        Some(&buffers.near),
        n,
        garment.triangle_count() as u32,
    );
    let mut age = TOUCH_AGE_NEW;
    for frame in 1..=600 {
        run.step(gpu, &buffers, frame, (TOUCH_REFRESH_GPU, &mut age), None);
    }
    let rest_bytes = read(gpu, &buffers.positions);
    let (mut low, mut high) = (glam::Vec3::MAX, glam::Vec3::MIN);
    for p in vectors(&rest_bytes) {
        let p = glam::Vec3::from_slice(&p[..3]);
        (low, high) = (low.min(p), high.max(p));
    }
    let centre = 0.5 * (low + high);
    let mut work = CrossWork::new();
    let mut found = Vec::new();
    for &side in sides {
        let angle = side as f32 / HEM_SIDES as f32 * std::f32::consts::TAU;
        let out = glam::Vec3::new(angle.sin(), 0.0, angle.cos());
        for [lift, away] in HEM_PULLS {
            buffers.restart(gpu, garment);
            gpu.queue.write_buffer(&buffers.positions, 0, &rest_bytes);
            let mut age = TOUCH_AGE_NEW;
            let origin = glam::Vec3::new(centre.x, low.y + 25.0, centre.z) + 900.0 * out;
            let hit = pick_with(gpu, &grab, &held, [origin, -out]).expect("the hem");
            let mut list = Vec::new();
            select(garment, &hit, &mut GrabWork::default(), &mut list);
            grab::write_list(&gpu.queue, &held, &list);
            let anchor = origin - hit.t * out;
            let wanted = anchor + glam::Vec3::Y * lift + out * away;
            let mut target = anchor;
            for step in 0..HEM_HELD {
                target = follow(target, wanted, 1.0 / 60.0);
                let block = GrabBlock::new(anchor, target, list.len() as u32);
                grab::write_block(&gpu.queue, &held, &block);
                let grabbing = Grabbing {
                    grab: &grab,
                    bindings: &held,
                    seize: step == 0,
                };
                // Past the growth: the frame only says how much the cloth has grown.
                let ages = (looks_held(), &mut age);
                run.step_grabbing(gpu, &buffers, 1000 + step, ages, Some(grabbing), None);
            }
            let rest = rest_after(gpu, &buffers, &run, &mut age);
            let positions = vectors(&read(gpu, &buffers.positions));
            let crossed = crossings(&positions, &garment.indices, &dress.weld, &mut work).pairs;
            found.push((side, lift, Dragged { crossed, rest }));
        }
    }
    found
}

/// How far behind the hand the cloth is: the dress at rest taken by the hem from every side
/// and pulled where it can go, out and up, then to and fro. The lag is how far the heaviest
/// vertex held is from where the hand wants it, mm, after every step. A cure that slows the
/// cloth has to leave it as it is: measured 2026-12-29, median 1.1 mm out and up (95th
/// percentile 47) and 10.5 mm to and fro (44).
#[test]
#[ignore = "a measure that prints: twenty-four pulls of a second and a half"]
#[allow(clippy::too_many_lines)] // the fall, the pulls and the table
fn how_the_cloth_follows_the_hand() {
    /// Steps the hand moves for, and steps it then stays.
    const MOVES: u32 = 60;
    const STAYS: u32 = 30;
    let Some(gpu) = gpu() else { return };
    let dress = dress();
    let garment = &dress.garment;
    let n = garment.vertex_count() as u32;
    let buffers = Buffers::new(&gpu, &dress);
    let run = Run::new(&gpu, &buffers, n, false);
    let grab = Grab::new(&gpu.device);
    let held = grab.bind(
        &gpu.device,
        &buffers.positions,
        [&buffers.disp, &buffers.delta],
        &buffers.indices,
        Some(&buffers.near),
        n,
        garment.triangle_count() as u32,
    );
    let mut age = TOUCH_AGE_NEW;
    for frame in 1..=FALL_STEPS {
        run.step(&gpu, &buffers, frame, (TOUCH_REFRESH_GPU, &mut age), None);
    }
    let rest_bytes = read(&gpu, &buffers.positions);
    let rest = vectors(&rest_bytes);
    let at = |positions: &[[f32; 4]], v: u32| glam::Vec3::from_slice(&positions[v as usize][..3]);
    let (mut low, mut high) = (glam::Vec3::MAX, glam::Vec3::MIN);
    for v in 0..n {
        (low, high) = (low.min(at(&rest, v)), high.max(at(&rest, v)));
    }
    let centre = 0.5 * (low + high);
    for (motion, to_and_fro) in [("out and up", false), ("to and fro", true)] {
        let (mut moving, mut staying, mut carried) = (Vec::new(), Vec::new(), Vec::new());
        for side in 0..HEM_SIDES {
            let angle = side as f32 / HEM_SIDES as f32 * std::f32::consts::TAU;
            let out = glam::Vec3::new(angle.sin(), 0.0, angle.cos());
            let along = glam::Vec3::new(angle.cos(), 0.0, -angle.sin());
            buffers.restart(&gpu, garment);
            gpu.queue.write_buffer(&buffers.positions, 0, &rest_bytes);
            let mut age = TOUCH_AGE_NEW;
            let origin = glam::Vec3::new(centre.x, low.y + 25.0, centre.z) + 900.0 * out;
            let hit = pick_with(&gpu, &grab, &held, [origin, -out]).expect("the hem");
            let mut list = Vec::new();
            select(garment, &hit, &mut GrabWork::default(), &mut list);
            grab::write_list(&gpu.queue, &held, &list);
            let anchor = origin - hit.t * out;
            let heaviest = list
                .iter()
                .max_by(|a, b| a.weight.total_cmp(&b.weight))
                .expect("vertices held")
                .index;
            let offset = at(&rest, heaviest) - anchor;
            let mut target = anchor;
            for step in 0..MOVES + STAYS {
                let wanted = if !to_and_fro {
                    anchor + 250.0 * out + 100.0 * glam::Vec3::Y
                } else if step / 15 % 2 == 0 {
                    anchor + 150.0 * out + 150.0 * along
                } else {
                    anchor + 150.0 * out - 150.0 * along
                };
                if step < MOVES {
                    target = follow(target, wanted, 1.0 / 60.0);
                }
                let block = GrabBlock::new(anchor, target, list.len() as u32);
                grab::write_block(&gpu.queue, &held, &block);
                let grabbing = Grabbing {
                    grab: &grab,
                    bindings: &held,
                    seize: step == 0,
                };
                let ages = (looks_held(), &mut age);
                run.step_grabbing(&gpu, &buffers, 1000 + step, ages, Some(grabbing), None);
                let positions = vectors(&read(&gpu, &buffers.positions));
                let lag = (target + offset).distance(at(&positions, heaviest));
                if step < MOVES {
                    moving.push(lag);
                } else if step + 1 == MOVES + STAYS {
                    staying.push(lag);
                    carried.push(at(&positions, heaviest).distance(at(&rest, heaviest)));
                }
            }
        }
        moving.sort_by(f32::total_cmp);
        staying.sort_by(f32::total_cmp);
        carried.sort_by(f32::total_cmp);
        let q = |v: &[f32], q: f64| v[((v.len() - 1) as f64 * q) as usize];
        println!(
            "LAG {motion}: while the hand moves median {:.2} mm, 95% {:.2}, most {:.2}; \
                 half a second after it stops median {:.2}, most {:.2}; the vertex carried \
                 median {:.0} mm, least {:.0}",
            q(&moving, 0.5),
            q(&moving, 0.95),
            q(&moving, 1.0),
            q(&staying, 0.5),
            q(&staying, 1.0),
            q(&carried, 0.5),
            q(&carried, 0.0),
        );
    }
}

/// The triangle the ray meets first.
fn pick_with(
    gpu: &Gpu,
    grab: &Grab,
    held: &GrabBindings,
    [origin, direction]: [glam::Vec3; 2],
) -> Option<PickHit> {
    grab::write_ray(&gpu.queue, held, origin, direction);
    let mut encoder = gpu
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    {
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
        grab.encode_pick(&mut pass, held);
    }
    gpu.queue.submit([encoder.finish()]);
    grab::hit_of(&read(gpu, held.result()))
}

/// Steps from now to the rest of D81, if it comes in [`SETTLE_STEPS`].
fn rest_after(gpu: &Gpu, buffers: &Buffers, run: &Run, age: &mut u32) -> Option<u32> {
    let mut quiet = 0;
    for step in 1..=SETTLE_STEPS {
        run.step(gpu, buffers, 2000 + step, (looks_held(), age), None);
        let fastest = vectors(&read(gpu, &buffers.vel))
            .iter()
            .map(|v| glam::Vec3::from_slice(&v[..3]).length())
            .fold(0.0, f32::max);
        assert!(fastest.is_finite(), "not a number at step {step}");
        quiet = if fastest < REST_SPEED_MM_S {
            quiet + 1
        } else {
            0
        };
        if quiet == REST_FRAMES {
            return Some(step);
        }
    }
    None
}

fn rested_clean(name: &str, found: &[(u32, f32, Dragged)]) {
    let rested = found.iter().filter(|(.., run)| run.rest.is_some()).count();
    let clean = found.iter().filter(|(.., run)| run.crossed == 0).count();
    eprintln!(
        "{name} by the hem: {rested} of {} rest, {clean} with no pair that crosses; {found:?}",
        found.len()
    );
    assert_eq!(rested, found.len(), "{name}: a pull does not rest");
    assert_eq!(clean, found.len(), "{name}: pairs cross at rest");
}

/// The dress and the circle skirt taken by the hem where they once stayed knotted or never
/// rested, pulled up and let go: both rest with no pair that crosses. From side 0 a fold
/// under the side seam of the dress trembled for twenty seconds (D184).
#[test]
fn the_hem_pulled_up_comes_back_to_rest() {
    let Some(gpu) = gpu() else { return };
    rested_clean("abito 44", &hem_pulled(&gpu, (ABITO, 44), &[0, 3]));
    rested_clean("gonna-ruota 38", &hem_pulled(&gpu, (RUOTA, 38), &[6]));
}

/// The same from every side.
#[test]
#[ignore = "forty-eight pulls, three minutes in release"]
fn the_hem_pulled_up_from_every_side() {
    let Some(gpu) = gpu() else { return };
    let sides: Vec<u32> = (0..HEM_SIDES).collect();
    for (name, garment) in [("abito 44", (ABITO, 44)), ("gonna-ruota 38", (RUOTA, 38))] {
        if only(name) {
            rested_clean(name, &hem_pulled(&gpu, garment, &sides));
        }
    }
}

/// The garments of [`what_wakes_after_the_rest`]: those of [`GARMENTS`], or with
/// `W_FOLDERS=abito,gonna-ruota` those garments of `tests/golden` at the nine sizes.
fn wake_cases() -> Vec<(String, u32, String)> {
    let mut cases = Vec::new();
    if let Ok(folders) = std::env::var("W_FOLDERS") {
        for folder in folders.split(',') {
            let path = format!(
                "{}/../../tests/golden/{folder}/project.json",
                env!("CARGO_MANIFEST_DIR")
            );
            let json = std::fs::read_to_string(&path).expect("a golden garment");
            for size in [38, 40, 42, 44, 46, 48, 50, 52, 54] {
                cases.push((json.clone(), size, format!("{folder} {size}")));
            }
        }
    } else {
        cases.extend(GARMENTS.map(|(json, size, name)| (json.to_owned(), size, name.to_owned())));
    }
    cases
}

/// Step `frame` a substep at a time, saying after each what vertex `v` did: how far it
/// moved, its speed, how far the field of the skin is and along what, the age of the lists
/// of the contact; and the vertex of the garment that moved most, with how many the contact
/// pushed (`delta` is not zero).
fn watched_step(
    gpu: &Gpu,
    dress: &Dress,
    buffers: &Buffers,
    run: &Run,
    (frame, v): (u32, usize),
    age: &mut u32,
) {
    let at = |p: &[f32; 4]| glam::Vec3::from_slice(&p[..3]);
    for k in 0..DRAPE_SUBSTEPS {
        let was = vectors(&read(gpu, &buffers.positions));
        let speeds = vectors(&read(gpu, &buffers.vel));
        run.substep(gpu, buffers, frame, (TOUCH_REFRESH_GPU, &mut *age));
        let now = vectors(&read(gpu, &buffers.positions));
        let speed = at(&vectors(&read(gpu, &buffers.vel))[v]).length();
        let touched = vectors(&read(gpu, &buffers.delta))
            .iter()
            .filter(|d| at(d).length() > 1e-5)
            .count();
        let (most, which) = was
            .iter()
            .zip(&now)
            .map(|(a, b)| at(a).distance(at(b)))
            .zip(0_usize..)
            .fold((0.0_f32, 0), |a, b| if b.0 > a.0 { b } else { a });
        let moved = at(&now[v]) - at(&was[v]);
        let (skin, slope) = dress.skin.sample_slope(at(&now[v]));
        eprintln!(
            "  substep {k:2}: v{v} moved ({:+.5} {:+.5} {:+.5}) mm, {speed:.2} mm/s, skin \
             {skin:.4} mm along ({:.2} {:.2} {:.2}), lists of age {age}; the most v{which}, \
             {most:.5} mm; the contact pushed {touched} vertices",
            moved.x, moved.y, moved.z, slope.x, slope.y, slope.z
        );
        if moved.length() > 0.005 || std::env::var("W_REPLAY_ALL").is_ok() {
            replayed(dress, (&was, &speeds), frame, v);
        }
    }
}

/// The substep of `frame` from the positions and speeds `from` again on the CPU, without
/// the contact of cloth, saying what each pass moves vertex `v` by: which pass gives a
/// start that the GPU shows.
fn replayed(dress: &Dress, from: (&[[f32; 4]], &[[f32; 4]]), frame: u32, v: usize) {
    let garment = &dress.garment;
    let cloth = garment.cloth();
    let mut state = garment.state();
    for (p, q) in state.pos.iter_mut().zip(from.0) {
        *p = glam::Vec4::from_array(*q);
    }
    for (p, q) in state.vel.iter_mut().zip(from.1) {
        *p = glam::Vec4::from_array(*q);
    }
    let grown = (frame as f32 / 60.0 / DRAPE_GROW_S).min(dress.grown);
    let settings = Settings {
        substeps: DRAPE_SUBSTEPS,
        growth: grown,
        ramp: grown,
        compression: COMPRESSION_SOFT,
        ..Settings::default()
    };
    let u = Uniforms::new(&dress.fabric, &settings);
    let mut last = state.pos[v].truncate();
    let mut said = String::new();
    let mut say = |what: &str, state: &mou_sim::cpu::State| {
        let p = state.pos[v].truncate();
        let d = p - last;
        last = p;
        let _ = write!(said, " {what} ({:+.5} {:+.5} {:+.5})", d.x, d.y, d.z);
    };
    mou_sim::cpu::predict(&mut state, &u);
    say("predict", &state);
    mou_sim::cpu::strain_colored(&mut state, &cloth, &u);
    say("strain", &state);
    mou_sim::cpu::bend(&mut state, &cloth, &u);
    say("bend", &state);
    mou_sim::cpu::links(&mut state, &cloth, &u);
    say("links", &state);
    mou_sim::cpu::bands(&mut state, &cloth, &u);
    say("bands", &state);
    // Where the tape leaves the vertex, in cells of the field of the skin, and the field and
    // its slope there: what the skin answers to.
    let pulled = state.pos[v].truncate();
    let (field, slope) = dress.skin.sample_slope(pulled);
    let cell = (pulled - dress.skin.origin()) * (1.0 / mou_sim::sdf::STEP_MM);
    let before = format!(
        "before the skin at cell ({:.5} {:.5} {:.5}), field {field:.5} mm, slope ({:.5} \
         {:.5} {:.5})",
        cell.x, cell.y, cell.z, slope.x, slope.y, slope.z
    );
    mou_sim::cpu::collide(&mut state, &dress.skin, &u);
    say("skin", &state);
    mou_sim::cpu::collide(&mut state, &dress.skin, &u);
    say("skin again", &state);
    eprintln!("      on the CPU without the contact:{said}; {before}");
}

/// A measure: what moves after the rest in the long fall of the garments of [`GARMENTS`]
/// (`MOU_ONLY` chooses). For every step after the rest of D81 with a vertex over
/// [`REST_SPEED_MM_S`]: the step, the vertex, its speed, where it is, its piece, how far
/// the field of the skin is; then how far the garment moved from the rest to the end.
/// `W_SPLIT=548,1012` takes step 548 a substep at a time and watches vertex 1012
/// ([`watched_step`]).
#[test]
#[ignore = "a measure that prints: what wakes after the rest"]
fn what_wakes_after_the_rest() {
    let Some(gpu) = gpu() else { return };
    let cases = wake_cases();
    for (json, size, name) in &cases {
        let (json, size, name) = (json.as_str(), *size, name.as_str());
        if !only(name) {
            continue;
        }
        let dress = worn(json, size);
        let garment = &dress.garment;
        let buffers = Buffers::new(&gpu, &dress);
        let run = Run::new(&gpu, &buffers, garment.vertex_count() as u32, false);
        let mut age = TOUCH_AGE_NEW;
        let (mut quiet, mut rest) = (0, None);
        let mut at_rest: Vec<[f32; 4]> = Vec::new();
        let mut before: Vec<[f32; 4]> = Vec::new();
        let mut events = 0;
        let split: Option<(u32, usize)> = std::env::var("W_SPLIT").ok().map(|s| {
            let (step, vertex) = s.split_once(',').expect("step,vertex");
            (step.parse().unwrap(), vertex.parse().unwrap())
        });
        for frame in 1..=LONG_FALL_STEPS {
            if let Some((_, v)) = split.filter(|&(step, _)| step == frame) {
                watched_step(&gpu, &dress, &buffers, &run, (frame, v), &mut age);
            } else {
                run.step(&gpu, &buffers, frame, (TOUCH_REFRESH_GPU, &mut age), None);
            }
            let vel = vectors(&read(&gpu, &buffers.vel));
            let (fastest, v) = vel
                .iter()
                .map(|v| (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt())
                .zip(0_usize..)
                .fold((0.0_f32, 0), |a, b| if b.0 > a.0 { b } else { a });
            quiet = if fastest < REST_SPEED_MM_S {
                quiet + 1
            } else {
                0
            };
            let positions = vectors(&read(&gpu, &buffers.positions));
            if quiet == REST_FRAMES && rest.is_none() {
                rest = Some(frame);
                at_rest.clone_from(&positions);
            }
            if rest.is_some() && fastest >= REST_SPEED_MM_S {
                events += 1;
                let p = glam::Vec3::from_slice(&positions[v][..3]);
                let over = vel
                    .iter()
                    .filter(|v| (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt() >= REST_SPEED_MM_S)
                    .count();
                let moved = before
                    .get(v)
                    .map_or(f32::NAN, |q| glam::Vec3::from_slice(&q[..3]).distance(p));
                eprintln!(
                    "{name} step {frame}: v{v} at {fastest:.1} mm/s along ({:.2} {:.2} {:.2}), \
                     at ({:.1} {:.1} {:.1}), piece {}, skin {:.2} mm, moved {moved:.3} mm in the \
                     step; {over} vertices over the limit",
                    vel[v][0] / fastest,
                    vel[v][1] / fastest,
                    vel[v][2] / fastest,
                    p.x,
                    p.y,
                    p.z,
                    garment.rest[v].piece,
                    dress.skin.sample_slope(p).0
                );
            }
            before = positions;
        }
        let far = at_rest
            .iter()
            .zip(&before)
            .map(|(a, b)| glam::Vec3::from_slice(&a[..3]).distance(glam::Vec3::from_slice(&b[..3])))
            .zip(0_usize..)
            .fold((0.0_f32, 0), |a, b| if b.0 > a.0 { b } else { a });
        eprintln!(
            "{name}: rest at {rest:?}, {events} steps over the limit after it; from the rest to \
             the end the garment moved {:.2} mm at most (v{}, piece {})",
            far.0,
            far.1,
            garment.rest.get(far.1).map_or(0, |r| r.piece)
        );
    }
}
