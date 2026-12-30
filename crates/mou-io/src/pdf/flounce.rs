//! The cascading flounce on the print (M8, `docs/plans/M8-volant.md`, T5): "volant" in Italian,
//! "flounce" in English. A garment without one prints as it did, byte for byte.
//!
//! Its rings are the pieces right after those of the garment, before the facings
//! ([`FlounceNote::first`]).
//!
//! - **On a ring** ([`letters_on`], [`dress`]): its letter and the piece of the garment beside each
//!   stretch of the short edge; what every notch at a seam meets; what each cut is sewn to, or that
//!   it is rolled; in the margin of the short edge, thin, where to clip it.
//! - **On the garment**: the same letter on the edges it is sewn to, and that there is no hem.
//! - **On the cover**: how to cut the rings, or why there are none ([`section`]); the steps
//!   ([`steps`]). On a border they are in the place of its hem, after the slits, whose edges are
//!   folded first. In a seam they come before the first of its seams, and that step says that the
//!   flounce stays between the two pieces ([`Steps::during`]).
//!
//! In a nested print the sizes cut in as many rings share a drawing, as the core lays them
//! ([`ring_of`]): the words are those of the largest, and each notch at a seam has the number of
//! its size.

use std::ops::Range;

use glam::DVec2;
use mou_pattern::flounce::{FLOUNCE_HEM_MM, FLOUNCE_INNER_MARGIN_MM, FlounceMark, FlouncePiece};
use mou_pattern::outline::PatternPiece;
use mou_pattern::seams::{SeamKind, SeamTable, letters};
use mou_pattern::sheet::{CentreSide, PrintPiece, Sheet, Turn};

use super::band::{of_some, whole_section};
use super::canvas::{Align, Canvas, PT_PER_MM};
use super::centre::one_sheet;
use super::facing::Side;
use super::fly::Flies;
use super::text::{self, Font};
use super::zip::{Busy, at_sizes, sizes_text};
use super::{
    Flow, Nest, PieceInfo, PrintMeta, boxes_meet, edge_letter, edge_middle, piece_name, place,
    pocket, reading_angle,
};
use crate::lang::{self, DerivedPiece, Lang, list};

/// The flounce of a garment at one size.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Flounces {
    /// At most one.
    pub flounces: Vec<FlounceNote>,
}

impl Flounces {
    /// No flounce.
    pub const NONE: Self = Self {
        flounces: Vec::new(),
    };
}

/// A flounce.
#[derive(Debug, Clone, PartialEq)]
pub struct FlounceNote {
    /// Its line: the same at every size.
    pub id: u32,
    /// Its letter, after all the others.
    pub label: u32,
    /// The first of its rings among the pieces given to the writer: how many the garment has.
    pub first: u32,
    pub piece: FlouncePiece,
    /// The edges it is sewn to, one for each stretch of its line.
    pub host: Vec<FlounceHost>,
    /// The seams of the table it is caught in, along its line; none on a border.
    pub seams: Vec<u32>,
    /// The line goes round and opens: its two ends are at the opening.
    pub opens: bool,
    /// The garment has it twice, once on each side of the body.
    pub pair: bool,
    /// Why there is none; `None` if it holds. What is above is then empty but for `id`.
    pub refused: Option<FlounceRefusal>,
}

/// An edge of the garment a flounce is sewn to.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FlounceHost {
    /// The piece given to the writer, and its edge.
    pub piece: u32,
    pub edge: u32,
    /// The flounce runs from the end of the edge to its start.
    pub reversed: bool,
    /// The length of the edge as printed and as sewn, mm.
    pub printed_mm: f64,
    pub sewn_mm: f64,
}

/// Why a line has not the flounce that was asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlounceRefusal {
    /// The border has a waistband.
    Band,
    /// The border has a facing.
    Facing,
    /// The neckline has a collar.
    Collar,
    /// The end of the sleeve has a cuff.
    Cuff,
    /// Half a garment.
    NotClosed,
    /// The border ends at a buttoned centre.
    Buttons,
    /// More than one opening gets to it.
    Openings,
    /// The line is a dart.
    Sewn,
    /// The seam opens: a zip, a slit, a pocket.
    Opening,
    /// The seam goes on across the centre of the body.
    Centre,
    Short,
    Long,
    Shape,
}

impl FlounceNote {
    fn in_seam(&self) -> bool {
        !self.seams.is_empty()
    }

    fn rings(&self) -> usize {
        self.piece.parts().len()
    }

    /// Some edge of the garment is gathered to the length of the flounce.
    fn gathered(&self) -> bool {
        let gathered = |h: &FlounceHost| h.printed_mm > h.sewn_mm * GATHERED;
        self.host.iter().any(gathered)
    }
}

impl Flounces {
    fn held(&self) -> Option<&FlounceNote> {
        self.flounces.iter().find(|r| r.refused.is_none())
    }
}

/// Those of every size with a letter after `last` and those of `flies`, if theirs is not: as those of
/// the facings.
pub(super) fn lettered(sizes: &[&Flounces], flies: &[&Flies], last: Option<u32>) -> Vec<Flounces> {
    let flies = flies.iter().flat_map(|of| &of.flies);
    let flies = flies.filter(|f| f.refused.is_none()).map(|f| f.label);
    let after = flies.chain(last).max().map_or(0, |last| last + 1);
    let mut out: Vec<Flounces> = sizes.iter().map(|&of| of.clone()).collect();
    for flounce in out.iter_mut().flat_map(|of| &mut of.flounces) {
        flounce.label = flounce.label.max(after);
    }
    out
}

/// An edge longer than it is sewn by more than this is gathered.
const GATHERED: f64 = 1.005;
/// The line of stitches in the margin of the short edge, from the cutting line, mm.
const STAY_MM: f64 = 8.0;
/// How far from the seam line the cuts of the margin stop, mm: short of that line of stitches.
const CLIP_STOP_MM: f64 = 3.0;
/// No cut is nearer than this to a notch or an end, mm.
const CLIP_CLEAR_MM: f64 = 5.0;
/// The line of a cut, mm: thinner than a notch.
const CLIP_LINE_MM: f64 = 0.2;
/// The words of a ring, pt; those of nested sizes.
const WORD_PT: [f64; 3] = [8.0, 7.0, 6.0];
const NESTED_PT: [f64; 1] = [5.5];
/// Between a word and anything else, mm.
const CLEAR_MM: f64 = 0.8;
/// The first line of words from an edge, mm, and the step to the next.
const NEAR_MM: f64 = 3.0;
const STEP_MM: f64 = 1.5;
/// Up to here words are beside their edge, mm.
const BESIDE_MM: f64 = 16.0;
/// The words on the rolled edge come once in about this length, mm.
const ROLLED_EVERY_MM: f64 = 300.0;

/// The flounces of every size, from the largest (no size: the one of the print).
fn of_sizes<'a>(meta: &PrintMeta<'a>, nest: Option<&Nest<'a>>) -> Vec<(Option<u32>, &'a Flounces)> {
    match nest {
        Some(nest) => {
            let sizes = nest.sizes.iter().map(|&s| Some(s));
            sizes.zip(nest.flounces.iter().copied()).collect()
        }
        None => vec![(None, meta.flounces)],
    }
}

/// Whether there is nothing to say, not even why there is none.
pub(super) fn none(meta: &PrintMeta<'_>, nest: Option<&Nest<'_>>) -> bool {
    of_sizes(meta, nest)
        .iter()
        .all(|(_, of)| **of == Flounces::NONE)
}

/// The first size that has the flounce: what is the same at every size is read there.
fn any<'a>(meta: &PrintMeta<'a>, nest: Option<&Nest<'a>>) -> Option<&'a FlounceNote> {
    of_sizes(meta, nest).iter().find_map(|(_, of)| of.held())
}

