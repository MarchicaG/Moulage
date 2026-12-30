//! The centre of the garment on a piece (M3-T18, D48).
//!
//! A piece with an edge on a centre says so on its sheet, in the plane of the layout (the
//! piece already turned and moved):
//!
//! - **On the fold** ([`CentreKind::Fold`]): the piece is half of the garment. Along the
//!   stretch of the cutting line that goes on the fold of the fabric ([`CutLine::fold`]) the
//!   line of the fold, dash and dot, heavier than the seam line; the symbol of the fold, a
//!   double arrow bent at a right angle whose points touch the line; and "CENTRO DAVANTI — sulla
//!   piega del tessuto" along it. The cutting line and the seam line do not run on the fold:
//!   nothing is cut there.
//! - **Sewn** ([`CentreKind::Seam`]) or **open** ([`CentreKind::Open`]): the name of the centre
//!   along the edge, inside the piece.
//!
//! - **Without the mirror** no edge is a centre of the garment: where the middle of the body runs
//!   along an edge, or crosses the outline, the core says it ([`CentreMark`]). The name is written
//!   along the edge, or beside a stroke across the seam line ([`middles`]).
//!
//! Where the words and the symbol go is the first place, going out from the preferred one,
//! where they are inside the cutting line, inside one sheet of the print (a word across the
//! crop marks is read on none), and away from what the piece already has: its name, the
//! letters of the seams, the notches, the grain line.

use crate::lang::Lang;
use glam::DVec2;
use mou_pattern::outline::CentreKind;
use mou_pattern::sheet::{CentreSide, PageRect, PrintCentre, PrintPiece, Sheet, Turn};

use super::canvas::{Align, Canvas, PT_PER_MM};
use super::text::{self, Font};
use super::{ARROW_MM, GRAIN_MM, boxes_meet, meets};

/// The line of the fold: wider than the seam line and the grain, narrower than the cut.
pub const FOLD_MM: f64 = 0.5;
/// Dash, gap, dot, gap of the line of the fold.
pub const FOLD_DASH_MM: [f64; 4] = [14.0, 3.0, 0.01, 3.0];
/// A segment this close to the line of the fold, at both ends, is on it.
const ON_FOLD_MM: f64 = 0.01;
/// Size of the writing, pt, from the one tried first to the smallest.
const SIZES_PT: [f64; 3] = [7.0, 6.0, 5.0];
/// The writing is between this distance from the line and this, mm, inside the piece.
const BAND_MM: [f64; 2] = [1.6, 5.0];
/// Room kept round everything that is placed, mm.
const PAD_MM: f64 = 1.0;
/// What a sheet leaves free at its edge, mm.
const SHEET_PAD_MM: f64 = 1.5;
/// Step of the search along the line, mm.
const STEP_MM: f64 = 2.0;
/// The symbol of the fold: span between the points and depth, mm, and the smaller ones tried
/// when there is no room.
const SYMBOLS_MM: [[f64; 2]; 3] = [[30.0, 12.0], [21.0, 8.4], [15.0, 6.0]];
/// The symbol is checked from this far into the piece: its points are on the cutting line.
const SYMBOL_FROM_MM: f64 = 0.5;
/// The arrows of the symbol: length and half width, mm.
const HEAD_MM: [f64; 2] = [ARROW_MM[0] * 0.8, ARROW_MM[1] * 0.85];

/// A line of writing, centred on `at`.
#[derive(Debug, Clone)]
pub struct Writing {
    pub at: DVec2,
    /// Counter-clockwise as seen on the page, radians.
    pub angle: f64,
    pub size: f64,
    pub text: String,
    /// What it covers in the plane.
    pub area: [DVec2; 2],
    /// The stroke at the edge of the piece it is the name of, if the centre crosses the edge there.
    pub tick: Option<[DVec2; 2]>,
}

/// Where the middle of the body is on a piece of a garment drawn without the mirror.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CentreMark {
    /// The piece given to the writer.
    pub piece: u32,
    pub side: CentreSide,
    pub on: CentreOn,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CentreOn {
    /// This edge of the piece runs along it.
    Edge(u32),
    /// It crosses the seam line at `at`, in the frame of the piece, where the line runs `along`.
    Point { at: DVec2, along: DVec2 },
}

