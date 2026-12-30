//! Probe M4-T07, point 5: the three things M4-T05 found weak in the reference solver with
//! calico at 15 to 30 substeps, each measured for what it shows and with its simplest
//! remedy ([`mou_sim::cpu::Tuning`], off in the solver as specified). Run with
//! `cargo test -p mou-sim --release --test probe_weak -- --ignored --nocapture`.
//!
//! 1. **Bias.** A strip cut on the bias should hang longer than one cut on the grain; the
//!    solver's own compliance covers the fabric's. Here the strips are meshed as the
//!    product meshes them (`mesh_piece`: the lattice follows the grain, the border is
//!    resampled), not as a lattice with turned fabric coordinates.
//! 2. **Cord.** A free edge gathered by a cord stops short of the length of the cord,
//!    because the threads resist being pushed as much as being pulled. Remedy: threads
//!    softer in compression.
//! 3. **Bend.** One Jacobi pass per substep caps the bending stiffness. Remedy: two passes.
//!
//! These are measures for a decision of the architect, not checks: nothing is asserted but
//! that the numbers are numbers.

#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::many_single_char_names,
    clippy::too_many_lines
)]

mod cpu_common;
#[allow(dead_code)]
mod mesh_common;
mod probe_common;

use cpu_common::{Diagonals as Cut, Sheet, buffers, top_speed};
use glam::{DVec2, DVec3, Vec3};
use mesh_common::outline;
use mou_sim::color::{ColorOrder, ROUNDS_NONE};
use mou_sim::cpu::{Fabric, Link, NoCollider, Settings, State, StrainScheme, Tuning};
use mou_sim::mesh::{Diagonals, MeshInput, MeshWorkspace, STEP_MM, SimMesh, mesh_piece, segments};
use mou_sim::pack::{Garment, Metric, PackInput, PackPiece, PackWorkspace, Positions, pack};
use probe_common::{Reversed, Sweep, step_tuned};

/// Areal density of calico, g/mm², and gravity, mm/s².
const RHO: f64 = 150.0e-6;
const G: f64 = 9806.65;

/// A rectangle `w × h` mm meshed as a piece with its grain along `grain` (on the table, y
/// down), packed standing in the plane `z = 0` with its top stretch (y = 0 on the table)
/// up. Returns the garment and the vertices of its top and of its bottom stretch.
fn strip(w: f64, h: f64, grain: DVec2, diagonals: Diagonals) -> (Garment, Vec<u32>, Vec<u32>) {
    let p = DVec2::new;
    let piece = outline(&[
        vec![p(0.0, 0.0)],
        vec![p(0.0, h)],
        vec![p(w, h)],
        vec![p(w, 0.0)],
    ]);
    let counts: Vec<u32> = piece
        .edges
        .iter()
        .map(|e| segments(e.len_mm, STEP_MM))
        .collect();
    let mut mesh = SimMesh::new();
    mesh_piece(
        &MeshInput {
            piece: &piece,
            counts: &counts,
            centre: &[],
            grain,
            step_mm: STEP_MM,
            diagonals,
        },
        &mut MeshWorkspace::new(),
        &mut mesh,
    )
    .expect("a strip");
    let start: Vec<DVec3> = mesh
        .rest
        .iter()
        .map(|q| DVec3::new(q.x, -q.y, 0.0))
        .collect();
    let mut garment = Garment::new();
    pack(
        &PackInput {
            pieces: &[PackPiece {
                mesh: &mesh,
                piece: 0,
            }],
            positions: Positions::F64(&start),
            metric0: Metric::Paper,
            links: &[],
            tri_order: ColorOrder::Ascending,
            tri_rounds: ROUNDS_NONE,
        },
        &mut PackWorkspace::new(),
        &mut garment,
    )
    .expect("a garment");
    (garment, mesh.edge(3).to_vec(), mesh.edge(1).to_vec())
}

