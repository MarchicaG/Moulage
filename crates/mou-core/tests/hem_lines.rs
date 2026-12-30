//! A hem drop holds for every piece of its line or for none (M2 review G1): a drop that one
//! piece refuses is taken by no piece, every piece concerned says which one refuses it, the
//! seams stay matched, and the print stops until the drop is shortened: the reference
//! trousers let down 650 mm at size 44 (which fits), then at 38, 46 and 54. What hangs from the
//! trunk goes round it (`hem_cover.rs`) and is taken: the reference bodice with its waist dropped
//! 500 mm at 44, 38, 40 and 42, and four panels around the torso at three sizes and three drops,
//! the scenarios of the review, which were refused while their sides went on converging.
//!
//! Only invariants: the reference garments change (their darts, their saved settings).

#[path = "common/lines.rs"]
mod lines;

use mou_core::{
    Command, CurveId, CurveKind, Edit, EditLabel, Engine, Event, GestureId, Mode, NotPrintable,
    Paper, PatternRefusal, PatternView, PieceId, RefLineKey, UiUpdate,
};

const BODICE: &str = include_str!("../../../tests/golden/corpetto/project.json");
const TROUSERS: &str = include_str!("../../../tests/golden/pantaloni/project.json");

/// Frames until no curve is stale and no piece waits for its flattening, then one more.
fn settle(engine: &mut Engine) {
    assert!(
        engine.settle() < mou_core::SETTLE_MAX_UPDATES,
        "the pattern never settles"
    );
}

fn events(engine: &mut Engine) -> Vec<Event> {
    engine
        .write_update_json()
        .map(|json| serde_json::from_str::<UiUpdate>(json).expect("an update"))
        .map(|u| u.events)
        .unwrap_or_default()
}

fn set_drop(engine: &mut Engine, curve: CurveId, mm: f64, gesture: u32) {
    let gesture = GestureId(gesture);
    engine.submit(Command::Edit {
        edit: Edit::SetCurveDrop { curve, mm },
        gesture: Some(gesture),
    });
    engine.submit(Command::EndGesture { gesture });
    settle(engine);
}

fn size(engine: &mut Engine, size: u32, gesture: u32) {
    engine.submit(Command::ApplySize {
        size,
        gesture: GestureId(gesture),
    });
    settle(engine);
}

/// The line of the hems of the table (the first stretch with `hem`).
fn hem_curve(view: &PatternView) -> CurveId {
    view.pieces
        .iter()
        .flat_map(|p| &p.edges)
        .find(|e| e.hem)
        .expect("a hem on the table")
        .curve
}

/// What the table and the print say of the drop of `curve`, checked: either every piece with
/// a hem along the line refuses it, naming the same piece, or none does; no seam differs
/// either way; the print stops exactly when it is refused. The piece that refuses, if any.
fn check(engine: &mut Engine, curve: CurveId, what: &str) -> Option<PieceId> {
    let view = engine.scene().pattern.view().clone();
    let along: Vec<_> = view
        .pieces
        .iter()
        .filter(|p| p.edges.iter().any(|e| e.hem && e.curve == curve))
        .collect();
    assert!(!along.is_empty(), "{what}: pieces along the hem");
    let refuser = match along[0].refused {
        Some(PatternRefusal::HemCrossing { curve: c, piece }) if c == curve => Some(piece),
        _ => None,
    };
    for p in &along {
        let expected = refuser.map(|piece| PatternRefusal::HemCrossing { curve, piece });
        assert_eq!(p.refused, expected, "{what}: piece {:?}", p.id);
        assert!(!p.stale, "{what}: settled");
    }
    if let Some(piece) = refuser {
        assert!(
            along.iter().any(|p| p.id == piece),
            "{what}: the piece that refuses is on the line"
        );
    }
    for seam in &view.seams {
        assert_eq!(seam.diff_mm, None, "{what}: seam {seam:?}");
    }
    engine.submit(Command::PreviewPrint {
        paper: Some(Paper::A4),
        sizes: Box::default(),
    });
    engine.process();
    let blocked = engine
        .scene()
        .pattern
        .view()
        .pages
        .as_ref()
        .and_then(|p| p.blocked);
    engine.submit(Command::PreviewPrint {
        paper: None,
        sizes: Box::default(),
    });
    engine.submit(Command::ExportPdf {
        paper: Paper::A4,
        title: None,
        sizes: Box::default(),
    });
    engine.process();
    let events = events(engine);
    let (ready, stopped) = events.iter().fold((false, None), |(r, n), e| match e {
        Event::ExportReady { .. } => (true, n),
        Event::CommandRejected {
            print: Some(why), ..
        } => (r, Some(*why)),
        _ => (r, n),
    });
    if let Some(piece) = refuser {
        let why = Some(NotPrintable::HemRefused { curve, piece });
        assert_eq!(stopped, why, "{what}: the print stops");
        assert_eq!(blocked, why, "{what}: the preview says so");
        assert!(!ready, "{what}");
    } else {
        assert!(ready, "{what}: printed ({stopped:?})");
        assert_eq!(blocked, None, "{what}");
    }
    refuser
}

