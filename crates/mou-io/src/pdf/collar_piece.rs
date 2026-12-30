//! What is on the two pieces of a shirt collar (M10): see [`collar`](super::collar).
//!
//! They are long and low: their name is on fewer and wider lines than that of the others. Beside each
//! notch is what it meets, the same word on the edges that are sewn together. The stand has a mark
//! that the garment gives to no other piece: where the collar ends on its upper edge, which goes on
//! past it. Buttonhole and button are both on the one half that is drawn, as on the front.
//!
//! # Sizes nested
//!
//! The front ends of the sizes are the same lines: they are drawn once. What changes is where the
//! piece is folded and where the shoulder is, by less than a millimetre from a size to the next. So
//! these are thin lines side by side ([`Fan`]), each in the line of its size, and each has its number
//! on a row of its own, right before it: the line of a size is the first after its number.

use glam::DVec2;
use mou_pattern::sheet::{PrintPiece, Sheet, Turn};

use crate::lang::Lang;

use super::band::{BandMeets, meets_text};
use super::canvas::{Align, Canvas, PT_PER_MM};
use super::centre::{self, one_sheet};
use super::collar::{self, CollarNote, CollarPart};
use super::facing::{self, Room, Side};
use super::text::{self, Font};
use super::{
    CUT_MM, LETTER_INSET_MM, NAME_PAD_MM, NOTCH_MM, NameBlock, Nest, PieceInfo, PrintMeta,
    SEAM_LINE_MM, boxes_meet, draw_notch, lap, letters, place, reading_angle, size_dash, turned,
};

/// The name, and what is under it, pt.
const NAME_PT: [f64; 2] = [12.0, 8.0];
/// The number of a size on a fan, pt; the height of its row, and between it and its line, mm.
const NUMBER_PT: f64 = 6.5;
const ROW_MM: f64 = 2.3;
const NUMBER_GAP_MM: f64 = 0.45;
/// The lines of a fan, mm.
const FAN_MM: f64 = 0.18;
/// How far the lines of the notches of the collar go into it, past their rows, mm.
const PAST_ROWS_MM: f64 = 1.5;
/// Between the grain line and the nearest fold line, mm: the words along the fold are between them.
const GRAIN_FROM_FOLD_MM: f64 = 21.0;
/// Between the ends of the grain line and the cutting line, mm.
const GRAIN_INSET_MM: f64 = 3.5;
/// Where a letter is tried along its edge.
const LETTER_AT: [f64; 9] = [0.5, 0.45, 0.55, 0.4, 0.6, 0.35, 0.65, 0.3, 0.7];
/// How much of a notch is cut into the margin, mm.
const SNIP_MM: f64 = 5.0;
/// The outline of a size this near to that of the first is the same line, mm.
const SAME_LINE_MM: f64 = 0.15;

/// The lines of the sizes for one point of the piece, side by side.
struct Fan {
    lines: Vec<Line>,
    /// The way the numbers read: across the lines.
    along: DVec2,
}

struct Line {
    ends: [DVec2; 2],
    size: String,
    /// The size among those of the print: the line is that of its cutting line.
    layer: usize,
    /// The middle of its numbers.
    at: Vec<DVec2>,
}

fn number_wide_mm(size: &str) -> f64 {
    text::width(Font::Bold, NUMBER_PT, size) / PT_PER_MM
}

impl Fan {
    /// The lines `of`, each of a size and from its first end to the other, read along `along`: the
    /// rows of the numbers start `from` mm from the first ends. `sizes`: those of the print.
    fn new(mut of: Vec<(u32, [DVec2; 2])>, sizes: &[u32], along: DVec2, from: f64) -> Self {
        let middle = |[a, b]: &[DVec2; 2]| (*a + *b).dot(along);
        of.sort_by(|(_, a), (_, b)| middle(a).total_cmp(&middle(b)));
        let long = of.iter().map(|(_, [a, b])| a.distance(*b));
        let room = long.fold(f64::INFINITY, f64::min) - from;
        #[allow(clippy::cast_precision_loss)]
        let high = of.len() as f64 * ROW_MM;
        // Twice where there is room: then a ruler can be laid on the two.
        let times = if room >= 2.0 * high { 2 } else { 1 };
        let step = room / f64::from(times);
        let line = |(k, (size, [a, b])): (usize, (u32, [DVec2; 2]))| {
            let up = (b - a).normalize_or_zero();
            let layer = sizes.iter().position(|&s| s == size).unwrap_or(0);
            let size = size.to_string();
            let back = NUMBER_GAP_MM + 0.5 * number_wide_mm(&size);
            #[allow(clippy::cast_precision_loss)]
            let row = (k as f64 + 0.5) * ROW_MM;
            let at = (0..times).map(|t| {
                let row = from + f64::from(t) * step + (step - high).max(0.0) / 2.0 + row;
                a + up * row - along * back
            });
            Line {
                ends: [a, b],
                at: at.collect(),
                size,
                layer,
            }
        };
        Self {
            lines: of.into_iter().enumerate().map(line).collect(),
            along,
        }
    }

