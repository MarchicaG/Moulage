//! How the garment is put on, in one line under the title of the cover (M8-T06): the way in and
//! where it opens, or what does not pass and how much to open. A note: the print goes on.
//!
//! The words are those of the line over the table (`apps/web/src/ui/entryLogic.ts`). Nothing is
//! written if nothing is known.

use crate::lang::Lang;
use glam::DVec2;
use mou_pattern::seams::{SeamTable, letters};

use super::band::capital;
use super::canvas::{Align, Canvas, PT_PER_MM};
use super::text::{self, Font};
use super::zip::{Chosen, ZipPlace, and, at_sizes};
use super::{COVER_WIDTH_MM, Nest, Opening, PrintMeta};

/// Whether the wearer gets in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryVerdict {
    Yes,
    /// It passes, or nearly.
    Just,
    /// A knit: it depends on how much it stretches.
    Stretch,
    No,
}

/// How the garment is put on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryWay {
    Feet,
    Head,
    /// Open from border to border there.
    Undone(ZipPlace),
}

/// The tightest place of the way in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryPlace {
    Neckline,
    /// The border over the head and one shoulder.
    Top,
    Bust,
    Waist,
    Hips,
    Hem,
    Leg,
    Sleeve,
    Armhole,
}

/// How a garment is put on, at one size.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EntryNote {
    pub verdict: EntryVerdict,
    pub way: EntryWay,
    /// The tightest place, if something has to pass somewhere.
    pub at: Option<EntryPlace>,
    /// What goes through there, and the girth of the garment, mm.
    pub need_mm: f64,
    pub have_mm: f64,
    /// `need_mm` is that of the shoulders with the arms.
    pub shoulders: bool,
    /// It has an opening: `have_mm` is with it undone.
    pub opened: bool,
    /// With a "no", what to open; `None` if no opening is enough.
    pub remedy: Option<EntryRemedy>,
    /// The second seam to open, where one is not enough.
    pub also: Option<EntryRemedy>,
    /// With a "no" and no remedy, what to widen and by how much, whole centimetres; the most
    /// first.
    pub widen: [Option<(EntryPlace, u32)>; ENTRY_PLACES],
    /// How many more openings are enough once it is widened, 0 to 2.
    pub widen_zips: u8,
}

/// The places there are.
pub const ENTRY_PLACES: usize = 9;

/// The opening that lets the wearer in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EntryRemedy {
    pub place: ZipPlace,
    /// How much at least, whole centimetres.
    pub cm: u32,
    /// The seam it starts along: index into `SeamTable::seams`.
    pub seam: u32,
}

const LINE_PT: f64 = 10.0;

/// Whole centimetres, as on the table.
fn cm(mm: f64) -> String {
    format!("{} cm", (mm / 10.0).round())
}

/// Where an opening is, with a space before.
fn place(at: ZipPlace, lang: Lang) -> &'static str {
    match (lang, at) {
        (Lang::En, ZipPlace::CentreFront) => " at the centre front",
        (Lang::En, ZipPlace::CentreBack) => " at the centre back",
        (Lang::En, ZipPlace::Left) => " on the wearer's left",
        (Lang::En, ZipPlace::Right) => " on the wearer's right",
        (Lang::En, ZipPlace::Line) => " along a seam",
        (Lang::It, ZipPlace::CentreFront) => " al centro davanti",
        (Lang::It, ZipPlace::CentreBack) => " al centro dietro",
        (Lang::It, ZipPlace::Left) => " sul lato sinistro",
        (Lang::It, ZipPlace::Right) => " sul lato destro",
        (Lang::It, ZipPlace::Line) => " lungo una cucitura",
    }
}

