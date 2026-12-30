//! The fly of the trousers as a datum (M8, `docs/plans/M8-patta.md`, T1): the command, its undo to
//! the byte, the file; and that whoever reads the zips reads a zip.

use glam::DVec2;
use mou_core::{
    CentreKind, Closure, ClosureFrom, ClosureKind, Command, CurveId, EdgeKey, Edit, EditLabel,
    Engine, GestureId, Mode, PatternTarget, PointerPhase,
};

const FRONT: CurveId = CurveId::CENTRE_FRONT;
const WAIST: CurveId = CurveId(0);

fn settle(engine: &mut Engine) {
    assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES);
    engine.write_update_json();
}

fn load(name: &str, size: u32) -> Engine {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/golden")
        .join(name)
        .join("project.json");
    let json = std::fs::read_to_string(path).expect("a golden garment");
    let mut engine = Engine::new();
    engine.submit(Command::LoadDocument { json });
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    engine.submit(Command::ApplySize {
        size,
        gesture: GestureId(1),
    });
    settle(&mut engine);
    engine
}

fn of(kind: ClosureKind, mm: Option<f64>) -> Closure {
    let from = ClosureFrom::Start;
    Closure { from, mm, kind }
}

fn edit(engine: &mut Engine, edit: Edit) {
    let gesture = None;
    engine.submit(Command::Edit { edit, gesture });
    settle(engine);
}

fn set(engine: &mut Engine, closure: Option<Closure>) {
    let curve = FRONT;
    edit(engine, Edit::SetClosure { curve, closure });
}

fn get(engine: &Engine) -> Option<Closure> {
    engine.document().edges.closures().get(FRONT)
}

fn set_fly(engine: &mut Engine, curve: CurveId, on: bool, g: u32) {
    let gesture = GestureId(g);
    engine.submit(Command::SetFly { curve, on, gesture });
    settle(engine);
}

fn bytes(engine: &Engine) -> String {
    serde_json::to_string(engine.document()).expect("writes")
}

/// The last step is one, and its undo and redo give the same bytes.
fn one_step(engine: &mut Engine, before: &str, steps: usize) {
    let after = bytes(engine);
    assert_ne!(after, before);
    assert_eq!(engine.history().undo_steps(), steps + 1);
    assert_eq!(engine.history().undo_label(), Some(EditLabel::SetClosure));
    engine.submit(Command::Undo {});
    settle(engine);
    assert_eq!(bytes(engine), before);
    engine.submit(Command::Redo {});
    settle(engine);
    assert_eq!(bytes(engine), after);
}

/// On with nothing there, off, and on again over a zip of any length: one step each.
#[test]
fn the_command_covers_the_zip_and_uncovers_it() {
    let mut engine = load("pantaloni", 44);
    let (before, steps) = (bytes(&engine), engine.history().undo_steps());
    set_fly(&mut engine, FRONT, false, 9);
    assert_eq!(bytes(&engine), before, "nothing to uncover");
    set_fly(&mut engine, FRONT, true, 10);
    assert_eq!(get(&engine), Some(of(ClosureKind::Fly, Some(160.0))));
    one_step(&mut engine, &before, steps);

    let before = bytes(&engine);
    set_fly(&mut engine, FRONT, true, 11);
    assert_eq!(engine.history().undo_steps(), steps + 1, "it has one");
    set_fly(&mut engine, FRONT, false, 12);
    assert_eq!(get(&engine), Some(of(ClosureKind::Zip, Some(160.0))));
    one_step(&mut engine, &before, steps + 1);

    for (g, (zip, fly)) in (20..).zip([
        (Some(130.0), 130.0),
        (Some(40.0), 100.0),
        (Some(260.0), 200.0),
        (None, 160.0),
    ]) {
        set(&mut engine, Some(of(ClosureKind::Zip, zip)));
        let (before, steps) = (bytes(&engine), engine.history().undo_steps());
        set_fly(&mut engine, FRONT, true, g);
        assert_eq!(get(&engine), Some(of(ClosureKind::Fly, Some(fly))));
        one_step(&mut engine, &before, steps);
    }
    // `setZip` takes both away.
    let (curve, on, gesture) = (FRONT, false, GestureId(30));
    engine.submit(Command::SetZip { curve, on, gesture });
    settle(&mut engine);
    assert_eq!(get(&engine), None);
}

