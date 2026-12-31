//! The waistbands, the borders to finish and the way in on the PDF, in English (M9, T4): whole
//! sentences of real garments, read back from the file, and no Italian on the band.
//!
//! What is measured on the paper is in `band_pdf.rs`, `entry_print.rs` and `fly_pdf.rs`: only the
//! words change with the language.

#[path = "common/fly.rs"]
#[allow(dead_code)]
mod fly;
#[path = "common/pdf_read.rs"]
mod pdf_read;

use fly::{close, edit, load, settle};
use mou_core::{
    CentreKind, ClosureKind, Command, CurveId, EdgeKey, Edit, Engine, FabricPreset, GestureId,
    Lang, Paper, PieceId,
};
use pdf_read::Pdf;

const WAIST: CurveId = CurveId(0);
const HEM: CurveId = CurveId(1);

fn print(engine: &mut Engine, paper: Paper, sizes: &[u32]) -> Pdf {
    engine.submit(Command::SetLanguage { lang: Lang::En });
    engine.submit(Command::ExportPdf {
        paper,
        title: None,
        sizes: Box::new(sizes.to_vec()),
    });
    engine.process();
    let bytes = engine.take_export();
    assert!(bytes.starts_with(b"%PDF-"), "no PDF");
    pdf_read::read(&bytes)
}

/// The pages before the sheets as one run of text, and the words of the sheets.
fn read(engine: &mut Engine, paper: Paper, sizes: &[u32]) -> (String, Vec<String>) {
    let pdf = print(engine, paper, sizes);
    let sheet = |t: &String| t.contains(" \u{B7} sheet ");
    let first = pdf.pages.iter().position(|p| p.texts.iter().any(sheet));
    let (cover, sheets) = pdf.pages.split_at(first.expect("a sheet"));
    let texts = |pages: &'_ [pdf_read::Page]| -> Vec<String> {
        pages.iter().flat_map(|p| p.texts.clone()).collect()
    };
    let said = texts(cover).join(" ");
    let words = sheets.iter().flat_map(|p| p.texts.iter());
    (said, words.cloned().collect())
}

fn cover(engine: &mut Engine, sizes: &[u32]) -> String {
    read(engine, Paper::A0, sizes).0
}

fn has(said: &str, all: &[&str]) {
    for what in all {
        assert!(said.contains(what), "no \"{what}\" in: {said}");
    }
}

fn band(engine: &mut Engine, curve: CurveId, mm: f64) {
    let mm = Some(mm);
    edit(engine, Edit::SetBand { curve, mm });
}

fn fold_back(engine: &mut Engine) {
    let pieces: Vec<PieceId> = engine.scene().pattern.seam_pieces().collect();
    for piece in pieces {
        let edge = EdgeKey {
            piece,
            curve: CurveId::CENTRE_BACK,
        };
        let kind = Some(CentreKind::Fold);
        edit(engine, Edit::SetEdgeCentre { edge, kind });
    }
}

/// The words on the band, for each part of it: on A4 too, where they have less room.
#[test]
fn the_words_on_the_band() {
    let italian = [
        "cucitura", "centro", "capo", "piega", "filo", "ormonta", "Tagliare", "pezzo",
    ];
    for size in [38, 44, 54] {
        let mut engine = load("pantaloni", size);
        band(&mut engine, WAIST, 40.0);
        for paper in [Paper::A4, Paper::A0] {
            let (_, words) = read(&mut engine, paper, &[]);
            for once in [
                "Cut 1 + 1 in fusible interfacing",
                "grainline: lengthwise or crosswise",
                "centre front",
                "end of garment",
                "overlap 3 cm",
                "seam B",
                "fold",
            ] {
                assert!(words.iter().any(|w| w == once), "{size}: {once}, {words:?}");
            }
            for word in &words {
                assert!(!italian.iter().any(|it| word.contains(it)), "{word}");
            }
        }
    }
    let mut engine = load("pantaloni", 44);
    band(&mut engine, WAIST, 40.0);
    let (_, words) = read(&mut engine, Paper::A0, &[42, 44, 46]);
    for once in ["46 end of garment", "42 centre front", "Overlap 3 cm"] {
        assert!(words.iter().any(|w| w == once), "{once}: {words:?}");
    }
    // Too long for one sheet.
    let mut engine = load("gonna-ruota", 54);
    band(&mut engine, HEM, 80.0);
    let (said, words) = read(&mut engine, Paper::A0, &[]);
    for once in ["join to piece 1", "join to piece 2"] {
        assert!(words.iter().any(|w| w == once), "{once}: {words:?}");
    }
    has(
        &said,
        &[
            "Use the same pattern pieces to cut the fusible interfacing too",
            " Join the pieces of the waistband at their short ends, as the words on them say. Then \
             fold 1 cm to the wrong side",
        ],
    );
}

