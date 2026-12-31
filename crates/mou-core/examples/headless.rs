//! Runs the frame loop offscreen and writes the median timings as JSON (R4).
//!
//! ```text
//! cargo run -p mou-core --release --example headless -- --frames 120 --out target/mou-bench/gpu.json
//! cargo run -p mou-core --release --example headless --features tracy   # spans to Tracy
//! ```
//!
//! The frame is the one of the app: 1280×720 unless `--size WxH`, performance overlay on (draws every frame), GPU
//! timing asked for explicitly. The GPU is waited for between frames, as vsync would, so every
//! frame can be timed.
//!
//! The scene is the dress of the golden `abito` worn on the body (M4-T09): body, lines, pieces
//! and the garment drawn from the buffers of the simulation, at rest (M4-T17: no pass of the
//! simulation). `--falling` measures the frames of the dress as it falls instead, from its
//! pose: the steps of the solver (`sim.solve`), the reading of the rest (`sim.rest`) and the
//! normals (`sim.normals`) in every frame. `--bare` measures the body of a new project alone,
//! as before M4; with `--ease MM` its ease too, and so the shell of the ease drawn over the
//! body (D97: a second, translucent body; `gpu/main` with the shell, M4-c m6).
//!
//! `--flounce` puts a flounce in the two side seams of the dress (M8), [`FLOUNCE_DEPTH_MM`] deep and
//! [`FLOUNCE_FULLNESS`] times as long at its outer edge: `gpu/sim_abito_volant_fall`. `--skirt` wears
//! the wheel skirt of the golden `gonna-ruota` instead of the dress, and the flounce goes on its hem:
//! `gpu/sim_gonna_ruota_volant_fall`. `--elastic` wears the skirt pulled on by an elastic, the golden
//! `gonna-elastico` (M11): `gpu/sim_gonna_elastico_fall` and `real/drape_rest_gonna_elastico_44`.
//!
//! Measuring the fall (M4-T16b, D86): `--until-still` runs the falling dress until it is at
//! rest instead of `--frames` frames, and adds the distribution of the frames that stepped.
//! `--substeps N` and `--link-passes N` replace the passes of the product for the measurement
//! only (`App::set_drape_passes`), `--speed X` the speed of the fall (`App::set_drape_speed`,
//! 1/4 to 4: at the 60 Hz of this runner X steps a frame, D94a; the product's, D100, unless
//! given), `--step MM` the step of the cloth (`Engine::set_drape_step_mm`, D77: 15 mm). All
//! apply from the pose, so the whole fall runs with them:
//!
//! ```text
//! cargo run -p mou-core --release --example headless -- --until-still    # 30 × 1, speed 2
//! cargo run -p mou-core --release --example headless -- --until-still --substeps 20 --link-passes 2
//! cargo run -p mou-core --release --example headless -- --until-still --speed 1
//! cargo run -p mou-core --release --example headless -- --until-still --step 10   # M4-T28
//! ```
//!
//! Output:
//! `{"adapter","backend","timestampQuery","frames","gpuSamples","gpuDiscarded","frameCpuMs","passes":{"main":ms,"sim.solve":ms,…},"passesTotalMs","clothVertices","clothTriangles","falling","shell"}`,
//! all times are medians in milliseconds. `gpuSamples` counts the frames with a valid GPU
//! reading; without any (no timestamp queries) `passes` is empty and `passesTotalMs` is `null`.
//! `gpuDiscarded` counts the readings the timers discarded during the measured frames.
//! With `--until-still` also `"fall":{"substeps","linkPasses","speed","stepMm","solveMs",
//! "gpuFrameMs","stillAfterSteps","simulatedS","fallFrames","preparingFrames","simulatedRestMs",
//! "wallS","still"}`: `solveMs` and
//! `gpuFrameMs` are `{"samples","median","p95","max","maxAt","first"}` over the distinct GPU readings of the
//! frames that stepped (`sim.solve` summed over the steps of a frame; the frame is the sum of
//! all its passes); `wallS` is the time from the first falling frame to rest, with the GPU
//! waited for after every frame (not paced at 60 Hz). `simulatedRestMs` is simulated time, not wall time: the app is told
//! a 60 Hz clock (one frame each [`FRAME_MS`]) from the frame where "Addosso" went on to the one that
//! finds the dress at rest, the build in slices included: what a user waits on a display at
//! 60 Hz when every frame fits in its 16.7 ms (`real/drape_rest_abito_44`, M4-T28).
//!
//! **Not the build of the product** (review M4-1, m6): an example of `mou-core` is built with
//! its dev-dependencies, so with the `test-util` features they turn on (`mou-core`,
//! `mou-render`, `mou-mesh`, and `mou-sim`, whose cloth buffers get `COPY_SRC` for the
//! read-back of the tests, `gpu/state.rs`). Nothing here calls a test hook; what still differs
//! is one more usage flag on those buffers, a check of the skip hook at each acquire of the
//! offscreen target and the (empty) list of refused curves in the cut. The difference in the
//! timings is expected to be nil, but it was never measured. Moving the runner to a crate
//! without those dev-dependencies would remove it.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::ExitCode;

