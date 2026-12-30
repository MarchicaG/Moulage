//! The curves of the document derived in the engine (T22, D27).

#[path = "common/lines.rs"]
mod lines;

use std::sync::atomic::{AtomicU64, Ordering};

use mou_core::{
    Command, CurveId, Edit, EditLabel, Engine, GestureId, Measurement, Mode, RefLineKey, UiUpdate,
};
use mou_mesh::PathPoint;

fn update(engine: &mut Engine) -> Option<UiUpdate> {
    engine
        .write_update_json()
        .map(|json| serde_json::from_str(json).expect("a valid update"))
}

/// A clock that moves 2.5 ms at every reading: the cap of 4 ms lets one stale curve through
/// per update, whatever the machine.
fn slow_clock() -> f64 {
    static TICKS: AtomicU64 = AtomicU64::new(0);
    // A few thousand ticks: exact in f64.
    #[allow(clippy::cast_precision_loss)]
    let ticks = TICKS.fetch_add(1, Ordering::Relaxed) as f64;
    ticks * 2.5
}

/// Everything derived for one curve, bit for bit.
#[derive(Debug, PartialEq)]
struct Derived {
    id: CurveId,
    points: Vec<PathPoint>,
    closed: bool,
    node_index: Vec<u32>,
    polyline: Vec<[u32; 3]>,
    length: u64,
    stale: bool,
}

fn derived(engine: &Engine) -> Vec<Derived> {
    engine
        .scene()
        .curves
        .curves()
        .iter()
        .map(|c| Derived {
            id: c.id(),
            points: c.path().path.points.clone(),
            closed: c.path().path.closed,
            node_index: c.path().node_index.clone(),
            polyline: c
                .polyline()
                .points
                .iter()
                .map(|p| p.to_array().map(f32::to_bits))
                .collect(),
            length: c.length_mm().to_bits(),
            stale: c.stale(),
        })
        .collect()
}

/// A new engine with the measurements and the lines of `from`, evaluated from scratch.
fn from_scratch(from: &Engine) -> Engine {
    let mut engine = Engine::new();
    for (key, value_mm) in from.document().avatar.measurements.iter() {
        engine.submit(Command::Edit {
            edit: Edit::SetMeasurement { key, value_mm },
            gesture: None,
        });
    }
    engine.process();
    let doc = &from.document().lines;
    for (&id, &at) in doc.node_ids().iter().zip(doc.node_anchors()) {
        engine
            .apply_line_edit(Edit::AddNode { id, at }, None, EditLabel::DrawLine)
            .expect("a node of the document");
    }
    for curve in doc.curves() {
        let edit = Edit::AddCurve {
            id: curve.id,
            kind: curve.kind,
            nodes: curve.nodes.to_vec(),
        };
        engine
            .apply_line_edit(edit, None, EditLabel::DrawLine)
            .expect("a curve of the document");
    }
    engine.process();
    engine
}

#[test]
fn curves_are_evaluated_on_the_body() {
    let mut engine = Engine::new();
    engine.process();
    let (princess, nodes) = lines::princess(&mut engine, true);
    let (waist, _) = lines::girth(&mut engine, RefLineKey::Waist, 6);
    engine.process();

    let curves = &engine.scene().curves;
    let body = &engine.scene().body;
    let curve = curves.get(princess).expect("derived");
    assert!(!curve.stale());
    assert_eq!(curve.error(), None);
    curve
        .path()
        .path
        .validate(body.topology())
        .expect("a valid path");
    assert_eq!(curve.path().node_index.len(), nodes.len());
    // From shoulder to waist over the bust: a few tens of centimetres.
    assert!(
        (250.0..600.0).contains(&curve.length_mm()),
        "{}",
        curve.length_mm()
    );
    let ring = curves.get(waist).expect("derived");
    assert!(ring.polyline().closed);
    let waist_mm = body.actual_mm(Measurement::Waist);
    // A soft curve through six points of the waist line is close to its length.
    assert!(
        (ring.length_mm() - waist_mm).abs() < 0.1 * waist_mm,
        "{} for a waist of {waist_mm}",
        ring.length_mm()
    );

    let u = update(&mut engine).expect("an update");
    let view = u.lines.expect("the lines section");
    assert_eq!(view.curves.len(), 2);
    for c in &view.curves {
        assert!(!c.stale);
        assert!(c.length_mm > 0.0);
        let exact = engine.scene().curves.get(c.id).unwrap().length_mm();
        // The exact length is sent, and read back bit for bit (`float_roundtrip`).
        assert_eq!(
            c.length_mm.to_bits(),
            exact.to_bits(),
            "{} sent for {exact}",
            c.length_mm
        );
    }
}

