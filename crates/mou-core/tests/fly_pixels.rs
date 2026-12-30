//! The fly seen on the trousers as worn (M8, `docs/plans/M8-patta.md`, T6): no teeth, and the
//! topstitching on the right of the wearer alone.
//!
//! `MOU_FLY_DUMP=<folder>` writes the views to look at as BMPs.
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
use mou_core::{
    App, Closure, ClosureFrom, ClosureKind, Command, CurveId, Edit, FabricPreset, ViewPreset,
};
use mou_render::PhysicalSize;
use shot::{BODY_GREY, Eye, HEIGHT, WIDTH, shot, write_bmp};

const PANTALONI: &str = include_str!("../../../tests/golden/pantaloni/project.json");

fn edit(app: &mut App, edit: Edit) {
    let engine = app.engine_mut();
    engine.submit(Command::Edit {
        edit,
        gesture: None,
    });
    engine.settle();
}

fn close(app: &mut App, kind: ClosureKind) {
    let (curve, from, mm) = (CurveId::CENTRE_FRONT, ClosureFrom::Start, Some(160.0));
    let closure = Some(Closure { from, mm, kind });
    edit(app, Edit::SetClosure { curve, closure });
}

/// The trousers in jeans, closed in front with `kind`, worn and at rest.
fn worn(size: u32, kind: ClosureKind) -> Option<(App, Clock)> {
    let gpu = gpu_or_skip()?;
    let mut app = app_sized(gpu, PANTALONI, PhysicalSize::new(WIDTH, HEIGHT), size);
    app.set_drape_speed(4.0);
    let fabric = FabricPreset::Jeans;
    edit(&mut app, Edit::SetFabric { fabric });
    close(&mut app, kind);
    app.engine_mut().submit(Command::SetWorn { on: true });
    let mut clock = Clock(0.0);
    clock.frame(&mut app);
    clock.until_still(&mut app);
    Some((app, clock))
}

/// A zip becomes a fly on the garment at rest: it does not fall again, the brass goes, and thread
/// appears on the left of the image, the right of the wearer, alone. And back, to the byte.
#[test]
fn the_zip_becomes_a_fly_where_the_garment_is() {
    let Some((mut app, mut clock)) = worn(44, ClosureKind::Zip) else {
        return;
    };
    // As `zip_pixels.rs`: the waist at a fifth of the image, the stop at seven tenths.
    let eye = Eye::near(ViewPreset::Front, 5.0, [0.5, 0.42]);
    // Brass and ochre against indigo: more red than blue.
    let warm = |pixels: &[u8], xs: std::ops::Range<u32>| {
        (480..640_u32)
            .flat_map(|y| xs.clone().map(move |x| (y, x)))
            .filter(|&(y, x)| {
                let k = ((y * WIDTH + x) * 4) as usize;
                i32::from(pixels[k]) > i32::from(pixels[k + 2]) + 15
            })
            .count()
    };
    let middle = WIDTH / 2;
    let teeth = |p: &[u8]| warm(p, middle - 4..middle + 4);
    let sides = |p: &[u8]| {
        [
            warm(p, middle - 90..middle - 20),
            warm(p, middle + 20..middle + 90),
        ]
    };
    let zip = shot(&mut app, &mut clock, eye, BODY_GREY);
    println!("zip: {} of brass, {:?} beside", teeth(&zip), sides(&zip));
    assert!(teeth(&zip) > 500, "{}", teeth(&zip));
    let drape = &app.engine().scene().drape;
    let (revision, wakes, rest) = (drape.revision(), drape.wakes(), positions(&app));

    close(&mut app, ClosureKind::Fly);
    clock.frame(&mut app);
    clock.frame(&mut app);
    let drape = &app.engine().scene().drape;
    assert_eq!((drape.revision(), drape.wakes()), (revision, wakes));
    let same = positions(&app) == rest;
    assert!(same, "not a vertex moves");
    let fly = shot(&mut app, &mut clock, eye, BODY_GREY);
    println!("fly: {} of brass, {:?} beside", teeth(&fly), sides(&fly));
    assert!(teeth(&fly) * 20 < teeth(&zip), "{}", teeth(&fly));
    let [right, left] = sides(&fly);
    assert!(right > 100 && left == 0, "{right} and {left} of thread");

    close(&mut app, ClosureKind::Zip);
    clock.frame(&mut app);
    clock.frame(&mut app);
    assert_eq!(app.engine().scene().drape.revision(), revision);
    // Not `assert_eq`, which would print the images.
    let same = shot(&mut app, &mut clock, eye, BODY_GREY) == zip;
    assert!(same, "the zip as it was");
}

/// The images to look at, only when they are asked for.
#[test]
fn views_to_look_at() {
    let Ok(dir) = std::env::var("MOU_FLY_DUMP") else {
        return;
    };
    let near = |zoom: f32, y: f32| {
        let at = [0.5, y].map(|s| (s * zoom - 0.5) / (zoom - 1.0));
        Eye::near(ViewPreset::Front, zoom, at)
    };
    for size in [38, 44, 54] {
        let Some((mut app, mut clock)) = worn(size, ClosureKind::Fly) else {
            return;
        };
        for band in [false, true] {
            if band {
                let (curve, mm) = (CurveId(0), Some(40.0));
                edit(&mut app, Edit::SetBand { curve, mm });
            }
            for fabric in [FabricPreset::Jeans, FabricPreset::Tela] {
                edit(&mut app, Edit::SetFabric { fabric });
                clock.frame(&mut app);
                clock.until_still(&mut app);
                for (name, eye) in [
                    ("intero", Eye::of(ViewPreset::Front)),
                    ("vicino", near(5.0, 0.46)),
                    ("macro", near(14.0, 0.45)),
                ] {
                    let pixels = shot(&mut app, &mut clock, eye, BODY_GREY);
                    let key = format!("{fabric:?}").to_lowercase();
                    let band = if band { "-cinturino" } else { "" };
                    write_bmp(&format!("{dir}/{size}-{key}{band}-{name}.bmp"), &pixels);
                }
            }
        }
    }
}
