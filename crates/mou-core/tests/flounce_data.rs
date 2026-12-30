//! The flounce as a datum (M8, `docs/plans/M8-volant.md`, T3): the command, its undo to the byte,
//! what is refused and why, the file, and the versions before it. What it is on the table and in the
//! print is in `flounces.rs`.

use mou_core::file::{read_project, write_project};
use mou_core::{Command, CurveId, Document, Edit, EditLabel, Engine, FlounceSpec, GestureId, Mode};
use serde::Deserialize;
use serde::de::IgnoredAny;

const WAIST: CurveId = CurveId(0);
const HEM: CurveId = CurveId(1);
const SIDE: CurveId = CurveId(4);

const fn spec(depth_mm: f64, fullness: f64) -> FlounceSpec {
    FlounceSpec { depth_mm, fullness }
}

fn settle(engine: &mut Engine) {
    assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES);
    engine.write_update_json();
}

/// The circle skirt on the pattern table.
fn skirt() -> Engine {
    let json = include_str!("../../../tests/golden/gonna-ruota/project.json").to_owned();
    let mut engine = Engine::new();
    engine.submit(Command::LoadDocument { json });
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    settle(&mut engine);
    engine
}

fn set(engine: &mut Engine, curve: CurveId, flounce: Option<FlounceSpec>, gesture: u32) {
    let gesture = GestureId(gesture);
    engine.submit(Command::SetFlounce {
        curve,
        flounce,
        gesture,
    });
    engine.process();
}

fn end(engine: &mut Engine, gesture: u32) {
    let gesture = GestureId(gesture);
    engine.submit(Command::EndGesture { gesture });
    settle(engine);
}

fn get(engine: &Engine, curve: CurveId) -> Option<FlounceSpec> {
    engine.document().edges.flounces().get(curve)
}

fn bytes(engine: &Engine) -> String {
    serde_json::to_string(engine.document()).expect("writes")
}

/// The last step is one, and its undo and redo give the same bytes.
fn one_step(engine: &mut Engine, before: &str, steps: usize) {
    let after = bytes(engine);
    assert_ne!(after, before);
    assert_eq!(engine.history().undo_steps(), steps + 1);
    assert_eq!(engine.history().undo_label(), Some(EditLabel::SetFlounce));
    engine.submit(Command::Undo {});
    settle(engine);
    assert_eq!(bytes(engine), before);
    engine.submit(Command::Redo {});
    settle(engine);
    assert_eq!(bytes(engine), after);
}

#[test]
fn the_command_puts_changes_and_takes_away() {
    let mut engine = skirt();
    for (gesture, curve) in (10..).step_by(10).zip([HEM, SIDE, CurveId::CENTRE_BACK]) {
        let mut asked = None;
        for (g, flounce, is) in [
            (0, Some(spec(82.0, 2.0)), Some(spec(80.0, 2.0))),
            (1, Some(spec(120.0, 2.5)), Some(spec(120.0, 2.5))),
            (2, None, None),
        ] {
            let (before, steps) = (bytes(&engine), engine.history().undo_steps());
            assert_eq!(get(&engine, curve), asked);
            set(&mut engine, curve, flounce, gesture + g);
            end(&mut engine, gesture + g);
            assert_eq!(get(&engine, curve), is);
            one_step(&mut engine, &before, steps);
            asked = is;
        }
    }
    // Nothing to take away, there or on a line that has none.
    let steps = engine.history().undo_steps();
    set(&mut engine, HEM, None, 90);
    end(&mut engine, 90);
    assert_eq!(engine.history().undo_steps(), steps);
    set(&mut engine, HEM, Some(spec(80.0, 2.0)), 91);
    end(&mut engine, 91);
    let before = bytes(&engine);
    set(&mut engine, WAIST, None, 92);
    end(&mut engine, 92);
    assert_eq!(bytes(&engine), before);
}

/// Forty moves of a handle are one step; a gesture cancelled leaves the flounce of before.
#[test]
fn a_drag_is_one_undo_step() {
    let mut engine = skirt();
    set(&mut engine, HEM, Some(spec(80.0, 2.0)), 10);
    end(&mut engine, 10);
    let (before, steps) = (bytes(&engine), engine.history().undo_steps());
    for k in 1..=40 {
        set(
            &mut engine,
            HEM,
            Some(spec(80.0 + f64::from(k), 2.0 + f64::from(k) / 80.0)),
            11,
        );
    }
    end(&mut engine, 11);
    assert_eq!(get(&engine, HEM), Some(spec(120.0, 2.5)));
    one_step(&mut engine, &before, steps);

    let before = bytes(&engine);
    set(&mut engine, HEM, Some(spec(60.0, 1.5)), 12);
    assert_ne!(bytes(&engine), before);
    let gesture = GestureId(12);
    engine.submit(Command::CancelGesture { gesture });
    settle(&mut engine);
    assert_eq!(bytes(&engine), before);

    // Taken away and put on another line in one gesture: one step, both ways.
    let steps = engine.history().undo_steps();
    set(&mut engine, HEM, None, 13);
    set(&mut engine, WAIST, Some(spec(70.0, 2.0)), 13);
    set(&mut engine, WAIST, None, 13);
    set(&mut engine, SIDE, Some(spec(70.0, 2.0)), 13);
    end(&mut engine, 13);
    one_step(&mut engine, &before, steps);
}

