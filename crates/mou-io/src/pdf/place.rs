//! Where the name and the grain line of a piece go when their usual place is taken.
//!
//! - **The name** goes on the label point of the piece, where there is most room. On A4 that
//!   point may be across the edge of a sheet, and the words are read on neither: then the name
//!   goes to the nearest place where it is whole on every sheet it touches, inside the piece,
//!   clear of what is drawn there ([`name_spot`]).
//! - **The grain line** is the chord of the piece half the room of the label point to its left.
//!   If it runs on a dart or on a letter, it moves sideways to the nearest clear chord, upright
//!   as before ([`grain_line`]).
//!
//! Without a better place both stay where they were.

use glam::DVec2;
use mou_pattern::outline::{GRAIN_INSET_MM, PatternPiece};
use mou_pattern::piece::RimKind;
use mou_pattern::sheet::Sheet;

use super::centre::{inside, one_sheet};
use super::{CROP_ARM_MM, boxes_meet};

/// Step of the two searches, mm.
const STEP_MM: f64 = 2.0;
/// Between the name and the lines round it, mm.
const NAME_PAD_MM: f64 = 2.0;
/// Between the grain line and a dart, mm.
const DART_CLEAR_MM: f64 = 4.0;
/// Between the grain line and the fold, mm: its symbol goes there.
const FOLD_CLEAR_MM: f64 = 16.0;
/// Between the grain line and the centre of a letter, mm.
const LETTER_CLEAR_MM: f64 = 4.5;

/// The label of a sheet: from its corner, mm, and how long at most.
const SHEET_LABEL_MM: [DVec2; 2] = [DVec2::new(9.0, 2.0), DVec2::new(52.0, 7.5)];
/// The arrow to the next sheet and its label: half the width and how deep, mm.
const ARROW_ROOM_MM: [f64; 2] = [5.0, 9.0];

/// The box round `p`, `half` mm to each side.
pub fn around(p: DVec2, half: f64) -> [DVec2; 2] {
    [p - DVec2::splat(half), p + DVec2::splat(half)]
}

/// Whether segment `a` `b` has a point in the box.
pub fn crosses(a: DVec2, b: DVec2, area: [DVec2; 2]) -> bool {
    clipped(a, b, area).is_some()
}

/// From where to where, as shares of it, segment `a` `b` is in the box; `None` if it is not.
pub fn clipped(a: DVec2, b: DVec2, area: [DVec2; 2]) -> Option<[f64; 2]> {
    let (mut from, mut to) = (0.0_f64, 1.0_f64);
    for axis in 0..2 {
        let (start, along) = (a[axis], b[axis] - a[axis]);
        let (low, high) = (area[0][axis] - start, area[1][axis] - start);
        if along == 0.0 {
            if low > 0.0 || high < 0.0 {
                return None;
            }
        } else {
            let (s, t) = (low / along, high / along);
            from = from.max(s.min(t));
            to = to.min(s.max(t));
        }
    }
    (from <= to).then_some([from, to])
}

/// What the sheets that `area` touches print of their own: the label, the crop marks, the
/// arrows to the neighbours.
pub fn sheet_marks(sheet: &Sheet, area: [DVec2; 2]) -> Vec<[DVec2; 2]> {
    let mut out = Vec::new();
    let overlap = sheet.paper.overlap_mm();
    for page in &sheet.pages {
        if !boxes_meet([page.min, page.max], area) {
            continue;
        }
        out.push(SHEET_LABEL_MM.map(|p| page.min + p));
        if overlap <= 0.0 {
            continue;
        }
        let mid = (page.min + page.max) / 2.0;
        let [half, deep] = ARROW_ROOM_MM;
        for (x, inwards) in [(page.min.x, deep), (page.max.x, -deep)] {
            let (p, q) = (
                DVec2::new(x, mid.y - half),
                DVec2::new(x + inwards, mid.y + half),
            );
            out.push([p.min(q), p.max(q)]);
            for y in [page.min.y, page.max.y - overlap] {
                let low = DVec2::new(if inwards > 0.0 { x } else { x - overlap }, y);
                out.push([low - CROP_ARM_MM, low + overlap + CROP_ARM_MM]);
            }
        }
        for (y, inwards) in [(page.min.y, deep), (page.max.y, -deep)] {
            let (p, q) = (
                DVec2::new(mid.x - half, y),
                DVec2::new(mid.x + half, y + inwards),
            );
            out.push([p.min(q), p.max(q)]);
        }
    }
    out
}

/// Step of the search for the test square, mm, and the least between it and a piece or the edge of
/// the sheet.
const SQUARE_STEP_MM: f64 = 10.0;
const SQUARE_CLEAR_MM: f64 = 5.0;

