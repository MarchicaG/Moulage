//! The buttons on the centre front on the PDF of the pattern (M8, `docs/plans/M8-bottoni.md`, T5),
//! read from the file: the lap with its width, the buttonholes and the buttons, the facing with
//! what is done with its ends, how many buttons at each size, the steps.
//!
//! That a garment without buttons keeps its bytes is in `pdf_bytes.rs`.
//!
//! With `MOU_LAP_OUT=<dir>` the PDFs to look at are written there.

#[path = "common/lang.rs"]
mod lang;
#[path = "common/pdf_read.rs"]
mod pdf_read;

use mou_core::{
    CentreKind, Closure, ClosureFrom, ClosureKind, Command, CurveId, EdgeKey, Edit, Engine,
    GestureId, Mode, Paper, PieceId,
};
use pdf_read::{Page, Pdf};

const NECK: CurveId = CurveId(0);
const SIZES: [u32; 9] = [38, 40, 42, 44, 46, 48, 50, 52, 54];
const PAPERS: [(Paper, &str); 2] = [(Paper::A4, "a4"), (Paper::A0, "a0")];

fn settle(engine: &mut Engine) {
    assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES);
}

/// A golden garment at the 44.
fn load(name: &str) -> Engine {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/golden")
        .join(name)
        .join("project.json");
    let json = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let mut engine = Engine::new();
    lang::italian(&mut engine);
    engine.submit(Command::LoadDocument { json });
    engine.submit(Command::ApplySize {
        size: 44,
        gesture: GestureId(1),
    });
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    settle(&mut engine);
    engine
}

fn set_buttons(engine: &mut Engine, mm: u8) {
    engine.submit(Command::SetButtons {
        curve: CurveId::CENTRE_FRONT,
        mm: Some(mm),
        gesture: GestureId(2),
    });
    settle(engine);
    let laps = engine.scene().pattern.laps();
    assert!(laps.held().count() > 0, "{:?}", laps.laps());
}

/// A golden garment at the 44 with buttons of `mm` on its centre front; `faced`: and a facing on
/// its neckline.
fn buttoned(name: &str, mm: u8, faced: bool) -> Engine {
    let mut engine = load(name);
    if faced {
        engine.submit(Command::Edit {
            edit: Edit::SetFacing {
                curve: NECK,
                mm: Some(60.0),
            },
            gesture: None,
        });
        settle(&mut engine);
    }
    set_buttons(&mut engine, mm);
    engine
}

fn print(engine: &mut Engine, paper: Paper, sizes: &[u32], name: &str) -> Pdf {
    engine.submit(Command::CheckSizes {});
    settle(engine);
    engine.submit(Command::ExportPdf {
        paper,
        title: None,
        sizes: Box::new(sizes.to_vec()),
    });
    engine.process();
    let pdf = engine.take_export();
    let why = engine.write_update_json().unwrap_or_default();
    assert!(pdf.starts_with(b"%PDF-"), "no PDF of {name}: {why}");
    if let Some(dir) = std::env::var_os("MOU_LAP_OUT") {
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir).expect("a directory");
        std::fs::write(dir.join(format!("{name}.pdf")), &pdf).expect("written");
    }
    pdf_read::read(&pdf)
}

/// The cover, and the sheets.
fn parts(pdf: &Pdf) -> (String, &[Page]) {
    let sheet = |t: &String| t.contains(" \u{B7} foglio ");
    let first = pdf.pages.iter().position(|p| p.texts.iter().any(sheet));
    let (cover, sheets) = pdf.pages.split_at(first.expect("a sheet"));
    let said: Vec<String> = cover.iter().flat_map(|p| p.texts.clone()).collect();
    (said.join(" "), sheets)
}

fn in_order(text: &str, words: &[&str], what: &str) {
    let mut from = 0;
    for w in words {
        let at = text[from..].find(w);
        from += at.unwrap_or_else(|| panic!("{what}: {w:?} not in order in {text}"));
    }
}

