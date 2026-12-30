//! The collision with the skin on the GPU (M4-T15) against the reference on the CPU
//! (`mou_sim::cpu::collide`) reading the same field (`SdfGrid` as its `Collider`).
//!
//! From the smallest case up: the pass alone on a cloud of points; a sheet dropped on a
//! ball, never closer than the criterion to the true sphere; a sheet on a slope, held under
//! the angle of friction and sliding above it; whole substeps against the reference. And a
//! measure that prints (`--ignored`): the field read by hand against the field read through
//! a sampler, how far each is from the CPU and what each costs.
//!
//! Without a GPU adapter the tests print a warning and pass, unless `MOU_REQUIRE_GPU=1`.
#![cfg(all(feature = "gpu", not(target_arch = "wasm32")))]
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::float_cmp,
    clippy::similar_names
)]

mod cpu_common;
mod gpu_common;
#[allow(dead_code)]
mod sdf_common;

use std::num::NonZeroU64;
use std::sync::OnceLock;

use cpu_common::{Diagonals, Sheet};
use glam::{DVec2, DVec3, Vec3, Vec3A, Vec4};
use gpu_common::{FieldSet, Gpu, PassTimer, SolverSet, UNWRITTEN, gpu_or_skip, read};
use mou_sim::color::{ColorOrder, ROUNDS_NONE};
use mou_sim::cpu::{
    CLOTH_THICKNESS_MM, Collider, Fabric, GRAVITY_MM_S2, SKIN_PASSES, Settings, State,
    StrainScheme, Uniforms, bands, bend, collide, predict, strain_colored, substep, velocity,
};
use mou_sim::gpu::solver::{
    FIELD_BYTES, Passes, Solver, SolverBindings, UNIFORM_BYTES, UNIFORM_USAGES, WORKGROUP_SIZE,
};
use mou_sim::mesh::SimMesh;
use mou_sim::pack::{Garment, Metric, PackInput, PackPiece, PackWorkspace, Positions, pack};
use mou_sim::sdf::{SdfGrid, TRUSTED_MM};
use sdf_common::{Rng, Shape, cuboid, cylinder, sphere};

/// How far a coordinate of a vertex of the GPU may be from that of the CPU after
/// [`SUBSTEPS`] substeps, mm: that of the other passes (`tests/gpu_solver.rs`).
const POSITION_TOL_MM: f32 = 1e-3;

/// Substeps compared (M4 plan, T15).
const SUBSTEPS: u32 = 10;

/// The pass alone against the reference, one run from the same state, mm: a few units in
/// the last place of a coordinate 100 mm from the origin (8·10⁻⁶ each).
const PASS_TOL_MM: f32 = 5e-5;

/// M4-T15: no vertex of a sheet on a ball closer than this to the true sphere, mm.
const CLOSEST_MM: f64 = 1.9;

/// The same on a ball of 100 mm, where the field is not good enough for the criterion: the
/// blend of a field curved by 1/ρ on two axes says the skin up to `STEP² / 8 · 2 / ρ`
/// farther than it is, 0.09 mm at 100 mm (`tests/sdf.rs`, and D91: this is the side the
/// field may err on by 1.5 mm on a body). Measured 1.892.
const CLOSEST_SMALL_MM: f64 = 1.85;

/// No vertex is closer than the thickness less this to the skin *of the field*, mm. The
/// push is `depth` along the direction of the slope, and the slope of a blend of a curved
/// field is a little shorter than one: the field then rises by `depth · |slope|`, short of
/// the thickness by a few thousandths of a depth of millimetres (a sheet landing; measured
/// 0.004). The reference does the same: the depth is never divided by the slope.
const FIELD_TOL_MM: f32 = 0.01;

/// A vertex put at the thickness by hand, before a test starts, is there to this, mm.
const PLACED_TOL_MM: f32 = 1e-3;

/// A sheet that holds on a slope has not moved by this in two seconds, mm: that of the
/// test of the reference (`tests/cpu_passes.rs`).
const HELD_MM: f32 = 0.01;

/// The slide down the field of a slope against the analytic one: that of the test of the
/// reference on an exact plane. The half floats of the field do not show (measured: within
/// 0.25%, and the GPU within 10⁻⁵ of the CPU on the same field).
const SLIDE_TOL: f32 = 0.03;

/// The device and the pipelines, made once for the whole binary.
fn gpu() -> Option<&'static (Gpu, Solver)> {
    static GPU: OnceLock<Option<(Gpu, Solver)>> = OnceLock::new();
    GPU.get_or_init(|| {
        let gpu = gpu_or_skip()?;
        let solver = Solver::new(&gpu.device);
        Some((gpu, solver))
    })
    .as_ref()
}

fn field_of(shape: &Shape) -> SdfGrid {
    let grid = SdfGrid::build(&shape.pos, &shape.tris);
    assert!(!grid.is_empty());
    grid
}

/// The field of a ball: an icosahedron split five times, its vertices on the sphere (sides
/// of 3.5 mm on a radius of 100: the mesh is within 0.02 mm of the sphere).
///
/// The field is that of the mesh, built as the body's is: there is no other way to make an
/// `SdfGrid`.
fn ball(centre: Vec3, radius: f32) -> SdfGrid {
    field_of(&sphere(Vec3A::from(centre), radius, 5))
}

