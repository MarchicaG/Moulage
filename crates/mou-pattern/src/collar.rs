//! The collar of a shirt, stand and fall (M10-T2, `docs/plans/M10-colletto.md`
//! §2).
//!
//! [`collar`] draws the two pieces from one thing: the straight strip
//! [`waistband`](crate::band::waistband) cuts for the neckline
//! ([`CollarInput::band`]). Its length and its notches are the neckline's, so
//! stand and neckline are one number, not two that agree. The strip has to
//! start at the centre front and to have the centre back in its middle, with
//! every notch at the same distance from both ends: the pieces are **halves**,
//! cut with the centre back on the fold.
//!
//! Lengths are mm. `N` is the neckline from centre front to centre front, `l`
//! what the front laps beyond the centre at each end ([`BandPiece::lap_mm`]; 0
//! where the collar ends flush with the centre, and then what the strip has
//! beyond one end is not read), `S = N + 2 l`.
//!
//! # The stand
//!
//! A mandarin collar as high as [`STAND_MM`]. The edge sewn to the neckline is
//! straight at the back and, for the last `A =` [`FRONT_ARC_MM`] at the front,
//! an arc that rises by `c =` [`STAND_RISE_MM`] towards the front end. An arc
//! of length `A` and radius `R` rises by `R (1 − cos(A / R))`; with `t = A / R`
//! the turn, `(1 − cos t) / t = c / A` ([`turn_of`]). The upper edge is the
//! parallel at `h =` [`STAND_MM`] on the side of the centre of the arc, of
//! radius `R − h`: shorter by `2 A h / R` (15 mm) than the lower one, and that
//! is what makes the stand lean in to the neck. The front ends are square to
//! the sewn edge, their upper corner rounded.
//!
//! `A` and `R` do not depend on the size, and the pieces are placed by their
//! front end: from there on, for `A` mm, the stands of all the sizes are the
//! same points to the bit, and only the straight part grows.
//!
//! The corner is rounded by a circle of radius `r` that touches the end and the
//! upper edge from inside. Seen from the centre of the arcs, it touches the
//! upper edge `asin(r / (R − h + r))` before the end. The collar is sewn from
//! centre to centre, so the circle has to stay beyond the centre, where the
//! angle is `l / R`: with a lap of 12.2 mm or more `r` is
//! [`STAND_CORNER_MM`], with less it is less, and a flush collar has a square
//! corner.
//!
//! # The fall
//!
//! It is sewn to the upper edge of the stand from centre front to centre
//! front: `U` mm ([`CollarPiece::top_mm`]), measured on the polyline. Its neck
//! edge is straight where the stand is and an arc as long as the stand's
//! upper one, `a = (A − l)(R − h) / R`, where the stand curves. The arc goes the
//! **other way**: it drops by [`FALL_DROP_MM`] towards the front. So the outer
//! edge is longer than the neck edge, and the fall can turn over the stand and
//! spread.
//!
//! The front edge goes from the centre to the point, [`POINT_MM`] long, and
//! the point is [`POINT_OUT_MM`] farther forward **on the table**, where the
//! centre back is upright, and not from the square of the neck edge: that one
//! leans 23° forward at the front, and 15 mm more would send the two points
//! across each other under the chin. Measured from that square the front edge
//! leans back by 11°, which is how far the points spread.
//!
//! The outer edge is parallel to the neck edge at the back, at
//! [`CollarInput::fall_mm`]; from where the arc starts it goes to the point on
//! a parabola with the same tangent there.
//!
//! # Notches
//!
//! Those of the strip, at the same distance from the front end along the sewn
//! edge of the stand. On the upper edge the same notches are straight above,
//! along the radius: the stand is not twisted between its two seams. On the
//! neck edge of the fall they are as far from the centre front as on the upper
//! edge of the stand.
//!
//! # Cost
//!
//! The pieces have about 150 points and the check that they are simple
//! polygons looks at every pair of segments. Nothing is allocated once
//! [`CollarPiece`] has grown; the same input gives the same bytes.

use std::f64::consts::FRAC_PI_2;
use std::ops::Range;

use glam::DVec2;

use crate::band::{BandMark, BandPiece};
use crate::outline::{Contact, GRAIN_INSET_MM, PatternEdge, PatternPiece};
use crate::piece::{NO_ARC, NO_CURVE, RimKind};
use crate::pocket::{is_simple, small};
use crate::sheet::CentreSide;

