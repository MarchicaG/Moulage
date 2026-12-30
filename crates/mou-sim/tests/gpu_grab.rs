//! The cloth taken with the mouse on the GPU (`mou_sim::gpu::grab`) against its reference
//! on the CPU (`mou_sim::grab`): the triangle a ray meets, the pass of the constraint, a
//! step without a grab that is the step of before, and a sheet that follows the target
//! and is let go.
//!
//! Without a GPU adapter the tests print a warning and pass, unless `MOU_REQUIRE_GPU=1`.
#![cfg(all(feature = "gpu", not(target_arch = "wasm32")))]
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::float_cmp
)]

mod cpu_common;
mod gpu_common;
mod grab_common;

use glam::{Vec3, Vec4};
use gpu_common::{Gpu, SolverSet, gpu_or_skip, read};
use grab_common::{Dice, lattice};
use mou_sim::cpu::{Fabric, STEP_SECONDS, Settings, Uniforms};
use mou_sim::gpu::grab::{
    Grab, GrabBindings, GrabBlock, hit_of, write_block, write_list, write_ray,
};
use mou_sim::gpu::solver::{Grabbing, Passes, Solver};
use mou_sim::grab::{GrabVertex, GrabWork, PickHit, Pressing, follow, grab, pick, seize, select};
use mou_sim::pack::Garment;
use mou_sim::touch::{TOUCH_BACK, TOUCH_NONE, TOUCH_SLOTS};
use wgpu::util::DeviceExt as _;

/// What the distance along a ray of unit length may differ by between the GPU and the
/// CPU, mm, and the two coordinates on the triangle: the backend joins products and sums.
const PICK_TOL_MM: f32 = 1e-3;
const PICK_UV_TOL: f32 = 1e-4;
/// What a position may differ by after five passes of the constraint alone, mm.
const PASS_TOL_MM: f32 = 1e-4;

fn bound(gpu: &Gpu, grab: &Grab, set: &SolverSet, garment: &Garment) -> GrabBindings {
    bound_with(gpu, grab, set, garment, None)
}

/// With the rows of the contact of cloth on cloth, by which the hand gives.
fn bound_with(
    gpu: &Gpu,
    grab: &Grab,
    set: &SolverSet,
    garment: &Garment,
    near: Option<&wgpu::Buffer>,
) -> GrabBindings {
    grab.bind(
        &gpu.device,
        &set.positions,
        [&set.disp, &set.delta],
        &set.indices,
        near,
        garment.vertex_count() as u32,
        garment.triangle_count() as u32,
    )
}

/// Records `dispatches` in a compute pass, submits it and waits.
fn run(gpu: &Gpu, dispatches: impl FnOnce(&mut wgpu::ComputePass<'_>)) {
    let mut encoder = gpu
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("test"),
        });
    {
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("test.grab"),
            timestamp_writes: None,
        });
        dispatches(&mut pass);
    }
    gpu.queue.submit([encoder.finish()]);
    gpu.device
        .poll(wgpu::PollType::wait_indefinitely())
        .expect("poll");
}

fn picked(
    gpu: &Gpu,
    grab: &Grab,
    bindings: &GrabBindings,
    origin: Vec3,
    direction: Vec3,
) -> Option<PickHit> {
    write_ray(&gpu.queue, bindings, origin, direction);
    run(gpu, |pass| grab.encode_pick(pass, bindings));
    hit_of(&read(gpu, bindings.result()))
}

/// A ray through a vertex of the sheet in front meets that sheet on the GPU as on the CPU
/// (`mou_sim::grab::PICK_EDGE`): not the one behind, and not nothing.
#[test]
fn a_ray_through_a_vertex_meets_the_sheet_on_the_gpu() {
    let Some(gpu) = gpu_or_skip() else { return };
    let garment = lattice(2, false);
    let set = SolverSet::of(&gpu, &garment, 3);
    let grab = Grab::new(&gpu.device);
    let bindings = bound(&gpu, &grab, &set, &garment);
    let front = garment.vertex_count() / 2;
    let eye = Vec3::new(431.7, -212.3, 2377.1);
    for vertex in (0..front).step_by(3) {
        let through = Vec3::from_slice(&garment.positions[vertex][..3]);
        let direction = (through - eye).normalize();
        let want = pick(&garment.positions, &garment.indices, eye, direction)
            .unwrap_or_else(|| panic!("vertex {vertex}: the CPU misses"));
        let got = picked(&gpu, &grab, &bindings, eye, direction)
            .unwrap_or_else(|| panic!("vertex {vertex}: the GPU misses"));
        assert!(
            (got.t - want.t).abs() < PICK_TOL_MM && got.t <= through.distance(eye) + PICK_TOL_MM,
            "vertex {vertex}: {got:?} on the GPU, {want:?} on the CPU"
        );
        assert!(
            got.u >= 0.0 && got.v >= 0.0 && got.u + got.v <= 1.0 + 1e-6,
            "{got:?}"
        );
    }
}

