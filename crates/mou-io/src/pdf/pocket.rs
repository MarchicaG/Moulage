//! The pockets in the side seams (M8, `docs/plans/M8-tasche.md`): what the print needs of each
//! beside its bags, which are given to the writer as pieces. A garment without any prints as it
//! did, byte for byte.
//!
//! - **On the garment** ([`openings`], [`letters_on`]): two circles, one in the other, at the ends
//!   of the opening for the hand, its length between them, and the letter of the pocket.
//! - **On the bag** ([`dress`]): the letter beside its sewn edge, edge 0, and how far from the cut
//!   edge that is sewn.
//! - **On the cover**: what the pockets are, or why there is none ([`section`]); how they are sewn,
//!   round the step of their seam ([`steps`]).
//!
//! In a nested print the bags are pieces as any other: every size has the same.

use crate::lang::{self, Lang};
use glam::DVec2;
use mou_pattern::outline::PatternPiece;
use mou_pattern::seams::{Seam, SeamKind, SeamSide, SeamStep, SeamTable, letters};
use mou_pattern::sheet::{PrintPiece, Sheet, Turn};

use super::band::whole_section;
use super::canvas::Canvas;
use super::collar;
use super::facing::{Room, Side};
use super::text::Font;
use super::zip::{self, Zip, ZipEdge, ZipPlace, ZipStop, Zips, and, at_sizes, point_at};
use super::{
    Flow, LETTER_INSET_MM, Nest, PieceInfo, PrintMeta, boxes_meet, edge_letter, piece_name, place,
    reading_angle,
};

/// The pockets of a garment at one size.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Pockets {
    /// The bags of those that hold are pieces given to the writer, pocket after pocket: after the
    /// facings, before the parts of the waistbands. Two if `both`, otherwise one.
    pub pockets: Vec<PocketNote>,
}

impl Pockets {
    /// No pocket.
    pub const NONE: Self = Self {
        pockets: Vec::new(),
    };
}

/// A pocket in a side seam.
#[derive(Debug, Clone, PartialEq)]
pub struct PocketNote {
    /// Its line: the same at every size.
    pub id: u32,
    /// Its letter, after those of the seams, of the waistbands and of the facings.
    pub label: u32,
    /// The seam it is in: index in the seam table.
    pub seam: u32,
    /// The seam right below that the stretch goes on into, if it does not end in that one.
    pub below: Option<u32>,
    /// The garment has it on both sides.
    pub both: bool,
    /// On the right only: the left has a zip or a slit.
    pub right_only: bool,
    /// The opening for the hand, mm from the upper end of the stretch sewn to the bag.
    pub open_mm: [f64; 2],
    /// Where the garment is sewn to it: piece given to the writer, edge of it, and the stretch, mm
    /// from the start of the edge. With `below` two for each piece, the upper one first.
    pub sewn: Vec<(u32, u32, [f64; 2])>,
    /// The margin of the sewn edge, on the bag and on the garment, mm.
    pub margin_mm: f64,
    /// Why there is none; `None` if it holds.
    pub refused: Option<PocketRefusal>,
}

/// Why a side seam has not the pocket that was asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PocketRefusal {
    Short,
    Zip,
    Slit,
    Gathered,
    /// Between the facing and the point where the side goes on into another line.
    Facing,
    Shape,
    /// Its line is sewn nowhere any more.
    Unsewn,
}

// --- What the writer needs of them ---------------------------------------------------------------

/// How far from the cut edge a bag is sewn to the garment, mm: nearer to it than the side seam, so
/// that this seam stays inside.
const SEW_MM: f64 = 10.0;
/// The outer of the two circles at an end of the opening, mm: a zip and a slit have one alone.
pub(super) const RING_MM: f64 = 4.2;
/// Where the letter of a pocket is tried along its stretch, and how far from the others, mm.
const LETTER_AT: [f64; 5] = [0.5, 0.35, 0.65, 0.2, 0.8];
const LETTER_APART_MM: f64 = 9.0;

impl PocketNote {
    fn bags(&self) -> usize {
        match (self.refused, self.both) {
            (Some(_), _) => 0,
            (None, true) => 2,
            (None, false) => 1,
        }
    }

