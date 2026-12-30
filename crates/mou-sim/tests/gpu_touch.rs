//! The contact of cloth on cloth on the GPU (AC-T06) against the oracle on the CPU
//! (`mou_sim::touch` with `TouchTuning::GPU`), which is its specification, on the scenes of
//! the plan (two sheets stacked, a sheet on a slope, a strip folded in a U, the book) and
//! on the two ridges that cross: the pass alone from the same lists; ten substeps with the
//! lists made again, within [`POSITION_TOL_MM`]; the same bytes at every run; and off, the
//! bytes of the solver without it.
//!
//! No scene has a skin here (the skin is in `tests/gpu_collide.rs`): what lay on the floor
//! is pinned and holds what lies on it.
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
#[allow(dead_code)]
mod sdf_common;
mod touch_common;
#[path = "gpu_common/touching.rs"]
mod touching;

use std::sync::OnceLock;

use glam::Vec3;
use gpu_common::{FieldSet, Gpu, SolverSet, gpu_or_skip, read};
use mou_sim::cpu::{CLOTH_THICKNESS_MM, Fabric, NoCollider, SKIN_PASSES, State, Uniforms, substep};
use mou_sim::gpu::grab::Grab;
use mou_sim::gpu::solver::{Grabbing, Passes, Solver, TOUCH_AGE_NEW, Touching};
use mou_sim::gpu::touch::Touch;
use mou_sim::sdf::SdfGrid;
use mou_sim::touch::{
    PUSH_PER_MM, Pass, TOUCH_BACK, TOUCH_LOAD_KEEP, TOUCH_LOAD_KEPT_MOST, TOUCH_NONE,
    TOUCH_REFRESH_GPU, TOUCH_SLOTS, TOUCH_THICKNESS_MM, TouchTuning, substep_seen, substep_tuned,
};
use touch_common::stacked;
use touching::{Case, TouchSet, cases, edge_rows, on_gpu, product, step, upload};

/// How far a coordinate of a vertex of the GPU may be from that of the CPU after
/// [`SUBSTEPS`] substeps, mm (plan of the contact, T06; the same as the solver without it,
/// `tests/gpu_solver.rs`).
const POSITION_TOL_MM: f32 = 1e-3;

/// Substeps compared (plan of the contact, T06).
const SUBSTEPS: u32 = 10;

/// The same for one pass of the contact from the same state and the same lists, mm: three
/// units in the last place of a coordinate 150 mm from the origin, which is how large the
/// scenes are.
const PASS_TOL_MM: f32 = 5e-5;

/// The contact has to move something for a comparison to mean anything: at least this
/// many times the tolerance.
const MOVED_TIMES_TOL: f32 = 10.0;

/// Substeps of the relay the memory of the load has to outlast (D184): two contacts that
/// take turns come back every 13.
const RELAY_SUBSTEPS: u32 = 13;

/// What has to be left after [`RELAY_SUBSTEPS`] of a load of two contacts or more, in
/// contacts. At a memory of 0.9 a substep, where the fold of D184 rests, 0.51 is left; at
/// 0.5, where it trembles for ever, 0.0002.
const RELAY_LOAD_LEFT: f32 = 0.5;

fn gpu() -> Option<&'static (Gpu, Solver, Touch)> {
    static GPU: OnceLock<Option<(Gpu, Solver, Touch)>> = OnceLock::new();
    GPU.get_or_init(|| {
        let gpu = gpu_or_skip()?;
        let solver = Solver::new(&gpu.device);
        let touch = Touch::new(&gpu.device);
        Some((gpu, solver, touch))
    })
    .as_ref()
}

fn widest(a: &[[f32; 4]], b: impl Iterator<Item = [f32; 4]>) -> f32 {
    a.iter()
        .zip(b)
        .flat_map(|(x, y)| (0..3).map(move |k| (x[k] - y[k]).abs()))
        .fold(0.0, f32::max)
}

