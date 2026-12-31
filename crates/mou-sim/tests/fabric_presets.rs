//! The five fabric presets on the reference solver (M4-T21, D72): the order a dressmaker
//! expects, and none unstable. On the CPU, at the substeps of the product ([`SUBSTEPS`]) and
//! with its soft compression (D79).
//!
//! - overhang: a strip held level by one end sags more in Seta than in Tela, more in Tela
//!   than in Jeans;
//! - bias: a strip cut at 45° gives most in Jersey;
//! - Lana against Tela: on a slope between their two angles of friction Tela slides and Lana
//!   holds;
//! - drape: the test of Cusick (M8, T3), a disc held by its middle, repeats; its numbers and
//!   the published ones are in `docs/plans/M8-tessuti-riconoscibili.md`;
//! - stability: for every preset a hanging strip and a sheet on a ball, 10,000 steps, never a
//!   number that is not one, at rest by D81 at the end.
//!
//! The numbers they measure are printed (`--nocapture`) and copied into
//! `docs/plans/M4-note.md`, "Da T21"; `measure_the_presets` prints them all.

#![allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]

mod cpu_common;
#[allow(dead_code)]
mod mesh_common;

use cpu_common::{Diagonals, Sheet, buffers, buffers_uv, stretch_range, top_speed};
use glam::{DVec2, Vec3, Vec4};
use mesh_common::outline;
use mou_sim::cpu::{
    COMPRESSION_SOFT, Collider, Fabric, NoCollider, PlaneCollider, Settings, SphereCollider, State,
    step,
};
use mou_sim::cross::{CrossWork, crossings};
use mou_sim::fabric::FabricPreset;
use mou_sim::mesh::{
    Diagonals as Cells, GRAIN_UP, MeshInput, MeshWorkspace, STEP_MM, SimMesh, mesh_piece, segments,
};

/// The substeps of the product (D86).
const SUBSTEPS: u32 = 30;
/// D81: at rest when no vertex is faster than this, mm/s, for [`REST_FRAMES`] steps in a row.
const REST_SPEED_MM_S: f32 = 10.0;
const REST_FRAMES: usize = 30;
/// Steps of the long runs (almost three minutes).
const LONG_STEPS: usize = 10_000;

/// The settings of the product (D79, D86), with `damping` 1/s of air.
fn product(damping: f32) -> Settings {
    Settings {
        substeps: SUBSTEPS,
        compression: COMPRESSION_SOFT,
        damping,
        ..Settings::default()
    }
}

/// A strip `squares × 2` squares of 10 mm lying level, held by its first two columns: how far
/// the free end sags, mm, after 15 s. The overhang is `(squares − 1) · 10` mm.
fn overhang(fabric: &Fabric, squares: usize) -> f32 {
    let sheet = Sheet::new(squares, 2, 10.0, Diagonals::Alternate);
    let buffers = buffers(&sheet, &[]);
    let place: Vec<Vec3> = sheet
        .xy
        .iter()
        .map(|p| Vec3::new(p.x as f32, 0.0, p.y as f32))
        .collect();
    let mut state = State::new(&place, &buffers.inv_area);
    for j in 0..=2 {
        state.pin(sheet.index(0, j));
        state.pin(sheet.index(1, j));
    }
    let settings = product(5.0);
    for _ in 0..900 {
        step(&mut state, &buffers.view(), fabric, &settings, &NoCollider);
    }
    assert!(state.is_finite());
    -state.pos[sheet.index(squares, 1)].y
}

/// A strip of 60 × 300 mm at a pitch of 10 mm, its warp at `angle` from the vertical, hung
/// from its top row for 25 s: how much longer it is, mm, and the largest stretch along the
/// warp among its triangles.
fn hang(fabric: &Fabric, angle: f64) -> (f64, f32) {
    let (nx, ny) = (6, 30);
    let sheet = Sheet::new(nx, ny, 10.0, Diagonals::Alternate);
    let buffers = buffers_uv(&sheet.uv_turned(angle), &sheet.tris, &[]);
    let cloth = buffers.view();
    let mut state = State::new(&sheet.upright(), &buffers.inv_area);
    for i in 0..=nx {
        state.pin(sheet.index(i, ny));
    }
    let settings = product(2.0);
    for _ in 0..1500 {
        step(&mut state, &cloth, fabric, &settings, &NoCollider);
    }
    assert!(state.is_finite());
    let length = sheet.row_height(&state, ny) - sheet.row_height(&state, 0);
    let (_, hi) = stretch_range(&state, &cloth);
    (length - ny as f64 * 10.0, hi[1])
}

