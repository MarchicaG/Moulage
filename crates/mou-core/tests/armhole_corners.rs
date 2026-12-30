//! The armhole of the golden bodice has no corners on the printed pattern, at the nine sizes
//! (review M2-1, problem m9).
//!
//! What the review measured on the PDF: from size 48 up the back armhole turned by 46–47°
//! between segments 1 to 2.6 mm long (21° at 44, on the front too), and the cut line there was
//! 10.4–10.8 mm from the seam line instead of 10. Two pieces of work took it away before this
//! test was written: the fairing of soft lines laid flat (M3-T03, `mou-geodesic/src/fair.rs`;
//! the line itself is pinned in `mou-geodesic/tests/curve_fair.rs`) and the bending stiffness
//! of the rim in the flattening (M3-T13b, `RIM_BENDING_MM3`), which spreads the excess of the
//! saddles of the mesh at the bottom of the armpit. This test pins the result on the outline
//! as printed, where a seamstress sees it, read from the protocol like the table and the PDF.
//!
//! Three measures on the stretch of the outline along the armhole, between its two junctions:
//!
//! - **turn**: the largest turn between two consecutive segments. Measured on `b028d35`: 15.7° at
//!   most, on the front at sizes 42–46, where three points 4.4 mm apart turn by
//!   10.8°, 15.7° and 12.4°: an even arc of radius about 16 mm, the spline as its nodes draw it
//!   (the line on the body turns there by 16.6°), not a corner.
//! - **excess**: what tells a corner from a tight arc. At each point, the turn within 2.5 mm
//!   of it less a quarter of the turn within 10 mm of it, which is what an even arc puts in
//!   5 mm out of 20. A corner adds its angle; an even arc gives zero. Measured: 8.4° at most
//!   up to size 44, 14–18° on the back at 46–54, 20–45 mm from the armpit (a point that turns
//!   by 11–14° next to a stretch of 1–2 mm, about 0.5 mm off an even curve: the saddles next
//!   to the line, left by the flattening; the line laid flat turns there by at most 11.5°).
//! - **allowance**: the distance of the seam line from the cut line, at points 0.25 mm apart.
//!   Measured: 10.00–10.09 mm at every size.
//!
//! The bounds sit just over what is measured and well under the corners of the review, which
//! each of them would catch: a turn of 21° or more, an excess of 30° or more, a cut line 0.4 mm
//! or more off.
//! With the fairing of `mou-geodesic` turned off (`FAIR_SPLINES = false`) the test fails at
//! 42 to 54: turns of 19–39°, excesses up to 34°, the cut line up to 10.63 mm off.

use std::path::Path;

use glam::DVec2;
use mou_core::{Command, CurveId, Engine, GestureId, Mode, PatternView, Span, UiUpdate};

/// The nine sizes of the table.
const SIZES: [u32; 9] = [38, 40, 42, 44, 46, 48, 50, 52, 54];
/// The armhole of the golden bodice: its closed line of thirteen nodes.
const ARMHOLE: CurveId = CurveId(2);
/// Largest turn between two consecutive segments of the armhole, degrees (measured: 15.7).
const TURN_DEG: f64 = 18.0;
/// Largest excess turn (module docs), degrees (measured: 17.9).
const EXCESS_DEG: f64 = 20.0;
/// Half-widths of the two windows of the excess turn, mm.
const NEAR_MM: f64 = 2.5;
const AROUND_MM: f64 = 10.0;
/// The cut line against the allowance of the edge, mm (measured: 0.09).
const ALLOWANCE_TOL_MM: f64 = 0.15;
/// Step of the points at which the allowance is read, mm.
const STEP_MM: f64 = 0.25;

fn bodice_at(size: u32) -> Engine {
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/golden/corpetto/project.json");
    let json = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let mut engine = Engine::new();
    engine.submit(Command::LoadDocument { json });
    engine.process();
    engine.submit(Command::ApplySize {
        size,
        gesture: GestureId(50),
    });
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    assert!(
        engine.settle() < mou_core::SETTLE_MAX_UPDATES,
        "the pattern never settles"
    );
    engine
}