#[test]
fn adding_moving_and_removing_a_curve_evaluates_only_that_one() {
    let mut engine = Engine::new();
    let (a, a_nodes) = lines::princess(&mut engine, true);
    let (b, _) = lines::princess(&mut engine, false);
    engine.process();
    let count = |engine: &Engine| engine.scene().curves.evaluations();
    let polyline_of = |engine: &Engine, id| {
        engine
            .scene()
            .curves
            .get(id)
            .unwrap()
            .polyline()
            .points
            .to_vec()
    };
    let b_before = polyline_of(&engine, b);
    let a_before = polyline_of(&engine, a);

    // Moving the bust node of A.
    let before = count(&engine);
    let at = lines::line_at(&engine, RefLineKey::Bust, 0.1);
    lines::move_node(&mut engine, a_nodes[1], at, 7);
    engine.process();
    assert_eq!(count(&engine) - before, 1);
    assert_ne!(polyline_of(&engine, a), a_before);
    assert_eq!(polyline_of(&engine, b), b_before);

    // Adding C.
    let before = count(&engine);
    let (c, c_nodes) = lines::girth(&mut engine, RefLineKey::Hips, 5);
    engine.process();
    assert_eq!(count(&engine) - before, 1);
    assert!(engine.scene().curves.get(c).is_some());

    // Removing C: nothing to evaluate, the others stay.
    let before = count(&engine);
    let a_now = polyline_of(&engine, a);
    engine
        .apply_line_edit(Edit::RemoveCurve { id: c }, None, EditLabel::DeleteLine)
        .unwrap();
    for id in c_nodes.into_iter().skip(1) {
        engine
            .apply_line_edit(Edit::RemoveNode { id }, None, EditLabel::DeleteLine)
            .unwrap();
    }
    engine.process();
    assert_eq!(count(&engine), before);
    assert!(engine.scene().curves.get(c).is_none());
    assert_eq!(polyline_of(&engine, a), a_now);
    assert_eq!(polyline_of(&engine, b), b_before);

    // Idle frames evaluate nothing and leave the draw list alone.
    let draw = engine.scene().draw.revision();
    engine.process();
    engine.process();
    assert_eq!(count(&engine), before);
    assert_eq!(engine.scene().draw.revision(), draw);
}