/// A sheet packed as a garment of one piece at `start`, nothing pinned.
fn packed(sheet: &Sheet, start: &[Vec3]) -> Garment {
    let mesh = SimMesh {
        rest: sheet.xy.iter().map(|p| DVec2::new(p.x, -p.y)).collect(),
        fabric: sheet.xy.clone(),
        triangles: sheet.tris.as_chunks::<3>().0.to_vec(),
        ..SimMesh::default()
    };
    let mut garment = Garment::new();
    pack(
        &PackInput {
            pieces: &[PackPiece {
                mesh: &mesh,
                piece: 0,
            }],
            positions: Positions::F32(start),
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

fn widest(a: &[[f32; 4]], b: impl Iterator<Item = [f32; 4]>) -> f32 {
    a.iter()
        .zip(b)
        .flat_map(|(x, y)| (0..3).map(move |k| (x[k] - y[k]).abs()))
        .fold(0.0, f32::max)
}

// ---------------------------------------------------------------------------
// The pass alone
// ---------------------------------------------------------------------------

/// A collision shader as a pipeline of its own, outside the solver: the one of the product
/// or the variant that reads the field through a sampler.
struct Alone {
    layout: wgpu::BindGroupLayout,
    pipeline: wgpu::ComputePipeline,
    sampler: Option<wgpu::Sampler>,
}

/// A cloud of points on the GPU: positions, displacements and the block of the passes.
struct Cloud {
    pos: wgpu::Buffer,
    disp: wgpu::Buffer,
    uniforms: wgpu::Buffer,
    count: u32,
}

impl Alone {
    fn new(gpu: &Gpu, source: &str, entry_point: &str, sampled: bool) -> Self {
        let uniform = |binding, bytes| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: NonZeroU64::new(bytes),
            },
            count: None,
        };
        let storage = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Storage { read_only: false },
                has_dynamic_offset: false,
                min_binding_size: NonZeroU64::new(16),
            },
            count: None,
        };
        let mut entries = vec![
            uniform(0, UNIFORM_BYTES),
            uniform(1, FIELD_BYTES),
            storage(2),
            storage(3),
            wgpu::BindGroupLayoutEntry {
                binding: 4,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float {
                        filterable: sampled,
                    },
                    view_dimension: wgpu::TextureViewDimension::D3,
                    multisampled: false,
                },
                count: None,
            },
        ];
        if sampled {
            entries.push(wgpu::BindGroupLayoutEntry {
                binding: 5,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            });
        }
        let module = gpu
            .device
            .create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("test.collide"),
                source: wgpu::ShaderSource::Wgsl(source.into()),
            });
        let layout = gpu
            .device
            .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("test.collide"),
                entries: &entries,
            });
        let pipeline_layout = gpu
            .device
            .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("test.collide"),
                bind_group_layouts: &[Some(&layout)],
                immediate_size: 0,
            });
        let pipeline = gpu
            .device
            .create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some("test.collide"),
                layout: Some(&pipeline_layout),
                module: &module,
                entry_point: Some(entry_point),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                cache: None,
            });
        let sampler = sampled.then(|| {
            gpu.device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("test.linear"),
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                ..Default::default()
            })
        });
        Self {
            layout,
            pipeline,
            sampler,
        }
    }

    /// The shader of the product.
    fn product(gpu: &Gpu) -> Self {
        let source = include_str!("../src/shaders/collide.wgsl");
        Self::new(gpu, source, "collide_main", false)
    }

    /// The variant with a sampler.
    fn sampled(gpu: &Gpu) -> Self {
        let source = include_str!("gpu_common/collide_sampled.wgsl");
        Self::new(gpu, source, "collide_sampled_main", true)
    }

    /// Runs the pass `times` times on `cloud` in one compute pass and waits for it.
    fn run(
        &self,
        gpu: &Gpu,
        cloud: &Cloud,
        field: &FieldSet,
        times: u32,
        timer: Option<&PassTimer>,
    ) {
        let mut entries = vec![
            wgpu::BindGroupEntry {
                binding: 0,
                resource: cloud.uniforms.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: field.uniforms.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: cloud.pos.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: cloud.disp.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 4,
                resource: wgpu::BindingResource::TextureView(&field.view),
            },
        ];
        if let Some(sampler) = &self.sampler {
            entries.push(wgpu::BindGroupEntry {
                binding: 5,
                resource: wgpu::BindingResource::Sampler(sampler),
            });
        }
        let group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("test.collide"),
            layout: &self.layout,
            entries: &entries,
        });
        let mut encoder = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("test"),
            });
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("test.collide"),
                timestamp_writes: timer.map(PassTimer::writes),
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &group, &[]);
            for _ in 0..times {
                pass.dispatch_workgroups(cloud.count.div_ceil(WORKGROUP_SIZE), 1, 1);
            }
        }
        gpu.queue.submit([encoder.finish()]);
        gpu.device
            .poll(wgpu::PollType::wait_indefinitely())
            .expect("poll");
    }
}

