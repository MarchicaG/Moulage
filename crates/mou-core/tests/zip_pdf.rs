//! The zips the user chose on the PDF of the pattern (M8-T11), read from the file: the cover
//! says what to buy, which seam and which side, and the order of sewing how; on the pieces the
//! words are beside the open stretch, inside the sheet, off every line and every other word.
//!
//! That a garment without zips keeps its bytes is in `pdf_bytes.rs`.
//!
//! With `MOU_ZIP_OUT=<dir>` the PDFs to look at are written there.

#[path = "common/lang.rs"]
mod lang;
#[path = "common/pdf_read.rs"]
mod pdf_read;

use glam::DVec2;
use mou_core::{
    Closure, ClosureFrom, ClosureKind, ClosureNote, Command, CurveId, Edit, Engine, GestureId,
    Mode, Paper, Slit,
};
use mou_pattern::seams::SeamKind;
use pdf_read::{Pdf, Written};

const FRONT: CurveId = CurveId::CENTRE_FRONT;
const SIZES: [u32; 3] = [38, 44, 54];
const PAPERS: [Paper; 2] = [Paper::A4, Paper::A0];

/// A zip on a line, from an end, of a length.
type Asked = (CurveId, ClosureFrom, Option<f64>);

fn load(name: &str, size: u32, zips: &[Asked]) -> Engine {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/golden")
        .join(name)
        .join("project.json");
    let json = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let mut engine = Engine::new();
    lang::italian(&mut engine);
    engine.submit(Command::LoadDocument { json });
    engine.submit(Command::ApplySize {
        size,
        gesture: GestureId(1),
    });
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    for &(curve, from, mm) in zips {
        engine.submit(Command::Edit {
            edit: Edit::SetClosure {
                curve,
                closure: Some(Closure {
                    from,
                    mm,
                    kind: ClosureKind::Zip,
                }),
            },
            gesture: None,
        });
    }
    assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES);
    engine
}

fn print(engine: &mut Engine, paper: Paper, sizes: &[u32]) -> Vec<u8> {
    engine.submit(Command::ExportPdf {
        paper,
        title: None,
        sizes: Box::new(sizes.to_vec()),
    });
    engine.process();
    let pdf = engine.take_export();
    let why = engine.write_update_json().unwrap_or_default();
    assert!(pdf.starts_with(b"%PDF-"), "no PDF: {why}");
    pdf
}

/// The cover, both pages of it if there are two, in one run of text.
fn cover(pdf: &Pdf) -> String {
    let pages = pdf.pages.iter().take(covers(pdf));
    pages
        .flat_map(|p| p.texts.clone())
        .collect::<Vec<_>>()
        .join(" ")
}

/// How many pages the cover has: a sheet says "foglio 1 di 5".
fn covers(pdf: &Pdf) -> usize {
    let sheet = |t: &String| t.contains(" \u{B7} foglio ");
    let first = pdf.pages.iter().position(|p| p.texts.iter().any(sheet));
    first.expect("a sheet")
}

fn has(said: &str, what: &str) {
    assert!(said.contains(what), "no \"{what}\" in: {said}");
}

fn is_zip(w: &Written) -> bool {
    w.text.starts_with("cerniera") || w.text.starts_with("spacco")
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

/// The words of the zips on the sheets: each whole inside the printable area of some sheet, and
/// where it is whole, off every line and every other word. How many different ones there are.
fn check_words(pdf: &Pdf, paper: Paper, what: &str) -> usize {
    let border = match paper {
        Paper::A4 => mou_pattern::sheet::Paper::A4Tiled,
        Paper::A0 => mou_pattern::sheet::Paper::A0,
    }
    .border_mm();
    let mut count = 0;
    for (n, page) in pdf.pages.iter().enumerate().skip(covers(pdf)) {
        for w in page.written.iter().filter(|w| is_zip(w)) {
            let quad = w.corners();
            let (lo, hi) = (DVec2::splat(border), pdf.paper_mm - DVec2::splat(border));
            let area = [lo, DVec2::new(hi.x, lo.y), hi, DVec2::new(lo.x, hi.y)];
            if !meet(&quad, &area) {
                // Cut away whole: it is on the next sheet.
                continue;
            }
            assert!(
                quad.iter().all(|c| c.cmpge(lo).all() && c.cmple(hi).all()),
                "{what}, sheet {n}: {w:?} out of the sheet"
            );
            count += 1;
            for other in page.written.iter().filter(|o| *o != w) {
                assert!(
                    !meet(&quad, &other.corners()),
                    "{what}, sheet {n}: {w:?} on {other:?}"
                );
            }
            for path in &page.paths {
                assert!(
                    path.rect || !path.pts.windows(2).any(|s| meet(&quad, s)),
                    "{what}, sheet {n}: {w:?} on a line of {} mm",
                    path.width_mm
                );
            }
        }
    }
    count
}

fn keep(name: &str, bytes: &[u8]) {
    if let Some(dir) = std::env::var_os("MOU_ZIP_OUT") {
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir).expect("a directory");
        std::fs::write(dir.join(name), bytes).expect("written");
    }
}

