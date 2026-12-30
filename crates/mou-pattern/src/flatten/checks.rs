//! What can be wrong with a flattened piece (D35, step 4).
//!
//! In order of gravity:
//!
//! 1. **Turned over.** A triangle whose image is clockwise, or has no area:
//!    the fabric would be folded over there. Slivers do not count (below).
//! 2. **Overlap.** The piece covers a part of the table twice: it cannot be
//!    cut out of one layer of fabric.
//! 3. **Rim off.** A stretch of the rim is not as long as the line on the
//!    body: the seam would not close.
//! 4. **Tight.** The rim is true, but somewhere inside the pattern is
//!    shorter than the body by more than [`TIGHT_LIMIT`]: the fabric does
//!    not reach, and pulls. The piece wants a dart there.
//! 5. **Snug.** The same, by less: between [`TIGHT_NOTE`] and
//!    [`TIGHT_LIMIT`]. The fabric pulls as it does in any close garment cut
//!    with no ease. A note, not a warning ([`FlattenIssue::is_warning`]).
//! 6. **Loose.** Somewhere inside the pattern is longer than the body: the
//!    fabric to spare makes a soft fold. Harmless: a note as well.
//!
//! The first two stop the print (D38); the others are shown.
//!
//! # Two levels of pulling (M2-F06)
//!
//! On the tailor's form the number [`tight`] of a piece is a continuum, not
//! two heaps (`docs/DECISIONS.md`, M2-F06a to M2-F06c): the front of a
//! bodice with its two darts pulls by 7–10%, with the waist dart alone by
//! 10–13%, with none by 18–20%, and four other ways of measuring put them
//! in the same order with no gap between. No one limit tells "fine" from
//! "wants a dart" with a margin on both sides. And with no ease a cloth
//! *does* pull over the bust: the reference garments are not at fault for
//! it. So there are two limits. Below [`TIGHT_NOTE`] nothing is said; from
//! there to [`TIGHT_LIMIT`] the piece is [`Snug`](FlattenIssue::Snug), a
//! note with the number; beyond, it is [`Tight`](FlattenIssue::Tight), the
//! warning. The measure is the one of D45, untouched.
//!
//! # Tight and loose (D45)
//!
//! The flattening is linear on a triangle, with singular values `σ1 ≥ σ2`
//! ([`super::distortion`]): the largest and the smallest factor by which a
//! length of the body changes on the way to the table. Fabric that is cut
//! flat and does not give can be let lie in a fold, but cannot be made
//! longer, so the two sides of 1 are not the same fault:
//!
//! - [`tight`]` = max(0, 1 − σ2)`: in the worst direction the pattern is
//!   this fraction *shorter* than the body. The fabric does not reach.
//! - [`loose`]` = max(0, σ1 − 1)`: in the worst direction the pattern is
//!   this fraction *longer* than the body. The fabric is left over.
//!
//! A triangle can be both (a saddle flattened with a true rim: short one
//! way, long across). A sliver is neither.
//!
//! The number of the piece, for each of the two, is the **mean over the
//! [`STRAIN_PATCH_MM2`] of fabric that have most of it**, weighted by area
//! on the body: the triangles are taken from the worst down until their
//! areas add up to the patch, the last one for the part that is wanted, and
//! `Σ value · area / patch` is the answer. A piece smaller than the patch
//! is taken whole. (In statistics: the mean of the upper tail, or
//! *superquantile*, of the value over the area; Rockafellar and Uryasev,
//! "Optimization of conditional value-at-risk", J. of Risk 2, 2000. Unlike
//! the value at the edge of the patch, a quantile, it changes continuously
//! when the triangles do, and it tells a patch that is short by 20% from
//! one that is short by 5%.) One triangle next to a cut says little: 1 mm²
//! at 90% moves the number by 0.04%.
//!
//! The patches of the two numbers are chosen apart, and need not be in one
//! place nor in one piece each: they are the worst fabric wherever it is.
//! The face given with each number is the one in the middle of its patch,
//! by area: a place to point at.
//!
//! # Along the threads (M2-F06a)
//!
//! The two numbers above take the fabric for a sheet that is as stiff one
//! way as another. A woven fabric is stiff along its threads and gives on
//! the bias: the threads turn on one another, the right angle between weft
//! and warp changes, and the cloth lies on a dome that way
//! ([`super::distortion`], "The weave"). [`weave_tight`] and
//! [`weave_loose`] are the same two questions asked of the weave of one
//! triangle. With `a`, `b` the factors of a length from the table to the
//! body along weft and warp, `d1 ≥ d2` those along the two diagonals of a
//! square of threads, and `s = sin` [`SHEAR_LIMIT_DEG`]:
//!
//! - `weave_tight = max(0, 1 − 1/a, 1 − 1/b, 1 − √(1 + s) / d1)`: the
//!   fraction of its way on the body that a thread does not reach (a thread
//!   does not get longer), or that the long diagonal does not reach once
//!   the threads have turned as far as they go for nothing (`√(1 + s)` is
//!   that diagonal, of threads that keep their length).
//! - `weave_loose = max(0, 1/a − 1, 1/b − 1, √(1 − s) / d2 − 1)`: the
//!   fraction by which a thread is longer than its way on the body, or the
//!   short diagonal is, turned as far as it goes.
//!
//! A shear below the limit is free; beyond it the weave is locked and the
//! bias counts as a thread would. Both are never more than [`tight`] and
//! [`loose`] of the same triangle (the singular values are the extremes
//! over every direction, these look at four), and equal to them when the
//! worst direction is a thread.
//!
//! **The warning does not read them.** Measured on the reference garments
//! (M2-F06a, `docs/DECISIONS.md`): on the flattening as it is, whose inside
//! is the most nearly isometric one and not the one a cloth would take, the
//! threads of the bodice front are short by 5.8–8.4% where the sheet is by
//! 6.9–9.6% (around the bust the worst direction turns all the way round,
//! and somewhere it is a thread), and no limit within 3–6% keeps the
//! reference garments below three quarters of it. They are here, tested,
//! for the measurement (`form_probe` of `mou-core`) and for what comes
//! next: the same two questions asked of an inside laid as a cloth lies.
//!
//! # Slivers
//!
//! A line that passes a hair from a vertex leaves triangles a micron tall
//! (M2-T13). They hold no fabric: whether one is turned over, or stretched a
//! hundred times, says nothing about the pattern, and it must not stop a
//! print. A triangle lower than [`SLIVER_HEIGHT_MM`] on the body is left
//! out of every check.
//!
//! # Overlap
//!
//! With no triangle turned over, the piece covers a part of the table twice
//! exactly when its rim touches or crosses itself. That is decided exactly
//! ([`mou_math::orient2d`]), and nearly always the answer is no. But the two
//! lips of a dart drawn where the body is flat come back side by side,
//! touching, and cross each other by the rounding of the last bit: so a rim
//! that touches itself is then asked *how deep* the overlap is. Points just
//! inside the rim, [`OVERLAP_SLACK_MM`] in, are counted: one that the rim
//! winds around twice is fabric on fabric, deeper than the slack.

