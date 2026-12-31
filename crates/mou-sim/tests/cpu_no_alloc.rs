//! What a step of the reference solver allocates (M4-T05; `CONTRIBUTING.md`: no allocation in the
//! frame loop): nothing, with both schemes, with links, a tape that pulls (D76) and a skin.
//!
//! A test binary of its own with a single test: dhat's global allocator counts every block
//! allocated by the process, so nothing else may run concurrently.

#[path = "../../../tests/alloc/alone.rs"]
mod alone;
mod cpu_common;

use cpu_common::{Diagonals, Sheet, buffers};
use mou_sim::cpu::{
    Band, Cloth, Fabric, Link, Settings, SphereCollider, State, StrainScheme, step,
};

fn main() {
    alone::run(a_step_allocates_nothing);
}

fn a_step_allocates_nothing() {
    let _profiler = dhat::Profiler::builder().testing().build();
    let sheet = Sheet::new(8, 8, 10.0, Diagonals::Alternate);
    let links = [Link {
        a: 0,
        b: 80,
        rest0: 100.0,
        rest1: 20.0,
    }];
    let buffers = buffers(&sheet, &links);
    // A tape round three sides of a corner square, shorter than they are.
    let ring = [0_u32, 1, 10, 9];
    let band = [Band {
        first: 0,
        count: 4,
        rest0: 40.0,
        rest1: 30.0,
    }];
    let cloth = Cloth {
        bands: &band,
        band_vertices: &ring,
        ..buffers.view()
    };
    cloth
        .check(sheet.vertex_count(), &mut Vec::new())
        .expect("a cloth");
    let ball = SphereCollider {
        centre: glam::Vec3::new(40.0, -40.0, -40.0),
        radius: 30.0,
    };
    for scheme in [StrainScheme::Colored, StrainScheme::Jacobi] {
        let mut state = State::new(&sheet.lying(0.0), &buffers.inv_area);
        let settings = Settings {
            scheme,
            ..Settings::default()
        };
        let before = dhat::HeapStats::get().total_blocks;
        for _ in 0..30 {
            step(&mut state, &cloth, &Fabric::TELA, &settings, &ball);
        }
        let after = dhat::HeapStats::get().total_blocks;
        assert!(state.is_finite());
        assert!(
            after == before,
            "{scheme:?}: {} blocks allocated in 30 steps",
            after - before
        );
    }
}
