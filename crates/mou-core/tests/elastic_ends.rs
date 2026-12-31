//! An elastic in the hem of the sleeves and of the legs (M11, T9): where it is offered, how much the hem
//! opens and is turned up, and what it takes away.

#[path = "common/elastic.rs"]
#[allow(dead_code)]
mod elastic;
#[path = "common/fly.rs"]
#[allow(dead_code)]
mod fly;

use elastic::{elastic, put, shown};
use fly::{load, points, settle, view};
use mou_core::scene::elastics::{ELASTIC_LAP_MM, ElasticAt};
use mou_core::scene::entry::Verdict;
use mou_core::{Command, CurveId, EdgeKey, Edit, ElasticChip, Engine, GestureId, Lost, PieceId};

const SIZES: [u32; 9] = [38, 40, 42, 44, 46, 48, 50, 52, 54];
/// The end of the sleeves, and that of the legs of the jumpsuit.
const END: CurveId = CurveId(11);
const LEG: CurveId = CurveId(1);
/// The side of a leg below the hips, and the seam at the elbow: both reach the hem.
const OUTSEAM: CurveId = CurveId(3);
const ELBOW: CurveId = CurveId(13);

fn select(engine: &mut Engine, curve: CurveId) -> Option<ElasticChip> {
    engine.submit(Command::SelectCurve { id: curve });
    settle(engine);
    engine.interaction().elastic
}

fn tap(engine: &mut Engine, curve: CurveId, mm: Option<f64>) {
    let gesture = GestureId(77);
    engine.submit(Command::SetElastic { curve, mm, gesture });
    engine.submit(Command::EndGesture { gesture });
    settle(engine);
}

fn undo(engine: &mut Engine) {
    engine.submit(Command::Undo {});
    settle(engine);
}

fn lost(engine: &Engine) -> Option<Lost> {
    engine.interaction().losses.and_then(|l| l.elastic)
}

/// The margins of the edges along `curve`: as the table says them, and as the cut line has them half way.
fn margins(engine: &Engine, curve: CurveId) -> Vec<[f64; 2]> {
    let pieces = view(engine).pieces.iter();
    let own = pieces.flat_map(|p| {
        let cut = points(engine, p.cut_line);
        p.edges.iter().filter(|e| e.curve == curve).map(move |e| {
            let line = points(engine, e.span);
            let mid = line[line.len() / 2];
            let far = cut.windows(2).map(|w| {
                let along = w[1] - w[0];
                let t = (mid - w[0]).dot(along) / along.length_squared().max(1e-12);
                mid.distance(w[0] + along * t.clamp(0.0, 1.0))
            });
            [e.allowance_mm, far.fold(f64::INFINITY, f64::min)]
        })
    });
    own.collect()
}

/// At nine sizes the hand and the foot pass with 40 mm to spare, the hem is turned up over the elastic,
/// and what is sewn still matches; one undo gives all back.
#[test]
fn hand_and_foot_pass() {
    let cases = [
        ("corpetto-manica", END, ElasticAt::Sleeve),
        ("corpetto-manica-lunga", END, ElasticAt::Sleeve),
        ("camicia", END, ElasticAt::Sleeve),
        ("pantaloni", LEG, ElasticAt::Leg),
        ("tuta", END, ElasticAt::Leg),
    ];
    for (name, curve, at) in cases {
        for size in SIZES {
            let of = format!("{name} {size}");
            let mut engine = load(name, size);
            for piece in [PieceId(2), PieceId(3)] {
                // As traced: nothing opened by hand.
                let (edge, ratio) = (EdgeKey { piece, curve }, None);
                if name == "corpetto-manica-lunga" {
                    put(&mut engine, Edit::SetEdgeSpread { edge, ratio });
                }
            }
            let before = engine.document().clone();
            let chip = select(&mut engine, curve).expect("an end");
            assert_eq!((chip.at, chip.min_mm, chip.most_mm), (at, 10.0, 20.0));
            tap(&mut engine, curve, Some(15.0));
            let own = shown(&engine);
            assert_eq!((own.at, own.problem, own.pair), (at, None, true), "{of}");
            assert!(own.ring_mm > own.stretch_mm + 39.9, "{of}: {own:?}");
            assert_eq!(own.label, 0, "{of}: no casing to cut");
            let verdict = view(&engine).entry.as_ref().map(|e| e.verdict);
            assert_ne!(verdict, Some(Verdict::No), "{of}");
            let margins = margins(&engine, curve);
            assert_ne!(margins.len(), 0);
            for [said, cut] in margins {
                assert!((said - 30.0).abs() < 1e-9, "{of}: {said}");
                assert!((cut - 30.0).abs() < 0.2, "{of}: cut at {cut}");
            }
            let off = view(&engine).seams.iter().filter_map(|s| s.diff_mm);
            assert!(off.fold(0.0, f64::max) < 1.0, "{of}");
            undo(&mut engine);
            assert_eq!(engine.document(), &before, "{of}");
        }
    }
}

/// However wide the end was drawn, the elastic is no longer than the wrist or the ankle it holds to, and
/// stretches over the hand or the foot as little as the elastic of a waist over the hips. A sleeve that
/// ends higher is held to the arm there.
#[test]
fn the_elastic_is_cut_for_the_wrist_and_the_ankle() {
    for (name, curve, most) in [
        ("pantaloni", LEG, 215.0),
        ("tuta", END, 215.0),
        ("corpetto-manica-lunga", END, 130.0),
        ("camicia", END, 185.0),
        ("corpetto-manica", END, 300.0),
    ] {
        for (size, ease) in SIZES.into_iter().flat_map(|s| [(s, 0.0), (s, 20.0)]) {
            let of = format!("{name} {size}, ease {ease}");
            let mut engine = load(name, size);
            put(&mut engine, Edit::SetEase { mm: ease });
            elastic(&mut engine, curve, Some(10.0));
            let own = shown(&engine);
            assert_eq!(own.problem, None, "{of}");
            assert!(own.worn_mm < most, "{of}: {own:?}");
            assert!(own.ring_mm > own.worn_mm + 40.0, "{of}: drawn in, {own:?}");
            let closed = own.cut_mm - ELASTIC_LAP_MM;
            assert!(closed < own.worn_mm, "{of}: {own:?}");
            assert!(own.stretch_mm / closed < 1.7, "{of}: {own:?}");
        }
    }
}