fn way_text(way: EntryWay, lang: Lang) -> &'static str {
    match (lang, way) {
        (Lang::En, EntryWay::Feet) => "You step into it, feet first.",
        (Lang::En, EntryWay::Head) => "You put it on over your head.",
        (Lang::En, EntryWay::Undone(ZipPlace::CentreFront)) => "It opens completely at the front.",
        (Lang::En, EntryWay::Undone(ZipPlace::CentreBack)) => "It opens completely at the back.",
        (Lang::En, EntryWay::Undone(ZipPlace::Left)) => "It opens completely on the wearer's left.",
        (Lang::En, EntryWay::Undone(ZipPlace::Right)) => {
            "It opens completely on the wearer's right."
        }
        (Lang::En, EntryWay::Undone(ZipPlace::Line)) => "It opens completely along a seam.",
        (Lang::It, EntryWay::Feet) => "Si infila dai piedi.",
        (Lang::It, EntryWay::Head) => "Si infila dalla testa.",
        (Lang::It, EntryWay::Undone(ZipPlace::CentreFront)) => "Si apre tutto davanti.",
        (Lang::It, EntryWay::Undone(ZipPlace::CentreBack)) => "Si apre tutto dietro.",
        (Lang::It, EntryWay::Undone(ZipPlace::Left)) => "Si apre tutto a sinistra.",
        (Lang::It, EntryWay::Undone(ZipPlace::Right)) => "Si apre tutto a destra.",
        (Lang::It, EntryWay::Undone(ZipPlace::Line)) => "Si apre tutto lungo una cucitura.",
    }
}

const fn no_way_in(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "You cannot get into it",
        Lang::It => "Non ci si entra",
    }
}

/// What does not get through `at`.
fn stuck(note: &EntryNote, at: EntryPlace, lang: Lang) -> &'static str {
    use EntryPlace as P;
    let say = |en, it| match lang {
        Lang::En => en,
        Lang::It => it,
    };
    if note.shoulders {
        return say("The shoulders do not go through", "Non passano le spalle");
    }
    match (note.way, at) {
        (_, P::Sleeve | P::Armhole) => say("The hand does not go through", "Non passa la mano"),
        (_, P::Leg) => say("The foot does not go through", "Non passa il piede"),
        (EntryWay::Head, P::Neckline | P::Top) => {
            say("The head does not go through", "Non passa la testa")
        }
        (EntryWay::Head, P::Bust | P::Waist) => {
            say("It does not go past the bust", "Non passa dal seno")
        }
        (EntryWay::Feet, P::Waist | P::Hips | P::Hem) => {
            say("It does not go past the hips", "Non passa dai fianchi")
        }
        _ => no_way_in(lang),
    }
}

/// A place of the garment as the start of its measure.
fn measured(at: EntryPlace, lang: Lang) -> &'static str {
    match (lang, at) {
        (Lang::En, EntryPlace::Neckline) => "the neckline is",
        (Lang::En, EntryPlace::Top) => "the top edge is",
        (Lang::En, EntryPlace::Bust) => "at the bust the garment is",
        (Lang::En, EntryPlace::Waist) => "the waist is",
        (Lang::En, EntryPlace::Hips) => "at the hips the garment is",
        (Lang::En, EntryPlace::Hem) => "the hem is",
        (Lang::En, EntryPlace::Leg) => "the leg is",
        (Lang::En, EntryPlace::Sleeve) => "the sleeve is",
        (Lang::En, EntryPlace::Armhole) => "the armhole is",
        (Lang::It, EntryPlace::Neckline) => "lo scollo \u{E8}",
        (Lang::It, EntryPlace::Top) => "il bordo in alto \u{E8}",
        (Lang::It, EntryPlace::Bust) => "al seno il capo \u{E8}",
        (Lang::It, EntryPlace::Waist) => "la vita \u{E8}",
        (Lang::It, EntryPlace::Hips) => "ai fianchi il capo \u{E8}",
        (Lang::It, EntryPlace::Hem) => "l'orlo \u{E8}",
        (Lang::It, EntryPlace::Leg) => "la gamba \u{E8}",
        (Lang::It, EntryPlace::Sleeve) => "la manica \u{E8}",
        (Lang::It, EntryPlace::Armhole) => "il giro manica \u{E8}",
    }
}

fn measure_text(note: &EntryNote, at: EntryPlace, lang: Lang) -> String {
    let what = measured(at, lang);
    let (have, need) = (cm(note.have_mm), (note.need_mm / 10.0).round());
    let arms = note.shoulders && note.verdict != EntryVerdict::No;
    match (lang, arms) {
        (Lang::En, true) => {
            format!("{what} {have}, and the shoulders with the arms measure {need} cm.")
        }
        (Lang::En, false) => format!("{what} {have}, and {need} cm are needed."),
        (Lang::It, true) => {
            format!("{what} {have}, le spalle con le braccia ne misurano {need}.")
        }
        (Lang::It, false) => format!("{what} {have}, ne servono {need}."),
    }
}

