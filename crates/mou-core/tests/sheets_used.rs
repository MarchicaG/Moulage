//! The A4 sheets of the reference garments (D153): every sheet that is printed is needed, and
//! nothing is lost with those that are not; and for every document, in both languages, one size and
//! three nested, that a sheet with nothing drawn on it says that it is the middle of a piece, and
//! no name is cut by the edge of one.
//!
//! The nine garments of `tests/golden` at the sizes 38, 44 and 54, from the engine: the
//! preview and the PDF.
//!
//! - every point of the cutting line and of the seam line, and of the segments between them,
//!   is on at least one sheet that is printed;
//! - no printed sheet has only what is on the others too;
//! - the sheets of the preview, the pages of the file and the number on the cover are as many;
//! - the name of every piece is whole on every sheet that shows some of it, and on one at
//!   least.

#[path = "common/documents.rs"]
mod documents;
#[path = "common/lang.rs"]
mod lang;

use glam::DVec2;
use mou_core::{
    Command, Engine, GestureId, Lang, Mode, PagesView, Paper, PatternView, Span, UiUpdate,
};
use mou_pattern::sheet::{LINE_REACH_MM, Paper as SheetPaper};

const GARMENTS: [&str; 9] = [
    "gonna",
    "corpetto",
    "gonna-piega",
    "corpetto-piega",
    "gonna-ruota",
    "gonna-guidata",
    "corpetto-manica",
    "abito",
    "abito-monospalla",
];
const SIZES: [u32; 3] = [38, 44, 54];
const PT: f64 = 72.0 / 25.4;
/// Between two samples of a line, mm.
const LINE_STEP_MM: f64 = 0.2;
/// Between two samples inside a piece, mm.
const INNER_STEP_MM: f64 = 4.0;

struct Print {
    table: PatternView,
    pages: PagesView,
    geometry: Vec<f32>,
    pdf: String,
}

fn print(name: &str, size: u32) -> Print {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/golden")
        .join(name)
        .join("project.json");
    let json = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let mut engine = Engine::new();
    lang::italian(&mut engine);
    engine.submit(Command::LoadDocument { json });
    engine.submit(Command::ApplySize {
        size,
        gesture: GestureId(1),
    });
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES, "{name}");
    engine.submit(Command::PreviewPrint {
        paper: Some(Paper::A4),
        sizes: Box::default(),
    });
    assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES, "{name}");
    engine.mark_all_dirty();
    engine.process();
    let json = engine.write_update_json().expect("an update").to_owned();
    let update: UiUpdate = serde_json::from_str(&json).expect("an update");
    let table = update.pattern.expect("the table");
    let pages = table.pages.clone().expect("the preview");
    let geometry = engine.pattern_geometry().to_vec();
    engine.submit(Command::ExportPdf {
        paper: Paper::A4,
        title: None,
        sizes: Box::default(),
    });
    engine.process();
    let pdf = engine
        .take_export()
        .iter()
        .map(|&b| char::from(b))
        .collect();
    Print {
        table,
        pages,
        geometry,
        pdf,
    }
}

/// The contents of the pages, the cover first.
fn streams(pdf: &str) -> Vec<&str> {
    pdf.split("\nstream\n")
        .skip(1)
        .map(|s| s.split("\nendstream").next().unwrap_or(s))
        .collect()
}

fn dvec(p: [f32; 2]) -> DVec2 {
    DVec2::new(f64::from(p[0]), f64::from(p[1]))
}

/// Samples along the closed line `ring`.
fn along(ring: &[DVec2]) -> Vec<DVec2> {
    let mut out = Vec::new();
    for w in ring.windows(2) {
        let len = w[0].distance(w[1]);
        let mut t = 0.0;
        while t < len {
            out.push(w[0].lerp(w[1], t / len));
            t += LINE_STEP_MM;
        }
    }
    out
}

/// Samples of the inside of `ring`, on a grid.
fn within(ring: &[DVec2]) -> Vec<DVec2> {
    let [low, high] = ring
        .iter()
        .fold([ring[0]; 2], |b, &p| [b[0].min(p), b[1].max(p)]);
    let mut out = Vec::new();
    let mut y = low.y;
    while y < high.y {
        let mut xs: Vec<f64> = ring
            .windows(2)
            .filter(|w| (w[0].y <= y) != (w[1].y <= y))
            .map(|w| w[0].x + (y - w[0].y) / (w[1].y - w[0].y) * (w[1].x - w[0].x))
            .collect();
        xs.sort_by(f64::total_cmp);
        for pair in xs.as_chunks::<2>().0 {
            let mut x = pair[0];
            while x < pair[1] {
                out.push(DVec2::new(x, y));
                x += INNER_STEP_MM;
            }
        }
        y += INNER_STEP_MM;
    }
    out
}

