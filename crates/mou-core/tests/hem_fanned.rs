//! A hem lengthened past the point where its sides meet, and opened to a fan: judged on what
//! is cut, the panel opened, never on the panel closed (M7, `docs/plans/M7-orli-note.md`).
//!
//! The long dress with a skirt of eight panels, half a circle ([`panelled_dress`]).

#[allow(dead_code)]
#[path = "common/long_garments.rs"]
mod long_garments;
#[allow(dead_code)]
#[path = "../examples/make_golden.rs"]
mod make_golden;

use glam::DVec2;
use long_garments::{PANEL_FAN_DEG, panelled_dress};
use make_golden::apply_size;
use mou_core::{
    Command, CurveId, EdgeEnd, EdgeKey, Edit, EditLabel, Engine, GestureId, Mode, Paper,
    PatternRefusal, PatternTarget, PatternView, PointerPhase,
};

/// A seam whose sides differ by this much or more cannot be sewn, mm (as `golden.rs`).
const SEAM_TOL_MM: f64 = 1.0;
/// The fan of a piece is that of its line, or more where the piece has more closed, within
/// this, degrees: two of `FAN_TOL_DEG`.
const FAN_DEG: f64 = 0.02;

fn settle(e: &mut Engine) {
    assert!(e.settle() < mou_core::SETTLE_MAX_UPDATES, "never settles");
}

/// What is wrong with the skirt of `e`: refusals, seams that do not match, panels whose fan is
/// less than `fan`.
fn wrong(e: &Engine, hem: CurveId, fan: f64) -> Vec<String> {
    let mut bad = Vec::new();
    let view = e.scene().pattern.view();
    for piece in &view.pieces {
        let name = e.document().pieces.get(piece.id).map_or("?", |p| p.name);
        if let Some(refused) = piece.refused {
            bad.push(format!("{name}: {refused:?}"));
        }
        for edge in piece.edges.iter().filter(|x| x.hem && x.curve == hem) {
            if edge.turn_deg < fan - FAN_DEG {
                bad.push(format!("{name}: a fan of {}", edge.turn_deg));
            }
        }
    }
    for (k, seam) in view.seams.iter().enumerate() {
        let off = (seam.sewn_mm[1] - seam.sewn_mm[0]).abs();
        if off.max(seam.diff_mm.map_or(0.0, f64::abs)) >= SEAM_TOL_MM {
            bad.push(format!("seam {k}: {off:.3} mm off"));
        }
    }
    bad
}

