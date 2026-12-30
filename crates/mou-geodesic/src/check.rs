//! The test that a path is a geodesic: straight where it crosses edges, and
//! not shortenable where it touches vertices.
//!
//! **What a geodesic looks like** (Mitchell, Mount, Papadimitriou, "The
//! discrete geodesic problem", 1987, section 3). A locally shortest path on a
//! triangle mesh is straight inside every face; where it crosses an edge, the
//! two faces unfolded into one plane show a straight line (angle π); and it
//! can pass through a vertex only if the angle it leaves on *each* side is at
//! least π, unless the vertex is on the boundary of the surface, where only
//! the side with the surface counts. With less than π on one side, a shortcut
//! on that side would be shorter.
//!
//! The angles are measured in space, face by face: around a point, the angle
//! between two directions is the sum of the angles they span in each face in
//! between, which is what unfolding those faces would show.
//!
//! **Tolerance.** [`check_straight`] takes an angle `tol` (radians) for the
//! arithmetic. On top of it the test allows for the one thing that makes a
//! path of this crate deliberately inexact: a crossing within
//! [`CROSSING_SNAP`] of the end of an edge is stored as the vertex, up to
//! `CROSSING_SNAP · L` away (`L` the longest edge at that vertex; 1 µm for
//! 10 mm). Moving the ends of a segment of length `ℓ` by a total of `D`
//! turns it by at most `asin(D / (ℓ - D)) <= π D / ℓ` (for `D <= ℓ / 2`), so
//! the angle at a point is allowed to be off by `tol` plus that rotation for
//! each of its two segments, counting only the ends that are vertices.
//!
//! For the same reason a vertex also passes when the path is straight on
//! *one* side of it within that tolerance, whatever the other side: it is
//! then a straight line that runs within a hair of the vertex, stored as the
//! vertex. Such a line is a geodesic even beside a cone point, where no path
//! through the vertex itself would be.

use std::f64::consts::{PI, TAU};

use glam::{DVec3, Vec3A};
use mou_mesh::{EdgeId, PathError, PathPoint, SurfacePath, Topology, VertexId};

use crate::solver::CROSSING_SNAP;
use crate::unfold::{angle_3d, touches};

/// Why a path is not a geodesic. `index` is the position of the point in
/// `SurfacePath::points`.
#[derive(Debug, Clone, Copy, PartialEq, thiserror::Error)]
pub enum StraightnessError {
    /// The path does not pass `SurfacePath::validate`.
    #[error("the path is not valid: {0}")]
    Invalid(#[from] PathError),
    #[error("there are fewer positions than vertices")]
    MissingPositions,
    /// At a point inside a face or on an edge the path turns: `angle` is the
    /// unfolded angle between its two segments, which should be π.
    #[error("the path bends at point {index}: unfolded angle {angle} rad instead of π")]
    Bent { index: usize, angle: f64 },
    /// At a vertex the path leaves less than π on one side (`angle`) and is
    /// not straight on the other: it can be shortened around the vertex.
    #[error(
        "the path can be shortened around the vertex at point {index}: {angle} rad on one side"
    )]
    Shortcut { index: usize, angle: f64 },
}

/// Checks that `path` is a geodesic of the mesh `topo` with vertex positions
/// `pos`, within the angle `tol` in radians (see the [module docs](self) for
/// the exact rule and for what is allowed on top of `tol`).
///
/// Every point but the two ends of an open path is checked; a closed path is
/// checked all the way around. Paths of fewer than three points pass.
///
/// Never panics. Non-finite positions fail the check.
///
/// # Errors
/// The first point, in order, at which the path is not straight; or the
/// reason the path is not a valid path of this mesh at all.
pub fn check_straight(
    topo: &Topology,
    pos: &[Vec3A],
    path: &SurfacePath,
    tol: f64,
) -> Result<(), StraightnessError> {
    path.validate(topo)?;
    if pos.len() < topo.vertex_count() as usize {
        return Err(StraightnessError::MissingPositions);
    }
    let points = &path.points;
    let n = points.len();
    if n < 3 {
        return Ok(());
    }
    let range = if path.closed { 0..n } else { 1..n - 1 };
    let mesh = Mesh { topo, pos };
    for index in range {
        let before = &points[(index + n - 1) % n];
        let here = &points[index];
        let after = &points[(index + 1) % n];
        mesh.check_point(index, before, here, after, tol)?;
    }
    Ok(())
}

