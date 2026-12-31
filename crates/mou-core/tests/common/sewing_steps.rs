//! The printed steps, read from the cover of the PDF and compared with the outlines of the pieces, not
//! with what put the steps in order.
//!
//! A seam that ends on another line is sewn before the piece of that line that covers its end: a side
//! of a bodice before the waist. Where two lines cross, one of them is whole before the other: not the
//! centre of the bodice, the waist, then the centre of the skirt.
//!
//! Shared by path by `tests/sewn_as_written.rs` and by the walks (`tests/common/walk.rs`).

#[path = "pdf_read.rs"]
mod pdf_read;

use std::collections::BTreeMap;

use mou_core::{Command, Engine, Paper};
use mou_pattern::seams::{Seam, SeamKind, SeamTable, letters};

/// The instructions, and the texts of the sheets.
pub fn print(engine: &mut Engine) -> (String, Vec<String>) {
    engine.submit(Command::ExportPdf {
        paper: Paper::A4,
        title: None,
        sizes: Box::default(),
    });
    engine.settle();
    let pages = pdf_read::read(&engine.take_export()).pages;
    let is_sheet = |p: &pdf_read::Page| {
        let mut texts = p.texts.iter();
        texts.any(|t| t.contains(" \u{B7} sheet ") || t.contains(" \u{B7} foglio "))
    };
    let (sheets, cover): (Vec<_>, Vec<_>) = pages.into_iter().partition(is_sheet);
    let texts = |pages: Vec<pdf_read::Page>| pages.into_iter().flat_map(|p| p.texts);
    (
        texts(cover).collect::<Vec<_>>().join(" "),
        texts(sheets).collect(),
    )
}

/// The steps, from "1. " on, in the words of the cover; `None` if it has none.
fn steps(said: &str) -> Option<Vec<String>> {
    let heads = [
        "notch to notch, in this order: ",
        "tacca contro tacca, in quest'ordine: ",
    ];
    let mut rest = heads.iter().find_map(|h| said.split_once(h))?.1;
    let mut out = Vec::new();
    rest = rest.strip_prefix("1. ")?;
    for n in 2.. {
        // The number of a step follows a full stop.
        let next = format!(". {n}. ");
        let Some((step, after)) = rest.split_once(&next) else {
            break;
        };
        out.push(step.to_owned());
        rest = after;
    }
    out.push(rest.to_owned());
    Some(out)
}

/// The letters a step sews to each other: "J to J", "J con J".
fn sewn(step: &str) -> Vec<String> {
    let words: Vec<&str> = step
        .split(|c: char| c.is_whitespace() || ".,;:()".contains(c))
        .filter(|w| !w.is_empty())
        .collect();
    let letter = |w: &str| w.len() <= 2 && w.chars().all(|c| c.is_ascii_uppercase());
    let pairs = words.windows(3);
    let pairs = pairs.filter(|w| letter(w[0]) && w[0] == w[2] && ["to", "con"].contains(&w[1]));
    pairs.map(|w| w[0].to_owned()).collect()
}

/// Whether a step says that the seam of this letter is not sewn: "Do not sew D and E: …".
fn left_open(step: &str, letter: &str) -> bool {
    let heads = [
        ("Do not sew ", ": "),
        ("Do not sew ", "."),
        ("Non cucire ", ": "),
        ("Non cucire ", "."),
        ("Il centro ", " non si cuce"),
        ("Non cucire il centro ", " resta"),
    ];
    heads.iter().any(|(head, end)| {
        let said = step.split_once(head).map(|(_, after)| after);
        let said = said.map(|after| after.split_once(end).map_or(after, |(said, _)| said));
        said.is_some_and(|said| {
            let mut words = said.split(|c: char| !c.is_alphanumeric());
            words.any(|w| w == letter)
        })
    })
}

/// The centre, for a line: whatever lines the seams of the pieces with their copies are along.
const CENTRE: u32 = u32::MAX;

/// The line of seam `s`.
fn line(seam: &Seam) -> u32 {
    if seam.sides[1].twin {
        CENTRE
    } else {
        seam.curve
    }
}

/// The line that seam `s` ends on at each of its ends: the one both its pieces go on along, past the
/// corner. `None` at an end where they do not go on along the same one.
fn ends_on(table: &SeamTable, s: usize, edges: &dyn Fn(u32) -> u32) -> [Option<u32>; 2] {
    let seam = &table.seams[s];
    let beyond = |k: usize, end: usize| {
        let side = seam.sides[k];
        let count = edges(side.piece);
        assert!(side.edge < count, "edge {} of {count}", side.edge);
        // The end of the seam, not that of the side.
        let forward = (end == 1) != side.reversed;
        // A dart is sewn before any seam: the next edge is the one past it.
        let mut next = side.edge;
        for _ in 0..count {
            next = if forward {
                (next + 1) % count
            } else {
                (next + count - 1) % count
            };
            let seam = &table.seams[table.seam_of(side.piece as usize, next as usize)? as usize];
            if seam.kind == SeamKind::Join {
                return Some(line(seam));
            }
        }
        None
    };
    [0, 1].map(|end| {
        let [a, b] = [0, 1].map(|k| beyond(k, end));
        a.filter(|a| Some(*a) == b && *a != line(seam))
    })
}

/// The point of the garment each corner of a piece comes to once all is sewn, by the corner at the start
/// of an edge: `points[(piece, edge)]`.
fn points(table: &SeamTable, edges: &dyn Fn(u32) -> u32) -> BTreeMap<(u32, u32), usize> {
    let mut points: BTreeMap<(u32, u32), usize> = BTreeMap::new();
    for side in table.seams.iter().flat_map(|s| s.sides) {
        for edge in 0..edges(side.piece) {
            let new = points.len();
            points.entry((side.piece, edge)).or_insert(new);
        }
    }
    for seam in &table.seams {
        for end in 0..2 {
            let [a, b] = [0, 1].map(|k| points[&corner(seam, k, end, edges)]);
            points
                .values_mut()
                .filter(|p| **p == b)
                .for_each(|p| *p = a);
        }
    }
    points
}

