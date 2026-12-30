//! The settling of a flattening: from where the rigid steps stop to the
//! minimum of the energy (M3-T13b).
//!
//! # Why
//!
//! The rigid steps of [`arap`](super::arap) stop when one moves no vertex
//! by a thousandth of a millimetre, or after a hundred of them: that is
//! what a frame can pay for. The piece is then a pattern (its rim is true,
//! nothing is turned over) but not yet *the* pattern: the energy has one
//! minimum, and the rim can still be 6 to 15 mm from where it is there
//! (measured on the reference bodice, M3-T13). What is left is the slow
//! part: turning the fabric about the apex of a dart, which opens one dart
//! and closes another at almost no cost: how far each dart is open, which
//! is what makes the garment fit. The rigid steps crawl along that valley
//! (20,000 of them do not reach its bottom), and where they stop depends on
//! the last digit of the positions.
//!
//! # How
//!
//! Newton's method on the same energy `E` (triangles, springs of the rim,
//! tied links: [`arap`](super::arap)). With `U` the two coordinates of
//! every vertex, a step solves `H δ = −∇E` and moves along `δ` as far as
//! `E` goes down (Armijo's rule, halving from the whole step). `H` is the
//! matrix of the second derivatives of `E`, `2n × 2n`, sparse with the
//! pattern of the mesh: every term of `E` is
//!
//! ```text
//! s (|M U| − r)²        or        s |M U|²
//! ```
//!
//! with `M U` two numbers linear in `U` (`P`, `Q` of a triangle, an edge of
//! the rim, the gap of a tied link), and the first has
//!
//! ```text
//! ∇   = 2 s (|p| − r) Mᵀ p̂
//! ∇²  = 2 s Mᵀ (p̂ p̂ᵀ + (1 − r/|p|) (I − p̂ p̂ᵀ)) M        p = M U,  p̂ = p/|p|
//! ```
//!
//! The factor `1 − r/|p|` is negative where the term is compressed (a
//! triangle that the pattern makes smaller, an edge of the rim that is
//! short): there `E` is not convex, and far from the minimum `H` need not
//! be positive definite. Then the step is taken with those factors raised
//! to zero (Teran, Sifakis, Irving, Fedkiw, *Robust Quasistatic Finite
//! Elements and Flesh Simulation*, SCA 2005: the *projected* Newton
//! method), which is always a way down, only a slower one. Near the
//! minimum `H` is positive definite as it is and the steps converge
//! quadratically.
//!
//! # When it is over
//!
//! When two steps in a row with the true `H` move no vertex of the **rim**
//! by more than [`SETTLE_TOL_MM`]: the Newton step is the distance from
//! the minimum, to the first order, and the second of the two is as long
//! as the square of the first: the piece is then where it settles to the
//! rounding of the numbers, wherever the steps came from. The piece may still slide and turn at
//! no cost, so one vertex is held, and one coordinate of the vertex of the
//! rim farthest from it (unless a line is kept straight, which holds the
//! piece already): the steps measure only what changes the shape.
//!
//! Each unit costs one factorisation of `H` (two if the true one fails),
//! one solve and a few evaluations of `E`. Everything is a function of the
//! iterate: stopping and resuming changes nothing (D39).

use glam::DVec2;

use super::FlattenWorkspace;
use super::arap::{Arap, TIE_WEIGHT};
use super::sparse::SolveError;

/// The settling is over when two Newton steps in a row move no vertex of
/// the rim by more than this, mm.
///
/// A step is the distance from the minimum (the convergence is quadratic
/// by then: the step after is the square of it), so after the second the
/// rim is where it settles to the rounding: far less than the hundredth of
/// a millimetre that a cut can tell, and near enough that two machines
/// print the same digits. Measured (M3-T13b): see `docs/DECISIONS.md`.
pub const SETTLE_TOL_MM: f64 = 1e-4;

/// The settling stops here even if it has not arrived: the piece is then
/// what it is, and [`FlattenStats::settled`](super::FlattenStats) says so.
pub const SETTLE_MAX_UNITS: u32 = 600;

/// A unit of the settling counts as this many rigid steps in
/// [`FlattenJob::advance`](super::FlattenJob::advance): about what its
/// factorisation costs, so that who reads a clock between two calls reads
/// it after every unit.
pub const SETTLE_UNIT_STEPS: u32 = 64;

/// Armijo's rule: a step is taken if the energy goes down by this fraction
/// of what its slope promises.
const ARMIJO: f64 = 1e-4;

/// A step that promises to lower the energy by less than this fraction of
/// it promises nothing: the energy is not known any better.
const ROUNDING: f64 = 1e-12;

/// The smallest part of a step that is tried.
const SMALLEST_PART: f64 = 1.0 / 1_048_576.0;

/// After the true matrix has failed to factorise, the next units go
/// straight to the projected one: this many of them.
const EXACT_PAUSE: u32 = 2;

/// What a unit of the settling did.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Unit {
    /// A step was taken: the farthest the whole step would move a vertex
    /// of the rim, mm (what is left to go, more or less).
    Moved(f64),
    /// The piece is at the minimum: the last step would move no vertex of
    /// the rim by more than the tolerance (how far, mm).
    There(f64),
    /// No way down was found, or the numbers went wrong: the iterate is
    /// the last good one.
    Stuck,
}

/// The state of the settling.
#[derive(Debug, Default)]
pub(super) struct Newton {
    /// Per unknown (the `u` then the `v` of each vertex): it does not move.
    fixed: Vec<bool>,
    work: Work,
    /// The energy of the iterate.
    energy: f64,
    /// Units left before the true matrix is tried again.
    pause: u32,
    /// The last unit took a step shorter than the tolerance.
    short: bool,
    started: bool,
    /// The tolerance of this run.
    tol: f64,
}

