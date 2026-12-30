//! What each number of a fabric does to the dress as worn (D205,
//! `docs/plans/M8-tessuti-riconoscibili.md`): Tela with one number at a time taken far past any
//! cloth, fallen from the pose at 44, measured at rest and photographed in one grey and one
//! look. For whoever tunes a preset: it prints, and asserts nothing about the shape.
//!
//! ```text
//! MOU_SHEET_DUMP=<folder> cargo test -p mou-core --release --test fabric_extremes -- --ignored --nocapture
//! ```
//!
//! `MOU_ONLY=wool` asks another question: what of a wool, one number at a time and within what
//! is published of worsteds, sets it apart from Tela.
//!
//! `MOU_ONLY=bend` the cases whose name holds it; `MOU_GARMENT=ruota` the wheel skirt.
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

use drape_app::{Clock, app_sized, gpu_or_skip, positions};
use mou_core::{Command, FabricPreset, ViewPreset};
use mou_render::PhysicalSize;
use mou_sim::cpu::Fabric;
use shot::{BODY_GREY, Eye, HEIGHT, WIDTH, shot, write_bmp};
use worn_rest::{Ring, crossed};

const GONNA_RUOTA: &str = include_str!("../../../tests/golden/gonna-ruota/project.json");
const ABITO: &str = include_str!("../../../tests/golden/abito/project.json");

/// The wool of the product with one number at a time at the ends of the range of worsted
/// suitings written in `mou_sim::fabric` (weight, shear, bending); the threads and the friction
/// have no source for their ends. `-noise` is the same cloth 2% stiffer: what a difference in
/// the shape has to beat.
fn wool() -> Vec<Case> {
    let tela = Fabric::TELA;
    let lana = FabricPreset::Lana.fabric();
    let threads = |by: f32| Fabric {
        warp: lana.warp * by,
        weft: lana.weft * by,
        ..lana
    };
    let noise = |f: Fabric| Fabric {
        bend: 1.02 * f.bend,
        ..f
    };
    let bias = |bias: f32| Fabric { bias, ..lana };
    let bend = |bend: f32| Fabric { bend, ..lana };
    let density = |density: f32| Fabric { density, ..lana };
    let friction = |friction: f32| Fabric { friction, ..lana };
    [
        ("wool-0-tela", tela),
        ("wool-0-tela-noise", noise(tela)),
        ("wool-0-seta", FabricPreset::Seta.fabric()),
        ("wool-1-today", lana),
        ("wool-1-today-noise", noise(lana)),
        ("wool-weight-220", density(220.0)),
        ("wool-weight-300", density(300.0)),
        ("wool-bias-0.6", bias(3.4e4)),
        ("wool-bias-1.2", bias(6.7e4)),
        ("wool-threads-0.5", threads(0.5)),
        ("wool-threads-2", threads(2.0)),
        ("wool-friction-0.2", friction(0.2)),
        ("wool-friction-0.8", friction(0.8)),
        ("wool-bend-0.08", bend(7.8e3)),
        ("wool-bend-0.14", bend(1.4e4)),
        ("wool-bend-0.2", bend(2.0e4)),
    ]
    .map(|(name, fabric)| (name, fabric, None, None))
    .to_vec()
}

