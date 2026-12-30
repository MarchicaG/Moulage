//! The golden of the fall (M4-T19, M4-T20b, criterion 2 of the milestone): the five mirrored
//! garments `gonna-piega`, `corpetto-piega`, `gonna-ruota`, `corpetto-manica` and `abito` at
//! sizes 38, 44 and 54, worn in the product (`App`: the solver on the GPU in the frame, 30
//! substeps, seams once, Tela) until they are still. At rest each case says:
//!
//! - the state is `still` and not `unavailable`, and the fall was not given up (D94c);
//! - every seam pair within 1 mm, the mean within 0.2 mm;
//! - no vertex nearer than 0.5 mm to the true skin (the BVH of the body, not the field, D91),
//!   and none inside the body farther than the BVH is asked to look (m3 of the review of
//!   stage B: there the sign of the field says inside or out);
//! - the warp of every piece that hangs at most 2% longer;
//! - nothing that is not a number;
//! - two runs on the same machine give the same bytes (the GPU is deterministic);
//! - for `gonna-piega`, the waist as D84 reads rule 5: its rim at most the paper + 13 mm +
//!   1%, its mean height within 15 mm of where it started; the same for `gonna-ruota`, whose
//!   hem is also level within 15 mm between its pieces (M4-T20, the plan);
//! - for `corpetto-manica`, the gathered bottom of each sleeve at most ×1.05 of its cord
//!   (rule 7 of D82);
//! - for `corpetto-piega`, at rest within 300 steps at the nine sizes from 38 to 54, but
//!   within the limit of D94c (1,290 steps) at 46 and 52 (M2 of the review of stage B of M4;
//!   D96 withdrawn): the six that are not golden fall once and say only that.
//!
//! The time to rest is printed, not asserted against the 5 s of the plan (a decision of the
//! user that is open: how fast the fall is). The thresholds are those of `docs/plans/M4.md` and of D81, D82, D84, D91; they are not
//! moved to make a case pass: a case that fails is `#[ignore]`d with the number it measured
//! and goes to the architect. Every case prints a line with what it measured. Run them with
//!
//! ```text
//! cargo test -p mou-core --release --test drape_golden -- --nocapture
//! ```
//!
//! Without a GPU adapter the tests print a warning and pass, unless `MOU_REQUIRE_GPU=1` is set.
#![cfg(all(feature = "gpu", not(target_arch = "wasm32")))]
#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]

#[allow(dead_code)]
#[path = "common/drape_app.rs"]
mod drape_app;

use std::time::Instant;

use drape_app::{Clock, GIVE_UP, Skin, app_sized, gpu_or_skip, positions};
use glam::Vec3;
use mou_core::edit::Edit;
use mou_core::scene::drape::DRAPE_TOUCH;
use mou_core::{App, Command, DrapeState, FabricPreset, GestureId};
use mou_mesh::bvh::Bvh;
use mou_render::PhysicalSize;
use mou_sim::cpu::BAND_JUMP;
use mou_sim::cross::{CrossWork, crossings, weld_classes};
use mou_sim::pack::Garment;
use mou_sim::sdf::SdfGrid;
use mou_sim::sew::LoopClass;

const GONNA_PIEGA: &str = include_str!("../../../tests/golden/gonna-piega/project.json");
const CORPETTO_PIEGA: &str = include_str!("../../../tests/golden/corpetto-piega/project.json");
const GONNA_RUOTA: &str = include_str!("../../../tests/golden/gonna-ruota/project.json");
const CORPETTO_MANICA: &str = include_str!("../../../tests/golden/corpetto-manica/project.json");
const ABITO: &str = include_str!("../../../tests/golden/abito/project.json");
const CORPETTO_MANICA_LUNGA: &str =
    include_str!("../../../tests/golden/corpetto-manica-lunga/project.json");
const PANTALONI: &str = include_str!("../../../tests/golden/pantaloni/project.json");
const TUTA: &str = include_str!("../../../tests/golden/tuta/project.json");
const ABITO_LUNGO: &str = include_str!("../../../tests/golden/abito-lungo/project.json");
const ABITO_MONOSPALLA: &str = include_str!("../../../tests/golden/abito-monospalla/project.json");

/// Criterion 2: no seam pair wider open than this at rest, mm.
const PAIR_MAX_MM: f32 = 1.0;
/// The mean of the pairs, mm.
const PAIR_MEAN_MM: f32 = 0.2;
/// Criterion 2 (N1 of D91): the nearest a vertex may be to the true skin, mm.
const SKIN_MM: f32 = 0.5;
/// Rule 6 of D82: the warp of a piece that hangs is at most this much longer.
const WARP_MAX: f32 = 0.02;
/// Rule 5 of D82: the rim of the waist may be this much longer than the paper, mm (2π times
/// the thickness) and as a fraction; D84: its mean height is within [`HOME_MM`] of the start.
const RIM_SLACK_MM: f32 = 13.0;
const RIM_SLACK: f32 = 0.01;
const HOME_MM: f32 = 15.0;
/// M4-T20 (the plan): the hem of the wheel skirt level between its pieces at rest, mm.
const HEM_LEVEL_MM: f32 = 15.0;
/// Rule 7 of D82: a gathered bottom at rest at most this much longer than its cord.
const CORD_MAX: f32 = 1.05;
/// A vertex this near the plane `x = 0` is on the middle of the body, mm.
const ON_THE_MIDDLE_MM: f32 = 1e-3;
/// Four steps a frame at 60 Hz: the same rest to the step, a test four times as short.
const SPEED: f32 = 4.0;
/// M2 of the review of stage B: `corpetto-piega` at rest within this many steps at every
/// size but 46 and 52 (120 to 152 measured).
const BODICE_REST_STEPS: u32 = 300;
/// At 46 and 52 the limit of D94c, 20 s after the growth: they rest at 536 and 1,000 steps,
/// a vertex a side wedged between two walls of the armpit (`docs/plans/M4-note.md`, "Da
/// T19b"; D96, the cure, withdrawn).
const BODICE_WEDGED_STEPS: u32 = 1290;

