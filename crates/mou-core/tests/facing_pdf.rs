//! The facings on the PDF of the pattern (M8, `docs/plans/M8-paramontura.md`, T4), read from the
//! file: every part with its name, how many to cut in fabric and in interfacing, the words at its
//! ends and at the darts whole on their sheet and off every line and every other word; the same
//! letter on the garment and on the facing; the steps after the last seam or zip and before the
//! hem.
//!
//! That a garment without facings keeps its bytes is in `pdf_bytes.rs`.
//!
//! With `MOU_FACING_OUT=<dir>` the PDFs to look at are written there.

#[path = "common/lang.rs"]
mod lang;
#[path = "common/pdf_read.rs"]
mod pdf_read;

use glam::DVec2;
use mou_core::{
    Closure, ClosureFrom, ClosureKind, Command, CurveId, Edit, Engine, GestureId, Mode, Paper,
};
use mou_pattern::facing::FacingEnd;
use mou_pattern::seams::letters;
use pdf_read::{Page, Pdf, Written};

const SIZES: [u32; 9] = [38, 40, 42, 44, 46, 48, 50, 52, 54];
const PAPERS: [(Paper, &str); 2] = [(Paper::A4, "a4"), (Paper::A0, "a0")];

/// A stretch of a line that opens: the line, from which of its ends, how long (`None`: all of it).
type Zip = (CurveId, ClosureFrom, Option<f64>);

/// The garments, each with the zip its facing ends at.
const GARMENTS: [(&str, &[Zip]); 5] = [
    ("corpetto-piega", &[]),
    (
        "gonna-piega",
        &[(CurveId(4), ClosureFrom::Start, Some(200.0))],
    ),
    (
        "abito",
        // Long enough to put it on: this is the one that is sewn for the trial.
        &[(CurveId::CENTRE_BACK, ClosureFrom::Start, Some(500.0))],
    ),
    (
        "pantaloni",
        &[(CurveId(2), ClosureFrom::Start, Some(200.0))],
    ),
    // Every piece is cut once; down the side, over the waist.
    (
        "abito-monospalla",
        &[
            (CurveId(2), ClosureFrom::Start, None),
            (CurveId(14), ClosureFrom::Start, Some(150.0)),
        ],
    ),
];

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

/// A golden garment at the 44 with its zip and a facing on every border that takes one.
fn faced(name: &str, zips: &[Zip]) -> Engine {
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
    for &(curve, from, mm) in zips {
        let closure = Some(Closure {
            from,
            mm,
            kind: ClosureKind::Zip,
        });
        edit(&mut engine, Edit::SetClosure { curve, closure });
    }
    for curve in engine.scene().pattern.view().faceable.clone() {
        let set = |mm| Edit::SetFacing { curve, mm };
        edit(&mut engine, set(Some(60.0)));
        let facings = &engine.scene().pattern.view().facings;
        // A border drawn as two lines has the facing of one of them.
        if facings
            .iter()
            .any(|f| f.curve == curve && f.problem.is_some())
        {
            edit(&mut engine, set(None));
        }
    }
    engine
}

