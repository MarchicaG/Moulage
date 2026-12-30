//! Probe M4-T07b, the synthetic case of the tape (D76): a skirt with no waistband on a ball,
//! where the answer is known. Run with
//! `cargo test -p mou-sim --release --test probe_band -- --ignored --nocapture`.
//!
//! A wheel skirt (a flat ring of cloth) and a half-wheel one (half a ring, sewn into a cone
//! along one seam, which the tape crosses) with a waist of 720 mm, 200 mm long, put round a
//! ball of 140 mm at the height where the ball is as wide as the waist. Nothing holds them
//! but the ball: the skin there slopes at 54°, far more than friction holds (22°), as the
//! hips do under a waist. A waist that does not get longer cannot go down a ball that gets
//! wider: with the tape the rim has to stay at the height where the ball, 2 mm thicker, is
//! as long round as the rim is on the paper ([`Skirt::home`]), and as long as the paper.
//! Without it, it is what M4-T07 measured on the body: the rim opens and goes down.
//!
//! The two start differently, and it matters. The half wheel starts on its cone, at rest
//! but for the ball: a steady load. The wheel starts flat, as it is cut, and falls 200 mm
//! round its rim before the ball stops it: a blow on the rim in the first quarter of a
//! second.
//!
//! The thresholds are those of rule 5 of D82 and are not to be tuned.
//!
//! Probe M4-T07c, `a_tape_on_hips_carries_as_its_weight_lets_it`: the same skirt, 550 mm
//! long, on a cone that widens downwards as the hips of a 44 do under the waist (0.19 mm of
//! radius per mm, under the friction angle), with tapes of several weights and at several
//! substeps. What it shows is in the doc of the test.
//!
//! Since M4-T13a the solve of a tape is always kept within what is stable (D85), so the
//! numbers of M4-T07b and of the rows "tape (D76)" of M4-T07c, measured with the whole
//! solve, are no longer what these probes print: they are in `docs/plans/M4-note.md` and
//! the solver that gave them is at `9e10605`.

#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::many_single_char_names,
    clippy::too_many_lines
)]

mod cpu_common;

use cpu_common::{buffers_uv, top_speed};
use glam::{DVec2, Vec3};
use mou_sim::cpu::{
    BAND_JUMP, Band, CLOTH_THICKNESS_MM, COMPRESSION_SOFT, Cloth, ClothBuffers, Collider, Fabric,
    GRAVITY_MM_S2, Link, STEP_SECONDS, Settings, SphereCollider, State, Uniforms, band_areas,
    inv_area_with, step, stretch_of, substep,
};

/// Radius of the ball, mm: 880 mm round, the hips of a 44 under a waist of 720.
const BALL_MM: f32 = 140.0;
/// The waist on the paper and the length of the skirt, mm.
const WAIST_MM: f64 = 720.0;
const LENGTH_MM: f64 = 200.0;
/// Seconds simulated.
const SECONDS: usize = 8;
/// At rest: no vertex over this, mm/s, for 30 frames (D81).
const REST_SPEED_MM_S: f32 = 10.0;
const REST_FRAMES: usize = 30;

/// Rule 5 of D82: the rim may be this much longer than the paper, mm (2π × the thickness
/// of the cloth: the rim rides 2 mm off the skin) and as a fraction.
const RIM_SLACK_MM: f32 = 13.0;
const RIM_SLACK: f32 = 0.01;
/// Rule 5: the rim is within this of where it has to be, mm.
const HOME_MM: f32 = 15.0;
/// Rule 5 (rule 1): the skirt hangs at most this much longer.
const STRETCH_MAX: f32 = 0.02;

/// A skirt cut as a sector of a ring on a polar lattice, put on its cone.
struct Skirt {
    buffers: ClothBuffers,
    place: Vec<Vec3>,
    /// The rim of the waist as a loop of the tape, and its length on the paper, mm.
    ring: Vec<u32>,
    paper: f32,
    /// Vertices in a row, rows of squares, and the side of a square down the skirt, mm.
    cols: usize,
    rows: usize,
    down: f32,
    /// Whether the last column is sewn to the first (a sector) or is the first (a wheel).
    sewn: bool,
    /// Height of the centre of the rim where it has to stay, mm above that of the ball.
    home: f32,
}

