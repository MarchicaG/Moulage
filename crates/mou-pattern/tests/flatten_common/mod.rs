//! Pieces made by hand for the tests and the benchmarks of the flattening:
//! grids and polar grids on any surface, with or without a dart, slivers on
//! request, and the measures of a flattening.
//!
//! A [`PieceMesh`] made here has its triangles and its rim and nothing else:
//! no points on a body, no rim arcs. It is all the conformal map reads.
//! [`with_arcs`] divides the rim into stretches, and finds the lips of the
//! darts among them, for the whole flattening.

#![allow(dead_code, clippy::cast_precision_loss, clippy::many_single_char_names)]

use std::f64::consts::{FRAC_PI_2, TAU};

use glam::{DMat3, DVec2, DVec3};
use mou_mesh::{HalfEdgeId, Topology};
use mou_pattern::flatten::distortion::stretch;
use mou_pattern::piece::{NO_ARC, NO_CURVE, PieceMesh, RimArc, RimKind};
use proptest::prelude::*;

/// A piece and where its vertices are.
#[derive(Debug, Clone)]
pub struct Sample {
    pub tris: Vec<[u32; 3]>,
    pub pos: Vec<DVec3>,
}

impl Sample {
    /// The mesh of the piece: a disk, or a panic.
    pub fn mesh(&self) -> PieceMesh {
        piece_of(
            u32::try_from(self.pos.len()).expect("few vertices"),
            &self.tris,
        )
    }

    /// The same piece moved rigidly: turned by `turn` (a rotation vector)
    /// and shifted by `shift`.
    #[must_use]
    pub fn moved(&self, turn: DVec3, shift: DVec3) -> Self {
        let angle = turn.length();
        let rotation = if angle > 0.0 {
            DMat3::from_axis_angle(turn / angle, angle)
        } else {
            DMat3::IDENTITY
        };
        Self {
            tris: self.tris.clone(),
            pos: self.pos.iter().map(|&p| rotation * p + shift).collect(),
        }
    }

    /// The same piece seen from the other side: every face turned over.
    #[must_use]
    pub fn turned_over(&self) -> Self {
        Self {
            tris: self.tris.iter().map(|t| [t[0], t[2], t[1]]).collect(),
            pos: self.pos.clone(),
        }
    }

    /// Adds a vertex inside face `face`, at the barycentric weights `w` of
    /// its corners, and divides the face in three. With a weight close to
    /// 1 the new triangles are slivers, as those a point of a line next to
    /// a vertex leaves (M2-T13).
    pub fn split(&mut self, face: usize, w: [f64; 3]) {
        let t = self.tris[face];
        let [a, b, c] = t.map(|v| self.pos[v as usize]);
        let new = u32::try_from(self.pos.len()).expect("few vertices");
        self.pos.push(a * w[0] + b * w[1] + c * w[2]);
        self.tris[face] = [t[0], t[1], new];
        self.tris.push([t[1], t[2], new]);
        self.tris.push([t[2], t[0], new]);
    }
}

/// The piece with the triangles `tris`: topology and rim. Panics unless
/// they are a disk.
pub fn piece_of(vertex_count: u32, tris: &[[u32; 3]]) -> PieceMesh {
    let topo = Topology::from_triangles(vertex_count, tris).expect("a manifold");
    assert_eq!(
        (topo.boundary_loops(), topo.euler_characteristic()),
        (1, 1),
        "a disk"
    );
    // The rim, with the piece on its left: boundary half-edge after
    // boundary half-edge, each leaving from where the last one arrived.
    let first = (0..topo.halfedge_count())
        .map(HalfEdgeId)
        .find(|&h| topo.twin(h).is_none())
        .expect("a boundary");
    let mut rim = Vec::new();
    let mut h = first;
    loop {
        rim.push(topo.origin(h).0);
        h = topo.vertex_halfedge(topo.dest(h));
        assert!(
            topo.twin(h).is_none(),
            "the half-edge of a rim vertex is on the rim"
        );
        if h == first {
            break;
        }
    }
    let mut mesh = PieceMesh::new();
    mesh.topo = topo;
    mesh.rim = rim;
    mesh
}

