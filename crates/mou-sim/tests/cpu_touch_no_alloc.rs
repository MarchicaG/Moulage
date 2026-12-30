//! What a step with the contact of cloth on cloth allocates at steady state (AC-T02;
//! `CONTRIBUTING.md`: no allocation in the frame loop): nothing, the refresh of the list
//! included, once the list has seen the garment.
//!
//! The blocks are counted for the thread that allocates them: the harness has a thread of
//! its own that keeps its books while the test runs, and under load its blocks fell
//! between two readings of a counter of the whole process (seen once in the pool of
//! `scripts/check.mjs`: 3 blocks in the first case).

mod cpu_common;
mod touch_common;

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

use glam::Vec3;
use mou_sim::cpu::{CLOTH_THICKNESS_MM, Fabric, PlaneCollider, Settings, StrainScheme};
use mou_sim::touch::{TOUCH_NONE, TOUCH_REFRESH, TOUCH_THICKNESS_MM};
use touch_common::{book, stacked_of};

/// The allocator of the system, counting the blocks each thread asks for.
struct PerThread;

thread_local! {
    /// Blocks this thread has allocated, grown ones included. No destructor and a
    /// constant start: reading it allocates nothing.
    static BLOCKS: Cell<u64> = const { Cell::new(0) };
}

fn count() {
    // A thread that is being torn down has no counter left: its blocks are not ours.
    let _ = BLOCKS.try_with(|blocks| blocks.set(blocks.get() + 1));
}

/// Blocks the calling thread has allocated so far.
fn blocks() -> u64 {
    BLOCKS.with(Cell::get)
}

// SAFETY: every method hands the same arguments to `System`, whose contract is the one
// asked of this; the counter is a thread-local `Cell` that neither allocates nor unwinds.
#[allow(unsafe_code)]
unsafe impl GlobalAlloc for PerThread {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        count();
        // SAFETY: the caller's contract for `alloc` is `System`'s.
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        count();
        // SAFETY: as above.
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        count();
        // SAFETY: `ptr` came from this allocator, that is from `System`, with `layout`.
        unsafe { System.realloc(ptr, layout, new_size) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: as above.
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static ALLOC: PerThread = PerThread;

#[test]
fn a_step_with_the_contact_allocates_nothing() {
    // The counter counts.
    let before = blocks();
    drop(std::hint::black_box(Vec::<u8>::with_capacity(8)));
    assert_eq!(blocks(), before + 1);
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
