//! A zip put on a seam starts from the end where the body goes in, never from a hem: what the
//! check "can it be put on?" proposes, and what a tap puts where it proposes nothing.

use std::path::Path;

use mou_core::closures::ClosureFrom;
use mou_core::{ClosureProblem, Command, CurveId, Edit, Engine, GestureId, LandmarkKey, Mode};

/// The garments with a border below the hips.
const LONG: [&str; 12] = [
    "abito",
    "abito-chemisier",
    "abito-lungo",
    "abito-monospalla",
    "abito-volant",
    "gonna",
    "gonna-guidata",
    "gonna-piega",
    "gonna-volant",
    "pantaloni",
    "pantaloni-patta",
    "tuta",
];

fn settle(engine: &mut Engine) {
    assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES);
}

fn open(name: &str, size: u32) -> Engine {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/golden")
        .join(name)
        .join("project.json");
    let mut engine = Engine::new();
    let json = std::fs::read_to_string(path).expect("a golden garment");
    engine.submit(Command::LoadDocument { json });
    let gesture = GestureId(1);
    engine.submit(Command::ApplySize { size, gesture });
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    settle(&mut engine);
    engine
}

/// The heights of the two ends of a line on the body, mm: as drawn, first and last.
fn heights(engine: &Engine, curve: CurveId) -> [f32; 2] {
    let line = engine.document().lines.curve(curve).expect("a line");
    let body = &engine.scene().body;
    let at = |i: usize| {
        let node = engine.document().lines.node(line.nodes[i]).expect("a node");
        let point = body.surface_point(node).expect("on the body");
        point.position(body.topology(), body.positions()).y
    };
    [at(0), at(line.nodes.len() - 1)]
}

#[test]
fn no_zip_starts_from_a_hem() {
    let (mut put, mut refused) = (0, 0);
    for (name, size) in LONG.into_iter().flat_map(|n| [(n, 40), (n, 48)]) {
        let mut engine = open(name, size);
        let below = engine.scene().body.landmark(LandmarkKey::Crotch).y;
        let curves = engine.document().lines.curve_ids().to_vec();
        for curve in curves {
            let line = engine.document().lines.curve(curve).expect("a line");
            if line.is_closed() || engine.document().edges.closures().get(curve).is_some() {
                continue;
            }
            let ends = heights(&engine, curve);
            let low = usize::from(ends[0] >= ends[1]);
            // Down to a hem, from well above it.
            if ends[low] > below || ends[1 - low] - ends[low] < 100.0 {
                continue;
            }
            let steps = engine.history().undo_steps();
            engine.submit(Command::SelectCurve { id: curve });
            settle(&mut engine);
            let chip = engine.interaction().closure;
            let shut = chip.is_some_and(|c| c.problem == Some(ClosureProblem::ShutOut));
            refused += usize::from(shut);
            let gesture = GestureId(9);
            let on = true;
            // One that alone would shut the wearer out goes in after that of the centre that opens now.
            engine.submit(Command::SelectCurve { id: curve });
            settle(&mut engine);
            let first = engine.interaction().closure.and_then(|c| c.opens);
            if let Some(first) = first {
                let (curve, gesture) = (first, GestureId(8));
                engine.submit(Command::SetZip { curve, on, gesture });
                settle(&mut engine);
            }
            engine.submit(Command::SetZip { curve, on, gesture });
            settle(&mut engine);
            let zip = engine.document().edges.closures().get(curve);
            assert!(
                !shut || first.is_some() || zip.is_none(),
                "{name} at {size}: {curve:?}"
            );
            if let Some(zip) = zip {
                put += 1;
                let from = [ClosureFrom::Start, ClosureFrom::End][1 - low];
                assert_eq!(zip.from, from, "{name} at {size}: {curve:?} {ends:?}");
            }
            while engine.history().undo_steps() > steps {
                engine.submit(Command::Undo {});
                settle(&mut engine);
            }
        }
    }
    // A leg open along its side in place of the centre lets nobody in: refused before the tap (D224).
    assert!(put >= 8 && put + refused >= 16, "{put} {refused}");
}

/// The shirt made longer, down over the hips: its side is sewn under the arm and open at the hem
/// alone. The zip goes down from under the arm.
#[test]
fn the_side_of_a_dress_with_sleeves_opens_from_under_the_arm() {
    for size in [38, 44, 54] {
        let mut engine = open("camicia", size);
        // Neckline, shoulder, armhole, side, waist.
        let ids = engine.document().lines.curve_ids().to_vec();
        let (curve, hem) = (ids[3], ids[4]);
        let gesture = None;
        let edit = Edit::SetCurveDrop {
            curve: hem,
            mm: 390.0,
        };
        engine.submit(Command::Edit { edit, gesture });
        settle(&mut engine);
        let entry = engine.scene().pattern.entry().expect("a verdict");
        assert!(entry.hems[0].is_some(), "{size}: {:?}", entry.silence);
        let ends = heights(&engine, curve);
        let (gesture, on) = (GestureId(9), true);
        engine.submit(Command::SetZip { curve, on, gesture });
        settle(&mut engine);
        let zip = engine.document().edges.closures().get(curve);
        let zip = zip.expect("a zip");
        let top = [ClosureFrom::Start, ClosureFrom::End][usize::from(ends[1] > ends[0])];
        assert_eq!(zip.from, top, "{size}: {ends:?} {zip:?}");
        let set = &engine.scene().pattern.closures().closures;
        let own = set.iter().find(|c| c.curve == curve);
        assert_eq!(own.expect("on the table").problem, None, "{size}");
    }
}