/// Three hundred rays at two sheets, from in front, from behind and past them: the GPU
/// names the triangle the CPU names, at the same point; where two triangles share the
/// point met (an edge), either, at the same distance.
#[test]
fn the_pick_of_the_gpu_is_that_of_the_cpu() {
    let Some(gpu) = gpu_or_skip() else { return };
    let garment = lattice(2, false);
    let set = SolverSet::of(&gpu, &garment, 3);
    let grab = Grab::new(&gpu.device);
    let bindings = bound(&gpu, &grab, &set, &garment);
    let mut dice = Dice(11);
    let (mut hits, mut misses, mut others) = (0, 0, 0);
    for ray in 0..300 {
        let side = if ray % 3 == 2 { -1.0 } else { 1.0 };
        let origin = Vec3::new(dice.around(190.0), dice.around(190.0), 300.0 * side);
        let direction = Vec3::new(dice.around(0.3), dice.around(0.3), -side).normalize();
        let want = pick(&garment.positions, &garment.indices, origin, direction);
        let got = picked(&gpu, &grab, &bindings, origin, direction);
        match (got, want) {
            (None, None) => misses += 1,
            (Some(got), Some(want)) => {
                hits += 1;
                assert!(
                    (got.t - want.t).abs() < PICK_TOL_MM,
                    "ray {ray}: {got:?} {want:?}"
                );
                if got.triangle == want.triangle {
                    assert!(
                        (got.u - want.u).abs() < PICK_UV_TOL
                            && (got.v - want.v).abs() < PICK_UV_TOL,
                        "ray {ray}: {got:?} {want:?}"
                    );
                } else {
                    others += 1;
                }
            }
            _ => panic!("ray {ray}: {got:?} on the GPU, {want:?} on the CPU"),
        }
    }
    println!("{hits} rays hit, {misses} miss, {others} name the other triangle of an edge");
    assert!(hits > 100 && misses > 20, "{hits} hits, {misses} misses");
    assert!(others <= 3, "{others} rays name another triangle");
    // A second pick after a miss starts from nothing: the same answer as the first.
    let origin = Vec3::new(5.0, 7.0, 300.0);
    let first = picked(&gpu, &grab, &bindings, origin, Vec3::NEG_Z);
    assert!(picked(&gpu, &grab, &bindings, Vec3::splat(900.0), Vec3::Z).is_none());
    assert_eq!(picked(&gpu, &grab, &bindings, origin, Vec3::NEG_Z), first);
    assert!(first.is_some());
}

/// The vertices round a point of the sheet, their offsets measured on the GPU and the
/// constraint run five times: the positions and the displacements of `grab::seize` and
/// `grab::grab`, a pinned vertex where it was, the rest of the sheet untouched.
#[test]
fn the_pass_is_that_of_the_cpu() {
    held_as_on_the_cpu(None);
}

/// The same with the contact of cloth on cloth, which says in `delta` and in its rows where
/// the cloth within reach of the hand is pressed into another layer: not at all, halfway to
/// what stops the hand, and past it. The hand gives as one, as `grab::felt` says.
#[test]
fn the_hand_gives_on_the_gpu_as_on_the_cpu() {
    for (pressed, moves) in [(0.0, 5.0), (0.07, 2.5), (0.5, 0.0)] {
        let moved = held_as_on_the_cpu(Some(pressed));
        let wanted = moves * mou_sim::grab::GRAB_STEP_MAX_MM;
        assert!(
            (moved - wanted).abs() < 1e-3,
            "pressed {pressed} mm: moved {moved} mm in five passes for {wanted}"
        );
    }
}

