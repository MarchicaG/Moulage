//! A stretch of the rim kept straight (M3-T13, D50): the centre of a half
//! piece that is cut on the fold of the fabric.
//!
//! - The vertices of the line are on one vertical line, the end that is
//!   higher on the body up, and every stretch of the rim, the line with
//!   it, is as long as on the body.
//! - A symmetric piece that can be flattened: its half with the centre
//!   kept straight is the half of the whole piece.
//! - A line that is straight already costs nothing; one that is not is
//!   paid for by the fabric inside, never by the rim.
//! - The default shape is the flattening as it was, to the byte.
//! - The same bytes however the steps are split; a restart keeps the line.
//! - An ear of the line that is too tall to be nothing is fabric lost, and
//!   the piece says so.
//! - A shape that makes no sense is an error, never a panic.

// Exact comparisons are the point of the determinism tests.
#![allow(clippy::float_cmp, clippy::cast_precision_loss)]

mod flatten_common;

use flatten_common::{Recipe, Sample, bumpy, grid, noise, polar, with_arcs};
use glam::{DVec2, DVec3};
use mou_pattern::flatten::checks::{RIM_TOL_MM, STRAIGHT_EAR_MM};
use mou_pattern::flatten::{
    FlatPiece, FlatShape, FlattenError, FlattenIssue, FlattenJob, FlattenStats, MAX_ITERATIONS,
};
use mou_pattern::piece::PieceMesh;
use proptest::prelude::*;

/// The vertices of the line are within this of one vertical, mm. The plan
/// asks for 10⁻⁶; they are held, not solved for, and what is measured is 0.
const LINE_MM: f64 = 1e-9;

/// Largest difference between a stretch of the rim and the line on the
/// body, mm (measured: 10⁻⁷ and less; the tolerance of the plan is 0.3).
const RIM_MM: f64 = 1e-5;

/// The half of a symmetric developable piece against the half of the whole
/// one, mm. The plan asks for 0.01; measured: 10⁻⁹.
const HALF_MM: f64 = 1e-6;

/// The angle between the rim and the fold at an end of the fold on the
/// table against the same angle on the body, degrees, on a dome of cells of
/// 2 to 3 mm (measured: 0.70 at the most; 1.46 at the least before the rim
/// was held beyond the fold).
const FOLD_END_DEG: f64 = 1.0;

/// The same where the first edge of the rim is too short for its rod, to
/// the second vertex (measured: 1.26 at the most; 1.84 at the least with a
/// rod over every vertex).
const FOLD_END_SHORT_DEG: f64 = 1.5;

fn bits(flat: &FlatPiece) -> Vec<u64> {
    let mut out: Vec<u64> = flat
        .uv
        .iter()
        .flat_map(|p| [p.x.to_bits(), p.y.to_bits()])
        .collect();
    out.extend(
        flat.sigma
            .iter()
            .flat_map(|s| [u64::from(s[0].to_bits()), u64::from(s[1].to_bits())]),
    );
    out.extend(
        flat.arc_len
            .iter()
            .flat_map(|l| [l[0].to_bits(), l[1].to_bits()]),
    );
    out.push(u64::from(flat.tight.to_bits()));
    out.push(u64::from(flat.loose.to_bits()));
    out
}

/// The four corners of a grid of `nx` by `ny` cells.
fn grid_corners(sample: &Sample, nx: u32, ny: u32) -> [DVec3; 4] {
    let at = |i: u32, j: u32| sample.pos[(j * (nx + 1) + i) as usize];
    [at(0, 0), at(nx, 0), at(nx, ny), at(0, ny)]
}

/// The vertices of the rim arcs `arcs` of `mesh`, in the order of the rim.
fn line_of(mesh: &PieceMesh, arcs: &[u32]) -> Vec<u32> {
    let mut line: Vec<u32> = Vec::new();
    for &arc in arcs {
        for v in mesh.arc_vertices(arc as usize) {
            if line.last() != Some(&v) {
                line.push(v);
            }
        }
    }
    line
}