/// Height of the finished stand, mm.
pub const STAND_MM: f64 = 30.0;

/// How much the sewn edge of the stand rises at its front end, mm.
pub const STAND_RISE_MM: f64 = 15.0;

/// How long the curved part of the sewn edge is at each front end, mm.
pub const FRONT_ARC_MM: f64 = 120.0;

/// Radius of the upper corner of the front end of the stand, mm; less with a
/// short lap. See "The stand" in the [module docs](self).
pub const STAND_CORNER_MM: f64 = 12.0;

/// How much the neck edge of the fall drops at the front, mm.
pub const FALL_DROP_MM: f64 = 20.0;

/// How high the fall may be at the centre back, mm: never less than 10 mm more
/// than the stand, whose seam it covers.
pub const FALL_MIN_MM: f64 = 40.0;
/// See [`FALL_MIN_MM`].
pub const FALL_MAX_MM: f64 = 60.0;

/// Length of the front edge of the fall, from the centre to the point, mm.
pub const POINT_MM: f64 = 70.0;

/// How much farther forward than the centre the point is, on the table, mm.
pub const POINT_OUT_MM: f64 = 15.0;

/// The least straight part of half a sewn edge, mm: a neckline that leaves
/// less is too short for a collar.
pub const BACK_MIN_MM: f64 = 20.0;

/// How far beyond the centre the buttonhole starts, mm, as those of the front.
pub const COLLAR_HOLE_PAST_MM: f64 = 3.0;

/// How much longer than the button its hole is, mm, as those of the front.
pub const COLLAR_HOLE_EASE_MM: f64 = 3.0;

/// The widest button of the stand, mm: 5 mm of the stand show above it and
/// below it.
pub const COLLAR_BUTTON_MAX_MM: f64 = STAND_MM - 10.0;

/// Two notches of the strip at the same distance from its two ends to within
/// this, mm, are a pair.
pub const COLLAR_PAIR_TOL_MM: f64 = 0.01;

/// The longest chord of an arc, mm. On the tightest long arc (the neck edge of
/// the fall, radius 174 or more) an arc of 120 mm loses `120 · 2² / (24 · 174²)`,
/// 0.0007 mm.
const CHORD_MM: f64 = 2.0;

/// The same on the rounded corner, mm: 0.01 mm off the circle.
const CORNER_CHORD_MM: f64 = 1.0;

/// A corner rounded by less than this is left square, mm.
const CORNER_LEAST_MM: f64 = 1.0;

/// Steps of Newton in [`turn_of`]: from its start the third is within 10⁻¹⁵.
const NEWTON_STEPS: u32 = 5;

/// What [`collar`] reads.
#[derive(Debug, Clone, Copy)]
pub struct CollarInput<'a> {
    /// The straight strip of the neckline
    /// ([`waistband`](crate::band::waistband)), in one part, from the opening
    /// at the centre front all round. Its height is not read.
    pub band: &'a BandPiece,
    /// Height of the finished fall at the centre back, mm: from
    /// [`FALL_MIN_MM`] to [`FALL_MAX_MM`].
    pub fall_mm: f64,
    /// Width of the button of the stand, mm: at most [`COLLAR_BUTTON_MAX_MM`],
    /// and half of it at most the lap. `None` for no button.
    pub button_mm: Option<f64>,
}

/// One of the two pieces of a collar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CollarPart {
    /// What stands round the neck.
    Stand,
    /// What turns down over it.
    Fall,
}

/// Why there is no collar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum CollarError {
    /// The height or the button is out of range, or the strip is not one part
    /// that starts at an opening and goes past it at both ends or at none.
    #[error("the height, the button or the strip of the collar is not one it can have")]
    Spec,
    /// Less than [`BACK_MIN_MM`] of half the sewn edge would be straight.
    #[error("the neckline is too short for a collar")]
    Short,
    /// The two halves of the neckline are not alike, or its middle is not the
    /// centre back; or a piece is not a simple polygon.
    #[error("the collar cannot be cut for this neckline")]
    Shape,
}

/// A notch of a piece of the collar.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CollarNotch {
    /// The edge of the outline it is on: 0, or 2 on the upper edge of the
    /// stand.
    pub edge: u32,
    /// From the first point of that edge, mm.
    pub at_mm: f64,
    /// [`BandMark::Centre`] or [`BandMark::Seam`].
    pub mark: BandMark,
    /// It is an end of the edge: the pieces meet there, but there is no notch
    /// to draw.
    pub corner: bool,
}

