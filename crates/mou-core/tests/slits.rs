//! The slit at the hem (M8, "Tappa spacco") on the pattern and on the garment as sewn: where it
//! ends, its margin, its marks and its step, that a line can have a zip and a slit, and that
//! the pairs of the seam under it are gone. How it falls is in `slit_worn.rs`; what the PDF
//! says, in `slit_pdf.rs`.

#[allow(dead_code)]
#[path = "common/sim_garment.rs"]
mod sim_garment;

use glam::DVec2;
use mou_core::scene::closures::slits::SLIT_ALLOWANCE_MM;
use mou_core::scene::trim::{EDGE, REACH_MM};
use mou_core::scene::{ClosureSet, DrapeInput, DrapeScene, DrapeStatus};
use mou_core::{
    BandProblem, Closure, ClosureFrom, ClosureKind, ClosureNote, ClosurePlace, ClosureProblem,
    Command, CurveId, Edit, Engine, GestureId, PatternView, PieceId, SewingStepKind, Slit,
};
use mou_pattern::allowance::WIDE_SNAP_MM;
use sim_garment::garment;

const BACK: CurveId = CurveId::CENTRE_BACK;

const GUIDATA: &str = include_str!("../../../tests/golden/gonna-guidata/project.json");
const PIEGA: &str = include_str!("../../../tests/golden/gonna-piega/project.json");
const ABITO: &str = include_str!("../../../tests/golden/abito/project.json");

fn set(engine: &mut Engine, curve: CurveId, slit: Option<(ClosureFrom, f64)>) {
    let slit = slit.map(|(from, mm)| Slit { from, mm });
    engine.submit(Command::Edit {
        edit: Edit::SetSlit { curve, slit },
        gesture: None,
    });
    engine.settle();
}

fn zip(engine: &mut Engine, curve: CurveId, mm: Option<f64>) {
    let closure = Some(Closure {
        from: ClosureFrom::Start,
        mm,
        kind: ClosureKind::Zip,
    });
    engine.submit(Command::Edit {
        edit: Edit::SetClosure { curve, closure },
        gesture: None,
    });
    engine.settle();
}

/// The seams of the acceptance: the centre back of the two skirts, the side of the skirt of the
/// dress, each from the end on the hem.
const CASES: [(&str, &str, CurveId, ClosurePlace); 3] = [
    ("gonna-guidata", GUIDATA, BACK, ClosurePlace::CentreBack),
    ("gonna-piega", PIEGA, BACK, ClosurePlace::CentreBack),
    ("abito", ABITO, CurveId(14), ClosurePlace::Left),
];

fn slits(engine: &Engine) -> &ClosureSet {
    engine.scene().pattern.slits()
}

/// Nine sizes: 200 mm open from the hem on both pieces, 35 mm of margin up to 20 mm above, a
/// circle where the sewing starts, a step before the hem, the two sides as long as each other;
/// and taken away, the table is the one of before.
#[test]
fn a_slit_opens_its_seam_from_the_hem() {
    for (name, json, curve, place) in CASES {
        for size in (38..=54).step_by(2) {
            let mut engine = garment(json, size);
            let plain = shown(&engine);
            set(&mut engine, curve, Some((ClosureFrom::End, 200.0)));
            let what = format!("{name} {size}");
            let c = slits(&engine).closures[0];
            assert_eq!((c.problem, c.note, c.place), (None, None, place), "{what}");
            assert_eq!((c.span, c.reaches), ([0.0, 200.0], [true, false]));
            assert_eq!(c.label_cm(), 20);
            let pattern = &engine.scene().pattern;
            let pieces: Vec<PieceId> = pattern.seam_pieces().collect();
            for e in &slits(&engine).edges {
                let seam = &pattern.seams().seams[e.seam as usize];
                assert!((seam.len_mm[0] - seam.len_mm[1]).abs() < 0.01, "{what}");
                let id = pieces[e.piece as usize];
                let outline = pattern.opened(id).expect("an outline");
                let points = outline.edge_points(e.edge as usize);
                let len: f64 = points.windows(2).map(|w| w[0].distance(w[1])).sum();
                let [from, to] = e.open_mm.expect("open");
                assert!((to - from - 200.0).abs() < 0.01, "{what}: {from}..{to}");
                let hem_first = from < 1e-9;
                assert!(hem_first || (to - len).abs() < 1e-6, "{what}: from the hem");
                // Across the seam: 35 mm in the slit and a little above, then what it was.
                assert!((e.margin_mm - SLIT_ALLOWANCE_MM).abs() < 1e-12);
                let cut = pattern.cut_line(id).expect("a cut line");
                for (mm, want) in [(60.0, 35.0), (150.0, 35.0), (214.0, 35.0), (226.0, 10.0)] {
                    let (at, out) = across(points, if hem_first { mm } else { len - mm });
                    let depth = depth(&cut.points, at, out);
                    assert!((depth - want).abs() < 0.3, "{what}: {depth} at {mm} mm");
                }
            }
            let stops: Vec<_> = slits(&engine).marks.iter().filter(|m| m.stop).collect();
            assert_eq!(stops.len(), slits(&engine).edges.len(), "{what}");
            assert!(stops.iter().all(|m| m.slider));
            let view = pattern.view();
            assert_eq!(view.slits.len(), 1);
            assert!(view.closures.is_empty(), "{what}: no zip");
            let kinds: Vec<_> = view.sewing.iter().map(|s| s.kind).collect();
            assert_eq!(
                kinds[kinds.len() - 2..],
                [SewingStepKind::Slit, SewingStepKind::Hem],
                "{what}"
            );
            set(&mut engine, curve, None);
            assert!(shown(&engine) == plain, "{what}: as before");
        }
    }
}