impl Cloud {
    fn of(gpu: &Gpu, state: &State, u: &Uniforms) -> Self {
        let make = |label, bytes: &[u8], usage| {
            let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: bytes.len() as u64,
                usage,
                mapped_at_creation: false,
            });
            gpu.queue.write_buffer(&buffer, 0, bytes);
            buffer
        };
        let storage = wgpu::BufferUsages::STORAGE
            | wgpu::BufferUsages::COPY_DST
            | wgpu::BufferUsages::COPY_SRC;
        Self {
            pos: make("test.pos", bytemuck::cast_slice(&state.pos), storage),
            disp: make("test.disp", bytemuck::cast_slice(&state.disp), storage),
            uniforms: make("test.uniforms", bytemuck::bytes_of(u), UNIFORM_USAGES),
            count: u32::try_from(state.len()).expect("few points"),
        }
    }

    fn restart(&self, gpu: &Gpu, state: &State) {
        gpu.queue
            .write_buffer(&self.pos, 0, bytemuck::cast_slice(&state.pos));
        gpu.queue
            .write_buffer(&self.disp, 0, bytemuck::cast_slice(&state.disp));
    }

    fn positions(&self, gpu: &Gpu) -> Vec<[f32; 4]> {
        bytemuck::pod_collect_to_vec(&read(gpu, &self.pos))
    }

    fn displacements(&self, gpu: &Gpu) -> Vec<[f32; 4]> {
        bytemuck::pod_collect_to_vec(&read(gpu, &self.disp))
    }
}

/// Radius of the ball of the clouds, round the origin, mm.
const CLOUD_RADIUS: f32 = 100.0;

/// `count` points from 12 mm inside the ball of [`CLOUD_RADIUS`] to 6 mm outside, each with
/// the displacement of a substep of up to `step` mm in any direction. One in sixteen is
/// pinned, one in sixty-four is outside the box of the field.
fn cloud(count: usize, step: f64, seed: u64) -> State {
    let mut rng = Rng(seed);
    let direction = |rng: &mut Rng| loop {
        let v = DVec3::new(
            rng.between(-1.0, 1.0),
            rng.between(-1.0, 1.0),
            rng.between(-1.0, 1.0),
        );
        if (0.01..=1.0).contains(&v.length_squared()) {
            break v.normalize();
        }
    };
    let (mut pos, mut disp) = (Vec::with_capacity(count), Vec::with_capacity(count));
    for i in 0..count {
        let far = if i % 64 == 63 { 60.0 } else { 0.0 };
        let radius = f64::from(CLOUD_RADIUS) + rng.between(-12.0, 6.0) + far;
        let p = direction(&mut rng) * radius;
        let d = direction(&mut rng) * rng.between(0.0, step);
        let w = if i % 16 == 15 { 0.0 } else { 1.0 };
        pos.push(p.as_vec3().extend(w));
        disp.push(d.as_vec3().extend(0.0));
    }
    State {
        vel: vec![Vec4::ZERO; count],
        delta: vec![Vec4::ZERO; count],
        pos,
        disp,
    }
}

fn uniforms(friction: f32, thickness: f32) -> Uniforms {
    let fabric = Fabric {
        friction,
        ..Fabric::TELA
    };
    let settings = Settings {
        thickness,
        ..Settings::default()
    };
    Uniforms::new(&fabric, &settings)
}

/// The smallest case: the pass alone, once, on points round a ball, some moving into it,
/// some along it, some pinned, some outside the box. Positions and displacements of the
/// GPU are those of the reference to a few units in the last place.
#[test]
fn the_pass_alone_follows_the_cpu() {
    let Some((gpu, _)) = gpu() else {
        return;
    };
    let grid = ball(Vec3::ZERO, CLOUD_RADIUS);
    let field = FieldSet::of(gpu, &grid);
    let alone = Alone::product(gpu);
    // Displacements shorter and longer than what friction takes (0.4 of up to 14 mm).
    for (step, friction) in [(0.05, 0.4), (2.0, 0.4), (10.0, 0.4), (2.0, 0.0), (2.0, 5.0)] {
        let start = cloud(20_011, step, 7);
        let u = uniforms(friction, CLOTH_THICKNESS_MM);
        let cloud = Cloud::of(gpu, &start, &u);
        alone.run(gpu, &cloud, &field, 1, None);
        let (pos, disp) = (cloud.positions(gpu), cloud.displacements(gpu));
        let mut cpu = start.clone();
        collide(&mut cpu, &grid, &u);
        let touched = cpu
            .pos
            .iter()
            .zip(&start.pos)
            .filter(|(a, b)| a != b)
            .count();
        // Stuck: what is left of the displacement has no part along the skin.
        let stuck = (cpu.pos.iter().zip(&cpu.disp))
            .zip(&start.pos)
            .filter(|((p, d), was)| {
                let (d, n) = (d.truncate(), grid.sample(was.truncate()).1);
                p != was && (d - n * d.dot(n)).length() < 1e-5
            })
            .count();
        let gap = widest(&pos, cpu.pos.iter().map(Vec4::to_array));
        let gap_disp = widest(&disp, cpu.disp.iter().map(Vec4::to_array));
        eprintln!(
            "pass alone, step {step} mm, friction {friction}: {touched} of {} pushed out, \
             {stuck} stuck, GPU − CPU {gap:e} mm (displacement {gap_disp:e})",
            start.len()
        );
        assert!(touched > start.len() / 2, "few points in the ball");
        assert!(touched < start.len() * 15 / 16, "nothing outside");
        assert!(gap <= PASS_TOL_MM && gap_disp <= PASS_TOL_MM);
        // Both branches of the friction are taken, unless there is none.
        assert_eq!(stuck == 0, friction == 0.0, "{stuck} stuck");
        assert!(stuck < touched, "nothing slides");
        for ((got, want), was) in pos.iter().zip(&cpu.pos).zip(&start.pos) {
            assert_eq!(got[3].to_bits(), want.w.to_bits(), "an inverse area moved");
            if was.w == 0.0 || want == was {
                // Pinned or out of reach: not a bit of it moves.
                assert_eq!(*got, was.to_array());
            }
        }
    }
}

