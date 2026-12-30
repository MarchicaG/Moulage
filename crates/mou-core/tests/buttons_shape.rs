//! How large the buttons are and where the edge of the lap is, measured on the image (M8, T8).
//!
//! The denim: its buttons are brass and the cloth is blue, so a button is where red is over blue.
//! The edge of a lap has the colours of the cloth: it is where the image stops changing when the
//! lap gets wider, the garment held still.
//!
//! `MOU_BUTTONS_DUMP=<folder>` writes the images measured as BMPs.
//!
//! Without a GPU adapter the tests print a warning and pass, unless `MOU_REQUIRE_GPU=1`.
#![cfg(all(feature = "gpu", not(target_arch = "wasm32")))]
#![allow(clippy::many_single_char_names)] // corners and shares of triangles

#[allow(dead_code)]
#[path = "common/drape_app.rs"]
mod drape_app;
#[allow(dead_code)]
#[path = "common/shot.rs"]
mod shot;

use drape_app::{Clock, app_sized, gpu_or_skip, positions};
use glam::{Vec2, Vec3};
use mou_core::{App, Command, CurveId, Edit, FabricPreset, GestureId, ViewPreset};
use mou_render::PhysicalSize;
use shot::{BODY_GREY, Eye, HEIGHT, WIDTH, read_pixels, shot, write_bmp};

const GUIDATA: &str = include_str!("../../../tests/golden/gonna-guidata/project.json");
const ZOOM: f32 = 14.0;
/// Two sizes of buttons, and the laps they have.
const NARROW: (u8, f32) = (14, 15.0);
const WIDE: (u8, f32) = (20, 20.0);

fn buttons(app: &mut App, mm: u8) {
    let engine = app.engine_mut();
    engine.submit(Command::SetButtons {
        curve: CurveId::CENTRE_FRONT,
        mm: Some(mm),
        gesture: GestureId(1),
    });
    engine.settle();
    assert_eq!(engine.scene().pattern.laps().held().count(), 1);
}

/// The skirt in denim with buttons of `mm`, at rest.
fn worn(size: u32, mm: u8) -> Option<(App, Clock)> {
    let gpu = gpu_or_skip()?;
    let mut app = app_sized(gpu, GUIDATA, PhysicalSize::new(WIDTH, HEIGHT), size);
    app.set_drape_speed(4.0);
    let engine = app.engine_mut();
    let fabric = FabricPreset::Jeans;
    engine.submit(Command::Edit {
        edit: Edit::SetFabric { fabric },
        gesture: None,
    });
    engine.submit(Command::SetWorn { on: true });
    buttons(&mut app, mm);
    let mut clock = Clock(0.0);
    clock.frame(&mut app);
    clock.until_still(&mut app);
    // What the fall still had on its way.
    for _ in 0..5 {
        clock.frame(&mut app);
    }
    Some((app, clock))
}

/// The pixel where `p` is seen.
fn pixel(app: &App, p: Vec3) -> Vec2 {
    let size = app.engine().viewport().size_css();
    let camera = app.engine().camera();
    let clip = camera.proj(size.x / size.y) * camera.view() * p.extend(1.0);
    let ndc = clip.truncate() / clip.w;
    Vec2::new(
        f32::midpoint(ndc.x, 1.0) * size.x,
        (1.0 - ndc.y) * 0.5 * size.y,
    )
}

/// The view from the front with `p` in the middle, [`ZOOM`] times nearer.
fn near(app: &mut App, clock: &mut Clock, p: Vec3) -> Vec<u8> {
    shot(app, clock, Eye::of(ViewPreset::Front), BODY_GREY);
    let share = pixel(app, p) / app.engine().viewport().size_css();
    let at = (share * ZOOM - 0.5) / (ZOOM - 1.0);
    let eye = Eye::near(ViewPreset::Front, ZOOM, at.to_array());
    shot(app, clock, eye, BODY_GREY);
    clock.steady(app, BODY_GREY, read_pixels)
}

fn dump(name: &str, pixels: &[u8]) {
    if let Ok(dir) = std::env::var("MOU_BUTTONS_DUMP") {
        write_bmp(&format!("{dir}/misura-{name}.bmp"), pixels);
    }
}

fn at(pixels: &[u8], x: u32, y: u32) -> [i32; 3] {
    let from = ((y * WIDTH + x) * 4) as usize;
    [0, 1, 2].map(|k| i32::from(pixels[from + k]))
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss
)] // inside the image
fn whole(x: f32) -> u32 {
    assert!(x >= 0.0 && x < HEIGHT as f32, "{x} is off the image");
    x as u32
}

/// The place of button `k` on the cloth, and the way up the cloth there.
fn place(app: &App, at: &[Vec3], k: usize) -> (Vec3, Vec3) {
    let b = app.engine().scene().drape.buttons().buttons[k];
    let [p, q, r, s] = b.at.map(|v| at[v as usize]);
    let each = [p, q, r, s].into_iter().zip(b.share);
    (each.map(|(p, w)| p * w).sum(), (p - q + r - s).normalize())
}