use std::ops::Range;

use glam::{DVec2, DVec3};
use mou_math::orient2d;

use super::arap::Link;
use super::distortion::Weave;

/// A stretch of the rim may differ from the line on the body by this, mm
/// (D35).
pub const RIM_TOL_MM: f64 = 0.3;
/// Or by this fraction of its length, if that is more (D35).
pub const RIM_TOL_REL: f64 = 0.001;

/// A triangle lower than this on the body, mm, is a sliver: no fabric.
pub const SLIVER_HEIGHT_MM: f64 = 0.05;
/// A triangle with its three corners on a line that is kept straight
/// ([`FlatShape`](super::FlatShape)) is flattened to nothing, whatever it
/// was: an ear between the line and one of its chords. Lower than this on
/// the body, mm, it has no fabric in it either, as a sliver: it is the
/// wobble of a line that runs along a row of vertices of the body and
/// leaves it by hundredths of a millimetre (0.1 mm at the most on the
/// centre lines of the reference garments, at nine sizes). Higher, the line
/// was not straight on the body to begin with, fabric is lost, and the
/// piece says so as it does for a triangle turned over. As much as a
/// stretch of the rim may be off ([`RIM_TOL_MM`]).
pub const STRAIGHT_EAR_MM: f64 = 0.3;

/// A rim that overlaps itself by less than this, mm, does not overlap: the
/// width of a pencil line.
pub const OVERLAP_SLACK_MM: f64 = 0.05;
/// Two edges of the rim that meet at less than this from pointing opposite
/// ways (radians, about: the length of the sum of their normals) are the
/// rim turning straight back: [`OVERLAP_SLACK_MM`] from such a corner the
/// two are a twentieth of a micron apart, far less than can be told.
const TURN_BACK: f64 = 1e-3;

/// A piece whose [`FlatPiece::tight`](super::FlatPiece::tight) is more than
/// this is worth a note ([`FlattenIssue::Snug`]): 4%, 2 mm missing over
/// 5 cm, the tolerance of a seam. It is also the least ease of a close
/// garment (4 cm on a bust of 90–100): fabric with no ease that is short by
/// less is not worth a word. The value D45 gave to the warning; since
/// M2-F06 it is where the note begins.
///
/// To be confirmed, with [`TIGHT_LIMIT`], by the fitting in cloth at the
/// end of M2.
pub const TIGHT_NOTE: f64 = 0.04;

/// A piece whose [`FlatPiece::tight`](super::FlatPiece::tight) is more than
/// this wants a dart ([`FlattenIssue::Tight`], the warning): 12%, 6 mm
/// missing over 5 cm, three times the ease of a close garment.
///
/// Set on the tailor's form at sizes 38, 44, 54 (M2-F06,
/// `docs/DECISIONS.md`): the classic front of a bodice, two darts stopped
/// 15 mm from the bust point, pulls by 9.6 / 6.8 / 7.2% and is a garment
/// that is sewn and worn; the same front with no dart pulls by 20.4 / 17.9
/// / 20.0%, half as much again as the limit; with the waist dart alone, 12.6
/// / 9.7 / 11.5%, it sits astride it. There is no gap in these numbers for
/// a limit to stand in with a margin on both sides: this one is put where
/// no reference garment has a warning and a front with no dart has one at
/// every size.
///
/// To be confirmed, with [`TIGHT_NOTE`], by the fitting in cloth at the
/// end of M2: if the reference bodice cut with no ease cannot be worn, the
/// limit comes down; if a front with one dart can, it stays.
pub const TIGHT_LIMIT: f64 = 0.12;

/// A piece whose [`FlatPiece::loose`](super::FlatPiece::loose) is more than
/// this has fabric to spare worth a note: 10%, 5 mm over 5 cm, the smallest
/// fold one can pinch (half a dart of 1 cm). First value of D45.
pub const LOOSE_LIMIT: f64 = 0.10;

/// The numbers of a piece are means over this much fabric, mm²: a square of
/// 5 cm. Below that the tip of a dart is pressed flat with the iron, and
/// every dart has one. The value of D45, kept by M2-F06.
pub const STRAIN_PATCH_MM2: f64 = 2500.0;

/// A woven fabric shears by this angle, degrees, for nothing: the right
/// angle between weft and warp becomes 80° or 100° and the cloth still lies
/// smooth. Beyond it the threads jam against one another and the bias
/// counts as a thread ([`weave_tight`]).
///
/// A cautious value. The plan allows 10° (`docs/plans/M2-forma.md`, R1);
/// the shear of an apparel fabric is measured up to 8° because that is what
/// it sees in wear (the shear test of the Kawabata system: Kawabata, "The
/// standardization and analysis of hand evaluation", 1980); the working
/// figure for a plain cotton is 10° to 15° before it wrinkles, and a loose
/// weave takes far more. It is a property of the fabric: M3 reads it from
/// there.
pub const SHEAR_LIMIT_DEG: f64 = 10.0;

/// `sin` of [`SHEAR_LIMIT_DEG`] (checked by a test).
const SHEAR_LIMIT_SIN: f64 = 0.173_648_177_666_930_33;

/// How many of the worst faces are looked at first to make up the patch:
/// 25 cm² of the triangles of a body (some 50 mm² each) are about fifty.
const PATCH_HEAD: usize = 128;

