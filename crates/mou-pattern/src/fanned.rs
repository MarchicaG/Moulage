//! A hem lengthened on a piece that is opened to a fan (M7).
//!
//! A hem is lengthened first and opened after ([`spread`](crate::spread)).
//! On the panel of a long skirt of many panels that order asks the wrong
//! question: the sides of the panel come together over the hips, continued
//! 800 mm they meet, and [`drop_hem`](crate::hem::drop_hem) refuses with
//! [`HemError::Crossing`] a panel whose sides, opened to its fan, are far
//! apart. What is cut is the panel opened: that is the outline to judge.
//!
//! [`drop_hem_fanned`] is [`drop_hem_folded`] told the fan the hem will be
//! opened to. Where the hem lengthened as it is would cross itself, or come
//! to less than [`HEM_NARROW_SHARE`] of its length, it does part of the
//! opening **before** the lengthening. Anywhere else, and without a fan,
//! the bytes are those of [`drop_hem_folded`].
//!
//! # How much is opened first
//!
//! The sides of a run do not bend: an opening turns the one after the hem
//! from the one before it as stiff pieces, prolongations included. So the
//! fan of the lengthened piece (the angle between the chords of its sides,
//! [`base_fan`](crate::spread::base_fan)) is
//!
//! `fan = base + turn`
//!
//! whether the turn comes before the lengthening or after it, and `base` is
//! read off the lengthened outline also when it crosses itself: it takes
//! nothing but the ends of its sides. The turn the fan asks for is then
//! `T = fan − base`, and the piece as cut has turned by `T` in all.
//!
//! Of `T`, what is done first is what brings the sides **parallel** where
//! they arrive at the hem, `A`: `min(T, A)`. Parallel, the new hem is as
//! long as the old one, and the usual opening does the rest on a hem with
//! its slits every 5 mm. `A` does not depend on the fan: while the fan is
//! dragged (above `base + A`) the lengthened outline stays the same bytes.
//!
//! Where `T ≤ A` the sides still come together when all of `T` is done, and
//! the outline tried is the one that is cut: if it crosses itself, that is
//! the answer. Where `T > A` the rest of the opening checks its own
//! outline. So no outline that crosses itself is ever returned, by the same
//! exact check as before ([`contact_of`](crate::hem::contact_of)).
//!
//! Every edge but the hem keeps its length through an opening, and every
//! prolongation is `mm` long: the sides of a seam are lengthened alike
//! whichever of the two pieces is opened first.
//!
//! # Over the body
//!
//! [`drop_hem_covering`] is [`drop_hem_fanned`] told how much the body grows
//! under the line ([`Cover`]). If the hem as it will be cut, opened to its
//! fan, is long enough for that body, nothing changes. If it is not, no fan or
//! too small a one, the piece is lengthened with its sides continued further
//! apart ([`drop_hem_open`]): the traced piece stays as it is, and what the
//! body needs is added below the line, where the body needs it.

use crate::hem::{
    Cover, HemDrop, HemError, HemWorkspace, copy_piece, drop_hem_folded, drop_hem_open,
};
use crate::outline::PatternPiece;
use crate::spread::{FAN_TOL_DEG, Rigid, SpreadWorkspace, base_fan, fan_ratio, spread_to_fan};

/// A hem that comes to less than this share of its length when it is
/// lengthened as it is counts as one that crosses: a hem next to nothing
/// has two or three slits, and the whole fan would open on them.
pub const HEM_NARROW_SHARE: f64 = 0.25;

/// The hem of a piece is as long as the body asks to this, mm.
pub const HEM_COVER_TOL_MM: f64 = 0.1;

/// Times the sides are turned a little more, at most: the length of a hem
/// between a side that leans in and one that leans out is not quite that of
/// Steiner's formula ([`drop_hem_open`]). One or two do on a garment.
const HEM_COVER_TRIES: u32 = 8;

