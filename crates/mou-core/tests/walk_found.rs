//! What the walks by chance (`walk.rs`) found, each as the shortest sequence of taps that lost
//! something without a word. The rules are those of the walk (`common/walk.rs`).

#[path = "common/walk.rs"]
#[allow(dead_code)]
mod walk;

use mou_core::scene::entry::Verdict;
use mou_core::{
    ClosureProblem, CurveId, FlounceProblem, FlounceSpec, LapProblem, PieceStatus, PocketProblem,
};
use walk::{BACK, BODY, FRONT, Step, Step::*, Walk, sewn};

/// The garment after `steps`, none of which breaks a rule, nor all of them undone and done again,
/// saved and opened, printed.
fn after(name: &str, steps: &[Step]) -> Walk {
    let mut walk = Walk::new(Some(name));
    for (k, step) in steps.iter().enumerate() {
        walk.step(step)
            .unwrap_or_else(|fault| panic!("{name}, step {k}, {step:?}: {fault:?}"));
    }
    let mut again = Walk::new(Some(name));
    for step in steps {
        again.step(step).expect("as before");
    }
    again.whole().unwrap_or_else(|f| panic!("{name}: {f:?}"));
    walk
}

/// A slider or a tap that leaves its gesture open: what the next tap takes away is said all the same.
#[test]
fn a_gesture_left_open_does_not_silence_the_next_tap() {
    after(
        "gonna-piega",
        &[
            Tap("flounce", 1, 1),
            Margin(1, 1, 27.0),
            Buttons(20, 1, BACK),
        ],
    );
    after(
        "tuta",
        &[
            Tap("frontZip", 0, 0),
            Node(5, 27.0, 0.0, true),
            Buttons(20, 0, FRONT),
        ],
    );
}

/// A tap on a switch is a step by itself: the next one is another, to undo one at a time.
#[test]
fn a_tap_that_does_not_end_its_gesture_is_a_step() {
    let mut walk = Walk::new(Some("abito"));
    let steps = walk.engine.history().undo_steps();
    walk.step(&Tap("slit", 3, BACK)).expect("a slit");
    assert_eq!(walk.engine.history().open_gesture(), None);
    walk.step(&Tap("pocket", 0, 1))
        .expect("a pocket or nothing");
    assert_eq!(walk.engine.history().open_gesture(), None);
    assert!(walk.engine.history().undo_steps() > steps);
}

/// A half is of the piece most of it was of, though a face on the line is counted with the other side:
/// a band below the bust, on a dress already divided down the front.
#[test]
fn every_part_of_a_piece_divided_twice_is_a_piece() {
    after(
        "abito-monospalla",
        &[Size(52), Node(4, -29.0, -29.0, true), Trace(0), Trace(3)],
    );
}

/// A cuff on an end of a sleeve that a node dragged since makes of other lines.
#[test]
fn a_cuff_whose_end_has_other_lines_now_does_not_break() {
    after(
        "camicetta",
        &[
            Tap("cuff", 2, 11),
            Node(23, -6.0, 38.0, true),
            Node(23, 6.0, -38.0, false),
        ],
    );
}

/// Buttons down a part of the centre: a tap puts them down the rest, and says what goes with it.
#[test]
fn more_buttons_beside_buttons_say_what_they_take() {
    after(
        "pantaloni-patta",
        &[
            Buttons(20, 1, FRONT),
            Stroke(true, [495.0, 643.0], [359.0, 467.0]),
            Centre("seam", 0, FRONT),
            Buttons(12, 1, FRONT),
        ],
    );
}

/// Buttons that the shape of the centre refuses take nothing away, and are not said to.
#[test]
fn buttons_that_cannot_be_take_nothing() {
    let walk = after(
        "gonna-volant",
        &[Bend(0, -36.0, -25.0), Buttons(12, 0, FRONT)],
    );
    assert!(
        sewn(walk.view(), false)
            .iter()
            .any(|own| own.0 == "flounce")
    );
}

