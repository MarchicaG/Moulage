//! A content stream written by hand: the operators the print needs, with the numbers in
//! the same few digits every time.
//!
//! Positions are given in mm in a **plane** with y down (the plane of the layout, or the
//! page of the cover) and turned into points here, with y up as the PDF has it: the
//! [`Frame`] is the one place where that happens.

use glam::DVec2;

use super::boxes_meet;
use super::place::{clipped, crosses};
use super::text::{self, CAP_HEIGHT, Font};

/// A sheet with no more than this of lines looks blank, mm.
const SEEN_MM: f64 = 12.0;
/// The white round a word that goes over lines, mm.
const WORD_GROUND_MM: f64 = 0.4;

/// Points in a millimetre: the print is 1:1.
pub const PT_PER_MM: f64 = 72.0 / 25.4;

/// From a plane in mm, y down, to the points of a page, y up.
#[derive(Debug, Clone, Copy)]
pub struct Frame {
    /// Added to a point of the plane to get the point of the page measured from its top
    /// left corner, mm.
    pub shift: DVec2,
    /// Height of the page, mm.
    pub height_mm: f64,
}

impl Frame {
    /// A point of the plane on the page, pt.
    pub fn pt(&self, p: DVec2) -> DVec2 {
        DVec2::new(
            (p.x + self.shift.x) * PT_PER_MM,
            (self.height_mm - (p.y + self.shift.y)) * PT_PER_MM,
        )
    }
}

/// Where the text sits relative to the point it is given.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    /// The baseline starts at the point.
    Left,
    /// The baseline ends at the point.
    Right,
    /// The text is centred on the point, in width and in height of a capital.
    Centre,
}

/// Something drawn, as far as what is under it goes, in the plane.
#[derive(Debug, Clone, Copy)]
pub enum Ink {
    Line([DVec2; 2]),
    /// It fills, more or less, this box.
    Box([DVec2; 2]),
}

impl Ink {
    pub fn meets(self, area: [DVec2; 2]) -> bool {
        match self {
            Self::Line([a, b]) => crosses(a, b, area),
            Self::Box(round) => boxes_meet(round, area),
        }
    }

    /// How much of it is in `area`: of a line, mm; all else counts as much as is needed.
    fn within(self, area: [DVec2; 2]) -> f64 {
        match self {
            Self::Line([a, b]) => clipped(a, b, area).map_or(0.0, |[s, t]| (t - s) * a.distance(b)),
            Self::Box(round) if boxes_meet(round, area) => f64::INFINITY,
            Self::Box(_) => 0.0,
        }
    }
}

/// A content stream under construction.
#[derive(Debug)]
pub struct Canvas {
    pub buf: Vec<u8>,
    pub frame: Frame,
    /// Where to look for something drawn, and how much there was, mm: see [`Canvas::watch`].
    watched: Option<([[DVec2; 2]; 2], f64)>,
    /// What is drawn, while it is noted: see [`Canvas::note_ink`].
    ink: Option<Vec<Ink>>,
    /// The words that wait: see [`Canvas::hold_words`].
    held: Option<Vec<u8>>,
}

impl Canvas {
    pub fn new(frame: Frame) -> Self {
        Self {
            buf: Vec::with_capacity(16 * 1024),
            frame,
            watched: None,
            ink: None,
            held: None,
        }
    }

    /// From here on notes whether anything is drawn in one of the two boxes of the plane.
    pub fn watch(&mut self, boxes: [[DVec2; 2]; 2]) {
        self.watched = Some((boxes, 0.0));
    }

    /// Ends [`Canvas::watch`]: whether something was drawn there that is seen: a bit of a line is not.
    pub fn seen(&mut self) -> bool {
        self.watched.take().is_some_and(|(_, seen)| seen > SEEN_MM)
    }

    /// From here on the words wait for [`Canvas::write_words`]: they go over what is drawn until
    /// then, black, each on a white ground.
    pub fn hold_words(&mut self) {
        self.held.get_or_insert_default();
    }

    /// Writes the words that waited.
    pub fn write_words(&mut self) {
        if let Some(words) = self.held.take() {
            self.buf.extend_from_slice(&words);
        }
    }

    /// From here on notes all that is drawn.
    pub fn note_ink(&mut self) {
        self.ink = Some(Vec::new());
    }

    /// Ends [`Canvas::note_ink`]: what was drawn.
    pub fn take_ink(&mut self) -> Vec<Ink> {
        self.ink.take().unwrap_or_default()
    }

    fn note(&mut self, drawn: Ink) {
        if let Some((boxes, seen)) = &mut self.watched {
            *seen += boxes.iter().map(|&b| drawn.within(b)).fold(0.0, f64::max);
        }
        if let Some(ink) = &mut self.ink {
            ink.push(drawn);
        }
    }

