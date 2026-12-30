//! Test shapes with known topology and geometry (feature `test-util`).
//!
//! All shapes are oriented manifolds with outward (for the plane: +Z) normals,
//! sized in millimetres on the scale of a body, and built deterministically.
//!
//! | Shape | Vertices | Faces | Euler | Boundary loops |
//! | --- | --- | --- | --- | --- |
//! | `icosphere(n)` | `10 n² + 2` | `20 n²` | 2 | 0 |
//! | `torus(n, m)` | `n m` | `2 n m` | 0 | 0 |
//! | `grid(nx, ny)` | `(nx + 1)(ny + 1)` | `2 nx ny` | 1 | 1 |
//! | `cube()` | 8 | 12 | 2 | 0 |

use crate::topology::Topology;
use glam::{DVec3, Vec3A};
use std::f64::consts::TAU;

/// Radius of [`icosphere`]: its area, 1.54 m², is about that of a body.
pub const ICOSPHERE_RADIUS_MM: f32 = 350.0;
/// The subdivision that gives [`icosphere`] the size of the body mesh: 27,380
/// triangles and 13,692 vertices. The one the benchmarks use.
pub const ICOSPHERE_BODY_SUBDIV: u32 = 37;
/// Distance of the centre of the tube of [`torus`] from its axis.
pub const TORUS_MAJOR_RADIUS_MM: f32 = 300.0;
/// Radius of the tube of [`torus`].
pub const TORUS_MINOR_RADIUS_MM: f32 = 100.0;
/// Side of a cell of [`grid`].
pub const GRID_CELL_MM: f32 = 10.0;
/// Side of [`cube`].
pub const CUBE_SIDE_MM: f32 = 100.0;

/// A topology with one position per vertex.
#[derive(Debug, Clone, PartialEq)]
pub struct Shape {
    pub topology: Topology,
    pub positions: Vec<Vec3A>,
}

impl Shape {
    fn new(positions: Vec<Vec3A>, tris: &[[u32; 3]]) -> Self {
        let vertex_count = u32::try_from(positions.len()).expect("vertex count fits in u32");
        let topology = Topology::from_triangles(vertex_count, tris).expect("shape is a manifold");
        Self {
            topology,
            positions,
        }
    }
}

/// Golden ratio: the icosahedron's vertices are the corners of three mutually
/// orthogonal rectangles with sides 2 and 2 φ.
const PHI: f64 = std::f64::consts::GOLDEN_RATIO;

const ICOSAHEDRON_VERTICES: [[f64; 3]; 12] = [
    [-1.0, PHI, 0.0],
    [1.0, PHI, 0.0],
    [-1.0, -PHI, 0.0],
    [1.0, -PHI, 0.0],
    [0.0, -1.0, PHI],
    [0.0, 1.0, PHI],
    [0.0, -1.0, -PHI],
    [0.0, 1.0, -PHI],
    [PHI, 0.0, -1.0],
    [PHI, 0.0, 1.0],
    [-PHI, 0.0, -1.0],
    [-PHI, 0.0, 1.0],
];

/// Counter-clockwise seen from outside.
const ICOSAHEDRON_FACES: [[u32; 3]; 20] = [
    [0, 11, 5],
    [0, 5, 1],
    [0, 1, 7],
    [0, 7, 10],
    [0, 10, 11],
    [1, 5, 9],
    [5, 11, 4],
    [11, 10, 2],
    [10, 7, 6],
    [7, 1, 8],
    [3, 9, 4],
    [3, 4, 2],
    [3, 2, 6],
    [3, 6, 8],
    [3, 8, 9],
    [4, 9, 5],
    [2, 4, 11],
    [6, 2, 10],
    [8, 6, 7],
    [9, 8, 1],
];