/// What [`drop_hem_fanned`] did, or why it did nothing.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FannedDrop {
    /// As [`drop_hem_folded`] returns it.
    pub done: Result<HemDrop, HemError>,
    /// Whether the outcome may be another with another fan: the sides come
    /// together, and the hem lengthened as it is crosses itself or is next
    /// to nothing. If not, the fan was not read.
    pub narrow: bool,
    /// The turn the piece was opened by before it was lengthened, degrees;
    /// 0 for none.
    pub opened_deg: f64,
    /// Whether its sides were continued further apart, to cover the body
    /// ([`drop_hem_covering`]).
    pub covered: bool,
}

/// [`drop_hem_folded`] for a hem that will then be opened to `fan_deg`
/// degrees ([`spread_to_fan`], with the same `rigid`); `None` for one that
/// will not. See the [module docs](self).
///
/// The piece is lengthened, or is as it was, bit for bit. When it was
/// opened first its fan is still no wider than asked: [`spread_to_fan`]
/// does the rest.
///
/// Never panics. The same input gives the same bytes, whatever the
/// workspaces held before. Does not allocate once the workspaces and the
/// piece have grown.
#[allow(clippy::too_many_arguments)]
pub fn drop_hem_fanned(
    piece: &mut PatternPiece,
    free: &[bool],
    fold: &[bool],
    curve: u32,
    mm: f64,
    fan_deg: Option<f64>,
    rigid: Rigid<'_>,
    hem: &mut HemWorkspace,
    opening: &mut SpreadWorkspace,
) -> FannedDrop {
    let mut short = std::mem::take(&mut opening.short);
    let mut tried = std::mem::take(&mut opening.tried);
    copy_piece(piece, &mut short);
    let done = drop_hem_folded(piece, free, fold, curve, mm, hem);
    let mut out = FannedDrop {
        done,
        narrow: false,
        opened_deg: 0.0,
        covered: false,
    };
    // How far the sides are from parallel where they arrive at the hem.
    let lean = match done {
        Ok(done) if done.is_none() => None,
        Ok(_) | Err(HemError::Crossing) => hem.converging_deg(),
        Err(_) => None,
    };
    if let Some(lean) = lean.filter(|&lean| lean > FAN_TOL_DEG) {
        out.narrow = done.is_err() || hem.hem_share(&short) < HEM_NARROW_SHARE;
        if let Some(fan) = fan_deg.filter(|_| out.narrow) {
            // The outline lengthened as it is, crossed or not: its base.
            copy_piece(&short, &mut tried);
            hem.commit(&mut tried);
            let ask = Ask {
                free,
                fold,
                curve,
                mm,
                fan,
                lean,
                rigid,
            };
            if let Some((done, turn)) = ask.open_first(&short, &mut tried, hem, opening) {
                copy_piece(&tried, piece);
                out.done = Ok(done);
                out.opened_deg = turn;
            }
        }
    }
    opening.short = short;
    opening.tried = tried;
    out
}