/// It passes, or nearly: how, by the numbers as they are read. The words are those of `justText`
/// in the app.
fn just_text(note: &EntryNote, at: EntryPlace, lang: Lang) -> String {
    let what = measured(at, lang);
    let (have, need) = ((note.have_mm / 10.0).round(), (note.need_mm / 10.0).round());
    let how = match (lang, have >= need, note.shoulders) {
        (Lang::En, true, _) => "It goes on with little room to spare",
        (Lang::En, false, true) => "It goes on one arm at a time",
        (Lang::En, false, false) => "It is snug but it goes on, because the fabric gives",
        (Lang::It, true, _) => "Passa con poco spazio",
        (Lang::It, false, true) => "Passa un braccio alla volta",
        (Lang::It, false, false) => "È giusto ma si infila, perché il tessuto cede",
    };
    let measures = match (lang, note.shoulders) {
        (_, true) => measure_text(note, at, lang),
        (Lang::En, false) => {
            let undone = if note.opened {
                "with the opening undone, "
            } else {
                ""
            };
            format!("{undone}{what} {have} cm, for the {need} cm that go through it.")
        }
        (Lang::It, false) => {
            let undone = if note.opened { "da aperto, " } else { "" };
            format!("{undone}{what} {have} cm, per i {need} cm che ci passano.")
        }
    };
    format!("{how}: {measures}")
}

/// What to do with a "no".
fn remedy_text(
    zips: [Option<EntryRemedy>; 2],
    widen: &[Option<(EntryPlace, u32)>],
    widen_zips: u8,
    seams: &SeamTable,
    lang: Lang,
) -> String {
    let side = |r: EntryRemedy| match r.place {
        ZipPlace::Line => "",
        at => place(at, lang),
    };
    // An opening longer than its seam: without the rest nobody could make it.
    let goes_on = |r: EntryRemedy| {
        let of = seams.seams.iter().find(|s| s.label == r.seam);
        of.is_some_and(|s| f64::from(r.cm) * 10.0 > s.len_mm[0].max(s.len_mm[1]) + 5.0)
    };
    let seam = |r: EntryRemedy| match (lang, goes_on(r)) {
        (Lang::En, false) => format!("in seam {}", letters(r.seam)),
        (Lang::En, true) => {
            let letter = letters(r.seam);
            format!("from seam {letter} into the seam next to it")
        }
        (Lang::It, false) => format!("nella cucitura {}", letters(r.seam)),
        (Lang::It, true) => {
            let letter = letters(r.seam);
            format!("dalla cucitura {letter} a quella accanto")
        }
    };
    let one = |r: EntryRemedy| format!("{} cm{}, {}", r.cm, side(r), seam(r));
    match zips {
        // The side once: the line is written smaller if it is long.
        [Some(a), Some(b)] if a.place == b.place => {
            let (side, first, second) = (side(a), seam(a), seam(b));
            let (a, b) = (a.cm, b.cm);
            match lang {
                Lang::En => {
                    format!(" It needs two openings{side}: {a} cm {first} and {b} cm {second}.")
                }
                Lang::It => {
                    format!(" Servono due aperture{side}: {a} cm {first} e {b} cm {second}.")
                }
            }
        }
        [Some(a), Some(b)] => {
            let (a, b) = (one(a), one(b));
            match lang {
                Lang::En => format!(" It needs two openings: {a}, and {b}."),
                Lang::It => format!(" Servono due aperture: {a}, e {b}."),
            }
        }
        [Some(r), None] | [None, Some(r)] => {
            let one = one(r);
            match lang {
                Lang::En => format!(" It needs an opening of {one}."),
                Lang::It => format!(" Serve un'apertura di {one}."),
            }
        }
        [None, None] => {
            let all: Vec<String> = (widen.iter().flatten())
                .map(|(at, cm)| match lang {
                    Lang::En => format!("{} by {cm} cm", widen_text(*at, lang)),
                    Lang::It => format!("{} di {cm} cm", widen_text(*at, lang)),
                })
                .collect();
            if all.is_empty() {
                return match lang {
                    Lang::En => " An opening is not enough: it needs more width.".to_owned(),
                    Lang::It => " Un'apertura non basta: serve pi\u{F9} larghezza.".to_owned(),
                };
            }
            let all = and(&all, lang);
            match (lang, widen_zips) {
                (Lang::En, 0) => format!(" An opening is not enough: widen {all}."),
                (Lang::En, 1) => format!(" One opening is enough only if you widen {all}."),
                (Lang::En, _) => format!(" Two openings are enough only if you widen {all}."),
                (Lang::It, 0) => format!(" Un'apertura non basta: allarga {all}."),
                (Lang::It, 1) => format!(" Un'apertura basta solo se allarghi {all}."),
                (Lang::It, _) => format!(" Due aperture bastano solo se allarghi {all}."),
            }
        }
    }
}

