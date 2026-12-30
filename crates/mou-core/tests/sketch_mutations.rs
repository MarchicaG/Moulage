//! Mutated sketches (M6 review M6-a-1, m7): the seven good sketches of `tests/sketches/` changed
//! in one to three places (the mutators of the reviewer's probe), each run through `drawSketch`
//! to the end.
//!
//! - it never panics and always ends (the engine settles);
//! - when the sketch is accepted, the garment kept is checked on the live engine like
//!   `golden.rs` does: seams under 1 mm with no difference printed, the print state `Ok`, only
//!   the notes snug or loose, and A4 not blocked.
//!
//! `PROPTEST_CASES` sets the cases (default 200).

#![allow(
    clippy::unwrap_used,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::too_many_lines
)]

use mou_core::update::SketchState;
use mou_core::{Command, Engine, GestureId, Mode, Paper, SETTLE_MAX_UPDATES, UiUpdate};
use proptest::prelude::*;
use serde_json::{Value, json};

const DEFAULT_CASES: u32 = 200;
const NAMES: [&str; 7] = [
    "gonna",
    "corpetto",
    "gonna-piega",
    "corpetto-piega",
    "gonna-ruota",
    "abito",
    "abito-monospalla",
];
const SIZES: [u32; 3] = [44, 38, 54];

fn cases() -> u32 {
    std::env::var("PROPTEST_CASES")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(DEFAULT_CASES)
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: usize) -> usize {
        if n == 0 {
            0
        } else {
            (self.next() % n as u64) as usize
        }
    }
    fn unit(&mut self) -> f64 {
        (self.next() % 10_001) as f64 / 10_000.0
    }
    fn pick<'a, T>(&mut self, xs: &'a [T]) -> &'a T {
        &xs[self.below(xs.len())]
    }
}

const LANDMARKS: [&str; 21] = [
    "neckFront",
    "neckFront",
    "neckBack",
    "neckSideL",
    "neckSideR",
    "shoulderL",
    "shoulderR",
    "underarmL",
    "underarmR",
    "bustApexL",
    "bustApexR",
    "waistFront",
    "waistBack",
    "waistSideL",
    "waistSideR",
    "elbowL",
    "elbowR",
    "crotch",
    "wristL",
    "wristR",
    "sole",
];
const REFS: [&str; 13] = [
    "centerFront",
    "centerBack",
    "sideL",
    "sideR",
    "bust",
    "underbust",
    "waist",
    "hips",
    "shoulderLineL",
    "shoulderLineR",
    "armholeL",
    "armholeR",
    "neckBase",
];

fn sketch_text(name: &str) -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/sketches")
        .join(format!("{name}.json"));
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn engine_at(size: u32) -> Engine {
    let mut engine = Engine::new();
    engine.submit(Command::ApplySize {
        size,
        gesture: GestureId(1),
    });
    engine.settle();
    engine
}

fn full(engine: &mut Engine) -> UiUpdate {
    engine.mark_all_dirty();
    engine.process();
    let json = engine
        .write_update_json()
        .expect("a full update")
        .to_owned();
    serde_json::from_str(&json).expect("an update")
}

#[derive(Debug, Default)]
struct Independent {
    worst_seam: f64,
    printed_diff: bool,
    issues: Vec<String>,
    blocked_a4: Option<String>,
    blocked_a0: Option<String>,
    state: String,
    pieces: usize,
    seams: usize,
}

/// The garment shown on `engine` (kept), in the pattern mode: what the golden test would say.
fn independent(engine: &mut Engine) -> Independent {
    let mut out = Independent::default();
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    engine.settle();
    {
        let view = engine.scene().pattern.view();
        out.pieces = view.pieces.len();
        out.seams = view.seams.len();
        for s in &view.seams {
            let d = (s.sewn_mm[1] - s.sewn_mm[0]).abs();
            if d.is_finite() {
                out.worst_seam = out.worst_seam.max(d);
            } else {
                out.issues.push("seam not measured".into());
            }
            if s.diff_mm.is_some() {
                out.printed_diff = true;
            }
        }
        for p in &view.pieces {
            if let Some(i) = p.issue {
                out.issues.push(format!("{i:?}"));
            }
            if let Some(r) = &p.refused {
                out.issues.push(format!("{r:?}"));
            }
        }
    }
    out.state = format!(
        "{:?}",
        engine
            .scene()
            .pattern
            .print_state(&engine.scene().pieces, &engine.document().pieces)
    );
    for (paper, slot) in [(Paper::A4, 0), (Paper::A0, 1)] {
        engine.submit(Command::PreviewPrint {
            paper: Some(paper),
            sizes: Box::default(),
        });
        engine.settle();
        let blocked = full(engine)
            .pattern
            .and_then(|p| p.pages)
            .and_then(|p| p.blocked);
        let text = blocked.map(|b| format!("{b:?}"));
        if slot == 0 {
            out.blocked_a4 = text;
        } else {
            out.blocked_a0 = text;
        }
    }
    engine.submit(Command::PreviewPrint {
        paper: None,
        sizes: Box::default(),
    });
    engine.settle();
    out
}

