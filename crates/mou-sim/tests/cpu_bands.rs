//! The tape along a closed loop of free border (D76, D85; M4-T07b, M4-T07c, M4-T13a): the
//! pass `cpu::bands` on loops whose answer is known, what holds on any loop, the limit that
//! keeps its solve stable, the weight of the finished edge (D83), and that a tape that is
//! not there, or is slack, leaves the solver as it was to the bit.
//!
//! Then the tape and the skin: what the skin gives back of a correction of the tape.

// `float_cmp`: "to the bit" is the claim of the tests that compare floats exactly.
#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::float_cmp
)]

mod cpu_common;

use cpu_common::{Diagonals, Sheet, TRIAL_CLOTH, buffers};
use glam::{DVec2, DVec3, Vec3};
use mou_sim::cpu::{
    BAND_CLOTH_MM, BAND_JUMP, Band, CLOTH_THICKNESS_MM, Cloth, ClothBuffers, ClothError, Collider,
    FOLD_GROWTH, Fabric, Link, SKIN_PASSES, Settings, SphereCollider, State, StrainScheme, Tuning,
    Uniforms, band_areas, bands, bend, collide, inv_area_with, links, predict, step,
    strain_colored, strain_jacobi, substep, substep_tuned, velocity,
};
use proptest::prelude::*;

/// Vertices alone: no triangle, no hinge, no link.
fn points(n: usize) -> ClothBuffers {
    ClothBuffers::build(&vec![DVec2::ZERO; n], &[], &[]).expect("nothing to colour")
}

/// The whole of `ring` as one tape of `rest` mm.
fn one_band(ring: &[u32], rest0: f32, rest1: f32) -> [Band; 1] {
    [Band {
        first: 0,
        count: ring.len() as u32,
        rest0,
        rest1,
    }]
}

fn uniforms(ramp: f32) -> Uniforms {
    Uniforms::new(
        &Fabric::TELA,
        &Settings {
            ramp,
            ..Settings::default()
        },
    )
}

/// Length of the loop in `f64`, the seams it crosses left out.
fn length(state: &State, ring: &[u32]) -> f64 {
    let at = |k: usize| state.pos[(ring[k % ring.len()] & !BAND_JUMP) as usize].truncate();
    (0..ring.len())
        .filter(|&k| ring[k] & BAND_JUMP == 0)
        .map(|k| f64::from(at(k).distance(at(k + 1))))
        .sum()
}

/// A regular polygon of `n` vertices of radius `r` in the plane `y = height`.
fn polygon(n: usize, r: f32, height: f32) -> Vec<Vec3> {
    (0..n)
        .map(|k| {
            let a = std::f32::consts::TAU * k as f32 / n as f32;
            Vec3::new(r * a.cos(), height, r * a.sin())
        })
        .collect()
}

/// The excess of a round loop of `n` equal sides `side` and equal masses up to which the
/// solve is whole: `π²·side/n` to first order, exactly `n·side·sin²(π/n)`.
fn round_limit(n: usize, side: f64) -> f64 {
    n as f64 * side * (std::f64::consts::PI / n as f64).sin().powi(2)
}

/// A regular polygon with equal masses shrinks along its radii, and along a radius the
/// length is linear: within the limit one solve brings it to the length of the tape
/// exactly, in its plane and round its centre.
#[test]
fn a_regular_loop_is_brought_to_its_tape_in_one_solve() {
    let n = 48;
    let buffers = points(n);
    let ring: Vec<u32> = (0..n as u32).collect();
    let place = polygon(n, 115.0, 1000.0);
    let mut state = State::new(&place, &vec![0.01; n]);
    let before = length(&state, &ring);
    assert!(round_limit(n, before / n as f64) > 3.0);
    let rest = (before - 2.0) as f32;
    let band = one_band(&ring, rest, rest);
    let cloth = Cloth {
        bands: &band,
        band_vertices: &ring,
        ..buffers.view()
    };
    assert_eq!(cloth.check(n, &mut Vec::new()), Ok(()));
    bands(&mut state, &cloth, &uniforms(1.0));
    let after = length(&state, &ring);
    assert!(
        (after - f64::from(rest)).abs() < 1e-3,
        "{before} mm brought to {after}, the tape is {rest}"
    );
    let shrink = f64::from(rest) / before;
    for (p, d) in state.pos.iter().zip(&state.disp) {
        assert!((p.y - 1000.0).abs() < 1e-4, "out of its plane: {p}");
        let r = f64::from(p.truncate().with_y(0.0).length());
        assert!((r - 115.0 * shrink).abs() < 1e-3, "radius {r}");
        // What moved is in the displacement of the substep: the velocity sees it.
        assert!((f64::from(d.truncate().length()) - 115.0 * (1.0 - shrink)).abs() < 1e-3);
    }
}

