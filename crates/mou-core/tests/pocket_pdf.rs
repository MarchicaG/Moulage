//! The pockets on the PDF of the pattern (M8, `docs/plans/M8-tasche.md`, T5), read from the file:
//! the bags with their names and how many to cut; the same letter on the bag and on the pieces it
//! is sewn to; the words of the opening and of the bag off every line and every other word; the
//! steps round the side seam.
//!
//! That a garment without pockets keeps its bytes is in `pdf_bytes.rs`.
//!
//! With `MOU_POCKET_OUT=<dir>` the PDFs to look at are written there.

#[path = "common/lang.rs"]
mod lang;
#[path = "common/pdf_read.rs"]
mod pdf_read;

use glam::DVec2;
use mou_core::{
    Closure, ClosureFrom, ClosureKind, Command, CurveId, Edit, Engine, GestureId, Mode, Paper,
};
use mou_pattern::outline::PatternPiece;
use mou_pattern::seams::letters;
use pdf_read::{Page, Pdf, Written};

const SIZES: [u32; 9] = [38, 40, 42, 44, 46, 48, 50, 52, 54];
const PAPERS: [(Paper, &str); 2] = [(Paper::A4, "a4"), (Paper::A0, "a0")];

/// The garments, each with its side seam.
const GARMENTS: [(&str, u32); 5] = [
    ("gonna-piega", 4),
    ("gonna-guidata", 2),
    ("pantaloni", 2),
    ("abito", 14),
    // Every piece is cut once, and so each side has its own seam.
    ("abito-monospalla", 14),
];

fn settle(engine: &mut Engine) {
    assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES);
}

/// A golden garment at the 44 with a pocket in its side seam, after a zip on the left of it if
/// `zip`.
fn pocketed(name: &str, side: u32, zip: bool) -> Engine {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/golden")
        .join(name)
        .join("project.json");
    let json = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let mut engine = Engine::new();
    lang::italian(&mut engine);
    engine.submit(Command::LoadDocument { json });
    engine.submit(Command::ApplySize {
        size: 44,
        gesture: GestureId(1),
    });
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    settle(&mut engine);
    let curve = CurveId(side);
    if zip {
        let closure = Some(Closure {
            from: ClosureFrom::Start,
            mm: Some(200.0),
            kind: ClosureKind::Zip,
        });
        engine.submit(Command::Edit {
            edit: Edit::SetClosure { curve, closure },
            gesture: None,
        });
        settle(&mut engine);
    }
    engine.submit(Command::SetPocket {
        curve,
        on: true,
        gesture: GestureId(2),
    });
    settle(&mut engine);
    let (set, _) = engine.scene().pattern.pockets();
    assert_eq!(set.pockets.len(), 1, "{name}: no pocket");
    assert_eq!(set.pockets[0].problem, None, "{name}");
    engine
}

fn print(engine: &mut Engine, paper: Paper, sizes: &[u32], name: &str) -> Pdf {
    engine.submit(Command::ExportPdf {
        paper,
        title: None,
        sizes: Box::new(sizes.to_vec()),
    });
    engine.process();
    let pdf = engine.take_export();
    let why = engine.write_update_json().unwrap_or_default();
    assert!(pdf.starts_with(b"%PDF-"), "no PDF of {name}: {why}");
    if let Some(dir) = std::env::var_os("MOU_POCKET_OUT") {
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir).expect("a directory");
        std::fs::write(dir.join(format!("{name}.pdf")), &pdf).expect("written");
    }
    pdf_read::read(&pdf)
}

/// The cover, and the sheets.
fn parts(pdf: &Pdf) -> (String, &[Page]) {
    let sheet = |t: &String| t.contains(" \u{B7} foglio ");
    let first = pdf.pages.iter().position(|p| p.texts.iter().any(sheet));
    let (cover, sheets) = pdf.pages.split_at(first.expect("a sheet"));
    let said: Vec<String> = cover.iter().flat_map(|p| p.texts.clone()).collect();
    (said.join(" "), sheets)
}

/// Whether two convex quadrilaterals have a point in common.
fn meet(a: &[DVec2], b: &[DVec2]) -> bool {
    let parted = |p: &[DVec2], q: &[DVec2]| {
        (0..p.len()).any(|i| {
            let axis = (p[(i + 1) % p.len()] - p[i]).perp();
            let span = |v: &[DVec2]| {
                v.iter().fold((f64::MAX, f64::MIN), |(lo, hi), x| {
                    (lo.min(x.dot(axis)), hi.max(x.dot(axis)))
                })
            };
            let ((a0, a1), (b0, b1)) = (span(p), span(q));
            a1 < b0 || b1 < a0
        })
    };
    !parted(a, b) && !parted(b, a)
}

