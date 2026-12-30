//! How the borders without a hem are finished, in words on the cover (M8-T06): a strip cut on
//! the bias for a neckline or an armhole, a straight band for a waist. The strips are not
//! pieces of the pattern: here are the lengths and widths to cut, margins included.

use super::band::{of_some, waist_button_text};
use super::canvas::{Canvas, PT_PER_MM};
use super::text::{self, Font};
use super::zip::{and, by_sizes, for_sizes, groups};
use super::{COVER_WIDTH_MM, Flow, Laps, Nest, PrintMeta};
use crate::lang::{self, Lang};
use mou_pattern::fly::{FLY_SHIELD_MM, FLY_UNDER_MM};
use mou_pattern::strips::Strip;

/// Width of the strip on the bias, mm: 10 mm sewn on, 20 mm turned over the border, 10 mm
/// folded under.
const BIAS_MM: f64 = 40.0;
/// What joins the two ends of a strip, mm.
const JOIN_MM: f64 = 20.0;
/// Height of the finished waistband, its overlap at an opening and its margin, mm.
const BAND_MM: f64 = 40.0;
const OVERLAP_MM: f64 = 30.0;
const MARGIN_MM: f64 = 10.0;
/// The width to cut for it, folded in two.
const BAND_CUT_MM: f64 = 2.0 * (BAND_MM + MARGIN_MM);
/// The overlap where a fly opens the waist: it goes over the whole shield.
const FLY_OVERLAP_MM: f64 = FLY_UNDER_MM + FLY_SHIELD_MM;
/// Two armholes closer than this take two equal strips, mm.
const SAME_MM: f64 = 2.0;

/// A border to finish.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EdgingKind {
    Neckline,
    /// Over the head and one shoulder.
    OneShoulder,
    /// The top of a garment without shoulders.
    Top,
    Armhole,
    /// The waist of a skirt or trousers.
    Waist,
}

/// A border to finish and its girth, at one size.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Edging {
    pub kind: EdgingKind,
    /// Its girth, sewn, mm.
    pub mm: f64,
    /// An opening reaches it.
    pub open: bool,
    /// How far the laps of the buttoned centre where a waistband opens go past it, mm: the band
    /// goes as far at both ends. 0 without one.
    pub lap_mm: f64,
    /// The buttoned centres that end at a waist, `[piece, edge]` as in the seam table: that where
    /// the band opens, then one it goes over.
    pub laps: [Option<[u32; 2]>; 2],
}

/// The overlap of the waistband at an opening, `fly` if it is that of one, mm.
const fn overlap_mm(fly: bool) -> f64 {
    if fly { FLY_OVERLAP_MM } else { OVERLAP_MM }
}

/// The length to cut, mm; `fly` if the opening of a waist is that of a fly.
fn cut_mm(e: &Edging, fly: bool) -> f64 {
    match e.kind {
        EdgingKind::Waist if e.lap_mm > 0.0 => e.mm + 2.0 * (e.lap_mm + MARGIN_MM),
        EdgingKind::Waist => e.mm + if e.open { overlap_mm(fly) } else { 0.0 } + 2.0 * MARGIN_MM,
        _ => e.mm + JOIN_MM,
    }
}

/// The strips the section says to cut for the borders `edging` of a size, as long as it says, for
/// the fabric to buy; `fly` if the garment opens with one. None if a border is not measured, as there.
pub fn strips_to_cut(edging: &[Edging], fly: bool) -> impl Iterator<Item = Strip> + '_ {
    let said = if measured(edging) { edging } else { &[] };
    said.iter().enumerate().map(move |(i, e)| {
        // Two that are nearly equal are both said as long as the longer.
        let near = [i.checked_sub(1), Some(i + 1)].into_iter().flatten();
        let near = near.filter_map(|k| said.get(k));
        let pair = near.filter(|n| n.kind == e.kind && (n.mm - e.mm).abs() <= SAME_MM);
        let long = pair.map(|n| cut_mm(n, fly)).fold(cut_mm(e, fly), f64::max);
        let bias = e.kind != EdgingKind::Waist;
        Strip {
            long_mm: 10.0 * whole_cm(long),
            wide_mm: if bias { BIAS_MM } else { BAND_CUT_MM },
            bias,
        }
    })
}