fn full(engine: &mut Engine) -> UiUpdate {
    engine.mark_all_dirty();
    engine.process();
    let json = engine
        .write_update_json()
        .expect("a full update")
        .to_owned();
    serde_json::from_str(&json).expect("an update")
}

fn points(geometry: &[f32], span: Span) -> Vec<DVec2> {
    (span.offset..span.offset + span.count)
        .map(|i| {
            let i = 2 * i as usize;
            DVec2::new(f64::from(geometry[i]), f64::from(geometry[i + 1]))
        })
        .collect()
}

/// Signed turn at every inner point of an open polyline, degrees, and the arc length there.
fn turns(p: &[DVec2]) -> Vec<(f64, f64)> {
    let mut s = 0.0;
    (1..p.len() - 1)
        .map(|i| {
            s += p[i].distance(p[i - 1]);
            let (a, b) = (p[i] - p[i - 1], p[i + 1] - p[i]);
            (s, a.perp_dot(b).atan2(a.dot(b)).to_degrees())
        })
        .collect()
}

/// The largest excess turn (module docs), degrees.
fn excess(turns: &[(f64, f64)]) -> f64 {
    let within = |at: f64, r: f64| -> f64 {
        turns
            .iter()
            .filter(|(s, _)| (s - at).abs() <= r)
            .map(|(_, t)| t)
            .sum()
    };
    turns
        .iter()
        .map(|&(at, _)| (within(at, NEAR_MM) - 0.25 * within(at, AROUND_MM)).abs())
        .fold(0.0, f64::max)
}

/// Distance from `q` to a closed polyline.
fn distance(q: DVec2, ring: &[DVec2]) -> f64 {
    ring.windows(2)
        .map(|w| {
            let ab = w[1] - w[0];
            let t = ((q - w[0]).dot(ab) / ab.length_squared()).clamp(0.0, 1.0);
            (w[0] + ab * t).distance(q)
        })
        .fold(f64::MAX, f64::min)
}

#[test]
fn the_armhole_of_the_golden_bodice_is_printed_without_corners() {
    let mut bad = Vec::new();
    for size in SIZES {
        let mut engine = bodice_at(size);
        let update = full(&mut engine);
        let view: PatternView = update.pattern.expect("the table");
        let geometry = engine.pattern_geometry().to_vec();
        let mut stretches = 0;
        for piece in &view.pieces {
            let cut = points(&geometry, piece.cut_line);
            assert!(
                cut.len() > 3,
                "{size}: piece {} has no cut line",
                piece.id.0
            );
            for edge in piece.edges.iter().filter(|e| e.curve == ARMHOLE) {
                stretches += 1;
                let p = points(&geometry, edge.span);
                let what = format!("{size}, piece {}", piece.id.0);
                let t = turns(&p);
                let turn = t.iter().fold(0.0, |m: f64, (_, t)| m.max(t.abs()));
                let excess = excess(&t);
                let (mut lo, mut hi) = (f64::MAX, 0.0_f64);
                for w in p.windows(2) {
                    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                    let steps = (w[0].distance(w[1]) / STEP_MM).ceil().max(1.0) as u32;
                    for j in 0..steps {
                        let d = distance(w[0].lerp(w[1], f64::from(j) / f64::from(steps)), &cut);
                        lo = lo.min(d);
                        hi = hi.max(d);
                    }
                }
                eprintln!(
                    "{what}: armhole {:.1} mm, turn {turn:.1}°, excess {excess:.1}°, cut line {lo:.2}..{hi:.2} mm",
                    edge.len_mm
                );
                if turn > TURN_DEG {
                    bad.push(format!("{what}: a turn of {turn:.1}°"));
                }
                if excess > EXCESS_DEG {
                    bad.push(format!("{what}: a corner, excess {excess:.1}°"));
                }
                let set = edge.allowance_mm;
                if (lo - set).abs() > ALLOWANCE_TOL_MM || (hi - set).abs() > ALLOWANCE_TOL_MM {
                    bad.push(format!(
                        "{what}: cut line {lo:.2}..{hi:.2} mm from the armhole, set {set}"
                    ));
                }
            }
        }
        assert_eq!(
            stretches, 2,
            "{size}: the armhole on the front and the back"
        );
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}