fn check(engine: &Engine, pdf: &Pdf, what: &str) {
    let laps = engine.scene().pattern.laps();
    let (cover, sheets) = parts(pdf);
    let said: Vec<String> = sheets.iter().flat_map(|p| p.texts.clone()).collect();
    let said = said.join(" ");
    for word in ["CENTRO DAVANTI", "sormonta 1,5 cm", "+ 2 in tela adesiva"] {
        assert!(said.contains(word), "{what}: {word:?} not in {said}");
    }
    // The centre back may well be open.
    let mut centres = said.split("CENTRO DAVANTI").skip(1);
    assert!(centres.all(|t| t.contains("bottoni")), "{what}: {said}");
    assert!(
        !cover.contains("centro davanti resta aperto"),
        "{what}: {cover}"
    );
    let count: usize = laps.held().map(|l| l.buttons.len()).sum();
    let count = format!("{count} bottoni da 12 mm");
    in_order(
        &cover,
        &[
            "Paramontura davanti",
            "+ 2 in tela adesiva",
            "chiude al centro davanti",
            &count,
            "stira la tela adesiva",
            "bordo dei bottoni",
            "Rifila a 5 mm",
            "Fai le asole sul lato destro",
            "Cuci i bottoni sul lato sinistro",
        ],
        what,
    );
}

#[test]
fn a_garment_of_one_size() {
    for (name, faced) in [
        ("corpetto-piega", true),
        ("corpetto-piega", false),
        ("abito", true),
    ] {
        let mut engine = buttoned(name, 12, faced);
        for (paper, tag) in PAPERS {
            let with = if faced { "paramontura" } else { "sbieco" };
            let what = format!("{name}-{with}-44-{tag}");
            let pdf = print(&mut engine, paper, &[], &what);
            check(&engine, &pdf, &what);
            let (cover, _) = parts(&pdf);
            let one = "in un pezzo solo";
            assert_eq!(cover.contains(one), faced, "{what}: {cover}");
        }
    }
}

/// The two fronts of the dress have one row of buttons, over the waist.
#[test]
fn a_row_on_two_pieces_has_its_places_at_every_size() {
    let mut engine = buttoned("abito", 12, true);
    for (paper, tag) in PAPERS {
        for (sizes, of) in [(&[][..], "44"), (&SIZES[..], "38-54")] {
            let what = format!("abito-paramontura-{of}-{tag}");
            let pdf = print(&mut engine, paper, sizes, &what);
            let (cover, _) = parts(&pdf);
            in_order(
                &cover,
                &[
                    "bottoni da 12 mm",
                    "dal bordo finito in alto",
                    "a capo cucito",
                    "le paramonture dei bottoni",
                    "Quella Q \u{E8} in un pezzo solo con la paramontura P",
                ],
                &what,
            );
            assert!(!cover.contains("Quella R"), "{what}: {cover}");
            assert!(!cover.contains("a distanza uguale"), "{what}: {cover}");
        }
    }
}

/// The centre front of the second buttoned piece, the skirt, as `kind`.
fn skirt(engine: &mut Engine, kind: CentreKind) {
    let curve = CurveId::CENTRE_FRONT;
    let scene = &engine.scene().pattern;
    let of = scene.laps().laps()[1].piece as usize;
    let piece = scene.seam_pieces().nth(of).expect("a piece");
    engine.submit(Command::Edit {
        edit: Edit::SetEdgeCentre {
            edge: EdgeKey { piece, curve },
            kind: Some(kind),
        },
        gesture: None,
    });
    settle(engine);
}

/// Buttons to the waist, the skirt sewn or on the fold: the ends of the fronts are caught in the
/// seam of the waist, and so their facings are sewn on before it.
#[test]
fn buttons_to_the_waist_are_caught_in_its_seam() {
    for (kind, tag) in [(CentreKind::Seam, "cucita"), (CentreKind::Fold, "piega")] {
        let mut engine = buttoned("abito", 12, true);
        skirt(&mut engine, kind);
        assert_eq!(engine.scene().pattern.laps().held().count(), 1);
        let what = format!("abito-vita-{tag}-44-a0");
        let pdf = print(&mut engine, Paper::A0, &[], &what);
        let (cover, sheets) = parts(&pdf);
        let said: Vec<&str> = sheets
            .iter()
            .flat_map(|p| &p.texts)
            .map(String::as_str)
            .collect();
        let said = said.join(" ");
        let at = said.find("si prende nella cucitura ").expect("caught");
        let letter = &said["si prende nella cucitura ".len() + at..][..1];
        let sewn = format!("Cuci {letter} con {letter}");
        in_order(
            &cover,
            &[
                "Prepara le paramonture",
                "Rivolta le paramonture",
                "sovrapponi i due lati",
                "Imbastiscili",
                &format!("nella cucitura {letter}"),
                &sewn,
                "Fai l'orlo",
                "Fai le asole",
            ],
            &what,
        );
        assert_eq!(cover.matches(&sewn).count(), 1, "{what}: {cover}");
        assert!(!cover.contains("ancora sul dritto"), "{what}: {cover}");
    }
}

