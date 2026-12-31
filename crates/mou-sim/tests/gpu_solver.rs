//! The solver on the GPU (M4-T13) against the reference on the CPU (`mou_sim::cpu`), which
//! is its specification: after ten substeps the positions of the two are within
//! [`POSITION_TOL_MM`], without a skin in either; the same bytes at every run; nothing read
//! or written past the vertices of the garment; the timestamps of the step.
//!
//! The CPU side runs the passes of `cpu::substep` by hand, less `collide` (the skin is in
//! `tests/gpu_collide.rs`, the seams in `tests/gpu_sew.rs`): `predict`, `strain_colored`,
//! `bend`, `links`, `bands`, `velocity`.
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
mod loops_common;
#[allow(dead_code)]
mod mesh_common;
#[allow(dead_code)]
#[path = "gpu_common/parts.rs"]
mod parts;

use std::f64::consts::TAU;
use std::sync::OnceLock;

use cpu_common::{Diagonals, Sheet};
use glam::{DVec2, DVec3, Vec3};
use gpu_common::{Gpu, PassTimer, SolverSet, UNWRITTEN, gpu_or_skip};
use loops_common::{BOTTOM, LEFT, Made, RIGHT, dress, join, packed as taped, rect, worn_meshes};
use mou_pattern::outline::CentreKind;
use mou_sim::color::{ColorOrder, MAX_COLORS, ROUNDS_NONE};
use mou_sim::cpu::{
    BAND_JUMP, COMPRESSION_SOFT, FOLD_GROWTH, Fabric, Link, SKIN_PASSES, Settings, State, Uniforms,
    bands, bend, links, predict, strain_colored, velocity,
};
use mou_sim::fabric::FabricPreset;
use mou_sim::gpu::solver::{
    LABEL, Passes, Plan, RANGES_BYTES, Solver, SolverBuffers, SolverError, UNIFORM_USAGES,
    WORKGROUP_SIZE,
};
use mou_sim::mesh::SimMesh;
use mou_sim::pack::{
    Garment, MAX_STORAGE_BUFFERS, Metric, PASSES, PackInput, PackPiece, PackWorkspace, Positions,
    pack,
};
use parts::garment_parts;

/// How far a coordinate of a vertex of the GPU may be from that of the CPU after
/// [`SUBSTEPS`] substeps, mm (M4 plan, T13). Both are `f32` and run the same operations in
/// the same order; they differ where the backend contracts a product and a sum into one
/// operation and in how it rounds a division and a square root. One unit in the last place
/// of a coordinate 500 mm from the pelvis is 3·10⁻⁵ mm.
const POSITION_TOL_MM: f32 = 1e-3;

/// Substeps compared (M4 plan, T13).
const SUBSTEPS: u32 = 10;

/// The device and the pipelines, made once for the whole binary: the pipelines are what
/// the application makes once.
fn gpu() -> Option<&'static (Gpu, Solver)> {
    static GPU: OnceLock<Option<(Gpu, Solver)>> = OnceLock::new();
    GPU.get_or_init(|| {
        let gpu = gpu_or_skip()?;
        let solver = Solver::new(&gpu.device);
        Some((gpu, solver))
    })
    .as_ref()
}

/// The settings of the product (D79, D86) but for the compression, which is off unless a
/// test turns it on.
fn settings() -> Settings {
    Settings {
        substeps: 30,
        ..Settings::default()
    }
}

/// `substeps` substeps of the reference without skin, the seams solved once.
fn cpu_run(garment: &Garment, u: &Uniforms, substeps: u32) -> State {
    let cloth = garment.cloth();
    cloth
        .check(garment.vertex_count(), &mut Vec::new())
        .expect("a cloth the solver takes");
    let mut state = garment.state();
    for _ in 0..substeps {
        predict(&mut state, u);
        strain_colored(&mut state, &cloth, u);
        bend(&mut state, &cloth, u);
        links(&mut state, &cloth, u);
        bands(&mut state, &cloth, u);
        // `collide` would be here.
        velocity(&mut state, u);
    }
    assert!(state.is_finite());
    state
}

/// What a comparison measured.
#[derive(Clone, Copy, Debug)]
struct Gap {
    /// The widest difference of a coordinate between the GPU and the CPU, mm.
    pos: f32,
    /// The same for a velocity, mm/s.
    vel: f32,
    /// How far the vertex that moved most went on the CPU, mm: the test moved something.
    moved: f32,
}

fn widest(a: &[[f32; 4]], b: impl Iterator<Item = [f32; 4]>) -> f32 {
    a.iter()
        .zip(b)
        .flat_map(|(x, y)| (0..3).map(move |k| (x[k] - y[k]).abs()))
        .fold(0.0, f32::max)
}

