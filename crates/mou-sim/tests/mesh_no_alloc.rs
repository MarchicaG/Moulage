//! What the mesh of a piece allocates when it is made again (M4-T01; CONTRIBUTING.md: reused
//! buffers): with a workspace and a mesh that have already held the piece, nothing. Also
//! when the pieces alternate in the same buffers, when one is on the fold, when one is
//! refused, and when the mirrored copy is written.
//!
//! A test binary of its own with a single test: dhat's global allocator counts every block
//! allocated by the process, so nothing else may run concurrently.

#[path = "../../../tests/alloc/alone.rs"]
mod alone;
#[allow(dead_code)]
mod mesh_common;

use glam::DVec2;
use mesh_common::{lips, outline};
use mou_pattern::outline::{CentreKind, PatternPiece};
use mou_sim::mesh::{
    Diagonals, GRAIN_UP, MeshError, MeshInput, MeshWorkspace, SimMesh, mesh_piece, segments,
};

/// The lattice these tests were written for, mm: they test the mesher on shapes of
/// their own, not the step of the product (`mou_sim::mesh::STEP_MM`, 15 mm since D77).
const STEP_MM: f64 = 10.0;

fn blocks() -> u64 {
    dhat::HeapStats::get().total_blocks
}

fn p(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

/// A waving closed line in four stretches, about 700 mm across: some five thousand vertices.
fn blob() -> PatternPiece {
    let n = 2000_u32;
    let point = |k: u32| {
        let a = std::f64::consts::TAU * f64::from(k) / f64::from(n);
        let r = 380.0 * (1.0 + 0.1 * (5.0 * a).sin());
        p(r * a.cos() + 500.0, -r * a.sin() + 500.0)
    };
    let stretches: Vec<Vec<DVec2>> = (0..4)
        .map(|q| (q * n / 4..(q + 1) * n / 4).map(point).collect())
        .collect();
    outline(&stretches)
}

/// A rectangle with a dart closed at its mouth and along its first stretch, and a side in
/// one segment (a constraint across the whole lattice).
fn darted() -> PatternPiece {
    let (mouth, apex) = (p(150.0, 0.0), p(150.0, 120.0));
    let mut piece = outline(&[
        vec![p(0.0, 0.0)],
        vec![p(0.0, 200.0)],
        vec![p(300.0, 200.0)],
        vec![p(300.0, 0.0)],
        vec![mouth, p(151.0, 20.0), p(154.0, 70.0)],
        vec![apex, p(146.0, 70.0), p(151.0, 20.0)],
        vec![mouth],
    ]);
    lips(&mut piece, 4, 5);
    piece
}

/// The lips of [`darted`] the wrong way round: refused.
fn crossed() -> PatternPiece {
    let (mouth, apex) = (p(150.0, 0.0), p(150.0, 120.0));
    let mut piece = outline(&[
        vec![p(0.0, 0.0)],
        vec![p(0.0, 200.0)],
        vec![p(300.0, 200.0)],
        vec![p(300.0, 0.0)],
        vec![mouth, p(146.0, 70.0)],
        vec![apex, p(154.0, 70.0)],
        vec![mouth],
    ]);
    lips(&mut piece, 4, 5);
    piece
}

fn main() {
    alone::run(a_mesh_made_again_allocates_nothing);
}

fn a_mesh_made_again_allocates_nothing() {
    let _profiler = dhat::Profiler::builder().testing().build();
    let pieces = [blob(), darted(), crossed()];
    let fold = [Some(CentreKind::Fold), None, None, None, None, None, None];
    let counts: Vec<Vec<u32>> = pieces
        .iter()
        .map(|piece| {
            let mut counts: Vec<u32> = piece
                .edges
                .iter()
                .map(|e| segments(e.len_mm, STEP_MM))
                .collect();
            if counts.len() == 7 {
                counts[5] = counts[4];
                // The bottom side in one segment, the top twice as fine. The two sides
                // beside the bottom in 33 mm, so that no segment is under a tenth of the
                // next (`MIN_SEGMENT_RATIO`: 300 mm against 10 is refused as uneven).
                counts[1] = 1;
                counts[0] = 6;
                counts[2] = 6;
                counts[3] *= 2;
            }
            counts
        })
        .collect();
    // Each piece as it is, and the darted one with its left side on the fold.
    let inputs: Vec<MeshInput<'_>> = [(0, false), (1, false), (1, true), (2, false)]
        .into_iter()
        .map(|(k, folded)| MeshInput {
            piece: &pieces[k],
            counts: &counts[k],
            centre: if folded { &fold } else { &[] },
            grain: GRAIN_UP,
            step_mm: STEP_MM,
            diagonals: Diagonals::Alternate,
        })
        .collect();

    let mut ws = MeshWorkspace::new();
    let mut mesh = SimMesh::new();
    let mut copy = SimMesh::new();
    let mut vertices = [0; 4];
    // The first round grows the buffers.
    for round in 0..4 {
        let before = blocks();
        for (k, input) in inputs.iter().enumerate() {
            let done = mesh_piece(input, &mut ws, &mut mesh);
            if k == 3 {
                assert!(matches!(done, Err(MeshError::Crossing { .. })), "{done:?}");
                assert_eq!(mesh.rest.len(), 0, "a refused piece leaves no mesh");
            } else {
                assert_eq!(done, Ok(()));
                mesh.write_mirrored(&mut copy);
            }
            if round == 0 {
                vertices[k] = mesh.rest.len();
            } else {
                assert_eq!(mesh.rest.len(), vertices[k], "piece {k}, round {round}");
            }
        }
        if round > 0 {
            assert_eq!(blocks() - before, 0, "round {round} allocated");
        }
    }
    assert!(vertices[0] > 4500, "{vertices:?}");
    assert!(
        vertices[2] > vertices[1],
        "the fold doubles the piece: {vertices:?}"
    );
}