/// A straight line across the fall, from its neck edge to its outer one: what a
/// worn collar is laid from ([`CollarPiece::ruling`]).
///
/// The points are in a frame of the whole fall: `x` to the right from the point
/// of its left end, `y` up from the straight part of its neck edge.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct CollarRuling {
    pub neck: DVec2,
    pub outer: DVec2,
    /// How far from the nearer centre front the neckline under it is, mm along
    /// the neckline: the two seams of the stand meet along its radius.
    pub sewn_mm: f64,
    /// How far each end is from the straight front edge of its half, mm.
    pub from_front_mm: [f64; 2],
}

/// The two pieces of a collar. See the [module docs](self).
///
/// Reused from one call of [`collar`] to the next.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CollarPiece {
    /// Length of the neckline, mm: [`BandPiece::ring_mm`].
    pub ring_mm: f64,
    /// What the stand has beyond the centre at each front end, mm.
    pub lap_mm: f64,
    /// [`CollarInput::fall_mm`].
    pub fall_mm: f64,
    stand: PatternPiece,
    fall: PatternPiece,
    notches: Vec<CollarNotch>,
    /// The first `on_stand` notches are those of the stand.
    on_stand: usize,
    hole: Option<[DVec2; 2]>,
    button: Option<DVec2>,
}

/// Writes into `out` the collar `i`. See the [module docs](self).
///
/// Never panics. The same input gives the same bytes, whatever `out` held
/// before. Does not allocate once `out` has grown.
///
/// # Errors
///
/// [`CollarError`]: there is no collar, and `out` is left empty.
pub fn collar(i: &CollarInput<'_>, out: &mut CollarPiece) -> Result<(), CollarError> {
    let _span = tracing::trace_span!("collar").entered();
    out.clear();
    let done = out.fill(i);
    if done.is_err() {
        out.clear();
    }
    done
}

impl CollarPiece {
    /// No collar.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Empties everything, keeping the buffers.
    pub fn clear(&mut self) {
        self.ring_mm = 0.0;
        self.lap_mm = 0.0;
        self.fall_mm = 0.0;
        self.stand.clear();
        self.fall.clear();
        self.notches.clear();
        self.on_stand = 0;
        self.hole = None;
        self.button = None;
    }

    /// Writes the seam line of half of `part` into `out`, a [`PatternPiece`]
    /// like those of the garment, without its margins; empty if there is no
    /// collar.
    ///
    /// The sewn edge is at the bottom, the front end on the left, the centre
    /// back upright on the right. Edge 0 is the sewn one, from the front end
    /// to the centre back; 1 the centre back, on the fold; 2 the upper edge, as
    /// far as the centre front for the stand and the point for the fall; 3 the
    /// front end.
    pub fn outline(&self, part: CollarPart, out: &mut PatternPiece) {
        let from = self.piece(part);
        out.clear();
        out.points.extend_from_slice(&from.points);
        out.rim_at.extend_from_slice(&from.rim_at);
        out.edges.extend_from_slice(&from.edges);
        out.bbox = from.bbox;
        out.grain = from.grain;
        out.label_at = from.label_at;
        out.label_room_mm = from.label_room_mm;
        out.contact = from.contact;
    }

    /// The notches of `part`, edge after edge and from the front end to the
    /// centre back on each. See "Notches" in the [module docs](self).
    #[must_use]
    pub fn notches(&self, part: CollarPart) -> &[CollarNotch] {
        let (first, rest) = self.notches.split_at(self.on_stand);
        match part {
            CollarPart::Stand => first,
            CollarPart::Fall => rest,
        }
    }

    /// Length of the upper edge of the whole stand between the two centre
    /// fronts, mm: that of the neck edge of the whole fall.
    #[must_use]
    pub fn top_mm(&self) -> f64 {
        self.stand.edges.get(2).map_or(0.0, |e| 2.0 * e.len_mm)
    }

    /// The buttonhole on the stand, from its end towards the back to the one
    /// beyond the centre front, in the frame of [`CollarPiece::outline`]. The
    /// half drawn there, right side up, is the one on the wearer's left, where
    /// the button is: the buttonhole goes on the other end, its mirror image
    /// about the fold.
    #[must_use]
    pub fn hole(&self) -> Option<[DVec2; 2]> {
        self.hole
    }

