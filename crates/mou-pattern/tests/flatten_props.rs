//! The whole flattening of a piece (M2-T15, D35): conformal map, rigid
//! steps, a rim as long as on the body, the checks.
//!
//! - Shapes with a known answer. A piece of plane, of a tube, of a cone
//!   comes out as it is: every edge keeps its length, nothing is wrong with
//!   it. A piece of plane keeps its shape, upright.
//! - The grain: the up of the body is the up of the table, whatever the
//!   piece does around it; a level piece has the front of the body up.
//! - A hemisphere cannot be flattened. Its rim comes out true all the same,
//!   and the fabric inside pays for it: it is too short, the piece is
//!   `Tight`. A shallow cap is not. A dart from the rim opens, and the
//!   fabric is stretched less. A saddle has fabric to spare: at most
//!   `Loose`, never `Tight`.
//! - How much a piece pulls and has to spare (D45) is the mean over its
//!   worst 25 cm², computed here again from the triangles; it changes by
//!   less than the user can read when the piece is moved. Asked of the weave instead of the
//!   sheet (M2-F06a) a piece never pulls more, and a hemisphere, which no
//!   weave covers, pulls nearly as much.
//! - A dart where none is needed, on a plane, stays closed; one on a saddle,
//!   whose lips would cross, is held closed: no piece overlaps itself along
//!   a dart. A strip wound more than once around a cone does overlap, and
//!   says so.
//! - Slivers change nothing.
//! - The same piece gives the same bytes: however the steps are split among
//!   the calls, whatever the job did before.
//! - A warm start from the flattening of the same piece on another body
//!   takes fewer steps; a warm start that makes no sense is ignored.
//! - Bad input is an error, never a panic.
//! - Properties on random pieces.

// Exact comparisons are the point of the determinism tests.
#![allow(clippy::float_cmp, clippy::cast_precision_loss)]

mod flatten_common;

use std::f64::consts::{FRAC_PI_2, TAU};

use flatten_common::{
    Measure, Recipe, Rng, Sample, bumpy, cone, developable, dome, grid, measure, motion, noise,
    plane, polar, tube, tube_patch, with_arcs, with_slivers,
};
use glam::{DVec2, DVec3};
use mou_pattern::flatten::arap::STEP_TOL_MM;
use mou_pattern::flatten::checks::{
    LOOSE_LIMIT, OVERLAP_SLACK_MM, RIM_TOL_MM, SLIVER_HEIGHT_MM, STRAIN_PATCH_MM2, TIGHT_LIMIT,
    TIGHT_NOTE, weave_loose, weave_tight,
};
use mou_pattern::flatten::distortion::weave;
use mou_pattern::flatten::{
    FlatPiece, FlattenError, FlattenIssue, FlattenJob, FlattenStage, FlattenStats, MAX_ITERATIONS,
    SETTLE_MAX_UNITS,
};
use mou_pattern::piece::{PieceMesh, RimKind};
use proptest::prelude::*;

/// Largest relative change of the length of an edge on a developable piece
/// (the plan asks for 10⁻⁶; what is measured is some 10⁻¹²).
const ISOMETRY_REL: f64 = 1e-8;

/// Largest difference between a stretch of the rim and the line on the
/// body once the rim has been closed, mm, where no dart is held closed
/// (measured: 10⁻⁷ and less; the tolerance of the plan is 0.3).
const RIM_MM: f64 = 1e-5;

/// The same where the lips of a dart are held together: the two lips are
/// then all but one constraint and are closed only as far as they give
/// (see `CLOSE_DAMPING`).
const RIM_TIED_MM: f64 = 0.1;

/// Largest change of `tight` and `loose` when a piece that cannot be
/// flattened is moved rigidly: a hundredth of a point of percentage, where
/// the user reads whole points.
///
/// The flattening is not the same to the rounding of the positions, but
/// since the piece is taken to where it settles (M3-T13b) the rounding is
/// all that is left: two runs whose rigid steps part at some comparison of
/// two energies end in the same place. Before, the steps stopped in a flat
/// valley, some tenths of a millimetre to some millimetres from where the
/// piece settles, and this was half a point (three points when the steps
/// were cut off): M2-T15, M2-F06b.
const MOVED_TOL: f32 = 1e-4;

/// A flattened piece, with what it was made of.
struct Run {
    mesh: PieceMesh,
    pos: Vec<DVec3>,
    flat: FlatPiece,
    stats: FlattenStats,
}

impl Run {
    fn measure(&self) -> Measure {
        measure(self.mesh.topo.triangles(), &self.pos, &self.flat.uv)
    }

    /// Mean over the area of the piece of the largest change of a length
    /// in each triangle.
    fn mean_strain(&self) -> f64 {
        let (mut sum, mut total) = (0.0, 0.0);
        for (t, s) in self.mesh.topo.triangles().iter().zip(&self.flat.sigma) {
            let p = t.map(|v| self.pos[v as usize]);
            let area = 0.5 * (p[1] - p[0]).cross(p[2] - p[0]).length();
            sum += area * f64::from((s[0] - 1.0).max(1.0 - s[1]));
            total += area;
        }
        sum / total
    }

    /// How much the piece pulls and has to spare, computed here from the
    /// triangles in the plainest way (D45): the faces sorted by decreasing
    /// `1 − σ2` (then `σ1 − 1`), their areas added up to 25 cm² (or to the
    /// whole piece), the last one in part; the mean over that. Slivers are
    /// no fabric.
    fn worst_patches(&self) -> [f64; 2] {
        let faces: Vec<(f64, [f32; 2])> = self
            .mesh
            .topo
            .triangles()
            .iter()
            .zip(&self.flat.sigma)
            .filter_map(|(t, &sigma)| {
                let p = t.map(|v| self.pos[v as usize]);
                let twice = (p[1] - p[0]).cross(p[2] - p[0]).length();
                let longest = (0..3)
                    .map(|k| p[k].distance(p[(k + 1) % 3]))
                    .fold(0.0, f64::max);
                (twice > 0.0 && twice / longest >= SLIVER_HEIGHT_MM).then_some((0.5 * twice, sigma))
            })
            .collect();
        let total: f64 = faces.iter().map(|f| f.0).sum();
        let patch = STRAIN_PATCH_MM2.min(total);
        let values: [fn([f32; 2]) -> f64; 2] = [
            |s| f64::from(1.0 - s[1]).max(0.0),
            |s| f64::from(s[0] - 1.0).max(0.0),
        ];
        values.map(|value| {
            let mut sorted: Vec<(f64, f64)> = faces.iter().map(|f| (value(f.1), f.0)).collect();
            sorted.sort_by(|a, b| b.0.total_cmp(&a.0));
            let (mut left, mut sum) = (patch, 0.0);
            for (v, area) in sorted {
                let part = area.min(left);
                sum += v * part;
                left -= part;
            }
            if patch > 0.0 { sum / patch } else { 0.0 }
        })
    }

    /// How much the piece pulls and has to spare along the threads
    /// (M2-F06a): [`weave_tight`] and [`weave_loose`] of every triangle
    /// that is not a sliver, each as the mean over the 25 cm² that have
    /// most of it; and the largest shear of a triangle, degrees.
    fn weave_patches(&self) -> [f64; 3] {
        let mut most = 0.0_f64;
        let faces: Vec<(f64, [f64; 2])> = self
            .mesh
            .topo
            .triangles()
            .iter()
            .filter_map(|t| {
                let p = t.map(|v| self.pos[v as usize]);
                let twice = (p[1] - p[0]).cross(p[2] - p[0]).length();
                let longest = (0..3)
                    .map(|k| p[k].distance(p[(k + 1) % 3]))
                    .fold(0.0, f64::max);
                if !(twice > 0.0 && twice / longest >= SLIVER_HEIGHT_MM) {
                    return None;
                }
                let w = weave(p, t.map(|v| self.flat.uv[v as usize]))?;
                most = most.max(w.shear_angle().to_degrees());
                Some((0.5 * twice, [weave_tight(w), weave_loose(w)]))
            })
            .collect();
        let total: f64 = faces.iter().map(|f| f.0).sum();
        let patch = STRAIN_PATCH_MM2.min(total);
        let [tight, loose] = [0, 1].map(|which| {
            let mut sorted: Vec<(f64, f64)> = faces.iter().map(|f| (f.1[which], f.0)).collect();
            sorted.sort_by(|a, b| b.0.total_cmp(&a.0));
            let (mut left, mut sum) = (patch, 0.0);
            for (v, area) in sorted {
                let part = area.min(left);
                sum += v * part;
                left -= part;
            }
            if patch > 0.0 { sum / patch } else { 0.0 }
        });
        [tight, loose, most]
    }

