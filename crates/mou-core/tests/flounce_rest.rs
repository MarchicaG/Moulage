//! The flounce on the garment worn, let fall in the product until it is still (M8,
//! `docs/plans/M8-volant.md`, T7), at the nine sizes in Tela: the straight skirt and the wheel skirt
//! with one on the hem, 80 mm deep and twice as long at the outer edge, as the tool gives it, and the
//! dress with one in its two side seams; then the straight skirt with one 50 mm deep and half as long
//! again and the dress with one of 150. Each time:
//!
//! - it is worn with its flounce, posed with nothing crossed, and comes to rest within ten seconds;
//! - at rest no two triangles cross;
//! - the flounce is within 1 mm of what it is sewn to, and so are the seams of the garment.
//!
//! Each case prints a line with what it measured. With `MOU_FLOUNCE_SHOTS=<folder>` it writes what
//! the product draws, from four sides and near.
//!
//! ```text
//! cargo test -p mou-core --release --test flounce_rest -- --nocapture
//! ```
//!
//! Without a GPU adapter the tests print a warning and pass, unless `MOU_REQUIRE_GPU=1` is set.
#![cfg(all(feature = "gpu", not(target_arch = "wasm32")))]
#![allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]

#[path = "common/drape_app.rs"]
#[allow(dead_code)]
mod drape_app;
#[path = "common/shot.rs"]
#[allow(dead_code)]
mod shot;
#[path = "common/worn_rest.rs"]
#[allow(dead_code)]
mod worn_rest;

use drape_app::{Clock, app_sized, gpu_or_skip, positions};
use mou_core::{App, Command, CurveId, DrapeState, FlounceSpec, GestureId, ViewPreset};
use mou_render::PhysicalSize;
use mou_sim::cpu::Cloth;
use mou_sim::touch::{TOUCH_REACH_MM, cell_of_garment, rest_edge_max, rest_radius_max};
use shot::{BODY_GREY, Eye, HEIGHT, WIDTH, write_bmp};
use worn_rest::crossed;

const SIZES: [u32; 9] = [38, 40, 42, 44, 46, 48, 50, 52, 54];

/// The most two vertices sewn together are apart at rest, mm.
const SEWN_MM: f32 = 1.0;

/// The same of the seams of the garment itself, mm. The side seam of the dress at 38, at the waist, is
/// the widest: 0.67 mm without a flounce, 0.90 with one of 80 mm in it, 0.92 with one of 150.
const SEAM_MM: f32 = 1.0;

/// The most steps of 1/60 s to the rest: ten seconds (`docs/plans/M8-volant.md`).
const REST_STEPS: u32 = 600;

/// Four steps a frame: the same rest, in a quarter of the frames.
const SPEED: f32 = 4.0;

fn golden(name: &str) -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/golden")
        .join(name)
        .join("project.json");
    std::fs::read_to_string(path).expect("a golden garment")
}

fn put(app: &mut App, (curve, depth_mm, fullness): (u32, f64, f64)) {
    let engine = app.engine_mut();
    let gesture = GestureId(701);
    engine.submit(Command::SetFlounce {
        curve: CurveId(curve),
        flounce: Some(FlounceSpec { depth_mm, fullness }),
        gesture,
    });
    engine.submit(Command::EndGesture { gesture });
}

/// `name` at `size` with a flounce on `curve`, or without, worn and still.
fn still(name: &str, size: u32, flounce: Option<(u32, f64, f64)>) -> Option<(App, Clock)> {
    let gpu = gpu_or_skip()?;
    let view = PhysicalSize::new(WIDTH, HEIGHT);
    let mut app = app_sized(gpu, &golden(name), view, size);
    if let Some(flounce) = flounce {
        put(&mut app, flounce);
    }
    app.engine_mut().submit(Command::SetWorn { on: true });
    app.set_drape_speed(SPEED);
    let mut clock = Clock(0.0);
    let (seen, frames) = clock.until_still(&mut app);
    assert!(seen.contains(&DrapeState::Falling {}), "{name} {size}");
    print!("{name} {size} {flounce:?}: {frames} frames, ");
    Some((app, clock))
}

