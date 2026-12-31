//! The elastics in the PDF (M11): what to buy, and how they go in.
//!
//! At a waist the elastic runs in a casing, a strip as that of a waistband ([`band`](super::band))
//! but with no interfacing, closed in a ring and sewn on flat. At the end of a sleeve or of a leg it
//! runs in the hem, which has a step of its own in place of the one that sews the other hems. The
//! edges it holds are as long as they are cut: nothing on them is gathered, nor drawn so.

use mou_pattern::hem::faces_down;
use mou_pattern::seams::{SeamSide, SeamTable};
use mou_pattern::sheet::PrintPiece;

use crate::lang::{self, Lang};

use super::band::{self, Band, Bands, at_sizes, of_some, whole_section};
use super::canvas::Canvas;
use super::text::Font;
use super::zip::groups;
use super::{Flow, letters, piece_name, sewn_allowance, zip};

/// The ends of an elastic lie one over the other for this long, mm; its length counts it.
const LAP_MM: f64 = 25.0;
/// What a casing or a hem is wider than its elastic, finished, mm.
const ROOM_MM: f64 = 6.0;
/// What of the allowance of a hem is tucked under, mm, and how much more of it is too much.
const TUCK_MM: f64 = 9.0;
const TOO_WIDE_MM: f64 = 5.0;
/// What stays unsewn to pass the elastic: of a casing, and of a hem, mm.
const GAP_MM: f64 = 50.0;
const HEM_GAP_MM: f64 = 30.0;
/// How long the bit of elastic is that is stretched in the shop, mm.
const TRIED_MM: f64 = 100.0;

/// Where an elastic is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ElasticPlace {
    /// In a casing, which is a [`Band`] with the same number.
    Waist,
    /// In the hem.
    Sleeve,
    Leg,
}

/// An elastic, at one size.
#[derive(Debug, Clone, PartialEq)]
pub struct ElasticNote {
    /// The same elastic has the same number at every size; at a waist it is that of its casing.
    pub id: u32,
    pub place: ElasticPlace,
    pub width_mm: f64,
    /// What to cut, mm, the lap of its ends included.
    pub cut_mm: f64,
    /// How long it has to stretch, closed in a ring, for the wearer to get in, mm.
    pub stretch_mm: f64,
    /// The same on the other sleeve, or on the other leg: two to cut.
    pub pair: bool,
    /// The edges it holds: print piece and edge.
    pub edges: Vec<(u32, u32)>,
}

/// Why a border has not the elastic that was asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ElasticRefusal {
    NotHere,
    /// The border has another.
    Taken,
    /// A zip, a slit or an open centre reaches it.
    Opening,
    /// The pieces do not open that much.
    NoRoom,
    /// Too short or too long.
    Length,
}

impl ElasticRefusal {
    /// Why, in a sentence.
    pub const fn text(self, lang: Lang) -> &'static str {
        match (lang, self) {
            (Lang::En, Self::NotHere) => {
                "Elastic goes on a waist you step into, or on the end of a sleeve or a leg."
            }
            (Lang::En, Self::Taken) => "That edge already has an elastic.",
            (Lang::En, Self::Opening) => {
                "A zip, a slit or an open centre reaches that edge: with elastic you get in without \
                 them."
            }
            (Lang::En, Self::NoRoom) => {
                "The pieces cannot open enough there: make them longer, or remove the darts."
            }
            (Lang::En, Self::Length) => "The edge is too short or too long.",
            (Lang::It, Self::NotHere) => {
                "L'elastico va su una vita che si infila, o in fondo a una manica o a una gamba."
            }
            (Lang::It, Self::Taken) => "Quel bordo ha gi\u{E0} un elastico.",
            (Lang::It, Self::Opening) => {
                "A quel bordo arriva una cerniera, uno spacco o un centro aperto: con l'elastico si \
                 entra senza."
            }
            (Lang::It, Self::NoRoom) => {
                "I pezzi l\u{EC} non si aprono abbastanza: allungali, o togli le pince."
            }
            (Lang::It, Self::Length) => "Il bordo \u{E8} troppo corto o troppo lungo.",
        }
    }
}

