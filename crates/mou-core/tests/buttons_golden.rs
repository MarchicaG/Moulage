//! The two buttoned garments of the golden ones as worn (M8, T7): the blouse and the shirt dress,
//! fallen, pulled by the pointer and let go.
//!
//! The middle of a button is held to a millimetre from the cloth in every frame, its rim only at
//! rest: a disc does not bend, and on a fold under the hand it stands off (4.5 mm seen).
//!
//! Without a GPU adapter the test prints a warning and passes, unless `MOU_REQUIRE_GPU=1`.
#![cfg(all(feature = "gpu", not(target_arch = "wasm32")))]
#![allow(clippy::many_single_char_names)] // corners and shares of triangles

#[allow(dead_code)]
#[path = "common/drape_app.rs"]
mod drape_app;

use drape_app::{Clock, app_sized, gpu_or_skip, positions};
use glam::{Vec2, Vec3};
use mou_core::{App, Command, GestureId, PointerDevice, PointerPhase, PointerRole};
use mou_render::PhysicalSize;
use mou_sim::cross::{CrossWork, crossings, weld_classes};

const CAMICETTA: &str = include_str!("../../../tests/golden/camicetta/project.json");
const CHEMISIER: &str = include_str!("../../../tests/golden/abito-chemisier/project.json");
const SIZE: PhysicalSize = PhysicalSize::new(600, 800);

fn pointer(app: &mut App, phase: PointerPhase, at: Vec2) {
    app.engine_mut().submit(Command::Pointer {
        phase,
        x_px: at.x,
        y_px: at.y,
        role: PointerRole::Tool,
        device: PointerDevice::Mouse,
        gesture: GestureId(7),
    });
}

/// The pixel where `p` is seen.
fn pixel(app: &App, p: Vec3) -> Vec2 {
    let size = app.engine().viewport().size_css();
    let camera = app.engine().camera();
    let clip = camera.proj(size.x / size.y) * camera.view() * p.extend(1.0);
    let ndc = clip.truncate() / clip.w;
    Vec2::new(
        f32::midpoint(ndc.x, 1.0) * size.x,
        (1.0 - ndc.y) * 0.5 * size.y,
    )
}

/// How many pairs of triangles cross.
fn crossed(app: &App, at: &[Vec3]) -> u32 {
    let garment = app.engine().scene().drape.garment().expect("worn");
    let at: Vec<[f32; 4]> = at.iter().map(|p| [p.x, p.y, p.z, 0.0]).collect();
    let mut weld = Vec::new();
    weld_classes(garment.vertex_count(), &garment.links, &mut weld);
    crossings(&at, &garment.indices, &weld, &mut CrossWork::new()).pairs
}

/// The middle of every button, and how far the cloth of the farther half is from it, mm.
fn discs(app: &App, at: &[Vec3]) -> Vec<(Vec3, f32)> {
    let buttons = &app.engine().scene().drape.buttons().buttons;
    let each = buttons.iter().map(|b| {
        let [p, q, r, s] = b.at.map(|v| at[v as usize]);
        let t = 2.0 * b.share[1];
        // Each half has its own point there: the disc is between the two.
        let (above, below) = (p.lerp(q, t), r.lerp(s, t));
        let middle = 0.5 * (above + below);
        (middle, middle.distance(above).max(middle.distance(below)))
    });
    each.collect()
}

/// The point of the triangle `t` nearest to `p`.
fn nearest(p: Vec3, [a, b, c]: [Vec3; 3]) -> Vec3 {
    let normal = (b - a).cross(c - a);
    let inside = |u: Vec3, v: Vec3| normal.cross(v - u).dot(p - u) >= 0.0;
    if inside(a, b) && inside(b, c) && inside(c, a) {
        return p - normal * (p - a).dot(normal) / normal.length_squared();
    }
    let on = |u: Vec3, v: Vec3| {
        let along = (p - u).dot(v - u) / (v - u).length_squared();
        u.lerp(v, along.clamp(0.0, 1.0))
    };
    let ends = [on(a, b), on(b, c), on(c, a)];
    ends.into_iter()
        .min_by(|u, v| p.distance_squared(*u).total_cmp(&p.distance_squared(*v)))
        .expect("three")
}

