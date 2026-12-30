//! Which lines of the golden garments take a pocket, and where it is, at the nine sizes (M8,
//! `docs/plans/M8-tasche.md`, T3): the side seams of the skirts, the trousers, the dresses and
//! the jumpsuit, and no other line; the stretch sewn to the bag as long on both pieces; and the
//! garment the same with and without: what is worn, whether it can be put on, its outlines.

use glam::DVec2;
use mou_core::scene::closures::pockets::PocketSet;
use mou_core::scene::entry::Entry;
use mou_core::{
    ClosureFrom, Command, CurveId, Edit, Engine, GestureId, Measurement, Mode, Pocket, PocketSides,
};

const SIZES: [u32; 9] = [38, 40, 42, 44, 46, 48, 50, 52, 54];

/// The side seams of every golden garment, and on which sides they are.
const SIDES: [(&str, &[u32], PocketSides); 13] = [
    ("abito", &[14], PocketSides::Both),
    ("abito-lungo", &[14], PocketSides::Both),
    ("abito-monospalla", &[14, 15], PocketSides::One),
    ("corpetto", &[], PocketSides::Both),
    ("corpetto-manica", &[], PocketSides::Both),
    ("corpetto-manica-lunga", &[], PocketSides::Both),
    ("corpetto-piega", &[], PocketSides::Both),
    ("gonna", &[4], PocketSides::Both),
    ("gonna-guidata", &[2], PocketSides::Both),
    ("gonna-piega", &[4], PocketSides::Both),
    ("gonna-ruota", &[4], PocketSides::Both),
    ("pantaloni", &[2], PocketSides::Both),
    ("tuta", &[12], PocketSides::Both),
];

fn settle(engine: &mut Engine) {
    assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES);
}

