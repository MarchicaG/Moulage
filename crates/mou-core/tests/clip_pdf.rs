//! Where the print says to clip an allowance: the inner seam of a two-piece sleeve, at the elbow, at
//! every size and nested; not the seams that lie flat without.

#[path = "common/pdf_read.rs"]
mod pdf_read;

use mou_core::{Command, Engine, GestureId, Lang, Mode, Paper};

const SIZES: [u32; 9] = [38, 40, 42, 44, 46, 48, 50, 52, 54];

/// The steps of the print, one text.
fn steps(garment: &str, size: u32, sizes: &[u32], lang: Lang) -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/golden")
        .join(garment)
        .join("project.json");
    let json = std::fs::read_to_string(path).expect("a garment");
    let mut engine = Engine::new();
    engine.submit(Command::SetLanguage { lang });
    engine.submit(Command::LoadDocument { json });
    engine.submit(Command::ApplySize {
        size,
        gesture: GestureId(1),
    });
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    engine.settle();
    engine.submit(Command::ExportPdf {
        paper: Paper::A0,
        title: None,
        sizes: Box::new(sizes.to_vec()),
    });
    engine.settle();
    let pages = pdf_read::read(&engine.take_export()).pages;
    let all: Vec<String> = pages.into_iter().flat_map(|p| p.texts).collect();
    all.join(" ")
}

#[test]
fn the_elbow_is_clipped_at_every_size() {
    let en = "Where the seam is most curved, clip the seam allowance of \u{93}Top sleeve\u{94}: \
              make small cuts every 1-2 cm, without reaching the seam.";
    let it = "Dove la cucitura \u{E8} pi\u{F9} curva, intacca il margine di \u{AB}Manica sopra\u{BB}: \
              fai dei taglietti ogni 1-2 cm, senza arrivare alla cucitura.";
    for (garment, step) in [
        ("camicia", " 5. Sew K to K. "),
        ("corpetto-manica-lunga", " 5. Sew M to M. "),
        ("abito-lungo", " 6. Sew U to U. "),
    ] {
        for size in SIZES {
            let said = steps(garment, size, &[], Lang::En);
            let all = format!("{step}{en}");
            assert!(said.contains(&all), "{garment} {size}: {said}");
            // The outer seam of the sleeve lies flat, and what is not pressed open says nothing.
            let sleeve = said.matches("sleeve\u{94}: make small cuts").count();
            assert_eq!(sleeve, 1, "{garment} {size}");
        }
        let said = steps(garment, 44, &[38, 44, 54], Lang::It);
        assert!(said.contains(it), "{garment}: {said}");
    }
}

#[test]
fn the_other_seams_lie_flat_without() {
    for garment in [
        "abito",
        "corpetto-manica",
        "corpetto-piega",
        "gonna",
        "gonna-piega",
        "gonna-ruota",
        "pantaloni",
        "tuta",
    ] {
        let said = steps(garment, 44, &[], Lang::En);
        assert!(!said.contains("most curved"), "{garment}: {said}");
    }
}
