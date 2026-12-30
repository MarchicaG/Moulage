//! The shirt collar of a garment (M10, `docs/plans/M10-colletto.md`): as long as the neckline and the
//! laps it is sewn to, to a hundredth of mm at every size; where it opens; why there is none.

#[path = "common/collared.rs"]
#[allow(dead_code, reason = "shared by the tests of the collars")]
mod collared;

use collared::{
    NECK, NECKED, SIZES, centre, chip, edit, held, load, load_plain, open_neck, put, resize, shown,
    tap, undo, view,
};
use mou_core::{
    BandProblem, CentreKind, Closure, ClosureFrom, ClosureKind, CollarProblem, Command, CurveId,
    Edit, Engine, ExtraKind, FacingProblem, FlounceProblem, FlounceSpec, GestureId, SewingStepKind,
};
use mou_pattern::collar::CollarPart;

/// Two seams that are sewn together are as long as this, mm.
const SAME_MM: f64 = 0.01;

/// The neckline as the table shows its edges, both halves of the garment, mm.
fn neckline_mm(engine: &Engine) -> f64 {
    let edges = view(engine).pieces.iter().flat_map(|p| &p.edges);
    let own = edges.filter(|e| e.curve == NECK);
    2.0 * own.map(|e| e.len_mm).sum::<f64>()
}

/// The end of the strip of the lap at the neckline, from the centre to its edge, mm.
fn lap_top_mm(engine: &Engine) -> f64 {
    let scene = &engine.scene().pattern;
    let pieces: Vec<_> = scene.seam_pieces().collect();
    let at_neck = |l: &&mou_core::scene::laps::GarmentLap| {
        let own = view(engine)
            .pieces
            .iter()
            .find(|p| p.id == pieces[l.piece as usize]);
        own.expect("a piece").edges.iter().any(|e| e.curve == NECK)
    };
    let lap = scene.laps().laps().iter().find(at_neck);
    let lap = &lap.expect("a lap").lap;
    // Of the two ends of the border the upper one, and back along the strip to the centre.
    let count = lap.strip.len() - 1;
    let [centre, from, to] = lap.turns.map(|k| k as usize);
    let end = if lap.strip[from].y < lap.strip[to].y {
        &lap.strip[centre..=from]
    } else {
        &lap.strip[to..=count]
    };
    end.windows(2).map(|s| s[0].distance(s[1])).sum()
}

fn close(a: f64, b: f64, what: &str) {
    assert!((a - b).abs() < SAME_MM, "{what}: {a} for {b}");
}

#[test]
fn the_stand_is_as_long_as_the_neckline_and_its_laps_at_every_size() {
    for name in ["camicetta", "abito-chemisier", "abito-lungo"] {
        let mut engine = load(name, 44);
        put(&mut engine);
        for size in SIZES {
            resize(&mut engine, size);
            let what = format!("{name} at {size}");
            let (own, view) = (shown(&engine), view(&engine));
            assert_eq!(own.problem, None, "{what}");
            close(own.sewn_mm, neckline_mm(&engine), &what);
            close(own.lap_mm, lap_top_mm(&engine), &what);
            assert!((15.0..15.2).contains(&own.lap_mm), "{what}: {own:?}");
            let set = engine.scene().pattern.collars();
            let [stand, fall] = set.parts() else {
                panic!("{what}: two pieces");
            };
            assert_eq!(
                [stand.part, fall.part],
                [CollarPart::Stand, CollarPart::Fall]
            );
            let sewn = 2.0 * stand.piece.edges[0].len_mm;
            close(sewn, own.sewn_mm + 2.0 * own.lap_mm, &what);
            // The collar to the stand, from centre to centre.
            close(
                fall.piece.edges[0].len_mm,
                stand.piece.edges[2].len_mm,
                &what,
            );
            for cut in [stand, fall] {
                let fold = cut.fold().expect("on the fold");
                assert!((fold[0].x - fold[1].x).abs() < 1e-9, "{what}: upright");
                assert!(
                    cut.room()[1].x - fold[0].x < 1e-9,
                    "{what}: no margin on it"
                );
            }
            let extras: Vec<_> = view.extras.iter().map(|x| (x.kind, x.label)).collect();
            let [a, b] = own.labels;
            assert_eq!(b, a + 1);
            assert!(extras.ends_with(&[(ExtraKind::CollarStand, a), (ExtraKind::Collar, b)]));
            // Every edge of the neckline, and only those.
            let on: Vec<_> = view
                .collar_edges
                .iter()
                .map(|e| (e.piece, e.edge))
                .collect();
            let all = view.pieces.iter().flat_map(|p| {
                let own = (0..).zip(&p.edges).filter(|(_, e)| e.curve == NECK);
                own.map(|(k, _)| (p.id, k))
            });
            assert_eq!(on.len(), all.clone().count(), "{what}");
            assert!(all.into_iter().all(|e| on.contains(&e)), "{what}");
        }
    }
}

