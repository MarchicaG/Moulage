//! Probe M4-T07, rule 4 ("blocco"): a sheet of calico of 300 mm dropped on a ball. Run with
//! `cargo test -p mou-sim --release --test probe_block -- --ignored --nocapture`.
//!
//! Triangles that hold both threads rigid can lock: a lattice of them bends freely only
//! along its own lines, so the cloth may stand off the ball like a tent instead of falling
//! in folds (R6, "the cloth looks like cardboard"). The rule: if the sheet makes no folds,
//! warp and weft move to the edges of the lattice and the shear stays per triangle.
//!
//! What "makes folds" means here, fixed before measuring ([`FOLDS_MIN`],
//! [`FOLD_DEPTH_MM`]): on the circle of the sheet [`RING_MM`] from its centre, the distance
//! from the axis of the ball has at least four dips of 5 mm or more. The fallback is
//! measured too, as a control, without touching the solver: threads as links along the
//! lattice (`link_compliance = 1 / k`) over triangles that keep only the shear.

#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::many_single_char_names,
    clippy::too_many_lines
)]

mod cpu_common;
mod probe_common;

use cpu_common::{Diagonals, Sheet, buffers, stretch_range, top_speed};
use glam::Vec3;
use mou_sim::cpu::{Fabric, Link, Settings, SphereCollider, State, StrainScheme, Tuning};
use probe_common::{Reversed, Sweep, step_tuned};

/// Side of the sheet, mm (the plan).
const SHEET_MM: f64 = 300.0;
/// Radius of the paper circle the folds are counted on, mm: inside the rim, well past
/// where the sheet leaves the ball.
const RING_MM: f64 = 140.0;
/// A dip of the ring towards the axis counts as a fold from this depth, mm.
const FOLD_DEPTH_MM: f32 = 5.0;
/// The folds a sheet that does not lock makes at least: one per side or per corner.
const FOLDS_MIN: usize = 4;
/// Seconds simulated: the sheet is at rest long before.
const SECONDS: usize = 6;
/// Samples on the ring.
const RING_SAMPLES: usize = 360;

#[derive(Clone, Copy, Debug)]
struct Case {
    radius: f32,
    pitch: f64,
    substeps: u32,
    diagonals: Diagonals,
    sweep: Sweep,
    /// Threads on the edges of the lattice (the fallback of rule 4) instead of in the
    /// triangles.
    threads_on_edges: bool,
    tuning: Tuning,
    /// [`Settings::compression`]: 1 is off.
    compression: f32,
    fabric: Fabric,
}

#[derive(Debug)]
struct Seen {
    folds: usize,
    /// Nearest and farthest point of the ring from the axis, mm.
    ring: (f32, f32),
    /// Length of the ring in space over its length on the paper.
    ring_length: f32,
    /// How far under the top of the ball the middle of a side and a corner hang, mm.
    side_drop: f32,
    corner_drop: f32,
    /// Smallest and largest thread stretch among the triangles.
    stretch: (f32, f32),
    speed: f32,
}

/// Dips of a closed curve `rho` of at least `depth`: minima that are `depth` under the
/// highest point on both sides before a lower point is met (topographic prominence).
fn dips(rho: &[f32], depth: f32) -> usize {
    let n = rho.len();
    let mut count = 0;
    for i in 0..n {
        let here = rho[i];
        let strict = here < rho[(i + n - 1) % n] && here <= rho[(i + 1) % n];
        if !strict {
            continue;
        }
        let climb = |dir: usize| {
            let mut top = here;
            for k in 1..n {
                let v = rho[(i + dir * k) % n];
                if v < here {
                    break;
                }
                top = top.max(v);
            }
            top - here
        };
        if climb(1) >= depth && climb(n - 1) >= depth {
            count += 1;
        }
    }
    count
}

