//! Fitting: from eight measurements to the morph weights (decision D18).
//!
//! **A pure function.** [`Fitter::fit`] always starts from the neutral body
//! (all weights zero) and runs a fixed number of iterations, in `f64`, with
//! no fused multiply-add and no library function whose rounding depends on
//! the platform (only `+ − × ÷ √`). The weights it returns depend on the
//! eight measurements and on nothing else: not on the fit before, not on the
//! machine. Undoing and redoing give the same body, bit for bit.
//!
//! **What is minimised.** With `m(w)` the measurements of the body with
//! weights `w` and `t` the ones asked for,
//!
//! ```text
//! F(w) = ½ Σ_k (m_k(w) − t_k)²  +  ½ μ Σ_a s_a w_a²      lo_a ≤ w_a ≤ hi_a
//! ```
//!
//! Eleven weights take part for eight measurements, so many bodies have the
//! measurements asked for. The second term (Tikhonov regularisation) picks
//! one: the body closest to the neutral one, in a metric (`s_a`, see
//! `AXIS_COST`) where the general body mass ([`TargetAxis::Weight`]) is
//! cheap and the local girth targets are dear. A large size is then a
//! heavier body all over, corrected locally, instead of a thin body with a
//! wide ring at the bust, one at the waist and one at the hips.
//!
//! The same term decides what happens at the edge of what the body can do.
//! When a measurement cannot be reached (the weight that moves it is at its
//! limit), the minimum of `F` is a compromise, and [`FitResult::residual_mm`]
//! says how far each measurement is. `μ` sets the exchange rate: with a
//! tiny `μ` the fit would reshape the whole body to gain a hundredth of a
//! millimetre on the one measurement, and the body would jump around as a
//! slider is dragged. The price of a `μ` that prevents it is a bias: a
//! reachable measurement asked to move by `d` mm ends about `μ d` short.
//! Two of the iterations therefore aim beyond the target by what is still
//! missing, never by more than [`BIAS_CAP_MM`]: reachable measurements are
//! met within hundredths of a millimetre, unreachable ones are not pushed
//! harder than that.
//!
//! **How.** Gauss-Newton (Nocedal and Wright, *Numerical Optimization*, 2nd
//! ed., chapter 10). The measurement points are exactly piecewise linear in
//! the weights, with a kink at zero on every axis (a positive weight uses the
//! `Incr` target, a negative one the `Decr` target: two different shapes).
//! Each iteration replaces every measurement by its tangent at the current
//! points (lengths and hull perimeters have closed-form derivatives, see
//! [`Measurer`]) and keeps the kinks: the model is quadratic on each orthant
//! of the weights. It is minimised inside the limits by an active-set method
//! that treats zero as one more bound, which a weight can leave on either
//! side (`minimize`); each round is a 15 × 15 symmetric positive definite
//! system factored by Cholesky by hand.
//!
//! The tangent is a good model near the current weights only. A step that
//! does not lower `F` is discarded and taken again with a proximal term that
//! shortens it (Levenberg-Marquardt damping), so `F` never increases.
//!
//! **What it does not promise.** `F` is not convex (where the two targets
//! of an axis pull a measurement opposite ways), so the weights are a local
//! minimum, the one reached downhill from the neutral body, and as a
//! function of the measurements they can jump where a weight crosses zero:
//! a few millimetres of skin for one millimetre of measurement around the
//! sizes of the table, more when the measurements asked for are far from
//! any real body (a bust smaller than the underbust).

// Index loops over several small fixed-size arrays at once are the plain way
// to write matrix code; the iterator forms clippy suggests hide the indices
// the formulas are written in.
#![allow(clippy::needless_range_loop)]

use super::asset::{BodyAsset, TargetAxis};
use super::measure::{MeasureScratch, Measurer};
use super::morph::MorphWeights;
use super::refs::MeasureKey;

const AXES: usize = TargetAxis::COUNT;
const MEASURES: usize = MeasureKey::COUNT;

