//! The settling of a flattening (M3-T13b): from the preview, which is where
//! the rigid steps stop, to the minimum of the energy.
//!
//! - Wherever the rigid steps stop, after three of them or after two
//!   thousand, from the conformal map or from a pattern the piece already
//!   had, the settled rim is the same to a hundredth of a millimetre; and
//!   it does not move when the positions change by one unit in the last
//!   place.
//! - The preview comes first: a checked pattern that stays as it is while
//!   the piece settles, a unit of work per call; `preview` stops there.
//! - The settled piece costs no more energy than the preview, its rim is
//!   as true, and nothing in it is turned over: not even the smallest
//!   triangle next to the rim, which the bare energy would fold.
//! - A piece that can be flattened is where it settles from the start.
//! - A settling that is cut short says so.

// Exact comparisons are the point of the determinism tests.
#![allow(clippy::float_cmp, clippy::cast_precision_loss)]

mod flatten_common;

use flatten_common::{Recipe, Sample, bumpy, developable, dome, with_arcs, with_slivers};
use glam::{DVec2, DVec3};
use mou_pattern::flatten::{
    FlatPiece, FlattenJob, FlattenStage, FlattenStats, SETTLE_TOL_MM, SETTLE_UNIT_STEPS,
};
use mou_pattern::piece::PieceMesh;
use proptest::prelude::*;

/// Two settled patterns of one piece are the same to this, mm: half the
/// tenth of a millimetre a pair of scissors can tell.
const SAME_MM: f64 = 0.05;

/// The farthest a vertex is in `a` from where it is in `b`, mm. Both are in
/// the frame of the result (centre of area at the origin, grain upright),
/// which is a function of the pattern: no fitting.
fn apart(a: &FlatPiece, b: &FlatPiece) -> f64 {
    a.uv.iter()
        .zip(&b.uv)
        .map(|(p, q)| p.distance(*q))
        .fold(0.0, f64::max)
}

/// The positions with every coordinate one unit in the last place up or
/// down.
fn nudged(pos: &[DVec3], seed: u64) -> Vec<DVec3> {
    let mut state = seed | 1;
    let mut next = move |x: f64| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        if state & 1 == 0 {
            x.next_up()
        } else {
            x.next_down()
        }
    };
    pos.iter()
        .map(|p| DVec3::new(next(p.x), next(p.y), next(p.z)))
        .collect()
}

/// A piece with its rim in four arcs.
fn quartered(sample: &Sample) -> PieceMesh {
    let rim = sample.mesh().rim;
    let corners = [0, 1, 2, 3].map(|k| sample.pos[rim[k * rim.len() / 4] as usize]);
    with_arcs(sample.mesh(), &sample.pos, &corners)
}

/// The whole flattening of `mesh` at `pos`, the rigid steps stopping as
/// `steps` says.
fn settled(
    job: &mut FlattenJob,
    mesh: &PieceMesh,
    pos: &[DVec3],
    steps: Option<(u32, f64)>,
    warm: Option<&[DVec2]>,
) -> (FlatPiece, FlattenStats) {
    job.set_step_limits(steps);
    assert_eq!(job.start(mesh, pos, warm), Ok(()));
    assert!(job.advance(u32::MAX));
    job.set_step_limits(None);
    (job.flat().clone(), *job.stats())
}

/// What holds for every settled piece: where the steps stopped does not
/// show. Returns the pattern, and how far the preview was from it.
fn the_same_from_anywhere(mesh: &PieceMesh, pos: &[DVec3]) -> (FlatPiece, f64) {
    let mut job = FlattenJob::new();
    assert_eq!(job.start(mesh, pos, None), Ok(()));
    assert!(job.preview(u32::MAX));
    let preview = job.flat().clone();
    assert!(job.advance(u32::MAX));
    let (flat, stats) = (job.flat().clone(), *job.stats());
    assert!(stats.settled, "{stats:?}");
    assert!(stats.residual_mm <= SETTLE_TOL_MM);
    // Steps cut short, steps that go on, a warm start from the pattern
    // itself and from the preview, positions nudged.
    let others = [
        settled(&mut job, mesh, pos, Some((3, 0.0)), None),
        settled(&mut job, mesh, pos, Some((2_000, 0.0)), None),
        settled(&mut job, mesh, pos, None, Some(&flat.uv)),
        settled(&mut job, mesh, pos, None, Some(&preview.uv)),
        settled(&mut job, mesh, &nudged(pos, 1), None, None),
        settled(&mut job, mesh, &nudged(pos, 2), None, None),
    ];
    for (k, (other, other_stats)) in others.iter().enumerate() {
        assert!(other_stats.settled, "{k}: {other_stats:?}");
        let off = apart(&flat, other);
        assert!(off < SAME_MM, "{k}: {off} mm apart");
        assert!((other.tight - flat.tight).abs() < 1e-4, "{k}");
        // The energy is that of the one minimum.
        assert!(
            (other_stats.energy - stats.energy).abs() < 1e-6 * stats.energy.max(1.0),
            "{k}: {} {}",
            other_stats.energy,
            stats.energy
        );
    }
    // Started from where it settled, it is there at once: the rim was closed
    // on its lengths, a step puts it back, two more say that it is there.
    assert!(others[2].1.settle_units <= 5, "{:?}", others[2].1);
    (flat.clone(), apart(&flat, &preview))
}

