//! The cuffs in the PDF (M10): what they have beside a waistband, whose strip they are
//! ([`band`](super::band)).
//!
//! A cuff is a ring if the hand passes, else the end of the seam of the sleeve stays open above it
//! and it closes with a button. A sleeve on both sides of the body has two, one the mirror of the
//! other: the overlap goes under at the back edge of the opening on both arms. On the sleeve a circle
//! on each side of the seam says where the sewing stops.

use glam::DVec2;
use mou_pattern::seams::SeamTable;
use mou_pattern::sheet::{PrintPiece, Sheet};
use std::ops::Range;

use crate::lang::{self, Lang};

use super::band::{self, Band, BandMeets, Bands, at_sizes, lengths, of_some, whole_section};
use super::canvas::{Align, Canvas};
use super::facing::{self, Room, Side};
use super::lap;
use super::text::Font;
use super::zip::{by_sizes, draw_stops, sizes_text};
use super::{Flow, Nest, OPENING_RADIUS_MM, PieceInfo, PrintMeta, boxes_meet, letters, place};

/// The button of a cuff, and its buttonhole: how long, and from the end of the cuff, mm.
pub(super) const BUTTON_MM: f64 = 12.0;
const HOLE_MM: f64 = 15.0;
const HOLE_FROM_MM: f64 = 7.0;
/// The number of a size in its circle, pt, and how near two circles may be to have both.
const SIZE_PT: f64 = 6.0;
const APART_MM: f64 = 3.4;
/// The words of a circle, from its middle, mm.
const WORD_FROM_MM: f64 = OPENING_RADIUS_MM + 2.4;

/// The circles of the sizes on one side of the seam are within this, mm.
const SAME_SIDE_MM: f64 = 50.0;

type Sizes<'a> = [(Option<u32>, &'a Bands)];

impl Bands {
    /// The waistbands, without the cuffs and the casings of the elastics.
    pub(super) fn waists(&self) -> impl Iterator<Item = &Band> {
        let bands = self.bands.iter();
        bands.filter(|b| b.cuff.is_none() && !self.is_casing(b.id))
    }

    fn cuffs(&self) -> impl Iterator<Item = &Band> {
        self.bands.iter().filter(|b| b.cuff.is_some())
    }

    /// How many buttons its cuffs close with.
    pub(super) fn cuff_buttons(&self) -> usize {
        self.cuffs().filter(|b| open(b)).map(count).sum()
    }
}

fn open(band: &Band) -> bool {
    band.overlap_mm > 0.0
}

/// How many there are of it on the garment.
fn count(band: &Band) -> usize {
    if band.cuff.as_ref().is_some_and(|c| c.pair) {
        2
    } else {
        1
    }
}

// --- On the pieces -------------------------------------------------------------------------------