    /// Checks the two numbers of the piece against [`Self::worst_patches`],
    /// and that each points at a face that has some of it.
    fn check_patches(&self) {
        let flat = &self.flat;
        let [tight, loose] = self.worst_patches();
        // The areas are rounded to `f32` in the job.
        assert!(
            (f64::from(flat.tight) - tight).abs() < 1e-5,
            "{} {tight}",
            flat.tight
        );
        assert!(
            (f64::from(flat.loose) - loose).abs() < 1e-5,
            "{} {loose}",
            flat.loose
        );
        assert!(flat.tight >= 0.0 && flat.loose >= 0.0);
        if flat.tight > 0.0 {
            assert!(flat.sigma[flat.tight_face as usize][1] < 1.0);
        }
        if flat.loose > 0.0 {
            assert!(flat.sigma[flat.loose_face as usize][0] > 1.0);
        }
    }

    /// Largest difference between a rim arc flat and on the body, mm.
    fn rim_off(&self) -> f64 {
        self.flat
            .arc_len
            .iter()
            .map(|l| (l[1] - l[0]).abs())
            .fold(0.0, f64::max)
    }

    /// For every dart: the gap between its lips at every point, mm,
    /// positive where they are apart and negative where they have crossed,
    /// along the curve (which may run from the mouth to the apex or the
    /// other way).
    fn gaps(&self) -> Vec<Vec<f64>> {
        let uv = &self.flat.uv;
        let mut darts = Vec::new();
        for (i, arc) in self.mesh.rim_arcs.iter().enumerate() {
            if arc.kind != RimKind::Dart || arc.reversed {
                continue;
            }
            let mate = self.mesh.dart_mate(i).expect("the other lip");
            let a: Vec<u32> = self.mesh.arc_vertices(i).collect();
            let mut b: Vec<u32> = self.mesh.arc_vertices(mate).collect();
            b.reverse();
            let gaps = (0..a.len())
                .map(|k| {
                    let (before, after) = (k.saturating_sub(1), (k + 1).min(a.len() - 1));
                    let along = (uv[a[after] as usize] - uv[a[before] as usize]).normalize()
                        + (uv[b[after] as usize] - uv[b[before] as usize]).normalize();
                    // The lip that runs with the curve has the piece on its
                    // left: the gap opens to its right.
                    let across = DVec2::new(along.y, -along.x).normalize();
                    (uv[b[k] as usize] - uv[a[k] as usize]).dot(across)
                })
                .collect();
            darts.push(gaps);
        }
        darts
    }
}

/// Flattens `sample`, its rim divided at `corners`, with a new job, all at
/// once; checks what holds for every flattening.
fn flatten(sample: &Sample, corners: &[DVec3]) -> Run {
    let mesh = with_arcs(sample.mesh(), &sample.pos, corners);
    let mut job = FlattenJob::new();
    assert_eq!(job.start(&mesh, &sample.pos, None), Ok(()));
    assert!(!job.is_done());
    assert!(job.advance(u32::MAX));
    assert!(job.is_done());
    let flat = job.flat().clone();
    let stats = *job.stats();
    assert_eq!(flat.uv.len(), sample.pos.len());
    assert!(flat.uv.iter().all(|p| p.is_finite()));
    assert_eq!(flat.sigma.len(), sample.tris.len());
    assert_eq!(flat.arc_len.len(), mesh.rim_arcs.len());
    assert!(stats.iterations <= MAX_ITERATIONS);
    // What is said of the piece is what its numbers say, in the order of
    // gravity: `Tight`, then `Snug`, then `Loose`.
    let (tight, loose) = (f64::from(flat.tight), f64::from(flat.loose));
    match flat.issue {
        Some(issue @ FlattenIssue::Tight { face, short }) => {
            assert_eq!((face, short), (flat.tight_face, flat.tight));
            assert!(tight > TIGHT_LIMIT);
            assert!(issue.is_warning() && !issue.blocks_print());
        }
        Some(issue @ FlattenIssue::Snug { face, short }) => {
            assert_eq!((face, short), (flat.tight_face, flat.tight));
            assert!(tight > TIGHT_NOTE && tight <= TIGHT_LIMIT);
            assert!(!issue.is_warning() && !issue.blocks_print());
        }
        Some(issue @ FlattenIssue::Loose { face, slack }) => {
            assert_eq!((face, slack), (flat.loose_face, flat.loose));
            assert!(loose > LOOSE_LIMIT && tight <= TIGHT_NOTE);
            assert!(!issue.is_warning() && !issue.blocks_print());
        }
        None => assert!(tight <= TIGHT_NOTE && loose <= LOOSE_LIMIT),
        Some(issue) => assert!(issue.is_warning()),
    }
    for (i, lengths) in flat.arc_len.iter().enumerate() {
        // The lengths are those `PieceMesh` gives, to the bit.
        assert_eq!(lengths[0], mesh.arc_length(i, &sample.pos));
        assert_eq!(lengths[1], mesh.arc_length_2d(i, &flat.uv));
    }
    Run {
        mesh,
        pos: sample.pos.clone(),
        flat,
        stats,
    }
}

/// The four corners of a grid of `nx` by `ny` cells.
fn grid_corners(sample: &Sample, nx: u32, ny: u32) -> [DVec3; 4] {
    let at = |i: u32, j: u32| sample.pos[(j * (nx + 1) + i) as usize];
    [at(0, 0), at(nx, 0), at(nx, ny), at(0, ny)]
}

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
    out.push(u64::from(flat.tight_face));
    out.push(u64::from(flat.loose.to_bits()));
    out.push(u64::from(flat.loose_face));
    out
}

/// The up of the body carried onto the table and averaged over the piece,
/// computed here triangle by triangle: `Σ A_T J_T ∇h` for the height `h`
/// along `axis`.
fn carried(sample: &Sample, uv: &[DVec2], axis: DVec3) -> DVec2 {
    let mut sum = DVec2::ZERO;
    for t in &sample.tris {
        let p = t.map(|v| sample.pos[v as usize]);
        let q = t.map(|v| uv[v as usize]);
        let (e1, e2) = (p[1] - p[0], p[2] - p[0]);
        let normal = e1.cross(e2);
        let twice = normal.length();
        if twice == 0.0 {
            continue;
        }
        // The gradient of the height in the plane of the triangle, as a
        // combination of its two edges: g = a e1 + b e2 with g·e1 = h1,
        // g·e2 = h2. Then J g = a (q1 − q0) + b (q2 − q0).
        let (h1, h2) = (axis.dot(e1), axis.dot(e2));
        let (m11, m12, m22) = (e1.dot(e1), e1.dot(e2), e2.dot(e2));
        let det = m11 * m22 - m12 * m12;
        let a = (h1 * m22 - h2 * m12) / det;
        let b = (h2 * m11 - h1 * m12) / det;
        sum += 0.5 * twice * (a * (q[1] - q[0]) + b * (q[2] - q[0]));
    }
    sum
}

#[test]
fn developable_pieces_come_out_as_they_are() {
    let pieces: [(&str, Sample, [DVec3; 4]); 4] = {
        let plane = plane(7, 9, 6);
        let patch = tube_patch(8, 7, 9, 90.0, 0.11);
        let corners = [grid_corners(&plane, 9, 6), grid_corners(&patch, 7, 9)];
        let tube = tube(9, 6, 11, 60.0);
        let cone = cone(10, 7, 9, 0.6, 30.0);
        // A tube and a cone cut open: any four vertices of the rim.
        let some = |s: &Sample| {
            let rim = s.mesh().rim;
            [0, 1, 2, 3].map(|k| s.pos[rim[k * rim.len() / 4] as usize])
        };
        let (tube_corners, cone_corners) = (some(&tube), some(&cone));
        [
            ("plane", plane, corners[0]),
            ("tube patch", patch, corners[1]),
            ("tube", tube, tube_corners),
            ("cone", cone, cone_corners),
        ]
    };
    for (name, sample, corners) in pieces {
        let f = flatten(&sample, &corners);
        let m = f.measure();
        println!(
            "{name}: edges off by {:.1e} of their length, rim by {:.1e} mm, {} steps",
            m.edge_rel,
            f.rim_off(),
            f.stats.iterations
        );
        assert!(m.edge_rel < ISOMETRY_REL, "{name}: {}", m.edge_rel);
        assert!(f.rim_off() < RIM_MM, "{name}: {}", f.rim_off());
        assert_eq!(m.flipped, 0, "{name}");
        assert_eq!(f.flat.issue, None, "{name}");
        // Nothing pulls, nothing is to spare: zero, not a small number.
        assert_eq!((f.flat.tight, f.flat.loose), (0.0, 0.0), "{name}");
        f.check_patches();
        assert!(
            f.flat
                .sigma
                .iter()
                .all(|s| (s[0] - 1.0).abs() < 1e-5 && (s[1] - 1.0).abs() < 1e-5),
            "{name}"
        );
        // The conformal map of a developable piece is already the answer:
        // the steps have nothing to do.
        assert!(f.stats.iterations <= 3, "{name}: {}", f.stats.iterations);
    }
}

