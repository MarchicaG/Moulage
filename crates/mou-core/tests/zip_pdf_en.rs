//! The zips, the slits and the fly of the PDF in English (M9, T3), read from the file: real
//! garments, whole sentences. The same in Italian is in `zip_pdf.rs` and `fly_pdf.rs`.
//!
//! The names of the pieces and the words of the other sections belong to other modules: here they
//! are not looked at.
//!
//! With `MOU_ZIP_EN_OUT=<dir>` the PDFs to look at are written there.

#[path = "common/pdf_read.rs"]
mod pdf_read;

use mou_core::{
    Closure, ClosureFrom, ClosureKind, Command, CurveId, Edit, Engine, GestureId, Lang, Mode,
    Paper, Slit,
};

const FRONT: CurveId = CurveId::CENTRE_FRONT;
const BACK: CurveId = CurveId::CENTRE_BACK;
const WAIST: CurveId = CurveId(0);
const SIDE: CurveId = CurveId(2);

fn settle(engine: &mut Engine) {
    assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES);
}

/// A golden garment at `size`, printed in English.
fn load(name: &str, size: u32) -> Engine {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/golden")
        .join(name)
        .join("project.json");
    let json = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let mut engine = Engine::new();
    engine.submit(Command::SetLanguage { lang: Lang::En });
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

fn edit(engine: &mut Engine, edit: Edit) {
    engine.submit(Command::Edit {
        edit,
        gesture: None,
    });
    settle(engine);
}

fn close(engine: &mut Engine, curve: CurveId, from: ClosureFrom, mm: Option<f64>, fly: bool) {
    let kind = if fly {
        ClosureKind::Fly
    } else {
        ClosureKind::Zip
    };
    let closure = Some(Closure { from, mm, kind });
    edit(engine, Edit::SetClosure { curve, closure });
}

fn slit(engine: &mut Engine, curve: CurveId, mm: f64) {
    let slit = Some(Slit {
        from: ClosureFrom::End,
        mm,
    });
    edit(engine, Edit::SetSlit { curve, slit });
}

/// The words of the cover in one run, and those of the sheets.
fn print(engine: &mut Engine, sizes: &[u32], file: &str) -> [String; 2] {
    engine.submit(Command::ExportPdf {
        paper: Paper::A0,
        title: None,
        sizes: Box::new(sizes.to_vec()),
    });
    engine.process();
    let bytes = engine.take_export();
    let why = engine.write_update_json().unwrap_or_default();
    assert!(bytes.starts_with(b"%PDF-"), "no PDF of {file}: {why}");
    if let Some(dir) = std::env::var_os("MOU_ZIP_EN_OUT") {
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir).expect("a directory");
        std::fs::write(dir.join(format!("{file}.pdf")), &bytes).expect("written");
    }
    let pdf = pdf_read::read(&bytes);
    let sheet = |t: &String| t.contains(" \u{B7} sheet ");
    let first = pdf.pages.iter().position(|p| p.texts.iter().any(sheet));
    let (cover, sheets) = pdf.pages.split_at(first.expect("a sheet"));
    [cover, sheets].map(|of| {
        let all: Vec<String> = of.iter().flat_map(|p| p.texts.clone()).collect();
        // The reader gives the bytes of `WinAnsi` as they are.
        let said = all.join(" ").replace('\u{93}', "\u{201C}");
        let said = said.replace('\u{94}', "\u{201D}");
        // The Italian of these sections, in any form.
        for word in [
            "Ti serve una",
            "Metti la cerniera",
            "cerniera,",
            "Rifinisci lo spacco",
            "Prepara la finta",
            "Prepara la controfinta",
            "impuntura",
            "davanti destro",
        ] {
            assert!(!said.contains(word), "{file}: \"{word}\" in: {said}");
        }
        said
    })
}

/// `what` one after the other.
fn in_order(said: &str, what: &[&str]) {
    let mut from = 0;
    for w in what {
        let at = said[from..].find(w);
        from += at.unwrap_or_else(|| panic!("no \"{w}\" after {from} in: {said}")) + w.len();
    }
}

/// The side of the one-shoulder dress over the waist: three seams, one zip.
#[test]
fn a_zip_over_three_seams() {
    let mut engine = load("abito-monospalla", 44);
    close(&mut engine, SIDE, ClosureFrom::Start, None, false);
    close(
        &mut engine,
        CurveId(14),
        ClosureFrom::Start,
        Some(150.0),
        false,
    );
    let cm = engine.scene().pattern.view().closures[0].label_cm;
    let [cover, sheets] = print(&mut engine, &[], "dress-side-44");
    in_order(
        &cover,
        &[
            &format!("You need a zip of {cm} cm; if you can only find a longer one, it can be "),
            "shortened. It goes in seams F (",
            "from the top down to the circle.",
            "Along the zip the seam allowance is ",
            " mm, already included in the cutting line.",
            "Do not sew F and G: they stay completely open for the zip.",
            "from the bottom up to the circle; the part above stays open for the zip.",
            &format!("Put the {cm} cm zip into seams F, G and R. Tack the opening closed, "),
            "that is, sew it with long loose stitches. Press the seam allowances open. On the wrong side, lay the zip face down, with its teeth \
             on the seam. Sew it along both sides and across the bottom. Then take out the \
             tacking.",
        ],
    );
    assert!(sheets.contains(&format!("zip, {cm} cm")), "{sheets}");
}

