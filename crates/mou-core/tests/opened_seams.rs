//! A seam that ends on something else is closed at rest: the seam under the arm where a sleeve is
//! gathered into its cuff, the side and centre seams under a waist on an elastic, the side seams
//! where they meet the seam of the waist.
//!
//! There a vertex has more than one link, and one sweep leaves closed only the pairs solved
//! last: at a gathered border the cords pulled each end of the pair back along the border; at
//! the waist of a dress the four pairs round the point where four pieces meet left the two solved
//! first open across the waist. The pairs a later link opens are now solved once more
//! (`mou_sim::pack`, "the seam pairs that a later link opened, again").
//!
//! `MOU_EYE_OUT=<folder> … --test eye_sheet` prints the widest seam of every garment and where it
//! is. Without a GPU adapter the tests print a warning and pass, unless `MOU_REQUIRE_GPU=1`.
#![cfg(all(feature = "gpu", not(target_arch = "wasm32")))]
// The measures shared with the other tests of the worn garments count small numbers.
#![allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]

#[allow(dead_code)]
#[path = "common/drape_app.rs"]
mod drape_app;
#[allow(dead_code)]
#[path = "common/worn_rest.rs"]
mod worn_rest;

use drape_app::{Clock, GIVE_UP, app_sized, gpu_or_skip, positions};
use mou_core::{Command, DrapeState, Edit, FabricPreset, GestureId};
use mou_render::PhysicalSize;
use worn_rest::{crossed, widest_seam};

const CAMICIA: &str = include_str!("../../../tests/golden/camicia/project.json");
const GONNA: &str = include_str!("../../../tests/golden/gonna-elastico/project.json");
const PANTALONI: &str = include_str!("../../../tests/golden/pantaloni-elastico/project.json");

const ABITO: &str = include_str!("../../../tests/golden/abito/project.json");
const VOLANT: &str = include_str!("../../../tests/golden/abito-volant/project.json");

/// The widest seam, mm (the seams of every garment are to be within 0.7). Measured, and before
/// the pairs were solved again: the shirt at 54 in silk 0.13 (0.86) and in denim 0.14 (0.61); the
/// skirt on its elastic at 38 in silk 0.02 (0.38); the trousers at 38 in silk 0.02 (0.55); the
/// dress at 38 in calico 0.14 (0.65) and in silk 0.15 (0.67).
const SEAM_MM: f32 = 0.4;

/// The same where a flounce hangs in the side seam that meets the waist: five vertices are one
/// point there. The dress with flounces at 38 in calico 0.41 (0.89) and in silk 0.43 (0.92).
const FLOUNCE_SEAM_MM: f32 = 0.6;

fn seam_at_rest(json: &str, size: u32, fabric: FabricPreset, within_mm: f32) {
    let Some(gpu) = gpu_or_skip() else {
        return;
    };
    let mut app = app_sized(gpu, json, PhysicalSize::new(640, 480), size);
    app.set_drape_speed(4.0);
    app.engine_mut().submit(Command::Edit {
        edit: Edit::SetFabric { fabric },
        gesture: Some(GestureId(1)),
    });
    app.engine_mut().submit(Command::SetWorn { on: true });
    let mut clock = Clock(0.0);
    let still = (0..GIVE_UP).any(|_| {
        clock.frame(&mut app);
        app.engine().drape_view().state == (DrapeState::Still {})
    });
    assert!(
        still && !app.cloth_given_up(),
        "{size} {fabric:?}: not at rest"
    );
    let pos = positions(&app);
    assert_eq!(
        crossed(&app, &pos),
        0,
        "{size} {fabric:?}: cloth through cloth"
    );
    let (seam, at) = widest_seam(&app, &pos);
    println!("{size} {fabric:?}: seam {seam:.2} mm at {at:.0}");
    assert!(seam < within_mm, "{size} {fabric:?}: {seam} mm at {at}");
}

#[test]
fn the_seam_of_a_sleeve_gathered_into_a_cuff_is_closed() {
    seam_at_rest(CAMICIA, 54, FabricPreset::Seta, SEAM_MM);
    seam_at_rest(CAMICIA, 54, FabricPreset::Jeans, SEAM_MM);
}

#[test]
fn the_seams_under_a_waist_on_an_elastic_are_closed() {
    seam_at_rest(GONNA, 38, FabricPreset::Seta, SEAM_MM);
    seam_at_rest(PANTALONI, 38, FabricPreset::Seta, SEAM_MM);
}

#[test]
fn the_side_seams_are_closed_where_they_meet_the_waist() {
    for fabric in [FabricPreset::Tela, FabricPreset::Seta] {
        seam_at_rest(ABITO, 38, fabric, SEAM_MM);
        seam_at_rest(VOLANT, 38, fabric, FLOUNCE_SEAM_MM);
    }
}
