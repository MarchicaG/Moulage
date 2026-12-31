//! What packing a garment again allocates (M4-T06; `CONTRIBUTING.md`: reused buffers): with a
//! workspace and a garment that have already held it, nothing. Also when two garments
//! alternate in the same buffers, in either order of the colours, and when one is refused.
//!
//! A test binary of its own with a single test: dhat's global allocator counts every block
//! allocated by the process, so nothing else may run concurrently.

#![allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]

#[path = "../../../tests/alloc/alone.rs"]
mod alone;
mod cpu_common;

use cpu_common::{Diagonals, Sheet};
use glam::{DVec2, DVec3};
use mou_sim::color::{ColorOrder, ROUNDS_COMPACT, ROUNDS_NONE, reverse_groups};
use mou_sim::cpu::Link;
use mou_sim::mesh::SimMesh;
use mou_sim::pack::{
    Garment, Metric, PackError, PackInput, PackPiece, PackWorkspace, Positions, pack, pack_touch,
    vertex_bases, write_normals,
};

fn blocks() -> u64 {
    dhat::HeapStats::get().total_blocks
}

fn mesh_of(sheet: &Sheet) -> SimMesh {
    SimMesh {
        rest: sheet.xy.iter().map(|p| DVec2::new(p.x, -p.y)).collect(),
        fabric: sheet.xy.clone(),
        triangles: sheet.tris.as_chunks::<3>().0.to_vec(),
        ..SimMesh::default()
    }
}

fn main() {
    alone::run(a_garment_packed_again_allocates_nothing);
}

#[allow(clippy::too_many_lines)]
fn a_garment_packed_again_allocates_nothing() {
    let _profiler = dhat::Profiler::builder().testing().build();
    let meshes = [
        mesh_of(&Sheet::new(40, 30, 10.0, Diagonals::Alternate)),
        mesh_of(&Sheet::new(25, 60, 10.0, Diagonals::Same)),
    ];
    let both = [
        PackPiece {
            mesh: &meshes[0],
            piece: 0,
        },
        PackPiece {
            mesh: &meshes[1],
            piece: 1,
        },
        PackPiece {
            mesh: &meshes[0],
            piece: 2,
        },
    ];
    let one = [both[1]];
    let start = |pieces: &[PackPiece<'_>]| -> Vec<DVec3> {
        pieces
            .iter()
            .flat_map(|p| &p.mesh.fabric)
            .map(|p| DVec3::new(p.x, p.y, 0.0))
            .collect()
    };
    let (start_both, start_one) = (start(&both), start(&one));
    let n = start_both.len() as u32;
    // The first piece sewn to the third along a side, and a vertex in five links.
    let mut links: Vec<Link> = (0..31)
        .map(|j| Link {
            a: 41 * j,
            b: n - 1 - 41 * j,
            rest0: 20.0,
            rest1: 0.0,
        })
        .collect();
    links.extend((1..6).map(|k| Link {
        a: 0,
        b: 100 * k,
        rest0: 9.0,
        rest1: 3.0,
    }));
    let metric = vec![[1.0_f64, 0.0, 1.0]; meshes[1].triangles.len()];
    let inputs = [
        PackInput {
            pieces: &both,
            positions: Positions::F64(&start_both),
            metric0: Metric::Paper,
            links: &links,
            tri_order: ColorOrder::Ascending,
            tri_rounds: ROUNDS_NONE,
        },
        PackInput {
            pieces: &one,
            positions: Positions::F64(&start_one),
            metric0: Metric::F64(&metric),
            links: &[],
            tri_order: ColorOrder::Descending,
            tri_rounds: ROUNDS_COMPACT,
        },
        // Refused: the positions of another garment.
        PackInput {
            pieces: &both,
            positions: Positions::F64(&start_one),
            metric0: Metric::Paper,
            links: &links,
            tri_order: ColorOrder::Ascending,
            tri_rounds: ROUNDS_NONE,
        },
    ];

    let mut ws = PackWorkspace::new();
    let mut garment = Garment::new();
    let (mut bases, mut order, mut offsets, mut normals) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let mut sizes = [0; 3];
    // The first round grows the buffers.
    for round in 0..4 {
        let before = blocks();
        for (k, input) in inputs.iter().enumerate() {
            let done = pack(input, &mut ws, &mut garment);
            if k == 2 {
                assert_eq!(done, Err(PackError::Length("positions")));
            } else {
                assert_eq!(done, Ok(()));
                vertex_bases(input.pieces, &mut bases).expect("few vertices");
                reverse_groups(
                    &garment.tri_order,
                    &garment.tri_colors,
                    &mut order,
                    &mut offsets,
                );
                write_normals(
                    &garment.positions,
                    &garment.indices,
                    &garment.vert_tri_offsets,
                    &garment.vert_tri_entries,
                    &mut normals,
                );
                assert_eq!(normals, garment.normals);
                // The lists of the contact, made again in the same buffers (AC-T04).
                assert_eq!(pack_touch(&mut ws, &mut garment), Ok(()));
                assert!(garment.touches());
            }
            if round == 0 {
                sizes[k] = garment.vertex_count();
            } else {
                assert_eq!(
                    garment.vertex_count(),
                    sizes[k],
                    "garment {k}, round {round}"
                );
            }
        }
        if round > 0 {
            assert_eq!(blocks() - before, 0, "round {round} allocated");
        }
    }
    assert_eq!(sizes, [2 * 41 * 31 + 26 * 61, 26 * 61, 0]);
}
