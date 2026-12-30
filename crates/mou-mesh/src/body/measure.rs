//! The eight measurements as functions of the morph weights, on a reduced
//! set of points (decision D18).
//!
//! A measurement looks at a few hundred points of the body: the rings of the
//! girths, the path of the shoulder width, a handful of landmarks. Each of
//! them is a fixed combination of one, two or three vertices (on a vertex,
//! along an edge, inside a face), and a vertex is `neutral + Σ weight · target`,
//! so each point is itself
//!
//! ```text
//! point(w) = point(0) + Σ_axis |w_axis| · delta(axis, side of w_axis)
//! ```
//!
//! with the deltas combined once, in [`Measurer::new`]. Evaluating the eight
//! measurements for a set of weights then costs a pass over those few hundred
//! points instead of a morph of the whole body: this is what lets the fitting
//! run many times per frame.
//!
//! The values are the ones of [`MeasureDefs::evaluate`](super::MeasureDefs::evaluate)
//! on the morphed body, which stays the reference of what each definition
//! means. The two differ only by the rounding of the morphed positions to
//! `f32` (the points here are combined in `f64`): some 1e-4 mm.
//!
//! The [`Measurer`] also gives the fitting the derivatives of the
//! measurements with respect to the weights (`Measurer::column`).

use glam::{DVec2, DVec3};
use mou_math::orient2d;

use super::asset::{BodyAsset, TargetAxis};
use super::morph::MorphWeights;
use super::refs::{BodyRefs, LandmarkKey, MeasureDef, MeasureKey, RefLineKey};
use crate::path::PathPoint;
use crate::topology::Topology;

/// Number of morph targets: two sides per axis. Slot `2 · axis` is the `Decr`
/// target and `2 · axis + 1` the `Incr` one, as in `TargetKey::code`.
pub(super) const SLOTS: usize = 2 * TargetAxis::COUNT;

const MEASURES: usize = MeasureKey::COUNT;

/// How one measurement is computed from the points of its range.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Plan {
    /// The definition names something the body does not have: NaN.
    Undefined,
    /// Perimeter of the convex hull of the points projected on (x, z).
    Hull { start: usize, end: usize },
    /// Length of the polyline through the points.
    Path {
        start: usize,
        end: usize,
        closed: bool,
    },
    /// Mean height of the points of `[start, end)` minus the height of `to`.
    Drop { start: usize, end: usize, to: usize },
    /// Height of `top` above `sole`.
    Height { top: usize, sole: usize },
}

/// Evaluates the measurements of a body for any morph weights without
/// morphing the body. See the [module docs](self).
#[derive(Debug, Clone)]
pub struct Measurer {
    /// The measurement points on the neutral body, mm. Every measurement has
    /// its own contiguous range: a point two measurements share is repeated.
    neutral: Vec<DVec3>,
    /// For every target slot, where its entries are in `entry_point` and
    /// `entry_delta`: the ones that move points of measurement `k` are
    /// `slots[slot][k]..slots[slot][k + 1]`.
    slots: [[usize; MEASURES + 1]; SLOTS],
    /// The points a target moves, increasing inside a slot (so grouped by
    /// measurement, in order)…
    entry_point: Vec<u32>,
    /// …and by how much at weight 1, mm.
    entry_delta: Vec<DVec3>,
    plans: [Plan; MEASURES],
    /// Number of points of the longest ring measured with a hull.
    largest_ring: usize,
}

/// Working memory of a [`Measurer`], reused from one call to the next so
/// that measuring allocates nothing once it has been used with that
/// measurer. It carries no result: any scratch gives the same values.
#[derive(Debug, Clone, Default)]
pub struct MeasureScratch {
    /// Positions of the measurement points for the weights at hand.
    pub(super) points: Vec<DVec3>,
    /// Derivative of each point's measurement with respect to the point.
    pub(super) grad: Vec<DVec3>,
    /// Indices of the points of a ring, sorted for the hull.
    order: Vec<u32>,
    /// Indices of the vertices of a hull, the first repeated at the end.
    chain: Vec<u32>,
}

impl MeasureScratch {
    /// An empty scratch; it grows on first use.
    pub fn new() -> Self {
        Self::default()
    }
}