    /// What it takes in the plane, the numbers too.
    fn area(&self) -> Option<[DVec2; 2]> {
        let half = |l: &Line| DVec2::splat(0.5 * number_wide_mm(&l.size).max(ROW_MM));
        let numbers = self.lines.iter().flat_map(|l| {
            let half = half(l);
            l.at.iter().flat_map(move |&c| [c - half, c + half])
        });
        let ends = self.lines.iter().flat_map(|l| l.ends);
        ends.chain(numbers).fold(None, |b: Option<[DVec2; 2]>, p| {
            Some(b.map_or([p; 2], |[lo, hi]| [lo.min(p), hi.max(p)]))
        })
    }

    fn draw(&self, c: &mut Canvas, here: [DVec2; 2]) {
        if !self.area().is_some_and(|a| boxes_meet(a, here)) {
            return;
        }
        c.width_mm(FAN_MM);
        // They are less than a millimetre apart: each in the line of its size can be followed.
        for l in &self.lines {
            size_dash(c, l.layer);
            c.line(l.ends[0], l.ends[1]);
        }
        c.dash_mm(None);
        // A white ground under each number, that breaks the lines before its own.
        let angle = reading_angle(self.along, Turn::Quarter);
        let across = self.along.perp();
        for l in &self.lines {
            let u = self.along * (0.5 * number_wide_mm(&l.size) + 0.3);
            let v = across * (0.5 * ROW_MM - 0.1);
            for &p in &l.at {
                c.fill_gray(1.0);
                c.quad([p - u - v, p + u - v, p + u + v, p - u + v]);
                c.fill_gray(0.0);
                c.text(Font::Bold, NUMBER_PT, p, Align::Centre, angle, &l.size);
            }
        }
    }
}

/// What only a piece of a collar has, in the plane.
pub(super) struct Marks {
    words: facing::Marks,
    /// Where the collar ends on the upper edge of the stand.
    ends: Vec<[DVec2; 2]>,
    hole: Vec<[DVec2; 2]>,
    button: Vec<DVec2>,
    /// Of a nested print: where the shoulders are, and where each size is folded.
    fans: Vec<Fan>,
}

impl Marks {
    /// Every size is folded on a line of its own, which is drawn here.
    pub(super) fn own_folds(&self) -> bool {
        !self.fans.is_empty()
    }
}

pub(super) fn draw(c: &mut Canvas, marks: &Marks, here: [DVec2; 2]) {
    c.width_mm(NOTCH_MM);
    c.butt_caps();
    for &[a, b] in &marks.ends {
        if boxes_meet([a.min(b), a.max(b)], here) {
            c.line(a, b);
        }
    }
    c.round_caps();
    lap::draw_fastenings(c, &marks.hole, &marks.button, here);
    for fan in &marks.fans {
        fan.draw(c, here);
    }
    facing::draw(c, &marks.words, here);
}

/// A piece at one size, in the plane.
struct Own<'a> {
    size: Option<u32>,
    print: PrintPiece<'a>,
    note: &'a CollarNote,
    at: (DVec2, Turn),
}

/// A notch of an edge: what it meets, and which of those that meet the same it is.
type Key = (BandMeets, usize);