#[test]
fn a_new_size_draws_every_curve_at_once_then_exact_within_the_cap() {
    let mut engine = Engine::new();
    engine.set_clock(Some(slow_clock));
    let curves = lines::ten_curves(&mut engine);
    assert_eq!(curves.len(), 10);
    engine.process();
    assert_eq!(engine.curves_pending(), 0);
    for curve in engine.scene().curves.curves() {
        assert_eq!(curve.error(), None, "curve {:?}", curve.id());
    }
    let old = derived(&engine);
    update(&mut engine);

    engine.submit(Command::ApplySize {
        size: 54,
        gesture: GestureId(1),
    });
    engine.process();
    let pending = engine.curves_pending();
    assert!(pending >= 8, "{pending} stale curves after one update");
    // Every curve is on the new body at once: its nodes are where their anchors are now.
    let body = &engine.scene().body;
    let surface = body.surface();
    for (curve, old) in engine.scene().curves.curves().iter().zip(&old) {
        let line = engine.document().lines.curve(curve.id()).unwrap();
        // The closing repetition of a closed curve is its first node.
        let distinct = curve.path().node_index.len();
        for (k, node) in line.nodes.iter().take(distinct).enumerate() {
            let at = engine.document().lines.node(*node).unwrap();
            let expected = body
                .surface_point(at)
                .unwrap()
                .position(surface.topo, surface.pos);
            let index = curve.path().node_index[k] as usize % curve.polyline().points.len();
            let drawn = curve.polyline().points[index];
            assert!(
                drawn.distance(expected) < 1e-3,
                "curve {:?} node {k}: {drawn} for {expected}",
                curve.id()
            );
        }
        if curve.stale() {
            assert_eq!(curve.path().path.points, old.points, "the previous path");
        }
    }
    let view = update(&mut engine).unwrap().lines.expect("lengths changed");
    let stale = view.curves.iter().filter(|c| c.stale).count();
    assert_eq!(u32::try_from(stale).unwrap(), pending);

    let mut frames = 1;
    while engine.curves_pending() > 0 {
        engine.process();
        frames += 1;
        assert!(frames <= 10, "at least one curve per update");
    }
    assert!(frames > 1, "the cap spread the work");
    let view = update(&mut engine).unwrap().lines.expect("the last ones");
    assert!(view.curves.iter().all(|c| !c.stale && c.length_mm > 0.0));

    // The same as evaluating everything from scratch on the new body.
    let scratch = from_scratch(&engine);
    assert_eq!(derived(&engine), derived(&scratch));
}

#[test]
fn undo_and_redo_keep_the_curves_on_the_document() {
    let mut engine = Engine::new();
    lines::ten_curves(&mut engine);
    engine.process();
    let (princess, nodes) = lines::princess(&mut engine, true);
    engine.process();
    for (gesture, fraction) in [(20, 0.12), (21, 0.14)] {
        let at = lines::line_at(&engine, RefLineKey::Bust, fraction);
        lines::move_node(&mut engine, nodes[1], at, gesture);
        engine.submit(Command::EndGesture {
            gesture: GestureId(gesture),
        });
        engine.process();
    }
    let moved = derived(&engine);

    engine.submit(Command::Undo {});
    engine.process();
    assert_eq!(derived(&engine), derived(&from_scratch(&engine)));
    engine.submit(Command::Undo {});
    engine.submit(Command::Undo {});
    engine.process();
    assert!(engine.scene().curves.get(princess).is_none());
    assert_eq!(derived(&engine), derived(&from_scratch(&engine)));
    for _ in 0..3 {
        engine.submit(Command::Redo {});
    }
    engine.process();
    assert_eq!(derived(&engine), moved);
}

#[test]
fn the_draw_list_follows_the_mode_the_highlight_and_the_selection() {
    let mut engine = Engine::new();
    let (princess, nodes) = lines::princess(&mut engine, true);
    engine.process();
    let princess_segs = engine
        .scene()
        .curves
        .get(princess)
        .unwrap()
        .polyline()
        .points
        .len()
        - 1;
    let segs = |engine: &Engine| engine.scene().draw.segs.len();

    let unmirrored = |engine: &Engine| engine.scene().draw.unmirrored() as usize;

    // Body mode: the curves only, all of them reflected with the mirror (M3-T15).
    assert_eq!(segs(&engine), princess_segs);
    assert_eq!(unmirrored(&engine), 0);

    // The ring of a measurement lights up: symmetric, not reflected.
    engine.submit(Command::HighlightMeasurement {
        key: Some(Measurement::Waist),
    });
    engine.process();
    let ring = engine.scene().body.measure_line(Measurement::Waist);
    assert!(ring.closed);
    assert_eq!(segs(&engine), ring.points.len() + princess_segs);
    assert_eq!(unmirrored(&engine), ring.points.len());
    engine.submit(Command::HighlightMeasurement { key: None });

    // Lines mode: references, curves, and two discs per node.
    engine.submit(Command::SetMode { mode: Mode::Lines });
    engine.process();
    let body = &engine.scene().body;
    let references: usize = RefLineKey::ALL
        .iter()
        .map(|&key| {
            let line = body.ref_line(key);
            line.points.len() - usize::from(!line.closed)
        })
        .sum();
    assert_eq!(
        segs(&engine),
        references + princess_segs + 2 * nodes.len(),
        "references, the curve, the nodes"
    );
    // The references are not reflected; the curve and the nodes are.
    assert_eq!(unmirrored(&engine), references);
    let discs = &engine.scene().draw.segs[segs(&engine) - 2 * nodes.len()..];
    assert!(
        discs
            .iter()
            .all(|d| d.a.map(f32::to_bits) == d.b.map(f32::to_bits)),
        "a node is a disc"
    );

    // Nothing changed: no rebuild.
    let revision = engine.scene().draw.revision();
    engine.process();
    assert_eq!(engine.scene().draw.revision(), revision);
    engine.submit(Command::SetMode { mode: Mode::Body });
    engine.process();
    assert_ne!(engine.scene().draw.revision(), revision);
    assert_eq!(segs(&engine), princess_segs);
}