/// Buttons on the bodice and the skirt left open, or the other way round: the garment opens down to
/// the hem, so nothing is sewn at the waist one over the other, and the cover says what to do.
#[test]
fn buttons_beside_an_open_centre_are_refused_with_the_reason() {
    for piece in [0, 2] {
        let mut engine = buttoned("abito", 12, false);
        engine.submit(Command::Edit {
            edit: Edit::SetEdgeCentre {
                edge: EdgeKey {
                    piece: PieceId(piece),
                    curve: CurveId::CENTRE_FRONT,
                },
                kind: Some(CentreKind::Open),
            },
            gesture: None,
        });
        settle(&mut engine);
        let what = format!("abito-aperto-{piece}-44-a0");
        let pdf = print(&mut engine, Paper::A0, &[], &what);
        let (cover, _) = parts(&pdf);
        assert!(
            cover.contains("mancano i bottoni che hai chiesto al centro davanti"),
            "{cover}"
        );
        assert!(
            cover.contains("Oltre la cucitura dove finiscono"),
            "{cover}"
        );
        for wrong in ["come un pezzo solo", "Imbastiscili", "Fai le asole"] {
            assert!(!cover.contains(wrong), "{what}: {wrong}: {cover}");
        }
    }
}

/// The steps beside the table and those of the PDF are the same, in the same order: with a row of
/// buttons down to the hem, and with one the seam of the waist takes, which is sewn after all others.
#[test]
fn the_table_and_the_pdf_sew_in_the_same_order() {
    use mou_core::SewingStepKind::{Close, Dart, Gathered, Seam};
    for (caught, faced) in [(false, true), (true, false), (true, true)] {
        let mut engine = buttoned("abito", 12, faced);
        if caught {
            skirt(&mut engine, CentreKind::Seam);
        }
        let what = format!("abito-ordine-{caught}-{faced}");
        let steps = engine.scene().pattern.view().sewing.clone();
        let sewn = steps
            .iter()
            .filter(|s| matches!(s.kind, Seam | Gathered | Close));
        let table: Vec<u32> = sewn.flat_map(|s| s.label..s.label + s.count).collect();
        assert!(table.len() > 5, "{what}: {steps:?}");
        let pdf = print(&mut engine, Paper::A0, &[], &what);
        let (cover, _) = parts(&pdf);
        let from = cover.find("1. Chiud").expect("the steps");
        let said = &cover[from..];
        let mut at: Vec<(usize, u32)> = Vec::new();
        for &label in &table {
            let letter = char::from(b'A' + u8::try_from(label).expect("a letter"));
            let words = format!("{letter} con {letter}");
            at.push((
                said.find(&words)
                    .unwrap_or_else(|| panic!("{what}: {words}: {said}")),
                label,
            ));
        }
        at.sort_unstable();
        let printed: Vec<u32> = at.iter().map(|(_, label)| *label).collect();
        assert_eq!(table, printed, "{what}: {said}");
        // The seam of the waist, last but for the hem; all that is finished before it, is.
        if caught {
            let laps = engine.scene().pattern.laps().laps();
            let waist = laps[0].caught[1].expect("the waist takes it");
            let last = steps
                .iter()
                .rposition(|s| matches!(s.kind, Seam | Gathered | Close));
            let last = last.expect("a seam");
            let of = steps[last].label..steps[last].label + steps[last].count;
            assert!(of.contains(&waist), "{what}: {steps:?}");
            let after = steps[last + 1..].iter().map(|s| s.kind);
            assert!(
                after
                    .clone()
                    .all(|k| k != mou_core::SewingStepKind::Facing && k != Dart)
            );
        }
    }
}

/// Buttons before and behind: the last steps say both.
#[test]
fn both_centres_are_in_the_last_steps() {
    let mut engine = buttoned("corpetto-piega", 12, false);
    engine.submit(Command::SetButtons {
        curve: CurveId::CENTRE_BACK,
        mm: Some(22),
        gesture: GestureId(3),
    });
    settle(&mut engine);
    assert_eq!(engine.scene().pattern.laps().held().count(), 2);
    let what = "corpetto-due-centri-44-a0";
    let pdf = print(&mut engine, Paper::A0, &[], what);
    let (cover, _) = parts(&pdf);
    in_order(
        &cover,
        &[
            "chiude al centro davanti",
            "chiude al centro dietro",
            "Fai le asole",
            "lunghe 15 mm al centro davanti e lunghe 25 mm al centro dietro",
            "Cuci i bottoni",
            "Al davanti e al dietro",
        ],
        what,
    );
}

