//! The passes of the reference solver one by one (M4-T05): growth of the rest metric (D61),
//! seam pairs and cords (D63), the skin and its friction (D67), bending, and what the solver
//! does with inputs that are degenerate or wrong.

// `float_cmp`: "to the bit" is the claim of the tests that compare floats exactly.
#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::float_cmp
)]

mod cpu_common;

use cpu_common::{Diagonals, Sheet, TRIAL_CLOTH, buffers, buffers_uv, stretch_range, top_speed};
use glam::{DVec2, DVec3, Vec3};
use mou_sim::cpu::{
    CLOTH_THICKNESS_MM, ClothBuffers, ClothError, Collider, Fabric, GRAVITY_MM_S2, Link,
    NoCollider, PlaneCollider, Settings, SphereCollider, State, StrainScheme, hinges_from_uv, step,
    stretch_of,
};

const SCHEMES: [StrainScheme; 2] = [StrainScheme::Colored, StrainScheme::Jacobi];

fn weightless(scheme: StrainScheme) -> Settings {
    Settings {
        scheme,
        gravity: Vec3::ZERO,
        damping: 6.0,
        ..Settings::default()
    }
}

fn run<C: Collider>(
    state: &mut State,
    buffers: &ClothBuffers,
    settings: &Settings,
    collider: &C,
    steps: usize,
) {
    run_in(&Fabric::TELA, state, buffers, settings, collider, steps);
}

fn run_in<C: Collider>(
    fabric: &Fabric,
    state: &mut State,
    buffers: &ClothBuffers,
    settings: &Settings,
    collider: &C,
    steps: usize,
) {
    for _ in 0..steps {
        step(state, &buffers.view(), fabric, settings, collider);
    }
    assert!(state.is_finite());
}

// ---- Growth (D61) ----

/// With the start metric equal to the paper the growth changes nothing, to the bit: a
/// garment with no paper added must fall the same whatever the growth says.
#[test]
fn growth_with_the_metric_of_the_paper_changes_nothing() {
    for scheme in SCHEMES {
        let fall = |growth: f32| {
            let sheet = Sheet::new(8, 8, 10.0, Diagonals::Alternate);
            let buffers = buffers(&sheet, &[]);
            let mut state = State::new(&sheet.lying(0.0), &buffers.inv_area);
            state.pin(sheet.index(0, 0));
            state.pin(sheet.index(8, 0));
            run(
                &mut state,
                &buffers,
                &Settings {
                    scheme,
                    growth,
                    ..Settings::default()
                },
                &NoCollider,
                40,
            );
            state
        };
        let grown = fall(1.0);
        for growth in [0.0, 0.3, 0.999] {
            assert!(
                fall(growth) == grown,
                "{scheme:?}: growth {growth} changed the fall"
            );
        }
    }
}

