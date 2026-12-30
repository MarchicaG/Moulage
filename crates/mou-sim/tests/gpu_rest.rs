//! The pass of the rest and the steps of a frame (M4-T17, `gpu/rest.rs` and
//! `ClothState::encode_step`): the pass reads the fastest vertex of the garment, and only of
//! the garment, and counts the vertices that hold no number; its 16 bytes come back without
//! waiting, one reading at a time; several steps in one frame each see their own uniforms,
//! as the same steps in frames of their own do.
//!
//! Without a GPU adapter the tests print a warning and pass, unless `MOU_REQUIRE_GPU=1` is set.
#![cfg(all(feature = "gpu", not(target_arch = "wasm32")))]
#![allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]

mod cpu_common;
mod gpu_common;

use cpu_common::{Diagonals, Sheet};
use glam::{DVec2, Vec3};
use gpu_common::{Gpu, gpu_or_skip, read};
use mou_sim::color::{ColorOrder, ROUNDS_NONE};
use mou_sim::cpu::{Fabric, Settings, Uniforms};
use mou_sim::gpu::rest::{LOWEST, Reading, WORKGROUP_SIZE};
use mou_sim::gpu::solver::Passes;
use mou_sim::gpu::state::{ClothState, MAX_STEPS_PER_FRAME, Slot, Work};
use mou_sim::mesh::SimMesh;
use mou_sim::pack::{Garment, Metric, PackInput, PackPiece, PackWorkspace, Positions, pack};

/// A lattice of `n × n` squares packed as the application packs it, hung upright.
fn packed(n: usize) -> Garment {
    let sheet = Sheet::new(n, n, 10.0, Diagonals::Same);
    let mesh = SimMesh {
        rest: sheet.xy.iter().map(|p| DVec2::new(p.x, -p.y)).collect(),
        fabric: sheet.xy.clone(),
        triangles: sheet.tris.as_chunks::<3>().0.to_vec(),
        ..SimMesh::default()
    };
    let start: Vec<Vec3> = sheet.upright();
    let mut garment = Garment::new();
    pack(
        &PackInput {
            pieces: &[PackPiece {
                mesh: &mesh,
                piece: 0,
            }],
            positions: Positions::F32(&start),
            metric0: Metric::Paper,
            links: &[],
            tri_order: ColorOrder::Ascending,
            tri_rounds: ROUNDS_NONE,
        },
        &mut PackWorkspace::new(),
        &mut garment,
    )
    .expect("a garment");
    garment
}

fn wait(gpu: &Gpu) {
    gpu.device
        .poll(wgpu::PollType::wait_indefinitely())
        .expect("poll");
}

/// A reading of the state, recorded, submitted and waited for.
fn reading(gpu: &Gpu, state: &mut ClothState, tag: u64) -> Reading {
    let mut encoder = gpu
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    assert!(state.rest_ready());
    assert!(state.encode_rest(&mut encoder, tag, None));
    assert!(!state.rest_ready(), "one reading at a time");
    let mut other = gpu
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    assert!(!state.encode_rest(&mut other, tag + 1, None), "refused");
    gpu.queue.submit([encoder.finish(), other.finish()]);
    assert!(state.take_rest().is_none(), "not before its map");
    state.rest_submitted();
    assert!(state.rest_pending());
    wait(gpu);
    let (back, got) = state.take_rest().expect("mapped");
    assert_eq!(back, tag);
    assert!(state.rest_ready() && !state.rest_pending());
    got.expect("a reading")
}

