//! Seams, darts, free edges and notches (D36).
//!
//! [`seams`] reads the pieces of a garment, each with its mesh and its
//! printed outline, and writes the [`SeamTable`]: which stretches of the
//! outlines are sewn to which, in which direction, how long each side is on
//! paper, the letter both carry, and where the notches go. Nothing of this
//! is stored in the document: the seams of the M2 are the lines the pieces
//! share.
//!
//! # What is a seam
//!
//! The cut divides every line into **arcs**, stretches between two
//! junctions ([`CutArc`](mou_mesh::cut::CutArc)); an arc has two sides, and
//! each side is a rim arc of the region there
//! ([`RimArc`](crate::piece::RimArc)), which is edge `i` of the outline of
//! that piece ([`PatternEdge`](crate::outline::PatternEdge)). So the pairing
//! is one to one by construction, also where a line is divided for one
//! piece only (a dart that reaches the side from the front divides the side
//! of the back too, at the same point of the body):
//!
//! - both sides on two different pieces: a seam between them
//!   ([`SeamKind::Join`]);
//! - both sides on the same piece, and the two meet along its rim
//!   ([`PieceMesh::is_dart_lip`]): the two lips of a dart, or of the common
//!   stem of a dart drawn as a V ([`SeamKind::Dart`]);
//! - both sides on the same piece, across other stretches of its rim: the
//!   piece goes all the way round something (a skirt in one piece, a front
//!   and a back joined around a side) and the line is where it is sewn to
//!   itself. A seam like any other between two pieces, which here are the
//!   same ([`SeamKind::Join`]): nothing is folded, and the two edges are
//!   on opposite sides of the pattern;
//! - one side only on a piece: a free edge (hem, neckline, armhole). It is
//!   in no seam and has no letter ([`SeamTable::seam_of`] is `None`).
//!
//! A seam has a **direction**, that of the line the arc belongs to. Side 0
//! is the piece on the left of the line: its outline runs with the line.
//! Side 1 is the piece on the right, and its outline runs against it
//! ([`SeamSide::reversed`]). The start of the seam is the first point of
//! the edge of side 0 and the last point of the edge of side 1: those two
//! go together, and so do the other two.
//!
//! # Darts drawn as a V
//!
//! A dart can also be drawn as a triangle: two lines, the **legs**, from
//! one point inside the piece (the apex) to two points of a line of its
//! boundary. The legs are two arcs of the cut, and between them and the
//! line there is a region of its own, the **wedge**. If the wedge has been
//! made a piece, the legs are seams with it, as above. If it has not, it
//! is fabric that is not there: whoever sews the garment sews leg to leg,
//! and the two legs are the two sides of one seam of kind
//! [`SeamKind::Dart`], with its letter, its notches and the comparison of
//! its lengths as any other. They are two lines of the body, so nothing
//! makes them as long as each other: a V drawn askew is [`SeamFit::Off`].
//!
//! The rule reads the rim of the piece and nothing else. Two rim arcs of a
//! piece are the legs of a V when
//!
//! - both border the same region, which is not a piece, and no other arc
//!   of the rim of that piece does;
//! - they follow each other on the rim, with nothing between them but the
//!   lips of an internal cut (the common stem of the two lines, which is a
//!   dart of its own);
//! - the arc before the first and the arc after the second run along one
//!   same line in the same direction: the wedge is cut out of that line,
//!   which goes on across its mouth. A neckline between two shoulders is
//!   not a wedge;
//! - on paper the two are a notch into the piece (the outline turns away
//!   from the piece at the apex: a piece that is itself a triangle standing
//!   on a line has the same arcs), and its mouth is no wider than
//!   [`V_DART_MOUTH_MAX`] times the legs are long: wider than that it is
//!   an opening (a V neck drawn from the line of the neck), not a dart. A
//!   piece that has no outline yet is taken for a dart, so that the
//!   letters do not change while it is being flattened.
//!
//! Mouth and legs are measured on the outline **as it was flattened**
//! ([`SeamInput::base`]), not on the one a hem has lengthened
//! ([`SeamInput::outline`]). A hem prolongs the legs of a V that opens on
//! it and a leg that faces down can be a hem itself, so on the lengthened
//! outline a V near the limit was a dart or not according to the hems, and
//! the hems are decided from what is a leg: the two chased each other
//! (review M2-3, N2). What is a leg is a fact of the cut and of
//! the flattening; the lengths the seam shows are the printed ones.
//!
//! Side 0 is the leg the outline enters the wedge along, from the mouth to
//! the apex; side 1 the other, which the outline runs along from the apex
//! back to the mouth ([`SeamSide::reversed`]): the seam starts at the
//! mouth and ends at the apex on both. [`Seam::arc`] and [`Seam::curve`]
//! are those of side 0. [`SeamTable::legs_of`] lists the legs of a piece,
//! for the cutting line, which caps the mouth of the wedge as it does that
//! of any dart ([`cut_line_with`](crate::allowance::cut_line_with)).
//!
//! A V drawn with **one** taut line through three nodes, from the line to
//! the apex and back, is the same dart: the rim of the piece has its two
//! legs as two stretches, divided at the node of the apex
//! ([`piece`](crate::piece), "The corner of a line that comes back"), and
//! the rule above reads them as it reads two lines. The plan asked for a
//! turn of more than 20° at the node; no angle is measured, because the
//! last condition says more: a mouth no wider than the legs are long is an
//! apex of 60° at most, a turn of 120° or more. With the wedge made a
//! piece the two halves are two seams with it, one after the other in one
//! run.
//!
//! Not recognized, and left as free edges: a wedge whose mouth is on a
//! corner of the piece, between two different lines; a V of one line whose
//! apex is on an edge or a vertex of the mesh of the body, or that has
//! other nodes along its legs (the stretch is not divided).
//!
//! # The centre
//!
//! With the garment drawn on half the body, an edge of a piece that runs
//! along the centre line has nothing across it: the other half is the
//! piece itself, mirrored. What it is, is said edge by edge
//! ([`SeamInput::centre`], [`CentreKind`], D49):
//!
//! - [`CentreKind::Seam`]: the piece is sewn there to its mirrored copy.
//!   One seam of kind [`SeamKind::Join`] whose two sides are the **same
//!   edge**: side 0 on the piece, side 1 on its twin
//!   ([`SeamSide::twin`]). The copy is the piece point for point, so the
//!   two lengths are the same number and the notches are the same marks:
//!   the table has each once, on the piece, without a mate
//!   ([`Notch::mate`] is [`NO_NOTCH`]), and whoever cuts the copy finds
//!   them on it. The seam runs as the outline of the piece does: neither
//!   side is [`reversed`](SeamSide::reversed). It has its letter as any
//!   seam, after the seams of the piece with the pieces before it: its
//!   key is the id of the piece.
//! - [`CentreKind::Fold`] and [`CentreKind::Open`]: nothing is sewn. The
//!   edge is in no seam and has no letter, as any free edge.
//!
//! A kind given to an edge that is sewn to another piece, or that is the
//! lip of a dart, is not read; an edge on the centre is never the leg of
//! a V.
//!
//! The seams that follow each other along one line between the same two
//! pieces are a **run** ([`SeamRun`]): the side of a bodice, in two
//! stretches because a dart arrives in between, is one run of two seams,
//! and its lengths are the sums.
//!
//! # Lengths
//!
//! Rule 4 of the plan: what is measured is what is printed. The length of a
//! side is [`PatternEdge::len_mm`](crate::outline::PatternEdge::len_mm), the
//! polyline of the outline, after the simplification and after anything
//! that has changed the outline since (a lengthened hem). The two sides are
//! the same line of the body, and the flattening keeps the boundary true,
//! so they agree to a few hundredths; a pair that does not is not a panic
//! and does not stop the print (D38): it is [`SeamFit::Off`], with the
//! difference in mm. A side of a piece that has no outline yet is NaN and
//! the seam [`SeamFit::Unmeasured`]: the seam is in the table all the same,
//! so the letters do not change while a piece is being flattened.
//!
//! # Fullness
//!
//! An edge can be **opened** ([`spread`](crate::spread), D52): made longer
//! by a ratio, so that it is gathered, or eased, back to the length of the
//! edge it is sewn to. Then the two sides of the seam are meant to differ,
//! and what must agree is what is under the needle: the **sewn length** of
//! a side, its printed length divided by the ratio of its edge
//! ([`SeamInput::fullness`], [`Seam::fullness`], [`Seam::sewn_mm`]).
//! [`Seam::diff_mm`], [`Seam::fit`], the runs and [`SeamTable::worst`]
//! compare sewn lengths, with the same [`SEAM_TOL_MM`]: a difference that
//! is wanted is not a defect, and one that is not is still shown. The two
//! numbers do not come from the same place (the ratio is what the document
//! asks, the length is measured on the outline as it was opened), so an
//! opening that was refused, or that gave another length, is
//! [`SeamFit::Off`].
//!
//! Dividing by 1 changes no bit: with every ratio 1, or none given, the
//! table is the one it was before there were ratios.
//!
//! [`Seam::gather`] says which side is gathered onto the other and from
//! which length to which. The two lips of a dart, and the two legs of one
//! drawn as a V, are never gathered: a ratio given to them is not read
//! ([`Seam::fullness`] is 1 on both), so a lip that has been opened all
//! the same shows as a seam that does not match.
//!
//! # Letters
//!
//! Seam `i` of the table has the letter `i` ([`letters`]: A, B, … Z, AA,
//! …). The table is sorted by
//!
//! 1. the greater of the ids of the two pieces ([`SeamInput::id`]),
//! 2. the arc, which is: the key of the line, then the place along it
//!    (the cut numbers the arcs line after line, each from its start);
//!    the two seams along the halves of an arc divided at a corner, in
//!    the order of the line.
//!
//! Ids of pieces only grow (D32), so **a new piece never changes the
//! letters that are there**: its seams, with whatever it is sewn to, come
//! after all the others. Neither does the order in which the pieces are
//! given, nor a change of size. What does: taking a piece away (the seams
//! of the later pieces move up), and a new junction on a line (the arcs
//! after it are renumbered).
//!
//! # Notches
//!
//! A [`Notch`] is a point of an edge, as the distance along the printed
//! edge, with the point and the outward direction to draw it. Two kinds:
//!
//! - [`NotchKind::Along`], in pairs, one on each side of a seam. Every
//!   [`NOTCH_SPACING_MM`] from the start of the seam (not from both ends:
//!   the marks are then not symmetric, and a seam pinned the wrong way
//!   round shows). The start is where the seam starts **on the body**: a
//!   seam continued by a lengthened hem ([`hem`](crate::hem)) keeps its
//!   notches where they were, and has others at the same spacing along
//!   the new stretch, the first where the old hem was if that is not a
//!   corner. The lips of a dart that get none that way (a short
//!   dart, or one closed where the notch would be) get one pair at half
//!   their length, if there is room there. The two sides of a seam may
//!   differ, by a hair or by a ratio that is wanted, so a pair is at the
//!   same *fraction* of both: with `L₀`, `L₁` the printed lengths, `S₀`,
//!   `S₁` the sewn ones and `S = (S₀ + S₁) / 2`, the notch at `d` from the
//!   start, counted in sewn mm, is at `d · L₀ / S` on side 0 and
//!   `d · L₁ / S` on side 1. Without ratios the two distances differ by
//!   less than the two sides do, and the difference is spread along the
//!   seam instead of gathering at its end (D36). On a side opened by `r`
//!   the notches are `r` × 100 mm apart: between two of them goes the
//!   fabric that is gathered between the two they pair with, which is how
//!   the fullness is spread evenly (D52). A stretch a hem has added before
//!   the start is counted in sewn mm too.
//! - [`NotchKind::Split`], at the junction between two edges of a piece
//!   that follow each other **along the same line**, when at least one is
//!   sewn. It is where the other side of the seam is divided and this one
//!   is not: the back of a bodice has one where the side dart of the front
//!   arrives, and a piece sewn to two others along one line has one where
//!   the first ends and the second starts. It has no mate: what it meets
//!   on the other piece is an end of an edge.
//!
//! There are no notches at the ends of a seam, which are corners of the
//! outline. No notch is nearer than [`NOTCH_CLEARANCE_MM`] along its edge
//! to an end of the edge that is a corner, to a corner inside the edge
//! (a turn of more than 30°), or to a point where the lips of a dart are
//! welded ([`PatternPiece::welds`]): a pair is dropped whole if either of
//! its notches would be. A seam that is not measured has no notches.
//!
//! # Cost
//!
//! One sort of the sides (a few dozen), one of the seams, one of the
//! notches, and a walk along an edge for every notch. No hashing: the same
//! input gives the same bytes. Nothing is allocated once the table has
//! grown to the size of the garment.

