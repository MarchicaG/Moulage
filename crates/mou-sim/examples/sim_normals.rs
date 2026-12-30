//! Times the normals pass of the simulation on a garment of fifty thousand vertices and
//! writes the median as JSON (M4-T10: `gpu/sim_normals`, budget 0.5 ms).
//!
//! ```text
//! cargo run -p mou-sim --features gpu --release --example sim_normals -- --frames 120 --out target/mou-bench/gpu_sim_normals.json
//! ```
//!
//! The garment is a lattice of 250 × 200 squares of 10 mm cut as a chequerboard (50 451
//! vertices, 100 000 triangles), waved, packed by `mou_sim::pack::pack` as the application
//! packs it. Each frame submits the pass alone with its timestamps and waits for the GPU,
//! as `mou-render`'s `main_cloth` does; the first frame's normals are checked against
//! `write_normals`.
//!
//! Output: `{"adapter","backend","timestampQuery","frames","gpuSamples","vertices",
//! "triangles","worstVsCpu","passes":{"sim.normals":ms}}`, the time a median in
//! milliseconds; without timestamp queries `passes` is empty.

#[path = "../tests/cpu_common/mod.rs"]
mod cpu_common;
#[path = "../tests/gpu_common/mod.rs"]
mod gpu_common;

use std::fmt::Write as _;
use std::path::PathBuf;
use std::process::ExitCode;

use cpu_common::{Diagonals, Sheet};
use glam::{DVec2, Vec3};
use gpu_common::{NormalsSet, PassTimer, gpu_or_skip};
use mou_sim::color::{ColorOrder, ROUNDS_COMPACT};
use mou_sim::gpu::normals::{LABEL, Normals};
use mou_sim::mesh::SimMesh;
use mou_sim::pack::{Garment, Metric, PackInput, PackPiece, PackWorkspace, Positions, pack};

const WARMUP: u32 = 10;
/// Squares of the lattice: 251 · 201 = 50 451 vertices.
const NX: usize = 250;
const NY: usize = 200;
const PITCH_MM: f64 = 10.0;

/// The lattice packed as a garment of one piece, standing at the height of a body.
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
            let z = 40.0 * (p.x / 60.0).sin() * (p.y / 85.0).cos();
            Vec3::new(p.x as f32 - 1250.0, p.y as f32, z as f32)
        })
        .collect();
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
            tri_rounds: ROUNDS_COMPACT,
        },
        &mut PackWorkspace::new(),
        &mut garment,
    )
    .expect("a garment");
    garment
}

fn main() -> ExitCode {
    let mut frames = 120u32;
    let mut out: Option<PathBuf> = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match (arg.as_str(), args.next()) {
            ("--frames", Some(v)) => match v.parse() {
                Ok(n) if n > 0 => frames = n,
                _ => {
                    eprintln!("--frames {v}: expected a positive number");
                    return ExitCode::FAILURE;
                }
            },
            ("--out", Some(v)) => out = Some(v.into()),
            _ => {
                eprintln!("usage: sim_normals [--frames N] [--out file.json]");
                return ExitCode::FAILURE;
            }
        }
    }

    let Some(gpu) = gpu_or_skip() else {
        eprintln!("error: no GPU adapter");
        return ExitCode::FAILURE;
    };
    let garment = garment();
    let normals = Normals::new(&gpu.device);
    let set = NormalsSet::of(&gpu, &garment, 0);
    let bindings = set.bind(&gpu, &normals);
    let timer = PassTimer::new(&gpu);

    let mut pass_ms = Vec::with_capacity(frames as usize);
    let mut worst = 0.0_f32;
    for i in 0..WARMUP + frames {
        let mut encoder = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some(LABEL) });
        normals.encode(
            &mut encoder,
            &bindings,
            timer.as_ref().map(PassTimer::writes),
        );
        gpu.queue.submit([encoder.finish()]);
        if let Err(e) = gpu.device.poll(wgpu::PollType::wait_indefinitely()) {
            eprintln!("warning: poll failed: {e}");
        }
        let ms = timer.as_ref().and_then(|t| t.wait(&gpu));
        if i == 0 {
            // `pack` wrote the reference normals.
            worst = set
                .read(&gpu)
                .iter()
                .flatten()
                .zip(garment.normals.iter().flatten())
                .map(|(a, b)| (a - b).abs())
                .fold(0.0, f32::max);
        } else if i >= WARMUP
            && let Some(ms) = ms
        {
            pass_ms.push(ms);
        }
    }

    let samples = pass_ms.len();
    let mut json = String::new();
    let _ = write!(
        json,
        "{{\n  \"adapter\": {:?},\n  \"backend\": \"{}\",\n  \"timestampQuery\": {},\n  \
         \"frames\": {frames},\n  \"gpuSamples\": {samples},\n  \"vertices\": {},\n  \
         \"triangles\": {},\n  \"worstVsCpu\": {worst:e},\n  \"passes\": {{",
        gpu.adapter,
        gpu.backend.to_str(),
        gpu.timestamp_query,
        garment.vertex_count(),
        garment.triangle_count(),
    );
    if !pass_ms.is_empty() {
        pass_ms.sort_by(f64::total_cmp);
        let _ = write!(json, " \"{LABEL}\": {:.4} ", pass_ms[pass_ms.len() / 2]);
    }
    json.push_str("}\n}\n");
    print!("{json}");
    if let Some(out) = out {
        if let Some(dir) = out.parent().filter(|d| !d.as_os_str().is_empty())
            && let Err(e) = std::fs::create_dir_all(dir)
        {
            eprintln!("error: {}: {e}", dir.display());
            return ExitCode::FAILURE;
        }
        if let Err(e) = std::fs::write(&out, json) {
            eprintln!("error: {}: {e}", out.display());
            return ExitCode::FAILURE;
        }
    }
    ExitCode::SUCCESS
}