/// Beyond the limit the solve is cut, and on a regular polygon by a known amount: every
/// vertex moves inwards by a quarter of a side times its turning, `2·sin(π/n)`, so the
/// radius goes from `r` to `r·(1 − sin²(π/n))` however much too long the loop is. With the
/// vertices twice as heavy, the same: the limit is a displacement, not a force.
#[test]
fn a_regular_loop_far_too_long_shrinks_by_the_limit() {
    let n = 48;
    let buffers = points(n);
    let ring: Vec<u32> = (0..n as u32).collect();
    let sin2 = (std::f64::consts::PI / n as f64).sin().powi(2);
    for w in [0.01_f32, 0.005] {
        for tighter in [0.93_f64, 0.5] {
            let mut state = State::new(&polygon(n, 115.0, 0.0), &vec![w; n]);
            let before = length(&state, &ring);
            let rest = (before * tighter) as f32;
            let band = one_band(&ring, rest, rest);
            let cloth = Cloth {
                bands: &band,
                band_vertices: &ring,
                ..buffers.view()
            };
            bands(&mut state, &cloth, &uniforms(1.0));
            let after = length(&state, &ring);
            let limit = round_limit(n, before / n as f64);
            assert!(
                (before - after - limit).abs() < 1e-3,
                "w {w}, ×{tighter}: {} mm taken, the limit is {limit}",
                before - after
            );
            for p in &state.pos {
                let r = f64::from(p.truncate().length());
                assert!((r - 115.0 * (1.0 - sin2)).abs() < 1e-3, "radius {r}");
                assert!(p.y.abs() < 1e-4);
            }
        }
    }
}

/// The tape is one-sided: a loop within its length is not touched, to the bit.
#[test]
fn a_loop_within_its_tape_is_left_alone() {
    let n = 24;
    let buffers = points(n);
    let ring: Vec<u32> = (0..n as u32).collect();
    let mut state = State::new(&polygon(n, 100.0, 0.0), &vec![0.01; n]);
    let exact = length(&state, &ring) as f32;
    for rest in [exact * 1.000_01, exact * 1.5] {
        let band = one_band(&ring, rest, rest);
        let cloth = Cloth {
            bands: &band,
            band_vertices: &ring,
            ..buffers.view()
        };
        let was = state.clone();
        bands(&mut state, &cloth, &uniforms(1.0));
        assert_eq!(state.bytes(), was.bytes());
        assert_eq!(state.disp, was.disp);
    }
}

/// The length the loop may have follows the ramp, as the rest of a link does: a tape along
/// a gathered edge shortens with its cord (here by 2 mm in all; that a tape far shorter is
/// reached over many solves is `solved_again_a_loop_comes_to_its_tape`).
#[test]
fn the_tape_shortens_with_the_ramp() {
    let n = 40;
    let buffers = points(n);
    let ring: Vec<u32> = (0..n as u32).collect();
    let start = State::new(&polygon(n, 60.0, 0.0), &vec![0.02; n]);
    let paper = length(&start, &ring) as f32;
    // Within the limit of the solve (2.3 mm here), so that one solve is enough.
    assert!(round_limit(n, f64::from(paper) / n as f64) > 2.0);
    let band = one_band(&ring, paper, paper - 2.0);
    let cloth = Cloth {
        bands: &band,
        band_vertices: &ring,
        ..buffers.view()
    };
    for ramp in [0.0_f32, 0.25, 1.0] {
        let mut state = start.clone();
        bands(&mut state, &cloth, &uniforms(ramp));
        let want = f64::from(paper + ramp * -2.0);
        let after = length(&state, &ring);
        assert!(
            (after - want).abs() < 2e-3,
            "ramp {ramp}: {after}, not {want}"
        );
    }
}

/// A stadium: two straight sides and two half circles. Where the loop is straight the tape
/// has nothing to pull sideways: those vertices stay. A pinned vertex stays wherever it is.
#[test]
fn straight_stretches_and_pinned_vertices_stay() {
    let (half, straight) = (12_usize, 6_usize);
    let mut place = Vec::new();
    for side in 0..2 {
        let sign = if side == 0 { 1.0_f32 } else { -1.0 };
        for k in 0..straight {
            let x = sign * (-50.0 + 100.0 * k as f32 / straight as f32);
            place.push(Vec3::new(x, 0.0, -sign * 40.0));
        }
        for k in 0..half {
            let a = std::f32::consts::PI * k as f32 / half as f32;
            place.push(Vec3::new(
                sign * (50.0 + 40.0 * a.sin()),
                0.0,
                -sign * 40.0 * a.cos(),
            ));
        }
    }
    let n = place.len();
    let buffers = points(n);
    let ring: Vec<u32> = (0..n as u32).collect();
    let mut state = State::new(&place, &vec![0.01; n]);
    // The first vertex of the second half circle, where the loop turns.
    let pinned = 2 * straight + half + 1;
    state.pin(pinned);
    let rest = (length(&state, &ring) * 0.95) as f32;
    let band = one_band(&ring, rest, rest);
    let cloth = Cloth {
        bands: &band,
        band_vertices: &ring,
        ..buffers.view()
    };
    let was = state.clone();
    bands(&mut state, &cloth, &uniforms(1.0));
    assert!(length(&state, &ring) < length(&was, &ring) - 1.0);
    assert_eq!(state.pos[pinned], was.pos[pinned]);
    for side in 0..2 {
        // Inside a straight side: the first of its vertices is where the half circle ends.
        for k in 1..straight {
            let v = side * (straight + half) + k;
            let moved = state.pos[v].truncate().distance(was.pos[v].truncate());
            assert!(
                moved < 1e-4,
                "vertex {v} on a straight side moved {moved} mm"
            );
        }
    }
}