/// A sheet that starts squashed by a map `J` (here sheared and shorter along the warp) with
/// the start metric `JᵀJ`: at growth 0 it is at rest as it is; as the growth goes to 1 it
/// becomes the paper; halfway its metric is halfway.
#[test]
fn growth_takes_a_squashed_sheet_to_the_paper() {
    /// Stretches are reached to this (the fabric is calico and nothing pulls).
    const STRETCH_TOL: f32 = 2.0e-3;
    let (ju, jv) = (DVec2::new(1.0, 0.0), DVec2::new(0.3, 0.6));
    let metric0 = [ju.dot(ju) as f32, ju.dot(jv) as f32, jv.dot(jv) as f32];
    for scheme in SCHEMES {
        let sheet = Sheet::new(6, 6, 10.0, Diagonals::Alternate);
        let mut buffers = buffers(&sheet, &[]);
        for rest in &mut buffers.tri_rest {
            rest.metric0 = metric0;
        }
        let place: Vec<Vec3> = sheet
            .xy
            .iter()
            .map(|p| {
                let q = ju * p.x + jv * p.y;
                Vec3::new(q.x as f32, q.y as f32, 0.0)
            })
            .collect();
        let mut state = State::new(&place, &buffers.inv_area);

        run(
            &mut state,
            &buffers,
            &Settings {
                growth: 0.0,
                ..weightless(scheme)
            },
            &NoCollider,
            30,
        );
        let moved = state
            .pos
            .iter()
            .zip(&place)
            .map(|(p, q)| (p.truncate() - *q).length())
            .fold(0.0, f32::max);
        assert!(
            moved < 1.0e-3,
            "{scheme:?}: at growth 0 the squashed sheet moved by {moved} mm"
        );

        run(
            &mut state,
            &buffers,
            &Settings {
                growth: 0.5,
                ..weightless(scheme)
            },
            &NoCollider,
            240,
        );
        let (lo, hi) = stretch_range(&state, &buffers.view());
        // metric0 + ½·(I − metric0)
        let half = [
            f32::midpoint(1.0, metric0[0]).sqrt(),
            f32::midpoint(1.0, metric0[2]).sqrt(),
            0.5 * metric0[1],
        ];
        for k in 0..3 {
            assert!(
                (lo[k] - half[k]).abs() < STRETCH_TOL && (hi[k] - half[k]).abs() < STRETCH_TOL,
                "{scheme:?}: halfway {lo:?}..{hi:?}, expected {half:?}"
            );
        }

        run(&mut state, &buffers, &weightless(scheme), &NoCollider, 240);
        let (lo, hi) = stretch_range(&state, &buffers.view());
        for (k, paper) in [1.0, 1.0, 0.0].into_iter().enumerate() {
            assert!(
                (lo[k] - paper).abs() < STRETCH_TOL && (hi[k] - paper).abs() < STRETCH_TOL,
                "{scheme:?}: grown {lo:?}..{hi:?}"
            );
        }
    }
}

// ---- Seam pairs and cords (D63) ----

/// Two panels `nx × ny` squares of 10 mm side by side, `gap` mm apart, upright, with a seam
/// pair between each vertex of the right side of the first and its mate on the left side of
/// the second. Returns the buffers, the places and the pairs as (first, second).
fn two_panels(nx: usize, ny: usize, gap: f64) -> (ClothBuffers, Vec<Vec3>, Vec<(usize, usize)>) {
    let panel = Sheet::new(nx, ny, 10.0, Diagonals::Alternate);
    let n = panel.vertex_count();
    let width = nx as f64 * 10.0;
    // On the paper the two panels are apart; in space the second starts `gap` from the first.
    let mut uv = panel.xy.clone();
    uv.extend(panel.xy.iter().map(|p| *p + DVec2::new(width + 100.0, 0.0)));
    let mut tris = panel.tris.clone();
    tris.extend(panel.tris.iter().map(|&v| v + n as u32));
    let mut place = panel.upright();
    place.extend(
        panel
            .xy
            .iter()
            .map(|p| Vec3::new((p.x + width + gap) as f32, p.y as f32, 0.0)),
    );
    let pairs: Vec<(usize, usize)> = (0..=ny)
        .map(|j| (panel.index(nx, j), n + panel.index(0, j)))
        .collect();
    let links: Vec<Link> = pairs
        .iter()
        .map(|&(a, b)| Link {
            a: a as u32,
            b: b as u32,
            rest0: gap as f32,
            rest1: 0.0,
        })
        .collect();
    (buffers_uv(&uv, &tris, &links), place, pairs)
}

fn widest_pair(state: &State, pairs: &[(usize, usize)]) -> f32 {
    pairs
        .iter()
        .map(|&(a, b)| (state.pos[a] - state.pos[b]).truncate().length())
        .fold(0.0, f32::max)
}

