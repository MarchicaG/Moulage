//! The shirt collars of the garment (M10, `docs/plans/M10-colletto.md`): what the print needs of
//! each beside its pieces, which are given to the writer as the others. The cuffs are straight
//! bands: see [`Band::cuff`](super::Band::cuff).
//!
//! A collar is two pieces, each drawn as half of it on the fold at the centre back and cut twice:
//! the stand, whose edge 0 is sewn to the neckline, then the collar, whose edge 0 is sewn to the
//! top of the stand. They come after the pieces of the flies and before the parts of the bands. In a
//! nested print they are pieces of every layer, without an outline where a size has none.
//!
//! What is on the two pieces is in [`collar_piece`](super::collar_piece), what the cover says and the
//! steps in [`collar_text`](super::collar_text). A garment without any prints as it did, byte for
//! byte.

use glam::DVec2;

use mou_pattern::outline::PatternPiece;
use mou_pattern::sheet::{
    FabricError, FabricLayout, FabricNeed, PrintPiece, Turn, fabric_need_either_way,
};
use mou_pattern::strips::Strip;

use crate::lang::Lang;

use super::band::{self, BandMeets};
use super::zip::sizes_text;
use super::{FABRIC_WIDTH_MM, Nest, PrintMeta, pocket};

/// How many pieces a collar is: the stand and the collar.
pub const COLLAR_PIECES: usize = 2;

/// The shirt collars of a garment at one size.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Collars {
    pub collars: Vec<CollarNote>,
}

impl Collars {
    /// No collar.
    pub const NONE: Self = Self {
        collars: Vec::new(),
    };

    /// Those that are cut.
    pub(super) fn held(&self) -> impl Iterator<Item = &CollarNote> {
        self.collars.iter().filter(|c| c.refused.is_none())
    }
}

/// A shirt collar.
#[derive(Debug, Clone, PartialEq)]
pub struct CollarNote {
    /// Its line: the same at every size.
    pub id: u32,
    /// Its letters, after those of the flies and before that of the flounce: the neckline with the
    /// stand, the stand with the collar.
    pub labels: [u32; 2],
    /// Length of the neckline as sewn, mm.
    pub sewn_mm: f64,
    /// What the stand has beyond the centre front at each end, mm. 0: it ends flush with the front,
    /// and a hook closes it.
    pub lap_mm: f64,
    /// The fall of the collar at the centre back, mm.
    pub fall_mm: f64,
    /// The diameter of the button of the stand; `None` if it ends flush.
    pub button_mm: Option<f64>,
    /// The edge of the stand the collar is sewn to.
    pub stand_top: u32,
    /// The notches of the stand, on both its long edges, and those of the collar.
    pub notches: [Vec<CollarNotch>; COLLAR_PIECES],
    /// The buttonhole and the middle of the button, in the frame of the stand.
    pub hole: Option<[DVec2; 2]>,
    pub button: Option<DVec2>,
    /// The edges of the garment it is sewn to: print piece and edge.
    pub edges: Vec<(u32, u32)>,
    /// Why there is none; `None` if it holds. What is above is then empty but for `id`.
    pub refused: Option<CollarRefusal>,
}

/// A notch of the stand or of the collar.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CollarNotch {
    /// The edge of the piece it is on, and how far from the start of the edge, mm.
    pub edge: u32,
    pub at_mm: f64,
    /// It is an end of the seam: no notch is drawn there.
    pub corner: bool,
    /// The centre front, the centre back, or the seam of a shoulder.
    pub meets: BandMeets,
}

/// Why a neckline has not the collar that was asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CollarRefusal {
    /// The line is not the neckline of a whole garment.
    NotNeckline,
    /// The neckline has another collar.
    Taken,
    /// The garment opens at the neckline, but not at the centre front.
    NotFront,
    /// The front is closed.
    Closed,
    /// The front is closed and cannot take buttons.
    Buttons,
    /// Too far from the neck.
    Wide,
    /// Tighter than the neck.
    Tight,
    /// Shorter than 28 cm.
    Short,
    /// The neckline has the flounce.
    Flounce,
    Shape,
}

