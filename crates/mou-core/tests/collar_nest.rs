//! A shirt with its collar and its cuffs on paper (M10): of a size and nested, in both languages.
//!
//! With `MOU_COLLAR_OUT=<dir>` the PDFs to look at are written there.

#[path = "common/collared.rs"]
#[allow(dead_code, reason = "shared by the tests of the collars")]
mod collared;
#[path = "common/pdf_read.rs"]
mod pdf_read;

use collared::{NECK, SIZES, WRIST, put, resize, shirt, view};
use mou_core::{Command, CurveId, Engine, GestureId, Lang, Paper};
use pdf_read::{Page, Pdf};

fn print(engine: &mut Engine, (paper, lang): (Paper, Lang), sizes: &[u32], name: &str) -> Pdf {
    engine.submit(Command::SetLanguage { lang });
    engine.submit(Command::ExportPdf {
        paper,
        title: None,
        sizes: Box::new(sizes.to_vec()),
    });
    let mut pdf = Vec::new();
    for _ in 0..5000 {
        engine.process();
        pdf = engine.take_export();
        if !pdf.is_empty() {
            break;
        }
    }
    let why = engine.write_update_json().unwrap_or_default();
    assert!(pdf.starts_with(b"%PDF-"), "no PDF of {name}: {why}");
    if let Some(dir) = std::env::var_os("MOU_COLLAR_OUT") {
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir).expect("a directory");
        std::fs::write(dir.join(format!("{name}.pdf")), &pdf).expect("written");
    }
    pdf_read::read(&pdf)
}

/// All that is written before the sheets.
fn cover(pdf: &Pdf) -> String {
    let sheet = |t: &String| t.contains(" \u{B7} foglio ") || t.contains(" \u{B7} sheet ");
    let first = pdf.pages.iter().position(|p| p.texts.iter().any(sheet));
    let front = pdf.pages[..first.expect("a sheet")].iter();
    let said: Vec<String> = front.flat_map(|p| p.texts.clone()).collect();
    said.join(" ")
}

fn has(said: &str, what: &str) {
    assert!(said.contains(what), "no \"{what}\" in: {said}");
}

/// The upright lines of a page as high as the stand is cut, where they are across it, mm.
fn uprights(page: &Page, high_mm: f64) -> Vec<f64> {
    let sides = page.paths.iter().flat_map(|p| p.pts.windows(2));
    let of = sides.filter(|s| {
        let along = s[1] - s[0];
        along.x.abs() < 0.01 && (along.y.abs() - high_mm).abs() < 0.05
    });
    of.map(|s| s[0].x).collect()
}

/// The two shirts print whole, of a size and nested, on both papers and in both languages.
#[test]
fn a_shirt_prints_with_its_collar_and_its_cuffs() {
    for name in ["camicetta", "corpetto-manica-lunga"] {
        let mut engine = shirt(name, 44, true);
        assert_eq!(collared::shown(&engine).problem, None, "{name}");
        let [cuff] = view(&engine).cuffs[..] else {
            panic!("{:?}", view(&engine).cuffs);
        };
        assert_eq!((cuff.curve, cuff.problem), (WRIST, None), "{name}");
        for (paper, tag) in [(Paper::A4, "a4"), (Paper::A0, "a0")] {
            for (lang, said) in [
                (
                    Lang::It,
                    [
                        "Listino: tagliare 2 sulla piega + 1 in tela adesiva",
                        "Polsini",
                    ],
                ),
                (Lang::En, ["Collar stand: cut 2 on the fold", "Cuffs"]),
            ] {
                for (sizes, of) in [(&[][..], "44"), (&SIZES[..], "38-54")] {
                    let own = format!("{name}-{of}-{tag}-{lang:?}").to_lowercase();
                    let pdf = print(&mut engine, (paper, lang), sizes, &own);
                    let cover = cover(&pdf);
                    for said in said {
                        has(&cover, said);
                    }
                }
            }
        }
    }
}

