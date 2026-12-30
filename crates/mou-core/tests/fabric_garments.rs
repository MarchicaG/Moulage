//! The real garments in every fabric preset (M4-T21, D72), on the reference solver on the CPU
//! with the field of the product: `gonna-ruota` and `corpetto-manica` at size 44, worn as the
//! scene packs them (15 mm, loops and weight, D83), stepped as the product steps them
//! ([`DRAPE_SUBSTEPS`] substeps, seams once, soft compression, growth and ramp in
//! [`DRAPE_GROW_S`]) with the numbers of the preset. Each case says at rest:
//!
//! - at rest by D81 (no vertex over 10 mm/s for 30 frames after the growth) within the limit
//!   of D94c, 20 s after the growth;
//! - every seam pair within 1 mm;
//! - no vertex nearer than 0.5 mm to the true skin (the BVH of the body, not the field, D91);
//! - nothing that is not a number;
//! - for Tela only, the warp of every piece at most 2% longer (rule 6 of D82); for the other
//!   presets the number is printed, not held: Jersey is meant to give.
//!
//! The thresholds are those of `drape_golden.rs`; they are not moved for a preset (the rule
//! of M4-T21: a preset that does not hold is brought nearer to Tela, or falls back to it).
//! Each case prints a line; the numbers are in `docs/plans/M4-note.md`, "Da T21".
//!
//! ```text
//! cargo test -p mou-core --release --test fabric_garments -- --nocapture
//! ```
#![cfg(not(target_arch = "wasm32"))]
#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]

#[allow(dead_code)]
#[path = "common/sim_garment.rs"]
mod sim_garment;

use std::time::Instant;

use glam::{Vec3, Vec3A};
use mou_core::scene::drape::{DRAPE_GROW_S, DRAPE_SUBSTEPS};
use mou_core::{Command, FabricPreset};
use mou_mesh::bvh::Bvh;
use mou_mesh::topology::Topology;
use mou_sim::cpu::{COMPRESSION_SOFT, STEP_SECONDS, Settings, step};
use mou_sim::pack::Garment;

const GONNA_RUOTA: &str = include_str!("../../../tests/golden/gonna-ruota/project.json");
const CORPETTO_MANICA: &str = include_str!("../../../tests/golden/corpetto-manica/project.json");

/// Criterion 2: no seam pair wider open than this at rest, mm.
const PAIR_MAX_MM: f32 = 1.0;
/// Criterion 2 (N1 of D91): the nearest a vertex may be to the true skin, mm.
const SKIN_MM: f32 = 0.5;
/// Rule 6 of D82, held for Tela only: the warp of a piece at most this much longer.
const WARP_MAX: f32 = 0.02;
/// D81: at rest when no vertex is faster than this, mm/s, for [`REST_FRAMES`] frames in a
/// row after the growth.
const REST_SPEED_MM_S: f32 = 10.0;
const REST_FRAMES: u32 = 30;
/// The limit of D94c: 20 s after the growth.
const FRAMES: u32 = 1290;
/// How far from the skin a vertex is looked for, mm; farther is not near.
const REACH_MM: f32 = 30.0;

/// The settings of frame `frame` (from 1) of a fall: those of the product (`app.rs`).
fn settings(frame: u32) -> Settings {
    let grown = (frame as f32 * STEP_SECONDS / DRAPE_GROW_S).min(1.0);
    Settings {
        substeps: DRAPE_SUBSTEPS,
        growth: grown,
        ramp: grown,
        compression: COMPRESSION_SOFT,
        ..Settings::default()
    }
}

/// The true skin: the mesh of the body and its BVH.
struct Skin<'a> {
    topo: &'a Topology,
    pos: &'a [Vec3A],
    normals: &'a [Vec3A],
    bvh: Bvh,
}

impl Skin<'_> {
    /// Signed distance of `p` from the skin, mm (negative inside), the side from the normal
    /// interpolated at the nearest point; `None` past [`REACH_MM`].
    fn signed(&self, p: Vec3) -> Option<f32> {
        let at = Vec3A::from(p);
        let hit = self
            .bvh
            .closest_point(self.topo, self.pos, at, REACH_MM, |_| true)?;
        let [a, b, c] = self.topo.face_vertices(hit.point.face);
        let [w0, w1, w2] = hit.point.barycentric();
        let normal = self.normals[a.0 as usize] * w0
            + self.normals[b.0 as usize] * w1
            + self.normals[c.0 as usize] * w2;
        let inside = (at - hit.position).dot(normal) < 0.0;
        Some(if inside { -hit.dist } else { hit.dist })
    }
}