/// A square of 100 mm laid on a plane tilted by `degrees` and let go for 3 s: how far its
/// middle went down the slope, mm.
fn slide(fabric: &Fabric, degrees: f32) -> f32 {
    let sheet = Sheet::new(5, 5, 20.0, Diagonals::Alternate);
    let buffers = buffers(&sheet, &[]);
    let (s, c) = degrees.to_radians().sin_cos();
    // The plane through the origin, its normal tilted about z; the square on it at the
    // thickness the cloth keeps from a collider.
    let normal = Vec3::new(s, c, 0.0);
    let down = Vec3::new(c, -s, 0.0);
    let across = Vec3::Z;
    let lift = Settings::default().thickness;
    let place: Vec<Vec3> = sheet
        .xy
        .iter()
        .map(|p| down * (p.x as f32 - 50.0) + across * (p.y as f32 - 50.0) + normal * lift)
        .collect();
    let mut state = State::new(&place, &buffers.inv_area);
    let slope = PlaneCollider {
        point: Vec3::ZERO,
        normal,
    };
    let middle = sheet.index(2, 2);
    let start = state.pos[middle].truncate();
    let settings = product(1.0);
    for _ in 0..180 {
        step(&mut state, &buffers.view(), fabric, &settings, &slope);
    }
    assert!(state.is_finite());
    (state.pos[middle].truncate() - start).dot(down)
}

/// How a long run went: the steps it took to come to rest by D81 (or `None`), the fastest
/// vertex over the last [`REST_FRAMES`] steps, and the largest stretch along the warp.
struct Long {
    rest_at: Option<usize>,
    last_top: f32,
    warp: f32,
    finite: bool,
}

/// [`LONG_STEPS`] steps of `state`, checked for numbers every step.
fn run_long<C: Collider>(
    state: &mut State,
    buffers: &mou_sim::cpu::ClothBuffers,
    fabric: &Fabric,
    collider: &C,
) -> Long {
    let cloth = buffers.view();
    let settings = product(1.0);
    let (mut quiet, mut rest_at, mut last_top) = (0, None, 0.0_f32);
    for n in 1..=LONG_STEPS {
        step(state, &cloth, fabric, &settings, collider);
        if !state.is_finite() {
            return Long {
                rest_at,
                last_top: f32::NAN,
                warp: f32::NAN,
                finite: false,
            };
        }
        let top = top_speed(state);
        quiet = if top < REST_SPEED_MM_S { quiet + 1 } else { 0 };
        if quiet == REST_FRAMES && rest_at.is_none() {
            rest_at = Some(n);
        }
        if n > LONG_STEPS - REST_FRAMES {
            last_top = last_top.max(top);
        }
    }
    let (_, hi) = stretch_range(state, &cloth);
    Long {
        rest_at,
        last_top,
        warp: hi[1],
        finite: true,
    }
}

/// A strip 100 × 300 mm at a pitch of 20 mm hung from its top row.
fn long_hang(fabric: &Fabric) -> Long {
    let (nx, ny) = (5, 15);
    let sheet = Sheet::new(nx, ny, 20.0, Diagonals::Same);
    let buffers = buffers(&sheet, &[]);
    let mut state = State::new(&sheet.upright(), &buffers.inv_area);
    for i in 0..=nx {
        state.pin(sheet.index(i, ny));
    }
    run_long(&mut state, &buffers, fabric, &NoCollider)
}

/// A sheet 300 mm square at a pitch of 20 mm let fall on a ball of radius 80 mm from 20 mm
/// above it, a little off its middle so that it does not balance.
fn long_ball(fabric: &Fabric) -> Long {
    let sheet = Sheet::new(15, 15, 20.0, Diagonals::Same);
    let buffers = buffers(&sheet, &[]);
    let place: Vec<Vec3> = sheet
        .lying(100.0)
        .iter()
        .map(|p| Vec3::new(p.x - 140.0, p.y, p.z + 150.0))
        .collect();
    let mut state = State::new(&place, &buffers.inv_area);
    let ball = SphereCollider {
        centre: Vec3::ZERO,
        radius: 80.0,
    };
    run_long(&mut state, &buffers, fabric, &ball)
}

