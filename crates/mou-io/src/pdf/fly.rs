//! The fly of the trousers (M8, `docs/plans/M8-patta.md`): what the print needs of it beside its
//! two pieces, the facing and the shield, which are given to the writer after the bags of the
//! pockets and before the parts of the waistbands. A garment without one prints as it did, byte for
//! byte. The zip under it is one of [`PrintMeta::zips`](super::PrintMeta::zips) as any other.
//!
//! - **On the front** ([`marks_on`], [`letters_on`]): the line of the topstitching and on which
//!   front it is sewn; the letter of the facing beside the opening.
//! - **On the facing and on the shield** ([`dress`]): how each edge is sewn, which way up the paper
//!   lies, the line the shield is folded along.
//! - **On the cover**: what to buy and how to cut, or why there is none ([`section`]); the steps
//!   that take the place of that of its zip ([`steps`]).
//!
//! In a nested print the pieces are the same at every size, and the topstitching is drawn for the
//! first, whose outline is drawn whole: the cover says how to trace it at the others. A fly is said
//! where it holds at every size ([`held`]): sizes that do not have the same pieces are not printed
//! together.

use crate::lang::{self, Lang};
use glam::DVec2;
use mou_pattern::fly::{FLY_FREE_EDGE, FLY_STITCH_BELOW_MM, FLY_STITCH_MM, FLY_UNDER_MM};
use mou_pattern::outline::PatternPiece;
use mou_pattern::seams::letters;
use mou_pattern::sheet::{PrintPiece, Sheet, Turn};

use super::band::{BandMeets, whole_section};
use super::canvas::Canvas;
use super::collar;
use super::facing::{Room, Side};
use super::text::Font;
use super::zip::{AtSizes, Busy, Chosen, at_sizes, of_your_size};
use super::{CUT_MM, Flow, Nest, PieceInfo, PrintMeta, edge_letter, meets, piece_name, pocket};

/// The flies of a garment at one size.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Flies {
    /// At most one: a garment has one centre front.
    pub flies: Vec<FlyNote>,
}

impl Flies {
    /// No fly.
    pub const NONE: Self = Self { flies: Vec::new() };
}

/// The fly over the zip of a centre front.
#[derive(Debug, Clone, PartialEq)]
pub struct FlyNote {
    /// Its line, as the `id` of its zip: the same at every size.
    pub id: u32,
    /// The letter of its facing, after those of the pockets.
    pub label: u32,
    /// The piece given to the writer the facing is sewn to, and its edge along the centre.
    pub piece: u32,
    pub edge: u32,
    /// The margin of the centre along the opening, on both fronts and on the facing, mm.
    pub margin_mm: f64,
    /// The line of the topstitching, in the frame of that piece, from the waist down.
    pub stitch: Vec<DVec2>,
    /// Why there is none; `None` if it holds. The zip is there all the same.
    pub refused: Option<FlyRefusal>,
}

/// Why a zip is not covered by the fly that was asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlyRefusal {
    /// The centre does not start at the waist.
    NotWaist,
    Curved,
    Short,
    Shape,
}

// --- What the writer needs of them ---------------------------------------------------------------

/// The button of the waistband and its buttonhole, mm.
pub(super) const BUTTON_MM: u32 = 15;
pub(super) const HOLE_MM: u32 = 18;
/// The margin of the bottom of the shield, mm.
const SHIELD_MARGIN_MM: f64 = 10.0;
/// The dashes of the topstitching, mm: shorter than those of the seam line, and as thick as a cut.
const STITCH_DASH_MM: [f64; 2] = [1.0, 1.4];
/// The pieces the line is in, for what keeps clear of it: length and half width, mm.
const AREA_MM: [f64; 2] = [4.0, 1.0];
/// The bar at the end of the topstitching, mm.
const BAR_MM: f64 = 5.0;

/// The two pieces of a fly.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Part {
    Facing,
    Shield,
}

impl Flies {
    fn held(&self) -> impl Iterator<Item = &FlyNote> {
        self.flies.iter().filter(|f| f.refused.is_none())
    }

    /// How many pieces they are cut in.
    pub(super) fn part_count(&self) -> usize {
        2 * self.held().count()
    }

    /// These with letters after `last`, if one of theirs is not: as those of the facings.
    pub(super) fn with_letters_after(&self, last: Option<u32>) -> Self {
        let mut out = self.clone();
        let Some(last) = last.filter(|&last| self.held().any(|f| f.label <= last)) else {
            return out;
        };
        let held = out.flies.iter_mut().filter(|f| f.refused.is_none());
        for (label, fly) in (last + 1..).zip(held) {
            fly.label = label;
        }
        out
    }
}

