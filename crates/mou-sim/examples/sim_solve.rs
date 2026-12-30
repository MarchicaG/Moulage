//! Times one step of the solver on a garment of fifty thousand vertices and writes the
//! median as JSON (M4-T13: `gpu/sim`, budget 8 ms at 15 substeps).
//!
//! ```text
//! cargo run -p mou-sim --features gpu --release --example sim_solve -- --frames 120 --out target/mou-bench/gpu_sim.json
//! ```
//!
//! The garment is a lattice of 250 × 200 squares of 10 mm cut as a chequerboard (50 451
//! vertices, 100 000 triangles), waved, hung from its top row, packed by
//! `mou_sim::pack::pack` as the application packs it. Each frame submits one step alone
//! (the compute pass `sim.solve`, `--substeps` substeps, 15 unless given) with its
//! timestamps and waits for the GPU, as `sim_normals` does. A frame whose timestamps do
//! not come back (a locked screen) is dropped, not counted as 0 ms: `gpuSamples` says how
//! many are left. The first step is checked against the reference on the CPU.
//!
//! The step is whole (M4-T16): the lattice has a cord along its two sides and its bottom,
//! 650 pieces in two colours that gather them by a hundredth, solved `--link-passes` times
//! a substep (1 unless given, as in the product, D86).
//!
//! The skin (M4-T15) is the field of a slab behind the lattice, 2.9 million nodes as the
//! body's has, its face half a millimetre into the thickness under the troughs of the
//! wave: every vertex is within the grid and reads its eight texels in every substep, as a
//! garment worn does. `--skin 0` leaves the collision out.
//!
//! `--touch N` adds the contact of cloth on cloth (AC-T06) with its lists made again every
//! `N` substeps (10 is what was decided, `TOUCH_REFRESH_GPU`; 0, the default, is the step
//! without it): three dispatches more a substep and eight a refresh, in the same pass. The
//! lattice is one sheet, so what is near a vertex or an edge is its own neighbourhood: the
//! lists are as full as on a garment, and nothing pushes. The first step is not checked
//! against the reference then (`worstVsCpu` is `null`): `tests/gpu_touch.rs` does that.
//!
//! Output: `{"adapter","backend","timestampQuery","frames","gpuSamples","vertices",
//! "triangles","colours","links","linkColours","linkPasses","substeps",
//! "dispatchesPerSubstep","skin","fieldNodes","touch","edges",
//! "worstVsCpu","encodeMs","passes":{"sim.solve":ms}}`, the times medians in milliseconds (`encodeMs` is the CPU
//! recording the step and finishing its encoder); without timestamp queries `passes` is
//! empty.

#[path = "../tests/cpu_common/mod.rs"]
mod cpu_common;
#[path = "../tests/gpu_common/mod.rs"]
mod gpu_common;
#[allow(dead_code)]
#[path = "../tests/sdf_common/mod.rs"]
mod sdf_common;
#[path = "../tests/touch_common/mod.rs"]
mod touch_common;
#[path = "../tests/gpu_common/touching.rs"]
mod touching;

use std::fmt::Write as _;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Instant;

use cpu_common::{Diagonals, Sheet};
use glam::{DVec2, Vec3, Vec3A};
use gpu_common::{FieldSet, PassTimer, SolverSet, gpu_or_skip};
use mou_sim::color::{ColorOrder, ROUNDS_COMPACT};
use mou_sim::cpu::{
    CLOTH_THICKNESS_MM, COMPRESSION_SOFT, Fabric, Link, SKIN_PASSES, Settings, Uniforms, bands,
    bend, collide, links, predict, strain_colored, velocity,
};
use mou_sim::gpu::solver::{LABEL, Passes, Solver, TOUCH_AGE_NEW, Touching};
use mou_sim::gpu::touch::{Touch, TouchBlock, TouchCounts};
use mou_sim::mesh::SimMesh;
use mou_sim::pack::{
    Garment, Metric, PackInput, PackPiece, PackWorkspace, Positions, pack, pack_touch,
};
use mou_sim::sdf::SdfGrid;
use touching::TouchSet;

const WARMUP: u32 = 10;
/// Squares of the lattice: 251 · 201 = 50 451 vertices.
const NX: usize = 250;
const NY: usize = 200;
const PITCH_MM: f64 = 10.0;
/// Height of the wave of the lattice, mm.
const WAVE_MM: f64 = 10.0;
/// How far into the thickness the troughs of the wave start, mm.
const INTO_SKIN_MM: f32 = 0.5;
/// What the cord gathers the sides and the bottom to, of their length at the start.
const GATHER: f32 = 0.99;