#[test]
fn the_rest_reads_the_fastest_vertex_of_the_garment_only() {
    let Some(gpu) = gpu_or_skip() else {
        return;
    };
    let (device, queue) = (&gpu.device, &gpu.queue);
    let mut state = ClothState::new(device);
    // More vertices than one workgroup walks in a round, and not a multiple of it.
    let garment = packed(24);
    let n = garment.vertex_count();
    assert!(n > 4 * WORKGROUP_SIZE as usize && !n.is_multiple_of(WORKGROUP_SIZE as usize));
    state.sync(device, queue, 1, &garment).expect("on the GPU");
    let vel = state.work(Work::Vel).expect("the velocities").clone();
    let capacity = (vel.size() / 16) as usize;
    assert!(capacity > n, "room past the garment");

    // Zero at the pose.
    let pose = reading(&gpu, &mut state, 7);
    assert_eq!(
        (pose.top_mm_s, pose.not_finite, pose.vertices),
        (0.0, 0, n as u32)
    );

    // The highest vertex of the garment only (M4-b M3): past it a higher one is not read,
    // a position that is not a number is not compared.
    let pos_buffer = state.buffer(Slot::Positions).expect("positions").clone();
    let mut p: Vec<[f32; 4]> = (0..capacity)
        .map(|i| [0.0, -5_000.0 - i as f32, 0.0, 1.0])
        .collect();
    p[97] = [0.0, -1_234.5, 0.0, 1.0];
    p[98] = [0.0, f32::NAN, 0.0, 1.0];
    p[99] = [0.0, f32::INFINITY, 0.0, 1.0];
    p[n] = [0.0, 9_000.0, 0.0, 1.0];
    queue.write_buffer(&pos_buffer, 0, bytemuck::cast_slice(&p));
    assert_eq!(reading(&gpu, &mut state, 70).top_y, -1_234.5);
    for q in &mut p[..n] {
        q[1] = f32::NAN;
    }
    queue.write_buffer(&pos_buffer, 0, bytemuck::cast_slice(&p));
    assert_eq!(
        reading(&gpu, &mut state, 71).top_y,
        LOWEST,
        "nothing finite"
    );
    state.sync(device, queue, 3, &garment).expect("on the GPU");

    // Velocities of all kinds; past the garment a faster one and a NaN that are not read.
    let mut v: Vec<[f32; 4]> = (0..capacity)
        .map(|i| {
            let t = i as f32;
            [
                (t * 0.37).sin() * 30.0,
                (t * 0.11).cos() * 40.0,
                t * 1e-3,
                0.0,
            ]
        })
        .collect();
    let fastest = 271;
    v[fastest] = [-120.0, 300.0, 55.5, 9.0];
    v[n] = [1e6, 0.0, 0.0, 0.0];
    v[n + 1] = [f32::NAN, 0.0, 0.0, 0.0];
    queue.write_buffer(&vel, 0, bytemuck::cast_slice(&v));
    let expected = v[..n]
        .iter()
        .map(|w| Vec3::new(w[0], w[1], w[2]).length())
        .fold(0.0_f32, f32::max);
    let got = reading(&gpu, &mut state, 8);
    assert_eq!((got.not_finite, got.vertices), (0, n as u32));
    assert!(
        (got.top_mm_s - expected).abs() <= expected * 1e-6,
        "{} against {expected}",
        got.top_mm_s
    );

    // A vertex that holds no number, and one whose speed overflows: counted, not compared.
    v[3] = [0.0, f32::INFINITY, 0.0, 0.0];
    v[4] = [f32::NAN, 0.0, 0.0, 0.0];
    v[5] = [3e38, 3e38, 0.0, 0.0];
    queue.write_buffer(&vel, 0, bytemuck::cast_slice(&v));
    let got = reading(&gpu, &mut state, 9);
    assert_eq!(got.not_finite, 3);
    assert!((got.top_mm_s - expected).abs() <= expected * 1e-6);

    // A new revision zeroes the velocities: at rest again.
    state.sync(device, queue, 2, &garment).expect("on the GPU");
    assert_eq!(reading(&gpu, &mut state, 10).top_mm_s, 0.0);
}

/// The settings of frame `frame`: a gravity of its own, so that a block read in the wrong
/// step shows.
fn settings(frame: u32) -> Settings {
    Settings {
        substeps: 10,
        gravity: Vec3::new(0.0, -2_500.0 * frame as f32, 0.0),
        ..Settings::default()
    }
}

/// Every step of a frame sees the uniforms it was given: four steps in one encoder are the
/// four steps in four frames, to the bit.
#[test]
fn the_steps_of_a_frame_each_see_their_uniforms() {
    let Some(gpu) = gpu_or_skip() else {
        return;
    };
    let (device, queue) = (&gpu.device, &gpu.queue);
    let garment = packed(12);
    let passes = Passes {
        substeps: 10,
        link_passes: 1,
    };
    let n = garment.vertex_count();
    let velocities = |state: &ClothState| -> Vec<u8> {
        let vel = state.work(Work::Vel).expect("vel");
        read(&gpu, vel)[..16 * n].to_vec()
    };

    // One frame of four steps, each with the block of its frame.
    let mut together = ClothState::new(device);
    together
        .sync(device, queue, 1, &garment)
        .expect("on the GPU");
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    for k in 0..MAX_STEPS_PER_FRAME {
        let block = Uniforms::new(&Fabric::TELA, &settings(k + 1));
        assert!(together.encode_step(queue, &mut encoder, k, &block, passes, None));
    }
    let past = Uniforms::new(&Fabric::TELA, &settings(9));
    assert!(
        !together.encode_step(
            queue,
            &mut encoder,
            MAX_STEPS_PER_FRAME,
            &past,
            passes,
            None
        ),
        "past the ring"
    );
    queue.submit([encoder.finish()]);
    wait(&gpu);

    // The same four steps, a frame each.
    let mut apart = ClothState::new(device);
    apart.sync(device, queue, 1, &garment).expect("on the GPU");
    for k in 0..MAX_STEPS_PER_FRAME {
        let block = Uniforms::new(&Fabric::TELA, &settings(k + 1));
        apart.set_uniforms(queue, &block);
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        assert!(apart.encode_solve(&mut encoder, passes, None));
        queue.submit([encoder.finish()]);
        wait(&gpu);
    }

    // And with one block for all four: not the same, so the blocks were read.
    let mut one = ClothState::new(device);
    one.sync(device, queue, 1, &garment).expect("on the GPU");
    one.set_uniforms(queue, &Uniforms::new(&Fabric::TELA, &settings(1)));
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    for _ in 0..MAX_STEPS_PER_FRAME {
        assert!(one.encode_solve(&mut encoder, passes, None));
    }
    queue.submit([encoder.finish()]);
    wait(&gpu);

    let (a, b, c) = (velocities(&together), velocities(&apart), velocities(&one));
    assert!(a.iter().any(|&x| x != 0), "it moved");
    assert_eq!(a, b, "a frame of four steps is four frames of one");
    assert_ne!(a, c);
}