impl Own<'_> {
    fn plane(&self, p: DVec2) -> DVec2 {
        self.at.1.apply(p) + self.at.0
    }

    fn side(&self, edge: u32) -> Option<Side> {
        let edge = edge as usize;
        (edge < self.print.piece.edges.len())
            .then(|| Side::on(self.print.piece, edge, self.at))
            .flatten()
    }

    /// The notches drawn along edge `edge`, from the front to the back.
    fn notches(&self, part: CollarPart, edge: u32) -> Vec<(Key, f64)> {
        let which = usize::from(part == CollarPart::Fall);
        let all = self.note.notches[which].iter();
        let mut on: Vec<(BandMeets, f64)> = all
            .filter(|n| n.edge == edge && !n.corner)
            .map(|n| (n.meets, n.at_mm))
            .collect();
        // The upper edge of the stand runs from the back.
        let from_front = |mm: f64| if edge == 0 { mm } else { -mm };
        on.sort_by(|(_, a), (_, b)| from_front(*a).total_cmp(&from_front(*b)));
        let same = |k: usize| on[..k].iter().filter(|(m, _)| *m == on[k].0).count();
        let keys: Vec<Key> = (0..on.len()).map(|k| (on[k].0, same(k))).collect();
        keys.into_iter().zip(on.iter().map(|(_, mm)| *mm)).collect()
    }

    fn fold(&self) -> Option<[DVec2; 2]> {
        Some(self.print.cut_line.fold?.map(|p| self.plane(p)))
    }

    /// From `p`, on the seam line, out to the cutting line, mm.
    fn margin_mm(&self, p: DVec2) -> f64 {
        let cut = self.print.cut_line.points.windows(2);
        let near = cut.map(|w| off_line(&[self.plane(w[0]), self.plane(w[1])], p));
        near.fold(f64::INFINITY, f64::min)
    }
}

/// How far `p` is from the polyline `line`, mm.
fn off_line(line: &[DVec2], p: DVec2) -> f64 {
    let near = line.windows(2).map(|w| {
        let along = w[1] - w[0];
        let t = (p - w[0]).dot(along) / along.length_squared().max(1e-12);
        p.distance(w[0] + along * t.clamp(0.0, 1.0))
    });
    near.fold(f64::INFINITY, f64::min)
}

/// Piece `i` at every size that has it: the first is the one it is drawn as.
fn own_sizes<'a>(
    i: usize,
    (id, part): (u32, CollarPart),
    pieces: &[PrintPiece<'a>],
    info: &PieceInfo,
    meta: &PrintMeta<'a>,
    nest: Option<&Nest<'a>>,
) -> Vec<Own<'a>> {
    let own = |size, print: PrintPiece<'a>, note, at| {
        // The stand and the collar have four edges: another outline has no place for the marks.
        let whole = print.piece.edges.len() == 4;
        let on_it = |n: &collar::CollarNotch| n.edge < 4;
        let which = usize::from(part == CollarPart::Fall);
        let note: &CollarNote = note;
        (whole && note.notches[which].iter().all(on_it)).then_some(Own {
            size,
            print,
            note,
            at: (at, info.turn),
        })
    };
    let sizes = collar::of_sizes(meta, nest);
    let of = sizes.iter().enumerate().filter_map(|(k, &(size, of))| {
        let note = of.held().find(|c| c.id == id)?;
        match nest {
            Some(nest) => {
                let print = *nest.layers.get(k)?.pieces.get(i)?;
                own(size, print, note, nest.places.get(k)?.get(i)?.at)
            }
            None => own(size, *pieces.get(i)?, note, info.at),
        }
    });
    of.collect()
}

