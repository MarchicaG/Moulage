//! "Cuci il centro" (`Command::SewCentres`, D157): the centres of a piece that are on the fold
//! and cannot be are sewn by one command, which one is the core's to say, in one step of undo.

#[allow(dead_code)]
#[path = "common/long_garments.rs"]
mod long_garments;
#[allow(dead_code)]
#[path = "../examples/make_golden.rs"]
mod make_golden;

use long_garments::trousers;
use make_golden::{Folded, build_folded, engine_at_golden_size};
use mou_core::{
    CentreKind, Command, CurveId, EdgeKey, Edit, Engine, Event, FoldProblem, GestureId,
    NotPrintable, Paper, PatternRefusal, PieceId, RejectReason, UiUpdate,
};

const CENTRES: [CurveId; 2] = [CurveId::CENTRE_FRONT, CurveId::CENTRE_BACK];

fn piece(e: &Engine, name: &str) -> PieceId {
    let mut pieces = e.document().pieces.iter();
    pieces.find(|p| p.name == name).expect("the piece").id
}

fn settings(e: &Engine, piece: PieceId) -> [Option<CentreKind>; 2] {
    CENTRES.map(|curve| e.document().edges.centre(EdgeKey { piece, curve }))
}

fn set(e: &mut Engine, piece: PieceId, curve: CurveId, kind: Option<CentreKind>) {
    e.submit(Command::Edit {
        edit: Edit::SetEdgeCentre {
            edge: EdgeKey { piece, curve },
            kind,
        },
        gesture: None,
    });
    e.settle();
}

fn refused_on_fold(e: &Engine, piece: PieceId) -> bool {
    let view = e.scene().pattern.view();
    let mut pieces = view.pieces.iter();
    let piece = pieces.find(|p| p.id == piece).expect("on the table");
    matches!(piece.refused, Some(PatternRefusal::NotOnFold { .. }))
}

fn sew(e: &mut Engine, piece: PieceId, gesture: u32) {
    e.submit(Command::SewCentres {
        piece,
        gesture: GestureId(gesture),
    });
    e.settle();
}

fn undo(e: &mut Engine) {
    e.submit(Command::Undo {});
    e.settle();
}

/// The back of the trousers with both its centres on the fold: one command sews the two (the
/// front goes under the crotch, so it is no fold), one undo gives both back, one redo sews them.
#[test]
fn two_centres_are_sewn_and_undone_in_one_step() {
    let (mut e, _) = trousers();
    let back = piece(&e, "Dietro");
    set(&mut e, back, CurveId::CENTRE_FRONT, None);
    set(&mut e, back, CurveId::CENTRE_BACK, Some(CentreKind::Fold));
    assert!(refused_on_fold(&e, back));
    e.submit(Command::PreviewPrint {
        paper: Some(Paper::A4),
        sizes: Box::default(),
    });
    e.settle();
    let pages = e.scene().pattern.view().pages.clone().expect("a preview");
    let why = FoldProblem::TwoFolds;
    let blocked = NotPrintable::NotOnFold { piece: back, why };
    assert_eq!(pages.blocked, Some(blocked), "the print says the same");
    let before = settings(&e, back);
    sew(&mut e, back, 901);
    assert_eq!(settings(&e, back), [Some(CentreKind::Seam); 2]);
    assert!(!refused_on_fold(&e, back));
    undo(&mut e);
    assert_eq!(settings(&e, back), before, "one undo");
    assert!(refused_on_fold(&e, back));
    e.submit(Command::Redo {});
    e.settle();
    assert_eq!(settings(&e, back), [Some(CentreKind::Seam); 2]);
}

/// The back with its stretch of the centre front on the fold, as a new piece has it: that one,
/// and the setting of the other stays.
#[test]
fn the_centre_on_the_fold_is_sewn() {
    let (mut e, _) = trousers();
    let back = piece(&e, "Dietro");
    set(&mut e, back, CurveId::CENTRE_FRONT, None);
    set(&mut e, back, CurveId::CENTRE_BACK, Some(CentreKind::Open));
    assert!(refused_on_fold(&e, back));
    sew(&mut e, back, 902);
    assert_eq!(
        settings(&e, back),
        [Some(CentreKind::Seam), Some(CentreKind::Open)]
    );
    assert!(!refused_on_fold(&e, back));
}

/// Nothing to sew leaves no step of undo; a piece that is not there is refused.
#[test]
fn nothing_to_sew_does_nothing() {
    let mut e = engine_at_golden_size();
    build_folded(&mut e, Folded::Bodice);
    let (front, back) = (piece(&e, "Davanti"), piece(&e, "Dietro"));
    e.submit(Command::SetMode {
        mode: mou_core::Mode::Pattern,
    });
    set(&mut e, back, CurveId::CENTRE_BACK, Some(CentreKind::Open));
    let _ = e.write_update_json();
    // A front that lies on its fold is right as it is.
    assert!(!refused_on_fold(&e, front));
    let document = e.document().clone();
    sew(&mut e, front, 903);
    sew(&mut e, back, 904);
    assert_eq!(*e.document(), document);
    sew(&mut e, PieceId(77), 905);
    let update: UiUpdate =
        serde_json::from_str(e.write_update_json().expect("an update")).expect("json");
    assert!(update.events.iter().any(|event| matches!(
        event,
        Event::CommandRejected {
            reason: RejectReason::UnknownId,
            ..
        }
    )));
    undo(&mut e);
    let edge = EdgeKey {
        piece: back,
        curve: CurveId::CENTRE_BACK,
    };
    assert_ne!(
        e.document().edges.centre(edge),
        Some(CentreKind::Open),
        "the undo is of the last edit, before the taps"
    );
}