fn measured(of: &[Edging]) -> bool {
    of.iter().all(|e| e.mm.is_finite() && e.mm > 0.0)
}

/// Whole centimetres, never less than what is needed.
fn whole_cm(mm: f64) -> f64 {
    ((mm - 0.5) / 10.0).ceil()
}

fn cm(mm: f64) -> String {
    format!("{} cm", whole_cm(mm))
}

/// "43 cm", or for each size "44 cm for size IT 46 and 43 cm for size IT 44" ("44 cm per la 46 e
/// 43 cm per la 44").
fn lengths(all: &[(Option<u32>, f64)], lang: Lang) -> String {
    let said: Vec<String> = all.iter().map(|(_, mm)| cm(*mm)).collect();
    if said.iter().all(|s| *s == said[0]) {
        return said.into_iter().next().unwrap_or_default();
    }
    let each: Vec<String> = said
        .iter()
        .zip(all)
        .map(|(cm, (size, _))| match (lang, size) {
            (_, None) => cm.clone(),
            (Lang::En, Some(size)) => format!("{cm} for size IT {size}"),
            (Lang::It, Some(size)) => format!("{cm} per la {size}"),
        })
        .collect();
    and(&each, lang)
}

/// A sentence for each border; `sizes` has the borders of each size, from the largest. The sizes
/// with the same borders to finish have their sentences together.
fn sentences(sizes: &[(Option<u32>, &[Edging])], fly: bool, lang: Lang) -> Vec<String> {
    let kinds = |of: &[Edging]| of.iter().map(|e| e.kind).collect::<Vec<_>>();
    let mut alike: Vec<Vec<(Option<u32>, &[Edging])>> = Vec::new();
    for &size in sizes {
        match alike.iter_mut().find(|g| kinds(g[0].1) == kinds(size.1)) {
            Some(group) => group.push(size),
            None => alike.push(vec![size]),
        }
    }
    if let [all] = alike.as_slice() {
        return of_alike(all, fly, lang);
    }
    let said = alike.iter().flat_map(|group| {
        let mut on: Vec<u32> = group.iter().filter_map(|(size, _)| *size).collect();
        on.sort_unstable();
        let own = of_alike(group, fly, lang).into_iter();
        own.map(move |said| for_sizes(&on, &said, lang))
    });
    said.collect()
}

/// [`sentences`] of sizes with the same borders. Nothing if one is not measured.
fn of_alike(sizes: &[(Option<u32>, &[Edging])], fly: bool, lang: Lang) -> Vec<String> {
    let Some(&(_, first)) = sizes.first() else {
        return Vec::new();
    };
    if !sizes.iter().all(|(_, of)| measured(of)) {
        return Vec::new();
    }
    // The strip after is as this one, at every size.
    let same_as_next = |i: usize| {
        first.get(i + 1).is_some_and(|n| n.kind == first[i].kind)
            && sizes
                .iter()
                .all(|(_, of)| (of[i].mm - of[i + 1].mm).abs() <= SAME_MM)
    };
    let mut out = Vec::new();
    let mut i = 0;
    while i < first.len() {
        let two = same_as_next(i);
        let all: Vec<_> = sizes
            .iter()
            .map(|&(size, of)| {
                let longest = if two && of[i + 1].mm > of[i].mm {
                    i + 1
                } else {
                    i
                };
                (size, cut_mm(&of[longest], fly))
            })
            .collect();
        let long = lengths(&all, lang);
        out.push(match first[i].kind {
            EdgingKind::Waist => {
                let of: Vec<_> = sizes.iter().map(|(size, of)| (*size, &of[i])).collect();
                waist_text(&of, &long, fly, lang)
            }
            kind => strip_text(kind, two, &long, lang),
        });
        i += if two { 2 } else { 1 };
    }
    out
}