/// What the buttons take away is what they do: down a centre in two stretches that cannot both have
/// them, and down one that a dart cuts.
#[test]
fn buttons_down_a_difficult_centre_say_what_they_take() {
    after(
        "gonna-volant",
        &[Node(14, 34.0, 7.0, false), Buttons(20, 1, BACK)],
    );
    after(
        "gonna-volant",
        &[
            Tap("slit", 1, BACK),
            Stroke(false, [437.0, 456.0], [444.0, 462.0]),
            Buttons(20, 1, BACK),
        ],
    );
}

/// The facing takes the place of the collar also on a neckline where it does not hold.
#[test]
fn a_facing_that_does_not_hold_says_that_the_collar_goes() {
    after(
        "abito-chemisier",
        &[
            Bend(1, -24.0, 21.0),
            Tap("collar", 0, 0),
            Tap("facing", 0, 0),
        ],
    );
}

/// Buttons that go because the other centre has some: the pattern has them, refused, and says why.
#[test]
fn buttons_refused_by_the_other_centre_stay_in_sight() {
    let walk = after(
        "gonna-guidata",
        &[
            DeleteLine(2),
            Centre("open", 0, FRONT),
            Buttons(12, 0, BACK),
            Buttons(20, 0, FRONT),
        ],
    );
    let mut laps = walk.view().laps.iter();
    assert!(laps.any(|lap| lap.problem == Some(LapProblem::Bent)));
}

/// A line that is sewn nowhere any more keeps what it had in the document: the pattern says it.
#[test]
fn what_is_on_a_line_no_longer_sewn_is_said() {
    let walk = after("abito-lungo", &[Tap("slit", 5, 16), DeletePiece(4)]);
    let own = &walk.view().slits[0];
    assert_eq!(own.problem, Some(ClosureProblem::Unsewn));
    let own = own.curve;
    // The switch is still there on what is left of the line, to take it away.
    let mut walk = walk;
    walk.engine
        .submit(mou_core::Command::SelectCurve { id: own });
    walk.engine.settle();
    let chip = walk.engine.interaction().slit.expect("the chip");
    assert_eq!(
        (chip.on, chip.problem),
        (true, Some(ClosureProblem::Unsewn))
    );
    let gesture = mou_core::GestureId(9000);
    let off = mou_core::Command::SetSlit {
        curve: own,
        on: false,
        gesture,
    };
    walk.engine.submit(off);
    walk.engine.settle();
    assert_eq!(walk.view().slits, []);

    let walk = after(
        "abito",
        &[Tap("zip", 2, 4), Node(8, -1.0, 25.0, false), Mirror],
    );
    let zips = &walk.view().closures;
    assert!(zips.iter().all(|c| c.curve.0 != 4 || c.problem.is_some()));

    let walk = after("pantaloni", &[Tap("pocket", 0, 2), Trace(5)]);
    let why = walk.view().pockets[0].problem;
    assert!(
        matches!(why, Some(PocketProblem::Unsewn | PocketProblem::Shape)),
        "{why:?}"
    );
}

/// So does a centre that is cut open or on the fold, and the switch is there to take it away.
#[test]
fn a_fly_whose_centre_is_opened_is_said() {
    let walk = after(
        "pantaloni-patta",
        &[DeleteNode(2), Centre("open", 0, FRONT)],
    );
    let own = walk.view().closures.iter().find(|c| c.curve.0 == FRONT);
    assert_eq!(own.expect("the zip").problem, Some(ClosureProblem::Unsewn));
    let edge = walk.view().pieces[0]
        .edges
        .iter()
        .any(|e| e.curve == CurveId::CENTRE_FRONT);
    let mut walk = walk;
    let piece = u32::from(!edge);
    walk.step(&Tap("zip", piece, FRONT))
        .expect("it is taken away");
    assert!(walk.view().closures.iter().all(|c| c.curve.0 != FRONT));
}