fn widen_text(at: EntryPlace, lang: Lang) -> &'static str {
    match (lang, at) {
        (Lang::En, EntryPlace::Neckline) => "the neckline",
        (Lang::En, EntryPlace::Top) => "the top edge",
        (Lang::En, EntryPlace::Bust) => "the garment at the bust",
        (Lang::En, EntryPlace::Waist) => "the waist",
        (Lang::En, EntryPlace::Hips) => "the garment at the hips",
        (Lang::En, EntryPlace::Hem) => "the hem",
        (Lang::En, EntryPlace::Leg) => "the leg",
        (Lang::En, EntryPlace::Sleeve) => "the sleeve",
        (Lang::En, EntryPlace::Armhole) => "the armhole",
        (Lang::It, EntryPlace::Neckline) => "lo scollo",
        (Lang::It, EntryPlace::Top) => "il bordo in alto",
        (Lang::It, EntryPlace::Bust) => "il capo al seno",
        (Lang::It, EntryPlace::Waist) => "la vita",
        (Lang::It, EntryPlace::Hips) => "il capo ai fianchi",
        (Lang::It, EntryPlace::Hem) => "l'orlo",
        (Lang::It, EntryPlace::Leg) => "la gamba",
        (Lang::It, EntryPlace::Sleeve) => "la manica",
        (Lang::It, EntryPlace::Armhole) => "il giro manica",
    }
}

/// The opening the garment has, with its length at every size.
fn opening_text(chosen: &Chosen<'_>, openings: &[&[Opening]], lang: Lang) -> String {
    let (what, at, lengths): (_, _, Vec<u32>) = if chosen.is_empty() {
        let Some(first) = openings.iter().find_map(|o| o.first()) else {
            return String::new();
        };
        let at = if first.back {
            ZipPlace::CentreBack
        } else {
            ZipPlace::CentreFront
        };
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let lengths = openings
            .iter()
            .filter_map(|o| o.first())
            .map(|o| (o.total_mm / 10.0).round().max(1.0) as u32)
            .collect();
        let what = match lang {
            Lang::En => "Opening",
            Lang::It => "Apertura",
        };
        (what, at, lengths)
    } else {
        // Of more than one the section of the zips says each.
        let Some((at, lengths)) = chosen.only() else {
            return String::new();
        };
        let what = match lang {
            Lang::En => "Zip",
            Lang::It => "Cerniera",
        };
        (what, at, lengths)
    };
    match (lengths.iter().min(), lengths.iter().max()) {
        (Some(a), Some(b)) if a == b => format!(" {what}{}, {a} cm.", place(at, lang)),
        (Some(a), Some(b)) => match lang {
            Lang::En => format!(" {what}{}, from {a} to {b} cm.", place(at, lang)),
            Lang::It => format!(" {what}{}, da {a} a {b} cm.", place(at, lang)),
        },
        _ => String::new(),
    }
}

const fn stretch_text(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "It depends on how much the fabric stretches",
        Lang::It => "Dipende da quanto cede il tessuto",
    }
}

