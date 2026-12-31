//! The waistbands on the print (M8-T16): the piece as whoever sews for the first time needs it,
//! what the cover says of it and the steps that sew it on.
//!
//! [`Bands`] is what the core knows of them, for one size. A garment without any prints as it
//! did, byte for byte.
//!
//! - **On the piece** ([`dress`]): the line it is folded along, dashed, with "fold"; its letter
//!   beside the edge sewn to the garment, once for each stretch of about a sheet; what each
//!   notch meets; where the garment ends and the overlap starts; its name, along it. Every word
//!   is whole on one sheet, off every line and every other word, or left out.
//! - **On the garment**: the same letter on every edge it is sewn to ([`letters_on`]).
//! - **On the cover**: the finished size and what to buy, or why there is none ([`section`]);
//!   how it is sewn on, after the seams and the zips and before the hem ([`steps`]).
//!
//! # Sizes nested
//!
//! The left ends and the long sides of the sizes are the same lines, so they are drawn once, on
//! the largest. Every other size is the line where it ends, in its own dashes and with its
//! number ([`end_labels`], [`draw_layer`]), and its notches, each with the number of the size.
//!
//! A zip can get to the waist at one size and stop below it at another: the band has an overlap
//! at the first and is a ring at the second. The piece is one all the same, since both start at
//! the left end; what is said of it is made for each size, and the sizes that differ have their
//! own words, as for the zips ([`by_sizes`]).
//!
//! A band can be cut in more parts at one size than at another, or at another point, or be at
//! some sizes only. The sizes that cut it alike have one drawing, nested as above, on the one
//! that is longest, and the others another, each with the sizes it is for in its name
//! ([`strips`], D189).

use crate::lang::{self, Lang};
use glam::DVec2;
use mou_pattern::outline::PatternPiece;
use mou_pattern::seams::letters;
use mou_pattern::sheet::{PrintPiece, Sheet, Turn};

use super::canvas::{Align, Canvas, PT_PER_MM};
use super::centre::one_sheet;
use super::elastic::{ElasticNote, ElasticRefusal};
use super::fly::{BUTTON_MM, HOLE_MM};
use super::text::{self, Font};
use super::zip::{and, by_sizes, for_sizes, groups, sizes_text};
use super::{
    COVER_WIDTH_MM, CUT_MM, Flow, LETTER_INSET_MM, NOTCH_MM, Nest, OpeningMark, PieceInfo,
    PrintMeta, SIZE_LABEL_PT, boxes_meet, cuff, draw_notch, edge_letter, elastic, piece_name,
    place, reading_angle, size_dash, turned,
};

/// What a notch of a band meets on the garment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BandMeets {
    /// The end of the garment at the opening.
    Opening,
    CentreFront,
    CentreBack,
    /// The seam with this letter (`mou_pattern::seams::letters`).
    Seam(u32),
    /// Another part of the band.
    Joint,
}

/// A point of a band that meets one of the garment.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BandNotch {
    /// From the left end of the seam line of its part, mm.
    pub at_mm: f64,
    /// It is an end of the seam line: there is no notch.
    pub corner: bool,
    pub meets: BandMeets,
}

/// A piece to cut of a band. Its outline is a rectangle: edge 0 is the one sewn to the garment,
/// from the left end to the right one, edge 1 the right end.
#[derive(Debug, Clone, PartialEq)]
pub struct BandPart {
    /// The line it is folded along, in the frame of the piece.
    pub fold: [DVec2; 2],
    /// From left to right.
    pub notches: Vec<BandNotch>,
}

/// The margin of a band but where it is sewn to the garment, mm; there too, unless the garment
/// has another.
const SIDE_MARGIN_MM: f64 = mou_pattern::band::BAND_ALLOWANCE_MM;

/// What a finished band is higher than the margins inside it, at least, mm.
const TRIM_ROOM_MM: f64 = 3.0;

/// A waistband.
#[derive(Debug, Clone, PartialEq)]
pub struct Band {
    /// The same band has the same number at every size, and they are in its order.
    pub id: u32,
    /// Its letter, on it and on the garment.
    pub label: u32,
    /// Height, finished, mm.
    pub height_mm: f64,
    /// Length of the border it is sewn to, mm, and what it has beyond it (0: it is a ring).
    pub ring_mm: f64,
    pub overlap_mm: f64,
    /// The part of `overlap_mm` at the left end, mm: at a buttoned centre the band goes past it
    /// as much at both ends; over a fly it is all of it; else 0.
    pub lap_mm: f64,
    /// Where the opening it starts at is: a centre or a seam. None for a ring.
    pub opens: Option<BandMeets>,
    /// Other openings reach its border, which it is sewn over.
    pub others: bool,
    /// The least and the widest margin of the edges of the garment it is sewn to, mm. The band
    /// has the widest there, and [`SIDE_MARGIN_MM`] on its other sides.
    pub margins_mm: [f64; 2],
    /// The border is too curved for a straight band.
    pub better_shaped: bool,
    /// It can also be cut across the fabric (`mou_pattern::sheet::fits_across`, every part):
    /// the interfacing keeps it from stretching. Otherwise only along it.
    pub across: bool,
    pub parts: Vec<BandPart>,
    /// The edges of the garment it is sewn to: print piece and edge.
    pub edges: Vec<(u32, u32)>,
    /// It is the cuff of a sleeve (M10), and what only that has; `None`: a waistband.
    pub cuff: Option<CuffNote>,
}

/// What a cuff has beside a waistband. Its opening, if it has one, is [`Band::opens`].
#[derive(Debug, Clone, PartialEq)]
pub struct CuffNote {
    /// The garment has the sleeve on both sides: it is cut twice.
    pub pair: bool,
    /// The end of the seam of the sleeve left open for the hand; `None` where it passes.
    pub opening: Option<CuffOpening>,
}

/// The end of the seam of a sleeve left open above its cuff.
#[derive(Debug, Clone, PartialEq)]
pub struct CuffOpening {
    /// The seam, as [`BandMeets::Seam`] says it.
    pub seam: u32,
    /// How much of it stays open, mm.
    pub mm: f64,
    /// Where the sewing stops, on each side of the seam.
    pub marks: Vec<OpeningMark>,
    /// The print piece its front edge is of; `None` where both edges are of one piece.
    pub front: Option<u32>,
}

/// Why the end of a sleeve has not the cuff that was asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CuffRefusal {
    /// The line is not the end of a sleeve.
    NotSleeve,
    /// It has another cuff.
    Taken,
    /// A slit starts from it.
    Slit,
    /// It has the flounce.
    Flounce,
    /// The hand does not pass, and the seam of the sleeve is too short to be left open.
    NoSeam,
    /// Shorter than 15 cm.
    Length,
}

impl CuffRefusal {
    /// Why, in a sentence.
    pub const fn text(self, lang: Lang) -> &'static str {
        match lang {
            Lang::En => match self {
                Self::NotSleeve => "That line is not the end of a sleeve: a cuff is sewn there.",
                Self::Taken => "That end of the sleeve already has a cuff.",
                Self::Slit => {
                    "A slit starts from that edge, and the cuff would close it: keep one of the two."
                }
                Self::Flounce => "The flounce is sewn here already.",
                Self::NoSeam => {
                    "The hand does not go through and the sleeve seam is too short to leave open: \
                     widen the end of the sleeve."
                }
                Self::Length => "Too short for a cuff: at least 15 cm.",
            },
            Lang::It => match self {
                Self::NotSleeve => {
                    "Quella linea non \u{E8} il fondo di una manica: il polsino si cuce l\u{EC}."
                }
                Self::Taken => "Quel fondo manica ha gi\u{E0} un polsino.",
                Self::Slit => {
                    "Da quel bordo parte uno spacco, e il polsino lo chiuderebbe: tieni uno dei due."
                }
                Self::Flounce => "Qui \u{E8} gi\u{E0} cucito il volant.",
                Self::NoSeam => {
                    "La mano non passa e la cucitura della manica \u{E8} troppo corta per restare \
                     aperta: allarga il fondo della manica."
                }
                Self::Length => "Troppo corto per un polsino: almeno 15 cm.",
            },
        }
    }
}

/// Why a border has not the band that was asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BandRefusal {
    NotClosed,
    /// It does not go round the body.
    NotAround,
    /// The line is a seam, not a border.
    Sewn,
    /// The border has another band.
    Taken,
    /// Too short or too long.
    Length,
    /// A slit starts from the border.
    Slit,
}

/// The waistbands and the cuffs of a garment at one size.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Bands {
    /// Their parts are the last pieces given to the writer, band after band.
    pub bands: Vec<Band>,
    pub refused: Vec<BandRefusal>,
    /// The cuffs that are not there (M10), by [`Band::id`].
    pub refused_cuffs: Vec<(u32, CuffRefusal)>,
    /// The elastics (M11). That of a waist has its casing among `bands`.
    pub elastics: Vec<ElasticNote>,
    pub refused_elastics: Vec<ElasticRefusal>,
}

impl Bands {
    /// No band.
    pub const NONE: Self = Self {
        bands: Vec::new(),
        refused: Vec::new(),
        refused_cuffs: Vec::new(),
        elastics: Vec::new(),
        refused_elastics: Vec::new(),
    };

    /// How many pieces they are cut in.
    pub(super) fn part_count(&self) -> usize {
        self.bands.iter().map(|b| b.parts.len()).sum()
    }

    pub(super) fn by_id(&self, id: u32) -> Option<&Band> {
        self.bands.iter().find(|b| b.id == id)
    }

    /// Print piece `i` of `count`, if it is of a band: the band, and which part.
    fn part_of(&self, i: usize, count: usize) -> Option<(&Band, usize)> {
        let mut k = i.checked_sub(count.checked_sub(self.part_count())?)?;
        for band in &self.bands {
            if k < band.parts.len() {
                return Some((band, k));
            }
            k -= band.parts.len();
        }
        None
    }
}

/// How many to cut of every piece of a band.
pub(super) const fn copies(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "Cut 1 + 1 in fusible interfacing",
        Lang::It => "Tagliare 1 + 1 in tela adesiva",
    }
}

/// [`copies`] of print piece `i` of `count`, which is of a band: a cuff has its own.
pub(super) fn copies_at(
    meta: &PrintMeta<'_>,
    nest: Option<&Nest<'_>>,
    i: usize,
    count: usize,
) -> &'static str {
    match base_part(meta, nest, i, count) {
        Some((band, _)) if meta.bands.is_casing(band.id) => elastic::copies(meta.lang),
        Some((band, _)) => cuff::copies(&of_sizes(meta, nest), band.id, meta.lang),
        None => copies(meta.lang),
    }
}

impl Band {
    /// What the parts but the last meet along the garment, up to the joint each ends at: the
    /// sizes that cut it at the same points have the same. A seam the garment has twice is met
    /// twice, so its place in the row counts.
    pub(super) fn way(&self) -> Vec<Vec<BandMeets>> {
        let along = |p: &BandPart| p.notches.iter().skip(1).map(|n| n.meets).collect();
        let rest = self.parts.split_last().map_or(&[][..], |(_, rest)| rest);
        rest.iter().map(along).collect()
    }

    /// Turned up inside it, the margins it is sewn on with would come out of it.
    pub(super) fn trims(&self) -> bool {
        self.margins_mm[1] > self.height_mm - TRIM_ROOM_MM
    }

