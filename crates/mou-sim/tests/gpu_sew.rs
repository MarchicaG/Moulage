//! The seams and the cords on the GPU (M4-T16) against the reference on the CPU
//! (`mou_sim::cpu::links`), and with them the whole substep: every pass of `cpu::substep`,
//! the skin too.
//!
//! From the smallest case up: links that have nothing to pull along (two vertices together,
//! two pinned ends); a garment of several pieces with its seams open and its cord, closing
//! along the ramp; a skirt with seams, a cord and its tapes; the same skirt round a
//! cylinder, on the field of its skin. Each with the links solved once and twice a substep
//! (D86), within [`POSITION_TOL_MM`] of the reference after [`SUBSTEPS`] substeps and with
//! the same bytes at every run.
//!
//! Without a GPU adapter the tests print a warning and pass, unless `MOU_REQUIRE_GPU=1`.
#![cfg(all(feature = "gpu", not(target_arch = "wasm32")))]
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::float_cmp,
    clippy::similar_names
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
#[allow(dead_code)]
mod sdf_common;

use std::f64::consts::TAU;
use std::sync::OnceLock;

use cpu_common::{Diagonals, Sheet};
use glam::{DVec2, DVec3, Vec3, Vec4};
use gpu_common::{FieldSet, Gpu, SolverSet, UNWRITTEN, gpu_or_skip};
use loops_common::{BOTTOM, LEFT, Made, RIGHT, dress, join, packed as taped, rect, worn_meshes};
use mou_pattern::outline::CentreKind;
use mou_sim::color::{ColorOrder, MAX_COLORS, ROUNDS_NONE};
use mou_sim::cpu::{
    CLOTH_THICKNESS_MM, COMPRESSION_SOFT, Collider, Fabric, Link, NoCollider, SKIN_PASSES,
    Settings, State, StrainScheme, Tuning, Uniforms, mirror, substep_tuned, weld_speeds,
};
use mou_sim::gpu::solver::{Passes, Plan, RANGES_BYTES, Solver, SolverError, UNIFORM_USAGES};
use mou_sim::mesh::SimMesh;
use mou_sim::pack::{Garment, Metric, PackInput, PackPiece, PackWorkspace, Positions, pack};
use mou_sim::sdf::SdfGrid;
use parts::garment_parts;

/// How far a coordinate of a vertex of the GPU may be from that of the CPU after
/// [`SUBSTEPS`] substeps, mm: that of the other passes (`tests/gpu_solver.rs`).
const POSITION_TOL_MM: f32 = 1e-3;

/// Substeps compared (M4 plan, T16).
const SUBSTEPS: u32 = 10;

/// How far a pinned vertex or a pair that starts together may be from where it was, mm:
/// nothing may move them at all, on either side.
const STILL_MM: f32 = 0.0;

/// Radius of the cylinder the skirt is worn on, mm: the skirt of 1200 mm round it lies at
/// the thickness of the cloth from its skin.
const CYLINDER_RADIUS: f32 = 189.0;

fn gpu() -> Option<&'static (Gpu, Solver)> {
    static GPU: OnceLock<Option<(Gpu, Solver)>> = OnceLock::new();
    GPU.get_or_init(|| {
        let gpu = gpu_or_skip()?;
        let solver = Solver::new(&gpu.device);
        Some((gpu, solver))
    })
    .as_ref()
}

fn settings(ramp: f32) -> Settings {
    Settings {
        substeps: 30,
        ramp,
        compression: COMPRESSION_SOFT,
        ..Settings::default()
    }
}

