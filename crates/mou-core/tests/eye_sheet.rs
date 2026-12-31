//! Every golden garment at rest as the product wears it, photographed for the eye: from the
//! front, from three quarters, from its left side and from the back, two by two in one image,
//! each as near as the garment allows. Beside each image a line of numbers: the steps to the
//! rest, the triangles that cross, the widest seam, the nearest to the skin, and how far the
//! garment is from its own mirror image (the mean and the worst vertex, mm).
//!
//! ```text
//! MOU_EYE_OUT=<folder> cargo test -p mou-core --release --test eye_sheet -- --ignored --nocapture
//! ```
//!
//! `MOU_ONLY=abito,tuta` some garments, `MOU_SIZE=38,54` some sizes (44 alone by default),
//! `MOU_FABRIC=tela,seta` some fabrics (all by default). `MOU_LOOKS=grey` photographs them in
//! one grey and one look, so that only the shape differs. `MOU_LOOKS=none`
//! writes the numbers alone. `MOU_EASE=0` wears it with another ease. `MOU_NEAR=4,0.1,-0.3` comes four times
//! as near, to the point a tenth of the height of the garment above its middle and three tenths
//! of the image to the left of it.
#![cfg(all(feature = "gpu", not(target_arch = "wasm32")))]
#![allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]

#[allow(dead_code)]
#[path = "common/drape_app.rs"]
mod drape_app;
#[allow(dead_code)]
#[path = "common/shot.rs"]
mod shot;
#[allow(dead_code)]
#[path = "common/worn_rest.rs"]
mod worn_rest;

use drape_app::{Clock, GIVE_UP, Skin, app_sized, gpu_or_skip, positions};
use glam::Vec3;
use mou_core::camera::{FOV_Y_RAD, FRAMING_MARGIN};
use mou_core::{App, Command, DrapeState, Edit, FabricPreset, GestureId, ViewPreset};
use mou_mesh::bvh::Bvh;
use mou_render::{ClothStyle, PhysicalSize};
use mou_sim::cpu::BAND_JUMP;
use mou_sim::sew::LoopClass;
use shot::{BODY_GREY, Eye, HEIGHT, WIDTH, greyed, shot};
use worn_rest::{CRUSHED, crossed, crushed_cloth, widest_seam};

macro_rules! golden {
    ($($name:literal),* $(,)?) => {
        [$(($name, include_str!(concat!("../../../tests/golden/", $name, "/project.json")))),*]
    };
}

const GARMENTS: [(&str, &str); 21] = golden![
    "gonna",
    "gonna-elastico",
    "gonna-guidata",
    "gonna-piega",
    "gonna-ruota",
    "gonna-volant",
    "corpetto",
    "corpetto-piega",
    "corpetto-manica",
    "corpetto-manica-lunga",
    "camicetta",
    "camicia",
    "abito",
    "abito-chemisier",
    "abito-lungo",
    "abito-monospalla",
    "abito-volant",
    "pantaloni",
    "pantaloni-elastico",
    "pantaloni-patta",
    "tuta",
];

fn asked(name: &str) -> Option<Vec<String>> {
    let list = std::env::var(name).ok()?;
    Some(list.split(',').map(str::to_owned).collect())
}

/// How near the garment can be seen whole, and the point of the image to come near to.
fn framing(app: &App, pos: &[Vec3]) -> (f32, [f32; 2]) {
    let (low, high) = pos
        .iter()
        .fold((Vec3::MAX, Vec3::MIN), |(l, h), &p| (l.min(p), h.max(p)));
    let bounds = app.engine().body_bounds();
    let (width, height) = (WIDTH as f32, HEIGHT as f32);
    let half = (0.5 * FOV_Y_RAD).tan() * (width / height).min(1.0);
    let radius = 0.5 * bounds.size().length();
    let distance = radius * FRAMING_MARGIN / half.atan().sin();
    // How many mm the image is high at the middle of the body.
    let seen = 2.0 * distance * (0.5 * FOV_Y_RAD).tan();
    let size = high - low;
    let across = size.x.max(size.z) * height / width;
    let near = std::env::var("MOU_NEAR").ok();
    let mut asked = near
        .iter()
        .flat_map(|n| n.split(','))
        .map(|n| n.parse::<f32>().expect("MOU_NEAR=<times>,<up>"));
    let more = asked.next().unwrap_or(1.0);
    let up = asked.next().unwrap_or(0.0);
    let right = asked.next().unwrap_or(0.0);
    let zoom = (more * seen / (1.12 * size.y.max(across))).max(1.05);
    let middle = f32::midpoint(low.y, high.y) + up * size.y;
    let centre = f32::midpoint(bounds.min.y, bounds.max.y);
    // The point that keeps its place while the image grows `zoom` times about it, so that the
    // middle of the garment comes to the middle of the image.
    let at = 0.5 - (middle - centre) / seen;
    // In the image of the whole garment, `right` of its width is `more` times less at zoom 1.
    let across_at = 0.5 + right * more / zoom;
    let keep = |at: f32| (zoom * at - 0.5) / (zoom - 1.0);
    (zoom, [keep(across_at), keep(at)])
}

