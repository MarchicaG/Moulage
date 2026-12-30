//! The fringe and the words of a lengthened hem follow the pattern (D98, review M4-c M1): the
//! lines mode shows a fringe under a line, and its `dropMm` and `fanDeg`, only while the line
//! is a hem of a piece on the table, where the pattern lengthens it. A drop left on a line
//! that became a seam (a piece added below it) or that no piece ends on any more (the piece
//! above it removed) says nothing; an undo brings it back. On the dress (`tests/golden/abito`)
//! at 38: its skirt hem (line 11, dropped 500 mm, fan 45°) and its waist (the seam between
//! the bodice and the skirt in front).
//!
//! Each case is checked against the table itself: in the pattern mode, a line shows a drop
//! exactly when some piece has a hem along it with that drop.

use mou_core::scene::LineSeg;
use mou_core::{
    Command, CurveId, Edit, EditLabel, Engine, GestureId, Mode, PieceId, PieceStatus, theme,
};

const ABITO: &str = include_str!("../../../tests/golden/abito/project.json");
/// The hem of the skirt, dropped 500 mm with a fan of 45° in the file.
const HEM: CurveId = CurveId(11);
const FRONT: PieceId = PieceId(0);
const SKIRT_FRONT: PieceId = PieceId(2);
const SKIRT_BACK: PieceId = PieceId(3);
const SIZE: u32 = 38;

fn settle(engine: &mut Engine) {
    assert!(
        engine.settle() < mou_core::SETTLE_MAX_UPDATES,
        "the engine never settles"
    );
}

fn open() -> Engine {
    let engine = open_json(ABITO, SIZE);
    for id in [FRONT, SKIRT_FRONT, SKIRT_BACK] {
        assert_eq!(engine.scene().pieces.status(id).0, PieceStatus::Ok);
    }
    engine
}

/// The garment of `json` at `size`, in the lines mode.
fn open_json(json: &str, size: u32) -> Engine {
    let mut engine = Engine::new();
    engine.submit(Command::LoadDocument {
        json: json.to_owned(),
    });
    engine.submit(Command::ApplySize {
        size,
        gesture: GestureId(1),
    });
    lines_mode(&mut engine);
    engine
}

fn lines_mode(engine: &mut Engine) {
    engine.submit(Command::SetMode { mode: Mode::Lines });
    settle(engine);
}

fn edit(engine: &mut Engine, edit: Edit) {
    engine.submit(Command::Edit {
        edit,
        gesture: None,
    });
    settle(engine);
}

/// Adds or removes a piece as the piece tool does.
fn piece_edit(engine: &mut Engine, edit: Edit) {
    let label = match edit {
        Edit::AddPiece { .. } => EditLabel::AddPiece,
        _ => EditLabel::RemovePiece,
    };
    engine
        .apply_line_edit(edit, None, label)
        .expect("a valid piece edit");
    settle(engine);
}

fn remove(engine: &mut Engine, id: PieceId) {
    piece_edit(engine, Edit::RemovePiece { id });
}

fn undo(engine: &mut Engine) {
    engine.submit(Command::Undo {});
    settle(engine);
}

/// `dropMm` and `fanDeg` of `curve` in the `lines` section.
fn said(engine: &Engine, curve: CurveId) -> (f64, Option<f64>) {
    let view = engine
        .lines_view()
        .curves
        .iter()
        .find(|c| c.id == curve)
        .expect("the line is listed");
    (view.drop_mm, view.fan_deg)
}

/// The strokes of the fringe in the draw list (their lower, fainter halves).
fn strokes(engine: &Engine) -> usize {
    let tail = theme::unorm(theme::INK, theme::FRINGE_TAIL_ALPHA);
    let segs: &[LineSeg] = &engine.scene().draw.segs;
    segs.iter().filter(|s| s.color == tail).count()
}

/// Whether the table lengthens `curve`: some piece has a hem along it, with a drop. Looked at
/// in the pattern mode, settled; back to the lines mode after.
fn table_lengthens(engine: &mut Engine, curve: CurveId) -> bool {
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    settle(engine);
    let lengthened = engine
        .scene()
        .pattern
        .view()
        .pieces
        .iter()
        .flat_map(|p| &p.edges)
        .any(|e| e.curve == curve && e.hem && e.drop_mm > 0.0);
    lines_mode(engine);
    lengthened
}

