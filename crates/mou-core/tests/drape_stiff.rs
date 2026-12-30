//! The garment bends as it is made (M8, "rigidezza", D175): what `scene::drape` packs.
//!
//! - how stiff a vertex is (`scene::trim::stiffness`): the cloth alone far from everything,
//!   the count of layers on a seam, a hem, an edge and a zip, less and less away from them;
//! - the dress worn has a hinge across every seam edge that starts closed, the stiffest
//!   along its zip, and the hinges of its pieces are those of before but for their factor;
//! - a zip moved along the garment changes only how stiff the hinges are: the garment keeps
//!   its revision (it is not posed again), wakes, and the hinges go on the GPU by themselves.

#![allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]

#[allow(dead_code)]
#[path = "common/sim_garment.rs"]
mod sim_garment;

use mou_core::scene::drape::DRAPE_STIFF;
use mou_core::scene::trim::{
    EDGE, EDGE_TIMES, HEM, HEM_TIMES, REACH_MM, SEAM_A, SEAM_B, SEAM_MM, SEAM_TIMES, TrimVertex,
    ZIP_TIMES, stiffness,
};
use mou_core::scene::worn_zip::ZIP_REACH_MM;
use mou_core::scene::{DrapeInput, DrapeScene, DrapeStatus};
use mou_core::{Closure, ClosureFrom, ClosureKind, Command, CurveId, Edit, Engine};
use mou_sim::mesh::STEP_MM;
use mou_sim::pack::Garment;
use proptest::prelude::*;
use sim_garment::garment;

const ABITO: &str = include_str!("../../../tests/golden/abito/project.json");
const PANTALONI: &str = include_str!("../../../tests/golden/pantaloni/project.json");

const STEP: f32 = STEP_MM as f32;

/// A vertex at `d` mm from a line of `channel`, its place along it `along`.
fn at(channel: usize, d: f32, along: f32) -> TrimVertex {
    let mut trim = TrimVertex::default();
    trim[0][channel] = REACH_MM - d;
    trim[1][channel] = along;
    trim
}

#[test]
fn a_vertex_is_as_stiff_as_the_layers_it_stands_for() {
    let none = TrimVertex::default();
    assert_eq!(stiffness(&none, 0.0, STEP), 1.0, "the cloth alone");
    // On the line the half step the vertex stands for is all inside the strip.
    assert_eq!(stiffness(&at(SEAM_A, 0.0, 5.0), 0.0, STEP), SEAM_TIMES);
    assert_eq!(stiffness(&at(SEAM_B, 0.0, 5.0), 0.0, STEP), SEAM_TIMES);
    assert_eq!(stiffness(&at(HEM, 0.0, 5.0), 0.0, STEP), HEM_TIMES);
    assert_eq!(stiffness(&at(EDGE, 0.0, 5.0), 0.0, STEP), EDGE_TIMES);
    assert_eq!(stiffness(&none, ZIP_REACH_MM, STEP), ZIP_TIMES);
    // An edge that is in the channel of the hems and is not one is an edge.
    assert_eq!(stiffness(&at(HEM, 0.0, -5.0), 0.0, STEP), EDGE_TIMES);
    // The stiffest of what is there: a zip along a seam.
    assert_eq!(
        stiffness(&at(SEAM_A, 0.0, 5.0), ZIP_REACH_MM, STEP),
        ZIP_TIMES
    );
    // One step away a third of the vertex is still in an allowance of 10 mm, by 15: from
    // 7.5 to 10 of 7.5 to 22.5.
    let one_step = stiffness(&at(SEAM_A, STEP, 5.0), 0.0, STEP);
    let want = 1.0 + (SEAM_TIMES - 1.0) * (SEAM_MM - 0.5 * STEP) / STEP;
    assert!((one_step - want).abs() < 1e-6, "{one_step} for {want}");
    // Past the strip and half a step, the cloth alone.
    assert_eq!(
        stiffness(&at(SEAM_A, SEAM_MM + 0.5 * STEP, 5.0), 0.0, STEP),
        1.0
    );
}

proptest! {
    /// Wherever the vertex is: at least the cloth alone, at most the stiffest strip, and
    /// never stiffer farther from a line.
    #[test]
    fn stiffness_is_between_the_cloth_and_the_stiffest_strip_and_falls_with_the_distance(
        channel in 0..4_usize,
        d in 0.0..REACH_MM,
        more in 0.0..30.0_f32,
        along in -50.0..500.0_f32,
        zip in 0.0..ZIP_REACH_MM,
    ) {
        let most = SEAM_TIMES.max(HEM_TIMES).max(EDGE_TIMES).max(ZIP_TIMES);
        let here = stiffness(&at(channel, d, along), zip, STEP);
        prop_assert!((1.0..=most).contains(&here), "{}", here);
        let farther = stiffness(&at(channel, (d + more).min(REACH_MM), along), zip, STEP);
        prop_assert!(farther <= here, "{} at {} mm, {} at {} more", here, d, farther, more);
        let off_the_zip = stiffness(&at(channel, d, along), 0.0, STEP);
        prop_assert!(off_the_zip <= here);
    }
}

fn zip(engine: &mut Engine, curve: CurveId, closure: Option<(ClosureFrom, Option<f64>)>) {
    engine.submit(Command::Edit {
        edit: Edit::SetClosure {
            curve,
            closure: closure.map(|(from, mm)| Closure {
                from,
                mm,
                kind: ClosureKind::Zip,
            }),
        },
        gesture: None,
    });
    engine.settle();
}

fn update(scene: &mut DrapeScene, engine: &Engine) {
    scene.update(&DrapeInput {
        body: &engine.scene().body,
        pattern: &engine.scene().pattern,
        on: true,
        curves_done: true,
        clock: None,
        hold: false,
    });
    assert_eq!(scene.status(), DrapeStatus::Ready);
}

