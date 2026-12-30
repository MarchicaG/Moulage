//! The distance field of a closed surface (M4-T14): against shapes with known distances,
//! against the two slow judges of `sdf_common` (the distance over every triangle, the
//! winding number by solid angles or by exact containment), and on surfaces that are not
//! the border of a solid: parts that overlap, touch, are turned inside out, are open, have
//! triangles without area or vertices that are not numbers.

// Exact comparisons are the point; a, b, c, p, q, i, j, k are the usual names; the casts
// are between counts, indices and millimetres far inside their ranges.
#![allow(
    clippy::float_cmp,
    clippy::many_single_char_names,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss
)]

mod sdf_common;

use glam::{DVec3, Vec3, Vec3A};
use mou_sim::cpu::Collider;
use mou_sim::sdf::{
    BAND_CELLS, BAND_MM, HALF_STEP, MAX_DIM, MAX_NODES, QUANT_MM, STEP_MM, SdfBuilder, SdfGrid,
    SdfStats, TRUSTED_MM, UNIT_WORK, f32_to_half, half_to_f32,
};
use proptest::prelude::*;
use robust::{Coord3D, orient3d};
use sdf_common::{Rng, Shape, cuboid, distance, sphere, tetrahedron, winding};

// ---------------------------------------------------------------------------
// Tolerances, mm. Each says what it allows.
// ---------------------------------------------------------------------------

/// A node against the distance in `f64`: half a quantum of the build, half a step of a half
/// float at the end of the band (2⁻⁷ mm between 16 and 32), the `f32` of the distance.
const NODE_MM: f64 = 0.5 * QUANT_MM as f64 + 0.5 / 64.0 + 1e-3;

/// Two nodes a step apart differ by a step at most (a distance is 1-Lipschitz, and its sign
/// changes only on the surface), plus two of [`NODE_MM`].
const LIPSCHITZ_MM: f32 = STEP_MM + 0.02;

/// Between the nodes, on a sphere of 100 mm, against the distance from its mesh. The
/// trilinear blend of a field with second derivatives of 1/ρ along two axes is off by
/// `STEP² / 8 · 2 / ρ` at most: 0.1 mm at 86 mm from the centre. And the mesh has sides:
/// inside, the distance from it has a crease on the plane that halves each (the faces turn
/// by 4 degrees, the slope jumps by 0.07), which a blend rounds by a quarter of a step
/// times the jump, 0.1 mm. Measured: 0.165.
const SPHERE_BETWEEN_MM: f64 = 0.25;

/// How far from a node that is on a face the field may find the nearest point of the face,
/// in units of `f32::EPSILON · L⁵ / (2A)²` = `f32::EPSILON · L · (L / h)²`, for a face of
/// longest side `L`, area `A` and height `h` on that side ([`foot_slip`]).
///
/// The field finds the foot of a node on a face through its barycentric coordinates in
/// `f32` (Ericson 5.1.5): each is a difference of two products of four lengths, some `L⁴`
/// and rounded by `f32::EPSILON` of that, over the square of twice the area. The foot is on
/// the plane, off the node along the face by some units; and a node on the face holds that
/// as its distance, where one off the plane sees only its square. Hundred-thousandths of a
/// millimetre on a face as high as long, less than half a quantum of the build: zero. On
/// a long thin face, quanta ([`a_node_on_a_long_thin_face`]).
///
/// Measured, on the faces of heaps as these (2026-12-06): 0.95 units at most on 129
/// million nodes on faces on the lattice, 1.32 on 800 million points on faces off it, both
/// on faces as high as long; 0.32 on faces three times as long as high or more, the only
/// ones where it is half a quantum (1 node in 28,000, 0.1 mm the farthest, on a face of
/// 97 mm that is 0.26 mm high). Never on a corner or a side, on 281 million nodes: there
/// the foot is found from one or two lengths.
const FOOT_ROUNDING: f64 = 2.0;

/// The lattices the shapes on the lattice are tried on: whole steps, the one of the
/// product, half steps everywhere.
const LATTICES: [[bool; 3]; 3] = [[false; 3], HALF_STEP, [true; 3]];

fn build(shape: &Shape) -> (SdfGrid, SdfStats) {
    build_on(shape, HALF_STEP)
}

fn build_on(shape: &Shape, half: [bool; 3]) -> (SdfGrid, SdfStats) {
    let mut builder = SdfBuilder::with_half_steps(half);
    builder.start(&shape.pos, &shape.tris);
    assert!(builder.advance(&shape.pos, &shape.tris, u32::MAX));
    let stats = *builder.stats();
    let mut grid = SdfGrid::new();
    assert!(builder.take(&mut grid));
    (grid, stats)
}

fn nodes(grid: &SdfGrid) -> impl Iterator<Item = (u32, u32, u32)> + use<> {
    let [nx, ny, nz] = grid.dims();
    (0..nz).flat_map(move |k| (0..ny).flat_map(move |j| (0..nx).map(move |i| (i, j, k))))
}