/// What is wrong with a flattened piece: the gravest of what was found.
/// See the [module docs](self).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FlattenIssue {
    /// `faces` triangles are turned over, slivers apart; `face` is the
    /// first of them.
    Flipped { faces: u32, face: u32 },
    /// The piece covers a part of the table twice.
    Overlap,
    /// Rim arc `arc` differs from the line on the body by `mm` (flat minus
    /// body), beyond the tolerance; it is the one that differs most.
    EdgeOff { arc: u32, mm: f64 },
    /// The rim is true, but around face `face` the pattern is shorter than
    /// the body by `short` (0.15: fifteen percent), more than
    /// [`TIGHT_LIMIT`]: the fabric pulls, and a dart is wanted towards
    /// there. A warning. `short` and `face` are
    /// [`FlatPiece::tight`](super::FlatPiece::tight) and
    /// [`FlatPiece::tight_face`](super::FlatPiece::tight_face).
    Tight { face: u32, short: f32 },
    /// The same, by less: `short` (0.06: six percent) is more than
    /// [`TIGHT_NOTE`] and no more than [`TIGHT_LIMIT`]. Around face `face`
    /// the fabric pulls as much as it does in a close garment with no
    /// ease: fine for one, and a note, not a warning. `short` and `face`
    /// as for [`Tight`](Self::Tight).
    Snug { face: u32, short: f32 },
    /// Nothing pulls, but around face `face` the pattern is longer than the
    /// body by `slack` (0.12: twelve percent), more than [`LOOSE_LIMIT`]:
    /// the fabric to spare makes a soft fold. A note, not a warning.
    /// `slack` and `face` are
    /// [`FlatPiece::loose`](super::FlatPiece::loose) and
    /// [`FlatPiece::loose_face`](super::FlatPiece::loose_face).
    Loose { face: u32, slack: f32 },
}

impl FlattenIssue {
    /// Whether a piece with this cannot be cut at all (D38): turned over or
    /// overlapping.
    pub fn blocks_print(&self) -> bool {
        matches!(self, Self::Flipped { .. } | Self::Overlap)
    }

    /// Whether this is a fault of the pattern, to be shown as a warning:
    /// turned over, overlapping, a rim that is off, or
    /// [`Tight`](Self::Tight). [`Snug`](Self::Snug) and
    /// [`Loose`](Self::Loose) are notes: a close fit is not a fault, and
    /// fabric to spare does no harm.
    pub fn is_warning(&self) -> bool {
        match self {
            Self::Flipped { .. } | Self::Overlap | Self::EdgeOff { .. } | Self::Tight { .. } => {
                true
            }
            Self::Snug { .. } | Self::Loose { .. } => false,
        }
    }

    /// What the two numbers of a piece whose triangles and rim are in
    /// order say: [`Tight`](Self::Tight) beyond [`TIGHT_LIMIT`],
    /// [`Snug`](Self::Snug) beyond [`TIGHT_NOTE`], else
    /// [`Loose`](Self::Loose) beyond [`LOOSE_LIMIT`], else nothing. The
    /// limits themselves say nothing: a piece that pulls by exactly
    /// [`TIGHT_LIMIT`] is snug. `tight` and `loose`: each a number of the
    /// piece with its face, as [`FlatPiece`](super::FlatPiece) has them.
    ///
    /// Pulling comes before sparing, also as a note: it is the one that
    /// says where a dart would help.
    pub fn of_strain(tight: (f32, u32), loose: (f32, u32)) -> Option<Self> {
        let (short, face) = tight;
        let (slack, loose_face) = loose;
        if f64::from(short) > TIGHT_LIMIT {
            Some(Self::Tight { face, short })
        } else if f64::from(short) > TIGHT_NOTE {
            Some(Self::Snug { face, short })
        } else if f64::from(slack) > LOOSE_LIMIT {
            Some(Self::Loose {
                face: loose_face,
                slack,
            })
        } else {
            None
        }
    }
}

/// How wide a dart of a flattened piece is (M3-T37; review M2-1, point 4):
/// what is folded away when it is sewn. Read, and shown; never imposed.
///
/// A dart is an internal cut whose two lips follow each other on the rim
/// and meet at its apex ([`PieceMesh::is_dart_lip`]); the two lips are the
/// same points of the body, each twice, and the width at one of them is
/// the distance between its two copies on the table. A dart the flattening
/// holds closed (its lips would cross: `CLOSE_DAMPING` in
/// [`arap`](super::arap)) has a mouth of nothing and its widest point
/// somewhere along the lips.
///
/// [`PieceMesh::is_dart_lip`]: crate::piece::PieceMesh::is_dart_lip
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DartWidth {
    /// The rim arc ([`PieceMesh::rim_arcs`], by index) that is the lip
    /// running along the curve of the cut; the edge of the pattern a width
    /// is shown on.
    ///
    /// [`PieceMesh::rim_arcs`]: crate::piece::PieceMesh::rim_arcs
    pub arc: u32,
    /// The other lip ([`PieceMesh::dart_mate`] of `arc`).
    ///
    /// [`PieceMesh::dart_mate`]: crate::piece::PieceMesh::dart_mate
    pub mate: u32,
    /// Distance between the two lips where the dart meets the rest of the
    /// rim, the end of the cut away from its apex, mm.
    pub mouth_mm: f64,
    /// The largest distance between the two copies of a point of the dart,
    /// mm: never less than `mouth_mm`.
    pub widest_mm: f64,
}

/// A dart of the piece a job is flattening: its lips, and which of the
/// links between the lips are its.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct DartSpan {
    /// The lip that runs along the curve, and the other: rim arcs.
    pub arc: u32,
    pub mate: u32,
    /// Its links, in the order of the curve: one per point of the dart,
    /// the apex apart. Never empty.
    pub links: Range<usize>,
    /// Whether the mouth is the first of them (the curve runs from the
    /// mouth to the apex) and not the last.
    pub mouth_first: bool,
}

