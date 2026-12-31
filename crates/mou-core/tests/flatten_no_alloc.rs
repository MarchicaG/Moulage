//! What the conformal map of a piece allocates (M2-T14; CONTRIBUTING.md: no allocation in the
//! frame loop; plan M2, deviation 8: `faer` may allocate in the frames in which a piece
//! changes). On the two pieces of the reference bodice:
//!
//! - the same triangles on new positions (another size of the body while the lines are
//!   stale): nothing, neither in our buffers nor inside `faer`;
//! - a piece with other triangles, with buffers that have already grown: only what `faer`
//!   allocates to analyse the structure of the matrix. The blocks are counted and pinned
//!   from above, so that a change of the library or of how it is called shows up.
//!
//! A test binary of its own with a single test: dhat's global allocator counts every block
//! allocated by the process, so nothing else may run concurrently.

#[path = "../../../tests/alloc/alone.rs"]
mod alone;
#[allow(dead_code)]
#[path = "../examples/make_golden.rs"]
mod make_golden;

use glam::{DVec2, DVec3};
use make_golden::{Garment, golden_dir, replay};
use mou_core::{Document, Engine};
use mou_pattern::flatten::{FlattenWorkspace, lscm};
use mou_pattern::piece::{PieceMesh, PieceWorkspace, extract};

fn heap() -> (u64, u64) {
    let stats = dhat::HeapStats::get();
    (stats.total_blocks, stats.total_bytes)
}

/// Most blocks allocated to analyse one piece. Measured: 7 for each of the two pieces
/// (0.6 to 0.7 MB: the ordering, the elimination tree and the structure of the factor
/// inside `faer`, and the scratch memory of the factorisation, which is ours to keep).
const ANALYSIS_BLOCKS: u64 = 12;

fn main() {
    alone::run(the_conformal_map_allocates_only_to_analyse_a_new_piece);
}

fn the_conformal_map_allocates_only_to_analyse_a_new_piece() {
    let _profiler = dhat::Profiler::builder().testing().build();

    let path = golden_dir()
        .join(Garment::Bodice.dir())
        .join("project.json");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let doc: Document = serde_json::from_str(&text).expect("a document");
    let mut engine = Engine::new();
    replay(&mut engine, &doc);
    engine.process();
    while engine.curves_pending() > 0 {
        engine.process();
    }
    engine.process();
    let scene = engine.scene();
    let cut = scene.pieces.mesh().expect("the cut of the current lines");
    let body = &scene.body;

    let mut pieces: Vec<(PieceMesh, Vec<DVec3>, Vec<DVec3>)> = Vec::new();
    let mut piece_ws = PieceWorkspace::new();
    for p in doc.pieces.iter() {
        let seed = body.surface_point(p.seed).expect("a seed on the body");
        let region = cut.region_at(seed).expect("a region under the seed");
        let mut mesh = PieceMesh::new();
        assert_eq!(extract(cut, region, &mut piece_ws, &mut mesh), Ok(()));
        let mut pos = Vec::new();
        mesh.positions(body.topology(), body.positions(), &mut pos);
        // The same piece on a body that is not the same: wider, taller.
        let other = pos
            .iter()
            .map(|p| DVec3::new(1.08 * p.x, 1.03 * p.y, 1.12 * p.z))
            .collect();
        pieces.push((mesh, pos, other));
    }
    assert_eq!(pieces.len(), 2);

    let mut ws = FlattenWorkspace::new();
    let mut uv: Vec<DVec2> = Vec::new();
    // Warm-up: the buffers grow to the larger of the two.
    for (mesh, pos, _) in &pieces {
        let before = heap();
        assert_eq!(lscm(mesh, pos, &mut ws, &mut uv), Ok(()));
        let after = heap();
        println!(
            "first map of {} triangles: {} blocks, {} bytes (ours and of faer)",
            mesh.topo.face_count(),
            after.0 - before.0,
            after.1 - before.1
        );
    }

    let mut total = 0.0;
    for round in 0..20 {
        for (mesh, pos, other) in &pieces {
            // Another piece than the last one: the structure is analysed.
            let before = heap();
            assert_eq!(lscm(mesh, pos, &mut ws, &mut uv), Ok(()));
            let analysed = heap();
            assert!(!ws.lscm_stats().reused_structure);
            let blocks = analysed.0 - before.0;
            if round == 0 {
                let (matrix, factor) = ws.conformal_nnz();
                println!(
                    "new piece of {} triangles, buffers grown: {blocks} blocks, {} bytes inside \
                     faer; matrix {matrix} entries, factor {factor}",
                    mesh.topo.face_count(),
                    analysed.1 - before.1
                );
            }
            assert!(
                (1..=ANALYSIS_BLOCKS).contains(&blocks),
                "round {round}: {blocks} blocks to analyse a piece"
            );
            // The same piece on other positions, and back: nothing.
            let before = heap();
            for positions in [other, pos, other] {
                assert_eq!(lscm(mesh, positions, &mut ws, &mut uv), Ok(()));
                assert!(ws.lscm_stats().reused_structure);
                total += uv[uv.len() - 1].length();
            }
            assert_eq!(
                heap().0 - before.0,
                0,
                "round {round}: blocks allocated by a map of the same triangles"
            );
        }
    }
    assert!(total > 0.0);
}