/// Divides the rim of `mesh` into stretches that start at the rim vertices
/// found at one of the points `corners` (compared exactly); with none there,
/// the whole rim is one stretch. The rim is turned so that it starts where a
/// stretch does, as that of a real piece.
///
/// Two stretches whose vertices are at the same points in opposite order
/// are the two lips of a cut: they become a dart, as [`extract`] makes them
/// (same `arc`, the first along the curve and the second against it). The
/// others are free.
///
/// [`extract`]: mou_pattern::piece::extract
pub fn with_arcs(mut mesh: PieceMesh, pos: &[DVec3], corners: &[DVec3]) -> PieceMesh {
    let is_corner = |v: u32| corners.contains(&pos[v as usize]);
    if let Some(first) = mesh.rim.iter().position(|&v| is_corner(v)) {
        mesh.rim.rotate_left(first);
    }
    let count = u32::try_from(mesh.rim.len()).expect("a short rim");
    let mut starts: Vec<u32> = (0..count)
        .filter(|&k| k == 0 || is_corner(mesh.rim[k as usize]))
        .collect();
    starts.push(count);
    mesh.rim_arcs = starts
        .windows(2)
        .map(|w| RimArc {
            arc: NO_ARC,
            curve: NO_CURVE,
            reversed: false,
            rim: w[0]..w[1],
            kind: RimKind::Free,
            sharers: 0..0,
        })
        .collect();
    let points = |mesh: &PieceMesh, arc: usize| -> Vec<(u32, DVec3)> {
        mesh.arc_vertices(arc)
            .map(|v| (v, pos[v as usize]))
            .collect()
    };
    for i in 0..mesh.rim_arcs.len() {
        for j in i + 1..mesh.rim_arcs.len() {
            let (a, mut b) = (points(&mesh, i), points(&mesh, j));
            b.reverse();
            let same_place = a.len() == b.len() && a.iter().zip(&b).all(|(a, b)| a.1 == b.1);
            let other_vertices = a.iter().zip(&b).any(|(a, b)| a.0 != b.0);
            if same_place && other_vertices && mesh.rim_arcs[i].kind == RimKind::Free {
                let id = u32::try_from(i).expect("few arcs");
                for (arc, reversed) in [(i, false), (j, true)] {
                    let lip = &mut mesh.rim_arcs[arc];
                    lip.arc = id;
                    lip.curve = id;
                    lip.reversed = reversed;
                    lip.kind = RimKind::Dart;
                }
            }
        }
    }
    mesh
}

/// A grid of `nx` by `ny` cells, vertex `(i, j)` at `at(i, j)`, each cell
/// divided along the diagonal from `(i, j)` or, where `other(i, j)`, along
/// the other one. Counter-clockwise where `at` is `(i, j, 0)` seen from +z.
pub fn grid(
    nx: u32,
    ny: u32,
    other: impl Fn(u32, u32) -> bool,
    at: impl Fn(f64, f64) -> DVec3,
) -> Sample {
    let index = |i: u32, j: u32| j * (nx + 1) + i;
    let mut pos = Vec::new();
    for j in 0..=ny {
        for i in 0..=nx {
            pos.push(at(f64::from(i), f64::from(j)));
        }
    }
    let mut tris = Vec::new();
    for j in 0..ny {
        for i in 0..nx {
            let (a, b, c, d) = (
                index(i, j),
                index(i + 1, j),
                index(i + 1, j + 1),
                index(i, j + 1),
            );
            if other(i, j) {
                tris.extend([[a, b, d], [b, c, d]]);
            } else {
                tris.extend([[a, b, c], [a, c, d]]);
            }
        }
    }
    Sample { tris, pos }
}

