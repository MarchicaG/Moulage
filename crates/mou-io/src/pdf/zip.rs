//! The zips the user chose, on the pattern (M8-T11): what the cover says of them, the steps of
//! the sewing they change, and "zip, 22 cm" beside the open stretch of every piece.
//!
//! [`Zips`] is what the core knows of them, for one size. A garment without any prints as it
//! did before there were zips, byte for byte, with the opening the core finds by itself
//! ([`super::Opening`]); with one, that opening is not said.
//!
//! - **On the piece**: a circle on the seam line where the sewing starts, one for each size of a
//!   nested print with its number in it, and the words inside the piece along the stretch that stays open, clear of
//!   the darts, the letters, the notches, the name, the other sizes and the edges of the sheet
//!   ([`words`]). If there is no such place the circle stays alone, and the cover says it all.
//! - **On the cover**: a section with the length to buy, the seam, the side and the margin
//!   ([`section`]); in the order of sewing, how far to sew the seams the zip is in
//!   ([`seam_step`]) and, after the last seam it touches ([`zip_after`]), how to put it in
//!   ([`zip_steps`]).
//!
//! In a nested print a zip can be in a seam at one size and stop before it at another. What is
//! said is made for each size, and the sizes that differ have their own words ([`by_sizes`]):
//! "Sizes IT 38 and 46: … Size IT 54: …".
//!
//! Left and right are those of who wears the garment. The pieces of the two sides are cut
//! alike, so that only one side opens is said in words, on the piece too.

use crate::lang::{self, Lang};
use std::ops::Range;

use glam::DVec2;
use mou_pattern::allowance::NotchMark;
use mou_pattern::seams::{SeamStep, SeamTable, StepKind, letters, zip_after};
use mou_pattern::sheet::{PrintPiece, Sheet, Turn};

use super::canvas::{Align, Canvas, PT_PER_MM};
use super::text::{self, Font};
use super::{
    COVER_WIDTH_MM, Flow, LayerPlace, Nest, OPENING_LINE_MM, OPENING_RADIUS_MM, Opening, PieceInfo,
    boxes_meet, piece_name, place, reading_angle,
};

/// Where a zip is on the garment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZipPlace {
    CentreFront,
    CentreBack,
    /// A seam the garment has on both sides: only that on the left of the wearer opens.
    Left,
    /// The same, of a pair drawn on the right.
    Right,
    /// A seam the garment has once.
    Line,
}

impl ZipPlace {
    /// The words for the left and the right of the wearer.
    pub(super) const fn sides(lang: Lang) -> [&'static str; 2] {
        match lang {
            Lang::En => ["left", "right"],
            Lang::It => ["sinistra", "destra"],
        }
    }

    /// Of a seam that is there twice, the side that opens and the other.
    pub(super) fn side(self, lang: Lang) -> Option<[&'static str; 2]> {
        let [left, right] = Self::sides(lang);
        match self {
            Self::Left => Some([left, right]),
            Self::Right => Some([right, left]),
            Self::CentreFront | Self::CentreBack | Self::Line => None,
        }
    }
}

/// What a step says of the `side` where the seam is sewn whole. `super::pocket::round_step` looks
/// for it, to say instead that the pocket stays open there.
pub(super) fn whole_on(side: &str, lang: Lang) -> String {
    match lang {
        Lang::En => format!("on the {side} from end to end"),
        Lang::It => format!("a {side} per intero"),
    }
}

/// A zip: one to buy and to put in, though it may run over several seams.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Zip {
    /// The same zip has the same number at every size.
    pub id: u32,
    pub place: ZipPlace,
    /// The length to buy, whole centimetres.
    pub cm: u32,
    /// The seam is shorter than what was asked: the opening is as long as it can be.
    pub short: bool,
    /// The length that was asked, whole centimetres; `None` if it is no length to write.
    pub asked_cm: Option<u32>,
    /// The first end of the opening is its top and the second its bottom; otherwise it lies
    /// across the body and the two are just its ends.
    pub upright: bool,
    /// Whether the sewing starts at each end; if not, the opening is open there.
    pub stops: [bool; 2],
}

/// The part of an edge of a piece that stays open for a zip.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ZipEdge {
    /// Index into [`Zips::zips`].
    pub zip: u32,
    /// The seam: index into `SeamTable::seams`.
    pub seam: u32,
    /// The print piece, and the index of its edge.
    pub piece: u32,
    pub edge: u32,
    /// From where to where, mm along the edge from its first point.
    pub open_mm: [f64; 2],
    /// Its margin, in the cutting line.
    pub margin_mm: f64,
    /// The whole edge.
    pub whole: bool,
}

/// Where the sewing starts at an end of a zip, on one piece.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ZipStop {
    /// Index into [`Zips::zips`].
    pub zip: u32,
    /// The seam: index into `SeamTable::seams`.
    pub seam: u32,
    /// The print piece.
    pub piece: u32,
    /// On the seam line, in the frame of the piece.
    pub at: DVec2,
    /// The second end of the opening: the lower one, if it is upright.
    pub lower: bool,
}

/// A seam a zip is in, or that arrives at the stretch it leaves open: it is sewn first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ZipTouch {
    /// Index into [`Zips::zips`].
    pub zip: u32,
    /// Index into `SeamTable::seams`.
    pub seam: u32,
}

/// The zips of a garment at one size.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Zips {
    pub zips: Vec<Zip>,
    pub edges: Vec<ZipEdge>,
    pub stops: Vec<ZipStop>,
    pub touches: Vec<ZipTouch>,
}

impl Zips {
    /// No zip.
    pub const NONE: Self = Self {
        zips: Vec::new(),
        edges: Vec::new(),
        stops: Vec::new(),
        touches: Vec::new(),
    };

    /// The places on piece `i` where the sewing starts, in the frame of the piece.
    pub(super) fn stops_on(&self, i: usize) -> impl Iterator<Item = DVec2> + '_ {
        self.stops
            .iter()
            .filter(move |s| s.piece as usize == i && s.at.is_finite())
            .map(|s| s.at)
    }
}

/// The zips of every size of the print, from the largest (no size: the one of the print).
pub(super) struct Chosen<'a> {
    sizes: Vec<(Option<u32>, &'a Zips)>,
    /// What they are: a slit is written as a zip is (`super::slit`).
    kind: Kind,
    /// The ends at each size that are at a circle of a pocket: none before [`Chosen::beside`].
    shared: Vec<Vec<Shared>>,
}

/// An end of a zip, or of a slit, so near one of the opening of a pocket that the paper shows one
/// circle for both: that of the pocket, which is double.
#[derive(Clone, Copy)]
struct Shared {
    /// Index into [`Zips::zips`].
    zip: u32,
    lower: bool,
    piece: u32,
    /// The edge of the piece it is on.
    edge: u32,
    /// In the frame of the piece.
    at: DVec2,
    /// Whether it is the second circle of the pocket from above.
    second: bool,
}

impl Shared {
    /// What the steps call the circle.
    fn name(self, lang: Lang) -> &'static str {
        match (lang, self.second) {
            (Lang::En, false) => "first double circle",
            (Lang::En, true) => "second double circle",
            (Lang::It, false) => "primo cerchietto doppio",
            (Lang::It, true) => "secondo cerchietto doppio",
        }
    }
}

/// Two circles nearer than this are one on the paper, mm: as wide as that of a pocket.
const SHARED_MM: f64 = 2.0 * super::pocket::RING_MM;

/// What a [`Chosen`] is of: all three are written on a piece in the same way.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Zip,
    Slit,
    Pocket,
}

impl Kind {
    /// What it is called on a piece.
    const fn called(self, lang: Lang) -> &'static str {
        match (lang, self) {
            (Lang::En, Self::Zip) => "zip",
            (Lang::En, Self::Slit) => "slit",
            (Lang::En, Self::Pocket) => "pocket opening",
            (Lang::It, Self::Zip) => "cerniera",
            (Lang::It, Self::Slit) => "spacco",
            (Lang::It, Self::Pocket) => "apertura tasca",
        }
    }

    /// The words at one of its ends.
    const fn ends_here(self, lang: Lang) -> &'static str {
        match (lang, self) {
            (Lang::En, Self::Slit) => "slit ends here",
            (Lang::En, Self::Zip | Self::Pocket) => "zip ends here",
            (Lang::It, Self::Slit) => "fin qui lo spacco",
            (Lang::It, Self::Zip | Self::Pocket) => "fin qui la cerniera",
        }
    }
}

/// "della tua taglia" after the name of a circle, with a space before: in a nested print there is
/// one for each size.
pub(super) const fn of_your_size(nested: bool, lang: Lang) -> &'static str {
    match (nested, lang) {
        (false, _) => "",
        (true, Lang::En) => " for your size",
        (true, Lang::It) => " della tua taglia",
    }
}