#[test]
fn only_the_centre_front_has_a_fly() {
    let mut engine = load("pantaloni", 44);
    let before = bytes(&engine);
    for (g, curve) in (10..).zip([CurveId::CENTRE_BACK, WAIST, CurveId(4000)]) {
        engine.submit(Command::SetFly {
            curve,
            on: true,
            gesture: GestureId(g),
        });
        engine.process();
        let said = engine.write_update_json().unwrap_or_default();
        assert!(said.contains("unknownId"), "{curve:?}: {said}");
        assert_eq!(bytes(&engine), before);
    }
}

/// The centre of a jumpsuit starts at the neck: no fly, the reason is told, and no plain zip in its
/// place. The front is on the fold above the waist, where a zip lets nobody in: it takes one sewn all
/// along.
#[test]
fn a_centre_without_a_zip_that_takes_no_fly_says_so() {
    let mut engine = load("tuta", 44);
    let (before, steps) = (bytes(&engine), engine.history().undo_steps());
    let (curve, on, gesture) = (FRONT, true, GestureId(10));
    engine.submit(Command::SetFly { curve, on, gesture });
    engine.process();
    let said = engine.write_update_json().unwrap_or_default();
    assert!(said.contains("noFly"), "{said}");
    assert_eq!(bytes(&engine), before);
    assert_eq!(engine.history().undo_steps(), steps);
    engine.submit(Command::SetZip { curve, on, gesture });
    settle(&mut engine);
    assert_eq!(bytes(&engine), before, "no zip that shuts the wearer out");
    let pieces: Vec<_> = engine.scene().pattern.seam_pieces().collect();
    for piece in pieces {
        let (edge, kind) = (EdgeKey { piece, curve }, Some(CentreKind::Seam));
        edit(&mut engine, Edit::SetEdgeCentre { edge, kind });
    }
    engine.submit(Command::SetZip { curve, on, gesture });
    settle(&mut engine);
    let zip = get(&engine).expect("a zip");
    assert_eq!(zip.kind, ClosureKind::Zip);
}

/// A tap on "Cerniera" at the centre front of the trousers gives the fly, and the chip says so.
/// Turned off, the zip stays and the chip still offers the fly.
#[test]
fn a_zip_on_the_trousers_is_a_fly() {
    let mut engine = load("pantaloni", 44);
    let (before, steps) = (bytes(&engine), engine.history().undo_steps());
    let (curve, on, gesture) = (FRONT, true, GestureId(10));
    engine.submit(Command::SetZip { curve, on, gesture });
    settle(&mut engine);
    assert_eq!(get(&engine), Some(of(ClosureKind::Fly, Some(160.0))));
    one_step(&mut engine, &before, steps);
    select_front(&mut engine);
    assert_eq!(chip(&engine), (true, Some(true)));
    set_fly(&mut engine, FRONT, false, 12);
    assert_eq!(chip(&engine), (true, Some(false)));
}

/// A garment saved with a plain zip at the centre front opens with it, and is saved as it was.
#[test]
fn trousers_saved_with_a_plain_zip_keep_it() {
    let mut engine = load("pantaloni", 44);
    set(&mut engine, Some(of(ClosureKind::Zip, Some(160.0))));
    let saved = bytes(&engine);
    let mut again = Engine::new();
    let json = saved.clone();
    again.submit(Command::LoadDocument { json });
    again.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    settle(&mut again);
    assert_eq!(get(&again), Some(of(ClosureKind::Zip, Some(160.0))));
    assert_eq!(bytes(&again), saved);
    select_front(&mut again);
    assert_eq!(chip(&again), (true, Some(false)));
}

fn chip(engine: &Engine) -> (bool, Option<bool>) {
    let chip = engine.interaction().closure.expect("the chip");
    (chip.on, chip.fly)
}

fn select_front(engine: &mut Engine) {
    let piece = {
        let view = engine.scene().pattern.view();
        let on = |p: &&mou_core::PatternPieceView| p.edges.iter().any(|e| e.curve == FRONT);
        view.pieces.iter().find(on).expect("the front").id
    };
    let curve = FRONT;
    let target = PatternTarget::Edge { piece, curve };
    for phase in [PointerPhase::Down, PointerPhase::Up] {
        pointer(engine, phase, DVec2::ZERO, target);
    }
    settle(engine);
}