use mou_core::{App, Command, CurveId, DrapeState, Edit, FlounceSpec, GestureId, Mode};
use mou_render::wgpu;
use mou_render::{FrameTarget, Gpu, GpuRequest, OffscreenTarget, PhysicalSize};
use mou_sim::cpu::STEP_SECONDS;

const DEFAULT_SIZE: PhysicalSize = PhysicalSize::new(1280, 720);
const FRAME_MS: f64 = 1000.0 / 60.0;
/// Frames run before measuring: pipelines, first update, timer ring.
const WARMUP: u32 = 10;
/// Frames `--until-still` waits for the rest: a minute at 60 Hz.
const FALL_FRAMES: u32 = 3600;
/// The garment worn by default.
const ABITO: &str = include_str!("../../../tests/golden/abito/project.json");

/// The garment of `--skirt`.
const GONNA_RUOTA: &str = include_str!("../../../tests/golden/gonna-ruota/project.json");

/// The garment of `--elastic`.
const GONNA_ELASTICO: &str = include_str!("../../../tests/golden/gonna-elastico/project.json");

/// The curves `--flounce` puts a flounce on: the side seams of [`ABITO`], the hem of [`GONNA_RUOTA`].
const SIDE_SEAM: CurveId = CurveId(14);
const HEM: CurveId = CurveId(1);
const FLOUNCE_DEPTH_MM: f64 = 80.0;
const FLOUNCE_FULLNESS: f64 = 2.0;

#[allow(clippy::struct_excessive_bools)] // one per flag
struct Args {
    frames: u32,
    out: Option<PathBuf>,
    size: PhysicalSize,
    bare: bool,
    falling: bool,
    flounce: bool,
    skirt: bool,
    elastic: bool,
    until_still: bool,
    substeps: Option<u32>,
    link_passes: Option<u32>,
    speed: Option<f32>,
    ease: Option<f32>,
    step_mm: Option<f64>,
}

