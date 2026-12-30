//! The buttoned centres (M8, `docs/plans/M8-bottoni.md`): what the print needs of each lap beside
//! its facing, which is given to the writer as a piece. A garment without any prints as it did,
//! byte for byte.
//!
//! - **On the piece** ([`dress`]): the piece goes on beyond its centre, and its cutting line with
//!   it. The seam line runs on round the lap; along its edge how wide it is; on the centre the
//!   buttonholes and the crosses of the buttons, both on the one piece, which is cut twice. In a
//!   nested print they are those of the largest size.
//! - **On its facing**: its letter on the edge sewn to the border, that of the facing of a border
//!   it is cut in one with, and what is done with its ends.
//! - **On the cover**: how many buttons and where, by groups of sizes ([`section`]); the facing is
//!   sewn on with the others ([`Faced`]), the buttonholes and the buttons come last ([`steps`]).

use crate::lang::{self, Lang};
use glam::DVec2;
use mou_pattern::seams::{SeamKind, SeamTable, letters};
use mou_pattern::sheet::{PrintPiece, Sheet, Turn};

use super::band::{self, whole_section};
use super::canvas::Canvas;
use super::collar;
use super::edging::Edging;
use super::facing::{self, FacingEndNote, Room, Side};
use super::text::Font;
use super::zip::{and, at_sizes, by_sizes, for_sizes, groups, sizes_text};
use super::{
    Flow, LETTER_INSET_MM, Nest, PieceInfo, PrintMeta, SEAM_DASH_MM, SEAM_LINE_MM, boxes_meet,
    edge_letter, meets, piece_name, place, reading_angle,
};

/// The laps of a garment at one size.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Laps {
    /// Piece after piece, in the order given to the writer. The facings of those that hold are
    /// pieces after the facings of the borders, before the bags of the pockets.
    pub laps: Vec<LapNote>,
}

impl Laps {
    /// No buttoned centre.
    pub const NONE: Self = Self { laps: Vec::new() };
}

/// The lap of a buttoned centre on a piece.
#[derive(Debug, Clone, PartialEq)]
pub struct LapNote {
    /// The piece given to the writer, and its edge along the centre.
    pub piece: u32,
    pub edge: u32,
    /// The centre back; otherwise the front.
    pub back: bool,
    /// The letter of its facing, after those of the facings of the borders.
    pub label: u32,
    /// From the centre to the edge of the lap, mm.
    pub lap_mm: f64,
    /// The diameter of the buttons, mm.
    pub button_mm: f64,
    /// The edge of the lap, two points in the frame of the piece.
    pub lap_edge: [DVec2; 2],
    /// The buttonholes, from the one near the centre to the edge, and the middles of the buttons,
    /// from the top down, in the frame of the piece.
    pub holes: Vec<[DVec2; 2]>,
    pub buttons: Vec<DVec2>,
    /// The seams that take its upper and its lower end, as in the seam table: the row stops there,
    /// so the two fronts, finished and one over the other, are caught in that seam before
    /// anything else is sewn there. `None` at a border, or where the row goes on across the seam.
    pub caught: [Option<u32>; 2],
    /// Its facing may be cut in one with a part of that of a border: what is done with the other end
    /// of that part, at the first point of the centre edge, then at the last. `Sewn` where there is
    /// no such part.
    pub faced: [FacingEndNote; 2],
    /// Why there is none; `None` if it holds.
    pub refused: Option<LapRefusal>,
}

/// Why a buttoned centre has no lap.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LapRefusal {
    Short,
    Bent,
    Shape,
    /// A zip or a slit is on the same centre.
    Closure,
    /// Beyond the seam where they end the centre is open, or has other buttons.
    Beyond,
}

// --- What the writer needs of them ---------------------------------------------------------------

/// The line of a buttonhole, the bars at its ends and the cross of a button: width and half
/// lengths, mm.
const HOLE_MM: f64 = 0.35;
const BAR_MM: f64 = 1.2;
const CROSS_MM: f64 = 2.5;
/// Where the letter of a lap is tried along its edge, and how far from a buttonhole, mm.
const LETTER_AT: [f64; 7] = [0.5, 0.45, 0.55, 0.4, 0.6, 0.35, 0.65];
const LETTER_APART_MM: f64 = 12.0;
/// Where that of its facing is tried, and how far from the name, mm.
const FACING_LETTER_AT: [f64; 5] = [0.5, 0.35, 0.65, 0.2, 0.8];
const NAME_APART_MM: f64 = 45.0;
/// Steps between buttons that differ less are the same, mm.
const SAME_STEP_MM: f64 = 1.0;

impl LapNote {
    /// The centre it is on: "centre front".
    fn centre(&self, lang: Lang) -> &'static str {
        match (lang, self.back) {
            (Lang::En, false) => "centre front",
            (Lang::En, true) => "centre back",
            (Lang::It, false) => "centro davanti",
            (Lang::It, true) => "centro dietro",
        }
    }

    fn long_mm(&self) -> f64 {
        self.lap_edge[0].distance(self.lap_edge[1])
    }
}

impl Laps {
    /// Those that hold: each has its facing among the pieces.
    pub(super) fn held(&self) -> impl Iterator<Item = &LapNote> {
        self.laps.iter().filter(|l| l.refused.is_none())
    }

    /// The lap of another size that is `lap`.
    fn same(&self, lap: &LapNote) -> Option<&LapNote> {
        self.held()
            .find(|l| (l.piece, l.edge) == (lap.piece, lap.edge))
    }

    fn on(&self, piece: usize) -> impl Iterator<Item = &LapNote> {
        self.held().filter(move |l| l.piece as usize == piece)
    }

    /// Whether edge `edge` of print piece `piece` is buttoned.
    pub(super) fn buttoned(&self, piece: usize, edge: usize) -> bool {
        self.on(piece).any(|l| l.edge as usize == edge)
    }

    /// These with letters after `last`, if one of theirs is not: as those of the facings.
    pub(super) fn with_letters_after(&self, last: Option<u32>) -> Self {
        let mut out = self.clone();
        let Some(last) = last.filter(|&last| self.held().any(|l| l.label <= last)) else {
            return out;
        };
        let held = out.laps.iter_mut().filter(|l| l.refused.is_none());
        for (label, lap) in (last + 1..).zip(held) {
            lap.label = label;
        }
        out
    }
}

/// The laps of every size, from the largest (no size: the one of the print).
pub(super) fn of_sizes<'a>(
    meta: &PrintMeta<'a>,
    nest: Option<&Nest<'a>>,
) -> Vec<(Option<u32>, &'a Laps)> {
    match nest {
        Some(nest) => {
            let sizes = nest.sizes.iter().map(|&s| Some(s));
            sizes.zip(nest.laps.iter().copied()).collect()
        }
        None => vec![(None, meta.laps)],
    }
}

/// The laps of the size that has the most of them: every size has as many pieces.
fn most<'a>(meta: &PrintMeta<'a>, nest: Option<&Nest<'a>>) -> &'a Laps {
    let mut out = meta.laps;
    for (_, of) in of_sizes(meta, nest) {
        if of.held().count() > out.held().count() {
            out = of;
        }
    }
    out
}

/// How many pieces the facings of the laps are.
pub(super) fn part_count(meta: &PrintMeta<'_>, nest: Option<&Nest<'_>>) -> usize {
    most(meta, nest).held().count()
}

