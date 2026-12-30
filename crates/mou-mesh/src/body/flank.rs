//! The side of the body above and below a hip that the local target widens.
//!
//! **Why.** A size grows by [`TargetAxis::Weight`], the whole body at once, until that weight
//! is at its limit (from the size 50 of the table on). Past it the hips grow by the target
//! [`TargetAxis::HipsCirc`] alone, which pushes out a band about 300 mm tall centred on the
//! line of the hips: at the size 54 a bump on each side, with a hollow flank above and a thigh
//! that goes back in below. Every garment that rests on the hips showed it.
//!
//! **What.** Where the weight of `HipsCirc` is beyond [`FLANK_START`], the side is filled above
//! and below the hips in proportion to the excess. Each fill is a bump of height `y` on the
//! *neutral* body (so it belongs to the vertex, whatever the size), made of two smoothsteps
//! `t²(3 − 2t)`: zero with zero slope at both ends. Across, the move is along X only, by the
//! square of how far the vertex is in the outer half of its side: full on the outline, zero
//! with zero slope at the middle of the leg, so the inside of the thigh, the crotch, the belly
//! and the seat stay, and `x` keeps its order (no fold).
//!
//! **What it does not touch.** The levels of the waist and of the hips, and the faces that
//! cross them, are outside the fills: the eight measurements are the same to the bit, and the
//! fitting does not need to know about this step. The arms are left out by their distance.
//! At or below [`FLANK_START`] nothing moves: the sizes 38 to 48 are unchanged to the bit.
//!
//! Only `+ − × ÷`, like the rest of the morph: the same bits on every platform.

use glam::Vec3A;

use super::asset::{BodyAsset, TargetAxis};
use super::morph::MorphWeights;
use super::refs::RefLineKey;

/// The weight of `HipsCirc` beyond which the side is filled. The size 48 has 0.11 and its
/// outline is even; the size 50 has 0.24, the 54 0.68.
pub const FLANK_START: f32 = 0.125;

/// The most the outline moves out above the hips and below them, mm per unit of weight beyond
/// [`FLANK_START`]: 10 and 11 mm at the size 54, the depth of the hollows on each side of the
/// bump, measured against a straight line from the waist to the hips and an even thigh.
const ABOVE_MM: f32 = 18.0;
const BELOW_MM: f32 = 20.0;

/// The fill above the hips: where it starts, is full, starts to fade and ends, as shares of
/// the way from the line of the hips to the line of the waist (212 mm on the neutral body).
const ABOVE: [f32; 4] = [0.1, 0.3, 0.4, 0.86];
/// The fill below the hips, mm under their line: it ends above the knee.
const BELOW: [f32; 4] = [30.0, 130.0, 140.0, 400.0];

/// What is farther out than this many times the half width of the body is an arm.
const ARMS_SHARE: f32 = 1.4;
/// The thigh is this much wider than the line of the hips on the neutral body.
const THIGH_SHARE: f32 = 1.05;

/// Zero up to `from`, one from `to` on, smooth between them (`from < to`).
fn smoothstep(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Zero outside the first and the last knot, one between the second and the third.
fn bump(knots: [f32; 4], x: f32) -> f32 {
    smoothstep(knots[0], knots[1], x) * (1.0 - smoothstep(knots[2], knots[3], x))
}

/// The height of a reference line of the neutral body and its half width.
fn level(asset: &BodyAsset, key: RefLineKey) -> Option<(f32, f32)> {
    let line = asset.refs.line(key)?;
    let at = |i: usize| line.points[i].position(&asset.topology, &asset.neutral);
    let wide = (0..line.points.len()).fold(0.0_f32, |most, i| most.max(at(i).x.abs()));
    (!line.points.is_empty()).then(|| (at(0).y, wide))
}

/// Fills the side of the morphed body `out`, see the [module docs](self). Does nothing on an
/// asset without the lines of the waist and of the hips. Allocates nothing.
pub(super) fn fill_flanks(asset: &BodyAsset, w: &MorphWeights, out: &mut [Vec3A]) {
    let excess = w.get(TargetAxis::HipsCirc) - FLANK_START;
    // Also false for a NaN.
    if !(excess > 0.0 && excess.is_finite()) {
        return;
    }
    let (Some((waist, waist_x)), Some((hips, hips_x))) = (
        level(asset, RefLineKey::Waist),
        level(asset, RefLineKey::Hips),
    ) else {
        return;
    };
    let rise = waist - hips;
    if rise <= 0.0 || hips_x <= 0.0 {
        return;
    }
    for (p, neutral) in out.iter_mut().zip(&asset.neutral) {
        let up = neutral.y - hips;
        if up >= rise || up <= -BELOW[3] {
            continue;
        }
        let (fill, half_width) = if up > 0.0 {
            let share = up / rise;
            (
                ABOVE_MM * bump(ABOVE, share),
                hips_x + (waist_x - hips_x) * share,
            )
        } else {
            (BELOW_MM * bump(BELOW, -up), hips_x * THIGH_SHARE)
        };
        let out_share = neutral.x.abs() / half_width;
        if fill == 0.0 || out_share > ARMS_SHARE {
            continue;
        }
        let side = (2.0 * out_share - 1.0).max(0.0);
        p.x += (excess * fill * side * side).copysign(neutral.x);
    }
}
