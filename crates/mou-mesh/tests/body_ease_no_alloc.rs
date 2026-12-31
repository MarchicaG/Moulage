//! What the ease allocates (M3-T30; CONTRIBUTING.md: no allocation in the frame loop): once
//! the field and its workspace have been used with the body, nothing. Neither a frame of
//! the ease slider ([`apply_ease`], [`apply_legs`]), nor the field of another form
//! ([`EaseField::rebuild`]): the nine sizes in turn, the reach of a longer slider, a body
//! that is not one.
//!
//! A test binary of its own with a single test: dhat's global allocator counts every
//! block allocated by the process, so nothing else may run concurrently.

#![cfg(feature = "body")]

#[path = "../../../tests/alloc/alone.rs"]
mod alone;

use glam::Vec3A;
use mou_mesh::Bvh;
use mou_mesh::body::{
    BodyAsset, EASE_MAX_MM, EaseField, EaseWorkspace, Fitter, FormStencil, FormWorkspace,
    LegStencil, LegWorkspace, MorphWeights, SIZES_IT, WaistHold, apply_ease, apply_ease_held,
    apply_form, apply_legs, apply_morph,
};

/// The asset under version control.
const ASSET: &[u8] = include_bytes!("../../../assets/body/female-v1.moubody");

fn blocks() -> u64 {
    dhat::HeapStats::get().total_blocks
}

fn main() {
    alone::run(the_ease_does_not_allocate_at_steady_state);
}

fn the_ease_does_not_allocate_at_steady_state() {
    let _profiler = dhat::Profiler::builder().testing().build();
    let asset = BodyAsset::decode(ASSET).expect("the versioned asset decodes");
    let stencil = FormStencil::new(&asset).expect("the body has a form");
    let mut fitter = Fitter::new(&asset);
    let mut form_ws = FormWorkspace::default();
    let forms: Vec<Vec<Vec3A>> = SIZES_IT
        .iter()
        .map(|row| {
            let mut weights = MorphWeights::zero();
            fitter.fit(&row.measurements(), &mut weights);
            let mut skin = vec![Vec3A::ZERO; asset.neutral.len()];
            apply_morph(&asset, &weights, &mut skin);
            let mut form = vec![Vec3A::ZERO; skin.len()];
            apply_form(&stencil, &skin, 1.0, &mut form_ws, &mut form);
            form
        })
        .collect();
    let broken = vec![Vec3A::NAN; asset.neutral.len()];
    let mut out = vec![Vec3A::ZERO; asset.neutral.len()];

    // The first use sizes the buffers and builds the tree: the smallest size, so that
    // nothing is sized on the body that holds the most vertices back.
    let mut ws = EaseWorkspace::default();
    let mut field = EaseField::new();
    let before = blocks();
    field.rebuild(&asset, &forms[0], &mut ws);
    apply_ease(&field, &forms[0], EASE_MAX_MM, &mut out);
    let legs = LegStencil::new(&asset).expect("the body has legs");
    let mut legs_ws = LegWorkspace::default();
    apply_legs(&legs, 1.0, &mut legs_ws, field.normals(), &mut out);
    // Guard: the counter counts.
    assert!(blocks() > before, "the first use allocates");

    let tree = Bvh::build(&asset.topology, &asset.neutral);
    let before = blocks();
    let mut held = 0;
    for form in forms.iter().chain([&broken]).chain(forms.iter().rev()) {
        // Made ready already: nothing to do.
        assert!(!ws.prepare(&asset, &tree));
        for reach in [EASE_MAX_MM, 35.0] {
            held += field.rebuild_up_to(&asset, form, reach, &mut ws).held;
            // A drag of the slider, up and down.
            for step in (0..=40_u8).chain((0..40).rev()) {
                let mm = reach * f32::from(step) / 40.0;
                held += apply_ease(&field, form, mm, &mut out).held;
                if let Some(hold) = WaistHold::new(&asset, form, 10.0, 0.0) {
                    held += apply_ease_held(&field, form, mm, &hold, &mut out).held;
                }
                apply_legs(&legs, mm / reach, &mut legs_ws, field.normals(), &mut out);
            }
        }
    }
    let allocated = blocks() - before;
    // Guard: the frames measured are frames that hold vertices back.
    assert!(held > 100_000, "{held}");
    assert_eq!(allocated, 0, "the ease allocated {allocated} blocks");
}
