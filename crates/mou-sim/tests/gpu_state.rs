//! The life cycle of the garment's GPU buffers (M4-T09, `gpu/state.rs`): written only on a
//! new revision, made anew only when the garment outgrows them, no buffer for an empty array,
//! and the limits of the device checked.
//!
//! Without a GPU adapter the tests print a warning and pass, unless `MOU_REQUIRE_GPU=1` is set.
#![cfg(all(feature = "gpu", not(target_arch = "wasm32")))]
#![allow(clippy::cast_possible_truncation, clippy::float_cmp)]

mod cpu_common;
mod gpu_common;
#[allow(dead_code)]
mod sdf_common;

use bytemuck::Zeroable;
use cpu_common::{Diagonals, Sheet};
use glam::{DVec2, Vec3, Vec3A};
use gpu_common::{Gpu, gpu_or_skip, read};
use mou_sim::color::{ColorOrder, ROUNDS_NONE};
use mou_sim::cpu::{Band, Fabric, Link, Settings, TriRest, Uniforms};
use mou_sim::gpu::solver::Passes;
use mou_sim::gpu::state::{
    ClothState, FIELD_GROW_NODES, Slot, StateError, Work, check_limits, storage_buffers_needed,
};
use mou_sim::mesh::SimMesh;
use mou_sim::pack::{
    Garment, Metric, PackInput, PackPiece, PackWorkspace, Positions, RestVertex, pack, pack_touch,
    write_normals,
};
use mou_sim::sdf::SdfGrid;

/// A flat lattice of `n × n` squares packed as a garment of one piece, with `links` links.
fn lattice(n: usize, links: usize) -> Garment {
    let sheet = Sheet::new(n, n, 10.0, Diagonals::Alternate);
    let mut g = Garment::new();
    g.positions = sheet
        .xy
        .iter()
        .map(|p| [p.x as f32, p.y as f32, 0.0, 1.0])
        .collect();
    g.indices.clone_from(&sheet.tris);
    let mut rows = vec![Vec::new(); g.positions.len()];
    for (corner, &v) in sheet.tris.iter().enumerate() {
        rows[v as usize].push(corner as u32);
    }
    g.vert_tri_offsets = vec![0];
    for row in &rows {
        g.vert_tri_offsets
            .push(g.vert_tri_offsets[g.vert_tri_offsets.len() - 1] + row.len() as u32);
    }
    g.vert_tri_entries = rows.concat();
    write_normals(
        &g.positions,
        &g.indices,
        &g.vert_tri_offsets,
        &g.vert_tri_entries,
        &mut g.normals,
    );
    g.rest = vec![RestVertex::default(); g.positions.len()];
    g.tri_rest = vec![TriRest::zeroed(); g.triangle_count()];
    g.tri_order = (0..g.triangle_count() as u32).collect();
    g.links = vec![Link::zeroed(); links];
    g
}