/// The waist of a skirt at rest: the rim, the paper it is cut from, how far its mean height
/// is from where it started, mm.
#[derive(Clone, Copy, Debug)]
struct Waist {
    rim: f32,
    paper: f32,
    moved: f32,
}

/// What a garment at rest measures.
#[derive(Debug)]
struct Rest {
    /// The steps the solver ran when the frame loop found it at rest, and the steps run.
    stopped_at: Option<u32>,
    given_up: bool,
    pair_max: f32,
    pair_mean: f32,
    skin_min: f32,
    near: usize,
    under: usize,
    /// Vertices farther from the skin than the BVH looks ([`drape_app::REACH_MM`]), and of
    /// those the ones the field says are inside the body (counted in `under` too).
    far: usize,
    far_inside: usize,
    warp_max: f32,
    /// The worst single triangle, as a fraction over 1, and how many are over 10% (M4-1 m7,
    /// m2 of `M4-b-1.md`): printed, held by no threshold.
    tri_warp_max: f32,
    tri_over_10: usize,
    finite: bool,
    /// Pairs of triangles that cross (`mou_sim::cross`, AC-T07): printed.
    crossed: u32,
    waist: Option<Waist>,
    /// How far apart the hems of the pieces are in height, mm.
    hem_apart: Option<f32>,
    /// The gathered bottom longest against its cord, as a fraction of it.
    bottom: Option<f32>,
    bytes: Vec<u8>,
}

/// Where a vertex is against the body.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Side {
    /// Within reach of the true skin: the signed distance, mm (negative inside).
    Near(f32),
    /// Farther than the BVH looks: only its side is known, from the sign of the field.
    FarOutside,
    FarInside,
}

/// Where `p` is: the true skin (BVH) within [`drape_app::REACH_MM`], past it the sign of the
/// distance field of the skin (m3 of the review of stage B). Far from the skin the field holds
/// `±BAND_MM`, its sign the winding number of the skin round the node (`mou_sim::sdf`): a
/// whole number, so the sign is exact there, and a point 30 mm from the skin is five cells
/// from it, past any doubt of the trilinear blend near the surface.
fn side(skin: &Skin<'_>, field: &SdfGrid, p: Vec3) -> Side {
    match skin.signed(p) {
        Some(d) => Side::Near(d),
        None if field.sample_slope(p).0 < 0.0 => Side::FarInside,
        None => Side::FarOutside,
    }
}

/// Frames until the garment is still, or why it is not.
fn until_still(app: &mut App, clock: &mut Clock) -> Result<(), String> {
    for _ in 0..GIVE_UP {
        clock.frame(app);
        match app.engine().drape_view().state {
            DrapeState::Still {} => return Ok(()),
            DrapeState::Unavailable { reason } => return Err(format!("unavailable: {reason:?}")),
            _ => {}
        }
    }
    Err(format!("not still after {GIVE_UP} frames"))
}

/// The waist of the garment worn: the loop with the weight (D83), if there is one.
fn waist_of(app: &App, pos: &[Vec3]) -> Option<Waist> {
    let scene = &app.engine().scene().drape;
    let garment = scene.garment()?;
    let loops = scene.loops();
    let k = loops.class.iter().position(|c| *c == LoopClass::High)?;
    let ring = loops.ring(k);
    let at = |i: usize| pos[(ring[i % ring.len()] & !BAND_JUMP) as usize];
    let rim: f32 = (0..ring.len())
        .filter(|&i| ring[i] & BAND_JUMP == 0)
        .map(|i| at(i).distance(at(i + 1)))
        .sum();
    let height = |f: &dyn Fn(usize) -> f32| (0..ring.len()).map(f).sum::<f32>() / ring.len() as f32;
    let now = height(&|i| at(i).y);
    let started = height(&|i| garment.positions[(ring[i] & !BAND_JUMP) as usize][1]);
    Some(Waist {
        rim,
        paper: loops.bands[k].rest1,
        moved: now - started,
    })
}

/// The middle of the waist loop (the `High` loop), if the garment has one.
fn waist_centre(app: &App, pos: &[Vec3]) -> Option<Vec3> {
    let loops = app.engine().scene().drape.loops();
    let k = loops.class.iter().position(|c| *c == LoopClass::High)?;
    let ring = loops.ring(k);
    let sum: Vec3 = ring.iter().map(|&v| pos[(v & !BAND_JUMP) as usize]).sum();
    Some(sum / ring.len() as f32)
}

/// The hem of a skirt: the loop of free border that faces down the most (the least cosine
/// of `Loops::classify`, as `hem_level` of the probes reads it). Its mean height mesh by
/// mesh (a piece and its mirror are two), and how far apart the highest and the lowest
/// are, mm.
fn hem_apart(app: &App, pos: &[Vec3]) -> Option<f32> {
    let scene = &app.engine().scene().drape;
    let garment = scene.garment()?;
    let loops = scene.loops();
    let hem =
        (0..loops.cosine.len()).min_by(|&a, &b| loops.cosine[a].total_cmp(&loops.cosine[b]))?;
    let meshes = garment.vertex_base.len().saturating_sub(1);
    let mut sum = vec![(0.0_f64, 0_u32); meshes];
    for &v in loops.ring(hem) {
        let v = v & !BAND_JUMP;
        let mesh = garment.vertex_base.partition_point(|&b| b <= v) - 1;
        sum[mesh].0 += f64::from(pos[v as usize].y);
        sum[mesh].1 += 1;
    }
    let levels: Vec<f64> = sum
        .iter()
        .filter(|s| s.1 > 0)
        .map(|s| s.0 / f64::from(s.1))
        .collect();
    let high = levels.iter().copied().fold(f64::MIN, f64::max);
    let low = levels.iter().copied().fold(f64::MAX, f64::min);
    (levels.len() > 1).then_some((high - low) as f32)
}

