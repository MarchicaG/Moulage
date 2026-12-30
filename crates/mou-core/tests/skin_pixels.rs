//! No skin is seen through the garment, from any side and from near (D210): in the renders of
//! the product, over the whole figure and at the shoulders, the armpits, the breasts and the
//! heels, where the triangles of the cloth cut up to 2 mm under the skin.
//!
//! `cloth_pixels.rs` asks whether the ray of a pixel meets the garment about where it meets
//! the skin. That says nothing of the skin that sticks out past the outline of the garment,
//! where the ray meets no cloth at all. Here the skin itself is asked, wherever it is seen
//! from:
//!
//! - every view is drawn twice, the body blue and the body black: the difference is what the
//!   body gives to each pixel, in any fabric, down to one sample of the multisampling;
//! - the skin at a point is **through the cloth** when the nearest cloth, as the simulation has
//!   it, is within [`UNDER_MM`] of it on its inner side, straight under it, and the garment as
//!   it is drawn (`common/drawn.rs`) is over that skin or under it, along its normal. Beside a
//!   border neither holds, and the skin is bare;
//! - a pixel the body shows in is a **fault** when at one of its places (the centre and the
//!   four samples) the ray meets skin that is through the cloth, and at none bare skin, nor in
//!   the pixels around: beside a border the eye may look a little way in under it. Skin past
//!   the outline of the garment has the background beside it, not bare skin.
//!
//! Where the ray meets the garment first at every place, and the body still shows in a sample,
//! no skin is through the cloth: it is a border, or the hairline between the two sides of a
//! seam. Those are printed ("between"), with the pixels beside a border, and held by nothing
//! here.
//!
//! ```text
//! cargo test -p mou-core --release --test skin_pixels -- --ignored --nocapture
//! ```
//!
//! `MOU_ONLY=tuta`, `MOU_SIZE=54`, `MOU_FABRIC=seta` choose one case; `MOU_PIXELS_DUMP=<folder>`
//! writes every view, and again with the faults in red and what is between in green.
#![cfg(all(feature = "gpu", not(target_arch = "wasm32")))]
#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]

#[allow(dead_code)]
#[path = "common/drape_app.rs"]
mod drape_app;
#[allow(dead_code)]
#[path = "common/drawn.rs"]
mod drawn;
#[path = "common/shape_pass.rs"]
mod shape_pass;
#[allow(dead_code)]
#[path = "common/shot.rs"]
mod shot;

use std::collections::HashMap;
use std::fmt::Write as _;

use drape_app::{Clock, Skin, app_sized, gpu_or_skip};
use glam::{Vec2, Vec3, Vec3A};
use mou_core::camera::Camera;
use mou_core::refs::LandmarkKey;
use mou_core::{App, Command, Edit, FabricPreset, GestureId, ViewPreset};
use mou_math::Ray;
use mou_mesh::bvh::Bvh;
use mou_mesh::topology::Topology;
use mou_render::PhysicalSize;
use mou_sim::cpu::BAND_JUMP;
use shot::{BODY_GREY, Eye, HEIGHT, WIDTH, shot, write_bmp};

/// The name and the document of golden garments.
macro_rules! golden {
    ($($name:literal),* $(,)?) => {
        [$(($name, include_str!(concat!("../../../tests/golden/", $name, "/project.json")))),*]
    };
}

/// The nine of `skin_cover.rs`.
const GARMENTS: [(&str, &str); 9] = golden![
    "abito",
    "abito-chemisier",
    "abito-lungo",
    "abito-monospalla",
    "camicetta",
    "corpetto-manica",
    "corpetto-manica-lunga",
    "corpetto-piega",
    "tuta",
];