/// How far from the cloth the rim of a button is at most, mm, the button laid flat on the cloth
/// as the shader lays it: a disc does not bend.
fn rim(app: &App, at: &[Vec3]) -> f32 {
    let drape = &app.engine().scene().drape;
    let garment = drape.garment().expect("worn");
    let triangles = garment.indices.as_chunks::<3>().0;
    let mut most = 0.0_f32;
    for (b, (middle, _)) in drape.buttons().buttons.iter().zip(discs(app, at)) {
        let radius = 0.5 * b.size_mm;
        let near: Vec<_> = triangles
            .iter()
            .filter(|t| t.iter().any(|&v| at[v as usize].distance(middle) < 40.0))
            .collect();
        // The normals of the solver: of the faces about the vertex, by their area.
        let normal = |v: u32| {
            let faces = near.iter().filter(|t| t.contains(&v));
            let sum: Vec3 = faces
                .map(|t| {
                    let [a, b, c] = t.map(|v| at[v as usize]);
                    (b - a).cross(c - a)
                })
                .sum();
            sum.normalize()
        };
        let n: Vec3 = b.at.iter().zip(b.share).map(|(&v, w)| normal(v) * w).sum();
        let n = n.normalize();
        let [p, q, r, s] = b.at.map(|v| at[v as usize]);
        let climb = p - q + r - s;
        let up = (climb - n * climb.dot(n)).normalize();
        for k in 0..16_u8 {
            let (sin, cos) = (std::f32::consts::TAU * f32::from(k) / 16.0).sin_cos();
            let p = middle + radius * (up.cross(n) * cos + up * sin);
            let off = near
                .iter()
                .map(|t| p.distance(nearest(p, t.map(|v| at[v as usize]))));
            most = most.max(off.fold(f32::MAX, f32::min));
        }
    }
    most
}

fn worst(discs: &[(Vec3, f32)]) -> f32 {
    discs.iter().fold(0.0, |m, d| m.max(d.1))
}

#[test]
fn the_buttoned_garments_rest_and_are_pulled() {
    let mut bad = Vec::new();
    for (name, json) in [("camicetta", CAMICETTA), ("abito-chemisier", CHEMISIER)] {
        for size in [38, 44, 54] {
            let Some(gpu) = gpu_or_skip() else {
                return;
            };
            let mut app = app_sized(gpu, json, SIZE, size);
            app.set_drape_speed(4.0);
            app.engine_mut().submit(Command::SetWorn { on: true });
            let mut clock = Clock(0.0);
            let (_, frames) = clock.until_still(&mut app);
            app.set_drape_speed(mou_core::DRAPE_SPEED);
            for _ in 0..5 {
                clock.frame(&mut app);
            }
            let rest = positions(&app);
            let own = discs(&app, &rest);
            assert!(own.len() > 3, "{name} {size}: {} buttons", own.len());
            let still = crossed(&app, &rest);
            let at_rest = worst(&own);
            let rim_rest = rim(&app, &rest);
            let mut rim_held = 0.0_f32;

            // Taken beside the last button but one, and pulled up and aside.
            let from = pixel(&app, own[own.len() - 2].0 + Vec3::new(12.0, 0.0, 0.0));
            let drag = Vec2::new(45.0, -60.0);
            pointer(&mut app, PointerPhase::Down, from);
            let (mut held, mut pulled) = (0.0_f32, 0.0_f32);
            let mut taken = 0;
            for i in 1..=90_u8 {
                let share = f32::from(i.min(40)) / 40.0;
                pointer(&mut app, PointerPhase::Move, from + drag * share);
                clock.frame(&mut app);
                taken += u32::from(app.engine().cloth_hold().is_some());
                let now = positions(&app);
                assert!(now.iter().all(|p| p.is_finite()), "{name} {size}");
                let discs = discs(&app, &now);
                held = held.max(worst(&discs));
                rim_held = rim_held.max(rim(&app, &now));
                let moved = discs.iter().zip(&own).map(|(a, b)| a.0.distance(b.0));
                pulled = pulled.max(moved.fold(0.0, f32::max));
            }
            pointer(&mut app, PointerPhase::Up, from + drag);
            clock.until_still(&mut app);
            let after = positions(&app);
            let left = crossed(&app, &after);
            println!(
                "{name} {size}: {} buttons, still after {frames} frames (given up: {}), {still} \
                 crossings; discs off the cloth {at_rest:.3} mm at rest, {held:.3} held; rims {rim_rest:.2} and {rim_held:.2} (a button \
                 pulled {pulled:.0} mm, held {taken} frames of 90); let go, {left} crossings",
                own.len(),
                app.cloth_given_up()
            );
            if still > 0
                || left > 0
                || at_rest > 1.0
                || rim_rest > 1.0
                || held > 1.0
                || pulled < 20.0
                || taken < 60
            {
                bad.push(format!("{name} {size}"));
            }
        }
    }
    assert_eq!(bad, Vec::<String>::new());
}