/// A side the trousers have twice opens on the left alone; the seam is too short at the 38.
#[test]
fn a_zip_on_the_left_of_two_sides() {
    let mut engine = load("pantaloni", 38);
    close(&mut engine, SIDE, ClosureFrom::Start, Some(220.0), false);
    let cm = engine.scene().pattern.view().closures[0].label_cm;
    assert!(cm < 22, "the seam is long enough");
    let [cover, sheets] = print(&mut engine, &[], "trousers-side-38");
    in_order(
        &cover,
        &[
            "It goes only on the wearer's left, in seam B (",
            "from the top down to the circle. On the right the same seam is sewn closed all the \
             way.",
            &format!(
                "Warning: in this size the seam is shorter than the zip you chose (22 cm). Buy \
                 one of {cm} cm."
            ),
            ": on the right from end to end, on the left from the bottom up to the circle; the \
             part above stays open for the zip.",
            &format!("Put the {cm} cm zip into seam B, on the left."),
        ],
    );
    let on = format!("zip, {cm} cm, on the left only");
    assert!(sheets.contains(&on), "{sheets}");
}

/// Three sizes: the length of each, the circle of each, the sizes the seam is too short at.
#[test]
fn a_zip_at_three_sizes() {
    let mut engine = load("pantaloni", 44);
    close(&mut engine, SIDE, ClosureFrom::Start, Some(170.0), false);
    let [cover, _] = print(&mut engine, &[42, 44, 46], "trousers-side-42-44-46");
    in_order(
        &cover,
        &[
            "You need a zip of 17 cm, the same for every size; if you can",
            "up to the circle for your size; the part above",
        ],
    );
    close(&mut engine, SIDE, ClosureFrom::Start, Some(220.0), false);
    let [cover, _] = print(&mut engine, &[42, 44, 46], "trousers-side-short");
    in_order(
        &cover,
        &[
            " cm for size IT 4",
            "Warning: in size",
            " IT 4",
            "the seam is shorter than the zip you chose (22 cm). Buy the length for your size: ",
        ],
    );
}

/// With a zip on the left the pocket is on the right alone: the step of the seam, that the module
/// of the pockets rewrites by its words, says each side once.
#[test]
fn a_pocket_on_the_other_side_of_a_zip() {
    let mut engine = load("pantaloni", 44);
    close(&mut engine, SIDE, ClosureFrom::Start, Some(200.0), false);
    engine.submit(Command::SetPocket {
        curve: SIDE,
        on: true,
        gesture: GestureId(2),
    });
    settle(&mut engine);
    let [cover, _] = print(&mut engine, &[], "trousers-side-pocket-44");
    in_order(
        &cover,
        &["on the right all but the pocket, on the left from the bottom up to the circle"],
    );
    // The step of this seam does not say its left twice; that below it, where the zip is not, does.
    let below = cover.split("on the right all but the pocket").nth(1);
    let step = below.and_then(|s| s.split("Put the 20 cm zip").next());
    assert!(!step.expect("a zip").contains("On the left"), "{cover}");
    assert!(!cover.contains("on the right from end to end"), "{cover}");
}

/// 20 cm at the centre back of a skirt, at one size and at three.
#[test]
fn a_slit_at_the_centre_back() {
    for (sizes, mine) in [(&[][..], ""), (&[46, 44, 42][..], " for your size")] {
        let mut engine = load("gonna-guidata", 44);
        slit(&mut engine, BACK, 200.0);
        let [cover, sheets] = print(&mut engine, sizes, &format!("skirt-slit-{}", sizes.len()));
        in_order(
            &cover,
            &[
                "Slit",
                "At the centre back, in seam B. From the hem up, the seam stays open for 20 cm, up \
                 to the circle. Along the slit the seam allowance is 35 mm, already included in \
                 the cutting line.",
                &format!(
                    "Start at the circle of the slit{mine}: below it, down to the hem, the seam \
                     stays open."
                ),
                "Finish the slit in seam B. Along both edges, turn under 5 mm of the seam \
                 allowance. Fold the rest back to the wrong side, in line with the seam. Press and sew. \
                 At the top, sew across the seam allowances to secure them, level with the \
                 circle.",
            ],
        );
        assert!(sheets.contains("slit, 20 cm"), "{sheets}");
    }
}

