//! The elastics on the PDF (M11, T7), read from the file in both languages, at one size and at nine:
//! what to buy, the casing, the steps and their order.
//!
//! With `MOU_ELASTIC_OUT=<dir>` the PDFs to look at are written there (`out/prove/M11/`).

#[path = "common/elastic.rs"]
#[allow(dead_code)]
mod elastic;
#[path = "common/fly.rs"]
#[allow(dead_code)]
mod fly;
#[path = "common/pdf_read.rs"]
mod pdf_read;

use elastic::put;
use fly::{SIZES, WAIST, load, settle};
use mou_core::scene::elastics::ELASTIC_LAP_MM;
use mou_core::{Command, CurveId, EdgeKey, Edit, Engine, Lang as Wire, Paper, PieceId};
use mou_io::lang::{Lang, cm};
use mou_pattern::seams::{SeamKind, letters};

const LANGS: [Lang; 2] = [Lang::En, Lang::It];
/// The end of the legs of the trousers, and that of the long sleeves.
const LEG: CurveId = CurveId(1);
const SLEEVE: CurveId = CurveId(11);

/// A garment with elastics, printed as the app prints it.
struct Made(Engine);

impl Made {
    fn print(&mut self, paper: Paper) -> Vec<u8> {
        self.nested(paper, &[])
    }

    fn nested(&mut self, paper: Paper, sizes: &[u32]) -> Vec<u8> {
        let sizes = Box::new(sizes.to_vec());
        let title = None;
        self.0.submit(Command::ExportPdf {
            paper,
            title,
            sizes,
        });
        for _ in 0..5000 {
            self.0.process();
            let json = self.0.write_update_json();
            if json.is_some_and(|json| json.contains("exportReady")) {
                return self.0.take_export();
            }
        }
        panic!("no export");
    }

    /// The letter of its casing.
    fn casing(&self) -> String {
        let mut casings = self.0.scene().pattern.bands().casings();
        letters(casings.next().expect("a casing").label).to_string()
    }
}

fn garment(name: &str, size: u32, lang: Lang, on: &[(CurveId, f64)]) -> Made {
    let mut engine = load(name, size);
    let wire = match lang {
        Lang::En => Wire::En,
        Lang::It => Wire::It,
    };
    engine.submit(Command::SetLanguage { lang: wire });
    settle(&mut engine);
    for piece in [PieceId(2), PieceId(3)] {
        // As traced: nothing opened by hand.
        let (edge, ratio) = (
            EdgeKey {
                piece,
                curve: SLEEVE,
            },
            None,
        );
        if name == "corpetto-manica-lunga" {
            put(&mut engine, Edit::SetEdgeSpread { edge, ratio });
        }
    }
    for &(curve, mm) in on {
        let mm = Some(mm);
        put(&mut engine, Edit::SetElastic { curve, mm });
    }
    Made(engine)
}

fn short(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "en",
        Lang::It => "it",
    }
}

fn skirt(size: u32, lang: Lang) -> Made {
    garment("gonna-guidata", size, lang, &[(WAIST, 25.0)])
}

/// The words of the cover, and the texts of the sheets.
fn said(pdf: &[u8], file: &str) -> (String, Vec<String>) {
    let dir = std::env::var_os("MOU_ELASTIC_OUT").filter(|_| !file.is_empty());
    if let Some(dir) = dir {
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir).expect("a directory");
        std::fs::write(dir.join(file), pdf).expect("written");
    }
    let is_sheet = |p: &pdf_read::Page| {
        let mut texts = p.texts.iter();
        texts.any(|t| t.contains(" \u{B7} sheet ") || t.contains(" \u{B7} foglio "))
    };
    let pages = pdf_read::read(pdf).pages.into_iter();
    let (sheets, cover): (Vec<_>, Vec<_>) = pages.partition(is_sheet);
    let texts = |pages: Vec<pdf_read::Page>| pages.into_iter().flat_map(|p| p.texts);
    (
        texts(cover).collect::<Vec<_>>().join(" "),
        texts(sheets).collect(),
    )
}

fn in_order(said: &str, what: &[&str]) {
    let mut from = 0;
    for w in what {
        let at = said[from..].find(w);
        from += at.unwrap_or_else(|| panic!("no \"{w}\" after {from} in: {said}")) + w.len();
    }
}

fn nowhere(said: &str, what: &[&str]) {
    let low = said.to_lowercase();
    for w in what {
        assert!(!low.contains(w), "\"{w}\" in: {said}");
    }
}

/// What an elastic has nothing to do with.
const NEVER: [&str; 12] = [
    "interfacing it",
    "fusible",
    "tela adesiva che",
    "waistband",
    "cinturino",
    "wavy",
    "ondulato",
    "gather from",
    "arricciare da",
    "zip",
    "cerniera",
    " 5 mm wide",
];

