//! How tightly the cloth folds at rest (`docs/plans/seta-pieghe-note.md`): a measure that
//! prints, and one test that holds what it found.
//!
//! A fold is read hinge by hinge: the angle between the two triangles on an edge, 0° where
//! the cloth goes straight on, 180° where it lies back on itself. The contact keeps two
//! layers [`TOUCH_THICKNESS_MM`](mou_sim::touch::TOUCH_THICKNESS_MM) apart, so a fold that
//! closes all the way on a lattice of 15 mm stands at `180° − 2·asin(1/15)`, 172°: a crease
//! as sharp as a pressed one. A fold that bending holds open is a loop, and reads lower.
//!
//! - `the_folds_at_rest_are_printed`: for each garment, fabric and size, how many hinges are
//!   folded past 90°, 120° and 150°, the sharpest, and the lines they make: how long, where,
//!   how far from a seam, how far apart the two layers are one step from the fold and how
//!   much of its width the cloth beside the fold has kept.
//! - `silk_falls_in_folds_that_stay_open`: the one that is held.
//!
//! ```text
//! MOU_ONLY=gonna-ruota,abito MOU_FABRIC=seta,tela cargo test -p mou-core --release \
//!     --test fold_probe -- --ignored --nocapture
//! ```
//!
//! `MOU_SIZE=38,54` other sizes; `MOU_FOLD_LINES=1` prints every line of folded hinges;
//! `MOU_FOLD_EVERY=30` prints the count every so many frames of the fall;
//! `MOU_FOLD_TOUCH=off` wears the garment without the contact of cloth on cloth;
//! `MOU_FOLD_SECTION=<folder>` writes the garment cut by a horizontal plane and seen from
//! above, whole and from near at the back and at the side, at the heights `MOU_FOLD_Y=800,650`.
//! Without a GPU adapter the tests print a warning and pass, unless `MOU_REQUIRE_GPU=1`.
#![cfg(all(feature = "gpu", not(target_arch = "wasm32")))]
// The single letters are the vertices of a hinge and the coordinates of a picture.
#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::many_single_char_names
)]

#[allow(dead_code)]
#[path = "common/drape_app.rs"]
mod drape_app;
#[allow(dead_code)]
#[path = "common/shot.rs"]
mod shot;
#[allow(dead_code)]
#[path = "common/worn_rest.rs"]
mod worn_rest;

use std::collections::HashMap;

use drape_app::{Clock, GIVE_UP, app_sized, gpu_or_skip, positions};
use glam::Vec3;
use mou_core::scene::trim::{REACH_MM, SEAM_A, SEAM_B};
use mou_core::{App, Command, DrapeState, Edit, FabricPreset, GestureId};
use mou_render::PhysicalSize;
use mou_sim::pack::Garment;
use shot::{HEIGHT, WIDTH, write_bmp};
use worn_rest::{Ring, crossed};

macro_rules! golden {
    ($($name:literal),* $(,)?) => {
        [$(($name, include_str!(concat!("../../../tests/golden/", $name, "/project.json")))),*]
    };
}

const GARMENTS: [(&str, &str); 19] = golden![
    "gonna",
    "gonna-guidata",
    "gonna-ruota",
    "gonna-piega",
    "gonna-volant",
    "abito",
    "abito-lungo",
    "abito-volant",
    "abito-monospalla",
    "abito-chemisier",
    "corpetto",
    "corpetto-manica",
    "corpetto-manica-lunga",
    "corpetto-piega",
    "camicetta",
    "camicia",
    "pantaloni",
    "pantaloni-patta",
    "tuta",
];

/// The garments whose hem is one ring about the body: their hem has an area.
const SKIRTS: [&str; 4] = ["gonna-ruota", "gonna-piega", "abito", "abito-lungo"];

/// A hinge folded past this, degrees, is part of a line of folded hinges.
const LINE_DEG: f32 = 120.0;

fn asked(name: &str) -> Option<Vec<String>> {
    let list = std::env::var(name).ok()?;
    Some(list.split(',').map(str::to_owned).collect())
}

/// The angle between the two triangles of a hinge, degrees: 0 flat, 180 folded back.
fn fold(pos: &[Vec3], [a, b, c, d]: [u32; 4]) -> f32 {
    let at = |v: u32| pos[v as usize];
    let n0 = (at(b) - at(a)).cross(at(c) - at(a));
    let n1 = (at(d) - at(a)).cross(at(b) - at(a));
    n0.cross(n1).length().atan2(n0.dot(n1)).to_degrees()
}