type Sizes<'a> = [(Option<u32>, &'a Bands)];

impl ElasticNote {
    /// How long it is once its ends are sewn, not stretched, mm.
    fn closed_mm(&self) -> f64 {
        self.cut_mm - LAP_MM
    }

    /// Whether it has to stretch at all: a wide leg lets the foot through as it is.
    fn stretches(&self) -> bool {
        self.stretch_mm > self.closed_mm()
    }
}

impl Bands {
    /// Whether band `id` is the casing of an elastic.
    pub(super) fn is_casing(&self, id: u32) -> bool {
        let mut waists = self.elastics.iter();
        waists.any(|e| e.place == ElasticPlace::Waist && e.id == id)
    }

    pub(super) fn has_casing(&self) -> bool {
        self.casings().next().is_some()
    }

    /// The casings of the elastics.
    fn casings(&self) -> impl Iterator<Item = &Band> {
        self.bands.iter().filter(|b| self.is_casing(b.id))
    }

    fn elastic(&self, id: u32) -> Option<&ElasticNote> {
        self.elastics.iter().find(|e| e.id == id)
    }
}

/// How many to cut of every piece of a casing.
pub(super) const fn copies(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "Cut 1",
        Lang::It => "Tagliare 1",
    }
}

/// Every elastic of the print, each as the first size that has it has it.
fn every<'a>(sizes: &Sizes<'a>) -> Vec<&'a ElasticNote> {
    let mut out: Vec<&ElasticNote> = Vec::new();
    for own in sizes.iter().flat_map(|(_, of)| &of.elastics) {
        if out.iter().all(|e| e.id != own.id) {
            out.push(own);
        }
    }
    out.sort_by_key(|e| (e.place != ElasticPlace::Waist, e.id));
    out
}

/// Elastic `id` at every size that has it.
fn at<'a>(sizes: &Sizes<'a>, id: u32) -> impl Iterator<Item = (Option<u32>, &'a ElasticNote)> {
    let all = sizes.iter();
    all.filter_map(move |&(size, of)| Some((size, of.elastic(id)?)))
}

/// Whether size `of` has a hem to sew besides those with an elastic in them, which have a step of
/// their own; `hem`: it has some.
pub(super) fn other_hem(
    hem: bool,
    pieces: &[PrintPiece<'_>],
    seams: &SeamTable,
    of: &Bands,
    flounced: bool,
) -> bool {
    let ends = || {
        let ends = of.elastics.iter();
        ends.filter(|e| e.place != ElasticPlace::Waist)
    };
    if !hem || flounced || ends().next().is_none() {
        return hem;
    }
    let held = |piece: u32, edge: u32| {
        let bands = of.bands.iter().flat_map(|b| &b.edges);
        let mut all = bands.chain(ends().flat_map(|e| &e.edges));
        all.any(|&at| at == (piece, edge))
    };
    // The pieces of the garment, not the facings and the like after them.
    let sides = seams.seams.iter().flat_map(|s| s.sides);
    let count = sides.map(|s| s.piece as usize + 1).max().unwrap_or(0);
    (0..).zip(pieces.iter().take(count)).any(|(i, piece)| {
        (0..).zip(&piece.piece.edges).any(|(e, _)| {
            let k = e as usize;
            faces_down(piece.piece, k)
                && seams.seam_of(i as usize, k).is_none()
                && piece.centre.get(k).copied().flatten().is_none()
                && !held(i, e)
        })
    })
}

/// Where a casing that lies across the fabric is cut; `open`: the rest is all folded.
pub(super) const fn across_words(open: bool, lang: Lang) -> &'static str {
    match (lang, open) {
        (Lang::En, true) => {
            " Cut the casing after the other pieces: open the fabric out flat and lay the casing \
             across it."
        }
        (Lang::En, false) => " Lay the casing across the fabric.",
        (Lang::It, true) => {
            " La coulisse tagliala dopo gli altri pezzi, di traverso, nella tela aperta."
        }
        (Lang::It, false) => " La coulisse tagliala di traverso.",
    }
}

