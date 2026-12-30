//! Probes M4-T07 on the reference garments of `tests/golden/`, with the CPU reference
//! solver and the skin answered by the BVH. Measures with stop rules written in
//! `docs/plans/M4.md` §6; the results and what they decide are in `docs/plans/M4-note.md`,
//! "Da T07". Run one at a time, in release:
//!
//! `cargo test -p mou-core --release --test sim_probe -- --ignored --nocapture <name>`
//!
//! - `stiffness_of_the_wheel_skirt` (rule 1): how much longer the wheel skirt hangs at 44,
//!   by scheme, substeps and pitch, and by the three levers of M4-T06.
//! - `growth_of_wheel_and_sleeve` (rule 2): the wheel skirt and the puff sleeve from the
//!   pose of M4-T04: rest within 5 s, nothing under the skin, no triangle beyond 20%.
//! - `gaps_of_hands_and_forearms` (rule 3): at the nine sizes, how wide the passage between
//!   hand or forearm and the rest of the body is, and where a reference garment is in it.
//!
//!
//! Rules 5 to 7 of D82, on the solver as D83 to D86 decide it (M4-T13a): the tape on the
//! closed loops of free border with its solve kept stable, the weight of a finished edge
//! on the free top loops, pitch 15 mm, equal diagonals, threads soft in compression, 30
//! substeps or 20 with the seams solved twice. The loops are still made by hand here
//! (M4-T06b makes the real ones). Results in "Da T13a"; those of M4-T07b and M4-T07c, and
//! of the diagnoses that have left the solver since (the tape after the skin, on the skin,
//! its grip, its solve cut short), are in "Da T07b" and "Da T07c", measured at `9e10605`.
//!
//! - `waist_of_the_wheel_skirt_with_the_tape` (rule 5, its height as D84 reads it): the
//!   wheel skirt at 38, 44 and 54.
//! - `warp_of_the_dress` (rule 6): the dress at 44, piece by piece.
//! - `sleeve_with_the_tape` (rule 7): the puff sleeve at 44.
//! - `gathered_waist_of_the_pleated_skirt` (rule 5, M4-T06c, D90): the pleated skirt at 44
//!   with its waist gathered ×1.5, with and without the weight on its cord.
//!
//! The thresholds of the rules are constants here and are not to be tuned.
//!
//! M4-T14b, the same rules on the field the product collides with (results in "Da T14b"):
//!
//! - `rest_on_the_distance_field`: rules 5 to 7 on the exact skin, on `SdfGrid` as delivered
//!   and on `SdfGrid` with nodes on the plane of symmetry; rest as D81 says it, the true
//!   penetration, and the vertices still fast with the pass their velocity comes from.
//!
//! M4-T20a (D80, D93; results in "Da T20a"). Since it, the probes on the field of the product
//! (`rest_on_the_distance_field`, `gathered_waist_of_the_pleated_skirt` and the one below)
//! start from the pose `place_piece_on` gives with that field: the lengthened hems hung
//! from the body, no vertex under the skin; and every cord starts from its length in the
//! pose. The older probes keep the pose of M4-T04.
//!
//! - `hems_hung_from_the_body`: rule 2 on the run of the product, from the hung pose and,
//!   next to it, from the pose of M4-T04: rest within 5 s, what is still moving at 5 s,
//!   the hem of the skirts level between front and back.
//!
//! What M4-T07c looked at to find why the waist did not hold, still to be run:
//!
//! - `girths_round_the_waist`: the trunk from above the waist to the hips at 38, 44, 54.
//! - `passes_on_the_waist`, `first_frames_of_the_waist`: what each pass of a substep does
//!   to the rim of the waist, on the mean, at 44.
//! - `rim_of_the_waist_vertex_by_vertex`: the rim after 8 s, and what is still moving or
//!   stretched in the garment.
//! - `waist_against_the_substeps`: the waist without a tape, with the tape without weight
//!   and with its weight, from 15 to 240 substeps.

#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::too_many_lines
)]

#[path = "../../mou-sim/tests/probe_common/mod.rs"]
mod probe_common;
#[allow(dead_code)]
#[path = "common/sim_garment.rs"]
mod sim_garment;
#[allow(dead_code)]
#[path = "common/sim_probe.rs"]
mod sim_probe;

use std::fmt::Write as _;
use std::sync::Mutex;

use glam::Vec3;
use mou_core::LandmarkKey;
use mou_mesh::FaceId;
use mou_mesh::body::zones::FaceZone;
use mou_sim::color::{ColorOrder, ROUNDS_COMPACT, ROUNDS_NONE};
use mou_sim::cpu::{
    BAND_CLOTH_MM, CLOTH_THICKNESS_MM, COMPRESSION_SOFT, Fabric, StrainScheme, Tuning,
};
use mou_sim::mesh::Diagonals;
use probe_common::Sweep;
use sim_garment::garment;
use sim_probe::{
    Build, GROW_S, Pass, REST_SPEED_MM_S, Run, Skin, Worn, drape, drape_seen, sewn, stretch, waist,
    warp_by_mesh,
};

const RUOTA: &str = include_str!("../../../tests/golden/gonna-ruota/project.json");
const MANICA: &str = include_str!("../../../tests/golden/corpetto-manica/project.json");
const PIEGA: &str = include_str!("../../../tests/golden/gonna-piega/project.json");
const MIRRORED: [(&str, &str); 5] = [
    ("gonna-piega", PIEGA),
    (
        "corpetto-piega",
        include_str!("../../../tests/golden/corpetto-piega/project.json"),
    ),
    ("gonna-ruota", RUOTA),
    ("corpetto-manica", MANICA),
    (
        "abito",
        include_str!("../../../tests/golden/abito/project.json"),
    ),
];

/// Rule 1: the skirt may hang this much longer than it is cut.
const STRETCH_MAX: f32 = 0.02;
/// Rule 2: at rest within this, s simulated.
const REST_MAX_S: f32 = 5.0;
/// The same as a whole second of the trace.
const REST_MAX_SECOND: usize = 5;
/// Rule 3: the narrowest passage a piece may go through, mm.
const GAP_MIN_MM: f32 = 15.0;
/// Seconds simulated by the probes of rules 1 and 2.
const SECONDS: u32 = 8;
/// Cases run at once.
const THREADS: usize = 8;

/// The mesh and the packing the plan starts from: the defaults of M4-T01 and M4-T06.
const PLAN: Build = Build {
    step_mm: 10.0,
    diagonals: Diagonals::Alternate,
    tri_order: ColorOrder::Ascending,
    tri_rounds: ROUNDS_NONE,
    hung: false,
};

/// What rule 1 lets in (measured 2026-11-25, see `docs/plans/M4-note.md`): the cheapest
/// build with a stretch within 2%, at the 15 substeps of [`D64`].
const RULE_1: Build = Build {
    step_mm: 15.0,
    diagonals: Diagonals::Same,
    tri_order: ColorOrder::Ascending,
    tri_rounds: ROUNDS_NONE,
    hung: false,
};

/// The solver the plan starts from (D64), on calico.
const D64: Run = Run {
    substeps: 15,
    scheme: StrainScheme::Colored,
    sweep: Sweep::Fixed,
    tuning: Tuning::OFF,
    compression: 1.0,
    fabric: Fabric::TELA,
    grow_s: GROW_S,
    pin_top: false,
    taped: false,
    tape_slack_mm: 0.0,
    hold_top_s: 0.0,
    tape_cloth_mm: 0.0,
    tape_seams: false,
    seconds: SECONDS,
};

/// Runs `job` over `cases` on [`THREADS`] threads and returns the answers in order.
fn parallel<T: Sync, R: Send>(cases: &[T], job: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let next = Mutex::new(0_usize);
    let out: Mutex<Vec<Option<R>>> = Mutex::new((0..cases.len()).map(|_| None).collect());
    std::thread::scope(|scope| {
        for _ in 0..THREADS.min(cases.len()) {
            scope.spawn(|| {
                loop {
                    let k = {
                        let mut next = next.lock().expect("a counter");
                        *next += 1;
                        *next - 1
                    };
                    let Some(case) = cases.get(k) else { break };
                    let answer = job(case);
                    out.lock().expect("the answers")[k] = Some(answer);
                }
            });
        }
    });
    out.into_inner()
        .expect("the answers")
        .into_iter()
        .map(|r| r.expect("an answer"))
        .collect()
}

/// Compute passes of one substep (the table of `mou_sim::pack`): predict, the stretch (one
/// per colour, or gather and apply), bend (gather and apply), one per colour of links,
/// collide, velocity.
fn passes(worn: &Worn, scheme: StrainScheme) -> usize {
    let strain = match scheme {
        StrainScheme::Colored => worn.garment.tri_colors.len() - 1,
        StrainScheme::Jacobi => 2,
    };
    1 + strain + 2 + (worn.garment.link_colors.len() - 1) + 2
}

// ---------------------------------------------------------------------------------------
// Rule 1
// ---------------------------------------------------------------------------------------

struct StiffCase {
    what: String,
    build: usize,
    run: Run,
}

/// Rule 1. Wheel skirt at 44, colours against Jacobi, 15 / 20 / 30 substeps, pitch 10 / 15
/// mm; then the three levers of M4-T06 one at a time on the coloured scheme at 10 mm. The
/// cheapest with a stretch of at most 2% enters.
///
/// The stretch is that of the length of the skirt: the mean, over rings of 10 mm from the
/// waist to the hem, of the stretch along the line from waist to hem
/// ([`sim_probe::Stretch::length`]), after 8 s from the pose of M4-T04 (the skirt has to
/// grow before it hangs). The skirt has no waistband and nothing pins it: it is held by the
/// hips and by friction, as in the product. A skirt that is not at rest after 8 s (it
/// slides down, or it has fallen off) is outside the rule whatever its length; how far its
/// waist has dropped and how much it has opened is printed.
#[test]
#[ignore = "a probe: prints a table, minutes"]
fn stiffness_of_the_wheel_skirt() {
    let engine = garment(RUOTA, 44);
    let skin = Skin::of(&engine);
    let builds = [
        ("10 mm", PLAN),
        (
            "15 mm",
            Build {
                step_mm: 15.0,
                ..PLAN
            },
        ),
        (
            "10 mm, same diagonals",
            Build {
                diagonals: Diagonals::Same,
                ..PLAN
            },
        ),
        (
            "10 mm, descending",
            Build {
                tri_order: ColorOrder::Descending,
                ..PLAN
            },
        ),
        (
            "10 mm, compact colours",
            Build {
                tri_rounds: ROUNDS_COMPACT,
                ..PLAN
            },
        ),
        (
            "10 mm, same, compact",
            Build {
                diagonals: Diagonals::Same,
                tri_rounds: ROUNDS_COMPACT,
                ..PLAN
            },
        ),
        (
            "15 mm, same diagonals",
            Build {
                step_mm: 15.0,
                diagonals: Diagonals::Same,
                ..PLAN
            },
        ),
    ];
    let worn: Vec<Worn> = builds.iter().map(|(_, b)| Worn::of(&engine, b)).collect();
    drop(engine);

    let mut cases = Vec::new();
    for substeps in [15, 20, 30] {
        for build in 0..2 {
            for scheme in [StrainScheme::Colored, StrainScheme::Jacobi] {
                cases.push(StiffCase {
                    what: format!("{scheme:?}"),
                    build,
                    run: Run {
                        substeps,
                        scheme,
                        ..D64
                    },
                });
            }
        }
        for build in 2..builds.len() {
            cases.push(StiffCase {
                what: "Colored".into(),
                build,
                run: Run { substeps, ..D64 },
            });
        }
        for build in 0..3 {
            cases.push(StiffCase {
                what: "Colored, waist pinned".into(),
                build,
                run: Run {
                    substeps,
                    pin_top: true,
                    ..D64
                },
            });
        }
        for build in [0, 2] {
            cases.push(StiffCase {
                what: "Colored, alternate sweep".into(),
                build,
                run: Run {
                    substeps,
                    sweep: Sweep::Alternate,
                    ..D64
                },
            });
        }
    }
    // The trend past the rule: 60 substeps, where the plan stops at 30.
    for build in [2, 6] {
        cases.push(StiffCase {
            what: "Colored".into(),
            build,
            run: Run {
                substeps: 60,
                ..D64
            },
        });
    }
    let rows = parallel(&cases, |case| {
        let worn = &worn[case.build];
        let (state, trace) = drape(worn, &skin, &case.run, |_, _| {});
        let s = stretch(worn, &state);
        let per_frame = passes(worn, case.run.scheme) * case.run.substeps as usize;
        let (speed, _) = *trace.speeds.last().expect("a second");
        let (drop, rim) = waist(worn, &state);
        // A skirt that is still sliding, or falling, does not hang: its length says nothing.
        let worn_still = speed < REST_SPEED_MM_S;
        let row = format!(
            "{:22} {:24} {:2} sub: {:4} v, {:2} col, {:3} passes/frame | length {:+5.2}% \
             (worst ring {:+5.2}%), warp {:+5.2}%, p99 ×{:.2} max ×{:.2}, over 20%: {:4} | \
             waist {:7.0} mm lower, ×{:.2} long, {:7.1} mm/s{} | {:3.0} ms/step",
            builds[case.build].0,
            case.what,
            case.run.substeps,
            worn.garment.vertex_count(),
            worn.garment.tri_colors.len() - 1,
            per_frame,
            100.0 * s.length,
            100.0 * s.ring_max,
            100.0 * s.warp,
            s.thread_p99,
            s.thread_max,
            s.over_20,
            drop,
            rim,
            speed,
            if worn_still { "" } else { " NOT AT REST" },
            trace.ms_per_step,
        );
        (
            worn_still && !case.run.pin_top && s.length <= STRETCH_MAX,
            per_frame,
            worn.garment.vertex_count(),
            row,
        )
    });
    println!(
        "gonna-ruota 44, Tela, {SECONDS} s from the pose; the rule: length ≤ +2%, of a skirt \
         at rest on the body (no vertex over {REST_SPEED_MM_S} mm/s)"
    );
    for (_, _, _, row) in &rows {
        println!("{row}");
    }
    // The cheapest that passes: fewest passes per frame, then fewest vertices.
    let best = rows.iter().filter(|r| r.0).min_by_key(|r| (r.1, r.2));
    match best {
        Some((_, _, _, row)) => println!("\ncheapest within the rule:\n{row}"),
        None => println!("\nnone within the rule: R1"),
    }
    let at_10 = rows
        .iter()
        .zip(&cases)
        .filter(|(r, c)| r.0 && builds[c.build].1.step_mm < 12.0)
        .min_by_key(|(r, _)| (r.1, r.2));
    if let Some(((_, _, _, row), _)) = at_10 {
        println!("cheapest within the rule at 10 mm:\n{row}");
    }
}

// ---------------------------------------------------------------------------------------
// Rule 2
// ---------------------------------------------------------------------------------------

struct GrowCase {
    garment: usize,
    what: &'static str,
    run: Run,
}