/// How many to cut of band `id`: a waistband once.
pub(super) fn copies(sizes: &Sizes<'_>, id: u32, lang: Lang) -> &'static str {
    let on: Vec<&Band> = at_sizes(sizes, id).map(|(_, b)| b).collect();
    if on.iter().all(|b| count(b) == 1) {
        return band::copies(lang);
    }
    match (lang, on.iter().any(|b| open(b))) {
        (Lang::En, true) => "Cut 1 pair (2 mirrored) + 2 in fusible interfacing",
        (Lang::En, false) => "Cut 2 + 2 in fusible interfacing",
        (Lang::It, true) => "Tagliare 2: uno in specchio + 2 in tela adesiva",
        (Lang::It, false) => "Tagliare 2 + 2 in tela adesiva",
    }
}

/// What is written beside a notch of `band`: the steps name the edge of the opening with it.
pub(super) fn meets_text(band: &Band, meets: BandMeets, lang: Lang) -> String {
    match (lang, meets) {
        (Lang::En, BandMeets::Opening) if band.cuff.is_some() => "edge of the opening".to_owned(),
        (Lang::It, BandMeets::Opening) if band.cuff.is_some() => "bordo dell'apertura".to_owned(),
        _ => band::meets_text(meets, lang),
    }
}

/// Where the buttonhole and the button of a cuff are along its finished length `len`, from its left
/// end, mm: the ends of the one, the middle of the other. The overlap may be at either end.
pub(super) fn fastening(band: &Band, len: f64) -> Option<([f64; 2], f64)> {
    band.cuff.as_ref().filter(|_| open(band))?;
    let hole = [HOLE_FROM_MM, HOLE_FROM_MM + HOLE_MM];
    let button = band.overlap_mm / 2.0;
    Some(if band.lap_mm > 0.0 {
        (hole.map(|s| len - s), button)
    } else {
        (hole, len - button)
    })
}

/// The circles of a sleeve, in the plane, and their words.
pub(super) struct Stops {
    circles: Vec<(DVec2, Option<u32>)>,
    words: facing::Marks,
}

/// Puts on the sleeves the circles where the sewing of their seam stops.
pub(super) fn dress(
    infos: &mut [PieceInfo],
    pieces: &[PrintPiece<'_>],
    sheet: &Sheet,
    meta: &PrintMeta<'_>,
    nest: Option<&Nest<'_>>,
) {
    let sizes = band::of_sizes(meta, nest);
    if sizes.iter().all(|(_, of)| of.cuffs().next().is_none()) {
        return;
    }
    for (i, info) in infos.iter_mut().enumerate() {
        let mut circles = Vec::new();
        let mut said: Vec<(DVec2, f64)> = Vec::new();
        for (k, &(size, of)) in sizes.iter().enumerate() {
            let at = match nest {
                Some(nest) => nest.places.get(k).and_then(|of| of.get(i)).map(|p| p.at),
                None => Some(info.at),
            };
            let Some(at) = at else { continue };
            for opening in of.cuffs().filter_map(|b| b.cuff.as_ref()?.opening.as_ref()) {
                let on = opening.marks.iter().filter(|m| m.piece as usize == i);
                for mark in on {
                    let p = info.turn.apply(mark.at) + at;
                    circles.push((p, size));
                    // In the words of the size the piece is drawn as.
                    if k == info.layer {
                        said.push((p, opening.mm));
                    }
                }
            }
        }
        if circles.is_empty() {
            continue;
        }
        let mut room = Room::new(&pieces[i], info, i, sheet, nest);
        for (p, _) in &circles {
            room.avoid(place::around(*p, OPENING_RADIUS_MM));
        }
        for (p, mm) in said {
            let long = lang::cm(mm, meta.lang);
            let words = match meta.lang {
                Lang::En => format!("cuff opening {long}"),
                Lang::It => format!("apertura del polsino {long}"),
            };
            let Some((line, along)) = nearest(pieces[i], info, p) else {
                continue;
            };
            let Some([.., into]) = line.at(along) else {
                continue;
            };
            // Past the circles of the other sizes, which are past their lines.
            let near = circles.iter().filter(|(q, _)| q.distance(p) < SAME_SIDE_MM);
            let deep = near.map(|(q, _)| (*q - p).dot(into)).fold(0.0, f64::max);
            room.say(&[words], &line, along, WORD_FROM_MM + deep, meta.lang);
        }
        let words = room.marks;
        info.cuff = Some(Stops { circles, words });
    }
}

/// The edge of the piece that `p` is on, and where along it.
fn nearest(print: PrintPiece<'_>, info: &PieceInfo, p: DVec2) -> Option<(Side, f64)> {
    let edges = 0..print.piece.edges.len();
    let near = edges.filter_map(|edge| {
        let line = print.piece.edge_points(edge);
        let mut before = 0.0;
        let mut best = (f64::INFINITY, 0.0);
        for w in line.windows(2) {
            let [a, b] = [w[0], w[1]].map(|q| info.turn.apply(q) + info.at);
            let long = a.distance(b);
            let t = (p - a).dot(b - a) / (long * long).max(1e-12);
            let t = t.clamp(0.0, 1.0);
            let far = p.distance(a.lerp(b, t));
            if far < best.0 {
                best = (far, before + long * t);
            }
            before += long;
        }
        best.0.is_finite().then_some((edge, best))
    });
    let (edge, (_, along)) = near.min_by(|(_, a), (_, b)| a.0.total_cmp(&b.0))?;
    Some((Side::new(print.piece, edge, info)?, along))
}

pub(super) fn draw(c: &mut Canvas, stops: Option<&Stops>, here: [DVec2; 2]) {
    let Some(stops) = stops else { return };
    draw_stops(c, stops.circles.iter().map(|(p, _)| *p), here);
    let mut done: Vec<DVec2> = Vec::new();
    for &(p, size) in &stops.circles {
        let Some(size) = size.filter(|_| done.iter().all(|d| d.distance(p) >= APART_MM)) else {
            continue;
        };
        done.push(p);
        if boxes_meet(place::around(p, OPENING_RADIUS_MM), here) {
            // A white ground, so that the seam line does not run through it.
            let ground = place::around(p, 1.5);
            c.fill_gray(1.0);
            c.rect(ground[0], ground[1], "f");
            c.fill_gray(0.0);
            c.text(
                Font::Bold,
                SIZE_PT,
                p,
                Align::Centre,
                0.0,
                &size.to_string(),
            );
        }
    }
    facing::draw(c, &stops.words, here);
}

// --- The cover -----------------------------------------------------------------------------------

/// How big band `band` is at every size, and how it closes.
fn size_text(sizes: &Sizes<'_>, band: &Band, lang: Lang) -> String {
    let long: Vec<_> = at_sizes(sizes, band.id)
        .map(|(size, b)| (size, b.ring_mm + b.overlap_mm))
        .collect();
    let (letter, high) = (letters(band.label), lang::cm(band.height_mm, lang));
    let long = lengths(&long, lang);
    match lang {
        Lang::En => format!(
            "Cuff {letter}: its finished width is {high} and its finished length is {long}. It is \
             sewn to the end of the sleeve, so the sleeve with its cuff is {high} longer than its \
             piece."
        ),
        Lang::It => format!(
            "Polsino {letter}: finito \u{E8} alto {high} e lungo {long}. Si cuce al fondo della \
             manica: con il polsino la manica \u{E8} {high} pi\u{F9} lunga del suo pezzo."
        ),
    }
}

/// Where the cuffs that lie across the fabric are cut; `waist`: a waistband does too; `open`: the
/// rest is all folded.
pub(super) const fn across_words(open: bool, waist: bool, lang: Lang) -> &'static str {
    match (lang, open, waist) {
        (Lang::En, true, false) => {
            " Cut the cuffs after the other pieces: open the fabric out flat and lay the cuffs \
             across it."
        }
        (Lang::En, true, true) => {
            " Cut the waistband and the cuffs after the other pieces: open the fabric out flat and \
             lay them across it."
        }
        (Lang::En, false, false) => " Lay the cuffs across the fabric.",
        (Lang::En, false, true) => " Lay the waistband and the cuffs across the fabric.",
        (Lang::It, true, false) => {
            " I polsini tagliali dopo gli altri pezzi, di traverso, nella tela aperta."
        }
        (Lang::It, true, true) => {
            " Il cinturino e i polsini tagliali dopo gli altri pezzi, di traverso, nella tela \
             aperta."
        }
        (Lang::It, false, false) => " I polsini tagliali di traverso.",
        (Lang::It, false, true) => " Il cinturino e i polsini tagliali di traverso.",
    }
}

/// How a cuff closes at a size.
fn closes_text(band: &Band, lang: Lang) -> String {
    let opening = band.cuff.as_ref().and_then(|c| c.opening.as_ref());
    let Some(opening) = opening.filter(|_| open(band)) else {
        return match lang {
            Lang::En => "Closed in a ring: the hand goes through it.",
            Lang::It => "Chiuso ad anello: la mano ci passa.",
        }
        .to_owned();
    };
    let (seam, long) = (letters(opening.seam), lang::cm(opening.mm, lang));
    let over = lang::cm(band.overlap_mm, lang);
    match lang {
        Lang::En => format!(
            "It closes with a button. For the hand to pass, seam {seam} of the sleeve stays open for \
             the last {long}, below the circles. Of the length of the cuff, {over} are overlap: they \
             go under the other end and take the button."
        ),
        Lang::It => format!(
            "Si chiude con un bottone. Perch\u{E9} la mano passi, la cucitura {seam} della manica \
             resta aperta negli ultimi {long}, sotto i cerchietti. Della lunghezza del polsino, \
             {over} sono di sormonta: passano sotto l'altra estremit\u{E0} e portano il bottone."
        ),
    }
}

/// The buttons of a cuff, to buy; `counted`: with those of the front.
fn buttons_text(band: &Band, counted: bool, lang: Lang) -> Option<String> {
    let n = count(band);
    open(band).then(|| match (lang, counted) {
        (Lang::En, true) => {
            let head = lang::pick(n, "Its button is", "The buttons of the two cuffs are");
            format!("{head} counted under \u{201C}Buttons\u{201D}.")
        }
        (Lang::En, false) => format!(
            "You need {n} {}, {BUTTON_MM} mm across.",
            lang::pick(n, "button", "buttons")
        ),
        (Lang::It, true) => {
            let head = lang::pick(
                n,
                "Il suo bottone \u{E8} contato",
                "I bottoni dei due polsini sono contati",
            );
            format!("{head} in \u{AB}Bottoni\u{BB}.")
        }
        (Lang::It, false) => format!(
            "{} {n} {} da {BUTTON_MM} mm.",
            lang::pick(n, "Ti serve", "Ti servono"),
            lang::pick(n, "bottone", "bottoni")
        ),
    })
}

const fn cut_text(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "Use the same pattern piece to cut the fusible interfacing too.",
        Lang::It => "Con lo stesso pezzo taglia anche la tela adesiva.",
    }
}