impl Skirt {
    /// `wheel` is the part of a whole ring the skirt is cut as: 1 a wheel, 0.5 half a one.
    /// On the ball: its rim where the ball, 2 mm thicker, is as long round.
    fn new(wheel: f64, pitch: f64) -> Self {
        let radius = WAIST_MM / std::f64::consts::TAU;
        let home = f64::from(BALL_MM + CLOTH_THICKNESS_MM)
            .powi(2)
            .mul_add(1.0, -(radius * radius))
            .sqrt();
        Self::cut(wheel, pitch, LENGTH_MM, home)
    }

    /// The skirt `length` mm long, its rim a circle of `WAIST_MM` round at a millimetre
    /// above the height `home`.
    fn cut(wheel: f64, pitch: f64, length: f64, home: f64) -> Self {
        let angle = std::f64::consts::TAU * wheel;
        let inner = WAIST_MM / angle;
        let n = (WAIST_MM / pitch).round() as usize;
        let rows = (length / pitch).round() as usize;
        let down = length / rows as f64;
        let sewn = wheel < 1.0;
        let cols = if sewn { n + 1 } else { n };
        // The rim in space is a circle of radius `inner·wheel`, and the cone leans by `lean`.
        let lean = (1.0 - wheel * wheel).sqrt();
        let (mut uv, mut place) = (Vec::new(), Vec::new());
        for j in 0..=rows {
            let rho = inner + j as f64 * down;
            for i in 0..cols {
                let phi = angle * i as f64 / n as f64;
                uv.push(DVec2::new(rho * phi.cos(), rho * phi.sin()));
                let around = phi / wheel;
                // A millimetre above home: the rim starts just off the ball.
                place.push(Vec3::new(
                    (rho * wheel * around.cos()) as f32,
                    (home + 1.0 - (rho - inner) * lean) as f32,
                    (rho * wheel * around.sin()) as f32,
                ));
            }
        }
        let at = |i: usize, j: usize| (j * cols + i % cols) as u32;
        let mut tris = Vec::new();
        for j in 0..rows {
            for i in 0..n {
                let (a, b, c, d) = (at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1));
                tris.extend([a, b, c, a, c, d]);
            }
        }
        let links: Vec<Link> = if sewn {
            (0..=rows)
                .map(|j| Link {
                    a: at(0, j),
                    b: at(n, j),
                    rest0: 0.0,
                    rest1: 0.0,
                })
                .collect()
        } else {
            Vec::new()
        };
        let mut ring: Vec<u32> = (0..cols as u32).collect();
        if sewn {
            ring[n] |= BAND_JUMP;
        }
        let paper = (0..n)
            .map(|i| uv[i].distance(uv[(i + 1) % uv.len()]))
            .sum::<f64>() as f32;
        Self {
            buffers: buffers_uv(&uv, &tris, &links),
            place,
            ring,
            paper,
            cols,
            rows,
            down: down as f32,
            sewn,
            home: home as f32,
        }
    }

    /// Length of the rim (the seam left out) and mean height of its vertices.
    fn rim(&self, state: &State) -> (f32, f32) {
        let n = self.ring.len();
        let at = |k: usize| state.pos[(self.ring[k % n] & !BAND_JUMP) as usize].truncate();
        let length = (0..n)
            .filter(|&k| self.ring[k] & BAND_JUMP == 0)
            .map(|k| at(k).distance(at(k + 1)))
            .sum();
        let height = (0..n).map(|k| at(k).y).sum::<f32>() / n as f32;
        (length, height)
    }

    /// How much longer the skirt hangs: the mean over the lines from waist to hem of their
    /// length over what they measure on the paper, less one.
    fn hang(&self, state: &State) -> f32 {
        let mut sum = 0.0_f64;
        for i in 0..self.cols {
            for j in 0..self.rows {
                let (a, b) = (j * self.cols + i, (j + 1) * self.cols + i);
                sum += f64::from(state.pos[a].truncate().distance(state.pos[b].truncate()));
            }
        }
        (sum / (self.cols * self.rows) as f64 / f64::from(self.down) - 1.0) as f32
    }

    /// The widest the seam is open, mm.
    fn seam(&self, state: &State) -> f32 {
        self.buffers
            .links
            .iter()
            .map(|l| state.pos[l.a as usize].distance(state.pos[l.b as usize]))
            .fold(0.0, f32::max)
    }
}