/// What every grid must be: no NaN, nothing beyond the band, the nodes on the faces of the
/// box far outside, neighbours a step apart at most.
fn check_grid(grid: &SdfGrid) {
    let [nx, ny, nz] = grid.dims();
    assert_eq!(grid.len(), nx as usize * ny as usize * nz as usize);
    assert_eq!(grid.bytes().len(), 2 * grid.len());
    for &bits in grid.texels() {
        let v = half_to_f32(bits);
        assert!(v.abs() <= BAND_MM, "{v}");
        assert!(bits != 0x8000, "a node on the surface is +0");
    }
    for (i, j, k) in nodes(grid) {
        let v = grid.node(i, j, k);
        let edge = i == 0 || j == 0 || k == 0 || i + 1 == nx || j + 1 == ny || k + 1 == nz;
        if edge && nx > 1 {
            assert_eq!(v, BAND_MM, "node {i} {j} {k} on the box");
        }
        for (a, b, c) in [(i + 1, j, k), (i, j + 1, k), (i, j, k + 1)] {
            if a < nx && b < ny && c < nz {
                let w = grid.node(a, b, c);
                assert!(
                    (v - w).abs() <= LIPSCHITZ_MM,
                    "{v} at {i} {j} {k}, {w} at {a} {b} {c}"
                );
            }
        }
    }
}

/// Every node against the slow judges: the distance over every triangle, with the sign of
/// `inside`, cut at the band.
fn check_nodes(grid: &SdfGrid, shape: &Shape, inside: impl Fn(DVec3) -> bool) {
    for (i, j, k) in nodes(grid) {
        let p = grid.node_position(i, j, k).as_dvec3();
        let d = distance(&shape.pos, &shape.tris, p).min(f64::from(BAND_MM));
        let v = f64::from(grid.node(i, j, k));
        assert!(
            (v.abs() - d).abs() <= NODE_MM,
            "node {i} {j} {k} at {p}: {v}, distance {d}"
        );
        if d > NODE_MM {
            assert_eq!(v < 0.0, inside(p), "node {i} {j} {k} at {p}: {v}");
        }
    }
}

#[test]
fn the_shapes_face_outwards() {
    let ball = sphere(Vec3A::new(3.0, -2.0, 7.0), 50.0, 2);
    let boxed = cuboid(Vec3A::splat(-10.0), Vec3A::new(20.0, 30.0, 40.0));
    let tetra = tetrahedron([Vec3A::ZERO, Vec3A::X, Vec3A::Y, Vec3A::Z].map(|p| p * 30.0))
        .expect("a volume");
    let other = tetrahedron([Vec3A::ZERO, Vec3A::Y, Vec3A::X, Vec3A::Z].map(|p| p * 30.0))
        .expect("a volume");
    for (shape, within) in [
        (&ball, DVec3::new(3.0, -2.0, 7.0)),
        (&boxed, DVec3::new(1.0, 2.0, 3.0)),
        (&tetra, DVec3::splat(5.0)),
        (&other, DVec3::splat(5.0)),
    ] {
        assert!((winding(&shape.pos, &shape.tris, within) - 1.0).abs() < 1e-9);
        assert!(winding(&shape.pos, &shape.tris, DVec3::splat(500.0)).abs() < 1e-9);
    }
}

#[test]
fn a_sphere() {
    let centre = Vec3A::new(13.7, -41.2, 5.9);
    let radius = 100.0_f32;
    let shape = sphere(centre, radius, 4);
    let (grid, stats) = build(&shape);
    check_grid(&grid);
    check_nodes(&grid, &shape, |p| winding(&shape.pos, &shape.tris, p) > 0.5);
    assert_eq!(
        (stats.open_rows, stats.overlap_nodes, stats.inverted_nodes),
        (0, 0, 0)
    );
    assert_eq!(stats.skipped_triangles, 0);
    assert!(!stats.clipped);
    // The box: the sphere and the band, on the lattice.
    let [nx, ny, nz] = grid.dims();
    let off = Vec3::from(HALF_STEP.map(|h| if h { 0.5 * STEP_MM } else { 0.0 }));
    for (axis, n) in [nx, ny, nz].into_iter().enumerate() {
        let c = centre[axis] - off[axis];
        let first = ((c - radius) / STEP_MM).floor() as i64 - i64::from(BAND_CELLS);
        let last = ((c + radius) / STEP_MM).ceil() as i64 + i64::from(BAND_CELLS);
        // The mesh is inside the sphere by a fraction of a millimetre: a node less at most.
        assert!((last - first + 1 - i64::from(n)).abs() <= 2, "{n} nodes");
        // The first node is at or before the band of the mesh, less than a step before.
        let before = centre[axis] - radius - BAND_MM - grid.origin()[axis];
        assert!((-0.3..STEP_MM).contains(&before), "{before}");
    }
    assert_eq!((grid.origin() - off) % STEP_MM, Vec3::ZERO);
    assert_eq!(off, Vec3::new(3.0, 0.0, 0.0));

    // Between the nodes, within the trusted band: the distance from the mesh, and a slope
    // that is the direction from the centre with length one.
    let mut rng = Rng(7);
    let (mut worst, mut worst_slope, mut worst_turn) = (0.0_f64, 0.0_f32, 0.0_f32);
    for _ in 0..10_000 {
        let dir = loop {
            let v = Vec3::new(
                rng.between(-1.0, 1.0) as f32,
                rng.between(-1.0, 1.0) as f32,
                rng.between(-1.0, 1.0) as f32,
            );
            if (0.1..1.0).contains(&v.length()) {
                break v.normalize();
            }
        };
        let off = rng.between(f64::from(-TRUSTED_MM), f64::from(TRUSTED_MM)) as f32;
        let p = Vec3::from(centre) + dir * (radius + off);
        let (value, slope) = grid.sample_slope(p);
        let d = distance(&shape.pos, &shape.tris, p.as_dvec3());
        let signed = if winding(&shape.pos, &shape.tris, p.as_dvec3()) > 0.5 {
            -d
        } else {
            d
        };
        worst = worst.max((f64::from(value) - signed).abs());
        worst_slope = worst_slope.max((slope.length() - 1.0).abs());
        worst_turn = worst_turn.max(slope.normalize().angle_between(dir));
        let (collide, unit) = Collider::sample(&grid, p);
        assert_eq!(collide, value);
        assert!((unit.length() - 1.0).abs() < 1e-5);
    }
    println!(
        "sphere of {radius} mm: worst between the nodes {worst:.4} mm, slope off one by \
         {worst_slope:.4}, off the radius by {:.2} degrees",
        worst_turn.to_degrees()
    );
    assert!(worst <= SPHERE_BETWEEN_MM, "{worst}");
    assert!(worst_slope <= 0.05, "{worst_slope}");
    assert!(worst_turn.to_degrees() <= 3.0, "{worst_turn}");
}