    fn part_len_mm(&self, part: usize) -> f64 {
        let fold = self.parts.get(part).map(|p| p.fold);
        fold.map_or(0.0, |[a, b]| a.distance(b))
    }
}

/// A piece to cut of a band in a nested print: a part of it at the sizes that cut it alike.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BandStrip {
    /// [`Band::id`].
    pub band: u32,
    /// Which part of it.
    pub part: usize,
    /// For each layer, which of the parts of all its bands this is; `None`: not at that size.
    pub at: Vec<Option<usize>>,
    /// The layer where it is longest, the largest size of these: it is drawn whole, and the
    /// others lie on it.
    pub base: usize,
}

impl BandStrip {
    fn whole(&self) -> bool {
        self.at.iter().all(Option::is_some)
    }
}

/// The pieces the bands of a nested print are cut in, `layers` those of each size from the
/// largest: they come after the pieces of the garment, and a layer has at each either the part
/// [`BandStrip::at`] says or a piece with no outline. If every size has the same bands cut alike,
/// they are the parts of each, in their order.
pub fn strips(layers: &[&Bands]) -> Vec<BandStrip> {
    let mut out = Vec::new();
    for id in ids(layers.iter().copied()) {
        let way_of = |of: &Bands| of.by_id(id).map(Band::way);
        let mut ways: Vec<Vec<Vec<BandMeets>>> = Vec::new();
        for way in layers.iter().filter_map(|of| way_of(of)) {
            if !ways.contains(&way) {
                ways.push(way);
            }
        }
        for way in ways {
            let held: Vec<bool> = layers
                .iter()
                .map(|of| way_of(of).as_ref() == Some(&way))
                .collect();
            for part in 0..=way.len() {
                let at = layers.iter().zip(&held).map(|(of, held)| {
                    let before = of.bands.iter().take_while(|b| b.id != id);
                    let before: usize = before.map(|b| b.parts.len()).sum();
                    held.then_some(before + part)
                });
                let long = |k: usize| layers[k].by_id(id).map_or(0.0, |b| b.part_len_mm(part));
                let held = (0..layers.len()).filter(|&k| held[k]);
                // Of those alike the largest size, which has the plain line.
                let base = held.reduce(|a, b| if long(b) > long(a) + ALIKE_MM { b } else { a });
                out.push(BandStrip {
                    band: id,
                    part,
                    at: at.collect(),
                    base: base.unwrap_or(0),
                });
            }
        }
    }
    out
}

/// Gives a band the same letter at every size, from `from` on: a size without one of them would
/// have the letter of another on it.
pub fn same_letters(layers: &mut [Bands], from: u32) {
    let ids = ids(layers.iter());
    for band in layers.iter_mut().flat_map(|of| &mut of.bands) {
        band.label = (from..)
            .zip(&ids)
            .find(|(_, id)| **id == band.id)
            .map_or(band.label, |(l, _)| l);
    }
}

/// The bands of any of `all`, in their order.
fn ids<'a>(all: impl Iterator<Item = &'a Bands>) -> Vec<u32> {
    let mut out: Vec<u32> = all.flat_map(|of| &of.bands).map(|b| b.id).collect();
    out.sort_unstable();
    out.dedup();
    out
}

/// Every band of a nested print, each as the first size that has it has it.
pub(super) fn every(layers: &[&Bands]) -> Bands {
    let first = |id| layers.iter().find_map(|of| of.by_id(id)).cloned();
    let mut elastics: Vec<ElasticNote> = Vec::new();
    for own in layers.iter().flat_map(|of| &of.elastics) {
        if elastics.iter().all(|e| e.id != own.id) {
            elastics.push(own.clone());
        }
    }
    Bands {
        bands: ids(layers.iter().copied())
            .into_iter()
            .filter_map(first)
            .collect(),
        refused: Vec::new(),
        refused_cuffs: Vec::new(),
        elastics,
        refused_elastics: Vec::new(),
    }
}

/// How many of the pieces of the print, the last ones, are of bands.
pub(super) fn strip_count(bands: &Bands, nest: Option<&Nest<'_>>) -> usize {
    nest.map_or_else(|| bands.part_count(), |n| n.strips.len())
}

/// The strip print piece `i` of a nested print is, if it is of a band.
fn strip_of<'n>(nest: &'n Nest<'_>, i: usize) -> Option<&'n BandStrip> {
    let count = nest.layers.first()?.pieces.len();
    nest.strips
        .get(i.checked_sub(count.checked_sub(nest.strips.len())?)?)
}

/// Whether print piece `i` of a nested print is of a band.
pub(super) fn is_strip(nest: &Nest<'_>, i: usize) -> bool {
    strip_of(nest, i).is_some()
}

/// The band print piece `i` is of at layer `k` of a nested print, and which part.
fn part_at<'a>(nest: &Nest<'a>, k: usize, i: usize) -> Option<(&'a Band, usize)> {
    let strip = strip_of(nest, i)?;
    (*strip.at.get(k)?)?;
    Some((nest.bands.get(k)?.by_id(strip.band)?, strip.part))
}

/// The sizes strip `strip` is for, if not all of them, from the smallest.
fn own_sizes(nest: &Nest<'_>, strip: &BandStrip) -> Option<Vec<u32>> {
    let held = nest.sizes.iter().zip(&strip.at);
    let mut on: Vec<u32> = held
        .filter(|(_, at)| at.is_some())
        .map(|(s, _)| *s)
        .collect();
    on.sort_unstable();
    (!strip.whole()).then_some(on)
}

/// What the cover calls the pieces that are not for every size: "Waistband 1 of 2, size IT 44".
pub(super) fn name_sizes(names: &mut [String], nest: &Nest<'_>, lang: Lang) {
    for (i, name) in names.iter_mut().enumerate() {
        if let Some(on) = strip_of(nest, i).and_then(|strip| own_sizes(nest, strip)) {
            *name = format!("{name}, {}", sizes_text(&on, lang));
        }
    }
}

/// The letters of the bands on the edges of print piece `i` they are sewn to, as
/// `super::seam_letters`.
pub(super) fn letters_on(
    bands: &Bands,
    i: usize,
    piece: &PatternPiece,
    place: (DVec2, Turn),
) -> Vec<(DVec2, f64, String)> {
    let mut out = Vec::new();
    for band in &bands.bands {
        let mine = band.edges.iter().filter(|(p, _)| *p as usize == i);
        out.extend(mine.filter_map(|&(_, e)| edge_letter(piece, e as usize, band.label, place)));
    }
    out
}

// --- On the piece --------------------------------------------------------------------------------

/// Between a word and anything else, mm.
const CLEAR_MM: f64 = 0.8;
/// The words of the notches, of the fold and of the overlap, pt.
const WORD_PT: f64 = 8.0;
/// The notches of nested sizes, across the band: the largest size and the smallest, pt.
const NESTED_PT: [f64; 4] = [7.5, 6.5, 5.5, 5.0];
/// Sizes this near each other are cut at the same line, mm: those of a wrist, which hardly grows.
const ALIKE_MM: f64 = 1.0;
/// The numbers of the sizes that end this near one another go one after the other along the line, mm.
const CROWD_MM: f64 = 4.0;
/// How far apart they are, mm, and at least.
const APART_MM: f64 = 8.0;
const APART_LEAST_MM: f64 = 4.2;
/// The first line of words from the edge that is sewn, mm.
const NEAR_MM: f64 = 3.2;
/// The letter and "fold" come once in about this length, mm: once a sheet of A4.
const EVERY_MM: f64 = 250.0;
/// The fold line: width and dashes, mm. Longer than those of the seam line.
const FOLD_MM: f64 = 0.25;
const FOLD_DASH_MM: [f64; 2] = [5.0, 3.0];
/// The least grain line worth drawing, mm.
const GRAIN_LEAST_MM: f64 = 40.0;

/// A word in the plane.
struct Word {
    font: Font,
    size: f64,
    at: DVec2,
    angle: f64,
    text: String,
    area: [DVec2; 2],
}

/// What a band has on it besides what every piece has, in the plane.
pub(super) struct Marks {
    fold: [DVec2; 2],
    words: Vec<Word>,
    /// The layer of a nested print it is drawn as.
    pub(super) layer: usize,
    /// The buttonhole and the button of a cuff.
    hole: Vec<[DVec2; 2]>,
    button: Vec<DVec2>,
    /// What its grain line says: as the cover does ([`either_way`]).
    pub(super) grain: &'static str,
}

/// A part of a band in the plane: `s` runs along it, from its left end, and `up` across it,
/// from the edge sewn to the garment.
#[derive(Clone, Copy)]
struct Strip {
    origin: DVec2,
    along: DVec2,
    up: DVec2,
    len: f64,
    /// Height of the finished band: half of the piece.
    half: f64,
}

impl Strip {
    fn new(piece: &PatternPiece, (at, turn): (DVec2, Turn)) -> Option<Self> {
        if piece.edges.len() < 2 {
            return None;
        }
        let ends = |e: usize| {
            let points = piece.edge_points(e);
            let [a, b] = [points.first()?, points.last()?].map(|&p| turn.apply(p) + at);
            let len = a.distance(b);
            (len.is_finite() && len > 0.0).then(|| (a, (b - a) / len, len))
        };
        let ((origin, along, len), (_, up, high)) = (ends(0)?, ends(1)?);
        Some(Self {
            origin,
            along,
            up,
            len,
            half: high / 2.0,
        })
    }

    fn at(&self, s: f64, up: f64) -> DVec2 {
        self.origin + self.along * s + self.up * up
    }

    /// Where a point of the plane is along it and across it.
    fn read(&self, p: DVec2) -> [f64; 2] {
        [
            (p - self.origin).dot(self.along),
            (p - self.origin).dot(self.up),
        ]
    }

    fn area(&self, [s, up]: [f64; 2], [half_s, half_up]: [f64; 2]) -> [DVec2; 2] {
        let (a, b) = (
            self.at(s - half_s, up - half_up),
            self.at(s + half_s, up + half_up),
        );
        [a.min(b), a.max(b)]
    }
}

/// The words of a part, placed one after the other.
struct Room<'a> {
    strip: Strip,
    sheet: &'a Sheet,
    busy: Vec<[DVec2; 2]>,
    words: Vec<Word>,
}

/// A word to place.
struct Say<'a> {
    font: Font,
    size: f64,
    text: &'a str,
    /// Reads across the band.
    across: bool,
}

impl Say<'_> {
    /// Half its size, along the band and across it, mm.
    fn half(&self) -> [f64; 2] {
        let long = text::width(self.font, self.size, self.text) / PT_PER_MM / 2.0;
        // Below the base line too.
        let high = f64::midpoint(text::CAP_HEIGHT, 0.2) * self.size / PT_PER_MM;
        if self.across {
            [high, long]
        } else {
            [long, high]
        }
    }
}

