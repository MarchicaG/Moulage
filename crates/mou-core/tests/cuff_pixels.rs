//! The cuffs seen on the garment as worn (M10, T8).
//!
//! `MOU_CUFF_DUMP=<folder>` writes the views to look at as BMPs.
//!
//! Without a GPU adapter the tests print a warning and pass, unless `MOU_REQUIRE_GPU=1`.
#![cfg(all(feature = "gpu", not(target_arch = "wasm32")))]

#[allow(dead_code)]
#[path = "common/cuffed.rs"]
mod cuffed;
#[allow(dead_code)]
#[path = "common/drape_app.rs"]
mod drape_app;
#[allow(dead_code)]
#[path = "common/shot.rs"]
mod shot;

use cuffed::{LONG, LONG_GATHERED, SHIRT, Sleeved};
use drape_app::{Clock, app_sized, gpu_or_skip};
use mou_core::scene::worn_band::CUFF_BUTTON_AT_MM;
use mou_core::{App, Command, EdgeKey, Edit, Engine, GestureId, Mode, ViewPreset};
use mou_render::PhysicalSize;
use shot::{BODY_GREY, Eye, HEIGHT, WIDTH, shot, write_bmp};

/// The colour the body has when it is looked for: nothing else is as green.
const GREEN: [f32; 4] = [0.02, 0.9, 0.02, 1.0];

/// `garment` at `size` with cuffs `mm` high beyond the line, worn, at rest.
fn worn(garment: Sleeved, size: u32, mm: Option<f64>) -> Option<(App, Clock)> {
    worn_with(garment, size, |engine| {
        cuffed::cuff(engine, garment.end, mm);
    })
}

/// The same with the tap of the app: the line goes up the arm by the height of the cuff.
fn tapped(garment: Sleeved, size: u32, mm: f64) -> Option<(App, Clock)> {
    worn_with(garment, size, |engine| {
        let (curve, mm, gesture) = (garment.end, Some(mm), GestureId(40));
        engine.submit(Command::SetCuff { curve, mm, gesture });
        engine.submit(Command::EndGesture { gesture });
        cuffed::settle(engine);
    })
}

fn worn_with(garment: Sleeved, size: u32, cuff: impl Fn(&mut Engine)) -> Option<(App, Clock)> {
    let gpu = gpu_or_skip()?;
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/golden");
    let json = std::fs::read_to_string(root.join(garment.name).join("project.json"));
    let json = json.expect("a golden garment");
    let mut app = app_sized(gpu, &json, PhysicalSize::new(WIDTH, HEIGHT), size);
    app.set_drape_speed(4.0);
    let engine = app.engine_mut();
    let mode = Mode::Pattern;
    engine.submit(Command::SetMode { mode });
    cuffed::settle(engine);
    if garment.gathered {
        for piece in cuffed::sleeves(engine, garment.end) {
            let (curve, on) = (garment.end, true);
            let edge = EdgeKey { piece, curve };
            cuffed::edit(engine, Edit::SetEdgeGathered { edge, on });
        }
    }
    cuff(engine);
    engine.submit(Command::SetWorn { on: true });
    let mut clock = Clock(0.0);
    clock.frame(&mut app);
    clock.until_still(&mut app);
    Some((app, clock))
}

/// Near the point `spot` of the image.
fn near(view: ViewPreset, zoom: f32, spot: [f32; 2]) -> Eye {
    Eye::near(view, zoom, spot.map(|s| (s * zoom - 0.5) / (zoom - 1.0)))
}