/// How far `p` is from the line through `a` and `b`, mm.
fn off_line(p: Vec3, a: Vec3, b: Vec3) -> f32 {
    (p - a).cross(b - a).length() / (b - a).length().max(1e-6)
}

/// What is read of the folds of a garment where it is.
#[derive(Clone, Debug, Default)]
struct Folds {
    /// Hinges folded past 90°, 120° and 150°.
    over: [u32; 3],
    /// The sharpest hinge, degrees.
    sharpest: f32,
    /// The lines of hinges folded past [`LINE_DEG`], end to end: see [`Line`].
    lines: Vec<Line>,
}

/// A run of folded hinges that share a vertex, end to end.
#[derive(Clone, Debug, Default)]
struct Line {
    hinges: u32,
    /// Mean and largest fold, degrees.
    mean: f32,
    max: f32,
    /// Where it is: the mean of its ends, and the heights it spans, mm.
    at: Vec3,
    y: [f32; 2],
    /// How far from a seam, mm (the mean of its vertices); `f32::MAX` far from all.
    seam: f32,
    /// How far apart the two vertices across the fold are, mm: the two layers, one step of
    /// the lattice from the fold. The mean.
    gap: f32,
    /// How far each of those two is from the fold, over how far it is on the paper: 1 where
    /// the cloth beside the fold has kept its width. The mean.
    width: f32,
}

fn folds(app: &App, pos: &[Vec3]) -> Folds {
    let scene = app.engine().scene();
    let garment: &Garment = scene.drape.garment().expect("the garment worn");
    let trim = scene.drape.trim();
    let paper = |v: u32| {
        let uv = garment.rest[v as usize].uv;
        Vec3::new(uv[0], uv[1], 0.0)
    };
    let seam = |v: u32| {
        let t = trim[v as usize][0];
        let near = t[SEAM_A].max(t[SEAM_B]);
        if near > 0.0 {
            REACH_MM - near
        } else {
            f32::MAX
        }
    };
    let mut out = Folds::default();
    // The folded hinges by vertex of their edge, to chain them.
    let mut folded: Vec<([u32; 4], f32)> = Vec::new();
    for h in &garment.hinges {
        let angle = fold(pos, h.v);
        for (k, limit) in [90.0, 120.0, 150.0].into_iter().enumerate() {
            out.over[k] += u32::from(angle > limit);
        }
        out.sharpest = out.sharpest.max(angle);
        if angle > LINE_DEG {
            folded.push((h.v, angle));
        }
    }
    let mut at_vertex: HashMap<u32, Vec<usize>> = HashMap::new();
    for (k, (v, _)) in folded.iter().enumerate() {
        at_vertex.entry(v[0]).or_default().push(k);
        at_vertex.entry(v[1]).or_default().push(k);
    }
    let mut seen = vec![false; folded.len()];
    for start in 0..folded.len() {
        if seen[start] {
            continue;
        }
        let mut stack = vec![start];
        seen[start] = true;
        let mut line = Line {
            y: [f32::MAX, f32::MIN],
            seam: 0.0,
            ..Line::default()
        };
        while let Some(k) = stack.pop() {
            let ([a, b, c, d], angle) = folded[k];
            let p = |v: u32| pos[v as usize];
            line.hinges += 1;
            line.mean += angle;
            line.max = line.max.max(angle);
            line.at += f32::midpoint(p(a).x, p(b).x) * Vec3::X
                + f32::midpoint(p(a).y, p(b).y) * Vec3::Y
                + f32::midpoint(p(a).z, p(b).z) * Vec3::Z;
            line.y = [
                line.y[0].min(p(a).y.min(p(b).y)),
                line.y[1].max(p(a).y.max(p(b).y)),
            ];
            line.seam += f32::midpoint(seam(a).min(1e4), seam(b).min(1e4));
            line.gap += p(c).distance(p(d));
            let kept = |v: u32| {
                off_line(p(v), p(a), p(b)) / off_line(paper(v), paper(a), paper(b)).max(1e-6)
            };
            line.width += f32::midpoint(kept(c), kept(d));
            for &next in at_vertex[&a].iter().chain(&at_vertex[&b]) {
                if !seen[next] {
                    seen[next] = true;
                    stack.push(next);
                }
            }
        }
        let n = line.hinges as f32;
        line.mean /= n;
        line.at /= n;
        line.seam /= n;
        line.gap /= n;
        line.width /= n;
        out.lines.push(line);
    }
    out.lines.sort_by_key(|line| std::cmp::Reverse(line.hinges));
    out
}