/// "4 cm wide and 43 cm long", or with a length for each size "4 cm wide, length 44 cm for size IT
/// 46 and 43 cm for size IT 44".
fn wide_long(wide: &str, long: &str) -> String {
    if long.contains(" for size") {
        format!("{wide} wide, length {long}")
    } else {
        format!("{wide} wide and {long} long")
    }
}

/// The strip on the bias, `long`, for a border that is not a waist, or the `two` of a pair.
fn strip_text(kind: EdgingKind, two: bool, long: &str, lang: Lang) -> String {
    let name = match (lang, kind) {
        (Lang::En, EdgingKind::Neckline) => "Neckline",
        (Lang::En, EdgingKind::OneShoulder | EdgingKind::Top) => "Top edge",
        (Lang::En, EdgingKind::Armhole) => lang::pick(1 + usize::from(two), "Armhole", "Armholes"),
        (Lang::En, EdgingKind::Waist) => "Waist",
        (Lang::It, EdgingKind::Neckline) => "Scollo",
        (Lang::It, EdgingKind::OneShoulder | EdgingKind::Top) => "Bordo in alto",
        (Lang::It, EdgingKind::Armhole) => "Giro manica",
        (Lang::It, EdgingKind::Waist) => "Vita",
    };
    let wide = cm(BIAS_MM);
    match (lang, two) {
        (Lang::En, true) => {
            let size = wide_long(&wide, long);
            format!("{name}: two strips cut on the bias, each {size}.")
        }
        (Lang::En, false) => {
            format!(
                "{name}: one strip cut on the bias, {}.",
                wide_long(&wide, long)
            )
        }
        (Lang::It, true) => {
            format!("{name}: due strisce in sbieco larghe {wide} e lunghe {long}.")
        }
        (Lang::It, false) => {
            format!("{name}: una striscia in sbieco larga {wide} e lunga {long}.")
        }
    }
}

/// What the length to cut for the waistband of `e` has in it.
fn waist_holds(e: &Edging, fly: bool, lang: Lang) -> String {
    let over = |mm| lang::cm(mm, lang);
    match lang {
        Lang::En if e.lap_mm > 0.0 => {
            let lap = over(e.lap_mm);
            format!("{lap} of overlap at each end and the seam allowances")
        }
        Lang::En if e.open => {
            format!(
                "{} of overlap and the seam allowances",
                over(overlap_mm(fly))
            )
        }
        Lang::En => "the seam allowances".to_owned(),
        Lang::It if e.lap_mm > 0.0 => {
            let lap = over(e.lap_mm);
            format!("compresi {lap} di sormonta a ogni estremit\u{E0} e i margini")
        }
        Lang::It if e.open => {
            format!(
                "compresi la sormonta di {} e i margini",
                over(overlap_mm(fly))
            )
        }
        Lang::It => "compresi i margini".to_owned(),
    }
}

