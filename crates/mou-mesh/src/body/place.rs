//! Placing points on the body by its references (M6-T03): what a sketch names a point by,
//! turned into a [`SurfacePoint`] on the body of any size.
//!
//! - [`RefPoints`]: the positions of the landmarks and of the points of the reference lines
//!   on a surface (skin, form or ease), kept up to date with it. Allocates once.
//! - [`Placer`]: the queries, on those positions:
//!   - [`Placer::on_ref_line`]: the point of a reference line at a fraction of the way, along
//!     the line, between two landmarks on it (`onLine` of a sketch);
//!   - [`Placer::crossing`]: where one reference line crosses another, within a half of the
//!     body (`cross`);
//!   - [`Placer::best_on_line`]: the point of a line that minimises a cost (straight below a
//!     point, at a height), what the two above are made of.
//!
//! The third placement of a sketch, a point along the taut line between two points
//! (`toward`), is a geodesic: it lives in `mou-geodesic` (`mou_geodesic::TautPlacer`), which
//! depends on this crate.
//!
//! Every query is a pure function of the topology, the references and the positions: the
//! same body gives the same bits. Lines are walked as polylines through their points, with
//! arc lengths summed in `f32` in the order of the points: the results are the anchors the
//! golden recipes of `tests/golden/` have always used.

use glam::Vec3A;

use crate::path::PathPoint;
use crate::surface_point::SurfacePoint;
use crate::topology::Topology;

use super::refs::{BodyRefs, LandmarkKey, RefLineKey};

/// Between two points of a ring the way is the shorter one, the way the ring runs when the
/// two ways differ by at most this share of the ring (review M6-a-2 m12): from the centre
/// front to the centre back the two halves of the waist are equal but for the rounding
/// (1e-5 of the ring at the nine sizes), and a strict compare could flip the side with the
/// size. Shared by [`Placer::on_ref_line`] and the `trace` of the sketches (`mou-core`).
pub const RING_TIE_SHARE: f64 = 0.01;

/// Whether the way round a ring of length `total` from a point to one `ahead` of it (arc
/// length forwards, in `0..total`) is taken forwards, the way the ring runs: the shorter
/// way, forwards on a tie within [`RING_TIE_SHARE`] of the ring.
#[must_use]
pub fn ring_goes_forward(ahead: f64, total: f64) -> bool {
    ahead - (total - ahead) <= RING_TIE_SHARE * total
}

/// Sub-steps per segment when [`Placer::best_on_line`] samples a line: on lines with
/// points every 5 to 25 mm, a sample every millimetre or less.
pub const PLACE_SUBSTEPS: u16 = 32;

/// Segments of a target line per box in [`Placer::crossing`]: the boxes let most samples
/// skip the exact distance to the line (see `crossing`).
const CROSS_CHUNK: usize = 8;

/// How much the distance to a box of [`Placer::crossing`] is lowered before it is used as a
/// bound, mm: the distance to a segment, rounded in `f32` at 2 m from the origin, may come
/// out a few ulps (about 1e-4 mm) below the exact one, and must still never be skipped.
const BOX_SLACK_MM: f32 = 0.01;

/// Which half of a line, front or back, a placement is looked for in; `Any` for the whole
/// line (a crossing with a side line, which runs between the two halves).
///
/// The halves are split by the plane `z = split`, where `split` is the middle of the depth
/// of the line itself ([`Placer::split_z`]): for a girth, halfway between its frontmost and
/// its backmost point. Not `z = 0`: the body stands with the plane of its centre of mass
/// near `z = 0`, but a body with a large bust and a hollow back carries its back waist in
/// front of that plane (`z` above 0 at the centre back), and the back of its waist would
/// not be in the back half.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Half {
    Front,
    Back,
    Any,
}

impl Half {
    /// Whether `p` is in this half of a line split at `z = split`.
    #[inline]
    pub fn contains(self, p: Vec3A, split: f32) -> bool {
        match self {
            Self::Front => p.z > split,
            Self::Back => p.z <= split,
            Self::Any => true,
        }
    }
}

/// Positions of the landmarks and of the points of the reference lines on one surface.
#[derive(Clone, Debug)]
pub struct RefPoints {
    /// The points of the lines back to back, in [`RefLineKey`] order; line `k` ends at
    /// `ends[k]`. A line the body does not have is empty.
    points: Vec<Vec3A>,
    ends: [u32; RefLineKey::COUNT],
    /// NaN for a landmark the body does not have.
    landmarks: [Vec3A; LandmarkKey::COUNT],
}