impl CollarRefusal {
    /// Why, in a sentence.
    pub const fn text(self, lang: Lang) -> &'static str {
        match lang {
            Lang::En => match self {
                Self::NotNeckline => {
                    "That line is not the neckline of a whole garment: a shirt collar is sewn there."
                }
                Self::Taken => "That neckline already has a collar.",
                Self::NotFront => {
                    "A shirt collar opens at the centre front. Move the opening there, or use a \
                     facing."
                }
                Self::Closed => {
                    "The front is closed, so the collar has nowhere to open. Put buttons down it."
                }
                Self::Buttons => {
                    "The front cannot take buttons here, so the collar has nowhere to open."
                }
                Self::Wide => {
                    "This neckline is too far from the neck: the collar would stand away. Trace the \
                     base of the neck, or use a facing."
                }
                Self::Tight => "The neckline is tighter than the neck: draw it a little lower.",
                Self::Short => "Too short for a collar: at least 28 cm round.",
                Self::Flounce => "The flounce is sewn here already.",
                Self::Shape => "The collar cannot be cut for this neckline.",
            },
            Lang::It => match self {
                Self::NotNeckline => {
                    "Quella linea non \u{E8} lo scollo di un capo intero: il colletto da camicia si \
                     cuce l\u{EC}."
                }
                Self::Taken => "Quello scollo ha gi\u{E0} un colletto.",
                Self::NotFront => {
                    "Il colletto da camicia si apre al centro davanti. Sposta l\u{EC} l'apertura, o \
                     usa la paramontura."
                }
                Self::Closed => {
                    "Il davanti \u{E8} chiuso, e il colletto non ha dove aprirsi. Metti i bottoni \
                     sul davanti."
                }
                Self::Buttons => {
                    "Qui il davanti non pu\u{F2} avere i bottoni, e il colletto non avrebbe dove \
                     aprirsi."
                }
                Self::Wide => {
                    "Questo scollo \u{E8} troppo lontano dal collo: il colletto resterebbe \
                     staccato. Ricalca la base del collo, o usa la paramontura."
                }
                Self::Tight => {
                    "Lo scollo \u{E8} pi\u{F9} stretto del collo: disegnalo un po' pi\u{F9} in basso."
                }
                Self::Short => "Troppo corto per un colletto: almeno 28 cm di giro.",
                Self::Flounce => "Qui \u{E8} gi\u{E0} cucito il volant.",
                Self::Shape => "Per questo scollo il colletto non si pu\u{F2} tagliare.",
            },
        }
    }
}

/// Which of its two pieces.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum CollarPart {
    /// What stands round the neck: its edge 0 is sewn to the neckline.
    Stand,
    /// What turns down over it: its edge 0 is sewn to the top of the stand.
    Fall,
}

impl Collars {
    fn by_id(&self, id: u32) -> Option<&CollarNote> {
        self.held().find(|c| c.id == id)
    }

    /// How many buttons they close with.
    pub(super) fn buttons(&self) -> usize {
        self.held().filter(|c| c.button_mm.is_some()).count()
    }

    /// Whether edge `edge` of print piece `piece` is sewn to a collar.
    pub(super) fn sewn_to(&self, piece: u32, edge: usize) -> bool {
        let mut on = self.held().flat_map(|c| &c.edges);
        on.any(|&(p, e)| (p, e as usize) == (piece, edge))
    }
}

/// The collars of every size, from the largest (no size: those of the print).
pub(super) fn of_sizes<'a>(
    meta: &PrintMeta<'a>,
    nest: Option<&Nest<'a>>,
) -> Vec<(Option<u32>, &'a Collars)> {
    match nest {
        Some(nest) => {
            let sizes = nest.sizes.iter().map(|&s| Some(s));
            sizes.zip(nest.collars.iter().copied()).collect()
        }
        None => vec![(None, meta.collars)],
    }
}

