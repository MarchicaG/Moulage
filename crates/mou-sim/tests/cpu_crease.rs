//! A crease of the skin narrower than the cloth is thick (`cpu::collide`, "A crease narrower
//! than the cloth"): the smallest case of what kept `corpetto-piega` at size 54 from coming
//! to rest, its armhole pulled up into the armpit (`docs/plans/M4-note.md`, "Corpetto 54:
//! perché non si ferma").
//!
//! One vertex, pulled into the crease by a soft link to a pinned one beyond it, as the
//! tension of the cloth pulls the bottom of an armhole: about half a millimetre a substep.
//! Pushed out of one wall at a time it goes from one to the other for ever; pushed out of both
//! at once (D134) it rests where they leave it room, with one pass as with the
//! [`SKIN_PASSES`] of the solver.

// Small whole numbers of degrees and tenths of a millimetre.
#![allow(clippy::cast_precision_loss)]

use glam::Vec3;
use mou_sim::cpu::{
    CLOTH_THICKNESS_MM, Cloth, Collider, Csr, Fabric, Link, SKIN_PASSES, STEP_SECONDS, Settings,
    State, Uniforms, bands, bend, collide, links, predict, strain_colored, velocity,
};
use proptest::prelude::*;

/// D81: at rest under this, mm/s.
const REST_MM_S: f32 = 10.0;

/// The substeps of the product (D86).
const SUBSTEPS: u32 = 30;

/// Two flat walls that meet on the z axis and open downwards, as an armpit does: each
/// leans by `lean` (radians, under a right angle) from the horizontal, so they meet at
/// `π − 2·lean`. The field is the distance from the nearer wall, and its slope that wall's:
/// across the plane `x = 0` the slope turns from one to the other, as the slope of the
/// field of the product does on a plane of its nodes. The cloth has room under
/// `y = −thickness / cos(lean)` on that plane, and nowhere above.
struct Crease {
    lean: f32,
    /// How fast the field grows off each wall, mm per mm: 1 for a true distance, less in a
    /// field blended between nodes. The thickness off the wall is where it always is.
    steep: [f32; 2],
}

impl Crease {
    fn walls(&self) -> [Vec3; 2] {
        let (sin, cos) = self.lean.sin_cos();
        [Vec3::new(sin, -cos, 0.0), Vec3::new(-sin, -cos, 0.0)]
    }

    /// The highest point with room for the cloth.
    fn tip(&self) -> Vec3 {
        Vec3::new(0.0, -CLOTH_THICKNESS_MM / self.lean.cos(), 0.0)
    }
}

impl Collider for Crease {
    fn sample(&self, p: Vec3) -> (f32, Vec3) {
        let (distance, normal, _) = self.sample_steep(p);
        (distance, normal)
    }

    fn sample_steep(&self, p: Vec3) -> (f32, Vec3, f32) {
        let [a, b] = [0, 1].map(|k| {
            let (wall, steep) = (self.walls()[k], self.steep[k]);
            let off = p.dot(wall) - CLOTH_THICKNESS_MM;
            (CLOTH_THICKNESS_MM + steep * off, wall, steep)
        });
        if a.0 < b.0 { a } else { b }
    }
}

/// How the vertex is pulled.
#[derive(Clone, Copy, Debug)]
struct Pull {
    /// The pinned end of the link is this far beyond the tip of the crease, mm, and the
    /// link is at rest when the vertex is half of it from the tip: beyond the skin.
    reach: f32,
    /// The pull leans by this from straight up, radians.
    tilt: f32,
    /// The part of what the link is off by that a substep gives back, in `(0, 1]`.
    give: f32,
    /// Where the vertex starts, from the tip, mm.
    from: Vec3,
}

