//! The morph: every size of the body is `neutral + Σ weight · target`
//! (decision D18), then put back on the ground.
//!
//! One weight per [`TargetAxis`]. An axis has two targets: a positive weight
//! `w` adds the `Incr` target `w` times, a negative one adds the `Decr` target
//! `−w` times. The position of a vertex is therefore *piecewise linear* in the
//! weights, with a kink at zero on every axis: the two targets of an axis are
//! two different shapes, not one shape and its opposite.
//!
//! **The flanks.** Beyond a certain weight of `HipsCirc` the side of the body is filled above
//! and below the hips (see the module `flank`), away from every measurement.
//!
//! **The ground.** The leg targets move the soles instead of lifting the body
//! (from +75 to −104 mm at full weight), so the sum alone would leave the
//! body floating or sunk. [`apply_morph`] translates the result along Y so
//! that its lowest vertex is at the height of the lowest vertex of the neutral
//! shape (the ground, `y = 0`, in an asset built by `build_body`). Every
//! measurement is a difference of positions, so the translation changes none.

use glam::Vec3A;

use super::asset::{BodyAsset, TargetAxis, TargetKey, TargetSide};
use super::flank::fill_flanks;

/// The weights of the morph, one per [`TargetAxis`], indexed by
/// [`TargetAxis::index`]. Derived data: computed by the fitting from the
/// measurements, never saved (decision D18).
///
/// An entry that is missing counts as zero, entries beyond
/// [`TargetAxis::COUNT`] are ignored, and so is a NaN.
#[derive(Debug, Clone, PartialEq)]
pub struct MorphWeights(pub Vec<f32>);

impl Default for MorphWeights {
    fn default() -> Self {
        Self::zero()
    }
}

impl MorphWeights {
    /// The neutral body: [`TargetAxis::COUNT`] zeros.
    pub fn zero() -> Self {
        Self(vec![0.0; TargetAxis::COUNT])
    }

    /// The weight of `axis`; zero if the entry is missing.
    #[inline]
    pub fn get(&self, axis: TargetAxis) -> f32 {
        self.0.get(axis.index()).copied().unwrap_or(0.0)
    }

    /// Sets the weight of `axis`, growing the list with zeros if it is short.
    pub fn set(&mut self, axis: TargetAxis, weight: f32) {
        if self.0.len() < TargetAxis::COUNT {
            self.0.resize(TargetAxis::COUNT, 0.0);
        }
        self.0[axis.index()] = weight;
    }

    /// How many times the target `key` is added: the weight of its axis if it
    /// is on the side of the target, zero otherwise. Never negative, never NaN.
    #[inline]
    pub fn of_target(&self, key: TargetKey) -> f32 {
        let weight = self.get(key.axis);
        // `max` returns the other operand when one is NaN: a NaN weight is zero.
        match key.side {
            TargetSide::Incr => weight.max(0.0),
            TargetSide::Decr => (-weight).max(0.0),
        }
    }
}

/// Writes into `out` the positions of the body with weights `w`:
/// `neutral + Σ weight · target`, summed in `f32` in the order of
/// [`BodyAsset::targets`], the flanks filled, then translated along Y onto the ground (see the
/// [module docs](self)).
///
/// - With all weights zero the result is the neutral shape, bit for bit.
/// - The weights are not limited here: beyond ±1 the targets extrapolate.
/// - The result depends only on `asset` and `w`: no fused multiply-add and no
///   reordering, so it is the same on every platform.
/// - Allocates nothing. Cost: one pass over the neutral shape, one over each
///   target with a non-zero weight (at most one per axis), one for the ground.
///
/// # Panics
/// If `out` does not have one entry per vertex of the body.
pub fn apply_morph(asset: &BodyAsset, w: &MorphWeights, out: &mut [Vec3A]) {
    assert_eq!(out.len(), asset.neutral.len(), "one position per vertex");
    out.copy_from_slice(&asset.neutral);
    let mut morphed = false;
    for target in &asset.targets {
        let weight = w.of_target(target.key);
        if weight == 0.0 {
            continue;
        }
        morphed = true;
        for (&vertex, delta) in target.indices.iter().zip(&target.deltas) {
            // An asset that passed `validate` has every index in range; one
            // put together by hand must not make this panic.
            if let Some(p) = out.get_mut(vertex as usize) {
                *p += Vec3A::from_array(*delta) * weight;
            }
        }
    }
    if morphed {
        fill_flanks(asset, w, out);
        let shift = lowest(&asset.neutral) - lowest(out);
        // Not finite only if a weight is infinite: the positions already say so.
        if shift != 0.0 && shift.is_finite() {
            for p in out.iter_mut() {
                p.y += shift;
            }
        }
    }
}

/// The smallest `y` of the positions; infinity if there are none.
fn lowest(positions: &[Vec3A]) -> f32 {
    positions.iter().fold(f32::INFINITY, |low, p| low.min(p.y))
}
