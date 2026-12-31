//! Buttons down a centre front that goes under the crotch: the trousers and the jumpsuit.

use std::path::Path;

use mou_core::{
    CentreKind, Command, CurveId, EdgeKey, Edit, Engine, FlattenIssueKind, GestureId, LapProblem,
    Mode, Paper, PatternEdgeKind, PieceId,
};

const FRONT: CurveId = CurveId::CENTRE_FRONT;

fn load(name: &str, size: u32) -> Engine {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/golden")
        .join(name)
        .join("project.json");
    let json = std::fs::read_to_string(path).expect("a garment");
    let mut engine = Engine::new();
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

fn settle(engine: &mut Engine) {
    assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES);
}

fn buttons(engine: &mut Engine, mm: Option<u8>) {
    engine.submit(Command::SetButtons {
        curve: FRONT,
        mm,
        gesture: GestureId(2),
    });
    settle(engine);
}

/// The buttons of a file of before: a tap that shuts the wearer out is taken back now, and those of the
/// jumpsuit stop above the crotch (`buttons_one_way_in`).
fn buttoned_file(engine: &mut Engine) {
    let along = kinds(engine);
    for (piece, _) in along {
        let edge = EdgeKey {
            piece,
            curve: FRONT,
        };
        let kind = Some(CentreKind::Buttons { mm: 15 });
        engine.submit(Command::Edit {
            edit: Edit::SetEdgeCentre { edge, kind },
            gesture: None,
        });
    }
    settle(engine);
}

/// The pieces and their outlines, mm.
fn outlines(engine: &Engine) -> Vec<(PieceId, Vec<[f64; 2]>)> {
    let scene = &engine.scene().pattern;
    let piece = |p: &mou_core::PatternPieceView| {
        let outline = scene.opened(p.id).expect("on the table");
        (
            p.id,
            outline.points.iter().map(glam::DVec2::to_array).collect(),
        )
    };
    scene.view().pieces.iter().map(piece).collect()
}

fn kinds(engine: &Engine) -> Vec<(PieceId, PatternEdgeKind)> {
    let view = engine.scene().pattern.view();
    let of = |p: &mou_core::PatternPieceView| {
        let id = p.id;
        let mut edges = p.edges.iter().filter(|e| e.centre == Some(FRONT));
        edges.next().map(|e| (id, e.kind))
    };
    view.pieces.iter().filter_map(of).collect()
}

fn printed(engine: &mut Engine) -> bool {
    engine.submit(Command::ExportPdf {
        paper: Paper::A4,
        title: None,
        sizes: Box::default(),
    });
    engine.process();
    engine.take_export().starts_with(b"%PDF-")
}

/// Asked for buttons, the pieces `legs` stay as they were, sewn, and say why; the garment prints.
fn stays_sewn(name: &str, size: u32, legs: &[PieceId]) {
    let at = format!("{name} {size}");
    let mut engine = load(name, size);
    // The jumpsuit has no other way in than the front, or the back with a zip: that comes first.
    if name == "tuta" {
        let (curve, on, gesture) = (CurveId::CENTRE_BACK, true, GestureId(3));
        engine.submit(Command::SetZip { curve, on, gesture });
        settle(&mut engine);
    }
    let (shape, was) = (outlines(&engine), kinds(&engine));
    buttoned_file(&mut engine);

    let view = engine.scene().pattern.view().clone();
    for p in &view.pieces {
        assert_eq!(p.refused, None, "{at}: {:?}", p.id);
        assert_ne!(p.issue, Some(FlattenIssueKind::Flipped), "{at}: {:?}", p.id);
    }
    for (id, kind) in kinds(&engine) {
        if legs.contains(&id) {
            assert_eq!(kind, PatternEdgeKind::CentreSeam, "{at}: {id:?}");
        } else {
            assert_eq!(kind, PatternEdgeKind::CentreOpen, "{at}: {id:?}");
        }
        let lap = view.laps.iter().find(|l| l.piece == id).expect("a lap");
        let why = legs.contains(&id).then_some(LapProblem::Crotch);
        assert_eq!(lap.problem, why, "{at}: {id:?}");
    }
    for (old, new) in shape.iter().zip(outlines(&engine)) {
        if legs.contains(&old.0) {
            assert!(*old == new, "{at}: {:?} has another shape", old.0);
        }
    }
    assert!(printed(&mut engine), "{at}: no PDF");

    // Off again: sewn as before, not on the fold, where a crotch cannot lie.
    buttons(&mut engine, None);
    assert_eq!(kinds(&engine), was, "{at}: without the buttons");
    assert!(engine.scene().pattern.view().laps.is_empty(), "{at}");
}

#[test]
fn trousers_stay_sewn() {
    for size in [38, 44, 54] {
        stays_sewn("pantaloni", size, &[PieceId(0), PieceId(1)]);
    }
}

#[test]
fn a_jumpsuit_buttons_to_the_waist() {
    for size in [38, 44, 54] {
        stays_sewn("tuta", size, &[PieceId(2), PieceId(3)]);
    }
}