/// A ring among the pieces of the print.
struct Ring<'a> {
    /// The flounce at the size it is drawn at.
    note: &'a FlounceNote,
    part: usize,
    /// The layers that have it, with their size: one, without, in a print of one size.
    on: Vec<(usize, Option<u32>)>,
    /// It is not at every size.
    some: bool,
}

/// The ring print piece `i` is. In a nested print the sizes with as many rings have the same, those
/// of the largest first (`mou_core::scene::nest`).
fn ring_of<'a>(meta: &PrintMeta<'a>, nest: Option<&Nest<'a>>, i: usize) -> Option<Ring<'a>> {
    let mut k = i.checked_sub(any(meta, nest)?.first as usize)?;
    let sizes = of_sizes(meta, nest);
    let count = |at: usize| sizes[at].1.held().map_or(0, FlounceNote::rings);
    for base in 0..sizes.len() {
        let rings = count(base);
        if rings == 0 || (0..base).any(|b| count(b) == rings) {
            continue;
        }
        if k >= rings {
            k -= rings;
            continue;
        }
        let on = (0..sizes.len()).filter(|&b| count(b) == rings);
        let on: Vec<_> = on.map(|b| (b, sizes[b].0)).collect();
        return Some(Ring {
            note: sizes[base].1.held()?,
            part: k,
            some: on.len() < sizes.len(),
            on,
        });
    }
    None
}

/// Where the rings of every size are among the pieces of the print; empty without a flounce.
pub(super) fn rings(meta: &PrintMeta<'_>, nest: Option<&Nest<'_>>) -> Range<u32> {
    let Some(note) = any(meta, nest) else {
        return 0..0;
    };
    let mut counts: Vec<usize> = of_sizes(meta, nest)
        .iter()
        .filter_map(|(_, of)| Some(of.held()?.rings()))
        .collect();
    counts.sort_unstable();
    counts.dedup();
    let count = u32::try_from(counts.iter().sum::<usize>()).unwrap_or(0);
    note.first..note.first.saturating_add(count)
}

/// `names` for a sentence that says the `rings` as one, the first of them.
pub(super) fn as_one(names: &[String], rings: &Range<u32>, lang: Lang) -> Vec<String> {
    let mut names = names.to_vec();
    if let Some(first) = names
        .get_mut(rings.start as usize)
        .filter(|_| !rings.is_empty())
    {
        let one = match lang {
            Lang::En => "the flounce",
            Lang::It => "il volant",
        };
        one.clone_into(first);
    }
    names
}

/// "Flounce", "Flounce 2 of 6".
fn ring_name(part: usize, rings: usize, lang: Lang) -> String {
    let [part, parts] = [part, rings].map(|n| u32::try_from(n).unwrap_or(u32::MAX));
    let mut name = String::new();
    let piece = DerivedPiece::Flounce {
        part,
        parts,
        pair: false,
    };
    piece.write_name(&mut name, |_| {}, lang);
    name
}

/// Gives the rings their names in the language of the print, with their sizes if not all have them.
pub(super) fn name_rings(names: &mut [String], meta: &PrintMeta<'_>, nest: Option<&Nest<'_>>) {
    if any(meta, nest).is_none() {
        return;
    }
    for (i, name) in names.iter_mut().enumerate() {
        let Some(ring) = ring_of(meta, nest, i) else {
            continue;
        };
        *name = ring_name(ring.part, ring.note.rings(), meta.lang);
        if ring.some {
            let mut on: Vec<u32> = ring.on.iter().filter_map(|(_, size)| *size).collect();
            on.sort_unstable();
            name.push_str(", ");
            name.push_str(&sizes_text(&on, meta.lang));
        }
    }
}

/// The letters of the flounce on print piece `i`: on every stretch of the short edge of a ring, and
/// on the edges of the garment, off the letters `there` are.
pub(super) fn letters_on(
    meta: &PrintMeta<'_>,
    nest: Option<&Nest<'_>>,
    i: usize,
    piece: &PatternPiece,
    at: (DVec2, Turn),
    there: &[(DVec2, f64, String)],
) -> Vec<(DVec2, f64, String)> {
    let Some(note) = any(meta, nest) else {
        return Vec::new();
    };
    if let Some(ring) = ring_of(meta, nest, i) {
        let edges = ring.note.piece.parts()[ring.part].stretches.len();
        let letter = |e| edge_letter(piece, e, note.label, at);
        return (0..edges).filter_map(letter).collect();
    }
    let edges = sewn_edges(note, i).into_iter();
    let letter = |e: usize| {
        let long = piece.edges.get(e)?.len_mm;
        pocket::letter_along(piece, (e, [0.0, long]), note.label, at, there)
    };
    edges.filter_map(letter).collect()
}

/// The edges of print piece `i` it is sewn to, once each: both halves of one on the fold are one.
fn sewn_edges(note: &FlounceNote, i: usize) -> Vec<usize> {
    let on = note.host.iter().filter(|h| h.piece as usize == i);
    let mut edges: Vec<usize> = on.map(|h| h.edge as usize).collect();
    edges.sort_unstable();
    edges.dedup();
    edges
}

// --- What a ring meets ---------------------------------------------------------------------------

/// What the line has where one of its stretches ends and the next starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Meets {
    Centre(CentreSide),
    Seam(u32),
    Dart(u32),
}

