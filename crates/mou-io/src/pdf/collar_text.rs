//! What the cover says of the shirt collars (M10) and the steps that sew them on, for whoever does it
//! for the first time: see [`collar`](super::collar).
//!
//! The steps quote the words that are on the pieces ([`collar_piece`](super::collar_piece)). They
//! come after those of the facings, whose upper end the collar catches, and before the borders and
//! the waistbands.

use mou_pattern::collar::STAND_MM;
use mou_pattern::sheet::PrintPiece;

use crate::lang::{self, Lang};

use super::band::{lengths, of_some, whole_section};
use super::canvas::Canvas;
use super::collar::{self, CollarNote, CollarPart, Collars};
use super::text::Font;
use super::zip::{and, by_sizes, sizes_text};
use super::{Flow, Nest, PrintMeta, lap, letters, piece_name};

type Sizes<'a> = [(Option<u32>, &'a Collars)];

/// What `said` says of collar `id` at every size, once for those that say the same; nothing at the
/// sizes without it.
fn of_each(
    sizes: &Sizes<'_>,
    id: u32,
    said: impl Fn(&CollarNote) -> Option<String>,
    lang: Lang,
) -> Option<String> {
    let of = |all: &Collars| all.held().find(|c| c.id == id).and_then(&said);
    of_some(sizes.iter().map(|(size, all)| (*size, of(all))), lang)
}

// --- The cover -----------------------------------------------------------------------------------

/// What the two pieces are, and their letters.
fn what_text([neck, top]: [u32; 2], lang: Lang) -> String {
    let (neck, top) = (letters(neck), letters(top));
    match lang {
        Lang::En => format!(
            "The collar is made of two parts: the stand, the strip that goes round the neck, and the \
             collar itself, which is sewn to the top of the stand and turns down over it. Letter \
             {neck}: the neckline and the stand. Letter {top}: the stand and the collar."
        ),
        Lang::It => format!(
            "Il colletto \u{E8} fatto di due parti: il listino, la striscia che gira intorno al \
             collo, e il colletto vero e proprio, che si cuce in cima al listino e si ripiega sopra. \
             Lettera {neck}: lo scollo e il listino. Lettera {top}: il listino e il colletto."
        ),
    }
}

/// How big it is, and where it ends at the front; `ring`: how long the neckline is.
fn size_text(note: &CollarNote, ring: &str, lang: Lang) -> String {
    let stand = lang::cm(STAND_MM, lang);
    let fall = lang::cm(note.fall_mm, lang);
    let lap = (note.lap_mm > 0.0).then(|| lang::cm(note.lap_mm, lang));
    match (lang, lap) {
        (Lang::En, Some(lap)) => format!(
            "Finished, the stand is {stand} high and the collar {fall} at the back. The stand goes \
             {lap} past the centre front at each end, up to the edge of the front. From centre front \
             to centre front the neckline measures {ring}."
        ),
        (Lang::En, None) => format!(
            "Finished, the stand is {stand} high and the collar {fall} at the back. The two ends meet \
             at the centre front. The neckline measures {ring}."
        ),
        (Lang::It, Some(lap)) => format!(
            "Finiti, il listino \u{E8} alto {stand} e il colletto {fall} al centro dietro. Il listino \
             va oltre il centro davanti di {lap} a ogni estremit\u{E0}, fino al bordo del davanti. Da \
             centro davanti a centro davanti lo scollo misura {ring}."
        ),
        (Lang::It, None) => format!(
            "Finiti, il listino \u{E8} alto {stand} e il colletto {fall} al centro dietro. I due capi \
             si toccano al centro davanti. Lo scollo misura {ring}."
        ),
    }
}