/// The fly print piece `i` of `count` is of, and which of its pieces it is: after them come the
/// pieces of the collars and the parts of the waistbands.
pub(super) fn part_of<'a>(
    meta: &PrintMeta<'a>,
    nest: Option<&Nest<'_>>,
    i: usize,
    count: usize,
) -> Option<(&'a FlyNote, Part)> {
    let after = collar::after_flies(meta, nest);
    let k = i.checked_sub(count.checked_sub(after + meta.flies.part_count())?)?;
    let part = if k % 2 == 0 {
        Part::Facing
    } else {
        Part::Shield
    };
    Some((meta.flies.held().nth(k / 2)?, part))
}

/// The flies of every size, from the largest (no size: the one of the print).
fn of_sizes<'a>(meta: &PrintMeta<'a>, nest: Option<&Nest<'a>>) -> Vec<(Option<u32>, &'a Flies)> {
    match nest {
        Some(nest) => {
            let sizes = nest.sizes.iter().map(|&s| Some(s));
            sizes.zip(nest.flies.iter().copied()).collect()
        }
        None => vec![(None, meta.flies)],
    }
}

/// The fly of the print, if it holds at every size.
fn held<'a>(meta: &PrintMeta<'a>, nest: Option<&Nest<'a>>) -> Option<&'a FlyNote> {
    let sizes = of_sizes(meta, nest);
    let fly = meta.flies.held().next()?;
    let every = sizes
        .iter()
        .all(|(_, of)| of.held().any(|f| f.id == fly.id));
    every.then_some(fly)
}

/// Whether there is no fly to say anything of, not even a refused one.
pub(super) fn none(meta: &PrintMeta<'_>, nest: Option<&Nest<'_>>) -> bool {
    of_sizes(meta, nest)
        .iter()
        .all(|(_, of)| **of == Flies::NONE)
}

/// Whether there is a fly for the band that starts at the centre front to close over.
pub(super) fn under_band(meta: &PrintMeta<'_>, nest: Option<&Nest<'_>>) -> bool {
    held(meta, nest).is_some()
}

/// The stretch of the front `fly` is sewn along, mm from the start of its edge.
fn opening(fly: &FlyNote, meta: &PrintMeta<'_>) -> Option<[f64; 2]> {
    let of = |e: &&super::ZipEdge| {
        let zip = meta.zips.zips.get(e.zip as usize);
        zip.is_some_and(|z| z.id == fly.id) && (e.piece, e.edge) == (fly.piece, fly.edge)
    };
    Some(meta.zips.edges.iter().find(of)?.open_mm)
}

/// The letters of the facings on print piece `i`, `part` being which piece of a fly it is: on its
/// sewn edge, and on the front beside the opening, off the letters `there` are.
pub(super) fn letters_on(
    meta: &PrintMeta<'_>,
    i: usize,
    part: Option<(&FlyNote, Part)>,
    piece: &PatternPiece,
    place: (DVec2, Turn),
    there: &[(DVec2, f64, String)],
) -> Vec<(DVec2, f64, String)> {
    let mut out = Vec::new();
    for fly in meta.flies.held().filter(|f| f.piece as usize == i) {
        let on = opening(fly, meta);
        out.extend(on.and_then(|on| {
            pocket::letter_along(piece, (fly.edge as usize, on), fly.label, place, there)
        }));
    }
    if let Some((fly, Part::Facing)) = part {
        out.extend(edge_letter(piece, 0, fly.label, place));
    }
    out
}

// --- On the pieces -------------------------------------------------------------------------------

/// The line of the topstitching on a front, in the plane.
#[derive(Default)]
pub(super) struct Marks {
    pub(super) stitch: Vec<DVec2>,
}

impl Marks {
    /// What other marks keep clear of: the line leans, so in short pieces.
    pub(super) fn areas(&self) -> impl Iterator<Item = [DVec2; 2]> + '_ {
        self.stitch.windows(2).flat_map(|w| {
            let (a, b) = (w[0], w[1]);
            let count = (a.distance(b) / AREA_MM[0]).ceil().clamp(1.0, 200.0);
            #[allow(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "from 1 to 200"
            )]
            let each = 0..count as u32;
            each.map(move |k| {
                let at = |k: u32| a.lerp(b, f64::from(k) / count);
                let (p, q) = (at(k), at(k + 1));
                let pad = DVec2::splat(AREA_MM[1]);
                [p.min(q) - pad, p.max(q) + pad]
            })
        })
    }
}

