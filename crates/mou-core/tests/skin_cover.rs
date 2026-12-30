//! The skin does not come through the cloth at the breasts (D203).
//!
//! The solver keeps the vertices of the cloth off the skin, not the triangles between them: on
//! the point of a breast, 5 mm of radius against 15 mm of side, a triangle with its three
//! corners 2 mm outside went 2 to 4 mm under the skin, in every fabric and at every size
//! (`mou_sim::tip`). Here the garment falls in the product (`App`) and every triangle is asked
//! where it is every couple of millimetres, against the true skin and not the field: as it is
//! simulated, and as it is drawn, which is another surface (D204, D210, `common/drawn.rs`).
//!
//! The rest of the garment is printed and held by nothing: over the shoulders, the armpits
//! and the heels triangles still cut up to 2 mm under the skin in the simulation. What is seen
//! of that is held by `skin_pixels.rs`.
//!
//! ```text
//! cargo test -p mou-core --release --test skin_cover -- --ignored --nocapture
//! ```
//!
//! `MOU_ONLY=tuta` one garment, `MOU_SIZE=54` one size, `MOU_FABRIC=seta` one fabric.
#![cfg(all(feature = "gpu", not(target_arch = "wasm32")))]
#![allow(clippy::cast_precision_loss)]

#[allow(dead_code)]
#[path = "common/drape_app.rs"]
mod drape_app;
#[allow(dead_code)]
#[path = "common/drawn.rs"]
mod drawn;
#[path = "common/shape_pass.rs"]
mod shape_pass;

use drape_app::{Clock, Skin, app_sized, gpu_or_skip, positions};
use glam::Vec3;
use mou_core::refs::LandmarkKey;
use mou_core::{Command, Edit, FabricPreset, GestureId};
use mou_mesh::bvh::Bvh;
use mou_render::PhysicalSize;

/// The name and the document of golden garments that cover the breasts.
macro_rules! golden {
    ($($name:literal),* $(,)?) => {
        [$(($name, include_str!(concat!("../../../tests/golden/", $name, "/project.json")))),*]
    };
}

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

/// A triangle of the simulation is looked at on a lattice of this many steps a side, every
/// 2 mm, and one of the nine it is drawn as of [`DRAWN_SHARES`].
const SHARES: u8 = 8;
const DRAWN_SHARES: u8 = 3;
/// What is within this of the point of a breast is held, mm: the triangles that touch the tip.
const BREAST_MM: f32 = 35.0;
/// A garment has at least this many triangles there, or it does not cover the breasts.
const COVER_MIN: usize = 20;
/// What the table of every garment lets by, mm: within [`BREAST_MM`] of the tip 7 cases of 405
/// still go up to 0.22 mm under (`corpetto-piega` at 52 in every
/// fabric, `abito-monospalla` at 38 and 40).
const SIDE_MM: f32 = 0.3;
/// Four steps a frame: the same rest, a test four times as short.
const SPEED: f32 = 4.0;

/// How deep the cloth goes under the skin, mm: 0 when it does not.
#[derive(Default)]
struct Deepest {
    mm: f32,
    at: Vec3,
    /// Triangles with some point under the skin.
    under: usize,
    seen: usize,
}

impl Deepest {
    fn take(&mut self, (signed, at): (f32, Vec3)) {
        self.seen += 1;
        self.under += usize::from(signed < 0.0);
        if -signed > self.mm {
            (self.mm, self.at) = (-signed, at);
        }
    }
}

/// The points of the triangle `corners` on a lattice of `shares` steps a side.
fn lattice(corners: [Vec3; 3], shares: u8) -> impl Iterator<Item = Vec3> {
    (0..=shares)
        .flat_map(move |i| (0..=shares - i).map(move |j| [i, j, shares - i - j]))
        .map(move |w| {
            let share = w.map(|w| f32::from(w) / f32::from(shares));
            corners[0] * share[0] + corners[1] * share[1] + corners[2] * share[2]
        })
}

/// How deep a surface is at the breasts, and anywhere else.
type Depths = [Deepest; 2];