/// «Ci si entra?»: a slit opens the hem, which every one of these passes already; what is said of
/// the waist does not change, and with a slit the hem is never the place that is too narrow.
#[test]
fn a_slit_does_not_let_the_waist_through() {
    for (name, json, curve, _) in CASES {
        for size in [38, 44, 54] {
            let mut engine = garment(json, size);
            let before = *engine.scene().pattern.entry().expect("checked");
            set(&mut engine, curve, Some((ClosureFrom::End, 200.0)));
            let after = *engine.scene().pattern.entry().expect("checked");
            assert_eq!(after.verdict, before.verdict, "{name} {size}");
            assert_eq!(
                (after.way, after.at),
                (before.way, before.at),
                "{name} {size}"
            );
        }
    }
}

/// The table and its geometry.
fn shown(engine: &Engine) -> (PatternView, Vec<f32>) {
    let mut view = engine.scene().pattern.view().clone();
    view.revision = 0;
    (view, engine.pattern_geometry().to_vec())
}

/// The point `mm` along `points`, and the way out of the piece there.
fn across(points: &[DVec2], mm: f64) -> (DVec2, DVec2) {
    let mut left = mm;
    for w in points.windows(2) {
        let len = w[0].distance(w[1]);
        if left <= len {
            let dir = (w[1] - w[0]) / len;
            return (w[0] + dir * left, DVec2::new(-dir.y, dir.x));
        }
        left -= len;
    }
    panic!("{mm} mm is past the edge");
}

/// How far from `at` the closed line `cut` is, along `out`.
fn depth(cut: &[DVec2], at: DVec2, out: DVec2) -> f64 {
    let mut nearest = f64::INFINITY;
    for w in cut.windows(2) {
        let (a, ab) = (w[0] - at, w[1] - w[0]);
        let det = out.perp_dot(ab);
        if det.abs() < 1e-12 {
            continue;
        }
        let (t, s) = (a.perp_dot(ab) / det, a.perp_dot(out) / det);
        if t > 0.0 && (0.0..=1.0).contains(&s) {
            nearest = nearest.min(t);
        }
    }
    nearest
}