/// Puts on the pieces of the collars what they have of their own, in place of the name, the letters,
/// the grain line and the words of the fold of a piece of the garment.
pub(super) fn dress(
    infos: &mut [PieceInfo],
    pieces: &[PrintPiece<'_>],
    names: &[String],
    sheet: &Sheet,
    meta: &PrintMeta<'_>,
    nest: Option<&Nest<'_>>,
) {
    for (i, info) in infos.iter_mut().enumerate() {
        let Some((note, part)) = collar::part_of(meta, nest, i, pieces.len()) else {
            continue;
        };
        let sizes = own_sizes(i, (note.id, part), pieces, info, meta, nest);
        let Some(base) = sizes.first() else { continue };
        let nested = nest.is_some();
        let reads = info.turn.apply(DVec2::X);

        let mut fans = Vec::new();
        if let Some(nest) = nest {
            fans.extend(shoulder_fans(&sizes, nest.sizes, part, reads));
            let folds = sizes
                .iter()
                .filter_map(|own| Some((own.size?, own.fold()?)));
            fans.push(Fan::new(folds.collect(), nest.sizes, reads, 0.0));
        }
        let taken: Vec<[DVec2; 2]> = fans.iter().filter_map(Fan::area).collect();
        info.grain = grain(&sizes).unwrap_or(info.grain);
        info.letters = own_letters(base, part, sheet, &taken);
        (info.name, info.centre) = (None, centre::CentreMarks::default());

        let mut room = Room::new(&base.print, info, i, sheet, nest);
        for &area in &taken {
            room.avoid(area);
        }
        let mut marks = Marks {
            words: facing::Marks::default(),
            ends: Vec::new(),
            hole: Vec::new(),
            button: Vec::new(),
            fans,
        };
        // The words are beside what they say: the name of the piece goes where they leave room.
        if part == CollarPart::Stand {
            let plane = |p| base.plane(p);
            marks.hole.extend(base.note.hole.map(|h| h.map(plane)));
            marks.button.extend(base.note.button.map(plane));
            for area in lap::fastening_areas(&marks.hole, &marks.button) {
                room.avoid(area);
            }
            hole_words(&mut room, base, meta.lang);
            collar_ends(&mut room, &mut marks.ends, &sizes, meta.lang);
        }
        notch_words(&mut room, base, part, meta.lang);
        let mut avoid = taken;
        avoid.extend(lap::fastening_areas(&marks.hole, &marks.button));
        avoid.extend(room.written());
        info.name = Some(name(&names[i], base, meta));
        settle_name(info, base, sheet, avoid);
        let fold = base.fold();
        info.centre = if nested {
            centre::CentreMarks {
                fold,
                ..centre::CentreMarks::default()
            }
        } else {
            fold_symbol(base, info, sheet, meta)
        };
        if let Some(name) = &info.name {
            let half = name.half + DVec2::splat(NAME_PAD_MM);
            room.avoid([name.centre - half, name.centre + half]);
        }
        if let Some(symbol) = &info.centre.symbol {
            room.avoid(symbol.area);
        }
        fold_words(&mut room, &sizes, nested, meta.lang);
        marks.words = room.marks;
        info.collar = Some(marks);
    }
}

/// The lines of the notches that are not at the same place at every size: those of the stand go from
/// its lower edge to the upper one, those of the collar a little into it.
fn shoulder_fans(sizes: &[Own<'_>], print: &[u32], part: CollarPart, reads: DVec2) -> Vec<Fan> {
    let mut keys: Vec<Key> = Vec::new();
    for own in sizes {
        for (key, _) in own.notches(part, 0) {
            if key.0 != BandMeets::CentreFront && !keys.contains(&key) {
                keys.push(key);
            }
        }
    }
    #[allow(clippy::cast_precision_loss)]
    let rows = sizes.len() as f64 * ROW_MM + PAST_ROWS_MM;
    let line = |own: &Own<'_>, key: Key| {
        let on = |edge: u32| {
            let all = own.notches(part, edge);
            let (_, mm) = *all.iter().find(|(k, _)| *k == key)?;
            own.side(edge)?.at(mm)
        };
        let [from, _, into] = on(0)?;
        let to = match part {
            CollarPart::Stand => on(own.note.stand_top)?[0],
            CollarPart::Fall => from + into * rows,
        };
        Some((own.size?, [from, to]))
    };
    let fan = |key: &Key| {
        let of: Vec<_> = sizes.iter().filter_map(|own| line(own, *key)).collect();
        (!of.is_empty()).then(|| Fan::new(of, print, reads, 0.0))
    };
    keys.iter().filter_map(fan).collect()
}

/// The grain line: upright from edge to edge, clear of the words along the fold; in the frame of the
/// piece. That of the outline is too short on so low a piece for its arrows and its word.
fn grain(sizes: &[Own<'_>]) -> Option<[DVec2; 2]> {
    let base = sizes.first()?;
    // Every size is moved as its layer is.
    let back = |own: &Own<'_>| {
        let [a, _] = own.print.cut_line.fold?;
        let shift = own.at.0 - base.at.0;
        let shift = match own.at.1 {
            Turn::None => shift,
            Turn::Quarter => DVec2::new(shift.y, -shift.x),
        };
        Some(a.x + shift.x)
    };
    let x = sizes.iter().filter_map(back).fold(f64::INFINITY, f64::min) - GRAIN_FROM_FOLD_MM;
    let cut = base.print.cut_line.points.windows(2);
    let on = cut.filter(|w| (w[0].x <= x) != (w[1].x <= x));
    let on = on.map(|w| w[0].y + (x - w[0].x) / (w[1].x - w[0].x) * (w[1].y - w[0].y));
    let (high, low) = on.fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), y| {
        (a.min(y), b.max(y))
    });
    (high + 2.0 * GRAIN_INSET_MM < low).then(|| {
        [
            DVec2::new(x, low - GRAIN_INSET_MM),
            DVec2::new(x, high + GRAIN_INSET_MM),
        ]
    })
}