fn arrays(values: &[glam::Vec4]) -> impl Iterator<Item = [f32; 4]> + '_ {
    values.iter().map(glam::Vec4::to_array)
}

/// Rows of two lists that are not the same entries with the same sides in the same order.
fn rows_that_differ(a: &[u32], b: &[u32]) -> usize {
    assert_eq!(a.len(), b.len());
    a.chunks(TOUCH_SLOTS)
        .zip(b.chunks(TOUCH_SLOTS))
        .filter(|(x, y)| x != y)
        .count()
}

/// Whether two lists hold the same triangles or edges in the same places, whatever the
/// sides.
fn same_entries(a: &[u32], b: &[u32]) -> bool {
    let entry = |e: &u32| {
        if *e == TOUCH_NONE {
            *e
        } else {
            *e & !TOUCH_BACK
        }
    };
    a.len() == b.len() && a.iter().map(entry).eq(b.iter().map(entry))
}

/// Rows whose sides may differ from the oracle's after a pass, in a hundred: the side of
/// two edges side by side in one flat sheet is the sign of a number that is zero but for
/// its rounding, and the passes of a substep round as the backend does (see
/// `mou_sim::gpu::touch`, "Numbers"). Measured: 2 rows of edges in 617 on the stacked
/// sheets, none on the other scenes, none of vertices anywhere.
const SIDES_PER_CENT: usize = 1;

/// `SUBSTEPS` substeps of the oracle from the state and the lists of `case`, without a
/// skin, the lists made again before the first: what `Solver::encode_touching` records.
/// With `contact` off, the solver alone.
fn cpu_run(case: &mut Case, contact: bool) -> State {
    let fabric = Fabric::TELA;
    let u = Uniforms::new(&fabric, &case.settings);
    let mut state = case.state.clone();
    let mut age = TOUCH_AGE_NEW;
    // As the GPU starts, from lists and no pass.
    case.rig.near.forget_loads();
    for _ in 0..SUBSTEPS {
        if !contact {
            substep(
                &mut state,
                &case.rig.buffers.view(),
                &u,
                case.settings.scheme,
                &NoCollider,
            );
            continue;
        }
        if age >= TOUCH_REFRESH_GPU {
            case.rig.refresh(&state);
            age = 0;
        }
        substep_tuned(
            &mut state,
            &case.rig.buffers.view(),
            &u,
            case.settings.scheme,
            &NoCollider,
            &mut case.rig.near,
            (&case.rig.uniforms, &case.rig.tuning),
        );
        age += 1;
    }
    assert!(state.is_finite(), "{}: not a number", case.name);
    state
}

/// The buffers of `case` ready for a step: its state, its lists, nothing scattered, the
/// uniforms of its settings.
fn ready(gpu: &Gpu, case: &Case) -> (SolverSet, TouchSet) {
    let (set, touch_set) = on_gpu(gpu, case, None);
    restart(gpu, case, &set, &touch_set);
    set.set_uniforms(gpu, &Uniforms::new(&Fabric::TELA, &case.settings));
    (set, touch_set)
}

/// The state and the lists of `case` again.
fn restart(gpu: &Gpu, case: &Case, set: &SolverSet, touch_set: &TouchSet) {
    upload(gpu, set, &case.state);
    touch_set.clear(gpu, set);
    touch_set.set_lists(gpu, case.rig.near.rows(), &edge_rows(&case.rig));
}

