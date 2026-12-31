//! What the girths a garment has to get past allocate (M8-T01; CONTRIBUTING.md: no
//! allocation in the frame loop): nothing, once the workspace has been used with
//! the body, at any of the nine sizes.
//!
//! A test binary of its own with a single test: dhat's global allocator counts every
//! block allocated by the process, so nothing else may run concurrently.

#![cfg(feature = "body")]

#[path = "../../../tests/alloc/alone.rs"]
mod alone;

use glam::Vec3A;
use mou_mesh::body::{
    BodyAsset, Fitter, MorphWeights, PassageWorkspace, SIZES_IT, TrunkGirths, apply_morph,
    passage_girths,
};

/// The asset under version control.
const ASSET: &[u8] = include_bytes!("../../../assets/body/female-v1.moubody");

fn blocks() -> u64 {
    dhat::HeapStats::get().total_blocks
}

fn main() {
    alone::run(the_girths_do_not_allocate_at_steady_state);
}

fn the_girths_do_not_allocate_at_steady_state() {
    let _profiler = dhat::Profiler::builder().testing().build();
    let asset = BodyAsset::decode(ASSET).expect("the versioned asset decodes");
    let mut fitter = Fitter::new(&asset);
    let skins: Vec<Vec<Vec3A>> = SIZES_IT
        .iter()
        .map(|row| {
            let mut weights = MorphWeights::zero();
            fitter.fit(&row.measurements(), &mut weights);
            let mut skin = vec![Vec3A::ZERO; asset.neutral.len()];
            apply_morph(&asset, &weights, &mut skin);
            skin
        })
        .collect();

    let mut ws = PassageWorkspace::default();
    let before = blocks();
    passage_girths(&asset, &skins[0], &mut ws);
    // Guard: the counter counts.
    assert!(blocks() > before, "the first use allocates");

    let before = blocks();
    let mut feet = 0.0;
    for skin in skins.iter().chain(skins.iter().rev()) {
        feet += passage_girths(&asset, skin, &mut ws).foot.body_mm;
    }
    let allocated = blocks() - before;
    assert!(feet > 1000.0, "{feet}");
    assert_eq!(allocated, 0, "the girths allocated {allocated} blocks");

    // The tapes of the trunk: as many as the tallest of the bodies has.
    let mut trunk = TrunkGirths::default();
    let measure_all = |trunk: &mut TrunkGirths, ws: &mut PassageWorkspace| {
        let mut heights = 0.0;
        for skin in &skins {
            trunk.measure(&asset, skin, ws);
            heights += trunk.below(1000.0).map(|(_, tape)| tape).sum::<f64>();
        }
        heights
    };
    let first = measure_all(&mut trunk, &mut ws);
    let before = blocks();
    let again = measure_all(&mut trunk, &mut ws);
    let allocated = blocks() - before;
    assert!(first > 1000.0 && again.to_bits() == first.to_bits());
    assert_eq!(allocated, 0, "the trunk allocated {allocated} blocks");
}
