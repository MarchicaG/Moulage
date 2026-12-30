//! The waistband seen on the garment as worn (M8-T17).
//!
//! `MOU_BAND_DUMP=<folder>` writes the views to look at as BMPs.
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
use mou_core::scene::worn_band::BUTTON_AT_MM;
use mou_core::{
    App, Closure, ClosureFrom, ClosureKind, Command, CurveId, DrapeState, Edit, FabricPreset,
    GestureId, ViewPreset,
};
use mou_render::PhysicalSize;
use shot::{BODY_GREY, Eye, HEIGHT, WIDTH, read_pixels, shot, write_bmp};

const PANTALONI: &str = include_str!("../../../tests/golden/pantaloni/project.json");
const GUIDATA: &str = include_str!("../../../tests/golden/gonna-guidata/project.json");
const RUOTA: &str = include_str!("../../../tests/golden/gonna-ruota/project.json");
const WAIST: CurveId = CurveId(0);

fn edit(app: &mut App, edit: Edit) {
    let engine = app.engine_mut();
    engine.submit(Command::Edit {
        edit,
        gesture: None,
    });
    engine.settle();
}

fn band(app: &mut App, mm: Option<f64>) {
    edit(app, Edit::SetBand { curve: WAIST, mm });
}

/// `json` at size 42 worn, at rest, after `before`.
fn worn(json: &str, before: impl FnOnce(&mut App)) -> Option<(App, Clock)> {
    worn_at(json, 42, before)
}

fn worn_at(json: &str, size: u32, before: impl FnOnce(&mut App)) -> Option<(App, Clock)> {
    let gpu = gpu_or_skip()?;
    let mut app = app_sized(gpu, json, PhysicalSize::new(WIDTH, HEIGHT), size);
    app.set_drape_speed(4.0);
    edit(&mut app, Edit::SetEase { mm: 5.0 });
    before(&mut app);
    app.engine_mut().submit(Command::SetWorn { on: true });
    let mut clock = Clock(0.0);
    clock.frame(&mut app);
    clock.until_still(&mut app);
    Some((app, clock))
}

/// The button of the shader is where the data says.
#[test]
fn the_button_is_where_the_data_says() {
    let shader = include_str!("../../mou-render/src/shaders/band.wgsl");
    let line = format!("const BUTTON_AT: f32 = {BUTTON_AT_MM:.1};");
    assert!(shader.contains(&line), "{line}");
}

/// The colour the body has when it is looked for: nothing else is as green.
const GREEN: [f32; 4] = [0.02, 0.9, 0.02, 1.0];

fn is_green(px: &[u8]) -> bool {
    let [r, g, b] = [px[0], px[1], px[2]].map(i32::from);
    g > 2 * r.max(b) && g > 60
}

fn at(pixels: &[u8], x: u32, y: u32) -> &[u8] {
    &pixels[((y * WIDTH + x) * 4) as usize..][..4]
}

/// The rows of column `x` where two images differ.
fn changed(a: &[u8], b: &[u8], x: u32) -> Vec<u32> {
    let differs = |y: &u32| at(a, x, *y) != at(b, x, *y);
    (0..HEIGHT).filter(differs).collect()
}