/// Rule 2. Wheel skirt and puff sleeve at 44 from the pose of M4-T04, the metric grown and
/// the seams closed in 1.5 s (D61, D63): at rest within 5 s simulated, no vertex under the
/// skin (looked at every second), no triangle with a thread beyond 20% at the end.
///
/// Then what tells a fault of the growth from one of the solver, and what the fallback R3
/// can and cannot mend: the growth in 3 s (part of R3), no friction (a diagnosis, not a
/// proposal: a cloth that grows pressed on the skin has to slide on it), and threads soft
/// in compression (the remedy of the second weak point of M4-T05, measured here because the
/// sleeve is the garment that gathers).
#[test]
#[ignore = "a probe: prints a table, minutes"]
fn growth_of_wheel_and_sleeve() {
    // Garments 0 and 1 as the plan meshes them, 2 and 3 as rule 1 does.
    let names = [
        "gonna-ruota",
        "corpetto-manica",
        "gonna-ruota 15 mm",
        "manica 15 mm",
    ];
    let mut worn = Vec::new();
    let mut skins = Vec::new();
    for build in [PLAN, RULE_1] {
        for json in [RUOTA, MANICA] {
            let engine = garment(json, 44);
            skins.push(Skin::of(&engine));
            worn.push(Worn::of(&engine, &build));
        }
    }
    let slick = Fabric {
        friction: 0.0,
        ..Fabric::TELA
    };
    let mut cases = Vec::new();
    for garment in 0..2 {
        for substeps in [15, 20, 30] {
            cases.push(GrowCase {
                garment,
                what: "D61: growth in 1.5 s",
                run: Run { substeps, ..D64 },
            });
        }
        let run = Run {
            substeps: 20,
            ..D64
        };
        for substeps in [15, 20, 30] {
            cases.push(GrowCase {
                garment,
                what: "R3: growth in 3 s",
                run: Run {
                    substeps,
                    grow_s: 3.0,
                    ..D64
                },
            });
        }
        if garment == 0 {
            for substeps in [15, 20, 30] {
                cases.push(GrowCase {
                    garment,
                    what: "diagnosis: waist pinned",
                    run: Run {
                        substeps,
                        pin_top: true,
                        ..D64
                    },
                });
            }
        }
        cases.push(GrowCase {
            garment,
            what: "diagnosis: no friction",
            run: Run {
                fabric: slick,
                ..run
            },
        });
        for (what, compression) in [
            ("compression ×0.1", 0.1),
            ("compression ×0.01", 0.01),
            ("compression ×0.001", 0.001),
        ] {
            cases.push(GrowCase {
                garment,
                what,
                run: Run { compression, ..run },
            });
        }
        cases.push(GrowCase {
            garment,
            what: "3 s and compression ×0.01",
            run: Run {
                grow_s: 3.0,
                compression: 0.01,
                ..run
            },
        });
    }
    for garment in 2..4 {
        cases.push(GrowCase {
            garment,
            what: "rule 1: 15 mm, same",
            run: D64,
        });
        cases.push(GrowCase {
            garment,
            what: "rule 1 and R3: 3 s",
            run: Run { grow_s: 3.0, ..D64 },
        });
    }
    let rows =
        parallel(&cases, |case| {
            let (worn, skin) = (&worn[case.garment], &skins[case.garment]);
            let mut under_worst = (0_usize, 0.0_f32);
            let (state, trace) = drape(worn, skin, &case.run, |_, state| {
                let (count, deepest, _) = skin.under(state);
                if count > under_worst.0 {
                    under_worst = (count, deepest);
                }
            });
            let s = stretch(worn, &state);
            let links = sewn(worn, &state);
            let (drop, rim) = waist(worn, &state);
            let at_5 = trace.speeds[REST_MAX_SECOND - 1];
            let rested = trace.rest_s.is_some_and(|t| t <= REST_MAX_S);
            let pass = rested && under_worst.0 == 0 && s.over_20 == 0;
            format!(
                "{:16} {:26} {:2} sub: rest {} (at 5 s: top {:5.1}, mean {:4.1} mm/s), under the \
             skin {} ({:.2} mm), threads over 20%: {:3}, under: {:3} (×{:.2}–{:.2}, p99 \
             ×{:.2}), length {:+5.2}%, seams mean {:.3} widest {:.2} mm{}, cords ×{:.2} of \
             their rest (×{:.2} of the paper), top {:.0} mm lower ×{:.2} long => {}",
                names[case.garment],
                case.what,
                case.run.substeps,
                trace
                    .rest_s
                    .map_or_else(|| format!("> {SECONDS} s"), |t| format!("{t:4.2} s")),
                at_5.0,
                at_5.1,
                under_worst.0,
                under_worst.1,
                s.over_20,
                s.under_20,
                s.thread_min,
                s.thread_max,
                s.thread_p99,
                100.0 * s.length,
                links.seam_mean,
                links.seam_max,
                worn.seam_len.get(links.widest_seam as usize).map_or_else(
                    String::new,
                    |len| format!(" (a seam of {:.0} and {:.0} mm)", len[0], len[1])
                ),
                links.cord,
                links.cord_of_paper,
                drop,
                rim,
                if pass { "passes" } else { "FAILS" },
            )
        });
    for (k, w) in worn.iter().enumerate() {
        println!(
            "{}: {} vertices, {} triangles, {} pairs, {} cords; top stretches {:.0} mm on \
             the paper; starts squashed to ×{:.3} in area, stretched to ×{:.2} along a side",
            names[k],
            w.garment.vertex_count(),
            w.garment.triangle_count(),
            w.pairs,
            w.cords,
            w.top.iter().map(|t| t.2).sum::<f32>(),
            w.area_min,
            w.side_max
        );
    }
    println!(
        "the rule: rest (no vertex over {REST_SPEED_MM_S} mm/s for 30 frames) within \
         {REST_MAX_S} s, none under the skin, no thread over 20%"
    );
    for row in rows {
        println!("{row}");
    }
}

// ---------------------------------------------------------------------------------------
// Rules 5 to 7 (D82, D84), on the solver of D83 to D86
// ---------------------------------------------------------------------------------------

const ABITO: &str = include_str!("../../../tests/golden/abito/project.json");

/// Rule 5: the rim of the waist may be this much longer than the paper, mm (2π × the
/// thickness: it rides 2 mm off the skin) and as a fraction.
const RIM_SLACK_MM: f32 = 13.0;
const RIM_SLACK: f32 = 0.01;
/// Rule 5 as D84 reads it: the mean height of the rim at rest is within this of its mean
/// height in the pose of M4-T04, mm. By D60 every vertex starts on the point it was cut
/// from, so the pose is the line that was drawn.
const HOME_MM: f32 = 15.0;
/// Rule 6: the warp of a piece that hangs is at most this much longer.
const WARP_MAX: f32 = 0.02;
/// Rule 7: no seam pair is wider open than this, mm.
const PAIR_MAX_MM: f32 = 1.0;
/// Rule 7: the gathered bottom is at most this many times its cord.
const CORD_MAX: f32 = 1.05;

/// The build D77 and D78 fix: 15 mm, equal diagonals, ascending, no compaction (D87 closes
/// rule 8 on `ROUNDS_NONE`).
const D82_BUILD: Build = RULE_1;
/// The same from the pose of M4-T20a (D80): the lengthened hems hung from the body, outside
/// the field of the skin. What the probes on the field of the product start from.
const HUNG: Build = Build {
    hung: true,
    ..RULE_1
};
/// The run D82 fixed: 15 substeps, compression ×0.001, the tapes without weight, 8 s. Since
/// M4-T13a the solve of a tape is always the stable one of D85.
const D82: Run = Run {
    compression: COMPRESSION_SOFT,
    taped: true,
    ..D64
};
/// What D83 and D86 decide: the tapes of the free top loops with the weight of a finished
/// edge, 30 substeps.
const D86_30: Run = Run {
    substeps: 30,
    tape_cloth_mm: BAND_CLOTH_MM,
    ..D82
};
/// The seams and the cords solved twice in a substep.
const TWICE: Tuning = Tuning {
    link_passes: 2,
    ..Tuning::OFF
};
/// What D86 falls back on if 30 substeps do not fit the budget on the GPU: 20, with the
/// seams solved twice.
const D86_20: Run = Run {
    substeps: 20,
    tuning: TWICE,
    ..D86_30
};

/// The runs rules 5 to 7 are read on, the two of D86 first, then the two M4-T07c measured
/// them against: 20 substeps with the seams once, and the 15 substeps D86 rules out.
const DECIDED: [(&str, Run); 4] = [
    ("D86: 30 substeps", D86_30),
    ("D86: 20 substeps, seams twice", D86_20),
    (
        "20 substeps, seams once",
        Run {
            substeps: 20,
            ..D86_30
        },
    ),
    (
        "15 substeps (out by D86)",
        Run {
            substeps: 15,
            ..D86_30
        },
    ),
];

/// The width of calico that weighs `g_m` grams per metre, mm: what M4-T07c called a tape of
/// so many g/m (`BAND_CLOTH_MM` is 19.95).
fn cloth_mm(g_m: f32) -> f32 {
    g_m * 1e3 / Fabric::TELA.density
}

/// What the loops of a garment are, in words.
fn loops_said(worn: &Worn) -> String {
    let loops = &worn.loops;
    let mut said = format!("{} loops", loops.bands.len());
    for (k, band) in loops.bands.iter().enumerate() {
        write!(
            said,
            "; {} of {} vertices over {} seams, {:.1} mm on the paper{}",
            match (loops.cord[k], loops.weighs[k]) {
                (false, _) => "high",
                (true, true) => "cord with weight",
                (true, false) => "cord",
            },
            band.count as usize - loops.seams[k],
            loops.seams[k],
            loops.paper[k],
            if loops.cord[k] {
                format!(
                    " gathered to {:.1}, {:.1} in the pose",
                    band.rest1, band.rest0
                )
            } else {
                String::new()
            },
        )
        .expect("a string");
    }
    if loops.open > 0 {
        write!(said, "; {} segments of free border on no loop", loops.open).expect("a string");
    }
    // Every loop of free border, bare ones too, with the cosine its class is read from.
    for (k, band) in worn.border.bands.iter().enumerate() {
        write!(
            said,
            "; [{:?} {:.1} mm, cosine {:+.3}]",
            worn.border.class[k], band.rest0, worn.border.cosine[k]
        )
        .expect("a string");
    }
    said
}

/// What every probe of rules 5 to 7 looks at while a garment drapes.
struct Draped {
    state: mou_sim::cpu::State,
    rest_s: Option<f32>,
    /// Top speed at the end, mm/s.
    speed: f32,
    /// The most vertices under the skin at the end of a second, and how deep, mm.
    under: (usize, f32),
    ms_per_step: f64,
}

fn draped(worn: &Worn, skin: &Skin, run: &Run) -> Draped {
    let mut under = (0_usize, 0.0_f32);
    let (state, trace) = drape(worn, skin, run, |_, state| {
        let (count, deepest, _) = skin.under(state);
        if count > under.0 {
            under = (count, deepest);
        }
    });
    Draped {
        state,
        rest_s: trace.rest_s,
        speed: trace.speeds.last().expect("a second").0,
        under,
        ms_per_step: trace.ms_per_step,
    }
}

fn rest_said(rest_s: Option<f32>) -> String {
    rest_s.map_or_else(|| format!("> {SECONDS} s"), |t| format!("{t:4.2} s"))
}

/// A row of a probe of rules 5 to 7: which garment, what it is called, how it is draped.
struct Case {
    garment: usize,
    what: &'static str,
    run: Run,
}

/// Rule 5 (D82 as D84 rewrites its height). Wheel skirt at 38, 44 and 54, 8 s from the pose
/// of M4-T04, with the tape on the loop of its waist (since M4-T06b the loop of the garment,
/// `mou_sim::sew::loops`, high by D83; the runs with the weight decided start from the bytes
/// `pack_taped` packs) as heavy as a finished edge (D83). At rest: the rim at most 13 mm and 1%
/// longer than the paper; its mean height within 15 mm of its mean height in the pose; the
/// skirt at most 2% longer (rule 1); no triangle with a thread beyond 20%. The lowest and
/// the highest a vertex of the rim has gone from where it started are printed, with no
/// threshold.
///
/// Read on the two runs of D86 (30 substeps; 20 with the seams twice), and next to them on
/// the runs of [`DECIDED`] and on three controls at 30 substeps: the waist pinned (what a
/// waist that holds leaves to the other parts of the rule), the tape without its weight,
/// and no tape.
///
/// The 38 is expected not to come to rest (D88: a vibration on the centre back seam, in the
/// cleft of the buttocks, to be looked at on the SDF).
#[test]
#[ignore = "a probe: prints a table, minutes"]
fn waist_of_the_wheel_skirt_with_the_tape() {
    let sizes = [38_u32, 44, 54];
    let mut worn = Vec::new();
    let mut skins = Vec::new();
    for size in sizes {
        let engine = garment(RUOTA, size);
        skins.push(Skin::of(&engine));
        worn.push(Worn::of(&engine, &D82_BUILD));
    }
    let mut cases = Vec::new();
    for (what, run) in DECIDED {
        for garment in 0..sizes.len() {
            cases.push(Case { garment, what, run });
        }
    }
    let controls = [
        (
            "control: waist pinned, no tape",
            Run {
                taped: false,
                pin_top: true,
                ..D86_30
            },
        ),
        (
            "control: tape without weight",
            Run {
                tape_cloth_mm: 0.0,
                ..D86_30
            },
        ),
        (
            "control: no tape",
            Run {
                taped: false,
                ..D86_30
            },
        ),
    ];
    for (what, run) in controls {
        for garment in 0..sizes.len() {
            cases.push(Case { garment, what, run });
        }
    }
    let rows = parallel(&cases, |case| {
        let (worn, skin) = (&worn[case.garment], &skins[case.garment]);
        let d = draped(worn, skin, &case.run);
        let s = stretch(worn, &d.state);
        let loops = &worn.loops;
        // The waist: the loop of top stretches (one, on a skirt sewn all round).
        let k = loops.cord.iter().position(|c| !c).expect("a waist");
        let paper = loops.bands[k].rest1;
        let (rim, height) = loops.now(k, &d.state);
        let started = loops.start_y[k];
        let still = d.speed < REST_SPEED_MM_S;
        let rim_ok = rim <= paper * (1.0 + RIM_SLACK) + RIM_SLACK_MM;
        let home_ok = (height - started).abs() <= HOME_MM;
        let pass = still && rim_ok && home_ok && s.length <= STRETCH_MAX && s.over_20 == 0;
        // Vertex by vertex, how far from where it started (D84: written, no threshold).
        let pose = worn.garment.state();
        let gone = loops.ring(k).iter().map(|v| {
            let v = (v & !mou_sim::cpu::BAND_JUMP) as usize;
            d.state.pos[v].y - pose.pos[v].y
        });
        let (low, high) = (
            gone.clone().fold(f32::MAX, f32::min),
            gone.fold(f32::MIN, f32::max),
        );
        let ok = |b: bool| if b { "ok" } else { "NO" };
        let row = format!(
            "{:2} {:30} {:2} sub: rim {:6.1} of {:6.1} mm (×{:.3}, {:+5.1}) {} | height {:6.1}, \
             started {:6.1}: {:+5.1} mm {} (a vertex from {low:+.1} to {high:+.1}) | length \
             {:+5.2}% (worst ring {:+5.2}%) {} | over 20%: {:3} {} | under the skin {} | {:5.1} \
             mm/s, rest {} {} | {:3.0} ms/step => {}",
            sizes[case.garment],
            case.what,
            case.run.substeps,
            rim,
            paper,
            rim / paper,
            rim - paper,
            ok(rim_ok),
            height,
            started,
            height - started,
            ok(home_ok),
            100.0 * s.length,
            100.0 * s.ring_max,
            ok(s.length <= STRETCH_MAX),
            s.over_20,
            ok(s.over_20 == 0),
            d.under.0,
            d.speed,
            rest_said(d.rest_s),
            if still { "ok" } else { "NOT AT REST" },
            d.ms_per_step,
            if pass { "passes" } else { "FAILS" },
        );
        (pass, row)
    });
    println!(
        "gonna-ruota, Tela, {SECONDS} s from the pose, BVH skin, tape of {BAND_CLOTH_MM} mm of \
         cloth per mm ({:.2} g/m). Rule 5 (D84): at rest, rim ≤ paper + {RIM_SLACK_MM} mm + \
         {:.0}%, mean height within {HOME_MM} mm of where it started, length ≤ +2%, no thread \
         over 20%",
        BAND_CLOTH_MM * 1e-3 * Fabric::TELA.density,
        100.0 * RIM_SLACK
    );
    for (k, w) in worn.iter().enumerate() {
        println!(
            "{}: {} vertices, {} triangles; {}",
            sizes[k],
            w.garment.vertex_count(),
            w.garment.triangle_count(),
            loops_said(w)
        );
    }
    for (_, row) in &rows {
        println!("{row}");
    }
    let n = sizes.len();
    println!();
    for (run, (what, _)) in DECIDED.iter().enumerate().take(2) {
        let said: Vec<String> = (0..n)
            .map(|k| {
                format!(
                    "{} {}",
                    sizes[k],
                    if rows[run * n + k].0 {
                        "passes"
                    } else {
                        "FAILS"
                    }
                )
            })
            .collect();
        println!("rule 5, {what}: {}", said.join(", "));
    }
}

