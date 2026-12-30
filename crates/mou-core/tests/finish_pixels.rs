//! Seams and hems seen on the garment as worn (M7, "cuciture").
//!
//! `MOU_FINISH_DUMP=<folder>` writes the views of every fabric on the dress and on the bodice
//! with darts as BMPs.
//!
//! Without a GPU adapter the tests print a warning and pass, unless `MOU_REQUIRE_GPU=1`.
#![cfg(all(feature = "gpu", not(target_arch = "wasm32")))]

#[allow(dead_code)]
#[path = "common/drape_app.rs"]
mod drape_app;
#[allow(dead_code)]
#[path = "common/shot.rs"]
mod shot;

use drape_app::{Clock, app_sized, gpu_or_skip};
use mou_core::{App, Command, Edit, FabricPreset, ViewPreset};
use mou_render::PhysicalSize;
use shot::{BODY_GREY, Eye, HEIGHT, WIDTH, shot, write_bmp};

const ABITO: &str = include_str!("../../../tests/golden/abito/project.json");
const CORPETTO: &str = include_str!("../../../tests/golden/corpetto-piega/project.json");
const MONOSPALLA: &str = include_str!("../../../tests/golden/abito-monospalla/project.json");

/// `json` at size 42 worn, at rest.
fn worn(json: &str) -> Option<(App, Clock)> {
    let gpu = gpu_or_skip()?;
    let mut app = app_sized(gpu, json, PhysicalSize::new(WIDTH, HEIGHT), 42);
    app.set_drape_speed(4.0);
    app.set_gpu_timing(true);
    app.engine_mut().submit(Command::Edit {
        edit: Edit::SetEase { mm: 5.0 },
        gesture: None,
    });
    app.engine_mut().settle();
    app.engine_mut().submit(Command::SetWorn { on: true });
    let mut clock = Clock(0.0);
    clock.frame(&mut app);
    clock.until_still(&mut app);
    Some((app, clock))
}

/// The pixels of `[x0, x1) × [y0, y1)`, shares of the image.
fn part(pixels: &[u8], x: [f32; 2], y: [f32; 2]) -> impl Iterator<Item = [i32; 3]> + '_ {
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    let at = |s: f32, size: u32| (s * size as f32) as u32;
    let (x, y) = (x.map(|s| at(s, WIDTH)), y.map(|s| at(s, HEIGHT)));
    (y[0]..y[1]).flat_map(move |j| {
        (x[0]..x[1]).map(move |i| {
            let k = ((j * WIDTH + i) * 4) as usize;
            [0, 1, 2].map(|c| i32::from(pixels[k + c]))
        })
    })
}

/// Pixels of ochre thread: more red than blue, on indigo.
fn ochre(pixels: &[u8], x: [f32; 2], y: [f32; 2]) -> usize {
    part(pixels, x, y).filter(|p| p[0] > p[2] + 15).count()
}

/// On the dress in jeans the thread shows along the centre back, which is sewn, and along the
/// hem, and not along the centre front, which is on the fold.
#[test]
fn the_stitches_are_on_the_seams_and_the_hem_and_not_on_the_fold() {
    let Some((mut app, mut clock)) = worn(ABITO) else {
        return;
    };
    app.engine_mut().submit(Command::Edit {
        edit: Edit::SetFabric {
            fabric: FabricPreset::Jeans,
        },
        gesture: None,
    });
    clock.frame(&mut app);
    clock.until_still(&mut app);
    let [front, back] = [ViewPreset::Front, ViewPreset::Back].map(|view| {
        let eye = Eye::near(view, 2.0, [0.5, 0.4]);
        shot(&mut app, &mut clock, eye, BODY_GREY)
    });
    // The bodice from the bust to above the waist, 90 px about the middle.
    let (middle, bodice) = ([0.45, 0.55], [0.28, 0.38]);
    let (sewn, folded) = (ochre(&back, middle, bodice), ochre(&front, middle, bodice));
    // Two rows, a hundred pixels tall each.
    assert!(sewn > 150, "centre back: {sewn} pixels of thread");
    assert_eq!(folded, 0, "thread on the fold of the front");
    let hem = ochre(&front, [0.42, 0.58], [0.80, 0.90]);
    assert!(hem > 100, "hem: {hem} pixels of thread");
}

/// The images to look at, only when they are asked for.
#[test]
fn views_to_look_at() {
    let Ok(dir) = std::env::var("MOU_FINISH_DUMP") else {
        return;
    };
    for (garment, json) in [
        ("abito", ABITO),
        ("corpetto", CORPETTO),
        ("monospalla", MONOSPALLA),
    ] {
        let Some((mut app, mut clock)) = worn(json) else {
            return;
        };
        for fabric in FabricPreset::ALL {
            if fabric != FabricPreset::default() {
                app.engine_mut().submit(Command::Edit {
                    edit: Edit::SetFabric { fabric },
                    gesture: None,
                });
                clock.frame(&mut app);
                clock.until_still(&mut app);
            }
            for (name, eye) in [
                ("fronte", Eye::of(ViewPreset::Front)),
                ("lato", Eye::of(ViewPreset::Left)),
                ("dietro", Eye::of(ViewPreset::Back)),
                (
                    "vicino-fronte",
                    Eye::near(ViewPreset::Front, 4.0, [0.5, 0.35]),
                ),
                ("vicino-lato", Eye::near(ViewPreset::Left, 5.0, [0.5, 0.40])),
                (
                    "vicino-scollo",
                    Eye::near(ViewPreset::Front, 6.0, [0.5, 0.22]),
                ),
                (
                    "macro-orlo",
                    Eye::near(ViewPreset::Left, 16.0, [0.44, 0.638]),
                ),
                (
                    "macro-trama",
                    Eye::near(ViewPreset::Front, 45.0, [0.5, 0.3]),
                ),
                ("vicino-orlo", Eye::near(ViewPreset::Left, 6.0, [0.5, 0.70])),
            ] {
                let pixels = shot(&mut app, &mut clock, eye, BODY_GREY);
                let key = format!("{fabric:?}").to_lowercase();
                write_bmp(&format!("{dir}/{garment}-{key}-{name}.bmp"), &pixels);
                // The readings lag by a few frames: draw the same view again.
                for _ in 0..8 {
                    app.set_body_color(BODY_GREY);
                    clock.frame(&mut app);
                }
                let main = app.pass_timings().iter().find(|t| t.label == "main");
                let ms = main.map_or(f32::NAN, |t| t.gpu_ms);
                println!("{garment} {key} {name}: main {ms:.3} ms");
            }
        }
    }
}
