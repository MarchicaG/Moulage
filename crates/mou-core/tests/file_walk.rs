//! Files opened over work that is open: damaged in every way of `common/broken_files.rs`, one way over
//! the other, and every file the tests keep. A file is opened whole or refused with a reason the
//! interface has a sentence for, never a panic; refused, nothing of the work changes, not even a
//! gesture; opened, one undo gives the work back, and all of it goes back to where it started.
//!
//! Short here. The long one: `MOU_FILES=2000 cargo test --release -p mou-core --test file_walk --
//! --nocapture`, from the seed `MOU_FILES_SEED`.

#[path = "common/broken_files.rs"]
mod broken_files;
#[path = "common/walk.rs"]
#[allow(dead_code)]
mod walk;

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::time::Instant;

use broken_files::{WAYS, mutate};
use mou_core::{Command, Document, DocumentRefusal, Event, Mode, Paper, RejectReason, UiUpdate};
use serde_json::Value;
use walk::{BACK, FRONT, Step, Walk};

/// Splitmix64: the same on every machine.
struct Dice(u64);

impl Dice {
    fn roll(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn one<'a, T>(&mut self, of: &'a [T]) -> &'a T {
        &of[usize::try_from(self.roll() % of.len() as u64).expect("small")]
    }
}

/// Every file with a garment that the tests and the app keep, of today and of before.
fn kept() -> Vec<(String, String)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut dirs: Vec<PathBuf> = [
        "tests/files",
        "crates/mou-core/tests/data/file",
        "apps/web/src/core",
    ]
    .map(|dir| root.join(dir))
    .into();
    let golden = std::fs::read_dir(root.join("tests/golden")).expect("the golden garments");
    dirs.extend(golden.map(|dir| dir.expect("a directory").path()));
    let mut out = Vec::new();
    for dir in dirs.iter().filter(|dir| dir.is_dir()) {
        for file in std::fs::read_dir(dir).expect("a directory") {
            let path = file.expect("a file").path();
            if path.extension().is_none_or(|e| e != "json") {
                continue;
            }
            let text = std::fs::read_to_string(&path).expect("a text");
            // Beside a garment there are its measures.
            if text.contains("\"avatar\"") {
                let name = path.strip_prefix(&root).expect("inside").display();
                out.push((name.to_string(), text));
            }
        }
    }
    out.sort();
    assert!(out.len() > 20, "{} files", out.len());
    out
}

fn events(walk: &mut Walk) -> Result<Vec<Event>, String> {
    let Some(json) = walk.engine.write_update_json() else {
        return Ok(Vec::new());
    };
    let update = serde_json::from_str::<UiUpdate>(json);
    let update = update.map_err(|e| format!("an update that does not read back: {e}"))?;
    Ok(update.events)
}

fn json(doc: &Document) -> String {
    serde_json::to_string(doc).expect("a document")
}

/// Opens `file` over the work of `walk` and looks at what is left, which is the work as before. Why it
/// was refused, if it was.
fn open(walk: &mut Walk, file: &str, example: bool) -> Result<Option<DocumentRefusal>, String> {
    events(walk)?;
    let was = json(walk.engine.document());
    let steps = walk.engine.history().undo_steps();
    let gesture = walk.engine.history().open_gesture();
    let file = file.to_owned();
    walk.engine.submit(if example {
        Command::OpenExample { json: file }
    } else {
        Command::LoadDocument { json: file }
    });
    if walk.engine.settle() >= mou_core::SETTLE_MAX_UPDATES {
        return Err("it never settles".to_owned());
    }
    let said = events(walk)?;
    let refused = said.iter().find_map(|e| match e {
        Event::CommandRejected {
            reason, document, ..
        } => Some((*reason, *document)),
        _ => None,
    });
    if let Some((reason, why)) = refused {
        // The interface has a sentence for each of these, in both languages.
        let Some(why) = why.filter(|_| reason == RejectReason::InvalidDocument) else {
            return Err(format!("refused without a reason: {reason:?}"));
        };
        let history = walk.engine.history();
        if json(walk.engine.document()) != was
            || history.undo_steps() != steps
            || history.open_gesture() != gesture
        {
            return Err("refused, and the work is not as it was".to_owned());
        }
        return Ok(Some(why));
    }
    if json(walk.engine.document()) == was {
        // The same garment: nothing to undo.
        return Ok(None);
    }
    if walk.engine.history().open_gesture().is_some() {
        return Err("a gesture goes on in the file opened".to_owned());
    }
    // Looked at from every side, and printed if it can be.
    for mode in [Mode::Pattern, Mode::Pieces, Mode::Lines] {
        walk.engine.submit(Command::SetMode { mode });
        walk.engine.settle();
    }
    walk.engine.submit(Command::ExportPdf {
        paper: Paper::A4,
        title: None,
        sizes: Box::default(),
    });
    walk.engine.settle();
    events(walk)?;
    if walk
        .engine
        .pattern_geometry()
        .iter()
        .any(|x| !x.is_finite())
    {
        return Err("a point that is not finite".to_owned());
    }
    walk.engine.submit(Command::Undo {});
    walk.engine.settle();
    if json(walk.engine.document()) != was {
        return Err("undone, and the work is not as it was".to_owned());
    }
    Ok(None)
}

