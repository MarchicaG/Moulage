//! What holds for the reference solver on any mesh and any motion (M4-T05): the constraints
//! are inner forces (they do not move the centre of mass), a rigid motion is no strain, and
//! nothing ever turns into NaN.

#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::float_cmp
)]

mod cpu_common;

use cpu_common::{Diagonals, Sheet, buffers};
use glam::{DVec2, DVec3, Quat, Vec3};
use mou_sim::cpu::{
    ClothBuffers, Fabric, Link, NoCollider, Settings, State, StrainScheme, Uniforms, step,
    stretch_of, weld_speeds,
};
use proptest::prelude::*;

/// A sheet with its inner points moved, each by its own fraction of `amount` mm.
fn sheet_of(nx: usize, ny: usize, same: bool, moves: &[(f64, f64)], amount: f64) -> Sheet {
    let diagonals = if same {
        Diagonals::Same
    } else {
        Diagonals::Alternate
    };
    let mut sheet = Sheet::new(nx, ny, 10.0, diagonals);
    for v in 0..sheet.vertex_count() {
        if !sheet.on_rim(v) {
            let (dx, dy) = moves[v % moves.len()];
            sheet.xy[v] += DVec2::new(dx, dy) * amount;
        }
    }
    sheet
}

/// Two links across the sheet, so that the pass of the links is in the motion too.
fn links_of(sheet: &Sheet) -> [Link; 2] {
    let far = sheet.vertex_count() as u32 - 1;
    [
        Link {
            a: 0,
            b: far,
            rest0: 20.0,
            rest1: 5.0,
        },
        Link {
            a: sheet.nx as u32,
            b: far - sheet.nx as u32,
            rest0: 20.0,
            rest1: 5.0,
        },
    ]
}

fn scheme_of(jacobi: bool) -> StrainScheme {
    if jacobi {
        StrainScheme::Jacobi
    } else {
        StrainScheme::Colored
    }
}

/// Mass-weighted sums in `f64`: total momentum (in units of area × mm/s, the density being
/// the same everywhere) and the sum of the sizes of the momenta.
fn momentum(state: &State, buffers: &ClothBuffers) -> (DVec3, f64) {
    let mut total = DVec3::ZERO;
    let mut size = 0.0;
    for (v, w) in state.vel.iter().zip(&buffers.inv_area) {
        let p = v.truncate().as_dvec3() / f64::from(*w);
        total += p;
        size += p.length();
    }
    (total, size)
}

fn motion() -> impl Strategy<Value = Vec<(f32, f32, f32)>> {
    proptest::collection::vec((-1.0_f32..1.0, -1.0_f32..1.0, -1.0_f32..1.0), 49)
}

fn moves() -> impl Strategy<Value = Vec<(f64, f64)>> {
    proptest::collection::vec((-1.0_f64..1.0, -1.0_f64..1.0), 16)
}

/// Links between vertices drawn at random: welds, and one in four a cord.
fn random_links(sheet: &Sheet, ends: &[(u32, u32, u8)]) -> Vec<Link> {
    let n = sheet.vertex_count() as u32;
    ends.iter()
        .map(|&(a, shift, kind)| Link {
            a: a % n,
            b: (a % n + 1 + shift % (n - 1)) % n,
            rest0: 5.0,
            rest1: if kind == 0 { 4.0 } else { 0.0 },
        })
        .collect()
}