/// Nested, the collar is the same at the front and every size folds at a line of its own, as far from
/// the others as the necklines grow; a wrist that hardly grows has all the numbers at the end of its
/// cuff.
#[test]
fn every_size_is_found_on_the_nested_collar_and_cuff() {
    let mut engine = shirt("corpetto-manica-lunga", 44, true);
    let pdf = print(&mut engine, (Paper::A0, Lang::It), &SIZES, "prova");
    let halves = SIZES.map(|size| {
        resize(&mut engine, size);
        let own = collared::held(&engine);
        0.5 * own.sewn_mm + own.lap_mm
    });
    let sheets = pdf.pages.iter();
    let named = |p: &&Page| p.texts.iter().any(|t| t == "Listino");
    let page = sheets.rev().find(named).expect("the sheet of the collar");
    // The stand is 30 mm high, with a margin on both sides.
    let at = uprights(page, 50.0);
    let largest = at.iter().any(|x| {
        let ends = halves.iter().map(|half| x - (halves[8] - half));
        ends.into_iter()
            .all(|x| at.iter().any(|a| (a - x).abs() < 0.03))
    });
    assert!(largest, "{at:?} for {halves:?}");

    let named = |p: &&Page| p.texts.iter().any(|t| t == "Polsino");
    let page = pdf
        .pages
        .iter()
        .rev()
        .find(named)
        .expect("that of the cuff");
    let number = |size: &u32| {
        let said = size.to_string();
        // Those of the cutting lines: the ones of the folds of the collar are smaller.
        let all = page.written.iter();
        let all = all.filter(|w| w.text == said && w.size_pt > 8.0);
        all.map(|w| w.at).collect::<Vec<_>>()
    };
    let numbers: Vec<_> = SIZES.iter().map(number).collect();
    // On a line across the cuff, however it lies on the sheet, clear of one another.
    let row = [glam::DVec2::X, glam::DVec2::Y].iter().find_map(|along| {
        numbers[8].iter().find_map(|from| {
            let on = |all: &Vec<glam::DVec2>| {
                let mut by = all.iter().map(|p| *p - *from);
                let by = by.find(|p| p.perp_dot(*along).abs() < 1.5 && p.length() < 100.0)?;
                Some(by.dot(*along))
            };
            numbers.iter().map(on).collect::<Option<Vec<f64>>>()
        })
    });
    let mut row = row.expect("all the numbers");
    row.sort_by(f64::total_cmp);
    assert!(row.windows(2).all(|w| w[1] - w[0] > 6.0), "{row:?}");
}

/// The button of the stand is counted with those of the front, or bought by itself where they are too
/// large for it.
#[test]
fn a_smaller_button_of_the_stand_is_said() {
    let mut engine = collared::load("camicetta", 44);
    let count = |engine: &Engine| {
        let laps = view(engine).laps.iter().filter(|l| l.problem.is_none());
        laps.map(|l| l.buttons.count).sum::<u32>()
    };
    put(&mut engine);
    let n = count(&engine);
    let said = cover(&print(
        &mut engine,
        (Paper::A0, Lang::En),
        &[],
        "bottoni-12",
    ));
    let on = format!("{n} on the centre front and 1 on the collar.");
    has(
        &said,
        &format!("You need {} buttons, 12 mm across: {on}", n + 1),
    );
    has(&said, "with a button like the others, counted under");
    let (curve, mm, gesture) = (CurveId::CENTRE_FRONT, Some(25), GestureId(5));
    engine.submit(Command::SetButtons { curve, mm, gesture });
    collared::settle(&mut engine);
    assert!(engine.document().edges.bands().collar(NECK).is_some());
    let n = count(&engine);
    for (sizes, tag) in [(&[][..], "44"), (&SIZES[..], "38-54")] {
        let own = format!("bottoni-25-{tag}");
        let said = cover(&print(&mut engine, (Paper::A0, Lang::En), sizes, &own));
        if sizes.is_empty() {
            has(&said, &format!("You need {n} buttons, 25 mm across."));
        }
        has(
            &said,
            "You also need one button 20 mm across for the stand.",
        );
        assert!(!said.contains("on the collar."), "{said}");
        let said = cover(&print(&mut engine, (Paper::A0, Lang::It), sizes, &own));
        has(&said, "Ti serve anche un bottone da 20 mm per il listino.");
    }
}