/// Flattens `mesh` at `pos` with the arcs `straight` kept on a line, all at
/// once, and checks what holds for every such flattening that says nothing
/// stops a print: the line is one vertical, as long as on the body edge by
/// edge, its higher end up.
fn flatten_straight(
    mesh: &PieceMesh,
    pos: &[DVec3],
    straight: &[u32],
) -> (FlatPiece, FlattenStats) {
    let mut job = FlattenJob::new();
    let shape = FlatShape { straight };
    assert_eq!(job.start_shaped(mesh, pos, None, shape), Ok(()));
    // What is shown before the first step has the line where it stays.
    let shown: Vec<DVec2> = job.flat().uv.clone();
    assert!(job.advance(u32::MAX));
    let (flat, stats) = (job.flat().clone(), *job.stats());
    assert!(flat.uv.iter().all(|p| p.is_finite()));
    assert!(stats.iterations <= MAX_ITERATIONS);
    let line = line_of(mesh, straight);
    assert_eq!(stats.straight as usize, line.len());
    let x = flat.uv[line[0] as usize].x;
    for pair in line.windows(2) {
        let (a, b) = (pair[0] as usize, pair[1] as usize);
        assert!((flat.uv[b].x - x).abs() <= LINE_MM, "{}", flat.uv[b].x - x);
        // Edge by edge as long as on the body, and all the same way.
        let (flat_len, body_len) = (flat.uv[b].y - flat.uv[a].y, pos[a].distance(pos[b]));
        assert!(
            (flat_len.abs() - body_len).abs() < 1e-9,
            "{flat_len} {body_len}"
        );
        assert!(flat_len * (flat.uv[line[1] as usize].y - flat.uv[line[0] as usize].y) >= 0.0);
        // And where it was shown from the start, but for the shift of the
        // centre of the piece.
        let before = shown[b] - shown[a];
        assert!((before - (flat.uv[b] - flat.uv[a])).length() < 1e-9);
    }
    for (i, lengths) in flat.arc_len.iter().enumerate() {
        assert_eq!(lengths[0], mesh.arc_length(i, pos));
        assert_eq!(lengths[1], mesh.arc_length_2d(i, &flat.uv));
    }
    (flat, stats)
}

/// A sheet bent along a line: rulings parallel to x, 10 mm apart along a
/// profile in the plane x = 0 that turns by up to `bend` radians at each,
/// `2 nx` cells across and `ny` along, the same on both sides of the plane
/// but for its diagonals. Strips of plane between the rulings: it can be
/// flattened exactly, and its centre line, a curve in space, is straight
/// on the table. Returns the whole sheet and its half with x ≥ 0; vertex
/// `(i, j)` of the half is vertex `(i + nx, j)` of the whole.
fn bent_sheet(seed: u64, nx: u32, ny: u32, bend: f64) -> (Sample, Sample) {
    // The profile, ruling by ruling: where it is and where it heads.
    let mut profile = vec![DVec2::ZERO];
    let mut heading: f64 = 0.3 * noise(seed ^ 0x11, 0.0, 0.0);
    for j in 0..ny {
        heading += bend * noise(seed ^ 0x12, f64::from(j), 0.0);
        let last = profile[profile.len() - 1];
        profile.push(last + 10.0 * DVec2::new(heading.cos(), heading.sin()));
    }
    let at = |across: f64, j: f64| {
        // 0 on the plane, and the same on its two sides.
        let off = across.abs();
        let x = if off == 0.0 {
            0.0
        } else {
            10.0 * off + 3.0 * noise(seed ^ 0x13, off, j)
        };
        // `j` is a whole number of rulings.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let on = profile[j as usize];
        DVec3::new(x.copysign(across), on.x, on.y)
    };
    let whole = grid(
        2 * nx,
        ny,
        |i, j| noise(seed ^ 1, f64::from(i), f64::from(j)) > 0.0,
        |i, j| at(i - f64::from(nx), j),
    );
    let half = grid(
        nx,
        ny,
        |i, j| noise(seed ^ 2, f64::from(i), f64::from(j)) > 0.0,
        at,
    );
    (whole, half)
}