/// The letters of the edges it is sewn along: the stand has two, the collar one.
fn own_letters(
    own: &Own<'_>,
    part: CollarPart,
    sheet: &Sheet,
    taken: &[[DVec2; 2]],
) -> Vec<(DVec2, f64, String)> {
    let [neck, top] = own.note.labels;
    let edges = match part {
        CollarPart::Stand => vec![(0, neck), (own.note.stand_top, top)],
        CollarPart::Fall => vec![(0, top)],
    };
    let letter = |(edge, label): (u32, u32)| {
        let line = own.side(edge)?;
        let spots = LETTER_AT.iter().filter_map(|t| {
            let [p, along, into] = line.at(line.len * t)?;
            Some((p + into * LETTER_INSET_MM, along))
        });
        let spots: Vec<(DVec2, DVec2)> = spots.collect();
        let clear = |p: DVec2| {
            let area = place::around(p, 3.0);
            one_sheet(sheet, area) && !taken.iter().any(|b| boxes_meet(*b, area))
        };
        let &(p, along) = spots.iter().find(|(p, _)| clear(*p)).or(spots.first())?;
        let angle = reading_angle(along, own.at.1);
        Some((p, angle, letters(label).to_string()))
    };
    edges.into_iter().filter_map(letter).collect()
}

/// The name of the piece, its size and how many to cut: wider than those of the others.
fn name(name: &str, own: &Own<'_>, meta: &PrintMeta<'_>) -> NameBlock {
    let [cut, interfacing] = collar::copies(meta.lang);
    let lines = vec![
        (Font::Bold, NAME_PT[0], name.to_owned()),
        (
            Font::Regular,
            NAME_PT[1],
            format!("{} \u{B7} {cut}", meta.size_label),
        ),
        (Font::Regular, NAME_PT[1], interfacing.to_owned()),
    ];
    let (centre, turn) = (own.plane(own.print.piece.label_at), own.at.1);
    let width = |(font, size, said): &(Font, f64, String)| text::width(*font, *size, said);
    let wide = lines.iter().map(width).fold(0.0, f64::max);
    let high: f64 = lines.iter().map(|(_, size, _)| size * 1.3).sum();
    let mut half = DVec2::new(wide, high) / (2.0 * PT_PER_MM);
    if turn != Turn::None {
        half = DVec2::new(half.y, half.x);
    }
    NameBlock {
        turn,
        centre,
        lines,
        half,
        scale: 1.0,
        free: false,
    }
}

/// Moves the name to where it is whole on one sheet, clear of what is on the piece.
fn settle_name(info: &mut PieceInfo, own: &Own<'_>, sheet: &Sheet, mut avoid: Vec<[DVec2; 2]>) {
    avoid.extend(info.letters.iter().map(|(c, ..)| place::around(*c, 2.5)));
    let [a, b] = info.grain.map(|p| own.plane(p));
    avoid.push([a.min(b) - DVec2::splat(2.0), a.max(b) + DVec2::splat(2.0)]);
    let outline: Vec<DVec2> = own
        .print
        .piece
        .points
        .iter()
        .map(|&p| own.plane(p))
        .collect();
    let Some(name) = &mut info.name else { return };
    let spot = (name.centre, name.half);
    if let Some(at) = place::name_spot((sheet, true), spot, &outline, &[], &avoid) {
        name.centre = at;
    }
}

