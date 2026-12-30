//! The ease is drawn as a translucent shell, never as a fatter body (M4-T33, D97): the body
//! seen from the front in the product (`App`), without a garment, at the ease 0 and 20 mm.
//!
//! - **The opaque body does not move with the ease.** The body is drawn in pure blue (the
//!   test hook `App::set_body_color`): a pixel whose blue stands well above its red and green
//!   shows the body, through the shell or not. Its silhouette at 20 mm is that at 0 but for
//!   the pixels on its edge (mixed by the multisampling), and outside it the shell shows.
//! - **The ease at 0 draws as before**: no shell, and the same image after a trip to 20 mm.
//! - **A line on the back stays hidden from the front**, at the ease 20 mm: the shell writes
//!   depth, so a line on the working surface behind the body does not show through the ring
//!   of the shell around the opaque silhouette.
//!
//! `MOU_PIXELS_DUMP=<folder>` writes every view as a BMP. Without a GPU adapter the tests
//! print a warning and pass, unless `MOU_REQUIRE_GPU=1` is set.
#![cfg(all(feature = "gpu", not(target_arch = "wasm32")))]
#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap
)]

#[allow(dead_code)]
#[path = "common/drape_app.rs"]
mod drape_app;

use drape_app::{Clock, gpu_or_skip};
use glam::Vec2;
use mou_core::{App, Command, Edit, Mode, ViewPreset, scene::curves};
use mou_render::wgpu;
use mou_render::{FrameTarget, OffscreenTarget, PhysicalSize};

/// Side of the square image, px: some 5 mm of body a pixel, the shell 4 px wide at 20 mm.
const SIDE: u32 = 384;
/// The body as the test draws it, linear RGBA: pure blue.
const BODY_KEY: [f32; 4] = [0.0, 0.0, 1.0, 1.0];
/// The most blue a pixel without the body has over [`SHELL_BLUE_PER_RED`] times its red,
/// linear: the background gives some 0.01, the shell over it a few hundredths at most (its
/// tint and the light's); the body, pure blue, at least 0.2 lit only by the ground, a little
/// over half of that under the edge of the shell.
const BODY_LINEAR: f32 = 0.06;
/// Blue per red of the shell's colour (`SHELL_COLOR` of `body.wgsl`), times the most the
/// cool sky tints it.
const SHELL_BLUE_PER_RED: f32 = 1.2;
/// A pixel shows the shell when it is this far from the background in some channel.
const SHELL_MARGIN: i32 = 6;
const EASE_MAX_MM: f32 = 20.0;
/// The ends of the line on the back stand this far inside its outline, px: on the ring of the
/// shell seen from the front, some 4 px wide at 20 mm.
const INSET_PX: u32 = 2;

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

/// An app with an empty document, the body at `form`, in `mode`, seen from the front.
fn app(form: f32, mode: Mode) -> Option<(App, Clock)> {
    let gpu = gpu_or_skip()?;
    let size = PhysicalSize::new(SIDE, SIDE);
    let target = FrameTarget::Offscreen(OffscreenTarget::new(&gpu, size));
    let mut app = App::new(gpu, target, size);
    app.set_body_color(BODY_KEY);
    let engine = app.engine_mut();
    engine.submit(Command::SetMode { mode });
    engine.submit(Command::Edit {
        edit: Edit::SetForm { amount: form },
        gesture: None,
    });
    engine.submit(Command::CameraView {
        view: ViewPreset::Front,
    });
    engine.settle();
    let mut clock = Clock(0.0);
    clock.frame(&mut app);
    Some((app, clock))
}

fn set_ease(app: &mut App, clock: &mut Clock, mm: f32) {
    let engine = app.engine_mut();
    engine.submit(Command::Edit {
        edit: Edit::SetEase { mm },
        gesture: None,
    });
    engine.settle();
    clock.frame(app);
}

/// The image from `view`, once the GPU draws it the same way every time ([`Clock::steady`]):
/// the image at no ease is compared to the byte with the one after a trip to 20 mm.
fn look(app: &mut App, clock: &mut Clock, view: ViewPreset) -> Vec<u8> {
    app.engine_mut().submit(Command::CameraView { view });
    clock.frame(app);
    clock.steady(app, BODY_KEY, read_pixels)
}

fn px(pixels: &[u8], x: u32, y: u32) -> [i32; 3] {
    let i = ((y * SIDE + x) * 4) as usize;
    [pixels[i], pixels[i + 1], pixels[i + 2]].map(i32::from)
}