// --- The cover -----------------------------------------------------------------------------------

/// "25 mm", of an elastic: it is sold so.
fn wide(of: &ElasticNote, lang: Lang) -> String {
    let mm = (of.width_mm * 10.0).round() / 10.0;
    let said = format!("{mm} mm");
    match lang {
        Lang::En => said,
        Lang::It => said.replace('.', ","),
    }
}

/// Whether what is said of `own` is not the same at every size: each has a line of its own.
fn varies(sizes: &Sizes<'_>, own: &ElasticNote) -> bool {
    groups(size_lines(sizes, own, Lang::En)).len() > 1
}

/// What to buy of `own`, how far it has to stretch, and how to try it: a paragraph, or one with a line
/// for each size after it.
fn buy_text(sizes: &Sizes<'_>, own: &ElasticNote, lang: Lang) -> Vec<String> {
    let varies = varies(sizes, own);
    let wide = wide(own, lang);
    let place = match (lang, own.place, own.pair) {
        (Lang::En, ElasticPlace::Waist, _) => "waist",
        (Lang::En, ElasticPlace::Leg, true) => "ends of the legs",
        (Lang::En, ElasticPlace::Leg, false) => "end of the leg",
        (Lang::En, ElasticPlace::Sleeve, true) => "ends of the sleeves",
        (Lang::En, ElasticPlace::Sleeve, false) => "end of the sleeve",
        (Lang::It, ElasticPlace::Waist, _) => "la vita",
        (Lang::It, ElasticPlace::Leg, true) => "il fondo delle gambe",
        (Lang::It, ElasticPlace::Leg, false) => "il fondo della gamba",
        (Lang::It, ElasticPlace::Sleeve, true) => "il fondo delle maniche",
        (Lang::It, ElasticPlace::Sleeve, false) => "il fondo della manica",
    };
    let (cut, lap) = (lang::cm(own.cut_mm, lang), lang::cm(LAP_MM, lang));
    let head = match lang {
        Lang::En => {
            let pieces = if own.pair {
                "two pieces, each"
            } else {
                "a piece"
            };
            let long = if varies {
                "as long as it says below for your size".to_owned()
            } else {
                format!("{cut} long")
            };
            format!(
                "For the {place}, elastic {wide} wide. Cut {pieces} {long}. This includes {lap} where \
                 its ends lie one over the other."
            )
        }
        Lang::It => {
            let pieces = if own.pair {
                "due pezzi, ognuno lungo"
            } else {
                "un pezzo lungo"
            };
            let long = if varies {
                "come \u{E8} scritto sotto per la tua taglia"
            } else {
                cut.as_str()
            };
            format!(
                "Per {place}, elastico alto {wide}. Tagliane {pieces} {long}. Sono compresi {lap} per \
                 sormontare le estremit\u{E0}."
            )
        }
    };
    let mut out = vec![head + &stretch_text(sizes, own, varies, lang)];
    if varies {
        let each = groups(size_lines(sizes, own, lang)).into_iter();
        out.extend(each.map(|(on, said)| zip::for_sizes(&on, &said, lang)));
    }
    out
}

/// The lengths of `own` at every size.
fn size_lines(
    sizes: &Sizes<'_>,
    own: &ElasticNote,
    lang: Lang,
) -> impl Iterator<Item = (Option<u32>, String)> {
    let line = move |(size, e): (Option<u32>, &ElasticNote)| {
        let of = sizes.iter().find(|(s, _)| *s == size);
        let casing = of.and_then(|(_, of)| of.casings().find(|b| b.id == e.id));
        let far = e.stretches().then(|| {
            let far = lang::cm(up(e.stretch_mm, 5.0), lang);
            match lang {
                Lang::En => format!(", which must stretch to {far}"),
                Lang::It => format!(", che devono allungarsi fino a {far}"),
            }
        });
        let casing = casing.map(|b| {
            let long = lang::cm(b.ring_mm, lang);
            match lang {
                Lang::En => format!("; the finished casing is {long} long"),
                Lang::It => format!("; la coulisse finita \u{E8} lunga {long}"),
            }
        });
        let (far, casing) = (far.unwrap_or_default(), casing.unwrap_or_default());
        let cut = lang::cm(e.cut_mm, lang);
        let said = match lang {
            Lang::En => format!("cut {cut}{far}{casing}."),
            Lang::It => format!("taglia {cut}{far}{casing}."),
        };
        (size, said)
    };
    at(sizes, own.id).map(line)
}

