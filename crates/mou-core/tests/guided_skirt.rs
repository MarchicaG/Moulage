//! The guided skirt (M5-T03, D106): the skirt the guide of the first start leads to, made only
//! of the steps the guide can ask ([`make_golden::GUIDED_STEPS`]: "Ricalca" on the waist, the
//! hip line and the side, a tap on each of the two zones, the hem dragged down, the centre back
//! made a seam), must be sewn at **every** size of the table, 38 to 54:
//!
//! - every seam has its two sides, as sewn, within 1 mm of each other;
//! - no piece has a warning (`tight`, "serve una pince", `flipped`, `overlap`, `edgeOff`,
//!   `failed`) or a refusal, and the preview of the print, on A4 and on A0, is neither blocked
//!   nor warns (`tight`, `edgeOff`, `seamOff`); the notes (`snug`, `loose`) are printed;
//! - the PDF is exported;
//! - the centre back is left open above the hips to put it on (D116): the order of sewing says
//!   how much, the mark of the opening (a circle, not a notch) shows where the sewing stops.
//!
//! `tests/golden/gonna-guidata/project.json` is what [`make_golden::build_guided`] writes, to
//! the byte, and opened as the UI opens it is the same garment.

#[path = "common/lang.rs"]
mod lang;
#[allow(dead_code)]
#[path = "../examples/make_golden.rs"]
mod make_golden;
#[path = "common/pdf_read.rs"]
mod pdf_read;

use make_golden::{
    GUIDED_GOLDEN_DIR, GUIDED_STEPS, GuidedStep, document_json, golden_dir, guided_engine,
};
use mou_core::{
    Command, Engine, Event, FlattenIssueKind, GestureId, Mode, Paper, PatternView, PrintWarning,
    UiUpdate,
};

/// The sizes of the table.
const ALL_SIZES: [u32; 9] = [38, 40, 42, 44, 46, 48, 50, 52, 54];
/// A seam whose sides differ by this much or more cannot be sewn, mm.
const SEAM_TOL_MM: f64 = 1.0;

fn full(engine: &mut Engine) -> UiUpdate {
    engine.mark_all_dirty();
    engine.process();
    let json = engine
        .write_update_json()
        .expect("a full update")
        .to_owned();
    serde_json::from_str(&json).expect("an update")
}

fn settle(engine: &mut Engine) {
    assert!(
        engine.settle() < mou_core::SETTLE_MAX_UPDATES,
        "the pattern never settles"
    );
}

/// What the garment is at one size.
#[derive(Debug, Default)]
struct Found {
    pieces: usize,
    seams: usize,
    worst_seam_mm: f64,
    /// Highest `tightPct` of a piece, %.
    tight_pct: f32,
    notes: Vec<String>,
    sheets_a4: usize,
    sheets_a0: usize,
    /// How much of the centre back stays open, mm.
    open_mm: f64,
}

/// The print on `paper`: the sheets; what blocks or warns goes to `bad`.
fn print(engine: &mut Engine, paper: Paper, what: &str, bad: &mut Vec<String>) -> usize {
    engine.submit(Command::PreviewPrint {
        paper: Some(paper),
        sizes: Box::default(),
    });
    settle(engine);
    let pages = full(engine)
        .pattern
        .and_then(|p| p.pages)
        .expect("the preview");
    if let Some(why) = pages.blocked {
        bad.push(format!("{what} {paper:?}: print blocked: {why:?}"));
    }
    for w in &pages.warnings {
        if !matches!(w, PrintWarning::Snug { .. } | PrintWarning::Loose { .. }) {
            bad.push(format!("{what} {paper:?}: print warns: {w:?}"));
        }
    }
    lang::italian(engine);
    engine.submit(Command::ExportPdf {
        paper,
        title: None,
        sizes: Box::default(),
    });
    engine.process();
    let bytes = engine.take_export();
    let open_cm = engine
        .scene()
        .pattern
        .openings()
        .iter()
        .find(|o| !o.whole)
        .map(|o| (o.open_mm / 10.0).round());
    // The cover: the pages before the first sheet.
    let sheet = |t: &String| t.contains(" \u{B7} foglio ");
    let read = pdf_read::read(&bytes).pages;
    let cover = read.iter().take_while(|p| !p.texts.iter().any(sheet));
    let cover: Vec<&str> = cover
        .flat_map(|p| p.texts.iter().map(String::as_str))
        .collect();
    let cover = Some(cover.join(" "));
    let said = open_cm.map(|cm| {
        format!(
            "Unisci le due metà: cuci B con B dal basso fino al cerchietto con scritto \
             «apertura» (a {cm} cm dalla cima di questa cucitura). Più su il centro dietro resta \
             aperto per infilare il capo: lì va la cerniera."
        )
    });
    if bytes.starts_with(b"%PDF-") && !cover.zip(said).is_some_and(|(c, s)| c.contains(&s)) {
        bad.push(format!(
            "{what} {paper:?}: the cover does not say the opening"
        ));
    }
    if !bytes.starts_with(b"%PDF-") {
        let event = engine
            .write_update_json()
            .map(str::to_owned)
            .and_then(|j| serde_json::from_str::<UiUpdate>(&j).ok())
            .and_then(|u| {
                u.events
                    .into_iter()
                    .find(|e| matches!(e, Event::CommandRejected { .. }))
            });
        bad.push(format!("{what} {paper:?}: no PDF ({event:?})"));
    }
    pages.sheets.len()
}

