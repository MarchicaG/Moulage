//! The outlines of the reference garments on the table (M2-T16): skirt and bodice of
//! `tests/golden/` at the sizes 38, 44 and 54.
//!
//! Only what holds whatever the garments are (their lines are being worked on): every
//! outline is closed, counter-clockwise on the table, simple or touching itself only where
//! a dart is closed; every stretch is as long as it was before the simplification, to
//! 0.05 mm, and no point moved by more than 0.2 mm; the two sides of every seam, and the two
//! lips of every dart, measured on what is printed, differ by less than 0.1 mm; the pieces
//! do not overlap on the table. The numbers are printed, not pinned.
//!
//! Kept here for the reason `piece_golden.rs` is: this crate is the first that has the
//! documents, the engine and the pieces together.

// Exact comparisons: outlines that must be the same bytes, tops that must be in line.
#![allow(clippy::float_cmp)]

#[allow(dead_code)]
#[path = "../examples/make_golden.rs"]
mod make_golden;
#[path = "../../mou-pattern/tests/outline_common/mod.rs"]
mod outline_common;

use glam::{DVec2, DVec3};
use make_golden::{CHECK_SIZES, GOLDEN_SIZE, Garment, apply_size, golden_dir, replay};
use mou_core::{Document, Engine};
use mou_pattern::flatten::{FlatPiece, FlattenJob};
use mou_pattern::outline::{Contact, OutlineWorkspace, PatternPiece, outline};
use mou_pattern::piece::{PieceMesh, PieceWorkspace, RimKind, extract};
use mou_pattern::sheet::table;

/// The two sides of a seam, and the two lips of a dart, on the printed outline: mm.
const SIDES_MM: f64 = 0.1;
/// Between the pieces on the table, mm (D38).
const GAP_MM: f64 = 15.0;