/// The gathered bottom longest against its cord (rule 7 of D82): over the `Cord` loops, the
/// length now (the seams it crosses left out, as `Loops::now` of the probes) over the cord
/// (`rest1` of its band).
fn bottom_of(app: &App, pos: &[Vec3]) -> Option<f32> {
    let loops = app.engine().scene().drape.loops();
    (0..loops.class.len())
        .filter(|&k| loops.class[k] == LoopClass::Cord)
        .map(|k| {
            let ring = loops.ring(k);
            let at = |i: usize| pos[(ring[i % ring.len()] & !BAND_JUMP) as usize];
            let now: f32 = (0..ring.len())
                .filter(|&i| ring[i] & BAND_JUMP == 0)
                .map(|i| at(i).distance(at(i + 1)))
                .sum();
            now / loops.bands[k].rest1
        })
        .reduce(f32::max)
}

/// The warp of the piece that hangs the most stretched, as a fraction over 1: the mean over
/// its area of the length of the image of the warp (rule 6 of D82).
fn warp_max(app: &App, pos: &[Vec3]) -> f32 {
    let garment = app
        .engine()
        .scene()
        .drape
        .garment()
        .expect("the garment worn");
    let mut worst = f32::MIN;
    for piece in garment.triangle_base.windows(2) {
        let (mut warp, mut total) = (0.0_f64, 0.0_f64);
        for t in piece[0] as usize..piece[1] as usize {
            let rest = &garment.tri_rest[t];
            if rest.inv_area <= 0.0 {
                continue;
            }
            let [i0, i1, i2] = [0, 1, 2].map(|k| garment.indices[3 * t + k] as usize);
            let (e1, e2) = (pos[i1] - pos[i0], pos[i2] - pos[i0]);
            let [_, b, _, d] = rest.inv;
            let area = 1.0 / f64::from(rest.inv_area);
            warp += area * f64::from((e1 * b + e2 * d).length());
            total += area;
        }
        if total > 0.0 {
            worst = worst.max((warp / total - 1.0) as f32);
        }
    }
    worst
}

/// The worst triangle of the garment by the length of the image of its warp, as a fraction
/// over 1, and the number of triangles more than 10% longer.
fn triangle_warp(app: &App, pos: &[Vec3]) -> (f32, usize) {
    let garment = app
        .engine()
        .scene()
        .drape
        .garment()
        .expect("the garment worn");
    let (mut worst, mut over) = (f32::MIN, 0);
    for (t, rest) in garment.tri_rest.iter().enumerate() {
        if rest.inv_area <= 0.0 {
            continue;
        }
        let [i0, i1, i2] = [0, 1, 2].map(|k| garment.indices[3 * t + k] as usize);
        let (e1, e2) = (pos[i1] - pos[i0], pos[i2] - pos[i0]);
        let [_, b, _, d] = rest.inv;
        let warp = (e1 * b + e2 * d).length() - 1.0;
        worst = worst.max(warp);
        over += usize::from(warp > 0.10);
    }
    (worst, over)
}

/// The pairs of triangles of `garment` that cross at `pos`.
fn crossed(garment: &Garment, pos: &[Vec3]) -> u32 {
    let at: Vec<[f32; 4]> = pos.iter().map(|p| p.extend(0.0).to_array()).collect();
    let mut weld = Vec::new();
    weld_classes(garment.vertex_count(), &garment.links, &mut weld);
    let mut work = CrossWork::new();
    crossings(&at, &garment.indices, &weld, &mut work).pairs
}

/// One fall from the pose to rest, measured.
fn fall(json: &str, size: u32, fabric: FabricPreset) -> Result<Rest, String> {
    fall_with(DRAPE_TOUCH, json, size, fabric)
}

