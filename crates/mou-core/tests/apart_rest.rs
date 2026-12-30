//! A top and a skirt that do not touch, in one document: how far the rim of each goes down at rest
//! and after a pull at the hem of the skirt (`docs/plans/M8-agio-vita.md`, "Due capi in un
//! documento"). Each garment has its own body with the ease (`scene::hang`, "Garments apart").
#![cfg(all(feature = "gpu", not(target_arch = "wasm32")))]
#![allow(clippy::cast_precision_loss, clippy::float_cmp)]

#[allow(dead_code)]
#[path = "common/apart.rs"]
mod apart;
#[allow(dead_code)]
#[path = "common/drape_app.rs"]
mod drape_app;
#[allow(dead_code)]
#[path = "../examples/make_golden.rs"]
mod make_golden;
#[path = "common/rest_trial.rs"]
mod rest_trial;

use apart::documents;
use mou_core::scene::body::test_util::set_waist_girth;
use mou_core::{Edit, FabricPreset};
use rest_trial::trial_with;

/// The rim of the top at rest with 10 mm of ease, before each garment had its body: the top
/// without straps and the neckline of the bodice at 44, mm. They are not to move.
const TOP_BEFORE_MM: [f32; 2] = [1.3, -13.8];
/// How near to that, mm: the fall of one run and of another differ by less.
const SAME_MM: f32 = 1.0;
/// Within this of where it started a rim has not moved (D84).
const HOME_MM: f32 = 15.0;

/// Each garment has its body with the ease: the skirt under a top holds at the waist as a skirt
/// alone does, at rest and after a pull at its hem, and the top is where it was. Before, the skirt
/// went down by 56 mm under the top without straps and by 45 under the bodice (10 mm, 44).
#[test]
fn the_skirt_under_a_top_holds_with_its_ease() {
    let [_, strapless, strapped, _] = &documents();
    for ((name, json), before) in [strapless, strapped].into_iter().zip(TOP_BEFORE_MM) {
        let Some(t) = trial_with(name, json, Some(0.0), 44, &[]) else {
            return;
        };
        assert_eq!(t.rims.len(), 2, "{name}: a rim each");
        assert!(t.failures.is_empty(), "{:#?}", t.failures);
        let t = trial_with(name, json, Some(10.0), 44, &[]).expect("a GPU");
        let [top, skirt] = t.rims[..] else {
            panic!("{name}: a rim each: {:?}", t.rims)
        };
        for k in 0..2 {
            assert!(
                (top[k] - before).abs() < SAME_MM,
                "{name}, the top: {top:?}"
            );
            assert!(skirt[k].abs() < HOME_MM, "{name}, the skirt: {skirt:?}");
        }
        assert!(t.failures.is_empty(), "{:#?}", t.failures);
    }
}

/// How far every rim goes. It asserts nothing. `ONLY=fascia` for one document, `SIZES=38,44`,
/// `EASES=10,20`, `HELD_MM=200` for the most the ease adds where it is held (so much is a body with
/// the whole ease).
#[test]
#[ignore = "a table, some minutes a document"]
fn the_table_of_two_garments() {
    let list = |name: &str, or: &str| -> Vec<f32> {
        let text = std::env::var(name).unwrap_or_else(|_| or.to_owned());
        text.split(',')
            .map(|n| n.parse().expect("a number"))
            .collect()
    };
    let only = std::env::var("ONLY").ok();
    let held: Option<f32> = std::env::var("HELD_MM")
        .ok()
        .map(|mm| mm.parse().expect("mm"));
    set_waist_girth(held);
    for (name, json) in &documents() {
        if only.as_deref().is_some_and(|only| only != *name) {
            continue;
        }
        for ease in list("EASES", "0,5,10,20") {
            for size in list("SIZES", "38,44,54") {
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                let size = size as u32;
                let edits = [Edit::SetFabric {
                    fabric: FabricPreset::Tela,
                }];
                let run = || trial_with(name, json, Some(ease), size, &edits);
                match std::panic::catch_unwind(run) {
                    Ok(Some(t)) => println!(
                        "TABLE {name} ease {ease} held {held:?} size {size}: {:.1?} mm, tight \
                         {:.1}%, {:?}",
                        t.rims, t.tight, t.failures
                    ),
                    Ok(None) => return,
                    Err(_) => println!("TABLE {name} ease {ease} size {size}: panicked"),
                }
            }
        }
    }
}