#[test]
fn an_upright_piece_of_plane_keeps_its_shape() {
    // In the plane z = 0, counter-clockwise seen from +z, y up: the piece
    // is its own pattern, about its centre of area.
    let sample = plane(21, 8, 11);
    let f = flatten(&sample, &grid_corners(&sample, 8, 11));
    let mut centre = DVec2::ZERO;
    let mut total = 0.0;
    for t in &sample.tris {
        let p = t.map(|v| sample.pos[v as usize].truncate());
        let area = 0.5 * (p[1] - p[0]).perp_dot(p[2] - p[0]);
        centre += area * (p[0] + p[1] + p[2]) / 3.0;
        total += area;
    }
    centre /= total;
    let off = sample
        .pos
        .iter()
        .zip(&f.flat.uv)
        .map(|(p, q)| (p.truncate() - centre).distance(*q))
        .fold(0.0, f64::max);
    assert!(off < 1e-8, "{off} mm");
    assert_eq!(f.stats.grain_axis, 0);

    // Turned about the vertical, moved anywhere: the same pattern.
    let moved = sample.moved(DVec3::new(0.0, 2.1, 0.0), DVec3::new(300.0, -1200.0, 40.0));
    let g = flatten(&moved, &grid_corners(&moved, 8, 11));
    let off = f
        .flat
        .uv
        .iter()
        .zip(&g.flat.uv)
        .map(|(a, b)| a.distance(*b))
        .fold(0.0, f64::max);
    assert!(off < 1e-8, "{off} mm");
}

#[test]
fn the_grain_is_the_up_of_the_body() {
    // A tube patch leaning every way: whatever the piece, the up of the
    // body, carried onto the table and averaged, points up.
    for (seed, turn) in [
        (1, DVec3::ZERO),
        (2, DVec3::new(0.7, 0.0, 0.0)),
        (3, DVec3::new(0.3, 1.9, -0.8)),
        (4, DVec3::new(-1.2, 0.4, 2.5)),
    ] {
        let sample = tube_patch(seed, 8, 10, 120.0, 0.09).moved(turn, DVec3::ZERO);
        let f = flatten(&sample, &grid_corners(&sample, 8, 10));
        let up = carried(&sample, &f.flat.uv, DVec3::Y);
        let area = f.stats.area_mm2;
        if f.stats.grain_axis == 0 {
            assert!(up.y > 0.05 * area, "{seed}: {up:?}");
            assert!(up.x.abs() < 1e-9 * area, "{seed}: {up:?}");
        } else {
            // Nearly level: the up of the body says too little.
            assert!(up.length() < 0.05 * area, "{seed}: {up:?}");
        }
        // The centre of area at the origin.
        let mut centre = DVec2::ZERO;
        for t in &sample.tris {
            let p = t.map(|v| sample.pos[v as usize]);
            let area = 0.5 * (p[1] - p[0]).cross(p[2] - p[0]).length();
            for v in t {
                centre += area / 3.0 * f.flat.uv[*v as usize];
            }
        }
        assert!(centre.length() < 1e-9 * area, "{seed}: {centre:?}");
    }

    // A level piece: the plane y = 0, seen from above (+y). No up to speak
    // of: the front of the body, +z, goes up.
    let level = grid(
        6,
        9,
        |_, _| false,
        |i, j| DVec3::new(10.0 * j, 0.0, 10.0 * i),
    );
    let f = flatten(&level, &grid_corners(&level, 6, 9));
    assert_eq!(f.stats.grain_axis, 1);
    let front = carried(&level, &f.flat.uv, DVec3::Z);
    assert!(front.y > 0.0 && front.x.abs() < 1e-9 * front.y, "{front:?}");
    assert_eq!(f.measure().flipped, 0);
}

/// The corners of a dome made by `dome`: the mouth of its dart (two
/// vertices) and its apex, if it has one, and the equator in quarters.
fn dome_corners(rings: u32, sectors: u32, open: u32, radius: f64) -> Vec<DVec3> {
    let at = |r: u32, s: u32| {
        let from_pole = FRAC_PI_2 * f64::from(r) / f64::from(rings);
        let around = TAU * f64::from(s % sectors) / f64::from(sectors);
        radius
            * DVec3::new(
                from_pole.sin() * around.cos(),
                from_pole.sin() * around.sin(),
                from_pole.cos(),
            )
    };
    let mut corners = vec![
        at(rings, 0),
        at(rings, sectors / 4),
        at(rings, sectors / 2),
        at(rings, 3 * sectors / 4),
    ];
    if open > 0 {
        corners.push(at(rings - open, 0));
    }
    corners
}

#[test]
fn a_hemisphere_keeps_its_rim_and_says_what_it_costs() {
    let (rings, sectors, radius) = (14, 32, 150.0);
    let whole = flatten(
        &dome(rings, sectors, 0, radius),
        &dome_corners(rings, sectors, 0, radius),
    );
    let equator: f64 = whole.flat.arc_len.iter().map(|l| l[1]).sum();
    println!(
        "hemisphere: rim off by {:.1e} mm (equator {equator:.3} mm), tight {:.1}%, loose \
         {:.1}%, {} steps, {:?}",
        whole.rim_off(),
        100.0 * whole.flat.tight,
        100.0 * whole.flat.loose,
        whole.stats.iterations,
        whole.flat.issue
    );
    // The rim is true: four quarters of the equator, each as long as on
    // the sphere (the equator of the mesh is a polygon of 32 sides).
    assert_eq!(whole.flat.arc_len.len(), 4);
    assert!(whole.rim_off() < RIM_MM, "{}", whole.rim_off());
    let polygon = f64::from(sectors) * 2.0 * radius * (TAU / f64::from(2 * sectors)).sin();
    assert!((equator - polygon).abs() < 1e-6);
    // A disk with that rim has half the area of the hemisphere: the fabric
    // inside is too short by a quarter and more over its worst 25 cm², and
    // the piece says so: it pulls. Nowhere is there much to spare.
    assert!(whole.flat.tight > 0.25, "{}", whole.flat.tight);
    assert!(
        f64::from(whole.flat.loose) < LOOSE_LIMIT,
        "{}",
        whole.flat.loose
    );
    whole.check_patches();
    // Along the threads it is no better: the shear that a weave gives for
    // nothing does not make a disk of a hemisphere (M2-F06a).
    let [along, spare, shear] = whole.weave_patches();
    println!(
        "along the threads: tight {:.1}%, loose {:.1}%, shear up to {shear:.1}°",
        100.0 * along,
        100.0 * spare
    );
    assert!(along > 0.25 && along <= f64::from(whole.flat.tight) + 1e-6);
    assert!(spare <= f64::from(whole.flat.loose) + 1e-6);
    // Three times the limit and more: the warning, not the note.
    assert!(f64::from(whole.flat.tight) > 3.0 * TIGHT_LIMIT);
    match whole.flat.issue {
        Some(issue @ FlattenIssue::Tight { .. }) => {
            assert!(issue.is_warning() && !issue.blocks_print());
        }
        other => panic!("{other:?}"),
    }

    // With a dart from the equator two thirds of the way to the pole the
    // rim is still true, the two lips have the same length, the dart is
    // open and the fabric is stretched less.
    let open = 9;
    let cut = flatten(
        &dome(rings, sectors, open, radius),
        &dome_corners(rings, sectors, open, radius),
    );
    let lips: Vec<f64> = cut
        .mesh
        .rim_arcs
        .iter()
        .zip(&cut.flat.arc_len)
        .filter(|(arc, _)| arc.kind == RimKind::Dart)
        .map(|(_, l)| l[1])
        .collect();
    let gaps = cut.gaps();
    println!(
        "with a dart: rim off by {:.1e} mm, lips {:.6} and {:.6} mm, mouth {:.1} mm wide, \
         tight {:.1}%, loose {:.1}%, {} steps, {:?}",
        cut.rim_off(),
        lips[0],
        lips[1],
        gaps[0].iter().copied().fold(0.0, f64::max),
        100.0 * cut.flat.tight,
        100.0 * cut.flat.loose,
        cut.stats.iterations,
        cut.flat.issue
    );
    assert_eq!(lips.len(), 2);
    assert!(cut.rim_off() < RIM_MM, "{}", cut.rim_off());
    assert!((lips[0] - lips[1]).abs() < RIM_MM);
    assert_eq!(gaps.len(), 1);
    let mouth = gaps[0].iter().copied().fold(0.0, f64::max);
    assert!(mouth > 100.0, "the mouth is {mouth} mm wide");
    assert!(gaps[0].iter().all(|&g| g > -1e-9));
    assert_eq!((cut.stats.links, cut.stats.tied), (open, 0));
    // The fabric is stretched less, all over: one dart does not take the
    // worst spot away (that is now around its apex), it takes away a good
    // part of the whole.
    let (with, without) = (cut.mean_strain(), whole.mean_strain());
    println!(
        "mean stretch {:.1}% with the dart, {:.1}% without; energy {:.0} and {:.0} mm²",
        100.0 * with,
        100.0 * without,
        cut.stats.energy,
        whole.stats.energy
    );
    assert!(
        with < 0.8 * without,
        "{with} with a dart, {without} without"
    );
    assert!(cut.stats.energy < 0.8 * whole.stats.energy);
}

