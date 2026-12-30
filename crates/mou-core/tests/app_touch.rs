//! The contact of cloth on cloth in the product (AC-T07): the dress of the golden `abito` at
//! size 44 worn through `App`, from the pose to rest.
//!
//! - With the contact, as the product runs it, no two triangles cross at rest
//!   (`mou_sim::cross`, exact), and the garment comes to rest by itself; without it, many do.
//! - "Rimetti addosso" gives the same bytes: the lists of the fall before are forgotten.
//! - Another fabric poses the garment again (D201) with the contact on, and none cross at the
//!   new rest.
//! - At rest no step is run.
//!
//! That a frame makes no buffer and no bind group is in `app_cloth_no_alloc`; that a device
//! without room for the contact wears the garment without it, in `app_cloth`.
//!
//! ```text
//! cargo test -p mou-core --release --test app_touch -- --nocapture
//! ```
//!
//! `MOU_TOUCH_DUMP=<folder>` with `--ignored` writes the dress and the wheel skirt at rest,
//! without the contact and with it, as BMP images to look at.
//!
//! Without a GPU adapter the tests print a warning and pass, unless `MOU_REQUIRE_GPU=1` is set.
#![cfg(all(feature = "gpu", not(target_arch = "wasm32")))]

#[allow(dead_code)]
#[path = "common/drape_app.rs"]
mod drape_app;

use drape_app::{Clock, app_sized, gpu_or_skip, positions};
use mou_core::edit::Edit;
use mou_core::scene::drape::DRAPE_TOUCH;
use mou_core::{App, Command, FabricPreset, GestureId, ViewPreset};
use mou_render::{FrameTarget, PhysicalSize, wgpu};
use mou_sim::cross::{CrossWork, crossings, weld_classes};

const ABITO: &str = include_str!("../../../tests/golden/abito/project.json");

const GONNA_RUOTA: &str = include_str!("../../../tests/golden/gonna-ruota/project.json");

/// Four steps a frame: the same rest to the step, a quarter of the frames.
const SPEED: f32 = 4.0;

fn dress() -> Option<App> {
    dress_at(44)
}

fn dress_at(size: u32) -> Option<App> {
    let mut app = app_sized(gpu_or_skip()?, ABITO, PhysicalSize::new(128, 128), size);
    app.set_drape_speed(SPEED);
    Some(app)
}

/// The pairs of triangles of the garment of `app` that cross where it is.
fn crossed(app: &App) -> u32 {
    let garment = app.engine().scene().drape.garment().expect("worn");
    let at: Vec<[f32; 4]> = positions(app)
        .iter()
        .map(|p| [p.x, p.y, p.z, 0.0])
        .collect();
    assert!(at.iter().flatten().all(|x| x.is_finite()));
    let mut weld = Vec::new();
    weld_classes(garment.vertex_count(), &garment.links, &mut weld);
    crossings(&at, &garment.indices, &weld, &mut CrossWork::new()).pairs
}

fn touches(app: &App) -> bool {
    app.cloth().expect("the device simulates").touches()
}

#[test]
fn the_dress_worn_does_not_cross_itself() {
    const { assert!(DRAPE_TOUCH, "the product runs the contact") };
    let Some(mut app) = dress() else { return };
    let mut clock = Clock(0.0);
    app.engine_mut().submit(Command::SetWorn { on: true });
    clock.until_still(&mut app);
    let (steps, rest) = app.cloth_steps();
    println!(
        "abito 44, contact on: {} pairs cross, rest at {rest:?}",
        crossed(&app)
    );
    assert!(touches(&app), "the contact is on");
    assert!(!app.cloth_given_up(), "at rest by itself");
    assert_eq!(crossed(&app), 0);

    // At rest nothing is stepped.
    for _ in 0..30 {
        clock.frame(&mut app);
    }
    assert_eq!(app.cloth_steps().0, steps);

    // Put on again: the same fall, so nothing of the one before was remembered.
    let first = positions(&app);
    app.engine_mut().submit(Command::Redrape {});
    clock.frame(&mut app);
    clock.until_still(&mut app);
    assert_eq!(app.cloth_steps().1, rest, "put on again");
    assert!(first == positions(&app), "put on again: the same bytes");

    // Another fabric: posed again, with the contact on.
    app.engine_mut().submit(Command::Edit {
        edit: Edit::SetFabric {
            fabric: FabricPreset::Seta,
        },
        gesture: Some(GestureId(1)),
    });
    clock.frame(&mut app);
    clock.until_still(&mut app);
    assert!(touches(&app), "silk: the contact is on");
    println!(
        "abito 44, changed to silk: {} pairs cross, rest at {:?}",
        crossed(&app),
        app.cloth_steps().1
    );
    assert!(!app.cloth_given_up(), "silk: at rest by itself");
    assert_eq!(crossed(&app), 0, "silk");
}