/// The vertex after `frames` steps with `skin_passes` passes of the skin in a substep: its
/// speed, mm/s, and where it is.
fn pulled(crease: &Crease, pull: &Pull, skin_passes: u32, frames: u32) -> (f32, Vec3) {
    /// A vertex of the bottom of an armhole at 15 mm: 144 mm² of cloth.
    const INV_AREA: f32 = 1.0 / 144.0;
    let tip = crease.tip();
    let pin = tip + Vec3::new(pull.tilt.sin(), pull.tilt.cos(), 0.0) * pull.reach;
    let positions = [tip + pull.from, pin];
    let link = [Link {
        a: 0,
        b: 1,
        rest0: 0.5 * pull.reach,
        rest1: 0.5 * pull.reach,
    }];
    let cloth = Cloth {
        tris: &[],
        tri_rest: &[],
        tri_order: &[],
        tri_colors: &[0],
        vert_tris: Csr {
            offsets: &[0, 0, 0],
            entries: &[],
        },
        hinges: &[],
        vert_hinges: Csr {
            offsets: &[0, 0, 0],
            entries: &[],
        },
        links: &link,
        link_colors: &[0, 1],
        bands: &[],
        band_vertices: &[],
    };
    cloth.check(2, &mut Vec::new()).expect("a cloth");
    let mut state = State::new(&positions, &[INV_AREA, 0.0]);
    #[allow(clippy::cast_precision_loss)]
    let dt = STEP_SECONDS / SUBSTEPS as f32;
    // `Δx = C·w / (w + α̃)` with `α̃ = ρ·compliance / dt²`: the link gives `give` of what
    // it is off by when `α̃ = w·(1 − give) / give`.
    let density = Fabric::TELA.density * 1e-6;
    let settings = Settings {
        substeps: SUBSTEPS,
        link_compliance: INV_AREA * (1.0 - pull.give) / pull.give * dt * dt / density,
        ..Settings::default()
    };
    let u = Uniforms::new(&Fabric::TELA, &settings);
    for _ in 0..frames * SUBSTEPS {
        // `cpu::substep`, with `skin_passes` passes of the skin.
        predict(&mut state, &u);
        strain_colored(&mut state, &cloth, &u);
        bend(&mut state, &cloth, &u);
        links(&mut state, &cloth, &u);
        bands(&mut state, &cloth, &u);
        for _ in 0..skin_passes {
            collide(&mut state, crease, &u);
        }
        velocity(&mut state, &u);
    }
    assert!(state.is_finite());
    (state.vel[0].truncate().length(), state.pos[0].truncate())
}

/// The armpit of the 54: walls at a right angle, the vertex pulled straight in.
const ARMPIT: Crease = Crease {
    lean: std::f32::consts::FRAC_PI_4,
    steep: [1.0; 2],
};
const ARMHOLE: Pull = Pull {
    reach: 10.0,
    tilt: 0.0,
    give: 0.1,
    from: Vec3::new(0.3, -1.0, 0.0),
};

/// One pass is enough: both walls push together. Pushed by the nearer alone the vertex was
/// thrown from one to the other every substep and never slowed (197 mm/s after one second and
/// after five).
#[test]
fn with_one_pass_a_vertex_pulled_into_a_crease_rests() {
    let (speed, at) = pulled(&ARMPIT, &ARMHOLE, 1, 60);
    assert!(speed < 1e-3, "{speed}");
    assert!((at - ARMPIT.tip()).length() < 1e-3, "{at}");
}

/// The armpit of the bodice at 46 in the field of the product: the slope is 0.57 mm per mm
/// off one wall and 1.01 off the other, 107 degrees apart, and a push by the depth falls short
/// of the first. The vertex went on at 140 mm/s.
#[test]
fn a_vertex_rests_in_a_crease_where_the_field_is_not_steep() {
    let crease = Crease {
        lean: 53.5_f32.to_radians(),
        steep: [0.57, 1.0],
    };
    for skin_passes in [1, SKIN_PASSES] {
        let (speed, at) = pulled(&crease, &ARMHOLE, skin_passes, 60);
        assert!(speed < 1e-3, "{speed}");
        assert!((at - crease.tip()).length() < 1e-3, "{at}");
    }
}

