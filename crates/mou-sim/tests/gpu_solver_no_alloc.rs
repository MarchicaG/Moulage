//! Recording a step of the solver (M4-T13) allocates nothing of its own.
//!
//! wgpu allocates inside every pass it records (the pass, its label, the growth of its list
//! of commands; see `tests/gpu_normals_no_alloc.rs`). `Solver::encode` records one pass of
//! three commands per dispatch, the seams (M4-T16, here twice a substep) and the collision
//! with the skin (M4-T15) among them, and creates no buffer, no texture and no bind group: measured on Metal
//! (Apple M6), wgpu takes the blocks printed below for it. The count must not depend on the
//! size of the garment, only on how many dispatches the step has: nothing grows with the
//! data, nothing comes from our code. The uniform block written every step (the growth and
//! the ramp move) goes through the queue, which is wgpu's too.
//!
//! The same with the contact of cloth on cloth (AC-T06): `Solver::encode_touching` records
//! three dispatches more in every substep and eight at every refresh of the lists, in the
//! same pass, and creates nothing either.
//!
//! A test binary of its own with a single test: dhat counts every block of the process.
//! Without a GPU adapter it prints a warning and passes, unless `MOU_REQUIRE_GPU=1` is set.
#![cfg(all(feature = "gpu", not(target_arch = "wasm32")))]
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::float_cmp
)]

#[path = "../../../tests/alloc/alone.rs"]
mod alone;
mod cpu_common;
mod gpu_common;
#[allow(dead_code)]
mod sdf_common;
mod touch_common;
#[path = "gpu_common/touching.rs"]
mod touching;

use cpu_common::{Diagonals, Sheet};
use glam::{DVec2, Vec3};
use gpu_common::{FieldSet, Gpu, SolverSet, gpu_or_skip};
use mou_sim::color::{ColorOrder, ROUNDS_NONE};
use mou_sim::cpu::{Fabric, Link, Settings, Uniforms};
use mou_sim::gpu::solver::{Passes, Solver, TOUCH_AGE_NEW, Touching};
use mou_sim::gpu::touch::{Touch, TouchBindings, TouchBlock, TouchCounts};
use mou_sim::mesh::SimMesh;
use mou_sim::pack::{
    Garment, Metric, PackInput, PackPiece, PackWorkspace, Positions, pack, pack_touch,
};
use mou_sim::touch::TOUCH_REFRESH_GPU;
use touching::TouchSet;

fn blocks() -> u64 {
    dhat::HeapStats::get().total_blocks
}

const WARM_UP: u32 = 10;
const FRAMES: u32 = 50;
/// Heap blocks wgpu may take to record a step, whatever its dispatches: the pass, its
/// label and the doublings of its list of commands (measured: see the test).
const STEP_BLOCKS: u64 = 24;

/// How many times the seams are solved in a substep here: the fallback of D86, the most the
/// product records.
const LINK_PASSES: u32 = 2;

/// A lattice of `n × n` squares packed as the application packs it, its left side sewn to
/// its right and its bottom to its top at the distance they are at: links that pull
/// nothing, in two colours whatever `n` (a corner is in two of them).
fn lattice(n: usize) -> Garment {
    let sheet = Sheet::new(n, n, 10.0, Diagonals::Same);
    let mesh = SimMesh {
        rest: sheet.xy.iter().map(|p| DVec2::new(p.x, -p.y)).collect(),
        fabric: sheet.xy.clone(),
        triangles: sheet.tris.as_chunks::<3>().0.to_vec(),
        ..SimMesh::default()
    };
    let start: Vec<Vec3> = sheet.upright();
    let across = 10.0 * n as f32;
    let link = |a: usize, b: usize| Link {
        a: a as u32,
        b: b as u32,
        rest0: across,
        rest1: across,
    };
    let links: Vec<Link> = (0..=n)
        .flat_map(|k| {
            [
                link(sheet.index(0, k), sheet.index(n, k)),
                link(sheet.index(k, 0), sheet.index(k, n)),
            ]
        })
        .collect();
    let mut garment = Garment::new();
    let mut ws = PackWorkspace::new();
    pack(
        &PackInput {
            pieces: &[PackPiece {
                mesh: &mesh,
                piece: 0,
            }],
            positions: Positions::F32(&start),
            metric0: Metric::Paper,
            links: &links,
            tri_order: ColorOrder::Ascending,
            tri_rounds: ROUNDS_NONE,
        },
        &mut ws,
        &mut garment,
    )
    .expect("a garment");
    pack_touch(&mut ws, &mut garment).expect("the lists of the contact");
    garment
}

