//! The vocabulary of the sketch (M6-T02): reading the answer of the model, the static rules,
//! and the JSON schema given to the model (M6-D10).
//!
//! `sketch_schema` writes `apps/web/src/generated/sketch.schema.json`; the file is committed and
//! `scripts/check.mjs` (typegen) fails if running the tests changes it.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::PathBuf;

use mou_core::sketch::{
    AnswerKind, DeclineReason, DuplicateKind, LimitKind, MAX_POINTS, MalformedKind, RefField,
    SketchList, SketchPlace, SketchProblem, parse_answer, parse_answer_all, valid_id,
};
use proptest::prelude::*;
use serde_json::{Value, json};

/// A front bodice with a waist dart, on the mirror: every kind of point, line and setting.
fn sample() -> Value {
    json!({
        "answer": "draw",
        "reason": null,
        "sketch": {
            "symmetric": true,
            "easeMm": 10,
            "points": [
                { "id": "neck", "at": { "kind": "landmark", "key": "neckFront" } },
                { "id": "shoulder", "at": { "kind": "landmark", "key": "shoulderL" } },
                { "id": "side", "at": { "kind": "cross", "a": "waist", "b": "sideL" } },
                { "id": "waist-cf", "at": { "kind": "landmark", "key": "waistFront" } },
                { "id": "dart", "at": { "kind": "onLine", "line": "waist", "from": "waistFront", "to": "waistSideL", "t": 0.4 } },
                { "id": "arm", "at": { "kind": "landmark", "key": "underarmL" } },
                { "id": "mid", "at": { "kind": "toward", "from": "neck", "to": "waist-cf", "along": { "kind": "fraction", "t": 0.5 } } },
                { "id": "in", "at": { "kind": "toward", "from": "mid", "to": "side", "along": { "kind": "mm", "mm": 60 } } }
            ],
            "lines": [
                { "kind": "taut", "id": "l-shoulder", "through": ["neck", "shoulder"] },
                { "kind": "soft", "id": "l-armhole", "through": ["shoulder", "arm"] },
                { "kind": "taut", "id": "l-side", "through": ["arm", "side"] },
                { "kind": "trace", "id": "l-waist", "line": "waist", "from": "waist-cf", "to": "side" },
                { "kind": "trace", "id": "l-neck", "line": "neckBase", "from": null, "to": null }
            ],
            "darts": [
                { "from": "dart", "toward": { "kind": "landmark", "key": "bustApexL" }, "stopMm": 20 }
            ],
            "pieces": [ { "id": "front", "inside": "in", "mirrored": false } ],
            "hems": [ { "line": "l-waist", "to": { "kind": "mm", "mm": 0 }, "wheel": null } ],
            "centres": [ { "piece": "front", "side": "front", "kind": "fold" } ]
        }
    })
}

fn parse(v: &Value) -> Result<mou_core::sketch::SketchAnswer, SketchProblem> {
    parse_answer(&v.to_string())
}

/// The sample with `edit` applied to its sketch.
fn with(edit: impl FnOnce(&mut Value)) -> Result<mou_core::sketch::SketchAnswer, SketchProblem> {
    let mut v = sample();
    edit(&mut v["sketch"]);
    parse(&v)
}

const fn at(list: SketchList, index: u32) -> SketchPlace {
    SketchPlace { list, index }
}

#[test]
fn the_sample_reads_and_round_trips() {
    let answer = parse(&sample()).expect("the sample is a valid sketch");
    assert_eq!(answer.answer, AnswerKind::Draw);
    let again = serde_json::to_value(&answer).expect("serialises");
    assert_eq!(parse(&again).expect("reads back"), answer);
}

#[test]
fn a_decline_reads() {
    let v = json!({ "answer": "decline", "sketch": null, "reason": "sleeves" });
    let answer = parse(&v).expect("a valid no");
    assert_eq!(answer.reason, Some(DeclineReason::Sleeves));
    // The sketch of a decline is still read: it must be null or a sketch.
    let v = json!({ "answer": "decline", "sketch": { "junk": 1 }, "reason": "unclear" });
    assert!(matches!(
        parse(&v),
        Err(SketchProblem::Malformed {
            what: MalformedKind::UnknownField,
            ..
        })
    ));
}

