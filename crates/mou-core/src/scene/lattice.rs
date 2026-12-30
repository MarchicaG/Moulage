//! Which way the squares of the lattice of each piece are cut for the drape (D188).
//!
//! With every square cut the same way ([`Diagonals::Same`], D78) the two directions of the
//! bias are not alike: the lattice gives more along its diagonals than across them. A piece
//! whose long seam runs on the bias then hangs one way if the diagonals run along the seam
//! and another if they cross it, and the two pieces of such a seam are always one of each:
//! the side seam of the dress swung to the back and the back of the skirt folded under the
//! front (`docs/plans/ruota-note.md`, "L'ansa al fianco dell'abito"). Cut like a chessboard
//! ([`Diagonals::Alternate`]) the lattice has no direction of its own, at the cost of more
//! colours for the solver. So only the pieces that need it are cut that way: the two pieces
//! of a seam that is long and on the bias ([`seam_on_the_bias`]). Every other piece is cut
//! as before.
//!
//! The choice reads the outline and the seam table only, so it is the same whenever the
//! document is: no memory of the choice before.
//!
//! # In a gesture
//!
//! The choice is read where a build of the garment starts (`DrapeScene::begin`), and a build
//! starts only from a table that is settled and with no gesture open (D68, D69): while a
//! line, a slider or a hem is dragged nothing is built and the cut each piece has is the one
//! read before the gesture ([`crate::scene::drape::DrapeScene::cuts`]). It is read again when
//! the gesture ends, from the table as it is then. So the garment at rest and the garment of
//! the same document opened again have the same lattice, and a seam dragged across a limit
//! and back within one gesture changes nothing (`lattice_gesture.rs`).
//!
//! # Where the limits are
//!
//! Measured on the dress at 44 with the grain of the two pieces of the skirt turned, so that
//! the side seam (539 mm) leans by a given angle, and the cut one way and the other: how far
//! the seam goes to the back between waist and hem, all squares the same way against the
//! chessboard, mm.
//!
//! | lean | 25° | 26° | 27° | 28° | 30° | 32° | 35° | 38° | 45° | 58° | 60° | 62° | 65° |
//! |---|---|---|---|---|---|---|---|---|---|---|---|---|---|
//! | same | 71 | 78 | 77 | 80 | 81 | 81 | 113 | 132 | 164 | 157 | 171 | 164 | 68 |
//! | chessboard | 76 | 68 | 58 | 64 | 53 | 53 | 59 | 65 | 71 | 72 | 66 | 84 | 24 |
//!
//! Towards the grain the difference is gone at 25° and is 16 mm at 28°. Towards the weft it
//! is not symmetric: still 80 mm at 62° and 44 at 65° (past that the measure is no longer of
//! the seam: the centre of the piece is on the bias too). A seam that crosses a limit while
//! a line is dragged changes the hang by that much at the release. So the limits are where
//! no common construction is: see [`BIAS_LEAN_DEG`] and [`BIAS_SEAM_MIN_MM`].

use glam::DVec2;
use mou_pattern::outline::PatternPiece;
use mou_pattern::seams::{Seam, SeamKind};
use mou_sim::mesh::Diagonals;

/// The cut of a piece with no long seam on the bias (M4-T01, D78).
pub const PLAIN_DIAGONALS: Diagonals = Diagonals::Same;

/// The cut of the two pieces of a long seam on the bias (D188).
pub const BIAS_DIAGONALS: Diagonals = Diagonals::Alternate;

/// A seam shorter than this does not choose the cut of its pieces, mm. It was 300, which is
/// the side seam of a short circle skirt. Of the seams of the golden garments that lean
/// within [`BIAS_LEAN_DEG`] or 2° of it, the longest that is not the side seam of a skirt is
/// 207 mm (the seam of a sleeve at 54) and the shortest that is one 419 mm (the one-shoulder
/// dress): `lattice_golden.rs` keeps the two apart. 250 is 43 mm over the sleeve and 50
/// under the short skirt. What the cut changes on a seam about this long is not measured:
/// on the seam of the dress, 539 mm on the full bias, the two cuts are 29 mm apart 250 mm
/// under the waist, so 30 mm or less.
pub const BIAS_SEAM_MIN_MM: f64 = 250.0;