fn pointer(engine: &mut Engine, phase: PointerPhase, at: DVec2, target: PatternTarget) {
    #[allow(clippy::cast_possible_truncation)]
    let at_mm = [at.x as f32, at.y as f32];
    engine.submit(Command::PatternPointer {
        phase,
        gesture: GestureId(77),
        at_mm,
        target,
    });
    engine.process();
    engine.write_update_json();
}

/// The slider of a fly goes in steps from 100 to 200 mm, and it stays a fly.
#[test]
fn the_slider_keeps_a_fly_within_its_bounds() {
    for (by, mm) in [(23.0, 180.0), (900.0, 200.0), (-900.0, 100.0)] {
        let mut engine = load("pantaloni", 44);
        set(&mut engine, Some(of(ClosureKind::Fly, Some(160.0))));
        let (before, steps) = (bytes(&engine), engine.history().undo_steps());
        let view = engine.scene().pattern.view();
        let mark = *view.closure_marks.iter().find(|m| m.slider).expect("one");
        let on = |e: &&mou_core::ClosureEdgeView| (e.piece, e.edge) == (mark.piece, mark.edge);
        let edge = view.closure_edges.iter().find(on).expect("its edge");
        let pair = |a: [f32; 2]| DVec2::new(f64::from(a[0]), f64::from(a[1]));
        let up = edge.chain_mm[1] < edge.chain_mm[0];
        let down = pair(mark.along).normalize() * if up { -1.0 } else { 1.0 };
        let (at, piece) = (pair(mark.at_mm), mark.piece);
        let target = PatternTarget::Closure {
            piece,
            curve: FRONT,
        };
        pointer(&mut engine, PointerPhase::Down, at, target);
        for i in 1..=8 {
            let at = at + down * by * f64::from(i) / 8.0;
            pointer(&mut engine, PointerPhase::Move, at, target);
        }
        pointer(&mut engine, PointerPhase::Up, at + down * by, target);
        settle(&mut engine);
        assert_eq!(get(&engine), Some(of(ClosureKind::Fly, Some(mm))), "{by}");
        one_step(&mut engine, &before, steps);
    }
}

/// The garment opens as with the zip as long: the entry, the stops and the start of the waistband.
#[test]
fn a_fly_opens_as_the_zip_as_long() {
    for size in [38, 44, 54] {
        let [zip, fly] = [ClosureKind::Zip, ClosureKind::Fly].map(|kind| {
            let mut engine = load("pantaloni", size);
            let (curve, mm) = (WAIST, Some(40.0));
            edit(&mut engine, Edit::SetBand { curve, mm });
            set(&mut engine, Some(of(kind, Some(160.0))));
            let pattern = &engine.scene().pattern;
            let own = &pattern.closures().closures;
            assert_eq!((own.len(), own[0].problem), (1, None), "{size}");
            let band = &pattern.bands().bands()[0];
            assert_eq!(band.problem, None, "{size}");
            let start = band.piece.notches[0].origins;
            let marks = pattern.closures().marks.clone();
            (pattern.entry().copied(), marks, start, band.piece.ring_mm)
        });
        assert!(fly.0.is_some() && fly.0 == zip.0, "{size}: the entry");
        assert_eq!(fly.1, zip.1, "{size}: the stops");
        assert_eq!((fly.2, fly.3), (zip.2, zip.3), "{size}: the waistband");
    }
}

/// A file with a fly opens as it was saved; with a zip on the same line it does not open.
#[test]
fn a_file_with_a_fly_goes_round() {
    let mut engine = load("pantaloni", 44);
    set(&mut engine, Some(of(ClosureKind::Fly, Some(160.0))));
    let json = bytes(&engine);
    let entry = r#"{"curve":4294967293,"from":"start","mm":160.0,"kind":"fly"}"#;
    assert_eq!(json.matches(entry).count(), 1, "{json}");
    let mut again = Engine::new();
    again.submit(Command::LoadDocument { json: json.clone() });
    settle(&mut again);
    assert_eq!(bytes(&again), json);

    let zip = entry.replace("fly", "zip");
    let both = json.replace(entry, &format!("{zip},{entry}"));
    let mut refused = Engine::new();
    let empty = bytes(&refused);
    refused.submit(Command::LoadDocument { json: both });
    refused.process();
    assert_eq!(bytes(&refused), empty);
}