fn malformed_kind(json: &str) -> MalformedKind {
    match parse_answer(json) {
        Err(SketchProblem::Malformed { what, .. }) => what,
        other => panic!("not malformed: {other:?}"),
    }
}

#[test]
fn reading_problems() {
    let good = sample().to_string();
    assert_eq!(malformed_kind("{"), MalformedKind::Json);
    assert_eq!(malformed_kind("not json"), MalformedKind::Json);
    assert_eq!(malformed_kind(&good[..good.len() / 2]), MalformedKind::Json);
    assert_eq!(
        malformed_kind(&format!("{good} trailing")),
        MalformedKind::Json
    );

    let mut v = sample();
    v["extra"] = json!(1);
    assert_eq!(malformed_kind(&v.to_string()), MalformedKind::UnknownField);
    let mut v = sample();
    v["sketch"]["points"][0]["at"]["extra"] = json!("x");
    assert_eq!(malformed_kind(&v.to_string()), MalformedKind::UnknownField);
    let mut v = sample();
    v["sketch"]["lines"][0]["kind"] = json!("dotted");
    assert_eq!(malformed_kind(&v.to_string()), MalformedKind::UnknownKey);
    let mut v = sample();
    v["sketch"]["points"][0]["at"]["key"] = json!("nose");
    assert_eq!(malformed_kind(&v.to_string()), MalformedKind::UnknownKey);
    let mut v = sample();
    v["reason"] = json!("tooHard");
    assert_eq!(malformed_kind(&v.to_string()), MalformedKind::UnknownKey);
    let mut v = sample();
    v["sketch"].as_object_mut().expect("object").remove("darts");
    assert_eq!(malformed_kind(&v.to_string()), MalformedKind::MissingField);
    let mut v = sample();
    v["sketch"]["darts"][0]["stopMm"] = json!(2.5);
    assert_eq!(malformed_kind(&v.to_string()), MalformedKind::WrongType);
    let mut v = sample();
    v["sketch"]["darts"][0]["stopMm"] = json!(-3);
    assert_eq!(malformed_kind(&v.to_string()), MalformedKind::WrongType);
    let mut v = sample();
    v["sketch"]["symmetric"] = json!("yes");
    assert_eq!(malformed_kind(&v.to_string()), MalformedKind::WrongType);

    let long = format!("{good}{}", " ".repeat(mou_core::sketch::MAX_ANSWER_BYTES));
    assert_eq!(malformed_kind(&long), MalformedKind::TooLong);
    let v = json!({ "answer": "draw", "sketch": null, "reason": null });
    assert_eq!(malformed_kind(&v.to_string()), MalformedKind::NoSketch);
    let v = json!({ "answer": "decline", "sketch": null, "reason": null });
    assert_eq!(malformed_kind(&v.to_string()), MalformedKind::NoReason);
    // Missing nullable fields read as null.
    let v = json!({ "answer": "decline", "reason": "layers" });
    assert!(parse(&v).is_ok());

    // Where the reader stopped, from 1.
    match parse_answer("{\n  \"answer\": 3\n}") {
        Err(SketchProblem::Malformed { line, column, .. }) => {
            assert_eq!(line, 2);
            assert!(column > 0);
        }
        other => panic!("{other:?}"),
    }
}

fn range(
    problem: Result<mou_core::sketch::SketchAnswer, SketchProblem>,
) -> (SketchPlace, LimitKind, f64) {
    match problem {
        Err(SketchProblem::OutOfRange {
            at, what, value, ..
        }) => (at, what, value),
        other => panic!("not out of range: {other:?}"),
    }
}