/// "seam B", "seams F, G and R"; in Italian the letters alone, as every step names them.
pub(super) fn seams_text(seams: &[u32], lang: Lang) -> String {
    let all = letters_of(seams, lang);
    match lang {
        Lang::En => format!("{} {all}", lang::pick(seams.len(), "seam", "seams")),
        Lang::It => all,
    }
}

/// A zip at every size of the print.
pub(super) struct AtSizes<'a> {
    /// The zip, at the first size that has it.
    pub zip: Zip,
    pub sizes: Vec<AtSize<'a>>,
}

/// A zip at a size of the print.
#[derive(Clone, Copy)]
pub(super) struct AtSize<'a> {
    pub size: Option<u32>,
    /// Which of the sizes of the print it is.
    k: usize,
    of: &'a Zips,
    /// Its index in `of`; `None` if it has no room at this size.
    index: Option<u32>,
}

impl<'a> Chosen<'a> {
    pub fn new(alone: &'a Zips, nest: Option<&Nest<'a>>) -> Self {
        Self::at(alone, nest.map(|n| (n.sizes, n.zips)), Kind::Zip)
    }

    /// The slits of the print, as if they were zips.
    pub fn slits(alone: &'a Zips, nest: Option<&Nest<'a>>) -> Self {
        Self::at(alone, nest.map(|n| (n.sizes, n.slits)), Kind::Slit)
    }

    fn at(alone: &'a Zips, nest: Option<(&[u32], &[&'a Zips])>, kind: Kind) -> Self {
        let sizes = match nest {
            Some((sizes, all)) => {
                let each = sizes.iter().zip(all);
                each.map(|(&size, &z)| (Some(size), z)).collect()
            }
            None => vec![(None, alone)],
        };
        Self {
            sizes,
            kind,
            shared: Vec::new(),
        }
    }

    /// The same beside the `openings` of the pockets, by size: an end that falls on one of theirs
    /// is called as theirs.
    pub fn beside(mut self, openings: &[(Option<u32>, Zips)]) -> Self {
        let each = self.sizes.iter().zip(openings);
        self.shared = each
            .map(|((_, of), (_, pockets))| {
                let mut out = Vec::new();
                for stop in &of.stops {
                    let same = |p: &&ZipStop| {
                        (p.piece, p.seam) == (stop.piece, stop.seam)
                            && p.at.distance(stop.at) <= SHARED_MM
                    };
                    let on = |p: &ZipStop| {
                        let mut edges = pockets.edges.iter();
                        edges.find(|e| (e.zip, e.piece) == (p.zip, p.piece))
                    };
                    let near = pockets.stops.iter().filter(same);
                    out.extend(near.filter_map(|p| {
                        Some(Shared {
                            zip: stop.zip,
                            lower: stop.lower,
                            piece: stop.piece,
                            edge: on(p)?.edge,
                            at: stop.at,
                            second: p.lower,
                        })
                    }));
                }
                out
            })
            .collect();
        self
    }

    /// The ends of zip `index` of size `k` that are at a circle of a pocket.
    fn shared(&self, k: usize, index: Option<u32>) -> impl Iterator<Item = Shared> + '_ {
        let all = self.shared.get(k).into_iter().flatten().copied();
        all.filter(move |s| Some(s.zip) == index)
    }

    /// What is added to the circle of a slit where it is one of a pocket: in brackets, with a
    /// space before; nothing elsewhere.
    pub fn shared_note(&self, slit: &AtSizes<'_>, lang: Lang) -> String {
        let mut names: Vec<(&str, Vec<u32>)> = Vec::new();
        let mut count = 0;
        for (at, _) in slit.held() {
            let Some(shared) = self.shared(at.k, at.index).next() else {
                continue;
            };
            count += 1;
            match names
                .iter_mut()
                .find(|(name, _)| *name == shared.name(lang))
            {
                Some((_, sizes)) => sizes.extend(at.size),
                None => names.push((shared.name(lang), at.size.into_iter().collect())),
            }
        }
        let whole = count == slit.held().count() && names.len() == 1;
        let said: Vec<String> = names
            .iter_mut()
            .map(|(name, sizes)| {
                sizes.sort_unstable();
                let is = match lang {
                    Lang::En => format!("it is the {name} of the pocket"),
                    Lang::It => format!("\u{E8} il {name} della tasca"),
                };
                if whole {
                    is
                } else {
                    format!("{} {is}", at_sizes(sizes, lang))
                }
            })
            .collect();
        if said.is_empty() {
            String::new()
        } else {
            format!(" ({})", said.join("; "))
        }
    }

    /// The zips [`found`].
    pub fn of(found: &'a [(Option<u32>, Zips)]) -> Self {
        let sizes = found.iter().map(|(size, zips)| (*size, zips)).collect();
        Self {
            sizes,
            kind: Kind::Zip,
            shared: Vec::new(),
        }
    }

    /// The openings of the pockets, as if they were zips.
    pub fn pockets(openings: &'a [(Option<u32>, Zips)]) -> Self {
        Self {
            kind: Kind::Pocket,
            ..Self::of(openings)
        }
    }

    pub fn is_empty(&self) -> bool {
        self.sizes.iter().all(|(_, z)| z.zips.is_empty())
    }

    /// Where the zip of the garment is and its length at every size that has it; `None` if
    /// there is not just one.
    pub fn only(&self) -> Option<(ZipPlace, Vec<u32>)> {
        let list = self.list();
        let [zip] = list.as_slice() else { return None };
        Some((zip.zip.place, zip.held().map(|(_, z)| z.cm).collect()))
    }

    pub fn list(&self) -> Vec<AtSizes<'a>> {
        let mut out: Vec<AtSizes<'a>> = Vec::new();
        for &zip in self.sizes.iter().flat_map(|(_, of)| &of.zips) {
            if out.iter().any(|z| z.zip.id == zip.id) {
                continue;
            }
            let index = |of: &Zips| {
                let mut all = (0..).zip(&of.zips);
                all.find(|(_, z)| z.id == zip.id).map(|(i, _)| i)
            };
            let sizes = self
                .sizes
                .iter()
                .enumerate()
                .map(|(k, &(size, of))| AtSize {
                    size,
                    k,
                    of,
                    index: index(of),
                });
            out.push(AtSizes {
                zip,
                sizes: sizes.collect(),
            });
        }
        out
    }

    pub fn nested(&self) -> bool {
        self.sizes.len() > 1
    }
}

impl<'a> AtSize<'a> {
    pub fn zip(&self) -> Option<&'a Zip> {
        self.of.zips.get(self.index? as usize)
    }

    fn edges(self) -> impl Iterator<Item = &'a ZipEdge> {
        let edges = self.of.edges.iter();
        edges.filter(move |e| Some(e.zip) == self.index)
    }

    /// The seams it opens, in the order of their letters.
    pub fn seams(self) -> Vec<u32> {
        let mut out: Vec<u32> = self.edges().map(|e| e.seam).collect();
        out.sort_unstable();
        out.dedup();
        out
    }
}

/// The length of a zip at `sizes` if it is the same at all that have it.
fn one_length(sizes: &[AtSize<'_>]) -> Option<u32> {
    let mut all = sizes.iter().filter_map(|s| Some(s.zip()?.cm));
    let first = all.next()?;
    all.all(|cm| cm == first).then_some(first)
}

impl<'a> AtSizes<'a> {
    /// Its length if it is the same at every size that has it.
    fn one_length(&self) -> Option<u32> {
        one_length(&self.sizes)
    }

    /// The sizes that have it, with the zip there.
    pub fn held(&self) -> impl Iterator<Item = (AtSize<'a>, &'a Zip)> {
        self.sizes.iter().filter_map(|s| Some((*s, s.zip()?)))
    }

    /// "22 cm", or for each size "35 cm for size IT 46 and 34 cm for size IT 44" ("35 cm per la 46
    /// e 34 cm per la 44").
    pub fn lengths(&self, lang: Lang) -> String {
        if let Some(cm) = self.one_length() {
            return format!("{cm} cm");
        }
        let each: Vec<String> = self
            .held()
            .filter_map(|(s, z)| {
                let (cm, size) = (z.cm, s.size?);
                Some(match lang {
                    Lang::En => format!("{cm} cm for size IT {size}"),
                    Lang::It => format!("{cm} cm per la {size}"),
                })
            })
            .collect();
        and(&each, lang)
    }

    /// Whether a notch is drawn along its open stretch at some size: on `edge` of the pieces
    /// that `piece` gives, by size and index, or on any edge.
    pub fn notched<'p>(
        &self,
        piece: impl Fn(usize, usize) -> Option<&'p PrintPiece<'p>>,
        edge: Option<u32>,
    ) -> bool {
        self.sizes.iter().enumerate().any(|(k, s)| {
            let mut edges = s.edges().filter(|e| edge.is_none_or(|on| e.edge == on));
            edges.any(|e| {
                piece(k, e.piece as usize).is_some_and(|p| {
                    let line = p.piece.edge_points(e.edge as usize);
                    p.notches.iter().any(|m| meets_open(line, m, e))
                })
            })
        })
    }

    /// Whether it is open at both ends, so that its two halves come apart; `None` if it is at
    /// some sizes only.
    fn parts(&self) -> Option<bool> {
        let mut all = self.held().map(|(_, z)| comes_apart(z));
        let first = all.next()?;
        all.all(|p| p == first).then_some(first)
    }
}

