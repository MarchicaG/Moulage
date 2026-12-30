//! Named tolerances. Lengths are millimetres, angles radians.
//!
//! Tolerances are for *classification* (is this point on a vertex?) and for
//! guarding divisions. Orientation tests never use a tolerance: they go through
//! [`crate::predicates`].

/// Barycentric coordinates below this value are snapped to exactly 0, so that
/// "on a vertex", "on an edge" and "inside the face" are explicit states of a
/// surface point (decision D16). Dimensionless: on a 10 mm edge it is 1 µm.
pub const BARY_SNAP: f32 = 1e-4;

/// Lengths below this value (1 nm) count as zero: coincident points, empty segments.
pub const LEN_EPS_MM: f64 = 1e-6;

/// Angles below this value count as zero, e.g. when comparing the angle at a
/// vertex with π in the geodesic iteration.
pub const ANGLE_EPS: f64 = 1e-9;
