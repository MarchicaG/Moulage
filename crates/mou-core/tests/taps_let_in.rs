//! A garment that can be put on can be put on after any tap, or the tap was refused before (D224):
//! every switch and the buttons, on every line of every golden garment, at three sizes. And what an
//! independent review found against it.
//!
//! How a centre is cut (on the fold, sewn, open) is not among them: closing the opening is what the user
//! asks there, and the check says what it does.

#[path = "common/walk.rs"]
#[allow(dead_code)]
mod walk;

use mou_core::scene::entry::Verdict;
use mou_core::{
    Command, CuffProblem, CurveId, Engine, Event, GestureId, PatternEdgeKind, UiUpdate,
};
use walk::{BACK, FRONT, Step, Walk};

/// Every golden garment.
const ALL: [&str; 19] = [
    "abito",
    "abito-chemisier",
    "abito-lungo",
    "abito-monospalla",
    "abito-volant",
    "camicetta",
    "camicia",
    "corpetto",
    "corpetto-manica",
    "corpetto-manica-lunga",
    "corpetto-piega",
    "gonna",
    "gonna-guidata",
    "gonna-piega",
    "gonna-ruota",
    "gonna-volant",
    "pantaloni",
    "pantaloni-patta",
    "tuta",
];
const SIZES: [u32; 9] = [38, 40, 42, 44, 46, 48, 50, 52, 54];
const SWITCHES: [&str; 11] = [
    "zip", "fly", "slit", "pocket", "band", "facing", "bias", "flounce", "collar", "frontZip",
    "cuff",
];

fn verdict(walk: &Walk) -> Option<Verdict> {
    walk.engine.scene().pattern.entry().map(|e| e.verdict)
}

fn worn(walk: &Walk) -> bool {
    let yes = [Verdict::Yes, Verdict::Just, Verdict::Stretch];
    verdict(walk).is_some_and(|v| yes.contains(&v))
}

fn steps(engine: &Engine) -> usize {
    engine.history().undo_steps()
}

fn at(name: &str, steps: &[Step]) -> Walk {
    let mut walk = Walk::new(Some(name));
    for step in steps {
        walk.step(step)
            .unwrap_or_else(|f| panic!("{name} {step:?}: {f:?}"));
    }
    walk
}

fn select(walk: &mut Walk, line: u32) {
    walk.engine
        .submit(Command::SelectCurve { id: CurveId(line) });
    walk.engine.settle();
}

/// Every line of the pieces on the table with a piece it is on, and the taps there.
fn taps(walk: &Walk) -> Vec<Step> {
    let mut lines: Vec<(u32, u32)> = Vec::new();
    for piece in &walk.view().pieces {
        for edge in piece
            .edges
            .iter()
            .filter(|e| e.kind != PatternEdgeKind::Dart)
        {
            // A centre is asked on each of its pieces: they may be cut in different ways.
            let known = lines
                .iter()
                .any(|l| l.1 == edge.curve.0 && (!edge.curve.is_centre() || l.0 == piece.id.0));
            if !known {
                lines.push((piece.id.0, edge.curve.0));
            }
        }
    }
    let of = |&(piece, line): &(u32, u32)| {
        let buttons = CurveId(line)
            .is_centre()
            .then_some(Step::Buttons(15, piece, line));
        let switch = move |kind| Step::Tap(kind, piece, line);
        SWITCHES.into_iter().map(switch).chain(buttons)
    };
    lines.iter().flat_map(of).collect()
}

#[test]
fn a_garment_that_can_be_put_on_still_can_after_any_tap() {
    let (mut made, mut refused, mut wrong) = (0, 0, Vec::new());
    for name in ALL {
        for size in [38, 44, 54] {
            let mut walk = at(name, &[Step::Size(size)]);
            if !worn(&walk) {
                continue;
            }
            let own = steps(&walk.engine);
            for tap in taps(&walk) {
                if let Err(fault) = walk.step(&tap) {
                    wrong.push(format!("{name} {size} {tap:?}: {fault:?}"));
                }
                if steps(&walk.engine) == own {
                    refused += 1;
                    continue;
                }
                made += 1;
                if !worn(&walk) {
                    wrong.push(format!("{name} {size} {tap:?}: {:?}", verdict(&walk)));
                }
                while steps(&walk.engine) > own {
                    walk.step(&Step::Undo).expect("an undo");
                }
                assert!(worn(&walk), "{name} {size} {tap:?}: undone");
            }
        }
    }
    println!("{made} taps, {refused} not offered");
    assert!(wrong.is_empty(), "{wrong:#?}");
    assert!(made > 600, "{made}");
}