/// Sphere of radius [`ICOSPHERE_RADIUS_MM`] centred at the origin: an
/// icosahedron whose edges are divided in `subdiv` segments (at least 1) and
/// whose faces are divided in `subdiv²` triangles, projected on the sphere.
///
/// `subdiv` is a frequency, not a number of recursive halvings: `20 subdiv²`
/// faces, so any size is reachable ([`ICOSPHERE_BODY_SUBDIV`] for the body's).
/// Twelve vertices have valence 5, the others 6.
///
/// # Panics
/// If the counts do not fit in `u32` (`subdiv` above 14,000).
#[allow(clippy::many_single_char_names)]
pub fn icosphere(subdiv: u32) -> Shape {
    let n = subdiv.max(1);
    let corners = ICOSAHEDRON_VERTICES.map(DVec3::from_array);

    // The 30 edges, numbered in order of first appearance, with their ends
    // in increasing order: an edge's vertices are laid out from the lower end.
    let mut edge_of = [[u32::MAX; 12]; 12];
    let mut edges: Vec<[u32; 2]> = Vec::with_capacity(30);
    for face in ICOSAHEDRON_FACES {
        for c in 0..3 {
            let (a, b) = (face[c], face[(c + 1) % 3]);
            let (lo, hi) = (a.min(b), a.max(b));
            let slot = &mut edge_of[lo as usize][hi as usize];
            if *slot == u32::MAX {
                *slot = u32::try_from(edges.len()).expect("30 edges");
                edges.push([lo, hi]);
            }
        }
    }

    // Vertex numbering: 12 corners, then `n - 1` per edge, then the interior
    // points of each face, row by row.
    let per_edge = n - 1;
    let per_face = (n - 1) * n.saturating_sub(2) / 2;
    let edge_base = 12;
    let face_base = edge_base + 30 * per_edge;
    let vertex_count = face_base + 20 * per_face;

    let on_edge = |from: u32, to: u32, steps: u32| -> u32 {
        let edge = edge_of[from.min(to) as usize][from.max(to) as usize];
        let k = if from < to { steps } else { n - steps };
        edge_base + edge * per_edge + (k - 1)
    };
    // Vertex at the point `((n - i - j) a + i b + j c) / n` of face `(a, b, c)`.
    let index = |face: u32, i: u32, j: u32| -> u32 {
        let [a, b, c] = ICOSAHEDRON_FACES[face as usize];
        if i + j == 0 {
            a
        } else if i == n {
            b
        } else if j == n {
            c
        } else if j == 0 {
            on_edge(a, b, i)
        } else if i == 0 {
            on_edge(a, c, j)
        } else if i + j == n {
            on_edge(b, c, j)
        } else {
            // Rows j = 1, 2, ... hold n - 1 - j points each (i = 1 .. n - 1 - j).
            let row_start = (j - 1) * (n - 1) - (j - 1) * j / 2;
            face_base + face * per_face + row_start + (i - 1)
        }
    };

    let radius = f64::from(ICOSPHERE_RADIUS_MM);
    let on_sphere = |p: DVec3| (p.normalize() * radius).as_vec3a();
    let mut positions = vec![Vec3A::ZERO; vertex_count as usize];
    for (slot, corner) in positions.iter_mut().zip(corners) {
        *slot = on_sphere(corner);
    }
    for (edge, [lo, hi]) in (0..).zip(&edges) {
        let (a, b) = (corners[*lo as usize], corners[*hi as usize]);
        for k in 1..n {
            let t = f64::from(k) / f64::from(n);
            positions[(edge_base + edge * per_edge + (k - 1)) as usize] = on_sphere(a.lerp(b, t));
        }
    }
    for (face, tri) in (0..).zip(ICOSAHEDRON_FACES) {
        let [a, b, c] = tri.map(|v| corners[v as usize]);
        for j in 1..n {
            for i in 1..n - j {
                let p = a * f64::from(n - i - j) + b * f64::from(i) + c * f64::from(j);
                positions[index(face, i, j) as usize] = on_sphere(p);
            }
        }
    }

    let mut tris = Vec::with_capacity(20 * (n as usize) * (n as usize));
    for face in 0..20 {
        for j in 0..n {
            for i in 0..n - j {
                tris.push([
                    index(face, i, j),
                    index(face, i + 1, j),
                    index(face, i, j + 1),
                ]);
                if i + j + 1 < n {
                    tris.push([
                        index(face, i + 1, j),
                        index(face, i + 1, j + 1),
                        index(face, i, j + 1),
                    ]);
                }
            }
        }
    }
    Shape::new(positions, &tris)
}

