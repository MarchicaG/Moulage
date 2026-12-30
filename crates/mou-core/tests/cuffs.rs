//! The cuffs of the document on the pattern (M10, `docs/plans/M10-colletto.md`, T3): as long as the
//! end of the sleeve at the nine sizes, which seam opens and which end goes under, the letters, the
//! margins, why a line has none, the print alone and nested, and the same table as a new engine after
//! any edit. Whether the hand passes is in `cuff_entry.rs`.

#[path = "common/cuffed.rs"]
#[allow(dead_code, reason = "shared by the tests of the cuffs")]
mod cuffed;

use cuffed::{
    DRESS, DRESS_GATHERED, EASY_MM, LONG, LONG_GATHERED, SHIRT, SIZES, Sleeved, cuff, edit, girth,
    load, open, resize, settle, shown, sleeves, view,
};
use mou_core::scene::{DrapeInput, DrapeScene, DrapeStatus};
use mou_core::{
    BandMarkView, Closure, ClosureFrom, ClosureKind, Command, CuffProblem, CurveId, Edit, Engine,
    ExtraKind, FlounceProblem, GestureId, Paper, PatternView, PieceId, SewingStepKind, Slit,
};
use proptest::prelude::*;

const ALL: [Sleeved; 5] = [SHIRT, LONG, LONG_GATHERED, DRESS, DRESS_GATHERED];
const NECK: CurveId = CurveId(0);
const OUTER: CurveId = CurveId(12);
const UNDER: CurveId = CurveId(13);

fn table(engine: &mut Engine) -> (PatternView, Vec<f32>) {
    settle(engine);
    let mut shown = view(engine).clone();
    shown.revision = 0;
    (shown, engine.pattern_geometry().to_vec())
}

fn print(engine: &mut Engine, sizes: &[u32]) -> Vec<u8> {
    engine.submit(Command::ExportPdf {
        paper: Paper::A4,
        title: None,
        sizes: Box::new(sizes.to_vec()),
    });
    engine.process();
    let pdf = engine.take_export();
    let why = engine.write_update_json().unwrap_or_default();
    assert!(pdf.starts_with(b"%PDF-"), "no PDF: {why}");
    pdf
}

#[test]
fn a_cuff_is_as_long_as_the_end_of_the_sleeve() {
    for garment in ALL {
        let mut engine = load(garment, 44);
        cuff(&mut engine, garment.end, Some(60.0));
        for size in SIZES {
            resize(&mut engine, size);
            let what = format!("{garment:?} {size}");
            let (own, sewn) = (shown(&engine), girth(&engine, garment.end));
            assert!((own.len_mm - sewn).abs() < 0.01, "{what}: {own:?} {sewn}");
            assert!(own.pair, "{what}");
            let opens = sewn < EASY_MM;
            assert_eq!(own.opens_mm.is_some(), opens, "{what}");
            assert_eq!(own.opens_seam.is_some(), opens, "{what}");
            let view = view(&engine);
            let extras: Vec<_> = view.extras.iter().collect();
            let cuffs = extras.iter().filter(|x| x.kind == ExtraKind::Cuff);
            let [part] = cuffs.collect::<Vec<_>>()[..] else {
                panic!("{what}: one piece");
            };
            let long = sewn + if opens { 20.0 } else { 0.0 };
            assert!((part.len_mm - long).abs() < 0.01, "{what}: {}", part.len_mm);
            assert!((part.height_mm - 60.0).abs() < 1e-9, "{what}");
            assert_eq!((part.band, part.label), (0, own.label), "{what}");
            // Folded in two, with a centimetre all round.
            let cut = engine.scene().pattern.bands().parts();
            let bbox = cut[0].cut.bbox;
            let mut sides = [bbox[1].x - bbox[0].x, bbox[1].y - bbox[0].y];
            sides.sort_by(f64::total_cmp);
            assert!((sides[0] - 140.0).abs() < 0.01, "{what}: {sides:?}");
            assert!((sides[1] - long - 20.0).abs() < 0.01, "{what}: {sides:?}");
            // Its letter is that of no seam, and its step is after every seam.
            assert_eq!(own.label as usize, view.seams.len(), "{what}");
            let at = |k| view.sewing.iter().position(|s| s.kind == k);
            let step = at(SewingStepKind::Cuff).expect("a step");
            assert_eq!(view.sewing[step].label, own.label);
            let seams = view
                .sewing
                .iter()
                .rposition(|s| matches!(s.kind, SewingStepKind::Seam | SewingStepKind::Gathered));
            assert!(Some(step) > seams, "{what}");
            for later in [SewingStepKind::Hem, SewingStepKind::Buttons] {
                assert!(at(later).is_none_or(|k| k > step), "{what}: {later:?}");
            }
        }
    }
}

