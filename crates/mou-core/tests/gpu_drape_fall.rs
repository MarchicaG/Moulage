//! The first whole fall on the GPU (M4-T16): `gonna-piega` and `corpetto-piega` at size 44,
//! the garments the scene packs (15 mm, loops and weight, D83), dropped on the field of the
//! skin with every pass of the solver until they are at rest (D81), and the same garments
//! dropped by the reference on the CPU on the same field. A measure that prints, written
//! in `docs/plans/M4-note.md` ("Da T16"):
//!
//! ```text
//! cargo test -p mou-core --release --test gpu_drape_fall -- --ignored --nocapture
//! ```
//!
//! The step is that of the product (D86): [`DRAPE_SUBSTEPS`] substeps, the links
//! [`DRAPE_LINK_PASSES`] times, Tela, soft compression (D79); the metric grows and the
//! seams close in [`GROW_S`], as in the probes. Measured when the garment comes to rest:
//! the widest seam pair, how near the true skin a vertex is (against the BVH of the body,
//! not the field), and the time of rest.
//!
//! The solver is driven on buffers of this test, not through `ClothState`. Nothing is
//! created after the first step. Without a GPU the test prints why and passes.
#![cfg(all(feature = "gpu", not(target_arch = "wasm32")))]
#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]

#[allow(dead_code)]
#[path = "common/sim_garment.rs"]
mod sim_garment;

use glam::{Vec3, Vec3A};
use mou_core::Command;
use mou_core::scene::drape::{DRAPE_LINK_PASSES, DRAPE_SUBSTEPS};
use mou_mesh::bvh::Bvh;
use mou_mesh::topology::Topology;
use mou_render::wgpu;
use mou_render::{Gpu, GpuRequest};
use mou_sim::cpu::{COMPRESSION_SOFT, Fabric, Settings, Uniforms, step};
use mou_sim::gpu::solver::{
    self, BandBuffers, FieldBuffers, HingeBuffers, Passes, Plan, Solver, SolverBuffers,
};
use mou_sim::pack::Garment;
use mou_sim::sdf::SdfGrid;

const GONNA: &str = include_str!("../../../tests/golden/gonna-piega/project.json");
const CORPETTO: &str = include_str!("../../../tests/golden/corpetto-piega/project.json");

/// D81: at rest when no vertex is faster than this, mm/s, for [`REST_FRAMES`] frames in a
/// row after the growth.
const REST_SPEED_MM_S: f32 = 10.0;
const REST_FRAMES: u32 = 30;
/// D81 as the application will read it: one reading every [`READ_EVERY`] frames,
/// [`REST_READINGS`] quiet ones in a row.
const READ_EVERY: u32 = 8;
const REST_READINGS: u32 = 4;
/// Seconds the metric grows and the seams close in: that of the probes.
const GROW_S: f32 = 1.5;
/// The fall is given up after this, s.
const GIVE_UP_S: u32 = 12;
/// How far from the skin a vertex is looked for, mm.
const REACH_MM: f32 = 30.0;
/// M4-T16: the widest seam pair at rest, mm.
const PAIR_MM: f32 = 1.0;
/// M4-T16 (N1 of D91): the nearest a vertex may be to the true skin at rest, mm.
const SKIN_MM: f32 = 0.5;

/// The true skin: the mesh of the body and its BVH.
struct Skin<'a> {
    topo: &'a Topology,
    pos: &'a [Vec3A],
    normals: &'a [Vec3A],
    bvh: Bvh,
}

impl Skin<'_> {
    /// Signed distance of `p` from the skin, mm (negative inside); `None` past
    /// [`REACH_MM`]. The side is taken against the normal interpolated at the nearest
    /// point, which is continuous across the edges (the idea of Bærentzen and Aanæs 2005,
    /// "Signed distance computation using the angle weighted pseudonormal").
    fn signed(&self, p: Vec3) -> Option<f32> {
        let at = Vec3A::from(p);
        let hit = self
            .bvh
            .closest_point(self.topo, self.pos, at, REACH_MM, |_| true)?;
        let [a, b, c] = self.topo.face_vertices(hit.point.face);
        let [w0, w1, w2] = hit.point.barycentric();
        let normal = self.normals[a.0 as usize] * w0
            + self.normals[b.0 as usize] * w1
            + self.normals[c.0 as usize] * w2;
        let inside = (at - hit.position).dot(normal) < 0.0;
        Some(if inside { -hit.dist } else { hit.dist })
    }
}

