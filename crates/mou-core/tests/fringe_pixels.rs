//! The fringe under a lengthened hem (M4-T34, D98): the dress (`tests/golden/abito`) at 38,
//! in the lines mode, seen from the front in the product (`App`), with the hem of its skirt
//! band lengthened by 500 mm and without.
//!
//! - **With the drop, strokes hang under the line**: the pixels that change when the drop is
//!   taken away all lie at or under the line (on both halves, the mirror is on), and reach
//!   some pixels below it.
//! - **Without the drop not a pixel more**: the image without the drop is that of the same
//!   document never given one.
//! - **Worn, no fringe** (in the body mode: the lines mode puts the garment away): the garment hides it (the lines are not drawn under a garment), so
//!   no pixel of the fringe shows as it does on the bare body.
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

use drape_app::{Clock, app_sized, gpu_or_skip};
use glam::Vec3;
use mou_core::{App, Command, CurveId, Edit, Mode, ViewPreset, theme};
use mou_render::wgpu;
use mou_render::{FrameTarget, PhysicalSize};

const ABITO: &str = include_str!("../../../tests/golden/abito/project.json");
/// The line of the dress whose hem is lengthened (the bottom of the skirt band).
const HEM: CurveId = CurveId(11);
const SIZE: u32 = 38;
/// Side of the square image, px: some 5 mm of body a pixel.
const SIDE: u32 = 384;
/// A changed pixel may stand this far above the line, px: the width of the line and of the
/// strokes, and the multisampling of their edges.
const ABOVE_PX: f32 = 3.0;
/// A changed pixel belongs to the part of the line within this many px of its column: the
/// strokes lean out of the surface (`theme::FRINGE_FLARE`), so on the sides, seen edge on,
/// they stand some 18 mm (4 px) out of the outline of the line, plus their width and their
/// multisampled edge, plus the perspective of a side seen a little from the front.
const NEAR_PX: f32 = 9.0;
const SPEED: f32 = 4.0;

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

/// The dress of `json` at 38, in `mode`, seen from the front.
fn open(json: &str, mode: Mode) -> Option<(App, Clock)> {
    let gpu = gpu_or_skip()?;
    let mut app = app_sized(gpu, json, PhysicalSize::new(SIDE, SIDE), SIZE);
    app.set_drape_speed(SPEED);
    app.engine_mut().submit(Command::SetMode { mode });
    app.engine_mut().settle();
    let mut clock = Clock(0.0);
    clock.frame(&mut app);
    Some((app, clock))
}

/// The image once the engine has settled and the GPU draws it the same way every time
/// ([`Clock::steady`]). Not two frames in a row: after `settle` no work is left in slices
/// (measured: the counters are 0 before every frame, and the second frame does not even
/// draw), so two reads agreed at once. What differed under load (review M4-c-1, m1) were a
/// handful of pixels 1 unit off in one channel, all over the body: the draws of the first
/// milliseconds of an app, which only drawing again waits out.
fn image(app: &mut App, clock: &mut Clock) -> Vec<u8> {
    app.engine_mut().settle();
    clock.frame(app);
    clock.steady(app, theme::BODY, read_pixels)
}

fn set_drop(app: &mut App, mm: f64) {
    app.engine_mut().submit(Command::Edit {
        edit: Edit::SetCurveDrop { curve: HEM, mm },
        gesture: None,
    });
}

/// The pixels where `a` and `b` differ, as `(x, y)`.
fn changed(a: &[u8], b: &[u8]) -> Vec<(u32, u32)> {
    let (a, b) = (a.as_chunks::<4>().0, b.as_chunks::<4>().0);
    (0..SIDE * SIDE)
        .filter(|&k| a[k as usize] != b[k as usize])
        .map(|k| (k % SIDE, k / SIDE))
        .collect()
}

/// The hem line and its reflection on screen (px, y down), as two polylines.
fn hem_on_screen(app: &App) -> [Vec<[f32; 2]>; 2] {
    let engine = app.engine();
    let camera = *engine.camera();
    let view_proj = camera.proj(1.0) * camera.view();
    let curve = engine.scene().curves.get(HEM).expect("the hem line");
    let screen = |q: Vec3| {
        let ndc = view_proj.project_point3(q);
        [
            f32::midpoint(ndc.x, 1.0) * SIDE as f32,
            (1.0 - ndc.y) * 0.5 * SIDE as f32,
        ]
    };
    let points = curve.polyline().points;
    [
        points.iter().map(|&p| screen(p.into())).collect(),
        points
            .iter()
            .map(|&p| screen(Vec3::new(-p.x, p.y, p.z)))
            .collect(),
    ]
}

