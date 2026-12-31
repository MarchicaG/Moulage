//! What the loops of free border, their classes and the packing of their tapes allocate when
//! they are made again (M4-T06b; CONTRIBUTING.md: reused buffers): with buffers that have already
//! held the garment, nothing. Also when two garments alternate in the same buffers.
//!
//! A test binary of its own with a single test: dhat's global allocator counts every block
//! allocated by the process, so nothing else may run concurrently.

#[path = "../../../tests/alloc/alone.rs"]
mod alone;
#[allow(dead_code)]
mod loops_common;
#[allow(dead_code)]
mod mesh_common;

use loops_common::{
    BOTTOM, LEFT, Made, RIGHT, STEP_MM, dart, dress, hung, inputs, join, panel, rect, twin,
    worn_meshes,
};
use mou_pattern::outline::CentreKind;
use mou_sim::color::{ColorOrder, ROUNDS_NONE};
use mou_sim::pack::{Garment, Metric, PackInput, PackPiece, PackWorkspace, Positions, pack_taped};
use mou_sim::sew::{LoopClass, Loops, loops};

fn blocks() -> u64 {
    dhat::HeapStats::get().total_blocks
}

fn main() {
    alone::run(loops_and_tapes_made_again_allocate_nothing);
}

fn loops_and_tapes_made_again_allocate_nothing() {
    let _profiler = dhat::Profiler::builder().testing().build();

    // Half a skirt in two panels cut twice, with a dart, a gathered hem, the centre front
    // sewn and the centre back left open; and a small tube.
    let big = [
        Made::new(panel(0.0, 300.0, 400.0, 380.0, true))
            .centre(LEFT, CentreKind::Seam)
            .gathered(BOTTOM, 1.5)
            .copied(),
        Made::new(rect(300.0, 0.0, 300.0, 380.0))
            .centre(RIGHT, CentreKind::Open)
            .copied(),
    ];
    let big_seams = [join((0, RIGHT), (1, LEFT)), twin(0, LEFT), dart(0)];
    let small = [Made::new(rect(0.0, 0.0, 200.0, 150.0))];
    let small_seams = [join((0, RIGHT), (0, LEFT))];

    let garments = [
        (&big[..], dress(&big, &big_seams, STEP_MM)),
        (&small[..], dress(&small, &small_seams, STEP_MM)),
    ];
    let pieces: Vec<_> = garments.iter().map(|(made, _)| inputs(made)).collect();
    let worn: Vec<_> = garments
        .iter()
        .map(|(made, dressed)| worn_meshes(made, &dressed.meshes))
        .collect();
    let poses: Vec<_> = worn.iter().map(|worn| hung(worn)).collect();
    let packs: Vec<Vec<PackPiece<'_>>> = worn
        .iter()
        .map(|worn| {
            worn.iter()
                .map(|mesh| PackPiece { mesh, piece: 0 })
                .collect()
        })
        .collect();

    let mut found = Loops::new();
    let mut ws = PackWorkspace::new();
    let mut garment = Garment::new();
    let mut first: Vec<(Loops, Garment)> = Vec::new();
    // The first round grows the buffers.
    for round in 0..4 {
        let before = blocks();
        for (k, (_, dressed)) in garments.iter().enumerate() {
            loops(&pieces[k], &dressed.meshes, &dressed.sewing, &mut found);
            found.classify(&poses[k]);
            let input = PackInput {
                pieces: &packs[k],
                positions: Positions::Xyz(&poses[k]),
                metric0: Metric::Paper,
                links: &dressed.sewing.links,
                tri_order: ColorOrder::Ascending,
                tri_rounds: ROUNDS_NONE,
            };
            pack_taped(&input, &found, &mut ws, &mut garment).expect("a garment");
            if round == 0 {
                first.push((found.clone(), garment.clone()));
            } else {
                assert!(found == first[k].0, "garment {k}, round {round}: the loops");
                assert!(
                    garment == first[k].1,
                    "garment {k}, round {round}: the bytes"
                );
            }
        }
        if round > 0 {
            assert_eq!(blocks() - before, 0, "round {round} allocated");
        }
    }
    // The garments of the name: a waist that weighs and a hem on its cord; a tube with one
    // high rim.
    assert_eq!(
        first[0].0.class,
        [LoopClass::Cord, LoopClass::High],
        "{:?}",
        first[0].0.cosine
    );
    assert_eq!((first[0].1.bands.len(), first[1].1.bands.len()), (2, 1));
    assert!(first[0].0.jumps(0) == 4 && first[0].0.jumps(1) == 6);
}
