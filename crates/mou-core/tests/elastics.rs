//! What an elastic (M11) meets on its border, and what it is refused for: in every case the pattern is
//! right with it or as without it, and the user is told which.

#[path = "common/elastic.rs"]
mod elastic;
#[path = "common/fly.rs"]
#[allow(dead_code)]
mod fly;

use elastic::{BACK, closed, elastic, put, shown};
use fly::{WAIST, load, settle, view};
use mou_core::scene::elastics::ElasticAt;
use mou_core::scene::entry::Verdict;
use mou_core::{
    BandProblem, CentreKind, Closure, ClosureFrom, ClosureKind, Command, CurveId, EdgeEnd, EdgeKey,
    Edit, ElasticChip, ElasticProblem, Engine, ExtraKind, FacingProblem, FlounceProblem,
    FlounceSpec, GestureId, Lost, NodeId, PatternEdgeKind, PatternTarget, PieceId, Pocket,
    PointerPhase, Slit,
};

const HEM: CurveId = CurveId(1);
const SIDE: CurveId = CurveId(2);

fn problem(engine: &Engine) -> Option<ElasticProblem> {
    shown(engine).problem
}

/// The outlines of the pieces of the garment.
fn outlines(engine: &Engine) -> Vec<Vec<glam::DVec2>> {
    let pieces = view(engine).pieces.iter();
    pieces.map(|p| fly::points(engine, p.outline)).collect()
}

fn casings(engine: &Engine) -> usize {
    let own = view(engine).extras.iter();
    own.filter(|x| x.kind == ExtraKind::Casing).count()
}

fn skirt() -> Engine {
    let mut engine = closed("gonna-guidata", 44);
    elastic(&mut engine, WAIST, Some(25.0));
    assert_eq!(problem(&engine), None);
    engine
}

#[test]
fn an_opening_that_reaches_the_waist_wins() {
    let zip = |from| Edit::SetClosure {
        curve: BACK,
        closure: Some(Closure {
            from,
            mm: Some(200.0),
            kind: ClosureKind::Zip,
        }),
    };
    let slit = |from| Edit::SetSlit {
        curve: SIDE,
        slit: Some(Slit { from, mm: 150.0 }),
    };
    let open = Edit::SetEdgeCentre {
        edge: EdgeKey {
            piece: PieceId(1),
            curve: BACK,
        },
        kind: Some(CentreKind::Open),
    };
    let ends = [ClosureFrom::Start, ClosureFrom::End];
    let mut refused = [0, 0];
    for from in ends {
        for (k, edit) in [zip(from), slit(from)].into_iter().enumerate() {
            let mut engine = closed("gonna-guidata", 44);
            put(&mut engine, edit.clone());
            let plain = outlines(&engine);
            elastic(&mut engine, WAIST, Some(25.0));
            // The slit or the zip of the hem is not in the way.
            if problem(&engine).is_none() {
                assert_eq!(casings(&engine), 1);
                continue;
            }
            refused[k] += 1;
            assert_eq!(problem(&engine), Some(ElasticProblem::Opening));
            assert_eq!((outlines(&engine), casings(&engine)), (plain, 0));
            // The other way round, the same.
            let mut other = skirt();
            put(&mut other, edit);
            assert_eq!(problem(&other), Some(ElasticProblem::Opening));
            assert_eq!(outlines(&other), outlines(&engine));
        }
    }
    // A slit is only at a hem.
    assert_eq!(refused, [1, 0]);
    let mut engine = skirt();
    put(&mut engine, open);
    assert_eq!(problem(&engine), Some(ElasticProblem::Opening));
}

/// The opening the program finds by itself where no zip was chosen (D116) gives way.
#[test]
fn the_opening_found_by_itself_gives_way() {
    let mut engine = closed("gonna-guidata", 44);
    assert_ne!(engine.scene().pattern.openings(), []);
    elastic(&mut engine, WAIST, Some(25.0));
    assert_eq!(engine.scene().pattern.openings(), []);
    elastic(&mut engine, WAIST, None);
    assert_ne!(engine.scene().pattern.openings(), []);
}