/// The buffers of a unit: gradient and step, per unknown; a trial iterate,
/// laid out as `Arap::x`.
#[derive(Debug, Default)]
struct Work {
    grad: Vec<f64>,
    step: Vec<f64>,
    trial: Vec<f64>,
}

/// `s (|p| − r)²`: its value, its gradient in `p` and its second
/// derivatives; with `convex` the negative one is raised to zero. A `p`
/// with no length has no direction: the term is then taken as `s |p|²`
/// around it, which is above it everywhere.
#[inline]
fn ring(p: DVec2, rest: f64, scale: f64, convex: bool) -> (f64, DVec2, [[f64; 2]; 2]) {
    let len = p.length();
    let off = len - rest;
    if len <= 0.0 || len.is_nan() {
        let twice = 2.0 * scale;
        return (scale * off * off, DVec2::ZERO, [[twice, 0.0], [0.0, twice]]);
    }
    let dir = p / len;
    let across = if convex {
        (1.0 - rest / len).max(0.0)
    } else {
        1.0 - rest / len
    };
    let twice = 2.0 * scale;
    let (xx, xy, yy) = (dir.x * dir.x, dir.x * dir.y, dir.y * dir.y);
    let h = [
        [
            twice * (xx + across * (1.0 - xx)),
            twice * (xy - across * xy),
        ],
        [
            twice * (xy - across * xy),
            twice * (yy + across * (1.0 - yy)),
        ],
    ];
    (scale * off * off, twice * off * dir, h)
}

/// Where the 2 × 2 block of the matrix between the vertices `lo < hi` is,
/// given the entry of the rigid matrix between them: the entries of its
/// first and of its second column (two each, one after the other).
#[inline]
fn block(rigid_starts: &[usize], starts: &[usize], lo: usize, rigid_entry: usize) -> [usize; 2] {
    // The rank of `hi` among the rows of column `lo` of the rigid matrix,
    // the diagonal being 0.
    let rank = rigid_entry - rigid_starts[lo];
    [starts[2 * lo] + 2 * rank, starts[2 * lo + 1] + 2 * rank - 1]
}

/// The matrix and the gradient being put together.
struct Assembly<'a> {
    values: &'a mut [f64],
    grad: &'a mut [f64],
    fixed: &'a [bool],
    starts: &'a [usize],
    rigid_starts: &'a [usize],
}

impl Assembly<'_> {
    /// Adds a term on two vertices that depends on their difference
    /// `U_b − U_a`: its gradient `g` and second derivatives `h` in that
    /// difference. `rigid_entry`: the entry of the rigid matrix between
    /// the two.
    #[inline]
    fn pair(&mut self, a: usize, b: usize, rigid_entry: usize, g: DVec2, h: [[f64; 2]; 2]) {
        for (c, g) in [g.x, g.y].into_iter().enumerate() {
            if !self.fixed[2 * a + c] {
                self.grad[2 * a + c] -= g;
            }
            if !self.fixed[2 * b + c] {
                self.grad[2 * b + c] += g;
            }
        }
        for v in [a, b] {
            self.diagonal(v, h);
        }
        let (lo, hi) = (a.min(b), a.max(b));
        let at = block(self.rigid_starts, self.starts, lo, rigid_entry);
        for (ci, row) in h.iter().enumerate() {
            for (cj, at) in at.into_iter().enumerate() {
                if !self.fixed[2 * hi + ci] && !self.fixed[2 * lo + cj] {
                    self.values[at + ci] -= row[cj];
                }
            }
        }
    }

    /// Adds a term on three vertices `v`: the lower half of its 6 × 6
    /// matrix over `(u₀, v₀, u₁, v₁, u₂, v₂)`. `slots`: the entries of the
    /// rigid matrix between the two vertices other than the first, than
    /// the second, than the third.
    #[inline]
    fn triple(&mut self, v: [usize; 3], slots: [usize; 3], local: &[[f64; 6]; 6]) {
        let entry = |a: usize, b: usize| local[a.max(b)][a.min(b)];
        for corner in 0..3 {
            let c = 2 * corner;
            self.diagonal(
                v[corner],
                [
                    [local[c][c], local[c + 1][c]],
                    [local[c + 1][c], local[c + 1][c + 1]],
                ],
            );
            // The pair opposite the corner: the two others.
            let (i, j) = ((corner + 1) % 3, (corner + 2) % 3);
            let (lo, hi) = if v[i] < v[j] { (i, j) } else { (j, i) };
            let at = block(self.rigid_starts, self.starts, v[lo], slots[corner]);
            for (cj, at) in at.into_iter().enumerate() {
                for ci in 0..2 {
                    if !self.fixed[2 * v[hi] + ci] && !self.fixed[2 * v[lo] + cj] {
                        self.values[at + ci] += entry(2 * hi + ci, 2 * lo + cj);
                    }
                }
            }
        }
    }

    /// Adds the symmetric 2 × 2 block `h` to the diagonal block of `v`.
    #[inline]
    fn diagonal(&mut self, v: usize, h: [[f64; 2]; 2]) {
        let (u_fixed, v_fixed) = (self.fixed[2 * v], self.fixed[2 * v + 1]);
        if !u_fixed {
            self.values[self.starts[2 * v]] += h[0][0];
            if !v_fixed {
                self.values[self.starts[2 * v] + 1] += h[1][0];
            }
        }
        if !v_fixed {
            self.values[self.starts[2 * v + 1]] += h[1][1];
        }
    }
}