/// The line of the fold and its symbol; the words are too long for so short a fold:
/// [`fold_words`].
fn fold_symbol(
    own: &Own<'_>,
    info: &PieceInfo,
    sheet: &Sheet,
    meta: &PrintMeta<'_>,
) -> centre::CentreMarks {
    let cut = &own.print.cut_line.points;
    let cut: Vec<DVec2> = cut.iter().map(|&p| own.plane(p)).collect();
    let mut avoid = Vec::new();
    if let Some(name) = &info.name {
        avoid.push([name.centre - name.half, name.centre + name.half]);
    }
    let to_plane = |p| own.plane(p);
    let mut out = centre::marks(
        &own.print,
        &cut,
        sheet,
        avoid,
        to_plane,
        |_| false,
        meta.lang,
    );
    out.writings.clear();
    out
}

/// What the fold is, along it.
fn fold_words(room: &mut Room<'_>, sizes: &[Own<'_>], nested: bool, lang: Lang) {
    let Some(line) = sizes.first().and_then(|own| own.side(1)) else {
        return;
    };
    let said: &[&str] = match (lang, nested) {
        (Lang::En, false) => &["centre back", "on the fold"],
        (Lang::En, true) => &["centre back", "on the fold at", "your size's line"],
        (Lang::It, false) => &["centro dietro", "sulla piega"],
        (Lang::It, true) => &["centro dietro", "piega alla riga", "della tua taglia"],
    };
    let said: Vec<String> = said.iter().map(|&s| s.to_owned()).collect();
    // Before the lines of every size and their numbers.
    let mut from = 2.0;
    if let (true, Some([p, _, into])) = (nested, line.at(line.len / 2.0)) {
        let deep = sizes
            .iter()
            .filter_map(|own| Some((own.fold()?[0] - p).dot(into)));
        from += deep.fold(0.0, f64::max) + number_wide_mm("00");
    }
    room.say(&said, &line, line.len / 2.0, from, lang);
}

/// Where the collar ends on the upper edge of the stand, which goes on past it: a notch the
/// garment does not count, since a seam ends there.
fn collar_ends(room: &mut Room<'_>, ends: &mut Vec<[DVec2; 2]>, sizes: &[Own<'_>], lang: Lang) {
    let mut said = false;
    for own in sizes.iter().filter(|own| own.note.lap_mm > 0.0) {
        let top = own.note.stand_top;
        let all = own.note.notches[0].iter();
        let mut all = all.filter(|n| n.edge == top && n.corner);
        let Some(end) = all.find(|n| n.meets == BandMeets::CentreFront) else {
            continue;
        };
        let Some(line) = own.side(top) else { continue };
        let Some([p, _, into]) = line.at(end.at_mm) else {
            continue;
        };
        let margin = own.margin_mm(p);
        let mark = [p - into * margin, p - into * (margin - SNIP_MM).max(0.0)];
        // The sizes have it at the same place.
        if ends.iter().all(|[a, _]| a.distance(mark[0]) > SAME_LINE_MM) {
            ends.push(mark);
        }
        if !said {
            let word = match lang {
                Lang::En => "collar ends here: centre front",
                Lang::It => "il colletto finisce qui: centro davanti",
            };
            room.say(&[word.to_owned()], &line, end.at_mm, 2.6, lang);
            said = true;
        }
    }
}

/// What each notch meets, beside it.
fn notch_words(room: &mut Room<'_>, own: &Own<'_>, part: CollarPart, lang: Lang) {
    let edges = match part {
        CollarPart::Stand => vec![0, own.note.stand_top],
        CollarPart::Fall => vec![0],
    };
    for edge in edges {
        let Some(line) = own.side(edge) else { continue };
        for ((meets, _), mm) in own.notches(part, edge) {
            room.say(&[meets_text(meets, lang)], &line, mm, 2.6, lang);
        }
    }
}

/// Which end of the stand has the buttonhole.
fn hole_words(room: &mut Room<'_>, own: &Own<'_>, lang: Lang) {
    let said = match lang {
        Lang::En => ["buttonhole: wearer's right", "button: wearer's left"],
        Lang::It => ["asola: a destra di chi indossa", "bottone: a sinistra"],
    };
    let said = said.map(str::to_owned);
    let (Some(line), Some([inner, _])) = (own.side(0), own.note.hole) else {
        return;
    };
    let Some([start, along, _]) = line.at(0.0) else {
        return;
    };
    let wide = said.iter().map(|s| text::width(Font::Regular, 7.5, s));
    let wide = wide.fold(0.0, f64::max) / PT_PER_MM;
    let past = (own.plane(inner) - start).dot(along) + 3.0;
    room.say(&said, &line, past + wide / 2.0, 11.0, lang);
}