/// Prints every number of the presets: the overhangs, the strips on the grain and on the
/// bias, the slide, the long runs.
#[test]
#[ignore = "a measure: prints a table"]
fn measure_the_presets() {
    println!(
        "preset  sag 20 30 40 50  sag 100  grain mm  bias mm  bias/grain  warp %  slide 22° 25° 29° mm"
    );
    for preset in FabricPreset::ALL {
        let f = preset.fabric();
        let (grain, warp) = hang(&f, 0.0);
        let (bias, _) = hang(&f, std::f64::consts::FRAC_PI_4);
        println!(
            "{preset:?}  {:6.1} {:6.1} {:6.1} {:6.1}  {:7.1}  {grain:8.2}  {bias:7.2}  {:10.2}  {:6.2}  {:.1} {:.1} {:.1}",
            overhang(&f, 3),
            overhang(&f, 4),
            overhang(&f, 5),
            overhang(&f, 6),
            overhang(&f, 11),
            bias / grain,
            100.0 * (warp - 1.0),
            slide(&f, 22.0),
            slide(&f, 25.0),
            slide(&f, 29.0),
        );
    }
    println!("preset  long: hang rest step, last top mm/s, warp %; ball the same");
    for preset in FabricPreset::ALL {
        let f = preset.fabric();
        let h = long_hang(&f);
        let b = long_ball(&f);
        println!(
            "{preset:?}  hang {:?} {:.2} {:.2} {}; ball {:?} {:.2} {:.2} {}",
            h.rest_at,
            h.last_top,
            100.0 * (h.warp - 1.0),
            h.finite,
            b.rest_at,
            b.last_top,
            100.0 * (b.warp - 1.0),
            b.finite,
        );
    }
}

/// The overhang of the order test, in squares of 10 mm: 30 mm held out. Longer, every preset
/// hangs almost straight down (the solver's bending is weak, "Da T05": at 50 mm the sags are
/// 38–50 mm); shorter, the sags are a few millimetres.
const OVERHANG_SQUARES: usize = 4;
/// The least difference of sag between two presets that the order test calls an order, mm:
/// one that shows on a strip 30 mm long.
const SAG_APART_MM: f32 = 3.0;

/// Silk hangs more than calico, calico more than denim (D72, the plan's criterion of T21).
#[test]
fn silk_hangs_more_than_calico_and_calico_more_than_denim() {
    let sag = |p: FabricPreset| overhang(&p.fabric(), OVERHANG_SQUARES);
    let (seta, tela, jeans) = (
        sag(FabricPreset::Seta),
        sag(FabricPreset::Tela),
        sag(FabricPreset::Jeans),
    );
    println!("overhang 30 mm: sag Seta {seta:.1}, Tela {tela:.1}, Jeans {jeans:.1} mm");
    assert!(
        seta > tela + SAG_APART_MM,
        "Seta {seta} against Tela {tela}"
    );
    assert!(
        tela > jeans + SAG_APART_MM,
        "Tela {tela} against Jeans {jeans}"
    );
}

/// Jersey gives most on the bias: a strip cut at 45° stretches more in Jersey than in any
/// other preset, by at least a third.
#[test]
fn jersey_gives_most_on_the_bias() {
    let bias = |p: FabricPreset| hang(&p.fabric(), std::f64::consts::FRAC_PI_4).0;
    let jersey = bias(FabricPreset::Jersey);
    for preset in FabricPreset::ALL {
        if preset == FabricPreset::Jersey {
            continue;
        }
        let other = bias(preset);
        println!("bias, strip 300 mm: Jersey {jersey:.2} mm, {preset:?} {other:.2} mm");
        assert!(
            jersey > 1.3 * other,
            "Jersey {jersey} against {preset:?} {other}"
        );
    }
}

/// Lana is not Tela: on a slope of 25°, between their angles of friction (21.8° for Tela,
/// 28.8° for Lana), a square of Tela slides off and one of Lana stays where it was put.
#[test]
fn wool_stays_on_a_slope_that_calico_slides_down() {
    /// The slope, degrees.
    const SLOPE: f32 = 25.0;
    let tela = slide(&FabricPreset::Tela.fabric(), SLOPE);
    let lana = slide(&FabricPreset::Lana.fabric(), SLOPE);
    println!("slope {SLOPE}°, 3 s: Tela slid {tela:.1} mm, Lana {lana:.2} mm");
    assert!(tela > 100.0, "Tela slid {tela} mm");
    assert!(lana.abs() < 1.0, "Lana slid {lana} mm");
}