/// The notches meet the points of the garment: the shoulders and the centres.
#[test]
fn the_notches_are_the_shoulders_and_the_centres() {
    let mut engine = load("camicetta", 44);
    put(&mut engine);
    let own = held(&engine);
    let front = |curve: CurveId| {
        let pieces = view(&engine).pieces.iter();
        let mut on = pieces.filter(|p| p.edges.iter().any(|e| e.curve == curve));
        let edges = on.next().expect("the front").edges.iter();
        edges
            .filter(|e| e.curve == NECK)
            .map(|e| e.len_mm)
            .sum::<f64>()
    };
    let stand = own.piece.notches(CollarPart::Stand).iter();
    let at: Vec<f64> = stand.filter(|n| n.edge == 0).map(|n| n.at_mm).collect();
    let shoulder = own.lap_mm + front(CurveId::CENTRE_FRONT);
    let back = own.lap_mm + 0.5 * own.sewn_mm;
    for (at, want) in at.iter().zip([own.lap_mm, shoulder, back]) {
        close(*at, want, "a notch");
    }
    assert_eq!(at.len(), 3);
}

/// The strip on the bias of the neckline goes, those of the armholes stay; the collar is sewn after
/// the shoulders and the front facings, and before them; the fabric is for two of each piece.
#[test]
fn a_collar_takes_the_place_of_the_strip_on_the_bias() {
    use SewingStepKind::{Bias, Buttons, Collar, Hem, Lap, Seam};
    let mut engine = load("abito-chemisier", 44);
    let steps = |engine: &Engine| -> Vec<SewingStepKind> {
        view(engine).sewing.iter().map(|s| s.kind).collect()
    };
    let before = view(&engine).clone();
    let bias = |engine: &Engine| {
        let mut all = view(engine).sewing.iter();
        all.find_map(|s| s.bias).expect("the armholes")
    };
    assert!(bias(&engine).neckline);
    put(&mut engine);
    assert!(!bias(&engine).neckline);
    assert_eq!(bias(&engine).armholes, 2);
    let steps = steps(&engine);
    let at = |kind| steps.iter().position(|s| *s == kind).expect("a step");
    let order = [Seam, Lap, Collar, Bias, Hem, Buttons].map(at);
    assert!(order.is_sorted(), "{steps:?}");
    let need = |of: &mou_core::PatternView| match of.fabric {
        Some(mou_core::FabricView::Need {
            length_mm,
            interfacing_mm,
            ..
        }) => (length_mm, interfacing_mm.expect("the fronts")),
        ref other => panic!("{other:?}"),
    };
    let (long, stiff) = need(&before);
    let (longer, stiffer) = need(view(&engine));
    assert!(longer >= long, "{longer} for {long}");
    // The stand and the collar, beside each other where they fit.
    assert!(
        (60.0..200.0).contains(&(stiffer - stiff)),
        "{stiffer} for {stiff}"
    );
}