/// Hangs a strip from its top stretch for 25 s and returns how much lower its bottom
/// stretch is, mm, and the speed it is left with.
fn hang(
    (w, h): (f64, f64),
    grain: DVec2,
    diagonals: Diagonals,
    fabric: &Fabric,
    substeps: u32,
    tuning: &Tuning,
) -> (f64, f32) {
    let (garment, top, bottom) = strip(w, h, grain, diagonals);
    let cloth = garment.cloth();
    let reversed = Reversed::of(&cloth);
    let mut state = garment.state();
    for &v in &top {
        state.pin(v as usize);
    }
    let settings = Settings {
        substeps,
        damping: 2.0,
        ..Settings::default()
    };
    let mut done = 0;
    for _ in 0..1500 {
        step_tuned(
            &mut state,
            &cloth,
            &reversed.view(&cloth),
            fabric,
            &settings,
            tuning,
            Sweep::Fixed,
            &mut done,
            &NoCollider,
        );
    }
    assert!(state.is_finite());
    let low = bottom
        .iter()
        .map(|&v| f64::from(state.pos[v as usize].y))
        .sum::<f64>()
        / bottom.len() as f64;
    (-h - low, top_speed(&state))
}

/// What a strip of length `l` hung by its end stretches by under its own weight, with a
/// stiffness `k` along it: `ρ·g·L²/(2k)`, mm.
fn true_stretch(l: f64, k: f64) -> f64 {
    RHO * G * l * l / (2.0 * k)
}

/// Weak point 1. Strips of 100 × 550 mm cut on the grain, across it and on the bias, as
/// the product meshes them. What shows in a garment is the difference between the three at
/// the hem of a skirt of 550 mm, in mm, against what the fabric itself would do.
#[test]
#[ignore = "a probe: prints a table"]
fn bias_of_a_strip_meshed_as_a_piece() {
    let warp = DVec2::new(0.0, -1.0);
    let weft = DVec2::new(1.0, 0.0);
    let bias = DVec2::new(1.0, -1.0);
    // The other bias: with the squares all cut the same way the two are not alike.
    let other = DVec2::new(-1.0, -1.0);
    // A cloth whose shear is a hundredth of its threads (a loose weave, a knit): the bias
    // the eye sees.
    let loose = Fabric {
        bias: 1.0e4,
        ..Fabric::TELA
    };
    for (name, fabric) in [("Tela", Fabric::TELA), ("loose (bias 1e4)", loose)] {
        let on_bias = 4.0
            / (1.0 / f64::from(fabric.warp)
                + 1.0 / f64::from(fabric.weft)
                + 1.0 / f64::from(fabric.bias));
        println!(
            "{name}: the fabric alone, 550 mm: grain {:.2}, cross {:.2}, bias {:.2} mm",
            true_stretch(550.0, f64::from(fabric.warp)),
            true_stretch(550.0, f64::from(fabric.weft)),
            true_stretch(550.0, on_bias),
        );
        for diagonals in [Diagonals::Same, Diagonals::Alternate] {
            for (what, tuning) in [
                ("as specified", Tuning::OFF),
                (
                    "shear last",
                    Tuning {
                        shear_last: true,
                        ..Tuning::OFF
                    },
                ),
            ] {
                for substeps in [15, 20, 30] {
                    let run =
                        |grain| hang((100.0, 550.0), grain, diagonals, &fabric, substeps, &tuning);
                    let (a, b, c, d) = (run(warp), run(weft), run(bias), run(other));
                    println!(
                        "  {:9} {what:12} {substeps:2} sub: grain {:6.2}, cross {:6.2}, bias \
                         {:6.2} and {:6.2} mm (bias − grain {:+6.2} and {:+6.2} mm, ratio \
                         {:.2} and {:.2}; top speed {:.2} mm/s)",
                        format!("{diagonals:?}"),
                        a.0,
                        b.0,
                        c.0,
                        d.0,
                        c.0 - a.0,
                        d.0 - a.0,
                        c.0 / a.0,
                        d.0 / a.0,
                        a.1.max(b.1).max(c.1).max(d.1),
                    );
                }
            }
        }
    }
}