/// The topstitching on print piece `i`, if a facing is sewn to it.
pub(super) fn marks_on(flies: &Flies, i: usize, (at, turn): (DVec2, Turn)) -> Option<Marks> {
    let fly = flies.held().find(|f| f.piece as usize == i)?;
    let points = fly.stitch.iter().filter(|p| p.is_finite());
    let stitch: Vec<DVec2> = points.map(|&p| turn.apply(p) + at).collect();
    (stitch.len() > 1).then_some(Marks { stitch })
}

pub(super) fn draw(c: &mut Canvas, marks: &Marks, here: [DVec2; 2]) {
    c.width_mm(CUT_MM);
    c.dash_mm(Some(STITCH_DASH_MM));
    let keep = |a: DVec2, b: DVec2| meets(a, b, here[0], here[1]);
    c.polyline(&marks.stitch, DVec2::ZERO, keep);
    c.dash_mm(None);
}

/// Writes on the front which side is topstitched, on the facing and on the shield what is done with
/// their edges, and draws the fold of the shield.
pub(super) fn dress(
    infos: &mut [PieceInfo],
    pieces: &[PrintPiece<'_>],
    sheet: &Sheet,
    meta: &PrintMeta<'_>,
    nest: Option<&Nest<'_>>,
) {
    for (i, info) in infos.iter_mut().enumerate() {
        let print = &pieces[i];
        if let Some(marks) = &info.fly {
            let inner = info.turn.apply(print.piece.label_at) + info.at;
            let line = &marks.stitch;
            let long: f64 = line.windows(2).map(|w| w[0].distance(w[1])).sum();
            let (a, b) = (line[0], line[line.len() - 1]);
            let inward = if (b - a).perp_dot(inner - a) < 0.0 {
                1.0
            } else {
                -1.0
            };
            let of = nest.and_then(|n| n.sizes.first());
            let says = stitch_words(of.copied(), meta.lang);
            let mut busy = Busy::new(i, print, info, sheet, nest);
            let words = busy.place(line, [0.0, long], inward, &says, info, sheet);
            info.zip_words.extend(words);
        }
        let Some((fly, part)) = part_of(meta, nest, i, pieces.len()) else {
            continue;
        };
        let mut room = Room::new(print, info, i, sheet, nest);
        let mut say = |said: &str, line: Option<Side>, from: f64| {
            if let Some(line) = line {
                room.say(&[said.to_owned()], &line, line.len / 2.0, from, meta.lang);
            }
        };
        let side = |edge: usize| Side::new(print.piece, edge, info);
        // The waist is the higher of its two edges in the frame of the piece.
        let high = |edge: usize| {
            let line = print.piece.edge_points(edge);
            line.iter().map(|p| p.y).fold(f64::INFINITY, f64::min)
        };
        let waist = if high(1) < high(3) { 1 } else { 3 };
        match part {
            Part::Facing => {
                let (sew, lay) = facing_words(fly.margin_mm, meta.lang);
                say(waist_word(meta.lang), side(waist), 3.0);
                say(&sew, side(0), 3.0);
                say("zigzag", side(FLY_FREE_EDGE as usize), 3.0);
                say(lay, side(FLY_FREE_EDGE as usize), 3.0);
            }
            Part::Shield => {
                let [min, max] = print.piece.bbox;
                let middle = f64::midpoint(min.x, max.x);
                let fold = [DVec2::new(middle, min.y), DVec2::new(middle, max.y)];
                let fold = fold.map(|p| info.turn.apply(p) + info.at);
                // On the half without the name.
                let name = print.piece.label_at;
                let other = DVec2::new(2.0 * middle - name.x, name.y);
                let inner = info.turn.apply(other) + info.at;
                say(
                    fold_word(meta.lang),
                    Side::towards(fold.to_vec(), inner),
                    3.0,
                );
                room.marks.fold(fold);
                // Off the fold.
                if let Some(line) = side(waist) {
                    let waist = [waist_word(meta.lang).to_owned()];
                    room.say(&waist, &line, line.len / 4.0, 3.0, meta.lang);
                }
            }
        }
        info.facing = Some(room.marks);
        if part == Part::Facing {
            // Where its seam ends, as on the front.
            let line = print.piece.edge_points(0).iter();
            let low = line.max_by(|a, b| a.y.total_cmp(&b.y));
            let low = low.filter(|p| p.is_finite());
            let low = low.map(|&p| info.turn.apply(p) + info.at);
            info.zip_stops.extend(low);
        }
    }
}

// --- The cover -----------------------------------------------------------------------------------

/// The words along the topstitching of a front, the first to try first; `size`: the one it is drawn
/// for, in a nested print.
fn stitch_words(size: Option<u32>, lang: Lang) -> [String; 2] {
    match lang {
        Lang::En => {
            let of = size.map_or_else(String::new, |size| format!(" (size IT {size})"));
            [
                format!("topstitching{of}: right front only"),
                "right front only".to_owned(),
            ]
        }
        Lang::It => {
            let of = size.map_or_else(String::new, |size| format!(" (taglia {size})"));
            [
                format!("impuntura{of}: solo sul davanti destro"),
                "solo sul davanti destro".to_owned(),
            ]
        }
    }
}

/// On the edge of the facing and of the shield that goes to the waist: the steps name it.
const fn waist_word(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "waist",
        Lang::It => "vita",
    }
}