/// `SetFlounce` sent without looking at the chip leaves the collar and the cuff where they are.
#[test]
fn a_flounce_does_not_take_a_collar_nor_a_cuff_away() {
    for (name, kind) in [("abito-chemisier", "collar"), ("corpetto-manica", "cuff")] {
        let mut walk = Walk::new(Some(name));
        let own = |walk: &Walk| {
            let own = sewn(walk.view(), false);
            own.into_iter()
                .find(|o| o.0 == kind)
                .map(|o| mou_core::CurveId(o.1))
        };
        if own(&walk).is_none() {
            let v = walk.view();
            let on = if kind == "cuff" {
                &v.cuffable
            } else {
                &v.collarable
            };
            let curve = on.first().expect("a line for it").0;
            let mut pieces = v.pieces.iter();
            let piece = pieces.find(|p| p.edges.iter().any(|e| e.curve.0 == curve));
            let piece = piece.expect("its piece").id.0;
            walk.step(&Tap(kind, piece, curve)).expect("it is put");
        }
        let curve = own(&walk).unwrap_or_else(|| panic!("{name}: no {kind}"));
        let before = walk.engine.document().clone();
        let gesture = mou_core::GestureId(9000);
        let flounce = Some(FlounceSpec::FIRST);
        walk.engine.submit(mou_core::Command::SetFlounce {
            curve,
            flounce,
            gesture,
        });
        walk.engine.settle();
        assert_eq!(*walk.engine.document(), before, "{name}");
        assert_eq!(own(&walk), Some(curve), "{name}");
        walk.engine
            .submit(mou_core::Command::SelectCurve { id: curve });
        walk.engine.settle();
        let chip = walk.engine.interaction().flounce.expect("the chip");
        let why = if kind == "cuff" {
            FlounceProblem::Cuff
        } else {
            FlounceProblem::Collar
        };
        assert_eq!(chip.problem, Some(why), "{name}");
    }
}

/// The hem of a wheel skirt lengthened to a level drop: the buttons that move its centre take the
/// flounce with them where the drop does not hold any more.
#[test]
fn a_centre_laid_anew_says_what_the_hem_loses() {
    after(
        "gonna-ruota",
        &[
            Tap("flounce", 0, 0),
            Node(20, -23.0, 26.0, false),
            Buttons(20, 0, FRONT),
        ],
    );
}

/// A centre open above and below and sewn between: how it goes on is said.
#[test]
fn a_centre_sewn_in_the_middle_has_a_way_in_or_a_remedy() {
    let steps = [Node(1, -27.0, -31.0, false), Buttons(12, 0, FRONT)];
    let walk = after("corpetto-piega", &steps);
    let entry = walk.engine.scene().pattern.entry().expect("an answer");
    assert_eq!(entry.verdict, Verdict::Yes, "{entry:?}");
    let steps = [Buttons(20, 1, BACK), Trace(3), Centre("fold", 7, BACK)];
    let walk = after("abito-volant", &steps);
    let entry = walk.engine.scene().pattern.entry().expect("an answer");
    assert!(
        entry.verdict == Verdict::No && entry.remedy.is_some(),
        "{entry:?}"
    );
}

fn statuses(walk: &Walk) -> Vec<PieceStatus> {
    let pieces = walk.engine.pieces_view().pieces.iter();
    pieces.map(|p| p.status).collect()
}

/// The seed of a piece cut in two stayed beside the new line, and at another size it was over it: the
/// garment printed without two of its pieces.
#[test]
fn a_piece_cut_in_two_has_its_area_at_every_size() {
    let mut walk = after("abito-monospalla", &[Trace(0)]);
    let six = vec![PieceStatus::Ok; 6];
    assert_eq!(statuses(&walk), six);
    for size in [38, 44, 54] {
        walk.step(&Size(size)).expect("a size");
        assert_eq!(statuses(&walk), six, "size {size}");
    }
}

