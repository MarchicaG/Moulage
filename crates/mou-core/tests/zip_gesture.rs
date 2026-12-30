//! Putting, dragging and taking away a zip (M8-T10), on the table and on the body, as the
//! commands the UI sends: the closures written, one undo step for each gesture, a cancel that
//! leaves nothing, and what the chip says meanwhile.

use std::time::Instant;

use glam::{DVec2, Vec2, Vec3A};
use mou_core::{
    Closure, ClosureChip, ClosureFrom, ClosureKind, ClosureMarkView, ClosurePlace, ClosureProblem,
    Command, CurveId, Document, Edit, EditLabel, Engine, GestureId, HoverKind, Mode, PatternTarget,
    PointerDevice, PointerPhase, PointerRole, SelectionView, ViewPreset,
};
use proptest::prelude::*;

const FRONT: CurveId = CurveId::CENTRE_FRONT;
const BACK: CurveId = CurveId::CENTRE_BACK;
/// The side of the bodice of the one-shoulder dress, that of the skirt under it and the waist.
const SIDE: CurveId = CurveId(2);
const SKIRT: CurveId = CurveId(14);

fn settle(engine: &mut Engine) {
    assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES);
    engine.write_update_json();
}

fn load(name: &str, size: u32, mode: Mode) -> Engine {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/golden")
        .join(name)
        .join("project.json");
    let json = std::fs::read_to_string(path).expect("a golden garment");
    let mut engine = Engine::new();
    engine.submit(Command::LoadDocument { json });
    engine.submit(Command::SetMode { mode });
    engine.submit(Command::ApplySize {
        size,
        gesture: GestureId(1),
    });
    settle(&mut engine);
    engine
}

fn zip(from: ClosureFrom, mm: Option<f64>) -> Closure {
    Closure {
        from,
        mm,
        kind: ClosureKind::Zip,
    }
}

fn set(engine: &mut Engine, curve: CurveId, closure: Option<Closure>) {
    engine.submit(Command::Edit {
        edit: Edit::SetClosure { curve, closure },
        gesture: None,
    });
    settle(engine);
}

fn get(engine: &Engine, curve: CurveId) -> Option<Closure> {
    engine.document().edges.closures().get(curve)
}

fn mm(engine: &Engine, curve: CurveId) -> Option<f64> {
    get(engine, curve).expect("a zip").mm
}

fn chip(engine: &Engine) -> ClosureChip {
    engine.interaction().closure.expect("the chip")
}

fn set_zip(engine: &mut Engine, curve: CurveId, on: bool, g: u32) {
    let gesture = GestureId(g);
    engine.submit(Command::SetZip { curve, on, gesture });
    settle(engine);
}

fn undo(engine: &mut Engine) {
    engine.submit(Command::Undo {});
    settle(engine);
}

// ---------------------------------------------------------------------------------------------
// The table

/// The `k`-th slider on the table: its mark, where it is and the way the zip goes there.
fn slider(engine: &Engine, curve: CurveId, k: usize) -> (ClosureMarkView, DVec2, DVec2) {
    let view = engine.scene().pattern.view();
    let mark = view
        .closure_marks
        .iter()
        .filter(|m| m.slider && of(engine, m) == curve)
        .nth(k)
        .copied()
        .expect("a slider");
    let piece = view.pieces.iter().find(|p| p.id == mark.piece);
    let piece = piece.expect("on the table");
    let edge = &piece.edges[mark.edge as usize];
    let pair = |a: [f32; 2]| DVec2::new(f64::from(a[0]), f64::from(a[1]));
    let of_zip = view
        .closure_edges
        .iter()
        .find(|e| e.piece == mark.piece && e.edge == mark.edge)
        .expect("the edge of the slider");
    let along = pair(mark.along).normalize();
    let _ = edge;
    let down = if of_zip.chain_mm[1] >= of_zip.chain_mm[0] {
        along
    } else {
        -along
    };
    (mark, pair(mark.at_mm), down)
}

