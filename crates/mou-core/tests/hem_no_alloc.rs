//! What a lengthened hem allocates (M2-T23; CONTRIBUTING.md: no allocation in the frame loop): on
//! the pieces of the two reference garments, with buffers that have already held them,
//! nothing: neither the copy of the outline, nor the flags of its edges, nor the drop, nor
//! the seams of the lengthened pieces, at any length, also when the garments alternate in
//! the same buffers. It is what runs at every frame of the drag of a hem.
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
use mou_pattern::hem::{HemError, HemWorkspace, copy_piece, drop_hem, free_edges, hem_edges};
use mou_pattern::outline::{OutlineWorkspace, PatternPiece, outline};
use mou_pattern::piece::{PieceMesh, PieceWorkspace, extract};
use mou_pattern::seams::{SeamInput, SeamTable, seams};

fn blocks() -> u64 {
    dhat::HeapStats::get().total_blocks
}

/// The drops of a drag, mm: in steps of 5, as the tool on the table gives them, to the
/// longest and back to none.
const DROPS: [f64; 8] = [5.0, 50.0, 395.0, 400.0, 1500.0, 600.0, 10.0, 0.0];

/// A piece of a garment: id, region, mesh, outline.
type Part = (u32, u32, PieceMesh, PatternPiece);

/// Lengthens every piece of `garment` by `mm` along the line of the lowest hem of each,
/// into `long`, and makes the table of their seams. Returns how many ends were continued
/// and how many notches there are.
fn lengthen(
    garment: &[Part],
    mm: f64,
    buffers: &mut (Vec<bool>, Vec<bool>, Vec<u32>, HemWorkspace),
    long: &mut [PatternPiece],
    table: &mut SeamTable,
) -> usize {
    let (free, hems, regions, ws) = buffers;
    regions.clear();
    regions.extend(garment.iter().map(|part| part.1));
    let mut count = 0;
    for ((_, _, _, outline), long) in garment.iter().zip(long.iter_mut()) {
        copy_piece(outline, long);
        free_edges(outline, regions, free);
        hem_edges(outline, free, hems);
        let height = |e: usize| outline.edge_points(e).iter().map(|p| p.y).sum::<f64>();
        let lowest = (0..outline.edges.len())
            .filter(|&e| hems[e])
            .max_by(|&a, &b| height(a).total_cmp(&height(b)))
            .expect("a hem");
        let curve = outline.edges[lowest].curve;
        // The sides of the bodice lean towards each other below the waist: the longest
        // drops are refused, and a refusal must not allocate either.
        match drop_hem(long, free, curve, mm, ws) {
            Ok(done) => count += done.prolonged as usize,
            Err(error) => assert_eq!(error, HemError::Crossing, "{mm}"),
        }
    }
    // The inputs of the seams hold references: on the stack, front and back.
    let [front, back] = garment else {
        panic!("front and back");
    };
    let inputs =
        [(front, &long[0]), (back, &long[1])].map(|((id, region, mesh, base), outline)| {
            SeamInput {
                id: *id,
                region: *region,
                mesh,
                outline,
                base,
                centre: &[],
                fullness: &[],
            }
        });
    seams(&inputs, table);
    count + table.notches.len()
}

fn main() {
    alone::run(a_lengthened_hem_does_not_allocate_once_the_buffers_have_grown);
}

fn a_lengthened_hem_does_not_allocate_once_the_buffers_have_grown() {
    let _profiler = dhat::Profiler::builder().testing().build();

    let mut garments: Vec<Vec<Part>> = Vec::new();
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
        assert_eq!(pieces.len(), 2, "front and back");
        garments.push(pieces);
    }

    // Warm-up: the buffers hold every garment once, at its longest.
    let mut buffers = (Vec::new(), Vec::new(), Vec::new(), HemWorkspace::new());
    let mut long = vec![PatternPiece::new(); 2];
    let mut table = SeamTable::new();
    for garment in &garments {
        for mm in DROPS {
            lengthen(garment, mm, &mut buffers, &mut long, &mut table);
        }
    }

    let before = blocks();
    let mut found = 0;
    for _ in 0..3 {
        for garment in &garments {
            for mm in DROPS {
                found += lengthen(garment, mm, &mut buffers, &mut long, &mut table);
            }
        }
    }
    let after = blocks();
    assert!(found > 300, "{found} prolongations and notches");
    assert_eq!(after - before, 0, "blocks allocated by the lengthened hems");
}