use std::ops::Range;

use glam::DVec2;
use mou_math::orient2d;

use crate::hem::prolonged_mm;
use crate::outline::{CentreKind, PatternPiece};
use crate::piece::{NO_ARC, PieceMesh, RimKind};
use crate::turn::Turns;

/// Two sides that differ by more than this on paper, mm, do not match
/// ([`SeamFit::Off`]): the difference D36 shows beside the letter.
pub const SEAM_TOL_MM: f64 = 0.5;

/// Distance between the notches along a seam, from its start, mm (D36).
pub const NOTCH_SPACING_MM: f64 = 100.0;

/// No notch is nearer than this, mm along the edge, to a corner or to a
/// welded point. A seam allowance is 10 mm by default: a notch nearer to a
/// corner than that would be drawn in the wedge of the corner.
pub const NOTCH_CLEARANCE_MM: f64 = 15.0;

/// Cosine of the turn between two segments from which their common point
/// is a corner: 30°. The simplification leaves turns of 20° on a curve of
/// 10 mm of radius, and less on anything wider.
pub const NOTCH_CORNER_COS: f64 = 0.866_025_403_784_438_6;

/// At most this many notches of a seam on each side: a seam of more than
/// six metres has no more.
pub const NOTCH_MAX_PER_SEAM: u32 = 64;

/// The legs of a V are a dart if the mouth between them, on paper, is no
/// wider than this many times their mean length: an apex angle of 60°. The
/// widest darts of a bodice (a bust dart on a large size: 115 mm of mouth
/// on 140 of leg) are within it; a V neck drawn from the line of the neck
/// is wider than it is deep, or nearly.
pub const V_DART_MOUTH_MAX: f64 = 1.0;

/// A side gathered onto the other by less than this ratio is **eased**
/// (the cap of a sleeve into its armhole: the fullness is worked in and no
/// gathers show); from this ratio on it is **gathered**. Read by
/// [`Gather::is_ease`], for the words on the table and in the print (D52).
pub const GATHER_MIN_RATIO: f64 = 1.1;

/// "No seam": [`Notch::seam`] never is, [`SeamTable::seam_of`] says `None`.
pub const NO_SEAM: u32 = u32::MAX;

/// [`Notch::mate`] of a notch that has no twin on the other side.
pub const NO_NOTCH: u32 = u32::MAX;

/// In [`Seam::run`] until the seams are sorted: bit 0, the legs of a V;
/// the bits above, for a seam along a half of an arc divided at a corner,
/// which of the halves along the line.
const IS_WEDGE: u32 = 1;

// ---------------------------------------------------------------------------
// Public types
// ---------------------------------------------------------------------------

/// A piece of the garment, as [`seams`] reads it.
#[derive(Debug, Clone, Copy)]
pub struct SeamInput<'a> {
    /// The id of the piece in the document (`PieceId`): only its order
    /// counts, for the letters.
    pub id: u32,
    /// The region of the cut the piece is.
    pub region: u32,
    /// The mesh of the piece, extracted from that region of the current
    /// cut.
    pub mesh: &'a PieceMesh,
    /// Its outline as it will be printed; empty if the piece has not been
    /// flattened yet. Edge `i` is rim arc `i` of `mesh`.
    pub outline: &'a PatternPiece,
    /// The outline **before any hem was lengthened**, as
    /// [`outline`](crate::outline::outline) wrote it: the same edges as
    /// `outline`, which is `base` itself for a piece without a lengthened
    /// hem. The rule of the darts drawn as a V measures mouth and legs
    /// here and nowhere else, so that whether two edges are legs never
    /// depends on a hem (see the [module docs](self)); lengths, notches
    /// and everything printed are read on `outline`.
    pub base: &'a PatternPiece,
    /// What the edges along the centre line of the body are: one for each
    /// edge, `None` for those that are not on the centre; empty if none
    /// is. See "The centre" in the [module docs](self). A slice of another
    /// length is read as empty.
    pub centre: &'a [Option<CentreKind>],
    /// By how much each edge has been opened: the ratio the document asks
    /// for, one for each edge, 1 for an edge that is as it was flattened;
    /// empty if none is opened. See "Fullness" in the [module docs](self).
    /// A slice of another length is read as empty; a ratio that is not a
    /// number, or is below 1, as 1. `outline` is the opened outline, whose
    /// lengths are divided by these; `base` is not opened.
    pub fullness: &'a [f64],
}

/// What a seam joins.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeamKind {
    /// Two pieces along a line they share; or one piece that goes round
    /// something, sewn to itself along the line that opens it; or a piece
    /// and its mirrored copy along the centre ([`SeamSide::twin`]).
    Join,
    /// Two edges of one piece: the two lips of an internal cut, or the two
    /// legs of a dart drawn as a V whose wedge is not a piece.
    Dart,
}

/// One side of a seam: an edge of the outline of a piece.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SeamSide {
    /// Index of the piece in the slice given to [`seams`].
    pub piece: u32,
    /// Index of the edge in [`PatternPiece::edges`] (and of the rim arc).
    pub edge: u32,
    /// Whether the edge, in the order of the outline, runs from the end of
    /// the seam to its start. Side 0 never does, side 1 always, unless it
    /// is a twin.
    pub reversed: bool,
    /// Whether this side is on the mirrored copy of `piece`, not on the
    /// piece: side 1 of a seam along the centre ([`CentreKind::Seam`]).
    /// `edge` is then the edge of side 0, read on the outline of the
    /// piece, which the copy mirrors.
    pub twin: bool,
}

/// Whether the two sides of a seam, or of a run, are as long as each other.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SeamFit {
    /// They differ by no more than the tolerance.
    Matched,
    /// They differ by more: side 1 is `mm` longer than side 0 (shorter if
    /// negative).
    Off {
        /// Length of side 1 minus length of side 0, mm.
        mm: f64,
    },
    /// A side has no outline yet, or a length that is not a number.
    Unmeasured,
}

/// The fit of two lengths within `tol_mm`.
fn fit_of(len_mm: [f64; 2], tol_mm: f64) -> SeamFit {
    let mm = len_mm[1] - len_mm[0];
    if !mm.is_finite() {
        SeamFit::Unmeasured
    } else if mm.abs() <= tol_mm {
        SeamFit::Matched
    } else {
        SeamFit::Off { mm }
    }
}

/// Two edges that are sewn together. See the [module docs](self).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Seam {
    /// The arc of the cut both sides are on; for the legs of a V, which
    /// are two arcs or the two halves of one, that of side 0.
    pub arc: u32,
    /// Key of the line the arc belongs to (the oldest, where several run
    /// together).
    pub curve: u32,
    pub kind: SeamKind,
    /// Side 0: the piece on the left of the line; side 1: on the right.
    /// The same piece for a dart, and for a piece sewn to itself. Along
    /// the centre: the piece, and its mirrored copy.
    pub sides: [SeamSide; 2],
    /// The letter, as a number: 0 is A ([`letters`]). It is the index of
    /// the seam in [`SeamTable::seams`].
    pub label: u32,
    /// Printed length of each side, mm; NaN for a piece without outline.
    pub len_mm: [f64; 2],
    /// By how much the edge of each side has been opened
    /// ([`SeamInput::fullness`]): 1 or more. Always 1 on both sides of a
    /// [`SeamKind::Dart`].
    pub fullness: [f64; 2],
    /// Index of its run in [`SeamTable::runs`].
    pub run: u32,
}

/// The side of a seam that is longer than the other on purpose, and is
/// gathered (or eased) onto it. See [`Seam::gather`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Gather {
    /// Which of [`Seam::sides`]: 0 or 1.
    pub side: usize,
    /// The printed length of that side, mm.
    pub from_mm: f64,
    /// The printed length of the other side, mm: what `from_mm` is
    /// gathered to under the needle.
    pub to_mm: f64,
    /// The ratio that was asked for: the fullness of `side` over that of
    /// the other, more than 1. `from_mm / to_mm` is this ratio to within
    /// what [`Seam::fit`] says.
    pub ratio: f64,
}

impl Gather {
    /// Whether the side is eased rather than gathered: the ratio asked for
    /// is below [`GATHER_MIN_RATIO`]. Read on the ratio of the document,
    /// not on the measured lengths, so that the word does not change from
    /// one size to the next.
    pub fn is_ease(&self) -> bool {
        self.ratio < GATHER_MIN_RATIO
    }
}

/// Printed lengths as sewn: each divided by the ratio of its edge. A ratio
/// of 1 gives the same bits.
fn sewn_of(len_mm: [f64; 2], fullness: [f64; 2]) -> [f64; 2] {
    [len_mm[0] / fullness[0], len_mm[1] / fullness[1]]
}

impl Seam {
    /// The length of each side as it is sewn, mm: the printed length
    /// divided by the ratio its edge was opened by. The printed length
    /// itself, bit for bit, for an edge that was not opened.
    pub fn sewn_mm(&self) -> [f64; 2] {
        sewn_of(self.len_mm, self.fullness)
    }

    /// Sewn length of side 1 minus that of side 0, mm; NaN if not
    /// measured.
    pub fn diff_mm(&self) -> f64 {
        let [a, b] = self.sewn_mm();
        b - a
    }

    /// Whether the two sides match, as sewn, within [`SEAM_TOL_MM`].
    pub fn fit(&self) -> SeamFit {
        fit_of(self.sewn_mm(), SEAM_TOL_MM)
    }

    /// Whether the two sides match, as sewn, within `tol_mm`.
    pub fn fit_within(&self, tol_mm: f64) -> SeamFit {
        fit_of(self.sewn_mm(), tol_mm)
    }