/// No notch is drawn along the open stretch, where nothing is matched, unless the seam is there
/// twice: the other side is sewn all the way, from the same drawing. One in the 20 mm above
/// is cut into the margin of the slit, and no notch of the garment turns into a mark inside a
/// piece because of it.
#[test]
fn no_notch_along_a_slit() {
    let (mut gone, mut above, mut kept) = (0, 0, 0);
    for (name, json, curve, place) in CASES {
        let twice = place == ClosurePlace::Left;
        for size in (38..=54).step_by(2) {
            for mm in [100.0, 200.0, 240.0] {
                let mut engine = garment(json, size);
                let pieces: Vec<PieceId> = engine.scene().pattern.seam_pieces().collect();
                let marks = |engine: &Engine, id| {
                    let marks = engine.scene().pattern.notches(id).expect("a piece");
                    marks.to_vec()
                };
                let plain: Vec<_> = pieces.iter().map(|&id| marks(&engine, id)).collect();
                set(&mut engine, curve, Some((ClosureFrom::End, mm)));
                let what = format!("{name} {size} {mm}");
                let pattern = &engine.scene().pattern;
                for (k, &id) in pieces.iter().enumerate() {
                    let now = marks(&engine, id);
                    let notches = pattern.seams().notches_of(k);
                    let mut want = plain[k].clone();
                    want.retain(|m| {
                        let n = &notches[m.notch as usize];
                        let mut edges = slits(&engine).edges.iter();
                        let open = edges.any(|e| {
                            (e.piece, e.edge) == (n.piece, n.edge)
                                && e.open_mm.is_some_and(|[a, b]| {
                                    (a - WIDE_SNAP_MM..b + WIDE_SNAP_MM).contains(&n.s_mm)
                                })
                        });
                        gone += usize::from(open && !twice);
                        kept += usize::from(open && twice);
                        !open || twice
                    });
                    assert_eq!(now.len(), want.len(), "{what}");
                    for (now, was) in now.iter().zip(&want) {
                        assert_eq!((now.notch, now.kind), (was.notch, was.kind), "{what}");
                        let deep = now.from.distance(notches[now.notch as usize].at);
                        above += usize::from((deep - SLIT_ALLOWANCE_MM).abs() < 0.3);
                    }
                }
            }
        }
    }
    println!("{gone} left out, {kept} for the other side, {above} in the margin above");
    assert!(gone > 0 && above > 0 && kept > 0, "{gone}, {above}, {kept}");
}

/// A border has a waistband or slits, not both: the band would be sewn across the open stretch.
/// The one that comes second is refused and says why; without the first it is there.
#[test]
fn a_border_has_a_band_or_a_slit() {
    let band = |engine: &mut Engine, mm| {
        let curve = CurveId(1);
        engine.submit(Command::Edit {
            edit: Edit::SetBand { curve, mm },
            gesture: None,
        });
        engine.settle();
    };
    for size in [38, 44, 54] {
        // The slit first: the band is refused, the table is that without it.
        let mut engine = garment(GUIDATA, size);
        set(&mut engine, BACK, Some((ClosureFrom::End, 200.0)));
        let slit = shown(&engine);
        band(&mut engine, Some(40.0));
        let view = engine.scene().pattern.view();
        assert_eq!(view.bands.len(), 1);
        assert_eq!(view.bands[0].problem, Some(BandProblem::Slit));
        assert!(view.extras.is_empty() && view.band_edges.is_empty());
        assert_eq!(slits(&engine).closures[0].problem, None);
        let (mut now, points) = shown(&engine);
        now.bands.clear();
        assert!((now, points) == slit, "{size}");
        // Without the slit the band is there.
        set(&mut engine, BACK, None);
        let view = engine.scene().pattern.view();
        assert_eq!(view.bands[0].problem, None);
        // The band first: the chip refuses the slit, nothing is written.
        let had = shown(&engine);
        engine.submit(Command::SetSlit {
            curve: BACK,
            on: true,
            gesture: GestureId(7),
        });
        engine.settle();
        assert!(engine.document().edges.closures().slit(BACK).is_none());
        assert!(shown(&engine) == had, "{size}");
        // One on the waist is on another border.
        band(&mut engine, None);
        set(&mut engine, BACK, Some((ClosureFrom::End, 200.0)));
        engine.submit(Command::Edit {
            edit: Edit::SetBand {
                curve: CurveId(0),
                mm: Some(40.0),
            },
            gesture: None,
        });
        engine.settle();
        assert_eq!(engine.scene().pattern.view().bands[0].problem, None);
        assert_eq!(slits(&engine).closures[0].problem, None);
    }
}