/// The symbol of the fold: where the two arrows touch the line and where their tails end.
#[derive(Debug, Clone, Copy)]
pub struct Symbol {
    pub tips: [DVec2; 2],
    pub tails: [DVec2; 2],
    /// Unit vector from the tails to the line: where the arrows point.
    pub points: DVec2,
    pub area: [DVec2; 2],
}

/// What a piece draws of its centre, in the plane of the layout.
#[derive(Debug, Clone, Default)]
pub struct CentreMarks {
    /// The stretch of the cutting line on the fold of the fabric.
    pub fold: Option<[DVec2; 2]>,
    pub symbol: Option<Symbol>,
    pub writings: Vec<Writing>,
}

impl CentreMarks {
    /// Whether the segment `a` `b` lies on the fold: it is not drawn as a seam or a cut.
    pub fn on_fold(&self, from: DVec2, to: DVec2) -> bool {
        let Some([start, end]) = self.fold else {
            return false;
        };
        let len = start.distance(end);
        if len <= 0.0 {
            return false;
        }
        let along = (end - start) / len;
        let near = |x: DVec2| {
            let d = x - start;
            d.perp_dot(along).abs() <= ON_FOLD_MM
                && d.dot(along) >= -ON_FOLD_MM
                && d.dot(along) <= len + ON_FOLD_MM
        };
        near(from) && near(to)
    }

    /// Draws the fold line, the symbol and the writings that meet `here`.
    pub fn draw(&self, c: &mut Canvas, here: [DVec2; 2]) {
        if self.fold.is_none() && self.symbol.is_none() && self.writings.is_empty() {
            return;
        }
        c.round_caps();
        c.stroke_gray(0.0);
        c.fill_gray(0.0);
        if let Some([a, b]) = self.fold
            && meets(a, b, here[0], here[1])
        {
            c.width_mm(FOLD_MM);
            c.dash_dot_mm(FOLD_DASH_MM);
            c.line(a, b);
            c.dash_mm(None);
        }
        if let Some(s) = &self.symbol
            && boxes_meet(s.area, here)
        {
            c.width_mm(GRAIN_MM);
            for k in 0..2 {
                c.line(s.tails[k], s.tips[k] - s.points * HEAD_MM[0]);
            }
            c.line(s.tails[0], s.tails[1]);
            for tip in s.tips {
                c.arrow_head(tip, s.points, HEAD_MM[0], HEAD_MM[1]);
            }
        }
        for w in &self.writings {
            if boxes_meet(w.area, here) {
                if let Some([a, b]) = w.tick {
                    c.width_mm(GRAIN_MM);
                    c.line(a, b);
                }
                c.text(Font::Bold, w.size, w.at, Align::Centre, w.angle, &w.text);
            }
        }
    }
}

/// The angle a text along `dir` is written at: upright, and reading upwards along a line that
/// is (nearly) vertical. Counter-clockwise on the page; the plane's y is down.
fn reading_angle(dir: DVec2) -> f64 {
    let mut angle = (-dir.y).atan2(dir.x);
    if angle.cos() < -0.5 || (angle.cos().abs() <= 0.5 && angle.sin() < 0.0) {
        angle += std::f64::consts::PI;
    }
    angle
}

/// A straight run of the outline: where it starts, the unit vector along it, the unit vector
/// into the piece, and its length.
struct Run {
    p: DVec2,
    u: DVec2,
    n: DVec2,
    len: f64,
}

impl Run {
    fn new(a: DVec2, b: DVec2, inside: DVec2) -> Option<Self> {
        let len = a.distance(b);
        if !(a.is_finite() && b.is_finite()) || len < 1.0 {
            return None;
        }
        let u = (b - a) / len;
        let mut n = DVec2::new(-u.y, u.x);
        if n.dot(inside - a) < 0.0 {
            n = -n;
        }
        Some(Self { p: a, u, n, len })
    }

