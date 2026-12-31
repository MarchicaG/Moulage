//! What the centre allocates (M3-T14; CONTRIBUTING.md: no allocation in the frame loop): on the
//! pieces of the two reference garments, flattened with their centre kept straight, with
//! buffers that have already held them.
//!
//! The fold of a piece and its other half, the seams of the pieces with their mirrored
//! copies and the notches along them allocate nothing. A cutting line on the fold with no
//! margins allocates nothing; with margins, what `i_overlay` allocates inside the union,
//! as without a fold: counted here, and bounded.
//!
//! A test binary of its own with a single test: dhat's global allocator counts every block
//! allocated by the process, so nothing else may run concurrently.

#[path = "../../../tests/alloc/alone.rs"]
mod alone;
#[allow(dead_code)]
#[path = "../examples/make_golden.rs"]
mod make_golden;

use glam::DVec2;
use make_golden::{Garment, golden_dir, replay};
use mou_core::{Document, Engine};
use mou_pattern::allowance::{AllowanceWorkspace, Allowances, CutLine, cut_line};
use mou_pattern::flatten::{FlatShape, FlattenJob};
use mou_pattern::outline::{
    CentreKind, OutlineWorkspace, PatternPiece, fold_line, outline, unfolded,
};
use mou_pattern::piece::{PieceMesh, PieceWorkspace, RimKind, extract};
use mou_pattern::seams::{SeamInput, SeamTable, seams};

/// Blocks `i_overlay` may allocate for the union of one piece on the fold, once its
/// buffers have grown: as for a piece that is not (`allowance_no_alloc.rs`).
const UNION_BLOCKS: u64 = 8;

fn blocks() -> u64 {
    dhat::HeapStats::get().total_blocks
}

/// A piece of a garment, outlined with its centre straight.
struct Part {
    id: u32,
    region: u32,
    mesh: PieceMesh,
    outline: PatternPiece,
    /// Its edges, with the one along the centre on the fold, and sewn.
    fold: Vec<Option<CentreKind>>,
    sewn: Vec<Option<CentreKind>>,
}

fn main() {
    alone::run(the_centre_allocates_only_inside_the_union);
}

#[allow(clippy::too_many_lines)]
fn the_centre_allocates_only_inside_the_union() {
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
            // The edge along the centre: within a millimetre of the plane of symmetry.
            let centre: Vec<u32> = (0..mesh.rim_arcs.len())
                .filter(|&arc| {
                    mesh.arc_vertices(arc)
                        .all(|v| pos[v as usize].x.abs() < 1.0)
                })
                .map(|arc| u32::try_from(arc).expect("few arcs"))
                .collect();
            assert_eq!(centre.len(), 1);
            let shape = FlatShape { straight: &centre };
            assert_eq!(job.start_shaped(&mesh, &pos, None, shape), Ok(()));
            assert!(job.advance(u32::MAX));
            let mut printed = PatternPiece::new();
            outline(&mesh, job.flat(), &mut outline_ws, &mut printed);
            let kinds = |kind: CentreKind| -> Vec<Option<CentreKind>> {
                (0..mesh.rim_arcs.len())
                    .map(|e| (e == centre[0] as usize).then_some(kind))
                    .collect()
            };
            pieces.push(Part {
                id: p.id.0,
                region,
                fold: kinds(CentreKind::Fold),
                sewn: kinds(CentreKind::Seam),
                mesh,
                outline: printed,
            });
        }
        garments.push(pieces);
    }

    // The seams with the copies: nothing once the table has held the garment.
    let mut table = SeamTable::new();
    for garment in &garments {
        for kinds in [true, false] {
            let inputs: Vec<SeamInput<'_>> = garment
                .iter()
                .map(|part| SeamInput {
                    id: part.id,
                    region: part.region,
                    mesh: &part.mesh,
                    outline: &part.outline,
                    base: &part.outline,
                    centre: if kinds { &part.sewn } else { &part.fold },
                    fullness: &[],
                })
                .collect();
            seams(&inputs, &mut table);
            let twins = table.seams.iter().filter(|s| s.sides[1].twin).count();
            assert_eq!(twins, if kinds { garment.len() } else { 0 });
            let before = blocks();
            for _ in 0..3 {
                seams(&inputs, &mut table);
            }
            assert_eq!(blocks() - before, 0, "blocks allocated by the seams");
        }
    }

    // The fold, the other half, the cutting line.
    let parts: Vec<&Part> = garments.iter().flatten().collect();
    let widths: Vec<Vec<f64>> = parts
        .iter()
        .map(|part| {
            (0..part.outline.edges.len())
                .map(|e| if e % 3 == 0 { 30.0 } else { 10.0 })
                .collect()
        })
        .collect();
    let mut ws = AllowanceWorkspace::new();
    let mut lines: Vec<CutLine> = vec![CutLine::new(); parts.len()];
    let mut other: Vec<DVec2> = Vec::new();
    let mut expected = Vec::new();
    for _ in 0..2 {
        expected.clear();
        for ((part, widths), line) in parts.iter().zip(&widths).zip(&mut lines) {
            let centre_x = fold_line(&part.outline, &part.fold)
                .expect("straight")
                .expect("a fold")
                .ends[0]
                .x;
            let allowances = Allowances {
                widths,
                centre_x,
                centre: &part.fold,
            };
            assert_eq!(cut_line(&part.outline, allowances, &mut ws, line), Ok(()));
            assert_eq!(
                unfolded(&part.outline, &part.fold, &mut other).map(|f| f.is_some()),
                Ok(true)
            );
            expected.push((line.clone(), centre_x));
        }
    }

    let mut most = 0;
    let mut bare = 0;
    for _ in 0..3 {
        for (k, (part, widths)) in parts.iter().zip(&widths).enumerate() {
            let line = &mut lines[k];
            let centre_x = expected[k].1;
            let before = blocks();
            assert!(fold_line(&part.outline, &part.fold).is_ok());
            assert!(unfolded(&part.outline, &part.fold, &mut other).is_ok());
            assert_eq!(blocks() - before, 0, "blocks allocated by the other half");
            // No margins: the union runs only if a dart is open at the mouth.
            let none = [0.0; 64];
            let allowances = Allowances {
                widths: &none[..widths.len()],
                centre_x,
                centre: &part.fold,
            };
            let before = blocks();
            assert_eq!(cut_line(&part.outline, allowances, &mut ws, line), Ok(()));
            if line.darts.is_empty() {
                assert_eq!(blocks() - before, 0, "blocks allocated with no margins");
                bare += 1;
            }
            // With margins.
            let allowances = Allowances {
                widths,
                centre_x,
                centre: &part.fold,
            };
            let before = blocks();
            assert_eq!(cut_line(&part.outline, allowances, &mut ws, line), Ok(()));
            let spent = blocks() - before;
            let lips = part
                .outline
                .edges
                .iter()
                .filter(|e| e.kind == RimKind::Dart)
                .count();
            println!(
                "piece {k}: {} points, {lips} lips, {} in the cutting line: {spent} blocks",
                part.outline.points.len() - 1,
                line.points.len() - 1
            );
            most = most.max(spent);
            assert_eq!(*line, expected[k].0);
        }
    }
    println!("at most {most} blocks a piece, all inside i_overlay; {bare} lines without a union");
    assert!(bare > 0, "no piece without a union");
    assert!(most <= UNION_BLOCKS, "{most} blocks allocated by a union");
}