fn refused(engine: &mut Engine, command: Command, reason: &str) {
    let before = bytes(engine);
    engine.submit(command);
    engine.process();
    let said = engine.write_update_json().unwrap_or_default();
    assert!(
        said.contains(&format!(r#""reason":"{reason}""#)),
        "{reason}: {said}"
    );
    assert_eq!(bytes(engine), before);
}

#[test]
fn what_is_refused_says_why() {
    let mut engine = skirt();
    let command = |curve, flounce| Command::SetFlounce {
        curve,
        flounce: Some(flounce),
        gesture: GestureId(10),
    };
    for bad in [
        spec(49.0, 2.0),
        spec(151.0, 2.0),
        spec(80.0, 1.4),
        spec(80.0, 3.1),
    ] {
        refused(&mut engine, command(HEM, bad), "outOfRange");
    }
    refused(&mut engine, command(HEM, spec(f64::NAN, 2.0)), "notFinite");
    let good = spec(80.0, 2.0);
    refused(&mut engine, command(CurveId(4000), good), "unknownId");
    set(&mut engine, HEM, Some(good), 11);
    end(&mut engine, 11);
    // One for the garment: another line has to wait, the same one does not.
    refused(&mut engine, command(WAIST, good), "oneFlounce");
    let (curve, flounce) = (WAIST, Some(good));
    let edit = Edit::SetFlounce { curve, flounce };
    let gesture = None;
    refused(&mut engine, Command::Edit { edit, gesture }, "malformed");
}

/// A flounce outlives its line, as every setting does (D39), but does not keep the garment from
/// having another; every undo gives the bytes back, and no new line takes the id.
#[test]
fn a_flounce_whose_line_is_gone_gives_way() {
    let mut engine = skirt();
    let mut states = vec![bytes(&engine)];
    set(&mut engine, HEM, Some(spec(80.0, 2.0)), 10);
    end(&mut engine, 10);
    states.push(bytes(&engine));
    engine.submit(Command::SelectCurve { id: HEM });
    let gesture = GestureId(11);
    engine.submit(Command::DeleteSelection { gesture });
    settle(&mut engine);
    assert!(engine.document().lines.curve(HEM).is_none());
    assert_eq!(get(&engine, HEM), Some(spec(80.0, 2.0)));
    assert!(engine.document().edges.max_curve_id() >= Some(HEM));
    states.push(bytes(&engine));
    set(&mut engine, SIDE, Some(spec(100.0, 2.0)), 12);
    end(&mut engine, 12);
    assert_eq!(get(&engine, SIDE), Some(spec(100.0, 2.0)));
    assert_eq!(get(&engine, HEM), None);
    let last = bytes(&engine);
    for state in states.iter().rev() {
        engine.submit(Command::Undo {});
        settle(&mut engine);
        assert_eq!(&bytes(&engine), state);
    }
    for _ in &states {
        engine.submit(Command::Redo {});
    }
    settle(&mut engine);
    assert_eq!(bytes(&engine), last);
    assert!(engine.history().verify(engine.document()));
}

/// With a flounce the file goes round; without, there is no trace of it.
#[test]
fn the_file_goes_round_with_and_without() {
    let mut engine = skirt();
    let body = engine.body_stamp();
    let save = |engine: &Engine| {
        let mut text = String::new();
        write_project(engine.document(), body, &mut text);
        text
    };
    let without = save(&engine);
    assert!(!without.contains("flounce"));
    set(&mut engine, HEM, Some(spec(80.0, 2.0)), 10);
    end(&mut engine, 10);
    let with = save(&engine);
    let read = read_project(&with, body).expect("opens");
    assert_eq!(&read, engine.document());
    let mut again = String::new();
    write_project(&read, body, &mut again);
    assert_eq!(again, with);
    let entry = r#"{"curve":1,"depthMm":80.0,"fullness":2.0}"#;
    assert_eq!(bytes(&engine).matches(entry).count(), 1);

    // Two, or one beyond the limits: not opened, and it says why.
    let json = bytes(&engine);
    for (bad, why) in [
        (
            format!("{entry},{}", entry.replace(":1,", ":4,")),
            "at most one flounce",
        ),
        (entry.replace("80.0", "20.0"), "outside the accepted range"),
    ] {
        let err = read_project(&json.replace(entry, &bad), body).expect_err("refused");
        assert!(err.to_string().contains(why), "{err}");
    }

    set(&mut engine, HEM, None, 11);
    end(&mut engine, 11);
    assert_eq!(save(&engine), without);
}

/// `edges` and the document as the version before the flounces reads them, copied and never
/// changed: a file of today opens, one with a flounce is refused whole. At the top of the document
/// the same field would be passed over, and the garment opened and saved without it.
#[test]
fn a_version_before_the_flounces_refuses_them() {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    #[expect(dead_code, reason = "read, to be refused if they were not there")]
    struct EdgesBefore {
        allowances: Option<IgnoredAny>,
        drops: Option<IgnoredAny>,
        centres: Option<IgnoredAny>,
        spreads: Option<IgnoredAny>,
        gathered: Option<IgnoredAny>,
        fans: Option<IgnoredAny>,
        closures: Option<IgnoredAny>,
        bands: Option<IgnoredAny>,
    }
    #[derive(Deserialize)]
    #[expect(dead_code, reason = "read, to be refused if they were not there")]
    struct Before {
        avatar: IgnoredAny,
        edges: Option<EdgesBefore>,
    }
    let mut engine = skirt();
    let today = bytes(&engine);
    assert!(serde_json::from_str::<Before>(&today).is_ok());
    let on_top = today.replacen('{', r#"{"flounces":[],"#, 1);
    assert!(serde_json::from_str::<Before>(&on_top).is_ok());
    assert!(serde_json::from_str::<Document>(&on_top).is_ok());
    set(&mut engine, HEM, Some(spec(80.0, 2.0)), 10);
    let err = serde_json::from_str::<Before>(&bytes(&engine))
        .err()
        .expect("refused");
    assert!(
        err.to_string().contains("unknown field `flounces`"),
        "{err}"
    );
}