/// A zip or a front left open: the two ends meet at the centre, without a button.
#[test]
fn a_front_open_without_buttons_has_a_flush_collar() {
    let zip = Closure {
        from: ClosureFrom::Start,
        mm: None,
        kind: ClosureKind::Zip,
    };
    for (what, zipped) in [("open", false), ("zip", true)] {
        let mut engine = load("abito-lungo", 44);
        let kind = if zipped {
            CentreKind::Seam
        } else {
            CentreKind::Open
        };
        centre(&mut engine, CurveId::CENTRE_FRONT, kind);
        if zipped {
            let (curve, closure) = (CurveId::CENTRE_FRONT, Some(zip));
            edit(&mut engine, Edit::SetClosure { curve, closure });
        }
        let own = chip(&mut engine, NECK).expect("a neckline");
        assert_eq!((own.adds_buttons, own.problem), (false, None), "{what}");
        put(&mut engine);
        let own = held(&engine);
        assert_eq!((own.lap_mm, own.button_mm), (0.0, None), "{what}");
        assert!(own.piece.hole().is_none() && own.piece.button().is_none());
        let stand = &engine.scene().pattern.collars().parts()[0].piece;
        close(2.0 * stand.edges[0].len_mm, neckline_mm(&engine), what);
        assert!(view(&engine).laps.is_empty(), "{what}");
    }
}

/// The button of the stand is as those of the front, but never too wide for it.
#[test]
fn a_front_with_large_buttons_has_a_smaller_one_on_the_stand() {
    for (mm, want) in [(12, 12.0), (18, 18.0), (20, 20.0), (25, 20.0), (30, 20.0)] {
        let mut engine = load("camicetta", 44);
        let (curve, gesture) = (CurveId::CENTRE_FRONT, GestureId(5));
        let mm = Some(mm);
        engine.submit(Command::SetButtons { curve, mm, gesture });
        collared::settle(&mut engine);
        put(&mut engine);
        assert_eq!(shown(&engine).problem, None, "{mm:?}");
        let own = held(&engine);
        assert_eq!(own.button_mm, Some(want), "{mm:?}");
        let lap = lap_top_mm(&engine);
        // The strip of a band takes no more than 30 mm: with the largest button the end is eased.
        close(own.lap_mm, lap.min(30.0), "the lap");
        assert!(lap - own.lap_mm < 1.0, "{lap}");
    }
}

/// Why there is none, before the tap, which then does nothing; and on the pattern of a file.
#[test]
fn a_neckline_that_takes_no_collar_says_why() {
    type Garment = fn() -> Engine;
    let cases: [(CollarProblem, Garment); 6] = [
        (CollarProblem::NotFront, || load("corpetto-manica", 44)),
        (CollarProblem::Wide, || {
            let mut engine = load("camicetta", 44);
            open_neck(&mut engine, 14.0);
            engine
        }),
        (CollarProblem::Tight, || {
            let mut engine = load("camicetta", 44);
            open_neck(&mut engine, -1.4);
            engine
        }),
        (CollarProblem::Flounce, || {
            let mut engine = load("abito-chemisier", 44);
            centre(&mut engine, CurveId::CENTRE_FRONT, CentreKind::Seam);
            let (curve, gesture) = (NECK, GestureId(4));
            let flounce = Some(FlounceSpec::FIRST);
            engine.submit(Command::SetFlounce {
                curve,
                flounce,
                gesture,
            });
            engine.submit(Command::EndGesture { gesture });
            collared::settle(&mut engine);
            engine
        }),
        (CollarProblem::Buttons, || {
            // A slit up the front of the skirt: no buttons there.
            let mut engine = load("abito-lungo", 44);
            let (curve, from) = (CurveId::CENTRE_FRONT, ClosureFrom::End);
            let slit = Some(mou_core::Slit { from, mm: 200.0 });
            edit(&mut engine, Edit::SetSlit { curve, slit });
            engine
        }),
        (CollarProblem::Closed, || load("abito", 44)),
    ];
    for (why, garment) in cases {
        let mut engine = garment();
        if why != CollarProblem::Closed {
            let own = chip(&mut engine, NECK).expect("a neckline");
            assert_eq!((own.adds_buttons, own.problem), (false, Some(why)));
            let before = (engine.document().clone(), engine.history().undo_steps());
            put(&mut engine);
            let after = (engine.document().clone(), engine.history().undo_steps());
            assert_eq!(after, before, "{why:?}");
        }
        // From a file: the pattern is as without it, and says it.
        let geometry = view(&engine).extras.len();
        let mut doc = engine.document().clone();
        let (curve, mm) = (NECK, Some(45.0));
        let put = doc.apply(&Edit::SetCollar { curve, mm });
        put.expect("valid").expect("an effect");
        let json = serde_json::to_string(&doc).expect("a document");
        let mut engine = collared::open(json);
        let own = shown(&engine);
        let want = if why == CollarProblem::Buttons {
            CollarProblem::Closed
        } else {
            why
        };
        assert_eq!(own.problem, Some(want), "{why:?}");
        assert_eq!((own.sewn_mm, own.lap_mm, own.labels), (0.0, 0.0, [0; 2]));
        assert_eq!(view(&engine).collar_edges, []);
        assert_eq!(view(&engine).extras.len(), geometry, "{why:?}");
        // There already: the switch takes it away.
        assert_eq!(chip(&mut engine, NECK), None);
        tap(&mut engine, NECK, false, None);
        assert_eq!(view(&engine).collars, []);
    }
}

