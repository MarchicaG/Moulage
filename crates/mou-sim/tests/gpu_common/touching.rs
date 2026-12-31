//! The buffers of the contact of cloth on cloth for the tests of its passes (AC-T05,
//! AC-T06): what `gpu/state.rs` will own in the application, with `COPY_SRC` on the lists
//! to read them here. With it, the scenes of `touch_common` as packed garments.
//!
//! The test that uses it declares `mod cpu_common; mod touch_common; mod gpu_common;`
//! first.

#![allow(
    dead_code,
    clippy::unused_self,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation
)]

use glam::Vec3;
use mou_sim::cpu::{
    CLOTH_THICKNESS_MM, FOLD_GROWTH, Fabric, NoCollider, PlaneCollider, Settings, State,
};
use mou_sim::gpu::cells::PARAMS_BYTES;
use mou_sim::gpu::solver::{self, Passes, Solver, SolverBindings, Touching};
use mou_sim::gpu::touch::{
    self, BLOCK_BYTES, Touch, TouchBindings, TouchBlock, TouchBuffers, TouchCounts,
};
use mou_sim::pack::{Garment, PackWorkspace, pack_touch};
use mou_sim::touch::{
    PUSH_PER_MM, TOUCH_CELL_SLACK, TOUCH_REFRESH_GPU, TOUCH_SLOTS, TOUCH_THICKNESS_MM, TouchTuning,
    rest_edge_max,
};

use crate::gpu_common::{Gpu, SolverSet, read};
use crate::touch_common::{Rig, book, ridges, slope, stacked, u_fold};

/// The floor of the scenes that have one.
const FLOOR: PlaneCollider = PlaneCollider {
    point: Vec3::ZERO,
    normal: Vec3::Y,
};

/// The settings of the product (D86).
pub fn product() -> Settings {
    Settings {
        substeps: 30,
        ..Settings::default()
    }
}

/// A scene of the plan run on the CPU with the contact of the GPU until its layers touch:
/// where it is, the lists it has, and the settings of its next step.
pub struct Case {
    pub name: &'static str,
    pub rig: Rig,
    pub state: State,
    pub settings: Settings,
}

/// The rig with the contact of the GPU: the edges watched, V3 with the ends, fixed point.
fn tuned(rig: Rig) -> Rig {
    let mut rig = rig.with_edges();
    rig.tuning = TouchTuning::GPU;
    rig
}

/// The strip folded in a U after 90 steps of the oracle, the half on the floor pinned. Its fold
/// pressed shut, as these scenes were measured: the cloth is not whole while it is laid
/// (`cpu_touch::pressed`). From there on it is whole, and its fold is pushed open.
fn laid_u(fabric: &Fabric, settings: &Settings) -> (Rig, State) {
    let pressed = Settings {
        growth: 0.99 * FOLD_GROWTH,
        ..*settings
    };
    let mut rig = tuned(u_fold(CLOTH_THICKNESS_MM, 6.0, fabric));
    let mut state = rig.state();
    for _ in 0..90 {
        rig.step(&mut state, fabric, &pressed, &FLOOR, TOUCH_REFRESH_GPU);
    }
    for v in 0..state.len() {
        if state.pos[v].y < CLOTH_THICKNESS_MM + 0.5 {
            state.pin(v);
        }
    }
    (rig, state)
}