/// sRGB byte to linear.
fn linear(c: i32) -> f32 {
    let c = c as f32 / 255.0;
    if c <= 0.040_45 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// Whether a pixel shows the body, under the shell or not. The shell is blended over it
/// (premultiplied): `rgb = (1 - a) · body + a · shell`, the body pure blue, the shell a
/// neutral whose blue is at most [`SHELL_BLUE_PER_RED`] times its red. So `b - k · r` is at
/// least what the body gives, `(1 - a) · B`, and close to 0 without body.
fn is_body([r, _, b]: [i32; 3]) -> bool {
    linear(b) - SHELL_BLUE_PER_RED * linear(r) >= BODY_LINEAR
}

/// The body pixels of an image.
fn body_mask(pixels: &[u8]) -> Vec<bool> {
    (0..SIDE * SIDE)
        .map(|k| is_body(px(pixels, k % SIDE, k / SIDE)))
        .collect()
}

/// Whether the pixel `(x, y)` of `mask` has a neighbour (8-connected) of the other kind.
fn on_edge(mask: &[bool], x: u32, y: u32) -> bool {
    let here = mask[(y * SIDE + x) as usize];
    (-1_i32..=1).any(|dy| {
        (-1_i32..=1).any(|dx| {
            let (nx, ny) = (x as i32 + dx, y as i32 + dy);
            (0..SIDE as i32).contains(&nx)
                && (0..SIDE as i32).contains(&ny)
                && mask[(ny as u32 * SIDE + nx as u32) as usize] != here
        })
    })
}

/// A 32-bit BMP of the RGBA rows, top row first.
fn write_bmp(path: &str, rgba: &[u8]) {
    let size = SIDE * SIDE * 4;
    let mut bytes = Vec::with_capacity(54 + size as usize);
    bytes.extend_from_slice(b"BM");
    for v in [54 + size, 0, 54, 40] {
        bytes.extend_from_slice(&v.to_le_bytes());
    }
    bytes.extend_from_slice(&SIDE.cast_signed().to_le_bytes());
    bytes.extend_from_slice(&(-SIDE.cast_signed()).to_le_bytes());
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

fn dump(name: &str, pixels: &[u8]) {
    if let Ok(dir) = std::env::var("MOU_PIXELS_DUMP") {
        write_bmp(&format!("{dir}/shell-{name}.bmp"), pixels);
    }
}

/// One body: the opaque silhouette at 0 and at 20 mm, the shell around it, 0 again.
fn opaque_body_stays(form: f32) {
    let Some((mut app, mut clock)) = app(form, Mode::Body) else {
        return;
    };
    let bare = look(&mut app, &mut clock, ViewPreset::Front);
    assert!(!app.body_shell_drawn(), "no shell without ease");
    assert_eq!(
        app.engine().scene().body.on_form(),
        form > 0.0,
        "the form as asked"
    );
    set_ease(&mut app, &mut clock, EASE_MAX_MM);
    assert!(
        app.engine().scene().body.on_ease(),
        "the working surface has the ease"
    );
    assert!(app.body_shell_drawn(), "a shell with the ease");
    let eased = look(&mut app, &mut clock, ViewPreset::Front);
    set_ease(&mut app, &mut clock, 0.0);
    assert!(!app.body_shell_drawn(), "no shell back at no ease");
    let again = look(&mut app, &mut clock, ViewPreset::Front);
    dump(&format!("f{form}-e0"), &bare);
    dump(&format!("f{form}-e20"), &eased);

    let (bare_mask, eased_mask) = (body_mask(&bare), body_mask(&eased));
    let background = px(&bare, 0, 0);
    let (mut body, mut moved, mut shell) = (0, 0, 0);
    for y in 0..SIDE {
        for x in 0..SIDE {
            let k = (y * SIDE + x) as usize;
            body += usize::from(bare_mask[k]);
            if bare_mask[k] != eased_mask[k] {
                assert!(
                    on_edge(&bare_mask, x, y),
                    "form {form}: the opaque body moved at ({x}, {y}) with the ease"
                );
                moved += 1;
            }
            let [r, g, b] = px(&eased, x, y);
            let off = (r - background[0])
                .abs()
                .max((g - background[1]).abs())
                .max((b - background[2]).abs());
            if !bare_mask[k] && !on_edge(&bare_mask, x, y) && off >= SHELL_MARGIN {
                shell += 1;
            }
        }
    }
    println!(
        "form {form}: {body} body px at no ease, {moved} on its edge changed kind at 20 mm, \
         {shell} shell px outside it"
    );
    assert!(
        body > 10_000,
        "form {form}: the body is in view ({body} px)"
    );
    // The ring of the shell, some 4 px wide around a silhouette of some 2000 px.
    assert!(
        shell > 3_000,
        "form {form}: the shell shows around the body ({shell} px)"
    );
    assert!(
        bare == again,
        "form {form}: the image at no ease changed after a trip to 20 mm"
    );
}

#[test]
fn the_ease_does_not_fatten_the_form() {
    opaque_body_stays(1.0);
}

#[test]
fn the_ease_does_not_fatten_the_skin() {
    opaque_body_stays(0.0);
}

/// A line across the back at the waist, from silhouette to silhouette, drawn at the ease
/// 20 mm: seen from the back it shows, from the front not a pixel of it.
#[test]
fn a_line_on_the_back_stays_hidden_through_the_shell() {
    let Some((mut app, mut clock)) = app(1.0, Mode::Pieces) else {
        return;
    };
    set_ease(&mut app, &mut clock, EASE_MAX_MM);
    let front_bare = look(&mut app, &mut clock, ViewPreset::Front);
    assert!(app.body_shell_drawn(), "a shell with the ease");
    let back_bare = look(&mut app, &mut clock, ViewPreset::Back);

    // The nodes: the pixels of one row of the back view on the run of the trunk through the
    // middle of the image, its two ends and points between, cast on the working surface.
    let camera = *app.engine().camera();
    let viewport = Vec2::splat(SIDE as f32);
    let body = &app.engine().scene().body;
    let y = SIDE * 42 / 100;
    let hit = |x: u32| {
        let ray = camera.pixel_ray(Vec2::new(x as f32 + 0.5, y as f32 + 0.5), viewport);
        body.raycast(&ray, f32::INFINITY)
    };
    let centre = SIDE / 2;
    let first = hit(centre).expect("the trunk at the middle of the back").t;
    // The run ends where the ray misses or meets something much nearer or farther (an arm).
    let trunk = |x: u32| hit(x).is_some_and(|h| (h.t - first).abs() < 120.0);
    let mut left = centre;
    while left > 0 && trunk(left - 1) {
        left -= 1;
    }
    let mut right = centre;
    while right + 1 < SIDE && trunk(right + 1) {
        right += 1;
    }
    // The ends a little inside the outline: a line that reaches the outline is seen from
    // both sides there, with or without a shell.
    let (left, right) = (left + INSET_PX, right - INSET_PX);
    let xs = [
        left,
        u32::midpoint(left, centre),
        centre,
        u32::midpoint(centre, right),
        right,
    ];
    let hits = xs.map(|x| hit(x).expect("on the trunk"));
    let ends = [hits[0], hits[4]].map(|h| h.point.position(body.topology(), body.positions()));
    let anchors = hits.map(|h| curves::anchor(h.point));
    // Line edits come from the tools, not from commands: the line goes in by the document.
    let mut doc = serde_json::to_value(app.engine().document()).expect("a document");
    doc["lines"] = serde_json::json!({
        "nodes": anchors.iter().enumerate().map(|(id, at)| serde_json::json!({
            "id": id, "face": at.face, "u": at.u, "v": at.v,
        })).collect::<Vec<_>>(),
        "curves": [{ "id": 0, "kind": "spline", "nodes": (0..anchors.len()).collect::<Vec<_>>() }],
    });
    app.engine_mut().submit(Command::LoadDocument {
        json: doc.to_string(),
    });
    app.engine_mut().settle();
    clock.frame(&mut app);
    let back = look(&mut app, &mut clock, ViewPreset::Back);
    let front = look(&mut app, &mut clock, ViewPreset::Front);
    assert_eq!(
        app.engine().document().lines.curve_count(),
        1,
        "the line is drawn"
    );
    assert!(app.body_shell_drawn(), "a shell with the ease");
    dump("line-back", &back);
    dump("line-front", &front);

    let differ = |a: &[u8], b: &[u8]| {
        a.as_chunks::<4>()
            .0
            .iter()
            .zip(b.as_chunks::<4>().0)
            .filter(|(p, q)| p != q)
            .count()
    };
    // The ends of the line, seen from the front, are on the ring of the shell, outside the
    // opaque body: there only the shell can hide the line.
    let camera = *app.engine().camera();
    let view_proj = camera.proj(1.0) * camera.view();
    let opaque = body_mask(&front);
    for end in ends {
        let ndc = view_proj.project_point3(end.into());
        let (x, y) = (
            (f32::midpoint(ndc.x, 1.0) * SIDE as f32) as u32,
            ((1.0 - ndc.y) * 0.5 * SIDE as f32) as u32,
        );
        assert!(
            !opaque[(y * SIDE + x) as usize],
            "an end of the line seen from the front at ({x}, {y}) lies on the opaque body"
        );
    }
    let seen = differ(&back_bare, &back);
    let through = differ(&front_bare, &front);
    println!(
        "line across the back from x {left} to {right} px: {seen} px from the back, {through} \
         from the front"
    );
    assert!(seen > 100, "the line shows from the back ({seen} px)");
    assert_eq!(through, 0, "the line on the back shows from the front");
}