/// Where a square of side `side` mm goes on the sheets, off every piece: the first sheet with
/// room, and its corner there; from the bottom right, where the pieces come last. `cuts` are the
/// cutting lines of the pieces, at every size, with their boxes, in the plane.
pub fn square_spot(
    sheet: &Sheet,
    cuts: &[(Vec<DVec2>, [DVec2; 2])],
    side: f64,
) -> Option<(usize, DVec2)> {
    let clear = DVec2::splat(SQUARE_CLEAR_MM);
    let free = |area: [DVec2; 2]| {
        let grown = [area[0] - clear, area[1] + clear];
        cuts.iter().all(|(line, bounds)| {
            !boxes_meet(*bounds, grown)
                || !line.windows(2).any(|w| crosses(w[0], w[1], grown)) && !inside(line, area[0])
        })
    };
    for (n, page) in sheet.pages.iter().enumerate() {
        let marks = sheet_marks(sheet, [page.min, page.max]);
        let last = page.max - clear - DVec2::splat(side);
        let mut at = last;
        while at.y >= page.min.y + SQUARE_CLEAR_MM {
            at.x = last.x;
            while at.x >= page.min.x + SQUARE_CLEAR_MM {
                let area = [at, at + DVec2::splat(side)];
                if !marks.iter().any(|m| boxes_meet(*m, area)) && free(area) {
                    return Some((n, at));
                }
                at.x -= SQUARE_STEP_MM;
            }
            at.y -= SQUARE_STEP_MM;
        }
    }
    None
}

/// Where the centre of the name of a piece goes: `centre`, or the nearest place (`STEP_MM`
/// apart) where a box of half size `half` is whole on one sheet, inside `outline` and clear of
/// `lines` (polylines) and of the boxes `avoid`; `None` if there is none. Unless it `moves` anyway, one
/// that is on one sheet already stays. All in the plane.
pub fn name_spot(
    (sheet, moves): (&Sheet, bool),
    (centre, half): (DVec2, DVec2),
    outline: &[DVec2],
    lines: &[Vec<DVec2>],
    avoid: &[[DVec2; 2]],
) -> Option<DVec2> {
    let spread = half + DVec2::splat(NAME_PAD_MM);
    let on_one = |c: DVec2| one_sheet(sheet, [c - half, c + half]);
    if !moves && on_one(centre) || !centre.is_finite() || !half.is_finite() {
        return Some(centre);
    }
    let mut points = outline.iter().copied().filter(|p| p.is_finite());
    let first = points.next()?;
    let [low, high] = points.fold([first; 2], |b, p| [b[0].min(p), b[1].max(p)]);
    let marks = sheet_marks(sheet, [low, high]);
    let free = |c: DVec2| {
        let area = [c - spread, c + spread];
        inside(outline, c)
            && !avoid.iter().chain(&marks).any(|b| boxes_meet(*b, area))
            && !std::iter::once(outline)
                .chain(lines.iter().map(Vec::as_slice))
                .any(|line| line.windows(2).any(|w| crosses(w[0], w[1], area)))
    };
    let steps = [(low - centre) / STEP_MM, (high - centre) / STEP_MM];
    nearest_step(steps, |offset| {
        let c = centre + offset * STEP_MM;
        on_one(c) && free(c)
    })
    .map(|offset| centre + offset * STEP_MM)
}

/// The whole steps in the box `back` `ahead` round zero that `fits` takes, the nearest to zero;
/// of those as near, the first by row and then by column. It goes outwards ring by ring, a step
/// wide: the place is most often close, and the box has thousands of them.
fn nearest_step([back, ahead]: [DVec2; 2], fits: impl Fn(DVec2) -> bool) -> Option<DVec2> {
    let (from, to) = (back.ceil(), ahead.floor());
    let far = from.abs().max(to.abs()).length();
    let mut ring = Vec::new();
    let mut inner = 0.0_f64;
    while inner <= far {
        let outer = inner + 1.0;
        let holds = |p: DVec2| (inner * inner..outer * outer).contains(&p.length_squared());
        ring.clear();
        let mut j = from.y.max(-outer);
        while j <= to.y.min(outer) {
            // The ring crosses the row at the left and at the right, or once near its top.
            let half = |r: f64| (r * r - j * j).max(0.0).sqrt();
            let (wide, hole) = (half(outer).ceil(), half(inner).floor());
            let mut i = from.x.max(-wide);
            while i <= to.x.min(wide) {
                if i > -hole && i < hole {
                    i = hole;
                    continue;
                }
                let p = DVec2::new(i, j);
                if holds(p) {
                    ring.push(p);
                }
                i += 1.0;
            }
            j += 1.0;
        }
        // A stable sort, so ties go by row and then by column.
        ring.sort_by(|a, b| a.length_squared().total_cmp(&b.length_squared()));
        if let Some(found) = ring.iter().copied().find(|&p| fits(p)) {
            return Some(found);
        }
        inner = outer;
    }
    None
}

