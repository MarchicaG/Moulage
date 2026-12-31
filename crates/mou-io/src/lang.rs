//! The language of what the user reads (decision 1 of `docs/plans/M9-english.md`).
//!
//! A sentence is one function with a `match` on [`Lang`] inside, each arm the whole sentence in
//! its own order of words; never `_ =>`, so that a missing translation does not compile. Here are
//! the few pieces every sentence uses: numbers with their unit, plurals, lists.

/// A language of the product.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Lang {
    /// British English.
    En,
    It,
}

impl Lang {
    /// The tag of the language, for `/Lang` of the PDF.
    pub const fn code(self) -> &'static str {
        match self {
            Self::En => "en-GB",
            Self::It => "it",
        }
    }

    /// `text`, a number written with a point, with the decimal mark of the language.
    fn decimal(self, text: String) -> String {
        match self {
            Self::En => text,
            Self::It => text.replace('.', ","),
        }
    }
}

/// A length in centimetres, to the millimetre: "4.5 cm", "4 cm" ("4,5 cm").
pub fn cm(mm: f64, lang: Lang) -> String {
    let mut out = String::new();
    write_cm(&mut out, mm, lang);
    out
}

/// [`cm`] at the end of `out`, with no other allocation: for the views of a frame.
pub fn write_cm(out: &mut String, mm: f64, lang: Lang) {
    use std::fmt::Write as _;
    let from = out.len();
    // Writing to a `String` does not fail.
    let _ = write!(out, "{} cm", mm.round() / 10.0);
    if lang == Lang::It
        && let Some(point) = out[from..].find('.')
    {
        out.replace_range(from + point..=from + point, ",");
    }
}

/// A length in millimetres without its unit, one decimal: "12.5" ("12,5").
pub fn mm(mm: f64, lang: Lang) -> String {
    if mm.is_finite() {
        lang.decimal(format!("{mm:.1}"))
    } else {
        "?".to_owned()
    }
}

/// A length of fabric as it is bought: in metres, rounded up to the 10 cm ("1.3 m", "2 m").
pub fn metres(mm: f64, lang: Lang) -> String {
    // A length of whole decimetres stays itself (1400.000001 is 1.4 m, not 1.5).
    let dm = ((mm - 1e-6) / 100.0).ceil().max(1.0);
    if !dm.is_finite() {
        return "?".to_owned();
    }
    let tenths = dm % 10.0;
    let whole = (dm - tenths) / 10.0;
    if tenths == 0.0 {
        format!("{whole} m")
    } else {
        lang.decimal(format!("{whole}.{tenths} m"))
    }
}

/// `one` for one thing, `many` for any other number: both languages have these two forms.
pub fn pick<T>(n: usize, one: T, many: T) -> T {
    if n == 1 { one } else { many }
}

/// "A", "A and B", "A, B and C" ("A, B e C").
pub fn list<S: AsRef<str>>(items: &[S], lang: Lang) -> String {
    let and = match lang {
        Lang::En => " and ",
        Lang::It => " e ",
    };
    let mut out = String::new();
    for (i, item) in items.iter().enumerate() {
        if i > 0 {
            out.push_str(if i + 1 == items.len() { and } else { ", " });
        }
        out.push_str(item.as_ref());
    }
    out
}

/// The names the product itself wrote in documents, the examples and the golden garments
/// (decision 7): English, Italian. No text is in two rows, so a name has one translation.
const STORED_NAMES: [[&str; 2]; 11] = [
    ["Front", "Davanti"],
    ["Back", "Dietro"],
    ["Skirt front", "Gonna davanti"],
    ["Skirt back", "Gonna dietro"],
    ["Skirt back left", "Gonna dietro sinistra"],
    ["Skirt back right", "Gonna dietro destra"],
    ["Sleeve", "Manica"],
    ["Top sleeve", "Manica sopra"],
    ["Under sleeve", "Manica sotto"],
    ["Trouser front", "Pantalone davanti"],
    ["Trouser back", "Pantalone dietro"],
];

/// The name to show in `lang` for a name `stored` in a document, if it is one that the product
/// itself wrote (decision 7), in either language; `None` for a name of the user, shown as it is.
pub fn shown_name(stored: &str, lang: Lang) -> Option<&'static str> {
    let [en, it] = STORED_NAMES.iter().find(|row| row.contains(&stored))?;
    Some(match lang {
        Lang::En => *en,
        Lang::It => *it,
    })
}

/// The name of a piece without one, before its place in the list: "Piece 3".
pub const fn unnamed_piece(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "Piece",
        Lang::It => "Pezzo",
    }
}

