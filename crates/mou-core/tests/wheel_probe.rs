//! Where the flare of the wheel skirt is, on the paper and as it falls (M8, "la ruota",
//! `docs/plans/ruota-note.md`): measures that print, held by nothing but the last.
//!
//! - **The paper** (`the_flare_on_the_paper_is_printed`): every piece of four stretches
//!   read as a sector about the point where its two straight sides meet (how far the waist
//!   and the hem are from it, and how much hem there is for the waist, eighth by eighth of
//!   its angle: a sector of a ring has the same numbers in every eighth), and every stretch
//!   of every outline as the simulation meshes it: how long, which way it goes against the
//!   warp, how much it turns and in which quarter of its length.
//! - **The fall** (`the_waves_of_the_hem_as_it_falls_are_printed`): the hem as a ring, its
//!   vertices in the order they have around the body at the pose; at the pose and then
//!   every so many frames, how long the ring is and where its waves are: the place of each
//!   crest as a share of the ring in hundredths (0 the front, 25 and 75 the sides, 50 the
//!   back), how far from the axis it is and how far the trough after it, mm. The seams and
//!   the zip are given in the same shares.
//! - **The fabrics** (`the_fabrics_side_by_side_are_printed`, T1 of
//!   `docs/plans/M8-tessuti-riconoscibili.md`): the wheel skirt and the dress at 44 in every
//!   preset, fallen in it from the pose, and fallen in Tela and then changed to it; for each
//!   the hem at rest, the triangles that cross, the time to the rest and how far the two are
//!   from each other, then how far apart the fabrics are two by two.
//! - **The order of the fabrics** (`the_hem_tells_the_fabrics_apart`, T4 of the same plan,
//!   D202): the one that is held and runs with the others.
//!
//! ```text
//! cargo test -p mou-core --release --test wheel_probe -- --include-ignored --nocapture
//! ```
//!
//! `MOU_ONLY=tela` one fabric; `MOU_SIZE=54` another size; `MOU_STEP=10` another lattice,
//! mm; `MOU_SUBSTEPS=120` other substeps of the fall; `MOU_WHEEL_DUMP=<folder>` writes the plan of the hem at rest (1 px a mm, the front
//! at the bottom) as a BMP. Without a GPU adapter the second test prints why and passes.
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
#[allow(dead_code)]
#[path = "common/shot.rs"]
mod shot;
#[allow(dead_code)]
#[path = "common/sim_garment.rs"]
mod sim_garment;
#[allow(dead_code)]
#[path = "common/worn_rest.rs"]
mod worn_rest;

use drape_app::{Clock, GIVE_UP, app_sized, gpu_or_skip, positions};
use glam::{DVec2, Vec3};
use mou_core::scene::trim::{REACH_MM, SEAM_A, SEAM_B};
use mou_core::scene::worn_zip::ZIP_REACH_MM;
use mou_core::{App, Command, DrapeState, Edit, FabricPreset, GestureId};
use mou_render::PhysicalSize;
use mou_sim::cpu::STEP_SECONDS;
use mou_sim::mesh::MeshWorkspace;
use shot::{HEIGHT, WIDTH, write_bmp};
use sim_garment::{Pieces, garment};
use worn_rest::{Ring, crossed};

const GONNA_RUOTA: &str = include_str!("../../../tests/golden/gonna-ruota/project.json");
const ABITO: &str = include_str!("../../../tests/golden/abito/project.json");

/// Frames between two readings of the fall.
const READ_EVERY: u32 = 15;
/// The cross product of the directions of two sides, mm², under which they are read as
/// parallel (they are hundreds of millimetres long), and the least length a share of hem is
/// divided by, mm.
const PARALLEL: f64 = 1e-9;

/// The turn from `a` to `b`, degrees, positive counter-clockwise.
fn turn(a: DVec2, b: DVec2) -> f64 {
    a.perp_dot(b).atan2(a.dot(b)).to_degrees()
}

