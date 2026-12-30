//! Shortest path along the edges of the mesh: the first guess of the geodesic.
//!
//! Dijkstra's algorithm with a Euclidean lower bound (A\*: Hart, Nilsson,
//! Raphael 1968) on the graph whose nodes are the vertices and whose arcs are
//! the edges, weighted by their length.
//!
//! **Why the result is optimal with several ends.** The source is a point of
//! the surface, not a vertex: the search starts from the vertices of the
//! element it lies on (*seeds*), each at its straight distance from the point.
//! The goal is a point too, reached from the vertices of its element
//! (*targets*) along a straight segment. The priority of a vertex `v` is
//! `g(v) + h(v)`, with `g` the best distance found and `h(v) = |v - goal|`.
//! `h` is consistent (`h(u) <= |u - v| + h(v)`, the triangle inequality), so
//! priorities never decrease along the search, and for a target `h` is exactly
//! the cost of its last leg: the first target taken from the queue ends the
//! shortest path from the source point to the goal point.
//!
//! Everything is `f32`: this path only chooses on which side of which vertex
//! the geodesic starts, its length is never reported.

use glam::Vec3A;
use mou_mesh::{Topology, VertexId};

/// "No vertex" in the parent links.
const NONE: u32 = u32::MAX;

/// Search state of a vertex.
///
/// The four fields are read together at every relaxation, at an index that
/// jumps around the mesh: one 16-byte record keeps them on one cache line,
/// where four parallel arrays would touch four.
#[derive(Debug, Clone, Copy)]
struct Node {
    /// Query in which `dist` and `parent` were last written.
    seen: u32,
    /// Query in which the vertex was taken from the queue with its final
    /// distance.
    closed: u32,
    /// Best distance from the source found so far, mm.
    dist: f32,
    /// The vertex before this one on that path; [`NONE`] for a seed.
    parent: u32,
}

/// Reusable A\* search over the vertices of one topology.
#[derive(Debug, Clone)]
pub(crate) struct VertexSearch {
    /// Adjacency in compressed rows: the neighbours of `v` are
    /// `neighbors[offsets[v]..offsets[v + 1]]`, counter-clockwise. Built once:
    /// reading a row is sequential, walking the fan through the twins is not.
    offsets: Vec<u32>,
    neighbors: Vec<u32>,
    nodes: Vec<Node>,
    /// Binary min-heap of `(priority, vertex)`. A vertex can be queued more
    /// than once; entries of closed vertices are skipped when they surface.
    heap: Vec<(f32, u32)>,
    /// Number of the current query: what "seen" and "closed" are compared to,
    /// so that starting a query does not touch the per-vertex array.
    generation: u32,
}

impl VertexSearch {
    /// Allocates everything a search on `topo` can need.
    pub(crate) fn new(topo: &Topology) -> Self {
        let vertex_count = topo.vertex_count() as usize;
        let arcs = 2 * topo.edge_count() as usize;
        let mut offsets = Vec::with_capacity(vertex_count + 1);
        let mut neighbors = Vec::with_capacity(arcs);
        for v in 0..topo.vertex_count() {
            offsets.push(len_u32(neighbors.len()));
            neighbors.extend(topo.neighbors(VertexId(v)).map(|n| n.0));
        }
        offsets.push(len_u32(neighbors.len()));
        Self {
            offsets,
            neighbors,
            nodes: vec![
                Node {
                    seen: 0,
                    closed: 0,
                    dist: f32::INFINITY,
                    parent: NONE,
                };
                vertex_count
            ],
            // A vertex is queued when an arc improves it, and an arc is looked
            // at once, from its end that closes first: at most one entry per
            // directed arc, plus the three seeds.
            heap: Vec::with_capacity(arcs + 3),
            generation: 0,
        }
    }

    /// Number of vertices of the topology the search was built for.
    pub(crate) fn vertex_count(&self) -> usize {
        self.nodes.len()
    }

    /// The largest number of edges that meet at a vertex.
    pub(crate) fn max_valence(&self) -> usize {
        self.offsets
            .windows(2)
            .map(|w| (w[1] - w[0]) as usize)
            .max()
            .unwrap_or(0)
    }