impl Arap {
    /// Forgets the settling of the piece before: the next unit starts one.
    pub(super) fn newton_reset(&mut self) {
        self.newton.started = false;
    }

    /// The energy that is settled, at `x`: that of the rigid steps, and,
    /// for a triangle with its corners all in one place, the three unit
    /// springs the matrix of the rigid steps has for it.
    // The letters are those of the module docs.
    #[allow(clippy::many_single_char_names)]
    pub(super) fn newton_value(&self, tris: &[[u32; 3]], x: &[f64]) -> f64 {
        let n = x.len() / 2;
        let (xu, xv) = x.split_at(n);
        let at = |v: usize| DVec2::new(xu[v], xv[v]);
        let mut energy = 0.0;
        for (tri, face) in tris.iter().zip(&self.faces) {
            let u = tri.map(|v| at(v as usize));
            if face.quarter > 0.0 {
                let w = &face.w;
                let p = DVec2::new(
                    w[0].dot(u[0]) + w[1].dot(u[1]) + w[2].dot(u[2]),
                    w[0].perp_dot(u[0]) + w[1].perp_dot(u[1]) + w[2].perp_dot(u[2]),
                );
                let q = DVec2::new(
                    w[0].x * u[0].x - w[0].y * u[0].y + w[1].x * u[1].x - w[1].y * u[1].y
                        + w[2].x * u[2].x
                        - w[2].y * u[2].y,
                    w[0].x * u[0].y
                        + w[0].y * u[0].x
                        + w[1].x * u[1].y
                        + w[1].y * u[1].x
                        + w[2].x * u[2].y
                        + w[2].y * u[2].x,
                );
                let apart = p.length() - 2.0 * face.twice_area;
                energy += (apart * apart + q.length_squared()) * face.quarter;
            } else {
                energy += u[0].distance_squared(u[1])
                    + u[1].distance_squared(u[2])
                    + u[2].distance_squared(u[0]);
            }
        }
        for edge in &self.rim {
            let len = at(edge.to as usize).distance(at(edge.from as usize));
            energy += edge.weight * (len - edge.len) * (len - edge.len);
        }
        for bend in &self.bends {
            let [p, q, r] = bend.v.map(|v| at(v as usize));
            let (e1, e2) = (q - p, r - q);
            let z = DVec2::new(
                bend.a.dot(e1) + bend.b.dot(e2),
                bend.a.perp_dot(e1) + bend.b.perp_dot(e2),
            );
            let rest = bend.a.length_squared() + bend.b.length_squared();
            energy +=
                bend.weight * (e1.length_squared() + e2.length_squared() + rest - 2.0 * z.length());
        }
        for end in &self.fold_ends {
            energy += end.weight * at(end.v as usize).distance_squared(end.at);
        }
        for tie in self.ties.iter().filter(|tie| tie.tied) {
            let apart = at(tie.link.b as usize) - at(tie.link.a as usize);
            energy += TIE_WEIGHT * apart.length_squared();
        }
        energy
    }

    /// The gradient of the energy at the iterate and its second
    /// derivatives, into the Newton system of `ws`; with `convex`, the
    /// second derivatives without their negative parts.
    // The letters are those of the module docs.
    #[allow(clippy::many_single_char_names)]
    fn newton_assemble(&self, ws: &mut FlattenWorkspace, convex: bool, grad: &mut [f64]) {
        let FlattenWorkspace {
            newton,
            rigid,
            rigid_slots,
            shape,
            ..
        } = ws;
        let n = self.x.len() / 2;
        let (xu, xv) = self.x.split_at(n);
        let at = |v: usize| DVec2::new(xu[v], xv[v]);
        let rigid_starts = rigid.column_starts();
        let (starts, values) = newton.pattern_and_values_mut();
        values.fill(0.0);
        grad.fill(0.0);
        let mut out = Assembly {
            values,
            grad,
            fixed: &self.newton.fixed,
            starts,
            rigid_starts,
        };
        self.assemble_faces(&mut out, shape.as_chunks::<3>().0, rigid_slots, convex);
        for bend in &self.bends {
            let v = bend.v.map(|v| v as usize);
            let [p, q, r] = v.map(at);
            let (e1, e2) = (q - p, r - q);
            // The quadratic part: a spring of rest length zero, weight β,
            // on each of the two edges.
            let twice = 2.0 * bend.weight;
            let h = [[twice, 0.0], [0.0, twice]];
            out.pair(v[0], v[1], bend.slots[2] as usize, twice * e1, h);
            out.pair(v[1], v[2], bend.slots[0] as usize, twice * e2, h);
            // −2 β |z|, with z = conj(a) e₁ + conj(b) e₂ as rows over
            // (u_p, v_p, u_q, v_q, u_r, v_r).
            let (a, b) = (bend.a, bend.b);
            let zx = [-a.x, -a.y, a.x - b.x, a.y - b.y, b.x, b.y];
            let zy = [a.y, -a.x, b.y - a.y, a.x - b.x, -b.y, b.x];
            let z = DVec2::new(a.dot(e1) + b.dot(e2), a.perp_dot(e1) + b.perp_dot(e2));
            let size = z.length();
            if size <= 0.0 || size.is_nan() {
                continue;
            }
            let dir = z / size;
            for k in 0..6 {
                if !out.fixed[2 * v[k / 2] + k % 2] {
                    out.grad[2 * v[k / 2] + k % 2] -= twice * (zx[k] * dir.x + zy[k] * dir.y);
                }
            }
            // Its second derivatives are all negative: left out of the
            // convex matrix.
            if convex {
                continue;
            }
            let across = -twice / size;
            let mut local = [[0.0; 6]; 6];
            for i in 0..6 {
                // (I − ẑ ẑᵀ) applied to the column of z for unknown i.
                let along = zx[i] * dir.x + zy[i] * dir.y;
                let left = [zx[i] - along * dir.x, zy[i] - along * dir.y];
                for j in 0..=i {
                    local[i][j] = across * (left[0] * zx[j] + left[1] * zy[j]);
                }
            }
            out.triple(v, bend.slots.map(|slot| slot as usize), &local);
        }
        // β |U − c|², with c a point of the table: gradient 2 β (U − c),
        // second derivatives 2 β on the diagonal, exactly.
        for end in &self.fold_ends {
            let v = end.v as usize;
            let twice = 2.0 * end.weight;
            let g = twice * (at(v) - end.at);
            for (c, g) in [g.x, g.y].into_iter().enumerate() {
                if !out.fixed[2 * v + c] {
                    out.grad[2 * v + c] += g;
                }
            }
            out.diagonal(v, [[twice, 0.0], [0.0, twice]]);
        }
        for edge in &self.rim {
            let (a, b) = (edge.from as usize, edge.to as usize);
            let (_, g, h) = ring(at(b) - at(a), edge.len, edge.weight, convex);
            out.pair(a, b, edge.slot as usize, g, h);
        }
        for tie in self.ties.iter().filter(|tie| tie.tied) {
            let (a, b) = (tie.link.a as usize, tie.link.b as usize);
            let twice = 2.0 * TIE_WEIGHT;
            let h = [[twice, 0.0], [0.0, twice]];
            out.pair(a, b, tie.slot as usize, twice * (at(b) - at(a)), h);
        }
        // What does not move: the identity.
        for (unknown, _) in self.newton.fixed.iter().enumerate().filter(|f| *f.1) {
            out.values[out.starts[unknown]] = 1.0;
        }
    }