    /// The side that is gathered onto the other, if the two were opened by
    /// different ratios: the one opened more, from its printed length to
    /// the printed length of the other. `None` if the ratios are the same
    /// (nothing opened, or both alike: a centre sewn to its mirrored copy
    /// always), for a dart, and for a seam that is not measured.
    ///
    /// It says what was asked, whatever [`fit`](Self::fit) says: a seam
    /// that is [`SeamFit::Off`] is still gathered, to a length that is not
    /// the one wanted.
    pub fn gather(&self) -> Option<Gather> {
        let [f0, f1] = self.fullness;
        let side = match f0.partial_cmp(&f1)? {
            std::cmp::Ordering::Greater => 0,
            std::cmp::Ordering::Less => 1,
            std::cmp::Ordering::Equal => return None,
        };
        let (from_mm, to_mm) = (self.len_mm[side], self.len_mm[1 - side]);
        (from_mm.is_finite() && to_mm.is_finite()).then(|| Gather {
            side,
            from_mm,
            to_mm,
            ratio: self.fullness[side] / self.fullness[1 - side],
        })
    }
}

/// The seams that follow each other along one line between the same two
/// pieces: what one sews in one go.
#[derive(Debug, Clone, PartialEq)]
pub struct SeamRun {
    /// Key of the line.
    pub curve: u32,
    /// Its seams in [`SeamTable::seams`], in the direction of the line.
    pub seams: Range<u32>,
    /// Sum of the printed lengths of each side, mm.
    pub len_mm: [f64; 2],
    /// Sum of the sewn lengths of each side ([`Seam::sewn_mm`]), mm: the
    /// same bits as `len_mm` if no edge of the run was opened.
    pub sewn_mm: [f64; 2],
}

impl SeamRun {
    /// Sewn length of side 1 minus that of side 0, mm; NaN if not
    /// measured.
    pub fn diff_mm(&self) -> f64 {
        self.sewn_mm[1] - self.sewn_mm[0]
    }

    /// Whether the two sides match, as sewn, within [`SEAM_TOL_MM`].
    pub fn fit(&self) -> SeamFit {
        fit_of(self.sewn_mm, SEAM_TOL_MM)
    }
}

/// Why a notch is where it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum NotchKind {
    /// One of a pair along a seam, at the same fraction of its two sides.
    Along,
    /// At the junction of two edges of the piece that go on along the same
    /// line: the seam changes here, the outline does not turn.
    Split,
}

/// A mark on an edge of a piece that lines it up with the edge it is sewn
/// to. See the [module docs](self).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Notch {
    /// The seam it belongs to: index into [`SeamTable::seams`].
    pub seam: u32,
    /// Index of the piece in the slice given to [`seams`].
    pub piece: u32,
    /// The edge of that piece it is on, which is a side of `seam`.
    pub edge: u32,
    /// Where: mm along the printed edge from its first point, in the order
    /// of the outline.
    pub s_mm: f64,
    /// The same, from the start of the seam: what the notch it pairs with
    /// has too, on its own edge, to within the difference of the two sides
    /// if neither was opened. In general the two are at the same fraction
    /// of their edges: each is this over the printed length of its side.
    pub from_start_mm: f64,
    /// The point, in the frame of the piece ([`PatternPiece::points`]).
    pub at: DVec2,
    /// Unit vector across the edge, away from the piece.
    pub dir: DVec2,
    pub kind: NotchKind,
    /// The notch it goes on top of when the seam is sewn: index into
    /// [`SeamTable::notches`]; [`NO_NOTCH`] for a [`NotchKind::Split`],
    /// and for a notch of a seam along the centre, whose mate is itself
    /// on the mirrored copy of the piece.
    pub mate: u32,
}

/// The letters of label `label`: see [`letters`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SeamLetters {
    /// Right-aligned.
    bytes: [u8; 7],
    start: u8,
}

impl SeamLetters {
    /// The letters as text.
    pub fn as_str(&self) -> &str {
        // Only ASCII capitals are written.
        std::str::from_utf8(&self.bytes[usize::from(self.start)..]).unwrap_or("")
    }
}

impl std::fmt::Display for SeamLetters {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The letters of a seam: 0 is A, 25 is Z, 26 is AA, 27 is AB, as the
/// columns of a spreadsheet. Does not allocate.
pub fn letters(label: u32) -> SeamLetters {
    let mut bytes = [b'A'; 7];
    let mut start = bytes.len();
    // Bijective base 26: u32::MAX has seven digits.
    let mut n = u64::from(label) + 1;
    while n > 0 && start > 0 {
        n -= 1;
        start -= 1;
        // `n % 26` is below 26.
        bytes[start] = b'A' + u8::try_from(n % 26).unwrap_or(0);
        n /= 26;
    }
    SeamLetters {
        bytes,
        start: u8::try_from(start).unwrap_or(0),
    }
}

/// A run of seams that is sewn before a line it meets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct EndsOn {
    run: u32,
    /// The curve of the line.
    on: u32,
    /// Whether it goes on beyond the line wherever they meet: it crosses it, and
    /// could be sewn after it too.
    crosses: bool,
}

/// How far from straight an edge of the centre is, mm, that goes under the crotch: that of a bodice
/// or of a skirt bends by a few.
const CROTCH_BEND_MM: f64 = 15.0;

/// The steps sewn, and those still to sew.
type Sewn<'a> = (&'a [SeamStep], &'a [SeamStep]);

/// The seams and notches of a garment. See the [module docs](self).
///
/// Reused from one call of [`seams`] to the next: it holds its own work
/// buffers.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SeamTable {
    /// The seams, in the order of their letters.
    pub seams: Vec<Seam>,
    /// The runs, in the order of their first seam; every seam is in one.
    pub runs: Vec<SeamRun>,
    /// The notches, by piece, then by edge, then along the edge.
    pub notches: Vec<Notch>,
    /// Per piece, where its edges start in `edge_seam`; one more at the end.
    edge_first: Vec<u32>,
    /// Per edge of every piece: its seam, or `NO_SEAM`.
    edge_seam: Vec<u32>,
    /// Per piece, where its notches start; one more at the end.
    notch_first: Vec<u32>,
    /// Work: the sides of the arcs that are on a piece, as
    /// `[arc, side, piece, edge]`.
    sides: Vec<[u32; 4]>,
    /// Work: per pair of notches, the first of the two.
    pair_first: Vec<u32>,
    /// The seams that are the legs of a V, as indices into `seams`,
    /// increasing.
    wedges: Vec<u32>,
    /// Per piece, whether an edge of it is on the centre of the body.
    central: Vec<bool>,
    /// The runs that are sewn before a line they end on or cross.
    ends_on: Vec<EndsOn>,
    /// The other way round of those that cross: the runs of the line, and the line that crosses it.
    crossed: Vec<EndsOn>,
    /// Work: the seams that meet at a point.
    around: Vec<u32>,
}

impl SeamTable {
    /// An empty table.
    pub fn new() -> Self {
        Self::default()
    }

    /// Empties the table, keeping its buffers.
    pub fn clear(&mut self) {
        self.seams.clear();
        self.runs.clear();
        self.notches.clear();
        self.edge_first.clear();
        self.edge_seam.clear();
        self.notch_first.clear();
        self.sides.clear();
        self.pair_first.clear();
        self.wedges.clear();
        self.central.clear();
        self.ends_on.clear();
        self.crossed.clear();
    }

    /// The same seams of the pieces turned ([`crate::turn`]); `moved` is told, for each piece with
    /// notches, which of them comes first now, and how many there are.
    pub fn turn(&mut self, turns: &Turns, mut moved: impl FnMut(usize, usize, usize)) {
        for side in self.seams.iter_mut().flat_map(|s| &mut s.sides) {
            turns.set(side.piece, &mut side.edge);
        }
        for (piece, of) in (0..).zip(self.edge_first.windows(2)) {
            let own = self.edge_seam.get_mut(of[0] as usize..of[1] as usize);
            turns.list(piece, own.unwrap_or(&mut []));
        }
        let mut place: Vec<u32> = (0..small(self.notches.len())).collect();
        for (piece, of) in (0..).zip(self.notch_first.windows(2)) {
            let (from, to) = (of[0] as usize, of[1] as usize);
            let Some(own) = self.notches.get_mut(from..to).filter(|n| !n.is_empty()) else {
                continue;
            };
            let (first, count) = (turns.first(piece), own.len());
            let k = own.partition_point(|n| (n.edge as usize) < first) % count;
            for notch in &mut *own {
                turns.set(piece, &mut notch.edge);
            }
            own.rotate_left(k);
            for (i, place) in place[from..to].iter_mut().enumerate() {
                *place = small(from + (i + count - k) % count);
            }
            moved(piece as usize, k, count);
        }
        for notch in &mut self.notches {
            if let Some(&to) = place.get(notch.mate as usize) {
                notch.mate = to;
            }
        }
    }

    /// The seam edge `edge` of piece `piece` is a side of: an index into
    /// [`SeamTable::seams`]. `None` for a free edge, and for a piece or an
    /// edge that is not there.
    pub fn seam_of(&self, piece: usize, edge: usize) -> Option<u32> {
        let first = *self.edge_first.get(piece)? as usize;
        let end = *self.edge_first.get(piece + 1)? as usize;
        let seam = *self.edge_seam.get(first..end)?.get(edge)?;
        (seam != NO_SEAM).then_some(seam)
    }

    /// The letter of edge `edge` of piece `piece`, as a number
    /// ([`letters`]); `None` for a free edge.
    pub fn label_of(&self, piece: usize, edge: usize) -> Option<u32> {
        let seam = self.seam_of(piece, edge)?;
        self.seams.get(seam as usize).map(|seam| seam.label)
    }

    /// The notches of piece `piece`, by edge and then along the edge.
    pub fn notches_of(&self, piece: usize) -> &[Notch] {
        let range = match (self.notch_first.get(piece), self.notch_first.get(piece + 1)) {
            (Some(&first), Some(&end)) => first as usize..end as usize,
            _ => 0..0,
        };
        self.notches.get(range).unwrap_or(&[])
    }