/// The widths of the darts `spans` with the piece at `uv`, into `out`
/// (cleared first). Nothing is searched: the links are the pairs of points
/// the flattening already keeps to hold the lips apart. A dart whose links
/// or vertices are not there is left out. Does not allocate once `out` has
/// held as many darts.
pub(super) fn dart_widths(
    spans: &[DartSpan],
    links: &[Link],
    uv: &[DVec2],
    out: &mut Vec<DartWidth>,
) {
    out.clear();
    let apart = |link: &Link| Some(uv.get(link.a as usize)?.distance(*uv.get(link.b as usize)?));
    for span in spans {
        let Some(own) = links.get(span.links.clone()) else {
            continue;
        };
        let mouth = if span.mouth_first {
            own.first()
        } else {
            own.last()
        };
        let Some(mouth_mm) = mouth.and_then(apart) else {
            continue;
        };
        // The apex is one vertex, 0 apart: it does not change the largest.
        let widest = own
            .iter()
            .try_fold(0.0_f64, |most, link| Some(most.max(apart(link)?)));
        let Some(widest_mm) = widest else {
            continue;
        };
        out.push(DartWidth {
            arc: span.arc,
            mate: span.mate,
            mouth_mm,
            widest_mm,
        });
    }
}

/// Buffers of the checks, reused.
#[derive(Debug, Default)]
pub(super) struct Scratch {
    /// The rim on the table.
    points: Vec<DVec2>,
    /// Edges of the rim by increasing smallest x.
    order: Vec<u32>,
    /// The faces that pull (or have to spare), each with how much, by
    /// decreasing value.
    worst: Vec<(f64, u32)>,
}

/// Height of the triangle `p` over its longest edge, mm; 0 if it has none.
pub(super) fn height(p: [DVec3; 3]) -> f64 {
    let twice = (p[1] - p[0]).cross(p[2] - p[0]).length();
    let longest = p[0]
        .distance_squared(p[1])
        .max(p[1].distance_squared(p[2]))
        .max(p[2].distance_squared(p[0]))
        .sqrt();
    if longest > 0.0 { twice / longest } else { 0.0 }
}

/// Triangles turned over by the flattening `uv`, slivers apart: how many,
/// and the first. `area`: per face, its area on the body, not positive for
/// a sliver (lower than [`SLIVER_HEIGHT_MM`], or an ear of a line kept
/// straight lower than [`STRAIGHT_EAR_MM`]).
pub(super) fn flipped(tris: &[[u32; 3]], area: &[f32], uv: &[DVec2]) -> Option<(u32, u32)> {
    let mut count = 0;
    let mut first = 0;
    for ((face, tri), &area) in (0u32..).zip(tris).zip(area) {
        // Also an area that is not a number: nothing to turn over.
        if area.is_nan() || area <= 0.0 {
            continue;
        }
        let q = tri.map(|v| uv[v as usize]);
        if orient2d(q[0], q[1], q[2]) > 0.0 {
            continue;
        }
        if count == 0 {
            first = face;
        }
        count += 1;
    }
    (count > 0).then_some((count, first))
}

/// The stretch of the rim that is farthest out of tolerance, with its
/// difference (flat minus body), mm. `lengths`: per stretch, on the body and
/// flat.
pub(super) fn rim_off(lengths: &[[f64; 2]]) -> Option<(u32, f64)> {
    let mut worst: Option<(u32, f64)> = None;
    for (arc, [body, flat]) in (0u32..).zip(lengths.iter().copied()) {
        let off = flat - body;
        let tolerance = RIM_TOL_MM.max(RIM_TOL_REL * body);
        // A length that is not a number is off, by any measure.
        let out = off.is_nan() || off.abs() > tolerance;
        if out && worst.is_none_or(|(_, w)| off.is_nan() || off.abs() > w.abs()) {
            worst = Some((arc, off));
        }
    }
    worst
}

/// How much shorter than the body the triangle with singular values
/// `sigma` (`σ1 ≥ σ2`) is on the table, in its worst direction, as a
/// fraction: `max(0, 1 − σ2)`. See the [module docs](self).
pub fn tight(sigma: [f64; 2]) -> f64 {
    (1.0 - sigma[1]).max(0.0)
}

/// How much longer than the body the triangle with singular values `sigma`
/// (`σ1 ≥ σ2`) is on the table, in its worst direction, as a fraction:
/// `max(0, σ1 − 1)`. See the [module docs](self).
pub fn loose(sigma: [f64; 2]) -> f64 {
    (sigma[0] - 1.0).max(0.0)
}

/// How much shorter than the body the weave `weave` of a triangle is on
/// the table, as a fraction of the length on the body: along the weft,
/// along the warp, or along the long diagonal once the threads have turned
/// by [`SHEAR_LIMIT_DEG`]; the largest of the three, never negative. Never
/// more than [`tight`] of the same triangle. See the [module docs](self).
pub fn weave_tight(weave: Weave) -> f64 {
    let [weft, warp] = weave.thread;
    let [long, _] = weave.bias();
    let reach = (1.0 + SHEAR_LIMIT_SIN).sqrt();
    (1.0 - 1.0 / weft.max(warp))
        .max(1.0 - reach / long)
        .max(0.0)
}

/// How much longer than the body the weave `weave` of a triangle is on the
/// table, as a fraction of the length on the body: along the weft, along
/// the warp, or along the short diagonal once the threads have turned by
/// [`SHEAR_LIMIT_DEG`]; the largest of the three, never negative. Never
/// more than [`loose`] of the same triangle. See the [module docs](self).
pub fn weave_loose(weave: Weave) -> f64 {
    let [weft, warp] = weave.thread;
    let [_, short] = weave.bias();
    let reach = (1.0 - SHEAR_LIMIT_SIN).sqrt();
    (1.0 / weft.min(warp) - 1.0)
        .max(reach / short - 1.0)
        .max(0.0)
}