/// A seam is on the bias when its chord leans from the grain by this much, degrees. The
/// limits were 32° and 58°, each 2° from the seams of a skirt in six gores (30° and 60°),
/// and at 58° the cut changes the hang by 85 mm (the [module docs](self)).
///
/// - 28°: between the inseam of the trousers (25.7° at most, at 50) and the gores at 30°.
///   The cut changes the hang by 16 mm there, and by nothing at 25°.
/// - 63°: between the gores at 60° and the long seams of the sleeves (66.7° at least,
///   `corpetto-manica` at 52). The hang still changes there: an empty place, not a place
///   where the cut does not matter.
///
/// On the golden garments at the nine sizes the long seams lean 37.8° to 45.6° (the skirts
/// of the dresses and the circle skirt) or else 25.7° at most and 66.7° at least.
pub const BIAS_LEAN_DEG: [f64; 2] = [28.0, 63.0];

/// How far `chord` leans from the grain of the table (its y), degrees, from 0 to 90: the
/// same for a chord and its opposite, and for its mirror image.
#[must_use]
pub fn lean_deg(chord: DVec2) -> f64 {
    chord.x.abs().atan2(chord.y.abs()).to_degrees()
}

/// Whether a stretch `len_mm` long from `from` to `to` is long and on the bias.
#[must_use]
pub fn seam_on_the_bias(len_mm: f64, from: DVec2, to: DVec2) -> bool {
    let lean = lean_deg(to - from);
    len_mm >= BIAS_SEAM_MIN_MM && (BIAS_LEAN_DEG[0]..=BIAS_LEAN_DEG[1]).contains(&lean)
}

/// Whether stretch `edge` of `outline` is long and on the bias; a stretch that is not there
/// is not.
fn stretch_on_the_bias(outline: &PatternPiece, edge: u32) -> bool {
    let Some(edge) = outline.edges.get(edge as usize) else {
        return false;
    };
    let ends = (
        outline.points.get(edge.line.start as usize),
        (edge.line.end as usize)
            .checked_sub(1)
            .and_then(|last| outline.points.get(last)),
    );
    match ends {
        (Some(&from), Some(&to)) => seam_on_the_bias(edge.len_mm, from, to),
        _ => false,
    }
}

/// The cut of each of the `pieces` pieces the seams of `seams` name (`outline(i)` is the
/// sewing line of piece `i`, `None` if it has none), in `cuts` (emptied):
/// [`BIAS_DIAGONALS`] for the two pieces of a seam with a side that is long and on the
/// bias, [`PLAIN_DIAGONALS`] for the others.
///
/// Both pieces of such a seam get the same cut, whichever side says so: a seam with one
/// piece of each is what the rule is there to avoid. The choice does not spread further: a
/// piece takes the cut from a seam of its own that is on the bias, never from the cut of a
/// neighbour. The lips of a dart do not count: they are one piece, cut one way.
pub fn cuts<'a>(
    outline: impl Fn(usize) -> Option<&'a PatternPiece>,
    pieces: usize,
    seams: &[Seam],
    cuts: &mut Vec<Diagonals>,
) {
    cuts.clear();
    cuts.resize(pieces, PLAIN_DIAGONALS);
    for seam in seams.iter().filter(|seam| seam.kind == SeamKind::Join) {
        let on = seam.sides.iter().any(|side| {
            outline(side.piece as usize).is_some_and(|o| stretch_on_the_bias(o, side.edge))
        });
        if on {
            for side in &seam.sides {
                if let Some(cut) = cuts.get_mut(side.piece as usize) {
                    *cut = BIAS_DIAGONALS;
                }
            }
        }
    }
}