/// [`fall`] with the contact of cloth on cloth or without.
fn fall_with(touch: bool, json: &str, size: u32, fabric: FabricPreset) -> Result<Rest, String> {
    let Some(gpu) = gpu_or_skip() else {
        return Err("no GPU".to_owned());
    };
    let mut app = app_sized(gpu, json, PhysicalSize::new(128, 128), size);
    app.set_drape_speed(SPEED);
    app.set_drape_touch(touch);
    let mut clock = Clock(0.0);
    if fabric != FabricPreset::Tela {
        app.engine_mut().submit(Command::Edit {
            edit: Edit::SetFabric { fabric },
            gesture: Some(GestureId(1)),
        });
    }
    app.engine_mut().submit(Command::SetWorn { on: true });
    until_still(&mut app, &mut clock)?;
    let scene = app.engine().scene();
    let garment = scene.drape.garment().expect("the garment worn");
    let pairs = scene.drape.sewing().pairs;
    let body = &scene.body;
    let skin = Skin {
        topo: body.topology(),
        pos: body.skin_positions(),
        normals: body.skin_normals(),
        bvh: Bvh::build(body.topology(), body.skin_positions()),
    };
    let pos = positions(&app);
    assert_eq!(pos.len(), garment.vertex_count());
    let (mut pair_max, mut sum, mut n) = (0.0_f32, 0.0_f32, 0_u32);
    for (link, &source) in garment.links.iter().zip(&garment.link_source) {
        if source < pairs {
            let gap = pos[link.a as usize].distance(pos[link.b as usize]);
            pair_max = pair_max.max(gap);
            sum += gap;
            n += 1;
        }
    }
    let field = scene
        .drape
        .field()
        .expect("the field the garment collides with");
    // The check of the check: the middle of the waist, deep in the body at every size, is
    // inside by the sign of the field and out of reach of the BVH.
    if let Some(centre) = waist_centre(&app, &pos) {
        assert_eq!(
            side(&skin, field, centre),
            Side::FarInside,
            "the middle of the waist {centre} is not read as deep inside the body"
        );
    }
    let (mut skin_min, mut near, mut under) = (f32::MAX, 0, 0);
    let (mut far, mut far_inside) = (0, 0);
    for p in &pos {
        match side(&skin, field, *p) {
            Side::Near(d) => {
                skin_min = skin_min.min(d);
                near += usize::from(d < SKIN_MM);
                under += usize::from(d < 0.0);
            }
            Side::FarOutside => far += 1,
            Side::FarInside => {
                far += 1;
                far_inside += 1;
                under += 1;
            }
        }
    }
    let bytes = pos
        .iter()
        .flat_map(Vec3::to_array)
        .flat_map(f32::to_le_bytes)
        .collect();
    let (tri_warp_max, tri_over_10) = triangle_warp(&app, &pos);
    Ok(Rest {
        stopped_at: app.cloth_steps().1,
        given_up: app.cloth_given_up(),
        pair_max,
        pair_mean: sum / n.max(1) as f32,
        skin_min,
        near,
        under,
        far,
        far_inside,
        warp_max: warp_max(&app, &pos),
        tri_warp_max,
        tri_over_10,
        finite: pos.iter().all(|p| p.is_finite()),
        crossed: crossed(garment, &pos),
        waist: waist_of(&app, &pos),
        hem_apart: hem_apart(&app, &pos),
        bottom: bottom_of(&app, &pos),
        bytes,
    })
}

/// The line of numbers of a fall.
fn said(what: &str, size: u32, first: &Rest, started: Instant) {
    let steps = first
        .stopped_at
        .map_or_else(|| "-".to_owned(), |s| s.to_string());
    let waist_said = match first.waist {
        Some(w) => format!(
            "waist rim {:.1} of {:.1} mm ({:+.1}), height {:+.1} mm",
            w.rim,
            w.paper,
            w.rim - w.paper,
            w.moved
        ),
        None => "no waist".to_owned(),
    };
    let hem_said = first
        .hem_apart
        .map_or_else(String::new, |h| format!(", hem {h:.1} mm apart"));
    let bottom_said = first
        .bottom
        .map_or_else(String::new, |b| format!(", bottom ×{b:.3} of its cord"));
    println!(
        "{what} {size}: worst pair {:.3} mm, mean {:.3} mm, nearest to the skin {:.3} mm \
         ({} under {SKIN_MM} mm, {} under the skin; {} out of reach, {} of them inside), warp \
         {:+.2}% (worst triangle {:+.1}%, {} over +10%), {} pairs cross, rest at step {steps} ({:.2} s simulated), {waist_said}{hem_said}\
         {bottom_said}, {:.1} s",
        first.pair_max,
        first.pair_mean,
        first.skin_min,
        first.near,
        first.under,
        first.far,
        first.far_inside,
        100.0 * first.warp_max,
        100.0 * first.tri_warp_max,
        first.tri_over_10,
        first.crossed,
        first.stopped_at.map_or(f32::NAN, |s| s as f32 / 60.0),
        started.elapsed().as_secs_f32(),
    );
}

/// The warning of a fall given up says the speed it was still at (D94c).
fn warnings() {
    let _ = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::WARN)
        .with_writer(std::io::stderr)
        .try_init();
}

/// Whether a fall came to rest within `steps` steps, and not by giving up.
fn rested_within(rest: &Rest, steps: u32) -> Result<(), String> {
    match rest.stopped_at {
        _ if rest.given_up => Err("given up at the limit, not at rest".to_owned()),
        Some(s) if s <= steps => Ok(()),
        Some(s) => Err(format!("at rest at step {s}, over {steps}")),
        None => Err("never at rest".to_owned()),
    }
}

/// What a case checks besides criterion 2.
#[derive(Clone, Copy, Debug, Default)]
#[allow(clippy::struct_excessive_bools)] // three questions, not a state
struct Also {
    /// The waist as D84 reads rule 5.
    waist: bool,
    /// The hem level between the pieces (M4-T20).
    hem: bool,
    /// The gathered bottoms against their cords (rule 7).
    bottom: bool,
}

const SKIRT: Also = Also {
    waist: true,
    hem: false,
    bottom: false,
};
const WHEEL: Also = Also {
    waist: true,
    hem: true,
    bottom: false,
};
const SLEEVE: Also = Also {
    waist: false,
    hem: false,
    bottom: true,
};
const NOTHING: Also = Also {
    waist: false,
    hem: false,
    bottom: false,
};

/// One case: two falls, a line of numbers, and the thresholds; with `rest_steps`, at rest
/// within that many steps.
fn case(what: &str, json: &str, size: u32, also: Also, rest_steps: Option<u32>) {
    case_in(FabricPreset::Tela, what, json, size, also, rest_steps);
}