/// Boxes with faces, sides and corners exactly on the planes, the lines and the nodes of
/// the lattice: every row goes exactly through sides and corners, and through the diagonals
/// the faces are cut along.
#[test]
fn boxes_on_the_lattice() {
    let boxes = [
        ([0.0, 0.0, 0.0], [60.0, 60.0, 60.0]),
        ([-18.0, 6.0, -36.0], [30.0, 12.0, 6.0]),
        ([-3.0, -3.0, -3.0], [3.0, 3.0, 3.0]),
        ([-9.0, 3.0, -15.0], [15.0, 21.0, 3.0]),
        ([0.0, -6.5, 0.25], [6.0, 12.0, 6.25]),
    ];
    for ((min, max), half) in boxes
        .into_iter()
        .flat_map(|b| LATTICES.map(|half| (b, half)))
    {
        let (min, max) = (Vec3A::from(min), Vec3A::from(max));
        let shape = cuboid(min, max);
        for shape in [shape.clone(), shape.inverted()] {
            let flipped = winding(&shape.pos, &shape.tris, ((min + max) * 0.5).as_dvec3()) < 0.0;
            let (grid, stats) = build_on(&shape, half);
            check_grid(&grid);
            assert_eq!(stats.open_rows, 0);
            let (lo, hi) = (min.as_dvec3(), max.as_dvec3());
            check_nodes(&grid, &shape, |p| {
                !flipped && p.cmpgt(lo).all() && p.cmplt(hi).all()
            });
            assert_eq!(stats.inverted_nodes > 0, flipped && stats.inside_nodes == 0);
            // A node on the box is zero.
            for (i, j, k) in nodes(&grid) {
                let p = grid.node_position(i, j, k).as_dvec3();
                let on = p.cmpge(lo).all()
                    && p.cmple(hi).all()
                    && !(p.cmpgt(lo).all() && p.cmplt(hi).all());
                if on {
                    assert_eq!(grid.node(i, j, k).to_bits(), 0, "node at {p}");
                }
            }
        }
    }
}

/// An octahedron with its corners on nodes: rows through corners where four faces meet,
/// faces that lean on every axis.
#[test]
fn an_octahedron_on_the_lattice() {
    let r = 36.0_f32;
    let pos: Vec<Vec3A> = [
        [r, 0.0, 0.0],
        [-r, 0.0, 0.0],
        [0.0, r, 0.0],
        [0.0, -r, 0.0],
        [0.0, 0.0, r],
        [0.0, 0.0, -r],
    ]
    .map(Vec3A::from)
    .to_vec();
    let tris = vec![
        [0, 2, 4],
        [2, 1, 4],
        [1, 3, 4],
        [3, 0, 4],
        [2, 0, 5],
        [1, 2, 5],
        [3, 1, 5],
        [0, 3, 5],
    ];
    let shape = Shape { pos, tris };
    assert!((winding(&shape.pos, &shape.tris, DVec3::ZERO) - 1.0).abs() < 1e-9);
    for half in LATTICES {
        // On every lattice the corners are on nodes.
        let by = Vec3A::from(half.map(|h| if h { 0.5 * STEP_MM } else { 0.0 }));
        let shape = shape.clone().moved(by);
        let (grid, stats) = build_on(&shape, half);
        check_grid(&grid);
        assert_eq!(stats.open_rows, 0);
        check_nodes(&grid, &shape, |p| {
            (p - by.as_dvec3()).abs().element_sum() < f64::from(r)
        });
    }
}

/// Two balls that overlap, as two parts of a body pressed into each other: inside is the
/// union, and the overlap is counted.
#[test]
fn parts_that_overlap_are_one_solid() {
    let (a, b) = (Vec3A::new(-20.0, 1.0, 2.0), Vec3A::new(25.0, -3.0, 0.5));
    let mut shape = sphere(a, 40.0, 3);
    shape.push(&sphere(b, 35.0, 3));
    let (grid, stats) = build(&shape);
    check_grid(&grid);
    assert_eq!((stats.open_rows, stats.inverted_nodes), (0, 0));
    assert!(stats.overlap_nodes > 100, "{}", stats.overlap_nodes);
    let mut twice = 0;
    for (i, j, k) in nodes(&grid) {
        let p = grid.node_position(i, j, k).as_dvec3();
        let w = winding(&shape.pos, &shape.tris, p).round();
        let d = distance(&shape.pos, &shape.tris, p);
        if d > NODE_MM {
            assert_eq!(
                grid.node(i, j, k) < 0.0,
                w >= 1.0,
                "node at {p}: winding {w}"
            );
            twice += u32::from(w >= 2.0);
        }
    }
    assert!(stats.overlap_nodes.abs_diff(twice) <= 4);

    // From outside the field is the distance from the union: on the far side of each ball
    // it is the distance from that ball, as if the other were not there.
    for (centre, radius, away) in [(a, 40.0, -Vec3::X), (b, 35.0, Vec3::X)] {
        let p = Vec3::from(centre) + away * (radius + 5.0);
        let (value, slope) = grid.sample_slope(p);
        assert!((value - 5.0).abs() < 0.3, "{value}");
        assert!(slope.dot(away) > 0.97);
    }
}