/// How far the field a shader reads is from `SdfGrid::sample`: the pass run once without
/// friction, from rest, with a thickness over the band, moves every point by
/// `(thickness − distance) · normal`, which gives both back. Returns the widest difference
/// of the distance, mm, and of the direction, radians; the direction where the field has
/// one, within [`TRUSTED_MM`] of the skin (at the end of the band the slope is the
/// difference of nearly equal nodes, and its direction is the rounding of whoever takes
/// it; nothing collides there).
fn field_gap(gpu: &Gpu, alone: &Alone, grid: &SdfGrid, field: &FieldSet) -> (f32, f32) {
    /// Over the band of the field: every point is "inside".
    const THICKNESS: f32 = 30.0;
    let mut start = cloud(50_021, 0.0, 11);
    for p in &mut start.pos {
        p.w = 1.0;
    }
    let u = uniforms(0.0, THICKNESS);
    let cloud = Cloud::of(gpu, &start, &u);
    alone.run(gpu, &cloud, field, 1, None);
    let (mut distance, mut angle) = (0.0_f32, 0.0_f32);
    for (got, was) in cloud.positions(gpu).iter().zip(&start.pos) {
        let p = was.truncate();
        let push = Vec3::new(got[0], got[1], got[2]) - p;
        let (d, n) = grid.sample(p);
        distance = distance.max((THICKNESS - push.length() - d).abs());
        if d.abs() <= TRUSTED_MM {
            // The sine: an arc cosine in `f32` cannot tell angles under 5·10⁻⁴.
            angle = angle.max(push.normalize().cross(n).length());
        }
    }
    (distance, angle)
}

/// The field read by hand is that of the CPU, to the `f32` of a position.
#[test]
fn the_field_read_by_hand_is_that_of_the_cpu() {
    let Some((gpu, _)) = gpu() else {
        return;
    };
    let grid = ball(Vec3::ZERO, CLOUD_RADIUS);
    let field = FieldSet::of(gpu, &grid);
    let (distance, angle) = field_gap(gpu, &Alone::product(gpu), &grid, &field);
    eprintln!("field by hand − CPU: {distance:e} mm, {angle:e} rad");
    // Both come back from a position 130 mm from the origin (1.5·10⁻⁵ a unit) moved by
    // 16 mm at least.
    assert!(distance <= 1e-4, "{distance}");
    assert!(angle <= 2e-5, "{angle}");
}

/// The measure the choice of M4-T15 rests on: by hand (eight `textureLoad`) against a
/// linear sampler (six samples: the slope needs the blend on the faces of the cell), how
/// far each is from the CPU and what a dispatch of each costs on fifty thousand points.
#[test]
#[ignore = "a measure that prints: the field by hand against a sampler"]
fn by_hand_against_a_sampler() {
    const DISPATCHES: u32 = 100;
    const RUNS: usize = 21;
    let Some((gpu, _)) = gpu() else {
        return;
    };
    let grid = ball(Vec3::ZERO, CLOUD_RADIUS);
    let field = FieldSet::of(gpu, &grid);
    let timer = PassTimer::new(gpu);
    let start = cloud(50_021, 0.05, 3);
    let u = uniforms(0.4, CLOTH_THICKNESS_MM);
    let points = Cloud::of(gpu, &start, &u);
    eprintln!(
        "{} ({:?}), grid {:?}",
        gpu.adapter,
        gpu.backend,
        grid.dims()
    );
    let (by_hand, sampled) = (Alone::product(gpu), Alone::sampled(gpu));
    // Each twice, in turn: whoever runs first pays for a GPU that was idle.
    for (name, alone) in [
        ("by hand", &by_hand),
        ("sampler", &sampled),
        ("by hand", &by_hand),
        ("sampler", &sampled),
    ] {
        let (distance, angle) = field_gap(gpu, alone, &grid, &field);
        // One pass against the reference from the same state.
        points.restart(gpu, &start);
        alone.run(gpu, &points, &field, 1, None);
        let mut cpu = start.clone();
        collide(&mut cpu, &grid, &u);
        let gap = widest(&points.positions(gpu), cpu.pos.iter().map(Vec4::to_array));
        let mut times = Vec::new();
        for _ in 0..RUNS {
            points.restart(gpu, &start);
            alone.run(gpu, &points, &field, DISPATCHES, timer.as_ref());
            if let Some(ms) = timer.as_ref().and_then(|t| t.wait(gpu)) {
                times.push(ms / f64::from(DISPATCHES) * 1e3);
            }
        }
        times.sort_by(f64::total_cmp);
        let median = times.get(times.len() / 2).copied().unwrap_or(f64::NAN);
        eprintln!(
            "{name}: field − CPU {distance:e} mm and {angle:e} rad; one pass − CPU {gap:e} mm; \
             {median:.2} µs a dispatch of {} points (median of {} of {RUNS} runs of \
             {DISPATCHES})",
            start.len(),
            times.len(),
        );
    }
}

// ---------------------------------------------------------------------------
// The pass in the solver
// ---------------------------------------------------------------------------

/// The solver's buffers of `garment` with the field of `grid`, bound.
fn with_field(
    gpu: &Gpu,
    solver: &Solver,
    garment: &Garment,
    grid: &SdfGrid,
    spare: usize,
) -> (SolverSet, SolverBindings) {
    let mut set = SolverSet::of(gpu, garment, spare);
    set.field = Some(FieldSet::of(gpu, grid));
    let bindings = set.bind(gpu, solver);
    assert!(bindings.collides());
    (set, bindings)
}