/// The words of the pockets are off every line and every other word. How many say the opening, and
/// how many how the bag is sewn.
fn check_words(pdf: &Pdf, nested: bool, what: &str) -> [usize; 2] {
    let (_, sheets) = parts(pdf);
    // What prints of an A4, and of an A0 more or less.
    let end = pdf.paper_mm - DVec2::splat(8.0);
    let mut said = [0; 2];
    for page in sheets {
        for w in &page.written {
            let of = ["apertura tasca", "cuci a 1 cm dal bordo", "fin qui"];
            let Some(k) = of.iter().position(|s| w.text.starts_with(s)) else {
                continue;
            };
            // Whole on this sheet: the overlap of the next may show their end again.
            // All in the overlap with the one before, it is whole on that too.
            let again = DVec2::splat(8.0 + 10.0);
            let before = [DVec2::X, DVec2::Y]
                .iter()
                .any(|axis| w.corners().iter().all(|p| p.dot(*axis) < again.dot(*axis)));
            let on = |p: &DVec2| p.cmpge(DVec2::ZERO).all() && p.cmple(end).all();
            let whole = !before && w.corners().iter().all(on);
            if let Some(count) = said.get_mut(k).filter(|_| whole) {
                *count += 1;
            }
            let quad = w.corners();
            for other in page.written.iter().filter(|o| *o != w) {
                let clear = !meet(&quad, &other.corners());
                assert!(clear, "{what}: {w:?} on {other:?}");
            }
            for path in page.paths.iter().filter(|p| !p.rect && !nested) {
                let clear = !path.pts.windows(2).any(|s| meet(&quad, s));
                assert!(clear, "{what}: {w:?} on a line of {} mm", path.width_mm);
            }
        }
    }
    said
}

/// `words` one after the other in `said`.
fn in_order(said: &str, words: &[&str], what: &str) {
    let mut from = 0;
    for word in words {
        let at = said[from..].find(word);
        from += at.unwrap_or_else(|| panic!("{what}: no \"{word}\" after {from} in: {said}"));
    }
}

/// How many times `letter` is written on the sheets.
fn letters_said(sheets: &[Page], letter: &str) -> usize {
    let all = sheets.iter().flat_map(|p| &p.written);
    all.filter(|w: &&Written| w.text == letter).count()
}

/// Every notch on the sewn edge of a bag, as the point of its seam line it is at. The bag is found
/// by the length of its seam line, `piece` being its outline.
fn bag_notches(page: &Page, piece: &PatternPiece, margin_mm: f64) -> Vec<[f64; 2]> {
    let long: f64 = piece.points.windows(2).map(|w| w[0].distance(w[1])).sum();
    let bags = page.paths.iter().filter(|p| {
        p.is_seam() && p.pts.len() == piece.points.len() && (p.length() - long).abs() < 0.05
    });
    let mut out = Vec::new();
    for bag in bags {
        let edge = &piece.edges[0].line;
        let line = &bag.pts[edge.start as usize..edge.end as usize];
        // How far along the sewn edge the point is, if it is on it.
        let along = |at: DVec2| {
            let mut before = 0.0;
            line.windows(2).find_map(|w| {
                let (span, len) = (w[1] - w[0], w[0].distance(w[1]));
                let t = (at - w[0]).dot(span) / len;
                let off = (at - w[0]).perp_dot(span).abs() / len;
                let found = (off < 0.05 && (-0.01..=len + 0.01).contains(&t)).then_some(before + t);
                before += len;
                found
            })
        };
        let marks = page.paths.iter().filter(|p| !p.dashed && p.pts.len() == 2);
        let mut at: Vec<f64> = marks
            .filter_map(|m| {
                let into = (m.pts[1] - m.pts[0]).normalize_or_zero();
                along(m.pts[0] + into * margin_mm)
            })
            .collect();
        at.sort_by(f64::total_cmp);
        assert_eq!(at.len(), 2, "{at:?}");
        out.push([at[0], at[1]]);
    }
    out
}

#[test]
fn the_notches_of_a_bag_are_at_the_circles_of_the_garment() {
    for (name, side) in GARMENTS {
        let mut engine = pocketed(name, side, false);
        let (set, cuts) = engine.scene().pattern.pockets();
        let (bag, bags) = (cuts.parts()[0].piece.clone(), cuts.parts().len());
        let pocket = set.pockets[0];
        let margin = set.edges[0].margin_mm;
        let mut ends = set.marks.iter().filter(|m| m.piece == set.marks[0].piece);
        let ends = [ends.next(), ends.next()].map(|m| m.expect("an end of the opening").at);
        let chord = ends[0].distance(ends[1]);
        let pdf = print(&mut engine, Paper::A0, &[], &format!("{name}-44-a0"));
        let (_, sheets) = parts(&pdf);
        let found: Vec<[f64; 2]> = sheets
            .iter()
            .flat_map(|page| bag_notches(page, &bag, margin))
            .collect();
        assert_eq!(found.len(), bags, "{name}");
        // As far from the ends of the bag as the circles from those of the stretch: 20 mm.
        let past = pocket.open[0] - pocket.span[0];
        assert!((past - 20.0).abs() < 1e-9, "{name}");
        for [from, to] in found {
            assert!((from - 20.0).abs() < 0.1, "{name}: {from}");
            assert!((to - 170.0).abs() < 0.1, "{name}: {to}");
        }
        // And the circles on the paper are as far apart.
        let circles: Vec<DVec2> = (sheets.iter().flat_map(|p| &p.paths))
            .filter(|p| p.curved && !p.dashed)
            .map(|p| p.pts[0].midpoint(p.pts[2]))
            .collect();
        let apart = |a: &DVec2| circles.iter().any(|b| (a.distance(*b) - chord).abs() < 0.1);
        assert!(circles.iter().any(apart), "{name}: {chord} in {circles:?}");
    }
}