/// Whether the notch `mark` is one of the open stretch of `e`, whose points are `line`: the way
/// it is drawn leads to the stretch from within its margin.
fn meets_open(line: &[DVec2], mark: &NotchMark, e: &ZipEdge) -> bool {
    let Some(dir) = (mark.to - mark.from).try_normalize() else {
        return false;
    };
    let mut before = 0.0;
    line.windows(2).any(|w| {
        let along = w[1] - w[0];
        let (from, len) = (before, along.length());
        before += len;
        let det = dir.perp_dot(along);
        if det.abs() < 1e-9 {
            return false;
        }
        let to = w[0] - mark.from;
        let (deep, at) = (to.perp_dot(along) / det, to.perp_dot(dir) / det);
        let mm = from + at * len;
        (-0.01..=1.01).contains(&at)
            && (-0.5..=e.margin_mm + 0.5).contains(&deep)
            && (e.open_mm[0]..=e.open_mm[1]).contains(&mm)
    })
}

fn comes_apart(zip: &Zip) -> bool {
    zip.stops == [false; 2]
}

/// The sizes that say the same, `all` being what each says: by the smallest size of each group,
/// those of a group from the smallest.
pub(super) fn groups<T: PartialEq>(
    all: impl Iterator<Item = (Option<u32>, T)>,
) -> Vec<(Vec<u32>, T)> {
    let mut out: Vec<(Vec<u32>, T)> = Vec::new();
    for (size, said) in all {
        let at = out.iter().position(|(_, other)| *other == said);
        let at = at.unwrap_or_else(|| {
            out.push((Vec::new(), said));
            out.len() - 1
        });
        out[at].0.extend(size);
    }
    for (sizes, _) in &mut out {
        sizes.sort_unstable();
    }
    out.sort_by_key(|(sizes, _)| sizes.first().copied());
    out
}

/// "size IT 54", "sizes IT 38 and 46" (sizes are Italian: decision 9 of M9).
pub(super) fn sizes_text(sizes: &[u32], lang: Lang) -> String {
    let all: Vec<String> = sizes.iter().map(u32::to_string).collect();
    let head = match lang {
        Lang::En => lang::pick(all.len(), "size IT", "sizes IT"),
        Lang::It => lang::pick(all.len(), "taglia", "taglie"),
    };
    format!("{head} {}", and(&all, lang))
}

/// What every size says, once if they all say the same: "Sizes IT 38 and 46: … Size IT
/// 54: …".
pub(super) fn by_sizes(all: impl Iterator<Item = (Option<u32>, String)>, lang: Lang) -> String {
    let groups = groups(all);
    if let [(_, said)] = groups.as_slice() {
        return said.clone();
    }
    let each: Vec<String> = groups
        .iter()
        .map(|(sizes, said)| for_sizes(sizes, said, lang))
        .collect();
    each.join(" ")
}

/// "Sizes IT 38 and 46: sew …", of a sentence that starts with a capital.
pub(super) fn for_sizes(sizes: &[u32], said: &str, lang: Lang) -> String {
    let lowered = |text: &str, up: bool| {
        let mut chars = text.chars();
        let first = chars.next().map(|c| {
            if up {
                c.to_ascii_uppercase()
            } else {
                c.to_ascii_lowercase()
            }
        });
        first.into_iter().chain(chars).collect::<String>()
    };
    format!(
        "{}: {}",
        lowered(&sizes_text(sizes, lang), true),
        lowered(said, false)
    )
}

/// "A", "A and B", "A, B and C".
pub(super) fn and(all: &[String], lang: Lang) -> String {
    lang::list(all, lang)
}

pub(super) fn letters_of(seams: &[u32], lang: Lang) -> String {
    let all: Vec<String> = seams.iter().map(|&s| letters(s).to_string()).collect();
    and(&all, lang)
}

/// The zip for the opening the core finds by itself (D116), at every size: without a zip of the
/// user, a garment with a waistband has to have it in before the band closes over its top.
pub(super) fn found(
    openings: &[(Option<u32>, &[Opening])],
    seams: &SeamTable,
) -> Vec<(Option<u32>, Zips)> {
    let one = |of: &[Opening]| {
        let Some(first) = of.first().filter(|o| o.total_mm.is_finite()) else {
            return Zips::NONE;
        };
        let runs = of.iter().flat_map(|o| {
            let run = seams.runs.iter().find(|r| r.seams.start == o.run);
            let seams = run.map_or(o.run..o.run + 1, |r| r.seams.clone());
            seams.map(|seam| (seam, o.whole))
        });
        let edges = runs.map(|(seam, whole)| {
            let side = seams.seams.get(seam as usize).map(|s| s.sides[0]);
            ZipEdge {
                zip: 0,
                seam,
                piece: side.map_or(u32::MAX, |s| s.piece),
                edge: side.map_or(u32::MAX, |s| s.edge),
                // Not written: the opening has its own mark, and the margin is that of any seam.
                open_mm: [f64::NAN; 2],
                margin_mm: f64::NAN,
                whole,
            }
        });
        Zips {
            zips: vec![Zip {
                id: 0,
                place: if first.back {
                    ZipPlace::CentreBack
                } else {
                    ZipPlace::CentreFront
                },
                cm: whole_cm(first.total_mm),
                short: false,
                asked_cm: None,
                upright: true,
                stops: [false, of.iter().any(|o| !o.whole)],
            }],
            edges: edges.collect(),
            ..Zips::NONE
        }
    };
    openings.iter().map(|&(size, of)| (size, one(of))).collect()
}

/// The longest zip for an opening of `mm`, whole centimetres.
fn whole_cm(mm: f64) -> u32 {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "at least 1, and an opening is a metre at most"
    )]
    let cm = ((mm + 0.01) / 10.0).floor().max(1.0) as u32;
    cm
}

/// The step that puts in the zip [`found`]; nothing without an opening.
pub(super) fn found_step(zips: &Chosen<'_>, lang: Lang) -> Option<String> {
    zips.list().first().map(|zip| zip_step(zip, true, lang))
}

// --- The cover -----------------------------------------------------------------------------------

/// The section of the zips on the cover: what to buy and where it goes. Nothing without zips.
pub(super) fn section(
    c: &mut Canvas,
    chosen: &Chosen<'_>,
    seams: &SeamTable,
    names: &[String],
    flow: &mut Flow,
    x: f64,
    lang: Lang,
) {
    let list = chosen.list();
    if list.is_empty() {
        return;
    }
    let title = match lang {
        Lang::En => lang::pick(list.len(), "Zip", "Zips"),
        Lang::It => lang::pick(list.len(), "Cerniera", "Cerniere"),
    };
    flow.title(c, x, title);
    let mut write = |font: Font, said: &str| {
        for part in text::wrap(font, 9.0, COVER_WIDTH_MM * PT_PER_MM, said) {
            flow.line(c, font, 9.0, x, &part);
        }
    };
    for zip in &list {
        write(Font::Regular, &buy_text(zip, chosen, seams, names, lang));
        for said in warnings(zip, lang) {
            write(Font::Bold, &said);
        }
    }
    let along = match lang {
        Lang::En => lang::pick(list.len(), "Along the zip", "Along the zips"),
        Lang::It => lang::pick(list.len(), "Lungo la cerniera", "Lungo le cerniere"),
    };
    if let Some(said) = margin_text(chosen, along, lang) {
        write(Font::Regular, &said);
    }
    flow.gap(3.0);
}

/// The margin `along` the zips, which is wider than that of the other seams unless the user chose
/// another; the range of them if they differ.
pub(super) fn margin_text(chosen: &Chosen<'_>, along: &str, lang: Lang) -> Option<String> {
    let edges = chosen.sizes.iter().flat_map(|(_, of)| &of.edges);
    let (lo, hi) = edges.fold((f64::MAX, f64::MIN), |(lo, hi), e| {
        (lo.min(e.margin_mm), hi.max(e.margin_mm))
    });
    if !(lo.is_finite() && lo <= hi) {
        return None;
    }
    let mm = |mm: f64| {
        let said = ((mm * 10.0).round() / 10.0).to_string();
        match lang {
            Lang::En => said,
            Lang::It => said.replace('.', ","),
        }
    };
    let (lo, hi) = (mm(lo), mm(hi));
    let one = lo == hi;
    Some(match lang {
        Lang::En => {
            let wide = if one {
                format!("{lo} mm")
            } else {
                format!("from {lo} to {hi} mm")
            };
            format!("{along} the seam allowance is {wide}, already included in the cutting line.")
        }
        Lang::It => {
            let wide = if one {
                format!("\u{E8} di {lo} mm")
            } else {
                format!("va da {lo} a {hi} mm")
            };
            format!(
                "{along} il margine di cucitura {wide}, gi\u{E0} compreso nella linea di taglio."
            )
        }
    })
}