/// A point as a fixed combination of vertices, evaluated exactly as
/// `PathPoint::position_f64` does (same operations, same order), so that on
/// the neutral body the two give the same bits.
#[derive(Debug, Clone, Copy)]
enum Combo {
    Vertex(u32),
    /// `a + (b − a) · t`.
    Edge {
        a: u32,
        b: u32,
        t: f64,
    },
    /// `v0 · (1 − u − v) + v1 · u + v2 · v`.
    Face {
        vertices: [u32; 3],
        u: f64,
        v: f64,
    },
}

impl Combo {
    /// `None` if `point` names something the topology does not have.
    fn of(topo: &Topology, point: &PathPoint) -> Option<Self> {
        let indices = topo.indices();
        match *point {
            PathPoint::Vertex(v) => (v.0 < topo.vertex_count()).then_some(Self::Vertex(v.0)),
            PathPoint::Edge { edge, t } => {
                let h = edge.halfedge();
                let a = *indices.get(h.index())?;
                let b = *indices.get(h.next().index())?;
                Some(Self::Edge { a, b, t })
            }
            PathPoint::Face(point) => {
                let corner = usize::try_from(point.face.0).ok()?.checked_mul(3)?;
                let vertices = *indices.get(corner..)?.first_chunk()?;
                let (u, v) = (f64::from(point.uv[0]), f64::from(point.uv[1]));
                Some(Self::Face { vertices, u, v })
            }
        }
    }

    /// The combination of the values `at` gives for the vertices. Linear in
    /// those values: it combines positions and displacements alike.
    fn eval(&self, at: impl Fn(u32) -> DVec3) -> DVec3 {
        match *self {
            Self::Vertex(v) => at(v),
            Self::Edge { a, b, t } => {
                let (a, b) = (at(a), at(b));
                a + (b - a) * t
            }
            Self::Face { vertices, u, v } => {
                let [v0, v1, v2] = vertices.map(at);
                v0 * (1.0 - u - v) + v1 * u + v2 * v
            }
        }
    }
}

/// Collects the points of the measurements while the plans are laid out.
struct Layout<'a> {
    topo: &'a Topology,
    refs: &'a BodyRefs,
    combos: Vec<Option<Combo>>,
    measure_of: Vec<u8>,
    measure: u8,
}

impl Layout<'_> {
    fn push(&mut self, point: &PathPoint) -> usize {
        self.combos.push(Combo::of(self.topo, point));
        self.measure_of.push(self.measure);
        self.combos.len() - 1
    }

    fn push_points(&mut self, points: &[PathPoint]) -> (usize, usize) {
        let start = self.combos.len();
        for point in points {
            self.push(point);
        }
        (start, self.combos.len())
    }

    fn push_landmark(&mut self, key: LandmarkKey) -> Option<usize> {
        let point = self.refs.landmark(key)?;
        Some(self.push(&PathPoint::from_surface_point(self.topo, point)))
    }

    fn line(&self, key: RefLineKey) -> Option<&[PathPoint]> {
        // Copy of the reference with the lifetime of the borrowed refs, so
        // that pushing while holding the points is allowed.
        let refs: &BodyRefs = self.refs;
        refs.line(key).map(|path| path.points.as_slice())
    }

    fn plan(&mut self, def: &MeasureDef) -> Plan {
        let before = self.combos.len();
        let plan = self.try_plan(def);
        if plan.is_none() {
            // Nothing of a definition that cannot be evaluated is kept.
            self.combos.truncate(before);
            self.measure_of.truncate(before);
        }
        plan.unwrap_or(Plan::Undefined)
    }

    fn try_plan(&mut self, def: &MeasureDef) -> Option<Plan> {
        Some(match def {
            MeasureDef::HullGirth { line } => {
                let points = self.line(*line)?.to_vec();
                let (start, end) = self.push_points(&points);
                Plan::Hull { start, end }
            }
            MeasureDef::PathLength { path } => {
                let (start, end) = self.push_points(&path.points);
                Plan::Path {
                    start,
                    end,
                    closed: path.closed,
                }
            }
            MeasureDef::Polyline { points } => {
                let start = self.combos.len();
                for key in points {
                    self.push_landmark(*key)?;
                }
                Plan::Path {
                    start,
                    end: self.combos.len(),
                    closed: false,
                }
            }
            MeasureDef::Drop { from, to } => {
                let points = self.line(*from)?.to_vec();
                let (start, end) = self.push_points(&points);
                let to = self.push_landmark(*to)?;
                Plan::Drop { start, end, to }
            }
            MeasureDef::Height => {
                let top = self.push_landmark(LandmarkKey::TopOfHead)?;
                let sole = self.push_landmark(LandmarkKey::Sole)?;
                Plan::Height { top, sole }
            }
        })
    }
}