/// A seam that starts open closes with the ramp: at ramp 0 nothing moves, at ramp 1 every
/// pair is together, and the panels are not stretched by it.
#[test]
fn seam_pairs_close_with_the_ramp() {
    /// A closed pair without load is closed to this, mm.
    const CLOSED_MM: f32 = 0.01;
    for scheme in SCHEMES {
        let (buffers, place, pairs) = two_panels(4, 6, 30.0);
        let mut state = State::new(&place, &buffers.inv_area);
        run(
            &mut state,
            &buffers,
            &Settings {
                ramp: 0.0,
                ..weightless(scheme)
            },
            &NoCollider,
            20,
        );
        assert!(
            state
                .pos
                .iter()
                .zip(&place)
                .all(|(p, q)| p.truncate() == *q),
            "moved at ramp 0"
        );
        // 1.5 s of ramp (D63), then half a second closed.
        for n in 1..=120_u32 {
            let ramp = (n as f32 / 90.0).min(1.0);
            run(
                &mut state,
                &buffers,
                &Settings {
                    ramp,
                    ..weightless(scheme)
                },
                &NoCollider,
                1,
            );
        }
        let gap = widest_pair(&state, &pairs);
        let (lo, hi) = stretch_range(&state, &buffers.view());
        println!("seam {scheme:?}: widest pair {gap:.5} mm, stretch {lo:?}..{hi:?}");
        assert!(gap < CLOSED_MM, "{scheme:?}: a pair is {gap} mm apart");
        assert!(hi[0] < 1.01 && hi[1] < 1.01 && lo[0] > 0.99 && lo[1] > 0.99);
    }
}

/// A panel hanging from another by a seam (the first is held by its top row, the second only
/// by the pairs): at rest every pair is within the millimetre of the plan's criterion.
#[test]
fn a_seam_holds_a_hanging_panel() {
    /// Criterion 2 of the milestone: every sewn pair within 1 mm.
    const SEWN_MM: f32 = 1.0;
    for scheme in SCHEMES {
        let (buffers, place, pairs) = two_panels(6, 12, 0.0);
        let mut state = State::new(&place, &buffers.inv_area);
        for i in 0..=6 {
            state.pin(12 * 7 + i);
        }
        run(
            &mut state,
            &buffers,
            &Settings {
                scheme,
                damping: 3.0,
                ..Settings::default()
            },
            &NoCollider,
            480,
        );
        let gap = widest_pair(&state, &pairs);
        println!(
            "hanging seam {scheme:?}: widest pair {gap:.4} mm, speed {:.3}",
            top_speed(&state)
        );
        assert!(gap < SEWN_MM, "{scheme:?}: a pair is {gap} mm apart");
    }
}