struct Seen {
    rim: f32,
    height: f32,
    hang: f32,
    over_20: usize,
    seam: f32,
    speed: f32,
    rest_s: Option<f32>,
}

fn drape(skirt: &Skirt, taped: bool, substeps: u32, compression: f32) -> Seen {
    let band = [Band {
        first: 0,
        count: skirt.ring.len() as u32,
        rest0: skirt.paper,
        rest1: skirt.paper,
    }];
    let cloth = Cloth {
        bands: if taped { &band } else { &[] },
        band_vertices: &skirt.ring,
        ..skirt.buffers.view()
    };
    cloth
        .check(skirt.place.len(), &mut Vec::new())
        .expect("a cloth");
    let ball = SphereCollider {
        centre: Vec3::ZERO,
        radius: BALL_MM,
    };
    let settings = Settings {
        substeps,
        compression,
        ..Settings::default()
    };
    let mut state = State::new(&skirt.place, &skirt.buffers.inv_area);
    let (mut quiet, mut rest_s) = (0, None);
    for frame in 1..=60 * SECONDS {
        step(&mut state, &cloth, &Fabric::TELA, &settings, &ball);
        assert!(state.is_finite(), "not a number at frame {frame}");
        if top_speed(&state) < REST_SPEED_MM_S {
            quiet += 1;
            if quiet == REST_FRAMES && rest_s.is_none() {
                rest_s = Some(frame as f32 / 60.0);
            }
        } else {
            quiet = 0;
        }
    }
    let (rim, height) = skirt.rim(&state);
    let over_20 = (0..cloth.tris.len() / 3)
        .filter(|&t| {
            let s = stretch_of(&state, &cloth, t);
            s[0].max(s[1]) > 1.2
        })
        .count();
    Seen {
        rim,
        height,
        hang: skirt.hang(&state),
        over_20,
        seam: skirt.seam(&state),
        speed: top_speed(&state),
        rest_s,
    }
}