impl Scratch {
    /// The mean of `value` over the [`STRAIN_PATCH_MM2`] of fabric where it
    /// is largest (over all of it, if the piece is smaller), weighted by
    /// area, and the face in the middle of that patch; `(0, 0)` if the
    /// value is zero everywhere. `area`: per face, on the body, mm²,
    /// not positive for a face that does not count (a sliver); `value`:
    /// per face, not negative. See the [module docs](self).
    ///
    /// The same bits for the same input: the faces are taken by decreasing
    /// value, equal values by index, and added up in that order.
    pub(super) fn worst_patch(&mut self, area: &[f32], value: impl Fn(u32) -> f64) -> (f32, u32) {
        let Ok(count) = u32::try_from(area.len()) else {
            return (0.0, 0);
        };
        // Only the faces that have some of it can be in the sum.
        self.worst.clear();
        let mut total = 0.0;
        let mut marked = 0.0;
        for (face, a) in (0..count).zip(area.iter().copied().map(f64::from)) {
            // An area that is not a number is left out as well.
            if a > 0.0 {
                total += a;
                let v = value(face);
                if v > 0.0 {
                    marked += a;
                    self.worst.push((v, face));
                }
            }
        }
        // A face in the list has an area: the patch is not empty.
        let patch = STRAIN_PATCH_MM2.min(total);
        let Some(&(_, first)) = self.worst.first() else {
            return (0.0, 0);
        };
        // By decreasing value, equal values by index: a total order, so
        // what follows does not depend on how the sort goes about it. The
        // patch is a small part of a large piece: the first `head` faces
        // are set apart (linear), and only those are sorted, if they cover
        // the patch; otherwise twice as many, and so on.
        let by_value = |a: &(f64, u32), b: &(f64, u32)| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1));
        let mut head = PATCH_HEAD.min(self.worst.len());
        loop {
            if head < self.worst.len() {
                self.worst.select_nth_unstable_by(head, by_value);
            }
            let reach: f64 = self.worst[..head]
                .iter()
                .map(|&(_, face)| f64::from(area[face as usize]))
                .sum();
            if head == self.worst.len() || reach >= patch {
                break;
            }
            head = (2 * head).min(self.worst.len());
        }
        self.worst.truncate(head);
        self.worst.sort_unstable_by(by_value);
        // The middle of the patch, or of the part of it that has any.
        let half = 0.5 * patch.min(marked);
        let mut covered = 0.0;
        let mut sum = 0.0;
        let mut middle = None;
        for &(v, face) in &self.worst {
            let a = f64::from(area[face as usize]).min(patch - covered);
            covered += a;
            sum += v * a;
            if middle.is_none() && covered >= half {
                middle = Some(face);
            }
            if covered >= patch {
                break;
            }
        }
        // A fraction: seven digits are more than it has.
        #[allow(clippy::cast_possible_truncation)]
        let mean = (sum / patch) as f32;
        (mean, middle.unwrap_or(first))
    }

    /// Whether the rim `rim` at `uv` covers a part of the table twice, by
    /// more than [`OVERLAP_SLACK_MM`]. See the [module docs](self).
    pub(super) fn overlaps(&mut self, rim: &[u32], uv: &[DVec2]) -> bool {
        self.points.clear();
        self.points.extend(rim.iter().map(|&v| uv[v as usize]));
        if self.points.len() < 3 || !self.touches_itself() {
            return false;
        }
        self.covered_twice()
    }

    /// Whether two edges of the rim that are not neighbours have a point in
    /// common. Exact.
    fn touches_itself(&mut self) -> bool {
        let points = &self.points;
        let count = points.len();
        let Ok(edges) = u32::try_from(count) else {
            return true;
        };
        let ends = |k: u32| (points[k as usize], points[(k as usize + 1) % count]);
        let min_x = |k: u32| {
            let (a, b) = ends(k);
            a.x.min(b.x)
        };
        // Sweep along x: an edge can only meet those that start before it
        // ends.
        self.order.clear();
        self.order.extend(0..edges);
        self.order
            .sort_unstable_by(|&a, &b| min_x(a).total_cmp(&min_x(b)).then(a.cmp(&b)));
        for (at, &i) in self.order.iter().enumerate() {
            let (a, b) = ends(i);
            let (right, low, high) = (a.x.max(b.x), a.y.min(b.y), a.y.max(b.y));
            for &j in &self.order[at + 1..] {
                let (c, d) = ends(j);
                if c.x.min(d.x) > right {
                    break;
                }
                if c.y.min(d.y) > high || c.y.max(d.y) < low {
                    continue;
                }
                // Neighbours share a vertex, and are meant to.
                let apart = i.abs_diff(j);
                if apart == 1 || apart == edges - 1 {
                    continue;
                }
                if segments_meet(a, b, c, d) {
                    return true;
                }
            }
        }
        false
    }

    /// Whether a point [`OVERLAP_SLACK_MM`] inside the rim is covered
    /// twice. The points tried: for every edge, three along it and one at
    /// its first vertex, each moved to the left of the rim, where the piece
    /// is. An edge shorter than the slack is passed over: it has no
    /// direction to speak of, and "inside" would be anywhere (its
    /// neighbours try the same place).
    fn covered_twice(&self) -> bool {
        let points = &self.points;
        let count = points.len();
        // The direction of an edge long enough to have one.
        let direction = |from: DVec2, to: DVec2| {
            let edge = to - from;
            (edge.length() >= OVERLAP_SLACK_MM).then(|| edge.normalize())
        };
        for k in 0..count {
            let before = points[(k + count - 1) % count];
            let (a, b) = (points[k], points[(k + 1) % count]);
            let Some(along) = direction(a, b) else {
                continue;
            };
            let inward = along.perp();
            for t in [0.25, 0.5, 0.75] {
                if self.winding(a.lerp(b, t) + OVERLAP_SLACK_MM * inward) >= 2 {
                    return true;
                }
            }
            // At the vertex: along the bisector of the corner, if it has
            // one.
            let Some(arriving) = direction(before, a) else {
                continue;
            };
            // A corner where the rim turns straight back (the apex of a
            // dart whose lips lie side by side) has no bisector: the sum
            // is then the rounding of the two directions, and a point
            // along it could fall between the lips, where the count means
            // nothing.
            let sum = inward + arriving.perp();
            if sum.length() < TURN_BACK {
                continue;
            }
            if self.winding(a + OVERLAP_SLACK_MM * sum.normalize()) >= 2 {
                return true;
            }
        }
        false
    }

    /// How many times the rim winds around `at`, counter-clockwise.
    fn winding(&self, at: DVec2) -> i32 {
        let points = &self.points;
        let count = points.len();
        let mut winding = 0;
        for k in 0..count {
            let (a, b) = (points[k], points[(k + 1) % count]);
            if a.y <= at.y {
                if b.y > at.y && orient2d(a, b, at) > 0.0 {
                    winding += 1;
                }
            } else if b.y <= at.y && orient2d(a, b, at) < 0.0 {
                winding -= 1;
            }
        }
        winding
    }
}