#[test]
fn a_shallow_cap_needs_no_dart() {
    // The top of a sphere of 400 mm down to 12 degrees from the pole: flat
    // enough for any fabric.
    let (rings, sectors, radius) = (8u32, 24u32, 400.0);
    let at = |r: f64, s: f64| {
        let from_pole = 0.21 * r / f64::from(rings);
        let around = TAU * (s % f64::from(sectors)) / f64::from(sectors);
        radius
            * DVec3::new(
                from_pole.sin() * around.cos(),
                from_pole.sin() * around.sin(),
                from_pole.cos(),
            )
    };
    let sample = polar(rings, sectors, true, 0, at);
    let corners = [0.0, 8.0, 16.0].map(|s| at(f64::from(rings), s));
    let f = flatten(&sample, &corners);
    println!(
        "cap: tight {:.2}%, loose {:.2}%, rim off by {:.1e} mm, {} steps",
        100.0 * f.flat.tight,
        100.0 * f.flat.loose,
        f.rim_off(),
        f.stats.iterations
    );
    assert_eq!(f.flat.issue, None);
    assert!(f64::from(f.flat.tight) < TIGHT_NOTE);
    assert!(f.flat.tight > 0.0);
    f.check_patches();
    let [along, spare, shear] = f.weave_patches();
    println!(
        "along the threads: tight {:.2}%, loose {:.2}%, shear up to {shear:.1}°",
        100.0 * along,
        100.0 * spare
    );
    assert!(along > 0.0 && along <= f64::from(f.flat.tight) + 1e-6);
    assert!(f.rim_off() < RIM_MM);
    assert_eq!(f.measure().flipped, 0);
}

/// The top of a sphere of `radius` mm down to `from_pole` radians from the
/// pole, flattened whole.
fn cap(from_pole: f64, radius: f64) -> Run {
    let (rings, sectors) = (12u32, 32u32);
    let at = |r: f64, s: f64| {
        let down = from_pole * r / f64::from(rings);
        let around = TAU * (s % f64::from(sectors)) / f64::from(sectors);
        radius
            * DVec3::new(
                down.sin() * around.cos(),
                down.sin() * around.sin(),
                down.cos(),
            )
    };
    let sample = polar(rings, sectors, true, 0, at);
    let corners = [0.0, 8.0, 16.0, 24.0].map(|s| at(f64::from(rings), s));
    flatten(&sample, &corners)
}

#[test]
fn between_the_two_limits_a_cap_is_snug() {
    // Caps of one sphere, deeper and deeper: the fabric pulls more and
    // more, and what is said goes from nothing to the note to the warning,
    // in that order and each at its limit (M2-F06). A cap 35 degrees deep
    // is what the bust is under a bodice with its darts: a note.
    let mut before = 0.0;
    let mut said = [0u32; 3];
    for degrees in [10.0f64, 20.0, 30.0, 35.0, 40.0, 50.0, 60.0, 75.0, 90.0] {
        let f = cap(degrees.to_radians(), 150.0);
        let tight = f64::from(f.flat.tight);
        println!(
            "cap {degrees}°: tight {:.2}%, loose {:.2}%, {:?}",
            100.0 * tight,
            100.0 * f.flat.loose,
            f.flat.issue
        );
        assert!(f.rim_off() < RIM_MM, "{degrees}: {}", f.rim_off());
        assert!(tight > before, "{degrees}: {tight}");
        assert!(f64::from(f.flat.loose) < LOOSE_LIMIT, "{degrees}");
        f.check_patches();
        let level = match f.flat.issue {
            None => {
                assert!(tight <= TIGHT_NOTE, "{degrees}");
                0
            }
            Some(issue @ FlattenIssue::Snug { face, short }) => {
                assert!(tight > TIGHT_NOTE && tight <= TIGHT_LIMIT, "{degrees}");
                assert_eq!((face, short), (f.flat.tight_face, f.flat.tight));
                assert!(!issue.is_warning() && !issue.blocks_print());
                1
            }
            Some(issue @ FlattenIssue::Tight { .. }) => {
                assert!(tight > TIGHT_LIMIT, "{degrees}");
                assert!(issue.is_warning() && !issue.blocks_print());
                2
            }
            other => panic!("{degrees}: {other:?}"),
        };
        // Never back to a lower level.
        assert!(said[level + 1..].iter().all(|&n| n == 0), "{degrees}");
        said[level] += 1;
        before = tight;
    }
    // Each of the three is met.
    assert!(said.iter().all(|&n| n > 0), "{said:?}");
    let f = cap(35f64.to_radians(), 150.0);
    assert!(matches!(f.flat.issue, Some(FlattenIssue::Snug { .. })));
}

#[test]
fn a_saddle_has_fabric_to_spare_and_does_not_pull() {
    // No cut: a disk over a saddle has a rim longer than a flat disk of
    // its radius, so with a true rim the pattern is larger than the body
    // inside. Deeper and deeper: more to spare, a note at most, and never
    // a dart asked for. (Up to a slope of some 40 degrees at the rim, as
    // here. A saddle deeper than any on a body, 0.006, pulls as well, by
    // 9%: its rim is so much too long that it wrinkles the fabric along
    // it.)
    let mut before = 0.0;
    let mut noted = false;
    for bend in [0.001, 0.002, 0.003, 0.004, 0.0043] {
        let (sample, corners) = saddle(10, 24, 0, bend);
        let f = flatten(&sample, &[corners[0], corners[2], corners[3]]);
        println!(
            "saddle {bend}: tight {:.2}%, loose {:.2}%, {:?}",
            100.0 * f.flat.tight,
            100.0 * f.flat.loose,
            f.flat.issue
        );
        f.check_patches();
        assert!(f.rim_off() < RIM_MM, "{bend}: {}", f.rim_off());
        assert!(f.flat.loose > before, "{bend}: {}", f.flat.loose);
        assert!(f.flat.loose > 3.0 * f.flat.tight, "{bend}");
        match f.flat.issue {
            None => assert!(!noted, "{bend}"),
            Some(issue @ FlattenIssue::Loose { .. }) => {
                assert!(!issue.is_warning() && !issue.blocks_print());
                noted = true;
            }
            other => panic!("{bend}: {other:?}"),
        }
        before = f.flat.loose;
    }
    // The deepest has enough for a note.
    assert!(noted);
}

/// A disk of 100 mm over the saddle `z = bend (x² − y²)`, with a cut from
/// the rim `open` rings long along the x axis.
fn saddle(rings: u32, sectors: u32, open: u32, bend: f64) -> (Sample, Vec<DVec3>) {
    let at = |r: f64, s: f64| {
        let radius = 100.0 * r / f64::from(rings);
        let around = TAU * (s % f64::from(sectors)) / f64::from(sectors);
        let (x, y) = (radius * around.cos(), radius * around.sin());
        DVec3::new(x, y, bend * (x * x - y * y))
    };
    let sample = polar(rings, sectors, true, open, at);
    let corners = vec![
        at(f64::from(rings), 0.0),
        at(f64::from(rings - open), 0.0),
        at(f64::from(rings), f64::from(sectors / 3)),
        at(f64::from(rings), f64::from(2 * sectors / 3)),
    ];
    (sample, corners)
}

#[test]
fn a_dart_that_is_not_needed_stays_closed() {
    // On a plane: the cut does nothing. The lips come back side by side,
    // and the piece is the disk it was.
    let (sample, corners) = saddle(10, 24, 6, 0.0);
    let f = flatten(&sample, &corners);
    let gaps = f.gaps();
    assert_eq!(gaps.len(), 1);
    assert!(gaps[0].iter().all(|g| g.abs() < 1e-8), "{:?}", gaps[0]);
    assert!(f.measure().edge_rel < ISOMETRY_REL);
    assert_eq!(f.flat.issue, None);
    assert_eq!(f.stats.links, 6);

    // On a saddle the lips would cross: the piece wants more fabric there
    // than it has. They are held together instead, and the piece does not
    // overlap itself.
    let (sample, corners) = saddle(10, 24, 6, 0.004);
    let f = flatten(&sample, &corners);
    let gaps = f.gaps();
    println!(
        "saddle: {} of {} points of the dart tied, gaps {:?}, rim off by {:.1e} mm, tight \
         {:.1}%, loose {:.1}%, {} steps, {:?}",
        f.stats.tied,
        f.stats.links,
        gaps[0]
            .iter()
            .map(|g| (g * 1e4).round() / 1e4)
            .collect::<Vec<_>>(),
        f.rim_off(),
        100.0 * f.flat.tight,
        100.0 * f.flat.loose,
        f.stats.iterations,
        f.flat.issue
    );
    assert!(f.stats.tied > 0, "nothing tied");
    assert!(
        gaps[0].iter().all(|&g| g > -0.5 * OVERLAP_SLACK_MM),
        "{:?}",
        gaps[0]
    );
    assert!(!matches!(
        f.flat.issue,
        Some(FlattenIssue::Overlap | FlattenIssue::Flipped { .. } | FlattenIssue::EdgeOff { .. })
    ));
    assert!(f.rim_off() < RIM_TIED_MM, "{}", f.rim_off());
    assert!(f.rim_off() < RIM_TOL_MM);

    // Without the links the same cut on the same saddle would overlap: the
    // conformal map, which knows nothing of darts, crosses the lips.
    let start = {
        let mesh = with_arcs(sample.mesh(), &sample.pos, &corners);
        let mut job = FlattenJob::new();
        assert_eq!(job.start(&mesh, &sample.pos, None), Ok(()));
        Run {
            mesh,
            pos: sample.pos.clone(),
            flat: job.flat().clone(),
            stats: *job.stats(),
        }
    };
    let crossed = start.gaps()[0]
        .iter()
        .copied()
        .fold(f64::INFINITY, f64::min);
    assert!(
        crossed < -1.0,
        "the lips cross by {crossed} mm at the start"
    );
}