/// The lattice packed as a garment of one piece round the origin, its top row pinned, a
/// cord down its two sides and along its bottom.
#[allow(clippy::cast_possible_truncation)]
fn garment() -> Garment {
    let sheet = Sheet::new(NX, NY, PITCH_MM, Diagonals::Alternate);
    let mesh = SimMesh {
        rest: sheet.xy.iter().map(|p| DVec2::new(p.x, -p.y)).collect(),
        fabric: sheet.xy.clone(),
        triangles: sheet.tris.as_chunks::<3>().0.to_vec(),
        ..SimMesh::default()
    };
    let start: Vec<Vec3> = sheet
        .xy
        .iter()
        .map(|p| {
            let z = WAVE_MM * (p.x / 60.0).sin() * (p.y / 85.0).cos();
            Vec3::new(p.x as f32 - 1250.0, p.y as f32 - 1000.0, z as f32)
        })
        .collect();
    // A piece of cord per side of the border, from its length here (D93).
    let piece = |a: usize, b: usize| {
        let length = start[a].distance(start[b]);
        Link {
            a: a as u32,
            b: b as u32,
            rest0: length,
            rest1: GATHER * length,
        }
    };
    let sides =
        (0..NY).flat_map(|j| [0, NX].map(|i| piece(sheet.index(i, j), sheet.index(i, j + 1))));
    let bottom = (0..NX).map(|i| piece(sheet.index(i, 0), sheet.index(i + 1, 0)));
    let cord: Vec<Link> = sides.chain(bottom).collect();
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
            links: &cord,
            tri_order: ColorOrder::Ascending,
            tri_rounds: ROUNDS_COMPACT,
        },
        &mut ws,
        &mut garment,
    )
    .expect("a garment");
    pack_touch(&mut ws, &mut garment).expect("the lists of the contact");
    for i in 0..=NX {
        garment.positions[sheet.index(i, NY)][3] = 0.0;
    }
    garment
}

/// The field of a slab behind the lattice, wider than it by 50 mm each way: its front
/// face is [`INTO_SKIN_MM`] less than the thickness behind the troughs of the wave.
#[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
fn skin() -> SdfGrid {
    let (half_x, half_y) = (
        (NX as f64 * PITCH_MM / 2.0) as f32 + 50.0,
        (NY as f64 * PITCH_MM / 2.0) as f32 + 50.0,
    );
    let face = -(WAVE_MM as f32) - CLOTH_THICKNESS_MM + INTO_SKIN_MM;
    let slab = sdf_common::cuboid(
        Vec3A::new(-half_x, -half_y, face - 60.0),
        Vec3A::new(half_x, half_y, face),
    );
    SdfGrid::build(&slab.pos, &slab.tris)
}

/// The positions after one step of the reference, the links solved `passes.link_passes`
/// times, against `skin` if any.
fn reference(
    garment: &Garment,
    u: &Uniforms,
    passes: Passes,
    skin: Option<&SdfGrid>,
) -> Vec<[f32; 4]> {
    let cloth = garment.cloth();
    let mut state = garment.state();
    for _ in 0..passes.substeps {
        predict(&mut state, u);
        strain_colored(&mut state, &cloth, u);
        bend(&mut state, &cloth, u);
        for _ in 0..passes.link_passes {
            links(&mut state, &cloth, u);
        }
        bands(&mut state, &cloth, u);
        if let Some(skin) = skin {
            for _ in 0..SKIN_PASSES {
                collide(&mut state, skin, u);
            }
        }
        velocity(&mut state, u);
    }
    state.pos.iter().map(glam::Vec4::to_array).collect()
}

fn median(values: &mut [f64]) -> Option<f64> {
    values.sort_by(f64::total_cmp);
    values.get(values.len() / 2).copied()
}

/// `--frames`, `--substeps`, `--link-passes`, `--skin` (0 or 1), `--touch`, `--out`;
/// `None` when the arguments are not understood.
fn arguments() -> Option<(u32, Passes, bool, u32, Option<PathBuf>)> {
    let (mut frames, mut substeps, mut link_passes) = (120, 15, 1);
    let (mut skin, mut touch, mut out) = (true, 0, None);
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        let value = args.next()?;
        let number = || value.parse::<u32>().ok().filter(|n| *n > 0);
        match arg.as_str() {
            "--frames" => frames = number()?,
            "--substeps" => substeps = number()?,
            "--link-passes" => link_passes = number()?,
            "--skin" => skin = value.parse::<u32>().ok().filter(|n| *n <= 1)? == 1,
            "--touch" => touch = value.parse::<u32>().ok()?,
            "--out" => out = Some(PathBuf::from(value)),
            _ => return None,
        }
    }
    let passes = Passes {
        substeps,
        link_passes,
    };
    Some((frames, passes, skin, touch, out))
}

/// Writes the report to `out`, making its directory.
fn save(out: &std::path::Path, json: &str) -> std::io::Result<()> {
    if let Some(dir) = out.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(out, json)
}

