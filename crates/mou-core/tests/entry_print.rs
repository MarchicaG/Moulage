//! What the cover says of putting the garment on and of finishing its borders (M8-T06), read
//! back from the PDF: the verdict and the opening under the title, the strips and the
//! waistband with the lengths of the borders as printed, for one size and nested.

#[path = "common/lang.rs"]
mod lang;
#[path = "common/pdf_read.rs"]
mod pdf_read;

use mou_core::scene::entry::{Place, Verdict};
use mou_core::{
    CentreKind, Closure, ClosureFrom, ClosureKind, Command, CurveId, EdgeKey, Edit, Engine,
    FabricPreset, GestureId, Mode, Paper, PieceId,
};

fn settle(engine: &mut Engine) {
    assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES);
    engine.write_update_json();
}

fn load(name: &str, size: u32) -> Engine {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/golden")
        .join(name)
        .join("project.json");
    let json = std::fs::read_to_string(path).expect("a golden garment");
    let mut engine = Engine::new();
    lang::italian(&mut engine);
    engine.submit(Command::LoadDocument { json });
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    engine.submit(Command::ApplySize {
        size,
        gesture: GestureId(1),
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

/// The guided skirt with its back on the fold too.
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

/// The pages before the sheets, as one run of text.
fn cover(engine: &mut Engine, sizes: &[u32]) -> String {
    engine.submit(Command::ExportPdf {
        paper: Paper::A4,
        title: None,
        sizes: Box::new(sizes.to_vec()),
    });
    assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES);
    let bytes = engine.take_export();
    assert!(!bytes.is_empty(), "no PDF");
    let pdf = pdf_read::read(&bytes);
    let sheet = |p: &&pdf_read::Page| p.texts.iter().any(|t| t.contains(" \u{B7} foglio "));
    pdf.pages
        .iter()
        .take_while(|p| !sheet(p))
        .flat_map(|p| p.texts.iter().map(String::as_str))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Whole centimetres, not less than `mm`.
fn cm(mm: f64) -> String {
    format!("{} cm", ((mm - 0.5) / 10.0).ceil())
}

#[test]
fn the_verdict_and_the_opening_are_under_the_title() {
    for (name, said) in [
        (
            "abito",
            "Si infila dalla testa. Apertura al centro dietro, 55 cm.",
        ),
        (
            "pantaloni",
            "Si infila dai piedi. Apertura al centro dietro, 23 cm.",
        ),
        ("corpetto-manica", "Si apre tutto dietro."),
    ] {
        let text = cover(&mut load(name, 44), &[]);
        assert!(text.contains(said), "{name}: {text}");
    }
    // Half a garment: nothing.
    let text = cover(&mut load("gonna", 44), &[]);
    assert!(
        !text.contains("infila") && !text.contains("Come finire"),
        "{text}"
    );
}

#[test]
fn a_no_says_what_to_open_and_the_zip_makes_it_a_yes() {
    let mut engine = load("gonna-guidata", 44);
    fold_back(&mut engine);
    let entry = *engine.scene().pattern.entry().expect("a verdict");
    assert_eq!(entry.verdict, Verdict::No);
    let remedy = entry.remedy.expect("a side");
    let whole = |mm: f64| (mm / 10.0).round();
    let said = format!(
        "Non passa dai fianchi: la vita \u{E8} {} cm, ne servono {}. Serve un'apertura di {} cm \
         sul lato sinistro, nella cucitura A.",
        whole(entry.have_mm),
        whole(entry.need_mm),
        whole(remedy.mm)
    );
    let text = cover(&mut engine, &[]);
    assert!(text.contains(&said), "{said}\n{text}");
    let curve = remedy.parts[0].expect("a line").curve;
    let gesture = GestureId(5);
    engine.submit(Command::SetZip {
        curve,
        on: true,
        gesture,
    });
    settle(&mut engine);
    let text = cover(&mut engine, &[]);
    let said = format!("Cerniera sul lato sinistro, {} cm.", whole(remedy.mm));
    assert!(
        text.contains("Si infila ") && text.contains(&said),
        "{text}"
    );
}

#[test]
fn a_knit_depends_on_its_stretch() {
    let mut engine = load("abito-monospalla", 44);
    let fabric = FabricPreset::Jersey;
    edit(&mut engine, Edit::SetFabric { fabric });
    let text = cover(&mut engine, &[]);
    assert!(
        text.contains("Dipende da quanto cede il tessuto: la vita"),
        "{text}"
    );
    assert!(!text.contains("Non passa"), "{text}");
}

#[test]
fn the_borders_are_finished_with_the_lengths_printed() {
    for size in [38, 44, 54] {
        let mut engine = load("abito", size);
        let finish = engine.scene().pattern.entry().expect("a verdict").finish;
        let of = |at| {
            finish
                .iter()
                .flatten()
                .find(|b| b.at == at)
                .expect("a border")
        };
        let (neck, arm) = (of(Place::Neckline), of(Place::Armhole));
        // The ring of the pattern itself: the edges of the pieces, both halves.
        assert!(neck.open && !arm.open, "{finish:?}");
        let text = cover(&mut engine, &[]);
        for said in [
            format!(
                "Scollo: una striscia in sbieco larga 4 cm e lunga {}.",
                cm(neck.mm + 20.0)
            ),
            format!(
                "Giro manica: due strisce in sbieco larghe 4 cm e lunghe {}.",
                cm(arm.mm + 20.0)
            ),
        ] {
            assert!(text.contains(&said), "{size}: {said}\n{text}");
        }
        assert!(!text.contains("cinturino"));

        let mut engine = load("pantaloni", size);
        let finish = engine.scene().pattern.entry().expect("a verdict").finish;
        let waist = finish[0].expect("the waist");
        assert_eq!(
            (waist.at, waist.open, finish[1]),
            (Place::Waist, true, None)
        );
        let text = cover(&mut engine, &[]);
        let said = format!(
            "larga 10 cm e lunga {}, compresi la sormonta",
            cm(waist.mm + 50.0)
        );
        assert!(text.contains(&said), "{size}: {said}\n{text}");
    }
}

/// The dress with a zip of 32 cm down the side, over the waist or under it, too short for the
/// head: the zip takes the place of the opening found, and the cover still says the "no" and
/// how much to open.
#[test]
fn a_zip_too_short_is_still_a_no_on_the_cover() {
    for line in [4, 14] {
        let mut engine = load("abito", 44);
        let closure = Some(Closure {
            from: ClosureFrom::Start,
            mm: Some(320.0),
            kind: ClosureKind::Zip,
        });
        let curve = CurveId(line);
        edit(&mut engine, Edit::SetClosure { curve, closure });
        let entry = engine.scene().pattern.entry().expect("a verdict");
        assert_eq!(entry.verdict, Verdict::No, "{entry:?}");
        let text = cover(&mut engine, &[]);
        let said = "Non passa dal seno: la vita \u{E8} 75 cm, ne servono 92. Serve un'apertura di \
                    46 cm al centro dietro, dalla cucitura ";
        assert!(text.contains(said), "{line}: {text}");
        // Nobody cuts a garment that cannot be put on.
        let stop = " Correggilo nell'app prima di tagliare.";
        assert!(text.contains(stop), "{line}: {text}");
        let text = cover(&mut engine, &[42, 44]);
        assert!(text.contains("Non passa dal seno"), "{line}: {text}");
        assert!(text.contains(stop), "{line}: {text}");
    }
}

/// A waistband that is a piece of the pattern is not said in words too.
#[test]
fn a_real_waistband_takes_the_place_of_the_words() {
    let mut engine = load("pantaloni", 44);
    let view = engine.scene().pattern.view();
    let top = view.pieces.iter().flat_map(|p| &p.edges);
    let free = top.filter(|e| e.kind == mou_core::PatternEdgeKind::Free && !e.hem);
    let curve = free.map(|e| e.curve).next().expect("the waist");
    let mm = Some(40.0);
    edit(&mut engine, Edit::SetBand { curve, mm });
    assert!(!engine.scene().pattern.bands().is_empty(), "{curve:?}");
    let text = cover(&mut engine, &[]);
    assert!(!text.contains("un cinturino alto"), "{text}");
    let text = cover(&mut engine, &[42, 44]);
    assert!(!text.contains("un cinturino alto"), "{text}");
}

#[test]
fn nested_every_size_has_its_length() {
    let text = cover(&mut load("abito", 44), &[38, 54]);
    assert!(
        text.contains("Si infila dalla testa. Apertura al centro dietro, da "),
        "{text}"
    );
    let neck = |size| {
        let engine = load("abito", size);
        engine.scene().pattern.entry().expect("a verdict").finish[0]
            .expect("the neck")
            .mm
            + 20.0
    };
    let said = format!(
        "lunga {} per la 54 e {} per la 38.",
        cm(neck(54)),
        cm(neck(38))
    );
    assert!(text.contains(&said), "{said}\n{text}");
    let mut engine = load("gonna-guidata", 44);
    fold_back(&mut engine);
    let text = cover(&mut engine, &[42, 44]);
    assert!(
        text.contains("Non passa dai fianchi, a nessuna di queste taglie. Serve un'apertura di "),
        "{text}"
    );
}

/// The seams that do not fit under the rest of the cover go on the next pages, all of them.
#[test]
fn no_seam_is_left_out_of_the_cover() {
    for name in ["abito", "abito-lungo", "corpetto-manica", "tuta"] {
        let mut engine = load(name, 44);
        let text = cover(&mut engine, &[]);
        assert!(!text.contains("... e "), "{name}: {text}");
        for seam in &engine.scene().pattern.seams().seams {
            let letter = mou_pattern::seams::letters(seam.label);
            assert!(text.contains(&format!(" mm {letter}")), "{name}: {letter}");
        }
    }
}

/// Both centres on the fold: two openings, or what to widen where two are not enough.
#[test]
fn a_no_with_two_openings_says_both_and_one_without_any_what_to_widen() {
    for (size, says) in [
        (
            44,
            " Servono due aperture sul lato sinistro: 8 cm dalla cucitura ",
        ),
        (
            38,
            " Due aperture bastano solo se allarghi il capo al seno di ",
        ),
    ] {
        let mut engine = load("corpetto-manica", size);
        fold_back(&mut engine);
        let text = cover(&mut engine, &[]);
        assert!(text.contains(says), "{size}: {text}");
    }
}