/// No preset is unstable: a hanging strip and a sheet on a ball, 10,000 steps each at the
/// substeps of the product, never a number that is not one and at rest by D81 at the end.
#[test]
fn no_preset_is_unstable() {
    for preset in FabricPreset::ALL {
        let f = preset.fabric();
        for (what, long) in [("strip", long_hang(&f)), ("ball", long_ball(&f))] {
            println!(
                "{preset:?} {what}: at rest at step {:?}, the last {REST_FRAMES} steps under \
                 {:.2} mm/s, warp at most {:.2}%",
                long.rest_at,
                long.last_top,
                100.0 * (long.warp - 1.0)
            );
            assert!(long.finite, "{preset:?} {what}: not a number");
            assert!(long.rest_at.is_some(), "{preset:?} {what}: never at rest");
            assert!(
                long.last_top < REST_SPEED_MM_S,
                "{preset:?} {what}: {} mm/s at the end",
                long.last_top
            );
        }
    }
}

// ---------------------------------------------------------------------------------------
// The drape test of Cusick (M8, T3).
// ---------------------------------------------------------------------------------------
//
// A disc of cloth is held between two smaller discs with the same axis and its ring falls;
// a parallel light from above throws its shadow. The drape coefficient is what the shadow
// of the ring covers of the flat ring:
//
//   DC = (shadow - support) / (disc - support),
//
// 1 for a board, near 0 for a cloth that hangs straight down. The sizes are those of the
// usual specimen of Cusick's test, 300 mm on 180 mm, written from memory: to be checked
// with the text of the standard (ISO 9073-9). Every fabric has the same, so that they
// compare.

/// Radius of the specimen, mm.
const DISC_MM: f64 = 150.0;
/// Radius of the two discs that hold it, mm.
const SUPPORT_MM: f64 = 90.0;
/// Side of a pixel of the shadow, mm: the flat ring is 180,000 of them.
const PIXEL_MM: f64 = 0.5;
/// The start is flat but for a noise of this height, mm: a ring perfectly flat has no reason
/// to buckle one way or the other, and would take it from the rounding of the machine.
const NOISE_MM: f32 = 0.05;
/// At rest when no vertex is faster than this, mm/s, for [`REST_FRAMES`] steps: ten times
/// stricter than D81, because the last millimetres of the hem are slow and are the measure.
const DRAPE_REST_MM_S: f32 = 1.0;
/// Steps after which a disc has not come to rest (a minute and a half).
const DRAPE_STEPS: usize = 5_400;
/// Air of the drape test, 1/s, as in [`overhang`].
const DRAPE_DAMPING: f32 = 5.0;

/// The lower disc, on a foot as wide as it is: solid under `y = 0` within `radius` of the
/// `y` axis.
struct Pillar {
    radius: f32,
}

impl Collider for Pillar {
    fn sample(&self, p: Vec3) -> (f32, Vec3) {
        let r = p.x.hypot(p.z);
        let out = if r > 1e-6 {
            Vec3::new(p.x / r, 0.0, p.z / r)
        } else {
            Vec3::X
        };
        // The distance in the half-plane (r, y) from the corner of the profile.
        let (side, top) = (r - self.radius, p.y);
        if side > 0.0 && top > 0.0 {
            let d = side.hypot(top);
            (d, (out * side + Vec3::Y * top) / d)
        } else if side > top {
            (side, out)
        } else {
            (top, Vec3::Y)
        }
    }
}

/// The disc of [`DISC_MM`] round the origin, meshed as a piece of a garment is.
fn disc_mesh(step_mm: f64) -> SimMesh {
    let point = |k: u32| DISC_MM * DVec2::from_angle(-f64::from(k).to_radians());
    let quarters: Vec<Vec<DVec2>> = (0..4)
        .map(|q| (90 * q..90 * (q + 1)).map(point).collect())
        .collect();
    let piece = outline(&quarters);
    let counts: Vec<u32> = piece
        .edges
        .iter()
        .map(|e| segments(e.len_mm, step_mm))
        .collect();
    let input = MeshInput {
        piece: &piece,
        counts: &counts,
        centre: &[],
        grain: GRAIN_UP,
        step_mm,
        diagonals: Cells::Alternate,
    };
    let mut mesh = SimMesh::new();
    mesh_piece(&input, &mut MeshWorkspace::new(), &mut mesh).expect("a disc has a mesh");
    mesh
}

