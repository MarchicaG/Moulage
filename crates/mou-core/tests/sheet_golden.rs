//! The reference garments on the sheets (M2-T28): skirt (hem lengthened to 400 mm) and
//! bodice of `tests/golden/` at the sizes 38, 44 and 54, laid out on A4 tiles and on A0.
//!
//! Only invariants and a plausible number of sheets (the garments are being worked on):
//! no piece leaves the grid or touches another; every vertex of every cutting line is on
//! a printed sheet; no sheet is blank; the same bytes twice. The numbers are printed.
//!
//! The test that is ignored writes the pictures to look at, in `target/fogli/`.

#[allow(dead_code)]
#[path = "../examples/make_golden.rs"]
mod make_golden;

use std::fmt::Write as _;

use glam::DVec2;
use make_golden::{CHECK_SIZES, GOLDEN_SIZE, Garment, apply_size, golden_dir, replay};
use mou_core::{Command, Document, Edit, Engine, GestureId, Mode, UiUpdate};
use mou_pattern::allowance::CutLine;
use mou_pattern::outline::PatternPiece;
use mou_pattern::sheet::{PIECE_GAP_MM, Paper, PrintPiece, Sheet, SheetWorkspace, Turn, layout};

/// The drop of the skirt, mm: from the crotch to the knee.
const DROP_MM: f64 = 400.0;