    /// Finds the shortest edge path from the `seeds` (vertex, distance from
    /// the source point) to the first of the `targets`, for a goal at `goal`,
    /// and writes its vertices into `path` in order, seed first.
    ///
    /// `false` if no target can be reached (`path` is then empty). `pos` must
    /// hold a position for every vertex. Non-finite distances are never
    /// queued, so a mesh with broken positions gives `false` or a path through
    /// its sound part, and the search always ends.
    ///
    /// Does not allocate: `path` needs room for one entry per vertex at most.
    pub(crate) fn run(
        &mut self,
        pos: &[Vec3A],
        seeds: &[(u32, f32)],
        targets: &[u32],
        goal: Vec3A,
        path: &mut Vec<u32>,
    ) -> bool {
        path.clear();
        self.heap.clear();
        self.next_generation();
        let generation = self.generation;

        for &(v, dist) in seeds {
            let node = &mut self.nodes[v as usize];
            let known = if node.seen == generation {
                node.dist
            } else {
                f32::INFINITY
            };
            if dist < known {
                *node = Node {
                    seen: generation,
                    closed: node.closed,
                    dist,
                    parent: NONE,
                };
                let priority = dist + pos[v as usize].distance(goal);
                self.push(priority, v);
            }
        }

        while let Some(u) = self.pop() {
            let node = &mut self.nodes[u as usize];
            if node.closed == generation {
                continue;
            }
            node.closed = generation;
            if targets.contains(&u) {
                // The parent links lead back to a seed without cycles: a
                // parent is always closed before its child.
                let mut v = u;
                while v != NONE {
                    path.push(v);
                    v = self.nodes[v as usize].parent;
                }
                path.reverse();
                return true;
            }
            let dist_u = node.dist;
            let pos_u = pos[u as usize];
            let row = self.offsets[u as usize] as usize..self.offsets[u as usize + 1] as usize;
            for i in row {
                let w = self.neighbors[i];
                let node = &mut self.nodes[w as usize];
                if node.closed == generation {
                    continue;
                }
                let pos_w = pos[w as usize];
                let dist = dist_u + pos_u.distance(pos_w);
                let known = if node.seen == generation {
                    node.dist
                } else {
                    f32::INFINITY
                };
                // False for NaN: a broken position is a wall, not a shortcut.
                if dist < known {
                    node.seen = generation;
                    node.dist = dist;
                    node.parent = u;
                    let priority = dist + pos_w.distance(goal);
                    self.push(priority, w);
                }
            }
        }
        false
    }

    /// Starts a new query. Generation 0 means "never": when the counter wraps
    /// (after four billion queries) the marks are wiped once.
    fn next_generation(&mut self) {
        if self.generation == u32::MAX {
            for node in &mut self.nodes {
                node.seen = 0;
                node.closed = 0;
            }
            self.generation = 0;
        }
        self.generation += 1;
    }

    fn push(&mut self, priority: f32, v: u32) {
        let mut i = self.heap.len();
        self.heap.push((priority, v));
        while i > 0 {
            let parent = (i - 1) / 2;
            if self.heap[parent].0 <= priority {
                break;
            }
            self.heap[i] = self.heap[parent];
            i = parent;
        }
        self.heap[i] = (priority, v);
    }

    fn pop(&mut self) -> Option<u32> {
        let (_, top) = *self.heap.first()?;
        let last = self.heap.pop()?;
        let len = self.heap.len();
        if len > 0 {
            // Sift the former last entry down from the root.
            let mut i = 0;
            loop {
                let mut child = 2 * i + 1;
                if child >= len {
                    break;
                }
                if child + 1 < len && self.heap[child + 1].0 < self.heap[child].0 {
                    child += 1;
                }
                if last.0 <= self.heap[child].0 {
                    break;
                }
                self.heap[i] = self.heap[child];
                i = child;
            }
            self.heap[i] = last;
        }
        Some(top)
    }

    /// Capacities of the buffers, for the test that nothing grows.
    #[cfg(test)]
    pub(crate) fn capacities(&self) -> [usize; 2] {
        [self.heap.capacity(), self.nodes.capacity()]
    }
}

/// Arc counts fit in `u32`: a topology has at most `u32::MAX` half-edges, and
/// there are two directed arcs per edge, one or two half-edges per edge.
#[allow(clippy::cast_possible_truncation)]
fn len_u32(len: usize) -> u32 {
    debug_assert!(u32::try_from(len).is_ok());
    len as u32
}

#[cfg(test)]
mod tests {
    use super::*;
    use mou_mesh::shapes::{self, GRID_CELL_MM};

    /// Vertex `(i, j)` of `grid(nx, ny)`.
    fn at(nx: u32, i: u32, j: u32) -> u32 {
        j * (nx + 1) + i
    }

    fn path_length(pos: &[Vec3A], path: &[u32]) -> f32 {
        path.windows(2)
            .map(|w| pos[w[0] as usize].distance(pos[w[1] as usize]))
            .sum()
    }

    #[test]
    fn follows_a_row_of_the_grid() {
        let shape = shapes::grid(6, 4);
        let mut search = VertexSearch::new(&shape.topology);
        let mut path = Vec::with_capacity(search.vertex_count());
        let (from, to) = (at(6, 0, 2), at(6, 6, 2));
        let goal = shape.positions[to as usize];
        assert!(search.run(&shape.positions, &[(from, 0.0)], &[to], goal, &mut path));
        assert_eq!(path.first(), Some(&from));
        assert_eq!(path.last(), Some(&to));
        assert_eq!(path.len(), 7);
        assert!((path_length(&shape.positions, &path) - 6.0 * GRID_CELL_MM).abs() < 1e-3);
    }