/// Two boxes that share a face, and two that leave a slit thinner than a step between them:
/// the wall they share is inside (zero at most), the slit is outside where a node falls in
/// it, and nowhere is there a jump.
#[test]
fn parts_that_touch() {
    // The shared face on a plane of nodes (x = 15), half way between two, and anywhere.
    for x in [15.0_f32, 12.0, 14.5] {
        let mut shape = cuboid(Vec3A::new(-40.0, -30.0, -30.0), Vec3A::new(x, 30.0, 30.0));
        shape.push(&cuboid(
            Vec3A::new(x, -30.0, -30.0),
            Vec3A::new(50.0, 30.0, 30.0),
        ));
        let (grid, stats) = build(&shape);
        check_grid(&grid);
        assert_eq!(
            (stats.open_rows, stats.inverted_nodes, stats.overlap_nodes),
            (0, 0, 0)
        );
        for (i, j, k) in nodes(&grid) {
            let p = grid.node_position(i, j, k);
            if p.y.abs() < 30.0 && p.z.abs() < 30.0 && p.x > -40.0 && p.x < 50.0 {
                assert!(grid.node(i, j, k) <= 0.0, "node at {p} is inside");
            }
        }
        // On the wall, between the nodes: never outside.
        for step in 0..200 {
            let t = step as f32 / 199.0;
            let p = Vec3::new(x, -25.0 + 50.0 * t, 25.0 - 50.0 * t * t);
            assert!(grid.sample_slope(p).0 <= 0.0, "{p}");
        }
    }

    // A slit of 2 mm round the plane x = 0. With a plane of nodes on it, they are in the
    // slit and it is open; with the plane half way between two (the lattice of the
    // product) no node is, and the slit is closed: the price of a slope that does not turn
    // over on the plane of symmetry.
    let mut shape = cuboid(
        Vec3A::new(-40.0, -30.0, -30.0),
        Vec3A::new(-1.0, 30.0, 30.0),
    );
    shape.push(&cuboid(
        Vec3A::new(1.0, -30.0, -30.0),
        Vec3A::new(50.0, 30.0, 30.0),
    ));
    let (grid, stats) = build_on(&shape, [false; 3]);
    check_grid(&grid);
    assert_eq!(stats.open_rows, 0);
    for (i, j, k) in nodes(&grid) {
        let p = grid.node_position(i, j, k);
        if p.x == 0.0 && p.y.abs() < 30.0 && p.z.abs() < 30.0 {
            assert!((grid.node(i, j, k) - 1.0).abs() < 0.01, "node at {p}");
        }
    }
    assert!((grid.sample_slope(Vec3::new(0.0, 4.0, 5.0)).0 - 1.0).abs() < 0.01);
    let (left, right) = (
        grid.sample_slope(Vec3::new(-0.1, 4.0, 5.0)).1,
        grid.sample_slope(Vec3::new(0.1, 4.0, 5.0)).1,
    );
    assert!(
        left.x > 0.3 && right.x < -0.3,
        "the slope turns over: {left} {right}"
    );

    let (grid, stats) = build(&shape);
    check_grid(&grid);
    assert_eq!(stats.open_rows, 0);
    for x in [-2.9_f32, -1.0, 0.0, 0.7, 2.9] {
        let (value, slope) = grid.sample_slope(Vec3::new(x, 4.0, 5.0));
        assert!((value + 2.0).abs() < 0.01, "{value} at {x}");
        assert!(slope.length() < 1e-3, "{slope} at {x}");
    }
}

/// A ball inside out: the skin winds round its inside backwards, which is not inside.
#[test]
fn a_part_inside_out_is_outside() {
    let shape = sphere(Vec3A::new(1.0, 2.0, 3.0), 30.0, 2).inverted();
    let (grid, stats) = build(&shape);
    check_grid(&grid);
    assert_eq!((stats.open_rows, stats.inside_nodes), (0, 0));
    assert!(stats.inverted_nodes > 100);
    assert!(grid.texels().iter().all(|&t| half_to_f32(t) >= 0.0));
}

/// A box without its lid: the rows through the hole do not close, and the grid says so.
#[test]
fn an_open_surface_is_told() {
    let mut shape = cuboid(Vec3A::splat(-20.0), Vec3A::splat(20.0));
    // The two triangles of the face at +x.
    shape.tris.drain(2..4);
    let (grid, stats) = build(&shape);
    assert!(stats.open_rows > 0);
    for &bits in grid.texels() {
        assert!(half_to_f32(bits).abs() <= BAND_MM);
    }
}