/// The rim arcs of `mesh` whose vertices are all on the plane x = 0.
fn centre_arcs(mesh: &PieceMesh, pos: &[DVec3]) -> Vec<u32> {
    (0..mesh.rim_arcs.len())
        .filter(|&arc| mesh.arc_vertices(arc).all(|v| pos[v as usize].x == 0.0))
        .map(|arc| u32::try_from(arc).expect("few arcs"))
        .collect()
}

/// How far the half of [`bent_sheet`] with its centre kept straight is from
/// the half of the whole sheet, mm: the farthest vertex, each seen from its
/// own centre line.
fn half_against_whole(seed: u64, nx: u32, ny: u32, bend: f64) -> f64 {
    let (whole, half) = bent_sheet(seed, nx, ny, bend);
    let whole_mesh = with_arcs(whole.mesh(), &whole.pos, &grid_corners(&whole, 2 * nx, ny));
    let mut job = FlattenJob::new();
    assert_eq!(job.start(&whole_mesh, &whole.pos, None), Ok(()));
    assert!(job.advance(u32::MAX));
    let whole_flat = job.flat().clone();
    assert!(whole_flat.issue.is_none(), "{:?}", whole_flat.issue);

    let half_mesh = with_arcs(half.mesh(), &half.pos, &grid_corners(&half, nx, ny));
    let arcs = centre_arcs(&half_mesh, &half.pos);
    assert_eq!(arcs.len(), 1);
    let (flat, stats) = flatten_straight(&half_mesh, &half.pos, &arcs);
    assert!(flat.issue.is_none(), "{:?}", flat.issue);
    // The profile may curl: which axis of the body says where up is depends
    // on the sheet, but one does.
    assert!(stats.grain_axis < 3);
    let rim_off = flat
        .arc_len
        .iter()
        .map(|l| (l[1] - l[0]).abs())
        .fold(0.0, f64::max);
    assert!(rim_off < RIM_MM, "{rim_off}");

    // Each seen from its own centre: from its first vertex, along it. (The
    // whole sheet is upright by the mean of the up of the body over its
    // area, the half by the two ends of its centre: on a sheet that curls
    // the two can disagree on which end is up, and say nothing of the
    // shape.)
    let in_half = |i: u32, j: u32| (j * (nx + 1) + i) as usize;
    let in_whole = |i: u32, j: u32| (j * (2 * nx + 1) + i + nx) as usize;
    let in_frame = |uv: &[DVec2], at: &dyn Fn(u32, u32) -> usize, i: u32, j: u32| {
        let along = (uv[at(0, ny)] - uv[at(0, 0)]).normalize();
        let p = uv[at(i, j)] - uv[at(0, 0)];
        DVec2::new(along.perp_dot(p), along.dot(p))
    };
    let mut worst: f64 = 0.0;
    for j in 0..=ny {
        for i in 0..=nx {
            let a = in_frame(&flat.uv, &in_half, i, j);
            let b = in_frame(&whole_flat.uv, &in_whole, i, j);
            worst = worst.max(a.distance(b));
        }
    }
    worst
}

#[test]
fn the_half_of_a_symmetric_sheet_is_half_the_sheet() {
    let mut worst: f64 = 0.0;
    for (seed, nx, ny, bend) in [
        (1, 4, 9, 0.0),
        (2, 6, 12, 0.15),
        (3, 3, 20, 0.3),
        (4, 9, 5, 0.25),
        (5, 5, 14, 0.4),
    ] {
        let off = half_against_whole(seed, nx, ny, bend);
        println!("{nx} x {ny} bent by {bend}: {off:.2e} mm");
        worst = worst.max(off);
    }
    assert!(worst < HALF_MM, "{worst}");
}

/// A sheet that cannot be flattened with a side on the plane x = 0: a dome
/// `height` high over cells of `cell` mm, `nx` across and `ny` along, with
/// waves across it. With `short`, the column of vertices next to the plane
/// is `short` mm from it instead of `cell`.
fn domed_sheet(
    seed: u64,
    (nx, ny, cell): (u32, u32, f64),
    height: f64,
    short: Option<f64>,
) -> Sample {
    let at = |across: f64, j: f64| {
        let x = match short {
            Some(short) if across == 1.0 => short,
            _ => cell * across,
        };
        let (u, v) = (
            x / (cell * f64::from(nx)),
            (j + 0.5) / (f64::from(ny) + 1.0),
        );
        let dome = (0.5 * std::f64::consts::PI * u).cos() * (std::f64::consts::PI * v).sin();
        let waves = 0.15 * (3.0 * u + 0.7 * j + 0.1 * noise(seed, 1.0, 0.0)).sin();
        DVec3::new(x, cell * j, height * (dome + waves))
    };
    let other = |i: u32, j: u32| noise(seed ^ 3, f64::from(i), f64::from(j)) > 0.0;
    grid(nx, ny, other, at)
}

