//! The tool of the table (D40, D41): no tools to pick, one drags what one wants to change.
//!
//! The UI says what is under the pointer ([`PatternTarget`]) and where it is, in table mm;
//! the core computes the values from the table it has sent ([`PatternView`] and its geometry
//! buffer) and produces the edits. See [`Command::PatternPointer`] for the gestures.
//!
//! - **Margin.** The allowance of the edge follows the signed distance of the pointer from
//!   the seam line of the edge (positive outside the piece), kept at the offset it was
//!   grabbed with: grabbing the band in its middle does not make it jump. Steps of
//!   [`ALLOWANCE_STEP_MM`], clamped to `[0, MAX_ALLOWANCE_MM]`.
//! - **Hem.** From a stretch the view marks as a hem (`PatternEdgeView::hem`), the drop of the
//!   line follows the vertical travel of the pointer from its `down` (the table has the grain
//!   line vertical and the top of the body up, D35): down lengthens. Steps of
//!   [`DROP_STEP_MM`], clamped to `[0, MAX_DROP_MM]`. A drop that would make a piece cross
//!   itself is not set: the drag stops at the last drop that fits (`fitted_drop`) and the
//!   piece says why (M2-T25).
//! - **Opening** (D51, M3-T24). From one of the two handles at the ends of the selected edge
//!   (`PatternTarget::Spread`): the edge grows by the travel of the pointer along the edge,
//!   outwards, from where the pointer went down (projected on the direction of the edge at
//!   that end as it was at the `down`, so that the piece opening under the finger does not
//!   feed back into the value). The value of the document holds the finger within
//!   [`SPREAD_HOLD_MM`] of the `down`: a tap on a handle changes nothing (M3-T25: the double
//!   tap then undoes to the value the table showed). Steps of [`SPREAD_STEP`], clamped to
//!   `[1, MAX_SPREAD]`, snapped to ×1 within [`SPREAD_SNAP_MM`] of added length. A ratio the
//!   pieces cannot take is set all the same: the table says which piece refuses it
//!   (`spreadRefused`), and a drag back undoes it. Nothing is flattened again.
//! - **Fan of a hem** (D59). The same handles on a hem without "Arriccia": the gesture writes
//!   the fan of the line (`SetHemFan`), one edit for all its pieces, whose ratios the scene
//!   derives. The finger moves the fan by the added length it travels, at the rate the piece
//!   under it opens (degrees per unit of ratio, measured at the `down`: [`FanDrag`]); in
//!   steps of [`FAN_STEP_DEG`], snapped within [`SPREAD_SNAP_MM`] of added length to closed
//!   (`None`, so a drag back leaves no setting) and to the fans at which the whole garment
//!   turns by a quarter, a half, three quarters and a whole circle (D59-bis: multiples of
//!   [`WHEEL_SNAP_DEG`]), summed truly over the pieces of fabric along the line
//!   ([`line_pieces`]): a piece that has more fan than the line closed counts the fan it has
//!   (M3 review C, M2). A fan some piece would refuse is not set: the drag stops at the last
//!   fan that fits (`fitted_fan`), as the hem does (M3 review C, M1). A hem with "Arriccia"
//!   is opened by a ratio, as above, on every piece of its line.
//!
//! - **Zip** (M8-T10). From its slider (`PatternTarget::Closure`): see `engine::zip`, the same
//!   gesture as on the body.
//!
//! Every edit of a drag carries the gesture, so the history merges them (`MergeKey::Allowance`,
//! `MergeKey::Drop`, `MergeKey::Spread`, `MergeKey::Fan`, by key within the open step: an
//! opening of a hem by a ratio writes several pieces at every frame): one undo step per drag,
//! and a drag back to the start leaves none.
//!
//! [`Command::PatternPointer`]: crate::Command::PatternPointer

use glam::DVec2;
use mou_math::orient2d;

use crate::command::EdgeEnd;
use crate::command::PatternTarget;
use crate::edit::GestureId;
use crate::lines::CurveId;
use crate::pieces::{EdgeKey, MAX_ALLOWANCE_MM, MAX_DROP_MM, MAX_FAN_DEG, MAX_SPREAD, PieceId};
use crate::scene::FanRefusal;
use crate::update::{PatternEdgeKind, PatternView};

/// Steps of a dragged seam allowance, mm (plan M2-T24).
pub const ALLOWANCE_STEP_MM: f64 = 1.0;
/// Steps of a dragged hem drop, mm (plan M2-T24).
pub const DROP_STEP_MM: f64 = 5.0;
/// Steps of a dragged opening (M3-T24): a hundredth of the ratio, 5 mm on a hem of 500.
pub const SPREAD_STEP: f64 = 0.01;
/// A dragged opening within this much added length, mm, of ×1, of closed or of a multiple of
/// [`FAN_SNAP_DEG`] is snapped to it (M3-T24, D59).
pub const SPREAD_SNAP_MM: f64 = 10.0;
/// Within this much travel from the `down`, mm, a dragged opening keeps the value of the
/// document: a tap on a handle sets nothing (M3-T25).
pub const SPREAD_HOLD_MM: f64 = 4.0;
/// Steps of a dragged fan of a hem, degrees (D59).
pub const FAN_STEP_DEG: f64 = 0.1;
/// A dragged fan snaps where the whole garment turns by a multiple of this many degrees
/// (D59-bis): a quarter of a circle.
pub const WHEEL_SNAP_DEG: f64 = 90.0;
/// The multiples of [`WHEEL_SNAP_DEG`] a dragged fan snaps to: up to a whole circle.
pub const WHEEL_SNAPS: u32 = 4;
/// Most pieces along a hem whose fans the snaps of a dragged fan read; the others count as
/// pieces that open to the fan of the line.
pub const FAN_LINE_PIECES: usize = 16;
/// Degrees per unit of ratio a dragged fan moves by when the piece under the finger cannot
/// say (it opens by no ratio tried at the `down`): about those of a skirt.
pub const FAN_PER_RATIO_DEG: f64 = 30.0;