/// Number of Gauss-Newton iterations of every fit. Fixed, so that the result
/// is a function of the measurements alone (decision D18). The sizes of the
/// table settle in five or six.
pub const FIT_ITERATIONS: usize = 10;

/// The iterations (counted from zero) that start by moving the aim beyond
/// the target by what is still missing, see the [module docs](self). Early
/// enough to leave the last four iterations to settle.
const BIAS_CORRECTIONS: [usize; 2] = [3, 5];

/// The aim is never farther than this from the target, mm.
pub const BIAS_CAP_MM: f64 = 2.0;

/// A measurement counts as reached when the body is within this of the
/// value asked for, mm: the tolerance of the plan on the main girths.
pub const REACHED_TOLERANCE_MM: f64 = 5.0;

/// The fit has settled when its last iteration moved no weight by more than
/// this. At 1e-5 the body moves by a few microns at most.
const CONVERGED_STEP: f64 = 1e-5;

/// Smallest and largest value of each weight, indexed by
/// [`TargetAxis::index`]. All exactly representable in `f32`.
///
/// The targets are drawn for weights in ±1; beyond, they extrapolate. The
/// limits say how far the extrapolation still gives a credible body, judged
/// on images of the smallest and the largest size:
/// - `Weight`: the target adds only 50 to 75 mm to the girths at weight 1
///   and a size 54 needs 300 mm, so it goes to 2; beyond, the flanks fold
///   (at 3 the fold is plain to see), and the local targets do the rest;
/// - `Height`: ±1 is a stature from 1.22 to 2.31 m; ±0.5 is 1.41 to 1.95 m;
/// - `ShoulderDist`: its target is weak (24 mm per unit) and a size 38
///   already needs −1.3; down to −2.5 the shoulders stay credible;
/// - `NeckHeight`, `NapeToWaist`, `UpperLegHeight`, `LowerLegHeight`: not
///   used. They change the stature by lengthening one segment of the body,
///   which none of the eight measurements asks for: stature comes from the
///   general scale (`Height`), and the rise from `WaistToHip`. Left free,
///   they let the fit fatten the body through `Height` and shorten neck and
///   legs to give the stature back;
/// - the others: ±1.5.
pub const WEIGHT_LIMITS: [[f32; 2]; AXES] = limits();

const fn limits() -> [[f32; 2]; AXES] {
    let mut limits = [[-1.5, 1.5]; AXES];
    limits[TargetAxis::Weight.index()] = [-1.5, 2.0];
    limits[TargetAxis::Height.index()] = [-0.5, 0.5];
    limits[TargetAxis::ShoulderDist.index()] = [-2.5, 1.5];
    limits[TargetAxis::NeckHeight.index()] = [0.0, 0.0];
    limits[TargetAxis::NapeToWaist.index()] = [0.0, 0.0];
    limits[TargetAxis::UpperLegHeight.index()] = [0.0, 0.0];
    limits[TargetAxis::LowerLegHeight.index()] = [0.0, 0.0];
    limits
}

/// Scale `μ` of the regularisation: the weight of one mm² of "movement of
/// the measurements" (see [`AXIS_COST`]) against one mm² of distance from
/// the target. See the [module docs](self) for what it trades. Measured on
/// sweeps of every measurement around every size: at 1e-4 the body jumps by
/// centimetres near the limits of the weights, at 1e-2 it does not, and at
/// 3e-2 the measurements that can be reached are visibly fewer.
const REGULARIZATION: f64 = 1e-2;

/// Relative cost `ρ` of each axis, indexed by [`TargetAxis::index`].
///
/// The cost of a weight is `μ s_a w_a²` with `s_a = ρ_a e_a²`, where `e_a`
/// is how many mm the axis moves the eight measurements per unit of weight
/// (the norm of its column of the Jacobian on the neutral body), taken on
/// the side of zero the weight is on. So `ρ = 1` charges an axis the square
/// of the mm it moves, whatever the scale its target was drawn at and
/// whichever of its two targets is in use: without this an axis with a weak
/// target (the shoulder width: 24 mm per unit) would look dear and the fit
/// would scrape those millimetres from every other axis, and the cost
/// would jump where a weight changes side.
const AXIS_COST: [f64; AXES] = costs();