#[test]
fn a_dome_with_a_dart_settles_where_any_start_takes_it() {
    let (rings, sectors, open, radius) = (10, 24, 6, 150.0);
    let sample = with_slivers(dome(rings, sectors, open, radius), 5, 30, 1e-3, 0.3);
    let at = |r: u32, s: u32| {
        let from_pole = std::f64::consts::FRAC_PI_2 * f64::from(r) / f64::from(rings);
        let around = std::f64::consts::TAU * f64::from(s % sectors) / f64::from(sectors);
        radius
            * DVec3::new(
                from_pole.sin() * around.cos(),
                from_pole.sin() * around.sin(),
                from_pole.cos(),
            )
    };
    let corners = [
        at(rings, 0),
        at(rings - open, 0),
        at(rings, 8),
        at(rings, 16),
    ];
    let mesh = with_arcs(sample.mesh(), &sample.pos, &corners);
    let (flat, moved) = the_same_from_anywhere(&mesh, &sample.pos);
    println!("the preview of the dome was {moved:.3} mm from where it settles");
    // The rim is true, and nothing is turned over.
    for lengths in &flat.arc_len {
        assert!((lengths[1] - lengths[0]).abs() < 1e-5, "{lengths:?}");
    }
    assert!(!flat.issue.is_some_and(|issue| issue.blocks_print()));
}

#[test]
fn bumpy_sheets_settle_where_any_start_takes_them() {
    let mut farthest: f64 = 0.0;
    for (seed, nx, ny, height) in [(1, 9, 12, 30.0), (2, 14, 6, 18.0), (3, 7, 7, 40.0)] {
        let sample = Recipe::Bumpy {
            seed,
            nx,
            ny,
            height,
        }
        .build();
        let (_, moved) = the_same_from_anywhere(&quartered(&sample), &sample.pos);
        farthest = farthest.max(moved);
    }
    println!("the previews were up to {farthest:.3} mm from where the sheets settle");
}

#[test]
fn the_preview_comes_first_and_stays_until_the_piece_has_settled() {
    let sample = with_slivers(dome(9, 20, 5, 120.0), 2, 12, 1e-3, 0.3);
    let mesh = quartered(&sample);
    // What a job that never settles ends on.
    let mut rough = FlattenJob::new();
    rough.set_settle_limits(Some((0, 0.0)));
    assert_eq!(rough.start(&mesh, &sample.pos, None), Ok(()));
    assert!(rough.advance(u32::MAX));
    assert!(!rough.stats().settled && rough.stats().settle_units == 0);

    let mut job = FlattenJob::new();
    assert_eq!(job.stage(), FlattenStage::Idle);
    assert_eq!(job.start(&mesh, &sample.pos, None), Ok(()));
    assert_eq!(job.stage(), FlattenStage::Stepping);
    // `preview` takes the rigid steps, a few at a time, and stops when the
    // preview is there, however many more it is given.
    let mut calls = 0;
    while !job.preview(3) {
        assert_eq!(job.stage(), FlattenStage::Stepping);
        assert_eq!(job.flat().sigma.len(), 0);
        calls += 1;
    }
    assert!(calls > 2);
    assert_eq!(job.stage(), FlattenStage::Settling);
    assert!(job.preview(u32::MAX) && !job.is_done());
    assert_eq!(job.stats().settle_units, 0);
    // The preview is a whole pattern: checked, its rim true; the same
    // bytes as the job that stops there.
    let preview = job.flat().clone();
    assert_eq!(preview, *rough.flat());
    assert_eq!(preview.sigma.len(), sample.tris.len());
    for lengths in &preview.arc_len {
        assert!((lengths[1] - lengths[0]).abs() < 1e-5, "{lengths:?}");
    }
    // Then the settling, one unit a call whatever the size of the call up
    // to the weight of a unit, the preview on show all the while.
    let mut units = 0;
    while !job.advance(if units % 2 == 0 { 1 } else { SETTLE_UNIT_STEPS }) {
        units += 1;
        assert_eq!(job.stage(), FlattenStage::Settling);
        assert_eq!(job.stats().settle_units, units);
        assert_eq!(*job.flat(), preview);
        let left = job.stats().residual_mm;
        assert!(left.is_finite() && left > 0.0);
    }
    assert_eq!(job.stage(), FlattenStage::Done);
    assert!(job.stats().settled && job.stats().settle_units == units + 1);
    assert!(units > 2 && job.stats().residual_mm <= SETTLE_TOL_MM);
    // It went somewhere, for less energy, with a rim as true.
    let flat = job.flat();
    assert!(apart(flat, &preview) > 1e-3);
    assert!(job.stats().energy < rough.stats().energy);
    for lengths in &flat.arc_len {
        assert!((lengths[1] - lengths[0]).abs() < 1e-5, "{lengths:?}");
    }
    // All at once: the same bytes.
    let mut whole = FlattenJob::new();
    assert_eq!(whole.start(&mesh, &sample.pos, None), Ok(()));
    assert!(whole.advance(u32::MAX));
    assert_eq!(whole.flat(), flat);
    assert_eq!(whole.stats(), job.stats());
}