/// [`SUBSTEPS`] whole substeps of the reference, the links solved `link_passes` times.
fn cpu_run<C: Collider>(garment: &Garment, u: &Uniforms, link_passes: u32, skin: &C) -> State {
    let cloth = garment.cloth();
    cloth
        .check(garment.vertex_count(), &mut Vec::new())
        .expect("a cloth the solver takes");
    let tuning = Tuning {
        link_passes,
        ..Tuning::OFF
    };
    let mut state = garment.state();
    for _ in 0..SUBSTEPS {
        substep_tuned(&mut state, &cloth, u, StrainScheme::Colored, &tuning, skin);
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
    /// How far the vertex that moved most went on the CPU, mm.
    moved: f32,
    /// How far the link farthest from its length now starts from it, and ends, mm (GPU).
    open: [f32; 2],
}

fn widest(a: &[[f32; 4]], b: impl Iterator<Item = [f32; 4]>) -> f32 {
    a.iter()
        .zip(b)
        .flat_map(|(x, y)| (0..3).map(move |k| (x[k] - y[k]).abs()))
        .fold(0.0, f32::max)
}

/// How far the link of `garment` farthest from its length at `ramp` is from it, mm.
fn open(garment: &Garment, positions: &[[f32; 4]], ramp: f32) -> f32 {
    let at = |v: u32| Vec4::from(positions[v as usize]).truncate();
    garment
        .links
        .iter()
        .map(|l| (at(l.a).distance(at(l.b)) - (l.rest0 + ramp * (l.rest1 - l.rest0))).abs())
        .fold(0.0, f32::max)
}

/// Runs [`SUBSTEPS`] whole substeps on the GPU, twice, and on the CPU, with the skin of
/// `grid` if there is one. Checks that the two runs give the same bytes, that nothing past
/// the garment was written and that no inverse area changed; returns the positions of the
/// GPU and how far they are from the CPU's.
fn compare(
    gpu: &Gpu,
    solver: &Solver,
    garment: &Garment,
    settings: &Settings,
    link_passes: u32,
    grid: Option<&SdfGrid>,
) -> (Vec<[f32; 4]>, Gap) {
    let spare = 5;
    let u = Uniforms::new(&Fabric::TELA, settings);
    let mut set = SolverSet::of(gpu, garment, spare);
    set.field = grid.map(|grid| FieldSet::of(gpu, grid));
    set.set_uniforms(gpu, &u);
    let bindings = set.bind(gpu, solver);
    assert_eq!(bindings.collides(), grid.is_some());
    let passes = Passes {
        substeps: SUBSTEPS,
        link_passes,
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
    let cpu = match grid {
        Some(grid) => cpu_run(garment, &u, link_passes, grid),
        None => cpu_run(garment, &u, link_passes, &NoCollider),
    };
    for ((got, want), start) in pos.iter().zip(&cpu.pos).zip(&garment.positions) {
        assert!(got.iter().all(|x| x.is_finite()), "{got:?}");
        assert_eq!(got[3].to_bits(), want.w.to_bits(), "an inverse area moved");
        assert_eq!(got[3].to_bits(), start[3].to_bits());
    }
    let gap = Gap {
        pos: widest(&pos[..n], cpu.pos.iter().map(Vec4::to_array)),
        vel: widest(&vel[..n], cpu.vel.iter().map(Vec4::to_array)),
        moved: widest(&garment.positions, cpu.pos.iter().map(Vec4::to_array)),
        open: [
            open(garment, &garment.positions, settings.ramp),
            open(garment, &pos, settings.ramp),
        ],
    };
    assert!(gap.vel <= POSITION_TOL_MM * u.inv_dt, "{gap:?}");
    (pos, gap)
}

/// Both numbers of passes of D86 on `garment`: each within the tolerance of the reference,
/// and the second pass read (the two end apart).
fn once_and_twice(
    gpu: &Gpu,
    solver: &Solver,
    name: &str,
    garment: &Garment,
    settings: &Settings,
    grid: Option<&SdfGrid>,
) -> [Gap; 2] {
    let (once, one) = compare(gpu, solver, garment, settings, 1, grid);
    let (twice, two) = compare(gpu, solver, garment, settings, 2, grid);
    let apart = widest(&once, twice.iter().copied());
    eprintln!(
        "{name}: {} vertices, {} links in {} colours, {} tapes\n  once: {one:?}\n  twice: \
         {two:?}\n  once − twice {apart:.4} mm",
        garment.vertex_count(),
        garment.links.len(),
        garment.link_colors.len() - 1,
        garment.bands.len(),
    );
    for gap in [one, two] {
        assert!(gap.moved > 0.1, "nothing moved: {gap:?}");
        assert!(gap.pos <= POSITION_TOL_MM, "{gap:?}");
    }
    assert!(apart > 10.0 * POSITION_TOL_MM, "the second pass is not run");
    [one, two]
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

/// The shader binds what the table of the packed garment says for the links.
#[test]
fn the_pass_binds_three_storage_buffers() {
    let source = include_str!("../src/shaders/sew.wgsl");
    let pass = mou_sim::pack::PASSES
        .iter()
        .find(|p| p.name == "links")
        .expect("the pass");
    assert_eq!(source.matches("var<storage").count(), 3);
    assert_eq!(pass.storage_buffers(), 3);
    assert_eq!(source.matches("var<storage, read_write>").count(), 2);
    assert_eq!(source.matches("var<uniform>").count(), 2);
}

/// Links with nothing to pull along. Two sheets one on the other, hung from their top rows
/// and sewn down their left sides: every pair starts together and at its length, and has
/// no direction. A link between two pinned vertices far from its length, one from a pinned
/// vertex to a free one, and one whose two ends start at the same point with a length to
/// reach: none makes a number that is not one, the pinned stay and the GPU is the CPU.
#[test]
fn links_without_a_direction_or_a_free_end_follow_the_cpu() {
    let Some((gpu, solver)) = gpu() else {
        return;
    };
    let n = 20;
    let sheet = Sheet::new(n, n, 10.0, Diagonals::Same);
    let mesh = mesh_of(&sheet);
    let pieces = [
        PackPiece {
            mesh: &mesh,
            piece: 0,
        },
        PackPiece {
            mesh: &mesh,
            piece: 1,
        },
    ];
    let one: Vec<Vec3> = sheet
        .upright()
        .iter()
        .map(|p| *p - Vec3::new(100.0, 100.0, 0.0))
        .collect();
    let start: Vec<Vec3> = one.iter().chain(&one).copied().collect();
    let second = sheet.vertex_count();
    let at = |i: usize, j: usize| sheet.index(i, j) as u32;
    let link = |a: u32, b: u32, rest0: f32, rest1: f32| Link { a, b, rest0, rest1 };
    // The seam down the left side, closed: the top pair is pinned at both ends.
    let mut links: Vec<Link> = (0..=n)
        .map(|j| link(at(0, j), second as u32 + at(0, j), 0.0, 0.0))
        .collect();
    // Two pinned vertices 20 mm apart asked to be at 5.
    links.push(link(at(5, n), at(7, n), 5.0, 5.0));
    // A pinned vertex and the free one under it, 10 mm apart: a cord from 12 to 8. On both
    // sheets, so that they stay one on the other to the bit.
    for sheet in [0, second as u32] {
        links.push(link(sheet + at(n, n), sheet + at(n, n - 1), 12.0, 8.0));
    }
    // Two free vertices at the same point asked to be 3 mm apart: no direction to part
    // them along.
    links.push(link(at(10, 5), second as u32 + at(10, 5), 3.0, 3.0));
    let mut garment = packed(&pieces, Positions::F32(&start), &links);
    for piece in [0, second] {
        for i in 0..=n {
            garment.positions[piece + sheet.index(i, n)][3] = 0.0;
        }
    }
    let settings = settings(0.5);
    // Links that share no vertex and nothing else that pulls them: the second pass finds
    // them solved, so once and twice are not told apart here.
    let (pos, one) = compare(gpu, solver, &garment, &settings, 1, None);
    let (_, two) = compare(gpu, solver, &garment, &settings, 2, None);
    eprintln!("two sheets: once {one:?}\n  twice {two:?}");
    for gap in [one, two] {
        assert!(gap.moved > 0.1, "nothing moved: {gap:?}");
        assert!(gap.pos <= POSITION_TOL_MM, "{gap:?}");
    }
    for (got, start) in pos.iter().zip(&garment.positions) {
        if start[3] == 0.0 {
            assert!(widest(&[*got], [*start].into_iter()) <= STILL_MM, "pinned");
        }
    }
    // The pairs that start together are still together: the sheets fall as one. The pair
    // asked to part has no direction and stays too.
    for j in 0..=n {
        let (a, b) = (sheet.index(0, j), second + sheet.index(0, j));
        assert!(
            widest(&[pos[a]], [pos[b]].into_iter()) <= STILL_MM,
            "row {j}"
        );
    }
    let (a, b) = (sheet.index(10, 5), second + sheet.index(10, 5));
    assert!(widest(&[pos[a]], [pos[b]].into_iter()) <= STILL_MM);
    // The cord pulled its free end up towards the pinned one.
    let (top, under) = (pos[sheet.index(n, n)], pos[sheet.index(n, n - 1)]);
    let length = Vec4::from(top)
        .truncate()
        .distance(Vec4::from(under).truncate());
    assert!((length - 10.0).abs() < 0.05, "the cord is at {length}");
    assert!(one.open[0] > 14.9, "{one:?}");
}

/// The garment of `tests/gpu_common/parts.rs`: four pieces from the triangulation wrapped
/// round a cylinder, each drawn in towards its own middle so that its seams start open,
/// and its cord. The links start from the pose (D63, D93) and the ramp is a hundredth of
/// the way: the widest seam closes by 3.8 mm in the first substep (in the product the
/// ramp grows over the frames of the closing, D63).
#[test]
fn a_garment_of_several_pieces_is_sewn_as_on_the_cpu() {
    let Some((gpu, solver)) = gpu() else {
        return;
    };
    let (meshes, mut links) = garment_parts();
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
    // Where the ramp starts from: the pose.
    for link in &mut links {
        let (a, b) = (start[link.a as usize], start[link.b as usize]);
        link.rest0 = a.distance(b) as f32;
    }
    let seams = links.iter().filter(|l| l.rest1 == 0.0);
    let widest_seam = seams.map(|l| l.rest0).fold(0.0, f32::max);
    let garment = packed(&pieces, Positions::F64(&start), &links);
    assert!(garment.links.len() > 10, "sewn");
    assert!(garment.link_colors.len() > 2, "more than one colour");
    let ramp = 0.01;
    let gaps = once_and_twice(gpu, solver, "pieces", &garment, &settings(ramp), None);
    eprintln!("  widest seam in the pose {widest_seam:.2} mm");
    for gap in gaps {
        // The links start `ramp` of their way from their length and end nearer to it.
        assert!(gap.open[0] > 0.5, "nothing to close: {gap:?}");
        assert!(gap.open[1] < 0.5 * gap.open[0], "not closed: {gap:?}");
    }
}

/// A skirt of a piece on the fold and one cut twice, open at the back, with a gathered
/// hem: seams, a cord at the hem with its tape and a weighted tape at the waist. Worn
/// round the z axis at `radius`, every piece drawn in by `draw` towards its own middle so
/// that the seams start open; the links start from the pose.
fn skirt(radius: f64, draw: f64) -> Garment {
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
    let paper_mm = 1200.0;
    let mut dressed = dress(&made, &seams, 10.0);
    let worn = worn_meshes(&made, &dressed.meshes);
    let pose: Vec<[f32; 3]> = worn
        .iter()
        .flat_map(|mesh| {
            let middle = mesh.rest.iter().map(|q| q.x).sum::<f64>() / mesh.rest.len() as f64;
            mesh.rest.iter().map(move |q| {
                let a = TAU * (middle + (q.x - middle) * (1.0 - draw)) / paper_mm;
                DVec3::new(a.sin() * radius, a.cos() * radius, 200.0 - q.y)
                    .as_vec3()
                    .to_array()
            })
        })
        .collect();
    let pose4: Vec<Vec4> = pose.iter().map(|p| Vec3::from(*p).extend(0.0)).collect();
    dressed.sewing.set_start(&pose4);
    dressed.loops.classify(&pose);
    let garment = taped(&worn, &pose, &dressed.sewing, Some(&dressed.loops));
    assert!(!garment.bands.is_empty(), "taped");
    assert!(garment.links.iter().any(|l| l.rest1 > 0.0), "a cord");
    assert!(garment.links.iter().any(|l| l.rest1 == 0.0), "a seam");
    garment
}

/// The skirt in the air: seams, cord and tapes together.
#[test]
fn a_skirt_with_seams_a_cord_and_tapes_follows_the_cpu() {
    let Some((gpu, solver)) = gpu() else {
        return;
    };
    let garment = skirt(1200.0 / TAU, 0.01);
    let gaps = once_and_twice(gpu, solver, "skirt", &garment, &settings(0.2), None);
    for gap in gaps {
        assert!(gap.open[0] > 0.2, "nothing to close: {gap:?}");
    }
}

/// The whole substep: the skirt lying round a cylinder at the thickness of the cloth from
/// the field of its skin, so that every pass has work — the top rests and is held, the
/// sides slide, what is under hangs, the seams close, the cord gathers the hem, the tapes
/// hold. The reference is `cpu::substep` itself on the same field.
#[test]
fn the_whole_substep_on_a_skin_follows_the_cpu() {
    let Some((gpu, solver)) = gpu() else {
        return;
    };
    let shape = sdf_common::cylinder(CYLINDER_RADIUS, 300.0, 256);
    let grid = SdfGrid::build(&shape.pos, &shape.tris);
    assert!(!grid.is_empty());
    let mut garment = skirt(f64::from(CYLINDER_RADIUS + CLOTH_THICKNESS_MM), 0.01);
    // Every vertex at the thickness from the skin of the field, which is not the
    // cylinder's to a tenth of a millimetre.
    let mut touching = 0;
    for p in &mut garment.positions {
        let on = (0..8).fold(Vec3::new(p[0], p[1], p[2]), |q, _| {
            let (d, n) = Collider::sample(&grid, q);
            q + n * (CLOTH_THICKNESS_MM - d)
        });
        p[..3].copy_from_slice(&on.to_array());
        touching += usize::from(on.y > 0.0);
    }
    assert!(touching > 500, "little of it rests: {touching}");
    let name = "skirt on a cylinder";
    let gaps = once_and_twice(gpu, solver, name, &garment, &settings(0.2), Some(&grid));
    // The skin is there: without it the same skirt ends elsewhere.
    let u = Uniforms::new(&Fabric::TELA, &settings(0.2));
    let (with, without) = (
        cpu_run(&garment, &u, 1, &grid),
        cpu_run(&garment, &u, 1, &NoCollider),
    );
    let held = with
        .pos
        .iter()
        .zip(&without.pos)
        .map(|(a, b)| a.truncate().distance(b.truncate()))
        .fold(0.0, f32::max);
    eprintln!("  the skin holds {held:.3} mm");
    assert!(held > 10.0 * POSITION_TOL_MM, "the skin does nothing");
    for gap in gaps {
        assert!(gap.open[0] > 0.2, "nothing to close: {gap:?}");
    }
}

/// The end of a step of a garment whose sewn vertices share their speed ([`cpu::weld_speeds`]):
/// that of the reference once the seams are closed, nothing before.
#[test]
fn one_speed_for_what_is_sewn_follows_the_cpu() {
    let Some((gpu, solver)) = gpu() else {
        return;
    };
    let mut garment = skirt(1200.0 / TAU, 0.0);
    garment.shared_speed = true;
    let passes = Passes {
        substeps: SUBSTEPS,
        link_passes: 1,
    };
    for ramp in [0.2, 1.0] {
        let u = Uniforms::new(&Fabric::TELA, &settings(ramp));
        let set = SolverSet::of(gpu, &garment, 3);
        set.set_uniforms(gpu, &u);
        let bindings = set.bind(gpu, solver);
        set.step(gpu, solver, &bindings, passes, None);
        let got = set.read(gpu, &set.vel);
        let mut cpu = cpu_run(&garment, &u, 1, &NoCollider);
        let before = cpu.vel.clone();
        weld_speeds(&mut cpu, &garment.cloth(), &u);
        let joined = before.iter().zip(&cpu.vel).filter(|(a, b)| a != b).count();
        assert_eq!(joined > 0, ramp >= 1.0, "{joined} speeds");
        let gap = widest(
            &got[..garment.vertex_count()],
            cpu.vel.iter().map(Vec4::to_array),
        );
        assert!(gap <= POSITION_TOL_MM * u.inv_dt, "ramp {ramp}: {gap} mm/s");
    }
}

/// The end of a step of a garment whose vertices have twins ([`mou_sim::cpu::mirror`]): the places
/// and the speeds of the reference, every vertex the image of its twin to the bit, and nothing
/// written past the garment. Any pairing does for the pass: here the first vertex with the last.
#[test]
fn the_two_halves_as_one_follow_the_cpu() {
    let Some((gpu, solver)) = gpu() else {
        return;
    };
    let mut garment = skirt(1200.0 / TAU, 0.0);
    let n = garment.vertex_count();
    assert!(!garment.mirrored());
    for (v, rest) in garment.rest.iter_mut().enumerate() {
        rest.twin = u32::try_from(n - v).expect("few vertices");
    }
    assert!(garment.mirrored());
    let passes = Passes {
        substeps: SUBSTEPS,
        link_passes: 1,
    };
    let u = Uniforms::new(&Fabric::TELA, &settings(1.0));
    let set = SolverSet::of(gpu, &garment, 3);
    assert!(set.plan.mirrors());
    set.set_uniforms(gpu, &u);
    let bindings = set.bind(gpu, solver);
    set.step(gpu, solver, &bindings, passes, None);
    let (pos, vel) = (set.read(gpu, &set.positions), set.read(gpu, &set.vel));

    let mut cpu = cpu_run(&garment, &u, 1, &NoCollider);
    let before = cpu.pos.clone();
    mirror(&mut cpu, &garment.rest);
    let moved = before
        .iter()
        .zip(&cpu.pos)
        .map(|(a, b)| a.distance(*b))
        .fold(0.0, f32::max);
    assert!(moved > 100.0, "the pass did nothing: {moved} mm");
    let gap = [
        widest(&pos[..n], cpu.pos.iter().map(Vec4::to_array)),
        widest(&vel[..n], cpu.vel.iter().map(Vec4::to_array)),
    ];
    assert!(gap[0] <= POSITION_TOL_MM, "{} mm", gap[0]);
    assert!(gap[1] <= POSITION_TOL_MM * u.inv_dt, "{} mm/s", gap[1]);
    for (v, w) in (0..n).zip((0..n).rev()) {
        let image = |of: &[[f32; 4]]| [-of[w][0], of[w][1], of[w][2]];
        assert_eq!(pos[v][..3], image(&pos), "vertex {v}");
        assert_eq!(vel[v][..3], image(&vel), "vertex {v}");
    }
    assert!(pos[n..].iter().all(|p| *p == UNWRITTEN));

    // A hand holds one half: a plan told so asks for no such pass.
    let mut free = set.plan;
    free.fall_free();
    assert!(!free.mirrors());
}

/// What a substep dispatches: the links once per colour and per pass, the skin once.
#[test]
fn the_plan_counts_the_links_and_the_skin() {
    let Some((gpu, _)) = gpu() else {
        return;
    };
    let garment = skirt(1200.0 / TAU, 0.0);
    let set = SolverSet::of(gpu, &garment, 0);
    let colours = garment.link_colors.len() as u32 - 1;
    assert!(colours >= 2);
    assert_eq!(set.plan.link_colours(), colours);
    let bare = set.plan.dispatches_per_substep(0, false);
    // Predict, the colours of the triangles, bend and apply, the tapes, velocity.
    assert_eq!(bare, set.plan.colours() + 5);
    assert_eq!(set.plan.dispatches_per_substep(1, false), bare + colours);
    assert_eq!(
        set.plan.dispatches_per_substep(2, false),
        bare + 2 * colours
    );
    assert_eq!(
        set.plan.dispatches_per_substep(2, true),
        bare + 2 * colours + SKIN_PASSES
    );

    // A garment without links has no colour of them.
    let mut unsewn = garment.clone();
    unsewn.links.clear();
    unsewn.link_colors.clear();
    let plan = SolverSet::of(gpu, &unsewn, 0).plan;
    assert_eq!(plan.link_colours(), 0);
    assert_eq!(plan.dispatches_per_substep(2, false), bare);

    // Colours of the links that are not ranges in order, and too many of them.
    let ranges = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("test.ranges"),
        size: RANGES_BYTES,
        usage: UNIFORM_USAGES,
        mapped_at_creation: false,
    });
    let mut bad = garment.clone();
    bad.link_colors.swap(1, 2);
    assert_eq!(
        Plan::write(&gpu.queue, &ranges, &bad),
        Err(SolverError::Colours)
    );
    bad.link_colors = (0..=MAX_COLORS as u32 + 1).collect();
    assert_eq!(
        Plan::write(&gpu.queue, &ranges, &bad),
        Err(SolverError::Colours)
    );
    bad.link_colors.pop();
    assert!(Plan::write(&gpu.queue, &ranges, &bad).is_ok());
}