/// The line for the one size of a print, and whether it is a warning.
fn alone(note: &EntryNote, opening: &str, seams: &SeamTable, lang: Lang) -> (String, bool) {
    let measured = note.at.map(|at| measure_text(note, at, lang));
    match (note.verdict, note.at, measured) {
        (EntryVerdict::No, Some(at), Some(measured)) => {
            let remedy = remedy_text(
                [note.remedy, note.also],
                &note.widen,
                note.widen_zips,
                seams,
                lang,
            );
            (
                format!("{}: {measured}{remedy}", stuck(note, at, lang)),
                true,
            )
        }
        (EntryVerdict::Stretch, _, Some(measured)) => {
            (format!("{}: {measured}", stretch_text(lang)), false)
        }
        (EntryVerdict::Just, Some(at), _) => {
            let (way, just) = (way_text(note.way, lang), just_text(note, at, lang));
            (format!("{way} {just}{opening}"), false)
        }
        _ => (format!("{}{opening}", way_text(note.way, lang)), false),
    }
}

/// What to widen so that every size of `notes` passes.
fn widest<'a>(
    notes: impl Iterator<Item = (&'a EntryNote, u32)>,
) -> [Option<(EntryPlace, u32)>; ENTRY_PLACES] {
    let mut out: [Option<(EntryPlace, u32)>; ENTRY_PLACES] = [None; ENTRY_PLACES];
    for (at, cm) in notes.flat_map(|(n, _)| n.widen).flatten() {
        let same = out.iter().position(|w| w.is_some_and(|w| w.0 == at));
        if let Some(k) = same.or_else(|| out.iter().position(Option::is_none)) {
            out[k] = Some((at, out[k].map_or(cm, |w| w.1.max(cm))));
        }
    }
    out.sort_by_key(|w| std::cmp::Reverse(w.map_or(0, |w| w.1)));
    out
}

/// The line of a nested print; `None` if a size is not known and no other stops it.
fn nested(
    notes: &[Option<&EntryNote>],
    sizes: &[u32],
    opening: &str,
    seams: &SeamTable,
    lang: Lang,
) -> Option<(String, bool)> {
    let known = || {
        notes
            .iter()
            .zip(sizes)
            .filter_map(|(n, s)| Some((*n)?).zip(Some(*s)))
    };
    let at = |of: EntryVerdict| -> Vec<u32> {
        let mut all: Vec<u32> = known()
            .filter(|(n, _)| n.verdict == of)
            .map(|(_, s)| s)
            .collect();
        all.sort_unstable();
        all
    };
    let head = |all: &[u32]| capital(&at_sizes(all, lang));
    let no = at(EntryVerdict::No);
    let first = known().next()?.0;
    // Where one opening is not enough.
    let of_no = || known().filter(|(n, _)| n.verdict == EntryVerdict::No);
    let more = if of_no().any(|(n, _)| n.remedy.is_none()) {
        Some(match lang {
            Lang::En => "it needs more width",
            Lang::It => "serve pi\u{F9} larghezza",
        })
    } else if of_no().any(|(n, _)| n.also.is_some()) {
        Some(match lang {
            Lang::En => "it needs two openings",
            Lang::It => "servono due aperture",
        })
    } else {
        None
    };
    if no.len() == notes.len() {
        let same = known()
            .all(|(n, _)| (n.way, n.at, n.shoulders) == (first.way, first.at, first.shoulders));
        let what = match first.at.filter(|_| same) {
            Some(at) => stuck(first, at, lang),
            None => no_way_in(lang),
        };
        let on = |r: Option<EntryRemedy>| r.map(|r| (r.place, r.seam));
        let one =
            known().all(|(n, _)| (on(n.remedy), on(n.also)) == (on(first.remedy), on(first.also)));
        let longest = |of: fn(&EntryNote) -> Option<EntryRemedy>| {
            known().filter_map(|(n, _)| of(n)).max_by_key(|r| r.cm)
        };
        // Two sizes open in two places: each says its own, printed alone.
        let remedy = if one {
            let zips = known().map(|(n, _)| n.widen_zips).max().unwrap_or(0);
            let of = [longest(|n| n.remedy), longest(|n| n.also)];
            remedy_text(of, &widest(known()), zips, seams, lang)
        } else if let Some(more) = more {
            format!(" {}.", capital(more))
        } else {
            String::new()
        };
        let said = match lang {
            Lang::En => format!("{what} in any of these sizes.{remedy}"),
            Lang::It => format!("{what}, a nessuna di queste taglie.{remedy}"),
        };
        return Some((said, true));
    }
    if !no.is_empty() {
        let on = head(&no);
        let said = match lang {
            Lang::En => {
                let more = more.unwrap_or("it needs a longer opening");
                format!("{on} you cannot get into it: {more}.")
            }
            Lang::It => {
                let more = more.unwrap_or("serve un'apertura pi\u{F9} lunga");
                format!("{on} non ci si entra: {more}.")
            }
        };
        return Some((said, true));
    }
    if known().count() < notes.len() {
        return None;
    }
    if !at(EntryVerdict::Stretch).is_empty() {
        return Some((format!("{}.", stretch_text(lang)), false));
    }
    let way = if known().all(|(n, _)| n.way == first.way) {
        way_text(first.way, lang)
    } else {
        match lang {
            Lang::En => "You can put it on in every size.",
            Lang::It => "Si infila a ogni taglia.",
        }
    };
    let just = at(EntryVerdict::Just);
    let just = if just.is_empty() {
        String::new()
    } else {
        match lang {
            Lang::En => format!(
                " {} it goes on with little or no room to spare.",
                head(&just)
            ),
            Lang::It => format!(" {} passa con poco o niente spazio.", head(&just)),
        }
    };
    Some((format!("{way}{just}{opening}"), false))
}