/// Triangles without area, vertices that are not numbers or not there, nothing at all: no
/// panic, no NaN, a grid that says what it left out.
#[test]
fn bad_data() {
    let (grid, stats) = build(&Shape::default());
    assert_eq!(grid.dims(), [1, 1, 1]);
    assert_eq!(grid.node(0, 0, 0), BAND_MM);
    assert_eq!(
        grid.sample_slope(Vec3::new(1.0, 2.0, 3.0)),
        (BAND_MM, Vec3::ZERO)
    );
    assert_eq!(stats.band_nodes, 0);
    assert_eq!(
        SdfGrid::new().sample_slope(Vec3::ZERO),
        (BAND_MM, Vec3::ZERO)
    );
    assert_eq!(
        Collider::sample(&SdfGrid::new(), Vec3::ZERO),
        (BAND_MM, Vec3::Y)
    );

    // A needle, a point three times over, a triangle folded on a line: sides and points.
    let flat = Shape {
        pos: vec![
            Vec3A::new(0.0, 0.0, 0.0),
            Vec3A::new(30.0, 0.0, 0.0),
            Vec3A::new(60.0, 0.0, 0.0),
            Vec3A::new(7.0, 40.0, 9.0),
        ],
        tris: vec![[0, 1, 2], [3, 3, 3], [0, 2, 0], [1, 1, 2]],
    };
    let (grid, stats) = build(&flat);
    check_grid(&grid);
    assert_eq!(stats.skipped_triangles, 0);
    assert_eq!(stats.inside_nodes, 0);
    check_nodes(&grid, &flat, |_| false);

    // A ball with a vertex that is not a number, one a light year away, and a triangle that
    // names a vertex that is not there: left out, and the surface is open.
    let good = sphere(Vec3A::ZERO, 30.0, 2);
    for bad in [f32::NAN, f32::INFINITY, 1.0e30, -2.0e6] {
        let mut shape = good.clone();
        // Vertex 9 is the one farthest along +x: the rows through its faces lose a crossing.
        shape.pos[9].y = bad;
        let (grid, stats) = build(&shape);
        assert!(stats.skipped_triangles >= 5, "{bad}");
        assert!(stats.open_rows > 0, "{bad}");
        assert!(
            grid.dims().iter().all(|&n| n < 40),
            "{bad}: {:?}",
            grid.dims()
        );
        for &bits in grid.texels() {
            assert!(half_to_f32(bits).abs() <= BAND_MM, "{bad}");
        }
    }
    let mut shape = good.clone();
    shape.tris.push([0, 1, 9999]);
    let (_, stats) = build(&shape);
    assert_eq!((stats.skipped_triangles, stats.open_rows), (1, 0));

    // A point that is not a number is far outside.
    let (grid, _) = build(&good);
    assert_eq!(
        grid.sample_slope(Vec3::new(f32::NAN, 0.0, 0.0)),
        (BAND_MM, Vec3::ZERO)
    );
}

/// A surface larger than the largest grid: the grid holds its middle and says so.
#[test]
fn a_surface_too_large_is_clipped() {
    let shape = cuboid(
        Vec3A::new(-4000.0, -30.0, -30.0),
        Vec3A::new(4000.0, 30.0, 30.0),
    );
    let (grid, stats) = build(&shape);
    assert!(stats.clipped);
    assert_eq!(grid.dims()[0], MAX_DIM);
    assert!(grid.len() <= MAX_NODES);
    // The rows along x leave the grid inside the box: they are told as open, and are right
    // all the same (a crossing past the last node counts for every node).
    assert!(stats.open_rows > 0);
    let middle = grid.origin().x + STEP_MM * (MAX_DIM / 2) as f32;
    // The distance from a triangle is computed in `f32`: from one 8 m wide it is off by
    // some 3 millionths of its size.
    assert!((grid.sample_slope(Vec3::new(middle, 0.0, 0.0)).0 + BAND_MM).abs() < 1e-3);
    assert!((grid.sample_slope(Vec3::new(middle, 33.0, 0.0)).0 - 3.0).abs() < 0.05);
    assert!((grid.sample_slope(Vec3::new(middle, 27.0, 0.0)).0 + 3.0).abs() < 0.05);
}

/// The sampler: the nodes at the nodes, the blend between them, its derivative as the
/// slope, the box clamped outside.
#[test]
fn the_sampler_blends_the_nodes() {
    let shape = sphere(Vec3A::new(2.0, 3.0, 5.0), 40.0, 3);
    let (grid, _) = build(&shape);
    let [nx, ny, nz] = grid.dims();
    for (i, j, k) in nodes(&grid) {
        let (value, _) = grid.sample_slope(grid.node_position(i, j, k));
        assert_eq!(value, grid.node(i, j, k));
    }
    let mut rng = Rng(3);
    for _ in 0..2_000 {
        let (i, j, k) = (
            rng.below(nx as usize - 1) as u32,
            rng.below(ny as usize - 1) as u32,
            rng.below(nz as usize - 1) as u32,
        );
        let f = Vec3::new(rng.unit() as f32, rng.unit() as f32, rng.unit() as f32);
        let p = grid.node_position(i, j, k) + f * STEP_MM;
        let (value, slope) = grid.sample_slope(p);
        // The blend by hand, in f64.
        let mut by_hand = 0.0_f64;
        for corner in 0..8_u32 {
            let (a, b, c) = (corner & 1, (corner >> 1) & 1, (corner >> 2) & 1);
            let w = |bit: u32, t: f32| f64::from(if bit == 1 { t } else { 1.0 - t });
            by_hand +=
                w(a, f.x) * w(b, f.y) * w(c, f.z) * f64::from(grid.node(i + a, j + b, k + c));
        }
        assert!(
            (f64::from(value) - by_hand).abs() < 2e-4,
            "{value} {by_hand}"
        );
        // The slope against a difference well inside the cell.
        let h = 0.05;
        let q = grid.node_position(i, j, k) + (f * 0.8 + 0.1) * STEP_MM;
        let (_, slope_q) = grid.sample_slope(q);
        for (axis, unit) in [Vec3::X, Vec3::Y, Vec3::Z].into_iter().enumerate() {
            let diff =
                (grid.sample_slope(q + unit * h).0 - grid.sample_slope(q - unit * h).0) / (2.0 * h);
            assert!((slope_q[axis] - diff).abs() < 2e-3, "{slope_q} {diff}");
        }
        // Each part of the slope is a blend of differences of a step, none above one.
        assert!(slope.abs().max_element() <= 1.0 + 1e-3, "{slope}");
    }
    // Outside the box: the value of the nearest point of it, no slope along the axes left.
    let far = grid.node_position(nx - 1, ny - 1, nz - 1) + Vec3::new(50.0, 2.0, 900.0);
    assert_eq!(grid.sample_slope(far), (BAND_MM, Vec3::ZERO));
    let beside = grid.node_position(0, ny / 2, nz / 2) - Vec3::new(10.0, 1.0, 1.0);
    let (value, slope) = grid.sample_slope(beside);
    assert_eq!((value, slope.x), (BAND_MM, 0.0));
}

