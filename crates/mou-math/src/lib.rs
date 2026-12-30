//! Math utilities shared by the geometry crates.
//!
//! - [`conventions`]: axes, units, winding and depth conventions (decision D15).
//! - [`tol`]: named tolerances.
//! - [`predicates`]: exact geometric predicates.
//! - [`geom`]: rays, boxes and the ray/point queries used by picking and snapping.
//! - [`projection`]: reversed-depth projection and the pixel <-> world mapping.
//! - [`hull`]: convex hull perimeter ("taut tape" girths).
#![forbid(unsafe_code)]

pub mod conventions;
pub mod geom;
pub mod hull;
pub mod predicates;
pub mod projection;
pub mod tol;

pub use conventions::{BODY_LEFT, FRONT, UP};
pub use geom::{Aabb, Ray, closest_point_on_triangle, closest_ray_segment, ray_triangle};
pub use hull::convex_hull_perimeter;
pub use predicates::orient2d;
pub use projection::{perspective_reverse_z, pixel_ray, project_to_px};
pub use tol::{ANGLE_EPS, BARY_SNAP, LEN_EPS_MM};