    /// The parts of the stretch, `sewn` one by one.
    fn parts(&self) -> impl Iterator<Item = Part> + '_ {
        let long = |[a, b]: [f64; 2]| b - a;
        self.sewn
            .iter()
            .enumerate()
            .map(move |(k, &(piece, edge, stretch))| {
                let own = |sewn: &&(u32, u32, [f64; 2])| sewn.0 == piece;
                let above = self.sewn[..k].iter().find(own);
                let from = above.map_or(0.0, |&(.., on)| long(on));
                let to = from + long(stretch);
                let [a, b] = self.open_mm;
                let ends = self.below.is_none() || above.is_some();
                Part {
                    seam: above.and(self.below).unwrap_or(self.seam),
                    piece,
                    edge,
                    stretch,
                    open: [a.clamp(from, to) - from, b.clamp(from, to) - from],
                    ends: [
                        (above.is_none() || a >= from) && (ends || a < to),
                        (above.is_none() || b > from) && (ends || b <= to),
                    ],
                }
            })
    }

    /// Whole centimetres of the opening.
    fn cm(&self) -> u32 {
        let mm = self.open_mm[1] - self.open_mm[0];
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "an opening for a hand"
        )]
        let cm = (mm / 10.0).round().clamp(0.0, 99.0) as u32;
        cm
    }
}

/// The part of the stretch of a pocket on one edge of a piece.
struct Part {
    seam: u32,
    piece: u32,
    edge: u32,
    /// Mm from the start of the edge.
    stretch: [f64; 2],
    /// The part of the opening there, mm from the upper end of `stretch`; empty if both are the
    /// same.
    open: [f64; 2],
    /// Whether the upper and the lower end of the opening are on it.
    ends: [bool; 2],
}

impl Pockets {
    /// How many bags are cut, each in a pair.
    pub(super) fn bag_count(&self) -> usize {
        self.pockets.iter().map(PocketNote::bags).sum()
    }

    fn held(&self) -> impl Iterator<Item = &PocketNote> {
        self.pockets.iter().filter(|p| p.refused.is_none())
    }

    /// The pocket bag `k` of all is of.
    fn of_bag(&self, mut k: usize) -> Option<&PocketNote> {
        for pocket in self.held() {
            if k < pocket.bags() {
                return Some(pocket);
            }
            k -= pocket.bags();
        }
        None
    }

    /// These with letters after `last`, if one of theirs is not: as those of the facings.
    pub(super) fn with_letters_after(&self, last: Option<u32>) -> Self {
        let mut out = self.clone();
        let Some(last) = last.filter(|&last| self.held().any(|p| p.label <= last)) else {
            return out;
        };
        let held = out.pockets.iter_mut().filter(|p| p.refused.is_none());
        for (label, pocket) in (last + 1..).zip(held) {
            pocket.label = label;
        }
        out
    }
}

/// Which bag print piece `i` of `count` is, `after` being how many pieces come after
/// them: those of the fly, those of the collars and the parts of the waistbands.
pub(super) fn bag_index(pockets: &Pockets, i: usize, count: usize, after: usize) -> Option<usize> {
    let bags = pockets.bag_count();
    let k = i.checked_sub(count.checked_sub(after + bags)?)?;
    (k < bags).then_some(k)
}

/// How many pieces come after the bags.
pub(super) fn after_bags(meta: &PrintMeta<'_>, nest: Option<&Nest<'_>>) -> usize {
    meta.flies.part_count() + collar::after_flies(meta, nest)
}

/// The pockets of every size, from the largest (no size: the one of the print).
pub(super) fn of_sizes<'a>(
    meta: &PrintMeta<'a>,
    nest: Option<&Nest<'a>>,
) -> Vec<(Option<u32>, &'a Pockets)> {
    match nest {
        Some(nest) => {
            let sizes = nest.sizes.iter().map(|&s| Some(s));
            sizes.zip(nest.pockets.iter().copied()).collect()
        }
        None => vec![(None, meta.pockets)],
    }
}