/// Rule 6. The dress at 44: the warp of every piece at most 2% longer, the mean over the
/// area of the piece, at rest. Every piece is read as one that hangs, the bodice from the
/// shoulders with the skirt on its waist; the table says each piece. The only loop with a
/// tape is the neckline. Read on the two runs of D86, next to the others of [`DECIDED`]
/// and to the dress without a tape.
#[test]
#[ignore = "a probe: prints a table, minutes"]
fn warp_of_the_dress() {
    let engine = garment(ABITO, 44);
    let skin = Skin::of(&engine);
    let worn = Worn::of(&engine, &D82_BUILD);
    drop(engine);
    let mut cases: Vec<Case> = DECIDED
        .iter()
        .map(|&(what, run)| Case {
            garment: 0,
            what,
            run,
        })
        .collect();
    cases.push(Case {
        garment: 0,
        what: "control: no tape",
        run: Run {
            taped: false,
            ..D86_30
        },
    });
    let rows = parallel(&cases, |case| {
        let d = draped(&worn, &skin, &case.run);
        let s = stretch(&worn, &d.state);
        let links = sewn(&worn, &d.state);
        let warp = warp_by_mesh(&worn, &d.state);
        let worst = warp.iter().copied().fold(f32::MIN, f32::max);
        let still = d.speed < REST_SPEED_MM_S;
        let pass = still && worst <= WARP_MAX;
        let mut row = format!(
            "{:30} {:2} sub: warp of the worst piece {:+5.2}% (of the whole {:+5.2}%) | over \
             20%: {:3}, p99 ×{:.3} | seams widest {:.2} mm | under the skin {} | {:5.1} mm/s, \
             rest {} {} | {:3.0} ms/step => {}\n    by piece:",
            case.what,
            case.run.substeps,
            100.0 * worst,
            100.0 * s.warp,
            s.over_20,
            s.thread_p99,
            links.seam_max,
            d.under.0,
            d.speed,
            rest_said(d.rest_s),
            if still { "ok" } else { "NOT AT REST" },
            d.ms_per_step,
            if pass { "passes" } else { "FAILS" },
        );
        for ((piece, copy, _), w) in worn.meshes.iter().zip(&warp) {
            write!(
                row,
                " {piece}{} {:+.2}%{}",
                if *copy { "'" } else { "" },
                100.0 * w,
                if *w <= WARP_MAX { "" } else { " NO" }
            )
            .expect("a string");
        }
        (pass, row)
    });
    println!(
        "abito 44, Tela, {SECONDS} s from the pose, BVH skin, tape of {BAND_CLOTH_MM} mm of \
         cloth per mm. Rule 6: at rest, the warp of every piece ≤ {:+.0}% (a piece with ' is \
         the mirrored copy)",
        100.0 * WARP_MAX
    );
    println!(
        "{} vertices, {} triangles; {}",
        worn.garment.vertex_count(),
        worn.garment.triangle_count(),
        loops_said(&worn)
    );
    for (k, (piece, copy, _)) in worn.meshes.iter().enumerate() {
        let (low, high, area) = worn.mesh_span[k];
        println!(
            "  piece {piece}{}: starts from {low:.0} to {high:.0} mm, {:.0} cm² on the paper",
            if *copy { "'" } else { "" },
            area / 100.0
        );
    }
    for (_, row) in &rows {
        println!("{row}");
    }
    println!();
    for (run, (what, _)) in DECIDED.iter().enumerate().take(2) {
        println!(
            "rule 6, every piece read as hanging, {what}: {}",
            if rows[run].0 { "passes" } else { "FAILS" }
        );
    }
}

/// What rule 7 reads, part by part.
#[allow(clippy::struct_excessive_bools)] // five answers, not a state
struct SleeveSeen {
    rested: bool,
    under: bool,
    threads: bool,
    pairs: bool,
    bottom: bool,
}

/// Rule 7. The puff sleeve at 44, with a tape as long as the cord on the loop of each
/// gathered bottom (a tape without weight: D83 gives it to the free top loops only): at
/// rest within 5 s, no vertex under the skin, no thread beyond 20%, every seam pair within
/// 1 mm, the bottom at most ×1.05 of its cord. Read on the two runs of D86, next to the
/// others of [`DECIDED`], to 30 substeps with the seams twice and to the sleeve without a
/// tape.
#[test]
#[ignore = "a probe: prints a table, minutes"]
fn sleeve_with_the_tape() {
    let engine = garment(MANICA, 44);
    let skin = Skin::of(&engine);
    let worn = Worn::of(&engine, &D82_BUILD);
    drop(engine);
    let mut cases: Vec<Case> = DECIDED
        .iter()
        .map(|&(what, run)| Case {
            garment: 0,
            what,
            run,
        })
        .collect();
    cases.push(Case {
        garment: 0,
        what: "30 substeps, seams twice",
        run: Run {
            tuning: TWICE,
            ..D86_30
        },
    });
    cases.push(Case {
        garment: 0,
        what: "control: no tape",
        run: Run {
            taped: false,
            ..D86_30
        },
    });
    let rows = parallel(&cases, |case| {
        let d = draped(&worn, &skin, &case.run);
        let s = stretch(&worn, &d.state);
        let links = sewn(&worn, &d.state);
        let loops = &worn.loops;
        // The bottom that is longest against its cord.
        let bottom = (0..loops.bands.len())
            .filter(|&k| loops.cord[k])
            .map(|k| loops.now(k, &d.state).0 / loops.bands[k].rest1)
            .fold(f32::NAN, f32::max);
        let seen = SleeveSeen {
            rested: d.rest_s.is_some_and(|t| t <= REST_MAX_S),
            under: d.under.0 == 0,
            threads: s.over_20 == 0,
            pairs: links.seam_max <= PAIR_MAX_MM,
            // No cord on a loop is no answer, not a pass.
            bottom: bottom <= CORD_MAX,
        };
        let ok = |b: bool| if b { "ok" } else { "NO" };
        let pass = seen.rested && seen.under && seen.threads && seen.pairs && seen.bottom;
        let row = format!(
            "{:30} {:2} sub: rest {} {} | under the skin {} ({:.2} mm) {} | threads over 20%: \
             {:3} {}, under: {:3} (×{:.2}–{:.2}) | widest pair {:.2} mm {}, seam {} of {:.0} \
             and {:.0} mm; mean {:.3} | bottom ×{:.3} of its cord {} (all cords ×{:.3}, ×{:.3} \
             of the paper) | {:5.1} mm/s at the end | {:3.0} ms/step => {}",
            case.what,
            case.run.substeps,
            rest_said(d.rest_s),
            ok(seen.rested),
            d.under.0,
            d.under.1,
            ok(seen.under),
            s.over_20,
            ok(seen.threads),
            s.under_20,
            s.thread_min,
            s.thread_max,
            links.seam_max,
            ok(seen.pairs),
            worn.seam_name
                .get(links.widest_seam as usize)
                .map_or("of a centre closed", String::as_str),
            worn.seam_len
                .get(links.widest_seam as usize)
                .map_or(f64::NAN, |l| l[0]),
            worn.seam_len
                .get(links.widest_seam as usize)
                .map_or(f64::NAN, |l| l[1]),
            links.seam_mean,
            bottom,
            ok(seen.bottom),
            links.cord,
            links.cord_of_paper,
            d.speed,
            d.ms_per_step,
            if pass { "passes" } else { "FAILS" },
        );
        (pass, seen, row)
    });
    println!(
        "corpetto-manica 44, Tela, {SECONDS} s from the pose, BVH skin. Rule 7: rest within \
         {REST_MAX_S} s, none under the skin, no thread over 20%, every pair ≤ {PAIR_MAX_MM} \
         mm, bottom ≤ ×{CORD_MAX} of its cord"
    );
    println!(
        "{} vertices, {} triangles, {} pairs, {} cords; {}",
        worn.garment.vertex_count(),
        worn.garment.triangle_count(),
        worn.pairs,
        worn.cords,
        loops_said(&worn)
    );
    for (_, _, row) in &rows {
        println!("{row}");
    }
    println!();
    for (run, (what, _)) in DECIDED.iter().enumerate().take(2) {
        let (pass, seen, _) = &rows[run];
        let ok = |b: bool| if b { "ok" } else { "NO" };
        println!(
            "rule 7, {what}: {} (rest {}, under the skin {}, threads {}, pairs {}, bottom {})",
            if *pass { "passes" } else { "FAILS" },
            ok(seen.rested),
            ok(seen.under),
            ok(seen.threads),
            ok(seen.pairs),
            ok(seen.bottom),
        );
    }
}

// ---------------------------------------------------------------------------------------
// M4-T07c: why the waist does not hold
// ---------------------------------------------------------------------------------------

/// How round the trunk is from above the waist to the hips at 38, 44 and 54: the line of the
/// skin, the band pulled taut round it, and the slope of the hips (how much the radius of
/// a circle as long grows per mm going down).
#[test]
#[ignore = "a probe: prints a table"]
fn girths_round_the_waist() {
    for size in [38_u32, 44, 54] {
        let engine = garment(RUOTA, size);
        let skin = Skin::of(&engine);
        let worn = Worn::of(&engine, &D82_BUILD);
        let k = worn.loops.cord.iter().position(|c| !c).expect("a waist");
        let (paper, start) = (worn.loops.bands[k].rest1, worn.loops.start_y[k]);
        let state = worn.garment.state();
        let (rim, _) = worn.loops.now(k, &state);
        let waist = skin.narrowest(start);
        // What the rim and the skirt weigh in calico: `pos.w` is an inverse area.
        let density = Fabric::TELA.density * 1e-6;
        let grams = |w: f32| if w > 0.0 { density / w } else { 0.0 };
        let rim_g: f32 = worn
            .loops
            .ring(k)
            .iter()
            .map(|v| grams(state.pos[(v & !mou_sim::cpu::BAND_JUMP) as usize].w))
            .sum();
        let all_g: f32 = state.pos.iter().map(|p| grams(p.w)).sum();
        println!(
            "{size}: rim {paper:.1} mm on the paper, {rim:.1} in the pose at y {start:.1}; \
             narrowest at y {waist:.0}: {:.1} mm ({:.1} taut); the vertices of the rim weigh \
             {rim_g:.2} g, the skirt {all_g:.0} g",
            skin.girth(waist),
            skin.girth_taut(waist)
        );
        let mut y = waist + 40.0;
        while y >= waist - 200.0 {
            let (here, below) = (skin.girth(y), skin.girth(y - 10.0));
            println!(
                "  y {y:6.0} ({:+4.0}): {here:7.1} mm, taut {:7.1}, slope to 10 mm below {:+.3}",
                y - waist,
                skin.girth_taut(y),
                (below - here) / (std::f32::consts::TAU * 10.0)
            );
            y -= 10.0;
        }
    }
}

/// M4-T07c: the waist of the wheel skirt at 44 against the substeps, without a tape, with
/// the tape without weight (as long as the paper, and as long as the shell it rides on) and
/// with the weight of D83: what the cloth alone does as the solver converges, and that the
/// excess a tape needs goes down as `dt²` while a tape cut at its limit slides.
#[test]
#[ignore = "a probe: prints a table, minutes"]
fn waist_against_the_substeps() {
    let engine = garment(RUOTA, 44);
    let skin = Skin::of(&engine);
    let worn = Worn::of(&engine, &D82_BUILD);
    drop(engine);
    let shell = std::f32::consts::TAU * CLOTH_THICKNESS_MM;
    let mut cases: Vec<(&'static str, Run)> = Vec::new();
    for substeps in [15, 30, 60, 120, 240] {
        cases.push((
            "no tape",
            Run {
                taped: false,
                substeps,
                ..D82
            },
        ));
    }
    for substeps in [15, 30, 60, 120] {
        cases.push(("tape without weight", Run { substeps, ..D82 }));
        cases.push((
            "tape without weight, + 2π·2",
            Run {
                substeps,
                tape_slack_mm: shell,
                ..D82
            },
        ));
        cases.push(("tape of D83", Run { substeps, ..D86_30 }));
    }
    let k = worn.loops.cord.iter().position(|c| !c).expect("a waist");
    let paper = worn.loops.bands[k].rest1;
    let rows = parallel(&cases, |(what, run)| {
        let d = draped(&worn, &skin, run);
        let s = stretch(&worn, &d.state);
        let (rim, height) = worn.loops.now(k, &d.state);
        format!(
            "{what:28} {:3} sub: rim {rim:6.1} mm (×{:.3}, {:+6.1} on the paper), {:+6.1} mm \
             from where it started | length {:+5.2}%, over 20%: {:3} | {:7.1} mm/s, rest {}",
            run.substeps,
            rim / paper,
            rim - paper,
            height - worn.loops.start_y[k],
            100.0 * s.length,
            s.over_20,
            d.speed,
            rest_said(d.rest_s),
        )
    });
    println!(
        "gonna-ruota 44, D82 but for the substeps and the weight; rim {paper:.1} mm on the paper"
    );
    for row in rows {
        println!("{row}");
    }
}

/// The passes [`RimSeen`] tells apart, in the order of a substep.
const PASSES: [Pass; 6] = [
    Pass::Predict,
    Pass::Strain,
    Pass::Bend,
    Pass::Links,
    Pass::Bands,
    Pass::Collide,
];

/// What a window of frames looked like on the rim, summed over its substeps and vertices.
#[derive(Clone, Debug, Default)]
struct RimWindow {
    substeps: f64,
    /// Per pass: how far it moved a vertex along the normal of the skin (out is positive)
    /// and down the slope of the skin, mm, and the length of the loop after it.
    out: [f64; 6],
    down: [f64; 6],
    length: [f64; 6],
    /// Before the skin: vertices inside the shell, how deep, how far along the skin they
    /// have moved in the substep, how much of that friction can take (`μ·depth`), how many
    /// stick and how far the others slide down.
    inside: f64,
    depth: f64,
    along: f64,
    grip: f64,
    stuck: f64,
    slid_down: f64,
    /// The farthest the tape moved a vertex in a substep, mm (the largest in the window).
    tape_far: f64,
    /// Mean height of the rim, and mean and least slope of the skin under it (`tan`: the
    /// radius gained per mm going down; negative where the body narrows downwards).
    height: f64,
    slope: f64,
    slope_min: f64,
}

/// Looks at the loop of a waist pass by pass (M4-T07c).
struct RimSeen<'a> {
    skin: &'a Skin,
    ring: Vec<usize>,
    /// Whether the step from vertex `k` to the next crosses a seam.
    jump: Vec<bool>,
    friction: f32,
    windows: Vec<(u32, u32)>,
    rows: Vec<RimWindow>,
    normal: Vec<Vec3>,
    downhill: Vec<Vec3>,
    before: Vec<Vec3>,
    before_disp: Vec<Vec3>,
}