fn on_the_table(json: &str) -> Engine {
    let mut engine = Engine::new();
    engine.submit(Command::LoadDocument {
        json: json.to_owned(),
    });
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    settle(&mut engine);
    engine
}

/// The reference trousers let down 650 mm at 44, where it fits (740 do; 717 at 38, 695 at 46, 577 at
/// 54), then at 38, 46 and 54: the front refuses it at 54, and then the back does not take it either.
#[test]
fn the_trousers_dropped_at_44_then_larger() {
    let mut engine = on_the_table(TROUSERS);
    size(&mut engine, 44, 1);
    let hem = hem_curve(engine.scene().pattern.view());
    set_drop(&mut engine, hem, 650.0, 2);
    assert_eq!(check(&mut engine, hem, "44"), None, "650 mm fit at 44");
    for (k, s) in (10..).zip([38, 46, 54]) {
        size(&mut engine, s, k);
        let refuser = check(&mut engine, hem, &format!("size {s}"));
        println!("trousers let down 650 mm, size {s}: refused by {refuser:?}");
        assert_eq!(refuser.is_some(), s == 54, "{s}");
    }
    // Shorter, it fits again.
    set_drop(&mut engine, hem, 300.0, 3);
    assert_eq!(check(&mut engine, hem, "54, 300 mm"), None);
}

/// The reference bodice with its waist dropped 500 mm: taken at every size. (Its front refused it at
/// 38 while the sides went on converging past the waist.)
#[test]
fn the_bodice_dropped_at_44_then_smaller() {
    let mut engine = on_the_table(BODICE);
    let hem = hem_curve(engine.scene().pattern.view());
    set_drop(&mut engine, hem, 500.0, 1);
    assert_eq!(check(&mut engine, hem, "44"), None);
    for (k, s) in (10..).zip([38, 40, 42]) {
        size(&mut engine, s, k);
        assert_eq!(check(&mut engine, hem, &format!("size {s}")), None);
    }
}

/// Four panels between the bust and the underbust lines, cut by four verticals: front, sides
/// and back, each with its hem along the underbust line. At three sizes and three drops the
/// line is taken by all four.
#[test]
fn four_panels_take_the_drop_together() {
    let mut engine = Engine::new();
    lines::girth(&mut engine, RefLineKey::Bust, 8);
    lines::girth(&mut engine, RefLineKey::Underbust, 8);
    let bust = lines::line_height(&engine, RefLineKey::Bust);
    let under = lines::line_height(&engine, RefLineKey::Underbust);
    let waist = lines::line_height(&engine, RefLineKey::Waist);
    let (top, bottom) = (bust + 40.0, f32::midpoint(under, waist));
    for angle in [45.0, 135.0, 225.0, 315.0] {
        let nodes = [top, f32::midpoint(bust, under), bottom]
            .map(|y| lines::torso_point(&engine, y, angle));
        lines::add_curve(&mut engine, CurveKind::Geodesic, &nodes, false);
    }
    let y = f32::midpoint(bust, under);
    for angle in [0.0, 90.0, 180.0, 270.0] {
        let id = engine.new_piece_id().expect("ids left");
        let seed = lines::torso_point(&engine, y, angle);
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
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    settle(&mut engine);
    assert_eq!(engine.scene().pattern.view().pieces.len(), 4, "four panels");
    let hem = hem_curve(engine.scene().pattern.view());
    let mut outcomes = Vec::new();
    let mut gesture = 100;
    for s in [38, 44, 54] {
        gesture += 1;
        size(&mut engine, s, gesture);
        for mm in [300.0, 800.0, 1500.0] {
            gesture += 1;
            set_drop(&mut engine, hem, mm, gesture);
            let refuser = check(&mut engine, hem, &format!("size {s}, {mm} mm"));
            outcomes.push((s, mm, refuser));
        }
    }
    println!("four panels (size, drop, refused by): {outcomes:?}");
    assert!(outcomes.iter().all(|o| o.2.is_none()), "{outcomes:?}");
}
