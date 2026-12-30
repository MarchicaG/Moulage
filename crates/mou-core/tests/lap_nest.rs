//! The nine sizes of a buttoned garment printed one on the other (M8,
//! `docs/plans/M8-bottoni.md`, T4), alone and with the facing of the neckline glued.

#[path = "common/lang.rs"]
mod lang;
#[path = "common/pdf_read.rs"]
mod pdf_read;

use mou_core::{Command, CurveId, Edit, Engine, GestureId, Mode, Paper};

const NECK: CurveId = CurveId(0);
const SIZES: [u32; 9] = [38, 40, 42, 44, 46, 48, 50, 52, 54];

fn settle(engine: &mut Engine) {
    assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES);
}

#[test]
fn the_nine_sizes_nest_with_their_laps() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/golden/corpetto-piega/project.json");
    let json = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let mut engine = Engine::new();
    lang::italian(&mut engine);
    engine.submit(Command::LoadDocument { json });
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    settle(&mut engine);
    engine.submit(Command::SetButtons {
        curve: CurveId::CENTRE_FRONT,
        mm: Some(12),
        gesture: GestureId(1),
    });
    settle(&mut engine);
    for faced in [false, true] {
        let mm = faced.then_some(60.0);
        let edit = Edit::SetFacing { curve: NECK, mm };
        engine.submit(Command::Edit {
            edit,
            gesture: None,
        });
        engine.submit(Command::CheckSizes {});
        settle(&mut engine);
        for paper in [Paper::A4, Paper::A0] {
            engine.submit(Command::ExportPdf {
                paper,
                title: None,
                sizes: Box::new(SIZES.to_vec()),
            });
            engine.process();
            let pdf = engine.take_export();
            let why = engine.write_update_json().unwrap_or_default();
            assert!(pdf.starts_with(b"%PDF-"), "no PDF, faced {faced}: {why}");
            let pages = pdf_read::read(&pdf).pages;
            let words: Vec<String> = pages.iter().flat_map(|p| p.texts.clone()).collect();
            let said = words.join(" ");
            assert!(said.contains("Paramontura davanti"), "{said}");
            assert_eq!(said.contains("Paramontura scollo"), faced, "{said}");
        }
    }
}

/// The nine sizes of a dress lie on the buttoned centre, as they would on a fold: the edges of
/// their laps are one line, on the bodice and on the skirt.
#[test]
fn the_nine_sizes_lie_on_the_buttoned_centre() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/golden/abito/project.json");
    let json = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let mut engine = Engine::new();
    lang::italian(&mut engine);
    engine.submit(Command::LoadDocument { json });
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    settle(&mut engine);
    engine.submit(Command::SetButtons {
        curve: CurveId::CENTRE_FRONT,
        mm: Some(12),
        gesture: GestureId(1),
    });
    engine.submit(Command::CheckSizes {});
    settle(&mut engine);
    engine.submit(Command::ExportPdf {
        paper: Paper::A0,
        title: None,
        sizes: Box::new(SIZES.to_vec()),
    });
    engine.process();
    let pdf = engine.take_export();
    let why = engine.write_update_json().unwrap_or_default();
    assert!(pdf.starts_with(b"%PDF-"), "no PDF: {why}");
    // The long straight stretches of the cutting lines, upright on the paper or across it: where
    // they are, and from where to where.
    let mut long: Vec<(usize, bool, f64, [f64; 2])> = Vec::new();
    for (page, p) in pdf_read::read(&pdf).pages.iter().enumerate() {
        let cuts = p
            .paths
            .iter()
            .filter(|p| (p.width_mm - pdf_read::CUT_MM).abs() < 1e-3);
        for w in cuts.flat_map(|p| p.pts.windows(2)) {
            let d = w[1] - w[0];
            if d.length() > 150.0 && d.x.abs().min(d.y.abs()) < 0.05 {
                let upright = d.y.abs() > d.x.abs();
                let (at, a, b) = if upright {
                    (w[0].x, w[0].y, w[1].y)
                } else {
                    (w[0].y, w[0].x, w[1].x)
                };
                long.push((page, upright, at, [a.min(b), a.max(b)]));
            }
        }
    }
    let together = |a: &(usize, bool, f64, [f64; 2]), b: &(usize, bool, f64, [f64; 2])| {
        a.0 == b.0 && a.1 == b.1 && (a.2 - b.2).abs() < 0.1 && a.3[0] < b.3[1] && b.3[0] < a.3[1]
    };
    let mut lines: Vec<(usize, bool, f64, usize)> = Vec::new();
    for a in &long {
        let of = long.iter().filter(|b| together(a, b)).count();
        if !lines
            .iter()
            .any(|l| l.0 == a.0 && l.1 == a.1 && (l.2 - a.2).abs() < 0.1)
        {
            lines.push((a.0, a.1, a.2, of));
        }
    }
    println!("{lines:?}");
    // The border of the bodice, of the skirt and of their facings, and the inner edges of these.
    let whole = lines.iter().filter(|l| l.3 == SIZES.len()).count();
    assert_eq!(whole, 6, "{lines:?}");
}