const fn costs() -> [f64; AXES] {
    // Local girths, breast volume, shoulder width, arm lengths, waist to
    // hip, and the general scale of the body (stature).
    let mut costs = [1.0; AXES];
    // The general body mass is the cheap way to a larger size.
    costs[TargetAxis::Weight.index()] = 0.25;
    costs
}

/// Added to every `ρ_a e_a²`, mm²: keeps the system positive definite for
/// an axis that moves no measurement (it then stays at zero).
const SCALE_FLOOR_MM2: f64 = 1e-6;

/// Damping `δ` of the step (a proximal term `½ δ Σ s_a (w_a − w⁰_a)²`, the
/// Levenberg-Marquardt damping in the metric of the regularisation), as a
/// multiple of `μ`: zero as long as every step lowers the objective; after
/// one that does not it starts from `DAMPING_START` and is multiplied by
/// `DAMPING_FACTOR` at every further failure, and divided by it at every
/// success until it is back to zero.
const DAMPING_START: f64 = 3.0;
const DAMPING_FACTOR: f64 = 4.0;

/// Most rounds of the active-set method inside one iteration. Each costs a
/// 15 × 15 factorisation; the first iteration, which starts with every
/// weight at zero, needs about one per weight, the others a few.
const ACTIVE_SET_ROUNDS: usize = 64;

/// A bound is released only if the objective decreases, per unit of scaled
/// weight, by more than this many mm: below, it is rounding noise.
const RELEASE_GAIN_MM: f64 = 1e-9;

/// The metric of the regularisation: `s_a = ρ_a e_a²` for each axis and
/// each side of zero, see [`AXIS_COST`].
#[derive(Debug, Clone, Copy)]
struct Scale {
    down: [f64; AXES],
    up: [f64; AXES],
}

impl Scale {
    /// The scale of `axis` on the side of the weight `w`.
    fn of(&self, axis: usize, w: f64) -> f64 {
        if w < 0.0 {
            self.down[axis]
        } else {
            self.up[axis]
        }
    }

    /// The scale of the damping, which must not depend on the side: the
    /// mean of the two.
    fn mean(&self, axis: usize) -> f64 {
        f64::midpoint(self.down[axis], self.up[axis])
    }
}

/// What a fit achieved.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FitResult {
    /// The measurements of the body with the weights returned, mm, indexed
    /// by [`MeasureKey::index`].
    pub achieved_mm: [f64; MEASURES],
    /// `achieved_mm − target_mm`: how far each measurement is from the one
    /// asked for. Beyond [`REACHED_TOLERANCE_MM`] the body cannot have that
    /// measurement together with the others. NaN where the target or the
    /// measurement is not a number.
    pub residual_mm: [f64; MEASURES],
    /// Whether the iterations settled: the weights are a minimum of the
    /// objective (which may still be a compromise, see `residual_mm`), not
    /// a point on the way to it.
    pub converged: bool,
}

/// The measurements linearised around one set of weights.
///
/// The measurement points are *exactly* piecewise linear in the weights
/// (one slope per side of zero), so the only approximation is replacing
/// each measurement by its tangent at the points:
///
/// ```text
/// m(w) ≈ m(w⁰) + Σ_a [φ_a(w_a) − φ_a(w⁰_a)],   φ_a(x) = up_a · x  (x ≥ 0),  down_a · x  (x ≤ 0)
/// ```
#[derive(Debug, Clone, Copy)]
struct Model {
    /// `w⁰`.
    origin: [f64; AXES],
    /// `m(w⁰) − t`, with `t` where the iteration aims (set anew by each
    /// iteration); zero for a measurement that takes no part.
    residual: [f64; MEASURES],
    /// Derivative of the measurements with respect to each weight on its
    /// positive side (the effect of the `Incr` target)…
    up: [[f64; MEASURES]; AXES],
    /// …and on its negative side (minus the effect of the `Decr` target,
    /// which grows as the weight decreases).
    down: [[f64; MEASURES]; AXES],
    /// The objective `F` at `w⁰`, for the same `t`.
    objective: f64,
}