/// The sleeve is cut as it was: the cuff goes beyond the line, and takes the place of the hem.
#[test]
fn the_sleeve_keeps_its_outline() {
    let mut engine = load(LONG, 44);
    let end = LONG.end;
    let of = |engine: &Engine| -> Vec<_> {
        let ids = sleeves(engine, end);
        let pattern = &engine.scene().pattern;
        let outline = |id: &PieceId| pattern.opened(*id).expect("flat").points.clone();
        ids.iter().map(outline).collect()
    };
    let before = of(&engine);
    let bare = table(&mut engine);
    cuff(&mut engine, end, Some(60.0));
    assert_eq!(of(&engine), before);
    let edges = view(&engine).pieces.iter().flat_map(|p| &p.edges);
    let own: Vec<_> = edges.filter(|e| e.curve == end).collect();
    assert_eq!(own.len(), 2);
    assert_eq!(view(&engine).cuff_edges.len(), 2);
    assert_eq!(view(&engine).cuffable, vec![end]);
    cuff(&mut engine, end, None);
    assert_eq!(table(&mut engine), bare);
}

/// The middle of the end of the sleeve on `piece`, by its index among those of the seams, mm.
fn hem_middle(engine: &Engine, piece: u32) -> glam::Vec3A {
    let pattern = &engine.scene().pattern;
    let id = pattern.seam_pieces().nth(piece as usize).expect("a piece");
    let mesh = pattern.mesh(id).expect("a mesh");
    let asset = engine.scene().body.asset();
    let arcs = 0..mesh.rim_arcs.len();
    let hem = arcs.filter(|&arc| mesh.rim_arcs[arc].curve == LONG_GATHERED.end.0);
    let points = hem.flat_map(|arc| mesh.arc_vertices(arc));
    let points = points.map(|v| mesh.points[v as usize]);
    let points = points.map(|p| p.position(&asset.topology, &asset.neutral));
    let (sum, count) = points.fold((glam::Vec3A::ZERO, 0.0), |(sum, n), p| (sum + p, n + 1.0));
    sum / count
}

/// The seam furthest back opens, marked on both its sides as far from the end; the end of the cuff on
/// the side of the back goes under or, at the back of the arm, that on the side of the body.
#[test]
fn the_opening_and_the_end_that_goes_under() {
    let mut engine = load(LONG_GATHERED, 44);
    cuff(&mut engine, LONG_GATHERED.end, Some(60.0));
    // Whether the left end is the one with the overlap: opening notches at 0 and at the ring, or
    // 20 mm in and at the end.
    let left = |engine: &Engine| {
        let mut opens = view(engine).band_notches.iter();
        let first = opens.find(|n| n.mark == BandMarkView::Opening);
        let at = first.expect("a notch at the opening").along_mm;
        assert!(at.abs() < 1e-6 || (at - 20.0).abs() < 1e-6, "{at}");
        at > 10.0
    };
    for size in SIZES {
        resize(&mut engine, size);
        for (zipped, seam) in [(None, OUTER), (Some(OUTER), UNDER)] {
            if let Some(curve) = zipped {
                let (from, mm, kind) = (ClosureFrom::Start, Some(150.0), ClosureKind::Zip);
                let closure = Some(Closure { from, mm, kind });
                edit(&mut engine, Edit::SetClosure { curve, closure });
            }
            let set = engine.scene().pattern.bands();
            let gap = set.cuffs()[0].opening.expect("it opens");
            let table = engine.scene().pattern.seams();
            let own = &table.seams[gap.seam as usize];
            assert_eq!(own.curve, seam.0, "{size}");
            // Under the arm, the back end: the left one, as in `BandSpec::cuff`. At the back of the
            // forearm the ends go towards the body and away from it: the left one goes away.
            assert_eq!(left(&engine), seam == UNDER, "{size} {seam:?}");
            // The end that goes under is of the piece on the side of the body at both seams: the left
            // one where the ring goes into it, the right one where it comes out. The front edge is of
            // the other.
            let [front, other] = {
                let front = gap.front.expect("two pieces");
                let [a, b] = own.sides.map(|s| s.piece);
                assert!(front == a || front == b);
                [front, a + b - front].map(|piece| hem_middle(&engine, piece))
            };
            assert!(front.x > other.x + 10.0, "{size} {seam:?}: {front} {other}");
            for (mark, side) in gap.marks.iter().zip(own.sides) {
                let mark = mark.expect("a mark");
                assert_eq!(mark.piece, side.piece);
                let id = engine
                    .scene()
                    .pattern
                    .seam_pieces()
                    .nth(side.piece as usize);
                let outline = engine
                    .scene()
                    .pattern
                    .opened(id.expect("it"))
                    .expect("flat");
                let edge = &outline.edges[side.edge as usize];
                let n = outline.points.len();
                let corner = [edge.line.start, edge.line.end];
                let far = corner.map(|k| outline.points[k as usize % n].distance(mark.at));
                let near = far[0].min(far[1]);
                // 80 mm along side 0 of the seam, as much of the other in proportion.
                assert!((78.0..=82.0).contains(&near), "{size} {seam:?}: {far:?}");
            }
            if let Some(curve) = zipped {
                edit(
                    &mut engine,
                    Edit::SetClosure {
                        curve,
                        closure: None,
                    },
                );
            }
        }
    }
}