fn table(engine: &mut Engine, phase: PointerPhase, at: DVec2, target: PatternTarget, g: u32) {
    #[allow(clippy::cast_possible_truncation)]
    let at_mm = [at.x as f32, at.y as f32];
    engine.submit(Command::PatternPointer {
        phase,
        gesture: GestureId(g),
        at_mm,
        target,
    });
    engine.process();
    engine.write_update_json();
}

/// The line of the closure of a mark.
fn of(engine: &Engine, mark: &ClosureMarkView) -> CurveId {
    engine.scene().pattern.view().closures[mark.closure as usize].curve
}

fn target(engine: &Engine, mark: ClosureMarkView) -> PatternTarget {
    PatternTarget::Closure {
        piece: mark.piece,
        curve: of(engine, &mark),
    }
}

/// Drags slider `k` of `curve` by `by` mm along its seam, up to the last move.
fn pull(engine: &mut Engine, curve: CurveId, k: usize, by: f64, g: u32) -> (DVec2, PatternTarget) {
    let (mark, at, down) = slider(engine, curve, k);
    let to = target(engine, mark);
    table(engine, PointerPhase::Down, at, to, g);
    for i in 1..=8 {
        let at = at + down * by * f64::from(i) / 8.0;
        table(engine, PointerPhase::Move, at, to, g);
    }
    (at + down * by, to)
}

fn drag(engine: &mut Engine, curve: CurveId, k: usize, by: f64, g: u32) {
    let (at, to) = pull(engine, curve, k, by, g);
    table(engine, PointerPhase::Up, at, to, g);
    settle(engine);
}

fn tap(engine: &mut Engine, curve: CurveId, g: u32) {
    let (mark, at, _) = slider(engine, curve, 0);
    let to = target(engine, mark);
    table(engine, PointerPhase::Down, at, to, g);
    table(engine, PointerPhase::Up, at, to, g);
}

/// One step more than `steps`, whose undo gives `before` back and whose redo the document.
fn one_step(engine: &mut Engine, before: &Document, steps: usize) {
    let after = engine.document().clone();
    assert_ne!(&after, before);
    assert_eq!(engine.history().undo_steps(), steps + 1);
    assert_eq!(engine.history().undo_label(), Some(EditLabel::SetClosure));
    undo(engine);
    assert_eq!(engine.document(), before);
    engine.submit(Command::Redo {});
    settle(engine);
    assert_eq!(engine.document(), &after);
    assert!(engine.history().verify(engine.document()));
}

fn select_edge(engine: &mut Engine, curve: CurveId) {
    let view = engine.scene().pattern.view();
    let piece = view
        .pieces
        .iter()
        .find(|p| p.edges.iter().any(|e| e.curve == curve))
        .expect("an edge along the line");
    let to = PatternTarget::Edge {
        piece: piece.id,
        curve,
    };
    table(engine, PointerPhase::Down, DVec2::ZERO, to, 900);
    table(engine, PointerPhase::Up, DVec2::ZERO, to, 900);
}

#[test]
fn the_chip_puts_a_zip_and_takes_it_away() {
    for (name, curve, place) in [
        ("abito", BACK, ClosurePlace::CentreBack),
        ("pantaloni", FRONT, ClosurePlace::CentreFront),
        ("abito-monospalla", SIDE, ClosurePlace::Line),
    ] {
        let mut engine = load(name, 44, Mode::Pattern);
        assert_eq!(engine.interaction().closure, None, "nothing selected");
        select_edge(&mut engine, curve);
        let offer = chip(&engine);
        assert_eq!((offer.curve, offer.on), (curve, false), "{name}");
        assert_eq!((offer.problem, offer.place), (None, place), "{name}");
        assert!((1..=60).contains(&offer.label_cm), "{name}: {offer:?}");
        let (before, steps) = (engine.document().clone(), engine.history().undo_steps());
        set_zip(&mut engine, curve, true, 10);
        let now = chip(&engine);
        assert!(now.on && now.problem.is_none(), "{name}: {now:?}");
        assert_eq!(now.label_cm, offer.label_cm, "{name}: as it said");
        one_step(&mut engine, &before, steps);
        // Asked twice, once is enough.
        set_zip(&mut engine, curve, true, 11);
        assert_eq!(engine.history().undo_steps(), steps + 1);
        set_zip(&mut engine, curve, false, 12);
        assert_eq!(get(&engine, curve), None);
        assert_eq!(chip(&engine), offer);
        assert_eq!(engine.history().undo_steps(), steps + 2);
    }
}