    /// The corners of the rectangle from `t0` to `t1` along the run and `s0` to `s1` into the
    /// piece.
    fn corners(&self, t: [f64; 2], s: [f64; 2]) -> [DVec2; 4] {
        let at = |t: f64, s: f64| self.p + self.u * t + self.n * s;
        [
            at(t[0], s[0]),
            at(t[1], s[0]),
            at(t[1], s[1]),
            at(t[0], s[1]),
        ]
    }
}

fn aabb(points: &[DVec2]) -> [DVec2; 2] {
    points
        .iter()
        .fold([points[0]; 2], |b, &p| [b[0].min(p), b[1].max(p)])
}

fn pad(b: [DVec2; 2], by: f64) -> [DVec2; 2] {
    [b[0] - DVec2::splat(by), b[1] + DVec2::splat(by)]
}

/// Whether the point is inside the closed polygon.
pub fn inside(poly: &[DVec2], p: DVec2) -> bool {
    let mut odd = false;
    for w in poly.windows(2) {
        let (a, b) = (w[0], w[1]);
        if (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x) {
            odd = !odd;
        }
    }
    odd
}

/// Whether the segment has a point in the rectangle `corners`: between two of the few points of a long
/// word that are asked for, a corner of the cutting line may come in. The segment is clipped on the two
/// sides of the rectangle in turn (Liang and Barsky, "A new concept and method for line clipping", ACM
/// Trans. Graph. 3, 1984).
fn passes_through(corners: &[DVec2; 4], [a, b]: [DVec2; 2]) -> bool {
    let [mut from, mut to] = [0.0_f64, 1.0_f64];
    for side in [corners[1] - corners[0], corners[3] - corners[0]] {
        // From 0 to 1 across the rectangle.
        let across = |p: DVec2| (p - corners[0]).dot(side) / side.length_squared();
        let (start, end) = (across(a), across(b));
        let step = end - start;
        // Along the other side: in the band between the two, or never.
        #[allow(clippy::float_cmp)]
        if step == 0.0 {
            if !(0.0..=1.0).contains(&start) {
                return false;
            }
            continue;
        }
        let at = [-start / step, (1.0 - start) / step];
        from = from.max(at[0].min(at[1]));
        to = to.min(at[0].max(at[1]));
    }
    from <= to
}

/// Whether the box is on a printed sheet, and whole on every sheet of the grid it touches, clear of
/// the edge of the printable area: nothing is cut by the border of a sheet, and a word in the
/// overlap of two A4 sheets is whole on both.
pub fn one_sheet(sheet: &Sheet, b: [DVec2; 2]) -> bool {
    let paper = sheet.paper;
    let printed = |p: &PageRect| b[0].cmpge(p.min).all() && b[1].cmple(p.max).all();
    if !sheet.pages.iter().any(printed) {
        return false;
    }
    let (step, size) = (paper.step_mm(), paper.printable_mm());
    let whole = |lo: f64, hi: f64, step: f64, size: f64| {
        let first = ((lo - SHEET_PAD_MM - size) / step).floor().max(0.0);
        let last = ((hi + SHEET_PAD_MM) / step).ceil();
        let mut k = first;
        while k <= last {
            let from = k * step;
            let touches = hi > from - SHEET_PAD_MM && lo < from + size + SHEET_PAD_MM;
            if touches && !(lo >= from + SHEET_PAD_MM && hi <= from + size - SHEET_PAD_MM) {
                return false;
            }
            k += 1.0;
        }
        true
    };
    whole(b[0].x, b[1].x, step.x, size.x) && whole(b[0].y, b[1].y, step.y, size.y)
}

/// Where things may go on one piece.
struct Room<'a> {
    sheet: &'a Sheet,
    /// The cutting line, closed, in the plane.
    poly: &'a [DVec2],
    /// What is there already.
    avoid: Vec<[DVec2; 2]>,
}

