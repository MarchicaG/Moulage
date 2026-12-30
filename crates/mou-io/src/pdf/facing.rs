//! The facings of the garment (M8, `docs/plans/M8-paramontura.md`): what the print needs of each
//! beside its pieces, which are given to the writer as the others. A garment without any prints
//! as it did, byte for byte.
//!
//! - **On the piece** ([`dress`]): what is done with each end, with the line where it is turned
//!   back beside an opening, and where the darts of the garment meet it; how many to cut in
//!   interfacing too. Its letter is beside its sewn edge, edge 0, and on every edge of the
//!   garment it is sewn to ([`letters_on`]). The name comes with the piece.
//! - **On the cover**: what a facing is, its size and the interfacing, or why there is none
//!   ([`section`]); how it is sewn on, after the seams and the zips and before the waistbands and
//!   the hem ([`steps`]).
//!
//! In a nested print the parts are pieces as any other: every size has the same.

use crate::lang::{self, Lang};
use glam::DVec2;
use mou_pattern::outline::PatternPiece;
use mou_pattern::seams::{Seam, SeamKind, SeamTable, letters};
use mou_pattern::sheet::{PrintPiece, Sheet, Turn};

use super::band::{lengths, whole_section};
use super::canvas::{Align, Canvas, PT_PER_MM};
use super::centre::{inside, one_sheet};
use super::text::{self, Font};
use super::zip::{ZipPlace, and, at_sizes, for_sizes, groups};
use super::{
    Copies, EdgingKind, Flow, Nest, PieceInfo, PrintMeta, boxes_meet, collar, copies_of,
    edge_letter, edge_middle, lap, piece_name, place, reading_angle,
};

/// The facings of a garment at one size.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Facings {
    /// Those that hold have their parts, facing after facing, among the pieces given to the
    /// writer: after those of the garment, before those of the waistbands.
    pub facings: Vec<Facing>,
}

impl Facings {
    /// No facing.
    pub const NONE: Self = Self {
        facings: Vec::new(),
    };
}

/// A facing: a border sewn to a piece of its shape, turned inside.
#[derive(Debug, Clone, PartialEq)]
pub struct Facing {
    /// Its line: the same at every size.
    pub id: u32,
    /// Its letter, after those of the seams and of the waistbands.
    pub label: u32,
    /// The border it finishes, if it is known.
    pub at: Option<EdgingKind>,
    pub width_mm: f64,
    /// Length of the border as sewn, mm.
    pub ring_mm: f64,
    /// Empty if it is refused.
    pub parts: Vec<FacingPartNote>,
    /// The edges it is sewn to: piece given to the writer and edge of it.
    pub sewn_edges: Vec<(u32, u32)>,
    /// Why there is none; `None` if it holds.
    pub refused: Option<FacingRefusal>,
}

/// What is written on a part of a facing.
#[derive(Debug, Clone, PartialEq)]
pub struct FacingPartNote {
    /// The end where its sewn edge starts, then the other.
    pub ends: [FacingEndNote; 2],
    /// Where the darts of the garment meet its sewn edge, mm from the start of the edge.
    pub darts_mm: Vec<f64>,
}

/// What is done with an end of a part.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FacingEndNote {
    /// On the fold of the fabric.
    Fold,
    /// Sewn to the next part.
    Sewn,
    /// Turned back beside an opening; `left_only` where the garment has the same seam sewn on
    /// the right.
    Turned { left_only: bool },
}

impl FacingEndNote {
    fn turned(self) -> bool {
        matches!(self, Self::Turned { .. })
    }

    /// Turned back on one side of the garment and sewn on the other.
    fn one_side(self) -> bool {
        self == Self::Turned { left_only: true }
    }

    /// Sewn to the next part, at least on one side.
    pub(super) fn sewn(self) -> bool {
        self == Self::Sewn || self.one_side()
    }
}

/// Why a border has not the facing that was asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FacingRefusal {
    NotClosed,
    /// The line is a seam, not a border.
    Sewn,
    /// The border has another facing.
    Taken,
    /// The border has a waistband.
    Band,
    /// The neckline has a collar.
    Collar,
    /// A slit starts from the border.
    Slit,
    Gathered,
    /// No room for it: a strip on the bias finishes the border.
    Narrow,
    /// Its shape would not hold.
    Shape,
}

// --- What the writer needs of them ---------------------------------------------------------------

/// How much an end is turned back beside an opening, from the cut edge, mm.
const TURN_MM: f64 = mou_pattern::facing::FACING_TURN_MM;
/// The words at the ends and at the darts, pt, from the size tried first.
const WORD_PT: [f64; 3] = [7.5, 6.5, 5.5];
/// Room kept round a word, mm.
const CLEAR_MM: f64 = 0.8;
/// The line an end is turned back along: width and dashes, mm, as the fold of a waistband.
const TURN_LINE_MM: f64 = 0.25;
const TURN_DASH_MM: [f64; 2] = [5.0, 3.0];

/// Between what a part is and the piece of the garment it is of, in its name.
pub(super) const OF: &str = " \u{2013} ";

impl Facings {
    /// The letter of the facing sewn to edge `edge` of print piece `piece`.
    pub(super) fn sewn_to(&self, piece: u32, edge: usize) -> Option<u32> {
        let on = |f: &&Facing| {
            let mut on = f.sewn_edges.iter();
            on.any(|&(p, e)| (p, e as usize) == (piece, edge))
        };
        self.held().find(on).map(|f| f.label)
    }

    pub(super) fn any(&self) -> bool {
        self.held().next().is_some()
    }

    /// How many pieces they are cut in.
    pub(super) fn part_count(&self) -> usize {
        self.facings.iter().map(|f| f.parts.len()).sum()
    }

    /// The facing part `k` of all is of, and which part of it.
    fn part(&self, mut k: usize) -> Option<(&Facing, &FacingPartNote)> {
        for facing in &self.facings {
            if let Some(part) = facing.parts.get(k) {
                return Some((facing, part));
            }
            k -= facing.parts.len();
        }
        None
    }

    fn by_id(&self, id: u32) -> Option<&Facing> {
        self.facings.iter().find(|f| f.id == id)
    }

    /// Those that are cut.
    fn held(&self) -> impl Iterator<Item = &Facing> {
        self.facings.iter().filter(|f| f.refused.is_none())
    }

    /// These with letters after `last`, if one of theirs is not: a waistband that only some sizes
    /// have moves those of the others.
    pub(super) fn with_letters_after(&self, last: Option<u32>) -> Self {
        let mut out = self.clone();
        let Some(last) = last.filter(|&last| self.held().any(|f| f.label <= last)) else {
            return out;
        };
        let held = out.facings.iter_mut().filter(|f| f.refused.is_none());
        for (label, facing) in (last + 1..).zip(held) {
            facing.label = label;
        }
        out
    }
}

impl Facing {
    fn turned(&self) -> bool {
        let mut ends = self.parts.iter().flat_map(|p| p.ends);
        ends.any(FacingEndNote::turned)
    }

    /// Whether an end is turned back on one side of the garment and sewn on the other.
    fn one_side(&self) -> bool {
        let mut ends = self.parts.iter().flat_map(|p| p.ends);
        ends.any(FacingEndNote::one_side)
    }

    /// Whether a dart of the garment meets it.
    fn on_dart(&self) -> bool {
        self.parts.iter().any(|p| !p.darts_mm.is_empty())
    }

    fn joined(&self) -> bool {
        let mut ends = self.parts.iter().flat_map(|p| p.ends);
        ends.any(FacingEndNote::sewn)
    }

