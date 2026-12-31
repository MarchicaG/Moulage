//! What the cutting lines allocate (M2-T22; CONTRIBUTING.md: no allocation in the frame loop):
//! on the pieces of the two reference garments, with a workspace and cutting lines that
//! have already held them.
//!
//! Nothing of `mou_pattern::allowance` allocates: a piece with no margins and no dart
//! open at the mouth, which does not go through the union, allocates nothing, and neither
//! do the marks of the notches. What a piece with margins allocates is allocated inside
//! `i_overlay`, in the union: counted here, and bounded.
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
use mou_pattern::allowance::{
    AllowanceWorkspace, Allowances, CutLine, NotchMark, centre_x, cut_line, notch_marks,
};
use mou_pattern::flatten::FlattenJob;
use mou_pattern::outline::{OutlineWorkspace, PatternPiece, outline};
use mou_pattern::piece::{PieceMesh, PieceWorkspace, RimKind, extract};
use mou_pattern::seams::{SeamInput, SeamTable, seams};

/// Blocks `i_overlay` may allocate for the union of one piece, once its buffers have
/// grown. Measured (`i_overlay` 9.2, `overlay_into` on a reused `Overlay`): 3 for the
/// pieces of the skirt, 5 and 6 for those of the bodice.
const UNION_BLOCKS: u64 = 8;

fn blocks() -> u64 {
    dhat::HeapStats::get().total_blocks
}

/// A piece of a garment, outlined.
struct Part {
    id: u32,
    region: u32,
    mesh: PieceMesh,
    outline: PatternPiece,
    /// Where the centre of the body is on its table.
    centre: f64,
}

fn main() {
    alone::run(the_cutting_lines_allocate_only_inside_the_union);
}

#[allow(clippy::too_many_lines)]
fn the_cutting_lines_allocate_only_inside_the_union() {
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
            let centre = centre_x(&mesh, &pos, &printed);
            pieces.push(Part {
                id: p.id.0,
                region,
                mesh,
                outline: printed,
                centre,
            });
        }
        garments.push(pieces);
    }
    let mut table = SeamTable::new();
    // Per piece: its outline, its centre, its notches, margins of 10 and 30 mm by turns,
    // and no margins at all.
    let mut pieces = Vec::new();
    for garment in &garments {
        let inputs: Vec<SeamInput<'_>> = garment
            .iter()
            .map(|part| SeamInput {
                id: part.id,
                region: part.region,
                mesh: &part.mesh,
                outline: &part.outline,
                base: &part.outline,
                centre: &[],
                fullness: &[],
            })
            .collect();
        seams(&inputs, &mut table);
        for (p, part) in garment.iter().enumerate() {
            let (outline, centre) = (&part.outline, &part.centre);
            let widths: Vec<f64> = (0..outline.edges.len())
                .map(|e| if e % 3 == 0 { 30.0 } else { 10.0 })
                .collect();
            let none = vec![0.0; widths.len()];
            pieces.push((outline, *centre, table.notches_of(p).to_vec(), widths, none));
        }
    }

    // Warm-up: the workspace and the outputs hold every piece once.
    let mut ws = AllowanceWorkspace::new();
    let mut lines: Vec<CutLine> = vec![CutLine::new(); pieces.len()];
    let mut marks: Vec<NotchMark> = Vec::new();
    let mut expected = Vec::new();
    for _ in 0..2 {
        expected.clear();
        for ((outline, centre, notches, widths, none), line) in pieces.iter().zip(&mut lines) {
            for widths in [none, widths] {
                let allowances = Allowances {
                    widths,
                    centre_x: *centre,
                    centre: &[],
                };
                assert_eq!(cut_line(outline, allowances, &mut ws, line), Ok(()));
                notch_marks(outline, widths, line, notches, &mut marks);
            }
            expected.push(line.clone());
        }
    }

    let mut most = 0;
    let mut bare = 0;
    for _ in 0..3 {
        for (k, (outline, centre, notches, widths, none)) in pieces.iter().enumerate() {
            let line = &mut lines[k];
            // No margins: the union runs only if a dart is open at the mouth.
            let before = blocks();
            let allowances = Allowances {
                widths: none,
                centre_x: *centre,
                centre: &[],
            };
            assert_eq!(cut_line(outline, allowances, &mut ws, line), Ok(()));
            let open = !line.darts.is_empty();
            notch_marks(outline, none, line, notches, &mut marks);
            let spent = blocks() - before;
            if !open {
                assert_eq!(spent, 0, "blocks allocated with no margins");
                bare += 1;
            }
            // With margins.
            let before = blocks();
            let allowances = Allowances {
                widths,
                centre_x: *centre,
                centre: &[],
            };
            assert_eq!(cut_line(outline, allowances, &mut ws, line), Ok(()));
            let after_line = blocks();
            notch_marks(outline, widths, line, notches, &mut marks);
            assert_eq!(blocks() - after_line, 0, "blocks allocated by the notches");
            let spent = after_line - before;
            let lips = outline
                .edges
                .iter()
                .filter(|e| e.kind == RimKind::Dart)
                .count();
            println!(
                "piece {k}: {} points, {lips} lips, {} in the cutting line: {spent} blocks",
                outline.points.len() - 1,
                line.points.len() - 1
            );
            most = most.max(spent);
            assert_eq!(*line, expected[k]);
        }
    }
    println!("at most {most} blocks a piece, all inside i_overlay; {bare} lines without a union");
    assert!(bare > 0, "no piece without a union");
    assert!(most <= UNION_BLOCKS, "{most} blocks allocated by a union");
}
