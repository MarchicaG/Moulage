//! Flattening of a piece: LSCM then ARAP (D35).
//!
//! - [`FlattenJob`]: the whole flattening of a piece, a few steps at a
//!   time, and [`FlatPiece`], its result (M2-T15). It is what the engine
//!   calls.
//! - [`mod@lscm`]: the least-squares conformal map of a piece, the starting
//!   point of everything else (M2-T14).
//! - [`arap`]: the rigid steps that take the conformal map to a pattern
//!   whose rim has the lengths of the body: the preview.
//! - [`newton`]: the settling, which takes the preview to where the energy
//!   of the rigid steps is least: the pattern (M3-T13b).
//! - [`checks`]: what can be wrong with the result, and the tolerances.
//! - [`sparse`]: a symmetric positive definite sparse system on top of the
//!   sparse Cholesky of `faer`, with its structure analysed once per piece
//!   and its buffers reused.
//! - [`distortion`]: how much a triangle is stretched by a flattening.
//! - [`FlattenWorkspace`]: the buffers of a flattening, reused from one piece
//!   to the next.

pub mod arap;
pub mod checks;
pub mod distortion;
pub mod job;
pub mod lscm;
pub mod newton;
pub mod sparse;
mod workspace;

pub use arap::Closing;
pub use checks::{DartWidth, FlattenIssue};
pub use job::{
    FlatPiece, FlatShape, FlattenJob, FlattenStage, FlattenStats, GRAIN_MIN, MAX_ITERATIONS,
};
pub use lscm::{LscmStats, lscm};
pub use newton::{SETTLE_MAX_UNITS, SETTLE_TOL_MM, SETTLE_UNIT_STEPS};
pub use sparse::{SolveError, SpdSystem};
pub use workspace::FlattenWorkspace;

/// Why a piece could not be flattened. Nothing here panics on the data of
/// the user: every failure is one of these.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum FlattenError {
    /// The mesh has no triangles or no rim: nothing to flatten.
    #[error("the piece has no triangles or no rim")]
    Empty,
    /// The positions are not one per vertex, or the rim names a vertex that
    /// is not there.
    #[error("positions, rim and mesh do not belong together")]
    Mismatch,
    /// A position is NaN or infinite.
    #[error("a position of the piece is not finite")]
    NonFinite,
    /// The piece has no extent: its rim is all in one place, or it has no
    /// area.
    #[error("the piece has no extent")]
    Degenerate,
    /// The linear system could not be solved.
    #[error("the system of the flattening could not be solved: {0}")]
    Solve(#[from] SolveError),
    /// The solution has a NaN or an infinity in it.
    #[error("the flattening is not finite")]
    NotFinite,
    /// The flattened piece has no area or a negative one: it would be
    /// printed mirrored.
    #[error("the flattening is mirrored or has no area")]
    Mirrored,
}