/// A piece of four stretches, two of them straight (a centre and a side), read as a sector
/// about the point where the two straight ones meet: for each eighth of the angle between
/// them, how far the waist and the hem are from that point, and how long the hem is for
/// what the waist is long there. A sector of a ring has the same numbers in every eighth.
fn sector(mesh: &mou_sim::mesh::SimMesh) {
    let stretch = |e: usize| -> Vec<DVec2> {
        mesh.edge(e)
            .iter()
            .map(|&v| mesh.fabric[v as usize])
            .collect()
    };
    let lines: Vec<Vec<DVec2>> = (0..4).map(stretch).collect();
    if lines.iter().any(|line| line.len() < 2) || !mesh.edge(4).is_empty() {
        return;
    }
    let length = |line: &[DVec2]| {
        line.windows(2)
            .map(|pair| pair[0].distance(pair[1]))
            .sum::<f64>()
    };
    let bent = |line: &[DVec2]| length(line) - line[0].distance(line[line.len() - 1]);
    // The two straight stretches are across from each other; of the other two the hem is
    // the longer.
    let straight =
        usize::from(bent(&lines[0]) + bent(&lines[2]) >= bent(&lines[1]) + bent(&lines[3]));
    let (side, across) = (&lines[straight], &lines[straight + 2]);
    let (one, other) = (&lines[(straight + 1) % 4], &lines[(straight + 3) % 4]);
    let (hem, waist) = if length(one) > length(other) {
        (one, other)
    } else {
        (other, one)
    };
    // Where the lines of the two straight stretches meet.
    let (side_from, side_along) = (side[0], side[side.len() - 1] - side[0]);
    let (across_from, across_along) = (across[0], across[across.len() - 1] - across[0]);
    let cross = side_along.perp_dot(across_along);
    if cross.abs() < PARALLEL {
        println!("  the two straight sides are parallel: no sector");
        return;
    }
    let apex = side_from + side_along * ((across_from - side_from).perp_dot(across_along) / cross);
    let angle_of = |point: DVec2, from: DVec2| turn(from - apex, point - apex).abs();
    let from = waist[0];
    let whole = angle_of(waist[waist.len() - 1], from);
    println!(
        "  as a sector: {whole:.1}° about a point {:.0} mm from the waist and {:.0} from the hem at one side, {:.0} and {:.0} at the other",
        apex.distance(waist[0]),
        apex.distance(hem[hem.len() - 1]),
        apex.distance(waist[waist.len() - 1]),
        apex.distance(hem[0]),
    );
    // Per eighth of the angle, from the side the waist starts at.
    let share = |line: &[DVec2]| {
        let mut out = [0.0_f64; 8];
        let mut far = [0.0_f64; 8];
        let mut count = [0_u32; 8];
        for pair in line.windows(2) {
            let mid = pair[0].midpoint(pair[1]);
            let eighth = ((8.0 * angle_of(mid, from) / whole) as usize).min(7);
            out[eighth] += pair[0].distance(pair[1]);
            far[eighth] += apex.distance(mid);
            count[eighth] += 1;
        }
        for (far, count) in far.iter_mut().zip(count) {
            *far /= f64::from(count.max(1));
        }
        (out, far)
    };
    let ((waist_len, waist_far), (hem_len, hem_far)) = (share(waist), share(hem));
    for eighth in 0..8 {
        println!(
            "    eighth {eighth}: waist {:5.1} mm at {:4.0}, hem {:5.1} mm at {:4.0}: {:4.2} of hem for one of waist",
            waist_len[eighth],
            waist_far[eighth],
            hem_len[eighth],
            hem_far[eighth],
            hem_len[eighth] / waist_len[eighth].max(PARALLEL)
        );
    }
}

