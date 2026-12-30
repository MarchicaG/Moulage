//! The one-shoulder dress (M6-T01, `tests/golden/abito-monospalla/`): the probe of the M6.
//! The first garment that is not the same on the two sides of the body: the mirror off, the
//! pieces traced whole and cut once, six darts, the skirt opened to a fan.
//!
//! - the file is what the recipe of `examples/make_golden.rs` writes, byte for byte, and says
//!   what the recipe says;
//! - at the nine sizes the dress can be sewn and printed: every seam under 1 mm, no piece
//!   refused, no warning, nothing that stops the print on A4 or on A0; only notes;
//! - the skirt is half a circle because a whole one does not fit a sheet of A0 (R1 of the plan
//!   of the M6, the first fallback): the whole circle is measured here, so that the reason
//!   stays true.

// Settings of the document are compared exactly: they are written, not computed.
#![allow(clippy::float_cmp)]

#[allow(dead_code)]
#[path = "../examples/make_golden.rs"]
mod make_golden;

use make_golden::{
    GOLDEN_SIZE, ONE_SHOULDER, ONE_SHOULDER_BODICE, ONE_SHOULDER_EASE_MM, ONE_SHOULDER_GOLDEN_DIR,
    ONE_SHOULDER_HEM_DROP_MM, ONE_SHOULDER_SKIRT_BACK, ONE_SHOULDER_SKIRT_FRONT, OneShoulder,
    OneShoulderLines, apply_size, build_one_shoulder, build_one_shoulder_with, document_json,
    engine_at_golden_size, golden_dir,
};
use mou_core::{Command, Edit, Engine, FlattenIssueKind, NotPrintable, Paper, SizeState};

/// The sizes of the table: all nine.
const ALL_SIZES: [u32; 9] = [38, 40, 42, 44, 46, 48, 50, 52, 54];
/// A seam whose sides differ by this much or more cannot be sewn, mm (as `golden.rs`).
const SEAM_TOL_MM: f64 = 1.0;
/// The seams of the dress: the shoulder, the two sides of the bodice and of the skirt, the
/// waist piece by piece between its darts, and the two legs of each of the six darts.
const SEAMS: usize = 19;
/// The fan of a piece of the skirt and the turn of the whole skirt against what was asked,
/// degrees. Measured: within 0.01 at every size.
const FAN_TOL_DEG: f64 = 0.05;
/// The stamp of the first change of size of a test; each later one takes the next.
const FIRST_STAMP: u32 = 300;
/// The whole circle the plan asked first, with the hem of the circle skirt of `gonna-ruota`.
const WHOLE_CIRCLE: OneShoulder = OneShoulder {
    wheel_deg: 360.0,
    hem_drop_mm: 500.0,
    ..ONE_SHOULDER
};

fn settle(engine: &mut Engine) {
    assert!(
        engine.settle() < mou_core::SETTLE_MAX_UPDATES,
        "the pattern never settles"
    );
}

/// What stops the print of the dress on `engine` on `paper`, and its sheets. Everything that
/// is not a note goes to `bad`.
fn print(
    engine: &mut Engine,
    paper: Paper,
    what: &str,
    bad: &mut Vec<String>,
) -> (Option<NotPrintable>, usize) {
    engine.submit(Command::PreviewPrint {
        paper: Some(paper),
        sizes: Box::default(),
    });
    settle(engine);
    let pages = engine.scene().pattern.view().pages.clone();
    engine.submit(Command::PreviewPrint {
        paper: None,
        sizes: Box::default(),
    });
    settle(engine);
    let Some(pages) = pages else {
        bad.push(format!("{what} {paper:?}: no preview"));
        return (None, 0);
    };
    for warning in pages.warnings.iter().filter(|w| !w.is_note()) {
        bad.push(format!("{what} {paper:?}: {warning:?}"));
    }
    (pages.blocked, pages.sheets.len())
}