/// The three dispatches of the contact alone, from the state the oracle has in the middle
/// of a substep (after the tapes) and from its lists: the positions and the displacements
/// are those of `touch_tuned`, the lists hold the same entries with the same sides but for
/// a few that hang on the last bit, and nothing scattered is left.
#[test]
fn the_pass_alone_is_that_of_the_oracle() {
    let Some((gpu, _, touch)) = gpu() else { return };
    let fabric = Fabric::TELA;
    for mut case in cases() {
        // The first substep of the oracle whose contact moves something (the ridges meet
        // in the third), kept before and after its contact, with the lists it starts from.
        let u = Uniforms::new(&fabric, &case.settings);
        let mut state = case.state.clone();
        let mut found = None;
        for k in 0..SUBSTEPS {
            if k == 0 {
                case.rig.refresh(&state);
            }
            let lists = (
                case.rig.near.rows().to_vec(),
                edge_rows(&case.rig),
                case.rig.near.loads().to_vec(),
            );
            let (mut before, mut after) = (None, None);
            substep_seen(
                &mut state,
                &case.rig.buffers.view(),
                &u,
                case.settings.scheme,
                &NoCollider,
                &mut case.rig.near,
                (&case.rig.uniforms, &case.rig.tuning),
                &mut |pass, state, _| match pass {
                    Pass::Bands => before = Some(state.clone()),
                    Pass::Touch => after = Some(state.clone()),
                    _ => {}
                },
            );
            let (before, after) = (before.expect("the tapes"), after.expect("the contact"));
            let moved = widest(bytemuck::cast_slice(&before.pos), arrays(&after.pos));
            if moved > MOVED_TIMES_TOL * PASS_TOL_MM {
                found = Some((lists, before, after));
                break;
            }
        }
        let Some((lists, before, after)) = found else {
            panic!("{}: nothing touches in {SUBSTEPS} substeps", case.name);
        };

        let (set, touch_set) = on_gpu(gpu, &case, None);
        upload(gpu, &set, &before);
        touch_set.clear(gpu, &set);
        touch_set.set_lists(gpu, &lists.0, &lists.1);
        touch_set.set_loads(gpu, &lists.2);
        let bindings = touch_set.bind(gpu, touch, &set);
        touch_set.run(gpu, touch, &bindings, false);
        let pos = set.read(gpu, &set.positions);
        let disp = set.read(gpu, &set.disp);
        let (near, edge_near) = touch_set.lists(gpu);

        let moved = widest(bytemuck::cast_slice(&before.pos), arrays(&after.pos));
        let gap = widest(&pos, arrays(&after.pos));
        let gap_disp = widest(&disp, arrays(&after.disp));
        let (rows, edges) = (
            rows_that_differ(&near, case.rig.near.rows()),
            rows_that_differ(&edge_near, &edge_rows(&case.rig)),
        );
        println!(
            "{}: the pass moves {moved:.4} mm at most; GPU against CPU {gap:.2e} mm \
             (displacements {gap_disp:.2e}); rows that differ after it: {rows} of vertices, \
             {edges} of {} of edges",
            case.name,
            edge_near.len() / TOUCH_SLOTS
        );
        assert!(gap <= PASS_TOL_MM, "{}: positions {gap} mm", case.name);
        assert!(gap_disp <= PASS_TOL_MM, "{}: displacements", case.name);
        assert!(
            same_entries(&near, case.rig.near.rows())
                && same_entries(&edge_near, &edge_rows(&case.rig)),
            "{}: a pass changed who is in a row",
            case.name
        );
        assert_eq!(rows, 0, "{}: sides of the vertices", case.name);
        assert!(
            100 * edges <= SIDES_PER_CENT * (edge_near.len() / TOUCH_SLOTS),
            "{}: sides of {edges} rows of edges",
            case.name
        );
        assert!(
            touch_set.pushes(gpu).iter().all(|p| p[..7] == [0; 7]),
            "{}: something scattered is left",
            case.name
        );
        // A pinned vertex is where it was, to the bit.
        for (v, p) in before.pos.iter().enumerate() {
            if p.w <= 0.0 {
                assert_eq!(pos[v], p.to_array(), "{}: pinned {v} moved", case.name);
            }
        }
    }
}