/// The angle on the table, degrees, between the edge from vertex `at` to
/// `along` and the edge from `at` to `across`.
fn corner_deg(uv: &[DVec2], at: usize, along: usize, across: usize) -> f64 {
    (uv[along] - uv[at])
        .angle_to(uv[across] - uv[at])
        .abs()
        .to_degrees()
}

/// The angles between the rim and the fold at the two ends of the fold of
/// [`domed_sheet`], degrees: on the body and on the table; and what the job
/// says of the flattening.
fn fold_ends(
    seed: u64,
    (nx, ny, cell): (u32, u32, f64),
    height: f64,
    short: Option<f64>,
) -> ([f64; 2], [f64; 2], FlattenStats) {
    let half = domed_sheet(seed, (nx, ny, cell), height, short);
    let mesh = with_arcs(half.mesh(), &half.pos, &grid_corners(&half, nx, ny));
    let arcs = centre_arcs(&mesh, &half.pos);
    assert_eq!(arcs.len(), 1);
    let (flat, stats) = flatten_straight(&mesh, &half.pos, &arcs);
    // The first vertex of the rim off the fold that is a centimetre from
    // it: with `short`, the second.
    let out = if short.is_some() { 2 } else { 1 };
    let at = |i: u32, j: u32| (j * (nx + 1) + i) as usize;
    let ends = [
        [at(0, 0), at(0, 1), at(out, 0)],
        [at(0, ny), at(0, ny - 1), at(out, ny)],
    ];
    let body = ends.map(|[c, along, across]| {
        (half.pos[along] - half.pos[c])
            .angle_between(half.pos[across] - half.pos[c])
            .to_degrees()
    });
    let table = ends.map(|[c, along, across]| corner_deg(&flat.uv, c, along, across));
    (body, table, stats)
}

/// The piece is half of a whole one, whose rim does not end at the fold:
/// the rim keeps the angle it makes with the fold on the body, or the piece
/// opened has a corner there (review of M3 stage B, M3). On domes of cells
/// of 2 and 3 mm, the size of the edges a line leaves on a body.
///
/// Before the rim was held beyond the fold the same corners were 1.46° to
/// 2.03° off, and 1.84° to 2.12° where the first edge of the rim is too
/// short for its rod: with the rim held but the rod over every vertex, a
/// first edge of 0.004 mm is a hinge and leaves them where they were.
#[test]
fn the_rim_keeps_its_angle_to_the_fold() {
    for (seed, cells, height, short) in [
        (1, (20, 30, 2.0), 10.0, None),
        (2, (13, 20, 3.0), 10.0, None),
        (3, (20, 16, 2.0), 8.0, None),
        (1, (20, 30, 2.0), 10.0, Some(0.004)),
        (2, (13, 20, 3.0), 10.0, Some(0.004)),
        (3, (20, 16, 2.0), 8.0, Some(0.001)),
    ] {
        let (body, table, stats) = fold_ends(seed, cells, height, short);
        assert_eq!(stats.fold_ends, 2);
        let off = (table[0] - body[0]).abs().max((table[1] - body[1]).abs());
        println!(
            "{cells:?}, {height} mm high, first edge {short:?}: {:.2}° and {:.2}° on the body, \
             {:.2}° and {:.2}° on the table",
            body[0], body[1], table[0], table[1]
        );
        let most = if short.is_some() {
            FOLD_END_SHORT_DEG
        } else {
            FOLD_END_DEG
        };
        assert!(off < most, "{cells:?} {height} {short:?}: {off}");
    }
}

