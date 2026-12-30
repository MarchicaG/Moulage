//! The reference lit by the guide (`HighlightReference`, M5-T01) cannot be missed: on the
//! empty document in the lines mode, seen from the front, the hips line shows in its own
//! light yellow, three times as thick as the other references.
//!
//! - **Lit**: pixels of the guide colour appear, a good many of them (a line across the body).
//! - **Off**: none, and the image is that of the document never lit.
//! - **Others**: the pixels away from the hips line (more than the halo) do not change.
//!
//! Without a GPU adapter the test prints a warning and passes, unless `MOU_REQUIRE_GPU=1`.
#![cfg(all(feature = "gpu", not(target_arch = "wasm32")))]
#![allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]

#[allow(dead_code)]
#[path = "common/drape_app.rs"]
mod drape_app;

use drape_app::{Clock, app_sized, gpu_or_skip};
use mou_core::{App, Command, Mode, RefLineKey, theme};
use mou_render::wgpu;
use mou_render::{FrameTarget, PhysicalSize};

const ABITO: &str = include_str!("../../../tests/golden/abito/project.json");
const SIDE: u32 = 384;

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

/// The image with `line` lit, once the GPU draws it the same way every time
/// ([`Clock::steady`]): the comparisons below stay exact.
fn shot(app: &mut App, clock: &mut Clock, line: Option<RefLineKey>) -> Vec<u8> {
    app.engine_mut()
        .submit(Command::HighlightReference { line });
    app.engine_mut().settle();
    for _ in 0..3 {
        clock.frame(app);
    }
    clock.steady(app, theme::BODY, read_pixels)
}

/// Pixels close to the guide colour in sRGB (about 255, 243, 160).
fn guide_pixels(img: &[u8]) -> Vec<(u32, u32)> {
    img.as_chunks::<4>()
        .0
        .iter()
        .enumerate()
        .filter(|(_, p)| p[0] > 235 && p[1] > 220 && (130..190).contains(&p[2]))
        .map(|(k, _)| (k as u32 % SIDE, k as u32 / SIDE))
        .collect()
}

#[test]
fn the_lit_reference_stands_out() {
    let Some(gpu) = gpu_or_skip() else { return };
    let mut app = app_sized(gpu, ABITO, PhysicalSize::new(SIDE, SIDE), 38);
    app.engine_mut()
        .submit(Command::SetMode { mode: Mode::Lines });
    let mut clock = Clock(0.0);
    let off = shot(&mut app, &mut clock, None);
    assert!(guide_pixels(&off).is_empty(), "no guide colour when off");
    let lit = shot(&mut app, &mut clock, Some(RefLineKey::Hips));
    let found = guide_pixels(&lit);
    assert!(found.len() > 300, "only {} guide pixels", found.len());
    // The hips line is one band across the body: its pixels span few rows.
    let (top, bottom) = found
        .iter()
        .fold((u32::MAX, 0), |(t, b), &(_, y)| (t.min(y), b.max(y)));
    assert!(bottom - top < SIDE / 4, "rows {top}..{bottom}");
    // Off again: the image is the first one.
    let again = shot(&mut app, &mut clock, None);
    let trace = again
        .as_chunks::<4>()
        .0
        .iter()
        .zip(off.as_chunks::<4>().0)
        .filter(|(a, b)| a != b)
        .count();
    assert_eq!(
        trace, 0,
        "lighting then putting out leaves {trace} pixels changed"
    );
    // Other references: pixels far from the band (halo is 11 px) are unchanged.
    let (a, b) = (lit.as_chunks::<4>().0, off.as_chunks::<4>().0);
    let far = (0..SIDE * SIDE)
        .filter(|&k| {
            let (y, i) = (k / SIDE, k as usize);
            (y + 14 < top || y > bottom + 14) && a[i] != b[i]
        })
        .count();
    assert_eq!(far, 0, "{far} pixels changed away from the hips line");
}