fn bytes_in_slices(shape: &Shape, builder: &mut SdfBuilder, units: u32) -> (Vec<u8>, SdfStats) {
    builder.start(&shape.pos, &shape.tris);
    while !builder.advance(&shape.pos, &shape.tris, units) {}
    let stats = *builder.stats();
    (builder.grid().expect("ready").bytes().to_vec(), stats)
}

/// The same bytes at every run, however the work is cut, in buffers new or used; and the
/// work is cut: a triangle as large as the grid does not make a unit of its own.
#[test]
fn the_same_bytes_in_any_slices() {
    let mut body = sphere(Vec3A::new(5.0, 1.0, -8.0), 80.0, 4);
    body.push(&sphere(Vec3A::new(60.0, 10.0, 0.0), 50.0, 3));
    let other = cuboid(Vec3A::splat(-100.0), Vec3A::new(140.0, 20.0, 31.0));

    let mut builder = SdfBuilder::new();
    let (whole, stats) = bytes_in_slices(&body, &mut builder, u32::MAX);
    assert!(stats.units > 20, "{} units", stats.units);
    for units in [1, 3, 17] {
        let (cut, cut_stats) = bytes_in_slices(&body, &mut SdfBuilder::new(), units);
        assert!(cut == whole, "{units} units a slice");
        assert_eq!(cut_stats, stats);
    }
    // The buffers of another surface, and a build dropped half way.
    let (other_bytes, _) = bytes_in_slices(&other, &mut builder, 5);
    assert_ne!(other_bytes.len(), whole.len());
    builder.start(&other.pos, &other.tris);
    builder.advance(&other.pos, &other.tris, 4);
    assert!(builder.is_building() && builder.grid().is_none());
    let (again, again_stats) = bytes_in_slices(&body, &mut builder, 2);
    assert!(again == whole, "the same bytes after another surface");
    assert_eq!(again_stats, stats);

    // Taken, the builder has nothing; the grid taken is the one that was ready.
    let mut grid = SdfGrid::new();
    assert!(builder.take(&mut grid));
    assert!(grid.bytes() == whole.as_slice(), "the grid taken");
    assert!(!builder.take(&mut grid) && !builder.is_done());
    assert!(!builder.advance(&body.pos, &body.tris, 10));
    assert!(grid.bytes() == whole.as_slice(), "the grid kept");

    // By a clock that ticks once every time it is read: a slice of 6 runs the units that
    // fit in it twice over, five, and the bytes are the same.
    let ticks = std::cell::Cell::new(0.0_f64);
    let clock = || {
        ticks.set(ticks.get() + 1.0);
        ticks.get()
    };
    builder.start(&body.pos, &body.tris);
    let mut slices = 0;
    loop {
        let before = builder.stats().units;
        let done = builder.advance_within(&body.pos, &body.tris, 6.0, clock);
        slices += 1;
        if done {
            break;
        }
        assert_eq!(builder.stats().units - before, 5);
    }
    assert_eq!(slices, stats.units.div_ceil(5));
    assert!(
        builder.grid().expect("ready").bytes() == whole.as_slice(),
        "the same bytes by the clock"
    );
    // A clock that is not a number: a unit a slice.
    builder.start(&other.pos, &other.tris);
    assert!(!builder.advance_within(&other.pos, &other.tris, 6.0, || f64::NAN));
    assert_eq!(builder.stats().units, 1);

    // A box 240 mm long, twelve triangles as large as its grid: some 40 × 20 nodes a layer
    // each, nine layers and more in the band.
    let (_, stats) = bytes_in_slices(&other, &mut builder, u32::MAX);
    let pairs = 12 * 9 * 40 * 20;
    assert!(stats.units >= pairs / UNIT_WORK, "{} units", stats.units);
    // A unit is its steps and one layer of one triangle more: the nodes within the band
    // of it, 60 by 60 at most here, each an exact distance at most.
    assert!(
        stats.longest_unit <= UNIT_WORK + 60 * 60 * 9,
        "{}",
        stats.longest_unit
    );
}

// ---------------------------------------------------------------------------
// Any heap of tetrahedra
// ---------------------------------------------------------------------------