fn tag(paper: Paper) -> &'static str {
    match paper {
        Paper::A4 => "a4",
        Paper::A0 => "a0",
    }
}

/// The side of the one-shoulder dress, from the armhole over the waist into the skirt: two
/// lines, one zip, on the four pieces.
fn dress_side(mm: f64) -> Vec<Asked> {
    vec![
        (CurveId(2), ClosureFrom::Start, None),
        (CurveId(14), ClosureFrom::Start, Some(mm)),
    ]
}

/// 22 cm down the side of the one-shoulder dress: the four sides that open say so.
#[test]
fn the_side_of_the_dress() {
    for size in SIZES {
        for paper in PAPERS {
            let mut engine = load("abito-monospalla", size, &dress_side(150.0));
            let bytes = print(&mut engine, paper, &[]);
            keep(
                &format!("abito-monospalla-{size}-{}.pdf", tag(paper)),
                &bytes,
            );
            let pdf = pdf_read::read(&bytes);
            let what = format!("dress {size} {}", tag(paper));
            // On three seams, two pieces each.
            assert!(check_words(&pdf, paper, &what) >= 6, "{what}");
            let said = cover(&pdf);
            let zip = &engine.scene().pattern.view().closures[0];
            has(
                &said,
                &format!("Ti serve una cerniera di {} cm;", zip.label_cm),
            );
            has(
                &said,
                "Va nelle cuciture F (Dietro con Davanti), G (Dietro con Davanti) e R (Gonna \
                 dietro con Gonna davanti), dall'alto fino al cerchietto.",
            );
            has(
                &said,
                "3. Non cucire F e G: restano tutte aperte per la cerniera.",
            );
            has(
                &said,
                "5. Cuci R con R dal basso fino al cerchietto; sopra resta aperto per la \
                 cerniera. 6. Cuci S con S. 7. Cuci L con L e M con M. Le cuciture che arrivano",
            );
            // The waist crosses the zip: all of it comes before.
            let (before, after) = said.split_once(". Metti la cerniera di").expect("the zip");
            assert!(
                before.contains("Q con Q. ") && !after.contains("Cuci L"),
                "{said}"
            );
            assert!(!said.contains("solo sul lato"), "{said}");
            assert_eq!(said.matches("Metti la cerniera").count(), 1, "one zip");
        }
    }
}

/// The trousers: a side they have twice opens on the left alone, and at the smallest the
/// seam is shorter than the zip.
#[test]
fn the_left_side_of_the_trousers() {
    for size in SIZES {
        for paper in PAPERS {
            let side = [(CurveId(2), ClosureFrom::Start, Some(220.0))];
            let mut engine = load("pantaloni", size, &side);
            let bytes = print(&mut engine, paper, &[]);
            keep(
                &format!("pantaloni-fianco-{size}-{}.pdf", tag(paper)),
                &bytes,
            );
            let pdf = pdf_read::read(&bytes);
            let what = format!("trousers {size} {}", tag(paper));
            assert!(check_words(&pdf, paper, &what) >= 2, "{what}");
            let c = engine.scene().pattern.view().closures[0];
            let on_piece = format!("cerniera, {} cm, solo a sinistra", c.label_cm);
            assert!(
                pdf.pages[covers(&pdf)..]
                    .iter()
                    .any(|p| p.texts.contains(&on_piece)),
                "{what}: no {on_piece}"
            );
            let said = cover(&pdf);
            has(
                &said,
                "Va solo sul lato sinistro di chi indossa il capo, nella cucitura B (Dietro con \
                 Davanti), dall'alto fino al cerchietto. A destra la stessa cucitura si chiude \
                 tutta.",
            );
            has(
                &said,
                "2. Cuci B con B: a destra per intero, a sinistra dal basso fino al cerchietto; \
                 sopra resta aperto per la cerniera. 3. Metti la cerniera",
            );
            assert_eq!(
                said.contains("la cucitura \u{E8} pi\u{F9} corta della cerniera scelta (22 cm)"),
                c.note == Some(ClosureNote::Short),
                "{said}"
            );
        }
    }
}

