//! The normals pass on the GPU (M4-T10) against `pack::write_normals`: within
//! [`NORMAL_TOL`] on a waved lattice and on a garment of several pieces with a fold, a
//! mirrored copy and seams; the fallback where there is no area; the same bytes twice;
//! nothing read or written past the vertices of the garment; the timestamps of the pass.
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
mod mesh_common;
#[path = "gpu_common/parts.rs"]
mod parts;

use std::sync::OnceLock;

use cpu_common::{Diagonals, Sheet};
use glam::{DVec2, DVec3, Vec3};
use gpu_common::{Gpu, NormalsSet, PassTimer, UNWRITTEN, gpu_or_skip};
use mou_sim::color::{ColorOrder, ROUNDS_NONE};
use mou_sim::cpu::Link;
use mou_sim::gpu::normals::{
    LABEL, MAX_VERTICES, Normals, NormalsBuffers, NormalsError, WORKGROUP_SIZE,
};
use mou_sim::mesh::SimMesh;
use mou_sim::pack::{
    Buffer, Garment, MAX_STORAGE_BUFFERS, Metric, NORMAL_FALLBACK, PASSES, PackInput, PackPiece,
    PackWorkspace, Positions, pack, write_normals,
};
use parts::garment_parts;
use proptest::prelude::*;

/// How far a component of a normal of the GPU may be from that of `write_normals` (M4 plan,
/// T10). Both are `f32`; they differ where the GPU contracts a product and a sum into one
/// operation (the cross product) and in how it rounds the square root and the division.
const NORMAL_TOL: f32 = 1e-4;

/// The device and the pipeline, made once for the whole binary: the pipeline is what the
/// application makes once.
fn gpu() -> Option<&'static (Gpu, Normals)> {
    static GPU: OnceLock<Option<(Gpu, Normals)>> = OnceLock::new();
    GPU.get_or_init(|| {
        let gpu = gpu_or_skip()?;
        let normals = Normals::new(&gpu.device);
        Some((gpu, normals))
    })
    .as_ref()
}

fn reference(garment: &Garment) -> Vec<[f32; 4]> {
    let mut out = Vec::new();
    write_normals(
        &garment.positions,
        &garment.indices,
        &garment.vert_tri_offsets,
        &garment.vert_tri_entries,
        &mut out,
    );
    out
}

/// The largest difference of a component between two lists of normals.
fn worst(a: &[[f32; 4]], b: &[[f32; 4]]) -> f32 {
    assert_eq!(a.len(), b.len());
    a.iter()
        .flatten()
        .zip(b.iter().flatten())
        .map(|(x, y)| (x - y).abs())
        .fold(0.0, f32::max)
}

