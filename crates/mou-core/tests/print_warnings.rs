//! What the print brings to the user's eyes without stopping (M2 review M3): the preview
//! (`PagesView.warnings`) and `exportReady` list the pieces that pull or are off, the seams
//! whose sides differ and the notes, in a stable order, the same in both. A garment cut
//! across the bust without darts pulls; a skirt whose hem line is lengthened on one side of
//! a seam only has a seam that differs.
//!
//! Built in the test, checked by invariants: the reference garments change.

#[path = "common/lines.rs"]
mod lines;

use mou_core::{
    Anchor, Command, CurveKind, Edit, EditLabel, Engine, Event, FlattenIssueKind, GestureId, Mode,
    Paper, PatternView, PrintWarning, RefLineKey, UiUpdate,
};

/// Frames until no curve is stale and no piece waits for its flattening, then one more.
fn settle(engine: &mut Engine) {
    assert!(
        engine.settle() < mou_core::SETTLE_MAX_UPDATES,
        "the pattern never settles"
    );
}

fn add_piece(engine: &mut Engine, seed: Anchor) {
    let id = engine.new_piece_id().expect("ids left");
    engine
        .apply_line_edit(
            Edit::AddPiece {
                id,
                seed,
                name: Box::default(),
            },
            None,
            EditLabel::AddPiece,
        )
        .expect("a piece");
}

/// The warnings the table says, worked out from the view as the protocol documents them.
fn expected(view: &PatternView) -> Vec<PrintWarning> {
    let mut out = Vec::new();
    for p in &view.pieces {
        match p.issue {
            Some(FlattenIssueKind::Tight) => out.push(PrintWarning::Tight {
                piece: p.id,
                pct: p.tight_pct,
            }),
            Some(FlattenIssueKind::EdgeOff) => out.push(PrintWarning::EdgeOff { piece: p.id }),
            _ => {}
        }
    }
    for s in &view.seams {
        if let Some(diff_mm) = s.diff_mm {
            out.push(PrintWarning::SeamOff {
                label: s.label,
                pieces: [s.sides[0].piece, s.sides[1].piece],
                diff_mm,
            });
        }
    }
    for p in &view.pieces {
        match p.issue {
            Some(FlattenIssueKind::Snug) => out.push(PrintWarning::Snug {
                piece: p.id,
                pct: p.tight_pct,
            }),
            Some(FlattenIssueKind::Loose) => out.push(PrintWarning::Loose {
                piece: p.id,
                pct: p.loose_pct,
            }),
            _ => {}
        }
    }
    out
}

/// The warnings of the preview and of the export, checked against the view and against each
/// other; the print is not stopped by them.
fn warnings(engine: &mut Engine, what: &str) -> Vec<PrintWarning> {
    engine.submit(Command::PreviewPrint {
        paper: Some(Paper::A4),
        sizes: Box::default(),
    });
    engine.process();
    let view = engine.scene().pattern.view().clone();
    let pages = view.pages.as_ref().expect("the preview");
    assert_eq!(pages.blocked, None, "{what}: printable");
    assert_eq!(pages.warnings, expected(&view), "{what}: the preview");
    engine.submit(Command::ExportPdf {
        paper: Paper::A4,
        title: None,
        sizes: Box::default(),
    });
    engine.process();
    let json = engine.write_update_json().expect("an update").to_owned();
    let update: UiUpdate = serde_json::from_str(&json).expect("an update");
    let ready = update.events.iter().find_map(|e| match e {
        Event::ExportReady { warnings, .. } => Some(warnings.clone()),
        _ => None,
    });
    let ready = ready.unwrap_or_else(|| panic!("{what}: printed: {:?}", update.events));
    assert_eq!(ready, pages.warnings, "{what}: the export says the same");
    ready
}