/// The scenes of the plan (AC-T02) and the two ridges that cross, each after enough steps
/// of the oracle for the layers to be in contact and the lists to remember sides. No scene
/// has a skin from here on: what lay on the floor is pinned where it lies, and holds what
/// lies on it.
pub fn cases() -> Vec<Case> {
    let fabric = Fabric::TELA;
    let settings = product();
    let mut out = Vec::new();

    let mut rig = tuned(stacked(
        CLOTH_THICKNESS_MM,
        TOUCH_THICKNESS_MM + 3.0,
        &fabric,
    ));
    let mut state = rig.state();
    for _ in 0..40 {
        rig.step(&mut state, &fabric, &settings, &FLOOR, TOUCH_REFRESH_GPU);
    }
    for v in rig.sheets[0].0.clone() {
        state.pin(v);
    }
    out.push(Case {
        name: "stacked",
        rig,
        state,
        settings,
    });

    let (rig, mut state, _) = slope(20.0, 14, TOUCH_THICKNESS_MM + 1.0, &fabric);
    let mut rig = tuned(rig);
    for _ in 0..30 {
        rig.step(
            &mut state,
            &fabric,
            &settings,
            &NoCollider,
            TOUCH_REFRESH_GPU,
        );
    }
    out.push(Case {
        name: "slope",
        rig,
        state,
        settings,
    });

    let (rig, state) = laid_u(&fabric, &settings);
    out.push(Case {
        name: "U",
        rig,
        state,
        settings,
    });

    let (rig, mut state) = book(&fabric);
    let mut rig = tuned(rig);
    for n in 1..=120 {
        let grown = (n as f32 / 90.0).min(1.0);
        let settings = Settings {
            growth: grown,
            ramp: grown,
            ..product()
        };
        rig.step(
            &mut state,
            &fabric,
            &settings,
            &NoCollider,
            TOUCH_REFRESH_GPU,
        );
    }
    out.push(Case {
        name: "book",
        rig,
        state,
        settings,
    });

    // The gutter comes down on the roof at 120 mm/s from 2.3 mm over the thickness: after
    // two steps the two ridges are meeting, and for the ten substeps that follow the
    // contact of the edges is all that keeps them apart (measured: 1.1 mm, and nothing by
    // the vertices alone).
    let weightless = Settings {
        gravity: Vec3::ZERO,
        damping: 0.0,
        ..product()
    };
    let (rig, mut state, _, _) = ridges(TOUCH_THICKNESS_MM + 2.3, 45.0, 120.0, &fabric);
    let mut rig = tuned(rig);
    for _ in 0..2 {
        rig.step(
            &mut state,
            &fabric,
            &weightless,
            &NoCollider,
            TOUCH_REFRESH_GPU,
        );
    }
    out.push(Case {
        name: "ridges",
        rig,
        state,
        settings: weightless,
    });
    out
}

/// The rows of the edges of the oracle, one after the other.
pub fn edge_rows(rig: &Rig) -> Vec<u32> {
    (0..rig.near.edges())
        .flat_map(|e| rig.near.edge_row(e).to_vec())
        .collect()
}

/// The buffers of a case on the GPU, with its state and the block of its contact; the
/// lists are empty. `section` is the size of a section of the table, or the usual.
pub fn on_gpu(gpu: &Gpu, case: &Case, section: Option<u32>) -> (SolverSet, TouchSet) {
    let garment = garment_of(&case.rig, &case.state);
    let mut counts = TouchCounts::of(&garment).expect("a garment with its lists");
    if let Some(section) = section {
        counts = counts.with_section(section).expect("a table");
    }
    let set = SolverSet::of(gpu, &garment, 0);
    upload(gpu, &set, &case.state);
    let touch_set = TouchSet::of(gpu, &garment, counts);
    touch_set.write(gpu, &set, &block_of(&case.rig, &counts));
    (set, touch_set)
}

/// The scene of `rig` at `state` as a packed garment with the lists of the contact
/// ([`pack_touch`]): the same exclusions and the same edges as the rig, or it panics.
pub fn garment_of(rig: &Rig, state: &State) -> Garment {
    let b = &rig.buffers;
    let n = state.len();
    let mut garment = Garment::new();
    garment.positions = state.pos.iter().map(glam::Vec4::to_array).collect();
    garment.normals = vec![[0.0, 1.0, 0.0, 0.0]; n];
    garment.indices.clone_from(&b.tris);
    garment.tri_rest.clone_from(&b.tri_rest);
    garment.tri_order.clone_from(&b.tri_order);
    garment.tri_colors.clone_from(&b.tri_colors);
    garment.vert_tri_offsets.clone_from(&b.vert_tri_offsets);
    garment.vert_tri_entries.clone_from(&b.vert_tri_entries);
    garment.hinges.clone_from(&b.hinges);
    garment.vert_hinge_offsets.clone_from(&b.vert_hinge_offsets);
    garment.vert_hinge_entries.clone_from(&b.vert_hinge_entries);
    garment.links.clone_from(&b.links);
    garment.link_colors.clone_from(&b.link_colors);
    garment.link_source = (0..b.links.len() as u32).collect();
    garment.vertex_base = vec![0, n as u32];
    garment.triangle_base = vec![0, (b.tris.len() / 3) as u32];
    pack_touch(&mut PackWorkspace::new(), &mut garment).expect("the lists of the contact");
    assert_eq!(garment.touch_skip_offsets, rig.skip_offsets, "exclusions");
    assert_eq!(garment.touch_skip_entries, rig.skip_entries, "exclusions");
    assert_eq!(garment.edge_ends.len(), rig.near.edges(), "edges");
    for (e, ends) in garment.edge_ends.iter().enumerate() {
        assert_eq!(rig.near.edge_ends(e), [ends[0], ends[1]], "edge {e}");
    }
    garment
}