/// A heap of tetrahedra, some inside out, with corners on a lattice of `grain` mm (at 3 and
/// 6 mm the rows go through corners and sides, and nodes are on faces): its mesh, and for
/// each tetrahedron its corners and which way it faces.
fn heap(seed: u64, count: usize, grain: f32) -> (Shape, Vec<([Vec3A; 4], i32)>) {
    let mut rng = Rng(seed);
    let mut shape = Shape::default();
    let mut parts = Vec::new();
    while parts.len() < count {
        let centre = Vec3A::new(
            rng.between(-40.0, 40.0) as f32,
            rng.between(-40.0, 40.0) as f32,
            rng.between(-40.0, 40.0) as f32,
        );
        let corner = |rng: &mut Rng| {
            let p = centre
                + Vec3A::new(
                    rng.between(-45.0, 45.0) as f32,
                    rng.between(-45.0, 45.0) as f32,
                    rng.between(-45.0, 45.0) as f32,
                );
            if grain > 0.0 {
                (p / grain).round() * grain
            } else {
                p
            }
        };
        let corners = [
            corner(&mut rng),
            corner(&mut rng),
            corner(&mut rng),
            corner(&mut rng),
        ];
        let Some(part) = tetrahedron(corners) else {
            continue;
        };
        let facing = if rng.below(5) == 0 { -1 } else { 1 };
        shape.push(&if facing < 0 { part.inverted() } else { part });
        parts.push((corners, facing));
    }
    (shape, parts)
}

/// How far from a node on the face `u`, `v`, `w` the field may find its foot, mm:
/// [`FOOT_ROUNDING`] times `f32::EPSILON · L⁵ / (2A)²`.
fn foot_slip(face: [Vec3A; 3]) -> f64 {
    let [u, v, w] = face.map(Vec3A::as_dvec3);
    let longest2 = (v - u)
        .length_squared()
        .max((w - u).length_squared())
        .max((w - v).length_squared());
    let twice_area2 = (v - u).cross(w - u).length_squared();
    FOOT_ROUNDING * f64::from(f32::EPSILON) * longest2 * longest2 * longest2.sqrt() / twice_area2
}

/// Whether `p` is strictly inside the tetrahedron, exactly; and, if it is on it, how far
/// from `p` the field may find its foot on the faces it is on ([`foot_slip`]; the nearest
/// wins, so the least of them).
fn within(corners: &[Vec3A; 4], p: DVec3) -> (bool, Option<f64>) {
    let c = |v: Vec3A| Coord3D {
        x: f64::from(v.x),
        y: f64::from(v.y),
        z: f64::from(v.z),
    };
    let q = Coord3D {
        x: p.x,
        y: p.y,
        z: p.z,
    };
    let [a, b, cc, d] = *corners;
    let (mut inside, mut touching, mut slip) = (true, true, f64::INFINITY);
    for (face, apex) in [
        ([a, b, cc], d),
        ([a, b, d], cc),
        ([a, cc, d], b),
        ([b, cc, d], a),
    ] {
        let [u, v, w] = face;
        let own = orient3d(c(u), c(v), c(w), c(apex));
        let side = orient3d(c(u), c(v), c(w), q);
        inside &= side * own > 0.0;
        touching &= side * own >= 0.0;
        // On the plane of the face and, if on the tetrahedron at all, on the face.
        if side == 0.0 {
            slip = slip.min(foot_slip(face));
        }
    }
    (inside, (touching && !inside).then_some(slip))
}

/// What every node of the field of a heap must hold: inside when more tetrahedra that face
/// outwards hold it than ones inside out, whatever is nearest to it; the least distance
/// over every triangle; no jump to the next node.
fn check_heap(
    shape: &Shape,
    parts: &[([Vec3A; 4], i32)],
    grid: &SdfGrid,
    stats: &SdfStats,
) -> Result<(), TestCaseError> {
    prop_assert_eq!(stats.open_rows, 0);
    prop_assert_eq!(stats.skipped_triangles, 0);
    let [nx, ny, nz] = grid.dims();
    let (mut inside_nodes, mut overlap, mut inverted) = (0, 0, 0);
    for (i, j, k) in nodes(grid) {
        let p = grid.node_position(i, j, k).as_dvec3();
        let v = grid.node(i, j, k);
        let (mut number, mut on) = (0, None::<f64>);
        for (corners, facing) in parts {
            let (inside, slip) = within(corners, p);
            number += if inside { *facing } else { 0 };
            on = match (on, slip) {
                (Some(a), Some(b)) => Some(a.min(b)),
                (a, b) => a.or(b),
            };
        }
        let d = distance(&shape.pos, &shape.tris, p).min(f64::from(BAND_MM));
        if let Some(slip) = on {
            // On the skin: the quanta of how far the field may find the foot of the node,
            // none on a side, a corner or a face that is not long and thin, and then +0;
            // of either side if any, for the count of the builder is its own business.
            let quanta = (slip / f64::from(QUANT_MM) + 0.5).floor() as f32;
            let most = half_to_f32(f32_to_half(quanta * QUANT_MM));
            prop_assert!(
                v.abs() <= most && v.to_bits() != (-0.0_f32).to_bits(),
                "node at {} on the skin: {} for {} at most",
                p,
                v,
                most
            );
        } else {
            prop_assert!(
                (f64::from(v.abs()) - d).abs() <= NODE_MM,
                "node at {}: {} for {}",
                p,
                v,
                d
            );
            if d > NODE_MM {
                prop_assert_eq!(
                    v < 0.0,
                    number > 0,
                    "node at {}: {} with winding {}",
                    p,
                    v,
                    number
                );
                inside_nodes += u32::from(number > 0);
                overlap += u32::from(number > 1);
                inverted += u32::from(number < 0);
            }
        }
        let edge = i == 0 || j == 0 || k == 0 || i + 1 == nx || j + 1 == ny || k + 1 == nz;
        prop_assert!(!edge || v == BAND_MM);
        for (a, b, c) in [(i + 1, j, k), (i, j + 1, k), (i, j, k + 1)] {
            if a < nx && b < ny && c < nz {
                prop_assert!((v - grid.node(a, b, c)).abs() <= LIPSCHITZ_MM);
            }
        }
    }
    // The counts of the builder, but for the nodes on the skin.
    prop_assert!(stats.inside_nodes >= inside_nodes);
    prop_assert!(stats.overlap_nodes >= overlap);
    prop_assert!(stats.inverted_nodes >= inverted);
    Ok(())
}