/// Runs [`SUBSTEPS`] substeps of `settings` on the GPU, twice, and on the CPU. Checks that
/// the two runs give the same bytes, that nothing past the garment was written and that no
/// inverse area changed; returns how far the GPU is from the CPU.
fn compare(
    gpu: &Gpu,
    solver: &Solver,
    garment: &Garment,
    fabric: &Fabric,
    settings: &Settings,
    spare: usize,
) -> Gap {
    let u = Uniforms::new(fabric, settings);
    let set = SolverSet::of(gpu, garment, spare);
    set.set_uniforms(gpu, &u);
    let bindings = set.bind(gpu, solver);
    assert_eq!(
        bindings.workgroups(),
        set.vertex_count.div_ceil(WORKGROUP_SIZE)
    );
    let passes = Passes {
        substeps: SUBSTEPS,
        link_passes: 1,
    };
    set.step(gpu, solver, &bindings, passes, None);
    let (pos, vel) = (set.read(gpu, &set.positions), set.read(gpu, &set.vel));
    set.restart(gpu, garment);
    set.step(gpu, solver, &bindings, passes, None);
    for (first, buffer) in [(&pos, &set.positions), (&vel, &set.vel)] {
        let second = set.read(gpu, buffer);
        assert_eq!(
            bytemuck::cast_slice::<_, u8>(first),
            bytemuck::cast_slice::<_, u8>(&second),
            "two runs, two results"
        );
    }
    let n = garment.vertex_count();
    for buffer in [&set.positions, &set.vel, &set.disp, &set.delta] {
        let all = set.read(gpu, buffer);
        assert!(
            all[n..].iter().all(|e| *e == UNWRITTEN),
            "written past the end"
        );
    }
    let cpu = cpu_run(garment, &u, SUBSTEPS);
    for ((got, want), start) in pos.iter().zip(&cpu.pos).zip(&garment.positions) {
        assert!(got.iter().all(|x| x.is_finite()), "{got:?}");
        assert_eq!(got[3].to_bits(), want.w.to_bits(), "an inverse area moved");
        assert_eq!(got[3].to_bits(), start[3].to_bits());
    }
    assert!(vel[..n].iter().all(|v| v[3] == 0.0));
    let gap = Gap {
        pos: widest(&pos[..n], cpu.pos.iter().map(glam::Vec4::to_array)),
        vel: widest(&vel[..n], cpu.vel.iter().map(glam::Vec4::to_array)),
        moved: widest(&garment.positions, cpu.pos.iter().map(glam::Vec4::to_array)),
    };
    // The velocity is the displacement of the last substep over its duration: the same
    // tolerance on that displacement.
    assert!(gap.vel <= POSITION_TOL_MM * u.inv_dt, "{gap:?}");
    gap
}

fn mesh_of(sheet: &Sheet) -> SimMesh {
    SimMesh {
        rest: sheet.xy.iter().map(|p| DVec2::new(p.x, -p.y)).collect(),
        fabric: sheet.xy.clone(),
        triangles: sheet.tris.as_chunks::<3>().0.to_vec(),
        ..SimMesh::default()
    }
}