impl Room<'_> {
    fn free(&self, spot: [f64; 2], half: [f64; 2]) -> bool {
        let [s, up] = spot;
        if s - half[0] < CLEAR_MM
            || s + half[0] > self.strip.len - CLEAR_MM
            || up - half[1] < CLEAR_MM
            || up + half[1] > 2.0 * self.strip.half - CLEAR_MM
        {
            return false;
        }
        let area = self.strip.area(spot, half.map(|h| h + CLEAR_MM));
        one_sheet(self.sheet, area) && !self.busy.iter().any(|b| boxes_meet(*b, area))
    }

    /// The free place for a box of half size `half` nearest to `s`, at most `slack` mm from it
    /// along the band, on the first of the lines `ups` that has one.
    fn spot(&self, s: f64, slack: f64, ups: &[f64], half: [f64; 2]) -> Option<[f64; 2]> {
        let mut by = 0.0;
        while by <= slack {
            for &up in ups {
                let both = [[s - by, up], [s + by, up]];
                if let Some(spot) = both.into_iter().find(|&spot| self.free(spot, half)) {
                    return Some(spot);
                }
            }
            by += 1.0;
        }
        None
    }

    /// Writes a word at the nearest free place, see [`Room::spot`]. `false` if there is none.
    fn say(&mut self, say: &Say<'_>, s: f64, slack: f64, ups: &[f64]) -> bool {
        let half = say.half();
        let Some(spot) = self.spot(s, slack, ups, half) else {
            return false;
        };
        self.put(say, spot, half);
        true
    }

    fn put(&mut self, say: &Say<'_>, spot: [f64; 2], half: [f64; 2]) {
        let dir = if say.across {
            self.strip.up
        } else {
            self.strip.along
        };
        let area = self.strip.area(spot, half);
        self.busy.push(area);
        self.words.push(Word {
            font: say.font,
            size: say.size,
            at: self.strip.at(spot[0], spot[1]),
            angle: reading_angle(dir, Turn::Quarter),
            text: say.text.to_owned(),
            area,
        });
    }

    /// The same word all along the part, once in about [`EVERY_MM`].
    fn repeat(&mut self, say: &Say<'_>, ups: &[f64]) {
        let count = (self.strip.len / EVERY_MM).ceil().clamp(1.0, 100.0);
        let step = self.strip.len / count;
        let mut k = 0.5;
        while k < count {
            // Beside the middle, where the name goes.
            let s = k * step;
            self.say(say, s, step / 2.0, ups);
            k += 1.0;
        }
    }

    /// The name of the piece, its size and its copies, on the half that shows; where the sheets
    /// leave no room there, on the other.
    fn name(&mut self, lines: &[(Font, f64, &str)]) {
        let shown = [0.5, 0.55, 0.6, 0.65, 0.45, 0.4];
        if !self.name_on(lines, &shown, 0.0) {
            self.name_on(lines, &[0.25, 0.3, 0.2, 0.75, 0.7, 0.8], 1.0);
        }
    }

    /// [`Room::name`] on the half that starts `from` halves up; `false` if there is no room.
    fn name_on(&mut self, lines: &[(Font, f64, &str)], places: &[f64], from: f64) -> bool {
        let half = self.strip.half;
        for scale in [1.0, 0.85, 0.7, 0.55, 0.45] {
            let high: f64 = lines.iter().map(|l| l.1 * scale * 1.3 / PT_PER_MM).sum();
            let long = lines
                .iter()
                .map(|(font, size, said)| text::width(*font, size * scale, said) / PT_PER_MM)
                .fold(0.0, f64::max);
            let ups: Vec<f64> = places
                .iter()
                .map(|k| k * half)
                .filter(|up| up + high / 2.0 < half - CLEAR_MM)
                .filter(|up| {
                    // Off the fold and the grain line, which is in the middle of that half.
                    let clear = high / 2.0 + CLEAR_MM;
                    from <= 0.0 || *up > clear && (up - 0.5 * half).abs() > clear
                })
                .map(|up| from * half + up)
                .collect();
            let size = [long / 2.0 + 2.0, high / 2.0];
            let Some([s, up]) = self.spot(self.strip.len / 2.0, self.strip.len / 2.0, &ups, size)
            else {
                continue;
            };
            let mut top = up + high / 2.0;
            for (font, size, said) in lines {
                let step = size * scale * 1.3 / PT_PER_MM;
                let say = Say {
                    font: *font,
                    size: size * scale,
                    text: said,
                    across: false,
                };
                self.put(&say, [s, top - step / 2.0], say.half());
                top -= step;
            }
            self.busy.push(self.strip.area([s, up], size));
            return true;
        }
        false
    }

    /// The grain line on the half turned in, in the plane, short of `end`: cut shorter until
    /// its word is whole on one sheet.
    fn grain(&self, end: f64, word: &str) -> [DVec2; 2] {
        let up = 1.5 * self.strip.half;
        let inset = 20.0_f64.min(0.25 * end);
        let (from, mut to) = (inset, end - inset);
        // As `draw_grain` puts the word: beside the line, on either side of it here.
        let half = [text::width(Font::Regular, 7.0, word) / PT_PER_MM / 2.0, 4.0];
        let whole = [from, to];
        while to - from >= GRAIN_LEAST_MM {
            if self.free([f64::midpoint(from, to), up], half) {
                return [self.strip.at(from, up), self.strip.at(to, up)];
            }
            to -= 2.0;
        }
        whole.map(|s| self.strip.at(s, up))
    }
}

/// Whether band `id` can be cut across the fabric at every size that has it.
pub(super) fn either_way(sizes: &[(Option<u32>, &Bands)], id: u32) -> bool {
    let mut held = sizes.iter().filter_map(|(_, of)| of.by_id(id));
    held.all(|b| b.across)
}

fn grain_word(either_way: bool, lang: Lang) -> &'static str {
    match (lang, either_way) {
        (Lang::En, true) => "grainline: lengthwise or crosswise",
        (Lang::En, false) => "grainline: lengthwise only",
        (Lang::It, true) => "drittofilo: per il lungo o di traverso",
        (Lang::It, false) => "drittofilo: solo per il lungo",
    }
}

/// The word along the line a band is folded on; the steps name the line with it.
const fn fold_word(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "fold",
        Lang::It => "piega",
    }
}

/// What is written beside a notch; the steps name the end of the garment with it.
pub(super) fn meets_text(meets: BandMeets, lang: Lang) -> String {
    match (lang, meets) {
        (Lang::En, BandMeets::Opening) => "end of garment".to_owned(),
        (Lang::En, BandMeets::CentreFront) => "centre front".to_owned(),
        (Lang::En, BandMeets::CentreBack) => "centre back".to_owned(),
        (Lang::En, BandMeets::Seam(label)) => format!("seam {}", letters(label)),
        (Lang::En, BandMeets::Joint) => "join".to_owned(),
        (Lang::It, BandMeets::Opening) => "fine del capo".to_owned(),
        (Lang::It, BandMeets::CentreFront) => "centro davanti".to_owned(),
        (Lang::It, BandMeets::CentreBack) => "centro dietro".to_owned(),
        (Lang::It, BandMeets::Seam(label)) => format!("cucitura {}", letters(label)),
        (Lang::It, BandMeets::Joint) => "giunta".to_owned(),
    }
}

/// The band print piece `i` of `count` is of, at the size it is drawn at, and which part.
fn base_part<'a>(
    meta: &PrintMeta<'a>,
    nest: Option<&Nest<'a>>,
    i: usize,
    count: usize,
) -> Option<(&'a Band, usize)> {
    match nest {
        Some(nest) => part_at(nest, strip_of(nest, i)?.base, i),
        None => meta.bands.part_of(i, count),
    }
}

/// Whether print piece `i` of `count` is a cuff.
pub(super) fn is_cuff(
    meta: &PrintMeta<'_>,
    nest: Option<&Nest<'_>>,
    i: usize,
    count: usize,
) -> bool {
    base_part(meta, nest, i, count).is_some_and(|(band, _)| band.cuff.is_some())
}

/// Whether print piece `i` of `count` is of the casing of an elastic.
pub(super) fn is_casing(
    meta: &PrintMeta<'_>,
    nest: Option<&Nest<'_>>,
    i: usize,
    count: usize,
) -> bool {
    base_part(meta, nest, i, count).is_some_and(|(band, _)| meta.bands.is_casing(band.id))
}

/// What a strip has on it for its overlap: of the sizes it is for, `own` if not all.
fn strip_ends(meta: &PrintMeta<'_>, nest: &Nest<'_>, own: Option<&[u32]>, id: u32) -> Vec<String> {
    let mut of = of_sizes(meta, Some(nest));
    of.retain(|(size, _)| own.is_none_or(|own| size.is_some_and(|s| own.contains(&s))));
    nested_overlap(&of, id, meta.lang)
}

/// The buttonhole and the button of a cuff. The buttonhole is at the same place at every size, the
/// button where each ends: of a `nested` print it is not drawn.
fn fastenings(band: &Band, strip: Strip, nested: bool) -> (Vec<[DVec2; 2]>, Vec<DVec2>) {
    let Some((hole, button)) = cuff::fastening(band, strip.len) else {
        return (Vec::new(), Vec::new());
    };
    let at = |s: f64| strip.at(s, 0.5 * strip.half);
    let hole = (!nested || band.lap_mm <= 0.0).then(|| hole.map(at));
    let button = (!nested).then(|| at(button));
    (hole.into_iter().collect(), button.into_iter().collect())
}