    /// The triangles of [`Arap::newton_assemble`].
    #[allow(clippy::many_single_char_names)]
    fn assemble_faces(
        &self,
        out: &mut Assembly<'_>,
        tris: &[[u32; 3]],
        rigid_slots: &[[u32; 3]],
        convex: bool,
    ) {
        let n = self.x.len() / 2;
        let (xu, xv) = self.x.split_at(n);
        let at = |v: usize| DVec2::new(xu[v], xv[v]);
        let unit = [[2.0, 0.0], [0.0, 2.0]];
        for ((tri, slots), face) in tris.iter().zip(rigid_slots).zip(&self.faces) {
            let v = tri.map(|v| v as usize);
            let u = v.map(at);
            if face.quarter <= 0.0 {
                // All in one place: three unit springs.
                for corner in 0..3 {
                    let (a, b) = (v[(corner + 1) % 3], v[(corner + 2) % 3]);
                    out.pair(a, b, slots[corner] as usize, 2.0 * (at(b) - at(a)), unit);
                }
                continue;
            }
            let w = &face.w;
            // P = Σ conj(W) U and Q = Σ W U as rows over (u0, v0, u1, …).
            let px = [w[0].x, w[0].y, w[1].x, w[1].y, w[2].x, w[2].y];
            let py = [-w[0].y, w[0].x, -w[1].y, w[1].x, -w[2].y, w[2].x];
            let qx = [w[0].x, -w[0].y, w[1].x, -w[1].y, w[2].x, -w[2].y];
            let qy = [w[0].y, w[0].x, w[1].y, w[1].x, w[2].y, w[2].x];
            let flat = [u[0].x, u[0].y, u[1].x, u[1].y, u[2].x, u[2].y];
            let dot = |row: &[f64; 6]| row.iter().zip(&flat).map(|(r, u)| r * u).sum::<f64>();
            let (p, q) = (
                DVec2::new(dot(&px), dot(&py)),
                DVec2::new(dot(&qx), dot(&qy)),
            );
            let (_, gp, hp) = ring(p, 2.0 * face.twice_area, face.quarter, convex);
            let twice = 2.0 * face.quarter;
            let gq = twice * q;
            // The 6 × 6 matrix of the triangle, its lower half; and its
            // gradient.
            let mut local = [[0.0; 6]; 6];
            for a in 0..6 {
                let (pa, qa) = ([px[a], py[a]], [qx[a], qy[a]]);
                let left = [
                    pa[0] * hp[0][0] + pa[1] * hp[1][0],
                    pa[0] * hp[0][1] + pa[1] * hp[1][1],
                ];
                for b in 0..=a {
                    local[a][b] =
                        left[0] * px[b] + left[1] * py[b] + twice * (qa[0] * qx[b] + qa[1] * qy[b]);
                }
                if !out.fixed[2 * v[a / 2] + a % 2] {
                    out.grad[2 * v[a / 2] + a % 2] +=
                        pa[0] * gp.x + pa[1] * gp.y + qa[0] * gq.x + qa[1] * gq.y;
                }
            }
            out.triple(v, slots.map(|slot| slot as usize), &local);
        }
    }