/// Weak point 2. A panel 300 mm wide and 200 long hung from its top, its bottom gathered by
/// a cord to 1/ratio of its length in 1.5 s: where the bottom stops, as a fraction of its
/// length (the cord asks for 1/ratio), by how soft the threads are in compression. With it,
/// how deep the folds are that the gather throws into the panel (the range of z on the row
/// 50 mm above the cord) and the thread most squeezed.
#[test]
#[ignore = "a probe: prints a table"]
fn a_cord_gathers_the_bottom_of_a_panel() {
    for ratio in [1.6_f32, 2.0] {
        println!("ratio {ratio}: the cord asks for ×{:.3}", 1.0 / ratio);
        for cut in [Cut::Same, Cut::Alternate] {
            for substeps in [15, 20, 30] {
                for compression in [1.0_f32, 0.1, 0.01, 0.001] {
                    let sheet = Sheet::new(30, 20, 10.0, cut);
                    let cord: Vec<Link> = (0..sheet.nx)
                        .map(|i| Link {
                            a: sheet.index(i, 0) as u32,
                            b: sheet.index(i + 1, 0) as u32,
                            rest0: 10.0,
                            rest1: 10.0 / ratio,
                        })
                        .collect();
                    let buffers = buffers(&sheet, &cord);
                    let cloth = buffers.view();
                    let reversed = Reversed::of(&cloth);
                    // A ripple, or the sheet has no reason to leave its plane and fold.
                    let place: Vec<Vec3> = sheet
                        .upright()
                        .iter()
                        .map(|p| Vec3::new(p.x, p.y, 0.5 * (p.x * 0.3).sin()))
                        .collect();
                    let mut state = State::new(&place, &buffers.inv_area);
                    for i in 0..=sheet.nx {
                        state.pin(sheet.index(i, sheet.ny));
                    }
                    let tuning = Tuning::OFF;
                    let mut done = 0;
                    for n in 1..=480_u32 {
                        let settings = Settings {
                            substeps,
                            scheme: StrainScheme::Colored,
                            ramp: (n as f32 / 90.0).min(1.0),
                            compression,
                            ..Settings::default()
                        };
                        step_tuned(
                            &mut state,
                            &cloth,
                            &reversed.view(&cloth),
                            &Fabric::TELA,
                            &settings,
                            &tuning,
                            Sweep::Fixed,
                            &mut done,
                            &NoCollider,
                        );
                    }
                    assert!(state.is_finite());
                    let side = |j: usize| -> f32 {
                        (0..sheet.nx)
                            .map(|i| {
                                (state.pos[sheet.index(i, j)] - state.pos[sheet.index(i + 1, j)])
                                    .truncate()
                                    .length()
                            })
                            .sum()
                    };
                    let row_z = |j: usize| {
                        let z = (0..=sheet.nx).map(|i| state.pos[sheet.index(i, j)].z);
                        z.clone().fold(f32::MIN, f32::max) - z.fold(f32::MAX, f32::min)
                    };
                    let (lo, _) = cpu_common::stretch_range(&state, &cloth);
                    println!(
                        "  {:9} {substeps:2} sub, compression ×{compression:<5}: bottom \
                         ×{:.3}, row at 50 mm ×{:.3}, folds {:4.1} mm deep there, thread \
                         most squeezed ×{:.2}, {:.1} mm/s",
                        format!("{cut:?}"),
                        side(0) / 300.0,
                        side(5) / 300.0,
                        row_z(5),
                        lo[0].min(lo[1]),
                        top_speed(&state),
                    );
                }
            }
        }
    }
}

