//! The centre front and the centre back of a garment drawn without the mirror are written on the
//! printed pattern, as they are with it: along the edge where half a garment ends at the middle,
//! beside a stroke across the seam line where a piece goes over it. In both languages, on A4 and
//! A0, for one size and for three nested.

#[path = "common/pdf_read.rs"]
mod pdf_read;

use glam::DVec2;
use mou_core::{Command, Engine, GestureId, Lang, Mode, Paper};
use pdf_read::{Page, read};

const SIZES: [u32; 3] = [38, 44, 54];

fn open(garment: &str, size: u32) -> Engine {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/golden");
    let path = root.join(garment).join("project.json");
    let json = std::fs::read_to_string(path).expect("a document");
    let mut engine = Engine::new();
    engine.submit(Command::LoadDocument { json });
    engine.submit(Command::ApplySize {
        size,
        gesture: GestureId(1),
    });
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES, "{garment}");
    engine
}

/// The sheets of the PDF, without the pages of instructions.
fn sheets(engine: &mut Engine, lang: Lang, paper: Paper, sizes: &[u32]) -> Vec<Page> {
    engine.submit(Command::SetLanguage { lang });
    engine.submit(Command::ExportPdf {
        paper,
        title: None,
        sizes: Box::new(sizes.to_vec()),
    });
    for _ in 0..mou_core::SETTLE_MAX_UPDATES {
        engine.process();
        let json = engine.write_update_json().unwrap_or_default();
        assert!(!json.contains("commandRejected"), "{json}");
        if json.contains("exportReady") {
            let mut pages = read(&engine.take_export()).pages;
            let first = pages.iter().position(|p| {
                let said = |t: &String| t.contains("foglio 1 di") || t.contains("sheet 1 of");
                p.texts.iter().any(said)
            });
            return pages.split_off(first.expect("a sheet"));
        }
    }
    panic!("no export");
}

fn names(lang: Lang) -> [&'static str; 2] {
    match lang {
        Lang::En => ["CENTRE FRONT", "CENTRE BACK"],
        Lang::It => ["CENTRO DAVANTI", "CENTRO DIETRO"],
    }
}

/// How many times each centre is named. A name in the overlap of two sheets is on both.
fn count(pages: &[Page], lang: Lang) -> [usize; 2] {
    let texts = || pages.iter().flat_map(|p| &p.texts);
    names(lang).map(|name| texts().filter(|t| *t == name).count())
}

/// The distance of `p` from the line `pts`.
fn away(p: DVec2, pts: &[DVec2]) -> f64 {
    let near = |w: &[DVec2]| {
        let d = w[1] - w[0];
        let t = (p - w[0]).dot(d) / d.length_squared().max(1e-12);
        p.distance(w[0] + d * t.clamp(0.0, 1.0))
    };
    pts.windows(2).map(near).fold(f64::INFINITY, f64::min)
}

/// No name of a centre runs into the seam line of its piece.
fn clear_of_the_seam(pages: &[Page], lang: Lang, what: &str) {
    for page in pages {
        let said = page.written.iter();
        for name in said.filter(|w| names(lang).contains(&w.text.as_str())) {
            for corner in name.corners() {
                for seam in page.paths.iter().filter(|p| p.is_seam()) {
                    let mm = away(corner, &seam.pts);
                    assert!(mm > 0.8, "{what}: {} is {mm} mm from the seam", name.text);
                }
            }
        }
    }
}

#[test]
fn half_a_garment_says_where_its_centres_are() {
    for garment in ["gonna", "corpetto"] {
        for size in SIZES {
            let mut engine = open(garment, size);
            for lang in [Lang::It, Lang::En] {
                for paper in [Paper::A4, Paper::A0] {
                    for sizes in [&[][..], &SIZES] {
                        let pages = sheets(&mut engine, lang, paper, sizes);
                        let found = count(&pages, lang);
                        let what = format!("{garment} {size} {lang:?} {paper:?} {sizes:?}");
                        assert!(found.iter().all(|&n| n >= 1), "{what}: {found:?}");
                        clear_of_the_seam(&pages, lang, &what);
                        if paper == Paper::A0 {
                            assert_eq!(found, [1, 1], "{what}");
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn a_piece_across_the_middle_has_a_stroke_there() {
    for size in SIZES {
        let mut engine = open("abito-monospalla", size);
        for lang in [Lang::It, Lang::En] {
            // Two pieces in front and two behind, each crossed at the top and at the bottom.
            let pages = sheets(&mut engine, lang, Paper::A0, &[]);
            assert_eq!(count(&pages, lang), [4, 4], "{size} {lang:?}");
            clear_of_the_seam(&pages, lang, &format!("{size} {lang:?}"));
            for page in &pages {
                let said = page.written.iter();
                for name in said.filter(|w| names(lang).contains(&w.text.as_str())) {
                    // The stroke: on the seam line, at a right angle to the words, near them.
                    let middle = name.at + name.along * name.len_mm() / 2.0;
                    let stroke = page.paths.iter().any(|p| {
                        let &[a, b] = p.pts.as_slice() else {
                            return false;
                        };
                        let long = a.distance(b);
                        let seam = |s: &pdf_read::Path| s.is_seam() && away(a, &s.pts) < 0.1;
                        !p.dashed
                            && (2.9..8.1).contains(&long)
                            && a.distance(middle) < 50.0
                            && ((b - a) / long).dot(name.along).abs() < 0.35
                            && page.paths.iter().any(seam)
                    });
                    assert!(stroke, "{size} {lang:?}: no stroke at {}", name.at);
                }
            }
            for sizes in [&[][..], &SIZES] {
                let found = count(&sheets(&mut engine, lang, Paper::A4, sizes), lang);
                assert!(found.iter().all(|&n| n >= 3), "{size} {lang:?}: {found:?}");
            }
        }
    }
}

#[test]
fn with_the_mirror_the_centres_are_named_once() {
    // There the name also says what is done with the edge: a fold, or a seam that opens.
    let mut engine = open("corpetto-manica", 44);
    let pages = sheets(&mut engine, Lang::En, Paper::A0, &[]);
    for name in names(Lang::En) {
        let texts = pages.iter().flat_map(|p| &p.texts);
        assert_eq!(texts.filter(|t| t.starts_with(name)).count(), 1, "{name}");
    }
}