/// Puts on the pieces of the bands what they have of their own, in place of the name, the
/// letters and the grain line of a piece of the garment.
pub(super) fn dress(
    infos: &mut [PieceInfo],
    pieces: &[PrintPiece<'_>],
    names: &[String],
    sheet: &Sheet,
    meta: &PrintMeta<'_>,
    nest: Option<&Nest<'_>>,
) {
    let count = pieces.len();
    for (i, info) in infos.iter_mut().enumerate() {
        let Some((band, part)) = base_part(meta, nest, i, count) else {
            continue;
        };
        let strip = nest.and_then(|nest| Some((nest, strip_of(nest, i)?)));
        let base = strip.map_or(0, |(_, strip)| strip.base);
        let own = strip.and_then(|(nest, strip)| own_sizes(nest, strip));
        let Some(strip) = Strip::new(pieces[i].piece, (info.at, info.turn)) else {
            continue;
        };
        let mut room = Room {
            strip,
            sheet,
            busy: info
                .area
                .map(|a| place::sheet_marks(sheet, a))
                .unwrap_or_default(),
            words: Vec::new(),
        };
        // Where the sizes end: lines all across, with their numbers.
        let mut shortest = strip.len;
        if let Some(nest) = nest {
            let others = nest.layers.iter().zip(&nest.places).enumerate();
            for (_, (layer, places)) in others.filter(|(k, _)| *k != base) {
                let (Some(p), Some(to)) = (layer.pieces.get(i), places.get(i)) else {
                    continue;
                };
                if let Some([a, b]) = end_line(p, to.at, info.turn) {
                    room.busy.push([a.min(b), a.max(b)]);
                }
                if let Some(other) = Strip::new(p.piece, (to.at, info.turn)) {
                    shortest = shortest.min(other.len);
                }
            }
            let labels = nest.places.iter().filter_map(|places| places.get(i));
            for (centre, _) in labels.flat_map(|to| &to.labels) {
                room.busy.push(place::around(*centre, 2.6));
            }
        }
        let (hole, button) = fastenings(band, strip, nest.is_some());
        (room.busy).extend(super::lap::fastening_areas(&hole, &button));
        notch_words(&mut room, i, count, info, meta, nest);
        if nest.is_none() {
            overlap_words(&mut room, band, part, meta.lang);
        }
        joint_words(&mut room, band, part, meta.lang);
        let ends = nest
            .filter(|_| part + 1 == band.parts.len())
            .map_or_else(Vec::new, |nest| {
                strip_ends(meta, nest, own.as_deref(), band.id)
            });
        let label = own.as_deref().map(|on| capital(&sizes_text(on, meta.lang)));
        // The sizes have a line of their own.
        let name = own.as_deref().and_then(|on| {
            let end = format!(", {}", sizes_text(on, meta.lang));
            names[i].strip_suffix(end.as_str())
        });
        let mut lines = vec![
            (Font::Bold, 14.0, name.unwrap_or(&names[i])),
            (
                Font::Regular,
                9.0,
                label.as_deref().unwrap_or(meta.size_label),
            ),
            (Font::Regular, 9.0, copies_at(meta, nest, i, count)),
        ];
        lines.extend(ends.iter().map(|s| (Font::Regular, 9.0, s.as_str())));
        room.name(&lines);
        let letter = letters(band.label);
        let say = Say {
            font: Font::Bold,
            size: 11.0,
            text: letter.as_str(),
            across: false,
        };
        room.repeat(&say, &[LETTER_INSET_MM.min(0.5 * strip.half), 4.0]);
        let say = Say {
            font: Font::Regular,
            size: WORD_PT,
            text: fold_word(meta.lang),
            across: false,
        };
        room.repeat(&say, &[strip.half + 2.6, strip.half - 2.6]);
        // Back into the frame of the piece.
        let grain = grain_word(either_way(&of_sizes(meta, nest), band.id), meta.lang);
        info.grain = room.grain(shortest, grain).map(|p| to_piece(p, info));
        info.name = None;
        info.letters.clear();
        info.band = Some(Marks {
            fold: band.parts[part].fold.map(|p| info.turn.apply(p) + info.at),
            words: room.words,
            hole,
            button,
            layer: base,
            grain,
        });
    }
}

/// `said` with its first letter in upper case.
pub(super) fn capital(said: &str) -> String {
    let mut chars = said.chars();
    let first = chars.next().map(|c| c.to_ascii_uppercase());
    first.into_iter().chain(chars).collect()
}

fn to_piece(p: DVec2, info: &PieceInfo) -> DVec2 {
    let p = p - info.at;
    match info.turn {
        Turn::None => p,
        Turn::Quarter => DVec2::new(p.y, -p.x),
    }
}

/// What the notches of print piece `i` meet: beside each, along the band; in a nested print
/// across it, with the number of the size, since the notches of the sizes are close.
fn notch_words(
    room: &mut Room<'_>,
    i: usize,
    count: usize,
    info: &PieceInfo,
    meta: &PrintMeta<'_>,
    nest: Option<&Nest<'_>>,
) {
    let strip = room.strip;
    let drawn = |of: Option<(&Band, usize)>| -> Vec<(BandNotch, String)> {
        let each = |(b, k): (&Band, usize)| {
            let drawn = b.parts[k].notches.iter().filter(|n| !n.corner);
            let said = drawn.map(|n| (*n, cuff::meets_text(b, n.meets, meta.lang)));
            said.collect()
        };
        of.map_or_else(Vec::new, each)
    };
    let Some(nest) = nest else {
        let near = [NEAR_MM, NEAR_MM + 3.5, NEAR_MM + 7.0];
        for (n, said) in drawn(meta.bands.part_of(i, count)) {
            let say = |across| Say {
                font: Font::Regular,
                size: WORD_PT,
                text: &said,
                across,
            };
            // Under the notch; where a sheet ends there, across the band; else further along.
            let (along, across) = (say(false), say(true));
            let high = NEAR_MM + across.half()[1];
            let _ = room.say(&along, n.at_mm, 8.0, &near)
                || room.say(&across, n.at_mm, 4.0, &[high, high + 3.0])
                || room.say(&along, n.at_mm, 26.0, &near);
        }
        return;
    };
    let sizes = nest.sizes.iter().enumerate().filter_map(|(k, size)| {
        let to = nest.places.get(k)?.get(i)?;
        let piece = nest.layers[k].pieces.get(i)?.piece;
        let own = Strip::new(piece, (to.at, info.turn))?;
        let of = drawn(part_at(nest, k, i)).into_iter();
        let of = of.map(|(n, said)| (strip.read(own.at(n.at_mm, 0.0))[0], said));
        Some((size, of.collect::<Vec<_>>()))
    });
    let sizes: Vec<_> = sizes.collect();
    let cuff = part_at(nest, strip_of(nest, i).map_or(0, |s| s.base), i);
    let cuff = cuff.is_some_and(|(band, _)| band.cuff.is_some());
    for (k, (size, notches)) in sizes.iter().enumerate() {
        for (s, said) in notches {
            // One notch for all the sizes needs no number.
            let near = |(at, of): &(f64, String)| of == said && (at - s).abs() < ALIKE_MM;
            let alike = cuff && sizes.iter().all(|(_, of)| of.iter().any(near));
            if alike && k > 0 {
                continue;
            }
            let said = if alike {
                [said.clone(), String::new()]
            } else {
                [format!("{size} {said}"), size.to_string()]
            };
            'said: for text in &said {
                for pt in NESTED_PT {
                    let say = Say {
                        font: Font::Regular,
                        size: pt,
                        text,
                        across: true,
                    };
                    let long = say.half()[1];
                    let ups = [2.0 + long, 4.0 + long, 7.0 + long];
                    let ups: Vec<f64> = ups
                        .into_iter()
                        .filter(|up| up + long < strip.half - 1.0)
                        .collect();
                    if room.say(&say, *s, 2.0, &ups) {
                        break 'said;
                    }
                }
            }
        }
    }
}

/// What the nested piece of band `id` says of its overlap, and at which sizes, if not at all:
/// where each size ends there is no room for words. Nothing if it is a ring at every size.
fn nested_overlap(sizes: &[(Option<u32>, &Bands)], id: u32, lang: Lang) -> Vec<String> {
    let ends = |b: &Band| {
        if past_both(b) {
            (over_right(b), b.lap_mm)
        } else {
            (b.overlap_mm, 0.0)
        }
    };
    let groups = groups(at_sizes(sizes, id).map(|(size, b)| (size, ends(b))));
    let text = |over: f64, lap: f64| {
        let over = lang::cm(over, lang);
        match (lang, lap > 0.0) {
            (Lang::En, true) => format!("Overlap {over} at each end"),
            (Lang::En, false) => format!("Overlap {over}"),
            (Lang::It, true) => format!("Sormonta {over} a ogni estremit\u{E0}"),
            (Lang::It, false) => format!("Sormonta {over}"),
        }
    };
    if let [(_, (over, lap))] = groups.as_slice() {
        let said = (*over > 0.0).then(|| text(*over, *lap));
        return said.into_iter().collect();
    }
    let mut out: Vec<(bool, String)> = groups
        .iter()
        .map(|(on, (over, lap))| {
            let ring = *over <= 0.0;
            let said = if ring {
                let on = sizes_text(on, lang);
                match lang {
                    Lang::En => format!("Closed in a ring: {on}"),
                    Lang::It => format!("Ad anello: {on}"),
                }
            } else {
                format!("{}: {}", text(*over, *lap), sizes_text(on, lang))
            };
            (ring, said)
        })
        .collect();
    out.sort_by_key(|(ring, _)| *ring);
    out.into_iter().map(|(_, said)| said).collect()
}

/// "overlap 3 cm" beyond the end of the garment; at a buttoned centre, beyond it at both ends.
fn overlap_words(room: &mut Room<'_>, band: &Band, part: usize, lang: Lang) {
    let last = part + 1 == band.parts.len();
    let ends = [(part == 0, band.lap_mm), (last, over_right(band))];
    for (at_start, (here, mm)) in [true, false].into_iter().zip(ends) {
        if here && mm > 0.0 {
            let s = if at_start {
                mm / 2.0
            } else {
                room.strip.len - mm / 2.0
            };
            overlap_word(room, mm, s, lang);
        }
    }
}

/// What the band has beyond the garment at its right end, mm.
fn over_right(band: &Band) -> f64 {
    band.overlap_mm - band.lap_mm
}

/// Whether it goes past the garment at both ends, as at a buttoned centre; over a fly it does at
/// the left one alone.
fn past_both(band: &Band) -> bool {
    band.lap_mm > 0.0 && over_right(band) > 0.0
}

/// The words of `mm` of overlap, about `s` mm from the left end of the part.
fn overlap_word(room: &mut Room<'_>, mm: f64, s: f64, lang: Lang) {
    let half = room.strip.half;
    let mm = lang::cm(mm, lang);
    // The steps name this end with the first word.
    let said = match lang {
        Lang::En => format!("overlap {mm}"),
        Lang::It => format!("sormonta {mm}"),
    };
    for size in [WORD_PT, 7.0, 6.0] {
        let say = Say {
            font: Font::Regular,
            size,
            text: &said,
            across: false,
        };
        let ups = [0.5 * half, 0.6 * half, 0.7 * half, 0.4 * half];
        if room.say(&say, s, 3.0, &ups) {
            return;
        }
    }
}

/// Which part goes on after an end that is a joint, across the band beside it.
fn joint_words(room: &mut Room<'_>, band: &Band, part: usize, lang: Lang) {
    let parts = band.parts.len();
    let ends = [
        (part.checked_sub(1), 3.5),
        ((part + 1 < parts).then_some(part + 1), room.strip.len - 3.5),
    ];
    for (other, s) in ends {
        let Some(other) = other else { continue };
        let other = other + 1;
        let said = match lang {
            Lang::En => [
                format!("join to piece {other}"),
                format!("to piece {other}"),
            ],
            Lang::It => [
                format!("unisci al pezzo {other}"),
                format!("al pezzo {other}"),
            ],
        };
        for text in &said {
            let say = Say {
                font: Font::Regular,
                size: 7.0,
                text,
                across: true,
            };
            let half = room.strip.half;
            if room.say(&say, s, 2.0, &[0.5 * half, 0.6 * half, 1.5 * half]) {
                break;
            }
        }
    }
}

/// The line a band ends at on the cutting line, all across, in the plane.
fn end_line(p: &PrintPiece<'_>, at: DVec2, turn: Turn) -> Option<[DVec2; 2]> {
    let strip = Strip::new(p.piece, (at, turn))?;
    let cut = p.cut_line.points.iter();
    let read = cut.map(|&q| strip.read(turn.apply(q) + at));
    let (mut end, mut low, mut high) = (f64::MIN, f64::MAX, f64::MIN);
    for [s, up] in read {
        (end, low, high) = (end.max(s), low.min(up), high.max(up));
    }
    (end.is_finite() && low < high).then(|| [strip.at(end, low), strip.at(end, high)])
}

