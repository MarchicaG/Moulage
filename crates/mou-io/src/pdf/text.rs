//! Text for the standard fonts: the bytes of `WinAnsi` and the widths of Helvetica.
//!
//! The PDF uses `Helvetica` and `Helvetica-Bold`, two of the fourteen fonts every reader
//! has, with `WinAnsiEncoding`: nothing is embedded. `WinAnsi` is Latin-1 plus a few
//! punctuation marks, so the accents of Italian are one byte each.

use std::borrow::Cow;

use crate::lang::Lang;

/// A font of the PDF.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Font {
    Regular,
    Bold,
}

impl Font {
    /// The name of the font in the resources of a page.
    pub const fn resource(self) -> &'static [u8] {
        match self {
            Self::Regular => b"F1",
            Self::Bold => b"F2",
        }
    }
}

/// Height of a capital letter as a fraction of the size of the font.
pub const CAP_HEIGHT: f64 = 0.718;

/// The byte of `c` in `WinAnsi`, if it has a place there.
fn encode(c: char) -> Option<u8> {
    Some(match c {
        ' '..='~' | '\u{A0}'..='\u{FF}' => u8::try_from(u32::from(c)).ok()?,
        '\u{20AC}' => 0x80,
        '\u{2026}' => 0x85,
        '\u{160}' => 0x8A,
        '\u{152}' => 0x8C,
        '\u{17D}' => 0x8E,
        '\u{2018}' => 0x91,
        '\u{2019}' => 0x92,
        '\u{201C}' => 0x93,
        '\u{201D}' => 0x94,
        '\u{2022}' => 0x95,
        '\u{2013}' => 0x96,
        '\u{2014}' => 0x97,
        '\u{2122}' => 0x99,
        '\u{161}' => 0x9A,
        '\u{153}' => 0x9C,
        '\u{17E}' => 0x9E,
        '\u{178}' => 0x9F,
        '\t' | '\n' | '\r' => b' ',
        _ => return None,
    })
}

/// The byte of `c` in `WinAnsi`; a character with no place there is a question mark.
/// ([`legible`] is applied first to a whole text, so that this is rare.)
pub fn win_ansi(c: char) -> u8 {
    encode(c).unwrap_or(b'?')
}

/// The Latin letters of U+0100 to U+017F as the plain letter they are made of.
const LATIN_EXTENDED_A: &[u8; 128] = b"AaAaAaCcCcCcCcDd\
DdEeEeEeEeEeGgGg\
GgGgHhHhIiIiIiIi\
IiIiJjKkkLlLlLlL\
lLlNnNnNnnNnOoOo\
OoOoRrRrRrSsSsSs\
SsTtTtTtUuUuUuUu\
UuUuWwYyYZzZzZzs";

/// What a character with no place in `WinAnsi` is written as: the letter it is made of
/// (an accent, a stroke, a ligature), or `None` when there is no honest equivalent.
fn fold(c: char) -> Option<&'static str> {
    Some(match c {
        '\u{132}' => "IJ",
        '\u{133}' => "ij",
        '\u{DF}' | '\u{1E9E}' => "ss",
        '\u{218}' => "S",
        '\u{219}' => "s",
        '\u{21A}' => "T",
        '\u{21B}' => "t",
        '\u{201A}' => ",",
        '\u{201E}' => "\"",
        '\u{2010}'..='\u{2012}' | '\u{2212}' => "-",
        _ => return None,
    })
}

/// The plain letter of a Latin letter of U+0100 to U+017F.
fn latin_extended_a(c: char) -> Option<char> {
    let i = usize::try_from(u32::from(c).checked_sub(0x100)?).ok()?;
    LATIN_EXTENDED_A.get(i).map(|&b| char::from(b))
}

/// The name of a piece with nothing legible in it (all of it in another script).
pub const fn nameless(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "Piece",
        Lang::It => "Pezzo",
    }
}

/// Whether what comes after `before` is a name: the start of the text, or after the "with" of the
/// lists of the cover.
fn before_name(before: &str, lang: Lang) -> bool {
    let with = match lang {
        Lang::En => "with",
        Lang::It => "con",
    };
    before.is_empty()
        || before
            .strip_suffix(with)
            .is_some_and(|b| b.is_empty() || b.ends_with(' '))
}

/// `text` with only what `WinAnsi` can write. An accent or a Latin letter that is not in it is
/// written as the plain letter (`ł` as `l`, `ĳ` as `ij`). A character of another script
/// (Cyrillic, Chinese, an emoji) has no equivalent: a run of them is left out, except where it
/// is a name (at the start of the text or after "with", as in the lists of the cover), where it is
/// written as [`nameless`] so that the name is not a row of question marks or nothing.
pub fn legible(text: &str, lang: Lang) -> Cow<'_, str> {
    written(text, Some(lang))
}

