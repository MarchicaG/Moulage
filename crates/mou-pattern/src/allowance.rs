//! Seam allowances and the cutting line (D37).
//!
//! [`cut_line`] takes the outline of a piece (the **seam line**: what is
//! sewn) and one width for each of its edges, and writes the **cutting
//! line**: the closed polyline the fabric is cut along, which keeps the
//! seam line inside at the width asked for along each edge.
//! [`notch_marks`] carries the notches of the seams onto it.
//!
//! Everything is in the frame of the piece ([`PatternPiece`]): mm, y down,
//! the outline counter-clockwise as seen on the table. The cutting line
//! runs the same way and is closed (the last point is the first again). It
//! reaches outside the box of the piece: [`CutLine::bbox`] is its own.
//!
//! # What the cutting line is
//!
//! A union of shapes, made by `i_overlay` (D37):
//!
//! - the piece, with the mouth of every dart closed by its chord;
//! - for every segment of an edge with a width, the **strip**: the
//!   rectangle on the segment, as deep as the width;
//! - at every corner, what the rule of the corners below asks for;
//! - at the mouth of every dart, its **cap**.
//!
//! A union has no loops and absorbs the concavities by itself: where two
//! allowances run into each other (a slot narrower than twice the margin,
//! an armhole tighter than the margin) the cutting line is the outside of
//! both. If the allowances close a concavity around a hole, the hole is
//! filled: the cutting line is the outer boundary alone.
//!
//! No shape shrinks when a width grows, so the area inside the cutting
//! line never drops when a margin is made wider.
//!
//! The seam line never goes through `i_overlay`: it stays the outline, in
//! `f64`. The union is computed on a grid of [`GRID_MM`] (eight millionths
//! of a millimetre), fixed, so that the result does not depend on where the
//! piece is; its points are on that grid.
//!
//! # Corners
//!
//! Where two segments meet, their two offset lines (each at the width of
//! its edge) are continued, or cut short, **until they meet**: the rule of
//! the cutting table. With `τ` the turn at the corner and `w₁`, `w₂` the
//! two widths, the offset line of the first segment goes on past the corner
//! by `t₁ = (w₂ − w₁ cos τ) / sin τ`, and that of the second starts
//! `t₂ = (w₁ − w₂ cos τ) / sin τ` before it. For equal widths that is the
//! mitre, `w tan(τ/2)`.
//!
//! - **Convex corner of 90° or more, both `t ≥ 0`.** The mitre.
//! - **Acute corner** (D152). The point of the mitre is cut off, so that
//!   each margin ends where that of the piece it is sewn to does: see "The
//!   ends of a seam" below.
//! - **Convex corner, one `t < 0`** (an obtuse corner between a wide margin
//!   and a narrow one: a hem of 40 against a side seam of 10). The line of
//!   the narrow margin runs straight on through the wide one until it meets
//!   its line, and the wide one is cut along it: the side seam continues to
//!   the edge of the hem. This only holds for a true corner, a turn of at
//!   least [`CORNER_TURN_MIN_DEG`]; where two edges with different margins
//!   follow each other almost in line, the two lines would meet far away,
//!   and the cutting line **steps** from one width to the other at the
//!   joint instead, square to the edge.
//! - **Concave corner.** The strips overlap and the union shortens both
//!   lines to their meeting point. If one margin is so much wider than the
//!   other that its line does not reach the other (again only at a true
//!   corner), it is continued until it does, no farther than the end of
//!   the segment it runs along.
//!
//! - **Corner of a hem.** An edge the piece is above (its outward normal
//!   within 60° of the grain towards the feet, the test of
//!   [`hem`](crate::hem)) is turned up when the garment is finished, about
//!   its own seam line. At a corner it is the hem if the other edge faces
//!   down less than it does by [`HEM_OVER_SIDE_DEG`] or more: of two edges
//!   that face down alike (a hem that comes to a point) neither is turned
//!   onto the other, and a side that slants enough to face down itself is
//!   still a side next to a level hem. An edge that another piece is sewn
//!   to ([`Sewing::free`]) is never a hem: the waist of a bodice with a
//!   skirt below it faces down as a hem does, but its margin lies along
//!   that of the skirt, and its corners are those of a seam (D154). For the turned-up margin to lie on the garment, its
//!   end must be the **mirror image**, about the hem, of what it is turned
//!   onto: the cutting line of the edge that arrives at the hem (a side
//!   seam, a centre). So at a convex corner between such an edge and any
//!   other, whatever the two widths, the line of the other edge stops on
//!   the line of the hem, continued past the corner, and goes on from
//!   there mirrored about it down to the line of the margin of the hem. On
//!   a skirt that flares the margin of the hem narrows as the skirt does
//!   above the hem; where the other edge has no margin (a centre on the
//!   fold) the margin of the hem is cut along its mirror image. The
//!   direction of the other edge is that of its last
//!   [`HEM_TANGENT_SPAN_MM`], the stretch the margin is turned onto, and
//!   the rule holds while it leans no more than 40° from square to the hem
//!   ([`HEM_MIRROR_MIN_COS`]); beyond, the corner is one of the others. A
//!   hem without a margin is a corner like any other. Which corners are of a hem depends on the outline
//!   and on the seams, not on the widths: nothing jumps while a margin is
//!   dragged.
//!
//! # A stretch wider than its edge
//!
//! A slit at the hem folds back a facing along a part of its seam only. [`cut_line_wide`]
//! takes such stretches ([`Wide`]): along each the margin is the wider of its own and that of
//! the edge. Where it ends inside the edge the two follow each other in line, so the cutting
//! line steps square from one to the other; at a corner it is the margin of the edge there,
//! as any. The rest of the edge is cut as without it.
//!
//! # The ends of a seam
//!
//! Two pieces are sewn with their cut edges laid together, so along a seam
//! the cut edge must go past the end of the seam line by the same length
//! on both, the **overhang**. Where the line across the seam runs on from
//! one piece to the other (a neckline over the shoulder), the two corners
//! are `α` and `180° − α`. Under one margin `w` the mitre of the obtuse one
//! goes past the seam by `w tan(α/2)`, that of the acute one by `w cot(α/2)`:
//! 6 and 17 mm at a shoulder of 60° under 10. Matched by their cut edges,
//! the two pieces were sewn 11 mm out of place.
//!
//! So at an acute corner each of the two margins ends where that of a
//! corner of `180° − α` does, and the cutting line goes straight from the
//! end of one to the end of the other. Past the corner, along the edge with
//! the margin `w₁`, that is
//!
//! `e₁ = (w₂ − w₁ cos α) / sin α`, which is `w tan(α/2)` for equal margins,
//!
//! and the same with the two margins exchanged along the other. It is also
//! where the tailor's rule puts it, the line of the neighbouring edge
//! **mirrored** about the seam ("truing" the corner), so the allowance does
//! not stick out of the edge it is pressed onto: with equal margins at 60°
//! the straight cut is the mirrored line, and up to 90° it leaves a quarter
//! of the margin outside at most.
//!
//! - The rule treats the two edges alike, so nothing has to say which of
//!   two seams that meet at a corner is sewn first: each ends with the
//!   piece it is sewn to. This module does not know the order of the
//!   sewing.
//! - A corner between two **free** edges is cut the same way, on purpose
//!   (D154): their margins are turned under, and the straight cut is the
//!   one that does not stick out of the other edge once folded. The point
//!   of the mitre would only be trimmed off.
//! - **A narrow margin next to a seam** (D155). Where the neighbour's margin
//!   is less than `w₁ cos α`, `e₁` is negative: its line runs through the
//!   margin of the seam, down to nothing at the end of the stitching if the
//!   neighbour has none (a neckline that is bound). The margin of an edge
//!   that is sewn ([`Sewing::free`] says not) is not cut back so: it stays
//!   whole and ends **square at the end of the seam**, `e₁ = 0`, on both
//!   pieces. On the piece with the acute corner nothing of it is beyond the
//!   line of the neighbour; on the other a triangle is, as high as the
//!   margin and `w₁ cot α` wide at the most, which is trimmed along the
//!   neckline once the seam is sewn, as one trims any seam that is bound. The narrow margin goes round the
//!   acute corner as it would between two like it, or, if it is of a seam
//!   too, as far as its own `e₂`, one step below the cut edge of the wide
//!   one.
//! - **The margin is never cut into.** The strips of the two edges stay
//!   whole up to the corner, and the straight cut is no nearer to it than
//!   the narrower margin `w`: for that the two ends are at least
//!   `w tan(45° − α/4)` past it. With equal margins that takes over below
//!   60°, where `e₁` and `e₂` stay what they are at 60°: a corner of 20°
//!   does not grow a point of six centimetres.
//!
//! The limit: a piece does not know the corner of the one it is sewn to.
//! Where the line across the seam has an angle of `δ` on it, the two
//! overhangs differ by up to `w δ` (1.7 mm for 10° under 10 mm). And below
//! 60° the distance kept from the corner takes over also between equal
//! margins: the acute piece goes past the seam by more than the other, 2.5
//! mm at 45° under 10.
//! `crates/mou-core/tests/seam_ends_golden.rs` measures it on the reference
//! garments.
//!
//! In terms of shapes: at a true convex corner **no margin of one edge
//! goes beyond the line of the other**. The strips of each of the two
//! edges are cut by the offset line of the other, back from the corner
//! along that edge for as long as it comes to the line at 30° or more
//! (a strip that ran along the line would be cut all along), meets no
//! other corner, and for `TRIM_REACH_MM` at most. The line does not cut
//! the cut edge of a seam short of its end, nor that of any margin farther
//! back than the edge it belongs to is long (D155): it is moved out, parallel
//! to itself. A stretch of a millimetre without a margin would take a wide
//! margin away for `w / tan τ`, 70 mm for 40 at 30°. For a mitre the cut
//! takes nothing next to the corner. Which strips are cut depends on the
//! outline alone, and what is cut from one only shrinks when a width
//! grows: this is what keeps the area from dropping.
//!
//! # The fold
//!
//! An edge on the fold of the fabric ([`CentreKind::Fold`], given in
//! [`Allowances::centre`]) is not cut: the two layers are one piece there.
//! It has no margin, whatever width it is given, and the cutting line runs
//! along it. What is right at its two ends is what cutting the **whole
//! piece** from the open fabric would give, seen on one half: the piece
//! with its mirror image has there two edges that meet on the fold, with
//! the same margin, and their two lines meet on the fold too, by symmetry.
//! So
//!
//! - the margin of the edge next to the fold is continued, or cut short,
//!   **up to the line of the fold**, and its line stops there: opened, it
//!   goes on into its own mirror image, with the turn the seam line itself
//!   has on the centre and no step. Where the two edges come to the centre
//!   at an acute corner (the edge at less than 45° to the fold) the point is cut
//!   square, across the fold;
//! - a hem that comes to the fold is not turned onto anything there: its
//!   margin runs to the fold as it does on the whole piece. (A centre that
//!   is only an edge without a margin is still mirrored about the hem, as
//!   above.)
//! - **nothing is beyond the fold.** The fabric there is the other half
//!   of the piece. A margin that reaches across the line of the fold (next
//!   to its ends, or far from them, where the piece comes back towards
//!   the centre) is folded back: its mirror image goes into the union with
//!   it, as the margin of the other half does on the whole piece, and the
//!   union is cut along the line of the fold, all of it. What the margins
//!   close against the fold is a hole of the whole piece, and is filled
//!   as any hole. The points of the cutting line on the fold are on it
//!   exactly ([`CutLine::fold`] has the first and the
//!   last: where the fold of the paper pattern is laid on the fold of the
//!   fabric, a little longer than the fold of the seam line by the
//!   margins at its ends);
//! - a dart whose mouth is on the fold is not capped: the fold runs across
//!   its mouth and the dart, with its mirror image, is inside the piece.
//!
//! The fold is a straight line with the piece on one side of it
//! ([`fold_line`]): a piece that is not so has no cutting line
//! ([`AllowanceError::Fold`]).
//!
//! # The grid
//!
//! `i_overlay` rounds every point to its grid. Two shapes that only touch
//! along an edge, with a corner of one in the middle of the edge of the
//! other, may be left a step of the grid apart: a crack as deep as the
//! margin. So the shapes here either share their corners, to the bit (two
//! strips share the tip of their mitre; a strip cut by a line and its
//! neighbour cut by the same line get the same point on the edge they
//! share), or overlap by `SEAL_MM`, a micron: where a narrow margin
//! steps to a wide one, where the strips end on the stitching line of a
//! dart, where a cut stops between two strips. What comes back is tidied:
//! a point within two steps of the grid of the line through its neighbours
//! is dropped.
//!
//! # Darts
//!
//! The cutting line does not enter a dart: the fabric of the dart stays
//! and is folded. Its two lips are sewn together and the fold is pressed
//! to one side; for the raw edge of the folded dart to lie on the raw edge
//! of the seam it is caught in, the cutting line across the mouth must be
//! the **mirror image**, about the stitching line, of the cutting line
//! next to the dart on the side the fold is pressed to, and then the same
//! again mirrored about the fold: the *cap* of the dart (in English
//! pattern making, "truing the dart"). A straight line across the mouth,
//! which D37 asked for, leaves the fold short: by `(r + w) θ² / 4` for a
//! dart of angle `θ` and length `r` under a margin `w`, 1.5 mm on a skirt
//! dart, 5 mm on a bust dart. The plan is corrected here.
//!
//! The construction, at the mouth `A`, `B` of a dart (`A` is where the
//! outline enters the dart, `B` where it leaves it):
//!
//! - the **fold** is the perpendicular bisector of `AB`;
//! - the two **stitching lines** leave `A` and `B` along the lips, their
//!   direction measured over the last [`DART_AXIS_MM`] of each lip and made
//!   symmetric about the fold; each is continued through the allowance to
//!   the cutting line of its side;
//! - the dart is **pressed** towards the centre of the body if it is
//!   upright on the table, downwards if it lies across ([`Pressed`]);
//!   [`Allowances::centre_x`] says where the centre is;
//! - on that side, the offset line of the segment next to the mouth is
//!   mirrored about the stitching line and followed to the fold, where the
//!   cap has its tip; the other half is the mirror image about the fold.
//!   If the two sides come to their stitching lines at different heights
//!   (different margins, or a seam that has a corner at the dart once it
//!   is sewn) the cutting line steps along the other stitching line.
//!
//! Sewn, a seam that runs straight through the dart gives a cap that is a
//! point; one that has a corner there gives a cap that rises or dips at
//! the fold, depending on the side it is pressed to. The tip is kept
//! between half the height of the foot of the cap and what a slope of
//! [`CAP_SLOPE_MAX`] gives, and never below the mouth: a dart that meets
//! its edge at a grazing angle gets a plain cap with fabric to spare, not
//! a spike. Stitching lines that leave the mouth more than 37° from the
//! fold, or lean towards each other (a dart held closed at the mouth and
//! open below), are taken along the fold. A dart whose mouth is closed
//! (welded by [`outline`](crate::outline::outline)) has no mouth and no
//! cap: the edge runs through. [`CutLine::darts`] has what is needed to
//! draw the legs through the allowance and the fold.
//!
//! Two edges of kind [`RimKind::Dart`] are the lips of a dart only if they
//! meet along the outline, with nothing but lips between them. A piece
//! that goes all the way round something (a skirt in one piece) has the
//! two edges of the line that opens it on opposite sides of its outline:
//! that line is a seam of the piece with itself, its two edges have the
//! margins they are asked for, as any edge, and no cap. (Taken for a dart,
//! each was closed by its own chord, and the union touched itself:
//! [`AllowanceError::Pinched`] for any margin.)
//!
//! A dart drawn as a V, two lines from an apex to a line of the boundary,
//! with a wedge between them that is not a piece, is sewn leg to leg
//! ([`seams`](crate::seams)): the fabric of the wedge stays and is folded
//! as that of any dart. [`cut_line_with`] takes the legs of those darts
//! ([`SeamTable::legs_of`](crate::seams::SeamTable::legs_of)): from the
//! first leg to the last, the common stem between them included, the
//! outline is a dart, its legs have no margin of their own and its mouth
//! gets a cap. [`cut_line`] knows of none, and gives the legs the margins
//! they are asked for, as free edges: under 20 mm of mouth two margins of
//! 10 fill the wedge, above they leave a notch.
//!
//! # Outcomes
//!
//! [`cut_line`] never panics. A piece whose outline crosses itself
//! ([`Contact::Crossing`]) gets [`AllowanceError::Crossing`] and no cutting
//! line, never a wrong one; see [`AllowanceError`] for the rest. `i_overlay`
//! only sees points that are finite, within its range, and contours with an
//! area on its grid, all wound the same way. What comes back is checked
//! exactly ([`mou_math::orient2d`]): the cutting line is a simple polygon,
//! or there is none.
//!
//! # Cost
//!
//! One union of about one contour for each point of the outline: 5 to 20
//! µs for a piece of the reference garments. The buffers of this module
//! live in the [`AllowanceWorkspace`] and are reused: once they have grown
//! nothing here allocates. `i_overlay` allocates inside the union even when
//! reused, 3 to 6 blocks a piece: measured in
//! `crates/mou-core/tests/allowance_no_alloc.rs`.