const fn nested_text(lang: Lang) -> &'static str {
    match lang {
        Lang::En => {
            "The long sides of the cuff are the same for every size: cut only one, up to the line \
             with the number of your size, and follow the notches with that number. A notch without \
             a number is for every size."
        }
        Lang::It => {
            "I lati lunghi del polsino sono uguali per tutte le taglie: tagliane uno solo, fino alla \
             riga che porta il numero della tua, e segui le tacche con quel numero. Una tacca senza \
             numero vale per tutte le taglie."
        }
    }
}

/// Why cuffs are missing, once each, with the sizes if it is at some only.
fn refusals(sizes: &Sizes<'_>, lang: Lang) -> Vec<String> {
    let mut said = Vec::new();
    let mut out = Vec::new();
    for &(_, why) in sizes.iter().flat_map(|(_, of)| &of.refused_cuffs) {
        if said.contains(&why) {
            continue;
        }
        said.push(why);
        let has = |of: &&(Option<u32>, &Bands)| of.1.refused_cuffs.iter().any(|(_, w)| *w == why);
        let mut on: Vec<u32> = sizes.iter().filter(has).filter_map(|(s, _)| *s).collect();
        on.sort_unstable();
        let some = on.len() < sizes.len() && !on.is_empty();
        let why = why.text(lang);
        out.push(match (lang, some) {
            (Lang::En, false) => format!("Warning: the cuff you asked for is missing. {why}"),
            (Lang::En, true) => {
                let at = sizes_text(&on, lang);
                format!("Warning: in {at} the cuff you asked for is missing. {why}")
            }
            (Lang::It, false) => format!("Attenzione: manca il polsino che avevi chiesto. {why}"),
            (Lang::It, true) => {
                let at = super::zip::at_sizes(&on, lang);
                format!("Attenzione: {at} manca il polsino che avevi chiesto. {why}")
            }
        });
    }
    out
}

