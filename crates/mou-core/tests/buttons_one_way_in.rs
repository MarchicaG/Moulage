//! A garment opens in one place (M8, `docs/plans/M8-bottoni.md`): buttons that are enough to put it
//! on sew the centre that was left open only for that, and take away the zip that the waistband keeps
//! shut, in their own step of undo.

#[path = "common/lang.rs"]
mod lang;
#[path = "common/pdf_read.rs"]
mod pdf_read;

use mou_core::scene::entry::OpenSide;
use mou_core::{
    CentreKind, ClosurePlace, Command, CurveId, Document, EdgeKey, Edit, Engine, GestureId, Mode,
    Paper, PatternView, PieceId, SewingStepKind, SpareKind, UiUpdate,
};

const FRONT: CurveId = CurveId::CENTRE_FRONT;
const BACK: CurveId = CurveId::CENTRE_BACK;

fn settle(engine: &mut Engine) {
    assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES);
}

fn open(json: String) -> Engine {
    let mut engine = Engine::new();
    lang::italian(&mut engine);
    engine.submit(Command::LoadDocument { json });
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    settle(&mut engine);
    engine
}

/// `name`: a file of `tests/golden`, without its extension.
fn load(name: &str) -> Engine {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/golden")
        .join(name)
        .with_extension("json");
    open(std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display())))
}

fn put(mm: Option<u8>, gesture: u32) -> Command {
    Command::SetButtons {
        curve: FRONT,
        mm,
        gesture: GestureId(gesture),
    }
}

fn buttons(engine: &mut Engine, mm: Option<u8>, gesture: u32) {
    engine.submit(put(mm, gesture));
    settle(engine);
}

fn edit(engine: &mut Engine, edit: Edit) {
    engine.submit(Command::Edit {
        edit,
        gesture: None,
    });
    settle(engine);
}

fn view(engine: &Engine) -> &PatternView {
    engine.scene().pattern.view()
}

/// What the interaction section says the buttons closed.
fn note(engine: &mut Engine) -> Option<mou_core::ButtonsNote> {
    engine.mark_all_dirty();
    engine.process();
    let json = engine.write_update_json().expect("an update");
    let update: UiUpdate = serde_json::from_str(json).expect("an update");
    update.interaction.expect("the interaction").buttons
}

fn kinds_of(doc: &Document, curve: CurveId) -> Vec<CentreKind> {
    let of = doc.edges.centres().filter(|(at, _)| at.curve == curve);
    of.map(|(_, kind)| kind).collect()
}

fn words(pdf: &[u8]) -> String {
    assert!(pdf.starts_with(b"%PDF-"), "no PDF");
    let pages = pdf_read::read(pdf).pages;
    let words: Vec<String> = pages.iter().flat_map(|p| p.texts.clone()).collect();
    words.join(" ")
}

#[test]
fn the_zip_shut_under_the_waistband_is_taken_away() {
    for name in ["gonna-piega/esempio", "gonna-ruota/esempio"] {
        let mut engine = load(name);
        let before = engine.document().clone();
        let steps = engine.history().undo_steps();
        assert_eq!(view(&engine).closures.len(), 1, "{name}");
        // The print asked in the same frame is of the garment as the buttons leave it.
        engine.submit(put(Some(12), 3));
        engine.submit(Command::ExportPdf {
            paper: Paper::A4,
            title: None,
            sizes: Box::default(),
        });
        engine.process();
        let said = words(&engine.take_export());
        assert!(!said.contains("Monta la cerniera"), "{name}: {said}");
        assert!(!said.contains("restano chiuse"), "{name}: {said}");
        assert!(said.contains("Si apre tutto davanti"), "{name}: {said}");
        settle(&mut engine);

        let now = view(&engine);
        assert_eq!((&now.closures, &now.spare_openings), (&vec![], &vec![]));
        assert!(now.sewing.iter().all(|s| s.kind != SewingStepKind::Zip));
        assert!(now.sewing.iter().all(|s| s.opening.is_none()), "{name}");
        assert_eq!(kinds_of(engine.document(), BACK), [CentreKind::Seam]);
        let said = note(&mut engine).expect("a note");
        assert_eq!((said.curve, said.sewn), (FRONT, false));
        assert_eq!(said.zip, Some(ClosurePlace::CentreBack));

        // One step back gives all of it back, one forward does it again.
        let after = engine.document().clone();
        assert_eq!(engine.history().undo_steps(), steps + 1);
        engine.submit(Command::Undo {});
        settle(&mut engine);
        assert!(*engine.document() == before, "{name}");
        assert_eq!(note(&mut engine), None);
        engine.submit(Command::Redo {});
        settle(&mut engine);
        assert!(*engine.document() == after, "{name}");
    }
}