/// The straight band, `long`, for the waist `of` each size.
fn waist_text(of: &[(Option<u32>, &Edging)], long: &str, fly: bool, lang: Lang) -> String {
    let each = || {
        of.iter()
            .map(|(size, e)| (*size, waist_holds(e, fly, lang)))
    };
    let alike = groups(each()).len() == 1;
    let holds = by_sizes(each().take(1), lang);
    // A zip can get to the waist at some sizes only.
    let apart = by_sizes(
        each().map(|(size, said)| match lang {
            Lang::En => (size, format!("This includes {said}.")),
            Lang::It => (size, format!("Sono {said}.")),
        }),
        lang,
    );
    let laps = of.iter().any(|(_, e)| e.lap_mm > 0.0);
    // What closes a fly is said with it.
    let buy = !fly && of.iter().any(|(_, e)| e.open && e.lap_mm <= 0.0);
    let (high, wide) = (cm(BAND_MM), cm(BAND_CUT_MM));
    match lang {
        Lang::En => {
            let (inside, mut after) = if alike {
                (format!(", including {holds}"), String::new())
            } else {
                (String::new(), format!(" {apart}"))
            };
            if buy {
                after.push(' ');
                after.push_str(&waist_button_text(lang));
            }
            if laps {
                after += " The waistband reaches the edge of the overlap on both sides: you need \
                          one more button, the same as the ones on the garment.";
            }
            format!(
                "Waist: a waistband {high} wide. Cut a straight strip {}{inside}.{after}",
                wide_long(&wide, long)
            )
        }
        Lang::It => {
            let (inside, mut after) = if alike {
                (format!(", {holds}"), String::new())
            } else {
                (String::new(), format!(" {apart}"))
            };
            if buy {
                after.push(' ');
                after.push_str(&waist_button_text(lang));
            }
            if laps {
                after += " Arriva fino al bordo della sormonta da tutte e due le parti: ti serve \
                          un altro bottone, uguale a quelli del capo.";
            }
            format!(
                "Vita: un cinturino alto {high}. Taglia una striscia dritta larga {wide} e lunga \
                 {long}{inside}.{after}"
            )
        }
    }
}

/// The borders of every size, from the largest (no size: the one of the print).
fn of_sizes<'a>(meta: &PrintMeta<'a>, nest: Option<&Nest<'a>>) -> Vec<(Option<u32>, &'a [Edging])> {
    match nest {
        Some(nest) => {
            let sizes = nest.sizes.iter().map(|&s| Some(s));
            sizes.zip(nest.edging.iter().copied()).collect()
        }
        None => vec![(None, meta.edging)],
    }
}

/// Whether the garment opens with a fly: with the same pieces at every size.
pub(super) fn has_fly(meta: &PrintMeta<'_>) -> bool {
    meta.flies.flies.iter().any(|f| f.refused.is_none())
}

/// The steps that sew the strips of the section on, for whoever does it for the first time: at
/// each size its own. Without them the order of sewing would end with raw borders.
pub(super) fn steps(meta: &PrintMeta<'_>, nest: Option<&Nest<'_>>) -> Vec<String> {
    let sizes = of_sizes(meta, nest);
    let lang = meta.lang;
    let of = |said: &dyn Fn(&[Edging]) -> Option<String>| {
        of_some(sizes.iter().map(|(size, of)| (*size, said(of))), lang)
    };
    let mut out = Vec::new();
    let faced = match nest {
        Some(nest) => nest.laps.iter().any(|of| **of != Laps::NONE),
        None => *meta.laps != Laps::NONE,
    };
    out.extend(of(&|of| {
        let step = bias_step(of, lang)?;
        // The facing of the buttons goes over the ends of the neckline.
        let stop = match lang {
            Lang::En => " Where the button facing already covers the edge, stop and cut off the rest.",
            Lang::It => {
                " Dove il bordo \u{E8} gi\u{E0} coperto dalla paramontura dei bottoni fermati, e taglia \
                 il resto."
            }
        };
        Some(if faced { step + stop } else { step })
    }));
    out.extend(of(&|of| {
        let waist = of.iter().find(|e| e.kind == EdgingKind::Waist)?;
        Some(waist_step(waist, has_fly(meta), lang))
    }));
    out
}

