//! What a step with the contact of cloth on cloth allocates at steady state (AC-T02;
//! `CONTRIBUTING.md`: no allocation in the frame loop): nothing, the refresh of the list
//! included, once the list has seen the garment.
//!
//! A test binary of its own with a single test: dhat's global allocator counts every block
//! allocated by the process, so nothing else may run concurrently.

#[path = "../../../tests/alloc/alone.rs"]
mod alone;
mod cpu_common;
mod touch_common;

use glam::Vec3;
use mou_sim::cpu::{CLOTH_THICKNESS_MM, Fabric, PlaneCollider, Settings, StrainScheme};
use mou_sim::touch::{TOUCH_NONE, TOUCH_REFRESH, TOUCH_THICKNESS_MM};
use touch_common::{book, stacked_of};

fn blocks() -> u64 {
    dhat::HeapStats::get().total_blocks
}

fn main() {
    alone::run(a_step_with_the_contact_allocates_nothing);
}

fn a_step_with_the_contact_allocates_nothing() {
    let _profiler = dhat::Profiler::builder().testing().build();
    let fabric = Fabric::TELA;
    let floor = PlaneCollider {
        point: Vec3::ZERO,
        normal: Vec3::Y,
    };
    for scheme in [StrainScheme::Colored, StrainScheme::Jacobi] {
        // The list made again once a step, three times a step, and every substep.
        for refresh in [TOUCH_REFRESH, 10, 1] {
            let settings = Settings {
                substeps: 30,
                scheme,
                ..Settings::default()
            };
            // Two sheets in contact on the floor.
            let mut rig = stacked_of(8, 4, CLOTH_THICKNESS_MM, TOUCH_THICKNESS_MM + 1.0, &fabric);
            let mut state = rig.state();
            // The first refresh sizes the table of the broad phase.
            rig.step(&mut state, &fabric, &settings, &floor, refresh);
            let before = blocks();
            for _ in 0..6 {
                rig.step(&mut state, &fabric, &settings, &floor, refresh);
            }
            let after = blocks();
            assert!(state.is_finite());
            assert!(rig.near.rows().iter().any(|&e| e != TOUCH_NONE));
            assert!(
                after == before,
                "stacked, {scheme:?}, refresh {refresh}: {} blocks allocated in 6 steps",
                after - before
            );
        }
    }

    // The book while it grows: seams, exclusions, sides that follow. As specified; with
    // the reaction on the triangle (variant V2), which has a buffer of its own; and with
    // the edges (variant V3), the static friction and the levers of AC-T03c, which have
    // their list and theirs.
    for (refresh, reaction, edges) in [
        (TOUCH_REFRESH, false, false),
        (1, false, false),
        (TOUCH_REFRESH, true, false),
        (10, true, true),
    ] {
        let settings = Settings {
            substeps: 30,
            ..Settings::default()
        };
        let (mut rig, mut state) = book(&fabric);
        if edges {
            // With every lever of the probes on: none has a buffer that grows in a step.
            rig = rig.with_edges();
            rig.tuning.stick = 1.0;
            rig.tuning.welded = true;
            rig.tuning.graded = Some(0.5);
            rig.tuning.fade = 0.15;
            rig.tuning.trial = true;
            rig.tuning.ends = true;
            // And the sums in fixed point of the contact of the GPU (AC-T02b).
            rig.tuning.fixed = true;
        }
        rig.tuning.reaction = reaction;
        rig.step(&mut state, &fabric, &settings, &floor, refresh);
        let before = blocks();
        for n in 1..=6_u8 {
            let grown = f32::from(n) / 6.0;
            let settings = Settings {
                growth: grown,
                ramp: grown,
                ..settings
            };
            rig.step(&mut state, &fabric, &settings, &floor, refresh);
        }
        let after = blocks();
        assert!(state.is_finite());
        assert!(
            after == before,
            "book, refresh {refresh}, reaction {reaction}, edges {edges}: {} blocks allocated \
             in 6 steps",
            after - before
        );
    }
}
