//! The zips seen on the garment as worn (M8-T12).
//!
//! `MOU_ZIP_DUMP=<folder>` writes the views to look at as BMPs.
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
use mou_core::{
    App, Closure, ClosureFrom, ClosureKind, Command, CurveId, Edit, FabricPreset, ViewPreset,
};
use mou_render::PhysicalSize;
use shot::{BODY_GREY, Eye, HEIGHT, WIDTH, shot, write_bmp};

const ABITO: &str = include_str!("../../../tests/golden/abito/project.json");
const MONOSPALLA: &str = include_str!("../../../tests/golden/abito-monospalla/project.json");
const PANTALONI: &str = include_str!("../../../tests/golden/pantaloni/project.json");

const FRONT: u32 = CurveId::CENTRE_FRONT.0;

fn edit(app: &mut App, edit: Edit) {
    let engine = app.engine_mut();
    engine.submit(Command::Edit {
        edit,
        gesture: None,
    });
    engine.settle();
}

fn zip(app: &mut App, curve: u32, from: ClosureFrom, mm: Option<f64>) {
    edit(
        app,
        Edit::SetClosure {
            curve: CurveId(curve),
            closure: Some(Closure {
                from,
                mm,
                kind: ClosureKind::Zip,
            }),
        },
    );
}

/// `json` at size 42 worn, at rest, after `before`.
fn worn(json: &str, before: impl FnOnce(&mut App)) -> Option<(App, Clock)> {
    let gpu = gpu_or_skip()?;
    let mut app = app_sized(gpu, json, PhysicalSize::new(WIDTH, HEIGHT), 42);
    app.set_drape_speed(4.0);
    app.set_gpu_timing(true);
    edit(&mut app, Edit::SetEase { mm: 5.0 });
    before(&mut app);
    app.engine_mut().submit(Command::SetWorn { on: true });
    let mut clock = Clock(0.0);
    clock.frame(&mut app);
    clock.until_still(&mut app);
    Some((app, clock))
}

/// On the trousers in jeans the brass is down the front as far as the stop, and gone when the
/// zip goes back to the centre back.
#[test]
fn the_brass_is_where_the_zip_is() {
    let jeans = Edit::SetFabric {
        fabric: FabricPreset::Jeans,
    };
    let Some((mut app, mut clock)) = worn(PANTALONI, |app| {
        edit(app, jeans);
        zip(app, FRONT, ClosureFrom::Start, Some(160.0));
    }) else {
        return;
    };
    // The waist at a fifth of the image, the stop at seven tenths.
    let eye = Eye::near(ViewPreset::Front, 5.0, [0.5, 0.42]);
    // Brass and ochre against indigo: more red than blue.
    let warm = |pixels: &[u8], y: std::ops::Range<u32>, half: u32| {
        y.flat_map(|y| (WIDTH / 2 - half..WIDTH / 2 + half).map(move |x| (y, x)))
            .filter(|&(y, x)| {
                let k = ((y * WIDTH + x) * 4) as usize;
                i32::from(pixels[k]) > i32::from(pixels[k + 2]) + 15
            })
            .count()
    };
    let front = shot(&mut app, &mut clock, eye, BODY_GREY);
    // 200 rows of teeth some 11 px wide, half of them tape.
    let teeth = warm(&front, 480..680, 6);
    assert!(teeth > 700, "{teeth} pixels of brass");
    assert_eq!(warm(&front, 770..900, 4), 0, "below the stop");
    let revision = app.engine().scene().drape.revision();
    edit(
        &mut app,
        Edit::SetClosure {
            curve: CurveId::CENTRE_FRONT,
            closure: None,
        },
    );
    clock.frame(&mut app);
    clock.frame(&mut app);
    assert_eq!(app.engine().scene().drape.revision(), revision);
    let front = shot(&mut app, &mut clock, eye, BODY_GREY);
    assert_eq!(warm(&front, 480..680, 4), 0, "the zip is at the back");
}

/// What is done to a garment before it is worn.
type Before = fn(&mut App);
/// A garment, what is done to it, and the views with their names.
type Views = (&'static str, &'static str, Before, [(&'static str, Eye); 4]);

/// The images to look at, only when they are asked for.
#[test]
fn views_to_look_at() {
    let Ok(dir) = std::env::var("MOU_ZIP_DUMP") else {
        return;
    };
    // A point of the whole view brought to the middle, near so many times.
    let at = |view, zoom: f32, spot: [f32; 2]| {
        Eye::near(view, zoom, spot.map(|s| (s * zoom - 0.5) / (zoom - 1.0)))
    };
    let near = |view, zoom, y| at(view, zoom, [0.5, y]);
    // From behind the arm.
    let turned = |eye: Eye| Eye {
        turn: [-130.0, 0.0],
        ..eye
    };
    let (back, left, front) = (ViewPreset::Back, ViewPreset::Left, ViewPreset::Front);
    let garments: [Views; 3] = [
        (
            "abito-dietro",
            ABITO,
            |_| {},
            [
                ("intero", Eye::of(back)),
                ("vicino", near(back, 5.0, 0.33)),
                ("macro", near(back, 22.0, 0.265)),
                ("fondo", near(back, 14.0, 0.44)),
            ],
        ),
        (
            "monospalla-fianco",
            MONOSPALLA,
            |app| {
                zip(app, 2, ClosureFrom::Start, None);
                zip(app, 14, ClosureFrom::Start, Some(170.0));
            },
            [
                ("intero", turned(Eye::of(left))),
                ("vicino", turned(at(left, 5.0, [0.47, 0.38]))),
                ("macro", turned(at(left, 22.0, [0.469, 0.345]))),
                ("fondo", at(left, 14.0, [0.532, 0.46])),
            ],
        ),
        (
            "pantaloni-davanti",
            PANTALONI,
            |app| zip(app, FRONT, ClosureFrom::Start, Some(160.0)),
            [
                ("intero", Eye::of(front)),
                ("vicino", near(front, 5.0, 0.46)),
                ("macro", near(front, 22.0, 0.425)),
                ("fondo", near(front, 14.0, 0.483)),
            ],
        ),
    ];
    for (garment, json, before, eyes) in garments {
        let Some((mut app, mut clock)) = worn(json, before) else {
            return;
        };
        let zips = app.engine().scene().drape.zips();
        println!("{garment}: {:?}", zips.parts);
        for fabric in FabricPreset::ALL {
            edit(&mut app, Edit::SetFabric { fabric });
            clock.frame(&mut app);
            clock.until_still(&mut app);
            for (name, eye) in eyes {
                let pixels = shot(&mut app, &mut clock, eye, BODY_GREY);
                let key = format!("{fabric:?}").to_lowercase();
                write_bmp(&format!("{dir}/{garment}-{key}-{name}.bmp"), &pixels);
            }
        }
    }
}