/// Where a dart opens at an end of the fold the fold passes through its
/// mouth: nothing holds the lip there, and how far the dart opens is not
/// paid for. A cone cut from the rim to the tip, laid flat as a sector: the
/// stretch of the rim from the mouth is the fold.
#[test]
fn a_dart_that_opens_at_an_end_of_the_fold_is_not_held() {
    let (rings, sectors) = (6u32, 16u32);
    let half = 50f64.to_radians();
    let at = |r: f64, s: f64| {
        let around = std::f64::consts::TAU * (s % f64::from(sectors)) / f64::from(sectors);
        15.0 * r
            * DVec3::new(
                half.sin() * around.cos(),
                half.sin() * around.sin(),
                -half.cos(),
            )
    };
    let sample = polar(rings, sectors, true, rings, at);
    let rim = f64::from(rings);
    // The rim in four stretches from the mouth of the dart, and its two
    // lips.
    let corners = [
        at(rim, 0.0),
        at(0.0, 0.0),
        at(rim, 4.0),
        at(rim, 8.0),
        at(rim, 12.0),
    ];
    let mesh = with_arcs(sample.mesh(), &sample.pos, &corners);
    let lips: Vec<usize> = (0..mesh.rim_arcs.len())
        .filter(|&arc| mesh.is_dart_lip(arc))
        .collect();
    assert_eq!(lips.len(), 2);
    let arcs = mesh.rim_arcs.len();
    for arc in 0..arcs {
        if mesh.is_dart_lip(arc) {
            continue;
        }
        // The ends of the stretch where no dart opens.
        let free = [(arc + arcs - 1) % arcs, (arc + 1) % arcs]
            .into_iter()
            .filter(|&next| !mesh.is_dart_lip(next))
            .count();
        let mut job = FlattenJob::new();
        let straight = [u32::try_from(arc).expect("few arcs")];
        let shape = FlatShape {
            straight: &straight,
        };
        assert_eq!(job.start_shaped(&mesh, &sample.pos, None, shape), Ok(()));
        assert_eq!(job.stats().fold_ends as usize, free, "stretch {arc}");
        assert!(job.advance(u32::MAX));
        assert!(job.flat().uv.iter().all(|p| p.is_finite()));
    }
    // Two of the four stretches start or end at the mouth.
    let at_the_mouth = (0..arcs)
        .filter(|&arc| !mesh.is_dart_lip(arc))
        .filter(|&arc| {
            mesh.is_dart_lip((arc + 1) % arcs) || mesh.is_dart_lip((arc + arcs - 1) % arcs)
        })
        .count();
    assert_eq!(at_the_mouth, 2);
}

/// A bumpy sheet with its rim divided at the four corners of the grid.
fn bumpy_sheet(seed: u64, nx: u32, ny: u32, height: f64) -> (Sample, PieceMesh) {
    let sample = Recipe::Bumpy {
        seed,
        nx,
        ny,
        height,
    }
    .build();
    let mesh = with_arcs(sample.mesh(), &sample.pos, &grid_corners(&sample, nx, ny));
    assert_eq!(mesh.rim_arcs.len(), 4);
    (sample, mesh)
}

/// How far the vertices of the rim arc `arc` are from its chord on the
/// table, mm.
fn bow(mesh: &PieceMesh, arc: usize, uv: &[DVec2]) -> f64 {
    let line: Vec<DVec2> = mesh.arc_vertices(arc).map(|v| uv[v as usize]).collect();
    let chord = line[line.len() - 1] - line[0];
    line.iter()
        .map(|&p| (p - line[0]).perp_dot(chord).abs() / chord.length())
        .fold(0.0, f64::max)
}