/// The section of the cover on the cuffs; nothing without any. See [`band::section`].
pub(super) fn section(
    c: &mut Canvas,
    meta: &PrintMeta<'_>,
    nest: Option<&Nest<'_>>,
    flow: &mut Flow,
    x: f64,
    after_mm: f64,
) {
    let lang = meta.lang;
    let sizes = band::of_sizes(meta, nest);
    let layers: Vec<&Bands> = sizes.iter().map(|(_, of)| *of).collect();
    let mut said: Vec<String> = Vec::new();
    for cuff in band::every(&layers).cuffs() {
        let id = cuff.id;
        said.push(size_text(&sizes, cuff, lang));
        said.push(by_sizes(
            at_sizes(&sizes, id).map(|(size, b)| (size, closes_text(b, lang))),
            lang,
        ));
        let counted = lap::counts_cuffs(meta, nest);
        let buttons = at_sizes(&sizes, id).map(|(size, b)| (size, buttons_text(b, counted, lang)));
        let buttons = of_some(buttons, lang).map_or_else(String::new, |said| format!(" {said}"));
        said.push(cut_text(lang).to_owned() + &buttons);
        said.push(band::way_text(band::either_way(&sizes, id), lang).to_owned());
        if nest.is_some() {
            said.push(nested_text(lang).to_owned());
        }
    }
    let said = said.into_iter().map(|said| (Font::Regular, said));
    let missing = refusals(&sizes, lang).into_iter();
    let said: Vec<(Font, String)> = said.chain(missing.map(|said| (Font::Bold, said))).collect();
    let title = match lang {
        Lang::En => "Cuffs",
        Lang::It => "Polsini",
    };
    whole_section(c, title, &said, flow, x, after_mm);
}