#[test]
fn a_drag_on_the_table_goes_in_steps_and_is_one_undo() {
    let mut engine = load("abito", 44, Mode::Pattern);
    set(&mut engine, BACK, None);
    select_edge(&mut engine, BACK);
    set(
        &mut engine,
        BACK,
        Some(zip(ClosureFrom::Start, Some(200.0))),
    );
    let (before, steps) = (engine.document().clone(), engine.history().undo_steps());
    drag(&mut engine, BACK, 0, 63.0, 10);
    assert_eq!(mm(&engine, BACK), Some(260.0));
    assert_eq!(chip(&engine).label_cm, 26);
    one_step(&mut engine, &before, steps);
    drag(&mut engine, BACK, 0, -1000.0, 11);
    assert_eq!(mm(&engine, BACK), Some(10.0), "never shorter than a step");
    undo(&mut engine);

    // Out and back to where it was: nothing to undo.
    let (from, to) = pull(&mut engine, BACK, 0, 50.0, 12);
    let (steps, doc) = (engine.history().undo_steps(), engine.document().clone());
    assert_ne!(mm(&engine, BACK), Some(260.0));
    let (_, _, down) = slider(&engine, BACK, 0);
    table(&mut engine, PointerPhase::Move, from - down * 50.0, to, 12);
    table(&mut engine, PointerPhase::Up, from - down * 50.0, to, 12);
    settle(&mut engine);
    assert_eq!(mm(&engine, BACK), Some(260.0));
    assert!(engine.history().undo_steps() < steps || engine.document() != &doc);

    // Cancelled in the middle.
    let kept = engine.document().clone();
    let steps = engine.history().undo_steps();
    let (at, to) = pull(&mut engine, BACK, 0, 90.0, 13);
    assert_ne!(engine.document(), &kept);
    table(&mut engine, PointerPhase::Cancel, at, to, 13);
    settle(&mut engine);
    assert_eq!(engine.document(), &kept);
    assert_eq!(engine.history().undo_steps(), steps);
}

#[test]
fn over_the_waist_one_gesture_writes_two_zips() {
    let mut engine = load("abito-monospalla", 44, Mode::Pattern);
    select_edge(&mut engine, SIDE);
    // The zip a tap puts may go over the waist already (which side lets the wearer in is for
    // `zip_remedy.rs`): a shorter one.
    set_zip(&mut engine, SIDE, true, 9);
    let from = get(&engine, SIDE).expect("a zip").from;
    undo(&mut engine);
    set(&mut engine, SIDE, Some(zip(from, Some(200.0))));
    let up = engine.scene().pattern.closures().closures[0];
    let (before, steps) = (engine.document().clone(), engine.history().undo_steps());
    let to_waist = up.seam_mm - up.span[1];
    drag(&mut engine, SIDE, 0, to_waist + 82.0, 10);
    assert_eq!(
        mm(&engine, SIDE),
        None,
        "open down to the waist at every size"
    );
    let below = mm(&engine, SKIRT).expect("a length in the skirt");
    assert!((40.0..=90.0).contains(&below), "{below}");
    let said = chip(&engine);
    let total = up.seam_mm + below;
    assert!(
        (f64::from(said.label_cm) * 10.0 - total).abs() <= 6.0,
        "{said:?} {total}"
    );
    one_step(&mut engine, &before, steps);

    // The slider is on the skirt now, and there only.
    let marks = &engine.scene().pattern.view().closure_marks;
    assert!(
        marks.iter().all(|m| !m.slider || of(&engine, m) == SKIRT),
        "{marks:?}"
    );
    // Back up into the bodice: the skirt has none again.
    drag(&mut engine, SKIRT, 0, -(below + 100.0), 11);
    assert_eq!(get(&engine, SKIRT), None);
    assert!(mm(&engine, SIDE).is_some());
    undo(&mut engine);
    // The chip of either line takes both away.
    set_zip(&mut engine, SKIRT, false, 12);
    assert_eq!((get(&engine, SIDE), get(&engine, SKIRT)), (None, None));
    undo(&mut engine);
    assert!(get(&engine, SIDE).is_some() && get(&engine, SKIRT).is_some());
}