impl<'a> RimSeen<'a> {
    fn new(skin: &'a Skin, worn: &Worn, k: usize, friction: f32, windows: &[(u32, u32)]) -> Self {
        let ring = worn.loops.ring(k);
        let n = ring.len();
        Self {
            skin,
            ring: ring
                .iter()
                .map(|v| (v & !mou_sim::cpu::BAND_JUMP) as usize)
                .collect(),
            jump: ring
                .iter()
                .map(|v| v & mou_sim::cpu::BAND_JUMP != 0)
                .collect(),
            friction,
            windows: windows.to_vec(),
            rows: vec![RimWindow::default(); windows.len()],
            normal: vec![Vec3::ZERO; n],
            downhill: vec![Vec3::ZERO; n],
            before: vec![Vec3::ZERO; n],
            before_disp: vec![Vec3::ZERO; n],
        }
    }

    fn length(&self, state: &mou_sim::cpu::State) -> f64 {
        let n = self.ring.len();
        (0..n)
            .filter(|&k| !self.jump[k])
            .map(|k| {
                f64::from(
                    state.pos[self.ring[k]]
                        .truncate()
                        .distance(state.pos[self.ring[(k + 1) % n]].truncate()),
                )
            })
            .sum()
    }

    fn see(&mut self, frame: u32, pass: Pass, state: &mou_sim::cpu::State) {
        let Some(w) = self
            .windows
            .iter()
            .position(|&(from, to)| (from..=to).contains(&frame))
        else {
            return;
        };
        let n = self.ring.len();
        if pass == Pass::Start {
            let row = &mut self.rows[w];
            row.substeps += 1.0;
            let mut least = f64::MAX;
            for k in 0..n {
                let p = state.pos[self.ring[k]].truncate();
                let (_, normal) = mou_sim::cpu::Collider::sample(self.skin, p);
                self.normal[k] = normal;
                self.downhill[k] = (normal * normal.y - Vec3::Y).normalize_or_zero();
                self.before[k] = p;
                let slope = f64::from(normal.y / (1.0 - normal.y * normal.y).max(1e-6).sqrt());
                row.height += f64::from(p.y) / n as f64;
                row.slope += slope / n as f64;
                least = least.min(slope);
            }
            row.slope_min += least;
            return;
        }
        let at = PASSES.iter().position(|p| *p == pass).expect("a pass");
        let length = self.length(state);
        let row = &mut self.rows[w];
        row.length[at] += length;
        for k in 0..n {
            let p = state.pos[self.ring[k]].truncate();
            let moved = p - self.before[k];
            row.out[at] += f64::from(moved.dot(self.normal[k])) / n as f64;
            row.down[at] += f64::from(moved.dot(self.downhill[k])) / n as f64;
            if pass == Pass::Bands {
                row.tape_far = row.tape_far.max(f64::from(moved.length()));
            }
            self.before[k] = p;
        }
        if pass == Pass::Collide {
            // What the skin found: read on the state it was given.
            for k in 0..n {
                let p =
                    self.before[k] - (state.disp[self.ring[k]].truncate() - self.before_disp[k]);
                let (distance, normal) = mou_sim::cpu::Collider::sample(self.skin, p);
                let depth = CLOTH_THICKNESS_MM - distance;
                if depth <= 0.0 {
                    continue;
                }
                let moved = self.before_disp[k] + normal * depth;
                let along = moved - normal * moved.dot(normal);
                let grip = self.friction * depth;
                row.inside += 1.0 / n as f64;
                row.depth += f64::from(depth) / n as f64;
                row.along += f64::from(along.length()) / n as f64;
                row.grip += f64::from(grip) / n as f64;
                if along.length() <= grip {
                    row.stuck += 1.0 / n as f64;
                } else {
                    let slide = along * (1.0 - grip / along.length());
                    row.slid_down += f64::from(slide.dot(self.downhill[k])) / n as f64;
                }
            }
        } else {
            for k in 0..n {
                self.before_disp[k] = state.disp[self.ring[k]].truncate();
            }
        }
    }

    /// One line per window: where the rim is and what the tape and the skin do to it.
    fn series(&self, paper: f32) -> String {
        let mut said = String::new();
        let at = |pass: Pass| PASSES.iter().position(|p| *p == pass).expect("a pass");
        let (links, bands, skin) = (at(Pass::Links), at(Pass::Bands), at(Pass::Collide));
        for (&(from, to), row) in self.windows.iter().zip(&self.rows) {
            let s = row.substeps.max(1.0);
            let paper = f64::from(paper);
            writeln!(
                said,
                "  frames {from:3}–{to:3}: y {:7.1}, slope {:+.3} | loop less paper: before the \
                 tape {:+8.2}, after {:+8.2}, after the skin {:+8.2} | tape: out {:+.3}, down \
                 {:+.3}, farthest {:6.2} | skin: out {:+.3}, down {:+.3}, {:3.0}% inside, \
                 {:3.0}% stick | net down {:+.4}",
                row.height / s,
                row.slope / s,
                row.length[links] / s - paper,
                row.length[bands] / s - paper,
                row.length[skin] / s - paper,
                row.out[bands] / s,
                row.down[bands] / s,
                row.tape_far,
                row.out[skin] / s,
                row.down[skin] / s,
                100.0 * row.inside / s,
                100.0 * row.stuck / s,
                row.down.iter().sum::<f64>() / s,
            )
            .expect("a string");
        }
        said
    }

    fn said(&self, paper: f32) -> String {
        let mut said = String::new();
        for (&(from, to), row) in self.windows.iter().zip(&self.rows) {
            let s = row.substeps.max(1.0);
            writeln!(
                said,
                "  frames {from}–{to}: rim at y {:.1}, skin under it slopes {:+.3} on the mean \
                 (least {:+.3}); per substep and vertex, mm (out of the skin, down the slope) \
                 and the loop after the pass less the paper ({paper:.1}):",
                row.height / s,
                row.slope / s,
                row.slope_min / s,
            )
            .expect("a string");
            for (at, pass) in PASSES.iter().enumerate() {
                writeln!(
                    said,
                    "    {:8} out {:+8.4}  down {:+8.4}  loop {:+8.2}",
                    format!("{pass:?}"),
                    row.out[at] / s,
                    row.down[at] / s,
                    row.length[at] / s - f64::from(paper),
                )
                .expect("a string");
            }
            let down: f64 = row.down.iter().sum();
            writeln!(
                said,
                "    net down {:+.4} mm per substep; before the skin {:.0}% of the rim is \
                 inside the shell, {:.3} mm deep on the mean, moved {:.3} mm along the skin, \
                 friction can take {:.3}: {:.0}% stick, the others slide {:+.4} mm down",
                down / s,
                100.0 * row.inside / s,
                row.depth / s,
                row.along / s,
                row.grip / s,
                100.0 * row.stuck / s,
                row.slid_down / s,
            )
            .expect("a string");
        }
        said
    }
}

/// The windows of frames [`passes_on_the_waist`] looks at: the first frame, the growth,
/// its end, and after.
const RIM_WINDOWS: [(u32, u32); 7] = [
    (1, 1),
    (2, 6),
    (31, 36),
    (85, 90),
    (121, 126),
    (181, 186),
    (301, 306),
];

/// What each pass of a substep does to the rim of the waist of the wheel skirt at 44, on
/// the runs of [`waist_variants`]: where the correction of the tape goes.
#[test]
#[ignore = "a probe: prints a table, a minute"]
fn passes_on_the_waist() {
    let engine = garment(RUOTA, 44);
    let skin = Skin::of(&engine);
    let worn = Worn::of(&engine, &D82_BUILD);
    drop(engine);
    let k = worn.loops.cord.iter().position(|c| !c).expect("a waist");
    let paper = worn.loops.bands[k].rest1;
    let cases = waist_variants();
    let rows = parallel(&cases, |(what, run)| {
        let mut seen = RimSeen::new(&skin, &worn, k, run.fabric.friction, &RIM_WINDOWS);
        let (state, _) = drape_seen(
            &worn,
            &skin,
            run,
            |_, _| {},
            Some(&mut |frame, pass, state| seen.see(frame, pass, state)),
        );
        let (rim, height) = worn.loops.now(k, &state);
        format!(
            "{what}: after {SECONDS} s the rim is {rim:.1} mm (×{:.3}) at y {height:.1}\n{}",
            rim / paper,
            seen.said(paper)
        )
    });
    for row in rows {
        println!("{row}");
    }
}

/// The same frame by frame for the first second, one line a frame: how the waist is lost.
#[test]
#[ignore = "a probe: prints a table, a minute"]
fn first_frames_of_the_waist() {
    let engine = garment(RUOTA, 44);
    let skin = Skin::of(&engine);
    let worn = Worn::of(&engine, &D82_BUILD);
    drop(engine);
    let k = worn.loops.cord.iter().position(|c| !c).expect("a waist");
    let paper = worn.loops.bands[k].rest1;
    let mut windows: Vec<(u32, u32)> = (1..=30).map(|f| (f, f)).collect();
    windows.extend((31..=120).step_by(6).map(|f| (f, f + 5)));
    let cases = waist_variants();
    let rows = parallel(&cases, |(what, run)| {
        let mut seen = RimSeen::new(&skin, &worn, k, run.fabric.friction, &windows);
        let (state, _) = drape_seen(
            &worn,
            &skin,
            run,
            |_, _| {},
            Some(&mut |frame, pass, state| seen.see(frame, pass, state)),
        );
        let (rim, height) = worn.loops.now(k, &state);
        format!(
            "{what}: after {SECONDS} s the rim is {rim:.1} mm (×{:.3}) at y {height:.1}\n{}",
            rim / paper,
            seen.series(paper)
        )
    });
    for row in rows {
        println!("{row}");
    }
}

/// The rim of the waist vertex by vertex at the end of a drape: where each is, how far from
/// the shell of the skin, how the loop turns there and what the skin is like under it.
fn rim_said(worn: &Worn, skin: &Skin, k: usize, state: &mou_sim::cpu::State) -> String {
    let ring = worn.loops.ring(k);
    let n = ring.len();
    let at = |i: usize| state.pos[(ring[i % n] & !mou_sim::cpu::BAND_JUMP) as usize].truncate();
    let mut said = String::new();
    for i in 0..n {
        let jump = |j: usize| ring[j % n] & mou_sim::cpu::BAND_JUMP != 0;
        let p = at(i);
        let (distance, normal) = mou_sim::cpu::Collider::sample(skin, p);
        // The sides next to the vertex, each taken beyond the seam if it is one.
        let before = if jump(i + n - 1) {
            i + n - 2
        } else {
            i + n - 1
        };
        let after = if jump(i) { i + 1 } else { i };
        let t_in = (at(before + 1) - at(before)).normalize_or_zero();
        let t_out = (at(after + 1) - at(after)).normalize_or_zero();
        let turn = t_in - t_out;
        writeln!(
            said,
            "    {i:2}{} x {:7.1} y {:7.1} z {:7.1} | {:+6.2} mm off the shell | side {:5.1} | \
             turns {:.3} ({:+.3} into the skin, {:+.3} up) | skin slopes {:+.3} | {:6.1} mm/s",
            if jump(i) { "~" } else { " " },
            p.x,
            p.y,
            p.z,
            distance - CLOTH_THICKNESS_MM,
            at(i + 1).distance(p),
            turn.length(),
            turn.dot(normal),
            turn.y,
            normal.y / (1.0 - normal.y * normal.y).max(1e-6).sqrt(),
            state.vel[(ring[i] & !mou_sim::cpu::BAND_JUMP) as usize]
                .truncate()
                .length(),
        )
        .expect("a string");
    }
    said
}

/// Where a garment is not yet as rule 5 wants it: its fastest vertices and its triangles
/// with a thread beyond 20%, each with how far from the top of its piece it is on the paper.
fn faults_said(worn: &Worn, skin: &Skin, state: &mou_sim::cpu::State) -> String {
    let cloth = worn.garment.cloth();
    let mut sewn = vec![false; state.len()];
    for link in cloth.links {
        sewn[link.a as usize] = true;
        sewn[link.b as usize] = true;
    }
    let mut said = String::new();
    // The distance from the top of a vertex: that of the nearest of its triangles.
    let mut from_top = vec![f32::MAX; state.len()];
    for (t, corners) in cloth.tris.as_chunks::<3>().0.iter().enumerate() {
        for &v in corners {
            from_top[v as usize] = from_top[v as usize].min(worn.from_top[t]);
        }
    }
    let mut fast: Vec<(f32, usize)> = state
        .vel
        .iter()
        .enumerate()
        .map(|(v, vel)| (vel.truncate().length(), v))
        .collect();
    fast.sort_unstable_by(|a, b| b.0.total_cmp(&a.0));
    let moving = fast.iter().filter(|f| f.0 >= REST_SPEED_MM_S).count();
    write!(
        said,
        "    {moving} vertices over {REST_SPEED_MM_S} mm/s; the fastest:"
    )
    .expect("a string");
    for &(speed, v) in fast.iter().take(6) {
        let p = state.pos[v].truncate();
        let (distance, _) = mou_sim::cpu::Collider::sample(skin, p);
        write!(
            said,
            " {speed:.0} mm/s at ({:.0}, {:.0}, {:.0}), {:.0} mm from the top, {}{};",
            p.x,
            p.y,
            p.z,
            from_top[v],
            if distance > 1e6 {
                "far from the skin".to_owned()
            } else {
                format!("{:+.2} mm off the shell", distance - CLOTH_THICKNESS_MM)
            },
            if sewn[v] { ", on a seam" } else { "" },
        )
        .expect("a string");
    }
    let mut over: Vec<(f32, f32, f32)> = (0..cloth.tris.len() / 3)
        .filter(|&t| cloth.tri_rest[t].inv_area > 0.0)
        .filter_map(|t| {
            let [weft, warp, _] = mou_sim::cpu::stretch_of(state, &cloth, t);
            (weft.max(warp) > 1.2).then_some((worn.from_top[t], weft, warp))
        })
        .collect();
    over.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
    write!(said, "\n    {} triangles beyond 20%:", over.len()).expect("a string");
    for (from, weft, warp) in over.iter().take(12) {
        write!(said, " ×{weft:.2} weft ×{warp:.2} warp at {from:.0} mm;").expect("a string");
    }
    said.push('\n');
    said
}

