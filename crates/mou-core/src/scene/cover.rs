//! What the body asks of a hem let down over it.
//!
//! A hem is lengthened by continuing the sides of its piece
//! ([`mou_pattern::hem`]). At the waist the sides come together: a bodice let down 250 mm over the
//! hips came to 40 to 52 cm round, for hips of 86 to 98, and could not be put on. So the pieces are
//! told how much wider the body gets under the line, and their sides go on far enough apart
//! ([`mou_pattern::fanned::drop_hem_covering`]).
//!
//! # The rule
//!
//! With `B(y)` the tape round the trunk at height `y` ([`TrunkGirths`]) and `y₀` the height of the
//! line, the garment must be, at every `d` mm under the line, `B(y₀ − d) / B(y₀)` times as wide as at
//! the line. The garment there is the body and its ease, so the ease is kept as a share, and is never
//! less than it was.
//!
//! A side is continued straight, so the width grows evenly with `d` and what is asked is one number,
//! the largest of `(B(y₀ − d)/B(y₀) − 1) / d` down to the new hem ([`cover_rate`]). Between two tapes `B`
//! goes evenly, and this is monotonic there: the tapes and the hem itself are all the places to
//! look at. It does not jump as the hem is dragged.
//!
//! The pieces along the line are judged **together**, as they would be cut without this, their fans
//! included: a garment that goes round the body as it is stays as it is, to the bit. If it does not,
//! every piece is made to grow by that share.
//!
//! To each piece the growth of the part of the body under it (the hips are behind: at size 44 the
//! half behind the side line grows by half, that before it by a sixth) was tried and is worse: the side
//! of the back leans by 30 degrees, its width stays at the side as a wing, and the middle of the back,
//! which only a dart could widen, hangs as before.
//!
//! # Who is not told
//!
//! - A line from which the body hardly grows, at the hips or below: a straight skirt stays straight,
//!   and one that narrows goes on narrowing. Up to [`COVER_SLACK`] is left to the fabric; that slack is
//!   taken back evenly as the body grows more, and from [`COVER_FULL`] on there is none. Then the hem is
//!   asked for the body it has under it also before the body grows: 20 mm under the waist a bodice
//!   without ease that went on narrowing would already be too small.
//! - A sleeve, and a hem that comes down to the crotch, which goes round a leg.

use glam::DVec3;
use mou_mesh::body::TrunkGirths;
use mou_mesh::body::zones::FaceZone;
use mou_pattern::outline::PatternPiece;
use mou_pattern::piece::PieceMesh;

use super::entry::is_sleeve;

/// A body that grows under the line by no more than this share asks for nothing.
pub const COVER_SLACK: f64 = 0.035;
/// ... and one that grows by this share or more asks for all of it.
pub const COVER_FULL: f64 = 0.10;
/// A hem whose lowest point is nearer to the crotch than this, mm, goes round a leg.
const LEG_CLEAR_MM: f64 = 10.0;
/// No rate is read nearer to the line than this, mm: two heights nearer are one.
const NEAR_MM: f64 = 1e-3;

/// The share of its width by which a hem must grow for each mm it goes under a line at height `y`,
/// let down by `mm`; below 0 it may lose that much. `None` where nothing is asked, or nothing is known
/// of the body there.
pub fn cover_rate(trunk: &TrunkGirths, y: f64, mm: f64) -> Option<f64> {
    let at_line = trunk.at(y).filter(|&b| b > 0.0)?;
    let grown = |tape: f64| tape / at_line - 1.0;
    let most = trunk.below(y).map(|(_, b)| grown(b)).fold(0.0, f64::max);
    let slack = COVER_SLACK * ((COVER_FULL - most) / (COVER_FULL - COVER_SLACK)).clamp(0.0, 1.0);
    let at_hem = trunk.at(y - mm).map(|b| (y - mm, b));
    trunk
        .below(y)
        .take_while(|&(h, _)| y - h < mm)
        .chain(at_hem)
        .filter(|&(h, _)| y - h > NEAR_MM)
        .map(|(h, b)| (grown(b) - slack) / (y - h))
        .reduce(f64::max)
        .filter(|&rate| rate > 0.0 || slack <= 0.0)
}

/// Where an edge of a piece is on the body: its length there, its mean height and that of its lowest
/// point, mm.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EdgeOnBody {
    len: f64,
    mean: f64,
    lowest: f64,
}

/// Writes in `out` where the edges of a piece are on the body; nothing for a sleeve, whose hems no
/// trunk is under. Does not allocate once `out` has grown.
pub fn edges_on_body(
    mesh: &PieceMesh,
    pos: &[DVec3],
    zones: &[FaceZone],
    out: &mut Vec<EdgeOnBody>,
) {
    out.clear();
    if is_sleeve(mesh, zones) {
        return;
    }
    let n = mesh.rim.len().max(1);
    let at = |k: u32| pos.get(*mesh.rim.get(k as usize % n)? as usize).copied();
    out.extend(mesh.rim_arcs.iter().map(|arc| {
        let (mut sum, mut len, mut lowest) = (0.0, 0.0, f64::INFINITY);
        for k in arc.rim.clone() {
            let (Some(a), Some(b)) = (at(k), at(k + 1)) else {
                return EdgeOnBody::default();
            };
            let step = a.distance(b);
            sum += step * a.y.midpoint(b.y);
            len += step;
            lowest = lowest.min(a.y).min(b.y);
        }
        EdgeOnBody {
            len,
            mean: sum / len,
            lowest,
        }
    }));
}

/// [`cover_rate`] for the hems of `piece` along the line `curve`, let down by `mm`; `on_body` as
/// written by [`edges_on_body`].
pub fn hem_rate(
    trunk: &TrunkGirths,
    piece: &PatternPiece,
    hems: &[bool],
    on_body: &[EdgeOnBody],
    curve: u32,
    mm: f64,
) -> Option<f64> {
    let edges = piece.edges.iter().zip(hems).zip(on_body);
    let on = edges.filter(|((edge, hem), on)| **hem && edge.curve == curve && on.len > 0.0);
    let (len, sum, lowest) = on.fold((0.0, 0.0, f64::INFINITY), |(len, sum, low), (_, on)| {
        (len + on.len, sum + on.len * on.mean, on.lowest.min(low))
    });
    if len <= 0.0 || trunk.at(lowest - LEG_CLEAR_MM).is_none() {
        return None;
    }
    cover_rate(trunk, sum / len, mm)
}