/// The white grounds of the names on a page: smallest and largest corner on the paper, mm
/// from the top left.
fn grounds(stream: &str, height_mm: f64) -> Vec<[DVec2; 2]> {
    let tokens: Vec<&str> = stream.split_whitespace().collect();
    tokens
        .windows(6)
        .filter(|w| w[4] == "re" && w[5] == "f")
        .map(|w| {
            let v: Vec<f64> = w[..4]
                .iter()
                .map(|t| t.parse::<f64>().expect("a number") / PT)
                .collect();
            [
                DVec2::new(v[0], height_mm - v[1] - v[3]),
                DVec2::new(v[0] + v[2], height_mm - v[1]),
            ]
        })
        .collect()
}

#[test]
fn every_sheet_is_needed_and_nothing_is_lost() {
    let paper = SheetPaper::A4Tiled;
    for name in GARMENTS {
        for size in SIZES {
            let what = format!("{name} {size}");
            let p = print(name, size);
            assert!(p.pages.blocked.is_none(), "{what}");
            let sheets: Vec<[DVec2; 2]> = p
                .pages
                .sheets
                .iter()
                .map(|s| [dvec(s.min_mm), dvec(s.max_mm)])
                .collect();
            let points = |span: Span, at: DVec2| -> Vec<DVec2> {
                (span.offset..span.offset + span.count)
                    .map(|i| {
                        let i = 2 * i as usize;
                        dvec([p.geometry[i], p.geometry[i + 1]]) + at
                    })
                    .collect()
            };
            let (mut drawn, mut inner) = (Vec::new(), Vec::new());
            for placed in &p.pages.pieces {
                let piece = p
                    .table
                    .pieces
                    .iter()
                    .find(|q| q.id == placed.id)
                    .expect("on the table");
                let at = dvec(placed.at_mm);
                let cut = points(piece.cut_line, at);
                drawn.extend(along(&cut));
                drawn.extend(along(&points(piece.outline, at)));
                inner.extend(within(&cut));
            }

            // Nothing is lost.
            let on = |q: DVec2, [min, max]: [DVec2; 2], inside: f64| {
                q.cmpge(min + inside).all() && q.cmple(max - inside).all()
            };
            for &q in drawn.iter().chain(&inner) {
                assert!(
                    sheets.iter().any(|&s| on(q, s, -1e-3)),
                    "{what}: {q} is on no sheet"
                );
            }
            // Every sheet has something the others have not, or only within a line of their
            // edge.
            for (k, &sheet) in sheets.iter().enumerate() {
                let needed = drawn.iter().chain(&inner).any(|&q| {
                    on(q, sheet, -1e-3)
                        && !sheets
                            .iter()
                            .enumerate()
                            .any(|(j, &s)| j != k && on(q, s, LINE_REACH_MM + LINE_STEP_MM))
                });
                assert!(needed, "{what}: sheet {} repeats the others", k + 1);
            }

            // The app, the file and the cover count the same sheets.
            let pages = streams(&p.pdf);
            // The cover is as many pages as its text takes: those before the first sheet.
            let covers = pages
                .iter()
                .position(|p| p.contains(" foglio 1 di "))
                .expect("a sheet");
            assert!(covers > 0, "{what}: no cover");
            assert_eq!(pages.len(), sheets.len() + covers, "{what}");
            for (k, page) in pages[covers..].iter().enumerate() {
                let label = format!(" foglio {} di {})", k + 1, sheets.len());
                assert!(page.contains(&label), "{what}: no page says {label}");
            }
            let said = format!(" {} fogli)", sheets.len());
            assert!(pages[0].contains(&said), "{what}: the cover says {said}");

            // The names.
            let (size_mm, border) = (paper.page_mm(), paper.border_mm());
            let mut names = 0;
            for (k, page) in pages[covers..].iter().enumerate() {
                for b in grounds(page, size_mm.y) {
                    let (min, max) = (DVec2::splat(border), size_mm - border);
                    if b[0].cmpge(max).any() || b[1].cmple(min).any() {
                        continue;
                    }
                    assert!(
                        b[0].cmpge(min - 0.01).all() && b[1].cmple(max + 0.01).all(),
                        "{what}: a name is cut by sheet {}: {b:?}",
                        k + 1
                    );
                    names += 1;
                }
            }
            assert!(names >= p.pages.pieces.len(), "{what}: {names} names");
            println!("{what}: {} sheets", sheets.len());
        }
    }
}

