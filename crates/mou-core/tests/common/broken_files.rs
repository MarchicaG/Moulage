//! Files broken in every way a disk, a download or a hand can break them.
//!
//! Shared by path by `tests/file_mutations.rs` and `tests/file_walk.rs`.

#![allow(clippy::many_single_char_names, clippy::too_many_lines)]

use serde_json::{Number, Value};

/// The ways of [`mutate`].
pub const WAYS: u8 = 15;

#[derive(Clone, Copy)]
enum Seg<'a> {
    Key(&'a str),
    Index(usize),
}

/// Every node of `v` (not the root), as the path to it.
fn paths(v: &Value, here: &mut Vec<String>, out: &mut Vec<Vec<String>>) {
    match v {
        Value::Object(map) => {
            for (k, child) in map {
                here.push(format!("k{k}"));
                out.push(here.clone());
                paths(child, here, out);
                here.pop();
            }
        }
        Value::Array(items) => {
            for (i, child) in items.iter().enumerate() {
                here.push(format!("i{i}"));
                out.push(here.clone());
                paths(child, here, out);
                here.pop();
            }
        }
        _ => {}
    }
}

fn seg(s: &str) -> Seg<'_> {
    if let Some(i) = s.strip_prefix('i') {
        Seg::Index(i.parse().expect("an index"))
    } else {
        Seg::Key(&s[1..])
    }
}

fn at_mut<'a>(root: &'a mut Value, path: &[String]) -> &'a mut Value {
    let mut v = root;
    for s in path {
        v = match seg(s) {
            Seg::Key(k) => &mut v[k],
            Seg::Index(i) => &mut v[i],
        };
    }
    v
}

fn at_path<'a>(root: &'a Value, path: &[String]) -> &'a Value {
    path.iter().fold(root, |v, s| match seg(s) {
        Seg::Key(k) => &v[k],
        Seg::Index(i) => &v[i],
    })
}

fn leaf_kind(v: &Value) -> u8 {
    match v {
        Value::Number(_) => 0,
        Value::String(_) => 1,
        Value::Array(_) => 2,
        _ => 3,
    }
}

/// Numbers that break what reads them.
fn hostile_number(pick: u64) -> Value {
    let f = |x: f64| Number::from_f64(x).map_or(Value::Null, Value::Number);
    match pick % 14 {
        0 => Value::String("NaN".to_owned()),
        1 => Value::String("Infinity".to_owned()),
        2 => f(1e308),
        3 => f(-1e308),
        4 => f(-1.0),
        5 => f(0.0),
        6 => f(-0.0),
        7 => f(1e-320),
        8 => Value::Number(4_294_967_296_u64.into()),
        9 => Value::Number(4_294_967_295_u64.into()),
        10 => Value::Number(u64::MAX.into()),
        11 => Value::Number((-1_i64).into()),
        12 => Value::Number(i64::MIN.into()),
        _ => f(0.5),
    }
}