/// A cord along one side of a panel (D63: "Arriccia" on a free edge) with a ratio of 2,
/// pulled in over the ramp. A vertex in two pieces of cord is fine: they get two colours.
///
/// The side gets shorter, but **not to half**: a piece of cord is an edge of the mesh, and
/// the cloth along that edge refuses to be compressed as much as it refuses to be stretched,
/// so cord and cloth meet in between (measured: the side ends at 75% of its length, not
/// 50%). Gathers smaller than the mesh need a cloth that gives in compression: an open
/// point of M4-T05, for M4-T16. What must hold here: it shortens, the far side does not,
/// nothing blows up, and with a ratio of 1 nothing happens at all.
///
/// The cloth is [`TRIAL_CLOTH`], which the 2 mm of the far side were taken with: how far the
/// gathers reach across a strip of 50 mm grows with the bending length, and with the Tela of
/// D182 the far side comes to 122.2 mm. That is the cloth, not the cord.
#[test]
fn a_cord_shortens_a_free_edge() {
    for scheme in SCHEMES {
        let gather = |ratio: f32| {
            let sheet = Sheet::new(12, 5, 10.0, Diagonals::Alternate);
            let cord: Vec<Link> = (0..12)
                .map(|i| Link {
                    a: sheet.index(i, 0) as u32,
                    b: sheet.index(i + 1, 0) as u32,
                    rest0: 10.0,
                    rest1: 10.0 / ratio,
                })
                .collect();
            let buffers = buffers(&sheet, &cord);
            assert!(buffers.link_colors.len() == 3, "a chain is two colours");
            // A ripple, or the sheet has no reason to leave its plane and fold.
            let place: Vec<Vec3> = sheet
                .upright()
                .iter()
                .map(|p| Vec3::new(p.x, p.y, 0.5 * (p.x * 0.3).sin()))
                .collect();
            let mut state = State::new(&place, &buffers.inv_area);
            for n in 1..=240_u32 {
                let ramp = (n as f32 / 90.0).min(1.0);
                run_in(
                    &TRIAL_CLOTH,
                    &mut state,
                    &buffers,
                    &Settings {
                        ramp,
                        ..weightless(scheme)
                    },
                    &NoCollider,
                    1,
                );
            }
            let side = |j: usize| -> f32 {
                (0..12)
                    .map(|i| {
                        (state.pos[sheet.index(i, j)] - state.pos[sheet.index(i + 1, j)])
                            .truncate()
                            .length()
                    })
                    .sum()
            };
            (side(0), side(5))
        };
        let (near, far) = gather(2.0);
        println!(
            "cord {scheme:?}: side {near:.2} mm of 120 (rest of the cord 60), far side {far:.2} mm"
        );
        assert!(
            near < 0.85 * 120.0,
            "{scheme:?}: the cord did not shorten the side: {near} mm"
        );
        assert!(
            near > 60.0 - 0.5,
            "{scheme:?}: shorter than the cord: {near} mm"
        );
        assert!(
            (far - 120.0).abs() < 2.0,
            "{scheme:?}: the far side is {far} mm"
        );
        let (near, far) = gather(1.0);
        assert!(
            (near - 120.0).abs() < 0.01 && (far - 120.0).abs() < 0.01,
            "{scheme:?}: {near} {far}"
        );
    }
}

/// Pairs that are already together stay together and give no NaN, with a rest of zero and
/// with a rest that is not.
#[test]
fn coincident_pairs_are_harmless() {
    let sheet = Sheet::new(2, 2, 10.0, Diagonals::Same);
    for rest in [0.0, 3.0] {
        let links = [Link {
            a: 0,
            b: 8,
            rest0: rest,
            rest1: rest,
        }];
        let buffers = buffers(&sheet, &links);
        let mut place = sheet.upright();
        place[8] = place[0];
        let mut state = State::new(&place, &buffers.inv_area);
        run(
            &mut state,
            &buffers,
            &weightless(StrainScheme::Colored),
            &NoCollider,
            30,
        );
        if rest == 0.0 {
            assert!((state.pos[0] - state.pos[8]).truncate().length() < 1.0e-4);
        }
    }
}

// ---- The skin (D67) ----

/// A sheet dropped on a ball: no vertex ever closer than the thickness (to the 0.1 mm of the
/// criterion of M4-T15), and it comes to rest draped over it.
#[test]
fn a_sheet_on_a_ball_stays_out_of_it() {
    /// M4-T15: no vertex under 1.9 mm.
    const CLOSEST_MM: f32 = 1.9;
    let ball = SphereCollider {
        centre: Vec3::new(80.0, -62.5, -80.0),
        radius: 60.0,
    };
    for scheme in SCHEMES {
        let sheet = Sheet::new(16, 16, 10.0, Diagonals::Alternate);
        let buffers = buffers(&sheet, &[]);
        let mut state = State::new(&sheet.lying(0.0), &buffers.inv_area);
        let settings = Settings {
            scheme,
            damping: 2.0,
            ..Settings::default()
        };
        let mut closest = f32::MAX;
        for _ in 0..300 {
            run(&mut state, &buffers, &settings, &ball, 1);
            let near = state
                .pos
                .iter()
                .map(|p| ball.sample(p.truncate()).0)
                .fold(f32::MAX, f32::min);
            closest = closest.min(near);
        }
        let lowest = state.pos.iter().map(|p| p.y).fold(f32::MAX, f32::min);
        println!(
            "ball {scheme:?}: closest {closest:.4} mm, lowest vertex {lowest:.1} mm, speed {:.2}",
            top_speed(&state)
        );
        assert!(
            closest >= CLOSEST_MM,
            "{scheme:?}: a vertex at {closest} mm from the ball"
        );
        assert!(lowest < -20.0, "{scheme:?}: the sheet did not drape");
    }
}