/// The title of a print without one.
pub const fn default_title(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "Pattern",
        Lang::It => "Cartamodello",
    }
}

/// The size on the cover and beside the names: "Size IT 44", or a body with measures of its own.
/// The English says whose sizes they are: IT 44 is not EU 44 (decision 9).
pub fn size_label(size: Option<u32>, lang: Lang) -> String {
    match (lang, size) {
        (Lang::En, Some(size)) => format!("Size IT {size}"),
        (Lang::En, None) => "Made to measure".to_owned(),
        (Lang::It, Some(size)) => format!("Taglia {size}"),
        (Lang::It, None) => "Su misura".to_owned(),
    }
}

/// [`size_label`] of a print of several sizes, each one named: "Sizes IT 38-40-42".
pub fn sizes_label(sizes: &[u32], lang: Lang) -> String {
    if let &[size] = sizes {
        return size_label(Some(size), lang);
    }
    let all: Vec<String> = sizes.iter().map(u32::to_string).collect();
    let all = all.join("-");
    match lang {
        Lang::En => format!("Sizes IT {all}"),
        Lang::It => format!("Taglie {all}"),
    }
}

/// The border a facing is sewn to, as its name says it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FacingAt {
    Neckline,
    /// The upper border of a garment without shoulders, or with one.
    Top,
    Armhole,
    Waist,
    /// One the name does not say.
    Border,
}

/// A piece to cut that the garment does not have on the body: the product names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DerivedPiece {
    /// Ring `part`, from 0, of the `parts` of a flounce; `pair`: cut twice, once mirrored.
    Flounce {
        part: u32,
        parts: u32,
        pair: bool,
    },
    /// Part `part`, from 0, of the `parts` of a waistband.
    Band {
        part: u32,
        parts: u32,
    },
    /// Of a border, along one piece; cut in a pair, or once and then maybe on the fold.
    Facing {
        at: FacingAt,
        pair: bool,
        fold: bool,
    },
    /// Behind the buttons of the centre front, along one piece.
    FrontFacing,
    /// The same at the centre back.
    BackFacing,
    /// Of the only pocket.
    PocketBag,
    LeftPocketBag,
    RightPocketBag,
    FlyFacing,
    FlyShield,
    /// The stand of a shirt collar, drawn as half of it on the fold.
    CollarStand,
    /// The collar on that stand, the same.
    Collar,
    /// Part `part`, from 0, of the `parts` of a cuff; `pair`: for both sleeves.
    Cuff {
        part: u32,
        parts: u32,
        pair: bool,
    },
    /// Part `part`, from 0, of the `parts` of the casing of an elastic.
    Casing {
        part: u32,
        parts: u32,
    },
}

impl DerivedPiece {
    /// Writes what it is at the end of `out`: "Waistband 1 of 2", "Neck facing \u{2013} Front".
    /// `of` writes the name of the piece it goes along, for those that say it.
    pub fn write_name(self, out: &mut String, of: impl FnOnce(&mut String), lang: Lang) {
        use std::fmt::Write as _;
        out.push_str(self.kind(lang));
        match self {
            Self::Band { part, parts }
            | Self::Casing { part, parts }
            | Self::Flounce { part, parts, .. }
            | Self::Cuff { part, parts, .. }
                if parts > 1 =>
            {
                let (part, of) = (
                    part + 1,
                    match lang {
                        Lang::En => "of",
                        Lang::It => "di",
                    },
                );
                // Writing to a string does not fail.
                let _ = write!(out, " {part} {of} {parts}");
            }
            Self::Facing { .. } | Self::FrontFacing | Self::BackFacing => {
                out.push_str(" \u{2013} ");
                of(out);
            }
            Self::Band { .. }
            | Self::Casing { .. }
            | Self::Flounce { .. }
            | Self::PocketBag
            | Self::LeftPocketBag
            | Self::RightPocketBag
            | Self::FlyFacing
            | Self::FlyShield
            | Self::CollarStand
            | Self::Collar
            | Self::Cuff { .. } => {}
        }
    }