/// While the garment is put on the walls push one at a time, as they always did: to the bit
/// what a wall alone gives, the depth along its normal less the friction.
#[test]
fn while_the_garment_grows_one_wall_pushes_at_a_time() {
    let start = ARMPIT.tip() + Vec3::new(0.3, 1.0, 0.0);
    let pushed = |growth: f32| {
        let mut state = State::new(&[start], &[1.0 / 144.0]);
        let settings = Settings {
            growth,
            ..Settings::default()
        };
        collide(
            &mut state,
            &ARMPIT,
            &Uniforms::new(&Fabric::TELA, &settings),
        );
        state.pos[0].truncate()
    };
    let (distance, normal) = ARMPIT.sample(start);
    let one_wall = start + normal * (CLOTH_THICKNESS_MM - distance);
    assert!((pushed(0.99) - one_wall).length() < 1e-5);
    assert!((pushed(1.0) - ARMPIT.tip()).length() < 1e-5);
}

/// With the two passes of the solver it rests at the tip of the room the two
/// walls leave, at the thickness from both.
#[test]
fn with_two_passes_a_vertex_pulled_into_a_crease_rests() {
    assert_eq!(SKIN_PASSES, 2);
    let (speed, at) = pulled(&ARMPIT, &ARMHOLE, SKIN_PASSES, 60);
    eprintln!("two passes: {speed} mm/s after 1 s, at {at}");
    assert!(speed < 1e-3, "{speed}");
    let [a, b] = ARMPIT.walls();
    assert!((at.dot(a) - CLOTH_THICKNESS_MM).abs() < 1e-3, "{at}");
    assert!((at.dot(b) - CLOTH_THICKNESS_MM).abs() < 1e-3, "{at}");
}

/// The measure behind what `cpu::collide` says it mends and what it does not: the speed
/// after two seconds with one, two and three passes of the skin, by the lean of the walls
/// (45° is a right angle between them, more is narrower), the tilt of the pull and how
/// hard it pulls.
///
/// ```text
/// cargo test -p mou-sim --release --test cpu_crease -- --ignored --nocapture
/// ```
#[test]
#[ignore = "a measure that prints: creases and pulls"]
fn creases_and_pulls() {
    for degrees in [10.0_f32, 25.0, 45.0, 60.0, 75.0, 85.0] {
        for tilt in [0.0_f32, 10.0, 30.0, 60.0] {
            for give in [0.02_f32, 0.1, 0.5, 1.0] {
                let crease = Crease {
                    steep: [1.0; 2],
                    lean: degrees.to_radians(),
                };
                let pull = Pull {
                    tilt: tilt.to_radians(),
                    give,
                    ..ARMHOLE
                };
                let said: Vec<String> = [1, 2, 3]
                    .iter()
                    .map(|&passes| {
                        let (speed, at) = pulled(&crease, &pull, passes, 120);
                        format!("{speed:9.3} mm/s (field {:.3})", crease.sample(at).0)
                    })
                    .collect();
                eprintln!(
                    "lean {degrees:4.0}°, tilt {tilt:4.0}°, give {give:4.2}: {}",
                    said.join(" | ")
                );
            }
        }
    }
}