#[test]
fn limits() {
    let (place, what, value) = range(with(|s| {
        let point = s["points"][0].clone();
        let points = s["points"].as_array_mut().expect("array");
        for i in 0..=MAX_POINTS {
            let mut p = point.clone();
            p["id"] = json!(format!("p{i}"));
            points.push(p);
        }
    }));
    assert_eq!((place, what), (at(SketchList::Points, 0), LimitKind::Count));
    assert!(value > 40.0);

    assert_eq!(
        range(with(|s| s["easeMm"] = json!(7))),
        (at(SketchList::Sketch, 0), LimitKind::EaseMm, 7.0)
    );
    assert_eq!(
        range(with(|s| s["points"][4]["at"]["t"] = json!(1.5))),
        (at(SketchList::Points, 4), LimitKind::Fraction, 1.5)
    );
    assert_eq!(
        range(with(|s| s["points"][6]["at"]["along"]["t"] = json!(-0.1))),
        (at(SketchList::Points, 6), LimitKind::Fraction, -0.1)
    );
    assert_eq!(
        range(with(|s| s["points"][7]["at"]["along"]["mm"] = json!(0))),
        (at(SketchList::Points, 7), LimitKind::TowardMm, 0.0)
    );
    assert_eq!(
        range(with(|s| s["points"][7]["at"]["along"]["mm"] = json!(4000))),
        (at(SketchList::Points, 7), LimitKind::TowardMm, 4000.0)
    );
    assert_eq!(
        range(with(|s| s["darts"][0]["stopMm"] = json!(400))),
        (at(SketchList::Darts, 0), LimitKind::StopMm, 400.0)
    );
    assert_eq!(
        range(with(|s| s["hems"][0]["to"]["mm"] = json!(1600))),
        (at(SketchList::Hems, 0), LimitKind::HemMm, 1600.0)
    );
    assert_eq!(
        range(with(|s| s["lines"][1]["through"] = json!(["shoulder"]))),
        (at(SketchList::Lines, 1), LimitKind::Through, 1.0)
    );
    assert_eq!(
        range(with(|s| s["lines"][4]["from"] = json!("neck"))),
        (at(SketchList::Lines, 4), LimitKind::TraceEnds, 1.0)
    );
    // Ids: never echoed when they are not valid.
    for bad in ["", "with space", "é", &"x".repeat(33)] {
        let (place, what, _) = range(with(|s| s["pieces"][0]["id"] = json!(bad)));
        assert_eq!((place, what), (at(SketchList::Pieces, 0), LimitKind::Id));
    }
}

fn unknown(
    problem: Result<mou_core::sketch::SketchAnswer, SketchProblem>,
) -> (SketchPlace, RefField, Option<String>) {
    match problem {
        Err(SketchProblem::UnknownRef { at, field, cites }) => (at, field, cites),
        other => panic!("not an unknown reference: {other:?}"),
    }
}

#[test]
fn references() {
    // Points cite only points before them.
    assert_eq!(
        unknown(with(|s| s["points"][6]["at"]["to"] = json!("in"))),
        (
            at(SketchList::Points, 6),
            RefField::To,
            Some("in".to_owned())
        )
    );
    assert_eq!(
        unknown(with(|s| s["points"][6]["at"]["from"] = json!("mid"))),
        (
            at(SketchList::Points, 6),
            RefField::From,
            Some("mid".to_owned())
        )
    );
    assert_eq!(
        unknown(with(|s| s["points"][6]["at"]["from"] = json!("ghost"))),
        (
            at(SketchList::Points, 6),
            RefField::From,
            Some("ghost".to_owned())
        )
    );
    // A cited id that is not valid is not echoed.
    assert_eq!(
        unknown(with(|s| s["points"][6]["at"]["from"] = json!("two words"))),
        (at(SketchList::Points, 6), RefField::From, None)
    );
    assert_eq!(
        unknown(with(|s| s["lines"][0]["through"][1] = json!("l-side"))),
        (
            at(SketchList::Lines, 0),
            RefField::Through,
            Some("l-side".to_owned())
        )
    );
    assert_eq!(
        unknown(with(|s| s["lines"][3]["to"] = json!("front"))),
        (
            at(SketchList::Lines, 3),
            RefField::To,
            Some("front".to_owned())
        )
    );
    assert_eq!(
        unknown(with(|s| s["darts"][0]["from"] = json!("nope"))).1,
        RefField::From
    );
    assert_eq!(
        unknown(with(
            |s| s["darts"][0]["toward"] = json!({ "kind": "point", "point": "nope" })
        ))
        .1,
        RefField::Toward
    );
    assert_eq!(
        unknown(with(|s| s["pieces"][0]["inside"] = json!("l-side"))).1,
        RefField::Inside
    );
    // A hem cites a line, a centre a piece.
    assert_eq!(
        unknown(with(|s| s["hems"][0]["line"] = json!("side"))),
        (
            at(SketchList::Hems, 0),
            RefField::Line,
            Some("side".to_owned())
        )
    );
    assert_eq!(
        unknown(with(|s| s["centres"][0]["piece"] = json!("in"))),
        (
            at(SketchList::Centres, 0),
            RefField::Piece,
            Some("in".to_owned())
        )
    );
}

