//! What counts and sewing allocate when they are made again (M4-T02; CONTRIBUTING.md: reused
//! buffers): with buffers that have already held the garment, nothing. Also when two
//! garments alternate in the same buffers, and when the start distances are filled in.
//!
//! A test binary of its own with a single test: dhat's global allocator counts every block
//! allocated by the process, so nothing else may run concurrently.

#[path = "../../../tests/alloc/alone.rs"]
mod alone;
#[allow(dead_code)]
mod mesh_common;

use glam::{DVec2, Vec4};
use mesh_common::outline;
use mou_pattern::outline::{CentreKind, PatternPiece};
use mou_pattern::seams::{Seam, SeamKind, SeamSide};
use mou_sim::mesh::{Diagonals, GRAIN_UP, MeshInput, MeshWorkspace, SimMesh, mesh_piece};
use mou_sim::sew::{EdgeCounts, SewPiece, Sewing, edge_counts, sew};

/// The lattice these tests were written for, mm: they test the mesher on shapes of
/// their own, not the step of the product (`mou_sim::mesh::STEP_MM`, 15 mm since D77).
const STEP_MM: f64 = 10.0;

fn blocks() -> u64 {
    dhat::HeapStats::get().total_blocks
}

fn rect(x: f64, w: f64, h: f64) -> PatternPiece {
    outline(&[
        vec![DVec2::new(x, 0.0)],
        vec![DVec2::new(x, h)],
        vec![DVec2::new(x + w, h)],
        vec![DVec2::new(x + w, 0.0)],
    ])
}

fn seam(a: (u32, u32), b: (u32, u32), twin: bool) -> Seam {
    let side = |(piece, edge): (u32, u32), other: bool| SeamSide {
        piece,
        edge,
        reversed: other && !twin,
        twin: other && twin,
    };
    Seam {
        arc: 0,
        curve: 0,
        kind: SeamKind::Join,
        sides: [side(a, false), side(b, true)],
        label: 0,
        len_mm: [f64::NAN; 2],
        fullness: [1.0; 2],
        run: 0,
    }
}

fn main() {
    alone::run(counts_and_sewing_made_again_allocate_nothing);
}

fn counts_and_sewing_made_again_allocate_nothing() {
    let _profiler = dhat::Profiler::builder().testing().build();

    // A back sewn on the centre and a front on the fold, a gathered hem, a side seam; and a
    // smaller garment of one piece sewn to itself.
    let outlines = [rect(0.0, 300.0, 600.0), rect(300.0, 300.0, 600.0)];
    let centres = [
        vec![Some(CentreKind::Seam), None, None, None],
        vec![None, None, Some(CentreKind::Fold), None],
    ];
    let gather = [1.0, 1.6, 1.0, 1.0];
    let pieces = [
        SewPiece {
            outline: &outlines[0],
            centre: &centres[0],
            gather: &gather,
            copy: true,
        },
        SewPiece {
            outline: &outlines[1],
            centre: &centres[1],
            gather: &[],
            copy: false,
        },
    ];
    let seams = [seam((0, 2), (1, 0), false), seam((0, 0), (0, 0), true)];
    let round = [rect(0.0, 200.0, 100.0)];
    let one = [SewPiece {
        outline: &round[0],
        centre: &[],
        gather: &[],
        copy: false,
    }];
    let one_seams = [seam((0, 2), (0, 0), false)];

    let mut counts = EdgeCounts::new();
    let mut ws = MeshWorkspace::new();
    let mut mesh_all = |pieces: &[SewPiece<'_>], seams: &[Seam], counts: &mut EdgeCounts| {
        edge_counts(pieces, seams, STEP_MM, counts);
        pieces
            .iter()
            .enumerate()
            .map(|(i, piece)| {
                let mut mesh = SimMesh::new();
                let input = MeshInput {
                    piece: piece.outline,
                    counts: counts.of(i),
                    centre: piece.centre,
                    grain: GRAIN_UP,
                    step_mm: STEP_MM,
                    diagonals: Diagonals::Alternate,
                };
                mesh_piece(&input, &mut ws, &mut mesh).expect("a mesh");
                mesh
            })
            .collect::<Vec<SimMesh>>()
    };
    let one_meshes = mesh_all(&one, &one_seams, &mut counts);
    let meshes = mesh_all(&pieces, &seams, &mut counts);

    let mut sewing = Sewing::new();
    sew(&pieces, &meshes, &seams, &mut sewing);
    assert!(sewing.pairs > 100 && !sewing.cord_links().is_empty());
    assert!(sewing.unsewn.is_empty() && sewing.unpaired == 0);
    let positions = vec![Vec4::ONE; sewing.vertices as usize];
    // Pairs and cords start from the pose (D93): here all at one point.
    let mut first = sewing.clone();
    first.set_start(&positions);

    let before = blocks();
    for _ in 0..4 {
        edge_counts(&one, &one_seams, STEP_MM, &mut counts);
        sew(&one, &one_meshes, &one_seams, &mut sewing);
        edge_counts(&pieces, &seams, STEP_MM, &mut counts);
        sew(&pieces, &meshes, &seams, &mut sewing);
        sewing.set_start(&positions);
    }
    let allocated = blocks() - before;
    assert_eq!(
        allocated, 0,
        "blocks allocated by counts and sewing made again"
    );
    assert_eq!(sewing, first, "the same sewing");
}