#[test]
fn a_skirt_of_eight_panels_is_half_a_circle() {
    let (mut e, [_, hem]) = panelled_dress();
    let mut bad = Vec::new();
    for (gesture, size) in (300..).zip([38, 40, 42, 44, 46, 48, 50, 52, 54]) {
        apply_size(&mut e, size, gesture);
        settle(&mut e);
        let view = e.scene().pattern.view();
        let edges = || view.pieces.iter().flat_map(|p| &p.edges);
        let of_hem = || edges().filter(|x| x.hem && x.curve == hem);
        let fans: Vec<f64> = of_hem().map(|x| x.turn_deg).collect();
        let wheel = of_hem().map(|x| x.wheel_deg).fold(0.0, f64::max);
        println!("{size}: a wheel of {wheel:.1} degrees, panels {fans:.1?}");
        if wheel < 180.0 - 8.0 * FAN_DEG {
            bad.push(format!("{size}: a wheel of {wheel} degrees"));
        }
        let of_size = wrong(&e, hem, PANEL_FAN_DEG);
        bad.extend(of_size.into_iter().map(|b| format!("{size} {b}")));
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// Sets the fan of `hem`, as the drag of the table does.
fn set_fan(e: &mut Engine, hem: CurveId, deg: Option<f64>, gesture: u32) {
    let edit = Edit::SetHemFan { curve: hem, deg };
    e.apply_line_edit(edit, Some(GestureId(gesture)), EditLabel::SetSpread)
        .expect("a fan in range");
    settle(e);
}

/// The table, its geometry and the bytes of the PDF, empty if the print is stopped.
fn table(e: &mut Engine) -> (PatternView, Vec<f32>, Vec<u8>) {
    settle(e);
    let view = e.scene().pattern.view().clone();
    let geometry = e.pattern_geometry().to_vec();
    e.submit(Command::ExportPdf {
        paper: Paper::A4,
        title: None,
        sizes: Box::default(),
    });
    e.process();
    (view, geometry, e.take_export())
}

/// The table of `e` is the one a new engine computes for its document.
fn assert_as_new(e: &mut Engine, what: &str) {
    let json = serde_json::to_string(e.document()).expect("a document serializes");
    let mut fresh = Engine::new();
    fresh.submit(Command::LoadDocument { json });
    fresh.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    let (view, geometry, pdf) = table(e);
    let (mut fresh_view, fresh_geometry, fresh_pdf) = table(&mut fresh);
    fresh_view.revision = view.revision;
    assert_eq!(view, fresh_view, "{what}: the view");
    assert!(geometry == fresh_geometry, "{what}: the geometry");
    assert!(pdf == fresh_pdf, "{what}: the PDF");
}

/// Whether the hem of `e` is refused.
fn hem_refused(e: &Engine) -> bool {
    let pieces = &e.scene().pattern.view().pieces;
    pieces
        .iter()
        .any(|p| matches!(p.refused, Some(PatternRefusal::HemCrossing { .. })))
}

/// Closed, the panels would cross as they go on: they are turned to go round the hips
/// (`mou_core::scene::cover`), so no fan is refused, whatever came before.
#[test]
fn the_hem_is_taken_whatever_the_fan() {
    let (mut e, [_, hem]) = panelled_dress();
    settle(&mut e);
    let fans = [
        None,
        Some(PANEL_FAN_DEG),
        Some(35.0),
        Some(0.5),
        None,
        Some(5.0),
    ];
    for (gesture, fan) in (50..).zip(fans) {
        set_fan(&mut e, hem, fan, gesture);
        assert!(!hem_refused(&e), "{fan:?}");
        assert_as_new(&mut e, &format!("{fan:?}"));
    }
}

fn pointer(e: &mut Engine, phase: PointerPhase, at: DVec2, target: PatternTarget, gesture: u32) {
    #[allow(clippy::cast_possible_truncation)]
    let at_mm = [at.x as f32, at.y as f32];
    e.submit(Command::PatternPointer {
        phase,
        gesture: GestureId(gesture),
        at_mm,
        target,
    });
    e.process();
}

/// The last point of the hem of the first piece along `hem`, on the table, the direction of the
/// hem there, outwards, and the edge.
fn handle(e: &Engine, hem: CurveId) -> (DVec2, DVec2, EdgeKey) {
    let view = e.scene().pattern.view();
    let geometry = e.pattern_geometry();
    let (piece, edge) = view
        .pieces
        .iter()
        .find_map(|p| Some((p, p.edges.iter().rfind(|x| x.hem && x.curve == hem)?)))
        .expect("a hem");
    let last = 2 * (edge.span.offset + edge.span.count - 1) as usize;
    let point = |k: usize| {
        let at = [
            geometry[k] + piece.at_mm[0],
            geometry[k + 1] + piece.at_mm[1],
        ];
        DVec2::new(f64::from(at[0]), f64::from(at[1]))
    };
    let (end, inner) = (point(last), point(last - 2));
    let edge = EdgeKey {
        piece: piece.id,
        curve: hem,
    };
    (end, (end - inner).normalize(), edge)
}

/// The hem dragged down past the place where the closed panels would cross is not stopped, at
/// any frame, with a fan or without.
#[test]
fn the_hem_of_opened_panels_is_dragged_past_the_crossing() {
    for (fan, gesture) in [(Some(PANEL_FAN_DEG), 60), (None, 61)] {
        let (mut e, [_, hem]) = panelled_dress();
        settle(&mut e);
        let edit = Edit::SetCurveDrop {
            curve: hem,
            mm: 100.0,
        };
        e.apply_line_edit(edit, Some(GestureId(40)), EditLabel::SetHemDrop)
            .expect("a drop in range");
        set_fan(&mut e, hem, fan, 41);
        assert!(!hem_refused(&e), "{fan:?}: 100 mm fit");
        let (at, _, edge) = handle(&e, hem);
        let target = PatternTarget::Edge {
            piece: edge.piece,
            curve: hem,
        };
        pointer(&mut e, PointerPhase::Down, at, target, gesture);
        for k in 1..=16 {
            let to = at + DVec2::new(0.0, 50.0 * f64::from(k));
            pointer(&mut e, PointerPhase::Move, to, target, gesture);
            assert!(!hem_refused(&e), "{fan:?}: step {k}");
        }
        let to = at + DVec2::new(0.0, 800.0);
        pointer(&mut e, PointerPhase::Up, to, target, gesture);
        let mm = e.document().edges.drop(hem);
        println!("the hem of the panels at {fan:?}: dragged to {mm} mm");
        assert!((mm - 900.0).abs() < 1e-9, "{mm}");
        assert_as_new(&mut e, &format!("{fan:?}: dragged to {mm}"));
    }
}

/// The fan dragged out and in again on panels opened before they are lengthened: no frame is
/// refused, dragged all the way in there is none left, and the table is that of the document.
#[test]
fn the_fan_of_opened_panels_is_dragged() {
    let (mut e, [_, hem]) = panelled_dress();
    settle(&mut e);
    let (at, dir, edge) = handle(&e, hem);
    let target = PatternTarget::Spread {
        edge,
        end: EdgeEnd::Last,
    };
    pointer(&mut e, PointerPhase::Down, at, target, 70);
    let mut seen = Vec::new();
    for k in (0..=30).chain((-20..30).rev()) {
        let to = at + 25.0 * f64::from(k) * dir;
        pointer(&mut e, PointerPhase::Move, to, target, 70);
        let fan = e.document().edges.fan(hem);
        seen.push(fan);
        let pieces = &e.scene().pattern.view().pieces;
        assert!(pieces.iter().all(|p| p.refused.is_none()), "{k}: {fan:?}");
    }
    let last = seen.last().copied().flatten();
    assert!(last.is_none_or(|deg| deg < 1.0), "all the way in: {last:?}");
    println!("{seen:?}");
    let widest = seen.iter().flatten().fold(0.0, |a: f64, &b| a.max(b));
    assert!(widest > 2.0 * PANEL_FAN_DEG, "{widest}");
    pointer(&mut e, PointerPhase::Up, at + 100.0 * dir, target, 70);
    assert_as_new(&mut e, "the fan dragged");
}

/// Panels without a fan: the drag opens them from the hem they have.
#[test]
fn panels_without_a_fan_are_opened() {
    let (mut e, [_, hem]) = panelled_dress();
    set_fan(&mut e, hem, None, 80);
    assert!(!hem_refused(&e));
    let (at, dir, edge) = handle(&e, hem);
    let target = PatternTarget::Spread {
        edge,
        end: EdgeEnd::Last,
    };
    pointer(&mut e, PointerPhase::Down, at, target, 81);
    for k in 1..=10 {
        pointer(
            &mut e,
            PointerPhase::Move,
            at + 5.0 * f64::from(k) * dir,
            target,
            81,
        );
    }
    pointer(&mut e, PointerPhase::Up, at + 50.0 * dir, target, 81);
    assert!(e.document().edges.fan(hem).is_some());
    assert!(!hem_refused(&e));
    assert_as_new(&mut e, "opened again");
}