fn duplicate(
    problem: Result<mou_core::sketch::SketchAnswer, SketchProblem>,
) -> (SketchPlace, SketchPlace, DuplicateKind) {
    match problem {
        Err(SketchProblem::Duplicate {
            at, first, what, ..
        }) => (at, first, what),
        other => panic!("not a duplicate: {other:?}"),
    }
}

#[test]
fn duplicates() {
    // One namespace for points, lines and pieces.
    assert_eq!(
        duplicate(with(|s| s["lines"][2]["id"] = json!("arm"))),
        (
            at(SketchList::Lines, 2),
            at(SketchList::Points, 5),
            DuplicateKind::Id
        )
    );
    assert_eq!(
        duplicate(with(|s| s["points"][1]["id"] = json!("neck"))).2,
        DuplicateKind::Id
    );
    // Two lines on the same two points, whatever their kind and direction.
    let line = |s: &mut Value, l: Value| s["lines"].as_array_mut().expect("array").push(l);
    assert_eq!(
        duplicate(with(|s| line(
            s,
            json!({ "kind": "soft", "id": "again", "through": ["shoulder", "neck"] })
        ))),
        (
            at(SketchList::Lines, 5),
            at(SketchList::Lines, 0),
            DuplicateKind::Line
        )
    );
    assert_eq!(
        duplicate(with(|s| line(
            s,
            json!({ "kind": "trace", "id": "again", "line": "neckBase", "from": null, "to": null })
        )))
        .2,
        DuplicateKind::Line
    );
    // Two lines on the same two ends through other points are two lines (M6-T01: the front
    // and back necklines share both ends).
    assert!(
        with(|s| line(
            s,
            json!({ "kind": "soft", "id": "again", "through": ["neck", "mid", "shoulder"] })
        ))
        .is_ok()
    );
    // The other arc of a ring is another line.
    assert!(with(|s| line(s, json!({ "kind": "trace", "id": "back", "line": "waist", "from": "side", "to": "waist-cf" }))).is_ok());
    // A point twice in a row, a taut line from a point to itself.
    assert_eq!(
        duplicate(with(
            |s| s["lines"][1]["through"] = json!(["shoulder", "shoulder", "arm"])
        ))
        .2,
        DuplicateKind::Point
    );
    assert_eq!(
        duplicate(with(|s| s["points"][6]["at"]["to"] = json!("neck"))).2,
        DuplicateKind::Point
    );
    assert_eq!(
        duplicate(with(|s| s["lines"][3]["to"] = json!("waist-cf"))).2,
        DuplicateKind::Point
    );
    // A hem or a centre said twice.
    assert_eq!(
        duplicate(with(|s| {
            let hem = s["hems"][0].clone();
            s["hems"].as_array_mut().expect("array").push(hem);
        })),
        (
            at(SketchList::Hems, 1),
            at(SketchList::Hems, 0),
            DuplicateKind::Hem
        )
    );
    assert_eq!(
        duplicate(with(|s| {
            let mut centre = s["centres"][0].clone();
            centre["kind"] = json!("seam");
            s["centres"].as_array_mut().expect("array").push(centre);
        })),
        (
            at(SketchList::Centres, 1),
            at(SketchList::Centres, 0),
            DuplicateKind::Centre
        )
    );
}

#[test]
fn every_problem_of_the_class() {
    let mut v = sample();
    v["sketch"]["easeMm"] = json!(3);
    v["sketch"]["hems"][0]["line"] = json!("nope");
    v["sketch"]["darts"][0]["stopMm"] = json!(999);
    let problems = parse_answer_all(&v.to_string()).expect_err("three problems");
    assert_eq!(problems.len(), 3, "{problems:?}");
    // The first is the one `parse_answer` gives.
    assert_eq!(parse(&v).expect_err("refused"), problems[0]);
}

/// A `cross` names two lines and no side (review M6-a-1 M3): two reference lines meet once.
#[test]
fn a_cross_has_no_side() {
    let mut v = sample();
    v["sketch"]["points"][2]["at"]["side"] = json!("front");
    assert_eq!(malformed_kind(&v.to_string()), MalformedKind::UnknownField);
}