/// On the line the shield is folded along: the steps name it.
const fn fold_word(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "fold",
        Lang::It => "piega",
    }
}

/// On the facing: how it is sewn to the front, and which way up its paper lies.
fn facing_words(margin_mm: f64, lang: Lang) -> (String, &'static str) {
    let margin = lang::cm(margin_mm, lang);
    match lang {
        Lang::En => (
            format!("sew {margin} from the edge"),
            "cut 1, paper face up on the right side of the fabric",
        ),
        Lang::It => (
            format!("cuci a {margin} dal bordo"),
            "tagliare 1, carta a faccia in su sul dritto della tela",
        ),
    }
}

/// Why the fly is missing; `at`: the sizes it is missing at, if at some only.
fn refusal_text(why: FlyRefusal, at: Option<&str>, lang: Lang) -> String {
    let at = at.map_or_else(String::new, |at| format!("{at} "));
    match lang {
        Lang::En => {
            let why = match why {
                FlyRefusal::NotWaist => "The centre front does not start at the waist.",
                FlyRefusal::Curved => {
                    "The centre front curves too much there, and the fly would not lie flat."
                }
                FlyRefusal::Short => "The centre front is too short: choose a shorter zip.",
                FlyRefusal::Shape => {
                    "There is no room beside the centre front: there is a dart, or the front is \
                     too narrow."
                }
            };
            format!(
                "Warning: {at}the fly you asked for is missing. {why} The zip stays, without a fly."
            )
        }
        Lang::It => {
            let why = match why {
                FlyRefusal::NotWaist => "Il centro davanti non parte dalla vita.",
                FlyRefusal::Curved => {
                    "L\u{EC} il centro davanti curva troppo, e la patta non starebbe piatta."
                }
                FlyRefusal::Short => {
                    "Il centro davanti \u{E8} troppo corto: scegli una cerniera pi\u{F9} corta."
                }
                FlyRefusal::Shape => {
                    "Accanto al centro davanti non c'\u{E8} posto: c'\u{E8} una pince, o il \
                     davanti \u{E8} troppo stretto."
                }
            };
            format!(
                "Attenzione: {at}manca la patta che hai chiesto. {why} La cerniera resta, senza \
                 patta."
            )
        }
    }
}

fn refusals(sizes: &[(Option<u32>, &Flies)], lang: Lang) -> Vec<String> {
    let mut said: Vec<(u32, FlyRefusal)> = Vec::new();
    for fly in sizes.iter().flat_map(|(_, of)| &of.flies) {
        let refused = fly.refused.map(|why| (fly.id, why));
        said.extend(refused.filter(|r| !said.contains(r)));
    }
    let text = |&(id, why): &(u32, FlyRefusal)| {
        let same = |of: &Flies| {
            let mut all = of.flies.iter();
            all.any(|f| f.id == id && f.refused == Some(why))
        };
        let on = sizes.iter().filter(|(_, of)| same(of));
        let mut on: Vec<u32> = on.filter_map(|(size, _)| *size).collect();
        on.sort_unstable();
        let at = (on.len() < sizes.len() && !on.is_empty()).then(|| at_sizes(&on, lang));
        refusal_text(why, at.as_deref(), lang)
    };
    said.iter().map(text).collect()
}