/// Whatever else is put on that border is refused, and the garment can still be put on.
#[test]
fn nothing_else_goes_on_its_border() {
    let plain = skirt();
    let mm = Some(40.0);
    for before in [false, true] {
        for edit in [
            Edit::SetBand { curve: WAIST, mm },
            Edit::SetFacing { curve: WAIST, mm },
            Edit::SetFlounce {
                curve: WAIST,
                flounce: Some(FlounceSpec::FIRST),
            },
        ] {
            let mut engine = closed("gonna-guidata", 44);
            if before {
                put(&mut engine, edit.clone());
                elastic(&mut engine, WAIST, Some(25.0));
            } else {
                elastic(&mut engine, WAIST, Some(25.0));
                put(&mut engine, edit.clone());
            }
            let v = view(&engine);
            assert_eq!(problem(&engine), None, "{edit:?}");
            assert_eq!(outlines(&engine), outlines(&plain), "{edit:?}");
            let refused = match edit {
                Edit::SetBand { .. } => v.bands[0].problem == Some(BandProblem::Taken),
                Edit::SetFacing { .. } => v.facings[0].problem == Some(FacingProblem::Band),
                _ => v.flounces[0].problem == Some(FlounceProblem::Band),
            };
            assert!(refused, "{edit:?}");
            let entry = v.entry.as_ref().expect("a verdict");
            assert_eq!(entry.verdict, Verdict::Yes, "{edit:?}");
        }
    }
}

/// A line that ends no sleeve and no leg and is no waist; half a garment.
#[test]
fn elsewhere_there_is_none() {
    for (name, curve) in [("gonna-guidata", HEM), ("gonna", WAIST)] {
        let mut engine = closed(name, 44);
        let plain = outlines(&engine);
        elastic(&mut engine, curve, Some(25.0));
        assert_eq!(problem(&engine), Some(ElasticProblem::NotHere), "{name}");
        assert_eq!((outlines(&engine), casings(&engine)), (plain, 0), "{name}");
    }
    // Sewn on both sides: no border at all.
    let mut engine = skirt();
    elastic(&mut engine, WAIST, None);
    elastic(&mut engine, SIDE, Some(25.0));
    assert_eq!(problem(&engine), Some(ElasticProblem::NotHere));
    let mut engine = skirt();
    let on = false;
    put(&mut engine, Edit::SetSymmetry { on });
    assert_eq!(casings(&engine), 0);
}

/// Darts stay sewn and are told of; a pocket in the side seam stays; a lengthened hem and a flared one go
/// with it.
#[test]
fn what_goes_with_it() {
    let mut engine = closed("gonna-piega", 44);
    elastic(&mut engine, WAIST, Some(25.0));
    assert_eq!(problem(&engine), None);
    assert!(shown(&engine).darts);
    assert!(!shown(&skirt()).darts);

    let mut engine = closed("gonna-guidata", 44);
    let (curve, mm) = (SIDE, 160.0);
    for from in [ClosureFrom::Start, ClosureFrom::End] {
        let pocket = Some(Pocket { from, mm });
        put(&mut engine, Edit::SetPocket { curve, pocket });
        if view(&engine).pockets[0].problem.is_none() {
            break;
        }
    }
    let sewn = |engine: &Engine| {
        let v = view(engine);
        assert_eq!(v.pockets.len(), 1);
        (
            v.pockets[0].problem,
            v.seams.iter().map(|s| s.sewn_mm[0].round()).sum::<f64>(),
        )
    };
    let before = sewn(&engine);
    elastic(&mut engine, WAIST, Some(25.0));
    assert_eq!((problem(&engine), sewn(&engine)), (None, before));
    assert_eq!(before.0, None);

    let mut engine = skirt();
    let waist = shown(&engine);
    let (curve, mm, deg) = (HEM, 500.0, Some(30.0));
    put(&mut engine, Edit::SetCurveDrop { curve, mm });
    put(&mut engine, Edit::SetHemFan { curve, deg });
    let own = shown(&engine);
    assert_eq!(own.problem, None);
    assert!((own.ring_mm - waist.ring_mm).abs() < 0.5);
    assert!((own.worn_mm - waist.worn_mm).abs() < 0.5);
}