/// Torus around the Y axis, centred at the origin, with `n` segments around the
/// axis and `m` around the tube (each at least 3, the least that keeps one
/// edge per pair of vertices). Radii: [`TORUS_MAJOR_RADIUS_MM`],
/// [`TORUS_MINOR_RADIUS_MM`]. Every vertex has valence 6.
///
/// # Panics
/// If the counts do not fit in `u32`.
#[allow(clippy::many_single_char_names)]
pub fn torus(n: u32, m: u32) -> Shape {
    let (n, m) = (n.max(3), m.max(3));
    let major = f64::from(TORUS_MAJOR_RADIUS_MM);
    let minor = f64::from(TORUS_MINOR_RADIUS_MM);

    let mut positions = Vec::with_capacity((n * m) as usize);
    for i in 0..n {
        let (sin_t, cos_t) = (TAU * f64::from(i) / f64::from(n)).sin_cos();
        for j in 0..m {
            let (sin_p, cos_p) = (TAU * f64::from(j) / f64::from(m)).sin_cos();
            let ring = major + minor * cos_p;
            positions.push(DVec3::new(ring * cos_t, minor * sin_p, ring * sin_t).as_vec3a());
        }
    }

    let index = |i: u32, j: u32| (i % n) * m + j % m;
    let mut tris = Vec::with_capacity((2 * n * m) as usize);
    for i in 0..n {
        for j in 0..m {
            // d(tube) x d(axis) points out of the tube.
            let (a, b, c, d) = (
                index(i, j),
                index(i, j + 1),
                index(i + 1, j + 1),
                index(i + 1, j),
            );
            tris.push([a, b, c]);
            tris.push([a, c, d]);
        }
    }
    Shape::new(positions, &tris)
}

/// Flat rectangle of `nx` by `ny` square cells (each at least 1) of side
/// [`GRID_CELL_MM`] in the plane `z = 0`, from the origin towards +X and +Y,
/// normal +Z. Vertex `(i, j)` has index `j * (nx + 1) + i`; every cell is split
/// along the diagonal from `(i, j)` to `(i + 1, j + 1)`.
///
/// # Panics
/// If the counts do not fit in `u32`.
pub fn grid(nx: u32, ny: u32) -> Shape {
    let (nx, ny) = (nx.max(1), ny.max(1));
    let cell = f64::from(GRID_CELL_MM);

    let mut positions = Vec::with_capacity(((nx + 1) * (ny + 1)) as usize);
    for j in 0..=ny {
        for i in 0..=nx {
            positions.push(DVec3::new(f64::from(i) * cell, f64::from(j) * cell, 0.0).as_vec3a());
        }
    }

    let index = |i: u32, j: u32| j * (nx + 1) + i;
    let mut tris = Vec::with_capacity((2 * nx * ny) as usize);
    for j in 0..ny {
        for i in 0..nx {
            let (a, b, c, d) = (
                index(i, j),
                index(i + 1, j),
                index(i + 1, j + 1),
                index(i, j + 1),
            );
            tris.push([a, b, c]);
            tris.push([a, c, d]);
        }
    }
    Shape::new(positions, &tris)
}