/// Four images two by two, a 32-bit BMP.
fn write_sheet(path: &str, tiles: &[Vec<u8>]) {
    let (w, h) = (WIDTH as usize, HEIGHT as usize);
    let size = 4 * w * h * tiles.len();
    let rows = tiles.len() / 2;
    let mut bytes = Vec::with_capacity(54 + size);
    bytes.extend_from_slice(b"BM");
    for v in [54 + size as u32, 0, 54, 40, 2 * WIDTH] {
        bytes.extend_from_slice(&v.to_le_bytes());
    }
    bytes.extend_from_slice(&(-((rows as u32 * HEIGHT).cast_signed())).to_le_bytes());
    bytes.extend_from_slice(&1_u16.to_le_bytes());
    bytes.extend_from_slice(&32_u16.to_le_bytes());
    for v in [0, size as u32, 2835, 2835, 0, 0] {
        bytes.extend_from_slice(&v.to_le_bytes());
    }
    for pair in tiles.as_chunks::<2>().0 {
        for y in 0..h {
            for tile in pair {
                for px in tile[4 * w * y..4 * w * (y + 1)].as_chunks::<4>().0 {
                    bytes.extend_from_slice(&[px[2], px[1], px[0], 255]);
                }
            }
        }
    }
    std::fs::write(path, bytes).expect("write the image");
}

/// How far each vertex of `pos` is from the garment seen in the mirror (x to -x), mm: the
/// mean and the worst. To the nearest vertex, so it is never under a few mm.
fn lopsided(pos: &[Vec3]) -> (f32, Vec3, f32) {
    let mut sum = 0.0;
    let mut worst = (0.0, Vec3::ZERO);
    for &p in pos {
        let twin = Vec3::new(-p.x, p.y, p.z);
        let near = pos
            .iter()
            .map(|q| q.distance_squared(twin))
            .fold(f32::MAX, f32::min)
            .sqrt();
        sum += near;
        if near > worst.0 {
            worst = (near, p);
        }
    }
    (sum / pos.len() as f32, worst.1, worst.0)
}

#[test]
#[ignore = "photographs to look at, written to MOU_EYE_OUT"]
fn the_garments_are_photographed_at_rest() {
    let dir = std::env::var("MOU_EYE_OUT").expect("MOU_EYE_OUT=<folder>");
    let only = asked("MOU_ONLY");
    let sizes = asked("MOU_SIZE").unwrap_or_else(|| vec!["44".to_owned()]);
    let fabrics = asked("MOU_FABRIC");
    let grey = std::env::var("MOU_LOOKS").as_deref() == Ok("grey");
    for (name, json) in GARMENTS {
        if only.as_ref().is_some_and(|o| !o.iter().any(|n| n == name)) {
            continue;
        }
        for size in &sizes {
            for fabric in FabricPreset::ALL {
                let key = format!("{fabric:?}").to_lowercase();
                if fabrics.as_ref().is_some_and(|f| !f.contains(&key)) {
                    continue;
                }
                let Some(gpu) = gpu_or_skip() else {
                    return;
                };
                let body = size.parse().expect("a size");
                let mut app = app_sized(gpu, json, PhysicalSize::new(WIDTH, HEIGHT), body);
                app.set_drape_speed(4.0);
                if fabric != FabricPreset::default() {
                    app.engine_mut().submit(Command::Edit {
                        edit: Edit::SetFabric { fabric },
                        gesture: Some(GestureId(1)),
                    });
                }
                if let Some(mm) = asked("MOU_EASE") {
                    let mm = mm[0].parse().expect("millimetres");
                    app.engine_mut().submit(Command::Edit {
                        edit: Edit::SetEase { mm },
                        gesture: None,
                    });
                    // Or nothing is there to be worn yet.
                    app.engine_mut().settle();
                }
                app.engine_mut().submit(Command::SetWorn { on: true });
                let mut clock = Clock(0.0);
                let mut still = false;
                for _ in 0..GIVE_UP {
                    clock.frame(&mut app);
                    if app.engine().drape_view().state == (DrapeState::Still {}) {
                        still = true;
                        break;
                    }
                }
                if app.cloth().is_none() || app.engine().scene().drape.garment().is_none() {
                    println!("{name} {size} {key}: not worn");
                    continue;
                }
                let pos = positions(&app);
                numbers(&app, &pos, still, &format!("{name} {size} {key}"));
                if grey {
                    app.set_trial_style(greyed(ClothStyle::TELA));
                }
                if std::env::var("MOU_LOOKS").as_deref() == Ok("none") {
                    continue;
                }
                let (zoom, at) = framing(&app, &pos);
                let tiles: Vec<Vec<u8>> = [
                    (ViewPreset::Front, 0.0),
                    (ViewPreset::Front, 120.0),
                    (ViewPreset::Left, 0.0),
                    (ViewPreset::Back, 0.0),
                ]
                .into_iter()
                .map(|(view, turn)| {
                    let eye = Eye {
                        turn: [turn, 0.0],
                        ..Eye::near(view, zoom, at)
                    };
                    shot(&mut app, &mut clock, eye, BODY_GREY)
                })
                .collect();
                write_sheet(&format!("{dir}/{name}-{size}-{key}.bmp"), &tiles);
            }
        }
    }
}

