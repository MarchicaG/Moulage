//! What the print says of a waistband besides the piece (second review of 2026-12-24): a nested
//! print whose sizes open differently says each its own steps, the opening the core finds by
//! itself has a zip to buy and its step, the band has the margin of the border it is sewn to,
//! and only the border that has a band loses the advice on how to finish it.

#[path = "common/lang.rs"]
mod lang;
#[path = "common/pdf_read.rs"]
mod pdf_read;

use mou_core::{
    Closure, ClosureFrom, ClosureKind, Command, CurveId, Edit, Engine, GestureId, Mode, Paper,
    SewingStepKind,
};

/// The waist, the first line drawn, and the hem.
const WAIST: CurveId = CurveId(0);
const HEM: CurveId = CurveId(1);
const SIDE: CurveId = CurveId(2);
/// The neckline of the dress.
const NECK: CurveId = CurveId(0);

fn settle(engine: &mut Engine) {
    assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES);
}

fn edit(engine: &mut Engine, edit: Edit) {
    engine.submit(Command::Edit {
        edit,
        gesture: None,
    });
    settle(engine);
}

fn load(name: &str, size: u32) -> Engine {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/golden")
        .join(name)
        .join("project.json");
    let json = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let mut engine = Engine::new();
    lang::italian(&mut engine);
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

fn band(engine: &mut Engine, curve: CurveId) {
    let mm = Some(40.0);
    edit(engine, Edit::SetBand { curve, mm });
}

fn zip(engine: &mut Engine, curve: CurveId, from: ClosureFrom, mm: f64) {
    let closure = Some(Closure {
        from,
        mm: Some(mm),
        kind: ClosureKind::Zip,
    });
    edit(engine, Edit::SetClosure { curve, closure });
}

/// The cover, and the words on the sheets.
fn print(engine: &mut Engine, sizes: &[u32]) -> (String, Vec<String>) {
    engine.submit(Command::ExportPdf {
        paper: Paper::A0,
        title: None,
        sizes: Box::new(sizes.to_vec()),
    });
    engine.process();
    let pdf = engine.take_export();
    let why = engine.write_update_json().unwrap_or_default();
    assert!(pdf.starts_with(b"%PDF-"), "no PDF: {why}");
    if let Some(dir) = std::env::var_os("MOU_BAND_OUT") {
        let name = format!("cucire-{}-{sizes:?}.pdf", std::process::id());
        std::fs::write(std::path::Path::new(&dir).join(name), &pdf).expect("written");
    }
    let pdf = pdf_read::read(&pdf);
    let sheet = |t: &String| t.contains(" \u{B7} foglio ");
    let covers = pdf.pages.iter().take_while(|p| !p.texts.iter().any(sheet));
    let covers = covers.count();
    let texts = |pages: &[pdf_read::Page]| -> Vec<String> {
        pages.iter().flat_map(|p| p.texts.clone()).collect()
    };
    let said = texts(&pdf.pages[..covers]).join(" ");
    (said, texts(&pdf.pages[covers..]))
}

fn has(said: &str, what: &str) {
    assert!(said.contains(what), "no \"{what}\" in: {said}");
}

/// Where `what` starts in `said`.
fn at(said: &str, what: &str) -> usize {
    said.find(what)
        .unwrap_or_else(|| panic!("no \"{what}\" in: {said}"))
}

/// P1. 18 cm up the side of the trousers: at 44 the zip gets to the waist and the band has an
/// overlap, at 38 and 54 it stops below and the band is a ring.
#[test]
fn sizes_with_and_without_an_overlap_have_their_own_steps() {
    let mut engine = load("pantaloni", 44);
    band(&mut engine, WAIST);
    zip(&mut engine, SIDE, ClosureFrom::End, 180.0);
    let overlap = |engine: &mut Engine, size: u32| {
        engine.submit(Command::ApplySize {
            size,
            gesture: GestureId(1),
        });
        settle(engine);
        engine.scene().pattern.view().bands[0].overlap_mm
    };
    let found = [38, 54, 44].map(|s| overlap(&mut engine, s));
    assert_eq!(found.map(|mm| mm > 0.0), [false, false, true], "{found:?}");

    let (said, words) = print(&mut engine, &[38, 44, 54]);
    has(
        &said,
        "Taglie 38 e 54: chiuso ad anello. Taglia 44: 3 cm di questa lunghezza sono di sormonta",
    );
    has(
        &said,
        "Taglia 44: ti serve anche un bottone da 15 mm, oppure un gancio.",
    );
    has(
        &said,
        "Taglie 38 e 54: chiudi il cinturino ad anello: cuci tra loro",
    );
    has(
        &said,
        "Taglia 44: all'apertura i 3 cm oltre la tacca \u{AB}fine del capo\u{BB}",
    );
    has(
        &said,
        "Taglie 38 e 54: piega il cinturino in due sulla linea \u{AB}piega\u{BB}, verso l'interno",
    );
    has(
        &said,
        "Taglia 44: piega il cinturino in due sulla linea \u{AB}piega\u{BB}, dritto contro dritto",
    );
    has(&said, "Taglia 44: chiudi il capo: la sormonta va sotto.");
    // Never for all.
    for lost in [
        " cm, chiuso ad anello",
        ". Chiudi il cinturino",
        ". Chiudi il capo",
    ] {
        assert!(!said.contains(lost), "\"{lost}\" in: {said}");
    }
    // The piece says it too.
    assert!(
        words.iter().any(|w| w == "Sormonta 3 cm: taglia 44"),
        "{words:?}"
    );
    assert!(
        words.iter().any(|w| w == "Ad anello: taglie 38 e 54"),
        "{words:?}"
    );
    assert!(words.iter().any(|w| w == "44 fine del capo"), "{words:?}");

    // Sizes that open alike say it once, as before.
    for (sizes, open) in [([44, 46, 48], true), ([38, 42, 54], false)] {
        let (said, words) = print(&mut engine, &sizes);
        assert_eq!(said.contains("chiuso ad anello."), !open, "{said}");
        assert_eq!(
            said.contains(". Chiudi il capo: la sormonta"),
            open,
            "{said}"
        );
        let named = words.iter().any(|w| w == "Sormonta 3 cm");
        assert_eq!(named, open, "{words:?}");
        let ring = words.iter().any(|w| w.starts_with("Ad anello"));
        assert!(!ring, "{words:?}");
    }
}

/// Two zips at the waist: the cover says which one the band opens at, the longest. Of nested
/// sizes each its own: the zip up the side gets to the waist at 44 alone.
#[test]
fn the_cover_says_where_the_band_opens() {
    let mut engine = load("gonna-ruota", 44);
    band(&mut engine, WAIST);
    zip(&mut engine, CurveId::CENTRE_BACK, ClosureFrom::Start, 200.0);
    let (said, _) = print(&mut engine, &[44]);
    assert!(!said.contains("Il cinturino si apre"), "{said}");
    zip(&mut engine, CurveId(4), ClosureFrom::Start, 80.0);
    let longest = "Il cinturino si apre al centro dietro, dove l'apertura \u{E8} pi\u{F9} lunga: le \
                   altre che arrivano a quel bordo restano chiuse sotto il cinturino.";
    let (said, _) = print(&mut engine, &[44]);
    has(&said, longest);
    // At every size: said once.
    let (said, _) = print(&mut engine, &[38, 44]);
    has(&said, longest);
    assert!(!said.contains("il cinturino si apre"), "{said}");

    let mut engine = load("pantaloni", 44);
    band(&mut engine, WAIST);
    zip(&mut engine, SIDE, ClosureFrom::End, 180.0);
    zip(&mut engine, CurveId::CENTRE_BACK, ClosureFrom::Start, 100.0);
    let (said, _) = print(&mut engine, &[38, 44, 54]);
    has(
        &said,
        "Taglie 38 e 54: il cinturino si apre al centro dietro. Taglia 44: il cinturino si apre \
         alla cucitura",
    );
}

/// P3. The opening left at the centre needs a zip as one of the user does: how long, and when.
#[test]
fn the_opening_found_by_itself_has_its_zip_before_the_band() {
    for (name, sizes) in [
        ("gonna-guidata", &[][..]),
        ("pantaloni", &[][..]),
        ("gonna-guidata", &[42, 44, 46][..]),
    ] {
        let mut engine = load(name, 44);
        let (bare, _) = print(&mut engine, sizes);
        // Without a waistband of the pattern: the zip, then the strip of the section on borders.
        let strip = at(&bare, "Cuci la striscia del cinturino");
        assert!(at(&bare, "Metti la cerniera") < strip, "{bare}");
        band(&mut engine, WAIST);
        let view = engine.scene().pattern.view();
        let opening = view.sewing.iter().find_map(|s| s.opening);
        let total = opening.expect("an opening").total_mm;
        let cm = ((total + 0.01) / 10.0).floor();
        // The list on the table has the same steps.
        let kinds: Vec<SewingStepKind> = view.sewing.iter().map(|s| s.kind).collect();
        let step = kinds.iter().position(|&k| k == SewingStepKind::Zip);
        let next = step.map(|k| kinds[k + 1]);
        assert_eq!(next, Some(SewingStepKind::Band), "{kinds:?}");

        let (said, _) = print(&mut engine, sizes);
        has(&said, &format!("Ti serve una cerniera di {cm} cm"));
        has(&said, &format!("Metti la cerniera di {cm} cm in "));
        let zip = at(&said, "Metti la cerniera");
        assert!(at(&said, "Unisci le due met\u{E0}") < zip, "{said}");
        assert!(zip < at(&said, "Prepara il cinturino"), "{said}");
    }
}

/// P5. 25 mm chosen on the waist: the band has them on the edge sewn there, and there alone.
#[test]
fn the_band_has_the_margin_of_its_border() {
    let mut engine = load("gonna-guidata", 44);
    band(&mut engine, WAIST);
    let room = |engine: &Engine| {
        let cut = &engine.scene().pattern.bands().parts()[0];
        let [low, high] = cut.room();
        let [from, to] = cut.piece.bbox;
        [from.x - low.x, from.y - low.y, high.x - to.x, high.y - to.y]
    };
    assert_eq!(room(&engine), [10.0; 4]);
    let pieces: Vec<_> = engine.scene().pattern.seam_pieces().collect();
    for piece in pieces {
        let edge = mou_core::EdgeKey {
            piece,
            curve: WAIST,
        };
        let mm = Some(25.0);
        edit(&mut engine, Edit::SetEdgeAllowance { edge, mm });
    }
    // The edge sewn to the garment is on the right of the piece.
    assert_eq!(room(&engine), [10.0, 10.0, 25.0, 10.0]);
    for sizes in [&[][..], &[42, 44, 46]] {
        let (said, _) = print(&mut engine, sizes);
        has(
            &said,
            "il margine \u{E8} di 25 mm, come sul capo; sugli altri lati \u{E8} di 10 mm",
        );
    }
    let trim = "Rifila a 1 cm i margini di questa cucitura";
    assert!(!print(&mut engine, &[]).0.contains(trim));
    engine.submit(Command::Undo {});
    settle(&mut engine);
    // Borders that differ: the widest, that can be trimmed.
    assert_eq!(room(&engine), [10.0, 10.0, 25.0, 10.0]);
    has(
        &print(&mut engine, &[]).0,
        "il pi\u{F9} largo di quelli del capo",
    );
    // A margin as high as the band does not fit in it.
    let mm = Some(25.0);
    edit(&mut engine, Edit::SetBand { curve: WAIST, mm });
    has(&print(&mut engine, &[]).0, trim);
}

/// The advice on a border stays while no band is on that border.
#[test]
fn only_the_border_with_a_band_loses_its_advice() {
    let advice = "Vita: ";
    let mut engine = load("gonna-guidata", 44);
    let (bare, _) = print(&mut engine, &[]);
    has(&bare, advice);
    band(&mut engine, HEM);
    let shown = engine.scene().pattern.view().bands[0];
    assert_eq!(shown.problem, None, "a band at the hem");
    let (said, _) = print(&mut engine, &[]);
    has(&said, advice);
    band(&mut engine, WAIST);
    let (said, _) = print(&mut engine, &[]);
    assert!(!said.contains(advice), "{said}");

    // The neckline of a dress, with a band and without.
    let mut engine = load("abito-monospalla", 44);
    let (bare, _) = print(&mut engine, &[]);
    has(&bare, "Bordo in alto: ");
    band(&mut engine, CurveId(6));
    let (said, _) = print(&mut engine, &[]);
    assert!(!said.contains("Bordo in alto: "), "{said}");
}

/// Without a band the advice on the waist says what is in the length at each size, too.
#[test]
fn the_advice_on_the_waist_says_who_has_an_overlap() {
    let mut engine = load("pantaloni", 44);
    zip(&mut engine, SIDE, ClosureFrom::End, 180.0);
    let (said, _) = print(&mut engine, &[38, 44, 54]);
    has(
        &said,
        "Taglie 38 e 54: sono compresi i margini. Taglia 44: sono compresi la sormonta di 3 cm e \
         i margini.",
    );
    let (said, _) = print(&mut engine, &[44, 46, 48]);
    has(&said, ", compresi la sormonta di 3 cm e i margini.");
}

/// The back of the bodice opens whole, above a skirt cut on the fold: the seam of the waist
/// holds the zip together below, so it is not one that comes apart.
#[test]
fn a_whole_opening_above_a_seam_has_no_zip_that_comes_apart() {
    for sizes in [&[][..], &[42, 44, 46]] {
        let mut engine = load("abito", 44);
        let skirt: Vec<_> = engine.scene().pattern.seam_pieces().skip(2).collect();
        for piece in skirt {
            let curve = CurveId::CENTRE_BACK;
            let edge = mou_core::EdgeKey { piece, curve };
            let kind = Some(mou_core::CentreKind::Fold);
            edit(&mut engine, Edit::SetEdgeCentre { edge, kind });
        }
        band(&mut engine, NECK);
        let view = engine.scene().pattern.view();
        assert_eq!(view.bands[0].problem, None);
        let open: Vec<_> = view.sewing.iter().filter_map(|s| s.opening).collect();
        assert!(open.len() == 1 && open[0].whole, "{open:?}");
        let (said, _) = print(&mut engine, sizes);
        assert!(!said.contains("divisibile"), "{said}");
        has(
            &said,
            "se la trovi solo pi\u{F9} lunga, si pu\u{F2} accorciare",
        );
        has(&said, "dall'alto fino in fondo alla cucitura.");
        has(&said, "cucila lungo i due lati e di traverso in fondo");
    }
}