    /// The darts of piece `piece` that are drawn as a V and sewn leg to leg
    /// (see the [module docs](self)): for each, the edge of the leg the
    /// outline enters the wedge along and that of the leg it leaves it
    /// along, in the order of the seams. What
    /// [`cut_line_with`](crate::allowance::cut_line_with) is given.
    pub fn legs_of(&self, piece: usize) -> impl Iterator<Item = [u32; 2]> + '_ {
        self.wedges
            .iter()
            .filter_map(|&seam| self.seams.get(seam as usize))
            .filter(move |seam| seam.sides[0].piece as usize == piece)
            .map(|seam| [seam.sides[0].edge, seam.sides[1].edge])
    }

    /// Whether piece `piece` has an edge on the centre of the body: no part of
    /// a sleeve has.
    pub fn is_central(&self, piece: u32) -> bool {
        self.central.get(piece as usize).copied().unwrap_or(false)
    }

    /// Which side of the seams along line `curve` is a sleeve set into a closed
    /// armhole; `None` if they are not that. On each side of the line the edges
    /// along it follow one another in a ring, through the seams that arrive
    /// there and close the two tubes. A line that reaches a free edge or the
    /// centre of the body does not: its two sides are flat, or half of a tube.
    /// Of the two, the sleeve is the one that is not on the centre of the body:
    /// a waist all round, with both or neither on it, is no armhole.
    pub fn sleeve_side(&self, curve: u32) -> Option<usize> {
        let mut own =
            (self.seams.iter()).filter(move |s| s.kind == SeamKind::Join && s.curve == curve);
        let [a, b] = [0, 1].map(|k| own.clone().any(|s| self.is_central(s.sides[k].piece)));
        (a != b && own.next().is_some() && self.is_round(curve)).then_some(usize::from(a))
    }

    /// Whether line `curve` joins two parts that are closed all round there, as a
    /// sleeve and its armhole, or a bodice and a skirt with no seam at the centre.
    pub fn is_round(&self, curve: u32) -> bool {
        let mut own =
            (self.seams.iter()).filter(move |s| s.kind == SeamKind::Join && s.curve == curve);
        own.clone().next().is_some()
            && own.all(|seam| {
                !seam.sides[1].twin
                    && [0, 1].into_iter().all(|side| {
                        let on = |end| self.goes_on(seam, side, end);
                        on(false) && on(true)
                    })
            })
    }

    /// Whether other seams end on line `curve`, and are sewn before it.
    pub fn is_crossed(&self, curve: u32) -> bool {
        self.ends_on.iter().any(|end| end.on == curve)
    }

    /// Whether, at the end (`end`) or at the start of side `side` of `seam`,
    /// its line goes on along the same side of it: round the point, through
    /// the seams that arrive there, to another edge of the line before the
    /// other side of `seam`.
    fn goes_on(&self, seam: &Seam, side: usize, end: bool) -> bool {
        let from = seam.sides[side];
        let (mut piece, mut edge, mut end) = (from.piece, from.edge, end);
        // Each edge is passed once from each of its ends.
        for _ in 0..2 * self.edge_seam.len() {
            // The other edge of the piece at this corner.
            let ends =
                (self.edge_first.get(piece as usize)).zip(self.edge_first.get(piece as usize + 1));
            let Some(count) = ends.map(|(a, b)| b - a).filter(|&n| n > 0) else {
                return false;
            };
            edge = (edge + if end { 1 } else { count - 1 }) % count;
            end = !end;
            let next = self.seam_of(piece as usize, edge as usize);
            let Some(next) = next.and_then(|n| self.seams.get(n as usize)) else {
                return false;
            };
            let k = usize::from((next.sides[0].piece, next.sides[0].edge) != (piece, edge));
            if next.curve == seam.curve && next.kind == SeamKind::Join {
                // Not back at the other side of the same line.
                return k == side;
            }
            if next.sides[1].twin {
                return false;
            }
            // Across it: the two edges run opposite ways.
            let other = next.sides[1 - k];
            end ^= next.sides[k].reversed != other.reversed;
            (piece, edge) = (other.piece, other.edge);
        }
        false
    }

    /// From the end (`end`) or the start of edge `edge` of `piece`, through its
    /// seam: the edge on the other side and which end of it is there. `None` on a
    /// free edge and on the centre of the body.
    fn across(&self, (piece, edge, end): (u32, u32, bool)) -> Option<(u32, u32, bool)> {
        let seam = self.seam_of(piece as usize, edge as usize)?;
        let sides = &self.seams.get(seam as usize)?.sides;
        let k = usize::from((sides[0].piece, sides[0].edge) != (piece, edge));
        let other = sides[1 - k];
        let end = end ^ (sides[k].reversed != other.reversed);
        (!sides[1].twin).then_some((other.piece, other.edge, end))
    }

    /// The seams that meet at the end of edge `edge` of `piece`, into `around`:
    /// from it, round the point both ways, as far as the edges are sewn.
    fn meet(&self, piece: u32, edge: u32, around: &mut Vec<u32>) {
        around.clear();
        let count = |piece: u32| {
            let first = |p: u32| self.edge_first.get(p as usize).copied().unwrap_or(0);
            first(piece + 1).saturating_sub(first(piece)).max(1)
        };
        let after = |(piece, edge, end): (u32, u32, bool)| {
            let n = count(piece);
            (piece, (edge + if end { 1 } else { n - 1 }) % n, !end)
        };
        let from = (piece, edge, true);
        for mut at in [from, after(from)] {
            for _ in 0..self.edge_seam.len() {
                let Some(seam) = self.seam_of(at.0 as usize, at.1 as usize) else {
                    break;
                };
                if !around.contains(&seam) {
                    around.push(seam);
                }
                let Some(other) = self.across(at) else {
                    break;
                };
                at = after(other);
                if at == from {
                    break;
                }
            }
        }
    }

    /// Fills `ends_on`. Where seams meet, a line that goes on past the point is sewn
    /// after those that end on it: a waist after the sides above and below it, an
    /// armhole after the shoulder. Every line goes on past the centre of the body,
    /// in the mirrored copy; the centre itself only if it is sewn on both sides of
    /// the point. Of two lines that both go on, the centre is last, else a sleeve
    /// set in, which waits for all the seams of the sleeve, else the one with the
    /// later letter.
    fn find_ends(&mut self) {
        let mut around = std::mem::take(&mut self.around);
        let mut ends_on = std::mem::take(&mut self.ends_on);
        let mut crossed = std::mem::take(&mut self.crossed);
        for piece in 0..small(self.edge_first.len().saturating_sub(1)) {
            let [first, end] = [0, 1].map(|k| self.edge_first[piece as usize + k]);
            for edge in 0..end - first {
                self.meet(piece, edge, &mut around);
                let is_join = |s: &u32| self.seams[*s as usize].kind == SeamKind::Join;
                around.retain(is_join);
                let twin = |s: u32| self.seams[s as usize].sides[1].twin;
                let curve = |s: u32| self.seams[s as usize].curve;
                let centre = around.iter().any(|&s| twin(s));
                let goes_on = |s: u32| {
                    let same = |&o: &u32| {
                        if twin(s) {
                            twin(o)
                        } else {
                            curve(o) == curve(s)
                        }
                    };
                    centre && !twin(s) || around.iter().filter(|&o| same(o)).count() > 1
                };
                let start = |s: u32| self.seams.iter().position(|o| o.curve == curve(s));
                let round = |s: u32| !twin(s) && self.sleeve_side(curve(s)).is_some();
                let rank = |s: u32| (goes_on(s), twin(s), round(s), start(s));
                for &a in &around {
                    for &b in &around {
                        let end = EndsOn {
                            run: self.seams[a as usize].run,
                            on: curve(b),
                            crosses: goes_on(a),
                        };
                        if curve(a) != curve(b)
                            && !(twin(a) && twin(b))
                            && goes_on(b)
                            && rank(a) < rank(b)
                        {
                            let same = |o: &&mut EndsOn| (o.run, o.on) == (end.run, end.on);
                            match ends_on.iter_mut().find(same) {
                                Some(other) => other.crosses &= end.crosses,
                                None => ends_on.push(end),
                            }
                            let back = EndsOn {
                                run: self.seams[b as usize].run,
                                on: curve(a),
                                crosses: true,
                            };
                            if goes_on(a) && !crossed.contains(&back) {
                                crossed.push(back);
                            }
                        }
                    }
                }
            }
        }
        self.ends_on = ends_on;
        self.crossed = crossed;
        self.around = around;
    }

    /// Whether `step` is sewn before `line`, a line it ends on or crosses, once the steps `done` are.
    /// Of two that cross, the one a ring made begin first is whole before the other.
    fn is_before(&self, (done, rest): Sewn<'_>, step: &SeamStep, line: &SeamStep) -> bool {
        if let Some(end) = self.end_of(step, line) {
            return !(end.crosses && self.begun(done, rest, line, step));
        }
        let of = |s: &SeamStep| self.seams.get(s.seams.start as usize);
        let (Some(own), Some(other)) = (of(step), of(line)) else {
            return false;
        };
        let mut back = self.crossed.iter();
        back.any(|b| (b.run, b.on) == (own.run, other.curve)) && self.begun(done, rest, step, line)
    }

    /// Whether some of the line of `line` is sewn, while a seam of the line of `over` that crosses it, and
    /// comes first by the rule, is not.
    fn begun(
        &self,
        done: &[SeamStep],
        rest: &[SeamStep],
        line: &SeamStep,
        over: &SeamStep,
    ) -> bool {
        let of = |s: &SeamStep| self.seams.get(s.seams.start as usize);
        let (Some(line), Some(over)) = (of(line), of(over)) else {
            return false;
        };
        let crosses = |s: &Seam| {
            let mut ends = self.ends_on.iter().filter(|end| end.crosses);
            ends.any(|end| (end.run, end.on) == (s.run, line.curve))
        };
        let back = |s: &Seam| {
            let mut back = self.crossed.iter();
            s.curve == line.curve && back.any(|b| (b.run, b.on) == (s.run, over.curve))
        };
        done.iter().filter_map(of).any(back)
            && rest
                .iter()
                .filter_map(of)
                .any(|s| s.curve == over.curve && crosses(s))
    }

    /// The line of the centre that goes under the crotch, by its curve: from the front waist to the
    /// back, where it meets the centre back. `piece`: the outline of a piece.
    pub fn crotch_line<'a>(&self, piece: impl Fn(u32) -> Option<&'a PatternPiece>) -> Option<u32> {
        let bent = |side: &SeamSide| {
            let piece = piece(side.piece)?;
            piece.edges.get(side.edge as usize)?;
            let line = piece.edge_points(side.edge as usize);
            let (from, to) = (*line.first()?, *line.last()?);
            let along = (to - from).try_normalize()?;
            let off = line.iter().map(|&p| along.perp_dot(p - from).abs());
            Some(off.fold(0.0, f64::max) > CROTCH_BEND_MM)
        };
        let mut twins = self.seams.iter().filter(|s| s.sides[1].twin);
        twins
            .find(|s| bent(&s.sides[0]) == Some(true))
            .map(|s| s.curve)
    }

    /// Whether `step` stops at `line`, and is sewn into it: once `line` is sewn
    /// it is too late. [`sewing_order`] never has it so, but where seams that
    /// stop at each other in a ring leave nothing else.
    pub fn stops_at(&self, step: &SeamStep, line: &SeamStep) -> bool {
        self.end_of(step, line).is_some_and(|end| !end.crosses)
    }

    /// How `step` meets `line`, if it is sewn before it.
    fn end_of(&self, step: &SeamStep, line: &SeamStep) -> Option<EndsOn> {
        let of = |s: &SeamStep| self.seams.get(s.seams.start as usize);
        let (step, line) = (of(step)?, of(line)?);
        let mut ends = self.ends_on.iter().filter(|_| line.kind == SeamKind::Join);
        ends.find(|end| (end.run, end.on) == (step.run, line.curve))
            .copied()
    }

    /// Whether `step` meets `line`, a line of another curve, where one goes on past the other.
    fn crosses(&self, step: &SeamStep, line: &SeamStep) -> bool {
        let of = |s: &SeamStep| self.seams.get(s.seams.start as usize);
        let (Some(step), Some(line)) = (of(step), of(line)) else {
            return false;
        };
        let ends = self.ends_on.iter().filter(|end| end.crosses);
        let mut met = ends.chain(&self.crossed);
        met.any(|end| (end.run, end.on) == (step.run, line.curve))
    }

    /// Whether `line` comes in the middle of a line that crosses it: some of that is sewn, by `done`,
    /// and `other` is not.
    fn splits(&self, done: &[SeamStep], other: &SeamStep, line: &SeamStep) -> bool {
        let curve = |s: &SeamStep| self.seams.get(s.seams.start as usize).map(|s| s.curve);
        let same = |s: &&SeamStep| curve(s) == curve(other);
        self.crosses(other, line) && done.iter().filter(same).any(|s| self.crosses(s, line))
    }

    /// Which of `rest`, steps that all wait for another of them, is sewn next.
    /// From the first, from each to one it waits for, the way comes to a ring:
    /// one of the ring, the first of those that wait for fewest seams that end
    /// on them. A seam sewn before one that only crosses it is sewn as well the
    /// other way round; one that ends on it is then sewn into it. Before all, one that does not come in the
    /// middle of a line that crosses it: neither would be whole before the other.
    fn out_of_ring(&self, done: &[SeamStep], rest: &[SeamStep]) -> usize {
        let waits_for = |k: usize| {
            let mut others = rest.iter();
            others
                .position(|o| self.is_before((done, rest), o, &rest[k]))
                .unwrap_or(k)
        };
        let ends = |k: usize| {
            let met = rest.iter().filter_map(|o| self.end_of(o, &rest[k]));
            let into = met.filter(|end| !end.crosses).count();
            (rest.iter().any(|o| self.splits(done, o, &rest[k])), into)
        };
        let on_ring = (0..rest.len()).fold(0, |k, _| waits_for(k));
        let mut best = (ends(on_ring), on_ring);
        let mut k = waits_for(on_ring);
        while k != on_ring {
            best = best.min((ends(k), k));
            k = waits_for(k);
        }
        best.1
    }

    /// The seam whose two sides differ the most as sewn, with the
    /// difference in mm (side 1 minus side 0, [`Seam::diff_mm`]); `None`
    /// if no seam is measured.
    pub fn worst(&self) -> Option<(u32, f64)> {
        let mut worst: Option<(u32, f64)> = None;
        for seam in &self.seams {
            let mm = seam.diff_mm();
            if mm.is_finite() && worst.is_none_or(|(_, most)| mm.abs() > most.abs()) {
                worst = Some((seam.label, mm));
            }
        }
        worst
    }
}