/// The mesh the check runs on.
struct Mesh<'a> {
    topo: &'a Topology,
    pos: &'a [Vec3A],
}

impl Mesh<'_> {
    fn vertex(&self, v: VertexId) -> DVec3 {
        self.pos[v.index()].as_dvec3()
    }

    /// How far a path point may be from the path it stands for: a vertex can
    /// replace a crossing up to [`CROSSING_SNAP`] of the longest edge that
    /// meets there; the other points are exact.
    fn snap_distance(&self, point: &PathPoint) -> f64 {
        let PathPoint::Vertex(v) = *point else {
            return 0.0;
        };
        let at = self.vertex(v);
        let longest = self
            .topo
            .neighbors(v)
            .map(|n| at.distance(self.vertex(n)))
            .fold(0.0, f64::max);
        CROSSING_SNAP * longest
    }

    fn check_point(
        &self,
        index: usize,
        before: &PathPoint,
        here: &PathPoint,
        after: &PathPoint,
        tol: f64,
    ) -> Result<(), StraightnessError> {
        let at = here.position_f64(self.topo, self.pos);
        let to_before = before.position_f64(self.topo, self.pos) - at;
        let to_after = after.position_f64(self.topo, self.pos) - at;

        let moved = self.snap_distance(here);
        let slack = tol
            + rotation(moved + self.snap_distance(before), to_before.length())
            + rotation(moved + self.snap_distance(after), to_after.length());

        match *here {
            PathPoint::Face(_) => {
                // Both neighbours are in this face: a plain angle in space.
                let angle = angle_3d(to_before, to_after);
                straight(angle, slack)
                    .then_some(())
                    .ok_or(StraightnessError::Bent { index, angle })
            }
            PathPoint::Edge { edge, .. } => {
                let angle = (self.direction_at_edge(edge, after, to_after)
                    - self.direction_at_edge(edge, before, to_before))
                .rem_euclid(TAU);
                straight(angle, slack)
                    .then_some(())
                    .ok_or(StraightnessError::Bent { index, angle })
            }
            PathPoint::Vertex(v) => {
                let fan = self.fan(v, [(before, to_before), (after, to_after)]);
                let between = fan.direction[1] - fan.direction[0];
                let (one, other) = if self.topo.is_boundary_vertex(v) {
                    // The fan is open: the surface is on one side only, and
                    // that side must not offer a shortcut.
                    (between.abs(), f64::INFINITY)
                } else {
                    let one = between.rem_euclid(fan.total);
                    (one, fan.total - one)
                };
                let wide_enough = one >= PI - slack && other >= PI - slack;
                if wide_enough || straight(one, slack) || straight(other, slack) {
                    Ok(())
                } else {
                    // NaN ends up here too: every comparison above is false.
                    let angle = one.min(other);
                    Err(StraightnessError::Shortcut { index, angle })
                }
            }
        }
    }

    /// Direction from a point of `edge` towards `to`, which lies at `offset`
    /// from it on one of the faces of the edge: an angle in `[0, 2π]`
    /// measured counter-clockwise from the direction of the edge, in the
    /// plane of the two faces unfolded about it. `[0, π]` is the face of the
    /// half-edge that names the edge, `[π, 2π]` the one of its twin.
    fn direction_at_edge(&self, edge: EdgeId, to: &PathPoint, offset: DVec3) -> f64 {
        let h = edge.halfedge();
        let [a, b] = self.topo.edge_vertices(edge);
        let along = self.vertex(b) - self.vertex(a);
        if touches(self.topo, to, h.face()) {
            angle_3d(along, offset)
        } else {
            // Seen from the twin's face its own half-edge runs backwards.
            PI + angle_3d(-along, offset)
        }
    }

    /// Walks the faces around `v` counter-clockwise, adding up their angles
    /// at `v`, and places the two `targets` (a point on one of those faces
    /// and its offset from `v`) on that scale.
    ///
    /// The scale starts at the first edge of the fan: a direction is the sum
    /// of the angles of the faces before the one that holds the target, plus
    /// the angle inside that face from its first edge. NaN for a target that
    /// is on none of the faces.
    fn fan(&self, v: VertexId, targets: [(&PathPoint, DVec3); 2]) -> Fan {
        let at = self.vertex(v);
        let mut total = 0.0;
        let mut direction = [f64::NAN; 2];
        for h in self.topo.outgoing(v) {
            let first_edge = self.vertex(self.topo.dest(h)) - at;
            let last_edge = self.vertex(self.topo.origin(h.prev())) - at;
            for (slot, (target, offset)) in direction.iter_mut().zip(targets) {
                // The first face that holds it: a target on an edge shared
                // by two faces gets the same direction from either.
                if slot.is_nan() && touches(self.topo, target, h.face()) {
                    *slot = total + angle_3d(first_edge, offset);
                }
            }
            total += angle_3d(first_edge, last_edge);
        }
        Fan { total, direction }
    }
}

