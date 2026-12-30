//! Per-vertex normals for shading: the step of the chain of decision D27 that follows the
//! morph (measurements → weights → positions → normals → BVH refit).
//!
//! On a closed mesh the area-weighted normal of a vertex is more than a convention: the sum
//! of the cross products of the faces around a vertex is six times the gradient of the
//! enclosed volume with respect to that vertex (the terms that depend on the vertex itself
//! cancel around the fan). So the normal is the direction in which moving the vertex makes
//! the body grow fastest: "outwards", in the one sense that does not depend on the faces
//! being evenly sized.

use glam::Vec3A;

use crate::topology::Topology;

/// Area-weighted vertex normals: each face adds its cross product (twice its area, along its
/// counter-clockwise normal) to its three vertices, and every sum is normalised.
///
/// Writes one unit normal per vertex into `out`; a vertex whose faces cancel out or have no
/// area gets the zero vector. Allocates nothing: `out` is reused by the caller.
///
/// # Panics
///
/// If `positions` or `out` do not have one entry per vertex of `topology`.
pub fn vertex_normals(topology: &Topology, positions: &[Vec3A], out: &mut [Vec3A]) {
    let n = topology.vertex_count() as usize;
    assert_eq!(positions.len(), n, "one position per vertex");
    assert_eq!(out.len(), n, "one normal per vertex");
    out.fill(Vec3A::ZERO);
    for &[a, b, c] in topology.triangles() {
        let (a, b, c) = (a as usize, b as usize, c as usize);
        let (pa, pb, pc) = (positions[a], positions[b], positions[c]);
        let face = (pb - pa).cross(pc - pa);
        out[a] += face;
        out[b] += face;
        out[c] += face;
    }
    for normal in out.iter_mut() {
        *normal = normal.normalize_or_zero();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shapes;

    fn normals_of(shape: &shapes::Shape) -> Vec<Vec3A> {
        let mut out = vec![Vec3A::ONE; shape.positions.len()];
        vertex_normals(&shape.topology, &shape.positions, &mut out);
        out
    }

    #[test]
    fn a_plane_faces_up() {
        let shape = shapes::grid(4, 3);
        for n in normals_of(&shape) {
            assert!(n.distance(Vec3A::Z) < 1e-6, "{n}");
        }
    }

    #[test]
    fn a_sphere_points_outwards() {
        let shape = shapes::icosphere(8);
        let normals = normals_of(&shape);
        for (p, n) in shape.positions.iter().zip(&normals) {
            assert!((n.length() - 1.0).abs() < 1e-5);
            assert!(n.dot(p.normalize()) > 0.999, "{n} at {p}");
        }
    }

    #[test]
    fn larger_faces_weigh_more() {
        // Two faces around vertex 0: a big one in the plane z = 0 and a small one standing
        // on the edge 0-1. The normal leans towards the big face's +Z.
        let positions = [
            Vec3A::ZERO,
            Vec3A::new(100.0, 0.0, 0.0),
            Vec3A::new(0.0, 100.0, 0.0),
            Vec3A::new(0.0, 0.0, 1.0),
        ];
        let topology = Topology::from_triangles(4, &[[0, 1, 2], [0, 3, 1]]).expect("valid");
        let mut out = [Vec3A::ZERO; 4];
        vertex_normals(&topology, &positions, &mut out);
        // Face 1 lies in the plane y = 0, normal +Y; its area is 1/100 of face 0's.
        let expected = (Vec3A::Z * 10_000.0 + Vec3A::Y * 100.0).normalize();
        assert!(out[0].distance(expected) < 1e-6, "{}", out[0]);
        assert!(out[2].distance(Vec3A::Z) < 1e-6);
        assert!(out[3].distance(Vec3A::Y) < 1e-6);
    }

    #[test]
    fn degenerate_faces_give_zero() {
        let positions = [Vec3A::ZERO, Vec3A::X, Vec3A::X * 2.0];
        let topology = Topology::from_triangles(3, &[[0, 1, 2]]).expect("valid");
        let mut out = [Vec3A::ONE; 3];
        vertex_normals(&topology, &positions, &mut out);
        assert_eq!(out, [Vec3A::ZERO; 3]);
    }
}