/// Whether the closed segments `ab` and `cd` have a point in common. Exact.
fn segments_meet(a: DVec2, b: DVec2, c: DVec2, d: DVec2) -> bool {
    let (o1, o2) = (orient2d(a, b, c), orient2d(a, b, d));
    let (o3, o4) = (orient2d(c, d, a), orient2d(c, d, b));
    let opposite = |p: f64, q: f64| (p > 0.0 && q < 0.0) || (p < 0.0 && q > 0.0);
    if opposite(o1, o2) && opposite(o3, o4) {
        return true;
    }
    // A point in line with a segment is on it when it is in its box.
    let within = |p: DVec2, q: DVec2, r: DVec2| {
        r.x >= p.x.min(q.x) && r.x <= p.x.max(q.x) && r.y >= p.y.min(q.y) && r.y <= p.y.max(q.y)
    };
    (o1 == 0.0 && within(a, b, c))
        || (o2 == 0.0 && within(a, b, d))
        || (o3 == 0.0 && within(c, d, a))
        || (o4 == 0.0 && within(c, d, b))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(side: f64) -> Vec<DVec2> {
        vec![
            DVec2::ZERO,
            DVec2::new(side, 0.0),
            DVec2::new(side, side),
            DVec2::new(0.0, side),
        ]
    }

    fn overlaps(points: &[DVec2]) -> bool {
        let rim: Vec<u32> = (0..u32::try_from(points.len()).expect("few")).collect();
        Scratch::default().overlaps(&rim, points)
    }

    #[test]
    fn segments_that_meet() {
        let p = DVec2::new;
        assert!(segments_meet(
            p(0.0, 0.0),
            p(2.0, 2.0),
            p(0.0, 2.0),
            p(2.0, 0.0)
        ));
        assert!(!segments_meet(
            p(0.0, 0.0),
            p(1.0, 1.0),
            p(2.0, 0.0),
            p(3.0, 5.0)
        ));
        // An end on the other segment; two segments in line that share a
        // part; two in line that do not.
        assert!(segments_meet(
            p(0.0, 0.0),
            p(2.0, 0.0),
            p(1.0, 0.0),
            p(1.0, 3.0)
        ));
        assert!(segments_meet(
            p(0.0, 0.0),
            p(2.0, 0.0),
            p(1.0, 0.0),
            p(5.0, 0.0)
        ));
        assert!(!segments_meet(
            p(0.0, 0.0),
            p(2.0, 0.0),
            p(3.0, 0.0),
            p(5.0, 0.0)
        ));
    }

    #[test]
    fn a_simple_rim_does_not_overlap() {
        assert!(!overlaps(&square(10.0)));
        // An L, counter-clockwise.
        let p = DVec2::new;
        assert!(!overlaps(&[
            p(0.0, 0.0),
            p(20.0, 0.0),
            p(20.0, 5.0),
            p(5.0, 5.0),
            p(5.0, 20.0),
            p(0.0, 20.0),
        ]));
    }

    /// A C whose two arms are brought together, as the lips of a dart: `gap`
    /// between them, negative when they overlap.
    fn arms(gap: f64) -> Vec<DVec2> {
        let p = DVec2::new;
        vec![
            p(0.0, 0.0),
            p(30.0, 0.0),
            p(30.0, 10.0),
            p(10.0, 10.0),
            p(10.0, 10.0 + gap),
            p(30.0, 10.0 + gap),
            p(30.0, 20.0 + gap),
            p(0.0, 20.0 + gap),
        ]
    }

    #[test]
    fn lips_that_touch_are_not_an_overlap_and_lips_that_cross_are() {
        assert!(!overlaps(&arms(2.0)));
        // Side by side, and a rounding apart either way.
        assert!(!overlaps(&arms(0.0)));
        assert!(!overlaps(&arms(1e-12)));
        assert!(!overlaps(&arms(-1e-12)));
        // Less than the slack; more.
        assert!(!overlaps(&arms(-0.5 * OVERLAP_SLACK_MM)));
        assert!(overlaps(&arms(-3.0 * OVERLAP_SLACK_MM)));
        assert!(overlaps(&arms(-4.0)));
    }

    #[test]
    fn a_tip_into_the_other_arm_is_an_overlap() {
        let p = DVec2::new;
        // The C with its arms 2 mm apart, and a spike `tall` on the lower
        // one, towards the upper.
        let spike = |tall: f64| {
            let mut points = arms(2.0);
            points.splice(3..3, [p(21.0, 10.0), p(20.0, 10.0 + tall), p(19.0, 10.0)]);
            points
        };
        assert!(!overlaps(&spike(1.0)));
        // Through the edge by less than the slack, and by 3 mm.
        assert!(!overlaps(&spike(2.0 + 0.4 * OVERLAP_SLACK_MM)));
        assert!(overlaps(&spike(5.0)));
    }

    #[test]
    fn triangles_turned_over_count_unless_they_are_slivers() {
        let p3 = |x: f64, y: f64| DVec3::new(x, y, 0.0);
        // Two triangles of 10 mm and a sliver 0.01 mm tall.
        let pos = [
            p3(0.0, 0.0),
            p3(10.0, 0.0),
            p3(0.0, 10.0),
            p3(10.0, 10.0),
            p3(5.0, -0.01),
        ];
        let tris = [[0, 1, 2], [1, 3, 2], [0, 4, 1]];
        // As the job has them: the area of a sliver with a minus.
        let area: Vec<f32> = tris
            .iter()
            .map(|tri| {
                let p = tri.map(|v| pos[v]);
                let sign = if height(p) < SLIVER_HEIGHT_MM {
                    -1.0
                } else {
                    1.0
                };
                #[allow(clippy::cast_possible_truncation)]
                let area = (0.5 * (p[1] - p[0]).cross(p[2] - p[0]).length()) as f32;
                sign * area
            })
            .collect();
        let tris = tris.map(|tri| tri.map(|v| u32::try_from(v).expect("small")));
        let flat: Vec<DVec2> = pos.iter().map(|p| p.truncate()).collect();
        assert_eq!(flipped(&tris, &area, &flat), None);
        // The sliver turned over: no fabric, no fold.
        let mut uv = flat.clone();
        uv[4].y = 0.02;
        assert_eq!(flipped(&tris, &area, &uv), None);
        // A triangle with fabric turned over, and one flattened to a line.
        let mut uv = flat.clone();
        uv[3] = DVec2::new(2.0, 2.0);
        assert_eq!(flipped(&tris, &area, &uv), Some((1, 1)));
        uv[2] = DVec2::new(5.0, 0.0);
        uv[3] = DVec2::new(2.0, -2.0);
        assert_eq!(flipped(&tris, &area, &uv), Some((2, 0)));
        assert!(height([pos[0], pos[4], pos[1]]) < SLIVER_HEIGHT_MM);
        assert!((height([pos[0], pos[1], pos[2]]) - 100.0 / 200f64.sqrt()).abs() < 1e-12);
        assert_eq!(height([pos[0], pos[0], pos[0]]), 0.0);
    }

    #[test]
    fn the_rim_tolerance() {
        assert_eq!(rim_off(&[[100.0, 100.2], [500.0, 500.4]]), None);
        assert_eq!(rim_off(&[[100.0, 100.4], [500.0, 499.0]]), Some((1, -1.0)));
        assert_eq!(
            rim_off(&[[100.0, 100.4], [500.0, 500.4]]).map(|w| w.0),
            Some(0)
        );
        assert_eq!(rim_off(&[[100.0, f64::NAN]]).map(|w| w.0), Some(0));
    }

    #[test]
    fn tight_and_loose_of_a_triangle() {
        assert_eq!((tight([1.0, 1.0]), loose([1.0, 1.0])), (0.0, 0.0));
        // Shorter one way, longer across: both.
        assert!((tight([1.25, 0.5]) - 0.5).abs() < 1e-15);
        assert!((loose([1.25, 0.5]) - 0.25).abs() < 1e-15);
        // Shrunk all round is not loose; grown all round is not tight.
        assert_eq!(loose([0.9, 0.8]), 0.0);
        assert_eq!(tight([1.2, 1.1]), 0.0);
    }

    /// The weave with threads `weft`, `warp` and a shear of `degrees`.
    fn woven(weft: f64, warp: f64, degrees: f64) -> Weave {
        Weave {
            thread: [weft, warp],
            shear: degrees.to_radians().sin(),
        }
    }

    #[test]
    fn tight_and_loose_along_the_threads() {
        assert!((SHEAR_LIMIT_SIN - SHEAR_LIMIT_DEG.to_radians().sin()).abs() < 1e-16);
        let both = |w: Weave| (weave_tight(w), weave_loose(w));
        let close = |a: f64, b: f64| (a - b).abs() < 1e-12;
        assert_eq!(both(woven(1.0, 1.0, 0.0)), (0.0, 0.0));
        // The body 25% longer along the warp: the thread is short by a
        // fifth of its way. Shorter along the weft: 25% to spare.
        let (short, spare) = both(woven(0.8, 1.25, 0.0));
        assert!(close(short, 0.2) && close(spare, 0.25), "{short} {spare}");
        // The shear is free up to the limit, either way, however the
        // threads are; right at the limit too.
        for degrees in [-SHEAR_LIMIT_DEG, -4.0, 3.0, 9.99, SHEAR_LIMIT_DEG] {
            let (tight, loose) = both(woven(1.0, 1.0, degrees));
            assert!(tight < 1e-15 && loose < 1e-15, "{degrees}: {tight} {loose}");
        }
        // Beyond it the bias counts: at 30° the long diagonal of the
        // rhombus is √1.5 where the weave gives √(1 + sin 10°), the short
        // one √0.5 where it gives √(1 − sin 10°).
        let (short, spare) = both(woven(1.0, 1.0, 30.0));
        let limit = SHEAR_LIMIT_DEG.to_radians().sin();
        assert!(close(short, 1.0 - ((1.0 + limit) / 1.5).sqrt()), "{short}");
        assert!(close(spare, ((1.0 - limit) / 0.5).sqrt() - 1.0), "{spare}");
        assert_eq!(both(woven(1.0, 1.0, -30.0)), (short, spare));
        // It grows with the shear, and from nothing at the limit.
        let mut before = 0.0;
        for degrees in [10.5, 12.0, 20.0, 45.0, 80.0] {
            let tight = weave_tight(woven(1.0, 1.0, degrees));
            assert!(tight > before, "{degrees}");
            before = tight;
        }
        assert!(weave_tight(woven(1.0, 1.0, 10.5)) < 0.005);
        // A stretch of 8% along the bias and nothing across (a ring around
        // a dome, seen where it runs at 45° to the grain): the sheet is
        // short by 7.4%, the threads by half of that, and they turn by
        // 4.4°, less than the limit.
        let thread = f64::midpoint(1.08f64 * 1.08, 1.0).sqrt();
        let shear = (1.08f64 * 1.08 - 1.0) / (1.08 * 1.08 + 1.0);
        let on_bias = Weave {
            thread: [thread, thread],
            shear,
        };
        assert!((on_bias.shear_angle().to_degrees() - 4.4).abs() < 0.05);
        assert!(close(weave_tight(on_bias), 1.0 - 1.0 / thread));
        assert!((weave_tight(on_bias) - 0.0392).abs() < 1e-4);
        assert!((tight([1.0, 1.0 / 1.08]) - 0.0741).abs() < 1e-4);
    }

    mod weave_props {
        use super::super::super::distortion::{stretch, weave};
        use super::*;
        use proptest::prelude::*;

        fn triangles() -> impl Strategy<Value = ([DVec3; 3], [DVec2; 3])> {
            let c = || -100.0..100.0f64;
            let body = [(); 3].map(|()| [c(), c(), c()]);
            let table = [(); 3].map(|()| [c(), c()]);
            (body, table)
                .prop_map(|(p, q)| (p.map(DVec3::from_array), q.map(DVec2::from_array)))
                .prop_filter("triangles with some area, counter-clockwise", |(p, q)| {
                    let on_body = (p[1] - p[0]).cross(p[2] - p[0]).length();
                    let on_table = (q[1] - q[0]).perp_dot(q[2] - q[0]);
                    on_body > 1.0 && on_table > 1.0
                })
        }

        proptest! {
            /// The weave never asks for more than the sheet: the sheet
            /// looks at every direction, the weave at four, and lets the
            /// bias go some way for nothing.
            #[test]
            fn the_weave_is_never_worse_than_the_sheet((p, q) in triangles()) {
                let w = weave(p, q).expect("a triangle");
                let sigma = stretch(p, q).expect("a triangle").sigma;
                let (short, spare) = (weave_tight(w), weave_loose(w));
                prop_assert!(short >= 0.0 && spare >= 0.0);
                prop_assert!(short <= tight(sigma) + 1e-9, "{short} {}", tight(sigma));
                prop_assert!(
                    spare <= loose(sigma) * (1.0 + 1e-9) + 1e-9,
                    "{spare} {}", loose(sigma)
                );
            }

            /// A triangle stretched along a thread and across, the grain
            /// upright: the weave says what the sheet says.
            #[test]
            fn along_a_thread_the_weave_is_the_sheet(
                (_, q) in triangles(), weft in 0.5..2.0f64, warp in 0.5..2.0f64,
            ) {
                let p = q.map(|q| DVec3::new(weft * q.x, 3.0, -warp * q.y));
                // Seen from where the table is counter-clockwise.
                let p = [p[0], p[2], p[1]];
                let q = [q[0], q[2], q[1]];
                let w = weave(p, q).expect("a triangle");
                let sigma = stretch(p, q).expect("a triangle").sigma;
                prop_assert!((weave_tight(w) - tight(sigma)).abs() < 1e-9);
                prop_assert!((weave_loose(w) - loose(sigma)).abs() < 1e-9);
            }
        }
    }

    #[test]
    fn the_number_of_a_piece_is_the_mean_of_its_worst_patch() {
        let mut scratch = Scratch::default();
        let mut worst = |faces: &[(f64, f32)]| {
            let area: Vec<f32> = faces.iter().map(|f| f.1).collect();
            scratch.worst_patch(&area, |face| faces[face as usize].0)
        };
        // One small triangle with a lot, 2 000 mm² with a little, and the
        // rest of the patch from what comes next: the last face in part.
        let faces = [
            (0.5, 10.0),
            (0.02, 1000.0),
            (0.03, 1000.0),
            (0.01, 5000.0),
            (0.0, 5000.0),
        ];
        let (mean, face) = worst(&faces);
        let expected = (0.5 * 10.0 + 0.03 * 1000.0 + 0.02 * 1000.0 + 0.01 * 490.0) / 2500.0;
        assert!((f64::from(mean) - expected).abs() < 1e-7, "{mean}");
        // Half of the patch is reached in the second of them.
        assert_eq!(face, 1);
        // Less of it than the patch: the rest counts as zero, and the face
        // is in the middle of what there is.
        let (mean, face) = worst(&[(0.0, 9000.0), (0.1, 250.0), (0.2, 250.0), (0.3, 500.0)]);
        assert!((f64::from(mean) - 0.09).abs() < 1e-7, "{mean}");
        assert_eq!(face, 3);
        // A piece smaller than the patch: all of it.
        let (mean, _) = worst(&[(0.5, 10.0), (0.1, 20.0)]);
        assert!((f64::from(mean) - 7.0 / 30.0).abs() < 1e-7, "{mean}");
        // Many small faces, the patch far past the first ones looked at:
        // face `k` has 1 mm² and a value that grows with `k`.
        let many: Vec<(f64, f32)> = (0..6000).map(|k| (f64::from(k) * 1e-5, 1.0)).collect();
        let (mean, face) = worst(&many);
        // The 2 500 with most: 3 500 to 5 999, half of them from 4 750 up.
        assert!((f64::from(mean) - 0.047_495).abs() < 1e-7, "{mean}");
        assert_eq!(face, 4750);
        // Equal values: by index. Nothing anywhere, no faces, no area.
        assert_eq!(worst(&[(0.1, 2000.0), (0.1, 2000.0)]).1, 0);
        assert_eq!(worst(&[(0.0, 100.0), (0.0, 100.0)]), (0.0, 0));
        assert_eq!(worst(&[]), (0.0, 0));
        assert_eq!(worst(&[(0.3, 0.0), (0.3, f32::NAN)]), (0.0, 0));
    }

    #[test]
    fn what_is_a_warning_and_what_stops_a_print() {
        let issues = [
            FlattenIssue::Flipped { faces: 1, face: 0 },
            FlattenIssue::Overlap,
            FlattenIssue::EdgeOff { arc: 0, mm: 1.0 },
            FlattenIssue::Tight {
                face: 0,
                short: 0.15,
            },
            FlattenIssue::Snug {
                face: 0,
                short: 0.06,
            },
            FlattenIssue::Loose {
                face: 0,
                slack: 0.2,
            },
        ];
        let stops = issues.map(|issue| issue.blocks_print());
        assert_eq!(stops, [true, true, false, false, false, false]);
        let warns = issues.map(|issue| issue.is_warning());
        assert_eq!(warns, [true, true, true, true, false, false]);
    }

    #[test]
    #[allow(clippy::cast_possible_truncation)]
    fn the_two_levels_of_pulling() {
        // The limits are fractions with a meaning, in order.
        const { assert!(0.0 < TIGHT_NOTE && TIGHT_NOTE < TIGHT_LIMIT && TIGHT_LIMIT < 1.0) };
        let of =
            |short: f64, slack: f64| FlattenIssue::of_strain((short as f32, 7), (slack as f32, 9));
        assert_eq!(of(0.0, 0.0), None);
        assert_eq!(of(0.039, 0.099), None);
        // A limit itself says nothing more than what is below it.
        assert_eq!(of(f64::from(TIGHT_NOTE as f32), 0.0), None);
        assert!(matches!(
            of(f64::from(TIGHT_LIMIT as f32), 0.0),
            Some(FlattenIssue::Snug { face: 7, .. })
        ));
        assert_eq!(
            of(0.05, 0.0),
            Some(FlattenIssue::Snug {
                face: 7,
                short: 0.05
            })
        );
        assert_eq!(
            of(0.13, 0.0),
            Some(FlattenIssue::Tight {
                face: 7,
                short: 0.13
            })
        );
        // Sparing is said only when nothing pulls.
        assert_eq!(
            of(0.03, 0.2),
            Some(FlattenIssue::Loose {
                face: 9,
                slack: 0.2
            })
        );
        assert!(matches!(of(0.05, 0.2), Some(FlattenIssue::Snug { .. })));
        assert!(matches!(of(0.5, 0.2), Some(FlattenIssue::Tight { .. })));
        // A number that is not one says nothing.
        assert_eq!(of(f64::NAN, f64::NAN), None);
    }
}