fn print(engine: &mut Engine, paper: Paper, sizes: &[u32], name: &str) -> Pdf {
    engine.submit(Command::ExportPdf {
        paper,
        title: None,
        sizes: Box::new(sizes.to_vec()),
    });
    engine.process();
    let pdf = engine.take_export();
    let why = engine.write_update_json().unwrap_or_default();
    assert!(pdf.starts_with(b"%PDF-"), "no PDF of {name}: {why}");
    if let Some(dir) = std::env::var_os("MOU_FACING_OUT") {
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

/// Whether two convex quadrilaterals have a point in common.
fn meet(a: &[DVec2], b: &[DVec2]) -> bool {
    let parted = |p: &[DVec2], q: &[DVec2]| {
        (0..p.len()).any(|i| {
            let axis = (p[(i + 1) % p.len()] - p[i]).perp();
            let span = |v: &[DVec2]| {
                v.iter().fold((f64::MAX, f64::MIN), |(lo, hi), x| {
                    (lo.min(x.dot(axis)), hi.max(x.dot(axis)))
                })
            };
            let ((a0, a1), (b0, b1)) = (span(p), span(q));
            a1 < b0 || b1 < a0
        })
    };
    !parted(a, b) && !parted(b, a)
}

fn is_ours(w: &Written) -> bool {
    let words = [
        "unisci (",
        "ripiega ",
        "a sinistra ripiega",
        "a destra ",
        "pince",
    ];
    words.iter().any(|s| w.text.starts_with(s))
}

/// The words of the facings: each whole in the printable area of a sheet, off every line and every
/// other word. What they say.
fn check_words(pdf: &Pdf, sheets: &[Page], paper: Paper, nested: bool, what: &str) -> Vec<String> {
    let border = match paper {
        Paper::A4 => mou_pattern::sheet::Paper::A4Tiled,
        Paper::A0 => mou_pattern::sheet::Paper::A0,
    }
    .border_mm();
    let (lo, hi) = (DVec2::splat(border), pdf.paper_mm - DVec2::splat(border));
    let area = [lo, DVec2::new(hi.x, lo.y), hi, DVec2::new(lo.x, hi.y)];
    let mut said = Vec::new();
    for page in sheets {
        for w in page.written.iter().filter(|w| is_ours(w)) {
            let quad = w.corners();
            if !meet(&quad, &area) {
                continue;
            }
            let whole = quad.iter().all(|c| c.cmpge(lo).all() && c.cmple(hi).all());
            assert!(whole, "{what}: {w:?} out of the sheet");
            for other in page.written.iter().filter(|o| *o != w) {
                let clear = !meet(&quad, &other.corners());
                assert!(clear, "{what}: {w:?} on {other:?}");
            }
            // The lines of the other sizes run where they will.
            for path in page.paths.iter().filter(|p| !p.rect && !nested) {
                let clear = !path.pts.windows(2).any(|s| meet(&quad, s));
                assert!(clear, "{what}: {w:?} on a line of {} mm", path.width_mm);
            }
            said.push(w.text.clone());
        }
    }
    said
}

/// The blank left for the names of the facings takes nothing of a cutting line.
fn check_names(sheets: &[Page], what: &str) {
    for page in sheets {
        for (k, name) in page.written.iter().enumerate() {
            if !name.text.starts_with("Paramontura ") {
                continue;
            }
            let block = &page.written[k..k + 5];
            assert!(block[4].text.ends_with("in tela adesiva"), "{what}");
            let all: Vec<DVec2> = block.iter().flat_map(Written::corners).collect();
            let low = all.iter().fold(all[0], |a, b| a.min(*b)) - 1.6;
            let high = all.iter().fold(all[0], |a, b| a.max(*b)) + 1.6;
            let quad = [
                low,
                DVec2::new(high.x, low.y),
                high,
                DVec2::new(low.x, high.y),
            ];
            for path in page.paths.iter().filter(|p| p.is_cut()) {
                let clear = !path.pts.windows(2).any(|s| meet(&quad, s));
                assert!(clear, "{what}: {} {} on the cut", name.text, block[1].text);
            }
        }
    }
}

/// `words` one after the other in `said`.
fn in_order(said: &str, words: &[&str], what: &str) {
    let mut from = 0;
    for word in words {
        let at = said[from..].find(word);
        from += at.unwrap_or_else(|| panic!("{what}: no \"{word}\" after {from} in: {said}"));
    }
}

/// Each end sewn to the next part says the seam of the garment it is at: first the end where the
/// sewn edge of the piece starts, then the other. A part cut once is the mirror image of the
/// garment (right sides together), its ends the other way round.
fn check_ends(engine: &Engine, texts: &[&String], what: &str) {
    let pattern = &engine.scene().pattern;
    let set = pattern.facings();
    for cut in set.parts() {
        let part = &set.facings()[cut.facing as usize].piece.parts[cut.part as usize];
        let mut ends = part.ends;
        if !cut.print().mirrored_pair && cut.cut.fold.is_none() {
            ends.swap(0, 1);
        }
        let label = |end: &FacingEnd| match end {
            FacingEnd::Sewn { seam } => {
                let seam = &pattern.seams().seams[*seam as usize];
                Some(format!("unisci (cucitura {})", letters(seam.label)))
            }
            _ => None,
        };
        let [first, last] = ends.each_ref().map(label);
        let (Some(first), Some(last)) = (first, last) else {
            continue;
        };
        // Those of a piece are written before its name.
        let name = cut.print().name.replace('\u{2013}', "\u{96}");
        let (kind, of) = name.split_once(" \u{96} ").expect("of a piece");
        let at = texts.windows(2).position(|t| t[0] == kind && t[1] == of);
        let before = &texts[..at.expect("its name")];
        let mut said = before.iter().rev().filter(|t| t.starts_with("unisci ("));
        let said = [said.next(), said.next()].map(|t| t.map(|t| t.as_str()));
        let right = [Some(last.as_str()), Some(first.as_str())];
        assert_eq!(said, right, "{what} {name}");
    }
}

/// What every print of `engine` has to say of its facings.
fn check(engine: &Engine, pdf: &Pdf, paper: Paper, nested: bool, what: &str) {
    let (cover, sheets) = parts(pdf);
    let pattern = &engine.scene().pattern;
    let set = pattern.facings();
    assert!(
        set.held().count() > 0,
        "{what}: no facing {:?}",
        pattern.view().facings
    );
    let words = check_words(pdf, sheets, paper, nested, what);
    let texts: Vec<&String> = sheets.iter().flat_map(|p| &p.texts).collect();
    for cut in set.parts() {
        let name = cut.print().name.replace('\u{2013}', "\u{96}");
        assert!(name.starts_with("Paramontura "), "{what}: {name}");
        // On the piece over two lines.
        let (kind, of) = name.split_once(" \u{96} ").expect("of a piece");
        let said = texts.windows(2).any(|t| t[0] == kind && t[1] == of);
        assert!(said, "{what}: no {name}");
        let two = cut.print().mirrored_pair && cut.cut.fold.is_none();
        let once = cover.contains("con il lato della colla in alto");
        let single = !cut.print().mirrored_pair && cut.cut.fold.is_none();
        assert_eq!(once, single, "{what}: {name}");
        let copies = if two {
            "+ 2 in tela adesiva"
        } else {
            "+ 1 in tela adesiva"
        };
        in_order(&cover, &[&format!("{name}: tagliare"), copies], what);
        assert!(texts.iter().any(|t| *t == copies), "{what}: no {copies}");
    }
    if paper == Paper::A0 && !nested {
        check_ends(engine, &texts, what);
    }
    for facing in set.held() {
        // On the garment and on the facing: the pieces are whole on the one sheet of the A0.
        let letter = letters(facing.label).to_string();
        let on = facing.sewn_edges().count() + facing.piece.parts.len();
        if paper == Paper::A0 {
            let found = texts.iter().filter(|t| ***t == letter).count();
            assert_eq!(found, on, "{what}: letter {letter}");
        }
        for (k, part) in facing.piece.parts.iter().enumerate() {
            if part.ends.contains(&FacingEnd::Turned) {
                assert!(words.iter().any(|w| w.contains("ripiega 1,5 cm")), "{what}");
            }
            if !facing.piece.darts_of(k).is_empty() {
                assert!(words.iter().any(|w| w == "pince"), "{what}");
            }
        }
        in_order(&cover, &[&format!("Cuci {letter} con {letter}")[5..]], what);
    }
    in_order(
        &cover,
        &[
            "di tela adesiva alta 90 cm, quella leggera",
            "stira la tela adesiva",
            "zigzag",
            "dritto contro dritto, le sue cuciture",
            "Rifila a 5 mm",
            "sottopunto",
            "a 2 mm",
            "Rivolta ",
            "Fai l'orlo.",
        ],
        what,
    );
    // Nothing of the garment is sewn once the facing is on.
    let (before, after) = cover.split_once("stira la tela adesiva").expect("the step");
    let steps = after.split("Fai l'orlo.").next().unwrap_or_default();
    assert!(!steps.contains("Metti la cerniera"), "{what}: {after}");
    let zip = !pattern.view().closures.is_empty();
    assert_eq!(before.contains("Metti la cerniera"), zip, "{what}");
    assert_eq!(steps.contains("sul nastro"), zip, "{what}: {steps}");
}

#[test]
fn a_garment_of_one_size() {
    for (name, zip) in GARMENTS {
        let mut engine = faced(name, zip);
        for (paper, tag) in PAPERS {
            let what = format!("{name}-44-{tag}");
            let pdf = print(&mut engine, paper, &[], &what);
            check(&engine, &pdf, paper, false, &what);
            check_names(parts(&pdf).1, &what);
        }
    }
}

#[test]
fn every_size_on_the_same_sheets() {
    for (name, zip) in GARMENTS {
        let mut engine = faced(name, zip);
        for (paper, tag) in PAPERS {
            let what = format!("{name}-38-54-{tag}");
            let pdf = print(&mut engine, paper, &SIZES, &what);
            check(&engine, &pdf, paper, true, &what);
            let (cover, _) = parts(&pdf);
            in_order(
                &cover,
                &["il bordo \u{E8} lungo", "per la 54", "per la 38"],
                &what,
            );
        }
    }
}

/// The zip of the trousers, from below, gets to the waist at the 44 alone: the ends of the facing
/// are turned back at that size and sewn at the others, on the piece and in the steps.
#[test]
fn an_end_open_at_one_size_alone() {
    let mut engine = faced("pantaloni", &[(CurveId(2), ClosureFrom::End, Some(180.0))]);
    for (paper, tag) in PAPERS {
        let what = format!("pantaloni-dal-basso-38-44-54-{tag}");
        let pdf = print(&mut engine, paper, &[38, 44, 54], &what);
        let (cover, sheets) = parts(&pdf);
        if paper == Paper::A0 {
            let said: Vec<String> = sheets.iter().flat_map(|p| p.texts.clone()).collect();
            let said = said.join(" ");
            for words in [
                "Taglie 38 e 54: unisci (cucitura B)",
                "Taglia 44: a sinistra ripiega",
            ] {
                assert_eq!(said.matches(words).count(), 2, "{what}: {words} in {said}");
            }
        }
        for said in [
            "Taglia 44: dove c'\u{E8} scritto \u{AB}ripiega\u{BB}",
            "Taglia 44: prima apri la cerniera",
            "Taglia 44: alla cerniera piega all'interno",
        ] {
            assert_eq!(cover.matches(said).count(), 1, "{what}: {said} in {cover}");
        }
    }
}

/// An opening without a zip has the last of its border turned in too.
#[test]
fn an_opening_without_a_zip() {
    let mut engine = faced("corpetto-piega", &[]);
    let pdf = print(&mut engine, Paper::A4, &[], "corpetto-piega-44-a4");
    let (cover, _) = parts(&pdf);
    let said = "All'apertura piega all'interno anche gli ultimi 5 mm del bordo";
    assert!(cover.contains(said), "{cover}");
}