fn drape(case: &Case) -> Seen {
    let n = (SHEET_MM / case.pitch).round() as usize;
    let sheet = Sheet::new(n, n, case.pitch, case.diagonals);
    let mut links = Vec::new();
    if case.threads_on_edges {
        for j in 0..=n {
            for i in 0..=n {
                let a = sheet.index(i, j) as u32;
                let rest = case.pitch as f32;
                if i < n {
                    let b = sheet.index(i + 1, j) as u32;
                    links.push(Link {
                        a,
                        b,
                        rest0: rest,
                        rest1: rest,
                    });
                }
                if j < n {
                    let b = sheet.index(i, j + 1) as u32;
                    links.push(Link {
                        a,
                        b,
                        rest0: rest,
                        rest1: rest,
                    });
                }
            }
        }
    }
    let buffers = buffers(&sheet, &links);
    let cloth = buffers.view();
    let reversed = Reversed::of(&cloth);
    let back = reversed.view(&cloth);
    let half = (SHEET_MM / 2.0) as f32;
    let top = 0.0_f32;
    let ball = SphereCollider {
        centre: Vec3::new(half, top - case.radius, -half),
        radius: case.radius,
    };
    let mut state = State::new(&sheet.lying(top + 2.0), &buffers.inv_area);
    let (fabric, link_compliance) = if case.threads_on_edges {
        // One compliance for both threads: their mean.
        let k = f32::midpoint(case.fabric.warp, case.fabric.weft);
        (
            Fabric {
                warp: 0.0,
                weft: 0.0,
                ..case.fabric
            },
            1.0 / k,
        )
    } else {
        (case.fabric, 0.0)
    };
    let settings = Settings {
        substeps: case.substeps,
        scheme: StrainScheme::Colored,
        link_compliance,
        compression: case.compression,
        ..Settings::default()
    };
    let mut done = 0;
    for _ in 0..60 * SECONDS {
        step_tuned(
            &mut state,
            &cloth,
            &back,
            &fabric,
            &settings,
            &case.tuning,
            case.sweep,
            &mut done,
            &ball,
        );
    }
    assert!(state.is_finite(), "{case:?}: not a number");

    // The ring, by bilinear interpolation in the squares of the lattice.
    let at = |x: f64, y: f64| {
        let (fx, fy) = (x / case.pitch, y / case.pitch);
        let (i, j) = (
            (fx.floor() as usize).min(n - 1),
            (fy.floor() as usize).min(n - 1),
        );
        let (s, t) = ((fx - i as f64) as f32, (fy - j as f64) as f32);
        let p = |i: usize, j: usize| state.pos[sheet.index(i, j)].truncate();
        p(i, j) * ((1.0 - s) * (1.0 - t))
            + p(i + 1, j) * (s * (1.0 - t))
            + p(i, j + 1) * ((1.0 - s) * t)
            + p(i + 1, j + 1) * (s * t)
    };
    let ring: Vec<Vec3> = (0..RING_SAMPLES)
        .map(|k| {
            let a = std::f64::consts::TAU * k as f64 / RING_SAMPLES as f64;
            at(
                SHEET_MM / 2.0 + RING_MM * a.cos(),
                SHEET_MM / 2.0 + RING_MM * a.sin(),
            )
        })
        .collect();
    let rho: Vec<f32> = ring
        .iter()
        .map(|p| ((p.x - ball.centre.x).powi(2) + (p.z - ball.centre.z).powi(2)).sqrt())
        .collect();
    let length: f32 = (0..RING_SAMPLES)
        .map(|k| ring[k].distance(ring[(k + 1) % RING_SAMPLES]))
        .sum();
    let (lo, hi) = stretch_range(&state, &cloth);
    let y = |i: usize, j: usize| top - state.pos[sheet.index(i, j)].y;
    Seen {
        folds: dips(&rho, FOLD_DEPTH_MM),
        ring: (
            rho.iter().copied().fold(f32::MAX, f32::min),
            rho.iter().copied().fold(f32::MIN, f32::max),
        ),
        ring_length: length / (std::f64::consts::TAU * RING_MM) as f32,
        side_drop: 0.25 * (y(n / 2, 0) + y(n / 2, n) + y(0, n / 2) + y(n, n / 2)),
        corner_drop: 0.25 * (y(0, 0) + y(n, 0) + y(0, n) + y(n, n)),
        stretch: (lo[0].min(lo[1]), hi[0].max(hi[1])),
        speed: top_speed(&state),
    }
}