use std::fmt;

use glam::{DVec2, DVec3};
use i_overlay::core::fill_rule::FillRule;
use i_overlay::core::overlay::{ContourDirection, IntOverlayOptions, Overlay, ShapeType};
use i_overlay::core::overlay_rule::OverlayRule;
use i_overlay::core::solver::{Precision, Solver, Strategy};
use i_overlay::i_float::int::point::IntPoint;
use i_overlay::i_shape::flat::buffer::FlatContoursBuffer;
use mou_math::orient2d;

use crate::hem::{HEM_FACING_MIN, HEM_TANGENT_SPAN_MM, facing_down};
use crate::outline::{CentreKind, Contact, FoldError, FoldLine, PatternPiece, fold_line};
use crate::piece::{PieceMesh, RimKind};
use crate::seams::Notch;
use crate::turn::Turns;

/// The widest allowance, mm: a wider one counts as this. Twice what the
/// document allows (D37: 0 to 50).
pub const ALLOWANCE_MAX_MM: f64 = 100.0;

/// An allowance narrower than this, mm, is none: the cutting line is the
/// seam line.
pub const ALLOWANCE_MIN_MM: f64 = 0.01;

/// No point of the allowance of a corner is farther from it than this many
/// times the wider of the two margins. The stitching line of a dart that
/// meets its edge at a grazing angle is cut there. The corners of two edges
/// end well within it: see "The ends of a seam" in the [module docs](self).
pub const MITER_LIMIT: f64 = 2.5;

/// A joint between two edges is a corner, where the two offset lines are
/// continued until they meet whatever their widths, if the outline turns
/// by at least this, degrees. Below it, margins of different widths step.
pub const CORNER_TURN_MIN_DEG: f64 = 30.0;

/// `sin` of [`CORNER_TURN_MIN_DEG`].
const CORNER_TURN_SIN: f64 = 0.5;

/// At the corner of a hem the line of the edge that arrives is mirrored
/// about the hem if it leans no more than 40° from square to it (this is
/// the cosine). The mirrored line of an edge that leans away from the hem
/// by `α` reaches `(1 / cos α + tan α, 1)` margins from the corner: at 40°
/// that is 2.4, within [`MITER_LIMIT`]. No hem that is turned up meets a
/// seam flatter than that; beyond, the corner is one of the others.
pub const HEM_MIRROR_MIN_COS: f64 = 0.766_044_443_118_978;

/// At a corner between two edges, the one that faces down is a hem, turned
/// up onto the other, if the other faces down less by at least this,
/// degrees (the angle between the outward normal of the chord of each and
/// the grain towards the feet).
pub const HEM_OVER_SIDE_DEG: f64 = 15.0;

/// Where the margin of an edge is cut along the line of the edge it meets
/// at a corner, its strips are cut this far back from the corner at most,
/// mm: the widest margin at the flattest corner, `ALLOWANCE_MAX_MM / tan
/// 30°`.
const TRIM_REACH_MM: f64 = 175.0;

/// The direction of a lip at the mouth of its dart is that of its last
/// stretch of this length, mm (or of half the dart, if that is less): the
/// line the dart is stitched along, continued through the allowance.
pub const DART_AXIS_MM: f64 = 30.0;

/// The stitching lines of a dart count if they leave the mouth within 37°
/// of the fold (this is the cosine) and do not lean towards each other; a
/// dart that opens otherwise gets legs along the fold.
const CAP_AXIS_MIN: f64 = 0.8;

/// The edge of a cap rises or falls towards the fold by at most this much
/// for each mm.
pub const CAP_SLOPE_MAX: f64 = 1.0;

/// The tip of a cap is at least this share of the height of its foot above
/// the mouth: the fold of the dart keeps half its allowance at least.
pub const CAP_MIN_SHARE: f64 = 0.5;

/// Length of the cut of a notch into the allowance, mm.
pub const NOTCH_LEN_MM: f64 = 4.0;

/// A notch is cut into the allowance by at most this share of its depth:
/// it never comes near the seam line.
pub const NOTCH_SHARE: f64 = 0.5;

/// An allowance narrower than this, mm, is not cut for a notch: the notch
/// is a mark on the seam line.
pub const NOTCH_MARGIN_MIN_MM: f64 = 2.0;

/// A notch is cut where the line across its edge leaves the cutting line,
/// if that is no farther than the margin of the edge plus this, mm;
/// farther (another allowance covers this one) it is a mark.
pub const NOTCH_SLACK_MM: f64 = 1.0;

/// Step of the grid the union is computed on, mm: 2⁻¹⁷. A power of two, so
/// that a coordinate that is a multiple of it goes through unchanged.
pub const GRID_MM: f64 = 1.0 / 131_072.0;

/// No coordinate of a piece or of its cutting line may be farther from the
/// origin than this, mm: the grid of `i_overlay` holds 2³⁰ steps a side.
pub const REACH_MM: f64 = 8000.0;

/// Where a shape of the union has a corner on the edge of another, it
/// reaches this far, mm, over that edge: 128 steps of the grid, a micron.
/// Two shapes that only touch along an edge, their corners rounded to the
/// grid apart from each other, would leave a crack a step wide between
/// them, as deep as the margin.
const SEAL_MM: f64 = 1.0 / 1024.0;

/// A point of the union that is no farther than this, mm, from the line
/// through its neighbours is dropped: two steps of the grid. What is in a
/// line in the plane is not always in a line on the grid.
const TIDY_MM: f64 = 2.0 * GRID_MM;

/// "No value" in the `u32` tables.
const NONE: u32 = u32::MAX;

// ---------------------------------------------------------------------------
// Public types
// ---------------------------------------------------------------------------

/// What [`cut_line`] is asked for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Allowances<'a> {
    /// One width for each [`PatternEdge`](crate::outline::PatternEdge) of
    /// the piece, mm, in their order. The lips of a dart have none: theirs
    /// are not read. A width that is not a number or is below
    /// [`ALLOWANCE_MIN_MM`] is zero; one above [`ALLOWANCE_MAX_MM`] is that.
    pub widths: &'a [f64],
    /// Where the centre line of the body is on the table: an x in the
    /// frame of the piece, which may be outside it ([`centre_x`]). The
    /// upright darts are pressed towards it. Not a number: towards the
    /// side the outline comes from.
    pub centre_x: f64,
    /// What the edges along the centre line of the body are: one for each
    /// edge, `None` for those that are not on the centre; empty if none
    /// is. Only [`CentreKind::Fold`] is read: see "The fold" in the
    /// [module docs](self). The other two are edges like any other, with
    /// the width they are given.
    pub centre: &'a [Option<CentreKind>],
}

/// What the seams of the garment say of the edges of a piece, which its
/// outline alone does not know: [`cut_line_with`]. The default knows of no
/// seam.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Sewing<'a> {
    /// The darts drawn as a V that are sewn leg to leg: for each, the edge
    /// of the leg the outline enters the wedge along and that of the leg it
    /// leaves it along
    /// ([`SeamTable::legs_of`](crate::seams::SeamTable::legs_of)).
    pub legs: &'a [[u32; 2]],
    /// Per edge of the piece, whether it is free: nothing is sewn to it,
    /// no other piece and not its own mirrored copy. Only a free edge is
    /// turned up as a hem, or has its margin cut back along the line of a
    /// narrower one. An edge past the end of the slice is free: empty
    /// if nothing is known of the seams.
    pub free: &'a [bool],
}

/// A stretch of an edge with a margin wider than the rest of it: [`cut_line_wide`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Wide {
    pub edge: u32,
    /// Where it starts and ends, mm along the edge from its first point, increasing. An end
    /// within [`WIDE_SNAP_MM`] of a point of the outline is there.
    pub span_mm: [f64; 2],
    /// Its margin, mm; that of the edge if less.
    pub width: f64,
    /// The part of the edge that is never sewn, as `span_mm`: no notch is drawn there
    /// ([`notch_marks_wide`]). Empty if both ends are the same.
    pub open_mm: [f64; 2],
}

/// See [`Wide::span_mm`].
pub const WIDE_SNAP_MM: f64 = 0.5;

/// Why a piece has no cutting line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum AllowanceError {
    /// The piece has no outline: it has not been flattened.
    #[error("the piece has no outline")]
    Empty,
    /// There is not one width for each edge.
    #[error("{widths} widths for {edges} edges")]
    Widths {
        /// Edges of the piece.
        edges: u32,
        /// Widths given.
        widths: u32,
    },
    /// The outline is not what [`outline`](crate::outline::outline) writes:
    /// a point is not finite or beyond [`REACH_MM`], the edges do not cover
    /// the points, every edge is the lip of a dart, or the outline runs the
    /// wrong way round (a mirrored piece).
    #[error("the outline of the piece is malformed")]
    Malformed,
    /// The outline crosses or touches itself ([`Contact::Crossing`]), or
    /// does once the mouths of its darts are closed: the flattening
    /// overlaps. Nothing can be cut from it.
    #[error("the outline of the piece crosses itself")]
    Crossing,
    /// The union of the allowances is not one simple outline. It touches
    /// itself in a point: two allowances meet exactly, to the last digit.
    /// A margin a hundredth of a millimetre wider or narrower has one.
    #[error("the allowances of the piece touch in a point")]
    Pinched,
    /// The piece cannot be laid on the fold as [`Allowances::centre`] asks:
    /// its edges on the fold are not in a straight line, or the piece
    /// reaches across it.
    #[error("the piece cannot be cut on the fold: {0}")]
    Fold(FoldError),
}