    /// The middle of the button, on the centre front of the wearer's left, in
    /// the frame of [`CollarPiece::outline`].
    #[must_use]
    pub fn button(&self) -> Option<DVec2> {
        self.button
    }

    /// How deep the fall is `along_mm` from one of the centre fronts along the
    /// neck edge of the whole fall, mm: [`POINT_MM`] at the centre front,
    /// [`CollarPiece::fall_mm`] at the back.
    ///
    /// It is measured on straight lines from the neck edge to the outer one
    /// that turn from the front edge to the square of the neck edge at the
    /// back, each at the same share of the neck arc and of the parabola.
    #[must_use]
    pub fn fall_at(&self, along_mm: f64) -> f64 {
        let top = self.top_mm();
        let along = along_mm.clamp(0.0, top);
        let along = along.min(top - along);
        let shape = Shape::new(self.lap_mm);
        // At the back it is the height, to the bit.
        if top <= 0.0 || along >= shape.neck_mm {
            return self.fall_mm;
        }
        let front = 1.0 - along / shape.neck_mm;
        shape.neck(front).distance(shape.outer(front, self.fall_mm))
    }

    /// The line across the whole fall `along_mm` from its left centre front along
    /// its neck edge: those [`CollarPiece::fall_at`] measures.
    #[must_use]
    pub fn ruling(&self, along_mm: f64) -> CollarRuling {
        let top = self.top_mm();
        if top <= 0.0 {
            return CollarRuling::default();
        }
        let along = along_mm.clamp(0.0, top);
        let near = along.min(top - along);
        let shape = Shape::new(self.lap_mm);
        let past = near - shape.neck_mm;
        let (neck, outer, sewn_mm) = if past >= 0.0 {
            let x = shape.neck_start() + past;
            let sewn = FRONT_ARC_MM - self.lap_mm + past;
            (DVec2::new(x, 0.0), DVec2::new(x, self.fall_mm), sewn)
        } else {
            let bent = 1.0 - near / shape.neck_mm;
            let sewn = near * shape.radius / (shape.radius - STAND_MM);
            (shape.neck(bent), shape.outer(bent, self.fall_mm), sewn)
        };
        let centre = shape.neck(1.0);
        let edge = (shape.outer(1.0, self.fall_mm) - centre).normalize_or_zero();
        let from_front_mm = [neck, outer].map(|p| (p - centre).perp_dot(edge).abs());
        // The other half is the mirror image about the centre back.
        let back = shape.neck_start() + 0.5 * top - shape.neck_mm;
        let turned = |p: DVec2| {
            if along > near {
                DVec2::new(2.0 * back - p.x, p.y)
            } else {
                p
            }
        };
        CollarRuling {
            neck: turned(neck),
            outer: turned(outer),
            sewn_mm,
            from_front_mm,
        }
    }

    /// How high the stand is `along_mm` from one of its front ends, mm: less than
    /// [`STAND_MM`] at the rounded corner.
    #[must_use]
    pub fn stand_at(&self, along_mm: f64) -> f64 {
        let r = Shape::new(self.lap_mm).corner_mm();
        let into = r - along_mm.max(0.0);
        if r < CORNER_LEAST_MM || into <= 0.0 {
            return STAND_MM;
        }
        STAND_MM - r + (r * r - into * into).max(0.0).sqrt()
    }

    fn piece(&self, part: CollarPart) -> &PatternPiece {
        match part {
            CollarPart::Stand => &self.stand,
            CollarPart::Fall => &self.fall,
        }
    }

