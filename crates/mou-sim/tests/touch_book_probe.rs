//! The "book" of the tests of the contact as a probe (AC-T03c, rules C0 and C1): the two
//! pages with the contact of the edges, lever by lever, with what every pass does to the
//! vertices that stay awake. It asserts nothing and is not part of the checks:
//!
//! `BOOK_RUNS="v3 v3/welded" BOOK_TRACE=1 cargo test -p mou-sim --release --test
//! touch_book_probe -- --ignored --nocapture`
//!
//! `BOOK_WATCH="33,66"` traces those vertices instead of the ones awake the longest.
//! A run is `v2` or `v3` and its levers after `/`: `stick<g>`, `welded`, `graded<mm>`,
//! `fade` or `fade<part>`, `trial`, `ends` (AC-T03d), `gpu` (the contact of the product),
//! `r<n>` (refresh, 10 if not said), `erings<n>`, `bend<n>` (the bending of the cloth,
//! g·mm²/s², that of Tela if not said), `sub<n>` (substeps, 30 if not said). Rule C1 reads the line
//! `BOOK`: at rest is the criterion of `with_the_reaction_the_book_comes_to_rest` (no
//! vertex at 5 mm/s after 5 s, never crossed, never under 0.9 thicknesses).

#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]

mod cpu_common;
mod touch_common;

use std::fmt::Write as _;

use cpu_common::top_speed;
use mou_sim::cpu::{Csr, Fabric, NoCollider, Settings, State, Uniforms};
use mou_sim::touch::{self, EDGE_FADE, EDGE_RINGS, TOUCH_THICKNESS_MM, TouchTuning};
use mou_sim::touch_trace::Trace;
use touch_common::{Rig, book};

/// Substeps of a step, as the product.
const SUBSTEPS: u32 = 30;
/// Steps of the growth: 1.5 s.
const GROW_STEPS: usize = 90;
/// Steps of the criterion of rest: 5 s.
const REST_STEPS: usize = 300;
/// At rest nothing moves faster, mm/s.
const REST_MM_S: f32 = 5.0;
/// A vertex is awake at this speed at the end of a step, mm/s (D81).
const AWAKE_MM_S: f32 = 10.0;
/// Steps over which the awake vertices are counted, before the trace.
const WATCH_STEPS: usize = 60;
/// Vertices traced, the most awake first.
const TRACED: usize = 3;
/// Substeps traced: two steps; the last 8 are written pass by pass.
const TRACE_SUBSTEPS: u32 = 60;

/// One run of the book: a variant and its levers.
struct Run {
    name: String,
    tuning: TouchTuning,
    edges: bool,
    edge_rings: u32,
    refresh: u32,
    fabric: Fabric,
    substeps: u32,
}

impl Run {
    fn parse(said: &str) -> Self {
        let mut levers = said.split('/');
        let variant = levers.next().expect("a variant");
        let edges = match variant {
            "v2" => false,
            "v3" => true,
            other => panic!("{other}: v2 or v3"),
        };
        let mut run = Self {
            name: said.to_owned(),
            tuning: TouchTuning {
                reaction: true,
                edges,
                ..TouchTuning::OFF
            },
            edges,
            edge_rings: EDGE_RINGS,
            refresh: 10,
            fabric: Fabric::TELA,
            substeps: SUBSTEPS,
        };
        for lever in levers {
            let number = |prefix: &str| -> f32 {
                lever[prefix.len()..]
                    .parse()
                    .unwrap_or_else(|_| panic!("{lever}: a number after {prefix}"))
            };
            if lever.starts_with("stick") {
                run.tuning.stick = number("stick");
            } else if lever.starts_with("erings") {
                run.edge_rings = number("erings") as u32;
            } else if lever.starts_with("graded") {
                run.tuning.graded = Some(number("graded"));
            } else if lever == "welded" {
                run.tuning.welded = true;
            } else if lever == "fade" {
                run.tuning.fade = EDGE_FADE;
            } else if lever.starts_with("fade") {
                run.tuning.fade = number("fade");
            } else if lever == "trial" {
                run.tuning.trial = true;
            } else if lever == "ends" {
                run.tuning.ends = true;
            } else if lever == "gpu" {
                run.tuning = TouchTuning::GPU;
            } else if lever.starts_with("bend") {
                run.fabric.bend = number("bend");
            } else if lever.starts_with("sub") {
                run.substeps = number("sub") as u32;
            } else if lever.starts_with('r') {
                run.refresh = number("r") as u32;
            } else {
                panic!(
                    "{lever}: stick<g>, welded, graded<mm>, fade, trial, ends, gpu, r<n>, erings<n>, \
                     bend<n> or sub<n>"
                );
            }
        }
        run
    }
}