/// What the contact says for [`held_as_on_the_cpu`]: in `delta`, and in the rows.
///
/// A corner of a triangle away from the hand is repaired by `pressed` mm, and a vertex held
/// has that triangle in its row, behind another that nothing presses. A vertex held is
/// repaired by half of that. Another vertex away from the hand is repaired by far more, in
/// a triangle that is in the row of a vertex that is not held, and in the row of one that
/// is held past its first empty slot: the hand must not feel it.
fn pressing_of(garment: &Garment, list: &[GrabVertex], pressed: f32) -> (Vec<Vec4>, Vec<u32>) {
    let n = garment.vertex_count();
    let held = |v: u32| list.iter().any(|e| e.index == v);
    let away: Vec<u32> = (0..garment.triangle_count() as u32)
        .filter(|&t| {
            garment.indices[3 * t as usize..3 * t as usize + 3]
                .iter()
                .all(|&c| !held(c))
        })
        .collect();
    let corners = |t: u32| &garment.indices[3 * t as usize..3 * t as usize + 3];
    let (quiet, loaded) = (away[0], away[away.len() / 2]);
    // A triangle that shares no corner with the two.
    let decoy = *away
        .iter()
        .rev()
        .find(|&&t| {
            corners(t)
                .iter()
                .all(|c| !corners(quiet).contains(c) && !corners(loaded).contains(c))
        })
        .expect("a third triangle away from the hand");
    let mut spares = vec![Vec4::ZERO; n];
    spares[corners(loaded)[1] as usize] = Vec4::new(0.0, pressed, 0.0, 9.0);
    spares[list[0].index as usize] = Vec4::new(0.5 * pressed, 0.0, 0.0, 0.0);
    spares[corners(decoy)[2] as usize] = Vec4::new(0.0, 0.0, 4.0, 0.0);
    let mut near = vec![TOUCH_NONE; n * TOUCH_SLOTS];
    let row = |v: u32| TOUCH_SLOTS * v as usize;
    near[row(list[2].index)] = quiet | TOUCH_BACK;
    near[row(list[2].index) + 1] = loaded;
    near[row(list[3].index) + 1] = decoy;
    near[row(corners(quiet)[0])] = decoy;
    (spares, near)
}

/// Five passes of the constraint on the GPU and on the CPU, without the contact (`None`) or
/// with it and a repair of `pressed` mm within reach of the hand. How far the vertex that
/// went farthest went, mm.
fn held_as_on_the_cpu(pressed: Option<f32>) -> f32 {
    let Some(gpu) = gpu_or_skip() else {
        // What each case would have found.
        return match pressed {
            Some(p) => 5.0 * mou_sim::grab::step_max(p),
            None => 5.0 * mou_sim::grab::GRAB_STEP_MAX_MM,
        };
    };
    let mut garment = lattice(1, false);
    let hit = pick(
        &garment.positions,
        &garment.indices,
        Vec3::new(4.0, -9.0, 200.0),
        Vec3::NEG_Z,
    )
    .expect("the sheet");
    let mut list = Vec::new();
    select(&garment, &hit, &mut GrabWork::default(), &mut list);
    assert!(list.len() > 8, "{} vertices", list.len());
    // One of them pinned.
    garment.positions[list[4].index as usize][3] = 0.0;
    let set = SolverSet::of(&gpu, &garment, 3);
    let grab_gpu = Grab::new(&gpu.device);
    let n = garment.vertex_count();
    let contact = pressed.map(|pressed| pressing_of(&garment, &list, pressed));
    let rows = contact.as_ref().map(|(_, near)| {
        gpu.device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("test.near"),
                contents: bytemuck::cast_slice(near),
                usage: wgpu::BufferUsages::STORAGE,
            })
    });
    let bindings = bound_with(&gpu, &grab_gpu, &set, &garment, rows.as_ref());
    let anchor = Vec3::new(4.0, -9.0, 200.0) + hit.t * Vec3::NEG_Z;
    let target = anchor + Vec3::new(3.0, -1.0, 2.5);
    write_list(&gpu.queue, &bindings, &list);
    write_block(
        &gpu.queue,
        &bindings,
        &GrabBlock::new(anchor, target, list.len() as u32),
    );
    // The displacements of a substep that has just begun.
    gpu.queue
        .write_buffer(&set.disp, 0, bytemuck::cast_slice(&vec![[0.0_f32; 4]; n]));
    if let Some((spares, _)) = &contact {
        gpu.queue
            .write_buffer(&set.delta, 0, bytemuck::cast_slice(spares));
    }
    run(&gpu, |pass| {
        grab_gpu.encode_seize(pass, &bindings);
        for _ in 0..5 {
            grab_gpu.encode_grab(pass, &bindings, pressed.is_some());
        }
    });

    let mut state = garment.state();
    seize(&state.pos, anchor, &mut list);
    let pressing = contact.as_ref().map(|(spares, near)| Pressing {
        spares,
        near,
        indices: &garment.indices,
    });
    for _ in 0..5 {
        grab(
            &mut state.pos,
            &mut state.disp,
            pressing.as_ref(),
            &list,
            target,
        );
    }
    let (pos, disp) = (set.read(&gpu, &set.positions), set.read(&gpu, &set.disp));
    let (mut worst, mut moved) = (0.0_f32, 0.0_f32);
    for i in 0..n {
        let was = Vec4::from_array(garment.positions[i]);
        let (dp, dd) = (
            (Vec4::from_array(pos[i]) - state.pos[i]).abs(),
            (Vec4::from_array(disp[i]) - state.disp[i]).abs(),
        );
        if dp.max_element().max(dd.max_element()) > 1.0 {
            println!(
                "vertex {i}: pos {:?} / {:?}, disp {:?} / {:?}",
                pos[i], state.pos[i], disp[i], state.disp[i]
            );
        }
        worst = worst.max(dp.max_element()).max(dd.max_element());
        moved = moved.max((Vec4::from_array(pos[i]) - was).truncate().length());
        if list.iter().all(|e| e.index as usize != i) || was.w <= 0.0 {
            assert_eq!(pos[i], garment.positions[i], "vertex {i} is not held");
        }
    }
    println!(
        "pressed {pressed:?}: the grab moves {moved:.3} mm at most in five passes; GPU against CPU {worst:.2e} mm"
    );
    if pressed.is_none() {
        assert!(moved > 0.2, "the constraint moved nothing: {moved}");
    }
    assert!(worst <= PASS_TOL_MM, "{worst} mm");
    // The spare elements past the garment are not written.
    assert!(pos[n..].iter().all(|v| *v == pos[n]) && disp[n..].iter().all(|v| *v == disp[n]));
    assert_ne!(disp[n], [0.0; 4], "the spare elements were to tell");
    moved
}

