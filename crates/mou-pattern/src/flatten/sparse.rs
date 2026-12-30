//! A sparse symmetric positive definite system `A x = b`, solved with the
//! sparse Cholesky factorisation of `faer`.
//!
//! The work is split the way the flattening needs it (D35, D39):
//!
//! 1. **Pattern**, once per piece: [`SpdSystem::start`], then the rows of
//!    the lower triangle column by column ([`SpdSystem::push`],
//!    [`SpdSystem::end_column`]), then [`SpdSystem::analyse`], which orders
//!    the unknowns (approximate minimum degree) and computes the structure
//!    of the factor. This is the only step in which `faer` allocates.
//! 2. **Values**, every time the geometry changes: written into
//!    [`SpdSystem::values_mut`], then [`SpdSystem::factorize`].
//! 3. **Solve**, as many times as needed: [`SpdSystem::solve`].
//!
//! Steps 2 and 3 go through the low level interface of `faer`
//! (`SymbolicCholesky::factorize_numeric_llt`,
//! `LltRef::solve_in_place_with_conj`), which takes its scratch memory from
//! a stack we own: they do not allocate. Everything runs on one thread
//! (`Par::Seq`), so the same input gives the same bytes.

use faer::dyn_stack::{MemBuffer, MemStack, StackReq};
use faer::linalg::cholesky::llt::factor::LltRegularization;
use faer::sparse::linalg::cholesky::{
    CholeskySymbolicParams, LltRef, SymbolicCholesky, SymmetricOrdering,
    factorize_symbolic_cholesky,
};
use faer::sparse::{SparseColMatRef, SymbolicSparseColMatRef};
use faer::{Conj, MatMut, Par, Side, Spec};

/// Largest number of right-hand sides [`SpdSystem::solve`] takes at once:
/// the two coordinates of a flattening.
pub const MAX_RHS: usize = 2;

/// Why a system could not be solved.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum SolveError {
    /// The pattern is not that of a square lower triangle with sorted rows,
    /// or the right-hand side has the wrong size, or a step was skipped.
    #[error("pattern, values and right-hand side do not belong together")]
    Shape,
    /// The symbolic analysis failed (out of memory, or indices too large).
    #[error("the structure of the factor could not be computed")]
    Symbolic,
    /// The matrix is not numerically positive definite.
    #[error("the matrix is not positive definite")]
    NotPositiveDefinite,
}

/// A sparse symmetric positive definite matrix, lower triangle by columns,
/// with its Cholesky factor. See the [module docs](self).
///
/// Reused from one piece to the next: the vectors keep their capacity, the
/// structure of the factor is replaced by [`SpdSystem::analyse`].
#[derive(Default)]
pub struct SpdSystem {
    n: usize,
    col_ptr: Vec<usize>,
    row_idx: Vec<usize>,
    values: Vec<f64>,
    symbolic: Option<SymbolicCholesky<usize>>,
    /// The values of the factor, in the layout of `symbolic`.
    factor: Vec<f64>,
    /// `factor` is the factor of `values`.
    factored: bool,
    /// Scratch of the numeric factorisation and of the solve.
    mem: Option<MemBuffer>,
}

// The scratch memory of `faer` has no `Debug`; the sizes say what there is
// to say.
impl std::fmt::Debug for SpdSystem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SpdSystem")
            .field("dim", &self.n)
            .field("nnz", &self.row_idx.len())
            .field("factor_nnz", &self.factor.len())
            .field("analysed", &self.symbolic.is_some())
            .field("factored", &self.factored)
            .finish_non_exhaustive()
    }
}

impl SpdSystem {
    /// An empty system.
    pub fn new() -> Self {
        Self::default()
    }

    /// Number of unknowns.
    pub fn dim(&self) -> usize {
        self.n
    }

    /// Entries of the lower triangle.
    pub fn nnz(&self) -> usize {
        self.row_idx.len()
    }

    /// Entries of the Cholesky factor; 0 before [`SpdSystem::analyse`].
    pub fn factor_nnz(&self) -> usize {
        self.factor.len()
    }

    /// Whether the structure of the factor is there.
    pub fn is_analysed(&self) -> bool {
        self.symbolic.is_some()
    }

    /// Starts the pattern of a system of `n` unknowns; what was there is
    /// forgotten.
    pub fn start(&mut self, n: usize) {
        self.n = n;
        self.col_ptr.clear();
        self.col_ptr.push(0);
        self.row_idx.clear();
        self.values.clear();
        self.factor.clear();
        self.symbolic = None;
        self.factored = false;
    }

    /// Adds row `row` to the column being written. Rows go in increasing
    /// order, the diagonal first.
    #[inline]
    pub fn push(&mut self, row: usize) {
        self.row_idx.push(row);
    }