/// The highest point (least y) of the polylines `hem` within [`NEAR_PX`] of the column `x`,
/// interpolated along their segments; infinite where none passes.
fn line_y(hem: &[Vec<[f32; 2]>; 2], x: f32) -> f32 {
    let mut best = f32::INFINITY;
    for line in hem {
        for pair in line.windows(2) {
            let ([x0, y0], [x1, y1]) = (pair[0], pair[1]);
            if x < x0.min(x1) - NEAR_PX || x > x0.max(x1) + NEAR_PX {
                continue;
            }
            let y = if (x1 - x0).abs() > 2.0 * NEAR_PX {
                y0 + (y1 - y0) * ((x - x0) / (x1 - x0)).clamp(0.0, 1.0)
            } else {
                // Nearly edge on: the whole segment stands over the column.
                y0.min(y1)
            };
            best = best.min(y);
        }
    }
    best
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
        write_bmp(&format!("{dir}/fringe-{name}.bmp"), pixels);
    }
}

/// The dress without its drop, as a document never given one.
fn abito_without_drop() -> String {
    let mut doc: serde_json::Value = serde_json::from_str(ABITO).expect("the dress");
    let edges = doc["edges"].as_object_mut().expect("edges");
    edges.remove("drops");
    doc.to_string()
}

#[test]
fn a_lengthened_hem_has_a_fringe_under_its_line() {
    let Some((mut app, mut clock)) = open(ABITO, Mode::Lines) else {
        return;
    };
    assert!(
        app.engine().document().edges.drop(HEM) > 0.0,
        "the dress has a drop"
    );
    let with = image(&mut app, &mut clock);
    set_drop(&mut app, 0.0);
    let without = image(&mut app, &mut clock);
    assert_eq!(app.engine().document().edges.drop(HEM), 0.0);
    let hem = hem_on_screen(&app);
    dump("with", &with);
    dump("without", &without);

    // Every changed pixel lies under the part of the line above it.
    let diff = changed(&with, &without);
    let mut below_max = 0.0_f32;
    let mut free = 0;
    for &(x, y) in &diff {
        let (xf, yf) = (x as f32 + 0.5, y as f32 + 0.5);
        let line_y = line_y(&hem, xf);
        if !line_y.is_finite() {
            // Past the ends of the line on screen: there must be none.
            free += 1;
            continue;
        }
        assert!(
            yf >= line_y - ABOVE_PX,
            "a changed pixel at ({x}, {y}) stands above the hem line (at y {line_y:.1})"
        );
        below_max = below_max.max(yf - line_y);
    }
    println!(
        "fringe: {} px changed, reaching {below_max:.1} px under the line, {free} beside it",
        diff.len()
    );
    assert!(diff.len() > 300, "the fringe shows ({} px)", diff.len());
    assert!(
        below_max >= 6.0,
        "the fringe hangs under the line ({below_max:.1} px)"
    );
    assert_eq!(free, 0, "changed px away from the line");

    // Without the drop the image is that of the dress never given one.
    let Some((mut never, mut never_clock)) = open(&abito_without_drop(), Mode::Lines) else {
        return;
    };
    let plain = image(&mut never, &mut never_clock);
    dump("never", &plain);
    assert_eq!(
        changed(&plain, &without).len(),
        0,
        "the drop taken away leaves pixels behind"
    );
}

#[test]
fn a_worn_garment_hides_the_fringe() {
    // The body mode: in the lines mode the garment is put away (it is drawn on).
    let Some((mut app, mut clock)) = open(ABITO, Mode::Body) else {
        return;
    };
    let with = image(&mut app, &mut clock);
    set_drop(&mut app, 0.0);
    let without = image(&mut app, &mut clock);
    let fringe = changed(&with, &without);
    assert!(fringe.len() > 300, "the fringe shows ({} px)", fringe.len());
    set_drop(&mut app, 500.0);
    // On the fringe the image is that with the drop again.
    let back = image(&mut app, &mut clock);
    let (back_px, with_px) = (back.as_chunks::<4>().0, with.as_chunks::<4>().0);
    let lost = fringe
        .iter()
        .filter(|&&(x, y)| back_px[(y * SIDE + x) as usize] != with_px[(y * SIDE + x) as usize])
        .count();
    assert_eq!(lost, 0, "the fringe does not come back as it was");

    app.engine_mut().submit(Command::SetWorn { on: true });
    clock.until_still(&mut app);
    assert!(app.cloth_drawn(), "the garment is drawn");
    app.engine_mut().submit(Command::CameraView {
        view: ViewPreset::Front,
    });
    let worn = image(&mut app, &mut clock);
    dump("worn", &worn);
    let worn_px = worn.as_chunks::<4>().0;
    let same = fringe
        .iter()
        .filter(|&&(x, y)| {
            let k = (y * SIDE + x) as usize;
            worn_px[k] == with_px[k]
        })
        .count();
    println!(
        "worn: {same} of the {} fringe px as on the bare body",
        fringe.len()
    );
    assert!(
        same * 50 < fringe.len(),
        "the fringe shows on the worn garment ({same} of {} px)",
        fringe.len()
    );
}