struct Scene {
    garment: Garment,
    set: SolverSet,
    solver: Solver,
    passes: Passes,
}

fn hung(gpu: &Gpu) -> Scene {
    let garment = lattice(1, true);
    let settings = Settings {
        substeps: 15,
        ..Settings::default()
    };
    let set = SolverSet::of(gpu, &garment, 0);
    set.set_uniforms(gpu, &Uniforms::new(&Fabric::TELA, &settings));
    Scene {
        garment,
        set,
        solver: Solver::new(&gpu.device),
        passes: Passes {
            substeps: 15,
            link_passes: 1,
        },
    }
}

fn step(gpu: &Gpu, scene: &Scene, grabbing: Option<Grabbing<'_>>, plain: bool) {
    let bindings = scene.set.bind(gpu, &scene.solver);
    let mut encoder = gpu
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("test"),
        });
    if plain {
        scene
            .solver
            .encode(&mut encoder, &bindings, &scene.set.plan, scene.passes, None);
    } else {
        scene.solver.encode_grabbing(
            &mut encoder,
            &bindings,
            &scene.set.plan,
            scene.passes,
            None,
            grabbing,
            None,
        );
    }
    gpu.queue.submit([encoder.finish()]);
    gpu.device
        .poll(wgpu::PollType::wait_indefinitely())
        .expect("poll");
}

/// Without a grab the step is the step of before, to the byte; and so is a grab of no
/// vertex.
#[test]
fn without_a_grab_the_step_is_the_step() {
    let Some(gpu) = gpu_or_skip() else { return };
    let scene = hung(&gpu);
    let grab_gpu = Grab::new(&gpu.device);
    let bindings = bound(&gpu, &grab_gpu, &scene.set, &scene.garment);
    write_block(
        &gpu.queue,
        &bindings,
        &GrabBlock::new(Vec3::ZERO, Vec3::splat(50.0), 0),
    );
    let mut runs = Vec::new();
    for variant in 0..3 {
        scene.set.restart(&gpu, &scene.garment);
        for _ in 0..3 {
            let nobody = Grabbing {
                grab: &grab_gpu,
                bindings: &bindings,
                seize: true,
            };
            step(&gpu, &scene, (variant == 2).then_some(nobody), variant == 0);
        }
        runs.push([read(&gpu, &scene.set.positions), read(&gpu, &scene.set.vel)]);
    }
    assert!(runs[0] == runs[1], "a step without a grab is not the step");
    assert!(runs[0] == runs[2], "a grab of no vertex moved something");
}