    /// The border, as it is told from the others: "neckline"; nothing if it is not known.
    fn place(&self, lang: Lang) -> &'static str {
        match (lang, self.at) {
            (Lang::En, Some(EdgingKind::Neckline)) => "neckline",
            (Lang::En, Some(EdgingKind::OneShoulder | EdgingKind::Top)) => "top edge",
            (Lang::En, Some(EdgingKind::Armhole)) => "armhole",
            (Lang::En, Some(EdgingKind::Waist)) => "waist",
            (Lang::It, Some(EdgingKind::Neckline)) => "scollo",
            (Lang::It, Some(EdgingKind::OneShoulder | EdgingKind::Top)) => "bordo in alto",
            (Lang::It, Some(EdgingKind::Armhole)) => "giro manica",
            (Lang::It, Some(EdgingKind::Waist)) => "vita",
            (Lang::En | Lang::It, None) => "",
        }
    }

    /// What it is called, as at the start of the names of its parts: "Neck facing".
    fn called(&self, lang: Lang) -> &'static str {
        match (lang, self.at) {
            (Lang::En, Some(EdgingKind::Neckline)) => "Neck facing",
            (Lang::En, Some(EdgingKind::OneShoulder | EdgingKind::Top)) => "Top edge facing",
            (Lang::En, Some(EdgingKind::Armhole)) => "Armhole facing",
            (Lang::En, Some(EdgingKind::Waist)) => "Waist facing",
            (Lang::En, None) => "Facing",
            (Lang::It, Some(EdgingKind::Neckline)) => "Paramontura scollo",
            (Lang::It, Some(EdgingKind::OneShoulder | EdgingKind::Top)) => {
                "Paramontura bordo in alto"
            }
            (Lang::It, Some(EdgingKind::Armhole)) => "Paramontura giro manica",
            (Lang::It, Some(EdgingKind::Waist)) => "Paramontura vita",
            (Lang::It, None) => "Paramontura",
        }
    }
}

/// The facings of every size, from the largest (no size: the one of the print).
pub(super) fn of_sizes<'a>(
    meta: &PrintMeta<'a>,
    nest: Option<&Nest<'a>>,
) -> Vec<(Option<u32>, &'a Facings)> {
    match nest {
        Some(nest) => {
            let sizes = nest.sizes.iter().map(|&s| Some(s));
            sizes.zip(nest.facings.iter().copied()).collect()
        }
        None => vec![(None, meta.facings)],
    }
}

/// How many pieces come after the parts of the facings: the facings of the laps, the bags of the
/// pockets, the pieces of the fly, those of the collars and the parts of the waistbands.
pub(super) fn after_parts(meta: &PrintMeta<'_>, nest: Option<&Nest<'_>>) -> usize {
    lap::part_count(meta, nest)
        + meta.pockets.bag_count()
        + meta.flies.part_count()
        + collar::after_flies(meta, nest)
}

/// Which part of the facings print piece `i` of `count` is, `after` being how many pieces come after
/// theirs.
pub(super) fn part_index(facings: &Facings, i: usize, count: usize, after: usize) -> Option<usize> {
    let parts = facings.part_count();
    let k = i.checked_sub(count.checked_sub(after + parts)?)?;
    (k < parts).then_some(k)
}