/// The piece of a vertex of `garment`.
fn piece_of(garment: &Garment, v: u32) -> usize {
    garment.vertex_base.partition_point(|&base| base <= v) - 1
}

/// The largest of the weights of a hinge: it goes with the square root of its factor.
fn largest_weight(garment: &Garment, hinge: usize) -> f32 {
    garment.hinges[hinge]
        .k
        .iter()
        .fold(0.0_f32, |m, k| m.max(k.abs()))
}

#[test]
fn the_dress_has_a_hinge_across_its_seams_and_the_stiffest_along_its_zip() {
    const { assert!(DRAPE_STIFF, "the product bends as it is made") };
    let engine = garment(ABITO, 44);
    let mut scene = DrapeScene::new();
    update(&mut scene, &engine);
    let garment = scene.garment().expect("the dress worn");
    let (trim, zips) = (scene.trim(), scene.zips());
    assert!(!zips.vertices.is_empty(), "the dress has its zip");

    // The hinges across the seams come after those of the pieces: from the first one
    // between two pieces on (the legs of a dart are two borders of one piece).
    let first = (0..garment.hinges.len())
        .find(|&h| {
            let v = garment.hinges[h].v;
            piece_of(garment, v[2]) != piece_of(garment, v[3])
        })
        .expect("a hinge between two pieces");
    let across: Vec<usize> = (first..garment.hinges.len()).collect();
    let pairs = scene.sewing().pairs as usize;
    println!(
        "{} hinges, {} across a seam, {pairs} seam pairs",
        garment.hinges.len(),
        across.len(),
    );
    // Two for every edge of a seam, one on each side. Most seams of the dress start closed (the
    // legs of its darts start apart): more than one for a pair, and fewer than two, a line of edges
    // having an end more than edges.
    assert!(
        (pairs..2 * pairs).contains(&across.len()),
        "{} for {pairs}",
        across.len()
    );
    for &h in &across {
        let hinge = garment.hinges[h];
        let sum: f32 = hinge.k.iter().sum();
        assert!(sum.abs() <= 1e-5 * largest_weight(garment, h), "{hinge:?}");
        // On a seam both ends are on the border of their piece.
        for v in &hinge.v[..2] {
            let near = trim[*v as usize][0];
            assert!(
                near[SEAM_A].max(near[SEAM_B]) > REACH_MM - 0.5,
                "{hinge:?}: {near:?}"
            );
        }
    }

    // Along the zip the hinges across the seam are the stiffest of the garment.
    let on_zip = |v: u32| {
        let z = zips.vertices[v as usize];
        z[0] > ZIP_REACH_MM - 0.5 && z[1] >= 0.0 && z[2] >= 0.0
    };
    let (zipped, sewn): (Vec<usize>, Vec<usize>) = across.iter().partition(|&&h| {
        let v = garment.hinges[h].v;
        on_zip(v[0]) && on_zip(v[1])
    });
    assert!(
        zipped.len() > 20 && sewn.len() > 100,
        "{} and {}",
        zipped.len(),
        sewn.len()
    );
    let mean = |hinges: &[usize]| {
        hinges
            .iter()
            .map(|&h| largest_weight(garment, h))
            .sum::<f32>()
            / hinges.len() as f32
    };
    // Weights go with the square root of the factor: thirty against two.
    let ratio = mean(&zipped) / mean(&sewn);
    let want = (ZIP_TIMES / SEAM_TIMES).sqrt();
    println!(
        "the weights along the zip are {ratio:.2} times those of the seams, {want:.2} by the factors"
    );
    assert!(
        (0.7 * want..1.3 * want).contains(&ratio),
        "{ratio} for {want}"
    );
}

/// A zip moved to another seam of the trousers: the same garment, stiff elsewhere. It keeps
/// its revision (nothing is posed again), it wakes, and what changed is only the weights of
/// its hinges; taken back, the hinges are those of before to the bit.
#[test]
fn a_zip_moved_changes_only_how_stiff_the_hinges_are() {
    let mut engine = garment(PANTALONI, 44);
    let mut scene = DrapeScene::new();
    update(&mut scene, &engine);
    let first = scene.garment().expect("worn").clone();
    let (revision, stiff, wakes) = (scene.revision(), scene.stiff_revision(), scene.wakes());

    // The same inputs again: nothing moves.
    scene.request_pose();
    update(&mut scene, &engine);
    assert_eq!(scene.revision(), revision + 1, "posed again when asked");
    assert_eq!(scene.stiff_revision(), stiff);
    let revision = scene.revision();

    zip(
        &mut engine,
        CurveId::CENTRE_FRONT,
        Some((ClosureFrom::Start, Some(160.0))),
    );
    update(&mut scene, &engine);
    assert_eq!(scene.revision(), revision, "the garment is not posed again");
    assert_eq!(scene.stiff_revision(), stiff + 1);
    assert_eq!(scene.wakes(), wakes + 1, "it moves again from where it is");
    let moved = scene.garment().expect("worn").clone();
    assert_ne!(moved.hinges, first.hinges, "stiff down the front now");
    assert!(moved.same_but_stiffness(&first));
    assert_eq!(moved.positions, first.positions);
    // As a scene that never saw the zip at the back.
    let mut fresh = DrapeScene::new();
    update(&mut fresh, &engine);
    assert_eq!(fresh.garment().expect("worn").hinges, moved.hinges);

    zip(&mut engine, CurveId::CENTRE_FRONT, None);
    update(&mut scene, &engine);
    assert_eq!(scene.revision(), revision);
    assert_eq!(scene.stiff_revision(), stiff + 2);
    assert_eq!(scene.garment().expect("worn").hinges, first.hinges);
}