#[test]
fn a_settling_that_is_cut_short_says_so() {
    let sample = with_slivers(dome(9, 20, 5, 120.0), 2, 12, 1e-3, 0.3);
    let mesh = quartered(&sample);
    let mut job = FlattenJob::new();
    job.set_settle_limits(Some((2, SETTLE_TOL_MM)));
    assert_eq!(job.start(&mesh, &sample.pos, None), Ok(()));
    assert!(job.advance(u32::MAX));
    let stats = *job.stats();
    assert!(!stats.settled && stats.settle_units == 2, "{stats:?}");
    assert!(stats.residual_mm > SETTLE_TOL_MM);
    // What there is is a pattern all the same.
    let flat = job.flat();
    assert_eq!(flat.sigma.len(), sample.tris.len());
    for lengths in &flat.arc_len {
        assert!((lengths[1] - lengths[0]).abs() < 1e-5, "{lengths:?}");
    }
}

proptest! {
    /// A sheet that cannot be flattened settles to one pattern, wherever
    /// its rigid steps are stopped, for no more energy than the preview.
    #[test]
    fn bumpy_sheets_settle_to_one_pattern(recipe in bumpy(), stop in 1..40u32, chunk in 1..200u32) {
        let sample = recipe.build();
        let mesh = quartered(&sample);
        let mut job = FlattenJob::new();
        prop_assert_eq!(job.start(&mesh, &sample.pos, None), Ok(()));
        prop_assert!(job.preview(u32::MAX));
        let (preview, rough) = (job.flat().clone(), *job.stats());
        while !job.advance(chunk) {}
        let (flat, stats) = (job.flat().clone(), *job.stats());
        prop_assert!(stats.settled, "{:?}", stats);
        prop_assert!(stats.energy <= rough.energy * (1.0 + 1e-12));
        // A sheet that is fine in the preview is not folded by the
        // settling. (One that pulls beyond the limit can be: where the
        // rigid steps stop hides how badly it wants a dart.)
        if !preview.issue.is_some_and(|issue| issue.is_warning()) {
            prop_assert!(
                !flat.issue.is_some_and(|issue| issue.blocks_print()),
                "{:?} from {:?}", flat.issue, preview.issue
            );
        }
        let (other, other_stats) = settled(&mut job, &mesh, &sample.pos, Some((stop, 0.0)), None);
        prop_assert!(other_stats.settled);
        let off = apart(&flat, &other);
        prop_assert!(off < SAME_MM, "{} mm apart", off);
    }

    /// A piece that can be flattened is where it settles when the rigid
    /// steps stop: the settling finds nothing to do.
    #[test]
    fn developable_pieces_are_settled_from_the_start(recipe in developable()) {
        let sample = recipe.build();
        let rim = sample.mesh().rim;
        let corners = [0, 1, 2].map(|k| sample.pos[rim[k * rim.len() / 3] as usize]);
        let mesh = with_arcs(sample.mesh(), &sample.pos, &corners);
        let mut job = FlattenJob::new();
        prop_assert_eq!(job.start(&mesh, &sample.pos, None), Ok(()));
        prop_assert!(job.preview(u32::MAX));
        let preview = job.flat().clone();
        prop_assert!(job.advance(u32::MAX));
        prop_assert!(job.stats().settled && job.stats().settle_units <= 4, "{:?}", job.stats());
        let off = apart(job.flat(), &preview);
        prop_assert!(off < 1e-6, "{} mm", off);
    }
}