/// Blocks allocated by recording a step of `substeps` substeps `FRAMES` times, after a
/// warm-up: by the recording alone, and by the write of the uniforms before it. With
/// `touching`, the step has the contact of cloth on cloth, its lists made again every
/// [`TOUCH_REFRESH_GPU`] substeps.
fn recorded(
    gpu: &Gpu,
    solver: &Solver,
    set: &SolverSet,
    substeps: u32,
    touching: Option<(&Touch, &TouchBindings)>,
) -> (u64, u64) {
    let bindings = set.bind(gpu, solver);
    assert!(bindings.collides());
    let passes = Passes {
        substeps,
        link_passes: LINK_PASSES,
    };
    let mut settings = Settings {
        substeps,
        ..Settings::default()
    };
    let (mut encode, mut uniforms) = (0, 0);
    let mut age = TOUCH_AGE_NEW;
    for i in 0..WARM_UP + FRAMES {
        let mut encoder = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("test"),
            });
        // The growth moves at every step.
        settings.growth = i as f32 / (WARM_UP + FRAMES) as f32;
        let block = Uniforms::new(&Fabric::TELA, &settings);
        let start = blocks();
        set.set_uniforms(gpu, &block);
        let written = blocks();
        match touching {
            None => solver.encode(&mut encoder, &bindings, &set.plan, passes, None),
            Some((touch, touch_bindings)) => solver.encode_touching(
                &mut encoder,
                &bindings,
                &set.plan,
                passes,
                Some(Touching {
                    touch,
                    bindings: touch_bindings,
                    refresh: TOUCH_REFRESH_GPU,
                    age: &mut age,
                }),
                None,
            ),
        }
        let done = blocks();
        gpu.queue.submit([encoder.finish()]);
        gpu.device
            .poll(wgpu::PollType::wait_indefinitely())
            .expect("poll");
        if i >= WARM_UP {
            uniforms += written - start;
            encode += done - written;
        }
    }
    (encode, uniforms)
}

fn main() {
    alone::run(recording_a_step_allocates_only_what_wgpu_takes_for_its_commands);
}

fn recording_a_step_allocates_only_what_wgpu_takes_for_its_commands() {
    let _profiler = dhat::Profiler::builder().testing().build();
    let Some(gpu) = gpu_or_skip() else {
        return;
    };
    let solver = Solver::new(&gpu.device);
    let touch = Touch::new(&gpu.device);
    // The skin: the collision is one dispatch more in every substep (M4-T15).
    let ball = sdf_common::sphere(glam::Vec3A::ZERO, 60.0, 3);
    let grid = mou_sim::sdf::SdfGrid::build(&ball.pos, &ball.tris);
    // 49 vertices, then about 50 000: the same colours, so the same dispatches.
    let mut counts = Vec::new();
    let mut touching = Vec::new();
    for n in [6, 223] {
        let garment = lattice(n);
        let mut set = SolverSet::of(&gpu, &garment, 0);
        set.field = Some(FieldSet::of(&gpu, &grid));
        assert_eq!(set.plan.link_colours(), 2);
        let dispatches = set.plan.dispatches_per_substep(LINK_PASSES, true);
        // The contact: its buffers and its bind groups are made here, once.
        let touch_counts = TouchCounts::of(&garment).expect("a garment with its lists");
        let touch_set = TouchSet::of(&gpu, &garment, touch_counts);
        touch_set.write(
            &gpu,
            &set,
            &TouchBlock::of(&Fabric::TELA, &garment, &touch_counts),
        );
        let touch_bindings = touch_set.bind(&gpu, &touch, &set);
        for substeps in [15, 30] {
            let (encode, _) = recorded(
                &gpu,
                &solver,
                &set,
                substeps,
                Some((&touch, &touch_bindings)),
            );
            eprintln!(
                "{} vertices, {substeps} substeps with the contact: {encode} blocks per \
                 {FRAMES} steps recorded",
                set.vertex_count
            );
            touching.push((substeps, encode));
            assert!(
                encode <= u64::from(FRAMES) * STEP_BLOCKS,
                "recording a step with the contact allocates more than wgpu's pass: {encode}"
            );
            let (encode, uniforms) = recorded(&gpu, &solver, &set, substeps, None);
            eprintln!(
                "{} vertices, {substeps} substeps of {dispatches} dispatches: {encode} blocks \
                 per {FRAMES} steps recorded, {uniforms} per {FRAMES} writes of the uniforms",
                set.vertex_count
            );
            counts.push((dispatches, substeps, encode));
            assert!(
                encode <= u64::from(FRAMES) * STEP_BLOCKS,
                "recording a step allocates more than wgpu's pass: {encode}"
            );
        }
    }
    assert_eq!(
        counts[0], counts[2],
        "the allocations of a step depend on the size of the garment"
    );
    assert_eq!(counts[1], counts[3]);
    assert_eq!(
        touching[0], touching[2],
        "the allocations of a step with the contact depend on the size of the garment"
    );
    assert_eq!(touching[1], touching[3]);
}