impl Model {
    /// `φ_a(x)`, see [`Model`].
    fn effect(&self, axis: usize, x: f64) -> [f64; MEASURES] {
        let column = if x >= 0.0 {
            &self.up[axis]
        } else {
            &self.down[axis]
        };
        column.map(|c| c * x)
    }

    /// The linearised `m(w) − t`.
    fn residual_at(&self, weights: &[f64; AXES]) -> [f64; MEASURES] {
        let mut residual = self.residual;
        for axis in 0..AXES {
            let (now, before) = (
                self.effect(axis, weights[axis]),
                self.effect(axis, self.origin[axis]),
            );
            for k in 0..MEASURES {
                residual[k] += now[k] - before[k];
            }
        }
        residual
    }
}

/// Fits the morph weights of a body to measurements. See the
/// [module docs](self).
#[derive(Debug, Clone)]
pub struct Fitter {
    measurer: Measurer,
    scratch: MeasureScratch,
    /// The metric of the regularisation and of the damping, see [`Scale`].
    scale: Scale,
}

impl Fitter {
    /// Prepares the fitting of `asset`. Allocates; see [`Measurer::new`].
    pub fn new(asset: &BodyAsset) -> Self {
        let measurer = Measurer::new(asset);
        let mut scratch = MeasureScratch::new();
        // Also sizes the scratch, so that the first fit allocates nothing.
        measurer.place(&[0.0; AXES], &mut scratch);
        measurer.values(&mut scratch, true);
        let mut scale = Scale {
            down: [SCALE_FLOOR_MM2; AXES],
            up: [SCALE_FLOOR_MM2; AXES],
        };
        for axis in 0..AXES {
            let effect_sq = |slot: usize| -> f64 {
                let column = measurer.column(slot, &scratch);
                column.iter().filter(|d| d.is_finite()).map(|d| d * d).sum()
            };
            scale.down[axis] += AXIS_COST[axis] * effect_sq(2 * axis);
            scale.up[axis] += AXIS_COST[axis] * effect_sq(2 * axis + 1);
        }
        Self {
            measurer,
            scratch,
            scale,
        }
    }

    /// The measurer of the body.
    pub fn measurer(&self) -> &Measurer {
        &self.measurer
    }

    /// The measurements of the body with weights `w`, mm; see
    /// [`Measurer::measure`].
    pub fn measure(&mut self, w: &MorphWeights) -> [f64; MEASURES] {
        self.measurer.measure(w, &mut self.scratch)
    }