/// How the pieces are cut, and the marks to make before they are opened out.
const fn cut_text(lang: Lang) -> &'static str {
    match lang {
        Lang::En => {
            "Cut each of the two pieces twice on the fold in fabric, and once on the fold in \
             interfacing. Before you open them out, make a 3 mm snip at each end of the fold: the \
             snips mark the centre back. If the garment has no seam at the centre back, mark it on \
             the neckline in the same way."
        }
        Lang::It => {
            "Taglia ognuno dei due pezzi due volte sulla piega nella stoffa e una volta sulla piega \
             nella tela adesiva. Prima di aprirli fai un taglietto di 3 mm a ogni capo della piega: \
             segna il centro dietro. Se il capo non ha una cucitura al centro dietro, segnalo allo \
             stesso modo sullo scollo."
        }
    }
}

/// How the size is found on nested pieces.
const fn nested_text(lang: Lang) -> &'static str {
    match lang {
        Lang::En => {
            "The front end of these two pieces is the same in every size, but each size has a fold line \
             of its own. The fold lines lie side by side, and the one for your size is the first \
             after its number: cut the paper along it, and lay that edge on the fold of the fabric. \
             The lines for the shoulder seams are read in the same way: make the notch at the end of \
             yours."
        }
        Lang::It => {
            "Davanti questi due pezzi sono uguali a tutte le taglie, ma ogni taglia ha la sua linea \
             della piega. Le linee sono una accanto all'altra, e quella della tua taglia \u{E8} la \
             prima dopo il suo numero: taglia la carta l\u{EC}, e appoggia quel bordo sulla piega della stoffa. \
             Le righe delle cuciture delle spalle si leggono allo stesso modo: fai la tacca in fondo \
             alla tua."
        }
    }
}

/// What closes it at a size. `counted`: its button is as those of the front, and counted with them.
fn closes_text(note: &CollarNote, counted: bool, lang: Lang) -> String {
    match (lang, note.button_mm) {
        (Lang::En, Some(mm)) if !counted => format!(
            "You also need one button {} mm across for the stand. It is smaller than those of the \
             front, which do not fit on it.",
            mm.round()
        ),
        (Lang::It, Some(mm)) if !counted => format!(
            "Ti serve anche un bottone da {} mm per il listino. \u{C8} pi\u{F9} piccolo di quelli \
             del davanti, che l\u{EC} non ci stanno.",
            mm.round()
        ),
        (Lang::En, Some(_)) => "The stand closes with a button like the others, counted under \
                                \u{201C}Buttons\u{201D}."
            .to_owned(),
        (Lang::En, None) => {
            "You also need a small hook and eye: they close the stand at the centre front."
                .to_owned()
        }
        (Lang::It, Some(_)) => "Il listino si chiude con un bottone come gli altri, contato in \
                                \u{AB}Bottoni\u{BB}."
            .to_owned(),
        (Lang::It, None) => {
            "Ti serve anche un gancetto: chiude il listino al centro davanti.".to_owned()
        }
    }
}

/// Why collars are missing, once each, with the sizes if it is at some only.
fn refusals(sizes: &Sizes<'_>, lang: Lang) -> Vec<String> {
    let all = sizes.iter().flat_map(|(_, of)| &of.collars);
    let mut said = Vec::new();
    let mut out = Vec::new();
    for why in all.filter_map(|c| c.refused) {
        if said.contains(&why) {
            continue;
        }
        said.push(why);
        let has =
            |of: &&(Option<u32>, &Collars)| of.1.collars.iter().any(|c| c.refused == Some(why));
        let mut on: Vec<u32> = sizes.iter().filter(has).filter_map(|(s, _)| *s).collect();
        on.sort_unstable();
        let some = on.len() < sizes.len() && !on.is_empty();
        let why = why.text(lang);
        out.push(match (lang, some) {
            (Lang::En, false) => format!("Warning: the collar you asked for is missing. {why}"),
            (Lang::En, true) => {
                let at = sizes_text(&on, lang);
                format!("Warning: in {at} the collar you asked for is missing. {why}")
            }
            (Lang::It, false) => {
                format!("Attenzione: manca il colletto che avevi chiesto. {why}")
            }
            (Lang::It, true) => {
                let at = super::zip::at_sizes(&on, lang);
                format!("Attenzione: {at} manca il colletto che avevi chiesto. {why}")
            }
        });
    }
    out
}

