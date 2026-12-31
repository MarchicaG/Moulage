//! What the walks by chance (`walk.rs`) found, each as the shortest sequence of taps that lost
//! something without a word. The rules are those of the walk (`common/walk.rs`).

#[path = "common/walk.rs"]
#[allow(dead_code)]
mod walk;

use mou_core::scene::entry::Verdict;
use mou_core::{
    ClosureProblem, Command, CurveId, FlounceProblem, FlounceSpec, GestureId, LapProblem,
    PieceStatus, PocketProblem,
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

/// Buttons that cannot be cut do not come back because the other centre is folded: the flounce that is there
/// in their place stays, and nothing is said to go.
#[test]
fn buttons_that_cannot_be_cut_do_not_come_back() {
    let steps = [
        Flounce(0),
        Node(64, -37.0, 39.0, false),
        Centre("fold", 1, BACK),
    ];
    let walk = after("abito-chemisier", &steps);
    let own = sewn(walk.view(), false);
    assert!(own.contains(&("flounce", 0)), "{own:?}");
    assert!(!own.contains(&("buttons", FRONT)), "{own:?}");
}

/// The facing of a neckline drawn anew leaves no room for that of the front: the chip says before the tap
/// that the buttons go.
#[test]
fn a_facing_says_the_buttons_it_leaves_no_room_for() {
    let steps = [
        Buttons(15, 0, FRONT),
        Bend(0, -25.0, 10.0),
        Tap("facing", 0, 0),
    ];
    let walk = after("corpetto-manica-lunga", &steps);
    let mut laps = walk.view().laps.iter();
    assert!(laps.any(|lap| lap.problem == Some(LapProblem::Shape)));
}

/// Without its zip a garment opens in another seam, that of the flounce: the switch says it while it is on.
#[test]
fn a_zip_taken_off_says_the_flounce_that_goes_with_it() {
    after("pantaloni-patta", &[Flounce(BACK), Tap("zip", 0, FRONT)]);
    after(
        "pantaloni",
        &[
            Tap("flounce", 0, FRONT),
            Tap("zip", 1, 2),
            DeleteLine(1),
            Trace(5),
            Tap("zip", 3, 2),
        ],
    );
}

/// The facing of a front that curves is judged on the fold it is laid to: it stays, and is not said to go.
#[test]
fn a_front_laid_on_the_fold_keeps_its_facing() {
    let steps = [
        Tap("facing", 0, 0),
        Stroke(false, [392.0, 686.0], [404.0, 823.0]),
        Size(50),
        Centre("fold", 0, FRONT),
    ];
    let walk = after("pantaloni-patta", &steps);
    assert!(sewn(walk.view(), false).contains(&("facing", 0)));
    after(
        "gonna-volant",
        &[
            Form(0.0),
            Measure(7, 262.0, false),
            Tap("facing", 0, 0),
            Centre("fold", 1, BACK),
        ],
    );
}

/// A piece that cannot be on the fold is refused, and says why and what to do: what was sewn to it waits.
/// Whether it lies there is known only once it is laid, so the chip cannot say it before; any other chip,
/// and a piece refused for anything else, says what goes.
#[test]
fn a_piece_that_cannot_be_folded_says_it() {
    let garments: [(&str, &[Step]); 2] = [
        (
            "gonna-guidata",
            &[
                Tap("facing", 0, 0),
                DeleteLine(1),
                Trace(18),
                Centre("fold", 0, BACK),
            ],
        ),
        (
            "pantaloni",
            &[
                Stroke(false, [395.0, 391.0], [450.0, 325.0]),
                Tap("band", 1, 6),
                Centre("fold", 1, BACK),
            ],
        ),
    ];
    for (name, steps) in garments {
        let walk = after(name, steps);
        let mut pieces = walk.view().pieces.iter();
        let on_fold = |p: &mou_core::PatternPieceView| {
            matches!(p.refused, Some(mou_core::PatternRefusal::NotOnFold { .. }))
        };
        assert!(pieces.any(on_fold), "{name}");
    }
}

/// A line that goes on beyond the one it comes back to cuts a notch out of it, not a piece.
#[test]
fn a_line_drawn_across_a_hem_twice_cuts_a_notch() {
    after(
        "abito-monospalla",
        &[
            Measure(0, 1588.0, false),
            Measure(7, 283.0, false),
            Node(0, -36.0, 28.0, false),
            Trace(10),
        ],
    );
}

/// A flounce that never held, on a line drawn over the centre: folded, the line has none.
#[test]
fn a_line_drawn_on_the_centre_is_a_centre() {
    after(
        "pantaloni",
        &[
            Stroke(false, [412.0, 462.0], [550.0, 617.0]),
            Flounce(6),
            DeletePiece(1),
            Centre("fold", 0, FRONT),
        ],
    );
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

/// An elastic sews the centres that reach its border: open ones are said to go, buttons only where they
/// held.
#[test]
fn an_elastic_says_the_centres_it_sews() {
    after(
        "gonna-ruota",
        &[Buttons(15, 0, FRONT), Tap("elastic", 0, 0)],
    );
    after(
        "gonna-ruota",
        &[Centre("open", 0, FRONT), Tap("elastic", 0, 0)],
    );
    after(
        "pantaloni-patta",
        &[Centre("open", 1, BACK), Tap("elastic", BODY, 0)],
    );
    let walk = after(
        "gonna-piega",
        &[
            DeleteLine(4),
            DeletePiece(0),
            Buttons(20, 1, BACK),
            Tap("elastic", 1, 0),
        ],
    );
    assert!(sewn(walk.view(), false).contains(&("elastic", 0)));
}

/// Without its elastic a skirt opens in a seam again, that of the flounce: it is said before the tap.
#[test]
fn an_elastic_taken_off_says_the_flounce_that_goes_with_it() {
    after(
        "gonna-volant",
        &[
            Tap("elastic", 0, 0),
            Buttons(12, 0, FRONT),
            Tap("flounce", 1, BACK),
            Centre("seam", 0, FRONT),
            Tap("elastic", BODY, 0),
        ],
    );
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

/// A waistband, a facing or a cuff takes the place of an elastic, and one that cannot be is taken back
/// with a reason.
#[test]
fn what_takes_the_place_of_an_elastic_goes_on() {
    after("gonna-elastico", &[Tap("band", BODY, 0)]);
    after(
        "gonna-elastico",
        &[Centre("fold", 1, BACK), Tap("band", 0, 0)],
    );
    after("pantaloni-elastico", &[Tap("facing", 0, 0)]);
    after(
        "gonna-guidata",
        &[Size(40), Bend(0, 24.0, 12.0), Tap("elastic", BODY, 2)],
    );
}

/// An elastic whose border has a zip stays in sight, refused, also while the garment cannot be checked.
#[test]
fn an_elastic_refused_for_a_zip_stays_in_sight() {
    let walk = after(
        "gonna-volant",
        &[
            Tap("elastic", 0, 0),
            Tap("zip", 0, 2),
            Node(11, 30.0, 9.0, false),
        ],
    );
    assert!(sewn(walk.view(), true).contains(&("elastic", 0)));
}

/// One that does not hold is turned off from any line of its border.
#[test]
fn an_elastic_that_does_not_hold_is_turned_off() {
    for steps in [
        &[Bend(0, 11.0, -33.0), Tap("elastic", 0, 2)][..],
        &[
            Bend(0, 35.0, -36.0),
            Centre("open", 0, FRONT),
            Tap("elastic", 0, 2),
        ],
    ] {
        let walk = after("gonna-elastico", steps);
        assert_eq!(walk.view().elastics, []);
    }
}

/// The flounce of a neckline whose buttons cannot be cut stays when the other centre is folded: the
/// buttons do not come back.
#[test]
fn buttons_that_cannot_be_cut_do_not_come_back_with_the_other_centre() {
    let walk = after(
        "abito-chemisier",
        &[
            Flounce(0),
            Node(64, -37.0, 39.0, false),
            Centre("fold", 1, BACK),
        ],
    );
    assert!(sewn(walk.view(), false).contains(&("flounce", 0)));
}

/// What closes a garment or takes its buttons, and is said after: an elastic on a hem that is refused,
/// a facing where the buttons have no room, buttons down one more centre, a line down to the centre.
#[test]
fn taps_whose_garment_is_only_known_after_go_on() {
    after(
        "gonna-ruota",
        &[Size(50), Node(16, -32.0, 14.0, false), Tap("elastic", 0, 0)],
    );
    after(
        "corpetto-manica-lunga",
        &[
            Buttons(15, 0, FRONT),
            Bend(0, -25.0, 10.0),
            Tap("facing", 0, 0),
        ],
    );
    after(
        "abito-lungo",
        &[
            Trace(2),
            Buttons(12, 8, BACK),
            Bend(8, 27.0, 27.0),
            Trace(3),
            Buttons(12, 9, FRONT),
        ],
    );
    after(
        "gonna-elastico",
        &[
            DeletePiece(0),
            DeleteLine(0),
            Size(54),
            Trace(4),
            Stroke(true, [451.0, 495.0], [372.0, 367.0]),
        ],
    );
}

/// A waistband in the place of an elastic: the garment opens in a seam again, that of the flounce.
#[test]
fn a_waistband_for_an_elastic_says_the_flounce_that_goes() {
    after(
        "gonna-guidata",
        &[Flounce(BACK), Tap("elastic", 0, 0), Tap("band", BODY, 0)],
    );
}

/// An elastic sews a centre where it is open, and leaves the part of it on the fold as it is.
#[test]
fn an_elastic_over_a_centre_half_on_the_fold_says_all_that_goes() {
    after(
        "pantaloni-patta",
        &[
            Buttons(15, 1, BACK),
            Trace(5),
            Centre("fold", 1, BACK),
            Tap("elastic", BODY, 0),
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

/// Two lines that cross in the middle of a front: where neither can wait for the other, one is whole before
/// the other all the same. And two garments whose order was right: a line drawn on the centre is the centre,
/// and a dart sewn first lets the waist reach the centre back.
#[test]
fn a_line_that_crosses_another_is_whole_before_it_or_after() {
    after("abito-lungo", &[Trace(3), Bend(3, -26.0, 36.0)]);
    after("pantaloni-patta", &[Size(38), Node(3, -4.0, 26.0, false)]);
    after(
        "abito-volant",
        &[Stroke(false, [448.0, 381.0], [408.0, 242.0])],
    );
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

/// A sleeve the user had opened by as much as the elastic asks, with a dart that lets it open no more:
/// there is no room, now as when the file is opened again.
#[test]
fn an_elastic_where_the_user_opened_the_border_already_is_looked_at() {
    let walk = after(
        "corpetto-manica-lunga",
        &[
            Stroke(true, [569.0, 330.0], [676.0, 458.0]),
            Tap("elastic", 2, 11),
            Reopen,
            Measure(7, 278.0, false),
        ],
    );
    assert_eq!(walk.view().elastics, []);
}

/// A facing that does not hold on a waist cut again takes the elastic off all the same.
#[test]
fn a_facing_that_does_not_hold_says_the_elastic_that_goes() {
    after(
        "pantaloni-elastico",
        &[Stroke(false, [397.0, 430.0], [278.0, 612.0])],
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

/// The buttoned front caught in a seam is finished before that seam: the sleeve that closes on it, the line
/// it stops at and the curve between the legs wait with it.
#[test]
fn what_ends_on_a_seam_that_waits_for_the_buttons_waits_too() {
    after(
        "corpetto-manica-lunga",
        &[Node(1, -29.0, 27.0, false), Buttons(15, 0, FRONT)],
    );
    after(
        "gonna-volant",
        &[Node(15, 16.0, 1.0, false), Buttons(20, 0, FRONT), Trace(17)],
    );
}

/// A cuff put and taken off, and put back by undo: what goes with it is what the chip said.
#[test]
fn a_cuff_taken_off_says_what_goes_with_it() {
    let walk = after("camicetta", &[Tap("cuff", 2, 11), Tap("cuff", 2, 11), Undo]);
    assert!(sewn(walk.view(), false).contains(&("cuff", 11)));
}

/// A facing that the fold leaves no shape for, and one under a waistband that does not hold: gone, and said.
#[test]
fn a_facing_that_goes_with_a_fold_or_a_band_is_said() {
    after(
        "gonna-piega",
        &[Tap("facing", 0, 0), DeletePiece(0), Centre("fold", 1, BACK)],
    );
    after(
        "pantaloni",
        &[
            Trace(18),
            DeletePiece(2),
            Tap("facing", BODY, 4),
            Tap("band", 0, 4),
        ],
    );
}

/// A hem let down that holds no more once the centre is laid straight, or open, takes a pocket and a facing
/// with it; and what stays on a piece laid with another centre straight is not said to go. The pieces are laid
/// as the tap would have them.
#[test]
fn what_is_known_once_the_piece_is_laid_is_said_before() {
    let garments: [(&str, &[Step]); 5] = [
        (
            "gonna-ruota",
            &[
                Tap("facing", 0, 0),
                Tap("facing", 0, 0),
                Undo,
                Bend(1, -22.0, -13.0),
                DeleteLine(4),
                Centre("open", 0, BACK),
            ],
        ),
        (
            "gonna-volant",
            &[
                Node(14, -40.0, 17.0, false),
                Size(52),
                Tap("pocket", BODY, 2),
                Buttons(12, 1, BACK),
            ],
        ),
        (
            "abito-chemisier",
            &[
                DeletePiece(2),
                DeleteLine(14),
                Buttons(15, 3, FRONT),
                Centre("fold", 3, BACK),
            ],
        ),
        (
            "abito-volant",
            &[
                Buttons(20, 2, FRONT),
                DeleteLine(14),
                Centre("fold", 2, BACK),
            ],
        ),
        (
            "gonna-elastico",
            &[
                Bend(0, 33.0, 28.0),
                Centre("open", 0, FRONT),
                Tap("band", BODY, 2),
                Stroke(false, [465.0, 328.0], [532.0, 422.0]),
                Centre("fold", 0, FRONT),
            ],
        ),
    ];
    for (name, steps) in garments {
        after(name, steps);
    }
}

/// The centre goes on past a line that joins the two pieces it closes to a third: it is sewn after the line.
#[test]
fn a_centre_across_a_line_is_sewn_after_it() {
    after(
        "corpetto-piega",
        &[Centre("seam", 0, FRONT), Bend(1, -37.0, 25.0)],
    );
}

/// The end of a sleeve whose wrist strays onto the hand, cut off at the elbow: both halves of the sleeve are
/// pieces, also the one that is a larger part hand than the whole was.
#[test]
fn a_sleeve_cut_at_the_elbow_keeps_the_end_that_strays_on_the_hand() {
    let steps = [Node(65, 21.0, 31.0, false), Trace(14)];
    let walk = after("corpetto-manica-lunga", &steps);
    assert_eq!(statuses(&walk), vec![PieceStatus::Ok; 6]);
}

/// A zip in the place of an elastic is as long as the garment needs it without the elastic.
#[test]
fn a_zip_for_an_elastic_lets_the_wearer_in() {
    let steps = [
        Bend(0, -21.0, 40.0),
        Drag("spread", 0, 0, -5.0, 175.0, false),
        Tap("elastic", 0, 0),
        Tap("zip", 1, 3),
        Tap("zip", 0, FRONT),
    ];
    let mut walk = after("pantaloni-patta", &steps);
    let entry = walk.engine.scene().pattern.entry().expect("an answer");
    assert!(entry.verdict.lets_in(), "{entry:?}");
    // In one step.
    walk.step(&Undo).expect("undone");
    let own = sewn(walk.view(), false);
    assert!(own.contains(&("elastic", 0)) && !own.contains(&("zip", FRONT)));
}

/// A small piece whose seed a line goes over at another size keeps its area: no hole in the garment.
#[test]
fn a_piece_whose_seed_a_line_goes_over_is_still_there() {
    let steps = [
        Measure(1, 959.0, false),
        Node(8, -23.0, -13.0, false),
        Node(4, -28.0, 40.0, false),
        Size(40),
    ];
    let walk = after("camicetta", &steps);
    assert_eq!(statuses(&walk), vec![PieceStatus::Ok; 6]);
    // In one step with the size.
    let mut walk = after("camicetta", &steps[..3]);
    let before = walk.engine.document().clone();
    walk.step(&steps[3]).expect("a size");
    walk.step(&Undo).expect("undone");
    assert_eq!(*walk.engine.document(), before);
}

/// The front sewn up where the shoulders may pass or not: which zip surely lets them is said.
#[test]
fn a_garment_that_may_be_too_tight_says_the_zip_that_is_enough() {
    let garments: [(&str, &[Step]); 2] = [
        (
            "abito",
            &[
                Ease(19.0),
                Tap("collar", 0, 0),
                Node(7, 0.0, -33.0, false),
                Centre("fold", 2, FRONT),
            ],
        ),
        ("camicia", &[Trace(2), Centre("seam", 4, FRONT)]),
    ];
    for (name, steps) in garments {
        let mut walk = after(name, steps);
        let entry = walk.engine.scene().pattern.entry().expect("an answer");
        assert_eq!(entry.verdict, Verdict::Unknown, "{name}");
        let zip = entry.remedy.expect("a zip").parts[0].expect("a line").curve;
        let gesture = mou_core::GestureId(9000);
        walk.engine.submit(mou_core::Command::SetZip {
            curve: zip,
            on: true,
            gesture,
        });
        walk.engine.settle();
        let entry = walk.engine.scene().pattern.entry().expect("an answer");
        assert!(entry.verdict.lets_in(), "{name}: {entry:?}");
    }
}

/// Two pointers down, each with its drag, and both lifted: all undone, it is the document opened.
#[test]
fn two_drags_at_once_are_both_undone() {
    after(
        "corpetto-manica-lunga",
        &[
            Node(72, 38.0, 31.0, true),
            Drag("spread", 2, 2, -38.0, 24.0, true),
        ],
    );
    after(
        "abito-monospalla",
        &[
            Trace(3),
            Node(41, -6.0, 19.0, true),
            Drag("margin", 7, 12, 28.0, 25.0, true),
        ],
    );
}

/// What is left of a shirt without its front goes round nobody: its hem is not measured.
#[test]
fn a_hem_without_its_front_is_no_hem_round_the_body() {
    let walk = Walk::new(Some("camicia"));
    assert!(!walk.hems_let_down().is_empty(), "a whole hem");
    let steps = [Node(38, -33.0, 33.0, false), DeletePiece(0)];
    assert_eq!(
        after("camicia", &steps).hems_let_down(),
        Vec::<[f64; 2]>::new()
    );
}

/// A skirt and a top let down 40 mm: a whole hem is measured, whatever ends beside it.
#[test]
fn a_whole_hem_let_down_is_measured() {
    for (name, curve) in [("gonna", 1), ("corpetto", 4)] {
        let walk = after(name, &[Drop(curve, 40.0)]);
        assert_eq!(walk.hems_let_down().len(), 1, "{name}");
    }
}

/// The cloth of a piece taken away stays away when the line beside it goes: a piece whose seed is near to it
/// does not take it.
#[test]
fn a_piece_taken_away_does_not_come_back_as_another() {
    for line in [9, 4] {
        after(
            "corpetto",
            &[
                Trace(2),
                Bend(11, 0.0, 40.0),
                DeletePiece(1),
                DeleteLine(line),
            ],
        );
    }
}

/// Another size where a line goes over the seed of a small piece has a piece less until it is worn: it is not
/// offered for one print with the others.
#[test]
fn a_size_that_misses_a_piece_does_not_print_with_the_others() {
    let mut walk = after(
        "camicetta",
        &[
            Measure(1, 959.0, false),
            Node(8, -23.0, -13.0, false),
            Node(4, -28.0, 40.0, false),
            Size(44),
        ],
    );
    walk.engine.submit(mou_core::Command::CheckSizes {});
    walk.engine.settle();
    let checks = &walk.engine.sizes_view().checks;
    let small = checks.iter().find(|c| c.size == 40).expect("checked");
    println!("{checks:?} {:?}", statuses(&walk));
    assert!(small.apart.contains(&44), "{small:?}");
}

/// Buttons that let nobody in without the elastic, which only the garment made with them tells, are taken back:
/// the elastic stays, and the chip says why they are not there.
#[test]
fn buttons_taken_back_leave_the_elastic_and_say_why() {
    let steps = [Node(7, -25.0, -31.0, false), Buttons(20, 0, FRONT)];
    let walk = after("pantaloni-elastico", &steps);
    assert!(sewn(walk.view(), false).contains(&("elastic", 0)));
    assert!(walk.engine.interaction().buttons_shut.is_some());
}

/// A small piece beside one taken away has its own area at another size, less of it.
#[test]
fn a_small_piece_beside_one_taken_away_keeps_its_area() {
    let steps = [
        Measure(1, 959.0, false),
        Node(8, -23.0, -13.0, false),
        Node(4, -28.0, 40.0, false),
        DeletePiece(0),
        Size(40),
    ];
    let walk = after("camicetta", &steps);
    assert_eq!(statuses(&walk), vec![PieceStatus::Ok; 5]);
}

/// Two lines that part the front from a small piece no longer do at a smaller size: one piece, no hole.
#[test]
#[ignore = "open: a piece that fills the hole stays, a sliver, at the first size"]
fn a_piece_that_joins_another_at_a_smaller_size_leaves_no_hole() {
    let steps = [Size(46), Node(4, -20.0, 31.0, false), Trace(3), Size(38)];
    let walk = after("abito-lungo", &steps);
    assert!(statuses(&walk).iter().all(|s| *s == PieceStatus::Ok));
}

/// A line drawn near another is on the other side of it at a smaller size: what it cuts there is a piece.
#[test]
#[ignore = "open: a piece that fills the hole stays, a sliver, at the first size"]
fn a_line_that_changes_side_at_another_size_leaves_no_hole() {
    let steps = [Stroke(true, [416.0, 228.0], [359.0, 400.0]), Size(38)];
    let walk = after("corpetto-manica-lunga", &steps);
    assert!(statuses(&walk).iter().all(|s| *s == PieceStatus::Ok));
}

/// The seam that takes the ends of the buttons waits, and with it the line that would else be sewn in the
/// middle of its own.
#[test]
fn a_seam_that_waits_for_the_buttons_leaves_no_line_half_sewn() {
    let steps = [Trace(17), Node(3, 2.0, -13.0, false), Buttons(20, 2, FRONT)];
    after("pantaloni-patta", &steps).whole().expect("in order");
}

/// Lines that wait for each other in a ring: none begins in the middle of one that crosses it.
#[test]
fn a_ring_of_lines_leaves_none_half_sewn() {
    let steps = [
        Node(59, 31.0, -26.0, false),
        Node(20, -21.0, 11.0, false),
        Size(46),
    ];
    after("camicetta", &steps).whole().expect("in order");
}

/// A zip rounded down to whole centimetres ends too near to the end of a short seam: it is not offered.
#[test]
fn a_zip_is_offered_as_long_as_it_holds() {
    let steps = [
        Centre("open", 0, FRONT),
        Centre("fold", 1, BACK),
        Tap("zip", 1, FRONT),
    ];
    after("pantaloni", &steps);
}

/// Of jersey too, where the way in is not known, the zip that is surely enough is said.
#[test]
fn a_jersey_skirt_without_its_opening_says_the_zip_it_needs() {
    let steps = [
        Fabric(3),
        Node(6, -4.0, -40.0, false),
        Centre("open", 0, FRONT),
        Size(48),
        Centre("fold", 1, BACK),
        Centre("fold", 0, FRONT),
    ];
    let walk = after("gonna-ruota", &steps);
    let entry = walk.view().entry.as_ref().expect("a check");
    assert!(entry.remedy.is_some());
}

/// The side goes on along the waist: the elastic gathers it, and the pocket goes. The tap says so.
#[test]
fn an_elastic_says_the_pocket_it_takes() {
    let steps = [
        Bend(0, 22.0, 39.0),
        Tap("pocket", 1, 2),
        Tap("elastic", 0, 2),
    ];
    after("gonna-guidata", &steps);
}

/// The buttons a collar adds lay the front anew, where the row that was there no longer holds: said.
#[test]
fn a_collar_says_the_buttons_it_takes() {
    let steps = [
        Centre("seam", 0, FRONT),
        Node(35, -32.0, 37.0, false),
        Tap("collar", 0, 0),
    ];
    after("abito-chemisier", &steps);
}

/// A piece whose line is open has the whole body, and leaves no hole when another size closes the line.
#[test]
fn a_line_closed_again_by_the_ease_leaves_no_hole() {
    let steps = [DeletePiece(1), Node(27, 24.0, 3.0, false), Ease(18.0)];
    let walk = after("gonna", &steps);
    assert_eq!(statuses(&walk), vec![PieceStatus::Ok]);
}

/// A small piece has no cloth at a smaller size: it stays in the document, with its margins, and has it again
/// at the size it was made at.
#[test]
fn a_piece_without_cloth_at_a_size_keeps_its_margins() {
    let mut walk = after(
        "abito-lungo",
        &[Size(46), Node(4, -20.0, 31.0, false), Trace(3)],
    );
    let views = walk.view().pieces.iter();
    let edges = views.flat_map(|p| p.edges.iter().map(|e| (p.id.0, e.curve.0)));
    let edges: std::collections::BTreeSet<_> = edges.collect();
    for (piece, curve) in edges {
        walk.step(&Margin(piece, curve, 23.0)).expect("a margin");
    }
    let had = |walk: &Walk| {
        let doc = walk.engine.document();
        let ids: Vec<_> = doc.pieces.ids().to_vec();
        (ids, doc.edges.allowances().collect::<Vec<_>>())
    };
    let was = had(&walk);
    assert!(was.1.iter().any(|(edge, _)| edge.piece.0 == 9));
    for size in [38, 46] {
        // Not as a step: the front has the cloth of the small piece there.
        let gesture = GestureId(9000 + size);
        walk.engine.submit(Command::ApplySize { size, gesture });
        walk.engine.settle();
        assert_eq!(had(&walk), was, "size {size}");
    }
    assert!(statuses(&walk).iter().all(|s| *s == PieceStatus::Ok));
}

/// Two seeds in one area: at another size neither goes into a gap between two lines, to stay there after it.
#[test]
fn a_seed_does_not_go_into_a_gap_at_another_size() {
    after(
        "abito-lungo",
        &[Trace(2), Bend(3, -32.0, -22.0), DeleteLine(3), Size(48)],
    );
    after(
        "camicetta",
        &[Node(34, 15.0, -11.0, false), Mirror, Size(52)],
    );
    let steps = [
        Stroke(false, [495.0, 318.0], [554.0, 484.0]),
        Mirror,
        Size(52),
    ];
    after("abito-lungo", &steps);
}