/// Puts the numbers of the sizes of the bands on the lines where they end: along the long sides,
/// where every piece has its own, they would be one on the other.
pub(super) fn end_labels(nest: &mut Nest<'_>, sheet: &Sheet) {
    let Some(first) = nest.layers.first() else {
        return;
    };
    let count = first.pieces.len();
    for i in count.saturating_sub(nest.strips.len())..count {
        let turn = sheet.turn.get(i).copied().unwrap_or_default();
        let ends = nest.layers.iter().zip(&nest.places).map(|(layer, places)| {
            let (piece, to) = (layer.pieces.get(i)?, places.get(i)?);
            end_line(piece, to.at, turn)
        });
        let ends: Vec<Option<[DVec2; 2]>> = ends.collect();
        let mut taken: Vec<DVec2> = Vec::new();
        for (end, places) in ends.iter().zip(&mut nest.places) {
            let (Some([a, b]), Some(to)) = (*end, places.get_mut(i)) else {
                continue;
            };
            let angle = reading_angle((b - a).normalize_or_zero(), Turn::Quarter);
            let marks = place::sheet_marks(sheet, [a.min(b), a.max(b)]);
            let mut labels: Vec<(DVec2, f64)> = Vec::new();
            let free = |t: f64| {
                let c = a.lerp(b, t);
                let area = place::around(c, SIZE_LABEL_PT / PT_PER_MM);
                let clear = one_sheet(sheet, area) && !marks.iter().any(|m| boxes_meet(*m, area));
                clear.then_some(c)
            };
            let near = |end: &Option<[DVec2; 2]>| end.is_some_and(|e| e[0].distance(a) < CROWD_MM);
            let crowd = ends.iter().filter(|e| near(e)).count();
            if crowd > 1 {
                // Others end at the same line: each number has a place of its own, once, nearer the
                // next if the line is too short for them all.
                let spots = |mm: f64, taken: &[DVec2]| {
                    let mut own = taken.to_vec();
                    for c in (8..=92).filter_map(|t| free(f64::from(t) / 100.0)) {
                        if own.iter().all(|t| t.distance(c) > mm) {
                            own.push(c);
                        }
                    }
                    own.split_off(taken.len())
                };
                let wide = spots(APART_MM, &[]).len() >= crowd;
                let mm = if wide { APART_MM } else { APART_LEAST_MM };
                let spot = spots(mm, &taken).first().copied();
                taken.extend(spot);
                labels.extend(spot.map(|c| (c, angle)));
            } else {
                // One on each half.
                for along in [[0.42, 0.38, 0.34, 0.3], [0.75, 0.7, 0.8, 0.65]] {
                    labels.extend(along.into_iter().find_map(free).map(|c| (c, angle)));
                }
            }
            if labels.is_empty() {
                // All in the overlap of two sheets: on both, off what they print of their own.
                let off = |t: &f64| {
                    let area = place::around(a.lerp(b, *t), SIZE_LABEL_PT / PT_PER_MM);
                    !marks.iter().any(|m| boxes_meet(*m, area))
                };
                let t = [0.5, 0.42, 0.34, 0.65, 0.75].into_iter().find(off);
                labels.push((a.lerp(b, t.unwrap_or(0.5)), angle));
            }
            to.labels = labels;
        }
    }
}

/// Draws print piece `i` of layer `k` if it is of a band: the line it ends at, in the line of
/// its size, and its notches. `false` if it is no band.
pub(super) fn draw_layer(
    c: &mut Canvas,
    nest: &Nest<'_>,
    (k, i): (usize, usize),
    turn: Turn,
    here: [DVec2; 2],
) -> bool {
    let (Some(piece), Some(to), Some(strip)) = (
        nest.layers[k].pieces.get(i),
        nest.places[k].get(i),
        strip_of(nest, i),
    ) else {
        return false;
    };
    if strip.base == k {
        // Drawn whole already.
        return true;
    }
    size_dash(c, k);
    c.width_mm(CUT_MM);
    if let Some([a, b]) = end_line(piece, to.at, turn) {
        c.line(a, b);
    }
    c.dash_mm(None);
    c.width_mm(NOTCH_MM);
    c.butt_caps();
    for mark in piece.notches {
        draw_notch(c, mark, (to.at, turn), here);
    }
    c.round_caps();
    true
}

pub(super) fn draw(c: &mut Canvas, marks: &Marks, here: [DVec2; 2]) {
    let [a, b] = marks.fold;
    if a.is_finite() && b.is_finite() && boxes_meet([a.min(b), a.max(b)], here) {
        c.width_mm(FOLD_MM);
        c.dash_mm(Some(FOLD_DASH_MM));
        c.polyline(&turned(&[a, b], Turn::None), DVec2::ZERO, |_, _| true);
        c.dash_mm(None);
    }
    if !marks.hole.is_empty() {
        super::lap::draw_fastenings(c, &marks.hole, &marks.button, here);
    }
    c.fill_gray(0.0);
    for w in &marks.words {
        if boxes_meet(w.area, here) {
            c.text(w.font, w.size, w.at, Align::Centre, w.angle, &w.text);
        }
    }
}

// --- The cover -----------------------------------------------------------------------------------

/// The bands of every size, from the largest (no size: the one of the print).
pub(super) fn of_sizes<'a>(
    meta: &PrintMeta<'a>,
    nest: Option<&Nest<'a>>,
) -> Vec<(Option<u32>, &'a Bands)> {
    match nest {
        Some(nest) => {
            let sizes = nest.sizes.iter().map(|&s| Some(s));
            sizes.zip(nest.bands.iter().copied()).collect()
        }
        None => vec![(None, meta.bands)],
    }
}

/// Band `id` at every size that has it.
pub(super) fn at_sizes<'a>(
    sizes: &[(Option<u32>, &'a Bands)],
    id: u32,
) -> impl Iterator<Item = (Option<u32>, &'a Band)> {
    sizes
        .iter()
        .filter_map(move |&(size, of)| Some((size, of.by_id(id)?)))
}

/// What only some sizes say, `None` for the others: "Size IT 44: …"; as it is if all say it, and
/// nothing if none does.
pub(super) fn of_some(
    all: impl Iterator<Item = (Option<u32>, Option<String>)>,
    lang: Lang,
) -> Option<String> {
    let groups = groups(all);
    if let [(_, said)] = groups.as_slice() {
        return said.clone();
    }
    let each: Vec<String> = groups
        .iter()
        .filter_map(|(sizes, said)| Some(for_sizes(sizes, said.as_deref()?, lang)))
        .collect();
    (!each.is_empty()).then(|| each.join(" "))
}

/// "72.1 cm", or for each size "76 cm for size IT 46 and 72.1 cm for size IT 44" ("76 cm per la 46
/// e 72,1 cm per la 44").
pub(super) fn lengths(all: &[(Option<u32>, f64)], lang: Lang) -> String {
    let each: Vec<String> = all
        .iter()
        .map(|(size, mm)| {
            let said = lang::cm(*mm, lang);
            match (lang, size) {
                (_, None) => said,
                (Lang::En, Some(size)) => format!("{said} for size IT {size}"),
                (Lang::It, Some(size)) => format!("{said} per la {size}"),
            }
        })
        .collect();
    and(&each, lang)
}

/// Why a band is missing; `at`: the sizes it is missing at, if at some only ("in size IT 38").
fn refusal_text(why: BandRefusal, at: Option<&str>, lang: Lang) -> String {
    let at = at.map_or_else(String::new, |at| format!(" {at}"));
    let why = match (lang, why) {
        (Lang::En, BandRefusal::Taken) => {
            return format!(
                "You asked for two waistbands on the same edge:{at} there is only one, and it \
                 takes the whole edge."
            );
        }
        (Lang::It, BandRefusal::Taken) => {
            return format!(
                "Hai chiesto due cinturini sullo stesso bordo:{at} ne trovi uno, che lo prende tutto."
            );
        }
        (Lang::En, BandRefusal::NotClosed) => {
            "The edge does not go all the way round: close the line right round the body."
        }
        (Lang::It, BandRefusal::NotClosed) => {
            "Il bordo non fa un giro completo: chiudi la linea tutto intorno al corpo."
        }
        (Lang::En, BandRefusal::NotAround) => {
            "The edge does not go round the body, as a waist does."
        }
        (Lang::It, BandRefusal::NotAround) => {
            "Il bordo non gira intorno al corpo, come fa invece una vita."
        }
        (Lang::En, BandRefusal::Sewn) => {
            "That line is a seam between two pattern pieces, not a free edge."
        }
        (Lang::It, BandRefusal::Sewn) => {
            "Quella linea \u{E8} una cucitura tra due pezzi, non un bordo libero."
        }
        (Lang::En, BandRefusal::Length) => "The edge is too short or too long.",
        (Lang::It, BandRefusal::Length) => "Il bordo \u{E8} troppo corto o troppo lungo.",
        (Lang::En, BandRefusal::Slit) => {
            "A slit starts from that edge, and the waistband would close it: keep only one of the \
             two."
        }
        (Lang::It, BandRefusal::Slit) => {
            "Da quel bordo parte uno spacco, e il cinturino lo chiuderebbe: tieni uno dei due."
        }
    };
    match lang {
        Lang::En => format!("Warning:{at} the waistband you asked for is missing. {why}"),
        Lang::It => format!("Attenzione:{at} manca il cinturino che hai chiesto. {why}"),
    }
}

/// The margin along the garment, if it is not that of the other sides: the user chose it.
pub(super) fn margin_text(band: &Band, lang: Lang) -> Option<String> {
    let [least, most] = band.margins_mm;
    let same = |a: f64, b: f64| (a - b).abs() < 0.05;
    if same(least, SIDE_MARGIN_MM) && same(most, SIDE_MARGIN_MM) {
        return None;
    }
    let mm = |mm: f64| {
        let said = ((mm * 10.0).round() / 10.0).to_string();
        match lang {
            Lang::En => said,
            Lang::It => said.replace('.', ","),
        }
    };
    let (widest, most, sides) = (most, mm(most), mm(SIDE_MARGIN_MM));
    Some(match lang {
        Lang::En => {
            let garment = if same(least, widest) {
                "as on the garment"
            } else {
                "the widest on the garment: where the garment has less, match the seam lines and \
                 not the cut edges"
            };
            format!(
                "Along the edge with the letter the seam allowance is {most} mm, {garment}; on the \
                 other sides it is {sides} mm. The cutting line already includes them."
            )
        }
        Lang::It => {
            let garment = if same(least, widest) {
                "come sul capo"
            } else {
                "il pi\u{F9} largo di quelli del capo: dove il capo ne ha meno, fai combaciare le \
                 linee di cucitura e non i bordi tagliati"
            };
            format!(
                "Lungo il bordo con la lettera il margine \u{E8} di {most} mm, {garment}; sugli \
                 altri lati \u{E8} di {sides} mm. Sono gi\u{E0} compresi nella linea di taglio."
            )
        }
    })
}

/// How high and how long `band` is, as the first size that has it, and what of it is overlap.
fn size_text(sizes: &[(Option<u32>, &Bands)], band: &Band, lang: Lang) -> String {
    let long: Vec<_> = at_sizes(sizes, band.id)
        .map(|(size, b)| (size, b.ring_mm + b.overlap_mm))
        .collect();
    let (letter, high) = (letters(band.label), lang::cm(band.height_mm, lang));
    let long = lengths(&long, lang);
    let head = match lang {
        Lang::En => format!(
            "Waistband {letter}: its finished width is {high} and its finished length is {long}"
        ),
        Lang::It => {
            format!("Cinturino {letter}: finito \u{E8} alto {high} e lungo {long}")
        }
    };
    let open = |b: &Band| b.overlap_mm > 0.0;
    // A row of buttons may be refused at some sizes only: the band is then closed another way.
    let ways = at_sizes(sizes, band.id).map(|(size, b)| (size, (b.overlap_mm, b.lap_mm)));
    let one = groups(ways).len() == 1;
    let over = lang::cm(band.overlap_mm, lang);
    let what = |b: &Band| match (lang, past_both(b)) {
        (Lang::En, true) => {
            "half of it past the centre at each end: one end takes the buttonhole and the other \
             takes the button."
        }
        (Lang::En, false) => "the part that goes under the other end and takes the button.",
        (Lang::It, true) => {
            "met\u{E0} oltre il centro a ogni estremit\u{E0}: una porta l'asola e l'altra il bottone."
        }
        (Lang::It, false) => "la parte che passa sotto l'altra estremit\u{E0} e porta il bottone.",
    };
    match (open(band), sizes.len() > 1) {
        _ if !one => {
            let ends = at_sizes(sizes, band.id).map(|(size, b)| {
                let (over, what) = (lang::cm(b.overlap_mm, lang), what(b));
                let said = match (lang, open(b)) {
                    (Lang::En, true) => format!("{over} of this length is overlap, {what}"),
                    (Lang::En, false) => "Closed in a ring.".to_owned(),
                    (Lang::It, true) => {
                        format!("{over} di questa lunghezza sono di sormonta, {what}")
                    }
                    (Lang::It, false) => "Chiuso ad anello.".to_owned(),
                };
                (size, said)
            });
            format!("{head}. {}", by_sizes(ends, lang))
        }
        (true, false) => {
            let (ring, what) = (lang::cm(band.ring_mm, lang), what(band));
            match lang {
                Lang::En => format!(
                    "{head}, that is {ring} for the edge of the garment plus {over} of overlap, {what}"
                ),
                Lang::It => {
                    format!("{head}, cio\u{E8} {ring} di bordo pi\u{F9} {over} di sormonta, {what}")
                }
            }
        }
        (true, true) => {
            let what = what(band);
            match lang {
                Lang::En => format!("{head}, including {over} of overlap, {what}"),
                Lang::It => format!("{head}, compresi {over} di sormonta, {what}"),
            }
        }
        (false, _) => match lang {
            Lang::En => format!("{head}, closed in a ring."),
            Lang::It => format!("{head}, chiuso ad anello."),
        },
    }
}

/// Which opening band `id` starts at, if there is a choice: more than one reaches the border, or
/// the sizes open in different places.
fn start_text(sizes: &[(Option<u32>, &Bands)], id: u32, lang: Lang) -> Option<String> {
    let open = || at_sizes(sizes, id).filter_map(|(_, b)| Some((b.opens?, b.others)));
    let first = open().next()?;
    if !first.1 && open().all(|o| o == first) {
        return None;
    }
    let said = |at: BandMeets, others: bool| match lang {
        Lang::En => {
            let at = match at {
                BandMeets::Seam(label) => format!("at seam {}", letters(label)),
                at => format!("at the {}", meets_text(at, lang)),
            };
            if others {
                format!(
                    "The waistband opens {at}, where the opening is longest: the other openings \
                     that reach that edge stay closed under the waistband."
                )
            } else {
                format!("The waistband opens {at}.")
            }
        }
        Lang::It => {
            let at = match at {
                BandMeets::Seam(label) => format!("alla cucitura {}", letters(label)),
                at => format!("al {}", meets_text(at, lang)),
            };
            if others {
                format!(
                    "Il cinturino si apre {at}, dove l'apertura \u{E8} pi\u{F9} lunga: le altre che \
                     arrivano a quel bordo restano chiuse sotto il cinturino."
                )
            } else {
                format!("Il cinturino si apre {at}.")
            }
        }
    };
    let each = at_sizes(sizes, id).map(|(size, b)| (size, b.opens.map(|at| said(at, b.others))));
    of_some(each, lang)
}

/// What closes a band with an opening, to buy; `fly` as in [`sentences`].
fn buy_text(band: &Band, fly: bool, lang: Lang) -> String {
    if past_both(band) {
        match lang {
            Lang::En => "You also need one more button, the same as the ones on the garment.",
            Lang::It => "Ti serve anche un altro bottone, uguale a quelli del capo.",
        }
        .to_owned()
    } else if fly && on_fly(band) {
        match lang {
            Lang::En => "The waistband closes with the button listed under Fly.",
            Lang::It => "Il cinturino si chiude con il bottone elencato in \u{AB}Patta\u{BB}.",
        }
        .to_owned()
    } else {
        waist_button_text(lang)
    }
}

/// What closes a waistband that has no other button, to buy.
pub(super) fn waist_button_text(lang: Lang) -> String {
    match lang {
        Lang::En => format!("You also need a button {BUTTON_MM} mm across, or a hook and eye."),
        Lang::It => format!("Ti serve anche un bottone da {BUTTON_MM} mm, oppure un gancio."),
    }
}

/// Which way it goes on the fabric.
pub(super) const fn way_text(either_way: bool, lang: Lang) -> &'static str {
    match (lang, either_way) {
        (Lang::En, true) => {
            "On the fabric it can lie lengthwise or crosswise: it has interfacing and does not \
             stretch."
        }
        (Lang::En, false) => "On the fabric it can only lie lengthwise: crosswise it does not fit.",
        (Lang::It, true) => {
            "Nella tela va bene per il lungo o di traverso: \u{E8} rinforzato e non cede."
        }
        (Lang::It, false) => "Nella tela va solo per il lungo: di traverso non ci sta.",
    }
}