/// A polar grid: rings `0..=rings` from the inside out, sectors
/// `0..=sectors` once around, vertex `(ring, sector)` at `at(ring, sector)`.
/// `at(r, sectors)` must be `at(r, 0)`.
///
/// - `pole`: ring 0 is one vertex.
/// - `open`: how many rings, from the outermost in, are cut along the line
///   `sector = 0`, where the two sides have each their own vertices in the
///   same place: a dart from the rim, with its apex on the first ring that
///   is not open. With `rings + 1` the whole line is cut and a tube, or a
///   cone without its pole, becomes a disk.
///
/// Counter-clockwise seen from the side where radius then angle turn left.
pub fn polar(
    rings: u32,
    sectors: u32,
    pole: bool,
    open: u32,
    at: impl Fn(f64, f64) -> DVec3,
) -> Sample {
    let mut pos = Vec::new();
    let mut table = vec![u32::MAX; ((rings + 1) * (sectors + 1)) as usize];
    let slot = |r: u32, s: u32| (r * (sectors + 1) + s) as usize;
    for r in 0..=rings {
        let is_open = r + open > rings;
        for s in 0..=sectors {
            let same_as = if pole && r == 0 && s > 0 {
                Some(slot(0, 0))
            } else if s == sectors && !is_open {
                Some(slot(r, 0))
            } else {
                None
            };
            table[slot(r, s)] = if let Some(first) = same_as {
                table[first]
            } else {
                pos.push(at(f64::from(r), f64::from(s)));
                u32::try_from(pos.len() - 1).expect("few vertices")
            };
        }
    }
    let mut tris = Vec::new();
    for r in 0..rings {
        for s in 0..sectors {
            let (a, b, c, d) = (
                table[slot(r, s)],
                table[slot(r + 1, s)],
                table[slot(r + 1, s + 1)],
                table[slot(r, s + 1)],
            );
            tris.push([a, b, c]);
            if a != d {
                tris.push([a, c, d]);
            }
        }
    }
    Sample { tris, pos }
}

/// Slivers as a line leaves them: `count` points at `near` (barycentric)
/// from a vertex of their face, and at `near` times something between
/// `thinnest` and 1 from an edge. The triangles next to that edge have a
/// shape (twice the area over the square of the longest edge) of about
/// `near * thinnest` at the least.
pub fn with_slivers(
    mut sample: Sample,
    seed: u64,
    count: usize,
    near: f64,
    thinnest: f64,
) -> Sample {
    let mut rng = Rng(seed);
    let faces = sample.tris.len();
    for _ in 0..count {
        let face = rng.below(faces);
        let side = near * rng.range(thinnest, 1.0);
        // Next to the last corner: the triangle that keeps the number of
        // the face is then the large one, and a face chosen twice is not a
        // sliver divided again.
        let w = if rng.below(2) == 0 {
            [near, side, 1.0 - near - side]
        } else {
            [side, near, 1.0 - near - side]
        };
        sample.split(face, w);
    }
    sample
}

/// What a flattening did to a piece.
#[derive(Debug, Clone, Copy)]
pub struct Measure {
    /// Triangles with an area in space.
    pub triangles: usize,
    /// Of those, the ones turned over or flattened to nothing.
    pub flipped: usize,
    /// Smallest and largest factor of a length over the triangles.
    pub sigma: [f64; 2],
    /// Smallest and largest factor of the area of a triangle.
    pub area: [f64; 2],
    /// Largest `σ1 / σ2` of a triangle: 1 where the map is conformal.
    pub aspect: f64,
    /// Mean of `|σ1 σ2 − 1|`, each triangle weighing as its area.
    pub area_error: f64,
    /// Area in space and of the map (with its sign), mm².
    pub area_3d: f64,
    pub area_2d: f64,
    /// Largest `|l2 − l3| / l3` over the edges, and the largest
    /// `|l2 − l3|`, mm.
    pub edge_rel: f64,
    pub edge_abs: f64,
}

/// Measures the flattening `uv` of the triangles `tris` at `pos`.
pub fn measure(tris: &[[u32; 3]], pos: &[DVec3], uv: &[DVec2]) -> Measure {
    let mut m = Measure {
        triangles: 0,
        flipped: 0,
        sigma: [f64::INFINITY, 0.0],
        area: [f64::INFINITY, 0.0],
        aspect: 1.0,
        area_error: 0.0,
        area_3d: 0.0,
        area_2d: 0.0,
        edge_rel: 0.0,
        edge_abs: 0.0,
    };
    for t in tris {
        let p = t.map(|v| pos[v as usize]);
        let q = t.map(|v| uv[v as usize]);
        let area = 0.5 * (p[1] - p[0]).cross(p[2] - p[0]).length();
        m.area_3d += area;
        m.area_2d += 0.5 * (q[1] - q[0]).perp_dot(q[2] - q[0]);
        for k in 0..3 {
            let l3 = p[k].distance(p[(k + 1) % 3]);
            let l2 = q[k].distance(q[(k + 1) % 3]);
            m.edge_abs = m.edge_abs.max((l2 - l3).abs());
            if l3 > 0.0 {
                m.edge_rel = m.edge_rel.max((l2 - l3).abs() / l3);
            }
        }
        let Some(s) = stretch(p, q) else { continue };
        m.triangles += 1;
        m.flipped += usize::from(s.flipped);
        m.sigma = [m.sigma[0].min(s.sigma[1]), m.sigma[1].max(s.sigma[0])];
        m.area = [m.area[0].min(s.area()), m.area[1].max(s.area())];
        m.aspect = m.aspect.max(s.sigma[0] / s.sigma[1]);
        m.area_error += area * (s.area() - 1.0).abs();
    }
    m.area_error /= m.area_3d;
    m
}

