//! Cutting the body along the curves (D29, D30).
//!
//! - [`mod@overlay`]: the curves overlaid on the faces they touch.
//! - [`mesh`]: the cut mesh and its regions.
//!
//! The types every step shares live here: the curves that go in
//! ([`CutCurve`]), what can be wrong with one ([`CurveDefect`]) and the
//! buffers that are reused from one cut to the next ([`CutWorkspace`]).

use crate::ids::FaceId;
use crate::path::SurfacePath;

pub mod mesh;
pub mod overlay;

pub use mesh::{
    ArcSharer, ArcSide, CutArc, CutError, CutMesh, CutStats, NODE_REACH_MM, TAIL_MIN_MM, cut,
};
pub use overlay::{Overlay, OverlayArc, overlay, overlay_with_nodes, point_uv};

/// A curve that takes part in the cut.
#[derive(Debug, Clone, Copy)]
pub struct CutCurve<'a> {
    /// The caller's name for the curve (the id of the line in the document).
    /// It comes back in the arcs and in the defects; the cut gives it no
    /// meaning, but keys should be distinct or the defects are ambiguous.
    pub key: u32,
    pub path: &'a SurfacePath,
}

/// Why a curve does not cut (D31). A defective curve is left out and the cut
/// is the one of the other curves.
///
/// `point` is always an index into the points of the curve's own path: the
/// place to show the warning at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CurveDefect {
    /// The path does not pass [`SurfacePath::validate`]; `point` is the index
    /// the [`PathError`](crate::PathError) names (0 for a closed path that is
    /// too short).
    Invalid { point: u32 },
    /// The curve is not simple: it passes twice through a point, crosses or
    /// touches itself, or folds back onto itself. The segment that starts at
    /// `point` (or `point` itself, when the curve comes back to a point it
    /// has already visited) is the later of the two parts that meet; of all
    /// the contacts of the curve, the one with the smallest such index.
    SelfContact { point: u32 },
    /// The curve lies on older curves, those with a smaller key (between
    /// equal keys, those given first): the segment that starts at `point`
    /// runs along the curve with key `other`. Either the whole curve does,
    /// every stretch of it along one older curve or another, so that it has
    /// no arc of its own (a line drawn twice); or, inside a face, that
    /// segment lies on a segment of `other` for a part only. Of several,
    /// the smallest `(other, point)`.
    ///
    /// Only this curve gets the defect: the older ones keep cutting. Two
    /// curves that run together for a stretch and part are **not** a defect:
    /// they share the arc ([`Overlay::sharers`], [`CutMesh::arc_sharers`]).
    Overlap { other: u32, point: u32 },
    /// The curve crosses other curves in `face` in a way that cannot be
    /// written in `f64` coordinates of the face (crossings that fall on top
    /// of each other within the rounding of an `f64`). Of the curves
    /// involved, the one with the largest key is blamed.
    Unsplittable { face: FaceId },
}

/// Buffers reused from one cut to the next: after the first cut of a given
/// size nothing here allocates. One per engine; any state left inside is
/// overwritten by the next call.
#[derive(Debug, Default)]
pub struct CutWorkspace {
    pub(crate) overlay: overlay::Scratch,
    pub(crate) mesh: mesh::Scratch,
}

impl CutWorkspace {
    /// An empty workspace.
    pub fn new() -> Self {
        Self::default()
    }

    /// How the last [`cut`] split the faces: for tracing and tests.
    pub fn cut_stats(&self) -> CutStats {
        self.mesh.stats()
    }

    /// Tests only: with `on`, [`cut`] sends every face it splits to the
    /// constrained Delaunay triangulation, also those that have a fixed
    /// scheme. Both ways must give a mesh that passes the same checks.
    #[cfg(any(test, feature = "test-util"))]
    pub fn set_delaunay_only(&mut self, on: bool) {
        self.mesh.delaunay_only = on;
    }

    /// Tests only: from now on [`cut`] fails with
    /// [`CutError::Unsplittable`] whenever the overlay it is given has an
    /// arc, its own or shared, of a curve whose key is in `keys`; of several
    /// such curves it names the one with the smallest key. An empty list
    /// turns this off.
    ///
    /// No overlay of this crate makes [`cut`] fail that way, so this is the
    /// only way to run what a caller does about it: leave the curve out and
    /// cut again, once per curve named.
    #[cfg(any(test, feature = "test-util"))]
    pub fn refuse_curves(&mut self, keys: &[u32]) {
        self.mesh.refused.clear();
        self.mesh.refused.extend_from_slice(keys);
    }
}