/// How a nested band is cut; `alike`: in the same pieces at every size.
const fn nested_text(alike: bool, lang: Lang) -> &'static str {
    match (lang, alike) {
        (Lang::En, true) => {
            "The long sides of the waistband are the same for every size: cut only one, up to the \
             line with the number of your size, and follow the notches with that number."
        }
        (Lang::En, false) => {
            "The pieces of the waistband are not the same for every size: cut the ones marked with \
             your size, each up to the line with its number, and follow the notches with that \
             number."
        }
        (Lang::It, true) => {
            "I lati lunghi del cinturino sono uguali per tutte le taglie: tagliane uno solo, fino \
             alla riga che porta il numero della tua, e segui le tacche con quel numero."
        }
        (Lang::It, false) => {
            "I pezzi del cinturino non sono gli stessi per tutte le taglie: taglia quelli dove \
             c'\u{E8} scritta la tua, ognuno fino alla riga con il suo numero, e segui le tacche con \
             quel numero."
        }
    }
}

/// The advice for a border too curved for a straight band; `on`: at which sizes, if not at all.
fn curved_text(on: &[u32], lang: Lang) -> String {
    let at = if on.is_empty() {
        String::new()
    } else {
        format!(" {}", super::zip::at_sizes(on, lang))
    };
    match lang {
        Lang::En => format!(
            "Tip:{at} this edge is very curved, and a straight waistband may stand away from the \
             body at the top. Try it in a toile first; if it does not lie close to the body, make \
             it narrower or draw it shaped, as a piece of the garment."
        ),
        Lang::It => format!(
            "Consiglio:{at} questo bordo \u{E8} molto curvo, e un cinturino dritto in alto pu\u{F2} \
             restare staccato dal corpo. Provalo prima in tela; se non aderisce, fallo pi\u{F9} \
             basso o disegnalo sagomato, come un pezzo del capo."
        ),
    }
}

/// What the cover says of the bands: regular text, and what to mind. `fly`: the centre front has a
/// fly, whose section says the button.
fn sentences(sizes: &[(Option<u32>, &Bands)], fly: bool, lang: Lang) -> Vec<(Font, String)> {
    let mut out = Vec::new();
    let layers: Vec<&Bands> = sizes.iter().map(|(_, of)| *of).collect();
    for band in every(&layers).waists() {
        let id = band.id;
        out.push((Font::Regular, size_text(sizes, band, lang)));
        out.extend(start_text(sizes, id, lang).map(|said| (Font::Regular, said)));
        let open = |b: &Band| b.overlap_mm > 0.0;
        let buy = of_some(
            at_sizes(sizes, id).map(|(size, b)| (size, open(b).then(|| buy_text(b, fly, lang)))),
            lang,
        );
        let buy = buy.map_or_else(String::new, |said| format!(" {said}"));
        let whole = at_sizes(sizes, id).all(|(_, b)| b.parts.len() == 1);
        let cut = match (lang, whole) {
            (Lang::En, true) => "Use the same pattern piece to cut the fusible interfacing too.",
            (Lang::En, false) => "Use the same pattern pieces to cut the fusible interfacing too.",
            (Lang::It, true) => "Con lo stesso pezzo taglia anche la tela adesiva.",
            (Lang::It, false) => "Con gli stessi pezzi taglia anche la tela adesiva.",
        };
        out.push((Font::Regular, format!("{cut}{buy}")));
        out.extend(margin_text(band, lang).map(|said| (Font::Regular, said)));
        let way = way_text(either_way(sizes, id), lang);
        out.push((Font::Regular, way.to_owned()));
        if at_sizes(sizes, id).any(|(_, b)| b.way() != band.way()) {
            out.push((Font::Regular, nested_text(false, lang).to_owned()));
        } else if sizes.len() > 1 {
            out.push((Font::Regular, nested_text(true, lang).to_owned()));
        }
        let curved: Vec<Option<u32>> = sizes
            .iter()
            .filter(|(_, of)| of.by_id(id).is_some_and(|b| b.better_shaped))
            .map(|(size, _)| *size)
            .collect();
        if !curved.is_empty() {
            let some = curved.len() < sizes.len();
            let on: Vec<u32> = curved.into_iter().flatten().filter(|_| some).collect();
            out.push((Font::Bold, curved_text(&on, lang)));
        }
    }
    let mut said: Vec<BandRefusal> = Vec::new();
    for &why in sizes.iter().flat_map(|(_, of)| &of.refused) {
        if !said.contains(&why) {
            said.push(why);
            let mut on: Vec<u32> = sizes
                .iter()
                .filter(|(_, of)| of.refused.contains(&why))
                .filter_map(|(size, _)| *size)
                .collect();
            on.sort_unstable();
            let at =
                (on.len() < sizes.len() && !on.is_empty()).then(|| super::zip::at_sizes(&on, lang));
            let font = if why == BandRefusal::Taken {
                Font::Regular
            } else {
                Font::Bold
            };
            out.push((font, refusal_text(why, at.as_deref(), lang)));
        }
    }
    out
}

/// The section of the cover on the bands; nothing without any. If it does not fit, with
/// `after_mm` below it, nothing is written and the flow is cut: it goes on the next page. A flow
/// that turns the page writes it all, over two if one does not hold it.
pub(super) fn section(
    c: &mut Canvas,
    sizes: &[(Option<u32>, &Bands)],
    fly: bool,
    flow: &mut Flow,
    x: f64,
    after_mm: f64,
    lang: Lang,
) {
    let title = match lang {
        Lang::En => "Waistband",
        Lang::It => "Cinturino",
    };
    whole_section(c, title, &sentences(sizes, fly, lang), flow, x, after_mm);
}

/// The sentences `said` under `title`, all or nothing: see [`section`].
pub(super) fn whole_section(
    c: &mut Canvas,
    title: &str,
    said: &[(Font, String)],
    flow: &mut Flow,
    x: f64,
    after_mm: f64,
) {
    if said.is_empty() {
        return;
    }
    let lines: Vec<(Font, String)> = said
        .iter()
        .flat_map(|(font, s)| {
            let parts = text::wrap(*font, 9.0, COVER_WIDTH_MM * PT_PER_MM, s);
            parts.into_iter().map(|part| (*font, part))
        })
        .collect();
    let high = lines.iter().fold(10.0, |sum, _| sum + 9.0) * 1.35 / PT_PER_MM;
    if !flow.turns && flow.y + high + after_mm > flow.limit {
        flow.cut = true;
        return;
    }
    flow.title(c, x, title);
    for (font, line) in &lines {
        flow.line(c, *font, 9.0, x, line);
    }
    flow.gap(3.0);
}