/// Which way the fold of a dart is pressed. See the [module docs](self).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Pressed {
    /// An upright dart: towards the centre of the body.
    #[default]
    Centre,
    /// A dart that lies across: downwards.
    Down,
}

/// The cap of a dart: what the allowance does at its mouth. See the
/// [module docs](self).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DartCap {
    /// The first and the last edge of the dart in the outline: its two
    /// lips at the mouth.
    pub edges: [u32; 2],
    /// The two ends of the mouth on the seam line: where the outline
    /// enters the dart and where it leaves it.
    pub mouth: [DVec2; 2],
    /// Where the two stitching lines, continued from the two ends of the
    /// mouth through the allowance, end on the cap: the dart is sewn from
    /// there, and the allowance is nicked there.
    pub legs: [DVec2; 2],
    /// The fold through the allowance: from the middle of the mouth to the
    /// tip of the cap.
    pub fold: [DVec2; 2],
    /// Which way the fold is pressed.
    pub pressed: Pressed,
    /// Whether that is the side of the first lip (the outline before the
    /// dart) or of the last.
    pub onto_first: bool,
}

/// The cutting line of a piece. See the [module docs](self).
///
/// Reused from one call of [`cut_line`] to the next. Empty for a piece
/// that has none.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CutLine {
    /// The cutting line, closed: the last point is the first again. In the
    /// frame of the piece, counter-clockwise as seen on the table, from its
    /// leftmost point (the upper one of two).
    pub points: Vec<DVec2>,
    /// Smallest and largest corner of the box of `points`: what the piece
    /// takes on the table and on the sheet. The first is not the origin.
    pub bbox: [DVec2; 2],
    /// The grain line of the piece, as in [`PatternPiece::grain`]: it is
    /// inside the seam line, so it is inside the cutting line.
    pub grain: [DVec2; 2],
    /// The caps of the darts whose mouth is open, in the order of the
    /// outline.
    pub darts: Vec<DartCap>,
    /// For a piece on the fold: the first and the last point of the
    /// cutting line on the line of the fold, in the order of the outline
    /// (as [`FoldLine::ends`], which are the same two points on the seam
    /// line, between these). The paper is laid with this stretch on the
    /// fold of the fabric, and nothing is cut along it.
    pub fold: Option<[DVec2; 2]>,
}

impl CutLine {
    /// An empty cutting line.
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether there is no cutting line.
    pub fn is_empty(&self) -> bool {
        self.points.is_empty()
    }

    /// Size of the box of the cutting line, mm.
    pub fn size(&self) -> DVec2 {
        self.bbox[1] - self.bbox[0]
    }

    /// The shoelace sum of the cutting line, mm²: **negative**, as that of
    /// the piece is ([`PatternPiece::signed_area`]).
    pub fn signed_area(&self) -> f64 {
        0.5 * self
            .points
            .windows(2)
            .map(|w| w[0].perp_dot(w[1]))
            .sum::<f64>()
    }

    /// The same line for the outline of piece `piece` turned ([`crate::turn`]).
    pub fn turn(&mut self, piece: u32, turns: &Turns) {
        for cap in &mut self.darts {
            cap.edges = cap.edges.map(|e| turns.edge(piece, e));
        }
        self.darts.sort_by_key(|cap| cap.edges[0]);
    }

    /// Empties the cutting line, keeping its buffers.
    pub fn clear(&mut self) {
        self.points.clear();
        self.bbox = [DVec2::ZERO; 2];
        self.grain = [DVec2::ZERO; 2];
        self.darts.clear();
        self.fold = None;
    }
}

/// How a notch is made on the paper.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotchMarkKind {
    /// A cut from the cutting line into the allowance.
    Snip,
    /// A mark that is drawn, not cut: on the lip of a dart, which is inside
    /// the paper, and on an edge with no allowance to cut into.
    Mark,
}

/// A notch of a seam as it is drawn on the pattern: a short line square to
/// the edge. See [`notch_marks`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NotchMark {
    /// The notch it is: index into the slice given to [`notch_marks`].
    pub notch: u32,
    /// The outer end: on the cutting line for a [`NotchMarkKind::Snip`].
    pub from: DVec2,
    /// The inner end, towards the piece.
    pub to: DVec2,
    pub kind: NotchMarkKind,
}

/// A segment of the outline with the mouths of the darts closed.
#[derive(Debug, Clone, Copy)]
struct Seg {
    /// Unit vector along it.
    dir: DVec2,
    /// Unit vector across it, away from the piece.
    out: DVec2,
    len: f64,
    /// Its allowance, mm; zero for the chord of a mouth.
    width: f64,
    /// The edge of the piece it is a segment of; for the chord of a mouth,
    /// the first lip.
    edge: u32,
    /// For the chord of a mouth, its index in `mouths`; else `NONE`.
    mouth: u32,
    /// The two far corners of its strip: above its start and above its
    /// end, each moved along the segment to the tip of a mitre.
    lo: DVec2,
    hi: DVec2,
    /// The joints whose line cuts its strip: the one ahead of it and the
    /// one behind it, or `NONE`.
    cut_by: [u32; 2],
}

/// What a joint of the outline adds to the union.
#[derive(Debug, Clone, Copy)]
struct Joint {
    /// A shape of its own, of `count` corners.
    shape: [DVec2; Self::CORNERS],
    count: usize,
    /// A second one, next to it.
    ear: Option<[DVec2; 4]>,
    /// The half-planes `p · normal ≤ bound` that the strips next to it are
    /// cut by: the first those of the segments that arrive at it, the
    /// second those of the segments that leave it.
    cuts: [Option<(DVec2, f64)>; 2],
    /// Whether the outline turns by [`CORNER_TURN_MIN_DEG`] or more here,
    /// or a dart opens.
    corner: bool,
    /// Where a cut of another joint stops, from one side and from the
    /// other: the edge from this joint to the point, between a strip that
    /// is cut and one that is not, is sealed, along the direction.
    seals: [Option<(DVec2, DVec2)>; 2],
    /// At a concave joint: whether the two strips may stop at `meet`,
    /// where their lines meet, instead of overlapping.
    meets: bool,
    meet: DVec2,
}

impl Joint {
    /// The corner of a hem: five corners, and one more where the mirrored
    /// line cuts it.
    const CORNERS: usize = 6;

    const PLAIN: Self = Self {
        shape: [DVec2::ZERO; Self::CORNERS],
        count: 0,
        ear: None,
        cuts: [None; 2],
        corner: false,
        seals: [None; 2],
        meets: false,
        meet: DVec2::ZERO,
    };

    fn with_shape(mut self, shape: &[DVec2]) -> Self {
        self.count = shape.len().min(Self::CORNERS);
        self.shape[..self.count].copy_from_slice(&shape[..self.count]);
        self
    }
}

/// The mouth of a dart.
#[derive(Debug, Clone, Copy)]
struct Mouth {
    /// Its chord: index of the segment in the ring.
    seg: u32,
    /// First and last edge of the dart.
    edges: [u32; 2],
    /// Unit vectors along the two lips at the mouth, pointing out of the
    /// dart; zero if a lip has no direction. Once the joints are decided:
    /// the two stitching lines, mirror images of each other about the fold.
    lips: [DVec2; 2],
}

/// Buffers of [`cut_line`], reused from one piece to the next.
pub struct AllowanceWorkspace {
    /// The union. `i_overlay` keeps its own buffers in it.
    overlay: Overlay<i32>,
    /// What the union gives back.
    flat: FlatContoursBuffer<i32>,
    /// A contour on its way into the union.
    contour: Vec<IntPoint<i32>>,
    /// The outline with the mouths of the darts closed, open: the last
    /// point is not the first.
    ring: Vec<DVec2>,
    /// Segment `i` runs from `ring[i]` to the next point.
    segs: Vec<Seg>,
    /// Joint `i` is at `ring[i]`.
    joints: Vec<Joint>,
    mouths: Vec<Mouth>,
    /// The points of a dart, from one end of its mouth to the other.
    lip: Vec<DVec2>,
    /// Segments by increasing smallest x.
    order: Vec<u32>,
    /// Per edge of the piece: it is part of a dart, a lip or, of a dart
    /// drawn as a V, a leg.
    lips: Vec<bool>,
    /// Per edge of the piece: the angle between the outward normal of its
    /// chord and the grain towards the feet, radians; π for a lip.
    tilts: Vec<f64>,
    /// Per edge of the piece: it is sewn to another, so it is no hem, and
    /// its margin is whole up to its ends.
    sewn: Vec<bool>,
    /// Per edge of the piece: its length in the ring, mm.
    lengths: Vec<f64>,
    /// Per edge of the piece: it is on the fold.
    folds: Vec<bool>,
    /// The fold of the piece, if it has one.
    fold: Option<FoldLine>,
    /// A shape mirrored about the fold, on its way into the union.
    image: Vec<DVec2>,
}

impl AllowanceWorkspace {
    /// An empty workspace.
    pub fn new() -> Self {
        let options = IntOverlayOptions {
            preserve_input_collinear: false,
            output_direction: ContourDirection::CounterClockwise,
            preserve_output_collinear: false,
            min_output_area: 0,
            ogc: false,
        };
        // One strategy whatever the size, on one thread: the same input
        // takes the same road.
        let solver = Solver {
            strategy: Strategy::List,
            precision: Precision::HIGH,
            multithreading: None,
        };
        Self {
            overlay: Overlay::new_custom(0, options, solver),
            flat: FlatContoursBuffer::default(),
            contour: Vec::new(),
            ring: Vec::new(),
            segs: Vec::new(),
            joints: Vec::new(),
            mouths: Vec::new(),
            lip: Vec::new(),
            order: Vec::new(),
            lips: Vec::new(),
            tilts: Vec::new(),
            sewn: Vec::new(),
            lengths: Vec::new(),
            folds: Vec::new(),
            fold: None,
            image: Vec::new(),
        }
    }
}

impl Default for AllowanceWorkspace {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Debug for AllowanceWorkspace {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AllowanceWorkspace")
            .field("ring", &self.ring.len())
            .field("mouths", &self.mouths.len())
            .finish_non_exhaustive()
    }
}

// ---------------------------------------------------------------------------
// Entry points
// ---------------------------------------------------------------------------

/// Writes the cutting line of `piece` into `out`: its seam line with the
/// allowances `allowances` around it. See the [module docs](self).
///
/// Never panics. On an error `out` is left empty. The same input gives the
/// same bytes, whatever `ws` and `out` held before. Nothing of this module
/// allocates once `ws` and `out` have grown to the size of the outline;
/// `i_overlay` does, inside the union.
///
/// # Errors
///
/// See [`AllowanceError`].
pub fn cut_line(
    piece: &PatternPiece,
    allowances: Allowances<'_>,
    ws: &mut AllowanceWorkspace,
    out: &mut CutLine,
) -> Result<(), AllowanceError> {
    cut_line_with(piece, allowances, Sewing::default(), ws, out)
}

/// [`cut_line`] for a piece whose seams are known.
///
/// From the first to the second edge of a pair of [`Sewing::legs`] the
/// outline is a dart: its widths are not read, its mouth is closed by a cap
/// ([`CutLine::darts`]) and the fabric of the wedge stays in the pattern.
/// See "Darts" in the [module docs](self). An edge that is not in
/// [`Sewing::free`] is a seam, never a hem: see "Corners" there.
///
/// A pair that is not two legs of this outline (an edge that is not there
/// or is the lip of a dart, something between the two that is not a lip,
/// an edge already in another pair, nothing left of the outline) is
/// passed over: those edges get their margins as free edges do.
///
/// # Errors
///
/// See [`AllowanceError`].
pub fn cut_line_with(
    piece: &PatternPiece,
    allowances: Allowances<'_>,
    sewing: Sewing<'_>,
    ws: &mut AllowanceWorkspace,
    out: &mut CutLine,
) -> Result<(), AllowanceError> {
    cut_line_wide(piece, allowances, sewing, &[], ws, out)
}

/// [`cut_line_with`], some stretches of the edges having a margin of their own: see "A stretch
/// wider than its edge" in the [module docs](self). Those on a dart or on the fold are passed
/// over.
///
/// # Errors
///
/// See [`AllowanceError`].
pub fn cut_line_wide(
    piece: &PatternPiece,
    allowances: Allowances<'_>,
    sewing: Sewing<'_>,
    wide: &[Wide],
    ws: &mut AllowanceWorkspace,
    out: &mut CutLine,
) -> Result<(), AllowanceError> {
    let _span = tracing::trace_span!("cut_line").entered();
    out.clear();
    ws.load(piece, allowances, sewing, wide)?;
    ws.joints();
    ws.trims();
    let bare = ws.mouths.is_empty() && ws.segs.iter().all(|seg| seg.width == 0.0);
    if bare {
        // Nothing to add: the seam line itself, to the bit.
        out.points.extend_from_slice(&ws.ring);
        out.fold = ws.fold.map(|fold| fold.ends);
    } else if let Err(error) = ws.union(allowances.centre_x, out) {
        out.clear();
        return Err(error);
    }
    finish(piece, out);
    Ok(())
}