/// The lap print piece `i` of `count` is the facing of: after them come the bags of the pockets,
/// the pieces of the fly, those of the collars and the parts of the waistbands.
pub(super) fn part_of<'a>(
    meta: &PrintMeta<'a>,
    nest: Option<&Nest<'a>>,
    i: usize,
    count: usize,
) -> Option<&'a LapNote> {
    let laps = most(meta, nest);
    let after =
        collar::after_flies(meta, nest) + meta.flies.part_count() + meta.pockets.bag_count();
    let k = i.checked_sub(count.checked_sub(after + laps.held().count())?)?;
    laps.held().nth(k)
}

/// What is at an end of a lap.
#[derive(Clone, Copy, PartialEq)]
enum End {
    /// The seam with this letter: the facing is sewn to the next piece of it there.
    Seam(u32),
    /// The seam with this letter, to a piece without a facing there: the two sides, one on the
    /// other, are caught in it.
    Caught(u32),
    /// The border with the facing of this letter, cut in one with that of the lap: at its other end,
    /// at the seam with the second letter if it is known, this is done.
    Faced(u32, Option<u32>, FacingEndNote),
    /// A border with a facing that is not cut in one with it: sewn to it there.
    Beside,
    /// A border with a waistband.
    Band,
    /// The neckline, with a shirt collar.
    Collar,
    /// A free border: the facing is sewn to it.
    Free,
}

/// What the ends of the lap are made of: that at the first point of the centre edge, and the other.
/// `edges`: how many the facing has, four and one for each facing it is cut in one with.
fn ends(
    lap: &LapNote,
    edges: usize,
    pieces: &[PrintPiece<'_>],
    seams: &SeamTable,
    meta: &PrintMeta<'_>,
) -> [End; 2] {
    let count = pieces
        .get(lap.piece as usize)
        .map_or(1, |p| p.piece.edges.len().max(1));
    let join = |edge: usize| {
        let mut all = seams.seams.iter().filter(|s| s.kind == SeamKind::Join);
        let on = all.find(|s| {
            let mut sides = s.sides.iter();
            sides.any(|s| (s.piece, s.edge as usize) == (lap.piece, edge))
        });
        on.map(|s| s.label)
    };
    let faced = |edge: usize| meta.facings.sewn_to(lap.piece, edge);
    // A strip has no edges of its own: a waist is above its centres.
    let top = usize::from(!first_is_top(lap, pieces));
    let strip = strip_over(lap, meta.edging).is_some();
    let mut left = edges.saturating_sub(4);
    [(count - 1, 0), (1, 1)].map(|(by, at)| {
        let mut edge = (lap.edge as usize + by) % count;
        if let Some(letter) = faced(edge) {
            if left == 0 {
                return End::Beside;
            }
            left -= 1;
            for _ in 0..count {
                if faced(edge).is_none() {
                    break;
                }
                edge = (edge + by) % count;
            }
            return End::Faced(letter, join(edge), lap.faced[at]);
        }
        let banded = |b: &band::Band| {
            let mut on = b.edges.iter();
            on.any(|&(p, e)| (p, e as usize) == (lap.piece, edge))
        };
        if let Some(seam) = join(edge) {
            let mut caught = lap.caught.iter().flatten();
            let of = |k: &u32| seams.seams.get(*k as usize).map(|s| s.label);
            if caught.any(|k| of(k) == Some(seam)) {
                End::Caught(seam)
            } else {
                End::Seam(seam)
            }
        } else if meta.bands.bands.iter().any(banded) || strip && at == top {
            End::Band
        } else if meta.collars.sewn_to(lap.piece, edge) {
            End::Collar
        } else {
            End::Free
        }
    })
}

/// Whether the waistband cut as a strip where the centre of `lap` ends goes over it, and opens at
/// another; `None` without one.
fn strip_over(lap: &LapNote, edging: &[Edging]) -> Option<bool> {
    strip_at([lap.piece, lap.edge], edging)
}

fn strip_at(lap: [u32; 2], edging: &[Edging]) -> Option<bool> {
    let own = Some(lap);
    let mut ends = edging.iter().flat_map(|e| (0..).zip(e.laps));
    ends.find(|(_, l)| *l == own).map(|(k, _)| k > 0)
}

fn crossed(lap: &LapNote, count: usize, bands: &band::Bands, edging: &[Edging]) -> bool {
    let bands = bands.bands.iter();
    let bands = bands.map(|b| (b.edges.iter().copied(), b.opens));
    strip_crosses([lap.piece, lap.edge], edging)
        || band_crosses([lap.piece, lap.edge], lap.back, count, bands)
}

/// Whether a waistband goes over the buttoned centre at edge `at` (piece and edge, of `count` of
/// the piece; `back`: the centre back) and opens at another opening: the two sides are caught in
/// its seam one over the other. `bands`: the edges each is sewn to, and where it opens. The same
/// rule for the print and for the list of the app. A waist with only a strip: [`strip_crosses`].
pub fn band_crosses<E: Iterator<Item = (u32, u32)>>(
    at: [u32; 2],
    back: bool,
    count: usize,
    mut bands: impl Iterator<Item = (E, Option<band::BandMeets>)>,
) -> bool {
    let count = count.max(1);
    let beside = [count - 1, 1].map(|by| (at[1] as usize + by) % count);
    let centre = if back {
        band::BandMeets::CentreBack
    } else {
        band::BandMeets::CentreFront
    };
    bands.any(|(mut edges, opens)| {
        opens != Some(centre) && edges.any(|(p, e)| p == at[0] && beside.contains(&(e as usize)))
    })
}

/// [`band_crosses`] for the strip that is the waistband of a waist without a piece for it.
pub fn strip_crosses(at: [u32; 2], edging: &[Edging]) -> bool {
    strip_at(at, edging) == Some(true)
}

/// The step before the waistband that goes over a buttoned centre: one side is laid on the other,
/// as at a seam ([`Faced::overlap_step`]).
pub(super) fn crossed_step(
    pieces: &[PrintPiece<'_>],
    meta: &PrintMeta<'_>,
    nest: Option<&Nest<'_>>,
) -> Option<String> {
    let bands = band::of_sizes(meta, nest);
    let sizes = of_sizes(meta, nest);
    let each = sizes.iter().zip(bands).enumerate();
    let each = each.map(|(k, ((size, laps), (_, bands)))| {
        let (pieces, edging) =
            nest.map_or((pieces, meta.edging), |n| (n.layers[k].pieces, n.edging[k]));
        let over = |l: &&LapNote| {
            let piece = pieces.get(l.piece as usize);
            piece.is_some_and(|p| crossed(l, p.piece.edges.len(), bands, edging))
        };
        let said = laps.held().find(over);
        let said = said.map(|lap| crossed_text(lap.centre(meta.lang), meta.lang));
        (*size, said)
    });
    band::of_some(each, meta.lang)
}

fn crossed_text(centre: &str, lang: Lang) -> String {
    match lang {
        Lang::En => format!(
            "At the {centre} the waistband goes over the buttons and does not open. Before you sew \
             it on, lay the two sides one over the other there, centre on centre: on top the \
             wearer's right, underneath the wearer's left, both with the right side of the fabric \
             facing out. Tack them together inside the seam allowance: then you sew them to the \
             waistband as one piece."
        ),
        Lang::It => format!(
            "Al {centre} il cinturino passa sopra i bottoni e non si apre. Prima di cucirlo \
             sovrapponi l\u{EC} i due lati, centro su centro: sopra il destro di chi indossa il \
             capo, sotto il sinistro, tutti e due con il dritto in fuori. Imbastiscili insieme \
             dentro il margine: poi si cuciono al cinturino come un pezzo solo."
        ),
    }
}

/// Whether the end at the first point of the centre edge is the upper one: y is down.
fn first_is_top(lap: &LapNote, pieces: &[PrintPiece<'_>]) -> bool {
    let line = pieces
        .get(lap.piece as usize)
        .filter(|p| p.piece.edges.len() > lap.edge as usize)
        .map_or(&[][..], |p| p.piece.edge_points(lap.edge as usize));
    match (line.first(), line.last()) {
        (Some(a), Some(b)) => a.y <= b.y,
        _ => true,
    }
}

// --- On the piece --------------------------------------------------------------------------------

/// What the lap of a piece is drawn with, in the plane.
#[derive(Default)]
pub(super) struct Marks {
    /// The seam line round the lap.
    lines: Vec<[DVec2; 2]>,
    holes: Vec<[DVec2; 2]>,
    buttons: Vec<DVec2>,
    words: facing::Marks,
}

impl Marks {
    /// What other marks keep clear of.
    pub(super) fn areas(&self) -> impl Iterator<Item = [DVec2; 2]> + '_ {
        fastening_areas(&self.holes, &self.buttons)
    }
}

/// What buttonholes and buttons cover.
pub(super) fn fastening_areas<'a>(
    holes: &'a [[DVec2; 2]],
    buttons: &'a [DVec2],
) -> impl Iterator<Item = [DVec2; 2]> + 'a {
    let holes = holes.iter().map(|&[a, b]| {
        let pad = DVec2::splat(BAR_MM);
        [a.min(b) - pad, a.max(b) + pad]
    });
    holes.chain(buttons.iter().map(|&p| place::around(p, CROSS_MM)))
}

