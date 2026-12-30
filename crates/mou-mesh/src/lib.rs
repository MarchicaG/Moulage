//! Half-edge mesh, BVH and mesh operations.
//!
//! - [`ids`]: typed `u32` indices of vertices, faces, half-edges and edges.
//! - [`topology`]: connectivity of an oriented manifold triangle mesh, immutable
//!   and shared by every size of the body; positions are a separate slice.
//! - [`surface_point`]: a point on the surface as a face and barycentric
//!   coordinates, with a canonical form that makes "on a vertex", "on an edge"
//!   and "inside the face" explicit.
//! - [`path`]: polylines on the surface whose every segment lies in one face,
//!   the common output of geodesics, splines and reference lines.
//! - [`bvh`]: bounding volume hierarchy of the faces, for picking and
//!   closest-point queries; refitted, not rebuilt, when the body changes size.
//! - [`normals`]: area-weighted vertex normals for shading.
//! - `shapes` (feature `test-util`): sphere, torus, plane and cube for tests
//!   and benchmarks.
//! - `body` (feature `body`): the avatar.
//! - `cut` (feature `cut`): curve overlay, cut mesh and regions.
#![forbid(unsafe_code)]

#[cfg(feature = "body")]
pub mod body;
pub mod bvh;
#[cfg(feature = "cut")]
pub mod cut;
pub mod ids;
pub mod normals;
pub mod path;
#[cfg(any(test, feature = "test-util"))]
pub mod shapes;
pub mod surface_point;
pub mod topology;

pub use bvh::{Bvh, BvhNode, ClosestHit, RayHit};
pub use ids::{EdgeId, FaceId, HalfEdgeId, VertexId};
pub use normals::vertex_normals;
pub use path::{PathError, PathPoint, SurfacePath};
pub use surface_point::{Location, SurfacePoint};
pub use topology::{InvariantError, Neighbors, Outgoing, Topology, TopologyError, TopologyScratch};