/// Up to a multiple of `step`: with less the wearer does not get in.
fn up(mm: f64, step: f64) -> f64 {
    (mm / step - 1e-6).ceil() * step
}

/// How far elastic `own` has to stretch, with a space before; nothing if it has not to. `varies`: the
/// lines of the sizes say how far.
fn stretch_text(sizes: &Sizes<'_>, own: &ElasticNote, varies: bool, lang: Lang) -> String {
    let all = at(sizes, own.id).filter(|(_, e)| e.stretches());
    let share = all.fold(0.0, |most, (_, e)| {
        f64::max(most, e.stretch_mm / e.closed_mm())
    });
    if share <= 0.0 {
        return String::new();
    }
    let far = lang::cm(up(own.stretch_mm, 5.0), lang);
    let tried = lang::cm(TRIED_MM, lang);
    let to = lang::cm(up(TRIED_MM * share, 5.0), lang);
    let passes = match (lang, own.place) {
        (Lang::En, ElasticPlace::Waist) => "the hips",
        (Lang::En, ElasticPlace::Sleeve) => "the hand",
        (Lang::En, ElasticPlace::Leg) => "the foot",
        (Lang::It, ElasticPlace::Waist) => "i fianchi",
        (Lang::It, ElasticPlace::Sleeve) => "la mano",
        (Lang::It, ElasticPlace::Leg) => "il piede",
    };
    match lang {
        Lang::En => {
            let far = if varies {
                String::new()
            } else {
                format!(" to at least {far}")
            };
            format!(
                " Closed in a ring, it must stretch{far} to let {passes} through. Try it before you \
                 buy: {tried} of it, pulled along a tape measure, must reach at least {to}."
            )
        }
        Lang::It => {
            let far = if varies {
                String::new()
            } else {
                format!(" almeno fino a {far}")
            };
            format!(
                " Chiuso ad anello deve allungarsi{far} per far passare {passes}. Provalo prima di \
                 comprarlo: {tried}, tirati lungo il metro, devono arrivare almeno a {to}."
            )
        }
    }
}

/// How big casing `band` is; `varies`: its length is said for each size already.
fn casing_text(band: &Band, varies: bool, lang: Lang) -> String {
    let (letter, high) = (letters(band.label), lang::cm(band.height_mm, lang));
    let long = lang::cm(band.ring_mm, lang);
    match lang {
        Lang::En => {
            let long = if varies {
                "it is".to_owned()
            } else {
                format!("its finished length is {long},")
            };
            format!(
                "The elastic runs in casing {letter}, a strip folded in half: its finished width is \
                 {high} and {long} as long as the edge it is sewn to. Nothing is ironed onto it: \
                 it has to gather with the elastic."
            )
        }
        Lang::It => {
            let long = if varies {
                "lunga".to_owned()
            } else {
                format!("lunga {long},")
            };
            format!(
                "L'elastico corre nella coulisse {letter}, una striscia piegata in due: finita \u{E8} \
                 alta {high} e {long} quanto il bordo a cui si cuce. Va senza tela adesiva: deve \
                 arricciarsi con l'elastico."
            )
        }
    }
}

/// Which way it goes on the fabric.
const fn way_text(either_way: bool, lang: Lang) -> &'static str {
    match (lang, either_way) {
        (Lang::En, true) => "On the fabric the casing can lie lengthwise or crosswise.",
        (Lang::En, false) => {
            "On the fabric the casing can only lie lengthwise: crosswise it does not fit."
        }
        (Lang::It, true) => "Nella tela la coulisse va bene per il lungo o di traverso.",
        (Lang::It, false) => "Nella tela la coulisse va solo per il lungo: di traverso non ci sta.",
    }
}