/// The line between the regions of pieces `a` and `b` on the cut.
fn line_between(engine: &Engine, a: PieceId, b: PieceId) -> CurveId {
    let pieces = &engine.scene().pieces;
    let (ra, rb) = (
        pieces.region(a).expect("a region"),
        pieces.region(b).expect("a region"),
    );
    let cut = pieces.last_cut().expect("a cut");
    let arc = cut
        .arcs
        .iter()
        .find(|arc| arc.sides == [ra, rb] || arc.sides == [rb, ra])
        .expect("the pieces meet");
    CurveId(arc.curve)
}

/// What the lines mode shows of `curve`, checked against the table: a fringe and a drop of
/// `mm` with the fan of the file, or nothing at all.
fn check(engine: &mut Engine, curve: CurveId, mm: Option<f64>, what: &str) {
    let (drop, fan) = said(engine, curve);
    let fringe = strokes(engine);
    if let Some(mm) = mm {
        assert_eq!(drop, mm, "{what}: dropMm");
        assert!(fringe > 0, "{what}: a fringe");
    } else {
        assert_eq!(drop, 0.0, "{what}: dropMm");
        assert_eq!(fan, None, "{what}: fanDeg");
        assert_eq!(fringe, 0, "{what}: no fringe");
    }
    assert_eq!(
        table_lengthens(engine, curve),
        mm.is_some(),
        "{what}: the table agrees"
    );
    assert_eq!(
        said(engine, curve),
        (drop, fan),
        "{what}: back in the lines"
    );
    assert_eq!(strokes(engine), fringe, "{what}: back in the lines");
}

/// The dress as saved: the skirt hem is lengthened, says so and has its fringe.
#[test]
fn the_dress_shows_its_lengthened_hem() {
    let mut engine = open();
    assert_eq!(said(&engine, HEM), (500.0, Some(45.0)));
    check(&mut engine, HEM, Some(500.0), "the dress");
    // Without the drop the fan stays, and the fringe goes.
    edit(
        &mut engine,
        Edit::SetCurveDrop {
            curve: HEM,
            mm: 0.0,
        },
    );
    assert_eq!(said(&engine, HEM), (0.0, Some(45.0)));
    assert_eq!(strokes(&engine), 0, "no drop, no fringe");
}

/// The reference garments (`tests/golden`), by name.
const GARMENTS: [(&str, &str); 7] = [
    ("abito", ABITO),
    (
        "corpetto",
        include_str!("../../../tests/golden/corpetto/project.json"),
    ),
    (
        "corpetto-manica",
        include_str!("../../../tests/golden/corpetto-manica/project.json"),
    ),
    (
        "corpetto-piega",
        include_str!("../../../tests/golden/corpetto-piega/project.json"),
    ),
    (
        "gonna",
        include_str!("../../../tests/golden/gonna/project.json"),
    ),
    (
        "gonna-piega",
        include_str!("../../../tests/golden/gonna-piega/project.json"),
    ),
    (
        "gonna-ruota",
        include_str!("../../../tests/golden/gonna-ruota/project.json"),
    ),
];

/// Every line of every reference garment given a drop in turn (the others without), at the
/// smallest and the largest size: the lines mode shows it, fringe and words, exactly where the
/// table lengthens it.
#[test]
fn every_line_says_what_the_table_does() {
    for ((name, json), size) in GARMENTS.into_iter().flat_map(|g| [(g, SIZE), (g, 54)]) {
        let name = format!("{name} {size}");
        let mut engine = open_json(json, size);
        let ids: Vec<CurveId> = engine.lines_view().curves.iter().map(|c| c.id).collect();
        let dropped: Vec<CurveId> = engine.document().edges.drops().map(|(c, _)| c).collect();
        for &id in &dropped {
            edit(&mut engine, Edit::SetCurveDrop { curve: id, mm: 0.0 });
        }
        let mut hems = Vec::new();
        for id in ids {
            edit(
                &mut engine,
                Edit::SetCurveDrop {
                    curve: id,
                    mm: 50.0,
                },
            );
            let shown = said(&engine, id).0 > 0.0;
            assert_eq!(
                shown,
                strokes(&engine) > 0,
                "{name}, {id:?}: fringe and words"
            );
            assert_eq!(shown, table_lengthens(&mut engine, id), "{name}, {id:?}");
            if shown {
                hems.push(id.0);
            }
            edit(&mut engine, Edit::SetCurveDrop { curve: id, mm: 0.0 });
        }
        println!("{name}: hems {hems:?}");
        assert!(!hems.is_empty(), "{name}");
    }
}