#[allow(clippy::too_many_lines)] // the set-up, the frames and the report, in their order
fn main() -> ExitCode {
    let Some((frames, passes, skin_on, refresh, out)) = arguments() else {
        eprintln!(
            "usage: sim_solve [--frames N] [--substeps N] [--link-passes N] [--skin 0|1] \
             [--touch N] [--out file.json]"
        );
        return ExitCode::FAILURE;
    };
    let substeps = passes.substeps;

    let Some(gpu) = gpu_or_skip() else {
        eprintln!("error: no GPU adapter");
        return ExitCode::FAILURE;
    };
    let garment = garment();
    // The product's settings (D79) at the substeps asked for.
    let settings = Settings {
        substeps,
        compression: COMPRESSION_SOFT,
        ..Settings::default()
    };
    let uniforms = Uniforms::new(&Fabric::TELA, &settings);
    let solver = Solver::new(&gpu.device);
    let grid = skin_on.then(skin);
    let mut set = SolverSet::of(&gpu, &garment, 0);
    set.field = grid.as_ref().map(|grid| FieldSet::of(&gpu, grid));
    set.set_uniforms(&gpu, &uniforms);
    let bindings = set.bind(&gpu, &solver);
    assert_eq!(bindings.collides(), skin_on);
    let timer = PassTimer::new(&gpu);
    // The contact, its buffers and its bind groups made once, as the application will.
    let touch = Touch::new(&gpu.device);
    let counts = TouchCounts::of(&garment).expect("a garment with its lists");
    let touch_set = TouchSet::of(&gpu, &garment, counts);
    touch_set.write(
        &gpu,
        &set,
        &TouchBlock::of(&Fabric::TELA, &garment, &counts),
    );
    let touch_bindings = touch_set.bind(&gpu, &touch, &set);
    let mut age = TOUCH_AGE_NEW;

    let mut pass_ms = Vec::with_capacity(frames as usize);
    let mut encode_ms = Vec::with_capacity(frames as usize);
    let mut worst = 0.0_f32;
    for i in 0..WARMUP + frames {
        let mut encoder = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some(LABEL) });
        let start = Instant::now();
        solver.encode_touching(
            &mut encoder,
            &bindings,
            &set.plan,
            passes,
            Some(Touching {
                touch: &touch,
                bindings: &touch_bindings,
                refresh,
                age: &mut age,
            }),
            timer.as_ref().map(PassTimer::writes),
        );
        // wgpu validates the commands of a pass when the encoder is finished.
        let commands = encoder.finish();
        let recorded = start.elapsed().as_secs_f64() * 1e3;
        gpu.queue.submit([commands]);
        if let Err(e) = gpu.device.poll(wgpu::PollType::wait_indefinitely()) {
            eprintln!("warning: poll failed: {e}");
        }
        let ms = timer.as_ref().and_then(|t| t.wait(&gpu));
        if i == 0 && refresh == 0 {
            worst = set
                .read(&gpu, &set.positions)
                .iter()
                .zip(reference(&garment, &uniforms, passes, grid.as_ref()))
                .flat_map(|(a, b)| (0..3).map(move |k| (a[k] - b[k]).abs()))
                .fold(0.0, f32::max);
        } else if i >= WARMUP {
            encode_ms.push(recorded);
            // A frame without timestamps is dropped: it is not a frame of 0 ms.
            if let Some(ms) = ms {
                pass_ms.push(ms);
            }
        }
    }

    let samples = pass_ms.len();
    let mut json = String::new();
    let _ = write!(
        json,
        "{{\n  \"adapter\": {:?},\n  \"backend\": \"{}\",\n  \"timestampQuery\": {},\n  \
         \"frames\": {frames},\n  \"gpuSamples\": {samples},\n  \"vertices\": {},\n  \
         \"triangles\": {},\n  \"colours\": {},\n  \"links\": {},\n  \"linkColours\": {},\n  \
         \"linkPasses\": {},\n  \"substeps\": {substeps},\n  \
         \"dispatchesPerSubstep\": {},\n  \"skin\": {skin_on},\n  \
         \"fieldNodes\": {},\n  \"touch\": {refresh},\n  \"edges\": {},\n  \
         \"worstVsCpu\": {},\n  \"encodeMs\": {:.4},\n  \"passes\": {{",
        gpu.adapter,
        gpu.backend.to_str(),
        gpu.timestamp_query,
        garment.vertex_count(),
        garment.triangle_count(),
        set.plan.colours(),
        garment.links.len(),
        set.plan.link_colours(),
        passes.link_passes,
        set.plan
            .dispatches_per_substep(passes.link_passes, bindings.collides()),
        grid.as_ref().map_or(0, SdfGrid::len),
        counts.edges,
        if refresh == 0 {
            format!("{worst:e}")
        } else {
            "null".to_owned()
        },
        median(&mut encode_ms).unwrap_or(0.0),
    );
    if let Some(ms) = median(&mut pass_ms) {
        let _ = write!(json, " \"{LABEL}\": {ms:.4} ");
    }
    json.push_str("}\n}\n");
    print!("{json}");
    if let Some(out) = out
        && let Err(e) = save(&out, &json)
    {
        eprintln!("error: {}: {e}", out.display());
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}