/// How far from the centre the cloth seen at `spot` is, mm on the flat piece: a tight skirt is
/// drawn out, and the lap with it. Above 0 on the left of the wearer. Of the garment alone,
/// whatever the ribbons say.
fn from_the_centre(app: &App, on: &[Vec3], spot: Vec2) -> Option<f32> {
    let drape = &app.engine().scene().drape;
    let garment = drape.garment()?;
    let uv = |v: u32| Vec2::from(garment.rest[v as usize].uv);
    let mut best: Option<(f32, f32)> = None;
    for t in garment.indices.as_chunks::<3>().0 {
        let [a, b, c] = t.map(|v| pixel(app, on[v as usize]));
        let area = (b - a).perp_dot(c - a);
        let second = (spot - a).perp_dot(c - a) / area;
        let third = (b - a).perp_dot(spot - a) / area;
        let share = [1.0 - second - third, second, third];
        if !share.iter().all(|w| *w >= 0.0) {
            continue;
        }
        let at: Vec3 = t.iter().zip(share).map(|(&v, w)| on[v as usize] * w).sum();
        if best.is_some_and(|(z, _)| z > at.z) {
            continue;
        }
        // The centre of that half, from the first button to the last.
        let half = 2 * usize::from(at.x > 0.0);
        let buttons = &drape.buttons().buttons;
        let [first, last] = [&buttons[0], &buttons[buttons.len() - 1]].map(|b| {
            // The half above is the right one of the wearer.
            uv(b.at[half])
        });
        let flat: Vec2 = t.iter().zip(share).map(|(&v, w)| uv(v) * w).sum();
        let off = (last - first).normalize().perp_dot(flat - first).abs();
        best = Some((at.z, off * at.x.signum()));
    }
    best.map(|b| b.1)
}

/// Every button is as wide as asked, half a millimetre more or less on its radius.
#[test]
fn a_button_is_as_wide_as_asked() {
    for size in [38, 46, 54] {
        for (mm, _) in [NARROW, WIDE] {
            let Some((mut app, mut clock)) = worn(size, mm) else {
                return;
            };
            let on = positions(&app);
            let (centre, up) = place(&app, &on, 1);
            let image = near(&mut app, &mut clock, centre);
            dump(&format!("{size}-{mm}"), &image);
            // Straight down through its middle: the buttonhole and the stitches are beside.
            let brass = |y: u32| {
                let [r, _, b] = at(&image, WIDTH / 2, y);
                r > b
            };
            let middle = whole(pixel(&app, centre).y);
            assert!(brass(middle), "{size} {mm}: no button in the middle");
            let top = (0..middle).rev().find(|&y| !brass(y)).expect("an end") + 1;
            let bottom = (middle..HEIGHT).find(|&y| !brass(y)).expect("an end");
            // A millimetre up the cloth there, in pixels.
            let mm_px =
                0.1 * pixel(&app, centre + 5.0 * up).distance(pixel(&app, centre - 5.0 * up));
            #[expect(clippy::cast_precision_loss)] // a few hundred
            let radius = 0.5 * (bottom - top) as f32 / mm_px;
            println!(
                "{size}: a button of {mm} mm has a radius of {radius:.2} mm, {mm_px:.2} px each"
            );
            let asked = 0.5 * f32::from(mm);
            assert!((radius - asked).abs() < 0.5, "{size} {mm}: {radius}");
        }
    }
}

/// The edge of the lap is `e` from the centre, a millimetre more or less, on the left of the
/// wearer; on her right there is nothing.
#[test]
fn the_edge_of_the_lap_is_where_the_paper_says() {
    for size in [38, 46, 54] {
        let Some((mut app, mut clock)) = worn(size, NARROW.0) else {
            return;
        };
        let on = positions(&app);
        // Between two buttons, of either size: a third of the way.
        let [a, b] = [1, 2].map(|k| place(&app, &on, k).0);
        let spot = a.lerp(b, 0.5);
        let narrow = near(&mut app, &mut clock, spot);
        buttons(&mut app, WIDE.0);
        // No time passes: nothing falls, only what is drawn is another.
        clock.tick(&mut app, 0.0);
        let wide = read_pixels(&app);
        assert!(positions(&app) == on, "{size}: the garment moved");
        dump(&format!("{size}-bordo"), &wide);
        let y = whole(pixel(&app, spot).y);
        // Rows clear of the buttons and the buttonholes, 10 mm in all.
        let mm_px = pixel(&app, spot + 0.5 * Vec3::X).x - pixel(&app, spot - 0.5 * Vec3::X).x;
        let half = whole(5.0 * mm_px);
        let changed = |x: &u32| {
            let differs = |y: &u32| {
                let (p, q) = (at(&narrow, *x, *y), at(&wide, *x, *y));
                p.iter().zip(q).any(|(p, q)| p.abs_diff(q) > 3)
            };
            (y - half..y + half).filter(differs).count() > half as usize / 2
        };
        let columns: Vec<u32> = (0..WIDTH).filter(changed).collect();
        let (Some(&first), Some(&last)) = (columns.first(), columns.last()) else {
            panic!("{size}: nothing changed");
        };
        #[expect(clippy::cast_precision_loss)] // a few hundred
        let [first, last] = [first, last + 1].map(|x| {
            let seen = Vec2::new(x as f32, y as f32);
            from_the_centre(&app, &on, seen).expect("the skirt is there")
        });
        println!("{size}: the image changes from {first:.2} to {last:.2} mm of cloth");
        // The wearer looks at us: her left is on the right of the image.
        assert!((last - WIDE.1).abs() < 1.0, "{size}: the edge at {last}");
        assert!(first > 0.0, "{size}: something on the other side, {first}");
    }
}