fn parse_args() -> Result<Args, String> {
    let mut args = Args {
        frames: 120,
        out: None,
        size: DEFAULT_SIZE,
        bare: false,
        falling: false,
        flounce: false,
        skirt: false,
        elastic: false,
        until_still: false,
        substeps: None,
        link_passes: None,
        speed: None,
        ease: None,
        step_mm: None,
    };
    let number = |flag: &str, v: Option<String>| -> Result<u32, String> {
        let v = v.ok_or_else(|| format!("{flag} needs a value"))?;
        v.parse().map_err(|e| format!("{flag} {v}: {e}"))
    };
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--frames" => {
                let v = it.next().ok_or("--frames needs a value")?;
                args.frames = v.parse().map_err(|e| format!("--frames {v}: {e}"))?;
                if args.frames == 0 {
                    return Err("--frames must be at least 1".into());
                }
            }
            "--out" => args.out = Some(it.next().ok_or("--out needs a path")?.into()),
            "--size" => {
                let v = it.next().ok_or("--size needs a value")?;
                let bad = || format!("--size {v}: expected WxH");
                let (w, h) = v.split_once('x').ok_or_else(bad)?;
                let dim = |s: &str| s.parse::<u32>().ok().filter(|&n| n > 0);
                args.size = PhysicalSize::new(dim(w).ok_or_else(bad)?, dim(h).ok_or_else(bad)?);
            }
            "--bare" => args.bare = true,
            "--ease" => {
                let v = it.next().ok_or("--ease needs a value")?;
                let mm: f32 = v.parse().map_err(|e| format!("--ease {v}: {e}"))?;
                if !mm.is_finite() || mm < 0.0 {
                    return Err("--ease must be 0 mm or more".into());
                }
                args.ease = Some(mm);
            }
            "--falling" => args.falling = true,
            "--flounce" => args.flounce = true,
            "--skirt" => args.skirt = true,
            "--elastic" => args.elastic = true,
            "--until-still" => {
                args.falling = true;
                args.until_still = true;
            }
            "--substeps" => {
                let n = number("--substeps", it.next())?;
                if n == 0 {
                    return Err("--substeps must be at least 1".into());
                }
                args.substeps = Some(n);
            }
            "--step" => {
                let v = it.next().ok_or("--step needs a value")?;
                let mm: f64 = v.parse().map_err(|e| format!("--step {v}: {e}"))?;
                if !(5.0..=50.0).contains(&mm) {
                    return Err("--step must be 5 to 50 mm".into());
                }
                args.step_mm = Some(mm);
            }
            "--link-passes" => args.link_passes = Some(number("--link-passes", it.next())?),
            "--speed" => {
                let v = it.next().ok_or("--speed needs a value")?;
                let speed: f32 = v.parse().map_err(|e| format!("--speed {v}: {e}"))?;
                if !(0.25..=4.0).contains(&speed) {
                    return Err("--speed must be 1/4 to 4".into());
                }
                args.speed = Some(speed);
            }
            "-h" | "--help" => {
                return Err(
                    "usage: headless [--frames N] [--size WxH] [--bare [--ease MM] | --falling | \
                     --until-still [--substeps N] [--link-passes N] [--speed X] [--step MM]] [--elastic | [--skirt] [--flounce]] \
                     [--out file.json]"
                        .into(),
                );
            }
            other => return Err(format!("unknown argument {other}")),
        }
    }
    Ok(args)
}

fn median(values: &mut [f32]) -> Option<f32> {
    if values.is_empty() {
        return None;
    }
    values.sort_by(f32::total_cmp);
    let mid = values.len() / 2;
    Some(if values.len().is_multiple_of(2) {
        f32::midpoint(values[mid - 1], values[mid])
    } else {
        values[mid]
    })
}

/// Milliseconds rounded to 0.1 µs, so the JSON does not show f32 noise.
fn ms(v: Option<f32>) -> Option<f64> {
    v.map(|v| (f64::from(v) * 1.0e4).round() / 1.0e4)
}

/// Nearest-rank percentile `p` (0–100) of sorted `values`.
fn percentile(sorted: &[f32], p: f32) -> Option<f32> {
    if sorted.is_empty() {
        return None;
    }
    #[allow(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss
    )]
    let rank = ((p / 100.0 * sorted.len() as f32).ceil() as usize).clamp(1, sorted.len());
    Some(sorted[rank - 1])
}

