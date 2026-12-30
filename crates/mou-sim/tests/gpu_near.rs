//! The lists of the contact of cloth on cloth made on the GPU (AC-T05) against the oracle
//! on the CPU (`mou_sim::touch::refresh_tuned` with `TouchTuning::GPU`), which is their
//! specification: on the scenes of the plan the rows of the vertices and those of the
//! edges are the same entries with the same sides, from the same rows of before; the same
//! bytes at every run; the same rows whatever the size of the table; and a row too short
//! for what is near keeps the nearest.
//!
//! That is with the lists that round as the CPU does (`Touch::exact`). The lists of the
//! product (`Touch::new`) round as the backend does, which is cheaper: they are held to
//! the same bytes at every run and with every table, and to the oracle but for the pairs
//! whose distance is a rounding away from another's or from a threshold
//! ([`ROWS_PER_CENT`], [`SETS_PER_CENT`]).
//!
//! Without a GPU adapter the tests print a warning and pass, unless `MOU_REQUIRE_GPU=1`.
#![cfg(all(feature = "gpu", not(target_arch = "wasm32")))]
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::float_cmp
)]

mod cpu_common;
mod gpu_common;
mod touch_common;
#[path = "gpu_common/touching.rs"]
mod touching;

use std::sync::OnceLock;

use gpu_common::{Gpu, gpu_or_skip};
use mou_sim::gpu::touch::{TOUCH_MOVED_MM, Touch, TouchCounts};
use mou_sim::touch::{TOUCH_BACK, TOUCH_NONE, TOUCH_SLOTS};
use touching::{block_of, cases, edge_rows, garment_of, on_gpu, upload};

/// The device and the contact whose lists round as the oracle does.
fn gpu() -> Option<&'static (Gpu, Touch)> {
    static GPU: OnceLock<Option<(Gpu, Touch)>> = OnceLock::new();
    GPU.get_or_init(|| {
        let gpu = gpu_or_skip()?;
        let touch = Touch::exact(&gpu.device);
        Some((gpu, touch))
    })
    .as_ref()
}

/// The contact of the product, whose lists round as the backend does.
fn product(gpu: &Gpu) -> &'static Touch {
    static TOUCH: OnceLock<Touch> = OnceLock::new();
    TOUCH.get_or_init(|| Touch::new(&gpu.device))
}

/// Rows of the product's lists that may differ from the oracle's, in a hundred: the same
/// entries in another order where two distances are equal but for their rounding (on a
/// lattice many are), which changes nothing of the contact. Measured on Metal: 23 at most
/// (72 rows of the 316 of the edges of the fold in U), none of the vertices but 2 of 36 on
/// the ridges.
const ROWS_PER_CENT: usize = 30;

/// Of those, rows that may hold another set of entries or of sides: a pair a rounding away
/// from the reach, from the keep or from the last place of a full row, or side by side.
/// Measured on Metal: 1.9 at most (6 rows of those 316), none of the vertices. The
/// positions after ten substeps are as far from the oracle's as with its lists
/// (`tests/gpu_touch.rs`).
const SETS_PER_CENT: usize = 3;

/// How two lists differ: rows that are not the same entries in the same order, and of
/// those the ones that are not even the same set of entries with the same sides.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Differences {
    rows: usize,
    sets: usize,
}

fn differences(a: &[u32], b: &[u32]) -> Differences {
    assert_eq!(a.len(), b.len());
    let mut out = Differences::default();
    for (x, y) in a.chunks(TOUCH_SLOTS).zip(b.chunks(TOUCH_SLOTS)) {
        if x != y {
            out.rows += 1;
            let (mut x, mut y) = (x.to_vec(), y.to_vec());
            x.sort_unstable();
            y.sort_unstable();
            out.sets += usize::from(x != y);
        }
    }
    out
}

