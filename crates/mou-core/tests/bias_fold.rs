//! A fold on the bias is drawn with no ripple along it (`cloth_smooth.wgsl`).
//!
//! Beside the side seams, under the hips, the skirts fold in a radius of some 15 mm, along the
//! diagonals of the lattice: on two or three rows of nodes, those with eight neighbours carrying
//! the whole turn. The nodes of a row stand in a line, but between two of them the garment was
//! drawn from the side that crosses the row, whose ends are on the rows beside: another height and
//! another normal, at every step. It showed as a row of small ripples 21 mm long, a diagonal of
//! the lattice, where the cloth of the solver has none.
//!
//! The shader is run in a compute pass on the garment at rest, and at every side that crosses a
//! fold the middle of what is drawn is held against the line of the fold.
//!
//! Without a GPU adapter the test prints a warning and passes, unless `MOU_REQUIRE_GPU=1`.
#![cfg(all(feature = "gpu", not(target_arch = "wasm32")))]
#![allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]

#[allow(dead_code)]
#[path = "common/drape_app.rs"]
mod drape_app;
#[allow(dead_code)]
#[path = "common/drawn.rs"]
mod drawn;
#[path = "common/shape_pass.rs"]
mod shape_pass;

use std::collections::HashMap;

use drape_app::{Clock, app_sized, gpu_or_skip};
use drawn::{Drawn, POINTS};
use glam::{Vec2, Vec3};
use mou_core::{App, Command, Edit, FabricPreset, GestureId};
use mou_render::PhysicalSize;
use mou_sim::gpu::state::Slot;

const ABITO: &str = include_str!("../../../tests/golden/abito/project.json");
const GONNA_RUOTA: &str = include_str!("../../../tests/golden/gonna-ruota/project.json");

/// A side crosses a fold when the normals of the solver at its ends turn by this much, degrees,
/// and those of the two other corners of its square by less than [`ALONG_SHARE`] of it.
const FOLD_DEG: f32 = 25.0;
const ALONG_SHARE: f32 = 0.25;
/// The most the drawn normal may swing along a fold, degrees: the 90th percentile over the folds
/// of a garment, and the worst.
const SWING_MOST_DEG: [f32; 2] = [8.0, 12.0];

/// Per side that crosses a fold on the bias, at its middle and off the line of the fold: how much
/// the drawn normal swings, degrees, and how far the drawn garment is, mm.
fn along_the_folds(app: &App) -> Vec<[f32; 2]> {
    let garment = app.engine().scene().drape.garment().expect("the garment");
    let normals = drape_app::per_vertex(app, Slot::Normals);
    let drawn = drawn::drawn(app, &drawn::source());
    let uv = |v: u32| Vec2::from(garment.rest[v as usize].uv);
    let turn = |a: Vec3, b: Vec3| a.angle_between(b).to_degrees();
    let solver = |v: u32| normals[v as usize];

    // Per side the corner across it and its middle, of the two triangles.
    let mut sides: HashMap<[u32; 2], Vec<(u32, Drawn, Drawn)>> = HashMap::new();
    for (corners, points) in garment
        .indices
        .as_chunks::<3>()
        .0
        .iter()
        .zip(drawn.as_chunks::<POINTS>().0)
    {
        for k in 0..3 {
            let (a, b, other) = (corners[k], corners[(k + 1) % 3], (k + 2) % 3);
            let thirds = [points[3 + 2 * k], points[4 + 2 * k]];
            let middle = Drawn {
                at: (thirds[0].at + thirds[1].at) / 2.0,
                normal: (thirds[0].normal + thirds[1].normal).normalize_or_zero(),
            };
            let across = (corners[other], points[other], middle);
            sides.entry([a.min(b), a.max(b)]).or_default().push(across);
        }
    }
    let mut out = Vec::new();
    for ([a, b], across) in sides {
        let [(c, at_c, middle), (d, at_d, _)] = across[..] else {
            continue;
        };
        // The side is the diagonal of a square of the lattice.
        let along = uv(a) - uv(b);
        let square = (uv(a) + uv(b) - uv(c) - uv(d)).length() < 0.1
            && (along.x.abs() - along.y.abs()).abs() < 0.1;
        let fold = turn(solver(a), solver(b));
        if square && fold > FOLD_DEG && turn(solver(c), solver(d)) < ALONG_SHARE * fold {
            out.push([
                turn(middle.normal, at_c.normal + at_d.normal),
                middle.at.distance((at_c.at + at_d.at) / 2.0),
            ]);
        }
    }
    out
}

#[test]
fn a_fold_on_the_bias_is_drawn_without_ripples() {
    let mut failures = Vec::new();
    for (name, json) in [("abito", ABITO), ("gonna-ruota", GONNA_RUOTA)] {
        for (size, fabric) in [
            (38, FabricPreset::Tela),
            (44, FabricPreset::Tela),
            (54, FabricPreset::Tela),
            (44, FabricPreset::Seta),
            (44, FabricPreset::Jeans),
        ] {
            let Some(gpu) = gpu_or_skip() else { return };
            let mut app = app_sized(gpu, json, PhysicalSize::new(128, 128), size);
            app.set_drape_speed(4.0);
            app.engine_mut().submit(Command::Edit {
                edit: Edit::SetFabric { fabric },
                gesture: Some(GestureId(1)),
            });
            app.engine_mut().submit(Command::SetWorn { on: true });
            let mut clock = Clock(0.0);
            clock.frame(&mut app);
            clock.until_still(&mut app);
            let found = along_the_folds(&app);
            let of = |k: usize| {
                let mut all: Vec<f32> = found.iter().map(|x| x[k]).collect();
                all.sort_by(f32::total_cmp);
                [all.len() / 2, all.len() * 9 / 10, all.len() - 1].map(|i| all[i])
            };
            let what = format!("{name} {size} {fabric:?}");
            println!(
                "{what}: {} sides across a fold; the normal swings by {:.1?} degrees, the cloth by {:.2?} mm (median, 90%, worst)",
                found.len(),
                of(0),
                of(1),
            );
            let [_, most, worst] = of(0);
            if most > SWING_MOST_DEG[0] || worst > SWING_MOST_DEG[1] {
                failures.push(format!("{what}: {most:.1} and {worst:.1} degrees"));
            }
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}