/// The block of the contact of `rig` for the shaders: the uniforms of the rig, with the
/// cell of the edges of the oracle.
pub fn block_of(rig: &Rig, counts: &TouchCounts) -> TouchBlock {
    let edge_cell = rig.uniforms.reach + TOUCH_CELL_SLACK * rest_edge_max(&rig.cloth());
    TouchBlock::new(&rig.uniforms, edge_cell, counts)
}

/// The buffers of the contact for one garment.
pub struct TouchSet {
    skip_offsets: wgpu::Buffer,
    skip_entries: wgpu::Buffer,
    edge_ends: wgpu::Buffer,
    pub near: wgpu::Buffer,
    pub edge_near: wgpu::Buffer,
    pub push: wgpu::Buffer,
    items: wgpu::Buffer,
    cells: wgpu::Buffer,
    cell_items: wgpu::Buffer,
    block_sums: wgpu::Buffer,
    block: wgpu::Buffer,
    params: wgpu::Buffer,
    pub counts: TouchCounts,
}

impl TouchSet {
    /// Buffers for the contact of `garment` with a table of `counts`, the lists empty and
    /// the scratch of the table full of ones: a refresh writes it before it reads it.
    pub fn of(gpu: &Gpu, garment: &Garment, counts: TouchCounts) -> Self {
        use wgpu::BufferUsages as U;
        let filled = |label, bytes: u64, byte: u8| {
            let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: bytes.max(4),
                usage: U::STORAGE | U::COPY_DST | U::COPY_SRC,
                mapped_at_creation: false,
            });
            gpu.queue
                .write_buffer(&buffer, 0, &vec![byte; bytes.max(4) as usize]);
            buffer
        };
        let holding = |label, bytes: &[u8]| {
            let buffer = filled(label, bytes.len() as u64, 0);
            gpu.queue.write_buffer(&buffer, 0, bytes);
            buffer
        };
        let uniform = |label, size| {
            gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size,
                usage: solver::UNIFORM_USAGES,
                mapped_at_creation: false,
            })
        };
        let bytes = garment.touch_bytes();
        Self {
            skip_offsets: holding("test.skip_offsets", bytes.skip_offsets),
            skip_entries: holding("test.skip_entries", bytes.skip_entries),
            edge_ends: holding("test.edge_ends", bytes.edge_ends),
            near: filled("test.near", counts.near_bytes(), 0xff),
            edge_near: filled("test.edge_near", counts.edge_near_bytes(), 0xff),
            push: filled("test.push", counts.push_bytes(), 0),
            items: filled("test.items", counts.items_bytes(), 0xff),
            cells: filled("test.cells", counts.cells_bytes(), 0xff),
            cell_items: filled("test.cell_items", counts.cell_items_bytes(), 0xff),
            block_sums: filled("test.block_sums", counts.block_sums_bytes(), 0xff),
            block: uniform("test.touch_block", BLOCK_BYTES),
            params: uniform("test.cells_params", PARAMS_BYTES),
            counts,
        }
    }

    pub fn buffers<'a>(&'a self, solver: &'a SolverSet) -> TouchBuffers<'a> {
        TouchBuffers {
            positions: &solver.positions,
            disp: &solver.disp,
            delta: &solver.delta,
            indices: &solver.indices,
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

    /// # Panics
    /// If the buffers cannot be bound.
    pub fn bind(&self, gpu: &Gpu, touch: &Touch, solver: &SolverSet) -> TouchBindings {
        touch
            .bind(&gpu.device, &self.buffers(solver), &self.counts)
            .expect("buffers of a garment")
    }

    pub fn write(&self, gpu: &Gpu, solver: &SolverSet, block: &TouchBlock) {
        touch::write_block(&gpu.queue, &self.buffers(solver), block, &self.counts);
    }

    /// Empty lists, nothing scattered.
    pub fn clear(&self, gpu: &Gpu, solver: &SolverSet) {
        touch::clear(&gpu.queue, &self.buffers(solver), &self.counts);
    }

    /// Writes the lists: the rows of the vertices and those of the edges.
    pub fn set_lists(&self, gpu: &Gpu, near: &[u32], edge_near: &[u32]) {
        gpu.queue
            .write_buffer(&self.near, 0, bytemuck::cast_slice(near));
        if !edge_near.is_empty() {
            gpu.queue
                .write_buffer(&self.edge_near, 0, bytemuck::cast_slice(edge_near));
        }
    }

    /// The rows of the vertices and those of the edges.
    pub fn lists(&self, gpu: &Gpu) -> (Vec<u32>, Vec<u32>) {
        let near: Vec<u32> = bytemuck::pod_collect_to_vec(&read(gpu, &self.near));
        let mut edges: Vec<u32> = bytemuck::pod_collect_to_vec(&read(gpu, &self.edge_near));
        edges.truncate(self.counts.edges as usize * TOUCH_SLOTS);
        (near, edges)
    }

    /// Writes how many contacts each vertex had in the pass before (`Near::loads`), and
    /// nothing scattered.
    pub fn set_loads(&self, gpu: &Gpu, loads: &[f32]) {
        let words: Vec<[i32; 8]> = loads
            .iter()
            .map(|n| [0, 0, 0, 0, 0, 0, 0, (n * PUSH_PER_MM) as i32])
            .collect();
        if !words.is_empty() {
            gpu.queue
                .write_buffer(&self.push, 0, bytemuck::cast_slice(&words));
        }
    }

    /// What is scattered and not yet applied: seven `i32` per vertex, then its load.
    pub fn pushes(&self, gpu: &Gpu) -> Vec<[i32; 8]> {
        bytemuck::pod_collect_to_vec(&read(gpu, &self.push))
    }

    /// Runs a refresh of the lists alone, or the three dispatches of the contact alone,
    /// and waits.
    pub fn run(&self, gpu: &Gpu, touch: &Touch, bindings: &TouchBindings, refresh: bool) {
        self.record(gpu, |pass| {
            if refresh {
                touch.encode_refresh(pass, bindings);
            } else {
                touch.encode_touch(pass, bindings);
            }
        });
    }

    /// Runs a refresh of the lists that makes them only if the garment has moved since
    /// the last one of `bindings`, and waits.
    pub fn refresh_if_moved(&self, gpu: &Gpu, touch: &Touch, bindings: &TouchBindings) {
        self.record(gpu, |pass| touch.encode_refresh_if_moved(pass, bindings));
    }

    fn record(&self, gpu: &Gpu, dispatches: impl FnOnce(&mut wgpu::ComputePass<'_>)) {
        let mut encoder = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("test"),
            });
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("test.touch"),
                timestamp_writes: None,
            });
            dispatches(&mut pass);
        }
        gpu.queue.submit([encoder.finish()]);
        gpu.device
            .poll(wgpu::PollType::wait_indefinitely())
            .expect("poll");
    }
}