/// The narrowest and the widest, as what each border takes of them.
#[test]
fn the_width_is_what_the_border_takes() {
    let mut engine = closed("gonna-guidata", 44);
    for (mm, width) in [(10.0, 15.0), (15.0, 15.0), (50.0, 50.0)] {
        elastic(&mut engine, WAIST, Some(mm));
        assert!((shown(&engine).width_mm - width).abs() < 1e-9);
        let casing = view(&engine).extras.iter();
        let mut casing = casing.filter(|x| x.kind == ExtraKind::Casing);
        assert!((casing.next().expect("it").height_mm - width - 6.0).abs() < 1e-9);
    }
}

/// At the end of a sleeve the hand passes, on both arms, and there is no piece to cut; a cuff on the same
/// border finds it taken.
#[test]
fn the_end_of_a_sleeve() {
    for size in [38, 44, 54] {
        let mut engine = load("corpetto-manica-lunga", size);
        let ends = view(&engine).cuffable.clone();
        assert_eq!(ends.len(), 1, "{size}");
        elastic(&mut engine, ends[0], Some(25.0));
        let own = shown(&engine);
        assert_eq!((own.problem, own.at), (None, ElasticAt::Sleeve), "{size}");
        assert!(own.pair && own.label == 0, "{size}: {own:?}");
        assert!((own.width_mm - 20.0).abs() < 1e-9);
        assert!(own.ring_mm >= own.stretch_mm + 39.0, "{size}: {own:?}");
        assert_eq!(casings(&engine), 0);
        let (curve, mm) = (ends[0], Some(60.0));
        put(&mut engine, Edit::SetCuff { curve, mm });
        assert_eq!(problem(&engine), None, "{size}");
        assert!(view(&engine).cuffs[0].problem.is_some(), "{size}");
    }
}

/// A dart across the back leaves the slits nothing to turn about: the pattern is as without the elastic, and
/// what the user opens by hand elsewhere holds. With the dart back where it was, so does the elastic.
#[test]
fn a_piece_with_no_room_stays_as_it_is() {
    let tip = NodeId(49);
    let mut engine = closed("gonna-piega", 44);
    let was = engine
        .document()
        .lines
        .node(tip)
        .expect("the tip of the dart");
    let mut at = was;
    (at.face, at.u, at.v) = (21372, 0.3, 0.3);
    put(&mut engine, Edit::MoveNode { id: tip, at });
    let (curve, deg) = (HEM, Some(30.0));
    put(&mut engine, Edit::SetHemFan { curve, deg });
    let plain = outlines(&engine);
    elastic(&mut engine, WAIST, Some(25.0));
    assert_eq!(problem(&engine), Some(ElasticProblem::NoRoom));
    assert_eq!((outlines(&engine), casings(&engine)), (plain, 0));
    assert!(view(&engine).pieces.iter().all(|p| p.refused.is_none()));
    assert_ne!(engine.scene().pattern.openings(), []);
    put(&mut engine, Edit::MoveNode { id: tip, at: was });
    assert_eq!(problem(&engine), None);
    let entry = view(&engine).entry.as_ref().expect("a verdict");
    assert_eq!(entry.verdict, Verdict::Yes);
}

/// What the user asked of the pieces before holds with it.
#[test]
fn the_fans_of_the_hem_hold() {
    for deg in [60.0, 120.0, 180.0] {
        let mut engine = closed("gonna-guidata", 44);
        let (curve, deg) = (HEM, Some(deg));
        put(&mut engine, Edit::SetHemFan { curve, deg });
        elastic(&mut engine, WAIST, Some(25.0));
        assert_eq!(problem(&engine), None);
        let mut pieces = view(&engine).pieces.iter();
        assert!(pieces.all(|p| p.refused.is_none()), "{deg:?}");
    }
}