#[test]
fn problems_serialise_as_keys() {
    let problem = with(|s| s["points"][6]["at"]["from"] = json!("ghost")).expect_err("refused");
    assert_eq!(
        serde_json::to_value(&problem).expect("serialises"),
        json!({ "type": "unknownRef", "at": { "list": "points", "index": 6 }, "field": "from" })
    );
}

/// The ids chosen by the model stay in the core (review M6-a-1 m6): the UI gets keys, places
/// and numbers, the text for the model the ids.
#[test]
fn the_ids_of_the_model_do_not_reach_the_ui() {
    let unknown = with(|s| s["points"][6]["at"]["from"] = json!("ghost")).expect_err("refused");
    assert!(matches!(&unknown, SketchProblem::UnknownRef { cites: Some(id), .. } if id == "ghost"));
    let twice = with(|s| s["lines"][2]["id"] = json!("arm")).expect_err("refused");
    assert!(matches!(&twice, SketchProblem::Duplicate { id: Some(id), .. } if id == "arm"));
    for problem in [&unknown, &twice] {
        let sent = serde_json::to_string(problem).expect("serialises");
        assert!(
            !sent.contains("ghost") && !sent.contains("\"arm\""),
            "{sent}"
        );
    }
    let ts = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../apps/web/src/generated/SketchProblem.ts"),
    )
    .expect("the generated type");
    assert!(!ts.contains("cites") && !ts.contains(" id:"), "{ts}");
}

// ---------------------------------------------------------------------------------------
// Mutated answers never panic.

/// Every string a problem echoes is a valid id.
fn echoes_only_ids(problem: &SketchProblem) -> bool {
    match problem {
        SketchProblem::UnknownRef { cites, .. } => cites.as_deref().is_none_or(valid_id),
        SketchProblem::Duplicate { id, .. } => id.as_deref().is_none_or(valid_id),
        _ => true,
    }
}

fn check_no_panic(text: &str) {
    match parse_answer_all(text) {
        Ok(_) => {}
        Err(problems) => {
            assert!((1..=mou_core::sketch::MAX_PROBLEMS).contains(&problems.len()));
            assert!(problems.iter().all(echoes_only_ids), "{problems:?}");
        }
    }
}

fn arb_leaf() -> impl Strategy<Value = Value> {
    prop_oneof![
        Just(Value::Null),
        any::<bool>().prop_map(Value::from),
        any::<i64>().prop_map(Value::from),
        any::<f64>()
            .prop_map(|f| serde_json::Number::from_f64(f).map_or(Value::Null, Value::Number)),
        prop_oneof![
            Just("neck".to_owned()),
            Just("in".to_owned()),
            Just("front".to_owned()),
            Just("l-side".to_owned()),
            Just("waist".to_owned()),
            Just("landmark".to_owned()),
            Just("toward".to_owned()),
            ".{0,40}",
        ]
        .prop_map(Value::from),
    ]
}

fn arb_value() -> impl Strategy<Value = Value> {
    arb_leaf().prop_recursive(3, 24, 4, |inner| {
        prop_oneof![
            prop::collection::vec(inner.clone(), 0..4).prop_map(Value::from),
            prop::collection::btree_map("[a-z]{1,6}", inner, 0..4)
                .prop_map(|m| Value::Object(m.into_iter().collect())),
        ]
    })
}

/// Replaces the node reached by following `path` (indices taken modulo the children) with
/// `with`.
fn replace_at(v: &mut Value, path: &[usize], with: Value) {
    let Some((&step, rest)) = path.split_first() else {
        *v = with;
        return;
    };
    let child = match v {
        Value::Array(items) if !items.is_empty() => {
            let n = items.len();
            &mut items[step % n]
        }
        Value::Object(map) if !map.is_empty() => {
            let n = map.len();
            map.values_mut().nth(step % n).expect("in range")
        }
        _ => {
            *v = with;
            return;
        }
    };
    replace_at(child, rest, with);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn mutated_values_never_panic(path in prop::collection::vec(any::<usize>(), 0..7), with in arb_value()) {
        let mut v = sample();
        replace_at(&mut v, &path, with);
        check_no_panic(&v.to_string());
    }

    #[test]
    fn mutated_text_never_panics(cut in any::<prop::sample::Index>(), len in 0usize..12, insert in ".{0,12}") {
        let text = sample().to_string();
        let start = cut.index(text.len());
        let end = (start + len).min(text.len());
        let mut mutated = text[..start].to_owned();
        mutated.push_str(&insert);
        mutated.push_str(&text[end..]);
        check_no_panic(&mutated);
    }
}