/// Checks the dress on `engine` as it is: it can be sewn, no piece is refused or has a
/// warning, and the skirt turns as `recipe` asks. What fails goes to `bad`.
fn check_sewn(
    engine: &Engine,
    lines: &OneShoulderLines,
    recipe: OneShoulder,
    what: &str,
    bad: &mut Vec<String>,
) {
    let scene = engine.scene();
    let doc = engine.document();
    let state = scene.pattern.print_state(&scene.pieces, &doc.pieces);
    if state != Some(SizeState::Ok) {
        bad.push(format!("{what}: state {state:?}"));
    }
    let view = scene.pattern.view();
    if view.pieces.len() != 2 + recipe.skirt_pieces() {
        bad.push(format!("{what}: {} pieces", view.pieces.len()));
    }
    if view.seams.len() != SEAMS {
        bad.push(format!(
            "{what}: {} seams, expected {SEAMS}",
            view.seams.len()
        ));
    }
    for (k, seam) in view.seams.iter().enumerate() {
        let sewn = seam.sewn_mm[1] - seam.sewn_mm[0];
        let printed = seam.diff_mm.unwrap_or(0.0);
        if sewn.abs() >= SEAM_TOL_MM || printed.abs() >= SEAM_TOL_MM {
            bad.push(format!(
                "{what}: seam {k} differs by {sewn:.3} mm as sewn, {printed:.3} mm printed"
            ));
        }
    }
    let mut fans = 0;
    for piece in &view.pieces {
        let name = doc.pieces.get(piece.id).map_or("?", |p| p.name);
        if let Some(refused) = piece.refused {
            bad.push(format!("{what} {name}: refused, {refused:?}"));
        }
        match piece.issue {
            // Notes: the fabric pulls as in a close garment, or has a little to spare.
            None | Some(FlattenIssueKind::Snug | FlattenIssueKind::Loose) => {}
            Some(issue) => bad.push(format!("{what} {name}: {issue:?}")),
        }
        for edge in piece.edges.iter().filter(|e| e.hem) {
            let Some(&(_, asked)) = lines.hems.iter().find(|h| h.0 == edge.curve) else {
                continue;
            };
            fans += 1;
            if (edge.turn_deg - asked).abs() > FAN_TOL_DEG {
                bad.push(format!(
                    "{what} {name}: a fan of {:.3}°, asked {asked}°",
                    edge.turn_deg
                ));
            }
            if (edge.wheel_deg - recipe.wheel_deg).abs() > FAN_TOL_DEG {
                bad.push(format!(
                    "{what} {name}: the skirt turns {:.3}°, asked {}°",
                    edge.wheel_deg, recipe.wheel_deg
                ));
            }
        }
    }
    if fans != recipe.skirt_pieces() {
        bad.push(format!("{what}: {fans} pieces along the hem"));
    }
}

/// The dress of `recipe` at each of `sizes` in turn: `check` sees the engine settled in the
/// pattern mode.
fn at_sizes(
    recipe: OneShoulder,
    sizes: &[u32],
    mut check: impl FnMut(&mut Engine, &OneShoulderLines, u32),
) {
    let mut engine = engine_at_golden_size();
    let lines = build_one_shoulder_with(&mut engine, recipe);
    settle(&mut engine);
    for (stamp, &size) in (FIRST_STAMP..).zip(sizes) {
        if size != GOLDEN_SIZE || stamp > FIRST_STAMP {
            apply_size(&mut engine, size, stamp);
            settle(&mut engine);
        }
        check(&mut engine, &lines, size);
    }
}

/// The file in the repository is what the recipe writes now, same bytes, and says what the
/// recipe says: the mirror off, the ease, four pieces, six darts, one line of the hem
/// lengthened and opened to a quarter of a circle for each of its two pieces, no ratio.
#[test]
fn the_file_is_what_the_recipe_writes() {
    let path = golden_dir()
        .join(ONE_SHOULDER_GOLDEN_DIR)
        .join("project.json");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let mut engine = engine_at_golden_size();
    let lines = build_one_shoulder(&mut engine);
    assert!(
        document_json(engine.document()) == text,
        "tests/golden/{ONE_SHOULDER_GOLDEN_DIR}/project.json differs from the recipe; \
         run `cargo run -p mou-core --release --example make_golden`"
    );
    let doc = engine.document();
    assert!(!doc.symmetry, "the mirror is off");
    assert_eq!(doc.fit.ease_mm, ONE_SHOULDER_EASE_MM);
    let names: Vec<&str> = doc.pieces.iter().map(|p| p.name).collect();
    assert_eq!(
        names,
        [
            ONE_SHOULDER_BODICE[0],
            ONE_SHOULDER_BODICE[1],
            ONE_SHOULDER_SKIRT_FRONT,
            ONE_SHOULDER_SKIRT_BACK
        ]
    );
    // Shoulder, armhole, two sides, waist, two necklines, six darts, the ring of the skirt
    // and its two sides.
    assert_eq!(doc.lines.curves().count(), 16);
    let [(hem, fan)] = lines.hems[..] else {
        panic!("one line of the hem: {:?}", lines.hems);
    };
    assert_eq!(ONE_SHOULDER.wheel_deg, 180.0, "half a circle");
    assert_eq!(fan, 90.0, "half a circle over two pieces");
    assert_eq!(doc.edges.fans().collect::<Vec<_>>(), [(hem, fan)]);
    assert_eq!(doc.edges.spreads().count(), 0, "no ratio");
    assert_eq!(doc.edges.drops().count(), 1, "one hem lengthened");
    assert_eq!(doc.edges.drop(hem), ONE_SHOULDER_HEM_DROP_MM);
}