/// Work of a few steps; the last may leave its gesture open.
fn work(walk: &mut Walk, dice: &mut Dice) {
    let steps = [
        Step::Ease(12.0),
        Step::Size(50),
        Step::Buttons(15, 0, FRONT),
        Step::Centre("open", 1, BACK),
        Step::Drop(0, 80.0),
        Step::Margin(0, 1, 22.0),
        Step::Measure(1, 760.0, true),
        Step::Drag("hem", 0, 0, 60.0, 0.0, true),
    ];
    for _ in 0..3 {
        // What breaks a rule of the garment is for `walk.rs`.
        let _ = walk.step(dice.one(&steps));
    }
}

/// A walk: open work, and one damaged file after the other on it.
fn wander(files: &[(String, String)], seed: u64) -> Result<[usize; 2], String> {
    let mut dice = Dice(seed);
    let from = ["abito", "camicetta", "camicia", "gonna", "tuta"];
    let mut walk = Walk::new(Some(dice.one(&from)));
    let start = json(walk.engine.document());
    work(&mut walk, &mut dice);
    let mut done = [0; 2];
    for k in 0..6 {
        let (name, text) = dice.one(files);
        let mut file = text.clone();
        let mut ways = Vec::new();
        for _ in 0..=dice.roll() % 5 / 4 {
            let [a, b, c] = [(); 3].map(|()| dice.roll());
            let way = u8::try_from(dice.roll() % u64::from(WAYS)).expect("small");
            file = mutate(&file, way, a, b, c);
            ways.push((way, a, b, c));
            if serde_json::from_str::<Value>(&file).is_err() {
                break;
            }
        }
        let example = dice.roll().is_multiple_of(4);
        let opened = catch_unwind(AssertUnwindSafe(|| open(&mut walk, &file, example)));
        let what =
            || format!("seed {seed}, file {k}, {name} broken by {ways:?}, example {example}");
        match opened {
            Ok(Ok(refused)) => done[usize::from(refused.is_none())] += 1,
            Ok(Err(why)) => return Err(format!("{why}\n    {}", what())),
            Err(_) => return Err(format!("a panic\n    {}", what())),
        }
    }
    while walk.engine.history().can_undo() {
        walk.engine.submit(Command::Undo {});
        walk.engine.settle();
    }
    // The first step of the history opened the garment.
    walk.engine.submit(Command::Redo {});
    walk.engine.settle();
    if json(walk.engine.document()) != start {
        return Err(format!("seed {seed}: not back to where it started"));
    }
    Ok(done)
}

fn number(name: &str) -> Option<u64> {
    std::env::var(name).ok()?.parse().ok()
}

#[test]
fn a_damaged_file_never_costs_the_open_work() {
    let files = kept();
    let long = number("MOU_FILES");
    let first = number("MOU_FILES_SEED").unwrap_or(1);
    if long.is_some() {
        std::panic::set_hook(Box::new(|_| {}));
    }
    let (mut refused, mut opened, mut wrong) = (0, 0, Vec::new());
    for seed in first..first + long.unwrap_or(40) {
        match wander(&files, seed) {
            Ok([no, yes]) => (refused, opened) = (refused + no, opened + yes),
            Err(why) => wrong.push(why),
        }
    }
    println!("{refused} refused, {opened} opened");
    assert!(
        wrong.is_empty(),
        "{} faults\n{}",
        wrong.len(),
        wrong.join("\n")
    );
    assert!(refused > 20 && opened > 20, "{refused} {opened}");
}

/// Every file kept opens over the work, is looked at and undone.
#[test]
fn every_kept_file_opens_over_the_work() {
    let mut walk = Walk::new(Some("camicetta"));
    work(&mut walk, &mut Dice(5));
    for (name, text) in kept() {
        for example in [false, true] {
            let opened = open(&mut walk, &text, example);
            assert_eq!(opened, Ok(None), "{name}, example {example}");
        }
    }
}

/// The lines of a dress `times` times, each with ids of its own.
fn grown(text: &str, times: u64) -> String {
    let mut v: Value = serde_json::from_str(text).expect("json");
    let shift = |id: &mut Value, by: u64| *id = (id.as_u64().expect("an id") + by).into();
    let lines = v["lines"].clone();
    for k in 1..times {
        let by = 1000 * k;
        for (list, own) in [("nodes", "id"), ("curves", "id")] {
            for item in lines[list].as_array().expect("a list") {
                let mut item = item.clone();
                shift(&mut item[own], by);
                let nodes = item.get_mut("nodes").and_then(Value::as_array_mut);
                for node in nodes.into_iter().flatten() {
                    shift(node, by);
                }
                v["lines"][list].as_array_mut().expect("a list").push(item);
            }
        }
    }
    v.to_string()
}

/// Files much larger than any garment: opened or refused, in a time a person waits for.
#[test]
fn a_very_large_file_is_opened_or_refused() {
    let text = walk::golden("abito");
    let mut walk = Walk::new(Some("gonna"));
    work(&mut walk, &mut Dice(9));
    let long_name = text.replacen(
        "\"name\": \"",
        &format!("\"name\": \"{}", "x".repeat(5_000_000)),
        1,
    );
    let spaces = text.replacen('{', &format!("{{{}", " ".repeat(20_000_000)), 1);
    let large = Some(DocumentRefusal::TooLarge {});
    for (what, file, want) in [
        ("a long name", long_name, Some(DocumentRefusal::Invalid {})),
        ("spaces", spaces, None),
        ("20 times the lines", grown(&text, 20), None),
        ("500 times the lines", grown(&text, 500), large),
    ] {
        let start = Instant::now();
        let refused = open(&mut walk, &file, false);
        let ms = start.elapsed().as_millis();
        println!("{what}: {} bytes in {ms} ms", file.len());
        assert_eq!(refused, Ok(want), "{what}");
    }
}