    /// Something that fills, more or less, the box round `points` is drawn.
    fn note_box(&mut self, points: &[DVec2]) {
        let start = [DVec2::INFINITY, DVec2::NEG_INFINITY];
        let grow = |b: [DVec2; 2], p: &DVec2| [b[0].min(*p), b[1].max(*p)];
        let round = points.iter().fold(start, grow);
        self.note(Ink::Box(round));
    }

    /// Writes a number with up to three decimals and no trailing zeros.
    fn num(&mut self, v: f64) {
        use std::io::Write as _;
        let start = self.buf.len();
        // Writing to a vector does not fail.
        let _ = write!(self.buf, "{v:.3}");
        while self.buf.len() > start && self.buf.last() == Some(&b'0') {
            self.buf.pop();
        }
        if self.buf.last() == Some(&b'.') {
            self.buf.pop();
        }
        if &self.buf[start..] == b"-0" || self.buf.len() == start {
            self.buf.truncate(start);
            self.buf.push(b'0');
        }
        self.buf.push(b' ');
    }

    fn op(&mut self, name: &str) {
        self.buf.extend_from_slice(name.as_bytes());
        self.buf.push(b'\n');
    }

    fn point(&mut self, p: DVec2) {
        let q = self.frame.pt(p);
        self.num(q.x);
        self.num(q.y);
    }

    pub fn save(&mut self) {
        self.op("q");
    }

    pub fn restore(&mut self) {
        self.op("Q");
    }

    /// Line width, mm.
    pub fn width_mm(&mut self, mm: f64) {
        self.num(mm * PT_PER_MM);
        self.op("w");
    }

    /// Dashes of `on` and `off` mm; `None`: continuous.
    pub fn dash_mm(&mut self, dash: Option<[f64; 2]>) {
        match dash {
            Some([on, off]) => {
                self.buf.push(b'[');
                self.num(on * PT_PER_MM);
                self.num(off * PT_PER_MM);
                self.buf.extend_from_slice(b"] 0 d\n");
            }
            None => self.op("[] 0 d"),
        }
    }

    /// Dash and dot, the line of a fold: `[dash, gap, dot, gap]` mm, with round caps the dot
    /// is a point as wide as the line.
    pub fn dash_dot_mm(&mut self, d: [f64; 4]) {
        self.buf.push(b'[');
        for mm in d {
            self.num(mm * PT_PER_MM);
        }
        self.buf.extend_from_slice(b"] 0 d\n");
    }

    /// Any dashes, mm, drawn and gap in turn (M5-T09: the line of a size); empty: continuous.
    pub fn dashes_mm(&mut self, d: &[f64]) {
        self.buf.push(b'[');
        for &mm in d {
            self.num(mm * PT_PER_MM);
        }
        self.buf.extend_from_slice(b"] 0 d\n");
    }

    pub fn stroke_gray(&mut self, gray: f64) {
        self.num(gray);
        self.op("G");
    }

    pub fn fill_gray(&mut self, gray: f64) {
        self.num(gray);
        self.op("g");
    }

    pub fn round_caps(&mut self) {
        self.op("1 J 1 j");
    }

    pub fn butt_caps(&mut self) {
        self.op("0 J 0 j");
    }

    /// A line.
    pub fn line(&mut self, a: DVec2, b: DVec2) {
        self.note(Ink::Line([a, b]));
        self.point(a);
        self.op("m");
        self.point(b);
        self.op("l S");
    }

    /// A polyline moved by `offset`, stroked, as the runs of consecutive points that are
    /// finite and for which `keep(a, b)` is true of the segment from the one to the next
    /// (both moved): a part that is not on the page need not be in the stream. A gap
    /// starts a new subpath.
    pub fn polyline(
        &mut self,
        points: &[DVec2],
        offset: DVec2,
        keep: impl Fn(DVec2, DVec2) -> bool,
    ) {
        let mut open = false;
        let mut any = false;
        for w in points.windows(2) {
            let (a, b) = (w[0] + offset, w[1] + offset);
            if !(a.is_finite() && b.is_finite() && keep(a, b)) {
                open = false;
                continue;
            }
            if !open {
                self.point(a);
                self.op("m");
                open = true;
            }
            self.note(Ink::Line([a, b]));
            self.point(b);
            self.op("l");
            any = true;
        }
        if any {
            self.op("S");
        }
    }