/// `Cloth::check` refuses the loops the pass cannot solve.
#[test]
fn check_refuses_bad_loops() {
    let n = 8;
    let buffers = points(n);
    let mut seen = Vec::new();
    let mut check = |bands: &[Band], vertices: &[u32]| {
        Cloth {
            bands,
            band_vertices: vertices,
            ..buffers.view()
        }
        .check(n, &mut seen)
    };
    let ring: Vec<u32> = (0..n as u32).collect();
    let two = [
        Band {
            first: 0,
            count: 4,
            rest0: 1.0,
            rest1: 1.0,
        },
        Band {
            first: 4,
            count: 4,
            rest0: 1.0,
            rest1: 1.0,
        },
    ];
    assert_eq!(check(&two, &ring), Ok(()));
    assert_eq!(check(&[], &[]), Ok(()));
    let mut across = ring.clone();
    across[3] |= BAND_JUMP;
    across[7] |= BAND_JUMP;
    assert_eq!(check(&one_band(&across, 1.0, 1.0), &across), Ok(()));

    // Past the end of the list.
    assert_eq!(
        check(&one_band(&ring, 1.0, 1.0), &ring[..7]),
        Err(ClothError::Length("bands"))
    );
    let huge = [Band {
        first: u32::MAX,
        count: 4,
        rest0: 1.0,
        rest1: 1.0,
    }];
    assert_eq!(check(&huge, &ring), Err(ClothError::Length("bands")));
    // A vertex that is not there, with and without the mark of a seam.
    for bad in [n as u32, n as u32 | BAND_JUMP] {
        let mut vertices = ring.clone();
        vertices[2] = bad;
        assert_eq!(
            check(&one_band(&vertices, 1.0, 1.0), &vertices),
            Err(ClothError::Index("bands"))
        );
    }
    // Two vertices are not a loop.
    assert!(matches!(
        check(&one_band(&ring[..2], 1.0, 1.0), &ring),
        Err(ClothError::Band(_))
    ));
    // A vertex twice in a loop, and in two loops.
    let mut twice = ring.clone();
    twice[5] = 1;
    assert!(matches!(
        check(&one_band(&twice, 1.0, 1.0), &twice),
        Err(ClothError::Band(_))
    ));
    let mut shared = ring.clone();
    shared[6] = 2 | BAND_JUMP;
    assert!(matches!(check(&two, &shared), Err(ClothError::Band(_))));
    // Two seams in a row, also round the end of the loop.
    for (a, b) in [(3, 4), (7, 0)] {
        let mut vertices = ring.clone();
        vertices[a] |= BAND_JUMP;
        vertices[b] |= BAND_JUMP;
        assert!(matches!(
            check(&one_band(&vertices, 1.0, 1.0), &vertices),
            Err(ClothError::Band(_))
        ));
    }
}

/// A sheet draped on a ball with a tape round its rim: slack, the steps give the same bytes
/// as without a tape; and without a tape and with the compression off, the same bytes as
/// the defaults (the solver of M4-T05).
#[test]
fn a_slack_tape_changes_no_byte() {
    let sheet = Sheet::new(8, 8, 10.0, Diagonals::Alternate);
    let buffers = buffers(&sheet, &[]);
    let rim = rim_of(&sheet);
    let band = one_band(&rim, 1.0e4, 1.0e4);
    let ball = SphereCollider {
        centre: Vec3::new(40.0, -40.0, -40.0),
        radius: 30.0,
    };
    for scheme in [StrainScheme::Colored, StrainScheme::Jacobi] {
        let settings = Settings {
            scheme,
            ..Settings::default()
        };
        let run = |cloth: &Cloth<'_>, settings: &Settings| {
            let mut state = State::new(&sheet.lying(0.0), &buffers.inv_area);
            for _ in 0..40 {
                step(&mut state, cloth, &Fabric::TELA, settings, &ball);
            }
            state
        };
        let plain = run(&buffers.view(), &settings);
        let taped = run(
            &Cloth {
                bands: &band,
                band_vertices: &rim,
                ..buffers.view()
            },
            &settings,
        );
        assert_eq!(plain.bytes(), taped.bytes(), "{scheme:?}");
        let explicit = run(
            &buffers.view(),
            &Settings {
                compression: 1.0,
                ..settings
            },
        );
        assert_eq!(plain.bytes(), explicit.bytes(), "{scheme:?}");
        // And a tape that pulls does change them: the test above is not vacuous.
        let tight = one_band(&rim, 250.0, 250.0);
        let pulled = run(
            &Cloth {
                bands: &tight,
                band_vertices: &rim,
                ..buffers.view()
            },
            &settings,
        );
        assert_ne!(plain.bytes(), pulled.bytes(), "{scheme:?}");
        assert!(pulled.is_finite());
        // The cloth resists (the rim is 320 mm on the paper): shorter, not 250.
        let (free, held) = (length(&plain, &rim), length(&pulled, &rim));
        assert!(held < free - 10.0, "{free} mm free, {held} with the tape");
    }
}

/// The rim of a sheet as a loop.
fn rim_of(sheet: &Sheet) -> Vec<u32> {
    let (nx, ny) = (sheet.nx, sheet.ny);
    let mut rim = Vec::new();
    rim.extend((0..nx).map(|i| sheet.index(i, 0) as u32));
    rim.extend((0..ny).map(|j| sheet.index(nx, j) as u32));
    rim.extend((0..nx).map(|i| sheet.index(nx - i, ny) as u32));
    rim.extend((0..ny).map(|j| sheet.index(0, ny - j) as u32));
    rim
}

