//! The zip a tap puts is the one that lets the wearer in (M8-T06, T07): the remedy of the check
//! "can it be put on?", on all its lines, in one step of Annulla; and the verdict follows the
//! slider.

use glam::DVec2;
use mou_core::scene::entry::Verdict;
use mou_core::{
    CentreKind, Closure, ClosureFrom, ClosureKind, Command, CurveId, Document, EdgeKey, Edit,
    Engine, EntryRemedyView, GestureId, Mode, PatternTarget, PieceId, PointerPhase,
};

const SIZES: [u32; 9] = [38, 40, 42, 44, 46, 48, 50, 52, 54];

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

/// The guided skirt with its back on the fold: closed all round.
fn folded_skirt(size: u32) -> Engine {
    let mut engine = load("gonna-guidata", size);
    let pieces: Vec<PieceId> = engine.scene().pattern.seam_pieces().collect();
    for piece in pieces {
        let edge = EdgeKey {
            piece,
            curve: CurveId::CENTRE_BACK,
        };
        let kind = Some(CentreKind::Fold);
        engine.submit(Command::Edit {
            edit: Edit::SetEdgeCentre { edge, kind },
            gesture: None,
        });
    }
    settle(&mut engine);
    engine
}

fn verdict(engine: &Engine) -> Verdict {
    engine.scene().pattern.entry().expect("a garment").verdict
}

fn remedy(engine: &Engine) -> EntryRemedyView {
    let entry = engine.scene().pattern.view().entry.clone();
    entry.and_then(|e| e.remedy).expect("a seam to open")
}

fn set_zip(engine: &mut Engine, curve: CurveId, on: bool, g: u32) {
    let gesture = GestureId(g);
    engine.submit(Command::SetZip { curve, on, gesture });
    settle(engine);
}

fn select(engine: &mut Engine, curve: CurveId) {
    let view = engine.scene().pattern.view();
    let on = |p: &&mou_core::PatternPieceView| p.edges.iter().any(|e| e.curve == curve);
    let piece = view.pieces.iter().find(on).expect("a piece").id;
    pointer(
        engine,
        PointerPhase::Down,
        DVec2::ZERO,
        PatternTarget::Edge { piece, curve },
        90,
    );
    pointer(
        engine,
        PointerPhase::Up,
        DVec2::ZERO,
        PatternTarget::Edge { piece, curve },
        90,
    );
}

