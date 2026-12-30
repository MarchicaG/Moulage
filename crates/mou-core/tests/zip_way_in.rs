//! A tap on Zip or Fly never makes a garment that can be put on into one that cannot
//! (`scene::pattern::way_in`).

#[path = "common/collared.rs"]
#[allow(dead_code)]
mod collared;

use std::path::Path;

use collared::{SIZES, load, open, resize, settle, undo, view};
use mou_core::closures::{Closure, ClosureKind};
use mou_core::scene::entry::Verdict;
use mou_core::{
    CentreKind, ClosureChip, ClosureProblem, Command, CurveId, Engine, GestureId, PatternEdgeKind,
    PatternEdgeView, PatternTarget, PointerPhase,
};

const FRONT: CurveId = CurveId::CENTRE_FRONT;

fn verdict(engine: &Engine) -> Option<Verdict> {
    view(engine).entry.as_ref().map(|e| e.verdict)
}

fn worn(engine: &Engine) -> bool {
    matches!(
        verdict(engine),
        Some(Verdict::Yes | Verdict::Just | Verdict::Stretch)
    )
}

fn zip(engine: &mut Engine, curve: CurveId) {
    let (on, gesture) = (true, GestureId(50));
    engine.submit(Command::SetZip { curve, on, gesture });
    settle(engine);
}

fn fly(engine: &mut Engine) {
    let (curve, on, gesture) = (FRONT, true, GestureId(51));
    engine.submit(Command::SetFly { curve, on, gesture });
    settle(engine);
}

/// What the chip says of `curve`, a centre picked by an edge along it.
fn chip(engine: &mut Engine, curve: CurveId) -> Option<ClosureChip> {
    if curve.is_centre() {
        // Above or below a seam the centre may be on the fold: the chip is of what is sewn.
        let sewn = |e: &PatternEdgeView| e.curve == curve && e.kind == PatternEdgeKind::CentreSeam;
        let mut pieces = view(engine).pieces.iter();
        let piece = pieces.find(|p| p.edges.iter().any(sewn))?.id;
        for phase in [PointerPhase::Down, PointerPhase::Up] {
            engine.submit(Command::PatternPointer {
                phase,
                gesture: GestureId(52),
                at_mm: [0.0; 2],
                target: PatternTarget::Edge { piece, curve },
            });
            engine.process();
        }
    } else {
        engine.submit(Command::SelectCurve { id: curve });
    }
    settle(engine);
    engine.interaction().closure
}

fn own(engine: &Engine, curve: CurveId) -> Option<Closure> {
    engine.document().edges.closures().get(curve)
}

fn goldens() -> Vec<String> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/golden");
    let all = std::fs::read_dir(dir)
        .expect("the golden garments")
        .flatten();
    let all = all.filter(|d| d.path().join("project.json").exists());
    let mut names: Vec<_> = all
        .filter_map(|d| d.file_name().into_string().ok())
        .collect();
    names.sort();
    names
}

/// On every seam of every golden garment: the tap leaves it wearable and does what the chip said, or
/// the chip refuses, and the zip it says to put first makes room for this one.
#[test]
fn a_tap_never_shuts_the_wearer_out() {
    let (mut taps, mut refused) = (0, 0);
    for name in goldens() {
        for size in [38, 44, 54] {
            let mut engine = load(&name, size);
            if !worn(&engine) {
                continue;
            }
            let lines = engine.document().lines.curves().map(|c| c.id);
            let lines: Vec<_> = lines.chain([FRONT, CurveId::CENTRE_BACK]).collect();
            for curve in lines {
                let Some(said) = chip(&mut engine, curve).filter(|c| !c.on) else {
                    continue;
                };
                let steps = engine.history().undo_steps();
                zip(&mut engine, curve);
                let at = format!("{name} at {size}, {curve:?}: {said:?}");
                if said.problem.is_some() {
                    assert_eq!(engine.history().undo_steps(), steps, "{at}");
                } else {
                    taps += 1;
                    assert!(worn(&engine), "{at}: {:?}", verdict(&engine));
                    let fly = own(&engine, curve).map(|c| c.kind == ClosureKind::Fly);
                    assert_eq!(fly, Some(said.fly == Some(true)), "{at}");
                    let now = chip(&mut engine, curve).expect("a zip");
                    assert!(
                        now.on && now.label_cm.abs_diff(said.label_cm) <= 1,
                        "{at}: {now:?}"
                    );
                }
                if said.problem == Some(ClosureProblem::ShutOut) {
                    refused += 1;
                    let first = said.opens.expect("where it opens now");
                    zip(&mut engine, first);
                    assert!(worn(&engine), "{at}");
                    zip(&mut engine, curve);
                    assert!(own(&engine, curve).is_some() && worn(&engine), "{at}");
                }
                while engine.history().undo_steps() > steps {
                    undo(&mut engine);
                }
            }
        }
    }
    println!("{taps} taps, {refused} refused");
    assert!(taps > 60 && refused > 20, "{taps} {refused}");
}

/// The front of the jumpsuit is on the fold above the waist, and a zip below it lets nobody in: refused.
/// Sewn all along, a fly would stop far above the hips: the zip goes in without it, as long as the body
/// needs, at every size; and no fly is offered.
#[test]
fn the_jumpsuit_takes_a_zip_without_a_fly() {
    for size in SIZES {
        let mut engine = load("tuta", size);
        let said = chip(&mut engine, FRONT).expect("a chip");
        let refused = (said.problem, said.fly, said.opens);
        let (why, back) = (Some(ClosureProblem::ShutOut), Some(CurveId::CENTRE_BACK));
        assert_eq!(refused, (why, None, back), "{size}");

        collared::centre(&mut engine, FRONT, CentreKind::Seam);
        let said = chip(&mut engine, FRONT).expect("a chip");
        assert_eq!((said.problem, said.fly), (None, None), "{size}");
        // The tap on the fly itself is refused.
        let steps = engine.history().undo_steps();
        fly(&mut engine);
        assert_eq!(engine.history().undo_steps(), steps, "{size}");

        zip(&mut engine, FRONT);
        let own = own(&engine, FRONT).expect("a zip");
        assert_eq!(own.kind, ClosureKind::Zip);
        assert!(own.mm.is_some_and(|mm| mm > 300.0), "{size}: {own:?}");
        assert!(worn(&engine), "{size}: {own:?}");
        let now = chip(&mut engine, FRONT).expect("a chip");
        assert_eq!((now.on, now.fly), (true, None), "{size}");
        fly(&mut engine);
        assert_eq!(self::own(&engine, FRONT), Some(own), "{size}");
        // The pattern is of every size, and so is the zip.
        engine.submit(Command::SaveDocument {});
        engine.process();
        let mut other = open(engine.take_document());
        for at in SIZES {
            resize(&mut other, at);
            assert!(worn(&other), "{own:?} of {size} at {at}");
        }
    }
}

/// Trousers get the fly they had.
#[test]
fn trousers_keep_their_fly() {
    for size in SIZES {
        let mut engine = load("pantaloni", size);
        let said = chip(&mut engine, FRONT).expect("a chip");
        assert_eq!((said.problem, said.fly), (None, Some(true)), "{size}");
        zip(&mut engine, FRONT);
        let own = own(&engine, FRONT).expect("a zip");
        assert_eq!((own.kind, own.mm), (ClosureKind::Fly, Some(160.0)));
        assert!(worn(&engine), "{size}");
    }
}