/// Collar `id` at every size that has it.
pub(super) fn at_sizes<'a>(
    sizes: &[(Option<u32>, &'a Collars)],
    id: u32,
) -> Vec<(Option<u32>, &'a CollarNote)> {
    let own = |&(size, of): &(Option<u32>, &'a Collars)| Some((size, of.by_id(id)?));
    sizes.iter().filter_map(own).collect()
}

/// The lines that have a collar at some size, in their order.
pub(super) fn ids<'a>(all: impl Iterator<Item = &'a Collars>) -> Vec<u32> {
    let mut out: Vec<u32> = all.flat_map(Collars::held).map(|c| c.id).collect();
    out.sort_unstable();
    out.dedup();
    out
}

/// Every collar of a nested print, each as the first size that has it has it.
pub(super) fn every(sizes: &[Collars]) -> Collars {
    let first = |id| sizes.iter().find_map(|of| of.by_id(id)).cloned();
    Collars {
        collars: ids(sizes.iter()).into_iter().filter_map(first).collect(),
    }
}

/// Those of every size with letters after `last`, if theirs are not, and the same at every size.
pub(super) fn lettered(sizes: &[&Collars], last: Option<u32>) -> Vec<Collars> {
    let labels = sizes.iter().flat_map(|of| of.held()).map(|c| c.labels[0]);
    let from = labels.min().unwrap_or(0).max(last.map_or(0, |l| l + 1));
    let ids = ids(sizes.iter().copied());
    let mut out: Vec<Collars> = sizes.iter().map(|&of| of.clone()).collect();
    let held = out.iter_mut().flat_map(|of| &mut of.collars);
    for collar in held.filter(|c| c.refused.is_none()) {
        let own = (from..).step_by(COLLAR_PIECES).zip(&ids);
        for (label, _) in own.filter(|(_, id)| **id == collar.id) {
            collar.labels = [label, label + 1];
        }
    }
    out
}

/// The last letter of the collars `sizes`, or `last` without any.
pub(super) fn last_letter(sizes: &[Collars], last: Option<u32>) -> Option<u32> {
    let labels = sizes.iter().flat_map(Collars::held).map(|c| c.labels[1]);
    labels.chain(last).max()
}

/// Whether there is nothing to say, not even why there is none.
pub(super) fn none(meta: &PrintMeta<'_>, nest: Option<&Nest<'_>>) -> bool {
    let sizes = of_sizes(meta, nest);
    sizes.iter().all(|(_, of)| **of == Collars::NONE)
}

/// How many pieces the collars are cut in: those of every line that has one at some size.
pub(super) fn part_count(meta: &PrintMeta<'_>, nest: Option<&Nest<'_>>) -> usize {
    let sizes = of_sizes(meta, nest);
    ids(sizes.iter().map(|(_, of)| *of)).len() * COLLAR_PIECES
}

/// How many pieces come after those of the flies: the collars and the parts of the bands.
pub(super) fn after_flies(meta: &PrintMeta<'_>, nest: Option<&Nest<'_>>) -> usize {
    part_count(meta, nest) + band::strip_count(meta.bands, nest)
}

/// The collar print piece `i` of `count` is of, as the first size that has it has it, and which of
/// its pieces.
pub(super) fn part_of<'a>(
    meta: &PrintMeta<'a>,
    nest: Option<&Nest<'a>>,
    i: usize,
    count: usize,
) -> Option<(&'a CollarNote, CollarPart)> {
    let k = i.checked_sub(count.checked_sub(after_flies(meta, nest))?)?;
    let sizes = of_sizes(meta, nest);
    let ids = ids(sizes.iter().map(|(_, of)| *of));
    let id = *ids.get(k / COLLAR_PIECES)?;
    let (_, note) = *at_sizes(&sizes, id).first()?;
    let part = if k.is_multiple_of(COLLAR_PIECES) {
        CollarPart::Stand
    } else {
        CollarPart::Fall
    };
    Some((note, part))
}