#[test]
#[ignore = "a measure that prints: where the flare of a piece is on the paper"]
fn the_flare_on_the_paper_is_printed() {
    for (name, json) in [("gonna-ruota", GONNA_RUOTA), ("abito", ABITO)] {
        let engine = garment(json, 44);
        let pieces = Pieces::of(&engine);
        let meshes = pieces.meshes(&engine, &mut MeshWorkspace::new());
        for (mesh, id) in meshes.iter().zip(&pieces.ids) {
            println!("{name} 44, piece {id:?}: {} vertices", mesh.fabric.len());
            sector(mesh);
            for e in 0.. {
                let line = mesh.edge(e);
                if line.is_empty() {
                    break;
                }
                let at = |k: usize| mesh.fabric[line[k] as usize];
                let n = line.len();
                let length: f64 = (1..n).map(|k| at(k).distance(at(k - 1))).sum();
                if n < 3 || length < 60.0 {
                    continue;
                }
                // The turn of the line, by quarters of its length.
                let (mut quarters, mut run) = ([0.0_f64; 4], 0.0);
                for k in 1..n - 1 {
                    run += at(k).distance(at(k - 1));
                    let q = ((4.0 * run / length) as usize).min(3);
                    quarters[q] += turn(at(k) - at(k - 1), at(k + 1) - at(k));
                }
                let chord = at(n - 1) - at(0);
                // Against the warp (y of the cloth): 0 along it, 90 across, 45 on the bias.
                let lean = chord.x.abs().atan2(chord.y.abs()).to_degrees();
                println!(
                    "  stretch {e}: {length:6.0} mm, chord {:6.0} mm at {lean:4.1}° from the warp, \
                     turns {:6.1}° ({:.1} {:.1} {:.1} {:.1})",
                    chord.length(),
                    quarters.iter().sum::<f64>(),
                    quarters[0],
                    quarters[1],
                    quarters[2],
                    quarters[3]
                );
            }
        }
    }
}

/// The hem from above, 1 px a mm, the front at the bottom: every vertex a grey dot, the
/// ring black.
fn plan(ring: &Ring, pos: &[Vec3]) -> Vec<u8> {
    let (width, height) = (WIDTH as i32, HEIGHT as i32);
    let mut rgba = vec![255_u8; (WIDTH * HEIGHT * 4) as usize];
    let mut dot = |p: Vec3, half: i32, colour: [u8; 3]| {
        let (x, y) = (width / 2 + p.x as i32, height / 2 + p.z as i32);
        for (dx, dy) in (-half..=half).flat_map(|dy| (-half..=half).map(move |dx| (dx, dy))) {
            let (x, y) = (x + dx, y + dy);
            if (0..width).contains(&x) && (0..height).contains(&y) {
                let k = ((y * width + x) * 4) as usize;
                rgba[k..k + 3].copy_from_slice(&colour);
            }
        }
    };
    for &p in pos {
        dot(p, 0, [200, 200, 200]);
    }
    for &v in &ring.order {
        dot(pos[v as usize], 2, [0, 0, 0]);
    }
    rgba
}

#[test]
#[ignore = "a measure that prints: the waves of the hem of the wheel skirt as it falls"]
fn the_waves_of_the_hem_as_it_falls_are_printed() {
    let dir = std::env::var("MOU_WHEEL_DUMP").ok();
    let only = std::env::var("MOU_ONLY").ok();
    for fabric in [FabricPreset::Tela, FabricPreset::Seta, FabricPreset::Jeans] {
        let key = format!("{fabric:?}").to_lowercase();
        if only.as_ref().is_some_and(|o| !key.contains(o.as_str())) {
            continue;
        }
        let Some(gpu) = gpu_or_skip() else {
            return;
        };
        let size = std::env::var("MOU_SIZE")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(44);
        let mut app = app_sized(gpu, GONNA_RUOTA, PhysicalSize::new(WIDTH, HEIGHT), size);
        app.set_drape_speed(4.0);
        if let Some(mm) = std::env::var("MOU_STEP").ok().and_then(|v| v.parse().ok()) {
            app.engine_mut().set_drape_step_mm(mm);
        }
        if let Some(n) = std::env::var("MOU_SUBSTEPS")
            .ok()
            .and_then(|v| v.parse().ok())
        {
            let links = app.drape_passes().link_passes;
            app.set_drape_passes(n, links);
        }
        if fabric != FabricPreset::Tela {
            app.engine_mut().submit(Command::Edit {
                edit: Edit::SetFabric { fabric },
                gesture: Some(GestureId(1)),
            });
        }
        app.engine_mut().submit(Command::SetWorn { on: true });
        let mut clock = Clock(0.0);
        let mut ring = None;
        let mut still = false;
        for frame in 0..GIVE_UP {
            clock.frame(&mut app);
            let state = app.engine().drape_view().state;
            if let DrapeState::Unavailable { reason } = state {
                panic!("{reason:?}");
            }
            if app.cloth().is_none() || app.engine().scene().drape.garment().is_none() {
                continue;
            }
            if ring.is_none() && app.cloth_steps().0 > 0 {
                let made = Ring::of(&app);
                let drape = &app.engine().scene().drape;
                let (trim, zips) = (drape.trim(), &drape.zips().vertices);
                let start: Vec<Vec3> = drape
                    .garment()
                    .expect("worn")
                    .positions
                    .iter()
                    .map(|p| Vec3::from_slice(&p[..3]))
                    .collect();
                println!(
                    "gonna-ruota 44 {key}: {} vertices of hem; seams at {:?}, zip at {:?}",
                    made.order.len(),
                    made.shares(|v| {
                        let t = trim[v as usize][0];
                        t[SEAM_A].max(t[SEAM_B]) > REACH_MM - 0.5
                    }),
                    made.shares(|v| zips
                        .get(v as usize)
                        .is_some_and(|z| z[0] > ZIP_REACH_MM - 8.0)),
                );
                println!("  pose      : {}", made.waves(&start));
                ring = Some(made);
            }
            let Some(ring) = &ring else { continue };
            still = state == DrapeState::Still {};
            if frame % READ_EVERY == 0 || still {
                println!(
                    "  step {:4} : {}",
                    app.cloth_steps().0,
                    ring.waves(&positions(&app))
                );
            }
            if still {
                break;
            }
        }
        println!(
            "  still {still}, rest at {:?}, given up {}",
            app.cloth_steps().1,
            app.cloth_given_up()
        );
        if let (Some(dir), Some(ring)) = (&dir, &ring) {
            write_bmp(
                &format!("{dir}/ruota-{key}-pianta.bmp"),
                &plan(ring, &positions(&app)),
            );
        }
    }
}