/// Writes the line at `at`, smaller if it is longer than the cover is wide.
pub(super) fn line(
    c: &mut Canvas,
    meta: &PrintMeta<'_>,
    chosen: &Chosen<'_>,
    nest: Option<&Nest<'_>>,
    seams: &SeamTable,
    at: DVec2,
) {
    let said = match nest {
        Some(nest) => nested(
            nest.entries,
            nest.sizes,
            &opening_text(chosen, nest.openings, meta.lang),
            seams,
            meta.lang,
        ),
        None => meta.entry.map(|note| {
            alone(
                note,
                &opening_text(chosen, &[meta.openings], meta.lang),
                seams,
                meta.lang,
            )
        }),
    };
    let Some((mut said, warns)) = said else {
        return;
    };
    if warns {
        // The order of sewing below is that of the garment as it is.
        said.push_str(match meta.lang {
            Lang::En => " Change this in the app before you cut.",
            Lang::It => " Correggilo nell'app prima di tagliare.",
        });
    }
    let font = if warns { Font::Bold } else { Font::Regular };
    let wide = text::width(font, LINE_PT, &said) / PT_PER_MM;
    let size = LINE_PT * (COVER_WIDTH_MM / wide).min(1.0);
    c.text(font, size, at, Align::Left, 0.0, &said);
}

#[cfg(test)]
mod tests {
    use super::*;
    use mou_pattern::seams::{Seam, SeamKind, SeamSide};

    fn none() -> SeamTable {
        SeamTable::new()
    }

    fn note(verdict: EntryVerdict, way: EntryWay, at: EntryPlace) -> EntryNote {
        EntryNote {
            verdict,
            way,
            at: Some(at),
            need_mm: 962.0,
            have_mm: 704.0,
            shoulders: false,
            opened: false,
            remedy: None,
            also: None,
            widen: [None; ENTRY_PLACES],
            widen_zips: 0,
        }
    }