/// A sheet dropped on a ball, the field that of the mesh of the ball: no vertex is ever
/// closer to the true sphere than the criterion, and the sheet drapes. On the smaller ball
/// the field itself is short of the criterion ([`CLOSEST_SMALL_MM`]); on both no vertex is
/// ever closer than the thickness to the skin the field shows, which is what the pass
/// answers for.
#[test]
fn a_sheet_on_a_ball_stays_out_of_it() {
    let Some((gpu, solver)) = gpu() else {
        return;
    };
    for (radius, floor) in [(150.0_f32, CLOSEST_MM), (100.0, CLOSEST_SMALL_MM)] {
        let centre = Vec3::new(80.0, -radius - 2.5, -80.0);
        let grid = ball(centre, radius);
        let sheet = Sheet::new(16, 16, 10.0, Diagonals::Alternate);
        let garment = packed(&sheet, &sheet.lying(0.0));
        let settings = Settings {
            damping: 2.0,
            ..Settings::default()
        };
        let (set, bindings) = with_field(gpu, solver, &garment, &grid, 0);
        set.set_uniforms(gpu, &Uniforms::new(&Fabric::TELA, &settings));
        let passes = Passes {
            substeps: settings.substeps,
            link_passes: 1,
        };
        let (mut closest, mut in_field) = (f64::MAX, f32::MAX);
        let mut pos = Vec::new();
        for _ in 0..300 {
            set.step(gpu, solver, &bindings, passes, None);
            pos = set.read(gpu, &set.positions);
            for p in &pos {
                assert!(p.iter().all(|x| x.is_finite()));
                let p = Vec3::new(p[0], p[1], p[2]);
                let from_centre = (p - centre).as_dvec3().length();
                closest = closest.min(from_centre - f64::from(radius));
                in_field = in_field.min(grid.sample(p).0);
            }
        }
        let lowest = pos.iter().map(|p| p[1]).fold(f32::MAX, f32::min);
        let resting = pos
            .iter()
            .filter(|p| grid.sample(Vec3::new(p[0], p[1], p[2])).0 < CLOTH_THICKNESS_MM + 0.05)
            .count();
        eprintln!(
            "sheet on a ball of {radius} mm: closest to the true sphere {closest:.4} mm, to              the skin of the field {in_field:.5} mm; {resting} of {} vertices resting on it,              lowest {lowest:.1} mm",
            pos.len()
        );
        assert!(closest >= floor, "a vertex at {closest} mm from the ball");
        assert!(in_field >= CLOTH_THICKNESS_MM - FIELD_TOL_MM, "{in_field}");
        assert!(resting > 20, "the sheet does not rest on the ball");
        assert!(lowest < -20.0, "the sheet did not drape");
    }
}

/// The field of a slab whose top face goes through the origin with the normal
/// `(sin, cos, 0)`, and the way down it.
fn slope(degrees: f32) -> (SdfGrid, Vec3, Vec3) {
    let (sin, cos) = degrees.to_radians().sin_cos();
    let normal = Vec3::new(sin, cos, 0.0);
    let down = Vec3::new(cos, -sin, 0.0);
    // Long enough for the longest slide (0.3 m), the sheet well inside its edges.
    let mut slab = cuboid(
        Vec3A::new(-60.0, -36.0, -60.0),
        Vec3A::new(420.0, 0.0, 90.0),
    );
    for p in &mut slab.pos {
        *p = Vec3A::from(down * p.x + normal * p.y + Vec3::Z * p.z);
    }
    (field_of(&slab), normal, down)
}

/// A small sheet lying on the field of a slope of `degrees`, released for `seconds`: how
/// far it went down the slope on the GPU and on the CPU with the same field, mm.
fn slide(gpu: &Gpu, solver: &Solver, degrees: f32, friction: f32, seconds: f32) -> (f32, f32) {
    let (grid, normal, down) = slope(degrees);
    let sheet = Sheet::new(3, 3, 10.0, Diagonals::Alternate);
    let place: Vec<Vec3> = sheet
        .xy
        .iter()
        .map(|p| normal * CLOTH_THICKNESS_MM + down * p.x as f32 + Vec3::Z * p.y as f32)
        .collect();
    let garment = packed(&sheet, &place);
    let fabric = Fabric {
        friction,
        ..Fabric::TELA
    };
    let settings = Settings {
        damping: 0.0,
        ..Settings::default()
    };
    let u = Uniforms::new(&fabric, &settings);
    let (set, bindings) = with_field(gpu, solver, &garment, &grid, 0);
    set.set_uniforms(gpu, &u);
    let passes = Passes {
        substeps: settings.substeps,
        link_passes: 1,
    };
    let steps = (seconds * 60.0).round() as usize;
    let cloth = garment.cloth();
    let mut cpu = garment.state();
    for _ in 0..steps {
        set.step(gpu, solver, &bindings, passes, None);
        for _ in 0..settings.substeps {
            substep(&mut cpu, &cloth, &u, StrainScheme::Colored, &grid);
        }
    }
    let n = place.len() as f32;
    let mean = |pos: &mut dyn Iterator<Item = Vec3>| {
        pos.zip(&place)
            .map(|(p, q)| (p - *q).dot(down))
            .sum::<f32>()
            / n
    };
    let got = set.read(gpu, &set.positions);
    assert!(got.iter().flatten().all(|x| x.is_finite()));
    (
        mean(&mut got.iter().map(|p| Vec3::new(p[0], p[1], p[2]))),
        mean(&mut cpu.pos.iter().map(|p| p.truncate())),
    )
}