fn row(what: &str, case: &Case) -> usize {
    let s = drape(case);
    println!(
        "{what:34} R {:3.0} pitch {:2.0} sub {:2} {:9}: folds {:2}, ring {:5.1}–{:5.1} mm \
         (length ×{:.3}), side −{:5.1} corner −{:5.1} mm, threads ×{:.3}–{:.3}, {:.2} mm/s",
        case.radius,
        case.pitch,
        case.substeps,
        format!("{:?}", case.diagonals),
        s.folds,
        s.ring.0,
        s.ring.1,
        s.ring_length,
        s.side_drop,
        s.corner_drop,
        s.stretch.0,
        s.stretch.1,
        s.speed,
    );
    s.folds
}

const BASE: Case = Case {
    radius: 60.0,
    pitch: 10.0,
    substeps: 20,
    diagonals: Diagonals::Same,
    sweep: Sweep::Fixed,
    threads_on_edges: false,
    tuning: Tuning::OFF,
    compression: 1.0,
    fabric: Fabric::TELA,
};

/// Rule 4. An inextensible sheet over a ball of 60 mm leaves it at the equator: its sides
/// would hang 60 + (150 − 94) = 116 mm under the top, its corners 60 + (212 − 94) = 178.
#[test]
#[ignore = "a probe: prints a table"]
fn a_sheet_on_a_ball_makes_folds() {
    println!(
        "sheet {SHEET_MM} mm, Tela, {SECONDS} s; folds = dips ≥ {FOLD_DEPTH_MM} mm of the \
         ring at {RING_MM} mm; the rule asks for {FOLDS_MIN}"
    );
    let mut fewest = usize::MAX;
    for radius in [60.0, 100.0] {
        for pitch in [10.0, 15.0] {
            for diagonals in [Diagonals::Same, Diagonals::Alternate] {
                for substeps in [15, 20, 30] {
                    let case = Case {
                        radius,
                        pitch,
                        substeps,
                        diagonals,
                        ..BASE
                    };
                    let folds = row("threads in the triangles", &case);
                    if radius < 80.0 {
                        fewest = fewest.min(folds);
                    }
                }
            }
        }
    }
    println!("fewest folds on the ball of 60 mm: {fewest}");
    println!("\ncontrol: the fallback of the rule (threads on the edges of the lattice)");
    for radius in [60.0, 100.0] {
        for diagonals in [Diagonals::Same, Diagonals::Alternate] {
            for substeps in [15, 20, 30] {
                let case = Case {
                    radius,
                    substeps,
                    diagonals,
                    threads_on_edges: true,
                    ..BASE
                };
                row("threads on the edges", &case);
            }
        }
    }
}

/// What the variations of the probes of the three weak points cost in folds: a thread soft
/// in compression may be squeezed instead of buckling.
#[test]
#[ignore = "a probe: prints a table"]
fn folds_with_the_variations_of_the_weak_points() {
    for diagonals in [Diagonals::Same, Diagonals::Alternate] {
        let base = Case { diagonals, ..BASE };
        row("as specified", &base);
        row(
            "alternate sweep",
            &Case {
                sweep: Sweep::Alternate,
                ..base
            },
        );
        for compression in [0.1, 0.01, 0.001] {
            row(
                &format!("compression ×{compression}"),
                &Case {
                    compression,
                    ..base
                },
            );
        }
        row(
            "shear last",
            &Case {
                tuning: Tuning {
                    shear_last: true,
                    ..Tuning::OFF
                },
                ..base
            },
        );
        row(
            "bend twice",
            &Case {
                tuning: Tuning {
                    bend_passes: 2,
                    ..Tuning::OFF
                },
                ..base
            },
        );
        for bend in [8.0e4_f32, 8.0e5] {
            let fabric = Fabric {
                bend,
                ..Fabric::TELA
            };
            row(&format!("bend {bend:.0e}"), &Case { fabric, ..base });
            row(
                &format!("bend {bend:.0e}, twice"),
                &Case {
                    fabric,
                    tuning: Tuning {
                        bend_passes: 2,
                        ..Tuning::OFF
                    },
                    ..base
                },
            );
        }
    }
}