/// A point of a hung sheet is picked with a ray, taken, and dragged by a target that
/// does not run. Where the sheet can go, the point follows; pulled 150 mm straight down,
/// where it cannot, the grab gives and no edge is torn. Let go, it falls back.
#[test]
fn the_cloth_follows_the_target_and_is_let_go() {
    let Some(gpu) = gpu_or_skip() else { return };
    let scene = hung(&gpu);
    let grab_gpu = Grab::new(&gpu.device);
    let bindings = bound(&gpu, &grab_gpu, &scene.set, &scene.garment);
    let (origin, direction) = (Vec3::new(10.0, -60.0, 300.0), Vec3::NEG_Z);
    let stretch_of = |positions: &[[f32; 4]]| {
        let mut stretch = 0.0_f32;
        for tri in scene.garment.indices.as_chunks::<3>().0 {
            for (a, b) in [(tri[0], tri[1]), (tri[1], tri[2]), (tri[2], tri[0])] {
                let (a, b) = (a as usize, b as usize);
                let paper = glam::Vec2::from_array(scene.garment.rest[a].uv)
                    .distance(glam::Vec2::from_array(scene.garment.rest[b].uv));
                let now = Vec3::from_slice(&positions[a][..3])
                    .distance(Vec3::from_slice(&positions[b][..3]));
                stretch = stretch.max(now / paper);
            }
        }
        stretch
    };
    // Towards the row it hangs from and forwards, then straight down.
    for (drag, reachable) in [
        (Vec3::new(30.0, 40.0, 80.0), true),
        (Vec3::new(0.0, -150.0, 0.0), false),
    ] {
        scene.set.restart(&gpu, &scene.garment);
        let hit = picked(&gpu, &grab_gpu, &bindings, origin, direction).expect("the sheet");
        let mut list = Vec::new();
        select(&scene.garment, &hit, &mut GrabWork::default(), &mut list);
        write_list(&gpu.queue, &bindings, &list);
        let anchor = origin + hit.t * direction;
        let wanted = anchor + drag;
        let mut held = anchor;
        let nearest = list
            .iter()
            .max_by(|a, b| a.weight.total_cmp(&b.weight))
            .expect("a vertex")
            .index as usize;
        let at = |i: usize| -> Vec3 {
            Vec3::from_slice(&scene.set.read(&gpu, &scene.set.positions)[i][..3])
        };
        let start = at(nearest);
        let mut worst = 0.0_f32;
        for frame in 0..120 {
            held = follow(held, wanted, STEP_SECONDS);
            write_block(
                &gpu.queue,
                &bindings,
                &GrabBlock::new(anchor, held, list.len() as u32),
            );
            let grabbing = Grabbing {
                grab: &grab_gpu,
                bindings: &bindings,
                seize: frame == 0,
            };
            step(&gpu, &scene, Some(grabbing), false);
            if frame % 10 == 9 {
                worst = worst.max(stretch_of(&scene.set.read(&gpu, &scene.set.positions)));
            }
        }
        let positions = scene.set.read(&gpu, &scene.set.positions);
        assert!(positions.iter().flatten().all(|x| x.is_finite()));
        let goal = start + drag;
        let gap = at(nearest).distance(goal);
        println!(
            "{} vertices taken, dragged {:.0} mm; after 120 steps the point is {gap:.2} mm \
             from its target; the longest edge was {worst:.3} of its length",
            list.len(),
            drag.length()
        );
        assert!(worst < STRETCH, "an edge at {worst} of its length");
        if reachable {
            assert!(gap < FOLLOWS_MM, "{gap} mm from the target");
        }
        // Let go: it falls back towards where it hung.
        for _ in 0..60 {
            step(&gpu, &scene, None, false);
        }
        let positions = scene.set.read(&gpu, &scene.set.positions);
        assert!(positions.iter().flatten().all(|x| x.is_finite()));
        if reachable {
            assert!(
                at(nearest).distance(goal) > 2.0 * FOLLOWS_MM,
                "it did not fall back"
            );
        }
    }
}

/// The point taken ends this close to a target the sheet can reach, mm.
const FOLLOWS_MM: f32 = 10.0;
/// No edge is longer than this many times its length on the paper, however it is pulled.
const STRETCH: f32 = 1.5;
