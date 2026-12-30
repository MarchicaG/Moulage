//! The slits at the hem on the pattern (M8, "Tappa spacco"): what the cover says of them, where
//! the sewing of their seam starts, the step that finishes them, and "slit, 20 cm" beside the
//! open stretch.
//!
//! A slit is written with what a zip is ([`Zips`]: its edges, its circles, its length at every
//! size), in its own words. Its lower end is on the hem, its upper one is the circle. The words
//! of the seam it is in stay as they are, the zip of the same seam included, and one sentence
//! more says where to start ([`seam_words`]). Without slits nothing of this is written.
//!
//! Of a seam that is there twice only one side opens, and both are cut from one drawing: it
//! keeps the notches along the slit, and the piece and the cover say which side they are for.

use crate::lang::{self, Lang};
use std::ops::Range;

use mou_pattern::seams::SeamTable;
use mou_pattern::sheet::PrintPiece;

use super::canvas::{Canvas, PT_PER_MM};
use super::text::{self, Font};
use super::zip::{
    AtSize, AtSizes, Chosen, Zip, ZipPlace, at_sizes, at_these, by_sizes, for_sizes, joined_text,
    margin_text, of_your_size, seams_text,
};
use super::{COVER_WIDTH_MM, Flow, Nest};

/// The section of the slits on the cover. Nothing without any.
#[allow(clippy::too_many_arguments)]
pub(super) fn section(
    c: &mut Canvas,
    slits: &Chosen<'_>,
    seams: &SeamTable,
    names: &[String],
    (pieces, nest): (&[PrintPiece<'_>], Option<&Nest<'_>>),
    flow: &mut Flow,
    x: f64,
    lang: Lang,
) {
    let list = slits.list();
    if list.is_empty() {
        return;
    }
    let title = match lang {
        Lang::En => lang::pick(list.len(), "Slit", "Slits"),
        Lang::It => lang::pick(list.len(), "Spacco", "Spacchi"),
    };
    flow.title(c, x, title);
    let mut write = |font: Font, said: &str| {
        for part in text::wrap(font, 9.0, COVER_WIDTH_MM * PT_PER_MM, said) {
            flow.line(c, font, 9.0, x, &part);
        }
    };
    let piece = |k: usize, i: usize| match nest {
        Some(nest) => nest.layers.get(k)?.pieces.get(i),
        None => pieces.get(i),
    };
    for slit in &list {
        let at = slit.held().map(|(s, z)| {
            let on = s.seams();
            let seams = joined_text(&on, seams, names, lang);
            (s.size, place_text(z, &seams, on.len(), lang))
        });
        let said = by_sizes(at, lang);
        let (lengths, note) = (slit.lengths(lang), slits.shared_note(slit, lang));
        let other = other_side(&slit.zip, slit.notched(piece, None), lang);
        let said = match lang {
            Lang::En => format!(
                "{said} From the hem up, the seam stays open for {lengths}, up to the \
                 circle{note}.{other}"
            ),
            Lang::It => format!(
                "{said} Dall'orlo in su la cucitura resta aperta per {lengths}, fino al \
                 cerchietto{note}.{other}"
            ),
        };
        write(Font::Regular, &said);
        for said in warnings(slit, lang) {
            write(Font::Bold, &said);
        }
    }
    let along = match lang {
        Lang::En => lang::pick(list.len(), "Along the slit", "Along the slits"),
        Lang::It => lang::pick(list.len(), "Lungo lo spacco", "Lungo gli spacchi"),
    };
    if let Some(said) = margin_text(slits, along, lang) {
        write(Font::Regular, &said);
    }
    flow.gap(3.0);
}

/// Where a slit is; `count`: how many seams it is in.
fn place_text(slit: &Zip, seams: &str, count: usize, lang: Lang) -> String {
    match lang {
        Lang::En => {
            let which = lang::pick(count, "seam", "seams");
            let place = match slit.place {
                ZipPlace::CentreFront => "At the centre front, in",
                ZipPlace::CentreBack => "At the centre back, in",
                ZipPlace::Left => "Only on the wearer's left, in",
                ZipPlace::Right => "Only on the wearer's right, in",
                ZipPlace::Line => "In",
            };
            format!("{place} {which} {seams}.")
        }
        Lang::It => {
            let which = lang::pick(count, "nella cucitura", "nelle cuciture");
            let place = match slit.place {
                ZipPlace::CentreFront => "Al centro davanti, ",
                ZipPlace::CentreBack => "Al centro dietro, ",
                ZipPlace::Left => "Solo sul lato sinistro di chi indossa il capo, ",
                ZipPlace::Right => "Solo sul lato destro di chi indossa il capo, ",
                ZipPlace::Line => return format!("{} {seams}.", which.replacen('n', "N", 1)),
            };
            format!("{place}{which} {seams}.")
        }
    }
}

/// Of a side: the two are cut from one drawing, so the other has the margin of the slit too, and
/// the side that opens has the notches of the other, if there are any (`notched`).
fn other_side(slit: &Zip, notched: bool, lang: Lang) -> String {
    let Some([_, other]) = slit.place.side(lang) else {
        return String::new();
    };
    match lang {
        Lang::En => {
            let whose = if notched {
                " The notches along the slit are only for that side."
            } else {
                ""
            };
            format!(
                " On the {other} the same seam is sewn closed all the way: there the seam \
                 allowance is still wider, so sew on the line and trim it.{whose}"
            )
        }
        Lang::It => {
            let whose = if notched {
                " Le tacche lungo lo spacco servono solo l\u{EC}."
            } else {
                ""
            };
            format!(
                " A {other} la stessa cucitura si chiude tutta: l\u{EC} il margine resta \
                 pi\u{F9} largo, cuci sulla linea e rifilalo.{whose}"
            )
        }
    }
}

/// The sizes a slit is shorter at than it was asked, and those it has no room at.
fn warnings(slit: &AtSizes<'_>, lang: Lang) -> Vec<String> {
    let sizes = |pick: &dyn Fn(Option<&Zip>) -> bool| -> Vec<u32> {
        let picked = slit.sizes.iter().filter(|s| pick(s.zip()));
        picked.filter_map(|s| s.size).collect()
    };
    let mut out = Vec::new();
    if slit.held().any(|(_, z)| z.short) {
        let on = sizes(&|z| z.is_some_and(|z| z.short));
        let at = at_these(&on, lang);
        let asked = slit
            .held()
            .find_map(|(_, z)| z.asked_cm.filter(|_| z.short));
        let asked = asked.map_or_else(String::new, |cm| format!(" ({cm} cm)"));
        out.push(match lang {
            Lang::En => format!(
                "Warning: {at} the slit is shorter than the one you chose{asked}: there is no room \
                 further up."
            ),
            Lang::It => format!(
                "Attenzione: {at} lo spacco \u{E8} pi\u{F9} corto di quello scelto{asked}: \
                 pi\u{F9} su non c'\u{E8} posto."
            ),
        });
    }
    let without = sizes(&|z| z.is_none());
    if !without.is_empty() {
        let at = at_sizes(&without, lang);
        out.push(match lang {
            Lang::En => format!(
                "Warning: {at} there is no room for this slit. Print the size you need by itself."
            ),
            Lang::It => format!(
                "Attenzione: {at} questo spacco non ci sta. Stampa da sola la taglia che ti serve."
            ),
        });
    }
    out
}

/// `said` of a slit, with the sizes that have it on the seams `of` if not all do.
fn at_its_sizes(slit: &AtSizes<'_>, of: impl Fn(&u32) -> bool, said: String, lang: Lang) -> String {
    let has = |s: &&AtSize<'_>| s.seams().iter().any(&of);
    let mut on: Vec<u32> = slit
        .sizes
        .iter()
        .filter(has)
        .filter_map(|s| s.size)
        .collect();
    if slit.sizes.iter().all(|s| has(&s)) {
        return said;
    }
    on.sort_unstable();
    for_sizes(&on, &said, lang)
}

/// What the step that sews the seams `run` says after its own words, if a slit is in them: a
/// sentence with a space before it, or nothing.
pub(super) fn seam_words(slits: &Chosen<'_>, run: &Range<u32>, lang: Lang) -> String {
    let mut out = String::new();
    for slit in slits.list() {
        let of_run = |s: &u32| run.contains(s);
        let mut on: Vec<u32> = slit
            .sizes
            .iter()
            .flat_map(|s| s.seams())
            .filter(of_run)
            .collect();
        on.sort_unstable();
        on.dedup();
        if on.is_empty() {
            continue;
        }
        let side = slit.zip.place.side(lang).map(|[side, _]| side);
        // The seam, if the step sews others too.
        let which = (run.len() > 1).then(|| seams_text(&on, lang));
        let mine = of_your_size(slits.nested(), lang);
        let note = slits.shared_note(&slit, lang);
        let said = match lang {
            Lang::En => {
                // `super::pocket::round_step` looks for "on the left".
                let start = match (which, side) {
                    (Some(which), Some(side)) => format!("For {which} on the {side}, start"),
                    (Some(which), None) => format!("For {which}, start"),
                    (None, Some(side)) => format!("For the seam on the {side}, start"),
                    (None, None) => "Start".to_owned(),
                };
                format!(
                    "{start} at the circle of the slit{mine}{note}: below it, down to the hem, the \
                     seam stays open."
                )
            }
            Lang::It => {
                let start =
                    side.map_or_else(|| "Parti".to_owned(), |side| format!("A {side} parti"));
                let which = which.map_or_else(String::new, |which| format!(", in {which},"));
                let open = lang::pick(on.len(), "resta aperta", "restano aperte");
                format!(
                    "{start}{which} dal cerchietto dello spacco{mine}{note}: sotto, fino all'orlo, \
                     {open}."
                )
            }
        };
        out.push(' ');
        out.push_str(&at_its_sizes(&slit, of_run, said, lang));
    }
    out
}

/// The steps that finish the slits, before the hem.
pub(super) fn steps(slits: &Chosen<'_>, lang: Lang) -> Vec<String> {
    let list = slits.list();
    let step = |slit: &AtSizes<'_>| {
        let mut on: Vec<u32> = slit.sizes.iter().flat_map(|s| s.seams()).collect();
        on.sort_unstable();
        on.dedup();
        let side = slit.zip.place.side(lang).map(|[side, _]| side);
        let (which, note) = (seams_text(&on, lang), slits.shared_note(slit, lang));
        let said = match lang {
            Lang::En => {
                let side = side.map_or_else(String::new, |side| format!(", on the {side}"));
                format!(
                    "Finish the slit in {which}{side}. Along both edges, turn under 5 mm of the \
                     seam allowance. Fold the rest back to the wrong side, in line with the seam. Press \
                     and sew. At the top, sew across the seam allowances to secure them, level \
                     with the circle{note}."
                )
            }
            Lang::It => {
                let side = side.map_or_else(String::new, |side| format!(", a {side}"));
                format!(
                    "Rifinisci lo spacco in {which}{side}: lungo i due bordi volta sotto 5 mm del \
                     margine, piega il resto sul rovescio in linea con la cucitura, stira e cuci; \
                     in cima ferma i margini con una cucitura di traverso, all'altezza del \
                     cerchietto{note}."
                )
            }
        };
        at_its_sizes(slit, |_| true, said, lang)
    };
    list.iter().map(step).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A slit through several seams is in all of them.
    #[test]
    fn the_seams_of_a_slit_are_counted() {
        let slit = |place| Zip {
            id: 1,
            place,
            cm: 20,
            short: false,
            asked_cm: None,
            upright: true,
            stops: [true; 2],
        };
        let said = |place, count| place_text(&slit(place), "A e B", count, Lang::It);
        assert_eq!(said(ZipPlace::Line, 2), "Nelle cuciture A e B.");
        assert_eq!(said(ZipPlace::Line, 1), "Nella cucitura A e B.");
        assert_eq!(
            said(ZipPlace::CentreBack, 2),
            "Al centro dietro, nelle cuciture A e B."
        );
    }
}