// --- The steps -----------------------------------------------------------------------------------

/// What the step that sews the seams `run` says after its own words, if a cuff opens in them: a
/// sentence with a space before it, or nothing.
pub(super) fn seam_words(
    sizes: &Sizes<'_>,
    table: &SeamTable,
    run: &Range<u32>,
    lang: Lang,
) -> String {
    let label = |k: u32| table.seams.get(k as usize).map(|s| s.label);
    let of = |all: &Bands| {
        let mut on = all
            .cuffs()
            .filter_map(|b| b.cuff.as_ref()?.opening.as_ref());
        let on = on.find(|o| run.clone().any(|k| label(k) == Some(o.seam)))?;
        let long = lang::cm(on.mm, lang);
        // The seam, if the step sews others too.
        let which = (run.len() > 1).then(|| letters(on.seam));
        Some(match lang {
            Lang::En => {
                let which = which.map_or_else(String::new, |w| format!("In seam {w}, "));
                let sew = if which.is_empty() { "Sew" } else { "sew" };
                format!(
                    "{which}{sew} only as far as the circles of the cuff opening, {long} from the end \
                     of the sleeve: below them, the seam stays open."
                )
            }
            Lang::It => {
                let which = which.map_or_else(String::new, |w| format!("Nella cucitura {w} "));
                let sew = if which.is_empty() { "Cuci" } else { "cuci" };
                format!(
                    "{which}{sew} solo fino ai cerchietti dell'apertura del polsino, a {long} dal \
                     fondo della manica: sotto, resta aperta."
                )
            }
        })
    };
    let said = of_some(sizes.iter().map(|(size, all)| (*size, of(all))), lang);
    said.map_or_else(String::new, |said| format!(" {said}"))
}

/// The steps that sew the cuffs on, after those of the waistbands. `gathered`: an edge of a print
/// piece is gathered.
pub(super) fn steps(
    meta: &PrintMeta<'_>,
    nest: Option<&Nest<'_>>,
    names: &[String],
    gathered: impl Fn(u32, u32) -> bool,
) -> Vec<String> {
    let lang = meta.lang;
    let sizes = band::of_sizes(meta, nest);
    let layers: Vec<&Bands> = sizes.iter().map(|(_, of)| *of).collect();
    let mut out = Vec::new();
    for cuff in band::every(&layers).cuffs() {
        let id = cuff.id;
        let mut step = |said: &dyn Fn(&Band) -> Option<String>| {
            let of = |all: &Bands| all.cuffs().find(|b| b.id == id).and_then(said);
            out.extend(of_some(sizes.iter().map(|(s, all)| (*s, of(all))), lang));
        };
        let two = count(cuff) == 2;
        let gathered = cuff.edges.iter().any(|&(p, e)| gathered(p, e));
        step(&|_| Some(ready_step(two, lang).to_owned()));
        step(&|b| opening_step(b, lang));
        step(&|b| (!open(b)).then(|| ring_step(b, lang)));
        let front = |b: &Band| {
            let piece = b.cuff.as_ref()?.opening.as_ref()?.front?;
            names.get(piece as usize).map(String::as_str)
        };
        step(&|b| Some(sew_step(b, (two, gathered), front(b), lang)));
        step(&|b| Some(fold_step(open(b), lang).to_owned()));
        step(&|b| Some(cover_step(b, lang)));
        step(&|b| open(b).then(|| button_step(nest.is_some(), lang)));
    }
    out
}