/// On every scene of the plan the refresh of the GPU gives the rows of the oracle, entry
/// for entry and side for side: from empty lists, and from the lists the oracle had after
/// its run, whose sides are those the contact remembered.
#[test]
fn the_rows_are_those_of_the_oracle() {
    let Some((gpu, touch)) = gpu() else { return };
    for mut case in cases() {
        let (set, touch_set) = on_gpu(gpu, &case, None);
        let bindings = touch_set.bind(gpu, touch, &set);
        let old = (case.rig.near.rows().to_vec(), edge_rows(&case.rig));

        // From the lists of the run.
        touch_set.set_lists(gpu, &old.0, &old.1);
        touch_set.run(gpu, touch, &bindings, true);
        let (near, edge_near) = touch_set.lists(gpu);
        let state = case.state.clone();
        case.rig.refresh(&state);
        let want = (case.rig.near.rows().to_vec(), edge_rows(&case.rig));
        let entries = |rows: &[u32]| rows.iter().filter(|&&e| e != TOUCH_NONE).count();
        let behind = |rows: &[u32]| {
            rows.iter()
                .filter(|&&e| e != TOUCH_NONE && e & TOUCH_BACK != 0)
                .count()
        };
        let (vertices, edges) = (
            differences(&near, &want.0),
            differences(&edge_near, &want.1),
        );
        println!(
            "{}: {} entries of vertices ({} behind), {} of edges ({} behind); \
             rows that differ: {vertices:?}, {edges:?}",
            case.name,
            entries(&want.0),
            behind(&want.0),
            entries(&want.1),
            behind(&want.1),
        );
        assert!(entries(&want.0) > 0, "{}: nothing is near", case.name);
        assert!(entries(&want.1) > 0, "{}: no edge is near", case.name);
        assert_eq!(vertices, Differences::default(), "{}: vertices", case.name);
        assert_eq!(edges, Differences::default(), "{}: edges", case.name);

        // From empty lists: every side is the one of now.
        touch_set.clear(gpu, &set);
        touch_set.run(gpu, touch, &bindings, true);
        let (near, edge_near) = touch_set.lists(gpu);
        case.rig.near.clear();
        case.rig.refresh(&state);
        assert_eq!(
            differences(&near, case.rig.near.rows()),
            Differences::default(),
            "{}: vertices from empty lists",
            case.name
        );
        assert_eq!(
            differences(&edge_near, &edge_rows(&case.rig)),
            Differences::default(),
            "{}: edges from empty lists",
            case.name
        );
    }
}

/// The lists of the product against the oracle: the rows that differ are few, and fewer
/// those that hold other entries or other sides.
#[test]
fn the_rows_of_the_product_are_the_oracle_s_but_for_ties() {
    let Some((gpu, _)) = gpu() else { return };
    let touch = product(gpu);
    for mut case in cases() {
        let (set, touch_set) = on_gpu(gpu, &case, None);
        let bindings = touch_set.bind(gpu, touch, &set);
        let old = (case.rig.near.rows().to_vec(), edge_rows(&case.rig));
        touch_set.set_lists(gpu, &old.0, &old.1);
        touch_set.run(gpu, touch, &bindings, true);
        let (near, edge_near) = touch_set.lists(gpu);
        let state = case.state.clone();
        case.rig.refresh(&state);
        let want = (case.rig.near.rows().to_vec(), edge_rows(&case.rig));
        for (what, got, want) in [("vertices", &near, &want.0), ("edges", &edge_near, &want.1)] {
            let rows = got.len() / TOUCH_SLOTS;
            let d = differences(got, want);
            println!(
                "{}, product: {what}: {} rows of {rows} differ, {} in their set",
                case.name, d.rows, d.sets
            );
            assert!(
                100 * d.rows <= ROWS_PER_CENT * rows && 100 * d.sets <= SETS_PER_CENT * rows,
                "{}: {what}: {d:?} of {rows} rows",
                case.name
            );
        }
    }
}

/// Ten refreshes from the same lists give the same bytes, whatever order the invocations
/// filled the buckets in; and so does a table of two buckets a section, where every
/// bucket holds many cells, and one eight times the usual. With the lists of the product
/// and with those that round as the oracle.
#[test]
fn the_rows_do_not_depend_on_the_run_nor_on_the_table() {
    let Some((gpu, exact)) = gpu() else { return };
    for (case, touch) in cases()
        .into_iter()
        .zip(std::iter::repeat(product(gpu)))
        .chain(cases().into_iter().zip(std::iter::repeat(exact)))
    {
        let old = (case.rig.near.rows().to_vec(), edge_rows(&case.rig));
        let mut first: Option<(Vec<u32>, Vec<u32>)> = None;
        let usual = TouchCounts::of(&garment_of(&case.rig, &case.state))
            .expect("a garment")
            .section;
        for section in [None, Some(2), Some(8 * usual)] {
            let (set, touch_set) = on_gpu(gpu, &case, section);
            let bindings = touch_set.bind(gpu, touch, &set);
            let runs = if section.is_none() { 10 } else { 1 };
            for run in 0..runs {
                touch_set.set_lists(gpu, &old.0, &old.1);
                touch_set.run(gpu, touch, &bindings, true);
                let lists = touch_set.lists(gpu);
                match &first {
                    None => first = Some(lists),
                    Some(first) => assert!(
                        *first == lists,
                        "{}: run {run} with sections of {section:?} differs",
                        case.name
                    ),
                }
            }
        }
    }
}

/// With rows of three entries the three nearest are kept, in order: what the oracle keeps
/// with the same rows.
#[test]
fn a_short_row_keeps_the_nearest() {
    let Some((gpu, touch)) = gpu() else { return };
    for mut case in cases() {
        case.rig.uniforms.slots = 3;
        let (set, touch_set) = on_gpu(gpu, &case, None);
        let bindings = touch_set.bind(gpu, touch, &set);
        touch_set.run(gpu, touch, &bindings, true);
        let (near, edge_near) = touch_set.lists(gpu);
        let state = case.state.clone();
        case.rig.near.clear();
        case.rig.refresh(&state);
        let full = case
            .rig
            .near
            .rows()
            .chunks(TOUCH_SLOTS)
            .filter(|row| row[2] != TOUCH_NONE)
            .count();
        assert!(full > 0, "{}: no row is full", case.name);
        assert!(
            near.chunks(TOUCH_SLOTS).all(|row| row[3] == TOUCH_NONE),
            "{}: a row of more than three",
            case.name
        );
        assert_eq!(
            differences(&near, case.rig.near.rows()),
            Differences::default(),
            "{}: vertices",
            case.name
        );
        assert_eq!(
            differences(&edge_near, &edge_rows(&case.rig)),
            Differences::default(),
            "{}: edges",
            case.name
        );
    }
}