    /// Writes into `out` the weights of the body whose measurements are
    /// closest to `target_mm` (mm, indexed by [`MeasureKey::index`]), every
    /// weight inside [`WEIGHT_LIMITS`].
    ///
    /// A pure function of `target_mm`: see the [module docs](self). A target
    /// that is not finite is ignored (the body keeps whatever that
    /// measurement comes out to be). Allocates nothing if `out` has room for
    /// [`TargetAxis::COUNT`] weights.
    pub fn fit(&mut self, target_mm: &[f64; MEASURES], out: &mut MorphWeights) -> FitResult {
        let mut weights = [0.0; AXES];
        let mut values = self.evaluate(&weights);
        let mut model = self.model(target_mm, &weights, &values);
        let mut damping = 0.0;
        let mut last_step = f64::INFINITY;
        // Where the iterations aim: at the target, then a little beyond.
        let mut aim = *target_mm;
        for iteration in 0..FIT_ITERATIONS {
            if BIAS_CORRECTIONS.contains(&iteration) {
                for k in 0..MEASURES {
                    let missing = target_mm[k] - values[k];
                    if missing.is_finite() {
                        let beyond = aim[k] - target_mm[k] + missing;
                        aim[k] = target_mm[k] + beyond.clamp(-BIAS_CAP_MM, BIAS_CAP_MM);
                    }
                }
            }
            model.residual = residual(&aim, &values);
            model.objective = self.objective(&aim, &weights, &values);
            let Some(trial) = minimize(&model, &self.scale, damping * REGULARIZATION) else {
                // Only if a measurement point is not finite: nothing to do.
                break;
            };
            last_step = 0.0;
            for axis in 0..AXES {
                last_step = last_step.max((trial[axis] - weights[axis]).abs());
            }
            let trial_values = self.evaluate(&trial);
            if self.objective(&aim, &trial, &trial_values) <= model.objective {
                weights = trial;
                values = trial_values;
                model = self.model(target_mm, &weights, &values);
                damping = if damping > DAMPING_START {
                    damping / DAMPING_FACTOR
                } else {
                    0.0
                };
            } else {
                // The tangent promised a descent the body did not deliver:
                // the same step again, shorter.
                damping = (damping * DAMPING_FACTOR).max(DAMPING_START);
            }
        }
        out.0.clear();
        // The weights are inside limits that `f32` represents exactly, so
        // rounding keeps them inside.
        #[allow(clippy::cast_possible_truncation)]
        out.0.extend(weights.iter().map(|&w| w as f32));
        // Measured with the rounded weights: these are the ones of the body.
        let achieved_mm = self.measurer.measure(out, &mut self.scratch);
        let mut residual_mm = [0.0; MEASURES];
        for ((residual, achieved), target) in residual_mm.iter_mut().zip(achieved_mm).zip(target_mm)
        {
            *residual = achieved - target;
        }
        FitResult {
            achieved_mm,
            residual_mm,
            converged: last_step <= CONVERGED_STEP,
        }
    }

    /// The measurements at `weights`; leaves in the scratch what
    /// [`Fitter::model`] needs to differentiate them there.
    fn evaluate(&mut self, weights: &[f64; AXES]) -> [f64; MEASURES] {
        self.measurer.place(weights, &mut self.scratch);
        self.measurer.values(&mut self.scratch, true)
    }

    /// `F` at `weights`, where the measurements are `values`.
    fn objective(
        &self,
        target_mm: &[f64; MEASURES],
        weights: &[f64; AXES],
        values: &[f64; MEASURES],
    ) -> f64 {
        let data: f64 = residual(target_mm, values).iter().map(|r| r * r).sum();
        let regularization: f64 = weights
            .iter()
            .enumerate()
            .map(|(axis, w)| self.scale.of(axis, *w) * w * w)
            .sum();
        0.5 * data + 0.5 * REGULARIZATION * regularization
    }

    /// The model around `weights`. `values` and the scratch must come from
    /// [`Fitter::evaluate`] at the same weights.
    fn model(
        &self,
        target_mm: &[f64; MEASURES],
        weights: &[f64; AXES],
        values: &[f64; MEASURES],
    ) -> Model {
        // The derivative along a target, without the measurements that take
        // no part.
        let column = |slot: usize, sign: f64| {
            let mut column = self.measurer.column(slot, &self.scratch);
            for k in 0..MEASURES {
                let takes_part = (values[k] - target_mm[k]).is_finite();
                column[k] = if takes_part { sign * column[k] } else { 0.0 };
            }
            column
        };
        let mut up = [[0.0; MEASURES]; AXES];
        let mut down = [[0.0; MEASURES]; AXES];
        for axis in 0..AXES {
            up[axis] = column(2 * axis + 1, 1.0);
            down[axis] = column(2 * axis, -1.0);
        }
        Model {
            origin: *weights,
            residual: residual(target_mm, values),
            up,
            down,
            objective: self.objective(target_mm, weights, values),
        }
    }
}

/// `values − target`, with zero where either is not a number: such a
/// measurement takes no part in the fit.
fn residual(target_mm: &[f64; MEASURES], values: &[f64; MEASURES]) -> [f64; MEASURES] {
    let mut residual = [0.0; MEASURES];
    for k in 0..MEASURES {
        let r = values[k] - target_mm[k];
        if r.is_finite() {
            residual[k] = r;
        }
    }
    residual
}