/// The criterion of M6-T01: at the nine sizes every seam of the dress is under 1 mm, no piece
/// is refused, nothing has a warning and nothing stops the print on A4 or on A0. Notes are
/// allowed (`snug` on the bodice: a close garment with 5 mm of ease).
#[test]
fn the_dress_sews_and_prints_at_the_nine_sizes() {
    let mut bad = Vec::new();
    at_sizes(ONE_SHOULDER, &ALL_SIZES, |engine, lines, size| {
        let what = format!("size {size}");
        check_sewn(engine, lines, ONE_SHOULDER, &what, &mut bad);
        for paper in [Paper::A4, Paper::A0] {
            let (blocked, sheets) = print(engine, paper, &what, &mut bad);
            if let Some(why) = blocked {
                bad.push(format!("{what} {paper:?}: blocked, {why:?}"));
            } else if sheets == 0 {
                bad.push(format!("{what} {paper:?}: no sheet"));
            }
        }
    });
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// Why the skirt is half a circle: the whole circle the plan asked first can be sewn at the
/// smallest and at the largest size as well as the half, but a piece of its skirt is larger
/// than a sheet of A0 already at size 38, and the print on A0 is blocked. If this fails
/// because A0 is no longer blocked, the fallback can be taken back.
#[test]
fn a_whole_circle_sews_but_does_not_fit_a_sheet_of_a0() {
    let mut bad = Vec::new();
    at_sizes(WHOLE_CIRCLE, &[38, 54], |engine, lines, size| {
        let what = format!("whole circle, size {size}");
        check_sewn(engine, lines, WHOLE_CIRCLE, &what, &mut bad);
        let (blocked, _) = print(engine, Paper::A0, &what, &mut bad);
        assert!(
            matches!(blocked, Some(NotPrintable::TooLarge { .. })),
            "{what}: A0 is {blocked:?}"
        );
    });
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// How much longer the hem may grow at size 54 before the front of the skirt leaves a sheet
/// of A0, mm (M6 of the review M6-a-1): a small drift of body, flattening or margin must not
/// break the print of the nine sizes silently. Measured: blocked at 430, 50 mm over.
const A0_HEM_MARGIN_MM: f64 = 30.0;

/// The dress fits A0 at size 54 with room to spare: the hem lengthened by
/// [`A0_HEM_MARGIN_MM`] more, and the ease of a loose dress (10 and 20 mm) at sizes 52 and 54.
#[test]
fn the_skirt_fits_a0_at_size_54_with_a_margin() {
    let mut bad = Vec::new();
    let longer = OneShoulder {
        hem_drop_mm: ONE_SHOULDER_HEM_DROP_MM + A0_HEM_MARGIN_MM,
        ..ONE_SHOULDER
    };
    at_sizes(longer, &[54], |engine, _, size| {
        let what = format!("hem +{A0_HEM_MARGIN_MM} mm, size {size}");
        let (blocked, _) = print(engine, Paper::A0, &what, &mut bad);
        assert!(blocked.is_none(), "{what}: A0 is {blocked:?}");
    });
    for ease in [10.0, 20.0] {
        at_sizes(ONE_SHOULDER, &[52, 54], |engine, _, size| {
            engine.submit(Command::Edit {
                edit: Edit::SetEase { mm: ease },
                gesture: None,
            });
            settle(engine);
            let what = format!("ease {ease} mm, size {size}");
            let (blocked, _) = print(engine, Paper::A0, &what, &mut bad);
            assert!(blocked.is_none(), "{what}: A0 is {blocked:?}");
        });
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}