/// On the side of a dress only the left opens, and the notches there are for the right.
#[test]
fn a_slit_on_the_left() {
    let mut engine = load("abito", 44);
    slit(&mut engine, CurveId(14), 200.0);
    let [cover, sheets] = print(&mut engine, &[], "dress-slit-44");
    in_order(
        &cover,
        &[
            "Only on the wearer's left, in seam",
            "up to the circle. On the right the same seam is sewn closed all the way: there the \
             seam allowance is still wider, so sew on the line and trim it. The notches along the \
             slit are only for that side.",
            "on the left, start at the circle of the slit: below it",
            ", on the left. Along both edges",
        ],
    );
    let on = "slit, 20 cm, on the left only; notches on the right only";
    assert!(sheets.contains(on), "{sheets}");
}

/// The trousers with a fly, and a waistband if `band`.
fn trousers(band: bool) -> Engine {
    let mut engine = load("pantaloni", 44);
    close(&mut engine, FRONT, ClosureFrom::Start, Some(160.0), true);
    if band {
        let mm = Some(40.0);
        edit(&mut engine, Edit::SetBand { curve: WAIST, mm });
    }
    engine
}

/// The whole fly: what the steps name is what is written on the paper.
#[test]
fn the_fly_is_told_step_by_step() {
    let mut engine = trousers(true);
    for (sizes, mine) in [(&[][..], ""), (&[38, 44, 54][..], " for your size")] {
        let [cover, sheets] = print(&mut engine, sizes, &format!("fly-{}", sizes.len()));
        in_order(
            &cover,
            &[
                "The fly covers the zip at the centre front. To buy: a zip of 16 cm and 1 button of \
                 15 mm.",
                "the right front lies on top, the left front underneath.",
                "from a single layer of fabric, with the paper face up on the right side of the \
                 fabric.",
                "Fusible interfacing: paper face up and glue side up.",
                "Fly guard: cut just one.",
            ],
        );
        in_order(
            &cover,
            &[
                "Prepare the fly facing.",
                "Then zigzag along the curved edge",
                "Prepare the fly guard. Fold it in half along the line \u{201C}fold\u{201D}, \
                 right sides together.",
                "the one without the word \u{201C}waist\u{201D}, 1 cm from the edge.",
                "on the right front only. Lay the fly facing on the front, right sides together",
                &format!("Sew 1.5 cm from the edge, from the waist down to the circle{mine}."),
                "Below the circle the fly facing stays loose. Do not catch the left front.",
                "press the seam allowances towards the fly facing. Understitch",
                "On the left front, fold 1 cm of the seam allowance back to the wrong side",
                "the fold sticks out 5 mm past the centre.",
                "Put the closed zip under the fold, right side up, with the slider at the top.",
                "Put the fly guard under the zip, with its \u{201C}waist\u{201D} edge level",
                "Lay the right front over the left, centre on centre: the edge of the right front \
                 covers the fold by 5 mm.",
                "pin the loose side of the zip to the fly facing only.",
                "without catching the front.",
                "On the right front, on the right side of the fabric, copy the",
                "with tailor's chalk",
                "Open the zip and hold the fly guard aside, away from the needle.",
                "Close the zip and put the fly guard back in place. At the bottom of the curve \
                 sew a bar tack: 5 mm of very tight zigzag, which catches the fly guard too.",
            ],
        );
        for word in [
            "sew 1.5 cm from the edge",
            "zigzag",
            "waist",
            "fold",
            "right front only",
            "paper face up on",
            "zip, 16 cm",
        ] {
            assert!(sheets.contains(word), "no \"{word}\" in {sheets}");
        }
        let nested = !sizes.is_empty();
        let drawn = "The topstitching is drawn for size IT 54. For the other sizes draw it \
                     yourself: a line 3 cm from the centre, straight from the waist to 2 cm above \
                     the circle for your size, then a curve that comes back to the centre 1 cm \
                     below the circle.";
        assert_eq!(cover.contains(drawn), nested, "{cover}");
        let other = "for the others see \u{201C}Fly\u{201D}";
        assert_eq!(cover.contains(other), nested, "{cover}");
        // The line the step sends to is marked with that word.
        let marked = "the line marked \u{201C}topstitching\u{201D}";
        assert_eq!(cover.contains(marked), !nested, "{cover}");
        assert_eq!(
            sheets.contains("topstitching: right front only"),
            !nested,
            "{sheets}"
        );
    }
}

#[test]
fn without_a_waistband_a_hook_closes_the_fly() {
    let [cover, _] = print(&mut trousers(false), &[], "fly-hook-44");
    in_order(
        &cover,
        &[
            "a zip of 16 cm and 1 hook and eye.",
            "At the very end, sew the hook and eye at the top, on the inside, above the zip",
            "On the left front 5.5 cm stick out: that is the overlap, sew it to the fly guard.",
        ],
    );
    assert!(!cover.contains("button"), "{cover}");
}