impl Measurer {
    /// Prepares the measurements of `asset`: finds the points its definitions
    /// look at and combines the neutral shape and every target on them.
    ///
    /// Total: a definition that names a line or a landmark the body does not
    /// have measures NaN, and a point that is not on the topology is NaN.
    /// Cost: about one pass over the asset; allocates.
    pub fn new(asset: &BodyAsset) -> Self {
        let mut layout = Layout {
            topo: &asset.topology,
            refs: &asset.refs,
            combos: Vec::new(),
            measure_of: Vec::new(),
            measure: 0,
        };
        let mut plans = [Plan::Undefined; MEASURES];
        for ((plan, def), measure) in plans.iter_mut().zip(&asset.measures.defs).zip(0_u8..) {
            layout.measure = measure;
            *plan = layout.plan(def);
        }
        let Layout {
            combos, measure_of, ..
        } = layout;

        let position = |vertex: u32| {
            asset
                .neutral
                .get(vertex as usize)
                .map_or(DVec3::NAN, |p| p.as_dvec3())
        };
        let neutral = combos
            .iter()
            .map(|combo| combo.map_or(DVec3::NAN, |combo| combo.eval(position)))
            .collect();

        // Each target spread over the vertices, then combined on the points.
        let mut slots = [[0; MEASURES + 1]; SLOTS];
        let mut entry_point = Vec::new();
        let mut entry_delta = Vec::new();
        let mut dense = vec![DVec3::ZERO; asset.neutral.len()];
        for target in &asset.targets {
            let Some(slot) = slots.get_mut(target.key.code() as usize) else {
                continue;
            };
            for (&vertex, delta) in target.indices.iter().zip(&target.deltas) {
                if let Some(d) = dense.get_mut(vertex as usize) {
                    *d = DVec3::from_array(delta.map(f64::from));
                }
            }
            // The points are grouped by measurement, in increasing order.
            let mut measure = 0;
            slot[0] = entry_point.len();
            for ((point, combo), &owner) in (0_u32..).zip(&combos).zip(&measure_of) {
                while measure < usize::from(owner) {
                    measure += 1;
                    slot[measure] = entry_point.len();
                }
                let Some(combo) = combo else { continue };
                let delta =
                    combo.eval(|vertex| dense.get(vertex as usize).copied().unwrap_or(DVec3::ZERO));
                if delta != DVec3::ZERO {
                    entry_point.push(point);
                    entry_delta.push(delta);
                }
            }
            for end in &mut slot[measure + 1..] {
                *end = entry_point.len();
            }
            for &vertex in &target.indices {
                if let Some(d) = dense.get_mut(vertex as usize) {
                    *d = DVec3::ZERO;
                }
            }
        }
        let largest_ring = plans
            .iter()
            .map(|plan| match *plan {
                Plan::Hull { start, end } => end - start,
                _ => 0,
            })
            .max()
            .unwrap_or(0);
        Self {
            neutral,
            slots,
            entry_point,
            entry_delta,
            plans,
            largest_ring,
        }
    }

    /// Number of measurement points (a point shared by two measurements
    /// counts twice).
    pub fn point_count(&self) -> usize {
        self.neutral.len()
    }

    /// The eight measurements, mm, of the body with weights `w`, indexed by
    /// [`MeasureKey::index`]: what `MeasureDefs::evaluate` gives on the
    /// positions of `apply_morph`, see the [module docs](self).
    ///
    /// Depends only on the body and on `w`; allocates nothing once `scratch`
    /// has been used with this measurer.
    pub fn measure(&self, w: &MorphWeights, scratch: &mut MeasureScratch) -> [f64; MEASURES] {
        let mut weights = [0.0; TargetAxis::COUNT];
        for (axis, weight) in TargetAxis::ALL.into_iter().zip(&mut weights) {
            let value = w.get(axis);
            // A NaN weight counts as zero, as in `apply_morph`.
            *weight = if value.is_nan() {
                0.0
            } else {
                f64::from(value)
            };
        }
        self.place(&weights, scratch);
        self.values(scratch, false)
    }