/// The worst speed after two seconds over the pulls of the proptest (tilt, strength, where
/// the vertex starts), on a grid, for a crease leaning by `lean` degrees; with `fine` the
/// tilt by one degree and the pull by 0.05 mm.
fn worst_over_the_pulls(lean: f32, fine: bool) -> (f32, String) {
    let crease = Crease {
        lean: lean.to_radians(),
        steep: [1.0; 2],
    };
    let tilts: Vec<f32> = if fine {
        (-60..=60).map(|k| k as f32).collect()
    } else {
        (-12..=12).map(|k| k as f32 * 5.0).collect()
    };
    let pulls: Vec<f32> = if fine {
        (1..=20).map(|k| k as f32 * 0.05).collect()
    } else {
        vec![0.05, 0.1, 0.2, 0.3, 0.5, 0.7, 1.0]
    };
    let mut worst = (0.0_f32, String::new());
    for &tilt in &tilts {
        for &pull_mm in &pulls {
            for (x, y) in [(0.0_f32, -1.0_f32), (0.3, -1.0), (-0.9, -0.2), (0.9, -2.8)] {
                let pull = Pull {
                    tilt: tilt.to_radians(),
                    give: pull_mm / (0.5 * ARMHOLE.reach),
                    from: Vec3::new(x, y, 0.0),
                    ..ARMHOLE
                };
                let (speed, _) = pulled(&crease, &pull, SKIN_PASSES, 120);
                if speed > worst.0 {
                    worst = (
                        speed,
                        format!("tilt {tilt}°, pull {pull_mm} mm, from ({x}, {y})"),
                    );
                }
            }
        }
    }
    worst
}

/// By the angle of the crease, the worst speed after two seconds over the pulls of the
/// proptest, with the passes of the solver (M4-T19b, step 0 of D96; `docs/plans/M4-note.md`,
/// "Da T19b"). Over the speed of D81 from 112° to 134.5° (`n₁·n₂` from 0.37 to 0.70), the
/// pull straight up the middle; `CREASE_FINE=1` scans 134° to 146° by a quarter of a degree,
/// the tilt by one degree and the pull by 0.05 mm.
///
/// ```text
/// cargo test -p mou-sim --release --test cpu_crease -- --ignored --nocapture the_most_open
/// ```
#[test]
#[ignore = "a measure that prints: the most open crease that does not rest"]
fn the_most_open_crease_that_does_not_rest() {
    let fine = std::env::var("CREASE_FINE").is_ok();
    let leans: Vec<f32> = if fine {
        (0..=48).map(|k| 17.0 + k as f32 * 0.125).collect()
    } else {
        (1..=80).map(|k| k as f32).collect()
    };
    for lean in leans {
        let (speed, how) = worst_over_the_pulls(lean, fine);
        eprintln!(
            "crease {:5.1}° (n1.n2 {:+.4}): worst {speed:9.3} mm/s, {how}",
            180.0 - 2.0 * lean,
            (2.0 * lean).to_radians().cos()
        );
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    /// Pulled into the crease, that is against both walls (the pull leans less than they do),
    /// the vertex is at rest (D81) after two seconds however short the slope of the field off
    /// each wall, with the walls 140 to 30 degrees apart. The pull is up to a millimetre a
    /// substep, twice that of the armhole of the 54. Outside, now and then it goes on: 18 of
    /// 300 000 pulls, all between walls more than 143 degrees apart, at 11 to 22 mm/s; and
    /// some along one wall, or between walls closer than 25 degrees.
    #[test]
    fn a_vertex_pulled_into_a_crease_rests(
        steep in prop::array::uniform2(0.4_f32..1.0),
        lean in 20.0_f32..75.0,
        // Of the lean.
        tilt in -0.95_f32..0.95,
        pull_mm in 0.05_f32..1.0,
        x in -1.0_f32..1.0,
        y in -3.0_f32..0.0,
    ) {
        let crease = Crease { lean: lean.to_radians(), steep };
        let pull = Pull {
            tilt: (tilt * lean).to_radians(),
            // The link starts `reach / 2` off its length.
            give: pull_mm / (0.5 * ARMHOLE.reach),
            from: Vec3::new(x, y, 0.0),
            ..ARMHOLE
        };
        let (speed, at) = pulled(&crease, &pull, SKIN_PASSES, 120);
        prop_assert!(speed < REST_MM_S, "{speed} mm/s at {at}");
    }
}