/// A loop in space near a circle, with seams: `seams[k]` vertices after the `k`-th seam
/// the next one is crossed, the two vertices of a seam `gap` apart.
fn loop_with_seams(
    radii: &[(f32, f32)],
    seams: &[usize],
    gap: f32,
) -> (Vec<Vec3>, Vec<u32>, Vec<(usize, usize)>) {
    let n = radii.len();
    let mut place = Vec::new();
    let mut ring = Vec::new();
    let mut pairs = Vec::new();
    let mut next_seam = seams.first().copied().unwrap_or(usize::MAX);
    let mut seam = 0;
    for (k, &(dr, dy)) in radii.iter().enumerate() {
        let a = std::f32::consts::TAU * k as f32 / n as f32;
        let r = 100.0 * (1.0 + dr);
        let p = Vec3::new(r * a.cos(), 20.0 * dy, r * a.sin());
        ring.push(place.len() as u32);
        place.push(p);
        // Not at the last vertex: the first would be next to two seams when `n` is small.
        if k == next_seam && k + 2 < n {
            // The vertex on the other side of the seam: the same point of the garment.
            let last = ring.len() - 1;
            ring[last] |= BAND_JUMP;
            pairs.push((place.len() - 1, place.len()));
            ring.push(place.len() as u32);
            place.push(p + Vec3::new(0.0, gap, 0.0));
            seam += 1;
            next_seam = seams.get(seam).map_or(usize::MAX, |s| k + 2 + s);
        }
    }
    (place, ring, pairs)
}