/// The step of the strips on the bias of the borders `of` a size; `None` without any.
fn bias_step(of: &[Edging], lang: Lang) -> Option<String> {
    let count = |kinds: &[EdgingKind]| of.iter().filter(|e| kinds.contains(&e.kind)).count();
    let arms = count(&[EdgingKind::Armhole]);
    let mut on: Vec<&str> = Vec::new();
    if count(&[EdgingKind::Neckline]) > 0 {
        on.push(match lang {
            Lang::En => "the neckline",
            Lang::It => "lo scollo",
        });
    }
    if count(&[EdgingKind::Top, EdgingKind::OneShoulder]) > 0 {
        on.push(match lang {
            Lang::En => "the top edge",
            Lang::It => "il bordo in alto",
        });
    }
    if arms > 0 {
        on.push(match lang {
            Lang::En => lang::pick(arms, "the armhole", "the armholes"),
            Lang::It => lang::pick(arms, "il giro manica", "i giri manica"),
        });
    }
    if on.is_empty() {
        return None;
    }
    let bias = of.iter().filter(|e| e.kind != EdgingKind::Waist);
    let (all, many) = (lang::list(&on, lang), bias.clone().count() > 1);
    let (open, ring) = (bias.clone().any(|e| e.open), bias.clone().any(|e| !e.open));
    Some(match lang {
        Lang::En => {
            let strips = lang::pick(1 + usize::from(many), "bias strip", "bias strips");
            let ends = match (ring, open) {
                (true, false) => {
                    "Join the two short ends of the strip into a ring, right sides together, 1 cm \
                     from the edge."
                }
                (false, _) => "Fold the two short ends of the strip 1 cm to the wrong side.",
                (true, true) => {
                    "Where the edge goes all the way round, join the two short ends of the strip into \
                     a ring, right sides together, 1 cm from the edge; where it ends at an opening, \
                     fold them 1 cm to the wrong side."
                }
            };
            format!(
                "Finish {all} with the {strips}. {ends} Lay the strip on the edge, right sides \
                 together, cut edge on cut edge, and sew along the dashed line of the garment. Trim \
                 the seam allowances to 5 mm. Turn the whole strip to the inside of the garment, fold \
                 its free edge 1 cm under, press and sew it down along that fold."
            )
        }
        Lang::It => {
            let strips = lang::pick(
                1 + usize::from(many),
                "la striscia in sbieco",
                "le strisce in sbieco",
            );
            let ends = match (ring, open) {
                (true, false) => {
                    "Unisci ad anello i due lati corti della striscia, dritto contro dritto, a 1 cm \
                     dal bordo."
                }
                (false, _) => "Piega verso il rovescio 1 cm ai due capi della striscia.",
                (true, true) => {
                    "Dove il bordo fa tutto il giro, unisci ad anello i due lati corti della \
                     striscia, dritto contro dritto, a 1 cm dal bordo; dove finisce a un'apertura, \
                     piegali di 1 cm verso il rovescio."
                }
            };
            format!(
                "Rifinisci {all} con {strips}. {ends} Appoggia la striscia sul bordo, dritto contro \
                 dritto, bordo tagliato su bordo tagliato, e cuci sulla linea tratteggiata del capo. \
                 Rifila i margini a 5 mm. Gira tutta la striscia all'interno del capo, piega sotto 1 cm \
                 del suo bordo libero, stira e cucila lungo quella piega."
            )
        }
    })
}