impl Room<'_> {
    fn free(&self, corners: &[DVec2; 4]) -> bool {
        let b = pad(aabb(corners), PAD_MM);
        if !one_sheet(self.sheet, b) || self.avoid.iter().any(|a| boxes_meet(*a, b)) {
            return false;
        }
        let mid = |i: usize| (corners[i] + corners[(i + 1) % 4]) / 2.0;
        let centre = (corners[0] + corners[2]) / 2.0;
        corners
            .iter()
            .copied()
            .chain((0..4).map(mid))
            .chain([centre])
            .all(|p| inside(self.poly, p))
            && !(self.poly.windows(2)).any(|w| passes_through(corners, [w[0], w[1]]))
    }

    /// The first place along `run`, from the one nearest `prefer` (a fraction of its length)
    /// going out both ways, where a rectangle `len` long and `band` into the piece is free:
    /// its start along the run.
    fn find(&self, run: &Run, margin: f64, len: f64, band: [f64; 2], prefer: f64) -> Option<f64> {
        let (lo, hi) = (margin, run.len - margin - len);
        if hi < lo {
            return None;
        }
        let want = (prefer * run.len - len / 2.0).clamp(lo, hi);
        let mut starts = Vec::new();
        let mut t = lo;
        while t < hi {
            starts.push(t);
            t += STEP_MM;
        }
        starts.push(hi);
        starts.sort_by(|a, b| (a - want).abs().total_cmp(&(b - want).abs()));
        starts
            .into_iter()
            .find(|&t| self.free(&run.corners([t, t + len], band)))
    }
}

fn side_word(side: CentreSide, lang: Lang) -> &'static str {
    match (lang, side) {
        (Lang::En, CentreSide::Front) => "CENTRE FRONT",
        (Lang::En, CentreSide::Back) => "CENTRE BACK",
        (Lang::It, CentreSide::Front) => "CENTRO DAVANTI",
        (Lang::It, CentreSide::Back) => "CENTRO DIETRO",
    }
}

/// What the writing along a centre says.
fn saying(c: PrintCentre, buttoned: bool, lang: Lang) -> String {
    let what = match (lang, c.kind) {
        (Lang::En, CentreKind::Open) if buttoned => "buttons",
        (Lang::En, CentreKind::Fold) => "on the fold of the fabric",
        (Lang::En, CentreKind::Seam) => "seam",
        (Lang::En, CentreKind::Open) => "open",
        (Lang::It, CentreKind::Open) if buttoned => "bottoni",
        (Lang::It, CentreKind::Fold) => "sulla piega del tessuto",
        (Lang::It, CentreKind::Seam) => "cucitura",
        (Lang::It, CentreKind::Open) => "aperto",
    };
    format!("{} \u{2014} {what}", side_word(c.side, lang))
}

/// Writes `says` along `run`, the first size and wording that fit; `prefer` is where along it.
fn write(
    room: &mut Room<'_>,
    run: &Run,
    margin: f64,
    says: [&str; 2],
    prefer: f64,
) -> Option<Writing> {
    write_in(room, run, margin, says, prefer, BAND_MM)
}

/// [`write`] between these two distances from the line.
fn write_in(
    room: &mut Room<'_>,
    run: &Run,
    margin: f64,
    says: [&str; 2],
    prefer: f64,
    band: [f64; 2],
) -> Option<Writing> {
    let tries = [
        (says[0], SIZES_PT[0]),
        (says[0], SIZES_PT[1]),
        (says[0], SIZES_PT[2]),
        (says[1], SIZES_PT[0]),
        (says[1], SIZES_PT[2]),
    ];
    for (said, size) in tries {
        let len = text::width(Font::Bold, size, said) / PT_PER_MM;
        if let Some(t) = room.find(run, margin, len, band, prefer) {
            let middle = f64::midpoint(band[0], band[1]);
            let at = run.p + run.u * (t + len / 2.0) + run.n * middle;
            let area = aabb(&run.corners([t, t + len], band));
            room.avoid.push(area);
            return Some(Writing {
                at,
                angle: reading_angle(run.u),
                size,
                text: said.to_owned(),
                area,
                tick: None,
            });
        }
    }
    None
}

