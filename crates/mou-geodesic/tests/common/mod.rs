//! What the curve tests share: the check that a line does not fold back on
//! itself (review M1-1, problem M3).

use std::f64::consts::PI;

use glam::{DVec3, Vec3A};
use mou_mesh::{PathPoint, SurfacePath, Topology};

/// A turn sharper than this between two consecutive segments of a path,
/// away from the nodes, is the line folding back on itself, degrees. A
/// smooth line sampled every few millimetres turns by a few degrees per
/// point, and a geodesic does not turn at all where it crosses an edge.
pub const FOLD_DEG: f64 = 150.0;

/// Sharpest turn, in degrees, between two consecutive segments of `path`,
/// and the index of the point it is at. `None` for a path without such a
/// pair of segments.
///
/// The turns are those of the points of the path as they are, not of a
/// resampled line: a fold shorter than a millimetre is still two segments
/// that overlap. The nodes (`node_index`, as in `CurvePath`) are left out: a
/// line may turn back at a node because the user put the nodes that way.
///
/// The turn is measured on the surface. At a point on an edge, between a
/// segment in one face and a segment in the other, it is the turn with the
/// two faces laid flat: a straight line over a sharp crease of the mesh does
/// not count as a turn. Everywhere else (two segments in one face, a point
/// on a vertex) it is the turn in space: a geodesic through a vertex at the
/// bottom of a crease does turn in space, by up to 144° on the body.
///
/// Consecutive points at the same place cannot be told from one point: they
/// are one point here, a node if any of them is.
pub fn sharpest_turn_off_nodes(
    topo: &Topology,
    pos: &[Vec3A],
    path: &SurfacePath,
    node_index: &[u32],
) -> Option<(usize, f64)> {
    let count = path.points.len();
    let is_node = |i: usize| {
        node_index
            .iter()
            .any(|&n| n as usize == i || (path.closed && n as usize == count && i == 0))
    };
    // (index of the first point of the group, its position, whether a node)
    let mut line: Vec<(usize, DVec3, bool)> = Vec::with_capacity(count);
    for (i, point) in path.points.iter().enumerate() {
        let at = point.position_f64(topo, pos);
        match line.last_mut() {
            Some(last) if last.1 == at => last.2 |= is_node(i),
            _ => line.push((i, at, is_node(i))),
        }
    }
    if path.closed && line.len() > 1 && line[0].1 == line[line.len() - 1].1 {
        let last = line.pop().expect("more than one group");
        line[0].2 |= last.2;
    }
    let groups = line.len();
    if groups < 3 {
        return None;
    }
    let range = if path.closed {
        0..groups
    } else {
        1..groups - 1
    };
    range
        .filter(|&g| !line[g].2)
        .map(|g| {
            let (before, after) = (line[(g + groups - 1) % groups], line[(g + 1) % groups]);
            let (index, at, _) = line[g];
            let mut turn = (at - before.1).angle_between(after.1 - at);
            let (from, through, to) = (
                &path.points[before.0],
                &path.points[index],
                &path.points[after.0],
            );
            if let PathPoint::Edge { edge, .. } = *through {
                let h = edge.halfedge();
                let in_one_face = [Some(h), topo.twin(h)].into_iter().flatten().any(|h| {
                    let face = topo.face_of(h);
                    from.on_face(topo, face).is_some() && to.on_face(topo, face).is_some()
                });
                if !in_one_face {
                    // Laid flat, the two segments are on opposite sides of
                    // the edge: the angle between them is the sum of the
                    // angles they make with it.
                    let [a, b] = topo.edge_vertices(edge).map(|v| pos[v.index()].as_dvec3());
                    let along = b - a;
                    let angle =
                        (before.1 - at).angle_between(along) + (after.1 - at).angle_between(along);
                    turn = (PI - angle).abs();
                }
            }
            (index, turn.to_degrees())
        })
        .max_by(|a, b| a.1.total_cmp(&b.1))
}

/// Turn of `path` at each of its points, degrees, as a piece of cloth cut
/// along the path shows it once laid flat: positive to the left, seen from
/// outside. NaN at the two ends of an open path and where a point has no
/// direction (a neighbour at the same place).
///
/// Around a point the directions are angles on a scale that goes once round
/// it counter-clockwise: the plane of the face inside a face, the two faces
/// unfolded about the edge on an edge (`2π` in all), the fan of faces around
/// a vertex (their angles there add up to `Θ`, which is not `2π` where the
/// surface is curved). The piece on the left of the path has at the point
/// the angle `left` from the way out, counter-clockwise, to the way in, and
/// its edge turns by `π − left`; the piece on the right has the rest of the
/// scale, and its edge turns by `Θ − left − π`. Inside a face and on an edge
/// the two are the same number. At a vertex they differ by the curvature of
/// the surface there, and the one given is the larger in size: the corner
/// that one of the two pieces has.
#[allow(dead_code)]
pub fn turns_in_plane(topo: &Topology, pos: &[Vec3A], path: &SurfacePath) -> Vec<f64> {
    use std::f64::consts::TAU;
    let count = path.points.len();
    let at = |v: mou_mesh::VertexId| pos[v.index()].as_dvec3();
    (0..count)
        .map(|i| {
            if !path.closed && (i == 0 || i + 1 == count) || count < 3 {
                return f64::NAN;
            }
            let here = &path.points[i];
            let origin = here.position_f64(topo, pos);
            let ends = [
                &path.points[(i + count - 1) % count],
                &path.points[(i + 1) % count],
            ];
            // Direction of each neighbour on the scale.
            let mut total = TAU;
            let mut direction = [f64::NAN; 2];
            for (slot, end) in direction.iter_mut().zip(ends) {
                let offset = end.position_f64(topo, pos) - origin;
                if offset.length() == 0.0 {
                    continue;
                }
                match *here {
                    PathPoint::Face(inside) => {
                        let [corner, second, third] = topo.face_vertices(inside.face).map(at);
                        let along = (second - corner).normalize();
                        let across = (second - corner)
                            .cross(third - corner)
                            .normalize()
                            .cross(along);
                        *slot = offset.dot(across).atan2(offset.dot(along)).rem_euclid(TAU);
                    }
                    PathPoint::Edge { edge, .. } => {
                        let h = edge.halfedge();
                        let [a, b] = topo.edge_vertices(edge).map(at);
                        *slot = if end.on_face(topo, topo.face_of(h)).is_some() {
                            (b - a).angle_between(offset)
                        } else {
                            PI + (a - b).angle_between(offset)
                        };
                    }
                    PathPoint::Vertex(v) => {
                        total = 0.0;
                        for h in topo.outgoing(v) {
                            let first = at(topo.dest(h)) - origin;
                            let last = at(topo.origin(topo.prev(h))) - origin;
                            if slot.is_nan() && end.on_face(topo, topo.face_of(h)).is_some() {
                                *slot = total + first.angle_between(offset);
                            }
                            total += first.angle_between(last);
                        }
                    }
                }
            }
            let left = (direction[0] - direction[1]).rem_euclid(total);
            let sides = [PI - left, total - left - PI];
            let worse = if sides[0].abs() >= sides[1].abs() {
                sides[0]
            } else {
                sides[1]
            };
            worse.to_degrees()
        })
        .collect()
}