/// Coulomb friction on the field of a slope, as the test of the reference on an exact
/// plane: under the angle of friction (`tan θ = μ`: 21.8° for 0.4) the sheet stays where it
/// is; above it slides with the acceleration `g·(sin θ − μ·cos θ)`.
#[test]
fn friction_holds_under_its_angle_and_slides_above() {
    let Some((gpu, solver)) = gpu() else {
        return;
    };
    for degrees in [10.0, 20.0] {
        let (moved, cpu) = slide(gpu, solver, degrees, 0.4, 2.0);
        eprintln!("slope {degrees}°: held, moved {moved:e} mm (CPU {cpu:e})");
        assert!(
            moved.abs() < HELD_MM,
            "at {degrees}° it moved by {moved} mm"
        );
    }
    for (degrees, friction) in [(24.0_f32, 0.4), (35.0, 0.4), (10.0, 0.0)] {
        let (sin, cos) = degrees.to_radians().sin_cos();
        let exact = 0.5 * GRAVITY_MM_S2 * (sin - friction * cos) * 0.5 * 0.5;
        let (moved, cpu) = slide(gpu, solver, degrees, friction, 0.5);
        eprintln!(
            "slope {degrees}°, friction {friction}: {moved:.3} mm, CPU with the same field \
             {cpu:.3}, exact {exact:.3}"
        );
        assert!(
            (moved / exact - 1.0).abs() < SLIDE_TOL,
            "{degrees}°: {moved} against {exact}"
        );
        // And the GPU slides as the CPU does on the same field.
        assert!((moved / cpu - 1.0).abs() < 1e-3, "{moved} against {cpu}");
    }
}

/// What a comparison of whole substeps measured.
#[derive(Clone, Copy, Debug)]
struct Gap {
    /// The widest difference of a coordinate between the GPU and the CPU, mm.
    pos: f32,
    /// The same for a velocity, mm/s.
    vel: f32,
    /// How far the vertex that moved most went on the CPU, mm.
    moved: f32,
    /// Vertices the collision of the CPU moved, summed over the substeps.
    pushed: usize,
    /// Those of the last substep.
    touching: usize,
    /// The deepest a vertex starts under the thickness, mm.
    deepest: f32,
}

/// Runs [`SUBSTEPS`] substeps on the GPU, twice, and on the CPU with the same field.
/// Checks that the two runs give the same bytes and that nothing past the garment was
/// written; returns how far the GPU is from the CPU.
fn compare(gpu: &Gpu, solver: &Solver, garment: &Garment, grid: &SdfGrid, spare: usize) -> Gap {
    let settings = Settings {
        substeps: 30,
        ..Settings::default()
    };
    let u = Uniforms::new(&Fabric::TELA, &settings);
    let (set, bindings) = with_field(gpu, solver, garment, grid, spare);
    set.set_uniforms(gpu, &u);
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

    let cloth = garment.cloth();
    cloth
        .check(n, &mut Vec::new())
        .expect("a cloth the solver takes");
    let mut cpu = garment.state();
    let deepest = cpu
        .pos
        .iter()
        .map(|p| CLOTH_THICKNESS_MM - grid.sample(p.truncate()).0)
        .fold(0.0, f32::max);
    let (mut pushed, mut touching) = (0, 0);
    let mut before = cpu.pos.clone();
    for _ in 0..SUBSTEPS {
        // `cpu::substep` by hand (these garments have no seams), to count whom the
        // collision moves.
        predict(&mut cpu, &u);
        strain_colored(&mut cpu, &cloth, &u);
        bend(&mut cpu, &cloth, &u);
        bands(&mut cpu, &cloth, &u);
        before.copy_from_slice(&cpu.pos);
        for _ in 0..SKIN_PASSES {
            collide(&mut cpu, grid, &u);
        }
        velocity(&mut cpu, &u);
        touching = cpu.pos.iter().zip(&before).filter(|(a, b)| a != b).count();
        pushed += touching;
    }
    assert!(cpu.is_finite());
    for (got, want) in pos.iter().zip(&cpu.pos) {
        assert!(got.iter().all(|x| x.is_finite()), "{got:?}");
        assert_eq!(got[3].to_bits(), want.w.to_bits(), "an inverse area moved");
    }
    Gap {
        pos: widest(&pos[..n], cpu.pos.iter().map(Vec4::to_array)),
        vel: widest(&vel[..n], cpu.vel.iter().map(Vec4::to_array)),
        moved: widest(&garment.positions, cpu.pos.iter().map(Vec4::to_array)),
        pushed,
        touching,
        deepest,
    }
}

/// Radius of the cylinder of the tests, mm.
const CYLINDER_RADIUS: f32 = 150.0;

/// The field of the cylinder of the tests, lying along z through the origin.
fn cylinder_field() -> SdfGrid {
    let shape = cylinder(CYLINDER_RADIUS, 300.0, 256);
    let inside = sdf_common::winding(&shape.pos, &shape.tris, DVec3::new(10.0, 20.0, 30.0));
    assert!((inside - 1.0).abs() < 1e-9, "the prism faces outwards");
    field_of(&shape)
}

