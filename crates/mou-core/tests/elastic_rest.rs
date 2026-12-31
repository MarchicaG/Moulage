//! A waist on its elastic holds its place (M11, T6): the guided skirt without its zip and the trousers,
//! their waist opened for the hips and held by the elastic in its casing, at rest after the fall and again
//! after the hem is pulled up and let go. The thresholds are those of `gathered_waist.rs` (D84, D192), and
//! they are not moved to make a case pass.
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
    App, Command, CurveId, Document, DrapeState, Edit, GestureId, PointerDevice, PointerPhase,
    PointerRole,
};
use mou_render::PhysicalSize;
use mou_sim::cpu::BAND_JUMP;
use mou_sim::cross::{CrossWork, crossings, weld_classes};
use mou_sim::sew::{HIGH_COSINE, LoopClass};

const GUIDATA: &str = include_str!("../../../tests/golden/gonna-guidata/project.json");
const TROUSERS: &str = include_str!("../../../tests/golden/pantaloni/project.json");

/// D84: what the rim of the waist may be longer than its tape by, mm and as a share.
const RIM_SLACK_MM: f32 = 13.0;
const RIM_SLACK: f32 = 0.01;
/// D84: how far from where it started the waist may be, mm of mean height.
const HOME_MM: f32 = 15.0;
/// The elastic a tap puts at a waist, mm.
const ELASTIC_MM: f64 = 25.0;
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

/// `file` at `size` with `ease` mm and an elastic at its waist, let fall and then pulled by its hem and
/// let go: what is wrong. `None` without a GPU.
fn trial((name, file): (&str, &str), ease: f32, size: u32) -> Option<Vec<String>> {
    let mut failures = Vec::new();
    let gpu = gpu_or_skip()?;
    let mut app = app_sized(gpu, file, PhysicalSize::new(600, 800), size);
    app.set_drape_speed(4.0);
    let doc: Document = serde_json::from_str(file).expect("a document");
    let engine = app.engine_mut();
    let mut edit = |edit: Edit| {
        engine.submit(Command::Edit {
            edit,
            gesture: None,
        });
    };
    edit(Edit::SetEase { mm: ease });
    for (curve, _) in doc.edges.closures().iter() {
        let closure = None;
        edit(Edit::SetClosure { curve, closure });
    }
    engine.settle();
    let (curve, mm, gesture) = (CurveId(0), Some(ELASTIC_MM), GestureId(2));
    engine.submit(Command::SetElastic { curve, mm, gesture });
    engine.submit(Command::EndGesture { gesture });
    engine.settle();
    app.engine_mut().submit(Command::SetWorn { on: true });
    let mut clock = Clock(0.0);
    clock.until_still(&mut app);
    let own = app.engine().scene().pattern.bands().elastics();
    let own = own.first().expect("an elastic");
    assert_eq!(own.problem, None, "{name} {size}");
    let ratio = own.ring_mm / own.traced_mm;
    let what = format!("{name} x{ratio:.2}, ease {ease}, {size}");
    if !stays(&mut app, &mut clock) {
        failures.push(format!("{what}: not still"));
    }
    let (_, why) = wrong(&app, &what);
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
    let (_, why) = wrong(&app, &what);
    failures.extend(why);
    Some(failures)
}

/// `garment` at every size, with no ease and with 10 mm; what is wrong, all of it at once.
fn holds(garment: (&str, &str)) {
    let mut failures = Vec::new();
    for ease in [0.0, 10.0] {
        for size in SIZES {
            let Some(why) = trial(garment, ease, size) else {
                return;
            };
            failures.extend(why);
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

#[test]
fn a_skirt_holds() {
    holds(("skirt", GUIDATA));
}

#[test]
fn trousers_hold() {
    holds(("trousers", TROUSERS));
}

/// The ends of the legs and of the sleeves, wider than the ankle and the wrist: the elastic in the hem
/// draws them in, both, and the garment comes to rest.
#[test]
fn the_ends_are_drawn_in() {
    const SHIRT: &str = include_str!("../../../tests/golden/camicia/project.json");
    const BODICE: &str = include_str!("../../../tests/golden/corpetto-manica/project.json");
    let mut failures = Vec::new();
    let ends = [
        ("trousers", TROUSERS, 1),
        ("shirt", SHIRT, 11),
        ("bodice", BODICE, 11),
    ];
    for ((name, file, curve), size) in ends.into_iter().flat_map(|e| SIZES.map(|s| (e, s))) {
        let Some(gpu) = gpu_or_skip() else {
            return;
        };
        let mut app = app_sized(gpu, file, PhysicalSize::new(600, 800), size);
        app.set_drape_speed(4.0);
        let engine = app.engine_mut();
        let (curve, mm, gesture) = (CurveId(curve), Some(10.0), GestureId(2));
        engine.submit(Command::SetElastic { curve, mm, gesture });
        engine.submit(Command::EndGesture { gesture });
        engine.settle();
        engine.submit(Command::SetWorn { on: true });
        let mut clock = Clock(0.0);
        clock.until_still(&mut app);
        let own = app.engine().scene().pattern.bands().elastics();
        let own = own.first().expect("an elastic");
        assert_eq!(own.problem, None, "{name} {size}");
        #[allow(clippy::cast_possible_truncation)]
        let (ring, worn) = (own.ring_mm as f32, own.worn_mm() as f32);
        let what = format!("{name} {size}: {ring:.0} mm drawn in to {worn:.0}");
        let pos = positions(&app);
        let scene = &app.engine().scene().drape;
        let (garment, loops) = (scene.garment().expect("worn"), scene.loops());
        let mut rims = Vec::new();
        for k in (0..loops.class.len()).filter(|&k| loops.class[k] == LoopClass::Cord) {
            let ring = loops.ring(k);
            let vertex = |i: usize| (ring[i % ring.len()] & !BAND_JUMP) as usize;
            let on = (0..ring.len()).filter(|&i| ring[i] & BAND_JUMP == 0);
            let rim = on.map(|i| pos[vertex(i)].distance(pos[vertex(i + 1)]));
            rims.push(rim.sum::<f32>());
        }
        let at: Vec<[f32; 4]> = pos.iter().map(|p| p.extend(0.0).to_array()).collect();
        let mut weld = Vec::new();
        weld_classes(garment.vertex_count(), &garment.links, &mut weld);
        let crossed = crossings(&at, &garment.indices, &weld, &mut CrossWork::new()).pairs;
        let still = stays(&mut app, &mut clock);
        let given_up = app.cloth_given_up();
        println!("{what}: {rims:.0?}, {crossed} pairs cross, still {still}, given up {given_up}");
        let slack = worn * RIM_SLACK + RIM_SLACK_MM;
        let drawn = rims.len() == 2 && rims.iter().all(|rim| *rim <= worn + slack);
        if !drawn || crossed > 0 || !still || given_up {
            failures.push(what);
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}