/// The heap of a seed that went red (13523578927511847831, four tetrahedra on the lattice
/// of 3 mm), by hand. Node (−57, 48, 18) is on a face of the fourth, 111 mm long and
/// 3.5 mm high, at 5/31 and 1/31 of the way along two of its sides: on none of them. The
/// field finds its foot 0.00028 mm away, three quarters of a quantum, and the node holds
/// one quantum where the test wanted zero. The side was never in question: on the skin
/// there is none.
#[test]
fn a_node_on_a_long_thin_face() {
    let heap_by_hand = [
        [[30, -30, 6], [-6, -36, 18], [42, 15, 9], [6, 36, 75]],
        [[3, -48, 24], [-51, -48, 3], [-69, -57, 39], [-6, 21, 57]],
        [[9, 6, -12], [-54, 42, 36], [-3, 36, 33], [9, 69, 33]],
        [[-42, -12, 78], [-33, 6, -3], [-60, 63, 3], [-45, -15, 81]],
    ]
    .map(|corners| corners.map(|[x, y, z]: [i16; 3]| Vec3A::new(x.into(), y.into(), z.into())));
    let mut shape = Shape::default();
    let mut parts = Vec::new();
    for corners in heap_by_hand {
        shape.push(&tetrahedron(corners).expect("a volume"));
        parts.push((corners, 1));
    }
    let (of_the_seed, _) = heap(13_523_578_927_511_847_831, 4, 3.0);
    assert_eq!(shape.pos, of_the_seed.pos);
    assert_eq!(shape.tris, of_the_seed.tris);

    // The node is on the face a, b, c of the fourth, exactly: a + 5/31 (b − a) + 1/31 (c − a).
    let node = Vec3A::new(-57.0, 48.0, 18.0);
    let [_, _, a, b] = heap_by_hand[3];
    let c = heap_by_hand[3][0];
    assert_eq!(31.0 * (node - a), 5.0 * (b - a) + (c - a));
    let slip = foot_slip([a, b, c]);
    assert_eq!(
        within(&heap_by_hand[3], node.as_dvec3()),
        (false, Some(slip))
    );
    assert_eq!(distance(&shape.pos, &shape.tris, node.as_dvec3()), 0.0);
    // Long and thin: 111 mm and 3.5 mm.
    let twice_area2 = (b - a).cross(c - a).length_squared();
    assert_eq!(twice_area2, 155_682.0);
    assert!(((b - a).length() - 111.32).abs() < 0.01);
    assert!((twice_area2.sqrt() / 111.32 - 3.544).abs() < 0.001);

    // Where the foot goes: one of the six products of the barycentric coordinates does not
    // fit in the 24 bits of an `f32`, and their sum is 155 684 for 155 682.
    let dots = [node - b, node - c].map(|to| [(b - a).dot(to), (c - a).dot(to)]);
    assert_eq!(dots, [[-10_008.0, -9_666.0], [-9_585.0, -9_270.0]]);
    let [[d3, d4], [d5, d6]] = dots;
    assert_eq!(d3 * d6 - d5 * d4, 125_552.0);
    assert_eq!(
        f64::from(d3) * f64::from(d6) - f64::from(d5) * f64::from(d4),
        125_550.0
    );

    // The field: one quantum at most on that node, where the slip of the face, 0.026 mm,
    // would allow 71 (the foot is off by a fiftieth of its unit here), and every other
    // node of the heap as it must be.
    let (grid, stats) = build(&shape);
    let (i, j, k) = nodes(&grid)
        .find(|&(i, j, k)| grid.node_position(i, j, k) == Vec3::from(node))
        .expect("a node");
    assert!((0.0261..0.0263).contains(&slip), "{slip}");
    assert!(grid.node(i, j, k).abs() <= half_to_f32(f32_to_half(QUANT_MM)));
    check_heap(&shape, &parts, &grid, &stats).expect("the heap");
}

/// Cases of the default run, when `PROPTEST_CASES` is not set.
fn cases() -> u32 {
    std::env::var("PROPTEST_CASES")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(48)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(cases()))]

    /// Any heap of tetrahedra: a node is inside when more tetrahedra that face outwards
    /// hold it than ones inside out, whatever is nearest to it; its distance is the least
    /// over every triangle; and the grid has no jump ([`check_heap`]).
    #[test]
    fn a_heap_of_tetrahedra(
        seed in any::<u64>(),
        count in 1_usize..7,
        grain in prop_oneof![Just(0.0_f32), Just(1.5), Just(3.0), Just(6.0)],
    ) {
        let (shape, parts) = heap(seed, count, grain);
        let (grid, stats) = build(&shape);
        check_heap(&shape, &parts, &grid, &stats)?;

        // The same bytes cut in units of one.
        let mut builder = SdfBuilder::new();
        let (cut, _) = bytes_in_slices(&shape, &mut builder, 1);
        prop_assert!(cut == grid.bytes());
    }
}