/// The area, mm², of the shadow of `tris` under a light from above, with that of the
/// support: the pixels whose centre is under a triangle or within [`SUPPORT_MM`] of the
/// axis. A union: where the cloth folds over itself it counts once. A centre on a side
/// belongs to both triangles, so that no pixel falls between two of them.
#[allow(clippy::cast_sign_loss, clippy::many_single_char_names)] // nothing negative
fn shadow(pos: &[DVec2], tris: &[u32]) -> f64 {
    let n = (2.0 * (DISC_MM + 10.0) / PIXEL_MM) as usize;
    let centre = |i: usize| (i as f64 + 0.5 - 0.5 * n as f64) * PIXEL_MM;
    let index = |x: f64| ((x / PIXEL_MM + 0.5 * n as f64).max(0.0) as usize).min(n - 1);
    let mut dark: Vec<bool> = (0..n * n)
        .map(|k| DVec2::new(centre(k % n), centre(k / n)).length() <= SUPPORT_MM)
        .collect();
    for t in tris.as_chunks::<3>().0 {
        let [a, b, c] = t.map(|v| pos[v as usize]);
        let (lo, hi) = (a.min(b).min(c), a.max(b).max(c));
        if (b - a).perp_dot(c - a) == 0.0 {
            // Seen on its edge: no shadow.
            continue;
        }
        for j in index(lo.y)..=index(hi.y) {
            for i in index(lo.x)..=index(hi.x) {
                let p = DVec2::new(centre(i), centre(j));
                let side = [(a, b), (b, c), (c, a)].map(|(u, v)| (v - u).perp_dot(p - u));
                if side.iter().all(|&s| s >= 0.0) || side.iter().all(|&s| s <= 0.0) {
                    dark[j * n + i] = true;
                }
            }
        }
    }
    dark.iter().filter(|&&d| d).count() as f64 * PIXEL_MM * PIXEL_MM
}

/// The drape coefficient of the shadow of `pos` against that of the same mesh `flat`: the
/// disc is a polygon, and is compared with itself.
fn drape_coefficient(flat: &[DVec2], pos: &[DVec2], tris: &[u32]) -> f64 {
    let support = std::f64::consts::PI * SUPPORT_MM * SUPPORT_MM;
    (shadow(pos, tris) - support) / (shadow(flat, tris) - support)
}

/// How a disc is draped, besides its fabric.
#[derive(Clone, Copy)]
struct Rig {
    step_mm: f64,
    substeps: u32,
    /// Which noise it starts from: another specimen of the same cloth.
    specimen: u32,
}

impl Rig {
    /// The lattice and the substeps of the product.
    const PRODUCT: Self = Self {
        step_mm: STEP_MM,
        substeps: SUBSTEPS,
        specimen: 0,
    };
}

struct Drape {
    coefficient: f64,
    /// Waves of the hem: how often its radius rises through its mean.
    folds: usize,
    /// Pairs of triangles that cross: the solver runs here without the contact of the cloth
    /// with itself, and a shadow is that of a real cloth only if there are none.
    crossings: u32,
    /// Steps to rest, `None` if never.
    rest_at: Option<usize>,
    state: State,
}

/// The drape test of `fabric`.
fn cusick(fabric: &Fabric, rig: Rig) -> Drape {
    let mesh = disc_mesh(rig.step_mm);
    let tris: Vec<u32> = mesh.triangles.iter().flatten().copied().collect();
    let buffers = buffers_uv(&mesh.fabric, &tris, &[]);
    let settings = Settings {
        substeps: rig.substeps,
        ..product(DRAPE_DAMPING)
    };
    let place: Vec<Vec3> = (0_u32..)
        .zip(&mesh.rest)
        .map(|(v, p)| {
            // Knuth's multiplicative hash: a noise that is the same on every machine.
            let h = (v + 1 + 100_003 * rig.specimen).wrapping_mul(2_654_435_761) >> 16;
            let noise = NOISE_MM * h as f32 / 65_536.0;
            Vec3::new(p.x as f32, settings.thickness + noise, p.y as f32)
        })
        .collect();
    let mut state = State::new(&place, &buffers.inv_area);
    for (v, p) in mesh.rest.iter().enumerate() {
        if p.length() <= SUPPORT_MM {
            state.pin(v);
        }
    }
    // The cloth keeps its thickness from the pillar: with it the edge it bends over has the
    // radius of the support.
    let pillar = Pillar {
        radius: SUPPORT_MM as f32 - settings.thickness,
    };
    let (mut quiet, mut rest_at) = (0, None);
    for n in 1..=DRAPE_STEPS {
        step(&mut state, &buffers.view(), fabric, &settings, &pillar);
        let still = top_speed(&state) < DRAPE_REST_MM_S;
        quiet = if still { quiet + 1 } else { 0 };
        if quiet == REST_FRAMES {
            rest_at = Some(n);
            break;
        }
    }
    assert!(state.is_finite());
    let seen: Vec<DVec2> = state
        .pos
        .iter()
        .map(|p| DVec2::new(f64::from(p.x), f64::from(p.z)))
        .collect();
    let mut hem: Vec<f64> = Vec::new();
    for e in 0..4 {
        let line = mesh.edge(e);
        let radii = line.iter().map(|&v| seen[v as usize].length());
        hem.extend(radii.take(line.len() - 1));
    }
    let mean = hem.iter().sum::<f64>() / hem.len() as f64;
    let folds = (0..hem.len())
        .filter(|&k| hem[k] < mean && hem[(k + 1) % hem.len()] >= mean)
        .count();
    let pos: Vec<[f32; 4]> = state.pos.iter().map(Vec4::to_array).collect();
    Drape {
        coefficient: drape_coefficient(&mesh.rest, &seen, &tris),
        folds,
        crossings: crossings(&pos, &tris, &[], &mut CrossWork::new()).pairs,
        rest_at,
        state,
    }
}