/// The lines of the bands in the list of the seams: letter and text; with the size it is measured
/// at, if the largest has not the band.
pub(super) fn seam_lines(
    bands: &Bands,
    nest: Option<&Nest<'_>>,
    names: &[String],
    lang: Lang,
) -> Vec<(u32, String)> {
    let line = |band: &Band| {
        let mut on: Vec<String> = Vec::new();
        for (p, _) in &band.edges {
            let name = piece_name(names, *p);
            if on.iter().all(|n| n != name) {
                on.push(name.to_owned());
            }
        }
        let on = and(&on, lang);
        let long = lang::mm(band.ring_mm, lang);
        let over = (band.overlap_mm > 0.0).then(|| lang::mm(band.overlap_mm, lang));
        let held = nest.and_then(|n| n.bands.iter().position(|of| of.by_id(band.id).is_some()));
        let at = held.filter(|&k| k > 0).and_then(|k| nest?.sizes.get(k));
        let at = at.map_or_else(String::new, |&size| {
            format!(" ({})", sizes_text(&[size], lang))
        });
        let casing = bands.is_casing(band.id);
        let what = match (lang, band.cuff.is_some()) {
            (Lang::En, _) if casing => "Casing",
            (Lang::It, _) if casing => "Coulisse",
            (Lang::En, false) => "Waistband",
            (Lang::En, true) => "Cuff",
            (Lang::It, false) => "Cinturino",
            (Lang::It, true) => "Polsino",
        };
        let said = match (lang, over) {
            (Lang::En, Some(over)) => {
                format!("{what} to {on}: {long} mm + {over} mm of overlap{at}")
            }
            (Lang::En, None) => format!("{what} to {on}: {long} mm{at}"),
            (Lang::It, Some(over)) => {
                format!("{what} con {on}: {long} mm + {over} mm di sormonta{at}")
            }
            (Lang::It, None) => format!("{what} con {on}: {long} mm{at}"),
        };
        (band.label, said)
    };
    bands.bands.iter().map(line).collect()
}

/// The steps that sew the bands on, for whoever does it for the first time: at each size its
/// own, where it has an overlap at some and is a ring at others. `gathered`: an edge of a print
/// piece is gathered; `fly`: the centre front has a fly.
pub(super) fn steps(
    sizes: &[(Option<u32>, &Bands)],
    fly: bool,
    gathered: impl Fn(u32, u32) -> bool,
    lang: Lang,
) -> Vec<String> {
    let mut out = Vec::new();
    let layers: Vec<&Bands> = sizes.iter().map(|(_, of)| *of).collect();
    for band in every(&layers).waists() {
        let id = band.id;
        let letter = letters(band.label);
        let open = |b: &Band| b.overlap_mm > 0.0;
        // A step, or a part of one, that only some sizes have.
        let some = |said: &dyn Fn(&Band) -> Option<String>| {
            of_some(at_sizes(sizes, id).map(|(size, b)| (size, said(b))), lang)
        };
        // A whole step: that of the sizes without the band too, which say nothing.
        let step = |said: &dyn Fn(&Band) -> Option<String>| {
            of_some(
                sizes
                    .iter()
                    .map(|(size, of)| (*size, of.by_id(id).and_then(said))),
                lang,
            )
        };
        out.extend(step(&|b| Some(ready_step(b.parts.len() > 1, lang))));
        out.extend(step(&|b| (!open(b)).then(|| ring_step(b, lang))));
        // In a nested print the overlap of a size has no words of its own.
        let nested = sizes.len() > 1;
        let ends = some(&|b| ends_text(b, fly, nested, lang));
        let ends = ends.map_or_else(String::new, |said| format!(" {said}"));
        let gathered = band.edges.iter().any(|&(p, e)| gathered(p, e));
        let sew = sew_step(band, gathered, lang);
        let press = match lang {
            Lang::En => "Press the seam allowances towards the waistband, not open.",
            Lang::It => "Stira i margini verso il cinturino, non aperti.",
        };
        out.extend(step(&|_| Some(format!("{sew}{ends} {press}"))));
        out.extend(step(&|b| Some(fold_step(b, fly, lang).to_owned())));
        out.extend(step(&|_| {
            Some(match lang {
                Lang::En => format!(
                    "On the inside, lay the pressed edge over seam {letter} so that it covers the \
                     seam, and sew it down by hand or by machine."
                ),
                Lang::It => format!(
                    "All'interno appoggia il bordo stirato sulla cucitura {letter}, cos\u{EC} la \
                     copre, e cucilo a mano o a macchina."
                ),
            })
        }));
        out.extend(step(&|b| close_step(b, fly, lang)));
    }
    out
}

/// The step that prepares a band; `parts`: it is cut in more than one.
fn ready_step(parts: bool, lang: Lang) -> String {
    match lang {
        Lang::En => {
            let join = if parts {
                " Join the pieces of the waistband at their short ends, as the words on them say."
            } else {
                ""
            };
            format!(
                "Prepare the waistband: press the fusible interfacing onto the wrong side.{join} \
                 Then fold 1 cm to the wrong side all along the edge without a letter, and press."
            )
        }
        Lang::It => {
            let join = if parts {
                " Unisci i pezzi del cinturino per i lati corti, seguendo le scritte."
            } else {
                ""
            };
            format!(
                "Prepara il cinturino: stira la tela adesiva sul rovescio.{join} Poi piega verso \
                 il rovescio 1 cm lungo tutto il bordo senza lettera, e stira."
            )
        }
    }
}

/// The step that sews a band to the garment, whose edge may be `gathered`.
fn sew_step(band: &Band, gathered: bool, lang: Lang) -> String {
    let letter = letters(band.label);
    let trim = band.trims();
    match lang {
        Lang::En => {
            // Not "as long as the waistband", which may have an overlap.
            let sew = if gathered {
                "Gather the edge of the garment until it fits the waistband from notch to notch, \
                 then sew"
            } else {
                "Sew"
            };
            let trim = if trim {
                " Trim the allowances of this seam to 1 cm: wider ones do not fit inside the \
                 waistband."
            } else {
                ""
            };
            format!(
                "{sew} {letter} to {letter}: lay the waistband on the garment, right sides \
                 together, with each notch on the point written beside it.{trim}"
            )
        }
        Lang::It => {
            let sew = if gathered {
                "Arriccia il bordo del capo finch\u{E9} combacia con il cinturino da tacca a tacca, \
                 poi cuci"
            } else {
                "Cuci"
            };
            let trim = if trim {
                " Rifila a 1 cm i margini di questa cucitura: pi\u{F9} larghi non stanno nel \
                 cinturino."
            } else {
                ""
            };
            format!(
                "{sew} {letter} con {letter}: appoggia il cinturino sul capo, dritto contro dritto, \
                 con ogni tacca sul punto che ha scritto accanto.{trim}"
            )
        }
    }
}

/// The step that folds a band and closes its ends.
fn fold_step(band: &Band, fly: bool, lang: Lang) -> &'static str {
    if past_both(band) || fly && on_fly(band) {
        match lang {
            Lang::En => {
                "Fold the waistband in half on the line marked \u{201C}fold\u{201D}, right sides together, \
                 and sew the two short ends. Trim the corners and turn it right side out."
            }
            Lang::It => {
                "Piega il cinturino in due sulla linea \u{AB}piega\u{BB}, dritto contro dritto: \
                 cuci i due lati corti. Taglia gli angoli e rivoltalo sul dritto."
            }
        }
    } else if band.overlap_mm > 0.0 {
        match lang {
            Lang::En => {
                "Fold the waistband in half on the line marked \u{201C}fold\u{201D}, right sides together, \
                 and sew the two short ends and also the edge of the overlap, as far as the \
                 garment. Trim the corners and turn it right side out."
            }
            Lang::It => {
                "Piega il cinturino in due sulla linea \u{AB}piega\u{BB}, dritto contro dritto: \
                 cuci i due lati corti e anche il bordo della sormonta, fino al capo. Taglia gli \
                 angoli e rivoltalo sul dritto."
            }
        }
    } else {
        match lang {
            Lang::En => {
                "Fold the waistband in half on the line marked \u{201C}fold\u{201D}, towards the inside of \
                 the garment."
            }
            Lang::It => {
                "Piega il cinturino in due sulla linea \u{AB}piega\u{BB}, verso l'interno del \
                 capo."
            }
        }
    }
}

/// The step that closes the garment at the band; nothing for a ring, nor at a buttoned centre:
/// there its button is sewn with the others, last of all.
fn close_step(band: &Band, fly: bool, lang: Lang) -> Option<String> {
    if fly && on_fly(band) {
        return Some(match lang {
            Lang::En => format!(
                "Close the garment: the overlap goes underneath. On the right end make a buttonhole \
                 of {HOLE_MM} mm, and underneath, on the overlap, sew the button of {BUTTON_MM} mm."
            ),
            Lang::It => format!(
                "Chiudi il capo: la sormonta va sotto. Sull'estremit\u{E0} destra fai un'asola di \
                 {HOLE_MM} mm, e sotto, sulla sormonta, cuci il bottone da {BUTTON_MM} mm."
            ),
        });
    }
    let said = match lang {
        Lang::En => format!(
            "Close the garment: the overlap goes underneath. Sew the button on the overlap and make \
             the buttonhole, {HOLE_MM} mm long, at the other end; or sew on a hook and eye instead."
        ),
        Lang::It => format!(
            "Chiudi il capo: la sormonta va sotto. Cuci il bottone sulla sormonta e fai l'asola, \
             lunga {HOLE_MM} mm, sull'altra estremit\u{E0}; oppure metti un gancio."
        ),
    };
    (band.overlap_mm > 0.0 && !past_both(band)).then_some(said)
}

/// Where the ends of a band go at the opening; nothing for a ring. `nested`: its overlap has no
/// words on the piece, and is found from the notch where the garment ends.
fn ends_text(b: &Band, fly: bool, nested: bool, lang: Lang) -> Option<String> {
    if past_both(b) {
        return Some(lapped_ends(b, nested, lang));
    }
    if b.overlap_mm <= 0.0 {
        return None;
    }
    let over = lang::cm(b.overlap_mm, lang);
    let beyond = match (lang, nested) {
        (Lang::En, true) => "past the notch \u{201C}end of garment\u{201D}",
        (Lang::En, false) => "marked \u{201C}overlap\u{201D}",
        (Lang::It, true) => "oltre la tacca \u{AB}fine del capo\u{BB}",
        (Lang::It, false) => "con scritto \u{AB}sormonta\u{BB}",
    };
    Some(match (lang, fly && on_fly(b)) {
        (Lang::En, true) => format!(
            "At the opening, sew the {over} {beyond} to the fly guard, on the left front; on the \
             right the waistband ends level with the edge of the front, and only the 1 cm seam \
             allowance sticks out."
        ),
        (Lang::En, false) => format!(
            "At the opening, the {over} {beyond} stay outside the garment; at the other end only the \
             1 cm seam allowance sticks out."
        ),
        (Lang::It, true) => format!(
            "All'apertura i {over} {beyond} vanno cuciti sulla controfinta, sul davanti sinistro; a \
             destra il cinturino finisce a filo del davanti e sporge solo il margine di 1 cm."
        ),
        (Lang::It, false) => format!(
            "All'apertura i {over} {beyond} restano fuori dal capo; dall'altra parte sporge solo il \
             margine di 1 cm."
        ),
    })
}