/// At any height and size the band covers the body from the waist to its top, all across, and
/// is wider than it; and it goes straight up, as it is cut: as wide at the top as at the foot,
/// whatever the body does there (D190). How far it is from the skin: `band_shape.rs`.
#[test]
fn the_band_covers_the_body_and_goes_straight_up() {
    for (name, json) in [("pantaloni", PANTALONI), ("guidata", GUIDATA)] {
        for size in [38, 46, 54] {
            let Some((mut app, mut clock)) = worn_at(json, size, |_| {}) else {
                return;
            };
            for view in [ViewPreset::Front, ViewPreset::Back] {
                let eye = Eye::near(view, 3.0, [0.5, 0.42]);
                band(&mut app, None);
                clock.frame(&mut app);
                let bare = shot(&mut app, &mut clock, eye, GREEN);
                let mut tops = Vec::new();
                let mut forty = None;
                let across = |image: &[u8], y: u32| {
                    let solid = |x: &u32| at(image, *x, y) != at(image, 2, 2);
                    // The arms are beyond the first gap from the middle.
                    let left = (0..WIDTH / 2).rev().find(|x| !solid(x)).unwrap();
                    let right = (WIDTH / 2..WIDTH).find(|x| !solid(x)).unwrap();
                    (left + 1, right)
                };
                for mm in [20.0, 40.0, 80.0] {
                    let what = format!("{name} {size} {view:?} {mm}");
                    band(&mut app, Some(mm));
                    clock.frame(&mut app);
                    let image = shot(&mut app, &mut clock, eye, GREEN);
                    let rows = changed(&bare, &image, WIDTH / 2);
                    let (top, bottom) = (rows[0], rows[rows.len() - 1]);
                    tops.push(f64::from(top));
                    // Half way up the band, away from its curved top and foot.
                    let middle = u32::midpoint(top, bottom);
                    let (skin, own) = (across(&bare, middle), across(&image, middle));
                    let through = (own.0 + 2..own.1 - 2)
                        .filter(|&x| is_green(at(&image, x, middle)))
                        .count();
                    assert_eq!(through, 0, "{what}: the body shows through");
                    if mm > 60.0 {
                        let px = (tops[0] - tops[2]) / 60.0;
                        for (a, b) in [(own.0, skin.0), (skin.1, own.1)] {
                            let off = (f64::from(b) - f64::from(a)) / px;
                            println!("{what}: {off:.1} mm");
                            assert!(off >= 1.0, "{what}: {off} mm off");
                        }
                    }
                    if mm > 30.0 && mm < 50.0 {
                        // Its top where it is widest: the waist is not level.
                        let high = changed(&bare, &image, own.0 + 4)[0];
                        forty = Some((high, image));
                    }
                }
                assert!(tops[0] > tops[1] && tops[1] > tops[2], "{tops:?}");
                // Five millimetres under its top and as many over its foot.
                let px = (tops[0] - tops[2]) / 60.0;
                let (high, image) = forty.expect("one of the three");
                let [top, foot] = [5.0, 35.0].map(|mm| {
                    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                    let y = high + (mm * px) as u32;
                    let (left, right) = across(&image, y);
                    f64::from(right - left) / px
                });
                println!(
                    "{name} {size} {view:?}: {:+.1} mm from foot to top",
                    top - foot
                );
                assert!(
                    top >= foot - 2.0,
                    "{name} {size} {view:?}: {top} over {foot}"
                );
            }
        }
    }
}

/// The height follows a slider still held, and nothing else moves; the band taken off, the
/// image is that of before it.
#[test]
fn the_height_is_dragged_on_a_garment_at_rest() {
    let Some((mut app, mut clock)) = worn(PANTALONI, |_| {}) else {
        return;
    };
    let eye = Eye::near(ViewPreset::Front, 4.0, [0.5, 0.42]);
    shot(&mut app, &mut clock, eye, BODY_GREY);
    let before = clock.steady(&mut app, BODY_GREY, read_pixels);
    let rest = positions(&app);
    band(&mut app, Some(20.0));
    clock.frame(&mut app);
    let state = |app: &App| {
        let drape = &app.engine().scene().drape;
        (drape.revision(), drape.wakes(), drape.builds())
    };
    let first = state(&app);
    let mut top = HEIGHT;
    for mm in [25.0, 40.0, 60.0, 80.0] {
        app.engine_mut().submit(Command::Edit {
            edit: Edit::SetBand {
                curve: WAIST,
                mm: Some(mm),
            },
            gesture: Some(GestureId(5)),
        });
        // One frame, as a slider that moves has.
        clock.frame(&mut app);
        assert_eq!(app.engine().drape_view().state, DrapeState::Still {});
        assert!(app.cloth_drawn() && !app.cloth_falling());
        let image = read_pixels(&app);
        let rows = changed(&before, &image, WIDTH / 2);
        assert!(rows[0] < top, "{mm}: {} not above {top}", rows[0]);
        top = rows[0];
    }
    app.engine_mut().submit(Command::EndGesture {
        gesture: GestureId(5),
    });
    clock.frame(&mut app);
    assert_eq!(state(&app), first);
    band(&mut app, None);
    clock.frame(&mut app);
    assert_eq!(app.engine().drape_view().state, DrapeState::Still {});
    let after = clock.steady(&mut app, BODY_GREY, read_pixels);
    let differ = before.iter().zip(&after).filter(|(a, b)| a != b).count();
    assert_eq!(differ, 0, "without the band the image is the one before it");
    assert_eq!(positions(&app), rest);
}

