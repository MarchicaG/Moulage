//! Shapes and judges for the tests of the distance field (M4-T14): closed meshes with known
//! distances, and the two answers the field is checked against, computed the slow way in
//! `f64` over every triangle: the distance from the surface and the winding number round a
//! point.

// a, b, c, d, p, n are the usual names of the geometry.
#![allow(clippy::many_single_char_names)]

use std::collections::HashMap;

use glam::{DVec3, Vec3A};

/// A mesh: positions and triangles.
#[derive(Clone, Debug, Default)]
pub struct Shape {
    pub pos: Vec<Vec3A>,
    pub tris: Vec<[u32; 3]>,
}

impl Shape {
    /// `other` added to this one as it is.
    pub fn push(&mut self, other: &Shape) {
        let first = u32::try_from(self.pos.len()).expect("few vertices");
        self.pos.extend_from_slice(&other.pos);
        self.tris
            .extend(other.tris.iter().map(|t| t.map(|v| v + first)));
    }

    /// The same surface turned inside out.
    pub fn inverted(mut self) -> Self {
        for t in &mut self.tris {
            t.swap(1, 2);
        }
        self
    }

    pub fn moved(mut self, by: Vec3A) -> Self {
        for p in &mut self.pos {
            *p += by;
        }
        self
    }
}