/// One drape per case, four at a time, in the order of the cases.
fn drapes(cases: &[(Fabric, Rig)]) -> Vec<Drape> {
    let mut out = Vec::with_capacity(cases.len());
    for some in cases.chunks(4) {
        std::thread::scope(|s| {
            let runs: Vec<_> = some
                .iter()
                .map(|&(fabric, rig)| s.spawn(move || cusick(&fabric, rig)))
                .collect();
            out.extend(runs.into_iter().map(|r| r.join().expect("a drape")));
        });
    }
    out
}

/// The shadow against areas known in closed form: the flat disc is 1; a ring drawn in to a
/// share `c` of its width covers `((90 + 60c)² − 90²) / (150² − 90²)`, 0 when it hangs
/// straight down; a ring folded back in two covers what its fold does, once.
#[test]
fn the_shadow_is_the_area_of_the_ring() {
    let mesh = disc_mesh(5.0);
    let tris: Vec<u32> = mesh.triangles.iter().flatten().copied().collect();
    let drawn = |to: &dyn Fn(f64) -> f64| {
        let place = |p: &DVec2| {
            let r = p.length();
            if r > SUPPORT_MM { *p * (to(r) / r) } else { *p }
        };
        let pos: Vec<DVec2> = mesh.rest.iter().map(place).collect();
        drape_coefficient(&mesh.rest, &pos, &tris)
    };
    let ring = |hem: f64| {
        (hem * hem - SUPPORT_MM * SUPPORT_MM) / (DISC_MM * DISC_MM - SUPPORT_MM * SUPPORT_MM)
    };
    assert!((drawn(&|r| r) - 1.0).abs() < 1e-12);
    for c in [0.75, 0.5, 0.25, 0.0] {
        let known = ring(SUPPORT_MM + c * (DISC_MM - SUPPORT_MM));
        let got = drawn(&|r| SUPPORT_MM + c * (r - SUPPORT_MM));
        println!("ring drawn in to {c}: {got:.4}, known {known:.4}");
        assert!((got - known).abs() < 0.01, "{c}: {got} against {known}");
    }
    let (known, got) = (ring(120.0), drawn(&|r| 120.0 - (r - 120.0).abs()));
    println!("ring folded in two: {got:.4}, known {known:.4}");
    // The fold falls between two rows of vertices: up to a side of a triangle short.
    assert!(got <= known + 0.01 && got > known - 0.08, "{got}, {known}");
}

/// Several specimens of one cloth: the mean of their coefficients, the least, the largest.
fn spread(drapes: &[Drape]) -> [f64; 3] {
    let all = drapes.iter().map(|d| d.coefficient);
    [
        all.clone().sum::<f64>() / drapes.len() as f64,
        all.clone().fold(f64::MAX, f64::min),
        all.fold(f64::MIN, f64::max),
    ]
}

/// `fabric` in the specimens `from..from + count` on `rig`.
fn specimens(fabric: Fabric, rig: Rig, from: u32, count: u32) -> Vec<(Fabric, Rig)> {
    (from..from + count)
        .map(|specimen| (fabric, Rig { specimen, ..rig }))
        .collect()
}

/// The specimens whose mean is the coefficient of a fabric: one alone moves by up to two
/// points with the number of folds it happens to fall into.
const SPECIMENS: u32 = 5;
/// Two means of [`SPECIMENS`] different specimens are this close, in the coefficient (0.01
/// is one point of the percentage).
const REPEAT: f64 = 0.01;