    /// Writes into `scratch.points` the measurement points for `weights`.
    pub(super) fn place(&self, weights: &[f64; TargetAxis::COUNT], scratch: &mut MeasureScratch) {
        // Room for everything a call can need, so that only the first call
        // with a scratch allocates: a hull of `n` points has a chain of at
        // most `2n` indices while it is built.
        let ring = self.largest_ring;
        scratch
            .order
            .reserve(ring.saturating_sub(scratch.order.len()));
        scratch
            .chain
            .reserve((2 * ring).saturating_sub(scratch.chain.len()));
        scratch
            .grad
            .reserve(self.neutral.len().saturating_sub(scratch.grad.len()));
        let points = &mut scratch.points;
        points.clear();
        points.extend_from_slice(&self.neutral);
        for (axis, &weight) in weights.iter().enumerate() {
            if weight == 0.0 {
                continue;
            }
            let slot = &self.slots[2 * axis + usize::from(weight > 0.0)];
            let (start, end) = (slot[0], slot[MEASURES]);
            let amount = weight.abs();
            for (&point, &delta) in self.entry_point[start..end]
                .iter()
                .zip(&self.entry_delta[start..end])
            {
                points[point as usize] += delta * amount;
            }
        }
    }

    /// The measurements of the points in `scratch.points`. With `gradients`,
    /// also fills `scratch.grad` with the derivative of each point's own
    /// measurement with respect to the position of the point.
    ///
    /// The derivative of a length is the unit vector along it, so a point of
    /// a polyline gets the sum of the unit vectors from its two neighbours;
    /// on a hull only the vertices of the hull count, with their neighbours
    /// *on the hull*. Where a length is zero or two hull edges are aligned
    /// the function has a kink and this is one of its one-sided derivatives.
    pub(super) fn values(&self, scratch: &mut MeasureScratch, gradients: bool) -> [f64; MEASURES] {
        let MeasureScratch {
            points,
            grad,
            order,
            chain,
        } = scratch;
        let points = points.as_slice();
        if gradients {
            grad.clear();
            grad.resize(points.len(), DVec3::ZERO);
        }
        let mut out = [f64::NAN; MEASURES];
        for (value, plan) in out.iter_mut().zip(&self.plans) {
            *value = match *plan {
                Plan::Undefined => f64::NAN,
                Plan::Hull { start, end } => {
                    let perimeter = hull_perimeter(points, start, end, order, chain);
                    if gradients {
                        for pair in chain.windows(2) {
                            let (a, b) = (pair[0] as usize, pair[1] as usize);
                            let along = points[b] - points[a];
                            let along = DVec3::new(along.x, 0.0, along.z).normalize_or_zero();
                            grad[a] -= along;
                            grad[b] += along;
                        }
                    }
                    perimeter
                }
                Plan::Path { start, end, closed } => {
                    let mut length = 0.0;
                    let mut segment = |a: usize, b: usize| {
                        let along = points[b] - points[a];
                        length += along.length();
                        if gradients {
                            let along = along.normalize_or_zero();
                            grad[a] -= along;
                            grad[b] += along;
                        }
                    };
                    for a in start..end.saturating_sub(1) {
                        segment(a, a + 1);
                    }
                    if closed && end > start {
                        segment(end - 1, start);
                    }
                    length
                }
                Plan::Drop { start, end, to } => {
                    let sum: f64 = points[start..end].iter().map(|p| p.y).sum();
                    // A line has far fewer than 2^53 points: exact.
                    #[allow(clippy::cast_precision_loss)]
                    let count = (end - start) as f64;
                    if gradients {
                        for g in &mut grad[start..end] {
                            g.y += 1.0 / count;
                        }
                        grad[to].y -= 1.0;
                    }
                    sum / count - points[to].y
                }
                Plan::Height { top, sole } => {
                    if gradients {
                        grad[top].y += 1.0;
                        grad[sole].y -= 1.0;
                    }
                    points[top].y - points[sole].y
                }
            };
        }
        out
    }