/// How many to cut of a part of a facing in interfacing: as many as in fabric.
pub(super) fn interfacing_text(piece: &PrintPiece<'_>, lang: Lang) -> &'static str {
    match (lang, copies_of(piece) == Copies::Pair) {
        (Lang::En, true) => "+ 2 in fusible interfacing",
        (Lang::En, false) => "+ 1 in fusible interfacing",
        (Lang::It, true) => "+ 2 in tela adesiva",
        (Lang::It, false) => "+ 1 in tela adesiva",
    }
}

/// The letters of the facings on print piece `i`: on the edges of the garment they are sewn to
/// and, `part` being which part of them it is, on its own sewn edge. As `super::seam_letters`.
pub(super) fn letters_on(
    facings: &Facings,
    i: usize,
    part: Option<usize>,
    piece: &PatternPiece,
    place: (DVec2, Turn),
) -> Vec<(DVec2, f64, String)> {
    let mut out = Vec::new();
    for facing in facings.held() {
        let mine = facing.sewn_edges.iter().filter(|(p, _)| *p as usize == i);
        out.extend(mine.filter_map(|&(_, e)| edge_letter(piece, e as usize, facing.label, place)));
    }
    let own = part.and_then(|k| facings.part(k));
    out.extend(own.and_then(|(facing, _)| edge_letter(piece, 0, facing.label, place)));
    out
}

// --- On the piece --------------------------------------------------------------------------------

/// What a part of a facing has on it besides what every piece has, in the plane.
#[derive(Default)]
pub(super) struct Marks {
    words: Vec<Word>,
    /// Where the ends are turned back.
    turns: Vec<[DVec2; 2]>,
}

impl Marks {
    pub(super) fn add(&mut self, mut other: Self) {
        self.words.append(&mut other.words);
        self.turns.append(&mut other.turns);
    }

    /// Draws a fold, `line` in the plane, as the lines the ends are turned back along.
    pub(super) fn fold(&mut self, line: [DVec2; 2]) {
        self.turns.push(line);
    }
}

struct Word {
    at: DVec2,
    angle: f64,
    size: f64,
    text: String,
    area: [DVec2; 2],
}

/// Puts on the parts of the facings what is done with their ends and where the darts of the
/// garment meet them.
pub(super) fn dress(
    infos: &mut [PieceInfo],
    pieces: &[PrintPiece<'_>],
    names: &[String],
    seams: &SeamTable,
    sheet: &Sheet,
    meta: &PrintMeta<'_>,
    nest: Option<&Nest<'_>>,
) {
    let after = after_parts(meta, nest);
    let sizes = of_sizes(meta, nest);
    for (i, info) in infos.iter_mut().enumerate() {
        let part = part_index(meta.facings, i, pieces.len(), after);
        let Some((k, (facing, note))) = part.and_then(|k| Some((k, meta.facings.part(k)?))) else {
            continue;
        };
        let piece = pieces[i].piece;
        if piece.edges.len() < 4 {
            continue;
        }
        let mut room = Room::new(&pieces[i], info, i, sheet, nest);
        let mut joins = joins(facing, &names[i], names, pieces, seams);
        if cut_once(&pieces[i]) {
            joins.swap(0, 1);
        }
        let opens = joins.map(|s| open_side(meta, nest, seams, s));
        // The first end of the sewn edge is the last edge of the part.
        for (end, edge) in [(0, 3), (1, 1)] {
            let ends: Vec<_> = (sizes.iter())
                .filter_map(|(size, of)| Some((*size, of.part(k)?.1.ends[end])))
                .collect();
            let at = end_index(edge);
            let how = (joins[at], opens[at]);
            say_end(
                &mut room,
                &pieces[i],
                (edge, info),
                note.ends[end],
                &ends,
                how,
                meta.lang,
            );
        }
        let dart = match meta.lang {
            Lang::En => "dart",
            Lang::It => "pince",
        };
        if let Some(line) = Side::new(piece, 0, info) {
            // A dart may close to nothing at the first size and not at another.
            let mut darts = sizes.iter().filter_map(|(_, of)| Some(of.part(k)?.1));
            let with = darts.find(|part| !part.darts_mm.is_empty());
            for &mm in with.map_or(&[][..], |part| &part.darts_mm) {
                room.say(&[dart.to_owned()], &line, mm, 3.2, meta.lang);
            }
        }
        info.facing = Some(room.marks);
    }
}

/// Writes along edge `edge` of a facing what is done with that end, `ends` at each size, and draws
/// the line it is turned back along if `first`, that of the size drawn, is. `how`: the letter of
/// the seam there, the side that opens and the other.
pub(super) fn say_end(
    room: &mut Room<'_>,
    print: &PrintPiece<'_>,
    (edge, info): (usize, &PieceInfo),
    first: FacingEndNote,
    ends: &[(Option<u32>, FacingEndNote)],
    (seam, open): (Option<u32>, [&str; 2]),
    lang: Lang,
) {
    let said = ends
        .iter()
        .map(|&(size, end)| (size, end_text(end, seam, open, lang)));
    let mut said = groups(said);
    let alike = said.len() < 2;
    said.retain(|(_, said)| !said.is_empty());
    let said: Vec<String> = said
        .into_iter()
        .map(|(of, said)| {
            if alike {
                said
            } else {
                for_sizes(&of, &said, lang)
            }
        })
        .collect();
    let Some(line) = Side::new(print.piece, edge, info) else {
        return;
    };
    // The line is drawn on the edge of the first size: only if it turns back there.
    let mut from = 3.5;
    if first.turned() {
        let inwards = TURN_MM - margin_mm(print, print.piece, edge);
        if inwards > 1.0 {
            room.turn(&line, inwards);
            from = inwards + 3.0;
        }
    }
    if !said.is_empty() {
        room.say(&said, &line, line.len / 2.0, from, lang);
    }
}

/// Of the two ends of a part, which is at `edge`.
fn end_index(edge: usize) -> usize {
    usize::from(edge == 1)
}

/// Of a seam that is there twice, `seam` its letter, the side that opens and the other: that of
/// the zip in it.
pub(super) fn open_side(
    meta: &PrintMeta<'_>,
    nest: Option<&Nest<'_>>,
    seams: &SeamTable,
    seam: Option<u32>,
) -> [&'static str; 2] {
    let of = nest.map_or_else(|| vec![meta.zips], |n| n.zips.to_vec());
    let label = |s: u32| seams.seams.get(s as usize).map(|s| s.label);
    let sides = of.iter().flat_map(|zips| {
        zips.edges.iter().filter_map(|e| {
            let side = zips.zips.get(e.zip as usize)?.place.side(meta.lang)?;
            Some((seam.is_some() && label(e.seam) == seam, side))
        })
    });
    // One in this very seam before any other.
    let found = sides.max_by_key(|(here, _)| *here);
    found.map_or(ZipPlace::sides(meta.lang), |(_, side)| side)
}

/// What is written at an end; the steps quote its verbs ([`assembly_text`]).
fn end_text(end: FacingEndNote, seam: Option<u32>, [open, other]: [&str; 2], lang: Lang) -> String {
    let join = join_text(seam, lang);
    let by = lang::cm(TURN_MM, lang);
    let turn = match lang {
        Lang::En => format!("fold back {by}"),
        Lang::It => format!("ripiega {by}"),
    };
    match end {
        FacingEndNote::Fold => String::new(),
        FacingEndNote::Sewn => join,
        FacingEndNote::Turned { left_only: false } => turn,
        FacingEndNote::Turned { left_only: true } => match lang {
            Lang::En => format!("on the {open} {turn}, on the {other} {join}"),
            Lang::It => format!("a {open} {turn}, a {other} {join}"),
        },
    }
}

/// "join (seam A)": on an end that is sewn to the next part.
pub(super) fn join_text(seam: Option<u32>, lang: Lang) -> String {
    match (lang, seam.map(letters)) {
        (Lang::En, Some(seam)) => format!("join (seam {seam})"),
        (Lang::En, None) => "join".to_owned(),
        (Lang::It, Some(seam)) => format!("unisci (cucitura {seam})"),
        (Lang::It, None) => "unisci".to_owned(),
    }
}

/// The letters of the seams of the garment that arrive where the two ends of the part called
/// `name` are: it is "Neck facing \u{2013} " and the name of its piece of the garment.
fn joins(
    facing: &Facing,
    name: &str,
    names: &[String],
    pieces: &[PrintPiece<'_>],
    seams: &SeamTable,
) -> [Option<u32>; 2] {
    let Some((_, of)) = name.split_once(OF) else {
        return [None; 2];
    };
    let mut on: Vec<u32> = facing.sewn_edges.iter().map(|(p, _)| *p).collect();
    on.sort_unstable();
    on.dedup();
    on.retain(|&p| names.get(p as usize).is_some_and(|n| n == of));
    let [piece] = on[..] else {
        return [None; 2];
    };
    let count = pieces
        .get(piece as usize)
        .map_or(0, |p| p.piece.edges.len());
    let sewn: Vec<usize> = facing
        .sewn_edges
        .iter()
        .filter(|(p, _)| *p == piece)
        .map(|(_, e)| *e as usize)
        .collect();
    let join = |edge: usize| {
        let mut all = seams.seams.iter().filter(|s| s.kind == SeamKind::Join);
        let on = |s: &&Seam| {
            let mut sides = s.sides.iter();
            sides.any(|s| (s.piece, s.edge as usize) == (piece, edge))
        };
        all.find(on).map(|s| s.label)
    };
    [count.saturating_sub(1), 1].map(|by| {
        let next = sewn.iter().map(|e| (e + by) % count.max(1));
        let mut found = next.filter(|e| !sewn.contains(e)).filter_map(join);
        found.next().filter(|_| found.next().is_none())
    })
}

/// The margin of edge `edge` of the part, from its middle out to the cutting line, mm.
fn margin_mm(print: &PrintPiece<'_>, piece: &PatternPiece, edge: usize) -> f64 {
    let Some((mid, _)) = edge_middle(piece, edge) else {
        return 0.0;
    };
    let cut = print.cut_line.points.windows(2);
    let near = cut.map(|w| {
        let along = w[1] - w[0];
        let t = (mid - w[0]).dot(along) / along.length_squared().max(1e-12);
        mid.distance(w[0] + along * t.clamp(0.0, 1.0))
    });
    near.fold(TURN_MM, f64::min)
}

/// What the words of a part keep clear of.
fn busy(
    print: &PrintPiece<'_>,
    info: &PieceInfo,
    i: usize,
    sheet: &Sheet,
    nest: Option<&Nest<'_>>,
) -> Vec<[DVec2; 2]> {
    let to_plane = |p: DVec2| info.turn.apply(p) + info.at;
    let mut out = info
        .area
        .map(|a| place::sheet_marks(sheet, a))
        .unwrap_or_default();
    if let Some(name) = &info.name {
        let half = name.half + DVec2::splat(1.2);
        out.push([name.centre - half, name.centre + half]);
    }
    out.extend(info.letters.iter().map(|(c, ..)| place::around(*c, 2.5)));
    out.extend(info.centre.writings.iter().map(|w| w.area));
    out.extend(info.centre.symbol.iter().map(|s| s.area));
    out.extend(info.lap.iter().flat_map(lap::Marks::areas));
    out.extend(info.fly.iter().flat_map(super::fly::Marks::areas));
    for mark in print.notches {
        let (a, b) = (to_plane(mark.from), to_plane(mark.to));
        out.push([a.min(b), a.max(b)]);
    }
    let [a, b] = info.grain.map(to_plane);
    // An upright or a level line, a box as thin as it is; the word beside its middle.
    out.push([a.min(b), a.max(b)]);
    out.push(place::around((a + b) / 2.0, 4.0));
    if let Some(nest) = nest {
        for places in &nest.places {
            let labels = places.get(i).map_or(&[][..], |to| &to.labels);
            out.extend(labels.iter().map(|(c, _)| place::around(*c, 2.6)));
        }
    }
    out
}

/// An edge of a part in the plane.
pub(super) struct Side {
    points: Vec<DVec2>,
    /// The inside of the piece is on the right of the edge as it runs (y down), or on the left.
    inward: f64,
    pub(super) len: f64,
}

impl Side {
    pub(super) fn new(piece: &PatternPiece, edge: usize, info: &PieceInfo) -> Option<Self> {
        Self::on(piece, edge, (info.at, info.turn))
    }

    /// The same of a piece at this place, turned so.
    pub(super) fn on(piece: &PatternPiece, edge: usize, (at, turn): (DVec2, Turn)) -> Option<Self> {
        let points = piece.edge_points(edge).iter();
        let points: Vec<DVec2> = points.map(|&p| turn.apply(p) + at).collect();
        let len = points.windows(2).map(|w| w[0].distance(w[1])).sum::<f64>();
        (len.is_finite() && len > 0.0).then_some(Self {
            points,
            inward: if piece.signed_area() < 0.0 { 1.0 } else { -1.0 },
            len,
        })
    }

    /// The line `points` in the plane, whose inside is where `inner` is.
    pub(super) fn towards(points: Vec<DVec2>, inner: DVec2) -> Option<Self> {
        let len = points.windows(2).map(|w| w[0].distance(w[1])).sum::<f64>();
        let (a, b) = (*points.first()?, *points.last()?);
        let right = (b - a).perp_dot(inner - a) < 0.0;
        (len.is_finite() && len > 0.0).then_some(Self {
            points,
            inward: if right { 1.0 } else { -1.0 },
            len,
        })
    }

    /// The point `mm` along it and the unit vectors along it and into the piece.
    pub(super) fn at(&self, mm: f64) -> Option<[DVec2; 3]> {
        let mut left = mm.clamp(0.0, self.len);
        let mut last = None;
        for w in self.points.windows(2) {
            let len = w[0].distance(w[1]);
            if len <= 0.0 {
                continue;
            }
            let dir = (w[1] - w[0]) / len;
            let into = DVec2::new(dir.y, -dir.x) * self.inward;
            last = Some([w[1], dir, into]);
            if left <= len {
                return Some([w[0] + dir * left, dir, into]);
            }
            left -= len;
        }
        last
    }
}

/// The words of a part, placed one after the other.
pub(super) struct Room<'a> {
    sheet: &'a Sheet,
    outline: Vec<DVec2>,
    busy: Vec<[DVec2; 2]>,
    pub(super) marks: Marks,
}

impl<'a> Room<'a> {
    /// Print piece `i` with all that is on it so far.
    pub(super) fn new(
        print: &PrintPiece<'_>,
        info: &PieceInfo,
        i: usize,
        sheet: &'a Sheet,
        nest: Option<&Nest<'_>>,
    ) -> Self {
        let points = print.piece.points.iter();
        Self {
            sheet,
            outline: points.map(|&p| info.turn.apply(p) + info.at).collect(),
            busy: busy(print, info, i, sheet, nest),
            marks: Marks::default(),
        }
    }

    /// The same, for words that go inside `outline`, closed, in the plane.
    pub(super) fn within(mut self, outline: Vec<DVec2>) -> Self {
        self.outline = outline;
        self
    }

    /// Keeps the words after this clear of `area`.
    pub(super) fn avoid(&mut self, area: [DVec2; 2]) {
        self.busy.push(area);
    }

    /// What the words written so far cover.
    pub(super) fn written(&self) -> impl Iterator<Item = [DVec2; 2]> + '_ {
        self.marks.words.iter().map(|w| w.area)
    }

    /// Writes `said`, each on a line, along `line`, as near as there is room to `mm` along it and
    /// `from` mm inside; if there is none each over more lines, and then smaller.
    /// Words of the two sides ("on the left …, on the right …") are first split between these.
    pub(super) fn say(&mut self, said: &[String], line: &Side, mm: f64, from: f64, lang: Lang) {
        let on = match lang {
            Lang::En => "on ",
            Lang::It => "a ",
        };
        let halves = said
            .iter()
            .flat_map(|s| match s.split_once(&format!(", {on}")) {
                Some((a, b)) => vec![format!("{a},"), format!("{on}{b}")],
                None => vec![s.clone()],
            });
        let halves: Vec<String> = halves.collect();
        for size in WORD_PT {
            let wide = (line.len - 2.0 * CLEAR_MM) * PT_PER_MM;
            let wrapped = said
                .iter()
                .flat_map(|s| text::wrap(Font::Regular, size, wide, s));
            let wrapped: Vec<String> = wrapped.collect();
            for rows in [said, &halves, &wrapped] {
                if self.put(rows, size, line, mm, from) {
                    return;
                }
            }
        }
    }

    fn put(&mut self, rows: &[String], size: f64, line: &Side, mm: f64, from: f64) -> bool {
        let long = rows
            .iter()
            .map(|r| text::width(Font::Regular, size, r) / PT_PER_MM)
            .fold(0.0, f64::max);
        let step = size * 1.25 / PT_PER_MM;
        #[allow(clippy::cast_precision_loss)]
        let half = DVec2::new(long, step * rows.len() as f64) / 2.0;
        let mut deep = 0.0;
        while deep <= 15.0 {
            let mut by = 0.0;
            while by <= line.len / 2.0 {
                for s in [mm - by, mm + by] {
                    let Some([p, along, into]) = line.at(s) else {
                        continue;
                    };
                    let centre = p + into * (from + deep + half.y - step / 2.0);
                    if self.free(centre, along, half) {
                        self.write(rows, size, centre, along, half);
                        return true;
                    }
                }
                by += 2.0;
            }
            deep += 1.5;
        }
        false
    }

    /// Whether the box of half size `half` along `along` is in the piece, clear of all, and whole
    /// on one sheet.
    fn free(&self, centre: DVec2, along: DVec2, half: DVec2) -> bool {
        let half = half + DVec2::splat(CLEAR_MM);
        let area = box_of(centre, along, half);
        if !one_sheet(self.sheet, area) || self.busy.iter().any(|b| boxes_meet(*b, area)) {
            return false;
        }
        // In the frame of the words, so that a slanting edge beside them is not in their way.
        let read = |p: DVec2| DVec2::new((p - centre).dot(along), (p - centre).perp_dot(along));
        let on = |w: &[DVec2]| place::crosses(read(w[0]), read(w[1]), [-half, half]);
        inside(&self.outline, centre)
            && !self.outline.windows(2).any(on)
            && !self.marks.turns.iter().any(|w| on(w))
    }

    fn write(&mut self, rows: &[String], size: f64, centre: DVec2, along: DVec2, half: DVec2) {
        let angle = reading_angle(along, Turn::Quarter);
        // Down the page as the words read.
        let down = DVec2::new(angle.sin(), angle.cos());
        let step = size * 1.25 / PT_PER_MM;
        #[allow(clippy::cast_precision_loss)]
        let first = -0.5 * step * (rows.len() as f64 - 1.0);
        let area = box_of(centre, along, half);
        self.busy.push(area);
        let mut by = first;
        for row in rows {
            self.marks.words.push(Word {
                at: centre + down * by,
                angle,
                size,
                text: row.clone(),
                area,
            });
            by += step;
        }
    }

    /// The line an end is turned back along, `inwards` mm inside the edge, across the part.
    fn turn(&mut self, line: &Side, inwards: f64) {
        if let (Some(a), Some(b)) = (line.at(0.0), line.at(line.len)) {
            let ends = [a, b].map(|[p, _, into]| p + into * inwards);
            self.marks.turns.push(ends);
        }
    }
}

/// The box in the plane of one of half size `half` that lies along `along`.
fn box_of(centre: DVec2, along: DVec2, half: DVec2) -> [DVec2; 2] {
    let reach = DVec2::new(
        along.x.abs() * half.x + along.y.abs() * half.y,
        along.y.abs() * half.x + along.x.abs() * half.y,
    );
    [centre - reach, centre + reach]
}

pub(super) fn draw(c: &mut Canvas, marks: &Marks, here: [DVec2; 2]) {
    for &[a, b] in &marks.turns {
        if a.is_finite() && b.is_finite() && boxes_meet([a.min(b), a.max(b)], here) {
            c.width_mm(TURN_LINE_MM);
            c.dash_mm(Some(TURN_DASH_MM));
            c.line(a, b);
            c.dash_mm(None);
        }
    }
    c.fill_gray(0.0);
    for w in &marks.words {
        if boxes_meet(w.area, here) {
            c.text(Font::Regular, w.size, w.at, Align::Centre, w.angle, &w.text);
        }
    }
}

// --- The cover -----------------------------------------------------------------------------------

/// The facings of any size, each as the first size that has it has it.
fn every<'a>(sizes: &[(Option<u32>, &'a Facings)]) -> Vec<&'a Facing> {
    let mut out: Vec<&Facing> = Vec::new();
    for facing in sizes.iter().flat_map(|(_, of)| of.held()) {
        if out.iter().all(|f| f.id != facing.id) {
            out.push(facing);
        }
    }
    out.sort_by_key(|f| f.label);
    out
}

