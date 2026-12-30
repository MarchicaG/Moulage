//! The buffers of a flattening, reused from one piece to the next (D39).

use mou_mesh::{HalfEdgeId, Topology};

use super::lscm::LscmStats;
use super::sparse::{SolveError, SpdSystem};

/// Everything a flattening needs besides its input and its output: once it
/// has grown to the size of a piece, flattening that piece again allocates
/// nothing, and neither does `faer` (see [`SpdSystem`]).
///
/// It remembers the triangles of the last piece. A piece with the same
/// triangles, which is what [`PieceMesh::same_shape`] implies, on new
/// positions (another size of the body while the lines are stale, D31)
/// reuses the pattern of the matrix and the structure of its Cholesky
/// factor; only the numbers are computed again.
///
/// [`PieceMesh::same_shape`]: crate::piece::PieceMesh::same_shape
#[derive(Debug, Default)]
pub struct FlattenWorkspace {
    /// The triangles the structure below was built for, and how many
    /// vertices they are of (one that no triangle uses still has its two
    /// unknowns).
    pub(super) shape: Vec<u32>,
    shape_vertices: u32,
    /// `shape` and the neighbours below belong together.
    ready: bool,
    /// The pattern of the conformal system and its slots are those of
    /// `shape`.
    conformal_ready: bool,
    /// The pattern of the rigid system and its slots are those of `shape`.
    rigid_ready: bool,
    /// Per vertex, where its neighbours with a larger index start in
    /// `higher`; one more than the vertices.
    pub(super) higher_start: Vec<u32>,
    /// The neighbours with a larger index of every vertex, increasing.
    pub(super) higher: Vec<u32>,
    /// The system of the conformal map: two unknowns per vertex.
    pub(super) conformal: SpdSystem,
    /// Per face and corner: the entry of the conformal matrix where the 2×2
    /// block of the edge opposite the corner starts (column `2 lo`, row
    /// `2 hi`, for the ends `lo < hi` of the edge).
    pub(super) conformal_slots: Vec<[u32; 3]>,
    /// The system of the rigid steps (ARAP): one unknown per vertex, solved
    /// for `u` and `v` at once.
    pub(super) rigid: SpdSystem,
    /// Per face and corner: the entry of the rigid matrix of the edge
    /// opposite the corner (column of its smaller end, row of the larger).
    pub(super) rigid_slots: Vec<[u32; 3]>,
    /// The links the pattern of the rigid matrix was built with.
    rigid_links: Vec<[u32; 2]>,
    /// The system of the settling (Newton's method on the same energy):
    /// two unknowns per vertex, `2 v` its `u` and `2 v + 1` its `v`, with a
    /// full 2 × 2 block wherever the rigid matrix has an entry.
    /// It is analysed when the settling of a piece first asks, and
    /// forgotten with the pattern of the rigid system.
    pub(super) newton: SpdSystem,
    /// Right-hand side and solution.
    pub(super) rhs: Vec<f64>,
    /// What the last conformal map did.
    pub(super) stats: LscmStats,
}

impl FlattenWorkspace {
    /// An empty workspace.
    pub fn new() -> Self {
        Self::default()
    }

    /// Forgets the last piece: the next flattening analyses its matrix
    /// again, whatever the piece. The buffers keep their capacity.
    pub fn forget(&mut self) {
        self.ready = false;
    }

    /// What the last call of [`lscm`](super::lscm()) did; of the calls that
    /// failed, whatever they had got to.
    pub fn lscm_stats(&self) -> &LscmStats {
        &self.stats
    }

    /// Entries of the conformal matrix (lower triangle) and of its Cholesky
    /// factor, for the piece at hand.
    pub fn conformal_nnz(&self) -> (usize, usize) {
        (self.conformal.nnz(), self.conformal.factor_nnz())
    }

    /// Entries of the rigid matrix (lower triangle) and of its Cholesky
    /// factor, for the piece at hand.
    pub fn rigid_nnz(&self) -> (usize, usize) {
        (self.rigid.nnz(), self.rigid.factor_nnz())
    }

    /// Makes the neighbours of the vertices of `topo` ready. Returns whether
    /// what was there was that of the same triangles already; if not, the
    /// patterns of the two systems are forgotten.
    fn prepare(&mut self, topo: &Topology) -> bool {
        if self.ready && self.shape_vertices == topo.vertex_count() && self.shape == topo.indices()
        {
            return true;
        }
        self.ready = false;
        self.conformal_ready = false;
        self.rigid_ready = false;
        self.newton.start(0);
        self.shape_vertices = topo.vertex_count();
        self.shape.clear();
        self.shape.extend_from_slice(topo.indices());
        self.neighbours(topo);
        self.ready = true;
        false
    }