/// How a nested casing is cut; `alike`: in the same pieces at every size.
const fn nested_text(alike: bool, lang: Lang) -> &'static str {
    match (lang, alike) {
        (Lang::En, true) => {
            "The long sides of the casing are the same for every size: cut only one, up to the line \
             with the number of your size, and follow the notches with that number."
        }
        (Lang::En, false) => {
            "The pieces of the casing are not the same for every size: cut the ones marked with your \
             size, each up to the line with its number, and follow the notches with that number."
        }
        (Lang::It, true) => {
            "I lati lunghi della coulisse sono uguali per tutte le taglie: tagliane una sola, fino \
             alla riga che porta il numero della tua, e segui le tacche con quel numero."
        }
        (Lang::It, false) => {
            "I pezzi della coulisse non sono gli stessi per tutte le taglie: taglia quelli dove \
             c'\u{E8} scritta la tua, ognuno fino alla riga con il suo numero, e segui le tacche con \
             quel numero."
        }
    }
}

/// What is missing, and why, each at the sizes it is missing at.
fn refusals(sizes: &Sizes<'_>, lang: Lang) -> Vec<String> {
    let mut whys: Vec<ElasticRefusal> = Vec::new();
    for &why in sizes.iter().flat_map(|(_, of)| &of.refused_elastics) {
        if !whys.contains(&why) {
            whys.push(why);
        }
    }
    let each = whys.into_iter().map(|why| {
        let on = sizes.iter().map(|(size, of)| {
            let said = of.refused_elastics.contains(&why);
            (*size, said)
        });
        let on = groups(on);
        let some = on.len() > 1;
        let on = on.into_iter().find(|(_, said)| *said);
        let at = on.filter(|_| some).map_or_else(String::new, |(on, _)| {
            format!(" {}", zip::at_sizes(&on, lang))
        });
        let why = why.text(lang);
        match lang {
            Lang::En => format!("Warning:{at} the elastic you asked for is missing. {why}"),
            Lang::It => format!("Attenzione:{at} manca l'elastico che hai chiesto. {why}"),
        }
    });
    each.collect()
}

/// The section of the cover on the elastics; nothing without any. See [`band::section`].
pub(super) fn section(
    c: &mut Canvas,
    sizes: &Sizes<'_>,
    flow: &mut Flow,
    x: f64,
    after_mm: f64,
    lang: Lang,
) {
    let mut said: Vec<(Font, String)> = Vec::new();
    for own in every(sizes) {
        let own = buy_text(sizes, own, lang).into_iter();
        said.extend(own.map(|text| (Font::Regular, text)));
    }
    let layers: Vec<&Bands> = sizes.iter().map(|(_, of)| *of).collect();
    for casing in band::every(&layers).casings() {
        let id = casing.id;
        let mut say = |text: String| said.push((Font::Regular, text));
        let varies = every(sizes).iter().any(|e| e.id == id && varies(sizes, e));
        say(casing_text(casing, varies, lang));
        if let Some(margin) = band::margin_text(casing, lang) {
            say(margin);
        }
        say(way_text(band::either_way(sizes, id), lang).to_owned());
        if sizes.len() > 1 {
            let alike = at_sizes(sizes, id).all(|(_, b)| b.way() == casing.way());
            say(nested_text(alike, lang).to_owned());
        }
    }
    let refused = refusals(sizes, lang);
    said.extend(refused.into_iter().map(|text| (Font::Bold, text)));
    let title = match lang {
        Lang::En => "Elastic",
        Lang::It => "Elastico",
    };
    whole_section(c, title, &said, flow, x, after_mm);
}

// --- The steps -----------------------------------------------------------------------------------