/// Buttons stop above the crotch: in place of the opening of the jumpsuit they let nobody in, at any size.
/// Down the front they go in once the back has its zip, as it is said; down the back a zip goes instead.
#[test]
fn the_buttons_of_the_jumpsuit_are_refused_before_the_tap() {
    for size in SIZES {
        let mut walk = at("tuta", &[Step::Size(size)]);
        for (centre, piece) in [(FRONT, 0), (BACK, 1)] {
            let (curve, back) = (CurveId(centre), CurveId(BACK));
            let own = walk.engine.document().clone();
            walk.step(&Step::Buttons(15, piece, centre))
                .expect("no fault");
            assert!(*walk.engine.document() == own, "{size}");
            let said = walk.engine.interaction().buttons_shut.expect("why");
            assert_eq!((said.curve, said.zip), (curve, Some(back)), "{size}");
            // Nor does the command alone.
            let gesture = GestureId(900);
            let mm = Some(15);
            walk.engine
                .submit(Command::SetButtons { curve, mm, gesture });
            walk.engine.settle();
            assert!(*walk.engine.document() == own, "{size}");
        }
        walk.step(&Step::Tap("zip", 1, BACK)).expect("the zip");
        walk.step(&Step::Buttons(15, 0, FRONT))
            .expect("the buttons");
        let mut centres = walk.engine.document().edges.centres();
        assert!(centres.any(|(at, kind)| at.curve.0 == FRONT && kind.button_mm() == Some(15)));
        drop(centres);
        assert!(worn(&walk), "{size}");
    }
}

/// The pattern is of all the sizes: a zip tapped at one lets in at every size the garment could be put on
/// at. Of the nine sizes, all tried once by hand, those where it was not so and the ends.
#[test]
fn a_zip_put_at_a_size_lets_in_at_all() {
    let (mut zips, mut wrong) = (0, Vec::new());
    let others = [38, 42, 54];
    for name in ALL {
        let bare = others.map(|size| worn(&at(name, &[Step::Size(size)])));
        for size in [44, 54] {
            let mut walk = at(name, &[Step::Size(size)]);
            let own = steps(&walk.engine);
            let zip = |tap: &Step| matches!(tap, Step::Tap("zip" | "frontZip", ..));
            for tap in taps(&walk).into_iter().filter(zip) {
                walk.step(&tap).expect("a tap");
                if steps(&walk.engine) == own {
                    continue;
                }
                zips += 1;
                for (other, bare) in others.into_iter().zip(bare) {
                    walk.step(&Step::Size(other)).expect("a size");
                    if bare && !worn(&walk) {
                        wrong.push(format!("{name} {size} {tap:?} at {other}"));
                    }
                }
                while steps(&walk.engine) > own {
                    walk.step(&Step::Undo).expect("an undo");
                }
            }
        }
    }
    println!("{zips} zips");
    assert!(wrong.is_empty(), "{wrong:#?}");
    assert!(zips > 40, "{zips}");
}

/// A sleeve let down past its line: the cuff takes its height off the lengthening, the sleeve ends in the
/// same place and the hand still goes through; taken off, all is as it was, also in a file opened again.
#[test]
fn a_cuff_on_a_sleeve_let_down() {
    let end = CurveId(11);
    for (size, mm) in [(38, 130.0), (44, 130.0), (44, 60.0), (54, 130.0)] {
        let what = format!("{size} +{mm}");
        let first = [Step::Size(size), Step::Ease(0.0), Step::Drop(end.0, mm)];
        let mut walk = at("camicetta", &first);
        let was = (worn(&walk), walk.engine.document().clone());
        walk.step(&Step::Tap("cuff", 2, end.0)).expect("a cuff");
        let doc = walk.engine.document();
        assert_eq!(doc.edges.bands().cuff(end), Some(60.0), "{what}");
        assert_eq!(doc.edges.drop(end), mm - 60.0, "{what}");
        assert!(doc.lines == was.1.lines, "{what}");
        assert_eq!(walk.view().cuffs[0].problem, None, "{what}");
        assert!(was.0 && worn(&walk), "{what}");
        // Where nothing of the lengthening is left a file does not say where the cuff came from: taken off
        // there, the line comes down instead, to the same end.
        if mm > 60.0 {
            walk.step(&Step::Reopen).expect("a file");
        }
        walk.step(&Step::Tap("cuff", 2, end.0)).expect("no cuff");
        assert!(*walk.engine.document() == was.1, "{what}");
    }
    // One less long than the cuff: the line goes up by what is left.
    let mut walk = at("camicetta", &[Step::Drop(end.0, 20.0)]);
    let was = walk.engine.document().clone();
    walk.step(&Step::Tap("cuff", 2, end.0)).expect("a cuff");
    let doc = walk.engine.document();
    assert_eq!(doc.edges.drop(end), 0.0);
    assert_ne!(doc.lines, was.lines);
    walk.step(&Step::Tap("cuff", 2, end.0)).expect("no cuff");
    assert_eq!(*walk.engine.document(), was);
}