/// The corner of side `k` of a seam that is at the end `end` of it.
fn corner(seam: &Seam, k: usize, end: usize, edges: &dyn Fn(u32) -> u32) -> (u32, u32) {
    let side = seam.sides[k];
    let forward = (end == 1) != side.reversed;
    let edge = (side.edge + u32::from(forward)) % edges(side.piece);
    (side.piece, edge)
}

/// What cannot be done as `at` says, the step of every seam: looked at point by point, where a line
/// ends on another with the seams of both that come there. The rest of the two lines is as it may be,
/// and so are two seams of the same pieces that go on one into the other.
pub fn faults(table: &SeamTable, edges: &dyn Fn(u32) -> u32, at: &[Option<usize>]) -> Vec<String> {
    let name = |s: usize| letters(table.seams[s].label).to_string();
    let joins: Vec<usize> = (0..table.seams.len())
        .filter(|&s| table.seams[s].kind == SeamKind::Join)
        .collect();
    let points = points(table, edges);
    let mut meet: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    // At a point, per line that ends there on another, the seams that do: `(point, line, on which)`.
    let mut ending: BTreeMap<(usize, u32, u32), Vec<usize>> = BTreeMap::new();
    for &s in &joins {
        let seam = &table.seams[s];
        for (end, on) in ends_on(table, s, edges).into_iter().enumerate() {
            let point = points[&corner(seam, 0, end, edges)];
            let here = meet.entry(point).or_default();
            if !here.contains(&s) {
                here.push(s);
            }
            if let Some(on) = on {
                let of = ending.entry((point, line(seam), on)).or_default();
                if !of.contains(&s) {
                    of.push(s);
                }
            }
        }
    }
    let pieces = |s: usize| {
        let mut of = table.seams[s].sides.map(|side| (side.piece, side.twin));
        of.sort_unstable();
        of
    };
    let mut out = Vec::new();
    for (&(point, own_line, on), own) in &ending {
        let here = &meet[&point];
        if let [a, b] = here[..]
            && pieces(a) == pieces(b)
        {
            continue;
        }
        let across = here.iter().copied();
        let across: Vec<usize> = across.filter(|&s| line(&table.seams[s]) == on).collect();
        let steps = |of: &[usize]| -> Vec<(usize, usize)> {
            of.iter().filter_map(|&s| Some((at[s]?, s))).collect()
        };
        let goes_on = own.len() > 1;
        let (own, across) = (steps(own), steps(&across));
        let (Some(last), Some(first)) = (own.iter().max(), across.iter().min()) else {
            continue;
        };
        let whole_before = last.0 < first.0;
        // Where they cross, the other one may be whole first: it ends on this line too, or this one goes on
        // past the point, as the centre between two pieces that the other line joins to a third.
        let crossed = ending.contains_key(&(point, on, own_line)) || goes_on;
        let whole_after = own.iter().map(|o| o.0).min() > across.iter().map(|a| a.0).max();
        let wrong = format!("{} after {}", name(last.1), name(first.1));
        if !(whole_before || crossed && whole_after || out.contains(&wrong)) {
            out.push(wrong);
        }
    }
    out
}

/// How many edges each piece of the seams has.
pub fn edges(engine: &Engine) -> impl Fn(u32) -> u32 + use<> {
    let views = engine.scene().pattern.view().pieces.iter();
    let count: Vec<usize> = views.map(|p| p.edges.len()).collect();
    move |piece| u32::try_from(count[piece as usize]).expect("a count")
}

/// The steps as read: how many, and in which each seam of the table is sewn.
pub struct Written {
    pub steps: usize,
    pub at: Vec<Option<usize>>,
}

/// Reads what [`print()`] gives of the garment of `engine`: every seam in one step, or left open and said
/// to be, its letter on the sheets, and nothing closed that another step needs. If not, what is wrong.
pub fn read(engine: &Engine, said: &str, sheets: &[String]) -> Result<Written, String> {
    let table = engine.scene().pattern.seams();
    let mut at = vec![None; table.seams.len()];
    let joins = (0..at.len()).filter(|&s| table.seams[s].kind == SeamKind::Join);
    let Some(steps) = steps(said) else {
        // One piece and nothing to sew to another.
        return if joins.count() == 0 {
            Ok(Written { steps: 0, at })
        } else {
            Err(format!("no steps in {said}"))
        };
    };
    for (k, step) in steps.iter().enumerate() {
        for letter in sewn(step) {
            if !sheets.contains(&letter) {
                return Err(format!("no {letter} on the sheets"));
            }
            let mut seams = table.seams.iter();
            let Some(s) = seams.position(|s| letters(s.label).to_string() == letter) else {
                continue;
            };
            if at[s].is_some_and(|j| j != k) {
                return Err(format!("{letter} twice: {steps:#?}"));
            }
            at[s] = Some(k);
        }
    }
    for s in joins {
        let letter = letters(table.seams[s].label);
        // One left open for the zip is not sewn: the step says which.
        let open = || steps.iter().any(|step| left_open(step, letter.as_str()));
        if at[s].is_none() && !open() {
            return Err(format!("{letter} in no step: {steps:#?}"));
        }
    }
    let wrong = faults(table, &edges(engine), &at);
    if !wrong.is_empty() {
        return Err(format!("{wrong:?} in {steps:#?}"));
    }
    let steps = steps.len();
    Ok(Written { steps, at })
}