/// A case: its name, the fabric, the substeps and the lattice, mm (`None` for the product's).
type Case = (&'static str, Fabric, Option<u32>, Option<f64>);

fn cases() -> Vec<Case> {
    let tela = Fabric::TELA;
    let bend = |by: f32| Fabric {
        bend: tela.bend * by,
        ..tela
    };
    let jeans = FabricPreset::Jeans.fabric();
    let lana = FabricPreset::Lana.fabric();
    vec![
        ("tela", tela, None, None),
        ("bend-0.1", bend(0.1), None, None),
        ("bend-0.3", bend(0.3), None, None),
        ("bend-3", bend(3.0), None, None),
        ("bend-10", bend(10.0), None, None),
        ("bend-100", bend(100.0), None, None),
        (
            "weight-3",
            Fabric {
                density: 3.0 * tela.density,
                ..tela
            },
            None,
            None,
        ),
        (
            "bias-0.1",
            Fabric {
                bias: 0.1 * tela.bias,
                ..tela
            },
            None,
            None,
        ),
        (
            "bias-10",
            Fabric {
                bias: 10.0 * tela.bias,
                ..tela
            },
            None,
            None,
        ),
        (
            "slippery",
            Fabric {
                friction: 0.0,
                ..tela
            },
            None,
            None,
        ),
        ("jeans", jeans, None, None),
        (
            "jeans-0.8",
            Fabric {
                bend: 8.0e4,
                ..jeans
            },
            None,
            None,
        ),
        (
            "jeans-1.4",
            Fabric {
                bend: 1.4e5,
                ..jeans
            },
            None,
            None,
        ),
        (
            "jeans-2",
            Fabric {
                bend: 2.0e5,
                ..jeans
            },
            None,
            None,
        ),
        (
            "jeans-3",
            Fabric {
                bend: 3.0e5,
                ..jeans
            },
            None,
            None,
        ),
        ("lana", lana, None, None),
        ("substeps-120-tela", tela, Some(120), None),
        ("substeps-120-jeans", jeans, Some(120), None),
        ("substeps-120-lana", lana, Some(120), None),
        ("substeps-120-bend-10", bend(10.0), Some(120), None),
        ("lattice-10-tela", tela, Some(120), Some(10.0)),
        ("lattice-10-lana", lana, Some(120), Some(10.0)),
    ]
}

#[test]
#[ignore = "a measure that prints, and photographs written to MOU_SHEET_DUMP"]
fn every_number_taken_to_its_extreme() {
    let dir = std::env::var("MOU_SHEET_DUMP").ok();
    let only = std::env::var("MOU_ONLY").ok();
    let ruota = std::env::var("MOU_GARMENT").is_ok_and(|g| g == "ruota");
    let (json, zoom, y) = if ruota {
        (GONNA_RUOTA, 2.2, 0.62)
    } else {
        (ABITO, 1.7, 0.42)
    };
    let eye = Eye {
        turn: [90.0, 40.0],
        ..Eye::near(ViewPreset::Front, zoom, [0.5, y])
    };
    println!(
        "| case | area, cm² | crests | mean depth, mm | ring | crossing triangles | steps to rest |"
    );
    println!("|---|---|---|---|---|---|---|");
    for (name, fabric, substeps, lattice) in cases().into_iter().chain(wool()) {
        if only.as_ref().is_some_and(|o| !name.contains(o.as_str())) {
            continue;
        }
        let Some(gpu) = gpu_or_skip() else {
            return;
        };
        let mut app = app_sized(gpu, json, PhysicalSize::new(WIDTH, HEIGHT), 44);
        app.set_drape_speed(4.0);
        app.set_trial_fabric(Some(fabric));
        if let Some(mm) = lattice {
            app.engine_mut().set_drape_step_mm(mm);
        }
        if let Some(n) = substeps {
            let links = app.drape_passes().link_passes;
            app.set_drape_passes(n, links);
        }
        app.engine_mut().submit(Command::SetWorn { on: true });
        let mut clock = Clock(0.0);
        clock.until_still(&mut app);
        let pos = positions(&app);
        let ring = Ring::of(&app);
        let crests = ring.crests(&pos);
        let depth: f32 = crests.iter().map(|(_, high, low)| high - low).sum();
        println!(
            "| {name} | {:.1} | {} | {:.1} | {} | {} | {:?}{} |",
            ring.area(&pos) / 100.0,
            crests.len(),
            depth / crests.len().max(1) as f32,
            ring.waves(&pos),
            crossed(&app, &pos),
            app.cloth_steps().1,
            if app.cloth_given_up() {
                " (given up)"
            } else {
                ""
            },
        );
        if let Some(dir) = &dir {
            let mut style = app.cloth_style();
            style.face = [0.16, 0.16, 0.16, 1.0];
            style.back = [0.13, 0.13, 0.13, 1.0];
            style.yarn = [0.0; 4];
            app.set_trial_style(style);
            let pixels = shot(&mut app, &mut clock, eye, BODY_GREY);
            write_bmp(&format!("{dir}/{name}.bmp"), &pixels);
        }
    }
}