/// [`drop_hem_fanned`] for a hem that goes down over the body: at every height
/// below the old hem the piece is at least as wide as `cover` asks, with its
/// fan or with its sides continued further apart. See the
/// [module docs](self#over-the-body).
///
/// A piece that cannot be made so (none of its sides may move, or the outline
/// would cross itself) is lengthened as by [`drop_hem_fanned`]: whether the
/// garment goes on is for who knows the whole of it to say.
///
/// With no cover the bytes are those of [`drop_hem_fanned`], and its promises
/// hold.
#[allow(clippy::too_many_arguments)]
pub fn drop_hem_covering(
    piece: &mut PatternPiece,
    free: &[bool],
    fold: &[bool],
    curve: u32,
    mm: f64,
    fan_deg: Option<f64>,
    cover: Option<Cover<'_>>,
    rigid: Rigid<'_>,
    hem: &mut HemWorkspace,
    opening: &mut SpreadWorkspace,
) -> FannedDrop {
    let Some(cover) = cover.filter(|c| c.rate.is_finite() && mm > 0.0) else {
        return drop_hem_fanned(piece, free, fold, curve, mm, fan_deg, rigid, hem, opening);
    };
    let mut bare = std::mem::take(&mut opening.bare);
    copy_piece(piece, &mut bare);
    let mut out = drop_hem_fanned(piece, free, fold, curve, mm, fan_deg, rigid, hem, opening);
    let lengthened = match out.done {
        Ok(done) => !done.is_none(),
        Err(err) => err == HemError::Crossing,
    };
    if lengthened {
        let was = hem.hems_mm(&bare);
        let want = was * (1.0 + cover.rate * mm);
        let now = out.done.map_or(0.0, |_| hem.hems_mm(piece));
        let short = |now: f64| want - now > HEM_COVER_TOL_MM;
        if short(now) {
            let ratio = fan_deg
                .filter(|_| out.done.is_ok())
                .and_then(|fan| fan_ratio(piece, curve, fan, rigid, opening).ok());
            if ratio.is_none_or(|ratio| short(now * ratio)) {
                let mut rate = cover.rate;
                let mut last = now;
                let mut done = None;
                for _ in 0..HEM_COVER_TRIES {
                    copy_piece(&bare, piece);
                    let ask = Some(Cover { rate, ..cover });
                    let Ok(tried) = drop_hem_open(piece, free, fold, curve, mm, ask, hem) else {
                        done = None;
                        break;
                    };
                    done = Some(tried);
                    let now = hem.hems_mm(piece);
                    // Long enough, or the sides turn no further.
                    if !short(now) || now <= last + HEM_COVER_TOL_MM {
                        break;
                    }
                    last = now;
                    rate += (want - now) / (was * mm);
                }
                if let Some(done) = done {
                    (out.done, out.opened_deg, out.covered) = (Ok(done), 0.0, true);
                } else {
                    copy_piece(&bare, piece);
                    out =
                        drop_hem_fanned(piece, free, fold, curve, mm, fan_deg, rigid, hem, opening);
                }
            }
            // Another fan may be enough, or no longer.
            out.narrow = true;
        }
    }
    opening.bare = bare;
    out
}

/// What is asked of a hem that is to be opened first.
struct Ask<'a> {
    free: &'a [bool],
    fold: &'a [bool],
    curve: u32,
    mm: f64,
    /// The fan the piece is to have, degrees.
    fan: f64,
    /// The turn that brings its sides parallel, degrees.
    lean: f64,
    rigid: Rigid<'a>,
}

impl Ask<'_> {
    /// Opens `short` in part and then lengthens it, in `tried`, which holds
    /// the outline lengthened as it is. The drop and the turn, degrees;
    /// `None` if there is nothing to open, or it does not do.
    fn open_first(
        &self,
        short: &PatternPiece,
        tried: &mut PatternPiece,
        hem: &mut HemWorkspace,
        opening: &mut SpreadWorkspace,
    ) -> Option<(HemDrop, f64)> {
        let (curve, rigid) = (self.curve, self.rigid);
        let base = base_fan(tried, curve, rigid, opening).ok()?;
        let turn = (self.fan - base).min(self.lean);
        if turn.is_nan() || turn <= FAN_TOL_DEG {
            // Closed, the piece has the fan already: it is cut as it is.
            return None;
        }
        let from = base_fan(short, curve, rigid, opening).ok()?;
        copy_piece(short, tried);
        let (opened, _) = spread_to_fan(tried, curve, from + turn, rigid, opening).ok()?;
        let done = drop_hem_folded(tried, self.free, self.fold, curve, self.mm, hem).ok()?;
        // The sides turned as stiff pieces. Not so where a side leans by
        // more than the widest slant a hem follows and is continued down
        // the grain: then the fan would not be the one asked for.
        let fan = base_fan(tried, curve, rigid, opening).ok()?;
        (fan <= self.fan + 2.0 * FAN_TOL_DEG).then_some((done, opened.turn_deg))
    }
}