/// Leaves out the numbers of the sizes along the lines that are the same at every size: those of
/// [`Fan`] say what changes.
pub(super) fn end_labels(nest: &mut Nest<'_>, meta: &PrintMeta<'_>) {
    let Some(first) = nest.layers.first() else {
        return;
    };
    let count = first.pieces.len();
    for i in 0..count {
        if collar::part_of(meta, Some(nest), i, count).is_none() {
            continue;
        }
        let Some((base, line)) = base_line(nest, i) else {
            continue;
        };
        // Past the first fold the outlines of the others are only longer.
        let fold = fold_in_plane(nest, i, base);
        let past = |p: DVec2| fold.is_some_and(|f| off_line(&f, p) <= off_line(&line, p));
        for (k, places) in nest.places.iter_mut().enumerate() {
            if let Some(place) = places.get_mut(i) {
                let off = |p: DVec2| k != base && off_line(&line, p) > SAME_LINE_MM && !past(p);
                place.labels.retain(|(p, _)| off(*p));
            }
        }
    }
}

/// The layer piece `i` is drawn as and its cutting line there, in the plane.
fn base_line(nest: &Nest<'_>, i: usize) -> Option<(usize, Vec<DVec2>)> {
    let k = super::first_with(nest.layers, i);
    let cut = &nest.layers.get(k)?.pieces.get(i)?.cut_line.points;
    let to = in_plane(nest, i, k)?;
    Some((k, cut.iter().map(|&p| to(p)).collect()))
}

/// The fold of piece `i` of layer `k`, in the plane.
fn fold_in_plane(nest: &Nest<'_>, i: usize, k: usize) -> Option<[DVec2; 2]> {
    let fold = nest.layers.get(k)?.pieces.get(i)?.cut_line.fold?;
    let to = in_plane(nest, i, k)?;
    Some(fold.map(to))
}

/// Where the points of piece `i` of layer `k` are in the plane. How it is turned is told by the box
/// it takes there.
fn in_plane(nest: &Nest<'_>, i: usize, k: usize) -> Option<impl Fn(DVec2) -> DVec2 + use<>> {
    let cut = &nest.layers.get(k)?.pieces.get(i)?.cut_line.points;
    let (at, area) = {
        let place = nest.places.get(k)?.get(i)?;
        (place.at, place.area?)
    };
    let turn = [Turn::None, Turn::Quarter].into_iter().find(|&turn| {
        let of = super::bbox_of(cut, at, turn);
        of.is_some_and(|b| b[0].distance(area[0]) + b[1].distance(area[1]) < 1e-6)
    })?;
    Some(move |p| turn.apply(p) + at)
}

/// Draws print piece `i` of layer `k` if it is of a collar: what of its outline is not that of the
/// size it is drawn as, and its notches. `false` if it is no collar.
pub(super) fn draw_layer(
    c: &mut Canvas,
    nest: &Nest<'_>,
    (k, i): (usize, usize),
    info: &PieceInfo,
    here: [DVec2; 2],
) -> bool {
    if info.collar.is_none() {
        return false;
    }
    let (Some(piece), Some(to), Some((base, line))) = (
        nest.layers[k].pieces.get(i),
        nest.places[k].get(i),
        base_line(nest, i),
    ) else {
        return true;
    };
    if base == k {
        return true;
    }
    let fold = piece
        .cut_line
        .fold
        .map(|f| f.map(|p| info.turn.apply(p) + to.at));
    let same = |p: DVec2| off_line(&line, p) <= SAME_LINE_MM;
    let on_fold = |p: DVec2| fold.is_some_and(|f| off_line(&f, p) <= 0.01);
    let own = |a: DVec2, b: DVec2| !(same(a) && same(b) || on_fold(a) && on_fold(b));
    size_dash(c, k);
    c.width_mm(CUT_MM);
    c.polyline(&turned(&piece.cut_line.points, info.turn), to.at, own);
    c.dash_mm(None);
    // Thin, as the lines they are the ends of: they are a hair apart.
    c.width_mm(SEAM_LINE_MM);
    c.butt_caps();
    for mark in piece.notches {
        draw_notch(c, mark, (to.at, info.turn), here);
    }
    c.round_caps();
    true
}