fn dot(a: &[f64; MEASURES], b: &[f64; MEASURES]) -> f64 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

/// Where a weight stands during [`minimize`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Side {
    /// At zero, held there: on neither side.
    Zero,
    /// Negative side: between its lower limit and zero.
    Down,
    /// Positive side: between zero and its upper limit.
    Up,
}

/// Minimises over the weights, inside their limits, the model objective
///
/// ```text
/// Q(w) = ½ |m̃(w) − t|² + ½ μ Σ_a s_a w_a² + ½ δ Σ_a s_a (w_a − w⁰_a)²
/// ```
///
/// where `m̃` is the linearisation of [`Model`], starting from `w⁰`.
///
/// `Q` is quadratic on each orthant (a choice of side for every weight) and
/// continuous across them. The method is the primal active-set method for
/// convex quadratic programs (Nocedal and Wright, *Numerical Optimization*,
/// algorithm 16.3) with zero treated as one more bound, which a weight may
/// leave on either side:
///
/// 1. with some weights held on a bound (a limit, or zero), solve for the
///    others: the minimum of a quadratic, one Cholesky factorisation;
/// 2. go towards it until the first free weight meets a bound; if one does,
///    hold it there and go back to 1;
/// 3. otherwise the point is the minimum over the weights that are free:
///    release the held weight along which `Q` decreases fastest (for one
///    held at zero: on the side where it decreases) and go back to 1; if
///    there is none, the point is a minimum of `Q`: done.
///
/// `Q` never increases, and decreases whenever the point moves: a set of
/// held weights is never visited twice, and the method ends. With kinks
/// where the two slopes of an axis pull opposite ways `Q` is not convex and
/// the minimum found is a local one: the one reached from `w⁰` downhill.
///
/// `None` if the system is not positive definite, which the regularisation
/// excludes unless a number is not finite.
fn minimize(model: &Model, scale: &Scale, damping: f64) -> Option<[f64; AXES]> {
    let mut state = ActiveSet::start(model, scale, damping);
    // Whether the point is the minimum over the free weights.
    let mut at_minimum = false;
    for _ in 0..ACTIVE_SET_ROUNDS {
        let residual = model.residual_at(&state.weights);
        if at_minimum && !state.release(&residual) {
            break;
        }
        let direction = state.direction(&residual)?;
        at_minimum = state.advance(&direction);
    }
    Some(state.weights)
}

/// The state of [`minimize`]: the point, and which weights are held where.
struct ActiveSet<'a> {
    model: &'a Model,
    scale: &'a Scale,
    damping: f64,
    limits: [[f64; 2]; AXES],
    weights: [f64; AXES],
    side: [Side; AXES],
    /// Held on a bound of its side (for [`Side::Zero`]: always).
    held: [bool; AXES],
}

impl<'a> ActiveSet<'a> {
    /// At `w⁰`: the weights that are not zero are free on their side, the
    /// others are held at zero until step 3 releases them.
    fn start(model: &'a Model, scale: &'a Scale, damping: f64) -> Self {
        let weights = model.origin;
        let mut side = [Side::Zero; AXES];
        let mut held = [true; AXES];
        for axis in 0..AXES {
            if weights[axis] > 0.0 {
                (side[axis], held[axis]) = (Side::Up, false);
            } else if weights[axis] < 0.0 {
                (side[axis], held[axis]) = (Side::Down, false);
            }
        }
        Self {
            model,
            scale,
            damping,
            limits: WEIGHT_LIMITS.map(|limits| limits.map(f64::from)),
            weights,
            side,
            held,
        }
    }

    /// Slope of the measurements along a weight on a side.
    fn column(&self, axis: usize, side: Side) -> &[f64; MEASURES] {
        match side {
            Side::Up => &self.model.up[axis],
            Side::Down => &self.model.down[axis],
            Side::Zero => &[0.0; MEASURES],
        }
    }