/// `{"samples","median","p95","max","maxAt","first"}` of `values`, in milliseconds: `maxAt` is
/// the index of the slowest sample in order, `first` the first sample (cold caches, clocks).
fn distribution(values: &mut [f32]) -> serde_json::Value {
    let first = values.first().copied();
    let max_at = values
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.total_cmp(b.1))
        .map(|(i, _)| i);
    values.sort_by(f32::total_cmp);
    serde_json::json!({
        "samples": values.len(),
        "median": ms(median(values)),
        "p95": ms(percentile(values, 95.0)),
        "max": ms(values.last().copied()),
        "maxAt": max_at,
        "first": ms(first),
    })
}

fn wait_idle(gpu: &Gpu) {
    if let Err(e) = gpu.device.poll(wgpu::PollType::wait_indefinitely()) {
        eprintln!("warning: poll failed: {e}");
    }
}

/// Loads the dress, or the skirt, puts it on and runs frames until it is drawn: at rest, or as soon
/// as it falls with `--falling`. `None` if it never is, else the frames it took.
fn wear(app: &mut App, gpu: &Gpu, args: &Args) -> Option<u32> {
    let flounce = args.flounce;
    let (json, curve) = if args.elastic {
        (GONNA_ELASTICO, HEM)
    } else if args.skirt {
        (GONNA_RUOTA, HEM)
    } else {
        (ABITO, SIDE_SEAM)
    };
    let wanted = if args.falling {
        DrapeState::Falling {}
    } else {
        DrapeState::Still {}
    };
    let engine = app.engine_mut();
    engine.submit(Command::LoadDocument {
        json: json.to_owned(),
    });
    if flounce {
        let gesture = GestureId(1);
        engine.submit(Command::SetFlounce {
            curve,
            flounce: Some(FlounceSpec {
                depth_mm: FLOUNCE_DEPTH_MM,
                fullness: FLOUNCE_FULLNESS,
            }),
            gesture,
        });
        engine.submit(Command::EndGesture { gesture });
    }
    engine.submit(Command::SetMode { mode: Mode::Body });
    engine.submit(Command::SetWorn { on: true });
    // The field and the garment in slices, then some seven seconds of fall at 60 Hz.
    for i in 0..1200 {
        app.frame(f64::from(i) * FRAME_MS);
        wait_idle(gpu);
        if app.cloth_drawn() && app.engine().drape_view().state == wanted {
            // The flounce left out would be the garment alone, measured under the name of the other.
            if flounce && app.engine().scene().drape.flounce().is_none() {
                eprintln!("error: the garment is worn without its flounce");
                return None;
            }
            return Some(i + 1);
        }
    }
    eprintln!(
        "error: the garment is not worn: {:?}",
        app.engine().drape_view().state
    );
    None
}

/// What `--until-still` measured.
#[derive(Default)]
struct Fall {
    /// `sim.solve` of each distinct reading of a frame that stepped, summed over its steps.
    solve: Vec<f32>,
    /// All the passes of the same readings.
    gpu_frame: Vec<f32>,
    /// Frames from the first falling one to the one that found the dress at rest.
    frames: u32,
    /// Frames from "Addosso" on to the first falling one (the field and the garment built in
    /// slices, the frame that writes it).
    before: u32,
    wall_s: f64,
    still: bool,
}

/// Records the latest GPU reading if it is a new one of a frame that stepped.
fn sample_fall(app: &App, seen: &mut Option<u64>, fall: &mut Fall) {
    let serial = app.pass_timings_serial();
    if serial.is_none() || serial == *seen {
        return;
    }
    *seen = serial;
    let timings = app.pass_timings();
    let solve: f32 = timings
        .iter()
        .filter(|t| t.label == mou_core::SOLVE_PASS)
        .map(|t| t.gpu_ms)
        .sum();
    if timings.iter().any(|t| t.label == mou_core::SOLVE_PASS) {
        fall.solve.push(solve);
        fall.gpu_frame.push(timings.iter().map(|t| t.gpu_ms).sum());
    }
}