// ---------------------------------------------------------------------------------------
// The schema.

/// The schema of the answer as the model receives it: schemars' output reduced to the subset
/// of the structured outputs (`docs/plans/M6.md` §3–§4, `M6-note.md` "Da M6-T02").
fn answer_schema() -> Value {
    let generator = schemars::generate::SchemaSettings::draft2020_12().into_generator();
    let schema = generator.into_root_schema_for::<mou_core::sketch::SketchAnswer>();
    let mut v = serde_json::to_value(schema).expect("a schema is JSON");
    reduce(&mut v);
    v
}

/// Makes the output of schemars fit the subset: no descriptions (the prompt explains, T09),
/// no number formats or bounds (the core checks them), unions as `anyOf`, string unions as
/// `enum`, and every property required (absent values are `null`).
fn reduce(v: &mut Value) {
    match v {
        Value::Array(items) => items.iter_mut().for_each(reduce),
        Value::Object(map) => {
            for key in ["$schema", "title", "description"] {
                map.remove(key);
            }
            let numeric = map
                .get("type")
                .and_then(Value::as_str)
                .is_some_and(|t| t == "integer" || t == "number");
            if numeric {
                for key in ["format", "minimum", "maximum"] {
                    map.remove(key);
                }
            }
            if let Some(branches) = map.remove("oneOf") {
                let consts: Option<Vec<Value>> = branches
                    .as_array()
                    .expect("oneOf is a list")
                    .iter()
                    .map(|b| {
                        (b.get("type") == Some(&json!("string")))
                            .then(|| b.get("const").cloned())
                            .flatten()
                    })
                    .collect();
                if let Some(consts) = consts {
                    map.insert("type".into(), json!("string"));
                    map.insert("enum".into(), Value::Array(consts));
                } else {
                    map.insert("anyOf".into(), branches);
                }
            }
            if let Some(Value::Object(props)) = map.get("properties") {
                let all: Vec<Value> = props.keys().map(|k| json!(k)).collect();
                map.insert("required".into(), Value::Array(all));
            }
            map.values_mut().for_each(reduce);
        }
        _ => {}
    }
}

/// Keywords of JSON Schema that the subset accepts (conservative: only what the sketch needs).
const ALLOWED: [&str; 10] = [
    "type",
    "properties",
    "required",
    "additionalProperties",
    "items",
    "enum",
    "const",
    "anyOf",
    "$ref",
    "$defs",
];

/// At most this many properties with a union (`anyOf` or a list of types), as the API says.
const MAX_UNIONS: usize = 16;

#[derive(Default)]
struct Walk {
    unions: usize,
    /// `$ref`s from each definition (the root as `""`).
    refs: BTreeMap<String, BTreeSet<String>>,
}