/// The rim of the waist vertex by vertex after 8 s, and what is still moving or stretched,
/// for the waist pinned and for the tape of D83 on the runs of D86 (what keeps the 38
/// awake, D88), and next to them the tape of M4-T07c that was twice as heavy and the one
/// as long as the shell.
#[test]
#[ignore = "a probe: prints a table, a minute"]
fn rim_of_the_waist_vertex_by_vertex() {
    let shell = std::f32::consts::TAU * CLOTH_THICKNESS_MM;
    let sizes = [38_u32, 44, 54];
    let mut worn = Vec::new();
    let mut skins = Vec::new();
    for size in sizes {
        let engine = garment(RUOTA, size);
        skins.push(Skin::of(&engine));
        worn.push(Worn::of(&engine, &D82_BUILD));
    }
    let mut cases: Vec<(usize, &'static str, Run)> = Vec::new();
    for garment in 0..sizes.len() {
        cases.push((
            garment,
            "waist pinned, no tape, 30 substeps",
            Run {
                taped: false,
                pin_top: true,
                ..D86_30
            },
        ));
        cases.push((garment, "tape of D83, 30 substeps", D86_30));
        cases.push((garment, "tape of D83, 20 substeps, seams twice", D86_20));
        cases.push((
            garment,
            "tape of 40 g/m, 15 substeps",
            Run {
                tape_cloth_mm: cloth_mm(40.0),
                ..D82
            },
        ));
        cases.push((
            garment,
            "tape of D83 + 2π·2, 15 substeps",
            Run {
                tape_cloth_mm: BAND_CLOTH_MM,
                tape_slack_mm: shell,
                ..D82
            },
        ));
    }
    let rows = parallel(&cases, |(garment, what, run)| {
        let (worn, skin) = (&worn[*garment], &skins[*garment]);
        let k = worn.loops.cord.iter().position(|c| !c).expect("a waist");
        let paper = worn.loops.bands[k].rest1;
        let (state, _) = drape(worn, skin, run, |_, _| {});
        let (rim, height) = worn.loops.now(k, &state);
        format!(
            "{} {what}: after {SECONDS} s the rim is {rim:.1} mm (×{:.3}) at y {height:.1}\n{}{}",
            sizes[*garment],
            rim / paper,
            faults_said(worn, skin, &state),
            rim_said(worn, skin, k, &state)
        )
    });
    for row in rows {
        println!("{row}");
    }
}

/// The runs compared on the waist pass by pass: no tape, the tape without weight as long
/// as the paper and as long as the shell, and the tape with its weight at 15 substeps (two
/// weights) and on the two runs of D86.
fn waist_variants() -> Vec<(&'static str, Run)> {
    let slack = std::f32::consts::TAU * CLOTH_THICKNESS_MM;
    vec![
        ("tape without weight (D82)", D82),
        (
            "no tape",
            Run {
                taped: false,
                ..D82
            },
        ),
        (
            "tape without weight, + 2π·2 mm",
            Run {
                tape_slack_mm: slack,
                ..D82
            },
        ),
        (
            "tape of D83, 15 substeps",
            Run {
                tape_cloth_mm: BAND_CLOTH_MM,
                ..D82
            },
        ),
        (
            "tape of 40 g/m, 15 substeps",
            Run {
                tape_cloth_mm: cloth_mm(40.0),
                ..D82
            },
        ),
        ("tape of D83, 30 substeps (D86)", D86_30),
        ("tape of D83, 20 substeps, seams twice (D86)", D86_20),
    ]
}

// ---------------------------------------------------------------------------------------
// Rule 3
// ---------------------------------------------------------------------------------------

/// Distance of `p` from the faces `accept` takes, mm, and the nearest point's face.
fn reach(skin: &Skin, p: Vec3, accept: impl FnMut(FaceId) -> bool) -> (f32, FaceId) {
    skin.signed(p, f32::INFINITY, accept)
        .map_or((f32::INFINITY, FaceId(0)), |(d, _, f)| (d.abs(), f))
}

/// Rule 3. The passage between a hand or a forearm and the rest of the body (trunk and
/// legs: the faces of no zone) at the nine sizes, and whether a reference garment goes
/// through it where it is narrower than 15 mm.
///
/// A vertex of a garment in its pose (2 mm off the working surface) is "in a passage" as
/// wide as its distance from the nearest hand or forearm plus its distance from the trunk
/// and the legs: under 15 mm the cloth has no room between the two skins (2 mm on each
/// side and a cell of the distance field of 6 mm). The forearm is the part of the arm zone
/// beyond the elbow landmark, towards the wrist.
#[test]
#[ignore = "a probe: prints a table, a minute"]
fn gaps_of_hands_and_forearms() {
    println!(
        "size: gap hand–body, forearm–body (mm, at height y) | per garment: narrowest \
         passage a vertex of the pose is in, mm (vertices in one under {GAP_MIN_MM} mm)"
    );
    let sizes = [38_u32, 40, 42, 44, 46, 48, 50, 52, 54];
    let rows = parallel(&sizes, |&size| {
        let mut row = String::new();
        let mut any = false;
        for (k, (name, json)) in MIRRORED.iter().enumerate() {
            let engine = garment(json, size);
            let skin = Skin::of(&engine);
            let body = &engine.scene().body;
            let (elbow, wrist) = (
                Vec3::from(body.landmark(LandmarkKey::ElbowL)),
                Vec3::from(body.landmark(LandmarkKey::WristL)),
            );
            let along = (wrist - elbow).normalize();
            // Per face: 1 hand, 2 forearm, 0 trunk and legs, 3 the rest (head, feet,
            // upper arms).
            let kind: Vec<u8> = (0..skin.topo.face_count())
                .map(|f| {
                    let zone = skin.zones[f as usize];
                    if zone == FaceZone::HAND {
                        return 1;
                    }
                    if zone == FaceZone::NONE {
                        return 0;
                    }
                    if zone != FaceZone::ARM {
                        return 3;
                    }
                    let [a, b, c] = skin
                        .topo
                        .face_positions(FaceId(f), &skin.pos)
                        .expect("a face");
                    let centre = Vec3::from((a + b + c) / 3.0);
                    // The right arm is the mirror image of the left.
                    let left = Vec3::new(centre.x.abs(), centre.y, centre.z);
                    if (left - elbow).dot(along) > 0.0 {
                        2
                    } else {
                        3
                    }
                })
                .collect();
            if k == 0 {
                // The body alone: from every vertex of a hand, of a forearm.
                let mut gaps = [(f32::INFINITY, 0.0_f32); 2];
                for f in 0..skin.topo.face_count() {
                    let limb = kind[f as usize];
                    if limb != 1 && limb != 2 {
                        continue;
                    }
                    for v in skin.topo.face_vertices(FaceId(f)) {
                        let p = Vec3::from(skin.pos[v.0 as usize]);
                        let (d, _) = reach(&skin, p, |g| kind[g.0 as usize] == 0);
                        let gap = &mut gaps[limb as usize - 1];
                        if d < gap.0 {
                            *gap = (d, p.y);
                        }
                    }
                }
                row = format!(
                    "{size}: hand {:5.1} (y {:4.0}), forearm {:5.1} (y {:4.0}) |",
                    gaps[0].0, gaps[0].1, gaps[1].0, gaps[1].1
                );
            }
            let worn = Worn::of(&engine, &PLAN);
            let (mut narrowest, mut inside) = (f32::INFINITY, 0_usize);
            for p in &worn.garment.positions {
                let p = Vec3::new(p[0], p[1], p[2]);
                let (limb, _) = reach(&skin, p, |g| matches!(kind[g.0 as usize], 1 | 2));
                let (rest, _) = reach(&skin, p, |g| kind[g.0 as usize] == 0);
                narrowest = narrowest.min(limb + rest);
                inside += usize::from(limb + rest < GAP_MIN_MM);
            }
            any |= inside > 0;
            write!(row, " {name} {narrowest:5.1} ({inside})").expect("a string");
        }
        (any, row)
    });
    for (_, row) in &rows {
        println!("{row}");
    }
    if rows.iter().any(|r| r.0) {
        println!("a reference garment goes through a passage under {GAP_MIN_MM} mm: R5");
    } else {
        println!("no reference garment goes through a passage under {GAP_MIN_MM} mm");
    }
}

// ---------------------------------------------------------------------------------------
// M4-T14b: rest on the distance field
// ---------------------------------------------------------------------------------------

/// What answers the collider of a run: the exact skin (the BVH of the probes so far) or the
/// field the product collides with (`mou_sim::sdf::SdfGrid`, trilinear on a grid of 6 mm),
/// on its two lattices (D92): the one delivered, half a step off along x so that the plane
/// of symmetry is halfway between two planes of nodes, and the one with nodes on the plane.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Field {
    Bvh,
    SdfHalf,
    SdfPlane,
}

/// Criterion 2 of the milestone, as D91 reads it: no vertex at rest nearer to the exact
/// skin than this, mm.
const NEAREST_MIN_MM: f32 = 0.5;

/// Frames at the end of a run in which the vertices still fast are looked at: its last
/// second.
const WATCH_FRAMES: u32 = 60;
/// A vertex is counted inside the shell of the cloth when the exact skin is nearer than the
/// thickness less this, mm: the exact collider leaves a vertex on the shell to 1e-4.
const SHELL_SLACK_MM: f32 = 0.01;
/// Within this of the plane of symmetry a vertex is "on the midline", mm: a cell and a half
/// of the field (its nodes are 3 mm either side of the plane, and its slope jumps there).
const MIDLINE_MM: f32 = 9.0;
/// Fast vertices listed one by one.
const LISTED: usize = 12;
/// The passes of a substep that move a vertex, in order.
const MOVING: [Pass; 6] = [
    Pass::Predict,
    Pass::Strain,
    Pass::Bend,
    Pass::Links,
    Pass::Bands,
    Pass::Collide,
];
const MOVING_NAMES: [&str; 6] = ["predict", "strain", "bend", "links", "bands", "collide"];

/// What every pass does to every vertex over the last [`WATCH_FRAMES`] frames of a run, and
/// how fast each vertex is at the end of each of them.
///
/// The displacement of a substep is the sum of what its six passes add. Along its direction
/// `d̂` each pass has a share `Δ_pass · d̂`, and the shares add up to its length: that is
/// where the velocity of the vertex comes from, pass by pass (`predict` is what it had
/// already, and gravity). `size` is `|Δ_pass|` whatever its direction: two passes that undo
/// each other are large there and small along `d̂`.
struct Watch {
    from_frame: u32,
    /// Duration of a substep, s.
    dt: f32,
    before: Vec<Vec3>,
    start: Vec<Vec3>,
    step: [Vec<Vec3>; 6],
    along: Vec<[f64; 6]>,
    size: Vec<[f64; 6]>,
    /// Per vertex, against the push of the skin: `Σ Δ_pass · Δ_collide` and
    /// `Σ |Δ_pass| |Δ_collide|` for the five passes before it.
    against: Vec<[(f64, f64); 5]>,
    net: Vec<f64>,
    substeps: u32,
    /// Per vertex: frames of the window it ends at [`REST_SPEED_MM_S`] or faster, its top
    /// speed at the end of one, and the sum of them.
    over: Vec<u32>,
    top: Vec<f32>,
    sum: Vec<f64>,
    frames: u32,
    last_frame: u32,
}

impl Watch {
    fn new(vertices: usize, run: &Run) -> Self {
        Self {
            from_frame: 60 * run.seconds - WATCH_FRAMES + 1,
            dt: 1.0 / (60.0 * run.substeps as f32),
            before: vec![Vec3::ZERO; vertices],
            start: vec![Vec3::ZERO; vertices],
            step: std::array::from_fn(|_| vec![Vec3::ZERO; vertices]),
            along: vec![[0.0; 6]; vertices],
            size: vec![[0.0; 6]; vertices],
            against: vec![[(0.0, 0.0); 5]; vertices],
            net: vec![0.0; vertices],
            substeps: 0,
            over: vec![0; vertices],
            top: vec![0.0; vertices],
            sum: vec![0.0; vertices],
            frames: 0,
            last_frame: 0,
        }
    }

    /// The velocities of `state` are those at the end of a frame of the window.
    fn frame_ended(&mut self, state: &mou_sim::cpu::State) {
        self.frames += 1;
        for (v, vel) in state.vel.iter().enumerate() {
            let speed = vel.truncate().length();
            self.over[v] += u32::from(speed >= REST_SPEED_MM_S);
            self.top[v] = self.top[v].max(speed);
            self.sum[v] += f64::from(speed);
        }
    }

    fn see(&mut self, frame: u32, pass: Pass, state: &mou_sim::cpu::State) {
        if frame < self.from_frame {
            return;
        }
        if pass == Pass::Start {
            // The first substep of a frame sees the velocities the frame before ended with.
            if frame != self.last_frame {
                if frame > self.from_frame {
                    self.frame_ended(state);
                }
                self.last_frame = frame;
            }
            for (v, p) in state.pos.iter().enumerate() {
                self.before[v] = p.truncate();
                self.start[v] = p.truncate();
            }
            return;
        }
        let k = MOVING.iter().position(|p| *p == pass).expect("a pass");
        for (v, p) in state.pos.iter().enumerate() {
            let p = p.truncate();
            self.step[k][v] = p - self.before[v];
            self.before[v] = p;
        }
        if pass != Pass::Collide {
            return;
        }
        self.substeps += 1;
        for v in 0..state.len() {
            let moved = self.before[v] - self.start[v];
            let length = moved.length();
            let along = if length > 0.0 {
                moved / length
            } else {
                Vec3::ZERO
            };
            self.net[v] += f64::from(length);
            let push = self.step[5][v];
            for k in 0..6 {
                let step = self.step[k][v];
                self.along[v][k] += f64::from(step.dot(along));
                self.size[v][k] += f64::from(step.length());
                if k < 5 {
                    self.against[v][k].0 += f64::from(step.dot(push));
                    self.against[v][k].1 += f64::from(step.length() * push.length());
                }
            }
        }
    }

    /// Per pass, for the vertices of `set`: the share of their velocity along the way they
    /// move and the size of what the pass does, mm/s, on the mean over vertices and
    /// substeps; and the cosine of what the pass does against the push of the skin.
    fn shares(&self, set: &[usize]) -> ([f64; 6], [f64; 6], [f64; 5]) {
        let scale = 1.0 / (f64::from(self.substeps.max(1)) * f64::from(self.dt));
        let n = set.len().max(1) as f64;
        let (mut along, mut size) = ([0.0; 6], [0.0; 6]);
        let mut against = [(0.0, 0.0); 5];
        for &v in set {
            for k in 0..6 {
                along[k] += self.along[v][k] * scale / n;
                size[k] += self.size[v][k] * scale / n;
                if k < 5 {
                    against[k].0 += self.against[v][k].0;
                    against[k].1 += self.against[v][k].1;
                }
            }
        }
        (
            along,
            size,
            against.map(|(dot, norm)| if norm > 0.0 { dot / norm } else { 0.0 }),
        )
    }
}

fn shares_said(watch: &Watch, set: &[usize]) -> String {
    let (along, size, against) = watch.shares(set);
    let mut said = String::from("along the way it moves, mm/s:");
    for k in 0..6 {
        write!(said, " {} {:+.1}", MOVING_NAMES[k], along[k]).expect("a string");
    }
    said.push_str(" | size, mm/s:");
    for k in 0..6 {
        write!(said, " {} {:.1}", MOVING_NAMES[k], size[k]).expect("a string");
    }
    said.push_str(" | cosine with the push of the skin:");
    for k in 0..5 {
        write!(said, " {} {:+.2}", MOVING_NAMES[k], against[k]).expect("a string");
    }
    said
}

/// A reference garment on its body, with the two colliders and what says where on the body
/// a vertex is.
struct Dressed {
    name: &'static str,
    size: u32,
    /// The rule of D82 it is read on: 5, 6 or 7.
    rule: u8,
    worn: Worn,
    skin: Skin,
    sdf: mou_sim::sdf::SdfGrid,
    /// The same field with nodes on the plane of symmetry.
    sdf_plane: mou_sim::sdf::SdfGrid,
    waist_back: Vec3,
    waist_front: Vec3,
    crotch: Vec3,
    /// Per vertex: the seams it is sewn on, the loop of free border it is on, the mesh it
    /// is of and how far from the top of its piece it is on the paper, mm.
    seams: Vec<Vec<u32>>,
    border: Vec<Option<usize>>,
    mesh: Vec<usize>,
    from_top: Vec<f32>,
    /// Per vertex: the vertex it is sewn to (the first), if any.
    partner: Vec<Option<u32>>,
}

impl Dressed {
    fn of(name: &'static str, json: &str, size: u32, rule: u8) -> Self {
        Self::on(name, &garment(json, size), size, rule)
    }