/// A small deterministic generator (`SplitMix64`), for shapes that must be
/// the same at every run.
#[derive(Debug, Clone)]
pub struct Rng(pub u64);

impl Rng {
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Uniform in `[0, 1)`.
    pub fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }

    /// Uniform in `[lo, hi)`.
    pub fn range(&mut self, lo: f64, hi: f64) -> f64 {
        lo + (hi - lo) * self.unit()
    }

    /// Uniform in `0..n`.
    pub fn below(&mut self, n: usize) -> usize {
        usize::try_from(self.next() % n as u64).expect("below n")
    }
}

/// A value per grid point that does not change with the order of the
/// calls: uniform in `[-1, 1)`.
pub fn noise(seed: u64, i: f64, j: f64) -> f64 {
    let mut rng = Rng(seed ^ (i.to_bits().rotate_left(17)) ^ j.to_bits().rotate_left(41));
    rng.next();
    rng.range(-1.0, 1.0)
}

// Shapes with a known answer, and how to draw them at random.

/// A piece of the plane z = 0: cells of 10 mm, every vertex moved by up to
/// 2 mm each way (with 3 a cell can have a corner pushed inside, and one of
/// its two triangles is then folded over the other: no longer a piece of
/// plane), diagonals at random.
pub fn plane(seed: u64, nx: u32, ny: u32) -> Sample {
    grid(
        nx,
        ny,
        |i, j| noise(seed ^ 1, f64::from(i), f64::from(j)) > 0.0,
        |i, j| {
            DVec3::new(
                10.0 * i + 2.0 * noise(seed ^ 2, i, j),
                10.0 * j + 2.0 * noise(seed ^ 3, i, j),
                0.0,
            )
        },
    )
}

/// The angle of sector `s` of `sectors` once around, the sectors uneven;
/// sector `sectors` is sector 0, bit for bit.
pub fn angle(seed: u64, s: f64, sectors: u32) -> f64 {
    let s = s % f64::from(sectors);
    TAU * (s + 0.3 * noise(seed ^ 4, s, 0.0)) / f64::from(sectors)
}

/// A tube of radius `radius` cut open along a ruling: a prism with
/// `sectors` flat sides, `rings` rows of cells, every vertex moved along its
/// ruling. Seen from outside.
pub fn tube(seed: u64, rings: u32, sectors: u32, radius: f64) -> Sample {
    polar(rings, sectors, false, rings + 1, |r, s| {
        let a = angle(seed, s, sectors);
        let along = noise(seed ^ 5, r, s % f64::from(sectors));
        DVec3::new(radius * a.cos(), radius * a.sin(), -10.0 * r - 3.0 * along)
    })
}

/// Part of a tube: a patch of `nx` flat strips, each `turn` radians wide.
pub fn tube_patch(seed: u64, nx: u32, ny: u32, radius: f64, turn: f64) -> Sample {
    grid(
        nx,
        ny,
        |i, j| noise(seed ^ 1, f64::from(i), f64::from(j)) > 0.0,
        |i, j| {
            let a = turn * i;
            DVec3::new(
                radius * a.cos(),
                radius * a.sin(),
                10.0 * j + 3.0 * noise(seed ^ 5, i, j),
            )
        },
    )
}

/// A cone with half-angle `half` at the apex, without its tip (from
/// `from` mm along the rulings), cut open along a ruling: a pyramid with
/// `sectors` flat sides.
pub fn cone(seed: u64, rings: u32, sectors: u32, half: f64, from: f64) -> Sample {
    polar(rings, sectors, false, rings + 1, |r, s| {
        let a = angle(seed, s, sectors);
        let along = from + 10.0 * r + 3.0 * noise(seed ^ 5, r, s % f64::from(sectors));
        along * DVec3::new(half.sin() * a.cos(), half.sin() * a.sin(), -half.cos())
    })
}