#[test]
fn a_dart_open_past_a_straight_angle_is_left_alone() {
    // A pointed cone, 20 degrees from its axis, cut from the rim to the
    // tip: unrolled it is a sector of 123 degrees, so the dart is open by
    // 237 (as wide as a conformal map opens a short cut on a round piece). Each lip is then behind the line of the other, as if they had
    // crossed; they have not, and nothing must hold them together.
    let (rings, sectors) = (8u32, 20u32);
    let half = 20f64.to_radians();
    let at = |r: f64, s: f64| {
        let around = TAU * (s % f64::from(sectors)) / f64::from(sectors);
        let along = 15.0 * r;
        along
            * DVec3::new(
                half.sin() * around.cos(),
                half.sin() * around.sin(),
                -half.cos(),
            )
    };
    let sample = polar(rings, sectors, true, rings, at);
    let corners = [
        at(f64::from(rings), 0.0),
        at(0.0, 0.0),
        at(f64::from(rings), 7.0),
        at(f64::from(rings), 14.0),
    ];
    let f = flatten(&sample, &corners);
    let m = f.measure();
    assert_eq!((f.stats.links, f.stats.tied), (rings, 0));
    assert!(m.edge_rel < ISOMETRY_REL, "{}", m.edge_rel);
    assert_eq!(f.flat.issue, None);
    // The mouth is as wide as the chord of the sector at 120 mm (the cone
    // is a pyramid of 20 flat sides: each is a little narrower than its
    // share of the round cone).
    let lips: Vec<u32> = (0..f.mesh.rim_arcs.len())
        .filter(|&i| f.mesh.rim_arcs[i].kind == RimKind::Dart)
        .flat_map(|i| f.mesh.arc_vertices(i).collect::<Vec<_>>())
        .collect();
    let mouth = lips
        .iter()
        .flat_map(|&a| lips.iter().map(move |&b| (a, b)))
        .map(|(a, b)| f.flat.uv[a as usize].distance(f.flat.uv[b as usize]))
        .fold(0.0, f64::max);
    let side = 2.0 * (half.sin() * (TAU / f64::from(2 * sectors)).sin()).asin();
    let unrolled = f64::from(sectors) * side;
    assert!(
        (mouth - 2.0 * 120.0 * (0.5 * unrolled).sin()).abs() < 1e-6,
        "{mouth}"
    );
}

#[test]
fn a_strip_wound_past_itself_overlaps() {
    // A strip around a cone of 60 degrees, one turn and a half: unrolled it
    // is a ring sector of 468 degrees, which lies on itself for 108. No
    // triangle is turned over and every edge keeps its length; the piece
    // cannot be cut all the same.
    let (rings, sectors) = (4u32, 60u32);
    let half = 60f64.to_radians();
    let at = |r: f64, s: f64| {
        let around = 1.5 * TAU * s / f64::from(sectors);
        let along = 150.0 + 10.0 * r;
        along
            * DVec3::new(
                half.sin() * around.cos(),
                half.sin() * around.sin(),
                -half.cos(),
            )
    };
    let sample = polar(rings, sectors, false, rings + 1, at);
    let corners = [
        at(0.0, 0.0),
        at(f64::from(rings), 0.0),
        at(0.0, f64::from(sectors)),
        at(f64::from(rings), f64::from(sectors)),
    ];
    let f = flatten(&sample, &corners);
    let m = f.measure();
    assert!(m.edge_rel < ISOMETRY_REL, "{}", m.edge_rel);
    assert_eq!(m.flipped, 0);
    assert_eq!(f.flat.issue, Some(FlattenIssue::Overlap));
    assert!(f.flat.issue.is_some_and(|issue| issue.blocks_print()));

    // One turn and a quarter of a cone of 40 degrees is a sector of 289
    // degrees: it does not.
    let half = 40f64.to_radians();
    let at = |r: f64, s: f64| {
        let around = 1.25 * TAU * s / f64::from(sectors);
        let along = 150.0 + 10.0 * r;
        along
            * DVec3::new(
                half.sin() * around.cos(),
                half.sin() * around.sin(),
                -half.cos(),
            )
    };
    let sample = polar(rings, sectors, false, rings + 1, at);
    let corners = [at(0.0, 0.0), at(f64::from(rings), f64::from(sectors))];
    let f = flatten(&sample, &corners);
    assert_eq!(f.flat.issue, None);
}

#[test]
fn slivers_change_nothing() {
    // On a plane: still the plane, to the rounding of the weights of the
    // slivers.
    let sample = with_slivers(plane(31, 9, 9), 5, 60, 1e-4, 0.3);
    let corners = grid_corners(&sample, 9, 9);
    let f = flatten(&sample, &corners);
    let m = f.measure();
    assert!(m.edge_abs < 1e-6, "{} mm", m.edge_abs);
    assert_eq!(f.flat.issue, None);
    assert!(f.rim_off() < RIM_MM);

    // On a dome with a dart: the slivers are not what is wrong with it. The
    // same dome without them has the same stretch, and neither is turned
    // over anywhere there is fabric.
    let (rings, sectors, open, radius) = (12, 24, 7, 150.0);
    let corners = dome_corners(rings, sectors, open, radius);
    let clean = flatten(&dome(rings, sectors, open, radius), &corners);
    let dirty = flatten(
        &with_slivers(dome(rings, sectors, open, radius), 9, 80, 1e-4, 0.3),
        &corners,
    );
    println!(
        "dome: tight {:.2}% clean, {:.2}% with slivers; loose {:.2}% and {:.2}%; {:?}, {:?}",
        100.0 * clean.flat.tight,
        100.0 * dirty.flat.tight,
        100.0 * clean.flat.loose,
        100.0 * dirty.flat.loose,
        clean.flat.issue,
        dirty.flat.issue
    );
    for f in [&clean, &dirty] {
        assert!(matches!(f.flat.issue, Some(FlattenIssue::Tight { .. })));
        assert!(f.rim_off() < RIM_MM);
        f.check_patches();
    }
    assert!((clean.flat.tight - dirty.flat.tight).abs() < 0.02);
    assert!((clean.flat.loose - dirty.flat.loose).abs() < 0.02);
    // A sliver has no stretch to show.
    let slivers = dirty
        .mesh
        .topo
        .triangles()
        .iter()
        .zip(&dirty.flat.sigma)
        .filter(|(t, _)| {
            let p = t.map(|v| dirty.pos[v as usize]);
            let twice = (p[1] - p[0]).cross(p[2] - p[0]).length();
            let longest = (0..3)
                .map(|k| p[k].distance(p[(k + 1) % 3]))
                .fold(0.0, f64::max);
            twice / longest < 0.05
        })
        .inspect(|(_, sigma)| assert_eq!(**sigma, [1.0, 1.0]))
        .count();
    assert!(slivers >= 100, "{slivers} slivers");
}