    /// The garment of `engine`, as it is now (M4-T06c: a document changed after loading),
    /// in the pose of the product (M4-T20a: the hems hung).
    fn on(name: &'static str, engine: &mou_core::Engine, size: u32, rule: u8) -> Self {
        Self::built(name, engine, size, rule, &HUNG)
    }

    /// The same as `build` meshes, poses and packs it.
    fn built(
        name: &'static str,
        engine: &mou_core::Engine,
        size: u32,
        rule: u8,
        build: &Build,
    ) -> Self {
        let skin = Skin::of(engine);
        let worn = Worn::of(engine, build);
        let body = &engine.scene().body;
        let at = |key| Vec3::from(body.landmark(key));
        // Both lattices by name, whatever `sdf::HALF_STEP` says by the time this is run.
        let field = |half: [bool; 3]| {
            let mut grid = mou_sim::sdf::SdfGrid::new();
            let mut builder = mou_sim::sdf::SdfBuilder::with_half_steps(half);
            builder.start(&skin.pos, skin.topo.triangles());
            builder.advance(&skin.pos, skin.topo.triangles(), u32::MAX);
            assert!(builder.take(&mut grid), "a field of the skin");
            grid
        };
        let (sdf, sdf_plane) = (field([true, false, false]), field([false; 3]));
        let n = worn.garment.vertex_count();
        let mut seams = vec![Vec::new(); n];
        let mut partner = vec![None; n];
        for (link, &seam) in worn.garment.links.iter().zip(&worn.link_seam) {
            for (v, other) in [(link.a, link.b), (link.b, link.a)] {
                let v = v as usize;
                if !seams[v].contains(&seam) {
                    seams[v].push(seam);
                }
                if seam != mou_sim::sew::CORD && partner[v].is_none() {
                    partner[v] = Some(other);
                }
            }
        }
        let mut border = vec![None; n];
        for k in 0..worn.border.bands.len() {
            for v in worn.border.ring(k) {
                border[(v & !mou_sim::cpu::BAND_JUMP) as usize] = Some(k);
            }
        }
        let cloth = worn.garment.cloth();
        let (mut mesh, mut from_top) = (vec![0; n], vec![f32::MAX; n]);
        for (m, (_, _, triangles)) in worn.meshes.iter().enumerate() {
            for t in triangles.clone() {
                for k in 0..3 {
                    let v = cloth.tris[3 * t + k] as usize;
                    mesh[v] = m;
                    from_top[v] = from_top[v].min(worn.from_top[t]);
                }
            }
        }
        Self {
            name,
            size,
            rule,
            waist_back: at(LandmarkKey::WaistBack),
            waist_front: at(LandmarkKey::WaistFront),
            crotch: at(LandmarkKey::Crotch),
            seams,
            border,
            mesh,
            from_top,
            partner,
            worn,
            skin,
            sdf,
            sdf_plane,
        }
    }

    /// Whether `p` is on the back half of the body.
    fn back(&self, p: Vec3) -> bool {
        let mid = self.waist_back.z.midpoint(self.waist_front.z);
        (p.z - mid) * (self.waist_back.z - mid) > 0.0
    }

    fn seam_said(&self, v: usize) -> String {
        let mut said = String::new();
        for &seam in &self.seams[v] {
            let name = if seam == mou_sim::sew::CORD {
                "a cord"
            } else {
                self.worn
                    .seam_name
                    .get(seam as usize)
                    .map_or("a centre closed", String::as_str)
            };
            write!(said, "[{name}] ").expect("a string");
        }
        if let Some(k) = self.border[v] {
            write!(
                said,
                "[border {:?} of {:.0} mm] ",
                self.worn.border.class[k], self.worn.border.bands[k].rest0
            )
            .expect("a string");
        }
        if said.is_empty() {
            said.push_str("inside a piece ");
        }
        said
    }

    /// Where on the body `p` is, in words, and what the exact skin and the field of the run
    /// say there (for a run on the exact skin, the field as delivered).
    fn place_said(&self, p: Vec3, field: Field) -> String {
        let exact = self.skin.signed(p, sim_probe::REACH_MM, |_| true);
        let (field, slope) = if field == Field::SdfPlane {
            self.sdf_plane.sample_slope(p)
        } else {
            self.sdf.sample_slope(p)
        };
        let zone = exact.map_or("far from the skin", |(_, _, face)| {
            let zone = self.skin.zones[face.0 as usize];
            if zone == FaceZone::NONE {
                "trunk or leg"
            } else if zone == FaceZone::HAND {
                "hand"
            } else if zone.intersects(FaceZone::ARM) {
                "arm"
            } else {
                "head or foot"
            }
        });
        format!(
            "({:+.1}, {:.1}, {:+.1}) {}, {:.1} mm off the midline, {:+.0} mm from the waist, \
             {:+.0} from the crotch, {zone}; exact skin at {} mm, field {:+.2} (slope {:.2})",
            p.x,
            p.y,
            p.z,
            if self.back(p) {
                "back half"
            } else {
                "front half"
            },
            p.x.abs(),
            p.y - self.waist_back.y,
            p.y - self.crotch.y,
            exact.map_or_else(|| "> 30".to_owned(), |(d, ..)| format!("{d:+.2}")),
            field,
            slope.length(),
        )
    }
}

/// Where the vertices of a garment at the end of a run are against the exact skin.
#[derive(Clone, Copy, Debug, Default)]
struct Shell {
    /// Vertices the collider of the run holds (its distance within the thickness).
    held: usize,
    /// Of all: nearer to the exact skin than the thickness, than 1 mm, and under it.
    inside: usize,
    inside_1: usize,
    under: usize,
    /// The nearest to the exact skin (negative: the deepest under it), mm.
    nearest: f32,
    nearest_vertex: usize,
    /// Of the held: the farthest from the exact skin, mm, and how many beyond 3 and 4 mm
    /// (cloth that floats over a crease the field rounds off).
    farthest: f32,
    over_3: usize,
    over_4: usize,
}

fn shell<C: mou_sim::cpu::Collider>(
    dressed: &Dressed,
    collider: &C,
    state: &mou_sim::cpu::State,
) -> Shell {
    let mut out = Shell {
        nearest: f32::MAX,
        ..Shell::default()
    };
    for (v, p) in state.pos.iter().enumerate() {
        let p = p.truncate();
        let Some((exact, ..)) = dressed.skin.signed(p, sim_probe::REACH_MM, |_| true) else {
            continue;
        };
        if exact < out.nearest {
            out.nearest_vertex = v;
        }
        out.inside += usize::from(exact < CLOTH_THICKNESS_MM - SHELL_SLACK_MM);
        out.inside_1 += usize::from(exact < 1.0);
        out.under += usize::from(exact < 0.0);
        out.nearest = out.nearest.min(exact);
        if collider.sample(p).0 <= CLOTH_THICKNESS_MM + SHELL_SLACK_MM {
            out.held += 1;
            out.farthest = out.farthest.max(exact);
            out.over_3 += usize::from(exact > 3.0);
            out.over_4 += usize::from(exact > 4.0);
        }
    }
    out
}

/// A run of M4-T14b as it ended.
struct Rested {
    state: mou_sim::cpu::State,
    trace: sim_probe::Trace,
    watch: Watch,
    /// The most vertices under the exact skin at the end of a second, and how deep, mm.
    under: (usize, f32),
    shell: Shell,
}

fn rested_on<C: mou_sim::cpu::Collider>(dressed: &Dressed, collider: &C, run: &Run) -> Rested {
    let mut watch = Watch::new(dressed.worn.garment.vertex_count(), run);
    let mut under = (0_usize, 0.0_f32);
    let (state, trace) = {
        let mut each = |frame: u32, pass: Pass, state: &mou_sim::cpu::State| {
            watch.see(frame, pass, state);
        };
        drape_seen(
            &dressed.worn,
            collider,
            run,
            |_, state| {
                let (count, deepest, _) = dressed.skin.under(state);
                if count > under.0 {
                    under = (count, deepest);
                }
            },
            Some(&mut each),
        )
    };
    watch.frame_ended(&state);
    assert_eq!(watch.frames, WATCH_FRAMES, "the frames watched");
    let shell = shell(dressed, collider, &state);
    Rested {
        state,
        trace,
        watch,
        under,
        shell,
    }
}

fn rested(dressed: &Dressed, field: Field, run: &Run) -> Rested {
    match field {
        Field::Bvh => rested_on(dressed, &dressed.skin, run),
        Field::SdfHalf => rested_on(dressed, &dressed.sdf, run),
        Field::SdfPlane => rested_on(dressed, &dressed.sdf_plane, run),
    }
}

/// The rule of D82 the garment is read on, as the probes of rules 5 to 7 read it (the same
/// thresholds, the same statistics): whether it passes, and its numbers.
fn rule_said(dressed: &Dressed, r: &Rested) -> (bool, String) {
    let worn = &dressed.worn;
    let s = stretch(worn, &r.state);
    let links = sewn(worn, &r.state);
    let loops = &worn.loops;
    let speed = *r.trace.tops.last().expect("a frame");
    let still = speed < REST_SPEED_MM_S;
    let ok = |b: bool| if b { "ok" } else { "NO" };
    let widest = worn
        .seam_name
        .get(links.widest_seam as usize)
        .map_or("a centre closed", String::as_str);
    match dressed.rule {
        5 => {
            // The waist is the highest loop with a tape: on the reference skirts the only
            // one, high; gathered (M4-T06c) a cord, read against the length of its cord.
            let k = (0..loops.bands.len())
                .max_by(|&a, &b| loops.start_y[a].total_cmp(&loops.start_y[b]))
                .expect("a waist");
            let paper = loops.bands[k].rest1;
            let (rim, height) = loops.now(k, &r.state);
            let started = loops.start_y[k];
            let rim_ok = rim <= paper * (1.0 + RIM_SLACK) + RIM_SLACK_MM;
            let home_ok = (height - started).abs() <= HOME_MM;
            let pose = worn.garment.state();
            let gone = loops.ring(k).iter().map(|v| {
                let v = (v & !mou_sim::cpu::BAND_JUMP) as usize;
                r.state.pos[v].y - pose.pos[v].y
            });
            let (low, high) = (
                gone.clone().fold(f32::MAX, f32::min),
                gone.fold(f32::MIN, f32::max),
            );
            (
                still && rim_ok && home_ok && s.length <= STRETCH_MAX && s.over_20 == 0,
                format!(
                    "rim {rim:.1} of {paper:.1} mm ({:+.1}) {} | height {:+.1} mm {} (a vertex \
                     from {low:+.1} to {high:+.1}) | length {:+.2}% {} | over 20%: {} {} | \
                     widest pair {:.2} mm on [{widest}] | at the end {} ",
                    rim - paper,
                    ok(rim_ok),
                    height - started,
                    ok(home_ok),
                    100.0 * s.length,
                    ok(s.length <= STRETCH_MAX),
                    s.over_20,
                    ok(s.over_20 == 0),
                    links.seam_max,
                    ok(still),
                ),
            )
        }
        6 => {
            let warp = warp_by_mesh(worn, &r.state);
            let worst = warp.iter().copied().fold(f32::MIN, f32::max);
            (
                still && worst <= WARP_MAX,
                format!(
                    "warp of the worst piece {:+.2}% {} (of the whole {:+.2}%) | over 20%: {} | \
                     widest pair {:.2} mm on [{widest}] | at the end {} ",
                    100.0 * worst,
                    ok(worst <= WARP_MAX),
                    100.0 * s.warp,
                    s.over_20,
                    links.seam_max,
                    ok(still),
                ),
            )
        }
        _ => {
            let bottom = (0..loops.bands.len())
                .filter(|&k| loops.cord[k])
                .map(|k| loops.now(k, &r.state).0 / loops.bands[k].rest1)
                .fold(f32::NAN, f32::max);
            let in_time = r.trace.rest_s.is_some_and(|t| t <= REST_MAX_S);
            (
                in_time
                    && r.under.0 == 0
                    && s.over_20 == 0
                    && links.seam_max <= PAIR_MAX_MM
                    && bottom <= CORD_MAX,
                format!(
                    "rest within {REST_MAX_S} s {} | under the skin {} ({:.2} mm) {} | over \
                     20%: {} {} | widest pair {:.2} mm {} on [{widest}] | bottom ×{bottom:.3} {} ",
                    ok(in_time),
                    r.under.0,
                    r.under.1,
                    ok(r.under.0 == 0),
                    s.over_20,
                    ok(s.over_20 == 0),
                    links.seam_max,
                    ok(links.seam_max <= PAIR_MAX_MM),
                    ok(bottom <= CORD_MAX),
                ),
            )
        }
    }
}

/// D81 to the letter on the trace of a run: the fastest vertex at the end, the frames of
/// the last second with a vertex over the threshold, the longest run of quiet frames after
/// the growth and the fastest vertex at the end of each second.
fn rest_trace_said(run: &Run, trace: &sim_probe::Trace) -> String {
    let (mut longest, mut quiet) = (0_u32, 0_u32);
    for (k, &top) in trace.tops.iter().enumerate() {
        // As `drape_seen` counts them: only once the growth is over.
        let grown = run.grow_s <= 0.0 || (k + 1) as f32 / 60.0 / run.grow_s >= 1.0;
        quiet = if grown && top < REST_SPEED_MM_S {
            quiet + 1
        } else {
            0
        };
        longest = longest.max(quiet);
    }
    let tail = &trace.tops[trace.tops.len() - WATCH_FRAMES as usize..];
    let over = tail.iter().filter(|t| **t >= REST_SPEED_MM_S).count();
    let seconds: Vec<String> = trace
        .speeds
        .iter()
        .map(|(top, _)| format!("{top:.1}"))
        .collect();
    format!(
        "D81 rest {} | {:.1} mm/s at the end, {over} of the last {WATCH_FRAMES} frames with a \
         vertex over {REST_SPEED_MM_S}, top {:.1} in them, longest quiet run {longest} frames | \
         top by second: {}",
        rest_said(trace.rest_s),
        trace.tops.last().expect("a frame"),
        tail.iter().copied().fold(0.0_f32, f32::max),
        seconds.join(" "),
    )
}