#[test]
fn buffers_are_made_only_when_the_garment_outgrows_them() {
    let Some(gpu) = gpu_or_skip() else {
        return;
    };
    let (device, queue) = (&gpu.device, &gpu.queue);
    let mut state = ClothState::new(device);
    assert!(state.draw().is_none(), "nothing before the first garment");

    // A garment without seams: no links, no hinges, and no buffer for them.
    let big = lattice(40, 0);
    assert_eq!(state.sync(device, queue, 1, &big), Ok(true));
    assert!(state.buffer(Slot::Links).is_none(), "no buffer of no bytes");
    assert!(state.buffer(Slot::Hinges).is_none());
    let draw = state.draw().expect("drawn");
    assert_eq!(draw.index_count as usize, big.indices.len());
    assert_eq!(state.vertex_count() as usize, big.vertex_count());
    let (generation, capacity) = (state.generation(), state.capacity());

    // The same revision: nothing written.
    assert_eq!(state.sync(device, queue, 1, &big), Ok(false));
    assert_eq!(state.generation(), generation);

    // A smaller garment with links: written in place; only the links get a buffer.
    let small = lattice(10, 5);
    assert_eq!(state.sync(device, queue, 2, &small), Ok(true));
    assert!(state.buffer(Slot::Links).is_some());
    assert_ne!(state.generation(), generation, "the counts changed");
    let links = state.buffer(Slot::Links).unwrap().size();
    assert_eq!(state.capacity(), capacity + links, "nothing else made");
    assert_eq!(state.index_count() as usize, small.indices.len());

    // The same garment again under a new revision (a new pose): same buffers, same counts.
    let generation = state.generation();
    assert_eq!(state.sync(device, queue, 3, &small), Ok(true));
    assert_eq!(state.generation(), generation);

    // A garment larger than any before: the buffers grow.
    let bigger = lattice(60, 0);
    assert_eq!(state.sync(device, queue, 4, &bigger), Ok(true));
    assert!(state.capacity() > capacity + links);
    assert!(state.buffer(Slot::Links).is_some(), "kept from before");

    // No tape so far (M4-T06b): no buffer for them. One tape around the first square: the
    // two buffers are made and nothing else, the counts being the same.
    assert!(state.buffer(Slot::Bands).is_none(), "no buffer of no bytes");
    assert!(state.buffer(Slot::BandVertices).is_none());
    let (generation, capacity) = (state.generation(), state.capacity());
    let mut taped = bigger.clone();
    taped.bands = vec![Band {
        first: 0,
        count: 4,
        rest0: 40.0,
        rest1: 40.0,
    }];
    taped.band_vertices = vec![0, 1, 62, 61];
    assert_eq!(state.sync(device, queue, 5, &taped), Ok(true));
    let bands = state.buffer(Slot::Bands).expect("the tapes").size();
    let loops = state
        .buffer(Slot::BandVertices)
        .expect("their loops")
        .size();
    assert_eq!((bands, loops), (16, 16));
    assert_eq!(
        state.capacity(),
        capacity + bands + loops,
        "nothing else made"
    );
    assert_ne!(state.generation(), generation, "buffers were made");
    // Without tapes again: the buffers stay, as those of the links do.
    assert_eq!(state.sync(device, queue, 6, &bigger), Ok(true));
    assert!(state.buffer(Slot::Bands).is_some(), "kept from before");

    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    assert!(state.encode_normals(&mut encoder, None));
    queue.submit([encoder.finish()]);
    device
        .poll(wgpu::PollType::wait_indefinitely())
        .expect("poll");
}

/// AC-T07: a garment packed with the lists of the contact gets its buffers, by the same rule
/// of the capacity, and the contact is on once it has a fabric; one packed without has none;
/// every revision starts with the contact off and empty lists. The hand reads the rows of
/// the contact whenever the garment has one, also when they come to a garment whose other
/// buffers stay, and when they are made anew for a larger one.
#[test]
fn the_contact_comes_with_the_lists_and_a_fabric() {
    let Some(gpu) = gpu_or_skip() else {
        return;
    };
    let (device, queue) = (&gpu.device, &gpu.queue);
    let mut state = ClothState::new(device);
    let plain = packed(6, Diagonals::Same);
    let mut touching = plain.clone();
    pack_touch(&mut PackWorkspace::new(), &mut touching).expect("the lists");

    assert_eq!(state.sync(device, queue, 1, &plain), Ok(true));
    assert!(!state.set_touch(queue, &plain, &Fabric::TELA), "no lists");
    assert!(!state.touches() && state.touch_refused().is_none());
    assert!(!state.hand_feels(), "no rows to read");
    let capacity = state.capacity();
    solve(&gpu, &mut state);
    let without = work(&gpu, &state, Work::Vel, plain.vertex_count());

    assert_eq!(state.sync(device, queue, 2, &touching), Ok(true));
    assert!(state.capacity() > capacity, "the buffers of the contact");
    assert!(state.touch_refused().is_none());
    assert!(!state.touches(), "off until it has a fabric");
    assert!(state.hand_feels(), "the rows came with the same vertices");
    solve(&gpu, &mut state);
    assert!(
        work(&gpu, &state, Work::Vel, plain.vertex_count()) == without,
        "off: the bytes of the garment without lists"
    );
    assert!(state.set_touch(queue, &touching, &Fabric::TELA));
    assert!(state.touches());
    let (generation, capacity) = (state.generation(), state.capacity());
    solve(&gpu, &mut state);
    state.stop_touch(queue);
    assert!(!state.touches());

    // The same garment again: the same buffers, off again.
    assert!(state.set_touch(queue, &touching, &Fabric::TELA));
    assert_eq!(state.sync(device, queue, 3, &touching), Ok(true));
    assert!(!state.touches());
    assert_eq!(
        (state.generation(), state.capacity()),
        (generation, capacity)
    );
    assert!(state.hand_feels());
    // And one without lists: no contact, the buffers kept.
    assert_eq!(state.sync(device, queue, 4, &plain), Ok(true));
    assert!(!state.set_touch(queue, &plain, &Fabric::TELA));
    assert_eq!(state.capacity(), capacity);
    assert!(!state.hand_feels(), "the rows are those of another garment");
    // A larger one with lists: every buffer anew, the rows among them.
    let mut larger = packed(9, Diagonals::Same);
    pack_touch(&mut PackWorkspace::new(), &mut larger).expect("the lists");
    assert_eq!(state.sync(device, queue, 5, &larger), Ok(true));
    assert!(state.capacity() > capacity);
    assert!(state.hand_feels());
    assert!(state.set_touch(queue, &larger, &Fabric::TELA));
    solve(&gpu, &mut state);
}