/// A small sheet lying on a slope of `degrees`, released for `seconds`: how far it went
/// down the slope, mm.
fn slide(degrees: f32, friction: f32, seconds: f32, scheme: StrainScheme) -> f32 {
    let (sin, cos) = degrees.to_radians().sin_cos();
    let normal = Vec3::new(sin, cos, 0.0);
    let down = Vec3::new(cos, -sin, 0.0);
    let slope = PlaneCollider {
        point: Vec3::ZERO,
        normal,
    };
    let sheet = Sheet::new(3, 3, 10.0, Diagonals::Alternate);
    let buffers = buffers(&sheet, &[]);
    let place: Vec<Vec3> = sheet
        .xy
        .iter()
        .map(|p| normal * CLOTH_THICKNESS_MM + down * p.x as f32 + Vec3::Z * p.y as f32)
        .collect();
    let mut state = State::new(&place, &buffers.inv_area);
    let fabric = Fabric {
        friction,
        ..Fabric::TELA
    };
    let settings = Settings {
        scheme,
        damping: 0.0,
        ..Settings::default()
    };
    let steps = (seconds * 60.0).round() as usize;
    for _ in 0..steps {
        step(&mut state, &buffers.view(), &fabric, &settings, &slope);
    }
    assert!(state.is_finite());
    let n = place.len() as f32;
    state
        .pos
        .iter()
        .zip(&place)
        .map(|(p, q)| (p.truncate() - *q).dot(down))
        .sum::<f32>()
        / n
}

/// Coulomb friction: under the angle of friction (`tan θ = μ`: 21.8° for 0.4) the sheet
/// stays where it is; above it slides with the acceleration `g·(sin θ − μ·cos θ)`.
#[test]
fn friction_holds_under_its_angle_and_slides_above() {
    /// A sheet that holds has not moved by this in two seconds, mm.
    const HELD_MM: f32 = 0.01;
    /// The slide is the analytic one to this.
    const SLIDE_TOL: f32 = 0.03;
    for scheme in SCHEMES {
        for degrees in [10.0, 20.0] {
            let moved = slide(degrees, 0.4, 2.0, scheme);
            assert!(
                moved.abs() < HELD_MM,
                "{scheme:?}: at {degrees}° it moved by {moved} mm"
            );
        }
        for degrees in [24.0_f32, 35.0] {
            let (sin, cos) = degrees.to_radians().sin_cos();
            let exact = 0.5 * GRAVITY_MM_S2 * (sin - 0.4 * cos) * 0.5 * 0.5;
            let moved = slide(degrees, 0.4, 0.5, scheme);
            println!("slope {scheme:?} {degrees}°: {moved:.2} mm, exact {exact:.2} mm");
            assert!(
                (moved / exact - 1.0).abs() < SLIDE_TOL,
                "{scheme:?} {degrees}°: {moved} against {exact}"
            );
        }
        // Without friction it is free fall along the slope.
        let exact = 0.5 * GRAVITY_MM_S2 * 10.0_f32.to_radians().sin() * 0.5 * 0.5;
        let moved = slide(10.0, 0.0, 0.5, scheme);
        assert!(
            (moved / exact - 1.0).abs() < SLIDE_TOL,
            "{scheme:?}: {moved} against {exact}"
        );
    }
}

// ---- Bending ----