    /// The derivative of every measurement along one target: how many mm
    /// each one grows per unit of the target `slot` (`2 · axis + side`),
    /// given the per-point derivatives left in `scratch.grad` by
    /// [`Measurer::values`]. This is the chain rule, `Σ grad(point) · delta(point)`,
    /// exact because the points are linear in the target.
    pub(super) fn column(&self, slot: usize, scratch: &MeasureScratch) -> [f64; MEASURES] {
        let mut out = [0.0; MEASURES];
        let bounds = &self.slots[slot];
        for (k, value) in out.iter_mut().enumerate() {
            let (start, end) = (bounds[k], bounds[k + 1]);
            *value = self.entry_point[start..end]
                .iter()
                .zip(&self.entry_delta[start..end])
                .map(|(&point, &delta)| scratch.grad[point as usize].dot(delta))
                .sum();
        }
        out
    }
}

/// Perimeter of the convex hull of `points[start..end]` projected on the
/// horizontal plane (x, z): the taut tape of decision D18. Leaves in `chain`
/// the indices of the vertices of the hull in order, the first repeated at
/// the end (empty with fewer than two points or when a point is not finite,
/// which gives NaN).
///
/// The same method and the same conventions as
/// [`mou_math::convex_hull_perimeter`] (Andrew's monotone chain, 1979, with
/// the exact `orient2d`), which only returns the perimeter: here the
/// vertices are needed too, for the derivative. Equal points are told apart
/// by their index, so the order, and with it the vertex that stands for a
/// group of coincident points, is the same whatever `order` held before.
fn hull_perimeter(
    points: &[DVec3],
    start: usize,
    end: usize,
    order: &mut Vec<u32>,
    chain: &mut Vec<u32>,
) -> f64 {
    chain.clear();
    order.clear();
    if end - start < 2 {
        return 0.0;
    }
    if points[start..end].iter().any(|p| !p.is_finite()) {
        return f64::NAN;
    }
    // `+ 0.0` turns -0.0 into +0.0, which `total_cmp` would tell apart.
    let key = |i: u32| {
        let p = points[i as usize];
        DVec2::new(p.x + 0.0, p.z + 0.0)
    };
    // A ring has far fewer than 2^32 points (the asset format counts in u32).
    #[allow(clippy::cast_possible_truncation)]
    order.extend(start as u32..end as u32);
    order.sort_unstable_by(|&i, &j| {
        let (a, b) = (key(i), key(j));
        a.x.total_cmp(&b.x)
            .then(a.y.total_cmp(&b.y))
            .then(i.cmp(&j))
    });
    let push = |chain: &mut Vec<u32>, floor: usize, i: u32| {
        while chain.len() >= floor + 2 {
            let len = chain.len();
            if orient2d(key(chain[len - 2]), key(chain[len - 1]), key(i)) > 0.0 {
                break;
            }
            chain.pop();
        }
        chain.push(i);
    };
    // Lower chain left to right, then the upper one back to the first point.
    for &i in order.iter() {
        push(chain, 0, i);
    }
    let floor = chain.len() - 1;
    for &i in order.iter().rev().skip(1) {
        push(chain, floor, i);
    }
    chain
        .windows(2)
        .map(|pair| key(pair[0]).distance(key(pair[1])))
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    use mou_math::convex_hull_perimeter;
    use proptest::prelude::*;

    /// `SplitMix64` (Steele, Lea, Flood 2014): one seed from proptest drives
    /// a whole case (float range strategies of proptest 1.12 trip a debug
    /// assertion once in a while, see docs/plans/M1-note.md).
    struct Rng(u64);

    impl Rng {
        fn next(&mut self) -> u64 {
            self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut z = self.0;
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            z ^ (z >> 31)
        }
    }

    fn hull(points: &[DVec3]) -> (f64, Vec<u32>) {
        let (mut order, mut chain) = (Vec::new(), Vec::new());
        let perimeter = hull_perimeter(points, 0, points.len(), &mut order, &mut chain);
        (perimeter, chain)
    }

    fn reference(points: &[DVec3]) -> f64 {
        let flat: Vec<DVec2> = points.iter().map(|p| DVec2::new(p.x, p.z)).collect();
        convex_hull_perimeter(&flat, &mut Vec::new())
    }

    /// Points on a coarse grid: many coincident and many collinear ones.
    fn grid_points(seed: u64, count: usize, cells: u64) -> Vec<DVec3> {
        let mut rng = Rng(seed);
        (0..count)
            .map(|_| {
                #[allow(clippy::cast_precision_loss)]
                let mut cell = || (rng.next() % cells) as f64 * 7.5 - 20.0;
                DVec3::new(cell(), cell(), cell())
            })
            .collect()
    }

    #[test]
    fn hull_of_few_points() {
        assert_eq!(hull(&[]), (0.0, vec![]));
        assert_eq!(hull(&[DVec3::new(3.0, 9.0, 4.0)]), (0.0, vec![]));
        // Two points: there and back, the height does not count.
        let (perimeter, chain) = hull(&[DVec3::ZERO, DVec3::new(3.0, 100.0, 4.0)]);
        assert!((perimeter - 10.0).abs() < 1e-12);
        assert_eq!(chain, vec![0, 1, 0]);
    }

    #[test]
    fn hull_of_coincident_and_collinear_points() {
        let same = [DVec3::new(1.0, 2.0, 3.0); 6];
        assert_eq!(hull(&same).0, 0.0);
        let line: Vec<DVec3> = (0..7)
            .map(|i| DVec3::new(f64::from(i) * 1.5, f64::from(i), 2.0))
            .collect();
        let (perimeter, chain) = hull(&line);
        assert!((perimeter - 18.0).abs() < 1e-12);
        // Only the two ends are vertices of a flat hull.
        assert_eq!(chain, vec![0, 6, 0]);
    }

    #[test]
    fn hull_bridges_a_hollow() {
        // An L: the tape goes straight across the notch (point 3).
        let points: Vec<DVec3> = [(0, 0), (4, 0), (4, 1), (1, 1), (1, 4), (0, 4)]
            .iter()
            .map(|&(x, z)| DVec3::new(f64::from(x), 50.0, f64::from(z)))
            .collect();
        let (perimeter, chain) = hull(&points);
        assert!((perimeter - (10.0 + 18.0_f64.sqrt())).abs() < 1e-12);
        assert!(!chain.contains(&3));
        assert_eq!(chain.first(), chain.last());
    }

    #[test]
    fn hull_with_a_point_that_is_not_finite_is_nan() {
        let points = [DVec3::ZERO, DVec3::X, DVec3::new(0.0, 0.0, f64::NAN)];
        let (perimeter, chain) = hull(&points);
        assert!(perimeter.is_nan());
        assert_eq!(chain, Vec::<u32>::new());
    }

    #[test]
    fn hull_tells_negative_zero_from_nothing() {
        let points = [
            DVec3::new(0.0, 0.0, 0.0),
            DVec3::new(-0.0, 0.0, 5.0),
            DVec3::new(0.0, 0.0, 10.0),
            DVec3::new(5.0, 0.0, 5.0),
        ];
        assert!((hull(&points).0 - (10.0 + 2.0 * 50.0_f64.sqrt())).abs() < 1e-12);
    }

    proptest! {
        /// The same perimeter as the hull of `mou-math`, to the bit: same
        /// method, same order of the sums. Also on degenerate sets.
        #[test]
        fn hull_agrees_with_mou_math(seed in any::<u64>(), count in 0_usize..60, cells in 1_u64..12) {
            let points = grid_points(seed, count, cells);
            let (perimeter, chain) = hull(&points);
            prop_assert_eq!(perimeter.to_bits(), reference(&points).to_bits());
            // The chain is closed and its vertices are points of the set.
            if count >= 2 {
                prop_assert_eq!(chain.first(), chain.last());
                prop_assert!(chain.iter().all(|&i| (i as usize) < count));
            }
        }

        /// The vertex that stands for a group of coincident points does not
        /// depend on what the scratch held: the result is a function of the
        /// points alone.
        #[test]
        fn hull_does_not_depend_on_the_scratch(seed in any::<u64>(), count in 2_usize..40) {
            let points = grid_points(seed, count, 4);
            let fresh = hull(&points);
            let mut order: Vec<u32> = (0..500).rev().collect();
            let mut chain = vec![7; 300];
            let perimeter = hull_perimeter(&points, 0, count, &mut order, &mut chain);
            prop_assert_eq!(perimeter.to_bits(), fresh.0.to_bits());
            prop_assert_eq!(chain, fresh.1);
        }
    }
}