/// Facing `id` at every size that has it.
fn at_every<'a>(
    sizes: &[(Option<u32>, &'a Facings)],
    id: u32,
) -> impl Iterator<Item = (Option<u32>, &'a Facing)> {
    let held = move |of: &'a Facings| of.by_id(id).filter(|f| f.refused.is_none());
    sizes
        .iter()
        .filter_map(move |&(size, of)| Some((size, held(of)?)))
}

/// Why a facing is missing; `at`: the sizes it is missing at, if at some only.
fn refusal_text(facing: &Facing, why: FacingRefusal, at: Option<&str>, lang: Lang) -> String {
    let why = match lang {
        Lang::En => match why {
            FacingRefusal::NotClosed => {
                "The edge does not go all the way round: close the line right round the body."
            }
            FacingRefusal::Sewn => "That line is a seam between two pieces, not a free edge.",
            FacingRefusal::Taken => "That edge already has another facing.",
            FacingRefusal::Band => {
                "That edge already has the waistband, which finishes it on its own."
            }
            FacingRefusal::Collar => {
                "That neckline already has the collar, which finishes it on its own."
            }
            FacingRefusal::Slit => {
                "A slit starts from that edge, and the facing would close it: keep one of the two."
            }
            FacingRefusal::Gathered => {
                "That edge is gathered, and a facing does not follow it. Finish that edge with a \
                 strip cut on the bias."
            }
            FacingRefusal::Narrow => {
                "The garment is too narrow there for a facing. Finish that edge with a strip cut on \
                 the bias."
            }
            FacingRefusal::Shape => {
                "That edge has a shape that a facing does not follow well. Finish that edge with a \
                 strip cut on the bias."
            }
        },
        Lang::It => match why {
            FacingRefusal::NotClosed => {
                "Il bordo non fa un giro completo: chiudi la linea tutto intorno al corpo."
            }
            FacingRefusal::Sewn => {
                "Quella linea \u{E8} una cucitura tra due pezzi, non un bordo libero."
            }
            FacingRefusal::Taken => "Quel bordo ha gi\u{E0} un'altra paramontura.",
            FacingRefusal::Band => "Quel bordo ha gi\u{E0} il cinturino, che lo finisce da solo.",
            FacingRefusal::Collar => {
                "Quello scollo ha gi\u{E0} il colletto, che lo finisce da solo."
            }
            FacingRefusal::Slit => {
                "Da quel bordo parte uno spacco, e la paramontura lo chiuderebbe: tieni uno dei due."
            }
            FacingRefusal::Gathered => {
                "Quel bordo \u{E8} arricciato, e una paramontura non lo segue. Finisci quel bordo \
                 con una striscia in sbieco."
            }
            FacingRefusal::Narrow => {
                "L\u{EC} il capo \u{E8} troppo stretto per una paramontura. Finisci quel bordo con \
                 una striscia in sbieco."
            }
            FacingRefusal::Shape => {
                "Quel bordo ha una forma che una paramontura non segue bene. Finisci quel bordo con \
                 una striscia in sbieco."
            }
        },
    };
    let at = at.map_or_else(String::new, |at| format!("{at} "));
    let name = facing.place(lang);
    let of = if name.is_empty() {
        String::new()
    } else {
        format!(" ({name})")
    };
    match lang {
        Lang::En => format!("Warning: {at}the facing{of} you asked for is missing. {why}"),
        Lang::It => format!("Attenzione: {at}manca la paramontura{of} che hai chiesto. {why}"),
    }
}

/// What the cover says of the facings: regular text, and what to mind.
fn sentences(
    sizes: &[(Option<u32>, &Facings)],
    pairs: impl Fn(&Facing) -> bool,
    lang: Lang,
) -> Vec<(Font, String)> {
    let mut out = Vec::new();
    let all = every(sizes);
    if !all.is_empty() {
        let what = match lang {
            Lang::En => {
                "A facing is a strip with the same shape as the edge: you sew it to the edge and \
                 turn it to the inside of the garment, so it does not show from the outside."
            }
            Lang::It => {
                "La paramontura \u{E8} una striscia con la stessa forma del bordo: si cuce sul \
                 bordo e si rivolta all'interno del capo, cos\u{EC} da fuori non si vede."
            }
        };
        out.push((Font::Regular, what.to_owned()));
    }
    for facing in &all {
        let of = |f: fn(&Facing) -> f64| -> Vec<(Option<u32>, f64)> {
            at_every(sizes, facing.id)
                .map(|(size, at)| (size, f(at)))
                .collect()
        };
        let each = match lang {
            _ if facing.at != Some(EdgingKind::Armhole) || !pairs(facing) => "",
            Lang::En => ", one for each arm",
            Lang::It => ", una per ogni braccio",
        };
        let place = facing.place(lang);
        let name = if place.is_empty() {
            String::new()
        } else {
            format!(", {place}")
        };
        let letter = letters(facing.label);
        let wide = same_or_each(&of(|f| f.width_mm), lang);
        let ring = same_or_each(&of(|f| f.ring_mm), lang);
        out.push((
            Font::Regular,
            match lang {
                Lang::En => format!(
                    "Letter {letter}{name}{each}. Width of the facing: {wide}. Length of the edge: \
                     {ring}."
                ),
                Lang::It => format!(
                    "Lettera {letter}{name}{each}: \u{E8} larga {wide}, il bordo \u{E8} lungo {ring}."
                ),
            },
        ));
    }
    out.extend(
        refusals(sizes, lang)
            .into_iter()
            .map(|said| (Font::Bold, said)),
    );
    out
}

/// "6 cm", or for each size its own ([`lengths`]).
fn same_or_each(all: &[(Option<u32>, f64)], lang: Lang) -> String {
    let said: Vec<String> = all.iter().map(|(_, mm)| lang::cm(*mm, lang)).collect();
    if said.iter().all(|s| *s == said[0]) {
        return said.into_iter().next().unwrap_or_default();
    }
    lengths(all, lang)
}

fn refusals(sizes: &[(Option<u32>, &Facings)], lang: Lang) -> Vec<String> {
    let mut said: Vec<(u32, FacingRefusal)> = Vec::new();
    let mut out = Vec::new();
    for facing in sizes.iter().flat_map(|(_, of)| &of.facings) {
        let Some(why) = facing.refused else { continue };
        if said.contains(&(facing.id, why)) {
            continue;
        }
        said.push((facing.id, why));
        let same = |of: &Facings| of.by_id(facing.id).is_some_and(|f| f.refused == Some(why));
        let on = sizes.iter().filter(|(_, of)| same(of));
        let mut on: Vec<u32> = on.filter_map(|(size, _)| *size).collect();
        on.sort_unstable();
        let at = (on.len() < sizes.len() && !on.is_empty()).then(|| at_sizes(&on, lang));
        out.push(refusal_text(facing, why, at.as_deref(), lang));
    }
    out
}

/// The section of the cover on the facings; nothing without any. If it does not fit, with
/// `after_mm` below it, it goes on the next page, as that of the waistbands does.
pub(super) fn section(
    c: &mut Canvas,
    sizes: &[(Option<u32>, &Facings)],
    pieces: &[PrintPiece<'_>],
    flow: &mut Flow,
    x: f64,
    after_mm: f64,
    lang: Lang,
) {
    let mut said = sentences(sizes, |facing| in_pairs(facing, pieces), lang);
    let faced = every(sizes);
    let on = faced.iter().flat_map(|f| &f.sewn_edges);
    let mut on = on.filter_map(|(p, _)| pieces.get(*p as usize));
    if on.any(cut_once) {
        let way = match lang {
            Lang::En => {
                "The pieces you cut only once have a right way up: lay the paper with the writing \
                 facing up, on the fabric with its right side facing up and on the interfacing with \
                 its glue side facing up."
            }
            Lang::It => {
                "I pezzi da tagliare una volta sola hanno un verso: appoggia la carta con le scritte \
                 in alto, sulla stoffa con il dritto in alto e sulla tela adesiva con il lato della \
                 colla in alto."
            }
        };
        // With the interfacing, before what is missing.
        let at = said.iter().position(|(font, _)| *font == Font::Bold);
        said.insert(at.unwrap_or(said.len()), (Font::Regular, way.to_owned()));
    }
    let many = faced.len() > 1;
    let title = match lang {
        Lang::En if many => "Facings",
        Lang::En => "Facing",
        Lang::It if many => "Paramonture",
        Lang::It => "Paramontura",
    };
    whole_section(c, title, &said, flow, x, after_mm);
}

/// Whether a piece is cut once, open: its facing is drawn as its mirror image, to be sewn right
/// sides together.
fn cut_once(piece: &PrintPiece<'_>) -> bool {
    copies_of(piece) == Copies::One
}

/// Whether the garment has the border twice, one on each side: every piece it is on is cut twice.
fn in_pairs(facing: &Facing, pieces: &[PrintPiece<'_>]) -> bool {
    let mut on = facing
        .sewn_edges
        .iter()
        .map(|(p, _)| pieces.get(*p as usize));
    let sewn = facing.parts.iter().flat_map(|p| p.ends);
    on.all(|p| {
        p.is_some_and(|p| copies_of(p) == Copies::Pair || p.centre.iter().any(Option::is_some))
    }) && !sewn.clone().any(|e| e == FacingEndNote::Fold)
}

/// The lines of the facings in the list of the seams: letter and text.
pub(super) fn seam_lines(facings: &Facings, names: &[String], lang: Lang) -> Vec<(u32, String)> {
    let line = |facing: &Facing| {
        let mut on: Vec<String> = Vec::new();
        for (p, _) in &facing.sewn_edges {
            let name = piece_name(names, *p);
            if on.iter().all(|n| n != name) {
                on.push(name.to_owned());
            }
        }
        let long = lang::mm(facing.ring_mm, lang);
        let (name, on) = (facing.called(lang), and(&on, lang));
        let said = match lang {
            Lang::En => format!("{name} with {on}: {long} mm"),
            Lang::It => format!("{name} con {on}: {long} mm"),
        };
        (facing.label, said)
    };
    facings.held().map(line).collect()
}

/// What the steps know of the garment.
#[derive(Clone, Copy)]
pub(super) struct Sewn {
    /// The zip where the ends are turned back.
    pub zip: ZipAt,
    /// These are not all the facings of the garment: the steps say which.
    pub some: bool,
}

/// The zip where the ends of the facings are turned back.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ZipAt {
    /// There is none.
    Nowhere,
    /// Put in before the facings.
    Done,
    /// Put in after them.
    Later,
}

impl ZipAt {
    /// What to do with the end that is turned back, once the facing is inside.
    fn tape(self, lang: Lang) -> &'static str {
        match (lang, self) {
            (Lang::En, Self::Done) => {
                "At the zip, fold the last 5 mm of the edge to the inside too, and sew the end of \
                 the facing to the zip tape by hand, away from the teeth."
            }
            (Lang::En, Self::Later) => {
                "Where the zip goes, leave the end of the facing loose: you sew it when the zip is \
                 in."
            }
            (Lang::En, Self::Nowhere) => {
                "At the opening, fold the last 5 mm of the edge to the inside too, and sew the end \
                 of the facing by hand to the folded seam allowance of the garment."
            }
            (Lang::It, Self::Done) => {
                "Alla cerniera piega all'interno anche gli ultimi 5 mm del bordo, e cuci a mano la \
                 fine della paramontura sul nastro, lontano dai denti."
            }
            (Lang::It, Self::Later) => {
                "Dove va la cerniera lascia libera la fine della paramontura: la cuci quando la \
                 cerniera \u{E8} messa."
            }
            (Lang::It, Self::Nowhere) => {
                "All'apertura piega all'interno anche gli ultimi 5 mm del bordo, e cuci a mano la \
                 fine della paramontura sul margine ripiegato del capo."
            }
        }
    }
}

/// The steps of the facings round a seam that takes the end of a row of buttons.
pub(super) struct Halves {
    /// Before that seam.
    pub before: Vec<String>,
    /// After the last zip.
    pub after: Vec<String>,
}

/// The steps of the facings where the zip is put in after a seam that takes the end of a row of
/// buttons, which is sewn on the finished fronts. Before that seam the facings of the buttons and
/// those that meet no zip; one that is turned back beside the zip waits for it. One that is cut in
/// one with that of the buttons cannot wait: only its end is left, to be sewn to the tape.
pub(super) fn halves(sizes: &[(Option<u32>, &Facings)], laps: &lap::Faced, lang: Lang) -> Halves {
    let turned = |label: u32| {
        let mut all = sizes.iter().flat_map(|(_, of)| of.held());
        all.any(|f| f.label == label && f.turned())
    };
    let waits = |f: &Facing| turned(f.label) && !laps.holds(f.label);
    let only = |late: bool| -> Vec<(Option<u32>, Facings)> {
        let of = |of: &Facings| Facings {
            facings: (of.held()).filter(|f| waits(f) == late).cloned().collect(),
        };
        sizes.iter().map(|(size, all)| (*size, of(all))).collect()
    };
    let (soon, late) = (only(false), only(true));
    let refs = [&soon, &late].map(|half| {
        let each = half.iter().map(|(size, of)| (*size, of));
        each.collect::<Vec<_>>()
    });
    let some_late = late.iter().any(|(_, of)| of.any());
    let at = |zip| Sewn {
        zip,
        some: some_late,
    };
    let before = steps(&refs[0], at(ZipAt::Later), laps, lang);
    let mut after = steps(&refs[1], at(ZipAt::Done), &lap::Faced::NONE, lang);
    let beside = laps.far(FacingEndNote::turned);
    let hand = match lang {
        Lang::En => {
            "Open the zip. By hand, sew the end of the facing that you left loose to the zip tape, \
             away from the teeth."
        }
        Lang::It => {
            "Apri la cerniera e cuci a mano sul nastro, lontano dai denti, la fine della \
             paramontura che hai lasciato libera."
        }
    };
    let hand = told_or(beside, &refs[0], Facing::turned, hand, lang);
    if !hand.is_empty() {
        after.push(hand.trim_start().to_owned());
    }
    Halves { before, after }
}

/// `said` of the sizes where a facing is as `is` says: with their names if there are others, with
/// a space before; nothing if there is none.
fn told(
    sizes: &[(Option<u32>, &Facings)],
    is: fn(&Facing) -> bool,
    said: &str,
    lang: Lang,
) -> String {
    let on = sizes.iter().filter(|(_, of)| of.held().any(is));
    let on: Vec<Option<u32>> = on.map(|(size, _)| *size).collect();
    if on.is_empty() {
        return String::new();
    }
    if on.len() == sizes.len() {
        return format!(" {said}");
    }
    let mut on: Vec<u32> = on.into_iter().flatten().collect();
    on.sort_unstable();
    format!(" {}", for_sizes(&on, said, lang))
}

/// [`told`], but for `every` size where the facings of the buttons are as `is` says too.
fn told_or(
    every: bool,
    sizes: &[(Option<u32>, &Facings)],
    is: fn(&Facing) -> bool,
    said: &str,
    lang: Lang,
) -> String {
    if every {
        format!(" {said}")
    } else {
        told(sizes, is, said, lang)
    }
}

/// The step that makes one facing of its parts and finishes its inner edge; `laps`: those of the
/// buttons may have the same ends, at every size.
fn assembly_text(sizes: &[(Option<u32>, &Facings)], laps: &lap::Faced, lang: Lang) -> String {
    // The line where it is turned back is that of one size.
    let [join, turn, side] = ends_words(sizes.len() == 1, lang);
    let [joined, turned, one_side] = [
        laps.joined(),
        laps.far(FacingEndNote::turned),
        laps.far(FacingEndNote::one_side),
    ];
    let parts = [
        told_or(joined, sizes, Facing::joined, &join, lang),
        told_or(turned, sizes, Facing::turned, &turn, lang),
        told_or(one_side, sizes, Facing::one_side, &side, lang),
    ];
    let some = |every: bool, is: fn(&Facing) -> bool| {
        let on = sizes.iter().filter(|(_, of)| of.held().any(is)).count();
        !every && on > 0 && on < sizes.len()
    };
    // After what only some sizes do, back to all of them.
    let back = some(joined, Facing::joined)
        || some(turned, Facing::turned)
        || some(one_side, Facing::one_side);
    let parts = parts.concat();
    let said = match lang {
        Lang::En => {
            let head = match (parts.is_empty(), back) {
                (true, _) => "Sew",
                (false, true) => "Then, in all sizes, sew",
                (false, false) => "Then sew",
            };
            format!(
                "{parts} {head} a zigzag along the edge without a letter, the one that stays loose, \
                 so that it does not fray."
            )
        }
        Lang::It => {
            let head = match (parts.is_empty(), back) {
                (true, _) => "Fai",
                (false, true) => "Poi, a tutte le taglie, fai",
                (false, false) => "Poi fai",
            };
            format!(
                "{parts} {head} lo zigzag lungo il bordo senza lettera, quello che resta libero, \
                 perch\u{E9} non si sfilacci."
            )
        }
    };
    said.trim_start().to_owned()
}

/// What to do at the ends of the parts: where they are joined, where they are turned back, and
/// whose left and right are meant. They quote [`end_text`]. `line`: the line of the fold is drawn.
fn ends_words(line: bool, lang: Lang) -> [String; 3] {
    let by = lang::cm(TURN_MM, lang);
    match lang {
        Lang::En => {
            let line = if line { ", along the dashed line" } else { "" };
            [
                "Join the pieces of each facing at the short ends marked \u{201C}join\u{201D}, \
                 right sides together: they meet as the pieces of the garment do at the same seam. \
                 Press the seam allowances open."
                    .to_owned(),
                format!(
                    "Where it says \u{201C}fold back\u{201D}, do not join: fold {by} from the cut \
                     edge to the wrong side{line}, and press."
                ),
                "Where it says what to do on the left and on the right, it means the left and the \
                 right of the person wearing the garment: the zip is on one side only."
                    .to_owned(),
            ]
        }
        Lang::It => {
            let line = if line {
                ", fino alla linea tratteggiata"
            } else {
                ""
            };
            [
                "Unisci i pezzi di ogni paramontura per i lati corti dove c'\u{E8} scritto \
                 \u{AB}unisci\u{BB}, dritto contro dritto: si incontrano come i pezzi del capo alla \
                 stessa cucitura. Stira aperti i margini."
                    .to_owned(),
                format!(
                    "Dove c'\u{E8} scritto \u{AB}ripiega\u{BB} non unire: piega verso il rovescio \
                     {by} dal bordo tagliato{line}, e stira."
                ),
                "Dove c'\u{E8} scritto cosa fare a sinistra e a destra, si intende di chi indossa il \
                 capo: la cerniera \u{E8} da una parte sola."
                    .to_owned(),
            ]
        }
    }
}

/// The steps that sew the facings on, for whoever does it for the first time: all of them
/// together, step by step, with those of the buttons.
pub(super) fn steps(
    sizes: &[(Option<u32>, &Facings)],
    garment: Sewn,
    laps: &lap::Faced,
    lang: Lang,
) -> Vec<String> {
    let all = every(sizes);
    if all.is_empty() && laps.letters.is_empty() {
        return Vec::new();
    }
    let one = all.len() + laps.letters.len() == 1;
    let which = garment.some.then(|| {
        let mut each: Vec<String> = all.iter().map(|f| letters(f.label).to_string()).collect();
        each.extend(laps.letters.iter().cloned());
        and(&each, lang)
    });
    let the = the_facings(one, which.as_deref(), lang);
    let prepare = match lang {
        Lang::En => format!(
            "Prepare {the}: press the fusible interfacing onto the wrong side of each piece, with \
             its glue side, the rough one, against the fabric."
        ),
        Lang::It => format!(
            "Prepara {the}: stira la tela adesiva sul rovescio di ogni pezzo, con il lato della \
             colla, quello ruvido, contro la stoffa."
        ),
    };
    let mut out = vec![prepare, assembly_text(sizes, laps, lang)];
    let beside = laps.far(FacingEndNote::turned);
    let open = open_words(garment.zip == ZipAt::Done, lang);
    let open = told_or(beside, sizes, Facing::turned, open, lang);
    out.push(sew_step(sizes, &all, one, laps, &open, lang));
    if laps.free(false) {
        out.push(at_the_hem(lang).to_owned());
    }
    out.extend(trim_and_understitch(lang).map(str::to_owned));
    let tape = garment.zip.tape(lang);
    let tape = told_or(beside, sizes, Facing::turned, tape, lang);
    let band = match lang {
        _ if !laps.banded() => "",
        Lang::En => {
            " Where the waistband goes, sew the button facing to the edge of the garment, 5 mm from \
             the cut edge: this seam is then hidden inside the waistband."
        }
        Lang::It => {
            " Dove arriva il cinturino cuci la paramontura dei bottoni al bordo del capo, a 5 mm dal \
             bordo tagliato: questa cucitura resta poi dentro il cinturino."
        }
    };
    let collar = match lang {
        _ if !laps.collared() => "",
        Lang::En => {
            " Where it says \u{201C}caught in the collar\u{201D}, sew the button facing to the \
             neckline, 5 mm from the cut edge: this seam is then hidden inside the collar."
        }
        Lang::It => {
            " Dove c'\u{E8} scritto \u{AB}si prende nel colletto\u{BB} cuci la paramontura dei \
             bottoni allo scollo, a 5 mm dal bordo tagliato: questa cucitura resta poi dentro il \
             colletto."
        }
    };
    out.push(match lang {
        Lang::En => format!(
            "Turn {the} to the inside of the garment and press the edge. Hold the loose edge down \
             with a few hand stitches on the seam allowances of the garment, without going through \
             to the right side.{tape}{band}{collar}"
        ),
        Lang::It => format!(
            "Rivolta {the} all'interno del capo e stira il bordo. Ferma il bordo libero con qualche \
             punto a mano sui margini delle cuciture del capo, senza bucare il dritto.{tape}{band}{collar}"
        ),
    });
    out
}

/// "the facing", "the facings", or with the letters `which` of those that are meant.
fn the_facings(one: bool, which: Option<&str>, lang: Lang) -> String {
    match (lang, which) {
        (Lang::En, None) => lang::pick(usize::from(one), "the facing", "the facings").to_owned(),
        (Lang::En, Some(which)) if one => format!("facing {which}"),
        (Lang::En, Some(which)) => format!("facings {which}"),
        (Lang::It, None) if one => "la paramontura".to_owned(),
        (Lang::It, None) => "le paramonture".to_owned(),
        (Lang::It, Some(which)) if one => format!("la paramontura {which}"),
        (Lang::It, Some(which)) => format!("le paramonture {which}"),
    }
}

/// How the seam starts and ends beside an opening; `zip`: with its zip in.
fn open_words(zip: bool, lang: Lang) -> &'static str {
    match (lang, zip) {
        (Lang::En, true) => {
            "Open the zip first. The facing ends 5 mm before its teeth: start and end the seam where \
             the facing starts and ends."
        }
        (Lang::En, false) => {
            "At the opening, start and end the seam where the facing starts and ends."
        }
        (Lang::It, true) => {
            "Prima apri la cerniera. L\u{EC} la paramontura finisce 5 mm prima dei denti: comincia e \
             finisci la cucitura dove comincia e finisce la paramontura."
        }
        (Lang::It, false) => {
            "All'apertura comincia e finisci la cucitura dove comincia e finisce la paramontura."
        }
    }
}