/// The vertices of a run that are still fast in its last second: how many, where on the
/// body, on which seam or border, how fast, and which pass their velocity comes from.
fn fast_said(dressed: &Dressed, r: &Rested, field: Field) -> String {
    use std::collections::BTreeMap;
    let watch = &r.watch;
    let mut fast: Vec<usize> = (0..r.state.len()).filter(|&v| watch.over[v] > 0).collect();
    fast.sort_unstable_by(|&a, &b| {
        watch.over[b]
            .cmp(&watch.over[a])
            .then(watch.top[b].total_cmp(&watch.top[a]))
    });
    let mut said = String::new();
    if fast.is_empty() {
        said.push_str("    no vertex over the threshold in the last second\n");
        return said;
    }
    let always = fast
        .iter()
        .filter(|&&v| watch.over[v] == WATCH_FRAMES)
        .count();
    let half = fast
        .iter()
        .filter(|&&v| 2 * watch.over[v] >= WATCH_FRAMES)
        .count();
    let at = |v: usize| r.state.pos[v].truncate();
    let (mut low, mut high) = (f32::MAX, f32::MIN);
    let (mut back, mut midline, mut sewn, mut rim) = (0, 0, 0, 0);
    let mut by_seam: BTreeMap<String, usize> = BTreeMap::new();
    for &v in &fast {
        let p = at(v);
        low = low.min(p.y);
        high = high.max(p.y);
        back += usize::from(dressed.back(p));
        midline += usize::from(p.x.abs() <= MIDLINE_MM);
        sewn += usize::from(dressed.partner[v].is_some());
        rim += usize::from(dressed.border[v].is_some());
        *by_seam.entry(dressed.seam_said(v)).or_default() += 1;
    }
    writeln!(
        said,
        "    {} vertices of {} over {REST_SPEED_MM_S} mm/s at the end of a frame of the last \
         {WATCH_FRAMES}: {always} in all of them, {half} in half or more | from {:+.0} to \
         {:+.0} mm from the waist ({:+.0} to {:+.0} from the crotch) | {back} on the back, \
         {midline} within {MIDLINE_MM} mm of the midline | {sewn} sewn, {rim} on a free border",
        fast.len(),
        r.state.len(),
        low - dressed.waist_back.y,
        high - dressed.waist_back.y,
        low - dressed.crotch.y,
        high - dressed.crotch.y,
    )
    .expect("a string");
    let mut by_seam: Vec<(String, usize)> = by_seam.into_iter().collect();
    by_seam.sort_unstable_by_key(|entry| std::cmp::Reverse(entry.1));
    for (name, count) in by_seam.iter().take(6) {
        writeln!(said, "      {count:4} {name}").expect("a string");
    }
    writeln!(said, "    all of them: {}", shares_said(watch, &fast)).expect("a string");
    let steady: Vec<usize> = fast
        .iter()
        .copied()
        .filter(|&v| 2 * watch.over[v] >= WATCH_FRAMES)
        .collect();
    if !steady.is_empty() && steady.len() < fast.len() {
        writeln!(
            said,
            "    those fast in half the frames or more: {}",
            shares_said(watch, &steady)
        )
        .expect("a string");
    }
    for &v in fast.iter().take(LISTED) {
        let p = at(v);
        let (_, mirrored, _) = dressed.worn.meshes[dressed.mesh[v]];
        writeln!(
            said,
            "    v{v}: {} of {WATCH_FRAMES} frames, top {:.1}, mean {:.1} mm/s | {} | {}{}| mesh \
             {}{}, {:.0} mm from its top\n        {}",
            watch.over[v],
            watch.top[v],
            watch.sum[v] / f64::from(watch.frames),
            dressed.place_said(p, field),
            dressed.seam_said(v),
            dressed.partner[v].map_or_else(String::new, |o| format!(
                "(v{o} at {:.2} mm) ",
                p.distance(at(o as usize))
            )),
            dressed.mesh[v],
            if mirrored { "'" } else { "" },
            dressed.from_top[v],
            shares_said(watch, &[v]),
        )
        .expect("a string");
    }
    said
}

/// M4-T14b. Rules 5 to 7 once more with the field the product collides with in place of the
/// exact skin: the wheel skirt at 38, 44 and 54 (rule 5), the dress at 44 (rule 6) and the
/// puff sleeve at 44 (rule 7), on the two runs of D86, each next to the same run on the BVH
/// (the rows of "Da T13a" and "Da T06b", run again here) and on the field with nodes on the
/// plane of symmetry (D92 decides the lattice on whether the 38 comes to rest). Per run:
///
/// - the rule, with the numbers of its probe;
/// - rest as D81 says it (no vertex over 10 mm/s for 30 frames; the probe of rule 5 reads
///   the speed at the end instead);
/// - the true penetration: where the vertices are against the exact skin at the end (D91:
///   none nearer than 0.5 mm), and how far from it the farthest the collider holds is;
/// - if it is not at rest by D81, or a vertex is fast again in the last second: the vertices
///   fast in the last second and the pass their velocity comes from ([`Watch`]).
///
/// A measure: nothing here is to be tuned. The stop rule, written before running: one
/// garment not at rest by D81 within 8 s at 30 substeps on the field, and M4-T14c starts.
#[test]
#[ignore = "a probe: prints a table, minutes"]
fn rest_on_the_distance_field() {
    let started = std::time::Instant::now();
    let dressed = parallel(
        &[
            ("gonna-ruota", RUOTA, 38_u32, 5_u8),
            ("gonna-ruota", RUOTA, 44, 5),
            ("gonna-ruota", RUOTA, 54, 5),
            ("abito", ABITO, 44, 6),
            ("corpetto-manica", MANICA, 44, 7),
        ],
        |&(name, json, size, rule)| Dressed::of(name, json, size, rule),
    );
    let runs = [
        ("30 substeps", D86_30),
        ("20 substeps, seams twice", D86_20),
    ];
    let mut cases = Vec::new();
    for garment in 0..dressed.len() {
        for (what, run) in runs {
            for field in [Field::Bvh, Field::SdfHalf, Field::SdfPlane] {
                cases.push((garment, what, run, field));
            }
        }
    }
    let rows = parallel(&cases, |&(garment, what, run, field)| {
        let d = &dressed[garment];
        let r = rested(d, field, &run);
        let (pass, rule) = rule_said(d, &r);
        let by_d81 = r.trace.rest_s.is_some();
        let s = r.shell;
        let mut said = format!(
            "{} {} | {what} | {field:?} | rule {}: {} | {rule}\n    {}\n    exact skin at the \
             end: {} vertices nearer than {CLOTH_THICKNESS_MM} mm, {} nearer than 1 mm, {} \
             under it, the nearest at {:+.2} mm {} (v{}: {}; {}mesh {}{}) | of the {} the collider \
             holds, the farthest \
             at {:.2} mm, {} beyond 3 mm, {} beyond 4 mm | under the skin at the end of a \
             second: at most {} ({:.2} mm) | {:.0} ms/step\n",
            d.name,
            d.size,
            d.rule,
            if pass { "passes" } else { "FAILS" },
            rest_trace_said(&run, &r.trace),
            s.inside,
            s.inside_1,
            s.under,
            s.nearest,
            if s.nearest >= NEAREST_MIN_MM {
                "ok"
            } else {
                "NO"
            },
            s.nearest_vertex,
            d.place_said(r.state.pos[s.nearest_vertex].truncate(), field),
            d.seam_said(s.nearest_vertex),
            d.worn.meshes[d.mesh[s.nearest_vertex]].0,
            if d.worn.meshes[d.mesh[s.nearest_vertex]].1 {
                "'"
            } else {
                ""
            },
            s.held,
            s.farthest,
            s.over_3,
            s.over_4,
            r.under.0,
            r.under.1,
            r.trace.ms_per_step,
        );
        // Listed also when a vertex is fast again after the 30 quiet frames.
        if !by_d81 || r.watch.over.iter().any(|&frames| frames > 0) {
            said.push_str(&fast_said(d, &r, field));
        }
        (pass, by_d81, said, s.nearest, s.farthest)
    });
    println!(
        "Tela, {SECONDS} s from the pose, 15 mm, equal diagonals, ascending, no compaction, \
         compression ×{COMPRESSION_SOFT}, tapes of the garment (pack_taped), thickness \
         {CLOTH_THICKNESS_MM} mm. Bvh = the exact skin; SdfHalf = SdfGrid on the same skin as delivered \
         (half a step off along x); SdfPlane = the same with nodes on the plane of symmetry."
    );
    for d in &dressed {
        let dims = d.sdf.dims();
        println!(
            "{} {}: {} vertices, {} triangles; field {}×{}×{}; waist back at y {:.0}, crotch \
             at y {:.0}; {}",
            d.name,
            d.size,
            d.worn.garment.vertex_count(),
            d.worn.garment.triangle_count(),
            dims[0],
            dims[1],
            dims[2],
            d.waist_back.y,
            d.crotch.y,
            loops_said(&d.worn),
        );
        for (k, name) in d.worn.seam_name.iter().enumerate() {
            println!("    seam {k}: {name}");
        }
    }
    for (_, _, said, ..) in &rows {
        println!("{said}");
    }
    println!(
        "summary (rule as its probe reads it / at rest by D81 / nearest to the exact skin, \
         threshold {NEAREST_MIN_MM} mm / farthest held vertex):"
    );
    for (k, &(garment, what, _, field)) in cases.iter().enumerate() {
        let d = &dressed[garment];
        println!(
            "  {:16} {} | {what:25} | {field:8?}: rule {} {} / {} / {:+.2} mm {} / {:.2} mm",
            d.name,
            d.size,
            d.rule,
            if rows[k].0 { "passes" } else { "FAILS" },
            if rows[k].1 { "at rest" } else { "NOT AT REST" },
            rows[k].3,
            if rows[k].3 >= NEAREST_MIN_MM {
                "ok"
            } else {
                "NO"
            },
            rows[k].4,
        );
    }
    let wakes: Vec<String> = cases
        .iter()
        .zip(&rows)
        .filter(|((_, _, run, field), row)| {
            *field == Field::SdfHalf && run.substeps == 30 && !row.1
        })
        .map(|((garment, ..), _)| format!("{} {}", dressed[*garment].name, dressed[*garment].size))
        .collect();
    println!(
        "stop rule of M4-T14b (a garment not at rest by D81 within {SECONDS} s at 30 substeps \
         on the field): {}",
        if wakes.is_empty() {
            "does not trip".to_owned()
        } else {
            format!("TRIPS for {}", wakes.join(", "))
        }
    );
    println!("{:.0} s", started.elapsed().as_secs_f64());
}

/// M4-T06c: the waist of a skirt gathered by this much ("Arriccia" on an opened waist).
const WAIST_GATHER: f64 = 1.5;

/// The free stretch of every piece that is not the hem: the waist of a skirt.
fn waist_curve(view: &mou_core::PatternView) -> mou_core::CurveId {
    let hem = view
        .pieces
        .iter()
        .flat_map(|p| p.edges.iter().filter(|e| e.hem).map(|e| e.curve))
        .next()
        .expect("a hem");
    let waist_of = |p: &mou_core::PatternPieceView| -> Vec<mou_core::CurveId> {
        p.edges
            .iter()
            .filter(|e| e.kind == mou_core::PatternEdgeKind::Free && e.curve != hem)
            .map(|e| e.curve)
            .collect()
    };
    *waist_of(&view.pieces[0])
        .iter()
        .find(|c| view.pieces.iter().all(|p| waist_of(p).contains(c)))
        .expect("the waist of every piece")
}

/// `engine` with the waist of every piece opened by [`WAIST_GATHER`] and gathered back,
/// one gesture each, as the table does it (the edits of `a_gathered_waist_is_read_from_the_file`
/// in `tests/garments_pdf.rs`).
fn gather_the_waist(engine: &mut mou_core::Engine) {
    use mou_core::{Command, EdgeKey, Edit, GestureId};
    let view = engine.scene().pattern.view().clone();
    let waist = waist_curve(&view);
    let mut gesture = 9100;
    for on in [false, true] {
        for p in &view.pieces {
            let edge = EdgeKey {
                piece: p.id,
                curve: waist,
            };
            let edit = if on {
                Edit::SetEdgeGathered { edge, on }
            } else {
                Edit::SetEdgeSpread {
                    edge,
                    ratio: Some(WAIST_GATHER),
                }
            };
            gesture += 1;
            engine.submit(Command::Edit {
                edit,
                gesture: Some(GestureId(gesture)),
            });
            engine.submit(Command::EndGesture {
                gesture: GestureId(gesture),
            });
            assert!(
                engine.settle() < mou_core::SETTLE_MAX_UPDATES,
                "the pattern never settles"
            );
        }
    }
    let view = engine.scene().pattern.view();
    for p in &view.pieces {
        for e in p.edges.iter().filter(|e| e.curve == waist) {
            let g = e
                .gather
                .unwrap_or_else(|| panic!("{:?}: not gathered", p.id));
            assert!(
                (g.from_mm / g.to_mm - WAIST_GATHER).abs() < 0.01,
                "{:?}: {g:?}",
                p.id
            );
        }
    }
}

/// M4-T06c (D90): the pleated skirt at 44 with its waist gathered ×1.5, on the run of the
/// product (15 mm, 30 substeps, `SdfGrid` as delivered, 8 s). Its waist is a cord whose
/// cosine is near 1, so `pack_taped` weighs it as a finished edge; the control is the same
/// run with no weight on the tape. Rule 5 as D84 reads it, the rim against the length of
/// the cord; rest by D81. Next to them, the skirt as it is cut (a high waist), as a
/// reference.
///
/// Stop rule written before measuring: if the gathered waist with its weight does not pass
/// rule 5, no remedy is looked for here; the numbers go back to the architect.
#[test]
#[ignore = "a probe: prints a table, a minute"]
fn gathered_waist_of_the_pleated_skirt() {
    let started = std::time::Instant::now();
    // The third is the gathered skirt from the pose of M4-T04, its hem squashed onto the
    // piece (M4-T20a: what D93 does on its own).
    let dressed = parallel(
        &[(false, HUNG), (true, HUNG), (true, D82_BUILD)],
        |(gathered, build)| {
            let mut engine = garment(PIEGA, 44);
            if *gathered {
                gather_the_waist(&mut engine);
            }
            Dressed::built("gonna-piega", &engine, 44, 5, build)
        },
    );
    let unweighed = Run {
        tape_cloth_mm: 0.0,
        ..D86_30
    };
    let cases = [
        (0_usize, "as cut, 30 substeps", D86_30),
        (1, "gathered, 30 substeps, weighed (D90)", D86_30),
        (1, "gathered, 30 substeps, no weight", unweighed),
        (2, "gathered, weighed, hem as M4-T04", D86_30),
    ];
    let rows = parallel(&cases, |&(garment, what, run)| {
        let d = &dressed[garment];
        let r = rested(d, Field::SdfHalf, &run);
        let (pass, rule) = rule_said(d, &r);
        let mut said = format!(
            "{} {} | {what} | SdfHalf | rule 5: {} | {rule}\n    {} | {:.0} ms/step\n",
            d.name,
            d.size,
            if pass { "passes" } else { "FAILS" },
            rest_trace_said(&run, &r.trace),
            r.trace.ms_per_step,
        );
        if r.trace.rest_s.is_none() || r.watch.over.iter().any(|&frames| frames > 0) {
            said.push_str(&fast_said(d, &r, Field::SdfHalf));
        }
        (pass, r.trace.rest_s.is_some(), said)
    });
    println!(
        "Tela, {SECONDS} s from the pose, 15 mm, equal diagonals, ascending, no compaction, \
         compression ×{COMPRESSION_SOFT}, tapes of the garment (pack_taped), SdfGrid as \
         delivered, thickness {CLOTH_THICKNESS_MM} mm; the waist gathered ×{WAIST_GATHER}."
    );
    for (d, gathered) in dressed
        .iter()
        .zip(["as cut", "gathered", "gathered, hem as M4-T04"])
    {
        let added: f64 = d
            .worn
            .garment
            .positions
            .iter()
            .zip(&d.worn.taped.positions)
            .map(|(a, b)| 1.0 / f64::from(b[3]) - 1.0 / f64::from(a[3]))
            .sum();
        println!(
            "{} {} {gathered}: {} vertices, {} triangles, {} cord links; weight of the tapes \
             as packed {:.0} mm² of cloth; {}",
            d.name,
            d.size,
            d.worn.garment.vertex_count(),
            d.worn.garment.triangle_count(),
            d.worn.cords,
            added,
            loops_said(&d.worn),
        );
        let loops = &d.worn.loops;
        let pose = d.worn.garment.state();
        for k in 0..loops.bands.len() {
            let (rim, height) = loops.now(k, &pose);
            println!(
                "    loop {k} in the pose: rim {rim:.1} mm (tape {:.1} to {:.1}), mean height \
                 {height:.1} mm",
                loops.bands[k].rest0, loops.bands[k].rest1
            );
        }
    }
    for (_, _, said) in &rows {
        println!("{said}");
    }
    for (&(_, what, _), (pass, by_d81, _)) in cases.iter().zip(&rows) {
        println!(
            "  {what:40}: rule 5 {} / {}",
            if *pass { "passes" } else { "FAILS" },
            if *by_d81 { "at rest" } else { "NOT AT REST" },
        );
    }
    println!(
        "stop rule of M4-T06c (the gathered waist with its weight fails rule 5): {}",
        if rows[1].0 { "does not trip" } else { "TRIPS" }
    );
    println!("{:.0} s", started.elapsed().as_secs_f64());
}