/// The garment of `engine` at `size`, checked; what is wrong goes to `bad`.
fn check(engine: &mut Engine, size: u32, bad: &mut Vec<String>) -> Found {
    let what = format!("{GUIDED_GOLDEN_DIR} {size}");
    engine.submit(Command::ApplySize {
        size,
        gesture: GestureId(500 + size),
    });
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    settle(engine);
    let view: PatternView = full(engine).pattern.expect("the table");
    let mut found = Found {
        pieces: view.pieces.len(),
        seams: view.seams.len(),
        ..Found::default()
    };
    if view.pieces.len() != 2 {
        bad.push(format!("{what}: {} pieces, not 2", view.pieces.len()));
    }
    for p in &view.pieces {
        found.tight_pct = found.tight_pct.max(p.tight_pct);
        match p.issue {
            None => {}
            Some(k @ (FlattenIssueKind::Snug | FlattenIssueKind::Loose)) => {
                found
                    .notes
                    .push(format!("piece {} {k:?} {:.1}%", p.id.0, p.tight_pct));
            }
            Some(k) => bad.push(format!(
                "{what}: piece {}: warning {k:?} (tight {:.1}%, loose {:.1}%)",
                p.id.0, p.tight_pct, p.loose_pct
            )),
        }
        if let Some(r) = p.refused {
            bad.push(format!("{what}: piece {}: refused {r:?}", p.id.0));
        }
    }
    // The centre back, the one seam that joins the halves: sewn from the hem up to the hips.
    let opening: Vec<_> = view
        .sewing
        .iter()
        .filter(|s| s.kind == mou_core::SewingStepKind::Close)
        .map(|s| s.opening)
        .collect();
    match opening.as_slice() {
        [Some(o)]
            if o.back
                && !o.whole
                && (150.0..300.0).contains(&o.open_mm)
                && (o.open_mm - o.total_mm).abs() < 1e-9 =>
        {
            found.open_mm = o.open_mm;
        }
        _ => bad.push(format!("{what}: the opening {opening:?}")),
    }
    let pattern = &engine.scene().pattern;
    let drawn: usize = pattern
        .seam_pieces()
        .map(|id| pattern.notches(id).map_or(0, <[_]>::len))
        .sum();
    let marks = pattern
        .openings()
        .iter()
        .filter(|o| o.mark.is_some())
        .count();
    if drawn != pattern.seams().notches.len() || marks != 1 {
        bad.push(format!(
            "{what}: {drawn} notches drawn, {marks} marks of the opening"
        ));
    }
    for seam in &view.seams {
        let diff = seam.sewn_mm[1] - seam.sewn_mm[0];
        if diff.is_nan() || diff.abs() >= SEAM_TOL_MM {
            bad.push(format!(
                "{what}: seam {}: sides {:.3} / {:.3} mm, differ by {diff:.3}",
                seam.label, seam.sewn_mm[0], seam.sewn_mm[1]
            ));
        }
        if diff.is_finite() {
            found.worst_seam_mm = found.worst_seam_mm.max(diff.abs());
        }
    }
    found.sheets_a4 = print(engine, Paper::A4, &what, bad);
    found.sheets_a0 = print(engine, Paper::A0, &what, bad);
    println!(
        "{what}: {} pieces, {} seams, worst seam {:.3} mm, tight {:.1}%, notes {:?}, A4 {} A0 {}, open {:.0} mm",
        found.pieces,
        found.seams,
        found.worst_seam_mm,
        found.tight_pct,
        found.notes,
        found.sheets_a4,
        found.sheets_a0,
        found.open_mm
    );
    found
}