#[test]
fn a_side_of_a_bumpy_sheet_comes_out_straight_and_the_inside_pays() {
    let (sample, mesh) = bumpy_sheet(7, 10, 14, 25.0);
    let mut job = FlattenJob::new();
    assert_eq!(job.start(&mesh, &sample.pos, None), Ok(()));
    assert!(job.advance(u32::MAX));
    let (plain, plain_stats) = (job.flat().clone(), *job.stats());
    for arc in 0..4u32 {
        let (flat, stats) = flatten_straight(&mesh, &sample.pos, &[arc]);
        println!(
            "side {arc}: bowed by {:.2} mm when free; energy {:.1} -> {:.1} mm², tight {:.2}% -> \
             {:.2}%, {} -> {} steps, closing moved {:.3} mm",
            bow(&mesh, arc as usize, &plain.uv),
            plain_stats.energy,
            stats.energy,
            100.0 * plain.tight,
            100.0 * flat.tight,
            plain_stats.iterations,
            stats.iterations,
            stats.closing.moved_mm,
        );
        // The side was not straight, and is now.
        assert!(bow(&mesh, arc as usize, &plain.uv) > 0.5);
        assert!(bow(&mesh, arc as usize, &flat.uv) <= LINE_MM);
        // The rim is true all round; the fabric inside is what gives: the
        // piece with one more condition cannot cost less.
        for lengths in &flat.arc_len {
            assert!((lengths[1] - lengths[0]).abs() < RIM_MM, "{lengths:?}");
        }
        assert!(stats.energy > plain_stats.energy);
        assert!(!flat.issue.is_some_and(|issue| issue.blocks_print()));
    }
}

#[test]
fn which_end_is_up_is_read_from_the_body() {
    // An upright sheet: side 3 of the grid runs down the rim (from the top
    // corner to the first), side 1 up. Either way the higher end is up.
    let upright =
        |i: f64, j: f64| DVec3::new(10.0 * i, 10.0 * j + 0.4 * i * i, 3.0 * (0.5 * j).sin());
    let sample = grid(6, 8, |_, _| false, upright);
    let mesh = with_arcs(sample.mesh(), &sample.pos, &grid_corners(&sample, 6, 8));
    for (arc, axis) in [(1u32, 0u8), (3, 0)] {
        let (flat, stats) = flatten_straight(&mesh, &sample.pos, &[arc]);
        assert_eq!(stats.grain_axis, axis);
        let line = line_of(&mesh, &[arc]);
        let (first, last) = (line[0] as usize, line[line.len() - 1] as usize);
        assert_eq!(
            flat.uv[last].y > flat.uv[first].y,
            sample.pos[last].y > sample.pos[first].y
        );
        // The right side of the fabric still faces the viewer.
        let area: f64 = sample
            .tris
            .iter()
            .map(|t| {
                let q = t.map(|v| flat.uv[v as usize]);
                (q[1] - q[0]).perp_dot(q[2] - q[0])
            })
            .sum();
        assert!(area > 0.0);
    }
    // A level line (side 0 of a sheet whose foot runs along x, which is the
    // left of the body): the left is up, for want of a height.
    let level = |i: f64, j: f64| DVec3::new(10.0 * i, 10.0 * j, 3.0 * (0.5 * j).sin());
    let sample = grid(6, 8, |_, _| false, level);
    let mesh = with_arcs(sample.mesh(), &sample.pos, &grid_corners(&sample, 6, 8));
    let (flat, stats) = flatten_straight(&mesh, &sample.pos, &[0]);
    assert_eq!(stats.grain_axis, 2);
    let line = line_of(&mesh, &[0]);
    let (first, last) = (line[0] as usize, line[line.len() - 1] as usize);
    assert_eq!(
        flat.uv[last].y > flat.uv[first].y,
        sample.pos[last].x > sample.pos[first].x
    );
}

#[test]
fn the_default_shape_is_the_flattening_as_it_was() {
    let (sample, mesh) = bumpy_sheet(3, 8, 9, 20.0);
    let mut plain = FlattenJob::new();
    assert_eq!(plain.start(&mesh, &sample.pos, None), Ok(()));
    assert!(plain.advance(u32::MAX));
    // A job that has just kept a line straight, then is asked for nothing.
    let mut job = FlattenJob::new();
    let shape = FlatShape { straight: &[2] };
    assert_eq!(job.start_shaped(&mesh, &sample.pos, None, shape), Ok(()));
    assert!(job.advance(u32::MAX));
    assert_ne!(bits(job.flat()), bits(plain.flat()));
    assert_eq!(
        job.start_shaped(&mesh, &sample.pos, None, FlatShape::default()),
        Ok(())
    );
    assert!(job.advance(u32::MAX));
    assert_eq!(bits(job.flat()), bits(plain.flat()));
    assert_eq!(job.flat().issue, plain.flat().issue);
    assert_eq!(job.stats().straight, 0);
    // Switching the line on and off keeps the structure of the factor.
    assert!(job.stats().reused_structure);
}