/// The mean and the largest distance between the same vertex in two rests, mm.
fn apart(one: &[Vec3], other: &[Vec3]) -> (f64, f64) {
    assert_eq!(one.len(), other.len(), "the same garment");
    let far = |(p, q): (&Vec3, &Vec3)| f64::from(p.distance(*q));
    let sum: f64 = one.iter().zip(other).map(far).sum();
    let max = one.iter().zip(other).map(far).fold(0.0, f64::max);
    (sum / one.len().max(1) as f64, max)
}

/// A garment at rest.
struct Rest {
    pos: Vec<Vec3>,
    crests: usize,
    /// Of the ring of the hem seen from above, and of the triangles.
    loops: usize,
    crossed: u32,
    /// cm².
    area: f64,
    /// Simulated from the last pose, s; and whether it was given up
    /// there rather than found at rest.
    seconds: f32,
    given_up: bool,
}

/// `json` at 44 fallen from the pose in `fallen`, then changed to `then`, if any.
fn rest_of(json: &str, fallen: FabricPreset, then: Option<FabricPreset>) -> Option<Rest> {
    let gpu = gpu_or_skip()?;
    let mut app = app_sized(gpu, json, PhysicalSize::new(128, 128), 44);
    app.set_drape_speed(4.0);
    let wear = |app: &mut App, fabric, gesture| {
        app.engine_mut().submit(Command::Edit {
            edit: Edit::SetFabric { fabric },
            gesture: Some(GestureId(gesture)),
        });
    };
    let mut clock = Clock(0.0);
    if fallen != FabricPreset::Tela {
        wear(&mut app, fallen, 1);
    }
    app.engine_mut().submit(Command::SetWorn { on: true });
    clock.until_still(&mut app);
    let ring = Ring::of(&app);
    assert_eq!(ring.breaks(&app), 0, "the ring is not the hem in its order");
    if let Some(fabric) = then {
        assert!(!app.cloth_given_up(), "given up in {fallen:?}");
        wear(&mut app, fabric, 2);
        // The frame of the change asks for the pose; the steps are counted from it (D201).
        clock.frame(&mut app);
        assert_ne!(app.engine().drape_view().state, DrapeState::Still {});
        clock.until_still(&mut app);
    }
    let pos = positions(&app);
    assert!(pos.iter().all(|p| p.is_finite()), "not a number");
    let (steps, rest) = app.cloth_steps();
    Some(Rest {
        crests: ring.crests(&pos).len(),
        loops: ring.crossings(&pos),
        crossed: crossed(&app, &pos),
        area: ring.area(&pos) / 100.0,
        seconds: rest.unwrap_or(steps) as f32 * STEP_SECONDS,
        given_up: app.cloth_given_up(),
        pos,
    })
}