/// "You need a zip of 22 cm. It goes …".
fn buy_text(
    zip: &AtSizes<'_>,
    chosen: &Chosen<'_>,
    seams: &SeamTable,
    names: &[String],
    lang: Lang,
) -> String {
    let same = chosen.nested() && zip.one_length().is_some();
    let all_sizes = match lang {
        _ if !same => "",
        Lang::En => ", the same for every size",
        Lang::It => ", per tutte le taglie",
    };
    let parts = match (lang, zip.parts()) {
        (Lang::En, Some(true)) => "; get an open-ended one, the kind that comes apart completely",
        (Lang::En, Some(false)) => "; if you can only find a longer one, it can be shortened",
        (Lang::It, Some(true)) => {
            "; prendila divisibile, di quelle che si aprono in due fino in fondo"
        }
        (Lang::It, Some(false)) => "; se la trovi solo pi\u{F9} lunga, si pu\u{F2} accorciare",
        // Said with where it goes at each size.
        (_, None) => "",
    };
    let at = zip.held().map(|(s, z)| {
        // The opening found by itself, open down to the seam below it: no circle there.
        let to_seam = s.of.stops.is_empty() && s.edges().all(|e| e.whole);
        let shared = chosen.shared(s.k, s.index).next();
        let mut said = place_text(z, to_seam, shared, &s.seams(), seams, names, lang);
        if zip.parts().is_none() && comes_apart(z) {
            said.push_str(match lang {
                Lang::En => " Get an open-ended one, the kind that comes apart completely.",
                Lang::It => " Prendila divisibile, di quelle che si aprono in due fino in fondo.",
            });
        }
        (s.size, said)
    });
    let (lengths, at) = (zip.lengths(lang), by_sizes(at, lang));
    match lang {
        Lang::En => format!("You need a zip of {lengths}{all_sizes}{parts}. {at}"),
        Lang::It => format!("Ti serve una cerniera di {lengths}{all_sizes}{parts}. {at}"),
    }
}

/// "It goes at the centre back, in seams I and O, from the top down to the circle.", `on` being the
/// seams it opens; `to_seam`: it ends at the end of the last.
fn place_text(
    zip: &Zip,
    to_seam: bool,
    shared: Option<Shared>,
    on: &[u32],
    seams: &SeamTable,
    names: &[String],
    lang: Lang,
) -> String {
    let joined = joined_text(on, seams, names, lang);
    // One of a pocket has another name; two are just the two circles.
    let circle = shared.map(|s| s.name(lang));
    let other = zip.place.side(lang).map(|[_, other]| other);
    match lang {
        Lang::En => {
            let which = lang::pick(on.len(), "in seam", "in seams");
            let place = match zip.place {
                ZipPlace::CentreFront => "at the centre front, ",
                ZipPlace::CentreBack => "at the centre back, ",
                ZipPlace::Left => "only on the wearer's left, ",
                ZipPlace::Right => "only on the wearer's right, ",
                ZipPlace::Line => "",
            };
            let circle = circle.unwrap_or("circle");
            let span = match (zip.upright, zip.stops) {
                (_, [false, false]) => "along the whole length".to_owned(),
                (_, [true, true]) => "between the two circles".to_owned(),
                (true, [false, true]) if to_seam => {
                    "from the top to the bottom of the seam".to_owned()
                }
                (true, [false, true]) => format!("from the top down to the {circle}"),
                (true, [true, false]) => format!("from the bottom up to the {circle}"),
                (false, _) => format!("as far as the {circle}"),
            };
            let other = other.map_or_else(String::new, |other| {
                format!(" On the {other} the same seam is sewn closed all the way.")
            });
            format!("It goes {place}{which} {joined}, {span}.{other}")
        }
        Lang::It => {
            let which = lang::pick(on.len(), "nella cucitura", "nelle cuciture");
            let place = match zip.place {
                ZipPlace::CentreFront => "al centro davanti, ",
                ZipPlace::CentreBack => "al centro dietro, ",
                ZipPlace::Left => "solo sul lato sinistro di chi indossa il capo, ",
                ZipPlace::Right => "solo sul lato destro di chi indossa il capo, ",
                ZipPlace::Line => "",
            };
            let circle = circle.unwrap_or("cerchietto");
            let span = match (zip.upright, zip.stops) {
                (_, [false, false]) => "per tutta la lunghezza".to_owned(),
                (_, [true, true]) => "tra i due cerchietti".to_owned(),
                (true, [false, true]) if to_seam => {
                    "dall'alto fino in fondo alla cucitura".to_owned()
                }
                (true, [false, true]) => format!("dall'alto fino al {circle}"),
                (true, [true, false]) => format!("dal basso fino al {circle}"),
                (false, _) => format!("fino al {circle}"),
            };
            let other = other.map_or_else(String::new, |other| {
                format!(" A {other} la stessa cucitura si chiude tutta.")
            });
            format!("Va {place}{which} {joined}, {span}.{other}")
        }
    }
}

/// The letters of the seams `on`, each with the pieces it joins: "C (Front with Back)".
pub(super) fn joined_text(on: &[u32], seams: &SeamTable, names: &[String], lang: Lang) -> String {
    let joined: Vec<String> = on
        .iter()
        .map(|&s| {
            let letter = letters(s);
            match seams.seams.get(s as usize).map(|s| &s.sides) {
                Some([a, b]) if !b.twin && a.piece != b.piece => {
                    let (a, b) = (piece_name(names, a.piece), piece_name(names, b.piece));
                    match lang {
                        Lang::En => format!("{letter} ({a} with {b})"),
                        Lang::It => format!("{letter} ({a} con {b})"),
                    }
                }
                Some([a, b]) if !b.twin => format!("{letter} ({})", piece_name(names, a.piece)),
                _ => letter.to_string(),
            }
        })
        .collect();
    and(&joined, lang)
}

/// "in size IT 54", "in sizes IT 38 and 46".
pub(super) fn at_sizes(sizes: &[u32], lang: Lang) -> String {
    let all: Vec<String> = sizes.iter().map(u32::to_string).collect();
    let head = match lang {
        Lang::En => lang::pick(all.len(), "in size IT", "in sizes IT"),
        Lang::It => lang::pick(all.len(), "alla taglia", "alle taglie"),
    };
    format!("{head} {}", and(&all, lang))
}

/// What to mind of a zip: the sizes its seam is too short at, those it has no room at.
fn warnings(zip: &AtSizes<'_>, lang: Lang) -> Vec<String> {
    let mut out = Vec::new();
    let sizes = |pick: &dyn Fn(Option<&Zip>) -> bool| -> Vec<u32> {
        let picked = zip.sizes.iter().filter(|s| pick(s.zip()));
        picked.filter_map(|s| s.size).collect()
    };
    if zip.held().any(|(_, z)| z.short) {
        let on = sizes(&|z| z.is_some_and(|z| z.short));
        let at = at_these(&on, lang);
        let one = zip.one_length().is_some();
        let asked = zip.held().find_map(|(_, z)| z.asked_cm.filter(|_| z.short));
        let asked = asked.map_or_else(String::new, |cm| format!(" ({cm} cm)"));
        let lengths = zip.lengths(lang);
        out.push(match lang {
            Lang::En => {
                let buy = if one {
                    "one of"
                } else {
                    "the length for your size:"
                };
                format!(
                    "Warning: {at} the seam is shorter than the zip you chose{asked}. Buy {buy} \
                     {lengths}."
                )
            }
            Lang::It => {
                let buy = if one {
                    "quella di"
                } else {
                    "la lunghezza della tua taglia:"
                };
                format!(
                    "Attenzione: {at} la cucitura \u{E8} pi\u{F9} corta della cerniera \
                     scelta{asked}. Compra {buy} {lengths}."
                )
            }
        });
    }
    let without = sizes(&|z| z.is_none());
    if !without.is_empty() {
        let at = at_sizes(&without, lang);
        out.push(match lang {
            Lang::En => format!(
                "Warning: {at} there is no room for this zip. Print the size you need by itself."
            ),
            Lang::It => format!(
                "Attenzione: {at} questa cerniera non ci sta. Stampa da sola la taglia che ti \
                 serve."
            ),
        });
    }
    out
}

/// [`at_sizes`], or "in this size" of a print of one.
pub(super) fn at_these(sizes: &[u32], lang: Lang) -> String {
    match lang {
        _ if !sizes.is_empty() => at_sizes(sizes, lang),
        Lang::En => "in this size".to_owned(),
        Lang::It => "a questa taglia".to_owned(),
    }
}