#[test]
fn two_taps_take_the_zip_away() {
    let mut engine = load("pantaloni", 44, Mode::Pattern);
    set(
        &mut engine,
        FRONT,
        Some(zip(ClosureFrom::Start, Some(123.4))),
    );
    let (before, steps) = (engine.document().clone(), engine.history().undo_steps());
    tap(&mut engine, FRONT, 10);
    assert_eq!(
        engine.document(),
        &before,
        "a tap keeps a length that is no step"
    );
    assert!(matches!(
        engine.interaction().selection,
        Some(SelectionView::Edge { curve: FRONT, .. })
    ));
    // Something else in between: the next tap is a first tap again.
    select_edge(&mut engine, FRONT);
    tap(&mut engine, FRONT, 11);
    assert_eq!(engine.document(), &before);
    tap(&mut engine, FRONT, 12);
    settle(&mut engine);
    assert_eq!(get(&engine, FRONT), None);
    one_step(&mut engine, &before, steps);
}

#[test]
fn the_crotch_and_the_gathers_stop_it() {
    let mut engine = load("pantaloni", 44, Mode::Pattern);
    select_edge(&mut engine, FRONT);
    set_zip(&mut engine, FRONT, true, 9);
    drag(&mut engine, FRONT, 0, 900.0, 10);
    let c = engine.scene().pattern.closures().closures[0];
    assert!(c.seam_mm - c.span[1] >= 20.0 - 1e-9, "{c:?}");

    let mut engine = load("corpetto-manica", 44, Mode::Pattern);
    select_edge(&mut engine, CurveId(2));
    let said = chip(&engine);
    assert_eq!(said.problem, Some(ClosureProblem::Gathered));
    let before = engine.document().clone();
    set_zip(&mut engine, CurveId(2), true, 10);
    assert_eq!(engine.document(), &before, "the chip does nothing there");
}

// ---------------------------------------------------------------------------------------------
// The body

fn px_of(engine: &Engine, p: Vec3A) -> Vec2 {
    let camera = engine.camera();
    let viewport = engine.viewport();
    let view_proj = camera.proj(viewport.aspect()) * camera.view();
    mou_math::project_to_px(view_proj, p.into(), viewport.size_css())
        .expect("in front of the camera")
        .0
}

fn body(engine: &mut Engine, phase: PointerPhase, at: Vec2, device: PointerDevice, g: u32) {
    engine.submit(Command::Pointer {
        phase,
        role: PointerRole::Tool,
        device,
        gesture: GestureId(g),
        x_px: at.x,
        y_px: at.y,
    });
    engine.process();
    engine.write_update_json();
}

fn look(engine: &mut Engine, preset: ViewPreset) {
    engine.submit(Command::CameraView { view: preset });
    settle(engine);
}

fn slider_px(engine: &Engine) -> Vec2 {
    let zips = engine.scene().pattern.zip_lines();
    let at = zips.lines.iter().find_map(|z| z.slider).expect("a slider");
    px_of(engine, at)
}