/// The edges it holds keep their kind: free, with a margin, taken by the casing.
#[test]
fn its_edges_are_said() {
    let mut engine = skirt();
    let v = view(&engine);
    assert_eq!(v.elastic_edges.len(), 2);
    for e in &v.elastic_edges {
        let piece = v.pieces.iter().find(|p| p.id == e.piece).expect("it");
        let edge = &piece.edges[e.edge as usize];
        assert_eq!((edge.curve, edge.kind), (WAIST, PatternEdgeKind::Free));
    }
    engine.submit(Command::Undo {});
    settle(&mut engine);
    assert_eq!(view(&engine).elastic_edges.len(), 0);
}

/// Selects `curve` as a tap on the body does, and says what the program offers there.
fn chip(engine: &mut Engine, curve: CurveId) -> Option<ElasticChip> {
    engine.submit(Command::SelectCurve { id: curve });
    settle(engine);
    engine.interaction().elastic
}

/// The tap on the chip, then the finger that drags the width.
fn tap(engine: &mut Engine, curve: CurveId, widths: &[f64]) {
    let gesture = GestureId(77);
    for &mm in widths {
        let mm = Some(mm);
        engine.submit(Command::SetElastic { curve, mm, gesture });
        engine.process();
    }
    engine.submit(Command::EndGesture { gesture });
    settle(engine);
}

/// One tap: the zip goes, the waist opens, the wearer gets in; one undo gives all of it back, to the bit.
#[test]
fn one_tap_is_one_step_and_takes_the_zip() {
    for size in [38, 44, 54] {
        let mut engine = load("gonna-guidata", size);
        let gesture = GestureId(3);
        let (curve, on) = (BACK, true);
        if engine.document().edges.closures().get(BACK).is_none() {
            engine.submit(Command::SetZip { curve, on, gesture });
            settle(&mut engine);
        }
        let file = serde_json::to_string(engine.document()).expect("JSON");
        let own = chip(&mut engine, WAIST).expect("a waist");
        assert_eq!((own.curve, own.problem), (WAIST, None));
        assert!(own.min_mm < own.most_mm);
        let lost = engine.interaction().losses.and_then(|l| l.elastic);
        let zip = Lost {
            zip: true,
            ..Lost::default()
        };
        assert_eq!(lost, Some(zip), "{size}: said before the tap");
        let plain = outlines(&engine);
        tap(&mut engine, WAIST, &[25.0, 28.0, 41.0]);
        assert_eq!(problem(&engine), None, "{size}");
        assert!((shown(&engine).width_mm - 40.0).abs() < 1e-9);
        assert_eq!(engine.document().edges.closures().iter().count(), 0);
        let entry = view(&engine).entry.as_ref().expect("a verdict");
        assert_eq!(entry.verdict, Verdict::Yes);
        engine.submit(Command::Undo {});
        settle(&mut engine);
        let after = serde_json::to_string(engine.document()).expect("JSON");
        assert_eq!(after, file, "{size}");
        assert_eq!(outlines(&engine), plain);
        // There already: the line it is on, wherever the waist is touched.
        engine.submit(Command::Redo {});
        settle(&mut engine);
        assert_eq!(chip(&mut engine, WAIST).map(|c| c.curve), Some(WAIST));
        let (curve, mm) = (WAIST, None);
        engine.submit(Command::SetElastic { curve, mm, gesture });
        engine.submit(Command::EndGesture { gesture });
        settle(&mut engine);
        assert_eq!(view(&engine).elastics.len(), 0);
    }
}