/// What a fall came to. Printed whole: not every number is read by the test.
#[allow(dead_code)]
#[derive(Clone, Copy, Debug)]
struct Fall {
    /// D81 to the letter: the end of the first window of [`REST_FRAMES`] quiet frames, s.
    rest_s: Option<f32>,
    /// D81 as read every [`READ_EVERY`] frames, s.
    rest_read_s: Option<f32>,
    /// When the measures below were taken, s.
    seconds: f32,
    /// The fastest vertex then, mm/s.
    top_speed: f32,
    /// The widest seam pair, mm.
    pair: f32,
    /// The cords over the length they are gathered to; NaN without cords.
    cord: f32,
    /// The nearest a vertex is to the true skin, mm (negative under it).
    skin: f32,
    /// Vertices nearer than [`SKIN_MM`], and under the skin.
    near: usize,
    under: usize,
}

/// Counts the frames towards D81, both ways.
#[derive(Default)]
struct Rest {
    quiet: u32,
    readings: u32,
    exact_s: Option<f32>,
    read_s: Option<f32>,
}

impl Rest {
    /// Takes the fastest vertex of frame `frame` (from 1); true once at rest to the letter.
    fn frame(&mut self, frame: u32, top: f32) -> bool {
        let t = frame as f32 / 60.0;
        let still = t >= GROW_S && top < REST_SPEED_MM_S;
        self.quiet = if still { self.quiet + 1 } else { 0 };
        if self.quiet == REST_FRAMES && self.exact_s.is_none() {
            self.exact_s = Some(t);
        }
        if frame.is_multiple_of(READ_EVERY) {
            self.readings = if still { self.readings + 1 } else { 0 };
            if self.readings == REST_READINGS && self.read_s.is_none() {
                self.read_s = Some(t);
            }
        }
        self.exact_s.is_some() && self.read_s.is_some()
    }
}

fn settings(frame: u32) -> Settings {
    let s = (frame as f32 / 60.0 / GROW_S).min(1.0);
    Settings {
        substeps: DRAPE_SUBSTEPS,
        growth: s,
        ramp: s,
        compression: COMPRESSION_SOFT,
        ..Settings::default()
    }
}

fn top_speed(vel: impl Iterator<Item = Vec3>) -> f32 {
    vel.map(Vec3::length).fold(0.0, f32::max)
}

/// The measures of a garment at `pos`. `pairs` is how many links of the sewing are seam
/// pairs: the first ones (`Sewing::pairs`).
fn measure(
    garment: &Garment,
    pairs: u32,
    skin: &Skin<'_>,
    pos: &[Vec3],
    rest: &Rest,
    frame: u32,
    top_speed: f32,
) -> Fall {
    let (mut pair, mut cord, mut gathered) = (0.0_f32, 0.0_f32, 0.0_f32);
    for (link, &source) in garment.links.iter().zip(&garment.link_source) {
        let len = pos[link.a as usize].distance(pos[link.b as usize]);
        if source < pairs {
            pair = pair.max(len);
        } else {
            cord += len;
            gathered += link.rest1;
        }
    }
    let (mut nearest, mut near, mut under) = (f32::MAX, 0, 0);
    for p in pos {
        if let Some(d) = skin.signed(*p) {
            nearest = nearest.min(d);
            near += usize::from(d < SKIN_MM);
            under += usize::from(d < 0.0);
        }
    }
    Fall {
        rest_s: rest.exact_s,
        rest_read_s: rest.read_s,
        seconds: frame as f32 / 60.0,
        top_speed,
        pair,
        cord: cord / gathered,
        skin: nearest,
        near,
        under,
    }
}

/// The fall on the CPU: `cpu::step` on the same garment and the same field.
fn fall_cpu(garment: &Garment, pairs: u32, grid: &SdfGrid, skin: &Skin<'_>) -> Fall {
    let cloth = garment.cloth();
    cloth
        .check(garment.vertex_count(), &mut Vec::new())
        .expect("a cloth the solver takes");
    let mut state = garment.state();
    let mut rest = Rest::default();
    let (mut frame, mut top) = (0, 0.0);
    while frame < 60 * GIVE_UP_S {
        frame += 1;
        step(&mut state, &cloth, &Fabric::TELA, &settings(frame), grid);
        assert!(state.is_finite(), "not a number at frame {frame}");
        top = top_speed(state.vel.iter().map(|v| v.truncate()));
        if rest.frame(frame, top) {
            break;
        }
    }
    let pos: Vec<Vec3> = state.pos.iter().map(|p| p.truncate()).collect();
    measure(garment, pairs, skin, &pos, &rest, frame, top)
}

fn wait(gpu: &Gpu) {
    gpu.device
        .poll(wgpu::PollType::wait_indefinitely())
        .expect("poll");
}