/// The images to look at, only when they are asked for.
#[test]
fn views_to_look_at() {
    let Ok(dir) = std::env::var("MOU_BAND_DUMP") else {
        return;
    };
    let near = |view, zoom: f32, spot: [f32; 2]| {
        Eye::near(view, zoom, spot.map(|s| (s * zoom - 0.5) / (zoom - 1.0)))
    };
    let (back, left, front) = (ViewPreset::Back, ViewPreset::Left, ViewPreset::Front);
    let turned = |eye: Eye, x: f32, y: f32| Eye {
        turn: [x, y],
        ..eye
    };
    // Closed, and hanging: on the hem of a wheel skirt.
    if let Some((mut app, mut clock)) = worn(RUOTA, |app| {
        let (curve, mm) = (CurveId(1), Some(50.0));
        edit(app, Edit::SetBand { curve, mm });
    }) {
        for (name, eye) in [
            ("intero", Eye::of(back)),
            ("vicino", near(back, 4.0, [0.5, 0.7])),
        ] {
            let pixels = shot(&mut app, &mut clock, eye, BODY_GREY);
            write_bmp(&format!("{dir}/ruota-orlo-{name}.bmp"), &pixels);
        }
    }
    for (garment, json) in [("pantaloni", PANTALONI), ("gonna-guidata", GUIDATA)] {
        let Some((mut app, mut clock)) = worn(json, |app| {
            if garment == "pantaloni" {
                edit(
                    app,
                    Edit::SetClosure {
                        curve: CurveId::CENTRE_FRONT,
                        closure: Some(Closure {
                            from: ClosureFrom::Start,
                            mm: Some(160.0),
                            kind: ClosureKind::Zip,
                        }),
                    },
                );
            }
            band(app, Some(40.0));
        }) else {
            return;
        };
        // What it costs: the pass that draws the scene, with and without.
        let eye = Eye::of(if garment == "pantaloni" { front } else { back });
        let main = |app: &mut App, clock: &mut Clock| {
            shot(app, clock, eye, BODY_GREY);
            let mut ms = Vec::new();
            for _ in 0..200 {
                app.engine_mut().submit(Command::CameraOrbit {
                    dx_px: 1.0,
                    dy_px: 0.0,
                });
                clock.frame(app);
                ms.extend(
                    app.pass_timings()
                        .iter()
                        .filter(|t| t.label == "main")
                        .map(|t| t.gpu_ms),
                );
            }
            ms.sort_by(f32::total_cmp);
            ms.get(ms.len() / 2).copied()
        };
        app.set_gpu_timing(true);
        let with = main(&mut app, &mut clock);
        band(&mut app, None);
        let without = main(&mut app, &mut clock);
        band(&mut app, Some(40.0));
        clock.frame(&mut app);
        println!("{garment}: the main pass {without:?} ms, {with:?} with the band");
        let zip = if garment == "pantaloni" { front } else { back };
        for fabric in [FabricPreset::Tela, FabricPreset::Jeans, FabricPreset::Seta] {
            edit(&mut app, Edit::SetFabric { fabric });
            clock.frame(&mut app);
            clock.until_still(&mut app);
            let key = format!("{fabric:?}").to_lowercase();
            for (name, mm, eye) in [
                ("intero", 40.0, Eye::of(zip)),
                ("vicino", 40.0, near(zip, 5.0, [0.5, 0.42])),
                ("macro", 40.0, near(zip, 16.0, [0.5, 0.41])),
                ("fianco", 40.0, near(left, 5.0, [0.5, 0.42])),
                (
                    "sopra",
                    40.0,
                    turned(near(zip, 6.0, [0.5, 0.42]), 60.0, 90.0),
                ),
                ("alto", 80.0, near(zip, 5.0, [0.5, 0.42])),
                ("alto-fianco", 80.0, near(left, 5.0, [0.5, 0.42])),
                ("basso", 20.0, near(zip, 5.0, [0.5, 0.42])),
            ] {
                band(&mut app, Some(mm));
                clock.frame(&mut app);
                let pixels = shot(&mut app, &mut clock, eye, BODY_GREY);
                write_bmp(&format!("{dir}/{garment}-{key}-{name}.bmp"), &pixels);
            }
        }
    }
}