/// The step of [`mou_sim::touch::step`] written out, so that a substep can be watched:
/// the same calls in the same order. `age` is the count of substeps since the last
/// refresh, `u32::MAX` before the first.
fn step_seen(
    rig: &mut Rig,
    state: &mut State,
    settings: &Settings,
    run: &Run,
    age: &mut u32,
    mut trace: Option<&mut Trace>,
) {
    let uniforms = Uniforms::new(&run.fabric, settings);
    let cloth = rig.buffers.view();
    let skip = Csr {
        offsets: &rig.skip_offsets,
        entries: &rig.skip_entries,
    };
    for _ in 0..settings.substeps {
        if *age >= run.refresh {
            touch::refresh_tuned(
                &mut rig.near,
                state,
                &cloth,
                skip,
                &rig.uniforms,
                &run.tuning,
            );
            *age = 0;
        }
        if let Some(trace) = trace.as_deref_mut() {
            trace.begin(state);
        }
        touch::substep_seen(
            state,
            &cloth,
            &uniforms,
            settings.scheme,
            &NoCollider,
            &mut rig.near,
            (&rig.uniforms, &run.tuning),
            &mut |pass, state, near| {
                if let Some(trace) = trace.as_deref_mut() {
                    trace.see(pass, state, near);
                }
            },
        );
        *age = age.saturating_add(1);
    }
}

fn settings_at(step: usize, substeps: u32) -> Settings {
    let grown = (step as f32 / GROW_STEPS as f32).min(1.0);
    Settings {
        substeps,
        growth: grown,
        ramp: grown,
        ..Settings::default()
    }
}

/// The book as `run` has it, before the first step.
fn start(run: &Run) -> (Rig, State) {
    let (mut rig, state) = book(&run.fabric);
    rig.tuning = run.tuning;
    if run.edges {
        rig.near
            .watch_edges(&rig.buffers.view(), &rig.weld, run.edge_rings);
    }
    rig.near.weld(&rig.weld);
    (rig, state)
}

/// The book under `run` for `steps` steps: the line `BOOK`, and for every vertex the
/// steps it was awake in, of the [`WATCH_STEPS`] before the 5 s of the criterion.
fn fall(run: &Run, steps: usize) -> (String, Vec<u32>) {
    let (mut rig, mut state) = start(run);
    let n = state.len();
    let mut age = u32::MAX;
    let (mut crossed, mut least) = (0_u32, f32::MAX);
    let mut speeds = String::new();
    let mut at_rest = f32::MAX;
    let mut awake = vec![0_u32; n];
    for step in 1..=steps {
        step_seen(
            &mut rig,
            &mut state,
            &settings_at(step, run.substeps),
            run,
            &mut age,
            None,
        );
        assert!(
            state.is_finite(),
            "{}: not a number at step {step}",
            run.name
        );
        if step % 5 == 0 {
            crossed = crossed.max(rig.crossings(&state));
            least = least.min(rig.free_gap(&state));
        }
        if step > REST_STEPS - WATCH_STEPS && step <= REST_STEPS {
            for (count, vel) in awake.iter_mut().zip(&state.vel) {
                *count += u32::from(vel.truncate().length() >= AWAKE_MM_S);
            }
        }
        if step % 100 == 0 {
            let mean = state.vel.iter().map(|v| v.truncate().length()).sum::<f32>() / n as f32;
            write!(speeds, " {mean:.1}/{:.1}", top_speed(&state)).expect("a string");
        }
        if step == REST_STEPS {
            at_rest = top_speed(&state);
        }
    }
    let rests = at_rest < REST_MM_S && crossed == 0 && least >= 0.9 * TOUCH_THICKNESS_MM;
    let said = format!(
        "BOOK {}: C1 {} | {at_rest:.2} mm/s at 5 s | crossed {crossed} at most | least gap \
         {least:.3} mm | mean/top speed every 100 steps:{speeds} | {} vertices awake in the \
         last {WATCH_STEPS} steps before 5 s\n",
        run.name,
        if rests { "at rest" } else { "NOT at rest" },
        awake.iter().filter(|&&count| count > 0).count(),
    );
    (said, awake)
}