/// The xyz of the `vec4<f32>` in `buffer`, through `staging`.
fn read_xyz(gpu: &Gpu, buffer: &wgpu::Buffer, staging: &wgpu::Buffer) -> Vec<Vec3> {
    let mut encoder = gpu
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    encoder.copy_buffer_to_buffer(buffer, 0, staging, 0, staging.size());
    gpu.queue.submit([encoder.finish()]);
    staging.map_async(wgpu::MapMode::Read, .., |result| result.expect("mapped"));
    wait(gpu);
    let bytes = staging.get_mapped_range(..).expect("mapped").to_vec();
    staging.unmap();
    let float = |at: usize| {
        let mut four = [0_u8; 4];
        four.copy_from_slice(&bytes[at..at + 4]);
        f32::from_le_bytes(four)
    };
    (0..bytes.len() / 16)
        .map(|v| Vec3::new(float(16 * v), float(16 * v + 4), float(16 * v + 8)))
        .collect()
}

/// The fall on the GPU: every pass of the solver, one `sim.solve` per frame.
#[allow(clippy::too_many_lines)] // the buffers of a garment, one by one
fn fall_gpu(
    gpu: &Gpu,
    solver: &Solver,
    garment: &Garment,
    pairs: u32,
    grid: &SdfGrid,
    skin: &Skin<'_>,
) -> Fall {
    use wgpu::BufferUsages as U;
    let make = |label, bytes: &[u8], usage| {
        assert!(!bytes.is_empty(), "{label} is empty");
        let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size: bytes.len() as u64,
            usage: usage | U::COPY_DST,
            mapped_at_creation: false,
        });
        gpu.queue.write_buffer(&buffer, 0, bytes);
        buffer
    };
    let storage = |label, bytes: &[u8]| make(label, bytes, U::STORAGE);
    let optional = |label, bytes: &[u8]| (!bytes.is_empty()).then(|| storage(label, bytes));
    let empty = |label, size: u64, usage| {
        gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size,
            usage,
            mapped_at_creation: false,
        })
    };
    let bytes = garment.bytes();
    let per_vertex = bytes.positions.len() as u64;
    let read = U::STORAGE | U::COPY_SRC;
    // Zero at the start, as a new buffer is.
    let work = |label| empty(label, per_vertex, read);
    let positions = make("test.positions", bytes.positions, read);
    let (vel, disp, delta) = (work("test.vel"), work("test.disp"), work("test.delta"));
    let indices = storage("test.indices", bytes.indices);
    let tri_rest = storage("test.tri_rest", bytes.tri_rest);
    let tri_order = storage("test.tri_order", bytes.tri_order);
    let hinges = [
        optional("test.hinges", bytes.hinges),
        optional("test.vert_hinge_offsets", bytes.vert_hinge_offsets),
        optional("test.vert_hinge_entries", bytes.vert_hinge_entries),
    ];
    let links = optional("test.links", bytes.links);
    let bands = [
        optional("test.bands", bytes.bands),
        optional("test.band_vertices", bytes.band_vertices),
    ];
    let uniforms = empty(
        "test.uniforms",
        solver::UNIFORM_BYTES,
        solver::UNIFORM_USAGES,
    );
    let ranges = empty("test.ranges", solver::RANGES_BYTES, solver::UNIFORM_USAGES);
    let plan = Plan::write(&gpu.queue, &ranges, garment).expect("a plan");

    let [nx, ny, nz] = grid.dims();
    let size = wgpu::Extent3d {
        width: nx,
        height: ny,
        depth_or_array_layers: nz,
    };
    let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("test.field"),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D3,
        format: solver::FIELD_FORMAT,
        usage: solver::FIELD_USAGES,
        view_formats: &[],
    });
    gpu.queue.write_texture(
        texture.as_image_copy(),
        grid.bytes(),
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(2 * nx),
            rows_per_image: Some(ny),
        },
        size,
    );
    let field = empty("test.field", solver::FIELD_BYTES, solver::UNIFORM_USAGES);
    solver::write_field(&gpu.queue, &field, grid);
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());

    let buffers = SolverBuffers {
        positions: &positions,
        vel: &vel,
        disp: &disp,
        delta: &delta,
        indices: &indices,
        tri_rest: &tri_rest,
        tri_order: &tri_order,
        hinges: match &hinges {
            [Some(h), Some(offsets), Some(entries)] => Some(HingeBuffers {
                hinges: h,
                vert_hinge_offsets: offsets,
                vert_hinge_entries: entries,
            }),
            _ => None,
        },
        links: links.as_ref(),
        bands: match &bands {
            [Some(bands), Some(vertices)] => Some(BandBuffers {
                bands,
                band_vertices: vertices,
            }),
            _ => None,
        },
        uniforms: &uniforms,
        ranges: &ranges,
        field: Some(FieldBuffers {
            uniforms: &field,
            view: &view,
        }),
        rest: None,
    };
    let vertex_count = u32::try_from(garment.vertex_count()).expect("few vertices");
    let bindings = solver
        .bind(&gpu.device, &buffers, vertex_count)
        .expect("the buffers of the garment");
    assert!(bindings.collides());
    let staging = empty("test.readback", per_vertex, U::MAP_READ | U::COPY_DST);
    let passes = Passes {
        substeps: DRAPE_SUBSTEPS,
        link_passes: DRAPE_LINK_PASSES,
    };
    eprintln!(
        "  {} dispatches a substep, {} a frame ({} colours of triangles, {} of links, {} tapes)",
        plan.dispatches_per_substep(passes.link_passes, true),
        passes.substeps * plan.dispatches_per_substep(passes.link_passes, true),
        plan.colours(),
        plan.link_colours(),
        garment.bands.len(),
    );

    let mut rest = Rest::default();
    let (mut frame, mut top) = (0, 0.0);
    while frame < 60 * GIVE_UP_S {
        frame += 1;
        let block = Uniforms::new(&Fabric::TELA, &settings(frame));
        solver::write_uniforms(&gpu.queue, &uniforms, &block);
        let mut encoder = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        solver.encode(&mut encoder, &bindings, &plan, passes, None);
        gpu.queue.submit([encoder.finish()]);
        top = top_speed(read_xyz(gpu, &vel, &staging).into_iter());
        assert!(top.is_finite(), "not a number at frame {frame}");
        if rest.frame(frame, top) {
            break;
        }
    }
    let pos = read_xyz(gpu, &positions, &staging);
    measure(garment, pairs, skin, &pos, &rest, frame, top)
}

