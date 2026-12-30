//! The profile of a skirt at rest hangs in a line (D204; `docs/plans/ruota-note.md`, "Il
//! profilo a onde"). Seen a little from the side, the wheel skirt and the dress showed a ripple
//! 3 to 5 cm long down the side where the fold crosses the columns of the lattice, and none down
//! the other, where the lattice runs along the fold: the chords of the 15 mm lattice and the
//! chessboard it is cut in, not the cloth. The garment is now drawn rounder than its triangles.
//!
//! Read from the pictures, because that is where it is cured: the line between the skirt and the
//! background, row by row, less the parabola fitted on [`HALF_MM`] above and below. What is left is
//! what is shorter than some 6 cm; its root mean square is the number.
//!
//! Without a GPU adapter the test prints a warning and passes, unless `MOU_REQUIRE_GPU=1`.
#![cfg(all(feature = "gpu", not(target_arch = "wasm32")))]
#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]

#[allow(dead_code)]
#[path = "common/drape_app.rs"]
mod drape_app;
#[allow(dead_code)]
#[path = "common/shot.rs"]
mod shot;

use drape_app::{Clock, app_sized, gpu_or_skip};
use mou_core::camera::FOV_Y_RAD;
use mou_core::{Command, Edit, FabricPreset, GestureId, ViewPreset};
use mou_render::PhysicalSize;
use shot::{BODY_GREY, Eye, shot};

const GONNA_RUOTA: &str = include_str!("../../../tests/golden/gonna-ruota/project.json");
const ABITO: &str = include_str!("../../../tests/golden/abito/project.json");

/// The picture of the comparison sheet (`fabric_sheet.rs`), twice as fine: about 0.6 mm a pixel.
const PICTURE: PhysicalSize = PhysicalSize::new(1800, 2000);
/// Above and below a point, how much of the line the parabola is fitted on, mm.
const HALF_MM: f32 = 30.0;
/// More than this off the parabola, mm, is where the profile goes from one fold to another,
/// which is of the cloth: left out.
const FOLD_MM: f32 = 1.5;
/// The most the line may ripple, mm. Of the two sides of the three fabrics below: 0.08 to 0.12
/// today, of which some 0.07 are the pixels; drawn as the triangles are, 0.19 to 0.22 to the
/// right and 0.07 to 0.10 to the left.
const RIPPLE_MOST_MM: f32 = 0.15;
/// The three with the widest folds: in Seta and Jersey a narrow one comes into the profile, which
/// is of the cloth (Seta to the left of the dress: 0.17 today, 0.21 as the triangles are).
const FABRICS: [FabricPreset; 3] = [FabricPreset::Tela, FabricPreset::Jeans, FabricPreset::Lana];

/// Where the skirt ends to the left (`side` -1) or the right (1) of the middle column in `row`,
/// px from the left, to a fraction of a pixel: the pixel on the line is as much of the
/// background as it is uncovered.
fn end_of_skirt(pixels: &[u8], row: usize, side: isize) -> f32 {
    let width = PICTURE.width as usize;
    let light = |x: usize| {
        let at = 4 * (row * width + x);
        pixels[at..at + 3]
            .iter()
            .map(|&c| f32::from(c))
            .sum::<f32>()
    };
    let background = light(0);
    let mut x = width / 2;
    // The skirt is far darker than the background, the shades on it far nearer to each other.
    while light(x) < background - 0.02 * background {
        x = x
            .checked_add_signed(side)
            .expect("the skirt ends in the picture");
    }
    // Two pixels back is all skirt; the pixels between are partly.
    let step = |n: isize| x.checked_add_signed(-side * n).expect("in the picture");
    let inside = light(step(3));
    let covered: f32 = [1, 2]
        .map(|n| ((background - light(step(n))) / (background - inside)).clamp(0.0, 1.0))
        .iter()
        .sum();
    let edge = step(3) as f32 + side as f32 * (0.5 + covered);
    edge + 0.5
}

/// `line` less the parabola fitted by least squares on `half` points on each side: its middle
/// value is a fixed sum of the points (Savitzky and Golay 1964).
fn ripple(line: &[f32], half: usize) -> Vec<f32> {
    let span = 2 * half + 1;
    let off = |i: usize| i as f64 - half as f64;
    let (n, s2, s4) = (0..span).fold((0.0, 0.0, 0.0), |(n, s2, s4), i| {
        let d2 = off(i) * off(i);
        (n + 1.0, s2 + d2, s4 + d2 * d2)
    });
    line.windows(span)
        .map(|w| {
            let fitted: f64 = w
                .iter()
                .enumerate()
                .map(|(i, &x)| f64::from(x) * (s4 - s2 * off(i) * off(i)))
                .sum();
            w[half] - (fitted / (n * s4 - s2 * s2)) as f32
        })
        .collect()
}

#[test]
fn the_profile_of_a_skirt_hangs_in_a_line() {
    let mut worst = 0.0_f32;
    // The rows of the skirt from under the waist to over the hem, shares of the picture.
    for (name, json, zoom, y, rows) in [
        ("gonna-ruota", GONNA_RUOTA, 2.2, 0.62, [0.20, 0.57]),
        ("abito", ABITO, 1.7, 0.42, [0.45, 0.72]),
    ] {
        for fabric in FABRICS {
            let Some(gpu) = gpu_or_skip() else { return };
            let mut app = app_sized(gpu, json, PICTURE, 44);
            app.set_drape_speed(4.0);
            let engine = app.engine_mut();
            engine.submit(Command::Edit {
                edit: Edit::SetFabric { fabric },
                gesture: Some(GestureId(1)),
            });
            engine.submit(Command::SetWorn { on: true });
            let mut clock = Clock(0.0);
            clock.until_still(&mut app);
            let eye = Eye {
                turn: [90.0, 40.0],
                ..Eye::near(ViewPreset::Front, zoom, [0.5, y])
            };
            let pixels = shot(&mut app, &mut clock, eye, BODY_GREY);
            let far = app.engine().camera().distance_mm;
            let mm = 2.0 * far * (0.5 * FOV_Y_RAD).tan() / PICTURE.height as f32;
            let [from, to] = rows.map(|share| (share * PICTURE.height as f32) as usize);
            let mut found = [0.0; 2];
            for (side, found) in [-1, 1].into_iter().zip(&mut found) {
                let line: Vec<f32> = (from..to)
                    .map(|row| mm * end_of_skirt(&pixels, row, side))
                    .collect();
                let mut off = ripple(&line, (HALF_MM / mm) as usize);
                let whole = off.len();
                off.retain(|d| d.abs() < FOLD_MM);
                assert!(2 * off.len() > whole, "{name} {fabric:?}: no line to read");
                *found = (off.iter().map(|d| d * d).sum::<f32>() / off.len() as f32).sqrt();
            }
            let [left, right] = found;
            println!(
                "{name} 44 {fabric:?}: ripple {left:.3} mm left, {right:.3} right ({mm:.2} mm a px)"
            );
            worst = worst.max(left).max(right);
        }
    }
    assert!(worst < RIPPLE_MOST_MM, "{worst:.3} mm");
}