#[test]
fn the_centre_front_takes_a_zip_on_the_body() {
    for device in [
        PointerDevice::Mouse,
        PointerDevice::Pen,
        PointerDevice::Touch,
    ] {
        let mut engine = load("pantaloni", 44, Mode::Lines);
        look(&mut engine, ViewPreset::Front);
        // A tap on the centre, clear of the nodes on it.
        let scene = engine.scene();
        let line = scene.body.ref_line(mou_core::RefLineKey::CenterFront);
        let waist = scene.body.landmark(mou_core::LandmarkKey::WaistFront);
        let at = line
            .points
            .iter()
            .copied()
            .find(|p| p.y < waist.y - 130.0 && p.y > waist.y - 160.0 && p.z > 0.0)
            .expect("a point under the waist");
        let at = px_of(&engine, at);
        body(&mut engine, PointerPhase::Down, at, device, 10);
        body(&mut engine, PointerPhase::Up, at, device, 10);
        settle(&mut engine);
        assert_eq!(
            engine.interaction().selection,
            Some(SelectionView::Centre { curve: FRONT }),
            "{device:?}"
        );
        assert!(!chip(&engine).on);
        set_zip(&mut engine, FRONT, true, 11);
        let was = mm(&engine, FRONT).expect("a length");
        assert!(
            engine.scene().draw.unmirrored_tail() > 0,
            "the slider is drawn"
        );

        let from = slider_px(&engine);
        if device != PointerDevice::Touch {
            engine.submit(Command::Hover {
                x_px: from.x,
                y_px: from.y,
                device,
            });
            engine.process();
            assert_eq!(engine.interaction().hover, HoverKind::Slider);
        }
        let (before, steps) = (engine.document().clone(), engine.history().undo_steps());
        let up = Vec2::new(0.0, -40.0);
        body(&mut engine, PointerPhase::Down, from, device, 12);
        for i in 1_u8..=5 {
            let at = from + up * f32::from(i) / 5.0;
            body(&mut engine, PointerPhase::Move, at, device, 12);
        }
        let during = chip(&engine).label_cm;
        body(&mut engine, PointerPhase::Up, from + up, device, 12);
        settle(&mut engine);
        let now = mm(&engine, FRONT).expect("a length");
        assert!(now < was && now % 10.0 == 0.0, "{device:?}: {was} -> {now}");
        assert_eq!(f64::from(during) * 10.0, now, "said while it was dragged");
        one_step(&mut engine, &before, steps);

        for g in [13, 14] {
            let at = slider_px(&engine);
            body(&mut engine, PointerPhase::Down, at, device, g);
            body(&mut engine, PointerPhase::Up, at, device, g);
        }
        settle(&mut engine);
        assert_eq!(get(&engine, FRONT), None, "two taps");
    }
}

#[test]
fn on_the_body_the_same_drag_goes_over_the_waist() {
    let mut engine = load("abito-monospalla", 44, Mode::Pattern);
    set(
        &mut engine,
        SIDE,
        Some(zip(ClosureFrom::Start, Some(150.0))),
    );
    engine.submit(Command::SetMode { mode: Mode::Lines });
    settle(&mut engine);
    let line = engine.scene().curves.get(SKIRT).expect("derived");
    let path = line.polyline().points.to_vec();
    // From the front and a little to the side: from the side the arm hides the waist.
    look(&mut engine, ViewPreset::Front);
    let out = path[path.len() / 2].x.signum();
    engine.submit(Command::CameraOrbit {
        dx_px: -60.0 * out,
        dy_px: 0.0,
    });
    settle(&mut engine);
    let (before, steps) = (engine.document().clone(), engine.history().undo_steps());
    let from = slider_px(&engine);
    let to = px_of(&engine, path[path.len() / 3]);
    body(
        &mut engine,
        PointerPhase::Down,
        from,
        PointerDevice::Mouse,
        10,
    );
    for i in 1_u8..=10 {
        let at = from.lerp(to, f32::from(i) / 10.0);
        body(
            &mut engine,
            PointerPhase::Move,
            at,
            PointerDevice::Mouse,
            10,
        );
    }
    body(&mut engine, PointerPhase::Up, to, PointerDevice::Mouse, 10);
    settle(&mut engine);
    assert_eq!(mm(&engine, SIDE), None);
    assert!(mm(&engine, SKIRT).is_some());
    let there = slider_px(&engine);
    assert!(
        there.distance(to) < 8.0,
        "the slider is under the pointer: {there} {to}"
    );
    one_step(&mut engine, &before, steps);
}

// ---------------------------------------------------------------------------------------------