    /// The outline of the rectangle with corners `a` and `b` (any two opposite ones).
    #[allow(clippy::many_single_char_names)]
    pub fn rect(&mut self, a: DVec2, b: DVec2, op: &str) {
        // A clip draws nothing.
        if !op.starts_with('W') {
            self.note_box(&[a, b]);
        }
        let (p, q) = (self.frame.pt(a), self.frame.pt(b));
        let (x, y) = (p.x.min(q.x), p.y.min(q.y));
        self.num(x);
        self.num(y);
        self.num((p.x - q.x).abs());
        self.num((p.y - q.y).abs());
        self.op("re");
        self.op(op);
    }

    /// Clips what follows to the rectangle with corners `a` and `b`.
    pub fn clip_rect(&mut self, a: DVec2, b: DVec2) {
        self.rect(a, b, "W n");
    }

    /// The outline of the circle of radius `r` mm about `centre`, stroked: four Bézier arcs.
    pub fn circle(&mut self, centre: DVec2, r: f64) {
        self.note_box(&[centre - r, centre + r]);
        // The control points of a quarter circle, at this share of the radius.
        let k = 0.552_284_749_830_793_4 * r;
        let p = |x: f64, y: f64| centre + DVec2::new(x, y);
        self.point(p(r, 0.0));
        self.op("m");
        for [a, b, end] in [
            [p(r, k), p(k, r), p(0.0, r)],
            [p(-k, r), p(-r, k), p(-r, 0.0)],
            [p(-r, -k), p(-k, -r), p(0.0, -r)],
            [p(k, -r), p(r, -k), p(r, 0.0)],
        ] {
            self.point(a);
            self.point(b);
            self.point(end);
            self.op("c");
        }
        self.op("h S");
    }

    /// A filled triangle.
    pub fn triangle(&mut self, a: DVec2, b: DVec2, c: DVec2) {
        self.note_box(&[a, b, c]);
        self.point(a);
        self.op("m");
        self.point(b);
        self.op("l");
        self.point(c);
        self.op("l f");
    }

    /// A filled quadrilateral.
    pub fn quad(&mut self, q: [DVec2; 4]) {
        self.note_box(&q);
        self.point(q[0]);
        self.op("m");
        for p in &q[1..] {
            self.point(*p);
            self.op("l");
        }
        self.op("h f");
    }

    /// An arrow head of length `len` mm and half-width `half` mm at `tip`, pointing along
    /// `dir`.
    pub fn arrow_head(&mut self, tip: DVec2, dir: DVec2, len: f64, half: f64) {
        let side = DVec2::new(-dir.y, dir.x);
        let back = tip - dir * len;
        self.triangle(tip, back + side * half, back - side * half);
    }

    /// Text, `size` pt, along the direction `angle` (radians, counter-clockwise as seen
    /// on the page), placed at `at` of the plane as `align` says.
    pub fn text(&mut self, font: Font, size: f64, at: DVec2, align: Align, angle: f64, s: &str) {
        if s.is_empty() || !at.is_finite() {
            return;
        }
        let (sin, cos) = angle.sin_cos();
        let w = text::width(font, size, s);
        let c = self.frame.pt(at);
        let (along, up) = match align {
            Align::Left => (0.0, 0.0),
            Align::Right => (-w, 0.0),
            Align::Centre => (-w / 2.0, -CAP_HEIGHT * size / 2.0),
        };
        let start = DVec2::new(c.x + along * cos - up * sin, c.y + along * sin + up * cos);
        // The plane has y down.
        let from = at + (start - c) * DVec2::new(1.0, -1.0) / PT_PER_MM;
        let to = from + DVec2::new(cos, -sin) * w / PT_PER_MM;
        self.note(Ink::Line([from, to]));
        let held = self.held.take();
        let drawn = held.map(|words| std::mem::replace(&mut self.buf, words));
        if drawn.is_some() {
            let up = DVec2::new(-sin, -cos) * CAP_HEIGHT * size / PT_PER_MM;
            let along = DVec2::new(cos, -sin) * WORD_GROUND_MM;
            let across = up.normalize_or_zero() * WORD_GROUND_MM;
            let (low, high) = (-across, up + across);
            self.fill_gray(1.0);
            self.quad([
                from - along + low,
                to + along + low,
                to + along + high,
                from - along + high,
            ]);
            self.fill_gray(0.0);
        }
        self.op("BT");
        self.buf.push(b'/');
        self.buf.extend_from_slice(font.resource());
        self.buf.push(b' ');
        self.num(size);
        self.op("Tf");
        for v in [cos, sin, -sin, cos, start.x, start.y] {
            self.num(v);
        }
        self.op("Tm");
        text::literal(s, &mut self.buf);
        self.op(" Tj");
        self.op("ET");
        if let Some(drawn) = drawn {
            self.held = Some(std::mem::replace(&mut self.buf, drawn));
        }
    }
}
