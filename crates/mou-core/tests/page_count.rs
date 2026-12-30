//! The pages of the PDF are in the preview before it is made (`PagesView.pdf`), and are those the
//! PDF has: for one size and for three nested, on A4 and A0, in both languages. They are not said
//! while they are not known, and an idle frame does not count them again.

use mou_core::{Command, Edit, Engine, GestureId, Lang, Measurement, Mode, Paper, PdfPagesView};

const SIZES: [u32; 3] = [38, 44, 54];
const GARMENTS: [&str; 6] = [
    "gonna/project",
    "abito-monospalla/project",
    "gonna-volant/project",
    "pantaloni-patta/project",
    "abito-chemisier/project",
    "corpetto-manica/project",
];

fn open(garment: &str) -> Engine {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/golden");
    let json = std::fs::read_to_string(root.join(garment).with_extension("json"));
    let mut engine = Engine::new();
    engine.submit(Command::LoadDocument {
        json: json.expect("a document"),
    });
    engine.submit(Command::ApplySize {
        size: 44,
        gesture: GestureId(1),
    });
    engine.submit(Command::EndGesture {
        gesture: GestureId(1),
    });
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES, "{garment}");
    engine
}

fn preview(engine: &mut Engine, paper: Paper, sizes: &[u32]) {
    engine.submit(Command::PreviewPrint {
        paper: Some(paper),
        sizes: Box::new(sizes.to_vec()),
    });
}

/// What the preview says; the printed sheets it shows are those of the body as it is.
fn said(engine: &Engine) -> (Option<PdfPagesView>, usize) {
    let pages = engine.scene().pattern.view().pages.as_ref();
    pages.map_or((None, 0), |p| (p.pdf, p.sheets.len()))
}

/// The pages of the file, counted in it and as the event says them.
fn exported(engine: &mut Engine, paper: Paper, sizes: &[u32], what: &str) -> u32 {
    engine.submit(Command::ExportPdf {
        paper,
        title: Some("The longest name a garment can ever have".into()),
        sizes: Box::new(sizes.to_vec()),
    });
    for _ in 0..mou_core::SETTLE_MAX_UPDATES {
        engine.process();
        let json = engine.write_update_json().unwrap_or_default();
        assert!(!json.contains("commandRejected"), "{what}");
        let Some((_, event)) = json.split_once("\"exportReady\"") else {
            continue;
        };
        let (_, pages) = event.split_once("\"pages\":").expect("the pages");
        let digits = pages.split(|c: char| !c.is_ascii_digit()).next();
        let pages: u32 = digits.and_then(|d| d.parse().ok()).expect("a number");
        let file = engine.take_export();
        let is_page = |w: &&[u8]| w.starts_with(b"/MediaBox");
        let found = file.windows(9).filter(is_page).count();
        assert_eq!(u32::try_from(found), Ok(pages), "{what}: the file");
        return pages;
    }
    panic!("{what}: no export");
}

#[test]
fn the_preview_says_the_pages_the_pdf_has() {
    for garment in GARMENTS {
        let mut engine = open(garment);
        for sizes in [&[][..], &SIZES] {
            for paper in [Paper::A4, Paper::A0] {
                for lang in [Lang::En, Lang::It] {
                    let what = format!("{garment} {sizes:?} {paper:?} {lang:?}");
                    engine.submit(Command::SetLanguage { lang });
                    preview(&mut engine, paper, sizes);
                    engine.process();
                    assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES, "{what}");
                    let (pdf, shown) = said(&engine);
                    let pdf = pdf.unwrap_or_else(|| panic!("{what}: no count"));
                    assert!(pdf.instructions >= 1 && pdf.sheets >= 1, "{what}: {pdf:?}");
                    if sizes.is_empty() {
                        assert_eq!(pdf.sheets as usize, shown, "{what}");
                    }
                    let pages = exported(&mut engine, paper, sizes, &what);
                    assert_eq!(pdf.sheets + pdf.instructions, pages, "{what}");
                }
            }
        }
    }
}

#[test]
fn the_pages_are_not_said_while_they_change_and_not_counted_again_when_idle() {
    let mut engine = open("gonna/project");
    preview(&mut engine, Paper::A4, &[]);
    engine.process();
    let (before, _) = said(&engine);
    assert!(before.is_some());
    // An idle frame has nothing to say.
    let _ = engine.write_update_json();
    engine.process();
    assert!(!(engine.write_update_json().unwrap_or_default()).contains("\"pattern\""));

    // While the hips are dragged they are not known; at the end they are.
    let gesture = GestureId(7);
    engine.submit(Command::Edit {
        edit: Edit::SetMeasurement {
            key: Measurement::Hips,
            value_mm: 1200.0,
        },
        gesture: Some(gesture),
    });
    engine.process();
    assert_eq!(said(&engine).0, None);
    engine.submit(Command::EndGesture { gesture });
    engine.process();
    assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES);
    let (after, shown) = said(&engine);
    let after = after.expect("counted again");
    assert_eq!(after.sheets as usize, shown);
    assert_eq!(after.sheets + after.instructions, {
        exported(&mut engine, Paper::A4, &[], "the hips")
    });

    engine.submit(Command::PreviewPrint {
        paper: None,
        sizes: Box::default(),
    });
    engine.process();
    assert_eq!(said(&engine), (None, 0));
}