/// The other lines of a garment are no neckline, and half a garment has none.
#[test]
fn a_collar_is_for_the_neckline_of_a_whole_garment() {
    let mut engine = load("camicetta", 44);
    let lines = engine.document().lines.curve_ids().to_vec();
    let mut doc = engine.document().clone();
    for &curve in &lines {
        let mm = Some(45.0);
        doc.apply(&Edit::SetCollar { curve, mm }).expect("valid");
    }
    let all = collared::open(serde_json::to_string(&doc).expect("a document"));
    assert!(view(&all).collars.len() > 5);
    for own in &view(&all).collars {
        let want = (own.curve != NECK).then_some(CollarProblem::NotNeckline);
        assert_eq!(own.problem, want, "{own:?}");
    }
    put(&mut engine);
    assert_eq!(shown(&engine).problem, None);
    let mut doc = engine.document().clone();
    doc.symmetry = false;
    let mut half = collared::open(serde_json::to_string(&doc).expect("a document"));
    // Without the mirror the pieces of the neck are not closed, and it is not on the table.
    assert!(view(&half).collars.is_empty() && view(&half).collarable.is_empty());
    assert_eq!(chip(&mut half, NECK), None);
    tap(&mut half, NECK, false, None);
    assert!(half.document().edges.bands().collar(NECK).is_none());
}

/// The collar has its neckline to itself: a waistband, a facing and a flounce on it say so.
#[test]
fn nothing_else_goes_on_a_neckline_with_a_collar() {
    let mut engine = load("camicetta", 44);
    put(&mut engine);
    let curve = NECK;
    engine.submit(Command::SelectCurve { id: curve });
    collared::settle(&mut engine);
    let flounce = engine.interaction().flounce.expect("a border");
    assert_eq!(flounce.problem, Some(FlounceProblem::Collar));
    edit(
        &mut engine,
        Edit::SetBand {
            curve,
            mm: Some(40.0),
        },
    );
    assert_eq!(view(&engine).bands[0].problem, Some(BandProblem::Taken));
    assert_eq!(shown(&engine).problem, None);
    undo(&mut engine);
    edit(
        &mut engine,
        Edit::SetFacing {
            curve,
            mm: Some(50.0),
        },
    );
    assert_eq!(
        view(&engine).facings[0].problem,
        Some(FacingProblem::Collar)
    );
    assert_eq!(shown(&engine).problem, None);
}

/// Every golden garment with a neckline: with a collar in the file it holds or says why, at every
/// size alike. The zip where there is one is as long as each size needs.
#[test]
fn the_answer_is_one_for_all_the_sizes() {
    for name in NECKED {
        let mut engine = load_plain(name, 44);
        let want = chip(&mut engine, NECK).expect("a neckline");
        for size in SIZES {
            resize(&mut engine, size);
            let mut own = chip(&mut engine, NECK).expect("a neckline");
            assert_eq!(own.zip_mm.is_some(), want.zip_mm.is_some());
            own.zip_mm = want.zip_mm;
            assert_eq!(own, want, "{name} at {size}");
        }
    }
}