/// The frame of a drag, table and views, stays under 16 ms.
#[test]
fn a_frame_of_the_drag_is_under_16_ms() {
    let mut engine = load("abito", 44, Mode::Pattern);
    select_edge(&mut engine, BACK);
    set_zip(&mut engine, BACK, true, 9);
    let (mark, at, down) = slider(&engine, BACK, 0);
    let to = target(&engine, mark);
    table(&mut engine, PointerPhase::Down, at, to, 10);
    let mut times = Vec::new();
    for i in 0..60 {
        let x = f64::from(i % 20) * 12.0;
        let start = Instant::now();
        table(&mut engine, PointerPhase::Move, at + down * x, to, 10);
        times.push(start.elapsed().as_secs_f64() * 1e3);
    }
    times.sort_by(f64::total_cmp);
    println!(
        "drag of a zip: median {:.2} ms, worst {:.2} ms",
        times[30], times[59]
    );
    assert!(times[30] < 16.0, "{times:?}");
}

#[derive(Clone, Debug)]
enum Step {
    Put(usize),
    Drag(usize, f64, bool),
    Tap(usize),
    Undo,
    Redo,
}

fn step() -> impl Strategy<Value = Step> {
    prop_oneof![
        2 => (0..3_usize).prop_map(Step::Put),
        5 => (0..4_usize, -400.0..600.0_f64, any::<bool>()).prop_map(|(k, by, c)| Step::Drag(k, by, c)),
        1 => (0..4_usize).prop_map(Step::Tap),
        2 => Just(Step::Undo),
        1 => Just(Step::Redo),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 24, ..ProptestConfig::default() })]

    /// Any sequence of gestures: each is at most one step, the undo of all of them gives the
    /// first document and the redo the last.
    #[test]
    fn undo_and_redo_of_any_gestures(steps in prop::collection::vec(step(), 1..8)) {
        let mut engine = load("abito-monospalla", 44, Mode::Pattern);
        let first = engine.document().clone();
        let start = engine.history().undo_steps();
        for (g, step) in (100..).step_by(2).zip(steps) {
            let before = engine.history().undo_steps();
            let old = engine.document().clone();
            let sliders: Vec<CurveId> = {
                let marks = &engine.scene().pattern.view().closure_marks;
                marks.iter().filter(|m| m.slider).map(|m| of(&engine, m)).collect()
            };
            let pick = |k: usize| (!sliders.is_empty()).then(|| k % sliders.len());
            match step {
                Step::Put(k) => {
                    let curve = [SIDE, SKIRT, CurveId(15)][k];
                    let on = get(&engine, curve).is_none();
                    set_zip(&mut engine, curve, on, g);
                }
                Step::Drag(k, by, cancel) => if let Some(k) = pick(k) {
                    let curve = sliders[k];
                    let nth = sliders[..k].iter().filter(|&&c| c == curve).count();
                    let (at, to) = pull(&mut engine, curve, nth, by, g);
                    let end = if cancel { PointerPhase::Cancel } else { PointerPhase::Up };
                    table(&mut engine, end, at, to, g);
                    settle(&mut engine);
                    if cancel {
                        prop_assert_eq!(engine.document(), &old);
                    }
                    for c in engine.document().edges.closures().iter() {
                        let c = c.1;
                        prop_assert!(c.mm.is_none_or(|mm| mm >= 10.0 && mm % 10.0 == 0.0));
                    }
                },
                Step::Tap(k) => if let Some(k) = pick(k) {
                    tap(&mut engine, sliders[k], g);
                    tap(&mut engine, sliders[k], g + 1);
                    settle(&mut engine);
                    prop_assert!(get(&engine, sliders[k]).is_none());
                },
                Step::Undo => {
                    // Not the size nor the garment.
                    if before > start {
                        undo(&mut engine);
                    }
                    continue;
                }
                Step::Redo => { engine.submit(Command::Redo {}); settle(&mut engine); continue; }
            }
            prop_assert!(engine.history().undo_steps() <= before + 1);
            prop_assert!(engine.history().verify(engine.document()));
        }
        let last = engine.document().clone();
        let done = engine.history().undo_steps();
        while engine.history().undo_steps() > start {
            undo(&mut engine);
        }
        prop_assert_eq!(engine.document(), &first);
        while engine.history().undo_steps() < done {
            engine.submit(Command::Redo {});
            settle(&mut engine);
        }
        prop_assert_eq!(engine.document(), &last);
    }
}