/// Runs `json` on a new engine at `size`; if it is accepted, the live check of the garment.
fn check(size: u32, json: &str) -> (SketchState, Option<Independent>) {
    let mut engine = engine_at(size);
    engine.submit(Command::DrawSketch {
        json: json.into(),
        gesture: GestureId(90),
    });
    let updates = engine.settle();
    assert!(updates < SETTLE_MAX_UPDATES, "the check never ends");
    let state = engine.sketch_view().state;
    let ind = (state == SketchState::Accepted).then(|| {
        engine.submit(Command::EndGesture {
            gesture: GestureId(90),
        });
        engine.settle();
        independent(&mut engine)
    });
    (state, ind)
}

fn mutate(rng: &mut Rng, answer: &mut Value) -> String {
    let sketch = &mut answer["sketch"];
    let kind = rng.below(17);
    let n = |v: &Value| v.as_array().map_or(0, Vec::len);
    match kind {
        0 => {
            let pts = sketch["points"].as_array_mut().unwrap();
            let idx: Vec<usize> = (0..pts.len())
                .filter(|&i| pts[i]["at"]["kind"] == "onLine")
                .collect();
            if idx.is_empty() {
                return "none".into();
            }
            let i = *rng.pick(&idx);
            let t = rng.unit();
            pts[i]["at"]["t"] = json!(t);
            format!("onLine[{i}].t={t}")
        }
        1 => {
            let pts = sketch["points"].as_array_mut().unwrap();
            let idx: Vec<usize> = (0..pts.len())
                .filter(|&i| pts[i]["at"]["kind"] == "toward")
                .collect();
            if idx.is_empty() {
                return "none".into();
            }
            let i = *rng.pick(&idx);
            if rng.below(2) == 0 {
                let mm = 1 + rng.below(600);
                pts[i]["at"]["along"] = json!({"kind": "mm", "mm": mm});
                format!("toward[{i}].mm={mm}")
            } else {
                let t = rng.unit();
                pts[i]["at"]["along"] = json!({"kind": "fraction", "t": t});
                format!("toward[{i}].t={t}")
            }
        }
        2 => {
            let pts = sketch["points"].as_array_mut().unwrap();
            let idx: Vec<usize> = (0..pts.len())
                .filter(|&i| pts[i]["at"]["kind"] == "landmark")
                .collect();
            if idx.is_empty() {
                return "none".into();
            }
            let i = *rng.pick(&idx);
            let key = *rng.pick(&LANDMARKS);
            pts[i]["at"]["key"] = json!(key);
            format!("landmark[{i}]={key}")
        }
        3 => {
            let s = !sketch["symmetric"].as_bool().unwrap();
            sketch["symmetric"] = json!(s);
            format!("symmetric={s}")
        }
        4 => {
            let e = *rng.pick(&[0, 5, 10, 20]);
            sketch["easeMm"] = json!(e);
            format!("ease={e}")
        }
        5 => {
            let k = n(&sketch["pieces"]);
            if k == 0 {
                return "none".into();
            }
            let i = rng.below(k);
            let m = !sketch["pieces"][i]["mirrored"].as_bool().unwrap();
            sketch["pieces"][i]["mirrored"] = json!(m);
            format!("piece[{i}].mirrored={m}")
        }
        6 | 7 => {
            // A hem on a random line (replacing one on that line if any).
            let k = n(&sketch["lines"]);
            if k == 0 {
                return "none".into();
            }
            let i = rng.below(k);
            let id = sketch["lines"][i]["id"].clone();
            let to = if rng.below(3) == 0 {
                json!({"kind": "level", "level": *rng.pick(&["knee", "midCalf", "ankle", "floor"])})
            } else {
                json!({"kind": "mm", "mm": rng.below(1501)})
            };
            let wheel = match rng.below(6) {
                0 => json!("quarter"),
                1 => json!("half"),
                2 => json!("threeQuarters"),
                3 => json!("full"),
                _ => Value::Null,
            };
            let hems = sketch["hems"].as_array_mut().unwrap();
            hems.retain(|h| h["line"] != id);
            hems.push(json!({"line": id, "to": to, "wheel": wheel}));
            format!("hem on line {i} {to} {wheel}")
        }
        8 => {
            let k = n(&sketch["lines"]);
            if k == 0 {
                return "none".into();
            }
            let i = rng.below(k);
            let id = sketch["lines"][i]["id"].clone();
            sketch["lines"].as_array_mut().unwrap().remove(i);
            sketch["hems"]
                .as_array_mut()
                .unwrap()
                .retain(|h| h["line"] != id);
            format!("remove line {i}")
        }
        9 => {
            let k = n(&sketch["darts"]);
            if k == 0 {
                return "none".into();
            }
            let i = rng.below(k);
            if rng.below(2) == 0 {
                sketch["darts"].as_array_mut().unwrap().remove(i);
                format!("remove dart {i}")
            } else {
                let s = rng.below(301);
                sketch["darts"][i]["stopMm"] = json!(s);
                format!("dart[{i}].stop={s}")
            }
        }
        10 => {
            let lines = sketch["lines"].as_array_mut().unwrap();
            let idx: Vec<usize> = (0..lines.len())
                .filter(|&i| lines[i]["kind"] != "trace")
                .collect();
            if idx.is_empty() {
                return "none".into();
            }
            let i = *rng.pick(&idx);
            let k = if lines[i]["kind"] == "soft" {
                "taut"
            } else {
                "soft"
            };
            lines[i]["kind"] = json!(k);
            format!("line[{i}].kind={k}")
        }
        11 => {
            let lines = sketch["lines"].as_array_mut().unwrap();
            let idx: Vec<usize> = (0..lines.len())
                .filter(|&i| lines[i]["through"].as_array().is_some_and(|t| t.len() > 2))
                .collect();
            if idx.is_empty() {
                return "none".into();
            }
            let i = *rng.pick(&idx);
            let t = lines[i]["through"].as_array_mut().unwrap();
            let j = rng.below(t.len());
            t.remove(j);
            format!("line[{i}].through -{j}")
        }
        12 => {
            let k = n(&sketch["pieces"]);
            if k == 0 {
                return "none".into();
            }
            let i = rng.below(k);
            let id = sketch["pieces"][i]["id"].clone();
            let side = *rng.pick(&["front", "back"]);
            let kind = *rng.pick(&["fold", "seam", "open"]);
            let centres = sketch["centres"].as_array_mut().unwrap();
            centres.retain(|c| !(c["piece"] == id && c["side"] == side));
            centres.push(json!({"piece": id, "side": side, "kind": kind}));
            format!("centre piece {i} {side} {kind}")
        }
        13 => {
            let k = n(&sketch["pieces"]);
            let np = n(&sketch["points"]);
            if k == 0 || np == 0 {
                return "none".into();
            }
            let i = rng.below(k);
            let p = sketch["points"][rng.below(np)]["id"].clone();
            sketch["pieces"][i]["inside"] = p.clone();
            format!("piece[{i}].inside={p}")
        }
        14 => {
            let pts = sketch["points"].as_array_mut().unwrap();
            let idx: Vec<usize> = (0..pts.len())
                .filter(|&i| pts[i]["at"]["kind"] == "cross")
                .collect();
            if idx.is_empty() {
                return "none".into();
            }
            let i = *rng.pick(&idx);
            if rng.below(2) == 0 {
                let s = if pts[i]["at"]["side"] == "front" {
                    "back"
                } else {
                    "front"
                };
                pts[i]["at"]["side"] = json!(s);
                format!("cross[{i}].side={s}")
            } else {
                let r = *rng.pick(&REFS);
                pts[i]["at"]["b"] = json!(r);
                format!("cross[{i}].b={r}")
            }
        }
        15 => {
            let k = n(&sketch["pieces"]);
            if k == 0 {
                return "none".into();
            }
            let i = rng.below(k);
            let id = sketch["pieces"][i]["id"].clone();
            sketch["pieces"].as_array_mut().unwrap().remove(i);
            sketch["centres"]
                .as_array_mut()
                .unwrap()
                .retain(|c| c["piece"] != id);
            format!("remove piece {i}")
        }
        _ => {
            let pts = sketch["points"].as_array_mut().unwrap();
            let idx: Vec<usize> = (0..pts.len())
                .filter(|&i| pts[i]["at"]["kind"] == "onLine")
                .collect();
            if idx.is_empty() {
                return "none".into();
            }
            let i = *rng.pick(&idx);
            let r = *rng.pick(&REFS);
            pts[i]["at"]["line"] = json!(r);
            format!("onLine[{i}].line={r}")
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: cases(),
        failure_persistence: None,
        ..ProptestConfig::default()
    })]

    #[test]
    fn a_mutated_sketch_ends_and_what_is_accepted_sews(
        base in 0usize..NAMES.len(),
        size in 0usize..SIZES.len(),
        seed in any::<u64>(),
    ) {
        let mut rng = Rng(seed | 1);
        let mut answer: Value = serde_json::from_str(&sketch_text(NAMES[base])).unwrap();
        let count = 1 + rng.below(3);
        let what: Vec<String> = (0..count).map(|_| mutate(&mut rng, &mut answer)).collect();
        let (_, ind) = check(SIZES[size], &answer.to_string());
        if let Some(ind) = ind {
            let note_only = ind.issues.iter().all(|i| i == "Snug" || i == "Loose");
            prop_assert!(ind.worst_seam < 1.0, "{} {what:?}: seam {:.3} mm", NAMES[base], ind.worst_seam);
            prop_assert!(!ind.printed_diff, "{} {what:?}: a difference printed", NAMES[base]);
            prop_assert_eq!(ind.state.as_str(), "Some(Ok)", "{} {:?}", NAMES[base], what);
            prop_assert!(note_only, "{} {what:?}: {:?}", NAMES[base], ind.issues);
            prop_assert!(ind.blocked_a4.is_none(), "{} {what:?}: A4 {:?}", NAMES[base], ind.blocked_a4);
        }
    }
}