/// The garment cut by the horizontal plane at the height `y`, seen from above, the front at
/// the bottom: `px` pixels a millimetre about the point `x`, `z`, and a bar of 10 mm.
fn section(garment: &Garment, pos: &[Vec3], y: f32, [x, z]: [f32; 2], px: f32) -> Vec<u8> {
    let (width, height) = (WIDTH.cast_signed(), HEIGHT.cast_signed());
    let mut rgba = vec![255_u8; (WIDTH * HEIGHT * 4) as usize];
    let mut dot = |at: [f32; 2], half: i32, colour: [u8; 3]| {
        let (cx, cy) = (at[0].round() as i32, at[1].round() as i32);
        for (dx, dy) in (-half..=half).flat_map(|dy| (-half..=half).map(move |dx| (dx, dy))) {
            let (ax, ay) = (cx + dx, cy + dy);
            if (0..width).contains(&ax) && (0..height).contains(&ay) {
                let k = ((ay * width + ax) * 4) as usize;
                rgba[k..k + 3].copy_from_slice(&colour);
            }
        }
    };
    let place = |p: [f32; 2]| {
        [
            0.5 * width as f32 + (p[0] - x) * px,
            0.5 * height as f32 + (p[1] - z) * px,
        ]
    };
    let half = (px / 6.0).round() as i32;
    let mut line = |from: [f32; 2], to: [f32; 2], colour: [u8; 3]| {
        let (a, b) = (place(from), place(to));
        let steps = (a[0] - b[0]).abs().max((a[1] - b[1]).abs()).ceil().max(1.0) as u32;
        for k in 0..=steps {
            let t = k as f32 / steps as f32;
            dot(
                [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t],
                half,
                colour,
            );
        }
    };
    for t in garment.indices.as_chunks::<3>().0 {
        let p = t.map(|v| pos[v as usize]);
        // Where the sides of the triangle go through the plane.
        let mut cut = [[0.0_f32; 2]; 3];
        let mut found = 0;
        for k in 0..3 {
            let (a, b) = (p[k], p[(k + 1) % 3]);
            if (a.y - y) * (b.y - y) < 0.0 {
                let at = a + (b - a) * ((y - a.y) / (b.y - a.y));
                cut[found] = [at.x, at.z];
                found += 1;
            }
        }
        if found == 2 {
            line(cut[0], cut[1], [20, 20, 20]);
        }
    }
    let corner = [x - 0.45 * width as f32 / px, z + 0.45 * height as f32 / px];
    line(corner, [corner[0] + 10.0, corner[1]], [200, 30, 30]);
    rgba
}

/// `json` at `size` in `fabric`, worn in the product until it is still (`Ok(true)`), given up
/// (`Ok(false)`) or not to be worn, with the reason (`gonna` falls off in every fabric: nothing
/// holds the half that is not there). With `MOU_FOLD_EVERY` the folds are printed on the way.
/// `None` without a GPU.
fn worn(json: &str, fabric: FabricPreset, size: u32) -> Option<(App, Result<bool, String>)> {
    let gpu = gpu_or_skip()?;
    let mut app = app_sized(gpu, json, PhysicalSize::new(128, 128), size);
    app.set_drape_speed(4.0);
    if std::env::var("MOU_FOLD_TOUCH").as_deref() == Ok("off") {
        app.set_drape_touch(false);
    }
    if fabric != FabricPreset::Tela {
        app.engine_mut().submit(Command::Edit {
            edit: Edit::SetFabric { fabric },
            gesture: Some(GestureId(1)),
        });
    }
    app.engine_mut().submit(Command::SetWorn { on: true });
    let every: Option<u32> = std::env::var("MOU_FOLD_EVERY")
        .ok()
        .map(|n| n.parse().expect("MOU_FOLD_EVERY=<frames>"));
    let mut clock = Clock(0.0);
    for frame in 1..=GIVE_UP {
        clock.frame(&mut app);
        if every.is_some_and(|n| frame % n == 0) && app.engine().scene().drape.garment().is_some() {
            let pos = positions(&app);
            let f = folds(&app, &pos);
            println!(
                "    frame {frame}, step {}: {:?} past 90/120/150°, sharpest {:.1}°",
                app.cloth_steps().0,
                f.over,
                f.sharpest
            );
        }
        match app.engine().drape_view().state {
            DrapeState::Still {} => return Some((app, Ok(true))),
            DrapeState::Unavailable { reason } => {
                let steps = app.cloth_steps().0;
                return Some((app, Err(format!("{reason:?} after {steps} steps"))));
            }
            _ => {}
        }
    }
    Some((app, Ok(false)))
}