/// The PDF on A4 of the document as it is, or of `sizes` nested.
fn export(engine: &mut Engine, sizes: &[u32], what: &str) -> String {
    engine.submit(Command::ExportPdf {
        paper: Paper::A4,
        title: None,
        sizes: Box::new(sizes.to_vec()),
    });
    for _ in 0..mou_core::SETTLE_MAX_UPDATES {
        engine.process();
        let json = engine.write_update_json().unwrap_or_default();
        assert!(!json.contains("commandRejected"), "{what}: {json}");
        if json.contains("exportReady") {
            return (engine.take_export().iter())
                .map(|&b| char::from(b))
                .collect();
        }
    }
    panic!("{what}: no export");
}

/// How many millimetres of the lines of the pieces a page shows: what it draws before its own frame.
fn drawn_mm(stream: &str, height_mm: f64) -> f64 {
    let pieces = stream.split("\nQ\n").next().unwrap_or_default();
    let paper = SheetPaper::A4Tiled;
    let (min, max) = (
        DVec2::splat(paper.border_mm()),
        paper.page_mm() - paper.border_mm(),
    );
    let (mut shown, mut last) = (0.0, DVec2::ZERO);
    for line in pieces.lines() {
        let (mut numbers, tokens) = (Vec::new(), line.split_whitespace());
        for token in tokens {
            if let Ok(v) = token.parse::<f64>() {
                numbers.push(v / PT);
                continue;
            }
            if let ("m" | "l" | "c", &[.., x, y]) = (token, numbers.as_slice()) {
                let to = DVec2::new(x, height_mm - y);
                if token != "m" {
                    let steps = (last.distance(to) / LINE_STEP_MM).ceil().max(1.0);
                    let mut k = 0.0;
                    while k < steps {
                        let p = last.lerp(to, k / steps);
                        if p.cmpge(min).all() && p.cmple(max).all() {
                            shown += last.distance(to) / steps;
                        }
                        k += 1.0;
                    }
                }
                last = to;
            }
            numbers.clear();
        }
    }
    shown
}

#[test]
fn no_sheet_looks_like_a_mistake_and_no_name_is_cut() {
    let paper = SheetPaper::A4Tiled;
    let (size_mm, border) = (paper.page_mm(), paper.border_mm());
    let (min, max) = (DVec2::splat(border), size_mm - border);
    let mut middles = 0;
    for (name, json) in documents::documents() {
        for sizes in [&[38][..], &[44], &[54], &SIZES] {
            let mut engine = Engine::new();
            engine.submit(Command::LoadDocument { json: json.clone() });
            engine.submit(Command::ApplySize {
                size: sizes[0],
                gesture: GestureId(1),
            });
            engine.submit(Command::SetMode {
                mode: Mode::Pattern,
            });
            assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES, "{name}");
            let nested = if sizes.len() > 1 { sizes } else { &[] };
            let said = [
                (Lang::It, " foglio 1 di ", "(centro del pezzo) Tj"),
                (Lang::En, " sheet 1 of ", "(middle of the piece) Tj"),
            ];
            for (lang, first, middle) in said {
                let what = format!("{name} {sizes:?} {lang:?}");
                engine.submit(Command::SetLanguage { lang });
                let pdf = export(&mut engine, nested, &what);
                let pages = streams(&pdf);
                let covers = pages.iter().position(|p| p.contains(first));
                let sheets = &pages[covers.expect("a sheet")..];
                for (k, page) in (1..).zip(sheets) {
                    let shown = drawn_mm(page, size_mm.y);
                    let mut named = false;
                    for [low, high] in grounds(page, size_mm.y) {
                        // The numbers of the sizes are on the lines, and those go across.
                        let on = high.cmpgt(min).all() && low.cmplt(max).all();
                        if !on || (high - low).max_element() < 12.0 {
                            continue;
                        }
                        let whole = low.cmpge(min - 0.01).all() && high.cmple(max + 0.01).all();
                        assert!(whole, "{what}: a name is cut by sheet {k}: {low} {high}");
                        named = true;
                    }
                    let marked = page.contains(middle);
                    assert!(
                        marked || named || shown > 12.0,
                        "{what}: sheet {k} looks blank, with {shown} mm of lines"
                    );
                    assert!(
                        !marked || !named && shown < 60.0,
                        "{what}: sheet {k} has {shown} mm of lines and says it has none"
                    );
                    middles += usize::from(marked);
                }
            }
        }
    }
    assert!(middles > 0, "no sheet is all inside a piece");
}