/// `Σ ½·|Σ kᵢxᵢ|²` over the hinges of a sheet of `n × n` squares of 5 mm rolled on a cylinder
/// of radius 100 mm whose axis makes `angle` with the warp, over what a plate has on the
/// area the hinges cover, `½·A/R²`.
fn cylinder_energy_ratio(diagonals: Diagonals, angle: f64) -> f64 {
    let n = 24;
    let sheet = Sheet::new(n, n, 5.0, diagonals);
    let radius = 100.0_f64;
    let (sin, cos) = angle.sin_cos();
    let place: Vec<DVec3> = sheet
        .xy
        .iter()
        .map(|p| {
            let (arc, axis) = (cos * p.x + sin * p.y, cos * p.y - sin * p.x);
            let turn = arc / radius;
            DVec3::new(radius * turn.sin(), axis, radius * turn.cos())
        })
        .collect();
    let hinges = hinges_from_uv(&sheet.xy, &sheet.tris);
    // Every inner edge of the lattice is a hinge: 3·n² − 2·n for n × n squares.
    assert_eq!(hinges.len(), 3 * n * n - 2 * n);
    let energy: f64 = hinges
        .iter()
        .map(|h| {
            let q: DVec3 = (0..4)
                .map(|i| place[h.v[i] as usize] * f64::from(h.k[i]))
                .sum();
            0.5 * q.length_squared()
        })
        .sum();
    // The squares on the rim have no hinge across the rim: n − 1 of the n rows fold.
    let covered = (n * (n - 1)) as f64 * 25.0;
    energy / (0.5 * covered / (radius * radius))
}

/// The weights of the hinges against a known surface: rolled on a cylinder along the warp
/// or the weft, a sheet has the bending energy of a plate, `½·k_bend·A/R²`, whichever way
/// the squares are cut. Along the diagonals of the squares the hinges are stiffer, by a
/// factor that depends on the cut and is at most 3: it is what a hinge model does (Grinspun
/// et al. 2006, "Computing discrete shape operators on general meshes"), kept in sight here.
#[test]
fn hinge_weights_give_the_energy_of_a_plate_along_the_threads() {
    /// Chords instead of arcs at a pitch of a twentieth of the radius.
    const ENERGY_TOL: f64 = 0.005;
    use std::f64::consts::{FRAC_PI_2, FRAC_PI_4};
    for diagonals in [Diagonals::Same, Diagonals::Alternate] {
        for angle in [0.0, FRAC_PI_2] {
            let ratio = cylinder_energy_ratio(diagonals, angle);
            assert!(
                (ratio - 1.0).abs() < ENERGY_TOL,
                "{diagonals:?} at {angle}: {ratio}"
            );
        }
        let skew = [FRAC_PI_4, -FRAC_PI_4].map(|angle| cylinder_energy_ratio(diagonals, angle));
        println!("cylinder {diagonals:?}: energy over the plate's at ±45°: {skew:?}");
        assert!(
            skew.iter().all(|&r| r > 0.9 && r < 3.2),
            "{diagonals:?}: {skew:?}"
        );
    }
    let sheet = Sheet::new(4, 4, 10.0, Diagonals::Alternate);
    for h in hinges_from_uv(&sheet.xy, &sheet.tris) {
        assert!(
            h.k.iter().sum::<f32>() == 0.0,
            "weights that do not sum to zero"
        );
    }
}

/// A strip `6 × 2` squares of 20 mm held level by its first two columns, with the bending
/// stiffness `bend`, left to sag for ten seconds: how far its free end went down, mm.
fn sag(bend: f32, substeps: u32, scheme: StrainScheme, diagonals: Diagonals) -> f32 {
    let sheet = Sheet::new(6, 2, 20.0, diagonals);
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
        scheme,
        damping: 5.0,
        ..Settings::default()
    };
    for _ in 0..600 {
        step(&mut state, &buffers.view(), &fabric, &settings, &NoCollider);
    }
    assert!(state.is_finite());
    -state.pos[sheet.index(6, 1)].y
}