/// The step of the straight strip of the waist `e`.
#[allow(clippy::too_many_lines)]
fn waist_step(e: &Edging, fly: bool, lang: Lang) -> String {
    let margin = lang::cm(MARGIN_MM, lang);
    let past = lang::cm(overlap_mm(fly) + MARGIN_MM, lang);
    let (laps, open) = (e.lap_mm > 0.0, e.open || e.lap_mm > 0.0);
    let fly = fly && open && !laps;
    match lang {
        Lang::En => {
            let ring = if open {
                String::new()
            } else {
                format!(
                    " Join its two short ends into a ring, right sides together, {margin} from the edge."
                )
            };
            let ends = if laps {
                format!(" At each end {margin} of the strip sticks out past the garment.")
            } else if fly {
                format!(
                    " On the right front {margin} of the strip sticks out. On the left front {past} \
                     stick out: that is the overlap, sew it to the fly guard."
                )
            } else if open {
                format!(
                    " At one side of the opening {margin} of the strip sticks out, at the other side \
                     {past}: that is the overlap, which goes underneath."
                )
            } else {
                String::new()
            };
            let fold = if laps {
                " Fold the strip in half lengthwise, right sides together, sew its two short ends \
                 {margin} from the edge and turn it right side out."
            } else if open {
                " Fold the strip in half lengthwise, right sides together. Sew its two short ends, \
                 {margin} from the edge, and the edge of the overlap as far as the garment. Turn it \
                 right side out."
            } else {
                " Fold the strip in half lengthwise, over the seam."
            };
            let close = if laps {
                " Make its buttonhole and sew on its button with the others."
            } else if fly {
                " Sew on the hook and eye."
            } else if open {
                " Sew a button on the overlap and make the buttonhole, 18 mm long, at the other end, \
                 or sew on a hook and eye."
            } else {
                ""
            };
            let fold = fold.replace("{margin}", &margin);
            format!(
                "Sew on the strip of the waistband.{ring} Fold {margin} to the wrong side along one \
                 long edge and press. Lay the other long edge on the waist, right sides together, cut \
                 edge on cut edge, and sew along the dashed line of the garment.{ends} Press the seam \
                 allowances towards the strip.{fold} On the inside, lay the pressed edge over the \
                 seam and sew it down.{close}"
            )
        }
        Lang::It => {
            let ring = if open {
                String::new()
            } else {
                format!(
                    " Unisci ad anello i suoi due lati corti, dritto contro dritto, a {margin} dal \
                     bordo."
                )
            };
            let ends = if laps {
                format!(" A ogni capo {margin} della striscia sporge oltre il capo.")
            } else if fly {
                format!(
                    " Sul davanti destro sporge {margin} di striscia. Sul sinistro ne sporgono {past}: \
                     \u{E8} la sormonta, cucila alla controfinta."
                )
            } else if open {
                format!(
                    " Da una parte dell'apertura sporge {margin} di striscia, dall'altra {past}: \
                     \u{E8} la sormonta, che va sotto."
                )
            } else {
                String::new()
            };
            let fold = if laps {
                " Piega la striscia in due per il lungo, dritto contro dritto, cuci i due lati corti \
                 a {margin} dal bordo e rivoltala sul dritto."
            } else if open {
                " Piega la striscia in due per il lungo, dritto contro dritto. Cuci i due lati corti, \
                 a {margin} dal bordo, e il bordo della sormonta fino al capo. Rivoltala sul dritto."
            } else {
                " Piega la striscia in due per il lungo, sopra la cucitura."
            };
            let close = if laps {
                " Fai la sua asola e cuci il suo bottone insieme agli altri."
            } else if fly {
                " Cuci il gancetto."
            } else if open {
                " Cuci un bottone sulla sormonta e fai l'asola, lunga 18 mm, sull'altra estremit\u{E0}, \
                 oppure metti un gancio."
            } else {
                ""
            };
            let fold = fold.replace("{margin}", &margin);
            format!(
                "Cuci la striscia del cinturino.{ring} Piega verso il rovescio {margin} lungo un lato \
                 lungo, e stira. Appoggia l'altro lato lungo sulla vita, dritto contro dritto, bordo \
                 tagliato su bordo tagliato, e cuci sulla linea tratteggiata del capo.{ends} Stira i \
                 margini verso la striscia.{fold} All'interno appoggia il bordo stirato sulla \
                 cucitura e cucilo.{close}"
            )
        }
    }
}