/// The warp of the piece the most stretched, as a fraction over 1: the mean over its area of
/// the length of the image of the warp (rule 6 of D82, as `drape_golden.rs` reads it).
fn warp_max(garment: &Garment, pos: &[Vec3]) -> f32 {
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

/// What a fall measures.
struct Fall {
    rest_s: Option<f32>,
    pair_max: f32,
    skin_min: f32,
    near: usize,
    warp: f32,
    finite: bool,
    ms_per_step: f64,
}

/// `json` at size 44 in `preset`, from the pose to rest or to the limit of D94c.
fn fall(json: &str, preset: FabricPreset) -> Fall {
    let mut engine = sim_garment::garment(json, 44);
    engine.submit(Command::SetWorn { on: true });
    engine.settle();
    let scene = engine.scene();
    let garment = scene.drape.garment().expect("the garment worn");
    let field = scene.drape.field().expect("the field of the product");
    let pairs = scene.drape.sewing().pairs;
    let cloth = garment.cloth();
    let mut state = garment.state();
    let fabric = preset.fabric();
    let (mut quiet, mut rest_at) = (0, None);
    let started = Instant::now();
    let mut frames = 0;
    for frame in 1..=FRAMES {
        step(&mut state, &cloth, &fabric, &settings(frame), field);
        frames = frame;
        if !state.is_finite() {
            break;
        }
        let top = state
            .vel
            .iter()
            .map(|v| v.truncate().length())
            .fold(0.0, f32::max);
        let grown = frame as f32 * STEP_SECONDS >= DRAPE_GROW_S;
        quiet = if grown && top < REST_SPEED_MM_S {
            quiet + 1
        } else {
            0
        };
        if quiet == REST_FRAMES {
            rest_at = Some(frame);
            break;
        }
    }
    let ms_per_step = started.elapsed().as_secs_f64() * 1000.0 / f64::from(frames);
    let pos: Vec<Vec3> = state.pos.iter().map(|p| p.truncate()).collect();
    let pair_max = garment
        .links
        .iter()
        .zip(&garment.link_source)
        .filter(|(_, source)| **source < pairs)
        .map(|(l, _)| pos[l.a as usize].distance(pos[l.b as usize]))
        .fold(0.0, f32::max);
    let body = &scene.body;
    let skin = Skin {
        topo: body.topology(),
        pos: body.skin_positions(),
        normals: body.skin_normals(),
        bvh: Bvh::build(body.topology(), body.skin_positions()),
    };
    let (mut skin_min, mut near) = (f32::MAX, 0);
    for p in &pos {
        if let Some(d) = skin.signed(*p) {
            skin_min = skin_min.min(d);
            near += usize::from(d < SKIN_MM);
        }
    }
    Fall {
        rest_s: rest_at.map(|f| f as f32 * STEP_SECONDS),
        pair_max,
        skin_min,
        near,
        warp: warp_max(garment, &pos),
        finite: pos.iter().all(|p| p.is_finite()),
        ms_per_step,
    }
}

/// One garment in one preset: the line, then the criteria.
fn case(what: &str, json: &str, preset: FabricPreset) {
    let f = fall(json, preset);
    println!(
        "{what} 44 {preset:?}: rest {}, pairs ≤ {:.3} mm, skin ≥ {:.2} mm ({} under {SKIN_MM} \
         mm), warp {:+.2}%, {:.1} ms a step",
        f.rest_s
            .map_or_else(|| "never".to_owned(), |s| format!("at {s:.2} s")),
        f.pair_max,
        f.skin_min,
        f.near,
        100.0 * f.warp,
        f.ms_per_step,
    );
    assert!(f.finite, "{what} {preset:?}: not a number");
    assert!(f.rest_s.is_some(), "{what} {preset:?}: never at rest");
    assert!(
        f.pair_max <= PAIR_MAX_MM,
        "{what} {preset:?}: a pair {} mm apart",
        f.pair_max
    );
    assert_eq!(
        f.near, 0,
        "{what} {preset:?}: vertices nearer than {SKIN_MM} mm to the skin (nearest {})",
        f.skin_min
    );
    if preset == FabricPreset::Tela {
        assert!(f.warp <= WARP_MAX, "{what} Tela: warp {}", f.warp);
    }
}

#[test]
fn wheel_skirt_in_tela() {
    case("gonna-ruota", GONNA_RUOTA, FabricPreset::Tela);
}

#[test]
fn wheel_skirt_in_jeans() {
    case("gonna-ruota", GONNA_RUOTA, FabricPreset::Jeans);
}

#[test]
fn wheel_skirt_in_seta() {
    case("gonna-ruota", GONNA_RUOTA, FabricPreset::Seta);
}

#[test]
fn wheel_skirt_in_jersey() {
    case("gonna-ruota", GONNA_RUOTA, FabricPreset::Jersey);
}

#[test]
fn wheel_skirt_in_lana() {
    case("gonna-ruota", GONNA_RUOTA, FabricPreset::Lana);
}

#[test]
fn sleeved_bodice_in_tela() {
    case("corpetto-manica", CORPETTO_MANICA, FabricPreset::Tela);
}

#[test]
fn sleeved_bodice_in_jeans() {
    case("corpetto-manica", CORPETTO_MANICA, FabricPreset::Jeans);
}

#[test]
fn sleeved_bodice_in_seta() {
    case("corpetto-manica", CORPETTO_MANICA, FabricPreset::Seta);
}

#[test]
fn sleeved_bodice_in_jersey() {
    case("corpetto-manica", CORPETTO_MANICA, FabricPreset::Jersey);
}

#[test]
fn sleeved_bodice_in_lana() {
    case("corpetto-manica", CORPETTO_MANICA, FabricPreset::Lana);
}