/// A clamped strip sags as a beam. With a weight `q = ρ·g` per area and no Poisson effect
/// the free end of an overhang `L` goes down by `q·L⁴ / (8·k_bend)` (Euler–Bernoulli, small
/// deflections); a chain of `n = L/h` hinges with lumped weights, which is what the mesh is
/// along the strip, by `q·h⁴/k_bend · ½·(n·(n+1)/2)²`, which tends to the first from above
/// (1.44 times it for the five squares here: the hinge at the clamp turns for a whole
/// square). The solver must give the second: run at 240 substeps, where the compliance of
/// the fabric dominates its own, with a stiffness chosen for a sag of 4% of the overhang.
#[test]
fn a_clamped_strip_sags_as_a_beam() {
    /// Measured: +16% and +18% on the chain. A lattice of hinges has modes softer than a
    /// plate's (with the chequerboard cut the bend along a thread is held at every other
    /// vertex only; with the other cut it twists as it bends), and 3% is the solver.
    const BEAM_TOL: f32 = 0.25;
    let (overhang, squares) = (100.0_f32, 5.0_f32);
    let load = 150.0e-6 * GRAVITY_MM_S2;
    let bend = load * overhang.powi(4) / (8.0 * 4.0);
    let chain = load * 20.0_f32.powi(4) / bend * 0.5 * (squares * (squares + 1.0) / 2.0).powi(2);
    for diagonals in [Diagonals::Same, Diagonals::Alternate] {
        let got = sag(bend, 240, StrainScheme::Colored, diagonals);
        println!(
            "beam {diagonals:?}: sag {got:.3} mm, chain of hinges {chain:.3} mm, beam 4.000 mm"
        );
        assert!(
            (got / chain - 1.0).abs() < BEAM_TOL,
            "{diagonals:?}: {got} mm against {chain}"
        );
    }
}

/// The stiffer in bending, the less a strip sags, with the settings of the product.
#[test]
fn a_stiffer_strip_sags_less() {
    for scheme in SCHEMES {
        let sags =
            [8.0e2, 8.0e3, 8.0e4, 8.0e5].map(|bend| sag(bend, 15, scheme, Diagonals::Alternate));
        println!("sag of 100 mm {scheme:?}: {sags:?} mm for bend 8e2, 8e3 (calico), 8e4, 8e5");
        assert!(sags.windows(2).all(|w| w[0] > w[1]), "{scheme:?}: {sags:?}");
        assert!(sags[0] > 80.0, "{scheme:?}: silk that stands: {sags:?}");
    }
}

// ---- Inputs ----

/// `Cloth::check` accepts what the builders make and names what is wrong with the rest.
#[test]
fn check_names_what_is_wrong() {
    let sheet = Sheet::new(3, 3, 10.0, Diagonals::Alternate);
    let n = sheet.vertex_count();
    let links = [
        Link {
            a: 0,
            b: 5,
            rest0: 1.0,
            rest1: 0.0,
        },
        Link {
            a: 5,
            b: 9,
            rest0: 1.0,
            rest1: 0.0,
        },
    ];
    let good = buffers(&sheet, &links);
    let mut seen = Vec::new();
    assert_eq!(good.view().check(n, &mut seen), Ok(()));
    let is = |r: Result<(), ClothError>, want: fn(&ClothError) -> bool| r.as_ref().is_err_and(want);

    let mut bad = good.clone();
    bad.tris[4] = n as u32;
    assert!(is(bad.view().check(n, &mut seen), |e| matches!(
        e,
        ClothError::Index("tris")
    )));

    let mut bad = good.clone();
    bad.tri_rest.pop();
    assert!(is(bad.view().check(n, &mut seen), |e| matches!(
        e,
        ClothError::Length(_)
    )));

    // Two triangles of one colour that share a vertex: all in one colour.
    let mut bad = good.clone();
    bad.tri_colors = vec![0, bad.tri_order.len() as u32];
    assert!(is(bad.view().check(n, &mut seen), |e| matches!(
        e,
        ClothError::Colour(_)
    )));

    let mut bad = good.clone();
    bad.tri_order[1] = bad.tri_order[0];
    assert!(is(bad.view().check(n, &mut seen), |e| matches!(
        e,
        ClothError::Colour(_)
    )));

    let mut bad = good.clone();
    bad.link_colors = vec![0, 2];
    assert!(is(bad.view().check(n, &mut seen), |e| matches!(
        e,
        ClothError::Colour(_)
    )));

    let mut bad = good.clone();
    bad.vert_tri_entries.swap(0, 5);
    assert!(is(bad.view().check(n, &mut seen), |e| matches!(
        e,
        ClothError::Rows(_)
    )));

    let mut bad = good.clone();
    bad.hinges[0].v[3] = n as u32;
    assert!(is(bad.view().check(n, &mut seen), |e| matches!(
        e,
        ClothError::Index("hinges")
    )));

    let mut bad = good.clone();
    bad.hinges[0].v.swap(0, 1);
    assert!(is(bad.view().check(n, &mut seen), |e| matches!(
        e,
        ClothError::Rows(_)
    )));
}