/// Cube of side [`CUBE_SIDE_MM`] centred at the origin: 8 vertices, 12
/// triangles. Vertex `k` is at `(±s/2, ±s/2, ±s/2)` with the sign of x, y, z
/// positive when bit 0, 1, 2 of `k` is set.
///
/// # Panics
/// Never: the counts are fixed.
pub fn cube() -> Shape {
    let half = CUBE_SIDE_MM * 0.5;
    let positions = (0..8_u8)
        .map(|k| {
            let side = |bit: u8| if k & (1 << bit) == 0 { -half } else { half };
            Vec3A::new(side(0), side(1), side(2))
        })
        .collect();
    // One quad per face, counter-clockwise seen from outside: -X, +X, -Y, +Y, -Z, +Z.
    let quads: [[u32; 4]; 6] = [
        [0, 4, 6, 2],
        [1, 3, 7, 5],
        [0, 1, 5, 4],
        [2, 6, 7, 3],
        [0, 2, 3, 1],
        [4, 5, 7, 6],
    ];
    let tris: Vec<[u32; 3]> = quads
        .iter()
        .flat_map(|&[a, b, c, d]| [[a, b, c], [a, c, d]])
        .collect();
    Shape::new(positions, &tris)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::PI;

    /// Sum over the faces of the signed volume of the tetrahedron they span
    /// with the origin (divergence theorem), and total area.
    fn volume_and_area(shape: &Shape) -> (f64, f64) {
        let p = |v: u32| shape.positions[v as usize].as_dvec3();
        shape
            .topology
            .triangles()
            .iter()
            .fold((0.0, 0.0), |(volume, area), tri| {
                let (a, b, c) = (p(tri[0]), p(tri[1]), p(tri[2]));
                (
                    volume + a.dot(b.cross(c)) / 6.0,
                    area + (b - a).cross(c - a).length() / 2.0,
                )
            })
    }

    fn assert_counts(shape: &Shape, vertices: u32, faces: u32, euler: i32, loops: u32) {
        let topo = &shape.topology;
        assert_eq!(topo.vertex_count(), vertices);
        assert_eq!(shape.positions.len(), vertices as usize);
        assert_eq!(topo.face_count(), faces);
        assert_eq!(topo.euler_characteristic(), euler);
        assert_eq!(topo.boundary_loops(), loops);
    }

    fn close(got: f64, want: f64, relative: f64) -> bool {
        (got - want).abs() <= relative * want.abs()
    }

    #[test]
    fn icosphere_counts_and_geometry() {
        for n in [1_u32, 2, 3, 4, 7, 16] {
            let shape = icosphere(n);
            assert_counts(&shape, 10 * n * n + 2, 20 * n * n, 2, 0);
            let r = f64::from(ICOSPHERE_RADIUS_MM);
            for p in &shape.positions {
                assert!((f64::from(p.length()) - r).abs() < 1e-3, "n = {n}: {p}");
            }
            let fives = (0..shape.topology.vertex_count())
                .filter(|&v| shape.topology.outgoing(crate::VertexId(v)).count() == 5)
                .count();
            assert_eq!(fives, 12);
        }
        assert_eq!(icosphere(0), icosphere(1));

        // Inscribed polyhedron: volume and area approach the sphere's from
        // below, with an error of order 1 / n².
        let r = f64::from(ICOSPHERE_RADIUS_MM);
        let (volume, area) = volume_and_area(&icosphere(16));
        assert!(volume < 4.0 / 3.0 * PI * r.powi(3) && area < 4.0 * PI * r * r);
        assert!(close(volume, 4.0 / 3.0 * PI * r.powi(3), 0.02), "{volume}");
        assert!(close(area, 4.0 * PI * r * r, 0.01), "{area}");
        // The icosahedron itself, in closed form for circumradius r:
        // edge a = r / sin(2 pi / 5), volume = 5 (3 + sqrt 5) a³ / 12.
        let (volume, _) = volume_and_area(&icosphere(1));
        let a = r / (2.0 * PI / 5.0).sin();
        let exact = 5.0 * (3.0 + 5.0_f64.sqrt()) * a.powi(3) / 12.0;
        assert!(close(volume, exact, 1e-6), "{volume} vs {exact}");
    }

    #[test]
    fn body_sized_icosphere_has_the_documented_size() {
        let shape = icosphere(ICOSPHERE_BODY_SUBDIV);
        assert_counts(&shape, 13_692, 27_380, 2, 0);
    }

    #[test]
    fn torus_counts_and_geometry() {
        for (n, m) in [(3, 3), (3, 7), (8, 5), (48, 24)] {
            let shape = torus(n, m);
            assert_counts(&shape, n * m, 2 * n * m, 0, 0);
            for v in 0..shape.topology.vertex_count() {
                assert_eq!(shape.topology.outgoing(crate::VertexId(v)).count(), 6);
            }
            let (volume, _) = volume_and_area(&shape);
            assert!(volume > 0.0, "torus({n}, {m}) is inside out");
        }
        assert_eq!(torus(0, 1), torus(3, 3));

        // Pappus: volume 2 pi² R r², area 4 pi² R r.
        let (big, small) = (
            f64::from(TORUS_MAJOR_RADIUS_MM),
            f64::from(TORUS_MINOR_RADIUS_MM),
        );
        let (volume, area) = volume_and_area(&torus(96, 48));
        assert!(
            close(volume, 2.0 * PI * PI * big * small * small, 0.01),
            "{volume}"
        );
        assert!(close(area, 4.0 * PI * PI * big * small, 0.01), "{area}");
    }

    #[test]
    fn grid_counts_and_geometry() {
        for (nx, ny) in [(1, 1), (1, 5), (4, 3), (10, 10)] {
            let shape = grid(nx, ny);
            assert_counts(&shape, (nx + 1) * (ny + 1), 2 * nx * ny, 1, 1);
            let boundary = (0..shape.topology.vertex_count())
                .filter(|&v| shape.topology.is_boundary_vertex(crate::VertexId(v)))
                .count();
            assert_eq!(boundary, 2 * (nx + ny) as usize);

            let cell = f64::from(GRID_CELL_MM);
            let (_, area) = volume_and_area(&shape);
            assert!(close(area, f64::from(nx * ny) * cell * cell, 1e-12));
            for tri in shape.topology.triangles() {
                let [a, b, c] = [0, 1, 2].map(|k| shape.positions[tri[k] as usize]);
                let normal = (b - a).cross(c - a);
                assert!(normal.z > 0.0 && normal.x == 0.0 && normal.y == 0.0);
            }
        }
        assert_eq!(grid(0, 0), grid(1, 1));
        let corner = grid(4, 3).positions[3 * 5 + 4];
        assert_eq!(
            corner,
            Vec3A::new(4.0 * GRID_CELL_MM, 3.0 * GRID_CELL_MM, 0.0)
        );
    }

    #[test]
    fn cube_counts_and_geometry() {
        let shape = cube();
        assert_counts(&shape, 8, 12, 2, 0);
        let side = f64::from(CUBE_SIDE_MM);
        let (volume, area) = volume_and_area(&shape);
        assert!(close(volume, side.powi(3), 1e-12), "{volume}");
        assert!(close(area, 6.0 * side * side, 1e-12), "{area}");
        // Every face normal is an axis, pointing away from the centre.
        for tri in shape.topology.triangles() {
            let [a, b, c] = [0, 1, 2].map(|k| shape.positions[tri[k] as usize]);
            let normal = (b - a).cross(c - a).normalize();
            assert!((normal.abs().max_element() - 1.0).abs() < 1e-6);
            assert!(normal.dot(a + b + c) > 0.0);
        }
    }

    #[test]
    fn shapes_have_no_flat_triangles() {
        for shape in [icosphere(5), torus(7, 4), grid(3, 2), cube()] {
            for tri in shape.topology.triangles() {
                let [a, b, c] = [0, 1, 2].map(|k| shape.positions[tri[k] as usize]);
                assert!((b - a).cross(c - a).length() > 1.0, "{a} {b} {c}");
            }
        }
    }

    #[test]
    fn shapes_are_deterministic() {
        assert_eq!(icosphere(6), icosphere(6));
        assert_eq!(torus(9, 5), torus(9, 5));
    }
}