/// An overhang of `length` mm of a strip 40 mm wide meshed with its grain along `grain`,
/// held level by its first 20 mm: how far its free end sags, mm.
fn sag(grain: DVec2, fabric: &Fabric, substeps: u32, tuning: &Tuning, length: f64) -> f64 {
    // On the table the strip runs along x; in space along x too, level, y up.
    let p = DVec2::new;
    let (w, h) = (length + 20.0, 40.0);
    let piece = outline(&[
        vec![p(0.0, 0.0)],
        vec![p(0.0, h)],
        vec![p(w, h)],
        vec![p(w, 0.0)],
    ]);
    let counts: Vec<u32> = piece
        .edges
        .iter()
        .map(|e| segments(e.len_mm, STEP_MM))
        .collect();
    let mut mesh = SimMesh::new();
    mesh_piece(
        &MeshInput {
            piece: &piece,
            counts: &counts,
            centre: &[],
            grain,
            step_mm: STEP_MM,
            diagonals: Diagonals::Same,
        },
        &mut MeshWorkspace::new(),
        &mut mesh,
    )
    .expect("a strip");
    let start: Vec<DVec3> = mesh
        .rest
        .iter()
        .map(|q| DVec3::new(q.x, 0.0, q.y))
        .collect();
    let mut garment = Garment::new();
    pack(
        &PackInput {
            pieces: &[PackPiece {
                mesh: &mesh,
                piece: 0,
            }],
            positions: Positions::F64(&start),
            metric0: Metric::Paper,
            links: &[],
            tri_order: ColorOrder::Ascending,
            tri_rounds: ROUNDS_NONE,
        },
        &mut PackWorkspace::new(),
        &mut garment,
    )
    .expect("a garment");
    let cloth = garment.cloth();
    let reversed = Reversed::of(&cloth);
    let mut state = garment.state();
    for (v, q) in mesh.rest.iter().enumerate() {
        if q.x <= 20.0 + 1e-6 {
            state.pin(v);
        }
    }
    let settings = Settings {
        substeps,
        damping: 5.0,
        ..Settings::default()
    };
    let mut done = 0;
    for _ in 0..900 {
        step_tuned(
            &mut state,
            &cloth,
            &reversed.view(&cloth),
            fabric,
            &settings,
            tuning,
            Sweep::Fixed,
            &mut done,
            &NoCollider,
        );
    }
    assert!(state.is_finite());
    let end = mesh.edge(2);
    -end.iter()
        .map(|&v| f64::from(state.pos[v as usize].y))
        .sum::<f64>()
        / end.len() as f64
}

/// Weak point 3. The sag of an overhang of 100 mm by bending stiffness (calico is 8e3; a
/// denim is nearer 8e4, a cardboard 8e5), with one bending pass per substep and with two,
/// against the same solver at 480 substeps (which a beam confirms while the sag is small:
/// `ρ·g·L⁴/(8·k)`). And the same strip with the lattice at 45°: the direction the hinges
/// are stiffer in.
#[test]
#[ignore = "a probe: prints a table"]
fn sag_of_an_overhang_by_bending_passes() {
    let along = DVec2::new(0.0, -1.0);
    let turned = DVec2::new(1.0, -1.0);
    let twice = Tuning {
        bend_passes: 2,
        ..Tuning::OFF
    };
    let four = Tuning {
        bend_passes: 4,
        ..Tuning::OFF
    };
    for length in [50.0, 100.0] {
        for bend in [8.0e3_f32, 8.0e4, 8.0e5] {
            let fabric = Fabric {
                bend,
                ..Fabric::TELA
            };
            let beam = RHO * G * f64::powi(length, 4) / (8.0 * f64::from(bend));
            let truth = sag(along, &fabric, 480, &Tuning::OFF, length);
            let truth_turned = sag(turned, &fabric, 480, &Tuning::OFF, length);
            println!(
                "overhang {length} mm, bend {bend:.0e}: beam {beam:.1} mm; 480 substeps: \
                 {truth:.1} mm, lattice at 45°: {truth_turned:.1} mm"
            );
            for substeps in [15, 20, 30] {
                let s = |grain, tuning: &Tuning| sag(grain, &fabric, substeps, tuning, length);
                println!(
                    "  {substeps:2} sub: one pass {:5.1} (45°: {:5.1}), two {:5.1} (45°: \
                     {:5.1}), four {:5.1} mm",
                    s(along, &Tuning::OFF),
                    s(turned, &Tuning::OFF),
                    s(along, &twice),
                    s(turned, &twice),
                    s(along, &four),
                );
            }
        }
    }
}