/// The shorter of the two sides of entry `k` of the loop, each taken beyond the seam if the
/// step next to the vertex is one: what the limit of the solve is measured against.
fn shorter_side(state: &State, ring: &[u32], k: usize) -> f32 {
    let n = ring.len();
    let at = |i: usize| state.pos[(ring[i % n] & !BAND_JUMP) as usize].truncate();
    let jump = |i: usize| ring[i % n] & BAND_JUMP != 0;
    let before = if jump(k + n - 1) {
        k + n - 2
    } else {
        k + n - 1
    };
    let after = if jump(k) { k + 1 } else { k };
    at(before)
        .distance(at(before + 1))
        .min(at(after).distance(at(after + 1)))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    /// On any loop, with any masses and seams: nothing turns into NaN, a pinned vertex
    /// stays, the two vertices of a seam move by the same vector to the bit, the loop does
    /// not get longer, no vertex moves farther than half its shorter side (the limit of
    /// D85), and the corrections sum to no momentum when nothing is pinned. With equal
    /// masses the loop does not end shorter than its tape by more than half of what it was
    /// too long by.
    #[test]
    fn a_solve_on_any_loop(
        radii in prop::collection::vec((-0.08_f32..0.08, -1.0_f32..1.0), 6..60),
        seams in prop::collection::vec(0_usize..12, 0..4),
        masses in prop::collection::vec(0.002_f32..0.05, 1..8),
        equal in any::<bool>(),
        pinned in prop::option::of(0_usize..1000),
        tighter in 0.9_f32..1.1,
        ramp in 0.0_f32..=1.0,
    ) {
        let (place, ring, pairs) = loop_with_seams(&radii, &seams, 0.0);
        let n = place.len();
        let w: Vec<f32> = (0..n)
            .map(|v| if equal { masses[0] } else { masses[v % masses.len()] })
            .collect();
        let mut state = State::new(&place, &w);
        if let Some(p) = pinned {
            state.pin(p % n);
        }
        let buffers = points(n);
        let before = length(&state, &ring);
        let rest = before as f32 * tighter;
        // The ramp is half way between two lengths whose mean is `rest`.
        let band = one_band(&ring, rest * 1.2, rest * 1.2 + (rest - rest * 1.2) / ramp.max(0.5));
        let cloth = Cloth { bands: &band, band_vertices: &ring, ..buffers.view() };
        prop_assert_eq!(cloth.check(n, &mut Vec::new()), Ok(()));
        let u = uniforms(ramp.max(0.5));
        let limit = f64::from(band[0].rest0 + u.ramp * (band[0].rest1 - band[0].rest0));
        let was = state.clone();
        bands(&mut state, &cloth, &u);
        prop_assert!(state.is_finite());
        let after = length(&state, &ring);
        if before <= limit {
            prop_assert_eq!(state.bytes(), was.bytes());
        } else {
            let excess = before - limit;
            prop_assert!(after <= before + 1e-3, "{} then {}", before, after);
            if equal && pinned.is_none() {
                prop_assert!(after - limit >= -0.5 * excess - 1e-3, "{} past the tape", limit - after);
            }
        }
        for k in 0..ring.len() {
            let v = (ring[k] & !BAND_JUMP) as usize;
            let moved = state.pos[v].truncate().distance(was.pos[v].truncate());
            let side = shorter_side(&was, &ring, k);
            prop_assert!(moved <= 0.5 * side * (1.0 + 1e-4) + 1e-5, "{} mm on a side of {}", moved, side);
        }
        if let Some(p) = pinned {
            prop_assert_eq!(state.pos[p % n], was.pos[p % n]);
        }
        for &(a, b) in &pairs {
            let (da, db) = (state.pos[a] - was.pos[a], state.pos[b] - was.pos[b]);
            if was.pos[a].w > 0.0 && was.pos[b].w > 0.0 {
                prop_assert_eq!(da.truncate(), db.truncate());
            } else {
                // Sewn to a pinned vertex: one body with it.
                prop_assert_eq!((da.truncate(), db.truncate()), (Vec3::ZERO, Vec3::ZERO));
            }
        }
        if pinned.is_none() {
            let mut momentum = DVec3::ZERO;
            let mut scale = 0.0_f64;
            // Read on the displacement of the substep, which is the correction itself: a
            // solve cut at its limit moves a vertex by hundredths of mm, and the difference
            // of two positions 100 mm from the origin is rounded to a part in a thousand
            // of that.
            for (moved, w) in state.disp.iter().zip(&w) {
                let d = moved.truncate().as_dvec3() / f64::from(*w);
                momentum += d;
                scale += d.length();
            }
            prop_assert!(momentum.length() <= 1e-4 * scale + 1e-6, "{} of {}", momentum.length(), scale);
        }
    }

    /// Solved again and again a loop comes to the length of its tape, seams or not, also
    /// when the seams are open (the step across a seam is in neither the length nor the
    /// tape): a few millimetres a solve, never longer than it was, and no faster than the
    /// limit lets it.
    #[test]
    fn solved_again_a_loop_comes_to_its_tape(
        radii in prop::collection::vec((-0.08_f32..0.08, -1.0_f32..1.0), 6..60),
        seams in prop::collection::vec(0_usize..12, 0..4),
        gap in 0.0_f32..15.0,
        tighter in 0.8_f32..0.99,
    ) {
        let (place, ring, _) = loop_with_seams(&radii, &seams, gap);
        let n = place.len();
        let mut state = State::new(&place, &vec![0.01; n]);
        let buffers = points(n);
        let rest = length(&state, &ring) as f32 * tighter;
        let band = one_band(&ring, rest, rest);
        let cloth = Cloth { bands: &band, band_vertices: &ring, ..buffers.view() };
        let u = uniforms(1.0);
        let near = |length: f64| (length - f64::from(rest)).abs() <= 1e-3 * f64::from(rest);
        let mut now = length(&state, &ring);
        let mut solves = 0;
        while !near(now) && solves < SOLVES_MAX {
            bands(&mut state, &cloth, &u);
            let after = length(&state, &ring);
            prop_assert!(after <= now + 1e-3, "solve {}: {} then {}", solves, now, after);
            now = after;
            solves += 1;
        }
        prop_assert!(state.is_finite());
        prop_assert!(near(now), "{} for {} after {} solves", now, rest, solves);
    }

    /// Within the limit the solve is the whole one: on a loop without seams and with equal
    /// masses, too long by less than the cut allows, one solve takes away at least half of
    /// the excess (all of it to first order). The limit and the denominator are worked out
    /// here in `f64`, from the turning of the loop at each vertex.
    #[test]
    fn within_the_limit_a_solve_takes_the_excess(
        radii in prop::collection::vec((-0.08_f32..0.08, -1.0_f32..1.0), 6..60),
        w in 0.002_f32..0.05,
        part in 0.05_f64..0.9,
    ) {
        let (place, ring, _) = loop_with_seams(&radii, &[], 0.0);
        let n = place.len();
        let mut state = State::new(&place, &vec![w; n]);
        let at = |k: usize| place[k % n].as_dvec3();
        let (mut turning, mut shortest) = (0.0_f64, f64::MAX);
        for k in 0..n {
            let (t_in, t_out) = ((at(k + n) - at(k + n - 1)).normalize(), (at(k + 1) - at(k)).normalize());
            turning += (t_in - t_out).length_squared();
            shortest = shortest.min(at(k).distance(at(k + 1)));
        }
        // `|Δλ| ≤ shortest / (4w)` and `C = |Δλ|·w·Σ|∇C|²`.
        let excess = part * 0.25 * shortest * turning;
        let before = length(&state, &ring);
        let rest = (before - excess) as f32;
        let band = one_band(&ring, rest, rest);
        let buffers = points(n);
        let cloth = Cloth { bands: &band, band_vertices: &ring, ..buffers.view() };
        bands(&mut state, &cloth, &uniforms(1.0));
        let left = length(&state, &ring) - f64::from(rest);
        prop_assert!(left.abs() <= 0.5 * excess + 1e-3, "{} of {} left", left, excess);
    }

    /// The weight of a finished edge (D83) on any loop: the shares sum to the width of cloth
    /// times the length whatever the seams, every vertex is called once and in order, the
    /// two vertices of a seam take the same, which is half of what the others take.
    #[test]
    fn the_weight_of_an_edge_is_shared_out_whole(
        radii in prop::collection::vec((-0.08_f32..0.08, -1.0_f32..1.0), 6..60),
        seams in prop::collection::vec(0_usize..12, 0..4),
        length_mm in 50.0_f32..2000.0,
        cloth_mm in 1.0_f32..300.0,
    ) {
        let (_, ring, pairs) = loop_with_seams(&radii, &seams, 0.0);
        let mut added = vec![0.0_f32; ring.len()];
        let mut called = Vec::new();
        band_areas(&ring, length_mm, cloth_mm, |v, mm2| {
            added[v] += mm2;
            called.push(v as u32);
        });
        let plain: Vec<u32> = ring.iter().map(|v| v & !BAND_JUMP).collect();
        prop_assert_eq!(&called, &plain);
        let sum: f64 = added.iter().map(|a| f64::from(*a)).sum();
        let whole = f64::from(cloth_mm) * f64::from(length_mm);
        prop_assert!((sum - whole).abs() <= 1e-5 * whole, "{} of {}", sum, whole);
        let points = (ring.len() - pairs.len()) as f32;
        let share = cloth_mm * length_mm / points;
        let mut sewn = vec![false; ring.len()];
        for &(a, b) in &pairs {
            prop_assert_eq!(added[a], added[b]);
            prop_assert_eq!(added[a], 0.5 * share);
            sewn[a] = true;
            sewn[b] = true;
        }
        for (v, a) in added.iter().enumerate() {
            if !sewn[v] {
                prop_assert_eq!(*a, share);
            }
        }
    }
}