/// Runs the pass twice on the garment, in buffers with room for `spare` more vertices:
/// the normals of the GPU, after checking that both runs give the same bytes, that every
/// normal is a unit vector with `w` 0 and that the spare elements are untouched.
fn gpu_normals(gpu: &Gpu, normals: &Normals, garment: &Garment, spare: usize) -> Vec<[f32; 4]> {
    let set = NormalsSet::of(gpu, garment, spare);
    let bindings = set.bind(gpu, normals);
    assert_eq!(
        bindings.workgroups(),
        set.vertex_count.div_ceil(WORKGROUP_SIZE)
    );
    set.run(gpu, normals, &bindings);
    let first = set.read(gpu);
    set.forget(gpu);
    set.run(gpu, normals, &bindings);
    let second = set.read(gpu);
    assert_eq!(
        bytemuck::cast_slice::<_, u8>(&first),
        bytemuck::cast_slice::<_, u8>(&second),
        "two runs, two results"
    );
    let (written, rest) = first.split_at(garment.vertex_count());
    assert!(rest.iter().all(|n| *n == UNWRITTEN), "written past the end");
    for n in written {
        let length = Vec3::new(n[0], n[1], n[2]).length();
        assert!((length - 1.0).abs() < 1e-5 && n[3] == 0.0, "{n:?}");
    }
    written.to_vec()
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

/// The pass binds what the table of the packed garment says, under the limit of WebGPU.
#[test]
fn the_pass_binds_five_storage_buffers() {
    let pass = PASSES
        .iter()
        .find(|p| p.name == "normals")
        .expect("the pass");
    assert_eq!(
        pass.reads,
        [
            Buffer::Pos,
            Buffer::Indices,
            Buffer::VertTriOffsets,
            Buffer::VertTriEntries
        ]
    );
    assert_eq!(pass.writes, [Buffer::Normals]);
    assert!(pass.storage_buffers() == 5 && 5 <= MAX_STORAGE_BUFFERS);
    assert_eq!(LABEL, "sim.normals");
    // The shader declares what the table says and the workgroup the dispatch counts on.
    let shader = include_str!("../src/shaders/normals.wgsl");
    assert_eq!(shader.matches("var<storage").count(), 5);
    assert!(shader.contains(&format!("@workgroup_size({WORKGROUP_SIZE})")));
}

/// A lattice waved in both directions, of each kind of diagonals, sized so that the last
/// workgroup is partly empty.
#[test]
fn a_waved_lattice_has_the_normals_of_the_cpu() {
    let Some((gpu, normals)) = gpu() else {
        return;
    };
    for diagonals in [Diagonals::Same, Diagonals::Alternate] {
        let sheet = Sheet::new(70, 45, 10.0, diagonals);
        let mesh = mesh_of(&sheet);
        let start: Vec<Vec3> = sheet
            .xy
            .iter()
            .map(|p| {
                let z = 40.0 * (p.x / 60.0).sin() * (p.y / 85.0).cos();
                Vec3::new(p.x as f32, 900.0 + p.y as f32, z as f32)
            })
            .collect();
        let garment = packed(
            &[PackPiece {
                mesh: &mesh,
                piece: 0,
            }],
            Positions::F32(&start),
            &[],
        );
        assert!(
            !garment
                .vertex_count()
                .is_multiple_of(WORKGROUP_SIZE as usize)
        );
        let cpu = reference(&garment);
        assert_eq!(cpu, garment.normals, "the packed normals are the reference");
        let got = gpu_normals(gpu, normals, &garment, 100);
        let far = worst(&got, &cpu);
        eprintln!(
            "lattice {diagonals:?}: {} vertices, worst {far:e}",
            got.len()
        );
        assert!(far <= NORMAL_TOL, "{far}");
        // The sheet is not flat: the normals are not all the same.
        assert!(worst(&got, &vec![got[0]; got.len()]) > 0.1);
    }
}

/// Pieces from the triangulation, one mirrored and one unfolded, sewn, wrapped round a
/// cylinder at the height of a body: the normals of the GPU are those of the CPU and point
/// outwards.
#[test]
fn a_garment_of_several_pieces_has_the_normals_of_the_cpu() {
    let Some((gpu, normals)) = gpu() else {
        return;
    };
    let (meshes, links) = garment_parts();
    let pieces: Vec<PackPiece<'_>> = meshes
        .iter()
        .zip([4, 4, 9, 2])
        .map(|(mesh, piece)| PackPiece { mesh, piece })
        .collect();
    let radius = 200.0_f64;
    let outward = |uv: &DVec2| {
        let a = uv.x / radius;
        DVec3::new(a.sin(), 0.0, a.cos())
    };
    let start: Vec<DVec3> = pieces
        .iter()
        .flat_map(|p| &p.mesh.fabric)
        .map(|uv| outward(uv) * radius + DVec3::new(0.0, 1000.0 + uv.y, 0.0))
        .collect();
    let garment = packed(&pieces, Positions::F64(&start), &links);
    assert!(garment.links.len() > 10, "sewn");
    let cpu = reference(&garment);
    let got = gpu_normals(gpu, normals, &garment, 0);
    let far = worst(&got, &cpu);
    eprintln!(
        "garment: {} vertices, {} triangles, worst {far:e}",
        garment.vertex_count(),
        garment.triangle_count()
    );
    assert!(far <= NORMAL_TOL, "{far}");
    for (normal, uv) in got.iter().zip(pieces.iter().flat_map(|p| &p.mesh.fabric)) {
        let n = Vec3::new(normal[0], normal[1], normal[2]);
        assert!(n.dot(outward(uv).as_vec3()) > 0.999);
    }
}

/// Vertices with no area around them get the fallback, as on the CPU: a vertex in no
/// triangle, a triangle collapsed to a point, one collapsed to a segment, and a triangle
/// with its own reverse (the two sums cancel).
#[test]
fn where_there_is_no_area_the_normal_is_the_fallback() {
    let Some((gpu, normals)) = gpu() else {
        return;
    };
    let positions = [
        // 0–2: a triangle and its reverse.
        [100.0, 950.0, 3.0, 1.0],
        [110.0, 950.0, 4.0, 1.0],
        [100.0, 960.0, 5.0, 1.0],
        // 3: in no triangle.
        [5.0; 4],
        // 4–6: one point three times.
        [33.3, 977.7, -12.1, 1.0],
        [33.3, 977.7, -12.1, 1.0],
        [33.3, 977.7, -12.1, 1.0],
        // 7–9: on a line along x.
        [10.0, 900.0, 7.0, 1.0],
        [20.0, 900.0, 7.0, 1.0],
        [40.0, 900.0, 7.0, 1.0],
        // 10–12: a triangle facing +z, alone.
        [0.0, 0.0, 0.0, 1.0],
        [1.0, 0.0, 0.0, 1.0],
        [0.0, 1.0, 0.0, 1.0],
    ];
    let indices = [0, 1, 2, 0, 2, 1, 4, 5, 6, 7, 8, 9, 10, 11, 12];
    // Corners by vertex: 3 · triangle + place.
    let offsets = [0, 2, 4, 6, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15];
    let entries = [0, 3, 1, 5, 2, 4, 6, 7, 8, 9, 10, 11, 12, 13, 14];
    let mut cpu = Vec::new();
    write_normals(&positions, &indices, &offsets, &entries, &mut cpu);
    assert_eq!(cpu[..10], [NORMAL_FALLBACK; 10]);
    assert_eq!(cpu[10..], [[0.0, 0.0, 1.0, 0.0]; 3]);

    let set = NormalsSet::upload(gpu, &positions, &indices, &offsets, &entries, 3);
    let bindings = set.bind(gpu, normals);
    set.run(gpu, normals, &bindings);
    let got = set.read(gpu);
    assert_eq!(got[..13], cpu[..], "the fallback, to the bit");
    assert_eq!(got[13..], [UNWRITTEN; 3]);
}

/// What cannot be bound is refused before wgpu sees it.
#[test]
fn buffers_that_do_not_hold_the_garment_are_refused() {
    let Some((gpu, normals)) = gpu() else {
        return;
    };
    let sheet = Sheet::new(2, 2, 10.0, Diagonals::Same);
    let mesh = mesh_of(&sheet);
    let garment = packed(
        &[PackPiece {
            mesh: &mesh,
            piece: 0,
        }],
        Positions::F32(&sheet.upright()),
        &[],
    );
    let set = NormalsSet::of(gpu, &garment, 0);
    let bind = |buffers: &NormalsBuffers<'_>, n| normals.bind(&gpu.device, buffers, n).err();
    assert_eq!(bind(&set.buffers(), 0), Some(NormalsError::Empty));
    assert_eq!(
        bind(&set.buffers(), MAX_VERTICES + 1),
        Some(NormalsError::TooManyVertices)
    );
    assert_eq!(bind(&set.buffers(), 10), Some(NormalsError::BufferTooSmall));
    assert_eq!(bind(&set.buffers(), 9), None);
    // Bound for fewer vertices than the buffers hold, the pass writes those and no other
    // (their triangles reach vertices outside the binding: the values are not a garment's).
    let fewer = normals
        .bind(&gpu.device, &set.buffers(), 4)
        .expect("a prefix");
    set.run(gpu, normals, &fewer);
    let got = set.read(gpu);
    assert!(got[..4].iter().all(|n| *n != UNWRITTEN));
    assert_eq!(got[4..], [UNWRITTEN; 5]);
}

/// The pass takes the timestamp writes of a frame's timers and its end follows its
/// beginning.
#[test]
fn the_pass_is_timed() {
    let Some((gpu, normals)) = gpu() else {
        return;
    };
    let Some(timer) = PassTimer::new(gpu) else {
        eprintln!("warning: no timestamp queries on this adapter, skipping");
        return;
    };
    let sheet = Sheet::new(100, 100, 10.0, Diagonals::Alternate);
    let mesh = mesh_of(&sheet);
    let garment = packed(
        &[PackPiece {
            mesh: &mesh,
            piece: 0,
        }],
        Positions::F32(&sheet.upright()),
        &[],
    );
    let set = NormalsSet::of(gpu, &garment, 0);
    let bindings = set.bind(gpu, normals);
    let mut encoder = gpu
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("test"),
        });
    normals.encode(&mut encoder, &bindings, Some(timer.writes()));
    gpu.queue.submit([encoder.finish()]);
    // Like the timers of `mou-render`, an invalid sample (a zero tick, as Metal gives with
    // the screen locked, or an end before the beginning) is a missing sample, not a time.
    if let Some(ms) = timer.wait(gpu) {
        eprintln!("{LABEL}: {ms:.4} ms for {} vertices", set.vertex_count);
        assert!(ms < 1000.0, "{ms}");
    } else {
        eprintln!("warning: {LABEL}: invalid timestamps (screen locked?), time not checked");
    }
    assert_eq!(set.read(gpu), garment.normals, "a flat sheet, to the bit");
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]

    /// A lattice thrown on a coarse integer grid: folded, with coincident vertices and
    /// triangles of no area. Every product is exact in `f32`, so the sums of the GPU are
    /// those of the CPU whatever it contracts: the same vertices get the fallback, and the
    /// others agree within the tolerance.
    #[test]
    fn crumpled_lattices_agree_with_the_cpu(
        nx in 1_usize..9,
        ny in 1_usize..9,
        alternate in any::<bool>(),
        spare in 0_usize..70,
        seed in proptest::collection::vec((-3_i8..=3, -3_i8..=3, -3_i8..=3), 100),
    ) {
        let Some((gpu, normals)) = gpu() else {
            return Ok(());
        };
        let diagonals = if alternate { Diagonals::Alternate } else { Diagonals::Same };
        let sheet = Sheet::new(nx, ny, 10.0, diagonals);
        let mesh = mesh_of(&sheet);
        let start: Vec<Vec3> = (0..sheet.vertex_count())
            .map(|v| {
                let (x, y, z) = seed[v];
                Vec3::new(f32::from(x), f32::from(y), f32::from(z))
            })
            .collect();
        let garment = packed(
            &[PackPiece { mesh: &mesh, piece: 0 }],
            Positions::F32(&start),
            &[],
        );
        let cpu = reference(&garment);
        let got = gpu_normals(gpu, normals, &garment, spare);
        for (g, c) in got.iter().zip(&cpu) {
            prop_assert_eq!(*g == NORMAL_FALLBACK, *c == NORMAL_FALLBACK);
        }
        prop_assert!(worst(&got, &cpu) <= NORMAL_TOL);
    }
}