    /// Closes the column being written and starts the next.
    #[inline]
    pub fn end_column(&mut self) {
        self.col_ptr.push(self.row_idx.len());
    }

    /// Where column `col` starts among the entries (its diagonal), or
    /// `None` if there is no such column.
    #[inline]
    pub fn column_start(&self, col: usize) -> Option<usize> {
        (col < self.n)
            .then(|| self.col_ptr.get(col).copied())
            .flatten()
    }

    /// The row of entry `entry`, or `None` if there is no such entry.
    #[inline]
    pub fn row(&self, entry: usize) -> Option<usize> {
        self.row_idx.get(entry).copied()
    }

    /// Where the entry of row `row` and column `col` is among the entries,
    /// or `None` if the pattern has no such entry. The lower triangle only:
    /// `row >= col`.
    pub fn entry(&self, row: usize, col: usize) -> Option<usize> {
        if col >= self.n || self.col_ptr.len() != self.n + 1 {
            return None;
        }
        let (from, to) = (self.col_ptr[col], self.col_ptr[col + 1]);
        let rank = self.row_idx.get(from..to)?.binary_search(&row).ok()?;
        Some(from + rank)
    }

    /// Checks the pattern and computes the structure of the factor. The
    /// values are all zero afterwards.
    ///
    /// # Errors
    /// [`SolveError::Shape`] if the pattern is not `n` columns of strictly
    /// increasing rows that start on the diagonal; [`SolveError::Symbolic`]
    /// if `faer` cannot analyse it.
    pub fn analyse(&mut self) -> Result<(), SolveError> {
        self.symbolic = None;
        self.factored = false;
        let n = self.n;
        if self.col_ptr.len() != n + 1 {
            return Err(SolveError::Shape);
        }
        // `faer` is only called with a pattern that is known to be valid:
        // it asserts, and an assertion is a panic.
        for col in 0..n {
            let rows = &self.row_idx[self.col_ptr[col]..self.col_ptr[col + 1]];
            let sorted = rows.windows(2).all(|w| w[0] < w[1]);
            if rows.first() != Some(&col) || !sorted || rows.last().is_some_and(|&r| r >= n) {
                return Err(SolveError::Shape);
            }
        }
        let pattern =
            SymbolicSparseColMatRef::new_checked(n, n, &self.col_ptr, None, &self.row_idx);
        let symbolic = factorize_symbolic_cholesky(
            pattern,
            Side::Lower,
            SymmetricOrdering::Amd,
            CholeskySymbolicParams::default(),
        )
        .map_err(|_| SolveError::Symbolic)?;
        let req = StackReq::any_of(&[
            symbolic.factorize_numeric_llt_scratch::<f64>(Par::Seq, Spec::default()),
            symbolic.solve_in_place_scratch::<f64>(MAX_RHS, Par::Seq),
        ]);
        self.mem = Some(MemBuffer::try_new(req).map_err(|_| SolveError::Symbolic)?);
        self.factor.clear();
        self.factor.resize(symbolic.len_val(), 0.0);
        self.values.clear();
        self.values.resize(self.row_idx.len(), 0.0);
        self.symbolic = Some(symbolic);
        Ok(())
    }

    /// The values of the lower triangle, entry by entry in the order of the
    /// pattern. Writing them makes the factor stale.
    pub fn values_mut(&mut self) -> &mut [f64] {
        self.factored = false;
        &mut self.values
    }

    /// Where every column starts among the entries (one more than the
    /// columns), and the values as [`SpdSystem::values_mut`] gives them.
    pub(super) fn pattern_and_values_mut(&mut self) -> (&[usize], &mut [f64]) {
        self.factored = false;
        (&self.col_ptr, &mut self.values)
    }

    /// Where every column starts among the entries; one more than the
    /// columns.
    pub(super) fn column_starts(&self) -> &[usize] {
        &self.col_ptr
    }