/// Solves [`solved_again_a_loop_comes_to_its_tape`] gives a loop: one takes at most about
/// `π²·side/n` of the length, a fraction `π²/n²` of the loop, and a loop of 6 to 60 vertices
/// has up to 20% to lose.
const SOLVES_MAX: usize = 4000;

/// A loop the pass has nothing to hold on to gives numbers and moves nothing, or little:
/// two vertices of a side at the same place (the limit is zero: the tape waits), every
/// vertex at the same place, every vertex pinned, and a loop that goes along a line and
/// comes back on it (it turns only at its two ends).
#[test]
fn degenerate_loops_give_numbers() {
    let n = 12;
    let buffers = points(n);
    let ring: Vec<u32> = (0..n as u32).collect();
    let solve = |place: &[Vec3], w: f32, rest: f32| {
        let mut state = State::new(place, &vec![w; n]);
        let band = one_band(&ring, rest, rest);
        let cloth = Cloth {
            bands: &band,
            band_vertices: &ring,
            ..buffers.view()
        };
        assert_eq!(cloth.check(n, &mut Vec::new()), Ok(()));
        let was = state.clone();
        bands(&mut state, &cloth, &uniforms(1.0));
        assert!(state.is_finite());
        assert!(state.disp.iter().all(|d| d.is_finite()));
        (was, state)
    };
    // A side of no length: the limit is zero and nothing moves, to the bit.
    let mut place = polygon(n, 50.0, 0.0);
    place[5] = place[4];
    let (was, now) = solve(&place, 0.01, 100.0);
    assert_eq!(now.bytes(), was.bytes());
    // Every vertex at one point: no length, no excess.
    let (was, now) = solve(&vec![Vec3::new(3.0, 4.0, 5.0); n], 0.01, 0.0);
    assert_eq!(now.bytes(), was.bytes());
    // Every vertex pinned: the corrections are `0 × finite`.
    let (was, now) = solve(&polygon(n, 50.0, 0.0), 0.0, 100.0);
    assert_eq!(now.bytes(), was.bytes());
    // Out along a line and back on it: only the two ends turn, and they come nearer.
    let line: Vec<Vec3> = (0..n)
        .map(|k| Vec3::new(10.0 * k.min(n - k) as f32, 0.0, 0.0))
        .collect();
    let (was, now) = solve(&line, 0.01, 60.0);
    assert!(length(&now, &ring) < length(&was, &ring));
    for (p, q) in now.pos.iter().zip(&was.pos) {
        assert!(p.y == 0.0 && p.z == 0.0, "off the line: {p}");
        assert!((p.x - q.x).abs() <= 5.0, "{} mm on sides of 10", p.x - q.x);
    }
}

/// The weight of the finished edge (D83): `BAND_CLOTH_MM` of calico is the 20 g/m the
/// probes of M4-T07c measured, a pinned vertex stays pinned, a ring that is all seams or
/// empty gets nothing, and a vertex of the waist of a 44 (720 mm in 48 points on a nodal
/// area of 113 mm²) becomes some twenty times as heavy.
#[test]
fn the_weight_of_a_finished_edge() {
    let g_per_m = BAND_CLOTH_MM * 1e-3 * Fabric::TELA.density;
    assert!((g_per_m - 20.0).abs() < 0.1, "{g_per_m} g/m");
    assert_eq!(inv_area_with(0.0, 100.0), 0.0);
    assert_eq!(inv_area_with(0.01, 0.0), 0.01);
    assert_eq!(inv_area_with(0.01, 100.0), 1.0 / 200.0);
    band_areas(&[], 100.0, BAND_CLOTH_MM, |_, _| panic!("an empty ring"));
    band_areas(&[BAND_JUMP, 1 | BAND_JUMP], 100.0, BAND_CLOTH_MM, |_, _| {
        panic!("a ring of seams")
    });
    let ring: Vec<u32> = (0..48).collect();
    let mut w = vec![1.0_f32 / 113.0; 48];
    band_areas(&ring, 720.0, BAND_CLOTH_MM, |v, mm2| {
        w[v] = inv_area_with(w[v], mm2);
    });
    for w in &w {
        let times = (1.0 / w) / 113.0;
        assert!((times - 18.65).abs() < 0.05, "{times} times as heavy");
    }
}

// ---------------------------------------------------------------------------------------
// The tape and the skin (M4-T07c)
// ---------------------------------------------------------------------------------------

/// A cone round the y axis that widens downwards by `slope` mm of radius per mm: hips. Its
/// shell (the cone `CLOTH_THICKNESS_MM` thicker, where the cloth rides) has the radius
/// `shell` at height 0.
#[derive(Clone, Copy, Debug)]
struct Cone {
    shell: f32,
    slope: f32,
}

impl Cone {
    /// Cosine of the angle the cone makes with the vertical.
    fn cos(self) -> f32 {
        1.0 / self.slope.hypot(1.0)
    }

    /// A regular polygon of `n` vertices on the shell at height `y`.
    fn ring(self, n: usize, y: f32) -> Vec<Vec3> {
        polygon(n, self.shell - self.slope * y, y)
    }
}