/// Whether `band` closes at the centre front with an end over the other.
fn on_fly(band: &Band) -> bool {
    band.opens == Some(BandMeets::CentreFront) && band.overlap_mm > 0.0 && !past_both(band)
}

/// Whether a band starts at a buttoned centre, at any size.
pub(super) fn lapped(sizes: &[(Option<u32>, &Bands)]) -> bool {
    let mut all = sizes.iter().flat_map(|(_, of)| &of.bands);
    all.any(past_both)
}

/// Where the ends of a band go at a buttoned centre; `nested`: its overlap has no words.
fn lapped_ends(band: &Band, nested: bool, lang: Lang) -> String {
    let lap = lang::cm(band.lap_mm, lang);
    match lang {
        Lang::En => {
            let beyond = if nested {
                "past the notch of the centre"
            } else {
                "marked \u{201C}overlap\u{201D}"
            };
            format!(
                "At each end, the {lap} {beyond} go onto the button edge, past the centre of the \
                 garment: only the 1 cm seam allowance sticks out."
            )
        }
        Lang::It => {
            let beyond = if nested {
                "oltre la tacca del centro"
            } else {
                "con scritto \u{AB}sormonta\u{BB}"
            };
            format!(
                "A ogni estremit\u{E0} i {lap} {beyond} vanno sul bordo dei bottoni, oltre il \
                 centro del capo: sporge solo il margine di 1 cm."
            )
        }
    }
}

/// Where the seam that closes `band` in a ring goes, after the words that say to sew it.
pub(super) fn ring_at(band: &Band, lang: Lang) -> String {
    let first = band.parts.first().and_then(|p| p.notches.first());
    match (lang, first.map(|n| n.meets)) {
        (_, Some(BandMeets::Opening | BandMeets::Joint) | None) => String::new(),
        (Lang::En, Some(BandMeets::CentreBack)) => " That seam goes at the centre back.".to_owned(),
        (Lang::En, Some(BandMeets::CentreFront)) => {
            " That seam goes at the centre front.".to_owned()
        }
        (Lang::En, Some(BandMeets::Seam(s))) => format!(" That seam goes on seam {}.", letters(s)),
        (Lang::It, Some(BandMeets::CentreBack)) => {
            ": quella cucitura va al centro dietro".to_owned()
        }
        (Lang::It, Some(BandMeets::CentreFront)) => {
            ": quella cucitura va al centro davanti".to_owned()
        }
        (Lang::It, Some(BandMeets::Seam(s))) => {
            format!(": quella cucitura va sulla cucitura {}", letters(s))
        }
    }
}

/// The step that closes a band without an opening.
fn ring_step(band: &Band, lang: Lang) -> String {
    let at = ring_at(band, lang);
    match lang {
        Lang::En => format!(
            "Close the waistband into a ring: place its two short ends right sides together and sew \
             them to each other.{at}"
        ),
        Lang::It => format!(
            "Chiudi il cinturino ad anello: cuci tra loro i due lati corti, dritto contro dritto{at}."
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A band missing at some sizes only: the cover says which; at all, it names none.
    #[test]
    fn a_missing_band_says_at_which_sizes() {
        let refused = |why: &[BandRefusal]| Bands {
            refused: why.to_vec(),
            ..Bands::NONE
        };
        let said = |of: &[&Bands]| -> Vec<String> {
            let sizes = [Some(54), Some(44), Some(38)].into_iter();
            let sizes: Vec<_> = sizes.zip(of.iter().copied()).collect();
            sentences(&sizes, false, Lang::It)
                .into_iter()
                .map(|(_, s)| s)
                .collect()
        };
        let (none, slit) = (refused(&[]), refused(&[BandRefusal::Slit]));
        let long = refused(&[BandRefusal::Length]);
        let why = "manca il cinturino che hai chiesto. Da quel bordo parte uno spacco";
        let of = said(&[&slit, &none, &slit]);
        assert_eq!(of.len(), 1);
        let start = format!("Attenzione: alle taglie 38 e 54 {why}");
        assert!(of[0].starts_with(&start), "{of:?}");
        // For one reason at a size, for another at the others.
        let of = said(&[&slit, &long, &slit]);
        assert!(of[0].starts_with(&start), "{of:?}");
        assert!(
            of[1].starts_with("Attenzione: alla taglia 44 manca"),
            "{of:?}"
        );
        let of = said(&[&slit, &slit, &slit]);
        assert!(of[0].starts_with(&format!("Attenzione: {why}")), "{of:?}");
        // The print of one size, which has no number to say.
        let alone = sentences(&[(None, &slit)], false, Lang::It);
        assert!(alone[0].1.starts_with(&format!("Attenzione: {why}")));
        let of = said(&[&refused(&[BandRefusal::Taken]), &none, &none]);
        assert!(
            of[0].contains("bordo: alla taglia 54 ne trovi uno"),
            "{of:?}"
        );
    }

    /// Not to the length of the waistband, which has its overlap too.
    #[test]
    fn a_gathered_edge_fits_the_band_from_notch_to_notch() {
        let band = Band {
            id: 1,
            label: 3,
            height_mm: 40.0,
            ring_mm: 700.0,
            overlap_mm: 30.0,
            lap_mm: 0.0,
            opens: None,
            others: false,
            margins_mm: [10.0; 2],
            better_shaped: false,
            across: true,
            parts: Vec::new(),
            edges: Vec::new(),
            cuff: None,
        };
        let of = |lang| sew_step(&band, true, lang);
        let en =
            "Gather the edge of the garment until it fits the waistband from notch to notch, then";
        assert!(of(Lang::En).starts_with(en), "{}", of(Lang::En));
        let it = "Arriccia il bordo del capo finch\u{E9} combacia con il cinturino da tacca a tacca, poi";
        assert!(of(Lang::It).starts_with(it), "{}", of(Lang::It));
    }

    /// The overlap is said for each size: buttons at one, none at the other, closed at the last.
    #[test]
    fn the_overlap_of_every_size() {
        let of = |overlap_mm: f64, lap_mm: f64| Bands {
            bands: vec![Band {
                id: 1,
                label: 3,
                height_mm: 40.0,
                ring_mm: 700.0,
                overlap_mm,
                lap_mm,
                opens: None,
                others: false,
                margins_mm: [10.0; 2],
                better_shaped: false,
                across: true,
                parts: Vec::new(),
                edges: Vec::new(),
                cuff: None,
            }],
            ..Bands::NONE
        };
        let said = |of: &[&Bands]| {
            let sizes = [Some(54), Some(44), Some(38)].into_iter();
            let sizes: Vec<_> = sizes.zip(of.iter().copied()).collect();
            size_text(&sizes, &of[0].bands[0], Lang::It)
        };
        let (buttons, hook, ring) = (of(36.0, 18.0), of(30.0, 0.0), of(0.0, 0.0));
        let text = said(&[&buttons, &hook, &ring]);
        for words in [
            "aglia 54: 3,6 cm di questa lunghezza sono di sormonta, met\u{E0} oltre il centro",
            "aglia 44: 3 cm di questa lunghezza sono di sormonta, la parte che passa sotto",
            "aglia 38: chiuso ad anello",
        ] {
            assert!(text.contains(words), "{words:?} in {text}");
        }
        // As wide, but not in the same place.
        let text = said(&[&of(30.0, 15.0), &hook, &hook]);
        assert!(text.contains("aglie 38 e 44: 3 cm"), "{text}");
        let text = said(&[&hook, &hook, &hook]);
        assert!(
            text.contains("compresi 3 cm di sormonta, la parte"),
            "{text}"
        );
    }

    /// The same two in English: what only some sizes have.
    #[test]
    fn some_sizes_in_english() {
        let of = |refused: &[BandRefusal]| Bands {
            refused: refused.to_vec(),
            ..Bands::NONE
        };
        let (none, slit, two) = (of(&[]), of(&[BandRefusal::Slit]), of(&[BandRefusal::Taken]));
        let said = |of: [&Bands; 3]| {
            let sizes: Vec<_> = [Some(54), Some(44), Some(38)].into_iter().zip(of).collect();
            sentences(&sizes, false, Lang::En).remove(0).1
        };
        assert_eq!(
            said([&slit, &none, &slit]),
            "Warning: in sizes IT 38 and 54 the waistband you asked for is missing. A slit starts \
             from that edge, and the waistband would close it: keep only one of the two."
        );
        assert_eq!(
            said([&two, &none, &none]),
            "You asked for two waistbands on the same edge: in size IT 54 there is only one, and \
             it takes the whole edge."
        );
        assert_eq!(
            curved_text(&[44], Lang::En).split(',').next(),
            Some("Tip: in size IT 44 this edge is very curved")
        );
    }

    /// Two bands, one missing at a size and one cut at other points: the letter of each is the
    /// same at every size, and what is cut alike shares a strip, on the longest.
    #[test]
    fn strips_of_sizes_that_are_not_alike() {
        let band = |id: u32, long: &[f64], ends: BandMeets| Band {
            id,
            label: 7,
            height_mm: 40.0,
            ring_mm: long.iter().sum(),
            overlap_mm: 0.0,
            lap_mm: 0.0,
            opens: None,
            others: false,
            margins_mm: [10.0; 2],
            better_shaped: false,
            across: true,
            parts: long
                .iter()
                .map(|&len| BandPart {
                    fold: [DVec2::new(40.0, len), DVec2::new(40.0, 0.0)],
                    notches: [0.0, len]
                        .map(|at_mm| BandNotch {
                            at_mm,
                            corner: true,
                            meets: ends,
                        })
                        .to_vec(),
                })
                .collect(),
            edges: Vec::new(),
            cuff: None,
        };
        let of = |bands: Vec<Band>| Bands {
            bands,
            ..Bands::NONE
        };
        let (back, seam) = (BandMeets::CentreBack, BandMeets::Seam(0));
        let mut all = [
            of(vec![
                band(3, &[700.0], back),
                band(5, &[600.0, 500.0], seam),
            ]),
            of(vec![band(5, &[610.0, 490.0], seam)]),
            of(vec![
                band(3, &[650.0], back),
                band(5, &[300.0, 700.0], back),
            ]),
        ];
        same_letters(&mut all, 2);
        let letters = all
            .each_ref()
            .map(|of| of.bands.iter().map(|b| (b.id, b.label)).collect());
        let letters: [Vec<_>; 3] = letters;
        assert_eq!(
            letters,
            [vec![(3, 2), (5, 3)], vec![(5, 3)], vec![(3, 2), (5, 3)]]
        );
        let strip = |band, part, at: [Option<usize>; 3], base| BandStrip {
            band,
            part,
            at: at.to_vec(),
            base,
        };
        let want = [
            strip(3, 0, [Some(0), None, Some(0)], 0),
            strip(5, 0, [Some(1), Some(0), None], 1),
            strip(5, 1, [Some(2), Some(1), None], 0),
            strip(5, 0, [None, None, Some(1)], 2),
            strip(5, 1, [None, None, Some(2)], 2),
        ];
        assert_eq!(strips(&all.each_ref()), want);
    }
}