    fn fill(&mut self, i: &CollarInput<'_>) -> Result<(), CollarError> {
        let band = i.band;
        let lap = band.lap_mm;
        // Beyond both ends by the lap, or beyond the left end not at all.
        let ends = band.past_both() || lap == 0.0;
        if band.parts.len() != 1 || !ends || !(FALL_MIN_MM..=FALL_MAX_MM).contains(&i.fall_mm) {
            return Err(CollarError::Spec);
        }
        if let Some(mm) = i.button_mm
            && !(mm > 0.0 && mm <= COLLAR_BUTTON_MAX_MM.min(2.0 * lap))
        {
            return Err(CollarError::Spec);
        }
        let half = 0.5 * band.ring_mm + lap;
        // Also refuses what is not a number.
        if !(half >= FRONT_ARC_MM + BACK_MIN_MM && half.is_finite()) {
            return Err(CollarError::Short);
        }
        let straight = half - FRONT_ARC_MM;
        let shape = Shape::new(lap);
        if shape.neck_mm <= 0.0 {
            return Err(CollarError::Spec);
        }
        (self.ring_mm, self.lap_mm, self.fall_mm) = (band.ring_mm, lap, i.fall_mm);
        let low = shape.write_stand(straight, &mut self.stand);
        shape.write_fall(straight, i.fall_mm, &mut self.fall);
        for piece in [&self.stand, &self.fall] {
            if !is_simple(&piece.points[..piece.points.len() - 1]) {
                return Err(CollarError::Shape);
            }
        }
        self.mark(band.notches_of(0), &shape, half)?;
        if let Some(mm) = i.button_mm {
            // Along the middle of the stand; `past` beyond the centre front.
            let middle = shape.radius - 0.5 * STAND_MM;
            let at = |past: f64| {
                let p = shape.on(middle, shape.centre + past / middle);
                DVec2::new(p.x, low - p.y)
            };
            let inside = COLLAR_HOLE_PAST_MM - (mm + COLLAR_HOLE_EASE_MM);
            self.hole = Some([at(inside), at(COLLAR_HOLE_PAST_MM)]);
            self.button = Some(at(0.0));
        }
        Ok(())
    }

    /// Fills `notches` from those of the strip, on half a stand `half` long.
    fn mark(
        &mut self,
        notches: &[crate::band::BandNotch],
        shape: &Shape,
        half: f64,
    ) -> Result<(), CollarError> {
        let near = |a: f64, b: f64| (a - b).abs() <= COLLAR_PAIR_TOL_MM;
        let last = notches.len().saturating_sub(1);
        let back = |n: &&crate::band::BandNotch| {
            n.mark == BandMark::Centre(CentreSide::Back) && near(n.at_mm, half)
        };
        // From the opening to the opening, each with its pair at the other end.
        let alike = notches
            .iter()
            .zip(notches.iter().rev())
            .all(|(a, b)| near(a.at_mm, 2.0 * half - b.at_mm));
        if notches.len() < 3 || !alike || notches.iter().find(back).is_none() {
            return Err(CollarError::Shape);
        }
        if notches[0].mark != BandMark::Opening || notches[last].mark != BandMark::Opening {
            return Err(CollarError::Spec);
        }
        let top = 0.5 * self.top_mm();
        for part in 0..3 {
            for (k, n) in notches.iter().enumerate() {
                let middle = back(&n);
                if !middle && n.at_mm >= half {
                    break;
                }
                let mark = if k == 0 {
                    BandMark::Centre(CentreSide::Front)
                } else {
                    n.mark
                };
                // Along the upper edge, from the centre front: on the radius
                // of the notch below, then straight above it.
                let on_arc = (n.at_mm - shape.lap).min(FRONT_ARC_MM - shape.lap);
                let past = (n.at_mm - FRONT_ARC_MM).max(0.0);
                let up = if middle {
                    top
                } else {
                    on_arc * (shape.radius - STAND_MM) / shape.radius + past
                };
                let (edge, at_mm, corner) = match part {
                    0 => (0, n.at_mm, n.at_mm == 0.0 || middle),
                    1 => (2, top - up, k == 0 || middle),
                    _ => (0, up, k == 0 || middle),
                };
                self.notches.push(CollarNotch {
                    edge,
                    at_mm,
                    mark,
                    corner,
                });
                if middle {
                    break;
                }
            }
            if part == 1 {
                self.on_stand = self.notches.len();
            }
        }
        Ok(())
    }
}

/// The curves of the front of the two pieces, which do not depend on the size.
///
/// Points are given with `y` up from the straight part of the sewn edge and
/// `x` to the right from the leftmost point of the piece; turns are from the
/// straight part to the front.
#[derive(Debug, Clone, Copy)]
struct Shape {
    lap: f64,
    /// The sewn arc of the stand: its radius and how much it turns.
    radius: f64,
    turn: f64,
    /// How much the stand turns up to the centre front.
    centre: f64,
    /// The arc of the neck edge of the fall: length, radius, turn.
    neck_mm: f64,
    neck_radius: f64,
    neck_turn: f64,
}