fn document(garment: Garment) -> Document {
    let path = golden_dir().join(garment.dir()).join("project.json");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// A new engine with `garment` on the body of `size`, every curve exact and the cut made.
fn garment_at(garment: Garment, size: u32) -> Engine {
    let mut engine = Engine::new();
    replay(&mut engine, &document(garment));
    if size != GOLDEN_SIZE {
        apply_size(&mut engine, size, 50);
    }
    engine.process();
    while engine.curves_pending() > 0 {
        engine.process();
    }
    engine.process();
    engine
}

/// The pieces of the document in the order of their ids: name, mesh, positions.
fn pieces_of(engine: &Engine) -> Vec<(String, PieceMesh, Vec<DVec3>)> {
    let scene = engine.scene();
    let cut = scene.pieces.mesh().expect("the cut of the current lines");
    let body = &scene.body;
    let mut ws = PieceWorkspace::new();
    engine
        .document()
        .pieces
        .iter()
        .map(|piece| {
            let seed = body.surface_point(piece.seed).expect("a seed on the body");
            let region = cut.region_at(seed).expect("a region under the seed");
            let mut mesh = PieceMesh::new();
            assert_eq!(extract(cut, region, &mut ws, &mut mesh), Ok(()));
            let mut pos = Vec::new();
            mesh.positions(body.topology(), body.positions(), &mut pos);
            (piece.name.to_owned(), mesh, pos)
        })
        .collect()
}

/// Lays the outlines on the table and checks that they are in the order given, apart, and
/// inside the table, whose size is returned.
fn on_the_table(what: &str, outlines: &[PatternPiece]) -> DVec2 {
    let refs: Vec<&PatternPiece> = outlines.iter().collect();
    let mut at = Vec::new();
    let size_mm = table(&refs, GAP_MM, &mut at);
    assert_eq!(at.len(), refs.len());
    let boxes: Vec<[DVec2; 2]> = refs
        .iter()
        .zip(&at)
        .map(|(piece, at)| [*at + piece.bbox[0], *at + piece.bbox[1]])
        .collect();
    for (i, a) in boxes.iter().enumerate() {
        assert!(
            a[0].min_element() >= 0.0 && a[1].cmple(size_mm).all(),
            "{what}"
        );
        for b in &boxes[i + 1..] {
            let apart = (b[0] - a[1]).max(a[0] - b[1]).max_element();
            assert!(apart >= GAP_MM - 1e-9, "{what}: {apart} mm apart");
        }
    }
    // Few enough for one row: left to right, tops in line.
    assert!(
        at.windows(2).all(|w| w[0].x < w[1].x && w[0].y == w[1].y),
        "{what}"
    );
    size_mm
}

#[test]
fn the_reference_garments_have_true_outlines_that_do_not_overlap_on_the_table() {
    let mut job = FlattenJob::new();
    let mut ws = OutlineWorkspace::new();
    for garment in Garment::ALL {
        for size in CHECK_SIZES {
            let engine = garment_at(garment, size);
            let mut outlines: Vec<PatternPiece> = Vec::new();
            // Per side of an arc of the cut that is on a piece: arc, piece, length on the
            // flattening and on the outline.
            let mut sides: Vec<(u32, usize, f64, f64)> = Vec::new();
            for (index, (name, mesh, pos)) in pieces_of(&engine).into_iter().enumerate() {
                let what = format!("{garment:?} {size} {name}");
                assert_eq!(job.start(&mesh, &pos, None), Ok(()), "{what}");
                assert!(job.advance(u32::MAX), "{what}");
                let flat: FlatPiece = job.flat().clone();
                assert!(
                    !flat.issue.is_some_and(|issue| issue.blocks_print()),
                    "{what}"
                );

                let mut piece = PatternPiece::new();
                outline(&mesh, &flat, &mut ws, &mut piece);
                let clock = std::time::Instant::now();
                outline(&mesh, &flat, &mut ws, &mut piece);
                let took = clock.elapsed();
                let stats = outline_common::check(&what, &mesh, &flat, &piece);
                // A piece that can be printed has an outline that does not cross itself.
                assert_ne!(piece.contact, Contact::Crossing, "{what}");
                println!(
                    "{what}: {} rim points, {} in the outline ({} edges); farthest dropped \
                     point {:.3} mm; lengths off by {:+.4} mm at most; lips {:.4} mm apart in \
                     length before, {:.4} after; {:?}, {} welds; box {:.1} × {:.1} mm, label at \
                     ({:.1}, {:.1}) with {:.1} mm of room, grain {:.1} mm long; {:.0} µs",
                    stats.rim,
                    stats.points,
                    piece.edges.len(),
                    stats.moved_mm,
                    stats.length_mm,
                    stats.lips_before_mm,
                    stats.lips_after_mm,
                    piece.contact,
                    stats.welds,
                    piece.size().x,
                    piece.size().y,
                    piece.label_at.x,
                    piece.label_at.y,
                    piece.label_room_mm,
                    piece.grain[0].distance(piece.grain[1]),
                    1e6 * took.as_secs_f64(),
                );
                assert!(stats.lips_after_mm < SIDES_MM, "{what}");
                // The name fits: a piece of a garment has a finger of room around it.
                assert!(piece.label_room_mm > 10.0, "{what}");

                // The same bytes from a workspace and a piece that held nothing.
                let mut again = PatternPiece::new();
                outline(&mesh, &flat, &mut OutlineWorkspace::new(), &mut again);
                assert_eq!(again, piece, "{what}");

                for (i, edge) in piece.edges.iter().enumerate() {
                    if edge.kind != RimKind::Dart {
                        sides.push((
                            edge.arc,
                            index,
                            mesh.arc_length_2d(i, &flat.uv),
                            edge.len_mm,
                        ));
                    }
                }
                outlines.push(piece);
            }

            // Every line between two pieces: the same length on both, on what is printed.
            let mut seams = 0;
            for (i, a) in sides.iter().enumerate() {
                for b in sides[i + 1..].iter().filter(|b| b.0 == a.0 && b.1 != a.1) {
                    seams += 1;
                    println!(
                        "{garment:?} {size}: seam of {:.3} mm: sides {:.1e} mm apart on the \
                         flattening, {:.4} on the outlines",
                        a.3,
                        (a.2 - b.2).abs(),
                        (a.3 - b.3).abs()
                    );
                    assert!(
                        (a.3 - b.3).abs() < SIDES_MM,
                        "{garment:?} {size}: {}",
                        a.3 - b.3
                    );
                }
            }
            assert!(seams > 0, "{garment:?} {size}: no seam between the pieces");

            let size_mm = on_the_table(&format!("{garment:?} {size}"), &outlines);
            println!(
                "{garment:?} {size}: table {:.1} × {:.1} mm",
                size_mm.x, size_mm.y
            );
        }
    }
}