    /// Scale of the regularisation of a weight on a side.
    fn scale_on(&self, axis: usize, side: Side) -> f64 {
        match side {
            Side::Down => self.scale.down[axis],
            _ => self.scale.up[axis],
        }
    }

    /// Slope of `Q` along a weight on a side, at the point, where the
    /// linearised `m − t` is `residual`.
    fn slope(&self, axis: usize, side: Side, residual: &[f64; MEASURES]) -> f64 {
        let weight = self.weights[axis];
        dot(self.column(axis, side), residual)
            + REGULARIZATION * self.scale_on(axis, side) * weight
            + self.damping * self.scale.mean(axis) * (weight - self.model.origin[axis])
    }

    /// Step 3: releases the held weight whose release lowers `Q` fastest
    /// (per unit of the scaled weight `√s_a · w_a`, so that the choice does
    /// not depend on the scale the targets were drawn at). `false` if `Q`
    /// decreases along none: the point is a minimum.
    fn release(&mut self, residual: &[f64; MEASURES]) -> bool {
        let mut best: Option<(usize, Side, f64)> = None;
        for axis in 0..AXES {
            if !self.held[axis] {
                continue;
            }
            let [low, high] = self.limits[axis];
            // How fast `Q` decreases leaving the bound on a side.
            let gain = |side: Side, direction: f64| {
                -direction * self.slope(axis, side, residual) / self.scale_on(axis, side).sqrt()
            };
            let (to, gain) = if self.weights[axis] > 0.0 {
                // On its upper limit: it can only come down.
                (Side::Up, gain(Side::Up, -1.0))
            } else if self.weights[axis] < 0.0 {
                (Side::Down, gain(Side::Down, 1.0))
            } else {
                // At zero: up or down, the steeper of the two.
                let up = if high > 0.0 { gain(Side::Up, 1.0) } else { 0.0 };
                let down = if low < 0.0 {
                    gain(Side::Down, -1.0)
                } else {
                    0.0
                };
                if up >= down {
                    (Side::Up, up)
                } else {
                    (Side::Down, down)
                }
            };
            if gain > RELEASE_GAIN_MM && best.is_none_or(|(_, _, most)| gain > most) {
                best = Some((axis, to, gain));
            }
        }
        let Some((axis, to, _)) = best else {
            return false;
        };
        (self.side[axis], self.held[axis]) = (to, false);
        true
    }

    /// Step 1: the step to the minimum of `Q` over the free weights, the
    /// held ones standing still. `None` if the system is not positive
    /// definite.
    fn direction(&self, residual: &[f64; MEASURES]) -> Option<[f64; AXES]> {
        let mut matrix = [[0.0; AXES]; AXES];
        let mut direction = [0.0; AXES];
        for a in 0..AXES {
            if self.held[a] {
                matrix[a][a] = 1.0;
                continue;
            }
            let side = self.side[a];
            direction[a] = -self.slope(a, side, residual);
            for b in 0..=a {
                if !self.held[b] {
                    matrix[a][b] = dot(self.column(a, side), self.column(b, self.side[b]));
                }
            }
            matrix[a][a] +=
                REGULARIZATION * self.scale_on(a, side) + self.damping * self.scale.mean(a);
        }
        solve_spd(&mut matrix, &mut direction).then_some(direction)
    }