/// Angles around a vertex.
struct Fan {
    /// Sum of the angles of all the faces at the vertex.
    total: f64,
    /// Direction of the two targets, from the first edge of the fan.
    direction: [f64; 2],
}

/// Whether an angle is π within `slack`. False for NaN.
fn straight(angle: f64, slack: f64) -> bool {
    (angle - PI).abs() <= slack
}

/// Upper bound of the rotation of a segment of length `len` whose ends are
/// moved by `moved` in total: `asin(moved / (len - moved)) <= π moved / len`
/// while `moved <= len / 2`, and no bound beyond that.
fn rotation(moved: f64, len: f64) -> f64 {
    if moved >= 0.5 * len {
        PI
    } else {
        PI * moved / len
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mou_mesh::shapes::{self, GRID_CELL_MM};
    use mou_mesh::{FaceId, HalfEdgeId, SurfacePoint};

    const TOL: f64 = 1e-9;

    /// Vertex `(i, j)` of `grid(nx, ny)`.
    fn at(nx: u32, i: u32, j: u32) -> VertexId {
        VertexId(j * (nx + 1) + i)
    }

    /// The edge between two adjacent vertices and the parameter of the point
    /// at fraction `s` from `a` to `b`.
    fn on_edge(topo: &Topology, a: VertexId, b: VertexId, s: f64) -> PathPoint {
        let h = topo
            .outgoing(a)
            .chain(topo.outgoing(b))
            .find(|&h| {
                (topo.origin(h) == a && topo.dest(h) == b)
                    || (topo.origin(h) == b && topo.dest(h) == a)
            })
            .unwrap();
        let edge = topo.edge(h);
        let [from, _] = topo.edge_vertices(edge);
        PathPoint::Edge {
            edge,
            t: if from == a { s } else { 1.0 - s },
        }
    }

    fn open(points: Vec<PathPoint>) -> SurfacePath {
        SurfacePath {
            points,
            closed: false,
        }
    }

    #[test]
    fn a_straight_line_across_edges_passes_and_a_bent_one_fails() {
        let shape = shapes::grid(3, 2);
        let (topo, pos) = (&shape.topology, &shape.positions);
        // The line y = 5 mm: it crosses the verticals x = 10 and x = 20 at
        // their middle and the diagonals of the cells half-way.
        let v = |i, j| at(3, i, j);
        let line = open(vec![
            on_edge(topo, v(0, 0), v(0, 1), 0.5),
            on_edge(topo, v(0, 0), v(1, 1), 0.5),
            on_edge(topo, v(1, 0), v(1, 1), 0.5),
            on_edge(topo, v(1, 0), v(2, 1), 0.5),
            on_edge(topo, v(2, 0), v(2, 1), 0.5),
        ]);
        assert_eq!(check_straight(topo, pos, &line, TOL), Ok(()));

        // Move the middle crossing: the path bends there and at its
        // neighbours.
        let mut bent = line.clone();
        bent.points[2] = on_edge(topo, v(1, 0), v(1, 1), 0.6);
        let error = check_straight(topo, pos, &bent, TOL).unwrap_err();
        assert!(matches!(error, StraightnessError::Bent { index: 1, .. }));
        // A tolerance as wide as the bend lets it through.
        assert_eq!(check_straight(topo, pos, &bent, 0.5), Ok(()));
    }

    #[test]
    fn a_path_through_a_flat_vertex_passes_only_if_straight() {
        let shape = shapes::grid(2, 2);
        let (topo, pos) = (&shape.topology, &shape.positions);
        let v = |i, j| at(2, i, j);
        let centre = PathPoint::Vertex(v(1, 1));
        // Straight through the centre along x, y and the diagonal.
        for (a, b) in [(v(0, 1), v(2, 1)), (v(1, 0), v(1, 2)), (v(0, 0), v(2, 2))] {
            let path = open(vec![PathPoint::Vertex(a), centre, PathPoint::Vertex(b)]);
            assert_eq!(check_straight(topo, pos, &path, TOL), Ok(()), "{a} {b}");
        }
        // A right angle at the centre: π/2 on one side.
        let corner = open(vec![
            PathPoint::Vertex(v(0, 1)),
            centre,
            PathPoint::Vertex(v(1, 2)),
        ]);
        let error = check_straight(topo, pos, &corner, TOL).unwrap_err();
        let StraightnessError::Shortcut { index: 1, angle } = error else {
            panic!("{error:?}");
        };
        assert!((angle - PI / 2.0).abs() < 1e-9);
        // From mid-edge points, crossing no vertex of the grid but the centre.
        let slanted = open(vec![
            on_edge(topo, v(0, 0), v(1, 0), 0.5),
            centre,
            on_edge(topo, v(1, 2), v(2, 2), 0.5),
        ]);
        assert_eq!(check_straight(topo, pos, &slanted, TOL), Ok(()));
    }

    /// Along the boundary only the side with the surface counts: following a
    /// straight border is fine, turning around a convex corner of the domain
    /// is a path that the surface itself could shorten.
    #[test]
    fn boundary_vertices_are_judged_on_the_side_of_the_surface() {
        let shape = shapes::grid(2, 2);
        let (topo, pos) = (&shape.topology, &shape.positions);
        let v = |i, j| at(2, i, j);
        let border = open(vec![
            PathPoint::Vertex(v(0, 0)),
            PathPoint::Vertex(v(1, 0)),
            PathPoint::Vertex(v(2, 0)),
        ]);
        assert_eq!(check_straight(topo, pos, &border, TOL), Ok(()));
        let around_the_corner = open(vec![
            PathPoint::Vertex(v(1, 0)),
            PathPoint::Vertex(v(2, 0)),
            PathPoint::Vertex(v(2, 1)),
        ]);
        assert!(matches!(
            check_straight(topo, pos, &around_the_corner, TOL),
            Err(StraightnessError::Shortcut { index: 1, .. })
        ));
        // A point of a boundary edge with the path running along the edge.
        let along = open(vec![
            PathPoint::Vertex(v(0, 0)),
            on_edge(topo, v(0, 0), v(1, 0), 0.5),
            PathPoint::Vertex(v(1, 0)),
        ]);
        assert_eq!(check_straight(topo, pos, &along, TOL), Ok(()));
        // The path touches the boundary edge and bounces back inside:
        // (5, 5), (5, 0), (10, 10).
        let bounce = open(vec![
            on_edge(topo, v(0, 0), v(1, 1), 0.5),
            on_edge(topo, v(0, 0), v(1, 0), 0.5),
            PathPoint::Vertex(v(1, 1)),
        ]);
        assert!(matches!(
            check_straight(topo, pos, &bounce, TOL),
            Err(StraightnessError::Bent { index: 1, .. })
        ));
    }

    /// A reflex corner of the domain: the L made of three cells of a 2 x 2
    /// grid. A path between the two arms may turn around the inner corner,
    /// away from the missing cell, and may not turn towards it.
    #[test]
    fn turning_around_a_reflex_boundary_corner_passes() {
        // Without cell (1, 1): its two faces are the only ones that use
        // vertex (2, 2), the last one.
        let full = shapes::grid(2, 2);
        let tris: Vec<[u32; 3]> = full
            .topology
            .triangles()
            .iter()
            .copied()
            .filter(|t| !t.contains(&8))
            .collect();
        assert_eq!(tris.len(), 6);
        let topo = Topology::from_triangles(8, &tris).unwrap();
        let pos = &full.positions[..8];
        let v = |i, j| at(2, i, j);
        let corner = PathPoint::Vertex(v(1, 1));
        assert!(topo.is_boundary_vertex(v(1, 1)));
        // From the diagonal of cell (1, 0) to the diagonal of cell (0, 1),
        // through the corner (10, 10); `s` is measured from the lower end.
        let through = |s: f64| {
            open(vec![
                on_edge(&topo, v(1, 0), v(2, 1), s),
                corner,
                on_edge(&topo, v(0, 1), v(1, 2), s),
            ])
        };
        // (15, 5), (10, 10), (5, 15): in a line.
        assert_eq!(check_straight(&topo, pos, &through(0.5), TOL), Ok(()));
        // (18, 8), (10, 10), (8, 18): the path wraps around the corner, with
        // 242° on the side of the surface.
        assert_eq!(check_straight(&topo, pos, &through(0.8), TOL), Ok(()));
        // (12, 2), (10, 10), (2, 12): 118° on the side of the surface.
        let error = check_straight(&topo, pos, &through(0.2), TOL).unwrap_err();
        let StraightnessError::Shortcut { index: 1, angle } = error else {
            panic!("{error:?}");
        };
        assert!((angle.to_degrees() - 118.07).abs() < 0.01, "{angle}");
    }

    /// At a corner of the cube the faces add up to 3π/2: a path through it
    /// is not a geodesic, unless it is straight on one side, and then it
    /// stands for a line that passes beside the corner.
    #[test]
    fn a_cone_point_passes_only_with_a_straight_side() {
        let shape = shapes::cube();
        let (topo, pos) = (&shape.topology, &shape.positions);
        let distance = |a: VertexId, b: VertexId| (pos[a.index()] - pos[b.index()]).length();
        // A corner where a face diagonal ends, and its neighbours in order.
        let (corner, fan) = (0..8)
            .map(VertexId)
            .map(|v| (v, topo.neighbors(v).collect::<Vec<_>>()))
            .find(|(v, fan)| fan.iter().any(|&n| distance(*v, n) > 101.0))
            .unwrap();
        let through = |a: VertexId, b: VertexId| {
            open(vec![
                PathPoint::Vertex(a),
                PathPoint::Vertex(corner),
                PathPoint::Vertex(b),
            ])
        };
        let edges: Vec<VertexId> = fan
            .iter()
            .copied()
            .filter(|&n| distance(corner, n) < 101.0)
            .collect();
        assert_eq!(edges.len(), 3);
        // Two edges of the cube: π/2 across their face, π across the other
        // two faces unfolded.
        assert_eq!(
            check_straight(topo, pos, &through(edges[0], edges[1]), TOL),
            Ok(())
        );
        // An edge and the diagonal next to it: π/4 on one side, 5π/4 on the
        // other.
        let diagonal = fan
            .iter()
            .position(|&n| distance(corner, n) > 101.0)
            .unwrap();
        let beside = fan[(diagonal + 1) % fan.len()];
        let error = check_straight(topo, pos, &through(fan[diagonal], beside), TOL).unwrap_err();
        let StraightnessError::Shortcut { index: 1, angle } = error else {
            panic!("{error:?}");
        };
        assert!((angle - PI / 4.0).abs() < 1e-6, "{angle}");
    }

    /// A crossing stored as a vertex is up to `CROSSING_SNAP` of an edge off
    /// the line: the check allows for that, and not for ten times as much.
    #[test]
    fn the_allowance_for_snapped_vertices_is_tight() {
        let shape = shapes::grid(4, 2);
        let (topo, pos) = (&shape.topology, &shape.positions);
        let v = |i, j| at(4, i, j);
        let cell = f64::from(GRID_CELL_MM);
        // The line y = 3 - drop + 0.35 x passes `drop` mm under the vertex
        // (20, 10). The path has the vertex in place of the two crossings
        // next to it, as the solver writes it.
        let path_with_drop = |drop: f64| {
            open(vec![
                // x = 0.
                on_edge(topo, v(0, 0), v(0, 1), (3.0 - drop) / cell),
                // The diagonal y = x.
                on_edge(topo, v(0, 0), v(1, 1), (3.0 - drop) / 0.65 / cell),
                // x = 10.
                on_edge(topo, v(1, 0), v(1, 1), (6.5 - drop) / cell),
                PathPoint::Vertex(v(2, 1)),
                // x = 30.
                on_edge(topo, v(3, 1), v(3, 2), (3.5 - drop) / cell),
                // The diagonal y - 10 = x - 30.
                on_edge(topo, v(3, 1), v(4, 2), (3.5 - drop) / 0.65 / cell),
                // x = 40.
                on_edge(topo, v(4, 1), v(4, 2), (7.0 - drop) / cell),
            ])
        };
        assert_eq!(check_straight(topo, pos, &path_with_drop(0.0), TOL), Ok(()));
        // The longest edge at the vertex is a diagonal.
        let allowed = CROSSING_SNAP * cell * 2.0_f64.sqrt();
        assert_eq!(
            check_straight(topo, pos, &path_with_drop(allowed), TOL),
            Ok(())
        );
        // The bound has some room (the factor π and the worst direction),
        // but not an order of magnitude.
        assert!(matches!(
            check_straight(topo, pos, &path_with_drop(10.0 * allowed), TOL),
            Err(StraightnessError::Bent { index: 2, .. })
        ));
        // Without a vertex in sight nothing is allowed beyond `tol`.
        let mut moved = path_with_drop(0.0);
        moved.points[1] = on_edge(topo, v(0, 0), v(1, 1), (3.0 + allowed) / 0.65 / cell);
        assert!(matches!(
            check_straight(topo, pos, &moved, TOL),
            Err(StraightnessError::Bent { index: 1, .. })
        ));
    }

    #[test]
    fn a_point_inside_a_face_must_be_in_line_with_its_neighbours() {
        let shape = shapes::grid(1, 1);
        let (topo, pos) = (&shape.topology, &shape.positions);
        // Face 0 is (0, 0), (10, 0), (10, 10), so (u, v) is the point
        // (10 (u + v), 10 v); half-edge 0 is its bottom side.
        let inside = |u, v| PathPoint::Face(SurfacePoint::new(FaceId(0), [u, v]).unwrap());
        let from = PathPoint::Edge {
            edge: topo.edge(HalfEdgeId(0)),
            t: 0.5,
        };
        let to = PathPoint::Vertex(at(1, 1, 1));
        // From (5, 0) to (10, 10) through (7.5, 5), then through (7.5, 2.5).
        let on_line = open(vec![from, inside(0.25, 0.5), to]);
        assert_eq!(check_straight(topo, pos, &on_line, 1e-6), Ok(()));
        let off_line = open(vec![from, inside(0.5, 0.25), to]);
        assert!(matches!(
            check_straight(topo, pos, &off_line, 1e-6),
            Err(StraightnessError::Bent { index: 1, .. })
        ));
    }

    #[test]
    fn invalid_input_is_an_error_not_a_panic() {
        let shape = shapes::grid(2, 2);
        let (topo, pos) = (&shape.topology, &shape.positions);
        let v = |i, j| PathPoint::Vertex(at(2, i, j));
        // Not a path: the first two vertices share no face.
        let jump = open(vec![v(0, 0), v(2, 2), v(2, 1)]);
        assert!(matches!(
            check_straight(topo, pos, &jump, TOL),
            Err(StraightnessError::Invalid(PathError::NoCommonFace {
                index: 0
            }))
        ));
        let line = open(vec![v(0, 1), v(1, 1), v(2, 1)]);
        assert_eq!(check_straight(topo, pos, &line, TOL), Ok(()));
        assert_eq!(
            check_straight(topo, &pos[..4], &line, TOL),
            Err(StraightnessError::MissingPositions)
        );
        // Vertex (1, 1) has no position.
        let mut broken = pos.clone();
        broken[4] = Vec3A::NAN;
        assert!(matches!(
            check_straight(topo, &broken, &line, TOL),
            Err(StraightnessError::Shortcut { index: 1, .. })
        ));
        // A NaN tolerance lets nothing through.
        assert!(check_straight(topo, pos, &line, f64::NAN).is_err());
        // Short paths have nothing to check.
        let short = open(vec![v(0, 0), v(1, 1)]);
        assert_eq!(check_straight(topo, pos, &short, TOL), Ok(()));
        assert_eq!(check_straight(topo, pos, &open(Vec::new()), TOL), Ok(()));
    }

    /// A closed path is checked at every point, the first and the last
    /// included. On a torus the inner equator runs through saddle vertices
    /// (more than π on each side: a closed geodesic), the outer one through
    /// cone-like vertices (less than π on each side).
    #[test]
    fn a_closed_path_is_checked_all_around() {
        let (n, m) = (8_u32, 6_u32);
        let shape = shapes::torus(n, m);
        let (topo, pos) = (&shape.topology, &shape.positions);
        let ring = |j: u32| SurfacePath {
            points: (0..n)
                .map(|i| PathPoint::Vertex(VertexId(i * m + j)))
                .collect(),
            closed: true,
        };
        // j = m / 2 is the ring nearest to the axis.
        assert_eq!(check_straight(topo, pos, &ring(m / 2), TOL), Ok(()));
        assert!(matches!(
            check_straight(topo, pos, &ring(0), TOL),
            Err(StraightnessError::Shortcut { index: 0, .. })
        ));
        // The same inner ring as an open path: the ends are not checked, and
        // bending the path at its first point goes unnoticed, at its second
        // it does not.
        let mut open_ring = ring(m / 2);
        open_ring.closed = false;
        open_ring.points[0] = PathPoint::Vertex(VertexId(m / 2 - 1));
        let result = check_straight(topo, pos, &open_ring, TOL);
        assert!(matches!(
            result,
            Err(StraightnessError::Shortcut { index: 1, .. })
        ));
    }
}
