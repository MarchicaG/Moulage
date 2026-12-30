//! The reference solver against answers that are known (M4-T05): the hanging strip, the
//! patch test, the bias, ten thousand steps, the same bytes twice.
//!
//! A solver that does one iteration per substep adds to every constraint a compliance of its
//! own, `Σ wᵢ|∇ᵢC|²·dt²` (it is the "rubber cloth" of risk R1). The tests that compare with
//! an analytic value are therefore run where that term is small against the compliance of
//! the fabric (a soft fabric, many substeps), and one of them checks that what is left of it
//! goes down as `dt²`. What it does to calico at 15 substeps is a measure, in
//! `cpu_measures.rs`.

// `float_cmp`: "not by a bit" is the claim of the tests that compare floats exactly.
#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::float_cmp
)]

mod cpu_common;

use cpu_common::{
    DENSITY_G_MM2, Diagonals, Sheet, buffers, buffers_uv, plain, stretch_range, top_speed,
};
use glam::{DVec2, DVec3, Vec3};
use mou_sim::cpu::{
    ClothBuffers, Fabric, GRAVITY_MM_S2, NoCollider, Settings, State, StrainScheme, step,
    stretch_of,
};

const SCHEMES: [StrainScheme; 2] = [StrainScheme::Colored, StrainScheme::Jacobi];

/// At rest nothing is faster than this, mm/s, for each substep in a step. The floor is the
/// rounding of the positions, not the cloth: a position 500 mm from the origin is known to
/// 6e-5 mm, the solver answers that error in the next substep, and over a substep of 1/900 s
/// it reads as 0.05 mm/s (measured: 0.03–0.15 mm/s at 15 substeps, 0.9 mm/s at 240). The
/// threshold of the sleep (D70) has to stay above it.
const REST_SPEED_PER_SUBSTEP_MM_S: f32 = 0.02;

fn rest_speed(substeps: u32) -> f32 {
    REST_SPEED_PER_SUBSTEP_MM_S * substeps as f32
}

/// Moves the inner points of a sheet by up to `amount` mm each way, the same every time.
fn jitter(sheet: &mut Sheet, amount: f64) {
    let mut seed = 0x2545_F491_4F6C_DD1D_u64;
    let mut next = || {
        // xorshift64 (Marsaglia 2003).
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed >> 11) as f64 / (1_u64 << 53) as f64 - 0.5
    };
    for v in 0..sheet.vertex_count() {
        if !sheet.on_rim(v) {
            sheet.xy[v] += DVec2::new(next(), next()) * (2.0 * amount);
        }
    }
}

/// A strip `nx × ny` squares of 20 mm of fabric `fabric`, its warp at `angle` from the
/// vertical, hung from its top row for six seconds, which is rest: the slowest mode of the
/// softest strip here is above 1 Hz and the damping takes e⁻¹⁸ of it. (Waiting for a speed
/// instead stops too early: the last tenth of a millimetre is a creep.) Returns the sheet and
/// the state.
fn hang(
    (nx, ny): (usize, usize),
    angle: f64,
    jittered: bool,
    fabric: &Fabric,
    scheme: StrainScheme,
    substeps: u32,
) -> (Sheet, State) {
    let mut sheet = Sheet::new(nx, ny, 20.0, Diagonals::Alternate);
    if jittered {
        jitter(&mut sheet, 4.0);
    }
    let buffers = buffers_uv(&sheet.uv_turned(angle), &sheet.tris, &[]);
    let mut state = State::new(&sheet.upright(), &buffers.inv_area);
    for i in 0..=nx {
        state.pin(sheet.index(i, ny));
    }
    let settings = Settings {
        substeps,
        scheme,
        damping: 6.0,
        ..Settings::default()
    };
    for _ in 0..360 {
        step(&mut state, &buffers.view(), fabric, &settings, &NoCollider);
    }
    assert!(
        top_speed(&state) < rest_speed(substeps),
        "not at rest: {} mm/s",
        top_speed(&state)
    );
    (sheet, state)
}

/// How much longer than on the paper the part of a hung strip below row `j` is, mm.
fn stretch_below(sheet: &Sheet, state: &State, j: usize) -> f64 {
    sheet.row_height(state, j) - sheet.row_height(state, 0) - j as f64 * sheet.pitch
}

