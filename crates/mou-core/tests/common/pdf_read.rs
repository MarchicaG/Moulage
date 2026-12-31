//! A minimal reader of the content streams of the PDF of `mou-io` (M3-T07, review of M2 case
//! 4): the streams are not compressed, so each page is read as the operators it is written
//! with, and gives back the polylines it draws with the current transformation applied, in
//! millimetres on the paper (origin at the top left, y down), with their width and dash. The
//! cutting line is the continuous one of 0.35 mm, the seam line the dashed one.
//!
//! Not a PDF reader: only what `mou-io` writes (`q Q cm w d G g m l re S f W n BT ET Tm Tj`),
//! pages found by their streams, the cover first.
#![allow(dead_code, clippy::many_single_char_names)]

use glam::DVec2;

/// Points in a millimetre.
pub const PT: f64 = 72.0 / 25.4;
/// The width of the cutting line, mm.
pub const CUT_MM: f64 = 0.35;

/// A stroked path: one subpath.
#[derive(Clone, Debug)]
pub struct Path {
    /// Points on the paper, mm, y down from the top.
    pub pts: Vec<DVec2>,
    pub width_mm: f64,
    pub dashed: bool,
    /// The dash array, mm (empty: continuous).
    pub dash_mm: Vec<f64>,
    pub gray: f64,
    /// Written with `re`: the four corners and back.
    pub rect: bool,
    /// Has a Bézier curve (`c`): only its end points are in `pts`.
    pub curved: bool,
}

impl Path {
    /// The length of the polyline, mm.
    pub fn length(&self) -> f64 {
        self.pts.windows(2).map(|w| w[0].distance(w[1])).sum()
    }

    /// The cutting line: continuous and 0.35 mm wide, black.
    pub fn is_cut(&self) -> bool {
        !self.dashed && !self.rect && (self.width_mm - CUT_MM).abs() < 1e-3 && self.gray == 0.0
    }

    /// The seam line of a piece (not a fold or a leg of a dart): dashed, black, 0.2 mm, more
    /// than two points.
    pub fn is_seam(&self) -> bool {
        self.dashed && self.gray == 0.0 && (self.width_mm - 0.2).abs() < 1e-3 && self.pts.len() > 2
    }
}

/// A page: what it strokes and the text it shows.
#[derive(Clone, Debug, Default)]
pub struct Page {
    pub paths: Vec<Path>,
    pub texts: Vec<String>,
    /// The same texts, with where they are.
    pub written: Vec<Written>,
    /// The white rectangles under words, least and most corner, mm.
    pub grounds: Vec<[DVec2; 2]>,
}

/// A text where it is on the paper.
#[derive(Clone, Debug, PartialEq)]
pub struct Written {
    pub text: String,
    /// The start of its base line, mm, y down.
    pub at: DVec2,
    /// The unit direction it reads along, y down.
    pub along: DVec2,
    pub size_pt: f64,
    pub bold: bool,
}

impl Written {
    /// About how long it is, mm: a table of the widths of Helvetica, in thousandths of the size.
    pub fn len_mm(&self) -> f64 {
        let of = |c: char| match c {
            'i' | 'j' | 'l' | ' ' | ',' | '.' | ':' | 'I' | 't' | 'f' | '(' | ')' | '\'' => 278.0,
            'r' | '-' => 340.0,
            'm' | 'M' => 850.0,
            c if c.is_ascii_uppercase() => 700.0,
            _ => 556.0,
        };
        self.text.chars().map(of).sum::<f64>() / 1000.0 * self.size_pt / PT
    }

    /// The box of its letters, from the base line to the height of a capital.
    pub fn corners(&self) -> [DVec2; 4] {
        let (along, up) = (
            self.along * self.len_mm(),
            DVec2::new(self.along.y, -self.along.x) * 0.718 * self.size_pt / PT,
        );
        [self.at, self.at + along, self.at + along + up, self.at + up]
    }
}

/// A PDF read: the cover first, then one page per sheet.
#[derive(Clone, Debug)]
pub struct Pdf {
    /// The size of the paper of the sheets, mm.
    pub paper_mm: DVec2,
    /// That of the cover.
    pub cover_mm: DVec2,
    pub pages: Vec<Page>,
    /// `/Type /Page` objects in the file.
    pub page_objects: usize,
}

