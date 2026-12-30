//! The pocket in the side seam as the commands of the UI put it and take it away (M8,
//! `docs/plans/M8-tasche.md`, T3): the side it is not on with a zip or a slit, why a seam takes
//! none, and the lines that are no side seam.
//!
//! Where it is on the golden garments at every size is in `pocket_golden.rs`.

#[path = "common/lang.rs"]
mod lang;
#[allow(dead_code)]
#[path = "../examples/make_golden.rs"]
mod make_golden;
#[path = "common/pdf_read.rs"]
mod pdf_read;

use make_golden::lines;
use mou_core::scene::closures::pockets::SeamPocket;
use mou_core::{
    Closure, ClosureFrom, ClosureKind, Command, CurveId, CurveKind, EdgeKey, Edit, EditLabel,
    Engine, GestureId, Mode, Paper, PatternTarget, PieceId, PocketChip, PocketProblem, PocketSides,
    PointerPhase, RefLineKey, Slit,
};

/// The side of the guided skirt, and its hem.
const SIDE: CurveId = CurveId(2);
const HEM: CurveId = CurveId(1);

fn settle(engine: &mut Engine) {
    assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES);
    engine.write_update_json();
}

fn load(name: &str) -> Engine {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/golden")
        .join(name)
        .join("project.json");
    let json = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let mut engine = Engine::new();
    lang::italian(&mut engine);
    engine.submit(Command::LoadDocument { json });
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    engine.submit(Command::ApplySize {
        size: 44,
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

fn tap(engine: &mut Engine, curve: CurveId, on: bool) {
    engine.submit(Command::SetPocket {
        curve,
        on,
        gesture: GestureId(7),
    });
    settle(engine);
}

fn zip(engine: &mut Engine, curve: CurveId, mm: Option<f64>) {
    let closure = mm.map(|mm| Closure {
        from: ClosureFrom::Start,
        mm: Some(mm),
        kind: ClosureKind::Zip,
    });
    edit(engine, Edit::SetClosure { curve, closure });
}

fn slit(engine: &mut Engine, curve: CurveId, mm: Option<f64>) {
    let from = ClosureFrom::End;
    let slit = mm.map(|mm| Slit { from, mm });
    edit(engine, Edit::SetSlit { curve, slit });
}

/// The one pocket of the garment.
fn only(engine: &Engine) -> SeamPocket {
    let set = &engine.scene().pattern.pockets().0.pockets;
    assert_eq!(set.len(), 1, "{set:?}");
    set[0]
}

fn none(engine: &Engine) -> bool {
    engine.document().edges.closures().pockets().len() == 0
}

/// Taps the seam `curve` on the table, and reads its chip.
fn chip(engine: &mut Engine, curve: CurveId) -> Option<PocketChip> {
    let pieces = &engine.scene().pattern.view().pieces;
    let piece = pieces
        .iter()
        .find(|p| p.edges.iter().any(|e| e.curve == curve));
    let piece = piece.expect("an edge along the line").id;
    for phase in [PointerPhase::Down, PointerPhase::Up] {
        engine.submit(Command::PatternPointer {
            phase,
            gesture: GestureId(900),
            at_mm: [0.0; 2],
            target: PatternTarget::Edge { piece, curve },
        });
        engine.process();
    }
    settle(engine);
    engine.interaction().pocket
}

/// On the left side a zip or a slit keeps the pocket off, whichever was there first, and also on
/// the other of the two lines of the side.
#[test]
fn with_a_zip_or_a_slit_the_pocket_is_on_the_right_alone() {
    for (name, side, below) in [
        ("gonna-guidata", 2, 2),
        ("abito", 14, 14),
        ("pantaloni", 2, 3),
        ("tuta", 12, 13),
    ] {
        let (side, below) = (CurveId(side), CurveId(below));
        let mut engine = load(name);
        tap(&mut engine, side, true);
        assert_eq!(
            (only(&engine).problem, only(&engine).sides),
            (None, PocketSides::Both)
        );
        let both = only(&engine);
        zip(&mut engine, side, Some(150.0));
        assert_eq!(only(&engine).problem, None, "{name}");
        assert_eq!(only(&engine).sides, PocketSides::Right, "{name}: a zip");
        assert_eq!(only(&engine).span, both.span, "{name}");
        tap(&mut engine, side, false);
        assert!(none(&engine));
        tap(&mut engine, side, true);
        assert_eq!(
            only(&engine).sides,
            PocketSides::Right,
            "{name}: the zip first"
        );
        zip(&mut engine, side, None);
        assert_eq!(only(&engine), both, "{name}");
        slit(&mut engine, below, Some(100.0));
        assert_eq!(only(&engine).sides, PocketSides::Right, "{name}: a slit");
        slit(&mut engine, below, None);
        assert_eq!(only(&engine), both, "{name}");
    }
}

/// A garment drawn whole has each side once: with a zip or a slit there is no pocket on that
/// one, and the other keeps its own.
#[test]
fn a_side_there_once_has_the_zip_or_the_pocket() {
    let (left, right) = (CurveId(14), CurveId(15));
    let mut engine = load("abito-monospalla");
    zip(&mut engine, left, Some(150.0));
    assert_eq!(
        chip(&mut engine, left).and_then(|c| c.problem),
        Some(PocketProblem::Zip)
    );
    tap(&mut engine, left, true);
    assert!(none(&engine), "refused, not written");
    tap(&mut engine, right, true);
    assert_eq!(
        (only(&engine).problem, only(&engine).sides),
        (None, PocketSides::One)
    );
    // The zip put after it.
    zip(&mut engine, right, Some(150.0));
    assert_eq!(only(&engine).problem, Some(PocketProblem::Zip));
    let of = chip(&mut engine, right).expect("still offered, to take it away");
    assert_eq!((of.on, of.problem), (true, Some(PocketProblem::Zip)));
    assert_eq!(engine.scene().pattern.pockets().0.edges, []);
    zip(&mut engine, right, None);
    assert_eq!(only(&engine).problem, None);
    slit(&mut engine, right, Some(100.0));
    assert_eq!(only(&engine).problem, Some(PocketProblem::Slit));
}

/// The bag and 30 mm have to be above the hem: 370 mm of side below the waist.
#[test]
fn a_short_skirt_says_so() {
    let mut engine = load("gonna-guidata");
    let long = |engine: &mut Engine, mm: f64| edit(engine, Edit::SetCurveDrop { curve: HEM, mm });
    let mut seen = Vec::new();
    for drop in [60.0, 100.0, 140.0, 160.0, 200.0, 400.0] {
        long(&mut engine, drop);
        let of = chip(&mut engine, SIDE).expect("a side seam all the same");
        assert!(!of.on);
        tap(&mut engine, SIDE, true);
        assert_eq!(none(&engine), of.problem.is_some());
        seen.push(of.problem);
        if of.problem.is_none() {
            assert!(only(&engine).seam_mm >= 370.0);
            tap(&mut engine, SIDE, false);
        }
    }
    let short = Some(PocketProblem::Short);
    assert_eq!(seen, [short, short, short, None, None, None]);
    // Shortened under a pocket that was there: it stays in the document, and says why.
    tap(&mut engine, SIDE, true);
    long(&mut engine, 60.0);
    assert_eq!(only(&engine).problem, short);
    long(&mut engine, 400.0);
    assert_eq!(only(&engine).problem, None);
}

#[test]
fn a_gathered_side_takes_none() {
    for (name, side, piece) in [("gonna", 4, 0), ("pantaloni", 2, 1)] {
        let (curve, piece) = (CurveId(side), PieceId(piece));
        let mut engine = load(name);
        let edge = EdgeKey { piece, curve };
        let spread = |ratio| Edit::SetEdgeSpread { edge, ratio };
        edit(&mut engine, spread(Some(1.3)));
        let of = chip(&mut engine, curve).expect("a side seam");
        assert_eq!(of.problem, Some(PocketProblem::Gathered), "{name}");
        tap(&mut engine, curve, true);
        assert!(none(&engine), "{name}");
        edit(&mut engine, spread(None));
        assert_eq!(chip(&mut engine, curve).and_then(|c| c.problem), None);
        tap(&mut engine, curve, true);
        edit(&mut engine, spread(Some(1.3)));
        assert_eq!(only(&engine).problem, Some(PocketProblem::Gathered));
    }
}

/// The side of the trousers is two lines: a tap below the hips is for the same pocket. One step
/// of Annulla puts it and one takes it away, to the byte.
#[test]
fn either_line_of_the_side_of_the_trousers_has_the_switch() {
    let mut engine = load("pantaloni");
    let (up, down, inner) = (CurveId(2), CurveId(3), CurveId(4));
    let json = |engine: &Engine| serde_json::to_string(engine.document()).expect("a document");
    let before = json(&engine);
    let is = |on| {
        let (curve, problem) = (up, None);
        Some(PocketChip { curve, on, problem })
    };
    assert_eq!(chip(&mut engine, up), is(false));
    assert_eq!(chip(&mut engine, down), is(false));
    assert_eq!(chip(&mut engine, inner), None);
    tap(&mut engine, down, true);
    assert_eq!((only(&engine).curve, only(&engine).line), (up, up));
    assert_eq!(chip(&mut engine, down), is(true));
    assert_eq!(chip(&mut engine, up), is(true));
    assert_eq!(chip(&mut engine, inner), None);
    tap(&mut engine, up, true);
    assert_eq!(engine.document().edges.closures().pockets().len(), 1);
    engine.submit(Command::Undo {});
    settle(&mut engine);
    assert_eq!(json(&engine), before);
    engine.submit(Command::Redo {});
    settle(&mut engine);
    tap(&mut engine, down, false);
    assert_eq!(json(&engine), before);
    // A file can have it on the lower line: it is the same pocket.
    let pocket = Some(mou_core::Pocket {
        from: ClosureFrom::Start,
        mm: 150.0,
    });
    edit(
        &mut engine,
        Edit::SetPocket {
            curve: down,
            pocket,
        },
    );
    assert_eq!((only(&engine).curve, only(&engine).line), (down, up));
    let on = chip(&mut engine, up).expect("a chip");
    assert_eq!((on.curve, on.on), (down, true));
    tap(&mut engine, up, false);
    assert_eq!(json(&engine), before);
}

/// The words of the print.
fn print(engine: &mut Engine) -> String {
    engine.submit(Command::ExportPdf {
        paper: Paper::A4,
        title: None,
        sizes: Box::default(),
    });
    engine.process();
    let pages = pdf_read::read(&engine.take_export()).pages;
    let words: Vec<String> = pages.iter().flat_map(|p| p.texts.clone()).collect();
    words.join(" ")
}

/// The bag starts 10 mm below the facing of the waist, down the trousers too, whose side changes
/// line at the hips in the middle of the stretch.
#[test]
fn the_bag_starts_below_the_facing() {
    let waist = CurveId(0);
    let facing = |mm| Edit::SetFacing { curve: waist, mm };
    let mut engine = load("gonna-guidata");
    tap(&mut engine, SIDE, true);
    for (mm, from) in [(40.0, 70.0), (60.0, 70.0), (80.0, 90.0)] {
        edit(&mut engine, facing(Some(mm)));
        assert_eq!(only(&engine).problem, None);
        let start = only(&engine).span[0];
        assert!((start - from).abs() < 1.0, "facing {mm}: {start}");
    }
    let side = CurveId(2);
    for size in [38, 44, 54] {
        let mut engine = load("pantaloni");
        engine.submit(Command::ApplySize {
            size,
            gesture: GestureId(7),
        });
        settle(&mut engine);
        tap(&mut engine, side, true);
        let alone = only(&engine);
        for (mm, from) in [(45.0, 70.0), (60.0, 70.0), (80.0, 90.0)] {
            edit(&mut engine, facing(Some(mm)));
            let held = engine.scene().pattern.view().facings[0];
            assert_eq!((held.problem, held.width_mm), (None, mm));
            let of = only(&engine);
            assert_eq!(of.problem, None, "{size}, facing {mm}");
            // The waist of the garment is within 2 mm of that of the body.
            let start = of.span[0];
            assert!(
                (from - 2.0..from + 2.0).contains(&start),
                "{size}, {mm}: {start}"
            );
            // The same for a pocket put after the facing.
            tap(&mut engine, side, false);
            tap(&mut engine, side, true);
            assert_eq!(only(&engine), of, "{size}, facing {mm}");
        }
        assert!(print(&mut engine).contains("Prepara la tasca"), "{size}");
        edit(&mut engine, facing(None));
        assert_eq!(only(&engine), alone, "{size}");
    }
    let mut engine = load("pantaloni");
    tap(&mut engine, side, true);
    edit(&mut engine, facing(None));
    assert_eq!(only(&engine).problem, None);
    let (curve, mm) = (waist, Some(40.0));
    edit(&mut engine, Edit::SetBand { curve, mm });
    assert_eq!(only(&engine).problem, None);
}

/// A skirt in eight gores: of its eight seams the two at the sides take a pocket. Those at the
/// centres and the princess lines halfway do not.
#[test]
fn a_princess_line_is_no_side() {
    let mut engine = make_golden::engine_at_golden_size();
    let angles = [0.0_f32, 45.0, 90.0, 135.0, 180.0, 225.0, 270.0, 315.0];
    let heights = [RefLineKey::Waist, RefLineKey::Hips].map(|k| lines::line_height(&engine, k));
    let rings = heights.map(|y| {
        let at = angles.map(|a| lines::torso_point(&engine, y, a));
        lines::add_curve(&mut engine, CurveKind::Spline, &at, true)
    });
    let mut seams = Vec::new();
    for k in 0..8 {
        let id = engine.new_curve_id().expect("ids left");
        let nodes = vec![rings[0].1[k], rings[1].1[k]];
        let kind = CurveKind::Geodesic;
        let line = Edit::AddCurve { id, kind, nodes };
        let done = engine.apply_line_edit(line, None, EditLabel::DrawLine);
        done.expect("a valid line");
        seams.push(id);
    }
    let middle = f32::midpoint(heights[0], heights[1]);
    for a in angles {
        let seed = lines::torso_point(&engine, middle, a + 22.5);
        let id = engine.new_piece_id().expect("ids left");
        let name = Box::default();
        let piece = Edit::AddPiece { id, seed, name };
        let done = engine.apply_line_edit(piece, None, EditLabel::AddPiece);
        done.expect("a valid piece");
    }
    let (curve, mm) = (rings[1].0, 400.0);
    edit(&mut engine, Edit::SetCurveDrop { curve, mm });
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    settle(&mut engine);
    assert_eq!(engine.scene().pattern.seams().seams.len(), 8);
    for &curve in &seams {
        tap(&mut engine, curve, true);
    }
    let set = &engine.scene().pattern.pockets().0.pockets;
    let on: Vec<_> = set.iter().map(|p| (p.curve, p.problem, p.sides)).collect();
    let one = |k: usize| (seams[k], None, PocketSides::One);
    assert_eq!(on, [one(2), one(6)]);
}