/// The symbol of the fold along `run`, as large as fits.
fn symbol(room: &mut Room<'_>, run: &Run, margin: f64, prefer: f64) -> Option<Symbol> {
    for [span, depth] in SYMBOLS_MM {
        // The room it takes: its span, from the line to the end of its tails.
        if let Some(t) = room.find(run, margin, span, [SYMBOL_FROM_MM, depth], prefer) {
            let tip = |t: f64| run.p + run.u * t;
            let tips = [tip(t), tip(t + span)];
            let tails = [tips[0] + run.n * depth, tips[1] + run.n * depth];
            let area = aabb(&run.corners([t, t + span], [0.0, depth]));
            room.avoid.push(area);
            return Some(Symbol {
                tips,
                tails,
                points: -run.n,
                area,
            });
        }
    }
    None
}

/// The marks of the centre of `piece`, whose frame is turned and moved as `(at, turn)` says;
/// `avoid` is what is on the piece already, in the plane; `buttoned`, whether an open centre has
/// buttons, by its edge.
pub fn marks(
    piece: &PrintPiece<'_>,
    cut: &[DVec2],
    sheet: &Sheet,
    avoid: Vec<[DVec2; 2]>,
    to_plane: impl Fn(DVec2) -> DVec2,
    buttoned: impl Fn(usize) -> bool,
    lang: Lang,
) -> CentreMarks {
    let mut out = CentreMarks::default();
    if !piece.centre.iter().any(Option::is_some) || cut.len() < 4 {
        return out;
    }
    let mut room = Room {
        sheet,
        poly: cut,
        avoid,
    };
    let body = &cut[..cut.len() - 1];
    #[allow(clippy::cast_precision_loss)]
    let inside_point = body.iter().sum::<DVec2>() / body.len() as f64;

    // The fold.
    let fold_centre = piece
        .centre
        .iter()
        .flatten()
        .find(|c| c.kind == CentreKind::Fold);
    if let (Some(centre), Some([a, b])) = (fold_centre, piece.cut_line.fold) {
        let (a, b) = (to_plane(a), to_plane(b));
        if let Some(run) = Run::new(a, b, inside_point) {
            out.fold = Some([a, b]);
            let full = saying(*centre, false, lang);
            let short = side_word(centre.side, lang);
            // The symbol first, towards the start of the line; the writing where it fits.
            out.symbol = symbol(&mut room, &run, 12.0, 0.25);
            out.writings
                .extend(write(&mut room, &run, 12.0, [&full, short], 0.62));
        }
    }

    // The centre that is sewn or open: the name along the edge.
    for (e, centre) in piece.centre.iter().enumerate() {
        let Some(centre) = centre.filter(|c| c.kind != CentreKind::Fold) else {
            continue;
        };
        let pts = piece.piece.edge_points(e);
        let (Some(&first), Some(&last)) = (pts.first(), pts.last()) else {
            continue;
        };
        let Some(run) = Run::new(to_plane(first), to_plane(last), inside_point) else {
            continue;
        };
        let full = saying(centre, buttoned(e), lang);
        let short = side_word(centre.side, lang);
        out.writings
            .extend(write(&mut room, &run, 4.0, [&full, short], 0.5));
    }
    out
}

/// How far an edge may be from a straight stretch of it, mm: less than the words are.
const STRAIGHT_MM: f64 = 0.4;

/// The ends of the longest straight stretch of the edge `points`: a centre bends at the waist, and
/// words along the line between its ends would run into it.
fn straightest(points: &[DVec2]) -> Option<[DVec2; 2]> {
    let mut best: Option<[DVec2; 2]> = None;
    for (i, &a) in points.iter().enumerate() {
        for (n, &b) in points[i + 1..].iter().enumerate() {
            let Some(u) = (b - a).try_normalize() else {
                continue;
            };
            let mut between = points[i + 1..=i + n].iter();
            if between.any(|p| (*p - a).perp_dot(u).abs() > STRAIGHT_MM) {
                break;
            }
            if best.is_none_or(|[c, d]| c.distance_squared(d) < a.distance_squared(b)) {
                best = Some([a, b]);
            }
        }
    }
    best
}