/// The hem follows the width, and one the user made wider stays.
#[test]
fn the_hem_is_at_least_what_it_takes() {
    let mut engine = load("pantaloni", 44);
    let said = |engine: &Engine| {
        margins(engine, LEG)
            .iter()
            .map(|m| m[0])
            .collect::<Vec<_>>()
    };
    assert_eq!(said(&engine), [10.0, 10.0]);
    for (mm, want) in [(10.0, 25.0), (20.0, 35.0), (50.0, 35.0)] {
        elastic(&mut engine, LEG, Some(mm));
        assert_eq!(said(&engine), [want, want], "{mm}");
    }
    let edge = EdgeKey {
        piece: PieceId(0),
        curve: LEG,
    };
    let mm = Some(45.0);
    put(&mut engine, Edit::SetEdgeAllowance { edge, mm });
    assert_eq!(said(&engine), [45.0, 35.0]);
    elastic(&mut engine, LEG, None);
    assert_eq!(said(&engine), [45.0, 10.0]);
}

/// The elastic takes the cuff away, and says it; the sleeve ends again where it was drawn. With it no cuff
/// is offered, and the command puts none.
#[test]
fn cuff_or_elastic() {
    for size in [38, 44, 54] {
        let mut engine = load("camicia", size);
        let before = engine.document().clone();
        select(&mut engine, END).expect("an end");
        assert!(engine.interaction().cuff.is_some());
        let cuff = Lost {
            cuff: true,
            ..Lost::default()
        };
        assert_eq!(lost(&engine), Some(cuff), "{size}");
        tap(&mut engine, END, Some(10.0));
        assert_eq!(shown(&engine).problem, None, "{size}");
        assert_eq!(view(&engine).cuffs.len(), 0);
        let moved = |engine: &Engine| {
            let nodes = before.lines.curve(END).expect("the end").nodes;
            let now = &engine.document().lines;
            nodes.iter().any(|&n| now.node(n) != before.lines.node(n))
        };
        assert!(moved(&engine), "{size}: the line comes down with the cuff");

        select(&mut engine, END);
        assert_eq!(engine.interaction().cuff, None);
        let held = engine.document().clone();
        let (curve, mm, gesture) = (END, Some(60.0), GestureId(5));
        engine.submit(Command::SetCuff { curve, mm, gesture });
        engine.submit(Command::EndGesture { gesture });
        settle(&mut engine);
        assert_eq!(engine.document(), &held, "{size}");

        // One for the other, in one step.
        engine.submit(Command::SetElastic {
            curve,
            mm: None,
            gesture,
        });
        engine.submit(Command::SetCuff { curve, mm, gesture });
        engine.submit(Command::EndGesture { gesture });
        settle(&mut engine);
        let v = view(&engine);
        assert_eq!((v.elastics.len(), v.cuffs[0].problem), (0, None), "{size}");
        undo(&mut engine);
        assert_eq!(engine.document(), &held, "{size}");
        undo(&mut engine);
        assert_eq!(engine.document(), &before, "{size}");
    }
}

/// A slit or a zip that reaches the hem goes, and it is said.
#[test]
fn it_takes_what_opens_the_hem() {
    let gesture = GestureId(3);
    let none = Lost::default();
    let slit = Lost { slit: true, ..none };
    let zip = Lost { zip: true, ..none };
    for (name, seam, end, want) in [
        ("pantaloni", OUTSEAM, LEG, slit),
        ("corpetto-manica-lunga", ELBOW, END, slit),
        ("corpetto-manica-lunga", ELBOW, END, zip),
    ] {
        let mut engine = load(name, 44);
        let (curve, on) = (seam, true);
        engine.submit(if want.slit {
            Command::SetSlit { curve, on, gesture }
        } else {
            Command::SetZip { curve, on, gesture }
        });
        engine.submit(Command::EndGesture { gesture });
        settle(&mut engine);
        let before = engine.document().clone();
        assert_eq!(
            before.edges.closures().iter().count(),
            usize::from(want.zip)
        );
        select(&mut engine, end).expect("an end");
        assert_eq!(lost(&engine), Some(want), "{name}");
        tap(&mut engine, end, Some(10.0));
        assert_eq!(shown(&engine).problem, None, "{name}");
        let v = view(&engine);
        assert_eq!((v.slits.len(), v.closures.len()), (0, 0), "{name}");
        undo(&mut engine);
        assert_eq!(engine.document(), &before, "{name}");
    }
}

/// The waist and the legs of the same trousers.
#[test]
fn a_waist_and_two_legs() {
    let mut engine = load("pantaloni", 44);
    tap(&mut engine, CurveId(0), Some(25.0));
    tap(&mut engine, LEG, Some(10.0));
    let own = &view(&engine).elastics;
    let at: Vec<_> = own.iter().map(|e| (e.at, e.problem)).collect();
    assert_eq!(at, [(ElasticAt::Waist, None), (ElasticAt::Leg, None)]);
    let entry = view(&engine).entry.as_ref().expect("a verdict");
    assert_eq!(entry.verdict, Verdict::Yes);
}