#[test]
fn a_band_with_a_button() {
    let mut engine = load("pantaloni", 44);
    band(&mut engine, WAIST, 40.0);
    let said = cover(&mut engine, &[]);
    has(
        &said,
        &[
            "Waistband H: its finished width is 4 cm and its finished length is 75.6 cm, that is \
             72.6 cm for the edge of the garment plus 3 cm of overlap, the part that goes under \
             the other end and takes the button.",
            "the fusible interfacing too. You also need a button 15 mm across, or \
             a hook and eye. On the fabric it can lie lengthwise or crosswise",
            "9. Prepare the waistband: press the fusible interfacing onto the wrong side. Then \
             fold 1 cm to the wrong side all along the edge without a letter, and press.",
            "10. Sew H to H: lay the waistband on the garment, right sides together, with each \
             notch on the point written beside it. At the opening, the 3 cm marked \
             \u{93}overlap\u{94} stay outside the garment; at the other end only the 1 cm seam \
             allowance sticks out.",
            "11. Fold the waistband in half on the line marked \u{93}fold\u{94}, right sides \
             together, and sew the two short ends and also the edge of the overlap, as far as the \
             garment. Trim the corners and turn it right side out.",
            "12. On the inside, lay the pressed edge over seam H so that it covers the seam, and \
             sew it down by hand or by machine.",
            "13. Close the garment: the overlap goes underneath. Sew the button on the overlap and \
             make the buttonhole, 18 mm long, at the other end; or sew on a hook and eye instead.",
            ": 725.7 mm + 30.0 mm of overlap",
        ],
    );
    let said = cover(&mut engine, &[42, 44, 46]);
    has(
        &said,
        &[
            "79.6 cm for size IT 46, 75.6 cm for size IT 44 and 71.6 cm for size IT 42, including \
             3 cm of overlap, the part that goes under",
            "The long sides of the waistband are the same for every size: cut only one, up to the \
             line with the number of your size",
            "the 3 cm past the notch \u{93}end of garment\u{94} stay outside the garment",
        ],
    );
}

/// Over a fly the overlap is all on the left, sewn to the shield.
#[test]
fn a_band_over_a_fly() {
    let mut engine = load("pantaloni", 44);
    band(&mut engine, WAIST, 40.0);
    close(&mut engine, ClosureKind::Fly, 160.0);
    let sewn = "to the fly guard, on the left front; on the right the waistband ends level with \
                the edge of the front, and only the 1 cm seam allowance sticks out.";
    let said = cover(&mut engine, &[]);
    has(
        &said,
        &[
            "The waistband closes with the button listed under Fly.",
            "At the opening, sew the 4.5 cm marked \u{93}overlap\u{94} to the fly guard",
            sewn,
            "right sides together, and sew the two short ends. Trim the corners",
            "On the right end make a buttonhole of 18 mm, and underneath, on the overlap, sew the \
             button of 15 mm.",
        ],
    );
    let nested = "sew the 4.5 cm past the notch \u{93}end of garment\u{94} to the fly guard";
    has(&cover(&mut engine, &[42, 44]), &[nested, sewn]);
}