/// Writes into `out` (cleared first) how each of `notches`, which are
/// notches of `piece` ([`SeamTable::notches_of`](crate::seams::SeamTable::notches_of)),
/// is drawn on the pattern cut along `cut`, the cutting line of that piece
/// for the widths `widths`.
///
/// A notch on an edge with an allowance is a [`NotchMarkKind::Snip`]: from
/// the cutting line, where the line across the edge at the notch leaves
/// it, [`NOTCH_LEN_MM`] towards the piece, or [`NOTCH_SHARE`] of the depth
/// of the allowance there if that is less. A notch on the lip of a dart,
/// or on a leg of a dart drawn as a V that `cut` has capped, is a
/// [`NotchMarkKind::Mark`] across it, half on each side. A notch
/// with nothing to cut into (no allowance, one narrower than
/// [`NOTCH_MARGIN_MIN_MM`], no cutting line, an allowance covered by
/// another) is a mark from the seam line into the piece.
///
/// Never panics; a notch that is not of this piece, or not finite, gets no
/// mark. Does not allocate once `out` has the capacity.
pub fn notch_marks(
    piece: &PatternPiece,
    widths: &[f64],
    cut: &CutLine,
    notches: &[Notch],
    out: &mut Vec<NotchMark>,
) {
    notch_marks_wide(piece, widths, &[], cut, notches, out);
}

/// [`notch_marks`] on a piece cut with [`cut_line_wide`]: a notch on a stretch of `wide` is cut
/// into the margin the stretch has; one where the stretch is open ([`Wide::open_mm`], to within
/// [`WIDE_SNAP_MM`]) has nothing to match and gets no mark.
pub fn notch_marks_wide(
    piece: &PatternPiece,
    widths: &[f64],
    wide: &[Wide],
    cut: &CutLine,
    notches: &[Notch],
    out: &mut Vec<NotchMark>,
) {
    out.clear();
    for (k, notch) in notches.iter().enumerate() {
        if piece.edges.get(notch.edge as usize).is_none() {
            continue;
        }
        let along = || wide.iter().filter(|w| w.edge == notch.edge);
        let within = |[from, to]: [f64; 2]| {
            from < to && notch.s_mm > from - WIDE_SNAP_MM && notch.s_mm < to + WIDE_SNAP_MM
        };
        if along().any(|w| within(w.open_mm)) {
            continue;
        }
        let (at, dir) = (notch.at, notch.dir);
        if !at.is_finite() || !dir.is_finite() || dir == DVec2::ZERO {
            continue;
        }
        let mark = |from: DVec2, to: DVec2, kind: NotchMarkKind| NotchMark {
            notch: index(k),
            from,
            to,
            kind,
        };
        // A lip, or a leg of a dart drawn as a V: inside the paper. Not an
        // edge of a seam of the piece with itself, which is on its outline.
        let in_dart = |cap: &DartCap| {
            let [first, last] = cap.edges;
            if first <= last {
                (first..=last).contains(&notch.edge)
            } else {
                notch.edge >= first || notch.edge <= last
            }
        };
        if is_lip(piece, notch.edge as usize) || cut.darts.iter().any(in_dart) {
            let half = 0.5 * NOTCH_LEN_MM * dir;
            out.push(mark(at + half, at - half, NotchMarkKind::Mark));
            continue;
        }
        let own = widths.get(notch.edge as usize).copied().map_or(0.0, width);
        let of_wide = along().filter(|w| within(w.span_mm));
        let width = of_wide.fold(own, |mm, w| mm.max(width(w.width)));
        let depth = if width < NOTCH_MARGIN_MIN_MM {
            None
        } else {
            leaves(&cut.points, at, dir).filter(|&depth| depth <= width + NOTCH_SLACK_MM)
        };
        out.push(match depth {
            Some(depth) => {
                let from = at + depth * dir;
                let length = NOTCH_LEN_MM.min(NOTCH_SHARE * depth);
                mark(from, from - length * dir, NotchMarkKind::Snip)
            }
            None => mark(at, at - NOTCH_LEN_MM * dir, NotchMarkKind::Mark),
        });
    }
}

/// Where the centre line of the body is on the table, for
/// [`Allowances::centre_x`]: the x of the point of the outline `piece`
/// that is nearest to the plane of symmetry of the body (`x = 0`). `mesh`
/// is the mesh the outline was made from and `pos` the positions of its
/// vertices on the body ([`PieceMesh::positions`]).
///
/// For a piece that reaches the centre that is the centre line; for one
/// that does not, it is its edge towards the centre, which is on the right
/// side of every dart of the piece. NaN if the outline and the mesh do not
/// belong together.
pub fn centre_x(mesh: &PieceMesh, pos: &[DVec3], piece: &PatternPiece) -> f64 {
    let mut best = (f64::INFINITY, f64::NAN);
    if mesh.rim.is_empty() {
        return best.1;
    }
    for (point, &rim) in piece.points.iter().zip(&piece.rim_at) {
        let vertex = mesh.rim[rim as usize % mesh.rim.len()];
        let Some(at) = pos.get(vertex as usize) else {
            continue;
        };
        if at.x.abs() < best.0 {
            best = (at.x.abs(), point.x);
        }
    }
    best.1
}

// ---------------------------------------------------------------------------
// The outline with the darts closed
// ---------------------------------------------------------------------------

/// `k` as an index of the `u32` tables.
fn index(k: usize) -> u32 {
    u32::try_from(k).unwrap_or(NONE)
}

/// The width that is used for a width that is asked for.
fn width(mm: f64) -> f64 {
    if mm.is_nan() || mm < ALLOWANCE_MIN_MM {
        0.0
    } else {
        mm.min(ALLOWANCE_MAX_MM)
    }
}

/// Unit vector across a segment that runs along `dir`, away from the
/// piece. The outline is counter-clockwise as seen on the table, the piece
/// on its left; with y down the outside is this side.
fn outward(dir: DVec2) -> DVec2 {
    DVec2::new(-dir.y, dir.x)
}

/// Whether edge `edge` of `piece` is a lip of a dart: of kind
/// [`RimKind::Dart`], and joined along the outline to the other edge on
/// the same arc of the cut, one way round or the other, by nothing but
/// such edges (see "Darts" in the [module docs](self), and
/// [`PieceMesh::is_dart_lip`]). A lip that has no other edge on its arc is
/// taken for one.
fn is_lip(piece: &PatternPiece, edge: usize) -> bool {
    let edges = &piece.edges;
    let count = edges.len();
    let dart = |e: usize| edges[e].kind == RimKind::Dart;
    if edge >= count || !dart(edge) {
        return false;
    }
    let Some(mate) = (0..count).find(|&e| e != edge && dart(e) && edges[e].arc == edges[edge].arc)
    else {
        return true;
    };
    let lips_only = |from: usize, to: usize| {
        let mut at = (from + 1) % count;
        while at != to && dart(at) {
            at = (at + 1) % count;
        }
        at == to
    };
    lips_only(edge, mate) || lips_only(mate, edge)
}

/// The point at `reach` mm along the polyline `points`.
fn point_along(points: impl Iterator<Item = DVec2>, reach: f64) -> Option<DVec2> {
    let mut left = reach;
    let mut last: Option<DVec2> = None;
    for point in points {
        if let Some(from) = last {
            let step = from.distance(point);
            if step >= left && step > 0.0 {
                return Some(from.lerp(point, left / step));
            }
            left -= step;
        }
        last = Some(point);
    }
    last
}

impl AllowanceWorkspace {
    /// Adds a point of the ring and the segment that leaves it. A point
    /// equal to the one before it replaces it: the segment between the two
    /// has no length.
    fn push(&mut self, point: DVec2, width: f64, edge: usize, mouth: u32) {
        let seg = Seg {
            dir: DVec2::ZERO,
            out: DVec2::ZERO,
            len: 0.0,
            width,
            edge: index(edge),
            mouth,
            lo: DVec2::ZERO,
            hi: DVec2::ZERO,
            cut_by: [NONE; 2],
        };
        match (self.ring.last(), self.segs.last_mut()) {
            (Some(&last), Some(slot)) if last == point => *slot = seg,
            _ => {
                self.ring.push(point);
                self.segs.push(seg);
            }
        }
    }

    /// Says which edges of `piece` are part of a dart: the lips, and from
    /// the first to the second edge of every pair of `legs` that is one.
    fn find_lips(&mut self, piece: &PatternPiece, legs: &[[u32; 2]]) {
        let edges = &piece.edges;
        let count = edges.len();
        self.lips.clear();
        self.lips.extend((0..count).map(|e| is_lip(piece, e)));
        for &[first, last] in legs {
            let (first, last) = (first as usize, last as usize);
            if first >= count || last >= count || first == last {
                continue;
            }
            // Two edges that are not lips, with nothing but lips (the stem)
            // between them, and something left of the outline.
            let between = (last + count - first) % count;
            let stem = (1..between).all(|k| edges[(first + k) % count].kind == RimKind::Dart);
            if self.lips[first] || self.lips[last] || !stem || between + 1 >= count {
                continue;
            }
            self.lips[first] = true;
            self.lips[last] = true;
        }
    }

    /// Reads the piece: the ring, its segments, the mouths of its darts.
    fn load(
        &mut self,
        piece: &PatternPiece,
        allowances: Allowances<'_>,
        sewing: Sewing<'_>,
        wide: &[Wide],
    ) -> Result<(), AllowanceError> {
        let Allowances { widths, centre, .. } = allowances;
        self.ring.clear();
        self.segs.clear();
        self.mouths.clear();
        self.fold = None;
        if piece.is_empty() {
            return Err(AllowanceError::Empty);
        }
        if piece.contact == Contact::Crossing {
            return Err(AllowanceError::Crossing);
        }
        let (points, edges) = (&piece.points, &piece.edges);
        if widths.len() != edges.len() {
            return Err(AllowanceError::Widths {
                edges: index(edges.len()),
                widths: index(widths.len()),
            });
        }
        // The edges cover the points, each starting where the one before
        // ends; the outline is closed.
        let reach = REACH_MM - 3.0 * ALLOWANCE_MAX_MM;
        let sound = |p: &DVec2| p.is_finite() && p.abs().max_element() <= reach;
        if points.len() < 4 || points.first() != points.last() || !points.iter().all(sound) {
            return Err(AllowanceError::Malformed);
        }
        let mut at = 0;
        for edge in edges {
            let (start, end) = (edge.line.start as usize, edge.line.end as usize);
            if start != at || end < start + 2 || end > points.len() {
                return Err(AllowanceError::Malformed);
            }
            at = end - 1;
        }
        if at != points.len() - 1 {
            return Err(AllowanceError::Malformed);
        }
        self.fold = fold_line(piece, centre).map_err(AllowanceError::Fold)?;
        self.folds.clear();
        self.folds.extend(
            (0..edges.len())
                .map(|e| self.fold.is_some() && centre.get(e) == Some(&Some(CentreKind::Fold))),
        );
        self.find_lips(piece, sewing.legs);
        self.sewn.clear();
        self.sewn
            .extend((0..edges.len()).map(|e| sewing.free.get(e) == Some(&false)));
        self.tilts.clear();
        self.tilts.extend((0..edges.len()).map(|e| {
            if self.lips[e] {
                std::f64::consts::PI
            } else {
                facing_down(piece, e).clamp(-1.0, 1.0).acos()
            }
        }));
        // From an edge that is not a lip, so that no dart is met halfway.
        let count = edges.len();
        let Some(first) = self.lips.iter().position(|&lip| !lip) else {
            return Err(AllowanceError::Malformed);
        };
        let mut k = 0;
        while k < count {
            let e = (first + k) % count;
            let edge = &edges[e];
            if !self.lips[e] {
                // Nothing is cut along the fold.
                let width = if self.folds[e] { 0.0 } else { width(widths[e]) };
                let line = &points[edge.line.start as usize..edge.line.end as usize];
                if !self.folds[e] && wide.iter().any(|w| w.edge as usize == e) {
                    self.push_wide(line, width, e, wide);
                } else {
                    for &point in &line[..line.len() - 1] {
                        self.push(point, width, e, NONE);
                    }
                }
                k += 1;
                continue;
            }
            // A dart: every lip up to the next edge that is not one.
            let mut lips = 1;
            while self.lips[(e + lips) % count] {
                lips += 1;
            }
            self.mouth(piece, e, lips);
            k += lips;
        }
        self.measure()
    }

