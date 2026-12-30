//! The print of trousers with a fly (M8, `docs/plans/M8-patta.md`, T3): one size and the nine
//! together, with pockets on both sides and the waistband.

#[path = "common/fly.rs"]
#[allow(dead_code)]
mod fly;
#[path = "common/lang.rs"]
mod lang;
#[path = "common/pdf_read.rs"]
mod pdf_read;

use fly::{SIZES, band, close, load, settle};
use mou_core::{ClosureKind, Command, CurveId, Engine, GestureId, Paper};

fn print(engine: &mut Engine, paper: Paper, sizes: &[u32]) -> String {
    lang::italian(engine);
    engine.submit(Command::ExportPdf {
        paper,
        title: None,
        sizes: Box::new(sizes.to_vec()),
    });
    engine.process();
    let pdf = engine.take_export();
    let why = engine.write_update_json().unwrap_or_default();
    assert!(pdf.starts_with(b"%PDF-"), "no PDF at {sizes:?}: {why}");
    let pages = pdf_read::read(&pdf).pages;
    let words: Vec<String> = pages.iter().flat_map(|p| p.texts.clone()).collect();
    words.join(" ")
}

#[test]
fn the_sizes_print_with_their_fly() {
    let mut engine = load("pantaloni", 44);
    close(&mut engine, ClosureKind::Fly, 160.0);
    for full in [false, true] {
        if full {
            band(&mut engine);
            let (curve, on, gesture) = (CurveId(3), true, GestureId(4));
            engine.submit(Command::SetPocket { curve, on, gesture });
        }
        engine.submit(Command::CheckSizes {});
        settle(&mut engine);
        for paper in [Paper::A4, Paper::A0] {
            for sizes in [&[][..], &SIZES[..]] {
                let said = print(&mut engine, paper, sizes);
                for word in ["Finta", "Controfinta"] {
                    assert!(said.contains(word), "{word}, full {full}: {sizes:?}");
                }
            }
        }
    }
}