impl Default for RefPoints {
    fn default() -> Self {
        Self {
            points: Vec::new(),
            ends: [0; RefLineKey::COUNT],
            landmarks: [Vec3A::NAN; LandmarkKey::COUNT],
        }
    }
}

impl RefPoints {
    /// Empty: every line empty, every landmark NaN.
    pub fn new() -> Self {
        Self::default()
    }

    /// The positions of `refs` on the mesh `topo` with vertex positions `pos`. Allocates
    /// only the first time (the number of points never changes for one asset).
    ///
    /// A landmark is evaluated in `f64` through its path point (as
    /// [`BodyRefs::landmark_position`]) and rounded to `f32`; a point of a line with
    /// [`PathPoint::position`].
    pub fn refresh(&mut self, refs: &BodyRefs, topo: &Topology, pos: &[Vec3A]) {
        for key in LandmarkKey::ALL {
            self.landmarks[key.index()] = refs
                .landmark_position(key, topo, pos)
                .map_or(Vec3A::NAN, |p| p.as_vec3().into());
        }
        self.points.clear();
        for key in RefLineKey::ALL {
            if let Some(path) = refs.line(key) {
                self.points
                    .extend(path.points.iter().map(|p| p.position(topo, pos)));
            }
            self.ends[key.index()] = u32::try_from(self.points.len()).unwrap_or(u32::MAX);
        }
    }

    /// The points of the line `key`, in order; empty if the body does not have it.
    pub fn line(&self, key: RefLineKey) -> &[Vec3A] {
        let index = key.index();
        let start = index
            .checked_sub(1)
            .map_or(0, |prev| self.ends[prev] as usize);
        self.points
            .get(start..self.ends[index] as usize)
            .unwrap_or(&[])
    }

    /// Position of the landmark `key`; NaN if the body does not have it.
    pub fn landmark(&self, key: LandmarkKey) -> Vec3A {
        self.landmarks[key.index()]
    }
}

/// The placement queries on one body. See the [module docs](self).
#[derive(Clone, Copy, Debug)]
pub struct Placer<'a> {
    pub topo: &'a Topology,
    pub refs: &'a BodyRefs,
    /// The positions of `refs` on the surface the points are placed on.
    pub points: &'a RefPoints,
}

impl<'a> Placer<'a> {
    pub fn new(topo: &'a Topology, refs: &'a BodyRefs, points: &'a RefPoints) -> Self {
        Self { topo, refs, points }
    }

    /// The point of the reference line `line` at the fraction `t` (0 to 1) of the way, along
    /// the line, from the landmark `from` to the landmark `to`: the point of the line nearest
    /// to that arc length (no new point between two of its own, so that a line traced along
    /// the reference passes through it), or one of the two landmarks if it is nearer.
    ///
    /// Both landmarks are expected on the line (they are taken where the line passes
    /// nearest to them). Round a closed line the way is the shorter one from `from` to
    /// `to` (the way the line runs on a tie, see [`ring_goes_forward`]), either way, and may pass its first point; along an open line it may run backwards (`to` before
    /// `from`). At `t == 0` the point is `from`, at `t == 1` it is `to`.
    ///
    /// `None` if the body has no such line or landmark, or `t` is not finite.
    pub fn on_ref_line(
        &self,
        line: RefLineKey,
        from: LandmarkKey,
        to: LandmarkKey,
        t: f32,
    ) -> Option<SurfacePoint> {
        let path = self.refs.line(line)?;
        let points = self.points.line(line);
        if points.len() < 2 || points.len() != path.points.len() || !t.is_finite() {
            return None;
        }
        let closed = path.closed;
        let total = line_length(points, closed);
        let start = arc_param(points, closed, self.landmark_position(from)?);
        let to_at = arc_param(points, closed, self.landmark_position(to)?);
        let end = if closed {
            // Round a ring the way is the shorter of the two (what a person means by "from
            // the front to the right side"), the way the ring runs on a tie (within
            // RING_TIE_SHARE of the ring): `ahead` is the
            // arc length from `from` forwards to `to`, the other way is `total - ahead`.
            let ahead = (to_at - start).rem_euclid(total);
            if ring_goes_forward(f64::from(ahead), f64::from(total)) {
                start + ahead
            } else {
                start - (total - ahead)
            }
        } else {
            to_at
        };
        let mut target = start + (end - start) * t;
        if closed {
            target = target.rem_euclid(total);
        }
        // The point nearest to the target arc length (round a ring, either way), among the
        // points of the line and the two landmarks: the first one on a tie, the points of the
        // line first. The landmarks are there so that the two ends of the way are exactly
        // the landmarks even when they lie between two points of the line; nearest
        // neighbours among a fixed set of arc lengths move forwards with the target, so the
        // point moves forwards with `t`, from `from` to `to`.
        let off = |s: f32| {
            let d = (s - target).abs();
            if closed { d.min(total - d) } else { d }
        };
        let mut best: Option<(f32, usize)> = None;
        let mut s = 0.0;
        for (i, p) in points.iter().enumerate() {
            if i > 0 {
                s += points[i - 1].distance(*p);
            }
            let here = off(s);
            if best.is_none_or(|(least, _)| here.total_cmp(&least).is_lt()) {
                best = Some((here, i));
            }
        }
        let (least, index) = best?;
        let mut landmark = None;
        let mut least = least;
        for (s, key) in [(start, from), (to_at, to)] {
            let here = off(s);
            if here.total_cmp(&least).is_lt() {
                least = here;
                landmark = Some(key);
            }
        }
        match landmark {
            Some(key) => self.refs.landmark(key),
            None => path.points[index].to_surface_point(self.topo),
        }
    }