/// A strip hanging under its own weight. At the height `y` above its lower end the tension
/// per width is the weight below, `ρ·g·y`, and the strain `ρ·g·y / k`: the strip is longer by
/// `∫₀ᴸ ρ·g·y/k dy = ρ·g·L² / (2·k)`. (The lumped masses give the same sum exactly: row `j`
/// carries `j + ½` rows.) The solver must agree to [`STRIP_TOL`], on a regular and on an
/// irregular mesh, with both schemes.
#[test]
fn hanging_strip_matches_the_analytic_elongation() {
    /// Relative error allowed on the elongation. The own compliance of the solver is of the
    /// order of `k·dt²/(ρ·h²)` of the fabric's: 0.16% for this fabric at this pitch and 240
    /// substeps (measured: +0.1% with the colours, +0.9% with Jacobi, on both meshes).
    const STRIP_TOL: f64 = 0.02;
    const K: f32 = 20_000.0;
    let length = 300.0_f64;
    let exact = DENSITY_G_MM2 * f64::from(GRAVITY_MM_S2) * length * length / (2.0 * f64::from(K));
    for scheme in SCHEMES {
        for jittered in [false, true] {
            let (sheet, state) = hang((4, 15), 0.0, jittered, &plain(K, K), scheme, 240);
            let got = stretch_below(&sheet, &state, sheet.ny);
            let error = (got - exact) / exact;
            println!(
                "strip {scheme:?} jittered {jittered}: {got:.4} mm, exact {exact:.4} mm, error {:+.2}%",
                100.0 * error
            );
            assert!(
                error.abs() < STRIP_TOL,
                "{scheme:?} {jittered}: {got} against {exact}"
            );
        }
    }
}

/// What the solver adds to the elongation of the strip is its own compliance, which goes as
/// `dt²`: with twice the substeps the excess over the analytic value is a quarter. It is the
/// law behind risk R1.
#[test]
fn the_excess_of_the_strip_goes_down_as_the_square_of_the_substep() {
    const K: f32 = 20_000.0;
    let exact = DENSITY_G_MM2 * f64::from(GRAVITY_MM_S2) * 300.0 * 300.0 / (2.0 * f64::from(K));
    for scheme in SCHEMES {
        let excess = [15, 30].map(|substeps| {
            let (sheet, state) = hang((4, 15), 0.0, false, &plain(K, K), scheme, substeps);
            stretch_below(&sheet, &state, sheet.ny) - exact
        });
        let ratio = excess[0] / excess[1];
        println!(
            "excess {scheme:?}: {:.4} mm at 15, {:.4} mm at 30, ratio {ratio:.2}",
            excess[0], excess[1]
        );
        assert!(
            excess[1] > 0.0 && (3.4..4.6).contains(&ratio),
            "{scheme:?}: {excess:?}"
        );
    }
}

