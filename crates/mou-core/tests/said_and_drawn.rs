//! What the instructions name is on the sheets, and what they count is what there is: for every
//! document of the golden garments, in both languages, on A4, at 44 and nested; the notches on A0.

#[path = "common/documents.rs"]
mod documents;
#[path = "common/pdf_read.rs"]
mod pdf_read;

use mou_core::{Command, Engine, GestureId, Lang, Mode, Paper};
use mou_pattern::seams::{NotchKind, SeamKind, letters};

const SIZES: [u32; 3] = [38, 44, 54];

fn open(json: &str, lang: Lang) -> Engine {
    let mut engine = Engine::new();
    engine.submit(Command::SetLanguage { lang });
    engine.submit(Command::LoadDocument {
        json: json.to_owned(),
    });
    engine.submit(Command::ApplySize {
        size: 44,
        gesture: GestureId(1),
    });
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES);
    engine
}

/// The texts of the instructions as one, and those of the sheets.
fn print(engine: &mut Engine, sizes: &[u32]) -> (String, Vec<String>) {
    engine.submit(Command::ExportPdf {
        paper: Paper::A4,
        title: None,
        sizes: Box::new(sizes.to_vec()),
    });
    engine.settle();
    let pdf = pdf_read::read(&engine.take_export());
    let is_sheet = |p: &&pdf_read::Page| {
        let mut texts = p.texts.iter();
        texts.any(|t| t.contains(" \u{B7} sheet ") || t.contains(" \u{B7} foglio "))
    };
    let first = pdf.pages.iter().position(|p| is_sheet(&p)).expect("sheets");
    let of = |pages: &[pdf_read::Page]| -> Vec<String> {
        pages.iter().flat_map(|p| p.texts.iter().cloned()).collect()
    };
    (of(&pdf.pages[..first]).join(" "), of(&pdf.pages[first..]))
}

/// The words between quotes in `text`: of the print, `"` and those of the two languages.
fn quoted(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for (open, close) in [('"', '"'), ('\u{93}', '\u{94}'), ('\u{AB}', '\u{BB}')] {
        let mut rest = text;
        while let Some((_, after)) = rest.split_once(open) {
            let Some((word, after)) = after.split_once(close) else {
                break;
            };
            out.push(word.to_owned());
            rest = after;
        }
    }
    out.sort();
    out.dedup();
    out
}

/// Words between quotes that are not those of a sheet: of the list of the pieces, and the title of a
/// section.
const OWN: [&str; 4] = ["on the fold", "sulla piega", "Patta", "Buttons"];

#[test]
fn what_the_instructions_name_is_on_the_sheets() {
    let mut words = 0;
    for (name, json) in documents::documents() {
        for lang in [Lang::En, Lang::It] {
            let mut engine = open(&json, lang);
            for sizes in [&[][..], &SIZES] {
                let what = format!("{name} {lang:?} {sizes:?}");
                let (said, sheets) = print(&mut engine, sizes);
                let on = sheets.join(" ").to_lowercase();
                for word in quoted(&said).iter().filter(|w| !OWN.contains(&w.as_str())) {
                    assert!(on.contains(&word.to_lowercase()), "{what}: no \"{word}\"");
                    words += 1;
                }
                // A letter on every side that is sewn to another.
                let table = engine.scene().pattern.seams();
                for seam in table.seams.iter().filter(|s| s.kind == SeamKind::Join) {
                    let letter = letters(seam.label).to_string();
                    let count = sheets.iter().filter(|t| **t == letter).count();
                    let sides = if seam.sides[1].twin { 1 } else { 2 };
                    assert!(count >= sides, "{what}: {letter} {count} times");
                }
            }
        }
    }
    assert!(words > 100, "{words}");
}

/// The lengths of the list of the seams, one by one against the outlines.
#[test]
fn the_lengths_said_are_those_of_the_edges() {
    for (name, json) in documents::documents() {
        let mut engine = open(&json, Lang::En);
        let (said, _) = print(&mut engine, &[]);
        let table = engine.scene().pattern.seams();
        for seam in &table.seams {
            let [a, b] = seam.len_mm;
            let want = if seam.gather().is_some() {
                format!("gather from {:.1} to {:.1} mm", a.max(b), a.min(b))
            } else {
                format!(": {a:.1} and {b:.1} mm")
            };
            let letter = letters(seam.label);
            assert!(said.contains(&want), "{name}: {letter}{want}");
        }
    }
}

/// "Notch to notch": every notch of a seam is a stroke on the sheet, and the two sides of it have as
/// many.
#[test]
fn the_notches_of_a_seam_are_on_the_sheets() {
    let mut drawn = 0;
    for (name, json) in documents::documents() {
        let mut engine = open(&json, Lang::En);
        engine.submit(Command::ExportPdf {
            paper: Paper::A0,
            title: None,
            sizes: Box::default(),
        });
        engine.settle();
        let pdf = pdf_read::read(&engine.take_export());
        let strokes = pdf.pages.iter().flat_map(|p| &p.paths);
        let strokes = strokes.filter(|p| {
            let thick = (p.width_mm - 0.5).abs() < 1e-3;
            thick && !p.dashed && !p.rect && p.pts.len() == 2 && p.length() < 8.0
        });
        let strokes = strokes.count();
        let table = engine.scene().pattern.seams();
        for (n, seam) in table.seams.iter().enumerate() {
            let on = |side: usize| {
                let own = table.notches.iter().filter(|m| m.seam as usize == n);
                let at = (seam.sides[side].piece, seam.sides[side].edge);
                own.filter(|m| (m.piece, m.edge) == at && m.kind == NotchKind::Along)
                    .count()
            };
            let letter = letters(seam.label);
            if !seam.sides[1].twin {
                assert_eq!(on(0), on(1), "{name}: {letter}");
            }
        }
        // Those of the darts are drawn thinner.
        let joined = |seam: u32| table.seams[seam as usize].kind == SeamKind::Join;
        let notches = table.notches.iter().filter(|m| joined(m.seam)).count();
        assert!(strokes >= notches, "{name}: {strokes} strokes of {notches}");
        drawn += notches;
    }
    assert!(drawn > 500, "{drawn}");
}