    /// Edge `edge`, whose points are `line`, with its stretches of `wide`: a point more where
    /// one starts or ends inside a segment.
    fn push_wide(&mut self, line: &[DVec2], own: f64, edge: usize, wide: &[Wide]) {
        let of_edge = || wide.iter().filter(|w| w.edge as usize == edge);
        // Of what starts at `s`.
        let width_at = |s: f64| {
            of_edge()
                .filter(|w| s + WIDE_SNAP_MM >= w.span_mm[0] && s + WIDE_SNAP_MM < w.span_mm[1])
                .fold(own, |most, w| most.max(width(w.width)))
        };
        let mut s = 0.0;
        for pair in line.windows(2) {
            let len = pair[0].distance(pair[1]);
            self.push(pair[0], width_at(s), edge, NONE);
            // The next end of a stretch inside the segment, one after the other.
            let mut at = s;
            loop {
                let ends = of_edge().flat_map(|w| w.span_mm);
                let next = ends
                    .filter(|&x| x > at + WIDE_SNAP_MM && x < s + len - WIDE_SNAP_MM)
                    .fold(f64::INFINITY, f64::min);
                if !next.is_finite() {
                    break;
                }
                let point = pair[0].lerp(pair[1], (next - s) / len);
                self.push(point, width_at(next), edge, NONE);
                at = next;
            }
            s += len;
        }
    }

    /// The mouth of the dart whose lips are the `lips` edges of `piece`
    /// from edge `first`: its chord goes into the ring, unless the mouth is
    /// closed.
    fn mouth(&mut self, piece: &PatternPiece, first: usize, lips: usize) {
        let (points, edges) = (&piece.points, &piece.edges);
        let count = edges.len();
        let last = (first + lips - 1) % count;
        let from = points[edges[first].line.start as usize];
        let to = points[edges[last].line.end as usize - 1];
        if from == to {
            return;
        }
        self.lip.clear();
        self.lip.push(from);
        for lip in 0..lips {
            let line = &edges[(first + lip) % count].line;
            self.lip
                .extend_from_slice(&points[line.start as usize + 1..line.end as usize]);
        }
        let length: f64 = self.lip.windows(2).map(|w| w[0].distance(w[1])).sum();
        let reach = DART_AXIS_MM.min(0.5 * length);
        let lip_at = |inner: Option<DVec2>, end: DVec2| {
            inner.map_or(DVec2::ZERO, |inner| (end - inner).normalize_or_zero())
        };
        let mouth = Mouth {
            seg: NONE,
            edges: [index(first), index(last)],
            lips: [
                lip_at(point_along(self.lip.iter().copied(), reach), from),
                lip_at(point_along(self.lip.iter().rev().copied(), reach), to),
            ],
        };
        self.push(from, 0.0, first, index(self.mouths.len()));
        self.mouths.push(mouth);
    }

    /// Closes the ring and measures its segments; checks that it is a
    /// simple polygon, the right way round.
    fn measure(&mut self) -> Result<(), AllowanceError> {
        // The segment from the last point back to the first.
        while self.ring.len() > 1 && self.ring.last() == self.ring.first() {
            self.ring.pop();
            self.segs.pop();
        }
        let n = self.ring.len();
        if n < 3 {
            return Err(AllowanceError::Malformed);
        }
        let mut area = 0.0;
        for i in 0..n {
            let (from, to) = (self.ring[i], self.ring[(i + 1) % n]);
            area += from.perp_dot(to);
            let seg = &mut self.segs[i];
            seg.len = from.distance(to);
            seg.dir = (to - from) / seg.len;
            if !seg.dir.is_finite() {
                return Err(AllowanceError::Malformed);
            }
            seg.out = outward(seg.dir);
            seg.lo = from + seg.width * seg.out;
            seg.hi = to + seg.width * seg.out;
            if seg.mouth != NONE {
                self.mouths[seg.mouth as usize].seg = index(i);
            }
        }
        if !simple(&self.ring, &mut self.order) {
            return Err(AllowanceError::Crossing);
        }
        // Counter-clockwise on the table: negative with y down.
        if area.is_nan() || area >= 0.0 {
            return Err(AllowanceError::Malformed);
        }
        Ok(())
    }

    // -----------------------------------------------------------------------
    // Corners
    // -----------------------------------------------------------------------

    /// Decides every joint: see "Corners" in the [module docs](self). Then
    /// the two stitching lines of every dart, which the strips next to its
    /// mouth end on.
    fn joints(&mut self) {
        let n = self.ring.len();
        self.lengths.clear();
        self.lengths.resize(self.sewn.len(), 0.0);
        for seg in self.segs.iter().filter(|seg| seg.mouth == NONE) {
            self.lengths[seg.edge as usize] += seg.len;
        }
        self.joints.clear();
        for i in 0..n {
            let before = (i + n - 1) % n;
            let joint = self.joint(before, i);
            self.joints.push(joint);
        }
        for k in 0..self.mouths.len() {
            let mouth = self.mouths[k];
            let at = mouth.seg as usize;
            let (along, up) = (self.segs[at].dir, self.segs[at].out);
            let mirrored = |v: DVec2| v - 2.0 * v.dot(along) * along;
            // Mirror images of each other about the fold. If they do not
            // leave the mouth, or lean towards each other (a dart held
            // closed at the mouth and open below: continued, its lips
            // would cross inside the allowance), along the fold.
            let mut leg = (mouth.lips[0] + mirrored(mouth.lips[1])).normalize_or_zero();
            if leg.dot(up).is_nan() || leg.dot(up) < CAP_AXIS_MIN || leg.dot(along) > 0.0 {
                leg = up;
            }
            self.mouths[k].lips = [leg, mirrored(leg)];
            let into = into_dart(leg, along);
            let (first, last) = (at, (at + 1) % n);
            self.joints[first].cuts[0] = Some((into, self.ring[first].dot(into)));
            let into = mirrored(into);
            self.joints[last].cuts[1] = Some((into, self.ring[last].dot(into)));
        }
    }

    /// The joint at `ring[at]`, between the segments `before` and `at`.
    /// Moves the far corners of their strips to the point they share.
    // The widths of two segments of one edge are one number, copied.
    #[allow(clippy::float_cmp)]
    fn joint(&mut self, before: usize, at: usize) -> Joint {
        let n = self.ring.len();
        let (a, b) = (self.segs[before], self.segs[at]);
        let corner = self.ring[at];
        if a.mouth != NONE || b.mouth != NONE {
            // The cap of the dart takes care of it.
            return Joint {
                corner: true,
                ..Joint::PLAIN
            };
        }
        let (cos, sin) = (a.dir.dot(b.dir), a.dir.perp_dot(b.dir).abs());
        let mut joint = Joint {
            corner: sin >= CORNER_TURN_SIN || cos < 0.0,
            ..Joint::PLAIN
        };
        let (w1, w2) = (a.width, b.width);
        if w1 == 0.0 && w2 == 0.0 {
            return joint;
        }
        let (foot1, foot2) = (corner + w1 * a.out, corner + w2 * b.out);
        let turn = orient2d(self.ring[before], corner, self.ring[(at + 1) % n]);
        if turn < 0.0 && sin >= 1e-12 && self.on_fold(&a) != self.on_fold(&b) {
            return self.fold_corner(before, at, &joint);
        }
        if turn < 0.0
            && joint.corner
            && let Some(hem_leaves) = self.hem_of(&a, &b)
            && let Some(mirrored) = self.hem_corner(before, at, hem_leaves)
        {
            return mirrored;
        }
        if turn < 0.0 && joint.corner {
            // A convex corner: no margin of one edge goes beyond the line
            // of the other. For a mitre that is so already next to the
            // corner; the wide margin of an obtuse one is cut.
            let back1 = foot1 - self.cut_back(&a, &b) * a.dir;
            let back2 = foot2 + self.cut_back(&b, &a) * b.dir;
            joint.cuts = [
                Some((b.out, (corner.dot(b.out) + w2).max(back1.dot(b.out)))),
                Some((a.out, (corner.dot(a.out) + w1).max(back2.dot(a.out)))),
            ];
        }
        if turn == 0.0 || sin < 1e-12 {
            // In line. One margin: the two strips share their corner. Two:
            // a step.
            if w1 == w2 {
                self.segs[before].hi = foot1;
                self.segs[at].lo = foot1;
                return joint;
            }
            return joint.with_shape(step(corner, &a, &b, 1.0, true).points());
        }
        if turn < 0.0 {
            // Convex. How far the first line goes on past the corner, and
            // how far before it the second starts.
            let (t1, t2) = ((w2 - w1 * cos) / sin, (w1 - w2 * cos) / sin);
            if t1 >= 0.0 && t2 >= 0.0 {
                let tip = foot1 + t1 * a.dir;
                if cos >= 0.0 {
                    // 90° or more: the two feet are a quarter turn apart at
                    // most, the tip within √2 of the wider margin.
                    self.segs[before].hi = tip;
                    self.segs[at].lo = tip;
                    return joint;
                }
                // Acute: each margin ends where that of the corner of
                // `180° − α` does, or a little farther.
                if let Some(ends) = self.seam_by_a_narrow_margin(corner, &a, &b, cos, sin) {
                    return Joint {
                        ear: Some(ends.0),
                        ..joint.with_shape(&ends.1)
                    };
                }
                let [past1, past2] = acute_ends([w1, w2], cos, sin);
                let (end1, end2) = (foot1 + past1 * a.dir, foot2 - past2 * b.dir);
                return joint.with_shape(&[corner, foot1, end1, end2, foot2]);
            }
            // One margin much wider than the other at an obtuse corner:
            // the line of the narrow one runs through the wide one, which
            // is cut along it, if it is a true corner; else a step.
            return joint.with_shape(step(corner, &a, &b, cos, true).points());
        }
        // Concave: the strips overlap. How far each line goes on past the
        // corner before it meets the other.
        let (t1, t2) = ((w1 * cos - w2) / sin, (w2 * cos - w1) / sin);
        if t1 <= 0.0 && t2 <= 0.0 {
            // Both stop short: at the point where they meet, which the two
            // strips share, if what each loses is inside the other.
            // Each strip is cut where the other covers it: that takes a
            // turn of less than a quarter, or the other strip is behind it.
            let inside = cos > 0.0
                && w1 > 0.0
                && w2 > 0.0
                && -t1 <= 0.5 * a.len
                && -t2 <= 0.5 * b.len
                && w1 * sin <= b.len
                && w2 * sin <= a.len;
            return Joint {
                meets: inside,
                meet: foot1 + t1 * a.dir,
                ..joint
            };
        }
        if !joint.corner {
            return joint.with_shape(step(corner, &a, &b, cos, false).points());
        }
        // A true corner: the line that does not reach the other goes on
        // until it does, within the segment it runs along.
        let fill = if t1 > 0.0 {
            Poly::of(&[corner, foot1, foot1 + t1 * a.dir]).clip(b.dir, corner.dot(b.dir) + b.len)
        } else {
            Poly::of(&[corner, foot2 - t2 * b.dir, foot2]).clip(-a.dir, a.len - corner.dot(a.dir))
        };
        joint.with_shape(fill.points())
    }

    /// How far back from their corner, mm along its cut edge, the line of
    /// the margin of `by` may cut that of `of`: not at all for a seam, else
    /// as far as the edge of `by` is long. See "In terms of shapes" in the
    /// [module docs](self). A cut that would reach farther is moved out.
    fn cut_back(&self, of: &Seg, by: &Seg) -> f64 {
        if self.sewn[of.edge as usize] {
            0.0
        } else {
            self.lengths[by.edge as usize]
        }
    }

    /// What an acute corner adds next to the end of a seam whose neighbour
    /// has a margin so much narrower that the two cannot be joined by one
    /// straight cut: see "A narrow margin next to a seam" in the
    /// [module docs](self). `None` if they can, or if the wide margin is
    /// not that of a seam. `a` arrives at `corner`, `b` leaves it, and
    /// `cos` and `sin` are those of the turn.
    ///
    /// Two shapes that share the edge from the corner to `k`: next to the
    /// seam the end of its margin, down to the level of `k`; next to the
    /// neighbour what its own margin asks for.
    fn seam_by_a_narrow_margin(
        &self,
        corner: DVec2,
        a: &Seg,
        b: &Seg,
        cos: f64,
        sin: f64,
    ) -> Option<([DVec2; 4], [DVec2; 4])> {
        // The wide margin and the narrow one, each with the direction its
        // edge goes on in past the corner.
        let ((wide, along), (narrow, across)) = if a.width > b.width {
            ((a, a.dir), (b, -b.dir))
        } else {
            ((b, -b.dir), (a, a.dir))
        };
        let (deep, thin) = (wide.width, narrow.width);
        if deep <= thin || !self.sewn[wide.edge as usize] {
            return None;
        }
        // Where the margin of the seam ends on the other piece; how far the
        // narrow margin goes round the corner.
        let end = ((thin + deep * cos) / sin).max(0.0);
        let [cap, _] = acute_ends([thin; 2], cos, sin);
        // Without a narrow margin both are zero: the end is square.
        if end > 0.0 && end >= cap {
            return None;
        }
        let (foot, low) = (corner + deep * wide.out, corner + thin * narrow.out);
        let (level, past) = if self.sewn[narrow.edge as usize] && thin > 0.0 {
            // A seam too: its margin ends where its other piece has it, and
            // the cut runs level to there.
            let past = ((deep + thin * cos) / sin).max(cap);
            let height = past * sin + thin * cos;
            (thin.max(height.min(deep)), past)
        } else {
            (thin, cap)
        };
        let k = corner + cap * along + level * wide.out;
        Some((
            [corner, foot, foot + end * along, k],
            [corner, k, low + past * across, low],
        ))
    }