/// "67.5 cm of elastic", or what is written on the cover for the size, if they are not all the same.
fn cut_words(sizes: &Sizes<'_>, own: &ElasticNote, lang: Lang) -> String {
    let cut = groups(at(sizes, own.id).map(|(size, e)| (size, lang::cm(e.cut_mm, lang))));
    let wide = wide(own, lang);
    match (lang, cut.as_slice()) {
        (Lang::En, [(_, cut)]) => format!("Cut {cut} of the elastic {wide} wide"),
        (Lang::En, _) => {
            format!("Cut the elastic {wide} wide to the length given above for your size")
        }
        (Lang::It, [(_, cut)]) => format!("Taglia {cut} dell'elastico alto {wide}"),
        (Lang::It, _) => {
            format!("Taglia l'elastico alto {wide} alla lunghezza data sopra per la tua taglia")
        }
    }
}

/// The five steps of an elastic at a waist, after the seams that close it.
pub(super) fn waist_steps(sizes: &Sizes<'_>, lang: Lang) -> Vec<String> {
    let layers: Vec<&Bands> = sizes.iter().map(|(_, of)| *of).collect();
    let mut out = Vec::new();
    for casing in band::every(&layers).casings() {
        let id = casing.id;
        let Some(own) = every(sizes).into_iter().find(|e| e.id == id) else {
            continue;
        };
        // The sizes without an elastic say nothing.
        let mut step = |said: &dyn Fn(&Band) -> String| {
            let of = |of: &Bands| of.by_id(id).map(said);
            let each = sizes.iter().map(|(size, bands)| (*size, of(bands)));
            out.extend(of_some(each, lang));
        };
        step(&|b| ring_step(b, lang));
        step(&|b| sew_step(b, lang));
        step(&|b| fold_step(b, lang));
        step(&|_| thread_step(&cut_words(sizes, own, lang), lang));
        step(&|_| {
            match lang {
                Lang::En => {
                    "Sew down the bit of the casing you left open. Spread the gathers evenly all the way \
                     round."
                }
                Lang::It => {
                    "Cuci il tratto della coulisse rimasto aperto. Distribuisci l'arricciatura in modo \
                     uniforme tutto intorno."
                }
            }
            .to_owned()
        });
    }
    out
}

/// The step that closes a casing in a ring.
fn ring_step(band: &Band, lang: Lang) -> String {
    let (parts, at) = (band.parts.len() > 1, band::ring_at(band, lang));
    match lang {
        Lang::En => {
            let close = if parts {
                "Join the pieces of the casing at their short ends, as the words on them say, then \
                 close it into a ring: place the two free ends"
            } else {
                "Close the casing into a ring: place its two short ends"
            };
            format!(
                "{close} right sides together and sew them to each other.{at} Then fold 1 cm to the \
                 wrong side all along the edge without a letter, and press."
            )
        }
        Lang::It => {
            let close = if parts {
                "Unisci i pezzi della coulisse per i lati corti, seguendo le scritte, poi chiudila ad \
                 anello: cuci tra loro i due lati liberi"
            } else {
                "Chiudi la coulisse ad anello: cuci tra loro i due lati corti"
            };
            format!(
                "{close}, dritto contro dritto{at}. Poi piega verso il rovescio 1 cm lungo tutto il \
                 bordo senza lettera, e stira."
            )
        }
    }
}

/// The step that sews a casing to the garment.
fn sew_step(band: &Band, lang: Lang) -> String {
    let letter = letters(band.label);
    let trim = band.trims();
    match lang {
        Lang::En => {
            let trim = if trim {
                " Trim the allowances of this seam to 1 cm: wider ones do not fit inside the casing."
            } else {
                ""
            };
            format!(
                "Sew {letter} to {letter}: lay the casing on the garment, right sides together, with \
                 each notch on the point written beside it. The two are the same length: do not gather \
                 anything.{trim} Press the seam allowances towards the casing, not open."
            )
        }
        Lang::It => {
            let trim = if trim {
                " Rifila a 1 cm i margini di questa cucitura: pi\u{F9} larghi non stanno nella \
                 coulisse."
            } else {
                ""
            };
            format!(
                "Cuci {letter} con {letter}: appoggia la coulisse sul capo, dritto contro dritto, con \
                 ogni tacca sul punto che ha scritto accanto. Sono lunghi uguali: non arricciare \
                 niente.{trim} Stira i margini verso la coulisse, non aperti."
            )
        }
    }
}