/// The steps of the guide make a skirt that is sewn and printed at every size, with no warning.
#[test]
fn the_guided_skirt_is_sewn_at_every_size() {
    let mut engine = guided_engine();
    let mut bad = Vec::new();
    let mut worst = 0.0f64;
    let mut tight = 0.0f32;
    for size in ALL_SIZES {
        let found = check(&mut engine, size, &mut bad);
        worst = worst.max(found.worst_seam_mm);
        tight = tight.max(found.tight_pct);
    }
    println!("GUIDED worst_seam_mm={worst:.3} tight_pct={tight:.1}");
    assert!(bad.is_empty(), "the guided skirt:\n  {}", bad.join("\n  "));
}

/// The file is what the recipe writes, and opened as the UI opens it (`loadDocument`) it is the
/// same garment: the same check at the three sizes of the golden garments.
#[test]
fn the_file_is_what_the_recipe_writes() {
    let engine = guided_engine();
    let path = golden_dir().join(GUIDED_GOLDEN_DIR).join("project.json");
    let file = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    assert!(
        file == document_json(engine.document()),
        "tests/golden/{GUIDED_GOLDEN_DIR}/project.json differs from the recipe; \
         cargo run -p mou-core --release --example make_golden writes it again"
    );
    let mut opened = Engine::new();
    lang::italian(&mut opened);
    opened.submit(Command::LoadDocument { json: file });
    opened.process();
    let mut bad = Vec::new();
    for size in [38, 44, 54] {
        check(&mut opened, size, &mut bad);
    }
    assert!(
        bad.is_empty(),
        "the guided skirt opened:\n  {}",
        bad.join("\n  ")
    );
}

/// The recipe asks only what the guide can: three "Ricalca", two taps on a zone, the hem
/// dragged and one chip of the centre; nothing placed by hand, no name typed, no dart.
#[test]
fn the_recipe_has_seven_gestures() {
    assert_eq!(GUIDED_STEPS.len(), 7);
    let traces = GUIDED_STEPS
        .iter()
        .filter(|s| matches!(s, GuidedStep::Trace(_)))
        .count();
    assert_eq!(traces, 3);
    assert!(
        !GUIDED_STEPS
            .iter()
            .any(|s| matches!(s, GuidedStep::Ease { .. }))
    );
}

/// The guide and the table give the same verdict on the guided skirt at every size (reserve of
/// M5, "Guida e pannello concordi"): the last step of the guide is done (`printable`) exactly
/// when the table has no warning (no piece with a warning or a refusal, no seam that differs),
/// and what the guide says at the end (`snug`) is the note of the table, the piece that pulls
/// most with its `tightPct`, and nothing when no piece has the note.
#[test]
fn the_guide_and_the_table_agree_at_every_size() {
    let mut engine = guided_engine();
    let mut bad = Vec::new();
    let mut said = Vec::new();
    for size in ALL_SIZES {
        engine.submit(Command::ApplySize {
            size,
            gesture: GestureId(700 + size),
        });
        engine.submit(Command::SetMode {
            mode: Mode::Pattern,
        });
        settle(&mut engine);
        let update = full(&mut engine);
        let table = update.pattern.expect("the table");
        let guide = update.guide.expect("the guide");
        let warns = table.pieces.iter().any(|p| {
            p.refused.is_some()
                || p.issue
                    .is_some_and(|k| !matches!(k, FlattenIssueKind::Snug | FlattenIssueKind::Loose))
        }) || table.seams.iter().any(|s| s.diff_mm.is_some());
        if guide.printable == warns {
            bad.push(format!(
                "{size}: the guide says printable {}, the table warns {warns} ({:?})",
                guide.printable, guide.missing
            ));
        }
        let note = table
            .pieces
            .iter()
            .filter(|p| p.issue == Some(FlattenIssueKind::Snug))
            .max_by(|a, b| a.tight_pct.total_cmp(&b.tight_pct))
            .map(|p| mou_core::SnugNote {
                piece: p.id,
                pct: p.tight_pct,
            });
        let note = note.filter(|_| !warns);
        if guide.snug != note {
            bad.push(format!(
                "{size}: the guide says {:?}, the table {note:?}",
                guide.snug
            ));
        }
        said.push(format!(
            "{size}: {}",
            guide
                .snug
                .map_or_else(|| "ok".to_owned(), |n| format!("snug {:.1}%", n.pct))
        ));
    }
    println!("GUIDE {}", said.join(", "));
    assert!(bad.is_empty(), "guide and table:\n  {}", bad.join("\n  "));
}