/// A lattice of 70 × 45 squares of 10 mm wrapped over the top of the cylinder of the tests
/// (267° of it), `inset` mm under the thickness; with no inset each vertex is then brought
/// to the thickness from the skin of the field, which is not the cylinder's to a tenth of
/// a millimetre.
fn wrapped(grid: &SdfGrid, inset: f32) -> Garment {
    let sheet = Sheet::new(70, 45, 10.0, Diagonals::Alternate);
    let wrap = f64::from(CYLINDER_RADIUS + CLOTH_THICKNESS_MM);
    let at = wrap - f64::from(inset);
    let start: Vec<Vec3> = sheet
        .xy
        .iter()
        .map(|p| {
            // The arc at the thickness is the lattice: no thread is stretched there.
            let angle = (p.x - 350.0) / wrap;
            let on = DVec3::new(at * angle.sin(), at * angle.cos(), p.y - 225.0).as_vec3();
            if inset != 0.0 {
                return on;
            }
            (0..8).fold(on, |q, _| {
                let (d, n) = grid.sample(q);
                q + n * (CLOTH_THICKNESS_MM - d)
            })
        })
        .collect();
    packed(&sheet, &start)
}

/// A lattice wrapped over a cylinder, at rest on it as a garment worn is. Gravity presses
/// the top on the skin, where friction holds it, slides the sides down it, and takes what
/// hangs under the middle away from it: every branch of the pass, for ten substeps.
#[test]
fn a_sheet_at_rest_on_a_cylinder_follows_the_cpu() {
    let Some((gpu, solver)) = gpu() else {
        return;
    };
    let grid = cylinder_field();
    let garment = wrapped(&grid, 0.0);
    let n = garment.vertex_count();
    let gap = compare(gpu, solver, &garment, &grid, 100);
    eprintln!("at rest on a cylinder: {n} vertices, {gap:?}");
    assert!(gap.deepest < PLACED_TOL_MM, "it starts at rest: {gap:?}");
    assert!(gap.touching > 500, "little of it rests: {gap:?}");
    assert!(gap.touching < n * 3 / 4, "nothing hangs: {gap:?}");
    assert!(gap.moved > 0.1, "nothing moved: {gap:?}");
    assert!(gap.pos <= POSITION_TOL_MM, "{gap:?}");
    assert!(gap.vel <= POSITION_TOL_MM * 1800.0, "{gap:?}");
}

/// Whole substeps from a start inside the thickness, GPU against CPU on the same field: the
/// collision throws the vertices out by up to a millimetre in the first substep (1.8 m/s:
/// they leave the skin). A sheet lying on a ball and a waved lattice hung against one, its
/// top row pinned, which touch it with a dozen vertices; and a lattice wrapped round a
/// cylinder half a millimetre inside the thickness, all of it.
#[test]
fn a_sheet_thrown_out_of_a_ball_follows_the_cpu() {
    let Some((gpu, solver)) = gpu() else {
        return;
    };
    let radius = 150.0_f32;

    // Lying on the top of the ball, the middle a millimetre into the thickness.
    let grid = ball(Vec3::ZERO, radius);
    let sheet = Sheet::new(40, 40, 10.0, Diagonals::Same);
    let start: Vec<Vec3> = sheet
        .lying(radius + CLOTH_THICKNESS_MM - 1.0)
        .iter()
        .map(|p| *p + Vec3::new(-200.0, 0.0, 200.0))
        .collect();
    let lying = compare(gpu, solver, &packed(&sheet, &start), &grid, 100);
    eprintln!("lying on a ball: {} vertices, {lying:?}", start.len());

    // Hung against the side of the ball, waved by 3 mm.
    let grid = ball(Vec3::new(0.0, 0.0, -radius - 1.0), radius);
    let sheet = Sheet::new(70, 45, 10.0, Diagonals::Alternate);
    let start: Vec<Vec3> = sheet
        .xy
        .iter()
        .map(|p| {
            let (x, y) = (p.x - 350.0, p.y - 225.0);
            DVec3::new(x, y, 3.0 * (x / 60.0).sin() * (y / 85.0).cos()).as_vec3()
        })
        .collect();
    let mut garment = packed(&sheet, &start);
    for i in 0..=sheet.nx {
        garment.positions[sheet.index(i, sheet.ny)][3] = 0.0;
    }
    let hung = compare(gpu, solver, &garment, &grid, 100);
    eprintln!("hung against a ball: {} vertices, {hung:?}", start.len());

    let grid = cylinder_field();
    let garment = wrapped(&grid, 0.5);
    let inside = compare(gpu, solver, &garment, &grid, 100);
    eprintln!("wrapped inside the thickness: {inside:?}");
    assert!(inside.pushed >= garment.vertex_count(), "{inside:?}");

    for gap in [lying, hung, inside] {
        assert!(gap.pushed > 5, "little of it touches: {gap:?}");
        assert!(gap.deepest > 0.4, "nothing starts inside: {gap:?}");
        assert!(gap.pos <= POSITION_TOL_MM, "{gap:?}");
        assert!(gap.vel <= POSITION_TOL_MM * 1800.0, "{gap:?}");
    }
}

/// Radius of the two cylinders of the crease, mm.
const CREASE_RADIUS: f32 = 100.0;

/// The plane the crease is on, mm: one of the planes of nodes of the field on x (they are
/// at the odd multiples of 3 mm, `sdf::HALF_STEP`), where the slope of the blend turns from
/// one wall to the other, as it does in the armpit of the 54 (x = ±189).
const CREASE_X: f32 = 3.0;