/// Buttons down the back, a waistband and a facing go with it, and it is said.
#[test]
fn it_takes_what_is_on_the_waist() {
    let centre = |kind| Edit::SetEdgeCentre {
        edge: EdgeKey {
            piece: PieceId(1),
            curve: BACK,
        },
        kind: Some(kind),
    };
    let (curve, mm) = (WAIST, Some(40.0));
    let none = Lost::default();
    let cases = [
        (
            centre(CentreKind::Buttons { mm: 15 }),
            Lost {
                buttons: true,
                ..none
            },
        ),
        (centre(CentreKind::Open), Lost { open: true, ..none }),
        (Edit::SetBand { curve, mm }, Lost { band: true, ..none }),
        (
            Edit::SetFacing { curve, mm },
            Lost {
                facing: true,
                ..none
            },
        ),
    ];
    for (edit, want) in cases {
        let mut engine = closed("gonna-guidata", 44);
        put(&mut engine, edit.clone());
        let before = engine.document().clone();
        chip(&mut engine, WAIST).expect("a waist");
        let lost = engine.interaction().losses.and_then(|l| l.elastic);
        assert_eq!(lost, Some(want), "{edit:?}");
        tap(&mut engine, WAIST, &[25.0]);
        assert_eq!(problem(&engine), None, "{edit:?}");
        let v = view(&engine);
        assert_eq!((v.bands.len(), v.facings.len(), v.laps.len()), (0, 0, 0));
        assert_eq!(v.entry.as_ref().map(|e| e.verdict), Some(Verdict::Yes));
        engine.submit(Command::Undo {});
        settle(&mut engine);
        assert_eq!(engine.document(), &before, "{edit:?}");
    }
}

/// A tap the pieces have no room for is taken back whole, with its zip, and the chip says why until the
/// document changes.
#[test]
fn a_tap_with_no_room_is_taken_back() {
    let tip = NodeId(49);
    let mut engine = load("gonna-piega", 44);
    let was = engine
        .document()
        .lines
        .node(tip)
        .expect("the tip of the dart");
    let mut at = was;
    (at.face, at.u, at.v) = (21372, 0.3, 0.3);
    put(&mut engine, Edit::MoveNode { id: tip, at });
    let gesture = GestureId(3);
    let (curve, on) = (BACK, true);
    engine.submit(Command::SetZip { curve, on, gesture });
    settle(&mut engine);
    let before = engine.document().clone();
    assert_eq!(chip(&mut engine, WAIST).and_then(|c| c.problem), None);
    tap(&mut engine, WAIST, &[25.0]);
    assert_eq!(engine.document(), &before);
    let why = |engine: &mut Engine| chip(engine, WAIST).and_then(|c| c.problem);
    assert_eq!(why(&mut engine), Some(ElasticProblem::NoRoom));
    assert!(!engine.history().can_redo());
    // Nor does another tap do anything.
    let step = engine.history().step();
    tap(&mut engine, WAIST, &[25.0]);
    assert_eq!(engine.history().step(), step);
    put(&mut engine, Edit::MoveNode { id: tip, at: was });
    assert_eq!(why(&mut engine), None);
    tap(&mut engine, WAIST, &[25.0]);
    assert_eq!(problem(&engine), None);
}

