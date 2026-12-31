//! The casing of an elastic seen on the garment as worn (M11, T6): a strip above the waist, with the folds
//! a waistband of the same height does not have.
//!
//! `MOU_ELASTIC_DUMP=<folder>` writes the views to look at as BMPs.
//!
//! Without a GPU adapter the tests print a warning and pass, unless `MOU_REQUIRE_GPU=1`.
#![cfg(all(feature = "gpu", not(target_arch = "wasm32")))]

#[allow(dead_code)]
#[path = "common/drape_app.rs"]
mod drape_app;
#[allow(dead_code)]
#[path = "common/shot.rs"]
mod shot;

use drape_app::{Clock, app_sized, gpu_or_skip, positions};
use mou_core::{App, Command, CurveId, Edit, GestureId, ViewPreset};
use mou_render::PhysicalSize;
use shot::{BODY_GREY, Eye, HEIGHT, WIDTH, shot, write_bmp};

const GUIDATA: &str = include_str!("../../../tests/golden/gonna-guidata/project.json");
const PANTALONI: &str = include_str!("../../../tests/golden/pantaloni/project.json");
const WAIST: CurveId = CurveId(0);
const NEAR: Eye = Eye::near(ViewPreset::Front, 4.0, [0.5, 0.4]);

fn elastic(app: &mut App, mm: Option<f64>) {
    let (curve, gesture) = (WAIST, GestureId(2));
    let engine = app.engine_mut();
    engine.submit(Command::SetElastic { curve, mm, gesture });
    engine.submit(Command::EndGesture { gesture });
    engine.settle();
}

fn band(app: &mut App, mm: Option<f64>) {
    let engine = app.engine_mut();
    engine.submit(Command::Edit {
        edit: Edit::SetBand { curve: WAIST, mm },
        gesture: None,
    });
    engine.settle();
}

/// `json` at `size`, closed, worn and at rest after `before`.
fn worn(json: &str, size: u32, before: impl FnOnce(&mut App)) -> Option<(App, Clock)> {
    let mut app = app_sized(gpu_or_skip()?, json, PhysicalSize::new(WIDTH, HEIGHT), size);
    app.set_drape_speed(4.0);
    let zips = app.engine().document().edges.closures().iter();
    let zips: Vec<_> = zips.map(|(curve, _)| curve).collect();
    for curve in zips {
        app.engine_mut().submit(Command::Edit {
            edit: Edit::SetClosure {
                curve,
                closure: None,
            },
            gesture: None,
        });
    }
    before(&mut app);
    app.engine_mut().submit(Command::SetWorn { on: true });
    let mut clock = Clock(0.0);
    clock.frame(&mut app);
    clock.until_still(&mut app);
    Some((app, clock))
}

/// The light of the pixels of row `y` over the middle of the front.
fn row(image: &[u8], y: u32) -> Vec<f64> {
    let light = |x: u32| {
        let at = ((y * WIDTH + x) * 4) as usize;
        image[at..at + 3].iter().map(|&c| f64::from(c)).sum::<f64>() / 3.0
    };
    (WIDTH / 2 - 100..WIDTH / 2 + 100).map(light).collect()
}

/// The middle row of the strip that is in `band` and not in `bare`; its height, pixels.
fn strip(bare: &[u8], band: &[u8]) -> (u32, u32) {
    let at = |of: &[u8], y: u32| {
        let k = ((y * WIDTH + WIDTH / 2) * 4) as usize;
        [of[k], of[k + 1], of[k + 2]]
    };
    let mut rows = (0..HEIGHT).filter(|&y| at(bare, y) != at(band, y));
    let top = rows.next().expect("a strip");
    let foot = rows.next_back().expect("a strip");
    (u32::midpoint(top, foot), foot - top)
}

/// How much the light changes along row `y` from one place to another 3 pixels away, on average.
fn folds(image: &[u8], y: u32) -> f64 {
    let line = row(image, y);
    let steps = line.windows(4).map(|w| (w[3] - w[0]).abs());
    let count = f64::from(u32::try_from(line.len() - 3).expect("a row"));
    steps.sum::<f64>() / count
}

#[test]
fn a_casing_has_folds() {
    for (name, json) in [("skirt", GUIDATA), ("trousers", PANTALONI)] {
        for size in [38, 44, 54] {
            let Some((mut app, mut clock)) = worn(json, size, |app| elastic(app, Some(25.0)))
            else {
                return;
            };
            let what = format!("{name} {size}");
            assert_eq!(app.engine().scene().drape.bands().heads.len(), 1, "{what}");
            let casing = shot(&mut app, &mut clock, NEAR, BODY_GREY);
            let (mut plain, mut own) = worn(json, size, |_| {}).expect("a GPU");
            let bare = shot(&mut plain, &mut own, NEAR, BODY_GREY);
            // As high as the casing.
            band(&mut plain, Some(31.0));
            own.frame(&mut plain);
            let flat = shot(&mut plain, &mut own, NEAR, BODY_GREY);
            let (middle, high) = strip(&bare, &flat);
            let (gathered, smooth) = (folds(&casing, middle), folds(&flat, middle));
            println!("{what}: {gathered:.2}, a waistband {smooth:.2}, {high} px high");
            assert!(high > 20, "{what}: {high}");
            assert!(
                gathered > 2.5 * smooth,
                "{what}: {gathered} against {smooth}"
            );
            if let Ok(folder) = std::env::var("MOU_ELASTIC_DUMP") {
                write_bmp(&format!("{folder}/{name}-{size}.bmp"), &casing);
                write_bmp(&format!("{folder}/{name}-{size}-band.bmp"), &flat);
            }
        }
    }
}

/// The strip follows the width of the elastic with nothing built again, and goes with it.
#[test]
fn the_casing_follows_the_width() {
    let Some((mut app, mut clock)) = worn(GUIDATA, 44, |app| elastic(app, Some(20.0))) else {
        return;
    };
    let head = |app: &App| app.engine().scene().drape.bands().heads[0].height_mm;
    let rest = positions(&app);
    assert!((head(&app) - 26.0).abs() < 1e-3);
    elastic(&mut app, Some(40.0));
    clock.frame(&mut app);
    assert!((head(&app) - 46.0).abs() < 1e-3);
    assert_eq!(positions(&app), rest, "the garment is as it was");
}