/// The centre front, from the top; then a zip from the bottom, one between two seams and one
/// that opens the whole seam.
#[test]
fn from_the_top_from_the_bottom_and_all_along() {
    for paper in PAPERS {
        let mut engine = load("pantaloni", 44, &[(FRONT, ClosureFrom::Start, Some(180.0))]);
        let bytes = print(&mut engine, paper, &[]);
        keep(&format!("pantaloni-davanti-44-{}.pdf", tag(paper)), &bytes);
        let pdf = pdf_read::read(&bytes);
        assert!(check_words(&pdf, paper, "front") >= 1);
        let said = cover(&pdf);
        has(
            &said,
            "Va al centro davanti, nella cucitura A, dall'alto fino al cerchietto.",
        );
        has(
            &said,
            "cuci A con A dal basso fino al cerchietto; sopra resta aperto",
        );
        // The opening the core finds by itself (D116) is not said.
        assert!(!said.contains("infilare il capo"), "{said}");

        // The side of the leg: from the hem up.
        let below = engine.scene().pattern.seams().seams[2].curve;
        let mut engine = load(
            "pantaloni",
            44,
            &[(CurveId(below), ClosureFrom::End, Some(200.0))],
        );
        let pdf = pdf_read::read(&print(&mut engine, paper, &[]));
        assert!(check_words(&pdf, paper, "leg") >= 2);
        let said = cover(&pdf);
        has(&said, "dal basso fino al cerchietto. A destra");
        has(
            &said,
            "a sinistra dall'alto fino al cerchietto; sotto resta aperto",
        );
        has(&said, "cucila lungo i due lati e di traverso in cima");
    }
}

fn view_hem(engine: &Engine) -> bool {
    engine.scene().pattern.has_hem()
}

/// Every seam of every garment, from both ends: whatever the zip, the words are clear and the
/// two steps are there once each.
#[test]
fn any_seam_of_any_garment() {
    let mut all = 0;
    let mut silent = Vec::new();
    for name in [
        "abito",
        "abito-lungo",
        "abito-monospalla",
        "corpetto",
        "corpetto-manica",
        "gonna",
        "gonna-guidata",
        "gonna-ruota",
        "pantaloni",
        "tuta",
    ] {
        let engine = load(name, 44, &[]);
        let mut curves: Vec<u32> = engine
            .scene()
            .pattern
            .seams()
            .seams
            .iter()
            .filter(|s| s.kind == SeamKind::Join)
            .map(|s| s.curve)
            .collect();
        curves.sort_unstable();
        curves.dedup();
        for curve in curves {
            for (from, mm) in [(ClosureFrom::Start, Some(120.0)), (ClosureFrom::End, None)] {
                let mut engine = load(name, 44, &[(CurveId(curve), from, mm)]);
                let view = engine.scene().pattern.view();
                if view.closures.iter().all(|c| c.problem.is_some()) {
                    continue;
                }
                for paper in PAPERS {
                    let what = format!("{name} {curve} {from:?} {mm:?} {}", tag(paper));
                    let pdf = pdf_read::read(&print(&mut engine, paper, &[]));
                    let said = cover(&pdf);
                    assert_eq!(
                        said.matches("Metti la cerniera").count(),
                        1,
                        "{what}: {said}"
                    );
                    has(&said, "Ti serve una cerniera di ");
                    // Nothing of the cover is left out: not a step, not a seam.
                    assert!(!said.contains("... e "), "{what}: {said}");
                    if view_hem(&engine) {
                        has(&said, "Fai l'orlo.");
                    }
                    all += 1;
                    if check_words(&pdf, paper, &what) == 0 {
                        silent.push(what);
                    }
                }
            }
        }
    }
    assert!(all > 60 && silent.is_empty(), "{all}: {silent:?}");
}