/// [`case`] in another fabric (M2 of the review of stage C): the same thresholds, never
/// widened. Only Tela falls twice for the bytes: the fabric cases are for the rest.
fn case_in(
    fabric: FabricPreset,
    what: &str,
    json: &str,
    size: u32,
    also: Also,
    rest_steps: Option<u32>,
) {
    warnings();
    let started = Instant::now();
    let first = match fall(json, size, fabric) {
        Ok(rest) => rest,
        Err(e) if e == "no GPU" => return,
        Err(e) => panic!("{what} {size}: {e}"),
    };
    let second =
        (fabric == FabricPreset::Tela).then(|| fall(json, size, fabric).expect("the second fall"));
    println!("{fabric:?}:");
    said(what, size, &first, started);
    let mut failures = Vec::new();
    let mut check = |ok: bool, what: String| {
        if !ok {
            failures.push(what);
        }
    };
    check(first.finite, "a position is not a number".to_owned());
    check(
        !first.given_up,
        "given up at the limit, not at rest".to_owned(),
    );
    check(
        first.pair_max <= PAIR_MAX_MM,
        format!("a seam open by {:.3} mm", first.pair_max),
    );
    check(
        first.pair_mean <= PAIR_MEAN_MM,
        format!("seams open by {:.3} mm on the mean", first.pair_mean),
    );
    check(
        first.skin_min >= SKIN_MM && first.near == 0 && first.under == 0,
        format!(
            "{} vertices near the skin, {} under it ({} out of reach), {:.3} mm at worst",
            first.near, first.under, first.far_inside, first.skin_min
        ),
    );
    // Jersey stretches along its threads by design (`fabric.rs`): its warp is printed in the
    // line, not held to the 2% of Tela, which is not one of the four checks of M2 of stage C.
    check(
        fabric == FabricPreset::Jersey || first.warp_max <= WARP_MAX,
        format!("the warp {:+.2}% longer", 100.0 * first.warp_max),
    );
    if also.waist {
        match first.waist {
            None => check(false, "no waist loop".to_owned()),
            Some(w) => {
                check(
                    w.rim <= w.paper * (1.0 + RIM_SLACK) + RIM_SLACK_MM,
                    format!("the waist {:.1} mm for a paper of {:.1}", w.rim, w.paper),
                );
                check(
                    w.moved.abs() <= HOME_MM,
                    format!("the waist moved {:+.1} mm", w.moved),
                );
            }
        }
    }
    if also.hem {
        match first.hem_apart {
            None => check(false, "no hem".to_owned()),
            Some(h) => check(
                h <= HEM_LEVEL_MM,
                format!("the hem {h:.1} mm apart between the pieces"),
            ),
        }
    }
    if also.bottom {
        match first.bottom {
            None => check(false, "no gathered bottom".to_owned()),
            Some(b) => check(b <= CORD_MAX, format!("a bottom ×{b:.3} of its cord")),
        }
    }
    if let Some(second) = &second {
        check(
            first.bytes == second.bytes,
            "two falls, two different results".to_owned(),
        );
    }
    if fabric != FabricPreset::Tela {
        check(
            first.stopped_at.is_some(),
            "never at rest (no step of rest)".to_owned(),
        );
    }
    if let Some(steps) = rest_steps
        && let Err(e) = rested_within(&first, steps)
    {
        check(false, e);
    }
    assert!(failures.is_empty(), "{what} {size}: {failures:?}");
}

/// A size of `corpetto-piega` that is not golden: one fall, at rest within `steps` (M2 of
/// the review of stage B), not given up, every position a number. The line says the rest as
/// for a golden case.
fn bodice_rests(size: u32, steps: u32) {
    warnings();
    let started = Instant::now();
    let rest = match fall(CORPETTO_PIEGA, size, FabricPreset::Tela) {
        Ok(rest) => rest,
        Err(e) if e == "no GPU" => return,
        Err(e) => panic!("corpetto-piega {size}: {e}"),
    };
    said("corpetto-piega", size, &rest, started);
    assert!(
        rest.finite,
        "corpetto-piega {size}: a position is not a number"
    );
    if let Err(e) = rested_within(&rest, steps) {
        panic!("corpetto-piega {size}: {e}");
    }
}

/// A size that is not golden, printed and held by nothing (M4-1 m7, m2 of `M4-b-1.md`):
/// `corpetto-manica` at 46 has a seam pair at 1.221 mm, over the threshold of criterion 2
/// outside the three sizes; `abito` at 46 has triangles at +24.8% of warp. The numbers are in
/// the line (`--nocapture`); the thresholds are not moved.
#[test]
fn sizes_46_are_printed() {
    warnings();
    for (what, json) in [("corpetto-manica", CORPETTO_MANICA), ("abito", ABITO)] {
        let started = Instant::now();
        match fall(json, 46, FabricPreset::Tela) {
            Ok(rest) => {
                said(what, 46, &rest, started);
                assert!(rest.finite, "{what} 46: a position is not a number");
            }
            Err(e) if e == "no GPU" => return,
            Err(e) => panic!("{what} 46: {e}"),
        }
    }
}

/// What the contact of cloth on cloth does to the rest (AC-T07, rule A4 of its plan): every
/// golden garment worn mirrored at the nine sizes without it and with it, printed and held by nothing.
#[test]
#[ignore = "a measure that prints: the rest and the pairs that cross, without the contact and with"]
fn the_rest_without_the_contact_and_with_it_is_printed() {
    warnings();
    for (what, json) in [
        ("gonna-piega", GONNA_PIEGA),
        ("corpetto-piega", CORPETTO_PIEGA),
        ("gonna-ruota", GONNA_RUOTA),
        ("corpetto-manica", CORPETTO_MANICA),
        ("abito", ABITO),
        ("corpetto-manica-lunga", CORPETTO_MANICA_LUNGA),
        ("pantaloni", PANTALONI),
        ("tuta", TUTA),
        ("abito-lungo", ABITO_LUNGO),
        ("abito-monospalla", ABITO_MONOSPALLA),
    ] {
        for size in (38..=54).step_by(2) {
            let [off, on] = [false, true].map(|touch| {
                fall_with(touch, json, size, FabricPreset::Tela)
                    .map(|r| (r.stopped_at, r.given_up, r.crossed))
            });
            println!("{what} {size}: (rest at, given up, pairs that cross) off {off:?}, on {on:?}");
        }
    }
}