/// Degenerate inputs give no NaN: a triangle flat on the paper (it is inert), a garment
/// collapsed to a point, flat triangles in space, everything pinned.
#[test]
fn degenerate_inputs_give_numbers() {
    for scheme in SCHEMES {
        // A sliver on the paper: three points on a line, among good triangles.
        let uv = [
            DVec2::ZERO,
            DVec2::new(10.0, 0.0),
            DVec2::new(20.0, 0.0),
            DVec2::new(10.0, 10.0),
        ];
        let tris = [0, 1, 3, 1, 2, 3, 0, 2, 1];
        let sliver = buffers_uv(&uv, &tris, &[]);
        assert!(sliver.tri_rest[2].inv == [0.0; 4] && sliver.tri_rest[2].inv_area == 0.0);
        let place: Vec<Vec3> = uv
            .iter()
            .map(|p| Vec3::new(p.x as f32, p.y as f32, 0.0))
            .collect();
        let mut state = State::new(&place, &sliver.inv_area);
        run(
            &mut state,
            &sliver,
            &Settings {
                scheme,
                ..Settings::default()
            },
            &NoCollider,
            30,
        );

        let sheet = Sheet::new(4, 4, 10.0, Diagonals::Alternate);
        let buffers = buffers(&sheet, &[]);
        // Collapsed to a point.
        let mut state = State::new(
            &vec![Vec3::new(3.0, 4.0, 5.0); sheet.vertex_count()],
            &buffers.inv_area,
        );
        run(
            &mut state,
            &buffers,
            &Settings {
                scheme,
                ..Settings::default()
            },
            &NoCollider,
            30,
        );
        // Collapsed to a line: every triangle flat in space.
        let line: Vec<Vec3> = sheet
            .xy
            .iter()
            .map(|p| Vec3::new(p.x as f32, 0.0, 0.0))
            .collect();
        let mut state = State::new(&line, &buffers.inv_area);
        run(
            &mut state,
            &buffers,
            &Settings {
                scheme,
                ..Settings::default()
            },
            &NoCollider,
            30,
        );
        // Everything pinned, and stretched: nothing moves.
        let stretched: Vec<Vec3> = sheet.upright().iter().map(|p| *p * 1.5).collect();
        let mut state = State::new(&stretched, &vec![0.0; sheet.vertex_count()]);
        run(
            &mut state,
            &buffers,
            &Settings {
                scheme,
                ..Settings::default()
            },
            &NoCollider,
            5,
        );
        assert!(
            state
                .pos
                .iter()
                .zip(&stretched)
                .all(|(p, q)| p.truncate() == *q)
        );
        assert!(stretch_of(&state, &buffers.view(), 0)[0] > 1.4);
    }
}