impl Collider for Cone {
    fn sample(&self, p: Vec3) -> (f32, Vec3) {
        let around = p.x.hypot(p.z).max(1e-6);
        let radius = self.shell - CLOTH_THICKNESS_MM / self.cos() - self.slope * p.y;
        (
            (around - radius) * self.cos(),
            Vec3::new(p.x / around, self.slope, p.z / around) * self.cos(),
        )
    }
}

/// Why a tape does not pull a waist up, and holds it only by its weight (M4-T07c). A loop
/// that lies on hips, too long for its tape (by 2.4 mm: within the limit of the solve): the
/// tape moves every vertex inwards, in the plane of the loop, and the loop is as long as
/// its tape; then the skin pushes the vertices out again, and its friction takes back the
/// part along the skin, all of it when the slope is under the friction angle
/// (`tan θ = 0.19`, `μ = 0.4`). The vertices are where they were, to a micron: the tape has
/// only pressed. On a slope over the friction angle (1.37: the ball of `probe_band.rs`) the
/// same two passes take the loop up the slope and shorten it.
#[test]
fn under_the_friction_angle_the_skin_gives_back_all_the_tape_took() {
    let n = 48;
    let buffers = points(n);
    let ring: Vec<u32> = (0..n as u32).collect();
    let u = uniforms(1.0);
    for (slope, low, held) in [(0.19_f32, -2.0_f32, true), (1.37, -0.3, false)] {
        let cone = Cone {
            shell: 115.0,
            slope,
        };
        // The tape is as long as the shell at height 0; the loop lies lower, where the
        // cone is wider: 2.4 and 2.6 mm too long.
        let rest = length(&State::new(&cone.ring(n, 0.0), &vec![0.01; n]), &ring) as f32;
        let mut state = State::new(&cone.ring(n, low), &vec![0.01; n]);
        let was = state.clone();
        let excess = length(&state, &ring) - f64::from(rest);
        assert!(excess > 2.0 && excess < 3.0, "{excess} mm too long");
        let band = one_band(&ring, rest, rest);
        let cloth = Cloth {
            bands: &band,
            band_vertices: &ring,
            ..buffers.view()
        };
        bands(&mut state, &cloth, &u);
        let taped = length(&state, &ring) - f64::from(rest);
        assert!(
            taped.abs() < 1e-2,
            "slope {slope}: the tape leaves {taped} mm"
        );
        collide(&mut state, &cone, &u);
        let left = length(&state, &ring) - f64::from(rest);
        for (now, then) in state.pos.iter().zip(&was.pos) {
            let moved = (*now - *then).truncate();
            if held {
                assert!(moved.length() < 1e-3, "slope {slope}: moved {moved}");
            } else {
                assert!(moved.y > 0.1, "slope {slope}: moved {moved}");
            }
        }
        if held {
            assert!((left - excess).abs() < 1e-2, "{left} mm of {excess} left");
        } else {
            assert!(left < 0.6 * excess, "{left} mm of {excess} left");
        }
    }
}

/// A loop with a zigzag across its plane, far longer than its tape. A whole solve would
/// turn the zigzag over and make it larger (what M4-T07b saw as a waist that shakes at
/// 8 to 24 m/s); cut at the limit it flattens it, no vertex goes past the plane, and solved
/// again the zigzag only gets smaller.
#[test]
fn a_zigzag_is_flattened_and_never_turned_over() {
    let n = 48;
    let buffers = points(n);
    let ring: Vec<u32> = (0..n as u32).collect();
    let mut place = polygon(n, 115.0, 0.0);
    for (k, p) in place.iter_mut().enumerate() {
        p.y = if k % 2 == 0 { 1.0 } else { -1.0 };
    }
    let start = State::new(&place, &vec![0.01; n]);
    let rest = (length(&start, &ring) * 0.95) as f32;
    let band = one_band(&ring, rest, rest);
    let cloth = Cloth {
        bands: &band,
        band_vertices: &ring,
        ..buffers.view()
    };
    let mut state = start.clone();
    bands(&mut state, &cloth, &uniforms(1.0));
    for v in 0..n {
        let (was, flat) = (start.pos[v].y, state.pos[v].y);
        assert!(flat * was > -0.05 && flat.abs() < 0.2, "vertex {v}: {flat}");
    }
    let (was, cut) = (length(&start, &ring), length(&state, &ring));
    assert!(
        cut < was - 5.0 && cut > f64::from(rest),
        "{was} mm to {cut}"
    );
    let mut wave = state.pos.iter().map(|p| p.y.abs()).fold(0.0, f32::max);
    for solve in 0..20 {
        bands(&mut state, &cloth, &uniforms(1.0));
        let now = state.pos.iter().map(|p| p.y.abs()).fold(0.0, f32::max);
        assert!(now <= wave + 1e-5, "solve {solve}: from {wave} to {now}");
        wave = now;
    }
}

// ---------------------------------------------------------------------------------------
// M4-T13a: without loops, the solver of before
// ---------------------------------------------------------------------------------------

/// FNV-1a over the bits of positions and velocities, little-endian whatever the machine.
fn fingerprint(state: &State) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for v in state.pos.iter().chain(&state.vel) {
        for x in v.to_array() {
            for byte in x.to_bits().to_le_bytes() {
                hash = (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3);
            }
        }
    }
    hash
}