fn opening_step(band: &Band, lang: Lang) -> Option<String> {
    let opening = band.cuff.as_ref()?.opening.as_ref()?;
    let seam = letters(opening.seam);
    Some(match lang {
        Lang::En => format!(
            "At the end of the sleeve, press the seam allowances of seam {seam} open, past the circles \
             too, and stitch them down round the opening, 7 mm from its edge."
        ),
        Lang::It => format!(
            "In fondo alla manica stira aperti i margini della cucitura {seam}, anche oltre i \
             cerchietti, e cucili tutto intorno all'apertura, a 7 mm dal suo bordo."
        ),
    })
}

const fn ready_step(two: bool, lang: Lang) -> &'static str {
    match (lang, two) {
        (Lang::En, true) => {
            "Prepare the cuffs: press the fusible interfacing onto the wrong side of each. Then fold \
             1 cm to the wrong side all along the edge without a letter, and press."
        }
        (Lang::En, false) => {
            "Prepare the cuff: press the fusible interfacing onto the wrong side. Then fold 1 cm to \
             the wrong side all along the edge without a letter, and press."
        }
        (Lang::It, true) => {
            "Prepara i polsini: stira la tela adesiva sul rovescio di ognuno. Poi piega verso il \
             rovescio 1 cm lungo tutto il bordo senza lettera, e stira."
        }
        (Lang::It, false) => {
            "Prepara il polsino: stira la tela adesiva sul rovescio. Poi piega verso il rovescio \
             1 cm lungo tutto il bordo senza lettera, e stira."
        }
    }
}

fn ring_step(band: &Band, lang: Lang) -> String {
    let first = band.parts.first().and_then(|p| p.notches.first());
    let seam = first.and_then(|n| match n.meets {
        BandMeets::Seam(label) => Some(letters(label)),
        _ => None,
    });
    match lang {
        Lang::En => {
            let at = seam.map_or_else(String::new, |s| format!(" That seam goes on seam {s}."));
            format!(
                "Close the cuff into a ring: place its two short ends right sides together and sew \
                 them to each other.{at}"
            )
        }
        Lang::It => {
            let at = seam.map_or_else(String::new, |s| {
                format!(": quella cucitura va sulla cucitura {s}")
            });
            format!(
                "Chiudi il polsino ad anello: cuci tra loro i due lati corti, dritto contro dritto{at}."
            )
        }
    }
}