/// The drape test repeats: the same specimen twice gives the same bytes, five specimens and
/// five others the same coefficient within a point, every one at rest and never through
/// itself.
#[test]
fn the_drape_repeats() {
    for preset in FabricPreset::ALL {
        let mut cases = specimens(preset.fabric(), Rig::PRODUCT, 0, 2 * SPECIMENS);
        cases.push(cases[0]);
        let mut all = drapes(&cases);
        let again = all.pop().expect("the first specimen again");
        assert_eq!(all[0].state.bytes(), again.state.bytes(), "{preset:?}");
        for (k, d) in all.iter().enumerate() {
            assert!(d.rest_at.is_some(), "{preset:?} {k}: never at rest");
            assert_eq!(d.crossings, 0, "{preset:?} {k}: through itself");
        }
        let (one, other) = all.split_at(SPECIMENS as usize);
        let [a, b] = [spread(one)[0], spread(other)[0]];
        println!("{preset:?}: drape {:.2}% and {:.2}%", 100.0 * a, 100.0 * b);
        assert!((a - b).abs() < REPEAT, "{preset:?}: {a} against {b}");
    }
}

/// The least difference of drape between two fabrics next to each other in the order, in
/// points of the percentage: five times what two means of one fabric may differ by
/// ([`REPEAT`]).
const DRAPE_APART: f64 = 5.0;

/// The drape of the presets (D202): in the order Jeans, Tela, Lana, Seta, Jersey, each
/// [`DRAPE_APART`] from the next, and within the published values where there are some. None
/// was found for denim, wool flannel or cotton jersey: Jeans, Lana and Jersey have only
/// their place in the order. The sources, and which were read and which are known only from
/// an abstract, are in `docs/plans/M8-tessuti-riconoscibili.md`, "Misure di T3".
#[test]
fn the_drape_is_that_of_the_literature() {
    let order = [
        FabricPreset::Jeans,
        FabricPreset::Tela,
        FabricPreset::Lana,
        FabricPreset::Seta,
        FabricPreset::Jersey,
    ];
    let drape = order.map(|p| {
        let all = drapes(&specimens(p.fabric(), Rig::PRODUCT, 0, SPECIMENS));
        let dc = 100.0 * spread(&all)[0];
        println!("drape: {p:?} {dc:.1}%");
        dc
    });
    for (k, pair) in drape.windows(2).enumerate() {
        let (one, other) = (order[k], order[k + 1]);
        assert!(
            pair[0] >= pair[1] + DRAPE_APART,
            "{one:?} {} against {other:?} {}",
            pair[0],
            pair[1]
        );
    }
    let [_, tela, _, seta, _] = drape;
    // JTATM 10(3), 2018, table 2: a shirting of 120 g/m² from 31, a heavy cotton of 304 g/m²
    // to 56.1. Tela, 150 g/m², is neither: it has to be between the ends of the two.
    assert!((31.0..=56.1).contains(&tela), "Tela {tela}");
    // Silk georgette 26.9, silk satin 31.8 (abstract only).
    assert!((26.9..=31.8).contains(&seta), "Seta {seta}");
}

/// Prints the drape of every fabric: the specimens of the product's lattice, the lattice
/// against the substeps, and half and twice the bending, the weight and the shear
/// (`docs/plans/M8-tessuti-riconoscibili.md`).
#[test]
#[ignore = "a measure: prints a table"]
fn measure_the_drape() {
    let show = |what: &str, drapes: &[Drape]| {
        let [mean, lo, hi] = spread(drapes).map(|c| 100.0 * c);
        let folds: Vec<usize> = drapes.iter().map(|d| d.folds).collect();
        let crossed: u32 = drapes.iter().map(|d| d.crossings).sum();
        // `None` if one never came to rest.
        let rest = drapes
            .iter()
            .map(|d| d.rest_at)
            .collect::<Option<Vec<_>>>()
            .and_then(|all| all.into_iter().max());
        println!(
            "{what}: {mean:.2}% ({lo:.2} to {hi:.2}), folds {folds:?}, crossings {crossed}, \
             rest within {rest:?}"
        );
    };
    let rig = Rig::PRODUCT;
    for preset in FabricPreset::ALL {
        let f = preset.fabric();
        let all = drapes(&specimens(f, rig, 0, 10));
        show(&format!("{preset:?} specimens 0 to 4"), &all[..5]);
        show(&format!("{preset:?} specimens 5 to 9"), &all[5..]);
        for step_mm in [15.0, 10.0, 7.5] {
            for substeps in [30, 120] {
                let rig = Rig {
                    step_mm,
                    substeps,
                    ..rig
                };
                let what = format!("{preset:?} lattice {step_mm} mm, {substeps} substeps");
                show(&what, &drapes(&specimens(f, rig, 0, 3)));
            }
        }
        for times in [0.5, 2.0] {
            let (mut bend, mut density, mut bias) = (f, f, f);
            bend.bend *= times;
            density.density *= times;
            bias.bias *= times;
            for (what, f) in [("bend", bend), ("density", density), ("bias", bias)] {
                let what = format!("{preset:?} {what} x{times}");
                show(&what, &drapes(&specimens(f, rig, 0, 5)));
            }
        }
    }
}