/// The step that sews the seams `run`, all in one go, if a zip leaves something of them open at
/// some size; `pairs`: "F to F", as every step says them; `plain`: the step at a size where
/// they are sewn whole. Sizes without any zip have the warning of the cover instead.
pub(super) fn seam_step(
    chosen: &Chosen<'_>,
    kind: StepKind,
    run: &Range<u32>,
    pairs: &str,
    plain: &str,
    lang: Lang,
) -> Option<String> {
    let mine = of_your_size(chosen.nested(), lang);
    let with = chosen.sizes.iter().enumerate();
    let steps: Vec<_> = with
        .filter(|(_, (_, of))| !of.zips.is_empty())
        .map(|(k, &(size, of))| {
            let shared = chosen.shared.get(k).map_or(&[][..], Vec::as_slice);
            (size, size_step(of, shared, kind, run, pairs, mine, lang))
        })
        .collect();
    if steps.iter().all(|(_, step)| step.is_none()) {
        return None;
    }
    let each = steps.into_iter();
    Some(by_sizes(
        each.map(|(size, step)| (size, step.unwrap_or_else(|| plain.to_owned()))),
        lang,
    ))
}

/// [`seam_step`] at the size of `zips`; `None` if they are sewn whole there.
fn size_step(
    zips: &Zips,
    shared: &[Shared],
    kind: StepKind,
    run: &Range<u32>,
    pairs: &str,
    mine: &str,
    lang: Lang,
) -> Option<String> {
    let edges = || zips.edges.iter().filter(|e| run.contains(&e.seam));
    let first = edges().map(|e| e.zip).min()?;
    let zip = zips.zips.get(first as usize)?;
    let several = edges().any(|e| e.zip != first);
    let on: Vec<u32> = run.clone().collect();
    let names = letters_of(&on, lang);
    let whole = |s: u32| edges().any(|e| (e.zip, e.seam) == (first, s) && e.whole);
    if on.iter().all(|&s| whole(s)) {
        return Some(open_step(zip, pairs, &names, on.len(), lang));
    }
    let stop = |lower: bool| {
        let mut stops = zips.stops.iter();
        stops.any(|s| s.zip == first && s.lower == lower && run.contains(&s.seam))
    };
    // The circle is one of a pocket: that is what is seen on the paper.
    let shared = |lower: bool| {
        let mut all = shared.iter();
        all.find(|s| s.zip == first && s.lower == lower && zips_on(zips, s, run))
    };
    let circle = shared(true).or(shared(false)).map(|s| s.name(lang));
    let stops = [stop(false), stop(true)];
    // Of two circles, those that have another name.
    let named = [false, true].map(|lower| shared(lower).map(|s| s.name(lang)));
    let which = named_circles(named, lang);
    let how = match lang {
        Lang::En => {
            let circle = circle.unwrap_or("circle");
            match (zip.upright, stops) {
                _ if several => {
                    format!("leaving open the stretches for the zips, marked by the circles{mine}")
                }
                (true, [false, true]) => format!(
                    "from the bottom up to the {circle}{mine}; the part above stays open for the \
                     zip"
                ),
                (true, [true, false]) => format!(
                    "from the top down to the {circle}{mine}; the part below stays open for the \
                     zip"
                ),
                (_, [true, true]) => {
                    format!(
                        "from each end to the nearest circle{mine}{which}; the part between the \
                         circles stays open for the zip"
                    )
                }
                _ => format!("as far as the {circle}{mine}; the part for the zip stays open"),
            }
        }
        Lang::It => {
            let circle = circle.unwrap_or("cerchietto");
            match (zip.upright, stops) {
                _ if several => {
                    format!(
                        "lasciando aperti i tratti delle cerniere, segnati dai cerchietti{mine}"
                    )
                }
                (true, [false, true]) => {
                    format!("dal basso fino al {circle}{mine}; sopra resta aperto per la cerniera")
                }
                (true, [true, false]) => {
                    format!("dall'alto fino al {circle}{mine}; sotto resta aperto per la cerniera")
                }
                (_, [true, true]) => {
                    format!(
                        "dai due capi fino ai cerchietti{mine}{which}; in mezzo resta aperto per \
                         la cerniera"
                    )
                }
                _ => format!("fino al {circle}{mine}; il tratto della cerniera resta aperto"),
            }
        }
    };
    Some(sewn_step(zip, kind, pairs, &how, lang))
}

/// Which of the two circles of a zip, the upper and the lower, have a name of their own.
fn named_circles([upper, lower]: [Option<&str>; 2], lang: Lang) -> String {
    let words = match lang {
        Lang::En => ["upper", "lower"],
        Lang::It => ["sopra", "sotto"],
    };
    let one = |at: &str, name: Option<&str>| {
        name.map_or_else(String::new, |name| match lang {
            Lang::En => format!(" (the {at} one is the {name})"),
            Lang::It => format!(", quello {at} \u{E8} il {name}"),
        })
    };
    one(words[0], upper) + &one(words[1], lower)
}

/// The step of `count` seams `names` that a zip leaves open from end to end.
fn open_step(zip: &Zip, pairs: &str, names: &str, count: usize, lang: Lang) -> String {
    let sides = zip.place.side(lang);
    match lang {
        Lang::En => {
            let (they, stay) = lang::pick(count, ("it", "stays"), ("they", "stay"));
            match sides {
                Some([side, other]) => format!(
                    "Sew {pairs} only on the {other}: on the {side} {names} {stay} completely open \
                     for the zip."
                ),
                None => format!("Do not sew {names}: {they} {stay} completely open for the zip."),
            }
        }
        Lang::It => {
            let open = lang::pick(count, "resta tutta aperta", "restano tutte aperte");
            match sides {
                Some([side, other]) => {
                    format!("Cuci {pairs} solo a {other}: a {side} {names} {open} per la cerniera.")
                }
                None => format!("Non cucire {names}: {open} per la cerniera."),
            }
        }
    }
}

/// The step of seams a zip leaves open in part: `how` far they are sewn.
fn sewn_step(zip: &Zip, kind: StepKind, pairs: &str, how: &str, lang: Lang) -> String {
    let gathered = match lang {
        _ if kind != StepKind::Gathered => "",
        Lang::En => ", gathering the longer side",
        Lang::It => ", arricciando il lato pi\u{F9} lungo",
    };
    let sides = zip.place.side(lang);
    let sides = sides.map(|[side, other]| (side, whole_on(other, lang)));
    match (lang, kind, sides) {
        (Lang::En, StepKind::Close, _) => format!("Join the two halves: sew {pairs} {how}."),
        // `super::pocket::round_step` looks for "on the left".
        (Lang::En, _, Some((side, whole))) => {
            format!("Sew {pairs}{gathered}: {whole}, on the {side} {how}.")
        }
        (Lang::En, StepKind::Gathered, None) => format!("Sew {pairs}{gathered}, {how}."),
        (Lang::En, _, None) => format!("Sew {pairs} {how}."),
        (Lang::It, StepKind::Close, _) => format!("Unisci le due met\u{E0}: cuci {pairs} {how}."),
        (Lang::It, _, Some((side, whole))) => {
            format!("Cuci {pairs}{gathered}: {whole}, a {side} {how}.")
        }
        (Lang::It, _, None) => format!("Cuci {pairs}{gathered} {how}."),
    }
}

/// Whether the end `s` is on one of the seams `run`.
fn zips_on(zips: &Zips, s: &Shared, run: &Range<u32>) -> bool {
    let mut stops = zips.stops.iter();
    stops.any(|t| (t.zip, t.lower, t.piece) == (s.zip, s.lower, s.piece) && run.contains(&t.seam))
}

/// The steps that put in the zips that go after a step of `steps` in `k` ([`zip_after`]): in a
/// nested print after what each touches at any size. The first zip of the garment says how it
/// is done. That with the `id` of `fly` has the steps of the fly instead.
pub(super) fn zip_steps(
    chosen: &Chosen<'_>,
    fly: Option<&(u32, Vec<String>)>,
    steps: &[SeamStep],
    k: Range<usize>,
    lang: Lang,
) -> Vec<String> {
    let after = |zip: &AtSizes<'_>| step_before(zip, steps);
    let mut list = chosen.list();
    list.sort_by_key(after);
    let of_fly = |z: &AtSizes<'_>| fly.filter(|(id, _)| *id == z.zip.id);
    let first = list.iter().position(|z| of_fly(z).is_none());
    list.iter()
        .enumerate()
        .filter(|(_, z)| after(z).is_some_and(|at| k.contains(&at)))
        .flat_map(|(n, z)| match of_fly(z) {
            Some((_, said)) => said.clone(),
            None => vec![zip_step(z, first == Some(n), lang)],
        })
        .collect()
}

