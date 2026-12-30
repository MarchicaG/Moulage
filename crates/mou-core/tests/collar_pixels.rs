//! The shirt collar seen on the garment as worn (M10, T8).
//!
//! `MOU_COLLAR_DUMP=<folder>` writes the views to look at as BMPs.
//!
//! Without a GPU adapter the tests print a warning and pass, unless `MOU_REQUIRE_GPU=1`.
#![cfg(all(feature = "gpu", not(target_arch = "wasm32")))]

#[allow(dead_code)]
#[path = "common/collared.rs"]
mod collared;
#[allow(dead_code)]
#[path = "common/drape_app.rs"]
mod drape_app;
#[allow(dead_code)]
#[path = "common/shot.rs"]
mod shot;

use drape_app::{Clock, app_sized, gpu_or_skip};
use mou_core::scene::worn_collar::WAY_POINTS;
use mou_core::{App, Command, ViewPreset};
use mou_render::PhysicalSize;
use shot::{BODY_GREY, Eye, HEIGHT, WIDTH, shot, write_bmp};

/// The skin a collar covers in every view near it, pixels.
const SKIN_COVERED: usize = 1_000;
/// The colour the body has when it is looked for: nothing else is as green.
const GREEN: [f32; 4] = [0.02, 0.9, 0.02, 1.0];

/// `camicetta` at `size` worn, at rest, with its collar or without.
fn worn(size: u32, collar: bool) -> Option<(App, Clock)> {
    let gpu = gpu_or_skip()?;
    let json = collared::golden("camicetta");
    let mut app = app_sized(gpu, &json, PhysicalSize::new(WIDTH, HEIGHT), size);
    app.set_drape_speed(4.0);
    let engine = app.engine_mut();
    engine.submit(Command::SetWorn { on: true });
    collared::settle(engine);
    if collar {
        collared::put(engine);
    }
    let mut clock = Clock(0.0);
    clock.frame(&mut app);
    clock.until_still(&mut app);
    let heads = app.engine().scene().drape.collars().heads.len();
    assert_eq!(heads, usize::from(collar));
    Some((app, clock))
}

/// Near the neck, so that it is in the middle of the image.
fn near(view: ViewPreset, turn: [f32; 2], zoom: f32) -> Eye {
    let at = [0.5, 0.255].map(|s: f32| (s * zoom - 0.5) / (zoom - 1.0));
    Eye {
        turn,
        ..Eye::near(view, zoom, at)
    }
}

fn views() -> [(&'static str, Eye); 7] {
    let front = ViewPreset::Front;
    [
        ("intero", Eye::of(front)),
        ("davanti", near(front, [0.0, 0.0], 6.0)),
        ("trequarti", near(front, [110.0, 0.0], 6.0)),
        ("lato", near(ViewPreset::Left, [0.0, 0.0], 6.0)),
        ("dietro", near(ViewPreset::Back, [0.0, 0.0], 6.0)),
        ("alto", near(front, [0.0, 60.0], 6.0)),
        ("vicino", near(front, [0.0, 0.0], 12.0)),
    ]
}

fn at(pixels: &[u8], x: u32, y: u32) -> &[u8] {
    &pixels[((y * WIDTH + x) * 4) as usize..][..4]
}

fn is_green(px: &[u8]) -> bool {
    let [r, g, b] = [px[0], px[1], px[2]].map(i32::from);
    g > 2 * r.max(b) && g > 60
}

/// The shader reckons with the data as they are laid.
#[test]
fn the_shader_knows_the_data() {
    let shader = include_str!("../../mou-render/src/shaders/collar.wgsl");
    let line = format!("const WAY_POINTS: u32 = {WAY_POINTS}u;");
    assert!(shader.contains(&line), "{line}");
}

/// From any side the skin is seen over the collar and never through it: on the skin that the neckline
/// left bare, a column of the image that has come down from the neck to the collar stays on it.
#[test]
fn no_skin_comes_through_the_collar() {
    for size in [38, 46, 54] {
        let apps = [false, true].map(|collar| worn(size, collar));
        let [Some((mut bare, mut clock)), Some((mut app, mut other))] = apps else {
            return;
        };
        for (name, eye) in views().into_iter().skip(1) {
            let before = shot(&mut bare, &mut clock, eye, GREEN);
            let after = shot(&mut app, &mut other, eye, GREEN);
            let (mut covered, mut through) = (0, 0);
            for x in 0..WIDTH {
                // The neck, down to the edge of the neckline.
                let skin = |y: &u32| is_green(at(&before, x, *y));
                let own: Vec<u32> = (0..HEIGHT).skip_while(|y| !skin(y)).collect();
                let own: Vec<u32> = own.into_iter().take_while(skin).collect();
                let hidden = |y: &&u32| !is_green(at(&after, x, **y));
                covered += own.iter().filter(hidden).count();
                let last = own.iter().rfind(|y| is_green(at(&after, x, **y)));
                let above = own.iter().take_while(|y| last.is_some_and(|l| *y < l));
                through += above.filter(hidden).count();
            }
            println!("{size} {name}: {covered} pixels of skin covered, {through} with skin below");
            assert!(covered > SKIN_COVERED, "{size} {name}: {covered}");
            // The edge of the far side against the neck is smoothed.
            assert!(
                through * 200 < covered,
                "{size} {name}: {through} of {covered}"
            );
        }
    }
}

/// What the collar costs in the pass that draws the scene, with and without it one after the other. The
/// limit is that of `gpu/main` (docs/PLAN.md); the machine may be shared.
#[test]
fn the_collar_is_cheap() {
    const MAIN_MS: f32 = 6.0;
    let apps = [false, true].map(|collar| worn(46, collar));
    let [Some(mut bare), Some(mut dressed)] = apps else {
        return;
    };
    let main = |(app, clock): &mut (App, Clock)| {
        app.set_gpu_timing(true);
        shot(app, clock, views()[1].1, BODY_GREY);
        let mut ms = Vec::new();
        for _ in 0..60 {
            app.engine_mut().submit(Command::CameraOrbit {
                dx_px: 1.0,
                dy_px: 0.0,
            });
            clock.frame(app);
            let timings = app.pass_timings().iter();
            ms.extend(timings.filter(|t| t.label == "main").map(|t| t.gpu_ms));
        }
        ms.sort_by(f32::total_cmp);
        ms.get(ms.len() / 2).copied()
    };
    let mut both = [Vec::new(), Vec::new()];
    for _ in 0..5 {
        both[0].extend(main(&mut bare));
        both[1].extend(main(&mut dressed));
    }
    println!(
        "main without the collar {:.2?} ms, with it {:.2?}",
        both[0], both[1]
    );
    // The least of five: what the rest of the machine does only adds.
    let least = |v: &[f32]| v.iter().copied().reduce(f32::min);
    if let Some(ms) = least(&both[1]) {
        assert!(ms < MAIN_MS, "{ms} ms");
    }
}

/// The views to look at.
#[test]
fn dump() {
    let Ok(folder) = std::env::var("MOU_COLLAR_DUMP") else {
        return;
    };
    for size in [38, 44, 54] {
        let Some((mut app, mut clock)) = worn(size, true) else {
            return;
        };
        for (name, eye) in views() {
            let image = shot(&mut app, &mut clock, eye, BODY_GREY);
            write_bmp(&format!("{folder}/colletto-{size}-{name}.bmp"), &image);
        }
    }
}