    /// Whether `seg` is a segment of an edge on the fold.
    fn on_fold(&self, seg: &Seg) -> bool {
        seg.mouth == NONE && self.folds.get(seg.edge as usize) == Some(&true)
    }

    /// The joint at `ring[at]`, a convex corner between the fold and
    /// another edge, one of which is the segment `before` and the other
    /// the segment `at`: see "The fold" in the [module docs](self).
    ///
    /// The line of the other edge, at its width `w`, meets the line of the
    /// fold `w / sin τ` past the corner, with `τ` the turn. On the whole
    /// piece that is the tip of the mitre between the edge and its mirror
    /// image, whose bisector is the fold: the strip next to the corner is
    /// continued to it, or, if that corner is acute, ends where
    /// [`acute_ends`] says and the point is cut square across the fold. Where the edge leans over the fold instead (an
    /// obtuse corner) its strip crosses the line of the fold by itself, and
    /// the union is cut along it.
    ///
    /// And as at any true convex corner, no margin of the edge goes beyond
    /// the line of the other, which here is its own mirror image: its
    /// strips, and what the joint at its other end adds, are cut by it.
    fn fold_corner(&mut self, before: usize, at: usize, joint: &Joint) -> Joint {
        let corner = self.ring[at];
        let (a, b) = (self.segs[before], self.segs[at]);
        let fold_arrives = self.on_fold(&a);
        // Along the fold, past the corner; the other edge.
        let (fold, other, past) = if fold_arrives {
            (a, b, a.dir)
        } else {
            (b, a, -b.dir)
        };
        // The corner of the whole piece: between the edge and its image,
        // which runs the other way.
        let image = |v: DVec2| v - 2.0 * v.dot(fold.out) * fold.out;
        let twin = -image(other.dir);
        let mut joint = Joint {
            corner: twin.perp_dot(other.dir).abs() >= CORNER_TURN_SIN || twin.dot(other.dir) < 0.0,
            ..*joint
        };
        if other.out.dot(fold.out) >= 0.0 {
            return joint;
        }
        if joint.corner {
            let across = image(other.out);
            let cut = Some((across, corner.dot(across) + other.width));
            joint.cuts[usize::from(fold_arrives)] = cut;
        }
        let sin = a.dir.perp_dot(b.dir).abs();
        let foot = corner + other.width * other.out;
        let reach = other.width / sin;
        let tip = corner + reach * past;
        let turn = twin.dot(other.dir);
        if turn >= 0.0 {
            if fold_arrives {
                self.segs[at].lo = tip;
            } else {
                self.segs[before].hi = tip;
            }
            return joint;
        }
        // The corner of the whole piece is acute: cut square across the fold,
        // from where the two margins end.
        let [ahead, _] = acute_ends([other.width; 2], turn, twin.perp_dot(other.dir).abs());
        let away = if fold_arrives { -other.dir } else { other.dir };
        let cut = foot + ahead * away;
        let across = corner + (cut - corner).dot(past) * past;
        joint.with_shape(&[corner, across, cut, foot])
    }

    /// The direction, as the outline runs, of the stretch of
    /// [`HEM_TANGENT_SPAN_MM`] of the edge of segment `seg` that ends at
    /// the end of that segment (`back`) or starts at its start: what an
    /// edge arrives at a corner with, or leaves it with. The last segment
    /// alone bears the marks of the simplification of the outline and of a
    /// corner that the flattening has rounded.
    fn run_dir(&self, seg: usize, back: bool) -> DVec2 {
        let n = self.ring.len();
        let edge = self.segs[seg].edge;
        let corner = self.ring[if back { (seg + 1) % n } else { seg }];
        let mut left = HEM_TANGENT_SPAN_MM;
        let mut far = corner;
        let mut k = seg;
        for _ in 0..n {
            let this = self.segs[k];
            if this.edge != edge || this.mouth != NONE {
                break;
            }
            let to = self.ring[if back { k } else { (k + 1) % n }];
            if this.len >= left {
                far = far.lerp(to, left / this.len);
                break;
            }
            left -= this.len;
            far = to;
            k = if back { (k + n - 1) % n } else { (k + 1) % n };
        }
        let dir = if back { corner - far } else { far - corner };
        let dir = dir.normalize_or_zero();
        if dir == DVec2::ZERO {
            self.segs[seg].dir
        } else {
            dir
        }
    }

    /// Which of the segments `a`, which arrives at a corner, and `b`, which
    /// leaves it, is of a hem that is turned up onto the other: `false`
    /// the first, `true` the second, `None` neither, and neither if the one
    /// that faces down is sewn to another piece. See "Corner of a hem" in
    /// the [module docs](self).
    fn hem_of(&self, a: &Seg, b: &Seg) -> Option<bool> {
        let (tilt_a, tilt_b) = (self.tilts[a.edge as usize], self.tilts[b.edge as usize]);
        let most = HEM_FACING_MIN.acos();
        let over = HEM_OVER_SIDE_DEG.to_radians();
        let (edge, leaves) = if tilt_a <= most && tilt_b - tilt_a >= over {
            (a.edge, false)
        } else if tilt_b <= most && tilt_a - tilt_b >= over {
            (b.edge, true)
        } else {
            return None;
        };
        (!self.sewn[edge as usize]).then_some(leaves)
    }

    /// The joint at `ring[at]`, a true convex corner between a hem (the
    /// segment that leaves it if `hem_leaves`, else the one that arrives)
    /// and another edge: see "Corner of a hem" in the [module docs](self).
    /// `None` if the hem has no margin or the other edge leans more than
    /// [`HEM_MIRROR_MIN_COS`] allows: a corner like any other.
    ///
    /// With the hem along the x axis, the piece above it and the other
    /// edge leaving the corner `C` upwards at the angle `α` from the
    /// vertical, the line of that edge, at its width `w`, meets the line of
    /// the hem at `P = C + (w / cos α, 0)`. Below the hem the cutting line
    /// is its mirror image: from `P`, at `−α` from the vertical, down to
    /// the line of the margin of the hem. The shape is what lies between
    /// that line and the end of the strips of the hem, and the strips of
    /// the hem are cut by the same line, which crosses them when the edge
    /// leans over the hem by more than its own margin.
    fn hem_corner(&self, before: usize, at: usize, hem_leaves: bool) -> Option<Joint> {
        let corner = self.ring[at];
        let (a, b) = (self.segs[before], self.segs[at]);
        let (hem, side) = if hem_leaves { (b, a) } else { (a, b) };
        if hem.width == 0.0 {
            return None;
        }
        // Along the hem, out of it past the corner; the outward normal of
        // the other edge next to the corner, and over the stretch that the
        // margin is turned onto.
        let beyond = if hem_leaves { -hem.dir } else { hem.dir };
        let across = outward(if hem_leaves {
            self.run_dir(before, true)
        } else {
            self.run_dir(at, false)
        });
        // The less of the two cosines: where the stretch is not straight,
        // the mirrored line is no nearer to the corner, or to the last
        // segment of the edge, than the margin of the edge.
        let lean = beyond.dot(side.out).min(beyond.dot(across));
        if lean.is_nan() || lean < HEM_MIRROR_MIN_COS {
            return None;
        }
        // The line of the other edge, mirrored about the hem: through the
        // point where it meets the line of the hem.
        let mirrored = across - 2.0 * across.dot(hem.out) * hem.out;
        let on_hem = corner + side.width / lean * beyond;
        let bound = on_hem.dot(mirrored);
        let foot = corner + side.width * side.out;
        let low = corner + hem.width * hem.out;
        // Past where the mirrored line can reach the line of the margin of
        // the hem: it leans by 40° at most, `tan 40° < 1`.
        let far = low + (side.width / lean + hem.width) * beyond;
        let mut shape = Poly::of(&[corner]);
        if (foot - corner).dot(hem.out) < 0.0 {
            // The other edge leans away from the hem: its strip ends above
            // the line of the hem, and its line goes on down to it.
            shape.push(foot);
        }
        shape.push(on_hem);
        shape.push(far);
        shape.push(low);
        let hem_back = low - self.cut_back(&hem, &side) * beyond;
        let hem_cut = Some((mirrored, bound.max(hem_back.dot(mirrored))));
        let side_beyond = if hem_leaves { side.dir } else { -side.dir };
        let side_back = foot - self.cut_back(&side, &hem) * side_beyond;
        let side_bound = corner.dot(hem.out) + hem.width;
        let side_cut = Some((hem.out, side_bound.max(side_back.dot(hem.out))));
        Some(
            Joint {
                corner: true,
                cuts: if hem_leaves {
                    [side_cut, hem_cut]
                } else {
                    [hem_cut, side_cut]
                },
                ..Joint::PLAIN
            }
            .with_shape(shape.clip(mirrored, bound).points()),
        )
    }

    /// Marks the strips that the lines of a joint cut: those next to it,
    /// back along the edge of the piece (one margin) for [`TRIM_REACH_MM`],
    /// as long as it meets no corner and comes to the line at 30° or more:
    /// a strip that runs along the line would be cut all along. Which
    /// strips are cut is a matter of the outline alone, not of the widths:
    /// so the area never drops when a margin grows. Where the cut stops,
    /// the edge between the last strip that is cut and the first that is
    /// not is sealed.
    fn trims(&mut self) {
        let n = self.ring.len();
        for j in 0..n {
            for slot in 0..2 {
                let Some((normal, _)) = self.joints[j].cuts[slot] else {
                    continue;
                };
                // Backwards from the segment that arrives, forwards from
                // the one that leaves: away from the line.
                let (step, away) = if slot == 0 { (n - 1, 1.0) } else { (1, -1.0) };
                let mut seg = if slot == 0 { (j + n - 1) % n } else { j };
                let edge = self.segs[seg].edge;
                let mut last: Option<usize> = None;
                let mut walked = 0.0;
                for _ in 0..n {
                    let this = self.segs[seg];
                    // The joint between this segment and the last one cut.
                    let between = if slot == 0 { (seg + 1) % n } else { seg };
                    let ends = this.mouth != NONE
                        || this.edge != edge
                        || away * this.dir.dot(normal) < CORNER_TURN_SIN
                        || (last.is_some()
                            && (walked >= TRIM_REACH_MM || self.joints[between].corner));
                    if ends {
                        if let Some(last) = last {
                            let to = if slot == 0 { this.hi } else { this.lo };
                            self.joints[between].seals[slot] = Some((to, self.segs[last].dir));
                        }
                        break;
                    }
                    self.segs[seg].cut_by[slot] = index(j);
                    walked += this.len;
                    last = Some(seg);
                    seg = (seg + step) % n;
                }
            }
        }
        // The strips of a concave joint stop where their lines meet, and
        // share that corner, if both are whole or both cut by the same
        // lines: each is then covered by the other where it stops short.
        for at in 0..n {
            let before = (at + n - 1) % n;
            let joint = self.joints[at];
            if joint.meets && self.segs[before].cut_by == self.segs[at].cut_by {
                self.segs[before].hi = joint.meet;
                self.segs[at].lo = joint.meet;
            }
        }
    }

    /// `shape`, which is next to segment `seg`, cut by the lines of the
    /// joints that cut that segment, joint `own` apart.
    fn trimmed(&self, shape: Poly, seg: usize, own: usize) -> Poly {
        let mut shape = shape;
        for (slot, &joint) in self.segs[seg].cut_by.iter().enumerate() {
            if joint as usize == own {
                continue;
            }
            let cut = self
                .joints
                .get(joint as usize)
                .and_then(|joint| joint.cuts[slot]);
            if let Some((normal, bound)) = cut {
                shape = shape.clip(normal, bound);
            }
        }
        shape
    }

    // -----------------------------------------------------------------------
    // Darts
    // -----------------------------------------------------------------------

