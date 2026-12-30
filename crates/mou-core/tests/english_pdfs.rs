//! The prints in the two languages (M9, T12), for every example of the app and every golden
//! garment, one size on A4 and three nested on A0:
//!
//! - no Italian is left in the English ones: no word of a list, no accented letter, and no word
//!   that the Italian print of the same garment has too, but for those that are the same in both
//!   languages ([`SHARED`]);
//! - every line the scissors and the needle follow is the same: another language moves no piece.

#[path = "common/pdf_read.rs"]
mod pdf_read;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use mou_core::{Command, Engine, GestureId, Lang, Mode, Paper};
use pdf_read::{Page, Pdf};

/// Words an Italian print is made of and no English one has; "come", "due", "a" and "verso" are
/// English too.
const ITALIAN: &[&str] = &[
    "il",
    "lo",
    "gli",
    "la",
    "le",
    "di",
    "del",
    "della",
    "dell",
    "dei",
    "degli",
    "delle",
    "da",
    "dal",
    "dalla",
    "nel",
    "nella",
    "sul",
    "sulla",
    "al",
    "allo",
    "alla",
    "ai",
    "agli",
    "alle",
    "e",
    "che",
    "non",
    "per",
    "con",
    "un",
    "una",
    "uno",
    "sono",
    "poi",
    "dopo",
    "prima",
    "ogni",
    "fino",
    "taglia",
    "taglie",
    "tagliare",
    "taglio",
    "cuci",
    "cucire",
    "cucitura",
    "cuciture",
    "pezzo",
    "pezzi",
    "foglio",
    "fogli",
    "piega",
    "bordo",
    "bordi",
    "orlo",
    "davanti",
    "dietro",
    "manica",
    "scollo",
    "vita",
    "fianco",
    "fianchi",
    "centro",
    "cerniera",
    "cinturino",
    "paramontura",
    "patta",
    "finta",
    "controfinta",
    "spacco",
    "tasca",
    "tasche",
    "sacco",
    "bottoni",
    "asole",
    "apertura",
    "drittofilo",
    "sbieco",
    "tessuto",
    "stoffa",
    "tela",
    "stampa",
    "cartamodello",
    "sinistra",
    "destra",
    "sopra",
    "sotto",
    "circa",
    "misura",
    "arricciare",
    "molleggiare",
];

/// Words of both languages.
const SHARED: &[&str] = &[
    "all", "app", "cm", "in", "it", "mm", "no", "pdf", "zigzag", "zip",
];

/// The garments: every document of `tests/golden/` and the example that is only in the app.
fn garments() -> Vec<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut found = vec![root.join("apps/web/src/core/abito-tasche.json")];
    for dir in std::fs::read_dir(root.join("tests/golden")).expect("the golden garments") {
        for name in ["project.json", "esempio.json", "tracciata.json"] {
            let path = dir.as_ref().expect("a folder").path().join(name);
            if path.is_file() {
                found.push(path);
            }
        }
    }
    found.sort();
    assert!(found.len() > 16, "{found:?}");
    found
}

/// The garment at size 44, on the table.
fn open(path: &Path) -> Engine {
    let json = std::fs::read_to_string(path).expect("a garment");
    let mut engine = Engine::new();
    engine.submit(Command::LoadDocument { json });
    engine.submit(Command::ApplySize {
        size: 44,
        gesture: GestureId(1),
    });
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    assert!(
        engine.settle() < mou_core::SETTLE_MAX_UPDATES,
        "{}",
        path.display()
    );
    engine
}

fn print(engine: &mut Engine, lang: Lang, paper: Paper, sizes: &[u32]) -> Vec<u8> {
    engine.submit(Command::SetLanguage { lang });
    engine.submit(Command::ExportPdf {
        paper,
        title: None,
        sizes: Box::new(sizes.to_vec()),
    });
    for _ in 0..5000 {
        engine.process();
        let json = engine.write_update_json().unwrap_or_default();
        assert!(!json.contains("commandRejected"), "{json}");
        if json.contains("exportReady") {
            return engine.take_export();
        }
    }
    panic!("no export");
}

/// The words of a print, in small letters.
fn words(pdf: &Pdf) -> BTreeSet<String> {
    let texts = pdf.pages.iter().flat_map(|p| &p.texts);
    texts
        .flat_map(|t| t.split(|c: char| !c.is_alphabetic()))
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect()
}

/// The sheets of the pattern, after the cover.
fn sheets(pdf: &Pdf) -> &[Page] {
    let is_sheet = |p: &Page| {
        let label = |t: &String| t.contains("\u{B7} sheet ") || t.contains("\u{B7} foglio ");
        p.texts.iter().any(label)
    };
    let first = pdf.pages.iter().position(is_sheet).expect("a sheet");
    &pdf.pages[first..]
}

/// The lines of a sheet the garment is cut and sewn along: cutting lines, then seam lines.
fn lines(page: &Page) -> Vec<&[glam::DVec2]> {
    let cut = page.paths.iter().filter(|p| p.is_cut());
    let seam = page.paths.iter().filter(|p| p.is_seam());
    cut.chain(seam).map(|p| p.pts.as_slice()).collect()
}

#[test]
fn an_english_print_has_no_italian_and_the_same_lines() {
    let mut wrong = Vec::new();
    for path in garments() {
        let mut engine = open(&path);
        for (paper, sizes) in [(Paper::A4, &[][..]), (Paper::A0, &[38, 44, 54])] {
            let what = format!("{} {paper:?} {sizes:?}", path.display());
            let bytes = print(&mut engine, Lang::En, paper, sizes);
            let title = b"/Lang (en-GB)";
            assert!(bytes.windows(title.len()).any(|w| w == title), "{what}");
            let english = pdf_read::read(&bytes);
            let italian = pdf_read::read(&print(&mut engine, Lang::It, paper, sizes));

            let said = words(&english);
            // A letter alone is that of a seam, or of a row of sheets.
            let long = |w: &&String| w.chars().count() > 1 && !SHARED.contains(&w.as_str());
            let both = words(&italian);
            for word in said.iter().filter(long) {
                if ITALIAN.contains(&word.as_str()) || both.contains(word) || !word.is_ascii() {
                    let lines: Vec<&String> = (english.pages.iter().flat_map(|p| &p.texts))
                        .filter(|t| t.to_lowercase().contains(word.as_str()))
                        .take(2)
                        .collect();
                    wrong.push(format!("{what}: {word:?} in {lines:?}"));
                }
            }

            let (ours, theirs) = (sheets(&english), sheets(&italian));
            assert_eq!(ours.len(), theirs.len(), "{what}: the sheets");
            assert!(ours.iter().any(|p| !lines(p).is_empty()), "{what}");
            for (i, (a, b)) in ours.iter().zip(theirs).enumerate() {
                assert!(lines(a) == lines(b), "{what}: the lines of sheet {i}");
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