const BLUE: [f32; 4] = [0.0, 0.0, 1.0, 1.0];
const BLACK: [f32; 4] = [0.0, 0.0, 0.0, 1.0];
/// The least the body gives to a pixel it shows in, linear: the darkest skin gives 0.19, and
/// one sample of four a quarter of it.
const SHOWS: f32 = 0.03;
/// How far under the skin the cloth may be that still covers it, mm: three times the worst.
const UNDER_MM: f32 = 6.0;
/// The nearest cloth is straight under the skin within 45 degrees of the normal.
const STRAIGHT: f32 = 0.7;
/// Where the four samples of a pixel are (as in `cloth_pixels.rs`), and its centre.
const PLACES: [Vec2; 5] = [
    Vec2::new(0.5, 0.5),
    Vec2::new(0.375, 0.125),
    Vec2::new(0.875, 0.375),
    Vec2::new(0.125, 0.625),
    Vec2::new(0.625, 0.875),
];
/// The centres of the four pixels around.
const AROUND: [Vec2; 4] = [
    Vec2::new(-0.5, 0.5),
    Vec2::new(1.5, 0.5),
    Vec2::new(0.5, -0.5),
    Vec2::new(0.5, 1.5),
];
/// How much nearer than the whole figure a place is seen: 0.3 mm a pixel, not 2.4.
const NEAR: f32 = 8.0;
/// Four steps a frame: the same rest, a test four times as short.
const SPEED: f32 = 4.0;

/// A surface of the garment, nine flat triangles for each of the simulation.
struct Surface {
    topo: Topology,
    pos: Vec<Vec3A>,
    bvh: Bvh,
}

impl Surface {
    /// Three vertices per triangle.
    fn new(pos: Vec<Vec3A>) -> Self {
        let triangles: Vec<[u32; 3]> = (0..pos.len() as u32 / 3)
            .map(|t| [3 * t, 3 * t + 1, 3 * t + 2])
            .collect();
        let topo = Topology::from_triangles(pos.len() as u32, &triangles)
            .expect("triangles apart are a mesh");
        let bvh = Bvh::build(&topo, &pos);
        Self { topo, pos, bvh }
    }

    fn first(&self, ray: &Ray, most: f32) -> Option<f32> {
        let hit = self.bvh.raycast(&self.topo, &self.pos, ray, most)?;
        Some(hit.t)
    }
}

/// The garment.
struct Cloth {
    /// Rounder than its triangles (D204), where the simulation has it.
    raw: Surface,
    /// As it is drawn: off the skin too (D210).
    drawn: Surface,
}

/// What the eye may see at a place of a pixel.
#[derive(Clone, Copy, PartialEq)]
enum Sight {
    /// Skin with no garment before it nor under it.
    Bare,
    /// Skin the garment lies under: through the cloth.
    Through,
    /// The garment before any skin, or neither.
    Other,
}

fn sight(skin: &Skin, cloth: &Cloth, ray: &Ray) -> Sight {
    let Some(on_skin) = skin.bvh.raycast(skin.topo, skin.pos, ray, f32::MAX) else {
        return Sight::Other;
    };
    let before = |surface: &Surface| surface.first(ray, on_skin.t).is_some();
    let at = ray.at(on_skin.t);
    let corners = skin.topo.face_vertices(on_skin.point.face);
    let normal: Vec3A = corners
        .iter()
        .zip(on_skin.point.barycentric())
        .map(|(v, share)| skin.normals[v.0 as usize] * share)
        .sum::<Vec3A>()
        .normalize_or_zero();
    // The garment is on this skin.
    let down = Ray {
        origin: at + normal * UNDER_MM,
        dir: -normal,
    };
    let covered = cloth.drawn.first(&down, 2.0 * UNDER_MM).is_some();
    let raw = &cloth.raw;
    if before(raw) {
        return if covered || before(&cloth.drawn) {
            Sight::Other
        } else {
            Sight::Bare
        };
    }
    let through = covered
        && raw
            .bvh
            .closest_point(&raw.topo, &raw.pos, at, UNDER_MM, |_| true)
            .is_some_and(|hit| (hit.position - at).dot(normal) <= -STRAIGHT * hit.dist);
    if through {
        Sight::Through
    } else if before(&cloth.drawn) {
        Sight::Other
    } else {
        Sight::Bare
    }
}