/// How far the stroke where a centre crosses the seam line goes into the piece, mm: the first that
/// meets nothing, or the last.
const TICKS_MM: [f64; 3] = [8.0, 5.0, 3.0];
/// How far from that place its name may be, along the edge, mm.
const TICK_RUN_MM: f64 = 45.0;
/// The distances from the edge the name is tried at, from the nearest, mm.
const TICK_BANDS_MM: [[f64; 2]; 3] = [BAND_MM, [6.0, 9.4], [11.0, 14.4]];

/// The names of the centres `on` the piece, of a garment drawn without the mirror; the others as
/// for [`marks`].
pub fn middles<'a>(
    piece: &PrintPiece<'_>,
    cut: &[DVec2],
    sheet: &Sheet,
    avoid: Vec<[DVec2; 2]>,
    (at, turn): (DVec2, Turn),
    on: impl Iterator<Item = &'a CentreMark>,
    lang: Lang,
) -> Vec<Writing> {
    let mut out = Vec::new();
    if cut.len() < 4 {
        return out;
    }
    let mut room = Room {
        sheet,
        poly: cut,
        avoid,
    };
    let to_plane = |p: DVec2| turn.apply(p) + at;
    let body = &cut[..cut.len() - 1];
    #[allow(clippy::cast_precision_loss)]
    let inner = body.iter().sum::<DVec2>() / body.len() as f64;
    for mark in on {
        let name = side_word(mark.side, lang);
        match mark.on {
            CentreOn::Edge(edge) => {
                let straight = straightest(piece.piece.edge_points(edge as usize));
                let run = straight.and_then(|[a, b]| Run::new(to_plane(a), to_plane(b), inner));
                out.extend(run.and_then(|run| write(&mut room, &run, 4.0, [name; 2], 0.5)));
            }
            CentreOn::Point { at, along } => {
                // The piece is on the right of the outline (y down).
                let (p, u) = (to_plane(at), turn.apply(along));
                let into = DVec2::new(u.y, -u.x);
                let run = Run {
                    p: p - u * TICK_RUN_MM,
                    u,
                    n: into,
                    len: 2.0 * TICK_RUN_MM,
                };
                let ticks = TICKS_MM.map(|mm| [p, p + into * mm]);
                let clear = |t: &&[DVec2; 2]| {
                    let own = aabb(&t[..]);
                    !room.avoid.iter().any(|b| boxes_meet(*b, own))
                };
                let tick = *ticks.iter().find(clear).unwrap_or(&ticks[2]);
                let taken = room.avoid.len();
                room.avoid.push(aabb(&tick));
                let mut bands = TICK_BANDS_MM.into_iter();
                let said =
                    bands.find_map(|band| write_in(&mut room, &run, 0.0, [name; 2], 0.5, band));
                if let Some(mut said) = said {
                    let own = aabb(&tick);
                    said.area = [said.area[0].min(own[0]), said.area[1].max(own[1])];
                    said.tick = Some(tick);
                    out.push(said);
                } else {
                    // A stroke without a name says nothing.
                    room.avoid.truncate(taken);
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A corner of the cutting line that comes into a word between the points of it that are looked at.
    #[test]
    fn a_thin_corner_in_a_long_word_is_seen() {
        let word = [
            DVec2::new(10.0, 10.0),
            DVec2::new(70.0, 10.0),
            DVec2::new(70.0, 14.0),
            DVec2::new(10.0, 14.0),
        ];
        let through = |a: (f64, f64), b: (f64, f64)| passes_through(&word, [a.into(), b.into()]);
        // The two sides of a notch whose tip is in the word.
        assert!(through((24.0, 0.0), (25.0, 12.0)) && through((25.0, 12.0), (26.0, 0.0)));
        // Right through it, and along it.
        assert!(through((30.0, 0.0), (31.0, 30.0)) && through((0.0, 12.0), (90.0, 12.0)));
        // Beside it, level, upright and past a corner.
        assert!(!through((0.0, 9.0), (90.0, 9.0)) && !through((9.0, 0.0), (9.0, 30.0)));
        assert!(!through((0.0, 12.0), (12.0, 0.0)) && !through((24.0, 0.0), (25.0, 9.5)));
    }
}