/// M4-T20a: the hem of a skirt at rest is level to within this between front and back, mm.
const HEM_LEVEL_MM: f32 = 15.0;

/// What is still moving in a garment: the vertices at [`REST_SPEED_MM_S`] or faster.
fn moving_said(d: &Dressed, state: &mou_sim::cpu::State) -> String {
    let fast: Vec<usize> = (0..state.vel.len())
        .filter(|&v| state.vel[v].truncate().length() >= REST_SPEED_MM_S)
        .collect();
    if fast.is_empty() {
        return "nothing".to_owned();
    }
    let top = fast
        .iter()
        .map(|&v| state.vel[v].truncate().length())
        .fold(0.0_f32, f32::max);
    let below = |v: usize| d.waist_back.y - state.pos[v].y;
    let (near, far) = (
        fast.iter().map(|&v| below(v)).fold(f32::MAX, f32::min),
        fast.iter().map(|&v| below(v)).fold(f32::MIN, f32::max),
    );
    let on_border = fast.iter().filter(|&&v| d.border[v].is_some()).count();
    let sewn = fast.iter().filter(|&&v| !d.seams[v].is_empty()).count();
    let mut pieces: Vec<u32> = fast.iter().map(|&v| d.worn.meshes[d.mesh[v]].0).collect();
    pieces.sort_unstable();
    pieces.dedup();
    format!(
        "{} vertices of {} (fastest {top:.0} mm/s), from {near:.0} to {far:.0} mm under the \
         waist; {on_border} on a free border, {sewn} on a seam, the others inside; pieces \
         {pieces:?}",
        fast.len(),
        state.vel.len(),
    )
}

/// The lowest loop of free border of a garment (its hem) in `state`: the mean height of its
/// vertices piece by piece, mm, and how far apart the highest piece and the lowest are.
fn hem_level(d: &Dressed, state: &mou_sim::cpu::State) -> (Vec<(u32, f32)>, f32) {
    let border = &d.worn.border;
    let hem = (0..border.bands.len())
        .min_by(|&a, &b| border.cosine[a].total_cmp(&border.cosine[b]))
        .expect("a loop of free border");
    let mut by_piece: Vec<(u32, f64, usize)> = Vec::new();
    for v in border.ring(hem) {
        let v = (v & !mou_sim::cpu::BAND_JUMP) as usize;
        let piece = d.worn.meshes[d.mesh[v]].0;
        let at = by_piece
            .iter()
            .position(|p| p.0 == piece)
            .unwrap_or_else(|| {
                by_piece.push((piece, 0.0, 0));
                by_piece.len() - 1
            });
        by_piece[at].1 += f64::from(state.pos[v].y);
        by_piece[at].2 += 1;
    }
    let levels: Vec<(u32, f32)> = by_piece
        .iter()
        .map(|&(piece, sum, count)| (piece, (sum / count as f64) as f32))
        .collect();
    let (low, high) = (
        levels.iter().map(|l| l.1).fold(f32::MAX, f32::min),
        levels.iter().map(|l| l.1).fold(f32::MIN, f32::max),
    );
    (levels, high - low)
}

/// M4-T20a (D80): rule 2 of M4-T07 on the run of the product (15 mm, 30 substeps, `SdfGrid`
/// as delivered, the tapes and the weight of the loops of the garment), from the pose with
/// the lengthened hems hung from the body and, next to it, from the pose of M4-T04 with
/// the hems squashed onto the piece. Rest by D81 within 5 s, nothing under the exact skin
/// at the start nor at the end of any second, no triangle beyond 20%, and the hem of the
/// skirts level between front and back.
///
/// Stop rule written before measuring: if the wheel skirt at 44 is not at rest within 5 s
/// from the hung pose, neither the threshold of rest nor the time of the growth is touched;
/// what is still moving at 5 s is printed, and the decision goes back to the user.
#[test]
#[ignore = "a probe: prints a table, minutes"]
fn hems_hung_from_the_body() {
    let started = std::time::Instant::now();
    let garments = [
        ("gonna-ruota", RUOTA, 38_u32, 5_u8),
        ("gonna-ruota", RUOTA, 44, 5),
        ("gonna-ruota", RUOTA, 54, 5),
        ("corpetto-manica", MANICA, 44, 7),
        ("abito", ABITO, 44, 6),
        ("gonna-piega", PIEGA, 44, 5),
    ];
    let mut which = Vec::new();
    for garment in garments {
        for hung in [true, false] {
            which.push((garment, hung));
        }
    }
    let dressed = parallel(&which, |&((name, json, size, rule), hung)| {
        let build = if hung { HUNG } else { D82_BUILD };
        Dressed::built(name, &garment(json, size), size, rule, &build)
    });
    let cases: Vec<(&Dressed, bool)> = dressed
        .iter()
        .zip(&which)
        .map(|(d, (_, hung))| (d, *hung))
        .collect();
    let rows = parallel(&cases, |&(d, hung)| {
        let pose = d.worn.taped.state();
        let start = d.skin.under(&pose);
        let (mut under, mut moving) = ((0_usize, 0.0_f32), String::new());
        let (state, trace) = drape(&d.worn, &d.sdf, &D86_30, |second, state| {
            let (count, deepest, _) = d.skin.under(state);
            if count > under.0 {
                under = (count, deepest);
            }
            if second as usize == REST_MAX_SECOND {
                moving = moving_said(d, state);
            }
        });
        let s = stretch(&d.worn, &state);
        let links = sewn(&d.worn, &state);
        let (levels, apart) = hem_level(d, &state);
        let in_time = trace.rest_s.is_some_and(|t| t <= REST_MAX_S);
        // The hem is read on the skirts: a bodice has no front and back hem to compare.
        let level = d.rule == 7 || apart <= HEM_LEVEL_MM;
        let pass = in_time && start.0 == 0 && under.0 == 0 && s.over_20 == 0 && level;
        let said = format!(
            "{:16} {} | {} | {} hems hung, start: area ×{:.3}, side ×{:.3}, under the skin {} \
             ({:.2} mm), nearest {:.2} mm | rest {} {} | under the skin at the end of a \
             second: at most {} ({:.2} mm) | over 20%: {} | length {:+.2}% | widest pair {:.2} \
             mm | hem by piece {:?}, {:.1} mm apart {} | fastest at the end of each second: {} \
             | {:.0} ms/step\n    still moving at {REST_MAX_SECOND} s: {moving}",
            d.name,
            d.size,
            if hung { "M4-T20a" } else { "M4-T04" },
            d.worn.hems,
            d.worn.area_min,
            d.worn.side_max,
            start.0,
            start.1,
            start.2,
            rest_said(trace.rest_s),
            if in_time { "ok" } else { "NO" },
            under.0,
            under.1,
            s.over_20,
            100.0 * s.length,
            links.seam_max,
            levels,
            apart,
            if level { "ok" } else { "NO" },
            trace
                .speeds
                .iter()
                .map(|(top, _)| format!("{top:.0}"))
                .collect::<Vec<_>>()
                .join(" "),
            trace.ms_per_step,
        );
        (pass, in_time, said)
    });
    println!(
        "Tela, {SECONDS} s, 15 mm, equal diagonals, ascending, no compaction, compression \
         ×{COMPRESSION_SOFT}, 30 substeps, tapes of the garment (pack_taped), SdfGrid as \
         delivered, thickness {CLOTH_THICKNESS_MM} mm, growth and seams in {GROW_S} s."
    );
    for (_, _, said) in &rows {
        println!("{said}");
    }
    for (k, ((name, _, size, _), hung)) in which.iter().enumerate() {
        println!(
            "  {name:16} {size} {:10}: rule 2 {} / rest within {REST_MAX_S} s {}",
            if *hung { "M4-T20a" } else { "M4-T04" },
            if rows[k].0 { "passes" } else { "FAILS" },
            if rows[k].1 { "yes" } else { "NO" },
        );
    }
    // The wheel skirt at 44, hung: the second garment, its first pose.
    println!(
        "stop rule of M4-T20a (the wheel skirt at 44 not at rest within {REST_MAX_S} s from the \
         hung pose): {}",
        if rows[2].1 { "does not trip" } else { "TRIPS" }
    );
    println!("{:.0} s", started.elapsed().as_secs_f64());
}

/// One run of the counter-proof of D96 (M4-T19b): the trace, and how often the rule of the
/// wedge held a vertex (`disp` exactly zero after the skin for a vertex that is not pinned:
/// nothing else leaves it there), in all and per vertex.
fn wedge_run<C: mou_sim::cpu::Collider>(
    dressed: &Dressed,
    collider: &C,
    run: &Run,
) -> (sim_probe::Trace, u64, Vec<(usize, u64)>) {
    let mut per = vec![0_u64; dressed.worn.garment.vertex_count()];
    let (_, trace) = {
        let mut each = |_: u32, pass: Pass, state: &mou_sim::cpu::State| {
            if pass == Pass::Collide {
                for (v, (p, d)) in state.pos.iter().zip(&state.disp).enumerate() {
                    if p.w > 0.0 && *d == glam::Vec4::ZERO {
                        per[v] += 1;
                    }
                }
            }
        };
        drape_seen(&dressed.worn, collider, run, |_, _| {}, Some(&mut each))
    };
    let total = per.iter().sum();
    let mut held: Vec<(usize, u64)> = per
        .into_iter()
        .enumerate()
        .filter(|(_, n)| *n > 0)
        .collect();
    held.sort_by_key(|h| std::cmp::Reverse(h.1));
    (trace, total, held)
}

/// The line of a run of the counter-proof: rest by D81, the fastest vertex after it (and in
/// how many frames over the threshold), the top by second, the holds of the wedge.
#[allow(clippy::cast_sign_loss)]
fn wedge_said(what: &str, trace: &sim_probe::Trace, total: u64, held: &[(usize, u64)]) -> String {
    let after = trace.rest_s.map(|t| (t * 60.0).round() as usize);
    let (top_after, over_after) = after.map_or((f32::NAN, 0), |f| {
        let tail = &trace.tops[f.min(trace.tops.len())..];
        (
            tail.iter().copied().fold(0.0, f32::max),
            tail.iter().filter(|&&s| s >= REST_SPEED_MM_S).count(),
        )
    });
    let seconds: Vec<String> = trace
        .speeds
        .iter()
        .map(|(t, _)| format!("{t:.1}"))
        .collect();
    let listed: Vec<String> = held
        .iter()
        .take(8)
        .map(|(v, n)| format!("v{v}×{n}"))
        .collect();
    format!(
        "{what}: rest {} | after it top {top_after:.1} mm/s, {over_after} frames ≥ \
         {REST_SPEED_MM_S} | top by second {} | wedge held {total} times on {} vertices ({})",
        trace
            .rest_s
            .map_or_else(|| "never".to_owned(), |t| format!("{t:.2} s")),
        seconds.join(" "),
        held.len(),
        listed.join(" "),
    )
}

/// The counter-proof of D96 asked by the architect (M4-T19b), CPU only: (1) `gonna-ruota`
/// 38 / 44 / 54 as the product runs it (30 substeps, seams once, `SdfHalf`) for 10 s: after
/// the rest of D81 the fastest vertex does not go back over 10 mm/s; (2) the wheel 44 at 20
/// substeps with the seams twice on `Bvh`, 10 s; (3) the same at 30 substeps on `Bvh`.
/// Whether the rule is in is the solver's: run it on `main` (without) and on the branch
/// `m4-t19b-wedge` (with); numbers in `docs/plans/M4-note.md`, "Da T19b". The count of holds
/// is not zero without the rule (3 to 14 in a run): `disp` ends a substep at zero for a few
/// vertices on its own, so only counts far above that say the rule.
///
/// ```text
/// cargo test -p mou-core --release --test sim_probe -- --ignored --nocapture wedge_counter
/// ```
#[test]
#[ignore = "a probe: prints, a minute"]
fn wedge_counterproof() {
    let ten = |run: Run| Run { seconds: 10, ..run };
    let dressed = parallel(&[38_u32, 44, 54], |&size| {
        Dressed::of("gonna-ruota", RUOTA, size, 5)
    });
    let cases: Vec<(usize, &str, Run, Field)> = vec![
        (0, "1. 30 substeps, SdfHalf", ten(D86_30), Field::SdfHalf),
        (1, "1. 30 substeps, SdfHalf", ten(D86_30), Field::SdfHalf),
        (2, "1. 30 substeps, SdfHalf", ten(D86_30), Field::SdfHalf),
        (
            1,
            "2. 20 substeps, seams twice, Bvh",
            ten(D86_20),
            Field::Bvh,
        ),
        (1, "3. 30 substeps, Bvh", ten(D86_30), Field::Bvh),
    ];
    let rows = parallel(&cases, |&(k, what, run, field)| {
        let d = &dressed[k];
        let (trace, total, held) = match field {
            Field::Bvh => wedge_run(d, &d.skin, &run),
            Field::SdfHalf => wedge_run(d, &d.sdf, &run),
            Field::SdfPlane => wedge_run(d, &d.sdf_plane, &run),
        };
        wedge_said(
            &format!("gonna-ruota {} | {what}", d.size),
            &trace,
            total,
            &held,
        )
    });
    println!("D96 counter-proof, the solver as built (the rule is on branch m4-t19b-wedge)");
    for row in rows {
        println!("{row}");
    }
}

/// M4-T20b, a margin note: which vertices of `gonna-ruota` 38 wake after the rest of D81 on
/// the run of the product (30 substeps, `SdfHalf`, 10 s), frame by frame: the fastest, where
/// it is, its field, whether it is on a border or a seam.
#[test]
#[ignore = "a probe: prints a table, a minute"]
fn wheel_38_wakes() {
    let d = Dressed::of("gonna-ruota", RUOTA, 38, 5);
    let run = Run {
        seconds: 10,
        ..D86_30
    };
    let mut lines = Vec::new();
    let mut each = |frame: u32, pass: Pass, state: &mou_sim::cpu::State| {
        // The velocity a frame ends with is the one the next frame starts with.
        if pass != Pass::Start || !(330..=600).contains(&frame) {
            return;
        }
        let (v, speed) = state
            .vel
            .iter()
            .enumerate()
            .map(|(v, s)| (v, s.truncate().length()))
            .fold((0, 0.0_f32), |a, b| if b.1 > a.1 { b } else { a });
        if speed < 5.0 {
            return;
        }
        let fast = state
            .vel
            .iter()
            .filter(|s| s.truncate().length() >= REST_SPEED_MM_S)
            .count();
        let p = state.pos[v].truncate();
        let field = mou_sim::cpu::Collider::sample(&d.sdf, p).0;
        lines.push(format!(
            "frame {frame}: {fast} ≥ {REST_SPEED_MM_S} mm/s, fastest v{v} {speed:.1} mm/s at \
             {p:.1}, field {field:.2} mm, {} under the waist, mesh {}, border {:?}, seams {:?}, \
             vel {:.1}",
            d.waist_back.y - p.y,
            d.mesh[v],
            d.border[v],
            d.seams[v],
            state.vel[v].truncate(),
        ));
    };
    let (_, trace) = drape_seen(&d.worn, &d.sdf, &run, |_, _| {}, Some(&mut each));
    println!("gonna-ruota 38 rest {:?}", trace.rest_s);
    let mut last = String::new();
    for line in &lines {
        // One line per frame at most; the frames of a pass repeat (30 substeps).
        let frame = line.split(':').next().unwrap_or_default();
        if frame != last {
            println!("{line}");
            last = frame.to_owned();
        }
    }
}