/// The section of the cover on the collars; nothing without any. See
/// [`band::section`](super::band::section).
#[allow(clippy::too_many_arguments)]
pub(super) fn section(
    c: &mut Canvas,
    meta: &PrintMeta<'_>,
    nest: Option<&Nest<'_>>,
    flow: &mut Flow,
    x: f64,
    after_mm: f64,
) {
    let lang = meta.lang;
    let sizes = collar::of_sizes(meta, nest);
    let mut said: Vec<String> = Vec::new();
    for note in &meta.collars.collars {
        if note.refused.is_some() {
            continue;
        }
        said.push(what_text(note.labels, lang));
        let of = collar::at_sizes(&sizes, note.id);
        let shape = |c: &CollarNote| [c.fall_mm, c.lap_mm].map(|mm| lang::cm(mm, lang));
        if of.iter().all(|(_, c)| shape(c) == shape(note)) {
            let rings: Vec<_> = of.iter().map(|(size, c)| (*size, c.sewn_mm)).collect();
            said.push(size_text(note, &lengths(&rings, lang), lang));
        } else {
            let each = of.iter();
            let each =
                each.map(|(size, c)| (*size, size_text(c, &lang::cm(c.sewn_mm, lang), lang)));
            said.push(by_sizes(each, lang));
        }
        said.push(cut_text(lang).to_owned());
        if nest.is_some() {
            said.push(nested_text(lang).to_owned());
        }
        let counted = lap::counts_collars(meta, nest);
        let closes = by_sizes(
            of.iter()
                .map(|(size, c)| (*size, closes_text(c, counted, lang))),
            lang,
        );
        said.push(closes);
    }
    let said = said.into_iter().map(|said| (Font::Regular, said));
    let missing = refusals(&sizes, lang).into_iter();
    let said: Vec<(Font, String)> = said.chain(missing.map(|said| (Font::Bold, said))).collect();
    let title = match lang {
        Lang::En => "Collar",
        Lang::It => "Colletto",
    };
    whole_section(c, title, &said, flow, x, after_mm);
}