/// The step that sews the facings `all`, and those of the buttons, to the borders; `one`: there is
/// one alone; `open`: what is done beside an opening, with a space before.
fn sew_step(
    sizes: &[(Option<u32>, &Facings)],
    all: &[&Facing],
    one: bool,
    laps: &lap::Faced,
    open: &str,
    lang: Lang,
) -> String {
    let pair = |letter: &str, place: &str| {
        let pair = match lang {
            Lang::En => format!("{letter} to {letter}"),
            Lang::It => format!("{letter} con {letter}"),
        };
        if place.is_empty() {
            pair
        } else {
            format!("{pair} ({place})")
        }
    };
    let bordered = all.iter().map(|f| {
        let place = if one { "" } else { f.place(lang) };
        pair(&letters(f.label).to_string(), place)
    });
    let button_edge = match lang {
        Lang::En => "button edge",
        Lang::It => "bordo dei bottoni",
    };
    let mut pairs: Vec<String> = bordered.collect();
    pairs.extend(laps.letters.iter().map(|l| pair(l, button_edge)));
    let pairs = and(&pairs, lang);
    let dart = |of: &Facings| of.held().any(Facing::on_dart);
    let darts = sizes.iter().filter(|(_, of)| dart(of)).count();
    let every = darts == sizes.len();
    let on_dart = match lang {
        _ if darts == 0 => "",
        Lang::En if every => ", the notch marked \u{201C}dart\u{201D} on the sewn dart",
        Lang::En => {
            ", the notch marked \u{201C}dart\u{201D}, if your size has it, on the sewn dart"
        }
        Lang::It if every => ", la tacca \u{AB}pince\u{BB} sulla pince cucita",
        Lang::It => ", la tacca \u{AB}pince\u{BB}, se la tua taglia ce l'ha, sulla pince cucita",
    };
    let corner = match lang {
        _ if !laps.corner() => "",
        Lang::En => {
            " Where two edges meet in a corner, do not cut the thread: stop with the needle in the \
             fabric, turn the garment and go on along the other edge."
        }
        Lang::It => {
            " Dove due bordi fanno angolo non tagliare il filo: fermati con l'ago nella stoffa, \
             gira il capo e continua sull'altro bordo."
        }
    };
    let above = match lang {
        _ if !laps.free(true) => "",
        Lang::En => {
            " At the top, sew the button facing to the edge of the garment too, where the \
             pattern says \u{201C}sew to the edge of the garment\u{201D}."
        }
        Lang::It => {
            " In alto cuci la paramontura dei bottoni anche al bordo del capo, dove c'\u{E8} scritto \
             \u{AB}cuci al bordo del capo\u{BB}."
        }
    };
    match lang {
        Lang::En => {
            let by_one = if one { "" } else { ", one edge at a time" };
            format!(
                "Sew {pairs}{by_one}. With the garment right side out, lay the facing on the edge, \
                 right sides together, its seams on those of the garment{on_dart}. Pin it, and sew \
                 along the dashed line beside the letter.{open}{corner}{above}"
            )
        }
        Lang::It => {
            let by_one = if one { "" } else { ", un bordo alla volta" };
            format!(
                "Cuci {pairs}{by_one}: con il capo sul dritto appoggia la paramontura sul bordo, \
                 dritto contro dritto, le sue cuciture su quelle del capo{on_dart}. Metti gli spilli \
                 e cuci lungo la linea tratteggiata accanto alla lettera.{open}{corner}{above}"
            )
        }
    }
}