/// A band at a buttoned centre goes past it at both ends, and is buttoned with the rest.
#[test]
fn a_waistband_is_buttoned_with_the_garment() {
    let mut engine = load("gonna-guidata");
    engine.submit(Command::Edit {
        edit: Edit::SetBand {
            curve: NECK,
            mm: Some(40.0),
        },
        gesture: None,
    });
    settle(&mut engine);
    set_buttons(&mut engine, 15);
    for (paper, tag) in PAPERS {
        for (sizes, of) in [(&[][..], "44"), (&SIZES[..], "38-54")] {
            let what = format!("gonna-cinturino-{of}-{tag}");
            let pdf = print(&mut engine, paper, sizes, &what);
            let (cover, sheets) = parts(&pdf);
            in_order(
                &cover,
                &[
                    "a ogni estremit\u{E0}",
                    "un altro bottone",
                    "dalla cucitura del cinturino",
                    "Dove arriva il cinturino",
                    "Prepara il cinturino",
                    "Fai le asole",
                    "Fanne una anche sul cinturino",
                    "quello del cinturino",
                ],
                &what,
            );
            for wrong in ["la sormonta va sotto", "un gancio"] {
                assert!(!cover.contains(wrong), "{what}: {wrong:?} in {cover}");
            }
            let mut said = sheets.iter().flat_map(|p| &p.texts);
            assert!(said.any(|t| t.contains("sotto il cinturino")), "{what}");
            let mut said = sheets.iter().flat_map(|p| &p.texts);
            assert!(!said.any(|t| t.contains("ormonta 3 cm")), "{what}");
        }
    }
}

#[test]
fn every_size_on_the_same_sheets() {
    let mut engine = buttoned("corpetto-piega", 12, true);
    for (paper, tag) in PAPERS {
        let what = format!("corpetto-piega-paramontura-38-54-{tag}");
        let pdf = print(&mut engine, paper, &SIZES, &what);
        let (cover, sheets) = parts(&pdf);
        in_order(
            &cover,
            &[
                "ti servono",
                "bottoni da 12 mm",
                "disegnati per la taglia 54",
            ],
            &what,
        );
        assert!(cover.contains("alle altezze della tua taglia"), "{cover}");
        assert!(
            cover.contains("la linea del centro è a 2,5 cm dal bordo tagliato"),
            "{cover}"
        );
        let mut said = sheets.iter().flat_map(|p| &p.texts);
        assert!(said.any(|t| t.contains("sormonta")), "{what}");
    }
}

/// A zip in the left shoulder opens the neckline there: the facing of the front, cut in one with
/// that of the buttons, is turned back beside it on the left and sewn on the right, as that of the
/// back.
#[test]
fn a_zip_in_the_shoulder_turns_back_the_facing_glued_to_that_of_the_buttons() {
    const SHOULDER: CurveId = CurveId(1);
    let mut engine = load("corpetto-piega");
    engine.submit(Command::SetZip {
        curve: SHOULDER,
        on: true,
        gesture: GestureId(3),
    });
    settle(&mut engine);
    let closures = &engine.scene().pattern.view().closures;
    assert!(closures[0].problem.is_none(), "{closures:?}");
    engine.submit(Command::Edit {
        edit: Edit::SetFacing {
            curve: NECK,
            mm: Some(60.0),
        },
        gesture: None,
    });
    settle(&mut engine);
    set_buttons(&mut engine, 12);
    for (paper, tag) in PAPERS {
        for (sizes, of) in [(&[][..], "44"), (&SIZES[..], "38-54")] {
            let what = format!("corpetto-cerniera-spalla-{of}-{tag}");
            let pdf = print(&mut engine, paper, sizes, &what);
            let (cover, sheets) = parts(&pdf);
            let said = sheets.iter().flat_map(|p| &p.texts);
            let turned = said.filter(|t| t.contains("a sinistra ripiega 1,5 cm"));
            // The front and the back; the words may go on on a second line.
            let texts: Vec<_> = sheets.iter().flat_map(|p| &p.texts).collect();
            assert!(turned.count() >= 2, "{what}: {texts:?}");
            assert!(
                cover.contains("si intende di chi indossa il capo"),
                "{cover}"
            );
            assert!(cover.contains("ripiega"), "{cover}");
        }
    }
}