#[test]
#[ignore = "a measure that prints: the two pleated garments dropped to rest on the GPU"]
fn the_pleated_garments_fall_to_rest_on_the_gpu() {
    let instance =
        wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let Ok(gpu) = pollster::block_on(Gpu::request(&instance, None, &GpuRequest::default())) else {
        eprintln!("warning: no GPU adapter, nothing measured");
        return;
    };
    eprintln!("{} ({:?})", gpu.caps.adapter_name, gpu.caps.backend);
    let solver = Solver::new(&gpu.device);
    let mut passed = true;
    for (name, json) in [("gonna-piega", GONNA), ("corpetto-piega", CORPETTO)] {
        let mut engine = sim_garment::garment(json, 44);
        engine.submit(Command::SetWorn { on: true });
        engine.settle();
        let drape = &engine.scene().drape;
        let garment = drape.garment().expect("the garment worn");
        let pairs = drape.sewing().pairs;
        let body = &engine.scene().body;
        let grid = sim_garment::skin_field(&engine);
        let skin = Skin {
            topo: body.topology(),
            pos: body.skin_positions(),
            normals: body.skin_normals(),
            bvh: Bvh::build(body.topology(), body.skin_positions()),
        };
        let start: Vec<Vec3> = garment
            .positions
            .iter()
            .map(|p| Vec3::new(p[0], p[1], p[2]))
            .collect();
        let posed = measure(garment, pairs, &skin, &start, &Rest::default(), 0, 0.0);
        eprintln!(
            "{name} 44: {} vertices, {} triangles, {} pairs, {} pieces of cord",
            garment.vertex_count(),
            garment.triangle_count(),
            pairs,
            garment.links.len() - pairs as usize,
        );
        eprintln!("  pose: {posed:?}");
        let shader = fall_gpu(&gpu, &solver, garment, pairs, &grid, &skin);
        eprintln!("  GPU:  {shader:?}");
        let oracle = fall_cpu(garment, pairs, &grid, &skin);
        eprintln!("  CPU:  {oracle:?}");
        eprintln!(
            "  GPU − CPU: pair {:+.3} mm, skin {:+.3} mm, rest {:+.2} s",
            shader.pair - oracle.pair,
            shader.skin - oracle.skin,
            shader.rest_s.unwrap_or(f32::NAN) - oracle.rest_s.unwrap_or(f32::NAN),
        );
        let ok = shader.rest_s.is_some() && shader.pair <= PAIR_MM && shader.skin >= SKIN_MM;
        if !ok {
            eprintln!("  NOT as expected: rest, pair ≤ {PAIR_MM} mm, skin ≥ {SKIN_MM} mm");
        }
        passed &= ok;
    }
    assert!(passed, "a fall is not as expected: see above");
}