    /// The cap of mouth `mouth`: its shapes go into the union, what is
    /// drawn of it is returned. See "Darts" in the [module docs](self).
    fn cap(&mut self, mouth: Mouth, centre_x: f64) -> Result<DartCap, AllowanceError> {
        let n = self.ring.len();
        let at = mouth.seg as usize;
        let chord = self.segs[at];
        let (side_a, side_b) = (self.segs[(at + n - 1) % n], self.segs[(at + 1) % n]);
        let (a, b) = (self.ring[at], self.ring[(at + 1) % n]);
        // The fold: the perpendicular bisector of the mouth.
        let (along, up) = (chord.dir, chord.out);
        let middle = 0.5 * (a + b);
        let mirrored = |v: DVec2| v - 2.0 * v.dot(along) * along;
        let [leg_a, leg_b] = mouth.lips;
        // How far along its stitching line each side has its cutting line.
        let reach = |width: f64, rise: f64| {
            if rise * MITER_LIMIT > 1.0 {
                width / rise
            } else {
                MITER_LIMIT * width
            }
        };
        let reach_a = reach(side_a.width, leg_a.dot(side_a.out));
        let reach_b = reach(side_b.width, leg_b.dot(side_b.out));
        let (foot_a, foot_b) = (a + reach_a * leg_a, b + reach_b * leg_b);
        // Which way the fold is pressed.
        let (pressed, onto_first) = if up.y.abs() >= up.x.abs() {
            let nearer = (b.x - centre_x).abs() < (a.x - centre_x).abs();
            (Pressed::Centre, !nearer)
        } else {
            (Pressed::Down, a.y >= b.y)
        };
        // On that side: the cutting line next to the mouth, going away
        // from it, mirrored about the stitching line, and followed to the
        // fold.
        let (foot, leg, away, inward) = if onto_first {
            (foot_a, leg_a, -side_a.dir, along)
        } else {
            (foot_b, leg_b, side_b.dir, -along)
        };
        let edge = 2.0 * away.dot(leg) * leg - away;
        let run = (middle - foot).dot(inward);
        let slope = if edge.dot(inward) > 1e-9 {
            (edge.dot(up) / edge.dot(inward)).clamp(-CAP_SLOPE_MAX, CAP_SLOPE_MAX)
        } else {
            0.0
        };
        let foot_height = (foot - middle).dot(up);
        let height = (foot_height + slope * run).max(CAP_MIN_SHARE * foot_height.max(0.0));
        let tip = middle + height * up;
        let other = middle + mirrored(foot - middle);
        let (first, last) = if onto_first {
            (foot, other)
        } else {
            (other, foot)
        };
        // The cap, and a micron over each stitching line, where the strips
        // and the wedges below end.
        let over_a = -SEAL_MM.min(0.25 * side_a.len) * side_a.dir;
        let over_b = SEAL_MM.min(0.25 * side_b.len) * side_b.dir;
        let mut cap = [a; 9];
        let mut count = 1;
        let mut push = |point: DVec2| {
            cap[count] = point;
            count += 1;
        };
        if first != a {
            push(a + over_a);
            push(first + over_a);
            push(first);
        }
        push(tip);
        if last != b {
            push(last);
            push(last + over_b);
            push(b + over_b);
        }
        push(b);
        self.add(&cap[..count])?;
        // Between each stitching line and the strip that ends before it.
        let into = into_dart(leg_a, along);
        let wedge = Poly::of(&[a, a + side_a.width * side_a.out, foot_a]).clip(into, a.dot(into));
        self.add(wedge.points())?;
        let into = mirrored(into);
        let wedge = Poly::of(&[b, foot_b, b + side_b.width * side_b.out]).clip(into, b.dot(into));
        self.add(wedge.points())?;
        let longer = reach_a.max(reach_b);
        Ok(DartCap {
            edges: mouth.edges,
            mouth: [a, b],
            legs: if onto_first {
                [foot_a, b + longer * leg_b]
            } else {
                [a + longer * leg_a, foot_b]
            },
            fold: [middle, tip],
            pressed,
            onto_first,
        })
    }

    // -----------------------------------------------------------------------
    // The union
    // -----------------------------------------------------------------------

    /// Adds a polygon to the union: on the grid, wound as the outline is,
    /// if it has an area there.
    ///
    /// A shape that reaches beyond the fold goes in with its mirror image:
    /// on the whole piece the same shape of the other half reaches as far
    /// into this one.
    fn add(&mut self, shape: &[DVec2]) -> Result<(), AllowanceError> {
        self.add_as(shape, ShapeType::Subject)?;
        let Some(fold) = self.fold else {
            return Ok(());
        };
        if !shape.iter().any(|&point| fold.beyond(point) > GRID_MM) {
            return Ok(());
        }
        // `add_as` winds it as the others.
        self.image.clear();
        self.image
            .extend(shape.iter().map(|&point| fold.mirror(point)));
        let image = std::mem::take(&mut self.image);
        let added = self.add_as(&image, ShapeType::Subject);
        self.image = image;
        added
    }

    /// Adds a polygon to the union, or to what the union is cut by.
    fn add_as(&mut self, shape: &[DVec2], role: ShapeType) -> Result<(), AllowanceError> {
        self.contour.clear();
        for point in shape {
            let on_grid = grid(*point).ok_or(AllowanceError::Malformed)?;
            if self.contour.last() != Some(&on_grid) {
                self.contour.push(on_grid);
            }
        }
        while self.contour.len() > 1 && self.contour.last() == self.contour.first() {
            self.contour.pop();
        }
        // Wound against the others a shape would cancel what it overlaps.
        // The sign is that of the points that go in, exactly.
        let area = area_twice(&self.contour);
        if self.contour.len() < 3 || area == 0 {
            return Ok(());
        }
        if area > 0 {
            self.contour.reverse();
        }
        self.overlay.add_contour(&self.contour, role);
        Ok(())
    }

    /// The union of the piece, the strips, the corners and the caps: its
    /// outer boundary goes into `out.points`, open.
    fn union(&mut self, centre_x: f64, out: &mut CutLine) -> Result<(), AllowanceError> {
        let n = self.ring.len();
        self.overlay.clear();
        // `add` takes the workspace whole: the ring goes through a buffer
        // of its own.
        let ring = std::mem::take(&mut self.ring);
        let added = self.add(&ring);
        self.ring = ring;
        added?;
        for i in 0..n {
            let before = (i + n - 1) % n;
            let seg = self.segs[i];
            if seg.width > 0.0 {
                let strip = Poly::of(&[self.ring[i], self.ring[(i + 1) % n], seg.hi, seg.lo]);
                self.add(self.trimmed(strip, i, n).points())?;
            }
            let joint = self.joints[i];
            if joint.count > 0 {
                let shape = Poly::of(&joint.shape[..joint.count]);
                let shape = self.trimmed(self.trimmed(shape, before, i), i, i);
                self.add(shape.points())?;
            }
            if let Some(ear) = joint.ear {
                let shape = self.trimmed(self.trimmed(Poly::of(&ear), before, i), i, i);
                self.add(shape.points())?;
            }
            // Where the cut of another joint stops, if its line comes to
            // the edge between the strip that is cut and the one that is
            // not: over that edge, short of its far end.
            for (slot, seal) in joint.seals.into_iter().enumerate() {
                let Some((to, dir)) = seal else { continue };
                let cut = if slot == 0 { i } else { before };
                let by = self.segs[cut].cut_by[slot] as usize;
                let Some((normal, bound)) = self.joints.get(by).and_then(|by| by.cuts[slot]) else {
                    continue;
                };
                let from = self.ring[i];
                let clear = bound - SEAL_MM;
                let length = from.distance(to);
                if (from.dot(normal) > clear || to.dot(normal) > clear) && length > 4.0 * SEAL_MM {
                    let over = SEAL_MM * dir;
                    let to = from.lerp(to, 1.0 - 2.0 * SEAL_MM / length);
                    self.add(&[from - over, from + over, to + over, to - over])?;
                }
            }
        }
        for k in 0..self.mouths.len() {
            // A mouth on the fold: the fold runs across it.
            let at = self.mouths[k].seg as usize;
            let (prev, next) = (self.segs[(at + n - 1) % n], self.segs[(at + 1) % n]);
            if self.on_fold(&prev) && self.on_fold(&next) {
                continue;
            }
            let cap = self.cap(self.mouths[k], centre_x)?;
            out.darts.push(cap);
        }
        // The other half: all that can be reached beyond the fold, as one
        // shape. What the margins close against the fold is then a hole,
        // filled as any other, as it is on the whole piece; and the outer
        // boundary leaves the fold once and comes back to it once.
        let mut lap = 0.0;
        if let Some(fold) = self.fold {
            let (low, high) = (DVec2::splat(-REACH_MM), DVec2::splat(REACH_MM));
            let reach = Poly::of(&[
                low,
                DVec2::new(high.x, low.y),
                high,
                DVec2::new(low.x, high.y),
            ]);
            let across = outward(fold.dir());
            // An upright fold, or a level one, is a line of the grid, and
            // the points of the piece on it are on it there too. Any other
            // is not: the other half laps over it, as every two shapes
            // that touch along an edge do.
            if across.x != 0.0 && across.y != 0.0 {
                lap = SEAL_MM;
            }
            let beyond = reach.clip(-across, lap - fold.ends[0].dot(across));
            self.add_as(beyond.points(), ShapeType::Subject)?;
        }
        self.overlay
            .overlay_into(OverlayRule::Subject, FillRule::NonZero, &mut self.flat);
        // The outer boundary is the largest contour; the others are holes
        // the allowances closed.
        let mut outer = 0..0;
        let mut largest = 0;
        for range in &self.flat.ranges {
            let Some(contour) = self.flat.points.get(range.clone()) else {
                continue;
            };
            let area = area_twice(contour).unsigned_abs();
            if area > largest {
                (outer, largest) = (range.clone(), area);
            }
        }
        let contour = &self.flat.points[outer];
        let off_grid = |p: &IntPoint<i32>| DVec2::new(f64::from(p.x), f64::from(p.y)) * GRID_MM;
        if area_twice(contour) > 0 {
            out.points.extend(contour.iter().rev().map(off_grid));
        } else {
            out.points.extend(contour.iter().map(off_grid));
        }
        if let Some(fold) = self.fold {
            out.fold = Some(onto_fold(&fold, lap, &mut out.points));
        }
        tidy(&mut out.points);
        if out.points.len() >= 3 && simple(&out.points, &mut self.order) {
            Ok(())
        } else {
            Err(AllowanceError::Pinched)
        }
    }
}

/// Unit vector across the stitching line `leg` of a dart, into the dart:
/// towards the end of the mouth that `along` points to.
fn into_dart(leg: DVec2, along: DVec2) -> DVec2 {
    let across = outward(leg);
    if across.dot(along) < 0.0 {
        -across
    } else {
        across
    }
}

/// The angle of a corner, as `(cos, sin)` of its turn (180° less), below
/// which the ends of its margins stay where they are at it: 60°. There the
/// two terms of [`acute_ends`] are equal, for equal margins.
const ACUTE_END_TURN: (f64, f64) = (-0.5, 0.866_025_403_784_438_6);

/// How far past an acute corner the margins `w1`, of the edge that arrives,
/// and `w2`, of the one that leaves, go along their own edges, mm; `cos`
/// (negative) and `sin` are those of the turn. See "The ends of a seam" in
/// the [module docs](self).
///
/// The corner of `180° − α` turns by `α`, and the mitre there goes past it
/// by `(w₂ − w₁ cos α) / sin α`: the formula of every corner. Below 60° the
/// angle is taken for 60°: as `α` drops, `w₂ / sin α` would run away.
///
/// The least keeps the straight cut a margin away from the corner. For equal
/// margins that end at the share `c` of them, the cut is at `sin(α/2) + c
/// cos(α/2)` margins from the corner: 1 for `c = (1 − sin(α/2)) / cos(α/2) =
/// tan(45° − α/4)`. A wider margin on one side only moves it away.
fn acute_ends([w1, w2]: [f64; 2], cos: f64, sin: f64) -> [f64; 2] {
    // The turn is 180° − α: `cos` is −cos α, `sin` is sin α.
    let half_sin = f64::midpoint(1.0, cos).sqrt();
    let half_cos = f64::midpoint(1.0, -cos).sqrt();
    let least = w1.min(w2) * (1.0 - half_sin) / half_cos;
    let (cos, sin) = if cos < ACUTE_END_TURN.0 {
        ACUTE_END_TURN
    } else {
        (cos, sin)
    };
    [
        least.max((w2 + w1 * cos) / sin),
        least.max((w1 + w2 * cos) / sin),
    ]
}

/// What joins two strips of different widths `a`, which arrives at
/// `corner`, and `b`, which leaves it, where the line of the narrow one
/// meets the end of the wide one: on the side of the narrow strip the
/// triangle between that line and the two ends (none at a `convex` joint
/// that is not one), and on the side of the wide strip [`SEAL_MM`] over
/// its end, up to that line. `cos` is that of the turn.
fn step(corner: DVec2, a: &Seg, b: &Seg, cos: f64, convex: bool) -> Poly {
    if a.width > b.width {
        let over = -SEAL_MM.min(0.25 * a.len) * a.dir;
        let meet = corner + b.width / cos * a.out;
        if convex {
            let foot = corner + b.width * b.out;
            Poly::of(&[corner, corner + over, meet + over, meet, foot])
        } else {
            Poly::of(&[corner + over, corner - over, meet - over, meet + over])
        }
    } else {
        let over = SEAL_MM.min(0.25 * b.len) * b.dir;
        let meet = corner + a.width / cos * b.out;
        if convex {
            let foot = corner + a.width * a.out;
            Poly::of(&[corner, foot, meet, meet + over, corner + over])
        } else {
            Poly::of(&[corner - over, corner + over, meet + over, meet - over])
        }
    }
}