/// Twice the energy of the motion, in units of area × (mm/s)².
fn energy(state: &State, buffers: &ClothBuffers) -> f64 {
    let speeds = state.vel.iter().zip(&buffers.inv_area);
    speeds
        .map(|(v, w)| v.truncate().as_dvec3().length_squared() / f64::from(*w))
        .sum()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    /// One speed for what is sewn together: whatever the chains, the momentum is kept and the
    /// energy does not grow; the last link of a colour ends with its two ends at one speed;
    /// nothing moves, a cord joins no speed, and nothing happens before the seams are closed.
    #[test]
    fn what_is_sewn_together_has_one_speed(
        nx in 2_usize..6, ny in 2_usize..6, speed in motion(),
        ends in proptest::collection::vec((0_u32..1000, 0_u32..1000, 0_u8..4), 1..20),
    ) {
        /// Of the sum of the sizes of the momenta, and of the energy: a few dozen products in `f32`.
        const SHARE_TOL: f64 = 1.0e-5;
        /// How far two speeds that are one may be, mm/s: of 300, a few roundings.
        const SPEED_TOL: f32 = 1.0e-3;
        let sheet = sheet_of(nx, ny, true, &[(0.0, 0.0)], 0.0);
        let links = random_links(&sheet, &ends);
        let buffers = buffers(&sheet, &links);
        let cloth = buffers.view();
        let mut state = State::new(&sheet.upright(), &buffers.inv_area);
        for (i, v) in state.vel.iter_mut().enumerate() {
            let (x, y, z) = speed[i % speed.len()];
            *v = (Vec3::new(x, y, z) * 300.0).extend(0.0);
        }
        let start = state.clone();

        let closing = Settings { ramp: 0.99, ..Settings::default() };
        weld_speeds(&mut state, &cloth, &Uniforms::new(&Fabric::TELA, &closing));
        prop_assert_eq!(&state.vel, &start.vel, "the seams are not closed yet");

        weld_speeds(&mut state, &cloth, &Uniforms::new(&Fabric::TELA, &Settings::default()));
        prop_assert_eq!(&state.pos, &start.pos);
        let ((before, size), (after, _)) = (momentum(&start, &buffers), momentum(&state, &buffers));
        prop_assert!((after - before).length() <= SHARE_TOL * size, "{} {}", before, after);
        let (had, has) = (energy(&start, &buffers), energy(&state, &buffers));
        prop_assert!(has <= had * (1.0 + SHARE_TOL), "{} {}", had, has);

        // The last colour: nobody touched its links after them.
        let last = cloth.link_colors.len() - 2;
        let range = cloth.link_colors[last] as usize..cloth.link_colors[last + 1] as usize;
        for link in cloth.links[range].iter().filter(|l| l.rest1 == 0.0) {
            let [a, b] = [link.a, link.b].map(|v| state.vel[v as usize]);
            prop_assert!((a - b).length() <= SPEED_TOL, "{} {}", a, b);
        }
        // Who is in no weld keeps its speed, the ends of a cord too.
        for (v, (now, then)) in state.vel.iter().zip(&start.vel).enumerate() {
            let sewn = |l: &&Link| l.rest1 == 0.0 && (l.a as usize == v || l.b as usize == v);
            if !cloth.links.iter().any(|l| sewn(&l)) {
                prop_assert_eq!(now, then);
            }
        }
    }

    /// Without weight, pins, skin or damping the momentum of the sheet is kept, whatever
    /// its strain, bend and velocities: every correction of every pass is an inner force.
    #[test]
    fn the_constraints_keep_the_momentum(
        nx in 2_usize..6, ny in 2_usize..6, same: bool, jacobi: bool,
        moves in moves(), push in motion(), speed in motion(),
    ) {
        /// Of the sum of the sizes of the momenta: `f32` over a few thousand corrections.
        const MOMENTUM_TOL: f64 = 1.0e-4;
        let sheet = sheet_of(nx, ny, same, &moves, 2.5);
        let buffers = buffers(&sheet, &links_of(&sheet));
        // Strained by up to 3 mm a vertex, out of its plane too.
        let place: Vec<Vec3> = sheet
            .upright()
            .iter()
            .enumerate()
            .map(|(i, p)| { let (x, y, z) = push[i % push.len()]; *p + Vec3::new(x, y, z) * 3.0 })
            .collect();
        let mut state = State::new(&place, &buffers.inv_area);
        for (i, v) in state.vel.iter_mut().enumerate() {
            let (x, y, z) = speed[i % speed.len()];
            *v = (Vec3::new(x, y, z) * 300.0).extend(0.0);
        }
        let (before, size) = momentum(&state, &buffers);
        let settings = Settings {
            scheme: scheme_of(jacobi),
            gravity: Vec3::ZERO,
            damping: 0.0,
            ramp: 0.5,
            ..Settings::default()
        };
        for _ in 0..3 {
            step(&mut state, &buffers.view(), &Fabric::TELA, &settings, &NoCollider);
        }
        prop_assert!(state.is_finite());
        let (after, _) = momentum(&state, &buffers);
        prop_assert!(
            (after - before).length() <= MOMENTUM_TOL * size.max(1.0),
            "momentum from {before} to {after} (sizes {size})"
        );
    }

    /// A sheet cut on the paper, turned and moved anywhere within a metre and thrown, flies
    /// as a rigid body: no strain appears and every vertex keeps the velocity it had.
    #[test]
    fn a_rigid_motion_is_no_strain(
        nx in 2_usize..6, ny in 2_usize..6, same: bool, jacobi: bool, moves in moves(),
        axis in (-1.0_f32..1.0, -1.0_f32..1.0, 0.2_f32..1.0), angle in 0.0_f32..6.2,
        at in (-900.0_f32..900.0, -900.0_f32..900.0, -900.0_f32..900.0),
        thrown in (-500.0_f32..500.0, -500.0_f32..500.0, -500.0_f32..500.0),
    ) {
        /// A position a metre from the origin is known to 6e-5 mm: over an edge of 5 mm
        /// that is a strain of 2.4e-5 for each of its two ends.
        const STRAIN_TOL: f32 = 1.0e-4;
        /// The same rounding over a substep of 1/900 s, mm/s, with room for a few of them.
        const SPEED_TOL: f32 = 1.0;
        let sheet = sheet_of(nx, ny, same, &moves, 2.5);
        let buffers = buffers(&sheet, &[]);
        let turn = Quat::from_axis_angle(Vec3::new(axis.0, axis.1, axis.2).normalize(), angle);
        let place: Vec<Vec3> =
            sheet.upright().iter().map(|p| turn * *p + Vec3::new(at.0, at.1, at.2)).collect();
        let thrown = Vec3::new(thrown.0, thrown.1, thrown.2);
        let mut state = State::new(&place, &buffers.inv_area);
        for v in &mut state.vel {
            *v = thrown.extend(0.0);
        }
        let settings = Settings {
            scheme: scheme_of(jacobi),
            gravity: Vec3::ZERO,
            damping: 0.0,
            ..Settings::default()
        };
        for _ in 0..4 {
            step(&mut state, &buffers.view(), &Fabric::TELA, &settings, &NoCollider);
        }
        for t in 0..buffers.tris.len() / 3 {
            let [weft, warp, shear] = stretch_of(&state, &buffers.view(), t);
            prop_assert!(
                (weft - 1.0).abs() < STRAIN_TOL && (warp - 1.0).abs() < STRAIN_TOL
                    && shear.abs() < STRAIN_TOL,
                "triangle {t}: {weft} {warp} {shear}"
            );
        }
        for v in &state.vel {
            prop_assert!((v.truncate() - thrown).length() < SPEED_TOL, "velocity {v}");
        }
    }

    /// Whatever the cloth is thrown into (crumpled by centimetres, fast, half of it pinned,
    /// a skin in the way), the numbers stay numbers.
    #[test]
    fn nothing_turns_into_nan(
        nx in 2_usize..6, ny in 2_usize..6, same: bool, jacobi: bool,
        moves in moves(), push in motion(), speed in motion(), crumple in 0.0_f32..40.0,
    ) {
        let sheet = sheet_of(nx, ny, same, &moves, 4.0);
        let buffers = buffers(&sheet, &links_of(&sheet));
        let place: Vec<Vec3> = sheet
            .upright()
            .iter()
            .enumerate()
            .map(|(i, p)| { let (x, y, z) = push[i % push.len()]; *p + Vec3::new(x, y, z) * crumple })
            .collect();
        let mut state = State::new(&place, &buffers.inv_area);
        for (i, v) in state.vel.iter_mut().enumerate() {
            let (x, y, z) = speed[i % speed.len()];
            *v = (Vec3::new(x, y, z) * 3000.0).extend(0.0);
        }
        for i in (0..state.len()).step_by(2) {
            state.pin(i);
        }
        let ball = mou_sim::cpu::SphereCollider { centre: Vec3::new(20.0, 20.0, 5.0), radius: 15.0 };
        let settings = Settings { scheme: scheme_of(jacobi), ..Settings::default() };
        for _ in 0..20 {
            step(&mut state, &buffers.view(), &Fabric::TELA, &settings, &ball);
            prop_assert!(state.is_finite());
        }
    }
}