#[test]
fn a_restart_keeps_the_line() {
    let (sample, mesh) = bumpy_sheet(5, 9, 11, 18.0);
    let shape = FlatShape { straight: &[1] };
    let mut job = FlattenJob::new();
    assert_eq!(job.start_shaped(&mesh, &sample.pos, None, shape), Ok(()));
    assert!(job.advance(u32::MAX));
    let cold = job.stats().iterations;
    // The same sheet a little taller: another size of the body.
    let taller: Vec<DVec3> = sample
        .pos
        .iter()
        .map(|p| DVec3::new(p.x, 1.03 * p.y, 1.05 * p.z))
        .collect();
    assert_eq!(job.restart(&mesh, &taller), Ok(()));
    assert!(job.stats().warm && job.stats().reused_structure);
    assert_eq!(job.stats().straight as usize, line_of(&mesh, &[1]).len());
    assert!(job.advance(u32::MAX));
    let (warm_flat, warm) = (job.flat().clone(), job.stats().iterations);
    assert!(bow(&mesh, 1, &warm_flat.uv) <= LINE_MM);
    // From nothing: the same pattern, to what the steps leave. (How many
    // steps each takes says nothing: M3-T05.)
    let (fresh, fresh_stats) = flatten_straight(&mesh, &taller, &[1]);
    println!(
        "{cold} steps cold, {warm} warm on the taller sheet, {} from nothing",
        fresh_stats.iterations
    );
    assert!((warm_flat.tight - fresh.tight).abs() < 5e-3);
    for (a, b) in warm_flat.arc_len.iter().zip(&fresh.arc_len) {
        assert!((a[1] - b[1]).abs() < 2.0 * RIM_MM);
    }
}

#[test]
fn an_ear_that_is_fabric_is_fabric_lost() {
    // A flat sheet with one more vertex `tall` mm under the middle of an
    // edge of its lower side, joined to the two ends of that edge: the side
    // now goes round it, and the triangle of the three is an ear of the
    // side.
    let ear = |tall: f64| {
        let mut sample = grid(
            4,
            3,
            |_, _| false,
            |i, j| DVec3::new(10.0 * i, 10.0 * j, 0.0),
        );
        let new = u32::try_from(sample.pos.len()).expect("few vertices");
        sample.pos.push(DVec3::new(15.0, -tall, 0.0));
        sample.tris.push([1, new, 2]);
        let corners = grid_corners(&sample, 4, 3);
        let mesh = with_arcs(sample.mesh(), &sample.pos, &corners);
        (sample, mesh)
    };
    for (tall, lost) in [
        (0.2 * STRAIGHT_EAR_MM, false),
        (0.9 * STRAIGHT_EAR_MM, false),
        (1.5 * STRAIGHT_EAR_MM, true),
        (4.0, true),
    ] {
        let (sample, mesh) = ear(tall);
        let arcs = (0..4u32)
            .find(|&arc| {
                mesh.arc_vertices(arc as usize)
                    .all(|v| sample.pos[v as usize].y <= 0.0)
            })
            .expect("the lower side");
        let (flat, _) = flatten_straight(&mesh, &sample.pos, &[arcs]);
        let ear_face = sample.tris.len() - 1;
        println!("ear {tall} mm tall: {:?}", flat.issue);
        if lost {
            assert_eq!(
                flat.issue,
                Some(FlattenIssue::Flipped {
                    faces: 1,
                    face: u32::try_from(ear_face).expect("few faces")
                })
            );
        } else {
            assert!(flat.issue.is_none(), "{:?}", flat.issue);
            // No fabric: neither tight nor loose.
            assert_eq!(flat.sigma[ear_face], [1.0, 1.0]);
        }
    }
}