fn packed(pieces: &[PackPiece<'_>], positions: Positions<'_>, links: &[Link]) -> Garment {
    let mut garment = Garment::new();
    pack(
        &PackInput {
            pieces,
            positions,
            metric0: Metric::Paper,
            links,
            tri_order: ColorOrder::Ascending,
            tri_rounds: ROUNDS_NONE,
        },
        &mut PackWorkspace::new(),
        &mut garment,
    )
    .expect("a garment");
    garment
}

/// A lattice of 70 × 45 squares of 10 mm round the origin (the pelvis, D65), where
/// `place(x, y)` puts its point `(x, y)`; the top row pinned.
fn lattice(diagonals: Diagonals, place: impl Fn(f64, f64) -> DVec3) -> Garment {
    let sheet = Sheet::new(70, 45, 10.0, diagonals);
    let mesh = mesh_of(&sheet);
    let start: Vec<DVec3> = sheet
        .xy
        .iter()
        .map(|p| place(p.x - 350.0, p.y - 225.0))
        .collect();
    let mut garment = packed(
        &[PackPiece {
            mesh: &mesh,
            piece: 0,
        }],
        Positions::F64(&start),
        &[],
    );
    for i in 0..=sheet.nx {
        garment.positions[sheet.index(i, sheet.ny)][3] = 0.0;
    }
    assert!(
        !garment
            .vertex_count()
            .is_multiple_of(WORKGROUP_SIZE as usize),
        "the last workgroup is partly empty"
    );
    garment
}

/// Every shader binds what the table of the packed garment says, under the limit of
/// WebGPU, and nothing outside its profile.
#[test]
fn the_passes_bind_what_the_table_says() {
    let shaders = [
        ("predict", include_str!("../src/shaders/predict.wgsl")),
        ("strain", include_str!("../src/shaders/strain.wgsl")),
        ("bend", include_str!("../src/shaders/bend.wgsl")),
        ("apply", include_str!("../src/shaders/apply.wgsl")),
        ("links", include_str!("../src/shaders/sew.wgsl")),
        ("bands", include_str!("../src/shaders/band.wgsl")),
        ("collide", include_str!("../src/shaders/collide.wgsl")),
        ("velocity", include_str!("../src/shaders/velocity.wgsl")),
        ("weld_speeds", include_str!("../src/shaders/sew_speed.wgsl")),
        ("mirror", include_str!("../src/shaders/mirror.wgsl")),
    ];
    for (name, source) in shaders {
        let pass = PASSES.iter().find(|p| p.name == name).expect("the pass");
        let bound = source.matches("var<storage").count();
        assert_eq!(bound, pass.storage_buffers(), "{name}");
        assert!(bound <= MAX_STORAGE_BUFFERS);
        let written = source.matches("var<storage, read_write>").count();
        assert_eq!(written, pass.writes.len(), "{name} writes");
        assert!(source.contains(&format!("@workgroup_size({WORKGROUP_SIZE})")));
        // One bind group, no extension, no immediate data: the profile of the web.
        assert!(!source.contains("@group(1)"), "{name}");
        for word in [
            "enable ",
            "requires ",
            "var<immediate>",
            "var<push_constant>",
        ] {
            assert!(!source.contains(word), "{name} uses `{word}`");
        }
        // The field of the skin is the only texture, read without a sampler (M4-T15).
        let textures = source.matches("texture_3d<f32>;").count();
        assert_eq!(textures, usize::from(name == "collide"), "{name}");
        assert!(!source.contains(": sampler"), "{name} binds a sampler");
    }
    assert_eq!(LABEL, "sim.solve");
}

/// A lattice waved in both directions and hung from its top row, of each kind of
/// diagonals: stretched up to a fifth where the wave is steep, bent everywhere.
#[test]
fn a_hung_lattice_follows_the_cpu() {
    let Some((gpu, solver)) = gpu() else {
        return;
    };
    for diagonals in [Diagonals::Same, Diagonals::Alternate] {
        for amplitude in [10.0, 40.0] {
            let garment = lattice(diagonals, |x, y| {
                DVec3::new(x, y, amplitude * (x / 60.0).sin() * (y / 85.0).cos())
            });
            let gap = compare(gpu, solver, &garment, &Fabric::TELA, &settings(), 100);
            eprintln!(
                "lattice {diagonals:?}, wave {amplitude} mm: {} vertices, {} colours, {gap:?}",
                garment.vertex_count(),
                garment.tri_colors.len() - 1,
            );
            assert!(gap.moved > 0.1, "nothing moved: {gap:?}");
            assert!(gap.pos <= POSITION_TOL_MM, "{gap:?}");
        }
    }
}

/// Pieces from the triangulation, one mirrored and one unfolded, wrapped round a cylinder
/// and stretched by a twentieth round it. Unsewn: `tests/gpu_sew.rs` has the same garment
/// with its seams and its cord.
#[test]
fn a_garment_of_several_pieces_follows_the_cpu() {
    let Some((gpu, solver)) = gpu() else {
        return;
    };
    let (meshes, _) = garment_parts();
    let pieces: Vec<PackPiece<'_>> = meshes
        .iter()
        .zip([4, 4, 9, 2])
        .map(|(mesh, piece)| PackPiece { mesh, piece })
        .collect();
    let radius = 200.0_f64;
    let start: Vec<DVec3> = pieces
        .iter()
        .flat_map(|p| &p.mesh.fabric)
        .map(|uv| {
            let a = uv.x / radius;
            DVec3::new(a.sin(), 0.0, a.cos()) * (1.05 * radius) + DVec3::new(0.0, uv.y - 300.0, 0.0)
        })
        .collect();
    let garment = packed(&pieces, Positions::F64(&start), &[]);
    let gap = compare(gpu, solver, &garment, &Fabric::TELA, &settings(), 0);
    eprintln!(
        "garment: {} vertices, {} triangles, {} colours, {gap:?}",
        garment.vertex_count(),
        garment.triangle_count(),
        garment.tri_colors.len() - 1,
    );
    assert!(gap.moved > 0.1, "nothing moved: {gap:?}");
    assert!(gap.pos <= POSITION_TOL_MM, "{gap:?}");
}

/// The garment of `made` sewn by `seams`, wrapped round a cylinder whose girth is `girth`
/// times `paper_mm`, the width of the garment on the table, with its tapes and their
/// weight (D83).
fn wrapped(
    made: &[Made],
    seams: &[mou_pattern::seams::Seam],
    paper_mm: f64,
    girth: f64,
) -> Garment {
    let mut dressed = dress(made, seams, 10.0);
    let worn = worn_meshes(made, &dressed.meshes);
    let radius = girth * paper_mm / TAU;
    let pose: Vec<[f32; 3]> = worn
        .iter()
        .flat_map(|mesh| &mesh.rest)
        .map(|q| {
            let a = TAU * q.x / paper_mm;
            (DVec3::new(a.sin() * radius, 200.0 - q.y, a.cos() * radius))
                .as_vec3()
                .to_array()
        })
        .collect();
    dressed.loops.classify(&pose);
    taped(&worn, &pose, &dressed.sewing, Some(&dressed.loops))
}

/// A tube in one piece: its top is a loop through the seam, taut and weighted. With the
/// girth a thousandth over the tape the solve is the whole one; a fiftieth over, it is cut
/// at the limit of D85.
#[test]
fn a_taut_weighted_tape_across_a_seam_follows_the_cpu() {
    let Some((gpu, solver)) = gpu() else {
        return;
    };
    let made = [Made::new(rect(0.0, 0.0, 600.0, 400.0))];
    let seams = [join((0, RIGHT), (0, LEFT))];
    for girth in [1.001, 1.02] {
        let garment = wrapped(&made, &seams, 600.0, girth);
        // The top is high (taped and weighted), the bottom bare.
        assert_eq!(garment.bands.len(), 1);
        let band = garment.bands[0];
        let ring = &garment.band_vertices[band.first as usize..][..band.count as usize];
        assert_eq!(ring.iter().filter(|v| **v & BAND_JUMP != 0).count(), 1);
        let on_tape = garment.positions[(ring[0] & !BAND_JUMP) as usize][3];
        let bare = garment.positions.iter().map(|p| p[3]).fold(0.0, f32::max);
        assert!(on_tape < 0.1 * bare, "the tape weighs");

        // The tape alone moves the rim: without it the CPU ends elsewhere.
        let u = Uniforms::new(&Fabric::TELA, &settings());
        let mut untaped = garment.clone();
        untaped.bands.clear();
        untaped.band_vertices.clear();
        let (with, without) = (
            cpu_run(&garment, &u, SUBSTEPS),
            cpu_run(&untaped, &u, SUBSTEPS),
        );
        let pulled = widest(
            &with
                .pos
                .iter()
                .map(glam::Vec4::to_array)
                .collect::<Vec<_>>(),
            without.pos.iter().map(glam::Vec4::to_array),
        );
        assert!(pulled > 0.01, "the tape is slack: {pulled}");

        let gap = compare(gpu, solver, &garment, &Fabric::TELA, &settings(), 7);
        eprintln!(
            "tube, girth ×{girth}: {} vertices, loop of {}, tape pulls {pulled:.3} mm, {gap:?}",
            garment.vertex_count(),
            band.count,
        );
        assert!(gap.pos <= POSITION_TOL_MM, "{gap:?}");
    }
}

/// The same with loops of every length where the shader changes how it goes round them: a vertex
/// more or less than the invocations of a workgroup, and more than the four vertices each of them
/// has room for (256), which one invocation walks alone.
#[test]
fn a_tape_of_any_length_follows_the_cpu() {
    let Some((gpu, solver)) = gpu() else {
        return;
    };
    let seams = [join((0, RIGHT), (0, LEFT))];
    let mut lengths = Vec::new();
    for width in [
        610.0, 620.0, 630.0, 640.0, 650.0, 2530.0, 2540.0, 2550.0, 2560.0, 2570.0,
    ] {
        let made = [Made::new(rect(0.0, 0.0, width, 400.0))];
        let garment = wrapped(&made, &seams, width, 1.001);
        let gap = compare(gpu, solver, &garment, &Fabric::TELA, &settings(), 7);
        lengths.push(garment.bands[0].count);
        eprintln!("loop of {}: {gap:?}", garment.bands[0].count);
        assert!(gap.pos <= POSITION_TOL_MM, "{width}: {gap:?}");
    }
    for most in [64, 256] {
        assert!(
            lengths.contains(&most) && lengths.contains(&(most + 1)),
            "{lengths:?}"
        );
    }
}

/// Loops solved at once keep out of one another's way, whichever way each is walked: a loop too long to
/// share (over 256 vertices) among shorter ones, whose terms go through the same buffer. Where a loop
/// starts is turned, for what two loops could write in one place hangs on it, and a race does not
/// show every time.
#[test]
fn long_and_short_tapes_in_one_garment_follow_the_cpu() {
    let Some((gpu, solver)) = gpu() else {
        return;
    };
    let u = Uniforms::new(&Fabric::TELA, &settings());
    let passes = Passes {
        substeps: SUBSTEPS,
        link_passes: 1,
    };
    let mut off = Vec::new();
    for widths in [
        &[2700.0, 640.0, 2400.0, 2400.0, 1200.0][..],
        &[640.0, 2700.0, 640.0, 2800.0, 1200.0],
    ] {
        // Tubes in one piece, one inside the other, each with a taut tape at the top.
        let made: Vec<Made> = (widths.iter())
            .map(|w| Made::new(rect(0.0, 0.0, *w, 400.0)))
            .collect();
        let seams: Vec<_> = (0..made.len())
            .map(|k| join((k as _, RIGHT), (k as _, LEFT)))
            .collect();
        let mut dressed = dress(&made, &seams, 10.0);
        let worn = worn_meshes(&made, &dressed.meshes);
        let mut pose: Vec<[f32; 3]> = Vec::new();
        for (mesh, w) in worn.iter().zip(widths) {
            let radius = 1.001 * w / TAU;
            pose.extend(mesh.rest.iter().map(|q| {
                let a = TAU * q.x / w;
                (DVec3::new(a.sin() * radius, 200.0 - q.y, a.cos() * radius))
                    .as_vec3()
                    .to_array()
            }));
        }
        dressed.loops.classify(&pose);
        let base = taped(&worn, &pose, &dressed.sewing, Some(&dressed.loops));
        assert_eq!(base.bands.len(), widths.len());
        assert!(base.bands.iter().any(|b| b.count > 256));
        assert!(base.bands.iter().any(|b| b.count <= 256));
        for turn in 0..32_usize {
            let mut garment = base.clone();
            for band in &base.bands {
                let ring = &mut garment.band_vertices[band.first as usize..][..band.count as usize];
                ring.rotate_left(9 * turn % band.count as usize);
            }
            let set = SolverSet::of(gpu, &garment, 7);
            set.set_uniforms(gpu, &u);
            let bindings = set.bind(gpu, solver);
            set.step(gpu, solver, &bindings, passes, None);
            let pos = set.read(gpu, &set.positions);
            let cpu = cpu_run(&garment, &u, SUBSTEPS);
            let gap = widest(
                &pos[..garment.vertex_count()],
                cpu.pos.iter().map(glam::Vec4::to_array),
            );
            // Not `>` turned round: what is not a number is off too.
            #[allow(clippy::neg_cmp_op_on_partial_ord)]
            if !(gap <= POSITION_TOL_MM) {
                off.push((widths[0], turn, gap));
            }
        }
    }
    assert!(off.is_empty(), "(first width, turn, mm off): {off:?}");
}

/// A skirt of a piece on the fold and one cut twice, open at the back, with a gathered
/// hem: a weighted tape at the waist through three seams and a cord at the hem, which is
/// half way to its length (the ramp).
#[test]
fn a_skirt_with_a_waist_and_a_cord_follows_the_cpu() {
    let Some((gpu, solver)) = gpu() else {
        return;
    };
    let made = [
        Made::new(rect(0.0, 0.0, 300.0, 400.0))
            .centre(LEFT, CentreKind::Fold)
            .gathered(BOTTOM, 1.5),
        Made::new(rect(300.0, 0.0, 300.0, 400.0))
            .centre(RIGHT, CentreKind::Open)
            .gathered(BOTTOM, 1.5)
            .copied(),
    ];
    let seams = [join((0, RIGHT), (1, LEFT))];
    let garment = wrapped(&made, &seams, 1200.0, 1.01);
    assert_eq!(garment.bands.len(), 2);
    assert!(garment.bands.iter().any(|b| b.rest1 < b.rest0), "a cord");
    let jumps = garment
        .band_vertices
        .iter()
        .filter(|v| **v & BAND_JUMP != 0)
        .count();
    assert_eq!(jumps, 6, "three seams, crossed by both loops");
    let settings = Settings {
        ramp: 0.5,
        compression: COMPRESSION_SOFT,
        ..settings()
    };
    let gap = compare(gpu, solver, &garment, &Fabric::TELA, &settings, 0);
    eprintln!(
        "skirt: {} vertices, {} colours, {gap:?}",
        garment.vertex_count(),
        garment.tri_colors.len() - 1,
    );
    assert!(gap.moved > 0.1, "nothing moved: {gap:?}");
    assert!(gap.pos <= POSITION_TOL_MM, "{gap:?}");
}

/// The lattice pushed narrower along the weft by the factor `squeeze`, gently waved.
fn squeezed(squeeze: f64) -> Garment {
    lattice(Diagonals::Same, |x, y| {
        DVec3::new(squeeze * x, y, 10.0 * (x / 60.0).sin() * (y / 85.0).cos())
    })
}

/// A lattice pushed a tenth narrower along the weft, with the compression of D79: the
/// threads give way a thousand times more easily pushed than pulled, on the GPU as on the
/// CPU.
#[test]
fn soft_compression_follows_the_cpu() {
    let Some((gpu, solver)) = gpu() else {
        return;
    };
    let garment = squeezed(0.9);
    let soft = Settings {
        compression: COMPRESSION_SOFT,
        ..settings()
    };
    // The switch is taken: with the compression off the CPU ends elsewhere.
    let run = |settings: &Settings| {
        let state = cpu_run(&garment, &Uniforms::new(&Fabric::TELA, settings), SUBSTEPS);
        state
            .pos
            .iter()
            .map(glam::Vec4::to_array)
            .collect::<Vec<_>>()
    };
    let apart = widest(&run(&soft), run(&settings()).into_iter());
    assert!(apart > 1.0, "the compression changes nothing: {apart}");

    let gap = compare(gpu, solver, &garment, &Fabric::TELA, &soft, 100);
    eprintln!("compression ×{COMPRESSION_SOFT}: {gap:?}; off it ends {apart:.2} mm away");
    assert!(gap.pos <= POSITION_TOL_MM, "{gap:?}");
    // And off, where every thread pushes back, on a start squeezed by 3%: at 10% the
    // sheet buckles and no two runs stay together (`a_buckling_sheet_is_not_compared`).
    let gap = compare(gpu, solver, &squeezed(0.97), &Fabric::TELA, &settings(), 0);
    eprintln!("compression off, squeezed by 3%: {gap:?}");
    assert!(gap.pos <= POSITION_TOL_MM, "{gap:?}");
}

/// Why the comparisons above start from states the cloth can hold. A sheet squeezed by a
/// tenth with the compression off buckles: every substep multiplies a difference by 1.4
/// to 2, whoever made it. Measured on Metal (Apple M6): the GPU is 2.0·10⁻³ mm from the
/// CPU after ten substeps, and the CPU 0.8·10⁻³ mm from itself started one unit in the
/// last place away in one coordinate of one vertex in a hundred; after one substep both
/// are at 3·10⁻⁵ mm. So the distance is rounding amplified by the state, not a pass that
/// differs: a diagnosis that prints, not a bound.
///
/// `cargo test -p mou-sim --features gpu --test gpu_solver buckling -- --ignored --nocapture`
#[test]
#[ignore = "a diagnosis that prints: a buckling sheet amplifies rounding"]
fn a_buckling_sheet_is_not_compared() {
    let Some((gpu, solver)) = gpu() else {
        return;
    };
    let array = |state: &State| {
        state
            .pos
            .iter()
            .map(glam::Vec4::to_array)
            .collect::<Vec<_>>()
    };
    for squeeze in [0.9, 0.97] {
        let garment = squeezed(squeeze);
        let u = Uniforms::new(&Fabric::TELA, &settings());
        let set = SolverSet::of(gpu, &garment, 0);
        set.set_uniforms(gpu, &u);
        let bindings = set.bind(gpu, solver);
        let mut nudged = garment.clone();
        for p in nudged.positions.iter_mut().step_by(100) {
            p[0] = f32::from_bits(p[0].to_bits() + 1);
        }
        for substeps in 1..=SUBSTEPS {
            set.restart(gpu, &garment);
            let passes = Passes {
                substeps,
                link_passes: 1,
            };
            set.step(gpu, solver, &bindings, passes, None);
            let cpu = array(&cpu_run(&garment, &u, substeps));
            let gap = widest(&set.read(gpu, &set.positions), cpu.iter().copied());
            let own = widest(&array(&cpu_run(&nudged, &u, substeps)), cpu.iter().copied());
            eprintln!(
                "squeezed ×{squeeze}, {substeps} substeps: GPU − CPU {gap:.1e} mm, \
                 CPU − CPU nudged {own:.1e} mm"
            );
        }
    }
}

/// A garment that starts from a metric that is not the paper (D61) and is a third of the
/// way back to it: the rest lengths of the threads and the rest shear come from
/// `metric0 + growth·(I − metric0)`, on the GPU as on the CPU.
#[test]
fn a_growing_metric_follows_the_cpu() {
    let Some((gpu, solver)) = gpu() else {
        return;
    };
    let mut garment = lattice(Diagonals::Alternate, |x, y| {
        DVec3::new(x, y, 10.0 * (x / 60.0).sin() * (y / 85.0).cos())
    });
    for (t, rest) in garment.tri_rest.iter_mut().enumerate() {
        // Squashed by a tenth to a fifth along the weft, a little along the warp, sheared.
        let wave = (t % 7) as f32 / 60.0;
        rest.metric0 = [0.64 + wave, 0.03 - wave / 4.0, 0.9];
    }
    let growing = Settings {
        growth: 0.3,
        compression: COMPRESSION_SOFT,
        ..settings()
    };
    // The growth is read: at the paper the CPU ends elsewhere.
    let run = |settings: &Settings| {
        let state = cpu_run(&garment, &Uniforms::new(&Fabric::TELA, settings), SUBSTEPS);
        let positions = state.pos.iter().map(glam::Vec4::to_array);
        positions.collect::<Vec<_>>()
    };
    let grown = Settings {
        growth: 1.0,
        ..growing
    };
    let apart = widest(&run(&growing), run(&grown).into_iter());
    assert!(apart > 1.0, "the growth changes nothing: {apart}");

    let gap = compare(gpu, solver, &garment, &Fabric::TELA, &growing, 0);
    eprintln!("growth 0.3 from a squashed metric: {gap:?}; grown it ends {apart:.2} mm away");
    assert!(gap.pos <= POSITION_TOL_MM, "{gap:?}");
}

/// A lattice of silk folded like a fan, every third column by `turn` degrees (0 flat): the
/// same lengths as flat, so a state the cloth can hold, with a wave along the folds.
fn fan(turn: f64) -> Garment {
    /// A leg of the fan, mm: three columns of the lattice.
    const LEG_MM: f64 = 30.0;
    let (sin, cos) = (0.5 * turn).to_radians().sin_cos();
    lattice(Diagonals::Alternate, |x, y| {
        let along = x + 350.0;
        let (leg, rest) = ((along / LEG_MM).floor(), along % LEG_MM);
        let up = if leg % 2.0 == 0.0 {
            rest
        } else {
            LEG_MM - rest
        };
        DVec3::new(
            along * cos - 100.0,
            y,
            up * sin + 2.0 * (y / 85.0).cos() * (x / 60.0).sin(),
        )
    })
}

/// A cloth folded past 105° is pushed open (`cpu::fold`) on the GPU as on the CPU: silk,
/// whole, folded like a fan by 115°, where the push fades in, and by 150°. And folded by 100°,
/// where nothing is pushed and the pass is the quadratic term alone.
#[test]
fn a_folded_lattice_follows_the_cpu() {
    let Some((gpu, solver)) = gpu() else {
        return;
    };
    let silk = FabricPreset::Seta.fabric();
    let whole = Settings {
        compression: COMPRESSION_SOFT,
        ..settings()
    };
    let not_whole = Settings {
        growth: 0.99 * FOLD_GROWTH,
        ..whole
    };
    let run = |garment: &Garment, settings: &Settings| {
        let state = cpu_run(garment, &Uniforms::new(&silk, settings), SUBSTEPS);
        let positions = state.pos.iter().map(glam::Vec4::to_array);
        positions.collect::<Vec<_>>()
    };
    for (turn, pushed) in [(100.0, false), (115.0, true), (150.0, true)] {
        let garment = fan(turn);
        // The folds are pushed: not whole, the CPU ends elsewhere. And only past 105°: up
        // to it the two end in the same place, to the bit.
        let apart = widest(
            &run(&garment, &whole),
            run(&garment, &not_whole).into_iter(),
        );
        assert_eq!(apart > 0.0, pushed, "a fan of {turn}°: {apart} mm");
        let gap = compare(gpu, solver, &garment, &silk, &whole, 100);
        eprintln!(
            "a fan of {turn}°: {gap:?}; with the folds not pushed it ends {apart:.3} mm away"
        );
        assert!(gap.moved > 0.1, "nothing moved: {gap:?}");
        assert!(gap.pos <= POSITION_TOL_MM, "{gap:?}");
        if pushed {
            assert!(apart > 100.0 * POSITION_TOL_MM, "pushed by {apart} mm only");
            // Not whole, the GPU too is the quadratic term alone.
            let gap = compare(gpu, solver, &garment, &silk, &not_whole, 0);
            eprintln!("a fan of {turn}°, not whole: {gap:?}");
            assert!(gap.pos <= POSITION_TOL_MM, "{gap:?}");
        }
    }
}

/// One triangle has neither hinges nor tapes: their dispatches are skipped and the rest
/// is still the CPU's.
#[test]
fn a_garment_without_hinges_or_tapes_skips_their_passes() {
    let Some((gpu, solver)) = gpu() else {
        return;
    };
    let mesh = SimMesh {
        rest: vec![DVec2::ZERO, DVec2::new(10.0, 0.0), DVec2::new(0.0, -10.0)],
        fabric: vec![DVec2::ZERO, DVec2::new(10.0, 0.0), DVec2::new(0.0, 10.0)],
        triangles: vec![[0, 1, 2]],
        ..SimMesh::default()
    };
    let start = [
        Vec3::ZERO,
        Vec3::new(11.0, 0.0, 0.0),
        Vec3::new(0.5, 10.0, 1.0),
    ];
    let mut garment = packed(
        &[PackPiece {
            mesh: &mesh,
            piece: 0,
        }],
        Positions::F32(&start),
        &[],
    );
    garment.positions[0][3] = 0.0;
    assert!(garment.hinges.is_empty() && garment.bands.is_empty());
    let set = SolverSet::of(gpu, &garment, 0);
    assert_eq!(set.plan.colours(), 1);
    assert_eq!(
        set.plan.dispatches_per_substep(1, false),
        3,
        "predict, strain, velocity"
    );
    let gap = compare(gpu, solver, &garment, &Fabric::TELA, &settings(), 3);
    eprintln!("one triangle: {gap:?}");
    assert!(gap.moved > 0.1 && gap.pos <= POSITION_TOL_MM, "{gap:?}");

    // A lattice has hinges: two dispatches more.
    let garment = lattice(Diagonals::Same, |x, y| DVec3::new(x, y, 0.0));
    let plan = SolverSet::of(gpu, &garment, 0).plan;
    assert_eq!(plan.colours() as usize, garment.tri_colors.len() - 1);
    assert_eq!(plan.dispatches_per_substep(1, false), plan.colours() + 4);
    // Without links their passes are nothing; the skin is its passes more.
    assert_eq!(plan.link_colours(), 0);
    assert_eq!(
        plan.dispatches_per_substep(2, true),
        plan.colours() + 4 + SKIN_PASSES
    );
}

/// What cannot be bound or planned is refused with its reason.
#[test]
fn buffers_that_do_not_hold_the_garment_are_refused() {
    let Some((gpu, solver)) = gpu() else {
        return;
    };
    let garment = lattice(Diagonals::Same, |x, y| DVec3::new(x, y, 0.0));
    let set = SolverSet::of(gpu, &garment, 0);
    let buffers = set.buffers();
    let bind = |buffers: &SolverBuffers<'_>, n| solver.bind(&gpu.device, buffers, n).err();
    assert_eq!(bind(&buffers, 0), Some(SolverError::Empty));
    assert_eq!(
        bind(&buffers, set.vertex_count + 1),
        Some(SolverError::BufferTooSmall)
    );
    assert_eq!(bind(&buffers, u32::MAX), Some(SolverError::TooManyVertices));
    assert_eq!(bind(&buffers, set.vertex_count), None);
    // A ranges buffer too short for the slots.
    let short = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("test.short"),
        size: RANGES_BYTES - 256,
        usage: UNIFORM_USAGES,
        mapped_at_creation: false,
    });
    let with_short = SolverBuffers {
        ranges: &short,
        ..buffers
    };
    assert_eq!(
        bind(&with_short, set.vertex_count),
        Some(SolverError::BufferTooSmall)
    );
    assert_eq!(
        Plan::write(&gpu.queue, &short, &garment),
        Err(SolverError::BufferTooSmall)
    );
    // Colours that are not ranges in order, and too many of them.
    let ranges = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("test.ranges"),
        size: RANGES_BYTES,
        usage: UNIFORM_USAGES,
        mapped_at_creation: false,
    });
    let mut bad = garment.clone();
    bad.tri_colors.swap(1, 2);
    assert_eq!(
        Plan::write(&gpu.queue, &ranges, &bad),
        Err(SolverError::Colours)
    );
    bad.tri_colors = (0..=MAX_COLORS as u32 + 1).collect();
    assert_eq!(
        Plan::write(&gpu.queue, &ranges, &bad),
        Err(SolverError::Colours)
    );
    bad.tri_colors.pop();
    assert!(Plan::write(&gpu.queue, &ranges, &bad).is_ok());
}