#[derive(Clone)]
struct State {
    ctm: [f64; 6],
    width: f64,
    dashed: bool,
    dash: Vec<f64>,
    gray: f64,
    fill: f64,
}

enum Tok {
    Num(f64),
    Str(String),
    Op(String),
}

fn latin1(bytes: &[u8]) -> String {
    bytes.iter().map(|&b| char::from(b)).collect()
}

fn tokens(stream: &str) -> Vec<Tok> {
    let b: Vec<char> = stream.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c.is_whitespace() {
            i += 1;
        } else if c == '(' {
            let mut s = String::new();
            i += 1;
            while b[i] != ')' {
                if b[i] == '\\' {
                    if b[i + 1].is_ascii_digit() {
                        let d = |k: usize| u32::from(b[i + k]) - u32::from('0');
                        let v = d(1) * 64 + d(2) * 8 + d(3);
                        s.push(char::from_u32(v).expect("a char"));
                        i += 4;
                    } else {
                        s.push(b[i + 1]);
                        i += 2;
                    }
                } else {
                    s.push(b[i]);
                    i += 1;
                }
            }
            i += 1;
            out.push(Tok::Str(s));
        } else if c == '[' || c == ']' {
            out.push(Tok::Op(c.to_string()));
            i += 1;
        } else if c == '/' {
            // A name: skipped as an operator of its own.
            let start = i;
            i += 1;
            while i < b.len() && !b[i].is_whitespace() {
                i += 1;
            }
            out.push(Tok::Op(b[start..i].iter().collect()));
        } else {
            let start = i;
            while i < b.len() && !b[i].is_whitespace() && !"[]()".contains(b[i]) {
                i += 1;
            }
            let word: String = b[start..i].iter().collect();
            match word.parse::<f64>() {
                Ok(v) => out.push(Tok::Num(v)),
                Err(_) => out.push(Tok::Op(word)),
            }
        }
    }
    out
}

fn apply(m: &[f64; 6], x: f64, y: f64) -> (f64, f64) {
    (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5])
}

/// The matrix of `a` (the operand of a `cm`) followed by `m`.
fn concat(a: &[f64; 6], m: &[f64; 6]) -> [f64; 6] {
    [
        a[0] * m[0] + a[1] * m[2],
        a[0] * m[1] + a[1] * m[3],
        a[2] * m[0] + a[3] * m[2],
        a[2] * m[1] + a[3] * m[3],
        a[4] * m[0] + a[5] * m[2] + m[4],
        a[4] * m[1] + a[5] * m[3] + m[5],
    ]
}

