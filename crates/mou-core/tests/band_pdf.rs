//! The waistbands on the PDF of the pattern (M8-T16), read from the file: the rectangle to cut
//! and its notches measured, the line of the fold, the letter on the band and on the garment,
//! the words whole on their sheet and off every line and every other word; on the cover the
//! finished size, what to buy, the steps in their place, and why a band is not there.
//!
//! That a garment without bands keeps its bytes is in `pdf_bytes.rs`.
//!
//! With `MOU_BAND_OUT=<dir>` the PDFs to look at are written there.

#[path = "common/lang.rs"]
mod lang;
#[path = "common/pdf_read.rs"]
mod pdf_read;

use glam::DVec2;
use mou_core::{
    Closure, ClosureFrom, ClosureKind, Command, CurveId, Edit, Engine, FabricView, GestureId, Mode,
    Paper,
};
use pdf_read::{Path, Pdf, Written};

const SIZES: [u32; 3] = [38, 44, 54];
const NESTED: [u32; 3] = [42, 44, 46];
const PAPERS: [Paper; 2] = [Paper::A4, Paper::A0];
const GARMENTS: [&str; 2] = ["pantaloni", "gonna-guidata"];
/// The waist: the first line drawn in both.
const WAIST: CurveId = CurveId(0);
const HEM: CurveId = CurveId(1);
/// The most a length read from the file is off, mm: it is written to a thousandth of a point.
const READ_MM: f64 = 0.01;

fn load(name: &str, size: u32) -> Engine {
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
    settle(&mut engine);
    engine
}

fn settle(engine: &mut Engine) {
    assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES);
}

fn edit(engine: &mut Engine, edit: Edit) {
    engine.submit(Command::Edit {
        edit,
        gesture: None,
    });
    settle(engine);
}

fn band(engine: &mut Engine, curve: CurveId, mm: f64) {
    edit(
        engine,
        Edit::SetBand {
            curve,
            mm: Some(mm),
        },
    );
}

/// A zip at the centre back, from the waist down.
fn zip(engine: &mut Engine) {
    edit(
        engine,
        Edit::SetClosure {
            curve: CurveId::CENTRE_BACK,
            closure: Some(Closure {
                from: ClosureFrom::Start,
                mm: Some(200.0),
                kind: ClosureKind::Zip,
            }),
        },
    );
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
    if let Some(dir) = std::env::var_os("MOU_BAND_OUT") {
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir).expect("a directory");
        std::fs::write(dir.join(format!("{name}-{}.pdf", tag(paper))), &pdf).expect("written");
    }
    pdf_read::read(&pdf)
}

fn tag(paper: Paper) -> &'static str {
    match paper {
        Paper::A4 => "a4",
        Paper::A0 => "a0",
    }
}

fn covers(pdf: &Pdf) -> usize {
    let sheet = |t: &String| t.contains(" \u{B7} foglio ");
    let first = pdf.pages.iter().position(|p| p.texts.iter().any(sheet));
    first.expect("a sheet")
}

fn cover(pdf: &Pdf) -> String {
    let pages = pdf.pages.iter().take(covers(pdf));
    pages
        .flat_map(|p| p.texts.clone())
        .collect::<Vec<_>>()
        .join(" ")
}

