//! A garment let fall, then pulled by its hem and let go, and how far its upper rim has gone:
//! what `band_rest.rs` and `strapless_rest.rs` share. By path, next to `common/drape_app.rs` as
//! `drape_app` at the root of the test.
//!
//! The thresholds are those of D84, as `drape_golden.rs` reads them: the rim at most the paper +
//! 13 mm + 1%, its mean height within 15 mm of where it started. They are not moved to make a case
//! pass.

use glam::{Vec2, Vec3};
use mou_core::{
    App, Command, DrapeState, Edit, Engine, GestureId, PointerDevice, PointerPhase, PointerRole,
};
use mou_render::PhysicalSize;
use mou_sim::cpu::BAND_JUMP;
use mou_sim::cross::{CrossWork, crossings, weld_classes};
use mou_sim::sew::LoopClass;

use crate::drape_app::{Clock, app_sized, gpu_or_skip, positions};

const RIM_SLACK_MM: f32 = 13.0;
const RIM_SLACK: f32 = 0.01;
const HOME_MM: f32 = 15.0;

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

/// Where a trial takes the garment, as a share of its height: a little above its hem.
const BY_THE_HEM: f32 = 0.12;

/// The foremost point of the garment `share` of the way up it.
fn in_front(at: &[Vec3], share: f32) -> Vec3 {
    let (low, high) = at
        .iter()
        .fold((f32::MAX, f32::MIN), |(l, h), p| (l.min(p.y), h.max(p.y)));
    let level = low + share * (high - low);
    *at.iter()
        .filter(|p| (p.y - level).abs() < 40.0 && p.x.abs() < 160.0)
        .max_by(|a, b| a.z.total_cmp(&b.z))
        .expect("a front")
}

/// How far every rim the document hangs from has moved up, mm, the highest rim first, and what is
/// wrong with the garments where they are. One rim, but for garments apart in one document.
fn wrong(app: &App, what: &str, home_mm: f32) -> (Vec<f32>, Vec<String>) {
    let scene = &app.engine().scene().drape;
    let (garment, loops) = (scene.garment().expect("worn"), scene.loops());
    let start = |k: usize| {
        let ring = loops.ring(k);
        let sum: f32 = ring
            .iter()
            .map(|v| garment.positions[(v & !BAND_JUMP) as usize][1])
            .sum();
        sum / ring.len() as f32
    };
    let mut high: Vec<usize> = (0..loops.class.len())
        .filter(|&k| loops.class[k] == LoopClass::High)
        .collect();
    high.sort_by(|&a, &b| start(b).total_cmp(&start(a)));
    assert!(!high.is_empty(), "{what}: nothing to hang from");
    let (mut moved, mut out) = (Vec::new(), Vec::new());
    for k in high {
        let (by, why) = wrong_at(app, what, k, home_mm);
        moved.push(by);
        out.extend(why);
    }
    (moved, out)
}