/// The sheet of [`a_slack_tape_changes_no_byte`] with a link that closes, on the ball,
/// without loops and with the compression off.
fn sheet_on_the_ball(scheme: StrainScheme, substeps: u32) -> (ClothBuffers, State, Settings) {
    let sheet = Sheet::new(8, 8, 10.0, Diagonals::Alternate);
    let pair = [Link {
        a: 0,
        b: 80,
        rest0: 100.0,
        rest1: 20.0,
    }];
    let buffers = buffers(&sheet, &pair);
    let settings = Settings {
        scheme,
        substeps,
        ramp: 0.5,
        compression: 1.0,
        ..Settings::default()
    };
    let state = State::new(&sheet.lying(0.0), &buffers.inv_area);
    (buffers, state, settings)
}

const BALL: SphereCollider = SphereCollider {
    centre: Vec3::new(40.0, -40.0, -40.0),
    radius: 30.0,
};

/// What [`sheet_on_the_ball`] is after 60 steps, by scheme and substeps, as the solver gave
/// it at `2c6e2fb`, before `cpu::bands` took the limit of D85 and the diagnoses of M4-T07c
/// left `cpu.rs`: recorded there with this very test, in debug and in release.
const BEFORE_T13A: [(StrainScheme, u32, u64); 4] = [
    (StrainScheme::Colored, 15, 0x19cd_342e_32f2_90ce),
    (StrainScheme::Colored, 20, 0xd894_8641_8fba_3601),
    (StrainScheme::Jacobi, 15, 0x6c28_dac0_b7c0_eb6e),
    (StrainScheme::Jacobi, 20, 0xb864_31b5_c063_b9bc),
];

/// One step of the solver with one pass of the skin in a substep, as it was until the
/// crease of the armpit (`cpu::collide`, "A crease narrower than the cloth"): the passes of
/// `cpu::substep` in its order, `collide` once and not [`SKIN_PASSES`] times.
///
/// And with the bending of before the folds were pushed open (`cpu::fold`): pulled over the
/// ball by two corners the sheet folds past 105°, and a cloth that is not whole yet
/// ([`FOLD_GROWTH`]) is bent by the quadratic term alone. Only `bend` is told so.
fn step_one_skin_pass(state: &mut State, cloth: &Cloth<'_>, settings: &Settings) {
    let u = Uniforms::new(&TRIAL_CLOTH, settings);
    let not_whole = Uniforms {
        growth: 0.5 * FOLD_GROWTH,
        ..u
    };
    for _ in 0..settings.substeps {
        predict(state, &u);
        match settings.scheme {
            StrainScheme::Colored => strain_colored(state, cloth, &u),
            StrainScheme::Jacobi => strain_jacobi(state, cloth, &u),
        }
        bend(state, cloth, &not_whole);
        links(state, cloth, &u);
        bands(state, cloth, &u);
        collide(state, &BALL, &u);
        velocity(state, &u);
    }
}

/// Without loops, with the compression off and one pass of the skin, the solver is the one
/// of before M4-T13a, to the bit: the same fingerprints. The passes are `f32` sums,
/// products, quotients and square roots in a fixed order, which IEEE 754 rounds the same
/// everywhere, so the numbers hold on any machine; if they ever fail with `cpu.rs`
/// untouched, look at what turned a product and a sum into one operation.
///
/// With the two passes of the skin of `cpu::substep` the bits are others even on an exact
/// ball: the second pushes again by what the rounding of the first left under the
/// thickness. The pass itself is the one of before, which is what this holds. The cloth is
/// the one the fingerprints were taken with ([`TRIAL_CLOTH`]), not the Tela of today.
#[test]
fn without_loops_the_solver_is_the_one_of_before() {
    for (scheme, substeps, before) in BEFORE_T13A {
        let (buffers, mut state, settings) = sheet_on_the_ball(scheme, substeps);
        for _ in 0..60 {
            step_one_skin_pass(&mut state, &buffers.view(), &settings);
        }
        assert!(state.is_finite());
        assert_eq!(
            fingerprint(&state),
            before,
            "{scheme:?} at {substeps} substeps: 0x{:016x}",
            fingerprint(&state)
        );
    }
}

/// And it is the six other passes in their order, with nothing of the tape in between: a
/// substep without loops, a substep with [`Tuning::OFF`], and the passes called one by one
/// with `bands` left out give the same bytes, displacements and scratch included.
#[test]
fn without_loops_a_substep_is_the_six_other_passes() {
    for scheme in [StrainScheme::Colored, StrainScheme::Jacobi] {
        let (buffers, start, settings) = sheet_on_the_ball(scheme, 15);
        let cloth = buffers.view();
        let u = Uniforms::new(&Fabric::TELA, &settings);
        let (mut whole, mut tuned, mut by_hand) = (start.clone(), start.clone(), start.clone());
        for _ in 0..300 {
            substep(&mut whole, &cloth, &u, scheme, &BALL);
            substep_tuned(&mut tuned, &cloth, &u, scheme, &Tuning::OFF, &BALL);
            predict(&mut by_hand, &u);
            match scheme {
                StrainScheme::Colored => strain_colored(&mut by_hand, &cloth, &u),
                StrainScheme::Jacobi => strain_jacobi(&mut by_hand, &cloth, &u),
            }
            bend(&mut by_hand, &cloth, &u);
            links(&mut by_hand, &cloth, &u);
            for _ in 0..SKIN_PASSES {
                collide(&mut by_hand, &BALL, &u);
            }
            velocity(&mut by_hand, &u);
        }
        assert_eq!(whole, by_hand, "{scheme:?}");
        assert_eq!(whole, tuned, "{scheme:?}");
        assert_ne!(whole.pos, start.pos);
    }
}