/// [`legible`]; with no language, every run with no equivalent is left out: names are made
/// legible before they come to a sentence, so only the text of a language needs one.
fn written(text: &str, lang: Option<Lang>) -> Cow<'_, str> {
    let named = |out: &mut String| {
        if let Some(lang) = lang.filter(|&lang| before_name(out.trim_end(), lang)) {
            if !out.is_empty() && !out.ends_with(' ') {
                out.push(' ');
            }
            out.push_str(nameless(lang));
        }
    };
    if text.chars().all(|c| encode(c).is_some()) {
        return Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len());
    // In a run of characters with no equivalent (and the spaces among them).
    let mut dropping = false;
    // A run has just ended: the next word needs a space before it.
    let mut gap = false;
    for c in text.chars() {
        let plain = if encode(c).is_some() {
            None
        } else if let Some(plain) = fold(c) {
            Some(Cow::Borrowed(plain))
        } else {
            latin_extended_a(c).map(|l| Cow::Owned(l.to_string()))
        };
        if plain.is_none() && encode(c).is_none() {
            // Combining accents go with their letter and say nothing alone.
            if !('\u{300}'..='\u{36F}').contains(&c) {
                dropping = true;
            }
            continue;
        }
        if dropping && c.is_whitespace() {
            continue;
        }
        if dropping {
            dropping = false;
            named(&mut out);
            gap = true;
        }
        if gap && c.is_alphanumeric() && !out.ends_with(' ') && !out.is_empty() {
            out.push(' ');
        }
        gap = false;
        match plain {
            Some(p) => out.push_str(&p),
            None => out.push(c),
        }
    }
    if dropping {
        named(&mut out);
    }
    Cow::Owned(out.trim_end().to_owned())
}

/// Widths of the characters ` ` to `~` of Helvetica, in thousandths of the size.
const REGULAR: [u16; 95] = [
    278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556, 556,
    556, 556, 556, 556, 556, 556, 556, 278, 278, 584, 584, 584, 556, 1015, 667, 667, 722, 722, 667,
    611, 778, 722, 278, 500, 667, 556, 833, 722, 778, 667, 778, 722, 667, 611, 722, 667, 944, 667,
    667, 611, 278, 278, 278, 469, 556, 333, 556, 556, 500, 556, 556, 278, 556, 556, 222, 222, 500,
    222, 833, 556, 556, 556, 556, 333, 500, 278, 556, 500, 722, 500, 500, 500, 334, 260, 334, 584,
];

/// Widths of the characters ` ` to `~` of Helvetica-Bold.
const BOLD: [u16; 95] = [
    278, 333, 474, 556, 556, 889, 722, 238, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556, 556,
    556, 556, 556, 556, 556, 556, 556, 333, 333, 584, 584, 584, 611, 975, 722, 722, 722, 722, 667,
    611, 778, 722, 278, 556, 722, 611, 833, 722, 778, 667, 778, 722, 667, 611, 722, 667, 944, 667,
    667, 611, 333, 278, 333, 584, 556, 333, 556, 611, 556, 611, 556, 333, 611, 611, 278, 278, 556,
    278, 889, 611, 611, 611, 611, 389, 556, 333, 611, 556, 778, 556, 556, 500, 389, 280, 389, 584,
];

/// The ASCII letter an accented one is made of, if it is one.
const fn base_letter(byte: u8) -> Option<u8> {
    Some(match byte {
        0x8A => b'S',
        0x9A => b's',
        0x8E => b'Z',
        0x9E => b'z',
        0xC0..=0xC5 => b'A',
        0xC7 => b'C',
        0xC8..=0xCB => b'E',
        0xCC..=0xCF => b'I',
        0xD1 => b'N',
        0xD2..=0xD6 | 0xD8 => b'O',
        0xD9..=0xDC => b'U',
        0x9F | 0xDD => b'Y',
        0xE0..=0xE5 => b'a',
        0xE7 => b'c',
        0xE8..=0xEB => b'e',
        0xEC..=0xEF => b'i',
        0xF1 => b'n',
        0xF2..=0xF6 | 0xF8 => b'o',
        0xF9..=0xFC => b'u',
        0xFD | 0xFF => b'y',
        _ => return None,
    })
}

/// Width of a `WinAnsi` byte, thousandths of the size. An accented letter is as wide as its
/// letter; what has no entry here is as wide as a digit.
fn byte_width(font: Font, byte: u8) -> u16 {
    let table = match font {
        Font::Regular => &REGULAR,
        Font::Bold => &BOLD,
    };
    // The dashes: Helvetica's en dash is as wide as a digit, the em dash as the size.
    if byte == 0x97 {
        return 1000;
    }
    let ascii = base_letter(byte).unwrap_or(byte);
    if (b' '..=b'~').contains(&ascii) {
        table[usize::from(ascii - b' ')]
    } else {
        556
    }
}

/// Width of `text` set in `font` at `size` pt, pt.
pub fn width(font: Font, size: f64, text: &str) -> f64 {
    let thousandths: u32 = written(text, None)
        .chars()
        .map(|c| u32::from(byte_width(font, win_ansi(c))))
        .sum();
    f64::from(thousandths) * size / 1000.0
}

/// `text` as a literal string of a content stream: in parentheses, every byte that is not
/// plain ASCII or is special written as an octal escape, so the stream stays readable by
/// tools that do not know the encoding.
pub fn literal(text: &str, out: &mut Vec<u8>) {
    out.push(b'(');
    for c in written(text, None).chars() {
        let byte = win_ansi(c);
        match byte {
            b'(' | b')' | b'\\' => {
                out.push(b'\\');
                out.push(byte);
            }
            b' '..=b'~' => out.push(byte),
            _ => {
                out.push(b'\\');
                out.push(b'0' + (byte >> 6));
                out.push(b'0' + ((byte >> 3) & 7));
                out.push(b'0' + (byte & 7));
            }
        }
    }
    out.push(b')');
}

/// Breaks `text` into lines no wider than `max_pt` at spaces; a word wider than that stays
/// on a line of its own.
pub fn wrap(font: Font, size: f64, max_pt: f64, text: &str) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        let joined = if line.is_empty() {
            word.to_owned()
        } else {
            format!("{line} {word}")
        };
        if line.is_empty() || width(font, size, &joined) <= max_pt {
            line = joined;
        } else {
            lines.push(std::mem::take(&mut line));
            word.clone_into(&mut line);
        }
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}