/// The shader remembers the contacts that leave (D184): on two sheets with nothing in their
/// lists, a load comes down every pass by [`TOUCH_LOAD_KEEP`], from
/// [`TOUCH_LOAD_KEPT_MOST`] at most, and enough of it outlasts the relay of two contacts.
/// The last does not read the constants, so it holds them too, not only the shader to them.
#[test]
fn a_load_with_no_contact_outlasts_the_relay() {
    let Some((gpu, _, touch)) = gpu() else { return };
    let apart = TOUCH_THICKNESS_MM + 3.0;
    let mut rig = stacked(CLOTH_THICKNESS_MM, apart, &Fabric::TELA).with_edges();
    rig.tuning = TouchTuning::GPU;
    let case = Case {
        name: "nothing near",
        state: rig.state(),
        rig,
        settings: product(),
    };
    // Empty lists: no contact, whatever is there.
    let (set, touch_set) = on_gpu(gpu, &case, None);
    // None, one, two and a deep one, in turn.
    let start: Vec<f32> = [0.0, 1.0, 2.0, 5.0]
        .into_iter()
        .cycle()
        .take(case.state.len())
        .collect();
    touch_set.set_loads(gpu, &start);
    let bindings = touch_set.bind(gpu, touch, &set);

    let mut before = start.clone();
    for pass in 1..=RELAY_SUBSTEPS {
        touch_set.run(gpu, touch, &bindings, false);
        let now: Vec<f32> = touch_set
            .pushes(gpu)
            .iter()
            .take(start.len())
            .map(|p| p[7] as f32 / PUSH_PER_MM)
            .collect();
        for (v, (now, was)) in now.iter().zip(&before).enumerate() {
            let kept = (was * TOUCH_LOAD_KEEP).min(TOUCH_LOAD_KEPT_MOST);
            assert!(
                (now - kept).abs() <= 1.0 / PUSH_PER_MM,
                "pass {pass}, vertex {v}: a load of {was} became {now}, not {kept}"
            );
        }
        before = now;
    }
    for (left, start) in before.iter().zip(&start) {
        assert!(
            *start < 2.0 || *left > RELAY_LOAD_LEFT,
            "of a load of {start} only {left} is left after {RELAY_SUBSTEPS} substeps"
        );
    }
}

/// Ten substeps with the contact, the lists made again before the first: the GPU is where
/// the oracle is within the tolerance, on every scene; and the contact is what holds the
/// layers there, by many times the tolerance.
#[test]
fn ten_substeps_are_those_of_the_oracle() {
    let Some((gpu, solver, touch)) = gpu() else {
        return;
    };
    for mut case in cases() {
        let (set, touch_set) = ready(gpu, &case);
        let bindings = set.bind(gpu, solver);
        let touch_bindings = touch_set.bind(gpu, touch, &set);
        let passes = Passes {
            substeps: SUBSTEPS,
            link_passes: 1,
        };
        let mut age = TOUCH_AGE_NEW;
        step(
            gpu,
            (solver, &bindings, &set),
            (touch, &touch_bindings),
            passes,
            TOUCH_REFRESH_GPU,
            &mut age,
        );
        assert_eq!(age, SUBSTEPS, "the age of the lists");
        let pos = set.read(gpu, &set.positions);
        let vel = set.read(gpu, &set.vel);
        let (near, edge_near) = touch_set.lists(gpu);

        let without = cpu_run(&mut case, false);
        let state = cpu_run(&mut case, true);
        let held = widest(bytemuck::cast_slice(&without.pos), arrays(&state.pos));
        let gap = widest(&pos, arrays(&state.pos));
        let gap_vel = widest(&vel, arrays(&state.vel));
        let entries = near.iter().filter(|&&e| e != TOUCH_NONE).count();
        println!(
            "{}: after {SUBSTEPS} substeps the contact holds {held:.4} mm; GPU against CPU \
             {gap:.2e} mm, {gap_vel:.2e} mm/s; {entries} entries, rows that differ: {} of \
             vertices, {} of edges",
            case.name,
            rows_that_differ(&near, case.rig.near.rows()),
            rows_that_differ(&edge_near, &edge_rows(&case.rig)),
        );
        assert!(
            held > MOVED_TIMES_TOL * POSITION_TOL_MM,
            "{}: the contact holds nothing",
            case.name
        );
        assert!(gap <= POSITION_TOL_MM, "{}: positions {gap} mm", case.name);
    }
}

