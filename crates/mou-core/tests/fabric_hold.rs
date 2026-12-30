//! Every golden garment in every fabric (T5 of `docs/plans/M8-tessuti-riconoscibili.md`):
//! Jeans, Lana, Seta and Jersey, sizes 38, 44 and 54, fallen from the pose in the product
//! (`App`: the solver on the GPU in the frame loop). Each case is held to:
//!
//! - at rest within [`REST_STEPS`], found so and not given up (D94c);
//! - no two triangles of the cloth that cross, the seams aside;
//! - every seam pair within [`PAIR_MAX_MM`];
//! - nothing that is not a number.
//!
//! `gonna` and `corpetto` are the left half of a garment, drawn without the mirror
//! (`tests/golden/README.md`): nothing holds them on the other side of the body, in Tela
//! either. They are in the table, marked, and held by nothing; `gonna-piega` and
//! `corpetto-piega` are the same garments whole.
//!
//! The nearest vertex to the true skin and, where the hem is one closed ring, the area it
//! closes seen from above are printed and held by nothing: the order of the fabrics is a
//! goal at 44 on two garments only (`wheel_probe.rs`, D202).
//!
//! ```text
//! cargo test -p mou-core --release --test fabric_hold -- --ignored --nocapture
//! ```
//!
//! The cases nearest to a limit run with the other tests (`the_tightest_cases_hold`).
//!
//! `MOU_ONLY=tuta` one garment (its whole name), `MOU_SIZE=54` one size, `MOU_FABRIC=tela`
//! one fabric: Tela, which is not in the table, is there to tell a fault of a fabric from one
//! of the garment. `MOU_TOUCH=0` falls without the contact of cloth on cloth.
#![cfg(all(feature = "gpu", not(target_arch = "wasm32")))]
#![allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]

#[allow(dead_code)]
#[path = "common/drape_app.rs"]
mod drape_app;
#[allow(dead_code)]
#[path = "common/worn_rest.rs"]
mod worn_rest;

use drape_app::{Clock, GIVE_UP, Skin, app_sized, gpu_or_skip, positions};
use mou_core::scene::drape::DRAPE_TOUCH;
use mou_core::{Command, DrapeState, Edit, FabricPreset, GestureId};
use mou_mesh::bvh::Bvh;
use mou_render::PhysicalSize;
use worn_rest::{Ring, crossed};

/// The name and the document of golden garments.
macro_rules! golden {
    ($($name:literal),* $(,)?) => {
        [$(($name, include_str!(concat!("../../../tests/golden/", $name, "/project.json")))),*]
    };
}

const GARMENTS: [(&str, &str); 15] = golden![
    "gonna",
    "gonna-guidata",
    "gonna-piega",
    "gonna-ruota",
    "corpetto",
    "corpetto-piega",
    "corpetto-manica",
    "corpetto-manica-lunga",
    "camicetta",
    "abito",
    "abito-chemisier",
    "abito-lungo",
    "abito-monospalla",
    "pantaloni",
    "tuta",
];

/// Half a garment, that falls off by itself: printed, not held.
const HALVES: [&str; 2] = ["gonna", "corpetto"];

/// From the stiffest to the limpest (D202).
const FABRICS: [FabricPreset; 4] = [
    FabricPreset::Jeans,
    FabricPreset::Lana,
    FabricPreset::Seta,
    FabricPreset::Jersey,
];
const SIZES: [u32; 3] = [38, 44, 54];

/// The steps a fall may take: past them the product gives it up (D94c).
const REST_STEPS: u32 = 1290;
/// Criterion 2 of M4: no seam pair wider open than this at rest, mm.
const PAIR_MAX_MM: f32 = 1.0;
/// Four steps a frame at 60 Hz: the same rest to the step, a test four times as short.
const SPEED: f32 = 4.0;

/// A garment at rest.
struct Hold {
    steps: u32,
    rested: bool,
    finite: bool,
    crossed: u32,
    pair_max_mm: f32,
    /// The nearest a vertex is to the true skin, mm (negative inside).
    skin_min_mm: f32,
    /// cm²; `None` when the hem is not one closed ring.
    hem_area: Option<f64>,
}

impl Hold {
    /// What is not as T5 wants it.
    fn faults(&self) -> Vec<String> {
        let mut out = Vec::new();
        if !self.finite {
            out.push("not a number".to_owned());
        }
        if !self.rested || self.steps > REST_STEPS {
            out.push(format!("no rest in {} steps", self.steps));
        }
        if self.crossed > 0 {
            out.push(format!("{} pairs cross", self.crossed));
        }
        if self.pair_max_mm > PAIR_MAX_MM {
            out.push(format!("a seam open by {:.3} mm", self.pair_max_mm));
        }
        out
    }
}