fn numbers(app: &App, pos: &[Vec3], still: bool, what: &str) {
    let scene = app.engine().scene();
    let (seam, seam_at) = widest_seam(app, pos);
    let body = &scene.body;
    let skin = Skin {
        topo: body.topology(),
        pos: body.skin_positions(),
        normals: body.skin_normals(),
        bvh: Bvh::build(body.topology(), body.skin_positions()),
    };
    let nearest = pos
        .iter()
        .filter_map(|&p| skin.signed(p))
        .fold(f32::MAX, f32::min);
    let (run, rest) = app.cloth_steps();
    let (mean, where_worst, worst) = lopsided(pos);
    println!(
        "{what}: {} {} steps, {} cross, seam {seam:.2} at {seam_at:.0}, skin {nearest:.2}, mirror {mean:.1} mean \
         {worst:.1} worst at {where_worst:.0}",
        if still && !app.cloth_given_up() {
            "still"
        } else {
            "MOVING"
        },
        rest.unwrap_or(run),
        crossed(app, pos),
    );
    let crush = crushed_cloth(app, pos);
    if crush.cm2 > 0.0 {
        println!(
            "  crushed under {CRUSHED}: {:.0} cm2 of {:.0}, width kept {:.2} mean {:.2} least, \
             from y {:.0} to {:.0}",
            crush.cm2, crush.of_cm2, crush.kept, crush.least, crush.low, crush.high,
        );
    }
    rims(app, pos);
}

/// How far the rims the garment hangs from have gone from where they started: up, and out of
/// it (away from the axis of the body), mm, at the front, at the back and at the sides.
fn rims(app: &App, pos: &[Vec3]) {
    let scene = &app.engine().scene().drape;
    let (garment, loops) = (scene.garment().expect("worn"), scene.loops());
    for k in (0..loops.class.len()).filter(|&k| loops.class[k] == LoopClass::High) {
        let ring = loops.ring(k);
        let at = |v: &u32| {
            let v = (v & !BAND_JUMP) as usize;
            (Vec3::from_slice(&garment.positions[v][..3]), pos[v])
        };
        let mean = |is: &dyn Fn(Vec3) -> bool| {
            let (mut n, mut up, mut out) = (0.0_f32, 0.0, 0.0);
            for (from, to) in ring.iter().map(at).filter(|(from, _)| is(*from)) {
                n += 1.0;
                up += to.y - from.y;
                out += (to.x - from.x) * from.x.signum() * f32::from(from.x.abs() > 20.0)
                    + (to.z - from.z) * f32::from(from.x.abs() <= 20.0);
            }
            format!("{:+.1} {:+.1}", up / n, out / n)
        };
        let middle = ring.iter().map(|v| at(v).0.z).sum::<f32>() / ring.len() as f32;
        println!(
            "  rim {k} of {:.0} mm: all {}, front {}, back {}, sides {}",
            loops.bands[k].rest1,
            mean(&|_| true),
            mean(&|p| p.x.abs() < 20.0 && p.z > middle),
            mean(&|p| p.x.abs() < 20.0 && p.z < middle),
            mean(&|p| p.x.abs() > 45.0),
        );
    }
}