    /// Where the reference line `line` crosses the reference line `other`, as a point of
    /// `line`: its point nearest to `other`, within `half`. Two lines of the body cross
    /// once in each half at most (a girth and a centre or side line), so `half` picks the
    /// crossing.
    ///
    /// `None` if the body has no such lines or `line` has no point in `half`.
    pub fn crossing(
        &self,
        line: RefLineKey,
        other: RefLineKey,
        half: Half,
    ) -> Option<SurfacePoint> {
        let target = self.points.line(other);
        let other_path = self.refs.line(other)?;
        if target.len() < 2 || target.len() != other_path.points.len() {
            return None;
        }
        let closed = other_path.closed;
        let segments = segment_count(target.len(), closed);
        // The target split in runs of `CROSS_CHUNK` segments, each with its bounding box: the
        // distance to a box is a lower bound of the distance to every segment in it. A
        // sample's distance to the line is the least over the segments, exact whatever the
        // order the segments are visited in; a run whose box is farther than the least so
        // far cannot lower it and is skipped. The boxes are on the stack: no allocation.
        let mut boxes = [(Vec3A::ZERO, Vec3A::ZERO); MAX_CHUNKS];
        let chunks = segments.div_ceil(CROSS_CHUNK).min(MAX_CHUNKS);
        for (c, slot) in boxes.iter_mut().enumerate().take(chunks) {
            let run = chunk(c, chunks, segments);
            let mut lo = Vec3A::splat(f32::INFINITY);
            let mut hi = Vec3A::splat(f32::NEG_INFINITY);
            // The segments of the run and so both ends of each: one point more.
            for i in run.start..=run.end {
                let p = target[i % target.len()];
                lo = lo.min(p);
                hi = hi.max(p);
            }
            *slot = (lo, hi);
        }
        let boxes = &boxes[..chunks];
        let distance = |p: Vec3A, bound: f32| {
            let mut least = f32::INFINITY;
            for (c, &(lo, hi)) in boxes.iter().enumerate() {
                let outside = (lo - p).max(p - hi).max(Vec3A::ZERO);
                let near = outside.length() - BOX_SLACK_MM;
                if near > least || near > bound {
                    continue;
                }
                for i in chunk(c, chunks, segments) {
                    let d = segment_distance(target[i], target[(i + 1) % target.len()], p);
                    least = least.min(d);
                }
            }
            least
        };
        // A whole segment of `line` is skipped when its box is farther from every box of the
        // target than the least distance so far: none of its samples can win.
        let segment_far = |a: Vec3A, b: Vec3A, bound: f32| {
            let (lo, hi) = (a.min(b), a.max(b));
            boxes.iter().all(|&(tlo, thi)| {
                let gap = (tlo - hi).max(lo - thi).max(Vec3A::ZERO);
                gap.length() - BOX_SLACK_MM > bound
            })
        };
        self.best_bounded(line, half, distance, segment_far)
    }

    /// The point of the reference line `key`, within `half`, that minimises `cost`, as a
    /// point exactly on the line: the line is sampled [`PLACE_SUBSTEPS`] times per segment
    /// (from each point of it towards the next), the first least sample wins.
    ///
    /// `None` if the body has no such line or none of its samples is in `half`.
    pub fn best_on_line(
        &self,
        key: RefLineKey,
        half: Half,
        cost: impl Fn(Vec3A) -> f32,
    ) -> Option<SurfacePoint> {
        self.best_bounded(key, half, |p, _| cost(p), |_, _, _| false)
    }