/// `front`: the name of the piece the front edge of the opening is of, where the other is of another.
fn sew_step(band: &Band, (two, gathered): (bool, bool), front: Option<&str>, lang: Lang) -> String {
    let letter = letters(band.label);
    let over = lang::cm(band.overlap_mm, lang);
    match lang {
        Lang::En => {
            let sew = if gathered {
                "Gather the end of the sleeve until it fits the cuff: sew two rows of long stitches \
                 near the cut edge, pull their threads, and spread the extra fabric evenly. Then sew"
            } else {
                "Sew"
            };
            let ends = if open(band) {
                let mirror = if two {
                    " On the other sleeve it is the same, so the two cuffs mirror each other."
                } else {
                    ""
                };
                let of = front.map_or_else(String::new, |name| {
                    format!(", the one on the piece \u{201C}{name}\u{201D}")
                });
                format!(
                    " One end of the cuff is level with the front edge of the opening{of}, and only the \
                     1 cm seam allowance sticks out. At the back edge of the opening goes the notch \
                     \u{201C}edge of the opening\u{201D}, and the {over} of overlap stay outside the \
                     sleeve.{mirror}"
                )
            } else {
                String::new()
            };
            format!(
                "{sew} {letter} to {letter}: with the sleeve right side out, lay the cuff round its \
                 end, right sides together.{ends} Press the seam allowances towards the cuff."
            )
        }
        Lang::It => {
            let sew = if gathered {
                "Arriccia il fondo della manica finch\u{E9} combacia con il polsino: fai due file di \
                 punti lunghi vicino al bordo tagliato, tira i fili e distribuisci l'arricciatura in \
                 modo uniforme. Poi cuci"
            } else {
                "Cuci"
            };
            let ends = if open(band) {
                let mirror = if two {
                    " Sull'altra manica \u{E8} lo stesso: i due polsini sono uno lo specchio \
                     dell'altro."
                } else {
                    ""
                };
                let of = front.map_or_else(String::new, |name| {
                    format!(", quello del pezzo \u{AB}{name}\u{BB}")
                });
                format!(
                    " Un'estremit\u{E0} del polsino \u{E8} a filo del bordo davanti dell'apertura{of}, e \
                     sporge solo il margine di 1 cm. Al bordo dietro dell'apertura va la tacca \
                     \u{AB}bordo dell'apertura\u{BB}, e i {over} di sormonta restano fuori dalla \
                     manica.{mirror}"
                )
            } else {
                String::new()
            };
            format!(
                "{sew} {letter} con {letter}: con la manica sul dritto appoggia il polsino intorno al \
                 fondo, dritto contro dritto.{ends} Stira i margini verso il polsino."
            )
        }
    }
}

const fn fold_step(open: bool, lang: Lang) -> &'static str {
    match (lang, open) {
        (Lang::En, true) => {
            "Fold the cuff in half on the line marked \u{201C}fold\u{201D}, right sides together, and \
             sew the two short ends and also the edge of the overlap, as far as the sleeve. Trim the \
             corners and turn it right side out."
        }
        (Lang::En, false) => {
            "Fold the cuff in half on the line marked \u{201C}fold\u{201D}, towards the inside of the \
             sleeve."
        }
        (Lang::It, true) => {
            "Piega il polsino in due sulla linea \u{AB}piega\u{BB}, dritto contro dritto: cuci i due \
             lati corti e anche il bordo della sormonta, fino alla manica. Taglia gli angoli e \
             rivoltalo sul dritto."
        }
        (Lang::It, false) => {
            "Piega il polsino in due sulla linea \u{AB}piega\u{BB}, verso l'interno della manica."
        }
    }
}

fn cover_step(band: &Band, lang: Lang) -> String {
    let letter = letters(band.label);
    match lang {
        Lang::En => format!(
            "On the inside of the sleeve, lay the pressed edge over seam {letter} so that it covers \
             the seam, and sew it down by hand or by machine."
        ),
        Lang::It => format!(
            "All'interno della manica appoggia il bordo stirato sulla cucitura {letter}, cos\u{EC} la \
             copre, e cucilo a mano o a macchina."
        ),
    }
}

fn button_step(nested: bool, lang: Lang) -> String {
    match lang {
        Lang::En => {
            let button = if nested {
                "in the middle of the overlap"
            } else {
                "where the cross is, in the middle of the overlap"
            };
            format!(
                "Close the cuff: the overlap goes underneath. On the end that is level with the \
                 opening make a buttonhole {HOLE_MM} mm long, as on the pattern: along the cuff, \
                 halfway up, starting {HOLE_FROM_MM} mm from the end. Sew the {BUTTON_MM} mm button \
                 {button}."
            )
        }
        Lang::It => {
            let button = if nested {
                "in mezzo alla sormonta"
            } else {
                "dove c'\u{E8} la croce, in mezzo alla sormonta"
            };
            format!(
                "Chiudi il polsino: la sormonta va sotto. Sull'estremit\u{E0} a filo dell'apertura fai \
                 un'asola lunga {HOLE_MM} mm, come sul cartamodello: nel verso della lunghezza, a \
                 met\u{E0} altezza, a {HOLE_FROM_MM} mm dal capo. Cuci il bottone da {BUTTON_MM} mm \
                 {button}."
            )
        }
    }
}