/// How many to cut of each piece of a collar, in fabric and in interfacing.
pub(super) const fn copies(lang: Lang) -> [&'static str; 2] {
    match lang {
        Lang::En => ["Cut 2 on the fold", "+ 1 in fusible interfacing"],
        Lang::It => ["Tagliare 2 sulla piega", "+ 1 in tela adesiva"],
    }
}

/// The fabric `pieces` take ([`fabric_need_either_way`]): before the last `bands`, the `collars` of
/// them are the pieces of the shirt collars, that are cut twice on the fold.
pub(super) fn fabric_need(
    pieces: &[PrintPiece<'_>],
    [collars, bands]: [usize; 2],
    strips: &[Strip],
    out: &mut FabricLayout,
) -> Result<FabricNeed, FabricError> {
    if collars == 0 {
        return fabric_need_either_way(pieces, bands, strips, FABRIC_WIDTH_MM, out);
    }
    let end = pieces.len().saturating_sub(bands);
    let from = end.saturating_sub(collars);
    let twice = [&pieces[..end], &pieces[from..end], &pieces[end..]].concat();
    // Which piece of the print one laid is.
    let own = |k: u32| {
        let again = u32::try_from(end - from).unwrap_or(0);
        if (k as usize) < end { k } else { k - again }
    };
    let need = fabric_need_either_way(&twice, bands, strips, FABRIC_WIDTH_MM, out);
    for placed in &mut out.placed {
        placed.piece = own(placed.piece);
    }
    need.map_err(|why| match why {
        FabricError::TooWide(k) => FabricError::TooWide(own(k)),
        FabricError::NotFinite(k) => FabricError::NotFinite(own(k)),
        FabricError::BadWidth => FabricError::BadWidth,
    })
}

/// What the cover calls the pieces of a collar that is not at every size: "Collar, size IT 44".
pub(super) fn name_sizes(names: &mut [String], meta: &PrintMeta<'_>, nest: Option<&Nest<'_>>) {
    let sizes = of_sizes(meta, nest);
    let count = names.len();
    for (i, name) in names.iter_mut().enumerate() {
        let Some((note, _)) = part_of(meta, nest, i, count) else {
            continue;
        };
        let on = at_sizes(&sizes, note.id);
        if on.len() < sizes.len() {
            let mut on: Vec<u32> = on.iter().filter_map(|(size, _)| *size).collect();
            on.sort_unstable();
            *name = format!("{name}, {}", sizes_text(&on, meta.lang));
        }
    }
}

/// The letters of the collars on the necklines, on print piece `i`, off the letters `there` are; those
/// of their own pieces are with their other marks ([`collar_piece`](super::collar_piece)).
pub(super) fn letters_on(
    meta: &PrintMeta<'_>,
    i: usize,
    piece: &PatternPiece,
    place: (DVec2, Turn),
    there: &[(DVec2, f64, String)],
) -> Vec<(DVec2, f64, String)> {
    let mut out = Vec::new();
    for collar in meta.collars.held() {
        let mine = collar.edges.iter().filter(|(p, _)| *p as usize == i);
        out.extend(mine.filter_map(|&(_, e)| {
            let long = piece.edges.get(e as usize)?.len_mm;
            pocket::letter_along(
                piece,
                (e as usize, [0.0, long]),
                collar.labels[0],
                place,
                there,
            )
        }));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_refusal_has_its_sentence() {
        use CollarRefusal::{
            Buttons, Closed, Flounce, NotFront, NotNeckline, Shape, Short, Taken, Tight, Wide,
        };
        let all = [
            NotNeckline,
            Taken,
            NotFront,
            Closed,
            Buttons,
            Wide,
            Tight,
            Short,
            Flounce,
            Shape,
        ];
        let mut said: Vec<&str> = [Lang::En, Lang::It]
            .iter()
            .flat_map(|&lang| all.map(|why| why.text(lang)))
            .collect();
        assert!(said.iter().all(|s| s.ends_with('.') && !s.contains("  ")));
        said.sort_unstable();
        said.dedup();
        assert_eq!(said.len(), 2 * all.len());
    }
}