    /// Step 2: moves along `direction` as far as the first bound a free
    /// weight meets, and holds that weight there. `true` if none is met:
    /// the point is then the minimum over the free weights.
    fn advance(&mut self, direction: &[f64; AXES]) -> bool {
        let mut fraction = 1.0;
        let mut blocking = None;
        for axis in 0..AXES {
            if self.held[axis] {
                continue;
            }
            let [low, high] = match self.side[axis] {
                Side::Up => [0.0, self.limits[axis][1]],
                _ => [self.limits[axis][0], 0.0],
            };
            let bound = if direction[axis] > 0.0 {
                high
            } else if direction[axis] < 0.0 {
                low
            } else {
                continue;
            };
            let room = (bound - self.weights[axis]) / direction[axis];
            // Strict: among weights that meet a bound together, the first.
            if room < fraction {
                fraction = room.max(0.0);
                blocking = Some((axis, bound));
            }
        }
        for axis in 0..AXES {
            if !self.held[axis] {
                self.weights[axis] += fraction * direction[axis];
            }
        }
        let Some((axis, bound)) = blocking else {
            return true;
        };
        // Exactly on the bound, whatever the rounding of the fraction.
        self.weights[axis] = bound;
        self.held[axis] = true;
        if bound == 0.0 {
            self.side[axis] = Side::Zero;
        }
        false
    }
}

/// Solves `A x = b` for a symmetric positive definite `A` by Cholesky
/// factorisation, `A = L Lᵀ`, then two triangular solves. Only the lower
/// triangle of `a` is read; `a` is overwritten with `L` and `b` with `x`.
///
/// `false`, with `a` and `b` unusable, if a pivot is not positive (the
/// matrix is not positive definite, or holds a NaN).
fn solve_spd(a: &mut [[f64; AXES]; AXES], b: &mut [f64; AXES]) -> bool {
    for j in 0..AXES {
        let mut pivot = a[j][j];
        for k in 0..j {
            pivot -= a[j][k] * a[j][k];
        }
        // Written so that a NaN fails too.
        if pivot.is_nan() || pivot <= 0.0 {
            return false;
        }
        let pivot = pivot.sqrt();
        a[j][j] = pivot;
        for i in j + 1..AXES {
            let mut sum = a[i][j];
            for k in 0..j {
                sum -= a[i][k] * a[j][k];
            }
            a[i][j] = sum / pivot;
        }
    }
    // L y = b, then Lᵀ x = y.
    for i in 0..AXES {
        let mut sum = b[i];
        for k in 0..i {
            sum -= a[i][k] * b[k];
        }
        b[i] = sum / a[i][i];
    }
    for i in (0..AXES).rev() {
        let mut sum = b[i];
        for k in i + 1..AXES {
            sum -= a[k][i] * b[k];
        }
        b[i] = sum / a[i][i];
    }
    true
}

/// How far beyond any body [`reachable_ranges`] asks each measurement to
/// go, mm: far enough that the fit pushes it as far as the weights allow.
const RANGE_PULL_MM: f64 = 1e4;

/// For each measurement, the smallest and the largest value it takes on any
/// body the weights allow, in mm, indexed by [`MeasureKey::index`].
///
/// Found with the fitting itself: one measurement is asked to be absurdly
/// small (or large) and the other seven are left free, so the fit moves
/// every weight as far as it helps.
///
/// **These are outer bounds, not a promise.** A value outside can never be
/// reached; a value inside is reached by *some* body, usually not by the
/// one whose other seven measurements are the ones wanted (the extremes
/// need every weight at its limit, and are not credible bodies). Whether a
/// given set of eight is reached is told only by [`FitResult::residual_mm`].
///
/// A measurement the body does not define gives `(NaN, NaN)`.
///
/// Cost: sixteen fits. For tests and tools, not for the frame.
pub fn reachable_ranges(asset: &BodyAsset) -> [(f64, f64); MEASURES] {
    let mut fitter = Fitter::new(asset);
    let neutral = fitter.measure(&MorphWeights::zero());
    let mut weights = MorphWeights::zero();
    let mut extreme = |k: usize, pull: f64| {
        let mut target = [f64::NAN; MEASURES];
        target[k] = neutral[k] + pull;
        fitter.fit(&target, &mut weights).achieved_mm[k]
    };
    let mut ranges = [(f64::NAN, f64::NAN); MEASURES];
    for (k, range) in ranges.iter_mut().enumerate() {
        if neutral[k].is_finite() {
            *range = (extreme(k, -RANGE_PULL_MM), extreme(k, RANGE_PULL_MM));
        }
    }
    ranges
}