/// The sizes chosen for one print, as the interface offers them, print together; two that have other
/// pieces say so, each of the other.
#[test]
fn the_sizes_offered_together_print_together() {
    let garments: [(&str, &[Step]); 6] = [
        ("corpetto", &[Ease(14.0)]),
        ("corpetto", &[Form(0.0)]),
        ("camicetta", &[Node(28, 30.0, -18.0, false), Size(42)]),
        (
            "gonna-piega",
            &[Form(0.0), Bend(5, 23.0, -34.0), Bend(5, 19.0, -19.0)],
        ),
        ("abito-monospalla", &[Trace(0)]),
        (
            "abito-volant",
            &[Node(6, -9.0, -29.0, false), Buttons(15, 1, BACK)],
        ),
    ];
    let mut some = 0;
    for (name, steps) in garments {
        let mut walk = Walk::new(Some(name));
        for step in steps {
            walk.step(step).expect("a step");
        }
        walk.sizes()
            .unwrap_or_else(|f| panic!("{name} {steps:?}: {f:?}"));
        let checks = &walk.engine.sizes_view().checks;
        for check in checks {
            for other in checks.iter().filter(|c| check.apart.contains(&c.size)) {
                assert!(other.apart.contains(&check.size), "{name}: {checks:?}");
                some += 1;
            }
        }
    }
    assert!(some > 0, "no two sizes apart");
}

/// The rule of the walk about narrow hems measures: a blouse let down over the hips is said, and
/// without that the rule speaks.
#[test]
fn a_hem_let_down_over_the_hips_is_measured() {
    let mut walk = Walk::new(Some("camicetta"));
    walk.step(&Drop(4, 200.0)).expect("a hem let down");
    let hems = walk.hems_let_down();
    assert!(!hems.is_empty(), "no hem measured");
    let warnings = walk.engine.scene().pattern.print_warnings();
    let said = warnings
        .iter()
        .any(|w| matches!(w, mou_core::PrintWarning::HemNarrow { .. }));
    for [have, need] in hems {
        println!("{have:.0} mm round {need:.0}, said {said}");
        assert!(said || have > need, "{have} {need}");
    }
}

/// What is sewn on what is said in an order that can be sewn.
#[test]
fn the_steps_printed_can_be_followed() {
    after("pantaloni", &[Trace(17)]);
    after("pantaloni", &[Trace(5)]);
    after("tuta", &[Tap("frontZip", 0, 0)]);
}

/// A skirt let down half a metre, its waist drawn aslant: near the waist, where the slits of the hem hinge,
/// there is little of what the hem gained, and the check knows that the front is needed to get in.
#[test]
fn a_front_sewn_on_a_slanting_waist_says_how_to_get_in() {
    let walk = after(
        "abito-chemisier",
        &[Node(32, 18.0, -28.0, false), Centre("seam", 2, FRONT)],
    );
    let entry = walk.engine.scene().pattern.entry().expect("an entry");
    assert_eq!(entry.verdict, Verdict::No);
    assert!(entry.remedy.is_some());
}

/// Buttons of 20 mm that a dart drawn since leaves no room for, and of 15 that hold: the flounce that came
/// back goes again, and the chip says it.
#[test]
fn smaller_buttons_that_hold_say_what_they_take() {
    after(
        "corpetto-piega",
        &[
            Tap("flounce", 0, 4),
            Size(42),
            Buttons(20, 1, BACK),
            Stroke(false, [480.0, 246.0], [402.0, 50.0]),
            Buttons(15, 1, BACK),
        ],
    );
}

/// The facing of a tap is as deep as the core says, and so is what it takes away.
#[test]
fn a_facing_says_the_pocket_it_covers() {
    after(
        "pantaloni",
        &[
            Bend(0, -35.0, -17.0),
            Tap("pocket", 0, 3),
            Bend(3, -34.0, 20.0),
            Tap("facing", BODY, 0),
        ],
    );
}