#[test]
fn the_skirt_with_an_elastic_at_one_size() {
    for lang in LANGS {
        let mut made = skirt(44, lang);
        for paper in [Paper::A4, Paper::A0] {
            let file = format!("gonna-elastico-44-{paper:?}-{}.pdf", short(lang));
            let (cover, sheets) = said(&made.print(paper), &file.to_lowercase());
            nowhere(&cover, &NEVER);
            nowhere(&sheets.join(" "), &["interfacing", "tela adesiva", "wavy"]);
            let letter = made.casing();
            assert!(sheets.iter().filter(|t| **t == letter).count() >= 3);
            let lap = cm(ELASTIC_LAP_MM, lang);
            let sew = |to: &str| format!("{letter} {to} {letter}: ");
            let want = match lang {
                Lang::En => [
                    "Casing: cut 1 ",
                    "Lay the casing across",
                    "elastic 25 mm wide. Cut a piece 67.5 cm long.",
                    "it must stretch to at least 102 cm",
                    "10 cm of it, pulled along a tape measure, must reach at least 16 cm.",
                    "its finished width is 3.1 cm and its finished length is 105.6 cm",
                    "1. Sew A to A",
                    "Join the two halves",
                    "3. Close the casing into a ring",
                    "centre back. Then fold 1 cm",
                    &format!("4. Sew {}", sew("to")),
                    "do not gather",
                    "5. Fold the casing in half",
                    "6. Cut 67.5 cm of the elastic",
                    &format!("over the other by {lap}"),
                    "7. Sew down the bit",
                    "8. Sew the hem",
                    "Casing to Piece 1 and Piece 2: 1055.6 mm",
                ]
                .map(str::to_owned),
                Lang::It => [
                    "Coulisse: tagliare 1 ",
                    "La coulisse tagliala",
                    "elastico alto 25 mm. Tagliane un pezzo lungo 67,5 cm.",
                    "allungarsi almeno fino a 102 cm per",
                    "10 cm, tirati lungo il metro, devono arrivare almeno a 16 cm.",
                    "finita \u{E8} alta 3,1 cm e lunga 105,6 cm",
                    "1. Cuci A con A",
                    "Unisci le due met\u{E0}",
                    "3. Chiudi la coulisse ad anello",
                    "al centro dietro. Poi piega",
                    &format!("4. Cuci {}", sew("con")),
                    "non arricciare",
                    "5. Piega la coulisse in due",
                    "6. Taglia 67,5 cm dell'elastico",
                    &format!("estremit\u{E0} di {lap}"),
                    "7. Cuci il tratto",
                    "8. Fai l'orlo",
                    "Coulisse con Pezzo 1 e Pezzo 2: 1055,6 mm",
                ]
                .map(str::to_owned),
            };
            // The fabric says "across" its own way where the rest is all folded.
            let want = want.iter().map(String::as_str);
            let want: Vec<&str> = want.filter(|w| !w.starts_with("Lay ")).collect();
            in_order(&cover, &want);
        }
    }
}

#[test]
fn nine_sizes_have_a_length_each() {
    let cut = [
        565.0, 600.0, 640.0, 675.0, 710.0, 765.0, 800.0, 835.0, 870.0,
    ];
    for lang in LANGS {
        let mut made = skirt(44, lang);
        for paper in [Paper::A4, Paper::A0] {
            let file = format!("gonna-elastico-38-54-{paper:?}-{}.pdf", short(lang));
            let (cover, sheets) = said(&made.nested(paper, &SIZES), &file.to_lowercase());
            nowhere(&cover, &NEVER);
            for (mm, size) in cut.into_iter().zip(SIZES) {
                let long = cm(mm, lang);
                let want = match lang {
                    Lang::En => format!("Size IT {size}: cut {long}, which must stretch to"),
                    Lang::It => {
                        format!("Taglia {size}: taglia {long}, che devono allungarsi fino a")
                    }
                };
                assert!(cover.contains(&want), "{want}: {cover}");
            }
            // From size 48 on it is in two parts.
            let on = sheets.join(" ");
            let (parts, steps) = match lang {
                Lang::En => (
                    ["Casing 1 of 2", "Casing 2 of 2"],
                    [
                        "44 and 46: close the casing",
                        "IT 48, 50, 52 and 54: join the pieces of the casing",
                        "given above for your size",
                        "Sew the hem",
                    ],
                ),
                Lang::It => (
                    ["Coulisse 1 di 2", "Coulisse 2 di 2"],
                    [
                        "44 e 46: chiudi la coulisse",
                        "48, 50, 52 e 54: unisci i pezzi della coulisse",
                        "data sopra per la tua taglia",
                        "Fai l'orlo",
                    ],
                ),
            };
            for part in parts {
                assert!(on.contains(part) && cover.contains(part), "{part}");
            }
            in_order(&cover, &steps);
        }
    }
}