/// What is at the corner of `host` the flounce comes to, or leaves it at (`leaves`).
fn corner(
    host: &FlounceHost,
    leaves: bool,
    pieces: &[PrintPiece<'_>],
    seams: &SeamTable,
) -> Option<Meets> {
    let print = pieces.get(host.piece as usize)?;
    let count = print.piece.edges.len();
    // At the start of the edge is the edge before it.
    let at_start = leaves == host.reversed;
    let by = if at_start { count.checked_sub(1)? } else { 1 };
    let next = (host.edge as usize + by) % count;
    if let Some(Some(centre)) = print.centre.get(next) {
        return Some(Meets::Centre(centre.side));
    }
    let seam = seams.seam_of(host.piece as usize, next)?;
    let seam = seams.seams.get(seam as usize)?;
    Some(if seam.kind == SeamKind::Dart {
        Meets::Dart(seam.label)
    } else {
        Meets::Seam(seam.label)
    })
}

/// What is between stretch `k - 1` and stretch `k`, round a line that closes.
fn between(
    note: &FlounceNote,
    k: usize,
    pieces: &[PrintPiece<'_>],
    seams: &SeamTable,
) -> Option<Meets> {
    let count = note.host.len();
    let before = note.host.get((k + count).checked_sub(1)? % count.max(1))?;
    let after = note.host.get(k % count.max(1))?;
    corner(before, true, pieces, seams).or_else(|| corner(after, false, pieces, seams))
}

fn meets_text(meets: Meets, lang: Lang) -> String {
    match (lang, meets) {
        (Lang::En, Meets::Centre(CentreSide::Front)) => "centre front".to_owned(),
        (Lang::En, Meets::Centre(CentreSide::Back)) => "centre back".to_owned(),
        (Lang::En, Meets::Seam(s)) => format!("seam {}", letters(s)),
        (Lang::En, Meets::Dart(s)) => format!("dart {}", letters(s)),
        (Lang::It, Meets::Centre(CentreSide::Front)) => "centro davanti".to_owned(),
        (Lang::It, Meets::Centre(CentreSide::Back)) => "centro dietro".to_owned(),
        (Lang::It, Meets::Seam(s)) => format!("cucitura {}", letters(s)),
        (Lang::It, Meets::Dart(s)) => format!("pince {}", letters(s)),
    }
}

/// What is at an end of a line that does not close, the first or the last: the opening of one that
/// goes round, of another seam which way it is on the piece, that lies as it is worn.
fn end_text(
    note: &FlounceNote,
    last: bool,
    pieces: &[PrintPiece<'_>],
    lang: Lang,
) -> Option<&'static str> {
    if note.opens {
        return Some(match lang {
            Lang::En => "opening",
            Lang::It => "apertura",
        });
    }
    // Every piece lies as it is worn: from the start of the line to its end over all of them.
    let mut along = DVec2::ZERO;
    for host in &note.host {
        let line = pieces.get(host.piece as usize)?.piece;
        let line = line.edge_points(host.edge as usize);
        let by = *line.last()? - *line.first()?;
        along += if host.reversed { -by } else { by };
    }
    if !last {
        along = -along;
    }
    if along.y.abs() < along.x.abs() {
        return None;
    }
    Some(match (lang, along.y < 0.0) {
        (Lang::En, true) => "top",
        (Lang::En, false) => "bottom",
        (Lang::It, true) => "in alto",
        (Lang::It, false) => "in basso",
    })
}

/// The word at an end of a line that does not close: where it goes and, if it tapers, that it does.
fn end_word(
    note: &FlounceNote,
    last: bool,
    pieces: &[PrintPiece<'_>],
    lang: Lang,
) -> Option<String> {
    let way = end_text(note, last, pieces, lang);
    let point = match lang {
        Lang::En => "pointed end",
        Lang::It => "punta",
    };
    match (way, note.piece.tapered[usize::from(last)]) {
        (way, false) => way.map(str::to_owned),
        (Some(way), true) => Some(format!("{way}, {point}")),
        (None, true) => Some(point.to_owned()),
    }
}

// --- On the pieces -------------------------------------------------------------------------------

struct Word {
    at: DVec2,
    angle: f64,
    size: f64,
    text: String,
    area: [DVec2; 2],
}

/// What only a ring has, in the plane.
#[derive(Default)]
pub(super) struct Marks {
    /// Where the margin of the short edge is clipped.
    clips: Vec<[DVec2; 2]>,
    words: Vec<Word>,
}

pub(super) fn draw(c: &mut Canvas, marks: Option<&Marks>, here: [DVec2; 2]) {
    let Some(marks) = marks else {
        return;
    };
    c.width_mm(CLIP_LINE_MM);
    for &[a, b] in &marks.clips {
        if boxes_meet([a.min(b), a.max(b)], here) {
            c.line(a, b);
        }
    }
    c.fill_gray(0.0);
    for w in &marks.words {
        if boxes_meet(w.area, here) {
            c.text(Font::Regular, w.size, w.at, Align::Centre, w.angle, &w.text);
        }
    }
}

/// The words of a ring, each off what is there already and whole on a sheet.
struct Room<'a> {
    sheet: &'a Sheet,
    busy: Vec<[DVec2; 2]>,
    marks: Marks,
}

impl<'a> Room<'a> {
    fn new(info: &PieceInfo, sheet: &'a Sheet) -> Self {
        let mut busy = info
            .area
            .map(|a| place::sheet_marks(sheet, a))
            .unwrap_or_default();
        if let Some(name) = &info.name {
            let half = name.half + DVec2::splat(1.2);
            busy.push([name.centre - half, name.centre + half]);
        }
        busy.extend(info.letters.iter().map(|(c, ..)| place::around(*c, 2.5)));
        let [a, b] = info.grain.map(|p| info.turn.apply(p) + info.at);
        busy.push([a.min(b), a.max(b)]);
        busy.push(place::around((a + b) / 2.0, 4.0));
        Self {
            sheet,
            busy,
            marks: Marks::default(),
        }
    }

    /// Writes `said` at the first free of `spots`, the middle of the words and the way they run, as
    /// large as fits.
    fn say(&mut self, said: &str, sizes: &[f64], spots: &[(DVec2, DVec2)]) {
        for &size in sizes {
            let half = DVec2::new(text::width(Font::Regular, size, said), size) / 2.0 / PT_PER_MM;
            for &(at, along) in spots {
                let reach = DVec2::new(
                    along.x.abs() * half.x + along.y.abs() * half.y,
                    along.y.abs() * half.x + along.x.abs() * half.y,
                );
                let area = [at - reach, at + reach];
                let pad = DVec2::splat(CLEAR_MM);
                let wide = [area[0] - pad, area[1] + pad];
                let clear = !self.busy.iter().any(|b| boxes_meet(*b, wide));
                if !at.is_finite() || !clear || !one_sheet(self.sheet, wide) {
                    continue;
                }
                self.busy.push(area);
                self.marks.words.push(Word {
                    at,
                    angle: reading_angle(along, Turn::Quarter),
                    size,
                    text: said.to_owned(),
                    area,
                });
                return;
            }
        }
    }
}

/// A ring at one size in the plane, read along its short edge and across it.
struct Lies<'a> {
    rings: &'a FlouncePiece,
    part: usize,
    at: DVec2,
    turn: Turn,
}

impl Lies<'_> {
    fn point(&self, along: f64, across: f64) -> DVec2 {
        self.turn.apply(self.rings.at(self.part, along, across)) + self.at
    }

    /// From the short edge in, `along` mm from its start; then a little to either side.
    /// `half` is half the length of the words: they stay on the ring where it tapers.
    fn spots(&self, along: f64, half: f64, aside: &[f64]) -> Vec<(DVec2, DVec2)> {
        let long = self.rings.parts()[self.part].len_mm;
        let mut out = Vec::new();
        // Near the edge first: far from it the words are of no edge.
        for near in [true, false] {
            for by in aside {
                let s = (along + by).clamp(0.0, long);
                let tangent = self.point(s + 1.0, 0.0) - self.point(s - 1.0, 0.0);
                let deep = |s| self.rings.depth_at(self.part, s);
                let deep = deep(s - half).min(deep(s + half));
                let mut across = NEAR_MM;
                while across < deep - NEAR_MM {
                    if near == (across < BESIDE_MM) {
                        out.push((self.point(s, across), tangent.normalize_or_zero()));
                    }
                    across += STEP_MM;
                }
            }
        }
        out
    }
}

/// The places for the words along `side`, from `mm` along it, near it first.
fn beside(side: &Side, mm: f64) -> Vec<(DVec2, DVec2)> {
    let mut out = Vec::new();
    for deep in 0..4 {
        for by in [0.0, -10.0, 10.0, -20.0, 20.0, -30.0, 30.0] {
            let from = NEAR_MM + STEP_MM * f64::from(deep);
            let spot = side.at(mm + by);
            out.extend(spot.map(|[p, along, into]| (p + into * from, along)));
        }
    }
    out
}

/// Where the margin of ring `part` is clipped, in its frame: evenly, not at a notch.
fn clips(rings: &FlouncePiece, part: usize) -> Vec<[DVec2; 2]> {
    let (long, step) = (rings.parts()[part].len_mm, rings.snip_step_mm());
    let mut out = Vec::new();
    let mut s = step / 2.0;
    while step > 0.0 && s < long {
        let notches = rings.notches(part);
        if notches.iter().all(|n| (n.at_mm - s).abs() > CLIP_CLEAR_MM) {
            let at = |across| rings.at(part, s, across);
            out.push([at(-FLOUNCE_INNER_MARGIN_MM), at(-CLIP_STOP_MM)]);
        }
        s += step;
    }
    out
}