/// Where the strips are cut, as the fabric to buy counts them ([`mou_pattern::strips`]): `many`, or
/// one; `straight` and `bias` if one is so.
fn cutting_text(many: bool, [straight, bias]: [bool; 2], lang: Lang) -> String {
    let n = 1 + usize::from(many);
    let mut out = match lang {
        Lang::En => {
            let (what, them) = lang::pick(n, ("this strip", "it"), ("these strips", "them"));
            format!(
                "Cut {what} after the pattern pieces: open the fabric out flat and use what is left \
                 over, beside the pieces and below them. The fabric to buy already counts {them}."
            )
        }
        Lang::It => {
            let (what, counted) = lang::pick(
                n,
                ("questa striscia", "\u{E8} gi\u{E0} contata"),
                ("queste strisce", "sono gi\u{E0} contate"),
            );
            format!(
                "Taglia {what} dopo i pezzi del cartamodello: apri la tela e usa quella che avanza, \
                 accanto ai pezzi e sotto. Nella tela da comprare {counted}."
            )
        }
    };
    if straight {
        out += match lang {
            Lang::En => " A straight strip can lie along the fabric or across it.",
            Lang::It => " Una striscia dritta pu\u{F2} andare per il lungo o di traverso.",
        };
    }
    if bias {
        out += match lang {
            Lang::En => {
                " If a strip on the bias does not fit in one length, cut it in two or three parts: \
                 add 2 cm to its length for each join, and sew the short ends of the parts together, \
                 right sides together, 1 cm from the edge."
            }
            Lang::It => {
                " Se una striscia in sbieco non ci sta intera, tagliala in due o tre parti: aggiungi 2 \
                 cm alla lunghezza per ogni giunta, e unisci i lati corti delle parti, dritto contro \
                 dritto, a 1 cm dal bordo."
            }
        };
    }
    out
}

