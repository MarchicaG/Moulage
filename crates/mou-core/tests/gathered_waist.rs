//! A gathered waist holds its place (M8, D192): the guided skirt with its waist opened by 1.3 and
//! by 1.8 and gathered back on its cord, under a waistband of 40 mm in Tela, at rest after the
//! fall and again after its hem is pulled up and let go.
//!
//! The thresholds are those of D84, as `band_rest.rs` and `drape_golden.rs` read them: the rim of
//! the waist at most its cord + 13 mm + 1%, its mean height within 15 mm of where it started. They
//! are not moved to make a case pass. And still by itself, with no two triangles across each other.
//!
//! What decided it was the tape of the loop (`mou_sim::pack`, D192). The tape of a cord started as
//! long as the loop was posed (D93) and came in to the cord along the ramp: at the first steps it
//! pressed nothing, the skin gave no friction and the waist fell freely, 9 to 37 mm at the three
//! sizes here (to 42 with 10 mm of ease), until the tape, coming in, met the body where it widens.
//! A waist that is not gathered has a tape as long as its paper, 10 mm shorter than the loop on the
//! working surface, and moves 0.1 to 0.4 mm.
//!
//! Without a GPU adapter the tests print a warning and pass, unless `MOU_REQUIRE_GPU=1`.
#![cfg(all(feature = "gpu", not(target_arch = "wasm32")))]
#![allow(clippy::cast_precision_loss)]

#[allow(dead_code)]
#[path = "common/drape_app.rs"]
mod drape_app;

use drape_app::{Clock, app_sized, gpu_or_skip, positions};
use glam::{Vec2, Vec3};
use mou_core::{
    App, Command, CurveId, Document, DrapeState, EdgeKey, Edit, GestureId, PointerDevice,
    PointerPhase, PointerRole,
};
use mou_render::PhysicalSize;
use mou_sim::cpu::BAND_JUMP;
use mou_sim::cross::{CrossWork, crossings, weld_classes};
use mou_sim::sew::{HIGH_COSINE, LoopClass};

const GUIDATA: &str = include_str!("../../../tests/golden/gonna-guidata/project.json");

/// D84: what the rim of the waist may be longer than its tape by, mm and as a share.
const RIM_SLACK_MM: f32 = 13.0;
const RIM_SLACK: f32 = 0.01;
/// D84: how far from where it started the waist may be, mm of mean height.
const HOME_MM: f32 = 15.0;
/// The waistband of the trial, mm, as in `band_rest.rs`.
const BAND_MM: f64 = 40.0;
/// What the waist is opened by before it is gathered: a soft gather and a full one.
const RATIOS: [f64; 2] = [1.3, 1.8];
/// The smallest size, the middle one and the largest.
const SIZES: [u32; 3] = [38, 44, 54];