/// The file `base` mutated by `op` with the choices `a`, `b`, `c`.
pub fn mutate(base: &str, op: u8, a: u64, b: u64, c: u64) -> String {
    let at = |n: usize, x: u64| usize::try_from(x % n.max(1) as u64).expect("fits");
    match op % WAYS {
        // A byte changed (the result read as text, as the engine gets it).
        0 => {
            let mut bytes = base.as_bytes().to_vec();
            let n = 1 + at(4, c);
            for k in 0..n {
                let i = at(bytes.len(), a.wrapping_add(k as u64 * 7919));
                bytes[i] = u8::try_from(b.wrapping_add(k as u64 * 31) & 0xff).expect("a byte");
            }
            String::from_utf8_lossy(&bytes).into_owned()
        }
        // Truncated.
        1 => {
            let mut cut = at(base.len(), a);
            while !base.is_char_boundary(cut) {
                cut -= 1;
            }
            base[..cut].to_owned()
        }
        // A key doubled: a line of the pretty file repeated with another value.
        2 => {
            let lines: Vec<&str> = base.lines().collect();
            let i = at(lines.len(), a);
            let mut out = Vec::with_capacity(lines.len() + 1);
            out.extend_from_slice(&lines[..=i]);
            let mut twin = lines[i].to_owned();
            if b.is_multiple_of(2) {
                twin = twin.replace(": 0", ": 7").replace(": 1", ": 9");
            }
            out.push(&twin);
            out.extend_from_slice(&lines[i + 1..]);
            out.join("\n")
        }
        // Nested without end.
        3 => {
            let depth = 1 + at(5000, a);
            let open = if b.is_multiple_of(2) { "[" } else { "{\"a\":" };
            format!("{}{}", open.repeat(depth), "1")
        }
        // What an editor of texts puts in it: the mark of the bytes, the line ends of another system,
        // something after the end.
        10 => match b % 3 {
            0 => format!("\u{feff}{base}"),
            1 => base.replace('\n', "\r\n"),
            _ => format!("{base}{}", &base[..at(200, a)]),
        },
        _ => {
            let mut v: Value = serde_json::from_str(base).expect("a valid base");
            let mut all = Vec::new();
            paths(&v, &mut Vec::new(), &mut all);
            let path = &all[at(all.len(), a)];
            match op % WAYS {
                // A key removed (an array element removed too).
                4 => {
                    let (last, parent) = path.split_last().expect("a path");
                    let p = at_mut(&mut v, parent);
                    match seg(last) {
                        Seg::Key(k) => {
                            p.as_object_mut().expect("an object").remove(k);
                        }
                        Seg::Index(i) => {
                            p.as_array_mut().expect("an array").remove(i);
                        }
                    }
                }
                // A number off scale: the first number found from the chosen node on.
                5 => {
                    let start = at(all.len(), a);
                    let found = (0..all.len())
                        .map(|k| &all[(start + k) % all.len()])
                        .find(|p| leaf_kind(at_path(&v, p)) == 0)
                        .cloned();
                    if let Some(p) = found {
                        *at_mut(&mut v, &p) = hostile_number(b);
                    }
                }
                // A huge string, in a string or as a key's value.
                6 => {
                    let n = 100_000 + at(900_000, b);
                    *at_mut(&mut v, path) = Value::String("x".repeat(n));
                }
                // An empty array or object.
                7 => {
                    *at_mut(&mut v, path) = if b.is_multiple_of(2) {
                        Value::Array(Vec::new())
                    } else {
                        Value::Object(serde_json::Map::new())
                    };
                }
                // A type swapped.
                8 => {
                    *at_mut(&mut v, path) = match b % 6 {
                        0 => Value::Null,
                        1 => Value::Bool(true),
                        2 => Value::String("1".to_owned()),
                        3 => Value::Number(1.into()),
                        4 => Value::Array(vec![Value::Null]),
                        _ => serde_json::json!({"x": 1}),
                    };
                }
                // A field nobody knows, in an object.
                11 => {
                    let start = at(all.len(), a);
                    let found = (0..all.len())
                        .map(|k| &all[(start + k) % all.len()])
                        .find(|p| at_path(&v, p).is_object())
                        .cloned();
                    let into = at_mut(&mut v, &found.unwrap_or_default());
                    if let Some(into) = into.as_object_mut() {
                        let own = [
                            Value::Null,
                            hostile_number(b),
                            serde_json::json!({"a": [1, 2]}),
                        ];
                        into.insert(format!("later{}", b % 5), own[at(3, c)].clone());
                    }
                }
                // A list grown: the same elements again, some or thousands of times.
                12 => {
                    let start = at(all.len(), a);
                    let found = (0..all.len())
                        .map(|k| &all[(start + k) % all.len()])
                        .find(|p| {
                            let list = at_path(&v, p).as_array().map(Vec::len);
                            list.is_some_and(|n| n > 0)
                        })
                        .cloned();
                    let list = found.and_then(|p| at_mut(&mut v, &p).as_array_mut());
                    if let Some(list) = list {
                        let own = list.clone();
                        let times = [1, 2, 3000][at(3, b)];
                        list.extend(std::iter::repeat_n(own, times).flatten());
                    }
                }
                // A number in the place of another of the file: an id of something else.
                13 | 14 => {
                    let numbers: Vec<&Vec<String>> = all
                        .iter()
                        .filter(|p| leaf_kind(at_path(&v, p)) == 0)
                        .collect();
                    let [from, to] = [a, b].map(|k| numbers[at(numbers.len(), k)]);
                    let number = at_mut(&mut v, from).clone();
                    *at_mut(&mut v, to) = number;
                }
                // Another schema, or a header broken.
                _ => {
                    let key = ["schema", "format", "body"][at(3, c)];
                    v[key] = match b % 7 {
                        0 => Value::Number(0.into()),
                        1 => Value::Number(2.into()),
                        2 => Value::Number(4_294_967_295_u64.into()),
                        3 => Value::Number((-1_i64).into()),
                        4 => Value::String("1".to_owned()),
                        5 => hostile_number(b >> 8),
                        _ => Value::Null,
                    };
                }
            }
            serde_json::to_string_pretty(&v).expect("serializes")
        }
    }
}