/// An edge with an elastic is opened, and gathered by it alone: the print neither draws
/// it wavy nor says to gather it.
#[test]
fn nothing_is_gathered_by_hand() {
    let cases = [("gonna-guidata", WAIST), ("pantaloni", LEG)];
    for (name, curve) in cases {
        let mut made = garment(name, 44, Lang::En, &[(curve, 15.0)]);
        let (cover, sheets) = said(&made.print(Paper::A0), "");
        let all = cover + &sheets.join(" ");
        nowhere(&all, &["wavy", "gather from", "ease from", "gather to"]);
    }
}

/// Six sizes start at the same line of the casing: their numbers are side by side. Which sheet
/// a number falls on depends on the last digits, so every sheet is looked at.
#[test]
fn the_numbers_of_the_sizes_are_apart() {
    let pdf = pdf_read::read(&skirt(44, Lang::En).nested(Paper::A4, &SIZES));
    let is_size = |t: &str| SIZES.iter().any(|s| s.to_string() == t);
    let mut seen: Vec<&str> = Vec::new();
    for page in pdf.pages.iter().filter(|p| is_sheet(p)) {
        let on: Vec<_> = page.written.iter().filter(|w| is_size(&w.text)).collect();
        seen.extend(on.iter().map(|w| w.text.as_str()));
        for (i, a) in on.iter().enumerate() {
            for b in &on[i + 1..] {
                let far = a.at.distance(b.at);
                assert!(far > 4.0, "{} and {}: {far:.1}", a.text, b.text);
            }
        }
    }
    for size in SIZES {
        assert!(
            seen.contains(&size.to_string().as_str()),
            "{size}: {seen:?}"
        );
    }
}

fn is_sheet(page: &pdf_read::Page) -> bool {
    page.texts.iter().any(|t| t.contains(" \u{B7} sheet "))
}

/// Every hem of the trousers is that of the legs: no other is sewn.
#[test]
fn the_ends_of_the_legs_and_of_the_sleeves() {
    for lang in LANGS {
        let both = [(WAIST, 25.0), (LEG, 10.0)];
        let mut trousers = garment("pantaloni", 44, lang, &both);
        let file = format!("pantaloni-elastico-44-{}.pdf", short(lang));
        let (cover, _) = said(&trousers.print(Paper::A4), &file);
        nowhere(&cover, &NEVER);
        let (want, never) = match lang {
            Lang::En => (
                [
                    "For the waist, elastic 25 mm wide",
                    "For the ends of the legs, elastic 10 mm wide. Cut two pieces, each",
                    "Close the casing",
                    "Make the hem at the end of the leg (pieces",
                    "the hem is 1.6 cm wide",
                    "Try the garment on: if the leg is loose, shorten the elastic; if it pulls, let it out.",
                    "Do the same on the other leg.",
                ],
                "sew the hem.",
            ),
            Lang::It => (
                [
                    "Per la vita, elastico alto 25 mm",
                    "Per il fondo delle gambe, elastico alto 10 mm. Tagliane due pezzi, ognuno",
                    "Chiudi la coulisse",
                    "Fai l'orlo in fondo alla gamba (pezzi \u{AB}Davanti\u{BB} e",
                    "l'orlo sia alto 1,6 cm",
                    "Prova il capo: se la gamba \u{E8} larga, accorcia l'elastico; se tira, allentalo.",
                    "Fai lo stesso sull'altra gamba.",
                ],
                "fai l'orlo.",
            ),
        };
        in_order(&cover, &want);
        nowhere(&cover, &[never]);

        let mut top = garment("corpetto-manica-lunga", 44, lang, &[(SLEEVE, 10.0)]);
        let file = format!("manica-elastico-44-{}.pdf", short(lang));
        let (cover, _) = said(&top.print(Paper::A4), &file);
        let (want, never) = match lang {
            Lang::En => (
                [
                    "For the ends of the sleeves, elastic 10 mm wide",
                    "to let the hand through",
                    "Make the hem at the end of the sleeve",
                ],
                "casing",
            ),
            Lang::It => (
                [
                    "Per il fondo delle maniche, elastico alto 10 mm",
                    "per far passare la mano",
                    "Fai l'orlo in fondo alla manica",
                ],
                "coulisse",
            ),
        };
        in_order(&cover, &want);
        nowhere(&cover, &[never]);
    }
}

/// The casing goes on a waist that is closed: after every seam, and before the hems.
#[test]
fn the_casing_comes_after_the_seams() {
    for (name, on) in [("gonna-guidata", WAIST), ("pantaloni", WAIST)] {
        let mut made = garment(name, 44, Lang::En, &[(on, 25.0)]);
        let (cover, _) = said(&made.print(Paper::A0), "");
        let ring = cover.find(". Close the casing").expect("a casing");
        let table = made.0.scene().pattern.seams();
        for seam in table.seams.iter().filter(|s| s.kind == SeamKind::Join) {
            let letter = letters(seam.label);
            let sewn = cover.find(&format!("{letter} to {letter}"));
            assert!(sewn.is_some_and(|at| at < ring), "{name} {letter}: {cover}");
        }
        assert!(cover.find(". Sew the hem.").is_some_and(|at| at > ring));
    }
}