    /// Starts the settling of the iterate: the pattern of its matrix, what
    /// is held, the energy.
    fn newton_start(
        &mut self,
        ws: &mut FlattenWorkspace,
        rim: &[u32],
        tol: f64,
    ) -> Result<(), SolveError> {
        ws.prepare_newton()?;
        let n = self.x.len() / 2;
        let energy = self.newton_value(ws.shape.as_chunks::<3>().0, &self.x);
        let newton = &mut self.newton;
        newton.energy = energy;
        newton.fixed.clear();
        newton.fixed.resize(2 * n, false);
        for &pin in &self.pins {
            newton.fixed[2 * pin as usize] = true;
            newton.fixed[2 * pin as usize + 1] = true;
        }
        // One vertex held leaves the piece free to turn about it: of the
        // vertex of the rim farthest from it, the coordinate that a turn
        // would change most is held too.
        if let [pin] = self.pins[..] {
            let at = |v: u32| DVec2::new(self.x[v as usize], self.x[n + v as usize]);
            let mut far = (0.0, None);
            for &v in rim {
                let away = at(v).distance_squared(at(pin));
                if away > far.0 {
                    far = (away, Some(v));
                }
            }
            if let (_, Some(v)) = far {
                let arm = at(v) - at(pin);
                newton.fixed[2 * v as usize + usize::from(arm.x.abs() >= arm.y.abs())] = true;
            }
        }
        let work = &mut newton.work;
        for buffer in [&mut work.grad, &mut work.step, &mut work.trial] {
            buffer.clear();
            buffer.resize(2 * n, 0.0);
        }
        newton.pause = 0;
        newton.short = false;
        newton.tol = tol;
        newton.started = true;
        Ok(())
    }

    /// The links were tied or let go: the energy is another.
    pub(super) fn newton_retied(&mut self, ws: &FlattenWorkspace) {
        if self.newton.started {
            self.newton.energy = self.newton_value(ws.shape.as_chunks::<3>().0, &self.x);
            self.newton.pause = 0;
            self.newton.short = false;
        }
    }

    /// One unit of the settling: a Newton step from the iterate. `rim`: the
    /// vertices of the rim; `tol`: see [`SETTLE_TOL_MM`]. See the
    /// [module docs](self).
    pub(super) fn newton_unit(
        &mut self,
        ws: &mut FlattenWorkspace,
        rim: &[u32],
        tol: f64,
    ) -> Result<Unit, SolveError> {
        if !self.newton.started {
            self.newton_start(ws, rim, tol)?;
        }
        if !self.newton.energy.is_finite() {
            return Ok(Unit::Stuck);
        }
        // The buffers leave the state while the unit reads the rest of it.
        let mut work = std::mem::take(&mut self.newton.work);
        let unit = self.newton_step(ws, rim, &mut work);
        self.newton.work = work;
        unit
    }

    /// [`Arap::newton_unit`] with its buffers.
    fn newton_step(
        &mut self,
        ws: &mut FlattenWorkspace,
        rim: &[u32],
        work: &mut Work,
    ) -> Result<Unit, SolveError> {
        let Work { grad, step, trial } = work;
        let n = self.x.len() / 2;
        // The true matrix first, unless it has just failed; then the
        // projected one.
        let first = usize::from(self.newton.pause > 0);
        self.newton.pause = self.newton.pause.saturating_sub(1);
        for convex in [false, true].into_iter().skip(first) {
            self.newton_assemble(ws, convex, grad);
            match ws.newton.factorize() {
                Ok(()) => {}
                Err(SolveError::NotPositiveDefinite) if !convex => {
                    self.newton.pause = EXACT_PAUSE;
                    continue;
                }
                Err(SolveError::NotPositiveDefinite) => return Ok(Unit::Stuck),
                Err(other) => return Err(other),
            }
            for (step, grad) in step.iter_mut().zip(grad.iter()) {
                *step = -grad;
            }
            ws.newton.solve(step, 1)?;
            let slope = dot(grad, step);
            // How far the whole step moves the rim.
            let reach = rim
                .iter()
                .map(|&v| {
                    let (du, dv) = (step[2 * v as usize], step[2 * v as usize + 1]);
                    du * du + dv * dv
                })
                .fold(0.0, f64::max)
                .sqrt();
            if !reach.is_finite() || !slope.is_finite() || slope > 0.0 {
                // Not a way down: the true matrix was not positive
                // definite after all, or the numbers went wrong.
                if convex {
                    return Ok(Unit::Stuck);
                }
                self.newton.pause = EXACT_PAUSE;
                continue;
            }
            // As far along the step as the energy goes down as promised.
            let mut part = 1.0;
            let mut taken = None;
            while part >= SMALLEST_PART {
                for v in 0..n {
                    trial[v] = self.x[v] + part * step[2 * v];
                    trial[n + v] = self.x[n + v] + part * step[2 * v + 1];
                }
                let energy = self.newton_value(ws.shape.as_chunks::<3>().0, trial);
                if energy <= self.newton.energy + ARMIJO * part * slope {
                    taken = Some(energy);
                    break;
                }
                part *= 0.5;
            }
            let tol = self.newton.tol;
            match taken {
                Some(energy) => {
                    self.x.copy_from_slice(trial);
                    self.newton.energy = energy;
                    // Arrived when the step of the true matrix is short
                    // (whatever part of it was taken: one this short may
                    // be below the rounding of the energy). A short step
                    // of the projected one says less: it is trusted only
                    // if the true matrix was tried at this very point and
                    // is not positive definite (a minimum with a direction
                    // that costs nothing: no step tells more); else the
                    // true one is tried next.
                    let short = reach <= tol;
                    if short && convex && first == 1 {
                        self.newton.pause = 0;
                    }
                    // And only at the second short step in a row: the
                    // first is as long as the tolerance, the one after it
                    // as its square, and the piece is then where it
                    // settles to the rounding. Stopping at the first, two
                    // machines that differ in the last bit could stop a
                    // step apart, a ten-thousandth of a millimetre from
                    // each other: enough to print another digit.
                    let there = short && (!convex || first == 0);
                    let twice = there && self.newton.short;
                    self.newton.short = there;
                    return Ok(if twice {
                        Unit::There(reach)
                    } else {
                        Unit::Moved(reach)
                    });
                }
                // No part of a step this short goes down, or of one that
                // promises less than the rounding of the energy: the piece
                // is at the minimum, as far as the numbers can tell.
                None if reach <= tol || -slope <= ROUNDING * self.newton.energy.abs() => {
                    return Ok(Unit::There(reach));
                }
                None if convex => return Ok(Unit::Stuck),
                None => self.newton.pause = EXACT_PAUSE,
            }
        }
        Ok(Unit::Stuck)
    }
}