// ---------------------------------------------------------------------------
// The order of the sewing (M5-T11)
// ---------------------------------------------------------------------------

/// What a step of the sewing is, in the order the steps come in
/// ([`sewing_order`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum StepKind {
    /// A dart: the two lips of one piece ([`SeamKind::Dart`]).
    Dart,
    /// A seam between two pieces of the same half of the garment, or of a
    /// piece with itself (a sleeve closed under the arm), whose sides are
    /// as long as each other.
    Seam,
    /// The same, with a side gathered or eased onto the other
    /// ([`Seam::gather`]): after the plain seams, which close the edges it
    /// is sewn to (a sleeve cap goes into an armhole whose shoulder and
    /// side are already sewn). That of a sleeve comes later, as a plain one
    /// there does ([`SeamStep::round`]).
    Gathered,
    /// A seam of a piece with its mirrored copy ([`SeamSide::twin`]): it
    /// joins the two halves and closes the garment.
    Close,
    /// The hem, last.
    Hem,
}

/// One step of the sewing: a run of the seam table, sewn in one go.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeamStep {
    pub kind: StepKind,
    /// The seams of the step, as indices into [`SeamTable::seams`], which
    /// are their labels: one run ([`SeamRun::seams`]). Empty for the hem.
    pub seams: Range<u32>,
    /// Whether it sets a sleeve, a tube by then, into a closed armhole
    /// ([`SeamTable::sleeve_side`]).
    pub round: bool,
}

impl SeamStep {
    /// The letters of the seams of the step, as the pattern has them on
    /// both sides: "A", or "B" and "C" for a run of two. None for the hem.
    pub fn letters(&self) -> impl Iterator<Item = SeamLetters> + '_ {
        self.seams.clone().map(letters)
    }
}

/// The order in which to sew the garment of `table`, a run at a time, into
/// `out`: a simple rule that anyone can follow, not the order a tailor
/// would pick for every garment.
///
/// 1. the darts ([`StepKind::Dart`]);
/// 2. the seams between pieces of the same half, and those of a piece with
///    itself ([`StepKind::Seam`]);
/// 3. among those, the gathered ones after the plain ones
///    ([`StepKind::Gathered`]): the plain seams close the edges the
///    gathered ones are sewn to;
/// 4. of both, those that set a sleeve into a closed armhole
///    ([`SeamStep::round`]): a sleeve is closed along its own seams, and so
///    are the shoulder and the side, before it is set into the armhole. An
///    armhole that these leave open is still flat, and the sleeve goes in
///    by the letters, as any other piece;
/// 5. the seams of a piece with its mirrored copy, which join the halves
///    ([`StepKind::Close`]);
/// 6. whatever its kind, a seam that ends on another line comes before that
///    line, which would else be sewn over its end: the sides of the bodice and
///    those of the skirt, then the waist all round, then the centre back that
///    crosses it. Of two that cross, a sleeve is set in after the other, which
///    is part of the sleeve and of the armhole. Lines that all the same wait
///    for each other in a ring are begun where one only crosses the next, and that line is then
///    whole before the one it crosses;
/// 7. the hem, if `hem` says the garment has one ([`StepKind::Hem`]): the
///    hem is a free edge, so the table does not know it.
///
/// Otherwise, within a kind, in the order of the letters. Every seam of the table is
/// in exactly one step: a run is one step, its letters in a row. The same
/// table gives the same steps. Does not allocate once `out` has grown to
/// the number of runs plus one.
pub fn sewing_order(table: &SeamTable, hem: bool, out: &mut Vec<SeamStep>) {
    out.clear();
    for run in &table.runs {
        let Some(range) = table
            .seams
            .get(run.seams.start as usize..run.seams.end as usize)
        else {
            continue;
        };
        let Some(first) = range.first() else { continue };
        let kind = if first.kind == SeamKind::Dart {
            StepKind::Dart
        } else if range.iter().any(|s| s.sides.iter().any(|side| side.twin)) {
            StepKind::Close
        } else if range.iter().any(|s| s.gather().is_some()) {
            StepKind::Gathered
        } else {
            StepKind::Seam
        };
        out.push(SeamStep {
            kind,
            seams: run.seams.clone(),
            round: table.sleeve_side(run.curve).is_some(),
        });
    }
    // Runs start at distinct seams: the order is total.
    out.sort_unstable_by_key(|step| {
        let last = step.kind.max(if step.round {
            StepKind::Gathered
        } else {
            step.kind
        });
        (last, step.round, step.seams.start)
    });
    for k in 0..out.len() {
        let (done, rest) = out.split_at(k);
        let free = |s: &SeamStep| {
            let mut others = rest.iter();
            !others.any(|o| table.is_before((done, rest), o, s))
        };
        let next = rest.iter().position(free);
        let next = next.unwrap_or_else(|| table.out_of_ring(done, rest));
        out[k..=k + next].rotate_right(1);
    }
    if hem {
        out.push(SeamStep {
            kind: StepKind::Hem,
            seams: 0..0,
            round: false,
        });
    }
}

/// Puts the seams `caught`, by their label, after the others of `steps` ([`sewing_order`]), before the
/// hem: they take the end of a row of buttons, whose two sides are finished by then. With them wait
/// those that cannot be sewn before: the line that one of them stops at, as an armhole at the side of
/// the bodice, one that would else come in the middle of the line of one of them, and the curve `crotch` between the legs ([`SeamTable::crotch_line`]), which are tubes by
/// then. The one rule for the PDF and the table.
pub fn sew_last(
    table: &SeamTable,
    caught: impl Fn(u32) -> bool,
    crotch: Option<u32>,
    steps: &mut [SeamStep],
) {
    let is_caught = |s: &SeamStep| {
        let mut own = s.seams.clone().filter_map(|n| table.seams.get(n as usize));
        own.any(|s| s.kind == SeamKind::Join && caught(s.label))
    };
    let between_legs = |s: &SeamStep| {
        let seam = table.seams.get(s.seams.start as usize);
        s.kind == StepKind::Close && crotch.is_some() && seam.map(|s| s.curve) == crotch
    };
    let hem = steps.iter().position(|s| s.kind == StepKind::Hem);
    let end = hem.unwrap_or(steps.len());
    // What waits comes after what it waits for: `steps[now..k]` are all that is late before `k`.
    let mut now = 0;
    for k in 0..end {
        let (step, done, late) = (&steps[k], &steps[..now], &steps[now..k]);
        let after = |s: &SeamStep| table.stops_at(s, step) || table.splits(done, s, step);
        let waits = !late.is_empty() && between_legs(step) || late.iter().any(after);
        if !(waits || is_caught(step)) {
            steps[now..=k].rotate_right(1);
            now += 1;
        }
    }
}

/// The step of `steps` ([`sewing_order`]) after which a zip is put in: the last that sews a
/// seam it touches, one it is in or one that arrives at the stretch it leaves open. A seam that
/// crosses the zip cannot be sewn once the zip is there. The one rule of the order for the
/// PDF and the table; `None` if it touches none.
pub fn zip_after(steps: &[SeamStep], touches: impl Fn(u32) -> bool) -> Option<usize> {
    steps
        .iter()
        .rposition(|step| step.seams.clone().any(&touches))
}

// ---------------------------------------------------------------------------
// Entry point
// ---------------------------------------------------------------------------