/// The wrist of this sleeve, gathered and without ease, is too short for a cuff: the chip says so, and
/// the command alone changes nothing, not even the line.
#[test]
fn a_cuff_that_would_not_hold_changes_nothing() {
    let end = 11;
    let mut walk = at("corpetto-manica-lunga", &[Step::Ease(0.0)]);
    let pieces: Vec<u32> = (walk.view().pieces.iter())
        .filter(|p| p.edges.iter().any(|e| e.curve.0 == end))
        .map(|p| p.id.0)
        .collect();
    for piece in pieces {
        walk.step(&Step::Gather(piece, end)).expect("gathers");
    }
    let (own, made) = (walk.engine.document().clone(), steps(&walk.engine));
    select(&mut walk, end);
    let chip = walk.engine.interaction().cuff.expect("the end of a sleeve");
    assert_eq!(chip.problem, Some(CuffProblem::Length));
    let (curve, mm, gesture) = (CurveId(end), Some(60.0), GestureId(900));
    walk.engine.submit(Command::SetCuff { curve, mm, gesture });
    walk.engine.submit(Command::EndGesture { gesture });
    walk.engine.settle();
    assert_eq!(*walk.engine.document(), own);
    assert_eq!(steps(&walk.engine), made);
}

/// The zip down the front of the jumpsuit takes the flounce there away, and says it before.
#[test]
fn the_front_zip_says_that_the_flounce_goes() {
    let mut walk = at("tuta", &[Step::Tap("flounce", 2, FRONT)]);
    assert_eq!(walk.view().flounces[0].problem, None);
    // The walk compares what is said with what goes.
    walk.step(&Step::Tap("frontZip", 0, 0))
        .expect("said before");
    assert!(walk.view().flounces[0].problem.is_some());
    assert_eq!(walk.view().closures.len(), 1);
}

/// A bodice let down over the hips, its neckline opened wide at the back, with the back on the fold: what
/// the neckline gained is nothing at the hem, and at the old waist no more than the turn of the piece. So
/// the check knows, where it was unsure; and opened wide enough the bodice does go over the head.
#[test]
fn a_neckline_opened_wide_does_not_silence_the_check() {
    let entry = |mm: f32, along: f32| {
        let opened = Step::Drag("spread", 1, 0, mm, along, false);
        let steps = [Step::Drop(4, 190.0), opened, Step::Centre("fold", 1, BACK)];
        let walk = at("corpetto-manica", &steps);
        let entry = walk.engine.scene().pattern.entry().expect("an entry");
        // The old waist by the turn of the back: a point turns sideways by as much as it is up the hem.
        let back = walk.view().pieces.iter().filter(|p| p.id.0 == 1);
        let edges = back.flat_map(|p| &p.edges);
        let turn = edges.map(|e| e.turn_deg).fold(0.0, f64::max).to_radians();
        (entry.verdict, entry.have_mm, 784.0 + 2.0 * turn * 190.0)
    };
    for (mm, along, verdict) in [
        (60.0, 0.0, Verdict::No),
        (100.0, 100.0, Verdict::No),
        (193.0, 188.0, Verdict::Just),
    ] {
        let (said, have, turned) = entry(mm, along);
        println!("{mm} {along}: {said:?}, {have:.0} of {turned:.0}");
        assert_eq!(said, verdict, "{mm} {along}");
        assert!(have <= turned + 2.0 && have > turned - 30.0);
    }
}

/// A bodice let down over the hips is cut wider than it was before D220: a file with one says so when it
/// is opened, once; an example, and a garment without, say nothing.
#[test]
fn a_saved_bodice_let_down_says_that_it_is_wider() {
    let told = |command: Command| {
        let mut engine = Engine::new();
        engine.submit(Command::SetMode {
            mode: mou_core::Mode::Pattern,
        });
        engine.submit(command);
        let mut told = 0;
        for _ in 0..60 {
            engine.process();
            let up = engine.write_update_json().map(str::to_owned);
            let up = up.map(|up| serde_json::from_str::<UiUpdate>(&up).expect("an update"));
            let events = up.into_iter().flat_map(|up| up.events);
            told += events.filter(|e| *e == Event::HemsWidened {}).count();
        }
        told
    };
    let mut walk = at("corpetto-manica", &[Step::Drop(4, 190.0)]);
    walk.engine.submit(Command::SaveDocument {});
    walk.engine.process();
    let json = walk.engine.take_document();
    let example = json.clone();
    assert_eq!(told(Command::LoadDocument { json }), 1);
    assert_eq!(told(Command::OpenExample { json: example }), 0);
    let json = walk::golden("corpetto-manica");
    assert_eq!(told(Command::LoadDocument { json }), 0);
}