/// The lines of the laps of print piece `i`, without the words.
pub(super) fn marks_on(
    laps: &Laps,
    i: usize,
    print: &PrintPiece<'_>,
    (at, turn): (DVec2, Turn),
) -> Option<Marks> {
    let mut out = Marks::default();
    for lap in laps.on(i) {
        let to = |p: DVec2| turn.apply(p) + at;
        out.lines
            .extend(outline(lap, print).windows(2).map(|w| [to(w[0]), to(w[1])]));
        out.holes.extend(lap.holes.iter().map(|h| h.map(to)));
        out.buttons.extend(lap.buttons.iter().map(|&b| to(b)));
    }
    (!out.lines.is_empty()).then_some(out)
}

/// The seam line round a lap, from one end of the centre to the other: its ends are those of the
/// piece seen in a mirror on the centre.
fn outline(lap: &LapNote, print: &PrintPiece<'_>) -> Vec<DVec2> {
    let edge = lap.edge as usize;
    if edge >= print.piece.edges.len() {
        return Vec::new();
    }
    let centre = print.piece.edge_points(edge);
    let (Some(&first), Some(&last)) = (centre.first(), centre.last()) else {
        return Vec::new();
    };
    let along = (last - first).normalize_or_zero();
    let mut out = DVec2::new(along.y, -along.x);
    if out.dot(lap.lap_edge[0] - first) < 0.0 {
        out = -out;
    }
    let ring = &print.piece.points[..print.piece.points.len().saturating_sub(1)];
    let from = print.piece.edges[edge].line.start as usize;
    let to = print.piece.edges[edge].line.end.saturating_sub(1) as usize;
    let n = ring.len().max(1);
    let mirrored = |points: &mut dyn Iterator<Item = DVec2>| {
        let mut line: Vec<DVec2> = Vec::new();
        let mut before: Option<(DVec2, f64)> = None;
        for p in points {
            let deep = (first - p).dot(out);
            if let Some((q, was)) = before.filter(|_| deep >= lap.lap_mm) {
                let t = (lap.lap_mm - was) / (deep - was).max(1e-9);
                let end = q.lerp(p, t);
                line.push(end + out * (2.0 * lap.lap_mm));
                break;
            }
            line.push(p + out * (2.0 * deep));
            before = Some((p, deep));
        }
        line
    };
    let mut line = mirrored(&mut (0..n).map(|k| ring[(from + n - k) % n]));
    let mut other = mirrored(&mut (0..n).map(|k| ring[(to + k) % n]));
    other.reverse();
    line.append(&mut other);
    line
}