/// Writes the seams and the notches of the garment made of `pieces` into
/// `out`. See the [module docs](self).
///
/// The pieces must come from the same cut. A piece given twice (the same
/// region) counts once, the first time. The cut itself is not needed: the
/// rim of every piece says which arc of the cut it runs along and what is
/// across it.
///
/// Never panics, whatever the pieces hold: sides that do not pair up are
/// free edges, lengths that are not numbers give [`SeamFit::Unmeasured`].
/// The same input gives the same bytes, whatever `out` held before. Does
/// not allocate once `out` has grown to the size of the garment.
pub fn seams(pieces: &[SeamInput<'_>], out: &mut SeamTable) {
    let _span = tracing::trace_span!("seams").entered();
    out.clear();
    let central = |k: &SeamInput<'_>| (0..k.mesh.rim_arcs.len()).any(|e| centre_of(k, e).is_some());
    out.central.extend(pieces.iter().map(central));
    out.pair_sides(pieces);
    out.pair_legs(pieces);
    out.pair_twins(pieces);
    out.order();
    out.index_edges(pieces);
    out.chain_runs(pieces);
    out.find_ends();
    out.place_notches(pieces);
}

/// An index as `u32`. Rims and garments are far below 2³²; one that is not
/// saturates, and then names nothing.
fn small(k: usize) -> u32 {
    u32::try_from(k).unwrap_or(u32::MAX)
}

/// The printed length of edge `edge` of `piece`, mm; NaN if the piece has
/// no outline, or one that is not that of its mesh.
fn printed_len(piece: &SeamInput<'_>, edge: u32) -> f64 {
    if piece.outline.edges.len() != piece.mesh.rim_arcs.len() {
        return f64::NAN;
    }
    piece
        .outline
        .edges
        .get(edge as usize)
        .map_or(f64::NAN, |edge| edge.len_mm)
}

/// The length of edge `edge` of `piece` before the hems, mm: that of
/// [`SeamInput::base`]; NaN if the piece has no outline, or one that is not
/// that of its mesh.
fn base_len(piece: &SeamInput<'_>, edge: u32) -> f64 {
    if piece.base.edges.len() != piece.mesh.rim_arcs.len() {
        return f64::NAN;
    }
    piece
        .base
        .edges
        .get(edge as usize)
        .map_or(f64::NAN, |edge| edge.len_mm)
}

/// By how much edge `edge` of `piece` is said to have been opened: 1 for
/// an edge that is not, if there is not one ratio for each edge, and for a
/// ratio that is not a number or is below 1.
fn fullness_of(piece: &SeamInput<'_>, edge: u32) -> f64 {
    if piece.fullness.len() != piece.mesh.rim_arcs.len() {
        return 1.0;
    }
    match piece.fullness.get(edge as usize) {
        Some(&ratio) if ratio.is_finite() && ratio > 1.0 => ratio,
        _ => 1.0,
    }
}

/// What edge `edge` of `piece` is said to be along the centre; `None` for
/// an edge that is not on it, and if there is not one kind for each edge.
fn centre_of(piece: &SeamInput<'_>, edge: usize) -> Option<CentreKind> {
    if piece.centre.len() != piece.mesh.rim_arcs.len() {
        return None;
    }
    piece.centre.get(edge).copied().flatten()
}

/// The kind of the seam between the rim arcs `a` and `b`, each as
/// `(piece, edge)`, if the two say the same thing about each other.
fn kind_of(pieces: &[SeamInput<'_>], a: [u32; 2], b: [u32; 2]) -> Option<SeamKind> {
    let (pa, pb) = (pieces.get(a[0] as usize)?, pieces.get(b[0] as usize)?);
    let ka = pa.mesh.rim_arcs.get(a[1] as usize)?.kind;
    let kb = pb.mesh.rim_arcs.get(b[1] as usize)?.kind;
    if a[0] == b[0] {
        (ka == RimKind::Dart && kb == RimKind::Dart).then(|| {
            // The two lips meet at an apex: a dart. They do not: the piece
            // is sewn to itself.
            if pa.mesh.is_dart_lip(a[1] as usize) {
                SeamKind::Dart
            } else {
                SeamKind::Join
            }
        })
    } else {
        let across =
            ka == RimKind::Seam { region: pb.region } && kb == RimKind::Seam { region: pa.region };
        across.then_some(SeamKind::Join)
    }
}

/// Whether the legs `first` and `last` of `piece` (edges of its outline:
/// the outline enters the wedge at the start of the first and leaves it at
/// the end of the last) are, on paper, a notch into the piece no wider at
/// its mouth than [`V_DART_MOUTH_MAX`] times their mean length, measured
/// on the outline before the hems ([`SeamInput::base`]). True for a piece
/// without an outline, or with one that is not measured.
///
/// The rim alone does not tell a wedge cut into the piece from a piece
/// that is itself a triangle standing on the line, its two other sides
/// towards a region that is not a piece: the arcs are the same. On paper
/// the first turns away from the piece at the apex, the second towards it.
fn open_as_a_dart(piece: &SeamInput<'_>, first: u32, last: u32) -> bool {
    let outline = piece.base;
    let reach = f64::midpoint(base_len(piece, first), base_len(piece, last));
    let (Some(&from), Some(&apex), Some(&to)) = (
        outline.edge_points(first as usize).first(),
        outline.edge_points(first as usize).last(),
        outline.edge_points(last as usize).last(),
    ) else {
        return true;
    };
    let mouth = from.distance(to);
    if !(mouth.is_finite() && reach.is_finite()) {
        // Not measured: a dart.
        return true;
    }
    // The other end of the mouth is across the wedge: not on the side of
    // the piece of the first leg (see `outline` for the sign).
    orient2d(from, apex, to) > 0.0 && mouth <= V_DART_MOUTH_MAX * reach
}

/// How much of `seam`, sewn mm from its start, is the prolongation of a
/// lengthened hem ([`prolonged_mm`]): the less of its two sides, which are
/// the same when both pieces have the hem. Zero for a seam that starts
/// where it did on the body.
fn lead_mm(pieces: &[SeamInput<'_>], seam: &Seam) -> f64 {
    let lead = |k: usize| {
        let side = &seam.sides[k];
        pieces.get(side.piece as usize).map_or(0.0, |piece| {
            // Side 1 runs against the seam: its start is the end of its edge.
            // In sewn mm, as the notches are counted: an edge is opened
            // evenly along its length, its prolongation with it.
            prolonged_mm(piece.outline, side.edge as usize)[usize::from(side.reversed)]
                / seam.fullness[k]
        })
    };
    let least = lead(0).min(lead(1));
    if least.is_finite() {
        least.max(0.0)
    } else {
        0.0
    }
}

/// The vertex of the cut at the start (`end` false) or at the end of rim
/// arc `edge` of `mesh`, in the order of the rim.
fn rim_node(mesh: &PieceMesh, edge: u32, end: bool) -> Option<u32> {
    let arc = mesh.rim_arcs.get(edge as usize)?;
    let k = if end { arc.rim.end } else { arc.rim.start } as usize;
    let vertex = *mesh.rim.get(k % mesh.rim.len().max(1))?;
    mesh.source.get(vertex as usize).copied()
}

/// Whether rim arcs `a` and `b` of `mesh` run along one same line in the
/// same direction: the line goes on from one to the other.
fn same_line(mesh: &PieceMesh, a: usize, b: usize) -> bool {
    mesh.arc_curves(a)
        .any(|curve| mesh.runs_along(b, curve.curve) == Some(curve.reversed))
}

impl SeamTable {
    /// Finds the arcs that have both sides on a piece: the seams, unsorted,
    /// with the greater id of their pieces in `label`.
    fn pair_sides(&mut self, pieces: &[SeamInput<'_>]) {
        for (p, piece) in pieces.iter().enumerate() {
            // The same region twice (a twin): the first is the piece.
            if pieces[..p].iter().any(|other| other.region == piece.region) {
                continue;
            }
            for (e, arc) in piece.mesh.rim_arcs.iter().enumerate() {
                if arc.arc != NO_ARC {
                    self.sides
                        .push([arc.arc, small(arc.side()), small(p), small(e)]);
                }
            }
        }
        self.sides.sort_unstable();
        let mut from = 0;
        while from < self.sides.len() {
            let arc = self.sides[from][0];
            let mut to = from + 1;
            while to < self.sides.len() && self.sides[to][0] == arc {
                to += 1;
            }
            // An arc has a left and a right side, each on one rim. Anything
            // else is not a cut: no seam.
            if let [[_, 0, p0, e0], [_, 1, p1, e1]] = self.sides[from..to] {
                self.push_pair(pieces, arc, [p0, e0], [p1, e1], 0);
            } else {
                self.pair_halves(pieces, from..to);
            }
            from = to;
        }
    }

    /// Pushes the seam along arc `arc` of the cut between the rim arcs `a`
    /// (on the left of the line) and `b` (on its right), each as
    /// `[piece, edge]`, if the two say the same thing about each other;
    /// `part` is its place among the seams of the arc.
    fn push_pair(
        &mut self,
        pieces: &[SeamInput<'_>],
        arc: u32,
        [p0, e0]: [u32; 2],
        [p1, e1]: [u32; 2],
        part: u32,
    ) {
        if let Some(kind) = kind_of(pieces, [p0, e0], [p1, e1])
            && let (Some(a), Some(b)) = (pieces.get(p0 as usize), pieces.get(p1 as usize))
        {
            let curve = a.mesh.rim_arcs.get(e0 as usize).map_or(0, |arc| arc.curve);
            self.seams.push(Seam {
                arc,
                curve,
                kind,
                sides: [
                    SeamSide {
                        piece: p0,
                        edge: e0,
                        reversed: false,
                        twin: false,
                    },
                    SeamSide {
                        piece: p1,
                        edge: e1,
                        reversed: true,
                        twin: false,
                    },
                ],
                label: a.id.max(b.id),
                len_mm: [printed_len(a, e0), printed_len(b, e1)],
                // The lips of a dart are never gathered.
                fullness: match kind {
                    SeamKind::Join => [fullness_of(a, e0), fullness_of(b, e1)],
                    SeamKind::Dart => [1.0; 2],
                },
                run: part << 1,
            });
        }
    }

    /// Pairs the sides `group` of one arc of the cut that the rims have
    /// divided at a corner ([`piece`](crate::piece), "The corner of a line
    /// that comes back"): two halves on the left of the line and two on
    /// its right. A half on the left is sewn to the half on the right
    /// between the same two vertices of the cut. Anything else (the two
    /// rims do not divide the arc alike) is no seam.
    fn pair_halves(&mut self, pieces: &[SeamInput<'_>], group: Range<usize>) {
        let &[
            [arc, 0, pa, a0],
            [_, 0, pb, a1],
            [_, 1, pc, b0],
            [_, 1, pd, b1],
        ] = &self.sides[group]
        else {
            return;
        };
        if pa != pb || pc != pd {
            return;
        }
        // The ends of a half in the direction of the line: the left side
        // runs with it, the right side against it.
        let ends = |p: u32, e: u32, reversed: bool| {
            let mesh = pieces.get(p as usize)?.mesh;
            Some([rim_node(mesh, e, reversed)?, rim_node(mesh, e, !reversed)?])
        };
        let (Some(left), Some(right)) = (
            ends(pa, a0, false).zip(ends(pa, a1, false)),
            ends(pc, b0, true).zip(ends(pc, b1, true)),
        ) else {
            return;
        };
        // Along the line: the first half ends where the second starts.
        let left = if left.0[1] == left.1[0] {
            [(a0, left.0), (a1, left.1)]
        } else {
            [(a1, left.1), (a0, left.0)]
        };
        for (part, (e0, span)) in left.into_iter().enumerate() {
            let e1 = if span == right.0 {
                b0
            } else if span == right.1 {
                b1
            } else {
                continue;
            };
            self.push_pair(pieces, arc, [pa, e0], [pc, e1], small(part));
        }
    }

    /// Finds the darts drawn as a V whose wedge is not a piece (module
    /// docs): their two legs are a seam, unsorted, with the id of the piece
    /// in `label` and [`IS_WEDGE`] in `run`.
    fn pair_legs(&mut self, pieces: &[SeamInput<'_>]) {
        for (p, piece) in pieces.iter().enumerate() {
            if pieces[..p].iter().any(|other| other.region == piece.region) {
                continue;
            }
            let (mesh, arcs) = (piece.mesh, &piece.mesh.rim_arcs);
            let count = arcs.len();
            for first in 0..count {
                let RimKind::Seam { region } = arcs[first].kind else {
                    continue;
                };
                // The next arc that is not the lip of a stem.
                let mut last = (first + 1) % count;
                let mut lips = 0;
                while lips + 2 < count && arcs[last].kind == RimKind::Dart {
                    last = (last + 1) % count;
                    lips += 1;
                }
                // The legs and the stem are not the whole rim: the line the
                // wedge is cut out of comes before and goes on after.
                if lips + 2 >= count || arcs[last].kind != (RimKind::Seam { region }) {
                    continue;
                }
                // The centre line is not a leg: across it is the other half
                // of the garment, not a wedge.
                if centre_of(piece, first).is_some() || centre_of(piece, last).is_some() {
                    continue;
                }
                let (before, after) = ((first + count - 1) % count, (last + 1) % count);
                let wedge = same_line(mesh, before, after)
                    && pieces.iter().all(|other| other.region != region)
                    && arcs
                        .iter()
                        .filter(|arc| arc.kind == RimKind::Seam { region })
                        .count()
                        == 2;
                let (first, last) = (small(first), small(last));
                if !wedge || !open_as_a_dart(piece, first, last) {
                    continue;
                }
                self.seams.push(Seam {
                    arc: arcs[first as usize].arc,
                    curve: arcs[first as usize].curve,
                    kind: SeamKind::Dart,
                    sides: [
                        SeamSide {
                            piece: small(p),
                            edge: first,
                            reversed: false,
                            twin: false,
                        },
                        SeamSide {
                            piece: small(p),
                            edge: last,
                            reversed: true,
                            twin: false,
                        },
                    ],
                    label: piece.id,
                    len_mm: [printed_len(piece, first), printed_len(piece, last)],
                    // Nor are its legs.
                    fullness: [1.0; 2],
                    run: IS_WEDGE,
                });
            }
        }
    }

    /// Finds the edges along the centre that are sewn to the mirrored copy
    /// of their piece ("The centre" in the module docs): each is a seam,
    /// unsorted, with the id of the piece in `label`.
    fn pair_twins(&mut self, pieces: &[SeamInput<'_>]) {
        for (p, piece) in pieces.iter().enumerate() {
            if piece.centre.is_empty()
                || pieces[..p].iter().any(|other| other.region == piece.region)
            {
                continue;
            }
            for (e, arc) in piece.mesh.rim_arcs.iter().enumerate() {
                if centre_of(piece, e) != Some(CentreKind::Seam) || arc.kind == RimKind::Dart {
                    continue;
                }
                // Sewn to another piece already: the line is not the centre.
                let (p, e) = (small(p), small(e));
                let taken = |side: &SeamSide| side.piece == p && side.edge == e;
                if self.seams.iter().any(|seam| seam.sides.iter().any(taken)) {
                    continue;
                }
                let side = |twin: bool| SeamSide {
                    piece: p,
                    edge: e,
                    reversed: false,
                    twin,
                };
                let len = printed_len(piece, e);
                self.seams.push(Seam {
                    arc: arc.arc,
                    curve: arc.curve,
                    kind: SeamKind::Join,
                    sides: [side(false), side(true)],
                    label: piece.id,
                    len_mm: [len, len],
                    // The copy is opened as the piece is.
                    fullness: [fullness_of(piece, e); 2],
                    run: 0,
                });
            }
        }
    }

    /// Sorts the seams and gives them their letters.
    fn order(&mut self) {
        // The arc is of one seam only (for the legs of a V, that of the
        // first leg, which borders no piece), or of the two along its two
        // halves, in the order of the line: the order is total. The edge
        // of side 0 after them, for the seams along a centre that is not
        // an arc of the cut (the rim of an open surface).
        self.seams
            .sort_unstable_by_key(|seam| (seam.label, seam.arc, seam.run >> 1, seam.sides[0].edge));
        for (i, seam) in self.seams.iter_mut().enumerate() {
            seam.label = small(i);
        }
        // The legs of the V darts: marked in `run` until here.
        for (i, seam) in self.seams.iter_mut().enumerate() {
            if std::mem::take(&mut seam.run) & IS_WEDGE != 0 {
                self.wedges.push(small(i));
            }
        }
    }

    /// Fills the table from the edges of the pieces to their seams.
    fn index_edges(&mut self, pieces: &[SeamInput<'_>]) {
        for piece in pieces {
            self.edge_first.push(small(self.edge_seam.len()));
            self.edge_seam
                .extend(std::iter::repeat_n(NO_SEAM, piece.mesh.rim_arcs.len()));
        }
        self.edge_first.push(small(self.edge_seam.len()));
        for seam in &self.seams {
            for side in seam.sides {
                let at = self.edge_first[side.piece as usize] + side.edge;
                self.edge_seam[at as usize] = seam.label;
            }
        }
    }

    /// Groups the seams that follow each other along a line between the
    /// same two pieces.
    fn chain_runs(&mut self, pieces: &[SeamInput<'_>]) {
        for i in 0..self.seams.len() {
            let seam = self.seams[i];
            let goes_on = i > 0 && {
                let before = self.seams[i - 1];
                let piece = pieces.get(seam.sides[0].piece as usize);
                // Side 0 runs with the line: where the seam before ends on
                // the body, this one starts.
                let joined = piece.is_some_and(|piece| {
                    let meet = |first: &Seam, second: &Seam| {
                        let end = rim_node(piece.mesh, first.sides[0].edge, true);
                        end.is_some() && end == rim_node(piece.mesh, second.sides[0].edge, false)
                    };
                    // Along the centre side 0 is the piece whichever side
                    // of the line it is on: its outline may run against it.
                    meet(&before, &seam) || (seam.sides[1].twin && meet(&seam, &before))
                });
                seam.kind == SeamKind::Join
                    && before.kind == SeamKind::Join
                    && before.curve == seam.curve
                    && before.sides[0].piece == seam.sides[0].piece
                    && before.sides[1].piece == seam.sides[1].piece
                    && before.sides[1].twin == seam.sides[1].twin
                    && joined
            };
            let sewn = seam.sewn_mm();
            if goes_on && let Some(run) = self.runs.last_mut() {
                run.seams.end = seam.label + 1;
                run.len_mm[0] += seam.len_mm[0];
                run.len_mm[1] += seam.len_mm[1];
                run.sewn_mm[0] += sewn[0];
                run.sewn_mm[1] += sewn[1];
            } else {
                self.runs.push(SeamRun {
                    curve: seam.curve,
                    seams: seam.label..seam.label + 1,
                    len_mm: seam.len_mm,
                    sewn_mm: sewn,
                });
            }
            self.seams[i].run = small(self.runs.len() - 1);
        }
    }

    /// Places the notches: the pairs along the seams, then those at the
    /// junctions of each piece; sorts them and ties each pair together.
    fn place_notches(&mut self, pieces: &[SeamInput<'_>]) {
        // Until the notches are sorted, `mate` is the number of the pair.
        let mut pairs = 0;
        for i in 0..self.seams.len() {
            let seam = self.seams[i];
            let [l0, l1] = seam.len_mm;
            if !(l0.is_finite() && l1.is_finite() && l0 > 0.0 && l1 > 0.0) {
                continue;
            }
            // The notches are counted along the seam as it is sewn: a side
            // that was opened has them further apart, by its ratio.
            let [s0, s1] = seam.sewn_mm();
            let reference = f64::midpoint(s0, s1);
            let before = pairs;
            // From where the seam started on the body: a hem that has been
            // lengthened at that end has put `lead` mm before it, and the
            // notches go on at the same spacing into that stretch.
            let lead = lead_mm(pieces, &seam);
            let mut d = lead - (lead / NOTCH_SPACING_MM).floor() * NOTCH_SPACING_MM;
            if d < NOTCH_CLEARANCE_MM {
                d += NOTCH_SPACING_MM;
            }
            for _ in 0..NOTCH_MAX_PER_SEAM {
                if d > reference - NOTCH_CLEARANCE_MM {
                    break;
                }
                pairs += u32::from(self.pair_along(pieces, &seam, d / reference, pairs));
                d += NOTCH_SPACING_MM;
            }
            // The lips of a dart that got none (a short dart, or one closed
            // where its notch would be): one pair at half their length.
            if pairs == before
                && seam.kind == SeamKind::Dart
                && reference >= 2.0 * NOTCH_CLEARANCE_MM
            {
                pairs += u32::from(self.pair_along(pieces, &seam, 0.5, pairs));
            }
        }
        for (p, piece) in pieces.iter().enumerate() {
            self.split_notches(p, piece);
        }
        self.notches.sort_unstable_by(|a, b| {
            (a.piece, a.edge)
                .cmp(&(b.piece, b.edge))
                .then(a.s_mm.total_cmp(&b.s_mm))
                .then(a.kind.cmp(&b.kind))
        });
        self.pair_first.resize(pairs as usize, NO_NOTCH);
        for i in 0..self.notches.len() {
            let pair = self.notches[i].mate;
            if pair == NO_NOTCH {
                continue;
            }
            let first = self.pair_first[pair as usize];
            if first == NO_NOTCH {
                self.pair_first[pair as usize] = small(i);
            } else {
                self.notches[i].mate = first;
                self.notches[first as usize].mate = small(i);
            }
        }
        let mut at = 0;
        for p in 0..pieces.len() {
            self.notch_first.push(small(at));
            while at < self.notches.len() && self.notches[at].piece as usize == p {
                at += 1;
            }
        }
        self.notch_first.push(small(self.notches.len()));
    }

    /// Pushes the two notches at the fraction `f` of `seam`, with the pair
    /// number `pair`, if both have room. Says whether it did. Along the
    /// centre the two are one mark, on the piece and on its copy: one
    /// notch, without a mate, and no pair.
    fn pair_along(&mut self, pieces: &[SeamInput<'_>], seam: &Seam, f: f64, pair: u32) -> bool {
        let mut found = [None, None];
        for (side, found) in seam.sides.iter().zip(&mut found) {
            if side.twin {
                continue;
            }
            let Some(piece) = pieces.get(side.piece as usize) else {
                return false;
            };
            let len = printed_len(piece, side.edge);
            let from_start_mm = f * len;
            // Room on this side too: the two sides of a seam between two
            // pieces are as long as each other, the legs of a V need not be.
            let room = from_start_mm.min(len - from_start_mm);
            if room.is_nan() || room < NOTCH_CLEARANCE_MM {
                return false;
            }
            let s_mm = if side.reversed {
                len - from_start_mm
            } else {
                from_start_mm
            };
            let edge = side.edge as usize;
            if hazard_near(piece.outline, edge, s_mm) {
                return false;
            }
            let Some((at, dir)) = point_at(piece.outline, edge, s_mm) else {
                return false;
            };
            *found = Some(Notch {
                seam: seam.label,
                piece: side.piece,
                edge: side.edge,
                s_mm,
                from_start_mm,
                at,
                dir,
                kind: NotchKind::Along,
                mate: if seam.sides[1].twin { NO_NOTCH } else { pair },
            });
        }
        match found {
            [Some(a), Some(b)] => {
                self.notches.push(a);
                self.notches.push(b);
                true
            }
            [Some(only), None] if seam.sides[1].twin => {
                self.notches.push(only);
                false
            }
            _ => false,
        }
    }

    /// Pushes the notches at the junctions of piece `p` where the line goes
    /// on and the seam changes.
    fn split_notches(&mut self, p: usize, piece: &SeamInput<'_>) {
        let (mesh, outline) = (piece.mesh, piece.outline);
        let count = mesh.rim_arcs.len();
        if count < 2 || outline.edges.len() != count {
            return;
        }
        for e0 in 0..count {
            let e1 = (e0 + 1) % count;
            let (before, after) = (self.seam_of(p, e0), self.seam_of(p, e1));
            // The notch is on the edge that starts here if it is sewn, on
            // the one that ends here otherwise.
            let (Some(seam), edge, at_end) = (match (before, after) {
                (_, Some(seam)) => (Some(seam), e1, false),
                (Some(seam), None) => (Some(seam), e0, true),
                (None, None) => (None, e1, false),
            }) else {
                continue;
            };
            if !same_line(mesh, e0, e1) {
                continue;
            }
            // Two stretches of the centre, both sewn to the copy: the copy
            // is divided here as the piece is.
            let twin = |seam: Option<u32>| {
                seam.and_then(|seam| self.seams.get(seam as usize))
                    .is_some_and(|seam| seam.sides[1].twin)
            };
            if twin(before) && twin(after) {
                continue;
            }
            let (len0, len1) = (outline.edges[e0].len_mm, outline.edges[e1].len_mm);
            // A short edge: its other end is a corner too near, or another
            // junction, which has its own notch.
            if !(len0 >= NOTCH_CLEARANCE_MM && len1 >= NOTCH_CLEARANCE_MM) {
                continue;
            }
            let (l0, l1) = (outline.edge_points(e0), outline.edge_points(e1));
            let (&[.., a, b], &[_, c, ..]) = (l0, l1) else {
                continue;
            };
            if is_corner(a, b, c) || hazard_near(outline, e0, len0) || hazard_near(outline, e1, 0.0)
            {
                continue;
            }
            let dir = (outward(b - a) + outward(c - b)).normalize_or_zero();
            if dir == DVec2::ZERO {
                continue;
            }
            let Some(side) = self.seams.get(seam as usize).and_then(|seam| {
                seam.sides
                    .iter()
                    .find(|side| side.piece as usize == p && side.edge as usize == edge)
            }) else {
                continue;
            };
            let s_mm = if at_end { len0 } else { 0.0 };
            // At the start of an edge that runs with the line, or at the
            // end of one that runs against it: the start of the seam.
            let from_start_mm = if at_end == side.reversed {
                0.0
            } else if at_end {
                len0
            } else {
                len1
            };
            self.notches.push(Notch {
                seam,
                piece: small(p),
                edge: small(edge),
                s_mm,
                from_start_mm,
                at: b,
                dir,
                kind: NotchKind::Split,
                mate: NO_NOTCH,
            });
        }
    }
}

// ---------------------------------------------------------------------------
// Along an edge
// ---------------------------------------------------------------------------

/// The unit normal of a segment of the outline with direction `d`, away
/// from the piece; zero for a segment of no length.
///
/// The outline keeps the piece on its left as seen on the table, where y is
/// down: in the numbers the piece is on the side of `(d.y, −d.x)`
/// (`orient2d(a, b, c) < 0` for a point `c` of the piece, see
/// [`outline`](crate::outline)), and the outside on the other.
fn outward(d: DVec2) -> DVec2 {
    DVec2::new(-d.y, d.x).normalize_or_zero()
}

/// Whether the outline turns at `b`, between the segments `a → b` and
/// `b → c`, by more than the angle of [`NOTCH_CORNER_COS`].
fn is_corner(a: DVec2, b: DVec2, c: DVec2) -> bool {
    let (before, after) = (b - a, c - b);
    before.dot(after) < NOTCH_CORNER_COS * before.length() * after.length()
}

/// Whether point `q` of the outline is welded to another.
fn is_welded(piece: &PatternPiece, q: usize) -> bool {
    // The closing point is the first again.
    let q = small(if q + 1 == piece.points.len() { 0 } else { q });
    piece.welds.iter().any(|weld| weld.contains(&q))
}

/// Whether a notch at `s_mm` along edge `edge` of `piece` would be nearer
/// than [`NOTCH_CLEARANCE_MM`] to a corner inside the edge or to a welded
/// point of it, its ends included.
fn hazard_near(piece: &PatternPiece, edge: usize, s_mm: f64) -> bool {
    let (Some(span), line) = (piece.edges.get(edge), piece.edge_points(edge)) else {
        return true;
    };
    let first = span.line.start as usize;
    let mut cum = 0.0;
    for (i, &point) in line.iter().enumerate() {
        if i > 0 {
            cum += line[i - 1].distance(point);
        }
        if (cum - s_mm).abs() < NOTCH_CLEARANCE_MM
            && (is_welded(piece, first + i)
                || (i > 0 && i + 1 < line.len() && is_corner(line[i - 1], point, line[i + 1])))
        {
            return true;
        }
    }
    false
}

/// The point at `s_mm` along edge `edge` of `piece`, and the outward normal
/// of the segment it is on. `None` if the edge is not that long.
fn point_at(piece: &PatternPiece, edge: usize, s_mm: f64) -> Option<(DVec2, DVec2)> {
    let mut cum = 0.0;
    for w in piece.edge_points(edge).windows(2) {
        let step = w[0].distance(w[1]);
        if step > 0.0 && s_mm <= cum + step {
            let t = ((s_mm - cum) / step).clamp(0.0, 1.0);
            return Some((w[0].lerp(w[1], t), outward(w[1] - w[0])));
        }
        cum += step;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    const ARMHOLE: u32 = 0;
    const FREE: u32 = u32::MAX;

    /// The table of pieces whose edges, in the order of the outline, are along these lines: the two
    /// edges along a line that `same` puts together are sewn to each other.
    fn table(pieces: &[&[u32]], same: impl Fn(u32) -> u32) -> SeamTable {
        let mut out = SeamTable::new();
        // The front and the back.
        out.central = vec![true, true, false, false];
        out.edge_first.push(0);
        for piece in pieces {
            let first = out.edge_seam.len() + piece.len();
            out.edge_seam.resize(first, NO_SEAM);
            out.edge_first.push(small(first));
        }
        let edges = || {
            let own = |(p, edges): (usize, &&[u32])| {
                let edges = edges.iter().enumerate();
                let edges: Vec<_> = edges.map(|(e, &line)| (small(p), small(e), line)).collect();
                edges
            };
            pieces.iter().enumerate().flat_map(own)
        };
        let mut lines: Vec<u32> = edges().map(|e| e.2).filter(|&l| l != FREE).collect();
        lines.sort_unstable();
        lines.dedup();
        for line in lines {
            let on: Vec<_> = edges().filter(|e| e.2 == line).collect();
            let [a, b] = on[..] else {
                panic!("line {line} has {} edges", on.len());
            };
            let side = |(piece, edge, _): (u32, u32, u32), reversed| SeamSide {
                piece,
                edge,
                reversed,
                twin: false,
            };
            let label = small(out.seams.len());
            for (piece, edge, _) in [a, b] {
                let at = out.edge_first[piece as usize] + edge;
                out.edge_seam[at as usize] = label;
            }
            out.seams.push(Seam {
                arc: line,
                curve: same(line),
                kind: SeamKind::Join,
                sides: [side(a, false), side(b, true)],
                label,
                len_mm: [100.0; 2],
                fullness: [1.0; 2],
                run: label,
            });
            out.runs.push(SeamRun {
                curve: same(line),
                seams: label..label + 1,
                len_mm: [100.0; 2],
                sewn_mm: [100.0; 2],
            });
        }
        out
    }

    /// Front, back, upper and under sleeve; the armhole is lines 1 to 3, the shoulder 10, the side
    /// `side`, the seams of the sleeve 20 and 21.
    fn body_and_sleeve(side: [u32; 2]) -> SeamTable {
        table(
            &[
                &[1, 10, FREE, FREE, side[0]],
                &[2, 3, side[1], FREE, FREE, 10],
                &[20, FREE, 21, 2, 1],
                &[21, FREE, 20, 3],
            ],
            |line| if line < 10 { ARMHOLE } else { line },
        )
    }

    fn order(table: &SeamTable) -> Vec<(u32, bool)> {
        let mut steps = Vec::new();
        sewing_order(table, true, &mut steps);
        let last = steps.pop().expect("the hem");
        assert_eq!((last.kind, last.round), (StepKind::Hem, false));
        let line = |s: &SeamStep| table.seams[s.seams.start as usize].arc;
        steps.iter().map(|s| (line(s), s.round)).collect()
    }

    #[test]
    fn a_sleeve_is_closed_before_it_goes_into_a_closed_armhole() {
        let table = body_and_sleeve([11, 11]);
        let plain = [10, 11, 20, 21].map(|line| (line, false));
        let round = [1, 2, 3].map(|line| (line, true));
        assert_eq!(order(&table), [&plain[..], &round[..]].concat());
    }

    #[test]
    fn a_gathered_seam_of_the_garment_comes_before_the_sleeve() {
        let mut table = body_and_sleeve([11, 11]);
        let side = table.seams.iter_mut().find(|s| s.arc == 11);
        side.expect("the side").fullness = [1.5, 1.0];
        let plain = [10, 20, 21, 11].map(|line| (line, false));
        let round = [1, 2, 3].map(|line| (line, true));
        assert_eq!(order(&table), [&plain[..], &round[..]].concat());
    }

    /// The side takes the end of the buttons: the armhole it stops at waits with it, in its order, and the
    /// seams of the sleeve do not; the hem stays last. Without buttons nothing moves.
    #[test]
    fn what_a_seam_sewn_last_stops_at_waits_with_it() {
        let mut table = body_and_sleeve([11, 11]);
        table.find_ends();
        let last = |caught: Option<u32>, crotch: Option<u32>, close: Option<u32>| {
            let mut steps = Vec::new();
            sewing_order(&table, true, &mut steps);
            let arc = |s: &SeamStep| Some(table.seams.get(s.seams.start as usize)?.arc);
            for step in steps.iter_mut().filter(|s| s.kind != StepKind::Hem) {
                if arc(step) == close {
                    step.kind = StepKind::Close;
                }
            }
            let is = |label: u32| Some(table.seams[label as usize].arc) == caught;
            sew_last(&table, is, crotch, &mut steps);
            assert_eq!(steps.pop().expect("the hem").kind, StepKind::Hem);
            steps.iter().filter_map(arc).collect::<Vec<_>>()
        };
        assert_eq!(last(None, None, None), [10, 11, 20, 21, 1, 2, 3]);
        assert_eq!(last(Some(11), None, None), [10, 20, 21, 11, 1, 2, 3]);
        // The curve between the legs waits for any that is late, and only then.
        assert_eq!(
            last(Some(11), Some(21), Some(21)),
            [10, 20, 11, 21, 1, 2, 3]
        );
        assert_eq!(last(Some(3), Some(21), Some(21)), [10, 11, 20, 21, 1, 2, 3]);
        assert_eq!(last(None, Some(21), Some(21)), [10, 11, 20, 21, 1, 2, 3]);
    }

    /// Two tubes that are both off the centre, as a skirt and a bodice: the letters.
    #[test]
    fn a_waist_all_round_is_no_armhole() {
        let mut table = body_and_sleeve([11, 11]);
        table.central.fill(false);
        assert!(order(&table).iter().all(|(_, round)| !round));
    }

    /// The side is not sewn: the armhole is flat, and the sleeve goes in before it is closed.
    #[test]
    fn a_sleeve_goes_flat_into_a_flat_armhole() {
        let table = body_and_sleeve([FREE, FREE]);
        let all = [1, 2, 3, 10, 20, 21].map(|line| (line, false));
        assert_eq!(order(&table), all);
    }
}