/// `json` at rest from the pose at `size` in `fabric`: how deep the garment is as it is
/// simulated and as it is drawn. `None` without a GPU.
fn covered(json: &str, size: u32, fabric: FabricPreset) -> Option<[Depths; 2]> {
    let mut app = app_sized(gpu_or_skip()?, json, PhysicalSize::new(128, 128), size);
    app.set_drape_speed(SPEED);
    app.engine_mut().submit(Command::Edit {
        edit: Edit::SetFabric { fabric },
        gesture: Some(GestureId(1)),
    });
    app.engine_mut().submit(Command::SetWorn { on: true });
    Clock(0.0).until_still(&mut app);
    assert!(!app.cloth_given_up(), "{size} {fabric:?}: given up");
    let pos = positions(&app);
    let scene = app.engine().scene();
    let body = &scene.body;
    let skin = Skin {
        topo: body.topology(),
        pos: body.skin_positions(),
        normals: body.skin_normals(),
        bvh: Bvh::build(body.topology(), body.skin_positions()),
    };
    let tips = [LandmarkKey::BustApexL, LandmarkKey::BustApexR]
        .map(|key| Vec3::from(body.skin_landmark(key).expect("a bust point")));
    let drawn = drawn::drawn(&app, &drawn::source());
    let mut depths = [Depths::default(), Depths::default()];
    let mut take = |surface: usize, points: &mut dyn Iterator<Item = Vec3>| {
        let lowest = points
            .filter_map(|p| Some((skin.signed(p)?, p)))
            .min_by(|one, other| one.0.total_cmp(&other.0));
        if let Some(lowest) = lowest {
            let breast = tips.iter().any(|tip| tip.distance(lowest.1) < BREAST_MM);
            depths[surface][usize::from(!breast)].take(lowest);
        }
    };
    let garment = scene.drape.garment().expect("the garment worn");
    let triangles = garment.indices.as_chunks::<3>().0.iter();
    for (corners, points) in triangles.zip(drawn.as_chunks::<{ drawn::POINTS }>().0) {
        take(0, &mut lattice(corners.map(|v| pos[v as usize]), SHARES));
        let flat = drawn::FLAT.iter().map(|flat| flat.map(|k| points[k].at));
        take(1, &mut flat.flat_map(|flat| lattice(flat, DRAWN_SHARES)));
    }
    Some(depths)
}

/// Prints the case; what is wrong with it, that is more than `most_mm` under the skin.
fn fault(
    name: &str,
    size: u32,
    fabric: FabricPreset,
    depths: &[Depths; 2],
    most_mm: f32,
) -> Option<String> {
    let mut said = Vec::new();
    for (surface, [breast, rest]) in ["simulated", "drawn"].iter().zip(depths) {
        println!(
            "{name} {size} {fabric:?} {surface}: breasts {:.2} mm under, {} of {} triangles; elsewhere {:.2} mm, {} triangles, at {:.0}",
            breast.mm, breast.under, breast.seen, rest.mm, rest.under, rest.at
        );
        assert!(breast.seen >= COVER_MIN, "{name} {size}: bare breasts");
        if breast.mm > most_mm {
            said.push(format!(
                "{name} {size} {fabric:?} {surface}: {} triangles up to {:.2} mm under the skin at {:.0}",
                breast.under, breast.mm, breast.at
            ));
        }
    }
    (!said.is_empty()).then(|| said.join("; "))
}

#[test]
fn the_skin_does_not_come_through_the_dress_at_the_breasts() {
    let (name, json) = GARMENTS[0];
    let mut faults = Vec::new();
    for size in [38, 44, 54] {
        for fabric in [FabricPreset::Seta, FabricPreset::Jersey] {
            let Some(deepest) = covered(json, size, fabric) else {
                return;
            };
            faults.extend(fault(name, size, fabric, &deepest, 0.0));
        }
    }
    assert!(faults.is_empty(), "{faults:#?}");
}

#[test]
#[ignore = "9 garments in 5 fabrics at 9 sizes"]
fn the_skin_does_not_come_through_any_garment_at_the_breasts() {
    let asked = |name: &str| std::env::var(name).ok();
    let (only, size_only, fabric_only) =
        (asked("MOU_ONLY"), asked("MOU_SIZE"), asked("MOU_FABRIC"));
    let (mut run, mut faults) = (0, Vec::new());
    for (name, json) in GARMENTS {
        if only.as_ref().is_some_and(|o| o != name) {
            continue;
        }
        for size in (38..=54).step_by(2) {
            if size_only.as_ref().is_some_and(|s| *s != size.to_string()) {
                continue;
            }
            for fabric in FabricPreset::ALL {
                let key = format!("{fabric:?}");
                if fabric_only
                    .as_ref()
                    .is_some_and(|f| !f.eq_ignore_ascii_case(&key))
                {
                    continue;
                }
                let Some(deepest) = covered(json, size, fabric) else {
                    return;
                };
                run += 1;
                faults.extend(fault(name, size, fabric, &deepest, SIDE_MM));
            }
        }
    }
    assert!(
        run > 0,
        "nothing chosen by MOU_ONLY, MOU_SIZE and MOU_FABRIC"
    );
    assert!(faults.is_empty(), "{} of {run}: {faults:#?}", faults.len());
}