fn pointer(app: &mut App, phase: PointerPhase, at: Vec2) {
    app.engine_mut().submit(Command::Pointer {
        phase,
        x_px: at.x,
        y_px: at.y,
        role: PointerRole::Tool,
        device: PointerDevice::Mouse,
        gesture: GestureId(1),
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

/// The foremost point of the garment a little above its hem.
fn by_the_hem(at: &[Vec3]) -> Vec3 {
    let (low, high) = at
        .iter()
        .fold((f32::MAX, f32::MIN), |(l, h), p| (l.min(p.y), h.max(p.y)));
    let level = low + 0.12 * (high - low);
    *at.iter()
        .filter(|p| (p.y - level).abs() < 40.0 && p.x.abs() < 160.0)
        .max_by(|a, b| a.z.total_cmp(&b.z))
        .expect("a front")
}

/// How far the waist has moved up, mm, and what is wrong with the garment where it is. The waist
/// is the taped loop the garment hangs from, a cord here: its tape ends as long as the cord.
fn wrong(app: &App, what: &str) -> (f32, Vec<String>) {
    let pos = positions(app);
    let scene = &app.engine().scene().drape;
    let (garment, loops) = (scene.garment().expect("worn"), scene.loops());
    let k = (0..loops.class.len())
        .find(|&k| loops.class[k] != LoopClass::Bare && loops.cosine[k] >= HIGH_COSINE)
        .expect("a waist");
    assert_eq!(loops.class[k], LoopClass::Cord, "{what}: a gathered waist");
    let ring = loops.ring(k);
    let vertex = |i: usize| (ring[i % ring.len()] & !BAND_JUMP) as usize;
    let rim: f32 = (0..ring.len())
        .filter(|&i| ring[i] & BAND_JUMP == 0)
        .map(|i| pos[vertex(i)].distance(pos[vertex(i + 1)]))
        .sum();
    let cord = loops.bands[k].rest1;
    let climbs = (0..ring.len()).map(|i| pos[vertex(i)].y - garment.positions[vertex(i)][1]);
    let moved = climbs.sum::<f32>() / ring.len() as f32;
    let at: Vec<[f32; 4]> = pos.iter().map(|p| p.extend(0.0).to_array()).collect();
    let mut weld = Vec::new();
    weld_classes(garment.vertex_count(), &garment.links, &mut weld);
    let crossed = crossings(&at, &garment.indices, &weld, &mut CrossWork::new()).pairs;
    println!(
        "{what}: rim {rim:.1} of {cord:.1} mm ({:+.1}), height {moved:+.1} mm, {crossed} pairs \
         cross, rest at {:?}",
        rim - cord,
        app.cloth_steps().1
    );
    let mut out = Vec::new();
    let mut check = |ok: bool, why: String| {
        if !ok {
            out.push(format!("{what}: {why}"));
        }
    };
    check(
        rim <= cord * (1.0 + RIM_SLACK) + RIM_SLACK_MM,
        format!("the rim {rim:.1} mm for a cord of {cord:.1}"),
    );
    check(moved.abs() <= HOME_MM, format!("moved {moved:+.1} mm"));
    check(crossed == 0, format!("{crossed} pairs cross"));
    check(!app.cloth_given_up(), "given up, not at rest".to_owned());
    (moved, out)
}

/// Whether nothing is stepped any more.
fn stays(app: &mut App, clock: &mut Clock) -> bool {
    // What the fall still had on its way.
    for _ in 0..5 {
        clock.frame(app);
    }
    let (steps, at) = (app.cloth_steps().0, positions(app));
    for _ in 0..30 {
        clock.frame(app);
    }
    app.engine().drape_view().state == (DrapeState::Still {})
        && app.cloth_steps().0 == steps
        && positions(app) == at
}

/// The guided skirt at `size` with `ease` mm, its waist opened by `ratio` and gathered, let fall
/// and then pulled by its hem and let go: how far the waist has moved up at rest and after the
/// pull, mm, and what is wrong. `None` without a GPU.
fn trial(ratio: f64, ease: f32, size: u32) -> Option<([f32; 2], Vec<String>)> {
    let mut failures = Vec::new();
    let gpu = gpu_or_skip()?;
    let mut app = app_sized(gpu, GUIDATA, PhysicalSize::new(600, 800), size);
    app.set_drape_speed(4.0);
    let doc: Document = serde_json::from_str(GUIDATA).expect("a document");
    let engine = app.engine_mut();
    let mut edit = |edit: Edit| {
        engine.submit(Command::Edit {
            edit,
            gesture: None,
        });
    };
    edit(Edit::SetEase { mm: ease });
    for &piece in doc.pieces.ids() {
        let edge = EdgeKey {
            piece,
            curve: CurveId(0),
        };
        edit(Edit::SetEdgeSpread {
            edge,
            ratio: Some(ratio),
        });
        edit(Edit::SetEdgeGathered { edge, on: true });
    }
    edit(Edit::SetBand {
        curve: CurveId(0),
        mm: Some(BAND_MM),
    });
    engine.settle();
    app.engine_mut().submit(Command::SetWorn { on: true });
    let mut clock = Clock(0.0);
    clock.until_still(&mut app);
    let what = format!("gathered x{ratio}, ease {ease}, {size}");
    if !stays(&mut app, &mut clock) {
        failures.push(format!("{what}: not still"));
    }
    let (at_rest, why) = wrong(&app, &what);
    failures.extend(why);

    // The hem pulled up as in `app_grab.rs`, held, let go.
    app.set_drape_speed(mou_core::DRAPE_SPEED);
    let rest = positions(&app);
    let from = pixel(&app, by_the_hem(&rest));
    pointer(&mut app, PointerPhase::Down, from);
    let mut to = from;
    for i in 1..=40_u8 {
        to = from + Vec2::new(0.5, -2.5) * f32::from(i);
        pointer(&mut app, PointerPhase::Move, to);
        clock.frame(&mut app);
    }
    for _ in 0..60 {
        clock.frame(&mut app);
    }
    assert!(
        app.engine().interaction().pulling_cloth,
        "{what}: the hem is not taken"
    );
    let held = positions(&app);
    let pulled = held.iter().zip(&rest).map(|(a, b)| a.distance(*b));
    let pulled = pulled.fold(0.0, f32::max);
    pointer(&mut app, PointerPhase::Up, to);
    clock.until_still(&mut app);
    let what = format!("{what}, pulled {pulled:.0} mm and let go");
    if !stays(&mut app, &mut clock) {
        failures.push(format!("{what}: not still"));
    }
    let (after, why) = wrong(&app, &what);
    failures.extend(why);
    Some(([at_rest, after], failures))
}

/// Every ratio at every size with `ease` mm; what is wrong, all of it at once.
fn holds(ease: f32) {
    let mut failures = Vec::new();
    for ratio in RATIOS {
        for size in SIZES {
            let Some((_, why)) = trial(ratio, ease, size) else {
                return;
            };
            failures.extend(why);
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

#[test]
fn a_gathered_waist_holds() {
    holds(0.0);
}

/// With 10 mm of ease, which a garment that hangs from its waist holds to 5 mm of girth there
/// (D191): before D192 it moved 14 to 42 mm.
#[test]
fn a_gathered_waist_with_ease_holds() {
    holds(10.0);
}
