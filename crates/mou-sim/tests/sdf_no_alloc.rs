//! What the distance field allocates when it is built again (M4-T14; CONTRIBUTING.md: reused
//! buffers): with buffers that have already held a grid of the size, nothing, whether the
//! work is done in one go, in units, or by the clock; also when two surfaces alternate in
//! the same builder, and when the grid is taken and given back. Sampling allocates nothing.
//!
//! A test binary of its own with a single test: dhat's global allocator counts every block
//! allocated by the process, so nothing else may run concurrently.

#[path = "../../../tests/alloc/alone.rs"]
mod alone;
#[allow(dead_code)]
mod sdf_common;

use glam::{Vec3, Vec3A};
use mou_sim::cpu::Collider;
use mou_sim::sdf::{SdfBuilder, SdfGrid};
use sdf_common::{Shape, cuboid, sphere};

fn blocks() -> u64 {
    dhat::HeapStats::get().total_blocks
}

fn build(builder: &mut SdfBuilder, shape: &Shape, units: u32) {
    builder.start(&shape.pos, &shape.tris);
    while !builder.advance(&shape.pos, &shape.tris, units) {}
}

fn main() {
    alone::run(a_field_built_again_allocates_nothing);
}

fn a_field_built_again_allocates_nothing() {
    let _profiler = dhat::Profiler::builder().testing().build();

    // The larger surface first: the buffers grow to it.
    let mut large = sphere(Vec3A::new(4.0, -7.0, 11.0), 120.0, 4);
    large.push(&sphere(Vec3A::new(90.0, 20.0, 0.0), 70.0, 3));
    let small = cuboid(Vec3A::splat(-50.0), Vec3A::new(70.0, 20.0, 31.0));

    let mut builder = SdfBuilder::new();
    let mut front = SdfGrid::new();
    build(&mut builder, &large, u32::MAX);
    assert!(builder.take(&mut front));
    // The second buffer, the one the builder got back empty.
    build(&mut builder, &large, u32::MAX);
    let bytes = front.bytes().to_vec();
    assert!(
        builder.grid().expect("ready").bytes() == bytes.as_slice(),
        "the same bytes in the second buffer"
    );

    let before = blocks();
    for round in 0_u8..3 {
        build(&mut builder, &small, 1);
        build(&mut builder, &large, 7);
        assert!(builder.take(&mut front), "round {round}");
        // By the clock.
        let ticks = std::cell::Cell::new(0.0_f64);
        builder.start(&large.pos, &large.tris);
        while !builder.advance_within(&large.pos, &large.tris, 6.0, || {
            ticks.set(ticks.get() + 0.5);
            ticks.get()
        }) {}
        // A build dropped half way.
        builder.start(&small.pos, &small.tris);
        builder.advance(&small.pos, &small.tris, 3);
        let (value, slope) =
            Collider::sample(&front, Vec3::new(10.0 + f32::from(round), 100.0, 60.0));
        assert!(value.is_finite() && slope.is_finite());
    }
    let allocated = blocks() - before;
    assert!(front.bytes() == bytes.as_slice(), "the same bytes");
    assert_eq!(allocated, 0, "blocks allocated by fields built again");
}