/// Ten runs of ten substeps from the same state and the same lists give the same bytes:
/// positions, velocities and lists. What the contacts scatter is summed in integers, so
/// the order of the invocations is in nothing (AC-D7).
#[test]
fn ten_runs_give_the_same_bytes() {
    let Some((gpu, solver, touch)) = gpu() else {
        return;
    };
    for case in cases() {
        let (set, touch_set) = ready(gpu, &case);
        let bindings = set.bind(gpu, solver);
        let passes = Passes {
            substeps: SUBSTEPS,
            link_passes: 1,
        };
        let mut first = None;
        for run in 0..10 {
            restart(gpu, &case, &set, &touch_set);
            // The bindings remember where the garment was when they last made the lists,
            // which is part of the state: a run from given lists has bindings of its own.
            let touch_bindings = touch_set.bind(gpu, touch, &set);
            // Lists four substeps old: the sixth substep makes them again, since the
            // bindings have never seen the garment.
            let mut age = 4;
            step(
                gpu,
                (solver, &bindings, &set),
                (touch, &touch_bindings),
                passes,
                TOUCH_REFRESH_GPU,
                &mut age,
            );
            let bytes = [
                read(gpu, &set.positions),
                read(gpu, &set.vel),
                read(gpu, &touch_set.near),
                read(gpu, &touch_set.edge_near),
                read(gpu, &touch_set.push),
            ];
            match &first {
                None => first = Some(bytes),
                Some(first) => assert!(*first == bytes, "{}: run {run} differs", case.name),
            }
        }
    }
}

/// With the contact off the step is the one of the solver without it, to the byte, and
/// nothing of the contact is read or written: the lists and the table stay as they were.
#[test]
fn off_is_the_solver_without_it() {
    let Some((gpu, solver, touch)) = gpu() else {
        return;
    };
    for case in cases() {
        let (set, touch_set) = ready(gpu, &case);
        let bindings = set.bind(gpu, solver);
        let touch_bindings = touch_set.bind(gpu, touch, &set);
        let passes = Passes {
            substeps: SUBSTEPS,
            link_passes: 1,
        };
        let lists = touch_set.lists(gpu);
        set.step(gpu, solver, &bindings, passes, None);
        let today = [read(gpu, &set.positions), read(gpu, &set.vel)];

        restart(gpu, &case, &set, &touch_set);
        let mut age = TOUCH_AGE_NEW;
        step(
            gpu,
            (solver, &bindings, &set),
            (touch, &touch_bindings),
            passes,
            0,
            &mut age,
        );
        assert_eq!(age, TOUCH_AGE_NEW, "off, the lists do not age");
        let off = [read(gpu, &set.positions), read(gpu, &set.vel)];
        assert!(today == off, "{}: off differs", case.name);
        assert!(lists == touch_set.lists(gpu), "{}: the lists", case.name);
    }
}

/// The shader `name` of the crate.
fn shader(name: &str) -> &'static str {
    match name {
        "collide" => include_str!("../src/shaders/collide.wgsl"),
        "finish" => include_str!("../src/shaders/finish.wgsl"),
        "apply_touch" => include_str!("../src/shaders/apply_touch.wgsl"),
        "items" => include_str!("../src/shaders/touch_items.wgsl"),
        _ => include_str!("../src/shaders/touch_edges.wgsl"),
    }
}