#[test]
fn why_a_line_has_no_cuff() {
    let why = |engine: &mut Engine, curve| {
        cuff(engine, curve, Some(60.0));
        let own = shown(engine);
        assert_eq!((own.len_mm, own.opens_mm), (0.0, None));
        let steps = view(engine).sewing.iter();
        assert_eq!(steps.filter(|s| s.kind == SewingStepKind::Cuff).count(), 0);
        assert_eq!(view(engine).cuff_edges.len(), 0);
        assert!(
            view(engine)
                .extras
                .iter()
                .all(|x| x.kind != ExtraKind::Cuff)
        );
        own.problem
    };
    // The neckline, the bottom of the bodice, a seam of the sleeve.
    for curve in [NECK, CurveId(1), CurveId(10), OUTER] {
        let mut engine = load(LONG, 44);
        assert_eq!(
            why(&mut engine, curve),
            Some(CuffProblem::NotSleeve),
            "{curve:?}"
        );
    }
    let mut engine = load(LONG_GATHERED, 44);
    edit(&mut engine, Edit::SetEase { mm: 0.0 });
    assert_eq!(why(&mut engine, LONG.end), Some(CuffProblem::Length));

    for curve in [OUTER, UNDER] {
        let mut engine = load(LONG, 44);
        let (from, mm) = (ClosureFrom::End, 80.0);
        let slit = Some(Slit { from, mm });
        edit(&mut engine, Edit::SetSlit { curve, slit });
        assert_eq!(view(&engine).slits[0].problem, None, "{curve:?}");
        assert_eq!(why(&mut engine, LONG.end), Some(CuffProblem::Slit));
    }

    let mut engine = load(LONG, 44);
    let flounce = Some(mou_core::FlounceSpec {
        depth_mm: 60.0,
        fullness: 1.5,
    });
    let curve = LONG.end;
    let gesture = GestureId(7);
    engine.submit(Command::SetFlounce {
        curve,
        flounce,
        gesture,
    });
    engine.submit(Command::EndGesture { gesture });
    settle(&mut engine);
    assert_eq!(view(&engine).flounces[0].problem, None);
    assert_eq!(why(&mut engine, curve), Some(CuffProblem::Flounce));
    assert_eq!(view(&engine).flounces[0].problem, None);
}