#[test]
fn skirt_38() {
    case("gonna-piega", GONNA_PIEGA, 38, SKIRT, None);
}

#[test]
fn skirt_44() {
    case("gonna-piega", GONNA_PIEGA, 44, SKIRT, None);
}

#[test]
fn skirt_54() {
    case("gonna-piega", GONNA_PIEGA, 54, SKIRT, None);
}

#[test]
fn bodice_38() {
    case(
        "corpetto-piega",
        CORPETTO_PIEGA,
        38,
        NOTHING,
        Some(BODICE_REST_STEPS),
    );
}

#[test]
fn bodice_44() {
    case(
        "corpetto-piega",
        CORPETTO_PIEGA,
        44,
        NOTHING,
        Some(BODICE_REST_STEPS),
    );
}

/// The size that did not come to rest at M4-T19 (390.3 mm/s at the limit of 20 s): the
/// bottom of its armholes is posed in the armpits, where at 54 the field leaves the cloth no
/// room, and one pass of the skin a substep threw it from one wall to the other for ever.
/// With the two passes of `mou_sim::cpu::SKIN_PASSES` it rests like the others
/// (`docs/plans/M4-note.md`, "Corpetto 54: perché non si ferma").
#[test]
fn bodice_54() {
    case(
        "corpetto-piega",
        CORPETTO_PIEGA,
        54,
        NOTHING,
        Some(BODICE_REST_STEPS),
    );
}

#[test]
fn bodice_rests_at_40() {
    bodice_rests(40, BODICE_REST_STEPS);
}

#[test]
fn bodice_rests_at_42() {
    bodice_rests(42, BODICE_REST_STEPS);
}

/// 536 steps: a vertex a side at (±159, 1178, 7) wedged in a crease of 72°.
#[test]
fn bodice_rests_at_46() {
    bodice_rests(46, BODICE_WEDGED_STEPS);
}

#[test]
fn bodice_rests_at_48() {
    bodice_rests(48, BODICE_REST_STEPS);
}

#[test]
fn bodice_rests_at_50() {
    bodice_rests(50, BODICE_REST_STEPS);
}

/// 1,000 steps: the bottom of the armhole, one vertex a side at (±183, 1163, −21), wedged
/// in a crease of 110° for 16 s.
#[test]
fn bodice_rests_at_52() {
    bodice_rests(52, BODICE_WEDGED_STEPS);
}

#[test]
fn wheel_38() {
    case("gonna-ruota", GONNA_RUOTA, 38, WHEEL, None);
}

#[test]
fn wheel_44() {
    case("gonna-ruota", GONNA_RUOTA, 44, WHEEL, None);
}

#[test]
fn wheel_54() {
    case("gonna-ruota", GONNA_RUOTA, 54, WHEEL, None);
}

#[test]
fn sleeve_38() {
    case("corpetto-manica", CORPETTO_MANICA, 38, SLEEVE, None);
}

#[test]
fn sleeve_44() {
    case("corpetto-manica", CORPETTO_MANICA, 44, SLEEVE, None);
}

#[test]
fn sleeve_54() {
    case("corpetto-manica", CORPETTO_MANICA, 54, SLEEVE, None);
}

/// Posed across itself at the armpit (AC-T14): its contact starts
/// `DRAPE_TOUCH_DELAY` steps late (AC-T07), or it would hold what is crossed. In the three
/// fabrics that were measured, at rest and with nothing crossed.
#[test]
fn a_sleeve_posed_across_itself_comes_apart() {
    for size in [48, 50, 52, 54] {
        for fabric in [FabricPreset::Tela, FabricPreset::Seta, FabricPreset::Jersey] {
            let rest = match fall(CORPETTO_MANICA, size, fabric) {
                Ok(rest) => rest,
                Err(e) if e == "no GPU" => return,
                Err(e) => panic!("corpetto-manica {size}, {fabric:?}: {e}"),
            };
            println!(
                "corpetto-manica {size}, {fabric:?}: {} pairs cross, rest at {:?}",
                rest.crossed, rest.stopped_at
            );
            assert!(
                !rest.given_up,
                "corpetto-manica {size}, {fabric:?}: no rest"
            );
            assert_eq!(rest.crossed, 0, "corpetto-manica {size}, {fabric:?}");
        }
    }
}

/// The legs at the crotch (2026-12-23). Under the crotch the working surface of each leg is
/// 1.5 mm from the middle of the body from size 48 up, and the pose set the two inseams off
/// through each other; from 50 up the front also started across itself in the fold of the
/// groin, so the contact waited (`DRAPE_TOUCH_DELAY`) while the two backs went through each
/// other. At rest the cloth crossed itself in 40 pairs of triangles at 48 and in 7 at 50
/// and 54. `mou_sim::place` now starts no vertex across the middle of the body and no
/// piece across itself: nothing crossed in the pose, nothing at rest, and at rest by
/// itself.
#[test]
fn the_legs_do_not_cross_at_the_crotch() {
    warnings();
    for (what, json, size) in [
        ("pantaloni", PANTALONI, 48),
        ("tuta", TUTA, 50),
        ("tuta", TUTA, 54),
    ] {
        let Some(gpu) = gpu_or_skip() else {
            return;
        };
        // The pose, before a step.
        let mut app = app_sized(gpu, json, PhysicalSize::new(128, 128), size);
        app.engine_mut().submit(Command::SetWorn { on: true });
        app.engine_mut().settle();
        let scene = app.engine().scene();
        let garment = scene.drape.garment().expect("the garment worn");
        let pose: Vec<Vec3> = garment
            .positions
            .iter()
            .map(|p| Vec3::new(p[0], p[1], p[2]))
            .collect();
        assert_eq!(crossed(garment, &pose), 0, "{what} {size}: the pose");
        assert!(!scene.drape.pose_crosses(), "{what} {size}");
        // A leg in its half of the body: every vertex of a piece on the side of its piece.
        for piece in garment.vertex_base.windows(2) {
            let of = &pose[piece[0] as usize..piece[1] as usize];
            let (low, high) = of
                .iter()
                .fold((f32::MAX, f32::MIN), |m, p| (m.0.min(p.x), m.1.max(p.x)));
            // The seam of the centre is on the middle to the rounding of the mirror.
            assert!(
                low >= -ON_THE_MIDDLE_MM
                    || high <= ON_THE_MIDDLE_MM
                    || (low < -50.0 && high > 50.0),
                "{what} {size}: a piece of one side from x = {low} to x = {high}"
            );
        }
        let rest = fall(json, size, FabricPreset::Tela).expect("a fall");
        println!(
            "{what} {size}: {} pairs cross, rest at {:?}",
            rest.crossed, rest.stopped_at
        );
        assert!(!rest.given_up, "{what} {size}: no rest");
        assert_eq!(rest.crossed, 0, "{what} {size}");
    }
}