/// Whether a zip is put in after step `at` of `steps`, or right after it ([`zip_steps`]).
pub(super) fn any_after(chosen: &Chosen<'_>, steps: &[SeamStep], at: usize) -> bool {
    let list = chosen.list();
    list.iter()
        .any(|zip| step_before(zip, steps).is_some_and(|k| k >= at))
}

/// The step of `steps` that `zip` goes after: in a nested print, after what it touches at any size.
fn step_before(zip: &AtSizes<'_>, steps: &[SeamStep]) -> Option<usize> {
    zip_after(steps, |seam| {
        zip.sizes.iter().any(|s| {
            let mut touches = s.of.touches.iter();
            touches.any(|t| Some(t.zip) == s.index && t.seam == seam)
        })
    })
}

/// How much [`zip_text`] says of how a zip is put in.
#[derive(Clone, Copy)]
enum Told {
    /// All of it.
    Full,
    /// As the first of the garment.
    AsFirst,
    /// As at the sizes just said.
    Same,
}

fn zip_step(zip: &AtSizes<'_>, first: bool, lang: Lang) -> String {
    let groups = groups(zip.held().map(|(s, z)| {
        // What the text says of the zip, but for its length.
        (s.size, (s.seams(), z.stops, z.upright))
    }));
    let told = if first { Told::Full } else { Told::AsFirst };
    if let [(_, (seams, ..))] = groups.as_slice() {
        return zip_text(&zip.zip, seams, zip.one_length(), told, lang);
    }
    let each = groups.iter().enumerate().map(|(n, (sizes, (seams, ..)))| {
        let of: Vec<AtSize<'_>> = zip
            .sizes
            .iter()
            .filter(|s| s.size.is_some_and(|s| sizes.contains(&s)))
            .copied()
            .collect();
        let here = of.first().and_then(AtSize::zip).unwrap_or(&zip.zip);
        let told = if n == 0 { told } else { Told::Same };
        for_sizes(
            sizes,
            &zip_text(here, seams, one_length(&of), told, lang),
            lang,
        )
    });
    each.collect::<Vec<_>>().join(" ")
}

fn zip_text(zip: &Zip, seams: &[u32], cm: Option<u32>, told: Told, lang: Lang) -> String {
    let side = zip.place.side(lang).map(|[side, _]| side);
    let on = seams_text(seams, lang);
    match lang {
        Lang::En => {
            let length = cm.map_or_else(String::new, |cm| format!("{cm} cm "));
            let side = side.map_or_else(String::new, |side| format!(", on the {side}"));
            let head = format!("Put the {length}zip into {on}{side}");
            let across = match (zip.upright, zip.stops) {
                (_, [false, false]) => "",
                (true, [true, true]) => " and across the top and the bottom",
                (false, [true, true]) => " and across at the two circles",
                (true, [false, true]) => " and across the bottom",
                (true, [true, false]) => " and across the top",
                (false, _) => " and across at the circle",
            };
            match told {
                Told::Full => format!(
                    "{head}. Tack the opening closed, that is, sew it with long loose stitches. Press \
                     the seam allowances open. On the wrong \
                     side, lay the zip face down, with its teeth on the seam. Sew it along both \
                     sides{across}. Then take out the tacking."
                ),
                Told::AsFirst => {
                    format!("{head}, as you did the first: sew it along both sides{across}.")
                }
                Told::Same => format!("{head}, in the same way: sew it along both sides{across}."),
            }
        }
        Lang::It => {
            let length = cm.map_or_else(String::new, |cm| format!(" di {cm} cm"));
            let side = side.map_or_else(String::new, |side| format!(", a {side}"));
            let head = format!("Metti la cerniera{length} in {on}{side}");
            let across = match (zip.upright, zip.stops) {
                (_, [false, false]) => "",
                (true, [true, true]) => " e di traverso in cima e in fondo",
                (false, [true, true]) => " e di traverso ai due cerchietti",
                (true, [false, true]) => " e di traverso in fondo",
                (true, [true, false]) => " e di traverso in cima",
                (false, _) => " e di traverso al cerchietto",
            };
            match told {
                Told::Full => format!(
                    "{head}: imbastisci chiuso il tratto, cio\u{E8} cucilo con punti lunghi e lenti, e \
                     stira aperti i margini; sul rovescio \
                     appoggia la cerniera a faccia in gi\u{F9}, con i denti sulla cucitura; cucila \
                     lungo i due lati{across}, poi togli l'imbastitura."
                ),
                Told::AsFirst => {
                    format!("{head}, come la prima: cucila lungo i due lati{across}.")
                }
                Told::Same => {
                    format!("{head}, allo stesso modo: cucila lungo i due lati{across}.")
                }
            }
        }
    }
}

// --- On the pieces -------------------------------------------------------------------------------

/// Words on a piece, in the plane: centre, angle, size in pt.
pub(super) struct Words {
    at: DVec2,
    angle: f64,
    size: f64,
    text: String,
    area: [DVec2; 2],
}

/// How far the middle of the words is from the seam line, mm: beside it, or where there is no
/// room there, further in.
const NEAR_MM: [f64; 4] = [4.5, 7.0, 10.0, 13.0];
const FAR_MM: [f64; 6] = [16.0, 20.0, 25.0, 30.0, 36.0, 42.0];
/// The sizes of the words, pt, the first tried first.
const WORDS_PT: [f64; 3] = [8.0, 7.0, 6.0];
/// The number of a size in its circle, pt, and how far apart two circles are for both to have
/// one, mm.
const STOP_SIZE_PT: f64 = 6.5;
const STOP_SIZE_APART_MM: f64 = 5.0;
/// Step of the search along the seam, mm.
const STEP_MM: f64 = 2.0;
/// Between the words and any line, mm.
const CLEAR_MM: f64 = 1.0;

/// The words of the zips on piece `i`: beside each of its edges that stays open, for whoever
/// has only that edge in hand. A place is one where the words are inside the piece, off
/// every line and mark of it at every size, and whole on one sheet.
pub(super) fn words(
    chosen: &Chosen<'_>,
    i: usize,
    p: &PrintPiece<'_>,
    info: &PieceInfo,
    sheet: &Sheet,
    nest: Option<&Nest<'_>>,
    lang: Lang,
) -> Vec<Words> {
    let mut out: Vec<Words> = Vec::new();
    let mut busy: Option<Busy> = None;
    for zip in chosen.list() {
        // Each edge that opens at some size, as the first of those that open it has it.
        let mut edges: Vec<&ZipEdge> = Vec::new();
        for e in zip.sizes.iter().flat_map(|s| s.edges()) {
            if e.piece as usize == i && edges.iter().all(|other| other.edge != e.edge) {
                edges.push(e);
            }
        }
        // An opening for the hand that goes on over two edges is one: said on the longer part.
        if chosen.kind == Kind::Pocket {
            let long = |e: &&ZipEdge| e.open_mm[1] - e.open_mm[0];
            edges.sort_by(|a, b| long(b).total_cmp(&long(a)));
            edges.truncate(1);
        }
        let notched = |edge: u32| {
            let piece = |k: usize, on: usize| match nest {
                _ if on != i => None,
                Some(nest) => nest.layers.get(k)?.pieces.get(i),
                None => Some(p),
            };
            zip.notched(piece, Some(edge))
        };
        for e in edges {
            let opens = |s: &AtSize<'_>| s.edges().any(|o| (o.piece, o.edge) == (e.piece, e.edge));
            let of: Vec<AtSize<'_>> = zip.sizes.iter().filter(|s| opens(s)).copied().collect();
            // Said if other sizes sew it whole.
            let only = if of.len() < zip.held().count() {
                let mut sizes: Vec<u32> = of.iter().filter_map(|s| s.size).collect();
                sizes.sort_unstable();
                format!(", {}", sizes_text(&sizes, lang))
            } else {
                String::new()
            };
            let called = chosen.kind.called(lang);
            let said = match (one_length(&of), lang) {
                (Some(cm), _) => format!("{called}, {cm} cm{only}"),
                (None, Lang::En) => format!("{called}: length on the cover{only}"),
                (None, Lang::It) => format!("{called}: lunghezza in copertina{only}"),
            };
            // The cover has the length: where a sheet ends beside a short stretch it can do without.
            let mut says = vec![said.clone(), format!("{called}{only}")];
            if let Some([side, other]) = zip.zip.place.side(lang) {
                // Not "right side": that is a side of the fabric.
                let (only, notches) = match lang {
                    Lang::En => (
                        format!("{said}, on the {side} only"),
                        format!("notches on the {other} only"),
                    ),
                    Lang::It => (
                        format!("{said}, solo a {side}"),
                        format!("tacche solo a {other}"),
                    ),
                };
                says.insert(0, only.clone());
                if chosen.kind == Kind::Slit && notched(e.edge) {
                    says.insert(0, format!("{only}; {notches}"));
                }
            }
            let busy = busy.get_or_insert_with(|| Busy::new(i, p, info, sheet, nest));
            let line: Vec<DVec2> = p
                .piece
                .edge_points(e.edge as usize)
                .iter()
                .map(|&q| info.turn.apply(q) + info.at)
                .collect();
            // The inside of the piece is on the right of its outline when the shoelace sum is
            // negative (y down), as for the letters.
            let inward = if p.piece.signed_area() < 0.0 {
                1.0
            } else {
                -1.0
            };
            let words = busy.place(&line, e.open_mm, inward, &says, info, sheet);
            // The edge of a sheet goes through a short stretch: just past its end, then.
            let [a, b] = e.open_mm;
            let past = [a - NEAR_END_MM, b + NEAR_END_MM];
            let words = words
                .or_else(|| busy.place(&line, past, inward, &says[says.len() - 1..], info, sheet));
            if let Some(words) = words {
                out.push(words);
            }
        }
    }
    out
}