/// Runs the falling dress until it is at rest (at most [`FALL_FRAMES`] frames), sampling
/// every new GPU reading; `None` if it never comes to rest.
fn measure_fall(app: &mut App, gpu: &Gpu, mut clock: u32) -> Option<Fall> {
    let mut fall = Fall {
        before: clock,
        ..Fall::default()
    };
    let mut seen = None;
    let start = std::time::Instant::now();
    while fall.frames < FALL_FRAMES {
        app.frame(f64::from(clock) * FRAME_MS);
        wait_idle(gpu);
        clock += 1;
        fall.frames += 1;
        sample_fall(app, &mut seen, &mut fall);
        if matches!(app.engine().drape_view().state, DrapeState::Still { .. }) {
            fall.still = true;
            break;
        }
    }
    fall.wall_s = start.elapsed().as_secs_f64();
    // Readings of the last steps land after the rest: a few frames more.
    for _ in 0..WARMUP {
        app.frame(f64::from(clock) * FRAME_MS);
        wait_idle(gpu);
        clock += 1;
        sample_fall(app, &mut seen, &mut fall);
    }
    if !fall.still {
        eprintln!("error: the dress is not at rest after {FALL_FRAMES} frames");
        return None;
    }
    Some(fall)
}

/// The `fall` section of the output.
fn fall_json(app: &App, mut fall: Fall) -> serde_json::Value {
    let passes = app.drape_passes();
    let steps = app.cloth_steps().1;
    let seconds = |s: u32| (f64::from(s) * f64::from(STEP_SECONDS) * 1000.0).round() / 1000.0;
    // The frame that finds the dress at rest, on the 60 Hz clock of the runner from the frame
    // where "Addosso" went on (time 0): `real/drape_rest_abito_44`.
    let rest_ms = f64::from(fall.before + fall.frames - 1) * FRAME_MS;
    serde_json::json!({
        "substeps": passes.substeps,
        "linkPasses": passes.link_passes,
        "speed": app.drape_speed(),
        "stepMm": app.engine().scene().drape.step_mm(),
        "solveMs": distribution(&mut fall.solve),
        "gpuFrameMs": distribution(&mut fall.gpu_frame),
        "stillAfterSteps": steps,
        "simulatedS": steps.map(seconds),
        "fallFrames": fall.frames,
        "preparingFrames": fall.before,
        "simulatedRestMs": (rest_ms * 10.0).round() / 10.0,
        "wallS": (fall.wall_s * 1000.0).round() / 1000.0,
        "still": fall.still,
    })
}

/// The measurement-only settings of `args`: passes, speed and step of the fall, ease.
fn configure(app: &mut App, args: &Args) {
    let product = app.drape_passes();
    app.set_drape_passes(
        args.substeps.unwrap_or(product.substeps),
        args.link_passes.unwrap_or(product.link_passes),
    );
    if let Some(speed) = args.speed {
        app.set_drape_speed(speed);
    }
    if let Some(mm) = args.step_mm {
        app.engine_mut().set_drape_step_mm(mm);
    }
    if let Some(mm) = args.ease {
        // The ease of the document: with "Addosso" off the shell is drawn over the body.
        let engine = app.engine_mut();
        engine.submit(Command::Edit {
            edit: Edit::SetEase { mm },
            gesture: None,
        });
        engine.settle();
    }
}

