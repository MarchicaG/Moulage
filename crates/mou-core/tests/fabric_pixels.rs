//! The five fabrics (D72) are told apart at a glance on the dress, and its inside reads as
//! cloth, not as a hole (M7, "tessuti"): the golden dress at size 42 at rest, seen in the
//! product (`App`), its pixels averaged where only the fabric is.
//!
//! `MOU_FABRICS_DUMP=<folder>` also writes the views of every fabric as BMPs: front, side,
//! close, and from below into the skirt.
//!
//! Without a GPU adapter the test prints a warning and passes, unless `MOU_REQUIRE_GPU=1`.
#![cfg(all(feature = "gpu", not(target_arch = "wasm32")))]

#[allow(dead_code)]
#[path = "common/drape_app.rs"]
mod drape_app;
#[allow(dead_code)]
#[path = "common/shot.rs"]
mod shot;

use drape_app::{Clock, app_sized, gpu_or_skip};
use mou_core::{Command, Edit, FabricPreset, Mode, ViewPreset};
use mou_render::PhysicalSize;
use shot::{BODY_GREY, Eye, HEIGHT, WIDTH, greyed, shot, write_bmp};

const ABITO: &str = include_str!("../../../tests/golden/abito/project.json");
/// Pure blue: a pixel without red nor green is the body.
const BODY_KEY: [f32; 4] = [0.0, 0.0, 1.0, 1.0];

/// Mean sRGB of the pixels of the middle of the bodice, all fabric from the front.
fn bodice(pixels: &[u8]) -> [f64; 3] {
    let (mut sum, mut count) = ([0.0; 3], 0.0);
    for y in HEIGHT * 34 / 100..HEIGHT * 40 / 100 {
        for x in WIDTH * 47 / 100..WIDTH * 53 / 100 {
            let i = ((y * WIDTH + x) * 4) as usize;
            assert!(
                pixels[i] > 0 || pixels[i + 1] > 0,
                "the body at {x}, {y}: not the bodice"
            );
            for (s, &c) in sum.iter_mut().zip(&pixels[i..i + 3]) {
                *s += f64::from(c);
            }
            count += 1.0;
        }
    }
    sum.map(|s| s / count)
}

#[test]
fn the_five_fabrics_are_told_apart_on_the_dress() {
    let Some(gpu) = gpu_or_skip() else {
        return;
    };
    let mut app = app_sized(gpu, ABITO, PhysicalSize::new(WIDTH, HEIGHT), 42);
    app.set_drape_speed(4.0);
    app.set_gpu_timing(true);
    app.engine_mut().submit(Command::Edit {
        edit: Edit::SetEase { mm: 5.0 },
        gesture: None,
    });
    app.engine_mut().settle();
    app.engine_mut().submit(Command::SetWorn { on: true });
    let mut clock = Clock(0.0);
    let dump = std::env::var("MOU_FABRICS_DUMP").ok();
    let mut means: Vec<(FabricPreset, [f64; 3])> = Vec::new();
    for fabric in FabricPreset::ALL {
        if fabric != FabricPreset::default() {
            app.engine_mut().submit(Command::Edit {
                edit: Edit::SetFabric { fabric },
                gesture: None,
            });
        }
        clock.frame(&mut app);
        clock.until_still(&mut app);
        let mean = bodice(&shot(
            &mut app,
            &mut clock,
            Eye::of(ViewPreset::Front),
            BODY_KEY,
        ));
        println!("{fabric:?}: bodice {mean:.0?}");
        if let Some(dir) = &dump {
            for (name, view, turn, zoom) in [
                ("fronte", ViewPreset::Front, 0.0, 1.0),
                ("lato", ViewPreset::Left, 0.0, 1.0),
                ("vicino", ViewPreset::Front, 0.0, 5.0),
                ("sotto", ViewPreset::Front, -250.0, 1.6),
            ] {
                let eye = Eye {
                    turn: [0.0, turn],
                    zoom,
                    ..Eye::of(view)
                };
                let pixels = shot(&mut app, &mut clock, eye, BODY_GREY);
                let key = format!("{fabric:?}").to_lowercase();
                write_bmp(&format!("{dir}/{key}-{name}.bmp"), &pixels);
                // The readings lag by a few frames: draw the same view again.
                for _ in 0..8 {
                    app.set_body_color(BODY_GREY);
                    clock.frame(&mut app);
                }
                let main = app.pass_timings().iter().find(|t| t.label == "main");
                println!(
                    "  {name}: main {:.3} ms",
                    main.map_or(f32::NAN, |t| t.gpu_ms)
                );
            }
            // A piece selected: its colour over the fabric.
            let id = app.engine().document().pieces.ids()[0];
            app.engine_mut()
                .submit(Command::SetMode { mode: Mode::Pieces });
            app.engine_mut().submit(Command::SelectPiece { id });
            let front = Eye::of(ViewPreset::Front);
            let pixels = shot(&mut app, &mut clock, front, BODY_GREY);
            let key = format!("{fabric:?}").to_lowercase();
            write_bmp(&format!("{dir}/{key}-scelto.bmp"), &pixels);
            app.engine_mut().submit(Command::Deselect {});
            app.engine_mut()
                .submit(Command::SetMode { mode: Mode::Body });
        }
        means.push((fabric, mean));
    }
    for (i, (a, x)) in means.iter().enumerate() {
        for (b, y) in &means[..i] {
            let apart: f64 = x.iter().zip(y).map(|(p, q)| (p - q).abs()).sum();
            assert!(apart > 60.0, "{a:?} {x:.0?} and {b:?} {y:.0?}");
        }
    }
}