/// The pointer gesture of the table, between its `down` and its `up` or `cancel`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) enum TableDrag {
    /// No gesture on the table.
    #[default]
    Idle,
    /// Dragging the margin of `edge`.
    Margin {
        gesture: GestureId,
        edge: EdgeKey,
        /// The allowance at the `down`, mm.
        from_mm: f64,
        /// Signed distance of the `down` from the seam line, mm.
        grab_mm: f64,
    },
    /// Dragging the hem along `curve` down.
    Hem {
        gesture: GestureId,
        curve: CurveId,
        /// The drop at the `down`, mm.
        from_mm: f64,
        /// The `down`, table mm.
        start_y: f64,
        /// The piece that refused the drop the finger last asked for: the drag stopped at
        /// the last drop that fits.
        refused: Option<PieceId>,
    },
    /// Dragging a handle of the opening of `edge` by a ratio (D51).
    Spread {
        gesture: GestureId,
        /// For a hem (with "Arriccia"), the gesture writes every piece with a hem along the
        /// line.
        edge: EdgeKey,
        /// The ratio at the `down`, from the document.
        from: f64,
        /// The length of the stretches along the line before the opening, mm.
        base_mm: f64,
        /// The pointer at the `down`, table mm, and the unit direction of the edge at the
        /// handle, outwards.
        start: DVec2,
        dir: DVec2,
    },
    /// Dragging a handle of a hem without "Arriccia": the fan of its line (D59).
    Fan {
        gesture: GestureId,
        /// The edge of the handle: its line is the one written.
        edge: EdgeKey,
        /// The fan of the line at the `down`, from the document (`None`: closed).
        from: Option<f64>,
        /// How the finger moves the fan, from the piece of `edge` at the `down`.
        drag: FanDrag,
        /// The pointer at the `down`, table mm, and the unit direction of the edge at the
        /// handle, outwards.
        start: DVec2,
        dir: DVec2,
        /// Some piece of the line without "Arriccia" was opened by a ratio at the `down`
        /// (hidden once a fan is set): the gesture closes those ratios when it writes a fan.
        ratios: bool,
        /// The gesture has written something.
        wrote: bool,
    },
    /// Dragging the slider of a zip, drawn on `piece` (M8-T10); the zip taken is in the engine
    /// (`engine::zip`).
    Slider { gesture: GestureId, piece: PieceId },
    /// Dragging the end of a slit, drawn on `piece` (M8, `engine::slit`).
    Slit { gesture: GestureId, piece: PieceId },
    /// A gesture that edits nothing: a tap selects `target` at its `up`.
    Tap {
        gesture: GestureId,
        target: PatternTarget,
    },
}

impl TableDrag {
    /// The gesture; `None` when idle.
    pub(crate) const fn gesture(&self) -> Option<GestureId> {
        match *self {
            Self::Idle => None,
            Self::Margin { gesture, .. }
            | Self::Hem { gesture, .. }
            | Self::Spread { gesture, .. }
            | Self::Fan { gesture, .. }
            | Self::Slider { gesture, .. }
            | Self::Slit { gesture, .. }
            | Self::Tap { gesture, .. } => Some(gesture),
        }
    }

    /// `true` while the gesture may edit the document.
    pub(crate) const fn edits(&self) -> bool {
        matches!(
            self,
            Self::Margin { .. }
                | Self::Hem { .. }
                | Self::Spread { .. }
                | Self::Fan { .. }
                | Self::Slider { .. }
                | Self::Slit { .. }
        )
    }

    /// The piece and the line of a hem drag that stopped short.
    pub(crate) const fn held(&self) -> Option<(PieceId, CurveId)> {
        match *self {
            Self::Hem {
                curve,
                refused: Some(piece),
                ..
            } => Some((piece, curve)),
            _ => None,
        }
    }
}

