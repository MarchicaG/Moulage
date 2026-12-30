//! What the synthetic probes of M4-T07 share: a step with the variations of
//! [`mou_sim::cpu::Tuning`] and the colours solved one way and the other.

#![allow(
    dead_code,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation
)]

use mou_sim::color::reverse_groups;
use mou_sim::cpu::{Cloth, Collider, Fabric, Settings, State, Tuning, Uniforms, substep_tuned};

/// The order the colours of the triangles are solved in from one substep to the next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sweep {
    /// As the cloth has them, every substep.
    Fixed,
    /// As the cloth has them, then the opposite way, in turn (`color::reverse_groups`).
    Alternate,
}

/// The colours of a cloth the opposite way.
#[derive(Clone, Debug, Default)]
pub struct Reversed {
    order: Vec<u32>,
    colors: Vec<u32>,
}

impl Reversed {
    pub fn of(cloth: &Cloth<'_>) -> Self {
        let mut out = Self::default();
        reverse_groups(
            cloth.tri_order,
            cloth.tri_colors,
            &mut out.order,
            &mut out.colors,
        );
        assert_eq!(out.order.len(), cloth.tri_order.len(), "the colours");
        out
    }

    pub fn view<'a>(&'a self, cloth: &Cloth<'a>) -> Cloth<'a> {
        Cloth {
            tri_order: &self.order,
            tri_colors: &self.colors,
            ..*cloth
        }
    }
}

/// One step of 1/60 s. `substeps_done` counts the substeps since the start, so that an
/// alternate sweep goes on alternating across the steps whatever their number.
#[allow(clippy::too_many_arguments)]
pub fn step_tuned<C: Collider + ?Sized>(
    state: &mut State,
    cloth: &Cloth<'_>,
    reversed: &Cloth<'_>,
    fabric: &Fabric,
    settings: &Settings,
    tuning: &Tuning,
    sweep: Sweep,
    substeps_done: &mut u64,
    collider: &C,
) {
    let uniforms = Uniforms::new(fabric, settings);
    for _ in 0..settings.substeps.max(1) {
        let back = sweep == Sweep::Alternate && *substeps_done % 2 == 1;
        let which = if back { reversed } else { cloth };
        substep_tuned(state, which, &uniforms, settings.scheme, tuning, collider);
        *substeps_done += 1;
    }
}