    #[test]
    fn one_size() {
        use EntryPlace as P;
        use EntryVerdict as V;
        let mut no = note(V::No, EntryWay::Feet, P::Waist);
        no.remedy = Some(EntryRemedy {
            place: ZipPlace::Left,
            cm: 19,
            seam: 2,
        });
        assert_eq!(
            alone(&no, " Mai detta.", &none(), Lang::It).0,
            "Non passa dai fianchi: la vita \u{E8} 70 cm, ne servono 96. Serve un'apertura di 19 \
             cm sul lato sinistro, nella cucitura C."
        );
        let sleeve = note(V::No, EntryWay::Head, P::Sleeve);
        assert!(
            alone(&sleeve, "", &none(), Lang::It)
                .0
                .starts_with("Non passa la mano: la manica")
        );
        assert!(
            alone(&sleeve, "", &none(), Lang::It)
                .0
                .ends_with("serve pi\u{F9} larghezza.")
        );
        let yes = note(V::Yes, EntryWay::Head, P::Hips);
        assert_eq!(
            alone(&yes, "", &none(), Lang::It).0,
            "Si infila dalla testa."
        );
        // Narrower than what goes through, or wider: "passa giusto: 93, ne servono 94" contradicted
        // itself.
        let mut just = note(V::Just, EntryWay::Feet, P::Waist);
        (just.have_mm, just.need_mm) = (930.0, 938.0);
        assert_eq!(
            alone(&just, "", &none(), Lang::It).0,
            "Si infila dai piedi. È giusto ma si infila, perché il tessuto cede: la vita \u{E8} \
             93 cm, per i 94 cm che ci passano."
        );
        assert_eq!(
            alone(&just, "", &none(), Lang::En).0,
            "You step into it, feet first. It is snug but it goes on, because the fabric \
             gives: the waist is 93 cm, for the 94 cm that go through it."
        );
        just.opened = true;
        let said = alone(&just, "", &none(), Lang::En).0;
        assert!(said.contains("gives: with the opening undone, the waist is 93 cm"));
        let said = alone(&just, "", &none(), Lang::It).0;
        assert!(said.contains("cede: da aperto, la vita"));
        (just.opened, just.have_mm) = (false, 942.0);
        assert_eq!(
            alone(&just, "", &none(), Lang::It).0,
            "Si infila dai piedi. Passa con poco spazio: la vita \u{E8} 94 cm, per i 94 cm \
             che ci passano."
        );
    }

    /// 19 cm do not fit in a seam of 12.
    #[test]
    fn an_opening_longer_than_its_seam_goes_on_into_the_next() {
        let mut no = note(EntryVerdict::No, EntryWay::Feet, EntryPlace::Waist);
        no.remedy = Some(EntryRemedy {
            place: ZipPlace::Line,
            cm: 19,
            seam: 0,
        });
        let side = SeamSide {
            piece: 0,
            edge: 0,
            reversed: false,
            twin: false,
        };
        let of = |mm: f64, lang| {
            let mut seams = none();
            seams.seams.push(Seam {
                label: 0,
                kind: SeamKind::Join,
                sides: [side; 2],
                len_mm: [mm; 2],
                arc: 0,
                curve: 0,
                fullness: [1.0; 2],
                run: 0,
            });
            alone(&no, "", &seams, lang).0
        };
        for (lang, short, long) in [
            (
                Lang::En,
                " of 19 cm, from seam A into the seam next to it.",
                "of 19 cm, in seam A.",
            ),
            (
                Lang::It,
                " di 19 cm, dalla cucitura A a quella accanto.",
                "di 19 cm, nella cucitura A.",
            ),
        ] {
            assert!(of(120.0, lang).ends_with(short), "{}", of(120.0, lang));
            assert!(of(300.0, lang).ends_with(long), "{}", of(300.0, lang));
        }
    }

    /// Where one opening is not enough: both, or what to widen.
    #[test]
    fn two_openings_or_more_width() {
        use EntryPlace as P;
        let mut no = note(EntryVerdict::No, EntryWay::Head, P::Waist);
        let zip = |cm, seam| {
            let place = ZipPlace::Left;
            Some(EntryRemedy { place, cm, seam })
        };
        (no.remedy, no.also) = (zip(9, 0), zip(14, 2));
        assert!(alone(&no, "", &none(), Lang::It).0.ends_with(
            " Servono due aperture sul lato sinistro: 9 cm nella cucitura A e 14 cm nella cucitura C."
        ));
        let longer = EntryNote {
            also: zip(17, 2),
            ..no
        };
        let of = |all: &[Option<&EntryNote>]| {
            nested(all, &[38, 40], "", &none(), Lang::It)
                .expect("a line")
                .0
        };
        assert!(of(&[Some(&no), Some(&longer)]).contains("e 17 cm"));
        let mut wide = note(EntryVerdict::No, EntryWay::Head, P::Waist);
        wide.widen[0] = Some((P::Waist, 22));
        wide.widen[1] = Some((P::Neckline, 15));
        let said = " allarga la vita di 22 cm e lo scollo di 15 cm.";
        assert!(alone(&wide, "", &none(), Lang::It).0.ends_with(said));
        wide.widen_zips = 2;
        assert!(alone(&wide, "", &none(), Lang::It).0.ends_with(
            " Due aperture bastano solo se allarghi la vita di 22 cm e lo scollo di 15 cm."
        ));
        let mut other = wide;
        other.widen[1] = Some((P::Neckline, 30));
        assert!(
            of(&[Some(&wide), Some(&other)])
                .ends_with("allarghi lo scollo di 30 cm e la vita di 22 cm.")
        );
        assert!(of(&[Some(&wide), Some(&no)]).ends_with(" Serve pi\u{F9} larghezza."));
        let yes = note(EntryVerdict::Yes, EntryWay::Head, P::Waist);
        assert_eq!(
            of(&[Some(&no), Some(&yes)]),
            "Alla taglia 38 non ci si entra: servono due aperture."
        );
    }

