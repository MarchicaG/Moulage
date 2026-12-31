//! What the table of the seams allocates (M2-T21; CONTRIBUTING.md: no allocation in the frame
//! loop): on the pieces of the two reference garments, with a table that has already held
//! them, nothing; also when the garments alternate in the same table.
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
use mou_pattern::flatten::FlattenJob;
use mou_pattern::outline::{OutlineWorkspace, PatternPiece, outline};
use mou_pattern::piece::{PieceMesh, PieceWorkspace, extract};
use mou_pattern::seams::{SeamInput, SeamTable, seams};

fn blocks() -> u64 {
    dhat::HeapStats::get().total_blocks
}

fn main() {
    alone::run(the_seams_do_not_allocate_once_the_table_has_grown);
}

fn the_seams_do_not_allocate_once_the_table_has_grown() {
    let _profiler = dhat::Profiler::builder().testing().build();

    // Per garment, its pieces: id, region, mesh, outline.
    let mut garments: Vec<Vec<(u32, u32, PieceMesh, PatternPiece)>> = Vec::new();
    let mut job = FlattenJob::new();
    let mut piece_ws = PieceWorkspace::new();
    let mut outline_ws = OutlineWorkspace::new();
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
        let mut pieces = Vec::new();
        for p in doc.pieces.iter() {
            let seed = body.surface_point(p.seed).expect("a seed on the body");
            let region = cut.region_at(seed).expect("a region under the seed");
            let mut mesh = PieceMesh::new();
            assert_eq!(extract(cut, region, &mut piece_ws, &mut mesh), Ok(()));
            let mut pos = Vec::new();
            mesh.positions(body.topology(), body.positions(), &mut pos);
            assert_eq!(job.start(&mesh, &pos, None), Ok(()));
            assert!(job.advance(u32::MAX));
            let mut printed = PatternPiece::new();
            outline(&mesh, job.flat(), &mut outline_ws, &mut printed);
            pieces.push((p.id.0, region, mesh, printed));
        }
        garments.push(pieces);
    }
    let inputs: Vec<Vec<SeamInput<'_>>> = garments
        .iter()
        .map(|pieces| {
            pieces
                .iter()
                .map(|(id, region, mesh, outline)| SeamInput {
                    id: *id,
                    region: *region,
                    mesh,
                    outline,
                    base: outline,
                    centre: &[],
                    fullness: &[],
                })
                .collect()
        })
        .collect();

    // Warm-up: the table holds every garment once.
    let mut table = SeamTable::new();
    let mut expected = Vec::new();
    for garment in &inputs {
        seams(garment, &mut table);
        expected.push(table.clone());
    }

    let before = blocks();
    let mut found = 0;
    for _ in 0..3 {
        for (garment, expected) in inputs.iter().zip(&expected) {
            seams(garment, &mut table);
            found += table.seams.len() + table.notches.len();
            assert_eq!(table, *expected);
        }
    }
    let after = blocks();
    assert!(found > 60, "{found} seams and notches");
    assert_eq!(after - before, 0, "blocks allocated by the seams");
}