/// The drop a hem drag sets when the finger asks for `want` and the document has `now`:
/// `want` if it fits; else, going down, the longest drop between the two, in steps of
/// [`DROP_STEP_MM`], that fits, with the piece that refused `want`. Going up (shorter) is
/// always done: it is the way out of a drop that does not fit. `refuses` says which piece,
/// if any, refuses a drop.
pub(crate) fn fitted_drop(
    now: f64,
    want: f64,
    mut refuses: impl FnMut(f64) -> Option<PieceId>,
) -> (f64, Option<PieceId>) {
    if want <= now {
        return (want, None);
    }
    let Some(piece) = refuses(want) else {
        return (want, None);
    };
    // Bisection on the steps from `now` (taken to fit) to `want` (refused).
    let (mut lo, mut hi) = (0_u32, steps_between(now, want));
    while hi - lo > 1 {
        let mid = lo + (hi - lo) / 2;
        if refuses(now + f64::from(mid) * DROP_STEP_MM).is_none() {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    let mm = if lo == 0 {
        now
    } else {
        now + f64::from(lo) * DROP_STEP_MM
    };
    (mm, Some(piece))
}

/// Whole steps of [`DROP_STEP_MM`] from `from` to `to`, rounded up.
fn steps_between(from: f64, to: f64) -> u32 {
    let steps = ((to - from) / DROP_STEP_MM).ceil();
    if steps >= 1.0 {
        // At most `MAX_DROP_MM / DROP_STEP_MM` steps: far within `u32`.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let n = steps.min(f64::from(u32::MAX)) as u32;
        n
    } else {
        1
    }
}

/// `value` rounded to a multiple of `step`, inside `[0, max]`.
pub(crate) fn stepped(value: f64, step: f64, max: f64) -> f64 {
    ((value / step).round() * step).clamp(0.0, max) + 0.0
}

/// The allowance of a margin dragged to `at`.
pub(crate) fn dragged_allowance(from_mm: f64, grab_mm: f64, distance_mm: f64) -> f64 {
    stepped(
        from_mm + distance_mm - grab_mm,
        ALLOWANCE_STEP_MM,
        MAX_ALLOWANCE_MM,
    )
}

/// The drop of a hem dragged from `start_y` to `y`, table mm.
pub(crate) fn dragged_drop(from_mm: f64, start_y: f64, y: f64) -> f64 {
    stepped(from_mm + y - start_y, DROP_STEP_MM, MAX_DROP_MM)
}

/// The handle of the opening of `edge` at `end` as the table shows it: the end of the
/// stretches of the piece along the line that can be opened (not a dart, not a centre), the
/// first point of the first or the last point of the last in the order of the outline, in
/// table mm; the unit direction of the edge there, outwards; and their length before the
/// opening, mm. `None` if the piece is not on the table or has no such stretch.
pub(crate) fn spread_grip(
    view: &PatternView,
    geometry: &[f32],
    edge: EdgeKey,
    end: EdgeEnd,
) -> Option<(DVec2, DVec2, f64)> {
    let piece = view.pieces.iter().find(|p| p.id == edge.piece)?;
    let origin = DVec2::new(f64::from(piece.at_mm[0]), f64::from(piece.at_mm[1]));
    let point = |i: u32| -> Option<DVec2> {
        let i = 2 * i as usize;
        let xy = geometry.get(i..i + 2)?;
        Some(origin + DVec2::new(f64::from(xy[0]), f64::from(xy[1])))
    };
    let opens = |e: &&crate::update::PatternEdgeView| {
        e.curve == edge.curve
            && e.span.count >= 2
            && matches!(e.kind, PatternEdgeKind::Free | PatternEdgeKind::Seam)
    };
    let base_mm: f64 = piece
        .edges
        .iter()
        .filter(opens)
        .map(|e| e.len_mm / e.spread.max(1.0))
        .sum();
    let (at, inner) = match end {
        EdgeEnd::First => {
            let span = piece.edges.iter().find(opens)?.span;
            (point(span.offset)?, point(span.offset + 1)?)
        }
        EdgeEnd::Last => {
            let span = piece.edges.iter().rfind(opens)?.span;
            let last = span.offset + span.count - 1;
            (point(last)?, point(last - 1)?)
        }
    };
    let dir = (at - inner).normalize_or_zero();
    (base_mm > 0.0 && dir != DVec2::ZERO).then_some((at, dir, base_mm))
}

/// The ratio of an opening dragged by `travel_mm` along its edge, outwards, from `from` on
/// an edge of `base_mm`: `from` within [`SPREAD_HOLD_MM`] of travel; else in steps of
/// [`SPREAD_STEP`] within `[1, MAX_SPREAD]`, snapped to ×1 within [`SPREAD_SNAP_MM`] of added
/// length.
pub(crate) fn dragged_spread(from: f64, base_mm: f64, travel_mm: f64) -> f64 {
    if travel_mm.abs() <= SPREAD_HOLD_MM {
        return from;
    }
    let want = from + travel_mm / base_mm;
    if (want - 1.0).abs() * base_mm <= SPREAD_SNAP_MM {
        return 1.0;
    }
    ((want / SPREAD_STEP).round() * SPREAD_STEP).clamp(1.0, MAX_SPREAD)
}

/// How the finger moves the fan of a hem (D59), from the piece under it at the `down`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct FanDrag {
    /// The fan the finger starts from, degrees: that of the document, or the one the piece
    /// shows without one (its fan as it is, or opened by a ratio).
    pub(crate) from_deg: f64,
    /// The fan of the line closed, degrees: at or below it the hem is closed, as no piece of
    /// the line opens (the smallest fan of its pieces closed, M3 review C, M2).
    pub(crate) base_deg: f64,
    /// Degrees per mm of added length along the edge.
    pub(crate) per_mm: f64,
    /// The fans of the line at which the garment turns by one, two, three and four times
    /// [`WHEEL_SNAP_DEG`] ([`wheel_snap`]); `None` where it cannot.
    pub(crate) snaps: [Option<f64>; WHEEL_SNAPS as usize],
}

impl FanDrag {
    /// The drag of a piece whose fan is `base_deg` closed and `open_deg` opened by `ratio`,
    /// its edges `base_mm` long before the opening, starting from `from_deg`, on a line whose
    /// pieces are `line`: per piece its fan closed and the pieces of fabric it stands for
    /// ([`line_pieces`]); the line is closed at the smallest of them (`base_deg` without
    /// any). A piece that says nothing of how it opens (`open_deg` not a number, or not above
    /// the base) moves by [`FAN_PER_RATIO_DEG`].
    pub(crate) fn new(
        from_deg: f64,
        base_deg: f64,
        open: Option<(f64, f64)>,
        base_mm: f64,
        line: &[(f64, f64)],
    ) -> Self {
        let closed = line
            .iter()
            .map(|l| l.0)
            .reduce(f64::min)
            .unwrap_or(base_deg);
        let per_ratio = open
            .map(|(ratio, open_deg)| (open_deg - base_deg) / (ratio - 1.0))
            .filter(|d| d.is_finite() && *d > 1.0)
            .unwrap_or(FAN_PER_RATIO_DEG);
        let mut snaps = [None; WHEEL_SNAPS as usize];
        for (k, snap) in (1..=WHEEL_SNAPS).zip(&mut snaps) {
            *snap = wheel_snap(line, WHEEL_SNAP_DEG * f64::from(k));
        }
        Self {
            from_deg,
            base_deg: closed,
            per_mm: per_ratio / base_mm,
            snaps,
        }
    }
}

/// The fan of a line at which the garment turns by `wheel_deg` in all (D59-bis, M3 review C,
/// M2): `F` with `Σ copiesᵢ · max(F, baseᵢ) = wheel_deg` over `line`, `(baseᵢ, copiesᵢ)` per
/// piece (a piece whose fan closed is at least `F` stays closed and turns by its own). A line
/// of no piece is one piece of fabric opening from nothing. `None` if the pieces closed turn
/// by that much or more already, or `F` would be above [`MAX_FAN_DEG`]. Allocates nothing.
pub(crate) fn wheel_snap(line: &[(f64, f64)], wheel_deg: f64) -> Option<f64> {
    let line = if line.is_empty() {
        &[(0.0, 1.0)][..]
    } else {
        line
    };
    let count = line.len().min(FAN_LINE_PIECES);
    let mut sorted = [(0.0_f64, 0.0_f64); FAN_LINE_PIECES];
    sorted[..count].copy_from_slice(&line[..count]);
    let sorted = &mut sorted[..count];
    sorted.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
    // Between the j-th base and the next, the pieces up to j open to `F`, the others not.
    let mut opening = 0.0;
    let mut closed: f64 = sorted.iter().map(|&(base, copies)| base * copies).sum();
    for j in 0..count {
        let (base, copies) = sorted[j];
        opening += copies;
        closed -= base * copies;
        if opening <= 0.0 {
            continue;
        }
        let fan = (wheel_deg - closed) / opening;
        let next = sorted.get(j + 1).map_or(f64::INFINITY, |n| n.0);
        if fan > base && fan <= next {
            return (fan <= MAX_FAN_DEG).then_some(fan);
        }
    }
    None
}

/// The fan a fan drag sets when the finger asks for `want` and the document has `now`
/// (`None`: closed): `want` if no piece refuses it (`refuses`, [`FanRefusal`]); else, wider,
/// the widest fan between the two, in steps of [`FAN_STEP_DEG`], that no piece refuses,
/// looked for first just below the widest the refusing piece says it takes, then by
/// bisection from `now`, taken to fit; `now` if none. Narrower, or closed, is always done:
/// it is the way out of a fan that does not fit (M3 review C, M1).
pub(crate) fn fitted_fan(
    now: Option<f64>,
    want: Option<f64>,
    mut refuses: impl FnMut(f64) -> Option<FanRefusal>,
) -> Option<f64> {
    let (Some(want), from) = (want, now.unwrap_or(0.0)) else {
        return want;
    };
    if want <= from {
        return Some(want);
    }
    let Some(refusal) = refuses(want) else {
        return Some(want);
    };
    let mut high = want;
    if let Some(most) = refusal.most {
        let below = (most / FAN_STEP_DEG).floor() / FAN_STEP_DEG.recip();
        if below > from && below < want {
            if refuses(below).is_none() {
                return Some(below);
            }
            high = below;
        }
    }
    // Bisection on the steps from `from` (fits) to `high` (refused).
    let mut lo = 0_u32;
    let mut hi = fan_steps(from, high);
    while hi - lo > 1 {
        let mid = lo + (hi - lo) / 2;
        if refuses(from + f64::from(mid) * FAN_STEP_DEG).is_none() {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    if lo == 0 {
        now
    } else {
        let deg = from + f64::from(lo) * FAN_STEP_DEG;
        Some((deg / FAN_STEP_DEG).round() / FAN_STEP_DEG.recip())
    }
}

/// The fan a drag sets when the finger asks for one narrower than `now`, or for none: `want`
/// unless a hem that holds now would be refused with it (`loses`, M7: panels whose sides meet
/// above the hem while they are closed); then the narrowest fan, in steps of [`FAN_STEP_DEG`]
/// from `now`, that loses nothing. A fan that does not fit for another reason goes on being let
/// out this way.
pub(crate) fn narrowed_fan(
    now: Option<f64>,
    want: Option<f64>,
    mut loses: impl FnMut(Option<f64>) -> bool,
) -> Option<f64> {
    let Some(from) = now.filter(|_| loses(want)) else {
        return want;
    };
    let at = |step: u32| {
        let deg = from - f64::from(step) * FAN_STEP_DEG;
        (deg / FAN_STEP_DEG).round() / FAN_STEP_DEG.recip()
    };
    // Bisection on the steps from `now` (loses nothing) to `want` (loses).
    let mut lo = 0_u32;
    let mut hi = fan_steps(want.unwrap_or(0.0), from);
    while hi - lo > 1 {
        let mid = lo + (hi - lo) / 2;
        if at(mid) > 0.0 && !loses(Some(at(mid))) {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    if lo == 0 { now } else { Some(at(lo)) }
}

/// Whole steps of [`FAN_STEP_DEG`] from `from` to `to`, rounded up; at least 1.
fn fan_steps(from: f64, to: f64) -> u32 {
    let steps = ((to - from) / FAN_STEP_DEG).ceil();
    if steps >= 1.0 {
        // At most `MAX_FAN_DEG / FAN_STEP_DEG` steps: far within `u32`.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let n = steps.min(f64::from(u32::MAX)) as u32;
        n
    } else {
        1
    }
}

/// What a dragged fan sets.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum FanMove {
    /// Within [`SPREAD_HOLD_MM`] of the `down`: the value it started from.
    Hold,
    /// The fan, `None` for closed.
    Set(Option<f64>),
}

/// The fan of a hem dragged by `travel_mm` along its edge, outwards (D59): see the
/// [module docs](self).
pub(crate) fn dragged_fan(drag: FanDrag, travel_mm: f64) -> FanMove {
    if travel_mm.abs() <= SPREAD_HOLD_MM {
        return FanMove::Hold;
    }
    let want = drag.from_deg + travel_mm * drag.per_mm;
    let near = |target: f64| (want - target).abs() <= SPREAD_SNAP_MM * drag.per_mm;
    if want <= drag.base_deg || near(drag.base_deg) {
        return FanMove::Set(None);
    }
    for snap in drag.snaps.into_iter().flatten() {
        if near(snap) {
            return FanMove::Set(Some(snap));
        }
    }
    // Divided, not multiplied by the step: 21.2, not 21.200000000000003.
    let deg = ((want / FAN_STEP_DEG).round() / FAN_STEP_DEG.recip()).min(MAX_FAN_DEG);
    FanMove::Set((deg > 0.0).then_some(deg))
}

/// The pieces along the hem `curve` of the table that turn with its fan (D59-bis, as
/// `PatternEdgeView::wheel_deg` counts them), with the pieces of fabric each stands for: each
/// piece with a hem along it and "Arriccia" off (`gathered` says) counts twice if it is a
/// mirrored pair or lies on the fold, once otherwise.
pub(crate) fn line_pieces(
    view: &PatternView,
    curve: CurveId,
    gathered: impl Fn(PieceId) -> bool,
) -> impl Iterator<Item = (PieceId, f64)> {
    view.pieces
        .iter()
        .filter(move |p| p.edges.iter().any(|e| e.hem && e.curve == curve) && !gathered(p.id))
        .map(|p| {
            let fold = p.edges.iter().any(|e| e.kind == PatternEdgeKind::Fold);
            let two = fold || p.copies == crate::pieces::Copies::MirroredPair;
            (p.id, if two { 2.0 } else { 1.0 })
        })
}

/// Whether `edge` has a hem on the table (`PatternEdgeView::hem`): dragging it down
/// lengthens the garment. `None` if the piece is not on the table or has no stretch along
/// the line.
pub(crate) fn edge_is_hem(view: &PatternView, edge: EdgeKey) -> Option<bool> {
    let piece = view.pieces.iter().find(|p| p.id == edge.piece)?;
    let mut stretches = piece
        .edges
        .iter()
        .filter(|e| e.curve == edge.curve)
        .peekable();
    stretches.peek()?;
    Some(stretches.any(|e| e.hem))
}

/// Signed distance of `at` (table mm) from the seam line of `edge`: every stretch of the
/// piece along the line except the lips of darts and the fold (no margin there), as drawn on
/// the table. Positive outside
/// the piece. `None` if the piece is not on the table or has no such stretch.
///
/// The side comes from [`orient2d`] on the nearest segment; at a corner between two segments
/// of a stretch, from both, as the corner is convex or concave.
pub(crate) fn seam_distance(
    view: &PatternView,
    geometry: &[f32],
    edge: EdgeKey,
    at: DVec2,
) -> Option<f64> {
    let piece = view.pieces.iter().find(|p| p.id == edge.piece)?;
    let origin = DVec2::new(f64::from(piece.at_mm[0]), f64::from(piece.at_mm[1]));
    let point = |i: u32| -> Option<DVec2> {
        let i = 2 * i as usize;
        let xy = geometry.get(i..i + 2)?;
        Some(origin + DVec2::new(f64::from(xy[0]), f64::from(xy[1])))
    };
    let mut best: Option<(f64, f64)> = None;
    for stretch in piece.edges.iter().filter(|e| {
        e.curve == edge.curve && !matches!(e.kind, PatternEdgeKind::Dart | PatternEdgeKind::Fold)
    }) {
        let span = stretch.span;
        for k in 0..span.count.saturating_sub(1) {
            let (Some(a), Some(b)) = (point(span.offset + k), point(span.offset + k + 1)) else {
                continue;
            };
            let ab = b - a;
            let len2 = ab.length_squared();
            let t = if len2 > 0.0 {
                ((at - a).dot(ab) / len2).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let distance = at.distance(a + t * ab);
            if best.is_some_and(|(d, _)| d <= distance) {
                continue;
            }
            // Outside: on the left of the segment (the outline turns clockwise in the usual
            // orientation of `orient2d`, counter-clockwise on the table with y down).
            let mut outside = orient2d(a, b, at) > 0.0;
            let corner = if t >= 1.0 {
                (k + 2 < span.count)
                    .then(|| point(span.offset + k + 2))
                    .flatten()
                    .map(|c| (a, b, c))
            } else if t <= 0.0 && k > 0 {
                point(span.offset + k - 1).map(|z| (z, a, b))
            } else {
                None
            };
            if let Some((p, q, r)) = corner {
                let first = orient2d(p, q, at) > 0.0;
                let second = orient2d(q, r, at) > 0.0;
                // A right turn of the outline (negative) is a convex corner of the piece.
                outside = if orient2d(p, q, r) < 0.0 {
                    first || second
                } else {
                    first && second
                };
            }
            best = Some((distance, if outside { distance } else { -distance }));
        }
    }
    best.map(|(_, signed)| signed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::update::{PatternEdgeView, PatternPieceView, Span};

    /// A 100 × 50 mm rectangle at (10, 20) on the table, counter-clockwise with y down:
    /// (0,0) → (0,50) → (100,50) → (100,0) → (0,0); the bottom (0,50)–(100,50) is line 7, the
    /// rest line 3 (an L along two sides and a stretch).
    fn rectangle() -> (PatternView, Vec<f32>) {
        let points = [
            [0.0, 0.0],
            [0.0, 50.0],
            [100.0, 50.0],
            [100.0, 0.0],
            [0.0, 0.0],
        ];
        let geometry: Vec<f32> = points.iter().flatten().copied().collect();
        let edge = |curve, offset, count, kind| PatternEdgeView {
            curve: CurveId(curve),
            kind,
            span: Span { offset, count },
            len_mm: 0.0,
            allowance_mm: 10.0,
            drop_mm: 0.0,
            hem: false,
            centre: None,
            spread: 1.0,
            turn_deg: 0.0,
            gather: None,
            asked: None,
            gathered: false,
            wheel_deg: 0.0,
            opens: true,
        };
        let view = PatternView {
            revision: 1,
            table_mm: [120.0, 80.0],
            pieces: vec![PatternPieceView {
                id: PieceId(1),
                at_mm: [10.0, 20.0],
                stale: false,
                issue: None,
                tight_pct: 0.0,
                loose_pct: 0.0,
                outline: Span {
                    offset: 0,
                    count: 5,
                },
                edges: vec![
                    edge(3, 0, 2, PatternEdgeKind::Seam),
                    edge(7, 1, 2, PatternEdgeKind::Free),
                    edge(3, 2, 3, PatternEdgeKind::Seam),
                ],
                cut_line: Span::default(),
                notches: Span::default(),
                grain: Span::default(),
                unfolded: Span::default(),
                copies: crate::pieces::Copies::One,
                refused: None,
            }],
            seams: Vec::new(),
            pages: None,
            fabric: None,
            sewing: Vec::new(),
            closed_around: false,
            entry: None,
            closures: Vec::new(),
            closure_edges: Vec::new(),
            closure_marks: Vec::new(),
            slits: Vec::new(),
            slit_edges: Vec::new(),
            slit_marks: Vec::new(),
            waist: Vec::new(),
            bands: Vec::new(),
            band_edges: Vec::new(),
            extras: Vec::new(),
            band_notches: Vec::new(),
            faceable: Vec::new(),
            flounces: Vec::new(),
            flounce_edges: Vec::new(),
            facings: Vec::new(),
            facing_edges: Vec::new(),
            collarable: Vec::new(),
            collars: Vec::new(),
            collar_edges: Vec::new(),
            cuffable: Vec::new(),
            cuffs: Vec::new(),
            cuff_edges: Vec::new(),
            elastics: Vec::new(),
            elastic_edges: Vec::new(),
            pockets: Vec::new(),
            pocket_edges: Vec::new(),
            pocket_marks: Vec::new(),
            laps: Vec::new(),
            spare_openings: Vec::new(),
            flies: Vec::new(),
        };
        (view, geometry)
    }

    fn key(curve: u32) -> EdgeKey {
        EdgeKey {
            piece: PieceId(1),
            curve: CurveId(curve),
        }
    }

    #[test]
    fn distance_is_signed_by_the_side_of_the_seam_line() {
        let (view, geometry) = rectangle();
        let d = |curve, x, y| seam_distance(&view, &geometry, key(curve), DVec2::new(x, y));
        // Below the bottom (line 7): outside.
        assert_eq!(d(7, 60.0, 82.0), Some(12.0));
        assert_eq!(d(7, 60.0, 60.0), Some(-10.0));
        // Line 3: left side and right side, then top.
        assert_eq!(d(3, 4.0, 40.0), Some(6.0));
        assert_eq!(d(3, 115.0, 40.0), Some(5.0));
        assert_eq!(d(3, 60.0, 17.0), Some(3.0));
        assert_eq!(d(3, 60.0, 25.0), Some(-5.0));
        // The convex corner at the top right, from outside along the diagonal: outside.
        let corner = d(3, 113.0, 17.0).unwrap();
        assert!((corner - 18.0_f64.sqrt()).abs() < 1e-12, "{corner}");
        // Inside, nearest the same corner: inside.
        assert!(d(3, 108.0, 22.0).unwrap() < 0.0);
        // A piece or a line not on the table.
        assert_eq!(d(9, 0.0, 0.0), None);
        let other = EdgeKey {
            piece: PieceId(2),
            curve: CurveId(3),
        };
        assert_eq!(seam_distance(&view, &geometry, other, DVec2::ZERO), None);
    }

    #[test]
    fn the_pieces_of_fabric_along_a_hem() {
        let (mut view, _) = rectangle();
        let gathered = |_| false;
        let copies = |view: &PatternView, gathered: &dyn Fn(PieceId) -> bool| -> f64 {
            line_pieces(view, CurveId(7), gathered).map(|p| p.1).sum()
        };
        // No hem: none.
        assert_eq!(copies(&view, &gathered), 0.0);
        view.pieces[0].edges[1].hem = true;
        assert_eq!(copies(&view, &gathered), 1.0);
        view.pieces[0].copies = crate::pieces::Copies::MirroredPair;
        let mut other = view.pieces[0].clone();
        other.id = PieceId(2);
        other.copies = crate::pieces::Copies::One;
        other.edges[0].kind = PatternEdgeKind::Fold;
        view.pieces.push(other);
        assert_eq!(copies(&view, &gathered), 4.0);
        // A piece with "Arriccia" on does not turn with the fan.
        assert_eq!(copies(&view, &|p| p == PieceId(2)), 2.0);
    }

    #[test]
    fn hems_of_an_edge() {
        let (mut view, _) = rectangle();
        assert_eq!(edge_is_hem(&view, key(7)), Some(false));
        view.pieces[0].edges[1].hem = true;
        assert_eq!(edge_is_hem(&view, key(7)), Some(true));
        assert_eq!(edge_is_hem(&view, key(3)), Some(false));
        assert!(edge_is_hem(&view, key(4)).is_none());
    }

    #[test]
    fn steps_and_bounds() {
        assert_eq!(dragged_allowance(10.0, 4.0, 4.4), 10.0);
        assert_eq!(dragged_allowance(10.0, 4.0, 9.6), 16.0);
        assert_eq!(dragged_allowance(10.0, 4.0, -30.0), 0.0);
        assert_eq!(dragged_allowance(10.0, 4.0, 300.0), MAX_ALLOWANCE_MM);
        assert_eq!(
            dragged_allowance(0.0, 0.0, -0.2).to_bits(),
            0.0_f64.to_bits()
        );
        assert_eq!(dragged_drop(0.0, 100.0, 112.0), 10.0);
        assert_eq!(dragged_drop(0.0, 100.0, 113.0), 15.0);
        assert_eq!(dragged_drop(400.0, 100.0, 0.0), 300.0);
        assert_eq!(dragged_drop(0.0, 100.0, 0.0), 0.0);
        assert_eq!(dragged_drop(0.0, 0.0, 1e6), MAX_DROP_MM);
    }

    #[test]
    fn the_handles_of_an_opening_and_its_ratios() {
        let (mut view, geometry) = rectangle();
        view.pieces[0].edges[1].len_mm = 100.0;
        // Line 7, the bottom from (0,50) to (100,50): its ends, outwards along it.
        let grip = |view: &PatternView, end| spread_grip(view, &geometry, key(7), end);
        let (at, dir, base) = grip(&view, EdgeEnd::Last).expect("a handle");
        assert_eq!((at, dir), (DVec2::new(110.0, 70.0), DVec2::X));
        let (at, dir, _) = grip(&view, EdgeEnd::First).expect("a handle");
        assert_eq!((at, dir), (DVec2::new(10.0, 70.0), -DVec2::X));
        // Already opened by 1.5: the length before the opening.
        view.pieces[0].edges[1].len_mm = 150.0;
        view.pieces[0].edges[1].spread = 1.5;
        assert_eq!(grip(&view, EdgeEnd::Last).map(|g| g.2), Some(100.0));
        assert_eq!(base, 100.0);
        // A dart has no handle.
        view.pieces[0].edges[1].kind = PatternEdgeKind::Dart;
        assert!(grip(&view, EdgeEnd::Last).is_none());

        // 100 mm of edge: 37 mm out is ×1.37, 9 mm snaps to ×1, the step is a hundredth.
        let r = |from, travel| dragged_spread(from, 100.0, travel);
        assert!((r(1.0, 37.0) - 1.37).abs() < 1e-12);
        assert_eq!(r(1.0, 9.0), 1.0);
        assert_eq!(r(1.0, -50.0), 1.0);
        assert_eq!(r(1.0, 1e6), MAX_SPREAD);
        assert!((r(1.0, 12.3) - 1.12).abs() < 1e-12);
        // The value of the document holds the finger at the `down`, on the grid or not.
        assert_eq!(r(2.345, 3.9), 2.345);
        assert_eq!(r(2.345, -4.0), 2.345);
        assert!((r(2.345, 4.1) - 2.39).abs() < 1e-12);
    }

    #[test]
    fn the_fan_of_a_hem_follows_the_finger_and_snaps() {
        // A hem of 200 mm, 5° closed, 35° at ×2: 30° per unit of ratio, 0.15° per mm; on a
        // line of two pieces of fabric (a piece on the fold), so the garment turns by a
        // quarter at 45°.
        let drag = FanDrag::new(5.0, 5.0, Some((2.0, 35.0)), 200.0, &[(5.0, 2.0)]);
        assert!((drag.per_mm - 0.15).abs() < 1e-12);
        let f = |drag, travel| dragged_fan(drag, travel);
        assert_eq!(f(drag, 3.0), FanMove::Hold);
        // Within 10 mm (1.5°) of closed, closed; beyond, by steps of a tenth of a degree.
        assert_eq!(f(drag, 9.0), FanMove::Set(None));
        assert_eq!(f(drag, -30.0), FanMove::Set(None));
        let FanMove::Set(Some(deg)) = f(drag, 100.0) else {
            panic!("open")
        };
        assert!((deg - 20.0).abs() < 1e-9, "{deg}");
        let FanMove::Set(Some(deg)) = f(drag, 108.0) else {
            panic!("open")
        };
        assert_eq!(
            deg.to_bits(),
            21.2_f64.to_bits(),
            "a tenth to the bit: {deg}"
        );
        // 45° is 266.7 mm out: caught from 256.7 to 276.7 mm.
        assert_eq!(f(drag, 257.0), FanMove::Set(Some(45.0)));
        assert_eq!(f(drag, 276.0), FanMove::Set(Some(45.0)));
        assert_ne!(f(drag, 278.0), FanMove::Set(Some(45.0)));
        // From 90°: back by the travel, and never beyond 360°.
        let open = FanDrag {
            from_deg: 90.0,
            ..drag
        };
        assert_eq!(f(open, -2.0), FanMove::Hold);
        assert_eq!(f(open, -300.0), FanMove::Set(Some(45.0)));
        assert_eq!(f(open, 1e6), FanMove::Set(Some(MAX_FAN_DEG)));
        // A piece that cannot say how it opens moves by the default rate.
        let blind = FanDrag::new(5.0, 5.0, None, 200.0, &[(5.0, 2.0)]);
        assert!((blind.per_mm - FAN_PER_RATIO_DEG / 200.0).abs() < 1e-12);
        let flat = FanDrag::new(5.0, 5.0, Some((2.0, 5.5)), 200.0, &[(5.0, 2.0)]);
        assert_eq!(flat.per_mm, blind.per_mm);
        // Four pieces of fabric (four halves on the fold): a quarter of the garment at 22.5°,
        // the whole circle at 90°, nothing past it; one whole piece: at 90°, 180°…
        let four = FanDrag::new(5.0, 5.0, Some((2.0, 35.0)), 200.0, &[(5.0, 4.0)]);
        assert_eq!(f(four, 115.0), FanMove::Set(Some(22.5)));
        assert_eq!(f(four, 560.0), FanMove::Set(Some(90.0)));
        assert_ne!(f(four, 860.0), FanMove::Set(Some(135.0)));
        let one = FanDrag::new(5.0, 5.0, Some((2.0, 35.0)), 200.0, &[(5.0, 1.0)]);
        assert_ne!(f(one, 266.0), FanMove::Set(Some(45.0)));
        assert_eq!(f(one, 566.0), FanMove::Set(Some(90.0)));
        assert_eq!(f(one, 1166.0), FanMove::Set(Some(180.0)));
    }

    #[test]
    fn the_garment_snaps_where_its_true_turn_does() {
        // The review of stage C at size 54: front 25.8°, back 7.1° closed, both mirrored.
        let line = [(25.8, 2.0), (7.1, 2.0)];
        let f = wheel_snap(&line, 90.0).expect("a quarter");
        let turn = |f: f64| line.iter().map(|&(b, c)| c * b.max(f)).sum::<f64>();
        assert!((turn(f) - 90.0).abs() < 1e-9, "{f}");
        // The front stays closed: 2 × 25.8 + 2 × 19.2.
        assert!((f - 19.2).abs() < 1e-9, "{f}");
        for k in 2..=4 {
            let wheel = 90.0 * f64::from(k);
            let f = wheel_snap(&line, wheel).expect("opens");
            assert!((turn(f) - wheel).abs() < 1e-9, "{wheel}: {f}");
            assert!((f - wheel / 4.0).abs() < 1e-9, "every piece opens: {f}");
        }
        // Closed it already turns by 65.8°: nothing at 45°, and none of no use.
        assert_eq!(wheel_snap(&line, 45.0), None);
        assert_eq!(wheel_snap(&[(100.0, 4.0)], 360.0), None);
        assert_eq!(
            wheel_snap(&[(0.0, 1.0)], 720.0),
            None,
            "beyond 360° a piece"
        );
        // No piece: one piece of fabric.
        assert_eq!(wheel_snap(&[], 90.0), Some(90.0));
        // Two bases alike.
        let f = wheel_snap(&[(10.0, 1.0), (10.0, 1.0), (1.0, 2.0)], 30.0).expect("opens");
        assert!((f - 5.0).abs() < 1e-9, "{f}");
        // The drag snaps to it.
        let drag = FanDrag::new(7.1, 7.1, Some((2.0, 37.1)), 200.0, &line);
        assert_eq!(drag.snaps[0], wheel_snap(&line, 90.0));
        let travel = (drag.snaps[0].unwrap() - 7.1) / drag.per_mm;
        assert_eq!(dragged_fan(drag, travel + 3.0), FanMove::Set(drag.snaps[0]));
    }

    #[test]
    fn a_fan_that_does_not_fit_stops_at_the_last_that_does() {
        let piece = PieceId(4);
        let refusal = |most| FanRefusal {
            piece,
            why: crate::update::SpreadProblem::Turn,
            most,
        };
        // Everything up to 85.83° fits, and the piece says so.
        let mut asked = 0;
        let mut turn = |deg: f64| {
            asked += 1;
            (deg > 85.83).then(|| refusal(Some(85.83)))
        };
        assert_eq!(fitted_fan(Some(45.0), Some(80.0), &mut turn), Some(80.0));
        assert_eq!(fitted_fan(Some(45.0), Some(90.0), &mut turn), Some(85.8));
        assert_eq!(asked, 3, "one try below what the piece says");
        // A crossing says nothing: by bisection, to a tenth.
        let crossing = |deg: f64| {
            (deg > 61.27).then_some(FanRefusal {
                why: crate::update::SpreadProblem::Crossing,
                ..refusal(None)
            })
        };
        assert_eq!(fitted_fan(Some(45.0), Some(90.0), crossing), Some(61.2));
        assert_eq!(fitted_fan(None, Some(90.0), crossing), Some(61.2));
        // Two pieces: the other one stops first, below what the first says.
        let two = |deg: f64| {
            if deg > 85.83 {
                Some(refusal(Some(85.83)))
            } else {
                (deg > 70.05).then(|| refusal(None))
            }
        };
        assert_eq!(fitted_fan(Some(45.0), Some(90.0), two), Some(70.0));
        // Narrower and closed always go, also from a fan that does not fit; nothing fits
        // beyond the start: the start stays.
        let none = |_| Some(refusal(None));
        assert_eq!(fitted_fan(Some(120.0), Some(90.0), none), Some(90.0));
        assert_eq!(fitted_fan(Some(120.0), None, none), None);
        assert_eq!(fitted_fan(Some(120.0), Some(130.0), none), Some(120.0));
        assert_eq!(fitted_fan(None, Some(30.0), none), None);
    }

    #[test]
    fn a_fan_dragged_in_stops_where_a_hem_would_be_lost() {
        let lost = |least: f64| move |deg: Option<f64>| deg.is_none_or(|deg| deg < least);
        let near = |fan: Option<f64>, deg: f64| (fan.expect("a fan") - deg).abs() < 1e-9;
        assert_eq!(narrowed_fan(Some(22.5), Some(9.0), lost(4.0)), Some(9.0));
        assert!(near(narrowed_fan(Some(22.5), Some(1.0), lost(4.0)), 4.0));
        // Closed only is lost: the narrowest fan there is.
        assert!(near(narrowed_fan(Some(22.5), None, lost(0.0)), 0.1));
        assert_eq!(narrowed_fan(Some(22.5), None, |_| false), None);
        // Nothing narrower holds: it stays.
        assert_eq!(narrowed_fan(Some(4.0), None, lost(4.0)), Some(4.0));
        assert_eq!(narrowed_fan(None, None, |_| true), None);
    }

    #[test]
    fn a_drop_that_does_not_fit_stops_at_the_last_that_does() {
        let piece = PieceId(4);
        // Everything up to 535 mm fits.
        let limit = |mm: f64| (mm > 535.0).then_some(piece);
        assert_eq!(fitted_drop(100.0, 400.0, limit), (400.0, None));
        assert_eq!(fitted_drop(100.0, 900.0, limit), (535.0, Some(piece)));
        assert_eq!(fitted_drop(520.0, 545.0, limit), (535.0, Some(piece)));
        assert_eq!(fitted_drop(530.0, 540.0, limit), (535.0, Some(piece)));
        assert_eq!(fitted_drop(535.0, 540.0, limit), (535.0, Some(piece)));
        // Shorter always goes, also from a drop that does not fit.
        assert_eq!(fitted_drop(900.0, 600.0, limit), (600.0, None));
        // Nothing fits beyond the start: the start stays.
        assert_eq!(fitted_drop(0.0, 10.0, |_| Some(piece)), (0.0, Some(piece)));
    }
}