/// The skirt on the ball with and without the tape, at the pitch and the substeps of D77
/// and around them, with the compression of D79 and without.
#[test]
#[ignore = "a probe: prints a table"]
fn a_skirt_on_a_ball_keeps_its_waist() {
    println!(
        "ball of {BALL_MM} mm, waist {WAIST_MM} mm, skirt {LENGTH_MM} mm, calico, {SECONDS} s. \
         The rule (5 of D82): rim ≤ paper + {RIM_SLACK_MM} mm + {:.0}%, within {HOME_MM} mm of \
         home, hang ≤ {:+.0}%, no thread over 20%, at rest",
        100.0 * RIM_SLACK,
        100.0 * STRETCH_MAX
    );
    for (name, wheel) in [("wheel", 1.0), ("half wheel, one seam", 0.5)] {
        for pitch in [15.0, 10.0] {
            let skirt = Skirt::new(wheel, pitch);
            println!(
                "{name}, {pitch} mm: {} vertices, rim {:.1} mm on the paper, home at {:.1} mm",
                skirt.place.len(),
                skirt.paper,
                skirt.home
            );
            for substeps in [15, 20] {
                for (taped, compression) in [
                    (false, COMPRESSION_SOFT),
                    (true, COMPRESSION_SOFT),
                    (true, 1.0),
                ] {
                    let seen = drape(&skirt, taped, substeps, compression);
                    let still = seen.speed < REST_SPEED_MM_S;
                    let pass = still
                        && seen.rim <= skirt.paper * (1.0 + RIM_SLACK) + RIM_SLACK_MM
                        && (seen.height - skirt.home).abs() <= HOME_MM
                        && seen.hang <= STRETCH_MAX
                        && seen.over_20 == 0;
                    println!(
                        "  {substeps:2} sub, {:7}, compression ×{compression:<5}: rim {:6.1} mm \
                         (×{:.3}, {:+6.1} mm), {:+7.1} mm from home, hang {:+5.2}%, over 20%: \
                         {:3}{}, top speed {:6.1} mm/s, rest {} => {}",
                        if taped { "tape" } else { "no tape" },
                        seen.rim,
                        seen.rim / skirt.paper,
                        seen.rim - skirt.paper,
                        seen.height - skirt.home,
                        100.0 * seen.hang,
                        seen.over_20,
                        if skirt.sewn {
                            format!(", seam open {:.2} mm", seen.seam)
                        } else {
                            String::new()
                        },
                        seen.speed,
                        seen.rest_s
                            .map_or_else(|| format!("> {SECONDS} s"), |t| format!("{t:4.2} s")),
                        if pass { "passes" } else { "FAILS" },
                    );
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------------------
// M4-T07c: the tape on hips
// ---------------------------------------------------------------------------------------

/// Length of the skirt of M4-T07c, mm: half a wheel of calico this long weighs 130 g, two
/// thirds of the wheel skirt of the reference garments.
const HIPS_LENGTH_MM: f64 = 550.0;
/// How much the hips widen: mm of radius per mm going down. 0.19 is the mean of a 44 from
/// the waist to the hips.
const HIPS_SLOPE: f32 = 0.19;
/// The solve of a tape is whole up to this excess of the loop, mm, and cut beyond, where
/// it would turn a zigzag over: `π²·side/n`, see `cpu::bands`.
fn stable_excess(skirt: &Skirt) -> f32 {
    let n = skirt.ring.iter().filter(|v| **v & BAND_JUMP == 0).count() as f32;
    std::f32::consts::PI.powi(2) * skirt.paper / (n * n)
}

/// A cone round the y axis that widens downwards: at height `y` its radius is
/// `radius − slope·y`. The distance is exact (the apex is far above what the probe uses).
#[derive(Clone, Copy, Debug)]
struct Hips {
    radius: f32,
    slope: f32,
}

impl Hips {
    /// The cone whose shell, `CLOTH_THICKNESS_MM` off it, is at height 0 a circle of
    /// `shell` mm of radius.
    fn under(shell: f32, slope: f32) -> Self {
        let cos = 1.0 / slope.hypot(1.0);
        Self {
            radius: shell - CLOTH_THICKNESS_MM / cos,
            slope,
        }
    }
}

impl Collider for Hips {
    fn sample(&self, p: Vec3) -> (f32, Vec3) {
        let cos = 1.0 / self.slope.hypot(1.0);
        let around = p.x.hypot(p.z).max(1e-6);
        let distance = (around - (self.radius - self.slope * p.y)) * cos;
        (
            distance,
            Vec3::new(p.x / around * cos, self.slope * cos, p.z / around * cos),
        )
    }
}

/// How a skirt is draped on the hips.
#[derive(Clone, Copy, Debug)]
struct OnHips {
    slope: f32,
    friction: f32,
    substeps: u32,
    /// What the tape weighs, g per metre; `None` is no tape at all.
    tape_g_m: Option<f32>,
}

/// What the skirt on the hips looks like after [`SECONDS`].
struct OnHipsSeen {
    /// The rim against its tape, mm, and how far under home its vertices are on the mean.
    excess: f32,
    drop: f32,
    /// What a tape that carries the skirt without friction, and with all of it, would be
    /// too long by: `4π²·T·dt² / (n·m)`, see the test.
    excess_slick: f32,
    excess_rough: f32,
    speed: f32,
    rest_s: Option<f32>,
    over_20: usize,
    hang: f32,
}

fn drape_on_hips(skirt: &Skirt, case: &OnHips) -> OnHipsSeen {
    let n = skirt.ring.len();
    let band = [Band {
        first: 0,
        count: n as u32,
        rest0: skirt.paper,
        rest1: skirt.paper,
    }];
    let cloth = Cloth {
        bands: if case.tape_g_m.is_some() { &band } else { &[] },
        band_vertices: &skirt.ring,
        ..skirt.buffers.view()
    };
    cloth
        .check(skirt.place.len(), &mut Vec::new())
        .expect("a cloth");
    // The rim on the paper is `paper` long in `n − 1` sides: in space, a polygon of as
    // many sides inscribed in a circle of this radius.
    let sides = (n - 1) as f32;
    let shell = skirt.paper / (2.0 * sides * (std::f32::consts::PI / sides).sin());
    let hips = Hips::under(shell, case.slope);
    let fabric = Fabric {
        friction: case.friction,
        ..Fabric::TELA
    };
    let settings = Settings {
        substeps: case.substeps,
        compression: COMPRESSION_SOFT,
        ..Settings::default()
    };
    let mut state = State::new(&skirt.place, &skirt.buffers.inv_area);
    // The weight of the tape, as the width of cloth that weighs as much (`cpu::band_areas`:
    // the two vertices of the seam share one point of the loop).
    let density = fabric.density * 1e-6;
    let cloth_mm = case.tape_g_m.unwrap_or(0.0) * 1e3 / fabric.density;
    band_areas(&skirt.ring, skirt.paper, cloth_mm, |v, mm2| {
        state.pos[v].w = inv_area_with(state.pos[v].w, mm2);
    });
    let rim_g: f32 = skirt
        .ring
        .iter()
        .map(|v| density / state.pos[(v & !BAND_JUMP) as usize].w)
        .sum();
    let uniforms = Uniforms::new(&fabric, &settings);
    let (mut quiet, mut rest_s) = (0, None);
    for frame in 1..=60 * SECONDS {
        for _ in 0..case.substeps {
            substep(&mut state, &cloth, &uniforms, settings.scheme, &hips);
        }
        assert!(state.is_finite(), "not a number at frame {frame}");
        if top_speed(&state) < REST_SPEED_MM_S {
            quiet += 1;
            if quiet == REST_FRAMES && rest_s.is_none() {
                rest_s = Some(frame as f32 / 60.0);
            }
        } else {
            quiet = 0;
        }
    }
    let (rim, height) = skirt.rim(&state);
    // The tension that holds the skirt on a cone: `W / (2π·tan θ)` without friction, and
    // `W·(1 − μ·tan θ) / (2π·(tan θ + μ))` with all the friction there is.
    let weight: f32 = state
        .pos
        .iter()
        .filter(|p| p.w > 0.0)
        .map(|p| density / p.w)
        .sum::<f32>()
        * GRAVITY_MM_S2;
    let dt = STEP_SECONDS / case.substeps as f32;
    let per_tension = 4.0 * std::f32::consts::PI.powi(2) * dt * dt / (sides * rim_g / sides);
    let slick = weight / (std::f32::consts::TAU * case.slope);
    let rough = weight * (1.0 - case.friction * case.slope)
        / (std::f32::consts::TAU * (case.slope + case.friction));
    let over_20 = (0..cloth.tris.len() / 3)
        .filter(|&t| {
            let s = stretch_of(&state, &cloth, t);
            s[0].max(s[1]) > 1.2
        })
        .count();
    OnHipsSeen {
        excess: rim - skirt.paper,
        drop: -height,
        excess_slick: slick * per_tension,
        excess_rough: rough * per_tension,
        speed: top_speed(&state),
        rest_s,
        over_20,
        hang: skirt.hang(&state),
    }
}

/// M4-T07c, the cause on the smallest case that shows it: half a wheel of 550 mm (130 g)
/// hangs by its rim from a cone that widens downwards as hips do, 0.19 mm of radius per mm
/// (the correction of the tape, which is horizontal, is taken back whole by the skin and
/// its friction: `tan θ = 0.19 < μ = 0.4`). The tape is exactly as long as the shell of the
/// cone at height 0, "home"; nothing is too short for anything.
///
/// A constraint solved once per substep from a multiplier of zero carries a force only as
/// what is left of its violation: for a loop of `n` vertices of mass `m` under a tension
/// `T`, `C* = T·dt²·Σ w|∇C|² = 4π²·T·dt² / (n·m)`. The table says how long the rim stays
/// against its tape and how far under home, next to that `C*` for the tension that holds
/// the skirt without friction and with all of it: by the weight of the tape, by the
/// substeps and without friction. The solve of the tape is the one of D85, cut where it
/// would turn a zigzag over: a tape too light for its load slides instead of shaking, so
/// the rows of little weight are farther from the formula than M4-T07c measured them with
/// the whole solve (the formula is what a tape carries when it is not cut).
#[test]
#[ignore = "a probe: prints a table, a minute"]
fn a_tape_on_hips_carries_as_its_weight_lets_it() {
    let skirt = Skirt::cut(0.5, 15.0, HIPS_LENGTH_MM, 0.0);
    let base = OnHips {
        slope: HIPS_SLOPE,
        friction: Fabric::TELA.friction,
        substeps: 15,
        tape_g_m: Some(0.0),
    };
    let mut cases: Vec<(&str, OnHips)> = vec![(
        "no tape",
        OnHips {
            tape_g_m: None,
            ..base
        },
    )];
    for grams in [0.0, 5.0, 10.0, 20.0, 40.0] {
        cases.push((
            "tape",
            OnHips {
                tape_g_m: Some(grams),
                ..base
            },
        ));
    }
    for substeps in [20, 30, 60, 120] {
        cases.push(("no weight, more substeps", OnHips { substeps, ..base }));
        cases.push((
            "tape, more substeps",
            OnHips {
                substeps,
                tape_g_m: Some(20.0),
                ..base
            },
        ));
    }
    for grams in [0.0, 20.0, 40.0] {
        cases.push((
            "tape, no friction",
            OnHips {
                friction: 0.0,
                tape_g_m: Some(grams),
                ..base
            },
        ));
    }
    for slope in [0.3, 0.5] {
        cases.push(("no weight, steeper hips", OnHips { slope, ..base }));
    }
    println!(
        "half a wheel of {HIPS_LENGTH_MM} mm, waist {:.1} mm ({} vertices), calico, {SECONDS} s; \
         the solve of a tape turns a zigzag over beyond an excess of {:.1} mm",
        skirt.paper,
        skirt.ring.len(),
        stable_excess(&skirt)
    );
    let next = std::sync::Mutex::new(0_usize);
    let rows = std::sync::Mutex::new(vec![String::new(); cases.len()]);
    std::thread::scope(|scope| {
        for _ in 0..8 {
            scope.spawn(|| {
                loop {
                    let k = {
                        let mut next = next.lock().expect("a counter");
                        *next += 1;
                        *next - 1
                    };
                    let Some((what, case)) = cases.get(k) else {
                        break;
                    };
                    let seen = drape_on_hips(&skirt, case);
                    rows.lock().expect("the rows")[k] = format!(
                        "{what:26} slope {:.2}, μ {:.1}, {:3} sub, tape {:>4} g/m: rim {:+7.1} mm \
                         on its tape, {:+7.1} mm under home | C* {:5.1} mm without friction, \
                         {:5.1} with | hang {:+5.2}%, over 20%: {:3} | {:7.1} mm/s, rest {}",
                        case.slope,
                        case.friction,
                        case.substeps,
                        case.tape_g_m
                            .map_or_else(|| "none".to_owned(), |g| format!("{g:.0}")),
                        seen.excess,
                        seen.drop,
                        seen.excess_slick,
                        seen.excess_rough,
                        100.0 * seen.hang,
                        seen.over_20,
                        seen.speed,
                        seen.rest_s
                            .map_or_else(|| format!("> {SECONDS} s"), |t| format!("{t:4.2} s")),
                    );
                }
            });
        }
    });
    for row in rows.into_inner().expect("the rows") {
        println!("{row}");
    }
}