/// What two shaders have in common is written in both, word for word: the skin of
/// `collide.wgsl` and the constants of `apply_touch.wgsl` in `finish.wgsl`, and the size of the
/// cells of the edges in the two shaders that use it.
#[test]
fn what_two_shaders_share_is_the_same_text() {
    let between = |name: &str, from: &str, to: &str| {
        let text = shader(name);
        let start = text.find(from).expect("the start");
        let len = text[start..].find(to).expect("the end");
        &text[start..start + len]
    };
    let entry = "// `gpu::solver::WORKGROUP_SIZE`.";
    for (name, from, to) in [
        ("collide", "// `cpu::LENGTH_FLOOR_MM`.", entry),
        ("apply_touch", "// `touch::PUSH_PER_MM`.", entry),
    ] {
        let shared = between(name, from, to);
        assert!(shared.len() > 200, "{name}: {shared}");
        assert!(shader("finish").contains(shared), "{name} and finish");
    }
    let passes = format!("const SKIN_PASSES: u32 = {SKIN_PASSES}u;");
    assert!(shader("finish").contains(&passes));
    let split = |name| between(name, "const CELL_SPLIT", ";").rsplit(' ').next();
    assert_eq!(split("items"), Some("2.0"));
    assert_eq!(split("touch_edges"), Some("2"));
}

/// The end of a substep in one dispatch is that of the five it stands for, to the byte: with
/// nothing in the hand and with a hand that holds nothing, which runs them one by one. A ball
/// pushes into every scene, so that the skin, the contact and the speed all have their part.
///
/// The bytes are those of Metal, where it was measured. A backend may join a product and a sum in one
/// shader and not in the other, and thirty substeps of contact make much of a last bit: no
/// tolerance would say anything there, and the test does not run.
#[test]
fn the_end_of_a_substep_in_one_dispatch_is_that_of_the_five() {
    let Some((gpu, solver, touch)) = gpu() else {
        return;
    };
    if gpu.backend != wgpu::Backend::Metal {
        eprintln!("note: the same bytes are asked of Metal only; not checked here");
        return;
    }
    let grab = Grab::new(&gpu.device);
    let passes = Passes {
        substeps: 30,
        link_passes: 1,
    };
    for case in cases() {
        let (mut set, touch_set) = ready(gpu, &case);
        // Ten millimetres of it past the vertex nearest the middle of those that move.
        let free: Vec<Vec3> = (case.state.pos.iter())
            .filter(|p| p.w > 0.0)
            .map(|p| p.truncate())
            .collect();
        let middle = free.iter().sum::<Vec3>() / free.len() as f32;
        let near = (free.iter())
            .min_by(|a, b| a.distance(middle).total_cmp(&b.distance(middle)))
            .copied()
            .expect("a vertex");
        let ball = sdf_common::sphere((near - Vec3::Y * 50.0).into(), 60.0, 3);
        let grid = SdfGrid::build(&ball.pos, &ball.tris);
        let run = |set: &SolverSet, held: bool| {
            restart(gpu, &case, set, &touch_set);
            let bindings = set.bind(gpu, solver);
            let touch_bindings = touch_set.bind(gpu, touch, set);
            let hand = grab.bind(
                &gpu.device,
                &set.positions,
                [&set.disp, &set.delta],
                &set.indices,
                Some(&touch_set.near),
                set.vertex_count,
                touch_bindings.counts().triangles,
            );
            let mut age = TOUCH_AGE_NEW;
            let mut encoder = gpu
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
            solver.encode_grabbing(
                &mut encoder,
                &bindings,
                &set.plan,
                passes,
                Some(Touching {
                    touch,
                    bindings: &touch_bindings,
                    refresh: TOUCH_REFRESH_GPU,
                    age: &mut age,
                }),
                held.then_some(Grabbing {
                    grab: &grab,
                    bindings: &hand,
                    seize: false,
                }),
                None,
            );
            gpu.queue.submit([encoder.finish()]);
            [
                &set.positions,
                &set.vel,
                &set.disp,
                &set.delta,
                &touch_set.push,
                &touch_set.near,
                &touch_set.edge_near,
            ]
            .map(|buffer| read(gpu, buffer))
        };
        let without = run(&set, false);
        set.field = Some(FieldSet::of(gpu, &grid));
        let (one, five) = (run(&set, false), run(&set, true));
        assert!(without[0] != one[0], "{}: the ball is not there", case.name);
        for (k, (one, five)) in one.iter().zip(&five).enumerate() {
            assert!(one == five, "{}: buffer {k} differs", case.name);
        }
    }
}