#[test]
fn the_same_piece_gives_the_same_bytes_however_the_steps_are_split() {
    let (rings, sectors, open, radius) = (12, 24, 7, 150.0);
    let sample = with_slivers(dome(rings, sectors, open, radius), 3, 20, 1e-4, 0.4);
    let corners = dome_corners(rings, sectors, open, radius);
    let mesh = with_arcs(sample.mesh(), &sample.pos, &corners);
    let whole = flatten(&sample, &corners);
    assert!(whole.stats.iterations > 10, "{}", whole.stats.iterations);

    // One unit per call; a few; an uneven mix. `advance(0)` in between does
    // nothing.
    let mut rng = Rng(17);
    let mut chunks: [Box<dyn FnMut() -> u32>; 3] = [
        Box::new(|| 1),
        Box::new(|| 7),
        Box::new(move || 1 + u32::try_from(rng.below(9)).expect("small")),
    ];
    for chunk in &mut chunks {
        let mut job = FlattenJob::new();
        assert_eq!(job.start(&mesh, &sample.pos, None), Ok(()));
        let mut calls = 0;
        let mut shown: Option<(Vec<u64>, u32)> = None;
        loop {
            assert!(!job.advance(0));
            let before = job.stats().iterations;
            let size = chunk();
            let done = job.advance(size);
            assert!(job.stats().iterations - before <= size);
            // What there is so far is a piece to show: finite, a point per
            // vertex, the lengths of its rim.
            assert_eq!(job.flat().uv.len(), sample.pos.len());
            assert!(job.flat().uv.iter().all(|p| p.is_finite()));
            assert_eq!(job.flat().arc_len.len(), mesh.rim_arcs.len());
            calls += 1;
            if done {
                break;
            }
            match job.stage() {
                // While the steps run: where they are, not yet checked.
                FlattenStage::Stepping => {
                    assert!(job.flat().issue.is_none() && job.flat().sigma.is_empty());
                    shown = None;
                }
                // Then the preview, checked, which stays as it is until
                // the piece has settled; a call takes one unit of the
                // settling, whatever its size.
                FlattenStage::Settling => {
                    assert_eq!(job.flat().sigma.len(), sample.tris.len());
                    let now = (bits(job.flat()), job.stats().settle_units);
                    if let Some((before, units)) = shown.replace(now.clone()) {
                        assert_eq!(before, now.0);
                        assert_eq!(units + 1, now.1);
                    }
                }
                stage => panic!("{stage:?}"),
            }
            assert!(calls < 10_000);
        }
        assert!(job.stats().settled && job.stats().settle_units > 3);
        assert_eq!(bits(job.flat()), bits(&whole.flat));
        assert_eq!(job.flat().issue, whole.flat.issue);
        assert_eq!(*job.stats(), whole.stats);
        // Done is done.
        assert!(job.advance(5));
        assert_eq!(bits(job.flat()), bits(&whole.flat));
    }

    // A job that did other pieces before: the same bytes, and the structure
    // of the matrices is that of the last piece only if the triangles are.
    let mut job = FlattenJob::new();
    let other = plane(4, 12, 9);
    let other_mesh = with_arcs(other.mesh(), &other.pos, &grid_corners(&other, 12, 9));
    for round in 0..2 {
        assert_eq!(job.start(&other_mesh, &other.pos, None), Ok(()));
        assert!(!job.stats().reused_structure);
        // Left half done the second time.
        if round == 0 {
            assert!(job.advance(u32::MAX));
        }
        assert_eq!(job.start(&mesh, &sample.pos, None), Ok(()));
        assert!(!job.stats().reused_structure);
        assert!(job.advance(u32::MAX));
        assert_eq!(bits(job.flat()), bits(&whole.flat));
        assert_eq!(job.start(&mesh, &sample.pos, None), Ok(()));
        assert!(job.stats().reused_structure);
        assert!(job.advance(u32::MAX));
        assert_eq!(bits(job.flat()), bits(&whole.flat));
    }
}

/// The energy the steps make small, computed here from the flattening:
/// per triangle its area times `(σ1 − 1)² + (σ2 − 1)²` (with `σ2` negative
/// where the triangle is turned over), per edge of the rim its spring, per
/// vertex inside a stretch of the rim its bending. For a piece with no thin
/// or small triangle and no dart held closed.
#[allow(clippy::many_single_char_names)]
fn energy(mesh: &PieceMesh, pos: &[DVec3], uv: &[DVec2]) -> f64 {
    use mou_pattern::flatten::arap::{RIM_BENDING_MM3, RIM_STIFFNESS};
    use mou_pattern::flatten::distortion::stretch;
    let (mut total, mut area) = (0.0, 0.0);
    for t in mesh.topo.triangles() {
        let p = t.map(|v| pos[v as usize]);
        let twice = (p[1] - p[0]).cross(p[2] - p[0]).length();
        let s = stretch(p, t.map(|v| uv[v as usize])).expect("a triangle with an area");
        let smaller = if s.flipped { -s.sigma[1] } else { s.sigma[1] };
        total += 0.5 * twice * ((s.sigma[0] - 1.0).powi(2) + (smaller - 1.0).powi(2));
        area += 0.5 * twice;
    }
    for (k, &from) in mesh.rim.iter().enumerate() {
        let to = mesh.rim[(k + 1) % mesh.rim.len()];
        let on_body = pos[from as usize].distance(pos[to as usize]);
        let flat = uv[from as usize].distance(uv[to as usize]);
        total += RIM_STIFFNESS * area.sqrt() / on_body * (flat - on_body).powi(2);
    }
    // The bending of the rim: at every vertex inside a stretch of it, how
    // far the two edges that meet there are from the two at rest, turned
    // as one piece to where they fit best.
    let mut fabric = vec![0.0; pos.len()];
    for t in mesh.topo.triangles() {
        for corner in 0..3 {
            let [a, b, c] = [0, 1, 2].map(|k| pos[t[(corner + k) % 3] as usize]);
            fabric[t[corner] as usize] += (b - a).angle_between(c - a);
        }
    }
    let count = mesh.rim.len();
    for arc in &mesh.rim_arcs {
        for k in arc.rim.start as usize + 1..arc.rim.end as usize {
            let [p, q, r] = [k - 1, k, (k + 1) % count].map(|k| mesh.rim[k] as usize);
            let (l1, l2) = (pos[p].distance(pos[q]), pos[q].distance(pos[r]));
            let weight =
                RIM_BENDING_MM3 * (l1 * l1 + l2 * l2) / (l1 * l1 * l2 * l2 * 0.5 * (l1 + l2));
            let turn = std::f64::consts::PI - fabric[q];
            let (a, b) = (DVec2::new(l1, 0.0), l2 * DVec2::new(turn.cos(), turn.sin()));
            let (e1, e2) = (uv[q] - uv[p], uv[r] - uv[q]);
            let fit = DVec2::new(a.dot(e1) + b.dot(e2), a.perp_dot(e1) + b.perp_dot(e2)).length();
            total += weight
                * (e1.length_squared() + e2.length_squared() + l1 * l1 + l2 * l2 - 2.0 * fit);
        }
    }
    total
}

#[test]
fn what_is_shown_never_gets_worse() {
    let (rings, sectors, open, radius) = (12, 24, 7, 150.0);
    let sample = dome(rings, sectors, open, radius);
    let mesh = with_arcs(
        sample.mesh(),
        &sample.pos,
        &dome_corners(rings, sectors, open, radius),
    );
    let mut job = FlattenJob::new();
    // As many rigid steps as it takes for them to stop by themselves: the
    // acceleration is what is looked at here.
    job.set_step_limits(Some((100, STEP_TOL_MM)));
    assert_eq!(job.start(&mesh, &sample.pos, None), Ok(()));
    // The start: the energy the job says is the energy of what it shows.
    let start = energy(&mesh, &sample.pos, &job.flat().uv);
    assert!((start - job.stats().energy_start).abs() < 1e-9 * start);
    assert_eq!(job.stats().energy, job.stats().energy_start);
    let (mut bound, mut steps) = (start, 0);
    while !job.advance(1) {
        // Once the preview is there it stays, its rim closed: the settling
        // is judged at the end.
        if job.stage() != FlattenStage::Stepping {
            continue;
        }
        steps += 1;
        // The bound never goes up, and what is shown is under it: never an
        // accelerated iterate that has not been measured yet.
        let stats = *job.stats();
        assert_eq!(stats.tied, 0);
        assert!(
            stats.energy <= bound,
            "step {steps}: {} from {bound}",
            stats.energy
        );
        bound = stats.energy;
        let shown = energy(&mesh, &sample.pos, &job.flat().uv);
        assert!(
            shown <= bound * (1.0 + 1e-9),
            "step {steps}: {shown} shown, the iterate has {bound}"
        );
    }
    // Some accelerated iterates were turned down on the way: showing them
    // would have been a step back.
    assert!(job.stats().rejected > 3 && steps > 20);
    assert!(job.stats().energy <= bound);
    assert!(job.stats().energy < 0.01 * start);
}