fn walk(v: &Value, owner: &str, w: &mut Walk, path: &str) {
    match v {
        Value::Array(items) => {
            for (i, item) in items.iter().enumerate() {
                walk(item, owner, w, &format!("{path}/{i}"));
            }
        }
        Value::Object(map) => {
            for key in map.keys() {
                assert!(
                    ALLOWED.contains(&key.as_str()),
                    "{path}: keyword {key} outside the subset"
                );
            }
            if let Some(t) = map.get("type") {
                const SIMPLE: [&str; 7] = [
                    "object", "array", "string", "integer", "number", "boolean", "null",
                ];
                let ok = match t {
                    Value::String(s) => SIMPLE.contains(&s.as_str()),
                    // A list of types is a union.
                    Value::Array(ts) => {
                        w.unions += 1;
                        ts.iter()
                            .all(|x| x.as_str().is_some_and(|s| SIMPLE.contains(&s)))
                    }
                    _ => false,
                };
                assert!(ok, "{path}: type {t} is not simple");
            }
            if map.contains_key("anyOf") {
                w.unions += 1;
                assert!(!map.contains_key("type"), "{path}: anyOf with a type");
            }
            if let Some(values) = map.get("enum") {
                let values = values.as_array().expect("enum is a list");
                assert!(!values.is_empty(), "{path}: empty enum");
                assert!(
                    values
                        .iter()
                        .all(|x| x.is_string() || x.is_i64() || x.is_u64()),
                    "{path}: enum of non-scalar values"
                );
            }
            if let Some(r) = map.get("$ref") {
                let r = r.as_str().expect("a $ref is a string");
                let name = r
                    .strip_prefix("#/$defs/")
                    .unwrap_or_else(|| panic!("{path}: $ref {r} is not local"));
                w.refs
                    .entry(owner.to_owned())
                    .or_default()
                    .insert(name.to_owned());
                assert_eq!(map.len(), 1, "{path}: $ref with siblings");
            }
            if map.get("type") == Some(&json!("object")) {
                assert_eq!(
                    map.get("additionalProperties"),
                    Some(&json!(false)),
                    "{path}: an object without additionalProperties: false"
                );
                let props: BTreeSet<&String> = map
                    .get("properties")
                    .and_then(Value::as_object)
                    .unwrap_or_else(|| panic!("{path}: an object without properties"))
                    .keys()
                    .collect();
                let required: BTreeSet<&String> = map
                    .get("required")
                    .and_then(Value::as_array)
                    .unwrap_or_else(|| panic!("{path}: an object without required"))
                    .iter()
                    .map(|x| match x {
                        Value::String(s) => s,
                        _ => panic!("{path}: required holds a non-string"),
                    })
                    .collect();
                assert_eq!(props, required, "{path}: optional properties");
            }
            for (key, child) in map {
                match key.as_str() {
                    "$defs" => {
                        assert!(path.is_empty(), "{path}: $defs below the root");
                        for (name, def) in child.as_object().expect("$defs is an object") {
                            walk(def, name, w, &format!("/$defs/{name}"));
                        }
                    }
                    "properties" => {
                        for (name, prop) in child.as_object().expect("properties is an object") {
                            walk(prop, owner, w, &format!("{path}/properties/{name}"));
                        }
                    }
                    "enum" | "const" | "required" | "type" | "additionalProperties" | "$ref" => {}
                    _ => walk(child, owner, w, &format!("{path}/{key}")),
                }
            }
        }
        _ => panic!("{path}: a schema that is not an object"),
    }
}

/// Fails if the `$ref` graph has a cycle (the API takes no recursive schema).
fn assert_acyclic(refs: &BTreeMap<String, BTreeSet<String>>) {
    fn visit(
        node: &str,
        refs: &BTreeMap<String, BTreeSet<String>>,
        stack: &mut Vec<String>,
        done: &mut BTreeSet<String>,
    ) {
        if done.contains(node) {
            return;
        }
        assert!(
            !stack.iter().any(|s| s == node),
            "recursive schema: {stack:?} -> {node}"
        );
        stack.push(node.to_owned());
        for next in refs.get(node).into_iter().flatten() {
            visit(next, refs, stack, done);
        }
        stack.pop();
        done.insert(node.to_owned());
    }
    let mut done = BTreeSet::new();
    visit("", refs, &mut Vec::new(), &mut done);
}

#[test]
fn sketch_schema() {
    let schema = answer_schema();
    let mut w = Walk::default();
    walk(&schema, "", &mut w, "");
    assert_acyclic(&w.refs);
    assert!(w.unions <= MAX_UNIONS, "{} unions", w.unions);
    // Every definition is used, and the keys of the body are the core's.
    let defs = schema["$defs"].as_object().expect("definitions");
    let used: BTreeSet<&String> = w.refs.values().flatten().collect();
    for name in defs.keys() {
        assert!(used.contains(name), "{name} unused");
    }
    assert_eq!(
        defs["LandmarkKey"]["enum"].as_array().expect("enum").len(),
        mou_core::LandmarkKey::COUNT
    );
    assert_eq!(
        defs["RefLineKey"]["enum"].as_array().expect("enum").len(),
        mou_core::RefLineKey::COUNT
    );
    assert_eq!(
        defs["Sketch"]["properties"]["easeMm"]["enum"],
        json!([0, 5, 10, 20])
    );

    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../apps/web/src/generated/sketch.schema.json");
    let mut text = serde_json::to_string_pretty(&schema).expect("serialises");
    text.push('\n');
    fs::write(path, text).expect("the generated folder is writable");
}