/// `json` at `size` fallen from the pose in `fabric`: `Ok(None)` without a GPU, `Err` when
/// the product does not simulate it.
fn hold(json: &str, size: u32, fabric: FabricPreset) -> Result<Option<Hold>, String> {
    let Some(gpu) = gpu_or_skip() else {
        return Ok(None);
    };
    let mut app = app_sized(gpu, json, PhysicalSize::new(128, 128), size);
    app.set_drape_speed(SPEED);
    app.set_drape_touch(DRAPE_TOUCH && std::env::var("MOU_TOUCH").as_deref() != Ok("0"));
    app.engine_mut().submit(Command::Edit {
        edit: Edit::SetFabric { fabric },
        gesture: Some(GestureId(1)),
    });
    app.engine_mut().submit(Command::SetWorn { on: true });
    let mut clock = Clock(0.0);
    let mut still = false;
    for _ in 0..GIVE_UP {
        clock.frame(&mut app);
        match app.engine().drape_view().state {
            DrapeState::Still {} => {
                still = true;
                break;
            }
            DrapeState::Unavailable { reason } => return Err(format!("unavailable: {reason:?}")),
            _ => {}
        }
    }
    let pos = positions(&app);
    let scene = app.engine().scene();
    let garment = scene.drape.garment().ok_or("no garment")?;
    let pairs = scene.drape.sewing().pairs;
    let pair_max_mm = garment
        .links
        .iter()
        .zip(&garment.link_source)
        .filter(|(_, source)| **source < pairs)
        .map(|(link, _)| pos[link.a as usize].distance(pos[link.b as usize]))
        .fold(0.0, f32::max);
    let body = &scene.body;
    let skin = Skin {
        topo: body.topology(),
        pos: body.skin_positions(),
        normals: body.skin_normals(),
        bvh: Bvh::build(body.topology(), body.skin_positions()),
    };
    let ring = Ring::of(&app);
    let closed = ring.order.len() > 2 && ring.breaks(&app) == 0;
    let (run, rest) = app.cloth_steps();
    Ok(Some(Hold {
        steps: rest.unwrap_or(run),
        rested: still && rest.is_some() && !app.cloth_given_up(),
        finite: pos.iter().all(|p| p.is_finite()),
        crossed: crossed(&app, &pos),
        pair_max_mm,
        skin_min_mm: pos
            .iter()
            .filter_map(|&p| skin.signed(p))
            .fold(f32::MAX, f32::min),
        hem_area: closed.then(|| ring.area(&pos) / 100.0),
    }))
}

/// The cases of the table nearest to a limit: the longest to the rest, the widest seam, and
/// the widest in Jeans and among the legs in Lana, which no other test wears.
#[test]
fn the_tightest_cases_hold() {
    for (name, size, fabric) in [
        ("abito-lungo", 54, FabricPreset::Seta),
        ("abito-chemisier", 38, FabricPreset::Seta),
        ("corpetto-manica", 54, FabricPreset::Jeans),
        ("tuta", 44, FabricPreset::Lana),
    ] {
        let (_, json) = GARMENTS
            .iter()
            .find(|(n, _)| *n == name)
            .expect("a golden garment");
        let Some(held) = hold(json, size, fabric).expect("simulated") else {
            return;
        };
        println!(
            "{name} {size} {fabric:?}: rest at {}, {} cross, worst seam {:.3} mm",
            held.steps, held.crossed, held.pair_max_mm
        );
        let faults = held.faults();
        assert!(faults.is_empty(), "{name} {size} {fabric:?}: {faults:?}");
    }
}

/// The whole of T5, a line a case; fails at the end with every case that does not hold.
#[test]
#[ignore = "15 garments in 4 fabrics at 3 sizes: the table of T5"]
fn every_garment_holds_in_every_fabric() {
    let asked = |name: &str| std::env::var(name).ok();
    let (only, size_only, fabric_only) =
        (asked("MOU_ONLY"), asked("MOU_SIZE"), asked("MOU_FABRIC"));
    let fabrics: Vec<FabricPreset> = match &fabric_only {
        None => FABRICS.to_vec(),
        Some(key) => FabricPreset::ALL
            .into_iter()
            .filter(|f| format!("{f:?}").eq_ignore_ascii_case(key))
            .collect(),
    };
    let (mut run, mut held, mut failures) = (0, 0, Vec::new());
    println!(
        "| garment | size | fabric | rest, steps | cross | worst seam, mm | skin, mm | hem, cm² | |"
    );
    println!("|---|---|---|---|---|---|---|---|---|");
    for (name, json) in GARMENTS {
        if only.as_ref().is_some_and(|o| o != name) {
            continue;
        }
        for size in SIZES {
            if size_only.as_ref().is_some_and(|s| *s != size.to_string()) {
                continue;
            }
            for &fabric in &fabrics {
                run += 1;
                let faults = match hold(json, size, fabric) {
                    Ok(None) => return,
                    Err(why) => {
                        println!("| {name} | {size} | {fabric:?} | - | - | - | - | - | {why} |");
                        vec![why]
                    }
                    Ok(Some(h)) => {
                        let faults = h.faults();
                        println!(
                            "| {name} | {size} | {fabric:?} | {} | {} | {:.3} | {:.2} | {} | {} |",
                            h.steps,
                            h.crossed,
                            h.pair_max_mm,
                            h.skin_min_mm,
                            h.hem_area
                                .map_or_else(|| "-".to_owned(), |a| format!("{a:.1}")),
                            faults.join("; ")
                        );
                        faults
                    }
                };
                if HALVES.contains(&name) {
                    continue;
                }
                held += 1;
                if !faults.is_empty() {
                    failures.push(format!("{name} {size} {fabric:?}: {}", faults.join("; ")));
                }
            }
        }
    }
    assert!(
        run > 0,
        "nothing chosen by MOU_ONLY, MOU_SIZE and MOU_FABRIC"
    );
    println!(
        "{} of {held} whole garments hold; {} halves printed",
        held - failures.len(),
        run - held
    );
    assert!(failures.is_empty(), "{failures:#?}");
}