#[test]
fn a_pocket_is_whole_on_the_paper_and_told_step_by_step() {
    for (name, side) in GARMENTS {
        for (paper, on) in PAPERS {
            let what = format!("{name}-44-{on}");
            let mut engine = pocketed(name, side, false);
            let (set, cuts) = engine.scene().pattern.pockets();
            let (label, bags) = (cuts.label(set, 0), cuts.parts().len());
            let letter = letters(label).to_string();
            let pdf = print(&mut engine, paper, &[], &what);
            let (cover, sheets) = parts(&pdf);
            let two = name != "abito-monospalla";
            assert_eq!(bags, if two { 2 } else { 1 }, "{what}");
            let bag = if two {
                "Sacco tasca sinistra: tagliare 2"
            } else {
                "Sacco tasca: tagliare 2"
            };
            let first = format!("Prepara la tasca {letter} prima di chiudere il fianco");
            let words = [
                bag,
                "Puoi tagliare i sacchi in fodera",
                &first,
                "tacche del sacco all'altezza dei due cerchietti doppi",
                "cuci a 1 cm dal bordo tagliato",
                "sottopunto",
                "Tieni i due sacchi",
                "cerchietto doppio",
                "Chiudi la tasca",
                "due taglietti",
                "Sacchi della tasca con ",
            ];
            in_order(&cover, &words, &what);
            assert_eq!(check_words(&pdf, false, &what), [2, bags], "{what}");
            if paper == Paper::A0 {
                // On both pieces of the seam and on every bag.
                assert_eq!(letters_said(sheets, &letter), 2 + bags, "{what}");
            }
        }
    }
}

#[test]
fn with_a_zip_on_the_left_the_pocket_is_on_the_right() {
    for (name, side) in &GARMENTS[..4] {
        for (paper, on) in PAPERS {
            let what = format!("{name}-cerniera-44-{on}");
            let mut engine = pocketed(name, *side, true);
            let pdf = print(&mut engine, paper, &[], &what);
            let (cover, sheets) = parts(&pdf);
            let words = [
                "Sacco tasca destra: tagliare 2",
                "solo a destra: a sinistra c'\u{E8} la cerniera",
                "Si fa solo sul lato destro",
                "a destra tutto tranne la tasca",
                "A destra tieni i due sacchi",
            ];
            in_order(&cover, &words, &what);
            assert!(!cover.contains("Sacco tasca sinistra"), "{what}");
            assert_eq!(check_words(&pdf, false, &what), [2, 1], "{what}");
            // Not even down the trousers, where it ends at the hips, does the zip end at a circle.
            assert!(!cover.contains("fino al secondo cerchietto"), "{what}");
            let words = "fin qui la cerniera, a sinistra";
            let mut said = sheets.iter().flat_map(|p| &p.texts);
            assert!(said.all(|t| *t != words), "{what}");
        }
    }
}

/// The side of the trousers is two lines, one seam each: the bags are closed after both.
#[test]
fn the_bags_are_closed_when_the_whole_side_is_sewn() {
    for zip in [false, true] {
        let what = format!("pantaloni {zip}");
        let mut engine = pocketed("pantaloni", 2, zip);
        let name = if zip {
            "pantaloni-cerniera-44-a0"
        } else {
            "pantaloni-44-a0"
        };
        let pdf = print(&mut engine, Paper::A0, &[], name);
        let (cover, _) = parts(&pdf);
        let words = [
            "Prepara la tasca",
            "Cuci B con B",
            "fermati al primo cerchietto doppio",
            "Cuci C con C",
            "Comincia dal secondo cerchietto doppio",
            "Chiudi la tasca",
            "Gira il sacco",
            "Cuci D con D",
        ];
        in_order(&cover, &words, &what);
        assert_eq!(cover.matches("Chiudi la tasca").count(), 1, "{what}");
    }
}

#[test]
fn the_nine_sizes_together() {
    for (name, side) in &GARMENTS[..4] {
        for (paper, on) in PAPERS {
            let what = format!("{name}-38-54-{on}");
            let mut engine = pocketed(name, *side, false);
            let pdf = print(&mut engine, paper, &SIZES, &what);
            let (cover, _) = parts(&pdf);
            let words = [
                "Sacco tasca sinistra: ",
                "cerchietto doppio della tua taglia",
            ];
            in_order(&cover, &words, &what);
            assert_eq!(check_words(&pdf, true, &what)[1], 2, "{what}");
        }
    }
}