/// The section "How to finish the edges" of the cover; nothing without borders to finish.
pub(super) fn section(
    c: &mut Canvas,
    meta: &PrintMeta<'_>,
    nest: Option<&Nest<'_>>,
    flow: &mut Flow,
    x: f64,
) {
    let sizes = of_sizes(meta, nest);
    let mut said = sentences(&sizes, has_fly(meta), meta.lang);
    if said.is_empty() {
        return;
    }
    let mut kinds = sizes.iter().flat_map(|(_, of)| of.iter().map(|e| e.kind));
    let bias = kinds.clone().any(|kind| kind != EdgingKind::Waist);
    let straight = kinds.any(|kind| kind == EdgingKind::Waist);
    if bias {
        let what = match meta.lang {
            Lang::En => {
                "Cut on the bias means at 45 degrees to the grainline: that way the strip follows the \
                 curve."
            }
            Lang::It => {
                "In sbieco vuol dire a 45 gradi rispetto al drittofilo: cos\u{EC} la striscia segue la \
                 curva."
            }
        };
        said.push(what.to_owned());
    }
    let many = sizes.iter().any(|(_, of)| of.len() > 1);
    said.push(cutting_text(many, [straight, bias], meta.lang));
    let title = match meta.lang {
        Lang::En => "How to finish the edges",
        Lang::It => "Come finire i bordi",
    };
    flow.title(c, x, title);
    for s in &said {
        for part in text::wrap(Font::Regular, 9.0, COVER_WIDTH_MM * PT_PER_MM, s) {
            flow.line(c, Font::Regular, 9.0, x, &part);
        }
    }
    flow.gap(3.0);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn edging(kind: EdgingKind, mm: f64, open: bool) -> Edging {
        Edging {
            kind,
            mm,
            open,
            lap_mm: 0.0,
            laps: [None; 2],
        }
    }

    #[test]
    fn a_waistband_goes_to_the_edge_of_the_laps() {
        for (lap_mm, long) in [(15.0, "77 cm, compresi 1,5"), (30.0, "80 cm, compresi 3")] {
            let own = edging(EdgingKind::Waist, 720.0, true);
            let said = sentences(&[(None, &[Edging { lap_mm, ..own }])], false, Lang::It).remove(0);
            let long = format!("lunga {long} cm di sormonta a ogni estremit\u{E0} e i margini");
            assert!(said.contains(&long), "{said}");
        }
    }

    #[test]
    fn two_armholes_alike_are_one_sentence() {
        let arm = |mm| edging(EdgingKind::Armhole, mm, false);
        let of = [
            edging(EdgingKind::Neckline, 401.3, true),
            arm(405.0),
            arm(405.8),
        ];
        assert_eq!(
            sentences(&[(None, &of)], false, Lang::It),
            [
                "Scollo: una striscia in sbieco larga 4 cm e lunga 43 cm.",
                "Giro manica: due strisce in sbieco larghe 4 cm e lunghe 43 cm.",
            ]
        );
        let apart = [arm(405.0), arm(425.0)];
        assert_eq!(sentences(&[(None, &apart)], false, Lang::It).len(), 2);
    }

    #[test]
    fn a_waistband_has_its_overlap_only_with_an_opening() {
        let said = |open| {
            sentences(
                &[(None, &[edging(EdgingKind::Waist, 720.0, open)])],
                false,
                Lang::It,
            )
            .remove(0)
        };
        assert!(said(true).contains("larga 10 cm e lunga 77 cm, compresi la sormonta"));
        assert!(said(false).contains("lunga 74 cm, compresi i margini"));
    }

    #[test]
    fn sizes_that_open_differently_each_say_what_is_in_the_length() {
        let at = |mm, open| [edging(EdgingKind::Waist, mm, open)];
        let (a, b, c) = (at(1000.0, false), at(780.0, true), at(660.0, false));
        assert_eq!(
            sentences(
                &[(Some(54), &a), (Some(44), &b), (Some(38), &c)],
                false,
                Lang::It
            ),
            [
                "Vita: un cinturino alto 4 cm. Taglia una striscia dritta larga 10 cm e lunga \
                 102 cm per la 54, 83 cm per la 44 e 68 cm per la 38. Taglie 38 e 54: sono compresi i \
                 margini. Taglia 44: sono compresi la sormonta di 3 cm e i margini. Ti serve anche un \
                 bottone da 15 mm, oppure un gancio."
            ]
        );
    }

    #[test]
    fn english_says_what_is_in_each_length() {
        let at = |mm, open| [edging(EdgingKind::Waist, mm, open)];
        let (a, b) = (at(1000.0, false), at(780.0, true));
        assert_eq!(
            sentences(&[(Some(54), &a), (Some(44), &b)], false, Lang::En),
            [
                "Waist: a waistband 4 cm wide. Cut a straight strip 10 cm wide, length 102 cm \
                 for size IT 54 and 83 cm for size IT 44. Size IT 44: this includes 3 cm of overlap \
                 and the seam allowances. Size IT 54: this includes the seam allowances. You also \
                 need a button 15 mm across, or a hook and eye."
            ]
        );
        let own = edging(EdgingKind::Waist, 720.0, true);
        let said = sentences(
            &[(
                None,
                &[Edging {
                    lap_mm: 15.0,
                    ..own
                }],
            )],
            false,
            Lang::En,
        )
        .remove(0);
        assert!(
            said.contains(
                "10 cm wide and 77 cm long, including 1.5 cm of overlap at each end and the seam"
            ),
            "{said}"
        );
    }

    #[test]
    fn the_strip_of_a_fly_goes_over_its_shield_and_names_no_button() {
        let waist = edging(EdgingKind::Waist, 720.0, true);
        for (lang, shield) in [(Lang::En, "fly guard"), (Lang::It, "controfinta")] {
            let said = sentences(&[(None, &[waist])], true, lang).remove(0);
            assert!(said.contains("79 cm") && !said.contains("bott"), "{said}");
            let step = waist_step(&waist, true, lang);
            assert!(step.contains(shield) && step.contains("5.5 cm") == (lang == Lang::En));
            assert!(!waist_step(&waist, false, lang).contains(shield));
        }
    }

    #[test]
    fn the_sizes_each_have_their_length() {
        let at = |mm| [edging(EdgingKind::Neckline, mm, false)];
        let (a, b) = (at(410.0), at(400.0));
        assert_eq!(
            sentences(&[(Some(46), &a), (Some(44), &b)], false, Lang::It),
            [
                "Scollo: una striscia in sbieco larga 4 cm e lunga 43 cm per la 46 e 42 cm per la 44."
            ]
        );
        // One with a waistband there has nothing to finish: the other says it all the same.
        assert_eq!(
            sentences(&[(Some(46), &[]), (Some(44), &b)], false, Lang::It),
            ["Taglia 44: scollo: una striscia in sbieco larga 4 cm e lunga 42 cm."]
        );
    }
}