/// Takes the other half out of `points`, the outer boundary of the union
/// of a piece on the fold with all that is beyond `fold`, open: what is
/// left runs from where it leaves the fold round the piece to where it
/// comes back to it, and is closed along the fold. Puts on the line of the
/// fold, exactly, every point that the grid, and the `lap` of the other
/// half over the fold, have left within their reach of it. Returns the
/// first and the last of those along the fold (its two ends on the seam
/// line, if there is none).
fn onto_fold(fold: &FoldLine, lap: f64, points: &mut Vec<DVec2>) -> [DVec2; 2] {
    // The corners of the other half are where nothing else can be: on the
    // edge of the reach of the grid.
    let far = |point: &DVec2| point.abs().max_element() >= REACH_MM;
    let count = points.len();
    if let Some(last) = (0..count).find(|&i| far(&points[i]) && !far(&points[(i + 1) % count])) {
        points.rotate_left((last + 1) % count);
    }
    points.retain(|point| !far(point));
    let dir = fold.dir();
    let across = outward(dir);
    let origin = fold.ends[0];
    let mut low = (f64::INFINITY, fold.ends[0]);
    let mut high = (f64::NEG_INFINITY, fold.ends[1]);
    for point in points {
        let off = (*point - origin).dot(across);
        if off.abs() > lap + TIDY_MM {
            continue;
        }
        // An upright fold, which is what the flattening gives, or a level
        // one: the coordinate itself, to the bit.
        if across.y == 0.0 {
            point.x = origin.x;
        } else if across.x == 0.0 {
            point.y = origin.y;
        } else {
            *point -= off * across;
        }
        let along = (*point - origin).dot(dir);
        if along < low.0 {
            low = (along, *point);
        }
        if along > high.0 {
            high = (along, *point);
        }
    }
    [low.1, high.1]
}

/// Drops from the open polygon `points` every point that is within
/// [`TIDY_MM`] of the line through its neighbours: points that were in a
/// line before the grid, and the tip of anything thinner than the grid.
fn tidy(points: &mut Vec<DVec2>) {
    let spare = |a: DVec2, b: DVec2, c: DVec2| {
        let (ab, bc) = (b - a, c - b);
        ab.perp_dot(bc).abs() <= TIDY_MM * ab.length().max(bc.length())
    };
    let mut kept = 0;
    for i in 0..points.len() {
        let point = points[i];
        while kept >= 2 && spare(points[kept - 2], points[kept - 1], point) {
            kept -= 1;
        }
        points[kept] = point;
        kept += 1;
    }
    points.truncate(kept);
    // Across the end of the vector.
    while points.len() > 3 {
        let n = points.len();
        if spare(points[n - 2], points[n - 1], points[0]) {
            points.pop();
        } else if spare(points[n - 1], points[0], points[1]) {
            points.remove(0);
        } else {
            break;
        }
    }
}

/// Closes the cutting line in `out.points`, from its leftmost point, and
/// fills in the rest.
fn finish(piece: &PatternPiece, out: &mut CutLine) {
    let start = (0..out.points.len())
        .min_by(|&i, &j| {
            let (p, q) = (out.points[i], out.points[j]);
            p.x.total_cmp(&q.x).then(p.y.total_cmp(&q.y))
        })
        .unwrap_or(0);
    out.points.rotate_left(start);
    if let Some(&first) = out.points.first() {
        out.points.push(first);
    }
    let low = out.points.iter().copied().reduce(DVec2::min);
    let high = out.points.iter().copied().reduce(DVec2::max);
    out.bbox = [low.unwrap_or_default(), high.unwrap_or_default()];
    out.grain = piece.grain;
}

/// `point` on the grid of the union; `None` if it is not finite or out of
/// the range of `i_overlay`.
fn grid(point: DVec2) -> Option<IntPoint<i32>> {
    let scaled = (point / GRID_MM).round();
    // NaN fails the comparison.
    if scaled.abs().max_element() > REACH_MM / GRID_MM {
        return None;
    }
    // Within ±2³⁰ by the check above.
    #[allow(clippy::cast_possible_truncation)]
    let on_grid = IntPoint::new(scaled.x as i32, scaled.y as i32);
    Some(on_grid)
}

/// Twice the signed area of a contour on the grid, exactly.
fn area_twice(contour: &[IntPoint<i32>]) -> i128 {
    let mut sum = 0;
    for (i, p) in contour.iter().enumerate() {
        let q = contour[(i + 1) % contour.len()];
        sum += i128::from(p.x) * i128::from(q.y) - i128::from(q.x) * i128::from(p.y);
    }
    sum
}

/// A convex polygon of a few corners.
#[derive(Debug, Clone, Copy)]
struct Poly {
    at: [DVec2; Self::MAX],
    len: usize,
}

impl Poly {
    /// A strip is four corners, and each of the two lines that may cut it
    /// adds one.
    const MAX: usize = 8;

    fn of(points: &[DVec2]) -> Self {
        let mut poly = Self {
            at: [DVec2::ZERO; Self::MAX],
            len: 0,
        };
        for &point in points {
            poly.push(point);
        }
        poly
    }

    fn push(&mut self, point: DVec2) {
        if self.len < Self::MAX {
            self.at[self.len] = point;
            self.len += 1;
        }
    }

    fn points(&self) -> &[DVec2] {
        &self.at[..self.len]
    }

    /// The part where `p · normal ≤ bound` (Sutherland & Hodgman 1974, one
    /// plane).
    fn clip(&self, normal: DVec2, bound: f64) -> Self {
        let mut kept = Self::of(&[]);
        for (i, &p) in self.points().iter().enumerate() {
            let q = self.at[(i + 1) % self.len];
            let (over_p, over_q) = (p.dot(normal) - bound, q.dot(normal) - bound);
            if over_p <= 0.0 {
                kept.push(p);
            }
            if (over_p < 0.0 && over_q > 0.0) || (over_p > 0.0 && over_q < 0.0) {
                // From the same end whichever way the edge is walked: two
                // shapes that share the edge get the same point, to the bit.
                kept.push(if (p.x, p.y) < (q.x, q.y) {
                    p.lerp(q, over_p / (over_p - over_q))
                } else {
                    q.lerp(p, over_q / (over_q - over_p))
                });
            }
        }
        kept
    }
}

// ---------------------------------------------------------------------------
// Exact checks
// ---------------------------------------------------------------------------

/// Whether the closed polygon `ring` (open: the last point is not the
/// first) is simple: no two of its segments have a point in common,
/// neighbours apart, which share their end and nothing else. Exact. A
/// sweep along x: `order` is its buffer.
fn simple(ring: &[DVec2], order: &mut Vec<u32>) -> bool {
    let count = ring.len();
    if count < 3 {
        return false;
    }
    let seg = |k: u32| (ring[k as usize], ring[(k as usize + 1) % count]);
    let left = |k: u32| {
        let (from, to) = seg(k);
        from.x.min(to.x)
    };
    order.clear();
    order.extend(0..index(count));
    order.sort_unstable_by(|&i, &j| left(i).total_cmp(&left(j)).then(i.cmp(&j)));
    for (rank, &first) in order.iter().enumerate() {
        let (a, b) = seg(first);
        let right = a.x.max(b.x);
        let (low, high) = (a.y.min(b.y), a.y.max(b.y));
        for &second in &order[rank + 1..] {
            let (c, d) = seg(second);
            if c.x.min(d.x) > right {
                break;
            }
            if c.y.min(d.y) > high || c.y.max(d.y) < low {
                continue;
            }
            let (first, second) = (first as usize, second as usize);
            let meet = if (first + 1) % count == second {
                folded(b, a, d)
            } else if (second + 1) % count == first {
                folded(a, c, b)
            } else {
                segments_meet(a, b, c, d)
            };
            if meet {
                return false;
            }
        }
    }
    true
}

/// Whether the segments `joint → a` and `joint → b` lie on each other for
/// a stretch: in line, on the same side of `joint`. Exact.
fn folded(joint: DVec2, a: DVec2, b: DVec2) -> bool {
    if orient2d(joint, a, b) != 0.0 {
        return false;
    }
    // In line: compare along an axis on which `a` is away from `joint`.
    let same_side = |a: f64, b: f64, joint: f64| {
        if a < joint {
            Some(b < joint)
        } else if a > joint {
            Some(b > joint)
        } else {
            None
        }
    };
    same_side(a.x, b.x, joint.x)
        .or_else(|| same_side(a.y, b.y, joint.y))
        .unwrap_or(true)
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

/// How far from `at` the ray along the unit vector `dir` leaves the closed
/// polyline `line` for the first time, mm; `None` if it does not meet it.
/// For a mark on the paper: in floating point.
fn leaves(line: &[DVec2], at: DVec2, dir: DVec2) -> Option<f64> {
    // A notch on an edge with a margin that the line has just reached.
    const BEHIND_MM: f64 = 1e-6;
    let mut nearest: Option<f64> = None;
    for w in line.windows(2) {
        let (from, span) = (w[0] - at, w[1] - w[0]);
        let across = dir.perp_dot(span);
        if across == 0.0 {
            continue;
        }
        let (depth, along) = (from.perp_dot(span) / across, from.perp_dot(dir) / across);
        if (0.0..=1.0).contains(&along) && depth >= -BEHIND_MM && nearest.is_none_or(|n| depth < n)
        {
            nearest = Some(depth.max(0.0));
        }
    }
    nearest
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(x: f64, y: f64) -> DVec2 {
        DVec2::new(x, y)
    }

    #[test]
    fn a_line_cuts_a_shared_edge_at_the_same_point_from_both_sides() {
        // Two quads that share the edge from (1, 0) to (1.3, 7.1), walked
        // one way by one and the other way by the other.
        let (low, high) = (v(1.0, 0.0), v(1.3, 7.1));
        let left = Poly::of(&[v(0.0, 0.0), low, high, v(0.0, 7.0)]);
        let right = Poly::of(&[low, v(3.0, 0.0), v(3.0, 7.0), high]);
        let normal = v(0.3, 0.9).normalize();
        let on = |poly: Poly| {
            let cut = poly.clip(normal, 3.3);
            let found: Vec<DVec2> = cut
                .points()
                .iter()
                .copied()
                .filter(|p| p.x > 1.0 && p.x < 1.3)
                .collect();
            assert_eq!(found.len(), 1, "{:?}", cut.points());
            found[0]
        };
        assert_eq!(on(left), on(right));
        // What is inside is kept as it is; what is outside goes.
        assert_eq!(left.clip(normal, 100.0).points(), left.points());
        assert_eq!(left.clip(normal, -100.0).points().len(), 0);
    }

    #[test]
    fn tidying_drops_what_is_in_line_and_what_is_thinner_than_the_grid() {
        // A square with a point in the middle of a side, a point a step of
        // the grid off another, and a slit a step wide down to the middle.
        let mut ring = vec![
            v(0.0, 0.0),
            v(5.0, 0.0),
            v(10.0, 0.0),
            v(10.0, 5.0 + GRID_MM),
            v(10.0, 10.0),
            v(5.0 + GRID_MM, 10.0),
            v(5.0, 5.0),
            v(5.0 - GRID_MM, 10.0),
            v(0.0, 10.0),
            v(0.0, 4.0),
        ];
        tidy(&mut ring);
        assert_eq!(
            ring,
            [v(0.0, 0.0), v(10.0, 0.0), v(10.0, 10.0), v(0.0, 10.0)]
        );
        // A corner stays a corner, however short its sides.
        let mut corner = vec![v(0.0, 0.0), v(0.01, 0.0), v(0.01, 0.01), v(0.0, 0.01)];
        tidy(&mut corner);
        assert_eq!(corner.len(), 4);
    }

    #[test]
    fn a_polygon_that_touches_itself_is_not_simple() {
        let mut order = Vec::new();
        let square = [v(0.0, 0.0), v(0.0, 4.0), v(4.0, 4.0), v(4.0, 0.0)];
        assert!(simple(&square, &mut order));
        // Crossing; touching at a point; folding back along a side.
        let bow = [v(0.0, 0.0), v(4.0, 4.0), v(0.0, 4.0), v(4.0, 0.0)];
        assert!(!simple(&bow, &mut order));
        let pinched = [
            v(0.0, 0.0),
            v(0.0, 4.0),
            v(2.0, 4.0),
            v(2.0, 0.0),
            v(3.0, 2.0),
            v(4.0, 4.0),
            v(2.0, 4.0),
            v(5.0, 5.0),
            v(5.0, 0.0),
        ];
        assert!(!simple(&pinched, &mut order));
        let folded = [v(0.0, 0.0), v(0.0, 4.0), v(0.0, 2.0), v(4.0, 0.0)];
        assert!(!simple(&folded, &mut order));
        assert!(!simple(&square[..2], &mut order));
    }

    #[test]
    fn widths_are_brought_into_range() {
        assert_eq!(width(10.0), 10.0);
        assert_eq!(width(0.0), 0.0);
        assert_eq!(width(-3.0), 0.0);
        assert_eq!(width(f64::NAN), 0.0);
        assert_eq!(width(0.5 * ALLOWANCE_MIN_MM), 0.0);
        assert_eq!(width(f64::INFINITY), ALLOWANCE_MAX_MM);
    }
}