#[test]
fn a_warm_start_takes_fewer_steps() {
    // The same piece on a body that is a little other: wider, taller.
    let (rings, sectors, open, radius) = (12, 24, 7, 150.0);
    let sample = dome(rings, sectors, open, radius);
    let corners = dome_corners(rings, sectors, open, radius);
    let cold = flatten(&sample, &corners);
    let mut other = sample.clone();
    for p in &mut other.pos {
        *p = DVec3::new(1.03 * p.x, 1.01 * p.y, 0.98 * p.z);
    }
    let other_corners: Vec<DVec3> = corners
        .iter()
        .map(|p| DVec3::new(1.03 * p.x, 1.01 * p.y, 0.98 * p.z))
        .collect();
    let mesh = with_arcs(other.mesh(), &other.pos, &other_corners);
    let from_cold = flatten(&other, &other_corners);

    let mut job = FlattenJob::new();
    assert_eq!(job.start(&mesh, &other.pos, Some(&cold.flat.uv)), Ok(()));
    assert!(job.stats().warm);
    // What is shown at once is the old pattern, not a conformal map.
    let shown = job.flat().uv.clone();
    let off = shown
        .iter()
        .zip(&cold.flat.uv)
        .map(|(a, b)| a.distance(*b))
        .fold(0.0, f64::max);
    assert!(off < 5.0, "{off} mm from the pattern it started from");
    assert!(job.advance(u32::MAX));
    let warm = job.flat().clone();
    let stats = *job.stats();
    println!(
        "warm: {} steps (cold {}), energy {:.1} from {:.1} (cold: {:.1} from {:.1})",
        stats.iterations,
        from_cold.stats.iterations,
        stats.energy,
        stats.energy_start,
        from_cold.stats.energy,
        from_cold.stats.energy_start
    );
    assert!(stats.iterations <= from_cold.stats.iterations);
    assert!(stats.settle_units <= from_cold.stats.settle_units);
    assert!(stats.energy_start < 0.5 * from_cold.stats.energy_start);
    // The same pattern: both settle where the energy is least (before the
    // settling of M3-T13b they agreed to two parts in a hundred).
    assert!(stats.settled && from_cold.stats.settled);
    assert!((stats.energy - from_cold.stats.energy).abs() < 1e-6 * from_cold.stats.energy);
    assert!((warm.tight - from_cold.flat.tight).abs() < 1e-4);
    assert!((warm.loose - from_cold.flat.loose).abs() < 1e-4);
    let rim_off = warm
        .arc_len
        .iter()
        .map(|l| (l[1] - l[0]).abs())
        .fold(0.0, f64::max);
    assert!(rim_off < RIM_MM);

    // The same from the job that has the old pattern, without handing it
    // over; and a copy of a pattern is the pattern.
    let mut same_job = FlattenJob::new();
    let old_mesh = with_arcs(sample.mesh(), &sample.pos, &corners);
    assert_eq!(same_job.start(&old_mesh, &sample.pos, None), Ok(()));
    assert!(same_job.advance(u32::MAX));
    assert_eq!(same_job.restart(&mesh, &other.pos), Ok(()));
    assert!(same_job.stats().warm && same_job.stats().reused_structure);
    assert!(same_job.advance(u32::MAX));
    assert_eq!(bits(same_job.flat()), bits(&warm));
    let mut copy = cold.flat.clone();
    copy.clone_from(same_job.flat());
    assert_eq!(&copy, same_job.flat());
    // A job with nothing to start again from starts from the conformal map.
    let mut empty = FlattenJob::new();
    assert_eq!(empty.restart(&mesh, &other.pos), Ok(()));
    assert!(!empty.stats().warm);

    // A warm start that makes no sense is ignored: the wrong number of
    // points, a NaN, the pattern seen from the other side.
    let mut nan = cold.flat.uv.clone();
    nan[3].x = f64::NAN;
    let mirrored: Vec<DVec2> = cold.flat.uv.iter().map(|p| DVec2::new(-p.x, p.y)).collect();
    for bad in [&cold.flat.uv[1..], &nan[..], &mirrored[..], &[]] {
        let mut job = FlattenJob::new();
        assert_eq!(job.start(&mesh, &other.pos, Some(bad)), Ok(()));
        assert!(!job.stats().warm);
        assert!(job.advance(u32::MAX));
        assert_eq!(bits(job.flat()), bits(&from_cold.flat));
    }
}

/// A piece found by the property `tight_and_loose_do_not_depend_on_where_
/// the_piece_is` when it asked for a part in a thousand (M2-F06a). Moved, it
/// took 53 rigid steps and not 69: its 53rd moved it by 0.00099996 mm, a
/// hair under the tolerance, and `loose` came out 0.0011 apart. See
/// [`MOVED_TOL`].
#[test]
fn a_moved_piece_can_stop_some_steps_earlier() {
    let sample = Recipe::Bumpy {
        seed: 5_323_764_905_254_888_172,
        nx: 11,
        ny: 6,
        height: 29.330_896_251_439_395,
    }
    .build();
    let rim = sample.mesh().rim;
    let corners = |s: &Sample| [0, 1, 2, 3].map(|k| s.pos[rim[k * rim.len() / 4] as usize]);
    let here = flatten(&sample, &corners(&sample));
    let there = sample.moved(
        DVec3::new(0.0, -2.666_691_238_999_372_4, 0.0),
        DVec3::new(0.0, 0.0, -1_112.861_256_091_302_7),
    );
    let moved = flatten(&there, &corners(&there));
    println!(
        "{} and {} steps, last moves {:.2e} and {:.2e} mm; tight {} and {}, loose {} and {}",
        here.stats.iterations,
        moved.stats.iterations,
        here.stats.last_move_mm,
        moved.stats.last_move_mm,
        here.flat.tight,
        moved.flat.tight,
        here.flat.loose,
        moved.flat.loose
    );
    // The rigid steps of the two runs part somewhere (where depends on the
    // machine), and before the settling of M3-T13b that showed in the
    // third digit of what the piece says. Both settle now, in one place.
    assert!(here.stats.settled && moved.stats.settled);
    assert!((here.flat.tight - moved.flat.tight).abs() < 1e-5);
    assert!((here.flat.loose - moved.flat.loose).abs() < 1e-5);
}

#[test]
fn bad_input_is_an_error() {
    let sample = plane(1, 4, 4);
    let mesh = with_arcs(sample.mesh(), &sample.pos, &grid_corners(&sample, 4, 4));
    let mut job = FlattenJob::new();
    // A job that never started has nothing to do and nothing to show.
    assert!(job.is_done() && job.advance(3));
    assert_eq!(job.flat().uv.len(), 0);

    let failed = |job: &mut FlattenJob, mesh: &PieceMesh, pos: &[DVec3], error: FlattenError| {
        assert_eq!(job.start(mesh, pos, None), Err(error));
        assert!(job.is_done() && job.advance(3));
        let flat = job.flat();
        assert!(flat.uv.is_empty() && flat.sigma.is_empty() && flat.arc_len.is_empty());
        assert_eq!(flat.issue, None);
    };

    failed(&mut job, &PieceMesh::new(), &[], FlattenError::Empty);
    failed(&mut job, &mesh, &sample.pos[1..], FlattenError::Mismatch);
    let mut nan = sample.pos.clone();
    nan[7].y = f64::NAN;
    failed(&mut job, &mesh, &nan, FlattenError::NonFinite);
    let mut far = sample.pos.clone();
    far[7].y = f64::INFINITY;
    failed(&mut job, &mesh, &far, FlattenError::NonFinite);
    let point = vec![DVec3::splat(3.0); sample.pos.len()];
    failed(&mut job, &mesh, &point, FlattenError::Degenerate);

    // A rim that names a vertex that is not there; a rim arc beyond the
    // rim; one with no edges; a rim that is not the boundary.
    let mut broken = mesh.clone();
    broken.rim[2] = 10_000;
    failed(&mut job, &broken, &sample.pos, FlattenError::Mismatch);
    let mut broken = mesh.clone();
    broken.rim_arcs[1].rim.end = 10_000;
    failed(&mut job, &broken, &sample.pos, FlattenError::Mismatch);
    let mut broken = mesh.clone();
    broken.rim_arcs[1].rim.end = broken.rim_arcs[1].rim.start;
    failed(&mut job, &broken, &sample.pos, FlattenError::Mismatch);
    let mut broken = mesh.clone();
    broken.rim.swap(1, 5);
    failed(&mut job, &broken, &sample.pos, FlattenError::Mismatch);

    // After all that the job still works.
    assert_eq!(job.start(&mesh, &sample.pos, None), Ok(()));
    assert!(job.advance(u32::MAX));
    assert_eq!(job.flat().issue, None);

    // A piece all in a line has no area.
    let line: Vec<DVec3> = sample
        .pos
        .iter()
        .map(|p| DVec3::new(p.x, 0.0, 0.0))
        .collect();
    assert!(job.start(&mesh, &line, None).is_err());
    assert_eq!(job.flat().uv.len(), 0);
}