/// The patch test: a sheet held by its rim in a state of uniform strain (here 2% along the
/// weft, 3% along the warp and some shear, turned in space, a metre from the origin) must
/// stay in it: every inner vertex where the affine map puts it and every triangle with the
/// same strain, on an irregular mesh. Anything else would be a force that the mesh, not the
/// cloth, makes.
///
/// It holds as far as the compliance of the fabric dominates the solver's own (see the
/// module doc): the fabric here is very soft, and the test also checks that the residue is
/// the solver's `dt²` term by halving the substep: the strains differ among the triangles
/// by a quarter as much. (The places of the vertices have a floor of a few ulp besides.)
#[test]
fn patch_test_a_uniform_strain_stays_uniform() {
    /// How far an inner vertex may end from its affine place, mm, at 120 substeps: a
    /// hundredth of what the strain moves it by across a triangle (0.02 × 10 mm). One ulp of
    /// the positions is 0.00006.
    const DRIFT_TOL_MM: f32 = 0.002;
    /// How much a strain may differ among the triangles: a hundredth of the strain (0.02).
    const STRAIN_SPREAD_TOL: f32 = 2.0e-4;
    let fabric = plain(500.0, 200.0);
    let along = DVec3::new(0.8, 0.0, 0.6);
    let weft = along * 1.02;
    let warp = DVec3::Y * 1.03 + along * 0.015;
    for scheme in SCHEMES {
        let mut spreads = [0.0_f32; 2];
        for (run, substeps) in [60, 120].into_iter().enumerate() {
            let mut sheet = Sheet::new(8, 8, 10.0, Diagonals::Same);
            jitter(&mut sheet, 2.5);
            let buffers = buffers(&sheet, &[]);
            let cloth = buffers.view();
            let place: Vec<Vec3> = sheet
                .xy
                .iter()
                .map(|p| (DVec3::new(100.0, 900.0, 50.0) + weft * p.x + warp * p.y).as_vec3())
                .collect();
            let mut state = State::new(&place, &buffers.inv_area);
            for v in (0..sheet.vertex_count()).filter(|&v| sheet.on_rim(v)) {
                state.pin(v);
            }
            let settings = Settings {
                substeps,
                scheme,
                gravity: Vec3::ZERO,
                damping: 6.0,
                ..Settings::default()
            };
            for _ in 0..240 {
                step(&mut state, &cloth, &fabric, &settings, &NoCollider);
            }
            assert!(top_speed(&state) < rest_speed(substeps));
            let drift = (0..sheet.vertex_count())
                .map(|v| (state.pos[v].truncate() - place[v]).length())
                .fold(0.0, f32::max);
            let (lo, hi) = stretch_range(&state, &cloth);
            println!("patch {scheme:?} at {substeps}: drift {drift:.5} mm, strains {lo:?}..{hi:?}");
            spreads[run] = (0..3).map(|k| hi[k] - lo[k]).fold(0.0, f32::max);
            if substeps == 120 {
                assert!(
                    drift < DRIFT_TOL_MM,
                    "{scheme:?}: an inner vertex moved by {drift} mm"
                );
                for k in 0..3 {
                    assert!(
                        hi[k] - lo[k] < STRAIN_SPREAD_TOL,
                        "{scheme:?}: {lo:?}..{hi:?}"
                    );
                }
                assert!((lo[0] - 1.02).abs() < STRAIN_SPREAD_TOL, "weft {}", lo[0]);
                let warp_len = warp.length() as f32;
                assert!(
                    (lo[1] - warp_len).abs() < STRAIN_SPREAD_TOL,
                    "warp {}",
                    lo[1]
                );
            }
        }
        assert!(
            spreads[0] > 3.0 * spreads[1],
            "{scheme:?}: the residue is not the dt² term: {spreads:?}"
        );
    }
}

/// The bias gives more than the warp: the same strip cut on the grain and at 45°, hung by
/// its top. Pulled at 45° with a stress `σ`, a cloth whose threads do not see each other has
/// `σ/2` along each thread and `σ/2` of shear, so it stretches by
/// `σ·¼·(1/k_weft + 1/k_warp + 1/k_bias)` along the pull: here `k/3` instead of `k`, three
/// times the elongation. Measured on the lower two thirds, away from the clamp that keeps
/// the bias strip from narrowing.
#[test]
fn the_bias_gives_more_than_the_warp() {
    /// Relative error allowed on the elongations (the strip narrows by as much as it
    /// stretches on the bias, which the formula for small strains ignores).
    const BIAS_TOL: f64 = 0.05;
    const K: f32 = 20_000.0;
    let fabric = plain(K, K / 10.0);
    let k_bias_cut = 4.0 / (2.0 / f64::from(K) + 10.0 / f64::from(K));
    let below = 200.0_f64;
    let exact = |k: f64| DENSITY_G_MM2 * f64::from(GRAVITY_MM_S2) * below * below / (2.0 * k);
    for scheme in SCHEMES {
        let (sheet, state) = hang((4, 15), 0.0, false, &fabric, scheme, 240);
        let on_grain = stretch_below(&sheet, &state, 10);
        let (sheet, state) = hang(
            (4, 15),
            std::f64::consts::FRAC_PI_4,
            false,
            &fabric,
            scheme,
            240,
        );
        let on_bias = stretch_below(&sheet, &state, 10);
        println!(
            "bias {scheme:?}: on the grain {on_grain:.4} mm (exact {:.4}), at 45° {on_bias:.4} mm (exact {:.4}), ratio {:.3}",
            exact(f64::from(K)),
            exact(k_bias_cut),
            on_bias / on_grain
        );
        assert!(
            (on_grain / exact(f64::from(K)) - 1.0).abs() < BIAS_TOL,
            "{scheme:?}: {on_grain}"
        );
        assert!(
            (on_bias / exact(k_bias_cut) - 1.0).abs() < BIAS_TOL,
            "{scheme:?}: {on_bias}"
        );
        assert!(on_bias > 2.5 * on_grain);
    }
}