    /// Factorises the matrix as `L Lᵀ`. Does not allocate.
    ///
    /// # Errors
    /// [`SolveError::Shape`] before [`SpdSystem::analyse`];
    /// [`SolveError::NotPositiveDefinite`] if a pivot is not positive, or a
    /// value is not finite.
    pub fn factorize(&mut self) -> Result<(), SolveError> {
        self.factored = false;
        let (Some(symbolic), Some(mem)) = (&self.symbolic, &mut self.mem) else {
            return Err(SolveError::Shape);
        };
        if !self.values.iter().all(|v| v.is_finite()) {
            return Err(SolveError::NotPositiveDefinite);
        }
        let pattern = SymbolicSparseColMatRef::new_checked(
            self.n,
            self.n,
            &self.col_ptr,
            None,
            &self.row_idx,
        );
        let a = SparseColMatRef::new(pattern, self.values.as_slice());
        symbolic
            .factorize_numeric_llt(
                &mut self.factor,
                a,
                Side::Lower,
                LltRegularization::default(),
                Par::Seq,
                MemStack::new(mem),
                Spec::default(),
            )
            .map_err(|_| SolveError::NotPositiveDefinite)?;
        // A pivot that overflowed or cancelled to NaN is not an error for
        // `faer`; it is for us.
        if !self.factor.iter().all(|v| v.is_finite()) {
            return Err(SolveError::NotPositiveDefinite);
        }
        self.factored = true;
        Ok(())
    }

    /// Solves `A x = b` in place for `columns` right-hand sides stored one
    /// after the other in `rhs` (column major). Does not allocate.
    ///
    /// # Errors
    /// [`SolveError::Shape`] if the matrix is not factorised, `columns` is 0
    /// or more than [`MAX_RHS`], or `rhs` is not `columns * dim()` long.
    pub fn solve(&mut self, rhs: &mut [f64], columns: usize) -> Result<(), SolveError> {
        let (Some(symbolic), Some(mem), true) = (&self.symbolic, &mut self.mem, self.factored)
        else {
            return Err(SolveError::Shape);
        };
        if columns == 0 || columns > MAX_RHS || rhs.len() != columns * self.n {
            return Err(SolveError::Shape);
        }
        let llt = LltRef::<'_, usize, f64>::new(symbolic, &self.factor);
        let rhs = MatMut::from_column_major_slice_mut(rhs, self.n, columns);
        llt.solve_in_place_with_conj(Conj::No, rhs, Par::Seq, MemStack::new(mem));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `[[4,1,0],[1,3,1],[0,1,2]]`.
    fn three(system: &mut SpdSystem) {
        system.start(3);
        system.push(0);
        system.push(1);
        system.end_column();
        system.push(1);
        system.push(2);
        system.end_column();
        system.push(2);
        system.end_column();
        assert_eq!(system.analyse(), Ok(()));
        system
            .values_mut()
            .copy_from_slice(&[4.0, 1.0, 3.0, 1.0, 2.0]);
    }

    fn back(x: &[f64]) -> [f64; 3] {
        [
            4.0 * x[0] + x[1],
            x[0] + 3.0 * x[1] + x[2],
            x[1] + 2.0 * x[2],
        ]
    }

    #[test]
    fn solves_a_small_system_twice() {
        let mut system = SpdSystem::new();
        three(&mut system);
        assert_eq!(system.factorize(), Ok(()));
        for _ in 0..2 {
            let mut x = [1.0, 2.0, 3.0, 5.0, 4.0, 2.0];
            assert_eq!(system.solve(&mut x, 2), Ok(()));
            for (got, want) in back(&x[..3]).iter().zip([1.0, 2.0, 3.0]) {
                assert!((got - want).abs() < 1e-12);
            }
            for (got, want) in back(&x[3..]).iter().zip([5.0, 4.0, 2.0]) {
                assert!((got - want).abs() < 1e-12);
            }
        }
    }

    #[test]
    fn failures_are_errors() {
        let mut system = SpdSystem::new();
        assert_eq!(system.factorize(), Err(SolveError::Shape));
        three(&mut system);
        let mut x = [0.0; 3];
        assert_eq!(system.solve(&mut x, 1), Err(SolveError::Shape));
        system.values_mut()[0] = -4.0;
        assert_eq!(system.factorize(), Err(SolveError::NotPositiveDefinite));
        assert_eq!(system.solve(&mut x, 1), Err(SolveError::Shape));
        system.values_mut()[0] = f64::NAN;
        assert_eq!(system.factorize(), Err(SolveError::NotPositiveDefinite));
        system.values_mut()[0] = 4.0;
        assert_eq!(system.factorize(), Ok(()));
        assert_eq!(system.solve(&mut x, 3), Err(SolveError::Shape));
        assert_eq!(system.solve(&mut x[..2], 1), Err(SolveError::Shape));
        // A column that does not start on its diagonal.
        system.start(2);
        system.push(1);
        system.end_column();
        system.push(1);
        system.end_column();
        assert_eq!(system.analyse(), Err(SolveError::Shape));
        // Rows out of order.
        system.start(3);
        system.push(0);
        system.push(2);
        system.push(1);
        system.end_column();
        system.push(1);
        system.end_column();
        system.push(2);
        system.end_column();
        assert_eq!(system.analyse(), Err(SolveError::Shape));
    }
}