/// The step that folds a casing and sews it down but for the gap.
fn fold_step(band: &Band, lang: Lang) -> String {
    let (letter, gap) = (letters(band.label), lang::cm(GAP_MM, lang));
    match lang {
        Lang::En => format!(
            "Fold the casing in half on the line marked \u{201C}fold\u{201D}, towards the inside of the \
             garment. On the inside, lay the pressed edge over seam {letter} so that it covers the \
             seam, and sew it down close to that edge. Leave the last {gap} open, to pass the elastic."
        ),
        Lang::It => format!(
            "Piega la coulisse in due sulla linea \u{AB}piega\u{BB}, verso l'interno del capo. \
             All'interno appoggia il bordo stirato sulla cucitura {letter}, cos\u{EC} la copre, e \
             cucilo vicino a quel bordo. Lascia aperti gli ultimi {gap}, per far passare l'elastico."
        ),
    }
}

/// The step that puts the elastic in a casing; `cut`: [`cut_words`].
fn thread_step(cut: &str, lang: Lang) -> String {
    let lap = lang::cm(LAP_MM, lang);
    match lang {
        Lang::En => format!(
            "{cut}. Pin one end to the garment beside the opening, so that it does not slip in, and \
             with a safety pin on the other end pass the elastic all the way round, without twisting \
             it. Lay the two ends one over the other by {lap} and pin them. Try the garment on: if the \
             waist is loose, shorten the elastic. Then sew the two ends together with \
             zigzag stitches."
        ),
        Lang::It => format!(
            "{cut}. Appunta un'estremit\u{E0} al capo accanto all'apertura, cos\u{EC} non scivola \
             dentro, e con una spilla da balia sull'altra fai passare l'elastico tutto intorno, senza \
             girarlo. Sormonta le due estremit\u{E0} di {lap} e appuntale. Prova il capo: se la vita \
             \u{E8} larga, accorcia l'elastico. Poi cuci insieme le due estremit\u{E0} a \
             zigzag."
        ),
    }
}