/// Words beside each circle of a pocket on piece `i` that is the end of a zip or of a slit too:
/// "zip ends here, on the left", with the sizes if not all that have it.
pub(super) fn shared_words(
    chosen: &Chosen<'_>,
    i: usize,
    p: &PrintPiece<'_>,
    info: &PieceInfo,
    sheet: &Sheet,
    nest: Option<&Nest<'_>>,
    lang: Lang,
) -> Vec<Words> {
    let mut out = Vec::new();
    for zip in chosen.list() {
        for lower in [false, true] {
            let ends: Vec<(AtSize<'_>, Shared)> = zip
                .held()
                .filter_map(|(at, _)| {
                    let mut all = chosen.shared(at.k, at.index);
                    let end = all.find(|s| s.piece as usize == i && s.lower == lower)?;
                    Some((at, end))
                })
                .collect();
            let Some(&(first, end)) = ends.first() else {
                continue;
            };
            let what = chosen.kind.ends_here(lang);
            let only = if ends.len() < zip.held().count() {
                let mut sizes: Vec<u32> = ends.iter().filter_map(|(at, _)| at.size).collect();
                sizes.sort_unstable();
                format!(", {}", sizes_text(&sizes, lang))
            } else {
                String::new()
            };
            let mut says = vec![format!("{what}{only}")];
            if let Some([side, _]) = zip.zip.place.side(lang) {
                let on = match lang {
                    Lang::En => format!("on the {side}"),
                    Lang::It => format!("a {side}"),
                };
                says.insert(0, format!("{what}, {on}{only}"));
            }
            let place = nest.and_then(|n| n.places.get(first.k)?.get(i));
            let at = info.turn.apply(end.at) + place.map_or(info.at, |place| place.at);
            let points = p.piece.edge_points(end.edge as usize).iter();
            let line: Vec<DVec2> = points.map(|&q| info.turn.apply(q) + info.at).collect();
            let mm = nearest_mm(&line, at);
            let inward = if p.piece.signed_area() < 0.0 {
                1.0
            } else {
                -1.0
            };
            let mut busy = Busy::new(i, p, info, sheet, nest);
            busy.boxes.extend(out.iter().map(|w: &Words| w.area));
            let near = [mm - NEAR_END_MM, mm + NEAR_END_MM];
            out.extend(busy.place(&line, near, inward, &says, info, sheet));
        }
    }
    out
}

/// How far from an end the words on it can be, along the seam, mm.
const NEAR_END_MM: f64 = 34.0;

/// How far along `line` its nearest point to `at` is, mm.
fn nearest_mm(line: &[DVec2], at: DVec2) -> f64 {
    let (mut before, mut best) = (0.0, (f64::MAX, 0.0));
    for w in line.windows(2) {
        let (span, len) = (w[1] - w[0], w[0].distance(w[1]));
        if len > 0.0 {
            let t = ((at - w[0]).dot(span) / len).clamp(0.0, len);
            let off = (w[0] + span * (t / len)).distance(at);
            if off < best.0 {
                best = (off, before + t);
            }
        }
        before += len;
    }
    best.1
}

/// What there is on a piece, in the plane.
pub(super) struct Busy {
    outline: Vec<DVec2>,
    lines: Vec<Vec<DVec2>>,
    boxes: Vec<[DVec2; 2]>,
}

impl Busy {
    pub(super) fn new(
        i: usize,
        p: &PrintPiece<'_>,
        info: &PieceInfo,
        sheet: &Sheet,
        nest: Option<&Nest<'_>>,
    ) -> Self {
        let to = |points: &[DVec2], at: DVec2| -> Vec<DVec2> {
            points.iter().map(|&q| info.turn.apply(q) + at).collect()
        };
        let grown = |[a, b]: [DVec2; 2], by: f64| {
            [a.min(b) - DVec2::splat(by), a.max(b) + DVec2::splat(by)]
        };
        let mut lines = vec![to(&p.piece.points, info.at)];
        lines.extend(info.fly.iter().map(|f| f.stitch.clone()));
        let mut boxes = Vec::new();
        let of_size = |piece: &PrintPiece<'_>,
                       at: DVec2,
                       lines: &mut Vec<Vec<DVec2>>,
                       boxes: &mut Vec<[DVec2; 2]>| {
            lines.push(to(&piece.cut_line.points, at));
            for cap in &piece.cut_line.darts {
                for e in cap.edges[0]..=cap.edges[1] {
                    lines.push(to(piece.piece.edge_points(e as usize), at));
                }
                lines.push(to(&[cap.mouth[0], cap.legs[0]], at));
                lines.push(to(&[cap.mouth[1], cap.legs[1]], at));
                lines.push(to(&cap.fold, at));
            }
            for mark in piece.notches {
                let ends = to(&[mark.from, mark.to], at);
                boxes.push(grown([ends[0], ends[1]], 0.5));
            }
        };
        of_size(p, info.at, &mut lines, &mut boxes);
        if let Some(nest) = nest {
            for (k, (layer, places)) in nest.layers.iter().zip(&nest.places).enumerate() {
                let (Some(piece), Some(LayerPlace { at, labels, .. })) =
                    (layer.pieces.get(i), places.get(i))
                else {
                    continue;
                };
                if k > 0 {
                    of_size(piece, *at, &mut lines, &mut boxes);
                }
                let pockets = nest.pocket_openings.get(k);
                let of_size = [
                    nest.zips.get(k).copied(),
                    nest.slits.get(k).copied(),
                    pockets,
                ];
                let of_size = of_size.into_iter().flatten();
                let circles = of_size.flat_map(|z| z.stops_on(i));
                let circles = circles.map(|q| place::around(info.turn.apply(q) + *at, 4.0));
                boxes.extend(labels.iter().map(|(c, _)| place::around(*c, 4.0)));
                boxes.extend(circles);
            }
        }
        let stops = info.zip_stops.iter().chain(&info.pocket_stops);
        boxes.extend(stops.map(|&c| place::around(c, 4.0)));
        boxes.extend(info.zip_words.iter().map(|w| w.area));
        boxes.extend(info.letters.iter().map(|(c, ..)| place::around(*c, 3.5)));
        for (_, (c, _, said)) in &info.gathers {
            let half = text::width(Font::Regular, 8.0, said) / PT_PER_MM / 2.0;
            boxes.push(place::around(*c, half));
        }
        if let Some(n) = &info.name {
            boxes.push(grown([n.centre - n.half, n.centre + n.half], 1.5));
        }
        let grain = to(&info.grain, info.at);
        boxes.push(grown([grain[0], grain[1]], 4.5));
        boxes.extend(info.centre.writings.iter().map(|w| w.area));
        boxes.extend(info.centre.symbol.iter().map(|s| s.area));
        if let Some(area) = info.area {
            boxes.extend(place::sheet_marks(sheet, area));
        }
        Self {
            outline: to(&p.piece.points, info.at),
            lines,
            boxes,
        }
    }

    /// The first free place for one of `says` along the stretch `open` of `line`: beside the
    /// seam before further in, as many words and as large as fit, from the middle of the
    /// stretch out. What is written is then in the way of the next.
    pub(super) fn place(
        &mut self,
        line: &[DVec2],
        open: [f64; 2],
        inward: f64,
        says: &[String],
        info: &PieceInfo,
        sheet: &Sheet,
    ) -> Option<Words> {
        let middle = f64::midpoint(open[0], open[1]);
        let mut along = vec![middle];
        let mut off = STEP_MM;
        while off <= (open[1] - open[0]) / 2.0 {
            along.extend([middle - off, middle + off]);
            off += STEP_MM;
        }
        for insets in [&NEAR_MM[..], &FAR_MM[..]] {
            for said in says {
                for size in WORDS_PT {
                    let half = DVec2::new(
                        text::width(Font::Bold, size, said),
                        // Commas and descenders go below the line.
                        size * 0.95,
                    ) / PT_PER_MM
                        / 2.0;
                    for &inset in insets {
                        for &s in &along {
                            let (Some(a), Some(b), Some(on)) = (
                                point_at(line, s - half.x),
                                point_at(line, s + half.x),
                                point_at(line, s),
                            ) else {
                                continue;
                            };
                            let Some(u) = (b - a).try_normalize() else {
                                continue;
                            };
                            let at = on + DVec2::new(u.y, -u.x) * inward * inset;
                            let words = Slab { at, u, half };
                            if self.free(&words, sheet) {
                                self.boxes.push(words.bounds());
                                return Some(Words {
                                    at,
                                    angle: reading_angle(u, info.turn),
                                    size,
                                    text: said.clone(),
                                    area: words.bounds(),
                                });
                            }
                        }
                    }
                }
            }
        }
        None
    }

    fn free(&self, words: &Slab, sheet: &Sheet) -> bool {
        let bounds = words.bounds();
        super::centre::one_sheet(sheet, bounds)
            && words
                .corners()
                .iter()
                .all(|&c| super::centre::inside(&self.outline, c))
            && !self.boxes.iter().any(|b| words.meets_box(*b))
            && !self
                .lines
                .iter()
                .any(|l| l.windows(2).any(|w| words.meets_line(w[0], w[1])))
    }
}

/// The point `mm` along `line`, or the nearest of its ends.
pub(super) fn point_at(line: &[DVec2], mm: f64) -> Option<DVec2> {
    let mut left = mm;
    if left <= 0.0 {
        return line.first().copied();
    }
    for w in line.windows(2) {
        let len = w[0].distance(w[1]);
        if left <= len && len > 0.0 {
            return Some(w[0] + (w[1] - w[0]) * (left / len));
        }
        left -= len;
    }
    line.last().copied()
}

/// A rectangle that lies along `u`.
struct Slab {
    at: DVec2,
    u: DVec2,
    half: DVec2,
}

impl Slab {
    fn corners(&self) -> [DVec2; 4] {
        let (a, b) = (self.u * self.half.x, self.u.perp() * self.half.y);
        [
            self.at - a - b,
            self.at + a - b,
            self.at + a + b,
            self.at - a + b,
        ]
    }

    fn bounds(&self) -> [DVec2; 2] {
        let c = self.corners();
        c.iter().fold([c[0]; 2], |b, &p| [b[0].min(p), b[1].max(p)])
    }

    /// Whether the segment comes within [`CLEAR_MM`].
    fn meets_line(&self, a: DVec2, b: DVec2) -> bool {
        // In the frame of the rectangle it is a box.
        let to = |p: DVec2| DVec2::new((p - self.at).dot(self.u), (p - self.at).dot(self.u.perp()));
        let half = self.half + DVec2::splat(CLEAR_MM);
        place::crosses(to(a), to(b), [-half, half])
    }

    /// Whether it has a point in the box: no line of a side of either parts them.
    fn meets_box(&self, area: [DVec2; 2]) -> bool {
        if !boxes_meet(self.bounds(), area) {
            return false;
        }
        let corners = [
            area[0],
            DVec2::new(area[1].x, area[0].y),
            area[1],
            DVec2::new(area[0].x, area[1].y),
        ];
        [(self.u, self.half.x), (self.u.perp(), self.half.y)]
            .iter()
            .all(|&(axis, half)| {
                let along = corners.map(|p| (p - self.at).dot(axis));
                let (lo, hi) = along
                    .iter()
                    .fold((f64::MAX, f64::MIN), |(l, h), &t| (l.min(t), h.max(t)));
                lo <= half && hi >= -half
            })
    }
}

/// The circles where the sewing starts, `stops` in the plane.
pub(super) fn draw_stops(c: &mut Canvas, stops: impl Iterator<Item = DVec2>, here: [DVec2; 2]) {
    for at in stops {
        if boxes_meet(place::around(at, OPENING_RADIUS_MM + 1.0), here) {
            c.dash_mm(None);
            c.width_mm(OPENING_LINE_MM);
            c.circle(at, OPENING_RADIUS_MM);
        }
    }
}

/// The number of its size in every circle of piece `i`, from the largest; a circle that would
/// have its number on another keeps none.
pub(super) fn draw_stop_sizes(
    c: &mut Canvas,
    nest: &Nest<'_>,
    i: usize,
    turn: Turn,
    here: [DVec2; 2],
) {
    let mut done: Vec<DVec2> = Vec::new();
    let of_size = nest.zips.iter().zip(nest.slits).zip(&nest.pocket_openings);
    for ((places, ((zips, slits), pockets)), size) in
        nest.places.iter().zip(of_size).zip(nest.sizes)
    {
        let Some(place) = places.get(i) else { continue };
        for at in zips
            .stops_on(i)
            .chain(slits.stops_on(i))
            .chain(pockets.stops_on(i))
            .map(|q| turn.apply(q) + place.at)
        {
            if done.iter().any(|d| d.distance(at) < STOP_SIZE_APART_MM) {
                continue;
            }
            done.push(at);
            if !boxes_meet(place::around(at, OPENING_RADIUS_MM), here) {
                continue;
            }
            // A white ground, so that the seam line does not run through it.
            let ground = place::around(at, 1.5);
            c.fill_gray(1.0);
            c.rect(ground[0], ground[1], "f");
            c.fill_gray(0.0);
            let said = size.to_string();
            c.text(Font::Bold, STOP_SIZE_PT, at, Align::Centre, 0.0, &said);
        }
    }
}

pub(super) fn draw_words(c: &mut Canvas, words: &[Words], here: [DVec2; 2]) {
    for w in words {
        if boxes_meet(w.area, here) {
            c.fill_gray(0.0);
            c.text(Font::Bold, w.size, w.at, Align::Centre, w.angle, &w.text);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ZIP: Zip = Zip {
        id: 0,
        place: ZipPlace::Line,
        cm: 22,
        short: false,
        asked_cm: None,
        upright: true,
        stops: [false, true],
    };
    const SECOND: Shared = Shared {
        zip: 0,
        lower: true,
        piece: 0,
        edge: 0,
        at: DVec2::ZERO,
        second: true,
    };

    /// Where a zip goes, in English, for every way it can be open.
    #[test]
    fn where_a_zip_ends() {
        let said = |zip: Zip, to_seam, shared| {
            let seams = SeamTable::default();
            place_text(&zip, to_seam, shared, &[1], &seams, &[], Lang::En)
        };
        let with = |upright, stops| Zip {
            upright,
            stops,
            ..ZIP
        };
        for (zip, to_seam, shared, end) in [
            (ZIP, false, None, "from the top down to the circle."),
            (ZIP, true, None, "from the top to the bottom of the seam."),
            (
                ZIP,
                false,
                Some(SECOND),
                "from the top down to the second double circle.",
            ),
            (
                with(true, [true, false]),
                false,
                None,
                "from the bottom up to the circle.",
            ),
            (
                with(false, [true, false]),
                false,
                None,
                "as far as the circle.",
            ),
            (
                with(true, [true; 2]),
                false,
                Some(SECOND),
                "between the two circles.",
            ),
            (
                with(true, [false; 2]),
                false,
                None,
                "along the whole length.",
            ),
        ] {
            assert_eq!(
                said(zip, to_seam, shared),
                format!("It goes in seam B, {end}")
            );
        }
    }

    /// How far a seam is sewn, in English, with an end at each side of the zip.
    #[test]
    fn how_far_a_seam_is_sewn() {
        let stop = |lower| ZipStop {
            zip: 0,
            seam: 1,
            piece: 0,
            at: DVec2::ZERO,
            lower,
        };
        let edge = ZipEdge {
            zip: 0,
            seam: 1,
            piece: 0,
            edge: 0,
            open_mm: [0.0, 220.0],
            margin_mm: 15.0,
            whole: false,
        };
        let step = |zip: Zip, ends: &[bool], shared: &[Shared]| {
            let zips = Zips {
                zips: vec![zip],
                edges: vec![edge],
                stops: ends.iter().map(|&lower| stop(lower)).collect(),
                touches: Vec::new(),
            };
            let (run, mine) = (1..2, of_your_size(true, Lang::En));
            let kind = StepKind::Gathered;
            size_step(&zips, shared, kind, &run, "B to B", mine, Lang::En).expect("a step")
        };
        assert_eq!(
            step(ZIP, &[true], &[]),
            "Sew B to B, gathering the longer side, from the bottom up to the circle for your size; \
             the part above stays open for the zip."
        );
        assert_eq!(
            step(
                Zip {
                    place: ZipPlace::Left,
                    ..ZIP
                },
                &[false, true],
                &[SECOND]
            ),
            "Sew B to B, gathering the longer side: on the right from end to end, on the left from \
             each end to the nearest circle for your size (the lower one is the second double \
             circle); the part between the circles stays open for the zip."
        );
    }
}