#[test]
fn a_shape_that_makes_no_sense_is_an_error() {
    let (sample, mesh) = bumpy_sheet(9, 5, 6, 10.0);
    let mut job = FlattenJob::new();
    let mut refused = |straight: &[u32], why: FlattenError| {
        let shape = FlatShape { straight };
        assert_eq!(
            job.start_shaped(&mesh, &sample.pos, None, shape),
            Err(why),
            "{straight:?}"
        );
        assert!(job.is_done() && job.advance(5));
        assert_eq!(job.flat().uv.len(), 0);
    };
    // An arc the piece has not; arcs that do not follow each other, or
    // against the rim; the same arc twice; the whole rim.
    refused(&[4], FlattenError::Mismatch);
    refused(&[u32::MAX], FlattenError::Mismatch);
    refused(&[0, 2], FlattenError::Mismatch);
    refused(&[1, 0], FlattenError::Mismatch);
    refused(&[2, 2], FlattenError::Mismatch);
    refused(&[0, 1, 2, 3], FlattenError::Mismatch);
    refused(&[2, 3, 0, 1], FlattenError::Mismatch);
    // A line with no length on the body.
    let mut flat_line = sample.pos.clone();
    let first = flat_line[mesh.rim[0] as usize];
    for v in mesh.arc_vertices(0) {
        flat_line[v as usize] = first;
    }
    let shape = FlatShape { straight: &[0] };
    assert!(job.start_shaped(&mesh, &flat_line, None, shape).is_err());
    assert_eq!(job.flat().uv.len(), 0);

    // Arcs that follow each other across the start of the rim are a line:
    // two sides of the sheet through a corner (the corner is opened flat,
    // whatever that costs).
    let shape = FlatShape { straight: &[3, 0] };
    assert_eq!(job.start_shaped(&mesh, &sample.pos, None, shape), Ok(()));
    assert!(job.advance(u32::MAX));
    let line = line_of(&mesh, &[3, 0]);
    assert_eq!(job.stats().straight as usize, line.len());
    let x = job.flat().uv[line[0] as usize].x;
    assert!(
        line.iter()
            .all(|&v| (job.flat().uv[v as usize].x - x).abs() <= LINE_MM)
    );
}

proptest! {
    /// Any side of a sheet that cannot be flattened, kept straight: a
    /// finite pattern with the side on one vertical line, a rim that is
    /// true or says it is not, never worse than where it started, the same
    /// bytes however the steps are split.
    #[test]
    fn a_straight_side_of_a_bumpy_sheet(recipe in bumpy(), arc in 0..4u32, chunk in 1..9u32) {
        let sample = recipe.build();
        let rim = sample.mesh().rim;
        let corners = [0, 1, 2, 3].map(|k| sample.pos[rim[k * rim.len() / 4] as usize]);
        let mesh = with_arcs(sample.mesh(), &sample.pos, &corners);
        let (flat, stats) = flatten_straight(&mesh, &sample.pos, &[arc]);
        prop_assert!(stats.energy.is_finite() && stats.energy_start.is_finite());
        prop_assert!(
            stats.energy <= stats.energy_start,
            "energy {} from {}", stats.energy, stats.energy_start
        );
        if !matches!(flat.issue, Some(FlattenIssue::EdgeOff { .. })) {
            let off = flat.arc_len.iter().map(|l| (l[1] - l[0]).abs()).fold(0.0, f64::max);
            prop_assert!(off <= RIM_TOL_MM, "rim off by {off}");
        }
        let mut job = FlattenJob::new();
        let shape = FlatShape { straight: &[arc] };
        prop_assert_eq!(job.start_shaped(&mesh, &sample.pos, None, shape), Ok(()));
        while !job.advance(chunk) {}
        prop_assert_eq!(bits(job.flat()), bits(&flat));
        prop_assert_eq!(job.flat().issue, flat.issue);
    }

    /// The half of a symmetric sheet that can be flattened is half the
    /// sheet, whatever the sheet.
    #[test]
    fn the_half_of_any_symmetric_sheet(
        seed in any::<u64>(), nx in 2..9u32, ny in 2..16u32, bend in 0.0..0.4f64,
    ) {
        let off = half_against_whole(seed, nx, ny, bend);
        prop_assert!(off < HALF_MM, "{off}");
    }
}
