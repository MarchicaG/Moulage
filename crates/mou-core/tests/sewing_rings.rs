//! The order of the sewing after one gesture on a line (found by a review and by the walks by chance,
//! `walk.rs`): a stroke from the front of a bodice over its sleeve, a node of a dart taken past an armhole,
//! a stroke across a waist. Lines that cross each other waited for one another in a ring, and the order
//! that came of it sewed seams into a sleeve already set in, or a side into a waist already sewn.

#[path = "common/walk.rs"]
#[allow(dead_code)]
mod walk;

use mou_core::CurveId;
use mou_pattern::seams::{SeamStep, SeamTable, sewing_order};
use walk::{Step, Walk};

const SHOULDER: u32 = 1;
const ARMHOLE: u32 = 2;
const SIDE: u32 = 3;
const WAIST: u32 = 4;

/// The steps of `name` after `step`, its hem left out, and the line of each.
fn order(name: &str, step: Option<&Step>) -> (SeamTable, Vec<SeamStep>, Vec<CurveId>) {
    let mut walk = Walk::new(Some(name));
    if let Some(step) = step {
        let done = walk.step(step);
        done.unwrap_or_else(|fault| panic!("{name}, {step:?}: {fault:?}"));
    }
    let table = walk.engine.scene().pattern.seams().clone();
    let mut steps = Vec::new();
    sewing_order(&table, false, &mut steps);
    let line = |s: &SeamStep| CurveId(table.seams[s.seams.start as usize].curve);
    let lines = steps.iter().map(line).collect();
    (table, steps, lines)
}

/// No seam is sewn after a line it stops at.
fn check(what: &str, table: &SeamTable, steps: &[SeamStep]) {
    for (k, late) in steps.iter().enumerate() {
        for early in &steps[..k] {
            assert!(!table.stops_at(late, early), "{what}: {late:?} {early:?}");
        }
    }
}

/// Every seam along `first` is sewn before every one along `then`.
fn comes_before(what: &str, lines: &[CurveId], first: u32, then: u32) {
    let last = lines.iter().rposition(|c| c.0 == first).expect("a seam");
    let next = lines.iter().position(|c| c.0 == then).expect("a seam");
    assert!(last < next, "{what}: {first} after {then} in {lines:?}");
}

#[test]
fn a_seam_is_not_sewn_into_a_line_already_sewn() {
    let stroke = |front, from, to| Step::Stroke(front, from, to);
    let node = |id| Step::Node(id, -29.0, 30.0, false);
    for (name, step) in [
        (
            "corpetto-manica-lunga",
            stroke(true, [489.0, 416.0], [599.0, 390.0]),
        ),
        ("camicetta", node(1)),
        ("camicetta", node(4)),
        ("camicia", stroke(false, [371.0, 462.0], [345.0, 298.0])),
        (
            "abito-chemisier",
            stroke(true, [516.0, 351.0], [452.0, 448.0]),
        ),
    ] {
        let what = format!("{name} {step:?}");
        let (table, steps, lines) = order(name, Some(&step));
        check(&what, &table, &steps);
        if steps.iter().any(|s| s.round) {
            // A stroke that goes over the armhole is sewn before the sleeve is set in, on both.
            for line in [SHOULDER, SIDE].into_iter().chain(12..=14) {
                if lines.contains(&CurveId(line)) {
                    comes_before(&what, &lines, line, ARMHOLE);
                }
            }
        }
        if lines.contains(&CurveId(WAIST)) {
            comes_before(&what, &lines, SIDE, WAIST);
        }
    }
}

#[test]
fn nor_on_the_golden_garments() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/golden");
    let mut seen = 0;
    for dir in std::fs::read_dir(root).expect("the garments") {
        let dir = dir.expect("a garment").path();
        if dir.join("project.json").exists() {
            let name = dir.file_name().expect("a name").to_string_lossy();
            let (table, steps, _) = order(&name, None);
            check(&name, &table, &steps);
            seen += 1;
        }
    }
    assert!(seen >= 19, "{seen}");
}