/// Without a waistband of its own a waist has a strip in words: it goes to the edge of the laps at
/// both ends, whatever the buttons, and the facing of the front stops under it.
#[test]
fn the_strip_of_a_waist_goes_to_the_edge_of_the_laps() {
    for (mm, lap) in [(12, 15.0), (22, 22.0), (30, 30.0)] {
        let mut engine = load("gonna-guidata");
        set_buttons(&mut engine, mm);
        let finish = engine.scene().pattern.entry().expect("an entry").finish;
        let waist = finish.iter().flatten().next().expect("a waist");
        assert_eq!(waist.at, mou_core::scene::entry::Place::Waist);
        let long = ((waist.mm + 2.0 * lap + 20.0 - 0.5) / 10.0).ceil();
        let what = format!("gonna-striscia-{mm}");
        let pdf = print(&mut engine, Paper::A0, &[], &what);
        let (cover, sheets) = parts(&pdf);
        let lap = format!("{}", lap / 10.0).replace('.', ",");
        let words = format!(
            "lunga {long} cm, compresi {lap} cm di sormonta a ogni estremit\u{E0} e i margini"
        );
        in_order(
            &cover,
            &["dalla cucitura del cinturino", "Dove arriva il cinturino"],
            &what,
        );
        assert!(cover.contains(&words), "{what}: {words:?} in {cover}");
        assert!(cover.contains("anche sul cinturino"), "{what}: {cover}");
        assert!(!cover.contains("In alto cuci la paramontura"), "{what}");
        assert!(!cover.contains("passa sopra i bottoni"), "{what}");
        let said: Vec<&str> = (sheets.iter().flat_map(|p| &p.texts))
            .map(String::as_str)
            .collect();
        let said = said.join(" ");
        assert!(said.contains("sotto il cinturino"), "{what}: {said}");
        assert!(!said.contains("cuci al bordo del capo"), "{what}: {said}");
    }
}

/// Buttoned in front and behind, a waistband opens at one of the two centres: at the other the two
/// sides are one over the other before it is sewn.
#[test]
fn a_waistband_goes_over_the_other_buttoned_centre() {
    for band in [true, false] {
        let mut engine = load("gonna-guidata");
        if band {
            engine.submit(Command::Edit {
                edit: Edit::SetBand {
                    curve: NECK,
                    mm: Some(40.0),
                },
                gesture: None,
            });
        }
        set_buttons(&mut engine, 15);
        engine.submit(Command::SetButtons {
            curve: CurveId::CENTRE_BACK,
            mm: Some(15),
            gesture: GestureId(3),
        });
        settle(&mut engine);
        let laps = engine.scene().pattern.laps();
        assert_eq!(laps.held().count(), 2, "{:?}", laps.laps());
        for (sizes, of) in [(&[][..], "44"), (&[42, 44, 46][..], "42-46")] {
            let what = format!("gonna-due-centri-{band}-{of}");
            let pdf = print(&mut engine, Paper::A4, sizes, &what);
            let (cover, _) = parts(&pdf);
            assert_eq!(
                cover.matches("passa sopra i bottoni").count(),
                1,
                "{what}: {cover}"
            );
            if band {
                let opens = engine.scene().pattern.bands().bands()[0].opening;
                let front = opens.expect("it opens").start.curve == CurveId::CENTRE_FRONT;
                let other = if front { "dietro" } else { "davanti" };
                let step = format!("Al centro {other} il cinturino passa sopra");
                in_order(
                    &cover,
                    &["Rivolta", &step, "Prepara il cinturino", "Fai le asole"],
                    &what,
                );
            }
        }
    }
}