/// At a buttoned centre the band goes past it at both ends.
#[test]
fn a_band_over_buttons() {
    let mut engine = load("gonna-guidata", 44);
    band(&mut engine, WAIST, 40.0);
    engine.submit(Command::SetButtons {
        curve: CurveId::CENTRE_FRONT,
        mm: Some(18),
        gesture: GestureId(9),
    });
    settle(&mut engine);
    has(
        &cover(&mut engine, &[]),
        &[
            "It opens completely at the front.",
            "plus 3.6 cm of overlap, half of it past the centre at each end: one end takes the \
             buttonhole and the other takes the button.",
            "You also need one more button, the same as the ones on the garment.",
            "At each end, the 1.8 cm marked \u{93}overlap\u{94} go onto the button edge, past the \
             centre of the garment: only the 1 cm seam allowance sticks out.",
        ],
    );
    let nested = "At each end, the 1.8 cm past the notch of the centre go onto the button edge";
    has(&cover(&mut engine, &[42, 44]), &[nested]);
}

#[test]
fn a_ring_and_a_refusal() {
    let mut engine = load("abito-monospalla", 44);
    band(&mut engine, CurveId(6), 40.0);
    let said = cover(&mut engine, &[]);
    has(
        &said,
        &[
            "its finished length is 77.5 cm, closed in a ring.",
            "Tip: this edge is very curved, and a straight waistband may stand away from the body \
             at the top. Try it in a toile first; if it does not lie close to the body, make it \
             narrower or draw it shaped, as a piece of the garment.",
            "Close the waistband into a ring: place its two short ends right sides together and \
             sew them to each other.",
            "on the line marked \u{93}fold\u{94}, towards the inside of the garment.",
        ],
    );
    assert!(!said.contains("overlap"), "{said}");
    let mut engine = load("pantaloni", 44);
    band(&mut engine, HEM, 40.0);
    has(
        &cover(&mut engine, &[]),
        &[
            "Warning: the waistband you asked for is missing. The edge does not go round the body, \
             as a waist does.",
        ],
    );
}

/// The line under the title: how the garment is put on, or what does not get through.
#[test]
fn the_way_in() {
    let at_once = [
        (
            "abito",
            "You step into it, feet first. Opening at the centre back, 55 cm.",
        ),
        (
            "pantaloni",
            "You step into it, feet first. Opening at the centre back, 23 cm.",
        ),
        ("corpetto-manica", "It opens completely at the back."),
    ];
    for (name, said) in at_once {
        has(&cover(&mut load(name, 44), &[]), &[said]);
    }
    has(
        &cover(&mut load("abito", 44), &[38, 54]),
        &["Opening at the centre back, from 54 to 55 cm."],
    );
    let closed = [
        (
            "gonna-guidata",
            44,
            "It does not go past the hips: the waist is 72 cm, and 98 cm are needed. It needs an \
             opening of 24 cm on the wearer's left, in seam A.",
        ),
        (
            "corpetto-manica",
            44,
            "It needs two openings on the wearer's left: 8 cm from seam C into the seam next to it and 14 \
             cm from seam F into the seam next to it.",
        ),
        (
            "corpetto-manica",
            38,
            "The head does not go through: the neckline is 41 cm, and 56 cm are needed. Two \
             openings are enough only if you widen the garment at the bust by 5 cm.",
        ),
    ];
    for (name, size, said) in closed {
        let mut engine = load(name, size);
        fold_back(&mut engine);
        has(&cover(&mut engine, &[]), &[said]);
    }
    let mut engine = load("abito-monospalla", 44);
    let fabric = FabricPreset::Jersey;
    edit(&mut engine, Edit::SetFabric { fabric });
    has(
        &cover(&mut engine, &[]),
        &["It depends on how much the fabric stretches: the waist is 75 cm, and 92 cm are needed."],
    );
}

#[test]
fn the_edges_to_finish() {
    has(
        &cover(&mut load("abito", 44), &[]),
        &[
            "How to finish the edges Neckline: one strip cut on the bias, 4 cm wide and 43 cm long.",
            "Armholes: two strips cut on the bias, each 4 cm wide and 43 cm long.",
        ],
    );
    has(
        &cover(&mut load("pantaloni", 44), &[38, 54]),
        &[
            "Waist: a waistband 4 cm wide. Cut a straight strip 10 cm wide, length 100 cm for \
             size IT 54 and 66 cm for size IT 38, including 3 cm of overlap and the seam \
             allowances. You also need a button 15 mm across, or a hook and eye.",
        ],
    );
}
