//! The garment of an `App` seen from a view, as pixels: shared by path by the tests that look
//! at the fabrics (`fabric_pixels.rs`, `finish_pixels.rs`), beside `common/drape_app.rs`.

use mou_core::camera::{FOV_Y_RAD, FRAMING_MARGIN};
use mou_core::{App, Command, ViewPreset};
use mou_render::wgpu;
use mou_render::{ClothStyle, FrameTarget};

use crate::drape_app::Clock;

pub const WIDTH: u32 = 900;
pub const HEIGHT: u32 = 1000;
/// The colour the body has in the images to look at.
pub const BODY_GREY: [f32; 4] = [0.55, 0.54, 0.53, 1.0];

/// Where the camera is: the sphere around the body in the image, from the side of a preset, turned by a drag of so many px (right, down), brought near
/// so many times about a point of the image (shares of its width and height).
#[derive(Clone, Copy)]
pub struct Eye {
    pub view: ViewPreset,
    pub turn: [f32; 2],
    pub zoom: f32,
    pub at: [f32; 2],
}

impl Eye {
    pub const fn of(view: ViewPreset) -> Self {
        Self {
            view,
            turn: [0.0; 2],
            zoom: 1.0,
            at: [0.5; 2],
        }
    }

    pub const fn near(view: ViewPreset, zoom: f32, at: [f32; 2]) -> Self {
        Self {
            view,
            turn: [0.0; 2],
            zoom,
            at,
        }
    }
}

pub fn read_pixels(app: &App) -> Vec<u8> {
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
pub fn write_bmp(path: &str, rgba: &[u8]) {
    let size = WIDTH * HEIGHT * 4;
    let mut bytes = Vec::with_capacity(54 + size as usize);
    bytes.extend_from_slice(b"BM");
    for v in [54 + size, 0, 54, 40] {
        bytes.extend_from_slice(&v.to_le_bytes());
    }
    bytes.extend_from_slice(&WIDTH.cast_signed().to_le_bytes());
    bytes.extend_from_slice(&(-HEIGHT.cast_signed()).to_le_bytes());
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

/// What `eye` sees, the body in `body`.
pub fn shot(app: &mut App, clock: &mut Clock, eye: Eye, body: [f32; 4]) -> Vec<u8> {
    let engine = app.engine_mut();
    // Twice: after a shot from near, the first keeps the zoom and the second shows the whole body.
    for _ in 0..2 {
        engine.submit(Command::CameraView { view: eye.view });
    }
    engine.submit(Command::CameraOrbit {
        dx_px: eye.turn[0],
        dy_px: eye.turn[1],
    });
    let size = engine.viewport().size_css();
    engine.process();
    // An upright image is framed nearer than that (D198): what these tests look at is given in
    // shares of the image as it was.
    let half = (0.5 * FOV_Y_RAD).tan() * (size.x / size.y).min(1.0);
    let radius = 0.5 * engine.body_bounds().size().length();
    let sphere = radius * FRAMING_MARGIN / half.atan().sin();
    engine.submit(Command::CameraZoom {
        factor: engine.camera().distance_mm / sphere,
        x_px: size.x * 0.5,
        y_px: size.y * 0.5,
    });
    engine.submit(Command::CameraZoom {
        factor: eye.zoom,
        x_px: size.x * eye.at[0],
        y_px: size.y * eye.at[1],
    });
    app.set_body_color(body);
    clock.frame(app);
    read_pixels(app)
}

/// The grey every fabric is photographed in, linear.
pub const GREY: f32 = 0.22;

/// `style` without its colour: the face in [`GREY`], every other colour as much lighter or
/// darker than the face as it was (on the square root of the luminance, near what the eye
/// judges), so that a light thread stays light and the weave keeps its contrast.
pub fn greyed(style: ClothStyle) -> ClothStyle {
    let light = |c: &[f32]| (0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]).sqrt();
    let face = light(&style.face);
    let grey = |c: &[f32]| (GREY.sqrt() + light(c) - face).clamp(0.0, 1.0).powi(2);
    let four = |c: [f32; 4]| {
        let g = grey(&c);
        [g, g, g, c[3]]
    };
    let mut out = style;
    out.face = four(style.face);
    out.back = four(style.back);
    out.yarn = four(style.yarn);
    out.trim.thread = four(style.trim.thread);
    out.zip.teeth = [grey(&style.zip.teeth); 3];
    out.zip.tape = [grey(&style.zip.tape); 3];
    out.zip.slider = [grey(&style.zip.slider); 3];
    out
}