/// The step of every elastic in a hem, which it sews.
pub(super) fn hem_steps(
    sizes: &Sizes<'_>,
    pieces: &[PrintPiece<'_>],
    names: &[String],
    lang: Lang,
) -> Vec<String> {
    let ends = every(sizes).into_iter();
    let ends = ends.filter(|e| e.place != ElasticPlace::Waist);
    let step = |own: &ElasticNote| {
        let cut = cut_words(sizes, own, lang);
        let said = hem_step(own, &cut, pieces, names, lang);
        let each = sizes.iter().map(|(size, of)| {
            let there = of.elastic(own.id).is_some();
            (*size, there.then(|| said.clone()))
        });
        of_some(each, lang)
    };
    ends.filter_map(step).collect()
}

fn hem_step(
    own: &ElasticNote,
    cut: &str,
    pieces: &[PrintPiece<'_>],
    names: &[String],
    lang: Lang,
) -> String {
    let mut on: Vec<String> = Vec::new();
    for &(piece, _) in &own.edges {
        let name = piece_name(names, piece);
        let name = match lang {
            Lang::En => format!("\u{201C}{name}\u{201D}"),
            Lang::It => format!("\u{AB}{name}\u{BB}"),
        };
        if !on.contains(&name) {
            on.push(name);
        }
    }
    let piece = match lang {
        Lang::En => lang::pick(on.len(), "piece", "pieces"),
        Lang::It => lang::pick(on.len(), "pezzo", "pezzi"),
    };
    let on = format!("{piece} {}", lang::list(&on, lang));
    let asked = own.width_mm + ROOM_MM + TUCK_MM;
    let widest = own.edges.iter().filter_map(|&(piece, edge)| {
        let side = SeamSide {
            piece,
            edge,
            reversed: false,
            twin: false,
        };
        sewn_allowance(pieces, &side)
    });
    let trim = widest.fold(0.0, f64::max) > asked + TOO_WIDE_MM;
    let [asked, done, gap, lap] =
        [asked, own.width_mm + ROOM_MM, HEM_GAP_MM, LAP_MM].map(|mm| lang::cm(mm, lang));
    let leg = own.place == ElasticPlace::Leg;
    match lang {
        Lang::En => {
            let of = if leg { "leg" } else { "sleeve" };
            let trim = if trim {
                format!(" Trim the hem allowance to {asked}.")
            } else {
                String::new()
            };
            let again = if own.pair {
                format!(" Do the same on the other {of}.")
            } else {
                String::new()
            };
            format!(
                "Make the hem at the end of the {of} ({on}), with the elastic in it.{trim} Fold \
                 the edge to the wrong side along the dashed line, tuck the cut edge under so that the \
                 hem is {done} wide, press, and sew close to the inner fold. Leave {gap} open. {cut}, \
                 pass it through the hem with a safety pin, lay its ends one over the other by {lap} \
                 and pin them. Try the garment on: if the {of} is loose, shorten the elastic; if it \
                 pulls, let it out. Then sew the ends together with zigzag stitches. Sew the opening closed and spread the gathers evenly.{again}"
            )
        }
        Lang::It => {
            let (of, other) = if leg {
                ("gamba", "sull'altra gamba")
            } else {
                ("manica", "sull'altra manica")
            };
            let trim = if trim {
                format!(" Rifila a {asked} il margine dell'orlo.")
            } else {
                String::new()
            };
            let again = if own.pair {
                format!(" Fai lo stesso {other}.")
            } else {
                String::new()
            };
            format!(
                "Fai l'orlo in fondo alla {of} ({on}), con dentro l'elastico.{trim} Piega il \
                 bordo verso il rovescio lungo la linea tratteggiata, volta sotto il bordo tagliato in \
                 modo che l'orlo sia alto {done}, stira e cuci vicino alla piega interna. Lascia aperti \
                 {gap}. {cut}, fallo passare nell'orlo con una spilla da balia, sormonta le \
                 estremit\u{E0} di {lap} e appuntale. Prova il capo: se la {of} \u{E8} larga, \
                 accorcia l'elastico; se tira, allentalo. Poi cuci insieme le due estremit\u{E0} a \
                 zigzag. Chiudi l'apertura e distribuisci \
                 l'arricciatura in modo uniforme.{again}"
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An elastic missing at some sizes only: the cover says which; at all, it names none.
    #[test]
    fn a_missing_elastic_says_why_and_at_which_sizes() {
        let refused = Bands {
            refused_elastics: vec![ElasticRefusal::NoRoom],
            ..Bands::NONE
        };
        let some = [(Some(54), &Bands::NONE), (Some(38), &refused)];
        let said = refusals(&some, Lang::En);
        assert_eq!(said.len(), 1);
        assert!(
            said[0].starts_with("Warning: in size IT 38 the elastic you asked for is missing.")
        );
        let said = refusals(&[(None, &refused)], Lang::It);
        assert!(said[0].starts_with("Attenzione: manca l'elastico che hai chiesto. I pezzi"));
        assert_eq!(refusals(&some[..1], Lang::En).len(), 0);
    }

    /// The foot goes through a wide leg as it is: nothing to say.
    #[test]
    fn an_elastic_that_has_not_to_stretch() {
        let own = |stretch_mm| ElasticNote {
            id: 1,
            place: ElasticPlace::Leg,
            width_mm: 10.0,
            cut_mm: 400.0,
            stretch_mm,
            pair: true,
            edges: Vec::new(),
        };
        for (far, said) in [(310.0, false), (450.0, true)] {
            let bands = Bands {
                elastics: vec![own(far)],
                ..Bands::NONE
            };
            let text = buy_text(&[(None, &bands)], &own(far), Lang::En).join(" ");
            assert_eq!(
                text.contains("must stretch to at least 45 cm"),
                said,
                "{text}"
            );
            assert_eq!(text.contains("stretch"), said, "{text}");
        }
    }
}
