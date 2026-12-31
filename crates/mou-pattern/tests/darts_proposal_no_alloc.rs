//! What the proposal of a dart allocates (M3-T38; CONTRIBUTING.md: no allocation
//! in the frame loop; plan M2, deviation 8: `faer` may allocate in the
//! frames in which a piece changes).
//!
//! A proposer that has already proposed for a piece as large:
//!
//! - **the start** (the copy of the piece, the middle of the fabric that
//!   pulls, the shortest paths, the candidates and their chains): nothing;
//! - **the search**, a few units at a time: nothing of ours. Every
//!   candidate is a piece with new triangles, and `faer` allocates to
//!   analyse the matrices of each: the conformal one and the rigid one at
//!   its start, the one of the settling at its first unit, for the
//!   candidates that get that far. Those blocks are counted and pinned from
//!   above, as `flatten_job_no_alloc.rs` of `mou-core` pins them for a
//!   piece, and they are the same from one search to the next: nothing
//!   grows;
//! - **a new proposer** allocates nothing until it is started.
//!
//! A test binary of its own with a single test: dhat's global allocator
//! counts every block allocated by the process, so nothing else may run
//! concurrently.

#[path = "../../../tests/alloc/alone.rs"]
mod alone;
mod flatten_common;

use std::f64::consts::TAU;

use flatten_common::{polar, with_arcs};
use glam::DVec3;
use mou_mesh::Topology;
use mou_pattern::darts::{DartInput, DartProposer, DartStage};
use mou_pattern::flatten::FlattenJob;

fn blocks() -> u64 {
    dhat::HeapStats::get().total_blocks
}

/// What checking the invariants of `topo` allocates: the topology does it
/// after every rebuild when debug assertions are on, and only then.
fn check_blocks(topo: &Topology) -> u64 {
    if !cfg!(debug_assertions) {
        return 0;
    }
    let before = blocks();
    assert_eq!(topo.check_invariants(), Ok(()));
    blocks() - before
}

/// Most blocks `faer` allocates to analyse the two matrices a flattening
/// starts with, and the one of its settling. Measured: 14 and 7
/// (`flatten_job_no_alloc.rs` of `mou-core` has the same bounds).
const ANALYSIS_BLOCKS: u64 = 24;
const SETTLING_BLOCKS: u64 = 12;

fn main() {
    alone::run(a_proposal_allocates_only_inside_faer);
}

fn a_proposal_allocates_only_inside_faer() {
    let _profiler = dhat::Profiler::builder().testing().build();

    let before = blocks();
    let mut proposer = DartProposer::new();
    assert_eq!(blocks() - before, 0, "a new proposer");

    // A cone with its tip, 12 rings of 24 sectors: 552 triangles, a rim in
    // four stretches.
    let (half, rings, sectors) = (1.0f64, 12u32, 24u32);
    let sample = polar(rings, sectors, true, 0, |r, s| {
        let around = TAU * (s % f64::from(sectors)) / f64::from(sectors);
        10.0 * r
            * DVec3::new(
                half.sin() * around.cos(),
                half.sin() * around.sin(),
                -half.cos(),
            )
    });
    let mesh = sample.mesh();
    let corners: Vec<DVec3> = mesh
        .rim
        .iter()
        .step_by(mesh.rim.len() / 4)
        .map(|&v| sample.pos[v as usize])
        .collect();
    let mesh = with_arcs(mesh, &sample.pos, &corners);
    let mut job = FlattenJob::new();
    assert_eq!(job.start(&mesh, &sample.pos, None), Ok(()));
    assert!(job.advance(u32::MAX));
    let flat = job.flat().clone();
    let input = DartInput {
        mesh: &mesh,
        pos: &sample.pos,
        flat: &flat,
        straight: &[],
        barred: &[],
        opened: false,
    };

    // Warm-up: the buffers grow.
    let before = blocks();
    assert_eq!(proposer.start(&input), Ok(()));
    assert!(proposer.advance(u32::MAX));
    let expected = *proposer.best().expect("a dart");
    println!("the first proposal: {} blocks", blocks() - before);

    // The topology is checked once at the start and once per slit, in
    // debug builds; a slit piece has a few vertices more than the piece,
    // and the check allocates as many blocks.
    let check = check_blocks(&mesh.topo);
    let mut counts = Vec::new();
    for steps in [u32::MAX, 5, 1] {
        let before = blocks();
        assert_eq!(proposer.start(&input), Ok(()));
        let started = blocks() - before;
        assert_eq!(started, check, "the start, {steps} at a time");

        let before = blocks();
        while !proposer.advance(steps) {}
        let searched = blocks() - before;
        assert_eq!(proposer.best(), Some(&expected));

        let tried = |stage: DartStage| {
            let candidates = proposer.candidates().iter();
            candidates.filter(|c| c.stage == stage).count() as u64
        };
        let (previews, patterns) = (tried(DartStage::Preview), tried(DartStage::Pattern));
        assert!(previews >= 4 && patterns == 2, "{previews} {patterns}");
        // Every candidate is slit once for its preview, and those that are
        // confirmed once more.
        let slits = previews + 2 * patterns;
        let inside_faer = searched - slits * check;
        println!(
            "{steps} at a time: {inside_faer} blocks inside faer for {slits} flattenings, \
             {patterns} of them settled"
        );
        assert!(
            inside_faer <= slits * ANALYSIS_BLOCKS + patterns * SETTLING_BLOCKS,
            "{inside_faer} blocks"
        );
        assert!(inside_faer >= slits, "faer analyses every piece");
        counts.push(inside_faer);
    }
    // The same from one search to the next: nothing of ours grows.
    assert!(counts.iter().all(|&count| count == counts[0]), "{counts:?}");
}