/// Nested: a circle for each size on each piece, the words once, the length for each size
/// where it differs, and the sizes the seam is too short at.
#[test]
fn nested_sizes() {
    let sizes = [42, 44, 46];
    for paper in PAPERS {
        let mut engine = load("abito-monospalla", 44, &dress_side(150.0));
        let bytes = print(&mut engine, paper, &sizes);
        keep(
            &format!("abito-monospalla-42-44-46-{}.pdf", tag(paper)),
            &bytes,
        );
        let pdf = pdf_read::read(&bytes);
        assert!(check_words(&pdf, paper, "nested dress") >= 4);
        has(&cover(&pdf), " cm per la 46, ");
        has(&cover(&pdf), "fino al cerchietto della tua taglia;");

        // Over the waist at 38 and 46, above it at 54: the skirt has its words too.
        let back = [(CurveId::CENTRE_BACK, ClosureFrom::Start, Some(360.0))];
        let mut engine = load("abito", 46, &back);
        let bytes = print(&mut engine, paper, &[38, 46, 54]);
        keep(&format!("abito-dietro-38-46-54-{}.pdf", tag(paper)), &bytes);
        let pdf = pdf_read::read(&bytes);
        assert!(check_words(&pdf, paper, "nested back") >= 2);

        let side = [(CurveId(2), ClosureFrom::Start, Some(170.0))];
        let mut engine = load("pantaloni", 44, &side);
        let bytes = print(&mut engine, paper, &sizes);
        keep(
            &format!("pantaloni-fianco-42-44-46-{}.pdf", tag(paper)),
            &bytes,
        );
        let pdf = pdf_read::read(&bytes);
        assert!(check_words(&pdf, paper, "nested trousers") >= 2);
        has(
            &cover(&pdf),
            "Ti serve una cerniera di 17 cm, per tutte le taglie;",
        );
        if paper == Paper::A0 {
            let circles = pdf.pages[covers(&pdf)..].iter().flat_map(|p| &p.paths);
            assert_eq!(circles.filter(|p| p.curved).count(), 6, "3 sizes, 2 pieces");
            for size in sizes {
                // Those along the cutting line are larger.
                let written = pdf.pages[covers(&pdf)..].iter().flat_map(|p| &p.written);
                let inside = written.filter(|w| w.size_pt < 7.0 && w.text == size.to_string());
                assert_eq!(inside.count(), 2, "{size} in its circles");
            }
        }
        let side = [(CurveId(2), ClosureFrom::Start, Some(220.0))];
        let mut engine = load("pantaloni", 44, &side);
        let said = cover(&pdf_read::read(&print(&mut engine, paper, &sizes)));
        has(
            &said,
            "la cucitura \u{E8} pi\u{F9} corta della cerniera scelta (22 cm)",
        );
    }
}

// ---------------------------------------------------------------------------------------------
// The slit at the hem (M8, "Tappa spacco")

const BACK: CurveId = CurveId::CENTRE_BACK;

fn slit(engine: &mut Engine, curve: CurveId, mm: f64) {
    let from = ClosureFrom::End;
    let slit = Some(Slit { from, mm });
    engine.submit(Command::Edit {
        edit: Edit::SetSlit { curve, slit },
        gesture: None,
    });
    assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES);
}

/// 20 cm at the back of the two skirts and on the side of the dress, the nine sizes.
#[test]
fn a_slit_at_the_hem() {
    for (name, curve, place, seam) in [
        ("gonna-guidata", BACK, "Al centro dietro", "B"),
        ("gonna-piega", BACK, "Al centro dietro", "C"),
        ("abito", CurveId(14), "Solo sul lato sinistro", ""),
    ] {
        for size in (38..=54).step_by(2) {
            for paper in PAPERS {
                let mut engine = load(name, size, &[]);
                let plain = print(&mut engine, paper, &[]);
                slit(&mut engine, curve, 200.0);
                let bytes = print(&mut engine, paper, &[]);
                let what = format!("{name} {size} {}", tag(paper));
                if size == 44 {
                    keep(&format!("spacco-{name}-{}.pdf", tag(paper)), &bytes);
                }
                let pdf = pdf_read::read(&bytes);
                let words = check_words(&pdf, paper, &what);
                // On both pieces of a side; the two halves of a centre are one piece.
                assert!(
                    words >= if curve == BACK { 1 } else { 2 },
                    "{what}: {words}"
                );
                let said = cover(&pdf);
                has(&said, place);
                has(
                    &said,
                    "Dall'orlo in su la cucitura resta aperta per 20 cm, fino al cerchietto.",
                );
                has(
                    &said,
                    "Lungo lo spacco il margine di cucitura \u{E8} di 35 mm",
                );
                has(
                    &said,
                    "dal cerchietto dello spacco: sotto, fino all'orlo, resta aperta.",
                );
                has(&said, &format!("Rifinisci lo spacco in {seam}"));
                let (finish, hem) = (said.find("Rifinisci lo spacco"), said.find("Fai l'orlo."));
                assert!(finish < hem, "{what}: before the hem");
                engine.submit(Command::SetSlit {
                    curve,
                    on: false,
                    gesture: GestureId(7),
                });
                engine.settle();
                assert!(print(&mut engine, paper, &[]) == plain, "{what}: as before");
            }
        }
    }
}