/// The per-vertex buffers of the solver as `state` has them: positions, velocities, and
/// the displacements of the substep.
pub fn upload(gpu: &Gpu, set: &SolverSet, state: &State) {
    for (buffer, values) in [
        (&set.positions, &state.pos),
        (&set.vel, &state.vel),
        (&set.disp, &state.disp),
        (&set.delta, &state.delta),
    ] {
        gpu.queue
            .write_buffer(buffer, 0, bytemuck::cast_slice(values));
    }
}

/// One step of `passes` with the contact, the lists `refresh` substeps old at most, and
/// waits. `age` goes on from a step to the next.
#[allow(clippy::too_many_arguments)] // the solver, the contact and their buffers
pub fn step(
    gpu: &Gpu,
    solver: (&Solver, &SolverBindings, &SolverSet),
    touch: (&Touch, &TouchBindings),
    passes: Passes,
    refresh: u32,
    age: &mut u32,
) {
    let mut encoder = gpu
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("test"),
        });
    solver.0.encode_touching(
        &mut encoder,
        solver.1,
        &solver.2.plan,
        passes,
        Some(Touching {
            touch: touch.0,
            bindings: touch.1,
            refresh,
            age,
        }),
        None,
    );
    gpu.queue.submit([encoder.finish()]);
    gpu.device
        .poll(wgpu::PollType::wait_indefinitely())
        .expect("poll");
}