fn main() -> ExitCode {
    let args = match parse_args() {
        Ok(args) => args,
        Err(msg) => {
            eprintln!("{msg}");
            return ExitCode::FAILURE;
        }
    };
    mou_core::telemetry::init_native();

    let instance =
        wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let gpu = match pollster::block_on(Gpu::request(&instance, None, &GpuRequest::default())) {
        Ok(gpu) => gpu,
        Err(e) => {
            eprintln!("error: {e}");
            return ExitCode::FAILURE;
        }
    };
    let target = FrameTarget::Offscreen(OffscreenTarget::new(&gpu, args.size));
    let mut app = App::new(gpu.clone(), target, args.size);
    configure(&mut app, &args);
    let mut clock = 0;
    if !args.bare {
        match wear(&mut app, &gpu, &args) {
            Some(frames) => clock = frames,
            None => return ExitCode::FAILURE,
        }
    }
    app.engine_mut()
        .submit(Command::SetPerfOverlay { enabled: true });
    app.set_gpu_timing(true);

    let fall = if args.until_still {
        match measure_fall(&mut app, &gpu, clock) {
            Some(fall) => Some(fall),
            None => return ExitCode::FAILURE,
        }
    } else {
        None
    };
    let total = WARMUP + args.frames;
    let mut cpu_ms = Vec::with_capacity(args.frames as usize);
    let mut pass_ms: BTreeMap<&'static str, Vec<f32>> = BTreeMap::new();
    let mut totals = Vec::with_capacity(args.frames as usize);
    let mut discarded_before = 0;
    for i in 0..total {
        if i == WARMUP {
            discarded_before = app.discarded_gpu_readings();
        }
        app.frame(f64::from(i) * FRAME_MS);
        wait_idle(&gpu);
        if i < WARMUP {
            continue;
        }
        cpu_ms.push(app.last_frame_cpu_ms());
        // Timer readings lag by a frame or more: the same reading may be seen twice,
        // which does not move the median.
        let timings = app.pass_timings();
        // Readings with missing or backward timestamps never get here: the timers discard
        // them and count them (`gpuDiscarded`).
        if timings.is_empty() {
            continue;
        }
        totals.push(timings.iter().map(|t| t.gpu_ms).sum());
        for t in timings {
            pass_ms.entry(t.label).or_default().push(t.gpu_ms);
        }
    }
    let discarded = app.discarded_gpu_readings() - discarded_before;
    if discarded > 0 {
        eprintln!(
            "warning: the GPU timers discarded {discarded} readings in {} frames",
            args.frames
        );
    }

    let fall = fall.map(|fall| fall_json(&app, fall));
    let passes: serde_json::Map<String, serde_json::Value> = pass_ms
        .into_iter()
        .filter_map(|(label, mut v)| Some((label.to_owned(), ms(median(&mut v))?.into())))
        .collect();
    let report = serde_json::json!({
        "adapter": gpu.caps.adapter_name,
        "backend": gpu.caps.backend.to_str(),
        "timestampQuery": gpu.caps.timestamp_query,
        "frames": args.frames,
        "gpuSamples": totals.len(),
        "gpuDiscarded": discarded,
        "frameCpuMs": ms(median(&mut cpu_ms)),
        "passes": passes,
        "passesTotalMs": ms(median(&mut totals)),
        "clothVertices": app.cloth().map_or(0, mou_sim::gpu::state::ClothState::vertex_count),
        "clothTriangles": app.cloth().map_or(0, |c| c.index_count() / 3),
        "falling": args.falling,
        "flounce": args.flounce,
        "skirt": args.skirt,
        "elastic": args.elastic,
        "shell": app.body_shell_drawn(),
        "fall": fall,
    });
    write_report(&report, args.out.as_deref())
}

/// Prints the report and writes it to `out`, if given.
fn write_report(report: &serde_json::Value, out: Option<&std::path::Path>) -> ExitCode {
    let text = match serde_json::to_string_pretty(report) {
        Ok(text) => text,
        Err(e) => {
            eprintln!("error: {e}");
            return ExitCode::FAILURE;
        }
    };
    println!("{text}");
    if let Some(out) = out {
        if let Some(dir) = out.parent().filter(|d| !d.as_os_str().is_empty())
            && let Err(e) = std::fs::create_dir_all(dir)
        {
            eprintln!("error: {}: {e}", dir.display());
            return ExitCode::FAILURE;
        }
        if let Err(e) = std::fs::write(out, text + "\n") {
            eprintln!("error: {}: {e}", out.display());
            return ExitCode::FAILURE;
        }
    }
    ExitCode::SUCCESS
}