/// The skirt removed: nothing ends on its hem any more, the drop stays in the document (D39)
/// but nothing shows it; the undo brings it back.
#[test]
fn removing_the_piece_above_the_hem_hides_its_drop() {
    let mut engine = open();
    remove(&mut engine, SKIRT_FRONT);
    remove(&mut engine, SKIRT_BACK);
    assert_eq!(engine.document().edges.drop(HEM), 500.0, "kept (D39)");
    check(&mut engine, HEM, None, "skirt removed");
    undo(&mut engine);
    undo(&mut engine);
    check(&mut engine, HEM, Some(500.0), "skirt back");
}

/// A drop on the waist: a seam between the bodice and the skirt, no hem, nothing shows it.
/// The skirt removed, the waist ends the bodice, which is above it: a hem, lengthened, with
/// its fringe. A piece added below it again (the skirt put back) makes it a seam: nothing.
/// The undo of that addition: the hem again.
#[test]
fn a_piece_added_below_a_hem_hides_its_drop() {
    let mut engine = open();
    let waist = line_between(&engine, FRONT, SKIRT_FRONT);
    assert_ne!(waist, HEM);
    // Only the waist shows a fringe below.
    edit(
        &mut engine,
        Edit::SetCurveDrop {
            curve: HEM,
            mm: 0.0,
        },
    );
    edit(
        &mut engine,
        Edit::SetCurveDrop {
            curve: waist,
            mm: 100.0,
        },
    );
    check(&mut engine, waist, None, "the waist, a seam");
    let seeds = engine.document().pieces.seeds();
    let (seed, back) = (seeds[2], seeds[3]);
    remove(&mut engine, SKIRT_FRONT);
    remove(&mut engine, SKIRT_BACK);
    check(
        &mut engine,
        waist,
        Some(100.0),
        "the waist, the hem of the bodice",
    );
    piece_edit(
        &mut engine,
        Edit::AddPiece {
            id: SKIRT_FRONT,
            seed,
            name: Box::new("Gonna".to_owned()),
        },
    );
    assert_eq!(engine.scene().pieces.status(SKIRT_FRONT).0, PieceStatus::Ok);
    check(
        &mut engine,
        waist,
        Some(100.0),
        "the back bodice still ends there",
    );
    piece_edit(
        &mut engine,
        Edit::AddPiece {
            id: SKIRT_BACK,
            seed: back,
            name: Box::new("Gonna dietro".to_owned()),
        },
    );
    check(&mut engine, waist, None, "pieces added below the waist");
    undo(&mut engine);
    check(&mut engine, waist, Some(100.0), "the last addition undone");
}

/// The bodice removed, the skirt kept: the waist ends the skirt, which is below it; the pattern
/// does not lengthen it (a waist is no hem) and nothing shows the drop.
#[test]
fn a_line_with_its_piece_below_is_no_hem() {
    let mut engine = open();
    let waist = line_between(&engine, FRONT, SKIRT_FRONT);
    edit(
        &mut engine,
        Edit::SetCurveDrop {
            curve: HEM,
            mm: 0.0,
        },
    );
    edit(
        &mut engine,
        Edit::SetCurveDrop {
            curve: waist,
            mm: 100.0,
        },
    );
    remove(&mut engine, FRONT);
    remove(&mut engine, PieceId(1));
    check(&mut engine, waist, None, "the skirt alone");
}