/// A hemisphere of radius `radius` seen from outside: `rings` rings from
/// the pole to the equator, a dart of `open` rings from the equator up.
pub fn dome(rings: u32, sectors: u32, open: u32, radius: f64) -> Sample {
    polar(rings, sectors, true, open, |r, s| {
        let from_pole = FRAC_PI_2 * r / f64::from(rings);
        let around = TAU * (s % f64::from(sectors)) / f64::from(sectors);
        radius
            * DVec3::new(
                from_pole.sin() * around.cos(),
                from_pole.sin() * around.sin(),
                from_pole.cos(),
            )
    })
}

/// A rigid motion: a rotation vector and a shift, mm.
pub fn motion() -> impl Strategy<Value = (DVec3, DVec3)> {
    (
        prop::array::uniform3(-3.0..3.0f64),
        prop::array::uniform3(-2000.0..2000.0f64),
    )
        .prop_map(|(turn, shift)| (DVec3::from_array(turn), DVec3::from_array(shift)))
}

/// How to make a piece: what the strategies draw, so that a failure is
/// recorded as a few numbers and not as a mesh.
#[derive(Debug, Clone, Copy)]
pub enum Recipe {
    Plane {
        seed: u64,
        nx: u32,
        ny: u32,
    },
    TubePatch {
        seed: u64,
        nx: u32,
        ny: u32,
        radius: f64,
        turn: f64,
    },
    Tube {
        seed: u64,
        rings: u32,
        sectors: u32,
        radius: f64,
    },
    Cone {
        seed: u64,
        rings: u32,
        sectors: u32,
        half: f64,
        from: f64,
    },
    /// A bumpy sheet: it cannot be flattened without stretching.
    Bumpy {
        seed: u64,
        nx: u32,
        ny: u32,
        height: f64,
    },
}

impl Recipe {
    pub fn build(self) -> Sample {
        match self {
            Self::Plane { seed, nx, ny } => plane(seed, nx, ny),
            Self::TubePatch {
                seed,
                nx,
                ny,
                radius,
                turn,
            } => tube_patch(seed, nx, ny, radius, turn),
            Self::Tube {
                seed,
                rings,
                sectors,
                radius,
            } => tube(seed, rings, sectors, radius),
            Self::Cone {
                seed,
                rings,
                sectors,
                half,
                from,
            } => cone(seed, rings, sectors, half, from),
            Self::Bumpy {
                seed,
                nx,
                ny,
                height,
            } => grid(
                nx,
                ny,
                |i, j| noise(seed ^ 1, f64::from(i), f64::from(j)) > 0.0,
                |i, j| {
                    DVec3::new(
                        10.0 * i + 3.0 * noise(seed ^ 2, i, j),
                        10.0 * j + 3.0 * noise(seed ^ 3, i, j),
                        height * ((0.4 * i).sin() * (0.3 * j).cos() + 0.2 * noise(seed ^ 6, i, j)),
                    )
                },
            ),
        }
    }
}

/// A developable piece: plane, part of a tube, tube or cone cut open.
pub fn developable() -> impl Strategy<Value = Recipe> {
    (any::<u64>(), 0..4u32, 2..14u32, 2..14u32, 0.0..1.0f64).prop_map(|(seed, kind, a, b, t)| {
        match kind {
            0 => Recipe::Plane { seed, nx: a, ny: b },
            1 => Recipe::TubePatch {
                seed,
                nx: a,
                ny: b,
                radius: 30.0 + 200.0 * t,
                turn: 0.02 + 0.2 * t,
            },
            2 => Recipe::Tube {
                seed,
                rings: a,
                sectors: b + 3,
                radius: 20.0 + 150.0 * t,
            },
            _ => Recipe::Cone {
                seed,
                rings: a,
                sectors: b + 3,
                half: 0.1 + 1.3 * t,
                from: 15.0 + 60.0 * t,
            },
        }
    })
}

/// A piece that cannot be flattened.
pub fn bumpy() -> impl Strategy<Value = Recipe> {
    (any::<u64>(), 2..12u32, 2..12u32, 1.0..40.0f64).prop_map(|(seed, nx, ny, height)| {
        Recipe::Bumpy {
            seed,
            nx,
            ny,
            height,
        }
    })
}