#[test]
fn dress_38() {
    case("abito", ABITO, 38, NOTHING, None);
}

#[test]
fn dress_44() {
    case("abito", ABITO, 44, NOTHING, None);
}

#[test]
fn dress_54() {
    case("abito", ABITO, 54, NOTHING, None);
}

/// Criterion 3 of the milestone (M4-T29): the dress at 44 from "Addosso" to rest in 5 s. Said
/// in solver steps of 1/60 s, not in time: 5 s of real time make `5 * 60 * DRAPE_SPEED`
/// simulated steps at the speed of the product, so the test does not depend on the clock of
/// the machine and follows the speed when it changes. The build and the first frame are in
/// the bench `real/drape_rest_abito_44`, not here.
#[test]
fn dress_44_rests_within_five_seconds() {
    let steps = (5.0 * 60.0 * mou_core::DRAPE_SPEED) as u32;
    case("abito", ABITO, 44, NOTHING, Some(steps));
}

/// M2 of the review of stage C: the dress and the sleeved bodice in Seta and Jersey at 38 and
/// 54, with the thresholds of Tela. The sleeve keeps its cord rule.
macro_rules! in_fabric {
    ($($name:ident: $fabric:ident, $what:literal, $json:ident, $size:literal, $also:ident;)*) => {
        $(
            #[test]
            fn $name() {
                case_in(FabricPreset::$fabric, $what, $json, $size, $also, None);
            }
        )*
    };
}

in_fabric! {
    dress_silk_38: Seta, "abito", ABITO, 38, NOTHING;
    dress_silk_54: Seta, "abito", ABITO, 54, NOTHING;
    dress_jersey_38: Jersey, "abito", ABITO, 38, NOTHING;
    dress_jersey_54: Jersey, "abito", ABITO, 54, NOTHING;
    sleeve_silk_38: Seta, "corpetto-manica", CORPETTO_MANICA, 38, SLEEVE;
    sleeve_silk_54: Seta, "corpetto-manica", CORPETTO_MANICA, 54, SLEEVE;
    sleeve_jersey_38: Jersey, "corpetto-manica", CORPETTO_MANICA, 38, SLEEVE;
    sleeve_jersey_54: Jersey, "corpetto-manica", CORPETTO_MANICA, 54, SLEEVE;
}

/// The pairs that cross at `pos`, each with the pieces of its two triangles and the middle
/// of the two, mm.
fn crossed_where(garment: &Garment, pos: &[Vec3]) -> Vec<([u32; 2], [usize; 2], Vec3)> {
    let at: Vec<[f32; 4]> = pos.iter().map(|p| p.extend(0.0).to_array()).collect();
    let mut weld = Vec::new();
    weld_classes(garment.vertex_count(), &garment.links, &mut weld);
    let mut work = CrossWork::new();
    let mut out = Vec::new();
    let piece = |t: u32| {
        garment
            .triangle_base
            .windows(2)
            .position(|w| (w[0]..w[1]).contains(&t))
            .unwrap_or(usize::MAX)
    };
    let middle = |t: u32| {
        (0..3)
            .map(|k| pos[garment.indices[3 * t as usize + k] as usize])
            .sum::<Vec3>()
            / 3.0
    };
    mou_sim::cross::crossings_each(&at, &garment.indices, &weld, &mut work, |t, u| {
        out.push(([t, u], [piece(t), piece(u)], (middle(t) + middle(u)) / 2.0));
    });
    out.sort_by_key(|c| c.0);
    out
}

/// How near the middle of the body the left half comes, level by level from 120 mm under
/// the crotch to 30 above it: the skin, the surface under the ease, the working surface,
/// and the pose of the first piece.
fn said_of_the_middle(body: &mou_core::scene::body::BodyScene, garment: &Garment, pose: &[Vec3]) {
    let crotch = body.landmark(mou_core::refs::LandmarkKey::Crotch);
    println!("  crotch at {crotch:.1}, ease {} mm", body.ease_mm());
    let (skin, base, work) = (
        body.skin_positions(),
        body.base_positions(),
        body.positions(),
    );
    for band in -12_i16..=2 {
        let low = crotch.y + 10.0 * f32::from(band);
        let nearest = |of: &[glam::Vec3A]| {
            skin.iter()
                .zip(of)
                .filter(|(s, _)| s.x > 0.0 && (low..low + 10.0).contains(&s.y))
                .map(|(_, p)| p.x)
                .fold(f32::MAX, f32::min)
        };
        let posed = pose
            .iter()
            .take(garment.vertex_base[1] as usize)
            .filter(|p| (low..low + 10.0).contains(&p.y))
            .map(|p| p.x)
            .fold((f32::MAX, f32::MIN), |m, x| (m.0.min(x), m.1.max(x)));
        println!(
            "  y {low:.0}…: least x of the left half: skin {:.2}, under the ease {:.2}, working \
             {:.2}; piece 0 posed x from {:.2} to {:.2}",
            nearest(skin),
            nearest(base),
            nearest(work),
            posed.0,
            posed.1
        );
    }
}

