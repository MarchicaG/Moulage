//! What the tests of the cut share (`cut_overlay.rs`, `cut_props.rs`):
//! deterministic random numbers, points and paths written by hand, random
//! valid paths on the shapes, and the checker of the cut mesh (`check`).

// Each test binary uses a part of this.
#![allow(dead_code)]

pub mod check;

use glam::DVec2;
use mou_mesh::cut::overlay::EDGE_PARAM_STEPS;
use mou_mesh::cut::{CutCurve, CutWorkspace, Overlay, overlay, point_uv};
use mou_mesh::{FaceId, HalfEdgeId, PathPoint, SurfacePath, SurfacePoint, Topology, shapes};

/// `SplitMix64` (Steele, Lea, Flood 2014). One seed drawn by proptest drives
/// everything: float range strategies trip a debug assertion of proptest 1.12
/// once in a million samples (docs/plans/M1-note.md).
pub struct Rng(pub u64);

impl Rng {
    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Uniform over the multiples of 2^-53 in `[0, 1)`.
    #[allow(clippy::cast_precision_loss)]
    pub fn unit(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 / (1_u64 << 53) as f64
    }

    pub fn range(&mut self, lo: f64, hi: f64) -> f64 {
        lo + (hi - lo) * self.unit()
    }

    #[allow(clippy::cast_possible_truncation)]
    pub fn below(&mut self, n: usize) -> usize {
        (self.next_u64() % n as u64) as usize
    }

    pub fn chance(&mut self, p: f64) -> bool {
        self.unit() < p
    }
}

/// The point at parameter `s` along the half-edge that leaves `corner` of
/// `face`: `(s, 0)`, `(1 - s, s)` or `(0, 1 - s)` in the frame of the face.
pub fn side_point(topo: &Topology, face: FaceId, corner: u8, s: f64) -> PathPoint {
    let h = topo.halfedge(face, corner);
    let edge = topo.edge(h);
    let t = if edge.halfedge() == h { s } else { 1.0 - s };
    PathPoint::Edge { edge, t }
}

pub fn corner_point(topo: &Topology, face: FaceId, corner: u8) -> PathPoint {
    PathPoint::Vertex(topo.face_vertices(face)[usize::from(corner)])
}

pub fn inside(face: FaceId, u: f32, v: f32) -> PathPoint {
    PathPoint::Face(SurfacePoint { face, uv: [u, v] })
}

/// The face on the other side of the edge that leaves `corner` of `face`.
pub fn neighbour(topo: &Topology, face: FaceId, corner: u8) -> FaceId {
    topo.twin(topo.halfedge(face, corner))
        .expect("the shape is closed")
        .face()
}

pub fn open(points: &[PathPoint]) -> SurfacePath {
    SurfacePath {
        points: points.to_vec(),
        closed: false,
    }
}

pub fn closed(points: &[PathPoint]) -> SurfacePath {
    SurfacePath {
        points: points.to_vec(),
        closed: true,
    }
}

/// Key given to curve `index` in the tests: not the index, so that a mix-up
/// between the two shows.
pub fn key_of(index: usize) -> u32 {
    100 + 10 * u32::try_from(index).expect("few curves")
}

pub fn run(topo: &Topology, paths: &[SurfacePath]) -> Overlay {
    let curves: Vec<CutCurve<'_>> = paths
        .iter()
        .enumerate()
        .map(|(index, path)| CutCurve {
            key: key_of(index),
            path,
        })
        .collect();
    let mut out = Overlay::new();
    overlay(topo, &curves, &mut CutWorkspace::new(), &mut out);
    out
}

/// The point as the overlay stores it: edge parameters rounded to multiples
/// of 2^-53, and one that rounds to an end of the edge is the vertex there.
pub fn canon(topo: &Topology, point: &PathPoint) -> PathPoint {
    match *point {
        PathPoint::Edge { edge, t } => {
            let t = (t * EDGE_PARAM_STEPS).round() / EDGE_PARAM_STEPS;
            if t <= 0.0 {
                PathPoint::Vertex(topo.edge_vertices(edge)[0])
            } else if t >= 1.0 {
                PathPoint::Vertex(topo.edge_vertices(edge)[1])
            } else {
                PathPoint::Edge { edge, t }
            }
        }
        other => other,
    }
}

/// The faces a point lies on.
pub fn faces_of(topo: &Topology, point: &PathPoint) -> Vec<FaceId> {
    match *point {
        PathPoint::Vertex(v) => topo.outgoing(v).map(HalfEdgeId::face).collect(),
        PathPoint::Edge { edge, .. } => {
            let h = edge.halfedge();
            let mut faces = vec![h.face()];
            faces.extend(topo.twin(h).map(HalfEdgeId::face));
            faces
        }
        PathPoint::Face(p) => vec![p.face],
    }
}

/// The faces all the points lie on.
pub fn common_faces(topo: &Topology, points: &[PathPoint]) -> Vec<FaceId> {
    faces_of(topo, &points[0])
        .into_iter()
        .filter(|&f| points.iter().all(|p| point_uv(topo, p, f).is_some()))
        .collect()
}

/// A segment of a path, with canonical ends.
#[derive(Clone, Copy)]
pub struct Seg {
    pub index: usize,
    pub a: PathPoint,
    pub b: PathPoint,
}

pub fn segments(topo: &Topology, path: &SurfacePath) -> Vec<Seg> {
    let n = path.points.len();
    if n < 2 {
        return Vec::new();
    }
    let count = if path.closed { n } else { n - 1 };
    (0..count)
        .map(|index| Seg {
            index,
            a: canon(topo, &path.points[index]),
            b: canon(topo, &path.points[(index + 1) % n]),
        })
        .collect()
}