/// From the front, the side and behind.
fn views(garment: Sleeved) -> [(&'static str, Eye); 3] {
    let spots = if garment.name == SHIRT.name {
        [[0.61, 0.363], [0.545, 0.34], [0.395, 0.345]]
    } else {
        [[0.70, 0.436], [0.47, 0.43], [0.31, 0.44]]
    };
    let sides = [ViewPreset::Front, ViewPreset::Left, ViewPreset::Back];
    let names = ["davanti", "lato", "dietro"];
    std::array::from_fn(|k| (names[k], near(sides[k], 9.0, spots[k])))
}

fn is_green(px: &[u8]) -> bool {
    let [r, g, b] = [px[0], px[1], px[2]].map(i32::from);
    g > 2 * r.max(b) && g > 60
}

/// The button of the shader is where the data says.
#[test]
fn the_button_is_where_the_data_says() {
    let shader = include_str!("../../mou-render/src/shaders/band.wgsl");
    let line = format!("const CUFF_BUTTON_AT: f32 = {CUFF_BUTTON_AT_MM:.1};");
    assert!(shader.contains(&line), "{line}");
}

/// A cuff covers the arm that came out of the sleeve there, and in the middle of it no skin is seen:
/// neither through it nor between it and the sleeve.
#[test]
fn the_cuff_covers_the_arm() {
    for size in [38, 46, 54] {
        let Some((mut bare, mut clock)) = worn(SHIRT, size, None) else {
            return;
        };
        let Some((mut app, mut other)) = worn(SHIRT, size, Some(60.0)) else {
            return;
        };
        for (name, eye) in views(SHIRT) {
            let before = shot(&mut bare, &mut clock, eye, GREEN);
            let after = shot(&mut app, &mut other, eye, GREEN);
            let pairs = before
                .as_chunks::<4>()
                .0
                .iter()
                .zip(after.as_chunks::<4>().0);
            let green: Vec<[bool; 2]> = pairs.map(|(a, b)| [is_green(a), is_green(b)]).collect();
            let covered = green.iter().filter(|g| g[0] && !g[1]).count();
            // Skin with cloth to its left and right, above and below, a few pixels off: a hole.
            let (w, h) = (WIDTH as usize, HEIGHT as usize);
            let far = 6;
            let hole = |x: usize, y: usize| {
                let cloth = |x: usize, y: usize| {
                    let k = y * w + x;
                    !green[k][1] && green[k][0]
                };
                green[y * w + x][1]
                    && cloth(x - far, y)
                    && cloth(x + far, y)
                    && cloth(x, y - far)
                    && cloth(x, y + far)
            };
            let holes = (far..h - far)
                .flat_map(|y| (far..w - far).map(move |x| (x, y)))
                .filter(|&(x, y)| hole(x, y))
                .count();
            println!("{size} {name}: {covered} pixels of skin covered, {holes} seen through");
            assert!(covered > 20_000, "{size} {name}: {covered}");
            assert_eq!(holes, 0, "{size} {name}");
        }
    }
}

/// The cuff put by the app ends where the sleeve was drawn: it hides hardly more of the hand than the
/// sleeve without it, where one beyond the line hides half of it.
#[test]
fn the_hand_is_free() {
    for size in [38, 44, 54] {
        let mut seen = Vec::new();
        for k in 0..3 {
            let app = match k {
                0 => worn(LONG, size, None),
                1 => tapped(LONG, size, 60.0),
                _ => worn(LONG, size, Some(60.0)),
            };
            let Some((mut app, mut clock)) = app else {
                return;
            };
            seen.push(views(LONG).map(|(_, eye)| shot(&mut app, &mut clock, eye, GREEN)));
        }
        let hidden = |by: usize, view: usize| {
            let pairs =
                (seen[0][view].as_chunks::<4>().0.iter()).zip(seen[by][view].as_chunks::<4>().0);
            pairs.filter(|&(a, b)| is_green(a) && !is_green(b)).count()
        };
        // Not from the side, where a wide cuff is in front of the hip; from behind it hangs in front of
        // the thumb. Two sevenths from behind, where it was a quarter while the sleeve above the cuff
        // was crushed flat (`mou_sim::cpu::BUCKLE_MM2`): the cuff ends where it did and hangs rounder,
        // at 54 5,864 pixels of 22,354 (26.2%) where they were 5,273 of 22,790.
        for (view, [part, of]) in [(0, [10, 1]), (2, [7, 2])] {
            let (own, beyond) = (hidden(1, view), hidden(2, view));
            println!("{size} {view}: {own} pixels of the hand hidden, {beyond} beyond the line");
            assert!(beyond > 5_000, "{size} {view}: {beyond}");
            assert!(own * part < beyond * of, "{size} {view}: {own} of {beyond}");
        }
    }
}

/// What two cuffs cost in the pass that draws the scene, with and without them one after the other. The
/// limit is that of `gpu/main` (docs/PLAN.md); the machine may be shared.
#[test]
fn the_cuffs_are_cheap() {
    const MAIN_MS: f32 = 6.0;
    let apps = [None, Some(60.0)].map(|mm| worn(SHIRT, 46, mm));
    let [Some(mut bare), Some(mut cuffed)] = apps else {
        return;
    };
    let main = |(app, clock): &mut (App, Clock)| {
        app.set_gpu_timing(true);
        shot(app, clock, Eye::of(ViewPreset::Front), BODY_GREY);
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
        both[1].extend(main(&mut cuffed));
    }
    println!(
        "main without the cuffs {:.2?} ms, with them {:.2?}",
        both[0], both[1]
    );
    // The least of five: what the rest of the machine does only adds.
    if let Some(ms) = both[1].iter().copied().reduce(f32::min) {
        assert!(ms < MAIN_MS, "{ms} ms");
    }
}

/// The views to look at.
#[test]
fn dump() {
    let Ok(folder) = std::env::var("MOU_CUFF_DUMP") else {
        return;
    };
    for garment in [SHIRT, LONG, LONG_GATHERED] {
        for size in [38, 44, 54] {
            let Some((mut app, mut clock)) = tapped(garment, size, 60.0) else {
                return;
            };
            let gathered = if garment.gathered { "-arricciata" } else { "" };
            for (name, eye) in views(garment) {
                let image = shot(&mut app, &mut clock, eye, BODY_GREY);
                let path = format!(
                    "{folder}/polsino-{}{gathered}-{size}-{name}.bmp",
                    garment.name
                );
                write_bmp(&path, &image);
            }
        }
    }
}