/// The step at the lower end of the facing of the buttons, on a free hem.
fn at_the_hem(lang: Lang) -> &'static str {
    match lang {
        Lang::En => {
            "At the bottom of the button edge, the facing is still on the right side of the \
             garment: sew it to the garment along the hem line, from the edge to where the facing \
             ends."
        }
        Lang::It => {
            "In fondo al bordo dei bottoni la paramontura \u{E8} ancora sul dritto del capo: cucila \
             al capo sulla linea dell'orlo, dal bordo fin dove finisce la paramontura."
        }
    }
}

/// The two steps between the seam of the facings and turning them inside.
fn trim_and_understitch(lang: Lang) -> [&'static str; 2] {
    match lang {
        Lang::En => [
            "Trim the seam allowances you have just sewn to 5 mm. Where the edge is curved, clip \
             them: make small cuts every 1-2 cm, without reaching the seam. This lets the edge lie \
             flat. At the corners make one cut towards the point.",
            "Understitch: open the facing outwards, push the seam allowances under it and sew them \
             to it, from the right side, 2 mm from the seam. Do not catch the garment. This keeps \
             the facing inside. Where the machine does not reach, stop short.",
        ],
        Lang::It => [
            "Rifila a 5 mm i margini che hai appena cucito. Dove il bordo \u{E8} curvo fai nei \
             margini dei taglietti ogni 1-2 cm, senza arrivare alla cucitura: cos\u{EC} il bordo si \
             distende. Negli angoli fanne uno verso la punta.",
            "Fai il sottopunto: apri la paramontura verso l'esterno, spingi i margini sotto di lei e \
             cucili insieme a lei, dal dritto, a 2 mm dalla cucitura. Non prendere il capo. Serve a \
             tenere la paramontura dentro. Dove la macchina non arriva fermati prima.",
        ],
    }
}