// One arm for each operator of the page.
#[allow(clippy::too_many_lines)]
fn read_page(stream: &str, height_mm: f64) -> Page {
    let mut page = Page::default();
    let mut state = State {
        ctm: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
        width: 1.0,
        dashed: false,
        dash: Vec::new(),
        gray: 0.0,
        fill: 0.0,
    };
    let mut stack: Vec<State> = Vec::new();
    // Points, written with `re`, has a curve.
    let mut subpaths: Vec<(Vec<DVec2>, bool, bool)> = Vec::new();
    let mut operands: Vec<f64> = Vec::new();
    let mut last_string: Option<String> = None;
    let (mut font, mut font_name) = ((false, 0.0), String::new());
    let mut text_at = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
    let mut dash_open = false;
    let mut dash_values: Vec<f64> = Vec::new();
    let to_mm = |s: &State, x: f64, y: f64| {
        let (x, y) = apply(&s.ctm, x, y);
        DVec2::new(x / PT, height_mm - y / PT)
    };
    for tok in tokens(stream) {
        match tok {
            Tok::Num(v) => {
                if dash_open {
                    dash_values.push(v);
                } else {
                    operands.push(v);
                }
            }
            Tok::Str(s) => last_string = Some(s),
            Tok::Op(op) => {
                let n = operands.len();
                match op.as_str() {
                    "[" => {
                        dash_open = true;
                        dash_values.clear();
                    }
                    "]" => {
                        dash_open = false;
                        // The array is followed by its phase and `d`.
                        state.dashed = dash_values.iter().any(|&v| v > 0.0);
                        state.dash = dash_values.iter().map(|v| v / PT).collect();
                    }
                    "q" => stack.push(state.clone()),
                    "Q" => state = stack.pop().expect("a balanced q Q"),
                    "cm" => {
                        let a: [f64; 6] = operands[n - 6..].try_into().expect("six numbers");
                        state.ctm = concat(&a, &state.ctm);
                    }
                    "w" => state.width = operands[n - 1] * state.ctm[0].hypot(state.ctm[1]),
                    "G" => state.gray = operands[n - 1],
                    "g" => state.fill = operands[n - 1],
                    "m" => subpaths.push((
                        vec![to_mm(&state, operands[n - 2], operands[n - 1])],
                        false,
                        false,
                    )),
                    "c" => {
                        let p = to_mm(&state, operands[n - 2], operands[n - 1]);
                        let open = subpaths.last_mut().expect("a path is open");
                        open.0.push(p);
                        open.2 = true;
                    }
                    "l" => {
                        let p = to_mm(&state, operands[n - 2], operands[n - 1]);
                        subpaths.last_mut().expect("a path is open").0.push(p);
                    }
                    "re" => {
                        let (x, y) = (operands[n - 4], operands[n - 3]);
                        let (w, h) = (operands[n - 2], operands[n - 1]);
                        let pts = [(x, y), (x + w, y), (x + w, y + h), (x, y + h), (x, y)]
                            .map(|(x, y)| to_mm(&state, x, y))
                            .to_vec();
                        subpaths.push((pts, true, false));
                    }
                    "S" => {
                        for (pts, rect, curved) in subpaths.drain(..) {
                            page.paths.push(Path {
                                pts,
                                width_mm: state.width / PT,
                                dashed: state.dashed,
                                dash_mm: state.dash.clone(),
                                gray: state.gray,
                                rect,
                                curved,
                            });
                        }
                    }
                    "f" => {
                        let white = state.fill.to_bits() == 1.0_f64.to_bits();
                        let rects = subpaths.drain(..).filter(|(_, rect, _)| white && *rect);
                        page.grounds.extend(rects.map(|(pts, ..)| {
                            let of = |f: fn(DVec2, DVec2) -> DVec2| pts.iter().copied().reduce(f);
                            [of(DVec2::min), of(DVec2::max)].map(|p| p.expect("four corners"))
                        }));
                    }
                    "n" => subpaths.clear(),
                    "Tf" => font = (font_name == "F2", operands[n - 1]),
                    "Tm" => text_at = operands[n - 6..].try_into().expect("six numbers"),
                    name if name.starts_with('/') => name[1..].clone_into(&mut font_name),
                    "Tj" => {
                        if let Some(s) = last_string.take() {
                            let at = to_mm(&state, text_at[4], text_at[5]);
                            let to =
                                to_mm(&state, text_at[4] + text_at[0], text_at[5] + text_at[1]);
                            page.written.push(Written {
                                text: s.clone(),
                                at,
                                along: (to - at).normalize_or_zero(),
                                size_pt: font.1,
                                bold: font.0,
                            });
                            page.texts.push(s);
                        }
                    }
                    _ => {}
                }
                if !matches!(op.as_str(), "[" | "]") {
                    operands.clear();
                }
            }
        }
    }
    page
}

/// Reads the PDF.
///
/// # Panics
/// If it is not a file of `mou-io`.
pub fn read(bytes: &[u8]) -> Pdf {
    let text = latin1(bytes);
    // The cover and the sheets are not on the same paper: each page has its box before it.
    let box_of = |page: &str| {
        let at = page.rfind("/MediaBox").expect("a media box");
        let media: Vec<f64> = page[at..]
            .split(['[', ']'])
            .nth(1)
            .expect("the box")
            .split_whitespace()
            .map(|n| n.parse().expect("a number"))
            .collect();
        DVec2::new(media[2] / PT, media[3] / PT)
    };
    let mut streams = Vec::new();
    let mut rest = text.as_str();
    while let Some(at) = rest.find("\nstream\n") {
        let body = &rest[at + 8..];
        let end = body.find("\nendstream").expect("an end of stream");
        let before = &text[..text.len() - rest.len() + at];
        let paper = box_of(before);
        streams.push((&body[..end], paper));
        rest = &body[end..];
    }
    Pdf {
        paper_mm: streams.last().expect("a page").1,
        cover_mm: streams[0].1,
        pages: streams.iter().map(|(s, mm)| read_page(s, mm.y)).collect(),
        page_objects: text.matches("/Type /Page\n").count() + text.matches("/Type /Page ").count(),
    }
}