fn has(said: &str, what: &str) {
    assert!(said.contains(what), "no \"{what}\" in: {said}");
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

/// The printable area of a page, and the part of it a quadrilateral is seen in.
fn sheet_area(pdf: &Pdf, paper: Paper) -> [DVec2; 2] {
    let border = match paper {
        Paper::A4 => mou_pattern::sheet::Paper::A4Tiled,
        Paper::A0 => mou_pattern::sheet::Paper::A0,
    }
    .border_mm();
    [DVec2::splat(border), pdf.paper_mm - DVec2::splat(border)]
}

fn segments(paths: &[Path]) -> impl Iterator<Item = (&Path, DVec2, DVec2)> {
    paths
        .iter()
        .filter(|p| !p.rect && !p.curved)
        .flat_map(|p| p.pts.windows(2).map(move |w| (p, w[0], w[1])))
}

fn is_fold(p: &Path) -> bool {
    p.dash_mm.len() == 2 && (p.dash_mm[0] - 5.0).abs() < 0.01 && (p.width_mm - 0.25).abs() < 0.01
}

/// "B3" and "B3 · foglio 5 di 14": what a sheet says of itself, wherever the pieces are.
fn is_sheet_label(text: &str) -> bool {
    let row = text.trim_start_matches(|c: char| c.is_ascii_uppercase());
    let column = !row.is_empty() && row.chars().all(|c| c.is_ascii_digit());
    text.contains(" \u{B7} foglio ") || (row.len() < text.len() && column)
}

/// The words of the bands: every one whole inside the printable area of the sheets it touches,
/// off every line and every other word there. How many of each text there are.
fn check_words(pdf: &Pdf, paper: Paper, letter: &str, what: &str) -> Vec<(String, usize)> {
    let [lo, hi] = sheet_area(pdf, paper);
    let area = [lo, DVec2::new(hi.x, lo.y), hi, DVec2::new(lo.x, hi.y)];
    let mut seen: Vec<(String, usize)> = Vec::new();
    for (n, page) in pdf.pages.iter().enumerate().skip(covers(pdf)) {
        // The box of the band on this page: round its fold.
        let Some((_, a, b)) = segments(&page.paths).find(|(p, ..)| is_fold(p)) else {
            continue;
        };
        let across = (b - a).normalize().perp();
        let wide = segments(&page.paths)
            .filter(|(p, c, d)| p.is_cut() && (*d - *c).perp_dot(b - a).abs() < 1e-3)
            .filter(|(_, c, d)| c.distance(*d) > a.distance(b))
            .map(|(_, c, _)| (c - a).dot(across).abs())
            .fold(0.0, f64::max);
        let reach = (b - a).normalize() * 10.0;
        let own = [
            a - reach - across * wide,
            b + reach - across * wide,
            b + reach + across * wide,
            a - reach + across * wide,
        ];
        let on_band = |w: &&Written| {
            let quad = w.corners();
            meet(&quad, &own) && meet(&quad, &area) && !is_sheet_label(&w.text)
        };
        for w in page.written.iter().filter(on_band) {
            let quad = w.corners();
            assert!(
                quad.iter().all(|c| c.cmpge(lo).all() && c.cmple(hi).all()),
                "{what}, page {n}: {w:?} cut by the edge of the sheet"
            );
            for other in page.written.iter().filter(|o| *o != w) {
                assert!(
                    !meet(&quad, &other.corners()),
                    "{what}, page {n}: {w:?} on {other:?}"
                );
            }
            // The number of a size is written on the line of the size, on a white ground.
            let number = w.bold && w.text != letter && w.text.parse::<u32>().is_ok();
            for (path, c, d) in segments(&page.paths) {
                assert!(
                    number || !meet(&quad, &[c, d]),
                    "{what}, page {n}: {w:?} on a line of {} mm",
                    path.width_mm
                );
            }
            match seen.iter_mut().find(|(text, _)| *text == w.text) {
                Some((_, count)) => *count += 1,
                None => seen.push((w.text.clone(), 1)),
            }
        }
    }
    seen
}

fn count(seen: &[(String, usize)], text: &str) -> usize {
    seen.iter().find(|(t, _)| t == text).map_or(0, |(_, n)| *n)
}

/// Whether a straight line of `len` mm is among those `of` picks.
fn long_line(pdf: &Pdf, len: f64, of: impl Fn(&Path) -> bool) -> bool {
    pdf.pages[covers(pdf)..].iter().any(|page| {
        segments(&page.paths).any(|(p, a, b)| of(p) && (a.distance(b) - len).abs() < READ_MM)
    })
}

/// The number of the step that starts with `what`.
fn step(said: &str, what: &str) -> u32 {
    let at = said
        .find(&format!(". {what}"))
        .unwrap_or_else(|| panic!("no step \"{what}\" in: {said}"));
    let digits = said[..at].rsplit(' ').next().expect("a number");
    digits
        .parse()
        .unwrap_or_else(|_| panic!("{digits}: {what}"))
}

/// The cover says the band goes across exactly when the fabric is counted so: then part of the
/// fabric is cut open, and all of it is folded without.
fn fabric_said(said: &str, engine: &Engine, what: &str) {
    let view = engine.scene().pattern.view();
    let Some(FabricView::Need {
        length_mm,
        folded_mm,
        ..
    }) = view.fabric
    else {
        panic!("{what}: {:?}", view.fabric);
    };
    let metres = (length_mm / 100.0).ceil() / 10.0;
    has(said, &format!("Ti serve {metres} m").replace('.', ","));
    let across = said.contains("Il cinturino taglialo dopo gli altri pezzi, di traverso");
    assert_eq!(across, folded_mm < length_mm, "{what}: {said}");
}

/// The wheel skirt: along the fabric its band takes a length of its own, across it only its
/// height, so it goes across and the garment takes at most 20 cm more than without.
#[test]
fn the_band_of_the_wheel_goes_across() {
    let long = |engine: &Engine| match engine.scene().pattern.view().fabric {
        Some(FabricView::Need { length_mm, .. }) => length_mm,
        other => panic!("{other:?}"),
    };
    let mut engine = load("gonna-ruota", 44);
    let bare = long(&engine);
    band(&mut engine, WAIST, 40.0);
    assert!(long(&engine) < bare + 200.0, "{bare} {}", long(&engine));
    for sizes in [&[][..], &NESTED] {
        let said = cover(&print(
            &mut engine,
            Paper::A4,
            sizes,
            "gonna-ruota-cinturino",
        ));
        println!("{said}");
        has(&said, "di traverso, nella tela aperta.");
    }
}

/// Trousers and a skirt, three sizes, both papers, with and without a zip: what is measured on
/// the paper is what the table says.
#[test]
fn a_band_measured_on_the_paper() {
    for name in GARMENTS {
        for size in SIZES {
            for zipped in [true, false] {
                let mut engine = load(name, size);
                band(&mut engine, WAIST, 40.0);
                if zipped {
                    zip(&mut engine);
                }
                for paper in PAPERS {
                    let z = if zipped { "-cerniera" } else { "" };
                    let what = format!("{name}{z}-cinturino-{size}");
                    let pdf = print(&mut engine, paper, &[], &what);
                    let view = engine.scene().pattern.view();
                    let (of, extra) = (view.bands[0], &view.extras[0]);
                    let len = of.ring_mm + 30.0;
                    // The rectangle, its seam line, its fold.
                    assert!(long_line(&pdf, len + 20.0, Path::is_cut), "{what}: cut");
                    assert!(long_line(&pdf, len, Path::is_seam), "{what}: seam");
                    assert!(long_line(&pdf, len, is_fold), "{what}: fold");
                    let ends = pdf.pages[covers(&pdf)..].iter().any(|page| {
                        segments(&page.paths)
                            .any(|(p, a, b)| p.is_cut() && (a.distance(b) - 100.0).abs() < READ_MM)
                    });
                    assert!(ends, "{what}: twice 40 mm and the margins");

                    let letter = mou_pattern::seams::letters(of.label).as_str().to_owned();
                    let seen = check_words(&pdf, paper, &letter, &what);
                    let least = if paper == Paper::A4 { 2 } else { 1 };
                    assert!(count(&seen, "piega") >= least, "{what}: {seen:?}");
                    assert!(count(&seen, &letter) >= least, "{what}: {seen:?}");
                    for once in [
                        "Cinturino",
                        "Tagliare 1 + 1 in tela adesiva",
                        "drittofilo: per il lungo o di traverso",
                        "centro davanti",
                        "fine del capo",
                        "sormonta 3 cm",
                    ] {
                        assert!(count(&seen, once) >= 1, "{what}: no {once} in {seen:?}");
                    }
                    let sides = seen.iter().filter(|(t, _)| t.starts_with("cucitura "));
                    assert!(sides.count() == 1, "{what}: the two sides, {seen:?}");
                    if paper == Paper::A0 {
                        notches(&pdf, &engine, &what);
                        // On the band and on every edge of the garment.
                        let written = pdf.pages[covers(&pdf)..].iter().flat_map(|p| &p.written);
                        let all = written.filter(|w| w.bold && w.text == letter).count();
                        let on_band = count(&seen, &letter);
                        assert_eq!(all, on_band + view.band_edges.len(), "{what}");
                    }

                    let said = cover(&pdf);
                    has(&said, "Cinturino: tagliare 1 + 1 in tela adesiva");
                    has(&said, "Nella tela va bene per il lungo o di traverso");
                    fabric_said(&said, &engine, &what);
                    assert_eq!(
                        said.to_lowercase()
                            .matches("tagliare 1 + 1 in tela adesiva")
                            .count(),
                        1
                    );
                    let cm = |mm: f64| (mm.round() / 10.0).to_string().replace('.', ",");
                    has(
                        &said,
                        &format!(
                            "Cinturino {letter}: finito \u{E8} alto 4 cm e lungo {} cm, cio\u{E8} \
                             {} cm di bordo pi\u{F9} 3 cm di sormonta",
                            cm(len),
                            cm(of.ring_mm)
                        ),
                    );
                    assert!((extra.len_mm - len).abs() < 1e-9);
                    let joined = step(&said, &format!("Cuci {letter} con {letter}"));
                    let ready = step(&said, "Prepara il cinturino");
                    assert_eq!(joined, ready + 1, "{said}");
                    assert_eq!(step(&said, "Fai l'orlo"), joined + 4, "{said}");
                    if zipped {
                        assert_eq!(step(&said, "Metti la cerniera") + 1, ready, "{said}");
                    }
                    assert!(!said.contains("... e "), "{what}: a seam left out");
                }
            }
        }
    }
}

/// The notches of the band on the paper are as far from its end as on the table.
fn notches(pdf: &Pdf, engine: &Engine, what: &str) {
    let view = engine.scene().pattern.view();
    let page = &pdf.pages[covers(pdf)..]
        .iter()
        .find(|p| p.paths.iter().any(is_fold))
        .expect("the sheet of the band");
    let (_, a, b) = segments(&page.paths)
        .find(|(p, ..)| is_fold(p))
        .expect("a fold");
    let (len, along) = (a.distance(b), (b - a).normalize());
    let mut at: Vec<f64> = segments(&page.paths)
        .filter(|(p, c, d)| {
            let far = (*c - a).perp_dot(along).abs();
            (p.width_mm - 0.5).abs() < 1e-3
                && (40.0..=50.5).contains(&far)
                && (*d - *c).dot(along).abs() < 1e-3
                && (0.0..=len).contains(&(*c - a).dot(along))
        })
        .map(|(_, c, _)| (c - a).dot(along))
        .collect();
    at.sort_by(f64::total_cmp);
    let asked = view.band_notches.iter().filter(|n| !n.corner);
    let asked: Vec<f64> = asked.map(|n| n.along_mm).collect();
    assert_eq!(at.len(), asked.len(), "{what}: {at:?} {asked:?}");
    for (a, b) in at.iter().zip(&asked) {
        assert!((a - b).abs() < READ_MM, "{what}: {at:?} {asked:?}");
    }
}

/// Every height keeps its words clear.
#[test]
fn low_and_high_bands() {
    for mm in [20.0, 25.0, 30.0, 60.0, 80.0] {
        let mut engine = load("pantaloni", 44);
        band(&mut engine, WAIST, mm);
        for paper in PAPERS {
            for sizes in [&[][..], &NESTED] {
                let what = format!("pantaloni-alto-{mm}-{}", sizes.len());
                let pdf = print(&mut engine, paper, sizes, &what);
                let label = engine.scene().pattern.view().bands[0].label;
                let letter = mou_pattern::seams::letters(label).as_str().to_owned();
                let seen = check_words(&pdf, paper, &letter, &what);
                for once in ["piega", &letter, "Cinturino"] {
                    assert!(count(&seen, once) >= 1, "{what}: no {once} in {seen:?}");
                }
            }
        }
    }
}

/// Nested: each size ends at a line of its own with its number, its notches have its number,
/// and the long sides are drawn once.
#[test]
fn nested_sizes() {
    for name in GARMENTS {
        for zipped in [true, false] {
            let mut engine = load(name, 44);
            band(&mut engine, WAIST, 40.0);
            if zipped {
                zip(&mut engine);
            }
            let mut lens = Vec::new();
            for size in NESTED {
                engine.submit(Command::ApplySize {
                    size,
                    gesture: GestureId(1),
                });
                settle(&mut engine);
                lens.push(engine.scene().pattern.view().extras[0].len_mm);
            }
            for paper in PAPERS {
                let z = if zipped { "-cerniera" } else { "" };
                let what = format!("{name}{z}-cinturino-42-44-46");
                let pdf = print(&mut engine, paper, &NESTED, &what);
                let label = engine.scene().pattern.view().bands[0].label;
                let letter = mou_pattern::seams::letters(label).as_str().to_owned();
                let seen = check_words(&pdf, paper, &letter, &what);
                for size in NESTED {
                    assert!(count(&seen, &size.to_string()) >= 1, "{what}: {seen:?}");
                    for meets in ["centro davanti", "fine del capo"] {
                        let text = format!("{size} {meets}");
                        assert!(count(&seen, &text) >= 1, "{what}: no {text}, {seen:?}");
                    }
                }
                let said = cover(&pdf);
                has(
                    &said,
                    "I lati lunghi del cinturino sono uguali per tutte le taglie",
                );
                has(&said, "cm per la 46, ");
                if paper == Paper::A4 {
                    continue;
                }
                // The largest whole, of the others the line they end at, in their dashes.
                let page = pdf.pages[covers(&pdf)..]
                    .iter()
                    .find(|p| p.paths.iter().any(is_fold))
                    .expect("the sheet of the band");
                let (_, a, b) = segments(&page.paths)
                    .find(|(p, ..)| is_fold(p))
                    .expect("a fold");
                let along = (b - a).normalize();
                for (k, len) in lens.iter().rev().enumerate() {
                    let dash = k.checked_sub(1).map(|k| mou_io::pdf::SIZE_DASHES_MM[k]);
                    let mine = segments(&page.paths).filter(|(p, c, d)| {
                        let dashed = dash.map_or(p.dash_mm.is_empty(), |dash| {
                            p.dash_mm.len() == dash.len()
                                && p.dash_mm
                                    .iter()
                                    .zip(dash)
                                    .all(|(a, b)| (a - b).abs() < 0.01)
                        });
                        dashed
                            && (p.width_mm - 0.35).abs() < 1e-3
                            && (c.distance(*d) - 100.0).abs() < READ_MM
                            && ((*c - a).dot(along) - len - 10.0).abs() < READ_MM
                    });
                    assert_eq!(mine.count(), 1, "{what}: size {k} at {len}");
                }
                let long = segments(&page.paths).filter(|(p, c, d)| {
                    (p.width_mm - 0.35).abs() < 1e-3
                        && (*d - *c).perp_dot(along).abs() < 1e-3
                        && lens
                            .iter()
                            .any(|l| (c.distance(*d) - l - 20.0).abs() < READ_MM)
                });
                assert_eq!(long.count(), 2, "{what}: the long sides once");
            }
        }
    }
}

/// A band that cannot be is said, and nothing else changes.
#[test]
fn a_refused_band_is_on_the_cover() {
    for (name, curve, why) in [
        ("pantaloni", HEM, "Il bordo non gira intorno al corpo"),
        ("abito", CurveId(4), "una cucitura tra due pezzi"),
    ] {
        let mut engine = load(name, 44);
        let bare = print(&mut engine, Paper::A4, &[], &format!("{name}-senza"));
        band(&mut engine, curve, 40.0);
        let pdf = print(&mut engine, Paper::A4, &[], &format!("{name}-rifiutato"));
        let said = cover(&pdf);
        has(&said, "Attenzione: manca il cinturino che hai chiesto.");
        has(&said, why);
        assert!(!said.contains("Prepara il cinturino"), "{said}");
        let texts = |pdf: &Pdf| -> Vec<String> {
            let sheets = pdf.pages[covers(pdf)..].iter();
            sheets.flat_map(|p| p.texts.clone()).collect()
        };
        assert_eq!(texts(&bare), texts(&pdf), "{name}: the sheets");
    }
}

/// A border too curved has the advice; a natural waist has not.
#[test]
fn the_advice_of_a_curved_border() {
    let mut engine = load("gonna-guidata", 44);
    band(&mut engine, WAIST, 40.0);
    let advice = "Consiglio: questo bordo \u{E8} molto curvo";
    let pdf = print(&mut engine, Paper::A4, &[], "gonna-guidata");
    assert!(!cover(&pdf).contains(advice));
    // The neckline of a dress, a ring without an opening.
    let mut engine = load("abito-monospalla", 44);
    band(&mut engine, CurveId(6), 40.0);
    let shown = engine.scene().pattern.view().bands[0];
    assert!(shown.better_shaped && shown.overlap_mm == 0.0);
    let pdf = print(&mut engine, Paper::A4, &[], "monospalla-scollo");
    let said = cover(&pdf);
    has(&said, advice);
    has(&said, "chiuso ad anello.");
    has(
        &said,
        "Chiudi il cinturino ad anello: cuci tra loro i due lati corti",
    );
    assert!(!said.contains("sormonta"), "{said}");
}

/// A band too long for a sheet is in parts: each says which goes on after it.
#[test]
fn a_band_in_parts() {
    let mut engine = load("gonna-ruota", 54);
    band(&mut engine, HEM, 80.0);
    let extras = &engine.scene().pattern.view().extras;
    let (parts, label) = (extras.len(), extras[0].label);
    let letter = mou_pattern::seams::letters(label).as_str().to_owned();
    assert!(parts > 1);
    for paper in PAPERS {
        let what = "gonna-ruota-orlo-54";
        let pdf = print(&mut engine, paper, &[], what);
        check_words(&pdf, paper, &letter, what);
        let texts: Vec<&String> = pdf.pages[covers(&pdf)..]
            .iter()
            .flat_map(|p| &p.texts)
            .collect();
        for k in 1..=parts {
            let name = format!("Cinturino {k} di {parts}");
            assert!(texts.iter().any(|t| **t == name), "{name}: {texts:?}");
            let joined = format!("unisci al pezzo {k}");
            assert!(texts.iter().any(|t| **t == joined), "{joined}: {texts:?}");
        }
        has(
            &cover(&pdf),
            "Unisci i pezzi del cinturino per i lati corti",
        );
    }
}
