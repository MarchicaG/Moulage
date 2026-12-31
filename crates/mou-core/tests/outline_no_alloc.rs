//! What the outlines and the table allocate (M2-T16; CONTRIBUTING.md: no allocation in the frame
//! loop): on the pieces of the two reference garments, with a workspace and outlines that
//! have already held them, nothing. Also when the pieces arrive in another order, each into
//! the outline that held another: the buffers have grown to the largest.
//!
//! A test binary of its own with a single test: dhat's global allocator counts every block
//! allocated by the process, so nothing else may run concurrently.

#[path = "../../../tests/alloc/alone.rs"]
mod alone;
#[allow(dead_code)]
#[path = "../examples/make_golden.rs"]
mod make_golden;

use make_golden::{Garment, golden_dir, replay};
use mou_core::{Document, Engine};
use mou_pattern::flatten::{FlatPiece, FlattenJob};
use mou_pattern::outline::{OutlineWorkspace, PatternPiece, outline};
use mou_pattern::piece::{PieceMesh, PieceWorkspace, extract};
use mou_pattern::sheet::table;

fn blocks() -> u64 {
    dhat::HeapStats::get().total_blocks
}

fn main() {
    alone::run(outlines_and_table_do_not_allocate_once_their_buffers_have_grown);
}

fn outlines_and_table_do_not_allocate_once_their_buffers_have_grown() {
    let _profiler = dhat::Profiler::builder().testing().build();

    let mut pieces: Vec<(PieceMesh, FlatPiece)> = Vec::new();
    let mut job = FlattenJob::new();
    let mut piece_ws = PieceWorkspace::new();
    for garment in Garment::ALL {
        let path = golden_dir().join(garment.dir()).join("project.json");
        let text =
            std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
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
        for p in doc.pieces.iter() {
            let seed = body.surface_point(p.seed).expect("a seed on the body");
            let region = cut.region_at(seed).expect("a region under the seed");
            let mut mesh = PieceMesh::new();
            assert_eq!(extract(cut, region, &mut piece_ws, &mut mesh), Ok(()));
            let mut pos = Vec::new();
            mesh.positions(body.topology(), body.positions(), &mut pos);
            assert_eq!(job.start(&mesh, &pos, None), Ok(()));
            assert!(job.advance(u32::MAX));
            pieces.push((mesh, job.flat().clone()));
        }
    }
    let count = pieces.len();
    assert!(count >= 4, "{count} pieces");

    let mut ws = OutlineWorkspace::new();
    let mut outlines = vec![PatternPiece::new(); count];
    let mut places = Vec::with_capacity(count);
    // Warm-up: every outline holds every piece once, so each buffer grows to the largest.
    for shift in 0..count {
        for (i, out) in outlines.iter_mut().enumerate() {
            let (mesh, flat) = &pieces[(i + shift) % count];
            outline(mesh, flat, &mut ws, out);
        }
    }
    let expected = outlines.clone();

    let before = blocks();
    let mut points = 0;
    for shift in 0..count {
        for (i, out) in outlines.iter_mut().enumerate() {
            let (mesh, flat) = &pieces[(i + shift) % count];
            outline(mesh, flat, &mut ws, out);
            points += out.points.len();
        }
        // The table of four of them (a slice of references on the stack, as the engine
        // would keep one in a buffer of its own).
        let refs = [&outlines[0], &outlines[1], &outlines[2], &outlines[3]];
        let size = table(&refs, 15.0, &mut places);
        assert!(size.x > 0.0 && places.len() == 4);
    }
    let after = blocks();
    assert_eq!(after - before, 0, "outline and table allocated");
    assert!(points > 100);
    // And the last round was that of the warm-up again: the same outlines.
    assert_eq!(outlines, expected);
}