fn document(garment: Garment) -> Document {
    let path = golden_dir().join(garment.dir()).join("project.json");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn settle(engine: &mut Engine) {
    assert!(
        engine.settle() < mou_core::SETTLE_MAX_UPDATES,
        "the pattern never settles"
    );
}

/// The garment on the body of `size`, in the pattern mode; the skirt with its hem lengthened.
fn garment_at(garment: Garment, size: u32) -> Engine {
    let mut engine = Engine::new();
    replay(&mut engine, &document(garment));
    if size != GOLDEN_SIZE {
        apply_size(&mut engine, size, 50);
    }
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    settle(&mut engine);
    if garment == Garment::Skirt {
        engine.mark_all_dirty();
        engine.process();
        let json = engine
            .write_update_json()
            .expect("a full update")
            .to_owned();
        let update: UiUpdate = serde_json::from_str(&json).expect("an update");
        let hem = update
            .pattern
            .expect("the pattern section")
            .pieces
            .iter()
            .flat_map(|p| p.edges.iter().filter(|e| e.hem).map(|e| e.curve))
            .next()
            .expect("a hem");
        let gesture = GestureId(7100);
        engine.submit(Command::Edit {
            edit: Edit::SetCurveDrop {
                curve: hem,
                mm: DROP_MM,
            },
            gesture: Some(gesture),
        });
        engine.submit(Command::EndGesture { gesture });
        settle(&mut engine);
    }
    engine
}

/// The cutting lines and the outlines of the pieces, by id.
fn parts(engine: &Engine) -> Vec<(String, PatternPiece, CutLine)> {
    let scene = &engine.scene().pattern;
    engine
        .document()
        .pieces
        .iter()
        .filter_map(|p| {
            let cut = scene.cut_line(p.id)?.clone();
            let hemmed = scene.hemmed(p.id)?.clone();
            (!cut.is_empty()).then(|| (p.name.to_owned(), hemmed, cut))
        })
        .collect()
}

fn lay(parts: &[(String, PatternPiece, CutLine)], paper: Paper, ws: &mut SheetWorkspace) -> Sheet {
    let pieces: Vec<PrintPiece<'_>> = parts
        .iter()
        .map(|(name, piece, cut)| PrintPiece {
            piece,
            cut_line: cut,
            notches: &[],
            name,
            mirrored_pair: false,
            centre: &[],
            gather: &[],
        })
        .collect();
    let mut sheet = Sheet::new();
    layout(&pieces, paper, ws, &mut sheet).expect("the garment fits the paper");
    sheet
}

fn check(what: &str, parts: &[(String, PatternPiece, CutLine)], paper: Paper, sheet: &Sheet) {
    let on_a_page = |p: DVec2| {
        sheet
            .pages
            .iter()
            .any(|g| p.cmpge(g.min - 1e-9).all() && p.cmple(g.max + 1e-9).all())
    };
    let boxes: Vec<[DVec2; 2]> = parts
        .iter()
        .zip(sheet.at.iter().zip(&sheet.turn))
        .map(|((_, _, cut), (&at, &turn))| {
            let b = turn.apply_box(cut.bbox);
            [b[0] + at, b[1] + at]
        })
        .collect();
    for (i, b) in boxes.iter().enumerate() {
        assert!(
            b[0].min_element() >= 0.0 && b[1].cmple(sheet.size_mm).all(),
            "{what}: {i}"
        );
        for c in &boxes[..i] {
            let apart = b[0].x >= c[1].x + PIECE_GAP_MM - 1e-9
                || c[0].x >= b[1].x + PIECE_GAP_MM - 1e-9
                || b[0].y >= c[1].y
                || c[0].y >= b[1].y;
            assert!(apart, "{what}: pieces overlap");
        }
        for p in &parts[i].2.points {
            assert!(
                on_a_page(sheet.turn[i].apply(*p) + sheet.at[i]),
                "{what}: a point is on no sheet"
            );
        }
        if paper == Paper::A0 {
            assert!(
                sheet
                    .pages
                    .iter()
                    .any(|g| b[0].cmpge(g.min).all() && b[1].cmple(g.max).all()),
                "{what}: a piece across two sheets"
            );
        }
    }
    for g in &sheet.pages {
        assert!(
            boxes
                .iter()
                .any(|b| b[0].cmple(g.max).all() && b[1].cmpge(g.min).all()),
            "{what}: a blank sheet"
        );
    }
}

#[test]
fn the_reference_garments_fit_on_a_few_sheets() {
    let mut ws = SheetWorkspace::new();
    for garment in Garment::ALL {
        for size in CHECK_SIZES {
            let engine = garment_at(garment, size);
            let parts = parts(&engine);
            assert!(parts.len() >= 2, "{garment:?} {size}: the pieces");
            let a4 = lay(&parts, Paper::A4Tiled, &mut ws);
            let a0 = lay(&parts, Paper::A0, &mut ws);
            let what = format!("{garment:?} {size}");
            check(&format!("{what} A4"), &parts, Paper::A4Tiled, &a4);
            check(&format!("{what} A0"), &parts, Paper::A0, &a0);
            println!(
                "sheets {what}: {} pieces, A4 {} (grid {} x {}), A0 {}",
                parts.len(),
                a4.pages.len(),
                a4.rows,
                a4.cols,
                a0.pages.len()
            );
            assert_eq!(
                a4,
                lay(&parts, Paper::A4Tiled, &mut SheetWorkspace::new()),
                "{what}"
            );
            let (min_a4, max_a4) = match garment {
                Garment::Skirt => (6, 24),
                Garment::Bodice => (3, 14),
            };
            assert!(
                (min_a4..=max_a4).contains(&a4.pages.len()),
                "{what}: {}",
                a4.pages.len()
            );
            assert!(
                (1..=3).contains(&a0.pages.len()),
                "{what}: {}",
                a0.pages.len()
            );
            // The pieces of the skirt are turned on A0 to fit one sheet (M3-T06: 440 x 680
            // mm twice do not stand side by side on 821 mm, but lie one over the other).
            if garment == Garment::Skirt {
                assert_eq!(a0.pages.len(), 1, "{what}: the skirt on one A0");
            }
            assert!(
                a4.turn.iter().all(|&t| t == Turn::None),
                "{what}: A4 never turns"
            );
        }
    }
}

/// Draws a layout in SVG: the sheets (outlined), the grid labels and the pieces.
#[allow(clippy::many_single_char_names)]
fn svg(parts: &[(String, PatternPiece, CutLine)], sheet: &Sheet) -> String {
    let (w, h) = (sheet.size_mm.x + 20.0, sheet.size_mm.y + 20.0);
    let mut s = String::new();
    let _ = write!(
        s,
        "<svg xmlns='http://www.w3.org/2000/svg' viewBox='-10 -10 {w} {h}' width='{}' \
         height='{}'><rect x='-10' y='-10' width='{w}' height='{h}' fill='white'/>",
        w.min(1000.0),
        (h * w.min(1000.0) / w).round()
    );
    let size = sheet.paper.printable_mm();
    for g in &sheet.pages {
        let _ = write!(
            s,
            "<rect x='{}' y='{}' width='{}' height='{}' fill='#eef' fill-opacity='0.5' \
             stroke='#66a' stroke-width='0.6'/><text x='{}' y='{}' font-size='14' fill='#339'>\
             {}-{}</text>",
            g.min.x,
            g.min.y,
            size.x,
            size.y,
            g.min.x + 6.0,
            g.min.y + 20.0,
            g.row + 1,
            g.col + 1
        );
    }
    for (i, (name, piece, cut)) in parts.iter().enumerate() {
        let (at, turn) = (sheet.at[i], sheet.turn[i]);
        for (points, stroke, width) in [(&cut.points, "#c33", 0.8), (&piece.points, "#333", 0.5)] {
            let mut d = String::new();
            for (k, p) in points.iter().enumerate() {
                let p = turn.apply(*p) + at;
                let _ = write!(
                    d,
                    "{}{:.2} {:.2} ",
                    if k == 0 { "M" } else { "L" },
                    p.x,
                    p.y
                );
            }
            let _ = write!(
                s,
                "<path d='{d}' fill='none' stroke='{stroke}' stroke-width='{width}'/>"
            );
        }
        let c = turn.apply(piece.label_at) + at;
        let _ = write!(
            s,
            "<text x='{}' y='{}' font-size='16'>{name}</text>",
            c.x, c.y
        );
    }
    s.push_str("</svg>");
    s
}

/// ```text
/// cargo test -p mou-core --release --test sheet_golden pictures -- --ignored
/// ```
#[test]
#[ignore = "writes pictures to look at"]
fn pictures_of_the_sheets() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/fogli");
    std::fs::create_dir_all(&dir).expect("a directory for the pictures");
    let mut ws = SheetWorkspace::new();
    for (garment, size) in [(Garment::Bodice, 44), (Garment::Skirt, 44)] {
        let engine = garment_at(garment, size);
        let parts = parts(&engine);
        for (paper, tag) in [(Paper::A4Tiled, "a4"), (Paper::A0, "a0")] {
            let sheet = lay(&parts, paper, &mut ws);
            let name = format!("{}-{size}-{tag}.svg", garment.dir());
            std::fs::write(dir.join(name), svg(&parts, &sheet)).expect("a picture");
        }
    }
}