/// Buttons to the waist, and a zip down the side from the armhole across it: the zip is put in
/// after the seam of the waist, so the facing of the armhole, which ends at the tape, comes after
/// the zip, and that of the neckline with that of the buttons before the waist.
#[test]
fn a_facing_that_ends_at_a_zip_is_sewn_on_once_the_zip_is_in() {
    use mou_core::SewingStepKind::{Facing, Lap, Zip};
    const ARMHOLE: CurveId = CurveId(2);
    let mut engine = load("abito");
    let edit = |engine: &mut Engine, edit| {
        engine.submit(Command::Edit {
            edit,
            gesture: None,
        });
        settle(engine);
    };
    for (curve, mm) in [(CurveId(3), None), (CurveId(14), Some(150.0))] {
        let closure = Some(Closure {
            from: ClosureFrom::Start,
            mm,
            kind: ClosureKind::Zip,
        });
        edit(&mut engine, Edit::SetClosure { curve, closure });
    }
    for curve in [NECK, ARMHOLE] {
        let mm = Some(60.0);
        edit(&mut engine, Edit::SetFacing { curve, mm });
    }
    set_buttons(&mut engine, 12);
    skirt(&mut engine, CentreKind::Seam);
    let view = engine.scene().pattern.view();
    assert!(
        view.closures.iter().all(|c| c.problem.is_none()),
        "{:?}",
        view.closures
    );
    let label = |curve| {
        view.facings
            .iter()
            .find(|f| f.curve == curve)
            .expect("held")
            .label
    };
    let (neck, arm) = (label(NECK), label(ARMHOLE));
    let caught = engine.scene().pattern.laps().laps()[0].caught[1].expect("caught");
    let at = |is: &dyn Fn(&mou_core::SewingStepView) -> bool| {
        view.sewing.iter().position(is).expect("a step")
    };
    let table = [
        at(&|s| s.kind == Lap),
        at(&|s| s.kind == Facing && s.label == neck),
        at(&|s| s.kind != Facing && (s.label..s.label + s.count).contains(&caught)),
        at(&|s| s.kind == Zip),
        at(&|s| s.kind == Facing && s.label == arm),
    ];
    assert!(table.is_sorted(), "{table:?} {:?}", view.sewing);
    let letter = |label: u32| char::from(b'A' + u8::try_from(label).expect("a letter"));
    let pair = |label| format!("Cuci {0} con {0}", letter(label));
    let steps = [
        format!("Prepara le paramonture {}", letter(neck)),
        pair(neck),
        "sovrapponi i due lati".to_owned(),
        pair(caught),
        "Metti la cerniera".to_owned(),
        format!("Prepara la paramontura {}", letter(arm)),
        "Prima apri la cerniera".to_owned(),
        "sul nastro".to_owned(),
        "Fai l'orlo".to_owned(),
    ];
    for (sizes, of) in [(&[][..], "44"), (&SIZES[..], "38-54")] {
        let what = format!("abito-vita-cerniera-fianco-{of}");
        let pdf = print(&mut engine, Paper::A0, sizes, &what);
        let (cover, _) = parts(&pdf);
        let steps: Vec<&str> = steps.iter().map(String::as_str).collect();
        in_order(&cover, &steps, &what);
    }
}

/// Buttons to the waist and a zip behind across it, which is put in before the seam that takes the
/// buttons: the facing of the neckline, in one piece with theirs, finds the tape there. With one
/// more down the side, put in after that seam, its end at the tape is left for last.
#[test]
fn the_facing_glued_to_that_of_the_buttons_meets_the_tape() {
    for side in [false, true] {
        let mut engine = load("abito");
        let edit = |engine: &mut Engine, edit| {
            engine.submit(Command::Edit {
                edit,
                gesture: None,
            });
            settle(engine);
        };
        let zips = [
            (CurveId::CENTRE_BACK, Some(500.0)),
            (CurveId(3), None),
            (CurveId(14), Some(150.0)),
        ];
        for &(curve, mm) in &zips[..if side { 3 } else { 1 }] {
            let closure = Some(Closure {
                from: ClosureFrom::Start,
                mm,
                kind: ClosureKind::Zip,
            });
            edit(&mut engine, Edit::SetClosure { curve, closure });
        }
        let facing = Edit::SetFacing {
            curve: NECK,
            mm: Some(60.0),
        };
        edit(&mut engine, facing);
        set_buttons(&mut engine, 12);
        skirt(&mut engine, CentreKind::Seam);
        let closures = &engine.scene().pattern.view().closures;
        assert!(closures.iter().all(|c| c.problem.is_none()), "{closures:?}");
        let what = format!("abito-vita-cerniera-dietro-{side}");
        let pdf = print(&mut engine, Paper::A0, &[], &what);
        let (cover, _) = parts(&pdf);
        let steps: &[&str] = if side {
            &[
                "Metti la cerniera",
                "Prepara le paramonture",
                "lascia libera la fine",
                "sovrapponi i due lati",
                "Metti la cerniera",
                "Apri la cerniera e cuci a mano sul nastro",
                "Fai l'orlo",
            ]
        } else {
            &[
                "Metti la cerniera",
                "Prepara le paramonture",
                "sul nastro",
                "sovrapponi i due lati",
                "Fai l'orlo",
            ]
        };
        in_order(&cover, steps, &what);
        assert_eq!(cover.contains("lascia libera la fine"), side, "{cover}");
    }
}