/// The step carries the timestamps of `sim.solve`: one query for all its dispatches.
#[test]
fn the_step_is_timed() {
    let Some((gpu, solver)) = gpu() else {
        return;
    };
    let Some(timer) = PassTimer::new(gpu) else {
        eprintln!("warning: no timestamp queries on this adapter, skipping");
        return;
    };
    let garment = lattice(Diagonals::Same, |x, y| DVec3::new(x, y, 0.0));
    let set = SolverSet::of(gpu, &garment, 0);
    set.set_uniforms(gpu, &Uniforms::new(&Fabric::TELA, &settings()));
    let bindings = set.bind(gpu, solver);
    let passes = Passes {
        substeps: 30,
        link_passes: 1,
    };
    // The first timestamps of a device may be missing: a few tries.
    let ms = (0..5).find_map(|_| {
        set.step(gpu, solver, &bindings, passes, Some(&timer));
        timer.wait(gpu)
    });
    let ms = ms.expect("the timestamps of the step");
    eprintln!(
        "{LABEL}: {ms:.3} ms for {} vertices, 30 substeps of {} dispatches",
        set.vertex_count,
        set.plan
            .dispatches_per_substep(passes.link_passes, bindings.collides())
    );
    assert!(ms > 0.0 && ms < 1000.0, "{ms}");
}