/// How much the grey of the cloth goes up and down across the middle of the bodice: the mean
/// distance of a pixel from the mean of the [`ACROSS`] around it on its row, in units of 255.
/// The light changes over the breadth of the body, the weave within a few pixels.
fn texture(pixels: &[u8]) -> f64 {
    const ACROSS: u32 = 15;
    let grey = |x: u32, y: u32| f64::from(pixels[((y * WIDTH + x) * 4 + 1) as usize]);
    let (mut sum, mut count) = (0.0, 0.0);
    for y in HEIGHT * 34 / 100..HEIGHT * 40 / 100 {
        for x in WIDTH * 45 / 100..WIDTH * 55 / 100 {
            let around: f64 = (x - ACROSS / 2..=x + ACROSS / 2).map(|x| grey(x, y)).sum();
            sum += (grey(x, y) - around / f64::from(ACROSS)).abs();
            count += 1.0;
        }
    }
    sum / count
}

/// In one grey, with the whole dress in view, the weave still tells denim, calico and wool apart
/// (D205): the calico is smooth, the denim streaked, the wool striped. On the bodice, that falls
/// alike in the three.
#[test]
fn the_weave_tells_denim_calico_and_wool_apart_in_grey() {
    let mut seen = Vec::new();
    for fabric in [FabricPreset::Tela, FabricPreset::Jeans, FabricPreset::Lana] {
        let Some(gpu) = gpu_or_skip() else {
            return;
        };
        let mut app = app_sized(gpu, ABITO, PhysicalSize::new(WIDTH, HEIGHT), 42);
        app.set_drape_speed(4.0);
        if fabric != FabricPreset::default() {
            app.engine_mut().submit(Command::Edit {
                edit: Edit::SetFabric { fabric },
                gesture: None,
            });
        }
        app.engine_mut().submit(Command::SetWorn { on: true });
        let mut clock = Clock(0.0);
        clock.until_still(&mut app);
        app.set_trial_style(greyed(app.cloth_style()));
        let eye = Eye::near(ViewPreset::Front, 1.7, [0.5, 0.42]);
        let texture = texture(&shot(&mut app, &mut clock, eye, BODY_GREY));
        println!("{fabric:?}: texture {texture:.2}");
        seen.push(texture);
    }
    let [tela, jeans, lana] = seen[..] else {
        unreachable!("three fabrics")
    };
    // 1.83 against 0.26; without the long streaks of the denim it was 1.20.
    assert!(
        jeans > 1.5 && tela < 0.5,
        "denim {jeans:.2}, calico {tela:.2}"
    );
    assert!(lana > 1.4 * jeans, "wool {lana:.2}, denim {jeans:.2}");
}
