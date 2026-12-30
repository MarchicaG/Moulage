//! The fabric of the document reaches the solver of the product (M4-T21, D72): the mirrored
//! `gonna-ruota` at size 44, worn with "Addosso" in Seta and in Jeans, comes to `still` in
//! the frame loop (the solver on the GPU), and its rest is another than in Tela and than in
//! the other fabric.
//!
//! "Another": the largest distance between the same vertex in two fabrics must be over
//! [`APART_MM`] (it is the hem that moves most). The seams and the skin of each fabric are
//! held on the CPU, in `fabric_garments.rs`.
//!
//! ```text
//! cargo test -p mou-core --release --test fabric_fall -- --nocapture
//! ```
//!
//! Without a GPU adapter the tests print a warning and pass, unless `MOU_REQUIRE_GPU=1` is set.
#![cfg(all(feature = "gpu", not(target_arch = "wasm32")))]
#![allow(clippy::cast_precision_loss)]

#[allow(dead_code)]
#[path = "common/drape_app.rs"]
mod drape_app;

use drape_app::{Clock, app_sized, gpu_or_skip, positions};
use glam::Vec3;
use mou_core::edit::Edit;
use mou_core::{Command, FabricPreset, GestureId};
use mou_render::PhysicalSize;

const GONNA_RUOTA: &str = include_str!("../../../tests/golden/gonna-ruota/project.json");

/// Four steps a frame at 60 Hz: the same rest to the step, a test four times as short.
const SPEED: f32 = 4.0;
/// Two rests are other when some vertex is farther apart than this between them, mm: ten
/// times the seam tolerance of criterion 2, and far above the noise of a rest (the same run
/// gives the same bytes, D73).
const APART_MM: f32 = 10.0;

/// The wheel skirt at 44 in `fabric`, fallen to `still`: the positions at rest and the frames
/// it took. `None` without a GPU.
fn fall(fabric: FabricPreset) -> Option<(Vec<Vec3>, u32)> {
    let gpu = gpu_or_skip()?;
    let mut app = app_sized(gpu, GONNA_RUOTA, PhysicalSize::new(128, 128), 44);
    app.set_drape_speed(SPEED);
    let engine = app.engine_mut();
    engine.submit(Command::Edit {
        edit: Edit::SetFabric { fabric },
        gesture: Some(GestureId(1)),
    });
    engine.submit(Command::SetWorn { on: true });
    let mut clock = Clock(0.0);
    let (_, frames) = clock.until_still(&mut app);
    assert_eq!(app.engine().document().fabric, fabric);
    assert!(!app.cloth_given_up(), "{fabric:?}: the fall was given up");
    let pos = positions(&app);
    assert!(
        pos.iter().all(|p| p.is_finite()),
        "{fabric:?}: not a number"
    );
    Some((pos, frames))
}

/// The largest and the mean distance between the same vertex in two rests, mm.
fn apart(a: &[Vec3], b: &[Vec3]) -> (f32, f32) {
    assert_eq!(a.len(), b.len());
    let (mut max, mut sum) = (0.0_f32, 0.0_f32);
    for (p, q) in a.iter().zip(b) {
        let d = p.distance(*q);
        max = max.max(d);
        sum += d;
    }
    (max, sum / a.len().max(1) as f32)
}

/// Seta and Jeans come to rest, each elsewhere than Tela and than the other.
#[test]
fn the_wheel_skirt_rests_elsewhere_in_silk_and_in_denim() {
    let Some((tela, tela_frames)) = fall(FabricPreset::Tela) else {
        return;
    };
    let Some((seta, seta_frames)) = fall(FabricPreset::Seta) else {
        return;
    };
    let Some((jeans, jeans_frames)) = fall(FabricPreset::Jeans) else {
        return;
    };
    println!(
        "gonna-ruota 44 still after {tela_frames} frames in Tela, {seta_frames} in Seta, \
         {jeans_frames} in Jeans (4 steps a frame)"
    );
    for (what, a, b) in [
        ("Seta / Tela", &seta, &tela),
        ("Jeans / Tela", &jeans, &tela),
        ("Seta / Jeans", &seta, &jeans),
    ] {
        let (max, mean) = apart(a, b);
        println!("{what}: apart at most {max:.1} mm, {mean:.2} mm on average");
        assert!(max > APART_MM, "{what}: at most {max} mm apart");
    }
}
