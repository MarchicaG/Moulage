//! What a trial slit allocates (M3-T37; CONTRIBUTING.md: no allocation in the
//! frame loop): once the workspace and the output have held the longest
//! slit, nothing, for any slit as long or shorter, wherever its mouth is,
//! and for one that is refused. It is what a dart proposal runs for every
//! candidate (M3-T38).
//!
//! A test binary of its own with a single test: dhat's global allocator
//! counts every block allocated by the process, so nothing else may run
//! concurrently.

#[path = "../../../tests/alloc/alone.rs"]
mod alone;

use glam::DVec3;
use mou_mesh::cut::{CutMesh, CutWorkspace, Overlay, cut, overlay};
use mou_mesh::shapes;
use mou_mesh::{PathPoint, Topology, VertexId};
use mou_pattern::darts::{SlitError, SlitWorkspace, slit};
use mou_pattern::piece::{PieceMesh, PieceWorkspace, extract};

fn blocks() -> u64 {
    dhat::HeapStats::get().total_blocks
}

/// What checking the invariants of `topo` allocates: the topology does it
/// after every rebuild when debug assertions are on, and only then.
fn check_blocks(topo: &Topology) -> u64 {
    if !cfg!(debug_assertions) {
        return 0;
    }
    let before = blocks();
    assert_eq!(topo.check_invariants(), Ok(()));
    blocks() - before
}

const CELLS: u32 = 12;

fn main() {
    alone::run(a_slit_does_not_allocate_once_the_buffers_have_grown);
}

fn a_slit_does_not_allocate_once_the_buffers_have_grown() {
    let _profiler = dhat::Profiler::builder().testing().build();

    // The whole of a plane of 288 triangles.
    let shape = shapes::grid(CELLS, CELLS);
    let (mut cut_ws, mut ov, mut mesh) = (CutWorkspace::new(), Overlay::new(), CutMesh::new());
    overlay(&shape.topology, &[], &mut cut_ws, &mut ov);
    assert_eq!(
        cut(
            &shape.topology,
            &shape.positions,
            &ov,
            &mut cut_ws,
            &mut mesh
        ),
        Ok(())
    );
    let mut piece = PieceMesh::new();
    assert_eq!(
        extract(&mesh, 0, &mut PieceWorkspace::new(), &mut piece),
        Ok(())
    );
    let at = |i: u32, j: u32| {
        let wanted = PathPoint::Vertex(VertexId(j * (CELLS + 1) + i));
        let v = piece.points.iter().position(|p| *p == wanted);
        u32::try_from(v.expect("a vertex of the plane")).expect("few")
    };
    // Chains up from the lower side and in from the left, the longest
    // first; and one that is refused.
    let mut chains: Vec<Vec<u32>> = Vec::new();
    for len in [9, 2, 5, 9, 1, 7] {
        chains.push((0..=len).map(|j| at(3 + len % 4, j)).collect());
        chains.push((0..=len).map(|i| at(i, 2 + len % 5)).collect());
    }
    let across: Vec<u32> = (0..=CELLS).map(|j| at(6, j)).collect();
    let mut pos: Vec<DVec3> = Vec::new();
    piece.positions(&shape.topology, &shape.positions, &mut pos);

    let mut ws = SlitWorkspace::new();
    let mut opened = PieceMesh::new();
    let mut carried: Vec<DVec3> = Vec::new();
    assert!(slit(&piece, &chains[0], &mut ws, &mut opened).is_ok());
    ws.carry(&pos, &mut carried);

    let mut edges = 0;
    let mut allocated = 0;
    for _ in 0..3 {
        for chain in &chains {
            let before = blocks();
            let found = slit(&piece, chain, &mut ws, &mut opened);
            ws.carry(&pos, &mut carried);
            allocated += blocks() - before;
            assert!(found.is_ok());
            // Beyond the debug check of the topology.
            allocated -= check_blocks(&opened.topo);
            edges += opened.rim.len() - piece.rim.len();
        }
        let before = blocks();
        let refused = slit(&piece, &across, &mut ws, &mut opened);
        allocated += blocks() - before;
        assert_eq!(refused, Err(SlitError::TouchesRim { index: CELLS }));
    }
    assert_eq!(allocated, 0, "{allocated} blocks for {edges} edges of lips");
    assert!(edges > 300);
}