/// Nested, with a zip on the same seam and without: a circle for every size, one cover.
#[test]
fn a_slit_in_a_nested_print() {
    for zips in [&[][..], &[(BACK, ClosureFrom::Start, Some(180.0))]] {
        for paper in PAPERS {
            let mut engine = load("gonna-piega", 44, zips);
            slit(&mut engine, BACK, 200.0);
            let bytes = print(&mut engine, paper, &[46, 44, 42]);
            let name = if zips.is_empty() { "solo" } else { "cerniera" };
            keep(&format!("spacco-taglie-{name}-{}.pdf", tag(paper)), &bytes);
            let pdf = pdf_read::read(&bytes);
            let words = check_words(&pdf, paper, "nested");
            assert!(words > usize::from(!zips.is_empty()), "{words}");
            let said = cover(&pdf);
            has(&said, "resta aperta per 20 cm, fino al cerchietto.");
            has(&said, "dal cerchietto dello spacco della tua taglia");
        }
    }
}

/// The strokes of the notches drawn inside the pieces, 0.3 mm wide: those with nothing to cut.
fn inner_marks(pdf: &Pdf) -> usize {
    let paths = pdf.pages[covers(pdf)..].iter().flat_map(|p| &p.paths);
    let stroke = |p: &&pdf_read::Path| {
        !p.dashed && p.gray == 0.0 && p.pts.len() == 2 && (p.width_mm - 0.3).abs() < 1e-3
    };
    paths.filter(stroke).count()
}

/// A slit turns no notch into a mark inside a piece, at one size and at three together.
#[test]
fn a_slit_leaves_no_stray_marks() {
    for (name, curve) in [
        ("gonna-guidata", BACK),
        ("gonna-piega", BACK),
        ("abito", CurveId(14)),
    ] {
        for sizes in [&[][..], &[54, 44, 38]] {
            let mut engine = load(name, 44, &[]);
            let before = pdf_read::read(&print(&mut engine, Paper::A0, sizes));
            slit(&mut engine, curve, 200.0);
            let bytes = print(&mut engine, Paper::A0, sizes);
            let pdf = pdf_read::read(&bytes);
            assert_eq!(inner_marks(&pdf), inner_marks(&before), "{name} {sizes:?}");
            let other = "A destra la stessa cucitura si chiude tutta: l\u{EC} il margine resta";
            assert_eq!(cover(&pdf).contains(other), name == "abito");
            // The side that is sewn all the way has its notches, and they say whose they are.
            let notches = "Le tacche lungo lo spacco servono solo l\u{EC}.";
            assert_eq!(cover(&pdf).contains(notches), name == "abito", "{sizes:?}");
            let sheets = pdf.pages[covers(&pdf)..].iter().flat_map(|p| &p.texts);
            let on = sheets.filter(|t| t.ends_with("solo a sinistra; tacche solo a destra"));
            assert_eq!(on.count(), if name == "abito" { 2 } else { 0 }, "{sizes:?}");
        }
    }
}

/// A band and a slit on one border: the cover says which is missing and why, and is as without
/// the band otherwise.
#[test]
fn a_band_on_a_border_with_a_slit_is_refused_on_the_cover() {
    for sizes in [&[][..], &[54, 44, 38]] {
        let mut engine = load("gonna-guidata", 44, &[]);
        slit(&mut engine, BACK, 200.0);
        let before = pdf_read::read(&print(&mut engine, Paper::A4, sizes));
        engine.submit(Command::Edit {
            edit: Edit::SetBand {
                curve: CurveId(1),
                mm: Some(40.0),
            },
            gesture: None,
        });
        engine.settle();
        let bytes = print(&mut engine, Paper::A4, sizes);
        if sizes.is_empty() {
            keep("spacco-e-cinturino.pdf", &bytes);
        }
        let pdf = pdf_read::read(&bytes);
        let said = cover(&pdf);
        has(
            &said,
            "manca il cinturino che hai chiesto. Da quel bordo parte uno spacco",
        );
        has(&said, "Rifinisci lo spacco");
        assert!(!said.contains("Prepara il cinturino"), "{said}");
        let texts = |pdf: &Pdf| -> Vec<String> {
            let sheets = pdf.pages[covers(pdf)..].iter();
            sheets.flat_map(|p| p.texts.clone()).collect()
        };
        assert_eq!(texts(&before), texts(&pdf), "{sizes:?}: the sheets");
    }
}