/// A sheet of calico 200 mm square hung by two corners, with the settings of the product.
fn hung_by_two_corners(scheme: StrainScheme) -> (Sheet, ClothBuffers, State, Settings) {
    let sheet = Sheet::new(10, 10, 20.0, Diagonals::Alternate);
    let buffers = buffers(&sheet, &[]);
    // Lying flat, a little slack between the corners so that it folds as it falls.
    let place: Vec<Vec3> = sheet
        .lying(300.0)
        .iter()
        .map(|p| Vec3::new(p.x * 0.9, p.y, p.z))
        .collect();
    let mut state = State::new(&place, &buffers.inv_area);
    state.pin(sheet.index(0, 0));
    state.pin(sheet.index(sheet.nx, 0));
    let settings = Settings {
        scheme,
        ..Settings::default()
    };
    (sheet, buffers, state, settings)
}

/// Ten thousand steps (almost three minutes) of a sheet hung by two corners: never a NaN,
/// never a vertex farther from a pin than the sheet is long, at rest at the end.
#[test]
fn ten_thousand_steps_of_a_sheet_hung_by_two_corners() {
    /// The diagonal of the sheet, and half as much again for the stretch.
    const REACH_MM: f32 = 1.5 * 283.0;
    for scheme in SCHEMES {
        let (sheet, buffers, mut state, settings) = hung_by_two_corners(scheme);
        let cloth = buffers.view();
        let pin = state.pos[sheet.index(0, 0)].truncate();
        for n in 0..10_000 {
            step(&mut state, &cloth, &Fabric::TELA, &settings, &NoCollider);
            if n % 100 == 0 {
                assert!(state.is_finite(), "{scheme:?}: not a number at step {n}");
            }
        }
        assert!(state.is_finite(), "{scheme:?}: not a number");
        let reach = state
            .pos
            .iter()
            .map(|p| (p.truncate() - pin).length())
            .fold(0.0, f32::max);
        let (lo, hi) = stretch_range(&state, &cloth);
        let lowest = state.pos.iter().map(|p| p.y).fold(f32::MAX, f32::min);
        println!(
            "two corners {scheme:?}: speed {:.3} mm/s, reach {reach:.1} mm, lowest {lowest:.1}, stretch {lo:?}..{hi:?}",
            top_speed(&state)
        );
        assert!(
            reach < REACH_MM,
            "{scheme:?}: a vertex at {reach} mm from the pin"
        );
        assert!(lowest < 300.0 - 150.0, "{scheme:?}: the sheet did not fall");
        assert!(
            top_speed(&state) < rest_speed(settings.substeps),
            "{scheme:?}: still moving"
        );
    }
}

/// Two runs give the same bytes (D73), positions and velocities, with both schemes.
#[test]
fn two_runs_give_the_same_bytes() {
    for scheme in SCHEMES {
        let run = || {
            let (_, buffers, mut state, settings) = hung_by_two_corners(scheme);
            for _ in 0..120 {
                step(
                    &mut state,
                    &buffers.view(),
                    &Fabric::TELA,
                    &settings,
                    &NoCollider,
                );
            }
            let (pos, vel) = state.bytes();
            (pos.to_vec(), vel.to_vec())
        };
        let (first, second) = (run(), run());
        assert!(first == second, "{scheme:?}: two runs differ");
        assert_eq!(first.0.len(), 11 * 11 * 16);
    }
}

/// On the paper, at rest and without weight nothing moves, not by a bit: a sheet that lies
/// as it was cut has no strain, no bend and no reason to drift.
#[test]
fn a_sheet_at_rest_without_weight_does_not_move_by_a_bit() {
    for scheme in SCHEMES {
        let sheet = Sheet::new(6, 6, 10.0, Diagonals::Alternate);
        let buffers = buffers(&sheet, &[]);
        let mut state = State::new(&sheet.upright(), &buffers.inv_area);
        let before = state.pos.clone();
        let settings = Settings {
            scheme,
            gravity: Vec3::ZERO,
            ..Settings::default()
        };
        for _ in 0..10 {
            step(
                &mut state,
                &buffers.view(),
                &Fabric::TELA,
                &settings,
                &NoCollider,
            );
        }
        assert!(state.pos == before, "{scheme:?}: a sheet at rest moved");
        for t in 0..buffers.tris.len() / 3 {
            assert_eq!(stretch_of(&state, &buffers.view(), t), [1.0, 1.0, 0.0]);
        }
    }
}