/// The test of the test: without the contact the fall of the dress crosses, in a fabric that
/// lets it. In silk it does at every size of `fabric_hold.rs` (338, 374 and 154 pairs at 38, 44
/// and 54). In Tela at 44 it did, with the back of the skirt folded under the front at the
/// side seam, until the two pieces of that seam were cut like a chessboard (D188); 38 did until
/// the points of the breasts were made blunt (D203).
#[test]
fn without_the_contact_the_dress_crosses_itself() {
    let Some(mut app) = dress_at(44) else {
        return;
    };
    app.set_drape_touch(false);
    app.engine_mut().submit(Command::Edit {
        edit: Edit::SetFabric {
            fabric: FabricPreset::Seta,
        },
        gesture: Some(GestureId(1)),
    });
    let mut clock = Clock(0.0);
    app.engine_mut().submit(Command::SetWorn { on: true });
    clock.until_still(&mut app);
    println!(
        "abito 44 in silk, contact off: {} pairs cross, rest at {:?}",
        crossed(&app),
        app.cloth_steps().1
    );
    assert!(!touches(&app));
    assert!(crossed(&app) > 0);
}

/// The size of the images, pixels: a row is a whole number of 256 bytes.
const IMAGE: PhysicalSize = PhysicalSize::new(768, 1024);

fn read_pixels(app: &App) -> Vec<u8> {
    let FrameTarget::Offscreen(target) = app.target() else {
        unreachable!("the test draws offscreen")
    };
    let gpu = app.gpu();
    let mut encoder = gpu
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    target.copy_to_readback(&mut encoder);
    gpu.queue.submit([encoder.finish()]);
    pollster::block_on(target.read_pixels(gpu)).expect("readback")
}

/// A 32-bit BMP of the RGBA rows, top row first.
fn write_bmp(path: &str, rgba: &[u8]) {
    let size = IMAGE.width * IMAGE.height * 4;
    let mut bytes = Vec::with_capacity(54 + size as usize);
    bytes.extend_from_slice(b"BM");
    for v in [54 + size, 0, 54, 40, IMAGE.width] {
        bytes.extend_from_slice(&v.to_le_bytes());
    }
    bytes.extend_from_slice(&(-IMAGE.height.cast_signed()).to_le_bytes());
    bytes.extend_from_slice(&1_u16.to_le_bytes());
    bytes.extend_from_slice(&32_u16.to_le_bytes());
    for v in [0, size, 2835, 2835, 0, 0] {
        bytes.extend_from_slice(&v.to_le_bytes());
    }
    for px in rgba.as_chunks::<4>().0 {
        bytes.extend_from_slice(&[px[2], px[1], px[0], 255]);
    }
    std::fs::write(path, bytes).expect("write the image");
}

#[test]
#[ignore = "images to look at, with MOU_TOUCH_DUMP=<folder>"]
fn the_sides_before_and_after_are_drawn() {
    let Ok(dir) = std::env::var("MOU_TOUCH_DUMP") else {
        return;
    };
    for (what, json) in [("abito", ABITO), ("gonna-ruota", GONNA_RUOTA)] {
        for (when, on) in [("prima", false), ("dopo", true)] {
            let Some(gpu) = gpu_or_skip() else { return };
            let mut app = app_sized(gpu, json, IMAGE, 44);
            app.set_drape_speed(SPEED);
            app.set_drape_touch(on);
            app.engine_mut().submit(Command::SetWorn { on: true });
            let mut clock = Clock(0.0);
            clock.until_still(&mut app);
            println!("{what}, {when}: {} pairs cross", crossed(&app));
            // The side seam from the front, from the side and from half way, near.
            for (view, preset, turn, zoom) in [
                ("davanti", ViewPreset::Front, 0.0, 1.0),
                ("fianco", ViewPreset::Left, 0.0, 1.0),
                ("tre-quarti", ViewPreset::Front, -180.0, 1.0),
                ("dietro", ViewPreset::Back, 0.0, 1.0),
                ("fianco-vicino", ViewPreset::Left, 0.0, 1.9),
            ] {
                let engine = app.engine_mut();
                engine.submit(Command::CameraView { view: preset });
                engine.submit(Command::CameraOrbit {
                    dx_px: turn,
                    dy_px: 0.0,
                });
                engine.submit(Command::CameraZoom {
                    factor: zoom,
                    x_px: 384.0,
                    y_px: 640.0,
                });
                for _ in 0..60 {
                    clock.frame(&mut app);
                }
                write_bmp(
                    &format!("{dir}/{what}-{view}-{when}.bmp"),
                    &read_pixels(&app),
                );
            }
        }
    }
}
