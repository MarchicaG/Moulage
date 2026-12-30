//! "Ci si entra?" on a buttoned garment (M8, `docs/plans/M8-bottoni.md`, T3): a buttoned centre is
//! an open one, down to the hem or down to the seam it ends at, and no other opening is proposed.

use std::path::Path;

use mou_core::scene::entry::{OpenSide, Verdict};
use mou_core::{
    CentreKind, Command, CurveId, EdgeKey, Edit, Engine, EntryView, EntryWay, GestureId, Mode,
    PieceId,
};

const FRONT: CurveId = CurveId::CENTRE_FRONT;

fn load(name: &str) -> Engine {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/golden")
        .join(name)
        .join("project.json");
    let json = std::fs::read_to_string(path).expect("a garment");
    let mut engine = Engine::new();
    engine.submit(Command::LoadDocument { json });
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    settle(&mut engine);
    engine
}

fn settle(engine: &mut Engine) {
    assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES);
}

/// The pieces along the centre `curve`.
fn along(engine: &Engine, curve: CurveId) -> Vec<PieceId> {
    let pieces = &engine.scene().pattern.view().pieces;
    let has = |p: &&mou_core::PatternPieceView| p.edges.iter().any(|e| e.centre == Some(curve));
    pieces.iter().filter(has).map(|p| p.id).collect()
}

fn centre(engine: &mut Engine, piece: PieceId, curve: CurveId, kind: CentreKind) {
    engine.submit(Command::Edit {
        edit: Edit::SetEdgeCentre {
            edge: EdgeKey { piece, curve },
            kind: Some(kind),
        },
        gesture: None,
    });
    settle(engine);
}

fn entry(engine: &Engine) -> &EntryView {
    let view = engine.scene().pattern.view();
    view.entry.as_ref().expect("an answer")
}

#[test]
fn buttoned_down_to_the_hem_it_is_put_on_as_a_jacket() {
    for name in ["corpetto-piega", "abito"] {
        let mut engine = load(name);
        // The bodice is open at the back: sewn, so that only the front opens.
        for piece in along(&engine, CurveId::CENTRE_BACK) {
            centre(&mut engine, piece, CurveId::CENTRE_BACK, CentreKind::Seam);
        }
        engine.submit(Command::SetButtons {
            curve: FRONT,
            mm: Some(12),
            gesture: GestureId(1),
        });
        settle(&mut engine);
        let pattern = &engine.scene().pattern;
        assert!(pattern.laps().held().count() > 0, "{name}");
        let entry = entry(&engine);
        assert_eq!(entry.verdict, Verdict::Yes, "{name}: {entry:?}");
        assert_eq!(entry.way, Some(EntryWay::Undone), "{name}");
        assert_eq!(entry.side, Some(OpenSide::Front), "{name}");
        assert_eq!(pattern.openings(), [], "{name}");
    }
}

#[test]
fn buttoned_down_to_the_waist_it_opens_as_an_open_centre() {
    let mut engine = load("abito");
    let pieces = along(&engine, FRONT);
    assert_eq!(pieces.len(), 2);
    // Whichever of the two is the bodice: the other is sewn.
    for (own, other) in [(pieces[0], pieces[1]), (pieces[1], pieces[0])] {
        centre(&mut engine, other, FRONT, CentreKind::Seam);
        centre(&mut engine, own, FRONT, CentreKind::Open);
        let open = entry(&engine).clone();
        centre(&mut engine, own, FRONT, CentreKind::Buttons { mm: 12 });
        assert_eq!(engine.scene().pattern.laps().held().count(), 1);
        // The buttoned centre is kept straight on the table, the open one is not: the girths are
        // the same but for what that moves.
        let shown = entry(&engine);
        assert_eq!((shown.verdict, shown.way), (open.verdict, open.way));
        assert_eq!((shown.at, &shown.remedy), (open.at, &open.remedy));
        assert!(
            (shown.have_mm - open.have_mm).abs() < 2.0,
            "{shown:?} {open:?}"
        );
        assert_eq!(engine.scene().pattern.openings(), []);
        assert_ne!(open.way, Some(EntryWay::Undone));
    }
}