/// A refresh that is asked for only if the garment has moved makes nothing while every
/// vertex is within [`TOUCH_MOVED_MM`] of where the last refresh saw it, and makes the
/// lists of a refresh as soon as one is not; after which it is that position it measures
/// from.
#[test]
fn a_refresh_waits_for_the_garment_to_move() {
    let Some((gpu, touch)) = gpu() else { return };
    for case in cases() {
        let (set, touch_set) = on_gpu(gpu, &case, None);
        let bindings = touch_set.bind(gpu, touch, &set);
        let empty = |what: &str| {
            let (near, edge_near) = touch_set.lists(gpu);
            assert!(
                near.iter().chain(&edge_near).all(|&e| e == TOUCH_NONE),
                "{}: lists made {what}",
                case.name
            );
        };
        // The lists made once: from here the bindings know where the garment is.
        touch_set.run(gpu, touch, &bindings, true);
        touch_set.clear(gpu, &set);
        touch_set.refresh_if_moved(gpu, touch, &bindings);
        empty("with nothing moved");

        // One vertex just short of the margin, then just past it.
        let mut state = case.state.clone();
        let from = state.pos[0];
        state.pos[0].x = from.x + 0.95 * TOUCH_MOVED_MM;
        upload(gpu, &set, &state);
        touch_set.refresh_if_moved(gpu, touch, &bindings);
        empty("with a vertex short of the margin");

        state.pos[0].x = from.x + 1.05 * TOUCH_MOVED_MM;
        upload(gpu, &set, &state);
        touch_set.refresh_if_moved(gpu, touch, &bindings);
        let made = touch_set.lists(gpu);
        touch_set.clear(gpu, &set);
        touch_set.run(gpu, touch, &bindings, true);
        assert!(
            made == touch_set.lists(gpu),
            "{}: the lists of a vertex past the margin are not those of a refresh",
            case.name
        );
        assert!(made.0.iter().any(|&e| e != TOUCH_NONE), "{}", case.name);

        // It measures from there now.
        touch_set.clear(gpu, &set);
        touch_set.refresh_if_moved(gpu, touch, &bindings);
        empty("again with nothing moved");
    }
}

/// Cloth pulled past the slack of the cells: how many of its pairs the lists still have, against
/// lists made with cells so large that nothing is out of them. No garment is pulled as far as this;
/// what is lost is a contact, and the test says how many. Measured on Metal, of a hundred: vertices
/// 99.6, 97.5 and 99.6, edges 99.9, 98.0 and 97.9.
#[test]
fn cloth_stretched_past_the_slack_of_the_cells_keeps_its_pairs() {
    let Some((gpu, _)) = gpu() else { return };
    let touch = product(gpu);
    for pull in [2.0_f32, 2.5, 3.0] {
        let (mut all, mut had) = ([0_usize; 2], [0_usize; 2]);
        for mut case in cases() {
            // Along the cloth and not across it: the layers stay as near as they are.
            for p in &mut case.state.pos {
                p.x *= pull;
                p.z *= pull;
            }
            let (set, touch_set) = on_gpu(gpu, &case, None);
            let bindings = touch_set.bind(gpu, touch, &set);
            let lists = |scale: f32| {
                let mut block = block_of(&case.rig, &touch_set.counts);
                block.cell *= scale;
                block.edge_cell *= scale;
                touch_set.write(gpu, &set, &block);
                touch_set.clear(gpu, &set);
                touch_set.run(gpu, touch, &bindings, true);
                touch_set.lists(gpu)
            };
            let (got, want) = (lists(1.0), lists(8.0));
            for (k, (got, want)) in [(&got.0, &want.0), (&got.1, &want.1)].iter().enumerate() {
                for (got, want) in got.chunks(TOUCH_SLOTS).zip(want.chunks(TOUCH_SLOTS)) {
                    for e in want.iter().filter(|&&e| e != TOUCH_NONE) {
                        all[k] += 1;
                        had[k] += usize::from(got.contains(e));
                    }
                }
            }
        }
        for k in 0..2 {
            assert!(
                all[k] > 0 && 100 * had[k] >= 97 * all[k],
                "pulled {pull}: {had:?} of {all:?}"
            );
        }
        println!(
            "pulled {pull}: vertices {} of {}, edges {} of {}",
            had[0], all[0], had[1], all[1]
        );
    }
}