/// The run again to 5 s, then two steps watched pass by pass: the vertices awake the
/// longest (`awake`, from [`fall`]), or those of `BOOK_WATCH`.
fn traced(run: &Run, awake: &[u32]) -> String {
    let (mut rig, mut state) = start(run);
    rig.near.watch_parts();
    let n = state.len();
    let mut age = u32::MAX;
    for step in 1..=REST_STEPS {
        step_seen(
            &mut rig,
            &mut state,
            &settings_at(step, run.substeps),
            run,
            &mut age,
            None,
        );
    }
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by_key(|&v| (std::cmp::Reverse(awake[v]), v));
    // One vertex of a welded class is enough: the trace brings the class.
    let mut most: Vec<usize> = Vec::new();
    for v in order {
        if awake[v] > 0 && !most.iter().any(|&m| rig.weld[m] == rig.weld[v]) {
            most.push(v);
        }
        if most.len() == TRACED {
            break;
        }
    }
    if let Ok(asked) = std::env::var("BOOK_WATCH") {
        most = asked
            .split(',')
            .map(|v| v.trim().parse().expect("BOOK_WATCH: vertices"))
            .collect();
    }
    let mut said = String::new();
    for &v in &most {
        let p = state.pos[v];
        writeln!(
            said,
            "    v{v}: awake {} of {WATCH_STEPS} steps, at ({:+.1}, {:+.1}, {:+.1}), sheet {}",
            awake[v],
            p.x,
            p.y,
            p.z,
            usize::from(v >= n / 2),
        )
        .expect("a string");
    }
    let mut trace = Trace::new(&most, &rig.weld, rig.uniforms.thickness);
    for step in 1..=(TRACE_SUBSTEPS / SUBSTEPS) as usize {
        step_seen(
            &mut rig,
            &mut state,
            &settings_at(REST_STEPS + step, run.substeps),
            run,
            &mut age,
            Some(&mut trace),
        );
    }
    said.push_str(&trace.said(&state, &rig.buffers.view(), &rig.near, 8));
    said
}

#[test]
#[ignore = "a probe: it prints and asserts nothing"]
fn book_probe() {
    let runs = std::env::var("BOOK_RUNS").unwrap_or_else(|_| "v2 v3 v3/stick1".to_owned());
    let trace = std::env::var_os("BOOK_TRACE").is_some();
    let steps = std::env::var("BOOK_STEPS").map_or(600, |said| said.parse().expect("steps"));
    let runs: Vec<Run> = runs.split_whitespace().map(Run::parse).collect();
    let said: Vec<String> = std::thread::scope(|scope| {
        let handles: Vec<_> = runs
            .iter()
            .map(|run| {
                scope.spawn(move || {
                    let (mut said, awake) = fall(run, steps);
                    if trace {
                        said.push_str(&traced(run, &awake));
                    }
                    said
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|handle| handle.join().expect("a run"))
            .collect()
    });
    for run in said {
        print!("{run}");
    }
}