/// The letters of the laps on print piece `i`: beside the edge of the lap, off the buttonholes;
/// and, if it is the facing `part` of one, on the edges it is sewn along. As
/// `super::seam_letters`.
pub(super) fn letters_on(
    meta: &PrintMeta<'_>,
    i: usize,
    part: Option<&LapNote>,
    pieces: &[PrintPiece<'_>],
    seams: &SeamTable,
    (at, turn): (DVec2, Turn),
) -> Vec<(DVec2, f64, String)> {
    let mut out = Vec::new();
    for lap in meta.laps.on(i) {
        let Some(line) = lap_side(lap, pieces[i], (at, turn)) else {
            continue;
        };
        let holes: Vec<DVec2> = (lap.holes.iter()).map(|h| turn.apply(h[1]) + at).collect();
        let spots = LETTER_AT.iter().filter_map(|t| {
            let [p, along, into] = line.at(line.len * t)?;
            Some((p + into * LETTER_INSET_MM, along))
        });
        let spots: Vec<(DVec2, DVec2)> = spots.collect();
        let clear = |p: DVec2| holes.iter().all(|h| h.distance(p) > LETTER_APART_MM);
        let spot = spots.iter().find(|(p, _)| clear(*p)).or(spots.first());
        out.extend(spot.map(|&(p, along)| {
            let angle = reading_angle(along, turn);
            (p, angle, letters(lap.label).to_string())
        }));
    }
    if let Some(lap) = part {
        let own = pieces[i].piece;
        // The facing is narrow: beside its name there is no room for the letter.
        let name = turn.apply(own.label_at) + at;
        if let Some(line) = Side::on(own, 0, (at, turn)) {
            let spots = FACING_LETTER_AT.iter().filter_map(|t| {
                let [p, along, into] = line.at(line.len * t)?;
                Some((p + into * LETTER_INSET_MM, along))
            });
            let spots: Vec<(DVec2, DVec2)> = spots.collect();
            let clear = |p: DVec2| name.distance(p) > NAME_APART_MM;
            let spot = spots.iter().find(|(p, _)| clear(*p)).or(spots.first());
            out.extend(spot.map(|&(p, along)| {
                let angle = reading_angle(along, turn);
                (p, angle, letters(lap.label).to_string())
            }));
        }
        let edges = own.edges.len();
        let ends = ends(lap, edges, pieces, seams, meta);
        for (end, edge) in ends.into_iter().zip([edges.saturating_sub(1), 1]) {
            if let End::Faced(letter, ..) = end {
                out.extend(edge_letter(own, edge, letter, (at, turn)));
            }
        }
    }
    out
}

/// The edge of a lap in the plane.
fn lap_side(lap: &LapNote, print: PrintPiece<'_>, (at, turn): (DVec2, Turn)) -> Option<Side> {
    if lap.edge as usize >= print.piece.edges.len() {
        return None;
    }
    let centre = *print.piece.edge_points(lap.edge as usize).first()?;
    let to = |p: DVec2| turn.apply(p) + at;
    Side::towards(lap.lap_edge.map(to).to_vec(), to(centre))
}

/// Writes how wide a lap is, and what is done with the ends of its facing.
pub(super) fn dress(
    infos: &mut [PieceInfo],
    pieces: &[PrintPiece<'_>],
    seams: &SeamTable,
    sheet: &Sheet,
    meta: &PrintMeta<'_>,
    nest: Option<&Nest<'_>>,
) {
    let sizes = of_sizes(meta, nest);
    for (i, info) in infos.iter_mut().enumerate() {
        for lap in meta.laps.on(i) {
            let Some(line) = lap_side(lap, pieces[i], (info.at, info.turn)) else {
                continue;
            };
            let strip = outline(lap, &pieces[i]);
            let ring: Vec<DVec2> = (strip.iter().chain(strip.first()))
                .map(|&p| info.turn.apply(p) + info.at)
                .collect();
            let mut room = Room::new(&pieces[i], info, i, sheet, nest).within(ring);
            for (said, at) in lap_words(lap.lap_mm, meta.lang)
                .into_iter()
                .zip([0.35, 0.7])
            {
                room.say(&[said], &line, line.len * at, 3.0, meta.lang);
            }
            if let Some(marks) = &mut info.lap {
                marks.words.add(room.marks);
            }
        }
        let Some(lap) = part_of(meta, nest, i, pieces.len()) else {
            continue;
        };
        let piece = pieces[i].piece;
        let n = piece.edges.len();
        if n < 4 {
            continue;
        }
        let mut room = Room::new(&pieces[i], info, i, sheet, nest);
        let first_top = first_is_top(lap, pieces);
        // The end of the facing, and the edge where one cut in one with it is sewn to the next.
        let edges = [(n - 1, n - 2, first_top), (1, 2, !first_top)];
        let ends = ends(lap, n, pieces, seams, meta);
        for (at, (end, (edge, far, top))) in ends.into_iter().zip(edges).enumerate() {
            if let End::Faced(_, seam, note) = end {
                let notes: Vec<_> = (sizes.iter())
                    .filter_map(|(size, of)| Some((*size, of.same(lap)?.faced[at])))
                    .collect();
                let open = facing::open_side(meta, nest, seams, seam);
                facing::say_end(
                    &mut room,
                    &pieces[i],
                    (far, info),
                    note,
                    &notes,
                    (seam, open),
                    meta.lang,
                );
                continue;
            }
            let Some(said) = end_text(end, top, meta.lang) else {
                continue;
            };
            if let Some(line) = Side::new(piece, edge, info) {
                room.say(&[said], &line, line.len / 2.0, 3.5, meta.lang);
            }
        }
        info.facing = Some(room.marks);
    }
}

/// What is written along the edge of a lap: how wide it is, and which side has what.
fn lap_words(lap_mm: f64, lang: Lang) -> [String; 2] {
    let wide = lang::cm(lap_mm, lang);
    match lang {
        Lang::En => [
            format!("overlap {wide}"),
            "buttonholes on the wearer's right, buttons on the left".to_owned(),
        ],
        Lang::It => [
            format!("sormonta {wide}"),
            "asole a destra di chi indossa, bottoni a sinistra".to_owned(),
        ],
    }
}

/// What is written at an end of the facing of a lap, the upper one if `top`; `None` where it is
/// that of the facing it is cut in one with. The steps quote "join" and "caught".
fn end_text(end: End, top: bool, lang: Lang) -> Option<String> {
    let said = match (lang, end) {
        (Lang::En | Lang::It, End::Seam(seam)) => return Some(facing::join_text(Some(seam), lang)),
        (Lang::En | Lang::It, End::Faced(..)) => return None,
        (Lang::En, End::Caught(seam)) => return Some(format!("caught in seam {}", letters(seam))),
        (Lang::En, End::Beside) => "join to the other facing",
        (Lang::En, End::Band) => "sew to the edge, under the waistband",
        (Lang::En, End::Collar) => "caught in the collar",
        (Lang::En, End::Free) if top => "sew to the edge of the garment",
        (Lang::En, End::Free) => "sew along the hem line",
        (Lang::It, End::Caught(seam)) => {
            return Some(format!("si prende nella cucitura {}", letters(seam)));
        }
        (Lang::It, End::Beside) => "unisci all'altra paramontura",
        (Lang::It, End::Band) => "ferma al bordo, sotto il cinturino",
        (Lang::It, End::Collar) => "si prende nel colletto",
        (Lang::It, End::Free) if top => "cuci al bordo del capo",
        (Lang::It, End::Free) => "cuci sulla linea dell'orlo",
    };
    Some(said.to_owned())
}

pub(super) fn draw(c: &mut Canvas, marks: &Marks, here: [DVec2; 2]) {
    let on = |a: DVec2, b: DVec2| a.is_finite() && b.is_finite() && meets(a, b, here[0], here[1]);
    c.width_mm(SEAM_LINE_MM);
    c.dash_mm(Some(SEAM_DASH_MM));
    for &[a, b] in &marks.lines {
        if on(a, b) {
            c.line(a, b);
        }
    }
    c.dash_mm(None);
    draw_fastenings(c, &marks.holes, &marks.buttons, here);
    facing::draw(c, &marks.words, here);
}

/// Draws buttonholes, a bar at each end, and the crosses of the buttons.
pub(super) fn draw_fastenings(
    c: &mut Canvas,
    holes: &[[DVec2; 2]],
    buttons: &[DVec2],
    here: [DVec2; 2],
) {
    let on = |a: DVec2, b: DVec2| a.is_finite() && b.is_finite() && meets(a, b, here[0], here[1]);
    c.width_mm(HOLE_MM);
    for &[a, b] in holes {
        if !on(a, b) {
            continue;
        }
        c.line(a, b);
        let bar = (b - a).normalize_or_zero().perp() * BAR_MM;
        c.line(a - bar, a + bar);
        c.line(b - bar, b + bar);
    }
    for &p in buttons {
        if boxes_meet(place::around(p, CROSS_MM), here) {
            let (a, b) = (DVec2::splat(CROSS_MM), DVec2::new(CROSS_MM, -CROSS_MM));
            c.line(p - a, p + a);
            c.line(p - b, p + b);
        }
    }
}

// --- The cover -----------------------------------------------------------------------------------

/// Whether the buttons of the cuffs are counted with those of the front, which are as wide, at
/// every size.
pub(super) fn counts_cuffs(meta: &PrintMeta<'_>, nest: Option<&Nest<'_>>) -> bool {
    let sizes = of_sizes(meta, nest);
    sizes.iter().all(|(_, laps)| {
        let mut front = laps.held().filter(|l| !l.back);
        front
            .next()
            .is_some_and(|l| (l.button_mm - super::cuff::BUTTON_MM).abs() < 0.5)
    })
}

/// The same for the button of the collar, which is smaller than large ones.
pub(super) fn counts_collars(meta: &PrintMeta<'_>, nest: Option<&Nest<'_>>) -> bool {
    let fronts = of_sizes(meta, nest);
    let collars = collar::of_sizes(meta, nest);
    fronts.iter().zip(&collars).all(|((_, laps), (_, of))| {
        let front = laps.held().find(|l| !l.back).map(|l| l.button_mm);
        let mut own = of.held().filter_map(|c| c.button_mm);
        own.all(|mm| front.is_some_and(|front| (front - mm).abs() < 0.5))
    })
}

/// How many buttons like those of the front the collar and the cuffs of size `k` have.
fn others(meta: &PrintMeta<'_>, nest: Option<&Nest<'_>>, k: usize) -> [usize; 2] {
    let collars = collar::of_sizes(meta, nest);
    let collars = collars.get(k).filter(|_| counts_collars(meta, nest));
    let collars = collars.map_or(0, |(_, of)| of.buttons());
    let cuffs = band::of_sizes(meta, nest);
    let cuffs = cuffs.get(k).filter(|_| counts_cuffs(meta, nest));
    [collars, cuffs.map_or(0, |(_, of)| of.cuff_buttons())]
}

/// "8 buttons, 12 mm across": those of a centre at one size, with those of the collar and of the
/// cuffs.
fn count_text(laps: &[&LapNote], [collar, cuffs]: [usize; 2], lang: Lang) -> String {
    let count: usize = laps.iter().map(|l| l.buttons.len()).sum();
    let wide = laps.first().map_or(0.0, |l| l.button_mm).round();
    if collar + cuffs > 0 {
        let all = count + collar + cuffs;
        let mut each = match lang {
            Lang::En => vec![format!("{count} on the centre front")],
            Lang::It => vec![format!("{count} sul centro davanti")],
        };
        if collar > 0 {
            each.push(match lang {
                Lang::En => format!("{collar} on the collar"),
                Lang::It => format!("{collar} sul colletto"),
            });
        }
        if cuffs > 0 {
            each.push(match lang {
                Lang::En => format!("{cuffs} on the cuffs"),
                Lang::It => format!("{cuffs} sui polsini"),
            });
        }
        let each = and(&each, lang);
        return match lang {
            Lang::En => format!("You need {all} buttons, {wide} mm across: {each}."),
            Lang::It => format!("Ti servono {all} bottoni da {wide} mm: {each}."),
        };
    }
    match lang {
        Lang::En => format!("You need {count} buttons, {wide} mm across."),
        Lang::It => format!("Ti servono {count} bottoni da {wide} mm."),
    }
}

/// Where the buttons of a centre are at one size, and from what.
struct Row {
    /// Along the centre from its upper end, over the seams that cross it, from the top down, mm.
    at_mm: Vec<f64>,
    /// What the upper end is sewn to.
    top: End,
}

/// The row of `laps`, one below the other; `None` if they are not one row.
fn row(
    laps: &[&LapNote],
    pieces: &[PrintPiece<'_>],
    seams: &SeamTable,
    meta: &PrintMeta<'_>,
) -> Option<Row> {
    // The upper end of each and the lower one.
    let each = laps.iter().map(|lap| {
        let [first, other] = ends(lap, 4, pieces, seams, meta);
        if first_is_top(lap, pieces) {
            (*lap, first, other)
        } else {
            (*lap, other, first)
        }
    });
    let mut left: Vec<(&LapNote, End, End)> = each.collect();
    let seam = |end: End| matches!(end, End::Seam(_));
    let below = |left: &[(&LapNote, End, End)], end: End| {
        left.iter().position(|(_, top, _)| seam(end) && *top == end)
    };
    let highest = left
        .iter()
        .position(|(_, top, _)| !seam(*top) || left.iter().all(|(.., bottom)| bottom != top))?;
    let mut next = Some(highest);
    let mut out = Row {
        at_mm: Vec::new(),
        top: left[highest].1,
    };
    let mut above = 0.0;
    while let Some(k) = next {
        let (lap, _, bottom) = left.remove(k);
        let print = pieces.get(lap.piece as usize)?;
        let edge = lap.edge as usize;
        let centre = (edge < print.piece.edges.len()).then(|| print.piece.edge_points(edge))?;
        let (a, b) = (centre.first()?, centre.last()?);
        let top = if a.y <= b.y { a } else { b };
        let mine = lap.buttons.iter().map(|p| above + top.distance(*p));
        out.at_mm.extend(mine);
        above += a.distance(*b);
        next = below(&left, bottom);
    }
    left.is_empty().then_some(out)
}

/// "8.4 cm", or for each group of sizes "8.3 cm in size IT 48; 8.4 cm in sizes IT 50 and 52".
fn alike(all: &[(Option<u32>, f64)], lang: Lang) -> String {
    let groups = groups(all.iter().map(|(size, mm)| (*size, lang::cm(*mm, lang))));
    if let [(_, said)] = &groups[..] {
        return said.clone();
    }
    let each = groups.iter().map(|(sizes, said)| {
        let on: Vec<String> = sizes.iter().map(u32::to_string).collect();
        match lang {
            Lang::En => format!("{said} {}", at_sizes(sizes, lang)),
            Lang::It => {
                let the = lang::pick(on.len(), "la", "le");
                format!("{said} per {the} {}", and(&on, lang))
            }
        }
    });
    let each: Vec<String> = each.collect();
    each.join("; ")
}

/// Where the buttons go at every size, along the centre: at equal steps, or one by one; then every
/// size that differs is on a line of its own.
fn places_text(rows: &[(Option<u32>, Row)], lang: Lang) -> Vec<String> {
    let from = from_text(rows.first().map(|(_, row)| row.top), lang);
    let steps = rows.iter().map(|(size, row)| {
        let first = *row.at_mm.first()?;
        let steps = || row.at_mm.windows(2).map(|w| w[1] - w[0]);
        #[allow(clippy::cast_precision_loss)]
        let mean = steps().sum::<f64>() / steps().count().max(1) as f64;
        let same = steps().all(|s| (s - mean).abs() < SAME_STEP_MM);
        same.then_some(((*size, first), (*size, mean)))
    });
    if let Some(steps) = steps.collect::<Option<Vec<_>>>() {
        let (first, step): (Vec<_>, Vec<_>) = steps.into_iter().unzip();
        let (first, step) = (alike(&first, lang), alike(&step, lang));
        return vec![match lang {
            Lang::En => format!(
                "Measure {from}, along the centre line, on the sewn garment. The first button is at \
                 {first}. Below it there is one every {step}."
            ),
            Lang::It => format!(
                "Il primo va a {first} {from}, misurati sulla linea del centro a capo cucito, e \
                 sotto di lui ce n'\u{E8} uno ogni {step}."
            ),
        }];
    }
    let each = rows.iter().map(|(size, row)| {
        let at = row
            .at_mm
            .iter()
            .map(|mm| lang::cm(*mm, lang).replace(" cm", ""));
        let at: Vec<String> = at.collect();
        let said = match lang {
            Lang::En => format!("The buttons go at {} cm.", and(&at, lang)),
            // The commas are those of the decimals.
            Lang::It => format!("I bottoni vanno a {} cm.", at.join("; ")),
        };
        (*size, said)
    });
    let head = match lang {
        Lang::En => format!("Measure {from}, along the centre line, on the sewn garment."),
        Lang::It => format!("Misura {from}, sulla linea del centro, a capo cucito."),
    };
    let groups = groups(each);
    if let [(_, said)] = groups.as_slice() {
        return vec![format!("{head} {said}")];
    }
    let each = groups.iter();
    let each = each.map(|(sizes, said)| for_sizes(sizes, said, lang));
    std::iter::once(head).chain(each).collect()
}

/// Where the row of buttons is measured from, `top` being what its upper end is sewn to: "from
/// seam A".
fn from_text(top: Option<End>, lang: Lang) -> String {
    match (lang, top) {
        (Lang::En, Some(End::Band)) => "from the seam of the waistband".to_owned(),
        (Lang::En, Some(End::Collar)) => "from the seam of the collar".to_owned(),
        (Lang::En, Some(End::Seam(seam) | End::Caught(seam))) => {
            format!("from seam {}", letters(seam))
        }
        (Lang::En, Some(End::Faced(..) | End::Beside | End::Free) | None) => {
            "from the finished edge at the top".to_owned()
        }
        (Lang::It, Some(End::Band)) => "dalla cucitura del cinturino".to_owned(),
        (Lang::It, Some(End::Collar)) => "dalla cucitura del colletto".to_owned(),
        (Lang::It, Some(End::Seam(seam) | End::Caught(seam))) => {
            format!("dalla cucitura {}", letters(seam))
        }
        (Lang::It, Some(End::Faced(..) | End::Beside | End::Free) | None) => {
            "dal bordo finito in alto".to_owned()
        }
    }
}

/// Why there are no buttons; `at`: the sizes they are missing at, if at some only.
fn refusal_text(lap: &LapNote, why: LapRefusal, at: Option<&str>, lang: Lang) -> String {
    let why = match (lang, why) {
        (Lang::En, LapRefusal::Short) => {
            "The centre is too short there for two buttons: lengthen the garment or use smaller \
             buttons."
        }
        (Lang::En, LapRefusal::Bent) => {
            "The centre is not straight there, and the two sides do not lie well one over the other: \
             put a zip there."
        }
        (Lang::En, LapRefusal::Shape) => {
            "There is no room for the overlap near the centre: move the dart or the line that is \
             there away from the centre."
        }
        (Lang::En, LapRefusal::Closure) => {
            "That centre already has a zip or a slit: keep one of the two."
        }
        (Lang::En, LapRefusal::Beyond) => {
            "Beyond the seam where they end, the centre is open or has buttons of another size: put \
             the same buttons there too, or sew it, or put it on the fold."
        }
        (Lang::It, LapRefusal::Short) => {
            "L\u{EC} il centro \u{E8} troppo corto per due bottoni: allunga il capo o usa bottoni \
             pi\u{F9} piccoli."
        }
        (Lang::It, LapRefusal::Bent) => {
            "L\u{EC} il centro non \u{E8} dritto, e i due lati non si sovrappongono bene: mettici \
             una cerniera."
        }
        (Lang::It, LapRefusal::Shape) => {
            "Vicino al centro non c'\u{E8} posto per la sormonta: allontana dal centro la pince o la \
             linea che c'\u{E8} l\u{EC}."
        }
        (Lang::It, LapRefusal::Closure) => {
            "Su quel centro c'\u{E8} gi\u{E0} una cerniera o uno spacco: tieni uno dei due."
        }
        (Lang::It, LapRefusal::Beyond) => {
            "Oltre la cucitura dove finiscono il centro \u{E8} aperto, o ha bottoni di un'altra \
             misura: metti gli stessi bottoni anche l\u{EC}, oppure cucilo o mettilo sulla piega."
        }
    };
    let at = at.map_or_else(String::new, |at| format!("{at} "));
    let centre = lap.centre(lang);
    match lang {
        Lang::En => {
            format!("Warning: {at}the buttons you asked for at the {centre} are missing. {why}")
        }
        Lang::It => {
            format!("Attenzione: {at}mancano i bottoni che hai chiesto al {centre}. {why}")
        }
    }
}

fn refusals(sizes: &[(Option<u32>, &Laps)], lang: Lang) -> Vec<String> {
    let mut said: Vec<(bool, LapRefusal)> = Vec::new();
    let mut out = Vec::new();
    for lap in sizes.iter().flat_map(|(_, of)| &of.laps) {
        let Some(why) = lap.refused else { continue };
        if said.contains(&(lap.back, why)) {
            continue;
        }
        said.push((lap.back, why));
        let same = |of: &Laps| {
            let mut all = of.laps.iter();
            all.any(|l| l.back == lap.back && l.refused == Some(why))
        };
        let on = sizes.iter().filter(|(_, of)| same(of));
        let mut on: Vec<u32> = on.filter_map(|(size, _)| *size).collect();
        on.sort_unstable();
        let at = (on.len() < sizes.len() && !on.is_empty()).then(|| at_sizes(&on, lang));
        out.push(refusal_text(lap, why, at.as_deref(), lang));
    }
    out
}

/// What the cover says of the buttons: regular text, and what to mind.
fn sentences(
    pieces: &[PrintPiece<'_>],
    seams: &SeamTable,
    meta: &PrintMeta<'_>,
    nest: Option<&Nest<'_>>,
) -> Vec<(Font, String)> {
    let sizes = of_sizes(meta, nest);
    let mut said: Vec<String> = Vec::new();
    // Every size says where its own go.
    let mut placed = true;
    let layer = |k: usize| nest.map_or(pieces, |n| n.layers[k].pieces);
    for back in [false, true] {
        let of = |laps: &'_ Laps| laps.held().any(|l| l.back == back);
        let Some((_, first)) = sizes.iter().find(|(_, laps)| of(laps)) else {
            continue;
        };
        let Some(lap) = first.held().find(|l| l.back == back) else {
            continue;
        };
        said.push(closes_text(lap, meta.lang));
        let each = sizes.iter().enumerate().map(|(k, (size, laps))| {
            let on: Vec<&LapNote> = laps.held().filter(|l| l.back == back).collect();
            (k, *size, on)
        });
        let each: Vec<_> = each.filter(|(.., on)| !on.is_empty()).collect();
        let more = |k: usize| if back { [0, 0] } else { others(meta, nest, k) };
        said.push(by_sizes(
            each.iter()
                .map(|(k, size, on)| (*size, count_text(on, more(*k), meta.lang))),
            meta.lang,
        ));
        let rows = each.iter().map(|(k, size, on)| {
            let row = row(on, layer(*k), seams, meta)?;
            Some((*size, row))
        });
        if let Some(rows) = rows.collect::<Option<Vec<_>>>() {
            said.extend(places_text(&rows, meta.lang));
        } else {
            placed = false;
        }
    }
    if !said.is_empty() {
        said.push(sides_text(meta.lang).to_owned());
        if let Some((Some(size), _)) = sizes.first().filter(|_| sizes.len() > 1) {
            let drawn = meta.laps.held().next().map(|_| *size);
            // Said by the cutting line: a piece on a fold lies on the fold, not on this centre.
            let wide = most(meta, nest).held().next().map_or(0.0, |l| l.lap_mm);
            let from_cut = wide + mou_pattern::lap::LAP_MARGIN_MM;
            said.push(other_sizes_text(drawn, placed, from_cut, meta.lang));
        }
        said.extend(facing_text(pieces, seams, meta, nest));
    }
    let said = said.into_iter().map(|said| (Font::Regular, said));
    said.chain(
        refusals(&sizes, meta.lang)
            .into_iter()
            .map(|said| (Font::Bold, said)),
    )
    .collect()
}

/// Where the garment closes, and what the overlap is.
fn closes_text(lap: &LapNote, lang: Lang) -> String {
    let (centre, wide) = (lap.centre(lang), lang::cm(lap.lap_mm, lang));
    match lang {
        Lang::En => format!(
            "The garment closes at the {centre} with buttons. Each half goes {wide} past the centre \
             line: this is the overlap, where the two sides lie one over the other."
        ),
        Lang::It => format!(
            "Il capo si chiude al {centre} con i bottoni. Ogni met\u{E0} va oltre la linea del \
             centro di {wide}: \u{E8} la sormonta, dove i due lati si sovrappongono."
        ),
    }
}

/// Which side has the buttonholes, and how they are drawn.
fn sides_text(lang: Lang) -> &'static str {
    match lang {
        Lang::En => {
            "The buttonholes go on the wearer's right, the buttons on the wearer's left. The pattern \
             piece is the same for both sides and has both marked on it: the line with a small bar \
             at each end is the buttonhole, the cross is the button."
        }
        Lang::It => {
            "Le asole vanno sul lato destro di chi indossa il capo, i bottoni sul sinistro. Il pezzo \
             \u{E8} lo stesso per i due lati e li porta segnati tutti e due: la riga con due \
             stanghette \u{E8} l'asola, la croce \u{E8} il bottone."
        }
    }
}

/// Of a print of many sizes: the size the buttons are drawn for, and how to mark them at the
/// others. `placed`: the cover says where they go at every size; `from_cut`: how far the centre is
/// from the cut edge, mm.
fn other_sizes_text(drawn: Option<u32>, placed: bool, from_cut: f64, lang: Lang) -> String {
    let drawn = drawn.map_or_else(String::new, |size| {
        let size = sizes_text(&[size], lang);
        match lang {
            Lang::En => format!("The buttonholes and the buttons are drawn for {size}. "),
            Lang::It => format!("Asole e bottoni sono disegnati per la {size}. "),
        }
    });
    let others = match (lang, placed) {
        (Lang::En, true) => {
            "In the other sizes, mark them with the measurements given above, along the centre line."
        }
        (Lang::En, false) => {
            "In the other sizes, mark the first and the last at the same distance from the edges, and \
             the others evenly between them, as many as it says for your size."
        }
        (Lang::It, true) => {
            "Alle altre taglie segnali con le misure scritte qui sopra, lungo la linea del centro."
        }
        (Lang::It, false) => {
            "Alle altre taglie segna il primo e l'ultimo alla stessa distanza dai bordi, e gli altri \
             a distanza uguale, tanti quanti dice la tua taglia."
        }
    };
    let from_cut = lang::cm(from_cut, lang);
    match lang {
        Lang::En => format!(
            "{drawn}{others} In every size the centre line is {from_cut} from the cut edge of the \
             overlap."
        ),
        Lang::It => format!(
            "{drawn}{others} A ogni taglia la linea del centro \u{E8} a {from_cut} dal bordo tagliato \
             della sormonta."
        ),
    }
}

/// What the cover says of the facings of the laps.
fn facing_text(
    pieces: &[PrintPiece<'_>],
    seams: &SeamTable,
    meta: &PrintMeta<'_>,
    nest: Option<&Nest<'_>>,
) -> Vec<String> {
    let faced = Faced::new(pieces, seams, meta, nest);
    vec![faced.what_text(meta.lang)]
}

/// The section of the cover on the buttons, as that of the facings; nothing without any.
#[allow(clippy::too_many_arguments)]
pub(super) fn section(
    c: &mut Canvas,
    pieces: &[PrintPiece<'_>],
    seams: &SeamTable,
    meta: &PrintMeta<'_>,
    nest: Option<&Nest<'_>>,
    flow: &mut Flow,
    x: f64,
    after_mm: f64,
) {
    let said = sentences(pieces, seams, meta, nest);
    let title = match meta.lang {
        Lang::En => "Buttons",
        Lang::It => "Bottoni",
    };
    whole_section(c, title, &said, flow, x, after_mm);
}

/// The lines of the laps in the list of the seams: letter and text.
pub(super) fn seam_lines(
    meta: &PrintMeta<'_>,
    nest: Option<&Nest<'_>>,
    names: &[String],
) -> Vec<(u32, String)> {
    let line = |lap: &LapNote| {
        let long = lang::mm(lap.long_mm(), meta.lang);
        let name = piece_name(names, lap.piece);
        let said = match meta.lang {
            Lang::En => format!("Button facing with {name}: {long} mm"),
            Lang::It => format!("Paramontura dei bottoni con {name}: {long} mm"),
        };
        (lap.label, said)
    };
    most(meta, nest).held().map(line).collect()
}

/// What the steps that sew the facings on know of those of the laps.
pub(super) struct Faced {
    pub letters: Vec<String>,
    /// Of those cut in one with the facing of a border, the letter and that of the other.
    glued: Vec<(String, u32)>,
    /// What is at the ends, and whether it is the upper one.
    ends: Vec<(End, bool)>,
}

impl Faced {
    /// Without any.
    pub(super) const NONE: Self = Self {
        letters: Vec::new(),
        glued: Vec::new(),
        ends: Vec::new(),
    };

    /// Whether a part of the facing with letter `border` is cut in one with one of these.
    pub(super) fn holds(&self, border: u32) -> bool {
        self.glued.iter().any(|(_, of)| *of == border)
    }

    pub(super) fn new(
        pieces: &[PrintPiece<'_>],
        seams: &SeamTable,
        meta: &PrintMeta<'_>,
        nest: Option<&Nest<'_>>,
    ) -> Self {
        let mut out = Self {
            letters: Vec::new(),
            glued: Vec::new(),
            ends: Vec::new(),
        };
        for (i, piece) in pieces.iter().enumerate() {
            let Some(lap) = part_of(meta, nest, i, pieces.len()) else {
                continue;
            };
            let own = letters(lap.label).to_string();
            let top = first_is_top(lap, pieces);
            let ends = ends(lap, piece.piece.edges.len(), pieces, seams, meta);
            out.glued.extend(ends.iter().filter_map(|end| match end {
                End::Faced(border, ..) => Some((own.clone(), *border)),
                _ => None,
            }));
            out.letters.push(own);
            out.ends.extend(ends.into_iter().zip([top, !top]));
        }
        out
    }

    /// What the facings of the buttons are, and which are in one piece with that of a border.
    fn what_text(&self, lang: Lang) -> String {
        let own = and(&self.letters, lang);
        let one = self.letters.len() == 1;
        let what = match lang {
            Lang::En if one => format!(
                "Letter {own}: the button facing. You sew it to the edge and turn it to the inside: \
                 it makes the edge firm where the buttonholes and the buttons are."
            ),
            Lang::En => format!(
                "Letters {own}: the button facings. You sew them to the edge and turn them to the \
                 inside: they make the edge firm where the buttonholes and the buttons are."
            ),
            Lang::It if one => format!(
                "Lettera {own}: la paramontura dei bottoni. Si cuce sul bordo e si rivolta \
                 all'interno: d\u{E0} forza ad asole e bottoni."
            ),
            Lang::It => format!(
                "Lettere {own}: le paramonture dei bottoni. Si cuciono sul bordo e si rivoltano \
                 all'interno: danno forza ad asole e bottoni."
            ),
        };
        let glued = self.glued.iter().map(|(own, border)| {
            let border = letters(*border);
            match lang {
                Lang::En => format!(" Facing {own} is in one piece with facing {border}."),
                Lang::It => {
                    format!(" Quella {own} \u{E8} in un pezzo solo con la paramontura {border}.")
                }
            }
        });
        what + &glued.collect::<String>()
    }

    /// One has an end sewn to another facing.
    pub(super) fn joined(&self) -> bool {
        let mut ends = self.ends.iter();
        ends.any(|(end, _)| match end {
            End::Seam(_) | End::Beside => true,
            End::Faced(_, _, note) => note.sewn(),
            End::Caught(_) | End::Band | End::Collar | End::Free => false,
        })
    }

    /// The other end of the facing of a border, cut in one with one of these, is as `is` says.
    pub(super) fn far(&self, is: fn(FacingEndNote) -> bool) -> bool {
        let mut ends = self.ends.iter();
        ends.any(|(end, _)| matches!(end, End::Faced(_, _, note) if is(*note)))
    }

    /// One is cut in one with the facing of a border: the two edges meet in a corner.
    pub(super) fn corner(&self) -> bool {
        let mut ends = self.ends.iter();
        ends.any(|(end, _)| matches!(end, End::Faced(..)))
    }

    /// The letters of the seams an end is caught in: they are sewn after the facings.
    pub(super) fn caught(&self) -> Vec<u32> {
        let mut out: Vec<u32> = (self.ends.iter())
            .filter_map(|(end, _)| match end {
                End::Caught(seam) => Some(*seam),
                _ => None,
            })
            .collect();
        out.sort_unstable();
        out.dedup();
        out
    }

    /// The step before those seams: one side is laid on the other, as it is worn.
    pub(super) fn overlap_step(&self, lang: Lang) -> Option<String> {
        let caught = self.caught();
        if caught.is_empty() {
            return None;
        }
        let on: Vec<String> = caught.iter().map(|&s| letters(s).to_string()).collect();
        let all = and(&on, lang);
        Some(match lang {
            Lang::En => {
                let head = lang::pick(on.len(), "seam", "seams");
                format!(
                    "Where it says \u{201C}caught\u{201D}, lay the two sides with the buttons one over \
                     the other, centre on centre: on top the wearer's right, underneath the wearer's \
                     left, both with the right side of the fabric facing out. Tack them together \
                     inside the seam allowance: then you sew them as one piece in {head} {all}."
                )
            }
            Lang::It => {
                let head = lang::pick(on.len(), "nella cucitura", "nelle cuciture");
                format!(
                    "Dove c'\u{E8} scritto \u{AB}si prende\u{BB} sovrapponi i due lati con i bottoni, \
                     centro su centro: sopra il destro di chi indossa il capo, sotto il sinistro, \
                     tutti e due con il dritto in fuori. Imbastiscili insieme dentro il margine: poi \
                     si cuciono come un pezzo solo {head} {all}."
                )
            }
        })
    }

    /// One ends at a border with a waistband.
    pub(super) fn banded(&self) -> bool {
        self.ends.iter().any(|(end, _)| *end == End::Band)
    }

    /// One ends at a neckline with a shirt collar.
    pub(super) fn collared(&self) -> bool {
        self.ends.iter().any(|(end, _)| *end == End::Collar)
    }

    /// One is sewn to a free border: above, or else to the hem.
    pub(super) fn free(&self, above: bool) -> bool {
        self.ends.contains(&(End::Free, above))
    }
}

/// The last steps of all, after the hem: the buttonholes, then the buttons through them.
pub(super) fn steps(meta: &PrintMeta<'_>, nest: Option<&Nest<'_>>) -> Vec<String> {
    // Each centre once, and how wide its buttons are.
    let mut centres: Vec<(&'static str, f64)> = Vec::new();
    for lap in most(meta, nest).held() {
        let centre = lap.centre(meta.lang);
        if centres.iter().all(|(said, _)| *said != centre) {
            centres.push((centre, lap.button_mm));
        }
    }
    if centres.is_empty() {
        return Vec::new();
    }
    let strips = nest.map_or(vec![meta.edging], |n| n.edging.to_vec());
    let banded = band::lapped(&band::of_sizes(meta, nest))
        || strips.iter().copied().flatten().any(|e| e.lap_mm > 0.0);
    let collared = collar::of_sizes(meta, nest);
    let [hole, button] = match meta.lang {
        _ if collared.iter().all(|(_, of)| of.buttons() == 0) => ["", ""],
        Lang::En => [
            " Make one on the stand of the collar too, on the same side, where it is drawn: it runs \
             along the stand, halfway up.",
            " Sew on the one of the collar in the same way.",
        ],
        Lang::It => [
            " Fanne una anche sul listino del colletto, dallo stesso lato, dove \u{E8} disegnata: va \
             nel verso del listino, a met\u{E0} altezza.",
            " Allo stesso modo cuci quello del colletto.",
        ],
    };
    vec![
        buttonholes_text(&centres, nest.is_some(), banded, meta.lang) + hole,
        buttons_text(&centres, banded, meta.lang) + button,
    ]
}

/// How the buttonholes are made on `centres`, each with how wide its buttons are, mm.
fn buttonholes_text(centres: &[(&str, f64)], nested: bool, banded: bool, lang: Lang) -> String {
    let long = |mm: f64| {
        let mm = (mm + 3.0).round();
        match lang {
            Lang::En => format!("{mm} mm long"),
            Lang::It => format!("lunghe {mm} mm"),
        }
    };
    let first = centres.first().map_or(0.0, |(_, mm)| *mm);
    let long = if centres.iter().all(|(_, mm)| (mm - first).abs() < 0.5) {
        long(first)
    } else {
        let each = centres.iter().map(|(centre, mm)| match lang {
            Lang::En => format!("{} at the {centre}", long(*mm)),
            Lang::It => format!("{} al {centre}", long(*mm)),
        });
        and(&each.collect::<Vec<_>>(), lang)
    };
    let one = centres.len() == 1;
    match lang {
        Lang::En => {
            let marks = if nested {
                "at the heights for your size"
            } else {
                "as on the pattern"
            };
            let place = if one {
                ""
            } else {
                " Make them at the centre front and at the centre back, in the same way."
            };
            let band = if banded {
                " Make one on the waistband too, at the end on the same side, in line with the others."
            } else {
                ""
            };
            format!(
                "Make the buttonholes on the wearer's right, {marks}: horizontal, {long}.{place} Each \
                 one starts 3 mm past the centre line, on the side of the edge, and runs towards the \
                 inside of the garment. First try one on a scrap, with two layers of fabric and the \
                 fusible interfacing between them. Use the buttonhole stitch of the machine, put a \
                 pin at each end and cut the buttonhole open down the middle without cutting the \
                 stitches.{band}"
            )
        }
        Lang::It => {
            let marks = if nested {
                "alle altezze della tua taglia"
            } else {
                "come sul cartamodello"
            };
            let place = if one {
                ""
            } else {
                " Falle al centro davanti e al centro dietro, allo stesso modo."
            };
            let band = if banded {
                " Fanne una anche sul cinturino, all'estremit\u{E0} dello stesso lato, in fila con le \
                 altre."
            } else {
                ""
            };
            format!(
                "Fai le asole sul lato destro di chi indossa il capo, {marks}: orizzontali, \
                 {long}.{place} Ognuna comincia 3 mm oltre la linea del centro, dalla parte del \
                 bordo, e va verso l'interno del capo. Prima provane una su un ritaglio, con due \
                 strati di stoffa e la tela adesiva in mezzo. Usa il punto asola della macchina, \
                 metti uno spillo a ogni capo e apri l'asola nel mezzo senza tagliare i punti.{band}"
            )
        }
    }
}

/// How the buttons are sewn on, through the buttonholes.
fn buttons_text(centres: &[(&str, f64)], banded: bool, lang: Lang) -> String {
    match lang {
        Lang::En => {
            let shut = if let [(centre, _)] = centres {
                format!("Close the garment with the {centre} line of one side on that of the other")
            } else {
                "At the front and at the back, close the garment with the centre line of one side on \
                 that of the other"
                    .to_owned()
            };
            let band = if banded {
                " Sew on the one of the waistband in the same way."
            } else {
                ""
            };
            format!(
                "Sew the buttons on the wearer's left. {shut}, and in each buttonhole mark the point \
                 that falls on that line: the button goes there, where the cross is.{band}"
            )
        }
        Lang::It => {
            let shut = if let [(centre, _)] = centres {
                format!("Chiudi il capo con la linea del {centre} di un lato su quella dell'altro")
            } else {
                "Al davanti e al dietro chiudi il capo con la linea del centro di un lato su quella \
                 dell'altro"
                    .to_owned()
            };
            let band = if banded {
                " Allo stesso modo cuci quello del cinturino."
            } else {
                ""
            };
            format!(
                "Cuci i bottoni sul lato sinistro. {shut}, e in ogni asola segna il punto che cade su \
                 quella linea: il bottone va l\u{EC}, dove c'\u{E8} la croce.{band}"
            )
        }
    }
}