/// One wide front over the bust on the skin, from the upper chest to below the waist, with no
/// dart: it cannot lie flat and pulls. The warning names it with its number; the export
/// says the same.
#[test]
fn a_piece_that_pulls_is_said_before_printing() {
    let mut engine = Engine::new();
    // On the skin, which has the hollows the form bridges.
    engine.submit(Command::Edit {
        edit: Edit::SetForm { amount: 0.0 },
        gesture: None,
    });
    engine.process();
    let bust = lines::line_height(&engine, RefLineKey::Bust);
    let waist = lines::line_height(&engine, RefLineKey::Waist);
    let (top, bottom) = (bust + 130.0, waist - 50.0);
    for y in [top, bottom] {
        let ring: Vec<_> = (0..8_u8)
            .map(|k| lines::torso_point(&engine, y, 45.0 * f32::from(k)))
            .collect();
        lines::add_curve(&mut engine, CurveKind::Spline, &ring, true);
    }
    for angle in [60.0, 300.0] {
        let nodes = [top + 30.0, f32::midpoint(top, bottom), bottom - 30.0]
            .map(|y| lines::torso_point(&engine, y, angle));
        lines::add_curve(&mut engine, CurveKind::Geodesic, &nodes, false);
    }
    let seed = lines::torso_point(&engine, f32::midpoint(top, bottom), 0.0);
    add_piece(&mut engine, seed);
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    settle(&mut engine);
    let found = warnings(&mut engine, "chest to waist");
    println!("chest to waist, the front alone: {found:?}");
    assert!(
        found
            .iter()
            .any(|w| matches!(w, PrintWarning::Tight { pct, .. } if *pct > 4.0)),
        "the front pulls: {found:?}"
    );
    // A size later the list follows the table.
    engine.submit(Command::ApplySize {
        size: 54,
        gesture: GestureId(5),
    });
    settle(&mut engine);
    warnings(&mut engine, "size 54");
}

/// A front and a back between the waist and the hips, sewn at the sides, and below the
/// back a yoke down to a lower line: the hips line is the hem of the front, but along the
/// back it is sewn to the yoke. Lengthening the hips line prolongs the front's side of the
/// side seams only (M2-T23, limit 3): they differ by the drop, and the list says it with
/// their letters and millimetres.
#[test]
fn a_seam_that_differs_is_said_before_printing() {
    let mut engine = Engine::new();
    lines::girth(&mut engine, RefLineKey::Waist, 8);
    lines::girth(&mut engine, RefLineKey::Hips, 8);
    let waist = lines::line_height(&engine, RefLineKey::Waist);
    let hips = lines::line_height(&engine, RefLineKey::Hips);
    let low = hips - 40.0;
    for angle in [90.0, 270.0] {
        let nodes = [waist + 40.0, f32::midpoint(waist, hips), low - 20.0]
            .map(|y| lines::torso_point(&engine, y, angle));
        lines::add_curve(&mut engine, CurveKind::Geodesic, &nodes, false);
    }
    let nodes = [70.0, 135.0, 180.0, 225.0, 290.0].map(|a| lines::torso_point(&engine, low, a));
    lines::add_curve(&mut engine, CurveKind::Geodesic, &nodes, false);
    let y = f32::midpoint(waist, hips);
    for (y, angle) in [(y, 0.0), (y, 180.0), (f32::midpoint(hips, low), 180.0)] {
        let seed = lines::torso_point(&engine, y, angle);
        add_piece(&mut engine, seed);
    }
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    settle(&mut engine);
    let view = engine.scene().pattern.view().clone();
    assert_eq!(view.pieces.len(), 3, "front, back, yoke");
    let front = &view.pieces[0];
    let hem = front
        .edges
        .iter()
        .find(|e| e.hem)
        .expect("the front has a hem")
        .curve;
    let gesture = GestureId(7);
    engine.submit(Command::Edit {
        edit: Edit::SetCurveDrop {
            curve: hem,
            mm: 100.0,
        },
        gesture: Some(gesture),
    });
    engine.submit(Command::EndGesture { gesture });
    settle(&mut engine);
    let found = warnings(&mut engine, "one side lengthened");
    println!("one side lengthened: {found:?}");
    assert!(
        found
            .iter()
            .any(|w| matches!(w, PrintWarning::SeamOff { diff_mm, .. } if diff_mm.abs() > 50.0)),
        "a seam differs by about the drop: {found:?}"
    );
}