    /// What it is, without the part or the piece it goes along.
    const fn kind(self, lang: Lang) -> &'static str {
        match lang {
            Lang::En => match self {
                Self::Flounce { .. } => "Flounce",
                Self::Band { .. } => "Waistband",
                Self::Facing { at, .. } => match at {
                    FacingAt::Neckline => "Neck facing",
                    FacingAt::Top => "Top edge facing",
                    FacingAt::Armhole => "Armhole facing",
                    FacingAt::Waist => "Waist facing",
                    FacingAt::Border => "Facing",
                },
                // The name of the garment piece follows: "Button facing – Front".
                Self::FrontFacing | Self::BackFacing => "Button facing",
                Self::PocketBag => "Pocket bag",
                Self::LeftPocketBag => "Left pocket bag",
                Self::RightPocketBag => "Right pocket bag",
                Self::FlyFacing => "Fly facing",
                Self::FlyShield => "Fly guard",
                Self::CollarStand => "Collar stand",
                Self::Collar => "Collar",
                Self::Cuff { .. } => "Cuff",
                Self::Casing { .. } => "Casing",
            },
            Lang::It => match self {
                Self::Flounce { .. } => "Volant",
                Self::Band { .. } => "Cinturino",
                Self::Facing { at, .. } => match at {
                    FacingAt::Neckline => "Paramontura scollo",
                    FacingAt::Top => "Paramontura bordo in alto",
                    FacingAt::Armhole => "Paramontura giro manica",
                    FacingAt::Waist => "Paramontura vita",
                    FacingAt::Border => "Paramontura",
                },
                Self::FrontFacing => "Paramontura davanti",
                Self::BackFacing => "Paramontura dietro",
                Self::PocketBag => "Sacco tasca",
                Self::LeftPocketBag => "Sacco tasca sinistra",
                Self::RightPocketBag => "Sacco tasca destra",
                Self::FlyFacing => "Finta",
                Self::FlyShield => "Controfinta",
                Self::CollarStand => "Listino",
                Self::Collar => "Colletto",
                Self::Cuff { .. } => "Polsino",
                Self::Casing { .. } => "Coulisse",
            },
        }
    }

    /// How many to cut, after the name on the table: ", cut 1 + 1 in fusible interfacing".
    pub const fn copies(self, lang: Lang) -> &'static str {
        match lang {
            Lang::En => match self {
                Self::CollarStand | Self::Collar => {
                    ", cut 2 on the fold + 1 in fusible interfacing"
                }
                Self::Facing { pair: true, .. }
                | Self::Cuff { pair: true, .. }
                | Self::FrontFacing
                | Self::BackFacing => ", cut 2 + 2 in fusible interfacing",
                Self::Facing { fold: true, .. } => ", cut 1 on the fold + 1 in fusible interfacing",
                Self::Band { .. } | Self::Cuff { .. } | Self::Facing { .. } | Self::FlyFacing => {
                    ", cut 1 + 1 in fusible interfacing"
                }
                Self::PocketBag
                | Self::LeftPocketBag
                | Self::RightPocketBag
                | Self::Flounce { pair: true, .. } => ", cut 2",
                Self::FlyShield | Self::Flounce { .. } | Self::Casing { .. } => ", cut 1",
            },
            Lang::It => match self {
                Self::CollarStand | Self::Collar => ", tagliare 2 sulla piega + 1 in tela adesiva",
                Self::Facing { pair: true, .. }
                | Self::Cuff { pair: true, .. }
                | Self::FrontFacing
                | Self::BackFacing => ", tagliare 2 + 2 in tela adesiva",
                Self::Facing { fold: true, .. } => ", tagliare 1 sulla piega + 1 in tela adesiva",
                Self::Band { .. } | Self::Cuff { .. } | Self::Facing { .. } | Self::FlyFacing => {
                    ", tagliare 1 + 1 in tela adesiva"
                }
                Self::PocketBag
                | Self::LeftPocketBag
                | Self::RightPocketBag
                | Self::Flounce { pair: true, .. } => ", tagliare 2",
                Self::FlyShield | Self::Flounce { .. } | Self::Casing { .. } => ", tagliare 1",
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_have_the_mark_of_the_language() {
        let both = |f: fn(f64, Lang) -> String, x: f64| [f(x, Lang::En), f(x, Lang::It)];
        assert_eq!(both(cm, 45.0), ["4.5 cm", "4,5 cm"]);
        assert_eq!(both(cm, 40.2), ["4 cm", "4 cm"]);
        assert_eq!(both(mm, 12.52), ["12.5", "12,5"]);
        assert_eq!(both(mm, f64::NAN), ["?", "?"]);
        assert_eq!(both(metres, 1310.0), ["1.4 m", "1,4 m"]);
        assert_eq!(both(metres, 1_400.000_000_1), ["1.4 m", "1,4 m"]);
        assert_eq!(both(metres, 2000.0), ["2 m", "2 m"]);
        assert_eq!(both(metres, f64::INFINITY), ["?", "?"]);
    }

    #[test]
    fn a_length_is_added_to_what_is_there() {
        let mut out = "v1.0: ".to_owned();
        write_cm(&mut out, 721.0, Lang::It);
        assert_eq!(out, "v1.0: 72,1 cm");
    }

    #[test]
    fn plurals_and_lists() {
        assert_eq!(
            [0, 1, 2].map(|n| pick(n, "seam", "seams")),
            ["seams", "seam", "seams"]
        );
        let all = ["A", "B", "C"];
        let said = |lang| [0, 1, 2, 3].map(|n| list(&all[..n], lang));
        assert_eq!(said(Lang::En), ["", "A", "A and B", "A, B and C"]);
        assert_eq!(said(Lang::It), ["", "A", "A e B", "A, B e C"]);
    }

    #[test]
    fn a_stored_name_has_one_translation() {
        for (i, [en, it]) in STORED_NAMES.iter().enumerate() {
            for stored in [en, it] {
                assert_eq!(shown_name(stored, Lang::En), Some(*en));
                assert_eq!(shown_name(stored, Lang::It), Some(*it));
                let rows = STORED_NAMES.iter().filter(|row| row.contains(stored));
                assert_eq!(rows.count(), 1, "row {i}: {stored}");
            }
        }
        // Of the user: another case, more words, spaces.
        for typed in [
            "",
            "davanti",
            "Davanti 2",
            " Davanti",
            "Front panel",
            "Pezzo 1",
        ] {
            assert_eq!(shown_name(typed, Lang::En), None, "{typed}");
        }
    }

    #[test]
    fn the_names_of_the_derived_pieces() {
        let facing = |at, pair, fold| DerivedPiece::Facing { at, pair, fold };
        let said = |piece: DerivedPiece, lang| {
            let mut out = String::new();
            piece.write_name(&mut out, |out| out.push('X'), lang);
            out + piece.copies(lang)
        };
        for (piece, en, it) in [
            (
                DerivedPiece::Band { part: 0, parts: 1 },
                "Waistband, cut 1 + 1 in fusible interfacing",
                "Cinturino, tagliare 1 + 1 in tela adesiva",
            ),
            (
                DerivedPiece::Band { part: 1, parts: 2 },
                "Waistband 2 of 2, cut 1 + 1 in fusible interfacing",
                "Cinturino 2 di 2, tagliare 1 + 1 in tela adesiva",
            ),
            (
                DerivedPiece::Casing { part: 0, parts: 1 },
                "Casing, cut 1",
                "Coulisse, tagliare 1",
            ),
            (
                DerivedPiece::Casing { part: 1, parts: 2 },
                "Casing 2 of 2, cut 1",
                "Coulisse 2 di 2, tagliare 1",
            ),
            (
                facing(FacingAt::Neckline, true, false),
                "Neck facing \u{2013} X, cut 2 + 2 in fusible interfacing",
                "Paramontura scollo \u{2013} X, tagliare 2 + 2 in tela adesiva",
            ),
            (
                facing(FacingAt::Top, false, true),
                "Top edge facing \u{2013} X, cut 1 on the fold + 1 in fusible interfacing",
                "Paramontura bordo in alto \u{2013} X, tagliare 1 sulla piega + 1 in tela adesiva",
            ),
            (
                facing(FacingAt::Border, false, false),
                "Facing \u{2013} X, cut 1 + 1 in fusible interfacing",
                "Paramontura \u{2013} X, tagliare 1 + 1 in tela adesiva",
            ),
            (
                DerivedPiece::FrontFacing,
                "Button facing \u{2013} X, cut 2 + 2 in fusible interfacing",
                "Paramontura davanti \u{2013} X, tagliare 2 + 2 in tela adesiva",
            ),
            (
                DerivedPiece::LeftPocketBag,
                "Left pocket bag, cut 2",
                "Sacco tasca sinistra, tagliare 2",
            ),
            (
                DerivedPiece::FlyShield,
                "Fly guard, cut 1",
                "Controfinta, tagliare 1",
            ),
        ] {
            assert_eq!([said(piece, Lang::En), said(piece, Lang::It)], [en, it]);
        }
    }

    #[test]
    fn a_size_says_whose_it_is() {
        let both = |sizes: &[u32]| [Lang::En, Lang::It].map(|lang| sizes_label(sizes, lang));
        assert_eq!(both(&[44]), ["Size IT 44", "Taglia 44"]);
        assert_eq!(both(&[38, 44]), ["Sizes IT 38-44", "Taglie 38-44"]);
        assert_eq!(size_label(None, Lang::En), "Made to measure");
        assert_eq!(size_label(None, Lang::It), "Su misura");
    }

    #[test]
    fn the_codes() {
        assert_eq!([Lang::En, Lang::It].map(Lang::code), ["en-GB", "it"]);
    }
}