impl Shape {
    fn new(lap: f64) -> Self {
        let turn = turn_of(STAND_RISE_MM / FRONT_ARC_MM);
        let radius = FRONT_ARC_MM / turn;
        let centre = (FRONT_ARC_MM - lap) / radius;
        let neck_mm = centre * (radius - STAND_MM);
        let neck_turn = turn_of(FALL_DROP_MM / neck_mm);
        Self {
            lap,
            radius,
            turn,
            centre,
            neck_mm,
            neck_radius: neck_mm / neck_turn,
            neck_turn,
        }
    }

    /// The radius of the upper corner of the front end.
    fn corner_mm(&self) -> f64 {
        let room = (self.lap / self.radius).sin();
        STAND_CORNER_MM.min((self.radius - STAND_MM) * room / (1.0 - room))
    }

    /// The point of the stand at distance `radius` from the centre of its arcs.
    fn on(&self, radius: f64, turn: f64) -> DVec2 {
        DVec2::new(
            self.radius * self.turn.sin() - radius * turn.sin(),
            self.radius - radius * turn.cos(),
        )
    }

    /// The point of the neck edge of the fall at `share` of its arc from the
    /// straight part.
    fn neck(&self, share: f64) -> DVec2 {
        let turn = share * self.neck_turn;
        DVec2::new(
            self.neck_start() - self.neck_radius * turn.sin(),
            -self.neck_radius * (1.0 - turn.cos()),
        )
    }

    /// Where the arc of the neck edge starts: the point of the fall is at 0.
    fn neck_start(&self) -> f64 {
        POINT_OUT_MM + self.neck_radius * self.neck_turn.sin()
    }

    /// The point of the outer edge of a fall `fall` high at `share` of its
    /// curve: a parabola, flat where it starts, down to the point of the
    /// collar or up to it.
    fn outer(&self, share: f64, fall: f64) -> DVec2 {
        let rise = (POINT_MM * POINT_MM - POINT_OUT_MM * POINT_OUT_MM).sqrt();
        let point = self.neck(1.0).y + rise;
        DVec2::new(
            self.neck_start() * (1.0 - share),
            fall + (point - fall) * share * share,
        )
    }

    /// Writes half the stand, with `straight` mm before the arc. Returns the
    /// height of the top of the table over the straight part.
    fn write_stand(&self, straight: f64, out: &mut PatternPiece) -> f64 {
        let (low, high) = (self.radius, self.radius - STAND_MM);
        let back = self.on(low, 0.0).x + straight;
        let count = chords(FRONT_ARC_MM, CHORD_MM);
        for k in 0..=count {
            let share = 1.0 - f64::from(k) / f64::from(count);
            out.points.push(self.on(low, share * self.turn));
        }
        out.points.push(DVec2::new(back, 0.0));
        add_edge(out, 0);
        let mut from = out.points.len() - 1;
        out.points.push(DVec2::new(back, STAND_MM));
        add_edge(out, from);
        from += 1;
        self.arc(high, [0.0, self.centre], out);
        add_edge(out, from);

        // The rounded corner: where it leaves the upper edge, seen from the
        // centre of the arcs, is `beside` before the end.
        from = out.points.len() - 1;
        let r = self.corner_mm();
        if r >= CORNER_LEAST_MM {
            let beside = (r / (high + r)).asin();
            let middle = self.on(high + r, self.turn - beside);
            if self.turn - beside > self.centre + 1e-9 {
                self.arc_after(high, [self.centre, self.turn - beside], out);
            }
            // From straight up along the end, `up`, to the front, `ahead`.
            let (sin, cos) = self.turn.sin_cos();
            let (up, ahead) = (DVec2::new(sin, cos), DVec2::new(-cos, sin));
            let count = chords(r * (FRAC_PI_2 - beside), CORNER_CHORD_MM);
            for k in 1..=count {
                let turn = beside + (FRAC_PI_2 - beside) * f64::from(k) / f64::from(count);
                let (sin, cos) = turn.sin_cos();
                out.points.push(middle + r * (cos * up + sin * ahead));
            }
        } else if self.lap > 0.0 {
            self.arc_after(high, [self.centre, self.turn], out);
        }
        finish(out, from, back)
    }

    /// Writes half a fall `fall` high, with `straight` mm before the arc.
    fn write_fall(&self, straight: f64, fall: f64, out: &mut PatternPiece) {
        let back = self.neck_start() + straight;
        let count = chords(self.neck_mm, CHORD_MM);
        let share = |k: u32| f64::from(k) / f64::from(count);
        for k in 0..=count {
            out.points.push(self.neck(share(count - k)));
        }
        out.points.push(DVec2::new(back, 0.0));
        add_edge(out, 0);
        let mut from = out.points.len() - 1;
        out.points.push(DVec2::new(back, fall));
        add_edge(out, from);
        from += 1;
        for k in 0..=count {
            out.points.push(self.outer(share(k), fall));
        }
        add_edge(out, from);
        finish(out, out.points.len() - 1, back);
    }