/// A lattice of `n × n` squares of the given diagonals packed as the application packs it.
fn packed(n: usize, diagonals: Diagonals) -> Garment {
    let sheet = Sheet::new(n, n, 10.0, diagonals);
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

/// The first `n` elements of a per-vertex buffer of the solver.
fn work(gpu: &Gpu, state: &ClothState, which: Work, n: usize) -> Vec<[f32; 4]> {
    let buffer = state.work(which).expect("a buffer of the solver");
    let all: Vec<[f32; 4]> = bytemuck::pod_collect_to_vec(&read(gpu, buffer));
    all[..n].to_vec()
}

/// One step of the solver through the state, waited for.
fn solve(gpu: &Gpu, state: &mut ClothState) {
    let passes = Passes {
        substeps: 15,
        link_passes: 1,
    };
    let mut encoder = gpu
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    assert!(state.encode_solve(&mut encoder, passes, None));
    assert!(state.encode_normals(&mut encoder, None));
    gpu.queue.submit([encoder.finish()]);
    gpu.device
        .poll(wgpu::PollType::wait_indefinitely())
        .expect("poll");
}

/// M4-T13: the state owns the velocities, the displacements and the scratch of the solver,
/// binds it with the garment and puts every new revision at rest.
#[test]
fn the_solver_starts_at_rest_at_every_revision() {
    let Some(gpu) = gpu_or_skip() else {
        return;
    };
    let (device, queue) = (&gpu.device, &gpu.queue);
    let mut state = ClothState::new(device);
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    let passes = Passes {
        substeps: 15,
        link_passes: 1,
    };
    assert!(
        !state.encode_solve(&mut encoder, passes, None),
        "nothing bound"
    );
    assert!(state.work(Work::Vel).is_none() && state.plan().is_none());

    let garment = packed(12, Diagonals::Same);
    let n = garment.vertex_count();
    assert_eq!(state.sync(device, queue, 1, &garment), Ok(true));
    for which in [Work::Vel, Work::Disp, Work::Delta] {
        let buffer = state.work(which).expect("made with the garment");
        assert_eq!(buffer.size(), (16 * n as u64).next_power_of_two());
    }
    let plan = *state.plan().expect("planned");
    assert_eq!(plan.colours() as usize, garment.tri_colors.len() - 1);
    assert!(
        work(&gpu, &state, Work::Vel, n)
            .iter()
            .all(|v| *v == [0.0; 4])
    );

    // A step: the garment falls.
    state.set_uniforms(queue, &Uniforms::new(&Fabric::TELA, &Settings::default()));
    solve(&gpu, &mut state);
    let falling = work(&gpu, &state, Work::Vel, n);
    assert!(falling.iter().all(|v| v[1] < -100.0), "{:?}", falling[0]);
    assert!(work(&gpu, &state, Work::Disp, n).iter().all(|d| d[1] < 0.0));

    // The same garment under a new revision ("Rimetti addosso"): the same buffers, at rest.
    let (generation, capacity) = (state.generation(), state.capacity());
    assert_eq!(state.sync(device, queue, 2, &garment), Ok(true));
    assert_eq!(
        (state.generation(), state.capacity()),
        (generation, capacity)
    );
    for which in [Work::Vel, Work::Disp, Work::Delta] {
        let zeroed = work(&gpu, &state, which, n);
        assert!(zeroed.iter().all(|v| *v == [0.0; 4]), "{which:?}");
    }
    solve(&gpu, &mut state);
    assert_eq!(
        work(&gpu, &state, Work::Vel, n),
        falling,
        "the same fall again"
    );

    // A smaller garment of other colours: the buffers stay, the dispatches are planned anew.
    let small = packed(5, Diagonals::Alternate);
    assert_ne!(small.tri_colors.len(), garment.tri_colors.len());
    assert_eq!(state.sync(device, queue, 3, &small), Ok(true));
    assert_eq!(state.capacity(), capacity, "nothing made");
    let plan = state.plan().expect("planned");
    assert_eq!(plan.colours() as usize, small.tri_colors.len() - 1);
    solve(&gpu, &mut state);
    let small_n = small.vertex_count();
    assert!(
        work(&gpu, &state, Work::Vel, small_n)
            .iter()
            .all(|v| v[1] < -100.0)
    );

    // A larger one: the buffers of the solver grow with the others.
    let large = packed(40, Diagonals::Same);
    assert_eq!(state.sync(device, queue, 4, &large), Ok(true));
    let size = state.work(Work::Delta).expect("grown").size();
    assert_eq!(size, (16 * large.vertex_count() as u64).next_power_of_two());
    solve(&gpu, &mut state);

    // A garment that fails empties the solver too.
    assert!(state.sync(device, queue, 5, &Garment::new()).is_err());
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    assert!(!state.encode_solve(&mut encoder, passes, None));
}

/// M8, "rigidezza": the hinges of a garment that is the one on the GPU but for how stiff
/// they are go on by themselves. The garment stays where it has fallen to, with its
/// velocities, and from then on it bends as the new hinges say: as the stiff garment put
/// there whole does.
#[test]
fn stiffer_hinges_are_written_over_and_the_garment_stays_where_it_is() {
    let Some(gpu) = gpu_or_skip() else {
        return;
    };
    let (device, queue) = (&gpu.device, &gpu.queue);
    // A sheet that starts in waves, so that its hinges have something to do.
    let mut soft = packed(12, Diagonals::Same);
    for p in &mut soft.positions {
        p[2] = 4.0 * (0.3 * p[0]).sin();
    }
    let n = soft.vertex_count();
    // A thousand times as stiff: some thirty times the weights.
    let mut stiff = soft.clone();
    for hinge in &mut stiff.hinges {
        hinge.k = hinge.k.map(|k| 32.0 * k);
    }
    assert!(stiff.same_but_stiffness(&soft) && stiff != soft);
    let uniforms = Uniforms::new(&Fabric::TELA, &Settings::default());
    let places = |state: &ClothState| {
        let buffer = state.buffer(Slot::Positions).expect("the positions");
        read(&gpu, buffer)[..16 * n].to_vec()
    };
    // One step of each garment put there whole.
    let after_a_step = |garment: &Garment| {
        let mut state = ClothState::new(device);
        assert_eq!(state.sync(device, queue, 1, garment), Ok(true));
        state.set_uniforms(queue, &uniforms);
        solve(&gpu, &mut state);
        places(&state)
    };
    let (as_soft, as_stiff) = (after_a_step(&soft), after_a_step(&stiff));
    assert_ne!(as_soft, as_stiff, "the hinges do something");

    let mut state = ClothState::new(device);
    assert!(!state.write_hinges(queue, &stiff), "no garment there");
    assert_eq!(state.sync(device, queue, 1, &soft), Ok(true));
    state.set_uniforms(queue, &uniforms);
    let (generation, revision) = (state.generation(), state.revision());
    assert!(state.write_hinges(queue, &stiff));
    assert_eq!(
        (state.generation(), state.revision()),
        (generation, revision)
    );
    assert_eq!(places(&state), soft.bytes().positions, "where it was");
    solve(&gpu, &mut state);
    assert_eq!(places(&state), as_stiff, "it bends as the stiff one");

    // Written while it falls: where it is and as fast as it goes, both kept.
    let (fallen, falling) = (places(&state), work(&gpu, &state, Work::Vel, n));
    assert!(state.write_hinges(queue, &soft));
    assert_eq!(places(&state), fallen);
    assert_eq!(work(&gpu, &state, Work::Vel, n), falling);

    // Another garment is not this one with other hinges.
    assert!(!state.write_hinges(queue, &packed(5, Diagonals::Same)));
}

/// M4-T16: the state binds the links of the garment with the rest, and a garment without
/// links is not sewn by those an earlier one left in the buffer.
#[test]
fn the_state_sews_the_garment_that_has_links_and_only_that() {
    let Some(gpu) = gpu_or_skip() else {
        return;
    };
    let (device, queue) = (&gpu.device, &gpu.queue);
    let n = 12;
    let unsewn = packed(n, Diagonals::Same);
    // The two bottom corners, 120 mm apart, asked to be at 100.
    let (left, right) = (0, n);
    let mut sewn = unsewn.clone();
    sewn.links = vec![Link {
        a: left as u32,
        b: right as u32,
        rest0: 120.0,
        rest1: 100.0,
    }];
    sewn.link_colors = vec![0, 1];
    sewn.link_source = vec![0];

    let mut state = ClothState::new(device);
    state.set_uniforms(queue, &Uniforms::new(&Fabric::TELA, &Settings::default()));
    // First without links: no buffer of them yet, nothing to sew.
    assert_eq!(state.sync(device, queue, 1, &unsewn), Ok(true));
    assert_eq!(state.plan().expect("planned").link_colours(), 0);
    solve(&gpu, &mut state);
    let free = work(&gpu, &state, Work::Disp, unsewn.vertex_count());

    // With the link: the corners are drawn together.
    assert_eq!(state.sync(device, queue, 2, &sewn), Ok(true));
    assert_eq!(state.plan().expect("planned").link_colours(), 1);
    solve(&gpu, &mut state);
    let drawn = work(&gpu, &state, Work::Disp, sewn.vertex_count());
    // The displacement of the last substep: the link gives back what the cloth took.
    let apart = |a: &[[f32; 4]], b: &[[f32; 4]]| {
        let pairs = a.iter().zip(b);
        pairs
            .flat_map(|(x, y)| (0..3).map(move |k| (x[k] - y[k]).abs()))
            .fold(0.0, f32::max)
    };
    let pull = apart(&drawn, &free);
    assert!(pull > 0.01, "not sewn: {pull} mm, {:?}", drawn[left]);

    // Without it again: the buffer of the links stays, the plan no longer reads it.
    assert_eq!(state.sync(device, queue, 3, &unsewn), Ok(true));
    solve(&gpu, &mut state);
    assert_eq!(
        work(&gpu, &state, Work::Disp, unsewn.vertex_count()),
        free,
        "sewn by the links of another garment"
    );
}

/// M4-T15: the state owns the texture of the field of the skin. A grid goes into it in
/// place; a texture is made only when the grid outgrows the one there; the field and the
/// garment come and go without each other.
#[test]
fn the_field_is_made_anew_only_when_the_grid_outgrows_its_texture() {
    let Some(gpu) = gpu_or_skip() else {
        return;
    };
    let (device, queue) = (&gpu.device, &gpu.queue);
    // A ball behind the upright lattice of `packed(6, ..)`, its skin 5 mm in front of the
    // middle of it: the collision throws the middle forwards, along +z, where nothing
    // else moves a flat sheet that falls.
    let ball = |radius: f32| {
        let shape = sdf_common::sphere(Vec3A::new(30.0, 30.0, 5.0 - radius), radius, 4);
        SdfGrid::build(&shape.pos, &shape.tris)
    };
    let (small, large) = (ball(50.0), ball(110.0));
    let texture_of = |grid: &SdfGrid| grid.dims().map(|n| n.next_multiple_of(FIELD_GROW_NODES));
    assert_ne!(texture_of(&small), texture_of(&large));
    let garment = packed(6, Diagonals::Same);
    let n = garment.vertex_count();
    let forwards = |state: &mut ClothState| {
        solve(&gpu, state);
        let vel = work(&gpu, state, Work::Vel, n);
        vel.iter().map(|v| v[2]).fold(0.0, f32::max)
    };

    // The field before any garment: a texture, nothing to bind yet.
    let mut state = ClothState::new(device);
    assert!(!state.collides() && state.field_size().is_none());
    assert_eq!(state.set_field(device, queue, &small), Ok(true));
    assert!(state.collides());
    assert_eq!(state.field_size(), Some(texture_of(&small)));
    state.set_uniforms(queue, &Uniforms::new(&Fabric::TELA, &Settings::default()));
    assert_eq!(state.sync(device, queue, 1, &garment), Ok(true));
    let thrown = forwards(&mut state);
    assert!(thrown > 1000.0, "the ball throws the middle out: {thrown}");

    // The same grid again, and the garment again: nothing made, the same step.
    let (generation, capacity) = (state.generation(), state.capacity());
    assert_eq!(state.set_field(device, queue, &small), Ok(false));
    assert_eq!(state.sync(device, queue, 2, &garment), Ok(true));
    assert_eq!(
        (state.generation(), state.capacity()),
        (generation, capacity)
    );
    assert_eq!(forwards(&mut state), thrown);

    // A grid without nodes takes the collision away and keeps the texture.
    assert_eq!(state.set_field(device, queue, &SdfGrid::new()), Ok(false));
    assert!(!state.collides());
    assert_eq!(state.field_size(), Some(texture_of(&small)));
    assert_eq!(state.sync(device, queue, 3, &garment), Ok(true));
    assert_eq!(forwards(&mut state), 0.0, "it only falls");

    // A larger grid: another texture, the garment left as it is, moving.
    assert_eq!(state.set_field(device, queue, &large), Ok(true));
    assert_eq!(state.field_size(), Some(texture_of(&large)));
    assert_eq!(state.generation(), generation, "the buffers stay");
    assert!(work(&gpu, &state, Work::Vel, n).iter().all(|v| v[1] < 0.0));
    assert_eq!(state.sync(device, queue, 4, &garment), Ok(true));
    assert!(forwards(&mut state) > 1000.0);

    // The small one again fits in the large texture: written in place, and it is the
    // small ball that is read, not what the texture holds past its grid.
    assert_eq!(state.set_field(device, queue, &small), Ok(false));
    assert_eq!(state.field_size(), Some(texture_of(&large)));
    assert_eq!(state.sync(device, queue, 5, &garment), Ok(true));
    assert_eq!(forwards(&mut state), thrown);

    // A garment that fails leaves the field; the next one collides.
    assert!(state.sync(device, queue, 6, &Garment::new()).is_err());
    assert_eq!(state.set_field(device, queue, &small), Ok(false));
    assert!(state.collides());
    assert_eq!(state.sync(device, queue, 7, &garment), Ok(true));
    assert_eq!(forwards(&mut state), thrown);
}

#[test]
fn a_garment_with_no_vertex_is_refused_and_empties_the_state() {
    let Some(gpu) = gpu_or_skip() else {
        return;
    };
    let (device, queue) = (&gpu.device, &gpu.queue);
    let mut state = ClothState::new(device);
    state
        .sync(device, queue, 1, &lattice(4, 0))
        .expect("on the GPU");
    let empty = Garment::new();
    assert!(matches!(
        state.sync(device, queue, 2, &empty),
        Err(StateError::Normals(_))
    ));
    assert!(state.draw().is_none());
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    assert!(!state.encode_normals(&mut encoder, None), "nothing bound");
}

#[test]
fn the_limits_of_webgpu_are_enough_and_fewer_storage_buffers_are_not() {
    assert!(check_limits(&wgpu::Limits::default()).is_ok());
    assert!(storage_buffers_needed() <= 8);
    let short = wgpu::Limits {
        max_storage_buffers_per_shader_stage: storage_buffers_needed() - 1,
        ..wgpu::Limits::default()
    };
    let e = check_limits(&short).expect_err("short");
    assert_eq!(e.limit, "max_storage_buffers_per_shader_stage");
    assert!(check_limits(&wgpu::Limits::downlevel_webgl2_defaults()).is_err());
    // The field of the skin: a 3D texture as large as a grid may be (M4-T15).
    let flat = wgpu::Limits {
        max_texture_dimension_3d: mou_sim::sdf::MAX_DIM - 1,
        ..wgpu::Limits::default()
    };
    let e = check_limits(&flat).expect_err("flat");
    assert_eq!(e.limit, "max_texture_dimension_3d");
}
