//! Measures on the reference solver, not checks (M4-T05): run with
//! `cargo test -p mou-sim --release --test cpu_measures -- --ignored --nocapture --test-threads=1`.
//! They are the first numbers of the probe M4-T07: how much calico stretches under its own
//! weight (risk R1, "rubber cloth"), what is left of the bias and of the bending stiffness
//! at the substeps of the product, and what a step costs.

#![allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]

mod cpu_common;

use std::time::Instant;

use cpu_common::{Diagonals, Sheet, buffers, buffers_uv, stretch_range, top_speed};
use glam::Vec3;
use mou_sim::cpu::{Fabric, NoCollider, Settings, State, StrainScheme, step};

const SCHEMES: [StrainScheme; 2] = [StrainScheme::Colored, StrainScheme::Jacobi];

/// A strip of calico `nx × ny` squares of 10 mm, its warp at `angle` from the vertical, hung
/// from its top row for 25 s. Returns how much longer it is (mm), the largest stretch along
/// the warp among its triangles and the speed it is left with.
fn hang(
    (nx, ny): (usize, usize),
    angle: f64,
    diagonals: Diagonals,
    scheme: StrainScheme,
    substeps: u32,
) -> (f64, f32, f32) {
    let sheet = Sheet::new(nx, ny, 10.0, diagonals);
    let buffers = buffers_uv(&sheet.uv_turned(angle), &sheet.tris, &[]);
    let cloth = buffers.view();
    let mut state = State::new(&sheet.upright(), &buffers.inv_area);
    for i in 0..=nx {
        state.pin(sheet.index(i, ny));
    }
    let settings = Settings {
        substeps,
        scheme,
        damping: 2.0,
        ..Settings::default()
    };
    for _ in 0..1500 {
        step(&mut state, &cloth, &Fabric::TELA, &settings, &NoCollider);
    }
    assert!(state.is_finite());
    let length = sheet.row_height(&state, ny) - sheet.row_height(&state, 0);
    let (_, hi) = stretch_range(&state, &cloth);
    (length - ny as f64 * 10.0, hi[1], top_speed(&state))
}

/// R1: how much a strip of calico 550 mm long hanging from its top stretches under its own
/// weight, at a pitch of 10 mm, by scheme and substeps. The true answer is
/// `ρ·g·L²/(2·k_warp)` = 0.19 mm, 0.03%: all the rest is the solver's own compliance.
#[test]
#[ignore = "a measure: prints a table"]
fn stretch_of_a_hanging_strip_by_scheme_and_substeps() {
    println!("strip 100 × 550 mm, pitch 10 mm, Tela, hung from the top row, at rest");
    println!("scheme   squares cut  substeps  stretch mm  stretch %  worst triangle %  speed mm/s");
    for diagonals in [Diagonals::Same, Diagonals::Alternate] {
        for scheme in SCHEMES {
            for substeps in [15, 20, 30] {
                let (stretch, worst, speed) = hang((10, 55), 0.0, diagonals, scheme, substeps);
                println!(
                    "{:8} {:11}  {substeps:8}  {stretch:10.2}  {:9.2}  {:16.2}  {speed:.3}",
                    format!("{scheme:?}"),
                    format!("{diagonals:?}"),
                    100.0 * stretch / 550.0,
                    100.0 * (worst - 1.0),
                );
            }
        }
    }
}

/// The bias of calico at the substeps of the product: the same strip (60 × 300 mm) cut on
/// the grain and at 45°. The fabric alone would give 3.4 times as much on the bias; what is
/// measured is mostly the solver's own compliance, which does not know the bias.
#[test]
#[ignore = "a measure: prints a table"]
fn bias_of_calico_by_scheme_and_substeps() {
    println!("strip 60 × 300 mm, pitch 10 mm, Tela: stretch on the grain and at 45°, mm");
    for scheme in SCHEMES {
        for substeps in [15, 30, 60] {
            let (grain, ..) = hang((6, 30), 0.0, Diagonals::Alternate, scheme, substeps);
            let (bias, ..) = hang(
                (6, 30),
                std::f64::consts::FRAC_PI_4,
                Diagonals::Alternate,
                scheme,
                substeps,
            );
            println!(
                "{scheme:?} {substeps:3}: grain {grain:.3}, bias {bias:.3}, ratio {:.2}",
                bias / grain
            );
        }
    }
}

/// The bending stiffness that is left at the substeps of the product: a strip 110 × 20 mm at
/// a pitch of 10 mm held level by its first two columns (an overhang of 100 mm), by
/// stiffness. A beam would sag by `ρ·g·L⁴/(8·k_bend)` while that is small.
#[test]
#[ignore = "a measure: prints a table"]
fn sag_of_a_clamped_strip_by_stiffness_and_substeps() {
    println!(
        "overhang 100 mm, pitch 10 mm: sag of the free end, mm (beam: small-deflection value)"
    );
    for substeps in [15, 30, 60] {
        for bend in [8.0e2_f32, 8.0e3, 8.0e4, 8.0e5] {
            let sheet = Sheet::new(11, 2, 10.0, Diagonals::Alternate);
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
            let fabric = Fabric {
                bend,
                ..Fabric::TELA
            };
            let settings = Settings {
                substeps,
                damping: 5.0,
                ..Settings::default()
            };
            for _ in 0..900 {
                step(&mut state, &buffers.view(), &fabric, &settings, &NoCollider);
            }
            let sag = -state.pos[sheet.index(11, 1)].y;
            let beam = 150.0e-6 * 9806.65 * 1.0e8 / (8.0 * bend);
            println!("{substeps:3} substeps, bend {bend:8.0}: sag {sag:6.2} (beam {beam:.1})");
        }
    }
}

/// What a step of 15 substeps costs on the CPU for a garment of twelve thousand vertices (the
/// estimate of the plan for the dress at 10 mm).
#[test]
#[ignore = "a measure: prints timings"]
fn cost_of_a_step_at_twelve_thousand_vertices() {
    let sheet = Sheet::new(109, 109, 10.0, Diagonals::Alternate);
    let buffers = buffers(&sheet, &[]);
    let cloth = buffers.view();
    println!(
        "{} vertices, {} triangles, {} hinges, {} colours",
        sheet.vertex_count(),
        cloth.tris.len() / 3,
        cloth.hinges.len(),
        cloth.tri_colors.len() - 1
    );
    for scheme in SCHEMES {
        let mut state = State::new(&sheet.lying(0.0), &buffers.inv_area);
        state.pin(sheet.index(0, 0));
        state.pin(sheet.index(sheet.nx, 0));
        let settings = Settings {
            scheme,
            ..Settings::default()
        };
        for _ in 0..5 {
            step(&mut state, &cloth, &Fabric::TELA, &settings, &NoCollider);
        }
        let steps = 40;
        let start = Instant::now();
        for _ in 0..steps {
            step(&mut state, &cloth, &Fabric::TELA, &settings, &NoCollider);
        }
        let ms = start.elapsed().as_secs_f64() * 1000.0 / f64::from(steps);
        println!("{scheme:?}: {ms:.2} ms per step of 15 substeps");
        assert!(state.is_finite());
    }
}