/// The widest pair of the flounce and the widest of the garment, mm.
fn open(app: &App) -> [f32; 2] {
    let pos = positions(app);
    let drape = &app.engine().scene().drape;
    let garment = drape.garment().expect("worn");
    let first = drape.flounce().map_or(u32::MAX, |(_, first)| first);
    let mut widest = [0.0_f32; 2];
    for link in garment.links.iter().filter(|l| l.rest1 == 0.0) {
        let gap = pos[link.a as usize].distance(pos[link.b as usize]);
        let of = &mut widest[usize::from(link.a < first && link.b < first)];
        *of = of.max(gap);
    }
    widest
}

/// The widest seams of the garment, not of the flounce: how far apart, where, and whether the line of
/// the flounce passes there.
fn widest_seams(app: &App, most: usize) {
    let pos = positions(app);
    let drape = &app.engine().scene().drape;
    let garment = drape.garment().expect("worn");
    let first = drape.flounce().map_or(u32::MAX, |(_, first)| first);
    let sewn = garment.links.iter().filter(|l| l.rest1 == 0.0);
    let on: Vec<u32> = sewn
        .clone()
        .filter(|l| l.a.max(l.b) >= first)
        .map(|l| l.a.min(l.b))
        .collect();
    let mut gaps: Vec<_> = sewn
        .filter(|l| l.a.max(l.b) < first)
        .map(|l| {
            let [a, b] = [l.a, l.b].map(|v| pos[v as usize]);
            (
                a.distance(b),
                a,
                garment.rest[l.a as usize].piece,
                garment.rest[l.b as usize].piece,
                on.contains(&l.a) || on.contains(&l.b),
            )
        })
        .collect();
    gaps.sort_by(|a, b| b.0.total_cmp(&a.0));
    for (gap, at, a, b, flounced) in gaps.iter().take(most) {
        println!("   {gap:.3} at {at:.0} pieces {a}-{b} on the line {flounced}");
    }
}

fn look(app: &mut App, clock: &mut Clock, name: &str) {
    let Ok(folder) = std::env::var("MOU_FLOUNCE_SHOTS") else {
        return;
    };
    let eyes = [
        ("front", Eye::of(ViewPreset::Front)),
        ("back", Eye::of(ViewPreset::Back)),
        ("left", Eye::of(ViewPreset::Left)),
        (
            "quarter",
            Eye {
                turn: [160.0, 0.0],
                ..Eye::near(ViewPreset::Front, 2.0, [0.5, 0.6])
            },
        ),
        ("near", Eye::near(ViewPreset::Left, 3.0, [0.5, 0.6])),
    ];
    for (what, eye) in eyes {
        let image = shot::shot(app, clock, eye, BODY_GREY);
        write_bmp(&format!("{folder}/{name}-{what}.bmp"), &image);
    }
}

fn rests(name: &str, (curve, depth_mm, fullness): (u32, f64, f64), size: u32) {
    let Some((mut app, mut clock)) = still(name, size, Some((curve, depth_mm, fullness))) else {
        return;
    };
    let drape = &app.engine().scene().drape;
    let (flounce, first) = drape.flounce().expect("a flounce");
    let rings = (flounce.count(), flounce.step_mm());
    let garment = drape.garment().expect("worn");
    let more = garment.vertex_count() - first as usize;
    assert!(!drape.pose_crosses(), "{name} {size}: posed across itself");
    let crosses = crossed(&app, &positions(&app));
    let [sewn_on, seams] = open(&app);
    println!(
        "{} steps, rings {rings:?}, +{more} of {first}, crossed {crosses}, sewn on {sewn_on:.3}, \
         seams {seams:.3}, given up {}",
        app.cloth_steps().0,
        app.cloth_given_up()
    );
    widest_seams(&app, 5);
    look(&mut app, &mut clock, &format!("{name}-{size}"));
    if std::env::var("MOU_FLOUNCE_MEASURE").is_ok() {
        return;
    }
    assert_eq!(crosses, 0, "{name} {size}");
    assert!(sewn_on < SEWN_MM, "{name} {size}: {sewn_on}");
    assert!(seams < SEAM_MM, "{name} {size}: {seams}");
    let steps = app.cloth_steps().0;
    assert!(
        !app.cloth_given_up() && steps <= REST_STEPS,
        "{name} {size}: {steps} steps"
    );
}

#[test]
fn a_flounce_on_the_hem_of_the_straight_skirt_rests() {
    for size in SIZES {
        rests("gonna-guidata", (1, 80.0, 2.0), size);
    }
}