/// The letters go on in one row; the end of a sleeve with a cuff takes no facing and no flounce.
#[test]
fn a_cuff_and_the_other_finishes() {
    let mut engine = load(LONG_GATHERED, 44);
    let end = LONG_GATHERED.end;
    cuff(&mut engine, end, Some(60.0));
    let neck = Edit::SetFacing {
        curve: NECK,
        mm: Some(50.0),
    };
    edit(&mut engine, neck);
    let view_now = view(&engine);
    let seams = u32::try_from(view_now.seams.len()).expect("few");
    assert_eq!(view_now.cuffs[0].label, seams);
    assert_eq!(view_now.facings[0].problem, None);
    assert_eq!(view_now.facings[0].label, seams + 1);
    // The end of the sleeve is taken: no facing there.
    let (curve, mm) = (end, Some(50.0));
    edit(&mut engine, Edit::SetFacing { curve, mm });
    let own = view(&engine).facings.iter().find(|f| f.curve == end);
    let own = own.expect("the facing asked");
    assert_eq!(own.problem, Some(mou_core::FacingProblem::Band));
    let bands = engine.scene().pattern.bands();
    assert_eq!((bands.bands().len(), bands.cuffs().len()), (0, 1));
    // Nor is a flounce offered there.
    engine.submit(Command::SelectCurve { id: end });
    settle(&mut engine);
    let chip = engine.interaction().flounce.expect("the chip");
    assert_eq!(chip.problem, Some(FlounceProblem::Cuff));
}

#[test]
fn a_cuff_is_printed_alone_and_nested() {
    for garment in [SHIRT, LONG_GATHERED, DRESS_GATHERED] {
        let mut engine = load(garment, 44);
        let bare = [print(&mut engine, &[]), print(&mut engine, &SIZES)];
        cuff(&mut engine, garment.end, Some(60.0));
        let with = [print(&mut engine, &[]), print(&mut engine, &SIZES)];
        assert_ne!(bare, with, "{garment:?}");
        cuff(&mut engine, garment.end, None);
        let again = [print(&mut engine, &[]), print(&mut engine, &SIZES)];
        assert!(bare == again, "{garment:?}: the same bytes without");
    }
}

/// Nothing worn changes until the cuffs are (T7).
#[test]
fn a_cuff_makes_no_new_garment() {
    let mut engine = load(LONG, 44);
    let mut scene = DrapeScene::new();
    let mut worn = |engine: &Engine| {
        scene.update(&DrapeInput {
            body: &engine.scene().body,
            pattern: &engine.scene().pattern,
            on: true,
            curves_done: true,
            clock: None,
            hold: false,
        });
        assert_eq!(scene.status(), DrapeStatus::Ready);
        scene.revision()
    };
    let revision = worn(&engine);
    for mm in [Some(60.0), Some(95.0), None] {
        cuff(&mut engine, LONG.end, mm);
        assert_eq!(worn(&engine), revision, "{mm:?}");
    }
}

fn walk() -> impl Strategy<Value = Edit> {
    let height =
        || prop_oneof![1 => Just(None), 4 => (6..=20_u32).prop_map(|k| Some(f64::from(5 * k)))];
    let zip = proptest::option::of((any::<bool>(), 1..40_u32));
    prop_oneof![
        4 => (prop_oneof![3 => Just(11), 1 => Just(0)], height())
            .prop_map(|(c, mm)| Edit::SetCuff { curve: CurveId(c), mm }),
        2 => (12..14_u32, zip).prop_map(|(c, zip)| Edit::SetClosure {
            curve: CurveId(c),
            closure: zip.map(|(end, k)| Closure {
                from: if end { ClosureFrom::End } else { ClosureFrom::Start },
                mm: Some(f64::from(k) * 10.0),
                kind: ClosureKind::Zip,
            }),
        }),
        1 => (0..2_u32, 0..=8_u32).prop_map(|(c, k)| Edit::SetBand {
            curve: CurveId(c),
            mm: (k > 3).then(|| f64::from(k) * 5.0),
        }),
        1 => (0..=12_u8).prop_map(|k| Edit::SetEase { mm: f32::from(k) }),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 12,
        ..ProptestConfig::default()
    })]

    #[test]
    fn any_walk_gives_the_table_of_a_new_engine(
        steps in proptest::collection::vec(walk(), 1..7),
        size in proptest::sample::select(SIZES.to_vec()),
    ) {
        let mut engine = load(LONG_GATHERED, size);
        let start = table(&mut engine);
        let first = engine.history().undo_steps();
        for step in steps {
            edit(&mut engine, step);
            let after = table(&mut engine);
            let json = serde_json::to_string(engine.document()).expect("a document");
            prop_assert_eq!(&table(&mut open(json)), &after);
        }
        for _ in first..engine.history().undo_steps() {
            engine.submit(Command::Undo {});
        }
        prop_assert_eq!(&table(&mut engine), &start);
    }
}