    /// Cells are split along the (i, j)-(i + 1, j + 1) diagonal: going from
    /// corner to corner of a square grid costs `n` diagonals.
    #[test]
    fn uses_the_diagonals() {
        let shape = shapes::grid(5, 5);
        let mut search = VertexSearch::new(&shape.topology);
        let mut path = Vec::with_capacity(search.vertex_count());
        let (from, to) = (at(5, 0, 0), at(5, 5, 5));
        let goal = shape.positions[to as usize];
        assert!(search.run(&shape.positions, &[(from, 0.0)], &[to], goal, &mut path));
        let expected = 5.0 * GRID_CELL_MM * 2.0_f32.sqrt();
        assert!((path_length(&shape.positions, &path) - expected).abs() < 1e-3);
    }

    /// The seed that is farther from the source point wins when the path
    /// through it is shorter overall.
    #[test]
    fn seeds_carry_their_distance() {
        let shape = shapes::grid(4, 1);
        let mut search = VertexSearch::new(&shape.topology);
        let mut path = Vec::with_capacity(search.vertex_count());
        let to = at(4, 4, 0);
        let goal = shape.positions[to as usize];
        let seeds = [(at(4, 0, 0), 0.0), (at(4, 1, 0), 25.0)];
        assert!(search.run(&shape.positions, &seeds, &[to], goal, &mut path));
        assert_eq!(path.first(), Some(&at(4, 0, 0)));
        let seeds = [(at(4, 0, 0), 20.0), (at(4, 1, 0), 5.0)];
        assert!(search.run(&shape.positions, &seeds, &[to], goal, &mut path));
        assert_eq!(path.first(), Some(&at(4, 1, 0)));
    }

    #[test]
    fn matches_plain_dijkstra_on_the_torus() {
        let shape = shapes::torus(24, 12);
        let pos = &shape.positions;
        let n = shape.topology.vertex_count();
        let mut search = VertexSearch::new(&shape.topology);
        let mut path = Vec::with_capacity(search.vertex_count());
        for (from, to) in [(0, 150), (7, 280), (33, 34), (100, 100), (5, 143)] {
            // Bellman-Ford as the oracle: no queue, no heuristic.
            let mut dist = vec![f32::INFINITY; n as usize];
            dist[from as usize] = 0.0;
            loop {
                let mut changed = false;
                for v in 0..n {
                    for w in shape.topology.neighbors(VertexId(v)) {
                        let d = dist[v as usize] + pos[v as usize].distance(pos[w.index()]);
                        if d < dist[w.index()] {
                            dist[w.index()] = d;
                            changed = true;
                        }
                    }
                }
                if !changed {
                    break;
                }
            }
            let goal = pos[to as usize];
            assert!(search.run(pos, &[(from, 0.0)], &[to], goal, &mut path));
            let length = path_length(pos, &path);
            assert!(
                (length - dist[to as usize]).abs() <= 1e-3,
                "{from} -> {to}: {length} against {}",
                dist[to as usize]
            );
        }
    }

    #[test]
    fn reports_an_unreachable_target() {
        // Two separate triangles.
        let topo = Topology::from_triangles(6, &[[0, 1, 2], [3, 4, 5]]).unwrap();
        let pos: Vec<Vec3A> = (0..6_u8)
            .map(|i| Vec3A::new(f32::from(i), f32::from(i % 2), 0.0))
            .collect();
        let mut search = VertexSearch::new(&topo);
        let mut path = Vec::with_capacity(search.vertex_count());
        assert!(!search.run(&pos, &[(0, 0.0)], &[4], pos[4], &mut path));
        assert_eq!(path, []);
        // And the search is usable again afterwards.
        assert!(search.run(&pos, &[(0, 0.0)], &[2], pos[2], &mut path));
        assert_eq!(path, [0, 2]);
    }

    #[test]
    fn broken_positions_are_walls() {
        let shape = shapes::grid(4, 1);
        let mut pos = shape.positions.clone();
        // Cut the strip in two with a column of NaN.
        pos[at(4, 2, 0) as usize] = Vec3A::NAN;
        pos[at(4, 2, 1) as usize] = Vec3A::NAN;
        let mut search = VertexSearch::new(&shape.topology);
        let mut path = Vec::with_capacity(search.vertex_count());
        let to = at(4, 4, 1);
        assert!(!search.run(&pos, &[(0, 0.0)], &[to], pos[to as usize], &mut path));
    }

    #[test]
    fn the_generation_counter_wraps() {
        let shape = shapes::grid(3, 3);
        let mut search = VertexSearch::new(&shape.topology);
        let mut path = Vec::with_capacity(search.vertex_count());
        let goal = shape.positions[15];
        assert!(search.run(&shape.positions, &[(0, 0.0)], &[15], goal, &mut path));
        let before = path.clone();
        search.generation = u32::MAX;
        assert!(search.run(&shape.positions, &[(0, 0.0)], &[15], goal, &mut path));
        assert_eq!(search.generation, 1);
        assert_eq!(path, before);
    }
}