#[test]
fn a_smaller_flounce_on_the_hem_of_the_straight_skirt_rests() {
    for size in SIZES {
        rests("gonna-guidata", (1, 50.0, 1.5), size);
    }
}

#[test]
fn a_flounce_on_the_hem_of_the_wheel_skirt_rests() {
    for size in SIZES {
        rests("gonna-ruota", (1, 80.0, 2.0), size);
    }
}

/// The broad phase of the contact looks for a triangle in cells made for its size on the paper and a
/// twentieth more ([`TOUCH_FLOUNCE_SLACK`](mou_sim::touch::TOUCH_FLOUNCE_SLACK)). No triangle of a flounce
/// outgrows that once it is grown. Before, some do: under the arm of the dress at 54 the pose has
/// 14 triangles pushed out of the skin, up to three times as large as cut, whatever the slack is.
#[test]
fn the_triangles_of_a_flounce_stay_in_their_cells() {
    // 1.5 s at 60 steps a second.
    const GROWN: u32 = 90;
    for (name, curve) in [
        ("abito", 0),
        ("abito", 2),
        ("abito", 14),
        ("gonna-ruota", 1),
    ] {
        let Some(gpu) = gpu_or_skip() else {
            return;
        };
        let mut app = app_sized(gpu, &golden(name), PhysicalSize::new(WIDTH, HEIGHT), 54);
        put(&mut app, (curve, 80.0, 2.0));
        app.engine_mut().submit(Command::SetWorn { on: true });
        app.set_drape_speed(SPEED);
        let mut clock = Clock(0.0);
        let [mut radius, mut side] = [0.0_f32; 2];
        while app.engine().drape_view().state != (DrapeState::Still {}) {
            clock.frame(&mut app);
            let drape = &app.engine().scene().drape;
            let Some(garment) = drape.garment().filter(|_| app.cloth_steps().0 > GROWN) else {
                continue;
            };
            assert_eq!(drape.flounce_left_out(), None, "{name} {curve}");
            let pos = positions(&app);
            let own = garment.own_triangles as usize;
            let cloth = garment.cloth();
            let [on, of] = [&cloth.tri_rest[..own], &cloth.tri_rest[own..]]
                .map(|tri_rest| Cloth { tri_rest, ..cloth });
            let cell = cell_of_garment(rest_radius_max(&on), rest_radius_max(&of)) - TOUCH_REACH_MM;
            let edge = cell_of_garment(rest_edge_max(&on), rest_edge_max(&of)) - TOUCH_REACH_MM;
            let (triangles, _) = garment.indices.as_chunks::<3>();
            for t in &triangles[own..] {
                let p = t.map(|v| pos[v as usize]);
                let centre = (p[0] + p[1] + p[2]) / 3.0;
                for k in 0..3 {
                    radius = radius.max(p[k].distance(centre) / cell);
                    side = side.max(p[k].distance(p[(k + 1) % 3]) / edge);
                }
            }
        }
        println!("{name} {curve}: {radius:.3} of the cell, {side:.3} of that of the edges");
        assert!(radius > 0.5 && radius.max(side) < 1.0, "{name} {curve}");
    }
}

/// Three layers in one seam. At 44 a point of it went on for 14 s: its three vertices one against
/// the other, 0.007 mm and 12 mm/s, on a garment that did not move (`mou_sim::cpu::weld_speeds`).
#[test]
fn a_flounce_in_the_side_seams_of_the_dress_rests() {
    for size in SIZES {
        rests("abito", (14, 80.0, 2.0), size);
    }
}

/// As deep as it can be.
#[test]
fn a_deep_flounce_in_the_side_seams_of_the_dress_rests() {
    for size in SIZES {
        rests("abito", (14, 150.0, 1.5), size);
    }
}

/// Caught in a waist it hangs from the bodice, over the skirt.
#[test]
fn a_flounce_round_the_waist_rests() {
    for size in [38, 44, 54] {
        rests("abito-monospalla", (4, 50.0, 1.5), size);
    }
}

/// What the seams of the dress are without a flounce, to compare.
#[test]
#[ignore = "a measure, not a check"]
fn the_bare_dress() {
    for size in SIZES {
        if let Some((app, _)) = still("abito", size, None) {
            println!(
                "seams {:.3}, crossed {}",
                open(&app)[1],
                crossed(&app, &positions(&app))
            );
            widest_seams(&app, 5);
        }
    }
}