/// `a · b`, in order.
fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(a, b)| a * b).sum()
}

#[cfg(test)]
// The letters of the mathematics, and counts turned into numbers.
#[allow(clippy::many_single_char_names, clippy::cast_precision_loss)]
mod tests {
    use glam::DVec3;
    use mou_mesh::Topology;

    use super::*;
    use crate::flatten::{FlatShape, FlattenJob};
    use crate::piece::{NO_ARC, NO_CURVE, PieceMesh, RimArc, RimKind};

    /// A bumpy sheet of `n` by `n` cells of 10 mm, its rim in four arcs,
    /// with a triangle of a tenth of a square millimetre next to its rim
    /// (below the floor of the weights) and one with no area at all. With
    /// `narrow`, the last column of cells is 0.05 mm wide: the two sides
    /// along x have, next to the last side along y, an edge too short for
    /// the rod of the rim.
    fn sheet(n: u32, narrow: bool) -> (PieceMesh, Vec<DVec3>) {
        let at = |i: u32, j: u32| j * (n + 1) + i;
        let mut pos = Vec::new();
        for j in 0..=n {
            for i in 0..=n {
                let (mut x, y) = (f64::from(i), f64::from(j));
                if narrow && i == n - 1 {
                    x = f64::from(n) - 0.005;
                }
                let bump = 6.0 * (0.9 * x).sin() * (0.7 * y + 0.3).cos();
                pos.push(DVec3::new(10.0 * x + 0.7 * (y * 1.3).sin(), 10.0 * y, bump));
            }
        }
        let mut tris = Vec::new();
        for j in 0..n {
            for i in 0..n {
                let (a, b, c, d) = (at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1));
                tris.extend([[a, b, c], [a, c, d]]);
            }
        }
        // A point 0.05 mm inside the first edge of the lower side, a
        // fifth of the way along it, and one right on the diagonal of the
        // last cell: each divides its triangle in three.
        let mut split = |face: usize, w: [f64; 3]| {
            let t = tris[face];
            let new = u32::try_from(pos.len()).expect("few vertices");
            let p = t.map(|v| pos[v as usize]);
            pos.push(p[0] * w[0] + p[1] * w[1] + p[2] * w[2]);
            tris[face] = [t[0], t[1], new];
            tris.push([t[1], t[2], new]);
            tris.push([t[2], t[0], new]);
        };
        split(0, [0.795, 0.2, 0.005]);
        let last = 2 * n as usize * n as usize - 1;
        split(last, [0.4, 0.0, 0.6]);
        let count = u32::try_from(pos.len()).expect("few vertices");
        let topo = Topology::from_triangles(count, &tris).expect("a manifold");
        // The rim, the sheet on its left: the four sides in turn.
        let mut rim = Vec::new();
        rim.extend((0..n).map(|i| at(i, 0)));
        rim.extend((0..n).map(|j| at(n, j)));
        rim.extend((0..n).map(|i| at(n - i, n)));
        rim.extend((0..n).map(|j| at(0, n - j)));
        let mut mesh = PieceMesh::new();
        mesh.topo = topo;
        mesh.rim = rim;
        mesh.rim_arcs = (0..4)
            .map(|side| RimArc {
                arc: NO_ARC,
                curve: NO_CURVE,
                reversed: false,
                rim: side * n..(side + 1) * n,
                kind: RimKind::Free,
                sharers: 0..0,
            })
            .collect();
        (mesh, pos)
    }

    /// `H v` from the lower triangle of the Newton matrix.
    fn times(ws: &mut FlattenWorkspace, v: &[f64]) -> Vec<f64> {
        let rows: Vec<usize> = (0..ws.newton.nnz())
            .map(|entry| ws.newton.row(entry).expect("an entry"))
            .collect();
        let (starts, values) = ws.newton.pattern_and_values_mut();
        let mut out = vec![0.0; v.len()];
        for col in 0..v.len() {
            for entry in starts[col]..starts[col + 1] {
                let row = rows[entry];
                out[row] += values[entry] * v[col];
                if row != col {
                    out[col] += values[entry] * v[row];
                }
            }
        }
        out
    }

    /// The gradient and the matrix that are put together are the first and
    /// the second derivatives of the energy that is evaluated, on a sheet
    /// with a triangle under the floor and one with no area, with one
    /// vertex held and with a side kept straight: a fold, with the rim held
    /// beyond its two ends, and the rod of the rim there over edges too
    /// short for it.
    #[test]
    fn the_matrix_is_the_second_derivative_of_the_energy() {
        for (straight, narrow) in [(&[][..], false), (&[1][..], false), (&[1][..], true)] {
            let (mesh, pos) = sheet(4, narrow);
            let mut job = FlattenJob::new();
            let shape = FlatShape { straight };
            assert_eq!(job.start_shaped(&mesh, &pos, None, shape), Ok(()));
            // A few rigid steps in: neither the start nor the minimum.
            assert!(!job.preview(6));
            let (arap, ws, rim) = job.parts();
            let rim = rim.to_vec();
            arap.newton_start(ws, &rim, SETTLE_TOL_MM)
                .expect("a pattern");
            // The ends of the fold, and the bends of a rod that leaves
            // vertices out: between vertices that are not neighbours on
            // the rim.
            assert_eq!(
                arap.fold_ends.len(),
                if straight.is_empty() { 0 } else { 2 }
            );
            let place = |v: u32| rim.iter().position(|&r| r == v).expect("on the rim");
            let apart = arap
                .bends
                .iter()
                .filter(|bend| {
                    (place(bend.v[1]) + rim.len() - place(bend.v[0])) % rim.len() > 1
                        || (place(bend.v[2]) + rim.len() - place(bend.v[1])) % rim.len() > 1
                })
                .count();
            assert_eq!(apart, if narrow { 2 } else { 0 });
            let n = arap.x.len() / 2;
            let tris: Vec<[u32; 3]> = ws.shape.as_chunks::<3>().0.to_vec();
            let fixed = arap.newton.fixed.clone();
            assert_eq!(
                fixed.iter().filter(|f| **f).count(),
                if straight.is_empty() { 3 } else { 10 }
            );
            let mut grad = vec![0.0; 2 * n];
            arap.newton_assemble(ws, false, &mut grad);
            // A direction that moves every free unknown.
            let v: Vec<f64> = (0..2 * n)
                .map(|k| {
                    if fixed[k] {
                        0.0
                    } else {
                        (0.37 * k as f64).sin()
                    }
                })
                .collect();
            let moved = |arap: &Arap, by: f64| {
                let mut x = arap.x.clone();
                for k in 0..n {
                    x[k] += by * v[2 * k];
                    x[n + k] += by * v[2 * k + 1];
                }
                x
            };
            // The slope along it.
            let h = 1e-5;
            let (up, down) = (moved(arap, h), moved(arap, -h));
            let slope =
                (arap.newton_value(&tris, &up) - arap.newton_value(&tris, &down)) / (2.0 * h);
            let said: f64 = grad.iter().zip(&v).map(|(g, v)| g * v).sum();
            assert!(
                (slope - said).abs() < 1e-6 * said.abs().max(1.0),
                "{slope} {said}"
            );
            // The change of the gradient along it.
            let hv = times(ws, &v);
            let x = arap.x.clone();
            let mut grads = [vec![0.0; 2 * n], vec![0.0; 2 * n]];
            for (grad, at) in grads.iter_mut().zip([&up, &down]) {
                arap.x.copy_from_slice(at);
                arap.newton_assemble(ws, false, grad);
            }
            arap.x.copy_from_slice(&x);
            let scale = hv.iter().map(|h| h.abs()).fold(0.0, f64::max);
            for k in 0..2 * n {
                let change = (grads[0][k] - grads[1][k]) / (2.0 * h);
                if fixed[k] {
                    assert_eq!(grad[k], 0.0);
                } else {
                    assert!(
                        (change - hv[k]).abs() < 1e-6 * scale,
                        "{k}: {change} {}",
                        hv[k]
                    );
                }
            }
            // With its negative parts left out the matrix is no smaller in
            // any direction, and it can be factorised.
            arap.newton_assemble(ws, true, &mut grad);
            let convex: f64 = times(ws, &v).iter().zip(&v).map(|(h, v)| h * v).sum();
            let exact: f64 = hv.iter().zip(&v).map(|(h, v)| h * v).sum();
            assert!(convex >= exact - 1e-9 * scale, "{convex} {exact}");
            assert_eq!(ws.newton.factorize(), Ok(()));
        }
    }

    /// A bumpy sheet that is the same on both sides of the plane x = 0,
    /// diagonals included, `2 nx` cells of 10 mm across and `ny` along,
    /// its rim in four arcs; and its half with x ≥ 0, whose last arc is on
    /// the plane. Vertex `(i, j)` of the half is vertex `(i + nx, j)` of
    /// the whole, and its image is vertex `(nx − i, j)`.
    fn symmetric_sheets(nx: u32, ny: u32) -> [(PieceMesh, Vec<DVec3>); 2] {
        let make = |cols: u32, first: i64| {
            let at = |i: u32, j: u32| j * (cols + 1) + i;
            let mut pos = Vec::new();
            for j in 0..=ny {
                for i in 0..=cols {
                    let across = (i64::from(i) + first) as f64;
                    let (off, y) = (across.abs(), f64::from(j));
                    let bump = 5.0 * (0.9 * off + 0.4).sin() * (0.7 * y + 0.3).cos();
                    pos.push(DVec3::new(
                        10.0 * across,
                        10.0 * y + 0.7 * (off * 1.3 + y).sin(),
                        bump,
                    ));
                }
            }
            let mut tris = Vec::new();
            for j in 0..ny {
                for i in 0..cols {
                    let (a, b, c, d) = (at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1));
                    // The image of a diagonal is the other diagonal.
                    if i64::from(i) + first >= 0 {
                        tris.extend([[a, b, c], [a, c, d]]);
                    } else {
                        tris.extend([[a, b, d], [b, c, d]]);
                    }
                }
            }
            let count = u32::try_from(pos.len()).expect("few vertices");
            let mut mesh = PieceMesh::new();
            mesh.topo = Topology::from_triangles(count, &tris).expect("a manifold");
            mesh.rim.extend((0..cols).map(|i| at(i, 0)));
            mesh.rim.extend((0..ny).map(|j| at(cols, j)));
            mesh.rim.extend((0..cols).map(|i| at(cols - i, ny)));
            mesh.rim.extend((0..ny).map(|j| at(0, ny - j)));
            let ends = [0, cols, cols + ny, 2 * cols + ny, 2 * (cols + ny)];
            mesh.rim_arcs = ends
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
            (mesh, pos)
        };
        [make(2 * nx, -i64::from(nx)), make(nx, 0)]
    }

    /// What the rim of a piece pays for being bent, at the piece `x`:
    /// its bends, but those between vertices that are all `on_line`, and
    /// what holds it at the ends of the fold.
    fn bending(arap: &Arap, x: &[f64], on_line: impl Fn(u32) -> bool) -> [f64; 2] {
        let n = x.len() / 2;
        let at = |v: u32| DVec2::new(x[v as usize], x[n + v as usize]);
        let bends = arap
            .bends
            .iter()
            .filter(|bend| !bend.v.iter().all(|&v| on_line(v)))
            .map(|bend| {
                let [p, q, r] = bend.v.map(at);
                let (e1, e2) = (q - p, r - q);
                let z = DVec2::new(
                    bend.a.dot(e1) + bend.b.dot(e2),
                    bend.a.perp_dot(e1) + bend.b.perp_dot(e2),
                );
                let rest = bend.a.length_squared() + bend.b.length_squared();
                bend.weight * (e1.length_squared() + e2.length_squared() + rest - 2.0 * z.length())
            })
            .sum();
        let ends = arap
            .fold_ends
            .iter()
            .map(|end| end.weight * at(end.v).distance_squared(end.at))
            .sum();
        [bends, ends]
    }

    /// A piece on the fold is half of a whole one: with the whole piece
    /// laid as the half and its image, the rim of the whole pays twice
    /// what the rim of the half pays, the bend at each end of the fold
    /// included, which the half pays as what holds it there. At both ends:
    /// where the rim leaves the fold and where it comes to it.
    #[test]
    fn the_rim_of_the_half_pays_half_of_what_the_rim_of_the_whole_pays() {
        let (nx, ny) = (3, 4);
        let [(whole, whole_pos), (half, half_pos)] = symmetric_sheets(nx, ny);
        let mut job = FlattenJob::new();
        let shape = FlatShape { straight: &[3] };
        assert_eq!(job.start_shaped(&half, &half_pos, None, shape), Ok(()));
        // A few rigid steps in: the rim is bent, and not where it settles.
        assert!(!job.preview(5));
        let (arap, _, _) = job.parts();
        assert_eq!(arap.fold_ends.len(), 2);
        let x = arap.x.clone();
        let n = x.len() / 2;
        let [bends, ends] = bending(arap, &x, |v| v % (nx + 1) == 0);
        assert!(bends > 1e-3 && ends > 1e-5, "{bends} {ends}");

        // The whole piece: the half and its image in the fold, which is
        // the vertical through the origin.
        let mut job = FlattenJob::new();
        assert_eq!(job.start(&whole, &whole_pos, None), Ok(()));
        let (arap, _, _) = job.parts();
        assert!(arap.fold_ends.is_empty());
        let count = whole_pos.len();
        let mut laid = vec![0.0; 2 * count];
        for j in 0..=ny {
            for i in 0..=2 * nx {
                let from = (j * (nx + 1) + i.abs_diff(nx)) as usize;
                let to = (j * (2 * nx + 1) + i) as usize;
                assert_eq!(x[from] == 0.0, i == nx);
                laid[to] = if i < nx { -x[from] } else { x[from] };
                laid[count + to] = x[n + from];
            }
        }
        let [whole_bends, none] = bending(arap, &laid, |_| false);
        assert_eq!(none, 0.0);
        let twice = 2.0 * (bends + ends);
        assert!(
            (whole_bends - twice).abs() < 1e-12 * twice,
            "{whole_bends} {twice}"
        );
    }

    #[test]
    fn a_ring_and_its_derivatives() {
        let (rest, scale) = (3.0, 0.7);
        let value = |p: DVec2| scale * (p.length() - rest) * (p.length() - rest);
        for p in [
            DVec2::new(1.0, 2.0),
            DVec2::new(-4.0, 0.5),
            DVec2::new(0.3, -0.1),
        ] {
            let (e, g, h) = ring(p, rest, scale, false);
            assert!((e - value(p)).abs() < 1e-12);
            let d = 1e-6;
            for (axis, step) in [DVec2::X, DVec2::Y].into_iter().enumerate() {
                let slope = (value(p + d * step) - value(p - d * step)) / (2.0 * d);
                assert!((slope - g[axis]).abs() < 1e-7, "{slope} {}", g[axis]);
                let (up, down) = (
                    ring(p + d * step, rest, scale, false).1,
                    ring(p - d * step, rest, scale, false).1,
                );
                let change = (up - down) / (2.0 * d);
                assert!(
                    (change.x - h[0][axis]).abs() < 1e-6 && (change.y - h[1][axis]).abs() < 1e-6
                );
            }
            // Convex: the same where the ring is stretched, no negative
            // direction where it is compressed.
            let (_, _, c) = ring(p, rest, scale, true);
            let det = c[0][0] * c[1][1] - c[0][1] * c[1][0];
            assert!(det >= -1e-12 && c[0][0] >= 0.0);
            if p.length() > rest {
                assert_eq!(c, h);
            }
        }
        // No length, no direction: finite all the same.
        let (e, g, h) = ring(DVec2::ZERO, rest, scale, false);
        assert_eq!((e, g), (scale * rest * rest, DVec2::ZERO));
        assert!(h[0][0] > 0.0 && h[1][1] > 0.0);
    }
}