/// The lines of the collars in the list of the seams: letter and text.
pub(super) fn seam_lines(
    pieces: &[PrintPiece<'_>],
    meta: &PrintMeta<'_>,
    nest: Option<&Nest<'_>>,
    names: &[String],
) -> Vec<(u32, String)> {
    let lang = meta.lang;
    let mut out = Vec::new();
    for (i, piece) in pieces.iter().enumerate() {
        let Some((note, CollarPart::Stand)) = collar::part_of(meta, nest, i, pieces.len()) else {
            continue;
        };
        let mut on: Vec<String> = Vec::new();
        for (p, _) in &note.edges {
            let name = piece_name(names, *p).to_owned();
            if !on.contains(&name) {
                on.push(name);
            }
        }
        let (on, long) = (and(&on, lang), lang::mm(note.sewn_mm, lang));
        let lap = (note.lap_mm > 0.0).then(|| lang::mm(note.lap_mm, lang));
        let neck = match (lang, lap) {
            (Lang::En, Some(lap)) => {
                format!("Collar stand to {on}: {long} mm + {lap} mm at each end")
            }
            (Lang::En, None) => format!("Collar stand to {on}: {long} mm"),
            (Lang::It, Some(lap)) => {
                format!("Listino con {on}: {long} mm + {lap} mm a ogni estremit\u{E0}")
            }
            (Lang::It, None) => format!("Listino con {on}: {long} mm"),
        };
        out.push((note.labels[0], neck));
        if let Some(top) = piece.piece.edges.get(note.stand_top as usize) {
            // Half of it is drawn.
            let long = lang::mm(2.0 * top.len_mm, lang);
            let top = match lang {
                Lang::En => format!("Collar to collar stand: {long} mm"),
                Lang::It => format!("Colletto con listino: {long} mm"),
            };
            out.push((note.labels[1], top));
        }
    }
    out
}

// --- The steps -----------------------------------------------------------------------------------

/// The steps that make the collars and sew them on. `gathered`: an edge of a print piece is
/// gathered.
pub(super) fn steps(
    meta: &PrintMeta<'_>,
    nest: Option<&Nest<'_>>,
    gathered: impl Fn(u32, u32) -> bool,
) -> Vec<String> {
    let lang = meta.lang;
    let sizes = collar::of_sizes(meta, nest);
    let mut out = Vec::new();
    for id in collar::ids(sizes.iter().map(|(_, of)| *of)) {
        let mut step = |said: &dyn Fn(&CollarNote) -> String| {
            out.extend(of_each(&sizes, id, |note| Some(said(note)), lang));
        };
        step(&|note| ready_step(note, lang));
        step(&|note| collar_step(note, lang));
        step(&|note| between_step(note, lang));
        step(&|_| turn_step(lang).to_owned());
        step(&|note| {
            let mut edges = note.edges.iter();
            neckline_step(note, edges.any(|&(p, e)| gathered(p, e)), lang)
        });
        step(&|note| close_step(note, lang));
        out.extend(of_each(
            &sizes,
            id,
            |note| (note.button_mm.is_none()).then(|| hook_step(lang).to_owned()),
            lang,
        ));
    }
    out
}

fn ready_step(note: &CollarNote, lang: Lang) -> String {
    let neck = letters(note.labels[0]);
    match lang {
        Lang::En => format!(
            "Prepare the collar: press the fusible interfacing onto the wrong side of one stand and \
             of one collar, with its glue side, the rough one, against the fabric. On the other \
             stand, the one without interfacing, fold 1 cm to the wrong side along edge {neck}, and \
             press."
        ),
        Lang::It => format!(
            "Prepara il colletto: stira la tela adesiva sul rovescio di un listino e di un colletto, \
             con il lato della colla, quello ruvido, contro la stoffa. Sull'altro listino, quello \
             senza tela, piega verso il rovescio 1 cm lungo il bordo {neck}, e stira."
        ),
    }
}

fn collar_step(note: &CollarNote, lang: Lang) -> String {
    let top = letters(note.labels[1]);
    match lang {
        Lang::En => format!(
            "Make the collar: lay the two collar pieces right sides together and sew the two short \
             ends and the long edge without a letter, 1 cm from the edge. Edge {top} stays open. Trim \
             the seam allowances to 5 mm and cut off the corners, without cutting the stitches. Turn \
             it right side out, push out the points with something blunt and press."
        ),
        Lang::It => format!(
            "Fai il colletto: appoggia i due colletti dritto contro dritto e cuci i due lati corti e \
             il lato lungo senza lettera, a 1 cm dal bordo. Il bordo {top} resta aperto. Rifila i \
             margini a 5 mm e taglia gli angoli, senza tagliare i punti. Rivoltalo sul dritto, spingi \
             fuori le punte con qualcosa di non appuntito e stira."
        ),
    }
}

fn between_step(note: &CollarNote, lang: Lang) -> String {
    let top = letters(note.labels[1]);
    let ends = match (lang, note.lap_mm > 0.0) {
        (Lang::En, true) => {
            "The ends of the collar go on the notches \u{201C}collar ends here\u{201D}, and the stand \
             goes on past them"
        }
        (Lang::En, false) => "The ends of the collar go 1 cm inside the cut ends of the stand",
        (Lang::It, true) => {
            "I capi del colletto vanno sulle tacche \u{AB}il colletto finisce qui\u{BB}, e il listino \
             continua oltre"
        }
        (Lang::It, false) => "I capi del colletto vanno 1 cm dentro i capi tagliati del listino",
    };
    match lang {
        Lang::En => format!(
            "Sew the collar between the two stands, {top} to {top}. Lay the stand with the \
             interfacing right side up; on it the collar, the side with the interfacing on top; on \
             both the other stand, right side down. {ends}; put the other notches on one another, and \
             the snips of the centre back too. Sew the top edge and down the two ends, 1 cm from the \
             edge, and stop 1 cm from the bottom of the stand with the interfacing."
        ),
        Lang::It => format!(
            "Cuci il colletto tra i due listini, {top} con {top}. Appoggia il listino con la tela a \
             dritto in su; sopra il colletto, con il lato della tela verso l'alto; sopra tutti e due \
             l'altro listino, a dritto in gi\u{F9}. {ends}; metti le altre tacche una sull'altra, e \
             anche i taglietti del centro dietro. Cuci il bordo in alto e i due capi, a 1 cm dal \
             bordo, e fermati a 1 cm dal fondo del listino con la tela."
        ),
    }
}

const fn turn_step(lang: Lang) -> &'static str {
    match lang {
        Lang::En => {
            "Trim the seam allowances you have just sewn to 5 mm and make small cuts in them where \
             the edge is curved, without reaching the seam. Turn the two stands down, away from the \
             collar, right side out, and press."
        }
        Lang::It => {
            "Rifila a 5 mm i margini che hai appena cucito e fai dei taglietti dove il bordo \u{E8} \
             curvo, senza arrivare alla cucitura. Rivolta i due listini verso il basso, lontano dal \
             colletto, a dritto in fuori, e stira."
        }
    }
}