/// The seam pairs within 40 mm of `near`, and the corners of the two triangles of `pair`:
/// where they were posed and where they are.
fn said_near(garment: &Garment, pos: &[Vec3], pair: [u32; 2], near: Vec3) {
    let posed = |v: u32| garment.positions[v as usize];
    for link in &garment.links {
        let (a, b) = (pos[link.a as usize], pos[link.b as usize]);
        if a.distance(near) < 40.0 && link.rest1 == 0.0 {
            println!(
                "  link {}–{} rest0 {:.1}: pose {:.1?} {:.1?}, now {a:.1} {b:.1}",
                link.a,
                link.b,
                link.rest0,
                &posed(link.a)[..3],
                &posed(link.b)[..3]
            );
        }
    }
    for t in pair {
        for k in 0..3 {
            let v = garment.indices[3 * t as usize + k];
            println!(
                "  triangle {t} vertex {v}: pose {:.1?}, now {:.1}",
                &posed(v)[..3],
                pos[v as usize]
            );
        }
    }
}

/// When the pairs that cross are born in a fall of the product and who holds them: one step a
/// frame, the pairs counted after every step, each change printed with the pieces and the
/// place. `MOU_ONLY="pantaloni 48"` chooses the garment and the size, `MOU_TOUCH=0` falls
/// without the contact, `MOU_STEPS` is how long (600).
#[test]
#[ignore = "a measure that prints: the pairs that cross at every step of a fall"]
fn the_pairs_that_cross_step_by_step() {
    warnings();
    let only = std::env::var("MOU_ONLY").unwrap_or_else(|_| "pantaloni 48".to_owned());
    let touch = std::env::var("MOU_TOUCH").as_deref() != Ok("0");
    let steps: u32 = std::env::var("MOU_STEPS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(600);
    let detail = std::env::var("MOU_DETAIL").as_deref() == Ok("1");
    let (what, size) = only.split_once(' ').expect("a garment and a size");
    let size: u32 = size.parse().expect("a size");
    let json = match what {
        "pantaloni" => PANTALONI,
        "tuta" => TUTA,
        "abito" => ABITO,
        "corpetto-manica" => CORPETTO_MANICA,
        other => panic!("no garment {other}"),
    };
    let Some(gpu) = gpu_or_skip() else {
        return;
    };
    let mut app = app_sized(gpu, json, PhysicalSize::new(128, 128), size);
    app.set_drape_speed(1.0);
    app.set_drape_touch(touch);
    let mut clock = Clock(0.0);
    app.engine_mut().submit(Command::SetWorn { on: true });
    let mut last: Vec<[u32; 2]> = Vec::new();
    let mut before: Option<Vec<Vec3>> = None;
    let mut posed = false;
    for frame in 0..steps + 200 {
        clock.frame(&mut app);
        let scene = app.engine().scene();
        let Some(garment) = scene.drape.garment() else {
            continue;
        };
        if app.cloth().is_none_or(|c| c.vertex_count() == 0) {
            continue;
        }
        if !posed {
            posed = true;
            let pose: Vec<Vec3> = garment
                .positions
                .iter()
                .map(|p| Vec3::new(p[0], p[1], p[2]))
                .collect();
            let found = crossed_where(garment, &pose);
            println!(
                "{what} {size}: the pose crosses in {} pairs (pose_crosses {}), {} pieces",
                found.len(),
                scene.drape.pose_crosses(),
                garment.triangle_base.len() - 1
            );
            for (pair, pieces, at) in &found {
                println!("  pose {pair:?} pieces {pieces:?} at {at:.0}");
            }
            if detail {
                said_of_the_middle(&scene.body, garment, &pose);
            }
        }
        let pos = positions(&app);
        if pos.len() != garment.vertex_count() {
            continue;
        }
        let (step, rest) = app.cloth_steps();
        let speed = before.as_ref().map_or(0.0, |b| {
            pos.iter()
                .zip(b)
                .map(|(p, q)| p.distance(*q) * 60.0)
                .fold(0.0_f32, f32::max)
        });
        let found = crossed_where(garment, &pos);
        let now: Vec<[u32; 2]> = found.iter().map(|c| c.0).collect();
        if let Some(first) = found.first().filter(|_| detail && step <= 3) {
            said_near(garment, &pos, first.0, first.2);
        }
        if now != last || step % 50 == 0 {
            let born: Vec<_> = found.iter().filter(|c| !last.contains(&c.0)).collect();
            let gone = last.iter().filter(|p| !now.contains(p)).count();
            println!(
                "frame {frame} step {step} rest {rest:?}: {} pairs (+{} −{gone}), fastest {speed:.1} mm/s",
                now.len(),
                born.len()
            );
            for (pair, pieces, at) in born.iter().take(12) {
                println!("  + {pair:?} pieces {pieces:?} at {at:.0}");
            }
        }
        last = now;
        before = Some(pos);
        if app.engine().drape_view().state == (DrapeState::Still {}) || step >= steps {
            println!(
                "stopped at step {step}: rest {rest:?}, given up {}, {} pairs",
                app.cloth_given_up(),
                last.len()
            );
            break;
        }
    }
}