    /// The points of an arc of the stand, both ends included.
    fn arc(&self, radius: f64, turns: [f64; 2], out: &mut PatternPiece) {
        out.points.push(self.on(radius, turns[0]));
        self.arc_after(radius, turns, out);
    }

    /// The points of an arc of the stand but for the first.
    fn arc_after(&self, radius: f64, [from, to]: [f64; 2], out: &mut PatternPiece) {
        let count = chords(radius * (to - from), CHORD_MM);
        for k in 1..=count {
            let share = f64::from(k) / f64::from(count);
            out.points.push(self.on(radius, from + (to - from) * share));
        }
    }
}

/// The turn, radians, of an arc that rises by `slope` times its length:
/// `(1 − cos t) / t = slope`. By Newton on `2 sin²(t / 2) − slope t`, which has
/// no cancellation, from the turn of the parabola, `2 slope`. For slopes up to
/// a half.
fn turn_of(slope: f64) -> f64 {
    let mut t = 2.0 * slope;
    for _ in 0..NEWTON_STEPS {
        let half = (0.5 * t).sin();
        t -= (2.0 * half * half - slope * t) / (t.sin() - slope);
    }
    t
}

/// In how many chords of at most `most` an arc of `mm` is divided.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn chords(mm: f64, most: f64) -> u32 {
    // A cast from a float saturates.
    (mm / most).ceil().max(1.0) as u32
}

/// Closes a piece whose last edge starts at point `from` and whose centre back
/// is at `back`, turns it with `y` down from its highest point, whose height it
/// returns, and gives it all but its edges.
fn finish(out: &mut PatternPiece, from: usize, back: f64) -> f64 {
    out.points.push(out.points[0]);
    add_edge(out, from);
    let high = out.points.iter().fold(0.0_f64, |most, p| most.max(p.y));
    let mut max = DVec2::ZERO;
    for p in &mut out.points {
        *p = DVec2::new(p.x, high - p.y);
        max = max.max(*p);
    }
    out.rim_at.extend(0..small(out.points.len()));
    out.bbox = [DVec2::ZERO, max];
    // The grain beside the fold, the name half way to it.
    let tall = out.edges[1].len_mm;
    let inset = GRAIN_INSET_MM.min(0.25 * tall);
    let foot = DVec2::new(back - 0.5 * BACK_MIN_MM, high);
    out.grain = [foot - DVec2::Y * inset, foot - DVec2::Y * (tall - inset)];
    let middle = 0.5 * back;
    let height = |edge: usize| {
        let line = out.edge_points(edge);
        let mut found = 0.0;
        for w in line.windows(2) {
            let (a, b) = if w[0].x < w[1].x {
                (w[0], w[1])
            } else {
                (w[1], w[0])
            };
            if (a.x..=b.x).contains(&middle) && a.x < b.x {
                found = a.y + (b.y - a.y) * (middle - a.x) / (b.x - a.x);
            }
        }
        found
    };
    out.label_at = DVec2::new(middle, f64::midpoint(height(0), height(2)));
    out.label_room_mm = room(&out.points, out.label_at);
    out.contact = Contact::None;
    high
}

/// How far `at` is from the closed polyline `line`, mm.
fn room(line: &[DVec2], at: DVec2) -> f64 {
    let far = |w: &[DVec2]| {
        let along = w[1] - w[0];
        let share = (at - w[0]).dot(along) / along.length_squared();
        at.distance(w[0] + along * share.clamp(0.0, 1.0))
    };
    line.windows(2).map(far).fold(f64::INFINITY, f64::min)
}

/// Appends to `out` the edge from its point `from` to its last one.
fn add_edge(out: &mut PatternPiece, from: usize) {
    let line: Range<u32> = small(from)..small(out.points.len());
    let len_mm = out.points[from..]
        .windows(2)
        .map(|w| w[0].distance(w[1]))
        .sum();
    out.edges.push(PatternEdge {
        arc: NO_ARC,
        curve: NO_CURVE,
        kind: RimKind::Free,
        line,
        len_mm,
    });
}