/// What the parts of a flattening cost, on the piece of the benchmark
/// `pattern/flatten_5k`: half a sphere of 5,000 triangles with a dart and
/// slivers. Run in release:
/// `cargo test -p mou-pattern --release --test flatten_props -- --ignored --nocapture timings`.
#[test]
#[ignore = "prints timings"]
fn timings() {
    use std::time::Instant;
    let (rings, sectors, open, radius) = (37, 64, 18, 200.0);
    let sample = with_slivers(dome(rings, sectors, open, radius), 1, 164, 1e-4, 0.5);
    let mesh = with_arcs(
        sample.mesh(),
        &sample.pos,
        &dome_corners(rings, sectors, open, radius),
    );
    assert_eq!(mesh.topo.face_count(), 5000);
    let mut job = FlattenJob::new();
    let (mut start, mut steps, mut last, mut warm) = (f64::MAX, f64::MAX, f64::MAX, f64::MAX);
    let mut count = 0;
    for _ in 0..20 {
        job.workspace().forget();
        let clock = Instant::now();
        assert_eq!(job.start(&mesh, &sample.pos, None), Ok(()));
        start = start.min(clock.elapsed().as_secs_f64());
        // Every unit but the last, one call each.
        let clock = Instant::now();
        count = 0;
        while job.stats().last_move_mm > 1e-3 || count == 0 {
            if count + 1 >= MAX_ITERATIONS {
                break;
            }
            assert!(!job.advance(1));
            count += 1;
        }
        steps = steps.min(clock.elapsed().as_secs_f64() / f64::from(count));
        let clock = Instant::now();
        while !job.advance(1) {}
        last = last.min(clock.elapsed().as_secs_f64());
        // The same triangles again: nothing to analyse.
        let clock = Instant::now();
        assert_eq!(job.start(&mesh, &sample.pos, None), Ok(()));
        warm = warm.min(clock.elapsed().as_secs_f64());
        assert!(job.stats().reused_structure);
    }
    println!(
        "5,000 triangles: start {:.2} ms ({:.2} ms with the structure there), {count} steps of \
         {:.0} µs each with what is shown after each, last units {:.2} ms; {:?}",
        1e3 * start,
        1e3 * warm,
        1e6 * steps,
        1e3 * last,
        job.stats()
    );
}

proptest! {
    #[test]
    fn developable_pieces_keep_their_lengths(recipe in developable(), (turn, shift) in motion()) {
        let sample = recipe.build().moved(turn, shift);
        let rim = sample.mesh().rim;
        let corners = [0, 1, 2].map(|k| sample.pos[rim[k * rim.len() / 3] as usize]);
        let f = flatten(&sample, &corners);
        let m = f.measure();
        prop_assert!(m.edge_rel < 1e-6, "edges off by {}", m.edge_rel);
        prop_assert_eq!(m.flipped, 0);
        prop_assert!(f.rim_off() < RIM_MM, "rim off by {}", f.rim_off());
        // Unrolled, a piece can lie on itself (a tube patch that turns far
        // enough does not, a cone wound tight could): nothing else can be
        // wrong with it.
        prop_assert!(matches!(f.flat.issue, None | Some(FlattenIssue::Overlap)));
    }

    #[test]
    fn bumpy_pieces_keep_their_rim_and_never_get_worse(recipe in bumpy(), chunk in 1..9u32) {
        let sample = recipe.build();
        let rim = sample.mesh().rim;
        let corners = [0, 1, 2, 3].map(|k| sample.pos[rim[k * rim.len() / 4] as usize]);
        let f = flatten(&sample, &corners);
        // Finite (checked by `flatten`), and no worse than the conformal
        // map it started from, in the energy it makes small.
        prop_assert!(f.stats.energy.is_finite() && f.stats.energy_start.is_finite());
        prop_assert!(
            f.stats.energy <= f.stats.energy_start,
            "energy {} from {}", f.stats.energy, f.stats.energy_start
        );
        // The rim is true, or the piece says it is not.
        if !matches!(f.flat.issue, Some(FlattenIssue::EdgeOff { .. })) {
            prop_assert!(f.rim_off() <= RIM_TOL_MM, "rim off by {}", f.rim_off());
        }
        // The numbers of the piece are those of its faces: the mean over
        // the worst patch, no more than the worst face.
        f.check_patches();
        let most = |value: fn(&[f32; 2]) -> f32| f.flat.sigma.iter().map(value).fold(0.0, f32::max);
        prop_assert!(f.flat.tight <= most(|s| 1.0 - s[1]) + 1e-6);
        prop_assert!(f.flat.loose <= most(|s| s[0] - 1.0) + 1e-6);
        // Asked of the weave, the piece pulls and has to spare no more
        // than asked of the sheet (the factors are kept as `f32`).
        let [along, spare, _] = f.weave_patches();
        prop_assert!(along <= f64::from(f.flat.tight) + 1e-5, "{along} {}", f.flat.tight);
        prop_assert!(spare <= f64::from(f.flat.loose) + 1e-5, "{spare} {}", f.flat.loose);
        // The same bytes again, the steps split otherwise.
        let mut job = FlattenJob::new();
        prop_assert_eq!(job.start(&f.mesh, &sample.pos, None), Ok(()));
        while !job.advance(chunk) {}
        prop_assert_eq!(bits(job.flat()), bits(&f.flat));
        prop_assert_eq!(job.flat().issue, f.flat.issue);
    }

    #[test]
    fn the_pattern_does_not_depend_on_where_the_piece_is(
        recipe in developable(),
        (turn, shift) in motion(),
        about_up in -3.0..3.0f64,
    ) {
        let sample = recipe.build();
        let rim = sample.mesh().rim;
        let corners = |s: &Sample| [0, 1, 2].map(|k| s.pos[rim[k * rim.len() / 3] as usize]);
        let here = flatten(&sample, &corners(&sample));
        // Anywhere: the same lengths and the same stretch.
        let there = sample.moved(turn, shift);
        let moved = flatten(&there, &corners(&there));
        for (a, b) in here.flat.arc_len.iter().zip(&moved.flat.arc_len) {
            prop_assert!((a[0] - b[0]).abs() < 1e-9 * a[0].max(1.0));
            prop_assert!((a[1] - b[1]).abs() < 1e-6 * a[1].max(1.0));
        }
        for (a, b) in here.flat.sigma.iter().zip(&moved.flat.sigma) {
            prop_assert!((a[0] - b[0]).abs() < 1e-4 && (a[1] - b[1]).abs() < 1e-4);
        }
        prop_assert!((here.flat.tight - moved.flat.tight).abs() < 1e-4);
        prop_assert!((here.flat.loose - moved.flat.loose).abs() < 1e-4);
        // Turned about the vertical and shifted: the same pattern, point
        // for point, if the piece has an up at all.
        let there = sample.moved(DVec3::new(0.0, about_up, 0.0), shift);
        let turned = flatten(&there, &corners(&there));
        prop_assert_eq!(here.stats.grain_axis == 0, turned.stats.grain_axis == 0);
        if here.stats.grain_axis == 0 {
            let size = here.flat.uv.iter().map(|p| p.length()).fold(1.0, f64::max);
            let off = here.flat.uv.iter().zip(&turned.flat.uv)
                .map(|(a, b)| a.distance(*b)).fold(0.0, f64::max);
            prop_assert!(off < 1e-6 * size, "{} mm apart, size {}", off, size);
        }
    }

    #[test]
    fn tight_and_loose_do_not_depend_on_where_the_piece_is(
        recipe in bumpy(),
        (turn, shift) in motion(),
    ) {
        let sample = recipe.build();
        let rim = sample.mesh().rim;
        let corners = |s: &Sample| [0, 1, 2, 3].map(|k| s.pos[rim[k * rim.len() / 4] as usize]);
        let here = flatten(&sample, &corners(&sample));
        let there = sample.moved(turn, shift);
        let moved = flatten(&there, &corners(&there));
        moved.check_patches();
        // Both settle, in one place: see `MOVED_TOL`.
        prop_assert!(here.stats.settled && moved.stats.settled);
        let tolerance = MOVED_TOL;
        prop_assert!(
            (here.flat.tight - moved.flat.tight).abs() < tolerance,
            "tight {} and {}, {} and {} steps",
            here.flat.tight, moved.flat.tight, here.stats.iterations, moved.stats.iterations
        );
        prop_assert!(
            (here.flat.loose - moved.flat.loose).abs() < tolerance,
            "loose {} and {}, {} and {} steps",
            here.flat.loose, moved.flat.loose, here.stats.iterations, moved.stats.iterations
        );
    }

    #[test]
    fn any_positions_give_a_pattern_or_an_error(
        seed in any::<u64>(),
        nx in 2..7u32,
        ny in 2..7u32,
        scale in prop::sample::select(vec![1e-12, 1e-3, 1.0, 1e3, 1e12, 1e150]),
        squash in prop::sample::select(vec![0.0, 1e-9, 1.0]),
    ) {
        // Positions at random: triangles of any shape, folded any way,
        // of any size.
        let sample = grid(nx, ny, |i, j| noise(seed, f64::from(i), f64::from(j)) > 0.0, |i, j| {
            scale * DVec3::new(
                noise(seed ^ 1, i, j),
                squash * noise(seed ^ 2, i, j),
                squash * noise(seed ^ 3, i, j),
            )
        });
        let mesh = with_arcs(sample.mesh(), &sample.pos, &grid_corners(&sample, nx, ny));
        let mut job = FlattenJob::new();
        match job.start(&mesh, &sample.pos, None) {
            Ok(()) => {
                let mut calls = 0;
                while !job.advance(3) {
                    calls += 1;
                    prop_assert!(calls <= MAX_ITERATIONS + SETTLE_MAX_UNITS + 1);
                }
                prop_assert!(job.flat().uv.iter().all(|p| p.is_finite()));
                prop_assert_eq!(job.flat().uv.len(), sample.pos.len());
            }
            Err(_) => prop_assert!(job.flat().uv.is_empty() && job.is_done()),
        }
    }
}
