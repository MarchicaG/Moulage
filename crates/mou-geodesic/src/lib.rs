//! Geodesic distances and paths on meshes.
//!
//! - [`GeodesicSolver`]: locally shortest path between two points of the
//!   surface, as a valid [`SurfacePath`](mou_mesh::SurfacePath). Edge path
//!   (`dijkstra`), strip of faces laid flat (`unfold`), shortest path in the
//!   strip (`funnel`), correction at the vertices (`solver`).
//! - [`check_straight`]: the test that a path is a geodesic.
//! - [`CurveEvaluator`]: the line through a list of nodes, geodesic or
//!   smooth, as one valid path that passes exactly through the nodes
//!   (`curve`); the smooth one is a Catmull-Rom spline (`spline`) projected
//!   back on the surface and faired there, so that it has no corners once
//!   laid flat (`fair`). Every straight stretch of it is written in one
//!   way (`retrace`), so lines that run together have the same points.
//! - [`nearest_to_ray`], [`point_on_path`], [`span_of_segment`]: queries on
//!   polylines for snapping (`polyline`).
//! - [`TautPlacer`]: the point at a distance or a fraction of the way along
//!   the taut line between two points (`place`), a placement of a sketch.
#![forbid(unsafe_code)]

mod check;
mod curve;
mod dijkstra;
mod fair;
mod funnel;
mod place;
mod polyline;
mod retrace;
mod solver;
mod spline;
mod unfold;

pub use check::{StraightnessError, check_straight};
pub use curve::{
    BodySurface, CurveError, CurveEvaluator, CurveInfo, CurveKind, CurvePath, MAX_SURFACE_STEP_MM,
    SPLINE_STEP_MM, SplineEnd, SplineEnds,
};
pub use place::{Along, TautPlacer};
pub use polyline::{PolylineHit, nearest_to_ray, point_on_path, span_of_segment};
pub use solver::{CROSSING_SNAP, GeodesicError, GeodesicInfo, GeodesicSolver, MAX_ITERATIONS};
