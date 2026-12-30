//! A point along the taut line between two points of the surface (M6-T03): the `toward`
//! placement of a sketch, and where a dart stops short of its target.
//!
//! The taut line is the curve a taut line of the user is: [`CurveEvaluator::evaluate`] of a
//! geodesic through the two points, so the point found lies on the line the user would see
//! drawn between them. The distance is measured along its polyline, segment by segment, as
//! the length the user reads; inside the segment that holds it the point is the lerp of the
//! barycentric coordinates of the two ends on their common face
//! ([`PathPoint::lerp`](mou_mesh::PathPoint::lerp)).
//!
//! The placements by the references alone (on a reference line, a crossing) are in
//! `mou_mesh::body::place`: they need no geodesic.

use mou_mesh::{PathPoint, SurfacePoint, Topology};

use crate::curve::{BodySurface, CurveEvaluator, CurveKind, CurvePath};

/// How far along the taut line from `from` to `to` the point is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Along {
    /// This far from `from`, mm.
    FromStart(f64),
    /// This far before `to`, mm: a dart that stops short of the bust point.
    BeforeEnd(f64),
    /// This fraction (0 to 1) of the way.
    Fraction(f64),
}

/// Finds points along taut lines; holds the evaluator and the buffers of the line, so that
/// a placement allocates nothing once they have grown.
pub struct TautPlacer {
    evaluator: CurveEvaluator,
    path: CurvePath,
}

impl TautPlacer {
    /// For bodies with the topology `topo`.
    pub fn new(topo: &Topology) -> Self {
        Self {
            evaluator: CurveEvaluator::new(topo),
            path: CurvePath::new(),
        }
    }

    /// The point of the taut line from `from` to `to` on `body` that `along` names.
    ///
    /// `None` if the line cannot be evaluated (see [`crate::CurveError`]), or the point is
    /// not on it: a distance below 0 or past its length, a fraction outside `[0, 1]`, a
    /// value that is not finite. At the start of the line the point is `from` itself; past
    /// the last segment (rounding), the last point of the line.
    pub fn point_along(
        &mut self,
        body: &BodySurface<'_>,
        from: SurfacePoint,
        to: SurfacePoint,
        along: Along,
    ) -> Option<SurfacePoint> {
        let _span = tracing::trace_span!("point_along").entered();
        let info = self
            .evaluator
            .evaluate(
                body,
                &[from, to],
                CurveKind::Geodesic,
                false,
                &mut self.path,
            )
            .ok()?;
        let total = info.length_mm;
        let target = match along {
            Along::FromStart(mm) => mm,
            Along::BeforeEnd(mm) => total - mm,
            Along::Fraction(fraction) => {
                if !(0.0..=1.0).contains(&fraction) {
                    return None;
                }
                total * fraction
            }
        };
        if !(0.0..=total).contains(&target) {
            return None;
        }
        let (topo, pos) = (body.topo, body.pos);
        let points = &self.path.path.points;
        let mut s = 0.0;
        let mut previous = points.first()?.position(topo, pos);
        for w in points.windows(2) {
            let next = w[1].position(topo, pos);
            // The length of the segment as the polyline drawn in `f32` has it.
            let length = f64::from(previous.distance(next));
            if s + length >= target {
                // Lengths of a few hundred mm: `f32` is enough for a point of a face.
                #[allow(clippy::cast_possible_truncation)]
                let t = ((target - s) / length) as f32;
                let t = if t.is_finite() {
                    t.clamp(0.0, 1.0)
                } else {
                    0.0
                };
                return PathPoint::lerp(topo, &w[0], &w[1], t);
            }
            s += length;
            previous = next;
        }
        points.last()?.to_surface_point(topo)
    }
}