/// The bounds: the end of the chain, the opening of the program, a zip, the hips; and the ends
/// that are on no hem.
#[test]
fn a_slit_stops_before_the_hips_the_zip_and_the_other_seams() {
    let mut engine = garment(GUIDATA, 44);
    set(&mut engine, BACK, Some((ClosureFrom::End, 900.0)));
    let c = slits(&engine).closures[0];
    let seam = engine.scene().pattern.seams().seams[1].len_mm[0];
    let found = engine.scene().pattern.openings()[0].total_mm;
    assert_eq!(c.note, Some(ClosureNote::Short));
    assert!(
        (seam - found - 20.0 - c.span[1]).abs() < 1.0,
        "{c:?}: {seam} less {found}"
    );
    assert_eq!(c.seam_mm, c.span[1]);
    // The side has no opening: up to the hips.
    set(&mut engine, CurveId(2), Some((ClosureFrom::End, 900.0)));
    let side = slits(&engine).closures[0];
    assert!(
        side.span[1] > c.span[1] + 15.0 && side.span[1] < 450.0,
        "{side:?}"
    );
    set(&mut engine, CurveId(2), None);
    // A zip on the same line, down to a hand from the hem: 20 mm stay sewn between the two.
    zip(&mut engine, BACK, Some(530.0));
    let c = slits(&engine).closures[0];
    assert!((c.span[1] - (seam - 550.0)).abs() < 0.01, "{c:?}");
    assert_eq!(engine.document().edges.closures().iter().len(), 1);
    assert_eq!(engine.document().edges.closures().slits().len(), 1);
    // Up to the hem: no room is left.
    zip(&mut engine, BACK, None);
    let c = slits(&engine).closures[0];
    assert_eq!(c.problem, Some(ClosureProblem::NoRoom), "{c:?}");
    assert_eq!(slits(&engine).edges.len(), 0);

    let mut engine = garment(ABITO, 44);
    for (curve, from) in [
        (CurveId(14), ClosureFrom::Start),
        (CurveId(3), ClosureFrom::End),
        (CurveId(4), ClosureFrom::Start),
    ] {
        set(&mut engine, curve, Some((from, 100.0)));
        let c = slits(&engine).closures[0];
        assert_eq!(
            c.problem,
            Some(ClosureProblem::NotAtHem),
            "{curve:?} {from:?}"
        );
        set(&mut engine, curve, None);
    }
}

/// On the garment worn: the seam has the pairs of before but those under the slit, on the left
/// alone of a side, and the vertices beside it are of a finished edge as stiff as a hem.
#[test]
fn the_seam_is_not_sewn_under_the_slit() {
    for (name, json, curve, place) in CASES {
        let mut engine = garment(json, 44);
        let whole = worn(&engine);
        set(&mut engine, curve, Some((ClosureFrom::End, 200.0)));
        let open = worn(&engine);
        let (a, b) = (
            whole.garment().expect("worn"),
            open.garment().expect("worn"),
        );
        let moved = a
            .positions
            .iter()
            .zip(&b.positions)
            .filter(|(p, q)| p.map(f32::to_bits) != q.map(f32::to_bits));
        let moved = moved.count();
        let (pairs, less) = (whole.sewing().pairs, open.sewing().pairs);
        let gone = pairs - less;
        println!("{name}: {gone} pairs of {pairs}");
        // 200 mm by 15.
        assert!((12..=15).contains(&gone), "{name}: {gone}");
        let kept: Vec<_> = open
            .sewing()
            .pair_links()
            .iter()
            .map(|l| [l.a, l.b])
            .collect();
        let cut = whole
            .sewing()
            .pair_links()
            .iter()
            .filter(|l| !kept.contains(&[l.a, l.b]));
        for l in cut {
            for v in [l.a, l.b] {
                let at = b.positions[v as usize];
                if place == ClosurePlace::Left {
                    assert!(at[0] > 0.0, "{name}: on the left of the wearer");
                }
                let trim = open.trim()[v as usize];
                assert!(
                    (trim[0][EDGE] - REACH_MM).abs() < 1e-3,
                    "{name}: a finished edge"
                );
            }
        }
        // Only what the pairs taken away held is posed apart.
        assert_eq!(moved, 2 * gone as usize, "{name}");
        assert!(open.pose_crosses() == whole.pose_crosses(), "{name}");
        // Taken away, the garment is that of before to the bit.
        set(&mut engine, curve, None);
        assert!(worn(&engine).garment() == whole.garment(), "{name}");
    }
}

fn worn(engine: &Engine) -> DrapeScene {
    let mut scene = DrapeScene::new();
    scene.update(&DrapeInput {
        body: &engine.scene().body,
        pattern: &engine.scene().pattern,
        on: true,
        curves_done: true,
        clock: None,
        hold: false,
    });
    assert_eq!(scene.status(), DrapeStatus::Ready);
    scene
}