/// After a new size, one update without a clock evaluates every stale curve exactly once: the
/// scene is then what a new scene computes from scratch (M2-T09 found curves skipped).
#[test]
fn without_a_clock_one_update_evaluates_every_stale_curve_once() {
    let mut engine = Engine::new();
    let curves = lines::ten_curves(&mut engine);
    engine.process();
    assert_eq!(engine.curves_pending(), 0);
    for size in [54, 38, 44] {
        let before = engine.scene().curves.evaluations();
        engine.submit(Command::ApplySize {
            size,
            gesture: GestureId(size),
        });
        engine.process();
        assert_eq!(engine.curves_pending(), 0, "size {size}");
        let evaluated = engine.scene().curves.evaluations() - before;
        assert_eq!(evaluated, curves.len() as u64, "size {size}: once each");
        assert_eq!(
            derived(&engine),
            derived(&from_scratch(&engine)),
            "size {size}"
        );
    }
}

/// A clock that moves 1.5 ms at every reading: the cap of 4 ms lets two stale curves through
/// per update. Only [`a_dragged_size_slider_starves_no_curve`] reads it.
fn two_per_update_clock() -> f64 {
    static TICKS: AtomicU64 = AtomicU64::new(0);
    #[allow(clippy::cast_precision_loss)]
    let ticks = TICKS.fetch_add(1, Ordering::Relaxed) as f64;
    ticks * 1.5
}

/// With the cap interrupting every round and a new body at every update (a slider dragged),
/// the stale curves are evaluated in turn: each one within `ceil(count / 2)` updates, none
/// twice in one update, and once the slider stops the rest follow without skipping any.
#[test]
fn a_dragged_size_slider_starves_no_curve() {
    let mut engine = Engine::new();
    engine.set_clock(Some(two_per_update_clock));
    let curves = lines::ten_curves(&mut engine);
    engine.process();
    assert_eq!(engine.curves_pending(), 0);
    let count = curves.len();
    let window = count.div_ceil(2);
    let mut last = vec![0_usize; count];
    for frame in 1..=3 * window {
        let before = engine.scene().curves.evaluations();
        engine.submit(Command::ApplySize {
            size: if frame % 2 == 0 { 38 } else { 54 },
            gesture: GestureId(1),
        });
        engine.process();
        assert_eq!(
            engine.scene().curves.evaluations() - before,
            2,
            "frame {frame}"
        );
        for (k, curve) in engine.scene().curves.curves().iter().enumerate() {
            if !curve.stale() {
                last[k] = frame;
            }
            assert!(
                frame - last[k] < window,
                "curve {k} not evaluated since frame {} (frame {frame})",
                last[k]
            );
        }
    }
    // The slider stops: the rest come in turn, two per update.
    let pending = engine.curves_pending() as usize;
    let before = engine.scene().curves.evaluations();
    let mut frames = 0;
    while engine.curves_pending() > 0 {
        engine.update_graph();
        frames += 1;
        assert!(
            frames <= pending.div_ceil(2),
            "{frames} updates for {pending} curves"
        );
    }
    assert_eq!(
        engine.scene().curves.evaluations() - before,
        pending as u64,
        "each stale curve once"
    );
    assert_eq!(derived(&engine), derived(&from_scratch(&engine)));
}
