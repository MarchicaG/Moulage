//! Shirts with their collar and their cuffs on the body (M10, T7): at rest, still, with no triangle
//! through another, and so again after a pull at the front by hand.
//!
//! Without a GPU adapter the tests print a warning and pass, unless `MOU_REQUIRE_GPU=1`.
#![cfg(all(feature = "gpu", not(target_arch = "wasm32")))]
#![allow(clippy::cast_precision_loss)]

#[allow(dead_code)]
#[path = "common/collared.rs"]
mod collared;
#[allow(dead_code)]
#[path = "common/drape_app.rs"]
mod drape_app;
#[allow(dead_code)]
#[path = "common/rest_trial.rs"]
mod rest_trial;

use mou_core::{Command, CurveId, Edit, Engine, FabricPreset, Mode};
use rest_trial::{Asked, trial_of};

/// The end of the short sleeve of `camicetta`; `abito-chemisier` has none.
const SHIRT_END: CurveId = CurveId(11);
/// Where the hand takes the front, as a share of the height of the garment: on the chest of a blouse.
const CHEST: f32 = 0.55;
/// How far from where it is on the garment without them the neckline may be, at rest and after the pull,
/// mm. How far it goes from where it starts is of the pattern: at 38 that of the blouse goes down by 16.
const SAME_MM: f32 = 1.0;

/// The collar, the cuffs on the sleeves that end along `end`, and the fabric.
fn dress(engine: &mut Engine, end: Option<CurveId>, fabric: FabricPreset) {
    let mode = Mode::Pattern;
    engine.submit(Command::SetMode { mode });
    collared::settle(engine);
    collared::edit(engine, Edit::SetFabric { fabric });
    if let Some(curve) = end {
        collared::cuff(engine, curve, Some(40.0));
    }
    collared::put(engine);
    assert_eq!(engine.scene().pattern.collars().held().count(), 1);
    // Where the pointer takes the cloth.
    let mode = Mode::Body;
    engine.submit(Command::SetMode { mode });
}

fn holds(name: &str, end: Option<CurveId>, fabric: FabricPreset) -> Vec<String> {
    let json = collared::golden(name);
    let mut failures = Vec::new();
    for size in [38, 44, 54] {
        let trial = |collar: bool| {
            let what = format!("{name} {fabric:?}{}", if collar { "" } else { ", plain" });
            let asked = Asked {
                heads: if collar && end.is_some() { 2 } else { 0 },
                share: CHEST,
                home_mm: f32::INFINITY,
            };
            trial_of(&what, &json, size, asked, |engine| {
                if collar {
                    dress(engine, end, fabric);
                } else {
                    collared::edit(engine, Edit::SetFabric { fabric });
                }
            })
        };
        let (Some(plain), Some(own)) = (trial(false), trial(true)) else {
            return failures;
        };
        for (a, b) in plain.rims.iter().flatten().zip(own.rims.iter().flatten()) {
            if (a - b).abs() > SAME_MM {
                failures.push(format!("{name} {size}: {b:+.1} mm, without {a:+.1}"));
            }
        }
        failures.extend(own.failures);
    }
    failures
}

#[test]
fn a_blouse_with_a_collar_and_cuffs_is_at_rest() {
    let failures = holds("camicetta", Some(SHIRT_END), FabricPreset::Tela);
    assert!(failures.is_empty(), "{failures:#?}");
}

#[test]
fn a_shirt_dress_with_a_collar_is_at_rest() {
    let failures = holds("abito-chemisier", None, FabricPreset::Tela);
    assert!(failures.is_empty(), "{failures:#?}");
}

/// The shirt has its collar and its cuffs in the file: at rest and after the pull, nothing crosses.
#[test]
fn a_shirt_is_at_rest() {
    let json = collared::golden("camicia");
    let mut failures = Vec::new();
    for size in [38, 44, 54] {
        let asked = Asked {
            heads: 2,
            share: CHEST,
            home_mm: f32::INFINITY,
        };
        let Some(own) = trial_of("camicia", &json, size, asked, |_| {}) else {
            return;
        };
        failures.extend(own.failures);
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

/// A slippery fabric, a stiff one and a thick one hold as calico does.
#[test]
fn a_collar_in_silk_in_denim_and_in_wool() {
    let fabrics = [FabricPreset::Seta, FabricPreset::Jeans, FabricPreset::Lana];
    let failures = fabrics.map(|fabric| holds("camicetta", Some(SHIRT_END), fabric));
    let failures: Vec<String> = failures.into_iter().flatten().collect();
    assert!(failures.is_empty(), "{failures:#?}");
}