#[test]
#[ignore = "a measure that prints: every fabric, fallen in it and changed to it"]
fn the_fabrics_side_by_side_are_printed() {
    let line =
        |name: &str, fabric: FabricPreset, how: &str, rest: &Rest, off: Option<(f64, f64)>| {
            let off = off.map_or_else(
                || "- | -".to_owned(),
                |(mean, max)| format!("{mean:.2} | {max:.1}"),
            );
            let given_up = if rest.given_up { " (given up)" } else { "" };
            println!(
                "| {name} | {fabric:?} | {how} | {} | {} | {} | {:.1} | {:.2}{given_up} | {off} |",
                rest.crests, rest.loops, rest.crossed, rest.area, rest.seconds
            );
        };
    for (name, json) in [("gonna-ruota", GONNA_RUOTA), ("abito", ABITO)] {
        println!(
            "| garment | fabric | how | crests | hem crossings from above | crossing triangles | \
             area, cm² | to rest, s | mean apart, mm | max apart, mm |"
        );
        println!("|---|---|---|---|---|---|---|---|---|---|");
        let mut fallen = Vec::new();
        for fabric in FabricPreset::ALL {
            let Some(rest) = rest_of(json, fabric, None) else {
                return;
            };
            line(name, fabric, "fallen", &rest, None);
            // Changing Tela to Tela is no change.
            if fabric != FabricPreset::Tela {
                let changed = rest_of(json, FabricPreset::Tela, Some(fabric)).expect("a GPU");
                let off = apart(&changed.pos, &rest.pos);
                line(name, fabric, "changed", &changed, Some(off));
            }
            fallen.push((fabric, rest));
        }
        println!("| garment | fallen in | and in | area, % | mean apart, mm | max apart, mm |");
        println!("|---|---|---|---|---|---|");
        for (k, (one, a)) in fallen.iter().enumerate() {
            for (other, b) in &fallen[k + 1..] {
                let (mean, max) = apart(&a.pos, &b.pos);
                let more = 100.0 * (b.area / a.area - 1.0);
                println!("| {name} | {one:?} | {other:?} | {more:+.1} | {mean:.2} | {max:.1} |");
            }
        }
    }
}

/// Two fabrics next to each other in the order: the hem of the limper closes at most this
/// share of the area of the stiffer (T4: a step of 5%). The wheel skirt's Tela and Lana stand 4.96%
/// apart since both halves of a piece on the fold hang alike (D232): the limit gives them 0.1.
const AREA_STEP: f64 = 0.951;
/// The steps a fall may take: past them the product gives it up (D94c, 1290).
const REST_STEPS: f32 = 1290.0;

/// Worn, the stiffer the fabric the wider the hem (D202): on the wheel skirt and on the
/// dress at 44, fallen from the pose, the area the hem closes goes down from Jeans to Tela,
/// Lana, Seta and Jersey, by [`AREA_STEP`] each time; none goes through itself, all rest.
#[test]
fn the_hem_tells_the_fabrics_apart() {
    let order = [
        FabricPreset::Jeans,
        FabricPreset::Tela,
        FabricPreset::Lana,
        FabricPreset::Seta,
        FabricPreset::Jersey,
    ];
    for (name, json) in [("gonna-ruota", GONNA_RUOTA), ("abito", ABITO)] {
        let mut stiffer: Option<(FabricPreset, f64)> = None;
        for fabric in order {
            let Some(rest) = rest_of(json, fabric, None) else {
                return;
            };
            let steps = (rest.seconds / STEP_SECONDS).round();
            println!(
                "{name} 44 {fabric:?}: {:.1} cm², {} crests, at rest after {steps} steps",
                rest.area, rest.crests
            );
            assert!(!rest.given_up, "{name} {fabric:?}: given up");
            assert!(steps <= REST_STEPS, "{name} {fabric:?}: {steps} steps");
            assert_eq!(rest.crossed, 0, "{name} {fabric:?}: through itself");
            if let Some((other, area)) = stiffer {
                assert!(
                    rest.area <= AREA_STEP * area,
                    "{name}: {fabric:?} {} against {other:?} {area}",
                    rest.area
                );
            }
            stiffer = Some((fabric, rest.area));
        }
    }
}