fn neckline_step(note: &CollarNote, gathered: bool, lang: Lang) -> String {
    let neck = letters(note.labels[0]);
    let lapped = note.lap_mm > 0.0;
    match lang {
        Lang::En => {
            let sew = if gathered {
                "Gather the neckline until it fits the stand from notch to notch, then sew"
            } else {
                "Sew"
            };
            let ends = if lapped {
                "The notches \u{201C}centre front\u{201D} go on the centre front lines, and the two \
                 finished ends of the stand are level with the finished front edges."
            } else {
                "The two finished ends of the stand are level with the edges of the centre front."
            };
            format!(
                "{sew} the stand with the interfacing to the neckline, {neck} to {neck}: garment right \
                 side out, right sides together, the collar hanging down over the garment. {ends} The \
                 other notches go on the seams written beside them, the snip on the centre back. Keep \
                 the other stand out of the way. Trim the seam allowances to 5 mm, make small cuts in \
                 them and press them up, towards the stand."
            )
        }
        Lang::It => {
            let sew = if gathered {
                "Arriccia lo scollo finch\u{E9} combacia con il listino da tacca a tacca, poi cuci"
            } else {
                "Cuci"
            };
            let ends = if lapped {
                "Le tacche \u{AB}centro davanti\u{BB} vanno sulle linee del centro davanti, e i due \
                 capi finiti del listino sono a filo dei bordi finiti del davanti."
            } else {
                "I due capi finiti del listino sono a filo dei bordi del centro davanti."
            };
            format!(
                "{sew} il listino con la tela allo scollo, {neck} con {neck}: capo sul dritto, dritto \
                 contro dritto, il colletto che pende sul capo. {ends} Le altre tacche vanno sulle \
                 cuciture che hanno scritte accanto, il taglietto sul centro dietro. Tieni l'altro \
                 listino fuori dalla cucitura. Rifila i margini a 5 mm, fai dei taglietti e stirali \
                 in su, verso il listino."
            )
        }
    }
}

fn close_step(note: &CollarNote, lang: Lang) -> String {
    let neck = letters(note.labels[0]);
    match lang {
        Lang::En => format!(
            "On the inside, lay the pressed edge of the other stand over seam {neck} so that it covers \
             the seam, and pin it. Stitch all round the stand, 2 mm from its edge."
        ),
        Lang::It => format!(
            "All'interno appoggia il bordo stirato dell'altro listino sulla cucitura {neck}, cos\u{EC} \
             la copre, e fermalo con gli spilli. Cuci tutto intorno al listino, a 2 mm dal bordo."
        ),
    }
}

const fn hook_step(lang: Lang) -> &'static str {
    match lang {
        Lang::En => {
            "Sew the hook and eye inside the two ends of the stand, so that they meet at the centre \
             front."
        }
        Lang::It => {
            "Cuci il gancetto all'interno dei due capi del listino, in modo che si tocchino al centro \
             davanti."
        }
    }
}