#[test]
fn the_centre_left_open_to_put_it_on_is_sewn() {
    for name in ["corpetto-piega/project", "corpetto-manica/tracciata"] {
        let mut engine = load(name);
        let before = engine.document().clone();
        assert_eq!(kinds_of(&before, BACK), [CentreKind::Open], "{name}");
        buttons(&mut engine, Some(12), 3);
        assert_eq!(kinds_of(engine.document(), BACK), [CentreKind::Seam]);
        let entry = view(&engine).entry.as_ref().expect("an entry");
        assert_eq!(entry.side, Some(OpenSide::Front), "{name}");
        let steps = &view(&engine).sewing;
        assert!(steps.iter().any(|s| s.kind == SewingStepKind::Close));
        let said = note(&mut engine).expect("a note");
        assert_eq!((said.curve, said.sewn, said.zip), (FRONT, true, None));

        // Opened again by hand it stays so: another diameter is no new opening. And the garment
        // is said to open where its buttons are.
        let edge = EdgeKey {
            piece: PieceId(1),
            curve: BACK,
        };
        let kind = Some(CentreKind::Open);
        edit(&mut engine, Edit::SetEdgeCentre { edge, kind });
        assert_eq!(note(&mut engine), None, "{name}: no longer the last step");
        buttons(&mut engine, Some(15), 4);
        assert_eq!(kinds_of(engine.document(), BACK), [CentreKind::Open]);
        let spare: Vec<_> = view(&engine)
            .spare_openings
            .iter()
            .map(|s| s.kind)
            .collect();
        assert_eq!(spare, [SpareKind::Open], "{name}");
        let entry = view(&engine).entry.as_ref().expect("an entry");
        assert_eq!(entry.side, Some(OpenSide::Front), "{name}");

        for _ in 0..3 {
            engine.submit(Command::Undo {});
        }
        settle(&mut engine);
        assert!(*engine.document() == before, "{name}");
    }
}

/// A zip that still opens stays, with a note: nobody can say who chose it.
#[test]
fn a_zip_that_opens_stays_and_is_said_not_to_be_needed() {
    let mut engine = load("gonna-piega/esempio");
    let curve = view(&engine).bands[0].curve;
    edit(&mut engine, Edit::SetBand { curve, mm: None });
    buttons(&mut engine, Some(12), 3);
    let now = view(&engine);
    assert_eq!(now.closures.len(), 1);
    let spare: Vec<_> = now
        .spare_openings
        .iter()
        .map(|s| (s.curve, s.kind))
        .collect();
    assert_eq!(spare, [(BACK, SpareKind::Zip)]);
    assert_eq!(note(&mut engine), None);
}

/// Buttons that stop at the waist of a jumpsuit do not let the hips through: the back stays open.
#[test]
fn buttons_that_are_not_enough_close_nothing() {
    let mut engine = load("tuta/project");
    let edge = EdgeKey {
        piece: PieceId(1),
        curve: BACK,
    };
    let kind = Some(CentreKind::Open);
    edit(&mut engine, Edit::SetEdgeCentre { edge, kind });
    buttons(&mut engine, Some(12), 3);
    assert_eq!(engine.document().edges.centre(edge), kind);
    let spare: Vec<_> = view(&engine)
        .spare_openings
        .iter()
        .map(|s| s.kind)
        .collect();
    assert_eq!(spare, [SpareKind::OpenNeeded]);
    assert_eq!(note(&mut engine), None);
}

/// The front of a bodice on the fold and its back beside it take one length of fabric, not two:
/// buttons, which give more pieces, do not take less.
#[test]
fn the_fabric_of_a_bodice_does_not_shrink_with_the_buttons() {
    for name in ["corpetto-piega/project", "corpetto-manica/tracciata"] {
        let mut engine = load(name);
        let long = |engine: &Engine| match view(engine).fabric {
            Some(mou_core::FabricView::Need { length_mm, .. }) => length_mm,
            ref other => panic!("{other:?}"),
        };
        let before = long(&engine);
        buttons(&mut engine, Some(12), 3);
        let after = long(&engine);
        println!("{name}: {before} {after}");
        assert!(after > before - 1.0, "{name}: {before} then {after}");
    }
}