#[test]
#[ignore = "a measure that prints: how tightly the cloth folds at rest"]
fn the_folds_at_rest_are_printed() {
    let only = asked("MOU_ONLY");
    let fabrics = asked("MOU_FABRIC");
    let sizes = asked("MOU_SIZE").unwrap_or_else(|| vec!["44".to_owned()]);
    let lines = std::env::var("MOU_FOLD_LINES").is_ok();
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
                let size: u32 = size.parse().expect("a size");
                let Some((app, still)) = worn(json, fabric, size) else {
                    return;
                };
                let still = match still {
                    Ok(still) => still,
                    Err(reason) => {
                        println!("{name} {size} {key}: not worn, {reason}");
                        continue;
                    }
                };
                let pos = positions(&app);
                let f = folds(&app, &pos);
                let (run, rest) = app.cloth_steps();
                let area = if SKIRTS.contains(&name) {
                    format!(", hem {:.1} cm²", Ring::of(&app).area(&pos) / 100.0)
                } else {
                    String::new()
                };
                println!(
                    "{name} {size} {key}: {} {} steps, {} cross, {} hinges, {:?} past \
                     90/120/150°, sharpest {:.1}°{area}",
                    if still && !app.cloth_given_up() {
                        "still"
                    } else {
                        "MOVING"
                    },
                    rest.unwrap_or(run),
                    crossed(&app, &pos),
                    app.engine()
                        .scene()
                        .drape
                        .garment()
                        .expect("worn")
                        .hinges
                        .len(),
                    f.over,
                    f.sharpest,
                );
                if let Ok(dir) = std::env::var("MOU_FOLD_SECTION") {
                    std::fs::create_dir_all(&dir).expect("the folder of the sections");
                    let garment = app.engine().scene().drape.garment().expect("worn");
                    let heights = asked("MOU_FOLD_Y").unwrap_or_else(|| vec!["800".to_owned()]);
                    for y in heights {
                        let at: f32 = y.parse().expect("a height, mm");
                        let whole = section(garment, &pos, at, [0.0, 20.0], 1.7);
                        write_bmp(&format!("{dir}/{name}-{size}-{key}-y{y}.bmp"), &whole);
                        // Near: the back beside the centre, and the left side.
                        for (what, middle) in [("back", [0.0, -85.0]), ("side", [200.0, 40.0])] {
                            let near = section(garment, &pos, at, middle, 7.0);
                            write_bmp(&format!("{dir}/{name}-{size}-{key}-y{y}-{what}.bmp"), &near);
                        }
                    }
                }
                if lines {
                    for line in &f.lines {
                        println!(
                            "    {} hinges, mean {:.0}° max {:.0}°, at {:.0} (y {:.0}–{:.0}), \
                             {:.0} mm from a seam, layers {:.1} mm apart, width kept {:.2}",
                            line.hinges,
                            line.mean,
                            line.max,
                            line.at,
                            line.y[0],
                            line.y[1],
                            line.seam,
                            line.gap,
                            line.width,
                        );
                    }
                }
            }
        }
    }
}

/// No hinge of a garment of silk at rest is folded past this, degrees. A fold closed until
/// the contact stops it stands at 172° on the lattice of the product (the module doc) and
/// its neighbours past 150°; a loop held open by bending reads 110° to 130°.
const PRESSED_DEG: f32 = 150.0;

/// Silk falls in folds that stay open: the wheel skirt and the dress, the two garments the
/// pressed creases were seen on (`docs/plans/occhio-note.md`, "The sharp fold"), come to rest
/// in silk without a hinge folded like a pressed crease, and without a crossing. Before
/// `mou_sim::cpu::fold` the wheel had 32 hinges past 150° and the sharpest at 172.5°, the
/// dress 12 and 169.3°; with it none past 120° on the wheel (117.9°) and none past 127° on
/// the dress.
#[test]
fn silk_falls_in_folds_that_stay_open() {
    for (name, json) in GARMENTS {
        if !["gonna-ruota", "abito"].contains(&name) {
            continue;
        }
        let Some((app, still)) = worn(json, FabricPreset::Seta, 44) else {
            return;
        };
        let still = still.expect("worn");
        let pos = positions(&app);
        let f = folds(&app, &pos);
        println!(
            "{name} in silk: {:?} hinges past 90/120/150°, sharpest {:.1}°",
            f.over, f.sharpest
        );
        assert!(still && !app.cloth_given_up(), "{name}: not at rest");
        assert_eq!(crossed(&app, &pos), 0, "{name}: the cloth crosses itself");
        assert!(
            f.sharpest < PRESSED_DEG,
            "{name}: a fold closed to {:.1}°",
            f.sharpest
        );
    }
}