fn open(name: &str, size: u32) -> Engine {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/golden")
        .join(name)
        .join("project.json");
    let json = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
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

/// A tap on the switch of `curve`.
fn tap(engine: &mut Engine, curve: CurveId, on: bool) {
    engine.submit(Command::SetPocket {
        curve,
        on,
        gesture: GestureId(2),
    });
    settle(engine);
}

fn pockets(engine: &Engine) -> &PocketSet {
    engine.scene().pattern.pockets().0
}

/// The seam lines of the garment, each in the frame of its piece: on the table a piece moves
/// with its cut line, which is wider along a pocket.
fn outlines(engine: &Engine) -> Vec<Vec<DVec2>> {
    let pattern = &engine.scene().pattern;
    let line = |id| pattern.opened(id).expect("an outline").points.clone();
    pattern.seam_pieces().map(line).collect()
}

/// Whether the side is drawn as two lines, that meet at the hips.
fn on_two_lines(what: &str) -> bool {
    what.starts_with("pantaloni") || what.starts_with("tuta")
}

/// What a pocket leaves as it is.
struct State {
    entry: Option<Entry>,
    revision: u32,
    outlines: Vec<Vec<DVec2>>,
}

fn state(engine: &Engine) -> State {
    let pattern = &engine.scene().pattern;
    State {
        entry: pattern.entry().copied(),
        revision: pattern.garment_revision(),
        outlines: outlines(engine),
    }
}

fn same(now: &State, before: &State, what: &str) {
    assert_eq!(now.entry, before.entry, "{what}");
    assert!(now.outlines == before.outlines, "{what}: other outlines");
    assert_eq!(now.revision, before.revision, "{what}: it falls again");
}

/// The stretch and the opening of every pocket, on the pieces.
fn check(engine: &Engine, what: &str) {
    let set = pockets(engine);
    let pattern = &engine.scene().pattern;
    let ids: Vec<_> = pattern.seam_pieces().collect();
    for (k, p) in (0..).zip(&set.pockets) {
        assert_eq!(p.problem, None, "{what}");
        assert!((p.span[1] - p.span[0] - 190.0).abs() < 1e-9, "{what}");
        assert!((p.open[1] - p.open[0] - 150.0).abs() < 1e-9, "{what}");
        assert!((p.open[0] - p.span[0] - 20.0).abs() < 1e-9, "{what}");
        // Below the waist of the body, which the garment may start a little above.
        assert!((70.0..75.0).contains(&p.span[0]), "{what}: {:?}", p.span);
        assert_eq!(p.below.is_some(), on_two_lines(what), "{what}");
        assert!(p.seam_mm - p.span[0] >= 300.0, "{what}");
        let edges: Vec<_> = set.edges.iter().filter(|e| e.closure == k).collect();
        let parts = if on_two_lines(what) { 2 } else { 1 };
        assert_eq!(edges.len(), 2 * parts, "{what}");
        let mut lengths = [0.0; 2];
        for (n, e) in edges.iter().enumerate() {
            let seam = if n < 2 { Some(p.seam) } else { p.below };
            assert_eq!(Some(e.seam), seam);
            let [from, to] = e.open_mm.expect("a stretch");
            let outline = pattern.opened(ids[e.piece as usize]).expect("an outline");
            let len = outline.edges[e.edge as usize].len_mm;
            assert!(0.0 <= from && from < to && to <= len, "{what}");
            let k = usize::from(e.piece != edges[0].piece);
            lengths[k] += to - from;
        }
        for (e, long) in edges.iter().zip(lengths) {
            assert!((long - 190.0).abs() < 0.5, "{what}: {long}");
            // The circles are 20 mm inside the stretch, one at each end of the opening.
            let marks = set.marks.iter().filter(|m| m.closure == k);
            let own: Vec<_> = marks.filter(|m| m.piece == e.piece).collect();
            assert_eq!(own.len(), 2, "{what}");
            let chord = own[0].at.distance(own[1].at);
            assert!((145.0..150.5).contains(&chord), "{what}: {chord}");
        }
        // The bag is as long as the stretch on both pieces.
        for bag in pattern.pockets().1.parts().iter().filter(|b| b.pocket == k) {
            for long in lengths {
                let bag = bag.piece.edges[0].len_mm;
                assert!((bag - long).abs() < 0.01, "{what}: {bag}");
            }
        }
        assert!((lengths[0] - lengths[1]).abs() < 0.01, "{what}");
    }
}

#[test]
fn only_the_side_seams_of_the_golden_garments_take_a_pocket() {
    for (name, lines, sides) in SIDES {
        for size in SIZES {
            let what = format!("{name} {size}");
            let mut engine = open(name, size);
            let before = state(&engine);
            let mut curves = engine.document().lines.curve_ids().to_vec();
            curves.extend([CurveId::CENTRE_FRONT, CurveId::CENTRE_BACK]);
            for &curve in &curves {
                tap(&mut engine, curve, true);
            }
            let on: Vec<u32> = pockets(&engine).pockets.iter().map(|p| p.curve.0).collect();
            assert_eq!(on, lines, "{what}");
            let asked = engine.document().edges.closures().pockets().len();
            assert_eq!(asked, lines.len(), "{what}: refused, not written");
            assert!(pockets(&engine).pockets.iter().all(|p| p.sides == sides));
            check(&engine, &what);
            same(&state(&engine), &before, &what);
            for &curve in &curves {
                tap(&mut engine, curve, false);
            }
            assert_eq!(*pockets(&engine), PocketSet::default(), "{what}");
            same(&state(&engine), &before, &what);
        }
    }
}

/// Uniform in `0..1`: the linear congruential generator of Knuth's MMIX (TAOCP 3.3.4).
fn uniform(state: &mut u64) -> f64 {
    *state = state
        .wrapping_mul(6_364_136_223_846_793_005)
        .wrapping_add(1_442_695_040_888_963_407);
    // The upper 53 bits, which an f64 holds exactly.
    #[allow(clippy::cast_precision_loss)]
    let unit = (*state >> 11) as f64 / (1_u64 << 53) as f64;
    unit
}

/// Bodies drawn at random within the sliders, also ones no one has: the same lines have the
/// switch, and the pockets that hold are right. Those refused are counted, with `--nocapture`.
#[test]
fn bodies_at_random_within_the_sliders() {
    let mut random = 0x4d38_u64;
    let (mut held, mut refused) = (0, Vec::new());
    for (name, lines, _) in SIDES {
        let mut engine = open(name, 44);
        for body in 0..8 {
            for key in Measurement::ALL {
                let spec = key.spec();
                let value = spec.min_mm + uniform(&mut random) * (spec.max_mm - spec.min_mm);
                let value_mm = value.round();
                engine.submit(Command::Edit {
                    edit: Edit::SetMeasurement { key, value_mm },
                    gesture: None,
                });
            }
            settle(&mut engine);
            let mut curves = engine.document().lines.curve_ids().to_vec();
            curves.extend([CurveId::CENTRE_FRONT, CurveId::CENTRE_BACK]);
            // Written also where a tap would be refused: a pocket already there when the body
            // changes.
            for &curve in &curves {
                for from in [ClosureFrom::End, ClosureFrom::Start] {
                    let pocket = Some(Pocket { from, mm: 150.0 });
                    engine.submit(Command::Edit {
                        edit: Edit::SetPocket { curve, pocket },
                        gesture: None,
                    });
                }
            }
            settle(&mut engine);
            let set = pockets(&engine);
            let mut on: Vec<u32> = set.pockets.iter().map(|p| p.line.0).collect();
            // The other line of a side is refused, and names itself.
            on.retain(|line| lines.contains(line));
            assert_eq!(on, lines, "{name} {body}");
            for p in &set.pockets {
                let other = on_two_lines(name) && !lines.contains(&p.curve.0);
                match p.problem {
                    None => held += 1,
                    Some(_) if other => {}
                    Some(why) => refused.push(format!("{name}, body {body}: {why:?}")),
                }
            }
            for &curve in &curves {
                tap(&mut engine, curve, false);
            }
        }
    }
    println!("{held} pockets hold; refused: {refused:#?}");
    assert!(held >= 60, "{held} pockets only");
}