/// What the cover says of a fly over a zip of `lengths`, whose facing has the letter `letter`;
/// `band`: a waistband closes over it; `size`: the one the topstitching is drawn for, if nested.
fn cover_en(lengths: &str, letter: &str, band: bool, size: Option<&u32>) -> Vec<String> {
    let close = if band {
        format!("1 button of {BUTTON_MM} mm")
    } else {
        "1 hook and eye".to_owned()
    };
    let mut out = vec![
        format!(
            "The fly covers the zip at the centre front. To buy: a zip of {lengths} and {close}. \
             There is only one zip, the one named above."
        ),
        "Right and left are the wearer's: the right front lies on \
         top, the left front underneath."
            .to_owned(),
        format!(
            "Fly facing, letter {letter}: cut just one, from a single layer of fabric, with the \
             paper face up on the right side of the fabric. If you cut through folded fabric you \
             get two: keep the one that has the same shape as the paper when its right side is \
             up. Fusible interfacing: paper face up and glue side up."
        ),
        "Fly guard: cut just one. Either way up will do.".to_owned(),
    ];
    if !band {
        out.push(
            "At the very end, sew the hook and eye at the top, on the inside, above the zip: it \
             keeps the waist closed."
                .to_owned(),
        );
    }
    if let Some(size) = size {
        out.push(format!(
            "The topstitching is drawn for size IT {size}. For the other sizes draw it yourself: a \
             line {} from the centre, straight from the waist to {} above the circle for your \
             size, then a curve that comes back to the centre {} below the circle.",
            lang::cm(FLY_STITCH_MM, Lang::En),
            lang::cm(FLY_STITCH_MM - FLY_STITCH_BELOW_MM, Lang::En),
            lang::cm(FLY_STITCH_BELOW_MM, Lang::En)
        ));
    }
    out
}

/// [`cover_en`] in Italian.
fn cover_it(lengths: &str, letter: &str, band: bool, size: Option<&u32>) -> Vec<String> {
    let close = if band {
        format!("1 bottone da {BUTTON_MM} mm")
    } else {
        "1 gancetto".to_owned()
    };
    let mut out = vec![
        format!(
            "La patta copre la cerniera del centro davanti. Da comprare: cerniera da {lengths} e \
             {close}. La cerniera \u{E8} una sola, quella detta \
             sopra."
        ),
        "Destra e sinistra sono quelle di chi indossa il capo: il davanti destro sta sopra, il \
         sinistro sotto."
            .to_owned(),
        format!(
            "Finta, lettera {letter}: tagliane una sola, in uno strato solo di tela, con la carta a \
             faccia in su sul dritto della tela. Se tagli nella tela piegata te ne vengono due: \
             tieni quella che, con il dritto in su, \u{E8} uguale alla carta. Tela adesiva: carta a \
             faccia in su e colla in su."
        ),
        "Controfinta: tagliane una sola. Non ha un verso.".to_owned(),
    ];
    if !band {
        out.push(
            "Alla fine cuci il gancetto in alto, all'interno, sopra la cerniera: tiene chiusa la \
             vita."
                .to_owned(),
        );
    }
    if let Some(size) = size {
        out.push(format!(
            "L'impuntura \u{E8} disegnata per la taglia {size}. Per le altre tracciala tu: una linea \
             a {} dal centro, dritta dalla vita fino a {} sopra il cerchietto della tua taglia, poi \
             una curva che torna al centro {} sotto il cerchietto.",
            lang::cm(FLY_STITCH_MM, Lang::It),
            lang::cm(FLY_STITCH_MM - FLY_STITCH_BELOW_MM, Lang::It),
            lang::cm(FLY_STITCH_BELOW_MM, Lang::It)
        ));
    }
    out
}

fn sentences(
    meta: &PrintMeta<'_>,
    nest: Option<&Nest<'_>>,
    chosen: &Chosen<'_>,
) -> Vec<(Font, String)> {
    let mut out = Vec::new();
    let list = chosen.list();
    let of = held(meta, nest).and_then(|f| Some((f, list.iter().find(|z| z.zip.id == f.id)?)));
    if let Some((fly, zip)) = of {
        let mut bands = meta.bands.bands.iter();
        let band = bands.any(|b| b.opens == Some(BandMeets::CentreFront) && b.overlap_mm > 0.0);
        let (lengths, letter) = (zip.lengths(meta.lang), letters(fly.label).to_string());
        let size = nest.and_then(|n| n.sizes.first());
        let said = match meta.lang {
            Lang::En => cover_en(&lengths, &letter, band, size),
            Lang::It => cover_it(&lengths, &letter, band, size),
        };
        out.extend(said.into_iter().map(|said| (Font::Regular, said)));
    }
    let refused = refusals(&of_sizes(meta, nest), meta.lang);
    out.extend(refused.into_iter().map(|said| (Font::Bold, said)));
    out
}