/// Nor does an edit sent before the garment is computed leave the elastic without its zip: the tap is
/// taken back under it. Undone and done again before then, it is taken back when it is there.
#[test]
fn a_hurried_edit_does_not_keep_a_refused_elastic() {
    let hurried = || {
        let (id, gesture) = (NodeId(49), GestureId(3));
        let mut engine = load("gonna-piega", 44);
        let mut at = engine.document().lines.node(id).expect("the tip");
        (at.face, at.u, at.v) = (21372, 0.3, 0.3);
        put(&mut engine, Edit::MoveNode { id, at });
        let (curve, on) = (BACK, true);
        engine.submit(Command::SetZip { curve, on, gesture });
        settle(&mut engine);
        chip(&mut engine, WAIST).expect("a waist");
        let before = engine.document().clone();
        let (curve, mm, gesture) = (WAIST, Some(25.0), GestureId(4));
        engine.submit(Command::SetElastic { curve, mm, gesture });
        engine.submit(Command::EndGesture { gesture });
        (engine, before)
    };
    let (mut engine, before) = hurried();
    let (curve, mm) = (HEM, 30.0);
    let edit = Edit::SetCurveDrop { curve, mm };
    let gesture = None;
    engine.submit(Command::Edit {
        edit: edit.clone(),
        gesture,
    });
    settle(&mut engine);
    let mut want = before.clone();
    want.apply(&edit).expect("a longer hem");
    assert_eq!(engine.document(), &want);
    engine.submit(Command::Undo {});
    settle(&mut engine);
    assert_eq!(engine.document(), &before);

    let (mut engine, before) = hurried();
    engine.submit(Command::Undo {});
    settle(&mut engine);
    assert_eq!(engine.document(), &before);
    engine.submit(Command::Redo {});
    settle(&mut engine);
    assert_eq!(engine.document(), &before);
}

/// Where none can go none is offered, and the command does nothing; a line that does not exist is refused.
#[test]
fn elsewhere_it_is_not_offered() {
    for (name, curve) in [
        ("gonna-guidata", HEM),
        ("gonna-guidata", SIDE),
        ("gonna", WAIST),
        ("abito", WAIST),
    ] {
        let mut engine = load(name, 44);
        let before = engine.document().clone();
        assert_eq!(chip(&mut engine, curve), None, "{name}");
        tap(&mut engine, curve, &[25.0]);
        assert_eq!(engine.document(), &before, "{name}");
    }
    let mut engine = load("gonna-guidata", 44);
    let (curve, mm, gesture) = (CurveId(9999), Some(25.0), GestureId(1));
    let before = engine.document().clone();
    engine.submit(Command::SetElastic { curve, mm, gesture });
    settle(&mut engine);
    assert_eq!(engine.document(), &before);
}

/// Once the buffers have grown, on a garment that opens for it, no cut of the seams more than one more.
#[test]
fn a_garment_with_one_settles_at_once() {
    let mut engine = skirt();
    let (curve, mm) = (HEM, 350.0);
    put(&mut engine, Edit::SetCurveDrop { curve, mm });
    let before = engine.scene().pattern.cut_lines();
    for _ in 0..5 {
        engine.process();
    }
    assert_eq!(engine.scene().pattern.cut_lines(), before);
    assert!(engine.scene().pattern.settled());
}

/// The finger on the end of the waist goes on from how much the elastic opens it: no jump back, and
/// never less than the elastic needs.
#[test]
fn the_finger_goes_on_from_the_elastic() {
    let mut engine = skirt();
    let shown = |engine: &Engine| {
        let p = &view(engine).pieces[0];
        let e = p.edges.iter().find(|e| e.curve == WAIST).expect("a waist");
        (p.id, e.spread)
    };
    let (piece, from) = shown(&engine);
    let target = PatternTarget::Spread {
        edge: EdgeKey {
            piece,
            curve: WAIST,
        },
        end: EdgeEnd::Last,
    };
    let mut drag = |x: f32| {
        for (phase, x) in [
            (PointerPhase::Down, 0.0),
            (PointerPhase::Move, x),
            (PointerPhase::Up, x),
        ] {
            engine.submit(Command::PatternPointer {
                phase,
                gesture: GestureId(8),
                at_mm: [x, 0.0],
                target,
            });
        }
        settle(&mut engine);
        let now = shown(&engine).1;
        let asked = engine
            .document()
            .edges
            .spread(target.edge().expect("an edge"));
        engine.submit(Command::Undo {});
        settle(&mut engine);
        (now, asked)
    };
    let (a, b) = (drag(40.0), drag(-40.0));
    let (wider, narrower) = if a.1 > b.1 { (a, b) } else { (b, a) };
    assert!(wider.0 > from + 0.05, "{from}: {wider:?}");
    assert!((narrower.0 - from).abs() < 1e-9, "{from}: {narrower:?}");
}