    /// [`Placer::best_on_line`] with a cost that is told the least cost so far: it may return
    /// any value not below that bound instead of its exact value, since such a sample never
    /// wins. `far(start, end, bound)` may say that every sample of the segment from `start`
    /// to `end` costs more than `bound`: the segment is then skipped. Neither changes the
    /// answer, only how fast it comes.
    fn best_bounded(
        &self,
        key: RefLineKey,
        half: Half,
        cost: impl Fn(Vec3A, f32) -> f32,
        far: impl Fn(Vec3A, Vec3A, f32) -> bool,
    ) -> Option<SurfacePoint> {
        let path = self.refs.line(key)?;
        let points = self.points.line(key);
        if points.len() < 2 || points.len() != path.points.len() {
            return None;
        }
        let split = split_z(points);
        let segments = segment_count(points.len(), path.closed);
        let mut best: Option<(f32, usize, f32)> = None;
        for i in 0..segments {
            let (start, end) = (points[i], points[(i + 1) % points.len()]);
            if let Some((least, _, _)) = best
                && far(start, end, least)
            {
                continue;
            }
            for k in 0..PLACE_SUBSTEPS {
                let along = f32::from(k) / f32::from(PLACE_SUBSTEPS);
                let point = start.lerp(end, along);
                if !half.contains(point, split) {
                    continue;
                }
                let bound = best.map_or(f32::INFINITY, |(least, _, _)| least);
                let here = cost(point, bound);
                if best.is_none_or(|(least, _, _)| here < least) {
                    best = Some((here, i, along));
                }
            }
        }
        let (_, i, along) = best?;
        let next = (i + 1) % points.len();
        PathPoint::lerp(self.topo, &path.points[i], &path.points[next], along)
    }

    /// Arc length along the reference line `key`, from its first point, of the point of the
    /// line nearest to `p`: where `p` is along it, to put points of a line in order. `None`
    /// if the body has no such line.
    pub fn along_line(&self, key: RefLineKey, p: Vec3A) -> Option<f32> {
        let path = self.refs.line(key)?;
        let points = self.points.line(key);
        (points.len() >= 2).then(|| arc_param(points, path.closed, p))
    }

    /// Length of the reference line `key`, closing segment included; `None` if the body
    /// has no such line.
    pub fn line_length(&self, key: RefLineKey) -> Option<f32> {
        let path = self.refs.line(key)?;
        let points = self.points.line(key);
        (points.len() >= 2).then(|| line_length(points, path.closed))
    }

    /// Where the line `key` is split into its front and back halves ([`Half`]): the middle
    /// of its depth, `z` mm. `None` if the body has no such line.
    pub fn split_z(&self, key: RefLineKey) -> Option<f32> {
        let points = self.points.line(key);
        (self.refs.line(key).is_some() && !points.is_empty()).then(|| split_z(points))
    }

    /// The landmark `key` as a point of the surface.
    pub fn landmark(&self, key: LandmarkKey) -> Option<SurfacePoint> {
        self.refs.landmark(key)
    }

    /// Position of the landmark `key`; `None` if the body does not have it.
    pub fn landmark_position(&self, key: LandmarkKey) -> Option<Vec3A> {
        let p = self.points.landmark(key);
        p.is_finite().then_some(p)
    }
}

/// Room for the boxes of [`Placer::crossing`]: 64 runs of [`CROSS_CHUNK`] segments, far more
/// than the longest line of the body has. A longer line is cut short (its last box covers
/// the rest).
const MAX_CHUNKS: usize = 64;

/// The middle of the depth (`z`) of a line's points.
fn split_z(points: &[Vec3A]) -> f32 {
    let (lo, hi) = points
        .iter()
        .fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), p| {
            (lo.min(p.z), hi.max(p.z))
        });
    f32::midpoint(lo, hi)
}

/// The segments of run `c` of `chunks` over `segments`: [`CROSS_CHUNK`] each, the last one
/// up to the end.
fn chunk(c: usize, chunks: usize, segments: usize) -> std::ops::Range<usize> {
    let first = c * CROSS_CHUNK;
    first..if c + 1 == chunks {
        segments
    } else {
        first + CROSS_CHUNK
    }
}

fn segment_count(points: usize, closed: bool) -> usize {
    if closed { points } else { points - 1 }
}