/// The title of the section: the steps name it.
const fn section_title(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "Fly",
        Lang::It => "Patta",
    }
}

/// The section of the cover on the fly, as that of the facings; nothing without one.
pub(super) fn section(
    c: &mut Canvas,
    meta: &PrintMeta<'_>,
    nest: Option<&Nest<'_>>,
    chosen: &Chosen<'_>,
    flow: &mut Flow,
    x: f64,
    after_mm: f64,
) {
    let said = sentences(meta, nest, chosen);
    whole_section(c, section_title(meta.lang), &said, flow, x, after_mm);
}

/// The line of the facing in the list of the seams: letter and text.
pub(super) fn seam_lines(
    meta: &PrintMeta<'_>,
    nest: Option<&Nest<'_>>,
    pieces: &[PrintPiece<'_>],
    names: &[String],
) -> Vec<(u32, String)> {
    let mut out = Vec::new();
    for (i, print) in pieces.iter().enumerate() {
        let Some((fly, Part::Facing)) = part_of(meta, nest, i, pieces.len()) else {
            continue;
        };
        let line = print.piece.edge_points(0).windows(2);
        let long: f64 = line.map(|w| w[0].distance(w[1])).sum();
        let front = piece_name(names, fly.piece);
        let long = lang::mm(long, meta.lang);
        // The front is after "with": `super::text` finds the names there.
        let said = match meta.lang {
            Lang::En => format!("Fly facing with {front}, on the right only: {long} mm"),
            Lang::It => format!("Finta con {front}, solo a destra: {long} mm"),
        };
        out.push((fly.label, said));
    }
    out
}

/// The steps that sew the fly with its zip, and the `id` of this: they take the place of the step
/// that puts it in, after the seam below it is sewn and before the waistband.
pub(super) fn steps(
    meta: &PrintMeta<'_>,
    nest: Option<&Nest<'_>>,
    chosen: &Chosen<'_>,
) -> Option<(u32, Vec<String>)> {
    let fly = held(meta, nest)?;
    let list = chosen.list();
    let zip = list.iter().find(|z| z.zip.id == fly.id)?;
    let said = Said {
        letter: letters(fly.label).to_string(),
        margin: lang::cm(fly.margin_mm, meta.lang),
        hem: lang::cm(SHIELD_MARGIN_MM, meta.lang),
        // What is left past the centre once it is folded is `FLY_UNDER_MM`.
        fold: lang::cm(fly.margin_mm - FLY_UNDER_MM, meta.lang),
        mine: of_your_size(nest.is_some(), meta.lang),
        drawn: nest.and_then(|n| n.sizes.first()).copied(),
        higher: higher(zip, meta.lang),
    };
    let steps = match meta.lang {
        Lang::En => said.steps_en(),
        Lang::It => said.steps_it(),
    };
    Some((fly.id, steps.into()))
}

/// What the steps of a fly say that is not the same for all.
struct Said {
    /// Of the seam of the facing.
    letter: String,
    /// The margin it is sewn at.
    margin: String,
    /// The margin of the bottom of the shield.
    hem: String,
    /// How much of the margin of the left front is folded.
    fold: String,
    /// After the name of the circle, in a nested print.
    mine: &'static str,
    /// The size the topstitching is drawn for, in a nested print.
    drawn: Option<u32>,
    /// [`higher`].
    higher: String,
}

impl Said {
    fn steps_en(&self) -> [String; 7] {
        let Self {
            letter,
            margin,
            hem,
            fold,
            mine,
            drawn,
            higher,
        } = self;
        let under = FLY_UNDER_MM;
        let line = drawn.map_or_else(
            || {
                "copy the line marked \u{201C}topstitching\u{201D} from the pattern with tailor's \
                 chalk"
                    .to_owned()
            },
            |size| {
                format!(
                    "copy the topstitching line with tailor's chalk (the paper has the one for \
                     size IT {size}: for the others see \u{201C}Fly\u{201D})"
                )
            },
        );
        [
            "Prepare the fly facing. Lay the fusible interfacing on its wrong side, with the glue \
             side, the rough one, against the fabric. Press. Then zigzag along the curved edge, \
             so that it does not fray."
                .to_owned(),
            format!(
                "Prepare the fly guard. Fold it in half along the line \u{201C}fold\u{201D}, \
                 right sides together. Sew only the short edge at the bottom, the one without the \
                 word \u{201C}waist\u{201D}, {hem} from the edge. Turn it right side out and \
                 press. Zigzag along the open long edge, through both layers."
            ),
            format!(
                "Sew {letter} to {letter}, on the right front only. Lay the fly facing on the \
                 front, right sides together, with its \u{201C}waist\u{201D} edge on the top edge \
                 of the front and edge {letter} on edge {letter}. Sew {margin} from the edge, \
                 from the waist down to the circle{mine}. Secure the end there with a few \
                 backstitches. Below the circle the fly facing stays loose. Do not catch the left \
                 front.{higher}"
            ),
            "Open the fly facing out, away from the front, and press the seam allowances towards \
             the fly facing. Understitch: sew on the fly facing, from the right side, 2 mm from \
             the seam, catching the seam allowances underneath too. Do not catch the front. Then \
             turn the fly facing to the inside and press the edge."
                .to_owned(),
            format!(
                "On the left front, fold {fold} of the seam allowance back to the wrong side, \
                 from the waist to the circle{mine}, and press: the fold sticks out {under} mm \
                 past the centre. If it pulls at the bottom, clip {fold} into that seam allowance \
                 only, level with the circle. Put the closed zip under the fold, right side up, \
                 with the slider at the top. The stop at the bottom of the zip goes level with \
                 the circle. The teeth stay just outside the fold. Put the fly guard under the \
                 zip, with its \u{201C}waist\u{201D} edge level with the top edge of the front. \
                 Its zigzag edge goes level with the cut edge of the seam allowance you folded. \
                 Its folded edge sticks out on the other side, beyond the teeth. Pin everything. \
                 Sew all the layers together close to the fold, from the waist to the circle, \
                 with the zip foot of the machine. Take out the pins."
            ),
            format!(
                "Lay the right front over the left, centre on centre: the edge of the right front \
                 covers the fold by {under} mm. Pin. Turn the garment so that you see its wrong \
                 side, and move the fly guard out of the way. With more pins, pin the loose side \
                 of the zip to the fly facing only. Take out the first pins. Sew that side of the \
                 zip to the fly facing, from the waist to the circle, without catching the front. \
                 Take out the other pins."
            ),
            format!(
                "On the right front, on the right side of the fabric, {line}. If the paper does \
                 not match the front, turn it face down. Open the zip and hold the fly guard \
                 aside, away from the needle. Sew along the line, from the right side of the \
                 fabric, from the waist to the bottom of the curve: this secures the fly facing. \
                 Close the zip and put the fly guard back in place. At the bottom of the curve \
                 sew a bar tack: {BAR_MM} mm of very tight zigzag, which catches the fly guard \
                 too."
            ),
        ]
    }

    /// [`Said::steps_en`] in Italian.
    fn steps_it(&self) -> [String; 7] {
        let Self {
            letter,
            margin,
            hem,
            fold,
            mine,
            drawn,
            higher,
        } = self;
        let under = FLY_UNDER_MM;
        let line = drawn.map_or_else(
            || "riporta con il gesso la linea \u{AB}impuntura\u{BB} del cartamodello".to_owned(),
            |size| {
                format!(
                    "riporta con il gesso la linea dell'impuntura (sulla carta c'\u{E8} quella della \
                     taglia {size}: per le altre vedi \u{AB}Patta\u{BB})"
                )
            },
        );
        [
            "Prepara la finta: appoggia la tela adesiva sul rovescio, con il lato della colla, quello \
             ruvido, contro la stoffa. Stira. Poi fai lo zigzag lungo il bordo curvo, perch\u{E9} non \
             si sfilacci."
                .to_owned(),
            format!(
                "Prepara la controfinta: piegala in due sulla linea \u{AB}piega\u{BB}, dritto contro \
                 dritto. Cuci solo il lato corto in basso, quello senza la scritta \u{AB}vita\u{BB}, a \
                 {hem} dal bordo. Rivoltala sul dritto e stira. Fai lo zigzag lungo il lato lungo \
                 aperto, prendendo insieme i due strati."
            ),
            format!(
                "Cuci {letter} con {letter}, solo sul davanti destro: appoggia la finta sul davanti, \
                 dritto contro dritto, con la vita sulla vita e il bordo {letter} sul bordo {letter}. Cuci \
                 a {margin} dal bordo, dalla vita fino al cerchietto{mine}. L\u{EC} fai qualche punto \
                 avanti e indietro. Sotto il cerchietto la finta resta libera. Non prendere il davanti \
                 sinistro.{higher}"
            ),
            "Apri la finta in fuori, lontano dal davanti, e stira i margini verso la finta. Fai il \
             sottopunto: cuci sulla finta, dal dritto, a 2 mm dalla cucitura, prendendo anche i \
             margini sotto. Non prendere il davanti. Poi gira la finta all'interno e \
             stira il bordo."
                .to_owned(),
            format!(
                "Sul davanti sinistro piega verso il rovescio {fold} del margine, dalla vita al \
                 cerchietto{mine}, e stira: la piega sporge {under} mm oltre il centro. Se in fondo tira, \
                 fai un taglietto di {fold} solo in quel margine, all'altezza del cerchietto. Metti sotto \
                 la piega la cerniera chiusa, con il dritto in su e il cursore in alto. Il fermo in basso \
                 va all'altezza del cerchietto. I denti restano appena fuori dalla piega. Sotto la \
                 cerniera metti la controfinta, con la sua vita pari alla vita del davanti. Il lato con \
                 lo zigzag va a filo del bordo tagliato del margine che hai piegato. Il lato piegato \
                 resta in fuori, sotto i denti. Ferma tutto con gli spilli. Cuci tutto insieme vicino \
                 alla piega, dalla vita al cerchietto, con il piedino per cerniere. Togli gli spilli."
            ),
            format!(
                "Appoggia il davanti destro sul sinistro, centro su centro: il bordo destro copre la piega \
                 di {under} mm. Ferma con gli spilli. Gira il capo sul rovescio e scosta la controfinta. \
                 Con altri spilli ferma il lato libero della cerniera solo alla finta. Togli i primi \
                 spilli. Cuci quel lato della cerniera alla finta, dalla vita al cerchietto, senza \
                 prendere il davanti. Togli gli altri spilli."
            ),
            format!(
                "Sul dritto del davanti destro {line}. Se la carta non combacia con il davanti, girala a \
                 faccia in gi\u{F9}. Apri la cerniera e tieni la controfinta da parte, lontano dall'ago. \
                 Cuci sulla linea, dal dritto, dalla vita fino in fondo alla curva: cos\u{EC} fermi la \
                 finta. Chiudi la cerniera e rimetti a posto la controfinta. In fondo alla curva fai la \
                 travetta: {BAR_MM} mm di zigzag molto fitto, che prende anche la controfinta."
            ),
        ]
    }
}

/// Where the opening is shorter than what was asked, and so than the facing, which is the same at
/// every size: with a space before; nothing where it is not.
fn higher(zip: &AtSizes<'_>, lang: Lang) -> String {
    let short = || zip.held().filter(|(_, z)| z.short);
    let mut on: Vec<u32> = short().filter_map(|(s, _)| s.size).collect();
    on.sort_unstable();
    if short().next().is_none() {
        return String::new();
    }
    let every = on.len() == zip.held().count() || on.is_empty();
    match lang {
        Lang::En => {
            let at = if every {
                "Here".to_owned()
            } else {
                let at = at_sizes(&on, lang);
                format!("I{}", at.trim_start_matches('i'))
            };
            format!(
                " {at} the circle is higher and the fly facing goes on past it: stop at the circle \
                 all the same."
            )
        }
        Lang::It => {
            let at = if every {
                "Qui".to_owned()
            } else {
                let at = at_sizes(&on, lang);
                format!("A{}", at.trim_start_matches('a'))
            };
            format!(
                " {at} il cerchietto \u{E8} pi\u{F9} in alto e la finta avanza: fermati lo stesso al \
                 cerchietto."
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A fly that is not there says why, and at which sizes.
    #[test]
    fn a_missing_fly_says_why() {
        let sizes = at_sizes(&[52, 54], Lang::En);
        for (why, at, said) in [
            (
                FlyRefusal::NotWaist,
                None,
                "Warning: the fly you asked for is missing. The centre front does not start at \
                 the waist. The zip stays, without a fly.",
            ),
            (
                FlyRefusal::Curved,
                None,
                "Warning: the fly you asked for is missing. The centre front curves too much \
                 there, and the fly would not lie flat. The zip stays, without a fly.",
            ),
            (
                FlyRefusal::Short,
                Some(sizes.as_str()),
                "Warning: in sizes IT 52 and 54 the fly you asked for is missing. The centre \
                 front is too short: choose a shorter zip. The zip stays, without a fly.",
            ),
            (
                FlyRefusal::Shape,
                None,
                "Warning: the fly you asked for is missing. There is no room beside the centre \
                 front: there is a dart, or the front is too narrow. The zip stays, without a fly.",
            ),
        ] {
            assert_eq!(refusal_text(why, at, Lang::En), said);
        }
    }
}