    /// Makes the structure of the conformal system ready for the triangles
    /// of `topo`: neighbours, pattern of the matrix, structure of its
    /// factor, slots of the faces. Returns whether it was all there already
    /// and nothing had to be done.
    pub(super) fn prepare_conformal(&mut self, topo: &Topology) -> Result<bool, SolveError> {
        if self.prepare(topo) && self.conformal_ready {
            return Ok(true);
        }
        self.conformal_pattern(topo)?;
        self.conformal_ready = true;
        Ok(false)
    }

    /// The same for the rigid system, which has one entry more for every
    /// pair of `links`: two vertices that are not the ends of an edge and
    /// may be tied together all the same (the lips of a dart). `links` is
    /// sorted, each pair with its smaller vertex first.
    pub(super) fn prepare_rigid(
        &mut self,
        topo: &Topology,
        links: &[[u32; 2]],
    ) -> Result<bool, SolveError> {
        if self.prepare(topo) && self.rigid_ready && self.rigid_links == links {
            return Ok(true);
        }
        self.rigid_ready = false;
        self.newton.start(0);
        self.rigid_links.clear();
        self.rigid_links.extend_from_slice(links);
        self.rigid_pattern(topo)?;
        self.rigid_ready = true;
        Ok(false)
    }

    /// Makes the structure of the Newton system ready for the piece the
    /// rigid system is ready for: its pattern, with two unknowns per vertex
    /// and a 2 × 2 block per entry, and the structure of its factor.
    /// Returns whether it was there already. Only the settling asks for it:
    /// a piece that is only shown never pays for the analysis.
    pub(super) fn prepare_newton(&mut self) -> Result<bool, SolveError> {
        if !self.rigid_ready {
            return Err(SolveError::Shape);
        }
        let (rigid, newton) = (&self.rigid, &mut self.newton);
        let n = rigid.dim();
        if newton.is_analysed() && newton.dim() == 2 * n {
            return Ok(true);
        }
        newton.start(2 * n);
        for v in 0..n {
            let from = rigid.column_start(v).ok_or(SolveError::Shape)?;
            let to = rigid.column_start(v + 1).unwrap_or(rigid.nnz());
            for own in 0..2 {
                // The diagonal block: its lower half.
                for unknown in 2 * v + own..2 * v + 2 {
                    newton.push(unknown);
                }
                for entry in from + 1..to {
                    let hi = rigid.row(entry).ok_or(SolveError::Shape)?;
                    newton.push(2 * hi);
                    newton.push(2 * hi + 1);
                }
                newton.end_column();
            }
        }
        newton.analyse()?;
        Ok(false)
    }

    /// Entries of the Newton matrix (lower triangle) and of its Cholesky
    /// factor, for the piece at hand; zeros before its first settling.
    pub fn newton_nnz(&self) -> (usize, usize) {
        (self.newton.nnz(), self.newton.factor_nnz())
    }

    /// `higher`: for every edge, its larger end in the list of the smaller.
    fn neighbours(&mut self, topo: &Topology) {
        let n = topo.vertex_count() as usize;
        // Each edge once: from its only half-edge, or from the smaller of
        // the two.
        let edges = (0..topo.halfedge_count())
            .map(HalfEdgeId)
            .filter(|&h| topo.twin(h).is_none_or(|t| h.0 < t.0))
            .map(|h| {
                let (a, b) = (topo.origin(h).0, topo.dest(h).0);
                (a.min(b), a.max(b))
            });
        self.higher_start.clear();
        self.higher_start.resize(n + 1, 0);
        for (lo, _) in edges.clone() {
            self.higher_start[lo as usize + 1] += 1;
        }
        for v in 0..n {
            self.higher_start[v + 1] += self.higher_start[v];
        }
        self.higher.clear();
        self.higher.resize(self.higher_start[n] as usize, 0);
        // The slots of both systems are stale at this point: the first
        // column of one of them is the cursor of every vertex.
        self.conformal_slots.clear();
        self.conformal_slots.resize(n, [0; 3]);
        for (lo, hi) in edges {
            let cursor = &mut self.conformal_slots[lo as usize][0];
            self.higher[(self.higher_start[lo as usize] + *cursor) as usize] = hi;
            *cursor += 1;
        }
        self.conformal_slots.clear();
        for v in 0..n {
            let (from, to) = (self.higher_start[v], self.higher_start[v + 1]);
            self.higher[from as usize..to as usize].sort_unstable();
        }
    }

    /// The neighbours of `v` with a larger index, increasing.
    #[inline]
    pub(super) fn higher_of(&self, v: u32) -> &[u32] {
        let (from, to) = (
            self.higher_start[v as usize],
            self.higher_start[v as usize + 1],
        );
        &self.higher[from as usize..to as usize]
    }