pub fn uv(topo: &Topology, point: &PathPoint, face: u32) -> DVec2 {
    point_uv(topo, point, FaceId(face)).expect("the point is on the face")
}

/// Random valid paths: walks from face to face.
pub struct Walker<'a> {
    pub topo: &'a Topology,
    pub rng: Rng,
    /// Points are drawn among the multiples of `1 / lattice` of the face
    /// coordinates; 0 for free coordinates.
    pub lattice: u32,
    /// Walks start in one of the first `faces` faces.
    pub faces: u32,
    /// Points already used, which other walks pass through again.
    pub pool: Vec<PathPoint>,
    /// Chance of taking a point from the pool.
    pub reuse: f64,
}

impl Walker<'_> {
    /// A random point of the closed face.
    #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
    pub fn point_on(&mut self, face: FaceId) -> PathPoint {
        let topo = self.topo;
        if self.lattice > 0 {
            let d = self.lattice as usize;
            let (i, j) = loop {
                let (i, j) = (self.rng.below(d + 1), self.rng.below(d + 1));
                if i + j <= d {
                    break (i, j);
                }
            };
            let step = 1.0 / f64::from(self.lattice);
            let (x, y) = (i as f64 * step, j as f64 * step);
            return match (i, j) {
                (0, 0) => corner_point(topo, face, 0),
                (i, 0) if i == d => corner_point(topo, face, 1),
                (0, j) if j == d => corner_point(topo, face, 2),
                (_, 0) => side_point(topo, face, 0, x),
                (0, _) => side_point(topo, face, 2, 1.0 - y),
                _ if i + j == d => side_point(topo, face, 1, y),
                _ => inside(face, x as f32, y as f32),
            };
        }
        match self.rng.below(10) {
            0 => {
                let corner = self.rng.below(3) as u8;
                corner_point(topo, face, corner)
            }
            1..=5 => {
                let corner = self.rng.below(3) as u8;
                // Now and then very close to an end.
                let s = if self.rng.chance(0.1) {
                    self.rng.range(1e-12, 1e-6)
                } else {
                    self.rng.range(0.01, 0.99)
                };
                side_point(topo, face, corner, s)
            }
            _ => {
                let (u, v) = (self.rng.unit(), self.rng.unit());
                let (u, v) = if u + v > 1.0 {
                    (1.0 - u, 1.0 - v)
                } else {
                    (u, v)
                };
                let p = SurfacePoint::new(face, [u as f32, v as f32]).expect("in the face");
                PathPoint::from_surface_point(topo, p)
            }
        }
    }

    /// A point of the pool that lies on `face`, if the dice say so.
    pub fn pooled(&mut self, face: FaceId) -> Option<PathPoint> {
        if self.pool.is_empty() || !self.rng.chance(self.reuse) {
            return None;
        }
        let start = self.rng.below(self.pool.len());
        (0..self.pool.len())
            .map(|k| self.pool[(start + k) % self.pool.len()])
            .find(|p| point_uv(self.topo, p, face).is_some())
    }

    pub fn walk(&mut self, len: usize) -> SurfacePath {
        let topo = self.topo;
        let face = FaceId(u32::try_from(self.rng.below(self.faces as usize)).expect("fits in u32"));
        let first = self.pooled(face).unwrap_or_else(|| self.point_on(face));
        let mut points = vec![first];
        while points.len() < len {
            let last = *points.last().expect("not empty");
            let around = faces_of(topo, &last);
            let face = around[self.rng.below(around.len())];
            let next = self.pooled(face).unwrap_or_else(|| self.point_on(face));
            if canon(topo, &next) != canon(topo, &last) {
                points.push(next);
            }
        }
        let n = points.len();
        let closed = n >= 3
            && self.rng.chance(0.25)
            && canon(topo, &points[0]) != canon(topo, &points[n - 1])
            && PathPoint::common_face(topo, &points[0], &points[n - 1]).is_some();
        self.pool.extend(points.iter().copied());
        SurfacePath { points, closed }
    }

    /// A point within a few steps of a float from a segment of one of
    /// `paths`, inside the face of that segment; `None` if the segment drawn
    /// is not inside a face.
    #[allow(clippy::cast_possible_truncation)]
    pub fn near(&mut self, paths: &[SurfacePath]) -> Option<PathPoint> {
        let path = &paths[self.rng.below(paths.len())];
        let segs = segments(self.topo, path);
        let seg = segs[self.rng.below(segs.len())];
        let face = *common_faces(self.topo, &[seg.a, seg.b]).first()?;
        let (a, b) = (uv(self.topo, &seg.a, face.0), uv(self.topo, &seg.b, face.0));
        let p = a.lerp(b, self.rng.range(0.05, 0.95));
        let nudge = |x: f64, by: usize| {
            f32::from_bits(((x as f32).to_bits() + by as u32).saturating_sub(2))
        };
        let (du, dv) = (self.rng.below(5), self.rng.below(5));
        let p = SurfacePoint::new(face, [nudge(p.x, du), nudge(p.y, dv)])?;
        let point = PathPoint::from_surface_point(self.topo, p);
        matches!(point, PathPoint::Face(_)).then_some(point)
    }
}

pub fn test_shapes() -> Vec<(&'static str, Topology)> {
    vec![
        ("cube", shapes::cube().topology),
        ("plane", shapes::grid(3, 2).topology),
        ("sphere", shapes::icosphere(2).topology),
        ("torus", shapes::torus(4, 3).topology),
    ]
}