/// The same for the rim `k`.
fn wrong_at(app: &App, what: &str, k: usize, home_mm: f32) -> (f32, Vec<String>) {
    let pos = positions(app);
    let scene = &app.engine().scene().drape;
    let (garment, loops) = (scene.garment().expect("worn"), scene.loops());
    let ring = loops.ring(k);
    let vertex = |i: usize| (ring[i % ring.len()] & !BAND_JUMP) as usize;
    let rim: f32 = (0..ring.len())
        .filter(|&i| ring[i] & BAND_JUMP == 0)
        .map(|i| pos[vertex(i)].distance(pos[vertex(i + 1)]))
        .sum();
    let paper = loops.bands[k].rest1;
    let climbs = (0..ring.len()).map(|i| pos[vertex(i)].y - garment.positions[vertex(i)][1]);
    let moved = climbs.sum::<f32>() / ring.len() as f32;
    let at: Vec<[f32; 4]> = pos.iter().map(|p| p.extend(0.0).to_array()).collect();
    let mut weld = Vec::new();
    weld_classes(garment.vertex_count(), &garment.links, &mut weld);
    let crossed = crossings(&at, &garment.indices, &weld, &mut CrossWork::new()).pairs;
    println!(
        "{what}: rim {rim:.1} of {paper:.1} mm ({:+.1}), height {moved:+.1} mm, {crossed} pairs \
         cross, rest at {:?}",
        rim - paper,
        app.cloth_steps().1
    );
    let mut out = Vec::new();
    let mut check = |ok: bool, why: String| {
        if !ok {
            out.push(format!("{what}: {why}"));
        }
    };
    check(
        rim <= paper * (1.0 + RIM_SLACK) + RIM_SLACK_MM,
        format!("the rim {rim:.1} mm for a paper of {paper:.1}"),
    );
    check(moved.abs() <= home_mm, format!("moved {moved:+.1} mm"));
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

/// A garment let fall, then pulled by its hem and let go.
pub struct Trial {
    /// How far every rim it hangs from has moved up at rest and after the pull, mm, the highest
    /// rim first: one, but for garments apart in one document.
    pub rims: Vec<[f32; 2]>,
    /// The most a piece pulls on paper, %.
    pub tight: f32,
    pub failures: Vec<String>,
}

/// At `size`, with the ease of the file, or with `ease` mm, after `edits`; `None` without a GPU.
pub fn trial_with(
    name: &str,
    json: &str,
    ease: Option<f32>,
    size: u32,
    edits: &[Edit],
) -> Option<Trial> {
    let bands = edits.iter().filter(|e| matches!(e, Edit::SetBand { .. }));
    let dress = |engine: &mut Engine| {
        if let Some(mm) = ease {
            engine.submit(Command::Edit {
                edit: Edit::SetEase { mm },
                gesture: None,
            });
        }
        for edit in edits {
            engine.submit(Command::Edit {
                edit: edit.clone(),
                gesture: None,
            });
        }
        engine.settle();
    };
    let asked = Asked {
        heads: bands.count(),
        share: BY_THE_HEM,
        home_mm: HOME_MM,
    };
    trial_of(name, json, size, asked, dress)
}

/// What a trial is asked of a garment.
#[derive(Clone, Copy, Debug)]
pub struct Asked {
    /// The waistbands and the cuffs it has on.
    pub heads: usize,
    /// Where it is taken, as a share of its height.
    pub share: f32,
    /// How far from where it started its rim may be, mm.
    pub home_mm: f32,
}

/// At `size`, after `dress`; pulled at its front and let go. `None` without a GPU.
pub fn trial_of(
    name: &str,
    json: &str,
    size: u32,
    asked: Asked,
    dress: impl FnOnce(&mut Engine),
) -> Option<Trial> {
    let Asked {
        heads,
        share,
        home_mm,
    } = asked;
    let mut failures = Vec::new();
    let gpu = gpu_or_skip()?;
    let mut app = app_sized(gpu, json, PhysicalSize::new(600, 800), size);
    app.set_drape_speed(4.0);
    dress(app.engine_mut());
    app.engine_mut().submit(Command::SetWorn { on: true });
    let mut clock = Clock(0.0);
    clock.until_still(&mut app);
    let worn = app.engine().scene().drape.bands().heads.len();
    assert_eq!(worn, heads, "{name}");
    let what = format!("{name} {size}");
    if !stays(&mut app, &mut clock) {
        failures.push(format!("{what}: not still"));
    }
    let (at_rest, why) = wrong(&app, &what, home_mm);
    failures.extend(why);
    let pieces = &app.engine().scene().pattern.view().pieces;
    let tight = pieces.iter().map(|p| p.tight_pct).fold(0.0, f32::max);

    // The hem pulled up as in `app_grab.rs`, held, let go.
    app.set_drape_speed(mou_core::DRAPE_SPEED);
    let rest = positions(&app);
    let from = pixel(&app, in_front(&rest, share));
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
    // Trousers without ease are tight on the leg: taken, they give 2 or 3 mm.
    let taken = app.engine().interaction().pulling_cloth;
    assert!(taken, "{what}: the cloth is not taken");
    let held = positions(&app);
    let pulled = held.iter().zip(&rest).map(|(a, b)| a.distance(*b));
    let pulled = pulled.fold(0.0, f32::max);
    pointer(&mut app, PointerPhase::Up, to);
    clock.until_still(&mut app);
    let what = format!("{what}, pulled {pulled:.0} mm and let go");
    if !stays(&mut app, &mut clock) {
        failures.push(format!("{what}: not still"));
    }
    let (after, why) = wrong(&app, &what, home_mm);
    failures.extend(why);
    let rims: Vec<[f32; 2]> = at_rest.iter().zip(&after).map(|(a, b)| [*a, *b]).collect();
    Some(Trial {
        rims,
        tight,
        failures,
    })
}