/// A thread pushed shorter pushes back with the load that buckles the cloth in the shortest
/// wave of the lattice, `4π²·B/λ²`, where the soft thread of D79 would push back with less; with
/// more where that is more; never stiffer than pulled; and pulled, or with the soft compression
/// off, as it was. The force of a thread per unit of width is its strain over its compliance,
/// here in the units of [`Uniforms`]: `ρ/dt²` times the stiffness.
///
/// Not every thread: a fabric that would be crushed by less than a twentieth before that load
/// is reached is left to the soft thread (silk, alone of the five), and so is every fabric where
/// the garment asks for it (one with a flounce).
#[test]
fn a_crushed_thread_pushes_back_with_the_load_that_buckles_it() {
    use mou_sim::cpu::{BUCKLE_LEAST, BUCKLE_MM2, BUCKLE_WAVE_MM, Uniforms, crushed, folds};
    use std::f32::consts::PI;
    let wave = BUCKLE_WAVE_MM * BUCKLE_WAVE_MM / (4.0 * PI * PI);
    assert!(
        (BUCKLE_MM2 - wave).abs() < 1e-3,
        "{BUCKLE_MM2} against {wave}"
    );
    let soft = Settings {
        compression: COMPRESSION_SOFT,
        ..Settings::default()
    };
    let alone = Settings {
        buckle: false,
        ..soft
    };
    let mut folding = Vec::new();
    for preset in FabricPreset::ALL {
        let fabric = preset.fabric();
        let u = Uniforms::new(&fabric, &soft);
        let off = Uniforms::new(&fabric, &Settings::default());
        // The load of Euler over the stiffness of the thread: the strain at which the soft
        // thread of D79 pushes back as much is a thousand times that.
        let euler = 4.0 * PI * PI * fabric.bend / (BUCKLE_WAVE_MM * BUCKLE_WAVE_MM);
        let most = euler / (COMPRESSION_SOFT * fabric.weft.min(fabric.warp));
        assert_eq!(
            folds(&fabric, COMPRESSION_SOFT),
            most >= BUCKLE_LEAST,
            "{preset:?}: {most}"
        );
        if folds(&fabric, COMPRESSION_SOFT) {
            folding.push(preset);
        }
        for (alpha, k) in [(u.alpha_weft, fabric.weft), (u.alpha_warp, fabric.warp)] {
            for strain in [1e-6, 0.01, 0.05, 0.1, 0.2, 0.3, 0.5] {
                // In units of the stiffness: 1 is the thread pulled.
                let force = |compliance: f32| strain * alpha / compliance;
                assert_eq!(crushed(alpha, strain, &u), alpha, "{preset:?}: pulled");
                assert_eq!(crushed(alpha, -strain, &off), alpha, "{preset:?}: off");
                let folded = if folds(&fabric, COMPRESSION_SOFT) {
                    1.0
                } else {
                    0.0
                };
                let cases = [(&soft, folded), (&alone, 0.0)];
                for (settings, share) in cases {
                    let u = Uniforms::new(&fabric, settings);
                    let (yields, meets) =
                        (share * euler / k, share * euler / (COMPRESSION_SOFT * k));
                    let pushed = force(crushed(alpha, -strain, &u));
                    let want = if strain < yields {
                        strain
                    } else if strain < meets {
                        yields
                    } else {
                        COMPRESSION_SOFT * strain
                    };
                    assert!(
                        (pushed - want).abs() <= 1e-4 * want,
                        "{preset:?} at {share} crushed by {strain}: {pushed} against {want}"
                    );
                }
            }
        }
        println!("{preset:?}: crushed by {most:.3} before it folds");
    }
    let all = FabricPreset::ALL
        .into_iter()
        .filter(|p| *p != FabricPreset::Seta);
    assert!(all.eq(folding), "every fabric but silk");
}