/// Writes on the rings and on the garment what only the flounce has.
pub(super) fn dress(
    infos: &mut [PieceInfo],
    pieces: &[PrintPiece<'_>],
    seams: &SeamTable,
    sheet: &Sheet,
    meta: &PrintMeta<'_>,
    nest: Option<&Nest<'_>>,
) {
    let Some(note) = any(meta, nest) else {
        return;
    };
    for (i, info) in infos.iter_mut().enumerate() {
        if let Some(ring) = ring_of(meta, nest, i) {
            info.flounce = Some(ring_marks(&ring, i, pieces, seams, info, sheet, meta, nest));
            continue;
        }
        let print = &pieces[i];
        let says = match (meta.lang, note.in_seam()) {
            (Lang::En, false) => ["flounce here, no hem", "flounce"],
            (Lang::En, true) => ["flounce here, on the right side", "flounce"],
            (Lang::It, false) => ["qui il volant, niente orlo", "volant"],
            (Lang::It, true) => ["qui il volant, sul dritto", "volant"],
        }
        .map(str::to_owned);
        for edge in sewn_edges(note, i) {
            let line = print.piece.edge_points(edge);
            let line: Vec<DVec2> = line.iter().map(|&p| info.turn.apply(p) + info.at).collect();
            let long: f64 = line.windows(2).map(|w| w[0].distance(w[1])).sum();
            let inward = if print.piece.signed_area() < 0.0 {
                1.0
            } else {
                -1.0
            };
            let mut busy = Busy::new(i, print, info, sheet, nest);
            let words = busy.place(&line, [0.0, long], inward, &says, info, sheet);
            info.zip_words.extend(words);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn ring_marks(
    ring: &Ring<'_>,
    i: usize,
    pieces: &[PrintPiece<'_>],
    seams: &SeamTable,
    info: &PieceInfo,
    sheet: &Sheet,
    meta: &PrintMeta<'_>,
    nest: Option<&Nest<'_>>,
) -> Marks {
    let (note, part, lang) = (ring.note, ring.part, meta.lang);
    let (rings, own) = (&note.piece, &note.piece.parts()[part]);
    let mut room = Room::new(info, sheet);
    let to_plane = |p: DVec2| info.turn.apply(p) + info.at;
    let clips = clips(rings, part).into_iter();
    room.marks.clips = clips.map(|c| c.map(to_plane)).collect();

    // The two short sides first: they have the least room.
    let edges = own.stretches.len();
    let side = |edge: usize| Side::new(pieces[i].piece, edge, info);
    let count = note.rings();
    for (edge, next) in [
        (edges, (part + 1) % count),
        (edges + 2, (part + count - 1) % count),
    ] {
        let free = !rings.closed
            && (if edge == edges {
                part + 1 == count
            } else {
                part == 0
            });
        let said = match (lang, free, count) {
            (Lang::En, true, _) => "rolled hem".to_owned(),
            (Lang::It, true, _) => "orlino".to_owned(),
            (Lang::En, false, 1) => "to the other short side".to_owned(),
            (Lang::It, false, 1) => "con l'altro lato corto".to_owned(),
            (Lang::En, false, _) => format!("to Flounce {}", next + 1),
            (Lang::It, false, _) => format!("con Volant {}", next + 1),
        };
        if let Some(side) = side(edge) {
            room.say(&said, &WORD_PT, &beside(&side, side.len / 2.0));
        }
    }

    notch_words(&mut room, ring, (i, info), pieces, seams, (meta, nest));

    // The piece of the garment each stretch is sewn to.
    let lies = Lies {
        rings,
        part,
        at: info.at,
        turn: info.turn,
    };
    let mut from = 0.0;
    for (edge, k) in own.stretches.clone().enumerate() {
        let long = pieces[i].piece.edges[edge].len_mm;
        let host = note.host.get(k as usize).map(|h| h.piece as usize);
        let name = host.and_then(|p| pieces.get(p)).map_or("", |p| p.name);
        let name = lang::shown_name(name, lang).unwrap_or(name);
        let middle = from + long / 2.0;
        let quarter = long / 4.0;
        let name = text::legible(name, lang);
        let half = text::width(Font::Regular, WORD_PT[0], &name) / 2.0 / PT_PER_MM;
        let spots = lies.spots(
            middle,
            half,
            &[0.0, 12.0, -12.0, 20.0, -20.0, quarter, -quarter],
        );
        room.say(&name, &WORD_PT, &spots);
        from += long;
    }

    let rolled = match lang {
        Lang::En => "rolled hem",
        Lang::It => "orlino",
    };
    if let Some(side) = side(edges + 1) {
        let count = (side.len / ROLLED_EVERY_MM).ceil().max(1.0);
        let mut k = 0.5;
        while k < count {
            room.say(rolled, &WORD_PT, &beside(&side, side.len * k / count));
            k += 1.0;
        }
    }
    room.marks
}

/// What the notches at the seams meet, at each size that has the ring.
fn notch_words(
    room: &mut Room,
    ring: &Ring<'_>,
    (i, info): (usize, &PieceInfo),
    pieces: &[PrintPiece<'_>],
    seams: &SeamTable,
    (meta, nest): (&PrintMeta<'_>, Option<&Nest<'_>>),
) {
    let (part, lang) = (ring.part, meta.lang);
    let sizes = of_sizes(meta, nest);
    for (n, &(layer, size)) in ring.on.iter().enumerate() {
        let (Some(note), Some(at)) = (
            sizes[layer].1.held(),
            nest.map_or(Some(info.at), |nest| {
                Some(nest.places.get(layer)?.get(i)?.at)
            }),
        ) else {
            continue;
        };
        let lies = Lies {
            rings: &note.piece,
            part,
            at,
            turn: info.turn,
        };
        let long = note.piece.parts()[part].len_mm;
        for notch in note.piece.notches(part) {
            let stretch = notch.origins[1].stretch as usize;
            let (first, last) = (part == 0 && notch.at_mm <= 0.0, notch.at_mm >= long);
            let said = match notch.mark {
                FlounceMark::End if !note.piece.closed => {
                    end_word(note, last && !first, pieces, lang)
                }
                FlounceMark::End => between(note, 0, pieces, seams).map(|m| meets_text(m, lang)),
                FlounceMark::Seam => {
                    between(note, stretch, pieces, seams).map(|m| meets_text(m, lang))
                }
                FlounceMark::Joint | FlounceMark::Between => None,
            };
            let Some(said) = said else { continue };
            let (said, pt) = match size {
                Some(size) => (format!("{size} {said}"), &NESTED_PT[..]),
                None => (said, &WORD_PT[..]),
            };
            // Of a corner, beside it.
            let half = text::width(Font::Regular, pt[0], &said) / 2.0 / PT_PER_MM + 4.0;
            let at_mm = if notch.corner {
                notch.at_mm.clamp(half, (long - half).max(half))
            } else {
                notch.at_mm
            };
            // Where it tapers there is room only further in.
            let aside = [
                0.0, 5.0, -5.0, 10.0, -10.0, 15.0, -15.0, 20.0, -20.0, 30.0, -30.0,
            ];
            let mut spots = lies.spots(at_mm, half, &aside);
            if size.is_some() {
                // The sizes one under the other: their notches are close.
                let by = (2 * n).min(spots.len());
                spots.rotate_left(by);
            }
            room.say(&said, pt, &spots);
        }
    }
}

// --- The cover -----------------------------------------------------------------------------------

fn refusal_text(why: FlounceRefusal, at: Option<&str>, lang: Lang) -> String {
    let head = match (lang, at) {
        (Lang::En, None) => "Warning: the flounce you asked for is missing.".to_owned(),
        (Lang::En, Some(at)) => {
            format!("Warning: the flounce you asked for is missing {at}.")
        }
        (Lang::It, None) => "Attenzione: manca il volant che hai chiesto.".to_owned(),
        (Lang::It, Some(at)) => format!("Attenzione: {at} manca il volant che hai chiesto."),
    };
    let why = match (lang, why) {
        (Lang::En, FlounceRefusal::Band) => "That edge has a waistband: keep one of the two.",
        (Lang::En, FlounceRefusal::Facing) => "That edge has a facing: keep one of the two.",
        (Lang::En, FlounceRefusal::Collar) => "That neckline has a collar: keep one of the two.",
        (Lang::En, FlounceRefusal::Cuff) => {
            "That end of the sleeve has a cuff: keep one of the two."
        }
        (Lang::En, FlounceRefusal::NotClosed) => {
            "The edge does not go all the way round, or only half of the garment is drawn."
        }
        (Lang::En, FlounceRefusal::Buttons) => "That edge ends at the buttons.",
        (Lang::En, FlounceRefusal::Openings) => {
            "There it opens in more than one place, or on one side only."
        }
        (Lang::En, FlounceRefusal::Sewn) => "That line is a dart.",
        (Lang::En, FlounceRefusal::Opening) => {
            "That seam opens, for a zip, a slit or a pocket, or to put the garment on: there the \
             flounce cannot be caught in it."
        }
        (Lang::En, FlounceRefusal::Centre) => "That seam goes on across the middle of the body.",
        (Lang::En, FlounceRefusal::Short) => "The line is too short for a flounce.",
        (Lang::En, FlounceRefusal::Long) => "The line is too long for a flounce.",
        (Lang::En, FlounceRefusal::Shape) => "Its pieces do not fit on the sheets.",
        (Lang::It, FlounceRefusal::Band) => {
            "Su quel bordo c'\u{E8} il cinturino: tieni uno dei due."
        }
        (Lang::It, FlounceRefusal::Facing) => {
            "Su quel bordo c'\u{E8} la paramontura: tieni uno dei due."
        }
        (Lang::It, FlounceRefusal::Collar) => {
            "Su quello scollo c'\u{E8} il colletto: tieni uno dei due."
        }
        (Lang::It, FlounceRefusal::Cuff) => {
            "Su quel fondo manica c'\u{E8} il polsino: tieni uno dei due."
        }
        (Lang::It, FlounceRefusal::NotClosed) => {
            "Il bordo non fa tutto il giro, o c'\u{E8} solo met\u{E0} del capo."
        }
        (Lang::It, FlounceRefusal::Buttons) => "Quel bordo finisce ai bottoni.",
        (Lang::It, FlounceRefusal::Openings) => {
            "L\u{EC} si apre in pi\u{F9} di un punto, o da un lato solo."
        }
        (Lang::It, FlounceRefusal::Sewn) => "Quella linea \u{E8} una pince.",
        (Lang::It, FlounceRefusal::Opening) => {
            "Quella cucitura si apre, per una cerniera, uno spacco o una tasca, o per infilare il \
             capo: l\u{EC} il volant non ci sta."
        }
        (Lang::It, FlounceRefusal::Centre) => "Quella cucitura continua oltre il centro del corpo.",
        (Lang::It, FlounceRefusal::Short) => "La linea \u{E8} troppo corta per un volant.",
        (Lang::It, FlounceRefusal::Long) => "La linea \u{E8} troppo lunga per un volant.",
        (Lang::It, FlounceRefusal::Shape) => "I suoi pezzi non entrano nei fogli.",
    };
    format!("{head} {why}")
}

fn refusals(sizes: &[(Option<u32>, &Flounces)], lang: Lang) -> Vec<String> {
    let mut said: Vec<FlounceRefusal> = Vec::new();
    for why in sizes.iter().flat_map(|(_, of)| &of.flounces) {
        said.extend(why.refused.filter(|why| !said.contains(why)));
    }
    let text = |&why: &FlounceRefusal| {
        let same = |of: &Flounces| of.flounces.iter().any(|r| r.refused == Some(why));
        let on = sizes.iter().filter(|(_, of)| same(of));
        let mut on: Vec<u32> = on.filter_map(|(size, _)| *size).collect();
        on.sort_unstable();
        let at = (on.len() < sizes.len() && !on.is_empty()).then(|| at_sizes(&on, lang));
        refusal_text(why, at.as_deref(), lang)
    };
    said.iter().map(text).collect()
}

/// How many rings are cut: on one layer, as every piece cut once ([`super::cut_once_note`]).
fn cut_text(note: &FlounceNote, lang: Lang) -> String {
    let (letter, rings) = (letters(note.label), note.rings());
    match (lang, rings, note.pair) {
        (Lang::En, 1, false) => format!("Letter {letter}. The flounce is one curved piece: cut 1."),
        (Lang::En, 1, true) => format!(
            "Letter {letter}. There are two flounces, one for each side of the body, each a single \
             curved piece: cut 1 pair, one of them mirrored."
        ),
        (Lang::En, _, false) => format!(
            "Letter {letter}. The flounce is made of {rings} curved pieces, numbered 1 to {rings}: \
             cut 1 of each."
        ),
        (Lang::En, _, true) => format!(
            "Letter {letter}. There are two flounces, one for each side of the body, each made of \
             {rings} curved pieces, numbered 1 to {rings}: cut 1 pair of each, one of them mirrored."
        ),
        (Lang::It, 1, false) => {
            format!("Lettera {letter}. Il volant \u{E8} un solo pezzo curvo: tagliane 1.")
        }
        (Lang::It, 1, true) => format!(
            "Lettera {letter}. I volant sono due, uno per lato del corpo, ognuno di un solo pezzo \
             curvo: tagliane 2, uno in specchio."
        ),
        (Lang::It, _, false) => format!(
            "Lettera {letter}. Il volant \u{E8} fatto di {rings} pezzi curvi, numerati da 1 a \
             {rings}: tagliane 1 per numero."
        ),
        (Lang::It, _, true) => format!(
            "Lettera {letter}. I volant sono due, uno per lato del corpo, ognuno di {rings} pezzi \
             curvi, numerati da 1 a {rings}: tagliane 2 per numero, uno in specchio."
        ),
    }
}

/// What the edges of a ring are for, and what the garment has not where the flounce is.
fn shape_text(note: &FlounceNote, lang: Lang) -> String {
    let deep = lang::cm(note.piece.depth_mm, lang);
    let margin = lang::cm(FLOUNCE_INNER_MARGIN_MM, lang);
    let mut said = match lang {
        Lang::En => format!(
            "The inner curve, the shorter one with the letter, is sewn to the garment. The outer \
             curve falls in waves: finished, the flounce is {deep} deep. The thin lines in the \
             allowance of the inner curve show where to clip it later: do not cut them now."
        ),
        Lang::It => format!(
            "La curva interna, quella pi\u{F9} corta con la lettera, si cuce al capo. La curva \
             esterna cade a onde: finito, il volant \u{E8} alto {deep}. Le linee sottili nel margine \
             della curva interna segnano dove intagliarlo pi\u{F9} avanti: non tagliarle adesso."
        ),
    };
    let tapered = note.piece.tapered.iter().filter(|t| **t).count();
    said.push_str(match (lang, tapered) {
        (_, 0) => "",
        (Lang::En, 1) => " One end narrows to a point: there the flounce comes out of the seam.",
        (Lang::En, _) => " Both ends narrow to a point: there the flounce comes out of the seam.",
        (Lang::It, 1) => {
            " Un'estremit\u{E0} finisce a punta: l\u{EC} il volant nasce dalla cucitura."
        }
        (Lang::It, _) => {
            " Le due estremit\u{E0} finiscono a punta: l\u{EC} il volant nasce dalla cucitura."
        }
    });
    if !note.in_seam() {
        let hem = match lang {
            Lang::En => format!(
                " Where the flounce goes the garment has no hem: the allowance there is {margin}, \
                 already inside the cutting line."
            ),
            Lang::It => format!(
                " Dove va il volant il capo non ha orlo: l\u{EC} il margine \u{E8} di {margin}, gi\u{E0} \
                 compreso nella linea di taglio."
            ),
        };
        said.push_str(&hem);
    }
    said
}

fn sentences(sizes: &[(Option<u32>, &Flounces)], lang: Lang) -> Vec<(Font, String)> {
    let each = |of: &dyn Fn(&FlounceNote) -> String| {
        let said = sizes.iter().map(|(size, r)| (*size, r.held().map(of)));
        of_some(said, lang)
    };
    let own = [each(&|r| cut_text(r, lang)), each(&|r| shape_text(r, lang))];
    let own = own.into_iter().flatten().map(|said| (Font::Regular, said));
    let refused = refusals(sizes, lang).into_iter();
    own.chain(refused.map(|said| (Font::Bold, said))).collect()
}

/// The section of the cover on the flounce, as that of the facings; nothing without one.
pub(super) fn section(
    c: &mut Canvas,
    meta: &PrintMeta<'_>,
    nest: Option<&Nest<'_>>,
    flow: &mut Flow,
    x: f64,
    after_mm: f64,
) {
    let title = match meta.lang {
        Lang::En => "Flounce",
        Lang::It => "Volant",
    };
    let said = sentences(&of_sizes(meta, nest), meta.lang);
    whole_section(c, title, &said, flow, x, after_mm);
}

/// The names of the pieces of the garment it is sewn to, once each.
fn on_pieces(host: impl Iterator<Item = u32>, names: &[String]) -> Vec<&str> {
    let mut on: Vec<&str> = Vec::new();
    for piece in host {
        let name = piece_name(names, piece);
        if !on.contains(&name) {
            on.push(name);
        }
    }
    on
}

/// Its line in the list of the seams: letter and text; with the size it is measured at, if the
/// largest has not the flounce.
pub(super) fn seam_lines(
    meta: &PrintMeta<'_>,
    nest: Option<&Nest<'_>>,
    names: &[String],
) -> Vec<(u32, String)> {
    let lang = meta.lang;
    let sizes = of_sizes(meta, nest);
    let first = sizes.iter().position(|(_, of)| of.held().is_some());
    let Some((k, note)) = first.and_then(|k| Some((k, sizes[k].1.held()?))) else {
        return Vec::new();
    };
    let on = list(&on_pieces(note.host.iter().map(|h| h.piece), names), lang);
    let long: f64 = note.piece.parts().iter().map(|p| p.len_mm).sum();
    let long = lang::mm(long, lang);
    let at = sizes[k].0.filter(|_| k > 0);
    let at = at.map_or_else(String::new, |s| format!(" ({})", sizes_text(&[s], lang)));
    let said = match lang {
        Lang::En => format!("Flounce with {on}: {long} mm{at}"),
        Lang::It => format!("Volant con {on}: {long} mm{at}"),
    };
    vec![(note.label, said)]
}

// --- The order of sewing -------------------------------------------------------------------------

/// The steps of the flounce, for whoever sews one for the first time.
#[derive(Default)]
pub(super) struct Steps {
    /// Made and sewn on a border: in the place of its hem.
    pub(super) border: Vec<String>,
    /// Made and tacked to one side of its seams, before the first of them is sewn.
    before: Vec<String>,
    caught: Vec<Caught>,
}

/// A seam it is caught in.
struct Caught {
    /// Index in the seam table.
    seam: u32,
    /// The piece it is tacked to and the one that goes over it; `None` for the two halves of one.
    names: Option<[String; 2]>,
}

impl Steps {
    /// The steps that come before that of the seams `run`, once.
    pub(super) fn before(&mut self, run: &Range<u32>) -> Vec<String> {
        if self.caught.iter().any(|c| run.contains(&c.seam)) {
            std::mem::take(&mut self.before)
        } else {
            Vec::new()
        }
    }

    /// What the step of the seams `run` says after its own words, with a space before; `None` if it is
    /// caught in none of them.
    pub(super) fn during(&self, run: &Range<u32>, lang: Lang) -> Option<String> {
        let caught = self.caught.iter().find(|c| run.contains(&c.seam))?;
        Some(match (lang, &caught.names) {
            (Lang::En, Some([under, over])) => format!(
                " The flounce stays in between: sew all three layers at once, {under}, the flounce \
                 and {over}. Keep the rest of the flounce away from the needle. Do not press this \
                 seam open: zigzag all the seam allowances together and turn them towards {under}. \
                 The flounce falls over {over}."
            ),
            (Lang::En, None) => " The flounce stays in between: sew all three layers at once, the two \
                 halves and the flounce. Keep the rest of the flounce away from the needle. Do not \
                 press this seam open: zigzag all the seam allowances together and turn them towards \
                 the half you tacked the flounce to. The flounce falls over the other half."
                .to_owned(),
            (Lang::It, Some([under, over])) => format!(
                " Il volant resta in mezzo: cuci insieme tutti e tre gli strati, {under}, il volant e \
                 {over}. Tieni il resto del volant lontano dall'ago. Questa cucitura non si stira \
                 aperta: fai lo zigzag su tutti i margini insieme e girali verso {under}. Il volant \
                 cade sopra {over}."
            ),
            (Lang::It, None) => " Il volant resta in mezzo: cuci insieme tutti e tre gli strati, le \
                 due met\u{E0} e il volant. Tieni il resto del volant lontano dall'ago. Questa \
                 cucitura non si stira aperta: fai lo zigzag su tutti i margini insieme e girali \
                 verso la met\u{E0} a cui hai imbastito il volant. Il volant cade sopra l'altra \
                 met\u{E0}."
                .to_owned(),
        })
    }
}

pub(super) fn steps(
    meta: &PrintMeta<'_>,
    nest: Option<&Nest<'_>>,
    (pieces, names): (&[PrintPiece<'_>], &[String]),
    seams: &SeamTable,
) -> Steps {
    let lang = meta.lang;
    let sizes = of_sizes(meta, nest);
    let Some(note) = any(meta, nest) else {
        return Steps::default();
    };
    let each = |of: &dyn Fn(&FlounceNote) -> Option<String>| {
        let said = sizes.iter().map(|(size, r)| (*size, r.held().and_then(of)));
        of_some(said, lang)
    };
    let mut made: Vec<String> = [
        each(&|r| join_text(r, lang)),
        each(&|r| Some(rolled_text(r, lang))),
        each(&|r| Some(clip_text(r, lang))),
    ]
    .into_iter()
    .flatten()
    .collect();
    if note.in_seam() {
        made.extend(each(&|r| Some(tack_text(r, (pieces, names), seams, lang))));
        let caught = note.seams.iter().zip(&note.host);
        let caught = caught.map(|(&seam, host)| {
            let sides = seams.seams.get(seam as usize).map(|s| s.sides);
            let twin = sides.is_some_and(|s| s[1].twin);
            let other = sides.and_then(|s| {
                let own = (host.piece, host.edge);
                s.into_iter().find(|s| (s.piece, s.edge) != own)
            });
            let names = other
                .filter(|_| !twin)
                .map(|other| [host.piece, other.piece].map(|p| piece_name(names, p).to_owned()));
            Caught { seam, names }
        });
        return Steps {
            border: Vec::new(),
            caught: caught.collect(),
            before: made,
        };
    }
    made.extend(each(&|r| Some(sew_text(r, pieces, seams, lang))));
    made.extend(each(&|_| Some(finish_text(lang))));
    Steps {
        border: made,
        ..Steps::default()
    }
}

/// The pieces sewn in a row, as every seam is; nothing for one piece with free ends.
fn join_text(note: &FlounceNote, lang: Lang) -> Option<String> {
    let (letter, closed) = (letters(note.label), note.piece.closed);
    let row = match (lang, note.rings() > 1, closed) {
        (_, false, false) => return None,
        (Lang::En, false, true) => format!(
            "Make the flounce, letter {letter}. Sew its two short sides to each other: the flounce is \
             now a closed ring."
        ),
        (Lang::En, true, _) => {
            let last = if closed {
                " Last of all sew the end of the last piece to the start of Flounce 1: the flounce is \
                 now a closed ring. Check first that it is not twisted."
            } else {
                ""
            };
            format!(
                "Make the flounce, letter {letter}. Sew its pieces into a row by their short sides, \
                 in the order of their numbers: each short side says which piece it goes to.{last}"
            )
        }
        (Lang::It, false, true) => format!(
            "Prepara il volant, lettera {letter}. Cuci fra loro i suoi due lati corti: ora il volant \
             \u{E8} un anello chiuso."
        ),
        (Lang::It, true, _) => {
            let last = if closed {
                " Per ultimo cuci la fine dell'ultimo pezzo con l'inizio di Volant 1: il volant \
                 \u{E8} un anello chiuso. Prima controlla che non sia attorcigliato."
            } else {
                ""
            };
            format!(
                "Prepara il volant, lettera {letter}. Cuci i suoi pezzi in fila per i lati corti, \
                 nell'ordine dei numeri: ogni lato corto dice con quale pezzo va.{last}"
            )
        }
    };
    let pair = match (lang, note.pair) {
        (_, false) => "",
        (Lang::En, true) => {
            " Make two flounces: one from the pieces cut like the paper, the other from the mirrored \
             ones."
        }
        (Lang::It, true) => {
            " Fai due volant: uno con i pezzi uguali alla carta, l'altro con quelli in specchio."
        }
    };
    Some(row + pair)
}

/// The rolled hem, while the flounce is still by itself.
fn rolled_text(note: &FlounceNote, lang: Lang) -> String {
    let half = lang::mm(FLOUNCE_HEM_MM / 2.0, lang);
    let square = note.piece.tapered.iter().filter(|t| !**t).count();
    let what = match (lang, note.piece.closed, square) {
        (Lang::En, true, _) => "on the outer curve of the flounce",
        (Lang::En, false, 0) => "on the outer curve of the flounce, from one point to the other",
        (Lang::En, false, 1) => {
            "on the edges of the flounce that stay free: first the straight end marked \"rolled \
             hem\", then the outer curve, all the way to the point"
        }
        (Lang::En, false, _) => {
            "on the edges of the flounce that stay free: first the two ends marked \"rolled \
             hem\", then the outer curve"
        }
        (Lang::It, true, _) => "sulla curva esterna del volant",
        (Lang::It, false, 0) => "sulla curva esterna del volant, da una punta all'altra",
        (Lang::It, false, 1) => {
            "sui bordi del volant che restano liberi: prima l'estremit\u{E0} dritta con scritto \
             \u{AB}orlino\u{BB}, poi la curva esterna, fino in fondo alla punta"
        }
        (Lang::It, false, _) => {
            "sui bordi del volant che restano liberi: prima le due estremit\u{E0} con scritto \
             \u{AB}orlino\u{BB}, poi la curva esterna"
        }
    };
    let past = match (lang, note.piece.tapered.contains(&true)) {
        (_, false) => "",
        (Lang::En, true) => {
            " Do not stop at the point: carry the hem on across the allowance, to the cut edge."
        }
        (Lang::It, true) => {
            " Non fermarti alla punta: continua l'orlino attraverso il margine, fino al bordo \
             tagliato."
        }
    };
    match lang {
        Lang::En => format!(
            "Before you attach the flounce, make a narrow rolled hem {what}. Sew a line of stitches \
             {half} mm from the cut edge. Fold the edge to the wrong side along these stitches and \
             press. Fold it once more by the same amount, so that the fold lies on the dashed line, \
             and press. Sew close to the inner fold. The edge is curved: do a few centimetres at a \
             time and do not pull it.{past}"
        ),
        Lang::It => format!(
            "Prima di attaccare il volant fai un orlino arrotolato {what}. Cuci una riga di punti a \
             {half} mm dal bordo tagliato. Piega il bordo verso il rovescio su questi punti e stira. \
             Piegalo ancora una volta di altrettanto, cos\u{EC} la piega cade sulla linea \
             tratteggiata, e stira. Cuci vicino alla piega interna. Il bordo \u{E8} curvo: fai pochi \
             centimetri alla volta e non tirarlo.{past}"
        ),
    }
}

/// The short edge, that has to open to lie straight.
fn clip_text(note: &FlounceNote, lang: Lang) -> String {
    let stay = lang::mm(STAY_MM, lang);
    let stay = stay.trim_end_matches(".0").trim_end_matches(",0");
    let step = lang::cm(note.piece.snip_step_mm(), lang);
    match lang {
        Lang::En => format!(
            "On the inner curve sew a line of stitches {stay} mm from the cut edge, through the \
             flounce alone: it keeps the fabric from tearing. Then clip the allowance on the thin \
             lines, one every {step}, and stop just before the stitches. Now the curve opens and \
             lies straight."
        ),
        Lang::It => format!(
            "Sulla curva interna cuci una riga di punti a {stay} mm dal bordo tagliato, solo sul \
             volant: evita che la stoffa si strappi. Poi intaglia il margine sulle linee sottili, una \
             ogni {step}, e fermati appena prima dei punti. Ora la curva si apre e si stende dritta."
        ),
    }
}

/// Where the start of a closed flounce goes.
fn start_text(
    note: &FlounceNote,
    pieces: &[PrintPiece<'_>],
    seams: &SeamTable,
    lang: Lang,
) -> String {
    between(note, 0, pieces, seams).map_or_else(String::new, |at| {
        let what = match (lang, note.rings() > 1) {
            (Lang::En, true) => "The start of Flounce 1",
            (Lang::En, false) => "The seam of the flounce",
            (Lang::It, true) => "L'inizio di Volant 1",
            (Lang::It, false) => "La cucitura del volant",
        };
        let to = match (lang, at) {
            (Lang::En, Meets::Centre(_)) => "goes at the",
            (Lang::En, _) => "goes at",
            (Lang::It, Meets::Centre(_)) => "va al",
            (Lang::It, _) => "va alla",
        };
        format!(" {what} {to} {}.", meets_text(at, lang))
    })
}

/// Where the ends of a flounce that starts and ends at an opening go, with a space before.
const fn opening_ends(lang: Lang) -> &'static str {
    match lang {
        Lang::En => {
            " Its two finished ends go at the two edges of the opening, on the dashed lines."
        }
        Lang::It => {
            " Le sue due estremit\u{E0} finite vanno ai due bordi dell'apertura, sulle linee \
             tratteggiate."
        }
    }
}

/// Sewn to a border.
fn sew_text(
    note: &FlounceNote,
    pieces: &[PrintPiece<'_>],
    seams: &SeamTable,
    lang: Lang,
) -> String {
    let (letter, margin) = (letters(note.label), lang::cm(FLOUNCE_INNER_MARGIN_MM, lang));
    let gather = match (lang, note.gathered()) {
        (_, false) => "",
        (Lang::En, true) => "Gather the edge of the garment to the length of the flounce. ",
        (Lang::It, true) => "Arriccia il bordo del capo fino alla lunghezza del volant. ",
    };
    let start = if note.piece.closed {
        start_text(note, pieces, seams, lang)
    } else {
        opening_ends(lang).to_owned()
    };
    let pair = match (lang, note.pair) {
        (_, false) => "",
        (Lang::En, true) => {
            " Do the same on the other side: each flounce goes where all its notches match."
        }
        (Lang::It, true) => {
            " Fai lo stesso dall'altro lato: ogni volant va dove tutte le sue tacche combaciano."
        }
    };
    match lang {
        Lang::En => format!(
            "{gather}Sew {letter} to {letter}: lay the flounce on the right side of the garment, \
             right sides together, so that it lies over the garment and does not hang from it. Put \
             the clipped edge level with the cut edge of the garment and every notch on its notch.\
             {start} Open the clips so that the flounce follows the edge. Sew {margin} from the edge \
             with the flounce on top, catching no folds. Do not press this seam open: zigzag the \
             two seam allowances together.{pair}"
        ),
        Lang::It => format!(
            "{gather}Cuci {letter} con {letter}: appoggia il volant sul dritto del capo, dritto \
             contro dritto, in modo che resti steso sopra il capo e non penda fuori. Metti il bordo \
             con gli intagli pari al bordo tagliato del capo e ogni tacca sulla sua tacca.{start} \
             Apri gli intagli, cos\u{EC} il volant segue il bordo. Cuci a {margin} dal bordo con \
             il volant sopra, senza prendere pieghe. Questa cucitura non si stira aperta: \
             fai lo zigzag sui due margini insieme.{pair}"
        ),
    }
}

fn finish_text(lang: Lang) -> String {
    match lang {
        Lang::En => "Turn the flounce away \
             from the garment and press the allowances towards the garment. From the right side, sew \
             on the garment 2 mm from the seam, through the allowances under it: they stay flat. This \
             edge gets no other hem."
            .to_owned(),
        Lang::It => "Gira il volant in \
             fuori e stira i margini verso il capo. Dal dritto cuci sul capo a 2 mm dalla cucitura, \
             prendendo i margini che stanno sotto: restano piatti. Questo bordo non ha altro orlo."
            .to_owned(),
    }
}

/// The margin of edge `edge` of `print`, from its middle out to the cutting line, mm.
fn margin_mm(print: &PrintPiece<'_>, edge: usize) -> Option<f64> {
    let (mid, _) = edge_middle(print.piece, edge)?;
    let near = print.cut_line.points.windows(2).map(|w| {
        let along = w[1] - w[0];
        let t = (mid - w[0]).dot(along) / along.length_squared().max(1e-12);
        mid.distance(w[0] + along * t.clamp(0.0, 1.0))
    });
    near.reduce(f64::min)
}

/// Where the ends of a flounce caught in a seam go.
fn ends_text(
    note: &FlounceNote,
    pieces: &[PrintPiece<'_>],
    seams: &SeamTable,
    lang: Lang,
) -> String {
    if note.piece.closed {
        return start_text(note, pieces, seams, lang);
    }
    if note.opens {
        return opening_ends(lang).to_owned();
    }
    let mut said = String::new();
    // Which goes up, if the ends say it.
    let up = [false, true].map(|last| end_text(note, last, pieces, lang));
    if let [Some(_), Some(_)] = up {
        said += match lang {
            Lang::En => " The end marked \"top\" goes up.",
            Lang::It => " L'estremit\u{E0} con scritto \u{AB}in alto\u{BB} va in alto.",
        };
    }
    let tapered = note.piece.tapered.iter().filter(|t| **t).count();
    said += match (lang, tapered) {
        (_, 0) => "",
        (Lang::En, 1) => {
            " Put the tip of the pointed end where the dashed lines of the piece cross: the little \
             piece past the tip stays in the allowance, so the seam catches the point."
        }
        (Lang::En, _) => {
            " Put the tip of each pointed end where the dashed lines of the piece cross: the little \
             piece past the tip stays in the allowance, so the seam catches the point."
        }
        (Lang::It, 1) => {
            " Metti la punta dove le linee tratteggiate del pezzo si incrociano: il pezzetto oltre la \
             punta resta nel margine, cos\u{EC} la cucitura la prende."
        }
        (Lang::It, _) => {
            " Metti ogni punta dove le linee tratteggiate del pezzo si incrociano: il pezzetto oltre \
             la punta resta nel margine, cos\u{EC} la cucitura la prende."
        }
    };
    said += match (lang, tapered) {
        (_, 2..) => "",
        (Lang::En, 1) => {
            " The straight end stops on the dashed line that crosses this seam, not at the cut edge."
        }
        (Lang::En, _) => {
            " The two finished ends stop on the dashed lines that cross this seam, not at the cut \
             edge."
        }
        (Lang::It, 1) => {
            " L'estremit\u{E0} dritta si ferma sulla linea tratteggiata che attraversa questa \
             cucitura, non al bordo tagliato."
        }
        (Lang::It, _) => {
            " Le due estremit\u{E0} finite si fermano sulle linee tratteggiate che attraversano questa \
             cucitura, non al bordo tagliato."
        }
    };
    said
}

/// Tacked to one side of a seam.
fn tack_text(
    note: &FlounceNote,
    (pieces, names): (&[PrintPiece<'_>], &[String]),
    seams: &SeamTable,
    lang: Lang,
) -> String {
    let letter = letters(note.label);
    let on = list(&on_pieces(note.host.iter().map(|h| h.piece), names), lang);
    let own = note.seams.iter();
    let own = own.filter_map(|&s| seams.seams.get(s as usize));
    let mut own: Vec<_> = own.collect();
    own.sort_unstable_by_key(|s| s.label);
    let twin = own.iter().any(|s| s.sides[1].twin);
    let own: Vec<String> = own.iter().map(|s| letters(s.label).to_string()).collect();
    let seam = list(&own, lang);
    let gather = match (lang, note.gathered()) {
        (_, false) => String::new(),
        (Lang::En, true) => {
            format!(" First gather that edge of {on} to the length of the flounce.")
        }
        (Lang::It, true) => {
            format!(" Prima arriccia quel bordo di {on} fino alla lunghezza del volant.")
        }
    };
    let which = match (lang, twin, note.pair) {
        (Lang::En, true, _) => " Use the half that, right side up, looks like the paper.",
        (Lang::It, true, _) => {
            " Usa la met\u{E0} che, con il dritto in su, \u{E8} uguale alla carta."
        }
        (Lang::En, false, true) => {
            " Do this on both sides of the body: each flounce goes where all its notches match."
        }
        (Lang::It, false, true) => {
            " Fallo sui due lati del corpo: ogni volant va dove tutte le sue tacche combaciano."
        }
        (_, false, false) => "",
    };
    // With another margin the cut edges are not level: the seam lines are.
    let margins = note.host.iter().filter_map(|h| {
        let print = pieces.get(h.piece as usize)?;
        margin_mm(print, h.edge as usize)
    });
    let widest = margins.fold(0.0, f64::max);
    let by = widest - FLOUNCE_INNER_MARGIN_MM;
    let level = if by.abs() < 0.5 {
        match lang {
            Lang::En => "Put the clipped edge level with the cut edge",
            Lang::It => "Metti il bordo con gli intagli pari al bordo tagliato",
        }
        .to_owned()
    } else {
        let by = lang::cm(by.abs(), lang);
        match (lang, widest > FLOUNCE_INNER_MARGIN_MM) {
            (Lang::En, true) => format!("Put the clipped edge {by} in from the cut edge"),
            (Lang::En, false) => format!("Let the clipped edge stick out {by} past the cut edge"),
            (Lang::It, true) => {
                format!("Metti il bordo con gli intagli {by} pi\u{F9} in dentro del bordo tagliato")
            }
            (Lang::It, false) => {
                format!("Fai sporgere il bordo con gli intagli di {by} oltre il bordo tagliato")
            }
        }
    };
    let ends = ends_text(note, pieces, seams, lang);
    let stay = lang::mm(STAY_MM, lang);
    let stay = stay.trim_end_matches(".0").trim_end_matches(",0");
    match lang {
        Lang::En => {
            let word = lang::pick(own.len(), "seam", "seams");
            format!(
                "Tack the flounce to {on} before you sew {word} {seam}.{which}{gather} Lay the \
                 flounce on the right side of {on}, right sides together, edge {letter} along edge \
                 {letter}, so that it lies over the piece and does not hang from it. {level}, so that \
                 the dashed lines lie on each other, and every notch on its notch.{ends} Open the \
                 clips so that the flounce follows the edge. Pin, and tack with long stitches {stay} \
                 mm from the edge of the flounce."
            )
        }
        Lang::It => {
            let word = lang::pick(own.len(), "la cucitura", "le cuciture");
            format!(
                "Imbastisci il volant su {on} prima di cucire {word} {seam}.{which}{gather} Appoggia \
                 il volant sul dritto di {on}, dritto contro dritto, bordo {letter} su bordo \
                 {letter}, in modo che resti steso sopra il pezzo e non penda fuori. {level}, cos\u{EC} \
                 le linee tratteggiate combaciano, e ogni tacca sulla sua tacca.{ends} Apri gli \
                 intagli, cos\u{EC} il volant segue il bordo. Ferma con gli spilli e imbastisci a \
                 punti lunghi a {stay} mm dal bordo del volant."
            )
        }
    }
}