/// A sphere of `radius` round `centre`: an icosahedron with every face split in four
/// `splits` times, the vertices on the sphere. Normals outwards.
pub fn sphere(centre: Vec3A, radius: f32, splits: u32) -> Shape {
    let t = f32::midpoint(1.0, 5.0_f32.sqrt());
    let mut pos: Vec<Vec3A> = [
        [-1.0, t, 0.0],
        [1.0, t, 0.0],
        [-1.0, -t, 0.0],
        [1.0, -t, 0.0],
        [0.0, -1.0, t],
        [0.0, 1.0, t],
        [0.0, -1.0, -t],
        [0.0, 1.0, -t],
        [t, 0.0, -1.0],
        [t, 0.0, 1.0],
        [-t, 0.0, -1.0],
        [-t, 0.0, 1.0],
    ]
    .iter()
    .map(|&p| Vec3A::from(p).normalize())
    .collect();
    let mut tris: Vec<[u32; 3]> = vec![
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
    for _ in 0..splits {
        let mut middles: HashMap<(u32, u32), u32> = HashMap::new();
        let mut middle = |a: u32, b: u32, pos: &mut Vec<Vec3A>| {
            *middles.entry((a.min(b), a.max(b))).or_insert_with(|| {
                pos.push(((pos[a as usize] + pos[b as usize]) * 0.5).normalize());
                u32::try_from(pos.len() - 1).expect("few vertices")
            })
        };
        let mut next = Vec::with_capacity(tris.len() * 4);
        for [a, b, c] in tris {
            let (ab, bc, ca) = (
                middle(a, b, &mut pos),
                middle(b, c, &mut pos),
                middle(c, a, &mut pos),
            );
            next.extend([[a, ab, ca], [b, bc, ab], [c, ca, bc], [ab, bc, ca]]);
        }
        tris = next;
    }
    for p in &mut pos {
        *p = centre + *p * radius;
    }
    Shape { pos, tris }
}

/// A prism of `sides` sides round the z axis, its edges on the cylinder of `radius`, from
/// `−half` to `half`, closed by two fans. Normals outwards.
#[allow(dead_code, clippy::cast_precision_loss)] // not every test binary; sides are hundreds
pub fn cylinder(radius: f32, half: f32, sides: u32) -> Shape {
    let mut shape = Shape::default();
    for k in 0..sides {
        let (sin, cos) = (std::f32::consts::TAU * k as f32 / sides as f32).sin_cos();
        for z in [-half, half] {
            shape.pos.push(Vec3A::new(radius * sin, radius * cos, z));
        }
    }
    shape.pos.push(Vec3A::new(0.0, 0.0, -half));
    shape.pos.push(Vec3A::new(0.0, 0.0, half));
    let (back, front) = (2 * sides, 2 * sides + 1);
    for k in 0..sides {
        // The angle grows from +y towards +x: seen from outside, low to high along z and
        // then on to the next edge is anticlockwise.
        let (a, b) = (2 * k, 2 * ((k + 1) % sides));
        shape.tris.push([a, a + 1, b + 1]);
        shape.tris.push([a, b + 1, b]);
        shape.tris.push([back, a, b]);
        shape.tris.push([front, b + 1, a + 1]);
    }
    shape
}

/// The box from `min` to `max`, two triangles a face, normals outwards.
pub fn cuboid(min: Vec3A, max: Vec3A) -> Shape {
    let corner = |i: u32| {
        Vec3A::new(
            if i & 1 == 0 { min.x } else { max.x },
            if i & 2 == 0 { min.y } else { max.y },
            if i & 4 == 0 { min.z } else { max.z },
        )
    };
    let quads: [[u32; 4]; 6] = [
        [0, 4, 6, 2],
        [1, 3, 7, 5],
        [0, 1, 5, 4],
        [2, 6, 7, 3],
        [0, 2, 3, 1],
        [4, 5, 7, 6],
    ];
    Shape {
        pos: (0..8).map(corner).collect(),
        tris: quads
            .iter()
            .flat_map(|&[a, b, c, d]| [[a, b, c], [a, c, d]])
            .collect(),
    }
}

/// The tetrahedron of four points, normals outwards whichever way they are given. `None`
/// if it has no volume.
pub fn tetrahedron(p: [Vec3A; 4]) -> Option<Shape> {
    let [a, b, c, d] = p.map(Vec3A::as_dvec3);
    let volume = (b - a).cross(c - a).dot(d - a);
    if volume == 0.0 {
        return None;
    }
    // With d on the positive side of a, b, c the face a, b, c looks away from d reversed.
    let tris = if volume > 0.0 {
        vec![[0, 2, 1], [0, 1, 3], [1, 2, 3], [2, 0, 3]]
    } else {
        vec![[0, 1, 2], [0, 3, 1], [1, 3, 2], [2, 3, 0]]
    };
    Some(Shape {
        pos: p.to_vec(),
        tris,
    })
}

/// Squared distance of `p` from the segment `a`, `b`.
fn segment2(p: DVec3, a: DVec3, b: DVec3) -> f64 {
    let (ab, ap) = (b - a, p - a);
    let len2 = ab.length_squared();
    let t = if len2 > 0.0 {
        (ap.dot(ab) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (ap - ab * t).length_squared()
}

/// Squared distance of `p` from the triangle `a`, `b`, `c`: the foot on the plane if it is
/// in the triangle, the nearest side otherwise.
pub fn triangle2(p: DVec3, a: DVec3, b: DVec3, c: DVec3) -> f64 {
    let sides = segment2(p, a, b)
        .min(segment2(p, b, c))
        .min(segment2(p, c, a));
    let n = (b - a).cross(c - a);
    let n2 = n.length_squared();
    if n2 <= 0.0 {
        return sides;
    }
    let height = (p - a).dot(n);
    let foot = p - n * (height / n2);
    let within = [(a, b), (b, c), (c, a)]
        .iter()
        .all(|&(u, v)| (v - u).cross(foot - u).dot(n) >= 0.0);
    if within {
        (height * height / n2).min(sides)
    } else {
        sides
    }
}

/// Distance of `p` from the surface, over every triangle.
pub fn distance(pos: &[Vec3A], tris: &[[u32; 3]], p: DVec3) -> f64 {
    let mut best = f64::INFINITY;
    for tri in tris {
        let [a, b, c] = tri.map(|v| pos[v as usize].as_dvec3());
        best = best.min(triangle2(p, a, b, c));
    }
    best.sqrt()
}

/// How many times the surface winds round `p`: the solid angles of its triangles seen from
/// `p`, summed, over 4π (Van Oosterom and Strackee 1983, as in
/// `mou-mesh/tests/body_form.rs`). A whole number on a closed surface, off the surface.
pub fn winding(pos: &[Vec3A], tris: &[[u32; 3]], p: DVec3) -> f64 {
    let mut solid = 0.0_f64;
    for tri in tris {
        let [a, b, c] = tri.map(|v| pos[v as usize].as_dvec3() - p);
        let (la, lb, lc) = (a.length(), b.length(), c.length());
        let above = a.dot(b.cross(c));
        let below = la * lb * lc + a.dot(b) * lc + b.dot(c) * la + c.dot(a) * lb;
        solid += 2.0 * above.atan2(below);
    }
    solid / (4.0 * std::f64::consts::PI)
}

/// A generator of numbers that are the same at every run.
pub struct Rng(pub u64);

impl Rng {
    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    #[allow(clippy::cast_precision_loss)]
    pub fn unit(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 / (1_u64 << 53) as f64
    }

    pub fn between(&mut self, low: f64, high: f64) -> f64 {
        low + (high - low) * self.unit()
    }

    #[allow(clippy::cast_possible_truncation)]
    pub fn below(&mut self, n: usize) -> usize {
        (self.next_u64() % n as u64) as usize
    }
}