/// The pixels the body shows in, and which of them are faults.
#[derive(Default)]
struct Seen {
    body: usize,
    faults: Vec<usize>,
    /// Pixels where the garment is before the skin at every place.
    between: Vec<usize>,
}

fn linear(byte: u8) -> f32 {
    let c = f32::from(byte) / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// Judges a view drawn with the body `blue` and `black`, on every core.
fn judge(skin: &Skin, cloth: &Cloth, camera: &Camera, blue: &[u8], black: &[u8]) -> Seen {
    let viewport = Vec2::new(WIDTH as f32, HEIGHT as f32);
    let shows = |i: usize| linear(blue[4 * i + 2]) - linear(black[4 * i + 2]) > SHOWS;
    let rows = |first: usize, step: usize| {
        let mut seen = Seen::default();
        for y in (first..HEIGHT as usize).step_by(step) {
            for x in 0..WIDTH as usize {
                let i = y * WIDTH as usize + x;
                if !shows(i) {
                    continue;
                }
                seen.body += 1;
                let corner = Vec2::new(x as f32, y as f32);
                let mut through = false;
                let bare = PLACES.iter().any(|&place| {
                    let ray = camera.pixel_ray(corner + place, viewport);
                    let sight = sight(skin, cloth, &ray);
                    through |= sight == Sight::Through;
                    sight == Sight::Bare
                });
                if !bare {
                    let beside = || {
                        AROUND.iter().any(|&place| {
                            let ray = camera.pixel_ray(corner + place, viewport);
                            sight(skin, cloth, &ray) == Sight::Bare
                        })
                    };
                    if through && !beside() {
                        seen.faults.push(i);
                    } else {
                        seen.between.push(i);
                    }
                }
            }
        }
        seen
    };
    let cores = std::thread::available_parallelism()
        .map_or(4, usize::from)
        .min(6);
    std::thread::scope(|scope| {
        let parts: Vec<_> = (0..cores)
            .map(|first| scope.spawn(move || rows(first, cores)))
            .collect();
        parts.into_iter().fold(Seen::default(), |mut all, part| {
            let part = part.join().expect("a judge");
            all.body += part.body;
            all.faults.extend(part.faults);
            all.between.extend(part.between);
            all
        })
    })
}

/// The eye that brings `place` to the middle, [`NEAR`] times nearer, from the side of `view`.
fn near(app: &mut App, clock: &mut Clock, view: ViewPreset, place: Vec3) -> Eye {
    // The camera of the whole figure, as `shot` frames it.
    shot(app, clock, Eye::of(view), BLUE);
    let camera = app.engine().camera();
    let clip = camera.proj(WIDTH as f32 / HEIGHT as f32) * camera.view() * place.extend(1.0);
    let share = Vec2::new(0.5 + 0.5 * clip.x / clip.w, 0.5 - 0.5 * clip.y / clip.w);
    let at = (Vec2::splat(0.5) - share * NEAR) / (1.0 - NEAR);
    Eye::near(view, NEAR, at.to_array())
}

const VIEWS: [(ViewPreset, &str); 4] = [
    (ViewPreset::Front, "front"),
    (ViewPreset::Back, "back"),
    (ViewPreset::Left, "left"),
    (ViewPreset::Right, "right"),
];

/// The garment of `app` at rest, and the most its points are drawn from where the simulation
/// has them, mm: anywhere, and at a free border.
fn cloth(app: &App) -> (Cloth, [f32; 2]) {
    let [raw, lifted] = [drawn::source_unlifted(), drawn::source()].map(|s| drawn::drawn(app, &s));
    let moved = |k: usize| raw[k].at.distance(lifted[k].at);
    let drape = &app.engine().scene().drape;
    let garment = drape.garment().expect("the garment worn");
    // The first point of every side of a triangle, both ways: its two ends, then the two between.
    let mut sides: HashMap<[u32; 2], [usize; 4]> = HashMap::new();
    for (t, corners) in garment.indices.as_chunks::<3>().0.iter().enumerate() {
        for k in 0..3 {
            let next = (k + 1) % 3;
            let points = [k, next, 3 + 2 * k, 4 + 2 * k].map(|p| drawn::POINTS * t + p);
            sides.insert([corners[k], corners[next]], points);
            sides.insert([corners[next], corners[k]], points);
        }
    }
    let loops = drape.loops();
    let border = loops.bands.iter().flat_map(|band| {
        let own = &loops.vertices[band.first as usize..(band.first + band.count) as usize];
        let ends = own.iter().zip(own.iter().cycle().skip(1));
        ends.filter(|(from, _)| *from & BAND_JUMP == 0)
            .filter_map(|(&from, &to)| sides.get(&[from, to & !BAND_JUMP]))
            .flatten()
            .copied()
    });
    let border = border.map(moved).fold(0.0_f32, f32::max);
    let anywhere = (0..raw.len()).map(moved).fold(0.0_f32, f32::max);
    let surface = |points: &[drawn::Drawn]| {
        let patches = points.as_chunks::<{ drawn::POINTS }>().0.iter();
        let flat = patches.flat_map(|p| drawn::FLAT.as_flattened().iter().map(|&k| p[k].at.into()));
        Surface::new(flat.collect())
    };
    let cloth = Cloth {
        raw: surface(&raw),
        drawn: surface(&lifted),
    };
    (cloth, [anywhere, border])
}

/// The eyes on the body of `app`: the whole figure from the four sides, and the places from the
/// front, the back and their own side; on the left and the right, for the garment may be of one
/// side (`abito-monospalla`).
fn eyes(app: &mut App, clock: &mut Clock) -> Vec<(String, Eye)> {
    let body = &app.engine().scene().body;
    let mark = |key| Vec3::from(body.skin_landmark(key).unwrap_or(body.landmark(key)));
    let heel = |side: f32| {
        let skin = body.skin_positions().iter();
        let at = skin
            .filter(|p| p.x * side > 0.0 && p.y < 60.0)
            .min_by(|a, b| a.z.total_cmp(&b.z));
        Vec3::from(*at.expect("a heel"))
    };
    let places = [
        ("shoulder-l", mark(LandmarkKey::ShoulderL)),
        ("shoulder-r", mark(LandmarkKey::ShoulderR)),
        ("armpit-l", mark(LandmarkKey::UnderarmL)),
        ("armpit-r", mark(LandmarkKey::UnderarmR)),
        ("breast-l", mark(LandmarkKey::BustApexL)),
        ("breast-r", mark(LandmarkKey::BustApexR)),
        ("heel-l", heel(1.0)),
        ("heel-r", heel(-1.0)),
    ];
    let mut out = Vec::new();
    for (view, side) in VIEWS {
        out.push((format!("{side}/whole"), Eye::of(view)));
        for (place, at) in places {
            let hidden = (view == ViewPreset::Left && at.x < 0.0)
                || (view == ViewPreset::Right && at.x > 0.0);
            if !hidden {
                out.push((format!("{side}/{place}"), near(app, clock, view, at)));
            }
        }
    }
    out
}

/// Writes the view as `path`.bmp and, with something in `seen`, `path`-faults.bmp.
fn dump(path: &str, mut pixels: Vec<u8>, seen: &Seen) {
    write_bmp(&format!("{path}.bmp"), &pixels);
    if seen.faults.is_empty() && seen.between.is_empty() {
        return;
    }
    for (marked, colour) in [(&seen.faults, [255, 0, 0]), (&seen.between, [0, 255, 0])] {
        for &i in marked {
            pixels[4 * i..4 * i + 3].copy_from_slice(&colour);
        }
    }
    write_bmp(&format!("{path}-faults.bmp"), &pixels);
}

/// One garment at rest: the faults of every view, printed.
fn faults(name: &str, json: &str, size: u32, fabric: FabricPreset) -> Option<Vec<(String, usize)>> {
    let mut app = app_sized(gpu_or_skip()?, json, PhysicalSize::new(WIDTH, HEIGHT), size);
    app.set_drape_speed(SPEED);
    app.engine_mut().submit(Command::Edit {
        edit: Edit::SetFabric { fabric },
        gesture: Some(GestureId(1)),
    });
    app.engine_mut().submit(Command::SetWorn { on: true });
    let mut clock = Clock(0.0);
    clock.until_still(&mut app);
    let (cloth, [anywhere, border]) = cloth(&app);
    let body = &app.engine().scene().body;
    let (topo, pos) = (body.topology().clone(), body.skin_positions().to_vec());
    let normals = body.skin_normals().to_vec();
    let skin = Skin {
        topo: &topo,
        pos: &pos,
        normals: &normals,
        bvh: Bvh::build(&topo, &pos),
    };
    let dir = std::env::var("MOU_PIXELS_DUMP").ok();
    let (mut out, mut said, mut between) = (Vec::new(), String::new(), 0);
    for (place, eye) in eyes(&mut app, &mut clock) {
        let [blue, black] = [BLUE, BLACK].map(|body| shot(&mut app, &mut clock, eye, body));
        let seen = judge(&skin, &cloth, app.engine().camera(), &blue, &black);
        between += seen.between.len();
        if !seen.faults.is_empty() {
            let _ = write!(said, " {place} {}", seen.faults.len());
        }
        if let Some(dir) = &dir {
            let place = place.replace('/', "-");
            let pixels = shot(&mut app, &mut clock, eye, BODY_GREY);
            dump(
                &format!("{dir}/{name}-{size}-{fabric:?}-{place}"),
                pixels,
                &seen,
            );
        }
        out.push((place, seen.faults.len()));
    }
    let total: usize = out.iter().map(|(_, n)| n).sum();
    println!(
        "{name} {size} {fabric:?}: {total} px of skin through the cloth, {between} between, \
         moved {anywhere:.2} mm at most, {border:.2} at a border;{said}"
    );
    Some(out)
}

/// The two garments with the most of it before D210: 178 and 339 px, past the shoulders and the
/// back of the armpits.
#[test]
fn no_skin_is_seen_past_the_shoulders_and_the_armpits() {
    for (name, size) in [("abito", 38), ("corpetto-piega", 54)] {
        let garment = GARMENTS.iter().find(|(own, _)| *own == name);
        let (_, json) = garment.expect("one of the nine");
        let Some(views) = faults(name, json, size, FabricPreset::Tela) else {
            return;
        };
        let seen: Vec<_> = views.iter().filter(|(_, n)| *n > 0).collect();
        assert!(seen.is_empty(), "{name} {size}: px of skin {seen:?}");
    }
}

#[test]
#[ignore = "9 garments at 3 sizes in 2 fabrics, 28 views each"]
fn no_skin_is_seen_through_any_garment() {
    let asked = |name: &str| std::env::var(name).ok();
    let (only, size_only, fabric_only) =
        (asked("MOU_ONLY"), asked("MOU_SIZE"), asked("MOU_FABRIC"));
    let (mut run, mut whole, mut near) = (0, 0, 0);
    for (name, json) in GARMENTS {
        for size in [38, 44, 54] {
            for fabric in [FabricPreset::Tela, FabricPreset::Seta] {
                let key = format!("{fabric:?}");
                if only.as_ref().is_some_and(|o| o != name)
                    || size_only.as_ref().is_some_and(|s| *s != size.to_string())
                    || fabric_only
                        .as_ref()
                        .is_some_and(|f| !f.eq_ignore_ascii_case(&key))
                {
                    continue;
                }
                let Some(views) = faults(name, json, size, fabric) else {
                    return;
                };
                run += 1;
                for (view, n) in views {
                    if view.ends_with("whole") {
                        whole += n;
                    } else {
                        near += n;
                    }
                }
            }
        }
    }
    assert!(run > 0, "nothing chosen");
    println!("{run} garments: {whole} px in the whole figures, {near} px from near");
    assert_eq!((whole, near), (0, 0), "px of skin through the cloth");
}
