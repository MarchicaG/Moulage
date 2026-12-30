//! The slit at the hem on the garment worn (M8, "Tappa spacco"), in the product: it comes to
//! rest, does not cross itself, and the two edges are apart. (In a real skirt standing still
//! they nearly meet too: a slit opens at the step.)
//!
//! ```text
//! MOU_SLIT_DUMP=<folder> cargo test -p mou-core --test slit_worn -- --ignored --nocapture
//! ```
//!
//! drops the three garments at the nine sizes and writes the images of size 44 in Tela, Seta
//! and Jeans as BMPs. Without a GPU adapter the tests print a warning and pass, unless
//! `MOU_REQUIRE_GPU=1`.
#![cfg(all(feature = "gpu", not(target_arch = "wasm32")))]
#![allow(clippy::cast_precision_loss)]

#[allow(dead_code)]
#[path = "common/drape_app.rs"]
mod drape_app;
#[allow(dead_code)]
#[path = "common/shot.rs"]
mod shot;

use std::collections::HashSet;

use drape_app::{Clock, GIVE_UP, app_sized, gpu_or_skip, positions};
use glam::Vec3;
use mou_core::scene::{DrapeInput, DrapeScene, DrapeStatus};
use mou_core::{
    App, ClosureFrom, Command, CurveId, DrapeState, Edit, FabricPreset, GestureId, Slit, ViewPreset,
};
use mou_render::PhysicalSize;
use mou_sim::cross::{CrossWork, crossings, weld_classes};
use shot::{BODY_GREY, Eye, HEIGHT, WIDTH, shot, write_bmp};

const GUIDATA: &str = include_str!("../../../tests/golden/gonna-guidata/project.json");
const PIEGA: &str = include_str!("../../../tests/golden/gonna-piega/project.json");
const ABITO: &str = include_str!("../../../tests/golden/abito/project.json");

const CASES: [(&str, &str, CurveId, ViewPreset); 3] = [
    (
        "gonna-guidata",
        GUIDATA,
        CurveId::CENTRE_BACK,
        ViewPreset::Back,
    ),
    ("gonna-piega", PIEGA, CurveId::CENTRE_BACK, ViewPreset::Back),
    ("abito", ABITO, CurveId(14), ViewPreset::Left),
];

/// The pairs of the seams of the garment of `app` on the table.
fn pairs(app: &App) -> Vec<[u32; 2]> {
    let scene = app.engine().scene();
    let mut drape = DrapeScene::new();
    drape.update(&DrapeInput {
        body: &scene.body,
        pattern: &scene.pattern,
        on: true,
        curves_done: true,
        clock: None,
        hold: false,
    });
    assert_eq!(drape.status(), DrapeStatus::Ready);
    drape
        .sewing()
        .pair_links()
        .iter()
        .map(|l| [l.a, l.b])
        .collect()
}

/// `json` in `fabric` with 200 mm of slit from the hem along `curve`, worn until still or given
/// up, and the pairs of vertices that the slit took apart.
fn worn(
    (json, curve): (&str, CurveId),
    size: u32,
    fabric: FabricPreset,
) -> Option<(App, Clock, bool, Vec<[u32; 2]>)> {
    let mut app = app_sized(gpu_or_skip()?, json, PhysicalSize::new(WIDTH, HEIGHT), size);
    app.set_drape_speed(4.0);
    let engine = app.engine_mut();
    engine.submit(Command::Edit {
        edit: Edit::SetFabric { fabric },
        gesture: Some(GestureId(1)),
    });
    engine.submit(Command::SetWorn { on: true });
    engine.settle();
    let whole = pairs(&app);
    let from = ClosureFrom::End;
    let slit = Some(Slit { from, mm: 200.0 });
    let engine = app.engine_mut();
    engine.submit(Command::Edit {
        edit: Edit::SetSlit { curve, slit },
        gesture: None,
    });
    engine.settle();
    let kept: HashSet<[u32; 2]> = pairs(&app).into_iter().collect();
    let cut = whole.into_iter().filter(|p| !kept.contains(p)).collect();
    let mut clock = Clock(0.0);
    for _ in 0..GIVE_UP {
        clock.frame(&mut app);
        match app.engine().drape_view().state {
            DrapeState::Still {} => return Some((app, clock, true, cut)),
            DrapeState::Unavailable { reason } => panic!("{reason:?}"),
            _ => {}
        }
    }
    Some((app, clock, false, cut))
}