fn pointer(engine: &mut Engine, phase: PointerPhase, at: DVec2, target: PatternTarget, g: u32) {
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

/// Puts the remedy with one command, on whichever of its lines, and checks the step it is.
fn put(engine: &mut Engine, what: &str) {
    let before: Document = engine.document().clone();
    let steps = engine.history().undo_steps();
    let remedy = remedy(engine);
    let curves: Vec<CurveId> = remedy.parts.iter().map(|p| p.curve).collect();
    let mut found = None;
    for (g, &curve) in (10..).zip(&curves) {
        select(engine, curve);
        let chip = engine.interaction().closure.expect("the chip");
        if before.edges.closures().get(curve).is_none() {
            assert!(!chip.on && chip.problem.is_none(), "{what}: {chip:?}");
            assert!(
                (f64::from(chip.label_cm) * 10.0 - remedy.mm).abs() < 10.0,
                "{what}: {chip:?}"
            );
        }
        set_zip(engine, curve, true, g);
        assert!(
            matches!(verdict(engine), Verdict::Yes | Verdict::Just),
            "{what}: {remedy:?}"
        );
        for part in &remedy.parts {
            let zip = engine.document().edges.closures().get(part.curve);
            let zip = zip.expect("a zip on every line");
            assert_eq!((zip.from, zip.mm), (part.from, part.mm), "{what}");
        }
        let set = engine.scene().pattern.closures();
        assert!(set.closures.iter().all(|c| c.problem.is_none()), "{what}");
        assert_eq!(engine.history().undo_steps(), steps + 1, "{what}: one step");
        let after = engine.document().clone();
        assert_eq!(found.get_or_insert_with(|| after.clone()), &after, "{what}");
        engine.submit(Command::Undo {});
        settle(engine);
        assert_eq!(engine.document(), &before, "{what}");
    }
    set_zip(engine, curves[0], true, 20);
}

#[test]
fn one_tap_lets_the_wearer_in() {
    let mut longest = 0;
    for size in SIZES {
        for name in ["gonna-guidata", "abito-monospalla"] {
            let mut engine = if name == "gonna-guidata" {
                folded_skirt(size)
            } else {
                load(name, size)
            };
            assert_eq!(verdict(&engine), Verdict::No, "{name} {size}");
            longest = longest.max(remedy(&engine).parts.len());
            put(&mut engine, &format!("{name} {size}"));
        }
    }
    assert!(longest >= 2, "a remedy on more lines is tried too");
}

/// A zip too short is lengthened by the same command.
#[test]
fn a_zip_too_short_is_lengthened() {
    let mut engine = folded_skirt(44);
    let part = remedy(&engine).parts[0];
    engine.submit(Command::Edit {
        edit: Edit::SetClosure {
            curve: part.curve,
            closure: Some(mou_core::Closure {
                from: part.from,
                mm: Some(50.0),
                kind: mou_core::ClosureKind::Zip,
            }),
        },
        gesture: None,
    });
    settle(&mut engine);
    assert_eq!(verdict(&engine), Verdict::No);
    put(&mut engine, "from 5 cm");
    // As it should be: asked again, nothing.
    let doc = engine.document().clone();
    set_zip(&mut engine, part.curve, true, 30);
    assert_eq!(engine.document(), &doc);
}

/// On the centre the program leaves open, the first zip is as long as that opening: the garment
/// can be put on as before.
#[test]
fn the_zip_takes_the_place_of_the_opening_found() {
    for name in [
        "abito",
        "abito-lungo",
        "gonna-guidata",
        "gonna-piega",
        "gonna-ruota",
        "pantaloni",
        "tuta",
    ] {
        for size in [38, 46, 54] {
            let mut engine = load(name, size);
            let was = verdict(&engine);
            assert!(!engine.scene().pattern.openings().is_empty(), "{name}");
            set_zip(&mut engine, CurveId::CENTRE_BACK, true, 10);
            assert!(
                engine
                    .document()
                    .edges
                    .closures()
                    .get(CurveId::CENTRE_BACK)
                    .is_some()
            );
            // The zip is a whole step: a few mm more, over the hips of a skirt without ease.
            let now = verdict(&engine);
            let better = (was, now) == (Verdict::Just, Verdict::Yes);
            assert!(now == was || better, "{name} {size}: {was:?} {now:?}");
        }
    }
}

/// While the slider is dragged the verdict is that of the zip under the finger.
#[test]
fn the_verdict_follows_the_slider() {
    let mut engine = folded_skirt(44);
    let curve = remedy(&engine).parts[0].curve;
    set_zip(&mut engine, curve, true, 10);
    let view = engine.scene().pattern.view();
    let mark = view.closure_marks.iter().find(|m| m.slider).copied();
    let mark = mark.expect("a slider");
    let edge = view
        .closure_edges
        .iter()
        .find(|e| (e.piece, e.edge) == (mark.piece, mark.edge));
    let edge = edge.expect("its edge");
    let pair = |a: [f32; 2]| DVec2::new(f64::from(a[0]), f64::from(a[1]));
    let mut up = -pair(mark.along).normalize();
    if edge.chain_mm[1] < edge.chain_mm[0] {
        up = -up;
    }
    let target = PatternTarget::Closure {
        piece: mark.piece,
        curve,
    };
    let at = pair(mark.at_mm);
    pointer(&mut engine, PointerPhase::Down, at, target, 11);
    pointer(&mut engine, PointerPhase::Move, at + up * 120.0, target, 11);
    engine.settle();
    assert_eq!(verdict(&engine), Verdict::No, "shorter, still held");
    pointer(&mut engine, PointerPhase::Move, at, target, 11);
    engine.settle();
    assert_eq!(verdict(&engine), Verdict::Yes, "back");
    pointer(&mut engine, PointerPhase::Up, at, target, 11);
}

/// A zip too short down the front of the dress: that one is lengthened, no second one behind.
#[test]
fn the_remedy_stays_on_the_side_already_open() {
    let front = CurveId::CENTRE_FRONT;
    let mut engine = load("abito", 44);
    let pieces: Vec<PieceId> = engine.scene().pattern.seam_pieces().collect();
    for piece in pieces {
        let edge = EdgeKey {
            piece,
            curve: front,
        };
        let kind = Some(CentreKind::Seam);
        engine.submit(Command::Edit {
            edit: Edit::SetEdgeCentre { edge, kind },
            gesture: None,
        });
    }
    settle(&mut engine);
    // A tap puts one that is long enough; the slider, or a file, can leave it shorter.
    let short = Closure {
        from: ClosureFrom::Start,
        mm: Some(200.0),
        kind: ClosureKind::Zip,
    };
    engine.submit(Command::Edit {
        edit: Edit::SetClosure {
            curve: front,
            closure: Some(short),
        },
        gesture: None,
    });
    settle(&mut engine);
    assert_eq!(verdict(&engine), Verdict::No, "20 cm are not enough");
    assert_eq!(remedy(&engine).parts[0].curve, front);
    set_zip(&mut engine, front, true, 11);
    assert_eq!(verdict(&engine), Verdict::Yes);
    assert_eq!(engine.document().edges.closures().iter().count(), 1);
}