    /// The pattern of the conformal matrix. Unknown `2 v` is the `u` of
    /// vertex `v`, `2 v + 1` its `v`: the two of a vertex next to each
    /// other, as the ordering likes them. The lower triangle has, for every
    /// vertex, its two diagonal entries (the one between its `u` and its
    /// `v` is always zero and is left out) and a full 2×2 block for every
    /// neighbour with a larger index.
    fn conformal_pattern(&mut self, topo: &Topology) -> Result<(), SolveError> {
        let n = topo.vertex_count();
        self.conformal.start(2 * n as usize);
        for v in 0..n {
            for own in 0..2 {
                self.conformal.push(2 * v as usize + own);
                for i in self.higher_start[v as usize]..self.higher_start[v as usize + 1] {
                    let hi = self.higher[i as usize] as usize;
                    self.conformal.push(2 * hi);
                    self.conformal.push(2 * hi + 1);
                }
                self.conformal.end_column();
            }
        }
        self.conformal.analyse()?;
        // More than `u32::MAX` entries is a piece of half a billion
        // triangles: out of reach, but not a panic.
        if u32::try_from(self.conformal.nnz()).is_err() {
            return Err(SolveError::Symbolic);
        }
        self.conformal_slots.clear();
        for tri in topo.triangles() {
            let mut slots = [0u32; 3];
            for (corner, slot) in slots.iter_mut().enumerate() {
                let (a, b) = (tri[(corner + 1) % 3], tri[(corner + 2) % 3]);
                let (lo, hi) = (a.min(b), a.max(b));
                let rank = self
                    .higher_of(lo)
                    .binary_search(&hi)
                    .map_err(|_| SolveError::Shape)?;
                let start = self
                    .conformal
                    .column_start(2 * lo as usize)
                    .ok_or(SolveError::Shape)?;
                *slot = u32::try_from(start + 1 + 2 * rank).map_err(|_| SolveError::Shape)?;
            }
            self.conformal_slots.push(slots);
        }
        Ok(())
    }

    /// The pattern of the rigid matrix: unknown `v` is vertex `v`; the
    /// lower triangle has, for every vertex, its diagonal and one entry per
    /// neighbour with a larger index, and per vertex with a larger index it
    /// is linked to.
    fn rigid_pattern(&mut self, topo: &Topology) -> Result<(), SolveError> {
        let n = topo.vertex_count();
        let in_range = |pair: &[u32; 2]| pair[0] < pair[1] && pair[1] < n;
        if !self.rigid_links.is_sorted() || !self.rigid_links.iter().all(in_range) {
            return Err(SolveError::Shape);
        }
        let (rigid, higher_start, higher) = (&mut self.rigid, &self.higher_start, &self.higher);
        rigid.start(n as usize);
        let mut links = self.rigid_links.iter().peekable();
        for v in 0..n {
            rigid.push(v as usize);
            // The two sorted lists, merged; a link that is also an edge
            // counts once.
            let mut last = v;
            let (from, to) = (higher_start[v as usize], higher_start[v as usize + 1]);
            for &hi in &higher[from as usize..to as usize] {
                while let Some(&&[_, linked]) = links.peek().filter(|l| l[0] == v && l[1] < hi) {
                    if linked > last {
                        rigid.push(linked as usize);
                        last = linked;
                    }
                    links.next();
                }
                if hi > last {
                    rigid.push(hi as usize);
                    last = hi;
                }
            }
            while let Some(&&[_, linked]) = links.peek().filter(|l| l[0] == v) {
                if linked > last {
                    rigid.push(linked as usize);
                    last = linked;
                }
                links.next();
            }
            rigid.end_column();
        }
        self.rigid.analyse()?;
        if u32::try_from(self.rigid.nnz()).is_err() {
            return Err(SolveError::Symbolic);
        }
        self.rigid_slots.clear();
        for tri in topo.triangles() {
            let mut slots = [0u32; 3];
            for (corner, slot) in slots.iter_mut().enumerate() {
                let at = self
                    .rigid_slot(tri[(corner + 1) % 3], tri[(corner + 2) % 3])
                    .ok_or(SolveError::Shape)?;
                *slot = u32::try_from(at).map_err(|_| SolveError::Shape)?;
            }
            self.rigid_slots.push(slots);
        }
        Ok(())
    }

    /// The entry of the rigid matrix between the vertices `a` and `b`, if
    /// they are the two ends of an edge or of a link.
    pub(super) fn rigid_slot(&self, a: u32, b: u32) -> Option<usize> {
        if a == b {
            return None;
        }
        self.rigid.entry(a.max(b) as usize, a.min(b) as usize)
    }
}