fn crossed(app: &App, pos: &[Vec3]) -> u32 {
    let garment = app.engine().scene().drape.garment().expect("worn");
    let at: Vec<[f32; 4]> = pos.iter().map(|p| p.extend(0.0).to_array()).collect();
    let mut weld = Vec::new();
    weld_classes(garment.vertex_count(), &garment.links, &mut weld);
    crossings(&at, &garment.indices, &weld, &mut CrossWork::new()).pairs
}

fn case(k: usize, size: u32, fabric: FabricPreset, dir: Option<&str>) {
    let (name, json, curve, view) = CASES[k];
    let Some((mut app, mut clock, still, cut)) = worn((json, curve), size, fabric) else {
        return;
    };
    let pos = positions(&app);
    let mut gaps: Vec<(f32, f32)> = cut
        .iter()
        .map(|&[a, b]| (pos[a as usize], pos[b as usize]))
        .map(|(a, b)| (f32::midpoint(a.y, b.y), a.distance(b)))
        .collect();
    gaps.sort_by(|a, b| a.0.total_cmp(&b.0));
    let widest = gaps.iter().map(|g| g.1).fold(0.0, f32::max);
    let mean = gaps.iter().map(|g| g.1).sum::<f32>() / gaps.len() as f32;
    let crossed = crossed(&app, &pos);
    let what = format!("{name} {size} {fabric:?}");
    println!(
        "{what}: still {still}, {:?} steps, {crossed} cross, {} pairs apart, {:.1} mm at the hem, {widest:.1} at the most, {mean:.1} in the mean",
        app.cloth_steps().1,
        gaps.len(),
        gaps[0].1,
    );
    if let Some(dir) = dir {
        let key = format!("{fabric:?}").to_lowercase();
        let close = Eye::near(view, 2.4, [0.5, 0.66]);
        for (from, eye) in [("intero", Eye::of(view)), ("vicino", close)] {
            let pixels = shot(&mut app, &mut clock, eye, BODY_GREY);
            write_bmp(&format!("{dir}/{name}-{key}-{from}.bmp"), &pixels);
        }
    }
    assert!(still, "{what}: never still");
    assert_eq!(crossed, 0, "{what}: crosses itself");
    assert!(gaps.len() >= 12, "{what}: {} pairs", gaps.len());
    // On a skirt that hangs straight they may lie side by side, never one on the other: the
    // contact keeps them 2 mm apart.
    let closest = gaps.iter().map(|g| g.1).fold(f32::MAX, f32::min);
    assert!(closest > 1.5, "{what}: {closest} mm between the edges");
    assert!(!app.cloth_given_up(), "{what}: stopped by the limit");
}

#[test]
fn the_garments_with_a_slit_rest_open_and_whole() {
    for k in 0..CASES.len() {
        for size in [38, 54] {
            case(k, size, FabricPreset::Tela, None);
        }
    }
}

#[test]
#[ignore = "long: three garments at the nine sizes, and the images in three fabrics"]
fn at_the_nine_sizes() {
    let dir = std::env::var("MOU_SLIT_DUMP").ok();
    for k in 0..CASES.len() {
        for size in (38..=54).step_by(2) {
            case(k, size, FabricPreset::Tela, None);
        }
        for fabric in [FabricPreset::Tela, FabricPreset::Seta, FabricPreset::Jeans] {
            case(k, 44, fabric, dir.as_deref());
        }
    }
}