/// Distance between segments `a` and `b`.
fn apart([a0, a1]: [DVec2; 2], [b0, b1]: [DVec2; 2]) -> f64 {
    let to = |p: DVec2, from: DVec2, end: DVec2| {
        let along = end - from;
        let len2 = along.length_squared();
        let t = if len2 > 0.0 {
            ((p - from).dot(along) / len2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        p.distance(from + along * t)
    };
    let side = |p: DVec2, q: DVec2, r: DVec2| (q - p).perp_dot(r - p);
    if side(a0, a1, b0) * side(a0, a1, b1) < 0.0 && side(b0, b1, a0) * side(b0, b1, a1) < 0.0 {
        return 0.0;
    }
    to(a0, b0, b1)
        .min(to(a1, b0, b1))
        .min(to(b0, a0, a1))
        .min(to(b1, a0, a1))
}

/// The upright chord of the piece at `x` through the height of the label point, short of the
/// outline as [`PatternPiece::grain`] is: from its lower end to its upper end.
fn chord(piece: &PatternPiece, x: f64) -> Option<[DVec2; 2]> {
    let level = piece.label_at.y;
    let (mut above, mut below) = (f64::NEG_INFINITY, f64::INFINITY);
    for w in piece.points.windows(2) {
        let (a, b) = (w[0], w[1]);
        if (a.x <= x) != (b.x <= x) {
            let y = a.y + (x - a.x) / (b.x - a.x) * (b.y - a.y);
            if y <= level {
                above = above.max(y);
            } else {
                below = below.min(y);
            }
        }
    }
    (above.is_finite() && below.is_finite()).then(|| {
        let inset = GRAIN_INSET_MM.min(0.25 * (below - above));
        [DVec2::new(x, below - inset), DVec2::new(x, above + inset)]
    })
}

/// The grain line of `piece` as it prints, in the frame of the piece: `grain`, or if that runs
/// on a dart, on one of the `letters` (their centres) or where the symbol of the `fold` goes, the nearest upright chord that does
/// not, within the circle of the label point and off the name (`name`: its box), at least half
/// as long; `grain` if there is none.
pub fn grain_line(
    piece: &PatternPiece,
    grain: [DVec2; 2],
    (letters, fold): (&[DVec2], Option<[DVec2; 2]>),
    name: [DVec2; 2],
) -> [DVec2; 2] {
    let darts: Vec<&[DVec2]> = (0..piece.edges.len())
        .filter(|&e| piece.edges[e].kind == RimKind::Dart)
        .map(|e| piece.edge_points(e))
        .collect();
    let clear = |g: [DVec2; 2]| {
        letters.iter().all(|&c| apart(g, [c, c]) >= LETTER_CLEAR_MM)
            && fold.is_none_or(|fold| apart(g, fold) >= FOLD_CLEAR_MM)
            && darts.iter().all(|d| {
                d.windows(2)
                    .all(|w| apart(g, [w[0], w[1]]) >= DART_CLEAR_MM)
            })
    };
    let len = grain[0].distance(grain[1]);
    if !len.is_finite() || clear(grain) {
        return grain;
    }
    let (from, at, room) = (grain[0].x, piece.label_at.x, 0.9 * piece.label_room_mm);
    let mut k = 1.0;
    while k * STEP_MM <= 2.0 * room {
        for x in [from - k * STEP_MM, from + k * STEP_MM] {
            if (x - at).abs() > room {
                continue;
            }
            if let Some(g) = chord(piece, x)
                && g[0].distance(g[1]) >= 0.5 * len
                && !crosses(g[0], g[1], name)
                && clear(g)
            {
                return g;
            }
        }
        k += 1.0;
    }
    grain
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What [`nearest_step`] says, from the list of all the steps.
    fn from_the_list([back, ahead]: [DVec2; 2], fits: impl Fn(DVec2) -> bool) -> Option<DVec2> {
        let mut all = Vec::new();
        let mut j = back.y.ceil();
        while j <= ahead.y {
            let mut i = back.x.ceil();
            while i <= ahead.x {
                all.push(DVec2::new(i, j));
                i += 1.0;
            }
            j += 1.0;
        }
        all.sort_by(|a, b| a.length_squared().total_cmp(&b.length_squared()));
        all.into_iter().find(|&p| fits(p))
    }

    #[test]
    fn the_nearest_step_is_the_first_of_the_list() {
        let boxes = [
            [DVec2::new(-20.3, -14.0), DVec2::new(17.0, 25.9)],
            [DVec2::new(-3.5, -40.0), DVec2::new(0.5, 2.0)],
            // Not round zero: a label point outside its piece.
            [DVec2::new(4.2, -9.0), DVec2::new(12.0, -3.1)],
            [DVec2::new(0.2, 0.2), DVec2::new(0.8, 0.8)],
        ];
        for of in boxes {
            // Every place in its turn: those before it, in the order of the list, do not fit.
            let taken = std::cell::RefCell::new(Vec::new());
            loop {
                let fits = |p: DVec2| !taken.borrow().contains(&p);
                let (a, b) = (nearest_step(of, fits), from_the_list(of, fits));
                assert_eq!(a, b, "after {}", taken.borrow().len());
                let Some(p) = a else { break };
                taken.borrow_mut().push(p);
            }
        }
    }
}
