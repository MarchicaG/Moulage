//! Extracting the mesh of a piece does not allocate once its buffers have grown (M2-T13;
//! CONTRIBUTING.md: no allocation in the frame loop): the two pieces of the reference bodice, the
//! rest of the body and a region that does not exist, extracted again and again from the
//! cut of the engine, with their positions and the lengths of their rims.
//!
//! In builds with debug assertions `Topology::rebuild` checks its invariants, and that
//! check allocates: the test allows exactly the blocks of one such check per piece.
//!
//! A test binary of its own with a single test: dhat's global allocator counts every block
//! allocated by the process, so nothing else may run concurrently.

#[path = "../../../tests/alloc/alone.rs"]
mod alone;
#[allow(dead_code)]
#[path = "../examples/make_golden.rs"]
mod make_golden;

use glam::DVec3;
use make_golden::{Garment, golden_dir, replay};
use mou_core::{Document, Engine};
use mou_mesh::Topology;
use mou_pattern::piece::{PieceError, PieceMesh, PieceWorkspace, extract};

fn blocks() -> u64 {
    dhat::HeapStats::get().total_blocks
}

/// Blocks the invariant check of `topo` allocates.
fn check_blocks(topo: &Topology) -> u64 {
    let before = blocks();
    assert_eq!(topo.check_invariants(), Ok(()));
    blocks() - before
}

fn main() {
    alone::run(extracting_a_piece_does_not_allocate);
}

fn extracting_a_piece_does_not_allocate() {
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

    // The regions of the two pieces, the largest of the others (the rest of the body, a
    // disk too: tens of thousands of triangles) and one that does not exist.
    let mut ws = PieceWorkspace::new();
    let mut piece = PieceMesh::new();
    let mut pos: Vec<DVec3> = Vec::new();
    let mut regions: Vec<u32> = doc
        .pieces
        .iter()
        .map(|p| {
            let seed = body.surface_point(p.seed).expect("a seed on the body");
            cut.region_at(seed).expect("a region under the seed")
        })
        .collect();
    assert_eq!(regions.len(), 2);
    let rest = (0..cut.region_count)
        .filter(|r| !regions.contains(r))
        .max_by_key(|&r| cut.region_faces(r).len())
        .expect("the rest of the body");
    assert!(cut.region_faces(rest).len() > 10_000);
    regions.push(rest);
    let missing = cut.region_count;
    regions.push(missing);

    // Warm-up: every buffer grows to the largest of them.
    let mut checks = [0_u64; 4];
    for (k, &region) in regions.iter().enumerate() {
        let result = extract(cut, region, &mut ws, &mut piece);
        if region == missing {
            assert_eq!(result, Err(PieceError::NoRegion));
        } else {
            assert_eq!(result, Ok(()));
        }
        piece.positions(body.topology(), body.positions(), &mut pos);
        // What the debug assertion of the topology costs for this piece.
        checks[k] = if cfg!(debug_assertions) {
            check_blocks(&piece.topo)
        } else {
            0
        };
    }

    let mut total = 0.0;
    for round in 0..50 {
        for (k, &region) in regions.iter().enumerate() {
            let before = blocks();
            let ok = extract(cut, region, &mut ws, &mut piece).is_ok();
            piece.positions(body.topology(), body.positions(), &mut pos);
            for arc in 0..piece.rim_arcs.len() {
                total += piece.arc_length(arc, &pos);
            }
            let allocated = blocks() - before;
            assert_eq!(ok, region != missing);
            assert_eq!(
                allocated, checks[k],
                "round {round}, region {region}: blocks beyond the debug check of the topology"
            );
        }
    }
    assert!(total > 0.0);
    println!("blocks of the debug check per piece: {checks:?}");
}