/// The lowest vertices of the sheet start this far under the thickness, mm.
const CREASE_DEPTH_MM: f32 = 0.8;

/// Two cylinders along z that touch on the line `x = CREASE_X, y = 0`: over that line the
/// skin is a crease that closes, as an armpit does, narrower than twice the thickness up to
/// 20 mm above it (the two skins are `y² / 100` mm apart at the height `y`).
fn crease_field() -> SdfGrid {
    let one = |x: f32| cylinder(CREASE_RADIUS, 150.0, 256).moved(Vec3A::new(x, 0.0, 0.0));
    let mut shape = one(CREASE_X - CREASE_RADIUS);
    shape.push(&one(CREASE_X + CREASE_RADIUS));
    field_of(&shape)
}

/// A crease narrower than the cloth (`cpu::collide`): a sheet standing in the crease
/// between two cylinders, a little off its middle, its bottom where the field leaves
/// [`CREASE_DEPTH_MM`] less than the thickness between the two skins. There the first push
/// carries a vertex from one wall into the other and the second pass of the skin pushes it
/// again, along a slope turned by a right angle or more: what no other test asks of the
/// second dispatch. Ten substeps, the GPU against the CPU.
#[test]
fn a_sheet_in_a_crease_narrower_than_the_cloth_follows_the_cpu() {
    let Some((gpu, solver)) = gpu() else {
        return;
    };
    let grid = crease_field();
    let off = CREASE_X + 0.3;
    // The height where the field between the skins is the depth under the thickness.
    let bottom = (0..400)
        .map(|k| 0.1 * k as f32)
        .find(|y| grid.sample(Vec3::new(off, *y, 0.0)).0 >= CLOTH_THICKNESS_MM - CREASE_DEPTH_MM)
        .expect("a crease that opens");
    let sheet = Sheet::new(40, 6, 2.5, Diagonals::Alternate);
    let start: Vec<Vec3> = sheet
        .xy
        .iter()
        .map(|p| DVec3::new(f64::from(off), f64::from(bottom) + p.y, p.x - 50.0).as_vec3())
        .collect();
    // Vertices the first push leaves under the thickness, and those it leaves there
    // against the other wall.
    let (mut again, mut crossing) = (0, 0);
    for p in &start {
        let (d, n) = grid.sample(*p);
        if d < CLOTH_THICKNESS_MM {
            let (d2, n2) = grid.sample(*p + n * (CLOTH_THICKNESS_MM - d));
            again += usize::from(d2 < CLOTH_THICKNESS_MM);
            crossing += usize::from(d2 < CLOTH_THICKNESS_MM && n.dot(n2) <= 0.0);
        }
    }
    let n = start.len();
    let gap = compare(gpu, solver, &packed(&sheet, &start), &grid, 100);
    eprintln!(
        "in a crease from {bottom:.1} mm up: {n} vertices, {again} asked again at the start, \
         {crossing} of them against the other wall, {gap:?}"
    );
    assert!(crossing >= 40, "few vertices cross the crease: {crossing}");
    assert!(gap.deepest > 0.4, "nothing starts inside: {gap:?}");
    assert!(gap.pushed > 5 * crossing, "little of it touches: {gap:?}");
    assert!(gap.pos <= POSITION_TOL_MM, "{gap:?}");
    assert!(gap.vel <= POSITION_TOL_MM * 1800.0, "{gap:?}");
}

/// Without a field the collision is not dispatched, and a field bound later, or taken away,
/// changes that alone.
#[test]
fn the_field_comes_and_goes_without_binding_the_garment_again() {
    let Some((gpu, solver)) = gpu() else {
        return;
    };
    let radius = 100.0_f32;
    let grid = ball(Vec3::ZERO, radius);
    let sheet = Sheet::new(6, 6, 10.0, Diagonals::Same);
    // Flat across the top of the ball, 7 mm under the thickness in the middle: only the
    // collision moves it by millimetres in a substep.
    let start: Vec<Vec3> = sheet
        .lying(radius - 5.0)
        .iter()
        .map(|p| *p + Vec3::new(-30.0, 0.0, 30.0))
        .collect();
    let garment = packed(&sheet, &start);
    let mut set = SolverSet::of(gpu, &garment, 0);
    set.set_uniforms(gpu, &Uniforms::new(&Fabric::TELA, &Settings::default()));
    let mut bindings = set.bind(gpu, solver);
    assert!(!bindings.collides());
    let passes = Passes {
        substeps: 1,
        link_passes: 1,
    };
    let lift = |set: &SolverSet, bindings: &SolverBindings| {
        set.restart(gpu, &garment);
        set.step(gpu, solver, bindings, passes, None);
        let pos = set.read(gpu, &set.positions);
        pos.iter().zip(&start).map(|(p, q)| p[1] - q.y).sum::<f32>() / pos.len() as f32
    };
    let free = lift(&set, &bindings);
    assert!(free < 0.0 && free > -0.1, "it only falls: {free}");

    set.field = Some(FieldSet::of(gpu, &grid));
    solver
        .bind_field(&gpu.device, &mut bindings, &set.buffers())
        .expect("a field");
    assert!(bindings.collides());
    let pushed = lift(&set, &bindings);
    assert!(pushed > 1.0, "the ball pushes it out: {pushed}");

    set.field = None;
    solver
        .bind_field(&gpu.device, &mut bindings, &set.buffers())
        .expect("no field");
    assert!(!bindings.collides());
    assert_eq!(lift(&set, &bindings), free);
}