/// [`openings`] at every size, from the largest.
pub(super) fn openings_at_sizes(
    meta: &PrintMeta<'_>,
    pieces: &[PrintPiece<'_>],
    nest: Option<&Nest<'_>>,
) -> Vec<(Option<u32>, Zips)> {
    match nest {
        Some(nest) => {
            let sizes = nest.sizes.iter().map(|&s| Some(s));
            sizes.zip(nest.pocket_openings.iter().cloned()).collect()
        }
        None => vec![(None, openings(meta.pockets, pieces))],
    }
}

/// The openings for the hand as those of zips, on `pieces`: they are marked and written on the
/// garment the same way.
pub(super) fn openings(pockets: &Pockets, pieces: &[PrintPiece<'_>]) -> Zips {
    let mut out = Zips::NONE;
    for (n, pocket) in (0..).zip(pockets.held()) {
        out.zips.push(Zip {
            id: pocket.id,
            place: if pocket.right_only {
                ZipPlace::Right
            } else {
                ZipPlace::Line
            },
            cm: pocket.cm(),
            short: false,
            asked_cm: None,
            upright: true,
            stops: [true; 2],
        });
        for part in pocket.parts() {
            let Part {
                seam,
                piece,
                edge,
                stretch,
                ..
            } = part;
            if part.open[0] >= part.open[1] {
                continue;
            }
            let Some(print) = pieces.get(piece as usize) else {
                continue;
            };
            let line = print.piece.edge_points(edge as usize);
            let [Some(a), Some(b)] = stretch.map(|mm| point_at(line, mm)) else {
                continue;
            };
            // The upper end of the stretch may be either: y is down.
            let down = a.y <= b.y;
            let open = if down {
                part.open.map(|mm| stretch[0] + mm)
            } else {
                [stretch[1] - part.open[1], stretch[1] - part.open[0]]
            };
            out.edges.push(ZipEdge {
                zip: n,
                seam,
                piece,
                edge,
                open_mm: open,
                margin_mm: pocket.margin_mm,
                whole: false,
            });
            let stops = open.into_iter().zip([!down, down]);
            let stops = stops.filter(|(_, lower)| part.ends[usize::from(*lower)]);
            let stops = stops.filter_map(|(mm, lower)| Some((point_at(line, mm)?, lower)));
            out.stops.extend(stops.map(|(at, lower)| ZipStop {
                zip: n,
                seam,
                piece,
                at,
                lower,
            }));
        }
    }
    out
}

/// The circles at the ends of the openings, `stops` in the plane: two each, one in the other.
pub(super) fn draw_stops(c: &mut Canvas, stops: impl Iterator<Item = DVec2>, here: [DVec2; 2]) {
    for at in stops {
        zip::draw_stops(c, std::iter::once(at), here);
        if boxes_meet(place::around(at, RING_MM + 1.0), here) {
            c.circle(at, RING_MM);
        }
    }
}

/// The letters of the pockets on print piece `i`, `bag` being which of the bags it is: beside its
/// sewn edge, and on the garment beside the stretch, off the letters `there` are. As
/// `super::seam_letters`.
pub(super) fn letters_on(
    pockets: &Pockets,
    i: usize,
    bag: Option<usize>,
    piece: &PatternPiece,
    place: (DVec2, Turn),
    there: &[(DVec2, f64, String)],
) -> Vec<(DVec2, f64, String)> {
    let mut out = Vec::new();
    for pocket in pockets.held() {
        // Once on the piece, on the longer part of the stretch.
        let own = pocket.sewn.iter().filter(|(on, ..)| *on as usize == i);
        let long = own.max_by(|(.., a), (.., b)| (a[1] - a[0]).total_cmp(&(b[1] - b[0])));
        if let Some(&(_, edge, [a, b])) = long {
            let on = (edge as usize, [a, b]);
            out.extend(letter_along(piece, on, pocket.label, place, there));
        }
    }
    let own = bag.and_then(|k| pockets.of_bag(k));
    out.extend(own.and_then(|pocket| edge_letter(piece, 0, pocket.label, place)));
    out
}

/// The letter `label` beside the stretch `[a, b]` of edge `edge` of `piece`, off the letters `there`
/// are.
pub(super) fn letter_along(
    piece: &PatternPiece,
    (edge, [a, b]): (usize, [f64; 2]),
    label: u32,
    place: (DVec2, Turn),
    there: &[(DVec2, f64, String)],
) -> Option<(DVec2, f64, String)> {
    let line = Side::on(piece, edge, place)?;
    let spots = LETTER_AT.iter().filter_map(|t| {
        let [p, along, into] = line.at(a + (b - a) * t)?;
        Some((p + into * LETTER_INSET_MM, along))
    });
    let spots: Vec<(DVec2, DVec2)> = spots.collect();
    let clear = |p: DVec2| {
        let mut all = there.iter();
        all.all(|(c, ..)| c.distance(p) > LETTER_APART_MM)
    };
    let &(p, along) = spots.iter().find(|(p, _)| clear(*p)).or(spots.first())?;
    let angle = reading_angle(along, place.1);
    Some((p, angle, letters(label).to_string()))
}

/// Writes on the bags how far from the edge they are sewn to the garment: their seam line is that
/// of the side seam.
pub(super) fn dress(
    infos: &mut [PieceInfo],
    pieces: &[PrintPiece<'_>],
    sheet: &Sheet,
    meta: &PrintMeta<'_>,
    nest: Option<&Nest<'_>>,
) {
    let after = after_bags(meta, nest);
    for (i, info) in infos.iter_mut().enumerate() {
        if bag_index(meta.pockets, i, pieces.len(), after).is_none() {
            continue;
        }
        let mut room = Room::new(&pieces[i], info, i, sheet, nest);
        if let Some(line) = Side::new(pieces[i].piece, 0, info) {
            let by = lang::cm(SEW_MM, meta.lang);
            let said = match meta.lang {
                Lang::En => format!("sew {by} from the edge"),
                Lang::It => format!("cuci a {by} dal bordo"),
            };
            room.say(&[said], &line, line.len / 2.0, 3.5, meta.lang);
        }
        info.facing = Some(room.marks);
    }
}

// --- The cover -----------------------------------------------------------------------------------

/// Why a pocket is missing; `at`: the sizes it is missing at, if at some only.
fn refusal_text(why: PocketRefusal, at: Option<&str>, lang: Lang) -> String {
    let why = match (lang, why) {
        (Lang::En, PocketRefusal::Short) => {
            "From there down to the hem there is no room for the pocket bag: lengthen the garment."
        }
        (Lang::En, PocketRefusal::Zip) => "The zip is in that seam: keep one of the two.",
        (Lang::En, PocketRefusal::Slit) => "The slit is in that seam: keep one of the two.",
        (Lang::En, PocketRefusal::Gathered) => {
            "That seam is gathered, and a pocket bag does not follow it."
        }
        (Lang::En, PocketRefusal::Facing) => {
            "There is no room for the pocket between the facing and the point where the side seam \
             goes on into another line: use a waistband instead."
        }
        (Lang::En, PocketRefusal::Shape) => {
            "The seam curves too much there, or changes piece, and a pocket bag does not follow it."
        }
        (Lang::En, PocketRefusal::Unsewn) => {
            "Its line is no longer a seam between two pieces: put it on a side seam."
        }
        (Lang::It, PocketRefusal::Short) => {
            "Da l\u{EC} all'orlo non c'\u{E8} posto per il sacco: allunga il capo."
        }
        (Lang::It, PocketRefusal::Zip) => {
            "In quella cucitura c'\u{E8} la cerniera: tieni una delle due."
        }
        (Lang::It, PocketRefusal::Slit) => {
            "In quella cucitura c'\u{E8} lo spacco: tieni uno dei due."
        }
        (Lang::It, PocketRefusal::Gathered) => {
            "Quella cucitura \u{E8} arricciata, e un sacco non la segue."
        }
        (Lang::It, PocketRefusal::Facing) => {
            "Tra la paramontura e il punto dove il fianco cambia linea non c'\u{E8} posto per la \
             tasca: usa il cinturino."
        }
        (Lang::It, PocketRefusal::Shape) => {
            "L\u{EC} la cucitura curva troppo, o cambia pezzo, e un sacco non la segue."
        }
        (Lang::It, PocketRefusal::Unsewn) => {
            "La sua linea non cuce pi\u{F9} due pezzi: mettila in un fianco."
        }
    };
    let at = at.map_or_else(String::new, |at| format!("{at} "));
    match lang {
        Lang::En => format!("Warning: {at}the pocket you asked for is missing. {why}"),
        Lang::It => format!("Attenzione: {at}manca la tasca che hai chiesto. {why}"),
    }
}

/// Which sides the pocket is on; what there is on the left where it is on the right only.
fn place_text(pocket: &PocketNote, slits: &Zips, lang: Lang) -> &'static str {
    let slit = slits.edges.iter().any(|e| e.seam == pocket.seam);
    match lang {
        Lang::En if pocket.right_only && slit => {
            ", on the right only: on the left there is the slit"
        }
        Lang::En if pocket.right_only => ", on the right only: on the left there is the zip",
        Lang::En if pocket.both => ", on both sides",
        Lang::It if pocket.right_only && slit => ", solo a destra: a sinistra c'\u{E8} lo spacco",
        Lang::It if pocket.right_only => ", solo a destra: a sinistra c'\u{E8} la cerniera",
        Lang::It if pocket.both => ", ai due fianchi",
        Lang::En | Lang::It => "",
    }
}

fn sentences(
    sizes: &[(Option<u32>, &Pockets)],
    slits: &Zips,
    names: &[String],
    lang: Lang,
) -> Vec<(Font, String)> {
    let mut out = Vec::new();
    let first = sizes.first().map(|(_, of)| *of);
    for pocket in first.iter().flat_map(|of| of.held()) {
        let place = place_text(pocket, slits, lang);
        let (letter, seam) = (letters(pocket.label), letters(pocket.seam));
        let on = on_pieces(pocket, names);
        let (long, margin) = (pocket.cm(), pocket.margin_mm.round());
        let said = match lang {
            Lang::En => format!(
                "Letter {letter}, in seam {seam} ({}){place}. The opening for the hand is {long} cm \
                 long. The seam allowance there is {margin} mm, already included in the cutting line.",
                on.join(" with "),
            ),
            Lang::It => format!(
                "Lettera {letter}, nella cucitura {seam} ({}){place}. L'apertura per la mano \u{E8} di \
                 {long} cm. L\u{EC} il margine di cucitura \u{E8} di {margin} mm, gi\u{E0} compreso \
                 nella linea di taglio.",
                on.join(" con "),
            ),
        };
        out.push((Font::Regular, said));
    }
    if !out.is_empty() {
        let lining = match lang {
            Lang::En => {
                "You can cut the pocket bags in lining or in a light cotton, so that they are less \
                 bulky. The fabric to buy already includes them."
            }
            Lang::It => {
                "Puoi tagliare i sacchi in fodera o in un cotone leggero, cos\u{EC} fanno meno \
                 spessore. La tela da comprare li conta gi\u{E0}."
            }
        };
        out.push((Font::Regular, lining.to_owned()));
    }
    let mut said: Vec<(u32, PocketRefusal)> = Vec::new();
    for pocket in sizes.iter().flat_map(|(_, of)| &of.pockets) {
        let Some(why) = pocket.refused else { continue };
        if said.contains(&(pocket.id, why)) {
            continue;
        }
        said.push((pocket.id, why));
        let same = |of: &Pockets| {
            let mut all = of.pockets.iter();
            all.any(|p| p.id == pocket.id && p.refused == Some(why))
        };
        let on = sizes.iter().filter(|(_, of)| same(of));
        let mut on: Vec<u32> = on.filter_map(|(size, _)| *size).collect();
        on.sort_unstable();
        let at = (on.len() < sizes.len() && !on.is_empty()).then(|| at_sizes(&on, lang));
        out.push((Font::Bold, refusal_text(why, at.as_deref(), lang)));
    }
    out
}

/// The section of the cover on the pockets, as that of the facings; nothing without any.
#[allow(clippy::too_many_arguments)]
pub(super) fn section(
    c: &mut Canvas,
    sizes: &[(Option<u32>, &Pockets)],
    slits: &Zips,
    names: &[String],
    flow: &mut Flow,
    x: f64,
    after_mm: f64,
    lang: Lang,
) {
    let many = sizes.iter().any(|(_, of)| of.bag_count() > 1);
    let title = match lang {
        Lang::En if many => "Pockets",
        Lang::En => "Pocket",
        Lang::It if many => "Tasche",
        Lang::It => "Tasca",
    };
    let said = sentences(sizes, slits, names, lang);
    whole_section(c, title, &said, flow, x, after_mm);
}

/// The names of the pieces of the garment a pocket is sewn to.
fn on_pieces(pocket: &PocketNote, names: &[String]) -> Vec<String> {
    let mut on: Vec<String> = Vec::new();
    for (p, ..) in &pocket.sewn {
        let name = piece_name(names, *p);
        if on.iter().all(|n| n != name) {
            on.push(name.to_owned());
        }
    }
    on
}

/// The lines of the pockets in the list of the seams: letter and text.
pub(super) fn seam_lines(pockets: &Pockets, names: &[String], lang: Lang) -> Vec<(u32, String)> {
    let line = |pocket: &PocketNote| {
        let first = pocket.sewn.first().map(|(piece, ..)| *piece);
        let own = pocket.sewn.iter().filter(|(p, ..)| Some(*p) == first);
        let long: f64 = own.map(|(.., [a, b])| b - a).sum();
        let on = and(&on_pieces(pocket, names), lang);
        let long = lang::mm(long, lang);
        let said = match lang {
            Lang::En => format!("Pocket bags with {on}: {long} mm"),
            Lang::It => format!("Sacchi della tasca con {on}: {long} mm"),
        };
        (pocket.label, said)
    };
    pockets.held().map(line).collect()
}

/// What is done for a pocket before, in and after the step of its seam.
pub(super) struct Steps {
    /// The seam of its opening, or the two: indices in the seam table, the upper one first.
    seams: Vec<u32>,
    /// All it is sewn to.
    sewn: Vec<u32>,
    /// The seams of its side, that one too: a side can be drawn as more than one line.
    side: Vec<u32>,
    right_only: bool,
    before: Vec<String>,
    /// After the words of the step of the seam, with a space before.
    during: String,
    /// The same for the upper and for the lower of two seams, where each has its own step.
    halves: [String; 2],
    /// After the last step of the side: before, the bag would be in the way of the others.
    after: Vec<String>,
}

/// The steps of the pockets, for whoever sews one for the first time. The bag is closed by a seam
/// of its own that starts and ends on the side seam: nothing to turn at the circles, and no gap
/// between the side seam and that of the bag, which is farther out.
pub(super) fn steps(
    pockets: &Pockets,
    (pieces, names): (&[PrintPiece<'_>], &[String]),
    seams: &SeamTable,
    nested: bool,
    lang: Lang,
) -> Vec<Steps> {
    let each = pockets.held().map(|pocket| {
        let [during, upper, lower] = during_text(pocket.right_only, nested, lang);
        let mut open: Vec<u32> = (pocket.parts())
            .filter(|p| p.open[0] < p.open[1])
            .map(|p| p.seam)
            .collect();
        open.dedup();
        Steps {
            seams: open,
            sewn: [Some(pocket.seam), pocket.below]
                .into_iter()
                .flatten()
                .collect(),
            side: side_of(pocket, pieces, seams),
            right_only: pocket.right_only,
            before: before_text(pocket, &on_pieces(pocket, names), nested, lang).into(),
            during,
            halves: [upper, lower],
            after: after_text(lang).map(str::to_owned).into(),
        }
    });
    each.collect()
}

/// The steps before that of the side, `on` being the pieces the bags are sewn to.
fn before_text(pocket: &PocketNote, on: &[String], nested: bool, lang: Lang) -> [String; 2] {
    let letter = letters(pocket.label);
    let by = lang::cm(SEW_MM, lang);
    let past = (pocket.margin_mm - SEW_MM).round();
    match lang {
        Lang::En => {
            let mine = if nested { " for your size" } else { "" };
            let place = match pocket {
                p if p.right_only => " You make it only on the wearer's right.",
                p if p.both => " You make it in the same way on both sides.",
                _ => "",
            };
            let on: Vec<String> = on.iter().map(|name| format!("one for {name}")).collect();
            let inside = if past > 0.0 {
                format!(
                    " Do not sew on the dashed line, which is that of the side seam: this seam is \
                     {past} mm nearer the edge, so it stays hidden."
                )
            } else {
                String::new()
            };
            [
                format!(
                    "Prepare pocket {letter} before you close the side.{place} Each pocket has two \
                     bags, {}. Lay the bag on its piece, right sides together, edge {letter} on edge \
                     {letter}, with the two notches of the bag level with the two double \
                     circles{mine}. The bag must hang down towards the hem: if it goes up towards \
                     the waist, take the other one. Pin along the edge, even if it curves a little, \
                     and sew {by} from the cut edge, along the whole edge of the bag.{inside}",
                    and(&on, lang),
                ),
                "Open each bag outwards, away from the garment, and press the seam allowances towards \
                 the bag. Understitch: sew on the bag, from the right side, 2 mm from the seam you \
                 have just made, catching the seam allowances underneath too. Do not catch the \
                 garment. This keeps the bag inside."
                    .to_owned(),
            ]
        }
        Lang::It => {
            let mine = if nested { " della tua taglia" } else { "" };
            let place = match pocket {
                p if p.right_only => " Si fa solo sul lato destro di chi indossa il capo.",
                p if p.both => " Si fa allo stesso modo ai due fianchi.",
                _ => "",
            };
            let on: Vec<String> = on.iter().map(|name| format!("uno per {name}")).collect();
            let inside = if past > 0.0 {
                format!(
                    " Non cucire sulla linea tratteggiata, che \u{E8} quella del fianco: stando \
                     {past} mm pi\u{F9} vicino al bordo questa cucitura resta nascosta."
                )
            } else {
                String::new()
            };
            [
                format!(
                    "Prepara la tasca {letter} prima di chiudere il fianco.{place} Ogni tasca ha due \
                     sacchi, {}. Appoggia il sacco sul dritto del suo pezzo, dritto contro dritto, \
                     bordo {letter} su bordo {letter}, con le due tacche del sacco all'altezza dei \
                     due cerchietti doppi{mine}. Il sacco deve scendere verso l'orlo: se sale verso \
                     la vita, prendi l'altro. Metti gli spilli lungo il bordo, anche se curva un \
                     po', e cuci a {by} dal bordo tagliato, lungo tutto il bordo del sacco.{inside}",
                    and(&on, lang),
                ),
                "Apri ogni sacco verso l'esterno, lontano dal capo, e stira i margini verso il sacco. \
                 Fai il sottopunto: cuci sul sacco, dal dritto, a 2 mm dalla cucitura appena fatta, \
                 prendendo anche i margini che stanno sotto. Non prendere il capo. Serve a tenere il \
                 sacco dentro."
                    .to_owned(),
            ]
        }
    }
}

/// What is added to the step of the side, with a space before; the same for the upper and for the
/// lower of two seams.
fn during_text(right_only: bool, nested: bool, lang: Lang) -> [String; 3] {
    match lang {
        Lang::En => {
            let keep = if right_only {
                " On the right, keep"
            } else {
                " Keep"
            };
            let mine = if nested { " for your size" } else { "" };
            let head = format!(
                "{keep} the two bags open outwards, one on top of the other, and sew only the side of \
                 the garment."
            );
            let stop = format!(
                "From the top, stop at the first double circle{mine}, sew a few stitches forwards and \
                 backwards and cut the thread"
            );
            [
                format!(
                    "{head} {stop}; start again in the same way from the second one. Do not sew in \
                     between: that is where the hand goes in."
                ),
                format!(
                    "{head} {stop}. Do not sew from there down: that is the opening for the hand."
                ),
                format!(
                    "{head} Start from the second double circle{mine} with a few stitches forwards \
                     and backwards, and go down. Do not sew above it: that is the opening for the \
                     hand."
                ),
            ]
        }
        Lang::It => {
            let keep = if right_only {
                " A destra tieni"
            } else {
                " Tieni"
            };
            let mine = if nested { " della tua taglia" } else { "" };
            let head = format!(
                "{keep} i due sacchi aperti in fuori, uno sull'altro, e cuci solo il fianco del capo."
            );
            let stop = format!(
                "Dall'alto fermati al primo cerchietto doppio{mine}, fai qualche punto avanti e \
                 indietro e taglia il filo"
            );
            [
                format!(
                    "{head} {stop}; riparti allo stesso modo dal secondo. In mezzo non cucire: di \
                     l\u{EC} entra la mano."
                ),
                format!(
                    "{head} {stop}. Da l\u{EC} in gi\u{F9} non cucire: \u{E8} l'apertura per la mano."
                ),
                format!(
                    "{head} Comincia dal secondo cerchietto doppio{mine} con qualche punto avanti e \
                     indietro, e vai verso il basso. Sopra non cucire: \u{E8} l'apertura per la mano."
                ),
            ]
        }
    }
}

/// The steps after the last of the side.
fn after_text(lang: Lang) -> [&'static str; 2] {
    match lang {
        Lang::En => [
            "Close the pocket: sew the two bags together along their dashed line. Start at the top \
             with a few stitches over those of the side seam, go all the way round the bag and end at \
             the bottom in the same way, so that no hole is left. Then sew a zigzag along the edges \
             of the bags, so that they do not fray.",
            "Turn the bag towards the front. In the seam allowance of the back make two small cuts, \
             one just above the bag and one just below it, without reaching the seam: above and below \
             the pocket the seam allowances are pressed open, along the pocket they go towards the \
             front. Press.",
        ],
        Lang::It => [
            "Chiudi la tasca: cuci insieme i due sacchi lungo la loro linea tratteggiata. Comincia in \
             alto con qualche punto sopra quelli del fianco, gira tutto attorno al sacco e finisci in \
             basso allo stesso modo, cos\u{EC} non resta un buco. Poi fai lo zigzag sui bordi dei \
             sacchi, perch\u{E9} non si sfilaccino.",
            "Gira il sacco verso il davanti. Nel margine del dietro fai due taglietti, uno appena \
             sopra il sacco e uno appena sotto, senza arrivare alla cucitura: sopra e sotto la tasca \
             i margini si stirano aperti, lungo la tasca vanno verso il davanti. Stira.",
        ],
    }
}

/// The least cosine of the turn from a line of a side into the next: 60\u{B0}.
const STRAIGHT_COS: f64 = 0.5;

/// The seams of the side `pocket` is in: its own, and those between the same two pieces that go on
/// from it, above and below, without a corner.
fn side_of(pocket: &PocketNote, pieces: &[PrintPiece<'_>], seams: &SeamTable) -> Vec<u32> {
    let mut out = vec![pocket.seam];
    let mut next = 0;
    while let Some(seam) = out.get(next).and_then(|&s| seams.seams.get(s as usize)) {
        next += 1;
        for (other, k) in seams.seams.iter().zip(0..) {
            if other.kind == SeamKind::Join && !out.contains(&k) && goes_on(seam, other, pieces) {
                out.push(k);
            }
        }
    }
    out
}

/// Whether `b` starts where `a` ends, or the other way, on both of the pieces, the same two.
fn goes_on(from: &Seam, to: &Seam, pieces: &[PrintPiece<'_>]) -> bool {
    let joined = |one: &SeamSide, other: &SeamSide| {
        let Some(print) = pieces.get(one.piece as usize) else {
            return false;
        };
        let count = print.piece.edges.len();
        let edges = [one.edge as usize, other.edge as usize];
        if one.piece != other.piece || edges.iter().any(|&e| e >= count) {
            return false;
        }
        let along = |a: DVec2, b: DVec2| (b - a).normalize_or_zero();
        let straight = |before: usize, after: usize| {
            let lines = [before, after].map(|e| print.piece.edge_points(e));
            let ([.., a, b], [c, d, ..]) = (lines[0], lines[1]) else {
                return false;
            };
            (before + 1) % count == after && along(*a, *b).dot(along(*c, *d)) >= STRAIGHT_COS
        };
        straight(edges[0], edges[1]) || straight(edges[1], edges[0])
    };
    let side = |of: &SeamSide| to.sides.iter().any(|other| joined(of, other));
    from.sides[0].piece != from.sides[1].piece && from.sides.iter().all(side)
}

/// Puts what the pockets need round `step`, number `k` of `all`: what comes before if it is the
/// first that sews one of their seams, what is done in it if it sews one, what comes after if it is the last of their side.
pub(super) fn round_step(
    steps: &[Steps],
    all: &[SeamStep],
    k: usize,
    step: String,
    lang: Lang,
) -> Vec<String> {
    let run = &all[k].seams;
    let mine = || {
        let own = |s: &&Steps| s.seams.iter().any(|n| run.contains(n));
        steps.iter().filter(own)
    };
    // The first step of a seam the bags are sewn to: they are on from there.
    let first = |s: &Steps| {
        let own = |step: &SeamStep| s.sewn.iter().any(|n| step.seams.contains(n));
        all.iter().position(own)
    };
    let at =
        |sews: &dyn Fn(&u32) -> bool| all.iter().rposition(|s| s.seams.clone().any(|n| sews(&n)));
    let starts = steps.iter().filter(|s| first(s) == Some(k));
    let mut out: Vec<String> = starts.flat_map(|s| s.before.iter().cloned()).collect();
    let during = mine().map(|s| match s.seams[..] {
        [upper, lower] if !run.contains(&lower) || !run.contains(&upper) => {
            s.halves[usize::from(!run.contains(&upper))].as_str()
        }
        _ => s.during.as_str(),
    });
    // On the right alone: with a zip in the seam the step says already what is done at each side,
    // at every size.
    let step = if mine().any(|s| s.right_only) {
        let [_, right] = ZipPlace::sides(lang);
        let (on_left, but_pocket, whole_left) = match lang {
            Lang::En => (
                "on the left",
                "on the right all but the pocket",
                " On the left sew from end to end.",
            ),
            Lang::It => (
                "sinistra",
                "a destra tutto tranne la tasca",
                " A sinistra cuci per intero.",
            ),
        };
        let step = step.replace(&zip::whole_on(right, lang), but_pocket);
        if step.contains(on_left) {
            step
        } else {
            step + whole_left
        }
    } else {
        step
    };
    let mut step = during.fold(step, |all, said| all + said);
    // A later seam of a side whose bags are sewn on already.
    let hang = |s: &Steps| {
        !s.seams.iter().any(|n| run.contains(n))
            && run.clone().any(|n| s.side.contains(&n))
            && first(s).is_some_and(|sewn| sewn <= k)
    };
    if steps.iter().any(hang) {
        step += match lang {
            Lang::En => " Keep the bags out of the way, clear of this seam.",
            Lang::It => " Tieni i sacchi in fuori, lontano da questa cucitura.",
        };
    }
    out.push(step);
    let done = steps.iter();
    let done = done.filter(|s| at(&|n| s.side.contains(n)) == Some(k));
    out.extend(done.flat_map(|s| s.after.iter().cloned()));
    out
}