    #[test]
    fn several_sizes_in_english() {
        let yes = note(EntryVerdict::Yes, EntryWay::Head, EntryPlace::Waist);
        let mut no = note(EntryVerdict::No, EntryWay::Head, EntryPlace::Waist);
        no.remedy = Some(EntryRemedy {
            place: ZipPlace::Left,
            cm: 19,
            seam: 2,
        });
        let of = |all: &[Option<&EntryNote>]| {
            nested(all, &[46, 44, 42], "", &none(), Lang::En).map(|s| s.0)
        };
        assert_eq!(
            of(&[Some(&no), Some(&yes), Some(&no)]).as_deref(),
            Some("In sizes IT 42 and 46 you cannot get into it: it needs a longer opening.")
        );
        assert_eq!(
            of(&[Some(&no); 3]).as_deref(),
            Some(
                "It does not go past the bust in any of these sizes. It needs an opening of 19 cm \
                 on the wearer's left, in seam C."
            )
        );
        let mut just = note(EntryVerdict::Just, EntryWay::Head, EntryPlace::Hips);
        (just.need_mm, just.have_mm, just.shoulders) = (1016.0, 953.0, true);
        assert_eq!(
            alone(&just, "", &none(), Lang::En).0,
            "You put it on over your head. It goes on one arm at a time: at the hips the garment is \
             95 cm, and the shoulders with the arms measure 102 cm."
        );
    }

    /// Too narrow for the shoulders, which are named: the number is theirs.
    #[test]
    fn the_shoulders_are_named() {
        let mut just = note(EntryVerdict::Just, EntryWay::Head, EntryPlace::Hips);
        (just.need_mm, just.have_mm, just.shoulders) = (1016.0, 953.0, true);
        assert_eq!(
            alone(&just, "", &none(), Lang::It).0,
            "Si infila dalla testa. Passa un braccio alla volta: ai fianchi il capo \u{E8} 95 cm, \
             le spalle con le braccia ne misurano 102."
        );
        just.verdict = EntryVerdict::No;
        assert!(alone(&just, "", &none(), Lang::It).0.starts_with(
            "Non passano le spalle: ai fianchi il capo \u{E8} 95 cm, ne servono 102."
        ));
    }

    #[test]
    fn several_sizes() {
        use EntryPlace as P;
        use EntryVerdict as V;
        let yes = note(V::Yes, EntryWay::Head, P::Waist);
        let mut no = note(V::No, EntryWay::Head, P::Waist);
        no.remedy = Some(EntryRemedy {
            place: ZipPlace::Left,
            cm: 19,
            seam: 2,
        });
        let of = |all: &[Option<&EntryNote>]| {
            nested(all, &[46, 44, 42], "", &none(), Lang::It).map(|s| s.0)
        };
        assert_eq!(
            of(&[Some(&yes); 3]).as_deref(),
            Some("Si infila dalla testa.")
        );
        assert_eq!(of(&[Some(&yes), None, Some(&yes)]), None);
        assert_eq!(
            of(&[Some(&no), Some(&yes), Some(&no)]).as_deref(),
            Some("Alle taglie 42 e 46 non ci si entra: serve un'apertura pi\u{F9} lunga.")
        );
        let all = of(&[Some(&no); 3]).expect("a line");
        assert!(all.starts_with("Non passa dal seno, a nessuna di queste taglie."));
    }
}