/// Length of a polyline in `f32`, summed in the order of its points, closing segment last.
fn line_length(points: &[Vec3A], closed: bool) -> f32 {
    let mut s = 0.0;
    for w in points.windows(2) {
        s += w[0].distance(w[1]);
    }
    if closed {
        s += points[points.len() - 1].distance(points[0]);
    }
    s
}

/// Arc length along the polyline of its point nearest to `p`: the nearest segment (the
/// first on a tie), then the orthogonal projection on it, clamped to its ends.
fn arc_param(points: &[Vec3A], closed: bool, p: Vec3A) -> f32 {
    let segments = segment_count(points.len(), closed);
    let mut best = 0;
    let mut least = f32::INFINITY;
    for i in 0..segments {
        let d = segment_distance(points[i], points[(i + 1) % points.len()], p);
        if i == 0 || d.total_cmp(&least).is_lt() {
            best = i;
            least = d;
        }
    }
    // The arc length at the start of the nearest segment, summed as `line_length` sums.
    let mut head = 0.0;
    for w in points[..=best].windows(2) {
        head += w[0].distance(w[1]);
    }
    let (from, to) = (points[best], points[(best + 1) % points.len()]);
    let tail = head + from.distance(to);
    let along = to - from;
    // A segment of two coincident points has no direction: its start (as `segment_distance`).
    let t = ((p - from).dot(along) / along.length_squared().max(f32::MIN_POSITIVE)).clamp(0.0, 1.0);
    head + t * (tail - head)
}

/// Distance from `p` to the segment from `a` to `b` (a point, if they coincide).
fn segment_distance(a: Vec3A, b: Vec3A, p: Vec3A) -> f32 {
    let along = b - a;
    let t = ((p - a).dot(along) / along.length_squared().max(f32::MIN_POSITIVE)).clamp(0.0, 1.0);
    p.distance(a + along * t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arc_param_on_a_square() {
        let square = [
            Vec3A::new(0.0, 0.0, 0.0),
            Vec3A::new(10.0, 0.0, 0.0),
            Vec3A::new(10.0, 10.0, 0.0),
            Vec3A::new(0.0, 10.0, 0.0),
        ];
        assert!((line_length(&square, true) - 40.0).abs() < 1e-6);
        assert!((line_length(&square, false) - 30.0).abs() < 1e-6);
        assert!((arc_param(&square, true, Vec3A::new(12.0, 5.0, 0.0)) - 15.0).abs() < 1e-5);
        // On the closing segment of the ring only.
        assert!((arc_param(&square, true, Vec3A::new(-1.0, 5.0, 0.0)) - 35.0).abs() < 1e-5);
        // Past the end of the open line: its last point.
        assert!((arc_param(&square, false, Vec3A::new(-1.0, 12.0, 0.0)) - 30.0).abs() < 1e-5);
    }

    #[test]
    fn arc_param_with_coincident_points() {
        let a = Vec3A::new(0.0, 0.0, 0.0);
        let b = Vec3A::new(10.0, 0.0, 0.0);
        // All the points the same: the first, not NaN.
        assert_eq!(arc_param(&[a, a], false, Vec3A::new(3.0, 4.0, 0.0)), 0.0);
        assert_eq!(arc_param(&[a, a, a], true, b), 0.0);
        // A repeated point in the middle of a line: the arc lengths go on past it.
        let s = arc_param(&[a, b, b, Vec3A::new(10.0, 10.0, 0.0)], false, b);
        assert!(s.is_finite() && (s - 10.0).abs() < 1e-5, "{s}");
        let s = arc_param(
            &[a, b, b, Vec3A::new(10.0, 10.0, 0.0)],
            false,
            Vec3A::new(11.0, 6.0, 0.0),
        );
        assert!((s - 16.0).abs() < 1e-5, "{s}");
    }

    #[test]
    fn segment_distance_of_a_point_segment() {
        let a = Vec3A::new(1.0, 2.0, 3.0);
        assert!((segment_distance(a, a, Vec3A::new(1.0, 2.0, 7.0)) - 4.0).abs() < 1e-6);
    }

    #[test]
    fn halves() {
        assert!(Half::Front.contains(Vec3A::Z, 0.0));
        assert!(!Half::Front.contains(Vec3A::ZERO, 0.0));
        assert!(Half::Back.contains(Vec3A::ZERO, 0.0));
        assert!(Half::Back.contains(Vec3A::Z, 2.0));
        assert!(Half::Any.contains(-Vec3A::Z, 0.0));
        let ring = [Vec3A::new(0.0, 0.0, 130.0), Vec3A::new(0.0, 0.0, -10.0)];
        assert!((split_z(&ring) - 60.0).abs() < 1e-6);
    }
}
